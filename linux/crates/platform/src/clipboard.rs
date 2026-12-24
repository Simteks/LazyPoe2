//! Windows' clipboard sequence number (goes up whenever anything is copied, known without reading
//! the clipboard), counted from XFixes (X11 mode) or Klipper (KDE mode), and the clipboard text.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Klipper says nothing of a copy of the text it already has: after a Ctrl + C of LazyPoe2, the
/// number moves by itself once this has passed without news, so the clipboard is still read (once).
const QUIET_COPY: Duration = Duration::from_millis(400);
/// The same when nothing tells of clipboard changes at all.
const BLIND_COPY: Duration = Duration::from_millis(200);
/// How long the news of LazyPoe2's own change may take to come.
const OWN_CHANGE: Duration = Duration::from_secs(1);

static SEQUENCE: AtomicU32 = AtomicU32::new(1);
/// A Ctrl + C was sent: when, and the number then.
static COPY_SENT: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
/// LazyPoe2 set the clipboard itself: that change, already counted, will be told of too.
static OWN: Mutex<Option<Instant>> = Mutex::new(None);

/// A watcher saw the clipboard change.
pub(crate) fn changed() {
    let own = OWN.lock().unwrap_or_else(|e| e.into_inner()).take();
    if own.is_none_or(|at| at.elapsed() > OWN_CHANGE) {
        SEQUENCE.fetch_add(1, Ordering::SeqCst);
    }
}

/// `told`: every copy of the window that got the keys is told of. The number then never moves by
/// itself: a copy that failed is known as such, and what was on the clipboard isn't taken for it.
pub(crate) fn keys_sent(events: &[(u16, bool)], told: bool) {
    const C: u16 = 0x43;
    if events.contains(&(C, false)) {
        let sent = (!told).then(|| (Instant::now(), SEQUENCE.load(Ordering::SeqCst)));
        *COPY_SENT.lock().unwrap_or_else(|e| e.into_inner()) = sent;
    }
}

/// KDE mode: an X11 program (the game) copied. Klipper tells of it too once the text has reached
/// the Wayland clipboard, which is the one read, unless it already had that very text: counted
/// here if Klipper stays silent.
pub(crate) fn copied_in_x() {
    const KLIPPER: Duration = Duration::from_millis(120);
    let before = SEQUENCE.load(Ordering::SeqCst);
    let at = Instant::now();
    while at.elapsed() < KLIPPER {
        if SEQUENCE.load(Ordering::SeqCst) != before {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    SEQUENCE.fetch_add(1, Ordering::SeqCst);
}

/// How long after a Ctrl + C the number moves by itself; None when every copy is told of.
fn silence() -> Option<Duration> {
    if crate::native_wayland() {
        Some(if crate::kde::clipboard_watched() { QUIET_COPY } else { BLIND_COPY })
    } else {
        (!crate::x11::clipboard_watched()).then_some(BLIND_COPY)
    }
}

fn after_silence(sent: &mut Option<(Instant, u32)>, now: u32, silence: Option<Duration>) -> bool {
    match (*sent, silence) {
        // Told of: nothing to make up for.
        (Some((_, then)), _) if then != now => {
            *sent = None;
            false
        }
        (Some((at, _)), Some(silence)) if at.elapsed() >= silence => {
            *sent = None;
            true
        }
        _ => false,
    }
}

pub fn sequence() -> u32 {
    let mut sent = COPY_SENT.lock().unwrap_or_else(|e| e.into_inner());
    if after_silence(&mut sent, SEQUENCE.load(Ordering::SeqCst), silence()) {
        SEQUENCE.fetch_add(1, Ordering::SeqCst);
    }
    SEQUENCE.load(Ordering::SeqCst)
}

/// Kept for the app's life: what a clipboard object put on the clipboard is gone once it is
/// dropped (unless a clipboard manager took it).
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut arboard::Clipboard) -> Result<R, arboard::Error>) -> Result<R, String> {
    let mut clipboard = CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner());
    if clipboard.is_none() {
        *clipboard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    f(clipboard.as_mut().ok_or("no clipboard")?).map_err(|e| e.to_string())
}

pub fn text() -> Result<String, String> {
    with(|c| c.get_text())
}

pub fn set_text(text: &str) -> Result<(), String> {
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    SEQUENCE.fetch_add(1, Ordering::SeqCst);
    with(|c| c.set_text(text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_nobody_told_of_still_moves_the_number_once() {
        let long_ago = Instant::now() - Duration::from_secs(1);
        let mut sent = Some((long_ago, 5));
        assert!(after_silence(&mut sent, 5, Some(QUIET_COPY)));
        assert!(!after_silence(&mut sent, 6, Some(QUIET_COPY)));
        // Told of meanwhile, too early, or every copy is told of: left alone.
        assert!(!after_silence(&mut Some((long_ago, 5)), 6, Some(QUIET_COPY)));
        assert!(!after_silence(&mut Some((Instant::now(), 5)), 5, Some(QUIET_COPY)));
        assert!(!after_silence(&mut Some((long_ago, 5)), 5, None));
    }

    #[test]
    fn its_own_change_counts_once() {
        let before = SEQUENCE.load(Ordering::SeqCst);
        *OWN.lock().unwrap() = Some(Instant::now());
        SEQUENCE.fetch_add(1, Ordering::SeqCst);
        changed(); // The watcher tells of it.
        assert_eq!(SEQUENCE.load(Ordering::SeqCst), before + 1);
        changed(); // Someone else's.
        assert_eq!(SEQUENCE.load(Ordering::SeqCst), before + 2);
    }
}
