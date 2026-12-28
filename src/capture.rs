use arboard::{Clipboard, ImageData};
use image::{RgbaImage, imageops};
use std::borrow::Cow;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use xcap::Monitor;

pub struct CapturedMonitor {
    pub image: RgbaImage,
    pub x: i32,
    pub y: i32,
    /// `[x, y, width, height]` del monitor principal dentro de `image`.
    pub primary_rect: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub fn capture_all_monitors() -> Result<CapturedMonitor, Box<dyn std::error::Error>> {
    let monitors = Monitor::all()?;
    if monitors.is_empty() {
        return Err("No se encontraron monitores conectados".into());
    }

    // 1. Capturar cada monitor junto con su posición real y si es el principal
    let mut parts: Vec<(i32, i32, bool, RgbaImage)> = Vec::with_capacity(monitors.len());
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;

    for monitor in monitors {
        let x = monitor.x()?;
        let y = monitor.y()?;
        let is_primary = monitor.is_primary().unwrap_or(false);
        let image = monitor.capture_image()?;
        let right = x + image.width() as i32;
        let bottom = y + image.height() as i32;

        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(right);
        max_y = max_y.max(bottom);

        parts.push((x, y, is_primary, image));
    }

    // Si solo hay un monitor, devolverlo directamente sin copiar memoria
    if parts.len() == 1 {
        let (x, y, _, image) = parts.pop().unwrap();
        let w = image.width() as f32;
        let h = image.height() as f32;
        return Ok(CapturedMonitor {
            image,
            x,
            y,
            primary_rect: [0.0, 0.0, w, h],
        });
    }

    // 2. Componer todos los monitores en una sola imagen (Bounding Box)
    let total_w = (max_x - min_x).max(1) as u32;
    let total_h = (max_y - min_y).max(1) as u32;
    let mut canvas = RgbaImage::new(total_w, total_h);
    let mut primary_rect = [0.0, 0.0, total_w as f32, total_h as f32];

    for (x, y, is_primary, img) in parts {
        let offset_x = (x - min_x) as i64;
        let offset_y = (y - min_y) as i64;
        if is_primary {
            primary_rect = [
                offset_x as f32,
                offset_y as f32,
                img.width() as f32,
                img.height() as f32,
            ];
        }
        imageops::replace(&mut canvas, &img, offset_x, offset_y);
    }

    Ok(CapturedMonitor {
        image: canvas,
        x: min_x,
        y: min_y,
        primary_rect,
    })
}

pub fn crop_image(image: &RgbaImage, rect: PixelRect) -> RgbaImage {
    let x = rect.x.min(image.width().saturating_sub(1));
    let y = rect.y.min(image.height().saturating_sub(1));
    let w = rect.width.min(image.width().saturating_sub(x)).max(1);
    let h = rect.height.min(image.height().saturating_sub(y)).max(1);
    imageops::crop_imm(image, x, y, w, h).to_image()
}

pub fn copy_image_to_clipboard(image: &RgbaImage) -> Result<(), Box<dyn std::error::Error>> {
    let mut clipboard = Clipboard::new()?;
    let image_data = ImageData {
        width: image.width() as usize,
        height: image.height() as usize,
        bytes: Cow::Borrowed(image.as_raw()),
    };
    clipboard.set_image(image_data)?;
    Ok(())
}

pub fn next_capture_filename() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("snipshot_{secs}.png")
}

pub fn save_png(image: &RgbaImage, path: impl AsRef<Path>) -> Result<(), Box<dyn std::error::Error>> {
    image.save(path)?;
    Ok(())
}