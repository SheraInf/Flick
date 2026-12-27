//! Native, copy-only Windows OLE transfers. No temporary files or clipboard staging for drag.
use image::{DynamicImage, ImageDecoder, RgbaImage};
use std::{
    cell::{Cell, RefCell},
    io::Cursor,
    path::PathBuf,
    rc::Rc,
};
use windows::{
    core::{implement, Result, HSTRING},
    Win32::{
        Foundation::{GlobalFree, HWND, POINTL},
        System::{
            Com::{
                IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::*,
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Shell::{DragQueryFileW, SHCreateDataObject, SHDoDragDrop, HDROP},
            WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId},
        },
    },
};

pub(super) const LIMIT: usize = 256 * 1024 * 1024;
pub(super) const PIXELS: u64 = 32_000_000;
pub(super) enum Data {
    Path(PathBuf),
    Image(RgbaImage),
    Text(String),
}

impl Data {
    pub fn size(&self) -> usize {
        match self {
            Self::Path(s) => s.as_os_str().len(),
            Self::Text(s) => s.len(),
            Self::Image(img) => img.len(),
        }
    }

    pub fn copy(&self) -> bool {
        match self {
            Self::Path(_) => self
                .encode()
                .is_some_and(|(_, bytes)| crate::capture::copy_file_drop(&bytes).is_ok()),
            Self::Image(img) => crate::capture::copy_image(img).is_ok(),
            Self::Text(text) => crate::capture::copy_text(text).is_ok(),
        }
    }

    fn encode(&self) -> Option<(CLIPBOARD_FORMAT, Vec<u8>)> {
        fn utf16(s: &str) -> impl Iterator<Item = u8> + '_ {
            s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)
        }
        Some(match self {
            Self::Path(path) => {
                // DROPFILES followed by a double-NUL-terminated UTF-16 path list.
                let mut bytes = vec![0; 20];
                bytes[0] = 20;
                bytes[16] = 1;
                bytes.extend(utf16(path.to_str()?));
                bytes.extend([0, 0]);
                (CF_HDROP, bytes)
            }
            Self::Text(text) => (CF_UNICODETEXT, utf16(text).collect()),
            Self::Image(img) => {
                let mut bytes = Vec::new();
                image::codecs::bmp::BmpEncoder::new(&mut bytes)
                    .encode(
                        img,
                        img.width(),
                        img.height(),
                        image::ExtendedColorType::Rgba8,
                    )
                    .ok()?;
                bytes.drain(..14); // OLE DIB does not include the BMP file header.
                (CF_DIB, bytes)
            }
        })
    }

    fn object(&self) -> Option<IDataObject> {
        let (format, bytes) = self.encode()?;
        unsafe {
            let object: IDataObject = SHCreateDataObject(None, None, None).ok()?;
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
            let ptr = GlobalLock(mem);
            if ptr.is_null() {
                let _ = GlobalFree(mem);
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            let _ = GlobalUnlock(mem);
            let mut medium = STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: mem },
                ..Default::default()
            };
            // On success the COM data object owns the HGLOBAL.
            if object.SetData(&descriptor(format), &medium, true).is_err() {
                ReleaseStgMedium(&mut medium);
                return None;
            }
            Some(object)
        }
    }
}

fn descriptor(format: CLIPBOARD_FORMAT) -> FORMATETC {
    FORMATETC {
        cfFormat: format.0,
        dwAspect: DVASPECT_CONTENT.0,
        tymed: TYMED_HGLOBAL.0 as u32,
        lindex: -1,
        ..Default::default()
    }
}

const FORMATS: [CLIPBOARD_FORMAT; 4] = [CF_HDROP, CF_DIBV5, CF_DIB, CF_UNICODETEXT];

fn decode(data: &IDataObject) -> Option<Vec<Data>> {
    for format in FORMATS {
        let info = descriptor(format);
        unsafe {
            if data.QueryGetData(&info).is_err() {
                continue;
            }
            let Ok(mut medium) = data.GetData(&info) else {
                continue;
            };
            let batch = read_medium(format, &medium);
            ReleaseStgMedium(&mut medium);
            if batch.is_some() {
                return batch;
            }
        }
    }
    None
}

unsafe fn read_medium(format: CLIPBOARD_FORMAT, medium: &STGMEDIUM) -> Option<Vec<Data>> {
    if medium.tymed != TYMED_HGLOBAL.0 as u32 {
        return None;
    }
    let handle = medium.u.hGlobal;
    let size = GlobalSize(handle);
    if size == 0 || size > LIMIT {
        return None;
    }
    if format == CF_HDROP {
        let files = HDROP(handle.0);
        let n = DragQueryFileW(files, u32::MAX, None);
        if !(1..=256).contains(&n) {
            return None;
        }
        let mut out = Vec::new();
        for i in 0..n {
            let length = DragQueryFileW(files, i, None);
            if !(1..=32767).contains(&length) {
                return None;
            }
            let mut buf = vec![0; length as usize + 1];
            if DragQueryFileW(files, i, Some(&mut buf)) != length {
                return None;
            }
            let path = PathBuf::from(String::from_utf16(&buf[..length as usize]).ok()?);
            if !path.is_absolute() {
                return None;
            }
            out.push(Data::Path(path));
        }
        return Some(out);
    }
    let ptr = GlobalLock(handle);
    if ptr.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), size);
    let item = decode_bytes(format, bytes);
    let _ = GlobalUnlock(handle);
    Some(vec![item?])
}

