//! Commands are the only way actions happen in Pencil.
//!
//! Every command has a title, a default key bind and an entry in the command
//! bar. The UI never calls an action directly: it asks for a command instead.

use eframe::egui::Key;
use serde::{Deserialize, Serialize};

use crate::config::Shortcut;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Cmd {
    OpenFile,
    OpenFolder,
    Save,
    SaveAs,
    CloseTab,
    NextTab,
    PrevTab,
    RefreshTree,
    ToggleFilePanel,
    ToggleTerminal,
    FocusTerminal,
    ClearTerminal,
    RestartTerminal,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Palette,
    Keybinds,
    ResetKeybinds,
    Quit,
}

impl Cmd {
    pub const ALL: &'static [Cmd] = &[
        Cmd::Palette,
        Cmd::OpenFile,
        Cmd::OpenFolder,
        Cmd::Save,
        Cmd::SaveAs,
        Cmd::CloseTab,
        Cmd::NextTab,
        Cmd::PrevTab,
        Cmd::RefreshTree,
        Cmd::ToggleFilePanel,
        Cmd::ToggleTerminal,
        Cmd::FocusTerminal,
        Cmd::ClearTerminal,
        Cmd::RestartTerminal,
        Cmd::ZoomIn,
        Cmd::ZoomOut,
        Cmd::ZoomReset,
        Cmd::Undo,
        Cmd::Redo,
        Cmd::Cut,
        Cmd::Copy,
        Cmd::Paste,
        Cmd::SelectAll,
        Cmd::Keybinds,
        Cmd::ResetKeybinds,
        Cmd::Quit,
    ];

    /// The text the user sees in the command bar.
    pub fn title(self) -> &'static str {
        match self {
            Cmd::OpenFile => "File: Open file",
            Cmd::OpenFolder => "File: Open folder",
            Cmd::Save => "File: Save",
            Cmd::SaveAs => "File: Save as",
            Cmd::CloseTab => "File: Close tab",
            Cmd::NextTab => "View: Next tab",
            Cmd::PrevTab => "View: Previous tab",
            Cmd::RefreshTree => "File: Refresh tree",
            Cmd::ToggleFilePanel => "View: Toggle file panel",
            Cmd::ToggleTerminal => "View: Toggle terminal",
            Cmd::FocusTerminal => "Terminal: Focus",
            Cmd::ClearTerminal => "Terminal: Clear",
            Cmd::RestartTerminal => "Terminal: Restart",
            Cmd::ZoomIn => "View: Zoom in",
            Cmd::ZoomOut => "View: Zoom out",
            Cmd::ZoomReset => "View: Zoom reset",
            Cmd::Undo => "Edit: Undo",
            Cmd::Redo => "Edit: Redo",
            Cmd::Cut => "Edit: Cut",
            Cmd::Copy => "Edit: Copy",
            Cmd::Paste => "Edit: Paste",
            Cmd::SelectAll => "Edit: Select all",
            Cmd::Palette => "Command bar",
            Cmd::Keybinds => "Keybinds: Settings",
            Cmd::ResetKeybinds => "Keybinds: Reset all",
            Cmd::Quit => "App: Quit",
        }
    }

    pub fn default_bind(self) -> Option<Shortcut> {
        use Key::*;
        Some(match self {
            Cmd::OpenFile => Shortcut::ctrl(O),
            Cmd::OpenFolder => Shortcut::ctrl_shift(O),
            Cmd::Save => Shortcut::ctrl(S),
            Cmd::SaveAs => Shortcut::ctrl_shift(S),
            Cmd::CloseTab => Shortcut::ctrl(W),
            Cmd::NextTab => Shortcut::ctrl(Tab),
            Cmd::PrevTab => Shortcut::ctrl_shift(Tab),
            Cmd::RefreshTree => Shortcut::ctrl(R),
            Cmd::ToggleFilePanel => Shortcut::ctrl(B),
            Cmd::ToggleTerminal => Shortcut::ctrl(Backtick),
            Cmd::ZoomIn => Shortcut::ctrl(Plus),
            Cmd::ZoomOut => Shortcut::ctrl(Minus),
            Cmd::ZoomReset => Shortcut::ctrl(Num0),
            Cmd::Undo => Shortcut::ctrl(Z),
            Cmd::Redo => Shortcut::ctrl(Y),
            Cmd::Cut => Shortcut::ctrl(X),
            Cmd::Copy => Shortcut::ctrl(C),
            Cmd::Paste => Shortcut::ctrl(V),
            Cmd::SelectAll => Shortcut::ctrl(A),
            Cmd::Palette => Shortcut::ctrl_shift(P),
            Cmd::Keybinds => Shortcut::ctrl(K),
            Cmd::Quit => Shortcut::ctrl(Q),
            Cmd::FocusTerminal
            | Cmd::ClearTerminal
            | Cmd::RestartTerminal
            | Cmd::ResetKeybinds => return None,
        })
    }

    /// Commands that egui's text editor already handles by itself.
    pub fn is_text_edit(self) -> bool {
        matches!(
            self,
            Cmd::Undo
                | Cmd::Redo
                | Cmd::Cut
                | Cmd::Copy
                | Cmd::Paste
                | Cmd::SelectAll
        )
    }
}

/// True when every character of `needle` appears in `haystack` in order.
pub fn fuzzy_match(needle: &str, haystack: &str) -> bool {
    let needle = needle.to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let haystack = haystack.to_lowercase();
    let mut chars = haystack.chars();
    needle.chars().all(|want| chars.any(|c| c == want))
}
