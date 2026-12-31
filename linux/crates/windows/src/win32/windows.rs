//! Windows: the game's, LazyPoe2's own, and which is in front.

use lazypoe2_platform::{self as platform, picture, windows as own};

use super::foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use super::gdi::{BLENDFUNCTION, HDC, pixels_of};
use super::number;
use crate::core::{BOOL, Error, PCWSTR, Result, done};

number!(
    WINDOW_EX_STYLE(u32),
    WINDOW_STYLE(u32),
    WINDOW_LONG_PTR_INDEX(i32),
    SHOW_WINDOW_CMD(i32),
    SET_WINDOW_POS_FLAGS(u32),
    WINDOW_DISPLAY_AFFINITY(u32),
    GET_ANCESTOR_FLAGS(u32),
    LAYERED_WINDOW_ATTRIBUTES_FLAGS(u32),
    UPDATE_LAYERED_WINDOW_FLAGS(u32),
);

pub const GWL_EXSTYLE: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(-20);
pub const WS_EX_NOACTIVATE: WINDOW_EX_STYLE = WINDOW_EX_STYLE(own::NO_ACTIVATE as u32);
pub const WS_EX_TRANSPARENT: WINDOW_EX_STYLE = WINDOW_EX_STYLE(own::TRANSPARENT as u32);
pub const WS_EX_LAYERED: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x0008_0000);
pub const WS_EX_TOOLWINDOW: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x80);
pub const WS_EX_TOPMOST: WINDOW_EX_STYLE = WINDOW_EX_STYLE(8);
pub const WS_POPUP: WINDOW_STYLE = WINDOW_STYLE(0x8000_0000);
pub const SW_HIDE: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(0);
pub const SW_SHOWNOACTIVATE: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(4);
pub const SWP_NOSIZE: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(1);
pub const SWP_NOMOVE: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(2);
pub const SWP_NOZORDER: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(4);
pub const SWP_NOACTIVATE: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(0x10);
pub const HWND_TOPMOST: HWND = HWND(-1isize as _);
pub const WDA_EXCLUDEFROMCAPTURE: WINDOW_DISPLAY_AFFINITY = WINDOW_DISPLAY_AFFINITY(0x11);
pub const GA_ROOT: GET_ANCESTOR_FLAGS = GET_ANCESTOR_FLAGS(2);
pub const GA_ROOTOWNER: GET_ANCESTOR_FLAGS = GET_ANCESTOR_FLAGS(3);
pub const LWA_ALPHA: LAYERED_WINDOW_ATTRIBUTES_FLAGS = LAYERED_WINDOW_ATTRIBUTES_FLAGS(2);

fn game() -> HWND {
    HWND(own::GAME as _)
}

/// Only the game is ever looked for.
pub unsafe fn FindWindowW(_class: Option<PCWSTR>, title: PCWSTR) -> Result<HWND> {
    if title.0 != "Path of Exile 2" {
        return Err(Error::new("only the game can be found on Linux"));
    }
    if platform::game_running() { Ok(game()) } else { Err(Error::new("the game isn't running")) }
}

pub unsafe fn GetForegroundWindow() -> HWND {
    HWND(own::foreground() as _)
}

pub unsafe fn SetForegroundWindow(window: HWND) -> BOOL {
    own::activate(window.id()).into()
}

/// One of LazyPoe2's windows over the game, the game itself while it is in front, or none.
pub unsafe fn WindowFromPoint(point: POINT) -> HWND {
    HWND(own::at(point.x, point.y) as _)
}

/// Nothing here is a dialog of another window; those of LazyPoe2 are known by their process.
pub unsafe fn GetAncestor(window: HWND, _: GET_ANCESTOR_FLAGS) -> HWND {
    window
}

pub unsafe fn GetWindowThreadProcessId(window: HWND, process: Option<*mut u32>) -> u32 {
    let id = own::process_of(window.id());
    // SAFETY: the caller's pointer, valid or null.
    if let Some(process) = process.and_then(|p| unsafe { p.as_mut() }) {
        *process = id;
    }
    id
}

pub unsafe fn IsIconic(window: HWND) -> BOOL {
    (window == game() && platform::game_minimized()).into()
}

pub unsafe fn IsWindowVisible(window: HWND) -> BOOL {
    own::is_visible(window.id()).into()
}

/// The game's only: LazyPoe2's own are asked to Tauri.
pub unsafe fn GetClientRect(window: HWND, rect: *mut RECT) -> Result<()> {
    let area = (window == game()).then(platform::game_client_rect).flatten();
    // SAFETY: the caller's pointer, valid or null.
    let (Some(area), Some(rect)) = (area, unsafe { rect.as_mut() }) else { return done(false) };
    *rect = RECT { left: 0, top: 0, right: area.width, bottom: area.height };
    Ok(())
}

pub unsafe fn GetWindowRect(window: HWND, rect: *mut RECT) -> Result<()> {
    let bounds = if window == game() {
        platform::game_client_rect().map(|a| platform::Bounds {
            left: a.left,
            top: a.top,
            right: a.left + a.width,
            bottom: a.top + a.height,
        })
    } else {
        own::bounds(window.id())
    };
    // SAFETY: the caller's pointer, valid or null.
    let (Some(bounds), Some(rect)) = (bounds, unsafe { rect.as_mut() }) else { return done(false) };
    *rect = bounds.into();
    Ok(())
}

