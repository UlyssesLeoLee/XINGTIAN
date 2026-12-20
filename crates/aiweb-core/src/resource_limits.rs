//! P4-04 进程树资源上限准入决策：**受控进程内确定性夹具** / controlled in-process
//! deterministic fixture.
//!
//! # 边界声明（中文）
//!
//! 本模块**只做数值判定**：对受信任 harness 给定的预算与进程树用量快照，纯函数地
//! 给出准入决策。它**不是** OS 沙箱，**不**创建或管理 cgroup，**不** kill / reap
//! 任何进程，**不**读取任何系统指标，也不做任何系统操作（无时钟、无线程、无随机、
//! 无网络、无文件系统访问）。因此它**不是安全验收证据**，也不构成任何门禁达成证明。
//!
//! - `usage` 的全部字段由**受信任 harness** 提供；本模块不观测、不校验其来源，
//!   也不把它当作真实 OS 状态。
//! - `rss_bytes`（RSS）、`pss_bytes`（PSS）、`cgroup_current_bytes`（cgroup current）
//!   是**三种不同口径**，不可互相当作恒等信号。只有三者**完全相等**才视为一致的
//!   内存信号。出现分歧（任一为 0 而其它非 0、三者互不相等、或仅部分相等）时
//!   **保守拒绝**。
//! - 正好等于上限是允许的（`Admitted`）；超过上限返回 `Rejected`，**不是** `Err`。
//!
//! # 校验顺序（中文）
//!
//! 1. 先执行 [`ResourceBudget::validate`]：三个上限都必须 `> 0`，否则返回
//!    `Err(EngineError::InvalidPrecondition)`。此步骤优先于任何用量判定。
//! 2. 任一 `usage` 数值超过对应上限（内存三口径分别对比 `max_memory_bytes`，
//!    `pids` 对比 `max_pids`，`cpu_seconds` 对比 `max_cpu_seconds`）-> `Rejected`。
//! 3. 内存三口径分歧（非三者完全相等）-> `Rejected`（保守拒绝）。
//! 4. 其余情况 -> `Admitted`。
//!
//! # Scope and honesty boundaries (English)
//!
//! This module is a **controlled in-process deterministic fixture**. It only makes
//! numeric decisions over a budget and a process-tree usage snapshot supplied by a
//! **trusted harness**. It is **NOT** an OS sandbox: it does not create or manage
//! cgroups, does not kill or reap processes, does not read any system metric, and
//! performs no system operation at all (no clock, no threads, no randomness, no
//! network and no file-system access). Consequently it is **NOT** security-acceptance
//! evidence and does not establish any gate.
//!
//! RSS, PSS and cgroup current are **different measurement lenses** and must never
//! be treated as interchangeable identities. Only full equality of all three counts
//! as a consistent memory signal; any divergence (one zero while others are
//! non-zero, all three mutually different, or only a subset equal) is rejected
//! conservatively. Equalling a limit is allowed; exceeding a limit yields
//! `Rejected`, not `Err`.
//!
//! # Check order (English)
//!
//! 1. [`ResourceBudget::validate`] first: all three limits must be `> 0`, otherwise
//!    `Err(EngineError::InvalidPrecondition)`. This precedes every usage check.
//! 2. Any `usage` field above its corresponding limit -> `Rejected`.
//! 3. Divergent memory signals (not all three exactly equal) -> `Rejected`.
//! 4. Otherwise -> `Admitted`.

use crate::{EngineError, EngineResult};

/// 资源上限 / Resource limits. All three limits must be strictly positive.
/// Caller-supplied deterministic units; no system constant is implied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceBudget {
    /// 内存上限（字节） / Memory ceiling in bytes.
    pub max_memory_bytes: u64,
    /// 进程数上限 / Process-count ceiling.
    pub max_pids: u32,
    /// CPU 时间上限（秒） / CPU-time ceiling in seconds.
    pub max_cpu_seconds: u64,
}

/// 进程树用量快照 / Process-tree usage snapshot. Every field is supplied by the
/// trusted harness; this fixture never observes the OS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessTreeUsage {
    /// RSS 口径 / RSS lens.
    pub rss_bytes: u64,
    /// PSS 口径 / PSS lens.
    pub pss_bytes: u64,
    /// cgroup current 口径 / cgroup current lens.
    pub cgroup_current_bytes: u64,
    /// 进程数 / Process count.
    pub pids: u32,
    /// CPU 时间（秒） / CPU time in seconds.
    pub cpu_seconds: u64,
}

/// 准入决策 / Admission decision. `Rejected` is an ordinary result, not an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmissionDecision {
    /// 用量在上限内且内存口径一致 / Within limits and memory signals agree.
    Admitted,
    /// 超上限或内存口径分歧 / Over a limit or divergent memory signals.
    Rejected,
}

impl ResourceBudget {
    /// 三个上限都必须 `> 0`，否则 `InvalidPrecondition`。纯数值校验。
    /// All three limits must be `> 0`, otherwise `InvalidPrecondition`.
    pub fn validate(&self) -> EngineResult<()> {
        if self.max_memory_bytes == 0 || self.max_pids == 0 || self.max_cpu_seconds == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(())
    }
}

