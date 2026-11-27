// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Мелкие утилиты: время, glob-маски, атрибуты файлов, перемещение.

use std::fs;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub const ATTR_HIDDEN: u32 = 0x2;
pub const ATTR_SYSTEM: u32 = 0x4;
pub const ATTR_REPARSE: u32 = 0x400;

pub fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

/// Папка с данными приложения: %APPDATA%\AutoSort
/// Системная папка «Загрузки» (учитывает её перенос на другой диск).
pub fn downloads_dir() -> String {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};
    unsafe {
        let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null() {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            CoTaskMemFree(p as *const _);
            if !s.is_empty() {
                return s;
            }
        }
    }
    std::env::var("USERPROFILE").map(|p| format!("{p}\\Downloads")).unwrap_or_default()
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("AutoSort");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn log(msg: &str) {
    let path = data_dir().join("log.txt");
    if let Ok(m) = fs::metadata(&path) {
        if m.len() > 1024 * 1024 {
            let _ = fs::rename(&path, path.with_extension("old.txt"));
        }
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{}  {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), msg);
    }
}

/// Сравнение путей без учёта регистра и завершающих слэшей.
pub fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    s.trim_end_matches('\\').to_lowercase()
}

/// Glob-маска: `*` — любая последовательность, `?` — один символ. Без учёта регистра.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let s: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = si;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn attrs(meta: &fs::Metadata) -> u32 {
    meta.file_attributes()
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn set_hidden(p: &Path) {
    use windows_sys::Win32::Storage::FileSystem::{GetFileAttributesW, SetFileAttributesW};
    let w = wide(p);
    unsafe {
        let a = GetFileAttributesW(w.as_ptr());
        if a != u32::MAX {
            SetFileAttributesW(w.as_ptr(), a | ATTR_HIDDEN);
        }
    }
}

/// (всего, свободно) байт на томе, где лежит путь.
pub fn disk_space(p: &Path) -> (u64, u64) {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w = wide(p);
    let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
    unsafe {
        if GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut total_free) == 0 {
            return (0, 0);
        }
    }
    (total, free)
}

/// Файл занят другой программой (нельзя открыть эксклюзивно).
pub fn is_locked(p: &Path) -> bool {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(p)
        .is_err()
}

/// Свободное имя: «файл.txt», «файл (1).txt», «файл (2).txt»…
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let mut n = 1;
    loop {
        let cand = dir.join(format!("{stem} ({n}){ext}"));
        if !cand.exists() {
            return cand;
        }
        n += 1;
    }
}

/// Перемещение с запасным вариантом «копировать + удалить» между дисками.
pub fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(17) => {
            // ERROR_NOT_SAME_DEVICE
            fs::copy(from, to)?;
            fs::remove_file(from)
        }
        Err(e) => Err(e),
    }
}

pub fn reveal(path: &str) {
    let p = Path::new(path);
    let mut cmd = std::process::Command::new("explorer.exe");
    if p.is_file() {
        cmd.arg(format!("/select,{}", path));
    } else if p.exists() {
        cmd.arg(path);
    } else if let Some(parent) = p.parent() {
        cmd.arg(parent);
    }
    let _ = cmd.spawn();
}

pub fn open(path: &str) {
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

#[cfg(test)]
mod tests {
    use super::glob_match;
    #[test]
    fn globs() {
        assert!(glob_match("*.dem", "match.DEM"));
        assert!(glob_match("*.pmvault*", "x.pmvault.json"));
        assert!(glob_match("password*.csv", "Passwords export.csv"));
        assert!(glob_match("РУП*", "руп 403.docx"));
        assert!(!glob_match("*.dem", "match.dem.zst"));
        assert!(glob_match("a?c", "abc"));
    }
}
