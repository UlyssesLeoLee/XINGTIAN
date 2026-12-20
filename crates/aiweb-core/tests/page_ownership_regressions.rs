//! 页面归属与 Space 工作区登记回归红测（P3-06，page ownership fixture）。
//!
//! 受控进程内夹具（controlled in-process fixture）：不是真实浏览器 Space / Profile /
//! Cookie / 登录态隔离，也不是真实页签控制或关闭能力；页面分开 ≠ 账号 / Cookie / 会话隔离。
//! 全部断言确定性，不依赖时钟、线程、随机数、网络或文件系统。
//!
//! Acceptance boundary: this is a controlled in-process fixture only; it is NOT
//! protocol, browser, sandbox, storage, or network acceptance evidence.

use aiweb_core::page_ownership::{PageOrigin, PageOwner, SpaceRegistry};
use aiweb_core::EngineError;

fn agent_owner(name: &str) -> PageOwner {
    PageOwner::Agent(name.to_string())
}

#[test]
fn red_p3_06_unknown_source_page_is_user_owned_and_protected() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();

    let page = reg
        .register_page("space-1", "p-unknown", PageOrigin::UnknownSource)
        .unwrap();
    assert_eq!(page.owner(), &PageOwner::User);
    assert!(page.is_protected());
    assert_eq!(page.epoch(), 1);
    assert_eq!(page.space_id(), "space-1");
    assert_eq!(page.page_id(), "p-unknown");

    // Agent 既不能关闭也不能接管来源未知的页面。
    assert_eq!(
        reg.agent_close_page("space-1", "p-unknown", "agent-a", 1),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        reg.release_to_user("space-1", "p-unknown", "agent-a", 1),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(reg.page_count(), 1);
    assert_eq!(reg.pages_in_space("space-1").unwrap().len(), 1);

    // 用户持当前 epoch 可以关闭。
    assert_eq!(reg.user_close_page("space-1", "p-unknown", 1), Ok(()));
    assert_eq!(reg.page_count(), 0);
}

#[test]
fn red_p3_06_agent_cannot_close_user_page() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    let user_page = reg
        .register_page("space-1", "p-user", PageOrigin::UserOpened)
        .unwrap();
    assert_eq!(user_page.owner(), &PageOwner::User);
    assert!(user_page.is_protected());

    // 即便是该 Space 绑定的 Agent 也不能关闭用户页。
    assert_eq!(
        reg.agent_close_page("space-1", "p-user", "agent-a", user_page.epoch()),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(reg.page_count(), 1);
    assert_eq!(
        reg.pages_in_space("space-1").unwrap()[0].page_id(),
        "p-user"
    );

    // Agent 主动交出的页面在 release 后同样受保护，Agent 不能再关闭。
    let agent_page = reg
        .register_page("space-1", "p-agent", PageOrigin::AgentOpened)
        .unwrap();
    let released = reg
        .release_to_user("space-1", "p-agent", "agent-a", agent_page.epoch())
        .unwrap();
    assert_eq!(released.owner(), &PageOwner::User);
    assert!(released.is_protected());
    assert_eq!(
        reg.agent_close_page("space-1", "p-agent", "agent-a", released.epoch()),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(reg.page_count(), 2);

    // 用户自己可以关闭这两页。
    assert_eq!(
        reg.user_close_page("space-1", "p-user", user_page.epoch()),
        Ok(())
    );
    assert_eq!(
        reg.user_close_page("space-1", "p-agent", released.epoch()),
        Ok(())
    );
    assert_eq!(reg.page_count(), 0);
}

#[test]
fn red_p3_06_agent_cannot_release_other_agents_page() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    reg.open_space("space-2", "agent-b").unwrap();
    reg.register_page("space-1", "p-a", PageOrigin::AgentOpened)
        .unwrap();
    reg.register_page("space-2", "p-b", PageOrigin::AgentOpened)
        .unwrap();

    // agent-b 不能接管或关闭 space-1 里 agent-a 的页面。
    assert_eq!(
        reg.release_to_user("space-1", "p-a", "agent-b", 1),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        reg.agent_close_page("space-1", "p-a", "agent-b", 1),
        Err(EngineError::Unauthorized)
    );
    // agent-a 也不能接管或关闭 space-2 中 agent-b 的页面（同 Space 但非归属 Agent → Unauthorized）。
    assert_eq!(
        reg.release_to_user("space-2", "p-b", "agent-a", 1),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        reg.agent_close_page("space-2", "p-b", "agent-a", 1),
        Err(EngineError::Unauthorized)
    );
    // 传错 space_id（页存在但属于另一个 Space）→ InvalidPrecondition。
    assert_eq!(
        reg.release_to_user("space-1", "p-b", "agent-b", 1),
        Err(EngineError::InvalidPrecondition)
    );

    // 原页面未被改动。
    let pages = reg.pages_in_space("space-1").unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].page_id(), "p-a");
    assert_eq!(pages[0].owner(), &agent_owner("agent-a"));
    assert_eq!(pages[0].epoch(), 1);
    assert!(!pages[0].is_protected());
    assert_eq!(reg.page_count(), 2);
}

