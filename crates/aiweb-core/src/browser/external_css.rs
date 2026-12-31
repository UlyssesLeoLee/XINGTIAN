//! Bounded external `<link rel="stylesheet">` loading for `BrowserSession`.
//!
//! Rules and honesty boundary:
//! - Only non-`disabled` `<link>` elements whose `rel` whitespace-separated tokens
//!   contain `stylesheet` (ASCII case-insensitive) are candidates. The `media`
//!   attribute is not evaluated in this minimal subset (`css` also ignores `@media`).
//! - Relative `href` values resolve against the final post-redirect document URL
//!   via `Url::resolve`. Empty or unresolvable `href` values become warnings.
//! - Budgets: at most 16 candidate links, at most 512 KiB per accepted sheet, at most
//!   4 MiB of accepted CSS bytes total, and a 3 s wall-clock budget across external
//!   CSS loading (checked before each fetch and after each fetch returns; a sheet
//!   finishing past the deadline is discarded and later sheets are skipped).
//! - Fetches go exclusively through the session's `PageFetcher` (`HttpFetcher` for
//!   normal sessions, sharing its `LoopbackOnly` policy, cookie jar and keep-alive
//!   pool). Because the `dyn PageFetcher` trait does not expose `max_body_bytes` or
//!   `timeout_ms` setters, the 512 KiB limit is enforced on the response byte length
//!   (`HttpFetcher` itself still caps bodies at its own `max_body_bytes`, 2 MiB by
//!   default) and the 3 s budget via `Instant` checks. Before invoking the fetcher
//!   this module independently refuses non-HTTP schemes, `https://` (no TLS socket),
//!   and non-loopback HTTP hosts (no egress) with stable reason strings.
//! - CSS `@import` rules, `<img>` elements and CSS `background-image` URLs never
//!   trigger fetches here: only candidate `<link href>` URLs are ever requested.
//! - Any external CSS error is captured as a `CssLoadWarning`; it never propagates
//!   with `?` and never fails an otherwise successful main-document navigation.

use crate::css::Stylesheet;
use crate::html::{HtmlDocument, NodeId};
use crate::http_client::PageFetcher;
use crate::url::Url;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const MAX_EXTERNAL_CSS_SHEETS: usize = 16;
pub const MAX_EXTERNAL_CSS_BYTES_PER_SHEET: usize = 512 * 1024;
pub const MAX_EXTERNAL_CSS_TOTAL_BYTES: usize = 4 * 1024 * 1024;
pub const EXTERNAL_CSS_TIME_BUDGET: Duration = Duration::from_secs(3);

/// Structured, non-fatal warning for one external stylesheet `<link>` candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssLoadWarning {
    /// Zero-based index among eligible (non-disabled `rel~="stylesheet"`) links.
    pub index: usize,
    /// Raw `href` attribute string from the DOM.
    pub href: String,
    /// Resolved absolute URL string, or raw `href` / base URL when unresolvable.
    pub url: String,
    /// Stable budget/policy/status reason token or underlying fetcher error string.
    pub reason: String,
}

struct Candidate {
    node_id: NodeId,
    href: String,
}

fn is_stylesheet_link(doc: &HtmlDocument, id: NodeId) -> bool {
    let is_link = doc
        .tag_name(id)
        .is_some_and(|tag| tag.eq_ignore_ascii_case("link"));
    if !is_link || doc.attr(id, "disabled").is_some() {
        return false;
    }
    doc.attr(id, "rel").is_some_and(|rel| {
        rel.split_whitespace()
            .any(|t| t.eq_ignore_ascii_case("stylesheet"))
    })
}

fn collect_style_nodes(doc: &HtmlDocument, id: NodeId, out: &mut Vec<NodeId>) {
    if doc
        .tag_name(id)
        .is_some_and(|tag| tag.eq_ignore_ascii_case("style"))
        || is_stylesheet_link(doc, id)
    {
        out.push(id);
    }
    for &child in &doc.node(id).children {
        collect_style_nodes(doc, child, out);
    }
}

fn check_external_url_policy(url: &Url) -> Result<(), String> {
    match url.scheme.as_str() {
        "https" => Err("https_tls_unsupported_pure_std".to_string()),
        "http" => {
            let host = url.host.to_ascii_lowercase();
            if matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1") {
                Ok(())
            } else {
                Err(format!(
                    "egress_blocked_public_internet_disabled: '{}'",
                    url.host
                ))
            }
        }
        other => Err(format!("external_css_scheme_not_allowed: {other}")),
    }
}

fn warning(index: usize, href: &str, url: &str, reason: impl Into<String>) -> CssLoadWarning {
    CssLoadWarning {
        index,
        href: href.to_string(),
        url: url.to_string(),
        reason: reason.into(),
    }
}

