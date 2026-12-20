//! Site Lock / Origin 绑定与响应分区回归红测（P4-01，origin isolation fixture）。
//!
//! 受控进程内夹具（controlled in-process fixture）：绑定只能由受信任 harness 构造，
//! 页面自报身份一律不可信。全部断言确定性，不依赖时钟、线程、随机数、网络或文件系统。
//!
//! Acceptance boundary: this is a controlled in-process fixture only; it is NOT
//! browser, sandbox, security, or network acceptance evidence.

use aiweb_core::origin_isolation::{OriginIsolation, ResponseEnvelope, SiteBinding};
use aiweb_core::EngineError;

fn binding(tenant: &str, site: &str, origin: &str, generation: u64) -> SiteBinding {
    SiteBinding::new(tenant, site, origin, generation).unwrap()
}

fn envelope(
    tenant: &str,
    site: &str,
    origin: &str,
    generation: u64,
    label: &str,
    body: &str,
) -> ResponseEnvelope {
    ResponseEnvelope {
        binding: binding(tenant, site, origin, generation),
        label: label.to_string(),
        body: body.to_string(),
    }
}

#[test]
fn red_p4_01_cross_origin_read_rejected() {
    let mut iso = OriginIsolation::new();
    iso.store(envelope(
        "tenant-a",
        "site-1",
        "https://a.invalid",
        1,
        "k",
        "secret-a",
    ))
    .unwrap();

    let owner = binding("tenant-a", "site-1", "https://a.invalid", 1);
    let attacker = binding("tenant-a", "site-1", "https://evil.invalid", 1);
    assert_eq!(
        iso.read(&owner, &attacker, "k"),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        iso.read(&attacker, &attacker, "k"),
        Err(EngineError::InvalidPrecondition)
    );

    // 同一 site 下 http/https 不同 origin 也不能互读。
    let downgraded = binding("tenant-a", "site-1", "http://a.invalid", 1);
    assert_eq!(
        iso.read(&owner, &downgraded, "k"),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(iso.read(&owner, &owner, "k"), Ok("secret-a"));
    assert_eq!(iso.partition_count(), 1);
}

#[test]
fn red_p4_01_cross_tenant_binding_rejected() {
    let mut iso = OriginIsolation::new();
    iso.store(envelope(
        "tenant-a",
        "site-1",
        "https://a.invalid",
        1,
        "k",
        "a-data",
    ))
    .unwrap();

    let owner = binding("tenant-a", "site-1", "https://a.invalid", 1);
    let other = binding("tenant-b", "site-1", "https://a.invalid", 1);
    assert_eq!(
        iso.read(&owner, &other, "k"),
        Err(EngineError::Unauthorized)
    );

    // 跨 tenant 注入只写入自己的分区，不覆盖租户 A 的响应。
    iso.store(envelope(
        "tenant-b",
        "site-1",
        "https://a.invalid",
        1,
        "k",
        "b-data",
    ))
    .unwrap();
    assert_eq!(iso.partition_count(), 2);
    assert_eq!(iso.read(&owner, &owner, "k"), Ok("a-data"));
    assert_eq!(iso.read(&other, &other, "k"), Ok("b-data"));

    // 不同 site 的调用方同样被拒绝。
    let other_site = binding("tenant-a", "site-2", "https://a.invalid", 1);
    assert_eq!(
        iso.read(&owner, &other_site, "k"),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_01_stale_generation_rejected() {
    let mut iso = OriginIsolation::new();
    iso.store(envelope(
        "tenant-a",
        "site-1",
        "https://a.invalid",
        1,
        "k",
        "data",
    ))
    .unwrap();

    let current = binding("tenant-a", "site-1", "https://a.invalid", 1);
    let stale = binding("tenant-a", "site-1", "https://a.invalid", 2);
    assert_eq!(
        iso.read(&current, &stale, "k"),
        Err(EngineError::StaleLease)
    );
    assert_eq!(
        iso.read(&stale, &current, "k"),
        Err(EngineError::StaleLease)
    );

    // 身份错误优先于代际错误。
    let foreign_stale = binding("tenant-b", "site-1", "https://evil.invalid", 9);
    assert_eq!(
        iso.read(&current, &foreign_stale, "k"),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(iso.read(&current, &current, "k"), Ok("data"));
}

#[test]
fn red_p4_01_blank_identity_rejected() {
    assert_eq!(
        SiteBinding::new("", "site-1", "https://a.invalid", 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        SiteBinding::new("tenant-a", "  ", "https://a.invalid", 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        SiteBinding::new("tenant-a", "site-1", "https://a.invalid", 0),
        Err(EngineError::InvalidPrecondition)
    );
    let mut iso = OriginIsolation::new();
    assert_eq!(
        iso.drop_partition(&binding("t", "s", "https://a.invalid", 1)),
        Ok(0)
    );
    assert_eq!(iso.partition_count(), 0);
}

#[test]
fn red_p4_01_duplicate_label_rejected() {
    let mut iso = OriginIsolation::new();
    iso.store(envelope(
        "tenant-a",
        "site-1",
        "https://a.invalid",
        1,
        "k",
        "first",
    ))
    .unwrap();
    assert_eq!(
        iso.store(envelope(
            "tenant-a",
            "site-1",
            "https://a.invalid",
            1,
            "k",
            "second"
        )),
        Err(EngineError::Conflict)
    );
    let owner = binding("tenant-a", "site-1", "https://a.invalid", 1);
    assert_eq!(iso.read(&owner, &owner, "k"), Ok("first"));
    assert_eq!(iso.partition_count(), 1);
}

#[test]
fn red_p4_01_drop_stale_rejected() {
    let mut iso = OriginIsolation::new();
    iso.store(envelope(
        "tenant-a",
        "site-1",
        "https://a.invalid",
        1,
        "k",
        "data",
    ))
    .unwrap();
    let live = binding("tenant-a", "site-1", "https://a.invalid", 1);
    let stale = binding("tenant-a", "site-1", "https://a.invalid", 2);
    assert_eq!(iso.drop_partition(&stale), Err(EngineError::StaleLease));
    assert_eq!(iso.read(&live, &live, "k"), Ok("data"));
    assert_eq!(iso.partition_count(), 1);
    assert_eq!(iso.drop_partition(&live), Ok(1));
    assert_eq!(iso.partition_count(), 0);
}

#[test]
fn red_p4_01_origin_with_userinfo_rejected() {
    for origin in [
        "https://user@a.invalid",
        "https://user:pass@a.invalid",
        "http://user@a.invalid/path",
    ] {
        assert_eq!(
            SiteBinding::new("tenant-a", "site-1", origin, 1),
            Err(EngineError::InvalidPrecondition),
            "origin {origin:?} must be rejected"
        );
    }
    // 小写 scheme 的干净 origin 仍可用。
    let clean = binding("tenant-a", "site-1", "https://a.invalid", 1);
    assert_eq!(clean.origin(), "https://a.invalid");
}

#[test]
fn red_p4_01_empty_partition_after_drop() {
    let mut iso = OriginIsolation::new();
    iso.store(envelope(
        "tenant-a",
        "site-1",
        "https://a.invalid",
        1,
        "a",
        "1",
    ))
    .unwrap();
    iso.store(envelope(
        "tenant-a",
        "site-1",
        "https://a.invalid",
        1,
        "b",
        "2",
    ))
    .unwrap();
    iso.store(envelope(
        "tenant-b",
        "site-1",
        "https://a.invalid",
        1,
        "a",
        "foreign",
    ))
    .unwrap();
    assert_eq!(iso.partition_count(), 2);

    let owner = binding("tenant-a", "site-1", "https://a.invalid", 1);
    assert_eq!(iso.drop_partition(&owner), Ok(2));
    assert_eq!(iso.partition_count(), 1);
    assert_eq!(
        iso.read(&owner, &owner, "a"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        iso.read(&owner, &owner, "b"),
        Err(EngineError::InvalidPrecondition)
    );

    let foreign = binding("tenant-b", "site-1", "https://a.invalid", 1);
    assert_eq!(iso.read(&foreign, &foreign, "a"), Ok("foreign"));
    assert_eq!(iso.drop_partition(&foreign), Ok(1));
    assert_eq!(iso.partition_count(), 0);
}
