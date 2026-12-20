//! P5-01 placeholder: localhost JSON dispatch API.
//! Controlled in-process fixture only; NOT browser/sandbox/network acceptance.

use crate::http::Response;

pub fn handle_request(_request: &str) -> Response {
    let _manifest = aiweb_core::capability_manifest::CapabilityManifest::current();
    Response {
        status: 501,
        reason: "Not Implemented",
        content_type: "application/json; charset=utf-8",
        body: "{\"ok\":false,\"error\":\"placeholder\"}".into(),
    }
}
