// No console window beside the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! The desktop shell around the engine: one window, the icon by the clock,
//! notices, starting with the computer, and updating itself.

use reliquary_client::discover::Places;
use reliquary_client::engine::Tuning;
use reliquary_client::hub::Hub;
use reliquary_client::net;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent, image::Image};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_deep_link::DeepLinkExt as _;
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_notification::NotificationExt as _;
#[cfg(not(target_os = "linux"))]
use tauri_plugin_opener::OpenerExt as _;

type Eng = Arc<Hub>;

/// What relatives call it, everywhere they meet it.
const NAME: &str = "Family archive";

/// In the title bar until the page is there: the window itself may stay white
/// for a while on a slow computer, and this says that something is happening.
const STARTING: &str = "Family archive · Starting…";

/// Started by the computer, not by a person: stay by the clock.
const QUIET: &str = "--quiet";

/// When this program began. On a slow computer a relative waited most of a
/// minute for the window; these lines in the log say where that time goes.
static BEGAN: OnceLock<Instant> = OnceLock::new();
fn mark(what: &str) {
    reliquary_client::log(&format!("start: {what} ({} ms)", BEGAN.get_or_init(Instant::now).elapsed().as_millis()));
}

// ---------------------------------------------------------------- what the window may ask

#[tauri::command]
async fn call(e: State<'_, Eng>, what: String, args: Value) -> Result<Value, String> {
    static FIRST: AtomicBool = AtomicBool::new(true);
    let e = e.inner().clone();
    let r = tauri::async_runtime::spawn_blocking(move || e.call(&what, args)).await.map_err(|_| "Something went wrong.".to_string());
    if FIRST.swap(false, Relaxed) {
        mark("first answer to the window");
    }
    r?
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title("Choose a folder").set_directory(dirs::home_dir().unwrap_or_default()).blocking_pick_folder()?.into_path().ok()).await.ok()?
}

/// The surroundings a program outside the AppImage should have: without the
/// libraries and settings that the AppImage brought for itself. With them, an
/// office program or a viewer started from here can fail in odd ways.
#[cfg(target_os = "linux")]
fn outside(c: &mut std::process::Command) -> &mut std::process::Command {
    let Some(dir) = std::env::var_os("APPDIR").map(|d| d.to_string_lossy().trim_end_matches('/').to_string()).filter(|d| !d.is_empty()) else { return c };
    for (k, v) in std::env::vars_os() {
        let v = v.to_string_lossy();
        if v.contains(&dir) {
            let kept: Vec<&str> = v.split(':').filter(|p| !p.is_empty() && !p.starts_with(&dir)).collect();
            if kept.is_empty() {
                c.env_remove(&k);
            } else {
                c.env(&k, kept.join(":"));
            }
        }
    }
    for k in ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GTK_THEME", "PYTHONDONTWRITEBYTECODE", "GDK_BACKEND"] {
        c.env_remove(k);
    }
    // and not standing inside it either
    c.current_dir(dirs::home_dir().unwrap_or_else(|| "/".into())).env_remove("PWD")
}

fn open_with_usual(app: &AppHandle, what: &str) -> Result<(), String> {
    let failed = |_| "It could not be opened.".to_string();
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        let mut p = outside(std::process::Command::new("xdg-open").arg(what)).spawn().map_err(failed)?;
        std::thread::spawn(move || p.wait());
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    if what.contains("://") {
        app.opener().open_url(what, None::<&str>).map_err(|_| failed(std::io::Error::other("")))
    } else {
        app.opener().open_path(what, None::<&str>).map_err(|_| failed(std::io::Error::other("")))
    }
}

/// Open a watched file in its usual program, or the place things were put
/// back to. The engine names the path; the window never does.
#[tauri::command]
async fn open_item(app: AppHandle, e: State<'_, Eng>, args: Value) -> Result<(), String> {
    let p: PathBuf = serde_json::from_value(e.call("open", args)?).map_err(|_| "Nothing to open.".to_string())?;
    open_with_usual(&app, &p.to_string_lossy())
}

/// Pages of others that the phone set-up leads to. The window names one of
/// these and nothing else.
#[tauri::command]
async fn open_page(app: AppHandle, which: String) -> Result<(), String> {
    let at = match which.as_str() {
        // Apple's iCloud in the Microsoft Store
        "icloud" => "ms-windows-store://pdp/?ProductId=9PKTQ5699M62",
        "takeout" => "https://takeout.google.com/settings/takeout/custom/photos",
        _ => return Err("Nothing to open.".into()),
    };
    open_with_usual(&app, at)
}

