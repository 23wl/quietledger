#[cfg(target_arch = "wasm32")]
fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(quietledger_lib::app::App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("QuietLedger is a WebAssembly app. Build it with: trunk build --release");
}
