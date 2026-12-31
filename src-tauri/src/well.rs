//! The Well of Souls' options, among the lines of a screen read. The overlay recognises them (it has the modifiers:
//! src/item/well-options.ts) and asks here for the rest: their part of the same capture read again at other sizes,
//! and where a column can start beside the window. The screen isn't looked at again.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::beside::{self, List};
use crate::ocr::{Image, Line};

/// The overlay asks at once, or never: the capture isn't kept longer.
pub const KEPT_FOR: Duration = Duration::from_secs(3);
/// How far from the usual side of the window its edge is looked for, in heights of a line: before it, after it.
const REACH: (i32, i32) = (4, 6);

struct Kept {
    session: u64,
    image: Image,
    /// The image's place on screen.
    origin: (i32, i32),
}

/// The last screen read's image. In memory only: taken once, forgotten, or replaced by the next read's.
static IMAGE: Mutex<Option<Kept>> = Mutex::new(None);

pub fn keep(session: u64, image: Image, origin: (i32, i32)) {
    *IMAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Kept { session, image, origin });
}

pub fn forget(session: u64) {
    IMAGE.lock().unwrap_or_else(|e| e.into_inner()).take_if(|kept| kept.session == session);
}

fn take(session: u64) -> Option<Kept> {
    IMAGE.lock().unwrap_or_else(|e| e.into_inner()).take_if(|kept| kept.session == session)
}

/// The options the overlay recognised, in screen pixels.
#[derive(Clone, Debug, Deserialize)]
pub struct Options {
    /// The sides the window usually has around them.
    left: i32,
    right: i32,
    /// Where their longest text ends.
    text: i32,
    /// The first one's top and the last one's bottom, each taken as one line in the middle of its row.
    top: i32,
    bottom: i32,
    /// The usual height of a line.
    height: i32,
    /// From one option to the next.
    row: i32,
    /// How many rows above and under them others may be.
    more: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Read {
    /// What each other size made of that part.
    reads: Vec<Vec<Line>>,
    /// That part: left, top, right, bottom, in screen pixels.
    area: [i32; 4],
    /// Where a column can start: past the window's edge.
    side: i32,
}

/// The options of this screen read, read again. An error when its image is gone: nothing is captured for it.
#[tauri::command]
pub async fn well_options(session: u64, options: Options) -> Result<Read, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let kept = take(session).ok_or("no image for this screen read")?;
        read(&kept.image, &options, kept.origin).ok_or_else(|| "not a list of options".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn read(image: &Image, options: &Options, origin: (i32, i32)) -> Option<Read> {
    let (x, y) = origin;
    if options.height <= 0 || options.row <= options.height || !(0..=8).contains(&options.more) {
        return None;
    }
    let beyond = options.more * options.row + options.row / 2;
    let area = (
        (options.left - x).clamp(0, image.width),
        (options.top - y - beyond).clamp(0, image.height),
        (options.right - x).clamp(0, image.width),
        (options.bottom - y + beyond).clamp(0, image.height),
    );
    Some(Read {
        reads: beside::read_again(image, area, origin),
        area: [area.0 + x, area.1 + y, area.2 + x, area.3 + y],
        side: side(image, options, origin),
    })
}

/// Past the window's edge. When it can't be seen, past the side the window usually has.
fn side(image: &Image, options: &Options, (x, y): (i32, i32)) -> i32 {
    let list = List { top: options.top - y, bottom: options.bottom - y, height: options.height, row: options.row };
    let from = (options.text + options.height / 3).max(options.right - REACH.0 * options.height) - x;
    let to = options.right + REACH.1 * options.height - x;
    beside::edge(image, &list, from, to).map_or(options.right, |edge| edge + x) + (options.height / 2).max(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three options as large as in a game `height` px high, their numbers those of a 2160 px one.
    fn options(height: i32) -> Options {
        let at = |n: i32| n * height / 2160;
        Options { left: at(86), right: at(1206), text: at(912), top: at(1003), bottom: at(1354), height: at(28), row: at(161), more: 1 }
    }

    /// The window, its right side at `edge`, on uneven ground. Each option has a frame of its own.
    fn picture(height: i32, edge: i32, seen: bool) -> Image {
        let (width, at) = (height * 16 / 9, |n: i32| n * height / 2160);
        let mut seed = 7u32;
        let pixels = (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let grain = (seed >> 16) as i32;
                let in_row = (y - at(948)).rem_euclid(at(161)) < at(138);
                let light = if x > edge && seen {
                    40 + grain % 60 + (x / 9 + y / 13) % 25
                } else if seen && (0..(height / 720).max(2)).contains(&(edge - x)) {
                    70 + grain % 5
                } else if in_row && (edge - at(40) - x).abs() < 2 {
                    70
                } else {
                    20 + grain % 5
                } as u8;
                [light, light, light, 255]
            })
            .collect();
        Image { width, height, pixels }
    }

    #[test]
    fn the_column_starts_past_the_edge_of_the_window_at_every_size() {
        for height in [1080, 1440, 2160] {
            // Narrower and wider than usual.
            for edge in [1130, 1206, 1300] {
                let edge = edge * height / 2160;
                let gap = side(&picture(height, edge, true), &options(height), (0, 0)) - edge;
                assert!((1..=height / 60).contains(&gap), "{height}, {edge}: {gap}");
            }
        }
    }

    #[test]
    fn an_edge_that_cannot_be_seen_is_the_usual_one() {
        for height in [1080, 1440, 2160] {
            let usual = options(height);
            // The frames of the options alone stop between them.
            assert_eq!(side(&picture(height, usual.right, false), &usual, (0, 0)), usual.right + usual.height / 2, "{height}");
        }
    }

    #[test]
    fn a_game_on_another_display_has_the_same_side() {
        let (picture, here) = (picture(1440, 800, true), options(1440));
        let (x, y) = (-2560, 300);
        let there = Options { left: here.left + x, right: here.right + x, text: here.text + x, top: here.top + y, bottom: here.bottom + y, ..here };
        assert_eq!(side(&picture, &there, (x, y)), side(&picture, &here, (0, 0)) + x);
    }

    #[test]
    fn options_that_make_no_sense_are_refused() {
        let blank = Image { width: 64, height: 64, pixels: vec![0; 64 * 64 * 4] };
        for wrong in [Options { height: 0, ..options(1440) }, Options { row: 5, ..options(1440) }, Options { more: 1000, ..options(1440) }] {
            assert!(read(&blank, &wrong, (0, 0)).is_none());
        }
        // Outside the image: nothing to read, no panic.
        assert!(read(&blank, &options(1440), (0, 0)).unwrap().reads.is_empty());
    }

    #[test]
    fn an_image_is_given_once_and_only_for_its_own_read() {
        let blank = || Image { width: 1, height: 1, pixels: vec![0; 4] };
        keep(7, blank(), (0, 0));
        forget(6);
        assert!(take(8).is_none());
        assert!(take(7).is_some());
        assert!(take(7).is_none());
        keep(9, blank(), (0, 0));
        forget(9);
        assert!(take(9).is_none());
    }

    /// GGG's rule, one key press for one action: nothing here may look at the screen again.
    #[test]
    fn the_options_never_capture_the_screen() {
        for code in [include_str!("well.rs"), include_str!("beside.rs")] {
            assert!(!code.split("#[cfg(test)]").next().unwrap().contains("capture("));
        }
    }
}
