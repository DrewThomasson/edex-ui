//! Settings files and first-run setup.
//!
//! Uses the same config folder and file formats as the original Electron app
//! (`~/Library/Application Support/eDEX-UI` on macOS, `~/.config/eDEX-UI` on Linux),
//! so existing settings, themes and keyboard layouts carry over.

use include_dir::{include_dir, Dir};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

static THEMES: Dir = include_dir!("$CARGO_MANIFEST_DIR/../ui/assets/themes");
static KB_LAYOUTS: Dir = include_dir!("$CARGO_MANIFEST_DIR/../ui/assets/kb_layouts");
static FONTS: Dir = include_dir!("$CARGO_MANIFEST_DIR/../ui/assets/fonts");

#[derive(Clone)]
pub struct Paths {
    pub settings_dir: PathBuf,
    pub themes_dir: PathBuf,
    pub keyboards_dir: PathBuf,
    pub fonts_dir: PathBuf,
    pub settings_file: PathBuf,
    pub shortcuts_file: PathBuf,
    pub last_window_state_file: PathBuf,
    pub geoip_dir: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let base = dirs::config_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
            .join("eDEX-UI");
        Paths {
            themes_dir: base.join("themes"),
            keyboards_dir: base.join("keyboards"),
            fonts_dir: base.join("fonts"),
            settings_file: base.join("settings.json"),
            shortcuts_file: base.join("shortcuts.json"),
            last_window_state_file: base.join("lastWindowState.json"),
            geoip_dir: base.join("geoIPcache"),
            settings_dir: base,
        }
    }
}

fn default_shell() -> String {
    if cfg!(windows) {
        return "powershell.exe".into();
    }
    // The original defaulted to bash; use the user's login shell when known
    // (zsh on modern macOS) so the terminal behaves like their normal one.
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "bash".into())
}

fn write_json_if_missing(path: &Path, value: Value) {
    if !path.exists() {
        let _ = fs::write(path, serde_json::to_string_pretty(&value).unwrap());
    }
}

fn mirror(dir: &Dir, dest: &Path) {
    let _ = fs::create_dir_all(dest);
    for file in dir.files() {
        if let Some(name) = file.path().file_name() {
            let _ = fs::write(dest.join(name), file.contents());
        }
    }
}

/// Creates default config files and mirrors the bundled themes, keyboard
/// layouts and fonts into the config folder, like the original did at boot.
pub fn first_run_setup(p: &Paths) {
    let _ = fs::create_dir_all(&p.settings_dir);
    write_json_if_missing(
        &p.settings_file,
        json!({
            "shell": default_shell(),
            "shellArgs": "",
            "cwd": p.settings_dir.to_string_lossy(),
            "keyboard": "en-US",
            "theme": "tron",
            "termFontSize": 15,
            "audio": true,
            "audioVolume": 1.0,
            "disableFeedbackAudio": false,
            "clockHours": 24,
            "pingAddr": "1.1.1.1",
            "port": 3000,
            "nointro": false,
            "nocursor": false,
            "forceFullscreen": true,
            "allowWindowed": false,
            "excludeThreadsFromToplist": true,
            "hideDotfiles": false,
            "fsListView": false,
            "experimentalGlobeFeatures": false,
            "experimentalFeatures": false
        }),
    );
    write_json_if_missing(
        &p.shortcuts_file,
        json!([
            { "type": "app", "trigger": "Ctrl+Shift+C", "action": "COPY", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+V", "action": "PASTE", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Tab", "action": "NEXT_TAB", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+Tab", "action": "PREVIOUS_TAB", "enabled": true },
            { "type": "app", "trigger": "Ctrl+X", "action": "TAB_X", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+S", "action": "SETTINGS", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+K", "action": "SHORTCUTS", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+F", "action": "FUZZY_SEARCH", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+L", "action": "FS_LIST_VIEW", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+H", "action": "FS_DOTFILES", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+P", "action": "KB_PASSMODE", "enabled": true },
            { "type": "app", "trigger": "Ctrl+Shift+I", "action": "DEV_DEBUG", "enabled": false },
            { "type": "app", "trigger": "Ctrl+Shift+F5", "action": "DEV_RELOAD", "enabled": true },
            { "type": "shell", "trigger": "Ctrl+Shift+Alt+Space", "action": "neofetch", "linebreak": true, "enabled": false }
        ]),
    );
    write_json_if_missing(&p.last_window_state_file, json!({ "useFullscreen": true }));

    mirror(&THEMES, &p.themes_dir);
    mirror(&KB_LAYOUTS, &p.keyboards_dir);
    mirror(&FONTS, &p.fonts_dir);
}

pub fn read_json(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}
