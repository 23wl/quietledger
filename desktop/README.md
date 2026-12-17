# QuietLedger Desktop

A private crypto tax report app for Linux, Windows and Mac. It is a native app written in Rust with egui (eframe). It runs fully on your machine: no account, no backend, no telemetry.

Paste an Ethereum wallet address (or pick another supported chain), press **Run report**, and get a FIFO tax report with a sortable trade table, summary cards, a year filter, and JSON, CSV and PDF save options.

## Features

- **Three views:** New report, Report, Settings.
- **New report:** wallet address input with a format check, chain picker (Ethereum first: Ethereum, Base, Optimism, Arbitrum One, Polygon, Gnosis), Run button, and a progress bar while transfers, swaps and prices are fetched.
- **Report:** summary cards (total gain, total loss, short-term, long-term, fees, trades), a sortable trade table (date, sold asset, received asset, USD value, cost basis, gain or loss, term), and a year filter.
- **FIFO cost basis:** separate module (`src/tax.rs`) with unit tests. The oldest lot is sold first. Held 365 days or less is short-term; more is long-term. Gas fees count as a cost.
- **Local files:** save and load reports as JSON. Export CSV and PDF. Files are written to the app data folder (or loaded from any path you type).
- **Offline license check:** Ed25519 signature check in `src/license.rs`. No network call.
- **Settings:** optional API keys in a local `config.toml`, theme (System / Light / Dark), currency (USD).
- **One network module:** every HTTP call goes through `src/net.rs`.

## API keys

**No API keys are required.**

- Ethereum data: Blockscout public API (no key for light use). A free Blockscout API key from <https://dev.blockscout.com> is optional and raises rate limits. Paste it in Settings.
- Prices: DefiLlama public price API (no key). The free API needs no key.
- A payment/link key is not used by the desktop app.

## Project layout

```
desktop/
├── Cargo.toml                  own crate (eframe/egui, ureq, serde, ed25519-dalek)
├── Cargo.lock                  locked dependency versions (used by CI with --locked)
├── README.md
├── LICENSE
├── assets/
│   ├── icon.png                app icon
│   └── fonts/DejaVuSans.ttf    bundled font for the UI fallback and the PDF export
├── packaging/
│   ├── quietledger.desktop     Linux menu entry
│   ├── linux-appimage.sh       builds the AppImage
│   ├── macos-dmg.sh            builds the universal .app and .dmg
│   └── wix/main.wxs            WiX source for the .msi
└── src/
    ├── main.rs                 native entry point (eframe)
    ├── lib.rs                  module list
    ├── net.rs                  ONE HTTP module
    ├── chains.rs               chains, Ethereum first
    ├── data.rs                 Blockscout fetch + swap detection
    ├── pricing.rs              DefiLlama historical prices
    ├── tax.rs                  FIFO engine and report builder
    ├── storage.rs              config, app folders, save/load JSON
    ├── export.rs               CSV and PDF (bundled font)
    ├── license.rs              offline license check
    ├── fonts.rs                system font fallback + bundled font
    ├── util.rs                 formatting and address check
    ├── bin/keygen.rs           license key generator (owner tool)
    └── ui.rs                   egui views
```

## Build and run

Install Rust (stable) from <https://rustup.rs>. Commands below run in the `desktop/` folder.

### Linux

No extra system libraries are needed to build. At runtime you need a normal desktop with OpenGL and X11 or Wayland.

```sh
cd desktop
cargo run --release                         # run the app
cargo test                                  # unit tests + headless UI layout tests
cargo build --release --locked              # binary: target/release/quietledger

# Installers (x86_64):
cargo install cargo-deb --locked
cargo deb --no-build --no-strip             # target/debian/*.deb
bash packaging/linux-appimage.sh            # target/appimage/QuietLedger-0.1.0-x86_64.AppImage
```

Install the .deb with `sudo apt install ./target/debian/quietledger-desktop_0.1.0_amd64.deb`. Make the AppImage executable with `chmod +x` and run it.

### Windows

Build on Windows with the MSVC toolchain (Visual Studio Build Tools, as usual for Rust).

