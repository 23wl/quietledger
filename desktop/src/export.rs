//! CSV and PDF export.
//!
//! The PDF is built in this module and embeds the bundled DejaVu Sans font
//! (`assets/fonts/DejaVuSans.ttf`) as a TrueType font program, so the file
//! looks the same on Linux, Windows and Mac and needs no system fonts.

use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::fonts::BUNDLED_FONT;
use crate::tax::Report;
use crate::util::{datetime_from_unix, format_signed_usd, format_usd};

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

pub fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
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

pub fn report_to_csv(report: &Report, address: &str, chain_name: &str, generated_at: i64) -> String {
    let mut out = String::new();
    let s = |v: &str| v.to_string();

    push_row(&mut out, &[s("QuietLedger crypto tax report")]);
    push_row(&mut out, &[s("Chain"), chain_name.to_string()]);
    push_row(&mut out, &[s("Wallet"), address.to_string()]);
    push_row(&mut out, &[s("Generated (UTC)"), datetime_from_unix(generated_at)]);
    push_row(&mut out, &[s("Cost basis method"), s("FIFO (oldest coin sold first)")]);
    push_row(&mut out, &[s("Total profit (USD)"), format!("{:.2}", report.total_profit)]);
    push_row(&mut out, &[s("Total loss (USD)"), format!("{:.2}", report.total_loss)]);
    push_row(&mut out, &[s("Net gain (USD)"), format!("{:.2}", report.net_gain)]);
    push_row(&mut out, &[s("Short-term net gain (USD)"), format!("{:.2}", report.short_term_gain)]);
    push_row(&mut out, &[s("Long-term net gain (USD)"), format!("{:.2}", report.long_term_gain)]);
    push_row(&mut out, &[s("Fees (USD)"), format!("{:.2}", report.total_fees)]);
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
// PDF with embedded TrueType font
// ---------------------------------------------------------------------------

const PAGE_W: f32 = 612.0;
const PAGE_H: f32 = 792.0;
const MARGIN: f32 = 48.0;
const FOOTER_SPACE: f32 = 34.0;

struct FontMetrics {
    /// Advance widths for character codes 32..=126, in 1000-unit glyph space.
    widths: Vec<u16>,
    bbox: [i32; 4],
    ascent: i32,
    descent: i32,
    cap_height: i32,
}

fn font_metrics() -> FontMetrics {
    let face = ttf_parser::Face::parse(BUNDLED_FONT, 0).expect("bundled font is valid");
    let upem = face.units_per_em() as f32;
    let scale = |v: f32| -> i32 { (v * 1000.0 / upem).round() as i32 };
    let mut widths = Vec::with_capacity(95);
    for code in 32u8..=126u8 {
        let w = face
            .glyph_index(code as char)
            .and_then(|g| face.glyph_hor_advance(g))
            .map(|a| (a as f32 * 1000.0 / upem).round() as u16)
            .unwrap_or(600);
        widths.push(w);
    }
    let bb = face.global_bounding_box();
    FontMetrics {
        widths,
        bbox: [
            scale(bb.x_min as f32),
            scale(bb.y_min as f32),
            scale(bb.x_max as f32),
            scale(bb.y_max as f32),
        ],
        ascent: scale(face.ascender() as f32),
        descent: scale(face.descender() as f32),
        cap_height: face
            .capital_height()
            .map(|c| scale(c as f32))
            .unwrap_or(700),
    }
}

fn compress(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).expect("zlib write");
    encoder.finish().expect("zlib finish")
}

struct TLine {
    x: f32,
    text: String,
    size: f32,
    gap: f32,
}

fn line(x: f32, text: impl Into<String>, size: f32, gap: f32) -> TLine {
    TLine {
        x,
        text: text.into(),
        size,
        gap,
    }
}

/// Replace characters that the single-byte PDF font encoding cannot draw.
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

fn push_obj(pdf: &mut Vec<u8>, offsets: &mut [usize], num: usize, body: &[u8]) {
    offsets[num] = pdf.len();
    pdf.extend_from_slice(format!("{} 0 obj\n", num).as_bytes());
    pdf.extend_from_slice(body);
    pdf.extend_from_slice(b"\nendobj\n");
}

