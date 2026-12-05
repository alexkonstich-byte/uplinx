//! Updates from GitHub Releases, applied in place: the new program file is downloaded next to the running one,
//! checked against the release's SHA256SUMS, swapped in, and Uplinx restarts. Nothing is uninstalled, no
//! installer window, settings/shortcuts/pins stay. An Arch package install is upgraded through pacman instead,
//! so the package database stays right. Releases without a bare program file fall back to the MSI.

use super::NoWindow;
use crate::state::home;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const REPO: &str = "alexkonstich-byte/uplinx";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub version: String, pub notes: String, pub url: String,
    /// The bare program for this system (Uplinx-x.y.z-win64.exe / uplinx-x.y.z-linux-x86_64).
    pub exe: Option<String>,
    pub msi: Option<String>,
    /// Arch Linux package.
    pub pkg: Option<String>,
    pub sums: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum How { Swap { new: PathBuf, target: PathBuf }, Pacman(PathBuf), Msi(PathBuf) }

#[derive(Clone, Debug, PartialEq)]
pub struct Prepared { pub version: String, pub how: How }

fn parts(v: &str) -> Vec<u64> { v.trim_start_matches('v').split(['.', '-']).filter_map(|x| x.parse().ok()).collect() }

pub fn newer(a: &str, b: &str) -> bool {
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q { return p > q; }
    }
    false
}

/// The running program, unless it is a development build (never replace those).
fn current_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let s = exe.to_string_lossy().replace('\\', "/");
    if s.contains("/target/debug/") || s.contains("/target/release/") || std::env::var_os("UPLINX_HOME").is_some() { return None; }
    #[cfg(windows)]
    let exe = PathBuf::from(exe.to_string_lossy().trim_start_matches(r"\\?\"));
    Some(exe)
}

fn pacman_installed(exe: &Path) -> bool { cfg!(target_os = "linux") && exe.starts_with("/usr/") && Path::new("/usr/bin/pacman").exists() }

fn sibling(p: &Path, suffix: &str) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(suffix);
    p.with_file_name(n)
}

/// Removes what an earlier update left behind (the replaced program, an unused download).
pub fn cleanup() {
    if let Some(exe) = current_exe() {
        for s in [".old", ".new"] { let _ = std::fs::remove_file(sibling(&exe, s)); }
    }
}

fn agent() -> ureq::Agent { ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(15))).timeout_global(Some(Duration::from_secs(900))).build().into() }

fn api(path: &str) -> anyhow::Result<Value> {
    let r = agent().get(&format!("https://api.github.com/repos/{REPO}/{path}"))
        .header("Accept", "application/vnd.github+json").header("User-Agent", "Uplinx-updater").call()?;
    Ok(serde_json::from_str(&r.into_body().read_to_string()?)?)
}

pub(crate) fn info(o: &Value) -> UpdateInfo {
    let assets: Vec<&Value> = o["assets"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let asset = |f: &dyn Fn(&str) -> bool| assets.iter().find(|a| f(a["name"].as_str().unwrap_or(""))).and_then(|a| a["browser_download_url"].as_str()).map(str::to_string);
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" };
    UpdateInfo {
        version: o["tag_name"].as_str().unwrap_or("").trim_start_matches('v').into(),
        notes: o["body"].as_str().unwrap_or("").into(),
        url: o["html_url"].as_str().unwrap_or("").into(),
        exe: if cfg!(windows) { asset(&|n| n.ends_with("-win64.exe")) } else { asset(&|n| n.ends_with(&format!("-linux-{arch}"))) },
        msi: asset(&|n| n.ends_with(".msi")),
        pkg: asset(&|n| n.ends_with(&format!("-{arch}.pkg.tar.zst"))),
        sums: asset(&|n| n == "SHA256SUMS.txt"),
    }
}

impl UpdateInfo {
    /// Can this copy update itself from the release, or only send the user to the page?
    pub fn installable(&self) -> bool {
        let Some(exe) = current_exe() else { return false };
        if pacman_installed(&exe) { return self.pkg.is_some(); }
        self.exe.is_some() || (cfg!(windows) && self.msi.is_some())
    }
}

pub fn check() -> anyhow::Result<Option<UpdateInfo>> {
    let u = info(&api("releases/latest")?);
    Ok(Some(u).filter(|u| newer(&u.version, VERSION)))
}

pub fn notes_for(version: &str) -> Option<UpdateInfo> { api(&format!("releases/tags/v{version}")).ok().map(|o| info(&o)) }

/// Downloads `url` into `target`, returning its SHA-256.
fn download(url: &str, target: &Path, progress: &dyn Fn(f32)) -> anyhow::Result<String> {
    let r = agent().get(url).header("User-Agent", "Uplinx-updater").call()?;
    let total: u64 = r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = r.into_body();
    let mut rd = body.with_config().limit(u64::MAX).reader();
    let mut f = std::fs::File::create(target)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let n = rd.read(&mut buf)?;
        if n == 0 { break; }
        std::io::Write::write_all(&mut f, &buf[..n])?;
        hash.update(&buf[..n]);
        done += n as u64;
        if total > 0 { progress(done as f32 / total as f32); }
    }
    std::io::Write::flush(&mut f)?;
    anyhow::ensure!(total == 0 || done == total, "download interrupted");
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The checksum the release lists for `url`'s file.
fn expected_sum(u: &UpdateInfo, url: &str) -> anyhow::Result<Option<String>> {
    let Some(sums) = &u.sums else { return Ok(None) };
    let text = agent().get(sums).header("User-Agent", "Uplinx-updater").call()?.into_body().read_to_string()?;
    Ok(sum_for(&text, url.rsplit('/').next().unwrap_or("")))
}

/// The hash `sha256sum` printed for `name` ("<hash>  <name>" or "<hash> *<name>").
pub(crate) fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, f)| f.trim().trim_start_matches('*') == name).map(|(h, _)| h.trim().to_lowercase())
}

