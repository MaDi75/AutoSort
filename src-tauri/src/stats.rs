// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Статистика: сколько места занимают категории, самые большие файлы, диск.

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::config::Config;
use crate::history::Entry;
use crate::util;

#[derive(Serialize, Default, Clone)]
pub struct Bucket {
    pub folder: String,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Serialize, Clone)]
pub struct BigFile {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    pub modified: i64,
}

#[derive(Serialize)]
pub struct RootStats {
    pub path: String,
    pub total_files: u64,
    pub total_bytes: u64,
    /// Категории + «Не разложено» (корень) + «Другие папки».
    pub buckets: Vec<Bucket>,
    pub largest: Vec<BigFile>,
    pub disk_total: u64,
    pub disk_free: u64,
}

#[derive(Serialize)]
pub struct Day {
    pub day: String,
    pub count: u64,
    pub bytes: u64,
}

#[derive(Serialize)]
pub struct Stats {
    pub roots: Vec<RootStats>,
    pub days: Vec<Day>,
    pub by_folder: Vec<Bucket>,
}

pub const UNSORTED: &str = "__unsorted";
pub const OTHER: &str = "__other";

pub fn compute(cfg: &Config, history: &[Entry]) -> Stats {
    let mut cats: Vec<String> = cfg
        .categories
        .iter()
        .map(|c| c.folder.clone())
        .chain(cfg.name_rules.iter().map(|r| r.folder.clone()))
        .collect();
    cats.sort();
    cats.dedup();
    // Длинные пути первыми — чтобы «Документы\Word» побеждал «Документы».
    cats.sort_by_key(|c| std::cmp::Reverse(c.len()));
    let cats_lower: Vec<(String, String)> = cats.iter().map(|c| (c.to_lowercase(), c.clone())).collect();

    let mut seen_roots = std::collections::HashSet::new();
    let mut roots = vec![];
    for f in cfg.folders.iter().filter(|f| f.enabled) {
        let root = f.target_root();
        if !seen_roots.insert(util::norm(&root)) || !root.is_dir() {
            continue;
        }
        roots.push(scan_root(&root, &cats_lower));
    }

    // Перемещения по дням за 30 дней
    let today = chrono::Local::now().date_naive();
    let mut days: Vec<Day> = (0..30)
        .rev()
        .map(|i| Day { day: (today - chrono::Duration::days(i)).format("%Y-%m-%d").to_string(), count: 0, bytes: 0 })
        .collect();
    let idx: HashMap<String, usize> = days.iter().enumerate().map(|(i, d)| (d.day.clone(), i)).collect();
    let mut by_folder: HashMap<String, Bucket> = HashMap::new();
    for e in history.iter().filter(|e| !e.undone) {
        let Some(dt) = chrono::DateTime::from_timestamp_millis(e.time) else { continue };
        let d = dt.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
        if let Some(&i) = idx.get(&d) {
            days[i].count += 1;
            days[i].bytes += e.size;
        }
        let b = by_folder.entry(e.folder.clone()).or_insert_with(|| Bucket { folder: e.folder.clone(), ..Default::default() });
        b.files += 1;
        b.bytes += e.size;
    }
    let mut by_folder: Vec<Bucket> = by_folder.into_values().collect();
    by_folder.sort_by(|a, b| b.files.cmp(&a.files));

    Stats { roots, days, by_folder }
}

fn scan_root(root: &Path, cats: &[(String, String)]) -> RootStats {
    let mut buckets: HashMap<String, Bucket> = HashMap::new();
    let mut largest: Vec<BigFile> = vec![];
    let (mut total_files, mut total_bytes) = (0u64, 0u64);

    let mut stack: Vec<(std::path::PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if meta.is_dir() {
                if util::attrs(&meta) & util::ATTR_REPARSE != 0 {
                    continue;
                }
                let r = if rel.is_empty() { name } else { format!("{rel}\\{name}") };
                stack.push((e.path(), r));
                continue;
            }
            let len = meta.len();
            total_files += 1;
            total_bytes += len;
            let key = if rel.is_empty() {
                UNSORTED.to_string()
            } else {
                let rl = rel.to_lowercase();
                cats.iter()
                    .find(|(cl, _)| rl == *cl || rl.starts_with(&format!("{cl}\\")))
                    .map(|(_, c)| c.clone())
                    .unwrap_or_else(|| OTHER.to_string())
            };
            let b = buckets.entry(key.clone()).or_insert_with(|| Bucket { folder: key, ..Default::default() });
            b.files += 1;
            b.bytes += len;

            if largest.len() < 25 || len > largest.last().map(|f| f.bytes).unwrap_or(0) {
                let modified = meta
                    .modified()
                    .ok()
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).timestamp_millis())
                    .unwrap_or(0);
                largest.push(BigFile { path: e.path().to_string_lossy().into_owned(), name, bytes: len, modified });
                largest.sort_by(|a, b| b.bytes.cmp(&a.bytes));
                largest.truncate(25);
            }
        }
    }
    let mut buckets: Vec<Bucket> = buckets.into_values().collect();
    buckets.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    let (disk_total, disk_free) = util::disk_space(root);
    RootStats {
        path: root.to_string_lossy().into_owned(),
        total_files,
        total_bytes,
        buckets,
        largest,
        disk_total,
        disk_free,
    }
}
