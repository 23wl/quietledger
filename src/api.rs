//! Browser fetches: Blockscout transfers, DefiLlama prices. Wasm only.
//!
//! The wallet address is sent to these public APIs. Nothing is sent to us,
//! because QuietLedger has no server.

use std::collections::{BTreeMap, BTreeSet};

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use crate::config::AppConfig;
use crate::models::{NormalTx, TokenTx, ETH_ADDRESS};
use crate::tax::{build_report, PriceTable, Report};
use crate::trades::{detect_trades, RawTrade};

#[derive(Clone, Debug)]
pub struct Analysis {
    pub address: String,
    pub report: Report,
}

async fn sleep_ms(ms: i32) {
    if let Some(win) = web_sys::window() {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        });
        let _ = JsFuture::from(promise).await;
    }
}

async fn fetch_json(url: &str, bearer: Option<&str>) -> Result<serde_json::Value, String> {
    let win = web_sys::window().ok_or_else(|| "No browser window.".to_string())?;
    let opts = web_sys::RequestInit::new();
    opts.set_method("GET");
    opts.set_mode(web_sys::RequestMode::Cors);
    if let Some(token) = bearer {
        let token = token.trim();
        if !token.is_empty() {
            let headers = web_sys::Headers::new().map_err(|_| "Cannot create headers.".to_string())?;
            headers
                .append("Authorization", &format!("Bearer {}", token))
                .map_err(|_| "Cannot set the auth header.".to_string())?;
            opts.set_headers(&headers);
        }
    }
    let req = web_sys::Request::new_with_str_and_init(url, &opts)
        .map_err(|_| "Cannot start the request.".to_string())?;
    let resp_val = JsFuture::from(win.fetch_with_request(&req))
        .await
        .map_err(|_| "Network error. Check your connection and try again.".to_string())?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "Unexpected response.".to_string())?;
    if !resp.ok() {
        return Err(format!(
            "The API returned HTTP {}. Wait a moment and try again.",
            resp.status()
        ));
    }
    let text_promise = resp
        .text()
        .map_err(|_| "Cannot read the response.".to_string())?;
    let text_val = JsFuture::from(text_promise)
        .await
        .map_err(|_| "Cannot read the response.".to_string())?;
    let text = text_val.as_string().unwrap_or_default();
    serde_json::from_str(&text).map_err(|_| "The API returned data that could not be read.".to_string())
}

async fn fetch_account(
    api_url: &str,
    action: &str,
    address: &str,
    api_key: &str,
) -> Result<Vec<serde_json::Value>, String> {
    let mut url = format!(
        "{}?module=account&action={}&address={}&startblock=0&endblock=99999999&page=1&offset=1000&sort=asc",
        api_url.trim_end_matches('/'),
        action,
        address
    );
    let key = api_key.trim();
    if !key.is_empty() {
        url.push_str(&format!("&apikey={}", key));
    }
    let value = fetch_json(&url, None).await?;
    if let Some(arr) = value.get("result").and_then(|r| r.as_array()) {
        return Ok(arr.clone());
    }
    let message = value
        .get("message")
        .and_then(|m| m.as_str())
        .unwrap_or("unknown error");
    let lower = message.to_lowercase();
    if lower.contains("no transactions") || lower.contains("no records") {
        return Ok(Vec::new());
    }
    let detail = value
        .get("result")
        .and_then(|r| r.as_str())
        .unwrap_or(message);
    Err(format!(
        "Ethereum data API error: {}. Check the API URL and key in Settings, then try again.",
        detail
    ))
}

async fn fetch_prices<F: Fn(u8, String)>(
    raw: &[RawTrade],
    cfg: &AppConfig,
    progress: &F,
) -> (PriceTable, usize) {
    // Collect the coins needed at each trade time.
    let mut needed: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
    for t in raw {
        let entry = needed.entry(t.timestamp).or_default();
        if t.gas_eth > 0.0 {
            entry.insert(ETH_ADDRESS.to_string());
        }
        for leg in t.sold.iter().chain(t.received.iter()) {
            entry.insert(leg.asset.contract.clone());
        }
    }

    let total = needed.len().max(1);
    let base = cfg.prices.api_url.trim_end_matches('/').to_string();
    let key = cfg.prices.api_key.clone();
    let mut table: PriceTable = PriceTable::new();
    let mut errors = 0usize;

    for (i, (ts, assets)) in needed.iter().enumerate() {
        let percent = 45 + ((i * 40 / total) as u8);
        progress(
            percent,
            format!("Getting USD prices ({} of {})...", i + 1, total),
        );
        let coins: Vec<String> = assets.iter().map(|a| format!("ethereum:{}", a)).collect();
        let url = format!(
            "{}/prices/historical/{}/{}?searchWidth=1h",
            base,
            ts,
            coins.join(",")
        );

        let mut value = None;
        for attempt in 0..3 {
            match fetch_json(&url, Some(&key)).await {
                Ok(v) => {
                    value = Some(v);
                    break;
                }
                Err(_) if attempt < 2 => sleep_ms(600).await,
                Err(_) => errors += 1,
            }
        }

        if let Some(v) = value {
            let mut map: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
            if let Some(coins_obj) = v.get("coins").and_then(|c| c.as_object()) {
                for (coin, info) in coins_obj {
                    if let Some(addr) = coin.strip_prefix("ethereum:") {
                        if let Some(price) = info.get("price").and_then(|p| p.as_f64()) {
                            if price.is_finite() && price >= 0.0 {
                                map.insert(addr.to_lowercase(), price);
                            }
                        }
                    }
                }
            }
            table.insert(*ts, map);
        }
    }

    (table, errors)
}

/// Run the full analysis: fetch transfers, find swaps, fetch prices, build the report.
pub async fn run_analysis<F: Fn(u8, String)>(
    address: &str,
    cfg: &AppConfig,
    progress: F,
) -> Result<Analysis, String> {
    let addr = address.trim().to_lowercase();

    progress(
        10,
        "Fetching normal transfers from the public Ethereum API...".to_string(),
    );
    let normal_raw = fetch_account(&cfg.ethereum.api_url, "txlist", &addr, &cfg.ethereum.api_key).await?;

    progress(
        25,
        "Fetching token transfers from the public Ethereum API...".to_string(),
    );
    let token_raw = fetch_account(&cfg.ethereum.api_url, "tokentx", &addr, &cfg.ethereum.api_key).await?;

    progress(
        40,
        format!(
            "Found {} normal transfers and {} token transfers. Finding swaps...",
            normal_raw.len(),
            token_raw.len()
        ),
    );
    let normal: Vec<NormalTx> = normal_raw
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect();
    let tokens: Vec<TokenTx> = token_raw
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect();

    let raw = detect_trades(&addr, &normal, &tokens);
    if raw.is_empty() {
        let mut report = build_report(&[], &PriceTable::new());
        report
            .notes
            .push("No swaps were found for this wallet. Only swaps count as trades.".to_string());
        return Ok(Analysis {
            address: addr,
            report,
        });
    }

    progress(
        45,
        format!("Found {} swaps. Getting USD prices...", raw.len()),
    );
    let (prices, price_errors) = fetch_prices(&raw, cfg, &progress).await;

    progress(90, "Matching coins with FIFO and building the report...".to_string());
    let mut report = build_report(&raw, &prices);
    if price_errors > 0 {
        report.notes.push(format!(
            "{} price request(s) failed. Some values may be $0. Try again in a minute.",
            price_errors
        ));
    }
    progress(100, "Report ready.".to_string());

    Ok(Analysis {
        address: addr,
        report,
    })
}
