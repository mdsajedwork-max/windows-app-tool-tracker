#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleanup;
mod engine;
mod helper_ipc;

use engine::{Engine, Ev};
use helper_ipc::Elevation;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, State, WindowEvent};

struct AppState {
    engine: Arc<Engine>,
    elev: Arc<Elevation>,
    queue: Arc<cleanup::Queue>,
    started: AtomicBool,
}

fn data_dir() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(common::APP_NAME)
}

/// The UI connects: send it the cached inventory, then scan (first time only).
#[tauri::command]
fn start(s: State<AppState>, channel: Channel<Vec<Ev>>) {
    s.engine.attach(Box::new(move |batch| {
        let _ = channel.send(batch);
    }));
    if !s.started.swap(true, Ordering::SeqCst) {
        s.engine.scan();
        engine::watch::start(s.engine.clone());
    }
}

#[tauri::command]
fn rescan(s: State<AppState>) {
    s.engine.scan();
}

#[tauri::command]
fn cancel_scan(s: State<AppState>) {
    s.engine.cancel_scan();
}

#[tauri::command]
fn deep_scan(s: State<AppState>) {
    let (e, el) = (s.engine.clone(), s.elev.clone());
    std::thread::spawn(move || engine::deep::run(&e, &el));
}

/// Window shown again (tray, restore): cheap tier-1 refresh.
#[tauri::command]
fn window_shown(s: State<AppState>) {
    let e = s.engine.clone();
    std::thread::spawn(move || e.rescan_source("registry"));
}

