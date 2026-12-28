use std::path::Path;

fn main() {
    #[cfg(windows)]
    {
        let out_dir = std::env::var("OUT_DIR").expect("No se encontró OUT_DIR");
        let ico_path = Path::new(&out_dir).join("snipshot.ico");

        // Genera el icono índigo con la mira blanca en memoria (256x256) y lo guarda como .ico
        generate_icon(&ico_path);

        let mut res = winres::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.set("ProductName", "Snipshot");
        res.set("FileDescription", "Capturas de pantalla, anotaciones y OCR nativo");
        res.compile().expect("No se pudo compilar el recurso de Windows (.ico)");
    }
}

#[cfg(windows)]
fn generate_icon(path: &Path) {
    use image::{ImageFormat, Rgba, RgbaImage};

    let size = 256u32;
    let mut img = RgbaImage::new(size, size);

    let bg = Rgba([99, 102, 241, 255]); // Indigo-500 (#6366F1)
    let white = Rgba([255, 255, 255, 255]);
    let radius = 48.0_f32;

    // 1. Fondo redondeado índigo
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32;
            let fy = y as f32;
            let inside = if fx < radius && fy < radius {
                (fx - radius).hypot(fy - radius) <= radius
            } else if fx >= size as f32 - radius && fy < radius {
                (fx - (size as f32 - radius)).hypot(fy - radius) <= radius
            } else if fx < radius && fy >= size as f32 - radius {
                (fx - radius).hypot(fy - (size as f32 - radius)) <= radius
            } else if fx >= size as f32 - radius && fy >= size as f32 - radius {
                (fx - (size as f32 - radius)).hypot(fy - (size as f32 - radius)) <= radius
            } else {
                true
            };
            if inside {
                img.put_pixel(x, y, bg);
            }
        }
    }

    // 2. Esquinas blancas de la mira
    let pad = 52u32;
    let len = 46u32;
    let thick = 18u32;

    let mut fill_rect = |x0: u32, y0: u32, w: u32, h: u32| {
        for y in y0..(y0 + h).min(size) {
            for x in x0..(x0 + w).min(size) {
                img.put_pixel(x, y, white);
            }
        }
    };

    // Superior izquierda
    fill_rect(pad, pad, len, thick);
    fill_rect(pad, pad, thick, len);
    // Superior derecha
    fill_rect(size - pad - len, pad, len, thick);
    fill_rect(size - pad - thick, pad, thick, len);
    // Inferior izquierda
    fill_rect(pad, size - pad - thick, len, thick);
    fill_rect(pad, size - pad - len, thick, len);
    // Inferior derecha
    fill_rect(size - pad - len, size - pad - thick, len, thick);
    fill_rect(size - pad - thick, size - pad - len, thick, len);

    // 3. Punto central blanco
    let cx = size as f32 / 2.0;
    let cy = size as f32 / 2.0;
    let dot_r = 22.0_f32;
    for y in 0..size {
        for x in 0..size {
            if (x as f32 - cx).hypot(y as f32 - cy) <= dot_r {
                img.put_pixel(x, y, white);
            }
        }
    }

    img.save_with_format(path, ImageFormat::Ico)
        .expect("No se pudo guardar snipshot.ico");
}