use lazypoe2_platform as platform;

/// The local time.
pub struct SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}

pub unsafe fn GetLocalTime() -> SYSTEMTIME {
    let t = platform::system::local_time();
    SYSTEMTIME {
        wYear: t.year,
        wMonth: t.month,
        wDay: t.day,
        wHour: t.hour,
        wMinute: t.minute,
        wSecond: t.second,
        wMilliseconds: t.millisecond,
    }
}

pub unsafe fn GetClipboardSequenceNumber() -> u32 {
    platform::clipboard::sequence()
}
