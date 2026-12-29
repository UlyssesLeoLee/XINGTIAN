//! Ego 对标公开语义条目的确定性进程内夹具状态机。
//!
//! 只做 Space / Snapshot 临时引用 / 人机交接 / 页面归属 / 上下文预算 /
//! 经验沉淀的**语义参照**；无时钟、无线程、无随机、无文件、无网络。
//! 不代表与 ego(lite) 功能对等、协议一致、浏览器兼容或安全验收。

use crate::contract;
pub use crate::contract::SPACE_IDS;

pub const MAX_LOG_ENTRIES: usize = 64;
pub const CONTEXT_BUDGET: usize = 120;

pub const ERR_STALE_SNAPSHOT: &str = "StaleSnapshot";
pub const ERR_INVALID_LOCATOR: &str = "InvalidLocator";
pub const ERR_STALE_LEASE: &str = "StaleLease";
pub const ERR_UNAUTHORIZED: &str = "Unauthorized";
pub const ERR_CONTEXT_BUDGET_EXCEEDED: &str = "ContextBudgetExceeded";
pub const ERR_INVALID_EXPERIENCE_DOMAIN: &str = "InvalidExperienceDomain";
pub const ERR_UNSUCCESSFUL_RUN: &str = "UnsuccessfulRun";
pub const ERR_EMPTY_REASON: &str = "EmptyReason";
pub const ERR_INVALID_SCOPE: &str = "InvalidScope";
pub const ERR_EMPTY_CONTEXT_ITEM: &str = "EmptyContextItem";
pub const ERR_UNKNOWN_PAGE: &str = "UnknownPage";

