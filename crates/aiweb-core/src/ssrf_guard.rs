//! P4-02 SSRF 防护夹具：仅做字符串 / IP 字面量分类判定。
//!
//! ## 边界声明 / Boundary
//!
//! 中文：本模块是**受控进程内确定性夹具（controlled in-process fixture）**，只做字符串与
//! IP 字面量的分类判定；**不解析 DNS、不发起任何连接**，也不使用时钟、线程、随机数或
//! 文件系统。它**不是**浏览器、沙箱、安全验收或网络验收的证据（**NOT browser / sandbox /
//! security / network acceptance**），不代表任何安全门禁达成。`resolved_ips` 必须由受信任
//! harness 在外部解析后提供，本模块从不自行解析名称。白名单默认是 **deny-by-default**：
//! 未显式登记的 origin 一律拒绝。重定向链**逐跳重新校验**，任一跳拒绝则整链拒绝；本模块
//! 不会自动跟随、不会发出任何请求。
//!
//! English: This module is a **controlled in-process deterministic fixture**. It only
//! classifies string / IP literals. It performs **no DNS resolution and opens no
//! connections**, and uses no clock, threads, randomness or filesystem. It is **NOT browser /
//! sandbox / security / network acceptance** evidence and does not imply any security gate
//! has been met. `resolved_ips` must be supplied by a trusted harness; this module never
//! resolves names itself. The allowlist is **deny-by-default**: any origin not explicitly
//! registered is rejected. Redirect chains are **re-validated hop by hop**; a single rejected
//! hop rejects the whole chain, and no request is ever followed or emitted.
//!
//! ## 校验顺序与错误映射 / Validation order and error mapping
//!
//! - `new`：空列表、或任一 origin 不合式（scheme 非小写 `http://` / `https://`、含大写字符、
//!   含 path/query/fragment/userinfo/空白/控制字符、host 为空、端口非十进制或越界）
//!   → `InvalidPrecondition`；重复项去重。
//! - `check_url` 严格按序：① scheme 必须为小写 `http://` / `https://`；② 全文无空白/控制
//!   字符、无 `@`、无 `#`；③ authority 中 host 非空；④ URL 的 origin
//!   （`scheme://host[:port]`）必须在白名单；⑤ `resolved_ips` 非空且逐项 `classify_host`
//!   为 `Public`。任一步失败（含 `Invalid` 类别）→ `Unauthorized`。
//! - `check_redirect_chain`：空链或 >8 跳 → `InvalidPrecondition`；否则逐跳调用 `check_url`
//!   并原样传播错误。
//!
//! English mapping: `new` returns `InvalidPrecondition` for an empty list or any malformed
//! origin and de-duplicates entries. `check_url` fails with `Unauthorized` at any of its five
//! ordered steps (scheme, forbidden characters, empty host, allowlist miss, empty or
//! non-public `resolved_ips`, including the `Invalid` class). `check_redirect_chain` yields
//! `InvalidPrecondition` for an empty or >8-hop chain, otherwise propagates each hop's
//! `check_url` error unchanged.

use std::collections::BTreeSet;

use crate::{EngineError, EngineResult};

/// 字面量地址分类，仅按字面量判定，不做 DNS 解析 / Literal address classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressClass {
    Public,
    Loopback,
    Private,
    LinkLocal,
    Metadata,
    Invalid,
}

/// 一个重定向跳点：URL 与解析后 IP 均由受信任 harness 提供 / One redirect hop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedTarget<'a> {
    pub url: &'a str,
    pub resolved_ips: &'a [&'a str],
}

/// deny-by-default 的精确 origin 白名单 / Allowlist of exact origins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlPolicy {
    allowed_origins: BTreeSet<String>,
}

