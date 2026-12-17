//! CSV and PDF export. Both are generated in the browser from the report.
//! The PDF is a small, hand-built PDF 1.4 file (text only, Helvetica).

use crate::tax::Report;
use crate::util::{datetime_from_unix, format_signed_usd, format_usd};

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

pub fn csv_escape(field: &str) -> String {
    if field.contains(',')
        || field.contains('"')
        || field.contains('\n')
        || field.contains('\r')
    {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn push_row(out: &mut String, cells: &[String]) {
    let line: Vec<String> = cells.iter().map(|c| csv_escape(c)).collect();
    out.push_str(&line.join(","));
    out.push_str("\r\n");
}

pub fn report_to_csv(report: &Report, address: &str, generated_at: i64) -> String {
    let mut out = String::new();
    let s = |v: &str| v.to_string();

    push_row(&mut out, &[s("QuietLedger crypto tax report")]);
    push_row(&mut out, &[s("Wallet"), address.to_string()]);
    push_row(
        &mut out,
        &[s("Generated (UTC)"), datetime_from_unix(generated_at)],
    );
    push_row(
        &mut out,
        &[
            s("Cost basis method"),
            s("FIFO (oldest coin sold first)"),
        ],
    );
    push_row(
        &mut out,
        &[s("Total profit (USD)"), format!("{:.2}", report.total_profit)],
    );
    push_row(
        &mut out,
        &[s("Total loss (USD)"), format!("{:.2}", report.total_loss)],
    );
    push_row(
        &mut out,
        &[s("Net gain (USD)"), format!("{:.2}", report.net_gain)],
    );
    push_row(
        &mut out,
        &[
            s("Short-term net gain (USD)"),
            format!("{:.2}", report.short_term_gain),
        ],
    );
    push_row(
        &mut out,
        &[
            s("Long-term net gain (USD)"),
            format!("{:.2}", report.long_term_gain),
        ],
    );
    push_row(&mut out, &[s("Trades"), report.trade_count.to_string()]);
    push_row(&mut out, &[]);

    let header = [
        "Date (UTC)",
        "Transaction",
        "Sold",
        "Received",
        "Value (USD)",
        "Gas fee (USD)",
        "Cost basis (USD)",
        "Short-term gain (USD)",
        "Long-term gain (USD)",
        "Gain/Loss (USD)",
        "Note",
    ];
    push_row(&mut out, &header.iter().map(|h| s(h)).collect::<Vec<_>>());

    for t in &report.trades {
        push_row(
            &mut out,
            &[
                t.date.clone(),
                t.hash.clone(),
                t.sold.clone(),
                t.received.clone(),
                format!("{:.2}", t.value_usd),
                format!("{:.2}", t.gas_usd),
                format!("{:.2}", t.cost_basis_usd),
                format!("{:.2}", t.short_term_gain),
                format!("{:.2}", t.long_term_gain),
                format!("{:.2}", t.gain_loss),
                t.note.clone(),
            ],
        );
    }

    if !report.notes.is_empty() {
        push_row(&mut out, &[]);
        push_row(&mut out, &[s("Notes")]);
        for note in &report.notes {
            push_row(&mut out, &[note.clone()]);
        }
    }

    out
}

// ---------------------------------------------------------------------------
// PDF
// ---------------------------------------------------------------------------

const PAGE_W: f32 = 612.0;
const PAGE_H: f32 = 792.0;
const MARGIN: f32 = 48.0;
const FOOTER_SPACE: f32 = 34.0;

struct TLine {
    x: f32,
    text: String,
    size: f32,
    bold: bool,
    gap: f32,
}

fn line(x: f32, text: impl Into<String>, size: f32, bold: bool, gap: f32) -> TLine {
    TLine {
        x,
        text: text.into(),
        size,
        bold,
        gap,
    }
}

/// Replace characters that the PDF base font cannot draw.
fn ascii(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2026}' => '.',
            c if c.is_ascii() && !c.is_ascii_control() => c,
            _ => '?',
        })
        .collect()
}

fn escape_pdf(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            _ => out.push(c),
        }
    }
    out
}

