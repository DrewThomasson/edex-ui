//! Terminal backend: native PTYs streamed to xterm.js over Tauri channels.
//!
//! Replaces the original node-pty + local WebSocket server. Each terminal has
//! a reader thread that forwards output, and a light tracker thread that
//! reports the shell's working directory and foreground process (used by the
//! file browser and the tab titles) only after new output arrives.

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

/// The original allowed the main shell plus 4 extra tabs.
const MAX_EXTRA: u32 = 4;

struct Shared {
    data: Mutex<Option<Channel<String>>>,
    ctrl: Mutex<Option<Channel<Value>>>,
    cwd: Mutex<String>,
    process: Mutex<String>,
    dirty: AtomicBool,
    closed: AtomicBool,
}

impl Shared {
    fn send_ctrl(&self, v: Value) {
        if let Some(c) = self.ctrl.lock().unwrap().as_ref() {
            let _ = c.send(v);
        }
    }
}

struct Pty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    shared: Arc<Shared>,
}

#[derive(Default)]
pub struct Ptys {
    map: Mutex<HashMap<u32, Pty>>,
    pub spawn_opts: Mutex<Option<SpawnOpts>>,
}

#[derive(Clone)]
pub struct SpawnOpts {
    pub shell: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub base_port: u32,
}

fn shell_cwd(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        return std::fs::read_link(format!("/proc/{pid}/cwd"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned());
    }
    #[cfg(target_os = "macos")]
    {
        use std::ffi::CStr;
        let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        let ret = unsafe {
            libc::proc_pidinfo(
                pid as libc::c_int,
                libc::PROC_PIDVNODEPATHINFO,
                0,
                &mut info as *mut _ as *mut libc::c_void,
                size,
            )
        };
        if ret <= 0 {
            return None;
        }
        let path = unsafe { CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr() as *const libc::c_char) };
        return Some(path.to_string_lossy().into_owned());
    }
    #[allow(unreachable_code)]
    {
        let _ = pid;
        None
    }
}

fn process_name(pid: i32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        return std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .ok()
            .map(|s| s.trim().to_string());
    }
    #[cfg(target_os = "macos")]
    {
        let mut buf = [0u8; 256];
        let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr() as *mut libc::c_void, buf.len() as u32) };
        if n <= 0 {
            return None;
        }
        return Some(String::from_utf8_lossy(&buf[..n as usize]).into_owned());
    }
    #[allow(unreachable_code)]
    {
        let _ = pid;
        None
    }
}

/// Decodes PTY bytes to UTF-8 without splitting multi-byte characters
/// across chunks.
fn take_utf8(pending: &mut Vec<u8>) -> String {
    match std::str::from_utf8(pending) {
        Ok(s) => {
            let out = s.to_string();
            pending.clear();
            out
        }
        Err(e) => {
            let valid = e.valid_up_to();
            match e.error_len() {
                // Incomplete sequence at the end: keep it for the next read.
                None => {
                    let out = String::from_utf8_lossy(&pending[..valid]).into_owned();
                    pending.drain(..valid);
                    out
                }
                // Genuinely invalid bytes: replace them like a normal terminal would.
                Some(_) => {
                    let out = String::from_utf8_lossy(pending).into_owned();
                    pending.clear();
                    out
                }
            }
        }
    }
}

fn spawn_pty(app: &AppHandle, opts: &SpawnOpts, id: u32, cwd: PathBuf, data: Channel<String>, ctrl: Channel<Value>) -> Result<Pty, String> {
    let system = native_pty_system();
    let pair = system
        .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| e.to_string())?;

    let mut cmd = CommandBuilder::new(&opts.shell);
    if opts.args.is_empty() {
        if !cfg!(windows) {
            cmd.arg("--login");
        }
    } else {
        cmd.args(&opts.args);
    }
    cmd.cwd(&cwd);
    for (k, v) in &opts.env {
        cmd.env(k, v);
    }

    let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    drop(pair.slave);
    let pid = child.process_id().unwrap_or(0);

    let shared = Arc::new(Shared {
        data: Mutex::new(Some(data)),
        ctrl: Mutex::new(Some(ctrl)),
        cwd: Mutex::new(cwd.to_string_lossy().into_owned()),
        process: Mutex::new(String::new()),
        dirty: AtomicBool::new(true),
        closed: AtomicBool::new(false),
    });

    // Output reader
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    {
        let shared = shared.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            let mut pending: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&buf[..n]);
                        let text = take_utf8(&mut pending);
                        if !text.is_empty() {
                            if let Some(c) = shared.data.lock().unwrap().as_ref() {
                                let _ = c.send(text);
                            }
                        }
                        shared.dirty.store(true, Ordering::Relaxed);
                    }
                }
            }
            shared.closed.store(true, Ordering::Relaxed);
            shared.send_ctrl(json!({ "type": "exit" }));
            use tauri::Manager;
            let ptys = app.state::<Ptys>();
            let removed = ptys.map.lock().unwrap().remove(&id);
            if let Some(mut p) = removed {
                let _ = p.child.wait();
            }
            if id == 0 {
                // Main shell exited: quit, like the original.
                app.exit(0);
            }
        });
    }

    // CWD + foreground process tracker
    {
        let shared = shared.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            use tauri::Manager;
            while !shared.closed.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
                if !shared.dirty.swap(false, Ordering::Relaxed) {
                    continue;
                }
                if let Some(cwd) = shell_cwd(pid) {
                    let mut cur = shared.cwd.lock().unwrap();
                    if *cur != cwd {
                        *cur = cwd.clone();
                        drop(cur);
                        shared.send_ctrl(json!({ "type": "cwd", "cwd": cwd }));
                    }
                }
                let leader = {
                    let ptys = app.state::<Ptys>();
                    let map = ptys.map.lock().unwrap();
                    map.get(&id).and_then(|p| p.master.process_group_leader())
                };
                let name = leader.and_then(process_name).unwrap_or_default();
                let mut cur = shared.process.lock().unwrap();
                if *cur != name {
                    *cur = name.clone();
                    drop(cur);
                    shared.send_ctrl(json!({ "type": "process", "name": name }));
                }
            }
        });
    }

    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    Ok(Pty { master: pair.master, writer, child, shared })
}

