//! Owner config. One TOML file at the repo root is compiled into the site.

use serde::Deserialize;

pub const CONFIG_TEXT: &str = include_str!("../quietledger.config.toml");

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AppConfig {
    pub site: SiteConfig,
    pub payment: PaymentConfig,
    pub ethereum: EthereumConfig,
    pub prices: PricesConfig,
}

fn default_unlock_key() -> String {
    "quietledger_unlocked_v1".to_string()
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SiteConfig {
    pub price_label: String,
    #[serde(default = "default_unlock_key")]
    pub unlock_storage_key: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PaymentConfig {
    pub provider: String,
    pub checkout_url: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EthereumConfig {
    pub api_url: String,
    #[serde(default)]
    pub api_key: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PricesConfig {
    pub api_url: String,
    #[serde(default)]
    pub api_key: String,
}

impl AppConfig {
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// Load the embedded config. Panics only if the owner broke the config file.
    pub fn load() -> Self {
        match Self::parse(CONFIG_TEXT) {
            Ok(c) => c,
            Err(e) => panic!("quietledger.config.toml is not valid: {e}"),
        }
    }

    /// True when the checkout link looks like a real URL and not the placeholder.
    pub fn payment_configured(&self) -> bool {
        let url = self.payment.checkout_url.trim();
        (url.starts_with("https://") || url.starts_with("http://")) && !url.contains("REPLACE")
    }

    pub fn ethereum_key_label(&self) -> String {
        crate::util::mask_key(&self.ethereum.api_key)
    }

    pub fn prices_key_label(&self) -> String {
        crate::util::mask_key(&self.prices.api_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_config_is_valid() {
        let c = AppConfig::load();
        assert_eq!(c.site.price_label, "$29 one-time in USDC");
        assert_eq!(c.site.unlock_storage_key, "quietledger_unlocked_v1");
        assert!(!c.payment.provider.is_empty());
        assert!(c.ethereum.api_url.starts_with("https://"));
        assert!(c.prices.api_url.starts_with("https://"));
        assert!(!c.ethereum_key_label().is_empty());
    }

    #[test]
    fn placeholder_link_is_not_configured() {
        let c = AppConfig::load();
        assert!(!c.payment_configured());
    }

    #[test]
    fn real_link_is_configured() {
        let text = CONFIG_TEXT.replace(
            "https://nowpayments.io/payment/?iid=REPLACE_WITH_YOUR_PAYMENT_LINK_ID",
            "https://nowpayments.io/payment/?iid=abc123",
        );
        let c = AppConfig::parse(&text).unwrap();
        assert!(c.payment_configured());
    }

    #[test]
    fn bad_config_is_an_error() {
        assert!(AppConfig::parse("not toml = = =").is_err());
    }
}
