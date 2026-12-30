//! KDE mode: the screen capture for screen reading, by Spectacle (Plasma's screenshot tool,
//! which KWin lets take one): the screen under the cursor when that is the game's, else all of them, without a window or notification.
//! The part asked for is cut out and brought to KWin's logical pixels, like every position in
//! this mode.

use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::{Bounds, Rect, kde};

/// Spectacle needs less than a second.
const LIMIT: Duration = Duration::from_secs(5);

/// BGRA pixels of `area` (logical pixels), `area`'s size.
pub fn capture(area: Rect) -> Result<Vec<u8>, String> {
    let (x, y) = (area.left + area.width / 2, area.top + area.height / 2);
    let game_screen = kde::screen_at(x, y).ok_or("The game isn't on a screen LazyPoe2 knows.")?;
    // Spectacle takes the screen under the mouse, or all of them: the game's alone when it can.
    let (cx, cy) = kde::cursor_pos();
    let over_game = kde::screen_at(cx, cy) == Some(game_screen);
    let (screen, what) =
        if over_game { (game_screen, "--current") } else { (kde::desktop().ok_or("no screen")?, "--fullscreen") };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let number = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = kde::runtime_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("shot-{}-{number}.png", std::process::id()));
    let bytes = shoot(what, &file)?;
    let (width, height, rgba) = decode(&bytes)?;
    Ok(cut(area, screen, width, height, &rgba))
}

/// The screenshot as a PNG; `file` is gone afterwards.
fn shoot(what: &str, file: &Path) -> Result<Vec<u8>, String> {
    // A new instance: else a Spectacle still at work (Alt held, then Alt + B) is handed this screenshot
    // too. It loses one of them, or never ends and takes a gigabyte of memory a second.
    let child = Command::new("spectacle")
        .args(["--new-instance", "--background", "--nonotify", what, "--output"])
        .arg(file)
        .spawn()
        .map_err(|_| "Screen reading needs Spectacle (KDE's screenshot tool).".to_string())?;
    let status = finish(child, LIMIT);
    let bytes = std::fs::read(file);
    let _ = std::fs::remove_file(file);
    let status = status?;
    bytes.map_err(|_| format!("Spectacle took no screenshot ({status})."))
}

/// Waits for the program to end, and ends it after `limit`.
fn finish(mut child: Child, limit: Duration) -> Result<ExitStatus, String> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(5)),
            waited => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match waited {
                    Err(e) => e.to_string(),
                    _ => format!("Spectacle didn't end within {} s.", limit.as_secs()),
                });
            }
        }
    }
}

/// `area` (logical pixels) out of a screenshot of `screen`, as BGRA.
fn cut(area: Rect, screen: Bounds, width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    // Screenshot pixels per logical pixel (1.5 on a 150 % screen).
    let fx = width as f64 / (screen.right - screen.left).max(1) as f64;
    let fy = height as f64 / (screen.bottom - screen.top).max(1) as f64;
    let mut out = vec![0u8; (area.width.max(0) * area.height.max(0) * 4) as usize];
    for ty in 0..area.height {
        let sy = (((area.top + ty - screen.top) as f64 + 0.5) * fy) as i64;
        for tx in 0..area.width {
            let sx = (((area.left + tx - screen.left) as f64 + 0.5) * fx) as i64;
            let d = ((ty * area.width + tx) * 4) as usize;
            if sx >= 0 && sy >= 0 && (sx as u32) < width && (sy as u32) < height {
                let s = ((sy as usize * width as usize) + sx as usize) * 4;
                out[d] = rgba[s + 2];
                out[d + 1] = rgba[s + 1];
                out[d + 2] = rgba[s];
            }
            out[d + 3] = 255;
        }
    }
    out
}

/// A PNG as RGBA pixels.
pub fn decode(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| format!("Unreadable screenshot ({e})"))?;
    let mut buffer = vec![0u8; reader.output_buffer_size().ok_or("Screenshot too large")?];
    let info = reader.next_frame(&mut buffer).map_err(|e| format!("Unreadable screenshot ({e})"))?;
    let (w, h) = (info.width, info.height);
    let pixels = (w * h) as usize;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer[..pixels * 4].to_vec(),
        png::ColorType::Rgb => {
            buffer[..pixels * 3].as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect()
        }
        png::ColorType::Grayscale => buffer[..pixels].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => {
            buffer[..pixels * 2].as_chunks::<2>().0.iter().flat_map(|&[g, _]| [g, g, g, 255]).collect()
        }
        other => return Err(format!("Unexpected screenshot format ({other:?})")),
    };
    Ok((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_never_ends_is_ended() {
        let start = Instant::now();
        let child = Command::new("sleep").arg("60").spawn().unwrap();
        let id = child.id();
        assert!(finish(child, Duration::from_millis(50)).is_err());
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(!Path::new(&format!("/proc/{id}")).exists());
        assert!(finish(Command::new("true").spawn().unwrap(), LIMIT).unwrap().success());
    }

    /// On Plasma Wayland: `cargo test screenshots_at_once -- --ignored`.
    #[test]
    #[ignore]
    fn screenshots_at_once_are_all_taken() {
        let dir = std::env::temp_dir().join(format!("lazypoe2-shots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for round in 0..15 {
            std::thread::scope(|s| {
                for i in 0..4 {
                    let file = dir.join(format!("{round}-{i}.png"));
                    s.spawn(move || decode(&shoot("--current", &file).unwrap()).unwrap());
                    std::thread::sleep(Duration::from_millis(i * 25 + round * 3));
                }
            });
        }
        std::fs::remove_dir(&dir).unwrap();
    }
}
