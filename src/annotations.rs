use crate::egui_window;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use egui::{Color32, FontFamily, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};
use image::RgbaImage;
use std::sync::OnceLock;

pub const PALETTE: [Color32; 12] = [
    Color32::from_rgb(239, 68, 68),  // Rojo
    Color32::from_rgb(249, 115, 22), // Naranja
    Color32::from_rgb(250, 204, 21), // Amarillo flúor
    Color32::from_rgb(16, 185, 129), // Verde esmeralda
    Color32::from_rgb(132, 204, 22), // Lima
    Color32::from_rgb(6, 182, 212),  // Cian
    Color32::from_rgb(59, 130, 246), // Azul
    Color32::from_rgb(99, 102, 241), // Índigo
    Color32::from_rgb(168, 85, 247), // Morado
    Color32::from_rgb(236, 72, 153), // Rosa
    Color32::WHITE,
    Color32::from_rgb(17, 24, 39), // Casi negro
];

pub const MIN_THICKNESS: f32 = 1.0;
pub const MAX_THICKNESS: f32 = 24.0;
pub const MIN_BLUR_BLOCK: u32 = 4;
pub const MAX_BLUR_BLOCK: u32 = 40;
pub const MIN_FONT_SIZE: f32 = 12.0;
pub const MAX_FONT_SIZE: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Line,
    Arrow,
    Rectangle,
    Circle,
    Pen,
    Marker,
    Blur,
    Text,
}

/// Todas las coordenadas se almacenan en **píxeles reales de la imagen**
/// para que sigan alineadas aunque el usuario redimensione la ventana de vista previa.
#[derive(Clone, Debug)]
pub enum Annotation {
    Arrow {
        start: Pos2,
        end: Pos2,
        color: Color32,
        thickness: f32,
    },
    Line {
        start: Pos2,
        end: Pos2,
        color: Color32,
        thickness: f32,
    },
    Rectangle {
        rect: Rect,
        color: Color32,
        thickness: f32,
    },
    Circle {
        rect: Rect,
        color: Color32,
        thickness: f32,
    },
    Pen {
        points: Vec<Pos2>,
        color: Color32,
        thickness: f32,
    },
    Marker {
        start: Pos2,
        end: Pos2,
        color: Color32,
        thickness: f32,
    },
    Blur {
        rect: Rect,
        block_size: u32,
    },
    Text {
        pos: Pos2,
        text: String,
        color: Color32,
        font_size: f32,
        bold: bool,
    },
}

pub struct AnnotationState {
    pub tool: Tool,
    pub color: Color32,
    pub thickness: f32,
    pub blur_block: u32,
    pub font_size: f32,
    pub text_bold: bool,
    pub items: Vec<Annotation>,
    pub redo_stack: Vec<Annotation>,
}

