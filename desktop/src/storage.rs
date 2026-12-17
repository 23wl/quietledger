//! Local files: settings, app folders, and saved JSON reports.
//!
//! Folders use the standard per-system locations through the `directories` crate:
//! - Linux:   ~/.config/quietledger and ~/.local/share/quietledger
//! - Windows: %APPDATA%\QuietLedger\QuietLedger\config and ...\data
//! - macOS:   ~/Library/Application Support/com.QuietLedger.QuietLedger

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::chains::ChainId;
use crate::pricing::DEFAULT_PRICE_API;
use crate::tax::Report;
use crate::util::{short_addr, short_hash};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

impl Default for ThemePref {
    fn default() -> Self {
        ThemePref::System
    }
}

fn default_currency() -> String {
    "USD".to_string()
}

fn default_price_api() -> String {
    DEFAULT_PRICE_API.to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Optional free Blockscout API key for higher rate limits.
    #[serde(default)]
    pub blockscout_api_key: String,
    /// Optional DefiLlama Pro key. The free API needs no key.
    #[serde(default)]
    pub price_api_key: String,
    #[serde(default)]
    pub price_api_url: String,
    #[serde(default)]
    pub theme: ThemePref,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub license_key: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            blockscout_api_key: String::new(),
            price_api_key: String::new(),
            price_api_url: default_price_api(),
            theme: ThemePref::System,
            currency: default_currency(),
            license_key: String::new(),
        }
    }
}

impl Settings {
    pub fn price_api(&self) -> String {
        if self.price_api_url.trim().is_empty() {
            DEFAULT_PRICE_API.to_string()
        } else {
            self.price_api_url.trim().to_string()
        }
    }
}

/// Standard app folders. `discover` uses the system defaults; `at` is for tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        match ProjectDirs::from("com", "QuietLedger", "QuietLedger") {
            Some(dirs) => AppPaths {
                config_dir: dirs.config_dir().to_path_buf(),
                data_dir: dirs.data_dir().to_path_buf(),
            },
            None => {
                let base = std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(".quietledger");
                AppPaths {
                    config_dir: base.clone(),
                    data_dir: base,
                }
            }
        }
    }

    pub fn at(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        AppPaths {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn reports_dir(&self) -> PathBuf {
        self.data_dir.join("reports")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.data_dir.join("exports")
    }
}

/// Load settings. A missing or broken file gives the defaults plus a warning.
pub fn load_settings(paths: &AppPaths) -> (Settings, Option<String>) {
    let path = paths.config_file();
    match fs::read_to_string(&path) {
        Ok(text) => match toml::from_str::<Settings>(&text) {
            Ok(s) => (s, None),
            Err(e) => (
                Settings::default(),
                Some(format!(
                    "Config file {} could not be read ({}). Using defaults.",
                    path.display(),
                    e
                )),
            ),
        },
        Err(_) => (Settings::default(), None),
    }
}

/// Save settings to the local config file. Returns the file path.
pub fn save_settings(paths: &AppPaths, settings: &Settings) -> Result<PathBuf, String> {
    fs::create_dir_all(&paths.config_dir).map_err(|e| format!("Cannot create config folder: {}", e))?;
    let path = paths.config_file();
    let body = toml::to_string_pretty(settings).map_err(|e| format!("Cannot encode settings: {}", e))?;
    let text = format!(
        "# QuietLedger desktop settings. Edit in the app or by hand.\n# API keys are optional. The free data sources need no keys.\n\n{}",
        body
    );
    fs::write(&path, text).map_err(|e| format!("Cannot write {}: {}", path.display(), e))?;
    Ok(path)
}

/// A saved report file (local JSON).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedReport {
    pub app: String,
    pub version: u32,
    pub saved_at: i64,
    pub address: String,
    pub chain: ChainId,
    pub report: Report,
}

impl SavedReport {
    pub fn new(address: &str, chain: ChainId, report: Report, saved_at: i64) -> Self {
        SavedReport {
            app: "QuietLedger".to_string(),
            version: 1,
            saved_at,
            address: address.trim().to_lowercase(),
            chain,
            report,
        }
    }
}

/// Save a report as JSON in the reports folder. Returns the file path.
pub fn save_report(paths: &AppPaths, saved: &SavedReport) -> Result<PathBuf, String> {
    fs::create_dir_all(paths.reports_dir())
        .map_err(|e| format!("Cannot create reports folder: {}", e))?;
    let name = format!(
        "quietledger-{}-{}-{}.json",
        saved.chain.slug(),
        short_addr(&saved.address).replace("...", "-"),
        saved.saved_at
    );
    let path = paths.reports_dir().join(name);
    write_report_file(&path, saved)?;
    Ok(path)
}

