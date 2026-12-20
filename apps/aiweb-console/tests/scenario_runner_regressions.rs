//! P6-01 场景运行器回归测试边界声明：
//! 受控进程内夹具（controlled in-process fixture）编排检查；**不是**浏览器 / 无头浏览器 /
//! 沙箱 / 安全 / 网络验收证据，不发起任何请求，不读写文件系统，不使用时钟 / 线程 / 随机数。
//!
//! Boundary: controlled in-process fixture sequencing checks only; NOT browser /
//! headless browser / sandbox / security / network acceptance evidence.

#[path = "../src/scenarios.rs"]
mod scenarios;

use std::collections::BTreeSet;

const EXPECTED_IDS: [&str; 8] = [
    "origin-isolation",
    "ssrf-guard",
    "credential-broker",
    "resource-limits",
    "network-broker",
    "sandbox-admission",
    "handoff",
    "page-ownership",
];

fn run(id: &str) -> scenarios::ScenarioResult {
    scenarios::run_scenario(id).unwrap_or_else(|| panic!("scenario {id} must exist"))
}

fn step<'a>(result: &'a scenarios::ScenarioResult, name: &str) -> &'a scenarios::ScenarioStep {
    result
        .steps
        .iter()
        .find(|step| step.step == name)
        .unwrap_or_else(|| panic!("scenario {} missing step {name}", result.scenario))
}

fn assert_ok<'a>(result: &'a scenarios::ScenarioResult, name: &str) -> &'a scenarios::ScenarioStep {
    let entry = step(result, name);
    assert_eq!(entry.expected, "ok", "{name} expected");
    assert_eq!(entry.outcome, "ok", "{name} outcome: {}", entry.detail);
    assert!(!entry.detail.is_empty(), "{name} detail must not be empty");
    entry
}

fn assert_rejected<'a>(
    result: &'a scenarios::ScenarioResult,
    name: &str,
    needle: &str,
) -> &'a scenarios::ScenarioStep {
    let entry = step(result, name);
    assert_eq!(entry.expected, "rejected", "{name} expected");
    assert_eq!(
        entry.outcome, "rejected",
        "{name} outcome: {}",
        entry.detail
    );
    assert!(
        entry.detail.contains(needle),
        "{name} detail {:?} must contain {needle:?}",
        entry.detail
    );
    entry
}

#[test]
fn red_p6_01_scenario_ids_deterministic() {
    assert_eq!(scenarios::scenario_ids(), &EXPECTED_IDS);
    assert_eq!(scenarios::scenario_ids(), scenarios::scenario_ids());
    let unique: BTreeSet<&str> = scenarios::scenario_ids().iter().copied().collect();
    assert_eq!(unique.len(), 8, "scenario ids must be unique");
    for id in EXPECTED_IDS {
        let title = scenarios::scenario_title(id)
            .unwrap_or_else(|| panic!("missing title for scenario {id}"));
        assert!(!title.is_empty(), "empty title for {id}");
        assert!(
            title.contains('（'),
            "title should carry phase tag: {title}"
        );
    }
    assert_eq!(scenarios::scenario_title(""), None);
    assert_eq!(scenarios::scenario_title("unknown"), None);
    assert_eq!(scenarios::scenario_title("Handoff"), None);
    for id in EXPECTED_IDS {
        let first = run(id);
        let second = run(id);
        assert_eq!(first.scenario, second.scenario);
        assert_eq!(first.title, second.title);
        assert_eq!(first.all_expected, second.all_expected);
        let first_steps: Vec<(&str, &str, &str, &str)> = first
            .steps
            .iter()
            .map(|step| {
                (
                    step.step.as_str(),
                    step.expected,
                    step.outcome,
                    step.detail.as_str(),
                )
            })
            .collect();
        let second_steps: Vec<(&str, &str, &str, &str)> = second
            .steps
            .iter()
            .map(|step| {
                (
                    step.step.as_str(),
                    step.expected,
                    step.outcome,
                    step.detail.as_str(),
                )
            })
            .collect();
        assert_eq!(
            first_steps, second_steps,
            "scenario {id} must be deterministic"
        );
    }
}

