use crate::config::{self, AppConfig};
use crate::egui_window::EguiWindow;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{WindowAttributes, WindowId};

const ACCENT: Color32 = Color32::from_rgb(99, 102, 241);
const BG_DARK: Color32 = Color32::from_rgb(20, 22, 30);
const PANEL_BG: Color32 = Color32::from_rgb(28, 30, 40);

pub enum SettingsAction {
    None,
    Close,
    Save(AppConfig),
}

pub struct SettingsWindow {
    gui: EguiWindow,
    draft: AppConfig,
    listening_hotkey: bool,
}

impl SettingsWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        current: &AppConfig,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let win_w = 440.0_f64;
        let win_h = 338.0_f64;
        let title = if current.is_english() {
            "Snipshot — Settings"
        } else {
            "Snipshot — Configuración"
        };

        let mut attrs = WindowAttributes::default()
            .with_title(title)
            .with_inner_size(LogicalSize::new(win_w, win_h))
            .with_resizable(false)
            .with_visible(false);

        if let Some(monitor) = event_loop.primary_monitor() {
            let scale = monitor.scale_factor();
            let mon_pos = monitor.position().to_logical::<f64>(scale);
            let mon_size = monitor.size().to_logical::<f64>(scale);
            let x = mon_pos.x + (mon_size.width - win_w) * 0.5;
            let y = mon_pos.y + (mon_size.height - win_h) * 0.5;
            attrs = attrs.with_position(LogicalPosition::new(x, y));
        }

        let gui = EguiWindow::new(event_loop, attrs)?;
        gui.set_visible(true);

        Ok(Self {
            gui,
            draft: current.clone(),
            listening_hotkey: false,
        })
    }

    pub fn id(&self) -> WindowId {
        self.gui.id()
    }

    pub fn handle_window_event(&mut self, event: &WindowEvent) -> SettingsAction {
        match event {
            WindowEvent::Resized(size) => {
                self.gui.handle_resize(size.width, size.height);
            }
            WindowEvent::CloseRequested => return SettingsAction::Close,
            WindowEvent::RedrawRequested => return self.render(),
            _ => {}
        }
        self.gui.forward_event(event);
        SettingsAction::None
    }

    fn render(&mut self) -> SettingsAction {
        let mut action = SettingsAction::None;
        let draft = &mut self.draft;
        let listening = &mut self.listening_hotkey;
        let prev_en = draft.is_english();

        let clear = [
            BG_DARK.r() as f32 / 255.0,
            BG_DARK.g() as f32 / 255.0,
            BG_DARK.b() as f32 / 255.0,
            1.0,
        ];

        self.gui.render_frame(clear, |ui| {
            // Desactivar la expansión automática de egui al hacer hover
            let visuals = &mut ui.style_mut().visuals;
            visuals.widgets.inactive.expansion = 0.0;
            visuals.widgets.hovered.expansion = 0.0;
            visuals.widgets.active.expansion = 0.0;

            let en = draft.is_english();

            // Si estamos escuchando, capturar la primera tecla no-modificadora que se pulse
            if *listening {
                ui.ctx().input(|input| {
                    for event in &input.events {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            modifiers,
                            ..
                        } = event
                        {
                            if *key == egui::Key::Escape {
                                *listening = false;
                                return;
                            }
                            let mut parts: Vec<String> = Vec::new();
                            if modifiers.ctrl || modifiers.command {
                                parts.push("Ctrl".to_owned());
                            }
                            if modifiers.shift {
                                parts.push("Shift".to_owned());
                            }
                            if modifiers.alt {
                                parts.push("Alt".to_owned());
                            }
                            parts.push(format!("{key:?}"));
                            draft.hotkey = parts.join("+");
                            *listening = false;
                            return;
                        }
                    }
                });
            }

            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(PANEL_BG).inner_margin(Margin::same(18)))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(if en {
                            "Snipshot Settings"
                        } else {
                            "Configuración de Snipshot"
                        })
                            .size(16.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(14.0);

                    ui.label(
                        RichText::new(if en {
                            "Global capture hotkey"
                        } else {
                            "Atajo global para capturar"
                        })
                            .size(12.5)
                            .color(Color32::from_gray(200)),
                    );
                    ui.add_space(4.0);

                    egui::ComboBox::from_id_salt("hotkey_preset_combo")
                        .selected_text(RichText::new(&draft.hotkey).monospace())
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            for &preset in config::preset_hotkeys() {
                                ui.selectable_value(
                                    &mut draft.hotkey,
                                    preset.to_owned(),
                                    preset,
                                );
                            }
                        });

                    ui.add_space(8.0);
                    let capture_label = if *listening {
                        if en {
                            "Press any key or combination... (Esc cancels)"
                        } else {
                            "Pulsa cualquier tecla o combinación... (Esc cancela)"
                        }
                    } else if en {
                        "Or click here to assign another key"
                    } else {
                        "O pulsa aquí para asignar otra tecla"
                    };

                    let btn_size = Vec2::new(300.0, 30.0);
                    let (btn_rect, btn_resp) = ui.allocate_exact_size(btn_size, egui::Sense::click());
                    let hovered = btn_resp.hovered();
                    let bg = if *listening {
                        ACCENT
                    } else if hovered {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 32)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                    };
                    let border = if *listening || hovered {
                        Stroke::new(1.0, Color32::from_white_alpha(95))
                    } else {
                        Stroke::new(1.0, Color32::from_white_alpha(30))
                    };
                    let text_color = if *listening || hovered {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(220)
                    };
                    let p = ui.painter();
                    p.rect_filled(btn_rect, CornerRadius::same(6), bg);
                    p.rect_stroke(btn_rect, CornerRadius::same(6), border, egui::StrokeKind::Inside);
                    p.text(
                        btn_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        capture_label,
                        egui::FontId::proportional(12.0),
                        text_color,
                    );
                    if btn_resp.clicked() {
                        *listening = !*listening;
                    }

                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(if en { "Language" } else { "Idioma" })
                            .size(12.5)
                            .color(Color32::from_gray(200)),
                    );
                    ui.add_space(4.0);
                    egui::ComboBox::from_id_salt("app_language_selector")
                        .selected_text(if en { "English" } else { "Español" })
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut draft.language, "es".to_owned(), "Español");
                            ui.selectable_value(&mut draft.language, "en".to_owned(), "English");
                        });

                    ui.add_space(14.0);
                    ui.checkbox(
                        &mut draft.launch_on_startup,
                        if en {
                            "Start automatically with Windows"
                        } else {
                            "Iniciar automáticamente con Windows"
                        },
                    );

                    ui.add_space(22.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        let save_btn = egui::Button::new(
                            RichText::new(if en {
                                "Save changes"
                            } else {
                                "Guardar cambios"
                            })
                                .color(Color32::WHITE)
                                .strong(),
                        )
                            .min_size(Vec2::new(124.0, 28.0))
                            .fill(ACCENT)
                            .corner_radius(CornerRadius::same(6));
                        if ui.add(save_btn).clicked() {
                            action = SettingsAction::Save(draft.clone());
                        }

                        let cancel_btn = egui::Button::new(
                            RichText::new(if en { "Cancel" } else { "Cancelar" })
                                .color(Color32::from_gray(220)),
                        )
                            .min_size(Vec2::new(82.0, 28.0))
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 18))
                            .stroke(Stroke::new(1.0, Color32::from_white_alpha(30)))
                            .corner_radius(CornerRadius::same(6));
                        if ui.add(cancel_btn).clicked() {
                            action = SettingsAction::Close;
                        }
                    });
                });
        });

        // Actualizar título de la ventana al instante si cambió el selector de idioma
        if self.draft.is_english() != prev_en {
            self.gui.window.set_title(if self.draft.is_english() {
                "Snipshot — Settings"
            } else {
                "Snipshot — Configuración"
            });
        }

        action
    }
}