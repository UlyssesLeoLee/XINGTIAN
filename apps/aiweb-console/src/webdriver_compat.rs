//! W3C WebDriver REST subset (`{ "value": ... }` envelope + W3C error strings).
//!
//! Session ids are pool `session_id` strings; WebDriver element identifiers use
//! the standard key `"element-6066-11e4-a52e-4f735466cecf"` wrapping pool
//! `element_ref` strings. JavaScript endpoints (`/execute/sync`,
//! `/execute/async`) and form value endpoints (`/element/{id}/value`) MUST return
//! `unsupported operation` (or `invalid argument` for value-less actions) rather
//! than faking execution.

use crate::headless_http::{HttpRequest, HttpResponse};
use crate::headless_pool::HeadlessPool;

pub const W3C_ELEMENT_KEY: &str = "element-6066-11e4-a52e-4f735466cecf";

pub fn handle_webdriver_request(pool: &HeadlessPool, req: &HttpRequest) -> HttpResponse {
    let _ = (pool, req);
    HttpResponse::error(&crate::headless_pool::PoolError::new(
        "not_implemented",
        "WebDriver router not implemented yet",
    ))
}
