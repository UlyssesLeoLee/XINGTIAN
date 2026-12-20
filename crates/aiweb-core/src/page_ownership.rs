//! 页面归属与 Space 工作区登记夹具（P3-06，page ownership / workspace registry fixture）。
//!
//! **受控进程内夹具（controlled in-process fixture）**：本模块只是内存中的值模型，
//! 不启动浏览器、不访问网络、不使用时钟 / 线程 / 随机数 / 文件系统。
//!
//! Acceptance boundary: this is a controlled in-process fixture only; it is NOT
//! protocol, browser, sandbox, storage, or network acceptance evidence.
//!
//! # 明确边界（NOT）
//!
//! - **不是**真实浏览器的 Space / Profile / Cookie / 登录态隔离；
//! - **不是**真实页签（tab）控制或页面关闭能力；
//! - **页面分开 ≠ 账号 / Cookie / 会话隔离**：`SpaceRegistry` 仅把页面按 `space_id`
//!   分组登记并记录归属与保护位，不携带、不校验、也不承诺任何账号、Cookie、
//!   Session 或存储分区语义。真实隔离能力不在本夹具范围内。
//!
//! # 归属规则（`register_page`）
//!
//! - `PageOrigin::AgentOpened`：归该 Space 绑定的 Agent（`PageOwner::Agent(space.agent)`），
//!   `protected = false`；
//! - `PageOrigin::UserOpened`：归 `PageOwner::User`，`protected = true`；
//! - `PageOrigin::UnknownSource`：来源未知时**默认归用户且受保护**
//!   （`PageOwner::User`，`protected = true`），Agent 无法关闭或接管；
//! - 新登记页面 `epoch = 1`；`page_id` 全局唯一（跨 Space 也唯一）。
//!
//! # 保护规则
//!
//! - 用户页（`PageOwner::User`）与任何 `protected = true` 的页面不可被 Agent 关闭或接管，
//!   一律 `Unauthorized`；
//! - Agent 只能操作自己 Space 所绑定 Agent 名下的 Agent 页；其他 Agent 的页
//!   （无论是否同 Space）均为 `Unauthorized`；
//! - `release_to_user` 把 Agent 页交给用户：owner 变为 `User`、`protected` 置 `true`、
//!   `epoch` 递增 1；旧 epoch 之后任何操作都得 `StaleLease`；
//! - `user_close_page` 可关闭任意页面（Agent 页与用户页都可以），但必须携带当前 epoch。
//!
//! # 固定检查顺序（先查存在性，再查 epoch，再查权限）
//!
//! - `open_space`：参数（`space_id` / `agent` 去空白后非空且不含任何空白）→
//!   `InvalidPrecondition`；已存在同名 `space_id` → `Conflict`。
//! - `register_page`：`space_id` 未知或 `page_id` 非法（去空白后为空或含空白）→
//!   `InvalidPrecondition`；`page_id` 已在任何 Space 登记 → `Conflict`。
//! - `release_to_user`：页不存在或不属于该 `space_id` → `InvalidPrecondition`；
//!   `epoch` 不是当前值 → `StaleLease`；当前 owner 为 `User` 或为其他 Agent →
//!   `Unauthorized`；`epoch` 递增溢出（`u64::MAX`）→ `ResourceExhausted` 且不改状态。
//! - `agent_close_page`：页不存在或不属于该 `space_id` → `InvalidPrecondition`；
//!   `epoch` 不是当前值 → `StaleLease`；owner 为 `User`、或 `protected`、或为其他 Agent →
//!   `Unauthorized`。
//! - `user_close_page`：页不存在或不属于该 `space_id` → `InvalidPrecondition`；
//!   `epoch` 不是当前值 → `StaleLease`；成功即移除。
//! - `pages_in_space`：`space_id` 未知 → `InvalidPrecondition`；成功时按 `page_id`
//!   字典序升序返回（`BTreeMap` 顺序），与登记先后无关。
//! - `space_agent`：`space_id` 未知 → `InvalidPrecondition`。
//!
//! # 边界与约定
//!
//! - 关闭（移除）后 `page_id` 不保留墓碑，可以重新登记；重新登记视为全新页面，
//!   `epoch` 从 1 开始，因此 epoch 仅在页面保持登记期间有意义；
//! - 关闭后再对同一 `(space_id, page_id)` 操作属于“页不存在”，得 `InvalidPrecondition`；
//! - 任何跨 Space 访问（页存在但属于另一个 Space）同样先命中“页不存在或不属于该
//!   `space_id`”，得 `InvalidPrecondition`；
//! - 所有操作均为确定性的纯内存变更，不读取时钟、不派生线程、不使用随机数、不访问
//!   网络或文件系统。