fn assemble_pdf(streams: &[String], metrics: &FontMetrics, font_stream: &[u8]) -> Vec<u8> {
    let n = streams.len();
    // Objects: 1 Catalog, 2 Pages, 3 Font, 4 FontDescriptor, 5 FontFile2,
    // then for each page: page object and content stream object.
    let total_objs = 5 + 2 * n;
    let mut pdf: Vec<u8> = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = vec![0; total_objs + 1];

    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 6 + 2 * i)).collect();
    push_obj(&mut pdf, &mut offsets, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        2,
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), n).as_bytes(),
    );

    let widths: Vec<String> = metrics.widths.iter().map(|w| w.to_string()).collect();
    let font_obj = format!(
        "<< /Type /Font /Subtype /TrueType /BaseFont /DejaVuSans /FirstChar 32 /LastChar 126 /Widths [{}] /Encoding /WinAnsiEncoding /FontDescriptor 4 0 R >>",
        widths.join(" ")
    );
    push_obj(&mut pdf, &mut offsets, 3, font_obj.as_bytes());

    let descriptor = format!(
        "<< /Type /FontDescriptor /FontName /DejaVuSans /Flags 32 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 5 0 R >>",
        metrics.bbox[0],
        metrics.bbox[1],
        metrics.bbox[2],
        metrics.bbox[3],
        metrics.ascent,
        metrics.descent,
        metrics.cap_height
    );
    push_obj(&mut pdf, &mut offsets, 4, descriptor.as_bytes());

    // Embedded font program (Flate-compressed TrueType).
    let mut font_body: Vec<u8> = Vec::new();
    font_body.extend_from_slice(
        format!(
            "<< /Length {} /Length1 {} /Filter /FlateDecode >>\nstream\n",
            font_stream.len(),
            BUNDLED_FONT.len()
        )
        .as_bytes(),
    );
    font_body.extend_from_slice(font_stream);
    font_body.extend_from_slice(b"\nendstream");
    push_obj(&mut pdf, &mut offsets, 5, &font_body);

    for (i, stream) in streams.iter().enumerate() {
        let page_num = 6 + 2 * i;
        let content_num = 7 + 2 * i;
        let page_body = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            PAGE_W, PAGE_H, content_num
        );
        push_obj(&mut pdf, &mut offsets, page_num, page_body.as_bytes());
        let stream_body = format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        );
        push_obj(&mut pdf, &mut offsets, content_num, stream_body.as_bytes());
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

