//! The local time, and what system this is.

pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millisecond: u16,
}

pub fn local_time() -> LocalTime {
    // SAFETY: clock_gettime() and localtime_r() with valid pointers; tm is plain data.
    let (t, nanoseconds) = unsafe {
        let mut now: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_REALTIME, &mut now);
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now.tv_sec, &mut tm);
        (tm, now.tv_nsec)
    };
    LocalTime {
        year: (t.tm_year + 1900) as u16,
        month: (t.tm_mon + 1) as u16,
        day: t.tm_mday as u16,
        hour: t.tm_hour as u16,
        minute: t.tm_min as u16,
        second: t.tm_sec as u16,
        millisecond: (nanoseconds / 1_000_000) as u16,
    }
}

/// The distribution's name (os-release).
pub fn name() -> String {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| "Linux".into())
}

/// The session, the desktop and LazyPoe2's mode there.
pub fn session() -> String {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| "?".into());
    format!("({} session, {} desktop; {})", var("XDG_SESSION_TYPE"), var("XDG_CURRENT_DESKTOP"), crate::describe())
}

pub fn kernel() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease").map(|s| s.trim().to_string()).unwrap_or_default()
}

/// The program of a process: the last part of its command's path, Windows' or Linux'
/// ("PathOfExileSteam.exe" for a game run by Proton).
pub fn program(pid: u32) -> Option<String> {
    let command = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let first = command.split(|&b| b == 0).next()?;
    let first = String::from_utf8_lossy(first);
    first.rsplit(['\\', '/']).next().map(str::to_string)
}

/// Every process running now.
pub fn processes() -> Vec<u32> {
    let Ok(list) = std::fs::read_dir("/proc") else { return Vec::new() };
    list.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect()
}

/// The process that started this one.
pub fn parent(pid: u32) -> Option<u32> {
    parent_in(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// From "pid (name) state parent …": the name may have spaces and brackets of its own.
fn parent_in(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_process_name_does_not_hide_its_parent() {
        assert_eq!(super::parent_in("42 (a) S 7 (b)) S 13 42 42 0"), Some(13));
        assert_eq!(super::parent(std::process::id()), Some(std::os::unix::process::parent_id()));
        assert!(super::processes().contains(&std::process::id()));
    }
}
