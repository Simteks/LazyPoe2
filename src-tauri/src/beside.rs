//! A list in one of the game's windows, with a column of ours to put beside it (the Well of Souls' options): its part of a capture read again at other sizes, and the window's right edge, for the column to
//! go past it. The screen isn't looked at again.

use crate::ocr::{self, Image, Line, Size};
use crate::tooltip;

/// The size of a game window whose text Windows reads well as it is; larger ones are brought to it.
const USUAL: f32 = 1440.0;

/// The rows of a list, in the image's pixels.
pub struct List {
    pub top: i32,
    pub bottom: i32,
    /// The usual height of a line.
    pub height: i32,
    /// From one row to the next.
    pub row: i32,
}

/// What each other size makes of this part (left, top, right, bottom) of the image, in screen pixels.
/// `origin`: the image's place on screen.
pub fn read_again(image: &Image, area: (i32, i32, i32, i32), origin: (i32, i32)) -> Vec<Vec<Line>> {
    if area.2 <= area.0 || area.3 <= area.1 {
        return Vec::new();
    }
    // Up to 1600 px high, as it is: the first read's own limit (lib.rs).
    let scale = if image.height <= 1600 { 1.0 } else { image.height as f32 / USUAL };
    let part = tooltip::crop(image, area, scale);
    let corner = (origin.0 + area.0, origin.1 + area.1);
    [Size::Same, Size::Soft, Size::Sharp(3)]
        .map(|size| ocr::read_at(&part, "en", size, (0, 0)).unwrap_or_default().into_iter().map(|l| on_screen(l, scale, corner)).collect())
        .into()
}

/// A line of a part read at another size, back in screen pixels.
pub fn on_screen(line: Line, scale: f32, (x, y): (i32, i32)) -> Line {
    let at = |n: i32| (n as f32 * scale).round() as i32;
    Line { x: x + at(line.x), y: y + at(line.y), width: at(line.width), height: at(line.height), ..line }
}

/// The window's right edge between `from` and `to`, in the image's pixels: a straight line down the whole list, the
/// spaces between the rows included. The last one there, as each row has a frame of its own. None when nothing is as
/// long: the ground behind the window can hide it.
pub fn edge(image: &Image, list: &List, from: i32, to: i32) -> Option<i32> {
    let light = |x: i32, y: i32| {
        let at = ((y * image.width + x) * 4) as usize;
        let [b, g, r] = [0, 1, 2].map(|c| i32::from(image.pixels[at + c]));
        (r * 3 + g * 6 + b) / 10
    };
    let half = (list.row - list.height) / 2;
    let (top, bottom) = ((list.top - half).max(0), (list.bottom + half).min(image.height));
    let (from, to) = (from.max(1), to.min(image.width - 2));
    if bottom - top < 2 * list.height {
        return None;
    }
    // The middle of the space between two rows: only the window's own edge goes on there.
    let between = |y: i32| {
        let from_middle = (y - list.top - list.height / 2 + list.row / 2).rem_euclid(list.row);
        from_middle.min(list.row - from_middle) * 20 <= list.row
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

    #[test]
    fn a_part_read_smaller_goes_back_to_its_place() {
        let back = on_screen(Line { text: "Verisium Pile".into(), x: 100, y: 40, width: 150, height: 20 }, 1.5, (300, 200));
        assert_eq!((back.x, back.y, back.width, back.height), (450, 260, 225, 30));
    }
}
