use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::{codecs::jpeg::JpegEncoder, DynamicImage};
use std::io::Cursor;
use xcap::Monitor;

pub struct ScreenCapture {
    pub base64_jpeg: String,
    pub width: u32,
    pub height: u32,
}

pub fn capture_primary_screen() -> Result<ScreenCapture, String> {
    let monitors = Monitor::all().map_err(|e| format!("Monitor error: {e}"))?;
    let monitor = monitors
        .into_iter()
        .find(|m| m.is_primary())
        .or_else(|| Monitor::all().ok()?.into_iter().next())
        .ok_or_else(|| "No monitor found".to_string())?;

    let width = monitor.width();
    let height = monitor.height();
    let rgba = monitor
        .capture_image()
        .map_err(|e| format!("Capture failed: {e}"))?;

    let raw_w = rgba.width(); let raw_h = rgba.height(); let buf_raw = image::ImageBuffer::from_raw(raw_w, raw_h, rgba.into_raw()).ok_or("Buffer error")?; let dyn_img = DynamicImage::ImageRgba8(buf_raw);
    let resized = dyn_img.resize(1280, 720, image::imageops::FilterType::Triangle);
    let rgb = resized.to_rgb8();

    let mut buf = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, 75);
    encoder
        .encode_image(&rgb)
        .map_err(|e| format!("JPEG encode failed: {e}"))?;

    Ok(ScreenCapture {
        base64_jpeg: STANDARD.encode(buf.into_inner()),
        width,
        height,
    })
}

