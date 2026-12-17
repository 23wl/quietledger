//! Data shapes returned by the Blockscout Etherscan-compatible API.

use serde::Deserialize;

/// The zero address stands for native ETH in prices and inventory keys.
pub const ETH_ADDRESS: &str = "0x0000000000000000000000000000000000000000";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct NormalTx {
    #[serde(default)]
    pub hash: String,
    #[serde(default, rename = "timeStamp")]
    pub time_stamp: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub value: String,
    #[serde(default, rename = "gasUsed")]
    pub gas_used: String,
    #[serde(default, rename = "gasPrice")]
    pub gas_price: String,
    #[serde(default, rename = "isError")]
    pub is_error: String,
    #[serde(default, rename = "txreceipt_status")]
    pub tx_receipt_status: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct TokenTx {
    #[serde(default)]
    pub hash: String,
    #[serde(default, rename = "timeStamp")]
    pub time_stamp: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub value: String,
    #[serde(default, rename = "contractAddress")]
    pub contract_address: String,
    #[serde(default, rename = "tokenSymbol")]
    pub token_symbol: String,
    #[serde(default, rename = "tokenDecimal")]
    pub token_decimal: String,
}
