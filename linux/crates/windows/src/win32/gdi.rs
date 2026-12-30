//! Screens, and the screen capture: upstream copies a part of the screen to a bitmap, then reads
//! the bitmap's pixels.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use lazypoe2_platform::{self as platform, text, text::Font};

use super::foundation::{COLORREF, HANDLE, HWND, POINT, RECT};
use super::number;
use crate::core::{BOOL, Error, PCWSTR, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HDC(isize);
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HBITMAP(isize);
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HFONT(isize);
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HGDIOBJ(isize);

impl From<HFONT> for HGDIOBJ {
    fn from(font: HFONT) -> Self {
        Self(font.0)
    }
}

impl From<HBITMAP> for HGDIOBJ {
    fn from(bitmap: HBITMAP) -> Self {
        Self(bitmap.0)
    }
}

/// The screen a point is on: the point.
#[derive(Clone, Copy, Debug)]
pub struct HMONITOR(POINT);

number!(
    ROP_CODE(u32),
    BI_COMPRESSION(u32),
    DIB_USAGE(u32),
    MONITOR_FROM_FLAGS(u32),
    FONT_CHARSET(u8),
    FONT_OUTPUT_PRECISION(u8),
    FONT_CLIP_PRECISION(u8),
    FONT_QUALITY(u8),
    BACKGROUND_MODE(u32),
    DRAW_TEXT_FORMAT(u32),
);
pub const DEFAULT_CHARSET: FONT_CHARSET = FONT_CHARSET(1);
pub const OUT_DEFAULT_PRECIS: FONT_OUTPUT_PRECISION = FONT_OUTPUT_PRECISION(0);
pub const CLIP_DEFAULT_PRECIS: FONT_CLIP_PRECISION = FONT_CLIP_PRECISION(0);
pub const ANTIALIASED_QUALITY: FONT_QUALITY = FONT_QUALITY(4);
pub const TRANSPARENT: BACKGROUND_MODE = BACKGROUND_MODE(1);
pub const DT_SINGLELINE: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(0x20);
pub const DT_CALCRECT: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(0x400);
pub const DT_NOPREFIX: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(0x800);
pub const SRCCOPY: ROP_CODE = ROP_CODE(0x00CC_0020);
pub const CAPTUREBLT: ROP_CODE = ROP_CODE(0x4000_0000);
pub const BI_RGB: BI_COMPRESSION = BI_COMPRESSION(0);
pub const DIB_RGB_COLORS: DIB_USAGE = DIB_USAGE(0);
pub const MONITOR_DEFAULTTONEAREST: MONITOR_FROM_FLAGS = MONITOR_FROM_FLAGS(2);

#[derive(Clone, Copy, Debug, Default)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [u32; 1],
}

pub const AC_SRC_OVER: u32 = 0;
pub const AC_SRC_ALPHA: u32 = 1;

#[derive(Clone, Copy, Debug, Default)]
pub struct BLENDFUNCTION {
    pub BlendOp: u8,
    pub BlendFlags: u8,
    pub SourceConstantAlpha: u8,
    pub AlphaFormat: u8,
}

pub unsafe fn ClientToScreen(window: HWND, point: *mut POINT) -> BOOL {
    if window.id() != platform::windows::GAME || point.is_null() {
        return false.into();
    }
    let Some(game) = platform::game_client_rect() else { return false.into() };
    // SAFETY: the caller's valid pointer.
    unsafe {
        (*point).x += game.left;
        (*point).y += game.top;
    }
    true.into()
}

pub unsafe fn MonitorFromPoint(point: POINT, _: MONITOR_FROM_FLAGS) -> HMONITOR {
    HMONITOR(point)
}

pub unsafe fn GetMonitorInfoW(monitor: HMONITOR, info: *mut MONITORINFO) -> BOOL {
    let bounds: RECT = platform::monitor_rect(monitor.0.x, monitor.0.y).into();
    // SAFETY: the caller's pointer, valid or null.
    let Some(info) = (unsafe { info.as_mut() }) else { return false.into() };
    info.rcMonitor = bounds;
    info.rcWork = bounds;
    true.into()
}

