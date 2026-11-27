// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Настройки и правила. Хранятся в %APPDATA%\AutoSort\config.json.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::util;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct WatchFolder {
    pub id: String,
    pub path: String,
    /// Куда раскладывать. Пусто — в подпапки этой же папки.
    pub target: String,
    pub enabled: bool,
}

impl Default for WatchFolder {
    fn default() -> Self {
        Self { id: new_id(), path: String::new(), target: String::new(), enabled: true }
    }
}

impl WatchFolder {
    pub fn target_root(&self) -> PathBuf {
        if self.target.trim().is_empty() {
            PathBuf::from(&self.path)
        } else {
            PathBuf::from(&self.target)
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Category {
    pub id: String,
    /// Относительный путь папки назначения, например «Документы\Word».
    pub folder: String,
    pub exts: Vec<String>,
    pub enabled: bool,
    pub hidden: bool,
}

impl Default for Category {
    fn default() -> Self {
        Self { id: new_id(), folder: String::new(), exts: vec![], enabled: true, hidden: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct NameRule {
    pub id: String,
    /// Маски имени файла (`*` и `?`), любая из них срабатывает.
    pub patterns: Vec<String>,
    pub folder: String,
    pub enabled: bool,
    pub hidden: bool,
}

impl Default for NameRule {
    fn default() -> Self {
        Self { id: new_id(), patterns: vec![], folder: String::new(), enabled: true, hidden: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub folders: Vec<WatchFolder>,
    pub name_rules: Vec<NameRule>,
    pub categories: Vec<Category>,
    /// Расширения недокачанных файлов — такие не трогаем.
    pub temp_exts: Vec<String>,
    /// Маски файлов, которые никогда не перемещаются.
    pub ignore: Vec<String>,
    /// Сколько секунд размер файла должен не меняться.
    pub settle_secs: u64,
    /// Интервал полной проверки папок.
    pub sweep_secs: u64,
    pub start_minimized: bool,
    /// Проверять обновления на GitHub.
    pub check_updates: bool,
    /// system | light | dark
    pub theme: String,
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static C: AtomicU64 = AtomicU64::new(0);
    format!("{:x}{:x}", util::now_ms(), C.fetch_add(1, Ordering::Relaxed))
}

fn cat(folder: &str, exts: &str) -> Category {
    Category {
        folder: folder.into(),
        exts: exts.split_whitespace().map(String::from).collect(),
        ..Default::default()
    }
}

impl Default for Config {
    fn default() -> Self {
        let downloads = default_downloads();
        Self {
            enabled: true,
            folders: vec![WatchFolder { path: downloads, ..Default::default() }],
            name_rules: vec![
                NameRule {
                    patterns: ["*.pmvault*", "password*.csv", "password*.json", "пароли*.csv", "пароли*.json"]
                        .map(String::from)
                        .to_vec(),
                    folder: "_Пароли".into(),
                    hidden: true,
                    ..Default::default()
                },
                NameRule {
                    patterns: ["*.dem", "*.dem.zst", "*.dem.bz2", "*.dem.gz"].map(String::from).to_vec(),
                    folder: "Демки CS2".into(),
                    ..Default::default()
                },
            ],
            categories: vec![
                cat("Документы\\Word", "doc docx odt rtf"),
                cat("Документы\\PDF", "pdf djvu epub"),
                cat("Документы\\Таблицы", "xls xlsx csv ods"),
                cat("Документы\\Презентации", "ppt pptx odp"),
                cat("Документы\\Текст", "txt md log"),
                cat("Картинки", "png jpg jpeg webp gif bmp svg ico heic tiff psd"),
                cat("Видео", "mp4 mkv avi mov webm wmv flv m4v"),
                cat("Музыка", "mp3 wav flac ogg m4a aac opus"),
                cat("Архивы", "zip rar 7z tar gz zst iso"),
                cat("Программы", "exe msi msix appx bat cmd"),
                cat("Minecraft", "jar mrpack mcpack mcworld mcaddon litematic schem"),
                cat("3D-модели", "stl glb gltf obj fbx 3mf blend"),
                cat("Торренты", "torrent"),
                cat("Веб", "html htm mhtml"),
                cat("Код", "json js ts py ps1 css xml yml yaml ini cfg"),
                cat("Шрифты", "ttf otf woff woff2"),
            ],
            temp_exts: ["crdownload", "part", "opdownload", "tmp", "download", "partial"]
                .map(String::from)
                .to_vec(),
            ignore: vec![],
            settle_secs: 3,
            sweep_secs: 60,
            start_minimized: false,
            check_updates: true,
            theme: "system".into(),
        }
    }
}

fn default_downloads() -> String {
    util::downloads_dir()
}

fn path() -> PathBuf {
    util::data_dir().join("config.json")
}

pub fn load() -> Config {
    match fs::read_to_string(path()) {
        Ok(s) => serde_json::from_str::<Config>(s.trim_start_matches('\u{feff}')).unwrap_or_else(|e| {
            util::log(&format!("config.json повреждён ({e}), сохраняю копию и беру стандартные правила"));
            let _ = fs::copy(path(), util::data_dir().join("config.broken.json"));
            Config::default()
        }),
        Err(_) => {
            let c = Config::default();
            let _ = save(&c);
            c
        }
    }
}

pub fn save(c: &Config) -> Result<(), String> {
    let s = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    let tmp = path().with_extension("json.tmp");
    fs::write(&tmp, s).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path()).map_err(|e| e.to_string())
}

/// Чистим то, что пришло из интерфейса: пробелы, точки, регистр, дубли.
pub fn normalize(mut c: Config) -> Result<Config, String> {
    let clean_folder = |s: &str| s.trim().replace('/', "\\").trim_matches('\\').to_string();
    for f in &mut c.folders {
        f.path = f.path.trim().trim_end_matches('\\').to_string();
        f.target = f.target.trim().trim_end_matches('\\').to_string();
        if f.id.is_empty() {
            f.id = new_id();
        }
    }
    c.folders.retain(|f| !f.path.is_empty());
    for r in &mut c.name_rules {
        r.folder = clean_folder(&r.folder);
        r.patterns = r.patterns.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
        if r.id.is_empty() {
            r.id = new_id();
        }
    }
    for k in &mut c.categories {
        k.folder = clean_folder(&k.folder);
        let mut exts: Vec<String> = k
            .exts
            .iter()
            .map(|e| e.trim().trim_start_matches('.').to_lowercase())
            .filter(|e| !e.is_empty())
            .collect();
        exts.dedup();
        let mut seen = std::collections::HashSet::new();
        exts.retain(|e| seen.insert(e.clone()));
        k.exts = exts;
        if k.id.is_empty() {
            k.id = new_id();
        }
    }
    for r in &c.name_rules {
        if r.folder.is_empty() {
            return Err("У правила по имени не указана папка".into());
        }
        if r.folder.contains("..") {
            return Err(format!("Недопустимая папка «{}»", r.folder));
        }
    }
    for k in &c.categories {
        if k.folder.is_empty() {
            return Err("У категории не указана папка".into());
        }
        if k.folder.contains("..") {
            return Err(format!("Недопустимая папка «{}»", k.folder));
        }
    }
    c.temp_exts = c
        .temp_exts
        .iter()
        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
        .filter(|e| !e.is_empty())
        .collect();
    c.ignore = c.ignore.iter().map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect();
    c.settle_secs = c.settle_secs.clamp(1, 120);
    c.sweep_secs = c.sweep_secs.clamp(10, 3600);
    if !matches!(c.theme.as_str(), "system" | "light" | "dark") {
        c.theme = "system".into();
    }
    Ok(c)
}