/// Build a PDF report with the bundled font embedded. `generated_at` is Unix seconds.
pub fn report_to_pdf(report: &Report, address: &str, chain_name: &str, generated_at: i64) -> Vec<u8> {
    let metrics = font_metrics();
    let mut lines: Vec<TLine> = Vec::new();
    lines.push(line(MARGIN, "QuietLedger Crypto Tax Report", 16.0, 0.0));
    lines.push(line(MARGIN, format!("Chain: {}", chain_name), 9.0, 12.0));
    lines.push(line(MARGIN, format!("Wallet: {}", address), 9.0, 2.0));
    lines.push(line(
        MARGIN,
        format!("Generated: {}", datetime_from_unix(generated_at)),
        9.0,
        2.0,
    ));
    lines.push(line(
        MARGIN,
        "Cost basis method: FIFO (oldest coin sold first)",
        9.0,
        2.0,
    ));
    lines.push(line(MARGIN, format!("Trades: {}", report.trade_count), 9.0, 2.0));

    lines.push(line(MARGIN, "Summary", 11.0, 14.0));
    lines.push(line(
        MARGIN,
        format!(
            "Total profit: {}    Total loss: {}    Net gain: {}",
            format_usd(report.total_profit),
            format_usd(report.total_loss),
            format_signed_usd(report.net_gain)
        ),
        10.0,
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
        2.0,
    ));
    lines.push(line(
        MARGIN,
        format!("Fees (gas): {}", format_usd(report.total_fees)),
        9.0,
        2.0,
    ));

    lines.push(line(MARGIN, "Trade list", 11.0, 14.0));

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
                0.0,
            ));
        }
    }

    lines.push(line(
        MARGIN,
        "ST = short-term (held 1 year or less). LT = long-term (held more than 1 year).",
        8.0,
        12.0,
    ));
    lines.push(line(
        MARGIN,
        "Gain or loss is after gas fees. Proceeds are the USD value of what was received.",
        8.0,
        2.0,
    ));

    if !report.notes.is_empty() {
        lines.push(line(MARGIN, "Notes", 10.0, 12.0));
        for note in &report.notes {
            for part in wrap(note, 104) {
                lines.push(line(MARGIN, format!("- {}", part), 8.5, 1.0));
            }
        }
    }

    lines.push(line(MARGIN, "Disclaimer", 10.0, 14.0));
    for part in wrap(
        "This report is a best-effort estimate from public data. It is not tax advice. Check important numbers with a tax professional.",
        104,
    ) {
        lines.push(line(MARGIN, part, 8.5, 1.0));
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
            ops.push_str(&format!(
                "BT /F1 {:.1} Tf {:.1} {:.1} Td ({}) Tj ET\n",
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
            escape_pdf(&format!("QuietLedger  |  Page {} of {}", pi + 1, total_pages))
        ));
        streams.push(ops);
    }

    let font_stream = compress(BUNDLED_FONT);
    assemble_pdf(&streams, &metrics, &font_stream)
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
            total_fees: 20.0,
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
        let csv = report_to_csv(
            &sample_report(),
            "0x1111111111111111111111111111111111111111",
            "Ethereum",
            1_700_000_000,
        );
        assert!(csv.contains("QuietLedger crypto tax report\r\n"));
        assert!(csv.contains("Chain,Ethereum\r\n"));
        assert!(csv.contains("Wallet,0x1111111111111111111111111111111111111111\r\n"));
        assert!(csv.contains("Cost basis method,FIFO (oldest coin sold first)\r\n"));
        assert!(csv.contains("Total profit (USD),1980.00\r\n"));
        assert!(csv.contains("Total loss (USD),0.00\r\n"));
        assert!(csv.contains("Fees (USD),20.00\r\n"));
        assert!(csv.contains("Trades,1\r\n"));
        assert!(csv.contains("Date (UTC),Transaction,Sold,Received,Value (USD),Gas fee (USD),Cost basis (USD),Short-term gain (USD),Long-term gain (USD),Gain/Loss (USD),Note\r\n"));
        assert!(csv.contains("2023-11-14,0xabc123,1.5 ETH,\"3,000 USDC\",3000.00,20.00,1000.00,500.00,1480.00,1980.00,\"No lot, used zero basis\"\r\n"));
        assert!(csv.contains("Notes\r\nNo USD price was found for: XYZ.\r\n"));
    }

    #[test]
    fn pdf_embeds_the_bundled_font_and_has_valid_xref() {
        let pdf = report_to_pdf(
            &sample_report(),
            "0x1111111111111111111111111111111111111111",
            "Ethereum",
            1_700_000_000,
        );
        let text = String::from_utf8_lossy(&pdf);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(text.trim_end().ends_with("%%EOF"));
        assert!(text.contains("QuietLedger Crypto Tax Report"));
        assert!(text.contains("Total profit: $1,980.00"));
        // Parentheses are escaped in PDF text strings.
        assert!(text.contains("Fees \\(gas\\): $20.00"));
        assert!(text.contains("/Type /Catalog"));
        assert!(text.contains("Page 1 of"));
        // Bundled font is embedded as a TrueType font program.
        assert!(text.contains("/Subtype /TrueType"));
        assert!(text.contains("/BaseFont /DejaVuSans"));
        assert!(text.contains("/FontFile2 5 0 R"));
        assert!(text.contains("/Filter /FlateDecode"));
        assert!(text.contains("/Length1 756072"), "full bundled font is embedded");
        // startxref must point at the xref table, and every offset must be right.
        let idx = text.rfind("startxref").expect("startxref");
        let number = text[idx + "startxref".len()..]
            .split_whitespace()
            .next()
            .expect("offset");
        let offset: usize = number.parse().expect("numeric offset");
        // Slice the bytes: the embedded font stream is binary, so lossy text indices shift.
        let xref_bytes = &pdf[offset..];
        assert!(xref_bytes.starts_with(b"xref\n"));
        let xref = String::from_utf8_lossy(xref_bytes);
        let count_line = xref.lines().nth(1).expect("xref count");
        let total: usize = count_line.split_whitespace().nth(1).unwrap().parse().unwrap();
        for num in 1..total {
            // Line 0 is "xref", line 1 is the count, line 2 is the free entry, then object 1..
            let entry = xref.lines().nth(2 + num).expect("xref entry");
            let obj_offset: usize = entry[..10].parse().expect("xref offset");
            let expected = format!("{} 0 obj\n", num);
            assert!(
                pdf[obj_offset..].starts_with(expected.as_bytes()),
                "object {} offset is wrong",
                num
            );
        }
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
        let pdf = report_to_pdf(
            &report,
            "0x1111111111111111111111111111111111111111",
            "Ethereum",
            1_700_000_000,
        );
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
    fn font_metrics_cover_printable_ascii() {
        let m = font_metrics();
        assert_eq!(m.widths.len(), 95);
        assert!(m.widths.iter().all(|w| *w > 0));
        assert!(m.ascent > 0);
        assert!(m.descent < 0);
        assert!(m.cap_height > 0);
        assert!(m.bbox[2] > m.bbox[0]);
    }
}