pub unsafe fn GetCursorPos(point: *mut POINT) -> Result<()> {
    let (x, y) = platform::cursor_pos();
    // SAFETY: the caller's pointer, valid or null.
    let Some(point) = (unsafe { point.as_mut() }) else { return done(false) };
    *point = POINT { x, y };
    Ok(())
}

pub unsafe fn GetWindowLongPtrW(window: HWND, index: WINDOW_LONG_PTR_INDEX) -> isize {
    if index == GWL_EXSTYLE { own::style(window.id()) } else { 0 }
}

pub unsafe fn SetWindowLongPtrW(window: HWND, index: WINDOW_LONG_PTR_INDEX, value: isize) -> isize {
    if index == GWL_EXSTYLE { own::set_style(window.id(), value) } else { 0 }
}

/// Hidden, or shown without the focus.
pub unsafe fn ShowWindow(window: HWND, how: SHOW_WINDOW_CMD) -> BOOL {
    if picture::is_picture(window.id()) {
        let was = picture::is_visible(window.id());
        if how == SW_HIDE {
            picture::hide(window.id());
        } else if let Err(e) = picture::show(window.id()) {
            platform::log::line(format!("the picture over the game can't be shown: {e}"));
        }
        return was.into();
    }
    let was = own::is_visible(window.id());
    match how {
        SW_HIDE => own::hide(window.id()),
        _ => own::show_inactive(window.id()),
    };
    was.into()
}

/// Moves and resizes one of LazyPoe2's windows. Above the others, showing it already put it.
pub unsafe fn SetWindowPos(
    window: HWND,
    _after: Option<HWND>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    flags: SET_WINDOW_POS_FLAGS,
) -> Result<()> {
    if flags.0 & SWP_NOSIZE.0 == 0 {
        own::resize(window.id(), width.max(1) as u32, height.max(1) as u32).map_err(Error::new)?;
    }
    if flags.0 & SWP_NOMOVE.0 == 0 {
        own::place(window.id(), x, y).map_err(Error::new)?;
    }
    Ok(())
}

pub unsafe fn GetWindowDisplayAffinity(window: HWND, affinity: *mut u32) -> Result<()> {
    // SAFETY: the caller's pointer, valid or null.
    let (Some(is), Some(affinity)) = (own::affinity(window.id()), unsafe { affinity.as_mut() }) else {
        return done(false);
    };
    *affinity = is;
    Ok(())
}

pub unsafe fn SetWindowDisplayAffinity(window: HWND, affinity: WINDOW_DISPLAY_AFFINITY) -> Result<()> {
    done(own::set_affinity(window.id(), affinity.0))
}

// ---- Pictures over the game ----------------------------------------------------

pub const ULW_ALPHA: UPDATE_LAYERED_WINDOW_FLAGS = UPDATE_LAYERED_WINDOW_FLAGS(2);

/// Only a picture the mouse goes through and that never takes the focus (`platform::picture`): the
/// one window upstream makes without Tauri.
pub unsafe fn CreateWindowExW(
    style: WINDOW_EX_STYLE,
    _class: PCWSTR,
    _title: PCWSTR,
    _: WINDOW_STYLE,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    _parent: Option<HWND>,
    _menu: Option<isize>,
    _instance: Option<isize>,
    _param: Option<*const std::ffi::c_void>,
) -> Result<HWND> {
    let needed = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    if style.0 & needed.0 != needed.0 || width <= 0 || height <= 0 {
        return Err(Error::new("no window of this kind on Linux"));
    }
    let id = picture::create(platform::Rect { left: x, top: y, width, height }).map_err(Error::new)?;
    Ok(HWND(id as _))
}

pub unsafe fn DestroyWindow(window: HWND) -> Result<()> {
    done(picture::is_picture(window.id()) && picture::destroy(window.id()))
}

/// The whole picture at once, where the window was made: upstream never moves it.
pub unsafe fn UpdateLayeredWindow(
    window: HWND,
    _screen: Option<HDC>,
    _to: Option<*const POINT>,
    _size: Option<*const SIZE>,
    from: Option<HDC>,
    _at: Option<*const POINT>,
    _key: COLORREF,
    _blend: Option<*const BLENDFUNCTION>,
    _: UPDATE_LAYERED_WINDOW_FLAGS,
) -> Result<()> {
    let pixels = from.and_then(pixels_of).ok_or_else(|| Error::new("no picture to show"))?;
    picture::draw(window.id(), pixels).map_err(Error::new)
}

// Only named by tests of upstream's that need real windows on Windows (`#[ignore]`).
pub unsafe fn SetLayeredWindowAttributes(
    _: HWND,
    _: COLORREF,
    _alpha: u8,
    _: LAYERED_WINDOW_ATTRIBUTES_FLAGS,
) -> Result<()> {
    done(false)
}
pub unsafe fn GetClassNameW(_: HWND, _name: &mut [u16]) -> i32 {
    0
}