/// Cut a cell so it fits in `width` points at `size`.
fn fit(text: &str, width: f32, size: f32) -> String {
    let clean = ascii(text);
    let max_chars = ((width / (size * 0.5)).floor() as usize).max(3);
    if clean.chars().count() <= max_chars {
        clean
    } else {
        let cut: String = clean.chars().take(max_chars - 2).collect();
        format!("{}..", cut)
    }
}

fn wrap(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in ascii(text).split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn push_obj(pdf: &mut Vec<u8>, offsets: &mut [usize], num: usize, body: &str) {
    offsets[num] = pdf.len();
    pdf.extend_from_slice(format!("{} 0 obj\n", num).as_bytes());
    pdf.extend_from_slice(body.as_bytes());
    pdf.extend_from_slice(b"\nendobj\n");
}

fn assemble_pdf(streams: &[String]) -> Vec<u8> {
    let n = streams.len();
    let total_objs = 4 + 2 * n;
    let mut pdf: Vec<u8> = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = vec![0; total_objs + 1];

    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 5 + 2 * i)).collect();
    push_obj(&mut pdf, &mut offsets, 1, "<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        2,
        &format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), n),
    );
    push_obj(
        &mut pdf,
        &mut offsets,
        3,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    );
    push_obj(
        &mut pdf,
        &mut offsets,
        4,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    );

    for (i, stream) in streams.iter().enumerate() {
        let page_num = 5 + 2 * i;
        let content_num = 6 + 2 * i;
        let page_body = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
            PAGE_W, PAGE_H, content_num
        );
        push_obj(&mut pdf, &mut offsets, page_num, &page_body);
        let stream_body = format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        );
        push_obj(&mut pdf, &mut offsets, content_num, &stream_body);
    }

    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", total_objs + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for num in 1..=total_objs {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", offsets[num]).as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            total_objs + 1,
            xref_offset
        )
        .as_bytes(),
    );
    pdf
}

