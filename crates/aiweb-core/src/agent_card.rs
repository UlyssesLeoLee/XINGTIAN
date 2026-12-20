//! 受控进程内夹具（controlled in-process fixture）：A2A Agent Card 清单元数据校验。
//!
//! 范围与边界：
//! - 本模块**不是** A2A 协议实现，**不是** 网络发现或注册中心，不做任何网络/DNS/HTTP 请求，
//!   不发起任何连接；产物不构成浏览器、兼容性、安全或协议验收证据。
//! - Acceptance boundary: this is a controlled in-process fixture only; it is NOT
//!   protocol, browser, sandbox, storage, or network acceptance evidence.
//! - `url` 仅作元数据校验（scheme 必须为 `http://` 或 `https://`，host 非空，
//!   拒绝空白/控制字符、userinfo `@` 与 fragment `#`），绝不解析或访问。
//! - 仅使用 `std`；确定性：无时钟、无线程、无随机、无网络、无文件系统。
//!
//! 校验与检查顺序（`AgentCard::new`）：
//! 1. `name`、`description` trim 后非空，否则 `InvalidPrecondition`；
//! 2. `version`、`protocol_version` 必须严格为 `<十进制>.<十进制>`（恰好一个点，
//!    两段非空且仅 ASCII 数字，各自可解析为 `u16`；无空白、无 `v` 前缀、无前导符号，
//!    溢出拒绝），否则 `InvalidPrecondition`；
//! 3. `url`：scheme（小写精确 `http://` 或 `https://`）→ 非空 → 无空白/控制字符 →
//!    无 `@` → 无 `#` → host（至首个 `/` 或 `?`）非空，否则 `InvalidPrecondition`；
//! 4. `capabilities`：每项 trim 后非空，否则 `InvalidPrecondition`；trim 后存入
//!    `BTreeSet` 去重并排序（取向：去重而非拒绝重复项），匹配区分大小写；
//! 5. `default_input_modes`、`default_output_modes` 列表非空且每项 trim 后非空，
//!    否则 `InvalidPrecondition`；
//! 6. `skills` 非空，否则 `InvalidPrecondition`；skill id 重复（按 trim 后比较）→ `Conflict`。
//!    每个 `AgentSkill` 已由其构造函数校验。
//!
//! `AgentSkill::new` 校验顺序：`id` → `name` → `description`（trim 后非空）→ `tags`
//! （可空；每项 trim 后非空；trim 后重复 → `InvalidPrecondition`）→ `input_modes` →
//! `output_modes`（非空且每项 trim 后非空）。所有字符串保存 trim 后的值，仅 `version`、
//! `protocol_version`、`url` 保留原样。

use std::collections::BTreeSet;

use crate::{EngineError, EngineResult};

fn trimmed_non_empty(value: &str) -> EngineResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(trimmed.to_string())
}

fn trimmed_modes(modes: &[String]) -> EngineResult<Vec<String>> {
    if modes.is_empty() {
        return Err(EngineError::InvalidPrecondition);
    }
    let mut out = Vec::with_capacity(modes.len());
    for mode in modes {
        out.push(trimmed_non_empty(mode)?);
    }
    Ok(out)
}

fn valid_version(value: &str) -> bool {
    let mut parts = value.split('.');
    let (Some(major), Some(minor), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    fn segment(part: &str) -> bool {
        !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) && part.parse::<u16>().is_ok()
    }
    segment(major) && segment(minor)
}

fn validate_url(url: &str) -> EngineResult<()> {
    let rest = if let Some(rest) = url.strip_prefix("http://") {
        rest
    } else if let Some(rest) = url.strip_prefix("https://") {
        rest
    } else {
        return Err(EngineError::InvalidPrecondition);
    };
    if rest.is_empty()
        || rest.chars().any(|c| c.is_whitespace() || c.is_control())
        || rest.contains('@')
        || rest.contains('#')
    {
        return Err(EngineError::InvalidPrecondition);
    }
    let host_end = rest.find(['/', '?']).unwrap_or(rest.len());
    if rest[..host_end].is_empty() {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(())
}

fn push_escaped(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_string_array(out: &mut String, values: &[String]) {
    out.push('[');
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        push_escaped(out, value);
    }
    out.push(']');
}

/// A single skill advertised by an Agent Card. Fields are private so the
/// construction invariants (non-empty trimmed strings, unique tags) hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSkill {
    id: String,
    name: String,
    description: String,
    tags: Vec<String>,
    input_modes: Vec<String>,
    output_modes: Vec<String>,
}