impl Default for AnnotationState {
    fn default() -> Self {
        Self {
            tool: Tool::Select,
            color: PALETTE[0], // Rojo clásico tipo Lightshot
            thickness: 3.5,
            blur_block: 12,
            font_size: 24.0,
            text_bold: true,
            items: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl AnnotationState {
    pub fn push(&mut self, item: Annotation) {
        self.items.push(item);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(item) = self.items.pop() {
            self.redo_stack.push(item);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(item) = self.redo_stack.pop() {
            self.items.push(item);
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.items.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Ajusta el grosor / escala de blur / tamaño de fuente según la herramienta activa.
    /// Devuelve una etiqueta breve lista para mostrar al usuario (ej. `"Grosor: 5 px"`).
    pub fn adjust_size(&mut self, delta_steps: f32, editing_text: bool) -> Option<String> {
        if editing_text || self.tool == Tool::Text {
            self.font_size = (self.font_size + delta_steps * 2.0)
                .round()
                .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
            Some(format!("Texto: {} px", self.font_size as u32))
        } else if self.tool == Tool::Blur {
            let next = (self.blur_block as f32 + delta_steps * 2.0)
                .round()
                .clamp(MIN_BLUR_BLOCK as f32, MAX_BLUR_BLOCK as f32) as u32;
            self.blur_block = next;
            Some(format!("Blur: {} px", self.blur_block))
        } else if matches!(
            self.tool,
            Tool::Line
                | Tool::Arrow
                | Tool::Rectangle
                | Tool::Circle
                | Tool::Pen
                | Tool::Marker
        ) {
            self.thickness = ((self.thickness + delta_steps * 0.5) * 2.0).round() / 2.0;
            self.thickness = self.thickness.clamp(MIN_THICKNESS, MAX_THICKNESS);
            Some(format!("Grosor: {:.1} px", self.thickness))
        } else {
            None
        }
    }
}

pub fn text_font_id(size: f32, bold: bool) -> FontId {
    let family = if bold {
        egui_window::bold_font_family()
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, family)
}

fn baked_font(bold: bool) -> Option<&'static FontRef<'static>> {
    if bold {
        static FONT_BOLD: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
        FONT_BOLD
            .get_or_init(|| FontRef::try_from_slice(egui_window::ui_bold_font_bytes()).ok())
            .as_ref()
    } else {
        static FONT_REG: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
        FONT_REG
            .get_or_init(|| FontRef::try_from_slice(egui_window::ui_font_bytes()).ok())
            .as_ref()
    }
}

/// Calcula la caja envolvente (en píxeles reales de imagen) de una anotación de texto multilínea.
/// Usa la misma fuente `ab_glyph` que `bake_annotations` para que el hit-testing sea preciso.
pub fn text_bounds_px(item: &Annotation) -> Option<Rect> {
    let Annotation::Text {
        pos,
        text,
        font_size,
        bold,
        ..
    } = item
    else {
        return None;
    };

    if text.is_empty() {
        return None;
    }

    let Some(font) = baked_font(*bold) else {
        return Some(Rect::from_min_size(*pos, Vec2::new(60.0, *font_size)));
    };

    let scale = PxScale::from((*font_size).max(8.0));
    let scaled = font.as_scaled(scale);
    let line_height = scaled.height() + scaled.line_gap();

    let mut max_w: f32 = 0.0;
    let mut lines = 0usize;
    for line in text.split('\n') {
        lines += 1;
        let mut w = 0.0f32;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in line.chars() {
            let gid = scaled.scaled_glyph(ch).id;
            if let Some(p) = prev {
                w += scaled.kern(p, gid);
            }
            w += scaled.h_advance(gid);
            prev = Some(gid);
        }
        max_w = max_w.max(w);
    }

    let height = (lines.max(1) as f32) * line_height;
    let pad = 4.0;
    Some(Rect::from_min_size(
        *pos - Vec2::splat(pad),
        Vec2::new(max_w.max(16.0) + pad * 2.0, height + pad * 2.0),
    ))
}

/// Dibuja una anotación (almacenada en píxeles de la imagen) mapeada al rectángulo `display_rect`.
pub fn draw_annotation_live(
    painter: &egui::Painter,
    item: &Annotation,
    image: &RgbaImage,
    display_rect: Rect,
) {
    let img_w = image.width().max(1) as f32;
    let img_h = image.height().max(1) as f32;
    let sx = display_rect.width() / img_w;
    let sy = display_rect.height() / img_h;
    let scale = (sx + sy) * 0.5;

    let to_screen = |p: Pos2| Pos2::new(display_rect.left() + p.x * sx, display_rect.top() + p.y * sy);
    let to_screen_rect = |r: Rect| Rect::from_min_max(to_screen(r.min), to_screen(r.max));

    match item {
        Annotation::Arrow {
            start,
            end,
            color,
            thickness,
        } => {
            draw_arrow_live(
                painter,
                to_screen(*start),
                to_screen(*end),
                *color,
                (*thickness * scale).max(1.0),
            );
        }
        Annotation::Line {
            start,
            end,
            color,
            thickness,
        } => {
            painter.line_segment(
                [to_screen(*start), to_screen(*end)],
                Stroke::new((*thickness * scale).max(1.0), *color),
            );
        }
        Annotation::Rectangle {
            rect,
            color,
            thickness,
        } => {
            painter.rect_stroke(
                to_screen_rect(*rect),
                0.0,
                Stroke::new((*thickness * scale).max(1.0), *color),
                StrokeKind::Middle,
            );
        }
        Annotation::Circle {
            rect,
            color,
            thickness,
        } => {
            let sr = to_screen_rect(*rect);
            let center = sr.center();
            let rx = sr.width().abs() * 0.5;
            let ry = sr.height().abs() * 0.5;
            painter.add(egui::Shape::ellipse_stroke(
                center,
                Vec2::new(rx, ry),
                Stroke::new((*thickness * scale).max(1.0), *color),
            ));
        }
        Annotation::Pen {
            points,
            color,
            thickness,
        } => {
            let t = (*thickness * scale).max(1.0);
            if points.len() >= 2 {
                let mapped: Vec<Pos2> = points.iter().map(|&p| to_screen(p)).collect();
                painter.add(egui::Shape::line(mapped, Stroke::new(t, *color)));
            } else if let Some(&p) = points.first() {
                painter.circle_filled(to_screen(p), t * 0.5, *color);
            }
        }
        Annotation::Marker {
            start,
            end,
            color,
            thickness,
        } => {
            let t = (*thickness * 3.5 * scale).max(8.0);
            let translucent = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 105);
            painter.line_segment(
                [to_screen(*start), to_screen(*end)],
                Stroke::new(t, translucent),
            );
        }
        Annotation::Blur { rect, block_size } => {
            draw_blur_live(painter, *rect, *block_size, image, display_rect);
        }
        Annotation::Text {
            pos,
            text,
            color,
            font_size,
            bold,
        } => {
            if !text.is_empty() {
                let sp = to_screen(*pos);
                let size = (*font_size * scale).max(8.0);
                let font_id = text_font_id(size, *bold);
                painter.text(sp, egui::Align2::LEFT_TOP, text, font_id, *color);
            }
        }
    }
}

fn arrow_geometry(start: Pos2, end: Pos2, thickness: f32) -> Option<(Pos2, Pos2, Pos2, Pos2)> {
    let dir = end - start;
    let len = dir.length();
    if len < 2.0 {
        return None;
    }
    let unit = dir / len;
    let perp = Vec2::new(-unit.y, unit.x);
    let head_len = (thickness * 4.5).max(12.0).min(len * 0.75);
    let head_half_w = head_len * 0.52;

    let base = end - unit * head_len;
    let line_end = end - unit * (head_len * 0.72);
    let left = base + perp * head_half_w;
    let right = base - perp * head_half_w;
    Some((line_end, end, left, right))
}

fn draw_arrow_live(
    painter: &egui::Painter,
    start: Pos2,
    end: Pos2,
    color: Color32,
    thickness: f32,
) {
    let Some((line_end, tip, left, right)) = arrow_geometry(start, end, thickness) else {
        return;
    };
    painter.line_segment([start, line_end], Stroke::new(thickness, color));
    painter.add(egui::Shape::convex_polygon(
        vec![tip, left, right],
        color,
        Stroke::NONE,
    ));
}

fn draw_blur_live(
    painter: &egui::Painter,
    rect_px: Rect,
    block_size: u32,
    image: &RgbaImage,
    display_rect: Rect,
) {
    let img_w = image.width();
    let img_h = image.height();
    let sx = display_rect.width() / img_w.max(1) as f32;
    let sy = display_rect.height() / img_h.max(1) as f32;

    let px_x0 = rect_px.left().floor().clamp(0.0, img_w.saturating_sub(1) as f32) as u32;
    let px_y0 = rect_px.top().floor().clamp(0.0, img_h.saturating_sub(1) as f32) as u32;
    let px_x1 = rect_px.right().ceil().clamp(px_x0 as f32 + 1.0, img_w as f32) as u32;
    let px_y1 = rect_px.bottom().ceil().clamp(px_y0 as f32 + 1.0, img_h as f32) as u32;

    let step = block_size.max(4);
    let mut by = px_y0;
    while by < px_y1 {
        let next_y = (by + step).min(px_y1);
        let mut bx = px_x0;
        while bx < px_x1 {
            let next_x = (bx + step).min(px_x1);
            let avg = average_block_color(image, bx, by, next_x, next_y);
            let block_rect = Rect::from_min_max(
                Pos2::new(
                    display_rect.left() + bx as f32 * sx,
                    display_rect.top() + by as f32 * sy,
                ),
                Pos2::new(
                    display_rect.left() + next_x as f32 * sx,
                    display_rect.top() + next_y as f32 * sy,
                ),
            );
            painter.rect_filled(block_rect, 0.0, Color32::from_rgb(avg[0], avg[1], avg[2]));
            bx = next_x;
        }
        by = next_y;
    }
}

fn average_block_color(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> [u8; 3] {
    let mut r = 0u64;
    let mut g = 0u64;
    let mut b = 0u64;
    let mut count = 0u64;

    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel(x, y);
            r += p[0] as u64;
            g += p[1] as u64;
            b += p[2] as u64;
            count += 1;
        }
    }

    if count == 0 {
        return [0, 0, 0];
    }
    [(r / count) as u8, (g / count) as u8, (b / count) as u8]
}

/// Aplica todas las anotaciones sobre una copia de la imagen en píxeles reales.
pub fn bake_annotations(base: &RgbaImage, items: &[Annotation]) -> RgbaImage {
    let mut out = base.clone();
    if items.is_empty() {
        return out;
    }

    for item in items {
        match item {
            Annotation::Blur { rect, block_size } => {
                pixelate_region(
                    &mut out,
                    rect.left(),
                    rect.top(),
                    rect.right(),
                    rect.bottom(),
                    (*block_size).max(4),
                );
            }
            Annotation::Line {
                start,
                end,
                color,
                thickness,
            } => {
                let t = (*thickness).max(1.0);
                let c = color.to_srgba_unmultiplied();
                draw_thick_segment(&mut out, (start.x, start.y), (end.x, end.y), t, c);
            }
            Annotation::Rectangle {
                rect,
                color,
                thickness,
            } => {
                let (x0, y0) = (rect.left(), rect.top());
                let (x1, y1) = (rect.right(), rect.bottom());
                let t = (*thickness).max(1.0);
                let c = color.to_srgba_unmultiplied();
                draw_thick_segment(&mut out, (x0, y0), (x1, y0), t, c);
                draw_thick_segment(&mut out, (x1, y0), (x1, y1), t, c);
                draw_thick_segment(&mut out, (x1, y1), (x0, y1), t, c);
                draw_thick_segment(&mut out, (x0, y1), (x0, y0), t, c);
            }
            Annotation::Circle {
                rect,
                color,
                thickness,
            } => {
                let center = rect.center();
                let rx = (rect.width().abs() * 0.5).max(1.0);
                let ry = (rect.height().abs() * 0.5).max(1.0);
                let t = (*thickness).max(1.0);
                let c = color.to_srgba_unmultiplied();
                let steps = 72usize;
                for i in 0..steps {
                    let a0 = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    let a1 = ((i + 1) as f32 / steps as f32) * std::f32::consts::TAU;
                    let p0 = (center.x + a0.cos() * rx, center.y + a0.sin() * ry);
                    let p1 = (center.x + a1.cos() * rx, center.y + a1.sin() * ry);
                    draw_thick_segment(&mut out, p0, p1, t, c);
                }
            }
            Annotation::Pen {
                points,
                color,
                thickness,
            } => {
                let t = (*thickness).max(1.0);
                let c = color.to_srgba_unmultiplied();
                if points.len() == 1 {
                    draw_filled_circle(&mut out, points[0].x, points[0].y, t * 0.5, c);
                } else {
                    for pair in points.windows(2) {
                        draw_thick_segment(
                            &mut out,
                            (pair[0].x, pair[0].y),
                            (pair[1].x, pair[1].y),
                            t,
                            c,
                        );
                    }
                }
            }
            Annotation::Marker {
                start,
                end,
                color,
                thickness,
            } => {
                let t = (*thickness * 3.5).max(8.0);
                let c = [color.r(), color.g(), color.b(), 105];
                draw_thick_segment(&mut out, (start.x, start.y), (end.x, end.y), t, c);
            }
            Annotation::Arrow {
                start,
                end,
                color,
                thickness,
            } => {
                let t = (*thickness).max(1.0);
                if let Some((line_end, tip, left, right)) = arrow_geometry(*start, *end, t) {
                    let c = color.to_srgba_unmultiplied();
                    draw_thick_segment(
                        &mut out,
                        (start.x, start.y),
                        (line_end.x, line_end.y),
                        t,
                        c,
                    );
                    draw_filled_triangle(
                        &mut out,
                        (tip.x, tip.y),
                        (left.x, left.y),
                        (right.x, right.y),
                        c,
                    );
                }
            }
            Annotation::Text {
                pos,
                text,
                color,
                font_size,
                bold,
            } => {
                if !text.is_empty() {
                    let px_size = (*font_size).max(8.0);
                    let fg = color.to_srgba_unmultiplied();
                    draw_text_baked(&mut out, pos.x, pos.y, text, px_size, *bold, fg);
                }
            }
        }
    }

    out
}

fn pixelate_region(img: &mut RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32, step: u32) {
    let w = img.width();
    let h = img.height();
    let sx = x0.min(x1).floor().clamp(0.0, w as f32) as u32;
    let sy = y0.min(y1).floor().clamp(0.0, h as f32) as u32;
    let ex = x0.max(x1).ceil().clamp(0.0, w as f32) as u32;
    let ey = y0.max(y1).ceil().clamp(0.0, h as f32) as u32;

    let mut by = sy;
    while by < ey {
        let next_y = (by + step).min(ey);
        let mut bx = sx;
        while bx < ex {
            let next_x = (bx + step).min(ex);
            let avg = average_block_color(img, bx, by, next_x, next_y);
            for y in by..next_y {
                for x in bx..next_x {
                    img.put_pixel(x, y, image::Rgba([avg[0], avg[1], avg[2], 255]));
                }
            }
            bx = next_x;
        }
        by = next_y;
    }
}

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 4], coverage: f32) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let alpha = (color[3] as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let inv = 1.0 - alpha;
    let dst = img.get_pixel_mut(x as u32, y as u32);
    dst[0] = (color[0] as f32 * alpha + dst[0] as f32 * inv).round() as u8;
    dst[1] = (color[1] as f32 * alpha + dst[1] as f32 * inv).round() as u8;
    dst[2] = (color[2] as f32 * alpha + dst[2] as f32 * inv).round() as u8;
    dst[3] = 255;
}

fn draw_filled_circle(img: &mut RgbaImage, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
    let min_x = (cx - radius - 1.0).floor() as i32;
    let max_x = (cx + radius + 1.0).ceil() as i32;
    let min_y = (cy - radius - 1.0).floor() as i32;
    let max_y = (cy + radius + 1.0).ceil() as i32;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(img, x, y, color, cov);
            }
        }
    }
}

