//! Low-level keyboard and mouse hooks: upstream's own procedures, called with what the platform
//! sees (see `lazypoe2_platform::hooks` for what can be kept from the game).

use std::sync::OnceLock;

use lazypoe2_platform::{
    cursor_pos,
    hooks::{self, Input},
};

use super::foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use super::number;
use crate::core::{BOOL, Error, Result};

number!(WINDOWS_HOOK_ID(i32), KBDLLHOOKSTRUCT_FLAGS(u32), PEEK_MESSAGE_REMOVE_TYPE(u32));
pub const WH_KEYBOARD_LL: WINDOWS_HOOK_ID = WINDOWS_HOOK_ID(13);
pub const WH_MOUSE_LL: WINDOWS_HOOK_ID = WINDOWS_HOOK_ID(14);
pub const LLKHF_INJECTED: KBDLLHOOKSTRUCT_FLAGS = KBDLLHOOKSTRUCT_FLAGS(0x10);
pub const LLMHF_INJECTED: u32 = 1;
pub const PM_REMOVE: PEEK_MESSAGE_REMOVE_TYPE = PEEK_MESSAGE_REMOVE_TYPE(1);

pub const WM_KEYDOWN: u32 = 0x100;
pub const WM_KEYUP: u32 = 0x101;
pub const WM_SYSKEYDOWN: u32 = 0x104;
pub const WM_SYSKEYUP: u32 = 0x105;
pub const WM_LBUTTONDOWN: u32 = 0x201;
pub const WM_LBUTTONUP: u32 = 0x202;
pub const WM_RBUTTONDOWN: u32 = 0x204;
pub const WM_RBUTTONUP: u32 = 0x205;
pub const WM_MBUTTONDOWN: u32 = 0x207;
pub const WM_MBUTTONUP: u32 = 0x208;
pub const WM_MOUSEWHEEL: u32 = 0x20A;
pub const WM_XBUTTONDOWN: u32 = 0x20B;
pub const WM_XBUTTONUP: u32 = 0x20C;
pub const WM_MOUSEHWHEEL: u32 = 0x20E;

#[derive(Clone, Copy, Debug, Default)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: u32,
    pub scanCode: u32,
    pub flags: KBDLLHOOKSTRUCT_FLAGS,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MSLLHOOKSTRUCT {
    pub pt: POINT,
    pub mouseData: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MSG {
    pub message: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct HHOOK(#[allow(dead_code)] i32);

pub type HOOKPROC = Option<unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT>;
type Procedure = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

static KEYBOARD: OnceLock<Procedure> = OnceLock::new();
static MOUSE: OnceLock<Procedure> = OnceLock::new();

/// Calls a procedure as Windows does (HC_ACTION); true when it keeps the event for itself.
fn call<T>(procedure: &OnceLock<Procedure>, message: u32, info: &T) -> bool {
    let Some(procedure) = procedure.get() else { return false };
    // SAFETY: upstream's hook procedure, with the message and the structure it expects.
    unsafe { procedure(0, WPARAM(message as usize), LPARAM(info as *const T as isize)) }.0 != 0
}

fn on_key(input: Input) -> bool {
    let Input::Key { vk, down } = input else { return false };
    let info = KBDLLHOOKSTRUCT { vkCode: vk as u32, ..Default::default() };
    call(&KEYBOARD, if down { WM_KEYDOWN } else { WM_KEYUP }, &info)
}

/// The message and the mouse data of a button.
fn button(number: u8, down: bool) -> Option<(u32, u32)> {
    let (pressed, released, data) = match number {
        1 => (WM_LBUTTONDOWN, WM_LBUTTONUP, 0),
        2 => (WM_MBUTTONDOWN, WM_MBUTTONUP, 0),
        3 => (WM_RBUTTONDOWN, WM_RBUTTONUP, 0),
        8 => (WM_XBUTTONDOWN, WM_XBUTTONUP, 1 << 16),
        9 => (WM_XBUTTONDOWN, WM_XBUTTONUP, 2 << 16),
        _ => return None,
    };
    Some((if down { pressed } else { released }, data))
}

fn on_mouse(input: Input) -> bool {
    let (message, mouseData) = match input {
        Input::Wheel => (WM_MOUSEWHEEL, 0),
        Input::Button { number, down } => match button(number, down) {
            Some(b) => b,
            None => return false,
        },
        Input::Key { .. } => return false,
    };
    // Asked for the left button only, the one upstream looks at the place of.
    let (x, y) = if message == WM_LBUTTONDOWN { cursor_pos() } else { (0, 0) };
    call(&MOUSE, message, &MSLLHOOKSTRUCT { pt: POINT { x, y }, mouseData, ..Default::default() })
}

pub unsafe fn SetWindowsHookExW(kind: WINDOWS_HOOK_ID, hook: HOOKPROC, _: Option<isize>, _: u32) -> Result<HHOOK> {
    let hook = hook.ok_or_else(|| Error::new("no hook given"))?;
    let listening = match kind {
        WH_KEYBOARD_LL => {
            let _ = KEYBOARD.set(hook);
            hooks::keyboard(on_key)
        }
        WH_MOUSE_LL => {
            let _ = MOUSE.set(hook);
            hooks::mouse(on_mouse)
        }
        _ => Err("no such hook on Linux".into()),
    };
    listening.map(|()| HHOOK(kind.0)).map_err(Error::new)
}

pub unsafe fn CallNextHookEx(_: Option<HHOOK>, _code: i32, _: WPARAM, _: LPARAM) -> LRESULT {
    LRESULT(0)
}

/// Upstream's hook thread waits here for messages: none ever come, the hooks have their own thread.
pub unsafe fn GetMessageW(_message: *mut MSG, _: Option<HWND>, _: u32, _: u32) -> BOOL {
    loop {
        std::thread::park();
    }
}

// Only named by a test of upstream's that needs real windows on Windows (`#[ignore]`).
pub unsafe fn PeekMessageW(_: *mut MSG, _: Option<HWND>, _: u32, _: u32, _: PEEK_MESSAGE_REMOVE_TYPE) -> BOOL {
    false.into()
}
pub unsafe fn DispatchMessageW(_: *const MSG) -> LRESULT {
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static SEEN: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

    unsafe extern "system" fn keeps_back_button(code: i32, message: WPARAM, info: LPARAM) -> LRESULT {
        assert_eq!(code, 0);
        let info = unsafe { &*(info.0 as *const MSLLHOOKSTRUCT) };
        SEEN.lock().unwrap().push((message.0 as u32, info.mouseData >> 16));
        LRESULT((message.0 as u32 == WM_XBUTTONDOWN && info.mouseData >> 16 == 1) as isize)
    }

    #[test]
    fn a_procedure_gets_windows_messages_and_may_keep_the_click() {
        MOUSE.set(keeps_back_button).unwrap();
        assert!(on_mouse(Input::Button { number: 8, down: true }));
        assert!(!on_mouse(Input::Button { number: 9, down: true }));
        assert!(!on_mouse(Input::Button { number: 3, down: false }));
        assert!(!on_mouse(Input::Wheel));
        let expected = [(WM_XBUTTONDOWN, 1), (WM_XBUTTONDOWN, 2), (WM_RBUTTONUP, 0), (WM_MOUSEWHEEL, 0)];
        assert_eq!(*SEEN.lock().unwrap(), expected);
    }
}
