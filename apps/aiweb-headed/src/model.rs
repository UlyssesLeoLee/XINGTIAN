//! 有头 GUI 夹具会话模型（纯 std，进程内存状态）。
//!
//! 仅推进固定静态夹具文案与有界日志；不执行浏览器、DOM、JS、布局、渲染、
//! 沙箱或安全验收，也不与无头内核共享任何状态。

use super::contract;
use std::collections::VecDeque;

pub const MAX_LOG_ENTRIES: usize = 64;

pub struct ScenarioSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub lines: &'static [&'static str],
}

/// 固定顺序的 8 个夹具展示场景；每行文案只描述展示内容，不声称真实验收。
pub const SCENARIOS: [ScenarioSpec; 8] = [
    ScenarioSpec {
        id: "origin-isolation",
        title: "Origin Isolation (fixture presentation)",
        lines: &[
            "Fixture presentation only: display an origin-isolation label.",
            "Fixture presentation only: no browser origin policy, no DOM, no JS execution is performed.",
            "Fixture presentation only: not origin-isolation acceptance evidence.",
        ],
    },
    ScenarioSpec {
        id: "ssrf-guard",
        title: "SSRF Guard (fixture presentation)",
        lines: &[
            "Fixture presentation only: display an SSRF-guard label.",
            "Fixture presentation only: no network listener, no outbound request, no URL fetch occurs.",
            "Fixture presentation only: not SSRF protection acceptance evidence.",
        ],
    },
    ScenarioSpec {
        id: "credential-broker",
        title: "Credential Broker (fixture presentation)",
        lines: &[
            "Fixture presentation only: display a credential-broker label.",
            "Fixture presentation only: no credentials are stored, brokered, or read from disk.",
            "Fixture presentation only: not credential handling acceptance evidence.",
        ],
    },
    ScenarioSpec {
        id: "resource-limits",
        title: "Resource Limits (fixture presentation)",
        lines: &[
            "Fixture presentation only: display a resource-limits label.",
            "Fixture presentation only: only the in-memory log deque is bounded to 64 entries.",
            "Fixture presentation only: not process or sandbox resource-limit acceptance evidence.",
        ],
    },
    ScenarioSpec {
        id: "network-broker",
        title: "Network Broker (fixture presentation)",
        lines: &[
            "Fixture presentation only: display a network-broker label.",
            "Fixture presentation only: this binary has no socket, no network listener and no proxy.",
            "Fixture presentation only: not network-broker acceptance evidence.",
        ],
    },
    ScenarioSpec {
        id: "sandbox-admission",
        title: "Sandbox Admission (fixture presentation)",
        lines: &[
            "Fixture presentation only: display a sandbox-admission label.",
            "Fixture presentation only: no OS sandbox, no isolation boundary and no syscall filter exists.",
            "Fixture presentation only: not sandbox acceptance evidence.",
        ],
    },
    ScenarioSpec {
        id: "handoff",
        title: "Handoff (fixture presentation)",
        lines: &[
            "Fixture presentation only: display a handoff label.",
            "Fixture presentation only: no session or state is handed off to the headless kernel.",
            "Fixture presentation only: not cross-process handoff acceptance evidence.",
        ],
    },
    ScenarioSpec {
        id: "page-ownership",
        title: "Page Ownership (fixture presentation)",
        lines: &[
            "Fixture presentation only: display a page-ownership label.",
            "Fixture presentation only: no page tree, document object or ownership graph is created.",
            "Fixture presentation only: not page-ownership acceptance evidence.",
        ],
    },
];

/// 有头夹具会话：所有字段私有，仅通过方法访问与推进。
pub struct HeadedSession {
    scenario_index: usize,
    step_index: usize,
    run_count: usize,
    reset_count: usize,
    log: VecDeque<String>,
}