fn draw_thick_segment(
    img: &mut RgbaImage,
    a: (f32, f32),
    b: (f32, f32),
    thickness: f32,
    color: [u8; 4],
) {
    let r = thickness * 0.5;
    let min_x = (a.0.min(b.0) - r - 1.0).floor().max(0.0) as i32;
    let max_x = (a.0.max(b.0) + r + 1.0).ceil().min(img.width() as f32) as i32;
    let min_y = (a.1.min(b.1) - r - 1.0).floor().max(0.0) as i32;
    let max_y = (a.1.max(b.1) + r + 1.0).ceil().min(img.height() as f32) as i32;

    let abx = b.0 - a.0;
    let aby = b.1 - a.1;
    let ab_len_sq = abx * abx + aby * aby;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32;
            let py = y as f32;
            let t = if ab_len_sq > 1e-6 {
                (((px - a.0) * abx + (py - a.1) * aby) / ab_len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let qx = a.0 + abx * t;
            let qy = a.1 + aby * t;
            let d = ((px - qx).powi(2) + (py - qy).powi(2)).sqrt();
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(img, x, y, color, cov);
            }
        }
    }
}

fn draw_filled_triangle(
    img: &mut RgbaImage,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    color: [u8; 4],
) {
    let min_x = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as i32;
    let max_x = p0.0.max(p1.0).max(p2.0).ceil().min(img.width() as f32) as i32;
    let min_y = p0.1.min(p1.1).min(p2.1).floor().max(0.0) as i32;
    let max_y = p0.1.max(p1.1).max(p2.1).ceil().min(img.height() as f32) as i32;

    let edge = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        (c.0 - a.0) * (b.1 - a.1) - (c.1 - a.1) * (b.0 - a.0)
    };
    let area = edge(p0, p1, p2);
    if area.abs() < 1e-4 {
        return;
    }

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(p1, p2, p);
            let w1 = edge(p2, p0, p);
            let w2 = edge(p0, p1, p);
            let inside = if area > 0.0 {
                w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0
            } else {
                w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0
            };
            if inside {
                blend_pixel(img, x, y, color, 1.0);
            }
        }
    }
}

