//! Experience distillation and stable replay fixture (WP P3-07).
//!
//! This module is a **controlled in-process fixture** and a deterministic,
//! in-memory semantic model ONLY. It is **NOT** a real script executor, **NOT**
//! an automatic learning system, **NOT** a persistent store, **NOT** a browser
//! automation runtime, and **NOT** a security mechanism or sandbox. There is
//! no clock, no threading, no randomness, no network and no filesystem access.
//! Nothing here executes scripts, performs actions or claims real-world safety.
//! It is a controlled in-process fixture only and is NOT protocol, browser,
//! sandbox, storage or network acceptance evidence.
//!
//! The fixture expresses four semantic properties at the model level:
//! 1. **Only successful runs may be distilled**: a [`Recipe`] can be saved only
//!    from a run whose [`RunOutcome`] is [`RunOutcome::Succeeded`]. A `Failed`
//!    or `Canceled` run is rejected with [`EngineError::InvalidPrecondition`]
//!    and never consumes a version number.
//! 2. **Monotonic versions with retained history**: versions start at `1` and
//!    increase by exactly one per `(domain, name)` pair. Saving a new version
//!    never mutates or removes older versions; [`RecipeBook::versions`] returns
//!    the full history in ascending version order, and
//!    [`RecipeBook::latest`] returns the highest version.
//! 3. **Exact domain scoping for replay**: a record saved under `example.com`
//!    can only be replayed under `example.com`. Subdomains
//!    (`www.example.com`), look-alike domains (`evil-example.com`), other
//!    schemes/hosts or any other domain are different scopes; replaying a name
//!    that exists only under another domain is refused with
//!    [`EngineError::Unauthorized`] and never returns the foreign recipe.
//!    Case differences are not a scope difference: both `save` and `replay`
//!    normalize the domain first, so `EXAMPLE.COM` and `example.com` are the
//!    same scope, while `www.example.com` is not.
//! 4. **Strict parameter validation**: replay arguments must name exactly the
//!    parameter set of the latest recipe for `(domain, name)` — missing,
//!    extra, unknown, blank or duplicate arguments are rejected with
//!    [`EngineError::InvalidPrecondition`].
//!
//! # Domain normalization ([`normalize_domain`])
//!
//! Rules, applied in this order:
//! 1. Trim leading/trailing whitespace.
//! 2. Reject if the trimmed text is empty, or if any whitespace character
//!    remains inside it.
//! 3. Reject if it contains `://` (scheme), `/` (path), `*` (wildcard),
//!    `@` (userinfo), `:` (port / scheme separator), or `?` (query string).
//! 4. Reject if it starts with `.`, ends with `.`, or contains `..`.
//! 5. Lowercase the result; the result must be non-empty.
//!
//! Every rejection is [`EngineError::InvalidPrecondition`]. The normalized
//! form is the exact lowercase host string stored in [`Recipe::domain`].
//!
//! # Fixed check order for [`RecipeBook::save`]
//!
//! 1. `run_id.trim()` is empty -> `InvalidPrecondition`.
//! 2. `outcome != RunOutcome::Succeeded` -> `InvalidPrecondition`
//!    (failed/canceled runs are never distilled and never consume versions).
//! 3. [`normalize_domain`] fails -> `InvalidPrecondition`.
//! 4. `name` is empty after trim, or contains whitespace -> `InvalidPrecondition`.
//! 5. `steps` is empty, or any step is empty after trim -> `InvalidPrecondition`.
//! 6. Any param is empty after trim or contains whitespace, or two params
//!    have the same name -> `InvalidPrecondition` (an empty `params` slice is
//!    valid).
//! 7. Version is `latest.version + 1` when history exists, else `1`; a
//!    `u64` overflow yields `ResourceExhausted` without changing any state.
//!
//! Check order is fixed so a given invalid input always maps to the same
//! error, and no check mutates state before all checks pass.
//!
//! # Fixed check order for [`RecipeBook::replay`]
//!
//! 1. Arguments: any argument name or value empty after trim ->
//!    `InvalidPrecondition`; duplicate argument names -> `InvalidPrecondition`.
//! 2. `name.trim()` empty -> `InvalidPrecondition`; [`normalize_domain`]
//!    fails -> `InvalidPrecondition`.
//! 3. If `(normalized_domain, name)` exists, the set of argument names must
//!    equal the latest recipe's `params` set exactly; any missing, extra or
//!    unknown argument -> `InvalidPrecondition` with no state change.
//!    Otherwise the latest version is returned.
//! 4. Else if `name` exists under any **other** domain -> `Unauthorized`.
//! 5. Else (name unknown everywhere) -> `InvalidPrecondition`.
//!
//! `replay` never executes anything; it only validates arguments and returns
//! the matching latest [`Recipe`] reference.
//!
//! # Boundaries
//!
//! - This fixture does not prove that a stored recipe is safe to execute, that
//!   its steps are meaningful, or that replaying it in a real browser would be
//!   authorized; it only models the bookkeeping rules above.
//! - Domain syntax validation is deliberately narrow (see rules above) and is
//!   not a full RFC hostname validator.
//! - No persistence: the book lives only in memory and is dropped with the
//!   process.
use crate::{EngineError, EngineResult};
use std::collections::{BTreeMap, BTreeSet};

