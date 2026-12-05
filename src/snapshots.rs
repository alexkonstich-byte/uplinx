//! Renders every screen and state of the UI to PNG files without a display (Slint's software renderer),
//! so layouts can be checked in all states and both languages.
//! Run: `UPLINX_HOME=<sandbox> UPLINX_SNAPSHOT_DIR=<out> cargo test snapshots -- --ignored --nocapture`

use crate::{AppWindow, Logic, MiniWindow, Nav, Ui, WidgetItem};
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! { static WINDOWS: RefCell<Vec<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(Vec::new()) }; }

/// Every window gets its own buffer; the first one made is the main window.
struct Offscreen;
impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WINDOWS.with(|v| v.borrow_mut().push(w.clone()));
        Ok(w)
    }
}

fn ss(s: &str) -> SharedString { s.into() }
fn floats(v: &[f32]) -> ModelRc<f32> { ModelRc::new(VecModel::from(v.to_vec())) }

struct Shot { win: Rc<MinimalSoftwareWindow>, dir: std::path::PathBuf }
impl Shot {
    fn size(&self, w: u32, h: u32) { self.win.set_size(slint::PhysicalSize::new(w, h)); }
    fn save(&self, name: &str) {
        // let one-shot animations finish (they are instant with motion off, but timers still need a tick)
        for _ in 0..3 { slint::platform::update_timers_and_animations(); std::thread::sleep(std::time::Duration::from_millis(20)); }
        let size = self.win.size();
        let (w, h) = (size.width as usize, size.height as usize);
        let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
        self.win.request_redraw();
        self.win.draw_if_needed(|r| { r.render(&mut buf, w); });
        let mut img = image::RgbaImage::new(w as u32, h as u32);
        for (i, p) in buf.iter().enumerate() {
            let a = p.alpha.max(1) as u32;
            let un = |c: u8| ((c as u32 * 255 + a / 2) / a).min(255) as u8;
            img.put_pixel((i % w) as u32, (i / w) as u32, image::Rgba([un(p.red), un(p.green), un(p.blue), 255]));
        }
        img.save(self.dir.join(format!("{name}.png"))).unwrap();
        println!("saved {name}");
    }
}

