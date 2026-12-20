//! 短期、绑定上下文的凭据**句柄**夹具 / short-lived, context-bound credential **handle** fixture.
//!
//! 这是受控进程内确定性夹具（controlled in-process deterministic fixture）：只处理不透明
//! 凭据句柄，不存储真实密钥、不做加解密、不读写文件、不发网络请求。句柄不是密钥（a
//! handle is NOT a secret key）；它仅绑定 `tenant / agent / origin / action_type /
//! target_digest` 这五项上下文与一个短期过期刻度，共六项绑定信息。
//!
//! 过期（expired）或代理故障（injected broker failure）一律 fail-closed；不打印、不记录
//! 任何凭据值。时钟由 harness 通过 `advance_to` 推进，无内部时钟、无线程、无随机、无网络、
//! 无文件系统。
//!
//! **NOT** browser / sandbox / security / credential-storage / network acceptance evidence.
//! 本模块不是浏览器、沙箱、安全、凭据存储或网络验收证据，不构成任何安全验收结论。
//!
//! # `use_handle` 校验顺序（validation order）
//! 1. `broken` -> `EngineError::Unauthorized`
//! 2. `revoked` -> `EngineError::Unauthorized`
//! 3. `spent` 复用 / replay -> `EngineError::Conflict`
//! 4. `now_tick >= expires_tick` -> `EngineError::Expired`
//! 5. 绑定（`tenant / agent / origin / action_type / target_digest`）任一不等 -> `Unauthorized`
//! 6. 通过后把句柄 `id` 记入 `spent`（单次使用，一次性）

use crate::{EngineError, EngineResult};
use std::collections::BTreeSet;

/// 不透明凭据句柄（不是密钥）。内部字段私有，外部只能通过 `id()` / `expires_tick()`
/// 读取非敏感元数据；夹具内没有任何可被打印或泄露的凭据值。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialHandle {
    id: String,
    tenant: String,
    agent: String,
    origin: String,
    action_type: String,
    target_digest: String,
    expires_tick: u64,
}

impl CredentialHandle {
    /// 确定性句柄标识，形如 `cred-<n>`；不是密钥，可安全记录用于去重/吊销。
    pub fn id(&self) -> &str {
        &self.id
    }

    /// 句柄失效的绝对刻度（`now_tick >= expires_tick` 即过期）。
    pub fn expires_tick(&self) -> u64 {
        self.expires_tick
    }
}

/// 确定性凭据代理夹具。仅维护一次性使用与吊销状态，不保存任何秘密值。
#[derive(Debug, Default)]
pub struct CredentialBroker {
    now_tick: u64,
    next_id: u64,
    spent: BTreeSet<String>,
    revoked: BTreeSet<String>,
    broken: bool,
}

impl CredentialBroker {
    /// 新建夹具：`now_tick = 0`，首个句柄 id 为 `cred-0`。
    pub fn new() -> Self {
        Self::default()
    }

    /// 由 harness 推进当前刻度；回退（tick < now_tick）拒绝，相等允许。
    pub fn advance_to(&mut self, tick: u64) -> EngineResult<()> {
        if tick < self.now_tick {
            return Err(EngineError::InvalidPrecondition);
        }
        self.now_tick = tick;
        Ok(())
    }

    /// 当前刻度。
    pub fn now_tick(&self) -> u64 {
        self.now_tick
    }

