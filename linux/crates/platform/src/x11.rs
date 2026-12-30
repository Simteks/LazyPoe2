//! X11 mode: Path of Exile 2 runs through Proton (Wine) as an X11 client (an XWayland window on a
//! Wayland desktop). LazyPoe2 runs on the same X server (its windows too: GDK_BACKEND=x11, see
//! lib.rs), so it can find the game window, see whether it has the focus, read the key state,
//! press the game's item copy (XTest) and notice a copy (XFixes), as on Windows. Read-only
//! queries, except `send_keys`; nothing touches the game process.
//!
//! Limits of XWayland: the cursor and key state are only seen while an X11 window (the game,
//! LazyPoe2) is under the cursor or in front, which is where LazyPoe2 needs them. A game run as a
//! native Wayland client (Proton with PROTON_ENABLE_WAYLAND=1) can't be seen here: that is the
//! KDE mode's job (kde.rs).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xproto::{
    self, AtomEnum, ButtonIndex, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, GrabMode,
    ImageFormat, KeyButMask, ModMask, Window, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::keys::keysyms;
use crate::{Bounds, Front, GameProcess, Rect};

/// Window titles the game uses.
const GAME_TITLE: &str = "Path of Exile 2";
/// WM_CLASS of the game under Proton (Steam's app id, or the executable).
const GAME_CLASSES: [&str; 3] = ["steam_app_2694490", "pathofexile", "pathofexilesteam"];

struct Atoms {
    net_active_window: u32,
    net_client_list: u32,
    net_wm_name: u32,
    net_wm_pid: u32,
    net_wm_state: u32,
    net_wm_state_hidden: u32,
    utf8_string: u32,
}

struct X {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
}

fn intern(conn: &RustConnection, name: &str) -> Option<u32> {
    Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
}

fn connect() -> Option<(RustConnection, Window)> {
    match x11rb::connect(None) {
        Ok((conn, screen)) => {
            let root = conn.setup().roots[screen].root;
            Some((conn, root))
        }
        Err(e) => {
            crate::log::line(format!(
                "no X server (is XWayland running? DISPLAY={:?}): {e}",
                std::env::var("DISPLAY").ok()
            ));
            None
        }
    }
}

fn x() -> Option<&'static X> {
    static X: OnceLock<Option<X>> = OnceLock::new();
    X.get_or_init(|| {
        let (conn, root) = connect()?;
        let atoms = Atoms {
            net_active_window: intern(&conn, "_NET_ACTIVE_WINDOW")?,
            net_client_list: intern(&conn, "_NET_CLIENT_LIST")?,
            net_wm_name: intern(&conn, "_NET_WM_NAME")?,
            net_wm_pid: intern(&conn, "_NET_WM_PID")?,
            net_wm_state: intern(&conn, "_NET_WM_STATE")?,
            net_wm_state_hidden: intern(&conn, "_NET_WM_STATE_HIDDEN")?,
            utf8_string: intern(&conn, "UTF8_STRING")?,
        };
        Some(X { conn, root, atoms })
    })
    .as_ref()
}

// ---- The game window ---------------------------------------------------------

fn property(x: &X, window: Window, name: u32, kind: u32) -> Option<Vec<u8>> {
    let reply = x.conn.get_property(false, window, name, kind, 0, 1024).ok()?.reply().ok()?;
    (reply.format != 0).then_some(reply.value)
}

