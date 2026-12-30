//! Lines added to LazyPoe2's own log (lazypoe2.log), marked [linux], so its diagnostic info has
//! them too. Lines written before the app runs wait until it does.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager};

static PATH: OnceLock<PathBuf> = OnceLock::new();
static WAITING: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn init(app: &AppHandle) {
    let Ok(dir) = app.path().app_log_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let _ = PATH.set(dir.join("lazypoe2.log"));
    for entry in WAITING.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        append(&entry);
    }
}

fn append(entry: &str) {
    let Some(path) = PATH.get() else { return };
    // One write, on a file opened for appending: never mixed with a line of upstream's log.
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(format!("{entry}\n").as_bytes());
    }
    // D's build: also in the copy of the log beside the program (src-tauri/src/log.rs), if any.
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from))
        && !dir.starts_with("/usr")
        && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(dir.join("lazypoe2.log"))
    {
        let _ = file.write_all(format!("{entry}\n").as_bytes());
    }
}

pub fn line(message: impl AsRef<str>) {
    let t = crate::system::local_time();
    let entry = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} [linux] {}",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        message.as_ref()
    );
    if cfg!(debug_assertions) {
        eprintln!("{entry}");
    }
    if PATH.get().is_some() {
        append(&entry);
    } else {
        WAITING.lock().unwrap_or_else(|e| e.into_inner()).push(entry);
    }
}
