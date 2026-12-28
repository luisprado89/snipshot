use crate::capture::{self, CapturedMonitor, PixelRect};
use crate::egui_window::{EguiWindow, TiledTexture};
use egui::{Align2, Color32, CursorIcon, FontId, Key, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use image::RgbaImage;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{WindowAttributes, WindowId, WindowLevel};

const ACCENT: Color32 = Color32::from_rgb(99, 102, 241); // Indigo-500
const SCRIM: Color32 = Color32::from_black_alpha(125);
const MIN_SELECTION_PX: f32 = 4.0;

pub enum OverlayAction {
    None,
    Cancel,
    Captured(RgbaImage),
    CopyHex(String),
}

pub struct OverlayWindow {
    gui: EguiWindow,
    screenshot: RgbaImage,
    texture: TiledTexture,
    drag_anchor: Option<Pos2>,
    selection: Option<Rect>,
    status_flash: Option<(String, std::time::Instant)>,
    primary_rect: [f32; 4],
    english: bool,
}

impl OverlayWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        capture: CapturedMonitor,
        english: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let width = capture.image.width();
        let height = capture.image.height();

        let attrs = WindowAttributes::default()
            .with_title(if english {
                "Snipshot — Select area"
            } else {
                "Snipshot — Seleccionar área"
            })
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(capture.x, capture.y))
            .with_inner_size(PhysicalSize::new(width, height))
            .with_visible(false);

        let gui = EguiWindow::new(event_loop, attrs)?;
        gui.set_visible(true);
        gui.window.focus_window();
        force_foreground_window(&gui.window);

        Ok(Self {
            gui,
            screenshot: capture.image,
            texture: TiledTexture::default(),
            drag_anchor: None,
            selection: None,
            status_flash: None,
            primary_rect: capture.primary_rect,
            english,
        })
    }

    pub fn id(&self) -> WindowId {
        self.gui.id()
    }

    pub fn handle_window_event(&mut self, event: &WindowEvent) -> OverlayAction {
        match event {
            WindowEvent::Resized(size) => {
                self.gui.handle_resize(size.width, size.height);
            }
            WindowEvent::CloseRequested => return OverlayAction::Cancel,
            WindowEvent::RedrawRequested => return self.render(),
            _ => {}
        }

        self.gui.forward_event(event);
        OverlayAction::None
    }

    fn render(&mut self) -> OverlayAction {
        let mut action = OverlayAction::None;

        let screenshot = &self.screenshot;
        let texture = &mut self.texture;
        let drag_anchor = &mut self.drag_anchor;
        let selection = &mut self.selection;
        let status_flash = &mut self.status_flash;
        let primary_rect_px = self.primary_rect;
        let en = self.english;

        self.gui.render_frame([0.0, 0.0, 0.0, 1.0], |ui| {
            let ctx = ui.ctx().clone();
            texture.ensure_loaded(&ctx, "overlay_screenshot", screenshot);

            let screen_rect = ctx.content_rect();
            let scale_x = screen_rect.width() / screenshot.width().max(1) as f32;
            let scale_y = screen_rect.height() / screenshot.height().max(1) as f32;
            let primary_screen = Rect::from_min_size(
                Pos2::new(
                    screen_rect.left() + primary_rect_px[0] * scale_x,
                    screen_rect.top() + primary_rect_px[1] * scale_y,
                ),
                Vec2::new(
                    primary_rect_px[2] * scale_x,
                    primary_rect_px[3] * scale_y,
                ),
            );
            let hover_pos = ctx.pointer_hover_pos();

            // Atajos: Esc cancela, H copia el HEX bajo el cursor
            ctx.input(|input| {
                if input.key_pressed(Key::Escape) {
                    action = OverlayAction::Cancel;
                } else if input.key_pressed(Key::H)
                    && let Some(pos) = hover_pos
                {
                    let (_, _, rgb) = sample_pixel(screenshot, pos, screen_rect);
                    let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                    let msg = if en {
                        format!("Copied {hex}")
                    } else {
                        format!("Copiado {hex}")
                    };
                    *status_flash = Some((msg, std::time::Instant::now()));
                    action = OverlayAction::CopyHex(hex);
                }
            });

            if matches!(action, OverlayAction::Cancel) {
                return;
            }

            // Captura base a pantalla completa
            texture.paint(ui.painter(), screen_rect);

            // Arrastrar para crear el área de recorte
            let interact = ui.interact(screen_rect, egui::Id::unique("overlay_canvas"), Sense::drag());
            let pointer_pos = ctx.pointer_interact_pos().or(hover_pos);

            if interact.drag_started_by(egui::PointerButton::Primary)
                && let Some(pos) = pointer_pos
            {
                let clamped = clamp_pos(pos, screen_rect);
                *drag_anchor = Some(clamped);
                *selection = Some(Rect::from_min_size(clamped, Vec2::ZERO));
            } else if interact.dragged_by(egui::PointerButton::Primary)
                && let (Some(anchor), Some(pos)) = (*drag_anchor, pointer_pos)
            {
                *selection = Some(Rect::from_two_pos(anchor, clamp_pos(pos, screen_rect)));
            } else if interact.drag_stopped() {
                // Opción A (estilo Herramienta Recortes): al soltar el ratón se abre la vista previa en RAM
                if let Some(sel) = *selection
                    && sel.width() >= MIN_SELECTION_PX
                    && sel.height() >= MIN_SELECTION_PX
                {
                    let px_rect = to_pixel_rect(screenshot, sel, screen_rect);
                    let cropped = capture::crop_image(screenshot, px_rect);
                    action = OverlayAction::Captured(cropped);
                }
                *drag_anchor = None;
                *selection = None;
            }

            ctx.set_cursor_icon(CursorIcon::Crosshair);

            // Velo oscuro y borde de selección
            let painter = ctx.layer_painter(egui::LayerId::new(
                Order::Middle,
                egui::Id::unique("selection_overlay"),
            ));

            match (*selection).filter(|r| r.width() >= 1.0 && r.height() >= 1.0) {
                None => {
                    painter.rect_filled(screen_rect, 0.0, SCRIM);
                    draw_hint_pill(&painter, primary_screen, en);
                }
                Some(sel) => {
                    draw_dim_cutout(&painter, screen_rect, sel);
                    painter.rect_stroke(sel, 0.0, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
                    painter.rect_stroke(
                        sel,
                        0.0,
                        Stroke::new(1.0, Color32::from_white_alpha(200)),
                        StrokeKind::Inside,
                    );
                    let px_rect = to_pixel_rect(screenshot, sel, screen_rect);
                    draw_dimensions_badge(&painter, screen_rect, sel, px_rect);
                }
            }

            // Lupa de color HEX junto al cursor
            if let Some(pos) = hover_pos {
                draw_hex_loupe(&ctx, screenshot, screen_rect, pos, en);
            }

            if let Some((ref msg, started)) = *status_flash {
                if started.elapsed().as_secs_f32() < 1.6 {
                    draw_status_flash(&ctx, primary_screen, msg);
                } else {
                    *status_flash = None;
                }
            }
        });

        let has_flash = self
            .status_flash
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs_f32() < 1.6);
        if matches!(action, OverlayAction::None) && (self.drag_anchor.is_some() || has_flash) {
            self.gui.window.request_redraw();
        }

        action
    }
}

