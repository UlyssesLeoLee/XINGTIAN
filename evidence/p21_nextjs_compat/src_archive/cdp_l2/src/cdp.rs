//! Minimal CDP client on top of pure-std WebSocket transport.
//! Matches `"id"` strictly: events, other ids, and late responses from timed-out
//! commands are never returned as the answer to a newer command.

use crate::json::{parse_json, JsonValue};
use crate::ws::{WsError, WsMessage, WsStream};
use std::collections::{HashSet, VecDeque};
use std::fmt;
use std::time::{Duration, Instant};

pub const MAX_EVENT_QUEUE: usize = 500;

#[derive(Debug)]
pub enum CdpError {
    Timeout { method: String, id: i64, timeout_ms: u64 },
    Protocol { method: String, code: i64, message: String },
    EngineFailed(String),
    Transport(String),
}

impl CdpError {
    pub fn kind(&self) -> &'static str {
        match self {
            CdpError::Timeout { .. } => "timeout",
            CdpError::Protocol { .. } => "cdp_protocol_error",
            CdpError::EngineFailed(_) => "worker_unavailable",
            CdpError::Transport(_) => "transport_error",
        }
    }
}

impl fmt::Display for CdpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CdpError::Timeout { method, id, timeout_ms } => {
                write!(f, "CDP timeout after {timeout_ms}ms for {method} (id={id})")
            }
            CdpError::Protocol { method, code, message } => {
                write!(f, "CDP protocol error {code} on {method}: {message}")
            }
            CdpError::EngineFailed(m) => write!(f, "engine_failed / worker_unavailable: {m}"),
            CdpError::Transport(m) => write!(f, "CDP transport error: {m}"),
        }
    }
}

pub struct CdpClient {
    pub ws: WsStream,
    pub next_id: i64,
    outstanding_ids: HashSet<i64>,
    pub events: VecDeque<JsonValue>,
    pub dropped_events: u64,
    pub total_events_seen: u64,
    /// Late responses to earlier timed-out command ids (id, full JSON text).
    pub late_timed_out_responses: Vec<(i64, String)>,
    /// Any other responses whose id was not the currently awaited command id.
    pub other_discarded_responses: Vec<(i64, String)>,
    pub engine_failed: bool,
    pub last_transport_error: Option<String>,
}

impl CdpClient {
    pub fn new(ws: WsStream) -> Self {
        Self {
            ws,
            next_id: 1,
            outstanding_ids: HashSet::new(),
            events: VecDeque::new(),
            dropped_events: 0,
            total_events_seen: 0,
            late_timed_out_responses: Vec::new(),
            other_discarded_responses: Vec::new(),
            engine_failed: false,
            last_transport_error: None,
        }
    }

    pub fn connect(ws_url: &str, timeout_ms: u64) -> Result<Self, String> {
        let ws = WsStream::connect(ws_url, timeout_ms).map_err(|e| e.to_string())?;
        Ok(Self::new(ws))
    }

    fn handle_incoming(&mut self, text: &str) -> Option<(i64, JsonValue)> {
        let v = parse_json(text).ok()?;
        if let Some(id) = v.get_i64("id") {
            Some((id, v))
        } else {
            self.total_events_seen += 1;
            self.events.push_back(v);
            while self.events.len() > MAX_EVENT_QUEUE {
                self.events.pop_front();
                self.dropped_events += 1;
            }
            None
        }
    }

    fn on_ws_error(&mut self, err: WsError) -> CdpError {
        match err {
            WsError::Timeout(m) => CdpError::Transport(format!("inner read slice timeout: {m}")),
            WsError::Closed(m) | WsError::Io(m) => {
                self.engine_failed = true;
                CdpError::EngineFailed(m)
            }
            other => {
                self.engine_failed = true;
                CdpError::Transport(other.to_string())
            }
        }
    }

    pub fn call(
        &mut self,
        method: &str,
        params: JsonValue,
        timeout_ms: u64,
    ) -> Result<JsonValue, CdpError> {
        if self.engine_failed {
            return Err(CdpError::EngineFailed(
                "CDP session already marked engine_failed; no automatic fallback".to_string(),
            ));
        }
        let id = self.next_id;
        self.next_id += 1;
        let req = JsonValue::obj(vec![
            ("id", JsonValue::Int(id)),
            ("method", JsonValue::str(method)),
            ("params", params),
        ])
        .to_json_string();
        self.ws.send_text(&req).map_err(|e| match e {
            WsError::Timeout(m) => CdpError::Transport(format!("send timeout: {m}")),
            other => {
                self.engine_failed = true;
                CdpError::EngineFailed(format!("write failed on {method}: {other}"))
            }
        })?;
        self.outstanding_ids.insert(id);
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);

