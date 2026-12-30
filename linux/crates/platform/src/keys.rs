//! Windows' virtual-key codes, in which upstream keeps its shortcuts, as Linux input codes and X
//! keysyms.

/// Linux input key code of a Windows virtual-key code (mouse buttons included).
pub fn code(vk: u16) -> Option<u16> {
    let letters =
        [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
    Some(match vk {
        0x41..=0x5A => letters[(vk - 0x41) as usize],
        0x31..=0x39 => vk - 0x31 + 2,
        0x30 => 11,
        0x70..=0x79 => vk - 0x70 + 59, // F1…F10
        0x7A => 87,
        0x7B => 88,
        0x7C..=0x87 => vk - 0x7C + 183, // F13…F24
        0x01 => 0x110,
        0x02 => 0x111,
        0x04 => 0x112,
        0x05 => 0x113,
        0x06 => 0x114,
        0x08 => 14,
        0x09 => 15,
        0x0D => 28,
        0x10 | 0xA0 => 42,
        0xA1 => 54,
        0x11 | 0xA2 => 29,
        0xA3 => 97,
        0x12 | 0xA4 => 56,
        0xA5 => 100,
        0x13 => 119,
        0x14 => 58,
        0x1B => 1,
        0x20 => 57,
        0x21 => 104,
        0x22 => 109,
        0x23 => 107,
        0x24 => 102,
        0x25 => 105,
        0x26 => 103,
        0x27 => 106,
        0x28 => 108,
        0x2C => 99,
        0x2D => 110,
        0x2E => 111,
        0x60 => 82,
        0x61 => 79,
        0x62 => 80,
        0x63 => 81,
        0x64 => 75,
        0x65 => 76,
        0x66 => 77,
        0x67 => 71,
        0x68 => 72,
        0x69 => 73,
        0x6A => 55,
        0x6B => 78,
        0x6D => 74,
        0x6E => 83,
        0x6F => 98,
        0x5B => 125,
        0x5C => 126,
        0x90 => 69,
        0x91 => 70,
        0xBA => 39,
        0xBB => 13,
        0xBC => 51,
        0xBD => 12,
        0xBE => 52,
        0xBF => 53,
        0xC0 => 41,
        0xDB => 26,
        0xDC => 43,
        0xDD => 27,
        0xDE => 40,
        0xE2 => 86,
        _ => return None,
    })
}

/// The virtual key of an input code, as a low-level keyboard hook gets it: Ctrl, Alt and Shift by
/// their side (0xA0…0xA5). Mouse buttons included.
pub fn vk(input: u16) -> Option<u16> {
    (0x01..=0xFE).filter(|vk| !matches!(vk, 0x10..=0x12)).find(|&vk| code(vk) == Some(input))
}

/// X keysyms of a Windows virtual-key code (what the bindings store), in order of preference.
pub fn keysyms(vk: u16) -> Vec<u32> {
    let one = |k: u32| vec![k];
    match vk {
        0x41..=0x5A => vec![vk as u32 + 0x20, vk as u32], // a…z, A…Z
        0x30..=0x39 => one(vk as u32),
        0x70..=0x87 => one(0xFFBE + (vk as u32 - 0x70)), // F1…F24
        0x60..=0x69 => one(0xFFB0 + (vk as u32 - 0x60)), // keypad 0…9
        0x10 => vec![0xFFE1, 0xFFE2],
        0xA0 => one(0xFFE1),
        0xA1 => one(0xFFE2),
        0x11 => vec![0xFFE3, 0xFFE4],
        0xA2 => one(0xFFE3),
        0xA3 => one(0xFFE4),
        0x12 => vec![0xFFE9, 0xFFEA, 0xFE03, 0xFFE7],
        0xA4 => one(0xFFE9),
        0xA5 => vec![0xFFEA, 0xFE03],
        0x08 => one(0xFF08),
        0x09 => one(0xFF09),
        0x0D => vec![0xFF0D, 0xFF8D],
        0x13 => one(0xFF13),
        0x14 => one(0xFFE5),
        0x1B => one(0xFF1B),
        0x20 => one(0x20),
        0x21 => one(0xFF55),
        0x22 => one(0xFF56),
        0x23 => one(0xFF57),
        0x24 => one(0xFF50),
        0x25 => one(0xFF51),
        0x26 => one(0xFF52),
        0x27 => one(0xFF53),
        0x28 => one(0xFF54),
        0x2C => one(0xFF61),
        0x2D => one(0xFF63),
        0x2E => one(0xFFFF),
        0x5B => one(0xFFEB),
        0x5C => one(0xFFEC),
        0x6A => one(0xFFAA),
        0x6B => one(0xFFAB),
        0x6D => one(0xFFAD),
        0x6E => one(0xFFAE),
        0x6F => one(0xFFAF),
        0x90 => one(0xFF7F),
        0x91 => one(0xFF14),
        0xBA => one(0x3B),
        0xBB => one(0x3D),
        0xBC => one(0x2C),
        0xBD => one(0x2D),
        0xBE => one(0x2E),
        0xBF => one(0x2F),
        0xC0 => one(0x60),
        0xDB => one(0x5B),
        0xDC => one(0x5C),
        0xDD => one(0x5D),
        0xDE => one(0x27),
        0xE2 => one(0x3C),
        _ => Vec::new(),
    }
}

/// The character a key types alone, on a US keyboard; None for a key that types nothing.
pub fn character(vk: u32) -> Option<char> {
    let c = match vk {
        0x30..=0x39 | 0x41..=0x5A | 0x20 => vk as u8 as char,
        _ => keysyms(vk as u16).first().copied().filter(|k| (0x21..0x7F).contains(k)).map(|k| k as u8 as char)?,
    };
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_to_linux_and_back() {
        for key in (0x30..=0x39).chain(0x41..=0x5A).chain(0x70..=0x87).chain([0x01, 0x05, 0x1B, 0xA2, 0xA4, 0xBC]) {
            assert_eq!(vk(code(key).unwrap()), Some(key), "{key:#x}");
        }
        assert_eq!((vk(29), vk(56), vk(42)), (Some(0xA2), Some(0xA4), Some(0xA0)));
    }

    #[test]
    fn letters_and_punctuation_type_themselves() {
        assert_eq!(character(0x41), Some('A'));
        assert_eq!(character(0xBC), Some(','));
        assert_eq!(character(0x74), None);
    }
}
