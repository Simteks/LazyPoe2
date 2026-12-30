//! What LazyPoe2 needs from a Linux desktop, in one of two modes chosen at startup:
//!
//! - **X11** (x11.rs): the game is an X11 client (Proton's default; an XWayland window on a
//!   Wayland desktop). LazyPoe2's windows go to the same X server.
//! - **KDE** (kde.rs): KDE Plasma on Wayland, for a game run as a native Wayland client or an
//!   XWayland one. A KWin script tells where the game is and what's in front, KWin holds the
//!   shortcuts, a virtual keyboard (uinput) presses the item copy, Klipper tells when the
//!   clipboard changed, and the overlays are layer-shell surfaces.
//!
//! LAZYPOE2_BACKEND=x11 or LAZYPOE2_BACKEND=kde forces one.
//!
//! Nothing here knows LazyPoe2's own code: the stand-in crates beside this one (`windows`,
//! `tauri`…) translate what upstream asks of Windows into these functions.

pub mod clipboard;
mod evdev;
pub mod game_log;
pub mod hooks;
pub mod kde;
pub mod keys;
mod layer;
pub mod log;
pub mod ocr;
pub mod picture;
mod screenshot;
pub mod secret;
pub mod system;
pub mod text;
mod uinput;
pub mod windows;
mod x11;

use std::sync::OnceLock;
use std::time::Duration;

use tauri::AppHandle;

/// A screen rectangle (physical pixels in X11 mode, KWin's logical pixels in KDE mode).
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// A screen rectangle by its edges (right and bottom excluded).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Which window is in front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Front {
    Game,
    /// Another one, by its process (0: none, or not known).
    Process(u32),
}

/// The game's process, as far as the window tells.
#[derive(Clone, Copy, Debug)]
pub struct GameProcess {
    pub pid: u32,
    /// The window carries the game's own class (Steam's app id), not only its title.
    pub by_class: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    X11,
    Kde,
}

static MODE: OnceLock<Mode> = OnceLock::new();

fn mode() -> Mode {
    *MODE.get().unwrap_or(&Mode::X11)
}

/// The KDE (native Wayland) mode is on.
pub fn native_wayland() -> bool {
    mode() == Mode::Kde
}

/// Chooses the mode and sets GTK up for it. At the very start of the program, before GTK and any
/// other thread.
pub fn prepare() {
    let forced = std::env::var("LAZYPOE2_BACKEND").unwrap_or_default().to_lowercase();
    let plasma_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"));
    let mode = match forced.as_str() {
        "x11" => Mode::X11,
        "kde" | "wayland" => Mode::Kde,
        _ if plasma_wayland && layer::available() => Mode::Kde,
        _ => Mode::X11,
    };
    let _ = MODE.set(mode);
    if mode == Mode::Kde {
        block_quit_signals();
    }
    let set = |key: &str, value: &str| {
        // SAFETY: at the very start of the program, before other threads run.
        unsafe { std::env::set_var(key, value) };
    };
    match mode {
        // On the game's X server, the overlay can be placed, kept above and shown without the focus.
        Mode::X11 => set("GDK_BACKEND", "x11"),
        // Layer-shell surfaces are a Wayland thing.
        Mode::Kde => set("GDK_BACKEND", "wayland"),
    }
    // WebKitGTK's DMA-BUF renderer with GPU buffers shows nothing on NVIDIA, and its old renderer
    // (WEBKIT_DISABLE_DMABUF_RENDERER) loses parts of a page once the mouse is over it: the
    // DMA-BUF renderer with shared-memory buffers draws right on both.
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
        && std::env::var_os("WEBKIT_DMABUF_RENDERER_FORCE_SHM").is_none()
    {
        set("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
    }
    // Upstream takes the user's folder out of its problem reports by this variable.
    if std::env::var_os("USERPROFILE").is_none()
        && let Ok(home) = std::env::var("HOME")
    {
        set("USERPROFILE", &home);
    }
}

/// Starts what the mode needs once the app runs.
pub fn start(app: &AppHandle) {
    log::init(app);
    match mode() {
        Mode::X11 => x11::start_clipboard_watch(),
        Mode::Kde => {
            if !layer::available() {
                log::line("KDE mode forced without gtk-layer-shell: the overlay can't be placed over the game");
            }
            kde::start();
            uinput::init();
            // The game is usually an XWayland window: its copies are then told of there.
            x11::start_clipboard_watch();
            wait_for_quit_signal(app.clone());
        }
    }
    log::line(format!("{:?} mode", mode()));
}

/// SIGTERM (logout, `kill`) and SIGINT.
fn quit_signals() -> libc::sigset_t {
    // SAFETY: a zeroed signal set, initialised by sigemptyset before use.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        set
    }
}

