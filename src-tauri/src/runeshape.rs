//! The game's "Runeshape Combinations" window, among the lines of a screen read: its rewards are written in
//! small letters and all end at the same place on the right. That part of the same capture is read again at
//! other sizes, for the rewards the first read missed, and the window's right edge is looked for: the prices
//! go past it, never over the window. Every distance comes from the rows themselves, so a game 1080, 1440 or
//! 2160 px high is the same to it. What each reward is worth is the overlay's business (src/item/rune-prices.ts).

use serde::Serialize;

use crate::ocr::{self, Image, Line, Size};
use crate::tooltip;

/// Rewards further apart than this many rows aren't of the same list.
const APART: f32 = 3.5;
/// How far right of the rewards the window's edge is looked for, in rows.
const REACH: f32 = 2.0;
/// The size of a game window whose text Windows reads well as it is; larger ones are brought to it.
const USUAL: f32 = 1440.0;

/// The rewards on screen, in screen pixels.
#[derive(Clone, Debug, Serialize)]
pub struct Table {
    /// What each read made of the rewards, one line for each. The same reward has the same `y` in every read.
    pub reads: Vec<Vec<Line>>,
    /// From one reward to the next.
    pub row: i32,
    /// Where the prices can start: past the window's edge.
    pub side: i32,
}

/// The rewards' lines and the space from one to the next.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    /// The usual height of a line.
    height: i32,
    row: i32,
}

/// As the game's windows are written: the names of the loot on the ground are all in capitals.
fn small_letters(text: &str) -> bool {
    let count = |of: fn(char) -> bool| text.chars().filter(|&c| of(c)).count();
    let small = count(char::is_lowercase);
    small > 0 && small >= count(char::is_uppercase)
}

/// "3x Exalted Orb", its number often misread, or a gem: "Skill: Repulsion", "Support Level 20: …".
fn starts_as_reward(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let (first, rest) = text.split_once(' ').unwrap_or((&text, ""));
    let stack = first.chars().count() <= 4 && first.ends_with(['x', '×']) && !rest.is_empty();
    let gem = (first.starts_with("ski") || first.starts_with("support")) && text.contains([':', ';']);
    stack || gem
}

fn right(line: &Line) -> i32 {
    line.x + line.width
}

fn median(mut numbers: Vec<i32>) -> Option<i32> {
    numbers.sort_unstable();
    numbers.get(numbers.len() / 2).copied()
}

/// The biggest group of lines that end at the same place, one under the other. None when no line of it starts
/// as a reward does: another list.
fn place(lines: &[Line]) -> Option<Place> {
    let small: Vec<&Line> = lines.iter().filter(|l| small_letters(&l.text)).collect();
    let mut best: Vec<&Line> = Vec::new();
    for line in &small {
        // Something of the ground read as a word is seldom as high as the rewards.
        let alike = |l: &&Line| (right(l) - right(line)).abs() * 2 <= line.height && l.height < 2 * line.height && line.height < 2 * l.height;
        let mut column: Vec<&Line> = small.iter().copied().filter(alike).collect();
        column.sort_by_key(|l| l.y);
        for list in column.chunk_by(|a, b| b.y - a.y <= 11 * a.height.max(b.height)) {
            if list.len() > best.len() && list.iter().any(|l| starts_as_reward(&l.text)) {
                best = list.to_vec();
            }
        }
    }
    let (first, last) = (best.first()?, best.last()?);
    let height = median(best.iter().map(|l| l.height).collect())?;
    let gaps: Vec<i32> = best.windows(2).map(|two| two[1].y - two[0].y).filter(|gap| *gap > height).collect();
    // A missed reward leaves a gap twice as large: only those close to the smallest are one row.
    let least = *gaps.iter().min()?;
    let row = median(gaps.into_iter().filter(|gap| gap * 10 <= least * 13).collect())?;
    Some(Place {
        left: best.iter().map(|l| l.x).min()?,
        top: first.y,
        right: median(best.iter().map(|l| right(l)).collect())?,
        bottom: last.y + height,
        height,
        row,
    })
}