use crate::{EngineError, EngineResult};
use std::collections::BTreeMap;

/// 页面的来源标记。来源仅用于决定首次登记时的归属与保护位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageOrigin {
    /// Agent 在当前 Space 内打开的页面。
    AgentOpened,
    /// 用户打开的页面。
    UserOpened,
    /// 来源未知的页面；默认按用户页处理并受保护。
    UnknownSource,
}

/// 页面的归属者。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageOwner {
    /// 归属于某个 Agent（记录其名称）。
    Agent(String),
    /// 归属于用户。
    User,
}

/// 已登记页面的只读句柄副本。字段私有，仅通过访问器读取。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageHandle {
    page_id: String,
    space_id: String,
    owner: PageOwner,
    protected: bool,
    epoch: u64,
}

impl PageHandle {
    /// 页面的全局唯一标识。
    pub fn page_id(&self) -> &str {
        &self.page_id
    }

    /// 页面所属的 Space 标识。
    pub fn space_id(&self) -> &str {
        &self.space_id
    }

    /// 当前归属者。
    pub fn owner(&self) -> &PageOwner {
        &self.owner
    }

    /// 是否受保护（受保护页面拒绝 Agent 关闭与接管）。
    pub fn is_protected(&self) -> bool {
        self.protected
    }

    /// 当前租约代号；`release_to_user` 成功后递增，旧值一律 `StaleLease`。
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

/// 一个 Space 的登记记录：绑定的 Agent 名与该 Space 内的页面表。
#[derive(Clone, Debug)]
struct SpaceEntry {
    agent: String,
    pages: BTreeMap<String, PageHandle>,
}

/// Space 工作区登记表（受控进程内夹具；**不提供**账号 / Cookie / Session 隔离）。
///
/// 以 `space_id` 分组登记页面并记录归属、保护位与 `epoch`；`page_id` 全局唯一。
/// 插入与查询均为确定性纯内存操作。
#[derive(Clone, Debug, Default)]
pub struct SpaceRegistry {
    spaces: BTreeMap<String, SpaceEntry>,
}

impl SpaceRegistry {
    /// 创建空的登记表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一个 Space 并绑定其 Agent。
    ///
    /// 顺序：`space_id` 或 `agent` 去空白后为空 / 含任何空白 → `InvalidPrecondition`；
    /// 已存在同名 `space_id` → `Conflict`。
    pub fn open_space(&mut self, space_id: &str, agent: &str) -> EngineResult<()> {
        validate_identifier(space_id)?;
        validate_identifier(agent)?;
        if self.spaces.contains_key(space_id) {
            return Err(EngineError::Conflict);
        }
        self.spaces.insert(
            space_id.to_string(),
            SpaceEntry {
                agent: agent.to_string(),
                pages: BTreeMap::new(),
            },
        );
        Ok(())
    }

    /// 在已登记的 Space 内登记一个页面，返回其句柄副本。
    ///
    /// 固定顺序：`space_id` 未知，或 `page_id` 去空白后为空 / 含任何空白 →
    /// `InvalidPrecondition`；`page_id` 已在任何 Space 登记 → `Conflict`。
    ///
    /// 归属：`AgentOpened` → `Agent(space.agent)` 且不受保护；`UserOpened` 与
    /// `UnknownSource` → `User` 且受保护（来源未知默认归用户并受保护）。
    /// 新页 `epoch = 1`。关闭后的 `page_id` 可重新登记（不保留墓碑）。
    pub fn register_page(
        &mut self,
        space_id: &str,
        page_id: &str,
        origin: PageOrigin,
    ) -> EngineResult<PageHandle> {
        if !self.spaces.contains_key(space_id) {
            return Err(EngineError::InvalidPrecondition);
        }
        validate_identifier(page_id)?;
        if self.page_is_registered(page_id) {
            return Err(EngineError::Conflict);
        }
        let entry = self
            .spaces
            .get_mut(space_id)
            .ok_or(EngineError::InvalidPrecondition)?;
        let (owner, protected) = match origin {
            PageOrigin::AgentOpened => (PageOwner::Agent(entry.agent.clone()), false),
            PageOrigin::UserOpened | PageOrigin::UnknownSource => (PageOwner::User, true),
        };
        let handle = PageHandle {
            page_id: page_id.to_string(),
            space_id: space_id.to_string(),
            owner,
            protected,
            epoch: 1,
        };
        entry.pages.insert(page_id.to_string(), handle.clone());
        Ok(handle)
    }

