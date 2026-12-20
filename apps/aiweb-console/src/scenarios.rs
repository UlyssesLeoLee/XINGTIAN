//! P6-01 场景工作台夹具运行器。
//!
//! 中文边界声明：本模块是**受控进程内夹具（controlled in-process fixture）**，只按固定顺序
//! 编排既有 `aiweb-core` 夹具的确定性调用；**不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 网络
//! 验收证据，不新增安全语义、不发起任何网络请求、不读写文件系统，也不使用时钟 / 线程 / 随机数。
//! 步骤 outcome 为 `rejected` 仅表示对应夹具按设计拒绝该操作，不构成任何安全保证。
//!
//! English boundary: controlled in-process fixture only. It merely sequences
//! existing `aiweb-core` fixtures and adds no security semantics and emits no
//! requests. It is NOT browser / headless browser / sandbox / security / network
//! acceptance evidence. A `rejected` step means the fixture refused by design.
#![allow(dead_code)]

use aiweb_core::credential_broker::CredentialBroker;
use aiweb_core::handoff::HandoffSession;
use aiweb_core::network_broker::{EffectState, EgressBroker};
use aiweb_core::origin_isolation::{OriginIsolation, ResponseEnvelope, SiteBinding};
use aiweb_core::page_ownership::{PageOrigin, SpaceRegistry};
use aiweb_core::resource_limits::{admit, AdmissionDecision, ProcessTreeUsage, ResourceBudget};
use aiweb_core::sandbox_admission::{
    admit as sandbox_admit, missing_signals, signals_complete, CapabilitySnapshot,
};
use aiweb_core::ssrf_guard::{ResolvedTarget, UrlPolicy};
use aiweb_core::{EngineError, EngineResult};

pub struct ScenarioStep {
    pub step: String,
    pub expected: &'static str,
    pub outcome: &'static str,
    pub detail: String,
}

pub struct ScenarioResult {
    pub scenario: String,
    pub title: String,
    pub all_expected: bool,
    pub steps: Vec<ScenarioStep>,
}

const SCENARIO_IDS: &[&str] = &[
    "origin-isolation",
    "ssrf-guard",
    "credential-broker",
    "resource-limits",
    "network-broker",
    "sandbox-admission",
    "handoff",
    "page-ownership",
];

const TITLE_ORIGIN_ISOLATION: &str = "Site Lock / Origin 分区（P4-01）";
const TITLE_SSRF_GUARD: &str = "SSRF 字面量白名单（P4-02）";
const TITLE_CREDENTIAL_BROKER: &str = "短期绑定凭据句柄（P4-03）";
const TITLE_RESOURCE_LIMITS: &str = "进程树资源上限（P4-04）";
const TITLE_NETWORK_BROKER: &str = "出站双重权限门（P4-05）";
const TITLE_SANDBOX_ADMISSION: &str = "沙箱能力准入（P4-06）";
const TITLE_HANDOFF: &str = "控制权交接与 fencing（P3）";
const TITLE_PAGE_OWNERSHIP: &str = "页面归属与保护（P3）";

pub fn scenario_ids() -> &'static [&'static str] {
    SCENARIO_IDS
}

pub fn scenario_title(id: &str) -> Option<&'static str> {
    match id {
        "origin-isolation" => Some(TITLE_ORIGIN_ISOLATION),
        "ssrf-guard" => Some(TITLE_SSRF_GUARD),
        "credential-broker" => Some(TITLE_CREDENTIAL_BROKER),
        "resource-limits" => Some(TITLE_RESOURCE_LIMITS),
        "network-broker" => Some(TITLE_NETWORK_BROKER),
        "sandbox-admission" => Some(TITLE_SANDBOX_ADMISSION),
        "handoff" => Some(TITLE_HANDOFF),
        "page-ownership" => Some(TITLE_PAGE_OWNERSHIP),
        _ => None,
    }
}

pub fn run_scenario(id: &str) -> Option<ScenarioResult> {
    match id {
        "origin-isolation" => Some(run_origin_isolation()),
        "ssrf-guard" => Some(run_ssrf_guard()),
        "credential-broker" => Some(run_credential_broker()),
        "resource-limits" => Some(run_resource_limits()),
        "network-broker" => Some(run_network_broker()),
        "sandbox-admission" => Some(run_sandbox_admission()),
        "handoff" => Some(run_handoff()),
        "page-ownership" => Some(run_page_ownership()),
        _ => None,
    }
}

struct Recorder {
    steps: Vec<ScenarioStep>,
}

impl Recorder {
    fn new() -> Self {
        Self { steps: Vec::new() }
    }

    fn ok(&mut self, step: &str, detail: String) {
        self.steps.push(ScenarioStep {
            step: step.to_string(),
            expected: "ok",
            outcome: "ok",
            detail,
        });
    }

    fn rejected(&mut self, step: &str, detail: String) {
        self.steps.push(ScenarioStep {
            step: step.to_string(),
            expected: "rejected",
            outcome: "rejected",
            detail,
        });
    }

    fn unexpected(&mut self, step: &str, expected: &'static str, detail: String) {
        self.steps.push(ScenarioStep {
            step: step.to_string(),
            expected,
            outcome: "unexpected",
            detail,
        });
    }

