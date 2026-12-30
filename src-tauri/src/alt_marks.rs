//! Trial: the user's tier marks coloured on the game's own advanced tooltip, while Alt is held.
//!
//! One press of Alt by the user, one screenshot at most, and nothing else: no key is ever sent (to
//! the game nor to Windows), the clipboard is never touched, and Alt is only watched, never kept nor
//! delayed. Only with the game in front: at the press, just before the screenshot and before
//! drawing. Held down, Alt never reads twice; pressed elsewhere and held into the game, it does nothing.
//!
//! The colours are drawn in a window the mouse goes through, taken away as soon as Alt is released,
//! another key or a button is pressed, the mouse leaves the item and its tooltip, or the game is left.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, SelectObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNOACTIVATE, ShowWindow, ULW_ALPHA, UpdateLayeredWindow,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use crate::ocr::{self, Image};
use crate::win::{self, Rect};
use crate::{debug, labels, overlay, settings, tooltip};

/// Between the press and the screenshot: the time the game takes to show the advanced tooltip, and
/// a shortcut (Alt + V) to be typed whole, which cancels the read.
const WAIT: Duration = Duration::from_millis(180);
const POLL: Duration = Duration::from_millis(10);
/// How far the mouse may move over the item it was on, in pixels of a 1440 px high game: a third of a
/// stash cell. Further could be another item, whose tooltip takes the place of the one read.
const ITEM_REACH: f32 = 24.0;

/// Alt is down (left Alt: AltGr is a Ctrl + Alt).
static ALT_DOWN: AtomicBool = AtomicBool::new(false);
/// Goes up at each press and whenever the current one is over: only the current one may read or draw.
static SESSION: AtomicU64 = AtomicU64::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);

/// The tooltip read, waiting for its colours.
struct Pending {
    session: u64,
    /// On screen.
    place: Rect,
    image: Image,
    cursor: (i32, i32),
    scale: f32,
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

#[derive(Clone, Serialize)]
struct TooltipEvent {
    session: u64,
    window: String,
    tooltip: tooltip::Tooltip,
}

fn current(session: u64) -> bool {
    SESSION.load(Ordering::SeqCst) == session
}

/// A press starts a read: a real one (not a repeat), Alt alone, with the game in front.
fn may_start(was_down: bool, other_modifier: bool, game_in_front: bool) -> bool {
    !was_down && !other_modifier && game_in_front
}

/// The read goes on, or its colours stay: same press, Alt still held, the game still in front.
fn may_go_on(current: bool, alt_held: bool, game_in_front: bool) -> bool {
    current && alt_held && game_in_front
}

fn going_on(session: u64) -> bool {
    may_go_on(current(session), win::is_key_down(VK_MENU), win::is_game_focused())
}

/// From the keyboard hook: left Alt went down (its repeats too). Watched only.
pub fn alt_down(app: &AppHandle) {
    let was_down = ALT_DOWN.swap(true, Ordering::SeqCst);
    if was_down {
        return;
    }
    let other = [VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(win::is_key_down);
    if !may_start(was_down, other, win::is_game_focused()) {
        return;
    }
    let session = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || read(&app, session));
}

/// From the keyboard hook: left Alt went up.
pub fn alt_up() {
    ALT_DOWN.store(false, Ordering::SeqCst);
    cancel();
}

/// Ends the current press: from the hooks (another key, a button, the wheel) and before any other
/// screenshot. True when colours were on screen.
pub fn cancel() -> bool {
    SESSION.fetch_add(1, Ordering::SeqCst);
    SHOWN.load(Ordering::SeqCst)
}

fn read(app: &AppHandle, session: u64) {
    if !settings::current(app).tooltip_marks.enabled {
        return;
    }
    let pressed = Instant::now();
    while pressed.elapsed() < WAIT {
        std::thread::sleep(POLL);
        if !going_on(session) {
            return;
        }
    }
    // The price labels cover the whole game: they would be read too.
    if labels::shown() {
        return;
    }
    let Some(game) = win::game_client_rect() else { return };
    let cursor = win::cursor_pos();
    let scale = game.height as f32 / 1440.0;
    if !going_on(session) {
        return;
    }
    // The one screenshot of this press.
    let Ok(image) = ocr::capture(game) else { return };
    let Some((place, small, tiers)) = tooltip::find(&image, (cursor.0 - game.left, cursor.1 - game.top), scale) else {
        debug::line(format!("[alt] no tooltip to read ({} ms)", pressed.elapsed().as_millis()));
        return;
    };
    let on_screen = Rect { left: place.left + game.left, top: place.top + game.top, ..place };
    // A window of ours over it: our own text is never read.
    if overlay::covers(app, on_screen) || !current(session) {
        return;
    }
    let Ok(tooltip) = tooltip::read(&small, tiers) else { return };
    let count = tooltip.tiers.iter().filter(|t| t.tier.is_some()).count();
    debug::line(format!("[alt] tooltip read: {count} tiers ({} ms since the press)", pressed.elapsed().as_millis()));
    if !going_on(session) {
        return;
    }
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { session, place: on_screen, image: tooltip::part(&image, place), cursor, scale });
    let _ = app.emit("tooltip-read", TooltipEvent { session, window: overlay::current_label(app), tooltip });
}

