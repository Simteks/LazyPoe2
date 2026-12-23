//! Tauri's global-shortcut plugin as upstream uses it. X11 mode: the plugin itself (key grabs).
//! KDE mode: the shortcuts are KWin's, given to it by a script (see `lazypoe2_platform::kde`).
//!
//! As the plugin is there from the start of the app to its end, it also starts and stops the
//! platform.

use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use lazypoe2_platform::{self as platform, kde, native_wayland};
pub use real::{Code, Error, Modifiers, Shortcut, ShortcutEvent, ShortcutState};
use tauri::plugin::{Plugin, TauriPlugin};
use tauri::{AppHandle, Manager, RunEvent, Wry};

type Handler = Arc<dyn Fn(&AppHandle, &Shortcut, ShortcutEvent) + Send + Sync>;

#[derive(Default)]
pub struct Builder {
    handler: Option<Handler>,
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_handler(
        mut self,
        handler: impl Fn(&AppHandle, &Shortcut, ShortcutEvent) + Send + Sync + 'static,
    ) -> Self {
        self.handler = Some(Arc::new(handler));
        self
    }

    pub fn build(self) -> LinuxPlugin {
        let plugin = (!native_wayland()).then(|| {
            let mut builder = real::Builder::new();
            if let Some(handler) = self.handler.clone() {
                builder = builder.with_handler(move |app, shortcut, event| handler(app, shortcut, event));
            }
            builder.build()
        });
        LinuxPlugin { plugin, handler: self.handler }
    }
}

pub struct LinuxPlugin {
    /// Tauri's own, in X11 mode.
    plugin: Option<TauriPlugin<Wry>>,
    handler: Option<Handler>,
}

impl Plugin<Wry> for LinuxPlugin {
    fn name(&self) -> &'static str {
        "global-shortcut"
    }

    fn initialize(&mut self, app: &AppHandle, config: serde_json::Value) -> Result<(), Box<dyn std::error::Error>> {
        app.manage(GlobalShortcut { app: app.clone() });
        if let Some(handler) = self.handler.clone() {
            let app = app.clone();
            kde::on_shortcut(move |name| {
                let pressed = held().iter().find(|s| s.to_string() == name).copied();
                if let Some(shortcut) = pressed {
                    handler(&app, &shortcut, ShortcutEvent { id: shortcut.id(), state: ShortcutState::Pressed });
                }
            });
        }
        platform::start(app);
        match &mut self.plugin {
            Some(plugin) => plugin.initialize(app, config),
            None => Ok(()),
        }
    }

    fn initialization_script(&self) -> Option<String> {
        let own = match &self.plugin {
            Some(plugin) => plugin.initialization_script().unwrap_or_default(),
            None => platform::windows::PAGE_SCRIPT.into(),
        };
        Some(format!("{own}\n{}", platform::windows::STYLE_SCRIPT))
    }

    fn on_event(&mut self, app: &AppHandle, event: &RunEvent) {
        if let Some(plugin) = &mut self.plugin {
            plugin.on_event(app, event);
        }
        if let RunEvent::Exit = event {
            platform::stop();
        }
    }
}

pub trait GlobalShortcutExt {
    fn global_shortcut(&self) -> &GlobalShortcut;
}

impl<T: Manager<Wry>> GlobalShortcutExt for T {
    fn global_shortcut(&self) -> &GlobalShortcut {
        self.state::<GlobalShortcut>().inner()
    }
}

pub struct GlobalShortcut {
    app: AppHandle,
}

impl GlobalShortcut {
    pub fn register(&self, shortcut: Shortcut) -> Result<(), Error> {
        if !native_wayland() {
            return real::GlobalShortcutExt::global_shortcut(&self.app).register(shortcut);
        }
        if keys(&shortcut).is_none() {
            return Err(Error::GlobalHotkey(format!("KWin has no name for the key {}", shortcut.key)));
        }
        let mut held = held();
        if !held.contains(&shortcut) {
            held.push(shortcut);
        }
        give_to_kwin();
        Ok(())
    }

