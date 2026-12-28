#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod annotations;
mod capture;
mod config;
mod egui_window;
mod ocr;
mod overlay;
mod preview;
mod settings;
mod tray;

use about::{AboutAction, AboutWindow};
use config::AppConfig;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use notify_rust::Notification;
use ocr::OcrOutput;
use overlay::{OverlayAction, OverlayWindow};
use preview::{PreviewAction, PreviewWindow};
use settings::{SettingsAction, SettingsWindow};
use std::sync::Arc;
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

fn send_notification(title: &str, body: &str) {
    if let Err(err) = Notification::new()
        .appname("Snipshot")
        .summary(title)
        .body(body)
        .show()
    {
        eprintln!("No se pudo mostrar la notificación: {err}");
    }
}

enum UserEvent {
    HotKey(GlobalHotKeyEvent),
    TrayIcon(TrayIconEvent),
    Menu(MenuEvent),
    OcrFinished(Result<OcrOutput, String>),
}

struct SnipshotApp {
    event_proxy: EventLoopProxy<UserEvent>,
    hotkey_manager: GlobalHotKeyManager,
    capture_hotkey: HotKey,
    config: AppConfig,
    tray_icon: Option<TrayIcon>,
    menu_ids: Option<tray::TrayMenuIds>,
    overlay: Option<OverlayWindow>,
    preview: Option<PreviewWindow>,
    settings: Option<SettingsWindow>,
    about: Option<AboutWindow>,
    last_monitor_logical: (f64, f64),
}

impl SnipshotApp {
    fn new(
        event_proxy: EventLoopProxy<UserEvent>,
        hotkey_manager: GlobalHotKeyManager,
        capture_hotkey: HotKey,
        config: AppConfig,
    ) -> Self {
        Self {
            event_proxy,
            hotkey_manager,
            capture_hotkey,
            config,
            tray_icon: None,
            menu_ids: None,
            overlay: None,
            preview: None,
            settings: None,
            about: None,
            last_monitor_logical: (1280.0, 720.0),
        }
    }

    fn open_overlay(&mut self, event_loop: &ActiveEventLoop) {
        if self.overlay.is_some() {
            return;
        }
        // Ocultar temporalmente la vista previa (sin perder sus pestañas ni anotaciones)
        // para que no salga en la nueva captura.
        if let Some(preview) = self.preview.as_ref() {
            preview.set_visible(false);
            std::thread::sleep(std::time::Duration::from_millis(180));
        }

        let captured = match capture::capture_all_monitors() {
            Ok(c) => c,
            Err(err) => {
                eprintln!("Error al capturar pantalla: {err}");
                return;
            }
        };

        self.last_monitor_logical = (captured.image.width() as f64, captured.image.height() as f64);

        match OverlayWindow::new(event_loop, captured, self.config.is_english()) {
            Ok(window) => self.overlay = Some(window),
            Err(err) => eprintln!("Error al abrir el overlay: {err}"),
        }
    }

    fn open_settings(&mut self, event_loop: &ActiveEventLoop) {
        if self.settings.is_some() {
            return;
        }
        match SettingsWindow::new(event_loop, &self.config) {
            Ok(win) => self.settings = Some(win),
            Err(err) => eprintln!("Error al abrir configuración: {err}"),
        }
    }

    fn open_about(&mut self, event_loop: &ActiveEventLoop) {
        if self.about.is_some() {
            return;
        }
        match AboutWindow::new(event_loop, self.config.is_english()) {
            Ok(win) => self.about = Some(win),
            Err(err) => eprintln!("Error al abrir Acerca de: {err}"),
        }
    }

