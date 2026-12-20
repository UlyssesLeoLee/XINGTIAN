//! Integration red tests for P3-01: A2A Agent Card manifest fixture.
//!
//! Controlled in-process fixture only: no network, no threads, no randomness,
//! no filesystem, no clock. It is NOT an A2A protocol implementation, NOT a
//! network discovery/registry, does not issue any network/DNS/HTTP request, and
//! is NOT browser/compatibility/security/protocol acceptance. The card `url`
//! is metadata validated only; nothing is ever fetched.
//!
//! Acceptance boundary: controlled in-process fixture only; it is NOT protocol,
//! browser, sandbox, storage, or network acceptance evidence.
use aiweb_core::agent_card::{AgentCard, AgentSkill, CardRegistry};
use aiweb_core::EngineError;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|x| x.to_string()).collect()
}

fn skill(id: &str) -> AgentSkill {
    AgentSkill::new(
        id,
        &format!("Skill {id}"),
        "does fixture work",
        strings(&["fixture"]),
        strings(&["text"]),
        strings(&["text"]),
    )
    .unwrap()
}

/// Full-argument card constructor that returns the validation result.
#[allow(clippy::too_many_arguments)]
fn try_card_with(
    name: &str,
    description: &str,
    version: &str,
    url: &str,
    protocol_version: &str,
    capabilities: &[&str],
    input_modes: Vec<String>,
    output_modes: Vec<String>,
    skills: Vec<AgentSkill>,
) -> Result<AgentCard, EngineError> {
    AgentCard::new(
        name,
        description,
        version,
        url,
        protocol_version,
        capabilities,
        input_modes,
        output_modes,
        skills,
    )
}

/// Valid-card fixture with default description, URL, protocol version and modes.
fn card(name: &str, version: &str, caps: &[&str], skills: Vec<AgentSkill>) -> AgentCard {
    try_card_with(
        name,
        "fixture card",
        version,
        "https://agents.example.test/card",
        "0.3",
        caps,
        strings(&["text"]),
        strings(&["text"]),
        skills,
    )
    .unwrap()
}

