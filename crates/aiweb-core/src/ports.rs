//! Port contracts only; fixture adapter injectable; not a live OS/network boundary.
//!
//! Dependency direction (BD §3): api/bridge and application depend on these
//! traits; engine adapters implement them. No concrete adapter module is
//! referenced here, so types/ports never depend back on implementations (RISK-06).

use crate::types::{BootId, ContextId, Generation, PageId, TaskId, UtcTime, VersionVector};
use crate::EngineResult;

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait TaskStore {
    type Task;
    fn insert(&mut self, task: Self::Task) -> EngineResult<()>;
    fn get(&self, id: &TaskId) -> EngineResult<Option<Self::Task>>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait EffectStore {
    type Effect;
    fn record(&mut self, task: &TaskId, effect: Self::Effect) -> EngineResult<()>;
    fn read(&self, task: &TaskId) -> EngineResult<Vec<Self::Effect>>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait PagePort {
    type Snapshot;
    fn snapshot(&self, page: &PageId, version: &VersionVector) -> EngineResult<Self::Snapshot>;
    fn generation(&self, page: &PageId) -> EngineResult<Generation>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait WebEngineFactory {
    type Engine;
    fn create(&self, context: &ContextId) -> EngineResult<Self::Engine>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait PolicyEvaluator {
    fn allows(&self, subject: &str, operation: &str, context: &ContextId) -> EngineResult<bool>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait NetworkBroker {
    type Request;
    type Response;
    fn dispatch(&mut self, request: Self::Request) -> EngineResult<Self::Response>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait SandboxExecutor {
    type Command;
    type Output;
    fn execute(&mut self, command: Self::Command) -> EngineResult<Self::Output>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait Clock {
    fn boot_id(&self) -> &BootId;
    fn now(&self) -> EngineResult<UtcTime>;
}

/// Port contract only; fixture adapter injectable; not a live OS/network boundary.
pub trait EvidenceWriter {
    fn write(&mut self, record: &str) -> EngineResult<()>;
}