/// Outcome of a run that would feed experience distillation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    /// The run completed successfully; the only outcome eligible for saving.
    Succeeded,
    /// The run failed; never eligible for saving.
    Failed,
    /// The run was canceled; never eligible for saving.
    Canceled,
}

/// A distilled, versioned recipe scoped to one exact normalized domain.
///
/// Field values are read-only through accessors; older versions are retained
/// immutably when newer versions are saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipe {
    domain: String,
    name: String,
    version: u64,
    params: Vec<String>,
    steps: Vec<String>,
    source_run_id: String,
}

impl Recipe {
    /// Normalized (trimmed, lowercase) exact host the recipe is scoped to.
    pub fn domain(&self) -> &str {
        &self.domain
    }

    /// Recipe name within the domain.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Monotonic version starting at 1 per `(domain, name)`.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Declared parameter names, in saved order.
    pub fn params(&self) -> &[String] {
        &self.params
    }

    /// Recorded step descriptions, in saved order.
    pub fn steps(&self) -> &[String] {
        &self.steps
    }

    /// Identifier of the successful source run this recipe was distilled from.
    pub fn source_run_id(&self) -> &str {
        &self.source_run_id
    }
}

/// Normalize a domain into its exact lowercase host form.
///
/// Rules, applied in order:
/// 1. trim leading/trailing whitespace;
/// 2. reject empty text or any remaining inner whitespace;
/// 3. reject `://`, `/`, `*`, `@`, `:` or `?`;
/// 4. reject leading `.`, trailing `.`, or `..`;
/// 5. lowercase; the result must be non-empty.
///
/// Any violation returns [`EngineError::InvalidPrecondition`].
pub fn normalize_domain(domain: &str) -> EngineResult<String> {
    let trimmed = domain.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidPrecondition);
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(EngineError::InvalidPrecondition);
    }
    if trimmed.contains("://")
        || trimmed.contains('/')
        || trimmed.contains('*')
        || trimmed.contains('@')
        || trimmed.contains(':')
        || trimmed.contains('?')
    {
        return Err(EngineError::InvalidPrecondition);
    }
    if trimmed.starts_with('.') || trimmed.ends_with('.') || trimmed.contains("..") {
        return Err(EngineError::InvalidPrecondition);
    }
    let normalized = trimmed.to_lowercase();
    if normalized.is_empty() {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(normalized)
}

fn is_blank_or_has_whitespace(value: &str) -> bool {
    value.trim().is_empty() || value.chars().any(char::is_whitespace)
}

/// In-memory, domain-scoped experience book (controlled fixture).
///
/// Entries are keyed by the exact pair `(normalized_domain, name)`; each key
/// holds its full version history in ascending version order. Domains are
/// isolated: identical names under different domains never share versions.
#[derive(Clone, Debug, Default)]
pub struct RecipeBook {
    entries: BTreeMap<(String, String), Vec<Recipe>>,
}