/// Red test 1: malformed card metadata fails closed with InvalidPrecondition.
#[test]
fn red_p3_01_malformed_card_rejected() {
    let good_skill = || vec![skill("s1")];

    // Blank name.
    assert_eq!(
        try_card_with(
            "",
            "d",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            good_skill()
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        try_card_with(
            "   ",
            "d",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            good_skill()
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Blank description.
    assert_eq!(
        try_card_with(
            "agent",
            "",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            good_skill()
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        try_card_with(
            "agent",
            " \t ",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            good_skill()
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Gap / semver / malformed versions.
    for bad_version in ["1.2.3", "1.0.0", "", "1", "v1.0", "1.x", " 1.0", "65536.0"] {
        assert_eq!(
            try_card_with(
                "agent",
                "d",
                bad_version,
                "https://example.test",
                "0.3",
                &["render"],
                strings(&["text"]),
                strings(&["text"]),
                good_skill()
            ),
            Err(EngineError::InvalidPrecondition),
            "version should be rejected: {bad_version:?}"
        );
    }
    assert_eq!(
        try_card_with(
            "agent",
            "d",
            "1.0",
            "https://example.test",
            "0.3.1",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            good_skill()
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Malformed URLs.
    assert_eq!(
        try_card_with(
            "agent",
            "d",
            "1.0",
            "example.test/card",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            good_skill()
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Sanity: the same shape with valid metadata succeeds.
    assert!(card("agent", "1.0", &["render"], good_skill()).name() == "agent");
}

/// Red test 2: non-http(s) schemes, empty hosts, userinfo, fragments and
/// whitespace in the URL are rejected; the URL is metadata only.
#[test]
fn red_p3_01_invalid_url_schemes_rejected() {
    let bad_urls = [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "data:text/plain;base64,aGk=",
        "ftp://example.test/card",
        "ws://example.test/card",
        "HTTP://example.test/card",
        "http://",
        "https://",
        "http:///card",
        "https://?x=1",
        "http://user:pass@example.test/card",
        "http://example.test/card#section",
        "https://example.test/card#",
        "http://exam ple.test",
        "http://example.test/\n",
        " http://example.test",
    ];
    for url in bad_urls {
        let result = try_card_with(
            "agent",
            "d",
            "1.0",
            url,
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            vec![skill("s1")],
        );
        assert_eq!(
            result,
            Err(EngineError::InvalidPrecondition),
            "url should be rejected: {url:?}"
        );
    }
    let ok = try_card_with(
        "agent",
        "d",
        "1.0",
        "https://agents.example.test/agent/card?rev=2",
        "0.3",
        &["render"],
        strings(&["text"]),
        strings(&["text"]),
        vec![skill("s1")],
    )
    .unwrap();
    assert_eq!(ok.url(), "https://agents.example.test/agent/card?rev=2");
}

/// Red test 3: unknown capabilities never pass silently; blank capability
/// queries are invalid preconditions.
#[test]
fn red_p3_01_unknown_capability_fail_closed() {
    let c = card("agent", "1.0", &["render", "click"], vec![skill("s1")]);
    assert_eq!(c.require("render"), Ok(()));
    assert_eq!(c.require("click"), Ok(()));
    assert_eq!(c.require("download"), Err(EngineError::UnsupportedFeature));
    assert_eq!(c.require("Render"), Err(EngineError::UnsupportedFeature));
    assert_eq!(c.require(" render "), Err(EngineError::UnsupportedFeature));
    assert_eq!(c.require(""), Err(EngineError::InvalidPrecondition));
    assert_eq!(c.require("   "), Err(EngineError::InvalidPrecondition));
    assert!(!c.supports("download"));
    assert!(!c.supports("Render"));
    assert!(c.supports("render"));
}

/// Red test 4: duplicate skill ids and duplicate card identities are Conflict.
#[test]
fn red_p3_01_duplicate_skill_and_card_conflict() {
    // Duplicate skill ids inside one card (including after trim).
    assert_eq!(
        try_card_with(
            "agent",
            "fixture card",
            "1.0",
            "https://agents.example.test/card",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            vec![skill("s1"), skill("s1")],
        ),
        Err(EngineError::Conflict)
    );
    let trimmed_dup_a = AgentSkill::new(
        "dup",
        "a",
        "d",
        strings(&[]),
        strings(&["text"]),
        strings(&["text"]),
    )
    .unwrap();
    let trimmed_dup_b = AgentSkill::new(
        " dup ",
        "b",
        "d",
        strings(&[]),
        strings(&["text"]),
        strings(&["text"]),
    )
    .unwrap();
    assert_eq!(
        try_card_with(
            "agent",
            "fixture card",
            "1.0",
            "https://agents.example.test/card",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            vec![trimmed_dup_a, trimmed_dup_b],
        ),
        Err(EngineError::Conflict)
    );

    // Registry identity is (name, version).
    let mut reg = CardRegistry::new();
    reg.register(card("agent", "1.0", &["render"], vec![skill("s1")]))
        .unwrap();
    let dup_identity = card(" agent ", "1.0", &["click"], vec![skill("s2")]);
    assert_eq!(reg.register(dup_identity), Err(EngineError::Conflict));
    assert_eq!(reg.len(), 1);

    // Same name with a different version, and same version under another name,
    // are distinct identities.
    reg.register(card("agent", "1.1", &["render"], vec![skill("s1")]))
        .unwrap();
    reg.register(card("other", "1.0", &["render"], vec![skill("s1")]))
        .unwrap();
    assert_eq!(reg.len(), 3);
}

/// Red test 5: canonical JSON is deterministic, ordered, and escapes quotes,
/// backslashes, tabs, newlines and other control characters.
#[test]
fn red_p3_01_canonical_json_deterministic_and_escaped() {
    let tricky = AgentSkill::new(
        "s1",
        "Say \"hi\"",
        "back\\slash",
        strings(&["t\"1", "t\\2"]),
        strings(&["text"]),
        strings(&["text", "bytes"]),
    )
    .unwrap();
    let raw_desc = "quote\" backslash\\ newline\n tab\t cr\r bell\u{07} nul\u{00} end";
    let c = try_card_with(
        "Card \"X\" \\ Y",
        raw_desc,
        "2.1",
        "https://example.test/card?q=\"x\"",
        "0.3",
        &["zeta", "alpha", "zeta", "mid"],
        strings(&["text"]),
        strings(&["text", "bytes"]),
        vec![tricky],
    )
    .unwrap();

    let first = c.to_json();
    let second = c.to_json();
    assert_eq!(first.as_bytes(), second.as_bytes());

    // Escapes present; raw control characters absent.
    assert!(first.contains(r#""name":"Card \"X\" \\ Y""#));
    assert!(first.contains(r#"quote\" backslash\\ newline\n tab\t cr\r bell\u0007 nul\u0000 end"#));
    assert!(first.contains(r#""name":"Say \"hi\"""#));
    assert!(first.contains(r#""description":"back\\slash""#));
    assert!(first.contains(r#""tags":["t\"1","t\\2"]"#));
    for ctrl in ['\n', '\t', '\r', '\u{07}', '\u{00}'] {
        assert!(!first.contains(ctrl), "raw control char leaked: {ctrl:?}");
    }

    // Fixed key order at the top level and inside each skill.
    let top_keys = [
        "\"name\":",
        "\"description\":",
        "\"version\":",
        "\"url\":",
        "\"protocol_version\":",
        "\"capabilities\":",
        "\"default_input_modes\":",
        "\"default_output_modes\":",
        "\"skills\":",
    ];
    let mut cursor = 0;
    for key in top_keys {
        let pos = first[cursor..].find(key).expect("key present") + cursor;
        assert!(pos >= cursor, "key out of order: {key}");
        cursor = pos + key.len();
    }
    // Capabilities are sorted and deduplicated in JSON.
    assert!(first.contains(r#""capabilities":["alpha","mid","zeta"]"#));
    let skill_json = r#"{"id":"s1","name":"Say \"hi\"","description":"back\\slash","tags":["t\"1","t\\2"],"input_modes":["text"],"output_modes":["text","bytes"]}"#;
    assert!(first.contains(skill_json));
    assert!(first.starts_with('{') && first.ends_with('}'));
}

/// Red test 6: skill discovery is sorted deterministically and independent of
/// registration order; unknown skills return an empty vector.
#[test]
fn red_p3_01_skill_discovery_sorted_deterministic() {
    let build = |name: &str, version: &str, skills: Vec<AgentSkill>| {
        card(name, version, &["render"], skills)
    };

    let mut forward = CardRegistry::new();
    forward
        .register(build("gamma", "1.0", vec![skill("shared")]))
        .unwrap();
    forward
        .register(build(
            "alpha",
            "2.0",
            vec![skill("shared"), skill("only-a")],
        ))
        .unwrap();
    forward
        .register(build("alpha", "1.0", vec![skill("shared")]))
        .unwrap();
    forward
        .register(build("beta", "1.0", vec![skill("other")]))
        .unwrap();

    let mut reverse = CardRegistry::new();
    reverse
        .register(build("beta", "1.0", vec![skill("other")]))
        .unwrap();
    reverse
        .register(build("alpha", "1.0", vec![skill("shared")]))
        .unwrap();
    reverse
        .register(build(
            "alpha",
            "2.0",
            vec![skill("shared"), skill("only-a")],
        ))
        .unwrap();
    reverse
        .register(build("gamma", "1.0", vec![skill("shared")]))
        .unwrap();

    let summarize = |reg: &CardRegistry, id: &str| -> Vec<(String, String)> {
        reg.find_by_skill(id)
            .into_iter()
            .map(|c| (c.name().to_string(), c.version().to_string()))
            .collect()
    };
    let expected = vec![
        ("alpha".to_string(), "1.0".to_string()),
        ("alpha".to_string(), "2.0".to_string()),
        ("gamma".to_string(), "1.0".to_string()),
    ];
    assert_eq!(summarize(&forward, "shared"), expected);
    assert_eq!(summarize(&reverse, "shared"), expected);
    assert_eq!(
        summarize(&forward, "only-a"),
        vec![("alpha".to_string(), "2.0".to_string())]
    );
    // Unknown / case-mismatched / blank skill ids: empty, never an error.
    assert!(forward.find_by_skill("missing").is_empty());
    assert!(forward.find_by_skill("Shared").is_empty());
    assert!(forward.find_by_skill("").is_empty());
}

/// Red test 7: empty skills and empty/blank mode lists are rejected.
#[test]
fn red_p3_01_empty_skills_and_modes_rejected() {
    // No skills at all.
    assert_eq!(
        try_card_with(
            "agent",
            "fixture card",
            "1.0",
            "https://agents.example.test/card",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&["text"]),
            vec![],
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Empty or blank default input modes.
    assert_eq!(
        try_card_with(
            "agent",
            "d",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&[]),
            strings(&["text"]),
            vec![skill("s1")]
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        try_card_with(
            "agent",
            "d",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&["text", "  "]),
            strings(&["text"]),
            vec![skill("s1")]
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Empty or blank default output modes.
    assert_eq!(
        try_card_with(
            "agent",
            "d",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&[]),
            vec![skill("s1")]
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        try_card_with(
            "agent",
            "d",
            "1.0",
            "https://example.test",
            "0.3",
            &["render"],
            strings(&["text"]),
            strings(&[""]),
            vec![skill("s1")]
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Skill-level empty/blank modes.
    assert_eq!(
        AgentSkill::new(
            "s1",
            "n",
            "d",
            strings(&[]),
            strings(&[]),
            strings(&["text"])
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        AgentSkill::new(
            "s1",
            "n",
            "d",
            strings(&[]),
            strings(&["text"]),
            strings(&[" "])
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Empty capability entries are also invalid preconditions.
    assert_eq!(
        try_card_with(
            "agent",
            "fixture card",
            "1.0",
            "https://agents.example.test/card",
            "0.3",
            &["render", ""],
            strings(&["text"]),
            strings(&["text"]),
            vec![skill("s1")],
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        try_card_with(
            "agent",
            "fixture card",
            "1.0",
            "https://agents.example.test/card",
            "0.3",
            &["   "],
            strings(&["text"]),
            strings(&["text"]),
            vec![skill("s1")],
        ),
        Err(EngineError::InvalidPrecondition)
    );
}

/// Red test 8: capability storage is sorted and deduplicated regardless of
/// input order; lookup is exact and case-sensitive.
#[test]
fn red_p3_01_capabilities_sorted_deduped() {
    let a = card(
        "agent",
        "1.0",
        &["stream", "render", " stream ", "click", "render"],
        vec![skill("s1")],
    );
    let b = card(
        "agent",
        "1.0",
        &["click", "render", "stream"],
        vec![skill("s1")],
    );
    let caps: Vec<&str> = a.capabilities().iter().map(String::as_str).collect();
    assert_eq!(caps, vec!["click", "render", "stream"]);
    assert_eq!(a.capabilities(), b.capabilities());
    assert_eq!(a.to_json(), b.to_json());
    assert!(a.supports("click"));
    assert!(!a.supports("Click"));
    assert!(!a.supports(" stream "));
}