fn decode_bytes(format: CLIPBOARD_FORMAT, bytes: &[u8]) -> Option<Data> {
    if format == CF_UNICODETEXT {
        let words = bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .take_while(|&v| v != 0);
        let text: String = char::decode_utf16(words)
            .map(|v| v.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        return (!text.is_empty() && text.len() <= LIMIT).then_some(Data::Text(text));
    }
    // A packed BITMAPV4/V5HEADER embeds its bit masks. Give the decoder an
    // explicit pixel offset so it does not skip three extra DWORDs.
    let mut bmp;
    let header = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?);
    let decoder = if matches!(header, 108 | 124) && bytes.get(16..20) == Some(&3u32.to_le_bytes()) {
        let colors = u32::from_le_bytes(bytes.get(32..36)?.try_into().ok()?);
        let offset = header.checked_add(colors.checked_mul(4)?)?;
        if offset as usize >= bytes.len() {
            return None;
        }
        bmp = Vec::with_capacity(14 + bytes.len());
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(14 + bytes.len() as u32).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&(14 + offset).to_le_bytes());
        bmp.extend_from_slice(bytes);
        image::codecs::bmp::BmpDecoder::new(Cursor::new(bmp.as_slice())).ok()?
    } else {
        image::codecs::bmp::BmpDecoder::new_without_file_header(Cursor::new(bytes)).ok()?
    };
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w as u64 * h as u64 > PIXELS {
        return None;
    }
    Some(Data::Image(
        DynamicImage::from_decoder(decoder).ok()?.into_rgba8(),
    ))
}

pub(super) fn clipboard() -> Option<Vec<Data>> {
    unsafe { decode(&OleGetClipboard().ok()?) }
}

#[derive(Default)]
struct State {
    hover: Cell<bool>,
    dragging: Cell<bool>,
    pending: RefCell<Option<Vec<Data>>>,
    available: Cell<(usize, usize)>,
}

#[implement(IDropTarget)]
struct Receiver {
    state: Rc<State>,
    ctx: egui::Context,
}

impl IDropTarget_Impl for Receiver_Impl {
    fn DragEnter(
        &self,
        data: Option<&IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let accepted = !self.state.dragging.get()
            && data.is_some_and(|d| {
                FORMATS
                    .iter()
                    .any(|&f| unsafe { d.QueryGetData(&descriptor(f)).is_ok() })
            });
        self.state.hover.set(accepted);
        self.ctx.request_repaint();
        self.DragOver(keys, point, effect)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        if let Some(value) = unsafe { effect.as_mut() } {
            *value = if self.state.hover.get() {
                *value & DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.state.hover.set(false);
        self.ctx.request_repaint();
        Ok(())
    }
    fn Drop(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        if let Some(value) = unsafe { effect.as_mut() } {
            let accepted = self.state.hover.get() && value.0 & DROPEFFECT_COPY.0 != 0;
            *value = DROPEFFECT_NONE;
            if accepted {
                let batch = data.and_then(decode).unwrap_or_default();
                let (slots, bytes) = self.state.available.get();
                if !batch.is_empty()
                    && batch.len() <= slots
                    && batch.iter().map(Data::size).sum::<usize>() <= bytes
                    && self.state.pending.borrow().is_none()
                {
                    *self.state.pending.borrow_mut() = Some(batch);
                    *value = DROPEFFECT_COPY;
                } else if self.state.pending.borrow().is_none() {
                    *self.state.pending.borrow_mut() = Some(Vec::new());
                }
            }
        }
        self.DragLeave()
    }
}

pub(super) struct Bridge {
    window: HWND,
    state: Rc<State>,
}
impl Bridge {
    pub fn attach(title: &str, ctx: &egui::Context) -> Option<Self> {
        unsafe {
            let window = FindWindowW(None, &HSTRING::from(format!("Flick · {title}"))).ok()?;
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pid != std::process::id() {
                return None;
            }
            OleInitialize(None).ok()?;
            let state = Rc::<State>::default();
            let receiver: IDropTarget = Receiver {
                state: state.clone(),
                ctx: ctx.clone(),
            }
            .into();
            if RegisterDragDrop(window, &receiver).is_err() {
                OleUninitialize();
                return None;
            }
            Some(Self { window, state })
        }
    }
    pub fn hover(&self) -> bool {
        self.state.hover.get()
    }
    pub fn capacity(&self, count: usize, size: usize) {
        self.state.available.set((256 - count, LIMIT - size));
    }
    pub fn take(&self) -> Option<Vec<Data>> {
        self.state.pending.borrow_mut().take()
    }
    pub fn drag(&self, item: &Data) -> bool {
        let Some(object) = item.object() else {
            return false;
        };
        self.state.dragging.set(true);
        let result = unsafe { SHDoDragDrop(self.window, &object, None, DROPEFFECT_COPY) };
        self.state.dragging.set(false);
        result.is_ok()
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.window);
            OleUninitialize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ole_roundtrip() {
        unsafe {
            OleInitialize(None).unwrap();
        }
        let text = Data::Text("Текст 🎂".into());
        let path = Data::Path(std::env::current_exe().unwrap());
        let pic = Data::Image(RgbaImage::from_pixel(2, 3, image::Rgba([17, 22, 36, 255])));
        for item in [text, path, pic] {
            let object = item.object().expect("create COM data object");
            let mut received = decode(&object).expect("decode COM data");
            match (item, received.pop().unwrap()) {
                (Data::Text(a), Data::Text(b)) => assert_eq!(a, b),
                (Data::Path(a), Data::Path(b)) => assert_eq!(a, b),
                (Data::Image(a), Data::Image(b)) => assert_eq!(a, b),
                _ => panic!("wrong OLE transfer type"),
            }
        }
        unsafe {
            OleUninitialize();
        }
    }
}