    fn apply_config(&mut self, new_cfg: AppConfig) {
        let en = new_cfg.is_english();
        let new_hotkey = new_cfg.to_hotkey();
        if new_hotkey.id() != self.capture_hotkey.id() {
            let _ = self.hotkey_manager.unregister(self.capture_hotkey);
            if let Err(err) = self.hotkey_manager.register(new_hotkey) {
                eprintln!("No se pudo registrar el atajo '{}': {err}", new_cfg.hotkey);
                let _ = self.hotkey_manager.register(self.capture_hotkey);
                send_notification(
                    if en { "Hotkey error" } else { "Error de atajo" },
                    &if en {
                        format!("Could not register {}", new_cfg.hotkey)
                    } else {
                        format!("No se pudo registrar {}", new_cfg.hotkey)
                    },
                );
                return;
            }
            self.capture_hotkey = new_hotkey;
        }

        if let Err(err) = config::set_launch_on_startup(new_cfg.launch_on_startup) {
            eprintln!("Error al actualizar inicio con Windows: {err}");
        }

        if let Err(err) = new_cfg.save() {
            eprintln!("Error al guardar configuración: {err}");
        }

        let lang_changed = self.config.language != new_cfg.language;
        self.config = new_cfg;

        if lang_changed {
            if let Ok((icon, ids)) =
                tray::build_tray(&self.config.tray_tooltip(), self.config.is_english())
            {
                self.tray_icon = Some(icon);
                self.menu_ids = Some(ids);
            }
            if let Some(preview) = self.preview.as_mut() {
                preview.set_english(self.config.is_english());
            }
        } else if let Some(icon) = self.tray_icon.as_ref() {
            let _ = icon.set_tooltip(Some(self.config.tray_tooltip()));
        }

        if self.config.is_english() {
            send_notification(
                "Settings saved",
                &format!("Active hotkey: {}", self.config.hotkey),
            );
        } else {
            send_notification(
                "Configuración guardada",
                &format!("Atajo activo: {}", self.config.hotkey),
            );
        }
    }

