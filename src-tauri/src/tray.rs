// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Иконка в трее: включение, пауза, ручная разборка.

use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::engine::{self, Msg, Shared, Status};

pub struct TrayItems {
    pub enabled: CheckMenuItem<Wry>,
    pub resume: MenuItem<Wry>,
    pub update: MenuItem<Wry>,
}

static ICON_ON: &[u8] = include_bytes!("../icons/tray.png");
static ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Открыть AutoSort", true, None::<&str>)?;
    let enabled = CheckMenuItem::with_id(app, "toggle", "Сортировка включена", true, true, None::<&str>)?;
    let p15 = MenuItem::with_id(app, "pause15", "На 15 минут", true, None::<&str>)?;
    let p60 = MenuItem::with_id(app, "pause60", "На 1 час", true, None::<&str>)?;
    let p180 = MenuItem::with_id(app, "pause180", "На 3 часа", true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", "Снять паузу", false, None::<&str>)?;
    let pause = Submenu::with_items(app, "Пауза", true, &[&p15, &p60, &p180, &PredefinedMenuItem::separator(app)?, &resume])?;
    let sort = MenuItem::with_id(app, "sort", "Разобрать сейчас", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "Проверить обновления", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &enabled,
            &pause,
            &sort,
            &PredefinedMenuItem::separator(app)?,
            &update,
            &quit,
        ],
    )?;
    let (enabled_c, resume_c, update_c) = (enabled.clone(), resume.clone(), update.clone());

    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_ON)?)
        .tooltip("AutoSort")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| handle(app, ev.id().as_ref()))
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                crate::show_main(tray.app_handle());
            }
        })
        .build(app)?;
    // Регистрируем пункты только после успешного создания иконки — иначе повтор не сможет их заменить.
    app.manage(Mutex::new(TrayItems { enabled: enabled_c, resume: resume_c, update: update_c }));
    apply_hub(app, crate::hub::tray_hidden());
    let sh = app.state::<Arc<Shared>>().inner().clone();
    engine::broadcast(app, &sh);
    Ok(())
}

/// Нажатие пункта меню — из своего трея или из TrayHub (`--hub=<id>`).
pub fn handle(app: &AppHandle, id: &str) {
    let sh = app.state::<Arc<Shared>>().inner().clone();
    match id {
        "open" => crate::show_main(app),
        "toggle" => {
            let on = !sh.cfg.read().unwrap().enabled;
            crate::set_enabled_inner(app, &sh, on);
        }
        "pause15" => crate::pause_inner(app, &sh, 15),
        "pause60" => crate::pause_inner(app, &sh, 60),
        "pause180" => crate::pause_inner(app, &sh, 180),
        "resume" => crate::pause_inner(app, &sh, 0),
        "sort" => sh.send(Msg::SweepNow),
        "update" => {
            // Обновление уже найдено — ставим; иначе открываем настройки и проверяем.
            let ready = UPDATE_READY.load(Ordering::SeqCst);
            let h = app.clone();
            if ready {
                crate::show_main(app);
                let _ = app.emit("update-installing", ());
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = crate::update::install(&h).await {
                        crate::util::log(&e);
                        let _ = h.emit("update-error", e);
                    }
                });
            } else {
                crate::show_main(app);
                let _ = app.emit("open-page", "settings");
                let _ = app.emit("update-checking", ());
                tauri::async_runtime::spawn(async move {
                    let r = crate::update::check(&h).await;
                    let _ = h.emit("update-checked", r.map(|i| i.is_some()).map_err(|e| e));
                });
            }
        }
        "update-check" => {
            // Проверка из TrayHub («Проверить обновления всех программ») — без окна.
            let h = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::update::check(&h).await {
                    crate::util::log(&e);
                }
            });
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

/// TrayHub запущен — прячем свой значок; закрылся — возвращаем.
pub fn apply_hub(app: &AppHandle, hidden: bool) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_visible(!hidden);
    }
}

/// Что показывать в TrayHub.
struct HubState {
    status: String,
    enabled: bool,
    paused: bool,
    active: bool,
}
static HUB: Mutex<Option<HubState>> = Mutex::new(None);
/// Надпись пункта обновления (её меняет update.rs).
static UPDATE_LABEL: Mutex<Option<String>> = Mutex::new(None);

/// То же меню — для TrayHub.
fn publish() {
    use crate::hub::{self, Item};
    let guard = HUB.lock().unwrap();
    let Some(st) = guard.as_ref() else { return };
    let update_label = UPDATE_LABEL.lock().unwrap().clone().unwrap_or_else(|| "Проверить обновления".into());
    let attention = update_label.strip_prefix("Обновить до ").map(|v| format!("Доступно обновление {v}"));
    let items = vec![
        Item::action("open", "Открыть AutoSort"),
        Item::Sep,
        Item::check("toggle", "Сортировка включена", st.enabled),
        Item::sub(
            "Пауза",
            vec![
                Item::action("pause15", "На 15 минут"),
                Item::action("pause60", "На 1 час"),
                Item::action("pause180", "На 3 часа"),
                Item::Sep,
                Item::action("resume", "Снять паузу").enabled(st.paused),
            ],
        ),
        Item::action("sort", "Разобрать сейчас"),
        Item::Sep,
        Item::action("update", update_label.clone()),
        Item::action("quit", "Выход"),
    ];
    hub::put_icon("autosort", if st.active { ICON_ON } else { ICON_OFF });
    hub::publish_full("autosort", "AutoSort", &st.status, attention.as_deref(), &items);
}

/// Найдено ли обновление (для пункта меню в трее).
pub static UPDATE_READY: AtomicBool = AtomicBool::new(false);

pub fn set_update(app: &AppHandle, version: Option<&str>) {
    UPDATE_READY.store(version.is_some(), Ordering::SeqCst);
    let text = match version {
        Some(v) => format!("Обновить до {v}"),
        None => "Проверить обновления".to_string(),
    };
    *UPDATE_LABEL.lock().unwrap() = Some(text.clone());
    if let Some(items) = app.try_state::<Mutex<TrayItems>>() {
        if let Ok(i) = items.lock() {
            let _ = i.update.set_text(text);
        }
    }
    publish();
}

pub fn refresh(app: &AppHandle, st: &Status) {
    if let Some(items) = app.try_state::<Mutex<TrayItems>>() {
        if let Ok(i) = items.lock() {
            let _ = i.enabled.set_checked(st.enabled);
            let _ = i.resume.set_enabled(st.paused_until.is_some());
        }
    }
    let state = if !st.enabled {
        "выключена".to_string()
    } else if let Some(t) = st.paused_until {
        let until = chrono::DateTime::from_timestamp_millis(t)
            .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
            .unwrap_or_default();
        format!("пауза до {until}")
    } else {
        "работает".to_string()
    };
    {
        let mut h = HUB.lock().unwrap();
        *h = Some(HubState {
            status: format!("{} · сегодня разложено: {}", capitalize(&state), st.today),
            enabled: st.enabled,
            paused: st.paused_until.is_some(),
            active: st.active,
        });
    }
    publish();
    let Some(tray) = app.tray_by_id("main") else { return };
    let _ = tray.set_tooltip(Some(format!("AutoSort — {state}\nСегодня разложено: {}", st.today)));
    let bytes = if st.active { ICON_ON } else { ICON_OFF };
    if let Ok(img) = Image::from_bytes(bytes) {
        let _ = tray.set_icon(Some(img));
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
