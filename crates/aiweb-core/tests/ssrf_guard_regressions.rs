//! P4-02 SSRF 判定夹具集成红测（负例）。
//!
//! 边界声明 / Boundary: 本文件只验证**受控进程内确定性夹具**的字符串 / IP 字面量分类
//! 与白名单判定；**不解析 DNS、不发起任何连接**。它**不是**浏览器、沙箱、安全验收或
//! 网络验收的证据（**NOT browser / sandbox / security / network acceptance**），不代表
//! 任何安全门禁达成。`resolved_ips` 全部由本测试当作受信任 harness 直接注入。
//!
//! Boundary (English): these tests exercise a **controlled in-process deterministic
//! fixture** for string / IP literal classification and allowlist checks only. No DNS
//! resolution and no connections are performed. This is **NOT browser / sandbox /
//! security / network acceptance** evidence and implies no security gate has been met.
//! `resolved_ips` are injected here as if supplied by a trusted harness.

use aiweb_core::ssrf_guard::{AddressClass, ResolvedTarget, UrlPolicy};
use aiweb_core::EngineError;

fn policy() -> UrlPolicy {
    UrlPolicy::new(&[
        "https://example.com",
        "http://example.com",
        "https://example.com:8443",
    ])
    .expect("fixture allowlist")
}

#[test]
fn red_p4_02_non_http_scheme_rejected() {
    assert_eq!(
        policy().check_url("ftp://example.com", &["93.184.216.34"]),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        policy().check_url("HTTPS://example.com", &["93.184.216.34"]),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_02_userinfo_rejected() {
    assert_eq!(
        policy().check_url("https://user:pass@example.com", &["93.184.216.34"]),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        policy().check_url("https://@example.com", &["93.184.216.34"]),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_02_loopback_ip_rejected() {
    let p = policy();
    assert_eq!(
        UrlPolicy::classify_host("127.0.0.1"),
        AddressClass::Loopback
    );
    assert_eq!(
        p.check_url("https://example.com", &["127.0.0.1"]),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        p.check_url("https://example.com", &["::1"]),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_02_private_ip_rejected() {
    let p = policy();
    assert_eq!(UrlPolicy::classify_host("10.1.2.3"), AddressClass::Private);
    assert_eq!(
        UrlPolicy::classify_host("192.168.0.1"),
        AddressClass::Private
    );
    assert_eq!(
        p.check_url("https://example.com", &["10.1.2.3"]),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        p.check_url("https://example.com", &["172.16.0.1"]),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_02_metadata_ip_rejected() {
    let p = policy();
    assert_eq!(
        UrlPolicy::classify_host("169.254.169.254"),
        AddressClass::Metadata
    );
    assert_eq!(
        UrlPolicy::classify_host("metadata.google.internal"),
        AddressClass::Metadata
    );
    assert_eq!(
        p.check_url("https://example.com", &["169.254.169.254"]),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        p.check_url("https://example.com", &["100.100.100.200"]),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_02_obfuscated_ip_rejected() {
    let p = policy();
    for ip in ["2130706433", "0x7f000001", "0177.0.0.1"] {
        assert_eq!(UrlPolicy::classify_host(ip), AddressClass::Invalid, "{ip}");
        assert_eq!(
            p.check_url("https://example.com", &[ip]),
            Err(EngineError::Unauthorized),
            "{ip}"
        );
    }
}

#[test]
fn red_p4_02_redirect_chain_bad_hop_rejected() {
    let good = ResolvedTarget {
        url: "https://example.com/a",
        resolved_ips: &["93.184.216.34"],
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

#[test]
fn red_p4_02_empty_resolved_ips_rejected() {
    assert_eq!(
        policy().check_url("https://example.com", &[]),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn p4_02_public_target_accepted() {
    let p = policy();
    assert!(p
        .check_url("https://example.com/a/b?q=1", &["93.184.216.34"])
        .is_ok());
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
    assert!(p.check_redirect_chain(&chain).is_ok());
}

#[test]
fn p4_02_chain_length_guard() {
    let p = policy();
    assert_eq!(
        p.check_redirect_chain(&[]),
        Err(EngineError::InvalidPrecondition)
    );
    let hop = ResolvedTarget {
        url: "https://example.com",
        resolved_ips: &["1.1.1.1"],
    };
    assert_eq!(
        p.check_redirect_chain(&[hop; 9]),
        Err(EngineError::InvalidPrecondition)
    );
}

#[test]
fn p4_02_malformed_allowlist_rejected() {
    for origin in [
        "https://example.com/path",
        "https://example.com?x=1",
        "https://example.com#f",
        "https://user@example.com",
        "HTTP://example.com",
        "https://example.com:abc",
    ] {
        assert_eq!(
            UrlPolicy::new(&[origin]),
            Err(EngineError::InvalidPrecondition),
            "{origin}"
        );
    }
}

#[test]
fn p4_02_link_local_ip_rejected() {
    assert_eq!(
        UrlPolicy::classify_host("169.254.10.20"),
        AddressClass::LinkLocal
    );
    assert_eq!(UrlPolicy::classify_host("fe80::1"), AddressClass::LinkLocal);
    assert_eq!(
        policy().check_url("https://example.com", &["169.254.10.20"]),
        Err(EngineError::Unauthorized)
    );
}