/// Away with the window, after it has said that the app keeps working.
#[tauri::command]
async fn hide_window(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
        let _ = app.emit("hidden", ());
    }
}

/// What the last notice was about, if the window is being opened because of it.
#[derive(Default)]
struct LastNotice(Mutex<Option<(Instant, Value)>>);
#[tauri::command]
async fn notice(last: State<'_, LastNotice>) -> Result<Value, ()> {
    Ok(last.0.lock().unwrap().take().filter(|x| x.0.elapsed() < Duration::from_secs(1800)).map(|x| x.1).unwrap_or(Value::Null))
}

// ---------------------------------------------------------------- the window

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        to_front(&w);
        let _ = app.emit("shown", ());
        return;
    }
    let mut b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())).title(STARTING).min_inner_size(360.0, 480.0);
    b = match app.primary_monitor().ok().flatten() {
        Some(m) => {
            let (a, s) = (m.work_area(), m.scale_factor());
            let [x, y, w, h] = place([a.position.x as f64 / s, a.position.y as f64 / s, a.size.width as f64 / s, a.size.height as f64 / s]);
            b.inner_size(w, h).position(x, y)
        }
        None => b.inner_size(820.0, 640.0).center(),
    };
    // once more when there is something to see: at first the installer or the
    // browser may still take the foreground back
    let fresh = AtomicBool::new(true);
    b = b.on_page_load(move |w, p| {
        if p.event() == tauri::webview::PageLoadEvent::Finished {
            let _ = w.set_title(NAME);
            if fresh.swap(false, Relaxed) {
                mark("page loaded");
                to_front(&w);
            }
        }
    });
    match b.build() {
        Ok(w) => {
            mark("window made");
            to_front(&w)
        }
        Err(e) => eprintln!("window: {e}"),
    }
}

/// Where the window goes, and how large: in the middle of what the taskbar
/// leaves free, and never under it. On a small laptop the largest button would
/// otherwise be where nobody can press it.
fn place([x, y, w, h]: [f64; 4]) -> [f64; 4] {
    // the title bar and the edges come on top of the inside
    const FRAME: (f64, f64) = (16.0, 40.0);
    let iw = 820f64.min(w - FRAME.0).max(360.0);
    let ih = 760f64.min(h - FRAME.1).max(480.0);
    [x + ((w - iw - FRAME.0) / 2.0).max(0.0), y + ((h - ih - FRAME.1) / 2.0).max(0.0), iw, ih]
}

/// Windows lets a program that has just been started open its window behind the
/// others. Somebody who has just installed it would think that nothing happened.
fn to_front(w: &tauri::WebviewWindow) {
    if cfg!(windows) {
        let _ = w.set_always_on_top(true);
        let _ = w.set_always_on_top(false);
    }
    let _ = w.set_focus();
}

fn tell(app: &AppHandle, text: &str) {
    let _ = app.notification().builder().title(NAME).body(text).show();
}

// ---------------------------------------------------------------- the icon by the clock

struct Tray {
    icon: TrayIcon,
    line: MenuItem<tauri::Wry>,
    hour: MenuItem<tauri::Wry>,
    tomorrow: MenuItem<tauri::Wry>,
}

fn picture(k: &str) -> Image<'static> {
    let b: &[u8] = match k {
        "moving" => include_bytes!("../icons/tray-moving.png"),
        "wait" => include_bytes!("../icons/tray-wait.png"),
        "warning" => include_bytes!("../icons/tray-warning.png"),
        "paused" => include_bytes!("../icons/tray-paused.png"),
        _ => include_bytes!("../icons/tray-calm.png"),
    };
    Image::from_bytes(b).expect("icon")
}

