//! All native access is confined to this adapter. No clipboard plugin or key injection.
use crate::clipboard::monitor::{allowed, Port, Probe, Read};
use std::{
    path::Path,
    ptr,
    sync::{Mutex, MutexGuard},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, GlobalFree, SetLastError, ERROR_SUCCESS, HWND},
    System::{
        DataExchange::*,
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::WindowsAndMessaging::GetWindowThreadProcessId,
};

const UNICODE_TEXT: u32 = 13;
const MAX_UNITS: usize = 256 * 1024;

pub(super) struct Native(pub usize);

// A delayed owner needs our original open to survive until it supplies the
// format. Never let a baseline check or restore open and close over that read.
static ACCESS: Mutex<()> = Mutex::new(());

pub(super) struct Open<T = NativeOpen> {
    // Fields drop in order. Close on the acquiring thread before unlocking.
    _handle: T,
    _lease: MutexGuard<'static, ()>,
}

impl<T> Open<T> {
    fn acquire_with(open: impl FnOnce() -> Option<T>) -> Option<Self> {
        // Never wait under the monitor. A failed sample leaves the baseline
        // unknown and a contended explicit write reports busy without queuing.
        let lease = ACCESS.try_lock().ok()?;
        Some(Self {
            _handle: open()?,
            _lease: lease,
        })
    }
}

pub(super) struct NativeOpen(());

impl Open {
    fn acquire(hwnd: HWND) -> Option<Self> {
        Self::acquire_with(|| {
            // SAFETY: the app holds the window throughout the write, null is valid for reads.
            if unsafe { OpenClipboard(hwnd) } != 0 {
                Some(NativeOpen(()))
            } else {
                None
            }
        })
    }
}
impl Drop for NativeOpen {
    fn drop(&mut self) {
        // SAFETY: constructed only after successful OpenClipboard on this thread.
        unsafe {
            CloseClipboard();
        }
    }
}

fn request_current<T>(port: &impl Port, probe: &Probe, request: impl FnOnce() -> T) -> Option<T> {
    if !probe.current(port) {
        return None;
    }
    let result = request();
    // A delayed renderer can return after a pause or policy change.
    probe.current(port).then_some(result)
}

// The owner may be a broker rather than the original application. Never guess
// from the foreground window and never persist its path or process ID.
fn owner_name() -> Option<String> {
    let mut pid = 0;
    let mut path = vec![0u16; 32768];
    let mut size = path.len() as u32;
    // SAFETY: pid and path remain valid for the duration of these calls.
    unsafe {
        let owner = GetClipboardOwner();
        if owner.is_null() || GetWindowThreadProcessId(owner, &mut pid) == 0 || pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
    }
    let value = String::from_utf16(path.get(..size as usize)?).ok()?;
    Some(Path::new(&value).file_stem()?.to_str()?.to_owned())
}

fn unsupported_format() -> bool {
    // Bitmap, DIB, file drop, DIBV5, registered rich text and opt-out markers.
    // Skip the whole offer, even when it has a Unicode fallback.
    unsafe {
        [2, 8, 15, 17]
            .iter()
            .any(|id| IsClipboardFormatAvailable(*id) != 0)
            || [
                c"HTML Format",
                c"Rich Text Format",
                c"PNG",
                c"ExcludeClipboardContentFromMonitorProcessing",
                c"CanIncludeInClipboardHistory",
                c"CanUploadToCloudClipboard",
            ]
            .iter()
            .any(|name| {
                let id = RegisterClipboardFormatA(name.as_ptr().cast());
                id == 0 || IsClipboardFormatAvailable(id) != 0
            })
    }
}

impl Port for Native {
    type Guard = Open;

    fn sequence(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn try_open(&self) -> Option<Open> {
        Open::acquire(ptr::null_mut())
    }

    fn confirmed_empty(&self, _guard: &Open) -> bool {
        // SAFETY: the clipboard is open. End of enumeration requires
        // ERROR_SUCCESS. Even one delayed format disqualifies zero.
        unsafe {
            SetLastError(ERROR_SUCCESS);
            EnumClipboardFormats(0) == 0 && GetLastError() == ERROR_SUCCESS
        }
    }

    fn read(&self, probe: &Probe) -> Read {
        if !probe.current(self) {
            return Read::Skip;
        }
        let Some(_guard) = self.try_open() else {
            return Read::Busy;
        };
        // A delayed sequence increment after CloseClipboard must not recapture our write.
        if !probe.current(self) || unsafe { GetClipboardOwner() } == self.0 as HWND {
            return Read::Skip;
        }
        if !probe.exclusions.is_empty() {
            if let Err(skip) = allowed(owner_name().as_deref(), &probe.exclusions) {
                return skip;
            }
        }
        // SAFETY: the clipboard stays open. Bound the slice by the allocation,
        // require a terminator, copy before unlock and never free system-owned data.
        unsafe {
            if IsClipboardFormatAvailable(UNICODE_TEXT) == 0 || unsupported_format() {
                return Read::Skip;
            }
            let Some(handle) = request_current(self, probe, || GetClipboardData(UNICODE_TEXT))
            else {
                return Read::Skip;
            };
            if handle.is_null() {
                return Read::Skip;
            }
            let units = (GlobalSize(handle) / 2).min(MAX_UNITS + 1);
            let value = GlobalLock(handle).cast::<u16>();
            if value.is_null() {
                return Read::Skip;
            }
            let view = std::slice::from_raw_parts(value, units);
            let copy = view
                .iter()
                .position(|c| *c == 0)
                .and_then(|len| String::from_utf16(&view[..len]).ok());
            GlobalUnlock(handle);
            copy.map_or(Read::Skip, Read::Text)
        }
    }

    fn write(&self, text: &str) -> Result<(), &'static str> {
        if text.contains('\0') || text.len() > MAX_UNITS || self.0 == 0 {
            return Err("unsupported");
        }
        let data: Vec<_> = text.encode_utf16().chain([0]).collect();
        let _guard = Open::acquire(self.0 as HWND).ok_or("busy")?;
        // SAFETY: allocate before emptying. On success ownership transfers to
        // Windows. Every failure after allocation frees our private buffer.
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
            if handle.is_null() {
                return Err("write");
            }
            let buffer = GlobalLock(handle).cast::<u16>();
            if buffer.is_null() {
                GlobalFree(handle);
                return Err("write");
            }
            ptr::copy_nonoverlapping(data.as_ptr(), buffer, data.len());
            GlobalUnlock(handle);
            if EmptyClipboard() == 0 || SetClipboardData(UNICODE_TEXT, handle).is_null() {
                GlobalFree(handle);
                return Err("write");
            }
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
