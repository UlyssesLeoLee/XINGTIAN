//! Pure-std RFC 6455 WebSocket client (loopback `ws://` only, no TLS).
//! Client frames are ALWAYS masked; server frames MUST be unmasked (fail-closed otherwise).

use crate::sha::{base64_encode, sha1, ws_accept_value};
use std::fmt;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const MAX_MESSAGE_BYTES: u64 = 67_108_864; // 64 MiB

static GLOBAL_NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub enum WsError {
    MessageTooBig(u64),
    FailClosed(String),
    Protocol(String),
    Io(String),
    Timeout(String),
    Closed(String),
    Handshake(String),
}

impl fmt::Display for WsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WsError::MessageTooBig(n) => {
                write!(f, "MessageTooBig: payload {n} exceeds MAX_MESSAGE_BYTES ({MAX_MESSAGE_BYTES})")
            }
            WsError::FailClosed(m) => write!(f, "FailClosed: {m}"),
            WsError::Protocol(m) => write!(f, "WsProtocol: {m}"),
            WsError::Io(m) => write!(f, "WsIo: {m}"),
            WsError::Timeout(m) => write!(f, "WsTimeout: {m}"),
            WsError::Closed(m) => write!(f, "WsClosed: {m}"),
            WsError::Handshake(m) => write!(f, "WsHandshake: {m}"),
        }
    }
}

impl std::error::Error for WsError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameHeader {
    pub fin: bool,
    pub rsv: u8,
    pub opcode: u8,
    pub masked: bool,
    pub payload_len: u64,
}

/// Validate frame header invariants BEFORE any payload allocation happens.
/// `server_frame = true` when validating frames received FROM server (must be unmasked).
pub fn validate_frame_header(h: &FrameHeader, server_frame: bool) -> Result<(), WsError> {
    if h.rsv != 0 {
        return Err(WsError::FailClosed(format!(
            "RSV bits non-zero ({}) without negotiated extension",
            h.rsv
        )));
    }
    if server_frame && h.masked {
        return Err(WsError::FailClosed(
            "masked server frame rejected per RFC 6455 §5.1".to_string(),
        ));
    }
    if !server_frame && !h.masked {
        return Err(WsError::FailClosed("client frame must be masked".to_string()));
    }
    if h.payload_len > MAX_MESSAGE_BYTES {
        return Err(WsError::MessageTooBig(h.payload_len));
    }
    let is_control = (h.opcode & 0x08) != 0;
    match h.opcode {
        0x0 | 0x1 | 0x2 | 0x8 | 0x9 | 0xA => {}
        other => {
            return Err(WsError::Protocol(format!("unsupported/reserved opcode 0x{other:x}")));
        }
    }
    if is_control {
        if !h.fin {
            return Err(WsError::Protocol("fragmented control frame".to_string()));
        }
        if h.payload_len > 125 {
            return Err(WsError::Protocol(format!(
                "control frame payload {} > 125",
                h.payload_len
            )));
        }
    }
    Ok(())
}

/// Parse a complete frame header slice (2..14 bytes, plus optional 4-byte mask key).
/// Returns (FrameHeader, header_bytes_consumed). Never allocates payload bytes.
pub fn parse_frame_header_prefix(
    prefix: &[u8],
    server_frame: bool,
) -> Result<(FrameHeader, usize), WsError> {
    if prefix.len() < 2 {
        return Err(WsError::Protocol("frame header shorter than 2 bytes".to_string()));
    }
    let b0 = prefix[0];
    let b1 = prefix[1];
    let fin = (b0 & 0x80) != 0;
    let rsv = (b0 >> 4) & 0x07;
    let opcode = b0 & 0x0f;
    let masked = (b1 & 0x80) != 0;
    let len7 = (b1 & 0x7f) as u64;
    let mut offset = 2usize;
    let payload_len = match len7 {
        126 => {
            if prefix.len() < offset + 2 {
                return Err(WsError::Protocol("missing 16-bit extended length".to_string()));
            }
            let n = u16::from_be_bytes([prefix[offset], prefix[offset + 1]]) as u64;
            offset += 2;
            n
        }
        127 => {
            if prefix.len() < offset + 8 {
                return Err(WsError::Protocol("missing 64-bit extended length".to_string()));
            }
            let arr: [u8; 8] = prefix[offset..offset + 8].try_into().unwrap();
            let n = u64::from_be_bytes(arr);
            if (n >> 63) != 0 {
                return Err(WsError::FailClosed(
                    "64-bit length MSB set (forbidden by RFC 6455)".to_string(),
                ));
            }
            offset += 8;
            n
        }
        n => n,
    };
    if masked {
        if prefix.len() < offset + 4 {
            return Err(WsError::Protocol("missing mask key".to_string()));
        }
        offset += 4;
    }
    let h = FrameHeader { fin, rsv, opcode, masked, payload_len };
    validate_frame_header(&h, server_frame)?;
    Ok((h, offset))
}

