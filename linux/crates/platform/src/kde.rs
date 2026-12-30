//! KDE mode: what LazyPoe2 learns from KWin, Plasma's compositor. Wayland keeps apps from seeing
//! other windows or the cursor; a KWin script (loaded through KWin's own scripting interface)
//! sends them to LazyPoe2 over the session bus: where the game window is, whether it is in
//! front, the cursor position and the screens. Only the game's place and the windows' process
//! ids are sent, never another window's title.
//!
//! Shortcuts: a second script registers LazyPoe2's keys with KWin while they should be active
//! (the game in front…), and is unloaded otherwise: KWin then keeps them from the game, as
//! RegisterHotKey does on Windows, and other apps get them back.
//!
//! Clipboard changes: Klipper (Plasma's clipboard history) signals each new entry, without
//! LazyPoe2 reading the clipboard.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Deserialize;
use zbus::blocking::Connection;

use crate::{Bounds, Front, GameProcess, Rect};

const SERVICE: &str = "com.lazypoe2.app.Bridge";
const OBJECT: &str = "/Bridge";
const TRACKER: &str = "lazypoe2-tracker";
const SHORTCUTS: &str = "lazypoe2-shortcuts";
const FOCUS: &str = "lazypoe2-focus";
const RAISE: &str = "lazypoe2-raise";
const VEIL: &str = "lazypoe2-veil";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    pid: i64,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    /// Its window class is the game's, not only its title.
    by_class: bool,
    minimized: bool,
}

#[derive(Clone, Copy, Deserialize)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Windows {
    game: Option<Game>,
    /// The windows that look like the game's (title and size), for the log.
    #[serde(default)]
    candidates: String,
    active_pid: i64,
    game_active: bool,
    screens: Vec<Screen>,
}

static STATE: Mutex<Option<Windows>> = Mutex::new(None);
static CURSOR: Mutex<(i32, i32)> = Mutex::new((0, 0));
static CONNECTED: AtomicBool = AtomicBool::new(false);
static CONNECTION: OnceLock<Connection> = OnceLock::new();
/// Told the name of a shortcut pressed.
static ON_SHORTCUT: OnceLock<Box<dyn Fn(&str) + Send + Sync>> = OnceLock::new();

pub fn on_shortcut(f: impl Fn(&str) + Send + Sync + 'static) {
    let _ = ON_SHORTCUT.set(Box::new(f));
}

fn state() -> Windows {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// The service the KWin scripts call.
struct Bridge;

#[zbus::interface(name = "com.lazypoe2.app.Bridge")]
impl Bridge {
    /// The windows changed (JSON from the tracker script).
    fn windows(&self, json: &str) {
        match serde_json::from_str::<Windows>(json) {
            Ok(windows) => {
                if !CONNECTED.swap(true, Ordering::SeqCst) {
                    crate::log::line("KWin script connected");
                }
                let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
                if state.as_ref().is_none_or(|s| s.candidates != windows.candidates) && !windows.candidates.is_empty() {
                    crate::log::line(format!(
                        "game windows: {}; using {}",
                        windows.candidates,
                        windows.game.as_ref().map_or("none".into(), |g| format!("{}x{}", g.w, g.h))
                    ));
                }
                *state = Some(windows);
            }
            Err(e) => crate::log::line(format!("unexpected window report: {e}")),
        }
    }

    /// The cursor moved: "x,y" in logical pixels.
    fn cursor(&self, position: &str) {
        let mut parts = position.split(',').map(|p| p.trim().parse::<f64>().unwrap_or(0.0) as i32);
        if let (Some(x), Some(y)) = (parts.next(), parts.next()) {
            *CURSOR.lock().unwrap_or_else(|e| e.into_inner()) = (x, y);
        }
    }

    /// A LazyPoe2 shortcut was pressed (its name, from `set_shortcuts`).
    fn shortcut(&self, name: &str) {
        if let Some(f) = ON_SHORTCUT.get() {
            let name = name.to_string();
            std::thread::spawn(move || f(&name));
        }
    }
}

/// LazyPoe2's own folder for this session.
pub fn runtime_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("lazypoe2")
}

fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> Result<zbus::message::Message, String> {
    let conn = CONNECTION.get().ok_or("no session bus")?;
    conn.call_method(Some("org.kde.KWin"), path, Some(interface), method, body).map_err(|e| e.to_string())
}

fn unload(name: &str) {
    let _ = call("/Scripting", "org.kde.kwin.Scripting", "unloadScript", &(name,));
}

/// Loads and runs a KWin script (replacing one of the same name).
fn load(name: &str, source: &str) -> Result<(), String> {
    let dir = runtime_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{name}.js"));
    std::fs::write(&path, source).map_err(|e| e.to_string())?;
    unload(name);
    let reply = call("/Scripting", "org.kde.kwin.Scripting", "loadScript", &(path.to_string_lossy().as_ref(), name))?;
    let id: i32 = reply.body().deserialize().map_err(|e| e.to_string())?;
    if id < 0 {
        return Err(format!("KWin refused the script {name}"));
    }
    // Not /Scripting/Script{id}.run: KWin reuses the number of a script just unloaded, whose
    // object may still answer at that path (the new script then never runs). start() runs every
    // script loaded and not running yet.
    call("/Scripting", "org.kde.kwin.Scripting", "start", &())?;
    Ok(())
}

/// What the scripts share: how to call LazyPoe2, and which window is the game.
const COMMON: &str = r#"
const SVC = "com.lazypoe2.app.Bridge", OBJ = "/Bridge", IFACE = "com.lazypoe2.app.Bridge";
function hasGameClass(w) {
    const cls = ((w.resourceClass || "") + " " + (w.resourceName || "")).toLowerCase();
    return cls.indexOf("steam_app_2694490") >= 0 || cls.indexOf("pathofexile") >= 0;
}
function isGame(w) {
    return !!w && (w.caption === "Path of Exile 2" || hasGameClass(w));
}
function gameWindows() {
    return workspace.windowList().filter(isGame);
}
/// The game's main window: Proton can give the game's class to other windows too (small or
/// hidden ones), so the largest normal, shown one with the game's title wins.
function findGame() {
    let best = null, bestScore = -1;
    gameWindows().forEach(w => {
        const g = w.clientGeometry;
        const score = (w.caption === "Path of Exile 2" ? 4e9 : 0) + (w.normalWindow ? 2e9 : 0) + (w.minimized ? 0 : 1e9)
            + Math.round(g.width) * Math.round(g.height);
        if (score > bestScore) { best = w; bestScore = score; }
    });
    return best;
}
"#;

const TRACKER_SOURCE: &str = r#"
let last = "";
function report() {
    const game = findGame();
    const active = workspace.activeWindow;
    const g = game ? game.clientGeometry : null;
    const s = {
        game: game ? { pid: game.pid, x: Math.round(g.x), y: Math.round(g.y), w: Math.round(g.width), h: Math.round(g.height), byClass: hasGameClass(game), minimized: !!game.minimized } : null,
        activePid: active ? active.pid : 0,
        gameActive: !!(game && active === game),
        screens: workspace.screens.map(o => ({ x: Math.round(o.geometry.x), y: Math.round(o.geometry.y), w: Math.round(o.geometry.width), h: Math.round(o.geometry.height) })),
        candidates: gameWindows().map(w => JSON.stringify(String(w.caption)) + " " + Math.round(w.clientGeometry.width) + "x" + Math.round(w.clientGeometry.height)
            + (w.normalWindow ? "" : " (not normal)") + (w.minimized ? " (minimized)" : "")).join(", "),
    };
    const json = JSON.stringify(s);
    if (json !== last) {
        last = json;
        callDBus(SVC, OBJ, IFACE, "Windows", json);
    }
}
function watch(w) {
    w.captionChanged.connect(report);
    w.frameGeometryChanged.connect(report);
    w.minimizedChanged.connect(report);
}
workspace.windowList().forEach(watch);
workspace.windowAdded.connect(w => { watch(w); report(); });
workspace.windowRemoved.connect(report);
workspace.windowActivated.connect(report);
workspace.screensChanged.connect(report);
// The cursor: at most every 8 ms, but always on a screen's edge (the hot corner).
let sent = 0;
function cursor(always) {
    const p = workspace.cursorPos, now = Date.now();
    const edge = workspace.screens.some(o => p.x <= o.geometry.x + 2 || p.y <= o.geometry.y + 2 || p.x >= o.geometry.x + o.geometry.width - 3);
    if (!always && now - sent < 8 && !edge) return;
    sent = now;
    callDBus(SVC, OBJ, IFACE, "Cursor", Math.round(p.x) + "," + Math.round(p.y));
}
workspace.cursorPosChanged.connect(() => cursor(false));
report();
cursor(true); // Where it is now: known before the mouse first moves.
"#;

