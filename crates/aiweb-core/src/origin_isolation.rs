//! Site Lock / Origin 绑定与响应分区夹具（P4-01，origin isolation fixture）。
//!
//! **受控进程内夹具（controlled in-process fixture）**：本模块只是内存中的确定性值模型，
//! 由受信任 harness 构造绑定与响应；不启动浏览器、不访问网络、不使用时钟 / 线程 /
//! 随机数 / 文件系统。
//!
//! Acceptance boundary: this is a controlled in-process fixture only; it is NOT
//! browser, sandbox, security, or network acceptance evidence. Passing these tests
//! proves nothing about real isolation guarantees.
//!
//! # 明确边界（NOT / 不可信输入）
//!
//! - **页面自报身份一律不可信**：`SiteBinding` 只能由受信任 harness 构造，绝不接受
//!   页面、脚本或网络对端自报的 tenant / site / origin / generation。
//!   Page-supplied identity is never trusted; only harness-issued bindings are accepted.
//! - **响应按 `(tenant, site, origin)` 精确分区**：
//!   Responses are partitioned strictly by `(tenant, site, origin)`. generation 不参与
//!   分区键，但参与调用方与绑定的一致性校验以及分区销毁校验。
//! - **不发起任何网络访问**：No network access is performed — no DNS, no sockets,
//!   no HTTP, no filesystem access; origins are never resolved or connected to.
//! - 不是真实浏览器 Site Lock / Origin 隔离、沙箱、存储分区或安全边界的证据。
//!
//! # 校验顺序与错误映射（Validation order & error mapping）
//!
//! `SiteBinding::new`：tenant/site trim 后必须非空；origin trim 后必须以精确小写
//! `http://` 或 `https://` 开头、host 非空、无空白/控制字符、无 userinfo `@`、
//! 无 `#`、无 `?`；generation > 0。任一不满足返回 `InvalidPrecondition`。
//! 保存 trim 后的 tenant/site/origin。
//!
//! `store`：同一 `(tenant, site, origin)` 分区内相同 label 重复返回 `Conflict`；
//! 不同分区互不影响；成功返回 `()`。
//!
//! `read` 严格按以下顺序短路（identity → generation → existence）：
//! 1. caller 与 binding 的 tenant / site / origin 任一不同 -> `Unauthorized`；
//! 2. caller 与 binding 的 generation 不同 -> `StaleLease`；
//! 3. 分区不存在或 label 不存在 -> `InvalidPrecondition`；
//! 4. 否则返回该 label 的 body 引用。
//!
//! 身份校验先于代际校验，代际校验先于存在性校验，避免用错误类型探测分区内容。
//! In English: identity mismatch -> `Unauthorized`; generation mismatch ->
//! `StaleLease`; missing partition or label -> `InvalidPrecondition`.
//!
//! `drop_partition`：按 `(tenant, site, origin)` 定位分区；分区内任一响应的 generation
//! 与 binding 不同 -> `StaleLease`，分区保持原样；否则移除该分区并返回移除条数；
//! 分区不存在视为 no-op，返回 `Ok(0)`。
//!
//! `partition_count`：当前存活（非空）分区数量。

use crate::{EngineError, EngineResult};
use std::collections::BTreeMap;

/// 由受信任 harness 签发的站点绑定；页面自报身份不参与构造。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteBinding {
    tenant: String,
    site: String,
    origin: String,
    generation: u64,
}

impl SiteBinding {
    /// 构造绑定；任何非法字段一律 fail-closed 返回 `InvalidPrecondition`。
    pub fn new(tenant: &str, site: &str, origin: &str, generation: u64) -> EngineResult<Self> {
        let tenant = tenant.trim();
        let site = site.trim();
        let origin = origin.trim();
        if tenant.is_empty() || site.is_empty() || generation == 0 || !is_valid_origin(origin) {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self {
            tenant: tenant.to_string(),
            site: site.to_string(),
            origin: origin.to_string(),
            generation,
        })
    }

    pub fn tenant(&self) -> &str {
        &self.tenant
    }