/// The quit signals are kept for one thread (every thread made later inherits this mask), so the
/// app can quit cleanly: KWin then gives LazyPoe2's keys back.
fn block_quit_signals() {
    let set = quit_signals();
    // SAFETY: an initialised signal set; the old mask isn't asked for.
    unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) };
}

fn wait_for_quit_signal(app: AppHandle) {
    std::thread::spawn(move || {
        let set = quit_signals();
        let mut signal = 0;
        // SAFETY: sigwait reads an initialised set and writes the signal number.
        unsafe { libc::sigwait(&set, &mut signal) };
        log::line(format!("signal {signal}: quitting"));
        kde::stop();
        app.exit(0);
    });
}

/// Undoes what the mode set up outside the app (KWin scripts and shortcuts), at exit.
pub fn stop() {
    if native_wayland() {
        kde::stop();
    }
}

/// The mode and what it found, for the diagnostic info.
pub fn describe() -> String {
    match mode() {
        Mode::X11 => "X11 mode".into(),
        Mode::Kde => format!(
            "KDE Wayland mode: KWin script {}, virtual keyboard {}, key state {}, Klipper {}",
            if kde::connected() { "running" } else { "NOT running" },
            if uinput::ready() { "ready" } else { "MISSING (no access to /dev/uinput?)" },
            if evdev::available() { "readable" } else { "not readable (not in the input group)" },
            if kde::clipboard_watched() { "found" } else { "not found" },
        ),
    }
}

/// The game's window exists.
pub fn game_running() -> bool {
    match mode() {
        Mode::X11 => x11::find_game_window().is_some(),
        Mode::Kde => kde::game_running(),
    }
}

pub fn game_minimized() -> bool {
    match mode() {
        Mode::X11 => x11::game_minimized(),
        Mode::Kde => kde::game_minimized(),
    }
}

pub fn game_process() -> Option<GameProcess> {
    match mode() {
        Mode::X11 => x11::game_process(),
        Mode::Kde => kde::game_process(),
    }
}

/// The window in front, as the desktop sees it.
pub fn front() -> Front {
    match mode() {
        Mode::X11 => x11::front(),
        Mode::Kde => kde::front(),
    }
}

pub fn game_client_rect() -> Option<Rect> {
    match mode() {
        Mode::X11 => x11::game_client_rect(),
        Mode::Kde => kde::game_client_rect(),
    }
}

/// Puts the game in front.
pub fn focus_game() {
    match mode() {
        Mode::X11 => x11::focus_game(),
        Mode::Kde => kde::focus_game(),
    }
}

pub fn cursor_pos() -> (i32, i32) {
    match mode() {
        Mode::X11 => x11::cursor_pos(),
        Mode::Kde => kde::cursor_pos(),
    }
}

pub fn monitor_rect(x: i32, y: i32) -> Bounds {
    match mode() {
        Mode::X11 => x11::monitor_rect(x, y),
        Mode::Kde => kde::monitor_rect(x, y),
    }
}

/// True while a key or mouse button (Windows virtual-key code) is held down. KDE mode: from the
/// input devices when they are readable (the user in the `input` group); else, for a key, from
/// XWayland, which knows those pressed while the game, an X11 window, has the keyboard.
pub fn is_key_down(vk: u16) -> bool {
    match mode() {
        Mode::X11 => x11::is_key_down(vk),
        Mode::Kde => evdev::is_down(vk) || (vk > 0x06 && !evdev::has_keyboard() && x11::is_key_down(vk)),
    }
}

/// Presses (`up` false) or releases keys (virtual-key codes) in the window in front. Returns how
/// many were sent. KDE mode: through XWayland when the game is one of its windows. Only there can
/// a key the user holds be released (the Alt of Alt + V, before Ctrl + C: the game ignores
/// Ctrl + Alt + C on some items): the kernel drops the release of a key the virtual keyboard
/// didn't press itself.
pub fn send_keys(events: &[(u16, bool)]) -> usize {
    let through_x = mode() == Mode::X11 || x11::front() == Front::Game;
    let sent = if through_x { x11::send_keys(events, Duration::ZERO) } else { uinput::send(events) };
    clipboard::keys_sent(events, through_x && x11::clipboard_watched());
    sent
}

/// The game's pixels in this screen area, as BGRA (top row first), `area`'s size.
pub fn capture(area: Rect) -> Result<Vec<u8>, String> {
    match mode() {
        Mode::X11 => x11::capture_game(area),
        Mode::Kde => screenshot::capture(area),
    }
}
