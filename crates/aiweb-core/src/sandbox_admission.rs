//! P4-06：沙箱准入确定性夹具 / Sandbox admission deterministic fixture.
//!
//! 受控进程内夹具（controlled in-process fixture）：只在进程内对一份能力快照做布尔判定，
//! 不执行任何系统探测调用，不创建 namespace / cgroup / seccomp，不修改系统状态；
//! 无时钟、线程、随机、网络或文件系统副作用。
//!
//! 这不是 OS 沙箱，不是 sandbox readiness，也不是 security acceptance
//! （NOT an OS sandbox / sandbox readiness / security acceptance）。
//! 输入快照由受信任 harness 提供（the input snapshot is supplied by a trusted harness）；
//! 本模块不探测系统（this module never probes the system）。
//!
//! 任一必需能力缺失即 fail-closed：返回 SANDBOX_FAILURE 语义，映射到
//! `EngineError::UnsupportedFeature`（fail closed on any missing capability; the
//! SANDBOX_FAILURE semantic maps to `EngineError::UnsupportedFeature`）。
//! 即使全部信号为 true，也只表示信号齐备、可继续评估，绝不代表沙箱已就绪或已验收
//! （all-true means only "signals complete, evaluation may continue", never acceptance）。
//! 不得自动降级到更宽松配置（no automatic downgrade to a looser configuration）。
//! 默认：REQUIRE_SANDBOX=true / ALLOW_UNTRUSTED_WEB=false /
//! ENFORCE_NETWORK_BROKER=true（defaults only; nothing here probes or enforces them）。

use crate::{EngineError, EngineResult};

/// 受信任 harness 提供的能力快照；全部字段为 true 才算信号齐备。
/// Snapshot supplied by a trusted harness, never discovered by this module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapabilitySnapshot {
    pub non_root: bool,
    pub user_namespace: bool,
    pub mount_namespace: bool,
    pub net_namespace: bool,
    pub cgroup_v2: bool,
    pub seccomp: bool,
    pub capability_drop: bool,
    pub read_only_fs: bool,
    pub process_tree_reaping: bool,
}

/// 必需信号齐备时返回 Ok，否则 fail-closed 返回 `EngineError::UnsupportedFeature`。
/// Ok 只表示信号齐备可继续评估，不构成沙箱就绪或安全验收结论。
pub fn admit(snapshot: &CapabilitySnapshot) -> EngineResult<()> {
    if signals_complete(snapshot) {
        Ok(())
    } else {
        Err(EngineError::UnsupportedFeature)
    }
}

/// `admit` 的非 Result 视图：只读判定必需信号是否齐备，不产生验收结论。
pub fn signals_complete(snapshot: &CapabilitySnapshot) -> bool {
    missing_signals(snapshot).is_empty()
}

/// 按结构体声明顺序返回缺失字段名；空向量表示信号齐备，不等于沙箱已验收。
pub fn missing_signals(snapshot: &CapabilitySnapshot) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if !snapshot.non_root {
        missing.push("non_root");
    }
    if !snapshot.user_namespace {
        missing.push("user_namespace");
    }
    if !snapshot.mount_namespace {
        missing.push("mount_namespace");
    }
    if !snapshot.net_namespace {
        missing.push("net_namespace");
    }
    if !snapshot.cgroup_v2 {
        missing.push("cgroup_v2");
    }
    if !snapshot.seccomp {
        missing.push("seccomp");
    }
    if !snapshot.capability_drop {
        missing.push("capability_drop");
    }
    if !snapshot.read_only_fs {
        missing.push("read_only_fs");
    }
    if !snapshot.process_tree_reaping {
        missing.push("process_tree_reaping");
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_true() -> CapabilitySnapshot {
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
    fn all_true_signals_admit_without_acceptance_claim() {
        let snapshot = all_true();
        assert!(signals_complete(&snapshot));
        assert!(missing_signals(&snapshot).is_empty());
        assert_eq!(admit(&snapshot), Ok(()));
        // Ok 仅表示信号齐备可继续评估 / Ok only means signals complete, not acceptance.
    }

    #[test]
    fn non_root_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                non_root: false,
                ..all_true()
            },
            "non_root",
        );
    }

    #[test]
    fn user_namespace_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                user_namespace: false,
                ..all_true()
            },
            "user_namespace",
        );
    }

    #[test]
    fn mount_namespace_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                mount_namespace: false,
                ..all_true()
            },
            "mount_namespace",
        );
    }

    #[test]
    fn net_namespace_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                net_namespace: false,
                ..all_true()
            },
            "net_namespace",
        );
    }

    #[test]
    fn cgroup_v2_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                cgroup_v2: false,
                ..all_true()
            },
            "cgroup_v2",
        );
    }

    #[test]
    fn seccomp_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                seccomp: false,
                ..all_true()
            },
            "seccomp",
        );
    }

    #[test]
    fn capability_drop_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                capability_drop: false,
                ..all_true()
            },
            "capability_drop",
        );
    }

    #[test]
    fn read_only_fs_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                read_only_fs: false,
                ..all_true()
            },
            "read_only_fs",
        );
    }

    #[test]
    fn process_tree_reaping_is_required() {
        assert_rejected(
            &CapabilitySnapshot {
                process_tree_reaping: false,
                ..all_true()
            },
            "process_tree_reaping",
        );
    }

    #[test]
    fn missing_signals_follow_declaration_order() {
        let snapshot = CapabilitySnapshot {
            non_root: false,
            net_namespace: false,
            seccomp: false,
            ..all_true()
        };
        assert_eq!(
            missing_signals(&snapshot),
            vec!["non_root", "net_namespace", "seccomp"]
        );
        assert_eq!(admit(&snapshot), Err(EngineError::UnsupportedFeature));
    }

    #[test]
    fn all_false_reports_every_field_once() {
        let snapshot = CapabilitySnapshot {
            non_root: false,
            user_namespace: false,
            mount_namespace: false,
            net_namespace: false,
            cgroup_v2: false,
            seccomp: false,
            capability_drop: false,
            read_only_fs: false,
            process_tree_reaping: false,
        };
        assert_eq!(missing_signals(&snapshot).len(), 9);
        assert_eq!(admit(&snapshot), Err(EngineError::UnsupportedFeature));
    }

    #[test]
    fn snapshot_has_value_semantics() {
        let snapshot = all_true();
        let copied = snapshot;
        assert_eq!(copied, snapshot);
        let mut mutated = copied;
        mutated.cgroup_v2 = false;
        assert_ne!(mutated, snapshot);
        assert_eq!(admit(&copied), Ok(()));
        assert_eq!(admit(&mutated), Err(EngineError::UnsupportedFeature));
    }
}