    fn handle_overlay_action(&mut self, event_loop: &ActiveEventLoop, action: OverlayAction) {
        let en = self.config.is_english();
        match action {
            OverlayAction::None => {}
            OverlayAction::Cancel => {
                self.overlay.take();
                if let Some(preview) = self.preview.as_ref() {
                    preview.set_visible(true);
                }
            }
            OverlayAction::CopyHex(hex) => {
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(hex.clone());
                    println!(
                        "{}",
                        if en {
                            format!("Color copied: {hex}")
                        } else {
                            format!("Color copiado: {hex}")
                        }
                    );
                }
            }
            OverlayAction::Captured(cropped) => {
                let monitor_logical = self
                    .overlay
                    .take()
                    .map(|_| self.last_monitor_logical)
                    .unwrap_or((1280.0, 720.0));

                if let Some(preview) = self.preview.as_mut() {
                    preview.add_capture_tab(cropped);
                    preview.set_visible(true);
                } else {
                    match PreviewWindow::new(event_loop, cropped, monitor_logical, en) {
                        Ok(win) => self.preview = Some(win),
                        Err(err) => {
                            eprintln!("Error al abrir vista previa: {err}");
                            send_notification("Error", &err.to_string());
                        }
                    }
                }
            }
        }
    }

    fn handle_preview_action(&mut self, event_loop: &ActiveEventLoop, action: PreviewAction) {
        let en = self.config.is_english();
        match action {
            PreviewAction::None => {}
            PreviewAction::Close => {
                self.preview.take();
            }
            PreviewAction::NewCapture => {
                self.preview.take();
                self.open_overlay(event_loop);
            }
            PreviewAction::CopyImageAndClose => {
                if let Some(preview) = self.preview.take() {
                    let img = preview.render_final_image();
                    match capture::copy_image_to_clipboard(&img) {
                        Ok(()) => {
                            let msg = if en {
                                format!(
                                    "Image copied ({} × {} px). Paste it anywhere with Ctrl+V.",
                                    img.width(),
                                    img.height()
                                )
                            } else {
                                format!(
                                    "Imagen copiada ({} × {} px). Ya puedes pegarla donde quieras con Ctrl+V.",
                                    img.width(),
                                    img.height()
                                )
                            };
                            println!("{msg}");
                            send_notification(
                                if en { "Capture copied" } else { "Captura copiada" },
                                &msg,
                            );
                        }
                        Err(err) => {
                            eprintln!("Error al copiar imagen: {err}");
                            send_notification(
                                if en { "Copy error" } else { "Error al copiar" },
                                &err.to_string(),
                            );
                        }
                    }
                }
            }
            PreviewAction::SaveImage => {
                let default_name = capture::next_capture_filename();
                let selected_path = rfd::FileDialog::new()
                    .set_title(if en { "Save capture" } else { "Guardar captura" })
                    .add_filter(if en { "PNG Image" } else { "Imagen PNG" }, &["png"])
                    .set_file_name(&default_name)
                    .save_file();

                let Some(mut path) = selected_path else {
                    return;
                };

                if path.extension().is_none() {
                    path.set_extension("png");
                }

                if let Some(preview) = self.preview.as_mut() {
                    let img = preview.render_final_image();
                    match capture::save_png(&img, &path) {
                        Ok(()) => {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(if en { "capture.png" } else { "captura.png" });
                            let msg = if en {
                                format!("Saved: {name}")
                            } else {
                                format!("Guardado: {name}")
                            };
                            println!(
                                "Recorte guardado en '{}' ({}x{} px)",
                                path.display(),
                                img.width(),
                                img.height()
                            );
                            preview.show_flash(msg.clone());
                            send_notification(
                                if en { "Capture saved" } else { "Captura guardada" },
                                &msg,
                            );
                        }
                        Err(err) => {
                            eprintln!("Error al guardar '{}': {err}", path.display());
                            preview.show_flash(if en {
                                format!("Save error: {err}")
                            } else {
                                format!("Error al guardar: {err}")
                            });
                            send_notification(
                                if en { "Save error" } else { "Error al guardar" },
                                &err.to_string(),
                            );
                        }
                    }
                }
            }
            PreviewAction::RunOcr { language } => {
                if let Some(preview) = self.preview.as_mut() {
                    let img = preview.render_final_image();
                    preview.set_ocr_running();
                    let proxy = self.event_proxy.clone();
                    std::thread::spawn(move || {
                        let res = ocr::extract_text(&img, language.as_deref())
                            .map_err(|e| e.to_string());
                        let _ = proxy.send_event(UserEvent::OcrFinished(res));
                    });
                }
            }
            PreviewAction::SearchGoogle => {
                if let Some(preview) = self.preview.as_mut() {
                    let img = preview.render_final_image();
                    if let Err(err) = capture::copy_image_to_clipboard(&img) {
                        preview.show_flash(if en {
                            format!("Copy error: {err}")
                        } else {
                            format!("Error al copiar: {err}")
                        });
                        return;
                    }
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", "https://lens.google.com/"])
                        .spawn();
                    // En un hilo en segundo plano, esperar a que el navegador cargue y enviar Ctrl+V automáticamente
                    std::thread::spawn(|| {
                        std::thread::sleep(std::time::Duration::from_millis(3500));
                        let _ = std::process::Command::new("powershell")
                            .args([
                                "-NoProfile",
                                "-WindowStyle",
                                "Hidden",
                                "-Command",
                                "Add-Type -AssemblyName System.Windows.Forms; Start-Sleep -Milliseconds 300; [System.Windows.Forms.SendKeys]::SendWait('^v')",
                            ])
                            .status();
                    });
                    let msg = if en {
                        "Opening Google Lens and pasting image..."
                    } else {
                        "Abriendo Google Lens y pegando la imagen..."
                    };
                    preview.show_flash(msg);
                    send_notification("Google Lens", msg);
                }
            }
            PreviewAction::CopyText(text) => {
                if let Some(preview) = self.preview.as_mut() {
                    match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text.clone())) {
                        Ok(()) => {
                            let count = text.chars().count();
                            let msg = if en {
                                format!("Text copied ({count} characters)")
                            } else {
                                format!("Texto copiado ({count} caracteres)")
                            };
                            println!("{msg}");
                            preview.show_flash(msg.clone());
                            send_notification(
                                if en {
                                    "Text copied (OCR)"
                                } else {
                                    "Texto copiado (OCR)"
                                },
                                &msg,
                            );
                        }
                        Err(err) => {
                            eprintln!("Error al copiar texto: {err}");
                            preview.show_flash(if en {
                                format!("Error copying text: {err}")
                            } else {
                                format!("Error al copiar texto: {err}")
                            });
                        }
                    }
                }
            }
        }
    }
}