/// A modifier's lines, in pixels of a 1440 px high game from the top of the tooltip.
#[derive(Clone, Debug, Deserialize)]
pub struct MarkedLine {
    top: f32,
    bottom: f32,
    color: String,
}
/// A tier label ("T1"), by its middle.
#[derive(Clone, Debug, Deserialize)]
pub struct MarkedLabel {
    y: f32,
    color: String,
}

/// Draws the colours decided by tooltip-marks.ts over the tooltip read, unless its press is over.
#[tauri::command]
pub fn show_tooltip_marks(session: u64, lines: Vec<MarkedLine>, labels: Vec<MarkedLabel>) {
    let pending = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take_if(|p| p.session == session);
    let Some(pending) = pending else { return };
    if (lines.is_empty() && labels.is_empty()) || !going_on(session) {
        return;
    }
    std::thread::spawn(move || {
        let picture = paint(&pending, &lines, &labels);
        show(&pending, picture);
    });
}

/// "#rrggbb"
fn color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// The text of each marked line and label drawn again in its colour, on the game's own letters, over a
/// faint veil on the line. Premultiplied BGRA, the size of the tooltip.
fn paint(p: &Pending, lines: &[MarkedLine], labels: &[MarkedLabel]) -> Vec<u8> {
    let (w, h, s) = (p.image.width, p.image.height, p.scale);
    let mut out = vec![0u8; (w * h * 4) as usize];
    // The game's cursor is in the screenshot: its shape isn't text.
    let (cx, cy) = (p.cursor.0 - p.place.left, p.cursor.1 - p.place.top);
    let on_cursor = |x: i32, y: i32| {
        let (dx, dy) = ((x - cx) as f32 / s, (y - cy) as f32 / s);
        (-6.0..=54.0).contains(&dx) && (-6.0..=70.0).contains(&dy)
    };
    let mut draw = |area: (f32, f32, f32, f32), hex: &str, veil: f32, dark: f32, bright: f32| {
        let Some([r, g, b]) = color(hex) else { return };
        let at = |v: f32, most: i32| ((v * s).round() as i32).clamp(0, most);
        for y in at(area.1, h)..at(area.3, h) {
            for x in at(area.0, w)..at(area.2, w) {
                let i = ((y * w + x) * 4) as usize;
                let level = p.image.pixels[i..i + 3].iter().copied().max().unwrap_or(0) as f32;
                let text = if on_cursor(x, y) { 0.0 } else { ((level - dark) / (bright - dark)).clamp(0.0, 1.0) };
                let alpha = veil.max(text);
                if alpha > 0.0 {
                    for (k, c) in [b, g, r].into_iter().enumerate() {
                        out[i + k] = (c as f32 * alpha).round() as u8;
                    }
                    out[i + 3] = (alpha * 255.0).round() as u8;
                }
            }
        }
    };
    let width = w as f32 / s;
    for line in lines {
        let (top, bottom) = (line.top + 1.0, line.bottom - 1.0);
        // The side columns get the veil only: "Prefix" and the tier keep their own colours.
        draw((6.0, top, 88.0, bottom), &line.color, 0.10, 256.0, 257.0);
        draw((88.0, top, width - 62.0, bottom), &line.color, 0.10, 95.0, 190.0);
        draw((width - 62.0, top, width - 6.0, bottom), &line.color, 0.10, 256.0, 257.0);
    }
    for label in labels {
        draw((width - 56.0, label.y - 9.0, width - 7.0, label.y + 11.0), &label.color, 0.0, 95.0, 160.0);
    }
    out
}