#[test]
fn red_p6_01_unknown_scenario_rejected() {
    for id in [
        "",
        "nope",
        "origin_isolation",
        "ORIGIN-ISOLATION",
        "Origin-Isolation",
        "Handoff",
        " handoff",
        "page-ownership ",
    ] {
        assert!(
            scenarios::run_scenario(id).is_none(),
            "unknown scenario {id:?} must return None"
        );
        assert!(
            scenarios::scenario_title(id).is_none(),
            "unknown scenario {id:?} must have no title"
        );
    }
}

#[test]
fn red_p6_01_every_scenario_all_expected() {
    assert_eq!(scenarios::scenario_ids(), &EXPECTED_IDS);
    for id in EXPECTED_IDS {
        let result = run(id);
        assert_eq!(result.scenario, id);
        assert_eq!(
            result.title,
            scenarios::scenario_title(id).expect("title must exist")
        );
        assert!(result.all_expected, "scenario {id} must have all expected");
        assert!(result.steps.len() >= 6, "scenario {id} needs >= 6 steps");
        let mut names = BTreeSet::new();
        for entry in &result.steps {
            assert!(!entry.step.is_empty(), "empty step name in {id}");
            assert!(
                !entry.detail.is_empty(),
                "empty detail in {id}/{}",
                entry.step
            );
            assert!(
                entry.expected == "ok" || entry.expected == "rejected",
                "bad expected {:?} in {id}/{}",
                entry.expected,
                entry.step
            );
            assert!(
                entry.outcome == "ok" || entry.outcome == "rejected",
                "bad outcome {:?} in {id}/{}",
                entry.outcome,
                entry.step
            );
            assert_eq!(
                entry.outcome, entry.expected,
                "outcome mismatch in {id}/{}",
                entry.step
            );
            assert!(names.insert(entry.step.as_str()), "duplicate step in {id}");
        }
    }
}

#[test]
fn red_p6_01_origin_isolation_cross_origin_denied() {
    let result = run("origin-isolation");
    assert_ok(&result, "bind_origin");
    assert_ok(&result, "store_response");
    let same = assert_ok(&result, "read_same_origin");
    assert_eq!(same.detail, "page-a");
    assert_rejected(&result, "store_duplicate_label", "Conflict");
    assert_rejected(&result, "read_cross_origin", "Unauthorized");
    assert_rejected(&result, "read_stale_generation", "StaleLease");
    let dropped = assert_ok(&result, "drop_partition");
    assert!(dropped.detail.contains('1'), "detail: {}", dropped.detail);
    assert_rejected(&result, "read_after_drop", "InvalidPrecondition");
}

#[test]
fn red_p6_01_ssrf_metadata_denied() {
    let result = run("ssrf-guard");
    assert_ok(&result, "build_policy");
    assert_ok(&result, "allow_public_target");
    assert_rejected(&result, "reject_loopback_ip", "Unauthorized");
    assert_rejected(&result, "reject_userinfo_url", "Unauthorized");
    assert_rejected(&result, "reject_metadata_ip", "Unauthorized");
    assert_rejected(&result, "reject_obfuscated_ip", "Unauthorized");
    assert_rejected(&result, "reject_scheme_downgrade", "Unauthorized");
    assert_rejected(&result, "reject_redirect_bad_hop", "Unauthorized");
}

#[test]
fn red_p6_01_credential_replay_conflict() {
    let result = run("credential-broker");
    let issued = assert_ok(&result, "issue_handle");
    assert!(
        issued.detail.contains("cred-0"),
        "detail: {}",
        issued.detail
    );
    assert!(
        issued.detail.contains("expires_tick=5"),
        "detail: {}",
        issued.detail
    );
    assert_ok(&result, "use_handle");
    assert_rejected(&result, "reject_replay", "Conflict");
    assert_ok(&result, "issue_short_lived");
    assert_ok(&result, "advance_to_expiry");
    assert_rejected(&result, "reject_expired", "Expired");
    assert_ok(&result, "issue_second_handle");
    assert_rejected(&result, "reject_cross_tenant", "Unauthorized");
    assert_ok(&result, "revoke_handle");
    assert_rejected(&result, "reject_revoked", "Unauthorized");
    assert_ok(&result, "inject_broker_failure");
    assert_ok(&result, "issue_after_failure");
    assert_rejected(&result, "reject_after_failure", "Unauthorized");
}

