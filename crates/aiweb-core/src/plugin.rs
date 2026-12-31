//! Compile-time/static plugin registry for native core components (pure `std`).
//!
//! This is a deterministic in-process registry of statically linked adapters and
//! their metadata descriptors. It deliberately does **not** load dynamic libraries
//! (`.dll`/`.so`/`.dylib`) at runtime: Rust has no stable C++-style dynamic ABI, and
//! runtime dynamic loading would add unsafe surface without adding capability.
//!
//! Honest scope: built-in descriptors describe the existing native HTML/CSS subset
//! engine. They do not claim JavaScript support, HTTPS/TLS support, full CSS3 layout,
//! public-internet egress, or Chromium compatibility.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// Category of a registered native plugin/component.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluginKind {
    Fetcher,
    Parser,
    StyleEngine,
    LayoutEngine,
    PaintBackend,
    SelectorEngine,
    SessionOperation,
    ProtocolAdapter,
}

impl PluginKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fetcher => "fetcher",
            Self::Parser => "parser",
            Self::StyleEngine => "style_engine",
            Self::LayoutEngine => "layout_engine",
            Self::PaintBackend => "paint_backend",
            Self::SelectorEngine => "selector_engine",
            Self::SessionOperation => "session_operation",
            Self::ProtocolAdapter => "protocol_adapter",
        }
    }
}

impl fmt::Display for PluginKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Static metadata describing a plugin and its honest capabilities/limitations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDescriptor {
    pub id: String,
    pub version: String,
    pub kind: PluginKind,
    pub capabilities: Vec<String>,
    pub summary: String,
    pub enabled_by_default: bool,
    /// Explicit non-capabilities / limitations (e.g. no JS, no HTTPS/TLS).
    pub limitations: Vec<String>,
}

impl PluginDescriptor {
    pub fn new(
        id: impl Into<String>,
        version: impl Into<String>,
        kind: PluginKind,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            version: version.into(),
            kind,
            capabilities: Vec::new(),
            summary: summary.into(),
            enabled_by_default: true,
            limitations: Vec::new(),
        }
    }

    pub fn with_capabilities<I, S>(mut self, capabilities: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.capabilities = capabilities.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_limitations<I, S>(mut self, limitations: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.limitations = limitations.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_enabled_by_default(mut self, enabled: bool) -> Self {
        self.enabled_by_default = enabled;
        self
    }

    pub fn has_capability(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|c| c == capability)
    }
}

/// Errors returned by [`PluginRegistry::register`]. Registration is atomic:
/// when `Err` is returned the registry contents are unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginError {
    DuplicatePluginId(String),
    InvalidPluginId(String),
    InvalidVersion(String),
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicatePluginId(id) => write!(f, "duplicate plugin id '{id}'"),
            Self::InvalidPluginId(id) => write!(
                f,
                "invalid plugin id '{id}' (expected 1..=128 ASCII alphanumeric/'_'/'-'/'.' chars starting with alphanumeric)"
            ),
            Self::InvalidVersion(v) => write!(
                f,
                "invalid plugin version '{v}' (expected numeric MAJOR.MINOR.PATCH)"
            ),
        }
    }
}

impl std::error::Error for PluginError {}

fn valid_plugin_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 128 {
        return false;
    }
    let bytes = id.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'_' | b'-' | b'.'))
}

