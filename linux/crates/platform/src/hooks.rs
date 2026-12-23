//! The keyboard and mouse as they are used, for upstream's low-level hooks (Windows' WH_KEYBOARD_LL
//! and WH_MOUSE_LL): from XInput in X11 mode, from the input devices in KDE mode (only when the
//! user may read them).

use std::sync::{Mutex, OnceLock, mpsc};

pub enum Input {
    /// A key (virtual-key code, Ctrl, Alt and Shift by side) went down (or repeats), or up.
    Key {
        vk: u16,
        down: bool,
    },
    /// A button, as X numbers them: 1 left, 2 middle, 3 right, 8 back, 9 forward.
    Button {
        number: u8,
        down: bool,
    },
    Wheel,
}

/// Returns true to keep the event from the other programs.
pub type Hook = fn(Input) -> bool;

static KEYBOARD: OnceLock<Hook> = OnceLock::new();
static MOUSE: OnceLock<Hook> = OnceLock::new();

pub(crate) fn key(vk: u16, down: bool) -> bool {
    KEYBOARD.get().is_some_and(|hook| hook(Input::Key { vk, down }))
}

pub(crate) fn button(number: u8, down: bool) -> bool {
    MOUSE.get().is_some_and(|hook| hook(Input::Button { number, down }))
}

pub(crate) fn wheel() {
    if let Some(hook) = MOUSE.get() {
        hook(Input::Wheel);
    }
}

/// Starts listening, once for both hooks; what went wrong otherwise.
fn listen() -> Result<(), String> {
    static STARTED: Mutex<Option<Result<(), String>>> = Mutex::new(None);
    let mut started = STARTED.lock().unwrap_or_else(|e| e.into_inner());
    started
        .get_or_insert_with(|| {
            if crate::native_wayland() {
                if !crate::evdev::available() {
                    return Err(
                        "the input devices aren't readable: add yourself to the input group for the keep-open \
                                key, clicks outside the overlay and mouse buttons as shortcuts"
                            .into(),
                    );
                }
                std::thread::spawn(crate::evdev::run_input_events);
                return Ok(());
            }
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                crate::x11::run_input_events(|ready| {
                    let _ = tx.send(ready);
                });
            });
            rx.recv().unwrap_or_else(|e| Err(e.to_string()))
        })
        .clone()
}

pub fn keyboard(hook: Hook) -> Result<(), String> {
    let _ = KEYBOARD.set(hook);
    listen()
}

pub fn mouse(hook: Hook) -> Result<(), String> {
    let _ = MOUSE.set(hook);
    listen()
}
