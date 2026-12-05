//! System proxy. Previous values are backed up to disk before changing anything, so a crash never leaves the
//! user offline: the next start restores them. Windows: WinINet. Linux: GNOME (gsettings) and KDE (kioslaverc).

use crate::state::home;
use serde::{Deserialize, Serialize};

fn backup_file() -> std::path::PathBuf { home().join("proxy-backup.json") }

pub fn enabled_by_us() -> bool { backup_file().exists() }

pub use imp::{enable, restore};

#[cfg(windows)]
mod imp {
use super::*;
use winreg::{enums::*, RegKey};

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
const BYPASS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";

#[derive(Serialize, Deserialize)]
struct Backup { enable: u32, server: Option<String>, #[serde(rename = "override")] over: Option<String>, #[serde(rename = "autoConfigUrl")] pac: Option<String> }

fn key() -> std::io::Result<RegKey> { RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(KEY, KEY_READ | KEY_WRITE) }

fn refresh() {
    #[link(name = "wininet")]
    unsafe extern "system" { fn InternetSetOptionW(h: *mut core::ffi::c_void, opt: u32, buf: *mut core::ffi::c_void, len: u32) -> i32; }
    unsafe {
        InternetSetOptionW(std::ptr::null_mut(), 39, std::ptr::null_mut(), 0); // SETTINGS_CHANGED
        InternetSetOptionW(std::ptr::null_mut(), 37, std::ptr::null_mut(), 0); // REFRESH
    }
}

pub fn enable(http_port: u16, socks_port: u16) -> anyhow::Result<()> {
    let k = key()?;
    if !backup_file().exists() {
        let b = Backup { enable: k.get_value("ProxyEnable").unwrap_or(0), server: k.get_value("ProxyServer").ok(),
            over: k.get_value("ProxyOverride").ok(), pac: k.get_value("AutoConfigURL").ok() };
        std::fs::write(backup_file(), serde_json::to_string(&b)?)?;
    }
    k.set_value("ProxyServer", &format!("http=127.0.0.1:{http_port};https=127.0.0.1:{http_port};socks=127.0.0.1:{socks_port}"))?;
    k.set_value("ProxyOverride", &BYPASS)?;
    let _ = k.delete_value("AutoConfigURL");
    k.set_value("ProxyEnable", &1u32)?;
    refresh();
    Ok(())
}

/// Puts back whatever the user had before. Safe to call any number of times.
pub fn restore() {
    if !backup_file().exists() { return; }
    if let Ok(k) = key() {
        let b: Option<Backup> = std::fs::read_to_string(backup_file()).ok().and_then(|t| serde_json::from_str(&t).ok());
        let set = |name: &str, v: &Option<String>| match v { Some(x) => { let _ = k.set_value(name, x); } None => { let _ = k.delete_value(name); } };
        match b {
            Some(b) => { let _ = k.set_value("ProxyEnable", &b.enable); set("ProxyServer", &b.server); set("ProxyOverride", &b.over); set("AutoConfigURL", &b.pac); }
            None => { let _ = k.set_value("ProxyEnable", &0u32); }
        }
        refresh();
    }
    let _ = std::fs::remove_file(backup_file());
}
}

#[cfg(not(windows))]
mod imp {
use super::*;
use std::process::Command;

const NO_PROXY: &[&str] = &["localhost", "127.0.0.0/8", "::1", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"];

/// One setting: (tool, group/schema, key) with the value as the tool prints and accepts it.
#[derive(Serialize, Deserialize, Clone)]
struct Item { tool: String, group: String, key: String, value: Option<String> }

fn has(tool: &str) -> bool { Command::new(tool).arg("--help").output().is_ok() }

fn gs_get(schema: &str, key: &str) -> Option<String> {
    let o = Command::new("gsettings").args(["get", schema, key]).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}
fn gs_set(schema: &str, key: &str, v: &str) { let _ = Command::new("gsettings").args(["set", schema, key, v]).output(); }

fn kde() -> Option<(&'static str, &'static str)> {
    [("kwriteconfig6", "kreadconfig6"), ("kwriteconfig5", "kreadconfig5")].into_iter().find(|(w, _)| has(w))
}
fn kde_get(read: &str, key: &str) -> Option<String> {
    let o = Command::new(read).args(["--file", "kioslaverc", "--group", "Proxy Settings", "--key", key]).output().ok()?;
    let v = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!v.is_empty()).then_some(v)
}
fn kde_set(write: &str, key: &str, v: Option<&str>) {
    let mut c = Command::new(write);
    c.args(["--file", "kioslaverc", "--group", "Proxy Settings", "--key", key]);
    match v { Some(v) => { c.arg(v); } None => { c.arg("--delete"); } }
    let _ = c.output();
}
fn kde_reload() {
    let _ = Command::new("dbus-send").args(["--type=signal", "/KIO/Scheduler", "org.kde.KIO.Scheduler.reparseSlaveConfiguration", "string:"]).output();
}

/// What we are about to change, with the values it has now.
fn current() -> Vec<Item> {
    let mut v = vec![];
    if has("gsettings") && gs_get("org.gnome.system.proxy", "mode").is_some() {
        let mut add = |schema: &str, key: &str| v.push(Item { tool: "gsettings".into(), group: schema.into(), key: key.into(), value: gs_get(schema, key) });
        add("org.gnome.system.proxy", "mode");
        add("org.gnome.system.proxy", "ignore-hosts");
        for p in ["http", "https", "socks"] { add(&format!("org.gnome.system.proxy.{p}"), "host"); add(&format!("org.gnome.system.proxy.{p}"), "port"); }
    }
    if let Some((w, r)) = kde() {
        for key in ["ProxyType", "httpProxy", "httpsProxy", "socksProxy", "NoProxyFor"] {
            v.push(Item { tool: w.into(), group: r.into(), key: key.into(), value: kde_get(r, key) });
        }
    }
    v
}

fn set(items: &[Item]) {
    let mut kde_touched = false;
    for i in items {
        if i.tool == "gsettings" { if let Some(v) = &i.value { gs_set(&i.group, &i.key, v); } }
        else { kde_set(&i.tool, &i.key, i.value.as_deref()); kde_touched = true; }
    }
    if kde_touched { kde_reload(); }
}

pub fn enable(http_port: u16, socks_port: u16) -> anyhow::Result<()> {
    let now = current();
    anyhow::ensure!(!now.is_empty(), crate::t!("No system proxy settings found (GNOME or KDE). Use TUN mode or set the proxy 127.0.0.1:%1 in your apps.", http_port));
    if !backup_file().exists() { std::fs::write(backup_file(), serde_json::to_string(&now)?)?; }
    let ignore = format!("[{}]", NO_PROXY.iter().map(|h| format!("'{h}'")).collect::<Vec<_>>().join(", "));
    let want: Vec<Item> = now.iter().map(|i| {
        let v = if i.tool == "gsettings" {
            match (i.group.rsplit('.').next().unwrap_or(""), i.key.as_str()) {
                (_, "mode") => "'manual'".to_string(),
                (_, "ignore-hosts") => ignore.clone(),
                (_, "host") => "'127.0.0.1'".to_string(),
                ("socks", "port") => socks_port.to_string(),
                (_, "port") => http_port.to_string(),
                _ => return i.clone(),
            }
        } else {
            match i.key.as_str() {
                "ProxyType" => "1".to_string(),
                "httpProxy" | "httpsProxy" => format!("http://127.0.0.1 {http_port}"),
                "socksProxy" => format!("socks://127.0.0.1 {socks_port}"),
                "NoProxyFor" => NO_PROXY.join(","),
                _ => return i.clone(),
            }
        };
        Item { value: Some(v), ..i.clone() }
    }).collect();
    set(&want);
    Ok(())
}

/// Puts back whatever the user had before. Safe to call any number of times.
pub fn restore() {
    if !backup_file().exists() { return; }
    match std::fs::read_to_string(backup_file()).ok().and_then(|t| serde_json::from_str::<Vec<Item>>(&t).ok()) {
        Some(items) => set(&items),
        None => { if has("gsettings") { gs_set("org.gnome.system.proxy", "mode", "'none'"); } if let Some((w, _)) = kde() { kde_set(w, "ProxyType", Some("0")); kde_reload(); } }
    }
    let _ = std::fs::remove_file(backup_file());
}
}