impl UrlPolicy {
    /// 构建白名单；空列表或不合式条目一律拒绝，重复项去重。
    pub fn new(allowed_origins: &[&str]) -> EngineResult<Self> {
        if allowed_origins.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let mut set = BTreeSet::new();
        for origin in allowed_origins {
            let entry = parse_whitelist_origin(origin).ok_or(EngineError::InvalidPrecondition)?;
            set.insert(entry);
        }
        Ok(Self {
            allowed_origins: set,
        })
    }

    /// 纯字符串 / IP 字面量分类；不解析 DNS、不连接。
    pub fn classify_host(host: &str) -> AddressClass {
        if host.is_empty()
            || host
                .chars()
                .any(|c| c.is_ascii_whitespace() || c.is_ascii_control())
        {
            return AddressClass::Invalid;
        }

        let trimmed = host.strip_suffix('.').unwrap_or(host);
        if trimmed.eq_ignore_ascii_case("metadata.google.internal") {
            return AddressClass::Metadata;
        }

        if let Some(octets) = parse_ipv4(host) {
            return classify_ipv4(octets);
        }

        if host.contains(':') {
            return match parse_ipv6(host) {
                Some(words) => classify_ipv6(words),
                None => AddressClass::Invalid,
            };
        }

        // 十进制整数、八进制混淆或截断的 IP 形式：全由数字与点组成却不是合法 IPv4。
        if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return AddressClass::Invalid;
        }

        // 十六进制混淆 IP，如 0x7f000001 / 0x7f.0x00.0x00.0x01。
        let lower = host.to_ascii_lowercase();
        if lower.starts_with("0x") || lower.split('.').all(|part| part.starts_with("0x")) {
            return AddressClass::Invalid;
        }

        if is_valid_hostname(host) {
            AddressClass::Public
        } else {
            AddressClass::Invalid
        }
    }

    /// 单跳 URL 校验；不解析 DNS、不连接，只比对白名单与 harness 提供的 IP 列表。
    pub fn check_url(&self, url: &str, resolved_ips: &[&str]) -> EngineResult<()> {
        let (scheme, rest) = split_scheme(url).ok_or(EngineError::Unauthorized)?;
        if url
            .chars()
            .any(|c| c.is_ascii_whitespace() || c.is_ascii_control() || c == '@' || c == '#')
        {
            return Err(EngineError::Unauthorized);
        }

        let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        let (host, _) = split_authority(authority).ok_or(EngineError::Unauthorized)?;
        if host.is_empty() {
            return Err(EngineError::Unauthorized);
        }

        let origin = format!("{}://{}", scheme, authority);
        if !self.allowed_origins.contains(origin.as_str()) {
            return Err(EngineError::Unauthorized);
        }

        if resolved_ips.is_empty()
            || resolved_ips
                .iter()
                .any(|ip| Self::classify_host(ip) != AddressClass::Public)
        {
            return Err(EngineError::Unauthorized);
        }

        Ok(())
    }

    /// 逐跳重新校验重定向链；不自动跟随、不发起请求。
    pub fn check_redirect_chain(&self, chain: &[ResolvedTarget<'_>]) -> EngineResult<()> {
        if chain.is_empty() || chain.len() > 8 {
            return Err(EngineError::InvalidPrecondition);
        }
        for hop in chain {
            self.check_url(hop.url, hop.resolved_ips)?;
        }
        Ok(())
    }
}

/// 仅接受精确小写 `http://` / `https://` 前缀。
fn split_scheme(value: &str) -> Option<(&str, &str)> {
    if let Some(rest) = value.strip_prefix("http://") {
        Some(("http", rest))
    } else if let Some(rest) = value.strip_prefix("https://") {
        Some(("https", rest))
    } else {
        None
    }
}

/// 校验白名单条目：无 path/query/fragment/userinfo/空白/控制字符/大写，host 非空，端口十进制。
fn parse_whitelist_origin(origin: &str) -> Option<String> {
    if origin.is_empty()
        || origin.bytes().any(|b| b.is_ascii_uppercase())
        || origin
            .chars()
            .any(|c| c.is_ascii_whitespace() || c.is_ascii_control())
    {
        return None;
    }
    let (scheme, authority) = split_scheme(origin)?;
    if authority.is_empty()
        || authority.contains('/')
        || authority.contains('?')
        || authority.contains('#')
        || authority.contains('@')
    {
        return None;
    }
    let (host, _) = split_authority(authority)?;
    if host.is_empty() {
        return None;
    }
    Some(format!("{}://{}", scheme, authority))
}

