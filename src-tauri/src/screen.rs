use crate::{error, Result};
use std::{ptr, slice};
use windows::Win32::{
    Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
    Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
        ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
        HBITMAP, HDC, SRCCOPY,
    },
    System::{
        DataExchange::{
            CloseClipboard, CountClipboardFormats, EmptyClipboard, GetClipboardData, OpenClipboard,
            SetClipboardData,
        },
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
    },
    UI::{
        HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        },
        WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
        },
    },
};

const MAX_DESKTOP_PIXELS: i64 = 48_000_000;
const CF_DIB: u32 = 8;

pub(crate) struct Desktop {
    pub width: u32,
    pub height: u32,
    pub bgrx: Vec<u8>,
}

struct ThreadDpi(DPI_AWARENESS_CONTEXT);
impl Drop for ThreadDpi {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

struct ScreenDc(HDC);
impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0) };
    }
}

struct MemoryDc(HDC);
impl Drop for MemoryDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

pub(crate) fn capture() -> Result<Desktop> {
    let _dpi = ThreadDpi(unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
    });
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let pixels = i64::from(width) * i64::from(height);
    if width <= 0 || height <= 0 || pixels > MAX_DESKTOP_PIXELS {
        return Err("The desktop is unavailable or exceeds the 48 megapixel capture limit".into());
    }
    let desktop = ScreenDc(unsafe { GetDC(None) });
    if desktop.0.is_invalid() {
        return Err("Windows could not access the desktop".into());
    }
    let memory = MemoryDc(unsafe { CreateCompatibleDC(Some(desktop.0)) });
    if memory.0.is_invalid() {
        return Err("Windows could not allocate a desktop capture surface".into());
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = ptr::null_mut();
    let bitmap = Bitmap(
        unsafe { CreateDIBSection(Some(desktop.0), &info, DIB_RGB_COLORS, &mut bits, None, 0) }
            .map_err(error)?,
    );
    if bits.is_null() {
        return Err("Windows did not return desktop image data".into());
    }
    let previous = unsafe { SelectObject(memory.0, bitmap.0.into()) };
    if previous.is_invalid() {
        return Err("Windows could not select the desktop capture surface".into());
    }
    let result = unsafe {
        let result = BitBlt(
            memory.0,
            0,
            0,
            width,
            height,
            Some(desktop.0),
            left,
            top,
            SRCCOPY | CAPTUREBLT,
        );
        let flushed = GdiFlush().as_bool();
        SelectObject(memory.0, previous);
        result.map(|()| flushed)
    };
    if !result.map_err(error)? {
        return Err("Windows did not complete the desktop capture".into());
    }
    let bgrx = unsafe { slice::from_raw_parts(bits.cast::<u8>(), pixels as usize * 4) }.to_vec();
    Ok(Desktop {
        width: width as u32,
        height: height as u32,
        bgrx,
    })
}

struct Clipboard;
impl Clipboard {
    fn open(owner: HWND) -> Result<Self> {
        for _ in 0..6 {
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Self);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        Err("The Windows clipboard is busy. Try Copy again.".into())
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

struct ClipboardMemory(HGLOBAL);
impl ClipboardMemory {
    fn new(bytes: &[u8]) -> Result<Self> {
        let memory = Self(unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }.map_err(error)?);
        let target = unsafe { GlobalLock(memory.0) }.cast::<u8>();
        if target.is_null() {
            return Err("Windows could not allocate clipboard image data".into());
        }
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len()) };
        let _ = unsafe { GlobalUnlock(memory.0) };
        Ok(memory)
    }

    fn publish(self) -> Result<()> {
        unsafe { SetClipboardData(CF_DIB, Some(HANDLE(self.0 .0))) }.map_err(error)?;
        // After a successful SetClipboardData, Windows owns the allocation.
        std::mem::forget(self);
        Ok(())
    }
}
impl Drop for ClipboardMemory {
    fn drop(&mut self) {
        let _ = unsafe { GlobalFree(Some(self.0)) };
    }
}

pub(crate) fn copy(owner: HWND, dib: &[u8]) -> Result<()> {
    let memory = ClipboardMemory::new(dib)?;
    let _clipboard = Clipboard::open(owner)?;
    unsafe { EmptyClipboard() }.map_err(error)?;
    memory.publish()
}

// Verify the native round trip only on an empty clipboard and restore it while
// still holding the clipboard lock. Never read or replace the user's content.
pub(crate) fn verify_fixture_copy(owner: HWND, dib: &[u8]) -> Result<Option<bool>> {
    let _clipboard = Clipboard::open(owner)?;
    if unsafe { CountClipboardFormats() } != 0 {
        return Ok(None);
    }
    let memory = ClipboardMemory::new(dib)?;
    unsafe { EmptyClipboard() }.map_err(error)?;
    memory.publish()?;
    let result = (|| {
        let handle = HGLOBAL(unsafe { GetClipboardData(CF_DIB) }.map_err(error)?.0);
        let size = unsafe { GlobalSize(handle) };
        let source = unsafe { GlobalLock(handle) }.cast::<u8>();
        if source.is_null() {
            return Err("Could not verify the fixture clipboard image".into());
        }
        let matches =
            size >= dib.len() && unsafe { slice::from_raw_parts(source, dib.len()) } == dib;
        let _ = unsafe { GlobalUnlock(handle) };
        Ok(matches)
    })();
    unsafe { EmptyClipboard() }.map_err(error)?;
    result.map(Some)
}
