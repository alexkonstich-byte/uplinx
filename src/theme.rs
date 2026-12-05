//! Material You colours: seed from the system accent (Windows, GNOME, KDE) (or the user's colour), scheme by material-colors.

use crate::model::AppSettings;
use crate::Theme;
#[allow(unused_imports)]
use material_colors::{color::Rgb, theme::ThemeBuilder};
use slint::{Color, ComponentHandle};

#[cfg(windows)]
fn accent() -> Option<u32> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Microsoft\\Windows\\DWM").ok()?;
    let abgr: u32 = k.get_value("AccentColor").ok()?;
    let (r, g, b) = (abgr & 0xFF, (abgr >> 8) & 0xFF, (abgr >> 16) & 0xFF);
    Some((r << 16) | (g << 8) | b)
}

#[cfg(windows)]
pub fn system_dark() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").ok()
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme").ok())
        .map(|v| v == 0)
        .unwrap_or(true)
}


#[cfg(not(windows))]
fn read(cmd: &str, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new(cmd).args(args).output().ok()?;
    let v = String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string();
    (o.status.success() && !v.is_empty()).then_some(v)
}

/// GNOME 47+ named accent, or KDE's "r,g,b".
#[cfg(not(windows))]
fn accent() -> Option<u32> {
    if let Some(name) = read("gsettings", &["get", "org.gnome.desktop.interface", "accent-color"]) {
        let rgb = match name.as_str() {
            "blue" => 0x3584e4, "teal" => 0x2190a4, "green" => 0x3a944a, "yellow" => 0xc88800, "orange" => 0xed5b00,
            "red" => 0xe62d42, "pink" => 0xd56199, "purple" => 0x9141ac, "slate" => 0x6f8396, _ => 0,
        };
        if rgb != 0 { return Some(rgb); }
    }
    for tool in ["kreadconfig6", "kreadconfig5"] {
        if let Some(v) = read(tool, &["--file", "kdeglobals", "--group", "General", "--key", "AccentColor"]) {
            let p: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if p.len() >= 3 { return Some((p[0] << 16) | (p[1] << 8) | p[2]); }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn system_dark() -> bool {
    if let Some(v) = read("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"]) {
        if v == "prefer-dark" { return true; }
        if v == "prefer-light" { return false; }
    }
    for tool in ["kreadconfig6", "kreadconfig5"] {
        if let Some(v) = read(tool, &["--file", "kdeglobals", "--group", "General", "--key", "ColorScheme"]) { return v.to_lowercase().contains("dark"); }
    }
    if let Some(v) = read("gsettings", &["get", "org.gnome.desktop.interface", "gtk-theme"]) { return v.to_lowercase().contains("dark"); }
    true
}

fn c(rgb: Rgb) -> Color { Color::from_rgb_u8(rgb.red, rgb.green, rgb.blue) }

pub fn is_dark(s: &AppSettings) -> bool { match s.theme_mode.as_str() { "LIGHT" => false, "DARK" => true, _ => system_dark() } }

pub fn apply(w: &crate::AppWindow, mini: &crate::MiniWindow, s: &AppSettings) {
    let seed = if s.color_source == "WINDOWS_ACCENT" { accent() } else { None }.unwrap_or((s.seed_color as u32) & 0xFFFFFF);
    let dark = is_dark(s);
    let theme = ThemeBuilder::with_source(Rgb::from_u32(seed)).build();
    let sc = if dark { &theme.schemes.dark } else { &theme.schemes.light };
    macro_rules! paint { ($app:expr) => {{ let app = $app;
    let t = app.global::<Theme>();
    t.set_dark(dark);
    t.set_primary(c(sc.primary));
    t.set_on_primary(c(sc.on_primary));
    t.set_primary_container(c(sc.primary_container));
    t.set_on_primary_container(c(sc.on_primary_container));
    t.set_secondary(c(sc.secondary));
    t.set_secondary_container(c(sc.secondary_container));
    t.set_on_secondary_container(c(sc.on_secondary_container));
    t.set_tertiary(c(sc.tertiary));
    t.set_tertiary_container(c(sc.tertiary_container));
    t.set_on_tertiary_container(c(sc.on_tertiary_container));
    t.set_surface(c(sc.surface));
    t.set_surface_container_low(c(sc.surface_container_low));
    t.set_surface_container(c(sc.surface_container));
    t.set_surface_container_high(c(sc.surface_container_high));
    t.set_surface_container_highest(c(sc.surface_container_highest));
    t.set_on_surface(c(sc.on_surface));
    t.set_on_surface_variant(c(sc.on_surface_variant));
    t.set_outline(c(sc.outline));
    t.set_outline_variant(c(sc.outline_variant));
    t.set_error(c(sc.error));
    t.set_error_container(c(sc.error_container));
    t.set_on_error_container(c(sc.on_error_container));
    t.set_inverse_surface(c(sc.inverse_surface));
    t.set_inverse_on_surface(c(sc.inverse_on_surface));
    if dark { t.set_good(Color::from_rgb_u8(0x4f, 0xd1, 0x8b)); t.set_warn(Color::from_rgb_u8(0xf2, 0xb8, 0x4b)); }
    else { t.set_good(Color::from_rgb_u8(0x1b, 0x8a, 0x4c)); t.set_warn(Color::from_rgb_u8(0xa8, 0x6a, 0x00)); }
    }}; }
    paint!(w);
    paint!(mini);
}
