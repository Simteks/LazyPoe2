//! KDE mode: which keys and mouse buttons are held, read from the input devices (/dev/input),
//! as GetAsyncKeyState does on Windows. Only when the user may read them (member of the `input`
//! group); otherwise nothing is held, and what needs it is left out (keep-open key, the click
//! outside the overlay, mouse buttons as shortcuts). Only the state of keys bound to LazyPoe2
//! is asked, when needed. The events themselves are only passed to the input hooks, as Windows
//! does with its own (hooks.rs): nothing typed is kept.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Right-hand Ctrl, Shift, Alt count for the plain ones.
fn codes(vk: u16) -> Vec<u16> {
    match vk {
        0x10 => vec![42, 54],
        0x11 => vec![29, 97],
        0x12 => vec![56, 100],
        _ => crate::keys::code(vk).into_iter().collect(),
    }
}

/// The readable input devices, without LazyPoe2's own virtual keyboard: what it presses isn't
/// pressed by the user.
fn open_all() -> Vec<(PathBuf, File)> {
    let Ok(dir) = std::fs::read_dir("/dev/input") else { return Vec::new() };
    dir.flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|e| {
            let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(e.path()).ok()?;
            (device_name(&file).as_deref() != Some(crate::uinput::NAME)).then(|| (e.path(), file))
        })
        .collect()
}

/// EVIOCGNAME: what the device calls itself.
fn device_name(file: &File) -> Option<String> {
    let mut name = [0u8; 128];
    let request = (2u64 << 30) | ((name.len() as u64) << 16) | ((b'E' as u64) << 8) | 0x06;
    // SAFETY: EVIOCGNAME writes at most `name.len()` bytes into the buffer.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request as _, name.as_mut_ptr()) };
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    (result >= 0).then(|| String::from_utf8_lossy(&name[..end]).into_owned())
}

struct Devices {
    files: Vec<File>,
    scanned: Instant,
}

static DEVICES: Mutex<Option<Devices>> = Mutex::new(None);

/// The readable input devices, found again every few seconds (a keyboard plugged in).
fn with_devices<R>(f: impl FnOnce(&[File]) -> R) -> R {
    let mut devices = DEVICES.lock().unwrap_or_else(|e| e.into_inner());
    if devices.as_ref().is_none_or(|d| d.scanned.elapsed() > Duration::from_secs(5)) {
        let files = open_all().into_iter().map(|(_, file)| file).collect();
        *devices = Some(Devices { files, scanned: Instant::now() });
    }
    f(devices.as_ref().map(|d| d.files.as_slice()).unwrap_or_default())
}

pub fn available() -> bool {
    with_devices(|files| !files.is_empty())
}

/// A keyboard is readable: a session often gives the user the mouse and media keys, but not it.
pub fn has_keyboard() -> bool {
    with_devices(|files| files.iter().any(is_keyboard))
}

/// EVIOCGBIT: the device has the keys A and left Alt.
fn is_keyboard(file: &File) -> bool {
    let mut bits = [0u8; 96];
    let request = (2u64 << 30) | ((bits.len() as u64) << 16) | ((b'E' as u64) << 8) | (0x20 + EV_KEY as u64);
    // SAFETY: EVIOCGBIT writes at most `bits.len()` bytes into the buffer.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request as _, bits.as_mut_ptr()) };
    result >= 0 && [30, 56].iter().all(|&key: &usize| bits[key / 8] & (1 << (key % 8)) != 0)
}

/// EVIOCGKEY: the device's keys held now, one bit per key code.
fn held_keys(file: &File) -> Option<[u8; 96]> {
    let mut bits = [0u8; 96];
    let request = (2u64 << 30) | ((bits.len() as u64) << 16) | ((b'E' as u64) << 8) | 0x18;
    // SAFETY: EVIOCGKEY writes at most `bits.len()` bytes into the buffer.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request as _, bits.as_mut_ptr()) };
    (result >= 0).then_some(bits)
}

pub fn is_down(vk: u16) -> bool {
    let wanted = codes(vk);
    if wanted.is_empty() {
        return false;
    }
    with_devices(|files| {
        files
            .iter()
            .filter_map(held_keys)
            .any(|bits| wanted.iter().any(|&c| bits[c as usize / 8] & (1 << (c % 8)) != 0))
    })
}

const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
/// REL_HWHEEL, REL_WHEEL.
const WHEELS: [u16; 2] = [6, 8];

/// Tells `hooks` of every key, mouse button and wheel turn. Wayland lets no program take one from
/// the others: what the hooks want kept from the game still reaches it (KWin keeps the keyboard
/// shortcuts themselves). Runs forever.
pub fn run_input_events() {
    let mut devices = open_all();
    let mut scanned = Instant::now();
    loop {
        // Devices plugged in since; those gone fail to read and are dropped below.
        if scanned.elapsed() > Duration::from_secs(5) {
            for (path, file) in open_all() {
                if !devices.iter().any(|(known, _)| *known == path) {
                    devices.push((path, file));
                }
            }
            scanned = Instant::now();
        }
        let mut waiting: Vec<libc::pollfd> = devices
            .iter()
            .map(|(_, file)| libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 })
            .collect();
        // SAFETY: an array of initialised pollfd, with its length.
        unsafe { libc::poll(waiting.as_mut_ptr(), waiting.len() as _, 5000) };
        let mut answers = waiting.iter().map(|w| w.revents);
        devices.retain_mut(|(_, file)| match answers.next() {
            None | Some(0) => true,
            Some(_) => read_events(file),
        });
    }
}

/// Passes on what the device has to tell; false once it is gone.
fn read_events(file: &mut File) -> bool {
    let mut buffer = [0u8; 24 * 64];
    match file.read(&mut buffer) {
        Ok(0) => false,
        Ok(length) => {
            buffer[..length].as_chunks::<24>().0.iter().for_each(pass_on);
            true
        }
        Err(e) => matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted),
    }
}

fn pass_on(event: &[u8; 24]) {
    // struct input_event: timeval (16 bytes), type, code, value.
    let kind = u16::from_ne_bytes([event[16], event[17]]);
    let code = u16::from_ne_bytes([event[18], event[19]]);
    let value = i32::from_ne_bytes([event[20], event[21], event[22], event[23]]);
    // value: 0 released, 1 pressed, 2 repeated.
    match (kind, code) {
        (EV_KEY, 0x110..=0x114) if value != 2 => {
            // Left, right, middle, back (side), forward (extra), as X numbers them.
            crate::hooks::button([1, 3, 2, 8, 9][(code - 0x110) as usize], value != 0);
        }
        (EV_KEY, _) => {
            if let Some(vk) = crate::keys::vk(code).filter(|&vk| vk > 0x06) {
                crate::hooks::key(vk, value != 0);
            }
        }
        (EV_REL, _) if WHEELS.contains(&code) => crate::hooks::wheel(),
        _ => {}
    }
}