/// The rewards of the window in this image, when it is on it. `lines`: its first read; `origin`: the image's
/// place on screen. The image is the one already captured: the screen isn't looked at again.
pub fn table(image: &Image, lines: &[Line], origin: (i32, i32)) -> Option<Table> {
    let place = place(lines)?;
    let rows = |n: f32| (place.row as f32 * n) as i32;
    // A reward missed by the first read may be above, under, or longer than the others.
    let area = (
        (place.left - rows(1.0)).min(place.right - rows(6.5)).max(origin.0) - origin.0,
        (place.top - rows(APART)).max(origin.1) - origin.1,
        (place.right + place.height - origin.0).min(image.width),
        (place.bottom + rows(APART) - origin.1).min(image.height),
    );
    let mut reads = vec![lines.to_vec()];
    if area.2 > area.0 && area.3 > area.1 {
        // Up to 1600 px high, as it is: the first read's own limit (lib.rs).
        let scale = if image.height <= 1600 { 1.0 } else { image.height as f32 / USUAL };
        let part = tooltip::crop(image, area, scale);
        for size in [Size::Same, Size::Soft, Size::Sharp(3)] {
            let read = ocr::read_at(&part, "en", size, (0, 0)).unwrap_or_default();
            reads.push(read.into_iter().map(|l| on_screen(l, scale, (origin.0 + area.0, origin.1 + area.1))).collect());
        }
    }
    let edge = edge(image, &Place { left: place.left - origin.0, top: place.top - origin.1, right: place.right - origin.0, bottom: place.bottom - origin.1, ..place });
    // Not found: a whole row away, which is past it in the captures known.
    let side = edge.map_or(place.right + place.row, |x| x + origin.0 + (place.row / 8).max(2));
    Some(Table { reads: rewards(reads, &place), row: place.row, side })
}

/// A line of a part read at another size, back in screen pixels.
fn on_screen(line: Line, scale: f32, (x, y): (i32, i32)) -> Line {
    let at = |n: i32| (n as f32 * scale).round() as i32;
    Line { x: x + at(line.x), y: y + at(line.y), width: at(line.width), height: at(line.height), ..line }
}

/// The lines of each read that are rewards, put on the same rows. A read may cut one in several parts: put
/// together again.
fn rewards(reads: Vec<Vec<Line>>, place: &Place) -> Vec<Vec<Line>> {
    let (from, to) = (place.top - (place.row as f32 * APART) as i32, place.bottom + (place.row as f32 * APART) as i32);
    let mut tops: Vec<i32> = Vec::new();
    let mut found = Vec::new();
    for mut read in reads {
        read.retain(|l| small_or_number(&l.text) && l.y >= from && l.y + l.height <= to && l.x < place.right && right(l) <= place.right + place.height);
        read.sort_by_key(|l| l.x);
        let mut lines: Vec<Line> = Vec::new();
        for part in read {
            match lines.iter_mut().find(|l| (l.y - part.y).abs() * 2 < place.height && (0..=2 * place.height).contains(&(part.x - right(l)))) {
                Some(line) => {
                    line.text = format!("{} {}", line.text.trim(), part.text.trim());
                    line.width = right(&part) - line.x;
                }
                None => lines.push(part),
            }
        }
        // One whose last letters weren't read ends a little before the others.
        lines.retain(|l| small_letters(&l.text) && place.right - right(l) <= 3 * place.height);
        lines.sort_by_key(|l| l.y);
        for line in &mut lines {
            let top = match tops.iter().find(|top| (*top - line.y).abs() * 3 < place.row) {
                Some(top) => *top,
                None => {
                    tops.push(line.y);
                    line.y
                }
            };
            (line.y, line.height) = (top, place.height);
        }
        found.push(lines);
    }
    found
}

/// "3x" read apart from its reward has no letter to tell.
fn small_or_number(text: &str) -> bool {
    small_letters(text) || text.chars().any(|c| c.is_ascii_digit())
}

