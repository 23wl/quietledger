//! QuietLedger desktop library.
//!
//! Modules:
//! - `net`: the one place that makes HTTP calls
//! - `chains`: supported chains (Ethereum first)
//! - `data`: Blockscout transfers and swap detection
//! - `pricing`: DefiLlama historical USD prices
//! - `tax`: FIFO cost basis and report builder
//! - `storage`: config file, app folders, save and load JSON reports
//! - `export`: CSV and PDF (bundled font)
//! - `license`: offline license key check (Ed25519)
//! - `fonts`: system font fallback and bundled font
//! - `ui`: egui views (New report, Report, Settings)

pub mod chains;
pub mod data;
pub mod export;
pub mod fonts;
pub mod license;
pub mod net;
pub mod pricing;
pub mod storage;
pub mod tax;
pub mod ui;
pub mod util;

pub use ui::QuietLedgerApp;