/// 拆分 authority 为 (host, port)；支持方括号 IPv6，端口必须是十进制 1..=65535。
fn split_authority(authority: &str) -> Option<(&str, Option<&str>)> {
    if authority.starts_with('[') {
        let end = authority.find(']')?;
        let host = &authority[1..end];
        if host.is_empty() {
            return None;
        }
        let tail = &authority[end + 1..];
        if tail.is_empty() {
            return Some((host, None));
        }
        let port = tail.strip_prefix(':')?;
        if !valid_port(port) {
            return None;
        }
        Some((host, Some(port)))
    } else {
        match authority.rfind(':') {
            Some(idx) => {
                let host = &authority[..idx];
                let port = &authority[idx + 1..];
                if host.is_empty() || host.contains(':') || !valid_port(port) {
                    return None;
                }
                Some((host, Some(port)))
            }
            None => {
                if authority.is_empty() {
                    None
                } else {
                    Some((authority, None))
                }
            }
        }
    }
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && matches!(port.parse::<u16>(), Ok(p) if p > 0)
}

/// 严格点分十进制 IPv4；拒绝前导零（避免八进制混淆）。
fn parse_ipv4(host: &str) -> Option<[u8; 4]> {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut octets = [0u8; 4];
    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty()
            || !part.bytes().all(|b| b.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return None;
        }
        let value = part.parse::<u16>().ok()?;
        if value > 255 {
            return None;
        }
        octets[idx] = value as u8;
    }
    Some(octets)
}

fn classify_ipv4(octets: [u8; 4]) -> AddressClass {
    if octets == [169, 254, 169, 254] || octets == [100, 100, 100, 200] {
        AddressClass::Metadata
    } else if octets[0] == 127 {
        AddressClass::Loopback
    } else if octets[0] == 10
        || (octets[0] == 172 && (16..=31).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 168)
    {
        AddressClass::Private
    } else if octets[0] == 169 && octets[1] == 254 {
        AddressClass::LinkLocal
    } else {
        AddressClass::Public
    }
}

/// 解析 IPv6 字面量为 8 个 hextet；支持尾部内嵌 IPv4 与单个 `::` 压缩。
fn parse_ipv6(host: &str) -> Option<[u16; 8]> {
    fn side(side: &str) -> Option<Vec<u16>> {
        if side.is_empty() {
            return Some(Vec::new());
        }
        let mut words = Vec::new();
        for token in side.split(':') {
            if token.is_empty() {
                return None;
            }
            if token.contains('.') {
                let v4 = parse_ipv4(token)?;
                words.push(((v4[0] as u16) << 8) | v4[1] as u16);
                words.push(((v4[2] as u16) << 8) | v4[3] as u16);
            } else {
                if token.len() > 4 {
                    return None;
                }
                words.push(u16::from_str_radix(token, 16).ok()?);
            }
        }
        Some(words)
    }

    let mut words = [0u16; 8];
    if let Some(pos) = host.find("::") {
        if host[pos + 2..].contains("::") {
            return None;
        }
        let left = side(&host[..pos])?;
        let right = side(&host[pos + 2..])?;
        if left.len() + right.len() >= 8 {
            return None;
        }
        words[..left.len()].copy_from_slice(&left);
        let right_start = 8 - right.len();
        words[right_start..].copy_from_slice(&right);
    } else {
        let parts = side(host)?;
        if parts.len() != 8 {
            return None;
        }
        words.copy_from_slice(&parts);
    }
    Some(words)
}

