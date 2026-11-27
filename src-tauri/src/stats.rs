//! System information, returned in the same shapes the original got from the
//! `systeminformation` npm package, so the UI modules stay unchanged.
//!
//! The original ran up to 7 worker processes that each spawned `ps`, `lsof`,
//! `netstat`, `sysctl`... every few seconds. Here everything is read in-process
//! through native OS APIs and lightly cached, so repeated calls are nearly free.

use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sysinfo::{
    Components, CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind,
    ProcessStatus, ProcessesToUpdate, System, UpdateKind, Users,
};
use tauri::State;

pub struct Stats {
    sys: Mutex<System>,
    procs_at: Mutex<Option<(Instant, Value)>>,
    users: Mutex<Users>,
    nets: Mutex<(Networks, Instant)>,
    components: Mutex<Option<Components>>,
    battery: Mutex<Option<starship_battery::Manager>>,
    static_info: Mutex<Option<(Value, Value)>>,
}

impl Stats {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_specifics(CpuRefreshKind::everything());
        Stats {
            sys: Mutex::new(sys),
            procs_at: Mutex::new(None),
            users: Mutex::new(Users::new_with_refreshed_list()),
            nets: Mutex::new((Networks::new_with_refreshed_list(), Instant::now())),
            components: Mutex::new(None),
            battery: Mutex::new(starship_battery::Manager::new().ok()),
            static_info: Mutex::new(None),
        }
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// "Intel(R) Core(TM) i7-8750H CPU @ 2.20GHz" -> ("Intel®", "Core™ i7-8750H")
/// "Apple M1 Pro" -> ("Apple", "M1 Pro")
fn split_cpu_brand(vendor: &str, brand: &str) -> (String, String) {
    let cleaned = brand
        .replace("(R)", "®")
        .replace("(TM)", "™")
        .replace("(tm)", "™");
    let cleaned = cleaned.split(" @ ").next().unwrap_or("").replace(" CPU", "");
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut parts = cleaned.splitn(2, ' ');
    let first = parts.next().unwrap_or("").to_string();
    let rest = parts.next().unwrap_or("").to_string();
    if !first.is_empty() && !rest.is_empty() {
        return (first, rest);
    }
    let vendor = match vendor {
        "GenuineIntel" => "Intel®",
        "AuthenticAMD" => "AMD",
        v => v,
    };
    (vendor.to_string(), cleaned)
}

#[cfg(target_os = "linux")]
fn cpu_max_ghz() -> Option<f64> {
    let khz: f64 = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(khz / 1_000_000.0)
}
#[cfg(not(target_os = "linux"))]
fn cpu_max_ghz() -> Option<f64> {
    None
}

fn cpu(stats: &Stats) -> Value {
    let mut sys = stats.sys.lock().unwrap();
    sys.refresh_cpu_frequency();
    let cpus = sys.cpus();
    let first = cpus.first();
    let (manufacturer, brand) = split_cpu_brand(
        first.map(|c| c.vendor_id()).unwrap_or(""),
        first.map(|c| c.brand()).unwrap_or(""),
    );
    let freqs: Vec<f64> = cpus.iter().map(|c| c.frequency() as f64 / 1000.0).collect();
    let avg = if freqs.is_empty() { 0.0 } else { freqs.iter().sum::<f64>() / freqs.len() as f64 };
    let max = cpu_max_ghz().unwrap_or_else(|| freqs.iter().cloned().fold(0.0, f64::max));
    json!({
        "manufacturer": manufacturer,
        "brand": brand,
        "cores": cpus.len(),
        "physicalCores": System::physical_core_count().unwrap_or(cpus.len()),
        "speed": (avg * 100.0).round() / 100.0,
        "speedMax": (max * 100.0).round() / 100.0,
    })
}

fn current_load(stats: &Stats) -> Value {
    let mut sys = stats.sys.lock().unwrap();
    sys.refresh_cpu_usage();
    let cpus: Vec<Value> = sys.cpus().iter().map(|c| json!({ "load": c.cpu_usage() as f64 })).collect();
    json!({ "currentLoad": sys.global_cpu_usage(), "cpus": cpus })
}

fn cpu_temperature(stats: &Stats) -> Value {
    let mut guard = stats.components.lock().unwrap();
    let comps = guard.get_or_insert_with(Components::new_with_refreshed_list);
    comps.refresh(false);
    let max = comps
        .list()
        .iter()
        .filter_map(|c| c.temperature())
        .filter(|t| t.is_finite() && *t > 0.0 && *t < 150.0)
        .fold(None, |m: Option<f32>, t| Some(m.map_or(t, |m| m.max(t))));
    match max {
        Some(t) => json!({ "max": t.round() as i64 }),
        None => json!({ "max": "--" }),
    }
}

fn status_str(s: ProcessStatus) -> &'static str {
    match s {
        ProcessStatus::Run => "running",
        ProcessStatus::Sleep | ProcessStatus::Idle => "sleeping",
        ProcessStatus::Stop => "stopped",
        ProcessStatus::Zombie => "zombie",
        ProcessStatus::Tracing => "tracing",
        ProcessStatus::Dead => "dead",
        ProcessStatus::UninterruptibleDiskSleep => "blocked",
        _ => "unknown",
    }
}