impl HeadedSession {
    pub fn new(initial: Option<&str>) -> Result<Self, &'static str> {
        let scenario_index = match initial {
            None => 0,
            Some(id) => SCENARIOS
                .iter()
                .position(|spec| spec.id == id)
                .ok_or(contract::UNKNOWN_SCENARIO)?,
        };
        Ok(Self {
            scenario_index,
            step_index: 0,
            run_count: 0,
            reset_count: 0,
            log: VecDeque::new(),
        })
    }

    pub fn select_scenario(&mut self, index: usize) -> bool {
        if index >= SCENARIOS.len() {
            return false;
        }
        self.scenario_index = index;
        self.step_index = 0;
        true
    }

    pub fn select_scenario_by_id(&mut self, id: &str) -> bool {
        match SCENARIOS.iter().position(|spec| spec.id == id) {
            Some(index) => self.select_scenario(index),
            None => false,
        }
    }

    /// 有界推进一条夹具步骤；全部步骤完成后返回 `None`。
    pub fn run_step(&mut self) -> Option<String> {
        let spec = &SCENARIOS[self.scenario_index];
        if self.step_index >= spec.lines.len() {
            return None;
        }
        let step = self.step_index + 1;
        let total = spec.lines.len();
        let line = format!(
            "[run {}] {} step {}/{} | {}",
            self.run_count + 1,
            spec.id,
            step,
            total,
            spec.lines[self.step_index]
        );
        self.log.push_back(line.clone());
        while self.log.len() > MAX_LOG_ENTRIES {
            self.log.pop_front();
        }
        self.step_index += 1;
        self.run_count += 1;
        Some(line)
    }

    pub fn run_all(&mut self) -> usize {
        let mut count = 0;
        while self.run_step().is_some() {
            count += 1;
        }
        count
    }

    /// 清空步骤进度与日志；`run_count` 保持单调不复用，并递增 `reset_count`。
    pub fn reset(&mut self) {
        self.step_index = 0;
        self.log.clear();
        self.reset_count += 1;
    }

    pub fn scenario_index(&self) -> usize {
        self.scenario_index
    }

    pub fn scenario_id(&self) -> &'static str {
        SCENARIOS[self.scenario_index].id
    }

    #[allow(dead_code)]
    pub fn scenario_title(&self) -> &'static str {
        SCENARIOS[self.scenario_index].title
    }

    pub fn step_index(&self) -> usize {
        self.step_index
    }

    pub fn run_count(&self) -> usize {
        self.run_count
    }

    pub fn reset_count(&self) -> usize {
        self.reset_count
    }

    pub fn log_len(&self) -> usize {
        self.log.len()
    }

    pub fn viewport_lines(&self) -> Vec<String> {
        let spec = &SCENARIOS[self.scenario_index];
        let total = spec.lines.len();
        let mut lines = Vec::with_capacity(4 + self.step_index);
        lines.push(contract::MODE_BANNER.to_string());
        lines.push(format!("scenario={} | title={}", spec.id, spec.title));
        lines.push(format!(
            "step={}/{} | fixture presentation only | NOT browser/DOM/JS/sandbox, NOT headless kernel",
            self.step_index, total
        ));
        for (idx, text) in spec.lines.iter().enumerate().take(self.step_index) {
            lines.push(format!("  done {}/{}: {}", idx + 1, total, text));
        }
        lines
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.log.iter().cloned().collect()
    }

    pub fn status_line(&self) -> String {
        format!(
            "MODE=headed_gui | kernel=detached | scenario={} | step={}/{} | runs={} | resets={} | log={}/{}",
            self.scenario_id(),
            self.step_index,
            SCENARIOS[self.scenario_index].lines.len(),
            self.run_count,
            self.reset_count,
            self.log.len(),
            MAX_LOG_ENTRIES
        )
    }

    pub fn mode_banner(&self) -> &'static str {
        contract::MODE_BANNER
    }
}

#[cfg(test)]
mod unit_model_session {
    use super::*;

    #[test]
    fn unit_model_scenario_table_order_and_bounds() {
        assert_eq!(SCENARIOS.len(), 8);
        let expected = [
            "origin-isolation",
            "ssrf-guard",
            "credential-broker",
            "resource-limits",
            "network-broker",
            "sandbox-admission",
            "handoff",
            "page-ownership",
        ];
        for (spec, id) in SCENARIOS.iter().zip(expected) {
            assert_eq!(spec.id, id);
            assert!(spec.lines.len() >= 3 && spec.lines.len() <= 4);
            for line in spec.lines {
                assert!(line.to_ascii_lowercase().contains("fixture"));
                assert!(!line
                    .to_ascii_lowercase()
                    .contains("acceptance evidence passed"));
            }
        }
    }

