//! Versioned REST API (`/api/v1/...`) routing for the headless engine service.
//! Pure routing over `&HeadlessPool` so every endpoint is unit-testable without
//! opening a socket. Paths equal to `/session` or starting with `/session/`
//! (and `/status`) are delegated to `webdriver_compat`.

use crate::headless_http::{HttpRequest, HttpResponse};
use crate::headless_pool::HeadlessPool;

pub const API_PREFIX: &str = "/api/v1";

pub fn handle_request(pool: &HeadlessPool, req: &HttpRequest) -> HttpResponse {
    let _ = (pool, req);
    HttpResponse::error(
        &crate::headless_pool::PoolError::new("not_implemented", "REST router not implemented yet"),
    )
}
