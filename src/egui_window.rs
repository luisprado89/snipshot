use egui::{
    Color32, FontData, FontDefinitions, FontFamily, Pos2, Rect, TextureHandle, TextureOptions,
    ViewportId,
};
use egui_wgpu::{RendererOptions, WgpuConfiguration, winit::Painter};
use egui_winit::State as EguiWinitState;
use image::RgbaImage;
use std::num::NonZeroU32;
use std::sync::{Arc, OnceLock};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowId};

pub const BOLD_FONT_NAME: &str = "SegoeUIBold";

pub fn bold_font_family() -> FontFamily {
    FontFamily::Name(BOLD_FONT_NAME.into())
}

#[cfg(target_os = "windows")]
fn load_system_font(paths: &[&str]) -> Option<Vec<u8>> {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn load_system_font(_paths: &[&str]) -> Option<Vec<u8>> {
    None
}

/// Bytes de la fuente principal de UI/anotaciones (`Segoe UI` en Windows, fallback a `Ubuntu-Light`).
pub fn ui_font_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    match BYTES.get_or_init(|| load_system_font(&[r"C:\Windows\Fonts\segoeui.ttf"])) {
        Some(v) => v.as_slice(),
        None => epaint_default_fonts::UBUNTU_LIGHT,
    }
}

/// Bytes de la fuente en negrita (`Segoe UI Bold` en Windows, fallback a la fuente regular).
pub fn ui_bold_font_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    match BYTES.get_or_init(|| load_system_font(&[r"C:\Windows\Fonts\segoeuib.ttf"])) {
        Some(v) => v.as_slice(),
        None => ui_font_bytes(),
    }
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "segoe_ui".to_owned(),
        Arc::new(FontData::from_static(ui_font_bytes())),
    );
    fonts.font_data.insert(
        "segoe_ui_bold".to_owned(),
        Arc::new(FontData::from_static(ui_bold_font_bytes())),
    );

    // Poner Segoe UI como fuente proporcional principal manteniendo default_fonts de respaldo.
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "segoe_ui".to_owned());

    // Familia dedicada para texto en negrita en anotaciones.
    let mut bold_chain = vec!["segoe_ui_bold".to_owned(), "segoe_ui".to_owned()];
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
        for name in prop {
            if name != "segoe_ui" && name != "segoe_ui_bold" {
                bold_chain.push(name.clone());
            }
        }
    }
    fonts.families.insert(bold_font_family(), bold_chain);

    ctx.set_fonts(fonts);
}

/// Wrapper reutilizable de `winit::Window` + `egui` + `egui_wgpu::winit::Painter`
/// compartido entre `OverlayWindow` y `PreviewWindow`.
pub struct EguiWindow {
    pub window: Arc<Window>,
    pub ctx: egui::Context,
    pub state: EguiWinitState,
    pub painter: Painter,
}

impl EguiWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        attrs: WindowAttributes,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let window = Arc::new(event_loop.create_window(attrs)?);
        let ctx = egui::Context::default();
        configure_fonts(&ctx);

        let mut painter = pollster::block_on(Painter::new(
            ctx.clone(),
            WgpuConfiguration::default(),
            false,
            RendererOptions::default(),
        ));
        pollster::block_on(painter.set_window(ViewportId::ROOT, Some(Arc::clone(&window))))?;

        let state = EguiWinitState::new(
            ctx.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            painter.max_texture_side(),
        );

        Ok(Self {
            window,
            ctx,
            state,
            painter,
        })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn set_visible(&self, visible: bool) {
        self.window.set_visible(visible);
        if visible {
            self.window.focus_window();
            self.window.request_redraw();
        }
    }

    pub fn handle_resize(&mut self, width: u32, height: u32) {
        if let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) {
            self.painter.on_window_resized(ViewportId::ROOT, w, h);
        }
    }

    pub fn forward_event(&mut self, event: &WindowEvent) {
        let response = self.state.on_window_event(&self.window, event);
        if response.repaint {
            self.window.request_redraw();
        }
    }

    pub fn render_frame(
        &mut self,
        clear_color: [f32; 4],
        draw_fn: impl FnMut(&mut egui::Ui),
    ) {
        let raw_input = self.state.take_egui_input(&self.window);
        let full_output = self.ctx.run_ui(raw_input, draw_fn);

        self.state
            .handle_platform_output(&self.window, full_output.platform_output);

        let clipped_primitives = self
            .ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        let mut textures_delta = full_output.textures_delta;
        self.painter.paint_and_update_textures(
            ViewportId::ROOT,
            full_output.pixels_per_point,
            clear_color,
            &clipped_primitives,
            &mut textures_delta,
            Vec::new(),
            &self.window,
        );
    }
}

struct ImageTile {
    texture: TextureHandle,
    /// Región normalizada [0.0..=1.0] que ocupa este tile dentro de la imagen completa.
    bounds: Rect,
}

/// Textura potencialmente dividida en tiles para nunca superar `max_texture_side` de la GPU.
#[derive(Default)]
pub struct TiledTexture {
    tiles: Vec<ImageTile>,
}

impl TiledTexture {
    /// Sube la imagen en el primer frame (cuando `ctx` ya conoce el `max_texture_side` real).
    pub fn ensure_loaded(&mut self, ctx: &egui::Context, prefix: &str, image: &RgbaImage) {
        if !self.tiles.is_empty() {
            return;
        }

        let max_side = ctx.input(|i| i.max_texture_side).max(1) as u32;
        let full_w = image.width().max(1);
        let full_h = image.height().max(1);

        let mut y = 0;
        while y < full_h {
            let tile_h = (full_h - y).min(max_side);
            let mut x = 0;
            while x < full_w {
                let tile_w = (full_w - x).min(max_side);

                let color_image = if x == 0 && y == 0 && tile_w == full_w && tile_h == full_h {
                    egui::ColorImage::from_rgba_unmultiplied(
                        [full_w as usize, full_h as usize],
                        image.as_raw(),
                    )
                } else {
                    let sub =
                        image::imageops::crop_imm(image, x, y, tile_w, tile_h).to_image();
                    egui::ColorImage::from_rgba_unmultiplied(
                        [tile_w as usize, tile_h as usize],
                        sub.as_raw(),
                    )
                };

                let texture = ctx.load_texture(
                    format!("{prefix}_tile_{x}_{y}"),
                    color_image,
                    TextureOptions::LINEAR,
                );
                let bounds = Rect::from_min_max(
                    Pos2::new(x as f32 / full_w as f32, y as f32 / full_h as f32),
                    Pos2::new(
                        (x + tile_w) as f32 / full_w as f32,
                        (y + tile_h) as f32 / full_h as f32,
                    ),
                );
                self.tiles.push(ImageTile { texture, bounds });

                x += tile_w;
            }
            y += tile_h;
        }
    }

    pub fn paint(&self, painter: &egui::Painter, dest_rect: Rect) {
        for tile in &self.tiles {
            let dest = Rect::from_min_max(
                Pos2::new(
                    egui::lerp(dest_rect.left()..=dest_rect.right(), tile.bounds.left()),
                    egui::lerp(dest_rect.top()..=dest_rect.bottom(), tile.bounds.top()),
                ),
                Pos2::new(
                    egui::lerp(dest_rect.left()..=dest_rect.right(), tile.bounds.right()),
                    egui::lerp(dest_rect.top()..=dest_rect.bottom(), tile.bounds.bottom()),
                ),
            );
            painter.image(
                tile.texture.id(),
                dest,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }
}