#[test]
fn red_p3_06_release_increments_epoch_and_invalidates_old_handle() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    let old_handle = reg
        .register_page("space-1", "p1", PageOrigin::AgentOpened)
        .unwrap();
    assert_eq!(old_handle.epoch(), 1);

    let new_handle = reg
        .release_to_user("space-1", "p1", "agent-a", old_handle.epoch())
        .unwrap();
    assert_eq!(new_handle.epoch(), 2);
    assert_eq!(new_handle.owner(), &PageOwner::User);
    assert!(new_handle.is_protected());
    assert_eq!(new_handle.page_id(), old_handle.page_id());
    assert_eq!(new_handle.space_id(), old_handle.space_id());
    assert_ne!(new_handle, old_handle);

    // 存储状态也已更新到新 epoch。
    let pages = reg.pages_in_space("space-1").unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].epoch(), 2);
    assert_eq!(pages[0].owner(), &PageOwner::User);
    assert!(pages[0].is_protected());

    // 旧 epoch 的任何操作（即使参数权限本来合法）都得 StaleLease。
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
    // 状态未因旧 epoch 调用而改变。
    assert_eq!(reg.page_count(), 1);
    assert_eq!(reg.pages_in_space("space-1").unwrap()[0].epoch(), 2);

    // 新 epoch 下 Agent 也不得再接管或关闭（已是用户页），用户可关闭。
    assert_eq!(
        reg.release_to_user("space-1", "p1", "agent-a", 2),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        reg.agent_close_page("space-1", "p1", "agent-a", 2),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(reg.user_close_page("space-1", "p1", 2), Ok(()));
    assert_eq!(reg.page_count(), 0);
}

#[test]
fn red_p3_06_duplicate_page_across_spaces_conflict() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    reg.open_space("space-2", "agent-b").unwrap();
    let first = reg
        .register_page("space-1", "shared", PageOrigin::AgentOpened)
        .unwrap();
    assert_eq!(first.page_id(), "shared");

    // 跨 Space 重复 page_id → Conflict，且不登记到第二个 Space。
    assert_eq!(
        reg.register_page("space-2", "shared", PageOrigin::AgentOpened),
        Err(EngineError::Conflict)
    );
    // 同 Space 重复 → Conflict。
    assert_eq!(
        reg.register_page("space-1", "shared", PageOrigin::UserOpened),
        Err(EngineError::Conflict)
    );
    // 冲突不改变既有登记。
    assert_eq!(reg.page_count(), 1);
    assert_eq!(reg.pages_in_space("space-1").unwrap().len(), 1);
    assert!(reg.pages_in_space("space-2").unwrap().is_empty());
    let pages = reg.pages_in_space("space-1").unwrap();
    assert_eq!(pages[0].owner(), &agent_owner("agent-a"));
    assert_eq!(pages[0].epoch(), 1);
    assert!(!pages[0].is_protected());

    // 不同 page_id 在各自 Space 内可正常登记。
    assert!(reg
        .register_page("space-2", "other", PageOrigin::AgentOpened)
        .is_ok());
    assert_eq!(reg.page_count(), 2);
}

