//! Linux counterparts of win.rs: tray (StatusNotifierItem), notifications, autostart, deep links,
//! TUN permission, file dialogs, single instance. Same function names, so the rest of the app doesn't care.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

pub use crate::instance::{listen_instances, single_instance};

pub fn exe() -> String { std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default() }

fn sandboxed() -> bool { std::env::var_os("UPLINX_HOME").is_some() }
fn home_dir() -> PathBuf { std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/tmp")) }
fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var(var).ok().filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home_dir().join(fallback))
}
fn has(tool: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(tool).is_file()))
}

// ------------------------------------------------------------------ TUN permission

/// The cores that would open the TUN device.
fn cores() -> Vec<PathBuf> {
    [crate::core::xray_exe(), crate::core::singbox::exe()].into_iter().filter(|p| p.exists()).collect()
}

fn has_net_admin(p: &Path) -> bool {
    // a file capability set is stored in the security.capability attribute; we only ever set cap_net_admin there
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()) else { return false };
    let name = c"security.capability";
    unsafe { libc::getxattr(c.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0) > 0 }
}

/// On Linux "administrator" means the cores may create the TUN device: running as root, or the cores carry
/// cap_net_admin. With no core downloaded yet this is true: the connect flow asks after the download.
pub fn is_admin() -> bool {
    if unsafe { libc::geteuid() } == 0 { return true; }
    cores().iter().all(|p| has_net_admin(p))
}

/// Lets the cores open the TUN device (one password prompt through polkit). True when granted.
pub fn grant_tun() -> bool {
    let files = cores();
    if files.is_empty() { return false; }
    let mut c = Command::new("pkexec");
    c.arg("setcap");
    for f in &files { c.arg("cap_net_admin,cap_net_raw,cap_net_bind_service+ep").arg(f); }
    c.status().is_ok_and(|s| s.success()) && is_admin()
}

// ------------------------------------------------------------------ shell bits

pub fn open_url(url: &str) { let _ = Command::new("xdg-open").arg(url).spawn(); }

pub fn trim_memory() {}

fn autostart_file() -> PathBuf { xdg("XDG_CONFIG_HOME", ".config").join("autostart").join("uplinx.desktop") }

pub fn autostart() -> bool { autostart_file().exists() }

pub fn set_autostart(on: bool) {
    if sandboxed() { return; }
    let f = autostart_file();
    if on {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=Uplinx\nExec=\"{}\" --minimized\nIcon=uplinx\nX-GNOME-Autostart-enabled=true\n", exe()));
    } else { let _ = std::fs::remove_file(f); }
}

/// uplinx:// links: the package's .desktop file declares the scheme; a copy run from elsewhere registers itself.
pub fn register_integration() {
    if sandboxed() || exe().starts_with("/usr/") { return; }
    let dir = xdg("XDG_DATA_HOME", ".local/share").join("applications");
    let _ = std::fs::create_dir_all(&dir);
    let f = dir.join("uplinx-local.desktop");
    let text = format!("[Desktop Entry]\nType=Application\nName=Uplinx\nExec=\"{}\" %u\nIcon=uplinx\nCategories=Network;\nMimeType=x-scheme-handler/uplinx;\nNoDisplay=true\n", exe());
    if std::fs::read_to_string(&f).ok().as_deref() != Some(text.as_str()) {
        let _ = std::fs::write(&f, text);
        let _ = Command::new("xdg-mime").args(["default", "uplinx-local.desktop", "x-scheme-handler/uplinx"]).output();
    }
}

/// Closes the Uplinx process that holds the instance port (only an uplinx, never anything else).
pub fn close_listener(port: u16) {
    // /proc/net/tcp lists the socket inode; find the process that owns it
    let Ok(t) = std::fs::read_to_string("/proc/net/tcp") else { return };
    let local = format!("0100007F:{port:04X}");
    let Some(inode) = t.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>())
        .find(|c| c.len() > 9 && c[1] == local && c[3] == "0A").map(|c| c[9].to_string()) else { return };
    let target = format!("socket:[{inode}]");
    let me = std::process::id();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        if pid == me { continue; }
        let comm = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default();
        if comm.trim() != "uplinx" { continue; }
        let owns = std::fs::read_dir(e.path().join("fd")).into_iter().flatten().flatten()
            .any(|fd| std::fs::read_link(fd.path()).is_ok_and(|l| l.to_string_lossy() == target));
        if owns { unsafe { libc::kill(pid as i32, libc::SIGKILL); } }
    }
}

// ------------------------------------------------------------------ tray

#[derive(Clone, Debug)]
pub enum TrayEvent { Show, Toggle, Quit, Fastest, Select(String), ConnectMode(&'static str), RoutingMode(&'static str) }

/// What the tray menu shows; refreshed on every tick.
#[derive(Clone, Default)]
pub struct TrayMenu {
    pub connected: bool,
    pub servers: Vec<(String, String, bool)>, // id, name, selected
    pub connect_mode: String,
    pub routing_mode: String,
    pub labels: Vec<String>, // show, connect/disconnect, fastest, servers, mode, system proxy, TUN, by rules, global, direct, quit
}