#[derive(Debug, PartialEq, Eq)]
pub enum AssembleEvent {
    Continue,
    Message(u8, Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close(Vec<u8>),
}

/// Reassembles fragmented data messages and surfaces control frames.
#[derive(Default)]
pub struct FrameAssembler {
    frag_opcode: Option<u8>,
    frag_buf: Vec<u8>,
}

impl FrameAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_frame(
        &mut self,
        h: &FrameHeader,
        payload: &[u8],
    ) -> Result<AssembleEvent, WsError> {
        if payload.len() as u64 != h.payload_len {
            return Err(WsError::Protocol("header/payload length mismatch".to_string()));
        }
        match h.opcode {
            0x8 => Ok(AssembleEvent::Close(payload.to_vec())),
            0x9 => Ok(AssembleEvent::Ping(payload.to_vec())),
            0xA => Ok(AssembleEvent::Pong(payload.to_vec())),
            0x0 => {
                if self.frag_opcode.is_none() {
                    return Err(WsError::Protocol(
                        "continuation frame (0x0) without preceding fragmented message".to_string(),
                    ));
                }
                if (self.frag_buf.len() as u64)
                    .saturating_add(payload.len() as u64)
                    > MAX_MESSAGE_BYTES
                {
                    return Err(WsError::MessageTooBig(MAX_MESSAGE_BYTES + 1));
                }
                self.frag_buf.extend_from_slice(payload);
                if h.fin {
                    let op = self.frag_opcode.take().unwrap();
                    let data = std::mem::take(&mut self.frag_buf);
                    Ok(AssembleEvent::Message(op, data))
                } else {
                    Ok(AssembleEvent::Continue)
                }
            }
            0x1 | 0x2 => {
                if self.frag_opcode.is_some() {
                    return Err(WsError::Protocol(
                        "new data frame started before fragmented message finished".to_string(),
                    ));
                }
                if h.fin {
                    Ok(AssembleEvent::Message(h.opcode, payload.to_vec()))
                } else {
                    self.frag_opcode = Some(h.opcode);
                    self.frag_buf.clear();
                    self.frag_buf.extend_from_slice(payload);
                    Ok(AssembleEvent::Continue)
                }
            }
            _ => Err(WsError::Protocol("invalid opcode in assembler".to_string())),
        }
    }
}

pub fn verify_accept_header(headers_text: &str, sec_key: &str) -> Result<(), WsError> {
    let mut lines = headers_text.split("\r\n");
    let status = lines.next().unwrap_or("");
    let parts: Vec<&str> = status.split_whitespace().collect();
    if parts.len() < 2 || parts[1] != "101" {
        return Err(WsError::Handshake(format!("expected HTTP 101, got '{status}'")));
    }
    let mut found_accept: Option<&str> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("sec-websocket-accept") {
                found_accept = Some(v.trim());
            }
        }
    }
    let accept = found_accept
        .ok_or_else(|| WsError::Handshake("missing Sec-WebSocket-Accept header".to_string()))?;
    let expected = ws_accept_value(sec_key);
    if accept != expected {
        return Err(WsError::Handshake(format!(
            "Sec-WebSocket-Accept mismatch: server sent '{accept}', expected '{expected}'"
        )));
    }
    Ok(())
}

#[allow(dead_code)]
pub fn mask_frame_payload(payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len());
    for (i, &b) in payload.iter().enumerate() {
        out.push(b ^ mask[i % 4]);
    }
    out
}