/// Write a report JSON file to an exact path.
pub fn write_report_file(path: &Path, saved: &SavedReport) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {}", e))?;
        }
    }
    let text = serde_json::to_string_pretty(saved).map_err(|e| format!("Cannot encode report: {}", e))?;
    fs::write(path, text).map_err(|e| format!("Cannot write {}: {}", path.display(), e))
}

/// Read a report JSON file from any path.
pub fn load_report_file(path: &Path) -> Result<SavedReport, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
    let saved: SavedReport =
        serde_json::from_str(&text).map_err(|e| format!("{} is not a QuietLedger report: {}", path.display(), e))?;
    if saved.app != "QuietLedger" {
        return Err(format!("{} is not a QuietLedger report.", path.display()));
    }
    Ok(saved)
}

/// List saved report files in the reports folder, newest first.
pub fn list_saved_reports(paths: &AppPaths) -> Vec<PathBuf> {
    let dir = paths.reports_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    files
}

/// Short label for a saved report file, for lists in the UI.
pub fn report_file_label(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("report.json");
    name.to_string()
}

/// Write an export (CSV or PDF) into the exports folder. Returns the file path.
pub fn write_export(paths: &AppPaths, extension: &str, saved: &SavedReport, bytes: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(paths.exports_dir()).map_err(|e| format!("Cannot create exports folder: {}", e))?;
    let name = format!(
        "quietledger-{}-{}-{}.{}",
        saved.chain.slug(),
        short_addr(&saved.address).replace("...", "-"),
        saved.saved_at,
        extension
    );
    let path = paths.exports_dir().join(name);
    fs::write(&path, bytes).map_err(|e| format!("Cannot write {}: {}", path.display(), e))?;
    Ok(path)
}

/// Short id for a report (used in file names and labels).
pub fn report_id(saved: &SavedReport) -> String {
    format!("{} {}", short_addr(&saved.address), short_hash(&saved.address))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tax::{build_report, PriceTable};

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quietledger-test-{}-{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_round_trip() {
        let root = temp_root("settings");
        let paths = AppPaths::at(&root);
        let (defaults, warn) = load_settings(&paths);
        assert!(warn.is_none());
        assert_eq!(defaults, Settings::default());
        assert_eq!(defaults.currency, "USD");
        assert_eq!(defaults.price_api(), "https://coins.llama.fi");

        let mut s = Settings::default();
        s.blockscout_api_key = "abc123".to_string();
        s.theme = ThemePref::Dark;
        s.license_key = "QL1.x.y".to_string();
        let path = save_settings(&paths, &s).unwrap();
        assert!(path.exists());
        let (loaded, warn) = load_settings(&paths);
        assert!(warn.is_none());
        assert_eq!(loaded, s);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn broken_config_falls_back_to_defaults_with_warning() {
        let root = temp_root("broken");
        let paths = AppPaths::at(&root);
        fs::create_dir_all(&paths.config_dir).unwrap();
        fs::write(paths.config_file(), "this is = = not toml").unwrap();
        let (s, warn) = load_settings(&paths);
        assert_eq!(s, Settings::default());
        assert!(warn.unwrap().contains("Using defaults"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn report_save_load_and_list() {
        let root = temp_root("reports");
        let paths = AppPaths::at(&root);
        let report = build_report(&[], &PriceTable::new());
        let saved = SavedReport::new(
            "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045",
            ChainId::Ethereum,
            report,
            1_700_000_000,
        );
        let path = save_report(&paths, &saved).unwrap();
        assert!(path.exists());
        assert!(path.to_string_lossy().ends_with(".json"));
        let loaded = load_report_file(&path).unwrap();
        assert_eq!(loaded.address, "0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
        assert_eq!(loaded.chain, ChainId::Ethereum);
        assert_eq!(loaded.report.trade_count, 0);

        let files = list_saved_reports(&paths);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0], path);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn load_rejects_other_json() {
        let root = temp_root("reject");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("other.json");
        fs::write(&path, r#"{"hello":"world"}"#).unwrap();
        assert!(load_report_file(&path).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn export_file_is_written() {
        let root = temp_root("export");
        let paths = AppPaths::at(&root);
        let saved = SavedReport::new(
            "0x1111111111111111111111111111111111111111",
            ChainId::Base,
            build_report(&[], &PriceTable::new()),
            1_700_000_000,
        );
        let path = write_export(&paths, "csv", &saved, b"a,b\r\n").unwrap();
        assert!(path.exists());
        assert!(path.to_string_lossy().ends_with(".csv"));
        assert_eq!(fs::read(&path).unwrap(), b"a,b\r\n");
        let _ = fs::remove_dir_all(&root);
    }
}