fn classify_ipv6(words: [u16; 8]) -> AddressClass {
    if words[..7].iter().all(|&w| w == 0) && words[7] == 1 {
        return AddressClass::Loopback;
    }
    // IPv4-mapped，如 ::ffff:127.0.0.1。
    if words[..5].iter().all(|&w| w == 0) && words[5] == 0xffff {
        let v4 = [
            (words[6] >> 8) as u8,
            (words[6] & 0xff) as u8,
            (words[7] >> 8) as u8,
            (words[7] & 0xff) as u8,
        ];
        return classify_ipv4(v4);
    }
    // IPv4-compatible，如 ::127.0.0.1。
    if words[..6].iter().all(|&w| w == 0) && (words[6] != 0 || words[7] > 1) {
        let v4 = [
            (words[6] >> 8) as u8,
            (words[6] & 0xff) as u8,
            (words[7] >> 8) as u8,
            (words[7] & 0xff) as u8,
        ];
        return classify_ipv4(v4);
    }
    // fc00::/7（唯一本地地址）。
    if words[0] & 0xfe00 == 0xfc00 {
        return AddressClass::Private;
    }
    // fe80::/10（链路本地地址）。
    if words[0] & 0xffc0 == 0xfe80 {
        return AddressClass::LinkLocal;
    }
    AddressClass::Public
}