/// Starts (or, after a UI reload, re-attaches to) the main shell.
#[tauri::command]
pub fn pty_main(app: AppHandle, ptys: State<Ptys>, data: Channel<String>, ctrl: Channel<Value>) -> Result<Value, String> {
    let mut map = ptys.map.lock().unwrap();
    // Like the original, extra tabs don't survive a UI reload.
    let extras: Vec<u32> = map.keys().copied().filter(|k| *k != 0).collect();
    for k in extras {
        if let Some(mut p) = map.remove(&k) {
            *p.shared.ctrl.lock().unwrap() = None;
            let _ = p.child.kill();
            std::thread::spawn(move || {
                let _ = p.child.wait();
            });
        }
    }
    if let Some(p) = map.get(&0) {
        *p.shared.data.lock().unwrap() = Some(data);
        *p.shared.ctrl.lock().unwrap() = Some(ctrl);
        let cwd = p.shared.cwd.lock().unwrap().clone();
        let process = p.shared.process.lock().unwrap().clone();
        return Ok(json!({ "id": 0, "cwd": cwd, "process": process, "reattached": true }));
    }
    let opts = ptys.spawn_opts.lock().unwrap().clone().ok_or("not configured")?;
    let pty = spawn_pty(&app, &opts, 0, opts.cwd.clone(), data, ctrl)?;
    let cwd = pty.shared.cwd.lock().unwrap().clone();
    map.insert(0, pty);
    Ok(json!({ "id": 0, "cwd": cwd, "process": "", "reattached": false }))
}

/// Opens an extra tab's shell in the main shell's current directory.
/// Returns the tab id and the pseudo "port" the original showed in tab titles.
#[tauri::command]
pub fn pty_spawn(app: AppHandle, ptys: State<Ptys>, data: Channel<String>, ctrl: Channel<Value>) -> Result<Value, String> {
    let mut map = ptys.map.lock().unwrap();
    let id = (1..=MAX_EXTRA)
        .find(|i| !map.contains_key(i))
        .ok_or("ERROR: max number of ttys reached")?;
    let opts = ptys.spawn_opts.lock().unwrap().clone().ok_or("not configured")?;
    let cwd = map
        .get(&0)
        .map(|p| PathBuf::from(p.shared.cwd.lock().unwrap().clone()))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| opts.cwd.clone());
    let pty = spawn_pty(&app, &opts, id, cwd.clone(), data, ctrl)?;
    map.insert(id, pty);
    Ok(json!({ "id": id, "port": opts.base_port + 1 + id, "cwd": cwd.to_string_lossy() }))
}

#[tauri::command]
pub async fn pty_write(ptys: State<'_, Ptys>, id: u32, data: String) -> Result<(), String> {
    if let Some(p) = ptys.map.lock().unwrap().get_mut(&id) {
        p.writer.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        let _ = p.writer.flush();
    }
    Ok(())
}

#[tauri::command]
pub async fn pty_resize(ptys: State<'_, Ptys>, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    if let Some(p) = ptys.map.lock().unwrap().get(&id) {
        let _ = p.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }
    Ok(())
}

#[tauri::command]
pub fn pty_kill(ptys: State<Ptys>, id: u32) {
    if let Some(p) = ptys.map.lock().unwrap().get_mut(&id) {
        let _ = p.child.kill();
    }
}

pub fn kill_all(ptys: &Ptys) {
    for (_, p) in ptys.map.lock().unwrap().iter_mut() {
        let _ = p.child.kill();
    }
}