/// Build a PDF report. `generated_at` is a Unix timestamp in seconds.
pub fn report_to_pdf(report: &Report, address: &str, generated_at: i64) -> Vec<u8> {
    let mut lines: Vec<TLine> = Vec::new();
    lines.push(line(MARGIN, "QuietLedger Crypto Tax Report", 16.0, true, 0.0));
    lines.push(line(
        MARGIN,
        format!("Wallet: {}", address),
        9.0,
        false,
        12.0,
    ));
    lines.push(line(
        MARGIN,
        format!("Generated: {}", datetime_from_unix(generated_at)),
        9.0,
        false,
        2.0,
    ));
    lines.push(line(
        MARGIN,
        "Cost basis method: FIFO (oldest coin sold first)",
        9.0,
        false,
        2.0,
    ));
    lines.push(line(
        MARGIN,
        format!("Trades: {}", report.trade_count),
        9.0,
        false,
        2.0,
    ));

    lines.push(line(MARGIN, "Summary", 11.0, true, 14.0));
    lines.push(line(
        MARGIN,
        format!(
            "Total profit: {}    Total loss: {}    Net gain: {}",
            format_usd(report.total_profit),
            format_usd(report.total_loss),
            format_signed_usd(report.net_gain)
        ),
        10.0,
        false,
        4.0,
    ));
    lines.push(line(
        MARGIN,
        format!(
            "Short-term (1 year or less): net {} (profit {}, loss {})",
            format_signed_usd(report.short_term_gain),
            format_usd(report.short_term_profit),
            format_usd(report.short_term_loss)
        ),
        9.0,
        false,
        2.0,
    ));
    lines.push(line(
        MARGIN,
        format!(
            "Long-term (more than 1 year): net {} (profit {}, loss {})",
            format_signed_usd(report.long_term_gain),
            format_usd(report.long_term_profit),
            format_usd(report.long_term_loss)
        ),
        9.0,
        false,
        2.0,
    ));

    lines.push(line(MARGIN, "Trade list", 11.0, true, 14.0));

    // Column x positions and widths. Total width = 510 points.
    let cols: [(f32, f32); 7] = [
        (48.0, 52.0),
        (100.0, 112.0),
        (212.0, 112.0),
        (324.0, 60.0),
        (384.0, 60.0),
        (444.0, 64.0),
        (508.0, 50.0),
    ];
    let headers = [
        "Date",
        "Sold",
        "Received",
        "Value USD",
        "Cost basis",
        "Gain / loss",
        "Term",
    ];
    const TABLE_SIZE: f32 = 7.5;
    for (i, h) in headers.iter().enumerate() {
        lines.push(line(
            cols[i].0,
            fit(h, cols[i].1, TABLE_SIZE),
            TABLE_SIZE,
            true,
            if i == 0 { 4.0 } else { 0.0 },
        ));
    }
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
        let cells = [
            t.date.clone(),
            t.sold.clone(),
            t.received.clone(),
            format_usd(t.value_usd),
            format_usd(t.cost_basis_usd),
            format_signed_usd(t.gain_loss),
            term,
        ];
        for (i, cell) in cells.iter().enumerate() {
            lines.push(line(
                cols[i].0,
                fit(cell, cols[i].1, TABLE_SIZE),
                TABLE_SIZE,
                false,
                0.0,
            ));
        }
    }

    lines.push(line(
        MARGIN,
        "ST = short-term (held 1 year or less). LT = long-term (held more than 1 year).",
        8.0,
        false,
        12.0,
    ));
    lines.push(line(
        MARGIN,
        "Gain or loss is after gas fees. Proceeds are the USD value of what was received.",
        8.0,
        false,
        2.0,
    ));

    if !report.notes.is_empty() {
        lines.push(line(MARGIN, "Notes", 10.0, true, 12.0));
        for note in &report.notes {
            for part in wrap(note, 104) {
                lines.push(line(MARGIN, format!("- {}", part), 8.5, false, 1.0));
            }
        }
    }

    lines.push(line(MARGIN, "Disclaimer", 10.0, true, 14.0));
    for part in wrap(
        "This report is a best-effort estimate from public data. It is not tax advice. Check important numbers with a tax professional.",
        104,
    ) {
        lines.push(line(MARGIN, part, 8.5, false, 1.0));
    }

    // Paginate.
    let bottom = MARGIN + FOOTER_SPACE;
    let mut pages: Vec<Vec<TLine>> = Vec::new();
    let mut current: Vec<TLine> = Vec::new();
    let mut y = PAGE_H - MARGIN;
    for l in lines {
        let needed = l.gap + l.size * 1.3;
        if y - needed < bottom && !current.is_empty() {
            pages.push(std::mem::take(&mut current));
            y = PAGE_H - MARGIN;
        }
        y -= needed;
        current.push(l);
    }
    if !current.is_empty() {
        pages.push(current);
    }
    if pages.is_empty() {
        pages.push(Vec::new());
    }

    // Draw text for each page.
    let total_pages = pages.len();
    let mut streams: Vec<String> = Vec::with_capacity(total_pages);
    for (pi, page) in pages.iter().enumerate() {
        let mut ops = String::new();
        let mut y = PAGE_H - MARGIN;
        for l in page {
            let needed = l.gap + l.size * 1.3;
            y -= needed;
            if l.text.is_empty() {
                continue;
            }
            let baseline = y + l.size * 0.25;
            let font = if l.bold { "/F2" } else { "/F1" };
            ops.push_str(&format!(
                "BT {} {:.1} Tf {:.1} {:.1} Td ({}) Tj ET\n",
                font,
                l.size,
                l.x,
                baseline,
                escape_pdf(&l.text)
            ));
        }
        ops.push_str(&format!(
            "BT /F1 8 Tf {:.1} {:.1} Td ({}) Tj ET\n",
            MARGIN,
            24.0,
            escape_pdf(&format!(
                "QuietLedger  |  Page {} of {}",
                pi + 1,
                total_pages
            ))
        ));
        streams.push(ops);
    }

    assemble_pdf(&streams)
}

