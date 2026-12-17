# QuietLedger

QuietLedger is a private crypto tax report tool. A user enters an Ethereum wallet address and gets a crypto tax report. Everything runs in the user's browser. There is no backend server and no database.

The site is a static single-page app written in Rust. It uses Leptos and Trunk and compiles to WebAssembly. Free static hosting (Cloudflare Pages or GitHub Pages) serves the files.

## What it does

- **Landing section:** headline, short how-it-works list, and the price line: `$29 one-time in USDC`.
- **Address input:** checks the format (`0x` plus 40 hex characters), then fetches normal transfers and token transfers from a public Etherscan-compatible API (Blockscout by default).
- **Trade list:** finds swaps (one transaction that sends an asset and receives another asset). Each trade shows date, what was sold, what was received, USD value at that moment, gas fee, cost basis, and gain or loss. USD prices come from a public price API (DefiLlama by default) for each trade time. Gas fees count as a cost.
- **FIFO matching:** the oldest coin is sold first. Gains are split into short-term (held 365 days or less) and long-term (held more than 365 days).
- **Free preview:** total profit, total loss, and the number of trades. Then a pay button.
- **Paywall:** a hosted checkout link from the config file opens in a new tab. When the user comes back, a button unlocks the full report. The unlock is on the user's honor and is kept in the browser's local storage.
- **Exports:** CSV and PDF are generated in the browser and downloaded. No file goes to a server.
- **Settings panel:** shows the price line, payment link, API URLs, and masked API keys. All values come from one config file.
- **Privacy note:** no analytics scripts, no address logging, no cookies.
- **Style:** dark and light mode, plain words, mobile friendly.

## Honest limits

- This is an estimate, not tax advice. Check important numbers with a tax professional.
- A "trade" here is a swap detected from public transfer data: one transaction where the wallet sends one asset and receives another. Plain transfers, income, staking rewards, airdrops, and fee-on-transfer details are not full tax events in this tool.
- If no earlier purchase lot exists for a sold coin, the missing amount uses a $0 cost basis and short-term treatment. The report adds a note.
- Public APIs can rate-limit or change. If prices fail, the tool retries and adds a note. Trades with no price show `$0`.
- The wallet address is sent to the public APIs (Blockscout and DefiLlama) from the browser. Those providers see the request. QuietLedger has no server that sees it.
- API keys and the payment link are compiled into public static files. Use free keys with limits only.

## Project files

```
Cargo.toml                  Rust crate and wasm dependencies
Trunk.toml                  Trunk build and serve settings
index.html                  Page shell and theme boot script
styles.css                  Dark and light theme
quietledger.config.toml     The one owner config file
src/main.rs                 wasm entry point
src/lib.rs                  Module list
src/config.rs               Config loading and checks
src/models.rs               Blockscout response shapes
src/trades.rs               Finds swaps in transfers
src/tax.rs                  FIFO engine, gains, report builder + tests
src/export.rs               CSV and PDF writers + tests
src/util.rs                 Address check, money and date format + tests
src/api.rs                  Browser fetches (wasm only)
src/app.rs                  Leptos UI (wasm only)
.github/workflows/deploy.yml  GitHub Pages build and deploy
```

## Run locally

Install Rust (stable) and Trunk. Then:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked      # or download a release binary from GitHub
trunk serve                        # http://127.0.0.1:3000
```

Build a release into `dist/`:

```sh
trunk build --release
```

Run the tests (FIFO math, swap detection, CSV/PDF, config):

```sh
cargo test
```

## Owner config

Edit `quietledger.config.toml` before you build. Rebuild after every change.

| Key | What it is |
| --- | --- |
| `site.price_label` | Price text in the hero and paywall. Default: `$29 one-time in USDC`. |
| `site.unlock_storage_key` | Local-storage key for the honor unlock. Change it to cancel old unlocks. |
| `payment.provider` | Name shown in the paywall and Settings. |
| `payment.checkout_url` | Hosted checkout link. The placeholder disables the Pay button. |
| `ethereum.api_url` | Etherscan-compatible Ethereum data API. Default: `https://eth.blockscout.com/api`. |
| `ethereum.api_key` | Optional. Sent as `apikey=...`. Empty means no key. |
| `prices.api_url` | Historical price API. Default: `https://coins.llama.fi`. |
| `prices.api_key` | Optional. Sent as `Authorization: Bearer ...`. Empty means no key. |

### API keys you need

**No API keys are required.** The default APIs work without keys.

Optional free items:

1. **Payment link (needed to take money):** make a hosted payment link or invoice in NOWPayments or Coinbase Commerce for $29 in USDC and paste it into `payment.checkout_url`. This is the only value you must change before launch.
2. **Blockscout API key (optional, free):** get one at <https://dev.blockscout.com> for higher rate limits. Put it in `ethereum.api_key`.
3. **Price API key:** the free DefiLlama API needs no key. Leave `prices.api_key` empty.

## Deploy

### Cloudflare Pages

Option A: connect the repo, then use:

- Build command: `curl -sSL -o trunk.tar.gz https://github.com/trunk-rs/trunk/releases/download/v0.22.2/trunk-x86_64-unknown-linux-gnu.tar.gz && tar -xzf trunk.tar.gz && sudo mv trunk /usr/local/bin/trunk && rustup target add wasm32-unknown-unknown && trunk build --release`
- Output directory: `dist`

Option B: build locally and upload the folder (free):

```sh
trunk build --release
npx wrangler pages deploy dist --project-name quietledger
```

### GitHub Pages

The repo includes `.github/workflows/deploy.yml`. In the repository settings, open **Settings → Pages** and set **Source** to **GitHub Actions**. Each push to `main` runs the tests, builds with `--public-url "/quietledger/"`, and deploys. For a different repo name, the workflow uses the repo name automatically.

Manual build for a GitHub Pages project site:

```sh
trunk build --release --public-url "/quietledger/"
```

## Privacy

- No analytics scripts.
- No cookies.
- No backend and no address logging.
- Local storage keeps only the theme choice and the unlock flag.
- Report files are generated in the browser and downloaded directly.

## License

MIT
