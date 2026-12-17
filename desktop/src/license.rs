//! Offline license check with Ed25519.
//!
//! A license key looks like:  QL1.<base64 payload>.<base64 signature>
//! The payload is `quietledger:pro:<buyer id>`. The signature is checked
//! against the public key built into the app. No network call is made.
//!
//! OWNER: paste your public key below (64 hex characters).
//! Make a key pair and a sample key with:
//!     cargo run --bin quietledger-keygen
//! Keep the secret key private. Sign keys for buyers with:
//!     cargo run --bin quietledger-keygen -- sign <SECRET_HEX> <buyer-id>

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// Paste your Ed25519 PUBLIC key here as 64 hex characters (32 bytes).
/// This placeholder means "not configured": no key can verify until you replace it.
pub const LICENSE_PUBLIC_KEY_HEX: &str = "REPLACE_WITH_64_HEX_PUBLIC_KEY";

pub const LICENSE_PREFIX: &str = "QL1";
pub const PAYLOAD_PREFIX: &str = "quietledger:pro:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LicenseStatus {
    Valid { buyer: String },
    Invalid(String),
    /// The app was built without a public key (placeholder still in place).
    NotConfigured,
}

impl LicenseStatus {
    pub fn is_valid(&self) -> bool {
        matches!(self, LicenseStatus::Valid { .. })
    }

    pub fn label(&self) -> String {
        match self {
            LicenseStatus::Valid { buyer } => format!("Licensed to {}", buyer),
            LicenseStatus::Invalid(reason) => format!("Not licensed: {}", reason),
            LicenseStatus::NotConfigured => {
                "License check is not set up in this build. The owner must add a public key in src/license.rs and rebuild.".to_string()
            }
        }
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let t = text.trim();
    if t.len() % 2 != 0 || t.is_empty() {
        return None;
    }
    let bytes = t.as_bytes();
    let mut out = Vec::with_capacity(t.len() / 2);
    for pair in bytes.chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

/// Parse a 64-hex-character Ed25519 public key. Returns None for the placeholder or bad input.
pub fn parse_public_key(hex: &str) -> Option<VerifyingKey> {
    let bytes = hex_decode(hex)?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    VerifyingKey::from_bytes(&arr).ok()
}

/// Check a license key against a public key. Returns the buyer id on success.
pub fn verify_with_key(public_key: &VerifyingKey, key: &str) -> Result<String, String> {
    let mut parts = key.trim().split('.');
    let (Some(prefix), Some(payload_b64), Some(sig_b64), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("License key format is not valid.".to_string());
    };
    if prefix != LICENSE_PREFIX {
        return Err("License key format is not valid.".to_string());
    }
    let payload = B64
        .decode(payload_b64)
        .map_err(|_| "License key payload is not valid.".to_string())?;
    let sig_bytes = B64
        .decode(sig_b64)
        .map_err(|_| "License key signature is not valid.".to_string())?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "License key signature is not valid.".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);
    public_key
        .verify_strict(&payload, &sig)
        .map_err(|_| "License key signature does not match.".to_string())?;
    let text = String::from_utf8(payload).map_err(|_| "License key payload is not valid.".to_string())?;
    let buyer = text.strip_prefix(PAYLOAD_PREFIX).unwrap_or(&text).trim().to_string();
    if buyer.is_empty() {
        return Err("License key payload is empty.".to_string());
    }
    Ok(buyer)
}

/// Check a license key with the public key built into this app.
pub fn verify_license(key: &str) -> LicenseStatus {
    let key = key.trim();
    if key.is_empty() {
        return LicenseStatus::Invalid("No license key entered.".to_string());
    }
    let Some(public_key) = parse_public_key(LICENSE_PUBLIC_KEY_HEX) else {
        return LicenseStatus::NotConfigured;
    };
    match verify_with_key(&public_key, key) {
        Ok(buyer) => LicenseStatus::Valid { buyer },
        Err(reason) => LicenseStatus::Invalid(reason),
    }
}

/// Sign a license key for a buyer with a secret key (64 hex characters).
pub fn sign_license(secret_hex: &str, buyer: &str) -> Result<String, String> {
    let bytes = hex_decode(secret_hex).ok_or_else(|| "Secret key must be 64 hex characters.".to_string())?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "Secret key must be 64 hex characters.".to_string())?;
    let signing_key = SigningKey::from_bytes(&arr);
    let buyer = buyer.trim();
    if buyer.is_empty() {
        return Err("Buyer id must not be empty.".to_string());
    }
    let payload = format!("{}{}", PAYLOAD_PREFIX, buyer);
    let sig = signing_key.sign(payload.as_bytes());
    Ok(format!(
        "{}.{}.{}",
        LICENSE_PREFIX,
        B64.encode(payload.as_bytes()),
        B64.encode(sig.to_bytes())
    ))
}