    /// Agent 主动把页面交给用户：owner 变 `User`、`protected = true`、`epoch` 递增 1。
    ///
    /// 固定顺序：页不存在或不属于该 `space_id` → `InvalidPrecondition`；
    /// `epoch` 不是当前值 → `StaleLease`；当前为 `User` 或为其他 Agent → `Unauthorized`；
    /// `epoch` 递增溢出 → `ResourceExhausted` 且不改状态。
    pub fn release_to_user(
        &mut self,
        space_id: &str,
        page_id: &str,
        agent: &str,
        epoch: u64,
    ) -> EngineResult<PageHandle> {
        let next_epoch = {
            let current = self.page(space_id, page_id)?;
            ensure_current_epoch(current, epoch)?;
            match &current.owner {
                PageOwner::Agent(owner) if owner == agent => {}
                _ => return Err(EngineError::Unauthorized),
            }
            next_epoch(current.epoch)?
        };
        let stored = self.page_mut(space_id, page_id)?;
        stored.owner = PageOwner::User;
        stored.protected = true;
        stored.epoch = next_epoch;
        Ok(stored.clone())
    }

    /// Agent 关闭自己 Space 内、归自己所有且不受保护的 Agent 页。
    ///
    /// 固定顺序：页不存在或不属于该 `space_id` → `InvalidPrecondition`；
    /// `epoch` 不是当前值 → `StaleLease`；owner 为 `User`、或受保护、或为其他 Agent →
    /// `Unauthorized`。成功即从 Space 移除该页。
    pub fn agent_close_page(
        &mut self,
        space_id: &str,
        page_id: &str,
        agent: &str,
        epoch: u64,
    ) -> EngineResult<()> {
        let current = self.page(space_id, page_id)?;
        ensure_current_epoch(current, epoch)?;
        // 不变量：`register_page` 与 `release_to_user` 始终同步维护归属与保护位，
        // 因此 `User` 页必 `protected = true`，`Agent` 页必 `protected = false`。
        // 只要 owner 是当前 Agent 就必为不受保护的 Agent 页，无需再单独检查 `protected`。
        let owned_by_agent = matches!(&current.owner, PageOwner::Agent(owner) if owner == agent);
        if !owned_by_agent {
            return Err(EngineError::Unauthorized);
        }
        self.remove_page(space_id, page_id)
    }

    /// 用户关闭任意页面（Agent 页与用户页均可），但必须携带当前 `epoch`。
    ///
    /// 固定顺序：页不存在或不属于该 `space_id` → `InvalidPrecondition`；
    /// `epoch` 不是当前值 → `StaleLease`。成功即从 Space 移除该页。
    pub fn user_close_page(
        &mut self,
        space_id: &str,
        page_id: &str,
        epoch: u64,
    ) -> EngineResult<()> {
        let current = self.page(space_id, page_id)?;
        ensure_current_epoch(current, epoch)?;
        self.remove_page(space_id, page_id)
    }

    /// 返回该 Space 内所有页面的句柄引用，按 `page_id` 字典序升序，与登记顺序无关。
    ///
    /// `space_id` 未知 → `InvalidPrecondition`。
    pub fn pages_in_space(&self, space_id: &str) -> EngineResult<Vec<&PageHandle>> {
        let entry = self
            .spaces
            .get(space_id)
            .ok_or(EngineError::InvalidPrecondition)?;
        Ok(entry.pages.values().collect())
    }

    /// 返回 Space 绑定的 Agent 名；`space_id` 未知 → `InvalidPrecondition`。
    pub fn space_agent(&self, space_id: &str) -> EngineResult<&str> {
        self.spaces
            .get(space_id)
            .map(|entry| entry.agent.as_str())
            .ok_or(EngineError::InvalidPrecondition)
    }