fn sample_pixel(image: &RgbaImage, pos: Pos2, screen_rect: Rect) -> (u32, u32, [u8; 3]) {
    let scale_x = image.width() as f32 / screen_rect.width().max(1.0);
    let scale_y = image.height() as f32 / screen_rect.height().max(1.0);
    let px = ((pos.x - screen_rect.left()) * scale_x)
        .floor()
        .clamp(0.0, image.width().saturating_sub(1) as f32) as u32;
    let py = ((pos.y - screen_rect.top()) * scale_y)
        .floor()
        .clamp(0.0, image.height().saturating_sub(1) as f32) as u32;
    let p = image.get_pixel(px, py);
    (px, py, [p[0], p[1], p[2]])
}

fn to_pixel_rect(image: &RgbaImage, sel: Rect, screen_rect: Rect) -> PixelRect {
    let scale_x = image.width() as f32 / screen_rect.width().max(1.0);
    let scale_y = image.height() as f32 / screen_rect.height().max(1.0);

    let x = ((sel.left() - screen_rect.left()) * scale_x)
        .round()
        .clamp(0.0, image.width().saturating_sub(1) as f32) as u32;
    let y = ((sel.top() - screen_rect.top()) * scale_y)
        .round()
        .clamp(0.0, image.height().saturating_sub(1) as f32) as u32;
    let max_w = image.width().saturating_sub(x).max(1);
    let max_h = image.height().saturating_sub(y).max(1);
    let width = (sel.width() * scale_x).round().clamp(1.0, max_w as f32) as u32;
    let height = (sel.height() * scale_y).round().clamp(1.0, max_h as f32) as u32;

    PixelRect {
        x,
        y,
        width,
        height,
    }
}