fn is_valid_hostname(host: &str) -> bool {
    let name = host.strip_suffix('.').unwrap_or(host);
    if name.is_empty() || name.len() > 253 {
        return false;
    }
    for label in name.split('.') {
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        let bytes = label.as_bytes();
        if bytes[0] == b'-' || bytes[bytes.len() - 1] == b'-' {
            return false;
        }
        if !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> UrlPolicy {
        UrlPolicy::new(&["https://example.com", "http://example.com"]).unwrap()
    }

    #[test]
    fn classify_ipv4_loopback_range() {
        for host in ["127.0.0.1", "127.1.2.3", "127.255.255.254"] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Loopback,
                "{host}"
            );
        }
    }

    #[test]
    fn classify_ipv6_loopback() {
        for host in ["::1", "0:0:0:0:0:0:0:1", "::ffff:127.0.0.1"] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Loopback,
                "{host}"
            );
        }
    }

    #[test]
    fn classify_private_ipv4_ranges() {
        for host in [
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.1.1",
        ] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Private,
                "{host}"
            );
        }
        assert_eq!(UrlPolicy::classify_host("172.15.0.1"), AddressClass::Public);
        assert_eq!(UrlPolicy::classify_host("172.32.0.1"), AddressClass::Public);
    }

    #[test]
    fn classify_private_ipv6_ula() {
        for host in ["fc00::1", "fd12:3456:789a::1"] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Private,
                "{host}"
            );
        }
    }

    #[test]
    fn classify_link_local_ipv4_ipv6() {
        for host in ["169.254.1.1", "169.254.255.254", "fe80::1", "febf::abcd"] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::LinkLocal,
                "{host}"
            );
        }
    }

    #[test]
    fn classify_metadata_literals() {
        for host in [
            "169.254.169.254",
            "100.100.100.200",
            "metadata.google.internal",
            "METADATA.GOOGLE.INTERNAL.",
        ] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Metadata,
                "{host}"
            );
        }
    }

    #[test]
    fn classify_obfuscated_forms_are_invalid() {
        for host in [
            "2130706433",
            "0x7f000001",
            "0177.0.0.1",
            "0x7f.0x00.0x00.0x01",
            "127.1",
        ] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Invalid,
                "{host}"
            );
        }
    }

    #[test]
    fn classify_malformed_literals_are_invalid() {
        for host in [
            "",
            "256.1.1.1",
            "1.2.3.4.5",
            "1.2.3",
            "::gg",
            "1::2::3",
            "a b",
            "bad_host",
        ] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Invalid,
                "{host}"
            );
        }
    }

    #[test]
    fn classify_public_literals_and_hostnames() {
        for host in [
            "example.com",
            "8.8.8.8",
            "1.1.1.1",
            "2001:db8::1",
            "sub.example.com.",
        ] {
            assert_eq!(
                UrlPolicy::classify_host(host),
                AddressClass::Public,
                "{host}"
            );
        }
    }

    #[test]
    fn new_rejects_empty_list() {
        assert_eq!(UrlPolicy::new(&[]), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn new_rejects_malformed_origins() {
        for origin in [
            "HTTP://example.com",
            "ftp://example.com",
            "https://ExAmPle.com",
            "https://example.com/path",
            "https://example.com?q=1",
            "https://example.com#f",
            "https://user@example.com",
            "https://exa mple.com",
            "https://",
            "https://example.com:abc",
            "https://example.com:99999",
        ] {
            assert_eq!(
                UrlPolicy::new(&[origin]),
                Err(EngineError::InvalidPrecondition),
                "{origin}"
            );
        }
    }

    #[test]
    fn new_dedups_and_accepts_bracketed_ipv6_origin() {
        let p = UrlPolicy::new(&[
            "https://example.com",
            "https://example.com",
            "http://example.com:8080",
            "https://[2001:db8::1]:443",
        ])
        .unwrap();
        assert_eq!(p.allowed_origins.len(), 3);
        assert!(p.allowed_origins.contains("https://example.com"));
    }

    #[test]
    fn check_url_accepts_allowlisted_origin_with_path() {
        let p = policy();
        assert!(p
            .check_url("https://example.com/a/b?q=1", &["93.184.216.34"])
            .is_ok());
        assert!(p.check_url("http://example.com", &["1.1.1.1"]).is_ok());
    }

    #[test]
    fn check_url_rejects_unlisted_origin() {
        assert_eq!(
            policy().check_url("https://other.example", &["93.184.216.34"]),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn check_url_rejects_userinfo_fragment_and_bad_scheme() {
        let p = policy();
        for url in [
            "https://user@example.com",
            "https://example.com#frag",
            "ftp://example.com",
            "HTTPS://example.com",
            "https://example.com/a b",
            "https://@example.com",
        ] {
            assert_eq!(
                p.check_url(url, &["93.184.216.34"]),
                Err(EngineError::Unauthorized),
                "{url}"
            );
        }
    }

    #[test]
    fn check_url_rejects_non_public_resolved_ips() {
        let p = policy();
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.169.254",
            "2130706433",
            "999.999.999.999",
        ] {
            assert_eq!(
                p.check_url("https://example.com", &[ip]),
                Err(EngineError::Unauthorized),
                "{ip}"
            );
        }
        assert_eq!(
            p.check_url("https://example.com", &[]),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn check_redirect_chain_accepts_all_public_hops() {
        let chain = [
            ResolvedTarget {
                url: "https://example.com/a",
                resolved_ips: &["93.184.216.34"],
            },
            ResolvedTarget {
                url: "http://example.com/b",
                resolved_ips: &["1.1.1.1"],
            },
        ];
        assert!(policy().check_redirect_chain(&chain).is_ok());
    }

    #[test]
    fn check_redirect_chain_rejects_empty_and_too_long() {
        let p = policy();
        assert_eq!(
            p.check_redirect_chain(&[]),
            Err(EngineError::InvalidPrecondition)
        );
        let hop = ResolvedTarget {
            url: "https://example.com",
            resolved_ips: &["1.1.1.1"],
        };
        let chain = [hop; 9];
        assert_eq!(
            p.check_redirect_chain(&chain),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn check_redirect_chain_rejects_bad_hop() {
        let good = ResolvedTarget {
            url: "https://example.com/a",
            resolved_ips: &["1.1.1.1"],
        };
        let bad = ResolvedTarget {
            url: "https://example.com/b",
            resolved_ips: &["127.0.0.1"],
        };
        assert_eq!(
            policy().check_redirect_chain(&[good, bad]),
            Err(EngineError::Unauthorized)
        );
    }
}
