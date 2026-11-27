// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Обновления через GitHub Releases. Пакет проверяется подписью — чужой файл не установится.

use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{engine::Shared, tray, util};

#[derive(Serialize, Clone)]
pub struct Info {
    pub version: String,
    pub notes: String,
}

#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

pub async fn check(app: &AppHandle) -> Result<Option<Info>, String> {
    let upd = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Не удалось проверить обновления: {e}"))?;
    let info = upd.as_ref().map(|u| Info { version: u.version.clone(), notes: u.body.clone().unwrap_or_default() });
    *app.state::<Pending>().0.lock().unwrap() = upd;
    tray::set_update(app, info.as_ref().map(|i| i.version.as_str()));
    if let Some(i) = &info {
        util::log(&format!("Доступно обновление {}", i.version));
        let _ = app.emit("update", i.clone());
    }
    Ok(info)
}

pub async fn install(app: &AppHandle) -> Result<(), String> {
    let upd = app.state::<Pending>().0.lock().unwrap().take();
    let upd = match upd {
        Some(u) => u,
        None => {
            check(app).await?;
            app.state::<Pending>().0.lock().unwrap().take().ok_or("У вас последняя версия")?
        }
    };
    util::log(&format!("Устанавливаю обновление {}", upd.version));
    let h = app.clone();
    let mut got = 0u64;
    upd.download_and_install(
        |chunk, total| {
            got += chunk as u64;
            let _ = h.emit("update-progress", (got, total));
        },
        || {},
    )
    .await
    .map_err(|e| format!("Не удалось установить обновление: {e}"))?;
    app.restart();
}

/// Фоновая проверка: через 20 секунд после запуска и дальше раз в 6 часов.
pub fn start_background(app: AppHandle, sh: Arc<Shared>) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let on = sh.cfg.read().map(|c| c.check_updates).unwrap_or(true);
            let already = app.state::<Pending>().0.lock().map(|p| p.is_some()).unwrap_or(false);
            if on && !already {
                if let Err(e) = tauri::async_runtime::block_on(check(&app)) {
                    util::log(&e);
                }
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}
