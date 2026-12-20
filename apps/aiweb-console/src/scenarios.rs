//! P6-01 占位：场景工作台夹具运行器（将在 P6-01 工作包中实现）。
//!
//! 边界声明：受控进程内夹具；不是浏览器 / 无头浏览器 / 沙箱 / 安全验收；
//! 仅监听回环地址，供 AI 调用展示。
//! Boundary: controlled in-process fixture; NOT browser / headless browser /
//! sandbox / security acceptance; loopback-only listener for AI invocation display.
#![allow(dead_code)]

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

pub fn scenario_ids() -> &'static [&'static str] {
    &[]
}

pub fn scenario_title(_id: &str) -> Option<&'static str> {
    None
}

pub fn run_scenario(_id: &str) -> Option<ScenarioResult> {
    None
}