    pub fn site(&self) -> &str {
        &self.site
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// 一个响应条目：归属绑定 + 分区内唯一 label + 响应正文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseEnvelope {
    pub binding: SiteBinding,
    pub label: String,
    pub body: String,
}

/// 纯内存响应分区表；键为 `(tenant, site, origin)`，值按 label 去重。
#[derive(Debug, Clone)]
pub struct OriginIsolation {
    partitions: BTreeMap<(String, String, String), Vec<ResponseEnvelope>>,
}

impl OriginIsolation {
    pub fn new() -> Self {
        Self {
            partitions: BTreeMap::new(),
        }
    }

    /// 存入一个响应；同分区同 label 重复返回 `Conflict`，且不修改已有内容。
    pub fn store(&mut self, env: ResponseEnvelope) -> EngineResult<()> {
        let key = partition_key(&env.binding);
        match self.partitions.get_mut(&key) {
            Some(envs) => {
                if envs.iter().any(|existing| existing.label == env.label) {
                    return Err(EngineError::Conflict);
                }
                envs.push(env);
            }
            None => {
                self.partitions.insert(key, vec![env]);
            }
        }
        Ok(())
    }

    /// 按 identity → generation → existence 的顺序校验后读取响应正文。
    pub fn read(
        &self,
        binding: &SiteBinding,
        caller: &SiteBinding,
        label: &str,
    ) -> EngineResult<&str> {
        if binding.tenant != caller.tenant
            || binding.site != caller.site
            || binding.origin != caller.origin
        {
            return Err(EngineError::Unauthorized);
        }
        if binding.generation != caller.generation {
            return Err(EngineError::StaleLease);
        }
        let envs = self
            .partitions
            .get(&partition_key(binding))
            .ok_or(EngineError::InvalidPrecondition)?;
        envs.iter()
            .find(|env| env.label == label)
            .map(|env| env.body.as_str())
            .ok_or(EngineError::InvalidPrecondition)
    }

    /// 精确销毁一个分区；generation 不匹配时拒绝并返回 `StaleLease`。
    pub fn drop_partition(&mut self, binding: &SiteBinding) -> EngineResult<usize> {
        let key = partition_key(binding);
        let Some(envs) = self.partitions.get(&key) else {
            return Ok(0);
        };
        if !envs
            .iter()
            .all(|env| env.binding.generation() == binding.generation())
        {
            return Err(EngineError::StaleLease);
        }
        let removed = envs.len();
        self.partitions.remove(&key);
        Ok(removed)
    }