fn tray(app: &AppHandle) -> tauri::Result<Tray> {
    // There is no "Quit": someone who quits would silently stop being protected.
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let line = MenuItem::with_id(app, "line", "Starting…", false, None::<&str>)?;
    let hour = MenuItem::with_id(app, "hour", "Pause for an hour", true, None::<&str>)?;
    let tomorrow = MenuItem::with_id(app, "tomorrow", "Pause until tomorrow", true, None::<&str>)?;
    let look = MenuItem::with_id(app, "look", "Look for new things to add now", true, None::<&str>)?;
    let gap = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(app, &[&open, &gap()?, &line, &gap()?, &hour, &tomorrow, &look])?;
    let icon = TrayIconBuilder::with_id("main")
        .icon(picture("calm"))
        .tooltip(NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| {
            let e = app.state::<Eng>();
            let paused = || e.call("status", json!({})).is_ok_and(|s| s["paused"] == true);
            match ev.id().as_ref() {
                "open" => show(app),
                "hour" if paused() => drop(e.call("resume", json!({}))),
                "hour" => drop(e.call("pause", json!({"until": "hour"}))),
                "tomorrow" => drop(e.call("pause", json!({"until": "tomorrow"}))),
                "look" => {
                    show(app);
                    let app = app.clone();
                    // a window that has only just been made needs a moment to listen
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(900));
                        let _ = app.emit("look", ());
                    });
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|t, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show(t.app_handle());
            }
        })
        .build(app)?;
    Ok(Tray { icon, line, hour, tomorrow })
}

