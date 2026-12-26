use std::io::Cursor;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, Rgb, RgbImage};
use thiserror::Error;
use xcap::Monitor;

use crate::annotations::SurfaceTone;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("failed to enumerate displays: {0}")]
    MonitorEnumeration(String),
    #[error("no displays found")]
    NoDisplay,
    #[cfg(target_os = "macos")]
    #[error("screen capture failed ({0}). On macOS, grant Screen Recording permission in System Settings -> Privacy & Security -> Screen & System Audio Recording.")]
    CaptureFailed(String),
    #[cfg(target_os = "linux")]
    #[error("screen capture failed ({0}). On Wayland (Hyprland/Sway/wlroots), install `grim` or ensure `xdg-desktop-portal` + PipeWire is running.")]
    CaptureFailed(String),
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    #[error("screen capture failed: {0}")]
    CaptureFailed(String),
    #[error("failed to encode screenshot: {0}")]
    EncodeFailed(String),
}

#[derive(Debug, Clone)]
pub struct CaptureOptions {
    /// Maximum width in pixels for the downscaled image sent to the VLM.
    pub max_width: u32,
    /// JPEG quality (1..=100).
    pub jpeg_quality: u8,
    /// Draws a subtle 0..1000 reference grid ONLY onto the outgoing capture image.
    pub draw_coordinate_grid: bool,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            max_width: 1600,
            jpeg_quality: 86,
            draw_coordinate_grid: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub jpeg_bytes: Vec<u8>,
    pub jpeg_base64: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    /// Detected light/dark surface tone of the captured display for adaptive overlay contrast.
    pub surface_tone: SurfaceTone,
}

const THUMB_W: u32 = 160;
const THUMB_H: u32 = 90;
const LIGHT_SURFACE_LUMA_THRESHOLD: f32 = 0.58;

/// Estimates whether the captured screen is predominantly light (e.g. white PDF / web page)
/// or dark (e.g. dark IDE) from the mean normalized luminance of its luma thumbnail.
pub fn estimate_surface_tone(luma_thumb: &[u8]) -> SurfaceTone {
    if luma_thumb.is_empty() {
        return SurfaceTone::Dark;
    }
    let sum: u64 = luma_thumb.iter().map(|&px| px as u64).sum();
    let mean_luma = (sum as f32) / (luma_thumb.len() as f32 * 255.0);
    if mean_luma >= LIGHT_SURFACE_LUMA_THRESHOLD {
        SurfaceTone::Light
    } else {
        SurfaceTone::Dark
    }
}

fn make_luma_thumb(img: &DynamicImage) -> Vec<u8> {
    img.resize_exact(THUMB_W, THUMB_H, FilterType::Triangle)
        .to_luma8()
        .into_raw()
}

/// Captures the active/primary monitor and returns a normalized, downscaled JPEG frame.
pub fn capture_primary_monitor(opts: &CaptureOptions) -> Result<CapturedFrame, CaptureError> {
    let img = capture_raw_monitor_image()?;
    encode_rgba_frame(img, opts)
}

fn capture_raw_monitor_image() -> Result<DynamicImage, CaptureError> {
    #[cfg(target_os = "linux")]
    if crate::platform::is_wayland_session() {
        if let Some(res) = try_capture_wayland_grim_image() {
            return res;
        }
    }

    let monitors = Monitor::all().map_err(|e| CaptureError::MonitorEnumeration(e.to_string()))?;

    #[cfg(target_os = "linux")]
    let focused_name = crate::platform::focused_monitor_name();
    #[cfg(not(target_os = "linux"))]
    let focused_name: Option<String> = None;

    let monitor = focused_name
        .as_deref()
        .and_then(|target| {
            monitors
                .iter()
                .find(|m| m.name().map(|n| n == target).unwrap_or(false))
        })
        .or_else(|| monitors.iter().find(|m| m.is_primary().unwrap_or(false)))
        .or_else(|| monitors.first())
        .ok_or(CaptureError::NoDisplay)?;

    let rgba = monitor
        .capture_image()
        .map_err(|e| CaptureError::CaptureFailed(e.to_string()))?;

    Ok(DynamicImage::ImageRgba8(rgba))
}

