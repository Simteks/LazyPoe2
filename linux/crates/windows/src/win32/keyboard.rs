use lazypoe2_platform as platform;

use super::number;

number!(VIRTUAL_KEY(u16), INPUT_TYPE(u32), KEYBD_EVENT_FLAGS(u32), MAP_VIRTUAL_KEY_TYPE(u32));

pub const VK_LBUTTON: VIRTUAL_KEY = VIRTUAL_KEY(0x01);
pub const VK_RBUTTON: VIRTUAL_KEY = VIRTUAL_KEY(0x02);
pub const VK_RETURN: VIRTUAL_KEY = VIRTUAL_KEY(0x0D);
pub const VK_SHIFT: VIRTUAL_KEY = VIRTUAL_KEY(0x10);
pub const VK_CONTROL: VIRTUAL_KEY = VIRTUAL_KEY(0x11);
pub const VK_MENU: VIRTUAL_KEY = VIRTUAL_KEY(0x12);
pub const VK_SPACE: VIRTUAL_KEY = VIRTUAL_KEY(0x20);
pub const VK_C: VIRTUAL_KEY = VIRTUAL_KEY(0x43);
pub const VK_LWIN: VIRTUAL_KEY = VIRTUAL_KEY(0x5B);
pub const VK_RWIN: VIRTUAL_KEY = VIRTUAL_KEY(0x5C);
pub const VK_V: VIRTUAL_KEY = VIRTUAL_KEY(0x56);

pub const INPUT_KEYBOARD: INPUT_TYPE = INPUT_TYPE(1);
pub const KEYEVENTF_KEYUP: KEYBD_EVENT_FLAGS = KEYBD_EVENT_FLAGS(2);
pub const MAPVK_VK_TO_CHAR: MAP_VIRTUAL_KEY_TYPE = MAP_VIRTUAL_KEY_TYPE(2);

#[derive(Clone, Copy, Debug, Default)]
pub struct KEYBDINPUT {
    pub wVk: VIRTUAL_KEY,
    pub wScan: u16,
    pub dwFlags: KEYBD_EVENT_FLAGS,
    pub time: u32,
    pub dwExtraInfo: usize,
}

/// A union on Windows; LazyPoe2 only sends keys.
#[derive(Clone, Copy, Debug, Default)]
pub struct INPUT_0 {
    pub ki: KEYBDINPUT,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct INPUT {
    pub r#type: INPUT_TYPE,
    pub Anonymous: INPUT_0,
}

pub unsafe fn SendInput(inputs: &[INPUT], _size: i32) -> u32 {
    let keys: Vec<(u16, bool)> =
        inputs.iter().map(|i| i.Anonymous.ki).map(|k| (k.wVk.0, k.dwFlags.0 & KEYEVENTF_KEYUP.0 != 0)).collect();
    platform::send_keys(&keys) as u32
}

pub unsafe fn GetAsyncKeyState(key: i32) -> i16 {
    if u16::try_from(key).is_ok_and(platform::is_key_down) { i16::MIN } else { 0 }
}

/// Only to the character a key types.
pub unsafe fn MapVirtualKeyW(key: u32, _: MAP_VIRTUAL_KEY_TYPE) -> u32 {
    platform::keys::character(key).map_or(0, |c| c as u32)
}
