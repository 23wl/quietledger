//! Supported chains. Ethereum is first and is the default.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChainId {
    Ethereum,
    Base,
    Optimism,
    Arbitrum,
    Polygon,
    Gnosis,
}

#[derive(Clone, Copy, Debug)]
pub struct ChainInfo {
    pub id: ChainId,
    pub name: &'static str,
    /// Symbol of the native coin (used for gas fees and native swaps).
    pub native_symbol: &'static str,
    /// Blockscout Etherscan-compatible API base URL (no API key needed for light use).
    pub blockscout_api: &'static str,
    /// Chain prefix used by the DefiLlama coins API.
    pub llama_prefix: &'static str,
}

/// All chains, Ethereum first.
pub const CHAINS: &[ChainInfo] = &[
    ChainInfo {
        id: ChainId::Ethereum,
        name: "Ethereum",
        native_symbol: "ETH",
        blockscout_api: "https://eth.blockscout.com/api",
        llama_prefix: "ethereum",
    },
    ChainInfo {
        id: ChainId::Base,
        name: "Base",
        native_symbol: "ETH",
        blockscout_api: "https://base.blockscout.com/api",
        llama_prefix: "base",
    },
    ChainInfo {
        id: ChainId::Optimism,
        name: "Optimism",
        native_symbol: "ETH",
        blockscout_api: "https://optimism.blockscout.com/api",
        llama_prefix: "optimism",
    },
    ChainInfo {
        id: ChainId::Arbitrum,
        name: "Arbitrum One",
        native_symbol: "ETH",
        blockscout_api: "https://arbitrum.blockscout.com/api",
        llama_prefix: "arbitrum",
    },
    ChainInfo {
        id: ChainId::Polygon,
        name: "Polygon",
        native_symbol: "POL",
        blockscout_api: "https://polygon.blockscout.com/api",
        llama_prefix: "polygon",
    },
    ChainInfo {
        id: ChainId::Gnosis,
        name: "Gnosis",
        native_symbol: "xDAI",
        blockscout_api: "https://gnosis.blockscout.com/api",
        llama_prefix: "gnosis",
    },
];

impl ChainId {
    pub fn info(self) -> &'static ChainInfo {
        CHAINS
            .iter()
            .find(|c| c.id == self)
            .expect("chain is in CHAINS")
    }

    pub fn name(self) -> &'static str {
        self.info().name
    }

    pub fn native_symbol(self) -> &'static str {
        self.info().native_symbol
    }

    /// Short slug used in file names.
    pub fn slug(self) -> &'static str {
        match self.id_str() {
            _ => self.id_str(),
        }
    }

    fn id_str(self) -> &'static str {
        match self {
            ChainId::Ethereum => "ethereum",
            ChainId::Base => "base",
            ChainId::Optimism => "optimism",
            ChainId::Arbitrum => "arbitrum",
            ChainId::Polygon => "polygon",
            ChainId::Gnosis => "gnosis",
        }
    }
}

impl Default for ChainId {
    fn default() -> Self {
        ChainId::Ethereum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ethereum_is_first_and_default() {
        assert_eq!(CHAINS[0].id, ChainId::Ethereum);
        assert_eq!(ChainId::default(), ChainId::Ethereum);
        assert_eq!(ChainId::Ethereum.name(), "Ethereum");
        assert_eq!(ChainId::Ethereum.native_symbol(), "ETH");
    }

    #[test]
    fn every_chain_has_https_endpoints() {
        for c in CHAINS {
            assert!(c.blockscout_api.starts_with("https://"), "{}", c.name);
            assert!(!c.llama_prefix.is_empty());
            assert!(!c.native_symbol.is_empty());
        }
    }

    #[test]
    fn chain_serde_round_trip() {
        for c in CHAINS {
            let json = serde_json::to_string(&c.id).unwrap();
            let back: ChainId = serde_json::from_str(&json).unwrap();
            assert_eq!(back, c.id);
        }
    }
}
