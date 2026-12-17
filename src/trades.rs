//! Find swaps (trades) in normal transfers and token transfers.
//!
//! A swap is one transaction where the wallet sends at least one asset and
//! receives at least one other asset. ETH sent with the transaction counts as
//! a sold asset. ETH sent to the wallet in the transaction counts as a
//! received asset. Plain transfers and approvals are ignored.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::models::{NormalTx, TokenTx, ETH_ADDRESS};
use crate::util::{format_amount, format_units, normalize_address};

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub symbol: String,
    /// Lowercase contract address. Native ETH uses `ETH_ADDRESS`.
    pub contract: String,
}

impl Asset {
    pub fn eth() -> Self {
        Asset {
            symbol: "ETH".to_string(),
            contract: ETH_ADDRESS.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    pub asset: Asset,
    pub amount: f64,
}

#[derive(Clone, Debug)]
pub struct RawTrade {
    pub timestamp: i64,
    pub hash: String,
    pub sold: Vec<Leg>,
    pub received: Vec<Leg>,
    /// Gas paid for this transaction, in ETH. Zero when the wallet did not send the transaction.
    pub gas_eth: f64,
}

fn clean_symbol(raw: &str, contract: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | '$'))
        .take(12)
        .collect();
    if cleaned.is_empty() {
        let tail: String = contract
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("TOKEN-{}", tail.to_uppercase())
    } else {
        cleaned
    }
}

fn push_leg(legs: &mut Vec<Leg>, asset: Asset, amount: f64) {
    if !(amount > 0.0) {
        return;
    }
    if let Some(existing) = legs.iter_mut().find(|l| l.asset.contract == asset.contract) {
        existing.amount += amount;
    } else {
        legs.push(Leg { asset, amount });
    }
}

/// Combine transfer rows into trades, oldest first.
pub fn detect_trades(address: &str, normal: &[NormalTx], tokens: &[TokenTx]) -> Vec<RawTrade> {
    let user = normalize_address(address);

    let mut normals: HashMap<String, &NormalTx> = HashMap::new();
    let mut failed: BTreeSet<String> = BTreeSet::new();
    for tx in normal {
        let h = tx.hash.to_lowercase();
        if h.is_empty() {
            continue;
        }
        if tx.is_error == "1" || tx.tx_receipt_status == "0" {
            failed.insert(h.clone());
        }
        normals.entry(h).or_insert(tx);
    }

    let mut tokens_by_hash: BTreeMap<String, Vec<&TokenTx>> = BTreeMap::new();
    for t in tokens {
        let h = t.hash.to_lowercase();
        if h.is_empty() || failed.contains(&h) {
            continue;
        }
        tokens_by_hash.entry(h).or_default().push(t);
    }

    let mut hashes: BTreeSet<String> = tokens_by_hash.keys().cloned().collect();
    for h in normals.keys() {
        if !failed.contains(h) {
            hashes.insert(h.clone());
        }
    }

    let mut trades = Vec::new();
    for hash in hashes {
        let ntx = normals.get(&hash).copied();
        let tts = tokens_by_hash.get(&hash).cloned().unwrap_or_default();

        let mut timestamp = ntx
            .and_then(|t| t.time_stamp.trim().parse::<i64>().ok())
            .unwrap_or(0);
        if timestamp == 0 {
            if let Some(t) = tts.first() {
                timestamp = t.time_stamp.trim().parse::<i64>().unwrap_or(0);
            }
        }

        let mut sold: Vec<Leg> = Vec::new();
        let mut received: Vec<Leg> = Vec::new();

        for t in &tts {
            let from = t.from.to_lowercase();
            let to = t.to.to_lowercase();
            if from == to {
                continue;
            }
            let contract = t.contract_address.to_lowercase();
            if contract.is_empty() {
                continue;
            }
            let decimals: u32 = t.token_decimal.trim().parse().unwrap_or(18);
            let amount = match format_units(&t.value, decimals) {
                Some(a) if a > 0.0 => a,
                _ => continue,
            };
            let asset = Asset {
                symbol: clean_symbol(&t.token_symbol, &contract),
                contract,
            };
            if from == user && to != user {
                push_leg(&mut sold, asset, amount);
            } else if to == user && from != user {
                push_leg(&mut received, asset, amount);
            }
        }

        let mut gas_eth = 0.0;
        if let Some(tx) = ntx {
            let from = tx.from.to_lowercase();
            let to = tx.to.to_lowercase();
            let eth_value = format_units(&tx.value, 18).unwrap_or(0.0);
            if from == user && to != user && eth_value > 0.0 {
                push_leg(&mut sold, Asset::eth(), eth_value);
            }
            if to == user && from != user && eth_value > 0.0 {
                push_leg(&mut received, Asset::eth(), eth_value);
            }
            if from == user {
                let gas_used = tx.gas_used.trim().parse::<f64>().unwrap_or(0.0);
                let gas_price = tx.gas_price.trim().parse::<f64>().unwrap_or(0.0);
                gas_eth = gas_used * gas_price / 1e18;
            }
        }

        if sold.is_empty() || received.is_empty() {
            continue;
        }
        let sold_keys: BTreeSet<&str> = sold.iter().map(|l| l.asset.contract.as_str()).collect();
        let recv_keys: BTreeSet<&str> = received.iter().map(|l| l.asset.contract.as_str()).collect();
        if sold_keys == recv_keys {
            continue;
        }

        trades.push(RawTrade {
            timestamp,
            hash,
            sold,
            received,
            gas_eth,
        });
    }

    trades.sort_by(|a, b| {
        a.timestamp
            .cmp(&b.timestamp)
            .then_with(|| a.hash.cmp(&b.hash))
    });
    trades
}

