//! Reading text in an image with Tesseract (the `tesseract` command and its English data, from the
//! distribution's packages).

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

/// A word and its box, in the image's pixels.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Tesseract's language for the game's: French data when installed, else English.
fn language(wanted: &str) -> Result<&'static str, String> {
    let out = Command::new("tesseract").arg("--list-langs").output().map_err(|_| {
        "screen reading needs Tesseract: install the tesseract package and its English data \
         (tesseract-data-eng on Arch, tesseract-ocr-eng on Debian/Ubuntu)"
            .to_string()
    })?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let has = |l: &str| text.lines().any(|i| i.trim() == l);
    if wanted.starts_with("fr") && has("fra") {
        Ok("fra")
    } else if has("eng") {
        Ok("eng")
    } else {
        Err("Tesseract has no English data: install tesseract-data-eng (Arch) or tesseract-ocr-eng (Debian/Ubuntu)"
            .into())
    }
}

/// The lines of text in a BGRA image, from top to bottom.
pub fn read(bgra: &[u8], width: i32, height: i32, wanted: &str) -> Result<Vec<Vec<Word>>, String> {
    let language = language(wanted)?;
    // Grey, and dark text on light: game text is light on dark, Tesseract prefers the other way.
    let mut grey: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[b, g, r, _]| ((b as u32 * 29 + g as u32 * 150 + r as u32 * 77) >> 8) as u8)
        .collect();
    let average = grey.iter().map(|&g| g as u64).sum::<u64>() / grey.len().max(1) as u64;
    if average < 128 {
        grey.iter_mut().for_each(|g| *g = 255 - *g);
    }
    let mut image = format!("P5\n{width} {height}\n255\n").into_bytes();
    image.extend_from_slice(&grey);
    let mut run = Command::new("tesseract")
        .args(["stdin", "stdout", "-l", language, "tsv"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("tesseract didn't run ({e})"))?;
    // It reads the whole image before it writes: no thread needed for the other pipes.
    let mut stdin = run.stdin.take().ok_or("tesseract takes no image")?;
    let written = stdin.write_all(&image);
    drop(stdin);
    let output = run.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    written.map_err(|e| format!("tesseract didn't take the image ({e})"))?;
    Ok(lines(&String::from_utf8_lossy(&output.stdout)))
}

/// Tesseract's TSV: level page block par line word left top width height conf text; level 5 is a word.
fn lines(tsv: &str) -> Vec<Vec<Word>> {
    let mut lines: BTreeMap<[i32; 4], Vec<Word>> = BTreeMap::new();
    for row in tsv.lines().skip(1) {
        let cols: Vec<&str> = row.split('\t').collect();
        if cols.len() < 12 || cols[0] != "5" || cols[11].trim().is_empty() {
            continue;
        }
        let n = |i: usize| cols[i].parse::<i32>().unwrap_or(0);
        let word = Word { text: cols[11].trim().to_string(), x: n(6), y: n(7), width: n(8), height: n(9) };
        lines.entry([n(1), n(2), n(3), n(4)]).or_default().push(word);
    }
    let mut lines: Vec<Vec<Word>> = lines.into_values().collect();
    lines.sort_by_key(|words| (words.iter().map(|w| w.y).min(), words.iter().map(|w| w.x).min()));
    lines
}

/// A PNG as BGRA pixels, with its width and height (upstream's tests on saved screenshots).
pub fn load(png: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height, mut pixels) = crate::screenshot::decode(png)?;
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    Ok((width, height, pixels))
}

#[cfg(test)]
mod tests {
    #[test]
    fn words_are_put_in_lines_from_top_to_bottom() {
        let tsv = "level\tpage\tblock\tpar\tline\tword\tleft\ttop\twidth\theight\tconf\ttext\n\
                   5\t1\t1\t1\t1\t1\t10\t50\t20\t8\t90\tlower\n\
                   4\t1\t2\t1\t1\t0\t10\t20\t60\t8\t-1\t\n\
                   5\t1\t2\t1\t1\t1\t10\t20\t20\t8\t90\tupper\n\
                   5\t1\t2\t1\t1\t2\t35\t20\t20\t8\t90\tline\n";
        let read: Vec<String> =
            super::lines(tsv).iter().map(|l| l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")).collect();
        assert_eq!(read, ["upper line", "lower"]);
    }
}
