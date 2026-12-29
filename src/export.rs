use crate::annotation::{Annotation, ImageData};
use crate::canvas::{Canvas, FontRenderer};
use crate::config::{expand_filename_pattern, AppConfig, ImageFormatKind, LocalTimestamp};
use crate::geometry::Rect;
use image::codecs::bmp::BmpEncoder;
use image::codecs::ico::IcoEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use std::fs;
use std::path::{Path, PathBuf};

/// Renders annotations onto a clean copy of the raw captured frame and crops to `selection`.
pub fn render_cropped_output(
    raw_bgra: &[u8],
    canvas_w: u32,
    canvas_h: u32,
    selection: Rect,
    annotations: &[Annotation],
    font: &FontRenderer,
) -> Canvas {
    let crop = selection.clamp_to(Rect::new(0, 0, canvas_w as i32, canvas_h as i32));
    if crop.is_empty() {
        return Canvas::new(1, 1);
    }

    let annotated = if annotations.is_empty() {
        None
    } else {
        let mut full = Canvas::from_bgra(canvas_w, canvas_h, raw_bgra.to_vec());
        for ann in annotations {
            ann.render(&mut full, font);
        }
        Some(full)
    };
    let source = annotated.as_ref().map_or(raw_bgra, Canvas::as_bytes);
    let mut out = Canvas::new(crop.w as u32, crop.h as u32);
    let src_stride = (canvas_w as usize) * 4;
    let dst_stride = (crop.w as usize) * 4;
    for row in 0..(crop.h as usize) {
        let src_off = ((crop.y as usize) + row) * src_stride + (crop.x as usize) * 4;
        let dst_off = row * dst_stride;
        out.pixels[dst_off..dst_off + dst_stride]
            .copy_from_slice(&source[src_off..src_off + dst_stride]);
    }
    // Force opaque alpha for saved/copied screenshots
    for px in out.pixels.chunks_exact_mut(4) {
        px[3] = 255;
    }
    out
}

pub fn canvas_to_rgba_bytes(canvas: &Canvas) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(canvas.pixels.len());
    for px in canvas.pixels.chunks_exact(4) {
        rgba.push(px[2]);
        rgba.push(px[1]);
        rgba.push(px[0]);
        rgba.push(px[3]);
    }
    rgba
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn canvas_to_image_data(canvas: Canvas) -> ImageData {
    ImageData {
        width: canvas.width,
        height: canvas.height,
        bgra: canvas.pixels,
    }
}