const SPACE_LABELS: [&str; 4] = [
    "Alpha task space",
    "Beta task space",
    "Gamma task space",
    "Delta task space",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Agent,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub label: String,
    pub origin: &'static str,
    pub agent_owned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceState {
    pub id: &'static str,
    pub label: &'static str,
    pub control: Control,
    pub epoch: u64,
    pub generation: u64,
    pub pages: Vec<Page>,
    pub pinned: Vec<String>,
    pub context_units: usize,
    pub snapshot_refs: Vec<String>,
    pub paused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ContextItem {
    item: String,
    pinned: bool,
    units: usize,
}

/// 全部状态均为私有；外部只能通过确定性方法观察与推进。
#[derive(Clone, Debug)]
pub struct EgoFixture {
    spaces: Vec<SpaceState>,
    active: usize,
    next_epoch: u64,
    /// 每个 Space 的临时引用登记表：`(reference, generation, scope)`。
    snapshot_scopes: Vec<Vec<(String, u64, &'static str)>>,
    /// 每个 Space 的上下文条目；pinned 条目永不静默丢弃。
    context_items: Vec<Vec<ContextItem>>,
    log: Vec<String>,
    experiences: Vec<String>,
}

fn initial_pages(index: usize) -> Vec<Page> {
    vec![
        Page {
            label: format!("agent-task-{}", index + 1),
            origin: "agent",
            agent_owned: true,
        },
        Page {
            label: format!("user-tab-{}", index + 1),
            origin: "user",
            agent_owned: false,
        },
    ]
}

fn default_space(index: usize) -> SpaceState {
    SpaceState {
        id: SPACE_IDS[index],
        label: SPACE_LABELS[index],
        control: Control::Agent,
        epoch: 1,
        generation: 1,
        pages: initial_pages(index),
        pinned: Vec::new(),
        context_units: 0,
        snapshot_refs: Vec::new(),
        paused: false,
    }
}

fn normalized_domain(domain: &str) -> Option<String> {
    if domain.is_empty() || domain.len() > 253 {
        return None;
    }
    let lower = domain.to_ascii_lowercase();
    for ch in lower.chars() {
        if !ch.is_ascii_alphanumeric() && ch != '.' && ch != '-' {
            return None;
        }
    }
    let mut labels = lower.split('.');
    let first = labels.next()?;
    if !valid_label(first) {
        return None;
    }
    for label in labels {
        if !valid_label(label) {
            return None;
        }
    }
    Some(lower)
}

fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl EgoFixture {
    pub fn new(initial_space: Option<&str>) -> Result<Self, &'static str> {
        let active = match initial_space {
            None => 0,
            Some(id) => SPACE_IDS
                .iter()
                .position(|candidate| *candidate == id)
                .ok_or(contract::UNKNOWN_SPACE)?,
        };
        let spaces: Vec<SpaceState> = (0..4).map(default_space).collect();
        let mut fixture = Self {
            spaces,
            active,
            next_epoch: 2,
            snapshot_scopes: vec![Vec::new(); 4],
            context_items: vec![Vec::new(); 4],
            log: Vec::new(),
            experiences: Vec::new(),
        };
        fixture.push_log(format!(
            "[init] space={} control=agent epoch=1 fixture_only=true",
            fixture.space_id()
        ));
        Ok(fixture)
    }

    fn push_log(&mut self, line: String) {
        if self.log.len() == MAX_LOG_ENTRIES {
            self.log.remove(0);
        }
        self.log.push(line);
    }

    fn active_space(&self) -> &SpaceState {
        &self.spaces[self.active]
    }

    fn active_space_mut(&mut self) -> &mut SpaceState {
        &mut self.spaces[self.active]
    }

    pub fn select_space(&mut self, idx: usize) -> bool {
        if idx >= self.spaces.len() {
            return false;
        }
        self.active = idx;
        self.push_log(format!("[space] select={}", self.space_id()));
        true
    }

    pub fn select_space_by_id(&mut self, id: &str) -> bool {
        match SPACE_IDS.iter().position(|candidate| *candidate == id) {
            Some(idx) => self.select_space(idx),
            None => false,
        }
    }

    pub fn space_index(&self) -> usize {
        self.active
    }

    pub fn space_id(&self) -> &'static str {
        self.active_space().id
    }

    pub fn spaces(&self) -> &[SpaceState] {
        &self.spaces
    }

    pub fn current_epoch(&self) -> u64 {
        self.active_space().epoch
    }

    pub fn control(&self) -> Control {
        self.active_space().control
    }

    pub fn context_units(&self) -> usize {
        self.active_space().context_units
    }

    pub fn pinned(&self) -> &[String] {
        &self.active_space().pinned
    }

    pub fn experience_domains(&self) -> &[String] {
        &self.experiences
    }

    pub fn snapshot(&mut self, scope: &str) -> Result<String, &'static str> {
        // 用户接管态下 Agent 不得擅自创建临时引用。
        if self.active_space().control == Control::User {
            return Err(ERR_UNAUTHORIZED);
        }
        let scope_static: &'static str = match scope {
            "viewport" => "viewport",
            "full" => "full",
            "iframe" => "iframe",
            _ => return Err(ERR_INVALID_SCOPE),
        };
        let generation = self.active_space().generation;
        let reference = format!("@{}", self.active_space().snapshot_refs.len() + 1);
        self.active_space_mut()
            .snapshot_refs
            .push(reference.clone());
        self.snapshot_scopes[self.active].push((reference.clone(), generation, scope_static));
        self.push_log(format!(
            "[snapshot {scope}] {reference} gen={generation} space={}",
            self.space_id()
        ));
        Ok(reference)
    }

    /// 仅按 active Space 作用域查找临时引用；其它 Space 的引用一律 `InvalidLocator`。
    pub fn resolve_ref(&self, reference: &str) -> Result<&'static str, &'static str> {
        for (candidate, generation, scope) in self.snapshot_scopes[self.active].iter().rev() {
            if candidate == reference {
                return if *generation == self.active_space().generation {
                    Ok(*scope)
                } else {
                    Err(ERR_STALE_SNAPSHOT)
                };
            }
        }
        Err(ERR_INVALID_LOCATOR)
    }

    pub fn mutate(&mut self, detail: &str) -> Result<(), &'static str> {
        if self.active_space().control == Control::User {
            return Err(ERR_UNAUTHORIZED);
        }
        let space = self.active_space_mut();
        space.generation += 1;
        let generation = space.generation;
        let id = space.id;
        self.push_log(format!("[mutate {id}] gen={generation} {detail}"));
        Ok(())
    }

    pub fn hand_off(&mut self, reason: &str) -> Result<u64, &'static str> {
        if reason.trim().is_empty() {
            return Err(ERR_EMPTY_REASON);
        }
        if self.active_space().control == Control::User {
            return Err(ERR_UNAUTHORIZED);
        }
        let epoch = self.next_epoch;
        self.next_epoch += 1;
        let space = self.active_space_mut();
        space.epoch = epoch;
        space.control = Control::User;
        space.paused = true;
        // 交接使交接前取得的临时引用立即失效。
        space.generation += 1;
        let id = space.id;
        let generation = space.generation;
        self.push_log(format!(
            "[handoff] space={id} epoch={epoch} gen={generation} reason={reason}"
        ));
        Ok(epoch)
    }

    /// 仅用户交还控制权时递增 epoch；旧 epoch 一律 `StaleLease`。
    pub fn take_over(&mut self, epoch: u64) -> Result<u64, &'static str> {
        // 先校验 lease，确保 reset 后旧 epoch 始终返回 StaleLease 而非 Unauthorized。
        if epoch != self.current_epoch() {
            return Err(ERR_STALE_LEASE);
        }
        let new_epoch = self.next_epoch;
        if self.active_space().control != Control::User {
            return Err(ERR_UNAUTHORIZED);
        }
        self.next_epoch += 1;
        let space = self.active_space_mut();
        space.epoch = new_epoch;
        space.control = Control::Agent;
        space.paused = false;
        // 收回控制权同样推进代际，使交接期引用失效。
        space.generation += 1;
        let id = space.id;
        let generation = space.generation;
        self.push_log(format!(
            "[take_over] space={id} epoch={new_epoch} gen={generation}"
        ));
        Ok(new_epoch)
    }

    pub fn close_page(&mut self, label: &str, epoch: u64) -> Result<(), &'static str> {
        if epoch != self.current_epoch() {
            return Err(ERR_STALE_LEASE);
        }
        if self.active_space().control == Control::User {
            return Err(ERR_UNAUTHORIZED);
        }
        let position = self
            .active_space()
            .pages
            .iter()
            .position(|page| page.label == label)
            .ok_or(ERR_UNKNOWN_PAGE)?;
        let page = &self.active_space().pages[position];
        if page.origin == "user" && !page.agent_owned {
            return Err(ERR_UNAUTHORIZED);
        }
        self.active_space_mut().pages.remove(position);
        self.mutate(&format!("close_page {label}"))
    }

    pub fn add_context(
        &mut self,
        item: &str,
        pinned: bool,
        units: usize,
    ) -> Result<(), &'static str> {
        if self.active_space().control == Control::User {
            return Err(ERR_UNAUTHORIZED);
        }
        if item.trim().is_empty() {
            return Err(ERR_EMPTY_CONTEXT_ITEM);
        }
        let total = self.active_space().context_units.saturating_add(units);
        if total > CONTEXT_BUDGET {
            return Err(ERR_CONTEXT_BUDGET_EXCEEDED);
        }
        self.context_items[self.active].push(ContextItem {
            item: item.to_string(),
            pinned,
            units,
        });
        let space = self.active_space_mut();
        space.context_units = total;
        if pinned {
            space.pinned.push(item.to_string());
        }
        self.push_log(format!(
            "[context] item={item} units={units} pinned={pinned} total={total}"
        ));
        Ok(())
    }

    pub fn record_experience(&mut self, domain: &str, success: bool) -> Result<(), &'static str> {
        if self.active_space().control == Control::User {
            return Err(ERR_UNAUTHORIZED);
        }
        if !success {
            return Err(ERR_UNSUCCESSFUL_RUN);
        }
        let normalized = normalized_domain(domain).ok_or(ERR_INVALID_EXPERIENCE_DOMAIN)?;
        if !self.experiences.contains(&normalized) {
            if self.experiences.len() == MAX_LOG_ENTRIES {
                self.experiences.remove(0);
            }
            self.experiences.push(normalized.clone());
        }
        self.push_log(format!("[experience] domain={normalized} success=true"));
        Ok(())
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.log.clone()
    }

    pub fn status_line(&self) -> String {
        let space = self.active_space();
        format!(
            "MODE={} | style={} | space={} | control={:?} | epoch={} | gen={} | \
             context={}/{} | pinned={} | pages={} | refs={} | experiences={} | log={} | kernel=detached",
            contract::MODE_ID,
            contract::STYLE_ID,
            space.id,
            space.control,
            space.epoch,
            space.generation,
            space.context_units,
            CONTEXT_BUDGET,
            space.pinned.len(),
            space.pages.len(),
            space.snapshot_refs.len(),
            self.experiences.len(),
            self.log.len()
        )
    }

    pub fn viewport_lines(&self) -> Vec<String> {
        let space = self.active_space();
        let mut lines = Vec::with_capacity(11);
        lines.push(contract::MODE_BANNER.to_string());
        lines.push(format!(
            "Space {} [{}] control={:?} epoch={} gen={}",
            space.id, space.label, space.control, space.epoch, space.generation
        ));
        for candidate in &self.spaces {
            lines.push(format!(
                "  {} {} control={:?} pages={} context={}",
                if candidate.id == space.id { ">" } else { " " },
                candidate.id,
                candidate.control,
                candidate.pages.len(),
                candidate.context_units
            ));
        }
        lines.push(format!(
            "Snapshot refs: {} | pinned: {}",
            if space.snapshot_refs.is_empty() {
                "none".to_string()
            } else {
                space.snapshot_refs.join(",")
            },
            if space.pinned.is_empty() {
                "none".to_string()
            } else {
                space.pinned.join(",")
            }
        ));
        let start = self.log.len().saturating_sub(3);
        for line in &self.log[start..] {
            lines.push(line.clone());
        }
        lines
    }

    /// 重置可变夹具内容但严格递增 epoch 与 generation：
    /// 旧 lease 一律 `StaleLease`，reset 前取得的 `@N` 一律 `StaleSnapshot`。
    pub fn reset(&mut self) {
        // 先保存各 Space 的代际与临时引用名，避免重置后旧 `@N` 变成 `InvalidLocator`。
        let previous: Vec<(u64, Vec<String>)> = self
            .spaces
            .iter()
            .map(|space| (space.generation, space.snapshot_refs.clone()))
            .collect();
        self.next_epoch += 1;
        self.spaces = (0..4).map(default_space).collect();
        for (space, (generation, refs)) in self.spaces.iter_mut().zip(previous) {
            space.epoch = self.next_epoch - 1;
            space.generation = generation.saturating_add(1);
            space.snapshot_refs = refs;
        }
        self.context_items = vec![Vec::new(); 4];
        self.experiences.clear();
        self.log.clear();
        self.push_log(format!(
            "[reset] space={} epoch_monotonic={}",
            self.space_id(),
            self.current_epoch()
        ));
    }
}