impl RecipeBook {
    /// Create an empty book.
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Distill a successful run into a new versioned recipe.
    ///
    /// Fixed check order (see module docs): `run_id`, `outcome`, `domain`,
    /// `name`, `steps`, `params`. Only [`RunOutcome::Succeeded`] is accepted;
    /// any failure leaves the book unchanged and consumes no version.
    ///
    /// Returns the newly saved latest recipe for `(domain, name)`.
    pub fn save(
        &mut self,
        domain: &str,
        name: &str,
        params: &[&str],
        steps: &[&str],
        run_id: &str,
        outcome: RunOutcome,
    ) -> EngineResult<&Recipe> {
        let run_id = run_id.trim();
        if run_id.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if outcome != RunOutcome::Succeeded {
            return Err(EngineError::InvalidPrecondition);
        }
        let domain = normalize_domain(domain)?;
        if is_blank_or_has_whitespace(name) {
            return Err(EngineError::InvalidPrecondition);
        }
        if steps.is_empty() || steps.iter().any(|step| step.trim().is_empty()) {
            return Err(EngineError::InvalidPrecondition);
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for param in params {
            if is_blank_or_has_whitespace(param) {
                return Err(EngineError::InvalidPrecondition);
            }
            if !seen.insert(*param) {
                return Err(EngineError::InvalidPrecondition);
            }
        }

        let key = (domain.clone(), name.to_string());
        let next_version = match self.entries.get(&key).and_then(|history| history.last()) {
            Some(latest) => latest
                .version
                .checked_add(1)
                .ok_or(EngineError::ResourceExhausted)?,
            None => 1,
        };
        let recipe = Recipe {
            domain,
            name: name.to_string(),
            version: next_version,
            params: params.iter().map(|param| (*param).to_string()).collect(),
            steps: steps.iter().map(|step| (*step).to_string()).collect(),
            source_run_id: run_id.to_string(),
        };
        let history = self.entries.entry(key).or_default();
        let index = history.len();
        history.push(recipe);
        Ok(&history[index])
    }

    /// Latest (highest-version) recipe for the exact `(domain, name)`.
    ///
    /// Returns `None` if the domain fails normalization or no recipe exists.
    pub fn latest(&self, domain: &str, name: &str) -> Option<&Recipe> {
        let domain = normalize_domain(domain).ok()?;
        self.entries
            .get(&(domain, name.to_string()))
            .and_then(|history| history.last())
    }

    /// All retained versions for the exact `(domain, name)`, ascending by
    /// version. Returns an empty vector when the domain fails normalization or
    /// nothing was saved for the pair.
    pub fn versions(&self, domain: &str, name: &str) -> Vec<&Recipe> {
        let Ok(domain) = normalize_domain(domain) else {
            return Vec::new();
        };
        match self.entries.get(&(domain, name.to_string())) {
            Some(history) => history.iter().collect(),
            None => Vec::new(),
        }
    }

    /// Validate replay arguments against the latest recipe for the exact
    /// `(domain, name)` and return that recipe.
    ///
    /// Fixed check order (see module docs):
    /// 1. argument names/values blank after trim, or duplicate argument
    ///    names -> `InvalidPrecondition`;
    /// 2. blank `name` or invalid `domain` -> `InvalidPrecondition`;
    /// 3. pair exists: argument name set must equal the latest recipe's
    ///    `params` set exactly, else `InvalidPrecondition`; returns latest;
    /// 4. pair absent but `name` exists under another domain -> `Unauthorized`;
    /// 5. name unknown everywhere -> `InvalidPrecondition`.
    ///
    /// Does not execute steps or mutate any state.
    pub fn replay<'a>(
        &'a self,
        domain: &str,
        name: &str,
        args: &[(&str, &str)],
    ) -> EngineResult<&'a Recipe> {
        let mut names: BTreeSet<&str> = BTreeSet::new();
        for (arg_name, arg_value) in args {
            let arg_name = arg_name.trim();
            if arg_name.is_empty() || arg_value.trim().is_empty() {
                return Err(EngineError::InvalidPrecondition);
            }
            if !names.insert(arg_name) {
                return Err(EngineError::InvalidPrecondition);
            }
        }
        if name.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let domain = normalize_domain(domain)?;
        let key = (domain, name.to_string());
        if let Some(history) = self.entries.get(&key) {
            // Entries are only created by `save`, which always pushes a version.
            let latest = history
                .last()
                .expect("a saved entry always retains at least one recipe version");
            if latest.params.len() != names.len() {
                return Err(EngineError::InvalidPrecondition);
            }
            if !latest
                .params
                .iter()
                .all(|param| names.contains(param.as_str()))
            {
                return Err(EngineError::InvalidPrecondition);
            }
            return Ok(latest);
        }
        if self
            .entries
            .keys()
            .any(|(_, saved_name)| saved_name == name)
        {
            return Err(EngineError::Unauthorized);
        }
        Err(EngineError::InvalidPrecondition)
    }

    /// Number of distinct `(domain, name)` entries (not total versions).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no recipe has been saved.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total number of retained recipe versions across all entries.
    pub fn total_versions(&self) -> usize {
        self.entries.values().map(Vec::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_domain_trims_lowercases_and_accepts_plain_hosts() {
        assert_eq!(normalize_domain("Example.COM"), Ok("example.com".into()));
        assert_eq!(
            normalize_domain("  EXAMPLE.com \t"),
            Ok("example.com".into())
        );
        assert_eq!(
            normalize_domain("sub.Example.co.uk"),
            Ok("sub.example.co.uk".into())
        );
    }

    #[test]
    fn normalize_domain_rejects_blank_whitespace_and_malformed_forms() {
        for bad in [
            "",
            "   ",
            "exa mple.com",
            "ex\tample.com",
            "https://example.com",
            "example.com/path",
            "example.com*",
            "*.example.com",
            "user@example.com",
            "example.com:8080",
            "example.com?x=1",
            ".example.com",
            "example.com.",
            "example..com",
        ] {
            assert_eq!(
                normalize_domain(bad),
                Err(EngineError::InvalidPrecondition),
                "domain {bad:?} must be rejected"
            );
        }
    }

    #[test]
    fn save_requires_success_and_failure_does_not_consume_versions() {
        let mut book = RecipeBook::new();
        assert_eq!(
            book.save(
                "example.com",
                "login",
                &[],
                &["open"],
                "run-1",
                RunOutcome::Failed
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save(
                "example.com",
                "login",
                &[],
                &["open"],
                "run-2",
                RunOutcome::Canceled
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(book.is_empty());
        assert_eq!(book.len(), 0);
        assert_eq!(book.total_versions(), 0);

        let saved = book
            .save(
                "example.com",
                "login",
                &["user"],
                &["open /login"],
                "run-3",
                RunOutcome::Succeeded,
            )
            .unwrap();
        assert_eq!(saved.version(), 1);
        assert_eq!(saved.source_run_id(), "run-3");
    }

    #[test]
    fn empty_params_are_valid_and_recipe_accessors_round_trip() {
        let mut book = RecipeBook::new();
        let saved = book
            .save(
                " EXAMPLE.com ",
                "ping",
                &[],
                &["step one", "step two"],
                "run-9",
                RunOutcome::Succeeded,
            )
            .unwrap();
        assert_eq!(saved.domain(), "example.com");
        assert_eq!(saved.name(), "ping");
        assert_eq!(saved.version(), 1);
        assert!(saved.params().is_empty());
        assert_eq!(
            saved.steps(),
            &["step one".to_string(), "step two".to_string()]
        );
        assert_eq!(saved.source_run_id(), "run-9");
        assert_eq!(book.total_versions(), 1);
    }

    #[test]
    fn versions_are_monotonic_and_history_is_retained_per_domain_name() {
        let mut book = RecipeBook::new();
        for (idx, run_id) in ["r1", "r2", "r3"].iter().enumerate() {
            let saved = book
                .save(
                    "example.com",
                    "checkout",
                    &["item"],
                    &["click buy"],
                    run_id,
                    RunOutcome::Succeeded,
                )
                .unwrap();
            assert_eq!(saved.version(), idx as u64 + 1);
        }
        let history = book.versions("EXAMPLE.COM", "checkout");
        assert_eq!(history.len(), 3);
        let versions: Vec<u64> = history.iter().map(|r| r.version()).collect();
        assert_eq!(versions, vec![1, 2, 3]);
        let run_ids: Vec<&str> = history.iter().map(|r| r.source_run_id()).collect();
        assert_eq!(run_ids, vec!["r1", "r2", "r3"]);
        assert_eq!(book.latest("example.com", "checkout").unwrap().version(), 3);
    }

    #[test]
    fn same_name_in_other_domain_is_isolated() {
        let mut book = RecipeBook::new();
        book.save(
            "example.com",
            "op",
            &[],
            &["s"],
            "r1",
            RunOutcome::Succeeded,
        )
        .unwrap();
        book.save("other.com", "op", &[], &["s"], "r2", RunOutcome::Succeeded)
            .unwrap();
        assert_eq!(book.len(), 2);
        assert_eq!(book.total_versions(), 2);
        assert_eq!(book.latest("example.com", "op").unwrap().version(), 1);
        assert_eq!(book.latest("other.com", "op").unwrap().version(), 1);
        assert!(book.latest("www.example.com", "op").is_none());
        assert!(book.versions("www.example.com", "op").is_empty());
        assert!(book.latest("https://example.com", "op").is_none());
    }

    #[test]
    fn replay_rejects_duplicate_blank_and_mismatched_args() {
        let mut book = RecipeBook::new();
        book.save(
            "example.com",
            "search",
            &["query", "page"],
            &["fill"],
            "r1",
            RunOutcome::Succeeded,
        )
        .unwrap();
        assert_eq!(
            book.replay(
                "example.com",
                "search",
                &[("query", "q"), ("query", "q2"), ("page", "1")]
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.replay("example.com", "search", &[("query", "q"), ("page", "  ")]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.replay("example.com", "search", &[("query", "q")]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.replay(
                "example.com",
                "search",
                &[("query", "q"), ("page", "1"), ("extra", "x")]
            ),
            Err(EngineError::InvalidPrecondition)
        );
        let ok = book
            .replay("example.com", "search", &[("page", "1"), ("query", "q")])
            .unwrap();
        assert_eq!(ok.version(), 1);
    }

    #[test]
    fn replay_checks_order_and_cross_domain_unauthorized() {
        let mut book = RecipeBook::new();
        book.save(
            "example.com",
            "op",
            &["a"],
            &["s"],
            "r1",
            RunOutcome::Succeeded,
        )
        .unwrap();
        assert_eq!(
            book.replay("other.com", "op", &[("a", "1")]),
            Err(EngineError::Unauthorized)
        );
        // Cross-domain check wins over missing args check for a foreign domain,
        // because args are validated only for well-formedness first.
        assert_eq!(
            book.replay("other.com", "op", &[]),
            Err(EngineError::Unauthorized)
        );
        // Invalid domain still fails precondition before the cross-domain check.
        assert_eq!(
            book.replay("https://example.com", "op", &[("a", "1")]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.replay("example.com", "op", &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.replay("example.com", "unknown", &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.replay("example.com", "  ", &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.replay("example.com", "op", &[(" ", "1")]),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn save_rejects_bad_names_steps_params_and_run_ids() {
        let mut book = RecipeBook::new();
        assert_eq!(
            book.save(
                "example.com",
                "op",
                &[],
                &["s"],
                "  ",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save("example.com", " ", &[], &["s"], "r1", RunOutcome::Succeeded),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save(
                "example.com",
                "a b",
                &[],
                &["s"],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save("example.com", "op", &[], &[], "r1", RunOutcome::Succeeded),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save(
                "example.com",
                "op",
                &[],
                &["  "],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save(
                "example.com",
                "op",
                &["  "],
                &["s"],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save(
                "example.com",
                "op",
                &["a b"],
                &["s"],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save(
                "example.com",
                "op",
                &["a", "a"],
                &["s"],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            book.save(
                "*.example.com",
                "op",
                &[],
                &["s"],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(book.is_empty());
        assert_eq!(book.total_versions(), 0);
    }
}