#[test]
#[ignore]
fn snapshots() {
    let dir = std::path::PathBuf::from(std::env::var("UPLINX_SNAPSHOT_DIR").expect("UPLINX_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(std::env::var("UPLINX_HOME").is_ok(), "set UPLINX_HOME to a sandbox, never the real data");
    slint::platform::set_platform(Box::new(Offscreen)).unwrap();

    let app = crate::app::App::new();
    let w = AppWindow::new().unwrap();
    let mini = MiniWindow::new().unwrap();
    let st = app.snapshot();
    crate::theme::apply(&w, &mini, &st.settings);
    w.global::<Ui>().set_app_version(crate::core::update::VERSION.into());
    let mut view = crate::view::View::default();
    view.refresh(&w, &app);
    w.show().unwrap();
    let main_window = WINDOWS.with(|v| v.borrow().first().cloned()).expect("no window");
    let shot = Shot { win: main_window, dir };
    shot.size(1180, 780);

    let ui = w.global::<Ui>();
    let nav = w.global::<Nav>();
    let _ = w.global::<Logic>();
    let page = |p: i32| nav.set_page(p);

    let lang = |ru: bool| {
        crate::i18n::apply(if ru { "ru" } else { "en" });
        let _ = slint::select_bundled_translation(if ru { "ru" } else { "" });
    };

    for ru in [false, true] {
        lang(ru);
        let l = if ru { "ru" } else { "en" };
        view.refresh(&w, &app);

        // ---------------- home, every connection state
        page(0);
        ui.set_status(0); ui.set_status_text(ss(if ru { "Не подключено" } else { "Not connected" })); ui.set_preparing(false);
        shot.save(&format!("{l}-home-off"));
        ui.set_status(1); ui.set_status_text(ss(if ru { "Подключение…" } else { "Connecting…" }));
        ui.set_preparing(true); ui.set_prep_text(ss(if ru { "Запуск…" } else { "Starting…" })); ui.set_prep_progress(-1.0);
        shot.save(&format!("{l}-home-connecting"));
        ui.set_prep_text(ss(if ru { "Загрузка ядро Xray…" } else { "Downloading Xray core…" })); ui.set_prep_progress(0.42);
        shot.save(&format!("{l}-home-downloading"));
        ui.set_preparing(false); ui.set_status(2); ui.set_status_text(ss(if ru { "Подключено" } else { "Connected" }));
        ui.set_down_speed(ss("12.4 MB/s")); ui.set_up_speed(ss("845.2 KB/s")); ui.set_session_time(ss("1:02:33"));
        ui.set_down_total(ss("2.4 GB")); ui.set_up_total(ss("312 MB"));
        let wave: Vec<f32> = (0..60).map(|i| (0.5 + 0.45 * ((i as f32) / 5.0).sin()).abs()).collect();
        ui.set_speed_down_values(floats(&wave)); ui.set_speed_up_values(floats(&wave.iter().map(|x| x * 0.4).collect::<Vec<_>>()));
        ui.set_ping_now(ss("172 ms")); ui.set_ping_values(floats(&[0.4, 0.5, 0.45, 0.6, 0.5, 0.55, 0.48, 0.52]));
        ui.set_ping_stats(ss("min 160 · avg 172 · max 201"));
        ui.set_ip(ss("185.199.110.153")); ui.set_ip_place(ss("Amsterdam, Netherlands")); ui.set_ip_isp(ss("Example Hosting B.V."));
        shot.save(&format!("{l}-home-connected"));
        ui.set_status(3); ui.set_status_text(ss(if ru { "Ошибка подключения" } else { "Connection failed" }));
        shot.save(&format!("{l}-home-failed"));
        ui.set_status(0); ui.set_status_text(ss(if ru { "Не подключено" } else { "Not connected" }));

        // every widget kind at its minimum size, on the narrowest window
        let kinds = ["CONNECT", "SERVER", "MODES", "SPEED", "PING", "IP", "QUOTA", "SERVERS", "SESSION", "SITES", "SPEEDTEST", "USAGE", "SPEEDOMETER"];
        let (mut x, mut y, mut row_h) = (0, 0, 0);
        let mut items = vec![];
        for (i, k) in kinds.iter().enumerate() {
            let (mw, mh) = crate::layout::min_size(k);
            if x + mw > 12 { x = 0; y += row_h; row_h = 0; }
            items.push(WidgetItem { id: ss(&format!("w{i}")), kind: ss(k), x, y, w: mw, h: mh, min_w: mw, min_h: mh });
            x += mw; row_h = row_h.max(mh);
        }
        let grid = items.iter().map(|w| w.y + w.h).max().unwrap_or(1);
        ui.set_widgets(ModelRc::new(VecModel::from(items)));
        ui.set_grid_rows(grid);
        shot.size(900, 1400);
        for (st, name) in [(1, "connecting"), (2, "connected"), (0, "off")] {
            ui.set_status(st); ui.set_preparing(st == 1); ui.set_prep_progress(-1.0);
            shot.save(&format!("{l}-widgets-min-{name}"));
        }
        nav.set_edit_layout(true);
        shot.save(&format!("{l}-widgets-min-edit"));
        nav.set_edit_layout(false);
        shot.size(1180, 780);
        view = crate::view::View::default(); // the next refresh puts the real layout back
        view.refresh(&w, &app);

        // ---------------- pages, wide and narrow
        for (p, name) in [(1, "servers"), (2, "subscriptions"), (3, "routing"), (4, "logs"), (5, "settings")] {
            page(p);
            shot.save(&format!("{l}-{name}"));
            shot.size(900, 620);
            shot.save(&format!("{l}-{name}-narrow"));
            shot.size(1180, 780);
        }
        page(3);
        ui.set_route_action(ss("DIRECT")); ui.set_route_reason(ss("domain: geosite:category-ru, regexp:\\.ru$, …"));
        shot.save(&format!("{l}-routing-check"));

        // ---------------- dialogs
        page(1);
        for d in ["import", "add-sub", "rule", "sites"] {
            nav.set_a(ss("")); nav.set_b(ss("DOMAIN")); nav.set_c(ss("")); nav.set_d(ss("PROXY"));
            nav.set_dialog(ss(d));
            shot.save(&format!("{l}-dialog-{d}"));
        }
        nav.set_dialog(ss(""));
        ui.set_error_title(ss(if ru { "Сервер не отвечает" } else { "The server doesn't answer" }));
        ui.set_error_hint(ss(if ru { "Попробуйте другой сервер или обновите подписку." } else { "Try another server or update the subscription." }));
        ui.set_error_details(ss("failed to dial: dial tcp 203.0.113.5:443: i/o timeout"));
        ui.set_show_error(true);
        shot.save(&format!("{l}-dialog-error"));
        ui.set_show_error(false);
        ui.set_message(ss(if ru { "«Амстердам» удалён" } else { "“Amsterdam” deleted" })); ui.set_message_action(ss(if ru { "Отменить" } else { "Undo" }));
        shot.save(&format!("{l}-snackbar"));
        ui.set_message(ss("")); ui.set_message_action(ss(""));
        ui.set_show_disclaimer(true);
        shot.save(&format!("{l}-disclaimer"));
        ui.set_show_disclaimer(false);
        ui.set_has_servers(false); page(0);
        shot.save(&format!("{l}-welcome"));
        ui.set_has_servers(true);

        // ---------------- updates: the banner, the dialog, downloading
        ui.set_update_available(true); ui.set_update_ready(false); ui.set_update_version(ss("2.4.0"));
        ui.set_update_notes(ss("Updates install in place: the new version replaces the program file and Uplinx restarts.\n\n- Linux build (Arch package)\n- Signed installer"));
        ui.set_update_progress(-1.0);
        page(0);
        shot.save(&format!("{l}-update-banner"));
        nav.set_dialog(ss("update"));
        shot.save(&format!("{l}-dialog-update"));
        ui.set_update_progress(0.37);
        shot.save(&format!("{l}-dialog-update-downloading"));
        nav.set_dialog(ss("")); ui.set_update_available(false); ui.set_update_progress(-1.0);

        // ---------------- Windows and Linux texts: permissions, AmneziaWG, settings
        for linux in [false, true] {
            let os = if linux { "linux" } else { "windows" };
            ui.set_linux(linux);
            ui.set_need_admin(true);
            shot.save(&format!("{l}-{os}-dialog-admin"));
            ui.set_need_admin(false);
            ui.set_need_amnezia(true);
            shot.save(&format!("{l}-{os}-dialog-amnezia"));
            ui.set_need_amnezia(false);
            page(5);
            shot.save(&format!("{l}-{os}-settings"));
            shot.size(900, 620);
            shot.save(&format!("{l}-{os}-settings-narrow"));
            shot.size(1180, 780);
        }
        ui.set_linux(false);
    }

    // light theme
    lang(false);
    view = crate::view::View::default();
    view.refresh(&w, &app);
    ui.set_status(0); ui.set_status_text(ss("Not connected"));
    let mut s = app.settings();
    s.theme_mode = "LIGHT".into();
    crate::theme::apply(&w, &mini, &s);
    for (p, name) in [(0, "home"), (1, "servers"), (2, "subscriptions"), (3, "routing"), (4, "logs"), (5, "settings")] { page(p); shot.save(&format!("light-{name}")); }
    page(0);
    ui.set_update_available(true); ui.set_update_version(ss("2.4.0")); ui.set_update_notes(ss("Updates install in place."));
    nav.set_dialog(ss("update"));
    shot.save("light-dialog-update");
    nav.set_dialog(ss("")); ui.set_update_available(false);
    ui.set_linux(true); ui.set_need_admin(true);
    shot.save("light-linux-dialog-admin");
    ui.set_need_admin(false); ui.set_linux(false);
    nav.set_dialog(ss("import"));
    shot.save("light-dialog-import");
    nav.set_dialog(ss(""));
    ui.set_status(2); ui.set_status_text(ss("Connected"));
    shot.save("light-home-connected");
}

