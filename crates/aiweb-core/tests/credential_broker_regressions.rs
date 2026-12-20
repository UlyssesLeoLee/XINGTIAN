//! WP-P4-03 credential-broker red regressions (fixture-level only).
//!
//! 受控进程内确定性夹具 / controlled in-process deterministic fixture：只处理不透明凭据
//! 句柄，不存储真实密钥、不做加解密、不读写文件、不发网络请求。句柄不是密钥。
//! **NOT** browser / sandbox / security / credential-storage / network acceptance evidence；
//! 这些测试不构成安全验收证据，只验证夹具的绑定/过期/一次性/故障关闭行为。

use aiweb_core::credential_broker::{CredentialBroker, CredentialHandle};
use aiweb_core::EngineError;

const TENANT: &str = "tenant-A";
const AGENT: &str = "agent-1";
const ORIGIN: &str = "https://a.invalid";
const ACTION: &str = "fetch";
const DIGEST: &str = "sha256:abc";

fn issue(broker: &mut CredentialBroker, ttl: u64) -> CredentialHandle {
    broker
        .issue(TENANT, AGENT, ORIGIN, ACTION, DIGEST, ttl)
        .expect("fixture issue must succeed")
}

fn use_ok(broker: &mut CredentialBroker, handle: &CredentialHandle) {
    assert_eq!(
        broker.use_handle(handle, TENANT, AGENT, ORIGIN, ACTION, DIGEST),
        Ok(())
    );
}

#[test]
fn red_p4_03_expired_handle_rejected() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 4);
    assert_eq!(handle.expires_tick(), 4);
    broker.advance_to(3).unwrap();
    use_ok(&mut broker, &handle); // 过期前仍可用（不同句柄场景下验证边界）

    let mut broker2 = CredentialBroker::new();
    let handle2 = issue(&mut broker2, 4);
    broker2.advance_to(handle2.expires_tick()).unwrap();
    assert_eq!(
        broker2.use_handle(&handle2, TENANT, AGENT, ORIGIN, ACTION, DIGEST),
        Err(EngineError::Expired)
    );
}

#[test]
fn red_p4_03_cross_tenant_rejected() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 10);
    assert_eq!(
        broker.use_handle(&handle, "tenant-B", AGENT, ORIGIN, ACTION, DIGEST),
        Err(EngineError::Unauthorized)
    );
    // 首次失败不应消耗句柄：正确上下文仍可用。
    use_ok(&mut broker, &handle);
}

#[test]
fn red_p4_03_cross_origin_rejected() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 10);
    assert_eq!(
        broker.use_handle(
            &handle,
            TENANT,
            AGENT,
            "https://evil.invalid",
            ACTION,
            DIGEST
        ),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_03_cross_action_rejected() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 10);
    assert_eq!(
        broker.use_handle(&handle, TENANT, AGENT, ORIGIN, "navigate", DIGEST),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_03_digest_mismatch_rejected() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 10);
    assert_eq!(
        broker.use_handle(&handle, TENANT, AGENT, ORIGIN, ACTION, "sha256:tampered"),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_03_broker_failure_fails_closed() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 10);
    broker.inject_failure();
    assert_eq!(
        broker.use_handle(&handle, TENANT, AGENT, ORIGIN, ACTION, DIGEST),
        Err(EngineError::Unauthorized)
    );
    // 故障后签发的全新句柄同样 fail-closed。
    let fresh = issue(&mut broker, 10);
    assert_eq!(
        broker.use_handle(&fresh, TENANT, AGENT, ORIGIN, ACTION, DIGEST),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_03_replay_rejected() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 10);
    use_ok(&mut broker, &handle);
    assert_eq!(
        broker.use_handle(&handle, TENANT, AGENT, ORIGIN, ACTION, DIGEST),
        Err(EngineError::Conflict)
    );
}

#[test]
fn red_p4_03_revoked_handle_rejected() {
    let mut broker = CredentialBroker::new();
    let handle = issue(&mut broker, 10);
    assert_eq!(broker.revoke(&handle), Ok(()));
    assert_eq!(
        broker.use_handle(&handle, TENANT, AGENT, ORIGIN, ACTION, DIGEST),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(broker.revoke(&handle), Err(EngineError::InvalidTransition));
}