/// The window's right edge, in the image's pixels: a straight line down the whole list, the spaces between the
/// rewards included. The last one within reach, as each reward has a frame of its own. None when nothing is as
/// long: the ground behind the window can hide it.
fn edge(image: &Image, place: &Place) -> Option<i32> {
    let light = |x: i32, y: i32| {
        let at = ((y * image.width + x) * 4) as usize;
        let [b, g, r] = [0, 1, 2].map(|c| i32::from(image.pixels[at + c]));
        (r * 3 + g * 6 + b) / 10
    };
    let half = (place.row - place.height) / 2;
    let (top, bottom) = ((place.top - half).max(0), (place.bottom + half).min(image.height));
    // Text and its shadow end here at the latest.
    let from = (place.right + place.height / 3).max(1);
    let to = (place.right + (place.row as f32 * REACH) as i32).min(image.width - 2);
    if bottom - top < 2 * place.height {
        return None;
    }
    // The middle of the space between two rewards: only the window's own edge goes on there.
    let between = |y: i32| {
        let from_middle = (y - place.top - place.height / 2 + place.row / 2).rem_euclid(place.row);
        from_middle.min(place.row - from_middle) * 20 <= place.row
    };
    let straight = |x: i32, ys: &mut dyn Iterator<Item = i32>| {
        let (mut lighter, mut darker, mut all) = (0, 0, 0);
        for y in ys {
            all += 1;
            // Across one pixel: an edge the game drew smoothly takes two.
            match light(x + 1, y) - light(x - 1, y) {
                8.. => lighter += 1,
                ..=-8 => darker += 1,
                _ => {}
            }
        }
        lighter.max(darker) * 10 >= all * 8
    };
    (from..to).rev().find(|&x| straight(x, &mut (top..bottom)) && straight(x, &mut (top..bottom).filter(|y| between(*y)))).map(|x| x + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: i32, y: i32, width: i32, height: i32) -> Line {
        Line { text: text.into(), x, y, width, height }
    }

    /// Rewards read on a real capture, as large as in a game `height` px high (the capture's own taken as 2160).
    fn rows(height: i32) -> Vec<Line> {
        let at = |n: i32| n * height / 2160;
        [
            ("Skill Level 20: Repulsion", 664, 373, 407, 39),
            ("Skill Level 20: Frostflame Nova", 552, 468, 522, 30),
            ("Skill Level 20: Fragments Of The Past", 516, 564, 559, 35),
            ("Verisium Pile", 848, 848, 225, 30),
            ("Support: Concussive Runes", 614, 945, 460, 37),
        ]
        .map(|(text, x, y, w, h)| line(text, at(x), at(y), at(w), at(h)))
        .into()
    }

    /// A window as the game's: rewards with frames of their own, on uneven ground. `edge`: its right side, which
    /// can't be seen without `contrast`.
    fn picture(height: i32, edge: i32, contrast: u8) -> Image {
        let (width, at) = (height * 16 / 9, |n: i32| n * height / 2160);
        let mut seed = 7u32;
        let pixels = (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let grain = (seed >> 16) as i32;
                let in_row = (y - at(345)).rem_euclid(at(95)) < at(80);
                let light = if x > edge && contrast > 0 {
                    40 + grain % 60 + (x / 9 + y / 13) % 25
                } else if (0..(height / 720).max(2)).contains(&(edge - x)) {
                    20 + i32::from(contrast) + grain % 5
                } else if in_row && (edge - at(26) - x).abs() < 2 {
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
    fn the_rewards_are_found_at_every_size() {
        for height in [1080, 1440, 2160] {
            let found = place(&rows(height)).unwrap();
            let at = |n: i32| n * height / 2160;
            // Two rewards missed in the middle don't make the rows larger.
            assert!((found.row - at(95)).abs() <= 1 && (found.right - at(1074)).abs() <= 2, "{height}: {found:?}");
        }
    }

    #[test]
    fn the_price_side_is_past_the_edge_of_the_window_at_every_size() {
        for height in [1080, 1440, 2160] {
            for contrast in [30, 120] {
                let edge_at = 1130 * height / 2160;
                let found = edge(&picture(height, edge_at, contrast), &place(&rows(height)).unwrap());
                assert!(found.is_some_and(|x| (x - edge_at).abs() <= 3), "{height}, {contrast}: {found:?}, {edge_at}");
            }
        }
    }

    #[test]
    fn an_edge_that_cannot_be_seen_is_not_guessed() {
        for height in [1080, 1440, 2160] {
            let wanted = place(&rows(height)).unwrap();
            // The frames of the rewards alone stop between them.
            assert_eq!(edge(&picture(height, 1130 * height / 2160, 0), &wanted), None, "{height}");
            let blank = Image { width: height * 16 / 9, height, pixels: vec![90; (height * 16 / 9 * height * 4) as usize] };
            assert_eq!(edge(&blank, &wanted), None);
            let table = table(&blank, &rows(height), (0, 0)).unwrap();
            assert_eq!(table.side, wanted.right + wanted.row);
        }
    }

    #[test]
    fn other_lists_and_the_loot_are_left_alone() {
        assert_eq!(place(&[]), None);
        // The ground's names are in capitals; a stash page has names, no reward.
        let loot: Vec<Line> = rows(1440).into_iter().map(|l| Line { text: l.text.to_uppercase(), ..l }).collect();
        assert_eq!(place(&loot), None);
        assert_eq!(place(&[line("Orb of Chance", 100, 100, 200, 20), line("Orb of Alchemy", 90, 150, 210, 20)]), None);
        // Nor one line alone, nor lines that end anywhere (the chat).
        assert_eq!(place(&[line("3x Exalted Orb", 100, 100, 200, 20)]), None);
        assert_eq!(place(&[line("3x Exalted Orb", 100, 100, 200, 20), line("wts it all", 100, 130, 120, 20)]), None);
        // The ground read as letters, ending where the rewards do.
        let ground = [rows(1440), vec![line("ye Ae", 640, 690, 76, 108)]].concat();
        assert_eq!(place(&ground), place(&rows(1440)));
    }

    #[test]
    fn each_read_has_its_lines_on_the_same_rows() {
        let first = rows(2160);
        let place = place(&first).unwrap();
        let second = vec![
            line("Runeshape Combinations", 380, 190, 404, 40),
            line("3x", 700, 660, 40, 30),
            line("Exalted Orb", 760, 657, 312, 30),
            line("Verisium Pil", 848, 852, 205, 26),
            line("EXALTED ORB", 760, 945, 312, 30),
        ];
        let reads = rewards(vec![first, second], &place);
        assert_eq!(reads[0].len(), 5);
        let texts: Vec<(&str, i32)> = reads[1].iter().map(|l| (l.text.as_str(), l.y)).collect();
        assert_eq!(texts, [("3x Exalted Orb", 660), ("Verisium Pil", 848)]);
    }

    #[test]
    fn a_part_read_smaller_goes_back_to_its_place() {
        let back = on_screen(line("Verisium Pile", 100, 40, 150, 20), 1.5, (300, 200));
        assert_eq!((back.x, back.y, back.width, back.height), (450, 260, 225, 30));
    }

    #[test]
    fn rewards_are_known_by_their_start() {
        for text in ["3x Exalted Orb", "IX Verisium Pile", "10x Chaos Orb", "'x Rune", "Skill: Repulsion", "Ski11 Level 20: Repulsion", "Support; Concussive Runes"] {
            assert!(starts_as_reward(text), "{text}");
        }
        for text in ["Exalted Orb", "Skill gems", "vertex", "Relax a bit", "Hex"] {
            assert!(!starts_as_reward(text), "{text}");
        }
    }

    /// Saved screenshots of the window, read as the app reads them: `RUNESHAPE_IMAGES`, a file with one path per
    /// line: `cargo test reads_saved_tables -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn reads_saved_tables() {
        let list = std::fs::read_to_string(std::env::var("RUNESHAPE_IMAGES").expect("RUNESHAPE_IMAGES")).unwrap();
        for path in list.lines().map(str::trim).filter(|p| !p.is_empty()) {
            let image = ocr::load(&std::fs::read(path).unwrap()).unwrap();
            let lines = ocr::read_both(&image, "en", if image.height <= 1600 { 2 } else { 1 }, (0, 0)).unwrap();
            println!("{path}, {}x{}: {:#?}", image.width, image.height, table(&image, &lines, (0, 0)));
        }
    }
}
