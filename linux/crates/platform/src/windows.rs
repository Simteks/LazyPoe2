//! LazyPoe2's own windows, under the integer handles upstream works with (Windows' HWND).
//!
//! The windows drawn over the game (the overlays, the price labels, the screen notes) can't be
//! ordinary ones. X11 mode: always on top, and refusing the focus. KDE mode: layer-shell surfaces
//! (layer.rs), placed in KWin's logical pixels, whose place and size Tauri doesn't know: they are
//! kept here.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};

use crate::{Bounds, Front, kde, layer, native_wayland};

/// The game's window, whatever the desktop calls it.
pub const GAME: isize = 1;
const FIRST: isize = 0x1000;

/// Windows' extended styles that mean something here.
pub const NO_ACTIVATE: isize = 0x0800_0000;
pub const TRANSPARENT: isize = 0x20;

struct Own {
    window: WebviewWindow,
    style: isize,
    focused: bool,
    shown: bool,
    /// The mouse goes through it (None: never said).
    ignores_mouse: Option<bool>,
    /// Took the keyboard, for a box to type in.
    keyboard: bool,
    /// KDE mode: already a layer surface, where it was put, and its size.
    layered: bool,
    position: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
    /// Windows' display affinity: not 0, left out of screen captures.
    affinity: u32,
}

static OWN: Mutex<BTreeMap<isize, Own>> = Mutex::new(BTreeMap::new());

/// Never held while calling Tauri, which may have to wait for GTK's thread.
fn own() -> std::sync::MutexGuard<'static, BTreeMap<isize, Own>> {
    OWN.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<R>(id: isize, f: impl FnOnce(&mut Own) -> R) -> Option<R> {
    own().get_mut(&id).map(f)
}

/// Drawn over the game, rather than an ordinary window.
fn over_game(label: &str) -> bool {
    label.starts_with("overlay") || label == "labels" || label.starts_with("note-")
}

fn layer_window(window: &WebviewWindow) -> bool {
    native_wayland() && over_game(window.label())
}

/// A window just made: a new handle, even under a label used before.
pub fn register(window: &WebviewWindow) -> isize {
    static NEXT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(FIRST);
    let id = NEXT.fetch_add(4, std::sync::atomic::Ordering::SeqCst);
    {
        let mut own = own();
        own.retain(|_, o| o.window.label() != window.label());
        let entry = Own {
            window: window.clone(),
            style: 0,
            focused: false,
            shown: false,
            ignores_mouse: None,
            keyboard: false,
            layered: false,
            position: None,
            size: None,
            affinity: 0,
        };
        own.insert(id, entry);
    }
    window.on_window_event(move |event| match event {
        WindowEvent::Focused(focused) => {
            with(id, |o| o.focused = *focused);
        }
        WindowEvent::Destroyed => {
            own().remove(&id);
        }
        _ => {}
    });
    id
}

/// The window's handle, given at first sight.
pub fn id_of(window: &WebviewWindow) -> isize {
    let known = own().iter().find(|(_, o)| o.window.label() == window.label()).map(|(id, _)| *id);
    known.unwrap_or_else(|| {
        let id = register(window);
        // Made before it was known here (the windows of tauri.conf.json): it may have the focus.
        let focused = window.is_focused().unwrap_or(false);
        with(id, |o| o.focused = focused);
        id
    })
}

/// The window in front: the game, one of ours, another program's (minus its process id), or 0.
pub fn foreground() -> isize {
    // An overlay that took the keyboard has it while the desktop may still name the game.
    if let Some(id) = own().iter().find(|(_, o)| o.focused).map(|(id, _)| *id) {
        return id;
    }
    match crate::front() {
        Front::Game => GAME,
        Front::Process(pid) => -(pid as isize),
    }
}

pub fn process_of(id: isize) -> u32 {
    match id {
        GAME => crate::game_process().map_or(0, |g| g.pid),
        i if i < 0 => i.unsigned_abs() as u32,
        i if own().contains_key(&i) => std::process::id(),
        _ => 0,
    }
}

pub fn style(id: isize) -> isize {
    with(id, |o| o.style).unwrap_or(0)
}

/// Sets the extended style; returns the one before.
pub fn set_style(id: isize, style: isize) -> isize {
    let Some((before, leaves_keyboard)) = with(id, |o| {
        let before = std::mem::replace(&mut o.style, style);
        (before, o.keyboard && style & NO_ACTIVATE != 0)
    }) else {
        return 0;
    };
    if leaves_keyboard {
        keyboard(id, false);
    }
    if style & TRANSPARENT != before & TRANSPARENT {
        ignore_mouse(id, style & TRANSPARENT != 0);
    }
    before
}

