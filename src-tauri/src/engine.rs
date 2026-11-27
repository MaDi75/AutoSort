// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Движок: следит за папками и раскладывает файлы после окончания загрузки.

use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

use crate::config::{Config, WatchFolder};
use crate::history::History;
use crate::rules::{self, Verdict};
use crate::{tray, util};

pub enum Msg {
    Fs(PathBuf),
    Reload,
    SweepNow,
    Wake,
}

pub struct Shared {
    pub cfg: RwLock<Config>,
    pub paused_until: Mutex<Option<i64>>,
    pub history: Mutex<History>,
    pub tx: Mutex<Sender<Msg>>,
    pub last_error: Mutex<Option<String>>,
    pub dupes_cancel: AtomicBool,
}

impl Shared {
    pub fn send(&self, m: Msg) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(m);
        }
    }

    pub fn active(&self) -> bool {
        let enabled = self.cfg.read().map(|c| c.enabled).unwrap_or(false);
        enabled && self.paused_until.lock().map(|p| p.is_none()).unwrap_or(true)
    }
}

#[derive(Serialize, Clone)]
pub struct Status {
    pub enabled: bool,
    pub paused_until: Option<i64>,
    pub active: bool,
    pub today: usize,
    pub week: usize,
    pub folders: usize,
    pub rules: usize,
    pub last_error: Option<String>,
}

fn start_of_today() -> i64 {
    let now = chrono::Local::now();
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(chrono::Local).single())
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

pub fn status(sh: &Shared) -> Status {
    let cfg = sh.cfg.read().unwrap();
    let paused_until = *sh.paused_until.lock().unwrap();
    let (today, week) = {
        let h = sh.history.lock().unwrap();
        let t = start_of_today();
        (h.count_since(t), h.count_since(t - 6 * 86_400_000))
    };
    Status {
        enabled: cfg.enabled,
        paused_until,
        active: cfg.enabled && paused_until.is_none(),
        today,
        week,
        folders: cfg.folders.iter().filter(|f| f.enabled).count(),
        rules: cfg.categories.iter().filter(|c| c.enabled).count() + cfg.name_rules.iter().filter(|r| r.enabled).count(),
        last_error: sh.last_error.lock().unwrap().clone(),
    }
}

pub fn broadcast(app: &AppHandle, sh: &Shared) {
    let st = status(sh);
    tray::refresh(app, &st);
    let _ = app.emit("status", st);
}

struct Pending {
    size: u64,
    stable_since: Instant,
    first: Instant,
}

pub fn start(app: AppHandle, sh: Arc<Shared>, rx: Receiver<Msg>) {
    std::thread::Builder::new()
        .name("autosort-engine".into())
        .spawn(move || run(app, sh, rx))
        .expect("engine thread");
}

fn build_watcher(sh: &Shared) -> Option<notify::RecommendedWatcher> {
    let tx = sh.tx.lock().ok()?.clone();
    let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            for p in ev.paths {
                let _ = tx.send(Msg::Fs(p));
            }
        }
    })
    .map_err(|e| util::log(&format!("watcher: {e}")))
    .ok()?;
    let folders: Vec<WatchFolder> = sh.cfg.read().ok()?.folders.clone();
    let mut errors = vec![];
    for f in folders.iter().filter(|f| f.enabled) {
        if let Err(e) = w.watch(Path::new(&f.path), RecursiveMode::NonRecursive) {
            errors.push(format!("Не могу следить за «{}»: {e}", f.path));
        }
    }
    *sh.last_error.lock().unwrap() = errors.first().cloned();
    for e in errors {
        util::log(&e);
    }
    Some(w)
}

