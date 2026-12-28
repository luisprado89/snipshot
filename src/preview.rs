use crate::annotations::{self, Annotation, AnnotationState, PALETTE, Tool};
use crate::egui_window::{EguiWindow, TiledTexture};
use crate::ocr::{self, OcrOutput};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Key, Margin, Modifiers, Order, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Vec2,
};
use image::RgbaImage;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{WindowAttributes, WindowId};

const ACCENT: Color32 = Color32::from_rgb(99, 102, 241); // Indigo-500
const EMERALD: Color32 = Color32::from_rgb(16, 185, 129);
const BG_DARK: Color32 = Color32::from_rgb(20, 22, 30);
const PANEL_BG: Color32 = Color32::from_rgb(28, 30, 40);

pub enum PreviewAction {
    None,
    Close,
    NewCapture,
    CopyImageAndClose,
    SaveImage,
    SearchGoogle,
    RunOcr { language: Option<String> },
    CopyText(String),
}

struct PendingText {
    /// Posición en píxeles reales de la imagen.
    pos_px: Pos2,
    text: String,
    color: Color32,
    font_size: f32,
    bold: bool,
    focus_requested: bool,
    /// Evita cerrar el cuadro en el mismo frame en que se abrió con un clic.
    just_opened: bool,
}

enum DrawState {
    Idle,
    Drawing { anchor_px: Pos2 },
    MovingText { index: usize, offset_px: Vec2 },
}

struct CaptureTab {
    id: u64,
    label: String,
    image: RgbaImage,
    annotations: AnnotationState,
    ocr_result: Option<OcrOutput>,
    ocr_text_buffer: String,
    ocr_panel_open: bool,
    show_ocr_highlights: bool,
    ocr_error: Option<String>,
}

pub struct PreviewWindow {
    gui: EguiWindow,
    tabs: Vec<CaptureTab>,
    active_tab: usize,
    next_tab_id: u64,

    // Pestaña activa (espejo de trabajo actual)
    image: RgbaImage,
    texture: TiledTexture,
    annotations: AnnotationState,
    active_draft: Option<Annotation>,
    draw_state: DrawState,
    pending_text: Option<PendingText>,
    text_editor_rect: Option<Rect>,

    // Estado de OCR
    ocr_running: bool,
    ocr_result: Option<OcrOutput>,
    ocr_text_buffer: String,
    ocr_panel_open: bool,
    show_ocr_highlights: bool,
    ocr_error: Option<String>,
    available_langs: Vec<String>,
    selected_lang: Option<String>,

    english: bool,
    status_message: Option<(String, std::time::Instant)>,
}