/// Starts the bridge: the service on the session bus, then the tracker script in KWin.
pub fn start() {
    let built = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.name(SERVICE))
        .and_then(|b| b.serve_at(OBJECT, Bridge))
        .and_then(|b| b.build());
    match built {
        Ok(conn) => {
            let _ = CONNECTION.set(conn);
        }
        Err(e) => {
            crate::log::line(format!("can't offer the bridge on the session bus: {e}"));
            return;
        }
    }
    // Leftovers of a run that didn't end cleanly.
    unload(SHORTCUTS);
    unload(FOCUS);
    unload(RAISE);
    unload(VEIL);
    let tracker = format!("{COMMON}{TRACKER_SOURCE}");
    if let Err(e) = load(TRACKER, &tracker) {
        crate::log::line(format!("KWin script not loaded: {e}"));
    }
    // Its first report can go to a LazyPoe2 just closed, still on the bus a moment: unanswered,
    // the script is loaded again (it reports what it sees when it starts).
    std::thread::spawn(move || {
        for _ in 0..5 {
            std::thread::sleep(Duration::from_secs(2));
            if CONNECTED.load(Ordering::SeqCst) {
                return;
            }
            let _ = load(TRACKER, &tracker);
        }
        crate::log::line("the KWin script doesn't answer");
    });
    std::thread::spawn(watch_klipper);
}

pub fn stop() {
    unload(SHORTCUTS);
    unload(FOCUS);
    unload(RAISE);
    unload(VEIL);
    unload(TRACKER);
}

pub fn connected() -> bool {
    CONNECTED.load(Ordering::SeqCst)
}

pub fn game_running() -> bool {
    state().game.is_some()
}

pub fn game_minimized() -> bool {
    state().game.is_some_and(|g| g.minimized)
}

pub fn game_process() -> Option<GameProcess> {
    state().game.map(|g| GameProcess { pid: g.pid as u32, by_class: g.by_class })
}

pub fn front() -> Front {
    let s = state();
    if s.game.is_some() && s.game_active { Front::Game } else { Front::Process(s.active_pid.max(0) as u32) }
}

pub fn game_client_rect() -> Option<Rect> {
    state().game.map(|g| Rect { left: g.x, top: g.y, width: g.w, height: g.h })
}

pub fn cursor_pos() -> (i32, i32) {
    *CURSOR.lock().unwrap_or_else(|e| e.into_inner())
}

fn bounds(s: &Screen) -> Bounds {
    Bounds { left: s.x, top: s.y, right: s.x + s.w, bottom: s.y + s.h }
}

/// The screen with this point on it.
pub fn screen_at(x: i32, y: i32) -> Option<Bounds> {
    let screens = state().screens;
    screens.iter().map(bounds).find(|b| x >= b.left && x < b.right && y >= b.top && y < b.bottom)
}

pub fn monitor_rect(x: i32, y: i32) -> Bounds {
    screen_at(x, y).or_else(|| state().screens.first().map(bounds)).unwrap_or_default()
}

/// Puts the game in front again.
pub fn focus_game() {
    activate(FOCUS, format!("{COMMON}\nconst g = findGame();\nif (g) workspace.activeWindow = g;\n"));
}