static NEXT: AtomicIsize = AtomicIsize::new(1);
#[derive(Default)]
struct Bitmap {
    width: i32,
    /// BGRA, top row first.
    pixels: Vec<u8>,
}
/// What a memory context draws on, and with.
#[derive(Clone, Copy, Default)]
struct Drawing {
    bitmap: isize,
    font: isize,
    color: COLORREF,
}
static BITMAPS: Mutex<Option<HashMap<isize, Bitmap>>> = Mutex::new(None);
static FONTS: Mutex<Option<HashMap<isize, Font>>> = Mutex::new(None);
static SELECTED: Mutex<Option<HashMap<isize, Drawing>>> = Mutex::new(None);

fn locked<K, V, R>(map: &Mutex<Option<HashMap<K, V>>>, f: impl FnOnce(&mut HashMap<K, V>) -> R) -> R {
    f(map.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

pub unsafe fn GetDC(_window: Option<HWND>) -> HDC {
    HDC(0)
}

pub unsafe fn ReleaseDC(_window: Option<HWND>, _dc: HDC) -> i32 {
    1
}

pub unsafe fn CreateCompatibleDC(_dc: Option<HDC>) -> HDC {
    HDC(NEXT.fetch_add(1, Ordering::SeqCst))
}

pub unsafe fn DeleteDC(dc: HDC) -> BOOL {
    locked(&SELECTED, |s| s.remove(&dc.0));
    true.into()
}

pub unsafe fn CreateCompatibleBitmap(_dc: HDC, _width: i32, _height: i32) -> HBITMAP {
    let bitmap = HBITMAP(NEXT.fetch_add(1, Ordering::SeqCst));
    locked(&BITMAPS, |b| b.insert(bitmap.0, Bitmap::default()));
    bitmap
}

/// A bitmap the caller writes itself, through `bits`: as long as it isn't deleted.
pub unsafe fn CreateDIBSection(
    _dc: Option<HDC>,
    info: *const BITMAPINFO,
    _: DIB_USAGE,
    bits: *mut *mut c_void,
    _section: Option<HANDLE>,
    _offset: u32,
) -> Result<HBITMAP> {
    // SAFETY: the caller's pointers, valid or null.
    let (Some(info), Some(bits)) = (unsafe { info.as_ref() }, unsafe { bits.as_mut() }) else {
        return Err(Error::new("no bitmap asked for"));
    };
    let header = &info.bmiHeader;
    // Upstream's only kind: 32 bits, top row first.
    if header.biBitCount != 32 || header.biWidth <= 0 || header.biHeight >= 0 {
        return Err(Error::new("no such bitmap on Linux"));
    }
    let mut pixels = vec![0u8; header.biWidth as usize * header.biHeight.unsigned_abs() as usize * 4];
    // Where the pixels are doesn't change when the vector moves into the map.
    *bits = pixels.as_mut_ptr().cast();
    let bitmap = HBITMAP(NEXT.fetch_add(1, Ordering::SeqCst));
    locked(&BITMAPS, |b| b.insert(bitmap.0, Bitmap { width: header.biWidth, pixels }));
    Ok(bitmap)
}

/// The pixels of the bitmap this memory context draws on.
pub(super) fn pixels_of(dc: HDC) -> Option<Vec<u8>> {
    let drawing = locked(&SELECTED, |s| s.get(&dc.0).copied())?;
    locked(&BITMAPS, |b| b.get(&drawing.bitmap).map(|b| b.pixels.clone()))
}

pub unsafe fn SelectObject(dc: HDC, object: HGDIOBJ) -> HGDIOBJ {
    let font = locked(&FONTS, |f| f.contains_key(&object.0));
    locked(&SELECTED, |s| {
        let drawing = s.entry(dc.0).or_default();
        HGDIOBJ(std::mem::replace(if font { &mut drawing.font } else { &mut drawing.bitmap }, object.0))
    })
}

pub unsafe fn DeleteObject(object: HGDIOBJ) -> BOOL {
    let font = locked(&FONTS, |f| f.remove(&object.0)).is_some();
    (locked(&BITMAPS, |b| b.remove(&object.0)).is_some() || font).into()
}

/// Only its height (negative: of the letters alone, the one way upstream asks for it) and its name count.
pub unsafe fn CreateFontW(
    height: i32,
    _width: i32,
    _escapement: i32,
    _orientation: i32,
    _weight: i32,
    _italic: u32,
    _underline: u32,
    _strike_out: u32,
    _: FONT_CHARSET,
    _: FONT_OUTPUT_PRECISION,
    _: FONT_CLIP_PRECISION,
    _: FONT_QUALITY,
    _pitch_and_family: u32,
    name: PCWSTR,
) -> HFONT {
    let font = HFONT(NEXT.fetch_add(1, Ordering::SeqCst));
    let made = Font { family: name.0.into(), height: height.saturating_abs().max(1) };
    locked(&FONTS, |f| f.insert(font.0, made));
    font
}

/// Never a background here: text is only drawn over what is there.
pub unsafe fn SetBkMode(_dc: HDC, _: BACKGROUND_MODE) -> i32 {
    TRANSPARENT.0 as i32
}

pub unsafe fn SetTextColor(dc: HDC, color: COLORREF) -> COLORREF {
    locked(&SELECTED, |s| std::mem::replace(&mut s.entry(dc.0).or_default().color, color))
}

/// Everything is drawn at once.
pub unsafe fn GdiFlush() -> BOOL {
    true.into()
}

/// One line, from the top left corner of `area`; with DT_CALCRECT, only its size. The text's height,
/// 0 when it can't be drawn.
pub unsafe fn DrawTextW(dc: HDC, words: &mut [u16], area: *mut RECT, how: DRAW_TEXT_FORMAT) -> i32 {
    // SAFETY: the caller's pointer, valid or null.
    let Some(area) = (unsafe { area.as_mut() }) else { return 0 };
    let words = String::from_utf16_lossy(words);
    let Some(drawing) = locked(&SELECTED, |s| s.get(&dc.0).copied()) else { return 0 };
    let Some(font) = locked(&FONTS, |f| f.get(&drawing.font).cloned()) else { return 0 };
    let Ok((width, height)) = text::size(&font, &words) else { return 0 };
    if how.0 & DT_CALCRECT.0 != 0 {
        (area.right, area.bottom) = (area.left + width, area.top + height);
        return height;
    }
    let (width, rows) = (width.min(area.right - area.left).max(0), height.min(area.bottom - area.top).max(0));
    let Ok(cover) = text::cover(&font, &words, width, rows) else { return 0 };
    // 0x00BBGGRR.
    let [red, green, blue, _] = drawing.color.0.to_le_bytes();
    locked(&BITMAPS, |b| {
        let Some(bitmap) = b.get_mut(&drawing.bitmap) else { return 0 };
        let (across, down) = (bitmap.width, (bitmap.pixels.len() / 4) as i32 / bitmap.width.max(1));
        // By the address its owner has too (CreateDIBSection).
        let pixels = bitmap.pixels.as_mut_ptr();
        for (i, &share) in cover.iter().enumerate() {
            let (x, y) = (area.left + i as i32 % width, area.top + i as i32 / width);
            if share == 0 || x < 0 || y < 0 || x >= across || y >= down {
                continue;
            }
            for (k, ink) in [blue, green, red].into_iter().enumerate() {
                // SAFETY: inside the bitmap, checked right above.
                let to = unsafe { &mut *pixels.add((y * across + x) as usize * 4 + k) };
                let share = u32::from(share);
                *to = ((u32::from(ink) * share + u32::from(*to) * (255 - share) + 127) / 255) as u8;
            }
        }
        height
    })
}

/// Only from the screen to the whole of a bitmap: a capture.
pub unsafe fn BitBlt(
    to: HDC,
    _x: i32,
    _y: i32,
    width: i32,
    height: i32,
    _from: Option<HDC>,
    left: i32,
    top: i32,
    _how: ROP_CODE,
) -> Result<()> {
    let bitmap =
        locked(&SELECTED, |s| s.get(&to.0).map(|d| d.bitmap)).ok_or_else(|| Error::new("no bitmap to draw on"))?;
    let pixels = platform::capture(platform::Rect { left, top, width, height }).map_err(Error::new)?;
    locked(&BITMAPS, |b| b.insert(bitmap, Bitmap { width, pixels }));
    Ok(())
}

pub unsafe fn GetDIBits(
    _dc: HDC,
    bitmap: HBITMAP,
    _first: u32,
    rows: u32,
    out: Option<*mut c_void>,
    info: *mut BITMAPINFO,
    _: DIB_USAGE,
) -> i32 {
    // SAFETY: the caller's pointer, valid or null.
    let (Some(out), Some(info)) = (out, unsafe { info.as_ref() }) else { return 0 };
    let size = info.bmiHeader.biWidth.max(0) as usize * rows as usize * 4;
    locked(&BITMAPS, |b| match b.get(&bitmap.0) {
        Some(Bitmap { pixels, .. }) if pixels.len() == size => {
            // SAFETY: as in Windows, the caller's buffer holds `rows` rows of the width it says.
            unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), out.cast(), size) };
            rows as i32
        }
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_in_a_bitmap_is_what_gets_shown() {
        let header = BITMAPINFOHEADER { biWidth: 3, biHeight: -2, biBitCount: 32, ..Default::default() };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let picture: Vec<u8> = (0..24).collect();
        let mut bits = std::ptr::null_mut();
        // SAFETY: the bitmap is 3 × 2 × 4 bytes, written before it is deleted.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, bitmap.into());
            std::ptr::copy_nonoverlapping(picture.as_ptr(), bits.cast::<u8>(), picture.len());
            assert_eq!(pixels_of(dc), Some(picture));
            SelectObject(dc, old);
            assert!(DeleteObject(bitmap.into()).as_bool());
            assert_eq!(pixels_of(dc), None);
        }
    }

    #[test]
    fn text_is_drawn_in_its_colour_inside_its_area_only() {
        let header = BITMAPINFOHEADER { biWidth: 80, biHeight: -40, biBitCount: 32, ..Default::default() };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let mut words: Vec<u16> = "MMMMMMMMMMMMMMMM".encode_utf16().collect();
        // SAFETY: plain calls on handles made here.
        let (size, pixels) = unsafe {
            let dc = CreateCompatibleDC(None);
            let (out, clip) = (OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS);
            let (charset, quality) = (DEFAULT_CHARSET, ANTIALIASED_QUALITY);
            let font = CreateFontW(-20, 0, 0, 0, 400, 0, 0, 0, charset, out, clip, quality, 0, PCWSTR("Segoe UI"));
            SelectObject(dc, font.into());
            let mut size = RECT::default();
            DrawTextW(dc, &mut words, &mut size, DT_CALCRECT | DT_SINGLELINE);
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            SelectObject(dc, bitmap.into());
            SetTextColor(dc, COLORREF(0x0000_80ff));
            let mut area = RECT { left: 10, top: 5, right: 60, bottom: 40 };
            DrawTextW(dc, &mut words, &mut area, DT_SINGLELINE);
            let pixels = pixels_of(dc).unwrap();
            assert!(DeleteObject(bitmap.into()).as_bool() && DeleteObject(font.into()).as_bool());
            let _ = DeleteDC(dc);
            (size, pixels)
        };
        assert!(size.right > 160 && (20..40).contains(&size.bottom), "{size:?}");
        let drawn: Vec<usize> = (0..80 * 40).filter(|i| pixels[i * 4..i * 4 + 3] != [0, 0, 0]).collect();
        assert!(drawn.len() > 100 && drawn.iter().all(|i| (10..60).contains(&(i % 80)) && i / 80 >= 5));
        assert!(drawn.iter().any(|i| pixels[i * 4..i * 4 + 3] == [0, 0x80, 0xff]));
    }
}
