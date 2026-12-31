//! Bounded, RFC 6265-inspired in-memory cookie jar (`std` only).
//!
//! Scope and deliberate simplifications:
//! - Host-only cookies (no `Domain` attribute) are sent only to the exact origin
//!   host. `Domain` cookies use dot-boundary domain matching: `example.com` matches
//!   `example.com` and `a.example.com`, never `notexample.com` or `evilnotexample.com`.
//!   A `Domain` attribute that does not domain-match the request host is rejected.
//! - **No Public Suffix List (PSL) is implemented.** As a partial heuristic against
//!   overly broad cookies (NOT a substitute for PSL), `Domain` attributes are rejected
//!   when they have fewer than two labels (e.g. `.com`) or equal one of a small static
//!   list of common multi-label public suffixes (e.g. `co.uk`, `com.cn`). Therefore
//!   arbitrary unlisted public suffixes are still out of scope; callers must not treat
//!   this as full browser cookie policy enforcement.
//! - Path matching follows RFC 6265 §5.1.4: `Path=/foo` matches `/foo` and `/foo/bar`
//!   (and `/foo/`), never `/foobar`. Missing/invalid `Path` defaults to the directory
//!   of the request path.
//! - `Secure` cookies are stored (in memory only), but are only selected when
//!   `is_secure_transport` is true. `HttpFetcher` is pure-`std` plaintext HTTP (HTTPS
//!   is refused unconditionally), so Secure cookies stored by it are never sent over
//!   that plaintext transport. Secure flag does not grant secure transport.
//! - `Max-Age` takes precedence over `Expires` when valid. Non-positive `Max-Age` (or
//!   `Expires` at/before `now_ms`) expires/removes the cookie immediately. `Expires`
//!   supports common HTTP-date forms (`Wdy, DD Mon YYYY HH:MM:SS GMT` and hyphenated
//!   variants); unparseable `Expires` yields a session cookie.
//! - Bounded memory: name/value byte caps, per-domain cookie count cap (oldest evicted)
//!   and global total cookie count cap (oldest evicted). Cookies are volatile and are
//!   never persisted to disk.
//! - `CookieJar` itself is a plain value (`Send`); share it as `Arc<Mutex<CookieJar>>`.
//!   Lock guards must recover poisoned mutexes via `unwrap_or_else(|e| e.into_inner())`
//!   (use [`lock_cookie_jar`]) instead of `unwrap()` panicking.

use std::sync::{Arc, Mutex, MutexGuard};

pub const MAX_COOKIE_NAME_LEN: usize = 256;
pub const MAX_COOKIE_VALUE_LEN: usize = 4096;
pub const MAX_COOKIES_PER_DOMAIN: usize = 50;
pub const MAX_TOTAL_COOKIES: usize = 1500;

/// Shared thread-safe cookie jar handle.
pub type SharedCookieJar = Arc<Mutex<CookieJar>>;

/// Lock a `Mutex<CookieJar>` recovering from poisoning instead of panicking.
pub fn lock_cookie_jar(m: &Mutex<CookieJar>) -> MutexGuard<'_, CookieJar> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// Lowercase cookie domain without a leading dot.
    pub domain: String,
    pub host_only: bool,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    /// Epoch milliseconds when expired; `None` = session cookie.
    pub expires_at_ms: Option<u64>,
}

#[derive(Debug, Default)]
pub struct CookieJar {
    /// Insertion order (oldest first) for deterministic oldest eviction.
    cookies: Vec<Cookie>,
}

