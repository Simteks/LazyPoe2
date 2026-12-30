//! A picture drawn over the game for a moment (Windows' layered windows with an alpha channel): no
//! page in it, never focused, and the mouse goes through it. X11 mode: a window the window manager
//! leaves alone. KDE mode: a layer surface, as the overlays (layer.rs). Placed and sized in the
//! mode's own pixels (see `Rect`), like the screen captures it is drawn from.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use gtk::cairo;
use gtk::glib;
use gtk::prelude::*;

use crate::{Rect, layer, native_wayland};

/// Far from the handles of the other windows (windows.rs).
const FIRST: isize = 0x4000_0000;
static NEXT: AtomicIsize = AtomicIsize::new(FIRST);

struct Picture {
    window: gtk::Window,
    place: Rect,
}

thread_local! {
    /// Only on GTK's thread, as all of GTK.
    static PICTURES: RefCell<BTreeMap<isize, Picture>> = const { RefCell::new(BTreeMap::new()) };
}

/// The handle is a picture's.
pub fn is_picture(id: isize) -> bool {
    (FIRST..NEXT.load(Ordering::SeqCst)).contains(&id)
}

/// Runs `f` on GTK's thread and waits for it.
fn on_main<R: Send + 'static>(f: impl FnOnce() -> Result<R, String> + Send + 'static) -> Result<R, String> {
    if !gtk::is_initialized() {
        return Err("GTK isn't running".into());
    }
    if gtk::is_initialized_main_thread() {
        return f();
    }
    let (tx, rx) = mpsc::channel();
    let mut f = Some(f);
    // Not `MainContext::invoke`: between two turns of GTK's loop, it would run it on this thread.
    // Not `Priority::HIGH`: it would run while GTK's Wayland source, of default priority, is about to
    // read, and showing a layer surface then waits for that read for ever.
    glib::source::idle_add_full(glib::Priority::DEFAULT, move || {
        if let Some(f) = f.take() {
            let _ = tx.send(f());
        }
        glib::ControlFlow::Break
    });
    rx.recv_timeout(Duration::from_secs(2)).map_err(|_| "GTK didn't answer".to_string())?
}

fn with<R>(id: isize, f: impl FnOnce(&Picture) -> Result<R, String>) -> Result<R, String> {
    PICTURES.with_borrow(|all| all.get(&id).ok_or_else(|| "no such picture".to_string()).and_then(f))
}

/// A picture's window, not shown yet.
pub fn create(place: Rect) -> Result<isize, String> {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let made = on_main(move || {
        // A layer surface can't be a popup, and only a popup is left alone by X's window managers.
        let kind = if native_wayland() { gtk::WindowType::Toplevel } else { gtk::WindowType::Popup };
        let window = gtk::Window::new(kind);
        let screen = WidgetExt::screen(&window).ok_or("no screen")?;
        let visual = screen.rgba_visual().filter(|_| screen.is_composited());
        window.set_visual(Some(&visual.ok_or("the desktop doesn't draw see-through windows")?));
        window.set_app_paintable(true);
        window.set_decorated(false);
        window.set_accept_focus(false);
        PICTURES.with_borrow_mut(|all| all.insert(id, Picture { window, place }));
        Ok(id)
    });
    if made.is_err() {
        // Late rather than never made: it doesn't stay.
        destroy(id);
    }
    made
}

/// What it shows: premultiplied BGRA, top row first, the size it was made with.
pub fn draw(id: isize, pixels: Vec<u8>) -> Result<(), String> {
    on_main(move || {
        with(id, |p| {
            let (w, h) = (p.place.width, p.place.height);
            // Cairo's ARGB32 is a number: these bytes, on a little-endian machine.
            let surface = cairo::ImageSurface::create_for_data(pixels, cairo::Format::ARgb32, w, h, w * 4)
                .map_err(|e| e.to_string())?;
            let scale = page_scale(&p.window) as f64;
            surface.set_device_scale(scale, scale);
            p.window.connect_draw(move |_, context| {
                context.set_operator(cairo::Operator::Source);
                let _ = context.set_source_surface(&surface, 0.0, 0.0).and_then(|()| context.paint());
                glib::Propagation::Stop
            });
            p.window.queue_draw();
            Ok(())
        })
    })
}

