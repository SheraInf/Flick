use image::RgbaImage;
use std::{
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    System::{DataExchange::*, Memory::*},
    UI::WindowsAndMessaging::*,
};

// Clipboard ownership must be non-null, even for the background OCR worker.
// Advertise both opt-outs before the payload. Fail closed if either fails.
fn write(format: u32, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        let owner = CreateWindowExW(
            0,
            windows_sys::w!("STATIC"),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );
        if owner.is_null() {
            return Err("Clipboard owner unavailable".into());
        }
        let mut result = Err("Clipboard busy".into());
        for _ in 0..8 {
            if OpenClipboard(owner) != 0 {
                if EmptyClipboard() != 0 {
                    result = set(
                        RegisterClipboardFormatW(windows_sys::w!("CanIncludeInClipboardHistory")),
                        &[0; 4],
                    )
                    .and_then(|()| {
                        set(
                            RegisterClipboardFormatW(windows_sys::w!("CanUploadToCloudClipboard")),
                            &[0; 4],
                        )
                    })
                    .and_then(|()| set(format, bytes));
                }
                CloseClipboard();
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        DestroyWindow(owner);
        result
    }
}

unsafe fn set(format: u32, bytes: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    if format == 0 {
        return Err("Clipboard format unavailable".into());
    }
    let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
    if !handle.is_null() {
        let data = GlobalLock(handle);
        if !data.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast(), bytes.len());
            GlobalUnlock(handle);
            if !SetClipboardData(format, handle).is_null() {
                return Ok(());
            }
        }
        GlobalFree(handle);
    }
    Err("Could not copy to clipboard".into())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    write(13, &bytes) // CF_UNICODETEXT
}

pub fn copy_file_drop(bytes: &[u8]) -> Result<(), String> {
    write(15, bytes) // CF_HDROP
}

fn dib(image: &RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(40 + image.as_raw().len());
    // BITMAPINFOHEADER followed by bottom-up, DWORD-aligned BGRX rows.
    for field in [
        40,
        image.width(),
        image.height(),
        1 | (32 << 16),
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    for row in image.as_raw().rchunks_exact(image.width() as usize * 4) {
        for pixel in row.chunks_exact(4) {
            bytes.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    bytes
}

pub fn copy_image(image: &RgbaImage) -> Result<(), String> {
    if image.is_empty() {
        return Err("Empty image".into());
    }
    write(8, &dib(image)) // CF_DIB
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_is_bottom_up_bgra() {
        let img = RgbaImage::from_raw(1, 2, vec![1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
        assert_eq!(dib(&img)[40..], [6, 5, 4, 255, 3, 2, 1, 255]);
    }
}