```powershell
cd desktop
cargo run --release
cargo test
cargo build --release --locked              # target\release\quietledger.exe

# MSI (WiX Toolset 3.x: choco install wixtoolset -y):
New-Item -ItemType Directory -Force -Path target\wix | Out-Null
candle.exe -arch x64 -out target\wix\main.wixobj packaging\wix\main.wxs
light.exe -out target\wix\QuietLedger_0.1.0_x64_en-US.msi target\wix\main.wixobj
```

The portable `.exe` is `target\release\quietledger.exe`. The `.msi` installs to `C:\Program Files\QuietLedger` and adds a Start Menu shortcut.

### macOS

```sh
cd desktop
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo run --release
cargo test
bash packaging/macos-dmg.sh                 # target/dmg/QuietLedger-0.1.0-universal.dmg
```

The script builds both architectures, joins them with `lipo`, makes `QuietLedger.app`, and packs the universal `.dmg`. The app is ad-hoc signed. On first open, right-click the app and choose **Open** if Gatekeeper asks.

### High-DPI and window size

The window opens at 1180 x 800 points and can shrink to 860 x 600. egui scales with the system pixel ratio on Windows and on Retina screens on Mac. The UI tests run all three views headless at scale factors 1.0, 1.25, 1.5, 1.75 and 2.0 with several window sizes, including 2560 x 1600 at 200%.

### Fonts

- The UI loads a system font when it finds one (Segoe UI on Windows, SFNS/Arial on macOS, DejaVu/Liberation/Noto/Ubuntu on Linux) and keeps the bundled DejaVu Sans as a fallback. The font in use is shown in Settings.
- The PDF export always embeds the bundled DejaVu Sans from `assets/fonts/DejaVuSans.ttf` (compiled into the binary), so exported PDFs look the same on every system.

## License key setup (owner)

The app checks license keys offline with an Ed25519 public key built into the binary. The placeholder in `src/license.rs` means "not configured": until you replace it, the Report view stays in preview mode.

1. Make a key pair and a sample key:

   ```sh
   cd desktop
   cargo run --bin quietledger-keygen
   ```

2. Paste the printed **PUBLIC** key hex into `LICENSE_PUBLIC_KEY_HEX` in `src/license.rs` and rebuild.
3. Keep the **SECRET** key private. Sign a key for a buyer with:

   ```sh
   cargo run --bin quietledger-keygen -- sign <SECRET_HEX> buyer-id
   ```

A license key looks like `QL1.<payload>.<signature>`. Without a valid key, the Report view shows the summary cards and the first 5 trades; with a valid key, all trades, CSV export and PDF export are enabled.

## Settings and data folders

Settings are stored in `config.toml`; reports and exports go to the data folder:

| System | Config | Data |
| --- | --- | --- |
| Linux | `~/.config/quietledger/config.toml` | `~/.local/share/quietledger/` (`reports/`, `exports/`) |
| Windows | `%APPDATA%\QuietLedger\QuietLedger\config\config.toml` | `%APPDATA%\QuietLedger\QuietLedger\data\` (`reports\`, `exports\`) |
| macOS | `~/Library/Application Support/com.QuietLedger.QuietLedger/config.toml` | `~/Library/Application Support/com.QuietLedger.QuietLedger/` (`reports/`, `exports/`) |

## GitHub Actions

`.github/workflows/desktop-builds.yml` (name **Desktop builds**) runs on every push to `main` and on manual dispatch. It has three jobs:

- **Linux x86_64:** tests, release build, `.deb` (cargo-deb), `.AppImage`.
- **Windows x86_64:** tests, release build, `.exe`, `.msi` (WiX).
- **macOS universal:** tests, release builds for Apple Silicon and Intel, `.dmg`.

Each job uploads its installers as a build artifact. The workflow only works in `desktop/` and does not touch the website deploy workflow.

## Limits

- This is an estimate, not tax advice.
- A trade is a swap found in public transfer data: one transaction that sends an asset and receives another. Plain transfers, income, staking rewards and airdrops are not full tax events here.
- If no earlier purchase lot exists, the missing amount uses a $0 cost basis and short-term treatment, with a note.
- Public APIs can rate-limit or change. Missing prices show as `$0` with a note.