#[test]
fn red_p6_01_network_uncertain_not_retry_safe() {
    let result = run("network-broker");
    assert_ok(&result, "grant_task");
    assert_rejected(&result, "reject_missing_target_grant", "Unauthorized");
    assert_ok(&result, "grant_target");
    assert_ok(&result, "check_egress");
    assert_ok(&result, "record_intent");
    assert_rejected(&result, "reject_duplicate_intent", "Conflict");
    assert_ok(&result, "dispatch");
    let dispatched = assert_ok(&result, "retry_safe_dispatched");
    assert!(
        dispatched.detail.contains("false"),
        "detail: {}",
        dispatched.detail
    );
    assert_ok(&result, "mark_uncertain");
    let uncertain = assert_ok(&result, "uncertain_never_retry_safe");
    assert!(
        uncertain.detail.contains("false"),
        "detail: {}",
        uncertain.detail
    );
    assert_ok(&result, "reconcile");
    let reconciled = assert_ok(&result, "reconciled_not_retry_safe");
    assert!(
        reconciled.detail.contains("false"),
        "detail: {}",
        reconciled.detail
    );
    assert!(
        reconciled.detail.contains("Reconciled"),
        "detail: {}",
        reconciled.detail
    );
    assert_rejected(&result, "reject_redirect_without_grant", "Unauthorized");
    assert_rejected(
        &result,
        "reject_dispatch_without_intent",
        "InvalidPrecondition",
    );
}

#[test]
fn red_p6_01_sandbox_missing_signal_rejected() {
    let result = run("sandbox-admission");
    let admitted = assert_ok(&result, "all_signals_admit");
    assert!(
        admitted.detail.contains("signals_complete_not_acceptance"),
        "detail: {}",
        admitted.detail
    );
    assert!(!admitted.detail.contains("已验收"));
    assert_ok(&result, "all_signals_complete");
    let userns = assert_rejected(&result, "reject_missing_userns", "UnsupportedFeature");
    assert!(
        userns.detail.contains("user_namespace"),
        "detail: {}",
        userns.detail
    );
    for (name, field) in [
        ("reject_missing_cgroup", "cgroup_v2"),
        ("reject_missing_seccomp", "seccomp"),
        ("reject_missing_capability_drop", "capability_drop"),
        ("reject_missing_readonly_fs", "read_only_fs"),
        ("reject_missing_reaping", "process_tree_reaping"),
        ("reject_non_root_false", "non_root"),
    ] {
        let entry = assert_rejected(&result, name, "UnsupportedFeature");
        assert!(
            entry.detail.contains(field),
            "{name} detail {:?} missing {field:?}",
            entry.detail
        );
    }
}

#[test]
fn red_p6_01_handoff_fencing_epochs() {
    let result = run("handoff");
    let created = assert_ok(&result, "create_session");
    assert!(
        created.detail.contains("epoch=1"),
        "detail: {}",
        created.detail
    );
    assert_ok(&result, "agent_step");
    let handoff = assert_ok(&result, "handoff_to_user");
    assert!(
        handoff.detail.contains("epoch=2"),
        "detail: {}",
        handoff.detail
    );
    assert_rejected(&result, "reject_agent_step_while_user", "Unauthorized");
    assert_rejected(&result, "reject_stale_epoch", "StaleLease");
    let released = assert_ok(&result, "user_release");
    assert!(
        released.detail.contains("epoch=3"),
        "detail: {}",
        released.detail
    );
    assert_ok(&result, "agent_step_after_release");
    assert_ok(&result, "finish_session");
    assert_rejected(&result, "reject_after_finish", "InvalidTransition");
}

#[test]
fn red_p6_01_page_ownership_release_protects() {
    let result = run("page-ownership");
    assert_ok(&result, "open_space");
    let agent_page = assert_ok(&result, "register_agent_page");
    assert!(
        agent_page.detail.contains("protected=false"),
        "detail: {}",
        agent_page.detail
    );
    let user_page = assert_ok(&result, "register_user_page");
    assert!(
        user_page.detail.contains("protected=true"),
        "detail: {}",
        user_page.detail
    );
    assert_rejected(&result, "reject_duplicate_page", "Conflict");
    assert_rejected(&result, "reject_agent_close_user_page", "Unauthorized");
    let released = assert_ok(&result, "release_to_user");
    assert!(
        released.detail.contains("epoch=2"),
        "detail: {}",
        released.detail
    );
    assert_rejected(&result, "reject_agent_close_protected", "Unauthorized");
    assert_ok(&result, "user_close_page");
}