fn valid_version(version: &str) -> bool {
    let mut parts = version.split('.');
    let (Some(a), Some(b), Some(c), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    [a, b, c]
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Insertion-ordered plugin registry mapping `id -> Arc<T>` with O(1) lookup.
///
/// `PluginRegistry<T>` is `Send + Sync` when `T: Send + Sync`, and all `Arc<T>`
/// handles obtained from [`PluginRegistry::get`] can be shared across threads.
pub struct PluginRegistry<T: Send + Sync> {
    entries: Vec<(PluginDescriptor, Arc<T>)>,
    index: HashMap<String, usize>,
}

impl<T: Send + Sync> Default for PluginRegistry<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send + Sync> PluginRegistry<T> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }

    pub fn register(
        &mut self,
        descriptor: PluginDescriptor,
        adapter: Arc<T>,
    ) -> Result<(), PluginError> {
        if !valid_plugin_id(&descriptor.id) {
            return Err(PluginError::InvalidPluginId(descriptor.id));
        }
        if !valid_version(&descriptor.version) {
            return Err(PluginError::InvalidVersion(descriptor.version));
        }
        if self.index.contains_key(&descriptor.id) {
            return Err(PluginError::DuplicatePluginId(descriptor.id));
        }
        let idx = self.entries.len();
        self.index.insert(descriptor.id.clone(), idx);
        self.entries.push((descriptor, adapter));
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Arc<T>> {
        self.index.get(id).map(|&i| &self.entries[i].1)
    }

    pub fn descriptor(&self, id: &str) -> Option<&PluginDescriptor> {
        self.index.get(id).map(|&i| &self.entries[i].0)
    }

    /// Descriptors in deterministic registration (insertion) order.
    pub fn list(&self) -> Vec<&PluginDescriptor> {
        self.entries.iter().map(|(d, _)| d).collect()
    }

    pub fn find_by_capability(&self, capability: &str) -> Vec<&PluginDescriptor> {
        self.entries
            .iter()
            .map(|(d, _)| d)
            .filter(|d| d.has_capability(capability))
            .collect()
    }

    pub fn find_by_kind(&self, kind: PluginKind) -> Vec<&PluginDescriptor> {
        self.entries
            .iter()
            .map(|(d, _)| d)
            .filter(|d| d.kind == kind)
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Descriptors for the eight native built-in engine components.
pub fn builtin_core_descriptors() -> Vec<PluginDescriptor> {
    vec![
        PluginDescriptor::new(
            "aiweb.url",
            "0.1.0",
            PluginKind::Parser,
            "Pure-std URL parser, relative resolver and serializer (WHATWG-inspired subset, not full IDNA/Chromium parity).",
        )
        .with_capabilities(["url_parse", "url_resolve", "url_serialize"])
        .with_limitations(["not_full_whatwg_url_or_idna_parity"]),
        PluginDescriptor::new(
            "aiweb.http_loopback",
            "0.1.0",
            PluginKind::Fetcher,
            "Pure-std HTTP/1.1 loopback fetcher with Connection: close and minimal in-memory cookie jar.",
        )
        .with_capabilities([
            "http1_1_plaintext_fetch",
            "file_fetch",
            "redirect_follow_bounded",
            "in_memory_cookie_jar",
        ])
        .with_limitations([
            "https_tls_unsupported_pure_std",
            "egress_loopback_only_by_default",
            "connection_close_only_no_persistent_pool",
            "no_compression_http2_or_cookie_domain_path_isolation",
        ]),
        PluginDescriptor::new(
            "aiweb.html_subset",
            "0.1.0",
            PluginKind::Parser,
            "Pure-std HTML subset tree builder producing the native DOM used by layout and snapshots.",
        )
        .with_capabilities(["html_tree_parse", "dom_tree_text_links_outline"])
        .with_limitations(["not_full_html5_spec_tree_construction_no_script_execution"]),
        PluginDescriptor::new(
            "aiweb.css_subset",
            "0.1.0",
            PluginKind::StyleEngine,
            "Pure-std CSS subset parser and cascade for the native block/inline layout subset.",
        )
        .with_capabilities(["css_subset_parse", "style_cascade"])
        .with_limitations(["not_full_css3_cascade_or_animation_engine"]),
        PluginDescriptor::new(
            "aiweb.block_inline_layout",
            "0.1.0",
            PluginKind::LayoutEngine,
            "Pure-std block and inline text layout subset producing node rectangles.",
        )
        .with_capabilities(["block_layout", "inline_layout", "node_rectangles"])
        .with_limitations(["no_full_css_grid_or_flexbox_spec_layout"]),
        PluginDescriptor::new(
            "aiweb.software_bgra_raster",
            "0.1.0",
            PluginKind::PaintBackend,
            "Pure-std software BGRA rasterizer for layout boxes and text runs (in-memory pixels only).",
        )
        .with_capabilities(["software_bgra_paint", "bgra_to_png_encode"])
        .with_limitations(["bounded_subset_raster_not_chromium_pixel_parity"]),
        PluginDescriptor::new(
            "aiweb.handoff_epoch_fencing",
            "0.1.0",
            PluginKind::SessionOperation,
            "Handoff ownership state machine and monotonic epoch fencing for agent write actions.",
        )
        .with_capabilities([
            "handoff_user_takeover_release",
            "epoch_fencing",
            "stale_snapshot_ref_fencing",
        ])
        .with_limitations(["in_memory_only_not_durable_audit_evidence"]),
        PluginDescriptor::new(
            "aiweb.css_selector_matcher",
            "0.1.0",
            PluginKind::SelectorEngine,
            "Deterministic CSS-subset selector matcher (tag, *, #id, .class, [attr], [attr='v'], descendant, child, comma).",
        )
        .with_capabilities(["css_subset_selector_query"])
        .with_limitations([
            "no_pseudo_classes_or_pseudo_elements",
            "no_sibling_combinators",
        ]),
    ]
}

/// Registry of native built-in components keyed by static metadata handles.
/// All eight entries are statically registered in fixed order.
pub fn builtin_core_plugins() -> PluginRegistry<()> {
    let mut registry = PluginRegistry::new();
    for desc in builtin_core_descriptors() {
        registry
            .register(desc, Arc::new(()))
            .expect("builtin core plugin descriptors are valid and unique");
    }
    registry
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn register_lookup_and_duplicate_atomicity() {
        let mut reg: PluginRegistry<u32> = PluginRegistry::new();
        assert!(reg.is_empty());
        let d1 = PluginDescriptor::new("alpha", "1.0.0", PluginKind::Parser, "a")
            .with_capabilities(["parse", "shared"]);
        let a1 = Arc::new(7u32);
        reg.register(d1.clone(), Arc::clone(&a1)).unwrap();
        assert_eq!(reg.len(), 1);
        assert_eq!(reg.get("alpha").map(|a| **a), Some(7));
        assert!(Arc::ptr_eq(reg.get("alpha").unwrap(), &a1));
        assert_eq!(reg.descriptor("alpha"), Some(&d1));

        // Duplicate id must fail without mutating entries, order, or adapter handle.
        let dup = reg.register(
            PluginDescriptor::new("alpha", "2.0.0", PluginKind::Fetcher, "other"),
            Arc::new(99u32),
        );
        assert_eq!(
            dup,
            Err(PluginError::DuplicatePluginId("alpha".to_string()))
        );
        assert_eq!(reg.len(), 1);
        assert_eq!(reg.descriptor("alpha"), Some(&d1));
        assert_eq!(reg.get("alpha").map(|a| **a), Some(7));
    }

    #[test]
    fn invalid_id_and_version_rejected_atomically() {
        let mut reg: PluginRegistry<u8> = PluginRegistry::new();
        for bad in ["", "-lead", ".lead", "has space", "ctrl\nchar", "héllo"] {
            let err = reg
                .register(
                    PluginDescriptor::new(bad, "1.0.0", PluginKind::Parser, "x"),
                    Arc::new(1),
                )
                .unwrap_err();
            assert!(matches!(err, PluginError::InvalidPluginId(_)), "{bad}");
        }
        for bad_ver in ["", "1", "1.2", "1.2.3.4", "v1.2.3", "1..3", "1.2.x"] {
            let err = reg
                .register(
                    PluginDescriptor::new("ok_id", bad_ver, PluginKind::Parser, "x"),
                    Arc::new(1),
                )
                .unwrap_err();
            assert!(matches!(err, PluginError::InvalidVersion(_)), "{bad_ver}");
        }
        assert!(
            reg.is_empty(),
            "failed registrations leave registry untouched"
        );
    }

    #[test]
    fn insertion_order_and_capability_queries_deterministic() {
        let mut reg: PluginRegistry<u8> = PluginRegistry::new();
        for (i, (id, cap)) in [("z_last", "alpha"), ("a_mid", "beta"), ("m_first", "alpha")]
            .into_iter()
            .enumerate()
        {
            reg.register(
                PluginDescriptor::new(id, "1.0.0", PluginKind::Parser, id)
                    .with_capabilities([cap, "common"]),
                Arc::new(i as u8),
            )
            .unwrap();
        }
        let listed: Vec<&str> = reg.list().iter().map(|d| d.id.as_str()).collect();
        assert_eq!(listed, vec!["z_last", "a_mid", "m_first"]);
        let by_cap: Vec<&str> = reg
            .find_by_capability("alpha")
            .iter()
            .map(|d| d.id.as_str())
            .collect();
        assert_eq!(by_cap, vec!["z_last", "m_first"]);
        assert_eq!(reg.find_by_kind(PluginKind::Parser).len(), 3);
        assert!(reg.find_by_capability("missing").is_empty());
    }

    #[test]
    fn registry_and_handles_share_across_threads() {
        let mut reg: PluginRegistry<String> = PluginRegistry::new();
        reg.register(
            PluginDescriptor::new("svc", "1.0.0", PluginKind::Fetcher, "service"),
            Arc::new("hello".to_string()),
        )
        .unwrap();
        let shared = Arc::new(reg);
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let r = Arc::clone(&shared);
                thread::spawn(move || {
                    let h = r.get("svc").unwrap();
                    assert_eq!(h.as_str(), "hello");
                    Arc::clone(h)
                })
            })
            .collect();
        for h in handles {
            let s = h.join().unwrap();
            assert_eq!(*s, "hello");
        }
    }

    #[test]
    fn builtin_plugins_cover_expected_components_with_honest_limits() {
        let reg = builtin_core_plugins();
        assert_eq!(reg.len(), 8);
        let ids: Vec<&str> = reg.list().iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "aiweb.url",
                "aiweb.http_loopback",
                "aiweb.html_subset",
                "aiweb.css_subset",
                "aiweb.block_inline_layout",
                "aiweb.software_bgra_raster",
                "aiweb.handoff_epoch_fencing",
                "aiweb.css_selector_matcher",
            ]
        );
        let fetcher = reg.descriptor("aiweb.http_loopback").unwrap();
        assert!(fetcher.limitations.iter().any(|l| l.contains("https_tls")));
        assert!(reg
            .find_by_capability("epoch_fencing")
            .iter()
            .any(|d| d.id == "aiweb.handoff_epoch_fencing"));
        for d in reg.list() {
            assert!(!d.summary.contains("headless_browser_implemented"));
            assert!(!d.capabilities.iter().any(|c| c == "browser_compatible"));
        }
    }
}
