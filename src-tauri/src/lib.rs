mod config;
mod fsops;
mod net;
mod pty;
mod stats;

use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};

struct AppState {
    paths: config::Paths,
    theme_override: Mutex<Option<String>>,
    kb_override: Mutex<Option<String>>,
    nointro_flag: bool,
    nocursor_flag: bool,
}

fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(windows) {
        "win32"
    } else {
        "linux"
    }
}

fn os_type() -> &'static str {
    if cfg!(target_os = "macos") {
        "Darwin"
    } else if cfg!(windows) {
        "Windows_NT"
    } else {
        "Linux"
    }
}

fn username() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default()
}

fn is_arch() -> bool {
    std::fs::read_to_string("/etc/os-release")
        .map(|s| s.contains("arch"))
        .unwrap_or(false)
}

/// Everything the UI needs before it can draw: config, paths, platform info.
/// Re-reads the files each time so "Reload UI" picks up edits.
#[tauri::command]
fn boot_info(app: tauri::AppHandle, state: State<AppState>) -> Value {
    let p = &state.paths;
    json!({
        "version": app.package_info().version.to_string(),
        "tauriVersion": tauri::VERSION,
        "platform": platform(),
        "osType": os_type(),
        "uptime": sysinfo::System::uptime(),
        "username": username(),
        "isArch": is_arch(),
        "nointroFlag": state.nointro_flag,
        "nocursorFlag": state.nocursor_flag,
        "themeOverride": *state.theme_override.lock().unwrap(),
        "kbOverride": *state.kb_override.lock().unwrap(),
        "paths": {
            "settingsDir": p.settings_dir,
            "themesDir": p.themes_dir,
            "keyboardsDir": p.keyboards_dir,
            "fontsDir": p.fonts_dir,
            "settingsFile": p.settings_file,
            "shortcutsFile": p.shortcuts_file,
            "lastWindowStateFile": p.last_window_state_file,
        },
        "settings": config::read_json(&p.settings_file),
        "shortcuts": config::read_json(&p.shortcuts_file),
        "lastWindowState": config::read_json(&p.last_window_state_file),
    })
}

#[tauri::command]
fn set_theme_override(state: State<AppState>, theme: Option<String>) {
    *state.theme_override.lock().unwrap() = theme;
}

#[tauri::command]
fn set_kb_override(state: State<AppState>, layout: Option<String>) {
    *state.kb_override.lock().unwrap() = layout;
}

#[tauri::command]
fn toggle_devtools(window: tauri::WebviewWindow) {
    if window.is_devtools_open() {
        window.close_devtools();
    } else {
        window.open_devtools();
    }
}

#[tauri::command]
fn log(level: String, message: String) {
    eprintln!("[{level}] {message}");
}

#[tauri::command]
fn relaunch(app: tauri::AppHandle) {
    pty::kill_all(&app.state::<pty::Ptys>());
    app.restart();
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

fn shell_env(settings: &Value, version: &str) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = std::env::vars()
        // Don't leak proxy settings into the shell, like the original (#222).
        .filter(|(k, _)| k != "http_proxy" && k != "https_proxy")
        .collect();
    let mut set = |k: &str, v: &str| {
        env.retain(|(ek, _)| ek != k);
        env.push((k.into(), v.into()));
    };
    set("TERM", "xterm-256color");
    set("COLORTERM", "truecolor");
    set("TERM_PROGRAM", "eDEX-UI");
    set("TERM_PROGRAM_VERSION", version);
    // Apps launched from Finder get no locale; without one, shells mangle UTF-8.
    if std::env::var("LANG").map(|v| v.is_empty()).unwrap_or(true) {
        set("LANG", "en_US.UTF-8");
    }
    if let Some(obj) = settings.get("env").and_then(|e| e.as_object()) {
        for (k, v) in obj {
            if let Some(v) = v.as_str() {
                set(k, v);
            }
        }
    }
    env
}