fn processes(stats: &Stats) -> Value {
    // The top-processes list and the CPU "tasks" counter both ask for this;
    // share one refresh between them.
    {
        let cached = stats.procs_at.lock().unwrap();
        if let Some((at, v)) = cached.as_ref() {
            if at.elapsed() < Duration::from_millis(900) {
                return v.clone();
            }
        }
    }
    let mut sys = stats.sys.lock().unwrap();
    sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_user(UpdateKind::OnlyIfNotSet),
    );
    let ncpu = sys.cpus().len().max(1) as f64;
    let total_mem = sys.total_memory().max(1) as f64;
    let users = stats.users.lock().unwrap();
    let list: Vec<Value> = sys
        .processes()
        .values()
        .filter(|p| p.thread_kind().is_none())
        .map(|p| {
            let user = p
                .user_id()
                .and_then(|u| users.get_user_by_id(u))
                .map(|u| u.name().to_string())
                .unwrap_or_default();
            let started = chrono::DateTime::from_timestamp(p.start_time() as i64, 0)
                .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default();
            json!({
                "pid": p.pid().as_u32(),
                "name": p.name().to_string_lossy(),
                "cpu": round1(p.cpu_usage() as f64 / ncpu),
                "mem": round1(p.memory() as f64 * 100.0 / total_mem),
                "user": user,
                "state": status_str(p.status()),
                "started": started,
            })
        })
        .collect();
    let v = json!({ "all": list.len(), "list": list });
    *stats.procs_at.lock().unwrap() = Some((Instant::now(), v.clone()));
    v
}

fn mem(stats: &Stats) -> Value {
    let mut sys = stats.sys.lock().unwrap();
    sys.refresh_memory();
    let total = sys.total_memory();
    let free = sys.free_memory().min(total);
    let available = sys.available_memory().min(total).max(free);
    json!({
        "total": total,
        "free": free,
        "used": total - free,
        "active": total - available,
        "available": available,
        "swaptotal": sys.total_swap(),
        "swapused": sys.used_swap(),
    })
}

fn battery(stats: &Stats) -> Value {
    use starship_battery::State as BState;
    let guard = stats.battery.lock().unwrap();
    let bat = guard
        .as_ref()
        .and_then(|m| m.batteries().ok())
        .and_then(|mut it| it.find_map(|b| b.ok()));
    match bat {
        Some(b) => {
            let pct = (b.state_of_charge().value * 100.0).round() as i64;
            let state = b.state();
            json!({
                "hasBattery": true,
                "isCharging": state == BState::Charging,
                "acConnected": state != BState::Discharging,
                "percent": pct,
            })
        }
        None => json!({ "hasBattery": false, "isCharging": false, "acConnected": true, "percent": 100 }),
    }
}

