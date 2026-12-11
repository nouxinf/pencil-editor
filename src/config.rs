//! Settings store. Everything lives in one JSON file next to the user config.

use std::path::PathBuf;

use eframe::egui::{Key, Modifiers};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::commands::Cmd;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Shortcut {
    pub const fn ctrl(key: Key) -> Self {
        Self {
            key,
            ctrl: true,
            shift: false,
            alt: false,
        }
    }

    pub const fn ctrl_shift(key: Key) -> Self {
        Self {
            key,
            ctrl: true,
            shift: true,
            alt: false,
        }
    }

    pub fn matches(&self, key: Key, mods: &Modifiers) -> bool {
        self.key == key && self.ctrl == mods.command && self.shift == mods.shift && self.alt == mods.alt
    }

    pub fn label(&self) -> String {
        let mut text = String::new();
        if self.ctrl {
            text.push_str("Ctrl+");
        }
        if self.alt {
            text.push_str("Alt+");
        }
        if self.shift {
            text.push_str("Shift+");
        }
        text.push_str(self.key.name());
        text
    }
}

#[derive(Serialize, Deserialize)]
struct ShortcutData {
    key: String,
    ctrl: bool,
    shift: bool,
    alt: bool,
}

impl Serialize for Shortcut {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ShortcutData {
            key: self.key.name().to_owned(),
            ctrl: self.ctrl,
            shift: self.shift,
            alt: self.alt,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Shortcut {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let data = ShortcutData::deserialize(deserializer)?;
        let key = Key::from_name(&data.key).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown key \"{}\"", data.key))
        })?;
        Ok(Self {
            key,
            ctrl: data.ctrl,
            shift: data.shift,
            alt: data.alt,
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub binds: Vec<(Cmd, Option<Shortcut>)>,
    #[serde(default)]
    pub last_root: Option<PathBuf>,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default = "yes")]
    pub show_files: bool,
    #[serde(default = "yes")]
    pub show_terminal: bool,
}

fn default_font_size() -> f32 {
    13.0
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            binds: Vec::new(),
            last_root: None,
            font_size: default_font_size(),
            show_files: true,
            show_terminal: true,
        }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("Pencil"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(|dir| PathBuf::from(dir).join("Library/Application Support/Pencil"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|dir| PathBuf::from(dir).join(".config")))
            .map(|dir| dir.join("pencil"))
    }
}

/// Extra syntax files the user dropped in: `<config>/syntaxes/*.sublime-syntax`.
pub fn syntax_dir() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("syntaxes"))
}

fn config_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.json"))
}

impl Config {
    pub fn load() -> Self {
        let mut config = config_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<Config>(&text).ok())
            .unwrap_or_default();
        config.binds = merge_binds(std::mem::take(&mut config.binds));
        config.font_size = config.font_size.clamp(8.0, 32.0);
        config
    }

    pub fn save(&self) {
        let Some(path) = config_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// Keep every command in the list, and use the saved key bind when there is one.
pub fn merge_binds(saved: Vec<(Cmd, Option<Shortcut>)>) -> Vec<(Cmd, Option<Shortcut>)> {
    let mut binds: Vec<(Cmd, Option<Shortcut>)> = Cmd::ALL
        .iter()
        .map(|&cmd| (cmd, cmd.default_bind()))
        .collect();
    for (cmd, shortcut) in saved {
        if let Some(slot) = binds.iter_mut().find(|(known, _)| *known == cmd) {
            slot.1 = shortcut;
        }
    }
    binds
}

pub fn bind_command(binds: &mut [(Cmd, Option<Shortcut>)], cmd: Cmd, shortcut: Option<Shortcut>) {
    if let Some(slot) = binds.iter_mut().find(|(known, _)| *known == cmd) {
        slot.1 = shortcut;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_round_trip() {
        let shortcut = Shortcut::ctrl_shift(Key::P);
        let text = serde_json::to_string(&shortcut).unwrap();
        let back: Shortcut = serde_json::from_str(&text).unwrap();
        assert_eq!(shortcut, back);
    }

    #[test]
    fn saved_binds_keep_every_command() {
        let mut binds = merge_binds(Vec::new());
        assert_eq!(binds.len(), Cmd::ALL.len());

        bind_command(&mut binds, Cmd::Save, None);
        let merged = merge_binds(binds);
        let save = merged
            .iter()
            .find(|(cmd, _)| *cmd == Cmd::Save)
            .and_then(|(_, bind)| *bind);
        assert!(save.is_none());
    }
}