    pub fn unregister(&self, shortcut: Shortcut) -> Result<(), Error> {
        if !native_wayland() {
            return real::GlobalShortcutExt::global_shortcut(&self.app).unregister(shortcut);
        }
        held().retain(|s| *s != shortcut);
        give_to_kwin();
        Ok(())
    }
}

/// KDE mode: the shortcuts KWin should hold now.
fn held() -> std::sync::MutexGuard<'static, Vec<Shortcut>> {
    static HELD: Mutex<Vec<Shortcut>> = Mutex::new(Vec::new());
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Upstream gives and takes shortcuts one by one, several at a time when the game comes to the
/// front; KWin gets them together, a moment later: each change is a script to load.
fn give_to_kwin() {
    static CHANGED: OnceLock<mpsc::Sender<()>> = OnceLock::new();
    let changed = CHANGED.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                while rx.recv_timeout(Duration::from_millis(15)).is_ok() {}
                let list: Vec<(String, String)> =
                    held().iter().filter_map(|s| Some((s.to_string(), keys(s)?))).collect();
                kde::set_shortcuts(&list);
            }
        });
        tx
    });
    let _ = changed.send(());
}

/// Qt's name for a shortcut's keys ("Alt+V", "Ctrl+Shift+F5"); None for a key it has none for.
fn keys(shortcut: &Shortcut) -> Option<String> {
    let code = shortcut.key.to_string();
    let code = code.as_str();
    let key = if let Some(letter) = code.strip_prefix("Key") {
        letter.to_string()
    } else if let Some(digit) = code.strip_prefix("Digit") {
        digit.to_string()
    } else if let Some(n) =
        code.strip_prefix("Numpad").filter(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    {
        format!("Num+{n}")
    } else if code.starts_with('F') && code[1..].parse::<u8>().is_ok() {
        code.to_string()
    } else {
        match code {
            "Escape" => "Esc",
            "Space" => "Space",
            "Tab" => "Tab",
            "Backspace" => "Backspace",
            "Enter" => "Return",
            "NumpadEnter" => "Num+Enter",
            "Delete" => "Del",
            "Insert" => "Ins",
            "Home" => "Home",
            "End" => "End",
            "PageUp" => "PgUp",
            "PageDown" => "PgDown",
            "ArrowLeft" => "Left",
            "ArrowRight" => "Right",
            "ArrowUp" => "Up",
            "ArrowDown" => "Down",
            "Pause" => "Pause",
            "PrintScreen" => "Print",
            "ScrollLock" => "ScrollLock",
            "Backquote" => "`",
            "Minus" => "-",
            "Equal" => "=",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "Backslash" => "\\",
            "Semicolon" => ";",
            "Quote" => "'",
            "Comma" => ",",
            "Period" => ".",
            "Slash" => "/",
            "NumpadAdd" => "Num++",
            "NumpadSubtract" => "Num+-",
            "NumpadMultiply" => "Num+*",
            "NumpadDivide" => "Num+/",
            _ => return None,
        }
        .to_string()
    };
    let mut text = String::new();
    for (modifier, qt) in [(Modifiers::CONTROL, "Ctrl+"), (Modifiers::ALT, "Alt+"), (Modifiers::SHIFT, "Shift+")] {
        if shortcut.mods.contains(modifier) {
            text.push_str(qt);
        }
    }
    Some(text + &key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_have_the_names_qt_gives_them() {
        let name = |text: &str| keys(&text.parse().unwrap());
        assert_eq!(name("ALT+KEYV").as_deref(), Some("Alt+V"));
        assert_eq!(name("CTRL+SHIFT+F5").as_deref(), Some("Ctrl+Shift+F5"));
        assert_eq!(name("ESCAPE").as_deref(), Some("Esc"));
        assert_eq!(name("CTRL+DIGIT1").as_deref(), Some("Ctrl+1"));
        assert_eq!(name("NUMPAD3").as_deref(), Some("Num+3"));
        assert_eq!(name("COMMA").as_deref(), Some(","));
    }
}