fn draw_text_baked(
    img: &mut RgbaImage,
    start_x: f32,
    start_y: f32,
    text: &str,
    px_size: f32,
    bold: bool,
    color: [u8; 4],
) {
    let Some(font) = baked_font(bold) else {
        return;
    };
    let scale = PxScale::from(px_size);
    let scaled = font.as_scaled(scale);

    let mut caret_x = start_x;
    let mut baseline_y = start_y + scaled.ascent();
    let mut prev: Option<ab_glyph::GlyphId> = None;

    for ch in text.chars() {
        if ch == '\n' {
            caret_x = start_x;
            baseline_y += scaled.height() + scaled.line_gap();
            prev = None;
            continue;
        }
        let glyph = scaled.scaled_glyph(ch);
        if let Some(p) = prev {
            caret_x += scaled.kern(p, glyph.id);
        }
        let positioned = ab_glyph::Glyph {
            id: glyph.id,
            scale,
            position: ab_glyph::point(caret_x, baseline_y),
        };
        if let Some(outlined) = font.outline_glyph(positioned) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                blend_pixel(
                    img,
                    bounds.min.x as i32 + gx as i32,
                    bounds.min.y as i32 + gy as i32,
                    color,
                    cov,
                );
            });
        }
        caret_x += scaled.h_advance(glyph.id);
        prev = Some(glyph.id);
    }
}
