//! Network helpers for the NETWORK STATUS panel and the globe:
//! TCP "ping", public IP lookup, and an offline GeoLite2 City database
//! (same source the original's geolite2-redist package downloaded from).

use serde_json::{json, Value};
use std::io::Read;
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, Instant, SystemTime};
use tauri::State;

const GEO_URL: &str =
    "https://raw.githubusercontent.com/GitSquared/node-geolite2-redist/master/redist/GeoLite2-City.tar.gz";

#[derive(Default)]
pub struct Geo(pub RwLock<Option<maxminddb::Reader<Vec<u8>>>>);

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent("eDEX-UI")
        .build()
        .into()
}

fn download_db(dest: &Path) -> Result<(), String> {
    let mut resp = agent().get(GEO_URL).call().map_err(|e| e.to_string())?;
    let reader = resp.body_mut().as_reader();
    let gz = flate2::read::GzDecoder::new(reader);
    let mut archive = tar::Archive::new(gz);
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let is_mmdb = entry
            .path()
            .map(|p| p.to_string_lossy().ends_with(".mmdb"))
            .unwrap_or(false);
        if is_mmdb {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            let tmp = dest.with_extension("tmp");
            std::fs::write(&tmp, &buf).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err("no .mmdb in archive".into())
}

/// Loads the cached database, downloading it in the background first if it
/// is missing or older than 30 days.
pub fn load_geo_db(dir: PathBuf, geo: &Geo) {
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("GeoLite2-City.mmdb");
    let stale = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .map(|t| SystemTime::now().duration_since(t).unwrap_or_default() > Duration::from_secs(30 * 86400))
        .unwrap_or(true);
    if let Ok(r) = maxminddb::Reader::open_readfile(&file) {
        *geo.0.write().unwrap() = Some(r);
    }
    if stale && download_db(&file).is_ok() {
        if let Ok(r) = maxminddb::Reader::open_readfile(&file) {
            *geo.0.write().unwrap() = Some(r);
        }
    }
}

#[tauri::command]
pub fn geo_ready(geo: State<Geo>) -> bool {
    geo.0.read().unwrap().is_some()
}

/// Returns `{ location: { latitude, longitude } }` or null, like maxmind's
/// lookup in the original.
#[tauri::command]
pub fn geo_lookup(geo: State<Geo>, ip: String) -> Value {
    let Ok(addr) = ip.parse::<IpAddr>() else { return Value::Null };
    let guard = geo.0.read().unwrap();
    let Some(reader) = guard.as_ref() else { return Value::Null };
    match reader.lookup::<maxminddb::geoip2::City>(addr) {
        Ok(Some(city)) => match city.location {
            Some(loc) => json!({ "location": { "latitude": loc.latitude, "longitude": loc.longitude } }),
            None => Value::Null,
        },
        _ => Value::Null,
    }
}

#[tauri::command]
pub async fn external_ip() -> Result<String, String> {
    for url in ["https://myexternalip.com/json", "https://api.ipify.org?format=json"] {
        let res = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .user_agent("eDEX-UI")
            .build()
            .new_agent()
            .get(url)
            .call();
        if let Ok(mut r) = res {
            if let Ok(v) = r
                .body_mut()
                .read_to_string()
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
            {
                if let Some(ip) = v.get("ip").and_then(|x| x.as_str()) {
                    return Ok(ip.to_string());
                }
            }
        }
    }
    Err("could not determine external IP".into())
}

/// TCP connect round-trip time in ms, like the original's net.Socket ping.
#[tauri::command]
pub async fn tcp_ping(host: String, port: u16) -> Result<f64, String> {
    let addr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .find(|a| a.is_ipv4())
        .ok_or("no IPv4 address")?;
    let start = Instant::now();
    TcpStream::connect_timeout(&addr, Duration::from_millis(1900)).map_err(|e| e.to_string())?;
    Ok(start.elapsed().as_secs_f64() * 1000.0)
}
