//! Non-pinned pure sections and HTML composition helpers for `ui::page_html`.
//!
//! Keeping these pure builders separate lets both the library and binary share
//! them without duplicating UI source modules in the binary crate root.

pub mod panels;
pub mod stage;
pub mod theme;

/// Concatenates ordered page fragments without altering whitespace or bytes.
pub fn compose_html(parts: &[&str]) -> String {
    parts.iter().copied().collect()
}
