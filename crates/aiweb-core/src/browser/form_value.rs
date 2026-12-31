//! In-memory live DOM text form value state machine for [`BrowserSession`].
//!
//! Semantics (fixed and pinned by tests):
//! - `fill` replaces the live value; `type` appends text to the live value.
//! - Live values are separate from the HTML `value` attribute (DOM attributes are
//!   never mutated). Text/textarea initial values come from the HTML `value`
//!   attribute / textarea text content; `<select>` initial value is the first
//!   `<option selected>` value (if any), else the first non-disabled `<option>`
//!   value, else the first option value, else `""`. Option value is the option's
//!   `value` attribute when present, else its trimmed text content.
//! - `type=file` is refused (no file upload model); `checkbox`/`radio` and other
//!   non-text input types are refused; non-form elements are refused.
//! - Values are capped at 64 KiB (`> 65536` UTF-8 bytes refused; exactly `65536`
//!   bytes allowed). Failed `fill`/`type` never partially mutates live state.
//! - `<select>` writes validate that the target option value exists among the
//!   select's descendant `<option>` elements (`type` on `<select>` appends to the
//!   current live value and validates the resulting value).
//! - Password values are masked as fixed `********` in layout/snapshot labels and
//!   in display helpers; `input_value` returns the real live value for automation.
//! - Successful navigation resets the live map from the new DOM's initial values;
//!   failed navigation leaves the old DOM and old live values intact.
//! - No JavaScript `input`/`change` events are dispatched and no form submission
//!   or action POST occurs.

use super::{engine_error_code, BrowserSession};
use crate::html::{HtmlDocument, NodeId};
pub use crate::layout::PASSWORD_MASK;
use std::collections::HashMap;
use std::fmt;

/// Maximum live form value size in UTF-8 bytes (64 KiB = 65536 bytes).
pub const MAX_FORM_VALUE_BYTES: usize = 65_536;

/// Structured error for live form value operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormValueError {
    /// Node does not exist as an element in the current document.
    NoSuchElement,
    /// Element is not a supported text form control, or input is otherwise invalid.
    InvalidElement(String),
    /// Target `<option>` value does not exist for a `<select>`.
    InvalidOption(String),
    /// Live value byte length exceeds [`MAX_FORM_VALUE_BYTES`].
    ValueTooLarge { len: usize },
    /// Handoff ownership or epoch fencing rejected the agent step.
    ControlConflict(&'static str),
}

impl fmt::Display for FormValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchElement => write!(f, "no_such_element: node not found in current document"),
            Self::InvalidElement(msg) => write!(f, "invalid_argument: {msg}"),
            Self::InvalidOption(msg) => write!(f, "invalid_argument: {msg}"),
            Self::ValueTooLarge { len } => write!(
                f,
                "invalid_argument: form value length {len} bytes exceeds limit of {MAX_FORM_VALUE_BYTES} bytes"
            ),
            Self::ControlConflict(code) => {
                write!(f, "control_owner_conflict: handoff rejected form step ({code})")
            }
        }
    }
}

impl std::error::Error for FormValueError {}

pub(crate) fn input_type(doc: &HtmlDocument, node_id: NodeId) -> String {
    let raw = doc
        .attr(node_id, "type")
        .unwrap_or("text")
        .trim()
        .to_ascii_lowercase();
    if raw.is_empty() {
        "text".to_string()
    } else {
        raw
    }
}

pub(crate) fn is_password_input(doc: &HtmlDocument, node_id: NodeId) -> bool {
    doc.tag_name(node_id) == Some("input") && input_type(doc, node_id) == "password"
}

/// Button-like input types (besides file/checkbox/radio) outside the text model.
fn is_button_input_type(ty: &str) -> bool {
    matches!(ty, "submit" | "button" | "reset" | "image")
}

fn option_value(doc: &HtmlDocument, option_id: NodeId) -> String {
    match doc.attr(option_id, "value") {
        Some(v) => v.to_string(),
        None => doc.text_content(option_id).trim().to_string(),
    }
}

fn descendant_options(doc: &HtmlDocument, select_id: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    if select_id >= doc.nodes.len() {
        return out;
    }
    let mut stack: Vec<NodeId> = doc.nodes[select_id]
        .children
        .iter()
        .rev()
        .copied()
        .collect();
    while let Some(cur) = stack.pop() {
        if cur >= doc.nodes.len() {
            continue;
        }
        if doc.tag_name(cur) == Some("option") {
            out.push(cur);
        }
        for &child in doc.nodes[cur].children.iter().rev() {
            stack.push(child);
        }
    }
    out
}

fn select_initial_value(doc: &HtmlDocument, select_id: NodeId) -> String {
    let options = descendant_options(doc, select_id);
    if let Some(&sel) = options
        .iter()
        .find(|&&opt| doc.attr(opt, "selected").is_some())
    {
        return option_value(doc, sel);
    }
    if let Some(&first_enabled) = options
        .iter()
        .find(|&&opt| doc.attr(opt, "disabled").is_none())
    {
        return option_value(doc, first_enabled);
    }
    options
        .first()
        .map(|&opt| option_value(doc, opt))
        .unwrap_or_default()
}

