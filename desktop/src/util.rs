//! Small pure helpers: address check, number and date formatting.

pub fn is_valid_address(input: &str) -> bool {
    let s = input.trim();
    s.len() == 42 && s.starts_with("0x") && s[2..].chars().all(|c| c.is_ascii_hexdigit())
}

pub fn normalize_address(input: &str) -> String {
    input.trim().to_lowercase()
}

/// Convert an integer base-unit string (for example wei) to a decimal amount.
pub fn format_units(raw: &str, decimals: u32) -> Option<f64> {
    let v: f64 = raw.trim().parse().ok()?;
    if !v.is_finite() || v < 0.0 || decimals > 30 {
        return None;
    }
    Some(v / 10f64.powi(decimals as i32))
}

/// Convert a Unix timestamp to a UTC calendar date (Howard Hinnant's algorithm).
pub fn unix_to_ymd(ts: i64) -> (i64, u32, u32) {
    let days = ts.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

pub fn date_from_unix(ts: i64) -> String {
    let (y, m, d) = unix_to_ymd(ts);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

pub fn year_from_unix(ts: i64) -> i32 {
    unix_to_ymd(ts).0 as i32
}

pub fn datetime_from_unix(ts: i64) -> String {
    let secs = ts.rem_euclid(86_400);
    let (y, m, d) = unix_to_ymd(ts);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02} UTC",
        y,
        m,
        d,
        secs / 3_600,
        (secs % 3_600) / 60
    )
}

fn with_commas(s: &str) -> String {
    let (sign, rest) = match s.strip_prefix('-') {
        Some(r) => ("-", r),
        None => ("", s),
    };
    let (int_part, frac) = match rest.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rest, None),
    };
    let mut out = String::new();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    format!("{}{}", sign, out)
}

/// Format US dollars with cents, for example `$1,234.56` or `-$12.00`.
pub fn format_usd(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let cents = (v.abs() * 100.0).round() as i64;
    let sign = if v < 0.0 && cents > 0 { "-" } else { "" };
    let s = format!("{}.{:02}", cents / 100, cents % 100);
    format!("{}${}", sign, with_commas(&s))
}

/// Format US dollars with an explicit sign for gains, for example `+$10.00`.
pub fn format_signed_usd(v: f64) -> String {
    let base = format_usd(v.abs());
    if v < -0.005 {
        format!("-{}", base)
    } else if v > 0.005 {
        format!("+{}", base)
    } else {
        base
    }
}

/// Format a coin amount: up to 8 decimals, trailing zeros removed.
pub fn format_amount(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let a = v.abs();
    let raw = if a > 0.0 && a < 0.0001 {
        format!("{:.12}", a)
    } else {
        format!("{:.8}", a)
    };
    let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
    let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
    let body = with_commas(trimmed);
    if v < 0.0 && a > 0.0 {
        format!("-{}", body)
    } else {
        body
    }
}

pub fn mask_key(key: &str) -> String {
    let k = key.trim();
    if k.is_empty() {
        return "not set (optional)".to_string();
    }
    let n = k.chars().count();
    if n <= 4 {
        return "set (hidden)".to_string();
    }
    let tail: String = k.chars().skip(n - 4).collect();
    format!("set (ends in {})", tail)
}

pub fn short_hash(hash: &str) -> String {
    let h = hash.trim();
    if h.len() <= 16 {
        return h.to_string();
    }
    let head: String = h.chars().take(10).collect();
    let tail: String = h.chars().skip(h.chars().count() - 6).collect();
    format!("{}...{}", head, tail)
}

pub fn short_addr(address: &str) -> String {
    let s = address.trim();
    if s.len() <= 14 {
        return s.to_string();
    }
    format!("{}...{}", &s[..8], &s[s.len() - 6..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_validation() {
        assert!(is_valid_address("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045"));
        assert!(is_valid_address("  0x0000000000000000000000000000000000000000  "));
        assert!(!is_valid_address("d8dA6BF26964aF9D7eEd9e03E53415D37aA96045"));
        assert!(!is_valid_address("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA9604"));
        assert!(!is_valid_address("0xZZdA6BF26964aF9D7eEd9e03E53415D37aA96045"));
        assert!(!is_valid_address(""));
    }

    #[test]
    fn unit_conversion() {
        assert_eq!(format_units("1000000", 6), Some(1.0));
        assert!((format_units("1500000000000000000", 18).unwrap() - 1.5).abs() < 1e-12);
        assert_eq!(format_units("-1", 18), None);
        assert_eq!(format_units("abc", 18), None);
    }

    #[test]
    fn dates() {
        assert_eq!(date_from_unix(0), "1970-01-01");
        assert_eq!(date_from_unix(1_704_067_200), "2024-01-01");
        assert_eq!(datetime_from_unix(1_704_067_200), "2024-01-01 00:00 UTC");
        assert_eq!(date_from_unix(1_700_000_000), "2023-11-14");
        assert_eq!(year_from_unix(1_700_000_000), 2023);
        assert_eq!(year_from_unix(1_704_067_200), 2024);
    }

    #[test]
    fn money_format() {
        assert_eq!(format_usd(0.0), "$0.00");
        assert_eq!(format_usd(1234.5), "$1,234.50");
        assert_eq!(format_usd(-12.345), "-$12.35");
        assert_eq!(format_signed_usd(5.0), "+$5.00");
        assert_eq!(format_signed_usd(-5.0), "-$5.00");
        assert_eq!(format_signed_usd(0.0), "$0.00");
    }

    #[test]
    fn amount_format() {
        assert_eq!(format_amount(1.5), "1.5");
        assert_eq!(format_amount(1000.0), "1,000");
        assert_eq!(format_amount(0.0), "0");
        assert_eq!(format_amount(0.000000001), "0.000000001");
    }

    #[test]
    fn key_mask() {
        assert_eq!(mask_key(""), "not set (optional)");
        assert_eq!(mask_key("abc"), "set (hidden)");
        assert_eq!(mask_key("1234567890"), "set (ends in 7890)");
    }
}