#[tauri::command]
async fn get_icon(s: State<'_, AppState>, id: String) -> Result<tauri::ipc::Response, ()> {
    let e = s.engine.clone();
    // Raw PNG bytes (empty = no icon); the UI shows them as a blob URL.
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let app = e.get(&id)?;
        std::fs::read(engine::icons::get(&app, &e.data_dir.join("icons"))?).ok()
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default();
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn set_tag(s: State<AppState>, ids: Vec<String>, tag: Option<String>) {
    for id in ids {
        s.engine.cache.set_tag(&id, tag.as_deref());
        let t = tag.clone();
        s.engine.update(&id, |a| a.tag = t);
    }
    s.engine.persist();
}

/// Unlocking is a Pro action and never applies to company-managed apps; locking is always allowed.
#[tauri::command]
fn set_unlocked(s: State<AppState>, id: String, on: bool) -> Result<(), String> {
    if on {
        let a = s.engine.get(&id).ok_or("not found")?;
        if a.flags.managed {
            return Err(s.engine.company.lock().unwrap().reason());
        }
        if !s.engine.pro() {
            return Err("Unlocking is only available in Pro mode.".into());
        }
    }
    s.engine.cache.set_unlocked(&id, on);
    s.engine.update(&id, |a| a.unlocked = on);
    s.engine.persist();
    Ok(())
}

#[derive(serde::Serialize)]
struct Policy {
    pro: bool,
    #[serde(flatten)]
    company: engine::company::Company,
}

#[tauri::command]
fn get_policy(s: State<AppState>) -> Policy {
    Policy {
        pro: s.engine.pro(),
        company: s.engine.company.lock().unwrap().clone(),
    }
}

#[tauri::command]
fn set_pro(s: State<AppState>, on: bool) {
    s.engine.cache.set_meta("pro_mode", on.then_some(1));
}

#[tauri::command]
fn uninstall_plan(s: State<AppState>, ids: Vec<String>) -> cleanup::Plan {
    cleanup::plan(&s.engine, &ids)
}

#[tauri::command]
async fn create_restore_point(s: State<'_, AppState>) -> Result<(), String> {
    let (e, el) = (s.engine.clone(), s.elev.clone());
    tauri::async_runtime::spawn_blocking(move || cleanup::restore_point(&e, &el))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn uninstall_start(s: State<AppState>, ids: Vec<String>) {
    s.queue.start(s.engine.clone(), s.elev.clone(), ids);
}

#[tauri::command]
fn uninstall_cancel(s: State<AppState>) {
    s.queue.cancel(&s.engine);
}

#[tauri::command]
fn history(s: State<AppState>) -> Vec<serde_json::Value> {
    s.engine.cache.log()
}

#[tauri::command]
async fn delete_leftover(s: State<'_, AppState>, path: String) -> Result<(), String> {
    let (e, el) = (s.engine.clone(), s.elev.clone());
    tauri::async_runtime::spawn_blocking(move || cleanup::delete_leftover(&e, &el, &path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_vendor_uninstaller(s: State<AppState>, id: String) -> Result<(), String> {
    let a = s.engine.get(&id).ok_or("not found")?;
    cleanup::open_vendor_uninstaller(&a)
}

/// Use rate, direct/indirect launches, Windows history and dependency links of one app.
#[tauri::command]
async fn get_usage(s: State<'_, AppState>, id: String) -> Result<engine::recorder::Report, ()> {
    let e = s.engine.clone();
    tauri::async_runtime::spawn_blocking(move || engine::recorder::report(&e, &id))
        .await
        .map_err(|_| ())
}

/// Installer files on all fixed drives, tagged against the inventory; `refresh` walks the drives first.
#[tauri::command]
async fn installers(
    s: State<'_, AppState>,
    refresh: bool,
) -> Result<Vec<engine::installers::Installer>, ()> {
    let e = s.engine.clone();
    tauri::async_runtime::spawn_blocking(move || engine::installers::list(&e, refresh))
        .await
        .map_err(|_| ())
}

/// Moves listed installer files to the Recycle Bin; returns the paths that failed.
#[tauri::command]
async fn recycle_installers(s: State<'_, AppState>, paths: Vec<String>) -> Result<Vec<String>, ()> {
    let e = s.engine.clone();
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .into_iter()
            .filter(|p| engine::installers::recycle(&e, p).is_err())
            .collect()
    })
    .await
    .map_err(|_| ())
}

/// Left-behind folders, old temp files, crash dumps and download caches, rated for safety.
#[tauri::command]
async fn junk_scan(s: State<'_, AppState>) -> Result<Vec<engine::junk::Junk>, ()> {
    let (e, profile) = (s.engine.clone(), s.elev.profile.clone());
    tauri::async_runtime::spawn_blocking(move || engine::junk::scan(&e, &profile))
        .await
        .map_err(|_| ())
}

/// Moves items of the last junk scan to the Recycle Bin.
#[tauri::command]
async fn junk_clean(
    s: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<engine::junk::Cleaned>, ()> {
    let (e, el) = (s.engine.clone(), s.elev.clone());
    tauri::async_runtime::spawn_blocking(move || engine::junk::clean(&e, &el, paths))
        .await
        .map_err(|_| ())
}

/// Writes the app list to Documents\Toolshed and shows it in Explorer; returns the path.
#[tauri::command]
async fn export_apps(s: State<'_, AppState>) -> Result<String, String> {
    let e = s.engine.clone();
    let path = tauri::async_runtime::spawn_blocking(move || engine::backup::export(&e))
        .await
        .map_err(|e| e.to_string())??;
    reveal(path.clone());
    Ok(path)
}

/// Reads an export file's text; nothing is installed until restore_start.
#[tauri::command]
async fn import_preview(
    s: State<'_, AppState>,
    text: String,
) -> Result<Vec<engine::backup::Preview>, String> {
    let e = s.engine.clone();
    tauri::async_runtime::spawn_blocking(move || engine::backup::preview(&e, &text))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn restore_start(s: State<AppState>, idxs: Vec<usize>) -> Result<(), String> {
    engine::backup::start(s.engine.clone(), idxs)
}

#[tauri::command]
fn restore_cancel() {
    engine::backup::cancel();
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn autostart_registered() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>(common::APP_NAME))
        .is_ok()
}

/// Starts hidden in the tray at sign-in (needed to record usage).
fn set_autostart_value(on: bool) -> Result<(), String> {
    let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(RUN_KEY)
        .map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        k.set_value(common::APP_NAME, &format!("\"{}\" --hidden", exe.display()))
            .map_err(|e| e.to_string())
    } else {
        match k.delete_value(common::APP_NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

#[tauri::command]
fn get_autostart() -> bool {
    autostart_registered()
}

#[tauri::command]
fn set_autostart(s: State<AppState>, on: bool) -> Result<(), String> {
    set_autostart_value(on)?;
    // Remembered so a turned-off setting is not re-added at the next start.
    s.engine.cache.set_meta("autostart_off", (!on).then_some(1));
    Ok(())
}

/// Shows a folder or file in Explorer.
#[tauri::command]
fn reveal(path: String) {
    let p = std::path::Path::new(&path);
    if p.exists() {
        let _ = std::process::Command::new("explorer.exe")
            .arg(if p.is_file() {
                format!("/select,{path}")
            } else {
                path
            })
            .spawn();
    }
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

fn show(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .setup(|app| {
            // Created here, after the single-instance check, so only one process opens the cache.
            let engine = Engine::new(data_dir());
            engine.log("start");
            engine::recorder::start(engine.clone());
            // On by default; also refreshes the path if the exe moved. Dev builds never register.
            if !cfg!(debug_assertions) && engine.cache.meta("autostart_off").is_none() {
                if let Err(e) = set_autostart_value(true) {
                    engine.log(&format!("autostart: {e}"));
                }
            }
            app.manage(AppState {
                engine,
                elev: Arc::new(Elevation::new()),
                queue: Default::default(),
                started: AtomicBool::new(false),
            });
            let show_i = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip(common::APP_NAME)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "show" => show(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;
            // Default size bigger than this screen (small or high-scale display): maximize instead of overflowing.
            if let Some(w) = app.get_webview_window("main") {
                if let (Ok(Some(m)), Ok(size)) = (w.current_monitor(), w.outer_size()) {
                    let area = m.work_area().size;
                    if size.width > area.width || size.height > area.height {
                        let _ = w.maximize();
                    } else {
                        let _ = w.center();
                    }
                }
            }
            // Started at login with --hidden: stay in the tray (window is created, ready to show instantly).
            if !std::env::args().any(|a| a == "--hidden") {
                show(app.handle());
            }
            Ok(())
        })
        .on_window_event(|w, ev| {
            if let WindowEvent::CloseRequested { api, .. } = ev {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            start,
            rescan,
            cancel_scan,
            deep_scan,
            window_shown,
            get_icon,
            set_tag,
            set_unlocked,
            uninstall_plan,
            create_restore_point,
            uninstall_start,
            uninstall_cancel,
            history,
            delete_leftover,
            open_vendor_uninstaller,
            reveal,
            quit,
            get_usage,
            get_autostart,
            set_autostart,
            installers,
            recycle_installers,
            get_policy,
            set_pro,
            junk_scan,
            junk_clean,
            export_apps,
            import_preview,
            restore_start,
            restore_cancel
        ])
        .build(tauri::generate_context!())
        .expect("error while building app")
        .run(|app, ev| {
            if let tauri::RunEvent::Exit = ev {
                let e = &app.state::<AppState>().engine;
                e.usage.flush(&e.cache);
                e.persist();
            }
        });
}
