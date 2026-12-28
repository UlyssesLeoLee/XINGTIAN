//! 边界声明：受控进程内夹具；不是浏览器 / 无头浏览器 / 沙箱 / 安全验收；
//! 仅监听回环地址，供 AI 调用展示。
//! Boundary: controlled in-process fixture; NOT browser / headless browser /
//! sandbox / security acceptance; loopback-only listener for AI invocation display.

/// Fixed response value object for the fixture console.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub reason: &'static str,
    pub content_type: &'static str,
    pub body: String,
}

/// Parsed request value object. Headers are consumed but not retained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub body: String,
}

const MAX_RAW_LEN: usize = 65_536;
const MAX_REQUEST_LINE_LEN: usize = 8_192;

/// Locate the end of the HTTP header block, matching `parse_request` delimiter
/// precedence (`\r\n\r\n` first, then `\n\n`).
fn header_end(raw: &[u8]) -> Option<usize> {
    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(pos + 4)
    } else {
        raw.windows(2).position(|w| w == b"\n\n").map(|pos| pos + 2)
    }
}

fn trim_ows(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| *b != b' ' && *b != b'\t')
        .unwrap_or(bytes.len());
    let end = bytes[start..]
        .iter()
        .rposition(|b| *b != b' ' && *b != b'\t')
        .map(|pos| start + pos + 1)
        .unwrap_or(start);
    &bytes[start..end]
}

/// Parse the declared `Content-Length` from a header block. Missing means 0;
/// duplicate or non-decimal values are rejected.
fn declared_content_length(head: &[u8]) -> Option<usize> {
    let mut found: Option<usize> = None;
    for line in head.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let Some(colon) = line.iter().position(|&b| b == b':') else {
            continue;
        };
        if !line[..colon].eq_ignore_ascii_case(b"content-length") {
            continue;
        }
        if found.is_some() {
            return None;
        }
        let value = trim_ows(&line[colon + 1..]);
        if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let mut len: usize = 0;
        for &digit in value {
            len = len.checked_mul(10)?.checked_add((digit - b'0') as usize)?;
        }
        found = Some(len);
    }
    Some(found.unwrap_or(0))
}

/// Read one framed HTTP/1.1 request from a std-only loopback stream.
/// Loops until the declared `Content-Length` body is complete or EOF; rejects
/// oversized or truncated input instead of handing it to `parse_request`.
pub fn read_request<R: std::io::Read>(reader: &mut R) -> Option<String> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let read = reader.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..read]);
        if raw.len() > MAX_RAW_LEN {
            return None;
        }
        let Some(end) = header_end(&raw) else {
            continue;
        };
        let body_len = declared_content_length(&raw[..end])?;
        if body_len > MAX_RAW_LEN - end {
            return None;
        }
        let needed = end + body_len;
        if raw.len() >= needed {
            return Some(String::from_utf8_lossy(&raw[..needed]).into_owned());
        }
    }
    None
}

