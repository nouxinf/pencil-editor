//! File tree. Folders load their children only when the user opens them.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};

pub struct FileTree {
    root: Option<PathBuf>,
    entries: Vec<Entry>,
}

struct Entry {
    path: PathBuf,
    name: String,
    is_dir: bool,
    children: Option<Vec<Entry>>,
}

impl FileTree {
    pub fn new() -> Self {
        Self {
            root: None,
            entries: Vec::new(),
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn set_root(&mut self, path: PathBuf) {
        self.entries = read_dir(&path);
        self.root = Some(path);
    }

    pub fn refresh(&mut self) {
        if let Some(root) = self.root.clone() {
            self.entries = read_dir(&root);
        }
    }

    /// Draw the tree and return the file the user clicked.
    pub fn show(&mut self, ui: &mut egui::Ui, selected: Option<&Path>) -> Option<PathBuf> {
        egui::ScrollArea::vertical()
            .id_salt("file_tree")
            .auto_shrink([false, false])
            .show(ui, |ui| show_entries(ui, &mut self.entries, selected))
            .inner
    }
}

fn show_entries(
    ui: &mut egui::Ui,
    entries: &mut [Entry],
    selected: Option<&Path>,
) -> Option<PathBuf> {
    let mut clicked = None;
    for entry in entries {
        if entry.is_dir {
            let id = ui.make_persistent_id(("folder", &entry.path));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                .show_header(ui, |ui| {
                    ui.label(RichText::new(&entry.name).size(13.0));
                })
                .body(|ui| {
                    if entry.children.is_none() {
                        entry.children = Some(read_dir(&entry.path));
                    }
                    if let Some(children) = entry.children.as_mut() {
                        if let Some(path) = show_entries(ui, children, selected) {
                            clicked = Some(path);
                        }
                    }
                });
        } else {
            let is_selected = selected == Some(entry.path.as_path());
            if ui
                .selectable_label(is_selected, RichText::new(&entry.name).size(13.0))
                .clicked()
            {
                clicked = Some(entry.path.clone());
            }
        }
    }
    clicked
}

fn read_dir(path: &Path) -> Vec<Entry> {
    let Ok(reader) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = reader
        .filter_map(|item| item.ok())
        .filter(|item| item.file_name() != ".git")
        .map(|item| {
            let path = item.path();
            let is_dir = path.is_dir();
            Entry {
                name: item.file_name().to_string_lossy().to_string(),
                path,
                is_dir,
                children: None,
            }
        })
        .collect();

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries
}
