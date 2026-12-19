//! Audit trail controlled in-process fixture (WP P2-08).
//!
//! This is a deterministic, in-memory semantic model ONLY. It is NOT a
//! production audit system, NOT a logging service, NOT durable storage, and
//! NOT a compliance or security certification: no clock, no threads, no
//! randomness, no network and no filesystem are involved.
//!
//! The fixture models four properties at the semantic level:
//! 1. Default redaction: sensitive header/field names and bearer/basic values
//!    are replaced with `[REDACTED]`, overlong values are truncated with a
//!    `[TRUNCATED]` marker, and empty values stay empty.
//! 2. Bounded retention with explicit drop accounting: a full log evicts the
//!    oldest record (FIFO) and always increments `dropped`; nothing is ever
//!    silently discarded, and `seq` never rewinds or gets reused.
//! 3. Tenant-isolated queries: `records(tenant)` only ever returns the retained
//!    records of that tenant; an empty or whitespace-only tenant is rejected
//!    with `EngineError::Unauthorized`.
//! 4. Tamper-evident hash chain: every record stores `prev_hash` and `hash`
//!    computed with FNV-1a (64-bit), so editing a retained record is detected
//!    by `verify_chain` as `EngineError::Conflict`.
//!
//! Hash rule (FNV-1a 64-bit, offset basis `14695981039346656037`, prime
//! `1099511628211`, each fed byte XORs then multiplies wrapping):
//! - `prev_hash` as 8 little-endian bytes;
//! - `seq` as 8 little-endian bytes;
//! - `tenant`, `actor`, `kind` each as an 8-byte little-endian length prefix
//!   followed by the UTF-8 bytes;
//! - the field count as 8 little-endian bytes;
//! - then each field in ascending key byte order as an 8-byte little-endian
//!   key length, key bytes, 8-byte little-endian value length, value bytes.
//!
//! `prev_hash` of the very first record is `0`. When the oldest record is
//! evicted, the new head keeps the evicted chain tail's hash as its anchor.
use crate::{EngineError, EngineResult};
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;

/// Replacement text for redacted values.
pub const REDACTED: &str = "[REDACTED]";
/// Suffix marker appended after truncating an overlong value.
pub const TRUNCATED: &str = "[TRUNCATED]";
/// Maximum retained value length in characters before truncation.
pub const MAX_VALUE_LEN: usize = 256;

const FNV1A_OFFSET_BASIS: u64 = 14695981039346656037;
const FNV1A_PRIME: u64 = 1099511628211;

/// Lowercase key markers that mark a field as sensitive (exact or substring).
const SENSITIVE_KEY_MARKERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "token",
    "secret",
    "password",
    "passwd",
    "api-key",
    "api_key",
    "apikey",
    "x-api-key",
    "credential",
];

/// Default-deny redactor for audit field keys and values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Redactor;

impl Redactor {
    /// True when the lowercased key equals or contains any sensitive marker.
    pub fn is_sensitive_key(key: &str) -> bool {
        let lower = key.to_ascii_lowercase();
        SENSITIVE_KEY_MARKERS
            .iter()
            .any(|marker| lower == *marker || lower.contains(marker))
    }

    /// Redact/truncate a single value according to its key.
    ///
    /// Rules, applied in order:
    /// 1. sensitive key -> `[REDACTED]`;
    /// 2. empty value stays empty;
    /// 3. trimmed, lowercased value starting with `bearer ` or `basic ` ->
    ///    `[REDACTED]` (even under a non-sensitive key);
    /// 4. more than 256 characters -> first 256 characters + `[TRUNCATED]`;
    /// 5. otherwise the value is kept verbatim.
    pub fn redact_value(key: &str, value: &str) -> String {
        if Self::is_sensitive_key(key) {
            return REDACTED.into();
        }
        if value.is_empty() {
            return String::new();
        }
        let trimmed = value.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("bearer ") || lower.starts_with("basic ") {
            return REDACTED.into();
        }
        if value.chars().count() > MAX_VALUE_LEN {
            let mut out: String = value.chars().take(MAX_VALUE_LEN).collect();
            out.push_str(TRUNCATED);
            return out;
        }
        value.into()
    }

