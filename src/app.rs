//! Leptos single-page UI. Wasm only.

use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlAnchorElement;

use crate::api::{run_analysis, Analysis};
use crate::config::AppConfig;
use crate::export::{base64_encode, report_to_csv, report_to_pdf};
use crate::util::{
    format_signed_usd, format_usd, is_valid_address, mask_key, short_addr, short_hash,
};

const THEME_KEY: &str = "quietledger_theme";

#[derive(Clone, Debug, PartialEq)]
enum Status {
    Idle,
    Working { percent: u8, message: String },
    Error(String),
    Ready,
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn read_unlock(key: &str) -> bool {
    storage()
        .and_then(|s| s.get_item(key).ok().flatten())
        .map(|v| v == "1")
        .unwrap_or(false)
}

fn set_unlock(key: &str, on: bool) {
    if let Some(s) = storage() {
        if on {
            let _ = s.set_item(key, "1");
        } else {
            let _ = s.remove_item(key);
        }
    }
}

fn current_theme() -> String {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
        .and_then(|e| e.get_attribute("data-theme"))
        .unwrap_or_else(|| "dark".to_string())
}

fn apply_theme(theme: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = el.set_attribute("data-theme", theme);
    }
    if let Some(s) = storage() {
        let _ = s.set_item(THEME_KEY, theme);
    }
}

fn now_unix() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

/// Download a file from a data URL. Nothing touches a server.
fn download_data_url(filename: &str, href: &str) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(el) = doc.create_element("a") else {
        return;
    };
    let Ok(a) = el.dyn_into::<HtmlAnchorElement>() else {
        return;
    };
    a.set_href(href);
    a.set_download(filename);
    let _ = a.click();
}

