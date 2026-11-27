// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Иконка в трее: включение, пауза, ручная разборка.

use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::engine::{self, Msg, Shared, Status};

pub struct TrayItems {
    pub enabled: CheckMenuItem<Wry>,
    pub resume: MenuItem<Wry>,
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
            &quit,
        ],
    )?;
    let (enabled_c, resume_c) = (enabled.clone(), resume.clone());

    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_ON)?)
        .tooltip("AutoSort")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| {
            let sh = app.state::<Arc<Shared>>().inner().clone();
            match ev.id().as_ref() {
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
                "quit" => app.exit(0),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                crate::show_main(tray.app_handle());
            }
        })
        .build(app)?;
    // Регистрируем пункты только после успешного создания иконки — иначе повтор не сможет их заменить.
    app.manage(Mutex::new(TrayItems { enabled: enabled_c, resume: resume_c }));
    let sh = app.state::<Arc<Shared>>().inner().clone();
    engine::broadcast(app, &sh);
    Ok(())
}

pub fn refresh(app: &AppHandle, st: &Status) {
    if let Some(items) = app.try_state::<Mutex<TrayItems>>() {
        if let Ok(i) = items.lock() {
            let _ = i.enabled.set_checked(st.enabled);
            let _ = i.resume.set_enabled(st.paused_until.is_some());
        }
    }
    let Some(tray) = app.tray_by_id("main") else { return };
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
    let _ = tray.set_tooltip(Some(format!("AutoSort — {state}\nСегодня разложено: {}", st.today)));
    let bytes = if st.active { ICON_ON } else { ICON_OFF };
    if let Ok(img) = Image::from_bytes(bytes) {
        let _ = tray.set_icon(Some(img));
    }
}
