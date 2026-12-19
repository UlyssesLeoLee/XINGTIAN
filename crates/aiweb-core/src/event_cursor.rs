//! Multi-stream cursor fixture: envelope cursors only.
//! No cross-stream total order; fixture only, no SSE server and no network.
//! Do not implicitly mix an envelope with a global ordered single stream.
use crate::events::Event;
use crate::{EngineError, EngineResult};
use std::collections::{BTreeMap, HashMap, VecDeque};

pub type StreamId = String;
pub type Seq = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorEnvelope {
    pub subscription_id: String,
    pub tenant: String,
    pub scope_hash: u64,
    pub policy_revision: u64,
    pub event_epoch: u64,
    pub watermarks: BTreeMap<StreamId, Seq>,
    pub barriers: BTreeMap<StreamId, Seq>,
    pub issued_at: u64,
    pub expires_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CursorInvalidation {
    Unauthorized,
    PolicyChanged {
        expected: u64,
        actual: u64,
    },
    EpochChanged {
        expected: u64,
        actual: u64,
    },
    Expired,
    EventGap {
        stream_id: StreamId,
        watermark: Seq,
        earliest: Seq,
    },
    UnknownStream(StreamId),
}

impl From<CursorInvalidation> for EngineError {
    fn from(value: CursorInvalidation) -> Self {
        match value {
            CursorInvalidation::Unauthorized | CursorInvalidation::UnknownStream(_) => {
                EngineError::Unauthorized
            }
            CursorInvalidation::PolicyChanged { .. } => EngineError::StaleSnapshot,
            CursorInvalidation::EpochChanged { .. } => EngineError::Conflict,
            CursorInvalidation::Expired => EngineError::Expired,
            CursorInvalidation::EventGap { .. } => EngineError::EventGap,
        }
    }
}

fn scope_hash(scope: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in scope.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[derive(Debug)]
struct RetainedStream {
    tenant: String,
    scope_hash: u64,
    retained: VecDeque<Event>,
    next_seq: Seq,
}

impl RetainedStream {
    fn high(&self) -> Seq {
        self.next_seq - 1
    }

    fn earliest(&self) -> Seq {
        self.retained.front().map_or(self.next_seq, |e| e.seq)
    }
}

#[derive(Debug)]
pub struct Subscription {
    tenant: String,
    scope_hash: u64,
    policy_revision: u64,
    event_epoch: u64,
    cap: usize,
    ttl: u64,
    now: u64,
    next_subscription: u64,
    processed: BTreeMap<StreamId, Seq>,
    streams: BTreeMap<StreamId, RetainedStream>,
}

impl Subscription {
    pub fn new(
        tenant: &str,
        scope: &str,
        policy_revision: u64,
        event_epoch: u64,
        cap: usize,
    ) -> Self {
        Self {
            tenant: tenant.into(),
            scope_hash: scope_hash(scope),
            policy_revision,
            event_epoch,
            cap,
            ttl: 100,
            now: 0,
            next_subscription: 0,
            processed: BTreeMap::new(),
            streams: BTreeMap::new(),
        }
    }

    pub fn with_ttl(mut self, ttl: u64) -> Self {
        self.ttl = ttl;
        self
    }

    pub fn tick(&mut self, delta: u64) {
        self.now = self.now.saturating_add(delta);
    }

    pub fn set_policy_revision(&mut self, revision: u64) {
        self.policy_revision = revision;
    }

    pub fn set_event_epoch(&mut self, epoch: u64) {
        self.event_epoch = epoch;
    }

    /// Verify principal/scope before admitting a stream to the subscription.
    pub fn add_stream(&mut self, tenant: &str, scope: &str, stream_id: &str) -> EngineResult<()> {
        if tenant != self.tenant || scope_hash(scope) != self.scope_hash {
            return Err(EngineError::Unauthorized);
        }
        if self.streams.contains_key(stream_id) {
            return Err(EngineError::Conflict);
        }
        self.streams.insert(
            stream_id.into(),
            RetainedStream {
                tenant: tenant.into(),
                scope_hash: self.scope_hash,
                retained: VecDeque::new(),
                next_seq: 1,
            },
        );
        self.processed.insert(stream_id.into(), 0);
        Ok(())
    }

    /// Record an event. Returned seq is a notification, not an acknowledgement.
    pub fn emit(&mut self, stream_id: &str, message: &str) -> EngineResult<Seq> {
        if self.cap == 0 {
            return Err(EngineError::ResourceExhausted);
        }
        let stream = self
            .streams
            .get_mut(stream_id)
            .ok_or(EngineError::Unauthorized)?;
        let seq = stream.next_seq;
        stream.next_seq += 1;
        stream.retained.push_back(Event {
            seq,
            payload: message.into(),
        });
        while stream.retained.len() > self.cap {
            stream.retained.pop_front();
        }
        self.processed.entry(stream_id.into()).or_insert(0);
        Ok(seq)
    }

    /// Client advances only this stream's processed watermark after handling.
    pub fn ack(&mut self, stream_id: &str, seq: Seq) -> EngineResult<()> {
        let high = self
            .streams
            .get(stream_id)
            .ok_or(EngineError::Unauthorized)?
            .high();
        let current = self.processed.get(stream_id).copied().unwrap_or(0);
        if seq > high || seq < current {
            return Err(EngineError::InvalidPrecondition);
        }
        self.processed.insert(stream_id.into(), seq);
        Ok(())
    }

    pub fn high_watermark(&self, stream_id: &str) -> EngineResult<Seq> {
        Ok(self
            .streams
            .get(stream_id)
            .ok_or(EngineError::Unauthorized)?
            .high())
    }

    pub fn processed_watermark(&self, stream_id: &str) -> EngineResult<Seq> {
        self.processed
            .get(stream_id)
            .copied()
            .ok_or(EngineError::Unauthorized)
    }

    /// Snapshot barrier B per stream; never claims a global order across streams.
    pub fn issue_cursor(&mut self, tenant: &str, scope: &str) -> EngineResult<CursorEnvelope> {
        if tenant != self.tenant || scope_hash(scope) != self.scope_hash {
            return Err(EngineError::Unauthorized);
        }
        self.next_subscription += 1;
        Ok(CursorEnvelope {
            subscription_id: format!("sub-{}", self.next_subscription),
            tenant: self.tenant.clone(),
            scope_hash: self.scope_hash,
            policy_revision: self.policy_revision,
            event_epoch: self.event_epoch,
            watermarks: self.processed.clone(),
            barriers: self
                .streams
                .iter()
                .map(|(id, stream)| (id.clone(), stream.high()))
                .collect(),
            issued_at: self.now,
            expires_at: self.now.saturating_add(self.ttl),
        })
    }

    pub fn validate(&self, cursor: &CursorEnvelope) -> Result<(), CursorInvalidation> {
        if cursor.tenant != self.tenant || cursor.scope_hash != self.scope_hash {
            return Err(CursorInvalidation::Unauthorized);
        }
        if cursor.policy_revision != self.policy_revision {
            return Err(CursorInvalidation::PolicyChanged {
                expected: cursor.policy_revision,
                actual: self.policy_revision,
            });
        }
        if cursor.event_epoch != self.event_epoch {
            return Err(CursorInvalidation::EpochChanged {
                expected: cursor.event_epoch,
                actual: self.event_epoch,
            });
        }
        if self.now >= cursor.expires_at {
            return Err(CursorInvalidation::Expired);
        }
        for stream_id in cursor.watermarks.keys() {
            let stream = self
                .streams
                .get(stream_id)
                .ok_or_else(|| CursorInvalidation::UnknownStream(stream_id.clone()))?;
            if stream.tenant != self.tenant || stream.scope_hash != self.scope_hash {
                return Err(CursorInvalidation::Unauthorized);
            }
            let earliest = stream.earliest();
            if cursor.watermarks[stream_id].saturating_add(1) < earliest {
                return Err(CursorInvalidation::EventGap {
                    stream_id: stream_id.clone(),
                    watermark: cursor.watermarks[stream_id],
                    earliest,
                });
            }
        }
        Ok(())
    }

    /// Replay (watermark, current high] per stream; no cross-stream ordering.
    pub fn resume(&self, cursor: &CursorEnvelope) -> EngineResult<HashMap<StreamId, Vec<Event>>> {
        self.validate(cursor)?;
        let mut replay = HashMap::new();
        for (stream_id, watermark) in &cursor.watermarks {
            let stream = self
                .streams
                .get(stream_id)
                .ok_or(EngineError::Unauthorized)?;
            let earliest = stream.earliest();
            if watermark.saturating_add(1) < earliest {
                return Err(EngineError::EventGap);
            }
            if *watermark > stream.high() {
                return Err(EngineError::InvalidPrecondition);
            }
            // Replay is bounded by the per-stream barrier captured at issue time.
            // Events emitted after B belong to the live tail, not the replay
            // backlog; a cursor without a barrier for a subscribed stream is
            // rejected rather than silently replaying everything (DD §8.5.1).
            let barrier = *cursor
                .barriers
                .get(stream_id)
                .ok_or(EngineError::InvalidPrecondition)?;
            if barrier < *watermark {
                return Err(EngineError::InvalidPrecondition);
            }
            let events = stream
                .retained
                .iter()
                .filter(|event| event.seq > *watermark && event.seq <= barrier)
                .cloned()
                .collect();
            replay.insert(stream_id.clone(), events);
        }
        Ok(replay)
    }

    /// Scope-limited full resync after EVENT_GAP: rebuild client state from an
    /// authoritative snapshot and start live tail after a fresh barrier.
    pub fn full_resync(&mut self, tenant: &str, scope: &str) -> EngineResult<CursorEnvelope> {
        let mut cursor = self.issue_cursor(tenant, scope)?;
        cursor.watermarks = cursor.barriers.clone();
        Ok(cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscription() -> Subscription {
        let mut sub = Subscription::new("tenant-A", "scope-1", 1, 7, 8);
        sub.add_stream("tenant-A", "scope-1", "page").unwrap();
        sub.add_stream("tenant-A", "scope-1", "net").unwrap();
        sub
    }

    #[test]
    fn per_stream_watermarks_are_independent() {
        let mut sub = subscription();
        for _ in 0..3 {
            sub.emit("page", "p").unwrap();
        }
        sub.emit("net", "n").unwrap();
        sub.ack("page", 2).unwrap();
        let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
        assert_eq!(cursor.watermarks["page"], 2);
        assert_eq!(cursor.watermarks["net"], 0);
        assert_eq!(cursor.barriers["page"], 3);
        assert_eq!(cursor.barriers["net"], 1);
        let replay = sub.resume(&cursor).unwrap();
        assert_eq!(replay["page"].len(), 1);
        assert_eq!(replay["page"][0].seq, 3);
        assert_eq!(replay["net"].len(), 1);
    }

    #[test]
    fn retained_eviction_is_a_per_stream_gap() {
        let mut sub = Subscription::new("tenant-A", "scope-1", 1, 7, 1);
        sub.add_stream("tenant-A", "scope-1", "page").unwrap();
        sub.add_stream("tenant-A", "scope-1", "net").unwrap();
        let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
        for _ in 0..3 {
            sub.emit("page", "p").unwrap();
        }
        sub.emit("net", "n").unwrap();
        assert_eq!(
            sub.validate(&cursor),
            Err(CursorInvalidation::EventGap {
                stream_id: "page".into(),
                watermark: 0,
                earliest: 3,
            })
        );
        assert_eq!(sub.resume(&cursor), Err(EngineError::EventGap));
        let fresh = sub.full_resync("tenant-A", "scope-1").unwrap();
        assert_ne!(fresh.subscription_id, cursor.subscription_id);
        assert_eq!(fresh.watermarks["page"], 3);
        assert!(sub.resume(&fresh).unwrap()["page"].is_empty());
    }

    #[test]
    fn scope_policy_epoch_and_expiry_are_rejected() {
        let mut sub = subscription();
        sub.emit("page", "p").unwrap();
        let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
        let mut forged = cursor.clone();
        forged.tenant = "tenant-B".into();
        assert_eq!(sub.resume(&forged), Err(EngineError::Unauthorized));
        forged = cursor.clone();
        forged.scope_hash += 1;
        assert_eq!(sub.resume(&forged), Err(EngineError::Unauthorized));
        assert_eq!(
            sub.issue_cursor("tenant-A", "scope-2"),
            Err(EngineError::Unauthorized)
        );
        sub.set_policy_revision(2);
        assert_eq!(sub.resume(&cursor), Err(EngineError::StaleSnapshot));
        sub.set_policy_revision(1);
        sub.set_event_epoch(8);
        assert_eq!(sub.resume(&cursor), Err(EngineError::Conflict));
        sub.set_event_epoch(7);
        sub.tick(100);
        assert_eq!(sub.resume(&cursor), Err(EngineError::Expired));
    }

    #[test]
    fn notification_is_not_a_processed_watermark() {
        let mut sub = subscription();
        let mut notified = 0;
        for _ in 0..3 {
            notified = sub.emit("page", "p").unwrap();
        }
        assert_eq!(notified, 3);
        assert_eq!(sub.high_watermark("page"), Ok(3));
        assert_eq!(sub.processed_watermark("page"), Ok(0));
        let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
        assert_eq!(cursor.watermarks["page"], 0);
        assert_eq!(sub.resume(&cursor).unwrap()["page"].len(), 3);
    }
}