/// Standard base64. Used to turn the PDF bytes into a download link.
pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tax::TradeRow;

    fn sample_report() -> Report {
        Report {
            trades: vec![TradeRow {
                timestamp: 1_700_000_000,
                date: "2023-11-14".to_string(),
                hash: "0xabc123".to_string(),
                sold: "1.5 ETH".to_string(),
                received: "3,000 USDC".to_string(),
                value_usd: 3_000.0,
                gas_usd: 20.0,
                cost_basis_usd: 1_000.0,
                short_term_gain: 500.0,
                long_term_gain: 1_480.0,
                gain_loss: 1_980.0,
                note: "No lot, used zero basis".to_string(),
            }],
            total_profit: 1_980.0,
            total_loss: 0.0,
            net_gain: 1_980.0,
            short_term_gain: 500.0,
            long_term_gain: 1_480.0,
            short_term_profit: 500.0,
            short_term_loss: 0.0,
            long_term_profit: 1_480.0,
            long_term_loss: 0.0,
            trade_count: 1,
            notes: vec!["No USD price was found for: XYZ.".to_string()],
        }
    }

    #[test]
    fn csv_escape_quotes_special_fields() {
        assert_eq!(csv_escape("plain"), "plain");
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_escape("line\nbreak"), "\"line\nbreak\"");
    }

    #[test]
    fn csv_has_summary_and_trade_rows() {
        let csv = report_to_csv(&sample_report(), "0x1111111111111111111111111111111111111111", 1_700_000_000);
        assert!(csv.contains("QuietLedger crypto tax report\r\n"));
        assert!(csv.contains("Wallet,0x1111111111111111111111111111111111111111\r\n"));
        assert!(csv.contains("Cost basis method,FIFO (oldest coin sold first)\r\n"));
        assert!(csv.contains("Total profit (USD),1980.00\r\n"));
        assert!(csv.contains("Total loss (USD),0.00\r\n"));
        assert!(csv.contains("Trades,1\r\n"));
        assert!(csv.contains("Date (UTC),Transaction,Sold,Received,Value (USD),Gas fee (USD),Cost basis (USD),Short-term gain (USD),Long-term gain (USD),Gain/Loss (USD),Note\r\n"));
        assert!(csv.contains("2023-11-14,0xabc123,1.5 ETH,\"3,000 USDC\",3000.00,20.00,1000.00,500.00,1480.00,1980.00,\"No lot, used zero basis\"\r\n"));
        assert!(csv.contains("Notes\r\nNo USD price was found for: XYZ.\r\n"));
    }

    #[test]
    fn pdf_is_a_valid_looking_document() {
        let pdf = report_to_pdf(&sample_report(), "0x1111111111111111111111111111111111111111", 1_700_000_000);
        let text = String::from_utf8_lossy(&pdf);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(text.trim_end().ends_with("%%EOF"));
        assert!(text.contains("QuietLedger Crypto Tax Report"));
        assert!(text.contains("Total profit: $1,980.00"));
        assert!(text.contains("Short-term"));
        assert!(text.contains("Long-term"));
        assert!(text.contains("/Type /Catalog"));
        assert!(text.contains("Page 1 of"));
        // startxref must point at the xref table.
        let idx = text.rfind("startxref").expect("startxref");
        let number = text[idx + "startxref".len()..]
            .split_whitespace()
            .next()
            .expect("offset");
        let offset: usize = number.parse().expect("numeric offset");
        // PDF offsets are byte offsets. Slice the bytes, not the lossy text.
        assert!(pdf[offset..].starts_with(b"xref\n"));
        // The xref must list every object with an offset that points at it.
        let obj_count = text.matches(" 0 obj\n").count();
        let xref_section = &text[offset..];
        let entries = xref_section.matches(" 00000 n \n").count();
        assert_eq!(entries, obj_count);
    }

    #[test]
    fn pdf_wraps_long_reports_onto_multiple_pages() {
        let mut report = sample_report();
        report.trades = (0..80)
            .map(|i| TradeRow {
                hash: format!("0x{:064x}", i),
                note: String::new(),
                ..sample_report().trades[0].clone()
            })
            .collect();
        report.trade_count = 80;
        let pdf = report_to_pdf(&report, "0x1111111111111111111111111111111111111111", 1_700_000_000);
        let text = String::from_utf8_lossy(&pdf);
        let marker = "/Count ";
        let start = text.find(marker).expect("page count") + marker.len();
        let count: usize = text[start..]
            .split_whitespace()
            .next()
            .expect("count digits")
            .parse()
            .expect("numeric page count");
        assert!(count >= 2, "expected multiple pages, got {}", count);
        assert!(text.contains(&format!("Page 2 of {}", count)));
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"QuietLedger"), "UXVpZXRMZWRnZXI=");
    }
}
