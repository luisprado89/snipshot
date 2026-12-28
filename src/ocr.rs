use image::{RgbaImage, imageops};

#[derive(Clone, Debug)]
pub struct OcrWord {
    pub text: String,
    /// `[x, y, width, height]` en píxeles de la imagen original (antes de escalar).
    pub bounds: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct OcrLine {
    pub words: Vec<OcrWord>,
}

#[derive(Clone, Debug)]
pub struct OcrOutput {
    pub full_text: String,
    pub lines: Vec<OcrLine>,
    pub language: String,
    pub scale_applied: u32,
}

impl OcrOutput {
    pub fn word_count(&self) -> usize {
        self.lines.iter().map(|l| l.words.len()).sum()
    }
}

/// Lista los idiomas de OCR instalados en Windows (ej. `["es-ES", "en-US"]`).
#[cfg(target_os = "windows")]
pub fn available_languages() -> Vec<String> {
    use windows::Media::Ocr::OcrEngine;

    let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for lang in &langs {
        if let Ok(tag) = lang.LanguageTag() {
            out.push(tag.to_string_lossy());
        }
    }
    out
}

#[cfg(not(target_os = "windows"))]
pub fn available_languages() -> Vec<String> {
    Vec::new()
}

/// Preprocesa la imagen antes del OCR:
/// 1. Escala ×2 (o ×3 solo si es muy pequeña) respetando `max_dim` y el padding.
/// 2. Convierte a escala de grises y aplica estiramiento de contraste suave.
/// 3. Si detecta fondo oscuro (modo oscuro), invierte a texto negro sobre fondo blanco.
/// 4. Añade un padding blanco alrededor para no cortar bordes ni paréntesis.
/// Devuelve `(bgra, width, height, scale_applied, pad_px)`.
#[cfg(target_os = "windows")]
fn preprocess_for_ocr(image: &RgbaImage, max_dim: u32) -> (Vec<u8>, u32, u32, u32, u32) {
    let orig_w = image.width().max(1);
    let orig_h = image.height().max(1);

    let pad: u32 = 16;

    // ×3 solo para tiras muy pequeñas (< 48px de alto).
    // Para texto normal de escritorio/código, ×2 evita que el anti-aliasing pegue palabras.
    let desired_scale = if orig_h < 48 {
        3
    } else if orig_h < 900 || orig_w < 1200 {
        2
    } else {
        1
    };

    let mut scale = desired_scale;
    while scale > 1
        && (orig_w * scale + pad * 2 > max_dim || orig_h * scale + pad * 2 > max_dim)
    {
        scale -= 1;
    }

    let resized;
    let src = if scale > 1 {
        resized = imageops::resize(
            image,
            orig_w * scale,
            orig_h * scale,
            imageops::FilterType::CatmullRom,
        );
        &resized
    } else {
        image
    };

    let w = src.width();
    let h = src.height();
    let raw = src.as_raw();

    // Calcular histograma y luminancia media para contraste suave + detección de modo oscuro.
    let mut hist = [0u32; 256];
    let mut total = 0u32;
    let mut sum_lum = 0u64;
    let stride = if raw.len() > 400_000 { 16 } else { 4 };
    let mut i = 0;
    while i + 3 < raw.len() {
        let l = (0.299 * raw[i] as f32 + 0.587 * raw[i + 1] as f32 + 0.114 * raw[i + 2] as f32)
            .round()
            .clamp(0.0, 255.0) as usize;
        hist[l] += 1;
        sum_lum += l as u64;
        total += 1;
        i += stride;
    }

    let avg_lum = if total > 0 {
        sum_lum as f32 / total as f32
    } else {
        255.0
    };
    let is_dark_mode = avg_lum < 128.0;

    let (low, high) = if total > 0 {
        let p_low = (total as f32 * 0.01) as u32;
        let p_high = (total as f32 * 0.99) as u32;
        let mut acc = 0u32;
        let mut lo = 0u8;
        let mut hi = 255u8;
        let mut got_lo = false;
        for (val, &cnt) in hist.iter().enumerate() {
            acc += cnt;
            if !got_lo && acc >= p_low {
                lo = val as u8;
                got_lo = true;
            }
            if acc >= p_high {
                hi = val as u8;
                break;
            }
        }
        (lo as f32, hi as f32)
    } else {
        (0.0, 255.0)
    };

    let span = (high - low).max(1.0);
    let apply_stretch = span >= 40.0 && span < 235.0;

    // Crear lienzo con padding blanco alrededor (255, 255, 255, 255)
    let out_w = w + pad * 2;
    let out_h = h + pad * 2;
    let mut bgra = vec![255u8; (out_w * out_h * 4) as usize];

    for y in 0..h {
        let dst_row = ((y + pad) * out_w + pad) as usize * 4;
        let src_row = (y * w) as usize * 4;
        for x in 0..w {
            let si = src_row + x as usize * 4;
            let mut l = 0.299 * raw[si] as f32
                + 0.587 * raw[si + 1] as f32
                + 0.114 * raw[si + 2] as f32;
            if apply_stretch {
                l = ((l - low) / span * 255.0).clamp(0.0, 255.0);
            }
            // Invertir si es modo oscuro: texto negro sobre fondo blanco mejora el OCR.
            if is_dark_mode {
                l = 255.0 - l;
            }
            let g = l.round().clamp(0.0, 255.0) as u8;
            let di = dst_row + x as usize * 4;
            bgra[di] = g;
            bgra[di + 1] = g;
            bgra[di + 2] = g;
            bgra[di + 3] = 255;
        }
    }

    (bgra, out_w, out_h, scale, pad)
}

#[cfg(target_os = "windows")]
fn create_engine(
    preferred_lang: Option<&str>,
) -> Result<(windows::Media::Ocr::OcrEngine, String), Box<dyn std::error::Error>> {
    use windows::Globalization::Language;
    use windows::Media::Ocr::OcrEngine;
    use windows::core::HSTRING;

    if let Some(tag) = preferred_lang {
        let htag = HSTRING::from(tag);
        if let Ok(lang) = Language::CreateLanguage(&htag)
            && let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang)
        {
            return Ok((engine, tag.to_owned()));
        }
    }