    pub fn partition_count(&self) -> usize {
        self.partitions.len()
    }
}

impl Default for OriginIsolation {
    fn default() -> Self {
        Self::new()
    }
}

fn partition_key(binding: &SiteBinding) -> (String, String, String) {
    (
        binding.tenant.clone(),
        binding.site.clone(),
        binding.origin.clone(),
    )
}

fn is_valid_origin(origin: &str) -> bool {
    let rest = if let Some(rest) = origin.strip_prefix("https://") {
        rest
    } else if let Some(rest) = origin.strip_prefix("http://") {
        rest
    } else {
        return false;
    };
    let Some(host) = rest.split('/').next() else {
        return false;
    };
    !host.is_empty()
        && !origin.chars().any(|c| c.is_whitespace() || c.is_control())
        && !origin.contains('@')
        && !origin.contains('#')
        && !origin.contains('?')
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn site_binding_trims_identity_and_accepts_both_schemes() {
        let https = binding("  tenant-a  ", " site-1 ", " https://a.invalid ", 1);
        assert_eq!(https.tenant(), "tenant-a");
        assert_eq!(https.site(), "site-1");
        assert_eq!(https.origin(), "https://a.invalid");
        assert_eq!(https.generation(), 1);

        let http = binding("t", "s", "http://b.invalid:8080/path", 2);
        assert_eq!(http.origin(), "http://b.invalid:8080/path");
        assert_eq!(http.generation(), 2);
        assert_eq!(OriginIsolation::new().partition_count(), 0);
        assert_eq!(OriginIsolation::default().partition_count(), 0);
    }

    #[test]
    fn site_binding_rejects_blank_identity_and_zero_generation() {
        for (tenant, site, origin, gen) in [
            ("", "s", "https://a.invalid", 1),
            ("   ", "s", "https://a.invalid", 1),
            ("t", "", "https://a.invalid", 1),
            ("t", "\t", "https://a.invalid", 1),
            ("t", "s", "https://a.invalid", 0),
            ("t", "s", "   ", 1),
        ] {
            assert_eq!(
                SiteBinding::new(tenant, site, origin, gen),
                Err(EngineError::InvalidPrecondition),
                "binding {tenant:?}/{site:?}/{origin:?}/{gen} must be rejected"
            );
        }
    }

    #[test]
    fn site_binding_rejects_malformed_origins() {
        for origin in [
            "HTTPS://a.invalid",
            "HTTP://a.invalid",
            "ftp://a.invalid",
            "a.invalid",
            "//a.invalid",
            "http://",
            "https://",
            "http:///path",
            "http://user@a.invalid",
            "https://user:pass@a.invalid",
            "https://a.invalid/#frag",
            "https://a.invalid#frag",
            "https://a.invalid?q=1",
            "http://a.invalid/x y",
            "http://a.invalid/\npath",
            "http://a.invalid\u{0007}",
        ] {
            assert_eq!(
                SiteBinding::new("t", "s", origin, 1),
                Err(EngineError::InvalidPrecondition),
                "origin {origin:?} must be rejected"
            );
        }
    }

    #[test]
    fn store_then_read_returns_exact_body() {
        let mut iso = OriginIsolation::new();
        let a = binding("t", "s", "https://a.invalid", 1);
        iso.store(envelope(
            "t",
            "s",
            "https://a.invalid",
            1,
            "html",
            "<h1>ok</h1>",
        ))
        .unwrap();
        iso.store(envelope("t", "s", "https://a.invalid", 1, "json", "{}"))
            .unwrap();
        assert_eq!(iso.read(&a, &a, "html"), Ok("<h1>ok</h1>"));
        assert_eq!(iso.read(&a, &a, "json"), Ok("{}"));
        assert_eq!(iso.partition_count(), 1);
    }

    #[test]
    fn duplicate_label_in_same_partition_is_conflict_and_keeps_first_body() {
        let mut iso = OriginIsolation::new();
        iso.store(envelope("t", "s", "https://a.invalid", 1, "k", "first"))
            .unwrap();
        assert_eq!(
            iso.store(envelope("t", "s", "https://a.invalid", 1, "k", "second")),
            Err(EngineError::Conflict)
        );
        let a = binding("t", "s", "https://a.invalid", 1);
        assert_eq!(iso.read(&a, &a, "k"), Ok("first"));
        assert_eq!(iso.partition_count(), 1);
        assert_eq!(
            iso.store(envelope("t", "s", "https://b.invalid", 1, "k", "other")),
            Ok(())
        );
        assert_eq!(iso.partition_count(), 2);
    }

    #[test]
    fn read_rejects_identity_mismatch_before_generation_check() {
        let mut iso = OriginIsolation::new();
        iso.store(envelope("t", "s", "https://a.invalid", 1, "k", "body"))
            .unwrap();
        let data = binding("t", "s", "https://a.invalid", 1);
        let cases = [
            binding("other", "s", "https://a.invalid", 1),
            binding("t", "other", "https://a.invalid", 1),
            binding("t", "s", "https://evil.invalid", 1),
            binding("t", "s", "http://a.invalid", 1),
        ];
        for caller in cases {
            assert_eq!(
                iso.read(&data, &caller, "k"),
                Err(EngineError::Unauthorized)
            );
        }
        // 身份不同且代际也不同时，仍是 Unauthorized 优先。
        let both = binding("other", "s", "https://evil.invalid", 9);
        assert_eq!(iso.read(&data, &both, "k"), Err(EngineError::Unauthorized));
    }

    #[test]
    fn read_rejects_stale_generation_before_existence_check() {
        let mut iso = OriginIsolation::new();
        iso.store(envelope("t", "s", "https://a.invalid", 1, "k", "body"))
            .unwrap();
        let data = binding("t", "s", "https://a.invalid", 1);
        let stale = binding("t", "s", "https://a.invalid", 2);
        assert_eq!(iso.read(&data, &stale, "k"), Err(EngineError::StaleLease));
        assert_eq!(
            iso.read(&stale, &data, "missing"),
            Err(EngineError::StaleLease)
        );
        assert_eq!(iso.read(&stale, &stale, "k"), Ok("body"));
    }

    #[test]
    fn read_missing_partition_or_label_is_invalid_precondition() {
        let iso = OriginIsolation::new();
        let a = binding("t", "s", "https://a.invalid", 1);
        assert_eq!(iso.read(&a, &a, "k"), Err(EngineError::InvalidPrecondition));

        let mut iso = iso;
        iso.store(envelope("t", "s", "https://a.invalid", 1, "k", "body"))
            .unwrap();
        assert_eq!(
            iso.read(&a, &a, "missing"),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn partitions_are_isolated_by_tenant_site_and_origin() {
        let mut iso = OriginIsolation::new();
        iso.store(envelope("t1", "s", "https://a.invalid", 1, "k", "t1"))
            .unwrap();
        iso.store(envelope("t2", "s", "https://a.invalid", 1, "k", "t2"))
            .unwrap();
        iso.store(envelope("t1", "s2", "https://a.invalid", 1, "k", "s2"))
            .unwrap();
        iso.store(envelope("t1", "s", "https://b.invalid", 1, "k", "b"))
            .unwrap();
        assert_eq!(iso.partition_count(), 4);
        for (tenant, site, origin, expected) in [
            ("t1", "s", "https://a.invalid", "t1"),
            ("t2", "s", "https://a.invalid", "t2"),
            ("t1", "s2", "https://a.invalid", "s2"),
            ("t1", "s", "https://b.invalid", "b"),
        ] {
            let b = binding(tenant, site, origin, 1);
            assert_eq!(iso.read(&b, &b, "k"), Ok(expected));
        }
    }

    #[test]
    fn drop_partition_checks_generation_and_removes_all_entries() {
        let mut iso = OriginIsolation::new();
        iso.store(envelope("t", "s", "https://a.invalid", 1, "a", "1"))
            .unwrap();
        iso.store(envelope("t", "s", "https://a.invalid", 1, "b", "2"))
            .unwrap();
        iso.store(envelope(
            "other",
            "s",
            "https://a.invalid",
            1,
            "a",
            "foreign",
        ))
        .unwrap();
        let live = binding("t", "s", "https://a.invalid", 1);
        let stale = binding("t", "s", "https://a.invalid", 2);
        assert_eq!(iso.drop_partition(&stale), Err(EngineError::StaleLease));
        assert_eq!(iso.read(&live, &live, "a"), Ok("1"));
        assert_eq!(iso.partition_count(), 2);
        assert_eq!(iso.drop_partition(&live), Ok(2));
        assert_eq!(iso.partition_count(), 1);
        assert_eq!(
            iso.read(&live, &live, "a"),
            Err(EngineError::InvalidPrecondition)
        );
        let foreign = binding("other", "s", "https://a.invalid", 1);
        assert_eq!(iso.read(&foreign, &foreign, "a"), Ok("foreign"));
    }

    #[test]
    fn drop_missing_partition_is_a_zero_count_noop() {
        let mut iso = OriginIsolation::new();
        let a = binding("t", "s", "https://a.invalid", 7);
        assert_eq!(iso.drop_partition(&a), Ok(0));
        assert_eq!(iso.partition_count(), 0);
    }

    #[test]
    fn drop_rejects_mixed_generations_without_touching_data() {
        let mut iso = OriginIsolation::new();
        iso.store(envelope("t", "s", "https://a.invalid", 1, "a", "1"))
            .unwrap();
        iso.store(envelope("t", "s", "https://a.invalid", 2, "b", "2"))
            .unwrap();
        let gen1 = binding("t", "s", "https://a.invalid", 1);
        assert_eq!(iso.drop_partition(&gen1), Err(EngineError::StaleLease));
        assert_eq!(iso.read(&gen1, &gen1, "a"), Ok("1"));
        assert_eq!(iso.partition_count(), 1);
    }
}