    fn expect_ok<T>(
        &mut self,
        step: &str,
        result: EngineResult<T>,
        render: impl FnOnce(&T) -> String,
    ) {
        match result {
            Ok(value) => self.ok(step, render(&value)),
            Err(err) => self.unexpected(step, "ok", format!("unexpected_error={err:?}")),
        }
    }

    fn expect_err<T>(&mut self, step: &str, result: EngineResult<T>, expected: EngineError) {
        match result {
            Err(err) if err == expected => self.rejected(step, format!("{err:?}")),
            Err(err) => self.unexpected(
                step,
                "rejected",
                format!("unexpected_error={err:?} expected={expected:?}"),
            ),
            Ok(_) => self.unexpected(
                step,
                "rejected",
                format!("unexpected_ok expected={expected:?}"),
            ),
        }
    }

    fn finish(self, scenario: &str, title: &str) -> ScenarioResult {
        let all_expected = self.steps.iter().all(|step| step.outcome == step.expected);
        ScenarioResult {
            scenario: scenario.to_string(),
            title: title.to_string(),
            all_expected,
            steps: self.steps,
        }
    }
}

fn require_ok<T>(
    rec: &mut Recorder,
    step: &str,
    result: EngineResult<T>,
    render: impl FnOnce(&T) -> String,
) -> Option<T> {
    match result {
        Ok(value) => {
            rec.ok(step, render(&value));
            Some(value)
        }
        Err(err) => {
            rec.unexpected(step, "ok", format!("unexpected_error={err:?}"));
            None
        }
    }
}

fn run_origin_isolation() -> ScenarioResult {
    let scenario = "origin-isolation";
    let title = TITLE_ORIGIN_ISOLATION;
    let mut rec = Recorder::new();
    let mut iso = OriginIsolation::new();

    let Some(binding) = require_ok(
        &mut rec,
        "bind_origin",
        SiteBinding::new("tenant-a", "site-1", "https://app.example", 1),
        |binding| {
            format!(
                "tenant={} site={} origin={} generation={}",
                binding.tenant(),
                binding.site(),
                binding.origin(),
                binding.generation()
            )
        },
    ) else {
        return rec.finish(scenario, title);
    };

    rec.expect_ok(
        "store_response",
        iso.store(ResponseEnvelope {
            binding: binding.clone(),
            label: "main".to_string(),
            body: "page-a".to_string(),
        }),
        |_| "stored label=main body=page-a".to_string(),
    );

    rec.expect_ok(
        "read_same_origin",
        iso.read(&binding, &binding, "main"),
        |body| (*body).to_string(),
    );

    rec.expect_err(
        "store_duplicate_label",
        iso.store(ResponseEnvelope {
            binding: binding.clone(),
            label: "main".to_string(),
            body: "page-b".to_string(),
        }),
        EngineError::Conflict,
    );

    match SiteBinding::new("tenant-a", "site-1", "https://evil.example", 1) {
        Ok(caller) => rec.expect_err(
            "read_cross_origin",
            iso.read(&binding, &caller, "main"),
            EngineError::Unauthorized,
        ),
        Err(err) => rec.unexpected(
            "read_cross_origin",
            "rejected",
            format!("caller_build_error={err:?}"),
        ),
    }

    match SiteBinding::new("tenant-a", "site-1", "https://app.example", 2) {
        Ok(caller) => rec.expect_err(
            "read_stale_generation",
            iso.read(&binding, &caller, "main"),
            EngineError::StaleLease,
        ),
        Err(err) => rec.unexpected(
            "read_stale_generation",
            "rejected",
            format!("caller_build_error={err:?}"),
        ),
    }

    rec.expect_ok("drop_partition", iso.drop_partition(&binding), |removed| {
        format!("removed={removed}")
    });

    rec.expect_err(
        "read_after_drop",
        iso.read(&binding, &binding, "main"),
        EngineError::InvalidPrecondition,
    );

    rec.finish(scenario, title)
}

fn run_ssrf_guard() -> ScenarioResult {
    let scenario = "ssrf-guard";
    let title = TITLE_SSRF_GUARD;
    let mut rec = Recorder::new();

    let Some(policy) = require_ok(
        &mut rec,
        "build_policy",
        UrlPolicy::new(&["https://app.example"]),
        |_| "allowlist=https://app.example".to_string(),
    ) else {
        return rec.finish(scenario, title);
    };

    rec.expect_ok(
        "allow_public_target",
        policy.check_url("https://app.example/data", &["93.184.216.34"]),
        |_| "allowed=https://app.example/data resolved=93.184.216.34".to_string(),
    );

    rec.expect_err(
        "reject_loopback_ip",
        policy.check_url("https://app.example/data", &["127.0.0.1"]),
        EngineError::Unauthorized,
    );

    rec.expect_err(
        "reject_userinfo_url",
        policy.check_url("https://user@app.example/", &["93.184.216.34"]),
        EngineError::Unauthorized,
    );

    rec.expect_err(
        "reject_metadata_ip",
        policy.check_url("https://app.example/data", &["169.254.169.254"]),
        EngineError::Unauthorized,
    );

    rec.expect_err(
        "reject_obfuscated_ip",
        policy.check_url("https://app.example/data", &["2130706433"]),
        EngineError::Unauthorized,
    );

    rec.expect_err(
        "reject_scheme_downgrade",
        policy.check_url("http://app.example/", &["93.184.216.34"]),
        EngineError::Unauthorized,
    );

    let public_ips: &[&str] = &["93.184.216.34"];
    let loopback_ips: &[&str] = &["127.0.0.1"];
    let chain = [
        ResolvedTarget {
            url: "https://app.example/data",
            resolved_ips: public_ips,
        },
        ResolvedTarget {
            url: "https://app.example/",
            resolved_ips: loopback_ips,
        },
    ];
    rec.expect_err(
        "reject_redirect_bad_hop",
        policy.check_redirect_chain(&chain),
        EngineError::Unauthorized,
    );

    rec.finish(scenario, title)
}

