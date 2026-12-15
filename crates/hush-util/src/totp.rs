//! TOTP/HOTP per RFC 4226 / 6238 (HMAC-SHA1), plus otpauth:// URL parsing.

use crate::{Result, UtilError};
use hmac::{Hmac, Mac};
use sha1::Sha1;

type HmacSha1 = Hmac<Sha1>;

#[derive(Clone, Debug)]
pub struct TotpParams {
    /// Base32 secret (with or without padding/spaces).
    pub secret: String,
    pub digits: u32,
    pub period_secs: u64,
}
impl Default for TotpParams {
    fn default() -> Self {
        Self {
            secret: String::new(),
            digits: 6,
            period_secs: 30,
        }
    }
}

/// RFC 4648 base32 decode (A-Z2-7, case-insensitive, padding optional).
pub fn base32_decode(s: &str) -> Result<Vec<u8>> {
    let clean: Vec<u8> = s
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .map(|b| b.to_ascii_uppercase())
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits_left: u32 = 0;
    for &c in &clean {
        let val: u32 = match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'2'..=b'7' => (c - b'2') as u32 + 26,
            _ => {
                return Err(UtilError::Invalid(format!(
                    "bad base32 char '{}'",
                    c as char
                )))
            }
        };
        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xff) as u8);
        }
    }
    Ok(out)
}

pub fn hotp(secret_bytes: &[u8], counter: u64, digits: u32) -> String {
    let mut mac = HmacSha1::new_from_slice(secret_bytes).expect("HMAC accepts any key");
    mac.update(&counter.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[19] & 0x0f) as usize;
    let code = (((hash[offset] & 0x7f) as u32) << 24)
        | (((hash[offset + 1]) as u32) << 16)
        | (((hash[offset + 2]) as u32) << 8)
        | ((hash[offset + 3]) as u32);
    let modulus = 10u32.pow(digits.min(10));
    format!("{:0>width$}", code % modulus, width = digits as usize)
}

/// Current TOTP code at `unix_secs` (for tests) — use `current_totp` in app code.
pub fn totp_at(params: &TotpParams, unix_secs: i64) -> Result<String> {
    let secret = base32_decode(&params.secret)?;
    if secret.is_empty() {
        return Err(UtilError::Invalid("empty TOTP secret".into()));
    }
    let counter = (unix_secs.max(0) as u64) / params.period_secs.max(1);
    Ok(hotp(&secret, counter, params.digits))
}

pub fn current_totp(secret: &str) -> Result<String> {
    totp_at(
        &TotpParams {
            secret: secret.to_string(),
            ..Default::default()
        },
        chrono::Utc::now().timestamp(),
    )
}

pub fn current_totp_with(params: &TotpParams) -> Result<String> {
    totp_at(params, chrono::Utc::now().timestamp())
}

/// Seconds remaining in the current step (for UI countdown).
pub fn seconds_remaining(period_secs: u64) -> u64 {
    let now = chrono::Utc::now().timestamp().max(0) as u64;
    period_secs.max(1) - (now % period_secs.max(1))
}

/// Parse `otpauth://totp/Issuer:account?secret=...&digits=6&period=30`.
pub fn parse_otpauth(url: &str) -> Result<TotpParams> {
    let Some(rest) = url.trim().strip_prefix("otpauth://") else {
        return Err(UtilError::Invalid("not an otpauth:// URL".into()));
    };
    let (path, query) = match rest.split_once('?') {
        Some((p, q)) => (p, q),
        None => (rest, ""),
    };
    if !path.to_ascii_lowercase().starts_with("hotp")
        && !path.to_ascii_lowercase().starts_with("totp")
    {
        return Err(UtilError::Invalid(
            "only totp/hotp otpauth URLs supported".into(),
        ));
    }
    let mut params = TotpParams::default();
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            let v = percent_decode(v);
            match k.to_ascii_lowercase().as_str() {
                "secret" => params.secret = v.to_uppercase(),
                "digits" => params.digits = v.parse().unwrap_or(6).clamp(6, 8),
                "period" => params.period_secs = v.parse().unwrap_or(30).clamp(15, 120),
                _ => {}
            }
        }
    }
    if params.secret.is_empty() {
        return Err(UtilError::Invalid("otpauth URL missing secret=".into()));
    }
    Ok(params)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_sha1_vectors() {
        // RFC 6238 Appendix B (SHA-1), secret = ASCII "12345678901234567890"
        // base32 of that ASCII string:
        let secret_b32 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let p = TotpParams {
            secret: secret_b32.into(),
            digits: 8,
            period_secs: 30,
        };
        assert_eq!(totp_at(&p, 59).unwrap(), "94287082");
        assert_eq!(totp_at(&p, 1111111109).unwrap(), "07081804");
        assert_eq!(totp_at(&p, 1234567890).unwrap(), "89005924");
    }

    #[test]
    fn otpauth_parsing() {
        let p =
            parse_otpauth("otpauth://totp/GitHub:user?secret=JBSWY3DPEHPK3PXP&digits=6&period=30")
                .unwrap();
        assert_eq!(p.secret, "JBSWY3DPEHPK3PXP");
        assert_eq!(p.digits, 6);
        assert!(parse_otpauth("https://example.com").is_err());
    }

    #[test]
    fn base32_roundtrip_known() {
        // "Hello!" <-> JBSWY3DPEE======
        assert_eq!(base32_decode("JBSWY3DPEE").unwrap(), b"Hello!");
        assert!(base32_decode("JBSWY3DP!").is_err());
    }
}
