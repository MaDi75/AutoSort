// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Поиск дубликатов: размер → хеш первых 64 КБ → полный хеш (xxh3-128).

use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use xxhash_rust::xxh3::{xxh3_128, Xxh3};

use crate::util;

#[derive(Serialize, Clone)]
pub struct DupFile {
    pub path: String,
    pub name: String,
    pub modified: i64,
}

#[derive(Serialize, Clone)]
pub struct Group {
    pub size: u64,
    pub files: Vec<DupFile>,
}

#[derive(Serialize, Clone)]
pub struct Progress {
    pub phase: String,
    pub done: u64,
    pub total: u64,
}

#[derive(Serialize)]
pub struct Result {
    pub groups: Vec<Group>,
    pub scanned: u64,
    pub wasted: u64,
    pub cancelled: bool,
}

const HEAD: usize = 64 * 1024;

pub fn scan(
    roots: &[String],
    min_size: u64,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result {
    let mut last = Instant::now();
    let mut tick = |p: Progress, force: bool| {
        if force || last.elapsed().as_millis() > 120 {
            last = Instant::now();
            progress(p);
        }
    };

    // 1. Обход
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut scanned = 0u64;
    let mut seen_roots = std::collections::HashSet::new();
    for root in roots {
        let rp = PathBuf::from(root);
        if !seen_roots.insert(util::norm(&rp)) {
            continue;
        }
        let mut stack = vec![rp];
        while let Some(dir) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                return Result { groups: vec![], scanned, wasted: 0, cancelled: true };
            }
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let Ok(meta) = e.metadata() else { continue };
                if meta.is_dir() {
                    if util::attrs(&meta) & util::ATTR_REPARSE == 0 {
                        stack.push(e.path());
                    }
                } else if meta.len() >= min_size.max(1) {
                    scanned += 1;
                    by_size.entry(meta.len()).or_default().push(e.path());
                }
            }
            tick(Progress { phase: "Обход папок".into(), done: scanned, total: 0 }, false);
        }
    }
    let candidates: Vec<(u64, Vec<PathBuf>)> = by_size.into_iter().filter(|(_, v)| v.len() > 1).collect();
    let total: u64 = candidates.iter().map(|(_, v)| v.len() as u64).sum();

    // 2. Хеш начала + 3. полный хеш
    let mut groups = vec![];
    let mut done = 0u64;
    for (size, files) in candidates {
        let mut by_head: HashMap<u128, Vec<PathBuf>> = HashMap::new();
        for f in files {
            if cancel.load(Ordering::Relaxed) {
                return Result { groups: vec![], scanned, wasted: 0, cancelled: true };
            }
            done += 1;
            tick(Progress { phase: "Сравнение файлов".into(), done, total }, false);
            if let Some(h) = head_hash(&f) {
                by_head.entry(h).or_default().push(f);
            }
        }
        for (_, same_head) in by_head.into_iter().filter(|(_, v)| v.len() > 1) {
            let mut by_full: HashMap<u128, Vec<PathBuf>> = HashMap::new();
            if size as usize <= HEAD {
                by_full.insert(0, same_head);
            } else {
                for f in same_head {
                    if cancel.load(Ordering::Relaxed) {
                        return Result { groups: vec![], scanned, wasted: 0, cancelled: true };
                    }
                    tick(Progress { phase: "Проверка содержимого".into(), done, total }, false);
                    if let Some(h) = full_hash(&f, cancel) {
                        by_full.entry(h).or_default().push(f);
                    }
                }
            }
            for (_, same) in by_full.into_iter().filter(|(_, v)| v.len() > 1) {
                let mut files: Vec<DupFile> = same
                    .into_iter()
                    .map(|p| {
                        let modified = fs::metadata(&p)
                            .and_then(|m| m.modified())
                            .map(|t| chrono::DateTime::<chrono::Local>::from(t).timestamp_millis())
                            .unwrap_or(0);
                        DupFile {
                            name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                            path: p.to_string_lossy().into_owned(),
                            modified,
                        }
                    })
                    .collect();
                files.sort_by_key(|f| f.modified);
                groups.push(Group { size, files });
            }
        }
    }
    tick(Progress { phase: "Готово".into(), done: total, total }, true);
    groups.sort_by(|a, b| (b.size * (b.files.len() as u64 - 1)).cmp(&(a.size * (a.files.len() as u64 - 1))));
    let wasted = groups.iter().map(|g| g.size * (g.files.len() as u64 - 1)).sum();
    Result { groups, scanned, wasted, cancelled: false }
}

fn head_hash(p: &PathBuf) -> Option<u128> {
    let mut f = File::open(p).ok()?;
    let mut buf = vec![0u8; HEAD];
    let mut n = 0;
    while n < HEAD {
        let r = f.read(&mut buf[n..]).ok()?;
        if r == 0 {
            break;
        }
        n += r;
    }
    Some(xxh3_128(&buf[..n]))
}

fn full_hash(p: &PathBuf, cancel: &AtomicBool) -> Option<u128> {
    let mut f = File::open(p).ok()?;
    let mut h = Xxh3::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let r = f.read(&mut buf).ok()?;
        if r == 0 {
            break;
        }
        h.update(&buf[..r]);
    }
    Some(h.digest128())
}
