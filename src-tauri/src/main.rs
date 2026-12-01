// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Точка входа и команды для интерфейса.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod config;
mod dupes;
mod engine;
mod history;
mod hub;
mod rules;
mod stats;
mod tray;
mod update;
mod util;

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

use engine::{Msg, Shared};

#[used]
static BUILD_SIGNATURE: &str = "AutoSort — by MaDi75. Copyright (c) 2026 MaDi75. All rights reserved.";

type Sh<'a> = State<'a, Arc<Shared>>;

/// Окно должно оставаться скрытым (запуск в трей), пока пользователь сам его не откроет.
static KEEP_HIDDEN: AtomicBool = AtomicBool::new(false);

pub fn show_main(app: &AppHandle) {
    KEEP_HIDDEN.store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn set_enabled_inner(app: &AppHandle, sh: &Shared, on: bool) {
    {
        let mut c = sh.cfg.write().unwrap();
        c.enabled = on;
        let _ = config::save(&c);
    }
    if on {
        *sh.paused_until.lock().unwrap() = None;
        sh.send(Msg::SweepNow);
    }
    engine::broadcast(app, sh);
}

pub fn pause_inner(app: &AppHandle, sh: &Shared, minutes: u64) {
    *sh.paused_until.lock().unwrap() =
        if minutes == 0 { None } else { Some(util::now_ms() + minutes as i64 * 60_000) };
    if minutes == 0 {
        sh.send(Msg::SweepNow);
    }
    sh.send(Msg::Wake);
    engine::broadcast(app, sh);
}

// ---------- Состояние ----------

#[tauri::command]
fn get_status(sh: Sh) -> engine::Status {
    engine::status(&sh)
}

#[tauri::command]
fn set_enabled(app: AppHandle, sh: Sh, on: bool) {
    set_enabled_inner(&app, &sh, on);
}

#[tauri::command]
fn pause(app: AppHandle, sh: Sh, minutes: u64) {
    pause_inner(&app, &sh, minutes);
}

#[tauri::command]
fn sort_now(sh: Sh) {
    sh.send(Msg::SweepNow);
}

#[tauri::command]
fn clear_error(app: AppHandle, sh: Sh) {
    *sh.last_error.lock().unwrap() = None;
    engine::broadcast(&app, &sh);
}

// ---------- Настройки ----------

#[tauri::command]
fn get_config(sh: Sh) -> config::Config {
    sh.cfg.read().unwrap().clone()
}

#[tauri::command]
fn default_config() -> config::Config {
    config::Config::default()
}

#[tauri::command]
fn save_config(app: AppHandle, sh: Sh, cfg: config::Config) -> Result<config::Config, String> {
    let mut cfg = config::normalize(cfg)?;
    for f in &cfg.folders {
        if !std::path::Path::new(&f.path).is_dir() {
            return Err(format!("Папка «{}» не найдена", f.path));
        }
    }
    // «enabled» меняется только переключателем, чтобы не затереть его старой копией.
    cfg.enabled = sh.cfg.read().unwrap().enabled;
    config::save(&cfg)?;
    *sh.cfg.write().unwrap() = cfg.clone();
    sh.send(Msg::Reload);
    let _ = app.emit("config", cfg.clone());
    Ok(cfg)
}

#[tauri::command]
fn test_name(sh: Sh, name: String, cfg: Option<config::Config>) -> rules::Verdict {
    match cfg.and_then(|c| config::normalize(c).ok()) {
        Some(c) => rules::evaluate(&c, name.trim()),
        None => rules::evaluate(&sh.cfg.read().unwrap(), name.trim()),
    }
}

#[derive(Serialize)]
struct Suggestion {
    label: String,
    path: String,
}

#[tauri::command]
fn suggest_folders(sh: Sh) -> Vec<Suggestion> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let watched: Vec<String> = sh.cfg.read().unwrap().folders.iter().map(|f| util::norm(std::path::Path::new(&f.path))).collect();
    let dl = util::downloads_dir();
    let cands = [
        ("Рабочий стол", format!("{home}\\Desktop")),
        ("Рабочий стол (OneDrive)", format!("{home}\\OneDrive\\Desktop")),
        ("Снимки экрана", format!("{home}\\Pictures\\Screenshots")),
        ("Снимки экрана (OneDrive)", format!("{home}\\OneDrive\\Pictures\\Screenshots")),
        ("Записи экрана", format!("{home}\\Videos\\Captures")),
        ("Документы", format!("{home}\\Documents")),
        ("Telegram Desktop", format!("{dl}\\Telegram Desktop")),
        ("Загрузки", dl.clone()),
    ];
    let mut seen = std::collections::HashSet::new();
    cands
        .into_iter()
        .filter_map(|(l, p)| {
            let path = std::path::Path::new(&p);
            let real = std::fs::canonicalize(path).ok()?;
            let key = util::norm(&std::path::PathBuf::from(real.to_string_lossy().trim_start_matches("\\\\?\\")));
            if !path.is_dir() || watched.contains(&util::norm(path)) || watched.contains(&key) || !seen.insert(key) {
                return None;
            }
            Some(Suggestion { label: l.into(), path: p })
        })
        .collect()
}