/// Screen pixels for one of GTK's (GDK_SCALE): in KDE mode, places are already in GTK's.
fn page_scale(window: &gtk::Window) -> i32 {
    if native_wayland() { 1 } else { window.scale_factor().max(1) }
}

pub fn show(id: isize) -> Result<(), String> {
    on_main(move || {
        with(id, |p| {
            let (window, scale) = (&p.window, page_scale(&p.window));
            let size = |v: i32| (v + scale - 1) / scale;
            // Kept by GTK for when the window is made: the mouse never meets it.
            window.input_shape_combine_region(Some(&cairo::Region::create()));
            layer::resize(window, size(p.place.width) as u32, size(p.place.height) as u32);
            if native_wayland() {
                return layer::show(window, true, (p.place.left, p.place.top));
            }
            window.move_(p.place.left / scale, p.place.top / scale);
            window.show_all();
            Ok(())
        })
    })
}

pub fn hide(id: isize) -> bool {
    on_main(move || with(id, |p| Ok(p.window.hide()))).is_ok()
}

pub fn is_visible(id: isize) -> bool {
    on_main(move || with(id, |p| Ok(p.window.is_visible()))).unwrap_or(false)
}

pub fn destroy(id: isize) -> bool {
    on_main(move || {
        let picture = PICTURES.with_borrow_mut(|all| all.remove(&id)).ok_or("no such picture")?;
        // SAFETY: made here, and nothing else holds it.
        unsafe { picture.window.destroy() };
        Ok(())
    })
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On an X server with a compositing manager: `cargo test real_picture -- --ignored`.
    #[test]
    #[ignore]
    fn a_real_picture_is_seen_lets_the_mouse_through_and_goes() {
        gtk::init().unwrap();
        let place = Rect { left: 40, top: 40, width: 60, height: 40 };
        let used = std::thread::spawn(move || {
            let settle = || std::thread::sleep(Duration::from_millis(300));
            let seen = || crate::x11::capture_screen(place).unwrap()[..3].to_vec();
            let id = create(place).unwrap();
            draw(id, [61u8, 197, 255, 255].repeat(60 * 40)).unwrap();
            assert!(is_picture(id) && !is_visible(id));
            settle();
            assert_ne!(seen(), [61, 197, 255]);
            show(id).unwrap();
            settle();
            assert!(is_visible(id));
            assert_eq!(seen(), [61, 197, 255]);
            assert!(crate::x11::mouse_goes_through(60, 60));
            assert!(destroy(id) && !is_visible(id) && !destroy(id));
            settle();
            assert_ne!(seen(), [61, 197, 255]);
        });
        while !used.is_finished() {
            gtk::main_iteration_do(false);
            std::thread::sleep(Duration::from_millis(2));
        }
        used.join().unwrap();
    }

    /// On Plasma Wayland (`LAZYPOE2_BACKEND=kde`): `cargo test layer_picture -- --ignored`. GTK's own
    /// loop must run, asleep between two calls, as in the app.
    #[test]
    #[ignore]
    fn a_layer_picture_shown_from_another_thread_leaves_gtk_running() {
        crate::prepare();
        assert!(native_wayland(), "not in KDE mode");
        gtk::init().unwrap();
        std::thread::spawn(|| {
            let once = || -> Result<(), String> {
                let id = create(Rect { left: 40, top: 40, width: 60, height: 40 })?;
                draw(id, [61u8, 197, 255, 255].repeat(60 * 40))?;
                std::thread::sleep(Duration::from_millis(30));
                show(id)?;
                std::thread::sleep(Duration::from_millis(30));
                if is_visible(id) && destroy(id) { Ok(()) } else { Err("not shown, or not taken away".into()) }
            };
            if let Err(e) = (0..20).try_for_each(|_| once()) {
                // GTK's thread may be stuck: it can't fail the test itself.
                eprintln!("{e}");
                std::process::exit(1);
            }
            glib::idle_add_once(gtk::main_quit);
        });
        gtk::main();
    }
}
