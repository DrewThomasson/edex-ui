//! File-browser support: directory listing, text file read/write and a
//! directory watcher (replaces Node's fs + fs.watch in the renderer).

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct FsWatch(Mutex<Option<RecommendedWatcher>>);

/// Lists a directory with lstat info for every entry in one call
/// (the original did one async lstat round-trip per file).
#[tauri::command]
pub async fn fs_read_dir(path: String) -> Result<Vec<Value>, String> {
    let entries = std::fs::read_dir(&path).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        match std::fs::symlink_metadata(entry.path()) {
            Ok(md) => {
                let ft = md.file_type();
                let mtime = md
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64);
                out.push(json!({
                    "name": name,
                    "ok": true,
                    "isDir": ft.is_dir(),
                    "isFile": ft.is_file(),
                    "isSymlink": ft.is_symlink(),
                    "size": md.len(),
                    "mtime": mtime,
                }));
            }
            Err(_) => out.push(json!({ "name": name, "ok": false })),
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn fs_read_text(path: String) -> Result<String, String> {
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[tauri::command]
pub async fn fs_write_text(path: String, data: String) -> Result<(), String> {
    std::fs::write(&path, data).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fs_list_names(path: String) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = std::fs::read_dir(&path)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    Ok(v)
}

#[tauri::command]
pub async fn fs_exists(path: String) -> bool {
    Path::new(&path).exists()
}

/// Watches one directory (non-recursive) and emits "fs-change" when entries
/// are added, removed or renamed. Plain content edits are ignored, like the
/// original (#758).
#[tauri::command]
pub fn fs_watch(app: AppHandle, state: State<FsWatch>, path: String) -> Result<(), String> {
    let mut guard = state.0.lock().unwrap();
    *guard = None;
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            let content_only = matches!(
                ev.kind,
                EventKind::Modify(notify::event::ModifyKind::Data(_))
                    | EventKind::Modify(notify::event::ModifyKind::Metadata(_))
                    | EventKind::Access(_)
            );
            if !content_only {
                let _ = app.emit("fs-change", ());
            }
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(Path::new(&path), RecursiveMode::NonRecursive)
        .map_err(|e| e.to_string())?;
    *guard = Some(watcher);
    Ok(())
}