/// Parse one HTTP/1.1 request. Any malformed or oversized input yields `None`.
pub fn parse_request(raw: &str) -> Option<Request> {
    if raw.len() > MAX_RAW_LEN {
        return None;
    }
    let (head, body) = if let Some(pos) = raw.find("\r\n\r\n") {
        (&raw[..pos], &raw[pos + 4..])
    } else {
        let pos = raw.find("\n\n")?;
        (&raw[..pos], &raw[pos + 2..])
    };
    let mut lines = head.lines();
    let request_line = lines.next()?;
    if request_line.len() > MAX_REQUEST_LINE_LEN {
        return None;
    }
    for header in lines {
        if header.is_empty() || !header.contains(':') {
            return None;
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?;
    let path = parts.next()?;
    let version = parts.next()?;
    if parts.next().is_some() || method.is_empty() || path.is_empty() {
        return None;
    }
    if !path.starts_with('/') || version != "HTTP/1.1" {
        return None;
    }
    Some(Request {
        method: method.to_string(),
        path: path.to_string(),
        body: body.to_string(),
    })
}

/// Deterministic JSON string escaping shared by every console JSON payload.
pub fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Render a response with fixed, security-neutral headers and CRLF framing.
pub fn render_response(response: &Response) -> String {
    format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n{}",
        response.status,
        response.reason,
        response.content_type,
        response.body.len(),
        response.body
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_request() {
        let raw = "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nAccept: application/json\r\n\r\n";
        assert_eq!(
            parse_request(raw),
            Some(Request {
                method: "GET".into(),
                path: "/api/health".into(),
                body: String::new(),
            })
        );
    }

    #[test]
    fn parse_request_with_body() {
        let raw = "POST /api/invoke HTTP/1.1\r\nContent-Length: 18\r\n\r\n{\"command\":\"demo\"}";
        assert_eq!(
            parse_request(raw),
            Some(Request {
                method: "POST".into(),
                path: "/api/invoke".into(),
                body: "{\"command\":\"demo\"}".into(),
            })
        );
    }

    #[test]
    fn parse_malformed_requests() {
        for raw in [
            "",
            "\r\n\r\n",
            "GET relative/path HTTP/1.1\r\n\r\n",
            "GET / HTTP/2.0\r\n\r\n",
            "GET / HTTP/1.1 extra\r\n\r\n",
            "GET / HTTP/1.1",
        ] {
            assert_eq!(parse_request(raw), None, "case: {raw:?}");
        }
    }

    #[test]
    fn parse_oversized_raw_rejected() {
        let raw = format!(
            "GET / HTTP/1.1\r\nX-Pad: {}\r\n\r\n",
            "a".repeat(MAX_RAW_LEN)
        );
        assert_eq!(parse_request(&raw), None);
    }

    #[test]
    fn parse_long_request_line_rejected() {
        let path = format!("/{}", "a".repeat(MAX_REQUEST_LINE_LEN));
        let raw = format!("GET {path} HTTP/1.1\r\n\r\n");
        assert_eq!(parse_request(&raw), None);
    }

    #[test]
    fn render_response_headers_and_body() {
        let response = Response {
            status: 200,
            reason: "OK",
            content_type: "application/json; charset=utf-8",
            body: "{\"ok\":true}".into(),
        };
        let rendered = render_response(&response);
        assert!(rendered.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(rendered.contains("\r\nContent-Type: application/json; charset=utf-8\r\n"));
        assert!(rendered.contains("\r\nContent-Length: 11\r\n"));
        assert!(rendered.contains("\r\nConnection: close\r\n"));
        assert!(rendered.contains("\r\nCache-Control: no-store\r\n"));
        assert!(rendered.contains("\r\nX-Content-Type-Options: nosniff\r\n\r\n"));
        assert!(rendered.ends_with(&response.body));
    }

    #[test]
    fn json_escape_special_characters() {
        assert_eq!(json_escape("plain"), "plain");
        assert_eq!(json_escape("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(json_escape("l1\nl2\tl3\r"), "l1\\nl2\\tl3\\r");
        assert_eq!(json_escape("\u{01}"), "\\u0001");
    }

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

    #[test]
    fn unit_read_request_reassembles_chunked_body() {
        let raw = b"POST /api/compare HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 18\r\n\r\n{\"command\":\"demo\"}";
        let mut reader = Chunked::new(raw, vec![40, 7, 11, 100]);
        let framed = read_request(&mut reader).expect("chunked request");
        assert_eq!(framed.as_bytes(), raw);
        let request = parse_request(&framed).expect("parsed request");
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/api/compare");
        assert_eq!(request.body, "{\"command\":\"demo\"}");
    }

    #[test]
    fn unit_read_request_invalid_content_length_rejected() {
        for value in ["abc", "-1", "+5", "5 5", "0x5"] {
            let raw = format!("POST /api/compare HTTP/1.1\r\nContent-Length: {value}\r\n\r\n{{}}");
            let mut reader = raw.as_bytes();
            assert_eq!(read_request(&mut reader), None, "case: {value:?}");
        }
        let dup = b"POST /api/compare HTTP/1.1\r\nContent-Length: 2\r\ncontent-length: 2\r\n\r\n{}";
        assert_eq!(read_request(&mut dup.as_slice()), None);
    }

    #[test]
    fn unit_read_request_oversized_framed_request_rejected() {
        let declared = format!(
            "POST /api/compare HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            MAX_RAW_LEN + 1
        );
        assert_eq!(read_request(&mut declared.as_bytes()), None);
        let mut padded = b"POST /api/compare HTTP/1.1\r\nContent-Length: 70000\r\n\r\n".to_vec();
        padded.extend(vec![b'a'; MAX_RAW_LEN]);
        let mut reader = Chunked::new(
            &padded,
            vec![
                100, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 4096,
                4096, 4096, 4096, 4096,
            ],
        );
        assert_eq!(read_request(&mut reader), None);
    }

    #[test]
    fn unit_read_request_truncated_body_rejected() {
        let raw = b"POST /api/compare HTTP/1.1\r\nContent-Length: 5\r\n\r\nabc";
        let mut reader = Chunked::new(raw, vec![10, 10, 10, 10, 10]);
        assert_eq!(read_request(&mut reader), None);
        assert_eq!(read_request(&mut b"".as_slice()), None);
    }

    #[test]
    fn unit_read_request_stops_at_declared_body() {
        let raw =
            b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\nGET /api/report HTTP/1.1\r\n\r\n";
        let mut reader = raw.as_slice();
        let framed = read_request(&mut reader).expect("framed GET");
        assert_eq!(
            framed,
            "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
        );
        assert_eq!(
            parse_request(&framed).map(|r| r.path),
            Some("/api/health".into())
        );
    }
}