#[test]
fn red_p3_06_unknown_space_or_page_rejected() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    reg.register_page("space-1", "p1", PageOrigin::AgentOpened)
        .unwrap();

    // 未知 Space。
    assert_eq!(
        reg.register_page("missing", "p1", PageOrigin::AgentOpened),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.register_page("missing", "p2", PageOrigin::AgentOpened),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.pages_in_space("missing").err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.space_agent("missing").err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.release_to_user("missing", "p1", "agent-a", 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.agent_close_page("missing", "p1", "agent-a", 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.user_close_page("missing", "p1", 1),
        Err(EngineError::InvalidPrecondition)
    );

    // 已知 Space 但未知 page。
    assert_eq!(
        reg.release_to_user("space-1", "missing", "agent-a", 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.agent_close_page("space-1", "missing", "agent-a", 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.user_close_page("space-1", "missing", 1),
        Err(EngineError::InvalidPrecondition)
    );

    // 非法标识符（空 / 含空白）。
    assert_eq!(
        reg.register_page("space-1", "  ", PageOrigin::AgentOpened),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.register_page("space-1", "has space", PageOrigin::AgentOpened),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.open_space("space 2", "agent-b"),
        Err(EngineError::InvalidPrecondition)
    );

    // 既有登记保持不变。
    assert_eq!(reg.space_count(), 1);
    assert_eq!(reg.page_count(), 1);
    assert_eq!(reg.space_agent("space-1"), Ok("agent-a"));
}

#[test]
fn red_p3_06_user_close_requires_current_epoch() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    let agent_page = reg
        .register_page("space-1", "p-agent", PageOrigin::AgentOpened)
        .unwrap();
    let user_page = reg
        .register_page("space-1", "p-user", PageOrigin::UserOpened)
        .unwrap();

    // 当前 epoch 才能关闭；旧或伪造 epoch 一律 StaleLease 且不改状态。
    for stale in [0, 2, 99, u64::MAX] {
        assert_eq!(
            reg.user_close_page("space-1", "p-agent", stale),
            Err(EngineError::StaleLease)
        );
        assert_eq!(
            reg.user_close_page("space-1", "p-user", stale),
            Err(EngineError::StaleLease)
        );
    }
    assert_eq!(reg.page_count(), 2);

    // release 之后旧 epoch 不可关闭，必须用新 epoch。
    let released = reg
        .release_to_user("space-1", "p-agent", "agent-a", agent_page.epoch())
        .unwrap();
    assert_eq!(released.epoch(), 2);
    assert_eq!(
        reg.user_close_page("space-1", "p-agent", agent_page.epoch()),
        Err(EngineError::StaleLease)
    );
    assert_eq!(reg.page_count(), 2);
    assert_eq!(
        reg.user_close_page("space-1", "p-agent", released.epoch()),
        Ok(())
    );
    assert_eq!(reg.page_count(), 1);

    // 用户页持当前 epoch 1 可关闭；关闭后再关是页不存在。
    assert_eq!(
        reg.user_close_page("space-1", "p-user", user_page.epoch()),
        Ok(())
    );
    assert_eq!(
        reg.user_close_page("space-1", "p-user", user_page.epoch()),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(reg.page_count(), 0);
}

#[test]
fn red_p3_06_pages_in_space_sorted_deterministic() {
    let mut forward = SpaceRegistry::new();
    forward.open_space("space-1", "agent-a").unwrap();
    forward.open_space("space-2", "agent-b").unwrap();
    for (id, origin) in [
        ("p-c", PageOrigin::UnknownSource),
        ("p-a", PageOrigin::AgentOpened),
        ("p-d", PageOrigin::UserOpened),
        ("p-b", PageOrigin::AgentOpened),
    ] {
        forward.register_page("space-1", id, origin).unwrap();
    }

    // 相反插入顺序得到相同结果。
    let mut backward = SpaceRegistry::new();
    backward.open_space("space-1", "agent-a").unwrap();
    backward.open_space("space-2", "agent-b").unwrap();
    for (id, origin) in [
        ("p-b", PageOrigin::AgentOpened),
        ("p-d", PageOrigin::UserOpened),
        ("p-a", PageOrigin::AgentOpened),
        ("p-c", PageOrigin::UnknownSource),
    ] {
        backward.register_page("space-1", id, origin).unwrap();
    }

    let ids_f: Vec<&str> = forward
        .pages_in_space("space-1")
        .unwrap()
        .iter()
        .map(|p| p.page_id())
        .collect();
    let ids_b: Vec<&str> = backward
        .pages_in_space("space-1")
        .unwrap()
        .iter()
        .map(|p| p.page_id())
        .collect();
    assert_eq!(ids_f, vec!["p-a", "p-b", "p-c", "p-d"]);
    assert_eq!(ids_f, ids_b);
    // 重复查询稳定。
    let again: Vec<&str> = forward
        .pages_in_space("space-1")
        .unwrap()
        .iter()
        .map(|p| p.page_id())
        .collect();
    assert_eq!(again, ids_f);

    // 句柄内容与登记顺序无关：p-a 是 Agent 页，p-c 是来源未知的用户页。
    let pages = forward.pages_in_space("space-1").unwrap();
    assert_eq!(pages[0].owner(), &agent_owner("agent-a"));
    assert!(!pages[0].is_protected());
    assert_eq!(pages[2].owner(), &PageOwner::User);
    assert!(pages[2].is_protected());
    assert_eq!(pages[3].owner(), &PageOwner::User);
    assert!(pages[3].is_protected());

    // 各 Space 独立返回，互不混入。
    assert!(forward.pages_in_space("space-2").unwrap().is_empty());
    forward
        .register_page("space-2", "p-z", PageOrigin::AgentOpened)
        .unwrap();
    let s2: Vec<&str> = forward
        .pages_in_space("space-2")
        .unwrap()
        .iter()
        .map(|p| p.page_id())
        .collect();
    assert_eq!(s2, vec!["p-z"]);
    assert_eq!(forward.pages_in_space("space-1").unwrap().len(), 4);
}

#[test]
fn red_p3_06_space_agent_bound_and_deterministic() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    reg.open_space("space-2", "agent-b").unwrap();

    // 绑定关系可查询；重复 open 不覆盖首个绑定。
    assert_eq!(reg.space_agent("space-1"), Ok("agent-a"));
    assert_eq!(reg.space_agent("space-2"), Ok("agent-b"));
    assert_eq!(
        reg.open_space("space-1", "agent-b"),
        Err(EngineError::Conflict)
    );
    assert_eq!(reg.space_agent("space-1"), Ok("agent-a"));
    assert_eq!(reg.space_count(), 2);

    // 每个 Space 的 AgentOpened 页面归属其绑定的 Agent。
    let p1 = reg
        .register_page("space-1", "p1", PageOrigin::AgentOpened)
        .unwrap();
    let p2 = reg
        .register_page("space-2", "p2", PageOrigin::AgentOpened)
        .unwrap();
    assert_eq!(p1.owner(), &agent_owner("agent-a"));
    assert_eq!(p2.owner(), &agent_owner("agent-b"));
    assert_eq!(p1.space_id(), "space-1");
    assert_eq!(p2.space_id(), "space-2");

    // 绑定 Agent 只能关闭自己 Space 内自己的页：space-1 的绑定是 agent-a。
    assert_eq!(
        reg.agent_close_page("space-1", "p1", "agent-b", p1.epoch()),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        reg.release_to_user("space-1", "p1", "agent-b", p1.epoch()),
        Err(EngineError::Unauthorized)
    );
    // space-2 的绑定是 agent-b，agent-a 不能操作 p2。
    assert_eq!(
        reg.agent_close_page("space-2", "p2", "agent-a", p2.epoch()),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(reg.page_count(), 2);

    // 各自绑定 Agent 可正常操作自己的页（结果确定性可复现）。
    assert_eq!(
        reg.agent_close_page("space-2", "p2", "agent-b", p2.epoch()),
        Ok(())
    );
    assert_eq!(
        reg.agent_close_page("space-1", "p1", "agent-a", p1.epoch()),
        Ok(())
    );
    assert_eq!(reg.page_count(), 0);
    assert!(reg.pages_in_space("space-1").unwrap().is_empty());
    assert!(reg.pages_in_space("space-2").unwrap().is_empty());

    // 非法参数不登记 Space。
    assert_eq!(
        reg.open_space("", "agent-c"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.open_space("space-3", " agent-c"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(reg.space_count(), 2);
    assert!(reg.space_agent("space-3").is_err());
}

#[test]
fn red_p3_06_removed_page_id_can_be_reregistered_with_fresh_epoch() {
    let mut reg = SpaceRegistry::new();
    reg.open_space("space-1", "agent-a").unwrap();
    reg.register_page("space-1", "p1", PageOrigin::AgentOpened)
        .unwrap();
    let released = reg.release_to_user("space-1", "p1", "agent-a", 1).unwrap();
    assert_eq!(released.epoch(), 2);
    reg.user_close_page("space-1", "p1", 2).unwrap();
    assert_eq!(reg.page_count(), 0);

    // 移除后不保留墓碑：重新登记视为全新页面，epoch 从 1 开始。
    let again = reg
        .register_page("space-1", "p1", PageOrigin::UnknownSource)
        .unwrap();
    assert_eq!(again.epoch(), 1);
    assert_eq!(again.owner(), &PageOwner::User);
    assert!(again.is_protected());
    // 旧 epoch 对新登记是 StaleLease；Agent 仍不能关闭受保护页。
    assert_eq!(
        reg.user_close_page("space-1", "p1", 2),
        Err(EngineError::StaleLease)
    );
    assert_eq!(
        reg.agent_close_page("space-1", "p1", "agent-a", 1),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(reg.user_close_page("space-1", "p1", 1), Ok(()));
    assert_eq!(reg.page_count(), 0);
}
