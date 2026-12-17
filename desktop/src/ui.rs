//! egui user interface: three views (New report, Report, Settings).
//!
//! The UI is one struct with plain state. The network work runs on a worker
//! thread and sends small messages back through a channel, so the window
//! stays responsive while transfers and prices are fetched.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::CreationContext;

use crate::chains::{ChainId, CHAINS};
use crate::data::{detect_trades, fetch_transfers};
use crate::export::{report_to_csv, report_to_pdf};
use crate::fonts;
use crate::license::{verify_license, LicenseStatus};
use crate::net::Http;
use crate::pricing::{fetch_prices, PriceTable};
use crate::storage::{
    list_saved_reports, load_report_file, load_settings, report_file_label, save_report,
    save_settings, write_export, AppPaths, SavedReport, Settings, ThemePref,
};
use crate::tax::{build_report, TradeRow};
use crate::util::{
    format_signed_usd, format_usd, is_valid_address, mask_key, short_addr,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    NewReport,
    Report,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortKey {
    Date,
    Sold,
    Received,
    Value,
    Basis,
    Gain,
}

struct RunState {
    percent: u8,
    message: String,
    rx: Receiver<RunMsg>,
}

enum RunMsg {
    Progress(u8, String),
    Done(Box<SavedReport>),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeKind {
    Info,
    Error,
}

/// The desktop app state.
pub struct QuietLedgerApp {
    paths: AppPaths,
    settings: Settings,
    view: View,
    address: String,
    chain: ChainId,
    run: Option<RunState>,
    saved: Option<SavedReport>,
    sort: SortKey,
    sort_desc: bool,
    year_filter: Option<i32>,
    notice: Option<(NoticeKind, String)>,
    saved_files: Vec<PathBuf>,
    load_path: String,
    license_status: LicenseStatus,
    ui_font_label: String,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ok_color(ui: &egui::Ui) -> egui::Color32 {
    if ui.visuals().dark_mode {
        egui::Color32::from_rgb(74, 222, 128)
    } else {
        egui::Color32::from_rgb(15, 122, 74)
    }
}

fn bad_color(ui: &egui::Ui) -> egui::Color32 {
    if ui.visuals().dark_mode {
        egui::Color32::from_rgb(248, 113, 113)
    } else {
        egui::Color32::from_rgb(180, 35, 24)
    }
}

fn warn_color(ui: &egui::Ui) -> egui::Color32 {
    if ui.visuals().dark_mode {
        egui::Color32::from_rgb(243, 211, 138)
    } else {
        egui::Color32::from_rgb(140, 96, 0)
    }
}

fn term_label(t: &TradeRow) -> String {
    let mut parts: Vec<String> = Vec::new();
    if t.short_term_gain.abs() > 0.005 {
        parts.push(format!("ST {}", format_signed_usd(t.short_term_gain)));
    }
    if t.long_term_gain.abs() > 0.005 {
        parts.push(format!("LT {}", format_signed_usd(t.long_term_gain)));
    }
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(" / ")
    }
}

fn sort_rows(rows: &mut [&TradeRow], key: SortKey, desc: bool) {
    rows.sort_by(|a, b| {
        let ord = match key {
            SortKey::Date => a.timestamp.cmp(&b.timestamp),
            SortKey::Sold => a.sold.to_lowercase().cmp(&b.sold.to_lowercase()),
            SortKey::Received => a.received.to_lowercase().cmp(&b.received.to_lowercase()),
            SortKey::Value => a
                .value_usd
                .partial_cmp(&b.value_usd)
                .unwrap_or(std::cmp::Ordering::Equal),
            SortKey::Basis => a
                .cost_basis_usd
                .partial_cmp(&b.cost_basis_usd)
                .unwrap_or(std::cmp::Ordering::Equal),
            SortKey::Gain => a
                .gain_loss
                .partial_cmp(&b.gain_loss)
                .unwrap_or(std::cmp::Ordering::Equal),
        };
        let ord = ord.then_with(|| a.timestamp.cmp(&b.timestamp));
        if desc {
            ord.reverse()
        } else {
            ord
        }
    });
}

/// Window icon, drawn as a small teal rounded square with a white "Q".
pub fn app_icon() -> egui::IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let teal = [15u8, 118, 110, 255];
    let white = [255u8, 255, 255, 255];
    let corner = 14.0f32;
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let cx = fx.clamp(corner, size as f32 - corner);
            let cy = fy.clamp(corner, size as f32 - corner);
            if (fx - cx).powi(2) + (fy - cy).powi(2) > corner * corner {
                continue;
            }
            let dx = fx - 32.0;
            let dy = fy - 30.0;
            let dist = (dx * dx + dy * dy).sqrt();
            let ring = (dist - 14.0).abs() <= 2.6;
            let (ax, ay, bx, by) = (38.0f32, 37.0f32, 48.0f32, 47.0f32);
            let vx = bx - ax;
            let vy = by - ay;
            let t = (((fx - ax) * vx + (fy - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
            let px = ax + t * vx;
            let py = ay + t * vy;
            let tail = ((fx - px).powi(2) + (fy - py).powi(2)).sqrt() <= 2.8;
            let color = if ring || tail { white } else { teal };
            let i = ((y * size + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&color);
        }
    }
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

impl QuietLedgerApp {
    pub fn new(cc: &CreationContext<'_>) -> Self {
        let ui_font_label = fonts::install_fonts(&cc.egui_ctx);
        let paths = AppPaths::discover();
        let (settings, warn) = load_settings(&paths);
        let mut app = Self::with_parts(paths, settings, ui_font_label);
        if let Some(w) = warn {
            app.notice = Some((NoticeKind::Info, w));
        }
        app
    }

    fn with_parts(paths: AppPaths, settings: Settings, ui_font_label: String) -> Self {
        let license_status = verify_license(&settings.license_key);
        let saved_files = list_saved_reports(&paths);
        QuietLedgerApp {
            paths,
            settings,
            view: View::NewReport,
            address: String::new(),
            chain: ChainId::Ethereum,
            run: None,
            saved: None,
            sort: SortKey::Date,
            sort_desc: true,
            year_filter: None,
            notice: None,
            saved_files,
            load_path: String::new(),
            license_status,
            ui_font_label,
        }
    }

    fn save_settings_now(&mut self) {
        match save_settings(&self.paths, &self.settings) {
            Ok(path) => {
                self.notice = Some((
                    NoticeKind::Info,
                    format!("Settings saved: {}", path.display()),
                ))
            }
            Err(e) => self.notice = Some((NoticeKind::Error, e)),
        }
    }

    fn load_saved(&mut self, path: &Path) {
        match load_report_file(path) {
            Ok(saved) => {
                self.saved = Some(saved);
                self.view = View::Report;
                self.year_filter = None;
                self.sort = SortKey::Date;
                self.sort_desc = true;
                self.notice = Some((
                    NoticeKind::Info,
                    format!("Loaded {}", path.display()),
                ));
            }
            Err(e) => self.notice = Some((NoticeKind::Error, e)),
        }
    }

    fn start_run(&mut self, ctx: &egui::Context) {
        if !is_valid_address(&self.address) {
            self.notice = Some((
                NoticeKind::Error,
                "Enter a valid address: 0x followed by 40 hex characters.".to_string(),
            ));
            return;
        }
        let address = self.address.trim().to_lowercase();
        let chain = self.chain;
        let settings = self.settings.clone();
        let (tx, rx) = channel();
        self.run = Some(RunState {
            percent: 2,
            message: "Starting...".to_string(),
            rx,
        });
        self.notice = None;
        let repaint_ctx = ctx.clone();
        std::thread::spawn(move || {
            let http = Http::new();
            let result = (|| -> Result<SavedReport, String> {
                let _ = tx.send(RunMsg::Progress(8, "Fetching normal transfers...".to_string()));
                let (normal, tokens) =
                    fetch_transfers(&http, chain, &address, &settings.blockscout_api_key)?;
                let _ = tx.send(RunMsg::Progress(
                    30,
                    format!(
                        "Found {} normal transfers and {} token transfers. Finding swaps...",
                        normal.len(),
                        tokens.len()
                    ),
                ));
                let raw = detect_trades(&address, chain, &normal, &tokens);
                let report = if raw.is_empty() {
                    let mut r = build_report(&[], &PriceTable::new());
                    r.notes.push(
                        "No swaps were found for this wallet. Only swaps count as trades."
                            .to_string(),
                    );
                    r
                } else {
                    let _ = tx.send(RunMsg::Progress(
                        40,
                        format!("Found {} swaps. Getting USD prices...", raw.len()),
                    ));
                    let (prices, price_errors) = fetch_prices(
                        &http,
                        chain,
                        &raw,
                        &settings.price_api(),
                        &settings.price_api_key,
                        &mut |done, total| {
                            let pct = 40 + ((done * 50 / total.max(1)) as u8);
                            let _ = tx.send(RunMsg::Progress(
                                pct.min(90),
                                format!("Getting USD prices ({} of {})...", done, total),
                            ));
                        },
                    );
                    let _ =
                        tx.send(RunMsg::Progress(92, "Matching coins with FIFO...".to_string()));
                    let mut r = build_report(&raw, &prices);
                    if price_errors > 0 {
                        r.notes.push(format!(
                            "{} price request(s) failed. Some values may be $0. Try again in a minute.",
                            price_errors
                        ));
                    }
                    r
                };
                let _ = tx.send(RunMsg::Progress(100, "Report ready.".to_string()));
                Ok(SavedReport::new(&address, chain, report, now_unix()))
            })();
            let _ = match result {
                Ok(saved) => tx.send(RunMsg::Done(Box::new(saved))),
                Err(e) => tx.send(RunMsg::Failed(e)),
            };
            repaint_ctx.request_repaint();
        });
    }

    fn poll_run(&mut self, ctx: &egui::Context) {
        let mut finished: Option<Result<SavedReport, String>> = None;
        if let Some(run) = &mut self.run {
            loop {
                match run.rx.try_recv() {
                    Ok(RunMsg::Progress(p, m)) => {
                        run.percent = p;
                        run.message = m;
                    }
                    Ok(RunMsg::Done(saved)) => {
                        finished = Some(Ok(*saved));
                        break;
                    }
                    Ok(RunMsg::Failed(e)) => {
                        finished = Some(Err(e));
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = Some(Err(
                            "The worker stopped before the report was ready.".to_string()
                        ));
                        break;
                    }
                }
            }
        }
        if finished.is_some() {
            self.run = None;
        }
        if let Some(result) = finished {
            match result {
                Ok(saved) => {
                    self.saved = Some(saved);
                    self.view = View::Report;
                    self.year_filter = None;
                    self.sort = SortKey::Date;
                    self.sort_desc = true;
                    self.notice = Some((
                        NoticeKind::Info,
                        "Report ready. Review it, then save or export.".to_string(),
                    ));
                }
                Err(e) => self.notice = Some((NoticeKind::Error, e)),
            }
        }
        if self.run.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let pref = match self.settings.theme {
            ThemePref::System => egui::ThemePreference::System,
            ThemePref::Light => egui::ThemePreference::Light,
            ThemePref::Dark => egui::ThemePreference::Dark,
        };
        ctx.set_theme(pref);
    }

    /// Draw one frame. Public so layout tests can run the UI headless at different scales.
    pub fn ui(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| self.top_bar(ui));
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| self.status_bar(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.view {
                    View::NewReport => self.new_report_view(ui),
                    View::Report => self.report_view(ui),
                    View::Settings => self.settings_view(ui),
                });
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("QuietLedger").size(20.0).strong());
            ui.add_space(12.0);
            for (view, label) in [
                (View::NewReport, "New report"),
                (View::Report, "Report"),
                (View::Settings, "Settings"),
            ] {
                if ui.selectable_label(self.view == view, label).clicked() {
                    self.view = view;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match &self.license_status {
                    LicenseStatus::Valid { .. } => {
                        ui.colored_label(ok_color(ui), "Licensed");
                    }
                    _ => {
                        ui.colored_label(warn_color(ui), "Unlicensed");
                    }
                }
            });
        });
        ui.add_space(6.0);
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if let Some((kind, msg)) = &self.notice {
            let color = match kind {
                NoticeKind::Info => ui.visuals().text_color(),
                NoticeKind::Error => bad_color(ui),
            };
            ui.colored_label(color, msg);
        } else {
            ui.weak("No account. No backend. No telemetry.");
        }
        ui.add_space(4.0);
    }

    fn new_report_view(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("New report").size(24.0).strong());
        ui.label(
            "Paste an Ethereum wallet address. QuietLedger reads public transfers, finds swaps, gets USD prices, and builds a FIFO tax report on this machine.",
        );
        ui.add_space(10.0);

        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Wallet address").strong());
            ui.add(
                egui::TextEdit::singleline(&mut self.address)
                    .hint_text("0x... (40 hex characters)")
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Chain").strong());
                egui::ComboBox::from_id_salt("chain_picker")
                    .selected_text(format!(
                        "{} ({})",
                        self.chain.name(),
                        self.chain.native_symbol()
                    ))
                    .show_ui(ui, |ui| {
                        for c in CHAINS {
                            ui.selectable_value(
                                &mut self.chain,
                                c.id,
                                format!("{} ({})", c.name, c.native_symbol),
                            );
                        }
                    });
                ui.add_space(12.0);
                let running = self.run.is_some();
                if ui
                    .add_enabled(
                        !running,
                        egui::Button::new(egui::RichText::new("Run report").strong()),
                    )
                    .clicked()
                {
                    self.start_run(ui.ctx());
                }
                if running {
                    ui.spinner();
                }
            });
            if let Some(run) = &self.run {
                ui.add_space(10.0);
                ui.add(
                    egui::ProgressBar::new(run.percent as f32 / 100.0)
                        .show_percentage()
                        .desired_width(ui.available_width()),
                );
                ui.label(&run.message);
            }
        });

        ui.add_space(12.0);
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Saved reports").strong());
            if self.saved_files.is_empty() {
                ui.weak(
                    "No saved reports yet. Reports you save are kept as JSON files in your data folder.",
                );
            } else {
                let files = self.saved_files.clone();
                for path in files {
                    ui.horizontal(|ui| {
                        if ui.button("Load").clicked() {
                            self.load_saved(&path);
                        }
                        ui.monospace(report_file_label(&path));
                    });
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 100.0).max(140.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.load_path)
                        .hint_text("Path to a saved report .json file")
                        .desired_width(width),
                );
                if ui.button("Load path").clicked() {
                    let path = PathBuf::from(self.load_path.trim());
                    self.load_saved(&path);
                }
            });
        });

        ui.add_space(10.0);
        ui.weak(
            "Privacy: the wallet address goes only to the public data and price APIs. No account, no backend, no telemetry. Reports stay on this machine.",
        );
    }

    fn report_view(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let Some(saved) = self.saved.clone() else {
            ui.label(egui::RichText::new("Report").size(24.0).strong());
            ui.label("No report yet. Open New report, paste a wallet address, and press Run report.");
            if ui.button("Go to New report").clicked() {
                self.view = View::NewReport;
            }
            return;
        };
        let licensed = self.license_status.is_valid();
        let full = saved.report.for_year(self.year_filter);

        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Report").size(24.0).strong());
            ui.monospace(format!(
                "{}  |  {}  |  {}",
                saved.chain.name(),
                short_addr(&saved.address),
                crate::util::datetime_from_unix(saved.saved_at)
            ));
        });
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            if ui.button("Save JSON").clicked() {
                match save_report(&self.paths, &saved) {
                    Ok(p) => {
                        self.saved_files = list_saved_reports(&self.paths);
                        self.notice =
                            Some((NoticeKind::Info, format!("Saved report: {}", p.display())));
                    }
                    Err(e) => self.notice = Some((NoticeKind::Error, e)),
                }
            }
            if ui
                .add_enabled(licensed, egui::Button::new("Export CSV"))
                .clicked()
            {
                let csv = report_to_csv(
                    &saved.report,
                    &saved.address,
                    saved.chain.name(),
                    now_unix(),
                );
                match write_export(&self.paths, "csv", &saved, csv.as_bytes()) {
                    Ok(p) => {
                        self.notice = Some((NoticeKind::Info, format!("CSV saved: {}", p.display())))
                    }
                    Err(e) => self.notice = Some((NoticeKind::Error, e)),
                }
            }
            if ui
                .add_enabled(licensed, egui::Button::new("Export PDF"))
                .clicked()
            {
                let pdf = report_to_pdf(
                    &saved.report,
                    &saved.address,
                    saved.chain.name(),
                    now_unix(),
                );
                match write_export(&self.paths, "pdf", &saved, &pdf) {
                    Ok(p) => {
                        self.notice = Some((NoticeKind::Info, format!("PDF saved: {}", p.display())))
                    }
                    Err(e) => self.notice = Some((NoticeKind::Error, e)),
                }
            }
            if ui.button("New report").clicked() {
                self.view = View::NewReport;
            }
        });

        if !licensed {
            ui.add_space(6.0);
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.colored_label(
                    warn_color(ui),
                    "Preview mode: summary cards and the first 5 trades are shown. Enter a valid license key in Settings to see all trades and export CSV or PDF.",
                );
                if ui.button("Open Settings").clicked() {
                    self.view = View::Settings;
                }
            });
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            card(ui, "Total gain", &format_usd(full.total_profit), Some(ok_color(ui)));
            card(ui, "Total loss", &format_usd(full.total_loss), Some(bad_color(ui)));
            card(
                ui,
                "Short-term",
                &format_signed_usd(full.short_term_gain),
                None,
            );
            card(
                ui,
                "Long-term",
                &format_signed_usd(full.long_term_gain),
                None,
            );
            card(ui, "Fees", &format_usd(full.total_fees), None);
            card(ui, "Trades", &full.trade_count.to_string(), None);
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Year").strong());
            let years = saved.report.years();
            let current = self
                .year_filter
                .map(|y| y.to_string())
                .unwrap_or_else(|| "All years".to_string());
            egui::ComboBox::from_id_salt("year_filter")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.year_filter.is_none(), "All years")
                        .clicked()
                    {
                        self.year_filter = None;
                    }
                    for y in years {
                        if ui
                            .selectable_label(self.year_filter == Some(y), y.to_string())
                            .clicked()
                        {
                            self.year_filter = Some(y);
                        }
                    }
                });
            ui.weak(format!("{} trade(s) shown", full.trade_count));
        });

        ui.add_space(6.0);
        let mut rows: Vec<&TradeRow> = full.trades.iter().collect();
        sort_rows(&mut rows, self.sort, self.sort_desc);
        let visible = if licensed { rows.len() } else { rows.len().min(5) };

        egui::ScrollArea::horizontal()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("trades_table")
                    .striped(true)
                    .num_columns(7)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        let headers: [(SortKey, &str); 6] = [
                            (SortKey::Date, "Date"),
                            (SortKey::Sold, "Sold asset"),
                            (SortKey::Received, "Received asset"),
                            (SortKey::Value, "USD value"),
                            (SortKey::Basis, "Cost basis"),
                            (SortKey::Gain, "Gain / loss"),
                        ];
                        for (key, label) in headers {
                            let arrow = if self.sort == key {
                                if self.sort_desc {
                                    " v"
                                } else {
                                    " ^"
                                }
                            } else {
                                ""
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(format!("{}{}", label, arrow)).strong(),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Click to sort")
                                .clicked()
                            {
                                if self.sort == key {
                                    self.sort_desc = !self.sort_desc;
                                } else {
                                    self.sort = key;
                                    self.sort_desc = matches!(
                                        key,
                                        SortKey::Date
                                            | SortKey::Value
                                            | SortKey::Basis
                                            | SortKey::Gain
                                    );
                                }
                            }
                        }
                        ui.label(egui::RichText::new("Term").strong());
                        ui.end_row();

                        for t in rows.iter().take(visible) {
                            ui.label(&t.date);
                            ui.label(&t.sold);
                            ui.label(&t.received);
                            ui.label(format_usd(t.value_usd));
                            ui.label(format_usd(t.cost_basis_usd));
                            let color = if t.gain_loss >= 0.0 {
                                ok_color(ui)
                            } else {
                                bad_color(ui)
                            };
                            ui.colored_label(color, format_signed_usd(t.gain_loss));
                            ui.label(term_label(t));
                            ui.end_row();
                        }
                    });
            });

        if !licensed && rows.len() > visible {
            ui.add_space(4.0);
            ui.colored_label(
                warn_color(ui),
                format!("Showing {} of {} trades. Unlock to see all.", visible, rows.len()),
            );
        }
        if rows.is_empty() {
            ui.add_space(4.0);
            ui.weak("No trades in this year.");
        }

        if !full.notes.is_empty() {
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Notes").strong());
            for n in &full.notes {
                ui.label(format!("- {}", n));
            }
        }

        ui.add_space(8.0);
        ui.weak(
            "Gain or loss is after gas fees. ST = short-term (held 1 year or less). LT = long-term (held more than 1 year). Exports include all years.",
        );
    }

    fn settings_view(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Settings").size(24.0).strong());
        ui.label(format!(
            "Settings file: {}",
            self.paths.config_file().display()
        ));
        ui.add_space(8.0);

        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("API keys (optional)").strong());
            ui.label(
                "The free data sources need no keys. Add a free Blockscout key for higher rate limits.",
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Blockscout API key");
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.blockscout_api_key)
                        .password(true)
                        .desired_width(320.0),
                );
                ui.weak(mask_key(&self.settings.blockscout_api_key));
            });
            ui.horizontal(|ui| {
                ui.label("Price API key");
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.price_api_key)
                        .password(true)
                        .desired_width(320.0),
                );
                ui.weak(mask_key(&self.settings.price_api_key));
            });
            ui.horizontal(|ui| {
                ui.label("Price API URL");
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.price_api_url)
                        .desired_width(420.0),
                );
            });
            ui.weak("Default price API: https://coins.llama.fi (DefiLlama, no key needed).");
        });
        ui.add_space(8.0);

        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Appearance").strong());
            ui.horizontal(|ui| {
                ui.label("Theme");
                ui.radio_value(&mut self.settings.theme, ThemePref::System, "System");
                ui.radio_value(&mut self.settings.theme, ThemePref::Light, "Light");
                ui.radio_value(&mut self.settings.theme, ThemePref::Dark, "Dark");
            });
            ui.horizontal(|ui| {
                ui.label("Currency");
                egui::ComboBox::from_id_salt("currency_picker")
                    .selected_text(self.settings.currency.clone())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.settings.currency,
                            "USD".to_string(),
                            "USD (US dollar)",
                        );
                    });
                ui.weak("USD only in this version.");
            });
            ui.weak(format!("UI font: {}", self.ui_font_label));
        });
        ui.add_space(8.0);

        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("License").strong());
            ui.label(
                "Paste your license key. The key is checked on this machine with a built-in public key. No network call is made.",
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.license_key)
                    .hint_text("QL1....")
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Verify and save").clicked() {
                    self.license_status = verify_license(&self.settings.license_key);
                    self.save_settings_now();
                }
                let color = if self.license_status.is_valid() {
                    ok_color(ui)
                } else {
                    warn_color(ui)
                };
                ui.colored_label(color, self.license_status.label());
            });
        });
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ui
                .button(egui::RichText::new("Save settings").strong())
                .clicked()
            {
                self.save_settings_now();
            }
            if ui.button("Reload from file").clicked() {
                let (s, warn) = load_settings(&self.paths);
                self.settings = s;
                self.license_status = verify_license(&self.settings.license_key);
                self.notice = Some((
                    NoticeKind::Info,
                    warn.unwrap_or_else(|| "Settings reloaded from file.".to_string()),
                ));
            }
        });
        ui.add_space(8.0);

        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Folders").strong());
            ui.monospace(format!("Config:  {}", self.paths.config_file().display()));
            ui.monospace(format!("Reports: {}", self.paths.reports_dir().display()));
            ui.monospace(format!("Exports: {}", self.paths.exports_dir().display()));
        });
        ui.add_space(8.0);
        ui.weak("QuietLedger desktop 0.1.0. No account, no backend, no telemetry.");
    }
}