impl CookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shared() -> SharedCookieJar {
        Arc::new(Mutex::new(Self::new()))
    }

    pub fn len(&self) -> usize {
        self.cookies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cookies.is_empty()
    }

    pub fn all(&self) -> &[Cookie] {
        &self.cookies
    }

    pub fn purge_expired(&mut self, now_ms: u64) {
        self.cookies
            .retain(|c| c.expires_at_ms.is_none_or(|exp| exp > now_ms));
    }

    /// Parse and store one `Set-Cookie` header value against the origin that produced it.
    /// Returns `true` if the header was accepted (including explicit expiry deletion of an
    /// existing cookie), `false` if rejected by domain/path/name/value/bounds checks.
    pub fn store_from_header(
        &mut self,
        header_value: &str,
        origin_host: &str,
        request_path: &str,
        now_ms: u64,
    ) -> bool {
        if header_value.chars().any(char::is_control) {
            return false;
        }
        let mut segments = header_value.split(';');
        let Some(pair) = segments.next() else {
            return false;
        };
        let Some((raw_name, raw_value)) = pair.split_once('=') else {
            return false;
        };
        let name = raw_name.trim();
        let raw_val = raw_value.trim();
        let value = if raw_val.len() >= 2 && raw_val.starts_with('"') && raw_val.ends_with('"') {
            &raw_val[1..raw_val.len() - 1]
        } else {
            raw_val
        };
        if !valid_cookie_name(name) || !valid_cookie_value(value) {
            return false;
        }

        let host = normalize_host(origin_host);
        if host.is_empty() || host.chars().any(char::is_whitespace) {
            return false;
        }

        let mut domain_attr: Option<&str> = None;
        let mut path_attr: Option<&str> = None;
        let mut max_age_attr: Option<&str> = None;
        let mut expires_attr: Option<&str> = None;
        let mut secure = false;
        let mut http_only = false;
        for seg in segments {
            let trimmed = seg.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (key, val) = match trimmed.split_once('=') {
                Some((k, v)) => (k.trim(), v.trim()),
                None => (trimmed, ""),
            };
            if key.eq_ignore_ascii_case("domain") {
                domain_attr = Some(val);
            } else if key.eq_ignore_ascii_case("path") {
                path_attr = Some(val);
            } else if key.eq_ignore_ascii_case("max-age") {
                max_age_attr = Some(val);
            } else if key.eq_ignore_ascii_case("expires") {
                expires_attr = Some(val);
            } else if key.eq_ignore_ascii_case("secure") {
                secure = true;
            } else if key.eq_ignore_ascii_case("httponly") {
                http_only = true;
            }
        }

        let (domain, host_only) = match domain_attr {
            None => (host.clone(), true),
            Some(d) => {
                let stripped = d.strip_prefix('.').unwrap_or(d);
                let d_norm = stripped.trim().to_ascii_lowercase();
                if d_norm.is_empty()
                    || d_norm.starts_with('.')
                    || d_norm.ends_with('.')
                    || d_norm.contains("..")
                    || !d_norm
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
                    || !domain_matches(&host, &d_norm)
                    || is_blocked_wide_suffix(&d_norm)
                {
                    return false;
                }
                (d_norm, false)
            }
        };

        let default_path = default_cookie_path(request_path);
        let path = path_attr
            .map(str::trim)
            .filter(|p| p.starts_with('/') && !p.chars().any(char::is_control))
            .unwrap_or(&default_path)
            .to_string();

        let expires_at_ms = cookie_expiry_ms(max_age_attr, expires_attr, now_ms);
        self.purge_expired(now_ms);
        if expires_at_ms.is_some_and(|exp| exp <= now_ms) {
            self.cookies
                .retain(|c| !(c.name == name && c.domain == domain && c.path == path));
            return true;
        }

        // RFC 6265 replacement key is (name, domain, path).
        self.cookies
            .retain(|c| !(c.name == name && c.domain == domain && c.path == path));

        while self.cookies.iter().filter(|c| c.domain == domain).count() >= MAX_COOKIES_PER_DOMAIN {
            if let Some(pos) = self.cookies.iter().position(|c| c.domain == domain) {
                self.cookies.remove(pos);
            } else {
                break;
            }
        }
        while self.cookies.len() >= MAX_TOTAL_COOKIES {
            self.cookies.remove(0);
        }

        self.cookies.push(Cookie {
            name: name.to_string(),
            value: value.to_string(),
            domain,
            host_only,
            path,
            secure,
            http_only,
            expires_at_ms,
        });
        true
    }

    /// Matching, non-expired cookies ordered by longest path first then creation order.
    pub fn cookies_for_request<'a>(
        &'a self,
        host: &str,
        request_path: &str,
        is_secure_transport: bool,
        now_ms: u64,
    ) -> Vec<&'a Cookie> {
        let host = normalize_host(host);
        let mut matched: Vec<(usize, &Cookie)> = self
            .cookies
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.expires_at_ms.is_none_or(|exp| exp > now_ms)
                    && (c.secure && is_secure_transport || !c.secure)
                    && if c.host_only {
                        c.domain == host
                    } else {
                        domain_matches(&host, &c.domain)
                    }
                    && path_matches(&c.path, request_path)
            })
            .collect();
        matched.sort_by(|a, b| {
            b.1.path
                .len()
                .cmp(&a.1.path.len())
                .then_with(|| a.0.cmp(&b.0))
        });
        matched.into_iter().map(|(_, c)| c).collect()
    }

    pub fn cookie_header(
        &self,
        host: &str,
        request_path: &str,
        is_secure_transport: bool,
        now_ms: u64,
    ) -> Option<String> {
        let matched = self.cookies_for_request(host, request_path, is_secure_transport, now_ms);
        if matched.is_empty() {
            return None;
        }
        Some(
            matched
                .iter()
                .map(|c| format!("{}={}", c.name, c.value))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }
}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// RFC 6265 domain-match with dot boundary (`host == domain` or `.domain` suffix).
pub fn domain_matches(host: &str, domain: &str) -> bool {
    let host = normalize_host(host);
    let domain = domain.trim().trim_start_matches('.').to_ascii_lowercase();
    if host == domain || domain.is_empty() {
        return host == domain;
    }
    if host.len() <= domain.len() || !host.ends_with(&domain) {
        return false;
    }
    host.as_bytes()[host.len() - domain.len() - 1] == b'.'
}