impl PreviewWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        image: RgbaImage,
        monitor_logical_size: (f64, f64),
        english: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let max_w = (monitor_logical_size.0 * 0.88).max(780.0);
        let max_h = (monitor_logical_size.1 * 0.86).max(480.0);
        let initial_w = (image.width() as f64 + 48.0).clamp(780.0, max_w);
        let initial_h = (image.height() as f64 + 148.0).clamp(440.0, max_h);

        let attrs = WindowAttributes::default()
            .with_title(if english {
                format!(
                    "Snipshot — Preview ({} × {} px)",
                    image.width(),
                    image.height()
                )
            } else {
                format!(
                    "Snipshot — Vista previa ({} × {} px)",
                    image.width(),
                    image.height()
                )
            })
            .with_inner_size(LogicalSize::new(initial_w, initial_h))
            .with_min_inner_size(LogicalSize::new(720.0, 380.0))
            .with_visible(false);

        let gui = EguiWindow::new(event_loop, attrs)?;
        let available_langs = ocr::available_languages();
        let selected_lang = available_langs
            .iter()
            .find(|l| {
                let low = l.to_lowercase();
                if english {
                    low.starts_with("en")
                } else {
                    low.starts_with("es")
                }
            })
            .or_else(|| available_langs.first())
            .cloned();

        gui.set_visible(true);

        let first_tab = CaptureTab {
            id: 1,
            label: if english {
                "Capture 1".to_owned()
            } else {
                "Captura 1".to_owned()
            },
            image: image.clone(),
            annotations: AnnotationState::default(),
            ocr_result: None,
            ocr_text_buffer: String::new(),
            ocr_panel_open: false,
            show_ocr_highlights: true,
            ocr_error: None,
        };

        Ok(Self {
            gui,
            tabs: vec![first_tab],
            active_tab: 0,
            next_tab_id: 2,
            image,
            texture: TiledTexture::default(),
            annotations: AnnotationState::default(),
            active_draft: None,
            draw_state: DrawState::Idle,
            pending_text: None,
            text_editor_rect: None,
            ocr_running: false,
            ocr_result: None,
            ocr_text_buffer: String::new(),
            ocr_panel_open: false,
            show_ocr_highlights: true,
            ocr_error: None,
            available_langs,
            selected_lang,
            english,
            status_message: None,
        })
    }

    pub fn set_english(&mut self, english: bool) {
        self.english = english;
        for tab in &mut self.tabs {
            tab.label = if english {
                format!("Capture {}", tab.id)
            } else {
                format!("Captura {}", tab.id)
            };
        }
        if let Some(tab) = self.tabs.get(self.active_tab) {
            self.gui.window.set_title(&format!(
                "Snipshot — {} ({} × {} px)",
                tab.label,
                self.image.width(),
                self.image.height()
            ));
        }
        self.gui.window.request_redraw();
    }

    pub fn id(&self) -> WindowId {
        self.gui.id()
    }

    pub fn set_visible(&self, visible: bool) {
        self.gui.set_visible(visible);
        if visible {
            self.gui.window.focus_window();
            self.gui.window.request_redraw();
        }
    }

    fn save_active_tab(&mut self) {
        commit_pending_text(&mut self.pending_text, &mut self.annotations);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.image = self.image.clone();
            tab.annotations.tool = self.annotations.tool;
            tab.annotations.color = self.annotations.color;
            tab.annotations.thickness = self.annotations.thickness;
            tab.annotations.blur_block = self.annotations.blur_block;
            tab.annotations.font_size = self.annotations.font_size;
            tab.annotations.text_bold = self.annotations.text_bold;
            tab.annotations.items = self.annotations.items.clone();
            tab.annotations.redo_stack = self.annotations.redo_stack.clone();
            tab.ocr_result = self.ocr_result.clone();
            tab.ocr_text_buffer = self.ocr_text_buffer.clone();
            tab.ocr_panel_open = self.ocr_panel_open;
            tab.show_ocr_highlights = self.show_ocr_highlights;
            tab.ocr_error = self.ocr_error.clone();
        }
    }

    fn load_active_tab(&mut self) {
        if let Some(tab) = self.tabs.get(self.active_tab) {
            self.image = tab.image.clone();
            self.texture = TiledTexture::default();
            self.annotations.items = tab.annotations.items.clone();
            self.annotations.redo_stack = tab.annotations.redo_stack.clone();
            self.active_draft = None;
            self.draw_state = DrawState::Idle;
            self.pending_text = None;
            self.ocr_result = tab.ocr_result.clone();
            self.ocr_text_buffer = tab.ocr_text_buffer.clone();
            self.ocr_panel_open = tab.ocr_panel_open;
            self.show_ocr_highlights = tab.show_ocr_highlights;
            self.ocr_error = tab.ocr_error.clone();
            self.gui.window.set_title(&format!(
                "Snipshot — {} ({} × {} px)",
                tab.label,
                self.image.width(),
                self.image.height()
            ));
        }
    }

    fn switch_tab(&mut self, idx: usize) {
        if idx == self.active_tab || idx >= self.tabs.len() {
            return;
        }
        self.save_active_tab();
        self.active_tab = idx;
        self.load_active_tab();
    }

    fn close_tab(&mut self, idx: usize) -> bool {
        if self.tabs.len() <= 1 {
            return true;
        }
        self.save_active_tab();
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if idx < self.active_tab {
            self.active_tab -= 1;
        }
        self.load_active_tab();
        false
    }

    pub fn add_capture_tab(&mut self, image: RgbaImage) {
        self.save_active_tab();
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let label = if self.english {
            format!("Capture {id}")
        } else {
            format!("Captura {id}")
        };
        self.tabs.push(CaptureTab {
            id,
            label,
            image,
            annotations: AnnotationState::default(),
            ocr_result: None,
            ocr_text_buffer: String::new(),
            ocr_panel_open: false,
            show_ocr_highlights: true,
            ocr_error: None,
        });
        self.active_tab = self.tabs.len() - 1;
        self.load_active_tab();
        self.show_flash(if self.english {
            "New tab added"
        } else {
            "Nueva pestaña añadida"
        });
    }

    /// Devuelve una copia de la imagen con todas las anotaciones horneadas en píxeles reales.
    pub fn render_final_image(&self) -> RgbaImage {
        annotations::bake_annotations(&self.image, &self.annotations.items)
    }

    pub fn set_ocr_running(&mut self) {
        self.ocr_running = true;
        self.ocr_error = None;
        self.gui.window.request_redraw();
    }

    pub fn set_ocr_result(&mut self, result: Result<OcrOutput, String>) {
        self.ocr_running = false;
        let en = self.english;
        match result {
            Ok(output) => {
                if output.full_text.trim().is_empty() {
                    self.ocr_text_buffer.clear();
                    self.ocr_panel_open = false;
                    self.show_flash(if en {
                        "No text detected in the image"
                    } else {
                        "No se detectó texto en la imagen"
                    });
                } else {
                    self.ocr_text_buffer = output.full_text.clone();
                    self.ocr_panel_open = true;
                    self.show_ocr_highlights = true;
                    let words = output.word_count();
                    self.show_flash(if en {
                        format!(
                            "{words} words detected ({}, ×{})",
                            output.language, output.scale_applied
                        )
                    } else {
                        format!(
                            "{words} palabras detectadas ({}, ×{})",
                            output.language, output.scale_applied
                        )
                    });
                }
                self.ocr_result = Some(output);
                self.ocr_error = None;
            }
            Err(err) => {
                self.ocr_error = Some(err.clone());
                self.show_flash(if en {
                    format!("OCR Error: {err}")
                } else {
                    format!("Error OCR: {err}")
                });
            }
        }
        self.gui.window.request_redraw();
    }

    pub fn show_flash(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), std::time::Instant::now()));
        self.gui.window.request_redraw();
    }

    pub fn handle_window_event(&mut self, event: &WindowEvent) -> PreviewAction {
        match event {
            WindowEvent::Resized(size) => {
                self.gui.handle_resize(size.width, size.height);
            }
            WindowEvent::CloseRequested => return PreviewAction::Close,
            WindowEvent::RedrawRequested => return self.render(),
            _ => {}
        }

        self.gui.forward_event(event);
        PreviewAction::None
    }

    fn render(&mut self) -> PreviewAction {
        let mut action = PreviewAction::None;

        let image = &self.image;
        let texture = &mut self.texture;
        let ann = &mut self.annotations;
        let active_draft = &mut self.active_draft;
        let draw_state = &mut self.draw_state;
        let pending_text = &mut self.pending_text;
        let text_editor_rect = &mut self.text_editor_rect;
        let ocr_running = self.ocr_running;
        let ocr_result = &self.ocr_result;
        let ocr_text_buffer = &mut self.ocr_text_buffer;
        let ocr_panel_open = &mut self.ocr_panel_open;
        let show_ocr_highlights = &mut self.show_ocr_highlights;
        let ocr_error = &self.ocr_error;
        let available_langs = &self.available_langs;
        let selected_lang = &mut self.selected_lang;
        let en = self.english;
        let status_message = &mut self.status_message;
        let tabs_len = self.tabs.len();
        let active_tab_idx = self.active_tab;
        let tab_labels: Vec<(u64, String)> =
            self.tabs.iter().map(|t| (t.id, t.label.clone())).collect();
        let mut pending_switch_tab: Option<usize> = None;
        let mut pending_close_tab: Option<usize> = None;

        let clear = [
            BG_DARK.r() as f32 / 255.0,
            BG_DARK.g() as f32 / 255.0,
            BG_DARK.b() as f32 / 255.0,
            1.0,
        ];

        let mut last_display_rect = Rect::NOTHING;

        self.gui.render_frame(clear, |ui| {
            // Desactivar expansión automática de egui al hacer hover
            let visuals = &mut ui.style_mut().visuals;
            visuals.widgets.inactive.expansion = 0.0;
            visuals.widgets.hovered.expansion = 0.0;
            visuals.widgets.active.expansion = 0.0;

            let ctx = ui.ctx().clone();
            texture.ensure_loaded(&ctx, "preview_image", image);

            // Atajos de teclado + tamaño dinámico con Ctrl + Rueda del ratón
            let wants_keyboard = ctx.egui_wants_keyboard_input();
            let editing_text = pending_text.is_some();

            let mut commit_text_now = false;
            let mut size_changed_label: Option<String> = None;

            ctx.input(|input| {
                let cmd = input.modifiers.matches_logically(Modifiers::COMMAND);
                let shift = input.modifiers.shift;

                let wheel_y: f32 = input
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                        _ => None,
                    })
                    .sum();
                if cmd && wheel_y.abs() > 0.01 {
                    let step = wheel_y.signum();
                    size_changed_label = ann.adjust_size(step, editing_text);
                    if let Some(pending) = pending_text.as_mut() {
                        pending.font_size = ann.font_size;
                    }
                }

                if input.key_pressed(Key::Escape) {
                    if editing_text {
                        *pending_text = None;
                    } else {
                        action = PreviewAction::Close;
                    }
                    return;
                }

                if editing_text && cmd && input.key_pressed(Key::Enter) {
                    commit_text_now = true;
                    return;
                }

                if wants_keyboard || editing_text {
                    return;
                }

                if cmd && input.key_pressed(Key::Z) && shift {
                    ann.redo();
                } else if cmd && input.key_pressed(Key::Z) {
                    ann.undo();
                } else if cmd && input.key_pressed(Key::Y) {
                    ann.redo();
                } else if (cmd && input.key_pressed(Key::C))
                    || input
                    .events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Copy))
                {
                    action = PreviewAction::CopyImageAndClose;
                } else if cmd && input.key_pressed(Key::S) {
                    action = PreviewAction::SaveImage;
                } else if cmd && input.key_pressed(Key::G) {
                    action = PreviewAction::SearchGoogle;
                }
            });

            if commit_text_now {
                commit_pending_text(pending_text, ann);
            }
            if let Some(label) = size_changed_label {
                *status_message = Some((label, std::time::Instant::now()));
            }

            if matches!(action, PreviewAction::Close) {
                return;
            }

            let mut switch_to_tab: Option<usize> = None;
            let mut close_tab_idx: Option<usize> = None;

            if tabs_len > 1 {
                egui::Panel::top("preview_tabs_bar")
                    .frame(
                        egui::Frame::new()
                            .fill(BG_DARK)
                            .inner_margin(Margin::symmetric(10, 4)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (idx, (id, label)) in tab_labels.iter().enumerate() {
                                let is_active = idx == active_tab_idx;
                                let bg = if is_active {
                                    ACCENT
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                                };
                                egui::Frame::new()
                                    .fill(bg)
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(8, 3))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let tab_btn = egui::Button::new(
                                                RichText::new(label)
                                                    .size(11.5)
                                                    .color(if is_active {
                                                        Color32::WHITE
                                                    } else {
                                                        Color32::from_gray(205)
                                                    }),
                                            )
                                                .frame(false);
                                            let tab_resp = ui.add(tab_btn);
                                            if tab_resp.hovered() {
                                                draw_tooltip(
                                                    &ctx,
                                                    tab_resp.rect,
                                                    &if en {
                                                        format!("Switch to {label}")
                                                    } else {
                                                        format!("Cambiar a {label}")
                                                    },
                                                );
                                            }
                                            if tab_resp.clicked() {
                                                switch_to_tab = Some(idx);
                                            }

                                            let close_x = egui::Button::new(
                                                RichText::new("×")
                                                    .size(12.0)
                                                    .color(Color32::from_white_alpha(190)),
                                            )
                                                .frame(false);
                                            let close_resp = ui.add(close_x);
                                            if close_resp.hovered() {
                                                draw_tooltip(
                                                    &ctx,
                                                    close_resp.rect,
                                                    &if en {
                                                        format!("Close {label}")
                                                    } else {
                                                        format!("Cerrar {label}")
                                                    },
                                                );
                                            }
                                            if close_resp.clicked() {
                                                close_tab_idx = Some(idx);
                                            }
                                        });
                                    });
                                let _ = id;
                            }
                        });
                    });
            }

            // ── Barra superior (Acciones + Herramientas de anotación) ────────────────────────
            egui::Panel::top("preview_toolbar")
                .frame(
                    egui::Frame::new()
                        .fill(PANEL_BG)
                        .stroke(Stroke::new(1.0, Color32::from_white_alpha(20)))
                        .inner_margin(Margin::symmetric(10, 8)),
                )
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 7.0;

                        // Fila 1: Acciones principales (altura bloqueada a 30px)
                        ui.allocate_ui(Vec2::new(ui.available_width(), 30.0), |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                let ocr_label = if ocr_running {
                                    if en {
                                        "Scanning..."
                                    } else {
                                        "Examinando..."
                                    }
                                } else if en {
                                    "Scan text"
                                } else {
                                    "Examinar texto"
                                };
                                let ocr_size = Vec2::new(112.0, 26.0);
                                let ocr_hovered = !ocr_running
                                    && ui.rect_contains_pointer(
                                    Rect::from_min_size(ui.cursor().min, ocr_size),
                                );
                                let ocr_fill = if ocr_running {
                                    Color32::from_rgba_unmultiplied(16, 185, 129, 30)
                                } else if ocr_hovered {
                                    Color32::from_rgba_unmultiplied(16, 185, 129, 130)
                                } else {
                                    Color32::from_rgba_unmultiplied(16, 185, 129, 55)
                                };
                                let ocr_text_color = if ocr_hovered {
                                    Color32::WHITE
                                } else {
                                    Color32::from_rgb(209, 250, 229)
                                };
                                let ocr_stroke = if ocr_hovered {
                                    Stroke::new(1.2, Color32::from_rgb(52, 211, 153))
                                } else {
                                    Stroke::new(1.0, EMERALD)
                                };
                                let ocr_btn = egui::Button::new(
                                    RichText::new(ocr_label).color(ocr_text_color).strong(),
                                )
                                    .min_size(ocr_size)
                                    .fill(ocr_fill)
                                    .stroke(ocr_stroke)
                                    .corner_radius(CornerRadius::same(6));
                                let ocr_resp = ui.add_enabled(!ocr_running, ocr_btn);
                                if ocr_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        ocr_resp.rect,
                                        if en {
                                            "Extract text from the image using native Windows OCR"
                                        } else {
                                            "Extraer texto de la imagen con OCR nativo de Windows"
                                        },
                                    );
                                }
                                if ocr_resp.clicked() {
                                    commit_pending_text(pending_text, ann);
                                    action = PreviewAction::RunOcr {
                                        language: selected_lang.clone(),
                                    };
                                }

                                if available_langs.len() > 1 {
                                    let current = selected_lang.as_deref().unwrap_or("Auto");
                                    let lang_resp = egui::ComboBox::from_id_salt("ocr_lang_selector")
                                        .selected_text(RichText::new(current).size(12.0))
                                        .width(72.0)
                                        .show_ui(ui, |ui| {
                                            for lang in available_langs {
                                                ui.selectable_value(
                                                    selected_lang,
                                                    Some(lang.clone()),
                                                    lang,
                                                );
                                            }
                                        });
                                    if lang_resp.response.hovered() {
                                        draw_tooltip(
                                            &ctx,
                                            lang_resp.response.rect,
                                            if en {
                                                "OCR recognition language (used when scanning text)"
                                            } else {
                                                "Idioma de reconocimiento OCR (usado al examinar texto)"
                                            },
                                        );
                                    }
                                }

                                let has_text = !ocr_text_buffer.trim().is_empty();
                                let copy_text_btn = egui::Button::new(
                                    RichText::new(if en {
                                        "Copy all text"
                                    } else {
                                        "Copiar todo el texto"
                                    })
                                        .color(if has_text {
                                            Color32::WHITE
                                        } else {
                                            Color32::from_gray(135)
                                        }),
                                )
                                    .min_size(Vec2::new(130.0, 26.0))
                                    .fill(if has_text {
                                        Color32::from_rgba_unmultiplied(16, 185, 129, 130)
                                    } else {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
                                    })
                                    .corner_radius(CornerRadius::same(6));
                                let copy_text_resp = ui.add_enabled(has_text, copy_text_btn);
                                if copy_text_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        copy_text_resp.rect,
                                        if en {
                                            "Copy all detected text to clipboard"
                                        } else {
                                            "Copiar todo el texto detectado al portapapeles"
                                        },
                                    );
                                }
                                if copy_text_resp.clicked() {
                                    action = PreviewAction::CopyText(ocr_text_buffer.clone());
                                }

                                if ocr_result.is_some() {
                                    let hl_label = if *show_ocr_highlights {
                                        if en {
                                            "Hide highlights"
                                        } else {
                                            "Ocultar resaltado"
                                        }
                                    } else if en {
                                        "Highlight text"
                                    } else {
                                        "Resaltar texto"
                                    };
                                    let hl_resp = ui.add(
                                        egui::Button::new(RichText::new(hl_label).size(12.0))
                                            .min_size(Vec2::new(108.0, 26.0))
                                            .corner_radius(CornerRadius::same(6)),
                                    );
                                    if hl_resp.hovered() {
                                        draw_tooltip(
                                            &ctx,
                                            hl_resp.rect,
                                            if en {
                                                "Show or hide green boxes over detected text"
                                            } else {
                                                "Mostrar u ocultar los recuadros verdes sobre el texto detectado"
                                            },
                                        );
                                    }
                                    if hl_resp.clicked() {
                                        *show_ocr_highlights = !*show_ocr_highlights;
                                    }

                                    let panel_label = if *ocr_panel_open {
                                        if en { "Hide panel" } else { "Ocultar panel" }
                                    } else if en {
                                        "View text"
                                    } else {
                                        "Ver texto"
                                    };
                                    let panel_resp = ui.add(
                                        egui::Button::new(RichText::new(panel_label).size(12.0))
                                            .min_size(Vec2::new(88.0, 26.0))
                                            .corner_radius(CornerRadius::same(6)),
                                    );
                                    if panel_resp.hovered() {
                                        draw_tooltip(
                                            &ctx,
                                            panel_resp.rect,
                                            if en {
                                                "Show or hide the bottom panel with extracted text"
                                            } else {
                                                "Mostrar u ocultar el panel inferior con el texto extraído"
                                            },
                                        );
                                    }
                                    if panel_resp.clicked() {
                                        *ocr_panel_open = !*ocr_panel_open;
                                    }
                                }

                                ui.separator();

                                let new_cap_btn = egui::Button::new(
                                    RichText::new(if en {
                                        "New capture"
                                    } else {
                                        "Nueva captura"
                                    })
                                        .color(Color32::from_gray(235)),
                                )
                                    .min_size(Vec2::new(100.0, 26.0))
                                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 22))
                                    .corner_radius(CornerRadius::same(6));
                                let new_cap_resp = ui.add(new_cap_btn);
                                if new_cap_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        new_cap_resp.rect,
                                        if en {
                                            "Hide this window and take a new capture in another tab"
                                        } else {
                                            "Ocultar esta ventana y realizar una nueva captura en otra pestaña"
                                        },
                                    );
                                }
                                if new_cap_resp.clicked() {
                                    action = PreviewAction::NewCapture;
                                }

                                let copy_img_btn = egui::Button::new(
                                    RichText::new(if en {
                                        "Copy image"
                                    } else {
                                        "Copiar imagen"
                                    })
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                    .min_size(Vec2::new(104.0, 26.0))
                                    .fill(ACCENT)
                                    .corner_radius(CornerRadius::same(6));
                                let copy_img_resp = ui.add(copy_img_btn);
                                if copy_img_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        copy_img_resp.rect,
                                        if en {
                                            "Copy to clipboard and close window (Ctrl+C)"
                                        } else {
                                            "Copiar al portapapeles y cerrar ventana (Ctrl+C)"
                                        },
                                    );
                                }
                                if copy_img_resp.clicked() {
                                    commit_pending_text(pending_text, ann);
                                    action = PreviewAction::CopyImageAndClose;
                                }

                                let save_btn = egui::Button::new(
                                    RichText::new(if en { "Save" } else { "Guardar" })
                                        .color(Color32::from_gray(235)),
                                )
                                    .min_size(Vec2::new(68.0, 26.0))
                                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 22))
                                    .corner_radius(CornerRadius::same(6));
                                let save_resp = ui.add(save_btn);
                                if save_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        save_resp.rect,
                                        if en {
                                            "Save as PNG (Ctrl+S)"
                                        } else {
                                            "Guardar como PNG (Ctrl+S)"
                                        },
                                    );
                                }
                                if save_resp.clicked() {
                                    commit_pending_text(pending_text, ann);
                                    action = PreviewAction::SaveImage;
                                }

                                if icon_button(
                                    ui,
                                    "g_search",
                                    false,
                                    if en {
                                        "Search similar images on Google Lens (Ctrl+G)"
                                    } else {
                                        "Buscar imágenes similares en Google Lens (Ctrl+G)"
                                    },
                                )
                                    .clicked()
                                {
                                    commit_pending_text(pending_text, ann);
                                    action = PreviewAction::SearchGoogle;
                                }

                                if icon_button(
                                    ui,
                                    "close",
                                    false,
                                    if en {
                                        "Close / discard capture (Esc)"
                                    } else {
                                        "Cerrar / descartar captura (Esc)"
                                    },
                                )
                                    .clicked()
                                {
                                    action = PreviewAction::Close;
                                }
                            });
                        });

                        // Fila 2: Herramientas con iconos vectoriales (altura bloqueada a 30px)
                        ui.allocate_ui(Vec2::new(ui.available_width(), 30.0), |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;

                                let tools = [
                                    (
                                        Tool::Select,
                                        "select",
                                        if en {
                                            "Select / move text"
                                        } else {
                                            "Seleccionar / mover texto"
                                        },
                                    ),
                                    (
                                        Tool::Pen,
                                        "pen",
                                        if en {
                                            "Pen — freehand stroke (Ctrl+wheel: thickness)"
                                        } else {
                                            "Lápiz — trazo libre (Ctrl+rueda: grosor)"
                                        },
                                    ),
                                    (
                                        Tool::Line,
                                        "line",
                                        if en {
                                            "Straight line (Ctrl+wheel: thickness)"
                                        } else {
                                            "Línea recta (Ctrl+rueda: grosor)"
                                        },
                                    ),
                                    (
                                        Tool::Arrow,
                                        "arrow",
                                        if en {
                                            "Arrow (Ctrl+wheel: thickness)"
                                        } else {
                                            "Flecha (Ctrl+rueda: grosor)"
                                        },
                                    ),
                                    (
                                        Tool::Rectangle,
                                        "rect",
                                        if en {
                                            "Rectangle (Ctrl+wheel: thickness)"
                                        } else {
                                            "Rectángulo (Ctrl+rueda: grosor)"
                                        },
                                    ),
                                    (
                                        Tool::Circle,
                                        "circle",
                                        if en {
                                            "Circle / ellipse (Ctrl+wheel: thickness)"
                                        } else {
                                            "Círculo / elipse (Ctrl+rueda: grosor)"
                                        },
                                    ),
                                    (
                                        Tool::Marker,
                                        "marker",
                                        if en {
                                            "Semi-transparent highlighter (Ctrl+wheel: thickness)"
                                        } else {
                                            "Marcador recto semitransparente (Ctrl+rueda: grosor)"
                                        },
                                    ),
                                    (
                                        Tool::Blur,
                                        "blur",
                                        if en {
                                            "Blur sensitive data (Ctrl+wheel: block size)"
                                        } else {
                                            "Difuminar datos sensibles (Ctrl+rueda: bloque)"
                                        },
                                    ),
                                    (
                                        Tool::Text,
                                        "text",
                                        if en {
                                            "Multiline text (Ctrl+wheel: size)"
                                        } else {
                                            "Texto multilínea (Ctrl+rueda: tamaño)"
                                        },
                                    ),
                                ];
                                for (tool, icon_id, tip) in tools {
                                    if icon_button(ui, icon_id, ann.tool == tool, tip).clicked() {
                                        commit_pending_text(pending_text, ann);
                                        ann.tool = tool;
                                    }
                                }

                                ui.separator();

                                for swatch in PALETTE {
                                    let selected = ann.color == swatch;
                                    let (r, resp) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                    ui.painter().circle_filled(r.center(), 6.5, swatch);
                                    if selected {
                                        ui.painter().circle_stroke(
                                            r.center(),
                                            8.0,
                                            Stroke::new(1.5, Color32::WHITE),
                                        );
                                    } else {
                                        ui.painter().circle_stroke(
                                            r.center(),
                                            6.5,
                                            Stroke::new(1.0, Color32::from_white_alpha(60)),
                                        );
                                    }
                                    if resp.hovered() {
                                        draw_tooltip(
                                            &ctx,
                                            resp.rect,
                                            if en { "Change color" } else { "Cambiar color" },
                                        );
                                    }
                                    if resp.clicked() {
                                        ann.color = swatch;
                                        if let Some(pending) = pending_text.as_mut() {
                                            pending.color = swatch;
                                        }
                                    }
                                }

                                if ann.tool != Tool::Select || pending_text.is_some() {
                                    ui.separator();
                                    let editing_now = pending_text.is_some();
                                    let size_text = if editing_now || ann.tool == Tool::Text {
                                        format!("{}px", ann.font_size as u32)
                                    } else if ann.tool == Tool::Blur {
                                        format!("{}px", ann.blur_block)
                                    } else {
                                        format!("{:.1}px", ann.thickness)
                                    };

                                    let minus_resp = ui.small_button("−");
                                    if minus_resp.hovered() {
                                        draw_tooltip(
                                            &ctx,
                                            minus_resp.rect,
                                            if en {
                                                "Decrease size (Ctrl+wheel down)"
                                            } else {
                                                "Reducir tamaño (Ctrl+rueda abajo)"
                                            },
                                        );
                                    }
                                    if minus_resp.clicked() {
                                        ann.adjust_size(-1.0, editing_now);
                                        if let Some(p) = pending_text.as_mut() {
                                            p.font_size = ann.font_size;
                                        }
                                    }
                                    ui.label(
                                        RichText::new(size_text)
                                            .size(12.0)
                                            .monospace()
                                            .color(Color32::from_gray(230)),
                                    );
                                    let plus_resp = ui.small_button("+");
                                    if plus_resp.hovered() {
                                        draw_tooltip(
                                            &ctx,
                                            plus_resp.rect,
                                            if en {
                                                "Increase size (Ctrl+wheel up)"
                                            } else {
                                                "Aumentar tamaño (Ctrl+rueda arriba)"
                                            },
                                        );
                                    }
                                    if plus_resp.clicked() {
                                        ann.adjust_size(1.0, editing_now);
                                        if let Some(p) = pending_text.as_mut() {
                                            p.font_size = ann.font_size;
                                        }
                                    }

                                    if editing_now || ann.tool == Tool::Text {
                                        let bold_active = pending_text
                                            .as_ref()
                                            .map_or(ann.text_bold, |p| p.bold);
                                        let bold_btn = egui::Button::new(
                                            RichText::new("B").size(12.0).strong().color(
                                                if bold_active {
                                                    Color32::WHITE
                                                } else {
                                                    Color32::from_gray(190)
                                                },
                                            ),
                                        )
                                            .min_size(Vec2::new(22.0, 22.0))
                                            .fill(if bold_active {
                                                ACCENT
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                                            })
                                            .corner_radius(CornerRadius::same(4));
                                        let bold_resp = ui.add(bold_btn);
                                        if bold_resp.hovered() {
                                            draw_tooltip(
                                                &ctx,
                                                bold_resp.rect,
                                                if en {
                                                    "Bold (Segoe UI Bold)"
                                                } else {
                                                    "Negrita (Segoe UI Bold)"
                                                },
                                            );
                                        }
                                        if bold_resp.clicked() {
                                            ann.text_bold = !bold_active;
                                            if let Some(p) = pending_text.as_mut() {
                                                p.bold = ann.text_bold;
                                            }
                                        }
                                    }
                                }

                                ui.separator();

                                let undo_resp = ui.add_enabled(
                                    ann.can_undo(),
                                    egui::Button::new(
                                        RichText::new(if en { "Undo" } else { "Deshacer" })
                                            .size(12.0),
                                    )
                                        .min_size(Vec2::new(66.0, 24.0))
                                        .corner_radius(CornerRadius::same(5)),
                                );
                                if undo_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        undo_resp.rect,
                                        if en {
                                            "Undo last action (Ctrl+Z)"
                                        } else {
                                            "Deshacer última acción (Ctrl+Z)"
                                        },
                                    );
                                }
                                if undo_resp.clicked() {
                                    ann.undo();
                                }

                                let redo_resp = ui.add_enabled(
                                    ann.can_redo(),
                                    egui::Button::new(
                                        RichText::new(if en { "Redo" } else { "Rehacer" })
                                            .size(12.0),
                                    )
                                        .min_size(Vec2::new(60.0, 24.0))
                                        .corner_radius(CornerRadius::same(5)),
                                );
                                if redo_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        redo_resp.rect,
                                        if en {
                                            "Redo action (Ctrl+Y / Ctrl+Shift+Z)"
                                        } else {
                                            "Rehacer acción (Ctrl+Y / Ctrl+Shift+Z)"
                                        },
                                    );
                                }
                                if redo_resp.clicked() {
                                    ann.redo();
                                }
                            });
                        });
                    });
                });

            // ── Panel inferior desplegable con texto OCR seleccionable/editable ──────────────
            if *ocr_panel_open {
                egui::Panel::bottom("ocr_text_panel")
                    .resizable(true)
                    .default_size(145.0)
                    .min_size(90.0)
                    .frame(
                        egui::Frame::new()
                            .fill(PANEL_BG)
                            .stroke(Stroke::new(1.0, Color32::from_white_alpha(20)))
                            .inner_margin(Margin::symmetric(10, 8)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let info = if let Some(res) = ocr_result {
                                if en {
                                    format!(
                                        "Detected text · {} words · {} · scaled ×{}",
                                        res.word_count(),
                                        res.language,
                                        res.scale_applied
                                    )
                                } else {
                                    format!(
                                        "Texto detectado · {} palabras · {} · escalado ×{}",
                                        res.word_count(),
                                        res.language,
                                        res.scale_applied
                                    )
                                }
                            } else if en {
                                "Detected text".to_owned()
                            } else {
                                "Texto detectado".to_owned()
                            };
                            ui.label(RichText::new(info).size(12.0).color(EMERALD).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let hide_resp =
                                    ui.small_button(if en { "Hide" } else { "Ocultar" });
                                if hide_resp.hovered() {
                                    draw_tooltip(
                                        &ctx,
                                        hide_resp.rect,
                                        if en {
                                            "Hide the OCR text panel"
                                        } else {
                                            "Ocultar el panel de texto OCR"
                                        },
                                    );
                                }
                                if hide_resp.clicked() {
                                    *ocr_panel_open = false;
                                }
                            });
                        });

                        if let Some(err) = ocr_error {
                            ui.label(RichText::new(err).color(Color32::from_rgb(248, 113, 113)));
                        }

                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(ocr_text_buffer)
                                    .font(FontId::monospace(13.0))
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(5),
                            );
                        });
                    });
            }

            // ── Lienzo central con la imagen escalada manteniendo proporción ─────────────────
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG_DARK).inner_margin(Margin::same(16)))
                .show(ui, |ui| {
                    let available = ui.available_rect_before_wrap();
                    let display_rect = fit_aspect(available, image.width(), image.height());
                    last_display_rect = display_rect;

                    let img_w = image.width().max(1) as f32;
                    let img_h = image.height().max(1) as f32;
                    let sx_disp = display_rect.width() / img_w;
                    let sy_disp = display_rect.height() / img_h;
                    let disp_scale = (sx_disp + sy_disp) * 0.5;

                    let to_img_px = |p: Pos2| -> Pos2 {
                        Pos2::new(
                            ((p.x - display_rect.left()) / sx_disp.max(1e-4)).clamp(0.0, img_w),
                            ((p.y - display_rect.top()) / sy_disp.max(1e-4)).clamp(0.0, img_h),
                        )
                    };
                    let px_rect_to_screen = |r: Rect| -> Rect {
                        Rect::from_min_max(
                            Pos2::new(
                                display_rect.left() + r.left() * sx_disp,
                                display_rect.top() + r.top() * sy_disp,
                            ),
                            Pos2::new(
                                display_rect.left() + r.right() * sx_disp,
                                display_rect.top() + r.bottom() * sy_disp,
                            ),
                        )
                    };

                    ui.painter().rect_stroke(
                        display_rect,
                        0.0,
                        Stroke::new(1.0, Color32::from_white_alpha(38)),
                        StrokeKind::Outside,
                    );
                    texture.paint(ui.painter(), display_rect);

                    let hover_pos = ctx.pointer_hover_pos();
                    let mut hovered_word: Option<(Rect, &str)> = None;
                    if *show_ocr_highlights
                        && let Some(res) = ocr_result
                    {
                        let hl_painter = ui.painter().with_clip_rect(display_rect);

                        for line in &res.lines {
                            for word in &line.words {
                                let [wx, wy, ww, wh] = word.bounds;
                                let rect = Rect::from_min_size(
                                    Pos2::new(
                                        display_rect.left() + wx * sx_disp,
                                        display_rect.top() + wy * sy_disp,
                                    ),
                                    Vec2::new(ww * sx_disp, wh * sy_disp),
                                );
                                let is_hovered = ann.tool == Tool::Select
                                    && hover_pos.is_some_and(|p| rect.contains(p));
                                if is_hovered {
                                    hovered_word = Some((rect, word.text.as_str()));
                                }
                                hl_painter.rect_filled(
                                    rect,
                                    2.0,
                                    Color32::from_rgba_unmultiplied(
                                        16,
                                        185,
                                        129,
                                        if is_hovered { 110 } else { 55 },
                                    ),
                                );
                                hl_painter.rect_stroke(
                                    rect,
                                    2.0,
                                    Stroke::new(
                                        if is_hovered { 1.5 } else { 1.0 },
                                        Color32::from_rgba_unmultiplied(52, 211, 153, 195),
                                    ),
                                    StrokeKind::Inside,
                                );
                            }
                        }
                    }

                    let ann_painter = ui.painter().with_clip_rect(display_rect);
                    for item in &ann.items {
                        annotations::draw_annotation_live(&ann_painter, item, image, display_rect);
                    }
                    if let Some(draft) = active_draft.as_ref() {
                        annotations::draw_annotation_live(&ann_painter, draft, image, display_rect);
                    }

                    let can_pick_text = matches!(ann.tool, Tool::Select | Tool::Text)
                        && pending_text.is_none();
                    let hovered_text_idx = if can_pick_text {
                        hover_pos.and_then(|pos| hit_test_text(&ann.items, to_img_px(pos)))
                    } else {
                        None
                    };

                    if let Some(idx) = hovered_text_idx
                        && let Some(px_bounds) = annotations::text_bounds_px(&ann.items[idx])
                    {
                        let r = px_rect_to_screen(px_bounds);
                        ann_painter.rect_stroke(
                            r,
                            3.0,
                            Stroke::new(1.5, Color32::from_rgba_unmultiplied(129, 140, 248, 220)),
                            StrokeKind::Outside,
                        );
                    }

                    if let Some((word_rect, word_text)) = hovered_word
                        && hovered_text_idx.is_none()
                    {
                        let tp = ctx.layer_painter(egui::LayerId::new(
                            Order::Tooltip,
                            egui::Id::unique("ocr_word_tooltip"),
                        ));
                        let font = FontId::monospace(12.0);
                        let galley =
                            tp.layout_no_wrap(word_text.to_owned(), font.clone(), Color32::WHITE);
                        let size = galley.size() + Vec2::new(10.0, 6.0);
                        let tip_rect = Rect::from_min_size(
                            Pos2::new(
                                word_rect.left(),
                                (word_rect.top() - size.y - 4.0).max(display_rect.top()),
                            ),
                            size,
                        );
                        tp.rect_filled(
                            tip_rect,
                            4.0,
                            Color32::from_rgba_unmultiplied(18, 20, 28, 240),
                        );
                        tp.rect_stroke(
                            tip_rect,
                            4.0,
                            Stroke::new(1.0, EMERALD),
                            StrokeKind::Inside,
                        );
                        tp.text(
                            tip_rect.center(),
                            Align2::CENTER_CENTER,
                            word_text,
                            font,
                            Color32::WHITE,
                        );
                    }

                    let interact = ui.interact(
                        display_rect,
                        egui::Id::unique("preview_canvas"),
                        Sense::click_and_drag(),
                    );
                    let pointer_pos = ctx.pointer_interact_pos().or(hover_pos);

                    let pointer_over_editor = hover_pos
                        .zip(*text_editor_rect)
                        .is_some_and(|(p, r)| r.contains(p));

                    if can_pick_text
                        && interact.double_clicked()
                        && let Some(pos) = pointer_pos
                        && let Some(idx) = hit_test_text(&ann.items, to_img_px(pos))
                    {
                        let item = ann.items.remove(idx);
                        if let Annotation::Text {
                            pos: text_pos,
                            text,
                            color,
                            font_size,
                            bold,
                        } = item
                        {
                            ann.color = color;
                            ann.font_size = font_size;
                            ann.text_bold = bold;
                            *pending_text = Some(PendingText {
                                pos_px: text_pos,
                                text,
                                color,
                                font_size,
                                bold,
                                focus_requested: false,
                                just_opened: true,
                            });
                        }
                    } else if interact.clicked()
                        && !pointer_over_editor
                        && let Some(pos) = pointer_pos
                    {
                        if pending_text.is_some() {
                            commit_pending_text(pending_text, ann);
                        } else if ann.tool == Tool::Text {
                            *pending_text = Some(PendingText {
                                pos_px: to_img_px(pos),
                                text: String::new(),
                                color: ann.color,
                                font_size: ann.font_size,
                                bold: ann.text_bold,
                                focus_requested: false,
                                just_opened: true,
                            });
                        }
                    } else if interact.drag_started_by(egui::PointerButton::Primary)
                        && !pointer_over_editor
                        && let Some(pos) = pointer_pos
                    {
                        let p = to_img_px(pos);
                        if can_pick_text
                            && let Some(idx) = hit_test_text(&ann.items, p)
                            && let Annotation::Text { pos: text_pos, .. } = ann.items[idx]
                        {
                            *draw_state = DrawState::MovingText {
                                index: idx,
                                offset_px: p - text_pos,
                            };
                        } else if ann.tool != Tool::Select && ann.tool != Tool::Text {
                            let color = ann.color;
                            let thickness = ann.thickness;
                            let blur_block = ann.blur_block;
                            *active_draft = match ann.tool {
                                Tool::Line => Some(Annotation::Line {
                                    start: p,
                                    end: p,
                                    color,
                                    thickness,
                                }),
                                Tool::Arrow => Some(Annotation::Arrow {
                                    start: p,
                                    end: p,
                                    color,
                                    thickness,
                                }),
                                Tool::Rectangle => Some(Annotation::Rectangle {
                                    rect: Rect::from_min_size(p, Vec2::ZERO),
                                    color,
                                    thickness,
                                }),
                                Tool::Circle => Some(Annotation::Circle {
                                    rect: Rect::from_min_size(p, Vec2::ZERO),
                                    color,
                                    thickness,
                                }),
                                Tool::Pen => Some(Annotation::Pen {
                                    points: vec![p],
                                    color,
                                    thickness,
                                }),
                                Tool::Marker => Some(Annotation::Marker {
                                    start: p,
                                    end: p,
                                    color,
                                    thickness,
                                }),
                                Tool::Blur => Some(Annotation::Blur {
                                    rect: Rect::from_min_size(p, Vec2::ZERO),
                                    block_size: blur_block,
                                }),
                                Tool::Select | Tool::Text => None,
                            };
                            if active_draft.is_some() {
                                commit_pending_text(pending_text, ann);
                                *draw_state = DrawState::Drawing { anchor_px: p };
                            }
                        }
                    } else if interact.dragged_by(egui::PointerButton::Primary)
                        && let Some(pos) = pointer_pos
                    {
                        let p = to_img_px(pos);
                        match *draw_state {
                            DrawState::MovingText { index, offset_px } => {
                                if let Some(Annotation::Text { pos: text_pos, .. }) =
                                    ann.items.get_mut(index)
                                {
                                    text_pos.x = (p.x - offset_px.x).clamp(0.0, img_w);
                                    text_pos.y = (p.y - offset_px.y).clamp(0.0, img_h);
                                }
                            }
                            DrawState::Drawing { anchor_px } => {
                                if let Some(draft) = active_draft.as_mut() {
                                    match draft {
                                        Annotation::Line { end, .. }
                                        | Annotation::Arrow { end, .. }
                                        | Annotation::Marker { end, .. } => *end = p,
                                        Annotation::Rectangle { rect, .. }
                                        | Annotation::Circle { rect, .. }
                                        | Annotation::Blur { rect, .. } => {
                                            *rect = Rect::from_two_pos(anchor_px, p);
                                        }
                                        Annotation::Pen { points, .. } => {
                                            if points
                                                .last()
                                                .is_none_or(|last| last.distance(p) >= 1.5)
                                            {
                                                points.push(p);
                                            }
                                        }
                                        Annotation::Text { .. } => {}
                                    }
                                }
                            }
                            DrawState::Idle => {}
                        }
                    } else if interact.drag_stopped() {
                        if matches!(*draw_state, DrawState::Drawing { .. })
                            && let Some(draft) = active_draft.take()
                        {
                            let keep = match &draft {
                                Annotation::Line { start, end, .. }
                                | Annotation::Arrow { start, end, .. }
                                | Annotation::Marker { start, end, .. } => {
                                    start.distance(*end) >= 4.0
                                }
                                Annotation::Rectangle { rect, .. }
                                | Annotation::Circle { rect, .. }
                                | Annotation::Blur { rect, .. } => {
                                    rect.width() >= 3.0 && rect.height() >= 3.0
                                }
                                Annotation::Pen { points, .. } => !points.is_empty(),
                                Annotation::Text { text, .. } => !text.is_empty(),
                            };
                            if keep {
                                ann.push(draft);
                            }
                        }
                        *draw_state = DrawState::Idle;
                    }

                    let draw_brush_preview = !pointer_over_editor
                        && pending_text.is_none()
                        && matches!(*draw_state, DrawState::Idle)
                        && hovered_text_idx.is_none()
                        && matches!(
                            ann.tool,
                            Tool::Line
                                | Tool::Arrow
                                | Tool::Rectangle
                                | Tool::Circle
                                | Tool::Pen
                                | Tool::Marker
                                | Tool::Blur
                        );

                    if draw_brush_preview
                        && let Some(pos) = hover_pos
                        && display_rect.contains(pos)
                    {
                        let cp = ctx.layer_painter(egui::LayerId::new(
                            Order::Tooltip,
                            egui::Id::unique("brush_cursor_preview"),
                        ));
                        let clipped_cp = cp.with_clip_rect(display_rect);

                        if ann.tool == Tool::Blur {
                            let radius = (ann.blur_block as f32 * disp_scale * 0.5).max(3.0);
                            clipped_cp.circle_filled(
                                pos,
                                radius,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 32),
                            );
                            clipped_cp.circle_stroke(
                                pos,
                                radius + 1.0,
                                Stroke::new(1.0, Color32::from_black_alpha(150)),
                            );
                            clipped_cp.circle_stroke(
                                pos,
                                radius,
                                Stroke::new(1.25, Color32::from_white_alpha(220)),
                            );
                        } else {
                            let mult = if ann.tool == Tool::Marker { 3.5 } else { 1.0 };
                            let radius = (ann.thickness * mult * disp_scale * 0.5).max(1.5);
                            let is_dark = (ann.color.r() as u16
                                + ann.color.g() as u16
                                + ann.color.b() as u16)
                                < 180;
                            let ring_color = if is_dark {
                                Color32::from_white_alpha(210)
                            } else {
                                Color32::from_black_alpha(180)
                            };
                            let fill = if ann.tool == Tool::Marker {
                                Color32::from_rgba_unmultiplied(
                                    ann.color.r(),
                                    ann.color.g(),
                                    ann.color.b(),
                                    100,
                                )
                            } else {
                                ann.color
                            };
                            clipped_cp.circle_filled(pos, radius, fill);
                            clipped_cp.circle_stroke(pos, radius + 0.5, Stroke::new(1.0, ring_color));
                        }
                    }

                    if !pointer_over_editor && interact.hovered() {
                        let cursor = match *draw_state {
                            DrawState::MovingText { .. } => CursorIcon::Grabbing,
                            DrawState::Drawing { .. } => CursorIcon::Crosshair,
                            DrawState::Idle => {
                                if hovered_text_idx.is_some() {
                                    CursorIcon::Grab
                                } else {
                                    match ann.tool {
                                        Tool::Select => CursorIcon::Default,
                                        Tool::Text => CursorIcon::Text,
                                        Tool::Pen | Tool::Marker | Tool::Blur => CursorIcon::None,
                                        Tool::Line
                                        | Tool::Arrow
                                        | Tool::Rectangle
                                        | Tool::Circle => CursorIcon::Crosshair,
                                    }
                                }
                            }
                        };
                        ctx.set_cursor_icon(cursor);
                    }
                });

            // ── Editor flotante multilínea y arrastrable para la herramienta Texto ───────────
            *text_editor_rect = None;
            if pending_text.is_some() && last_display_rect.is_positive() {
                let img_w = image.width().max(1) as f32;
                let img_h = image.height().max(1) as f32;
                let sx_disp = last_display_rect.width() / img_w;
                let sy_disp = last_display_rect.height() / img_h;
                let disp_scale = (sx_disp + sy_disp) * 0.5;

                let mut commit_from_outside = false;
                let pending = pending_text.as_mut().unwrap();
                let header_h = 22.0;

                let screen_x = last_display_rect.left() + pending.pos_px.x * sx_disp;
                let screen_y = last_display_rect.top() + pending.pos_px.y * sy_disp;
                let editor_pos = Pos2::new(
                    screen_x.clamp(
                        last_display_rect.left(),
                        (last_display_rect.right() - 160.0).max(last_display_rect.left()),
                    ),
                    (screen_y - header_h - 4.0).max(last_display_rect.top()),
                );

                let display_font_size = (pending.font_size * disp_scale).max(10.0);
                let font_id = annotations::text_font_id(display_font_size, pending.bold);

                let max_line_w = ctx.fonts_mut(|f| {
                    pending
                        .text
                        .split('\n')
                        .map(|line| {
                            f.layout_no_wrap(line.to_owned(), font_id.clone(), Color32::WHITE)
                                .size()
                                .x
                        })
                        .fold(0.0_f32, f32::max)
                });
                let line_count = pending.text.split('\n').count().max(1);
                let dynamic_width = (max_line_w + 24.0).max(250.0);

                let area_resp = egui::Area::new(egui::Id::unique("preview_pending_text"))
                    .order(Order::Foreground)
                    .fixed_pos(editor_pos)
                    .show(&ctx, |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(16, 18, 28, 175))
                            .stroke(Stroke::new(1.5, ACCENT))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                let (handle_rect, handle_resp) = ui.allocate_exact_size(
                                    Vec2::new(dynamic_width, header_h - 4.0),
                                    Sense::drag(),
                                );
                                ui.painter().rect_filled(
                                    handle_rect,
                                    3.0,
                                    Color32::from_rgba_unmultiplied(99, 102, 241, 45),
                                );
                                ui.painter().text(
                                    handle_rect.center(),
                                    Align2::CENTER_CENTER,
                                    if en {
                                        "Move · Ctrl+Enter: apply · Esc: cancel"
                                    } else {
                                        "Mover · Ctrl+Enter: fijar · Esc: cancelar"
                                    },
                                    FontId::proportional(10.5),
                                    Color32::from_gray(230),
                                );
                                if handle_resp.hovered() {
                                    ctx.set_cursor_icon(CursorIcon::Grab);
                                }
                                if handle_resp.dragged() {
                                    ctx.set_cursor_icon(CursorIcon::Grabbing);
                                    let delta = handle_resp.drag_delta();
                                    pending.pos_px.x =
                                        (pending.pos_px.x + delta.x / sx_disp.max(1e-4))
                                            .clamp(0.0, img_w);
                                    pending.pos_px.y =
                                        (pending.pos_px.y + delta.y / sy_disp.max(1e-4))
                                            .clamp(0.0, img_h);
                                }

                                ui.add_space(3.0);

                                let resp = ui
                                    .scope(|ui| {
                                        let style = ui.style_mut();
                                        style.override_font_id = Some(font_id.clone());
                                        style
                                            .text_styles
                                            .insert(egui::TextStyle::Body, font_id.clone());
                                        style.visuals.text_cursor.stroke = if pending.text.is_empty()
                                        {
                                            Stroke::NONE
                                        } else {
                                            Stroke::new(2.0, pending.color)
                                        };

                                        let hint = egui::RichText::new(if en {
                                            "Type your text..."
                                        } else {
                                            "Escribe tu texto..."
                                        })
                                            .font(font_id.clone())
                                            .color(Color32::from_white_alpha(120));

                                        ui.add(
                                            egui::TextEdit::multiline(&mut pending.text)
                                                .font(font_id.clone())
                                                .text_color(pending.color)
                                                .frame(egui::Frame::NONE)
                                                .desired_width(dynamic_width)
                                                .desired_rows(line_count)
                                                .min_size(Vec2::new(
                                                    dynamic_width,
                                                    display_font_size + 6.0,
                                                ))
                                                .hint_text(hint),
                                        )
                                    })
                                    .inner;

                                if !pending.focus_requested {
                                    resp.request_focus();
                                    pending.focus_requested = true;
                                }

                                if pending.text.is_empty() && resp.has_focus() {
                                    let t = ctx.input(|i| i.time);
                                    let blink_on = (t * 2.0) as u64 % 2 == 0;
                                    if blink_on {
                                        let x = resp.rect.left() + 2.0;
                                        let y0 = resp.rect.top() + 2.0;
                                        let y1 = y0 + display_font_size;
                                        ui.painter().line_segment(
                                            [Pos2::new(x, y0), Pos2::new(x, y1)],
                                            Stroke::new(2.0, pending.color),
                                        );
                                    }
                                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                                }
                            });
                    });

                let rect = area_resp.response.rect;
                *text_editor_rect = Some(rect);

                if pending.just_opened {
                    pending.just_opened = false;
                } else if ctx.input(|i| i.pointer.primary_clicked())
                    && let Some(click_pos) = ctx.pointer_interact_pos()
                    && !rect.contains(click_pos)
                    && last_display_rect.contains(click_pos)
                {
                    commit_from_outside = true;
                }

                if commit_from_outside {
                    commit_pending_text(pending_text, ann);
                }
            }

            pending_switch_tab = switch_to_tab;
            pending_close_tab = close_tab_idx;

            if let Some((ref msg, started)) = *status_message {
                if started.elapsed().as_secs_f32() < 2.2 {
                    draw_status_flash(&ctx, ctx.content_rect(), msg);
                } else {
                    *status_message = None;
                }
            }
        });

        if let Some(idx) = pending_close_tab {
            if self.close_tab(idx) {
                return PreviewAction::Close;
            }
        } else if let Some(idx) = pending_switch_tab {
            self.switch_tab(idx);
        }

        let has_flash = self
            .status_message
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs_f32() < 2.2);
        if matches!(action, PreviewAction::None)
            && (self.ocr_running || !matches!(self.draw_state, DrawState::Idle) || has_flash)
        {
            self.gui.window.request_redraw();
        }

        action
    }
}