// ---------- История ----------

#[derive(Serialize)]
struct HistoryPage {
    items: Vec<history::Entry>,
    total: usize,
}

#[tauri::command]
fn history_list(sh: Sh, query: String, folder: String, limit: usize) -> HistoryPage {
    let (items, total) = sh.history.lock().unwrap().list(&query, &folder, limit.clamp(1, 5000));
    HistoryPage { items, total }
}

#[tauri::command]
fn history_undo(app: AppHandle, sh: Sh, id: u64) -> Result<history::Entry, String> {
    let e = sh.history.lock().unwrap().undo(id)?;
    util::log(&format!("Отмена: {} вернулся в {}", e.name, e.from));
    engine::broadcast(&app, &sh);
    Ok(e)
}

#[tauri::command]
fn history_resort(sh: Sh, path: String) {
    sh.history.lock().unwrap().forget_exempt(&path);
    sh.send(Msg::SweepNow);
}

#[tauri::command]
fn history_clear(app: AppHandle, sh: Sh) {
    sh.history.lock().unwrap().clear();
    engine::broadcast(&app, &sh);
}

// ---------- Статистика и дубликаты ----------

#[tauri::command]
async fn get_stats(sh: Sh<'_>) -> Result<stats::Stats, String> {
    let sh = sh.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cfg = sh.cfg.read().unwrap().clone();
        let hist = sh.history.lock().unwrap().all().to_vec();
        stats::compute(&cfg, &hist)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn dupes_scan(app: AppHandle, sh: Sh<'_>, roots: Vec<String>, min_size: u64) -> Result<dupes::Result, String> {
    let sh = sh.inner().clone();
    sh.dupes_cancel.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        dupes::scan(&roots, min_size, &sh.dupes_cancel, |p| {
            let _ = app.emit("dupes-progress", p);
        })
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn dupes_cancel(sh: Sh) {
    sh.dupes_cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
fn trash_files(paths: Vec<String>) -> Result<usize, String> {
    let existing: Vec<&String> = paths.iter().filter(|p| std::path::Path::new(p).is_file()).collect();
    trash::delete_all(&existing).map_err(|e| format!("Не удалось удалить в корзину: {e}"))?;
    for p in &existing {
        util::log(&format!("В корзину: {p}"));
    }
    Ok(existing.len())
}

// ---------- Система ----------

#[tauri::command]
fn reveal(path: String) {
    util::reveal(&path);
}

#[tauri::command]
fn open_path(path: String) {
    util::open(&path);
}

#[tauri::command]
fn open_data_dir() {
    util::open(&util::data_dir().to_string_lossy());
}

#[tauri::command]
fn get_autostart() -> bool {
    autostart::is_enabled()
}

#[tauri::command]
fn set_autostart(on: bool) -> Result<bool, String> {
    autostart::set(on)?;
    let now = autostart::is_enabled();
    util::log(&format!("Автозапуск: {}", if now { "включён" } else { "выключен" }));
    Ok(now)
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<update::Info>, String> {
    update::check(&app).await
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    update::install(&app).await
}

#[tauri::command]
fn app_info() -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "author": "MaDi75",
        "dataDir": util::data_dir().to_string_lossy(),
    })
}

/// Сколько секунд прошло с включения ПК.
fn uptime_secs() -> u64 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}