#[cfg(test)]
mod unit_ego_fixture {
    use super::*;

    #[test]
    fn unit_ego_new_default_and_unknown_space() {
        let fixture = EgoFixture::new(None).expect("default");
        assert_eq!(fixture.space_index(), 0);
        assert_eq!(fixture.space_id(), "space-alpha");
        assert_eq!(fixture.control(), Control::Agent);
        assert_eq!(fixture.current_epoch(), 1);
        assert_eq!(fixture.spaces.len(), 4);
        assert_eq!(
            EgoFixture::new(Some("space-delta"))
                .expect("delta")
                .space_id(),
            "space-delta"
        );
        assert_eq!(
            EgoFixture::new(Some("bad")).err(),
            Some(contract::UNKNOWN_SPACE)
        );
        assert_eq!(
            EgoFixture::new(Some("../escape")).err(),
            Some(contract::UNKNOWN_SPACE)
        );
    }

    #[test]
    fn unit_ego_space_selection_and_isolation() {
        let mut fixture = EgoFixture::new(None).expect("default");
        assert!(fixture.add_context("alpha-only", false, 5).is_ok());
        assert!(!fixture.select_space(4));
        assert!(fixture.select_space(2));
        assert_eq!(fixture.space_id(), "space-gamma");
        assert_eq!(fixture.context_units(), 0);
        assert!(fixture.pinned().is_empty());
        assert!(!fixture.select_space_by_id("nope"));
        assert!(fixture.select_space_by_id("space-alpha"));
        assert_eq!(fixture.context_units(), 5);
    }