#[component]
pub fn App() -> impl IntoView {
    let config: &'static AppConfig = Box::leak(Box::new(AppConfig::load()));
    let (address, set_address) = signal(String::new());
    let status = RwSignal::new(Status::Idle);
    let analysis = RwSignal::new(None::<Analysis>);
    let unlocked = RwSignal::new(read_unlock(&config.site.unlock_storage_key));
    let theme = RwSignal::new(current_theme());

    let run = move |addr: String| {
        if !is_valid_address(&addr) {
            status.set(Status::Error(
                "Enter a valid Ethereum address: 0x followed by 40 hex characters.".to_string(),
            ));
            return;
        }
        status.set(Status::Working {
            percent: 5,
            message: "Checking the address...".to_string(),
        });
        analysis.set(None);
        leptos::task::spawn_local(async move {
            match run_analysis(addr.trim(), config, move |percent, message| {
                status.set(Status::Working { percent, message });
            })
            .await
            {
                Ok(result) => {
                    analysis.set(Some(result));
                    status.set(Status::Ready);
                }
                Err(message) => status.set(Status::Error(message)),
            }
        });
    };

    let results = move || {
        let state = status.get();
        if let Status::Error(message) = state.clone() {
            return view! { <div class="banner error" role="alert">{message}</div> }.into_any();
        }
        if state != Status::Ready {
            return ().into_any();
        }
        let Some(result) = analysis.get() else {
            return ().into_any();
        };
        let report = result.report;
        let wallet = result.address;
        let is_unlocked = unlocked.get();

        let notes_view = if report.notes.is_empty() {
            ().into_any()
        } else {
            view! {
                <div class="notes">
                    <strong>"Notes"</strong>
                    <ul>
                        {report.notes.iter().map(|n| view! { <li>{n.clone()}</li> }).collect_view()}
                    </ul>
                </div>
            }
            .into_any()
        };

        let mut trade_rows = Vec::new();
        for t in &report.trades {
            let mut terms: Vec<String> = Vec::new();
            if t.short_term_gain.abs() > 0.005 {
                terms.push(format!("ST {}", format_signed_usd(t.short_term_gain)));
            }
            if t.long_term_gain.abs() > 0.005 {
                terms.push(format!("LT {}", format_signed_usd(t.long_term_gain)));
            }
            let term = if terms.is_empty() {
                "-".to_string()
            } else {
                terms.join(" / ")
            };
            let cls = if t.gain_loss >= 0.0 { "pos" } else { "neg" };
            trade_rows.push(
                view! {
                    <tr>
                        <td>
                            <span>{t.date.clone()}</span>
                            <br />
                            <span class="muted mono small">{short_hash(&t.hash)}</span>
                        </td>
                        <td>{t.sold.clone()}</td>
                        <td>{t.received.clone()}</td>
                        <td class="num">{format_usd(t.value_usd)}</td>
                        <td class="num">{format_usd(t.gas_usd)}</td>
                        <td class="num">{format_usd(t.cost_basis_usd)}</td>
                        <td class=format!("num {}", cls)>
                            <span>{format_signed_usd(t.gain_loss)}</span>
                            <br />
                            <span class="muted small">{term}</span>
                        </td>
                    </tr>
                }
                .into_any(),
            );
        }

        let wallet_csv = wallet.clone();
        let report_csv = report.clone();
        let wallet_pdf = wallet.clone();
        let report_pdf = report.clone();

        let unlocked_view = if is_unlocked {
            Some(
                view! {
                    <div class="full-report">
                        <div class="row between wrap">
                            <h3>"Full report"</h3>
                            <span class="badge">"Unlocked"</span>
                        </div>
                        <div class="stats">
                            <div class="stat">
                                <span class="stat-label">"Short-term net"</span>
                                <span class="stat-value">{format_signed_usd(report.short_term_gain)}</span>
                                <span class="stat-sub muted small">
                                    "Profit " {format_usd(report.short_term_profit)}
                                    " / Loss " {format_usd(report.short_term_loss)}
                                </span>
                            </div>
                            <div class="stat">
                                <span class="stat-label">"Long-term net"</span>
                                <span class="stat-value">{format_signed_usd(report.long_term_gain)}</span>
                                <span class="stat-sub muted small">
                                    "Profit " {format_usd(report.long_term_profit)}
                                    " / Loss " {format_usd(report.long_term_loss)}
                                </span>
                            </div>
                            <div class="stat">
                                <span class="stat-label">"Net gain"</span>
                                <span class="stat-value">{format_signed_usd(report.net_gain)}</span>
                                <span class="stat-sub muted small">"Profit minus loss"</span>
                            </div>
                        </div>
                        <div class="table-wrap">
                            <table class="trades">
                                <thead>
                                    <tr>
                                        <th>"Date (UTC)"</th>
                                        <th>"Sold"</th>
                                        <th>"Received"</th>
                                        <th class="num">"Value (USD)"</th>
                                        <th class="num">"Gas fee"</th>
                                        <th class="num">"Cost basis"</th>
                                        <th class="num">"Gain / loss"</th>
                                    </tr>
                                </thead>
                                <tbody>{trade_rows.into_iter().collect_view()}</tbody>
                            </table>
                        </div>
                        <p class="muted small">
                            "Gain or loss is after gas fees. ST = short-term (held 1 year or less). LT = long-term (held more than 1 year)."
                        </p>
                        <div class="actions">
                            <button
                                type="button"
                                class="btn primary"
                                on:click=move |_| {
                                    let csv = report_to_csv(&report_csv, &wallet_csv, now_unix());
                                    let encoded = js_sys::encode_uri_component(&csv)
                                        .as_string()
                                        .unwrap_or_default();
                                    let name = format!("quietledger-{}.csv", short_addr(&wallet_csv));
                                    download_data_url(&name, &format!("data:text/csv;charset=utf-8,{}", encoded));
                                }
                            >
                                "Download CSV"
                            </button>
                            <button
                                type="button"
                                class="btn primary"
                                on:click=move |_| {
                                    let pdf = report_to_pdf(&report_pdf, &wallet_pdf, now_unix());
                                    let encoded = base64_encode(&pdf);
                                    let name = format!("quietledger-{}.pdf", short_addr(&wallet_pdf));
                                    download_data_url(&name, &format!("data:application/pdf;base64,{}", encoded));
                                }
                            >
                                "Download PDF"
                            </button>
                            <button
                                type="button"
                                class="btn ghost"
                                on:click=move |_| {
                                    set_unlock(&config.site.unlock_storage_key, false);
                                    unlocked.set(false);
                                }
                            >
                                "Lock report"
                            </button>
                        </div>
                    </div>
                }
                .into_any(),
            )
        } else {
            None
        };

        let paywall_view = if is_unlocked {
            None
        } else {
            let configured = config.payment_configured();
            let checkout = config.payment.checkout_url.clone();
            let provider = config.payment.provider.clone();
            let price = config.site.price_label.clone();
            Some(
                view! {
                    <div class="paywall">
                        <p>
                            "The preview is free. Unlock the full report to see every trade, the short-term and long-term totals, and to export CSV and PDF files."
                        </p>
                        <p class="price">
                            <strong>{price}</strong>
                            " · "
                            <span class="muted">{provider}</span>
                        </p>
                        <div class="actions">
                            {if configured {
                                view! {
                                    <a
                                        class="btn primary"
                                        href=checkout
                                        target="_blank"
                                        rel="noopener noreferrer"
                                    >
                                        "Pay and open checkout"
                                    </a>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <span class="banner warn">
                                        "No checkout link is set yet. The owner must add it to quietledger.config.toml and rebuild."
                                    </span>
                                }
                                .into_any()
                            }}
                            <button
                                type="button"
                                class="btn"
                                on:click=move |_| {
                                    set_unlock(&config.site.unlock_storage_key, true);
                                    unlocked.set(true);
                                }
                            >
                                "I have paid. Show my full report."
                            </button>
                        </div>
                        <p class="muted small">
                            "Checkout opens in a new tab. After you pay, come back to this tab and press the unlock button. Unlock is on your honor. This page does not check payments."
                        </p>
                    </div>
                }
                .into_any(),
            )
        };

        view! {
            <section class="card" id="report">
                <div class="row between wrap">
                    <h2>"Free preview"</h2>
                    <span class="muted mono small">{short_addr(&wallet)}</span>
                </div>
                <div class="stats">
                    <div class="stat">
                        <span class="stat-label">"Total profit"</span>
                        <span class="stat-value pos">{format_usd(report.total_profit)}</span>
                    </div>
                    <div class="stat">
                        <span class="stat-label">"Total loss"</span>
                        <span class="stat-value neg">{format_usd(report.total_loss)}</span>
                    </div>
                    <div class="stat">
                        <span class="stat-label">"Trades"</span>
                        <span class="stat-value">{report.trade_count}</span>
                    </div>
                </div>
                {notes_view}
                {unlocked_view}
                {paywall_view}
            </section>
        }
        .into_any()
    };

    view! {
        <div class="page">
            <header class="top">
                <a class="brand" href="#top" aria-label="QuietLedger home">
                    <span class="brand-mark" aria-hidden="true">"Q"</span>
                    <span>"QuietLedger"</span>
                </a>
                <nav class="nav" aria-label="Main">
                    <a href="#how">"How it works"</a>
                    <a href="#privacy">"Privacy"</a>
                    <a href="#settings">"Settings"</a>
                    <button
                        type="button"
                        class="btn ghost small"
                        on:click=move |_| {
                            let next = if theme.get() == "dark" { "light" } else { "dark" };
                            apply_theme(next);
                            theme.set(next.to_string());
                        }
                    >
                        {move || if theme.get() == "dark" { "Light mode" } else { "Dark mode" }}
                    </button>
                </nav>
            </header>

            <main id="top">
                <section class="hero">
                    <p class="eyebrow">"Private crypto tax reports"</p>
                    <h1>
                        "Your crypto tax report, built in your browser. "
                        <span class="accent">"Your wallet data never leaves this page."</span>
                    </h1>
                    <p class="lead">
                        "Enter an Ethereum wallet address and get a trade list with FIFO gains, short-term and long-term totals, and CSV and PDF exports. No account. No server. No tracking."
                    </p>
                    <p class="priceline">
                        <strong>{config.site.price_label.clone()}</strong>
                        " for the full report. The preview is free."
                    </p>
                </section>

                <form
                    class="card lookup"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        run(address.get());
                    }
                >
                    <label for="wallet">"Ethereum wallet address"</label>
                    <div class="input-row">
                        <input
                            id="wallet"
                            name="wallet"
                            type="text"
                            autocomplete="off"
                            autocapitalize="off"
                            spellcheck="false"
                            placeholder="0x..."
                            prop:value=move || address.get()
                            on:input=move |ev| {
                                set_address.set(event_target_value(&ev));
                            }
                        />
                        <button
                            type="submit"
                            class="btn primary"
                            prop:disabled=move || matches!(status.get(), Status::Working { .. })
                        >
                            "Build my report"
                        </button>
                    </div>
                    <p class="muted small">
                        "The address goes only to the public data and price APIs. It never goes to us, because there is no server."
                    </p>
                </form>

                {move || match status.get() {
                    Status::Working { percent, message } => view! {
                        <div class="progress" role="status" aria-live="polite">
                            <div class="bar"><div class="fill" style=format!("width: {}%", percent)></div></div>
                            <p class="muted small">{message}</p>
                        </div>
                    }.into_any(),
                    _ => ().into_any(),
                }}

                {results}

                <section class="card" id="how">
                    <h2>"How it works"</h2>
                    <ol class="steps">
                        <li>
                            <strong>"Enter an address."</strong>
                            " The page checks the format first."
                        </li>
                        <li>
                            <strong>"Fetch transfers."</strong>
                            " The page gets normal transfers and token transfers from a public Ethereum API."
                        </li>
                        <li>
                            <strong>"Find swaps and prices."</strong>
                            " Swaps become trades. USD prices come from a public price API for each trade time. Gas fees count as a cost."
                        </li>
                        <li>
                            <strong>"Match with FIFO."</strong>
                            " The oldest coin is sold first. Gains are split into short-term (1 year or less) and long-term (more than 1 year)."
                        </li>
                        <li>
                            <strong>"Preview, then unlock."</strong>
                            " The preview is free. Pay once, come back, and unlock the full report and the exports."
                        </li>
                    </ol>
                </section>

                <section class="card" id="privacy">
                    <h2>"Privacy note"</h2>
                    <ul class="privacy">
                        <li><strong>"No analytics scripts."</strong>" The page loads no trackers."</li>
                        <li><strong>"No address logging."</strong>" There is no backend. No server of ours sees your address."</li>
                        <li><strong>"No cookies."</strong>" The page sets no cookies."</li>
                    </ul>
                    <p class="muted small">
                        "What does leave your browser: the wallet address in requests to the public Ethereum API and the public price API, plus usual connection data such as your IP address. Those providers see the request. Prices and API settings are compiled into the page from one config file."
                    </p>
                    <p class="muted small">
                        "The page keeps two things in local storage: your theme choice and the unlock flag. Local storage is not a cookie, and nothing is sent to us. The CSV and PDF files are made in your browser and downloaded directly."
                    </p>
                </section>

                <details class="card panel" id="settings" open>
                    <summary>"Settings"</summary>
                    <dl class="kv">
                        <dt>"Price line"</dt>
                        <dd>{config.site.price_label.clone()}</dd>
                        <dt>"Payment provider"</dt>
                        <dd>{config.payment.provider.clone()}</dd>
                        <dt>"Checkout link"</dt>
                        <dd class="mono small break">{config.payment.checkout_url.clone()}</dd>
                        <dt>"Ethereum data API"</dt>
                        <dd class="mono small break">{config.ethereum.api_url.clone()}</dd>
                        <dt>"Ethereum API key"</dt>
                        <dd>{mask_key(&config.ethereum.api_key)}</dd>
                        <dt>"Price API"</dt>
                        <dd class="mono small break">{config.prices.api_url.clone()}</dd>
                        <dt>"Price API key"</dt>
                        <dd>{mask_key(&config.prices.api_key)}</dd>
                    </dl>
                    <p class="muted small">
                        "These values come from quietledger.config.toml and are compiled into the page at build time. To change them, edit that file and rebuild the site. Keys are visible in the static files, so use free keys with limits only."
                    </p>
                </details>
            </main>

            <footer class="foot">
                <p>"QuietLedger. Not tax advice. Check important numbers with a tax professional."</p>
                <p class="muted small">"Static site. Runs fully in your browser."</p>
            </footer>
        </div>
    }
}