/// Pure builder for an encoded client frame (always masked) — handy for tests too.
pub fn build_client_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Result<Vec<u8>, WsError> {
    if payload.len() as u64 > MAX_MESSAGE_BYTES {
        return Err(WsError::MessageTooBig(payload.len() as u64));
    }
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode & 0x0f));
    let len = payload.len() as u64;
    if len < 126 {
        out.push(0x80 | (len as u8));
    } else if len < 65536 {
        out.push(0x80 | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&len.to_be_bytes());
    }
    out.extend_from_slice(&mask);
    for (i, &b) in payload.iter().enumerate() {
        out.push(b ^ mask[i % 4]);
    }
    Ok(out)
}

fn mask_hex_key() -> String {
    let nonce = GLOBAL_NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seed_material = format!(
        "route-c-poc-non-CSPRNG-mask-{}-{}-{}",
        std::process::id(),
        nanos,
        nonce
    );
    base64_encode(&sha1(seed_material.as_bytes())[..16])
}

/// Reads exactly `buf.len()` bytes.
/// CRITICAL framing invariant: if `allow_clean_timeout` is true, `WsError::Timeout` is returned
/// ONLY when ZERO bytes were consumed from the stream (clean frame boundary). Once any byte is
/// consumed, timeout never masquerades as clean-boundary timeout; a mid-frame stall (> stall_ms)
/// returns `WsError::Closed` so callers treat the framing as broken rather than misaligning.
fn read_exact_frame_part(
    stream: &mut TcpStream,
    buf: &mut [u8],
    clean_deadline: Instant,
    allow_clean_timeout: bool,
    stall_ms: u64,
) -> Result<(), WsError> {
    let mut filled = 0usize;
    let mut last_progress = Instant::now();
    loop {
        if filled == buf.len() {
            return Ok(());
        }
        let now = Instant::now();
        if allow_clean_timeout && filled == 0 && now >= clean_deadline {
            return Err(WsError::Timeout("read deadline reached at clean frame boundary".to_string()));
        }
        if filled > 0 || !allow_clean_timeout {
            if now.saturating_duration_since(last_progress).as_millis() as u64 > stall_ms {
                return Err(WsError::Closed(format!(
                    "mid-frame stall exceeded {stall_ms}ms after {filled}/{} bytes — connection framing unusable",
                    buf.len()
                )));
            }
        }
        let slice_timeout = Duration::from_millis(50);
        stream
            .set_read_timeout(Some(slice_timeout))
            .map_err(|e| WsError::Io(format!("set_read_timeout failed: {e}")))?;
        match stream.read(&mut buf[filled..]) {
            Ok(0) => {
                return Err(WsError::Closed(format!(
                    "peer closed TCP stream (EOF) after {filled}/{} bytes",
                    buf.len()
                )));
            }
            Ok(n) => {
                filled += n;
                last_progress = Instant::now();
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(e) => return Err(WsError::Io(format!("tcp read error: {e}"))),
        }
    }
}

#[derive(Debug)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
}

pub struct WsStream {
    pub stream: TcpStream,
    assembler: FrameAssembler,
}