fn clamp_pos(pos: Pos2, bounds: Rect) -> Pos2 {
    Pos2::new(
        pos.x.clamp(bounds.left(), bounds.right()),
        pos.y.clamp(bounds.top(), bounds.bottom()),
    )
}

fn draw_dim_cutout(painter: &egui::Painter, screen: Rect, sel: Rect) {
    let strips = [
        Rect::from_min_max(screen.min, Pos2::new(screen.max.x, sel.top())),
        Rect::from_min_max(Pos2::new(screen.min.x, sel.bottom()), screen.max),
        Rect::from_min_max(
            Pos2::new(screen.min.x, sel.top()),
            Pos2::new(sel.left(), sel.bottom()),
        ),
        Rect::from_min_max(
            Pos2::new(sel.right(), sel.top()),
            Pos2::new(screen.max.x, sel.bottom()),
        ),
    ];
    for strip in strips {
        if strip.is_positive() {
            painter.rect_filled(strip, 0.0, SCRIM);
        }
    }
}

fn draw_hint_pill(painter: &egui::Painter, screen: Rect, english: bool) {
    let text = if english {
        "Drag to crop an area  ·  Left-click + H: copy HEX color  ·  Esc: cancel"
    } else {
        "Arrastra para recortar un área  ·  Clic izq. + H: copiar color HEX  ·  Esc: cancelar"
    };
    let font = FontId::proportional(14.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    let pad = Vec2::new(18.0, 10.0);
    let pill = Rect::from_center_size(screen.center(), galley.size() + pad * 2.0);
    painter.rect_filled(pill, 20.0, Color32::from_rgba_unmultiplied(18, 20, 28, 215));
    painter.rect_stroke(
        pill,
        20.0,
        Stroke::new(1.0, Color32::from_white_alpha(40)),
        StrokeKind::Inside,
    );
    painter.text(pill.center(), Align2::CENTER_CENTER, text, font, Color32::WHITE);
}

fn draw_dimensions_badge(
    painter: &egui::Painter,
    screen: Rect,
    sel: Rect,
    px_rect: PixelRect,
) {
    let label = format!("{} × {} px", px_rect.width, px_rect.height);
    let font = FontId::monospace(12.5);
    let galley = painter.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
    let pad = Vec2::new(8.0, 4.0);
    let size = galley.size() + pad * 2.0;

    let x = sel
        .left()
        .clamp(screen.left() + 4.0, (screen.right() - size.x - 4.0).max(4.0));
    let y = if sel.top() - size.y - 6.0 >= screen.top() + 4.0 {
        sel.top() - size.y - 6.0
    } else {
        sel.top() + 6.0
    };

    let badge = Rect::from_min_size(Pos2::new(x, y), size);
    painter.rect_filled(badge, 5.0, Color32::from_rgba_unmultiplied(20, 22, 30, 230));
    painter.rect_stroke(badge, 5.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    painter.text(badge.center(), Align2::CENTER_CENTER, label, font, Color32::WHITE);
}

fn draw_hex_loupe(
    ctx: &egui::Context,
    screenshot: &RgbaImage,
    screen_rect: Rect,
    cursor: Pos2,
    english: bool,
) {
    let (px, py, rgb) = sample_pixel(screenshot, cursor, screen_rect);
    let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);

    let grid: i32 = 15;
    let half = grid / 2;
    let cell = 7.0;
    let grid_size = grid as f32 * cell;
    let card_w = grid_size + 12.0;
    let card_h = grid_size + 46.0;
    let offset = 20.0;

    let x = if cursor.x + offset + card_w <= screen_rect.right() - 8.0 {
        cursor.x + offset
    } else {
        (cursor.x - offset - card_w).max(screen_rect.left() + 8.0)
    };
    let y = if cursor.y + offset + card_h <= screen_rect.bottom() - 8.0 {
        cursor.y + offset
    } else {
        (cursor.y - offset - card_h).max(screen_rect.top() + 8.0)
    };

    let painter = ctx.layer_painter(egui::LayerId::new(
        Order::Tooltip,
        egui::Id::unique("hex_loupe"),
    ));
    let card = Rect::from_min_size(Pos2::new(x, y), Vec2::new(card_w, card_h));
    painter.rect_filled(card, 8.0, Color32::from_rgba_unmultiplied(20, 22, 30, 240));
    painter.rect_stroke(
        card,
        8.0,
        Stroke::new(1.0, Color32::from_white_alpha(45)),
        StrokeKind::Inside,
    );

    let origin = Pos2::new(x + 6.0, y + 6.0);
    let img_w = screenshot.width() as i32;
    let img_h = screenshot.height() as i32;

    for gy in 0..grid {
        for gx in 0..grid {
            let sx = (px as i32 + gx - half).clamp(0, img_w - 1) as u32;
            let sy = (py as i32 + gy - half).clamp(0, img_h - 1) as u32;
            let p = screenshot.get_pixel(sx, sy);
            let cell_rect = Rect::from_min_size(
                Pos2::new(origin.x + gx as f32 * cell, origin.y + gy as f32 * cell),
                Vec2::splat(cell),
            );
            painter.rect_filled(cell_rect, 0.0, Color32::from_rgb(p[0], p[1], p[2]));
        }
    }

    let center_cell = Rect::from_min_size(
        Pos2::new(origin.x + half as f32 * cell, origin.y + half as f32 * cell),
        Vec2::splat(cell),
    );
    painter.rect_stroke(center_cell, 0.0, Stroke::new(1.5, ACCENT), StrokeKind::Outside);
    painter.rect_stroke(
        Rect::from_min_size(origin, Vec2::splat(grid_size)),
        0.0,
        Stroke::new(1.0, Color32::from_white_alpha(55)),
        StrokeKind::Outside,
    );

    let swatch = Rect::from_min_size(
        Pos2::new(origin.x, origin.y + grid_size + 6.0),
        Vec2::splat(14.0),
    );
    painter.rect_filled(swatch, 3.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
    painter.rect_stroke(
        swatch,
        3.0,
        Stroke::new(1.0, Color32::from_white_alpha(80)),
        StrokeKind::Inside,
    );

    painter.text(
        Pos2::new(swatch.right() + 6.0, swatch.center().y),
        Align2::LEFT_CENTER,
        &hex,
        FontId::monospace(12.0),
        Color32::WHITE,
    );
    painter.text(
        Pos2::new(origin.x, swatch.bottom() + 4.0),
        Align2::LEFT_TOP,
        if english {
            format!("({px}, {py}) · H: copy HEX")
        } else {
            format!("({px}, {py}) · H: copiar HEX")
        },
        FontId::proportional(10.5),
        Color32::from_gray(185),
    );
}

fn draw_status_flash(ctx: &egui::Context, screen: Rect, msg: &str) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        Order::Tooltip,
        egui::Id::unique("status_flash"),
    ));
    let font = FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(msg.to_owned(), font.clone(), Color32::WHITE);
    let pad = Vec2::new(14.0, 8.0);
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_center_size(Pos2::new(screen.center().x, screen.top() + 44.0), size);
    painter.rect_filled(rect, 16.0, Color32::from_rgba_unmultiplied(20, 22, 30, 235));
    painter.rect_stroke(rect, 16.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, msg, font, Color32::WHITE);
}

#[cfg(target_os = "windows")]
fn force_foreground_window(window: &winit::window::Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, SetForegroundWindow, ShowWindow, SW_SHOW,
    };

    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        let hwnd = HWND(win32.hwnd.get() as *mut core::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn force_foreground_window(_window: &winit::window::Window) {}