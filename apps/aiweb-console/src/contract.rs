//! 边界声明（中文）：受控进程内夹具（controlled in-process fixture）API 契约描述；
//! 仅描述进程内存中确定性的夹具接口与可复现摘要约定，**不是**浏览器 / 无头浏览器 /
//! 沙箱 / 安全 / 持久化审计验收证据，不联网、不读写文件系统、不使用时钟 / 线程 / 随机数。
//!
//! Boundary (English): controlled in-process fixture API contract description.
//! It only describes deterministic in-memory fixture endpoints and reproducibility
//! digest conventions; NOT browser / headless browser / sandbox / security /
//! durable audit acceptance evidence. No network, filesystem, clock, threads or RNG.
#![allow(dead_code)]

use crate::http::json_escape;

pub const CONTRACT_VERSION: &str = "1.0.0";
pub const CONTRACT_BOUNDARY: &str = "fixture_only; in-process memory only, lost on restart, NOT durable audit evidence; NOT browser / headless browser / sandbox / security acceptance";

const DIGEST_SCOPE: &str =
    "canonical in-process session transcript; reproducibility checksum only, NOT durable audit evidence";

// 标准 SHA-256 测试向量缓存 / Cached standard SHA-256 test vectors (FIPS 180-4).
#[allow(dead_code)]
const SHA256_EMPTY_VECTOR: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
#[allow(dead_code)]
const SHA256_ABC_VECTOR: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const INITIAL_STATE: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

fn compress(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (i, word) in w.iter_mut().enumerate().take(16) {
        let offset = i * 4;
        *word = u32::from_be_bytes([
            block[offset],
            block[offset + 1],
            block[offset + 2],
            block[offset + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// 纯 std SHA-256，输入按 UTF-8 字节处理，标准填充与 64 轮压缩，输出 64 位小写十六进制。
/// Pure-std SHA-256 over UTF-8 bytes with standard padding and 64 rounds.
pub fn sha256_hex(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut padded = Vec::with_capacity(((bytes.len() + 9) / 64 + 1) * 64);
    padded.extend_from_slice(bytes);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    padded.extend_from_slice(&bit_len.to_be_bytes());
    let mut state = INITIAL_STATE;
    for block in padded.as_chunks::<64>().0 {
        compress(&mut state, block);
    }
    let mut out = String::with_capacity(64);
    for word in state {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

/// 仅接受恰好 64 个小写 `[0-9a-f]` 字符。
/// Accepts exactly 64 lowercase `[0-9a-f]` characters.
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn endpoint_json(
    method: &str,
    path: &str,
    purpose: &str,
    request: &str,
    errors: &[&str],
) -> String {
    let error_items: Vec<String> = errors
        .iter()
        .map(|code| format!("\"{}\"", json_escape(code)))
        .collect();
    format!(
        "{{\"method\":\"{}\",\"path\":\"{}\",\"purpose\":\"{}\",\"request\":\"{}\",\"errors\":[{}]}}",
        json_escape(method),
        json_escape(path),
        json_escape(purpose),
        json_escape(request),
        error_items.join(",")
    )
}

fn error_code_json(code: &str, http_status: u16) -> String {
    format!(
        "{{\"code\":\"{}\",\"http_status\":{}}}",
        json_escape(code),
        http_status
    )
}

fn example_json(name: &str, method: &str, path: &str, body: &str) -> String {
    format!(
        "{{\"name\":\"{}\",\"method\":\"{}\",\"path\":\"{}\",\"body\":\"{}\"}}",
        json_escape(name),
        json_escape(method),
        json_escape(path),
        json_escape(body)
    )
}

/// 单行夹具契约 JSON，字段顺序固定；不声称任何浏览器或安全验收。
/// Single-line fixture contract JSON with fixed field order.
pub fn contract_json() -> String {
    let endpoints = [
        endpoint_json(
            "GET",
            "/",
            "静态嵌入式夹具控制台页面 / static embedded fixture console page",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "GET",
            "/api/health",
            "夹具健康检查 / fixture health check",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "GET",
            "/api/capabilities",
            "能力清单条目 / capability manifest entries",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "POST",
            "/api/invoke",
            "调用受控夹具命令 / invoke controlled fixture command",
            "{\"command\":\"demo\"} (capabilities | demo | task-demo | status-demo)",
            &["invalid_command", "unknown_command", "malformed_request"],
        ),
        endpoint_json(
            "GET",
            "/api/scenarios",
            "固定顺序场景 ID 与标题 / scenario ids and titles in fixed order",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "POST",
            "/api/run",
            "运行单个场景并记入会话 / run one scenario and record",
            "{\"scenario\":\"origin-isolation\"}",
            &["invalid_scenario", "unknown_scenario", "malformed_request"],
        ),
        endpoint_json(
            "POST",
            "/api/run-batch",
            "批量运行场景并记入会话 / run scenarios in batch and record",
            "{\"all\":true} 或 {\"scenarios\":[\"origin-isolation\"]}",
            &["invalid_scenario", "unknown_scenario", "malformed_request"],
        ),
        endpoint_json(
            "GET",
            "/api/runs",
            "列出进程内运行记录 / list in-process run records",
            "无请求体；可选过滤 ?kind=single|batch&limit=N（N 为 1..=64）",
            &["invalid_query", "not_found"],
        ),
        endpoint_json(
            "GET",
            "/api/report",
            "会话汇总报告 / session report summary",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "POST",
            "/api/reset",
            "清空进程内会话记录 / clear in-process session records",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "GET",
            "/api/contract",
            "返回夹具 API 契约 / return fixture API contract",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "GET",
            "/api/transcript",
            "返回规范会话抄本与可复现摘要 / return canonical transcript and digest",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "POST",
            "/api/compare",
            "比较期望摘要与当前摘要 / compare expected digest with current digest",
            "{\"digest\":\"<64 lowercase sha256 hex>\"}",
            &["invalid_digest", "malformed_request", "not_found"],
        ),
    ];
    let scenario_ids: Vec<String> = crate::scenarios::scenario_ids()
        .iter()
        .map(|id| format!("\"{}\"", json_escape(id)))
        .collect();
    let error_codes = [
        error_code_json("malformed_request", 400),
        error_code_json("invalid_command", 400),
        error_code_json("unknown_command", 400),
        error_code_json("invalid_scenario", 400),
        error_code_json("unknown_scenario", 400),
        error_code_json("invalid_query", 400),
        error_code_json("invalid_digest", 400),
        error_code_json("not_found", 404),
    ];
    let placeholder = "0".repeat(64);
    let examples = [
        example_json(
            "invoke-demo",
            "POST",
            "/api/invoke",
            "{\"command\":\"demo\"}",
        ),
        example_json(
            "run-scenario",
            "POST",
            "/api/run",
            "{\"scenario\":\"origin-isolation\"}",
        ),
        example_json("run-batch-all", "POST", "/api/run-batch", "{\"all\":true}"),
        example_json(
            "compare-digest",
            "POST",
            "/api/compare",
            &format!("{{\"digest\":\"{placeholder}\"}}"),
        ),
    ];
    format!(
        r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":"{}","version":"{}","digest_algorithm":"sha256","digest_scope":"{}","endpoints":[{}],"scenario_ids":[{}],"error_codes":[{}],"examples":[{}]}}"#,
        json_escape(CONTRACT_BOUNDARY),
        json_escape(CONTRACT_VERSION),
        json_escape(DIGEST_SCOPE),
        endpoints.join(","),
        scenario_ids.join(","),
        error_codes.join(","),
        examples.join(",")
    )
}