    // Priorizar español o inglés si están disponibles, o perfil del usuario.
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        let tag = engine
            .RecognizerLanguage()
            .and_then(|l| l.LanguageTag())
            .map(|t| t.to_string_lossy())
            .unwrap_or_else(|_| "sistema".to_owned());
        return Ok((engine, tag));
    }

    let langs = OcrEngine::AvailableRecognizerLanguages()?;
    if langs.Size()? == 0 {
        return Err("No hay ningún paquete de idioma OCR instalado en Windows".into());
    }

    let mut chosen = langs.GetAt(0)?;
    for lang in &langs {
        if let Ok(tag) = lang.LanguageTag() {
            let s = tag.to_string_lossy().to_lowercase();
            if s.starts_with("es") || s.starts_with("en") {
                chosen = lang;
                break;
            }
        }
    }

    let tag = chosen.LanguageTag()?.to_string_lossy();
    let engine = OcrEngine::TryCreateFromLanguage(&chosen)?;
    Ok((engine, tag))
}

#[cfg(target_os = "windows")]
pub fn extract_text(
    image: &RgbaImage,
    preferred_lang: Option<&str>,
) -> Result<OcrOutput, Box<dyn std::error::Error>> {
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    if image.width() == 0 || image.height() == 0 {
        return Ok(OcrOutput {
            full_text: String::new(),
            lines: Vec::new(),
            language: preferred_lang.unwrap_or("sistema").to_owned(),
            scale_applied: 1,
        });
    }

    let max_dim = OcrEngine::MaxImageDimension()?;
    let (engine, language) = create_engine(preferred_lang)?;
    let (bgra, w, h, scale, pad) = preprocess_for_ocr(image, max_dim);

    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let buffer = writer.DetachBuffer()?;

    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
        BitmapAlphaMode::Premultiplied,
    )?;

    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let win_lines = result.Lines()?;
    let inv_scale = 1.0 / scale as f32;
    let pad_f = pad as f32;

    let mut raw_lines: Vec<(f32, f32, String, Vec<OcrWord>)> =
        Vec::with_capacity(win_lines.Size()? as usize);

    for line in &win_lines {
        let win_words = line.Words()?;
        let mut words = Vec::with_capacity(win_words.Size()? as usize);

        for word in &win_words {
            let rect = word.BoundingRect()?;
            // Restar el padding antes de dividir por la escala para que el resaltado sea exacto.
            let bx = ((rect.X - pad_f) * inv_scale).max(0.0);
            let by = ((rect.Y - pad_f) * inv_scale).max(0.0);
            let bw = rect.Width * inv_scale;
            let bh = rect.Height * inv_scale;
            words.push(OcrWord {
                text: word.Text()?.to_string_lossy(),
                bounds: [bx, by, bw, bh],
            });
        }

        if words.is_empty() {
            continue;
        }

        // Ordenar palabras de izquierda a derecha dentro de la misma línea.
        words.sort_by(|a, b| a.bounds[0].total_cmp(&b.bounds[0]));

        let line_text = words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");

        if line_text.trim().is_empty() {
            continue;
        }

        let top_y = words.iter().map(|w| w.bounds[1]).fold(f32::INFINITY, f32::min);
        let bottom_y = words
            .iter()
            .map(|w| w.bounds[1] + w.bounds[3])
            .fold(0.0_f32, f32::max);

        raw_lines.push((top_y, bottom_y, line_text, words));
    }

    // Ordenar líneas de arriba abajo.
    raw_lines.sort_by(|a, b| a.0.total_cmp(&b.0));

    // Calcular altura media de línea para detectar párrafos (doble salto de línea).
    let avg_height = if raw_lines.is_empty() {
        16.0
    } else {
        let sum_h: f32 = raw_lines.iter().map(|(t, b, _, _)| (b - t).max(1.0)).sum();
        sum_h / raw_lines.len() as f32
    };

    let mut full_text = String::new();
    let mut lines = Vec::with_capacity(raw_lines.len());
    let mut prev_bottom: Option<f32> = None;

    for (top_y, bottom_y, line_text, words) in raw_lines {
        if let Some(pb) = prev_bottom {
            let gap = top_y - pb;
            if gap > avg_height * 0.9 {
                full_text.push_str("\n\n");
            } else {
                full_text.push('\n');
            }
        }
        full_text.push_str(&line_text);
        prev_bottom = Some(bottom_y);
        lines.push(OcrLine { words });
    }

    Ok(OcrOutput {
        full_text,
        lines,
        language,
        scale_applied: scale,
    })
}

#[cfg(not(target_os = "windows"))]
pub fn extract_text(
    _image: &RgbaImage,
    _preferred_lang: Option<&str>,
) -> Result<OcrOutput, Box<dyn std::error::Error>> {
    Err("OCR nativo solo está implementado en Windows por ahora".into())
}