    /// 签发一个短期、绑定上下文的句柄。所有绑定字段 trim 后必须非空，`ttl_ticks` 必须
    /// 大于 0；过期刻度用 `saturating_add` 计算以避免溢出。此处只生成句柄元数据，
    /// 不接触任何真实凭据或秘密值。
    pub fn issue(
        &mut self,
        tenant: &str,
        agent: &str,
        origin: &str,
        action_type: &str,
        target_digest: &str,
        ttl_ticks: u64,
    ) -> EngineResult<CredentialHandle> {
        if tenant.trim().is_empty()
            || agent.trim().is_empty()
            || origin.trim().is_empty()
            || action_type.trim().is_empty()
            || target_digest.trim().is_empty()
            || ttl_ticks == 0
        {
            return Err(EngineError::InvalidPrecondition);
        }
        let id = format!("cred-{}", self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        Ok(CredentialHandle {
            id,
            tenant: tenant.into(),
            agent: agent.into(),
            origin: origin.into(),
            action_type: action_type.into(),
            target_digest: target_digest.into(),
            expires_tick: self.now_tick.saturating_add(ttl_ticks),
        })
    }

    /// 按模块文档中的顺序校验并使用句柄；成功后该句柄永久标记为 `spent`。
    pub fn use_handle(
        &mut self,
        handle: &CredentialHandle,
        tenant: &str,
        agent: &str,
        origin: &str,
        action_type: &str,
        target_digest: &str,
    ) -> EngineResult<()> {
        if self.broken {
            return Err(EngineError::Unauthorized);
        }
        if self.revoked.contains(handle.id()) {
            return Err(EngineError::Unauthorized);
        }
        if self.spent.contains(handle.id()) {
            return Err(EngineError::Conflict);
        }
        if self.now_tick >= handle.expires_tick {
            return Err(EngineError::Expired);
        }
        if handle.tenant != tenant
            || handle.agent != agent
            || handle.origin != origin
            || handle.action_type != action_type
            || handle.target_digest != target_digest
        {
            return Err(EngineError::Unauthorized);
        }
        self.spent.insert(handle.id().into());
        Ok(())
    }

    /// 吊销句柄：已使用（spent）-> `Conflict`；重复吊销 -> `InvalidTransition`。
    pub fn revoke(&mut self, handle: &CredentialHandle) -> EngineResult<()> {
        if self.spent.contains(handle.id()) {
            return Err(EngineError::Conflict);
        }
        if self.revoked.contains(handle.id()) {
            return Err(EngineError::InvalidTransition);
        }
        self.revoked.insert(handle.id().into());
        Ok(())
    }

    /// 由 harness 显式注入代理故障；之后所有 `use_handle` 调用 fail-closed。
    pub fn inject_failure(&mut self) {
        self.broken = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> (CredentialBroker, CredentialHandle) {
        let mut broker = CredentialBroker::new();
        let handle = broker
            .issue(
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc",
                10,
            )
            .unwrap();
        (broker, handle)
    }

    #[test]
    fn issue_validates_bindings_and_ttl() {
        let mut broker = CredentialBroker::new();
        assert_eq!(
            broker.issue("", "a", "o", "fetch", "d", 1),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            broker.issue("t", "  ", "o", "fetch", "d", 1),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            broker.issue("t", "a", "o", "fetch", "\t", 1),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            broker.issue("t", "a", "o", "fetch", "d", 0),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(broker.issue("t", "a", "o", "fetch", "d", 1).is_ok());
    }

    #[test]
    fn handle_is_opaque_and_ids_increase() {
        let mut broker = CredentialBroker::new();
        let h0 = broker.issue("t", "a", "o", "fetch", "d", 3).unwrap();
        let h1 = broker.issue("t", "a", "o", "fetch", "d", 3).unwrap();
        assert_eq!(h0.id(), "cred-0");
        assert_eq!(h1.id(), "cred-1");
        assert_eq!(h0.expires_tick(), 3);
        assert_ne!(h0.id(), h1.id());
    }

    #[test]
    fn advance_to_is_monotonic() {
        let mut broker = CredentialBroker::new();
        assert_eq!(broker.now_tick(), 0);
        assert_eq!(broker.advance_to(0), Ok(()));
        assert_eq!(broker.advance_to(5), Ok(()));
        assert_eq!(broker.now_tick(), 5);
        assert_eq!(broker.advance_to(4), Err(EngineError::InvalidPrecondition));
        assert_eq!(broker.now_tick(), 5);
    }

    #[test]
    fn expiry_uses_saturating_add() {
        let mut broker = CredentialBroker::new();
        broker.advance_to(u64::MAX - 2).unwrap();
        let handle = broker.issue("t", "a", "o", "fetch", "d", 10).unwrap();
        assert_eq!(handle.expires_tick(), u64::MAX);
    }

    #[test]
    fn successful_use_is_single_shot() {
        let (mut broker, handle) = seeded();
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Ok(())
        );
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Conflict)
        );
    }

    #[test]
    fn expired_handle_rejected() {
        let (mut broker, handle) = seeded();
        broker.advance_to(handle.expires_tick()).unwrap();
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Expired)
        );
    }

    #[test]
    fn every_binding_must_match() {
        let (mut broker, handle) = seeded();
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-B",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-2",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://evil.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "navigate",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:bad"
            ),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn revoke_lifecycle() {
        let (mut broker, handle) = seeded();
        assert_eq!(broker.revoke(&handle), Ok(()));
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(broker.revoke(&handle), Err(EngineError::InvalidTransition));
    }

    #[test]
    fn revoke_after_use_conflicts() {
        let (mut broker, handle) = seeded();
        broker
            .use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc",
            )
            .unwrap();
        assert_eq!(broker.revoke(&handle), Err(EngineError::Conflict));
    }

    #[test]
    fn injected_failure_fails_closed() {
        let (mut broker, handle) = seeded();
        broker.inject_failure();
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn checks_follow_documented_precedence() {
        let (mut broker, handle) = seeded();
        // 先使用后过期：spent(Conflict) 优先于 Expired。
        broker
            .use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc",
            )
            .unwrap();
        broker.advance_to(handle.expires_tick()).unwrap();
        assert_eq!(
            broker.use_handle(
                &handle,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Conflict)
        );
        // 先吊销后过期：revoked(Unauthorized) 优先于 Expired。
        let (mut broker2, handle2) = seeded();
        broker2.revoke(&handle2).unwrap();
        broker2.advance_to(handle2.expires_tick()).unwrap();
        assert_eq!(
            broker2.use_handle(
                &handle2,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
        // 故障优先于一切。
        broker2.inject_failure();
        assert_eq!(
            broker2.use_handle(
                &handle2,
                "tenant-A",
                "agent-1",
                "https://a.invalid",
                "fetch",
                "sha256:abc"
            ),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn default_matches_new() {
        let a = CredentialBroker::default();
        let b = CredentialBroker::new();
        assert_eq!(a.now_tick(), b.now_tick());
    }
}
