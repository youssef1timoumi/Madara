//! Files in and out of the island: dropped on it, from the clipboard and to it, and
//! screenshots.

use std::cell::Cell;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, POINTL, SIZE};
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, Interface, Ref, Result, implement, w};

use crate::app;
use crate::art::Art;

/// The user's folder for downloads.
pub fn downloads() -> PathBuf {
    let known = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) };
    let path = known.ok().and_then(|p| unsafe {
        let text = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        text
    });
    path.map_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Downloads"), PathBuf::from)
}

/// What a file looks like: a small copy of a picture or a video, or its kind's icon.
pub fn picture(path: &Path) -> Option<Art> {
    // On threads that never asked for COM, too.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let look = || unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let bitmap = item.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_RESIZETOFIT)?;
        super::art::of_bitmap(bitmap)
    };
    look().ok()
}

/// Shows a file in its folder.
pub fn reveal(path: PathBuf) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let item = ILCreateFromPathW(&HSTRING::from(path.as_path()));
        let shown = !item.is_null() && SHOpenFolderAndSelectItems(item, None, 0).is_ok();
        ILFree(Some(item));
        if !shown && let Some(folder) = path.parent() {
            super::open(folder.to_string_lossy().into_owned());
        }
    });
}

/// Windows' own way to pick a part of the screen, which ends on the clipboard.
pub fn screenshot() {
    super::open("ms-screenclip:".into());
}

/// Changes with what's on the clipboard.
pub fn clip_count() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn has_picture() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_BITMAP.0 as u32) }.is_ok()
}

/// What can be shared from the clipboard.
pub enum Clip {
    Files(Vec<PathBuf>),
    /// A picture, as a PNG file.
    Picture(Vec<u8>),
    Text(String),
}

/// Closes the clipboard again.
struct Open;

impl Open {
    fn new(owner: Option<HWND>) -> Option<Self> {
        // Another app may be at it just now.
        for _ in 0..8 {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

pub fn clipboard() -> Option<Clip> {
    unsafe {
        let _open = Open::new(None)?;
        if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            let files = paths(HDROP(h.0));
            if !files.is_empty() {
                return Some(Clip::Files(files));
            }
        }
        // Before pictures: a table's cells come as both.
        if let Some(text) = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| text(HGLOBAL(h.0))) {
            return Some(Clip::Text(text));
        }
        // As it was made, where an app gives that; it keeps what's see-through.
        if let Ok(h) = GetClipboardData(RegisterClipboardFormatW(w!("PNG"))) {
            let memory = HGLOBAL(h.0);
            let at = GlobalLock(memory) as *const u8;
            if !at.is_null() {
                let png = std::slice::from_raw_parts(at, GlobalSize(memory)).to_vec();
                let _ = GlobalUnlock(memory);
                if png.starts_with(b"\x89PNG") {
                    return Some(Clip::Picture(png));
                }
            }
        }
        let bitmap = GetClipboardData(CF_BITMAP.0 as u32).ok()?;
        png(HBITMAP(bitmap.0)).ok().map(Clip::Picture)
    }
}

/// The text in a piece of memory, up to its end.
unsafe fn text(memory: HGLOBAL) -> Option<String> {
    unsafe {
        let at = GlobalLock(memory) as *const u16;
        if at.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(at, GlobalSize(memory) / 2);
        let text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or(&[]));
        let _ = GlobalUnlock(memory);
        Some(text).filter(|t| !t.trim().is_empty())
    }
}

unsafe fn png(bitmap: HBITMAP) -> Result<Vec<u8>> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let picture = wic.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapIgnoreAlpha)?;
        let to = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&to, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.WriteSource(&picture.cast::<IWICBitmapSource>()?, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        to.Stat(&mut about, STATFLAG_NONAME)?;
        to.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0; about.cbSize as usize];
        let mut got = 0;
        to.Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut got)).ok()?;
        out.truncate(got as usize);
        Ok(out)
    }
}

/// The files in what was dropped or copied.
unsafe fn paths(drop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let n = DragQueryFileW(drop, u32::MAX, None).min(200);
        let path = |i| {
            let mut name = vec![0; DragQueryFileW(drop, i, None) as usize + 1];
            let long = DragQueryFileW(drop, i, Some(&mut name)) as usize;
            (long > 0).then(|| PathBuf::from(<std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&name[..long])))
        };
        (0..n).filter_map(path).collect()
    }
}

/// Puts a file on the clipboard, to paste it in a chat or a folder.
pub fn copy_file(owner: &super::Window, path: &Path) -> bool {
    // A DROPFILES, whose last field says the names are UTF-16, and the names.
    let mut bytes: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    bytes.extend(path.as_os_str().encode_wide().chain([0, 0]).flat_map(u16::to_le_bytes));
    copy(owner, CF_HDROP, &bytes)
}

pub fn copy_text(owner: &super::Window, text: &str) -> bool {
    // Windows' own line breaks, which older apps need.
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    copy(owner, CF_UNICODETEXT, &text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>())
}