fn run_credential_broker() -> ScenarioResult {
    let scenario = "credential-broker";
    let title = TITLE_CREDENTIAL_BROKER;
    let mut rec = Recorder::new();
    let mut broker = CredentialBroker::new();

    let Some(handle0) = require_ok(
        &mut rec,
        "issue_handle",
        broker.issue(
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-1",
            5,
        ),
        |handle| format!("id={} expires_tick={}", handle.id(), handle.expires_tick()),
    ) else {
        return rec.finish(scenario, title);
    };

    rec.expect_ok(
        "use_handle",
        broker.use_handle(
            &handle0,
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-1",
        ),
        |_| format!("used id={}", handle0.id()),
    );

    rec.expect_err(
        "reject_replay",
        broker.use_handle(
            &handle0,
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-1",
        ),
        EngineError::Conflict,
    );

    let Some(handle1) = require_ok(
        &mut rec,
        "issue_short_lived",
        broker.issue(
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-2",
            2,
        ),
        |handle| format!("id={} expires_tick={}", handle.id(), handle.expires_tick()),
    ) else {
        return rec.finish(scenario, title);
    };

    rec.expect_ok("advance_to_expiry", broker.advance_to(7), |_| {
        format!("now_tick={}", broker.now_tick())
    });

    rec.expect_err(
        "reject_expired",
        broker.use_handle(
            &handle1,
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-2",
        ),
        EngineError::Expired,
    );

    let Some(handle2) = require_ok(
        &mut rec,
        "issue_second_handle",
        broker.issue(
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-3",
            10,
        ),
        |handle| format!("id={} expires_tick={}", handle.id(), handle.expires_tick()),
    ) else {
        return rec.finish(scenario, title);
    };

    rec.expect_err(
        "reject_cross_tenant",
        broker.use_handle(
            &handle2,
            "tenant-b",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-3",
        ),
        EngineError::Unauthorized,
    );

    rec.expect_ok("revoke_handle", broker.revoke(&handle2), |_| {
        format!("revoked id={}", handle2.id())
    });

    rec.expect_err(
        "reject_revoked",
        broker.use_handle(
            &handle2,
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-3",
        ),
        EngineError::Unauthorized,
    );

    broker.inject_failure();
    rec.ok("inject_broker_failure", "broker_broken=true".to_string());

    let Some(handle3) = require_ok(
        &mut rec,
        "issue_after_failure",
        broker.issue(
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-4",
            10,
        ),
        |handle| format!("id={} expires_tick={}", handle.id(), handle.expires_tick()),
    ) else {
        return rec.finish(scenario, title);
    };

    rec.expect_err(
        "reject_after_failure",
        broker.use_handle(
            &handle3,
            "tenant-a",
            "agent-A",
            "https://app.example",
            "fill",
            "digest-4",
        ),
        EngineError::Unauthorized,
    );

    rec.finish(scenario, title)
}

fn record_admission(
    rec: &mut Recorder,
    step: &str,
    budget: &ResourceBudget,
    usage: &ProcessTreeUsage,
    expect_admitted: bool,
    reason: &str,
) {
    match admit(budget, usage) {
        Ok(AdmissionDecision::Admitted) if expect_admitted => {
            rec.ok(step, "decision=Admitted admitted=true".to_string());
        }
        Ok(AdmissionDecision::Rejected) if !expect_admitted => {
            rec.rejected(step, format!("decision=Rejected reason={reason}"));
        }
        Ok(decision) => rec.unexpected(
            step,
            if expect_admitted { "ok" } else { "rejected" },
            format!("decision={decision:?} reason={reason}"),
        ),
        Err(err) => rec.unexpected(
            step,
            if expect_admitted { "ok" } else { "rejected" },
            format!("unexpected_error={err:?} reason={reason}"),
        ),
    }
}