fn candidate_display_url(base_url: &Url, raw_href: &str) -> String {
    let trimmed = raw_href.trim();
    if trimmed.is_empty() {
        base_url.to_url_string()
    } else {
        base_url
            .resolve(trimmed)
            .map(|u| u.to_url_string())
            .unwrap_or_else(|_| raw_href.to_string())
    }
}

/// Fetch budgeted external stylesheets and merge them with inline `<style>` blocks
/// in DOM source order so the CSS parser's `rule.order` matches document order.
pub(crate) fn load_stylesheet(
    doc: &HtmlDocument,
    base_url: &Url,
    fetcher: &dyn PageFetcher,
) -> (Stylesheet, Vec<CssLoadWarning>) {
    let mut style_nodes = Vec::new();
    collect_style_nodes(doc, doc.root, &mut style_nodes);

    let mut candidates = Vec::new();
    for &node_id in &style_nodes {
        if is_stylesheet_link(doc, node_id) {
            candidates.push(Candidate {
                node_id,
                href: doc.attr(node_id, "href").unwrap_or("").to_string(),
            });
        }
    }

    let started = Instant::now();
    let mut loaded: HashMap<NodeId, String> = HashMap::new();
    let mut warnings: Vec<CssLoadWarning> = Vec::new();
    let mut total_bytes: usize = 0;

    for (index, candidate) in candidates.iter().enumerate() {
        if index >= MAX_EXTERNAL_CSS_SHEETS {
            warnings.push(warning(
                index,
                &candidate.href,
                &candidate_display_url(base_url, &candidate.href),
                "max_stylesheets_exceeded",
            ));
            continue;
        }
        if started.elapsed() >= EXTERNAL_CSS_TIME_BUDGET {
            warnings.push(warning(
                index,
                &candidate.href,
                &candidate_display_url(base_url, &candidate.href),
                "external_css_time_budget_exceeded",
            ));
            continue;
        }
        if total_bytes >= MAX_EXTERNAL_CSS_TOTAL_BYTES {
            warnings.push(warning(
                index,
                &candidate.href,
                &candidate_display_url(base_url, &candidate.href),
                "total_css_bytes_exceeded",
            ));
            continue;
        }

        let trimmed_href = candidate.href.trim();
        if trimmed_href.is_empty() {
            warnings.push(warning(
                index,
                &candidate.href,
                &base_url.to_url_string(),
                "empty_href",
            ));
            continue;
        }
        let css_url = match base_url.resolve(trimmed_href) {
            Ok(u) => u,
            Err(err) => {
                warnings.push(warning(
                    index,
                    &candidate.href,
                    &candidate.href,
                    format!("invalid_href: {err}"),
                ));
                continue;
            }
        };
        let url_text = css_url.to_url_string();
        if let Err(policy_reason) = check_external_url_policy(&css_url) {
            warnings.push(warning(index, &candidate.href, &url_text, policy_reason));
            continue;
        }

        match fetcher.fetch(&css_url) {
            Ok(resp) => {
                if !(200..300).contains(&resp.status) {
                    warnings.push(warning(
                        index,
                        &candidate.href,
                        &url_text,
                        format!("http_status_{}", resp.status),
                    ));
                    continue;
                }
                if resp.body.len() > MAX_EXTERNAL_CSS_BYTES_PER_SHEET {
                    warnings.push(warning(
                        index,
                        &candidate.href,
                        &url_text,
                        "stylesheet_too_large",
                    ));
                    continue;
                }
                if total_bytes.saturating_add(resp.body.len()) > MAX_EXTERNAL_CSS_TOTAL_BYTES {
                    warnings.push(warning(
                        index,
                        &candidate.href,
                        &url_text,
                        "total_css_bytes_exceeded",
                    ));
                    continue;
                }
                if started.elapsed() > EXTERNAL_CSS_TIME_BUDGET {
                    warnings.push(warning(
                        index,
                        &candidate.href,
                        &url_text,
                        "external_css_time_budget_exceeded",
                    ));
                    continue;
                }
                total_bytes += resp.body.len();
                loaded.insert(candidate.node_id, resp.body_text());
            }
            Err(err) => {
                warnings.push(warning(index, &candidate.href, &url_text, err));
            }
        }
    }

    let mut ordered_parts: Vec<String> = Vec::new();
    for node_id in &style_nodes {
        match doc.tag_name(*node_id) {
            Some("style") => ordered_parts.push(doc.text_content(*node_id)),
            Some("link") => {
                if let Some(css) = loaded.get(node_id) {
                    ordered_parts.push(css.clone());
                }
            }
            _ => {}
        }
    }

    (Stylesheet::from_ordered_css_parts(&ordered_parts), warnings)
}