thread_local! {
    static TRAY: RefCell<Option<UiTray>> = const { RefCell::new(None) };
}
struct UiTray { cb: Box<dyn Fn(TrayEvent)>, menu: Box<dyn Fn() -> TrayMenu>, handle: ksni::Handle<SniTray>, last: Option<(String, Vec<(String, String, bool)>, String, String, Vec<String>)> }

static AVAILABLE: Mutex<bool> = Mutex::new(false);

struct SniTray { tip: String, menu: TrayMenu, icon: Arc<Vec<ksni::Icon>> }

/// Runs on the tray's D-Bus thread: hand the event to the UI thread.
fn fire(e: TrayEvent) {
    let _ = slint::invoke_from_event_loop(move || {
        let cb = TRAY.with(|t| t.borrow().as_ref().map(|t| &*t.cb as *const dyn Fn(TrayEvent)));
        if let Some(cb) = cb { unsafe { (*cb)(e) } }
    });
}

impl ksni::Tray for SniTray {
    fn id(&self) -> String { "uplinx".into() }
    fn title(&self) -> String { "Uplinx".into() }
    fn icon_name(&self) -> String { "uplinx".into() }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> { (*self.icon).clone() }
    fn tool_tip(&self) -> ksni::ToolTip { ksni::ToolTip { title: self.tip.clone(), ..Default::default() } }
    fn activate(&mut self, _x: i32, _y: i32) { fire(TrayEvent::Show); }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let m = &self.menu;
        // dbusmenu reads "_" as a mnemonic marker: double it to show it
        let l = |i: usize| m.labels.get(i).cloned().unwrap_or_default().replace('_', "__");
        let mut servers: Vec<ksni::MenuItem<Self>> = m.servers.iter().map(|(id, name, sel)| {
            let id = id.clone();
            CheckmarkItem { label: name.replace('\t', "  ").replace('_', "__"), checked: *sel, activate: Box::new(move |_: &mut Self| fire(TrayEvent::Select(id.clone()))), ..Default::default() }.into()
        }).collect();
        if servers.is_empty() { servers.push(StandardItem { label: "—".into(), enabled: false, ..Default::default() }.into()); }
        let check = |label: String, on: bool, e: TrayEvent| -> ksni::MenuItem<Self> {
            CheckmarkItem { label, checked: on, activate: Box::new(move |_: &mut Self| fire(e.clone())), ..Default::default() }.into()
        };
        vec![
            StandardItem { label: l(0), activate: Box::new(|_: &mut Self| fire(TrayEvent::Show)), ..Default::default() }.into(),
            MenuItem::Separator,
            StandardItem { label: l(1), activate: Box::new(|_: &mut Self| fire(TrayEvent::Toggle)), ..Default::default() }.into(),
            StandardItem { label: l(2), activate: Box::new(|_: &mut Self| fire(TrayEvent::Fastest)), ..Default::default() }.into(),
            SubMenu { label: l(3), submenu: servers, ..Default::default() }.into(),
            SubMenu { label: l(4), submenu: vec![
                check(l(5), m.connect_mode != "TUN", TrayEvent::ConnectMode("SYSTEM_PROXY")),
                check(l(6), m.connect_mode == "TUN", TrayEvent::ConnectMode("TUN")),
                MenuItem::Separator,
                check(l(7), m.routing_mode == "RULE", TrayEvent::RoutingMode("RULE")),
                check(l(8), m.routing_mode == "GLOBAL", TrayEvent::RoutingMode("GLOBAL")),
                check(l(9), m.routing_mode == "DIRECT", TrayEvent::RoutingMode("DIRECT")),
            ], ..Default::default() }.into(),
            MenuItem::Separator,
            StandardItem { label: l(10), activate: Box::new(|_: &mut Self| fire(TrayEvent::Quit)), ..Default::default() }.into(),
        ]
    }
    fn watcher_online(&self) { *AVAILABLE.lock().unwrap() = true; }
    fn watcher_offine(&self) -> bool { *AVAILABLE.lock().unwrap() = false; true }
}

/// The app icon as ARGB32 (network byte order) for the tray.
fn icon() -> Vec<ksni::Icon> {
    let Ok(img) = image::load_from_memory(include_bytes!("../assets/uplinx-512.png")) else { return vec![] };
    [32u32, 64].iter().map(|&s| {
        let rgba = img.resize(s, s, image::imageops::FilterType::Lanczos3).to_rgba8();
        let data = rgba.pixels().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
        ksni::Icon { width: s as i32, height: s as i32, data }
    }).collect()
}

pub fn tray_create(tooltip: &str, menu: impl Fn() -> TrayMenu + 'static, cb: impl Fn(TrayEvent) + 'static) {
    let t = SniTray { tip: tooltip.into(), menu: menu(), icon: Arc::new(icon()) };
    let service = ksni::TrayService::new(t);
    let handle = service.handle();
    service.spawn();
    TRAY.with(|x| *x.borrow_mut() = Some(UiTray { cb: Box::new(cb), menu: Box::new(menu), handle, last: None }));
}