    #[test]
    fn unit_ego_snapshot_scopes_and_refs() {
        let mut fixture = EgoFixture::new(None).expect("default");
        assert_eq!(fixture.snapshot("document"), Err(ERR_INVALID_SCOPE));
        assert_eq!(fixture.snapshot("").err(), Some(ERR_INVALID_SCOPE));
        assert_eq!(fixture.snapshot("viewport").expect("ref1"), "@1");
        assert_eq!(fixture.resolve_ref("@1"), Ok("viewport"));
        assert_eq!(fixture.snapshot("full").expect("ref2"), "@2");
        assert_eq!(fixture.resolve_ref("@2"), Ok("full"));
        assert_eq!(fixture.snapshot("iframe").expect("ref3"), "@3");
        assert_eq!(fixture.resolve_ref("@3"), Ok("iframe"));
        assert_eq!(fixture.resolve_ref("@99"), Err(ERR_INVALID_LOCATOR));
    }

    #[test]
    fn unit_ego_snapshot_stale_on_generation() {
        let mut fixture = EgoFixture::new(None).expect("default");
        let r1 = fixture.snapshot("viewport").expect("ref");
        assert_eq!(fixture.mutate("page changed"), Ok(()));
        assert_eq!(fixture.resolve_ref(&r1), Err(ERR_STALE_SNAPSHOT));
        let r2 = fixture.snapshot("full").expect("ref2");
        assert_eq!(r2, "@2");
        assert_eq!(fixture.resolve_ref(&r2), Ok("full"));
    }