fn run(app: AppHandle, sh: Arc<Shared>, rx: Receiver<Msg>) {
    let mut watcher = build_watcher(&sh);
    let mut pending: HashMap<PathBuf, Pending> = HashMap::new();
    let mut last_sweep = Instant::now() - Duration::from_secs(3600);
    let mut was_active = sh.active();
    util::log("Запуск движка");

    loop {
        let msg = rx.recv_timeout(Duration::from_millis(700));
        let now = Instant::now();
        match msg {
            Ok(Msg::Fs(p)) => {
                let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                let e = pending.entry(p).or_insert(Pending { size, stable_since: now, first: now });
                e.size = size;
                e.stable_since = now;
            }
            Ok(Msg::Reload) => {
                drop(watcher.take());
                watcher = build_watcher(&sh);
                last_sweep = now - Duration::from_secs(3600);
                broadcast(&app, &sh);
            }
            Ok(Msg::SweepNow) => last_sweep = now - Duration::from_secs(3600),
            Ok(Msg::Wake) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        // Пауза закончилась?
        {
            let mut p = sh.paused_until.lock().unwrap();
            if let Some(t) = *p {
                if util::now_ms() >= t {
                    *p = None;
                    drop(p);
                    broadcast(&app, &sh);
                }
            }
        }
        let active = sh.active();
        if active && !was_active {
            last_sweep = now - Duration::from_secs(3600);
        }
        was_active = active;
        if !active {
            continue;
        }

        let (settle, sweep_every) = {
            let c = sh.cfg.read().unwrap();
            (Duration::from_secs(c.settle_secs), Duration::from_secs(c.sweep_secs))
        };

        if now.duration_since(last_sweep) >= sweep_every {
            last_sweep = now;
            sweep(&sh, &mut pending, settle);
        }

        let mut moved_any = false;
        let keys: Vec<PathBuf> = pending
            .iter()
            .filter(|(_, v)| now.duration_since(v.stable_since) >= settle)
            .map(|(k, _)| k.clone())
            .collect();
        for path in keys {
            let Ok(meta) = fs::metadata(&path) else {
                pending.remove(&path);
                continue;
            };
            let entry = pending.get_mut(&path).unwrap();
            if meta.len() != entry.size {
                entry.size = meta.len();
                entry.stable_since = now;
                continue;
            }
            match process(&app, &sh, &path, &meta) {
                Outcome::Done(m) => {
                    moved_any |= m;
                    pending.remove(&path);
                }
                Outcome::Retry => {
                    if now.duration_since(entry.first) > Duration::from_secs(1800) {
                        pending.remove(&path);
                    } else {
                        entry.stable_since = now;
                    }
                }
            }
        }
        if moved_any {
            broadcast(&app, &sh);
        }
    }
}

fn sweep(sh: &Shared, pending: &mut HashMap<PathBuf, Pending>, settle: Duration) {
    let folders: Vec<String> =
        sh.cfg.read().unwrap().folders.iter().filter(|f| f.enabled).map(|f| f.path.clone()).collect();
    let now = Instant::now();
    for dir in folders {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let p = e.path();
            if pending.contains_key(&p) {
                continue;
            }
            let old = meta.modified().ok().and_then(|m| m.elapsed().ok()).map(|d| d.as_secs() > 60).unwrap_or(true);
            let stable_since = if old { now.checked_sub(settle).unwrap_or(now) } else { now };
            pending.insert(p, Pending { size: meta.len(), stable_since, first: now });
        }
    }
}

enum Outcome {
    /// Обработан (true — перемещён).
    Done(bool),
    Retry,
}

fn process(app: &AppHandle, sh: &Shared, path: &Path, meta: &fs::Metadata) -> Outcome {
    if !meta.is_file() {
        return Outcome::Done(false);
    }
    if util::attrs(meta) & (util::ATTR_HIDDEN | util::ATTR_SYSTEM) != 0 {
        return Outcome::Done(false);
    }
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Outcome::Done(false);
    };
    let Some(parent) = path.parent() else { return Outcome::Done(false) };

    let (folder, verdict, temp_exts) = {
        let cfg = sh.cfg.read().unwrap();
        let pn = util::norm(parent);
        let Some(f) = cfg.folders.iter().find(|f| f.enabled && util::norm(Path::new(&f.path)) == pn) else {
            return Outcome::Done(false);
        };
        (f.clone(), rules::evaluate(&cfg, &name), cfg.temp_exts.clone())
    };
    let Verdict::Move(d) = verdict else { return Outcome::Done(false) };

    if sh.history.lock().unwrap().is_exempt(path) {
        return Outcome::Done(false);
    }
    // Рядом ещё лежит недокачанная часть
    for t in &temp_exts {
        let mut s = path.as_os_str().to_owned();
        s.push(format!(".{t}"));
        if Path::new(&s).exists() {
            return Outcome::Retry;
        }
    }
    if util::is_locked(path) {
        return Outcome::Retry;
    }

    let dest_dir = folder.target_root().join(&d.folder);
    if !dest_dir.exists() {
        if let Err(e) = fs::create_dir_all(&dest_dir) {
            report(sh, format!("Не удалось создать папку «{}»: {e}", dest_dir.display()));
            return Outcome::Retry;
        }
        if d.hidden {
            util::set_hidden(&dest_dir);
        }
    }
    // Не перемещаем файл сам в себя
    if util::norm(&dest_dir) == util::norm(parent) {
        return Outcome::Done(false);
    }
    let dest = util::unique_path(&dest_dir, &name);
    match util::move_file(path, &dest) {
        Ok(()) => {
            let entry = sh.history.lock().unwrap().add(&name, path, &dest, &d.folder, meta.len());
            util::log(&format!("{name}  ->  {}", d.folder));
            // Раз перемещение прошло, прошлая ошибка перемещения уже неактуальна.
            {
                let mut err = sh.last_error.lock().unwrap();
                if err.as_deref().is_some_and(|e| !e.starts_with("Не могу следить")) {
                    *err = None;
                }
            }
            let _ = app.emit("moved", entry);
            Outcome::Done(true)
        }
        Err(e) => {
            report(sh, format!("Не удалось переместить «{name}»: {e}"));
            Outcome::Retry
        }
    }
}

fn report(sh: &Shared, msg: String) {
    util::log(&msg);
    *sh.last_error.lock().unwrap() = Some(msg);
}