fn copy(owner: &super::Window, format: CLIPBOARD_FORMAT, bytes: &[u8]) -> bool {
    unsafe {
        let Some(_open) = Open::new(Some(owner.handle())) else { return false };
        let put = || -> Result<()> {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let at = GlobalLock(memory).cast::<u8>();
            if at.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            at.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let _ = GlobalUnlock(memory);
            // It's the clipboard's from here on.
            SetClipboardData(format.0 as u32, Some(HANDLE(memory.0))).map(|_| ())
        };
        put().is_ok()
    }
}

/// Files and texts that are dragged over the island open it, and go on the shelf.
#[implement(IDropTarget)]
struct Target {
    takes: Cell<bool>,
}

const fn format(of: CLIPBOARD_FORMAT) -> FORMATETC {
    FORMATETC { cfFormat: of.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
const FILES: FORMATETC = format(CF_HDROP);
const WORDS: FORMATETC = format(CF_UNICODETEXT);

impl Target {
    fn effect(&self, to: *mut DROPEFFECT) {
        if !to.is_null() {
            unsafe { *to = if self.takes.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, to: *mut DROPEFFECT) -> Result<()> {
        let ours = |d: &IDataObject| [FILES, WORDS].iter().any(|f| unsafe { d.QueryGetData(f) }.is_ok());
        self.takes.set(data.as_ref().is_some_and(ours) && app::files_over(true));
        self.effect(to);
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, to: *mut DROPEFFECT) -> Result<()> {
        self.effect(to);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.takes.replace(false) {
            app::files_over(false);
        }
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, to: *mut DROPEFFECT) -> Result<()> {
        self.effect(to);
        if self.takes.replace(false) {
            let files = data.as_ref().and_then(|d| unsafe {
                let mut got = d.GetData(&FILES).ok()?;
                let files = paths(HDROP(got.u.hGlobal.0));
                ReleaseStgMedium(&mut got);
                Some(files)
            });
            app::files_over(false);
            let words = || {
                data.as_ref().and_then(|d| unsafe {
                    let mut got = d.GetData(&WORDS).ok()?;
                    let words = text(got.u.hGlobal);
                    ReleaseStgMedium(&mut got);
                    words
                })
            };
            match files.filter(|f| !f.is_empty()) {
                Some(files) => app::share(files),
                None => words().into_iter().for_each(app::share_text),
            }
        }
        Ok(())
    }
}

/// Lets files be dropped on the window.
pub fn take_drops(hwnd: HWND) {
    let target: IDropTarget = Target { takes: Cell::new(false) }.into();
    let done = unsafe { OleInitialize(None).and_then(|_| RegisterDragDrop(hwnd, &target)) };
    if let Err(e) = done {
        crate::log(&format!("dropping files: {e}"));
    }
}

pub fn no_drops(hwnd: HWND) {
    let _ = unsafe { RevokeDragDrop(hwnd) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a clipboard of its own: each window station has one, so the user's stays as it is.
    #[test]
    #[ignore = "has to be alone in its process"]
    fn the_clipboard_alone() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, about: *const u8) -> *mut u8;
            fn SetProcessWindowStation(station: *mut u8) -> i32;
        }
        unsafe {
            let station = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
            assert!(!station.is_null() && SetProcessWindowStation(station) != 0);
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        assert!(!has_picture() && clipboard().is_none(), "it isn't the user's");
        let count = clip_count();
        let path = std::env::current_exe().unwrap();
        assert!(copy_file(&super::super::Window::none(), &path));
        assert_ne!(clip_count(), count);
        assert!(matches!(clipboard(), Some(Clip::Files(f)) if f == [path]));
        assert!(copy_text(&super::super::Window::none(), "Grüße 🎉\nb"));
        assert!(matches!(clipboard(), Some(Clip::Text(t)) if t == "Grüße 🎉\r\nb"));
        unsafe {
            use windows::Win32::Graphics::Gdi::CreateBitmap;
            let px = [0x20u8, 0x40, 0xF0, 0].repeat(40 * 30);
            let bitmap = CreateBitmap(40, 30, 1, 32, Some(px.as_ptr().cast()));
            let _open = Open::new(None).unwrap();
            EmptyClipboard().unwrap();
            SetClipboardData(CF_BITMAP.0 as u32, Some(HANDLE(bitmap.0))).unwrap();
        }
        assert!(has_picture());
        let Some(Clip::Picture(png)) = clipboard() else { panic!("no picture") };
        assert!(png.starts_with(b"\x89PNG") && png[16..24] == [0, 0, 0, 40, 0, 0, 0, 30]);
        // Red, and not see-through.
        let art = crate::art::decode(&png).unwrap();
        assert_eq!(&art.copies[0].1[..4], &[0x20, 0x40, 0xF0, 0xFF]);
    }

    #[test]
    fn a_file_has_a_picture() {
        assert!(picture(&std::env::current_exe().unwrap()).is_some());
        assert!(picture(Path::new(r"C:\there\is\none")).is_none());
        assert!(downloads().is_absolute());
    }
}