/// Keep the icon and its menu saying how things are.
fn keep_tray(app: AppHandle, e: Eng, t: Tray) {
    std::thread::spawn(move || {
        let mut last = (String::new(), String::new(), false);
        loop {
            if let Ok(s) = e.call("status", json!({})) {
                let now = (s["tray"]["k"].as_str().unwrap_or("calm").to_string(), s["tray"]["text"].as_str().unwrap_or("").to_string(), s["paused"] == true);
                if now != last {
                    if now.0 != last.0 {
                        let _ = t.icon.set_icon(Some(picture(&now.0)));
                    }
                    let _ = t.icon.set_tooltip(Some(&now.1));
                    let _ = t.line.set_text(&now.1);
                    let _ = t.hour.set_text(if now.2 { "Resume" } else { "Pause for an hour" });
                    let _ = t.tomorrow.set_enabled(!now.2);
                    last = now;
                }
            }
            // not while the person is working in the window: what waits is on it. A
            // window left open under others is not being looked at.
            let front = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
            if let Some(n) = e.take_notice(front) {
                *app.state::<LastNotice>().0.lock().unwrap() = Some((Instant::now(), json!({"who": n.who, "about": n.about})));
                tell(&app, &n.text);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

// ---------------------------------------------------------------- the invitation

/// The installer or AppImage carries the invitation in its name, and an
/// invitation page can open the app with a `reliquary://` link.
fn invitation(args: &[String]) -> Option<String> {
    let mut from: Vec<String> = args.iter().filter(|a| a.contains("/join/")).cloned().collect();
    from.extend(std::env::var("APPIMAGE").ok());
    if let Ok(exe) = std::env::current_exe()
        && let Ok(b) = std::fs::read(exe.with_file_name("invite.txt")) {
            // written by the installer as UTF-16
            let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            from.push(String::from_utf16_lossy(&wide));
            from.push(String::from_utf8_lossy(&b).into_owned());
        }
    from.into_iter().find(|t| net::parse_invite(t).is_some())
}

/// Join with it, unless this computer belongs to the archive already.
fn accept_invitation(app: &AppHandle, text: String) {
    let (app, e) = (app.clone(), app.state::<Eng>().inner().clone());
    std::thread::spawn(move || {
        for _ in 0..20 {
            // the one that came with the installer is found again at every start
            if e.is_settled(&text) {
                return;
            }
            match e.call("join", json!({"link": text})) {
                // someone else uses this computer already: the window asks
                Ok(r) if r["second"].is_object() => {
                    *app.state::<LastNotice>().0.lock().unwrap() = Some((Instant::now(), json!({"about": "second", "second": r["second"]})));
                    let hh = app.clone();
                    let _ = app.run_on_main_thread(move || show(&hh));
                    return;
                }
                Ok(_) => {
                    let _ = app.emit("joined", ());
                    return;
                }
                // no connection yet, perhaps; the window shows where to paste the link meanwhile
                Err(e) => {
                    eprintln!("joining: {e}");
                    std::thread::sleep(Duration::from_secs(15));
                }
            }
        }
    });
}

// ---------------------------------------------------------------- updates

/// The public half of the key that updates are signed with, fixed when the
/// app is built. Whatever the server offers, nothing else is installed.
const UPDATE_KEY: Option<&str> = option_env!("RELIQUARY_UPDATE_KEY");

fn keep_updated(app: AppHandle, e: Eng) {
    use tauri_plugin_updater::UpdaterExt;
    let Some(key) = UPDATE_KEY.filter(|k| !k.is_empty()) else { return };
    tauri::async_runtime::spawn(async move {
        // the update test is in more of a hurry; the released app ignores this
        let hurry = cfg!(debug_assertions) && std::env::var_os("RELIQUARY_HURRY").is_some();
        tokio_sleep(Duration::from_secs(if hurry { 2 } else { 60 })).await;
        loop {
            if let Some(url) = e.server() {
                let r: anyhow::Result<bool> = async {
                    let at = format!("{url}/update/{{{{target}}}}/{{{{arch}}}}/{{{{current_version}}}}");
                    let u = app.updater_builder().endpoints(vec![at.parse()?])?.pubkey(key).build()?;
                    let Some(up) = u.check().await? else { return Ok(false) };
                    let bytes = up.download(|_, _| {}, || {}).await?;
                    // not under someone's hands
                    while app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false)) {
                        tokio_sleep(Duration::from_secs(30)).await;
                    }
                    e.shut_down();
                    up.install(bytes)?;
                    Ok(true)
                }
                .await;
                match r {
                    Ok(true) => app.restart(),
                    Ok(false) => e.note_update_failing(false),
                    Err(x) => {
                        eprintln!("update: {x:#}");
                        e.note_update_failing(true);
                    }
                }
            }
            tokio_sleep(Duration::from_secs(if hurry { 2 } else { 6 * 3600 })).await;
        }
    });
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

// ---------------------------------------------------------------- starting

/// Apart from where the program itself is installed (on Windows that is
/// `AppData\Local\Family archive`), so that updating or removing it cannot touch this.
fn data_dir() -> PathBuf {
    std::env::var_os("RELIQUARY_APP_DATA").map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(|| ".".into()).join("app.reliquary.family"))
}

/// An AppImage runs from wherever it was downloaded to, and people tidy up
/// their Downloads. So the first time, it moves in: a copy in a lasting place,
/// an entry in the menu, and from then on that copy is the app.
#[cfg(target_os = "linux")]
fn move_in() {
    let Some(from) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) else { return };
    let Some(share) = dirs::data_dir() else { return };
    let dir = share.join("app.reliquary.family");
    let to = dir.join("Reliquary.AppImage");
    if from == to || cfg!(debug_assertions) {
        return;
    }
    let moved = (|| -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        // an older copy that is already at home stays; it keeps itself up to date
        if !to.exists() {
            std::fs::create_dir_all(&dir)?;
            let tmp = dir.join("Reliquary.new");
            std::fs::copy(&from, &tmp)?;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
            std::fs::rename(&tmp, &to)?;
        }
        std::fs::write(dir.join("icon.png"), include_bytes!("../icons/128x128@2x.png"))?;
        let apps = share.join("applications");
        std::fs::create_dir_all(&apps)?;
        std::fs::write(
            apps.join("app.reliquary.family.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName={NAME}\nComment=Keeps the family's photos, videos and papers safe\nExec=\"{}\" %u\nIcon={}\nCategories=Utility;\nMimeType=x-scheme-handler/reliquary;\n",
                to.display(), dir.join("icon.png").display()
            ),
        )
    })();
    if let Err(e) = moved {
        eprintln!("moving in: {e}"); // carry on from here instead
        return;
    }
    let mut c = std::process::Command::new(&to);
    c.args(std::env::args().skip(1));
    if let Some((url, code)) = invitation(&[]).and_then(|t| net::parse_invite(&t)) {
        c.arg(format!("{url}/join/{code}"));
    }
    if outside(&mut c).spawn().is_ok() {
        std::process::exit(0);
    }
}

fn main() {
    BEGAN.get_or_init(Instant::now);
    #[cfg(target_os = "linux")]
    move_in();
    // for the installer's own test: say which invitation was found, and stop
    if std::env::args().any(|a| a == "--show-invitation") {
        let found = invitation(&std::env::args().collect::<Vec<_>>()).and_then(|t| net::parse_invite(&t));
        let _ = std::fs::write(std::env::temp_dir().join("reliquary-invitation.txt"), format!("{found:?}"));
        return;
    }
    let told = Arc::new(AtomicBool::new(false));
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            show(app);
            if let Some(i) = invitation(&args) {
                accept_invitation(app, i);
            }
        }))
        .manage(LastNotice::default())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![QUIET])))
        .register_asynchronous_uri_scheme_protocol("thumb", |ctx, req, out| {
            // thumb://localhost/f%2F12%2F320
            let e = ctx.app_handle().state::<Eng>().inner().clone();
            let p = req.uri().path().replace("%2F", "/").replace("%2f", "/");
            std::thread::spawn(move || {
                let v: Vec<&str> = p.trim_matches('/').split('/').collect();
                let img = match v[..] {
                    [k, id, side] => id.parse().ok().zip(side.parse().ok()).and_then(|(i, s)| e.thumb(k, i, s)),
                    _ => None,
                };
                let r = tauri::http::Response::builder();
                out.respond(match img {
                    Some(b) => r.header("Content-Type", "image/jpeg").body(b).unwrap(),
                    None => r.status(404).body(vec![]).unwrap(),
                });
            });
        })
        .invoke_handler(tauri::generate_handler![call, pick_folder, open_item, open_page, hide_window, notice])
        .setup(move |app| {
            let e: Eng = Arc::new(Hub::start(&data_dir(), Places::real(), Tuning::default())?);
            mark("engine ready");
            app.manage(e.clone());
            let h = app.handle().clone();
            let hh = h.clone();
            let _ = h.notification().on_action(move |_| {
                let h = hh.clone();
                let _ = hh.run_on_main_thread(move || show(&h));
            });
            // Linux without a tray still gets a window; the engine works either way.
            match tray(&h) {
                Ok(t) => keep_tray(h.clone(), e.clone(), t),
                Err(x) => eprintln!("tray: {x}"),
            }
            if !cfg!(debug_assertions) {
                let _ = app.autolaunch().enable();
                #[cfg(target_os = "linux")]
                let _ = app.deep_link().register_all();
            }
            let hh = h.clone();
            app.deep_link().on_open_url(move |ev| {
                show(&hh);
                if let Some(u) = ev.urls().first() {
                    accept_invitation(&hh, u.to_string());
                }
            });
            let args: Vec<String> = std::env::args().collect();
            if let Some(i) = invitation(&args) {
                accept_invitation(&h, i);
            }
            keep_updated(h.clone(), e);
            if !args.iter().any(|a| a == QUIET) {
                show(&h);
            }
            Ok(())
        })
        .on_window_event(move |w, ev| {
            if let WindowEvent::CloseRequested { api, .. } = ev {
                api.prevent_close();
                // the first time, the window says that the app keeps working,
                // and how to open it again; pressing × once more also closes it
                let note = data_dir().join("told-about-tray");
                // before anyone has joined there is nothing that keeps working
                if !w.app_handle().state::<Eng>().is_joined() {
                    let _ = w.hide();
                    let _ = w.app_handle().emit("hidden", ());
                } else if !told.swap(true, Relaxed) && !note.exists() {
                    let _ = std::fs::write(note, "");
                    let _ = w.app_handle().emit("closing", ());
                } else {
                    let _ = w.hide();
                    let _ = w.app_handle().emit("hidden", ());
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("starting")
        .run(|app, ev| match ev {
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            tauri::RunEvent::Exit => app.state::<Eng>().shut_down(),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::place;
    #[test]
    fn the_window_is_never_under_the_taskbar() {
        for (sw, sh) in [(1024.0, 768.0), (1366.0, 768.0), (1280.0, 720.0), (1920.0, 1080.0), (1536.0, 864.0)] {
            for (area, what) in [([0.0, 0.0, sw, sh - 48.0], "below"), ([0.0, 48.0, sw, sh - 48.0], "above")] {
                let [x, y, w, h] = place(area);
                assert!(x >= area[0] && y >= area[1] && x + w + 16.0 <= area[0] + area[2] && y + h + 40.0 <= area[1] + area[3], "{sw}x{sh}, {what}: {x} {y} {w} {h}");
            }
        }
        assert_eq!(place([0.0, 0.0, 1920.0, 1040.0])[2..], [820.0, 760.0]);
    }
}
