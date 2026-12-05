//! AmneziaWG obfuscation (S1–S4, H1–H4 ranges, I1–I5, J/Itime — AWG 1.0, 1.5 and 2.0) through mihomo, a userspace
//! engine: no driver, no service, no administrator rights. mihomo only carries the tunnel and offers it as a local
//! SOCKS port; Xray stays in front of it, so proxy mode, TUN, routing and presets work as with any other server.

use super::NoWindow;
use crate::model::ProxyNode;
use crate::state::{core_dir, home};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

static CHILD: Mutex<Option<Child>> = Mutex::new(None);

pub fn exe() -> PathBuf { core_dir().join(super::exe_name("mihomo")) }
pub fn installed() -> bool { exe().exists() }
fn pid_file() -> PathBuf { home().join("mihomo.pid") }

/// Latest release tag via the /releases/latest redirect (no API call, so no rate limit).
pub fn latest_version() -> anyhow::Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().max_redirects(0).http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20))).user_agent("Uplinx").build().into();
    let r = agent.get("https://github.com/MetaCubeX/mihomo/releases/latest").call()?;
    let loc = r.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let tag = loc.rsplit('/').next().unwrap_or("").to_string();
    anyhow::ensure!(tag.starts_with('v') && tag[1..].chars().next().is_some_and(|c| c.is_ascii_digit()), "couldn't find the mihomo release");
    Ok(tag)
}

/// The build for this system; "compatible" (x86-64 v1) runs on any 64-bit Intel/AMD processor.
pub fn download_url(tag: &str) -> String {
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64-compatible" };
    let (os, ext) = if cfg!(windows) { ("windows", "zip") } else { ("linux", "gz") };
    format!("https://github.com/MetaCubeX/mihomo/releases/download/{tag}/mihomo-{os}-{arch}-{tag}.{ext}")
}

/// Writes the program from the release archive (a zip with one .exe, or a gzipped binary) into the core folder.
pub fn unpack(data: Vec<u8>) -> anyhow::Result<()> {
    let mut bin = vec![];
    if cfg!(windows) {
        let mut ar = zip::ZipArchive::new(std::io::Cursor::new(data))?;
        let i = (0..ar.len()).find(|&i| ar.by_index(i).is_ok_and(|f| f.name().to_lowercase().ends_with(".exe")))
            .ok_or_else(|| anyhow::anyhow!("mihomo.exe not found in the release"))?;
        ar.by_index(i)?.read_to_end(&mut bin)?;
    } else {
        flate2::read::GzDecoder::new(std::io::Cursor::new(data)).read_to_end(&mut bin)?;
    }
    anyhow::ensure!(bin.len() > 1 << 20, "the mihomo download is damaged");
    let target = exe();
    let tmp = target.with_extension("part");
    std::fs::write(&tmp, bin)?;
    super::make_executable(&tmp)?;
    std::fs::rename(&tmp, &target)?;
    Ok(())
}

fn strip_prefix(a: &str) -> String { a.split('/').next().unwrap_or("").trim().to_string() }

/// The server as a mihomo WireGuard proxy named "awg" with its AmneziaWG options.
pub fn proxy(n: &ProxyNode, server_ip: &str) -> Value {
    let addrs: Vec<String> = n.wg_addresses.split(',').map(strip_prefix).filter(|a| !a.is_empty()).collect();
    let mut p = json!({
        "name": "awg", "type": "wireguard", "server": server_ip, "port": n.port, "udp": true,
        "private-key": n.wg_private_key, "public-key": n.wg_public_key, "mtu": n.wg_mtu,
    });
    if let Some(v4) = addrs.iter().find(|a| !a.contains(':')) { p["ip"] = json!(v4); }
    if let Some(v6) = addrs.iter().find(|a| a.contains(':')) { p["ipv6"] = json!(v6); }
    if !n.wg_pre_shared_key.is_empty() { p["pre-shared-key"] = json!(n.wg_pre_shared_key); }
    if n.wg_keepalive > 0 { p["persistent-keepalive"] = json!(n.wg_keepalive); }
    let reserved: Vec<u8> = n.wg_reserved.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if reserved.len() == 3 { p["reserved"] = json!(reserved); }
    // names are resolved inside the tunnel, with the server's own DNS — no leak, no poisoned answers
    let dns: Vec<String> = n.wg_dns.split(',').map(|x| x.trim().to_string()).filter(|x| x.parse::<std::net::IpAddr>().is_ok()).collect();
    if !dns.is_empty() { p["remote-dns-resolve"] = json!(true); p["dns"] = json!(dns); }
    let mut o = Map::new();
    for (k, v) in &n.awg {
        let (k, v) = (k.to_lowercase(), v.trim());
        if v.is_empty() { continue; }
        let numeric = matches!(k.as_str(), "jc" | "jmin" | "jmax" | "s1" | "s2" | "s3" | "s4" | "itime");
        let val = if numeric { match v.parse::<i64>() { Ok(x) => json!(x), Err(_) => continue } } else { json!(v) };
        o.insert(k, val);
    }
    p["amnezia-wg-option"] = Value::Object(o);
    p
}