/// Puts the window in front: the game, or one of ours. An overlay only once it may be activated
/// (without NO_ACTIVATE): it then takes the keyboard.
pub fn activate(id: isize) -> bool {
    if id == GAME {
        crate::focus_game();
        return true;
    }
    let Some((window, may)) = with(id, |o| (o.window.clone(), o.style & NO_ACTIVATE == 0)) else { return false };
    if !over_game(window.label()) {
        let asked = window.set_focus().is_ok();
        if crate::native_wayland() {
            kde::focus_own(&window.title().unwrap_or_default());
        }
        return asked;
    }
    if may {
        keyboard(id, true);
    }
    may
}

fn keyboard(id: isize, on: bool) {
    let Some(window) = with(id, |o| {
        o.keyboard = on;
        o.window.clone()
    }) else {
        return;
    };
    if layer_window(&window) {
        let _ = on_main(&window, move |w| layer::keyboard(w, on));
    } else if on {
        let _ = window.set_focusable(true);
        let _ = window.set_focus();
    } else {
        let _ = window.set_focusable(false);
    }
}

/// Runs `f` with the window's GTK window, on GTK's thread (where the call may already be: Tauri
/// runs synchronous commands there), and waits for it.
fn on_main<R: Send + 'static>(
    window: &WebviewWindow,
    f: impl FnOnce(&gtk::ApplicationWindow) -> R + Send + 'static,
) -> Result<R, String> {
    if gtk::is_initialized_main_thread() {
        let gtk_window = window.gtk_window().map_err(|e| e.to_string())?;
        return Ok(f(&gtk_window));
    }
    let (tx, rx) = mpsc::channel();
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = tx.send(target.gtk_window().map(|w| f(&w)).map_err(|e| e.to_string()));
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(2)).map_err(|_| "the window didn't answer".to_string())?
}

/// Shows the window over the game without giving it the focus.
pub fn show_inactive(id: isize) -> bool {
    let Some((window, layered, at)) = with(id, |o| (o.window.clone(), o.layered, o.position.unwrap_or((0, 0)))) else {
        return false;
    };
    let shown = if layer_window(&window) {
        on_main(&window, move |w| layer::show(w, !layered, at)).and_then(|r| r)
    } else {
        if over_game(window.label()) {
            let _ = window.set_focusable(false);
            let _ = window.set_always_on_top(true);
        }
        window.show().map_err(|e| e.to_string())
    };
    if let Err(e) = shown {
        crate::log::line(format!("{} can't be shown: {e}", window.label()));
        return false;
    }
    let ignores = with(id, |o| {
        o.shown = true;
        o.layered |= native_wayland();
        o.ignores_mouse
    });
    if let Some(Some(ignore)) = ignores {
        let _ = window.set_ignore_cursor_events(ignore);
    }
    tell_origin(&window, at);
    true
}

pub fn hide(id: isize) -> bool {
    let Some(window) = with(id, |o| {
        o.shown = false;
        o.focused = false;
        o.window.clone()
    }) else {
        return false;
    };
    window.hide().is_ok()
}

pub fn is_visible(id: isize) -> bool {
    match with(id, |o| (o.window.clone(), o.shown)) {
        Some((window, shown)) if over_game(window.label()) => shown,
        Some((window, _)) => window.is_visible().unwrap_or(false),
        None => false,
    }
}

/// Whether the mouse goes through the window. Set again each time it is shown: a window made a
/// layer surface forgets it.
pub fn ignore_mouse(id: isize, ignore: bool) -> bool {
    let Some((window, now)) = with(id, |o| {
        o.ignores_mouse = Some(ignore);
        (o.window.clone(), o.shown || !over_game(o.window.label()))
    }) else {
        return false;
    };
    !now || window.set_ignore_cursor_events(ignore).is_ok()
}

// ---- Place and size ------------------------------------------------------------

/// Upstream's unit for this window, when it isn't Tauri's: a layer surface is placed and sized in
/// KWin's logical pixels, which are its page's CSS pixels.
pub fn unit(window: &WebviewWindow) -> Option<f64> {
    layer_window(window).then_some(1.0)
}

pub fn place(id: isize, x: i32, y: i32) -> Result<(), String> {
    let (window, layered) = with(id, |o| {
        o.position = Some((x, y));
        (o.window.clone(), o.layered)
    })
    .ok_or("no such window")?;
    if !layer_window(&window) {
        return window.set_position(PhysicalPosition::new(x, y)).map_err(|e| e.to_string());
    }
    if layered {
        on_main(&window, move |w| layer::put(w, x, y))?;
    }
    tell_origin(&window, (x, y));
    Ok(())
}

pub fn resize(id: isize, width: u32, height: u32) -> Result<(), String> {
    let window = with(id, |o| {
        o.size = Some((width, height));
        o.window.clone()
    })
    .ok_or("no such window")?;
    if !layer_window(&window) {
        return window.set_size(PhysicalSize::new(width, height)).map_err(|e| e.to_string());
    }
    on_main(&window, move |w| layer::resize(w, width, height))
}