    /// Redact a slice of key/value pairs into a sorted field map.
    ///
    /// Later entries with an identical key override earlier ones.
    pub fn redact_fields(fields: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (key, value) in fields {
            out.insert((*key).into(), Self::redact_value(key, value));
        }
        out
    }
}

fn fnv1a_feed(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(FNV1A_PRIME);
    }
}

fn fnv1a_feed_str(hash: &mut u64, value: &str) {
    fnv1a_feed(hash, &(value.len() as u64).to_le_bytes());
    fnv1a_feed(hash, value.as_bytes());
}

fn compute_hash(
    prev_hash: u64,
    seq: u64,
    tenant: &str,
    actor: &str,
    kind: &str,
    fields: &BTreeMap<String, String>,
) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    fnv1a_feed(&mut hash, &prev_hash.to_le_bytes());
    fnv1a_feed(&mut hash, &seq.to_le_bytes());
    fnv1a_feed_str(&mut hash, tenant);
    fnv1a_feed_str(&mut hash, actor);
    fnv1a_feed_str(&mut hash, kind);
    fnv1a_feed(&mut hash, &(fields.len() as u64).to_le_bytes());
    for (key, value) in fields {
        fnv1a_feed_str(&mut hash, key);
        fnv1a_feed_str(&mut hash, value);
    }
    hash
}

fn push_json_escaped(out: &mut String, raw: &str) {
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Immutable retained audit record. Fields are private so the only way to
/// create one is through `AuditLog::append`, which always redacts first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEvent {
    seq: u64,
    tenant: String,
    actor: String,
    kind: String,
    fields: BTreeMap<String, String>,
    prev_hash: u64,
    hash: u64,
}

impl AuditEvent {
    /// Monotonic sequence number assigned at append time (starts at 1).
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Tenant that owns this record.
    pub fn tenant(&self) -> &str {
        &self.tenant
    }

    /// Actor that produced this record.
    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// Event kind label.
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// Redacted, sorted field map.
    pub fn fields(&self) -> &BTreeMap<String, String> {
        &self.fields
    }

    /// Redacted value for `key`, if present.
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields.get(key).map(String::as_str)
    }

    /// Hash of the chain predecessor (0 for the first record ever appended).
    pub fn prev_hash(&self) -> u64 {
        self.prev_hash
    }

    /// Stored FNV-1a chain hash of this record.
    pub fn hash(&self) -> u64 {
        self.hash
    }
}

/// Bounded, tenant-isolated, hash-chained audit log fixture.
#[derive(Clone, Debug)]
pub struct AuditLog {
    capacity: usize,
    records: VecDeque<AuditEvent>,
    next_seq: u64,
    dropped: u64,
    last_hash: u64,
}