/// The mouse is still on the item it was on at the press, in the tooltip, or between the two.
fn still_there(mouse: (i32, i32), start: (i32, i32), tooltip: Rect, scale: f32) -> bool {
    let inside = |(x, y): (i32, i32)| x >= tooltip.left && y >= tooltip.top && x < tooltip.left + tooltip.width && y < tooltip.top + tooltip.height;
    if inside(mouse) {
        return true;
    }
    // The closest point of the tooltip, and the straight way to it.
    let door = (start.0.clamp(tooltip.left, tooltip.left + tooltip.width), start.1.clamp(tooltip.top, tooltip.top + tooltip.height));
    let (vx, vy) = ((door.0 - start.0) as f32, (door.1 - start.1) as f32);
    let (mx, my) = ((mouse.0 - start.0) as f32, (mouse.1 - start.1) as f32);
    let length = vx * vx + vy * vy;
    let along = if length > 0.0 { ((mx * vx + my * vy) / length).clamp(0.0, 1.0) } else { 0.0 };
    (mx - along * vx).hypot(my - along * vy) <= ITEM_REACH * scale
}

/// Shows the picture over the tooltip and takes it away when it must go. On its own thread: the
/// window belongs to it.
fn show(p: &Pending, picture: Vec<u8>) {
    let still = || going_on(p.session) && still_there(win::cursor_pos(), p.cursor, p.place, p.scale);
    in_window(p.place, &picture, still);
}

