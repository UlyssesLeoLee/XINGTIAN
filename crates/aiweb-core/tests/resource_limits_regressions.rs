//! P4-04 资源上限夹具回归红测 / Regression tests for the resource-limits fixture.
//!
//! # 夹具与非验收边界 / Fixture and non-acceptance boundary
//!
//! 中文：本文件针对的是一个**受控进程内确定性夹具**，只做数值判定。`usage` 由
//! **受信任 harness** 提供，不是真实 OS 观测。测试**不** kill 进程、**不**创建
//! cgroup、**不**读取系统指标，无时钟、无线程、无随机、无网络、无文件系统访问。
//! 因此这些测试**不是** OS 沙箱 / cgroup / 进程回收 / 安全验收证据，也不代表任何
//! 门禁达成。
//!
//! English: these tests target a **controlled in-process deterministic fixture**
//! that only performs numeric decisions. `usage` is supplied by a **trusted
//! harness**, not observed from the OS. Nothing here kills processes, creates
//! cgroups or reads system metrics; there is no clock, thread, randomness,
//! network or file-system access. These tests are **NOT** OS sandbox / cgroup /
//! process reaping / security-acceptance evidence and establish no gate.

use aiweb_core::resource_limits::{admit, AdmissionDecision, ProcessTreeUsage, ResourceBudget};
use aiweb_core::EngineError;

fn budget() -> ResourceBudget {
    ResourceBudget {
        max_memory_bytes: 100,
        max_pids: 4,
        max_cpu_seconds: 10,
    }
}

fn usage() -> ProcessTreeUsage {
    ProcessTreeUsage {
        rss_bytes: 50,
        pss_bytes: 50,
        cgroup_current_bytes: 50,
        pids: 2,
        cpu_seconds: 5,
    }
}

#[test]
fn red_p4_04_memory_over_limit_rejected() {
    let over = ProcessTreeUsage {
        rss_bytes: 101,
        pss_bytes: 101,
        cgroup_current_bytes: 101,
        ..usage()
    };
    assert_eq!(admit(&budget(), &over), Ok(AdmissionDecision::Rejected));
}

#[test]
fn red_p4_04_pid_over_limit_rejected() {
    let over = ProcessTreeUsage { pids: 5, ..usage() };
    assert_eq!(admit(&budget(), &over), Ok(AdmissionDecision::Rejected));
}

#[test]
fn red_p4_04_cpu_over_limit_rejected() {
    let over = ProcessTreeUsage {
        cpu_seconds: 11,
        ..usage()
    };
    assert_eq!(admit(&budget(), &over), Ok(AdmissionDecision::Rejected));
}

#[test]
fn red_p4_04_divergent_memory_signals_rejected() {
    // All three values are below the memory ceiling, but the three different
    // lenses disagree; the fixture must reject conservatively.
    let divergent = ProcessTreeUsage {
        rss_bytes: 10,
        pss_bytes: 20,
        cgroup_current_bytes: 30,
        ..usage()
    };
    assert_eq!(
        admit(&budget(), &divergent),
        Ok(AdmissionDecision::Rejected)
    );
}

#[test]
fn red_p4_04_zero_budget_rejected() {
    let zero_memory = ResourceBudget {
        max_memory_bytes: 0,
        ..budget()
    };
    let zero_pids = ResourceBudget {
        max_pids: 0,
        ..budget()
    };
    let zero_cpu = ResourceBudget {
        max_cpu_seconds: 0,
        ..budget()
    };
    assert_eq!(
        zero_memory.validate(),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(zero_pids.validate(), Err(EngineError::InvalidPrecondition));
    assert_eq!(zero_cpu.validate(), Err(EngineError::InvalidPrecondition));
    assert_eq!(
        admit(&zero_memory, &usage()),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        admit(&zero_pids, &usage()),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        admit(&zero_cpu, &usage()),
        Err(EngineError::InvalidPrecondition)
    );
}

#[test]
fn red_p4_04_exact_limit_admitted() {
    let exact = ProcessTreeUsage {
        rss_bytes: 100,
        pss_bytes: 100,
        cgroup_current_bytes: 100,
        pids: 4,
        cpu_seconds: 10,
    };
    assert_eq!(admit(&budget(), &exact), Ok(AdmissionDecision::Admitted));
}

#[test]
fn red_p4_04_missing_cgroup_signal_rejected() {
    // One zero among non-zero lenses is a divergence, even below the ceiling.
    let missing = ProcessTreeUsage {
        rss_bytes: 40,
        pss_bytes: 40,
        cgroup_current_bytes: 0,
        ..usage()
    };
    assert_eq!(admit(&budget(), &missing), Ok(AdmissionDecision::Rejected));
}

#[test]
fn red_p4_04_pss_only_over_limit_rejected() {
    // PSS alone exceeds the memory ceiling while RSS and cgroup current stay
    // inside it; the PSS lens must not be treated as identical to RSS.
    let mixed = ProcessTreeUsage {
        rss_bytes: 50,
        pss_bytes: 101,
        cgroup_current_bytes: 50,
        ..usage()
    };
    assert_eq!(admit(&budget(), &mixed), Ok(AdmissionDecision::Rejected));
}