fn resolve_shell(shell: &str) -> String {
    if shell.contains('/') || cfg!(windows) {
        return shell.to_string();
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // GUI apps on macOS start with a minimal PATH.
    for extra in ["/bin", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
        dirs.push(PathBuf::from(extra));
    }
    dirs.into_iter()
        .map(|d| d.join(shell))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| shell.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = config::Paths::new();
    config::first_run_setup(&paths);

    let args: Vec<String> = std::env::args().collect();
    let state = AppState {
        paths: paths.clone(),
        theme_override: Mutex::new(None),
        kb_override: Mutex::new(None),
        nointro_flag: args.iter().any(|a| a == "--nointro"),
        nocursor_flag: args.iter().any(|a| a == "--nocursor"),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .manage(state)
        .manage(stats::Stats::new())
        .manage(pty::Ptys::default())
        .manage(fsops::FsWatch::default())
        .manage(net::Geo::default())
        .setup(move |app| {
            let settings = config::read_json(&paths.settings_file);
            let version = app.package_info().version.to_string();

            // Terminal configuration
            let shell = resolve_shell(settings["shell"].as_str().unwrap_or("bash"));
            let args: Vec<String> = settings["shellArgs"]
                .as_str()
                .unwrap_or("")
                .split_whitespace()
                .map(String::from)
                .collect();
            let mut cwd = PathBuf::from(settings["cwd"].as_str().unwrap_or(""));
            if !cwd.is_dir() {
                cwd = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
            }
            *app.state::<pty::Ptys>().spawn_opts.lock().unwrap() = Some(pty::SpawnOpts {
                shell,
                args,
                cwd,
                env: shell_env(&settings, &version),
                base_port: settings["port"].as_u64().unwrap_or(3000) as u32,
            });

            // GeoIP database (downloads once in the background)
            let handle = app.handle().clone();
            let geo_dir = paths.geoip_dir.clone();
            std::thread::spawn(move || {
                net::load_geo_db(geo_dir, &handle.state::<net::Geo>());
            });

            // Window, sized to the chosen monitor like the original
            let allow_windowed = settings["allowWindowed"].as_bool().unwrap_or(false);
            let force_fullscreen = settings["forceFullscreen"].as_bool().unwrap_or(true);
            let last_state = config::read_json(&paths.last_window_state_file);
            let use_fullscreen = !allow_windowed || last_state["useFullscreen"].as_bool().unwrap_or(true);

            let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("eDEX-UI")
                .background_color(tauri::webview::Color(0, 0, 0, 255))
                .decorations(allow_windowed)
                .resizable(true)
                .fullscreen(force_fullscreen && use_fullscreen)
                .disable_drag_drop_handler()
                .visible(true);

            let monitors = app.available_monitors().unwrap_or_default();
            let monitor = settings["monitor"]
                .as_u64()
                .and_then(|i| monitors.get(i as usize).cloned())
                .or_else(|| app.primary_monitor().ok().flatten());
            if let Some(m) = monitor {
                let scale = m.scale_factor();
                let pos = m.position().to_logical::<f64>(scale);
                let size = m.size().to_logical::<f64>(scale);
                if force_fullscreen && use_fullscreen {
                    builder = builder.position(pos.x, pos.y).inner_size(size.width, size.height);
                } else {
                    builder = builder.inner_size(960.0, 540.0).center();
                }
            }
            builder.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot_info,
            set_theme_override,
            set_kb_override,
            toggle_devtools,
            log,
            relaunch,
            quit,
            stats::si,
            pty::pty_main,
            pty::pty_spawn,
            pty::pty_write,
            pty::pty_resize,
            pty::pty_kill,
            fsops::fs_read_dir,
            fsops::fs_read_text,
            fsops::fs_write_text,
            fsops::fs_list_names,
            fsops::fs_exists,
            fsops::fs_watch,
            net::geo_ready,
            net::geo_lookup,
            net::external_ip,
            net::tcp_ping,
        ])
        .build(tauri::generate_context!())
        .expect("error while building eDEX-UI")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                pty::kill_all(&app.state::<pty::Ptys>());
            }
        });
}
