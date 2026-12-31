//! Tauri, with what upstream uses of it on Windows only: `hwnd()`, and windows over the game that
//! Tauri can't place, size or show on Linux (see `lazypoe2_platform::windows`). Everything else is
//! Tauri itself.

pub use real::*;

use std::collections::HashMap;
use std::ops::Deref;

use lazypoe2_platform::{kde, windows as own};
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use real::ipc::{CommandArg, CommandItem, InvokeError};

/// Tauri's window, with a Windows handle.
#[derive(Clone)]
pub struct WebviewWindow {
    window: real::WebviewWindow,
    id: isize,
}

/// What Tauri doesn't define on Linux.
fn missing(what: &str) -> Error {
    Error::Io(std::io::Error::other(what.to_string()))
}

impl From<real::WebviewWindow> for WebviewWindow {
    fn from(window: real::WebviewWindow) -> Self {
        let id = own::id_of(&window);
        Self { window, id }
    }
}

/// What isn't below is Tauri's.
impl Deref for WebviewWindow {
    type Target = real::WebviewWindow;
    fn deref(&self) -> &Self::Target {
        &self.window
    }
}

impl<'de> CommandArg<'de, Wry> for WebviewWindow {
    fn from_command(command: CommandItem<'de, Wry>) -> std::result::Result<Self, InvokeError> {
        real::WebviewWindow::from_command(command).map(Self::from)
    }
}

/// The parent of a file dialog.
impl HasWindowHandle for WebviewWindow {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        self.window.window_handle()
    }
}

impl HasDisplayHandle for WebviewWindow {
    fn display_handle(&self) -> std::result::Result<DisplayHandle<'_>, HandleError> {
        self.window.display_handle()
    }
}

impl WebviewWindow {
    pub fn hwnd(&self) -> Result<windows::Win32::Foundation::HWND> {
        Ok(windows::Win32::Foundation::HWND(self.id as _))
    }

    pub fn scale_factor(&self) -> Result<f64> {
        own::unit(&self.window).map_or_else(|| self.window.scale_factor(), Ok)
    }

    pub fn outer_position(&self) -> Result<PhysicalPosition<i32>> {
        if !own::is_layer(&self.window) {
            return self.window.outer_position();
        }
        own::layer_position(self.id).map(|(x, y)| PhysicalPosition::new(x, y)).ok_or_else(|| missing("not placed yet"))
    }

    pub fn outer_size(&self) -> Result<PhysicalSize<u32>> {
        if !own::is_layer(&self.window) {
            return self.window.outer_size();
        }
        own::layer_size(self.id).map(|(w, h)| PhysicalSize::new(w, h)).ok_or_else(|| missing("not sized yet"))
    }

    pub fn inner_size(&self) -> Result<PhysicalSize<u32>> {
        if own::is_layer(&self.window) { self.outer_size() } else { self.window.inner_size() }
    }

    pub fn set_position(&self, position: impl Into<Position>) -> Result<()> {
        let at = position.into().to_physical::<i32>(self.scale_factor()?);
        own::place(self.id, at.x, at.y).map_err(|e| missing(&e))
    }

    pub fn set_size(&self, size: impl Into<Size>) -> Result<()> {
        let size = size.into().to_physical::<u32>(self.scale_factor()?);
        own::resize(self.id, size.width, size.height).map_err(|e| missing(&e))
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(own::is_visible(self.id))
    }

    pub fn hide(&self) -> Result<()> {
        if own::hide(self.id) { Ok(()) } else { self.window.hide() }
    }

    pub fn set_focus(&self) -> Result<()> {
        if own::activate(self.id) { Ok(()) } else { self.window.set_focus() }
    }

    pub fn set_ignore_cursor_events(&self, ignore: bool) -> Result<()> {
        if own::ignore_mouse(self.id, ignore) { Ok(()) } else { Err(missing("the mouse can't go through this window")) }
    }

    /// The screens, in the unit this window is placed in.
    pub fn available_monitors(&self) -> Result<Vec<Monitor>> {
        if own::is_layer(&self.window) {
            let screens = kde::screens();
            return Ok(screens
                .iter()
                .map(|b| Monitor {
                    position: PhysicalPosition::new(b.left, b.top),
                    size: PhysicalSize::new((b.right - b.left) as u32, (b.bottom - b.top) as u32),
                    scale: 1.0,
                })
                .collect());
        }
        let monitors = self.window.available_monitors()?;
        Ok(monitors
            .iter()
            .map(|m| Monitor { position: *m.position(), size: *m.size(), scale: m.scale_factor() })
            .collect())
    }
}

pub struct Monitor {
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}

impl Monitor {
    pub fn position(&self) -> &PhysicalPosition<i32> {
        &self.position
    }
    pub fn size(&self) -> &PhysicalSize<u32> {
        &self.size
    }
    pub fn scale_factor(&self) -> f64 {
        self.scale
    }
}

/// Tauri's `Manager`, giving the windows above. Its methods that upstream doesn't use aren't here:
/// add them when the compiler asks for one.
pub trait Manager: real::Manager<Wry> {
    fn app_handle(&self) -> &AppHandle {
        real::Manager::app_handle(self)
    }

    fn get_webview_window(&self, label: &str) -> Option<WebviewWindow> {
        real::Manager::get_webview_window(self, label).map(WebviewWindow::from)
    }

    fn webview_windows(&self) -> HashMap<String, WebviewWindow> {
        real::Manager::webview_windows(self).into_iter().map(|(label, w)| (label, w.into())).collect()
    }

    fn state<T: Send + Sync + 'static>(&self) -> State<'_, T> {
        real::Manager::state(self)
    }

    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>> {
        real::Manager::try_state(self)
    }

    fn manage<T: Send + Sync + 'static>(&self, state: T) -> bool {
        real::Manager::manage(self, state)
    }

    fn path(&self) -> &path::PathResolver<Wry> {
        real::Manager::path(self)
    }

    fn config(&self) -> &Config {
        real::Manager::config(self)
    }
}

impl<T: real::Manager<Wry>> Manager for T {}

/// Tauri's builder, making the windows above.
pub struct WebviewWindowBuilder<'a, M: real::Manager<Wry>>(real::WebviewWindowBuilder<'a, Wry, M>);

macro_rules! same {
    ($($name:ident($type:ty)),+ $(,)?) => {$(
        pub fn $name(self, value: $type) -> Self {
            Self(self.0.$name(value))
        }
    )+};
}

impl<'a, M: real::Manager<Wry>> WebviewWindowBuilder<'a, M> {
    pub fn new(manager: &'a M, label: impl Into<String>, url: WebviewUrl) -> Self {
        Self(real::WebviewWindowBuilder::new(manager, label, url))
    }

    same!(
        title(&str),
        visible(bool),
        transparent(bool),
        decorations(bool),
        always_on_top(bool),
        skip_taskbar(bool),
        focused(bool),
        focusable(bool),
        resizable(bool),
        shadow(bool),
    );

    pub fn inner_size(self, width: f64, height: f64) -> Self {
        Self(self.0.inner_size(width, height))
    }

    pub fn min_inner_size(self, width: f64, height: f64) -> Self {
        Self(self.0.min_inner_size(width, height))
    }

    pub fn build(self) -> Result<WebviewWindow> {
        let window = self.0.build()?;
        let id = own::register(&window);
        Ok(WebviewWindow { window, id })
    }
}