    #[test]
    fn unit_ego_handoff_and_takeover_epoch_fencing() {
        let mut fixture = EgoFixture::new(None).expect("default");
        assert_eq!(fixture.hand_off("  "), Err(ERR_EMPTY_REASON));
        assert_eq!(fixture.take_over(1), Err(ERR_UNAUTHORIZED));
        let epoch = fixture.hand_off("user needs to log in").expect("handoff");
        assert_eq!(epoch, 2);
        assert_eq!(fixture.control(), Control::User);
        assert!(fixture.active_space().paused);
        assert_eq!(fixture.hand_off("again"), Err(ERR_UNAUTHORIZED));
        assert_eq!(fixture.take_over(1), Err(ERR_STALE_LEASE));
        let next = fixture.take_over(epoch).expect("take over");
        assert_eq!(next, 3);
        assert_eq!(fixture.control(), Control::Agent);
        assert!(!fixture.active_space().paused);
        assert_eq!(fixture.take_over(next), Err(ERR_UNAUTHORIZED));
    }

    #[test]
    fn unit_ego_user_origin_page_protected() {
        let mut fixture = EgoFixture::new(None).expect("default");
        let epoch = fixture.current_epoch();
        assert_eq!(
            fixture.close_page("user-tab-1", epoch),
            Err(ERR_UNAUTHORIZED)
        );
        assert_eq!(
            fixture.close_page("user-tab-1", epoch + 7),
            Err(ERR_STALE_LEASE)
        );
        assert_eq!(
            fixture.close_page("no-such-page", epoch),
            Err(ERR_UNKNOWN_PAGE)
        );
        assert_eq!(fixture.active_space().pages.len(), 2);
        assert_eq!(fixture.close_page("agent-task-1", epoch), Ok(()));
        assert_eq!(fixture.active_space().pages.len(), 1);
    }