fn title(x: &X, window: Window) -> Option<String> {
    let bytes = property(x, window, x.atoms.net_wm_name, x.atoms.utf8_string)
        .or_else(|| property(x, window, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()))?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_game(x: &X, window: Window) -> bool {
    if title(x, window).is_some_and(|t| t.trim() == GAME_TITLE) {
        return true;
    }
    has_game_class(x, window)
}

fn has_game_class(x: &X, window: Window) -> bool {
    // WM_CLASS: "instance\0class\0".
    property(x, window, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into()).is_some_and(|class| {
        let class = String::from_utf8_lossy(&class).to_lowercase();
        class.split('\0').any(|part| GAME_CLASSES.iter().any(|g| part.trim_end_matches(".exe") == *g))
    })
}

fn children(x: &X, window: Window) -> Vec<Window> {
    x.conn.query_tree(window).ok().and_then(|c| c.reply().ok()).map(|r| r.children).unwrap_or_default()
}

fn parent(x: &X, window: Window) -> Option<Window> {
    let reply = x.conn.query_tree(window).ok()?.reply().ok()?;
    (reply.parent != 0 && reply.parent != reply.root).then_some(reply.parent)
}

fn search_game(x: &X) -> Option<Window> {
    // The window manager's list of client windows (KWin, Mutter, most X11 window managers)…
    if let Some(list) = property(x, x.root, x.atoms.net_client_list, AtomEnum::WINDOW.into()) {
        let found = list.as_chunks::<4>().0.iter().map(|&c| u32::from_ne_bytes(c)).find(|&w| is_game(x, w));
        if found.is_some() {
            return found;
        }
    }
    // …else the window tree: top-level windows and, under a reparenting manager, their children.
    for top in children(x, x.root) {
        if is_game(x, top) {
            return Some(top);
        }
        if let Some(inner) = children(x, top).into_iter().find(|&w| is_game(x, w)) {
            return Some(inner);
        }
    }
    None
}

/// Last game window found, and when the last search found nothing (searches are throttled).
static GAME: Mutex<(Option<Window>, Option<Instant>)> = Mutex::new((None, None));

/// The game's main window, by its title (or its Proton window class), as an integer.
pub fn find_game_window() -> Option<Window> {
    let x = x()?;
    let mut game = GAME.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(window) = game.0
        && is_game(x, window)
    {
        return Some(window);
    }
    if game.1.is_some_and(|at| at.elapsed() < Duration::from_millis(500)) {
        return None;
    }
    *game = match search_game(x) {
        Some(window) => (Some(window), None),
        None => (None, Some(Instant::now())),
    };
    game.0
}

/// The window with the keyboard focus (0: none, or a Wayland window).
fn foreground() -> Window {
    let Some(x) = x() else { return 0 };
    let focus = x.conn.get_input_focus().ok().and_then(|c| c.reply().ok()).map_or(0, |r| r.focus);
    // 0: None, 1: PointerRoot. Under XWayland, a native Wayland window in front leaves no X focus.
    if focus > 1 { focus } else { 0 }
}

/// The window or one of its ancestors is `target` (the focus is often on a child window, or on
/// the window manager's frame around it).
fn related(x: &X, window: Window, target: Window) -> bool {
    let up = |mut w: Window, to: Window| {
        for _ in 0..8 {
            if w == to {
                return true;
            }
            match parent(x, w) {
                Some(p) => w = p,
                None => return false,
            }
        }
        false
    };
    up(window, target) || up(target, window)
}

/// A 32-bit property of the window, or of the nearest window above it that has one.
fn cardinal(x: &X, window: Window, name: u32) -> Option<u32> {
    let mut window = window;
    for _ in 0..8 {
        let value = property(x, window, name, AtomEnum::CARDINAL.into());
        if let Some(bytes) = value.and_then(|v| v.first_chunk::<4>().copied()) {
            return Some(u32::from_ne_bytes(bytes));
        }
        window = parent(x, window)?;
    }
    None
}

pub fn front() -> Front {
    let Some(x) = x() else { return Front::Process(0) };
    let focus = foreground();
    if focus == 0 {
        return Front::Process(0);
    }
    if find_game_window().is_some_and(|game| related(x, focus, game)) {
        return Front::Game;
    }
    Front::Process(cardinal(x, focus, x.atoms.net_wm_pid).unwrap_or(0))
}

pub fn game_process() -> Option<GameProcess> {
    let (x, game) = (x()?, find_game_window()?);
    Some(GameProcess { pid: cardinal(x, game, x.atoms.net_wm_pid).unwrap_or(0), by_class: has_game_class(x, game) })
}

pub fn game_minimized() -> bool {
    let (Some(x), Some(game)) = (x(), find_game_window()) else { return false };
    property(x, game, x.atoms.net_wm_state, AtomEnum::ATOM.into())
        .is_some_and(|v| v.as_chunks::<4>().0.iter().any(|&a| u32::from_ne_bytes(a) == x.atoms.net_wm_state_hidden))
}

/// The game window's client area, on screen.
pub fn game_client_rect() -> Option<Rect> {
    let x = x()?;
    let game = find_game_window()?;
    let geometry = x.conn.get_geometry(game).ok()?.reply().ok()?;
    let origin = x.conn.translate_coordinates(game, x.root, 0, 0).ok()?.reply().ok()?;
    Some(Rect {
        left: origin.dst_x as i32,
        top: origin.dst_y as i32,
        width: geometry.width as i32,
        height: geometry.height as i32,
    })
}

/// Asks the window manager to put the game in front.
pub fn focus_game() {
    let (Some(x), Some(window)) = (x(), find_game_window()) else { return };
    // Source 2: a pager/tool acting for the user, which window managers don't refuse.
    let event = ClientMessageEvent::new(32, window, x.atoms.net_active_window, [2, 0, 0, 0, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    let _ = x.conn.send_event(false, x.root, mask, event);
    let _ = x.conn.flush();
}

// ---- Cursor and screens ------------------------------------------------------

fn pointer() -> Option<xproto::QueryPointerReply> {
    let x = x()?;
    x.conn.query_pointer(x.root).ok()?.reply().ok()
}

pub fn cursor_pos() -> (i32, i32) {
    pointer().map_or((0, 0), |p| (p.root_x as i32, p.root_y as i32))
}

/// Bounds of the screen the point is on.
pub fn monitor_rect(px: i32, py: i32) -> Bounds {
    let Some(x) = x() else { return Bounds::default() };
    let monitors = x
        .conn
        .randr_get_monitors(x.root, true)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| r.monitors)
        .unwrap_or_default();
    let bounds: Vec<Bounds> = monitors
        .iter()
        .map(|m| Bounds {
            left: m.x as i32,
            top: m.y as i32,
            right: m.x as i32 + m.width as i32,
            bottom: m.y as i32 + m.height as i32,
        })
        .collect();
    let inside = |b: &&Bounds| px >= b.left && px < b.right && py >= b.top && py < b.bottom;
    if let Some(b) = bounds.iter().find(inside).or(bounds.first()) {
        return *b;
    }
    x.conn
        .get_geometry(x.root)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|g| Bounds { left: 0, top: 0, right: g.width as i32, bottom: g.height as i32 })
        .unwrap_or_default()
}

// ---- Keys ----------------------------------------------------------------------

/// The keyboard map (keycode → keysyms), read again every few seconds (a layout change).
struct KeyMap {
    min: u8,
    per_code: usize,
    syms: Vec<u32>,
    read: Instant,
}

static KEYMAP: Mutex<Option<KeyMap>> = Mutex::new(None);

/// Keycodes producing one of the virtual key's keysyms, preferred keysym first.
fn keycodes(vk: u16) -> Vec<u8> {
    let Some(x) = x() else { return Vec::new() };
    let mut map = KEYMAP.lock().unwrap_or_else(|e| e.into_inner());
    if map.as_ref().is_none_or(|m| m.read.elapsed() > Duration::from_secs(5)) {
        let setup = x.conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        if let Some(reply) = x.conn.get_keyboard_mapping(min, max - min + 1).ok().and_then(|c| c.reply().ok()) {
            *map = Some(KeyMap {
                min,
                per_code: reply.keysyms_per_keycode.max(1) as usize,
                syms: reply.keysyms,
                read: Instant::now(),
            });
        }
    }
    let Some(map) = map.as_ref() else { return Vec::new() };
    let mut codes = Vec::new();
    for sym in keysyms(vk) {
        for (i, chunk) in map.syms.chunks(map.per_code).enumerate() {
            // Only the plain and shifted levels: a keysym reached through AltGr isn't that key.
            if chunk.iter().take(2).any(|&s| s == sym) {
                let code = map.min as usize + i;
                if let Ok(code) = u8::try_from(code)
                    && !codes.contains(&code)
                {
                    codes.push(code);
                }
            }
        }
    }
    codes
}

/// True while a key or mouse button (Windows virtual-key code) is held down.
pub fn is_key_down(vk: u16) -> bool {
    let button = match vk {
        0x01 => Some(KeyButMask::BUTTON1),
        0x02 => Some(KeyButMask::BUTTON3),
        0x04 => Some(KeyButMask::BUTTON2),
        // Back and forward (X buttons 8 and 9) aren't in the pointer state.
        0x05 | 0x06 => return false,
        _ => None,
    };
    if let Some(button) = button {
        return pointer().is_some_and(|p| p.mask.contains(button));
    }
    let Some(x) = x() else { return false };
    let codes = keycodes(vk);
    if codes.is_empty() {
        return false;
    }
    let Some(keys) = x.conn.query_keymap().ok().and_then(|c| c.reply().ok()).map(|r| r.keys) else { return false };
    codes.iter().any(|&code| keys[code as usize / 8] & (1 << (code % 8)) != 0)
}

/// The keycodes `send_keys` pressed and hasn't released.
static PRESSED: Mutex<std::collections::BTreeSet<u8>> = Mutex::new(std::collections::BTreeSet::new());

/// Presses (`up` false) or releases keys, given as Windows virtual-key codes, with XTest: the
/// window in front gets them as from the keyboard. `gap`: time between two events. Returns how
/// many were sent.
pub fn send_keys(events: &[(u16, bool)], gap: Duration) -> usize {
    let Some(x) = x() else { return 0 };
    // In KDE mode the shortcuts are KWin's: no grab to wait for.
    if !crate::native_wayland() {
        wait_keyboard_free(x);
    }
    let mut sent = 0;
    for (i, &(vk, up)) in events.iter().enumerate() {
        if i > 0 && !gap.is_zero() {
            std::thread::sleep(gap);
        }
        let Some(&code) = keycodes(vk).first() else { continue };
        let fake = |kind| x.conn.xtest_fake_input(kind, code, x11rb::CURRENT_TIME, x.root, 0, 0, 0).is_ok();
        // KWin, which XWayland hands these to, drops the release of a key this device didn't press:
        // for one the user holds, the press goes first (the game, where it is down, sees nothing).
        if up && crate::native_wayland() && !PRESSED.lock().unwrap_or_else(|e| e.into_inner()).remove(&code) {
            fake(xproto::KEY_PRESS_EVENT);
            // Nor does XWayland then hear of the user letting it go: without the keyboard's own
            // device, it counts as let go now, else the overlay would be kept open for it.
            if !crate::evdev::has_keyboard() {
                crate::hooks::key(vk, false);
            }
        }
        if fake(if up { xproto::KEY_RELEASE_EVENT } else { xproto::KEY_PRESS_EVENT }) {
            sent += 1;
            if !up {
                PRESSED.lock().unwrap_or_else(|e| e.into_inner()).insert(code);
            }
        }
        let _ = x.conn.flush();
    }
    let _ = x.conn.get_input_focus().map(|c| c.reply());
    sent
}

/// A shortcut is an X key grab: while its key is held, X sends every key event, the faked ones
/// too, to the client that grabbed it (LazyPoe2's shortcut thread), not to the game. Waits for
/// that grab to end (the key released), up to a second: probing with a grab of our own, given
/// back at once, as X has no way to ask.
fn wait_keyboard_free(x: &X) {
    let deadline = std::time::Instant::now() + Duration::from_secs(1);
    loop {
        let status = x
            .conn
            .grab_keyboard(false, x.root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.status);
        match status {
            Some(xproto::GrabStatus::SUCCESS) => {
                let _ = x.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
                let _ = x.conn.flush();
                return;
            }
            Some(xproto::GrabStatus::ALREADY_GRABBED | xproto::GrabStatus::FROZEN)
                if std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => return, // Not viewable or no answer: sent as is.
        }
    }
}

// ---- Clipboard changes -------------------------------------------------------

static CLIPBOARD_WATCHED: AtomicBool = AtomicBool::new(false);

/// Starts counting clipboard changes (XFixes tells each new owner of the clipboard, without
/// reading it): the Linux side of Windows' clipboard sequence number.
pub fn start_clipboard_watch() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    std::thread::spawn(|| {
        let Some((conn, root)) = connect() else { return };
        let Some(clipboard) = intern(&conn, "CLIPBOARD") else { return };
        if conn.xfixes_query_version(5, 0).ok().and_then(|c| c.reply().ok()).is_none() {
            crate::log::line("no XFixes: the item copy waits a fixed time instead");
            return;
        }
        let Ok(window) = conn.generate_id() else { return };
        let made =
            conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new());
        let mask = SelectionEventMask::SET_SELECTION_OWNER
            | SelectionEventMask::SELECTION_WINDOW_DESTROY
            | SelectionEventMask::SELECTION_CLIENT_CLOSE;
        if made.is_err()
            || conn.xfixes_select_selection_input(window, clipboard, mask).is_err()
            || conn.flush().is_err()
        {
            return;
        }
        CLIPBOARD_WATCHED.store(true, Ordering::SeqCst);
        while let Ok(event) = conn.wait_for_event() {
            if let Event::XfixesSelectionNotify(e) = event {
                if !crate::native_wayland() {
                    crate::clipboard::changed();
                } else if e.owner != 0 && !is_window_managers(&conn, root, e.owner) {
                    crate::clipboard::copied_in_x();
                }
            }
        }
        CLIPBOARD_WATCHED.store(false, Ordering::SeqCst);
    });
}

