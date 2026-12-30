//! Native pure-`std` URL subset parser and reference resolver for XINGTIAN.
//!
//! Scope and honest limits:
//! - This is a **small native subset** (schemes `http`, `https`, `file`, `about`), NOT an
//!   implementation of the full WHATWG URL Standard. There is no IDNA/punycode, no
//!   percent-decoding of path/query/fragment, no IPv4 non-decimal number parsing, and no
//!   userinfo (`user:pass@`) support.
//! - Rejected schemes (including `javascript`, `data`, `vbscript`, `blob`, `ftp`) return
//!   descriptive errors; this module does not claim WHATWG conformance, browser
//!   compatibility, or sandbox/security acceptance.

use std::net::Ipv6Addr;

/// Parsed URL in the supported native subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    /// Lowercase scheme: `"http"` | `"https"` | `"file"` | `"about"`.
    pub scheme: String,
    /// Lowercase host for http/https (IPv6 without brackets); `""` for file/about.
    pub host: String,
    /// Explicit port only (`None` when omitted in input).
    pub port: Option<u16>,
    /// Normalized path starting with `/` for http/https/file; bare name for about.
    pub path: String,
    /// Raw (non-percent-decoded) query string without leading `?`.
    pub query: Option<String>,
    /// Raw (non-percent-decoded) fragment without leading `#`.
    pub fragment: Option<String>,
}

fn parse_port(s: &str) -> Result<u16, String> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid_port_not_digits: '{s}'"));
    }
    let value: u32 = s.parse().map_err(|_| format!("port_out_of_range: '{s}'"))?;
    if !(1..=65535).contains(&value) {
        return Err(format!("port_out_of_range_1_to_65535: {value}"));
    }
    Ok(value as u16)
}

fn parse_http_authority(authority: &str) -> Result<(String, Option<u16>), String> {
    if authority.is_empty() {
        return Err("missing_host_in_authority".to_string());
    }
    if authority.contains('@') {
        return Err("userinfo_not_allowed_in_authority".to_string());
    }
    if authority.starts_with('[') {
        let end = authority
            .find(']')
            .ok_or_else(|| "unclosed_ipv6_bracket_in_host".to_string())?;
        let inner = &authority[1..end];
        inner
            .parse::<Ipv6Addr>()
            .map_err(|_| format!("invalid_ipv6_host: '{inner}'"))?;
        let host = inner.to_ascii_lowercase();
        let rest = &authority[end + 1..];
        let port = if rest.is_empty() {
            None
        } else {
            let pstr = rest
                .strip_prefix(':')
                .ok_or_else(|| "unexpected_chars_after_ipv6_bracket".to_string())?;
            Some(parse_port(pstr)?)
        };
        return Ok((host, port));
    }
    if authority.contains('[') || authority.contains(']') {
        return Err("unexpected_bracket_in_host".to_string());
    }
    let (h, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            if h.contains(':') {
                return Err("multiple_colons_in_non_bracketed_host".to_string());
            }
            (h, Some(parse_port(p)?))
        }
        None => (authority, None),
    };
    if h.is_empty() {
        return Err("empty_host".to_string());
    }
    for label in h.split('.') {
        if label.is_empty() {
            return Err(format!("empty_domain_label_in_host: '{h}'"));
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(format!("invalid_char_in_domain_host: '{h}'"));
        }
    }
    Ok((h.to_ascii_lowercase(), port))
}

fn normalize_path(path: &str) -> String {
    let mut segs: Vec<&str> = Vec::new();
    let mut iter = path.split('/').peekable();
    if path.starts_with('/') {
        iter.next();
    }
    let mut trailing_slash = false;
    while let Some(seg) = iter.next() {
        let is_last = iter.peek().is_none();
        match seg {
            "" => {
                if is_last {
                    trailing_slash = true;
                }
            }
            "." => {
                if is_last {
                    trailing_slash = true;
                }
            }
            ".." => {
                segs.pop();
                if is_last {
                    trailing_slash = true;
                }
            }
            other => segs.push(other),
        }
    }
    let mut out = String::from("/");
    out.push_str(&segs.join("/"));
    if trailing_slash && !out.ends_with('/') {
        out.push('/');
    }
    out
}

fn valid_about_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'/'))
}

fn has_forbidden_chars(s: &str) -> bool {
    s.chars().any(|c| c.is_whitespace() || c.is_control()) || s.contains('\\')
}

fn has_scheme_prefix(s: &str) -> bool {
    if let Some(colon) = s.find(':') {
        let mut bytes = s[..colon].bytes();
        if let Some(first) = bytes.next() {
            return first.is_ascii_alphabetic()
                && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        }
    }
    false
}

