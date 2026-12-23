//! The list of programs. Upstream looks in it for the game's, by its name, and for the parent of a
//! program: the game comes first, the only one named; then all the others, without a name.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use lazypoe2_platform as platform;

use super::foundation::HANDLE;
use super::number;
use crate::core::{Result, done};

number!(CREATE_TOOLHELP_SNAPSHOT_FLAGS(u32));
pub const TH32CS_SNAPPROCESS: CREATE_TOOLHELP_SNAPSHOT_FLAGS = CREATE_TOOLHELP_SNAPSHOT_FLAGS(2);

#[derive(Clone, Copy)]
pub struct PROCESSENTRY32W {
    pub dwSize: u32,
    pub th32ProcessID: u32,
    pub th32ParentProcessID: u32,
    pub szExeFile: [u16; 260],
}

impl Default for PROCESSENTRY32W {
    fn default() -> Self {
        Self { dwSize: 0, th32ProcessID: 0, th32ParentProcessID: 0, szExeFile: [0; 260] }
    }
}

/// The programs still to tell, of each open list; read only once the game wasn't the one looked for.
static LISTS: Mutex<BTreeMap<isize, Vec<u32>>> = Mutex::new(BTreeMap::new());

fn lists() -> std::sync::MutexGuard<'static, BTreeMap<isize, Vec<u32>>> {
    LISTS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn close(list: HANDLE) {
    lists().remove(&list.0);
}

pub unsafe fn CreateToolhelp32Snapshot(_: CREATE_TOOLHELP_SNAPSHOT_FLAGS, _process: u32) -> Result<HANDLE> {
    static NEXT: AtomicIsize = AtomicIsize::new(1);
    Ok(HANDLE(NEXT.fetch_add(1, Ordering::Relaxed)))
}

pub unsafe fn Process32FirstW(list: HANDLE, entry: *mut PROCESSENTRY32W) -> Result<()> {
    let Some(game) = platform::game_process() else {
        // SAFETY: as this function's own.
        return unsafe { Process32NextW(list, entry) };
    };
    // SAFETY: the caller's pointer, valid or null.
    let Some(entry) = (unsafe { entry.as_mut() }) else { return done(false) };
    // A window of Steam's app id is the game's, whatever Proton calls the process that made it.
    let name = if game.by_class {
        "PathOfExileSteam.exe".to_string()
    } else {
        platform::system::program(game.pid).unwrap_or_default()
    };
    fill(entry, game.pid, &name);
    Ok(())
}

pub unsafe fn Process32NextW(list: HANDLE, entry: *mut PROCESSENTRY32W) -> Result<()> {
    // SAFETY: the caller's pointer, valid or null.
    let Some(entry) = (unsafe { entry.as_mut() }) else { return done(false) };
    let Some(pid) = lists().entry(list.0).or_insert_with(platform::system::processes).pop() else { return done(false) };
    fill(entry, pid, "");
    Ok(())
}

fn fill(entry: &mut PROCESSENTRY32W, pid: u32, name: &str) {
    entry.th32ProcessID = pid;
    entry.th32ParentProcessID = platform::system::parent(pid).unwrap_or(0);
    entry.szExeFile = [0; 260];
    let end = entry.szExeFile.len() - 1;
    entry.szExeFile[..end].iter_mut().zip(name.encode_utf16()).for_each(|(to, c)| *to = c);
}