/// Puts one of LazyPoe2's own windows in front, by its title. Asking for the focus isn't enough:
/// KWin leaves a window that asks by itself behind a full-screen game. One just shown may only
/// reach KWin a moment later.
pub fn focus_own(title: &str) {
    let (pid, title) = (std::process::id(), serde_json::Value::from(title));
    let source = format!(
        "function raise(w) {{ if (w.pid === {pid} && w.caption === {title}) workspace.activeWindow = w; }}\n\
         workspace.windowList().forEach(raise);\nworkspace.windowAdded.connect(raise);\n"
    );
    activate(RAISE, source);
}

/// Runs a script for half a second.
fn activate(name: &'static str, source: String) {
    if let Err(e) = load(name, &source) {
        crate::log::line(format!("couldn't put a window in front: {e}"));
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        unload(name);
    });
}

/// Makes LazyPoe2's own windows transparent for a screenshot, or opaque again. They stay where they
/// are and keep the focus.
pub fn veil(on: bool) -> bool {
    let (pid, opacity) = (std::process::id(), if on { 0 } else { 1 });
    let source = format!("workspace.windowList().forEach(w => {{ if (w.pid === {pid}) w.opacity = {opacity}; }});\n");
    let loaded = load(VEIL, &source);
    if let Err(e) = &loaded {
        crate::log::line(format!("LazyPoe2's windows can't be left out of the screenshot: {e}"));
    }
    loaded.is_ok()
}

pub fn screens() -> Vec<Bounds> {
    state().screens.iter().map(bounds).collect()
}

/// The screens together: what a screenshot of the whole desktop shows.
pub fn desktop() -> Option<Bounds> {
    state().screens.iter().map(bounds).reduce(|a, b| Bounds {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
}

static SHORTCUTS_NOW: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The shortcuts KWin holds for LazyPoe2 (name, Qt key sequence such as "Alt+V"); none: the
/// shortcut script is unloaded and the keys are free again.
pub fn set_shortcuts(shortcuts: &[(String, String)]) {
    let mut now = SHORTCUTS_NOW.lock().unwrap_or_else(|e| e.into_inner());
    if now.as_slice() == shortcuts {
        return;
    }
    *now = shortcuts.to_vec();
    if shortcuts.is_empty() {
        unload(SHORTCUTS);
        return;
    }
    let mut source = String::from(COMMON);
    for (name, keys) in shortcuts {
        // The key sequence is part of the action's name: KWin remembers an action's keys, so a
        // changed key must be a new action.
        let action = serde_json::to_string(&format!("LazyPoe2 {name}")).unwrap_or_default();
        let name = serde_json::to_string(name).unwrap_or_default();
        let keys = serde_json::to_string(keys).unwrap_or_default();
        source.push_str(&format!(
            "registerShortcut({action}, {action}, {keys}, function () {{ callDBus(SVC, OBJ, IFACE, \"Shortcut\", {name}); }});\n"
        ));
    }
    if let Err(e) = load(SHORTCUTS, &source) {
        crate::log::line(format!("shortcuts not given to KWin: {e}"));
    }
}

static CLIPBOARD_WATCHED: AtomicBool = AtomicBool::new(false);

fn watch_klipper() {
    let Some(conn) = CONNECTION.get() else { return };
    let klipper = conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &("org.kde.klipper",),
        )
        .ok()
        .and_then(|m| m.body().deserialize::<bool>().ok())
        .unwrap_or(false);
    if !klipper {
        crate::log::line("Klipper isn't running: the item copy waits a fixed time instead");
        return;
    }
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.kde.klipper.klipper")
        .and_then(|b| b.member("clipboardHistoryUpdated"))
        .map(|b| b.build());
    let Ok(rule) = rule else { return };
    let Ok(messages) = zbus::blocking::MessageIterator::for_match_rule(rule, conn, None) else {
        crate::log::line("Klipper not watched: the item copy waits a fixed time instead");
        return;
    };
    CLIPBOARD_WATCHED.store(true, Ordering::SeqCst);
    for message in messages {
        if message.is_ok() {
            crate::clipboard::changed();
        }
    }
    CLIPBOARD_WATCHED.store(false, Ordering::SeqCst);
}

pub fn clipboard_watched() -> bool {
    CLIPBOARD_WATCHED.load(Ordering::SeqCst)
}