fn hit_test_text(items: &[Annotation], pos_px: Pos2) -> Option<usize> {
    items.iter().enumerate().rev().find_map(|(idx, item)| {
        annotations::text_bounds_px(item)
            .filter(|r| r.contains(pos_px))
            .map(|_| idx)
    })
}

fn commit_pending_text(pending_text: &mut Option<PendingText>, ann: &mut AnnotationState) {
    if let Some(pending) = pending_text.take() {
        let trimmed = pending.text.trim_end().to_owned();
        if !trimmed.is_empty() {
            ann.push(Annotation::Text {
                pos: pending.pos_px,
                text: trimmed,
                color: pending.color,
                font_size: pending.font_size,
                bold: pending.bold,
            });
        }
    }
}

fn fit_aspect(bounds: Rect, img_w: u32, img_h: u32) -> Rect {
    let iw = img_w.max(1) as f32;
    let ih = img_h.max(1) as f32;
    let scale = (bounds.width() / iw).min(bounds.height() / ih).max(0.01);
    let size = Vec2::new(iw * scale, ih * scale);
    Rect::from_center_size(bounds.center(), size)
}

fn draw_status_flash(ctx: &egui::Context, screen: Rect, msg: &str) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        Order::Tooltip,
        egui::Id::unique("preview_status_flash"),
    ));
    let font = FontId::proportional(12.5);
    let galley = painter.layout_no_wrap(msg.to_owned(), font.clone(), Color32::WHITE);
    let pad = Vec2::new(14.0, 7.0);
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_center_size(Pos2::new(screen.center().x, screen.bottom() - 28.0), size);
    painter.rect_filled(rect, 14.0, Color32::from_rgba_unmultiplied(18, 20, 28, 238));
    painter.rect_stroke(rect, 14.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, msg, font, Color32::WHITE);
}