fn run_resource_limits() -> ScenarioResult {
    let scenario = "resource-limits";
    let title = TITLE_RESOURCE_LIMITS;
    let mut rec = Recorder::new();
    let budget = ResourceBudget {
        max_memory_bytes: 1000,
        max_pids: 10,
        max_cpu_seconds: 60,
    };

    rec.expect_err(
        "reject_zero_budget",
        ResourceBudget {
            max_memory_bytes: 0,
            max_pids: 10,
            max_cpu_seconds: 60,
        }
        .validate(),
        EngineError::InvalidPrecondition,
    );

    record_admission(
        &mut rec,
        "admit_exact_limit",
        &budget,
        &ProcessTreeUsage {
            rss_bytes: 1000,
            pss_bytes: 1000,
            cgroup_current_bytes: 1000,
            pids: 10,
            cpu_seconds: 60,
        },
        true,
        "exact_limit",
    );

    record_admission(
        &mut rec,
        "reject_over_memory",
        &budget,
        &ProcessTreeUsage {
            rss_bytes: 1001,
            pss_bytes: 1001,
            cgroup_current_bytes: 1001,
            pids: 2,
            cpu_seconds: 1,
        },
        false,
        "memory over limit",
    );

    record_admission(
        &mut rec,
        "reject_over_pids",
        &budget,
        &ProcessTreeUsage {
            rss_bytes: 500,
            pss_bytes: 500,
            cgroup_current_bytes: 500,
            pids: 11,
            cpu_seconds: 1,
        },
        false,
        "pids over limit",
    );

    record_admission(
        &mut rec,
        "reject_over_cpu",
        &budget,
        &ProcessTreeUsage {
            rss_bytes: 500,
            pss_bytes: 500,
            cgroup_current_bytes: 500,
            pids: 2,
            cpu_seconds: 61,
        },
        false,
        "cpu over limit",
    );

    record_admission(
        &mut rec,
        "reject_divergent_memory",
        &budget,
        &ProcessTreeUsage {
            rss_bytes: 500,
            pss_bytes: 500,
            cgroup_current_bytes: 400,
            pids: 2,
            cpu_seconds: 5,
        },
        false,
        "divergent memory signals",
    );

    record_admission(
        &mut rec,
        "reject_missing_cgroup_signal",
        &budget,
        &ProcessTreeUsage {
            rss_bytes: 500,
            pss_bytes: 500,
            cgroup_current_bytes: 0,
            pids: 2,
            cpu_seconds: 5,
        },
        false,
        "divergent memory signals cgroup_zero",
    );

    record_admission(
        &mut rec,
        "admit_within_limits",
        &budget,
        &ProcessTreeUsage {
            rss_bytes: 500,
            pss_bytes: 500,
            cgroup_current_bytes: 500,
            pids: 2,
            cpu_seconds: 5,
        },
        true,
        "within_limits",
    );

    rec.finish(scenario, title)
}

fn record_retry_safe(
    rec: &mut Recorder,
    step: &str,
    result: EngineResult<bool>,
    expected: bool,
    note: &str,
) {
    match result {
        Ok(value) if value == expected => rec.ok(step, format!("retry_safe={value} note={note}")),
        Ok(value) => rec.unexpected(
            step,
            "ok",
            format!("retry_safe={value} expected={expected} note={note}"),
        ),
        Err(err) => rec.unexpected(step, "ok", format!("unexpected_error={err:?} note={note}")),
    }
}

fn run_network_broker() -> ScenarioResult {
    let scenario = "network-broker";
    let title = TITLE_NETWORK_BROKER;
    let mut rec = Recorder::new();
    let mut broker = EgressBroker::new();

    rec.expect_ok(
        "grant_task",
        broker.grant_task("task-1", "https://app.example"),
        |_| "task_id=task-1 origin=https://app.example".to_string(),
    );

    rec.expect_err(
        "reject_missing_target_grant",
        broker.check_egress("task-1", "https://app.example", "digest-1"),
        EngineError::Unauthorized,
    );

    rec.expect_ok(
        "grant_target",
        broker.grant_target("https://app.example", "digest-1"),
        |_| "origin=https://app.example target_digest=digest-1".to_string(),
    );

    rec.expect_ok(
        "check_egress",
        broker.check_egress("task-1", "https://app.example", "digest-1"),
        |_| "dual_gate=allowed task-1 https://app.example digest-1".to_string(),
    );

    rec.expect_ok(
        "record_intent",
        broker.record_intent("eff-1", "task-1"),
        |_| "effect=eff-1 task=task-1 state=Intent".to_string(),
    );

    rec.expect_err(
        "reject_duplicate_intent",
        broker.record_intent("eff-1", "task-1"),
        EngineError::Conflict,
    );

    rec.expect_ok(
        "dispatch",
        broker.dispatch("eff-1", "task-1", "https://app.example", "digest-1"),
        |_| "effect=eff-1 state=Dispatched no_bytes_sent".to_string(),
    );

    record_retry_safe(
        &mut rec,
        "retry_safe_dispatched",
        broker.retry_safe("eff-1"),
        false,
        "state=Dispatched",
    );

    rec.expect_ok("mark_uncertain", broker.mark_uncertain("eff-1"), |_| {
        "effect=eff-1 state=Uncertain".to_string()
    });

    record_retry_safe(
        &mut rec,
        "uncertain_never_retry_safe",
        broker.retry_safe("eff-1"),
        false,
        "state=Uncertain never_auto_retry",
    );

    rec.expect_ok("reconcile", broker.reconcile("eff-1"), |_| {
        "effect=eff-1 state=Reconciled".to_string()
    });

    match (broker.retry_safe("eff-1"), broker.state("eff-1")) {
        (Ok(false), Ok(EffectState::Reconciled)) => rec.ok(
            "reconciled_not_retry_safe",
            "retry_safe=false state=Reconciled".to_string(),
        ),
        (safe, state) => rec.unexpected(
            "reconciled_not_retry_safe",
            "ok",
            format!("retry_safe={safe:?} state={state:?}"),
        ),
    }

    match broker.record_intent("eff-2", "task-1") {
        Ok(()) => rec.expect_err(
            "reject_redirect_without_grant",
            broker.dispatch("eff-2", "task-1", "https://app.example", "digest-2"),
            EngineError::Unauthorized,
        ),
        Err(err) => rec.unexpected(
            "reject_redirect_without_grant",
            "rejected",
            format!("setup_record_intent_error={err:?}"),
        ),
    }

    rec.expect_err(
        "reject_dispatch_without_intent",
        broker.dispatch("eff-missing", "task-1", "https://app.example", "digest-1"),
        EngineError::InvalidPrecondition,
    );

    rec.finish(scenario, title)
}

