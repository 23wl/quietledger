//! QuietLedger: private crypto tax report that runs fully in the browser.
//!
//! Pure modules (config, models, trades, tax, export, util) compile on every
//! target, so `cargo test` runs them natively. Browser modules are wasm only.

pub mod config;
pub mod export;
pub mod models;
pub mod tax;
pub mod trades;
pub mod util;

#[cfg(target_arch = "wasm32")]
pub mod api;
#[cfg(target_arch = "wasm32")]
pub mod app;
