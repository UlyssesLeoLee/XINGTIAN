//! P4-06 红测边界声明 / regression boundary declaration:
//! 受控进程内确定性夹具（controlled in-process fixture）；输入快照由受信任 harness 提供，
//! 本文件不执行系统探测、不创建 namespace / cgroup / seccomp、不修改系统，
//! 无时钟、线程、随机、网络或文件系统副作用。
//! NOT an OS sandbox, NOT sandbox readiness, NOT security acceptance.
//! 任一能力缺失必须 fail-closed（SANDBOX_FAILURE 语义映射到 EngineError::UnsupportedFeature）；
//! 全部信号为 true 也只表示信号齐备可继续评估，不产生沙箱就绪或安全验收结论；不得自动降级。
//! 默认 REQUIRE_SANDBOX=true / ALLOW_UNTRUSTED_WEB=false / ENFORCE_NETWORK_BROKER=true。

use aiweb_core::sandbox_admission::{admit, missing_signals, signals_complete, CapabilitySnapshot};
use aiweb_core::EngineError;

fn complete_snapshot() -> CapabilitySnapshot {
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

fn assert_rejected(snapshot: &CapabilitySnapshot, field: &'static str) {
    assert!(!signals_complete(snapshot), "{} must be required", field);
    assert_eq!(missing_signals(snapshot), vec![field]);
    assert_eq!(admit(snapshot), Err(EngineError::UnsupportedFeature));
}

#[test]
fn red_p4_06_missing_userns_rejected() {
    let snapshot = CapabilitySnapshot {
        user_namespace: false,
        ..complete_snapshot()
    };
    assert_rejected(&snapshot, "user_namespace");
}

#[test]
fn red_p4_06_missing_cgroup_rejected() {
    let snapshot = CapabilitySnapshot {
        cgroup_v2: false,
        ..complete_snapshot()
    };
    assert_rejected(&snapshot, "cgroup_v2");
}

#[test]
fn red_p4_06_missing_seccomp_rejected() {
    let snapshot = CapabilitySnapshot {
        seccomp: false,
        ..complete_snapshot()
    };
    assert_rejected(&snapshot, "seccomp");
}

#[test]
fn red_p4_06_missing_capability_drop_rejected() {
    let snapshot = CapabilitySnapshot {
        capability_drop: false,
        ..complete_snapshot()
    };
    assert_rejected(&snapshot, "capability_drop");
}

#[test]
fn red_p4_06_missing_readonly_fs_rejected() {
    let snapshot = CapabilitySnapshot {
        read_only_fs: false,
        ..complete_snapshot()
    };
    assert_rejected(&snapshot, "read_only_fs");
}

#[test]
fn red_p4_06_missing_reaping_rejected() {
    let snapshot = CapabilitySnapshot {
        process_tree_reaping: false,
        ..complete_snapshot()
    };
    assert_rejected(&snapshot, "process_tree_reaping");
}

#[test]
fn red_p4_06_non_root_required() {
    let snapshot = CapabilitySnapshot {
        non_root: false,
        ..complete_snapshot()
    };
    assert_rejected(&snapshot, "non_root");
}

#[test]
fn red_p4_06_all_signals_true_not_acceptance() {
    let snapshot = complete_snapshot();
    assert!(signals_complete(&snapshot));
    assert!(missing_signals(&snapshot).is_empty());
    assert_eq!(admit(&snapshot), Ok(()));
    // 只验证“信号齐备可继续评估”，夹具不产生沙箱就绪或安全验收结论。
    // This verifies only "signals complete"; no readiness or acceptance conclusion follows.
}
