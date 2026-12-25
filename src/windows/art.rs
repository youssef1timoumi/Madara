//! Pictures, decoded by Windows (WIC).

use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Interface, Result};

use crate::art::{Copies, GLOW, SIZES, margin, pixels};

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
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        // The middle square: video thumbnails are wide.
        let side = w.min(h).max(1) as i32;
        let square = WICRect { X: (w as i32 - side) / 2, Y: (h as i32 - side) / 2, Width: side, Height: side };
        let clip = wic.CreateBitmapClipper()?;
        clip.Initialize(&frame, &square)?;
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
            clip.Initialize(&frame, &part)?;
        }
        let copies = SIZES.map(pixels).iter().map(|&n| Ok((n, at(&clip, n)?))).collect::<Result<_>>()?;
        Ok((copies, at(&clip, GLOW)?))
    }
}