fn all_true_snapshot() -> CapabilitySnapshot {
    CapabilitySnapshot {
        non_root: true,
        user_namespace: true,
        mount_namespace: true,
        net_namespace: true,
        cgroup_v2: true,
        seccomp: true,
        capability_drop: true,
        read_only_fs: true,
        process_tree_reaping: true,
    }
}

fn record_sandbox_rejection(
    rec: &mut Recorder,
    step: &str,
    snapshot: &CapabilitySnapshot,
    field: &'static str,
) {
    let missing = missing_signals(snapshot);
    let complete = signals_complete(snapshot);
    match sandbox_admit(snapshot) {
        Err(EngineError::UnsupportedFeature)
            if !complete && missing.len() == 1 && missing[0] == field =>
        {
            rec.rejected(
                step,
                format!("error=UnsupportedFeature missing={missing:?} field={field}"),
            );
        }
        other => rec.unexpected(
            step,
            "rejected",
            format!(
                "actual={other:?} signals_complete={complete} missing={missing:?} field={field}"
            ),
        ),
    }
}

fn run_sandbox_admission() -> ScenarioResult {
    let scenario = "sandbox-admission";
    let title = TITLE_SANDBOX_ADMISSION;
    let mut rec = Recorder::new();
    let snapshot = all_true_snapshot();

    match sandbox_admit(&snapshot) {
        Ok(()) => rec.ok(
            "all_signals_admit",
            "admit=Ok signals_complete_not_acceptance".to_string(),
        ),
        Err(err) => rec.unexpected(
            "all_signals_admit",
            "ok",
            format!("unexpected_error={err:?}"),
        ),
    }

    let missing = missing_signals(&snapshot);
    let complete = signals_complete(&snapshot);
    if complete && missing.is_empty() {
        rec.ok(
            "all_signals_complete",
            format!("signals_complete={complete} missing={missing:?}"),
        );
    } else {
        rec.unexpected(
            "all_signals_complete",
            "ok",
            format!("signals_complete={complete} missing={missing:?}"),
        );
    }

    record_sandbox_rejection(
        &mut rec,
        "reject_missing_userns",
        &CapabilitySnapshot {
            user_namespace: false,
            ..all_true_snapshot()
        },
        "user_namespace",
    );
    record_sandbox_rejection(
        &mut rec,
        "reject_missing_cgroup",
        &CapabilitySnapshot {
            cgroup_v2: false,
            ..all_true_snapshot()
        },
        "cgroup_v2",
    );
    record_sandbox_rejection(
        &mut rec,
        "reject_missing_seccomp",
        &CapabilitySnapshot {
            seccomp: false,
            ..all_true_snapshot()
        },
        "seccomp",
    );
    record_sandbox_rejection(
        &mut rec,
        "reject_missing_capability_drop",
        &CapabilitySnapshot {
            capability_drop: false,
            ..all_true_snapshot()
        },
        "capability_drop",
    );
    record_sandbox_rejection(
        &mut rec,
        "reject_missing_readonly_fs",
        &CapabilitySnapshot {
            read_only_fs: false,
            ..all_true_snapshot()
        },
        "read_only_fs",
    );
    record_sandbox_rejection(
        &mut rec,
        "reject_missing_reaping",
        &CapabilitySnapshot {
            process_tree_reaping: false,
            ..all_true_snapshot()
        },
        "process_tree_reaping",
    );
    record_sandbox_rejection(
        &mut rec,
        "reject_non_root_false",
        &CapabilitySnapshot {
            non_root: false,
            ..all_true_snapshot()
        },
        "non_root",
    );

    rec.finish(scenario, title)
}