pub fn decode_image_bytes(bytes: &[u8]) -> Result<ImageData, String> {
    let decoded = image::load_from_memory(bytes)
        .map_err(|e| format!("failed to decode image: {e}"))?
        .to_rgba8();
    let width = decoded.width();
    let height = decoded.height();
    let raw = decoded.into_raw();
    let mut bgra = Vec::with_capacity(raw.len());
    for px in raw.chunks_exact(4) {
        bgra.push(px[2]);
        bgra.push(px[1]);
        bgra.push(px[0]);
        bgra.push(px[3]);
    }
    Ok(ImageData {
        width,
        height,
        bgra,
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn load_image_from_file(path: &Path) -> Result<ImageData, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    decode_image_bytes(&bytes)
}

pub fn encode_image_bytes(
    canvas: &Canvas,
    format: ImageFormatKind,
    jpeg_quality: u8,
) -> Result<Vec<u8>, String> {
    let rgba = canvas_to_rgba_bytes(canvas);
    let mut buf = Vec::new();
    match format {
        ImageFormatKind::Png => {
            PngEncoder::new(&mut buf)
                .write_image(&rgba, canvas.width, canvas.height, ColorType::Rgba8.into())
                .map_err(|e| format!("PNG encode failed: {e}"))?;
        }
        ImageFormatKind::Jpeg => {
            let mut rgb = Vec::with_capacity((canvas.width as usize) * (canvas.height as usize) * 3);
            for px in rgba.chunks_exact(4) {
                rgb.push(px[0]);
                rgb.push(px[1]);
                rgb.push(px[2]);
            }
            JpegEncoder::new_with_quality(&mut buf, jpeg_quality.clamp(1, 100))
                .write_image(&rgb, canvas.width, canvas.height, ColorType::Rgb8.into())
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
        }
        ImageFormatKind::Bmp => {
            BmpEncoder::new(&mut buf)
                .write_image(&rgba, canvas.width, canvas.height, ColorType::Rgba8.into())
                .map_err(|e| format!("BMP encode failed: {e}"))?;
        }
    }
    Ok(buf)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn encode_ico_bytes(canvas: &Canvas) -> Result<Vec<u8>, String> {
    let rgba = canvas_to_rgba_bytes(canvas);
    let mut buf = Vec::new();
    let img = image::RgbaImage::from_raw(canvas.width, canvas.height, rgba)
        .ok_or_else(|| "invalid image buffer for ICO".to_string())?;
    let resized = if canvas.width > 256 || canvas.height > 256 {
        image::imageops::resize(&img, 256, 256, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    IcoEncoder::new(&mut buf)
        .write_image(
            resized.as_raw(),
            resized.width(),
            resized.height(),
            ColorType::Rgba8.into(),
        )
        .map_err(|e| format!("ICO encode failed: {e}"))?;
    Ok(buf)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn save_canvas_to_file(
    canvas: &Canvas,
    path: &Path,
    default_format: ImageFormatKind,
    jpeg_quality: u8,
) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());

    let bytes = match ext.as_deref() {
        Some("png") => encode_image_bytes(canvas, ImageFormatKind::Png, jpeg_quality)?,
        Some("jpg") | Some("jpeg") => {
            encode_image_bytes(canvas, ImageFormatKind::Jpeg, jpeg_quality)?
        }
        Some("bmp") => encode_image_bytes(canvas, ImageFormatKind::Bmp, jpeg_quality)?,
        Some("ico") => encode_ico_bytes(canvas)?,
        _ => encode_image_bytes(canvas, default_format, jpeg_quality)?,
    };

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
        }
    }
    fs::write(path, bytes).map_err(|e| format!("failed to write {}: {e}", path.display()))
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn quick_save_to_dir(
    canvas: &Canvas,
    config: &AppConfig,
    portable: bool,
    counter: u32,
) -> Result<PathBuf, String> {
    let dir = config.resolve_save_dir(portable);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("failed to create screenshots folder {}: {e}", dir.display()))?;

    let stem = expand_filename_pattern(
        &config.output.filename_pattern,
        LocalTimestamp::now(),
        canvas.width,
        canvas.height,
        counter,
    );
    let ext = config.output.default_format.ext();

    let mut target = dir.join(format!("{stem}.{ext}"));
    let mut suffix = 1u32;
    while target.exists() {
        target = dir.join(format!("{stem}_{suffix}.{ext}"));
        suffix += 1;
    }

    save_canvas_to_file(
        canvas,
        &target,
        config.output.default_format,
        config.output.jpeg_quality,
    )?;
    Ok(target)
}

/// Builds a standard Windows `CF_DIB` payload (`BITMAPINFOHEADER` + bottom-up 32bpp BGRA pixels).
pub fn build_clipboard_dib(canvas: &Canvas) -> Vec<u8> {
    let w = canvas.width;
    let h = canvas.height;
    let row_bytes = (w as usize) * 4;
    let img_bytes = row_bytes * (h as usize);
    let mut out = Vec::with_capacity(40 + img_bytes);

    // BITMAPINFOHEADER (40 bytes, little-endian)
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(w as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&(h as i32).to_le_bytes()); // biHeight (+ = bottom-up)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&(img_bytes as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // Write scanlines bottom-to-top for CF_DIB compatibility
    for y in (0..(h as usize)).rev() {
        let start = y * row_bytes;
        out.extend_from_slice(&canvas.pixels[start..start + row_bytes]);
    }
    out
}

/// Parses a Windows `CF_DIB` payload (32bpp or 24bpp BI_RGB / BI_BITFIELDS) into top-down `Canvas`.
pub fn parse_clipboard_dib(dib: &[u8]) -> Result<Canvas, String> {
    if dib.len() < 40 {
        return Err("clipboard DIB too small".to_string());
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().unwrap()) as usize;
    if dib.len() < header_size || header_size < 40 {
        return Err("invalid DIB header size".to_string());
    }
    let width = i32::from_le_bytes(dib[4..8].try_into().unwrap());
    let raw_height = i32::from_le_bytes(dib[8..12].try_into().unwrap());
    let bit_count = u16::from_le_bytes(dib[14..16].try_into().unwrap());
    let compression = u32::from_le_bytes(dib[16..20].try_into().unwrap());

    if width <= 0 || raw_height == 0 {
        return Err("invalid DIB dimensions".to_string());
    }
    let w = width as u32;
    let h = raw_height.unsigned_abs();
    let top_down = raw_height < 0;

    // BI_BITFIELDS (3) adds 12 bytes of masks if header_size == 40
    let pixel_offset = if compression == 3 && header_size == 40 {
        52
    } else {
        header_size
    };
    if dib.len() <= pixel_offset {
        return Err("missing DIB pixel data".to_string());
    }
    let src = &dib[pixel_offset..];
    let mut out = Canvas::new(w, h);

    match bit_count {
        32 => {
            let stride = (w as usize) * 4;
            if src.len() < stride * (h as usize) {
                return Err("truncated 32bpp DIB".to_string());
            }
            for dst_y in 0..(h as usize) {
                let src_y = if top_down { dst_y } else { (h as usize) - 1 - dst_y };
                let s_off = src_y * stride;
                let d_off = dst_y * stride;
                out.pixels[d_off..d_off + stride].copy_from_slice(&src[s_off..s_off + stride]);
                for px in out.pixels[d_off..d_off + stride].chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
        }
        24 => {
            let src_stride = ((w as usize * 3 + 3) / 4) * 4;
            if src.len() < src_stride * (h as usize) {
                return Err("truncated 24bpp DIB".to_string());
            }
            let dst_stride = (w as usize) * 4;
            for dst_y in 0..(h as usize) {
                let src_y = if top_down { dst_y } else { (h as usize) - 1 - dst_y };
                let s_row = &src[src_y * src_stride..];
                let d_row = &mut out.pixels[dst_y * dst_stride..(dst_y + 1) * dst_stride];
                for x in 0..(w as usize) {
                    d_row[x * 4] = s_row[x * 3];
                    d_row[x * 4 + 1] = s_row[x * 3 + 1];
                    d_row[x * 4 + 2] = s_row[x * 3 + 2];
                    d_row[x * 4 + 3] = 255;
                }
            }
        }
        other => return Err(format!("unsupported clipboard DIB bit depth: {other}")),
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::geometry::Point;

    #[test]
    fn crop_and_encode_png_jpeg_bmp() {
        let mut src = Canvas::new(40, 30);
        src.clear(Color::rgb(20, 40, 60));
        src.fill_rect(Rect::new(10, 10, 10, 10), Color::rgb(250, 10, 10));
        let font = FontRenderer::load(None);
        let anns = vec![Annotation::Line {
            start: Point::new(10, 10),
            end: Point::new(19, 19),
            color: Color::WHITE,
            thickness: 2.0,
        }];
        let cropped = render_cropped_output(
            src.as_bytes(),
            40,
            30,
            Rect::new(10, 10, 12, 12),
            &anns,
            &font,
        );
        assert_eq!(cropped.width, 12);
        assert_eq!(cropped.height, 12);

        let png = encode_image_bytes(&cropped, ImageFormatKind::Png, 90).unwrap();
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");

        let jpg = encode_image_bytes(&cropped, ImageFormatKind::Jpeg, 85).unwrap();
        assert_eq!(&jpg[0..2], &[0xFF, 0xD8]);

        let bmp = encode_image_bytes(&cropped, ImageFormatKind::Bmp, 90).unwrap();
        assert_eq!(&bmp[0..2], b"BM");
    }

    #[test]
    fn clipboard_dib_bottom_up_round_trip() {
        let mut c = Canvas::new(4, 3);
        c.fill_rect(Rect::new(0, 0, 4, 1), Color::rgb(255, 0, 0)); // top row red
        c.fill_rect(Rect::new(0, 2, 4, 1), Color::rgb(0, 0, 255)); // bottom row blue

        let dib = build_clipboard_dib(&c);
        let height_hdr = i32::from_le_bytes(dib[8..12].try_into().unwrap());
        assert_eq!(height_hdr, 3); // positive = bottom-up
        // First scanline in DIB must be bottom row (blue: B=255, G=0, R=0)
        assert_eq!(&dib[40..44], &[255, 0, 0, 255]);

        let parsed = parse_clipboard_dib(&dib).unwrap();
        assert_eq!(parsed.get_pixel(0, 0), Some(Color::rgb(255, 0, 0)));
        assert_eq!(parsed.get_pixel(0, 2), Some(Color::rgb(0, 0, 255)));
    }

    #[test]
    fn decode_png_and_composite_image_annotation() {
        use std::sync::Arc;

        let mut overlay = Canvas::new(4, 4);
        overlay.clear(Color::TRANSPARENT);
        for y in 0..4usize {
            for x in 0..2usize {
                let i = (y * 4 + x) * 4;
                overlay.pixels[i..i + 4].copy_from_slice(&[0, 255, 0, 128]);
            }
        }
        let png = encode_image_bytes(&overlay, ImageFormatKind::Png, 90).unwrap();

        let decoded = decode_image_bytes(&png).unwrap();
        assert_eq!(decoded.width, 4);
        assert_eq!(decoded.height, 4);
        assert_eq!(decoded.bgra[3], 128);
        assert_eq!(decoded.bgra[12 + 3], 0);

        let mut bg = Canvas::new(20, 20);
        bg.clear(Color::rgb(0, 0, 200));
        let font = FontRenderer::load(None);
        let anns = vec![Annotation::Image {
            rect: Rect::new(4, 4, 4, 4),
            data: Arc::new(decoded),
        }];
        let out = render_cropped_output(bg.as_bytes(), 20, 20, Rect::new(0, 0, 20, 20), &anns, &font);
        let blended = out.get_pixel(4, 4).unwrap();
        assert!(blended.g > 115 && blended.g < 140, "expected ~50% green blend: {blended:?}");
        assert!(blended.b > 90 && blended.b < 115, "expected ~50% blue blend: {blended:?}");
        assert_eq!(out.get_pixel(7, 4), Some(Color::rgb(0, 0, 200)));
    }
}