/// The window is the window manager's own: KWin holds X's clipboard for the Wayland programs,
/// whose copies Klipper tells of.
fn is_window_managers(conn: &RustConnection, root: Window, window: Window) -> bool {
    let manager = intern(conn, "_NET_SUPPORTING_WM_CHECK")
        .and_then(|name| conn.get_property(false, root, name, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok())
        .and_then(|r| r.value32()?.next());
    // Windows made by one client differ only in these bits.
    let client = !conn.setup().resource_id_mask;
    manager.is_some_and(|manager| manager & client == window & client)
}

/// Every new copy is told of.
pub fn clipboard_watched() -> bool {
    start_clipboard_watch();
    CLIPBOARD_WATCHED.load(Ordering::SeqCst)
}

// ---- Keys and buttons, as they happen ------------------------------------------

/// Tells `hooks` of every key and mouse button, wherever they go. The keyboard and mouse are only
/// listened to (XInput's raw events). The middle, back and forward buttons are grabbed for the
/// time of asking: a click LazyPoe2 wants is kept from the game, the others are played again to
/// the window under the mouse, untouched. Left and right clicks are never held up, so a shortcut
/// on one of them reaches the game too. Runs until the X server goes.
pub fn run_input_events(ready: impl FnOnce(Result<(), String>)) {
    use x11rb::protocol::xinput::{self, ConnectionExt as _};
    const HELD_UP: [u8; 3] = [2, 8, 9];
    let connected = (|| {
        let (conn, root) = connect().ok_or("no X server")?;
        let version = conn.xinput_xi_query_version(2, 2).ok().and_then(|c| c.reply().ok());
        version.ok_or("no XInput 2")?;
        let wanted = xinput::XIEventMask::RAW_KEY_PRESS
            | xinput::XIEventMask::RAW_KEY_RELEASE
            | xinput::XIEventMask::RAW_BUTTON_PRESS
            | xinput::XIEventMask::RAW_BUTTON_RELEASE;
        let mask = xinput::EventMask { deviceid: xinput::Device::ALL_MASTER.into(), mask: vec![wanted] };
        let selected = conn.xinput_xi_select_events(root, &[mask]).map_err(|e| e.to_string())?;
        selected.check().map_err(|e| e.to_string())?;
        Ok::<_, String>((conn, root))
    })();
    let (conn, root) = match connected {
        Ok(c) => {
            ready(Ok(()));
            c
        }
        Err(e) => return ready(Err(e)),
    };
    let held_up: Vec<u8> = HELD_UP
        .into_iter()
        .filter(|&button| {
            let mask = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE;
            let (sync, own) = (GrabMode::SYNC, GrabMode::ASYNC);
            let (button, any) = (ButtonIndex::from(button), ModMask::ANY);
            let asked = conn.grab_button(false, root, mask, sync, own, x11rb::NONE, x11rb::NONE, button, any);
            asked.is_ok_and(|c| c.check().is_ok())
        })
        .collect();
    // The keys LazyPoe2 presses itself (XTest) come from a device of their own.
    let mut devices: std::collections::HashMap<u16, bool> = std::collections::HashMap::new();
    let mut injected = |id: u16| {
        *devices.entry(id).or_insert_with(|| {
            let info = conn.xinput_xi_query_device(id).ok().and_then(|c| c.reply().ok());
            info.is_some_and(|i| i.infos.iter().any(|d| String::from_utf8_lossy(&d.name).contains("XTEST")))
        })
    };
    while let Ok(event) = conn.wait_for_event() {
        match event {
            Event::XinputRawKeyPress(e) if !injected(e.sourceid) => {
                if let Some(vk) = virtual_key(e.detail) {
                    crate::hooks::key(vk, true);
                }
            }
            Event::XinputRawKeyRelease(e) if !injected(e.sourceid) => {
                if let Some(vk) = virtual_key(e.detail) {
                    crate::hooks::key(vk, false);
                }
            }
            Event::XinputRawButtonPress(e) if !injected(e.sourceid) => match e.detail {
                4..=7 => crate::hooks::wheel(),
                b if held_up.iter().any(|&h| h as u32 == b) => {} // Asked for below.
                b => {
                    crate::hooks::button(b as u8, true);
                }
            },
            Event::XinputRawButtonRelease(e) if !injected(e.sourceid) && !(4..=7).contains(&e.detail) => {
                crate::hooks::button(e.detail as u8, false);
            }
            Event::ButtonPress(e) => {
                let kept = crate::hooks::button(e.detail, true);
                let mode = if kept { xproto::Allow::ASYNC_POINTER } else { xproto::Allow::REPLAY_POINTER };
                let _ = conn.allow_events(mode, e.time);
                let _ = conn.flush();
            }
            _ => {}
        }
    }
}

/// The virtual key of a keycode, by what it types in the layout, else by its place.
fn virtual_key(keycode: u32) -> Option<u16> {
    let code = u8::try_from(keycode).ok()?;
    let typed = (0x30..=0x39).chain(0x41..=0x5A).chain(0xBA..=0xC0).chain(0xDB..=0xDE);
    typed.into_iter().find(|&vk| keycodes(vk).contains(&code)).or_else(|| crate::keys::vk(code.checked_sub(8)? as u16))
}

// ---- Screen capture -------------------------------------------------------------

/// The game window's pixels in this screen area, as BGRA (top row first). The game's own
/// window is read, so nothing over it (LazyPoe2's overlays) is in the picture.
pub fn capture_game(area: Rect) -> Result<Vec<u8>, String> {
    let x = x().ok_or("No X server.")?;
    let game = find_game_window().ok_or("The game window isn't found.")?;
    let origin = x
        .conn
        .translate_coordinates(game, x.root, 0, 0)
        .ok()
        .and_then(|c| c.reply().ok())
        .ok_or("The game window is gone.")?;
    let (gx, gy) = (area.left - origin.dst_x as i32, area.top - origin.dst_y as i32);
    capture_drawable(x, game, gx, gy, area.width, area.height)
        .or_else(|_| capture_drawable(x, x.root, area.left, area.top, area.width, area.height))
}

fn capture_drawable(x: &X, drawable: Window, left: i32, top: i32, width: i32, height: i32) -> Result<Vec<u8>, String> {
    let reply = x
        .conn
        .get_image(ImageFormat::Z_PIXMAP, drawable, left as i16, top as i16, width as u16, height as u16, !0)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| format!("Screen capture failed ({e:?})"))?;
    let pixels = width as usize * height as usize;
    if reply.data.len() < pixels * 4 {
        return Err(format!("Screen capture: unexpected format (depth {})", reply.depth));
    }
    // 24/32-bit TrueColor, 4 bytes a pixel: B, G, R, unused on a little-endian machine.
    let mut data = reply.data;
    data.truncate(pixels * 4);
    for alpha in data.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    Ok(data)
}

