use eframe::egui;

pub struct Pencil {}

impl Pencil {
    pub fn new(_cc: &eframe::CreationContext<'_>, _path: Option<std::path::PathBuf>) -> Self {
        Self {}
    }
}

impl eframe::App for Pencil {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |_ui| {});
    }
}
