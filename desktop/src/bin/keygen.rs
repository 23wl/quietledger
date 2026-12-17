//! License key generator for the owner.
//!
//! Run:  cargo run --bin quietledger-keygen
//!
//! It prints a new Ed25519 key pair and one sample license key.
//! Paste the PUBLIC key hex into `LICENSE_PUBLIC_KEY_HEX` in `src/license.rs`
//! and rebuild the app. Keep the SECRET key private. Use it to sign keys with:
//!   cargo run --bin quietledger-keygen -- sign <SECRET_HEX> <buyer-id>

use quietledger_desktop::license::{generate_keypair, sign_license};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "sign" {
        match sign_license(&args[2], &args[3]) {
            Ok(key) => println!("{}", key),
            Err(e) => {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }
    if args.len() > 1 && args[1] != "new" {
        eprintln!("usage:\n  quietledger-keygen\n  quietledger-keygen sign <secret_hex> <buyer_id>");
        std::process::exit(2);
    }
    let (public_hex, secret_hex) = generate_keypair();
    println!("QuietLedger license key pair");
    println!("PUBLIC key (paste into src/license.rs LICENSE_PUBLIC_KEY_HEX):");
    println!("{}", public_hex);
    println!("SECRET key (keep private, never ship it):");
    println!("{}", secret_hex);
    match sign_license(&secret_hex, "sample-buyer") {
        Ok(key) => println!("Sample license key for buyer 'sample-buyer':\n{}", key),
        Err(e) => eprintln!("could not sign sample key: {}", e),
    }
}