fn fetch(u: &UpdateInfo, url: &str, target: &Path, progress: &dyn Fn(f32)) -> anyhow::Result<()> {
    let want = expected_sum(u, url)?;
    let got = download(url, target, progress)?;
    if let Some(w) = want {
        if w != got { let _ = std::fs::remove_file(target); anyhow::bail!(crate::t!("The downloaded update is damaged (checksum mismatch)")); }
    }
    Ok(())
}

/// Downloads and checks the update. Nothing is changed yet.
pub fn prepare(u: &UpdateInfo, progress: &dyn Fn(f32)) -> anyhow::Result<Prepared> {
    let exe = current_exe().ok_or_else(|| anyhow::anyhow!(crate::t!("This copy of Uplinx can't update itself")))?;
    let how = if pacman_installed(&exe) {
        let url = u.pkg.as_ref().ok_or_else(|| anyhow::anyhow!(crate::t!("The release has no package for this system")))?;
        let dir = home().join("update");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let pkg = dir.join(url.rsplit('/').next().unwrap_or("uplinx.pkg.tar.zst"));
        fetch(u, url, &pkg, progress)?;
        How::Pacman(pkg)
    } else if let Some(url) = &u.exe {
        let new = sibling(&exe, ".new");
        fetch(u, url, &new, progress)?;
        super::make_executable(&new)?;
        How::Swap { new, target: exe }
    } else {
        let url = u.msi.as_ref().filter(|_| cfg!(windows)).ok_or_else(|| anyhow::anyhow!(crate::t!("The release has no installer")))?;
        let dir = home().join("update");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let msi = dir.join(format!("Uplinx-{}.msi", u.version));
        fetch(u, url, &msi, progress)?;
        How::Msi(msi)
    };
    Ok(Prepared { version: u.version.clone(), how })
}

/// Puts the new program in place of the running one. Renaming a running program is allowed on Windows and
/// Linux; on failure the old file is put back.
pub(crate) fn swap(new: &Path, target: &Path) -> anyhow::Result<()> {
    let old = sibling(target, ".old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(target, &old)?;
    if let Err(e) = std::fs::rename(new, target) {
        let _ = std::fs::rename(&old, target);
        return Err(e.into());
    }
    Ok(())
}

fn restart(exe: &Path) -> anyhow::Result<()> {
    Command::new(exe).args(["--wait-pid", &std::process::id().to_string()]).no_window().spawn()?;
    Ok(())
}

/// Applies the update and starts the new version; the caller exits right after.
pub fn apply(p: &Prepared) -> anyhow::Result<()> {
    match &p.how {
        How::Swap { new, target } => {
            let r = swap(new, target);
            restart(target)?; // the new version, or the old one again if the swap failed
            r
        }
        How::Pacman(pkg) => {
            // pacman replaces /usr/bin/uplinx under the running copy; polkit asks for the password
            let ok = Command::new("pkexec").args(["pacman", "-U", "--noconfirm"]).arg(pkg).status().is_ok_and(|s| s.success());
            restart(&std::env::current_exe()?)?;
            anyhow::ensure!(ok, "pacman -U failed");
            Ok(())
        }
        How::Msi(msi) => {
            let script = msi.with_file_name("apply.ps1");
            let exe = current_exe().unwrap_or_default();
            std::fs::write(&script, [
                "$ErrorActionPreference = 'SilentlyContinue'".to_string(),
                format!("Wait-Process -Id {} -Timeout 120", std::process::id()),
                format!("Start-Process msiexec.exe -ArgumentList '/i', '\"{}\"', '/passive', '/norestart', 'UPLINX_NOLAUNCH=1' -Wait", msi.display()),
                format!("Start-Process \"{}\"", exe.display()),
            ].join("\r\n"))?;
            Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File", &script.to_string_lossy()])
                .no_window().spawn()?;
            Ok(())
        }
    }
}
