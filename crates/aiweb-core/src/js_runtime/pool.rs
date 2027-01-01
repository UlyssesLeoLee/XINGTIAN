//! Bounded warm pool of pre-handshaked `JsWorkerHandle` instances.

use super::{JsWorkerHandle, RuntimeManagerConfig};

/// A bounded warm pool of ready-to-use external JS runtime workers.
///
/// Pool capacity is `config.pool_capacity.max(1)`. Dropping the pool drops all
/// idle handles, which kill and reap their child processes.
pub struct JsRuntimePool {
    config: RuntimeManagerConfig,
    idle: Vec<JsWorkerHandle>,
}

impl JsRuntimePool {
    /// Creates an initially empty warm pool with the given configuration.
    pub fn new(config: RuntimeManagerConfig) -> Self {
        Self {
            config,
            idle: Vec::new(),
        }
    }

    /// Effective pool capacity (`pool_capacity.max(1)`).
    pub fn capacity(&self) -> usize {
        self.config.pool_capacity.max(1)
    }

    /// Number of currently idle workers held in the pool.
    pub fn idle_count(&self) -> usize {
        self.idle.len()
    }

    /// Spawns healthy workers until `idle` reaches `min(target_idle, capacity)`.
    ///
    /// Returns the resulting idle count. If a spawn fails midway, returns `Err`
    /// and keeps already-spawned workers in the pool.
    pub fn prewarm(&mut self, target_idle: usize) -> Result<usize, String> {
        let target = target_idle.min(self.capacity());
        while self.idle.len() < target {
            let worker = JsWorkerHandle::spawn(&self.config)?;
            self.idle.push(worker);
        }
        Ok(self.idle.len())
    }

    /// Acquires a warm worker from the idle set (ping-verified within 1s), or
    /// spawns a fresh worker if the pool is empty.
    pub fn acquire(&mut self) -> Result<JsWorkerHandle, String> {
        while let Some(mut worker) = self.idle.pop() {
            if worker.is_alive() && worker.ping(1_000).is_ok() {
                return Ok(worker);
            }
            drop(worker);
        }
        JsWorkerHandle::spawn(&self.config)
    }

    /// Returns a healthy worker to the idle set if capacity allows; otherwise
    /// drops it (killing its child process). Unhealthy workers are never pooled.
    pub fn release(&mut self, worker: JsWorkerHandle) {
        if worker.is_healthy() && self.idle.len() < self.capacity() {
            self.idle.push(worker);
        }
    }
}