/// Validate that `node_id` is a supported interactive text form control.
pub fn validate_form_target(doc: &HtmlDocument, node_id: NodeId) -> Result<(), FormValueError> {
    if node_id >= doc.nodes.len() || doc.tag_name(node_id).is_none() {
        return Err(FormValueError::NoSuchElement);
    }
    let tag = doc.tag_name(node_id).unwrap_or("");
    match tag {
        "input" => {
            let ty = input_type(doc, node_id);
            // Explicit file rejection branch (file upload model is unsupported).
            if ty == "file" {
                return Err(FormValueError::InvalidElement(
                    "input type=file is not supported: file upload has no writable DOM model"
                        .to_string(),
                ));
            }
            if ty == "checkbox" || ty == "radio" {
                return Err(FormValueError::InvalidElement(format!(
                    "input type={ty} is not part of the text value model"
                )));
            }
            if is_button_input_type(&ty) {
                return Err(FormValueError::InvalidElement(format!(
                    "input type={ty} is a button control, not a text form value target"
                )));
            }
            // Remaining types: text/search/tel/url/email/password and text-like
            // fallbacks (e.g. number/tel/url) use their string value representation.
            Ok(())
        }
        "textarea" | "select" => Ok(()),
        _ => Err(FormValueError::InvalidElement(format!(
            "<{tag}> is not a supported text form control (expected input text-like, textarea or select)"
        ))),
    }
}

/// Initial live value for a node if it is a supported text form control.
pub fn initial_node_value(doc: &HtmlDocument, node_id: NodeId) -> Option<String> {
    validate_form_target(doc, node_id).ok()?;
    match doc.tag_name(node_id)? {
        "input" => Some(doc.attr(node_id, "value").unwrap_or("").to_string()),
        "textarea" => Some(doc.text_content(node_id)),
        "select" => Some(select_initial_value(doc, node_id)),
        _ => None,
    }
}

pub(crate) fn initial_live_values(doc: &HtmlDocument) -> HashMap<NodeId, String> {
    let mut map = HashMap::new();
    for tag in ["input", "textarea", "select"] {
        for id in doc.elements_by_tag(tag) {
            if let Some(v) = initial_node_value(doc, id) {
                map.insert(id, v);
            }
        }
    }
    map
}

fn select_has_option(doc: &HtmlDocument, select_id: NodeId, value: &str) -> bool {
    descendant_options(doc, select_id)
        .into_iter()
        .any(|opt| option_value(doc, opt) == value)
}

impl BrowserSession {
    fn current_live_value(&self, node_id: NodeId) -> String {
        self.live_values
            .get(&node_id)
            .cloned()
            .or_else(|| initial_node_value(&self.doc, node_id))
            .unwrap_or_default()
    }

    fn validate_value_for_node(&self, node_id: NodeId, next: &str) -> Result<(), FormValueError> {
        if next.len() > MAX_FORM_VALUE_BYTES {
            return Err(FormValueError::ValueTooLarge { len: next.len() });
        }
        if self.doc.tag_name(node_id) == Some("select")
            && !select_has_option(&self.doc, node_id, next)
        {
            return Err(FormValueError::InvalidOption(format!(
                "select option with value '{next}' does not exist among options"
            )));
        }
        Ok(())
    }

    /// Replace the live form value (`fill` semantics). Does not touch HTML attributes.
    pub fn form_fill(&mut self, node_id: NodeId, value: &str) -> Result<(), FormValueError> {
        validate_form_target(&self.doc, node_id)?;
        self.validate_value_for_node(node_id, value)?;
        self.live_values.insert(node_id, value.to_string());
        self.relayout();
        Ok(())
    }

    /// Append text to the live form value (`type` semantics). Does not touch HTML attributes.
    pub fn form_type(&mut self, node_id: NodeId, text: &str) -> Result<(), FormValueError> {
        validate_form_target(&self.doc, node_id)?;
        let mut next = self.current_live_value(node_id);
        next.push_str(text);
        self.validate_value_for_node(node_id, &next)?;
        self.live_values.insert(node_id, next);
        self.relayout();
        Ok(())
    }

    /// Epoch-fenced agent replace (`fill`), checking `HandoffSession` before writing.
    pub fn agent_fill(
        &mut self,
        epoch: u64,
        node_id: NodeId,
        value: &str,
    ) -> Result<(), FormValueError> {
        self.handoff
            .agent_step(epoch, "fill")
            .map_err(|e| FormValueError::ControlConflict(engine_error_code(&e)))?;
        self.form_fill(node_id, value)
    }

    /// Epoch-fenced agent append (`type`), checking `HandoffSession` before writing.
    pub fn agent_type(
        &mut self,
        epoch: u64,
        node_id: NodeId,
        text: &str,
    ) -> Result<(), FormValueError> {
        self.handoff
            .agent_step(epoch, "type")
            .map_err(|e| FormValueError::ControlConflict(engine_error_code(&e)))?;
        self.form_type(node_id, text)
    }

    /// Read the REAL live value (unmasked even for password, for automation assertions).
    pub fn input_value(&self, node_id: NodeId) -> Result<String, FormValueError> {
        validate_form_target(&self.doc, node_id)?;
        Ok(self.current_live_value(node_id))
    }

    /// Display-safe value for layout/inspection: fixed mask for password inputs,
    /// live text for other supported controls, `None` for non-form controls.
    pub fn display_form_value(&self, node_id: NodeId) -> Option<String> {
        validate_form_target(&self.doc, node_id).ok()?;
        // Password masking branch: never expose secret through display surfaces.
        if is_password_input(&self.doc, node_id) {
            return Some(PASSWORD_MASK.to_string());
        }
        Some(self.current_live_value(node_id))
    }

    /// Whether this node is a password input (for masking `element_info` text).
    pub fn is_password_input(&self, node_id: NodeId) -> bool {
        is_password_input(&self.doc, node_id)
    }
}
