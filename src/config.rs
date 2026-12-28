use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppConfig {
    pub hotkey: String,
    pub launch_on_startup: bool,
    pub language: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Shift+S".to_owned(),
            launch_on_startup: false,
            language: "es".to_owned(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("snipshot").join("config.cfg")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };

        let mut cfg = Self::default();
        for line in content.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "hotkey" => {
                        let trimmed = v.trim();
                        if !trimmed.is_empty() {
                            cfg.hotkey = trimmed.to_owned();
                        }
                    }
                    "launch_on_startup" => {
                        cfg.launch_on_startup = matches!(v.trim(), "true" | "1");
                    }
                    "language" => {
                        let lang = v.trim().to_ascii_lowercase();
                        if lang == "es" || lang == "en" {
                            cfg.language = lang;
                        }
                    }
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn save(&self) -> Result<(), Box<dyn std::error::Error>> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = format!(
            "hotkey={}\nlaunch_on_startup={}\nlanguage={}\n",
            self.hotkey, self.launch_on_startup, self.language
        );
        fs::write(path, body)?;
        Ok(())
    }

    pub fn is_english(&self) -> bool {
        self.language == "en"
    }

    pub fn to_hotkey(&self) -> HotKey {
        parse_hotkey(&self.hotkey)
            .unwrap_or_else(|| HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyS))
    }

    pub fn tray_tooltip(&self) -> String {
        if self.is_english() {
            format!("Snipshot — Press \"{}\" to capture", self.hotkey)
        } else {
            format!("Snipshot — Pulsa \"{}\" para capturar", self.hotkey)
        }
    }
}

pub fn preset_hotkeys() -> &'static [&'static str] {
    &[
        "Ctrl+Shift+S",
        "Ctrl+Shift+X",
        "Ctrl+Alt+S",
        "Pause",
        "PrintScreen",
        "F9",
        "F10",
    ]
}

pub fn parse_hotkey(spec: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut code: Option<Code> = None;

    for part in spec.split('+') {
        let token = part.trim().to_ascii_lowercase();
        match token.as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "shift" | "mayus" => mods |= Modifiers::SHIFT,
            "alt" => mods |= Modifiers::ALT,
            "super" | "win" | "meta" => mods |= Modifiers::META,
            "pause" | "pausa" => code = Some(Code::Pause),
            "printscreen" | "prtsc" | "imppnt" => code = Some(Code::PrintScreen),
            "f8" => code = Some(Code::F8),
            "f9" => code = Some(Code::F9),
            "f10" => code = Some(Code::F10),
            "f11" => code = Some(Code::F11),
            "f12" => code = Some(Code::F12),
            "a" => code = Some(Code::KeyA),
            "c" => code = Some(Code::KeyC),
            "d" => code = Some(Code::KeyD),
            "q" => code = Some(Code::KeyQ),
            "s" => code = Some(Code::KeyS),
            "x" => code = Some(Code::KeyX),
            "z" => code = Some(Code::KeyZ),
            _ => {}
        }
    }

    let c = code?;
    let opt_mods = if mods.is_empty() { None } else { Some(mods) };
    Some(HotKey::new(opt_mods, c))
}

#[cfg(target_os = "windows")]
pub fn set_launch_on_startup(enabled: bool) -> Result<(), Box<dyn std::error::Error>> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
        RegSetValueExW,
    };
    use windows::core::HSTRING;

    let subkey = HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value_name = HSTRING::from("Snipshot");
    let mut hkey = HKEY::default();

    unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, Some(0), KEY_WRITE, &mut hkey).ok()?;
        if enabled {
            let exe = std::env::current_exe()?;
            let quoted = format!("\"{}\"", exe.display());
            let wide: Vec<u16> = quoted.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            let res = RegSetValueExW(hkey, &value_name, Some(0), REG_SZ, Some(bytes));
            let _ = RegCloseKey(hkey);
            res.ok()?;
        } else {
            let _ = RegDeleteValueW(hkey, &value_name);
            let _ = RegCloseKey(hkey);
        }
    }

    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_launch_on_startup(_enabled: bool) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}