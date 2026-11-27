// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// История перемещений с отменой. Файл %APPDATA%\AutoSort\history.jsonl.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::util;

const MAX_ENTRIES: usize = 20_000;
const KEEP_ENTRIES: usize = 15_000;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub id: u64,
    pub time: i64,
    pub name: String,
    pub from: String,
    pub to: String,
    pub folder: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub undone: bool,
    #[serde(default)]
    pub imported: bool,
}

pub struct History {
    entries: Vec<Entry>,
    next_id: u64,
    path: PathBuf,
    /// Файлы, возвращённые пользователем, — их больше не трогаем.
    exempt: HashSet<String>,
}

impl History {
    pub fn load() -> Self {
        let path = util::data_dir().join("history.jsonl");
        let mut h = History { entries: vec![], next_id: 1, path, exempt: HashSet::new() };
        match fs::read_to_string(&h.path) {
            Ok(s) => {
                for line in s.lines() {
                    if let Ok(e) = serde_json::from_str::<Entry>(line) {
                        h.entries.push(e);
                    }
                }
            }
            Err(_) => {
                h.import_old_log();
                h.rewrite();
            }
        }
        h.next_id = h.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        h.rebuild_exempt();
        h
    }

    /// Переносим журнал старого скрипта AutoSort.ps1, чтобы история не начиналась с нуля.
    fn import_old_log(&mut self) {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
        let dir = PathBuf::from(local).join("AutoSort");
        let root = crate::util::downloads_dir();
        let mut id = 1;
        for file in ["log.txt.old", "log.txt"] {
            let Ok(s) = fs::read_to_string(dir.join(file)) else { continue };
            for line in s.lines() {
                let line = line.trim_start_matches('\u{feff}');
                if line.len() < 21 {
                    continue;
                }
                let (ts, rest) = line.split_at(19);
                let Some((name, folder)) = rest.trim().split_once("  ->  ") else { continue };
                let Ok(t) = chrono::NaiveDateTime::parse_from_str(ts, "%Y-%m-%d %H:%M:%S") else { continue };
                let time = t
                    .and_local_timezone(chrono::Local)
                    .single()
                    .map(|d| d.timestamp_millis())
                    .unwrap_or(0);
                let (name, folder) = (name.trim(), folder.trim());
                self.entries.push(Entry {
                    id,
                    time,
                    name: name.into(),
                    from: format!("{root}\\{name}"),
                    to: format!("{root}\\{folder}\\{name}"),
                    folder: folder.into(),
                    size: 0,
                    undone: false,
                    imported: true,
                });
                id += 1;
            }
        }
    }

    fn rebuild_exempt(&mut self) {
        self.exempt = self.entries.iter().filter(|e| e.undone).map(|e| util::norm(Path::new(&e.from))).collect();
    }

    fn rewrite(&self) {
        let tmp = self.path.with_extension("jsonl.tmp");
        if let Ok(mut f) = fs::File::create(&tmp) {
            for e in &self.entries {
                if let Ok(s) = serde_json::to_string(e) {
                    let _ = writeln!(f, "{s}");
                }
            }
            drop(f);
            let _ = fs::rename(&tmp, &self.path);
        }
    }

    pub fn is_exempt(&self, p: &Path) -> bool {
        self.exempt.contains(&util::norm(p))
    }

    pub fn add(&mut self, name: &str, from: &Path, to: &Path, folder: &str, size: u64) -> Entry {
        let e = Entry {
            id: self.next_id,
            time: util::now_ms(),
            name: name.into(),
            from: from.to_string_lossy().into_owned(),
            to: to.to_string_lossy().into_owned(),
            folder: folder.into(),
            size,
            undone: false,
            imported: false,
        };
        self.next_id += 1;
        self.entries.push(e.clone());
        if self.entries.len() > MAX_ENTRIES {
            let cut = self.entries.len() - KEEP_ENTRIES;
            self.entries.drain(..cut);
            self.rewrite();
        } else if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            if let Ok(s) = serde_json::to_string(&e) {
                let _ = writeln!(f, "{s}");
            }
        }
        e
    }

    pub fn list(&self, query: &str, folder: &str, limit: usize) -> (Vec<Entry>, usize) {
        let q = query.trim().to_lowercase();
        let it = self.entries.iter().rev().filter(|e| {
            (folder.is_empty() || e.folder == folder) && (q.is_empty() || e.name.to_lowercase().contains(&q))
        });
        let all: Vec<&Entry> = it.collect();
        let total = all.len();
        (all.into_iter().take(limit).cloned().collect(), total)
    }

    pub fn all(&self) -> &[Entry] {
        &self.entries
    }

    pub fn undo(&mut self, id: u64) -> Result<Entry, String> {
        let idx = self.entries.iter().position(|e| e.id == id).ok_or("Запись не найдена")?;
        let e = self.entries[idx].clone();
        if e.undone {
            return Err("Уже отменено".into());
        }
        let to = Path::new(&e.to);
        let from = Path::new(&e.from);
        if !to.exists() {
            return Err(format!("Файла «{}» уже нет в папке «{}»", e.name, e.folder));
        }
        if let Some(dir) = from.parent() {
            fs::create_dir_all(dir).map_err(|x| x.to_string())?;
        }
        let dest = if from.exists() {
            util::unique_path(from.parent().unwrap_or(Path::new(".")), &e.name)
        } else {
            from.to_path_buf()
        };
        util::move_file(to, &dest).map_err(|x| format!("Не удалось вернуть: {x}"))?;
        self.entries[idx].undone = true;
        self.exempt.insert(util::norm(&dest));
        self.entries[idx].from = dest.to_string_lossy().into_owned();
        self.rewrite();
        Ok(self.entries[idx].clone())
    }

    /// Снять защиту от сортировки с возвращённого файла.
    pub fn forget_exempt(&mut self, path: &str) {
        let n = util::norm(Path::new(path));
        self.exempt.remove(&n);
    }

    pub fn clear(&mut self) {
        // Отменённые записи оставляем: они защищают возвращённые файлы.
        self.entries.retain(|e| e.undone && Path::new(&e.from).exists());
        self.rewrite();
        self.rebuild_exempt();
    }

    pub fn count_since(&self, since_ms: i64) -> usize {
        self.entries.iter().rev().take_while(|e| e.time >= since_ms).filter(|e| !e.undone).count()
    }
}