/// Human text for one side of a trade, for example `1.5 ETH + 100 USDC`.
pub fn format_legs(legs: &[Leg]) -> String {
    legs.iter()
        .map(|l| format!("{} {}", format_amount(l.amount), l.asset.symbol))
        .collect::<Vec<_>>()
        .join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "0x1111111111111111111111111111111111111111";
    const ROUTER: &str = "0x2222222222222222222222222222222222222222";
    const TOKEN_A: &str = "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const TOKEN_B: &str = "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const USDC: &str = "0xcccccccccccccccccccccccccccccccccccccccc";

    fn normal(hash: &str, from: &str, to: &str, value_wei: &str, gas: &str, ts: &str) -> NormalTx {
        NormalTx {
            hash: hash.to_string(),
            time_stamp: ts.to_string(),
            from: from.to_string(),
            to: to.to_string(),
            value: value_wei.to_string(),
            gas_used: gas.to_string(),
            gas_price: "10000000000".to_string(), // 10 gwei
            is_error: "0".to_string(),
            tx_receipt_status: "1".to_string(),
        }
    }

    fn token(hash: &str, from: &str, to: &str, contract: &str, symbol: &str, raw: &str, decimals: &str, ts: &str) -> TokenTx {
        TokenTx {
            hash: hash.to_string(),
            time_stamp: ts.to_string(),
            from: from.to_string(),
            to: to.to_string(),
            value: raw.to_string(),
            contract_address: contract.to_string(),
            token_symbol: symbol.to_string(),
            token_decimal: decimals.to_string(),
        }
    }

    #[test]
    fn eth_to_token_swap_is_a_trade_with_gas() {
        let normal = vec![normal(
            "0x01",
            USER,
            ROUTER,
            "1000000000000000000", // 1 ETH
            "21000",
            "1704067200",
        )];
        let tokens = vec![token(
            "0x01",
            ROUTER,
            USER,
            USDC,
            "USDC",
            "3000000000", // 3000 USDC
            "6",
            "1704067200",
        )];
        let trades = detect_trades(USER, &normal, &tokens);
        assert_eq!(trades.len(), 1);
        let t = &trades[0];
        assert_eq!(t.timestamp, 1_704_067_200);
        assert_eq!(t.sold.len(), 1);
        assert_eq!(t.sold[0].asset.contract, ETH_ADDRESS);
        assert!((t.sold[0].amount - 1.0).abs() < 1e-12);
        assert_eq!(t.received.len(), 1);
        assert_eq!(t.received[0].asset.symbol, "USDC");
        assert!((t.received[0].amount - 3000.0).abs() < 1e-9);
        assert!((t.gas_eth - 0.00021).abs() < 1e-12);
    }

    #[test]
    fn token_to_token_swap_is_a_trade() {
        let normal = vec![normal("0x02", USER, ROUTER, "0", "150000", "1704067200")];
        let tokens = vec![
            token("0x02", USER, ROUTER, TOKEN_A, "AAA", "100000000000000000000", "18", "1704067200"),
            token("0x02", ROUTER, USER, TOKEN_B, "BBB", "500000000000000000", "18", "1704067200"),
        ];
        let trades = detect_trades(USER, &normal, &tokens);
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].sold[0].asset.symbol, "AAA");
        assert_eq!(trades[0].received[0].asset.symbol, "BBB");
        assert!((trades[0].gas_eth - 0.0015).abs() < 1e-12);
    }

    #[test]
    fn token_to_eth_swap_is_a_trade_without_gas_from_user() {
        // The router sends ETH to the user, so the user is not the tx sender.
        let normal = vec![normal("0x03", ROUTER, USER, "500000000000000000", "60000", "1704067200")];
        let tokens = vec![token("0x03", USER, ROUTER, TOKEN_A, "AAA", "1000000000000000000", "18", "1704067200")];
        let trades = detect_trades(USER, &normal, &tokens);
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].sold[0].asset.symbol, "AAA");
        assert_eq!(trades[0].received[0].asset.contract, ETH_ADDRESS);
        assert!((trades[0].received[0].amount - 0.5).abs() < 1e-12);
        assert_eq!(trades[0].gas_eth, 0.0);
    }

    #[test]
    fn plain_transfers_and_approvals_are_not_trades() {
        let normal = vec![
            normal("0x04", USER, ROUTER, "0", "21000", "1704067200"),
            normal("0x05", USER, ROUTER, "1000000000000000000", "21000", "1704067300"),
        ];
        let tokens = vec![
            // A plain token send: no asset comes back.
            token("0x04", USER, ROUTER, TOKEN_A, "AAA", "1000000000000000000", "18", "1704067200"),
            // A self transfer: ignored.
            token("0x05", USER, USER, TOKEN_A, "AAA", "1000000000000000000", "18", "1704067300"),
        ];
        let trades = detect_trades(USER, &normal, &tokens);
        assert!(trades.is_empty());
    }

    #[test]
    fn failed_transactions_are_ignored() {
        let mut bad = normal("0x06", USER, ROUTER, "1000000000000000000", "21000", "1704067200");
        bad.is_error = "1".to_string();
        bad.tx_receipt_status = "0".to_string();
        let tokens = vec![token("0x06", ROUTER, USER, USDC, "USDC", "3000000000", "6", "1704067200")];
        let trades = detect_trades(USER, std::slice::from_ref(&bad), &tokens);
        assert!(trades.is_empty());
    }

    #[test]
    fn trades_are_sorted_oldest_first() {
        let normal = vec![
            normal("0x0b", USER, ROUTER, "1000000000000000000", "21000", "1704153600"),
            normal("0x0a", USER, ROUTER, "1000000000000000000", "21000", "1704067200"),
        ];
        let tokens = vec![
            token("0x0b", ROUTER, USER, USDC, "USDC", "3000000000", "6", "1704153600"),
            token("0x0a", ROUTER, USER, USDC, "USDC", "3000000000", "6", "1704067200"),
        ];
        let trades = detect_trades(USER, &normal, &tokens);
        assert_eq!(trades.len(), 2);
        assert_eq!(trades[0].hash, "0x0a");
        assert_eq!(trades[1].hash, "0x0b");
    }
}
