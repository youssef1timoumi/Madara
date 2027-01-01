//! Pictures, decoded by Windows (WIC).

use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HPALETTE};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SHCreateMemStream, SIIGBF_ICONONLY};
use windows::core::{HSTRING, Interface, Result};

use crate::art::{Art, Copies, GLOW, SIZES, margin, pixels};

/// Larger than any sensible cover: past this the picture is skipped, not read.
const MAX_BYTES: u64 = 24 << 20;

pub fn read(stream: &IRandomAccessStreamReference) -> Result<Vec<u8>> {
    let stream = stream.OpenReadAsync()?.join()?;
    let len = stream.Size()?;
    if len == 0 || len > MAX_BYTES {
        return Ok(Vec::new());
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    let got = reader.LoadAsync(len as u32)?.join()?;
    let mut bytes = vec![0; got as usize];
    reader.ReadBytes(&mut bytes)?;
    let _ = reader.Close();
    Ok(bytes)
}

/// Copies of the picture's middle square in the sizes that are drawn, and its glow.
pub fn scaled(bytes: &[u8]) -> Option<(Copies, Vec<u8>)> {
    unsafe { read_scaled(bytes) }.ok()
}

unsafe fn read_scaled(bytes: &[u8]) -> Result<(Copies, Vec<u8>)> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(windows::core::Error::from_thread)?;
        let frame =
            wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        scale(&wic, &frame.cast()?)
    }
}

/// The icon Windows shows for an app or a program, by its place in the shell.
pub fn of_app(place: &str) -> Option<Art> {
    let picture = || unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(place), None)?;
        of_bitmap(item.GetImage(SIZE { cx: 128, cy: 128 }, SIIGBF_ICONONLY)?)
    };
    picture().ok()
}

/// From a picture the shell made, which is freed.
pub unsafe fn of_bitmap(bitmap: HBITMAP) -> Result<Art> {
    unsafe {
        let copied = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).and_then(|wic: IWICImagingFactory| {
            Ok((wic.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapUsePremultipliedAlpha)?, wic))
        });
        let _ = DeleteObject(bitmap.into());
        let (picture, wic) = copied?;
        let (copies, glow) = scale(&wic, &picture.cast()?)?;
        Ok(crate::art::finish(copies, glow))
    }
}

unsafe fn scale(wic: &IWICImagingFactory, frame: &IWICBitmapSource) -> Result<(Copies, Vec<u8>)> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        // The middle square: video thumbnails are wide.
        let side = w.min(h).max(1) as i32;
        let square = WICRect { X: (w as i32 - side) / 2, Y: (h as i32 - side) / 2, Width: side, Height: side };
        let clip = wic.CreateBitmapClipper()?;
        clip.Initialize(frame, &square)?;
        let at = |clip: &IWICBitmapClipper, size: u32| -> Result<Vec<u8>> {
            let scaler = wic.CreateBitmapScaler()?;
            scaler.Initialize(clip, size, size, WICBitmapInterpolationModeHighQualityCubic)?;
            let conv = wic.CreateFormatConverter()?;
            conv.Initialize(
                &scaler.cast::<IWICBitmapSource>()?,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let mut px = vec![0; (size * size * 4) as usize];
            conv.CopyPixels(std::ptr::null(), size * 4, &mut px)?;
            Ok(px)
        };
        let look = at(&clip, 128)?;
        let mut clip = clip;
        // App icons often come with empty space around them.
        let gap = margin(&look, 128) as i32 * side / 128;
        if gap > side / 16 {
            let inner = side - 2 * gap;
            let part = WICRect { X: square.X + gap, Y: square.Y + gap, Width: inner, Height: inner };
            clip = wic.CreateBitmapClipper()?;
            clip.Initialize(frame, &part)?;
        }
        let copies = SIZES.map(pixels).iter().map(|&n| Ok((n, at(&clip, n)?))).collect::<Result<_>>()?;
        Ok((copies, at(&clip, GLOW)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    #[test]
    fn apps_have_icons_in_the_start_menu() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        assert!(of_app("shell:AppsFolder\\nobody.has.this").is_none());
        let Ok(app) = std::env::var("MADARA_TEST_APP") else { return };
        let art = of_app(&format!("shell:AppsFolder\\{app}")).expect("an icon");
        let (side, px) = art.copies.last().unwrap();
        if let Ok(to) = std::env::var("MADARA_TEST_OUT") {
            std::fs::write(format!("{to}-{side}.raw"), px).unwrap();
        }
    }
}
