//! 边界声明（中文）：本地回环控制台 HTTP 请求分帧夹具回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。
//! 仅以确定性分块 `Read` 模拟器驱动进程内 `read_request`/`parse_request`/`handle_request`；
//! 不联网、不读写文件系统、不启动线程或进程、不使用时钟或随机数。
//!
//! Boundary (English): deterministic in-process HTTP framing regression fixture;
//! NOT browser / headless browser / sandbox / security / durable audit acceptance evidence.

#[path = "../src/api.rs"]
mod api;
#[path = "../src/contract.rs"]
mod contract;
#[path = "../src/http.rs"]
mod http;
#[path = "../src/scenarios.rs"]
mod scenarios;
#[path = "../src/session.rs"]
mod session;
#[path = "../src/trace.rs"]
mod trace;
#[path = "../src/transcript.rs"]
mod transcript;
#[path = "../src/ui.rs"]
mod ui;

/// Deterministic reader returning at most `sizes[i]` bytes per `read` call.
struct Chunked<'a> {
    data: &'a [u8],
    sizes: Vec<usize>,
    offset: usize,
}

impl<'a> Chunked<'a> {
    fn new(data: &'a [u8], sizes: Vec<usize>) -> Self {
        Self {
            data,
            sizes,
            offset: 0,
        }
    }
}

impl std::io::Read for Chunked<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let size = self.sizes.first().copied().unwrap_or(0);
        if self.sizes.len() > 1 {
            self.sizes.remove(0);
        }
        let n = size.min(buf.len()).min(self.data.len() - self.offset);
        buf[..n].copy_from_slice(&self.data[self.offset..self.offset + n]);
        self.offset += n;
        Ok(n)
    }
}

fn begin() -> std::sync::MutexGuard<'static, ()> {
    let guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    guard
}

#[test]
fn red_p8_07_chunked_post_body_complete() {
    let _guard = begin();
    let digest = transcript::transcript_digest();
    let body = format!("{{\"digest\":\"{digest}\"}}");
    let header = format!(
        "POST /api/compare HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let raw = format!("{header}{body}");
    assert_eq!(body.len(), 77, "64-hex digest + JSON envelope");

    // Header alone, then body split in two segments, mirroring segmented TCP delivery.
    let mut reader = Chunked::new(raw.as_bytes(), vec![header.len(), 30, body.len() - 30, 64]);
    let framed = http::read_request(&mut reader).expect("chunked POST must be reassembled");
    assert_eq!(framed, raw, "raw request must be complete");
    assert_eq!(
        reader.offset,
        raw.len(),
        "declared body must be fully consumed"
    );

    let parsed = http::parse_request(&framed).expect("framed POST must parse");
    assert_eq!(parsed.method, "POST");
    assert_eq!(parsed.path, "/api/compare");
    assert_eq!(parsed.body, body);

    let response = api::handle_request(&framed);
    assert_eq!(response.status, 200, "body: {}", response.body);
    assert!(
        response.body.contains("\"match\":true"),
        "body: {}",
        response.body
    );
    assert!(response.body.contains(&digest), "body: {}", response.body);
}

#[test]
fn red_p8_07_content_length_framing_stops_at_declared_body() {
    let body = "{\"command\":\"demo\"}";
    let header = format!(
        "POST /api/invoke HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let trailing = "POST /api/reset HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    let raw = format!("{header}{body}{trailing}");
    let mut reader = Chunked::new(
        raw.as_bytes(),
        vec![header.len(), body.len(), trailing.len()],
    );
    let framed = http::read_request(&mut reader).expect("first framed request");
    assert_eq!(framed, format!("{header}{body}"));
    assert!(!framed.contains("/api/reset"));
    assert_eq!(
        reader.offset,
        header.len() + body.len(),
        "trailing request bytes must not be consumed"
    );
    let parsed = http::parse_request(&framed).expect("parsed first request");
    assert_eq!(parsed.body.len(), body.len());
    assert_eq!(parsed.body, body);
}

#[test]
fn red_p8_07_oversized_framed_request_rejected() {
    let declared = format!(
        "POST /api/compare HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n",
        65_537
    );
    assert_eq!(http::read_request(&mut declared.as_bytes()), None);

    let header = "POST /api/compare HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 70000\r\n\r\n";
    let mut padded = header.as_bytes().to_vec();
    padded.extend(vec![b'a'; 65_536]);
    let mut reader = Chunked::new(&padded, vec![header.len(), 65_536]);
    assert_eq!(http::read_request(&mut reader), None);
}

#[test]
fn red_p8_07_invalid_content_length_or_truncated_body_rejected() {
    for raw in [
        "POST /api/compare HTTP/1.1\r\nContent-Length: abc\r\n\r\n{}",
        "POST /api/compare HTTP/1.1\r\nContent-Length: -1\r\n\r\n{}",
        "POST /api/compare HTTP/1.1\r\nContent-Length: 5\r\n\r\nabc",
    ] {
        assert_eq!(
            http::read_request(&mut raw.as_bytes()),
            None,
            "case: {raw:?}"
        );
    }
    let get = "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    let mut reader = Chunked::new(get.as_bytes(), vec![12, 20, 64]);
    let framed = http::read_request(&mut reader).expect("GET without Content-Length");
    assert_eq!(framed, get);
    assert_eq!(
        http::parse_request(&framed).map(|r| r.body),
        Some(String::new())
    );
}