/// 按模块文档中的固定顺序做数值准入判定 / Numeric admission check in the fixed
/// order documented at module level. See the module docs for the fixture boundary.
pub fn admit(budget: &ResourceBudget, usage: &ProcessTreeUsage) -> EngineResult<AdmissionDecision> {
    // 1. Budget validation always comes first and is the only error path.
    budget.validate()?;

    // 2. Any field strictly above its limit rejects. Equality is allowed.
    let over_limit = usage.rss_bytes > budget.max_memory_bytes
        || usage.pss_bytes > budget.max_memory_bytes
        || usage.cgroup_current_bytes > budget.max_memory_bytes
        || usage.pids > budget.max_pids
        || usage.cpu_seconds > budget.max_cpu_seconds;

    // 3. Only full equality of the three different lenses counts as a consistent
    //    memory signal; every other shape is a conservative rejection.
    let memory_signals_agree =
        usage.rss_bytes == usage.pss_bytes && usage.pss_bytes == usage.cgroup_current_bytes;

    if over_limit || !memory_signals_agree {
        Ok(AdmissionDecision::Rejected)
    } else {
        Ok(AdmissionDecision::Admitted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn validate_accepts_all_positive_limits() {
        assert_eq!(budget().validate(), Ok(()));
        let minimal = ResourceBudget {
            max_memory_bytes: 1,
            max_pids: 1,
            max_cpu_seconds: 1,
        };
        assert_eq!(minimal.validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_zero_memory_limit() {
        let bad = ResourceBudget {
            max_memory_bytes: 0,
            ..budget()
        };
        assert_eq!(bad.validate(), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn validate_rejects_zero_pid_limit() {
        let bad = ResourceBudget {
            max_pids: 0,
            ..budget()
        };
        assert_eq!(bad.validate(), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn validate_rejects_zero_cpu_limit() {
        let bad = ResourceBudget {
            max_cpu_seconds: 0,
            ..budget()
        };
        assert_eq!(bad.validate(), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn admit_validates_budget_before_usage() {
        let bad = ResourceBudget {
            max_memory_bytes: 0,
            ..budget()
        };
        let over = ProcessTreeUsage {
            rss_bytes: 1_000,
            pss_bytes: 1_000,
            cgroup_current_bytes: 1_000,
            pids: 99,
            cpu_seconds: 99,
        };
        assert_eq!(admit(&bad, &over), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn admit_rejects_memory_over_limit() {
        let over = ProcessTreeUsage {
            rss_bytes: 101,
            pss_bytes: 101,
            cgroup_current_bytes: 101,
            ..usage()
        };
        assert_eq!(admit(&budget(), &over), Ok(AdmissionDecision::Rejected));
    }

    #[test]
    fn admit_rejects_pid_over_limit() {
        let over = ProcessTreeUsage { pids: 5, ..usage() };
        assert_eq!(admit(&budget(), &over), Ok(AdmissionDecision::Rejected));
    }

    #[test]
    fn admit_rejects_cpu_over_limit() {
        let over = ProcessTreeUsage {
            cpu_seconds: 11,
            ..usage()
        };
        assert_eq!(admit(&budget(), &over), Ok(AdmissionDecision::Rejected));
    }

    #[test]
    fn admit_rejects_divergent_memory_signals_below_limits() {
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
    fn admit_rejects_zero_memory_signal_among_nonzero() {
        let missing_cgroup = ProcessTreeUsage {
            rss_bytes: 40,
            pss_bytes: 40,
            cgroup_current_bytes: 0,
            ..usage()
        };
        assert_eq!(
            admit(&budget(), &missing_cgroup),
            Ok(AdmissionDecision::Rejected)
        );
    }

    #[test]
    fn admit_rejects_partial_memory_equality() {
        let partial = ProcessTreeUsage {
            rss_bytes: 40,
            pss_bytes: 40,
            cgroup_current_bytes: 60,
            ..usage()
        };
        assert_eq!(admit(&budget(), &partial), Ok(AdmissionDecision::Rejected));
    }

    #[test]
    fn admit_rejects_pss_only_over_limit() {
        let mixed = ProcessTreeUsage {
            rss_bytes: 50,
            pss_bytes: 101,
            cgroup_current_bytes: 50,
            ..usage()
        };
        assert_eq!(admit(&budget(), &mixed), Ok(AdmissionDecision::Rejected));
    }

    #[test]
    fn admit_accepts_exact_limits() {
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
    fn admit_accepts_below_limits_with_equal_signals() {
        assert_eq!(admit(&budget(), &usage()), Ok(AdmissionDecision::Admitted));
    }

    #[test]
    fn admit_accepts_all_zero_memory_signals() {
        let zero = ProcessTreeUsage {
            rss_bytes: 0,
            pss_bytes: 0,
            cgroup_current_bytes: 0,
            pids: 0,
            cpu_seconds: 0,
        };
        assert_eq!(admit(&budget(), &zero), Ok(AdmissionDecision::Admitted));
    }

    #[test]
    fn decision_values_are_distinct_and_copyable() {
        assert_ne!(AdmissionDecision::Admitted, AdmissionDecision::Rejected);
        let decision = AdmissionDecision::Admitted;
        let copied = decision;
        assert_eq!(decision, copied);
    }
}
