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
}
