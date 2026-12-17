#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("QuietLedger")
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([860.0, 600.0])
            .with_icon(quietledger_desktop::ui::app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "QuietLedger",
        options,
        Box::new(|cc| Ok(Box::new(quietledger_desktop::QuietLedgerApp::new(cc)))),
    )
}
