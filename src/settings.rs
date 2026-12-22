//! Налаштування зберігаються в `settings.json` поруч із програмою.

use crate::parser::PROPS;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub league: String,
    /// Додати waystone під курсором.
    pub hotkey_add: String,
    /// Показати або сховати панель.
    pub hotkey_toggle: String,
    /// Твій акаунт (`Name` або `Name#1234`), щоб не порівнювати камінь із власними лотами.
    pub account: String,
    /// `securable` — миттєва купівля, `online` — продавець у грі, `any` — усі лоти.
    pub listing_status: String,
    pub compare_by: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            league: String::new(),
            hotkey_add: "Ctrl+Q".into(),
            hotkey_toggle: "Ctrl+Shift+Q".into(),
            account: String::new(),
            listing_status: "securable".into(),
            compare_by: PROPS.iter().filter(|p| p.on_by_default).map(|p| p.key.to_string()).collect(),
        }
    }
}

impl Settings {
    pub fn is_on(&self, key: &str) -> bool {
        self.compare_by.iter().any(|k| k == key)
    }

    pub fn toggle(&mut self, key: &str) {
        if self.is_on(key) {
            self.compare_by.retain(|k| k != key);
        } else {
            self.compare_by.push(key.to_string());
        }
    }

    fn path() -> Option<PathBuf> {
        Some(std::env::current_exe().ok()?.with_file_name("settings.json"))
    }

    /// Пошкоджений або відсутній файл — не помилка: беремо типові значення.
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or(std::io::ErrorKind::NotFound)?;
        std::fs::write(path, serde_json::to_string_pretty(self)?)
    }
}