fn card(ui: &mut egui::Ui, label: &str, value: &str, color: Option<egui::Color32>) {
    ui.group(|ui| {
        ui.set_min_width(140.0);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(label.to_uppercase())
                    .size(11.0)
                    .color(ui.visuals().weak_text_color()),
            );
            let mut text = egui::RichText::new(value).size(20.0).strong();
            if let Some(c) = color {
                text = text.color(c);
            }
            ui.label(text);
        });
    });
}

impl eframe::App for QuietLedgerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_run(ctx);
        self.apply_theme(ctx);
        self.ui(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_saved() -> SavedReport {
        let rows = vec![
            TradeRow {
                timestamp: 1_700_000_000, // 2023-11-14
                date: "2023-11-14".to_string(),
                hash: "0xabc123".to_string(),
                sold: "1.0 ETH".to_string(),
                received: "2,000 USDC".to_string(),
                value_usd: 2_000.0,
                gas_usd: 10.0,
                cost_basis_usd: 1_000.0,
                short_term_gain: 990.0,
                long_term_gain: 0.0,
                gain_loss: 990.0,
                note: String::new(),
            },
            TradeRow {
                timestamp: 1_704_067_200, // 2024-01-01
                date: "2024-01-01".to_string(),
                hash: "0xdef456".to_string(),
                sold: "0.5 ETH".to_string(),
                received: "1,500 USDC".to_string(),
                value_usd: 1_500.0,
                gas_usd: 5.0,
                cost_basis_usd: 2_000.0,
                short_term_gain: 0.0,
                long_term_gain: -505.0,
                gain_loss: -505.0,
                note: String::new(),
            },
        ];
        let report = crate::tax::Report {
            trades: rows,
            total_profit: 990.0,
            total_loss: 505.0,
            net_gain: 485.0,
            short_term_gain: 990.0,
            long_term_gain: -505.0,
            short_term_profit: 990.0,
            short_term_loss: 0.0,
            long_term_profit: 0.0,
            long_term_loss: 505.0,
            total_fees: 15.0,
            trade_count: 2,
            notes: vec!["Sample note.".to_string()],
        };
        SavedReport::new(
            "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045",
            ChainId::Ethereum,
            report,
            1_704_100_000,
        )
    }

    fn test_app(name: &str, with_report: bool, licensed: bool) -> QuietLedgerApp {
        let root = std::env::temp_dir().join(format!(
            "quietledger-ui-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::at(&root);
        let app_paths = paths.clone();
        let mut app = QuietLedgerApp::with_parts(paths, Settings::default(), "test font".to_string());
        if with_report {
            app.saved = Some(sample_saved());
        }
        if licensed {
            app.license_status = LicenseStatus::Valid {
                buyer: "test-buyer".to_string(),
            };
        }
        app.paths = app_paths;
        app
    }

    #[test]
    fn icon_is_valid_rgba() {
        let icon = app_icon();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        assert!(icon.rgba.chunks(4).any(|p| p[3] == 255));
    }

    #[test]
    fn sort_rows_orders_by_each_column() {
        let saved = sample_saved();
        let mut rows: Vec<&TradeRow> = saved.report.trades.iter().collect();

        sort_rows(&mut rows, SortKey::Date, true);
        assert_eq!(rows[0].date, "2024-01-01");
        sort_rows(&mut rows, SortKey::Date, false);
        assert_eq!(rows[0].date, "2023-11-14");

        sort_rows(&mut rows, SortKey::Gain, true);
        assert_eq!(rows[0].gain_loss, 990.0);
        sort_rows(&mut rows, SortKey::Gain, false);
        assert_eq!(rows[0].gain_loss, -505.0);

        sort_rows(&mut rows, SortKey::Value, true);
        assert_eq!(rows[0].value_usd, 2_000.0);

        sort_rows(&mut rows, SortKey::Sold, false);
        assert_eq!(rows[0].sold, "0.5 ETH");
    }

    #[test]
    fn ui_renders_all_views_at_different_scales_and_window_sizes() {
        // Logical sizes after scaling: a small window, the default window, and a large Retina window.
        let cases = [
            (860.0f32, 600.0f32, 1.0f32),
            (1180.0, 800.0, 1.0),
            (1180.0, 800.0, 1.25),
            (1180.0, 800.0, 1.5),
            (1180.0, 800.0, 2.0),  // Windows 200% scaling
            (2560.0, 1600.0, 2.0), // Retina / 4K at 200%
            (1024.0, 768.0, 1.75),
        ];
        for licensed in [false, true] {
            for (w, h, scale) in cases {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                let mut app = test_app("scales", true, licensed);
                for view in [View::NewReport, View::Report, View::Settings] {
                    app.view = view;
                    let mut input = egui::RawInput::default();
                    input.screen_rect = Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w / scale, h / scale),
                    ));
                    let output = ctx.run(input, |ctx| app.ui(ctx));
                    assert!(
                        !output.shapes.is_empty(),
                        "no shapes drawn for view {:?} at {}x{} scale {}",
                        view,
                        w,
                        h,
                        scale
                    );
                }
            }
        }
    }

    #[test]
    fn ui_shows_preview_limit_and_handles_year_filter_and_empty_report() {
        let ctx = egui::Context::default();
        let mut app = test_app("preview", true, false);
        app.view = View::Report;
        app.year_filter = Some(2024);
        let output = ctx.run(egui::RawInput::default(), |ctx| app.ui(ctx));
        assert!(!output.shapes.is_empty());

        // Empty report (no saved report yet) must also render.
        let mut empty = test_app("empty", false, false);
        empty.view = View::Report;
        let output = ctx.run(egui::RawInput::default(), |ctx| empty.ui(ctx));
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn invalid_address_is_rejected_without_network() {
        let ctx = egui::Context::default();
        let mut app = test_app("invalid", false, false);
        app.address = "not-an-address".to_string();
        app.start_run(&ctx);
        assert!(app.run.is_none());
        match &app.notice {
            Some((NoticeKind::Error, msg)) => assert!(msg.contains("valid address")),
            other => panic!("expected an error notice, got {:?}", other),
        }
    }
}