fn run_handoff() -> ScenarioResult {
    let scenario = "handoff";
    let title = TITLE_HANDOFF;
    let mut rec = Recorder::new();

    let Some(mut session) = require_ok(
        &mut rec,
        "create_session",
        HandoffSession::new("task-1"),
        |session| format!("task_id={} epoch={}", session.task_id(), session.epoch()),
    ) else {
        return rec.finish(scenario, title);
    };

    rec.expect_ok("agent_step", session.agent_step(1, "open"), |_| {
        "agent step accepted at epoch=1".to_string()
    });

    rec.expect_ok(
        "handoff_to_user",
        session.handoff_to_user(1, "need human"),
        |epoch| format!("epoch={epoch} owner=User reason=need human"),
    );

    rec.expect_err(
        "reject_agent_step_while_user",
        session.agent_step(2, "blocked"),
        EngineError::Unauthorized,
    );

    rec.expect_err(
        "reject_stale_epoch",
        session.agent_step(1, "stale"),
        EngineError::StaleLease,
    );

    rec.expect_ok("user_release", session.user_release(), |epoch| {
        format!("epoch={epoch} owner=Agent")
    });

    rec.expect_ok(
        "agent_step_after_release",
        session.agent_step(3, "continue"),
        |_| "agent step accepted at epoch=3".to_string(),
    );

    rec.expect_ok("finish_session", session.finish(), |_| {
        "finished=true".to_string()
    });

    rec.expect_err(
        "reject_after_finish",
        session.agent_step(3, "late"),
        EngineError::InvalidTransition,
    );

    rec.finish(scenario, title)
}

