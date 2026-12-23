//! The game's log (Client.txt), in Steam's libraries.
//!
//! Upstream builds its path with Windows' separators: the folder, then a single name,
//! `logs\Client.txt`. On Linux that is one file name with a backslash in it, so a folder of
//! LazyPoe2's own holds a link with exactly that name, to the real log.

use std::path::{Path, PathBuf};

const LOG_IN_LIBRARY: &str = "steamapps/common/Path of Exile 2/logs/Client.txt";

fn libraries(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| line.trim().strip_prefix("\"path\"")?.trim().strip_prefix('"')?.strip_suffix('"'))
        .map(PathBuf::from)
        .collect()
}

/// The log written to last, among Steam's libraries (native or Flatpak).
fn newest(home: &Path) -> Option<PathBuf> {
    let steams = [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"];
    let mut found: Vec<PathBuf> = Vec::new();
    for steam in steams.map(|s| home.join(s)) {
        let listed = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        found.extend(libraries(&listed));
        found.push(steam);
    }
    found
        .into_iter()
        .map(|library| library.join(LOG_IN_LIBRARY))
        .filter_map(|path| Some((std::fs::metadata(&path).ok()?.modified().ok()?, path)))
        .max()
        .map(|(_, path)| path)
}

fn link(dir: &Path, log: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let link = dir.join(r"logs\Client.txt");
    if std::fs::read_link(&link).is_ok_and(|to| to == log) {
        return Ok(());
    }
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(log, link)
}

/// The folder to give upstream as the game's; None when the game's log isn't found.
pub fn install_location() -> Option<PathBuf> {
    let log = newest(Path::new(&std::env::var_os("HOME")?))?;
    let dir = crate::kde::runtime_dir().join("game");
    link(&dir, &log).ok()?;
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_is_found_and_reached_by_upstreams_name() {
        let base = std::env::temp_dir().join(format!("lazypoe2-gamelog-{}", std::process::id()));
        let library = base.join("library");
        let log = library.join(LOG_IN_LIBRARY);
        std::fs::create_dir_all(log.parent().unwrap()).unwrap();
        std::fs::write(&log, "hello").unwrap();
        let steam = base.join("home/.local/share/Steam/steamapps");
        std::fs::create_dir_all(&steam).unwrap();
        let vdf = format!("\"0\"\n{{\n\t\"path\"\t\t\"{}\"\n}}", library.display());
        std::fs::write(steam.join("libraryfolders.vdf"), vdf).unwrap();

        let found = newest(&base.join("home")).unwrap();
        assert_eq!(found, log);
        let dir = base.join("run/game");
        link(&dir, &found).unwrap();
        link(&dir, &found).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(r"logs\Client.txt")).unwrap(), "hello");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