fn split_query_fragment(s: &str) -> (&str, Option<String>, Option<String>) {
    let (before_frag, fragment) = match s.split_once('#') {
        Some((a, b)) => (a, Some(b.to_string())),
        None => (s, None),
    };
    let (before_query, query) = match before_frag.split_once('?') {
        Some((a, b)) => (a, Some(b.to_string())),
        None => (before_frag, None),
    };
    (before_query, query, fragment)
}

impl Url {
    pub fn parse(input: &str) -> Result<Url, String> {
        if input.is_empty() {
            return Err("empty_url_input".to_string());
        }
        if has_forbidden_chars(input) {
            return Err("url_contains_whitespace_control_or_backslash".to_string());
        }
        let (scheme_raw, rest) = input
            .split_once(':')
            .ok_or_else(|| format!("missing_scheme_colon: '{input}'"))?;
        if !has_scheme_prefix(input) || scheme_raw.is_empty() {
            return Err(format!("invalid_scheme_syntax: '{scheme_raw}'"));
        }
        let scheme = scheme_raw.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https" | "file" | "about") {
            return Err(format!("unsupported_scheme: '{scheme}'"));
        }

        let (before_query, query, fragment) = split_query_fragment(rest);

        match scheme.as_str() {
            "http" | "https" => {
                let after_slashes = before_query
                    .strip_prefix("//")
                    .ok_or_else(|| "http_url_requires_double_slash_authority".to_string())?;
                let (authority, raw_path) = match after_slashes.find('/') {
                    Some(idx) => (&after_slashes[..idx], &after_slashes[idx..]),
                    None => (after_slashes, ""),
                };
                let (host, port) = parse_http_authority(authority)?;
                let path = if raw_path.is_empty() {
                    "/".to_string()
                } else {
                    normalize_path(raw_path)
                };
                Ok(Url {
                    scheme,
                    host,
                    port,
                    path,
                    query,
                    fragment,
                })
            }
            "file" => {
                let after_slashes = before_query
                    .strip_prefix("//")
                    .ok_or_else(|| "file_url_requires_file_double_slash_prefix".to_string())?;
                let (authority, raw_path) = match after_slashes.find('/') {
                    Some(idx) => (&after_slashes[..idx], &after_slashes[idx..]),
                    None => (after_slashes, ""),
                };
                if authority.contains('@') {
                    return Err("userinfo_not_allowed_in_file_authority".to_string());
                }
                if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
                    return Err(format!("file_remote_host_not_allowed: '{authority}'"));
                }
                if raw_path.is_empty() || !raw_path.starts_with('/') {
                    return Err("file_path_must_be_nonempty_absolute".to_string());
                }
                Ok(Url {
                    scheme,
                    host: String::new(),
                    port: None,
                    path: normalize_path(raw_path),
                    query,
                    fragment,
                })
            }
            "about" => {
                if before_query.starts_with("//") {
                    return Err("about_url_must_not_have_authority".to_string());
                }
                let name = before_query.trim_start_matches('/');
                if !valid_about_name(name) {
                    return Err(format!("invalid_or_empty_about_name: '{name}'"));
                }
                Ok(Url {
                    scheme,
                    host: String::new(),
                    port: None,
                    path: name.to_string(),
                    query,
                    fragment,
                })
            }
            _ => Err(format!("unsupported_scheme: '{scheme}'")),
        }
    }

    pub fn resolve(&self, reference: &str) -> Result<Url, String> {
        let reference = reference.trim();
        if has_forbidden_chars(reference) {
            return Err("reference_contains_whitespace_control_or_backslash".to_string());
        }
        if has_scheme_prefix(reference) {
            return Url::parse(reference);
        }
        if reference.starts_with("//") {
            if !matches!(self.scheme.as_str(), "http" | "https") {
                return Err("protocol_relative_reference_requires_http_base".to_string());
            }
            return Url::parse(&format!("{}:{}", self.scheme, reference));
        }

        let (base_part, query, fragment) = split_query_fragment(reference);

        if matches!(self.scheme.as_str(), "http" | "https") {
            let (path, query, fragment) = if reference.is_empty() || reference.starts_with('#') {
                (self.path.clone(), self.query.clone(), fragment)
            } else if reference.starts_with('?') {
                (self.path.clone(), query, fragment)
            } else if base_part.starts_with('/') {
                (normalize_path(base_part), query, fragment)
            } else {
                let dir_end = self.path.rfind('/').map(|idx| idx + 1).unwrap_or(0);
                let merged = format!("{}{}", &self.path[..dir_end], base_part);
                (normalize_path(&merged), query, fragment)
            };
            return Ok(Url {
                scheme: self.scheme.clone(),
                host: self.host.clone(),
                port: self.port,
                path,
                query,
                fragment,
            });
        }

        if self.scheme == "about" {
            let (path, query, fragment) = if reference.is_empty() || reference.starts_with('#') {
                (self.path.clone(), self.query.clone(), fragment)
            } else if reference.starts_with('?') {
                (self.path.clone(), query, fragment)
            } else {
                if base_part.split('/').any(|seg| seg == ".." || seg == ".") {
                    return Err("about_relative_traversal_not_allowed".to_string());
                }
                let name = base_part.trim_start_matches('/');
                if !valid_about_name(name) {
                    return Err(format!("invalid_about_relative_reference: '{name}'"));
                }
                (name.to_string(), query, fragment)
            };
            return Ok(Url {
                scheme: self.scheme.clone(),
                host: String::new(),
                port: None,
                path,
                query,
                fragment,
            });
        }

        if self.scheme == "file" {
            let (path, query, fragment) = if reference.is_empty() || reference.starts_with('#') {
                (self.path.clone(), self.query.clone(), fragment)
            } else if reference.starts_with('?') {
                (self.path.clone(), query, fragment)
            } else if base_part.starts_with('/') {
                (normalize_path(base_part), query, fragment)
            } else {
                let dir_end = self.path.rfind('/').map(|i| i + 1).unwrap_or(0);
                (
                    normalize_path(&format!("{}{}", &self.path[..dir_end], base_part)),
                    query,
                    fragment,
                )
            };
            return Ok(Url {
                scheme: self.scheme.clone(),
                host: String::new(),
                port: None,
                path,
                query,
                fragment,
            });
        }

        Err(format!(
            "resolve_not_supported_for_base_scheme: '{}'",
            self.scheme
        ))
    }

    pub fn effective_port(&self) -> Option<u16> {
        self.port.or(match self.scheme.as_str() {
            "http" => Some(80),
            "https" => Some(443),
            _ => None,
        })
    }

    pub fn authority(&self) -> String {
        let host_fmt = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        match self.port {
            Some(p) => format!("{host_fmt}:{p}"),
            None => host_fmt,
        }
    }

    pub fn to_url_string(&self) -> String {
        let suffix = match &self.query {
            Some(q) => format!("?{q}"),
            None => String::new(),
        } + &match &self.fragment {
            Some(f) => format!("#{f}"),
            None => String::new(),
        };
        match self.scheme.as_str() {
            "http" | "https" => {
                let p = if self.path.starts_with('/') {
                    self.path.clone()
                } else {
                    format!("/{}", self.path)
                };
                format!("{}://{}{}{}", self.scheme, self.authority(), p, suffix)
            }
            "file" => {
                let p = if self.path.starts_with('/') {
                    self.path.clone()
                } else {
                    format!("/{}", self.path)
                };
                format!("file://{}{}", p, suffix)
            }
            "about" => format!("about:{}{}", self.path.trim_start_matches('/'), suffix),
            _ => format!("{}:{}{}", self.scheme, self.path, suffix),
        }
    }
}