/// A window with this picture, on screen as long as `still` says: asked first right before it is shown.
fn in_window(place: Rect, picture: &[u8], still: impl Fn() -> bool) {
    let Rect { left, top, width, height } = place;
    assert_eq!(picture.len(), (width * height * 4) as usize);
    // SAFETY: plain window and GDI calls; the bitmap is exactly width × height × 4 bytes as asked, and
    // every handle made here is released before returning.
    unsafe {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let Ok(window) = CreateWindowExW(style, w!("STATIC"), w!(""), WS_POPUP, left, top, width, height, None, None, None, None) else {
            return;
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let memory = CreateCompatibleDC(None);
        if let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            std::ptr::copy_nonoverlapping(picture.as_ptr(), bits.cast::<u8>(), picture.len());
            let old = SelectObject(memory, bitmap.into());
            let size = SIZE { cx: width, cy: height };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let drawn = UpdateLayeredWindow(window, None, None, Some(&size), Some(memory), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            // The last look before showing: the press may be over since the read.
            if drawn.is_ok() && still() {
                SHOWN.store(true, Ordering::SeqCst);
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                debug::line("[alt] colours shown");
                stay(window, still);
                debug::line("[alt] colours hidden");
            }
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(memory);
        let _ = DestroyWindow(window);
        SHOWN.store(false, Ordering::SeqCst);
    }
}

fn stay(window: HWND, still: impl Fn() -> bool) {
    while still() {
        let mut message = MSG::default();
        // SAFETY: the messages of this thread's own window.
        unsafe {
            while PeekMessageW(&mut message, Some(window), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Rect = Rect { left: 1000, top: 200, width: 800, height: 400 };

    /// The code without its tests, whatever its line endings.
    fn shipped(file: &str) -> String {
        file.replace('\r', "").split("#[cfg(test)]").next().unwrap().to_string()
    }
    fn code() -> String {
        shipped(include_str!("alt_marks.rs"))
    }

    /// The user's rule: this feature never sends a key, nor touches the clipboard.
    #[test]
    fn sends_nothing_and_leaves_the_clipboard_alone() {
        for file in [code(), shipped(include_str!("tooltip.rs"))] {
            for never in ["SendInput", "keybd_event", "mouse_event", "PostMessage", "SendMessage", "item_copy", "chat_command", "arboard", "clipboard_win", "GetClipboard", "SetClipboard", "OpenClipboard", "BlockInput", "LRESULT"] {
                assert!(!file.contains(never), "{never}");
            }
        }
    }

    /// GGG's rule: one press of a key, one screenshot at most, and it isn't in a loop.
    #[test]
    fn one_screenshot_per_press() {
        assert_eq!(code().matches("ocr::capture(").count(), 1);
        let code = code();
        let read = code.split("fn read(app").nth(1).unwrap().split("\n}\n").next().unwrap();
        let after_wait = read.split("while pressed.elapsed()").nth(1).unwrap().split_once("\n    }\n").unwrap().1;
        assert!(after_wait.contains("ocr::capture(") && !after_wait.contains("while ") && !after_wait.contains("for ") && !after_wait.contains("loop"));
        // Checked right before it, and again before drawing.
        assert!(after_wait.split("ocr::capture(").next().unwrap().trim_end().ends_with("let Ok(image) =") && after_wait.split("ocr::capture(").next().unwrap().contains("if !going_on(session)"));
        assert!(code.split("fn show(").nth(1).unwrap().split("in_window(").next().unwrap().contains("going_on(p.session)"));
        assert!(code.split("fn in_window(").nth(1).unwrap().split("ShowWindow(window").next().unwrap().trim_end().ends_with("let _ =") && code.contains("if drawn.is_ok() && still() {"));
    }

    #[test]
    fn starts_on_a_real_press_of_alt_alone_in_the_game() {
        assert!(may_start(false, false, true));
        assert!(!may_start(true, false, true)); // a repeat of the held key
        assert!(!may_start(false, true, true)); // Ctrl + Alt, Shift + Alt, AltGr
        assert!(!may_start(false, false, false)); // another window, the game closed or minimised
    }

    /// Alt pressed in another program and held while coming back to the game: its repeats are not a press.
    #[test]
    fn alt_held_into_the_game_does_nothing_until_pressed_again() {
        let mut down = false;
        let mut press = |game: bool| may_start(std::mem::replace(&mut down, true), false, game);
        assert!(!press(false));
        assert!(!press(true));
        assert!(!press(true));
        down = false; // released
        assert!(may_start(std::mem::replace(&mut down, true), false, true));
    }

    #[test]
    fn stops_when_alt_the_press_or_the_game_goes() {
        assert!(may_go_on(true, true, true));
        assert!(!may_go_on(false, true, true)); // another key, a click, a new press
        assert!(!may_go_on(true, false, true));
        assert!(!may_go_on(true, true, false)); // Alt + Tab
    }

    #[test]
    fn the_mouse_may_go_from_the_item_to_its_tooltip_only() {
        let item = (900, 400);
        for ok in [(900, 400), (915, 410), (950, 405), (1000, 400), (1500, 580), (1799, 201)] {
            assert!(still_there(ok, item, HERE, 1.0), "{ok:?}");
        }
        for away in [(860, 400), (900, 450), (950, 440), (1900, 400), (1500, 700)] {
            assert!(!still_there(away, item, HERE, 1.0), "{away:?}");
        }
        // The item under its own tooltip.
        assert!(still_there((1100, 300), (1100, 300), HERE, 1.0));
        assert!(!still_there((900, 300), (1100, 300), HERE, 1.0));
    }

    #[test]
    fn paints_the_letters_only_where_asked() {
        // A tooltip 300 × 60, dark, with one bright pixel in the text and one in the tier column.
        let mut image = Image { width: 300, height: 60, pixels: vec![10; 300 * 60 * 4] };
        for (x, y) in [(150, 20), (260, 20), (150, 50)] {
            let i = (y * 300 + x) * 4;
            image.pixels[i..i + 3].fill(230);
        }
        let p = Pending { session: 0, place: Rect { left: 0, top: 0, width: 300, height: 60 }, image, cursor: (-500, 0), scale: 1.0 };
        let alpha = |out: &[u8], x: usize, y: usize| out[(y * 300 + x) * 4 + 3];
        let out = paint(&p, &[MarkedLine { top: 5.0, bottom: 35.0, color: "#00ff00".into() }], &[]);
        assert_eq!(alpha(&out, 150, 20), 255);
        assert!(alpha(&out, 260, 20) < 40 && alpha(&out, 100, 20) < 40 && alpha(&out, 100, 20) > 0);
        assert_eq!(alpha(&out, 150, 50), 0);
        let out = paint(&p, &[], &[MarkedLabel { y: 20.0, color: "#ffd700".into() }]);
        assert_eq!(&out[(20 * 300 + 260) * 4..][..4], [0, 0xd7, 0xff, 255]);
        assert_eq!(alpha(&out, 150, 20), 0);
        // A colour that isn't one draws nothing.
        assert!(paint(&p, &[], &[MarkedLabel { y: 20.0, color: "gold".into() }]).iter().all(|&v| v == 0));
    }

    /// Shows a real window for a moment at the top left of the screen: `cargo test real_window -- --ignored`.
    #[test]
    #[ignore]
    fn a_real_window_is_seen_lets_the_mouse_through_and_goes() {
        use std::cell::Cell;
        let place = Rect { left: 40, top: 40, width: 60, height: 40 };
        let picture = [61u8, 197, 255, 255].repeat(60 * 40);
        let front = win::foreground();
        let turns = Cell::new(0);
        in_window(place, &picture, || {
            turns.set(turns.get() + 1);
            if turns.get() == 15 {
                let seen = ocr::capture(place).unwrap();
                assert_eq!(&seen.pixels[..3], &[61, 197, 255]);
                assert_eq!(win::foreground(), front);
                // SAFETY: a plain question to Windows about a window handle.
                let class = unsafe {
                    let mut name = [0u16; 32];
                    let n = windows::Win32::UI::WindowsAndMessaging::GetClassNameW(HWND(win::window_at((60, 60)) as _), &mut name);
                    String::from_utf16_lossy(&name[..n as usize])
                };
                assert_ne!(class, "Static");
            }
            turns.get() < 20
        });
        assert_eq!(turns.get(), 20);
        std::thread::sleep(Duration::from_millis(60));
        assert_ne!(&ocr::capture(place).unwrap().pixels[..3], &[61, 197, 255]);
    }

    /// The colours over saved screenshots, to look at: after tooltip.rs's `reads_saved_tooltips`, with
    /// `MARKS_IN` (name → place, lines and labels) and `MARKS_OUT`, a folder for raw BGRA pictures.
    #[test]
    #[ignore]
    fn paints_saved_pictures() {
        let folder = std::env::var("TOOLTIP_IMAGES").expect("TOOLTIP_IMAGES");
        let marks: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("MARKS_IN").unwrap()).unwrap()).unwrap();
        for (name, m) in marks.as_object().unwrap() {
            let image = ocr::load(&std::fs::read(format!("{folder}/{name}.png")).unwrap()).unwrap();
            let n = |k: &str| m["place"][k].as_i64().unwrap() as i32;
            let place = Rect { left: n("x"), top: n("y"), width: n("width"), height: n("height") };
            let p = Pending { session: 0, place, image: tooltip::part(&image, place), cursor: (n("cx"), n("cy")), scale: m["scale"].as_f64().unwrap() as f32 };
            let out = paint(&p, &serde_json::from_value::<Vec<_>>(m["lines"].clone()).unwrap(), &serde_json::from_value::<Vec<_>>(m["labels"].clone()).unwrap());
            std::fs::write(format!("{}/{name}.bgra", std::env::var("MARKS_OUT").unwrap()), out).unwrap();
        }
    }
}
