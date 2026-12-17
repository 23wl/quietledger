//! Historical USD prices from the DefiLlama coins API (no key needed).
//!
//! One request per trade timestamp, with all coins of that trade in one call.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::thread::sleep;
use std::time::Duration;

use crate::chains::ChainId;
use crate::data::{RawTrade, NATIVE_ADDRESS};
use crate::net::Http;

pub const DEFAULT_PRICE_API: &str = "https://coins.llama.fi";

/// USD prices at each trade timestamp: timestamp -> asset contract key -> price.
pub type PriceTable = HashMap<i64, HashMap<String, f64>>;

/// Coins that are needed at each trade time (sold, received, and native coin for gas).
pub fn needed_coins(raw: &[RawTrade]) -> BTreeMap<i64, BTreeSet<String>> {
    let mut needed: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
    for t in raw {
        let entry = needed.entry(t.timestamp).or_default();
        if t.gas_native > 0.0 {
            entry.insert(NATIVE_ADDRESS.to_string());
        }
        for leg in t.sold.iter().chain(t.received.iter()) {
            entry.insert(leg.asset.contract.clone());
        }
    }
    needed
}

/// Build the DefiLlama historical price URL for one timestamp.
pub fn price_url(base: &str, chain: ChainId, timestamp: i64, assets: &BTreeSet<String>) -> String {
    let prefix = chain.info().llama_prefix;
    let coins: Vec<String> = assets
        .iter()
        .map(|a| format!("{}:{}", prefix, a))
        .collect();
    format!(
        "{}/prices/historical/{}/{}?searchWidth=1h",
        base.trim_end_matches('/'),
        timestamp,
        coins.join(",")
    )
}

/// Parse a DefiLlama response into contract key -> USD price.
pub fn parse_prices(value: &serde_json::Value) -> HashMap<String, f64> {
    let mut map = HashMap::new();
    if let Some(coins) = value.get("coins").and_then(|c| c.as_object()) {
        for (coin, info) in coins {
            let Some((_, addr)) = coin.split_once(':') else {
                continue;
            };
            if let Some(price) = info.get("price").and_then(|p| p.as_f64()) {
                if price.is_finite() && price >= 0.0 {
                    map.insert(addr.to_lowercase(), price);
                }
            }
        }
    }
    map
}

/// Fetch USD prices for all trades. Returns the table and the number of failed requests.
pub fn fetch_prices(
    http: &Http,
    chain: ChainId,
    raw: &[RawTrade],
    api_base: &str,
    api_key: &str,
    progress: &mut dyn FnMut(usize, usize),
) -> (PriceTable, usize) {
    let needed = needed_coins(raw);
    let total = needed.len().max(1);
    let base = if api_base.trim().is_empty() {
        DEFAULT_PRICE_API
    } else {
        api_base.trim()
    };
    let mut table: PriceTable = HashMap::new();
    let mut errors = 0usize;

    for (i, (ts, assets)) in needed.iter().enumerate() {
        progress(i + 1, total);
        let url = price_url(base, chain, *ts, assets);
        let mut value = None;
        for attempt in 0..3 {
            match http.get_json(&url, Some(api_key)) {
                Ok(v) => {
                    value = Some(v);
                    break;
                }
                Err(_) if attempt < 2 => sleep(Duration::from_millis(600)),
                Err(_) => errors += 1,
            }
        }
        if let Some(v) = value {
            table.insert(*ts, parse_prices(&v));
        }
    }

    (table, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Asset, Leg};

    fn leg(contract: &str, symbol: &str, amount: f64) -> Leg {
        Leg {
            asset: Asset {
                symbol: symbol.to_string(),
                contract: contract.to_string(),
            },
            amount,
        }
    }

    #[test]
    fn needed_coins_groups_by_timestamp() {
        let raw = vec![
            RawTrade {
                timestamp: 100,
                hash: "0x1".into(),
                sold: vec![leg(NATIVE_ADDRESS, "ETH", 1.0)],
                received: vec![leg("0xabc", "ABC", 2.0)],
                gas_native: 0.01,
            },
            RawTrade {
                timestamp: 200,
                hash: "0x2".into(),
                sold: vec![leg("0xabc", "ABC", 1.0)],
                received: vec![leg(NATIVE_ADDRESS, "ETH", 0.5)],
                gas_native: 0.0,
            },
        ];
        let needed = needed_coins(&raw);
        assert_eq!(needed.len(), 2);
        assert_eq!(needed[&100].len(), 2);
        assert!(needed[&100].contains(NATIVE_ADDRESS));
        assert!(needed[&100].contains("0xabc"));
        assert_eq!(needed[&200].len(), 2);
    }

    #[test]
    fn price_url_uses_chain_prefix_and_assets() {
        let mut assets = BTreeSet::new();
        assets.insert(NATIVE_ADDRESS.to_string());
        assets.insert("0xabc".to_string());
        let url = price_url("https://coins.llama.fi/", ChainId::Base, 1_700_000_000, &assets);
        assert_eq!(
            url,
            format!(
                "https://coins.llama.fi/prices/historical/1700000000/base:{},base:0xabc?searchWidth=1h",
                NATIVE_ADDRESS
            )
        );
    }

    #[test]
    fn parse_prices_reads_coins_object() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"coins":{"ethereum:0xABC":{"price":12.5,"symbol":"ABC"},"ethereum:0xdef":{"price":0},"bad":{"price":1}}}"#,
        )
        .unwrap();
        let map = parse_prices(&v);
        assert_eq!(map.get("0xabc"), Some(&12.5));
        assert_eq!(map.get("0xdef"), Some(&0.0));
        assert_eq!(map.len(), 2);
    }
}