        loop {
            let now = Instant::now();
            if now >= deadline {
                // Leave id in outstanding_ids so a later arrival is classified as late.
                return Err(CdpError::Timeout {
                    method: method.to_string(),
                    id,
                    timeout_ms,
                });
            }
            let remain_ms = deadline.saturating_duration_since(now).as_millis() as u64;
            let slice_ms = remain_ms.min(200).max(1);
            let msg = match self.ws.read_message(slice_ms) {
                Ok(m) => m,
                Err(WsError::Timeout(_)) => continue, // inner slice expired; re-check overall deadline
                Err(other) => return Err(self.on_ws_error(other)),
            };
            let text = match msg {
                WsMessage::Text(s) => s,
                WsMessage::Binary(b) => String::from_utf8_lossy(&b).into_owned(),
            };
            if let Some((resp_id, v)) = self.handle_incoming(&text) {
                if resp_id == id {
                    self.outstanding_ids.remove(&resp_id);
                    if let Some(err_val) = v.get("error") {
                        let code = err_val.get_i64("code").unwrap_or(0);
                        let msg_str = err_val
                            .get_str("message")
                            .unwrap_or("unknown CDP error")
                            .to_string();
                        let extra = err_val
                            .get("data")
                            .map(|d| format!(" data={}", d.to_json_string()))
                            .unwrap_or_default();
                        return Err(CdpError::Protocol {
                            method: method.to_string(),
                            code,
                            message: format!("{msg_str}{extra}"),
                        });
                    }
                    return Ok(v.get("result").cloned().unwrap_or(JsonValue::Null));
                } else if self.outstanding_ids.remove(&resp_id) {
                    // Late response to an earlier timed-out command. Discard by id!
                    if self.late_timed_out_responses.len() < 200 {
                        self.late_timed_out_responses.push((resp_id, text.clone()));
                    }
                } else {
                    if self.other_discarded_responses.len() < 200 {
                        self.other_discarded_responses.push((resp_id, text.clone()));
                    }
                }
            }
        }
    }

    /// Pump incoming frames for `duration_ms` (collecting events and late responses).
    pub fn pump_for(&mut self, duration_ms: u64) {
        let deadline = Instant::now() + Duration::from_millis(duration_ms);
        while Instant::now() < deadline {
            let remain = deadline.saturating_duration_since(Instant::now()).as_millis() as u64;
            let slice = remain.min(100).max(1);
            match self.ws.read_message(slice) {
                Ok(msg) => {
                    let text = match msg {
                        WsMessage::Text(s) => s,
                        WsMessage::Binary(b) => String::from_utf8_lossy(&b).into_owned(),
                    };
                    if let Some((resp_id, _)) = self.handle_incoming(&text) {
                        if self.outstanding_ids.remove(&resp_id) {
                            if self.late_timed_out_responses.len() < 200 {
                                self.late_timed_out_responses.push((resp_id, text));
                            }
                        } else if self.other_discarded_responses.len() < 200 {
                            self.other_discarded_responses.push((resp_id, text));
                        }
                    }
                }
                Err(WsError::Timeout(_)) => continue,
                Err(e) => {
                    self.last_transport_error = Some(e.to_string());
                    self.engine_failed = true;
                    let _ = self.on_ws_error(e);
                    break;
                }
            }
        }
    }

    pub fn find_event(&self, method_name: &str) -> Vec<JsonValue> {
        self.events
            .iter()
            .filter(|v| v.get_str("method") == Some(method_name))
            .cloned()
            .collect()
    }

    /// Remove and return all queued events matching `method_name` (prevents cross-navigation mixing).
    pub fn take_events(&mut self, method_name: &str) -> Vec<JsonValue> {
        let mut matched = Vec::new();
        let mut kept = VecDeque::new();
        while let Some(v) = self.events.pop_front() {
            if v.get_str("method") == Some(method_name) {
                matched.push(v);
            } else {
                kept.push_back(v);
            }
        }
        self.events = kept;
        matched
    }

    pub fn close_transport(&mut self) {
        self.ws.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha::ws_accept_value;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::thread;

    fn ws_server_write_text(s: &mut TcpStream, text: &str) {
        let b = text.as_bytes();
        let mut hdr = vec![0x81u8];
        if b.len() < 126 {
            hdr.push(b.len() as u8);
        } else {
            hdr.push(126);
            hdr.extend_from_slice(&(b.len() as u16).to_be_bytes());
        }
        s.write_all(&hdr).unwrap();
        s.write_all(b).unwrap();
    }

    fn read_client_text(s: &mut TcpStream) -> String {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).unwrap();
        assert_eq!(h[1] & 0x80, 0x80, "client frame must be masked");
        let mut len = (h[1] & 0x7f) as usize;
        if len == 126 {
            let mut e = [0u8; 2];
            s.read_exact(&mut e).unwrap();
            len = u16::from_be_bytes(e) as usize;
        } else if len == 127 {
            let mut e = [0u8; 8];
            s.read_exact(&mut e).unwrap();
            len = u64::from_be_bytes(e) as usize;
        }
        let mut mask = [0u8; 4];
        s.read_exact(&mut mask).unwrap();
        let mut p = vec![0u8; len];
        s.read_exact(&mut p).unwrap();
        for i in 0..len {
            p[i] ^= mask[i % 4];
        }
        String::from_utf8(p).unwrap()
    }

    #[test]
    fn late_response_never_matched_to_wrong_id_unit() {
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
            let req_s = String::from_utf8(req).unwrap();
            let key = req_s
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
            let shared = Arc::new(Mutex::new(sock.try_clone().unwrap()));
            let mut sock_in = sock;

            // Read command 1 (slow) -> schedule delayed response with value 111.
            let t1 = read_client_text(&mut sock_in);
            let id1 = parse_json(&t1).unwrap().get_i64("id").unwrap();
            let shared_c = shared.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(450));
                let late = format!("{{\"id\":{id1},\"result\":{{\"result\":{{\"type\":\"number\",\"value\":111}}}}}}");
                ws_server_write_text(&mut *shared_c.lock().unwrap(), &late);
            });

            // Read command 2 (fast) -> reply immediately with value 2 on main server loop.
            let t2 = read_client_text(&mut sock_in);
            let id2 = parse_json(&t2).unwrap().get_i64("id").unwrap();
            assert_ne!(id1, id2);
            let fast = format!("{{\"id\":{id2},\"result\":{{\"result\":{{\"type\":\"number\",\"value\":2}}}}}}");
            ws_server_write_text(&mut *shared.lock().unwrap(), &fast);

            // Keep socket open long enough for late response to be delivered.
            thread::sleep(Duration::from_millis(700));
        });

        let mut client = CdpClient::connect(&format!("ws://{addr}/"), 2000).unwrap();
        let slow = client.call("SlowMethod", JsonValue::Object(vec![]), 120);
        assert!(matches!(slow, Err(CdpError::Timeout { .. })), "got {slow:?}");
        let fast = client.call("FastMethod", JsonValue::Object(vec![]), 1000).unwrap();
        let val = fast.get("result").unwrap().get_i64("value");
        assert_eq!(val, Some(2));
        client.pump_for(600);
        assert_eq!(client.late_timed_out_responses.len(), 1, "other={:?} ev={} eng_fail={} last_err={:?}", client.other_discarded_responses, client.total_events_seen, client.engine_failed, client.last_transport_error);
        assert!(client.late_timed_out_responses[0].1.contains("111"));
        assert!(!client.engine_failed);
        server.join().unwrap();
    }

    #[test]
    fn event_queue_is_bounded_and_counts_drops() {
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
            let req_s = String::from_utf8(req).unwrap();
            let key = req_s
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
            // Send 520 events then one command response.
            for i in 0..520 {
                let ev = format!("{{\"method\":\"Test.ev\",\"params\":{{\"n\":{i}}}}}");
                ws_server_write_text(&mut sock, &ev);
            }
            let t = read_client_text(&mut sock);
            let id = parse_json(&t).unwrap().get_i64("id").unwrap();
            ws_server_write_text(
                &mut sock,
                &format!("{{\"id\":{id},\"result\":{{\"ok\":true}}}}"),
            );
            thread::sleep(Duration::from_millis(100));
        });
        let mut client = CdpClient::connect(&format!("ws://{addr}/"), 2000).unwrap();
        // Pump first by sending a command that triggers event consumption.
        let r = client.call("PingDom", JsonValue::Object(vec![]), 3000).unwrap();
        assert_eq!(r.get("ok"), Some(&JsonValue::Bool(true)));
        assert_eq!(client.events.len(), MAX_EVENT_QUEUE);
        assert_eq!(client.dropped_events, 20);
        server.join().unwrap();
    }
}