/// Fast, silent wlroots/Hyprland capture via `grim` (`zwlr_screencopy_manager_v1`).
/// Returns `None` if `grim` is not available so the caller falls back to `xcap`.
#[cfg(target_os = "linux")]
fn try_capture_wayland_grim_image() -> Option<Result<DynamicImage, CaptureError>> {
    use std::process::Command;

    let mut cmd = Command::new("grim");
    // JPEG q=92 via libjpeg-turbo is ~5x smaller & faster over the pipe than a 24MB uncompressed PNG.
    cmd.args(["-t", "jpeg", "-q", "92"]);
    if let Some(output_name) = crate::platform::focused_monitor_name() {
        cmd.args(["-o", &output_name]);
    }
    cmd.arg("-");

    let output = match cmd.output() {
        Ok(out) => out,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return None,
    };

    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }

    Some(
        image::load_from_memory(&output.stdout)
            .map_err(|e| CaptureError::CaptureFailed(e.to_string())),
    )
}

/// Downscales, optionally overlays a 0..1000 coordinate grid, and encodes to base64 JPEG.
pub fn encode_rgba_frame(
    img: DynamicImage,
    opts: &CaptureOptions,
) -> Result<CapturedFrame, CaptureError> {
    let original_width = img.width();
    let original_height = img.height();
    let luma_thumb = make_luma_thumb(&img);
    let surface_tone = estimate_surface_tone(&luma_thumb);

    let resized = if original_width > opts.max_width && opts.max_width > 0 {
        let new_h = ((original_height as f64) * (opts.max_width as f64) / (original_width as f64))
            .round()
            .max(1.0) as u32;
        img.resize_exact(opts.max_width, new_h, FilterType::Triangle)
    } else {
        img
    };

    let mut rgb = resized.to_rgb8();
    let width = rgb.width();
    let height = rgb.height();

    if opts.draw_coordinate_grid {
        draw_normalized_grid(&mut rgb);
    }

    let mut jpeg_bytes = Vec::with_capacity((width * height / 10) as usize);
    let mut encoder =
        JpegEncoder::new_with_quality(Cursor::new(&mut jpeg_bytes), opts.jpeg_quality);
    encoder
        .encode_image(&rgb)
        .map_err(|e| CaptureError::EncodeFailed(e.to_string()))?;

    let jpeg_base64 = BASE64.encode(&jpeg_bytes);

    Ok(CapturedFrame {
        jpeg_bytes,
        jpeg_base64,
        width,
        height,
        original_width,
        original_height,
        surface_tone,
    })
}

/// Draws a subtle semi-transparent 100..900 coordinate grid + interior intersection tags
/// onto the outgoing RGB image so vision models pinpoint targets accurately without edge drift.
fn draw_normalized_grid(img: &mut RgbImage) {
    let (w, h) = img.dimensions();
    if w < 100 || h < 100 {
        return;
    }

    let line_color = Rgb([34u8, 243u8, 255u8]);
    let alpha = 0.24f32;

    for step in (100..1000).step_by(100) {
        let gx = ((step as f64 / 1000.0) * (w as f64)).round() as u32;
        let gy = ((step as f64 / 1000.0) * (h as f64)).round() as u32;

        if gx < w {
            for y in 0..h {
                if (y / 4) % 2 == 0 {
                    blend_pixel(img, gx, y, line_color, alpha);
                }
            }
            draw_mini_text(img, gx.saturating_add(3), 4, &step.to_string());
        }

        if gy < h {
            for x in 0..w {
                if (x / 4) % 2 == 0 {
                    blend_pixel(img, x, gy, line_color, alpha);
                }
            }
            draw_mini_text(img, 4, gy.saturating_add(3), &step.to_string());
        }
    }

    // Interior anchor markers at every 200 units (e.g. "400,400") for high center-screen precision
    for y_step in (200..=800).step_by(200) {
        let gy = ((y_step as f64 / 1000.0) * (h as f64)).round() as u32;
        for x_step in (200..=800).step_by(200) {
            let gx = ((x_step as f64 / 1000.0) * (w as f64)).round() as u32;
            // Small crosshair
            for d in 0..=4u32 {
                blend_pixel(img, gx.saturating_add(d), gy, line_color, 0.55);
                blend_pixel(img, gx.saturating_sub(d), gy, line_color, 0.55);
                blend_pixel(img, gx, gy.saturating_add(d), line_color, 0.55);
                blend_pixel(img, gx, gy.saturating_sub(d), line_color, 0.55);
            }
            draw_mini_text(
                img,
                gx.saturating_add(4),
                gy.saturating_add(4),
                &format!("{x_step},{y_step}"),
            );
        }
    }
}