impl WsStream {
    pub fn connect(ws_url: &str, timeout_ms: u64) -> Result<Self, WsError> {
        let rest = ws_url
            .strip_prefix("ws://")
            .ok_or_else(|| WsError::Handshake(format!("only ws:// supported, got '{ws_url}'")))?;
        let (authority, path) = match rest.split_once('/') {
            Some((a, p)) => (a, format!("/{p}")),
            None => (rest, "/".to_string()),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (
                h.trim_start_matches('[').trim_end_matches(']'),
                p.parse::<u16>().map_err(|_| WsError::Handshake("bad ws port".to_string()))?,
            ),
            None => (authority, 80u16),
        };
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(|e| WsError::Io(format!("resolve {host}: {e}")))?
            .next()
            .ok_or_else(|| WsError::Io("no address resolved".to_string()))?;
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms.max(100)))
            .map_err(|e| WsError::Io(format!("connect {addr} failed: {e}")))?;
        stream
            .set_nodelay(true)
            .map_err(|e| WsError::Io(format!("set_nodelay: {e}")))?;

        let key = mask_hex_key();
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .set_write_timeout(Some(Duration::from_millis(timeout_ms.max(1000))))
            .map_err(|e| WsError::Io(e.to_string()))?;
        stream
            .write_all(req.as_bytes())
            .map_err(|e| WsError::Io(format!("write handshake failed: {e}")))?;

        // Read headers byte-by-byte so no frame bytes get consumed into leftover buffer.
        let mut hdr = Vec::with_capacity(512);
        let mut byte = [0u8; 1];
        loop {
            read_exact_frame_part(&mut stream, &mut byte, deadline, true, 2000)?;
            hdr.push(byte[0]);
            if hdr.len() > 65536 {
                return Err(WsError::Handshake("HTTP response headers exceed 64 KiB".to_string()));
            }
            if hdr.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let hdr_str = std::str::from_utf8(&hdr)
            .map_err(|e| WsError::Handshake(format!("non-utf8 response headers: {e}")))?;
        verify_accept_header(hdr_str, &key)?;
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .map_err(|e| WsError::Io(e.to_string()))?;
        Ok(Self { stream, assembler: FrameAssembler::new() })
    }

    pub fn send_text(&mut self, text: &str) -> Result<(), WsError> {
        self.send_frame(0x1, text.as_bytes())
    }

    pub fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), WsError> {
        let mask = next_mask4();
        let frame = build_client_frame(opcode, payload, mask)?;
        let now = Instant::now();
        let write_deadline = now + Duration::from_secs(10);
        self.stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| WsError::Io(e.to_string()))?;
        let mut written = 0usize;
        while written < frame.len() {
            if Instant::now() >= write_deadline {
                return Err(WsError::Timeout("websocket write timed out".to_string()));
            }
            match self.stream.write(&frame[written..]) {
                Ok(0) => return Err(WsError::Closed("zero-byte write".to_string())),
                Ok(n) => written += n,
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(e) => return Err(WsError::Io(format!("ws write failed: {e}"))),
            }
        }
        Ok(())
    }

    /// Reads one complete reassembled message (transparently answering Ping with Pong,
    /// discarding Pong frames) before `timeout_ms` elapses.
    pub fn read_message(&mut self, timeout_ms: u64) -> Result<WsMessage, WsError> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
        loop {
            let mut b2 = [0u8; 2];
            // 1st byte may cleanly time out (zero bytes consumed). Remaining header/payload bytes
            // once started MUST finish or return fatal Closed/Io — never a retryable clean Timeout.
            read_exact_frame_part(&mut self.stream, &mut b2[..1], deadline, true, 5000)?;
            read_exact_frame_part(&mut self.stream, &mut b2[1..], deadline, false, 5000)?;
            let masked = (b2[1] & 0x80) != 0;
            let len7 = (b2[1] & 0x7f) as usize;
            let ext = match len7 {
                126 => 2,
                127 => 8,
                _ => 0,
            };
            let mask_len = if masked { 4 } else { 0 };
            let mut full_hdr = Vec::with_capacity(2 + ext + mask_len);
            full_hdr.extend_from_slice(&b2);
            if ext + mask_len > 0 {
                let mut extra = vec![0u8; ext + mask_len];
                read_exact_frame_part(&mut self.stream, &mut extra, deadline, false, 5000)?;
                full_hdr.extend_from_slice(&extra);
            }
            // validate_frame_header (incl. MAX_MESSAGE_BYTES & masked-server rejection) runs here
            // BEFORE allocating `payload_len` bytes.
            let (hdr, _) = parse_frame_header_prefix(&full_hdr, true)?;
            let mut payload = vec![0u8; hdr.payload_len as usize];
            if !payload.is_empty() {
                read_exact_frame_part(&mut self.stream, &mut payload, deadline, false, 5000)?;
            }
            if hdr.masked {
                return Err(WsError::FailClosed("masked server frame".to_string()));
            }
            match self.assembler.push_frame(&hdr, &payload)? {
                AssembleEvent::Continue | AssembleEvent::Pong(_) => {
                    // Control/fragment continuation: keep waiting for complete data message within deadline.
                    if Instant::now() >= deadline {
                        return Err(WsError::Timeout("overall message deadline exceeded after control/fragment frames".to_string()));
                    }
                    continue;
                }
                AssembleEvent::Ping(p) => {
                    self.send_frame(0xA, &p)?;
                    continue;
                }
                AssembleEvent::Close(code_reason) => {
                    let _ = self.send_frame(0x8, &code_reason[..code_reason.len().min(125)]);
                    return Err(WsError::Closed(format!(
                        "received Close frame ({} bytes)",
                        code_reason.len()
                    )));
                }
                AssembleEvent::Message(0x1, data) => {
                    let s = String::from_utf8(data)
                        .map_err(|e| WsError::Protocol(format!("invalid UTF-8 text frame: {e}")))?;
                    return Ok(WsMessage::Text(s));
                }
                AssembleEvent::Message(_, data) => return Ok(WsMessage::Binary(data)),
            }
        }
    }

    pub fn close(&mut self) {
        let _ = self.send_frame(0x8, &[0x03, 0xe8]);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

fn next_mask4() -> [u8; 4] {
    // POC mask source: SHA-1 over SystemTime nanos + PID + monotonic atomic counter.
    // LIMITATION: not an OS CSPRNG (documented in POC limitations).
    let nonce = GLOBAL_NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let material = format!("route-c-mask-{}-{nanos}-{nonce}", std::process::id());
    let digest = sha1(material.as_bytes());
    [digest[0], digest[1], digest[2], digest[3]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn build_server_frame(fin: bool, opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.push((if fin { 0x80 } else { 0 }) | opcode);
        let n = payload.len();
        if n < 126 {
            out.push(n as u8);
        } else if n < 65536 {
            out.push(126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            out.push(127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn frame_header_rejects_oversized_before_allocation() {
        // 16-byte prefix declaring 127 length = 100_000_000 (> 64 MiB).
        let len = 100_000_000u64;
        let mut hdr = vec![0x81u8, 127u8];
        hdr.extend_from_slice(&len.to_be_bytes());
        let res = parse_frame_header_prefix(&hdr, true);
        assert!(matches!(res, Err(WsError::MessageTooBig(100_000_000))), "got {res:?}");

        // Exact boundary 64 MiB must pass header validation (allocation still bounded).
        let ok_hdr = {
            let mut v = vec![0x81u8, 127u8];
            v.extend_from_slice(&MAX_MESSAGE_BYTES.to_be_bytes());
            v
        };
        let (h, consumed) = parse_frame_header_prefix(&ok_hdr, true).unwrap();
        assert_eq!(h.payload_len, MAX_MESSAGE_BYTES);
        assert_eq!(consumed, 10);
    }

    #[test]
    fn frame_header_rejects_masked_server_frame_and_bad_rsv() {
        let mut masked = vec![0x81u8, 0x85, 1, 2, 3, 4];
        let res = parse_frame_header_prefix(&masked, true);
        assert!(matches!(res, Err(WsError::FailClosed(_))), "got {res:?}");
        masked[0] |= 0x40; // RSV1 set
        let res2 = parse_frame_header_prefix(&masked, true);
        assert!(matches!(res2, Err(WsError::FailClosed(_))), "got {res2:?}");
        // Client frames MUST be masked (and our builder always masks).
        let built = build_client_frame(0x1, b"hello", [0x11, 0x22, 0x33, 0x44]).unwrap();
        assert_eq!(built[1] & 0x80, 0x80);
        let (ch, _) = parse_frame_header_prefix(&built, false).unwrap();
        assert_eq!(ch.payload_len, 5);
        assert_eq!(
            mask_frame_payload(&built[6..], [0x11, 0x22, 0x33, 0x44]),
            b"hello"
        );
        // 64-bit MSB set rejected.
        let mut msb = vec![0x81u8, 127u8];
        msb.extend_from_slice(&0x8000_0000_0000_0001u64.to_be_bytes());
        assert!(matches!(
            parse_frame_header_prefix(&msb, true),
            Err(WsError::FailClosed(_))
        ));
    }

    #[test]
    fn fragmented_message_reassembly_with_interleaved_ping() {
        let mut a = FrameAssembler::new();
        let f1 = build_server_frame(false, 0x1, b"Hello ");
        let (h1, n1) = parse_frame_header_prefix(&f1, true).unwrap();
        assert_eq!(a.push_frame(&h1, &f1[n1..]).unwrap(), AssembleEvent::Continue);

        // Interleaved ping control frame is handled immediately.
        let ping = build_server_frame(true, 0x9, b"ping!");
        let (hp, np) = parse_frame_header_prefix(&ping, true).unwrap();
        assert_eq!(
            a.push_frame(&hp, &ping[np..]).unwrap(),
            AssembleEvent::Ping(b"ping!".to_vec())
        );

        let f2 = build_server_frame(false, 0x0, b"frag");
        let (h2, n2) = parse_frame_header_prefix(&f2, true).unwrap();
        assert_eq!(a.push_frame(&h2, &f2[n2..]).unwrap(), AssembleEvent::Continue);

        let f3 = build_server_frame(true, 0x0, b"mented world");
        let (h3, n3) = parse_frame_header_prefix(&f3, true).unwrap();
        assert_eq!(
            a.push_frame(&h3, &f3[n3..]).unwrap(),
            AssembleEvent::Message(1, b"Hello fragmented world".to_vec())
        );

        // 16-bit extended length (126) reassembly over loopback TCP stream incl. Ping->Pong.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut b = [0u8; 1];
            while !req.ends_with(b"\r\n\r\n") {
                sock.read_exact(&mut b).unwrap();
                req.push(b[0]);
            }
            let req_str = String::from_utf8(req).unwrap();
            let key = req_str
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("sec-websocket-key:"))
                .unwrap()
                .split_once(':')
                .unwrap()
                .1
                .trim()
                .to_string();
            let resp = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                ws_accept_value(&key)
            );
            sock.write_all(resp.as_bytes()).unwrap();

            // Unsolicited Ping with 126-byte extended length (126 > 125 illegal! use 5-byte ping)
            let p = build_server_frame(true, 0x9, b"hb");
            sock.write_all(&p).unwrap();
            // Fragmented text message (16-bit extended len on fragment 1, len 300)
            let part1 = vec![b'a'; 300];
            sock.write_all(&build_server_frame(false, 0x1, &part1)).unwrap();
            sock.write_all(&build_server_frame(true, 0x0, b"-end")).unwrap();

            // Expect client to send masked Pong(0xA) "hb" and then we close.
            let mut h = [0u8; 2];
            sock.read_exact(&mut h).unwrap();
            assert_eq!(h[0], 0x8A);
            assert_eq!(h[1], 0x80 | 2);
            let mut rest = [0u8; 6];
            sock.read_exact(&mut rest).unwrap();
        });
        let mut ws = WsStream::connect(&format!("ws://{addr}/devtools/page/test"), 3000).unwrap();
        let msg = ws.read_message(3000).unwrap();
        match msg {
            WsMessage::Text(s) => {
                assert_eq!(s.len(), 304);
                assert!(s.ends_with("-end"));
            }
            _ => panic!("expected text"),
        }
        server.join().unwrap();
        ws.close();
    }

    #[test]
    fn wrong_accept_header_rejected_over_tcp() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut b = [0u8; 1];
            while !req.ends_with(b"\r\n\r\n") {
                sock.read_exact(&mut b).unwrap();
                req.push(b[0]);
            }
            sock.write_all(
                b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: AAAAAAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n",
            )
            .unwrap();
        });
        let res = WsStream::connect(&format!("ws://{addr}/"), 2000);
        assert!(matches!(res, Err(WsError::Handshake(_))), "expected handshake failure, got {:?}", res.map(|_| ()));
        server.join().unwrap();
    }

    #[test]
    fn masked_server_frame_fails_closed_on_live_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut b = [0u8; 1];
            while !req.ends_with(b"\r\n\r\n") {
                sock.read_exact(&mut b).unwrap();
                req.push(b[0]);
            }
            let req_str = String::from_utf8(req).unwrap();
            let key = req_str
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("sec-websocket-key:"))
                .unwrap()
                .split_once(':')
                .unwrap()
                .1
                .trim()
                .to_string();
            let resp = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                ws_accept_value(&key)
            );
            sock.write_all(resp.as_bytes()).unwrap();
            // Malicious server sends a MASKED frame.
            sock.write_all(&[0x81u8, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2]).unwrap();
            thread::sleep(Duration::from_millis(100));
        });
        let mut ws = WsStream::connect(&format!("ws://{addr}/"), 2000).unwrap();
        let err = ws.read_message(1500).unwrap_err();
        assert!(matches!(err, WsError::FailClosed(_)), "got {err}");
        server.join().unwrap();
    }

    #[test]
    fn pure_verify_accept_negative() {
        assert!(verify_accept_header(
            "HTTP/1.1 101 Switching Protocols\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n",
            "dGhlIHNhbXBsZSBub25jZQ=="
        )
        .is_ok());
        assert!(verify_accept_header(
            "HTTP/1.1 101 Switching Protocols\r\nSec-WebSocket-Accept: WRONGACCEPTVALUE000000000=\r\n\r\n",
            "dGhlIHNhbXBsZSBub25jZQ=="
        )
        .is_err());
    }
}