/// RFC 6265 §5.1.4 path-match with path boundary check.
pub fn path_matches(cookie_path: &str, request_path: &str) -> bool {
    let req = if request_path.starts_with('/') {
        request_path
    } else {
        "/"
    };
    if req == cookie_path {
        return true;
    }
    if !req.starts_with(cookie_path) {
        return false;
    }
    cookie_path.ends_with('/') || req.as_bytes().get(cookie_path.len()) == Some(&b'/')
}

pub fn default_cookie_path(request_path: &str) -> String {
    if !request_path.starts_with('/') {
        return "/".to_string();
    }
    match request_path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(idx) => request_path[..idx].to_string(),
    }
}

/// Heuristic guard only (NOT a Public Suffix List): blocks single-label suffixes and
/// a small static set of common multi-label public suffixes. See module docs.
fn is_blocked_wide_suffix(domain: &str) -> bool {
    if !domain.contains('.') {
        return true;
    }
    const COMMON_MULTI_LABEL_SUFFIXES: &[&str] = &[
        "co.uk", "org.uk", "ac.uk", "gov.uk", "co.jp", "ne.jp", "or.jp", "com.au", "net.au",
        "org.au", "com.cn", "net.cn", "org.cn", "co.in", "co.kr", "com.br",
    ];
    COMMON_MULTI_LABEL_SUFFIXES.contains(&domain)
}

fn valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_COOKIE_NAME_LEN
        && name.bytes().all(|b| {
            b.is_ascii_graphic()
                && !matches!(
                    b,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'/'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                        | b'{'
                        | b'}'
                )
        })
}

fn valid_cookie_value(value: &str) -> bool {
    value.len() <= MAX_COOKIE_VALUE_LEN
        && value
            .bytes()
            .all(|b| (0x21..0x7F).contains(&b) && b != b';' && b != b'"')
}

fn cookie_expiry_ms(max_age: Option<&str>, expires: Option<&str>, now_ms: u64) -> Option<u64> {
    if let Some(raw) = max_age {
        let s = raw.trim();
        let digits = s.strip_prefix('-').unwrap_or(s);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(seconds) = s.parse::<i64>() {
                if seconds <= 0 {
                    return Some(0);
                }
                return Some(now_ms.saturating_add((seconds as u64).saturating_mul(1000)));
            }
        }
    }
    expires.and_then(parse_http_date_ms)
}

fn parse_http_date_ms(input: &str) -> Option<u64> {
    let normalized: String = input
        .chars()
        .map(|c| if c == ',' || c == '-' { ' ' } else { c })
        .collect();
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    let month_names = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    for (i, tok) in tokens.iter().enumerate() {
        let Some(month_idx) = month_names.iter().position(|m| tok.eq_ignore_ascii_case(m)) else {
            continue;
        };
        if i == 0 || i + 2 >= tokens.len() {
            continue;
        }
        let Ok(day) = tokens[i - 1].parse::<i64>() else {
            continue;
        };
        let Ok(mut year) = tokens[i + 1].parse::<i64>() else {
            continue;
        };
        let time_parts: Vec<&str> = tokens[i + 2].split(':').collect();
        if time_parts.len() != 3 {
            continue;
        }
        let (Ok(hour), Ok(min), Ok(sec)) = (
            time_parts[0].parse::<i64>(),
            time_parts[1].parse::<i64>(),
            time_parts[2].parse::<i64>(),
        ) else {
            continue;
        };
        if !(1..=31).contains(&day)
            || !(0..=23).contains(&hour)
            || !(0..=59).contains(&min)
            || !(0..=60).contains(&sec)
        {
            return None;
        }
        if year < 100 {
            year += if year >= 70 { 1900 } else { 2000 };
        }
        let days = days_from_civil(year, (month_idx + 1) as i64, day);
        let total_secs = days * 86_400 + hour * 3600 + min * 60 + sec;
        if total_secs <= 0 {
            return Some(0);
        }
        return u64::try_from(total_secs)
            .ok()
            .map(|s| s.saturating_mul(1000));
    }
    None
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_date_parse_known_epoch() {
        assert_eq!(parse_http_date_ms("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(
            parse_http_date_ms("Sun, 06 Nov 1994 08:49:37 GMT"),
            Some(784_111_777_000)
        );
        assert_eq!(
            parse_http_date_ms("06-Nov-1994 08:49:37 GMT"),
            Some(784_111_777_000)
        );
        assert_eq!(parse_http_date_ms("not a date"), None);
    }

    #[test]
    fn path_default_directory() {
        assert_eq!(default_cookie_path("/a/b/c"), "/a/b");
        assert_eq!(default_cookie_path("/top"), "/");
        assert_eq!(default_cookie_path(""), "/");
    }
}
