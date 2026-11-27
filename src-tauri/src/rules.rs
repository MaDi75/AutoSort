// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Решение «куда положить файл» по имени.

use serde::Serialize;

use crate::config::Config;
use crate::util::glob_match;

#[derive(Serialize, Clone, Debug)]
pub struct Decision {
    pub folder: String,
    pub hidden: bool,
    /// Чем объясняется решение — показываем в интерфейсе.
    pub reason: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind")]
pub enum Verdict {
    #[serde(rename = "move")]
    Move(Decision),
    #[serde(rename = "skip")]
    Skip { reason: String },
}

pub fn evaluate(cfg: &Config, name: &str) -> Verdict {
    let lower = name.to_lowercase();
    let skip = |r: &str| Verdict::Skip { reason: r.to_string() };

    if lower.is_empty() {
        return skip("Пустое имя");
    }
    if lower == "desktop.ini" || lower == "thumbs.db" || lower.ends_with(".lnk") || lower.starts_with("~$") {
        return skip("Системный файл или ярлык — не трогаю");
    }
    for t in &cfg.temp_exts {
        if lower.ends_with(&format!(".{t}")) {
            return skip("Файл ещё скачивается");
        }
    }
    for g in &cfg.ignore {
        if glob_match(g, &lower) {
            return skip(&format!("В исключениях: {g}"));
        }
    }
    for r in cfg.name_rules.iter().filter(|r| r.enabled) {
        if let Some(p) = r.patterns.iter().find(|p| glob_match(p, &lower)) {
            return Verdict::Move(Decision {
                folder: r.folder.clone(),
                hidden: r.hidden,
                reason: format!("Правило по имени «{p}»"),
            });
        }
    }
    let Some((_, ext)) = lower.rsplit_once('.') else {
        return skip("Нет расширения — оставлю на месте");
    };
    for c in cfg.categories.iter().filter(|c| c.enabled) {
        if c.exts.iter().any(|e| e == ext) {
            return Verdict::Move(Decision {
                folder: c.folder.clone(),
                hidden: c.hidden,
                reason: format!("Расширение .{ext}"),
            });
        }
    }
    skip(&format!("Для .{ext} нет правила — оставлю на месте"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(cfg: &Config, n: &str) -> Option<String> {
        match evaluate(cfg, n) {
            Verdict::Move(d) => Some(d.folder),
            _ => None,
        }
    }

    #[test]
    fn defaults_match_old_script() {
        let c = Config::default();
        assert_eq!(folder(&c, "РУП 403.docx").as_deref(), Some("Документы\\Word"));
        assert_eq!(folder(&c, "match.dem.zst").as_deref(), Some("Демки CS2"));
        assert_eq!(folder(&c, "Passwords.csv").as_deref(), Some("_Пароли"));
        assert_eq!(folder(&c, "table.csv").as_deref(), Some("Документы\\Таблицы"));
        assert_eq!(folder(&c, "setup.exe.crdownload"), None);
        assert_eq!(folder(&c, "README"), None);
        assert_eq!(folder(&c, "desktop.ini"), None);
        assert_eq!(folder(&c, "x.unknownext"), None);
    }
}