fn has_minimized_flag<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == "--minimized")
}

/// Создаёт иконку в трее. Сразу после входа в Windows панель задач может быть ещё не готова —
/// тогда пробуем снова в течение минуты, а если так и не вышло, показываем окно, чтобы программа не «пропала».
fn create_tray_with_retry(app: &AppHandle) {
    let Err(e) = tray::create(app) else { return };
    util::log(&format!("Трей пока недоступен ({e}), пробую ещё раз"));
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let (tx, rx) = std::sync::mpsc::channel();
            let h = app.clone();
            if app.run_on_main_thread(move || { let _ = tx.send(tray::create(&h).is_ok()); }).is_err() {
                return;
            }
            if rx.recv().unwrap_or(false) {
                util::log("Иконка в трее создана");
                return;
            }
        }
        util::log("Не удалось создать иконку в трее — показываю окно");
        let h = app.clone();
        let _ = app.run_on_main_thread(move || show_main(&h));
    });
}

fn main() {
    let cfg = config::load();
    let args: Vec<String> = std::env::args().collect();
    // В трей: флаг --minimized (автозапуск), настройка «Запускать свёрнутым» или
    // запуск в первые минуты после включения ПК при включённом автозапуске
    // (Windows иногда сама перезапускает программы после входа — уже без флага).
    // Из TrayHub (--hub=open) окно нужно показать, даже сразу после включения ПК.
    let hub_action = hub::action(&args);
    let start_minimized = match hub_action.as_deref() {
        Some("open") => false,
        Some(_) => true,
        None => cfg.start_minimized || has_minimized_flag(&args) || (uptime_secs() < 180 && autostart::is_enabled()),
    };
    KEEP_HIDDEN.store(start_minimized, Ordering::SeqCst);
    let (tx, rx) = std::sync::mpsc::channel();
    let shared = Arc::new(Shared {
        cfg: RwLock::new(cfg),
        paused_until: Mutex::new(None),
        history: Mutex::new(history::History::load()),
        tx: Mutex::new(tx),
        last_error: Mutex::new(None),
        dupes_cancel: Default::default(),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(a) = hub::action(&args) {
                tray::handle(app, &a);
            } else if !has_minimized_flag(&args) {
                // Повторный запуск из автозагрузки не должен вытаскивать окно на рабочий стол.
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(shared.clone())
        .manage(update::Pending::default())
        .setup(move |app| {
            hub::watch(app.handle(), tray::apply_hub);
            create_tray_with_retry(app.handle());
            engine::start(app.handle().clone(), shared.clone(), rx);
            if let Some(a) = hub_action.filter(|a| a != "open") {
                tray::handle(app.handle(), &a);
            }
            update::start_background(app.handle().clone(), shared.clone());
            if start_minimized {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            } else {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_page_load(|webview, _| {
            // Страница загрузилась — если окно должно жить в трее, гарантированно прячем его.
            if KEEP_HIDDEN.load(Ordering::SeqCst) {
                let _ = webview.window().hide();
            }
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            set_enabled,
            pause,
            sort_now,
            clear_error,
            get_config,
            default_config,
            save_config,
            test_name,
            suggest_folders,
            history_list,
            history_undo,
            history_resort,
            history_clear,
            get_stats,
            dupes_scan,
            dupes_cancel,
            trash_files,
            reveal,
            open_path,
            open_data_dir,
            get_autostart,
            set_autostart,
            app_info,
            check_update,
            install_update,
        ])
        .run(tauri::generate_context!())
        .expect("AutoSort failed to start");
}