    #[test]
    fn unit_ego_context_budget_fails_closed() {
        let mut fixture = EgoFixture::new(None).expect("default");
        assert_eq!(
            fixture.add_context("", false, 1),
            Err(ERR_EMPTY_CONTEXT_ITEM)
        );
        assert_eq!(fixture.add_context("pinned-core", true, 40), Ok(()));
        assert_eq!(fixture.add_context("extra", false, 80), Ok(()));
        assert_eq!(fixture.context_units(), CONTEXT_BUDGET);
        let log_before = fixture.log_lines();
        assert_eq!(
            fixture.add_context("overflow", true, 1),
            Err(ERR_CONTEXT_BUDGET_EXCEEDED)
        );
        assert_eq!(fixture.log_lines(), log_before);
        assert_eq!(fixture.context_units(), CONTEXT_BUDGET);
        assert_eq!(fixture.pinned(), &["pinned-core".to_string()]);
    }

    #[test]
    fn unit_ego_experience_requires_success_and_strict_domain() {
        let mut fixture = EgoFixture::new(None).expect("default");
        assert_eq!(
            fixture.record_experience("example.com", false),
            Err(ERR_UNSUCCESSFUL_RUN)
        );
        for bad in [
            "*",
            "*.example.com",
            "https://example.com",
            "example.com/path",
            "example.com?q=1",
            "a..b.com",
            "-bad.com",
            "",
        ] {
            assert_eq!(
                fixture.record_experience(bad, true),
                Err(ERR_INVALID_EXPERIENCE_DOMAIN),
                "accepted {bad:?}"
            );
        }
        assert_eq!(fixture.record_experience("Example.COM", true), Ok(()));
        assert_eq!(fixture.record_experience("example.com", true), Ok(()));
        assert_eq!(fixture.experience_domains(), &["example.com".to_string()]);
    }

    #[test]
    fn unit_ego_bounded_log_and_reset_keeps_epoch_monotonic() {
        let mut fixture = EgoFixture::new(None).expect("default");
        let epoch = fixture.hand_off("user step").expect("handoff");
        assert_eq!(fixture.take_over(epoch), Ok(3));
        for i in 0..MAX_LOG_ENTRIES + 20 {
            assert_eq!(fixture.mutate(&format!("change-{i}")), Ok(()));
        }
        assert_eq!(fixture.log_lines().len(), MAX_LOG_ENTRIES);
        assert!(fixture.log_lines()[0].contains("change-20"));
        let reference = fixture.snapshot("viewport").expect("ref");
        let _ = fixture.add_context("keep", true, 10);
        let epoch_before_reset = fixture.current_epoch();
        let generation_before_reset = fixture.active_space().generation;
        fixture.reset();
        assert!(fixture.current_epoch() > epoch_before_reset);
        assert!(fixture.active_space().generation > generation_before_reset);
        // 旧 lease 不可复活；旧 `@N` 失效为 StaleSnapshot 而非 InvalidLocator。
        assert_eq!(fixture.take_over(epoch_before_reset), Err(ERR_STALE_LEASE));
        assert_eq!(
            fixture.close_page("agent-task-1", epoch_before_reset),
            Err(ERR_STALE_LEASE)
        );
        assert_eq!(fixture.resolve_ref(&reference), Err(ERR_STALE_SNAPSHOT));
        assert_eq!(fixture.control(), Control::Agent);
        assert_eq!(fixture.context_units(), 0);
        assert!(fixture.pinned().is_empty());
        assert_eq!(fixture.log_lines().len(), 1);
        let next = fixture.hand_off("second").expect("next epoch");
        assert_eq!(next, fixture.current_epoch());
        assert!(next > epoch_before_reset);
    }