/// Is there a tray to hide into? Without one (plain GNOME) closing the window must not make Uplinx vanish.
pub fn tray_available() -> bool { *AVAILABLE.lock().unwrap() }

pub fn tray_update(tooltip: &str) {
    TRAY.with(|t| {
        let mut t = t.borrow_mut();
        let Some(t) = t.as_mut() else { return };
        let m = (t.menu)();
        let key = (tooltip.to_string(), m.servers.clone(), m.connect_mode.clone(), m.routing_mode.clone(), m.labels.clone());
        if t.last.as_ref() == Some(&key) { return; }
        t.last = Some(key);
        let tip = tooltip.to_string();
        t.handle.update(move |x| { x.tip = tip; x.menu = m; });
    });
}

pub fn notify(title: &str, text: &str, error: bool) {
    let _ = Command::new("notify-send").args(["-a", "Uplinx", "-i", "uplinx", "-u", if error { "critical" } else { "normal" }, title, text]).spawn();
}

pub fn tray_remove() {
    TRAY.with(|t| if let Some(t) = t.borrow_mut().take() { t.handle.shutdown(); });
}

// ------------------------------------------------------------------ clipboard, processes, dialogs

pub fn clipboard_text() -> Option<String> { arboard::Clipboard::new().ok()?.get_text().ok() }
pub fn set_clipboard(text: &str) {
    // X11/Wayland clipboards belong to a living owner: keep one around so the text stays after we return
    static KEEP: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut k = KEEP.lock().unwrap();
    if k.is_none() { *k = arboard::Clipboard::new().ok(); }
    if let Some(c) = k.as_mut() { let _ = c.set_text(text.to_string()); }
}

/// (name, executable path) of the user's running programs, for per-app routing.
pub fn running_programs() -> Vec<(String, String)> {
    let uid = unsafe { libc::getuid() };
    let mut out: Vec<(String, String)> = vec![];
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().parse::<u32>().is_err() { continue; }
        let Ok(meta) = std::fs::metadata(e.path()) else { continue };
        if std::os::unix::fs::MetadataExt::uid(&meta) != uid { continue; }
        let Ok(path) = std::fs::read_link(e.path().join("exe")) else { continue };
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.is_empty() || name == "uplinx" { continue; }
        if !out.iter().any(|(n, _)| *n == name) { out.push((name, path.to_string_lossy().to_string())); }
    }
    out.sort_by_key(|x| x.0.to_lowercase());
    out
}

pub fn running_processes() -> Vec<String> { running_programs().into_iter().map(|x| x.0).collect() }

/// No icons for ELF files.
pub fn file_icon(_path: &str) -> Option<(Vec<u8>, u32)> { None }

fn dialog(zenity: &[&str], kdialog: &[&str]) -> Option<String> {
    let kde = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase().contains("KDE");
    let order: [(&str, &[&str]); 2] = if kde { [("kdialog", kdialog), ("zenity", zenity)] } else { [("zenity", zenity), ("kdialog", kdialog)] };
    for (tool, args) in order {
        if !has(tool) { continue; }
        let o = Command::new(tool).args(args).output().ok()?;
        let v = String::from_utf8_lossy(&o.stdout).trim_end_matches('\n').to_string();
        return (o.status.success() && !v.is_empty()).then_some(v);
    }
    None
}

pub fn open_files(title: &str) -> Vec<PathBuf> {
    let home = home_dir().to_string_lossy().to_string();
    dialog(&["--file-selection", "--multiple", "--separator=\n", "--title", title,
             "--file-filter=Configs, QR | *.txt *.conf *.json *.jsonc *.yaml *.yml *.png *.jpg *.jpeg *.bmp *.webp", "--file-filter=All files | *"],
           &["--getopenfilename", &home, "*.txt *.conf *.json *.jsonc *.yaml *.yml *.png *.jpg *.jpeg *.bmp *.webp|Configs, QR\n*|All files", "--multiple", "--separate-output", "--title", title])
        .map(|v| v.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
}

pub fn save_file(title: &str, default_name: &str) -> Option<PathBuf> {
    let start = home_dir().join(default_name).to_string_lossy().to_string();
    dialog(&["--file-selection", "--save", "--confirm-overwrite", "--title", title, &format!("--filename={start}")],
           &["--getsavefilename", &start, "*.txt|Text", "--title", title]).map(PathBuf::from)
}

/// Window positions can't be checked against monitors here (and Wayland ignores them): accept any.
pub fn virtual_screen() -> (i32, i32, i32, i32) { (-16384, -16384, 32768, 32768) }

// ------------------------------------------------------------------ time, network, processes

pub fn utc_offset_secs() -> i64 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() { 0 } else { tm.tm_gmtoff }
    }
}

/// Blocks until the default route changes (checked every few seconds).
pub fn wait_net_change() {
    let read = || std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let start = read();
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if read() != start { return; }
    }
}

/// Waits (at most `secs`) for a process to exit.
pub fn wait_pid(pid: u32, secs: u32) {
    let t0 = std::time::Instant::now();
    while Path::new(&format!("/proc/{pid}")).exists() && t0.elapsed().as_secs() < secs as u64 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
