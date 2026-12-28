use crate::egui_window::EguiWindow;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke, StrokeKind, Vec2};
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{WindowAttributes, WindowId};

const ACCENT: Color32 = Color32::from_rgb(99, 102, 241); // Indigo-500
const BG_TOP: Color32 = Color32::from_rgb(24, 26, 36);
const BG_BOTTOM: Color32 = Color32::from_rgb(18, 20, 28);
const TEXT_MUTED: Color32 = Color32::from_rgb(156, 163, 175);

pub enum AboutAction {
    None,
    Close,
}

pub struct AboutWindow {
    gui: EguiWindow,
    english: bool,
}

impl AboutWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        english: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let win_w = 510.0_f64;
        let win_h = 270.0_f64;

        let mut attrs = WindowAttributes::default()
            .with_title(if english {
                "About Snipshot"
            } else {
                "Acerca de Snipshot"
            })
            .with_inner_size(LogicalSize::new(win_w, win_h))
            .with_resizable(false)
            .with_visible(false);

        if let Some(monitor) = event_loop.primary_monitor() {
            let scale = monitor.scale_factor();
            let mon_pos = monitor.position().to_logical::<f64>(scale);
            let mon_size = monitor.size().to_logical::<f64>(scale);
            let x = mon_pos.x + (mon_size.width - win_w) * 0.5;
            let y = mon_pos.y + (mon_size.height - win_h) * 0.5;
            attrs = attrs.with_position(winit::dpi::LogicalPosition::new(x, y));
        }

        let gui = EguiWindow::new(event_loop, attrs)?;
        gui.set_visible(true);
        Ok(Self { gui, english })
    }

    pub fn id(&self) -> WindowId {
        self.gui.id()
    }

    pub fn handle_window_event(&mut self, event: &WindowEvent) -> AboutAction {
        match event {
            WindowEvent::Resized(size) => {
                self.gui.handle_resize(size.width, size.height);
            }
            WindowEvent::CloseRequested => return AboutAction::Close,
            WindowEvent::RedrawRequested => return self.render(),
            _ => {}
        }

        self.gui.forward_event(event);
        AboutAction::None
    }

    fn render(&mut self) -> AboutAction {
        let mut action = AboutAction::None;
        let en = self.english;

        let clear = [
            BG_BOTTOM.r() as f32 / 255.0,
            BG_BOTTOM.g() as f32 / 255.0,
            BG_BOTTOM.b() as f32 / 255.0,
            1.0,
        ];

        self.gui.render_frame(clear, |ui| {
            // Desactivar expansión automática en hover
            let visuals = &mut ui.style_mut().visuals;
            visuals.widgets.inactive.expansion = 0.0;
            visuals.widgets.hovered.expansion = 0.0;
            visuals.widgets.active.expansion = 0.0;

            // Cerrar también con Esc o Enter
            ui.ctx().input(|input| {
                if input.key_pressed(egui::Key::Escape) || input.key_pressed(egui::Key::Enter) {
                    action = AboutAction::Close;
                }
            });

            // ── Zona superior: Nombre, versión e icono grande a la derecha ──
            egui::Panel::top("about_header")
                .exact_size(132.0)
                .frame(
                    egui::Frame::new()
                        .fill(BG_TOP)
                        .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
                        .inner_margin(Margin::symmetric(24, 18)),
                )
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.vertical(|ui| {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Snipshot")
                                    .size(34.0)
                                    .color(Color32::WHITE)
                                    .strong(),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                    .size(13.5)
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(if en {
                                    "Screenshots, annotations and native OCR in Rust"
                                } else {
                                    "Capturas, anotaciones y OCR nativo en Rust"
                                })
                                    .size(12.0)
                                    .color(Color32::from_gray(200)),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            draw_snipshot_logo(ui, 82.0);
                        });
                    });
                });

            // ── Zona inferior: Autor, proyecto, enlaces y botón OK ──
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(BG_BOTTOM)
                        .inner_margin(Margin::symmetric(24, 14)),
                )
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(if en {
                            "© 2026 Luis Darwin Prado Cisneros — Personal project built in Rust."
                        } else {
                            "© 2026 Luis Darwin Prado Cisneros — Proyecto personal desarrollado en Rust."
                        })
                            .size(12.5)
                            .color(Color32::from_gray(225)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(if en {
                            "Built with winit, egui, image and Windows Media OCR."
                        } else {
                            "Creado con winit, egui, image y Windows Media OCR."
                        })
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            if ui
                                .link(
                                    RichText::new(if en {
                                        "GitHub repository (source code)"
                                    } else {
                                        "Repositorio en GitHub (código fuente)"
                                    })
                                        .size(12.0)
                                        .color(Color32::from_rgb(129, 140, 248)),
                                )
                                .clicked()
                            {
                                open_url("https://github.com/luisprado89/snipshot");
                            }
                            if ui
                                .link(
                                    RichText::new(if en {
                                        "Contact / Author profile"
                                    } else {
                                        "Contacto / Perfil del autor"
                                    })
                                        .size(12.0)
                                        .color(Color32::from_rgb(129, 140, 248)),
                                )
                                .clicked()
                            {
                                open_url("https://github.com/luisprado89");
                            }
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::BOTTOM), |ui| {
                            let ok_btn = egui::Button::new(
                                RichText::new("OK").color(Color32::WHITE).strong(),
                            )
                                .min_size(Vec2::new(82.0, 28.0))
                                .fill(ACCENT)
                                .corner_radius(CornerRadius::same(6));
                            if ui.add(ok_btn).clicked() {
                                action = AboutAction::Close;
                            }
                        });
                    });
                });
        });

        action
    }
}

fn draw_snipshot_logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter();

    // Fondo redondeado índigo
    p.rect_filled(rect, CornerRadius::same(18), ACCENT);
    p.rect_stroke(
        rect,
        CornerRadius::same(18),
        Stroke::new(1.5, Color32::from_white_alpha(60)),
        StrokeKind::Inside,
    );

    let c = rect.center();
    let r = size * 0.28;
    let len = size * 0.14;
    let st = Stroke::new(3.8, Color32::WHITE);

    // 4 esquinas de la mira de captura
    p.line_segment([c + Vec2::new(-r, -r + len), c + Vec2::new(-r, -r)], st);
    p.line_segment([c + Vec2::new(-r, -r), c + Vec2::new(-r + len, -r)], st);

    p.line_segment([c + Vec2::new(r - len, -r), c + Vec2::new(r, -r)], st);
    p.line_segment([c + Vec2::new(r, -r), c + Vec2::new(r, -r + len)], st);

    p.line_segment([c + Vec2::new(-r, r - len), c + Vec2::new(-r, r)], st);
    p.line_segment([c + Vec2::new(-r, r), c + Vec2::new(-r + len, r)], st);

    p.line_segment([c + Vec2::new(r - len, r), c + Vec2::new(r, r)], st);
    p.line_segment([c + Vec2::new(r, r), c + Vec2::new(r, r - len)], st);

    // Punto central
    p.circle_filled(c, size * 0.08, Color32::WHITE);
}

fn open_url(url: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
}