impl AuditLog {
    /// Create a log retaining at most `capacity` records. `capacity == 0` is
    /// rejected with `EngineError::InvalidPrecondition`.
    pub fn new(capacity: usize) -> EngineResult<Self> {
        if capacity == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self {
            capacity,
            records: VecDeque::new(),
            next_seq: 1,
            dropped: 0,
            last_hash: 0,
        })
    }

    /// Append a record after validation and redaction.
    ///
    /// - Empty or whitespace-only `tenant`/`actor`/`kind` -> `InvalidPrecondition`.
    /// - Any field key that is empty or whitespace-only -> `InvalidPrecondition`.
    /// - Duplicate field keys: the later value overrides the earlier one.
    /// - Values are redacted/truncated before storage; the raw input is never kept.
    /// - When full, the oldest record is evicted and `dropped` increments by one.
    /// - Returns the assigned `seq` (monotonic from 1, never reused).
    pub fn append(
        &mut self,
        tenant: &str,
        actor: &str,
        kind: &str,
        fields: &[(&str, &str)],
    ) -> EngineResult<u64> {
        if tenant.trim().is_empty() || actor.trim().is_empty() || kind.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if fields.iter().any(|(key, _)| key.trim().is_empty()) {
            return Err(EngineError::InvalidPrecondition);
        }
        let redacted = Redactor::redact_fields(fields);
        let seq = self.next_seq;
        let prev_hash = self.last_hash;
        let hash = compute_hash(prev_hash, seq, tenant, actor, kind, &redacted);
        if self.records.len() == self.capacity {
            self.records.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.records.push_back(AuditEvent {
            seq,
            tenant: tenant.into(),
            actor: actor.into(),
            kind: kind.into(),
            fields: redacted,
            prev_hash,
            hash,
        });
        self.next_seq = seq.saturating_add(1);
        self.last_hash = hash;
        Ok(seq)
    }

    /// Number of retained records.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// True when no record is retained.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Total number of records evicted due to capacity (never silent).
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Maximum number of retained records.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Retained records belonging to `tenant`, in ascending `seq` order.
    ///
    /// An empty or whitespace-only tenant is rejected with `Unauthorized`;
    /// records of other tenants are never included.
    pub fn records(&self, tenant: &str) -> EngineResult<Vec<&AuditEvent>> {
        if tenant.trim().is_empty() {
            return Err(EngineError::Unauthorized);
        }
        Ok(self
            .records
            .iter()
            .filter(|record| record.tenant == tenant)
            .collect())
    }

    /// Recompute the whole retained chain and compare every stored hash.
    ///
    /// The first retained record's `prev_hash` acts as the anchor (0 for a
    /// never-evicted log, or the evicted tail's hash after eviction). Any
    /// field, hash or linkage mismatch returns `EngineError::Conflict`.
    pub fn verify_chain(&self) -> EngineResult<()> {
        let mut anchor = 0u64;
        let mut is_first = true;
        for record in &self.records {
            if !is_first && record.prev_hash != anchor {
                return Err(EngineError::Conflict);
            }
            let expected = compute_hash(
                record.prev_hash,
                record.seq,
                &record.tenant,
                &record.actor,
                &record.kind,
                &record.fields,
            );
            if record.hash != expected {
                return Err(EngineError::Conflict);
            }
            anchor = record.hash;
            is_first = false;
        }
        Ok(())
    }

    /// Export retained records as JSON Lines (one object per record, `\n`
    /// terminated). Object key order is fixed: `seq`, `tenant`, `actor`,
    /// `kind`, `fields` (keys in ascending order).
    pub fn export_jsonl(&self) -> String {
        let mut out = String::new();
        for record in &self.records {
            out.push_str("{\"seq\":");
            let _ = write!(out, "{}", record.seq);
            out.push_str(",\"tenant\":");
            push_json_escaped(&mut out, &record.tenant);
            out.push_str(",\"actor\":");
            push_json_escaped(&mut out, &record.actor);
            out.push_str(",\"kind\":");
            push_json_escaped(&mut out, &record.kind);
            out.push_str(",\"fields\":{");
            for (index, (key, value)) in record.fields.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                push_json_escaped(&mut out, key);
                out.push(':');
                push_json_escaped(&mut out, value);
            }
            out.push_str("}}\n");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_keys_are_redacted_case_insensitively() {
        assert!(Redactor::is_sensitive_key("Authorization"));
        assert!(Redactor::is_sensitive_key("Proxy-Authorization"));
        assert!(Redactor::is_sensitive_key("Cookie"));
        assert!(Redactor::is_sensitive_key("Set-Cookie"));
        assert!(Redactor::is_sensitive_key("X-Api-Key"));
        assert!(Redactor::is_sensitive_key("my_access_token"));
        assert!(Redactor::is_sensitive_key("client_secret"));
        assert!(Redactor::is_sensitive_key("db_password"));
        assert!(Redactor::is_sensitive_key("passwd"));
        assert!(Redactor::is_sensitive_key("apikey"));
        assert!(Redactor::is_sensitive_key("credential_id"));
        assert!(!Redactor::is_sensitive_key("user-agent"));
        assert!(!Redactor::is_sensitive_key("status"));

        let mut log = AuditLog::new(8).unwrap();
        log.append(
            "t1",
            "bot",
            "net.request",
            &[
                ("Authorization", "Bearer sk-live-123"),
                ("cookie", "sid=abc"),
                ("x-api-key", "k-9"),
                ("status", "200"),
            ],
        )
        .unwrap();
        let recs = log.records("t1").unwrap();
        assert_eq!(recs[0].field("Authorization"), Some(REDACTED));
        assert_eq!(recs[0].field("cookie"), Some(REDACTED));
        assert_eq!(recs[0].field("x-api-key"), Some(REDACTED));
        assert_eq!(recs[0].field("status"), Some("200"));
        let dump = log.export_jsonl();
        assert!(!dump.contains("sk-live-123"));
        assert!(!dump.contains("sid=abc"));
        assert!(!dump.contains("k-9"));
    }

    #[test]
    fn bearer_basic_truncation_and_empty_values() {
        assert_eq!(
            Redactor::redact_value("note", "  BeArEr abc.def"),
            REDACTED.to_string()
        );
        assert_eq!(
            Redactor::redact_value("note", "basic dXNlcjpwYXNz"),
            REDACTED
        );
        assert_eq!(Redactor::redact_value("note", "bearerless"), "bearerless");
        assert_eq!(Redactor::redact_value("note", ""), "");
        let long = "x".repeat(300);
        let red = Redactor::redact_value("note", &long);
        assert_eq!(red.chars().count(), MAX_VALUE_LEN + TRUNCATED.len());
        assert!(red.ends_with(TRUNCATED));
        assert_eq!(
            Redactor::redact_value("note", &"y".repeat(256)),
            "y".repeat(256)
        );
        // Multi-byte chars are counted as characters, not bytes.
        let wide = "é".repeat(257);
        let red_wide = Redactor::redact_value("note", &wide);
        assert!(red_wide.starts_with(&"é".repeat(256)));
        assert!(red_wide.ends_with(TRUNCATED));
    }

    #[test]
    fn tampering_is_detected_as_conflict() {
        let mut log = AuditLog::new(4).unwrap();
        log.append("t1", "bot", "a", &[("k", "v1")]).unwrap();
        log.append("t1", "bot", "b", &[("k", "v2")]).unwrap();
        log.append("t1", "bot", "c", &[("k", "v3")]).unwrap();
        assert_eq!(log.verify_chain(), Ok(()));

        let mut field_tampered = log.clone();
        field_tampered.records[1]
            .fields
            .insert("k".into(), "evil".into());
        assert_eq!(field_tampered.verify_chain(), Err(EngineError::Conflict));

        let mut hash_tampered = log.clone();
        hash_tampered.records[2].hash ^= 1;
        assert_eq!(hash_tampered.verify_chain(), Err(EngineError::Conflict));

        let mut tenant_tampered = log.clone();
        tenant_tampered.records[0].tenant = "t2".into();
        assert_eq!(tenant_tampered.verify_chain(), Err(EngineError::Conflict));

        let mut prev_tampered = log.clone();
        prev_tampered.records[1].prev_hash = 42;
        assert_eq!(prev_tampered.verify_chain(), Err(EngineError::Conflict));

        assert_eq!(log.verify_chain(), Ok(()));
    }

    #[test]
    fn duplicate_keys_last_wins_and_invalid_inputs_rejected() {
        let mut log = AuditLog::new(4).unwrap();
        let seq = log
            .append("t1", "bot", "k", &[("a", "first"), ("a", "second")])
            .unwrap();
        assert_eq!(seq, 1);
        let recs = log.records("t1").unwrap();
        assert_eq!(recs[0].field("a"), Some("second"));
        assert_eq!(recs[0].fields().len(), 1);

        let before = log.len();
        assert_eq!(
            log.append("", "bot", "k", &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            log.append("   ", "bot", "k", &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            log.append("t1", "", "k", &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            log.append("t1", "bot", " ", &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            log.append("t1", "bot", "k", &[("", "v")]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            log.append("t1", "bot", "k", &[(" ", "v")]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(log.len(), before);
        // Rejected appends must not consume a sequence number.
        assert_eq!(log.append("t1", "bot", "k", &[]).unwrap(), 2);
        assert_eq!(
            AuditLog::new(0).unwrap_err(),
            EngineError::InvalidPrecondition
        );
    }

    #[test]
    fn eviction_counts_drops_and_keeps_chain_anchor() {
        let mut log = AuditLog::new(2).unwrap();
        assert!(log.is_empty());
        assert_eq!(log.verify_chain(), Ok(()));
        assert_eq!(log.export_jsonl(), "");
        assert_eq!(log.capacity(), 2);
        for i in 0..5 {
            let seq = log
                .append("t1", "bot", "evt", &[("i", &i.to_string())])
                .unwrap();
            assert_eq!(seq, i + 1);
        }
        assert_eq!(log.len(), 2);
        assert_eq!(log.dropped(), 3);
        let seqs: Vec<u64> = log.records("t1").unwrap().iter().map(|r| r.seq()).collect();
        assert_eq!(seqs, vec![4, 5]);
        log.verify_chain().unwrap();
        // The retained head keeps the evicted tail's hash as its anchor.
        let head = log.records("t1").unwrap()[0].clone();
        assert_ne!(head.prev_hash(), 0);
        assert_eq!(log.records("t1").unwrap()[1].prev_hash(), head.hash());

        let mut tampered = log.clone();
        tampered.records[0].prev_hash ^= 1;
        assert_eq!(tampered.verify_chain(), Err(EngineError::Conflict));
    }

    #[test]
    fn tenant_isolation_and_jsonl_escaping() {
        let mut log = AuditLog::new(8).unwrap();
        log.append("t1", "bot", "k", &[("say", "a\"b\\c\nd\re\tf\u{1}")])
            .unwrap();
        log.append("t2", "other", "k", &[("say", "secret-of-t2")])
            .unwrap();
        log.append("t1", "bot", "k2", &[("z", "1"), ("a", "2")])
            .unwrap();

        let t1 = log.records("t1").unwrap();
        assert_eq!(t1.len(), 2);
        assert!(t1.iter().all(|r| r.tenant() == "t1"));
        assert!(log
            .records("t2")
            .unwrap()
            .iter()
            .all(|r| r.tenant() == "t2"));
        assert!(log.records("t3").unwrap().is_empty());
        assert_eq!(log.records(""), Err(EngineError::Unauthorized));
        assert_eq!(log.records("  "), Err(EngineError::Unauthorized));

        let dump = log.export_jsonl();
        assert_eq!(dump.lines().count(), log.len());
        assert!(dump.ends_with('\n'));
        assert!(dump.contains("\"say\":\"a\\\"b\\\\c\\nd\\re\\tf\\u0001\""));
        assert!(dump.contains("\"fields\":{\"a\":\"2\",\"z\":\"1\"}"));
        assert!(dump.contains("{\"seq\":2,\"tenant\":\"t2\",\"actor\":\"other\",\"kind\":\"k\",\"fields\":{\"say\":\"secret-of-t2\"}}"));
        assert!(dump.lines().all(|l| l.starts_with("{\"seq\":")));
        assert_eq!(log.verify_chain(), Ok(()));
    }

    #[test]
    fn hash_is_deterministic_and_sensitive_to_every_component() {
        let base = compute_hash(
            0,
            1,
            "t",
            "a",
            "k",
            &BTreeMap::from([("x".into(), "y".into())]),
        );
        assert_eq!(
            base,
            compute_hash(
                0,
                1,
                "t",
                "a",
                "k",
                &BTreeMap::from([("x".into(), "y".into())])
            )
        );
        assert_ne!(
            base,
            compute_hash(
                0,
                2,
                "t",
                "a",
                "k",
                &BTreeMap::from([("x".into(), "y".into())])
            )
        );
        assert_ne!(
            base,
            compute_hash(
                0,
                1,
                "t2",
                "a",
                "k",
                &BTreeMap::from([("x".into(), "y".into())])
            )
        );
        assert_ne!(
            base,
            compute_hash(
                1,
                1,
                "t",
                "a",
                "k",
                &BTreeMap::from([("x".into(), "y".into())])
            )
        );
        // Length-prefixing keeps boundary-shifted inputs distinct.
        let one = compute_hash(0, 1, "ab", "c", "k", &BTreeMap::new());
        let two = compute_hash(0, 1, "a", "bc", "k", &BTreeMap::new());
        assert_ne!(one, two);
        let mut log = AuditLog::new(4).unwrap();
        assert_eq!(log.append("t", "a", "k", &[("x", "y")]).unwrap(), 1);
        let rec = log.records("t").unwrap()[0].clone();
        assert_eq!(rec.prev_hash(), 0);
        assert_eq!(rec.hash(), base);
    }
}
