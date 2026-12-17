//! FIFO cost basis engine and report builder.
//!
//! Rules used here:
//! - FIFO: the oldest coin lot is sold first.
//! - A holding period of 365 days or less is short-term. More than 365 days is long-term.
//! - Proceeds are the USD value of what was received, minus gas fees (gas is a cost).
//! - Cost basis is the USD value of the received side when the sold coin was bought.
//! - If no purchase lot exists, the missing amount uses a $0 cost basis and short-term
//!   treatment. A note is added to the report.
//! - Figures are not rounded until they are shown. This is an estimate, not tax advice.

use std::collections::{BTreeSet, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::data::{format_legs, RawTrade, NATIVE_ADDRESS};
pub use crate::pricing::PriceTable;
use crate::util::{date_from_unix, format_signed_usd, format_usd, year_from_unix};

pub const SECONDS_PER_YEAR: i64 = 365 * 86_400;
const EPS: f64 = 1e-12;

#[derive(Clone, Debug, PartialEq)]
pub struct Lot {
    pub amount: f64,
    pub unit_cost_usd: f64,
    pub acquired_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaleResult {
    pub cost_basis_usd: f64,
    pub short_term_gain: f64,
    pub long_term_gain: f64,
    /// Amount sold for which no lot existed (zero cost basis, short-term).
    pub missing_amount: f64,
}

#[derive(Clone, Debug, Default)]
pub struct FifoEngine {
    lots: HashMap<String, VecDeque<Lot>>,
}

impl FifoEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a purchase lot. `total_cost_usd` is spread over the whole amount.
    pub fn add_lot(&mut self, asset_key: &str, amount: f64, total_cost_usd: f64, acquired_at: i64) {
        if !(amount > EPS) {
            return;
        }
        let unit_cost_usd = if total_cost_usd.is_finite() {
            total_cost_usd / amount
        } else {
            0.0
        };
        self.lots
            .entry(asset_key.to_string())
            .or_default()
            .push_back(Lot {
                amount,
                unit_cost_usd,
                acquired_at,
            });
    }

    /// Sell `amount` with FIFO. `proceeds_usd` is the net USD proceeds for this asset.
    pub fn sell(&mut self, asset_key: &str, amount: f64, proceeds_usd: f64, sold_at: i64) -> SaleResult {
        let mut result = SaleResult::default();
        if !(amount > EPS) {
            return result;
        }
        let unit_proceeds = if proceeds_usd.is_finite() {
            proceeds_usd / amount
        } else {
            0.0
        };
        let mut remaining = amount;
        let queue = self.lots.entry(asset_key.to_string()).or_default();
        while remaining > EPS {
            let (take, unit_cost, acquired_at) = match queue.front() {
                Some(lot) => (remaining.min(lot.amount), lot.unit_cost_usd, lot.acquired_at),
                None => break,
            };
            let basis = take * unit_cost;
            let proceeds = take * unit_proceeds;
            let gain = proceeds - basis;
            if sold_at - acquired_at > SECONDS_PER_YEAR {
                result.long_term_gain += gain;
            } else {
                result.short_term_gain += gain;
            }
            result.cost_basis_usd += basis;
            if let Some(front) = queue.front_mut() {
                front.amount -= take;
                if front.amount <= EPS {
                    queue.pop_front();
                }
            }
            remaining -= take;
        }
        if remaining > EPS {
            // No lot on record. Conservative treatment: zero basis, short-term.
            result.short_term_gain += remaining * unit_proceeds;
            result.missing_amount = remaining;
        }
        result
    }

    pub fn remaining_amount(&self, asset_key: &str) -> f64 {
        self.lots
            .get(asset_key)
            .map(|q| q.iter().map(|l| l.amount).sum())
            .unwrap_or(0.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TradeRow {
    pub timestamp: i64,
    pub date: String,
    pub hash: String,
    pub sold: String,
    pub received: String,
    /// USD value of what was received at the trade time.
    pub value_usd: f64,
    pub gas_usd: f64,
    pub cost_basis_usd: f64,
    pub short_term_gain: f64,
    pub long_term_gain: f64,
    /// Short-term gain plus long-term gain (after gas fees).
    pub gain_loss: f64,
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub trades: Vec<TradeRow>,
    pub total_profit: f64,
    pub total_loss: f64,
    pub net_gain: f64,
    pub short_term_gain: f64,
    pub long_term_gain: f64,
    pub short_term_profit: f64,
    pub short_term_loss: f64,
    pub long_term_profit: f64,
    pub long_term_loss: f64,
    /// Sum of gas fees in USD.
    pub total_fees: f64,
    pub trade_count: usize,
    pub notes: Vec<String>,
}

fn summarize(rows: Vec<TradeRow>, notes: Vec<String>) -> Report {
    let mut total_profit = 0.0;
    let mut total_loss = 0.0;
    let mut st_gain = 0.0;
    let mut lt_gain = 0.0;
    let mut st_profit = 0.0;
    let mut st_loss = 0.0;
    let mut lt_profit = 0.0;
    let mut lt_loss = 0.0;
    let mut total_fees = 0.0;

    for row in &rows {
        let gain = row.gain_loss;
        if gain >= 0.0 {
            total_profit += gain;
        } else {
            total_loss += -gain;
        }
        if row.short_term_gain >= 0.0 {
            st_profit += row.short_term_gain;
        } else {
            st_loss += -row.short_term_gain;
        }
        if row.long_term_gain >= 0.0 {
            lt_profit += row.long_term_gain;
        } else {
            lt_loss += -row.long_term_gain;
        }
        st_gain += row.short_term_gain;
        lt_gain += row.long_term_gain;
        total_fees += row.gas_usd;
    }

    Report {
        trade_count: rows.len(),
        trades: rows,
        total_profit,
        total_loss,
        net_gain: st_gain + lt_gain,
        short_term_gain: st_gain,
        long_term_gain: lt_gain,
        short_term_profit: st_profit,
        short_term_loss: st_loss,
        long_term_profit: lt_profit,
        long_term_loss: lt_loss,
        total_fees,
        notes,
    }
}

impl Report {
    /// A filtered copy for one year (or all years when `year` is None).
    /// Cost basis was already matched over the full history, so filtering rows is safe.
    pub fn for_year(&self, year: Option<i32>) -> Report {
        match year {
            None => self.clone(),
            Some(y) => {
                let rows: Vec<TradeRow> = self
                    .trades
                    .iter()
                    .filter(|t| year_from_unix(t.timestamp) == y)
                    .cloned()
                    .collect();
                summarize(rows, self.notes.clone())
            }
        }
    }

    /// Years that have at least one trade, newest first.
    pub fn years(&self) -> Vec<i32> {
        let mut set: BTreeSet<i32> = BTreeSet::new();
        for t in &self.trades {
            set.insert(year_from_unix(t.timestamp));
        }
        set.into_iter().rev().collect()
    }
}

/// Build the full report from raw trades and USD prices. Trades are processed oldest first.
pub fn build_report(raw: &[RawTrade], prices: &PriceTable) -> Report {
    let mut engine = FifoEngine::new();
    let mut rows: Vec<TradeRow> = Vec::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();
    let mut notes: Vec<String> = Vec::new();

    let mut ordered: Vec<&RawTrade> = raw.iter().collect();
    ordered.sort_by(|a, b| {
        a.timestamp
            .cmp(&b.timestamp)
            .then_with(|| a.hash.cmp(&b.hash))
    });

    for t in ordered {
        let price_at = |asset_key: &str| -> Option<f64> {
            prices
                .get(&t.timestamp)
                .and_then(|m| m.get(asset_key))
                .copied()
        };

        // What was received: this sets the USD value of the trade.
        let mut received_usd: Vec<f64> = Vec::with_capacity(t.received.len());
        let mut value_usd = 0.0;
        for leg in &t.received {
            let price = price_at(&leg.asset.contract);
            if price.is_none() {
                missing.insert(leg.asset.symbol.clone());
            }
            let usd = leg.amount * price.unwrap_or(0.0);
            received_usd.push(usd);
            value_usd += usd;
        }

        // Gas fee in USD. Gas is a cost, so it lowers the proceeds.
        let mut gas_usd = 0.0;
        if t.gas_native > 0.0 {
            match price_at(NATIVE_ADDRESS) {
                Some(p) => gas_usd = t.gas_native * p,
                None => {
                    missing.insert("native coin".to_string());
                }
            }
        }
        let net_proceeds = value_usd - gas_usd;

        // Market value of each sold leg, used to split proceeds between sold legs.
        let mut sold_usd: Vec<f64> = Vec::with_capacity(t.sold.len());
        let mut sold_total = 0.0;
        for leg in &t.sold {
            let price = price_at(&leg.asset.contract);
            if price.is_none() {
                missing.insert(leg.asset.symbol.clone());
            }
            let usd = leg.amount * price.unwrap_or(0.0);
            sold_usd.push(usd);
            sold_total += usd;
        }

        let n_sold = t.sold.len().max(1) as f64;
        let mut cost_basis = 0.0;
        let mut st = 0.0;
        let mut lt = 0.0;
        let mut missing_assets: Vec<String> = Vec::new();
        for (i, leg) in t.sold.iter().enumerate() {
            let share = if sold_total > 0.0 {
                sold_usd[i] / sold_total
            } else {
                1.0 / n_sold
            };
            let res = engine.sell(
                &leg.asset.contract,
                leg.amount,
                net_proceeds * share,
                t.timestamp,
            );
            cost_basis += res.cost_basis_usd;
            st += res.short_term_gain;
            lt += res.long_term_gain;
            if res.missing_amount > 0.0 {
                missing_assets.push(leg.asset.symbol.clone());
            }
        }

        // What was received becomes new purchase lots at its USD value at this moment.
        for (i, leg) in t.received.iter().enumerate() {
            engine.add_lot(&leg.asset.contract, leg.amount, received_usd[i], t.timestamp);
        }

        let gain = st + lt;
        let note = if missing_assets.is_empty() {
            String::new()
        } else {
            format!(
                "No earlier purchase lot for {}. Used $0 cost basis and short-term treatment.",
                missing_assets.join(", ")
            )
        };

        rows.push(TradeRow {
            timestamp: t.timestamp,
            date: date_from_unix(t.timestamp),
            hash: t.hash.clone(),
            sold: format_legs(&t.sold),
            received: format_legs(&t.received),
            value_usd,
            gas_usd,
            cost_basis_usd: cost_basis,
            short_term_gain: st,
            long_term_gain: lt,
            gain_loss: gain,
            note,
        });
    }

    if !missing.is_empty() {
        notes.push(format!(
            "No USD price was found for: {}. Trades with these coins show a $0 value.",
            missing.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }

    summarize(rows, notes)
}

/// Short plain-text summary used for the PDF and CSV header rows.
pub fn summary_text(report: &Report) -> String {
    format!(
        "Profit {} | Loss {} | Net {} | Short-term {} | Long-term {} | Fees {} | Trades {}",
        format_usd(report.total_profit),
        format_usd(report.total_loss),
        format_signed_usd(report.net_gain),
        format_signed_usd(report.short_term_gain),
        format_signed_usd(report.long_term_gain),
        format_usd(report.total_fees),
        report.trade_count
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Asset, Leg};

    const DAY: i64 = 86_400;
    const T0: i64 = 1_672_531_200; // 2023-01-01 00:00 UTC
    const ETH: &str = NATIVE_ADDRESS;
    const USDC: &str = "0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48";
    const DAI: &str = "0x6b175474e89094c44da98b954eedeac495271d0f";

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn leg(contract: &str, symbol: &str, amount: f64) -> Leg {
        Leg {
            asset: Asset {
                symbol: symbol.to_string(),
                contract: contract.to_string(),
            },
            amount,
        }
    }

    fn raw(ts: i64, hash: &str, sold: Vec<Leg>, received: Vec<Leg>, gas_native: f64) -> RawTrade {
        RawTrade {
            timestamp: ts,
            hash: hash.to_string(),
            sold,
            received,
            gas_native,
        }
    }

    fn price_table(entries: &[(i64, &str, f64)]) -> PriceTable {
        let mut table: PriceTable = HashMap::new();
        for (ts, key, price) in entries {
            table
                .entry(*ts)
                .or_default()
                .insert(key.to_string(), *price);
        }
        table
    }

    #[test]
    fn fifo_sells_oldest_lot_first_and_splits_terms() {
        let mut engine = FifoEngine::new();
        // 2023-01-01: 1 ETH for $1,000.
        engine.add_lot(ETH, 1.0, 1_000.0, T0);
        // 2023-06-01 (day 151): 1 ETH for $2,000.
        engine.add_lot(ETH, 1.0, 2_000.0, T0 + 151 * DAY);
        // 2024-05-01 (day 486): sell 1.5 ETH for $4,500.
        let res = engine.sell(ETH, 1.5, 4_500.0, T0 + 486 * DAY);

        // 1.0 ETH from the first lot: held 486 days (long-term). Basis $1,000, proceeds $3,000.
        assert!(close(res.long_term_gain, 2_000.0), "lt = {}", res.long_term_gain);
        // 0.5 ETH from the second lot: held 335 days (short-term). Basis $1,000, proceeds $1,500.
        assert!(close(res.short_term_gain, 500.0), "st = {}", res.short_term_gain);
        assert!(close(res.cost_basis_usd, 2_000.0));
        assert_eq!(res.missing_amount, 0.0);
        // 0.5 ETH stays in the second lot.
        assert!(close(engine.remaining_amount(ETH), 0.5));
    }

    #[test]
    fn holding_period_boundary_is_365_days() {
        let mut engine = FifoEngine::new();
        engine.add_lot(ETH, 1.0, 1_000.0, T0);
        // Exactly 365 days: short-term.
        let r1 = engine.sell(ETH, 1.0, 1_100.0, T0 + SECONDS_PER_YEAR);
        assert!(close(r1.short_term_gain, 100.0));
        assert_eq!(r1.long_term_gain, 0.0);

        engine.add_lot(ETH, 1.0, 1_000.0, T0);
        // One second more than 365 days: long-term.
        let r2 = engine.sell(ETH, 1.0, 1_100.0, T0 + SECONDS_PER_YEAR + 1);
        assert!(close(r2.long_term_gain, 100.0));
        assert_eq!(r2.short_term_gain, 0.0);
    }

    #[test]
    fn missing_lots_use_zero_basis_and_short_term() {
        let mut engine = FifoEngine::new();
        engine.add_lot(ETH, 0.5, 100.0, T0); // 0.5 ETH, unit cost $200
        // Sell 2 ETH for $500: 0.5 ETH from the lot, 1.5 ETH with no lot.
        let res = engine.sell(ETH, 2.0, 500.0, T0 + 10 * DAY);
        // Unit proceeds = $250.
        // Lot part: proceeds 125 - basis 100 = 25 short-term.
        // Missing part: proceeds 375 - basis 0 = 375 short-term.
        assert!(close(res.cost_basis_usd, 100.0));
        assert!(close(res.short_term_gain, 400.0), "st = {}", res.short_term_gain);
        assert_eq!(res.long_term_gain, 0.0);
        assert!(close(res.missing_amount, 1.5));
        assert!(close(engine.remaining_amount(ETH), 0.0));
    }

    #[test]
    fn fifo_uses_second_lot_after_first_is_empty() {
        let mut engine = FifoEngine::new();
        engine.add_lot(ETH, 1.0, 1_000.0, T0);
        engine.add_lot(ETH, 1.0, 3_000.0, T0 + 10 * DAY);
        // Sell 1.0 at $1,500: only the first lot is used. Gain = 1500 - 1000 = 500.
        let r = engine.sell(ETH, 1.0, 1_500.0, T0 + 20 * DAY);
        assert!(close(r.short_term_gain, 500.0));
        assert!(close(engine.remaining_amount(ETH), 1.0));
        // Sell the rest at $4,000: basis 3000, gain 1000.
        let r2 = engine.sell(ETH, 1.0, 4_000.0, T0 + 30 * DAY);
        assert!(close(r2.short_term_gain, 1_000.0));
        assert!(close(r2.cost_basis_usd, 3_000.0));
    }

    #[test]
    fn gas_fee_lowers_the_gain_and_counts_in_fees() {
        let ts = 1_700_000_000;
        let trades = vec![raw(
            ts,
            "0x01",
            vec![leg(ETH, "ETH", 1.0)],
            vec![leg(USDC, "USDC", 3_000.0)],
            0.01, // 0.01 ETH gas
        )];
        let prices = price_table(&[(ts, ETH, 2_000.0), (ts, USDC, 1.0)]);
        let report = build_report(&trades, &prices);
        assert_eq!(report.trade_count, 1);
        let row = &report.trades[0];
        assert!(close(row.value_usd, 3_000.0));
        assert!(close(row.gas_usd, 20.0));
        // No lot for the ETH: zero basis. Gain = 3000 - 20 gas = 2980, short-term.
        assert!(close(row.cost_basis_usd, 0.0));
        assert!(close(row.short_term_gain, 2_980.0));
        assert!(close(row.gain_loss, 2_980.0));
        assert!(row.note.contains("No earlier purchase lot for ETH"));
        assert!(close(report.total_profit, 2_980.0));
        assert_eq!(report.total_loss, 0.0);
        assert!(close(report.total_fees, 20.0));
    }

    #[test]
    fn report_totals_split_short_term_and_long_term() {
        let ts1 = 1_700_000_000;
        let ts2 = ts1 + 30 * DAY;
        let ts3 = ts2 + 400 * DAY;

        let trades = vec![
            // Trade 1: buy 3000 USDC with 1 ETH (no ETH lot: zero basis, short-term).
            // Value $3,000, gas $20, gain +$2,980 short-term.
            raw(
                ts1,
                "0x01",
                vec![leg(ETH, "ETH", 1.0)],
                vec![leg(USDC, "USDC", 3_000.0)],
                0.01,
            ),
            // Trade 2: sell 1500 USDC for 0.5 ETH at $4,000.
            // Value $2,000, basis $1,500, gain +$500 short-term.
            raw(
                ts2,
                "0x02",
                vec![leg(USDC, "USDC", 1_500.0)],
                vec![leg(ETH, "ETH", 0.5)],
                0.0,
            ),
            // Trade 3: sell the 0.5 ETH (cost $4,000) for 1500 USDC at $3,000.
            // Value $1,500, basis $2,000, loss -$500 after 400 days: long-term.
            raw(
                ts3,
                "0x03",
                vec![leg(ETH, "ETH", 0.5)],
                vec![leg(USDC, "USDC", 1_500.0)],
                0.0,
            ),
        ];
        let prices = price_table(&[
            (ts1, ETH, 2_000.0),
            (ts1, USDC, 1.0),
            (ts2, ETH, 4_000.0),
            (ts2, USDC, 1.0),
            (ts3, ETH, 3_000.0),
            (ts3, USDC, 1.0),
        ]);
        let report = build_report(&trades, &prices);

        assert_eq!(report.trade_count, 3);
        assert_eq!(report.trades[0].date, "2023-11-14");

        // Trade 1
        assert!(close(report.trades[0].gain_loss, 2_980.0));
        assert!(close(report.trades[0].short_term_gain, 2_980.0));
        assert!(close(report.trades[0].long_term_gain, 0.0));
        // Trade 2
        assert!(close(report.trades[1].value_usd, 2_000.0));
        assert!(close(report.trades[1].cost_basis_usd, 1_500.0));
        assert!(close(report.trades[1].gain_loss, 500.0));
        // Trade 3 (long-term loss)
        assert!(close(report.trades[2].cost_basis_usd, 2_000.0));
        assert!(close(report.trades[2].gain_loss, -500.0));
        assert!(close(report.trades[2].long_term_gain, -500.0));
        assert!(close(report.trades[2].short_term_gain, 0.0));

        // Totals
        assert!(close(report.total_profit, 3_480.0));
        assert!(close(report.total_loss, 500.0));
        assert!(close(report.net_gain, 2_980.0));
        assert!(close(report.short_term_gain, 3_480.0));
        assert!(close(report.short_term_profit, 3_480.0));
        assert!(close(report.short_term_loss, 0.0));
        assert!(close(report.long_term_gain, -500.0));
        assert!(close(report.long_term_profit, 0.0));
        assert!(close(report.long_term_loss, 500.0));
        assert!(close(report.total_fees, 20.0));
    }

    #[test]
    fn trades_are_processed_oldest_first_even_if_input_is_unordered() {
        let ts1 = 1_700_000_000;
        let ts2 = ts1 + 30 * DAY;
        let trades = vec![
            // Newer trade listed first: sell 0.5 ETH for 1500 USDC (loss).
            raw(
                ts2,
                "0x02",
                vec![leg(ETH, "ETH", 0.5)],
                vec![leg(USDC, "USDC", 1_500.0)],
                0.0,
            ),
            // Older trade: buy 0.5 ETH with 1000 USDC.
            raw(
                ts1,
                "0x01",
                vec![leg(USDC, "USDC", 1_000.0)],
                vec![leg(ETH, "ETH", 0.5)],
                0.0,
            ),
        ];
        let prices = price_table(&[
            (ts1, ETH, 2_000.0),
            (ts1, USDC, 1.0),
            (ts2, ETH, 4_000.0),
            (ts2, USDC, 1.0),
        ]);
        let report = build_report(&trades, &prices);
        assert_eq!(report.trades[0].hash, "0x01");
        assert_eq!(report.trades[1].hash, "0x02");
        // 0.5 ETH bought for $1,000, sold for $1,500: +$500 (the USDC sale has zero basis).
        assert!(close(report.trades[1].cost_basis_usd, 1_000.0));
        assert!(close(report.trades[1].gain_loss, 500.0));
    }

    #[test]
    fn missing_price_adds_a_note_and_zero_value() {
        let ts = 1_700_000_000;
        let trades = vec![raw(
            ts,
            "0x01",
            vec![leg(DAI, "DAI", 100.0)],
            vec![leg(USDC, "USDC", 100.0)],
            0.0,
        )];
        // Only USDC has a price. DAI is missing.
        let prices = price_table(&[(ts, USDC, 1.0)]);
        let report = build_report(&trades, &prices);
        assert_eq!(report.trade_count, 1);
        assert!(close(report.trades[0].value_usd, 100.0));
        assert!(report.notes.iter().any(|n| n.contains("DAI")));
    }

    #[test]
    fn empty_report_has_zero_totals() {
        let report = build_report(&[], &PriceTable::new());
        assert_eq!(report.trade_count, 0);
        assert_eq!(report.total_profit, 0.0);
        assert_eq!(report.total_loss, 0.0);
        assert_eq!(report.total_fees, 0.0);
        assert!(report.trades.is_empty());
        assert!(report.years().is_empty());
    }

    #[test]
    fn year_filter_recomputes_totals() {
        // 2023-11-14 (ts1), 2023-12-14 (ts2), 2025-01-17 (ts3).
        let ts1 = 1_700_000_000;
        let ts2 = ts1 + 30 * DAY;
        let ts3 = ts2 + 400 * DAY;
        let trades = vec![
            raw(
                ts1,
                "0x01",
                vec![leg(ETH, "ETH", 1.0)],
                vec![leg(USDC, "USDC", 3_000.0)],
                0.01,
            ),
            raw(
                ts2,
                "0x02",
                vec![leg(USDC, "USDC", 1_500.0)],
                vec![leg(ETH, "ETH", 0.5)],
                0.0,
            ),
            raw(
                ts3,
                "0x03",
                vec![leg(ETH, "ETH", 0.5)],
                vec![leg(USDC, "USDC", 1_500.0)],
                0.0,
            ),
        ];
        let prices = price_table(&[
            (ts1, ETH, 2_000.0),
            (ts1, USDC, 1.0),
            (ts2, ETH, 4_000.0),
            (ts2, USDC, 1.0),
            (ts3, ETH, 3_000.0),
            (ts3, USDC, 1.0),
        ]);
        let report = build_report(&trades, &prices);
        assert_eq!(report.years(), vec![2025, 2023]);

        let y2023 = report.for_year(Some(2023));
        assert_eq!(y2023.trade_count, 2);
        assert!(close(y2023.total_profit, 3_480.0));
        assert!(close(y2023.total_loss, 0.0));
        assert!(close(y2023.short_term_gain, 3_480.0));
        assert!(close(y2023.long_term_gain, 0.0));
        assert!(close(y2023.total_fees, 20.0));

        let y2025 = report.for_year(Some(2025));
        assert_eq!(y2025.trade_count, 1);
        assert!(close(y2025.total_profit, 0.0));
        assert!(close(y2025.total_loss, 500.0));
        assert!(close(y2025.long_term_gain, -500.0));
        assert!(close(y2025.total_fees, 0.0));

        let y2024 = report.for_year(Some(2024));
        assert_eq!(y2024.trade_count, 0);
        assert_eq!(y2024.total_profit, 0.0);

        let all = report.for_year(None);
        assert_eq!(all.trade_count, 3);
        assert!(close(all.net_gain, 2_980.0));
    }
}
