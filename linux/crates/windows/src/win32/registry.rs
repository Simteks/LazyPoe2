//! The few registry values upstream reads, from where Linux keeps them.

use std::ffi::c_void;

use lazypoe2_platform::{game_log, system};

use super::foundation::WIN32_ERROR;
use super::number;
use crate::core::Text;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HKEY(isize);
pub const HKEY_LOCAL_MACHINE: HKEY = HKEY(2);
pub const HKEY_CURRENT_USER: HKEY = HKEY(1);

number!(REG_ROUTINE_FLAGS(u32));
pub const RRF_RT_REG_SZ: REG_ROUTINE_FLAGS = REG_ROUTINE_FLAGS(2);

const NOT_FOUND: WIN32_ERROR = WIN32_ERROR(2);
const MORE_DATA: WIN32_ERROR = WIN32_ERROR(234);

/// Which system this is, and where the game keeps its log.
fn value(root: HKEY, key: &str, name: &str) -> Option<String> {
    match (root, key, name) {
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "ProductName") => Some(system::name()),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "DisplayVersion") => {
            Some(system::session())
        }
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber") => {
            Some(system::kernel())
        }
        (HKEY_CURRENT_USER, r"Software\GrindingGearGames\Path of Exile 2", "InstallLocation") => {
            game_log::install_location().map(|p| p.to_string_lossy().into_owned())
        }
        _ => None,
    }
}

/// `size`: the buffer's in bytes, then the text's with its final zero. As on Windows, a text too
/// long for the buffer is an error; these are only shown, so the system's is cut to fit instead.
pub unsafe fn RegGetValueW(
    root: HKEY,
    key: impl Text,
    name: impl Text,
    _: REG_ROUTINE_FLAGS,
    _kind: Option<*mut u32>,
    out: Option<*mut c_void>,
    size: Option<*mut u32>,
) -> WIN32_ERROR {
    let Some(text) = value(root, key.text(), name.text()) else { return NOT_FOUND };
    // SAFETY: the caller's pointers, valid together as upstream passes them.
    let (Some(out), Some(size)) = (out, size.and_then(|s| unsafe { s.as_mut() })) else { return MORE_DATA };
    let room = *size as usize / 2;
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if root == HKEY_LOCAL_MACHINE {
        wide.truncate(room.saturating_sub(1));
    }
    wide.push(0);
    if wide.len() > room {
        return MORE_DATA;
    }
    // SAFETY: the buffer holds `room` characters, checked above.
    unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), out.cast(), wide.len()) };
    *size = (wide.len() * 2) as u32;
    WIN32_ERROR(0)
}
