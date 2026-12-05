//! The Wintun driver for TUN mode, and cleanup of a tunnel Uplinx before 2.5 started through the official
//! AmneziaWG service (AmneziaWG itself now runs through mihomo, see `mihomo.rs`).

use crate::core::NoWindow;
use crate::state::{core_dir, home};
use std::path::PathBuf;
use std::process::Command;

const TUNNEL: &str = "UplinxAWG";

fn awg_dir() -> PathBuf { PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into())).join("AmneziaWG") }
fn installed() -> bool { cfg!(windows) && awg_dir().join("amneziawg.exe").exists() }
fn marker() -> PathBuf { home().join("awg.active") }
fn active() -> bool { marker().exists() }

fn cmd(args: &[&str]) -> (i32, String) {
    match Command::new(awg_dir().join("amneziawg.exe")).args(args).no_window().output() {
        Ok(o) => (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)),
        Err(e) => (-1, e.to_string()),
    }
}

/// Takes the tunnel down (also one left over from a crash). Safe to call any time.
pub fn stop() {
    if !active() { return; }
    if installed() { cmd(&["/uninstalltunnelservice", TUNNEL]); }
    let _ = std::fs::remove_file(marker());
}

pub fn wintun_dll() -> PathBuf { core_dir().join("wintun.dll") }

/// Windows needs the Wintun driver for TUN; Linux has TUN in the kernel.
pub fn ensure_wintun() -> anyhow::Result<()> {
    if !cfg!(windows) || wintun_dll().exists() { return Ok(()); }
    let data = super::http_agent().get("https://www.wintun.net/builds/wintun-0.14.1.zip").call()?.into_body().with_config().limit(64 << 20).read_to_vec()?;
    let mut ar = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" };
    let mut f = ar.by_name(&format!("wintun/bin/{arch}/wintun.dll"))?;
    let mut out = vec![];
    std::io::Read::read_to_end(&mut f, &mut out)?;
    std::fs::write(wintun_dll(), out)?;
    Ok(())
}