impl AgentSkill {
    pub fn new(
        id: &str,
        name: &str,
        description: &str,
        tags: Vec<String>,
        input_modes: Vec<String>,
        output_modes: Vec<String>,
    ) -> EngineResult<Self> {
        let id = trimmed_non_empty(id)?;
        let name = trimmed_non_empty(name)?;
        let description = trimmed_non_empty(description)?;
        let mut seen_tags = BTreeSet::new();
        let mut clean_tags = Vec::with_capacity(tags.len());
        for tag in &tags {
            let clean = trimmed_non_empty(tag)?;
            if !seen_tags.insert(clean.clone()) {
                return Err(EngineError::InvalidPrecondition);
            }
            clean_tags.push(clean);
        }
        let input_modes = trimmed_modes(&input_modes)?;
        let output_modes = trimmed_modes(&output_modes)?;
        Ok(Self {
            id,
            name,
            description,
            tags: clean_tags,
            input_modes,
            output_modes,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    pub fn input_modes(&self) -> &[String] {
        &self.input_modes
    }

    pub fn output_modes(&self) -> &[String] {
        &self.output_modes
    }
}

/// Validated Agent Card metadata descriptor. Construct only via [`AgentCard::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentCard {
    name: String,
    description: String,
    version: String,
    url: String,
    protocol_version: String,
    capabilities: BTreeSet<String>,
    default_input_modes: Vec<String>,
    default_output_modes: Vec<String>,
    skills: Vec<AgentSkill>,
}

impl AgentCard {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: &str,
        description: &str,
        version: &str,
        url: &str,
        protocol_version: &str,
        capabilities: &[&str],
        default_input_modes: Vec<String>,
        default_output_modes: Vec<String>,
        skills: Vec<AgentSkill>,
    ) -> EngineResult<Self> {
        let name = trimmed_non_empty(name)?;
        let description = trimmed_non_empty(description)?;
        if !valid_version(version) || !valid_version(protocol_version) {
            return Err(EngineError::InvalidPrecondition);
        }
        validate_url(url)?;
        let mut caps = BTreeSet::new();
        for capability in capabilities {
            caps.insert(trimmed_non_empty(capability)?);
        }
        let default_input_modes = trimmed_modes(&default_input_modes)?;
        let default_output_modes = trimmed_modes(&default_output_modes)?;
        if skills.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let mut skill_ids = BTreeSet::new();
        for skill in &skills {
            if !skill_ids.insert(skill.id.as_str()) {
                return Err(EngineError::Conflict);
            }
        }
        Ok(Self {
            name,
            description,
            version: version.to_string(),
            url: url.to_string(),
            protocol_version: protocol_version.to_string(),
            capabilities: caps,
            default_input_modes,
            default_output_modes,
            skills,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn protocol_version(&self) -> &str {
        &self.protocol_version
    }

    pub fn capabilities(&self) -> &BTreeSet<String> {
        &self.capabilities
    }

    pub fn default_input_modes(&self) -> &[String] {
        &self.default_input_modes
    }

    pub fn default_output_modes(&self) -> &[String] {
        &self.default_output_modes
    }

    pub fn skills(&self) -> &[AgentSkill] {
        &self.skills
    }

    /// Exact, case-sensitive capability membership check.
    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities.contains(capability)
    }

    /// Fail-closed capability gate: blank input is `InvalidPrecondition`, an
    /// unknown capability is `UnsupportedFeature`, never a silent success.
    pub fn require(&self, capability: &str) -> EngineResult<()> {
        if capability.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if self.supports(capability) {
            Ok(())
        } else {
            Err(EngineError::UnsupportedFeature)
        }
    }

    /// Exact skill id lookup.
    pub fn find_skill(&self, id: &str) -> Option<&AgentSkill> {
        self.skills.iter().find(|skill| skill.id == id)
    }

    /// Hand-written canonical JSON. Fixed key order for the card:
    /// `name, description, version, url, protocol_version, capabilities`
    /// (sorted set), `default_input_modes, default_output_modes, skills`
    /// (input order). Skill key order:
    /// `id, name, description, tags, input_modes, output_modes`.
    /// Escapes `"`, `\`, `\n`, `\r`, `\t`, `\b`, `\f` and any other char below
    /// `0x20` as `\u00xx`. Output is byte-for-byte deterministic.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push('{');
        out.push_str("\"name\":");
        push_escaped(&mut out, &self.name);
        out.push_str(",\"description\":");
        push_escaped(&mut out, &self.description);
        out.push_str(",\"version\":");
        push_escaped(&mut out, &self.version);
        out.push_str(",\"url\":");
        push_escaped(&mut out, &self.url);
        out.push_str(",\"protocol_version\":");
        push_escaped(&mut out, &self.protocol_version);
        out.push_str(",\"capabilities\":[");
        for (index, capability) in self.capabilities.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            push_escaped(&mut out, capability);
        }
        out.push(']');
        out.push_str(",\"default_input_modes\":");
        push_string_array(&mut out, &self.default_input_modes);
        out.push_str(",\"default_output_modes\":");
        push_string_array(&mut out, &self.default_output_modes);
        out.push_str(",\"skills\":[");
        for (index, skill) in self.skills.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_str("\"id\":");
            push_escaped(&mut out, &skill.id);
            out.push_str(",\"name\":");
            push_escaped(&mut out, &skill.name);
            out.push_str(",\"description\":");
            push_escaped(&mut out, &skill.description);
            out.push_str(",\"tags\":");
            push_string_array(&mut out, &skill.tags);
            out.push_str(",\"input_modes\":");
            push_string_array(&mut out, &skill.input_modes);
            out.push_str(",\"output_modes\":");
            push_string_array(&mut out, &skill.output_modes);
            out.push('}');
        }
        out.push_str("]}");
        out
    }
}