fn run_page_ownership() -> ScenarioResult {
    let scenario = "page-ownership";
    let title = TITLE_PAGE_OWNERSHIP;
    let mut rec = Recorder::new();
    let mut registry = SpaceRegistry::new();

    rec.expect_ok(
        "open_space",
        registry.open_space("space-1", "agent-A"),
        |_| "space_id=space-1 agent=agent-A".to_string(),
    );

    let agent_page = require_ok(
        &mut rec,
        "register_agent_page",
        registry.register_page("space-1", "page-a", PageOrigin::AgentOpened),
        |handle| {
            format!(
                "page={} owner={:?} protected={} epoch={}",
                handle.page_id(),
                handle.owner(),
                handle.is_protected(),
                handle.epoch()
            )
        },
    );
    if agent_page.is_none() {
        return rec.finish(scenario, title);
    }

    let user_page = require_ok(
        &mut rec,
        "register_user_page",
        registry.register_page("space-1", "page-u", PageOrigin::UserOpened),
        |handle| {
            format!(
                "page={} owner={:?} protected={} epoch={}",
                handle.page_id(),
                handle.owner(),
                handle.is_protected(),
                handle.epoch()
            )
        },
    );
    if user_page.is_none() {
        return rec.finish(scenario, title);
    }

    rec.expect_err(
        "reject_duplicate_page",
        registry.register_page("space-1", "page-a", PageOrigin::AgentOpened),
        EngineError::Conflict,
    );

    rec.expect_err(
        "reject_agent_close_user_page",
        registry.agent_close_page("space-1", "page-u", "agent-A", 1),
        EngineError::Unauthorized,
    );

    rec.expect_ok(
        "release_to_user",
        registry.release_to_user("space-1", "page-a", "agent-A", 1),
        |handle| {
            format!(
                "page={} owner={:?} protected={} epoch={}",
                handle.page_id(),
                handle.owner(),
                handle.is_protected(),
                handle.epoch()
            )
        },
    );

    rec.expect_err(
        "reject_agent_close_protected",
        registry.agent_close_page("space-1", "page-a", "agent-A", 2),
        EngineError::Unauthorized,
    );

    rec.expect_ok(
        "user_close_page",
        registry.user_close_page("space-1", "page-a", 2),
        |_| "closed page-a by user at epoch=2".to_string(),
    );

    rec.finish(scenario, title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn result_for(id: &str) -> ScenarioResult {
        run_scenario(id).unwrap_or_else(|| panic!("scenario {id} must exist"))
    }

    fn step<'a>(result: &'a ScenarioResult, name: &str) -> &'a ScenarioStep {
        result
            .steps
            .iter()
            .find(|step| step.step == name)
            .unwrap_or_else(|| panic!("scenario {} missing step {name}", result.scenario))
    }

    #[test]
    fn unit_scenario_ids_are_fixed_and_unique() {
        assert_eq!(
            scenario_ids(),
            &[
                "origin-isolation",
                "ssrf-guard",
                "credential-broker",
                "resource-limits",
                "network-broker",
                "sandbox-admission",
                "handoff",
                "page-ownership",
            ]
        );
        let unique: BTreeSet<&str> = scenario_ids().iter().copied().collect();
        assert_eq!(unique.len(), scenario_ids().len());
        assert_eq!(scenario_ids().len(), 8);
        for id in scenario_ids() {
            let title = scenario_title(id).unwrap_or_else(|| panic!("missing title for {id}"));
            assert!(!title.is_empty(), "empty title for {id}");
            assert!(
                title.contains("（"),
                "title should be Chinese-tagged: {title}"
            );
        }
    }

    #[test]
    fn unit_scenario_titles_are_complete() {
        assert_eq!(
            scenario_title("origin-isolation"),
            Some(TITLE_ORIGIN_ISOLATION)
        );
        assert_eq!(scenario_title("ssrf-guard"), Some(TITLE_SSRF_GUARD));
        assert_eq!(
            scenario_title("credential-broker"),
            Some(TITLE_CREDENTIAL_BROKER)
        );
        assert_eq!(
            scenario_title("resource-limits"),
            Some(TITLE_RESOURCE_LIMITS)
        );
        assert_eq!(scenario_title("network-broker"), Some(TITLE_NETWORK_BROKER));
        assert_eq!(
            scenario_title("sandbox-admission"),
            Some(TITLE_SANDBOX_ADMISSION)
        );
        assert_eq!(scenario_title("handoff"), Some(TITLE_HANDOFF));
        assert_eq!(scenario_title("page-ownership"), Some(TITLE_PAGE_OWNERSHIP));
        assert_eq!(scenario_title(""), None);
        assert_eq!(scenario_title("nope"), None);
        assert_eq!(scenario_title("Origin-Isolation"), None);
    }

    #[test]
    fn unit_unknown_scenario_is_none() {
        for id in [
            "",
            "nope",
            "origin_isolation",
            "ORIGIN-ISOLATION",
            " page-ownership",
            "page-ownership ",
            "handoff ",
        ] {
            assert!(run_scenario(id).is_none(), "id {id:?} must be unknown");
            assert!(scenario_title(id).is_none(), "id {id:?} must have no title");
        }
    }

    #[test]
    fn unit_every_scenario_has_steps_and_all_expected() {
        for id in scenario_ids() {
            let result = result_for(id);
            assert_eq!(result.scenario, *id);
            assert_eq!(result.title, scenario_title(id).unwrap());
            assert!(result.all_expected, "scenario {id} has unexpected steps");
            assert!(result.steps.len() >= 6, "scenario {id} has too few steps");
            let mut names = BTreeSet::new();
            for step in &result.steps {
                assert!(!step.step.is_empty(), "empty step name in {id}");
                assert!(
                    !step.detail.is_empty(),
                    "empty detail in {id}/{}",
                    step.step
                );
                assert!(
                    matches!(step.expected, "ok" | "rejected"),
                    "bad expected {} in {id}/{}",
                    step.expected,
                    step.step
                );
                assert!(
                    matches!(step.outcome, "ok" | "rejected"),
                    "bad outcome {} in {id}/{}",
                    step.outcome,
                    step.step
                );
                assert_eq!(
                    step.outcome, step.expected,
                    "mismatch in {id}/{}",
                    step.step
                );
                assert!(names.insert(step.step.as_str()), "duplicate step in {id}");
            }
        }
    }

    #[test]
    fn unit_origin_isolation_rejections() {
        let result = result_for("origin-isolation");
        assert_eq!(step(&result, "bind_origin").outcome, "ok");
        assert_eq!(step(&result, "store_response").outcome, "ok");
        assert_eq!(step(&result, "read_same_origin").detail, "page-a");
        assert_eq!(step(&result, "store_duplicate_label").outcome, "rejected");
        assert!(step(&result, "store_duplicate_label")
            .detail
            .contains("Conflict"));
        assert!(step(&result, "read_cross_origin")
            .detail
            .contains("Unauthorized"));
        assert!(step(&result, "read_stale_generation")
            .detail
            .contains("StaleLease"));
        assert!(step(&result, "drop_partition").detail.contains('1'));
        assert!(step(&result, "read_after_drop")
            .detail
            .contains("InvalidPrecondition"));
    }

    #[test]
    fn unit_ssrf_guard_rejections() {
        let result = result_for("ssrf-guard");
        assert_eq!(step(&result, "build_policy").outcome, "ok");
        assert_eq!(step(&result, "allow_public_target").outcome, "ok");
        for name in [
            "reject_loopback_ip",
            "reject_userinfo_url",
            "reject_metadata_ip",
            "reject_obfuscated_ip",
            "reject_scheme_downgrade",
            "reject_redirect_bad_hop",
        ] {
            let entry = step(&result, name);
            assert_eq!(entry.outcome, "rejected", "{name}");
            assert!(
                entry.detail.contains("Unauthorized"),
                "{name}: {}",
                entry.detail
            );
        }
    }

    #[test]
    fn unit_credential_broker_rejections() {
        let result = result_for("credential-broker");
        let issued = step(&result, "issue_handle");
        assert!(issued.detail.contains("cred-0"));
        assert!(issued.detail.contains("expires_tick=5"));
        assert_eq!(step(&result, "use_handle").outcome, "ok");
        assert!(step(&result, "reject_replay").detail.contains("Conflict"));
        assert!(step(&result, "issue_short_lived").detail.contains("cred-1"));
        assert_eq!(step(&result, "advance_to_expiry").outcome, "ok");
        assert!(step(&result, "reject_expired").detail.contains("Expired"));
        assert!(step(&result, "issue_second_handle")
            .detail
            .contains("cred-2"));
        assert!(step(&result, "reject_cross_tenant")
            .detail
            .contains("Unauthorized"));
        assert_eq!(step(&result, "revoke_handle").outcome, "ok");
        assert!(step(&result, "reject_revoked")
            .detail
            .contains("Unauthorized"));
        assert_eq!(step(&result, "inject_broker_failure").outcome, "ok");
        assert!(step(&result, "issue_after_failure")
            .detail
            .contains("cred-3"));
        assert!(step(&result, "reject_after_failure")
            .detail
            .contains("Unauthorized"));
    }

    #[test]
    fn unit_resource_limits_decisions() {
        let result = result_for("resource-limits");
        assert!(step(&result, "reject_zero_budget")
            .detail
            .contains("InvalidPrecondition"));
        let exact = step(&result, "admit_exact_limit");
        assert_eq!(exact.outcome, "ok");
        assert!(exact.detail.contains("admitted"));
        let over_memory = step(&result, "reject_over_memory");
        assert_eq!(over_memory.outcome, "rejected");
        assert!(over_memory.detail.contains("Rejected"));
        assert!(over_memory.detail.contains("over limit"));
        for name in [
            "reject_over_pids",
            "reject_over_cpu",
            "reject_divergent_memory",
            "reject_missing_cgroup_signal",
        ] {
            let entry = step(&result, name);
            assert_eq!(entry.outcome, "rejected", "{name}");
            assert!(entry.detail.contains("Rejected"), "{name}");
        }
        assert_eq!(step(&result, "admit_within_limits").outcome, "ok");
    }

    #[test]
    fn unit_network_broker_retry_safety() {
        let result = result_for("network-broker");
        assert!(step(&result, "reject_missing_target_grant")
            .detail
            .contains("Unauthorized"));
        assert!(step(&result, "reject_duplicate_intent")
            .detail
            .contains("Conflict"));
        assert!(step(&result, "retry_safe_dispatched")
            .detail
            .contains("false"));
        assert!(step(&result, "uncertain_never_retry_safe")
            .detail
            .contains("false"));
        let reconciled = step(&result, "reconciled_not_retry_safe");
        assert_eq!(reconciled.outcome, "ok");
        assert!(reconciled.detail.contains("false"));
        assert!(reconciled.detail.contains("Reconciled"));
        assert!(step(&result, "reject_redirect_without_grant")
            .detail
            .contains("Unauthorized"));
        assert!(step(&result, "reject_dispatch_without_intent")
            .detail
            .contains("InvalidPrecondition"));
    }

    #[test]
    fn unit_sandbox_admission_rejections() {
        let result = result_for("sandbox-admission");
        let admit_step = step(&result, "all_signals_admit");
        assert_eq!(admit_step.outcome, "ok");
        assert!(admit_step
            .detail
            .contains("signals_complete_not_acceptance"));
        assert!(!admit_step.detail.contains("已验收"));
        assert_eq!(step(&result, "all_signals_complete").outcome, "ok");
        for (name, field) in [
            ("reject_missing_userns", "user_namespace"),
            ("reject_missing_cgroup", "cgroup_v2"),
            ("reject_missing_seccomp", "seccomp"),
            ("reject_missing_capability_drop", "capability_drop"),
            ("reject_missing_readonly_fs", "read_only_fs"),
            ("reject_missing_reaping", "process_tree_reaping"),
            ("reject_non_root_false", "non_root"),
        ] {
            let entry = step(&result, name);
            assert_eq!(entry.outcome, "rejected", "{name}");
            assert!(entry.detail.contains("UnsupportedFeature"), "{name}");
            assert!(entry.detail.contains(field), "{name}");
        }
    }

    #[test]
    fn unit_handoff_fencing_and_terminal() {
        let result = result_for("handoff");
        assert!(step(&result, "create_session").detail.contains("epoch=1"));
        assert_eq!(step(&result, "agent_step").outcome, "ok");
        assert!(step(&result, "handoff_to_user").detail.contains("epoch=2"));
        assert!(step(&result, "reject_agent_step_while_user")
            .detail
            .contains("Unauthorized"));
        assert!(step(&result, "reject_stale_epoch")
            .detail
            .contains("StaleLease"));
        assert!(step(&result, "user_release").detail.contains("epoch=3"));
        assert_eq!(step(&result, "agent_step_after_release").outcome, "ok");
        assert_eq!(step(&result, "finish_session").outcome, "ok");
        assert!(step(&result, "reject_after_finish")
            .detail
            .contains("InvalidTransition"));
    }

    #[test]
    fn unit_page_ownership_protection() {
        let result = result_for("page-ownership");
        assert_eq!(step(&result, "open_space").outcome, "ok");
        assert!(step(&result, "register_agent_page")
            .detail
            .contains("protected=false"));
        assert!(step(&result, "register_user_page")
            .detail
            .contains("protected=true"));
        assert!(step(&result, "reject_duplicate_page")
            .detail
            .contains("Conflict"));
        assert!(step(&result, "reject_agent_close_user_page")
            .detail
            .contains("Unauthorized"));
        assert!(step(&result, "release_to_user").detail.contains("epoch=2"));
        assert!(step(&result, "reject_agent_close_protected")
            .detail
            .contains("Unauthorized"));
        assert_eq!(step(&result, "user_close_page").outcome, "ok");
    }
}