pub fn resolve_url(base: &str, reference: &str) -> Result<String, String> {
    Ok(Url::parse(base)?.resolve(reference)?.to_url_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_normalization_and_ipv6() {
        let u = Url::parse("HTTP://[::1]:8080/a/./b/../?q=1#frag").unwrap();
        assert_eq!(u.scheme, "http");
        assert_eq!(u.host, "::1");
        assert_eq!(u.port, Some(8080));
        assert_eq!(u.path, "/a/");
        assert_eq!(u.authority(), "[::1]:8080");
        assert_eq!(u.to_url_string(), "http://[::1]:8080/a/?q=1#frag");
        let d = Url::parse("https://Example.COM/x").unwrap();
        assert_eq!(d.effective_port(), Some(443));
        assert_eq!(d.port, None);
        assert_eq!(d.to_url_string(), "https://example.com/x");
    }

    #[test]
    fn file_and_about_urls() {
        let f = Url::parse("file://localhost/D:/tmp/../a.html").unwrap();
        assert_eq!(f.path, "/D:/a.html");
        assert_eq!(f.to_url_string(), "file:///D:/a.html");
        assert!(Url::parse("file://remotehost/share/a").is_err());
        assert!(Url::parse("about:").is_err());
        let a = Url::parse("about:home?q=1").unwrap();
        assert_eq!(a.resolve("guide").unwrap().to_url_string(), "about:guide");
        assert_eq!(
            a.resolve("#top").unwrap().to_url_string(),
            "about:home?q=1#top"
        );
        assert!(a.resolve("../escape").is_err());
    }
}