/// In-memory card index keyed by `(name, version)`. Not a network registry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardRegistry {
    cards: Vec<AgentCard>,
}

impl CardRegistry {
    pub fn new() -> Self {
        Self { cards: Vec::new() }
    }

    /// Identity is `(name, version)`; duplicates are rejected with `Conflict`
    /// and leave the registry unchanged.
    pub fn register(&mut self, card: AgentCard) -> EngineResult<()> {
        if self
            .cards
            .iter()
            .any(|existing| existing.name == card.name && existing.version == card.version)
        {
            return Err(EngineError::Conflict);
        }
        self.cards.push(card);
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Cards advertising `skill_id`, sorted lexicographically (Unicode codepoint
    /// / raw string byte order) by `(name, version)`.
    ///
    /// Deterministic and independent of registration order. This ordering is
    /// plain string lexicographic order, NOT SemVer version precedence/priority:
    /// e.g. `"10.0"` sorts before `"2.0"`. Unknown, blank or case-mismatched
    /// skill ids yield an empty vector, never an error.
    pub fn find_by_skill(&self, skill_id: &str) -> Vec<&AgentCard> {
        let mut found: Vec<&AgentCard> = self
            .cards
            .iter()
            .filter(|card| card.find_skill(skill_id).is_some())
            .collect();
        found.sort_by(|a, b| {
            (a.name.as_str(), a.version.as_str()).cmp(&(b.name.as_str(), b.version.as_str()))
        });
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| x.to_string()).collect()
    }

    fn skill(id: &str) -> AgentSkill {
        AgentSkill::new(
            id,
            &format!("name-{id}"),
            "desc",
            strings(&["tag"]),
            strings(&["text"]),
            strings(&["text"]),
        )
        .unwrap()
    }

    fn card(name: &str, version: &str, caps: &[&str], skills: Vec<AgentSkill>) -> AgentCard {
        AgentCard::new(
            name,
            "desc",
            version,
            "https://example.test/card",
            "0.3",
            caps,
            strings(&["text"]),
            strings(&["text"]),
            skills,
        )
        .unwrap()
    }

    #[test]
    fn version_parse_boundaries() {
        for ok in ["0.0", "1.2", "01.02", "65535.65535", "0.65535"] {
            assert!(valid_version(ok), "expected valid: {ok}");
        }
        for bad in [
            "", "1", "1.2.3", "1.0.0", "v1.2", "1. 2", " 1.2", "1.2 ", ".1", "1.", "1..2", "+1.2",
            "-1.2", "65536.0", "1.65536", "1.2a", "1,2",
        ] {
            assert!(!valid_version(bad), "expected invalid: {bad}");
        }
        // protocol_version is validated the same way.
        let err = AgentCard::new(
            "n",
            "d",
            "1.2",
            "https://example.test",
            "1.2.3",
            &["cap"],
            strings(&["text"]),
            strings(&["text"]),
            vec![skill("s1")],
        );
        assert_eq!(err.unwrap_err(), EngineError::InvalidPrecondition);
    }

    #[test]
    fn capabilities_deduped_sorted_and_exact_match() {
        let c = card(
            "agent",
            "1.0",
            &["render", " click ", "render"],
            vec![skill("s1")],
        );
        let caps: Vec<&str> = c.capabilities().iter().map(String::as_str).collect();
        assert_eq!(caps, vec!["click", "render"]);
        assert!(c.supports("render"));
        assert!(c.supports("click"));
        assert!(!c.supports("Render"));
        assert!(!c.supports(" click "));
        assert!(!c.supports("unknown"));
        assert_eq!(c.require("render"), Ok(()));
        assert_eq!(c.require("unknown"), Err(EngineError::UnsupportedFeature));
        assert_eq!(c.require("RENDER"), Err(EngineError::UnsupportedFeature));
    }

    #[test]
    fn empty_or_blank_capability_rejected() {
        for bad in [&["render", ""][..], &[" "][..], &["render", "  "][..]] {
            let err = AgentCard::new(
                "agent",
                "desc",
                "1.0",
                "https://example.test",
                "0.3",
                bad,
                strings(&["text"]),
                strings(&["text"]),
                vec![skill("s1")],
            );
            assert_eq!(err.unwrap_err(), EngineError::InvalidPrecondition);
        }
        // Empty capability list is allowed (it simply supports nothing).
        let none = card("agent", "1.0", &[], vec![skill("s1")]);
        assert!(none.capabilities().is_empty());
        assert_eq!(
            none.require("anything"),
            Err(EngineError::UnsupportedFeature)
        );
    }

    #[test]
    fn require_blank_is_invalid_precondition() {
        let c = card("agent", "1.0", &["render"], vec![skill("s1")]);
        assert_eq!(c.require(""), Err(EngineError::InvalidPrecondition));
        assert_eq!(c.require("   "), Err(EngineError::InvalidPrecondition));
        assert_eq!(c.require("\t\n"), Err(EngineError::InvalidPrecondition));
        assert!(!c.supports(""));
        assert!(!c.supports("  render  "));
    }

    #[test]
    fn skill_validation_rejects_blank_and_duplicate_tags() {
        assert_eq!(
            AgentSkill::new(
                "",
                "n",
                "d",
                strings(&[]),
                strings(&["text"]),
                strings(&["text"])
            )
            .unwrap_err(),
            EngineError::InvalidPrecondition
        );
        assert_eq!(
            AgentSkill::new(
                "id",
                "  ",
                "d",
                strings(&[]),
                strings(&["text"]),
                strings(&["text"])
            )
            .unwrap_err(),
            EngineError::InvalidPrecondition
        );
        assert_eq!(
            AgentSkill::new(
                "id",
                "n",
                "",
                strings(&[]),
                strings(&["text"]),
                strings(&["text"])
            )
            .unwrap_err(),
            EngineError::InvalidPrecondition
        );
        // Duplicate tags (after trim) are rejected.
        assert_eq!(
            AgentSkill::new(
                "id",
                "n",
                "d",
                strings(&["a", " a "]),
                strings(&["text"]),
                strings(&["text"])
            )
            .unwrap_err(),
            EngineError::InvalidPrecondition
        );
        // Blank tag rejected.
        assert_eq!(
            AgentSkill::new(
                "id",
                "n",
                "d",
                strings(&["a", " "]),
                strings(&["text"]),
                strings(&["text"])
            )
            .unwrap_err(),
            EngineError::InvalidPrecondition
        );
        // Empty modes rejected.
        assert_eq!(
            AgentSkill::new(
                "id",
                "n",
                "d",
                strings(&[]),
                strings(&[]),
                strings(&["text"])
            )
            .unwrap_err(),
            EngineError::InvalidPrecondition
        );
        assert_eq!(
            AgentSkill::new(
                "id",
                "n",
                "d",
                strings(&[]),
                strings(&["text"]),
                strings(&[" "])
            )
            .unwrap_err(),
            EngineError::InvalidPrecondition
        );
        // Empty tags are allowed; trimmed values are stored.
        let ok = AgentSkill::new(
            " s1 ",
            " n ",
            " d ",
            strings(&[" t "]),
            strings(&[" text "]),
            strings(&["text"]),
        )
        .unwrap();
        assert_eq!(ok.id(), "s1");
        assert_eq!(ok.name(), "n");
        assert_eq!(ok.description(), "d");
        assert_eq!(ok.tags(), &["t".to_string()]);
        assert_eq!(ok.input_modes(), &["text".to_string()]);
        assert_eq!(ok.output_modes(), &["text".to_string()]);
    }

    #[test]
    fn url_metadata_validation() {
        for ok in [
            "http://example.test",
            "https://example.test",
            "https://example.test/agent/card?x=1",
            "http://example.test:8080/p",
        ] {
            assert!(validate_url(ok).is_ok(), "expected valid: {ok}");
        }
        for bad in [
            "",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/plain,hi",
            "ftp://example.test",
            "HTTP://example.test",
            "http://",
            "https://",
            "http:///path",
            "http://?q=1",
            "http://user@example.test",
            "http://example.test/#frag",
            "http://example.test/a b",
            "http://example.test\t",
            " http://example.test",
        ] {
            assert_eq!(
                validate_url(bad),
                Err(EngineError::InvalidPrecondition),
                "expected invalid: {bad}"
            );
        }
    }

    #[test]
    fn registry_len_is_empty_and_duplicate_identity() {
        let mut reg = CardRegistry::new();
        assert!(reg.is_empty());
        assert_eq!(reg.len(), 0);
        assert!(CardRegistry::default().is_empty());

        reg.register(card("alpha", "1.0", &["render"], vec![skill("s1")]))
            .unwrap();
        reg.register(card("alpha", "2.0", &["render"], vec![skill("s1")]))
            .unwrap();
        assert!(!reg.is_empty());
        assert_eq!(reg.len(), 2);

        let dup = card("alpha", "1.0", &["other"], vec![skill("s2")]);
        assert_eq!(reg.register(dup), Err(EngineError::Conflict));
        assert_eq!(reg.len(), 2);
    }

    #[test]
    fn find_by_skill_sorted_and_lookup_exact() {
        let mut reg = CardRegistry::new();
        reg.register(card("zeta", "1.0", &[], vec![skill("shared")]))
            .unwrap();
        reg.register(card("beta", "2.0", &[], vec![skill("shared")]))
            .unwrap();
        reg.register(card("beta", "1.5", &[], vec![skill("shared")]))
            .unwrap();
        reg.register(card("alpha", "1.0", &[], vec![skill("other")]))
            .unwrap();

        let found: Vec<(&str, &str)> = reg
            .find_by_skill("shared")
            .iter()
            .map(|c| (c.name(), c.version()))
            .collect();
        assert_eq!(
            found,
            vec![("beta", "1.5"), ("beta", "2.0"), ("zeta", "1.0")]
        );
        // Unknown and blank skill ids return an empty vec, not an error.
        assert!(reg.find_by_skill("unknown").is_empty());
        assert!(reg.find_by_skill("SHARED").is_empty());
        assert!(reg.find_by_skill("").is_empty());

        let alpha = reg.find_by_skill("other")[0];
        assert!(alpha.find_skill("other").is_some());
        assert!(alpha.find_skill("shared").is_none());
        assert_eq!(alpha.find_skill("other").unwrap().id(), "other");
    }

    #[test]
    fn json_field_order_deterministic_and_escaped() {
        let s1 = AgentSkill::new(
            "s1",
            "Skill \"One\"",
            "d",
            strings(&["t1", "t2"]),
            strings(&["text"]),
            strings(&["text", "bytes"]),
        )
        .unwrap();
        let c = AgentCard::new(
            "Bot \"A\"",
            "line1\nline2\t\\end\u{01}",
            "1.2",
            "https://example.test/a?b=1",
            "0.3",
            &["render", "click", "render"],
            strings(&["text"]),
            strings(&["text"]),
            vec![s1],
        )
        .unwrap();
        let json = c.to_json();
        let expected = r#"{"name":"Bot \"A\"","description":"line1\nline2\t\\end\u0001","version":"1.2","url":"https://example.test/a?b=1","protocol_version":"0.3","capabilities":["click","render"],"default_input_modes":["text"],"default_output_modes":["text"],"skills":[{"id":"s1","name":"Skill \"One\"","description":"d","tags":["t1","t2"],"input_modes":["text"],"output_modes":["text","bytes"]}]}"#;
        assert_eq!(json, expected);
        // Byte-for-byte deterministic across calls and across equal reconstructions.
        assert_eq!(json.as_bytes(), c.to_json().as_bytes());
        assert!(!json.contains('\u{01}'));
        assert!(!json.contains('\n'));
        assert!(!json.contains('\t'));
    }
}