fn icon_button(ui: &mut egui::Ui, icon: &str, active: bool, tooltip: &str) -> egui::Response {
    let size = Vec2::splat(28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();

    let bg = if active {
        ACCENT
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 42)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    };
    let fg = if active || hovered {
        Color32::WHITE
    } else {
        Color32::from_gray(225)
    };

    let p = ui.painter();
    p.rect_filled(rect, 6.0, bg);
    if active {
        p.rect_stroke(
            rect,
            6.0,
            Stroke::new(1.2, Color32::from_white_alpha(120)),
            StrokeKind::Inside,
        );
    }

    let c = rect.center();
    let st = Stroke::new(1.8, fg);

    match icon {
        "select" => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(-5.0, -7.0),
                    c + Vec2::new(-5.0, 6.0),
                    c + Vec2::new(-1.0, 3.0),
                    c + Vec2::new(3.5, 7.5),
                    c + Vec2::new(5.5, 5.5),
                    c + Vec2::new(1.5, 1.5),
                    c + Vec2::new(5.5, -1.0),
                ],
                fg,
                Stroke::NONE,
            ));
        }
        "pen" => {
            p.line_segment(
                [c + Vec2::new(-5.5, 5.5), c + Vec2::new(4.5, -4.5)],
                Stroke::new(2.2, fg),
            );
            p.line_segment(
                [c + Vec2::new(3.5, -5.5), c + Vec2::new(5.5, -3.5)],
                Stroke::new(2.0, fg),
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(-7.0, 7.0),
                    c + Vec2::new(-3.8, 5.8),
                    c + Vec2::new(-5.8, 3.8),
                ],
                fg,
                Stroke::NONE,
            ));
        }
        "line" => {
            let a = c + Vec2::new(-6.5, 6.5);
            let b = c + Vec2::new(6.5, -6.5);
            p.line_segment([a, b], st);
            p.circle_filled(a, 1.7, fg);
            p.circle_filled(b, 1.7, fg);
        }
        "arrow" => {
            let s = c + Vec2::new(-6.5, 6.5);
            let e = c + Vec2::new(6.5, -6.5);
            p.line_segment([s, e], st);
            p.add(egui::Shape::convex_polygon(
                vec![e, e + Vec2::new(-6.0, 0.5), e + Vec2::new(-0.5, 6.0)],
                fg,
                Stroke::NONE,
            ));
        }
        "rect" => {
            let r = Rect::from_center_size(c, Vec2::new(14.0, 10.5));
            p.rect_stroke(r, 1.5, st, StrokeKind::Middle);
        }
        "circle" => {
            p.circle_stroke(c, 6.5, st);
        }
        "marker" => {
            let tip = c + Vec2::new(-5.5, 5.5);
            let base = c + Vec2::new(5.5, -5.5);
            p.line_segment(
                [tip, c],
                Stroke::new(5.0, Color32::from_rgba_unmultiplied(250, 204, 21, 210)),
            );
            p.line_segment([c + Vec2::new(-1.0, 1.0), base], Stroke::new(4.0, fg));
        }
        "blur" => {
            for dy in [-4.2, 0.0, 4.2] {
                for dx in [-4.2, 0.0, 4.2] {
                    let a = if ((dx + dy) as i32) % 2 == 0 { 235 } else { 110 };
                    p.rect_filled(
                        Rect::from_center_size(c + Vec2::new(dx, dy), Vec2::splat(3.0)),
                        0.5,
                        Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), a),
                    );
                }
            }
        }
        "text" => {
            p.text(c, Align2::CENTER_CENTER, "T", FontId::proportional(16.5), fg);
        }
        "g_search" => {
            let r = 6.8;
            let len = 3.2;
            let lw = 1.9;
            let blue = Color32::from_rgb(66, 133, 244);
            let red = Color32::from_rgb(234, 67, 53);
            let yellow = Color32::from_rgb(251, 188, 5);
            let green = Color32::from_rgb(52, 168, 83);
            p.line_segment(
                [c + Vec2::new(-r, -r + len), c + Vec2::new(-r, -r)],
                Stroke::new(lw, blue),
            );
            p.line_segment(
                [c + Vec2::new(-r, -r), c + Vec2::new(-r + len, -r)],
                Stroke::new(lw, blue),
            );
            p.line_segment(
                [c + Vec2::new(r - len, -r), c + Vec2::new(r, -r)],
                Stroke::new(lw, red),
            );
            p.line_segment(
                [c + Vec2::new(r, -r), c + Vec2::new(r, -r + len)],
                Stroke::new(lw, red),
            );
            p.line_segment(
                [c + Vec2::new(-r, r - len), c + Vec2::new(-r, r)],
                Stroke::new(lw, yellow),
            );
            p.line_segment(
                [c + Vec2::new(-r, r), c + Vec2::new(-r + len, r)],
                Stroke::new(lw, yellow),
            );
            p.circle_filled(c, 2.7, blue);
            p.circle_filled(c + Vec2::new(4.2, 4.2), 1.9, green);
        }
        "close" => {
            let x_st = Stroke::new(1.9, Color32::from_rgb(248, 113, 113));
            p.line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], x_st);
            p.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(-5.0, 5.0)], x_st);
        }
        _ => {}
    }

    if hovered {
        draw_tooltip(ui.ctx(), rect, tooltip);
    }

    resp
}

fn draw_tooltip(ctx: &egui::Context, anchor: Rect, text: &str) {
    let tp = ctx.layer_painter(egui::LayerId::new(
        Order::Tooltip,
        egui::Id::unique("snipshot_btn_tooltip"),
    ));
    let font = FontId::proportional(12.0);
    let galley = tp.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    let pad = Vec2::new(9.0, 5.0);
    let tip_size = galley.size() + pad * 2.0;
    let screen = ctx.content_rect();
    let x = (anchor.center().x - tip_size.x * 0.5)
        .clamp(screen.left() + 6.0, (screen.right() - tip_size.x - 6.0).max(6.0));
    let y = anchor.bottom() + 6.0;
    let tip_rect = Rect::from_min_size(Pos2::new(x, y), tip_size);
    tp.rect_filled(tip_rect, 5.0, Color32::from_rgba_unmultiplied(15, 17, 26, 245));
    tp.rect_stroke(
        tip_rect,
        5.0,
        Stroke::new(1.0, Color32::from_white_alpha(55)),
        StrokeKind::Inside,
    );
    tp.text(tip_rect.center(), Align2::CENTER_CENTER, text, font, Color32::WHITE);
}