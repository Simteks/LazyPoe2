//! KDE mode: LazyPoe2's overlay windows as layer-shell surfaces (gtk-layer-shell, loaded at run
//! time). A Wayland app can't place its windows or keep them above a fullscreen game; a layer
//! surface on the "overlay" layer is drawn above everything, where the app puts it, and never
//! takes the keyboard unless asked (the game keeps the focus, as with WS_EX_NOACTIVATE).
//! Positions are KWin's logical pixels, on the whole desktop.

use std::ffi::{c_char, c_int, c_void};
use std::sync::OnceLock;

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;

type Win = *mut c_void;

struct Lib {
    _lib: libloading::Library,
    is_supported: unsafe extern "C" fn() -> c_int,
    init: unsafe extern "C" fn(Win),
    set_layer: unsafe extern "C" fn(Win, c_int),
    set_anchor: unsafe extern "C" fn(Win, c_int, c_int),
    set_margin: unsafe extern "C" fn(Win, c_int, c_int),
    set_keyboard_mode: unsafe extern "C" fn(Win, c_int),
    set_monitor: unsafe extern "C" fn(Win, *mut c_void),
    set_namespace: unsafe extern "C" fn(Win, *const c_char),
}

const LAYER_OVERLAY: c_int = 3;
const EDGE_LEFT: c_int = 0;
const EDGE_TOP: c_int = 2;
const KEYBOARD_NONE: c_int = 0;
const KEYBOARD_ON_DEMAND: c_int = 2;

fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    LIB.get_or_init(|| {
        // SAFETY: loading gtk-layer-shell, a plain C library for the GTK 3 the app already uses;
        // the symbols are its documented functions with these signatures.
        unsafe {
            let lib = libloading::Library::new("libgtk-layer-shell.so.0").ok()?;
            macro_rules! f {
                ($name:literal) => {
                    *lib.get(concat!($name, "\0").as_bytes()).ok()?
                };
            }
            Some(Lib {
                is_supported: f!("gtk_layer_is_supported"),
                init: f!("gtk_layer_init_for_window"),
                set_layer: f!("gtk_layer_set_layer"),
                set_anchor: f!("gtk_layer_set_anchor"),
                set_margin: f!("gtk_layer_set_margin"),
                set_keyboard_mode: f!("gtk_layer_set_keyboard_mode"),
                set_monitor: f!("gtk_layer_set_monitor"),
                set_namespace: f!("gtk_layer_set_namespace"),
                _lib: lib,
            })
        }
    })
    .as_ref()
}

/// gtk-layer-shell is installed.
pub fn available() -> bool {
    lib().is_some()
}

fn raw(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget>)) -> Win {
    let gtk_window: &gtk::Window = window.upcast_ref();
    let ptr: *mut gtk::ffi::GtkWindow = gtk_window.to_glib_none().0;
    ptr.cast()
}

/// Makes the window a layer surface, once: before it is first on screen.
fn make(lib: &Lib, window: &(impl IsA<gtk::Window> + IsA<gtk::Widget>)) -> Result<(), String> {
    // SAFETY: plain gtk-layer-shell calls on a live GTK window, on GTK's thread.
    unsafe {
        if (lib.is_supported)() == 0 {
            return Err("the desktop doesn't offer layer-shell".into());
        }
        if window.is_realized() {
            window.unrealize();
        }
        let w = raw(window);
        (lib.init)(w);
        (lib.set_layer)(w, LAYER_OVERLAY);
        (lib.set_namespace)(w, c"lazypoe2".as_ptr());
        (lib.set_anchor)(w, EDGE_LEFT, 1);
        (lib.set_anchor)(w, EDGE_TOP, 1);
        (lib.set_keyboard_mode)(w, KEYBOARD_NONE);
    }
    Ok(())
}

/// Moves a layer surface: on the screen under (x, y), by margins from that screen's corner.
pub fn put(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget>), x: i32, y: i32) {
    let Some(lib) = lib() else { return };
    let Some(display) = gtk::gdk::Display::default() else { return };
    let Some(monitor) = display.monitor_at_point(x, y) else { return };
    let area = monitor.geometry();
    let w = raw(window);
    let monitor_ptr: *mut gtk::gdk::ffi::GdkMonitor = monitor.to_glib_none().0;
    // SAFETY: gtk-layer-shell calls on a live layer surface and monitor, on GTK's thread.
    unsafe {
        (lib.set_monitor)(w, monitor_ptr.cast());
        (lib.set_margin)(w, EDGE_LEFT, x - area.x());
        (lib.set_margin)(w, EDGE_TOP, y - area.y());
    }
}

/// Shows the window over everything, at that place, without taking the keyboard. `first`: it isn't
/// a layer surface yet.
pub fn show(
    window: &(impl IsA<gtk::Window> + IsA<gtk::Widget>),
    first: bool,
    (x, y): (i32, i32),
) -> Result<(), String> {
    let lib = lib().ok_or("gtk-layer-shell isn't installed")?;
    if first {
        make(lib, window)?;
    }
    put(window, x, y);
    window.show_all();
    Ok(())
}

/// A layer surface takes the GTK window's own size: Tauri's resize doesn't reach it.
pub fn resize(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget>), width: u32, height: u32) {
    window.set_size_request(width as i32, height as i32);
    window.resize(width as i32, height as i32);
}

/// Takes the keyboard (a box to type in got the focus) or leaves it.
pub fn keyboard(window: &(impl IsA<gtk::Window> + IsA<gtk::Widget>), on: bool) {
    let Some(lib) = lib() else { return };
    // SAFETY: a gtk-layer-shell call on a live window, on GTK's thread.
    unsafe { (lib.set_keyboard_mode)(raw(window), if on { KEYBOARD_ON_DEMAND } else { KEYBOARD_NONE }) };
    if on {
        window.present();
    }
}
