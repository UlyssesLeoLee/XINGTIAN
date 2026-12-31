//! Fixture console library modules plus the headless automation API, W3C
//! WebDriver subset and MCP server surface for the pure-`std` native HTML/CSS
//! subset engine (`aiweb_core`).
//!
//! Honesty boundary: this crate exposes the native in-process HTML/CSS subset
//! layout and software rasterizer as a local service. It executes NO JavaScript,
//! performs NO HTTPS/TLS, defaults to loopback-only HTTP egress (`file://` local
//! files and internal `about:` pages remain available), binds HTTP listeners to
//! `127.0.0.1` only, keeps all sessions/cookies/events in process memory (lost on
//! restart, `NOT durable audit evidence`), and is NOT Chromium/WebKit compatible
//! and NOT a security/sandbox acceptance artifact.

// Fixture console library modules (shared by integration tests and the bin target).
pub mod api;
pub mod contract;
pub mod http;
pub mod scenarios;
pub mod session;
pub mod trace;
pub mod transcript;
pub mod ui;
pub mod ui_sections;

// Headless automation API modules.
pub mod headless_api;
pub mod headless_http;
pub mod headless_json;
pub mod headless_png;
pub mod headless_pool;
pub mod mcp_catalog;
pub mod mcp_protocol;
pub mod mcp_tools;
pub mod perf_stats;
pub mod webdriver_compat;