impl ApplicationHandler<UserEvent> for SnipshotApp {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if cause == StartCause::Init && self.tray_icon.is_none() {
            match tray::build_tray(&self.config.tray_tooltip(), self.config.is_english()) {
                Ok((icon, ids)) => {
                    self.tray_icon = Some(icon);
                    self.menu_ids = Some(ids);
                    println!(
                        "{}",
                        if self.config.is_english() {
                            format!(
                                "Snipshot active in system tray. Press {} to capture.",
                                self.config.hotkey
                            )
                        } else {
                            format!(
                                "Snipshot activo en la bandeja del sistema. Pulsa {} para capturar.",
                                self.config.hotkey
                            )
                        }
                    );
                }
                Err(err) => {
                    eprintln!("Error al crear el ícono de bandeja: {err}");
                }
            }
        }
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::HotKey(hotkey_event) => {
                if hotkey_event.id == self.capture_hotkey.id()
                    && hotkey_event.state == HotKeyState::Pressed
                {
                    self.open_overlay(event_loop);
                }
            }
            UserEvent::TrayIcon(tray_event) => {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = tray_event
                {
                    self.open_overlay(event_loop);
                }
            }
            UserEvent::Menu(menu_event) => {
                if let Some(ids) = &self.menu_ids {
                    if menu_event.id == ids.capture {
                        self.open_overlay(event_loop);
                    } else if menu_event.id == ids.settings {
                        self.open_settings(event_loop);
                    } else if menu_event.id == ids.about {
                        self.open_about(event_loop);
                    } else if menu_event.id == ids.quit {
                        println!(
                            "{}",
                            if self.config.is_english() {
                                "Closing Snipshot..."
                            } else {
                                "Cerrando Snipshot..."
                            }
                        );
                        self.overlay.take();
                        self.preview.take();
                        self.settings.take();
                        self.about.take();
                        self.tray_icon.take();
                        event_loop.exit();
                    }
                }
            }
            UserEvent::OcrFinished(result) => {
                if let Some(preview) = self.preview.as_mut() {
                    preview.set_ocr_result(result);
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.overlay.as_ref().is_some_and(|o| o.id() == window_id) {
            let action = self
                .overlay
                .as_mut()
                .map(|o| o.handle_window_event(&event))
                .unwrap_or(OverlayAction::None);
            self.handle_overlay_action(event_loop, action);
        } else if self.preview.as_ref().is_some_and(|p| p.id() == window_id) {
            let action = self
                .preview
                .as_mut()
                .map(|p| p.handle_window_event(&event))
                .unwrap_or(PreviewAction::None);
            self.handle_preview_action(event_loop, action);
        } else if self.settings.as_ref().is_some_and(|s| s.id() == window_id) {
            let action = self
                .settings
                .as_mut()
                .map(|s| s.handle_window_event(&event))
                .unwrap_or(SettingsAction::None);
            match action {
                SettingsAction::None => {}
                SettingsAction::Close => {
                    self.settings.take();
                }
                SettingsAction::Save(new_cfg) => {
                    self.settings.take();
                    self.apply_config(new_cfg);
                }
            }
        } else if self.about.as_ref().is_some_and(|a| a.id() == window_id) {
            let action = self
                .about
                .as_mut()
                .map(|a| a.handle_window_event(&event))
                .unwrap_or(AboutAction::None);
            if matches!(action, AboutAction::Close) {
                self.about.take();
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let event_proxy = event_loop.create_proxy();

    let proxy = event_loop.create_proxy();
    GlobalHotKeyEvent::set_event_handler(Some(move |event| {
        let _ = proxy.send_event(UserEvent::HotKey(event));
    }));

    let proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let _ = proxy.send_event(UserEvent::TrayIcon(event));
    }));

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    })));

    let config = AppConfig::load();
    let hotkey_manager = GlobalHotKeyManager::new()?;
    let capture_hotkey = config.to_hotkey();
    hotkey_manager.register(capture_hotkey)?;

    let mut app = SnipshotApp::new(event_proxy, hotkey_manager, capture_hotkey, config);
    event_loop.run_app(&mut app)?;

    Ok(())
}