fn blend_pixel(img: &mut RgbImage, x: u32, y: u32, color: Rgb<u8>, alpha: f32) {
    if x >= img.width() || y >= img.height() {
        return;
    }
    let p = img.get_pixel_mut(x, y);
    for c in 0..3 {
        let orig = p[c] as f32;
        let overlay = color[c] as f32;
        p[c] = (orig * (1.0 - alpha) + overlay * alpha).round() as u8;
    }
}

/// Tiny 3x5 pixel font for 0..9 grid labels (zero font dependencies).
const DIGITS_3X5: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111], // 0
    [0b010, 0b110, 0b010, 0b010, 0b111], // 1
    [0b111, 0b001, 0b111, 0b100, 0b111], // 2
    [0b111, 0b001, 0b111, 0b001, 0b111], // 3
    [0b101, 0b101, 0b111, 0b001, 0b001], // 4
    [0b111, 0b100, 0b111, 0b001, 0b111], // 5
    [0b111, 0b100, 0b111, 0b101, 0b111], // 6
    [0b111, 0b001, 0b001, 0b010, 0b010], // 7
    [0b111, 0b101, 0b111, 0b101, 0b111], // 8
    [0b111, 0b101, 0b111, 0b001, 0b111], // 9
];

fn glyph_3x5(ch: char) -> Option<[u8; 5]> {
    match ch {
        '0'..='9' => Some(DIGITS_3X5[(ch as u8 - b'0') as usize]),
        ',' => Some([0b000, 0b000, 0b000, 0b010, 0b100]),
        _ => None,
    }
}

fn draw_mini_text(img: &mut RgbImage, start_x: u32, start_y: u32, text: &str) {
    let scale = 2u32;
    let pad = 2u32;
    let total_w = (text.len() as u32) * (4 * scale) + pad * 2;
    let total_h = 5 * scale + pad * 2;

    // Subtle dark pill background for legibility on both white & black pages
    for dy in 0..total_h {
        for dx in 0..total_w {
            blend_pixel(img, start_x + dx, start_y + dy, Rgb([10, 15, 28]), 0.62);
        }
    }

    let fg = Rgb([103, 243, 255]);
    for (i, ch) in text.chars().enumerate() {
        let Some(glyph) = glyph_3x5(ch) else {
            continue;
        };
        let ox = start_x + pad + (i as u32) * (4 * scale);
        let oy = start_y + pad;

        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..3u32 {
                if (bits >> (2 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            blend_pixel(
                                img,
                                ox + col * scale + sx,
                                oy + (row as u32) * scale + sy,
                                fg,
                                0.88,
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn resizes_and_encodes_jpeg_with_optional_grid() {
        let rgba = RgbaImage::from_pixel(2880, 1800, image::Rgba([240, 240, 245, 255]));
        let opts = CaptureOptions {
            max_width: 1440,
            jpeg_quality: 80,
            draw_coordinate_grid: true,
        };
        let frame = encode_rgba_frame(DynamicImage::ImageRgba8(rgba), &opts)
            .expect("should encode synthetic screen");

        assert_eq!(frame.original_width, 2880);
        assert_eq!(frame.original_height, 1800);
        assert_eq!(frame.width, 1440);
        assert_eq!(frame.height, 900);
        assert!(!frame.jpeg_base64.is_empty());

        let decoded = BASE64
            .decode(&frame.jpeg_base64)
            .expect("valid base64 jpeg");
        // JPEG SOI marker 0xFF 0xD8
        assert_eq!(&decoded[..2], &[0xFF, 0xD8]);
        assert_eq!(frame.jpeg_bytes, decoded);
        assert_eq!(frame.surface_tone, SurfaceTone::Light);
    }

    #[test]
    fn estimates_light_and_dark_surface_tones_from_luma() {
        assert_eq!(estimate_surface_tone(&[]), SurfaceTone::Dark);
        assert_eq!(estimate_surface_tone(&[20, 30, 40]), SurfaceTone::Dark);
        assert_eq!(estimate_surface_tone(&[147, 147, 147]), SurfaceTone::Dark);
        assert_eq!(estimate_surface_tone(&[148, 148, 148]), SurfaceTone::Light);
        assert_eq!(estimate_surface_tone(&[240, 245, 250]), SurfaceTone::Light);

        let dark_rgba = RgbaImage::from_pixel(320, 180, image::Rgba([24, 28, 36, 255]));
        let dark_frame = encode_rgba_frame(
            DynamicImage::ImageRgba8(dark_rgba),
            &CaptureOptions::default(),
        )
        .expect("should encode dark screen");
        assert_eq!(dark_frame.surface_tone, SurfaceTone::Dark);
    }
}