    #[test]
    fn unit_model_new_unknown_scenario_rejected() {
        assert_eq!(
            HeadedSession::new(Some("bad-id")).err(),
            Some(contract::UNKNOWN_SCENARIO)
        );
        assert_eq!(
            HeadedSession::new(Some("")).err(),
            Some(contract::UNKNOWN_SCENARIO)
        );
        let session = HeadedSession::new(Some("handoff")).expect("known id");
        assert_eq!(session.scenario_id(), "handoff");
        assert_eq!(session.scenario_index(), 6);
        assert_eq!(session.mode_banner(), contract::MODE_BANNER);
    }

    #[test]
    fn unit_model_run_step_and_run_all_bounded() {
        let mut session = HeadedSession::new(None).expect("default scenario");
        let first = session.run_step().expect("first step");
        assert!(first.contains("[run 1]"));
        assert!(first.contains("origin-isolation"));
        assert!(first.contains("step 1/3"));
        let second = session.run_step().expect("second step");
        assert!(second.contains("step 2/3"));
        let third = session.run_step().expect("third step");
        assert!(third.contains("step 3/3"));
        assert!(session.run_step().is_none());
        assert_eq!(session.step_index(), 3);
        assert_eq!(session.run_count(), 3);
        assert_eq!(session.log_len(), 3);
        assert_eq!(session.run_all(), 0);
    }

    #[test]
    fn unit_model_run_all_completes_current_scenario() {
        let mut session = HeadedSession::new(Some("ssrf-guard")).expect("known");
        let count = session.run_all();
        assert_eq!(count, 3);
        assert_eq!(session.step_index(), 3);
        assert_eq!(session.run_count(), 3);
        assert_eq!(session.log_lines().len(), 3);
        assert_eq!(session.run_all(), 0);
    }

    #[test]
    fn unit_model_log_bounded_to_64_entries() {
        let mut session = HeadedSession::new(None).expect("default");
        for _ in 0..80 {
            assert_eq!(session.run_all(), 3);
            // 仅重置步骤进度、不清空日志，以累积超过 64 条记录。
            assert!(session.select_scenario(0));
        }
        assert_eq!(session.run_count(), 240);
        assert_eq!(session.log_len(), MAX_LOG_ENTRIES);
        let lines = session.log_lines();
        assert_eq!(lines.len(), MAX_LOG_ENTRIES);
        assert!(lines[0].contains("[run 177]"), "first: {}", lines[0]);
        assert!(lines[63].contains("[run 240]"), "last: {}", lines[63]);
    }

    #[test]
    fn unit_model_reset_monotonic_counts() {
        let mut session = HeadedSession::new(None).expect("default");
        assert_eq!(session.run_all(), 3);
        let runs_before = session.run_count();
        session.reset();
        assert_eq!(session.step_index(), 0);
        assert_eq!(session.log_len(), 0);
        assert_eq!(session.reset_count(), 1);
        assert!(session.run_count() >= runs_before);
        let next = session.run_step().expect("after reset");
        assert!(next.contains("[run 4]"), "line: {next}");
    }

    #[test]
    fn unit_model_select_scenario_resets_progress() {
        let mut session = HeadedSession::new(None).expect("default");
        assert_eq!(session.run_all(), 3);
        assert!(!session.select_scenario(8));
        assert_eq!(session.scenario_id(), "origin-isolation");
        assert_eq!(session.step_index(), 3);
        assert!(session.select_scenario(7));
        assert_eq!(session.scenario_id(), "page-ownership");
        assert_eq!(session.step_index(), 0);
        assert!(!session.select_scenario_by_id("no-such"));
        assert!(session.select_scenario_by_id("handoff"));
        assert_eq!(session.scenario_id(), "handoff");
        assert_eq!(session.step_index(), 0);
    }

    #[test]
    fn unit_model_viewport_and_status_lines() {
        let mut session = HeadedSession::new(Some("credential-broker")).expect("known");
        session.run_step();
        let viewport = session.viewport_lines();
        assert_eq!(viewport[0], contract::MODE_BANNER);
        let joined = viewport.join("\n");
        assert!(joined.contains("credential-broker"));
        assert!(joined.contains("1/3"));
        assert!(joined.contains("fixture presentation only"));
        let status = session.status_line();
        for needle in [
            "MODE=headed_gui",
            "kernel=detached",
            "scenario=credential-broker",
            "step=1",
            "runs=1",
            "log=1",
        ] {
            assert!(status.contains(needle), "missing {needle} in {status}");
        }
    }
}