/// Make a new key pair. Returns (public_hex, secret_hex).
pub fn generate_keypair() -> (String, String) {
    let mut rng = rand_core::OsRng;
    let signing_key = SigningKey::generate(&mut rng);
    (
        hex_encode(signing_key.verifying_key().as_bytes()),
        hex_encode(&signing_key.to_bytes()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fixed test keys so the tests do not depend on random values.
    const TEST_SECRET: &str = "0707070707070707070707070707070707070707070707070707070707070707";

    fn test_public() -> VerifyingKey {
        let bytes: [u8; 32] = hex_decode(TEST_SECRET).unwrap().try_into().unwrap();
        SigningKey::from_bytes(&bytes).verifying_key()
    }

    #[test]
    fn valid_key_verifies_and_returns_buyer() {
        let key = sign_license(TEST_SECRET, "alice@example.com").unwrap();
        assert!(key.starts_with("QL1."));
        let vk = test_public();
        assert_eq!(verify_with_key(&vk, &key).unwrap(), "alice@example.com");
    }

    #[test]
    fn tampered_payload_fails() {
        let key = sign_license(TEST_SECRET, "alice").unwrap();
        let parts: Vec<&str> = key.split('.').collect();
        let forged_payload = B64.encode(b"quietledger:pro:mallory");
        let forged = format!("QL1.{}.{}", forged_payload, parts[2]);
        let vk = test_public();
        assert!(verify_with_key(&vk, &forged).is_err());
    }

    #[test]
    fn wrong_public_key_fails() {
        let key = sign_license(TEST_SECRET, "alice").unwrap();
        let (other_public_hex, _) = generate_keypair();
        let other = parse_public_key(&other_public_hex).unwrap();
        assert!(verify_with_key(&other, &key).is_err());
    }

    #[test]
    fn malformed_keys_fail_cleanly() {
        let vk = test_public();
        for bad in ["", "hello", "QL1.only-two", "QL2.abc.def", "QL1.!!!.!!!", "QL1.YQ.YQ"] {
            assert!(verify_with_key(&vk, bad).is_err(), "should reject {:?}", bad);
        }
    }

    #[test]
    fn generated_pair_round_trips() {
        let (public_hex, secret_hex) = generate_keypair();
        assert_eq!(public_hex.len(), 64);
        assert_eq!(secret_hex.len(), 64);
        let vk = parse_public_key(&public_hex).unwrap();
        let key = sign_license(&secret_hex, "bob").unwrap();
        assert_eq!(verify_with_key(&vk, &key).unwrap(), "bob");
    }

    #[test]
    fn placeholder_public_key_means_not_configured() {
        assert!(parse_public_key(LICENSE_PUBLIC_KEY_HEX).is_none());
        assert_eq!(verify_license("QL1.abc.def"), LicenseStatus::NotConfigured);
        assert!(matches!(verify_license(""), LicenseStatus::Invalid(_)));
    }
}