/// A whole mihomo config: one SOCKS port on 127.0.0.1, everything to the tunnel. In TUN mode `iface` keeps
/// mihomo's own packets on the physical adapter instead of looping back into Xray's TUN.
pub fn config(n: &ProxyNode, server_ip: &str, socks_port: u16, iface: Option<&str>) -> Value {
    let mut c = json!({
        "socks-port": socks_port, "bind-address": "127.0.0.1", "allow-lan": false, "mode": "rule", "log-level": "warning",
        "ipv6": true, "geo-auto-update": false, "profile": { "store-selected": false, "store-fake-ip": false },
        "proxies": [proxy(n, server_ip)], "rules": ["MATCH,awg"],
    });
    if let Some(i) = iface { c["interface-name"] = json!(i); }
    c
}

fn free_port() -> anyhow::Result<u16> { Ok(std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port()) }

/// Starts the tunnel; returns the local SOCKS port. `log` receives mihomo's output lines.
pub fn start(n: &ProxyNode, iface: Option<&str>, log: impl Fn(char, String) + Send + Sync + Clone + 'static) -> anyhow::Result<u16> {
    stop();
    // resolved here, before any TUN exists, so the name never has to go through the tunnel it opens
    let server_ip = match n.address.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
        Ok(ip) => ip.to_string(),
        Err(_) => std::net::ToSocketAddrs::to_socket_addrs(&(n.address.as_str(), n.port))?.next()
            .ok_or_else(|| anyhow::anyhow!("couldn't resolve {}", n.address))?.ip().to_string(),
    };
    let port = free_port()?;
    let dir = home().join("mihomo");
    std::fs::create_dir_all(&dir)?;
    let cfg = dir.join("config.yaml"); // JSON is valid YAML
    std::fs::write(&cfg, serde_json::to_string_pretty(&config(n, &server_ip, port, iface))?)?;
    let test = Command::new(exe()).arg("-d").arg(&dir).arg("-f").arg(&cfg).arg("-t").no_window().output()?;
    if !test.status.success() {
        let t = String::from_utf8_lossy(&test.stdout).to_string() + &String::from_utf8_lossy(&test.stderr);
        anyhow::bail!("mihomo: {}", t.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("the config was rejected"));
    }
    let mut child = Command::new(exe()).arg("-d").arg(&dir).arg("-f").arg(&cfg).no_window()
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let _ = std::fs::write(pid_file(), child.id().to_string());
    for pipe in [child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>), child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>)].into_iter().flatten() {
        let log = log.clone();
        std::thread::spawn(move || for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            // time="…" level=warning msg="…"
            let lvl = if line.contains("level=error") || line.contains("level=fatal") { 'E' } else if line.contains("level=warning") { 'W' } else { 'I' };
            let msg = line.split_once("msg=").map(|(_, m)| m.trim_matches('"').to_string()).unwrap_or(line);
            log(lvl, format!("mihomo: {msg}"));
        });
    }
    *CHILD.lock().unwrap() = Some(child);
    // up once the SOCKS port answers (or failed if the process is gone)
    for _ in 0..50 {
        if let Some(code) = CHILD.lock().unwrap().as_mut().and_then(|c| c.try_wait().ok().flatten()) {
            stop();
            anyhow::bail!("mihomo exited with code {}", code.code().unwrap_or(-1));
        }
        if std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(200)).is_ok() { return Ok(port); }
        std::thread::sleep(Duration::from_millis(100));
    }
    stop();
    anyhow::bail!("mihomo didn't open its port")
}

pub fn running() -> bool { CHILD.lock().unwrap().is_some() }

/// True once when the tunnel process died on its own.
pub fn died() -> bool {
    let mut g = CHILD.lock().unwrap();
    if g.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(Some(_)))) { *g = None; let _ = std::fs::remove_file(pid_file()); return true; }
    false
}

pub fn stop() {
    if let Some(mut c) = CHILD.lock().unwrap().take() { let _ = c.kill(); let _ = c.wait(); }
    let _ = std::fs::remove_file(pid_file());
}

/// A tunnel left behind by a crash (only our own mihomo with that pid).
pub fn kill_orphan() {
    let Ok(pid) = std::fs::read_to_string(pid_file()) else { return };
    let pid = pid.trim();
    #[cfg(windows)]
    let _ = Command::new("taskkill").args(["/F", "/FI", &format!("PID eq {pid}"), "/FI", "IMAGENAME eq mihomo.exe"]).no_window().output();
    #[cfg(unix)]
    if let Ok(n) = pid.parse::<i32>() {
        if std::fs::read_to_string(format!("/proc/{n}/comm")).unwrap_or_default().trim() == "mihomo" { unsafe { libc::kill(n, libc::SIGKILL); } }
    }
    let _ = std::fs::remove_file(pid_file());
}