    #[test]
    fn unit_ego_status_and_viewport_lines_deterministic() {
        let mut first = EgoFixture::new(Some("space-beta")).expect("beta");
        let mut second = EgoFixture::new(Some("space-beta")).expect("beta");
        for fixture in [&mut first, &mut second] {
            let _ = fixture.snapshot("viewport");
            let _ = fixture.add_context("note", true, 3);
        }
        assert_eq!(first.status_line(), second.status_line());
        assert_eq!(first.viewport_lines(), second.viewport_lines());
        assert_eq!(first.viewport_lines()[0], contract::MODE_BANNER);
        assert!(first.status_line().contains("MODE=ego_cartoon_3d"));
        assert!(first.status_line().contains("kernel=detached"));
        assert!(first.viewport_lines().len() <= 11);
    }

    #[test]
    fn unit_ego_handoff_and_take_over_invalidate_snapshot_refs() {
        let mut fixture = EgoFixture::new(None).expect("default");
        let reference = fixture.snapshot("viewport").expect("ref");
        assert_eq!(fixture.resolve_ref(&reference), Ok("viewport"));
        let generation_before = fixture.active_space().generation;
        let epoch = fixture.hand_off("user step").expect("handoff");
        assert_eq!(fixture.active_space().generation, generation_before + 1);
        assert_eq!(fixture.resolve_ref(&reference), Err(ERR_STALE_SNAPSHOT));
        assert_eq!(fixture.snapshot("full"), Err(ERR_UNAUTHORIZED));
        let resumed = fixture.take_over(epoch).expect("take over");
        assert_eq!(fixture.active_space().generation, generation_before + 2);
        let next = fixture.snapshot("full").expect("new ref");
        assert_eq!(fixture.resolve_ref(&next), Ok("full"));
        assert_eq!(fixture.take_over(resumed), Err(ERR_UNAUTHORIZED));
    }

    #[test]
    fn unit_ego_user_control_blocks_agent_writes() {
        let mut fixture = EgoFixture::new(None).expect("default");
        let epoch = fixture.hand_off("user control").expect("handoff");
        let log_before = fixture.log_lines();
        assert_eq!(fixture.snapshot("viewport"), Err(ERR_UNAUTHORIZED));
        assert_eq!(fixture.mutate("agent write"), Err(ERR_UNAUTHORIZED));
        assert_eq!(fixture.add_context("note", true, 3), Err(ERR_UNAUTHORIZED));
        assert_eq!(
            fixture.close_page("agent-task-1", epoch),
            Err(ERR_UNAUTHORIZED)
        );
        assert_eq!(fixture.log_lines(), log_before);
        assert_eq!(fixture.context_units(), 0);
        assert_eq!(fixture.active_space().pages.len(), 2);
        assert!(fixture.take_over(epoch).is_ok());
    }

    #[test]
    fn unit_ego_resolve_ref_scoped_to_active_space() {
        let mut fixture = EgoFixture::new(None).expect("default");
        let alpha_ref = fixture.snapshot("viewport").expect("alpha ref");
        let alpha_pages = fixture.active_space().pages.clone();
        assert!(fixture.select_space_by_id("space-beta"));
        assert_eq!(fixture.resolve_ref(&alpha_ref), Err(ERR_INVALID_LOCATOR));
        assert_ne!(fixture.active_space().pages, alpha_pages);
        assert!(fixture.select_space_by_id("space-alpha"));
        assert_eq!(fixture.resolve_ref(&alpha_ref), Ok("viewport"));
    }
}