/// The screen as it is seen, whatever is on it.
#[cfg(test)]
pub fn capture_screen(area: Rect) -> Result<Vec<u8>, String> {
    let x = x().ok_or("No X server.")?;
    capture_drawable(x, x.root, area.left, area.top, area.width, area.height)
}

/// Moves the mouse there: no window takes it.
#[cfg(test)]
pub fn mouse_goes_through(left: i16, top: i16) -> bool {
    let Some(x) = x() else { return false };
    let _ = x.conn.warp_pointer(x11rb::NONE, x.root, 0, 0, 0, 0, left, top);
    pointer().is_some_and(|p| (p.root_x, p.root_y) == (left, top) && p.child == 0)
}

#[cfg(test)]
mod tests {
    /// What LazyPoe2 sees of this desktop: `cargo test x11_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn x11_probe() {
        println!("game window: {:?}", super::find_game_window());
        println!("game area: {:?}", super::game_client_rect().map(|r| (r.left, r.top, r.width, r.height)));
        println!("in front: {:?}", super::front());
        println!("cursor: {:?}", super::cursor_pos());
        let m = super::monitor_rect(0, 0);
        println!("monitor at 0,0: {},{} → {},{}", m.left, m.top, m.right, m.bottom);
        for (name, vk) in [("V", 0x56), ("C", 0x43), ("Ctrl", 0x11), ("Alt", 0x12), ("F5", 0x74), ("Escape", 0x1B)] {
            println!("{name}: keycodes {:?}, down {}", super::keycodes(vk), super::is_key_down(vk));
        }
        super::start_clipboard_watch();
        std::thread::sleep(std::time::Duration::from_millis(300));
        println!("clipboard watched: {}", super::clipboard_watched());
    }
}