#[cfg(target_os = "linux")]
fn hardware_info(has_battery: bool) -> (Value, Value) {
    let read = |f: &str| {
        std::fs::read_to_string(format!("/sys/class/dmi/id/{f}"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    // SMBIOS chassis types, named like systeminformation does.
    const CHASSIS: [&str; 37] = [
        "", "Other", "Unknown", "Desktop", "Low Profile Desktop", "Pizza Box", "Mini Tower",
        "Tower", "Portable", "Laptop", "Notebook", "Hand Held", "Docking Station", "All in One",
        "Sub Notebook", "Space-Saving", "Lunch Box", "Main System Chassis", "Expansion Chassis",
        "SubChassis", "Bus Expansion Chassis", "Peripheral Chassis", "RAID Chassis",
        "Rack Mount Chassis", "Sealed-Case PC", "Multi-System Chassis", "Compact PCI",
        "Advanced TCA", "Blade", "Blade Enclosure", "Tablet", "Convertible", "Detachable",
        "IoT Gateway", "Embedded PC", "Mini PC", "Stick PC",
    ];
    let chassis = read("chassis_type")
        .parse::<usize>()
        .ok()
        .and_then(|n| CHASSIS.get(n).map(|s| s.to_string()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| if has_battery { "Laptop".into() } else { "Desktop".into() });
    (
        json!({ "manufacturer": read("sys_vendor"), "model": read("product_name") }),
        json!({ "type": chassis }),
    )
}

#[cfg(target_os = "macos")]
fn hardware_info(has_battery: bool) -> (Value, Value) {
    let mut buf = [0u8; 256];
    let mut len = buf.len();
    let name = std::ffi::CString::new("hw.model").unwrap();
    let ok = unsafe {
        libc::sysctlbyname(name.as_ptr(), buf.as_mut_ptr() as *mut libc::c_void, &mut len, std::ptr::null_mut(), 0)
    } == 0;
    let model = if ok {
        String::from_utf8_lossy(&buf[..len]).trim_end_matches('\0').to_string()
    } else {
        "Mac".to_string()
    };
    let chassis = if model.contains("Book") || has_battery { "Laptop" } else { "Desktop" };
    (
        json!({ "manufacturer": "Apple Inc.", "model": model }),
        json!({ "type": chassis }),
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn hardware_info(has_battery: bool) -> (Value, Value) {
    (
        json!({ "manufacturer": "Unknown", "model": "Unknown" }),
        json!({ "type": if has_battery { "Laptop" } else { "Desktop" } }),
    )
}

fn static_info(stats: &Stats) -> (Value, Value) {
    if let Some(v) = stats.static_info.lock().unwrap().clone() {
        return v;
    }
    let has_battery = battery(stats)["hasBattery"].as_bool().unwrap_or(false);
    let v = hardware_info(has_battery);
    *stats.static_info.lock().unwrap() = Some(v.clone());
    v
}

fn operstate(iface: &str, has_ip4: bool) -> &'static str {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = std::fs::read_to_string(format!("/sys/class/net/{iface}/operstate")) {
            return match s.trim() {
                "up" => "up",
                "unknown" if has_ip4 => "up",
                _ => "down",
            };
        }
    }
    let _ = iface;
    if has_ip4 { "up" } else { "down" }
}

/// Puts physical-looking interfaces first so the UI picks Wi-Fi/Ethernet
/// over VPN tunnels, bridges and virtual adapters.
fn iface_rank(name: &str) -> u8 {
    let n = name.to_lowercase();
    if n.starts_with("en") || n.starts_with("eth") || n.starts_with("wl") {
        0
    } else if n.starts_with("lo") {
        3
    } else if n.starts_with("docker") || n.starts_with("br") || n.starts_with("veth") || n.starts_with("virbr")
        || n.starts_with("utun") || n.starts_with("awdl") || n.starts_with("llw") || n.starts_with("anpi")
        || n.starts_with("bridge") || n.starts_with("tun") || n.starts_with("tap")
    {
        2
    } else {
        1
    }
}

fn network_interfaces(stats: &Stats) -> Value {
    let mut nets = stats.nets.lock().unwrap();
    nets.0.refresh(true);
    let mut list: Vec<(u8, String, Value)> = nets
        .0
        .list()
        .iter()
        .map(|(name, data)| {
            let ip4 = data
                .ip_networks()
                .iter()
                .find(|n| n.addr.is_ipv4())
                .map(|n| n.addr.to_string())
                .unwrap_or_default();
            let mac = data.mac_address();
            let mac = if mac.is_unspecified() { String::new() } else { mac.to_string() };
            let internal = name.starts_with("lo") || ip4.starts_with("127.");
            (
                iface_rank(name),
                name.clone(),
                json!({
                    "iface": name,
                    "operstate": operstate(name, !ip4.is_empty()),
                    "internal": internal,
                    "ip4": ip4,
                    "mac": mac,
                }),
            )
        })
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    Value::Array(list.into_iter().map(|x| x.2).collect())
}

fn network_stats(stats: &Stats, iface: &str) -> Value {
    let mut nets = stats.nets.lock().unwrap();
    let elapsed = nets.1.elapsed().as_secs_f64().max(0.001);
    nets.0.refresh(true);
    nets.1 = Instant::now();
    let v = match nets.0.list().get(iface) {
        Some(d) => json!({
            "iface": iface,
            "rx_bytes": d.total_received(),
            "tx_bytes": d.total_transmitted(),
            "rx_sec": d.received() as f64 / elapsed,
            "tx_sec": d.transmitted() as f64 / elapsed,
        }),
        None => json!({ "iface": iface, "rx_bytes": 0, "tx_bytes": 0, "rx_sec": 0, "tx_sec": 0 }),
    };
    json!([v])
}

#[cfg(target_os = "linux")]
fn network_connections() -> Value {
    use std::net::{Ipv4Addr, Ipv6Addr};
    let mut out = Vec::new();
    for (file, v6) in [("/proc/net/tcp", false), ("/proc/net/tcp6", true)] {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        for line in text.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 4 || cols[3] != "01" {
                continue; // 01 = ESTABLISHED
            }
            let Some((hex, _)) = cols[2].split_once(':') else { continue };
            let ip = if !v6 {
                u32::from_str_radix(hex, 16).ok().map(|n| Ipv4Addr::from(n.swap_bytes()).to_string())
            } else if hex.len() == 32 {
                let mut bytes = [0u8; 16];
                for word in 0..4 {
                    let w = u32::from_str_radix(&hex[word * 8..word * 8 + 8], 16).unwrap_or(0).swap_bytes();
                    bytes[word * 4..word * 4 + 4].copy_from_slice(&w.to_be_bytes());
                }
                let a = Ipv6Addr::from(bytes);
                Some(a.to_ipv4_mapped().map(|x| x.to_string()).unwrap_or_else(|| a.to_string()))
            } else {
                None
            };
            if let Some(ip) = ip {
                out.push(json!({ "peeraddress": ip, "state": "ESTABLISHED" }));
            }
        }
    }
    Value::Array(out)
}

#[cfg(target_os = "macos")]
fn network_connections() -> Value {
    // macOS has no /proc; one short `netstat` every few seconds (only while
    // the globe is online) is far cheaper than the original's lsof calls.
    let Ok(out) = std::process::Command::new("/usr/sbin/netstat").args(["-an", "-p", "tcp"]).output() else {
        return json!([]);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let list: Vec<Value> = text
        .lines()
        .filter(|l| l.ends_with("ESTABLISHED"))
        .filter_map(|l| {
            let cols: Vec<&str> = l.split_whitespace().collect();
            let foreign = cols.get(4)?;
            let (ip, _port) = foreign.rsplit_once('.')?;
            Some(json!({ "peeraddress": ip, "state": "ESTABLISHED" }))
        })
        .collect();
    Value::Array(list)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn network_connections() -> Value {
    json!([])
}

fn disks_sorted() -> Vec<(String, String, String, u64, u64, bool)> {
    let disks = Disks::new_with_refreshed_list();
    let mut v: Vec<_> = disks
        .list()
        .iter()
        .map(|d| {
            (
                d.mount_point().to_string_lossy().into_owned(),
                d.name().to_string_lossy().into_owned(),
                d.file_system().to_string_lossy().into_owned(),
                d.total_space(),
                d.available_space(),
                d.is_removable(),
            )
        })
        .collect();
    // Shortest mount first, so the UI's "last prefix match wins" picks the
    // most specific mount for a path.
    v.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then(a.0.cmp(&b.0)));
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

fn fs_size() -> Value {
    Value::Array(
        disks_sorted()
            .into_iter()
            .map(|(mount, name, fstype, total, avail, _)| {
                let used = total.saturating_sub(avail);
                let usep = if total > 0 { used as f64 * 100.0 / total as f64 } else { f64::NAN };
                json!({
                    "fs": name, "type": fstype, "mount": mount, "size": total, "used": used,
                    "available": avail, "use": if usep.is_nan() { Value::Null } else { json!(round1(usep)) },
                })
            })
            .collect(),
    )
}

fn block_devices() -> Value {
    Value::Array(
        disks_sorted()
            .into_iter()
            .filter(|d| std::path::Path::new(&d.0).exists())
            .map(|(mount, name, fstype, _, _, removable)| {
                let label = std::path::Path::new(&mount)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let ty = if fstype.eq_ignore_ascii_case("iso9660") || fstype.eq_ignore_ascii_case("cd9660") { "rom" } else { "part" };
                json!({ "name": name, "label": label, "mount": mount, "type": ty, "removable": removable, "fsType": fstype })
            })
            .collect(),
    )
}

/// Single entry point mirroring `systeminformation`'s function names, used by
/// the UI's `window.si` proxy.
#[tauri::command]
pub async fn si(stats: State<'_, Stats>, call: String, args: Vec<Value>) -> Result<Value, String> {
    let s = stats.inner();
    Ok(match call.as_str() {
        "cpu" => cpu(s),
        "currentLoad" => current_load(s),
        "cpuTemperature" => cpu_temperature(s),
        "processes" => processes(s),
        "mem" => mem(s),
        "battery" => battery(s),
        "system" => static_info(s).0,
        "chassis" => static_info(s).1,
        "networkInterfaces" => network_interfaces(s),
        "networkStats" => network_stats(s, args.first().and_then(|v| v.as_str()).unwrap_or("")),
        "networkConnections" => network_connections(),
        "fsSize" => fs_size(),
        "blockDevices" => block_devices(),
        "uptime" => json!(System::uptime()),
        other => return Err(format!("Unsupported systeminformation call: {other}")),
    })
}