    /// 已登记的 Space 数量。
    pub fn space_count(&self) -> usize {
        self.spaces.len()
    }

    /// 所有 Space 中当前仍登记的页面总数。
    pub fn page_count(&self) -> usize {
        self.spaces.values().map(|entry| entry.pages.len()).sum()
    }

    /// 是否没有任何已登记的 Space（因此也没有页面）。
    pub fn is_empty(&self) -> bool {
        self.spaces.is_empty()
    }

    fn page_is_registered(&self, page_id: &str) -> bool {
        self.spaces
            .values()
            .any(|entry| entry.pages.contains_key(page_id))
    }

    fn page(&self, space_id: &str, page_id: &str) -> EngineResult<&PageHandle> {
        self.spaces
            .get(space_id)
            .and_then(|entry| entry.pages.get(page_id))
            .ok_or(EngineError::InvalidPrecondition)
    }

    fn page_mut(&mut self, space_id: &str, page_id: &str) -> EngineResult<&mut PageHandle> {
        self.spaces
            .get_mut(space_id)
            .and_then(|entry| entry.pages.get_mut(page_id))
            .ok_or(EngineError::InvalidPrecondition)
    }

    /// 从指定 Space 移除页面；调用前已由 [`Self::page`] 确认存在。
    fn remove_page(&mut self, space_id: &str, page_id: &str) -> EngineResult<()> {
        let entry = self
            .spaces
            .get_mut(space_id)
            .ok_or(EngineError::InvalidPrecondition)?;
        entry.pages.remove(page_id);
        Ok(())
    }
}

/// 当前 `epoch` 与调用方携带的 `epoch` 不一致时返回 `StaleLease`。
fn ensure_current_epoch(page: &PageHandle, epoch: u64) -> EngineResult<()> {
    if page.epoch != epoch {
        return Err(EngineError::StaleLease);
    }
    Ok(())
}

/// 计算下一个 `epoch`；`u64::MAX` 溢出时返回 `ResourceExhausted` 且不改状态。
fn next_epoch(current: u64) -> EngineResult<u64> {
    current.checked_add(1).ok_or(EngineError::ResourceExhausted)
}

/// 标识符（space_id / agent / page_id）校验：去空白后不能为空，且不能含任何空白字符。
fn validate_identifier(value: &str) -> EngineResult<()> {
    if value.trim().is_empty() || value.chars().any(char::is_whitespace) {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> SpaceRegistry {
        let mut reg = SpaceRegistry::new();
        reg.open_space("space-1", "agent-a").unwrap();
        reg
    }

    fn agent_owner(name: &str) -> PageOwner {
        PageOwner::Agent(name.to_string())
    }

    #[test]
    fn new_registry_is_empty_and_default_matches_new() {
        let reg = SpaceRegistry::new();
        let default = SpaceRegistry::default();
        assert!(reg.is_empty());
        assert!(default.is_empty());
        assert_eq!(reg.space_count(), 0);
        assert_eq!(reg.page_count(), 0);
        assert_eq!(default.space_count(), 0);
        assert_eq!(default.page_count(), 0);
    }

    #[test]
    fn open_space_rejects_empty_or_whitespace_arguments() {
        let mut reg = SpaceRegistry::new();
        for bad in ["", "   ", "\t", "space 1", " space", "space\t1", "\n"] {
            assert_eq!(
                reg.open_space(bad, "agent-a"),
                Err(EngineError::InvalidPrecondition),
                "space_id {bad:?} should be rejected"
            );
            assert_eq!(
                reg.open_space("space-1", bad),
                Err(EngineError::InvalidPrecondition),
                "agent {bad:?} should be rejected"
            );
        }
        assert!(reg.is_empty());
    }

    #[test]
    fn open_space_duplicate_is_conflict_and_keeps_first_binding() {
        let mut reg = registry();
        assert_eq!(
            reg.open_space("space-1", "agent-b"),
            Err(EngineError::Conflict)
        );
        assert_eq!(reg.space_agent("space-1"), Ok("agent-a"));
        assert_eq!(reg.space_count(), 1);
    }

    #[test]
    fn register_page_rejects_unknown_space_and_bad_page_id() {
        let mut reg = registry();
        assert_eq!(
            reg.register_page("missing", "p1", PageOrigin::AgentOpened),
            Err(EngineError::InvalidPrecondition)
        );
        for bad in ["", "   ", "p 1", " p1", "p1 ", "p\t1"] {
            assert_eq!(
                reg.register_page("space-1", bad, PageOrigin::AgentOpened),
                Err(EngineError::InvalidPrecondition),
                "page_id {bad:?} should be rejected"
            );
        }
        // 未知 Space 的判断先于 page_id 合法性。
        assert_eq!(
            reg.register_page("missing", "", PageOrigin::AgentOpened),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(reg.page_count(), 0);
    }

    #[test]
    fn register_page_duplicate_is_conflict_within_and_across_spaces() {
        let mut reg = registry();
        reg.open_space("space-2", "agent-b").unwrap();
        reg.register_page("space-1", "shared", PageOrigin::AgentOpened)
            .unwrap();
        assert_eq!(
            reg.register_page("space-1", "shared", PageOrigin::UserOpened),
            Err(EngineError::Conflict)
        );
        assert_eq!(
            reg.register_page("space-2", "shared", PageOrigin::AgentOpened),
            Err(EngineError::Conflict)
        );
        assert_eq!(reg.page_count(), 1);
        assert!(reg.pages_in_space("space-2").unwrap().is_empty());
    }

    #[test]
    fn agent_opened_page_is_owned_by_space_agent_and_unprotected() {
        let mut reg = registry();
        let handle = reg
            .register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        assert_eq!(handle.page_id(), "p1");
        assert_eq!(handle.space_id(), "space-1");
        assert_eq!(handle.owner(), &agent_owner("agent-a"));
        assert!(!handle.is_protected());
        assert_eq!(handle.epoch(), 1);
    }

    #[test]
    fn user_opened_page_is_user_owned_and_protected() {
        let mut reg = registry();
        let handle = reg
            .register_page("space-1", "p-user", PageOrigin::UserOpened)
            .unwrap();
        assert_eq!(handle.owner(), &PageOwner::User);
        assert!(handle.is_protected());
        assert_eq!(handle.epoch(), 1);
    }

    #[test]
    fn unknown_source_page_defaults_to_user_and_protected() {
        let mut reg = registry();
        let handle = reg
            .register_page("space-1", "p-unknown", PageOrigin::UnknownSource)
            .unwrap();
        assert_eq!(handle.owner(), &PageOwner::User);
        assert!(handle.is_protected());
        assert_eq!(handle.epoch(), 1);
        // 来源未知的页面对 Agent 关闭与接管一律 Unauthorized。
        assert_eq!(
            reg.agent_close_page("space-1", "p-unknown", "agent-a", 1),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            reg.release_to_user("space-1", "p-unknown", "agent-a", 1),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(reg.page_count(), 1);
    }

    #[test]
    fn agent_can_close_own_page_and_it_is_removed() {
        let mut reg = registry();
        let handle = reg
            .register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        assert_eq!(
            reg.agent_close_page("space-1", handle.page_id(), "agent-a", handle.epoch()),
            Ok(())
        );
        assert_eq!(reg.page_count(), 0);
        assert!(reg.pages_in_space("space-1").unwrap().is_empty());
        // 重复关闭是页不存在，而非 Unauthorized。
        assert_eq!(
            reg.agent_close_page("space-1", "p1", "agent-a", 1),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn agent_cannot_close_user_protected_or_foreign_page() {
        let mut reg = registry();
        reg.open_space("space-2", "agent-b").unwrap();
        let user_page = reg
            .register_page("space-1", "p-user", PageOrigin::UserOpened)
            .unwrap();
        let agent_page = reg
            .register_page("space-1", "p-agent", PageOrigin::AgentOpened)
            .unwrap();

        // 用户页：即使 Space 绑定 agent-a 也不可关闭。
        assert_eq!(
            reg.agent_close_page("space-1", user_page.page_id(), "agent-a", user_page.epoch()),
            Err(EngineError::Unauthorized)
        );
        // 同 Space 内但非绑定 Agent 也不能关闭 Agent 页。
        assert_eq!(
            reg.agent_close_page(
                "space-1",
                agent_page.page_id(),
                "agent-b",
                agent_page.epoch()
            ),
            Err(EngineError::Unauthorized)
        );
        // 跨 Space 的页因存在性检查失败得 InvalidPrecondition。
        assert_eq!(
            reg.agent_close_page("space-2", "p-agent", "agent-b", 1),
            Err(EngineError::InvalidPrecondition)
        );
        // 绑定 Agent 用错误 epoch 得 StaleLease（epoch 优先于权限）。
        assert_eq!(
            reg.agent_close_page("space-1", "p-agent", "agent-a", 2),
            Err(EngineError::StaleLease)
        );
        assert_eq!(reg.page_count(), 2);
        assert_eq!(
            reg.agent_close_page("space-1", "p-agent", "agent-a", 1),
            Ok(())
        );
        assert_eq!(reg.page_count(), 1);
    }

    #[test]
    fn release_to_user_bumps_epoch_and_invalidates_old_handle() {
        let mut reg = registry();
        let original = reg
            .register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        let released = reg
            .release_to_user("space-1", "p1", "agent-a", original.epoch())
            .unwrap();
        assert_eq!(released.owner(), &PageOwner::User);
        assert!(released.is_protected());
        assert_eq!(released.epoch(), 2);
        assert_eq!(released.page_id(), original.page_id());
        assert_eq!(released.space_id(), "space-1");

        // 旧 epoch 在权限检查之前即被拒绝。
        assert_eq!(
            reg.release_to_user("space-1", "p1", "agent-a", 1),
            Err(EngineError::StaleLease)
        );
        assert_eq!(
            reg.agent_close_page("space-1", "p1", "agent-a", 1),
            Err(EngineError::StaleLease)
        );
        assert_eq!(
            reg.user_close_page("space-1", "p1", 1),
            Err(EngineError::StaleLease)
        );
        // 已是用户页，Agent 持新 epoch 也不能接管或关闭。
        assert_eq!(
            reg.release_to_user("space-1", "p1", "agent-a", 2),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            reg.agent_close_page("space-1", "p1", "agent-a", 2),
            Err(EngineError::Unauthorized)
        );
        // 用户持当前 epoch 可关闭。
        assert_eq!(reg.user_close_page("space-1", "p1", 2), Ok(()));
        assert_eq!(reg.page_count(), 0);
    }

    #[test]
    fn release_to_user_checks_preconditions_in_fixed_order() {
        let mut reg = registry();
        reg.open_space("space-2", "agent-b").unwrap();
        reg.register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        reg.register_page("space-1", "p-user", PageOrigin::UserOpened)
            .unwrap();

        // 存在性优先于 epoch 与权限。
        assert_eq!(
            reg.release_to_user("space-1", "missing", "agent-x", 99),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            reg.release_to_user("space-2", "p1", "agent-a", 1),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            reg.release_to_user("nope", "p1", "agent-b", 7),
            Err(EngineError::InvalidPrecondition)
        );
        // epoch 优先于权限：错误 Agent + 错误 epoch 得 StaleLease。
        assert_eq!(
            reg.release_to_user("space-1", "p1", "agent-b", 7),
            Err(EngineError::StaleLease)
        );
        assert_eq!(
            reg.release_to_user("space-1", "p1", "agent-b", 1),
            Err(EngineError::Unauthorized)
        );
        // 用户页 + 错误 epoch 仍先得 StaleLease；正确 epoch 才得 Unauthorized。
        assert_eq!(
            reg.release_to_user("space-1", "p-user", "agent-a", 9),
            Err(EngineError::StaleLease)
        );
        assert_eq!(
            reg.release_to_user("space-1", "p-user", "agent-a", 1),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn release_epoch_overflow_is_resource_exhausted_without_mutation() {
        let mut reg = registry();
        reg.register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        // 夹具内部直接构造饱和 epoch，以覆盖 checked_add 溢出分支。
        reg.page_mut("space-1", "p1").unwrap().epoch = u64::MAX;

        assert_eq!(
            reg.release_to_user("space-1", "p1", "agent-a", u64::MAX),
            Err(EngineError::ResourceExhausted)
        );
        let stored = reg.page("space-1", "p1").unwrap();
        assert_eq!(stored.epoch, u64::MAX);
        assert_eq!(stored.owner, agent_owner("agent-a"));
        assert!(!stored.protected);
    }

    #[test]
    fn user_can_close_any_page_with_current_epoch() {
        let mut reg = registry();
        let user_page = reg
            .register_page("space-1", "p-u", PageOrigin::UserOpened)
            .unwrap();
        let agent_page = reg
            .register_page("space-1", "p-a", PageOrigin::AgentOpened)
            .unwrap();
        let unknown_page = reg
            .register_page("space-1", "p-x", PageOrigin::UnknownSource)
            .unwrap();

        assert_eq!(
            reg.user_close_page("space-1", user_page.page_id(), user_page.epoch()),
            Ok(())
        );
        assert_eq!(
            reg.user_close_page("space-1", agent_page.page_id(), agent_page.epoch()),
            Ok(())
        );
        assert_eq!(
            reg.user_close_page("space-1", unknown_page.page_id(), unknown_page.epoch()),
            Ok(())
        );
        assert_eq!(reg.page_count(), 0);

        // 重复关闭 / 未知页 / 未知 Space 均为 InvalidPrecondition。
        assert_eq!(
            reg.user_close_page("space-1", "p-u", 1),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            reg.user_close_page("nope", "p-u", 1),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn pages_in_space_are_sorted_and_reflect_current_state() {
        let mut reg = registry();
        reg.register_page("space-1", "p-c", PageOrigin::UnknownSource)
            .unwrap();
        reg.register_page("space-1", "p-a", PageOrigin::AgentOpened)
            .unwrap();
        reg.register_page("space-1", "p-b", PageOrigin::UserOpened)
            .unwrap();
        reg.register_page("space-1", "p-d", PageOrigin::AgentOpened)
            .unwrap();
        reg.release_to_user("space-1", "p-d", "agent-a", 1).unwrap();

        let pages = reg.pages_in_space("space-1").unwrap();
        let ids: Vec<&str> = pages.iter().map(|p| p.page_id()).collect();
        assert_eq!(ids, vec!["p-a", "p-b", "p-c", "p-d"]);
        assert_eq!(pages[0].owner(), &agent_owner("agent-a"));
        assert!(!pages[0].is_protected());
        assert_eq!(pages[1].owner(), &PageOwner::User);
        assert!(pages[1].is_protected());
        assert_eq!(pages[1].epoch(), 1);
        assert_eq!(pages[2].owner(), &PageOwner::User);
        assert!(pages[2].is_protected());
        assert_eq!(pages[3].owner(), &PageOwner::User);
        assert!(pages[3].is_protected());
        assert_eq!(pages[3].epoch(), 2);

        assert_eq!(
            reg.pages_in_space("nope").err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            reg.space_agent("nope").err(),
            Some(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn removed_page_id_may_be_registered_again_with_fresh_epoch() {
        let mut reg = registry();
        reg.register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        reg.release_to_user("space-1", "p1", "agent-a", 1).unwrap();
        reg.user_close_page("space-1", "p1", 2).unwrap();

        let again = reg
            .register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        assert_eq!(again.epoch(), 1);
        assert_eq!(again.owner(), &agent_owner("agent-a"));
        assert!(!again.is_protected());
        // 旧 epoch 2 对新登记（epoch 1）是 StaleLease。
        assert_eq!(
            reg.user_close_page("space-1", "p1", 2),
            Err(EngineError::StaleLease)
        );
    }

    #[test]
    fn counts_track_spaces_and_pages() {
        let mut reg = SpaceRegistry::new();
        assert!(reg.is_empty());
        assert_eq!(reg.space_count(), 0);
        assert_eq!(reg.page_count(), 0);

        reg.open_space("space-1", "agent-a").unwrap();
        reg.open_space("space-2", "agent-b").unwrap();
        assert!(!reg.is_empty());
        assert_eq!(reg.space_count(), 2);
        assert_eq!(reg.page_count(), 0);

        reg.register_page("space-1", "p1", PageOrigin::AgentOpened)
            .unwrap();
        reg.register_page("space-2", "p2", PageOrigin::UserOpened)
            .unwrap();
        assert_eq!(reg.page_count(), 2);

        reg.user_close_page("space-1", "p1", 1).unwrap();
        assert_eq!(reg.page_count(), 1);
        assert_eq!(reg.pages_in_space("space-1").unwrap().len(), 0);
        assert_eq!(reg.pages_in_space("space-2").unwrap().len(), 1);
    }
}