/// Where a layer surface was put (None: not one, or not placed yet).
pub fn layer_position(id: isize) -> Option<(i32, i32)> {
    with(id, |o| o.position)?
}

pub fn layer_size(id: isize) -> Option<(u32, u32)> {
    with(id, |o| o.size)?
}

pub fn is_layer(window: &WebviewWindow) -> bool {
    layer_window(window)
}

pub fn bounds(id: isize) -> Option<Bounds> {
    let (window, position, size) = with(id, |o| (o.window.clone(), o.position, o.size))?;
    let ((x, y), (w, h)) = if layer_window(&window) {
        (position?, size?)
    } else {
        let (p, s) = (window.outer_position().ok()?, window.outer_size().ok()?);
        ((p.x, p.y), (s.width, s.height))
    };
    Some(Bounds { left: x, top: y, right: x + w as i32, bottom: y + h as i32 })
}

/// The window drawn over the game at this point that takes the mouse there, or 0.
pub fn over_game_at(x: i32, y: i32) -> isize {
    let shown: Vec<isize> = own()
        .iter()
        .filter(|(_, o)| o.shown && o.ignores_mouse != Some(true) && over_game(o.window.label()))
        .map(|(id, _)| *id)
        .collect();
    let inside = |b: Bounds| x >= b.left && x < b.right && y >= b.top && y < b.bottom;
    shown.into_iter().find(|&id| bounds(id).is_some_and(inside)).unwrap_or(0)
}

/// The window that takes the mouse at this point: one of ours, else the game while it is in front
/// (which others are over it otherwise isn't known), or 0.
pub fn at(x: i32, y: i32) -> isize {
    let game = || {
        let on_it = crate::game_client_rect()
            .is_some_and(|g| x >= g.left && x < g.left + g.width && y >= g.top && y < g.top + g.height);
        if on_it && matches!(crate::front(), Front::Game) { GAME } else { 0 }
    };
    match over_game_at(x, y) {
        0 => game(),
        ours => ours,
    }
}

/// The page of a layer surface can't know where it is: its mouse events would be placed as if it
/// were in the desktop's corner, and a dragged note would shake. See PAGE_SCRIPT.
fn tell_origin(window: &WebviewWindow, (x, y): (i32, i32)) {
    if layer_window(window) {
        let _ = window.eval(format!("window.__lazypoe2Origin = [{x}, {y}]"));
    }
}

/// Run in every page before its own code, in KDE mode: for the pages of layer surfaces, positions
/// on the desktop (screenX, screenY) from the place the window was put, and one CSS pixel for one
/// of KWin's logical pixels (upstream multiplies by devicePixelRatio to get Windows' pixels).
pub const PAGE_SCRIPT: &str = r#"
if (["overlay", "labels", "note"].includes(new URLSearchParams(location.search).get("view"))) {
  window.__lazypoe2Origin = [0, 0];
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, get: () => 1 });
  Object.defineProperty(MouseEvent.prototype, "screenX", { configurable: true, get() { return this.clientX + window.__lazypoe2Origin[0]; } });
  Object.defineProperty(MouseEvent.prototype, "screenY", { configurable: true, get() { return this.clientY + window.__lazypoe2Origin[1]; } });
}
"#;

/// Run in every page, in both modes: WebKitGTK draws a drop-down list with the desktop's theme and
/// leaves out the page's background, but not its text colour (light on light with a light theme).
/// Without the theme's look the page's colours are used, as on Windows; the arrow then has to be
/// drawn here.
pub const STYLE_SCRIPT: &str = r##"
{
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`select:not([multiple], [size]) {
    -webkit-appearance: none !important;
    appearance: none !important;
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 6'%3E%3Cpath d='M1 1l4 4 4-4' fill='none' stroke='%23c9c2ad' stroke-width='1.5'/%3E%3C/svg%3E") !important;
    background-repeat: no-repeat !important;
    background-position: right 0.4em center !important;
    background-size: 0.65em auto !important;
    padding-right: 1.4em !important;
  }`);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
}
"##;

// ---- Screen captures -----------------------------------------------------------

pub fn affinity(id: isize) -> Option<u32> {
    with(id, |o| o.affinity)
}

/// Leaves the window out of screen captures (not 0), or not. X11 mode: always so, the game's own
/// window is read. KDE mode: KWin makes all of LazyPoe2's windows transparent meanwhile.
pub fn set_affinity(id: isize, affinity: u32) -> bool {
    let (any_before, any_after) = {
        let mut own = own();
        let before = own.values().any(|o| o.affinity != 0);
        let Some(window) = own.get_mut(&id) else { return false };
        window.affinity = affinity;
        (before, own.values().any(|o| o.affinity != 0))
    };
    any_before == any_after || !native_wayland() || kde::veil(any_after)
}
