//! P22-03 integration tests for pure-`std` JSON, framing, SHA-256, managed runtime
//! discovery/staging and framed IPC worker/pool lifecycle.
//!
//! Uses `rustc`-compiled standalone fake runtime executables (never the libtest
//! harness process for stdio IPC). Zero third-party crates, zero global env mutation.
//! Scope honesty: fixtures prove protocol and process-lifecycle behavior only,
//! NOT Chromium compatibility, Boa JS semantics or OS sandbox security.

use aiweb_core::js_runtime::*;
use aiweb_core::json::{field, parse_json, quote_str, JsonValue, MAX_JSON_DEPTH};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{Cursor, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Fake runtime source & compilation (once per test binary process)
// ---------------------------------------------------------------------------

// Standalone fake runtime. Because `request_envelope` always serializes object
// fields in insertion order without spaces as {"id":N,"method":"...","params":...},
// fixed literal prefix scans recover `id`, `method` and the exact raw `params`
// slice (everything after the first `"params":` up to the final `}`) without
// needing a JSON parser in the fixture binary.
const FAKE_RUNTIME_SRC: &str = r#"
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::time::Duration;

const NAME: &str = "__NAME__";
const ENGINE_VER: &str = "__ENGINE_VER__";
const PROTO: u32 = __PROTO__;
const PROBE_HANG: bool = __PROBE_HANG__;

fn write_frame_str(out: &mut impl Write, s: &str) {
    let b = s.as_bytes();
    out.write_all(&(b.len() as u32).to_be_bytes()).unwrap();
    out.write_all(b).unwrap();
    out.flush().unwrap();
}

fn read_frame_str(inp: &mut impl Read) -> Option<String> {
    let mut hdr = [0u8; 4];
    inp.read_exact(&mut hdr).ok()?;
    let len = u32::from_be_bytes(hdr) as usize;
    if len == 0 || len > 64 * 1024 * 1024 { return None; }
    let mut buf = vec![0u8; len];
    inp.read_exact(&mut buf).ok()?;
    String::from_utf8(buf).ok()
}

fn extract_id(frame: &str) -> u64 {
    let key = "\"id\":";
    if let Some(pos) = frame.find(key) {
        let rest = &frame[pos + key.len()..];
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        return rest[..end].parse().unwrap_or(0);
    }
    0
}

fn extract_method(frame: &str) -> String {
    let key = "\"method\":\"";
    if let Some(pos) = frame.find(key) {
        let rest = &frame[pos + key.len()..];
        if let Some(end) = rest.find('"') { return rest[..end].to_string(); }
    }
    String::new()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--warmup") {
        return;
    }
    if args.get(1).map(String::as_str) == Some("--runtime-info") {
        if PROBE_HANG {
            loop { std::thread::sleep(Duration::from_millis(50)); }
        }
        println!(
            "{{\"name\":\"{NAME}\",\"engine\":\"boa\",\"engine_version\":\"{ENGINE_VER}\",\"protocol_version\":{PROTO},\"capabilities\":[\"dom\",\"fetch-stream\"]}}"
        );
        return;
    }
    if !args.iter().any(|a| a == "--serve") {
        std::process::exit(2);
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    if let Some(port_file) = std::env::var_os("FAKE_PORT_FILE") {
        std::fs::write(port_file, port.to_string()).unwrap();
    }
    std::thread::spawn(move || loop {
        let _ = listener.accept();
        std::thread::sleep(Duration::from_millis(20));
    });

    if std::env::var_os("FAKE_FLOOD_STDERR").is_some() {
        let chunk = vec![b'x'; 64 * 1024];
        let mut err = io::stderr();
        for _ in 0..32 {
            err.write_all(&chunk).unwrap();
            err.flush().unwrap();
        }
    }

    let mut input = io::stdin();
    let mut output = io::stdout();
    while let Some(frame) = read_frame_str(&mut input) {
        let id = extract_id(&frame);
        let method = extract_method(&frame);
        let resp = match method.as_str() {
            "hello" => {
                let pv: u32 = if std::env::var_os("FAKE_BAD_HELLO").is_some() { 99 } else { 1 };
                format!("{{\"id\":{id},\"ok\":true,\"result\":{{\"protocol_version\":{pv},\"engine_version\":\"{ENGINE_VER}\"}}}}")
            }
            "ping" => format!("{{\"id\":{id},\"ok\":true,\"result\":{{\"pong\":true}}}}"),
            "echo" => {
                let start = frame.find("\"params\":").map(|p| p + 9).unwrap_or(0);
                let end = frame.rfind('}').unwrap_or(frame.len());
                format!("{{\"id\":{id},\"ok\":true,\"result\":{}}}", &frame[start..end])
            }
            "err" => format!("{{\"id\":{id},\"ok\":false,\"error\":\"synthetic_boom\"}}"),
            "wrong_id" => format!("{{\"id\":{},\"ok\":true,\"result\":{{}}}}", id + 1000),
            "hang" => loop { std::thread::sleep(Duration::from_millis(50)); },
            "crash" => std::process::exit(17),
            "shutdown" => {
                write_frame_str(&mut output, &format!("{{\"id\":{id},\"ok\":true,\"result\":{{\"bye\":true}}}}"));
                std::process::exit(0);
            }
            _ => format!("{{\"id\":{id},\"ok\":false,\"error\":\"unknown_method\"}}"),
        };
        write_frame_str(&mut output, &resp);
    }
}
"#;

struct FakeBins {
    good: PathBuf,
    bad_proto: PathBuf,
    bad_ver: PathBuf,
    bad_name: PathBuf,
    hang_probe: PathBuf,
}

fn fake_bins() -> &'static FakeBins {
    static BINS: OnceLock<FakeBins> = OnceLock::new();
    BINS.get_or_init(|| {
        // Intentionally left in OS temp (small, per-PID unique, CI runners ephemeral)
        // so compiled executables are never deleted while still in use by tests.
        let dir = std::env::temp_dir().join(format!("xt-p22-fake-runtime-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create fake runtime dir");
        let compile = |file_stem: &str, name: &str, ver: &str, proto: u32, probe_hang: bool| {
            let exe = dir.join(format!("{file_stem}{}", std::env::consts::EXE_SUFFIX));
            let src_path = dir.join(format!("{file_stem}.rs"));
            let src = FAKE_RUNTIME_SRC
                .replace("__NAME__", name)
                .replace("__ENGINE_VER__", ver)
                .replace("__PROTO__", &proto.to_string())
                .replace("__PROBE_HANG__", if probe_hang { "true" } else { "false" });
            fs::write(&src_path, src).expect("write fake runtime source");
            let output = Command::new("rustc")
                .arg("--edition=2021")
                .arg(&src_path)
                .arg("-o")
                .arg(&exe)
                .output()
                .expect("invoke rustc for fake runtime");
            assert!(
                output.status.success(),
                "rustc failed for {file_stem}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            // Warm up OS loader / Defender first-execution scan outside any timed assertion.
            let warm = Command::new(&exe)
                .arg("--warmup")
                .output()
                .expect("warmup fake runtime");
            assert!(warm.status.success(), "warmup failed for {file_stem}");
            exe
        };
        FakeBins {
            good: compile("fake-good", "xt-js-runtime", "0.22.0", 1, false),
            bad_proto: compile("fake-bad-proto", "xt-js-runtime", "0.22.0", 99, false),
            bad_ver: compile("fake-bad-ver", "xt-js-runtime", "0.99.0", 1, false),
            bad_name: compile("fake-bad-name", "other-runtime", "0.22.0", 1, false),
            hang_probe: compile("fake-hang-probe", "xt-js-runtime", "0.22.0", 1, true),
        }
    })
}

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

fn unique_temp_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("xt-p22-test-{tag}-{}-{n}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

fn config_for(exe: &Path) -> RuntimeManagerConfig {
    RuntimeManagerConfig {
        executable: Some(exe.to_path_buf()),
        runtime_root: Some(unique_temp_dir("unused-root")),
        probe_timeout_ms: 5_000,
        ..Default::default()
    }
}

fn worker_config_with_port(exe: &Path, tag: &str) -> (RuntimeManagerConfig, PathBuf, PathBuf) {
    let dir = unique_temp_dir(tag);
    let port_file = dir.join("port.txt");
    let mut cfg = config_for(exe);
    cfg.extra_env = vec![(
        "FAKE_PORT_FILE".to_string(),
        port_file.to_string_lossy().into_owned(),
    )];
    (cfg, port_file, dir)
}

fn read_port_file(path: &Path) -> u16 {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(s) = fs::read_to_string(path) {
            if let Ok(port) = s.trim().parse::<u16>() {
                if port != 0 {
                    return port;
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "port file never written: {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn connect_ok(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
}

fn assert_port_refused_within(port: u16, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if !connect_ok(port) && !connect_ok(port) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "port {port} still accepting connections after {timeout:?} (child still alive)"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn write_fake_on_path(dir: &Path, exe: &Path) -> PathBuf {
    let dest = dir.join(format!("xt-js-runtime{}", std::env::consts::EXE_SUFFIX));
    fs::copy(exe, &dest).expect("copy fake runtime into PATH dir");
    dest
}

// ---------------------------------------------------------------------------
// 1. JSON tests
// ---------------------------------------------------------------------------

#[test]
fn json_parses_nested_unicode_surrogates_and_exact_u64() {
    let src = r#" {"a":[1,-2.5,1e3,true,false,null,{"k":"中文😀 \uD83D\uDE00"}],"n":18446744073709551615} "#;
    let v = parse_json(src).expect("valid json");
    assert_eq!(v.get("n").and_then(JsonValue::as_u64), Some(u64::MAX));
    let arr = v.get("a").and_then(JsonValue::as_array).unwrap();
    assert_eq!(arr[4], JsonValue::Bool(false));
    assert_eq!(
        arr[6].get("k").and_then(JsonValue::as_str),
        Some("中文😀 😀")
    );
    assert_eq!(arr[1].as_f64(), Some(-2.5));
    assert_eq!(v.get("missing"), None);
    assert!(!v.is_null());
    assert!(v.is_object());
    assert_eq!(v.as_object().map(<[_]>::len), Some(2));
    assert_eq!(JsonValue::num_i64(-42).as_i64(), Some(-42));
    let encoded = v.to_json_string();
    assert_eq!(parse_json(&encoded).unwrap(), v);
}

#[test]
fn json_rejects_duplicates_trailing_control_and_bad_numbers() {
    for bad in [
        r#"{"a":1,"a":2}"#,
        "[1,2] trailing",
        "01",
        "+1",
        "1.",
        ".5",
        "NaN",
        "Infinity",
        r#""\q""#,
        r#""\ud800""#,
        r#""\udc00""#,
        "\"raw\nnewline\"",
        "\"raw\x01ctrl\"",
        "[1,]",
        "{\"a\":1,}",
        "",
    ] {
        assert!(parse_json(bad).is_err(), "should reject: {bad:?}");
    }
}

#[test]
fn json_enforces_max_depth_and_quote_str_roundtrips() {
    let deep = format!(
        "{}0{}",
        "[".repeat(MAX_JSON_DEPTH + 5),
        "]".repeat(MAX_JSON_DEPTH + 5)
    );
    assert!(parse_json(&deep).is_err());
    let ok_depth = format!("{}0{}", "[".repeat(10), "]".repeat(10));
    assert!(parse_json(&ok_depth).is_ok());

    let special = "引号\"反斜杠\\ 控制\u{0001}\u{001f}\n\t😀/end";
    let q = quote_str(special);
    assert!(q.starts_with('"') && q.ends_with('"'));
    assert_eq!(parse_json(&q).unwrap().as_str(), Some(special));
}

// ---------------------------------------------------------------------------
// 2. Framing tests
// ---------------------------------------------------------------------------

#[test]
fn framing_roundtrip_multiple_frames_and_clean_eof() {
    let v1 = JsonValue::obj(vec![
        field("s", JsonValue::str("中文😀")),
        field("n", JsonValue::num_u64(u64::MAX)),
    ]);
    let v2 = JsonValue::arr(vec![JsonValue::Null, JsonValue::Bool(true)]);
    let mut buf = Vec::new();
    write_frame(&mut buf, &v1).unwrap();
    write_frame(&mut buf, &v2).unwrap();

    let mut cur = Cursor::new(buf);
    assert_eq!(read_frame(&mut cur).unwrap(), Some(v1));
    assert_eq!(read_frame(&mut cur).unwrap(), Some(v2));
    assert_eq!(read_frame(&mut cur).unwrap(), None);

    let mut empty = Cursor::new(Vec::<u8>::new());
    assert_eq!(read_frame(&mut empty).unwrap(), None);
}

#[test]
fn framing_rejects_partial_header_truncated_body_bad_length_and_non_utf8() {
    let mut partial_hdr = Cursor::new(vec![0u8, 0]);
    assert_eq!(
        read_frame(&mut partial_hdr),
        Err("js_frame_unexpected_eof_header".to_string())
    );

    let mut body = vec![0u8, 0, 0, 10];
    body.extend_from_slice(b"{}");
    assert_eq!(
        read_frame(&mut Cursor::new(body)),
        Err("js_frame_unexpected_eof_body".to_string())
    );

    for len in [0u32, u32::MAX] {
        let mut cur = Cursor::new(len.to_be_bytes().to_vec());
        let start = Instant::now();
        assert_eq!(
            read_frame(&mut cur),
            Err("js_frame_invalid_length".to_string())
        );
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "must reject before allocating"
        );
    }

    let oversized = ((MAX_FRAME_BYTES + 1) as u32).to_be_bytes().to_vec();
    assert_eq!(
        read_frame(&mut Cursor::new(oversized)),
        Err("js_frame_invalid_length".to_string())
    );

    let mut non_utf8 = 2u32.to_be_bytes().to_vec();
    non_utf8.extend_from_slice(&[0xff, 0xfe]);
    assert_eq!(
        read_frame(&mut Cursor::new(non_utf8)),
        Err("js_frame_not_utf8".to_string())
    );
}

#[test]
fn framing_write_rejects_oversized_frame_before_writing() {
    let big = JsonValue::str("x".repeat(MAX_FRAME_BYTES + 1));
    let mut out = Vec::new();
    assert_eq!(
        write_frame(&mut out, &big),
        Err("js_frame_too_large".to_string())
    );
    assert!(out.is_empty(), "must write zero bytes for oversized frame");
}

#[test]
fn envelopes_and_decode_response_semantics() {
    assert_eq!(
        request_envelope(7, "ping", JsonValue::Null).to_json_string(),
        r#"{"id":7,"method":"ping","params":null}"#
    );
    let ok = response_envelope_ok(7, JsonValue::Bool(true));
    assert_eq!(decode_response(7, &ok), Ok(JsonValue::Bool(true)));
    let no_result = parse_json(r#"{"id":7,"ok":true}"#).unwrap();
    assert_eq!(decode_response(7, &no_result), Ok(JsonValue::Null));

    let err_env = response_envelope_err(7, "boom_code");
    assert_eq!(
        decode_response(7, &err_env),
        Err("js_runtime_remote_error: boom_code".to_string())
    );
    assert_eq!(
        decode_response(8, &ok),
        Err("js_runtime_response_id_mismatch".to_string())
    );
    assert_eq!(
        decode_response(7, &JsonValue::Null),
        Err("js_runtime_response_invalid".to_string())
    );
    assert_eq!(
        decode_response(7, &parse_json(r#"{"id":7}"#).unwrap()),
        Err("js_runtime_response_invalid".to_string())
    );
}

// ---------------------------------------------------------------------------
// 3. SHA-256 and bootstrap tests (vectors verified with Python hashlib.sha256)
// ---------------------------------------------------------------------------

#[test]
fn sha256_matches_nist_and_python_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    let cases = [
        (
            55,
            "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318",
        ),
        (
            56,
            "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a",
        ),
        (
            64,
            "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb",
        ),
        (
            119,
            "31eba51c313a5c08226adf18d4a359cfdfd8d2e816b13f4af952f7ea6584dcfb",
        ),
        (
            120,
            "2f3d335432c70b580af0e8e1b3674a7c020d683aa5f73aaaedfdc55af904c21c",
        ),
        (
            128,
            "6836cf13bac400e9105071cd6af47084dfacad4e5e302c94bfed24e013afb73e",
        ),
        (
            1000,
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3",
        ),
    ];
    for (len, expected) in cases {
        assert_eq!(
            sha256_hex(&vec![b'a'; len]),
            expected,
            "sha256 mismatch for {len} bytes"
        );
    }
}

#[test]
fn sha256_file_streams_and_bootstrap_hash_consistent() {
    let dir = unique_temp_dir("sha256");
    let path = dir.join("blob.bin");
    let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(&path, &data).unwrap();
    assert_eq!(sha256_file(&path).unwrap(), sha256_hex(&data));
    let _ = fs::remove_dir_all(&dir);

    let src = bootstrap_source();
    assert!(src.contains("xt-js-sitecustomize"));
    assert!(src.contains("__xtInvokeCallbackSafe"));
    assert!(src.len() < 4000);
    assert_eq!(bootstrap_sha256(), sha256_hex(src.as_bytes()));
    assert_eq!(JS_BOOTSTRAP_NAME, "xt-js-sitecustomize");
    assert_eq!(JS_BOOTSTRAP_VERSION, 1);
    assert_eq!(PROTOCOL_VERSION, 1);
    assert_eq!(MAX_FRAME_BYTES, 32 * 1024 * 1024);
    assert_eq!(DEFAULT_ENGINE_VERSION, "0.22.0");
    assert_eq!(DEFAULT_RUNTIME_NAME, "xt-js-runtime");
}

#[test]
fn runtime_info_from_json_validation() {
    let info = RuntimeInfo {
        name: "xt-js-runtime".into(),
        engine: "boa".into(),
        engine_version: "0.22.0".into(),
        protocol_version: 1,
        capabilities: vec!["dom".into()],
    };
    assert_eq!(RuntimeInfo::from_json(&info.to_json()).unwrap(), info);
    let no_caps =
        parse_json(r#"{"name":"n","engine":"boa","engine_version":"1","protocol_version":1}"#)
            .unwrap();
    assert_eq!(
        RuntimeInfo::from_json(&no_caps).unwrap().capabilities,
        Vec::<String>::new()
    );
    let bad_proto = parse_json(
        r#"{"name":"n","engine":"boa","engine_version":"1","protocol_version":4294967296}"#,
    )
    .unwrap();
    assert!(RuntimeInfo::from_json(&bad_proto).is_err());
    let empty_name =
        parse_json(r#"{"name":"","engine":"boa","engine_version":"1","protocol_version":1}"#)
            .unwrap();
    assert!(RuntimeInfo::from_json(&empty_name).is_err());
    assert!(parse_runtime_info_json("  not json  ").is_err());
}

// ---------------------------------------------------------------------------
// 4. Probe tests
// ---------------------------------------------------------------------------

#[test]
fn probe_runtime_info_good_and_missing_binary() {
    let bins = fake_bins();
    let info = probe_runtime_info(&bins.good, 5_000).expect("probe good binary");
    assert_eq!(info.name, "xt-js-runtime");
    assert_eq!(info.engine, "boa");
    assert_eq!(info.engine_version, "0.22.0");
    assert_eq!(info.protocol_version, 1);
    assert_eq!(
        info.capabilities,
        vec!["dom".to_string(), "fetch-stream".to_string()]
    );
    assert_eq!(
        parse_runtime_info_json(&info.to_json().to_json_string()).unwrap(),
        info
    );

    let missing = bins
        .good
        .parent()
        .unwrap()
        .join("does-not-exist-xt-runtime.exe");
    assert!(probe_runtime_info(&missing, 500).is_err());
}

#[test]
fn probe_runtime_info_timeout_kills_child() {
    let bins = fake_bins();
    let start = Instant::now();
    let err = probe_runtime_info(&bins.hang_probe, 300).unwrap_err();
    let elapsed = start.elapsed();
    assert!(
        err.contains("js_runtime_probe_timeout"),
        "unexpected err: {err}"
    );
    assert!(
        elapsed < Duration::from_millis(2_000),
        "probe timeout took too long: {elapsed:?}"
    );
}

// ---------------------------------------------------------------------------
// 5 & 6. Discovery precedence, staging, receipts
// ---------------------------------------------------------------------------

#[test]
fn discovery_precedence_explicit_and_env_fail_closed() {
    let bins = fake_bins();
    let dir = unique_temp_dir("discovery");
    let path_dir = dir.join("path-bin");
    fs::create_dir_all(&path_dir).unwrap();
    let path_exe = write_fake_on_path(&path_dir, &bins.good);

    let lookup = DiscoveryLookup {
        env_bin: Some(bins.bad_name.clone().into_os_string()),
        env_root: Some(dir.join("nonexistent-root").into_os_string()),
        path_dirs: vec![path_dir.clone()],
    };

    // 1. Explicit wins over env_bin, managed root and PATH.
    let mut cfg = config_for(&bins.good);
    assert_eq!(
        resolve_runtime_executable_with(&cfg, &lookup).unwrap(),
        bins.good
    );

    // Explicit missing fails closed even though PATH and env candidates exist.
    cfg.executable = Some(dir.join("missing-explicit.exe"));
    let err = resolve_runtime_executable_with(&cfg, &lookup).unwrap_err();
    assert!(
        err.starts_with("js_runtime_explicit_executable_missing"),
        "{err}"
    );

    // 2. env_bin wins over managed root and PATH; missing env_bin fails closed.
    cfg = RuntimeManagerConfig {
        executable: None,
        runtime_root: Some(dir.join("nonexistent-root-2")),
        ..Default::default()
    };
    let env_lookup = DiscoveryLookup {
        env_bin: Some(bins.good.clone().into_os_string()),
        env_root: lookup.env_root.clone(),
        path_dirs: vec![path_dir.clone()],
    };
    assert_eq!(
        resolve_runtime_executable_with(&cfg, &env_lookup).unwrap(),
        bins.good
    );

    let bad_env_lookup = DiscoveryLookup {
        env_bin: Some(dir.join("missing-env-bin.exe").into_os_string()),
        env_root: lookup.env_root.clone(),
        path_dirs: vec![path_dir.clone()],
    };
    let err = resolve_runtime_executable_with(&cfg, &bad_env_lookup).unwrap_err();
    assert!(
        err.starts_with("js_runtime_env_executable_missing"),
        "{err}"
    );

    // 4. Empty everything -> js_runtime_not_found (root isolated to nonexistent dir).
    let clean_lookup = DiscoveryLookup {
        env_bin: None,
        env_root: Some(dir.join("empty-managed-root").into_os_string()),
        path_dirs: Vec::new(),
    };
    assert_eq!(
        resolve_runtime_executable_with(&cfg, &clean_lookup).unwrap_err(),
        "js_runtime_not_found".to_string()
    );
    let _ = path_exe;
}

#[test]
fn discovery_managed_root_receipt_sha_and_path_fallback() {
    let bins = fake_bins();
    let root = unique_temp_dir("managed-root");
    let path_dir = unique_temp_dir("managed-path");
    write_fake_on_path(&path_dir, &bins.bad_name);

    let cfg = RuntimeManagerConfig {
        executable: None,
        runtime_root: Some(root.clone()),
        ..Default::default()
    };
    let lookup = DiscoveryLookup {
        env_bin: None,
        env_root: Some(root.clone().into_os_string()),
        path_dirs: vec![path_dir.clone()],
    };

    // Managed cache empty -> falls back to PATH candidate (bad_name binary on disk).
    let fallback = resolve_runtime_executable_with(&cfg, &lookup).unwrap();
    assert!(
        fallback.starts_with(&path_dir),
        "expected PATH fallback, got {fallback:?}"
    );

    // Stage valid managed runtime -> beats PATH.
    let (staged_exe, outcome) = stage_local_runtime(&bins.good, &root, false).unwrap();
    assert_eq!(outcome, InstallOutcome::Installed);
    assert_eq!(
        resolve_runtime_executable_with(&cfg, &lookup).unwrap(),
        staged_exe
    );

    // Tamper ONE byte of managed exe (flip a byte inside the file) -> refused, NOT bypassed.
    let mut bytes = fs::read(&staged_exe).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    fs::write(&staged_exe, &bytes).unwrap();
    let err = resolve_runtime_executable_with(&cfg, &lookup).unwrap_err();
    assert_eq!(err, "js_runtime_receipt_sha256_mismatch");

    // Restore via overwrite staging -> works again.
    let (_, outcome2) = stage_local_runtime(&bins.good, &root, true).unwrap();
    assert_eq!(outcome2, InstallOutcome::Installed);
    assert_eq!(
        resolve_runtime_executable_with(&cfg, &lookup).unwrap(),
        staged_exe
    );

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&path_dir);
}

#[test]
fn discovery_lookup_from_env_is_consistent_with_env_readonly() {
    let lookup = DiscoveryLookup::from_env();
    assert_eq!(lookup.env_bin, std::env::var_os(RUNTIME_BIN_ENV));
    assert_eq!(lookup.env_root, std::env::var_os(RUNTIME_ROOT_ENV));
    let cfg = RuntimeManagerConfig {
        executable: Some(fake_bins().good.clone()),
        ..Default::default()
    };
    assert_eq!(resolve_runtime_executable(&cfg).unwrap(), fake_bins().good);
}

#[test]
fn stage_local_runtime_install_idempotent_and_overwrite_cycle() {
    let bins = fake_bins();
    let root = unique_temp_dir("stage-root");

    let (exe_path, outcome) = stage_local_runtime(&bins.good, &root, false).unwrap();
    assert_eq!(outcome, InstallOutcome::Installed);
    assert_eq!(exe_path, managed_runtime_exe(&root, "0.22.0"));
    assert_eq!(
        exe_path.parent().unwrap(),
        managed_runtime_dir(&root, "0.22.0")
    );

    let receipt_raw =
        fs::read_to_string(exe_path.parent().unwrap().join(RECEIPT_FILE_NAME)).unwrap();
    let receipt = parse_json(&receipt_raw).unwrap();
    assert_eq!(
        receipt.get("format").and_then(JsonValue::as_str),
        Some(RUNTIME_RECEIPT_FORMAT)
    );
    assert_eq!(
        receipt.get("engine_version").and_then(JsonValue::as_str),
        Some("0.22.0")
    );
    assert_eq!(
        receipt.get("protocol_version").and_then(JsonValue::as_u64),
        Some(1)
    );
    assert_eq!(
        receipt.get("sha256").and_then(JsonValue::as_str),
        Some(sha256_hex(&fs::read(&bins.good).unwrap()).as_str())
    );
    assert_eq!(
        receipt.get("size_bytes").and_then(JsonValue::as_u64),
        Some(fs::metadata(&bins.good).unwrap().len())
    );
    assert_eq!(
        probe_runtime_info(&exe_path, 5_000).unwrap().engine_version,
        "0.22.0"
    );
    verify_managed_installation(&exe_path, "0.22.0").unwrap();

    // Second call idempotent -> AlreadyPresent.
    let (exe2, outcome2) = stage_local_runtime(&bins.good, &root, false).unwrap();
    assert_eq!(outcome2, InstallOutcome::AlreadyPresent);
    assert_eq!(exe2, exe_path);

    // Tamper staged binary by appending bytes -> conflict when overwrite=false.
    {
        let mut f = fs::OpenOptions::new().append(true).open(&exe_path).unwrap();
        f.write_all(b"tamper-bytes").unwrap();
        f.flush().unwrap();
    }
    assert_eq!(
        verify_managed_installation(&exe_path, "0.22.0"),
        Err("js_runtime_receipt_sha256_mismatch".to_string())
    );
    assert_eq!(
        stage_local_runtime(&bins.good, &root, false).unwrap_err(),
        "js_runtime_install_target_conflict".to_string()
    );

    // overwrite=true replaces cleanly and removes backup/staging dirs.
    let (exe3, outcome3) = stage_local_runtime(&bins.good, &root, true).unwrap();
    assert_eq!(outcome3, InstallOutcome::Installed);
    assert_eq!(exe3, exe_path);
    verify_managed_installation(&exe_path, "0.22.0").unwrap();

    let root_entries: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        root_entries.len(),
        1,
        "no leftover staging/backup dirs in root: {root_entries:?}"
    );
    let version_entries: HashSet<_> = fs::read_dir(exe_path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        version_entries.len(),
        2,
        "only exe + receipt expected: {version_entries:?}"
    );
    assert!(version_entries.contains(OsStr::new(&format!(
        "xt-js-runtime{}",
        std::env::consts::EXE_SUFFIX
    ))));
    assert!(version_entries.contains(OsStr::new(RECEIPT_FILE_NAME)));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn stage_local_runtime_rejects_bad_protocol_and_path_traversal() {
    let bins = fake_bins();
    let root = unique_temp_dir("stage-guard");
    let err = stage_local_runtime(&bins.bad_proto, &root, false).unwrap_err();
    assert_eq!(err, "js_runtime_protocol_version_unsupported");
    assert!(fs::read_dir(&root)
        .map(|mut i| i.next().is_none())
        .unwrap_or(true));

    for bad in ["../evil", "a/b", r"a\b", "", "..", ".", "0.22.0;rm"] {
        assert!(
            validate_version_component(bad).is_err(),
            "should reject {bad:?}"
        );
        let cfg = RuntimeManagerConfig {
            executable: None,
            expected_engine_version: bad.to_string(),
            ..Default::default()
        };
        let lookup = DiscoveryLookup {
            env_bin: None,
            env_root: Some(root.clone().into_os_string()),
            path_dirs: Vec::new(),
        };
        assert!(resolve_runtime_executable_with(&cfg, &lookup).is_err());
    }
    assert!(validate_version_component("0.22.0").is_ok());
}

// ---------------------------------------------------------------------------
// 7-14. Worker lifecycle & framed RPC tests
// ---------------------------------------------------------------------------

#[test]
fn worker_spawn_ping_echo_remote_error_stays_healthy() {
    let cfg = config_for(&fake_bins().good);
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    assert!(w.pid() > 0);
    assert!(w.is_healthy());
    assert!(w.is_alive());
    w.ping(2_000).unwrap();

    let complex = JsonValue::obj(vec![
        field("big_id", JsonValue::num_u64(u64::MAX)),
        field("neg", JsonValue::num_i64(-9_007_199_254_740_993)),
        field("unicode", JsonValue::str("你好，世界 🚀🦀")),
        field(
            "nested",
            JsonValue::arr(vec![
                JsonValue::obj(vec![field("a", JsonValue::Bool(true))]),
                JsonValue::Null,
                JsonValue::num_f64(1.25),
            ]),
        ),
        field("quote", JsonValue::str("quote\" \\ \n tab\t")),
    ]);
    let echoed = w.call("echo", complex.clone(), 2_000).unwrap();
    assert_eq!(echoed, complex);

    let err = w.call("err", JsonValue::obj(vec![]), 2_000).unwrap_err();
    assert!(
        err.contains("js_runtime_remote_error") && err.contains("synthetic_boom"),
        "{err}"
    );
    assert!(w.is_healthy(), "remote error must NOT kill worker");
    w.ping(2_000).unwrap();
    w.shutdown().expect("clean shutdown exit code 0");
}

#[test]
fn worker_spawn_rejects_mismatched_probe_handshakes() {
    let bins = fake_bins();

    let err = JsWorkerHandle::spawn(&config_for(&bins.bad_proto)).unwrap_err();
    assert!(
        err.starts_with("js_runtime_protocol_version_mismatch"),
        "{err}"
    );

    let err = JsWorkerHandle::spawn(&config_for(&bins.bad_ver)).unwrap_err();
    assert!(
        err.starts_with("js_runtime_engine_version_mismatch"),
        "{err}"
    );

    let err = JsWorkerHandle::spawn(&config_for(&bins.bad_name)).unwrap_err();
    assert!(err.starts_with("js_runtime_name_mismatch"), "{err}");
}

#[test]
fn worker_spawn_rejects_bad_hello_and_kills_child() {
    let (mut cfg, port_file, dir) = worker_config_with_port(&fake_bins().good, "bad-hello");
    cfg.extra_env
        .push(("FAKE_BAD_HELLO".to_string(), "1".to_string()));
    let err = JsWorkerHandle::spawn(&cfg).unwrap_err();
    assert!(err.contains("hello"), "expected hello error, got: {err}");
    let port = read_port_file(&port_file);
    assert_port_refused_within(port, Duration::from_secs(2));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn worker_echoes_multimegabyte_payloads_sequentially() {
    let cfg = config_for(&fake_bins().good);
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    for round in 0..2 {
        let filler: String = "abcdefgh中文😀0123456789".repeat(150_000); // > 3 MiB UTF-8
        let payload = JsonValue::obj(vec![
            field("round", JsonValue::num_u64(round)),
            field("max_u64", JsonValue::num_u64(u64::MAX)),
            field("blob", JsonValue::str(filler)),
        ]);
        let expected_len = payload.to_json_string().len();
        assert!(
            expected_len > 3 * 1024 * 1024,
            "payload must exceed 3 MiB ({expected_len})"
        );
        let echoed = w.call("echo", payload.clone(), 10_000).unwrap();
        assert_eq!(echoed, payload, "3 MiB round {round} mismatch");
        assert!(w.is_healthy());
    }
    w.shutdown().expect("clean shutdown exit code 0");
}

#[test]
fn worker_stderr_flood_does_not_deadlock() {
    let mut cfg = config_for(&fake_bins().good);
    cfg.extra_env
        .push(("FAKE_FLOOD_STDERR".to_string(), "1".to_string()));
    let start = Instant::now();
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn despite 2 MiB stderr flood");
    w.ping(3_000).unwrap();
    let echoed = w
        .call("echo", JsonValue::str("after-flood"), 3_000)
        .unwrap();
    assert_eq!(echoed, JsonValue::str("after-flood"));
    let tail = w.stderr_tail();
    assert!(!tail.is_empty());
    assert!(
        tail.len() <= 65 * 1024 + 16,
        "stderr ring unbounded? len={}",
        tail.len()
    );
    assert!(start.elapsed() < Duration::from_secs(5));
    w.shutdown().expect("clean shutdown exit code 0");
}

#[test]
fn worker_timeout_kills_child_prevents_desync() {
    let (cfg, port_file, dir) = worker_config_with_port(&fake_bins().good, "timeout");
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    let port = read_port_file(&port_file);
    assert!(connect_ok(port), "port should be live while child running");

    let start = Instant::now();
    let err = w.call("hang", JsonValue::obj(vec![]), 300).unwrap_err();
    let elapsed = start.elapsed();
    assert!(err.contains("js_runtime_request_timeout"), "{err}");
    assert!(
        elapsed < Duration::from_millis(2_000),
        "timeout handling slow: {elapsed:?}"
    );
    assert!(!w.is_healthy());
    assert!(!w.is_alive());
    assert_eq!(
        w.ping(1_000),
        Err("js_runtime_worker_unhealthy".to_string())
    );
    assert_port_refused_within(port, Duration::from_secs(2));

    drop(w);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn worker_crash_disconnect_marks_unhealthy() {
    let (cfg, port_file, dir) = worker_config_with_port(&fake_bins().good, "crash");
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    let port = read_port_file(&port_file);

    let err = w.call("crash", JsonValue::obj(vec![]), 2_000).unwrap_err();
    assert!(err.contains("js_runtime_disconnected"), "{err}");
    assert!(!w.is_healthy());
    let start = Instant::now();
    assert_eq!(
        w.ping(1_000),
        Err("js_runtime_worker_unhealthy".to_string())
    );
    assert!(start.elapsed() < Duration::from_millis(500));
    assert_port_refused_within(port, Duration::from_secs(2));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn worker_response_id_mismatch_marks_unhealthy_and_kills() {
    let (cfg, port_file, _dir) = worker_config_with_port(&fake_bins().good, "id-mismatch");
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    let port = read_port_file(&port_file);
    let err = w
        .call("wrong_id", JsonValue::obj(vec![]), 2_000)
        .unwrap_err();
    assert_eq!(err, "js_runtime_response_id_mismatch");
    assert!(!w.is_healthy());
    assert_port_refused_within(port, Duration::from_secs(2));
}

#[test]
fn worker_shutdown_and_drop_reap_child_without_orphans() {
    // Graceful shutdown(self).
    let (cfg, port_file, dir1) = worker_config_with_port(&fake_bins().good, "shutdown");
    let w = JsWorkerHandle::spawn(&cfg).expect("spawn for shutdown");
    let port1 = read_port_file(&port_file);
    let start = Instant::now();
    w.shutdown().expect("clean shutdown exit code 0");
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_port_refused_within(port1, Duration::from_secs(2));
    let _ = fs::remove_dir_all(&dir1);

    // Drop without shutdown kills sleeping/idle child and joins threads promptly.
    let (cfg2, port_file2, dir2) = worker_config_with_port(&fake_bins().good, "drop");
    let port2;
    {
        let _w2 = JsWorkerHandle::spawn(&cfg2).expect("spawn for drop");
        port2 = read_port_file(&port_file2);
        assert!(connect_ok(port2));
    }
    assert_port_refused_within(port2, Duration::from_secs(2));
    let _ = fs::remove_dir_all(&dir2);
}

// ---------------------------------------------------------------------------
// 8. Warm pool tests
// ---------------------------------------------------------------------------

#[test]
fn pool_prewarm_acquire_release_reuse_and_unhealthy_drop() {
    let mut cfg = config_for(&fake_bins().good);
    cfg.pool_capacity = 2;
    let mut pool = JsRuntimePool::new(cfg);
    assert_eq!(pool.capacity(), 2);
    assert_eq!(pool.idle_count(), 0);

    assert_eq!(pool.prewarm(2).unwrap(), 2);
    assert_eq!(pool.idle_count(), 2);
    // prewarm target above capacity is clamped to capacity.
    assert_eq!(pool.prewarm(5).unwrap(), 2);
    assert_eq!(pool.idle_count(), 2);

    let mut a = pool.acquire().unwrap();
    let b = pool.acquire().unwrap();
    assert_eq!(pool.idle_count(), 0);
    let pid_a = a.pid();
    assert_ne!(pid_a, b.pid());
    a.ping(1_000).unwrap();

    // Warm reuse returns worker A with same PID.
    pool.release(a);
    assert_eq!(pool.idle_count(), 1);
    let a_again = pool.acquire().unwrap();
    assert_eq!(a_again.pid(), pid_a, "expected warm reuse of worker A");
    pool.release(a_again);
    assert_eq!(pool.idle_count(), 1);
    // `b` still healthy -> release into pool (now idle=2).
    pool.release(b);
    assert_eq!(pool.idle_count(), 2);

    // Crash a worker -> release must NOT pool it.
    let mut crashed = pool.acquire().unwrap();
    let _ = crashed
        .call("crash", JsonValue::obj(vec![]), 2_000)
        .unwrap_err();
    assert!(!crashed.is_healthy());
    pool.release(crashed);
    // One healthy worker remains idle (was already in pool); crashed one dropped.
    assert_eq!(pool.idle_count(), 1);

    // Release beyond capacity drops excess workers.
    let extra = pool.acquire().unwrap();
    let extra2 = JsWorkerHandle::spawn(&config_for(&fake_bins().good)).unwrap();
    pool.release(extra);
    pool.release(extra2);
    assert_eq!(pool.idle_count(), 2);

    drop(pool);

    // pool_capacity = 0 clamps to 1.
    let mut zero_cfg = config_for(&fake_bins().good);
    zero_cfg.pool_capacity = 0;
    let p0 = JsRuntimePool::new(zero_cfg);
    assert_eq!(p0.capacity(), 1);
}

// Source exe has different bytes from `fake_bins().good` and passes the
// `--runtime-info` pre-probe (0.22.0 / protocol 1), but once staged into a
// `0.22.0` managed version dir its post-install probe reports 0.99.0. This
// deterministically reproduces a post-install probe/version mismatch.
const POST_INSTALL_MISMATCH_RUNTIME_SRC: &str = r#"
use std::io::Write;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("--runtime-info") { return; }
    let marker = b"XT_POST_INSTALL_PROBE_MISMATCH_MARKER";
    let self_path = std::env::current_exe().unwrap_or_default();
    let in_managed_dir = self_path.parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str()) == Some("0.22.0");
    let bytes = std::fs::read(&self_path).unwrap_or_default();
    let mismatch = in_managed_dir && bytes.windows(marker.len()).any(|w| w == marker);
    let ver = if mismatch { "0.99.0" } else { "0.22.0" };
    print!("{{\"name\":\"xt-js-runtime\",\"engine\":\"boa\",\"engine_version\":\"{ver}\",\"protocol_version\":1,\"capabilities\":[]}}");
    let _ = std::io::stdout().flush();
}
"#;

#[test]
fn adv04_overwrite_failure_rolls_back_previous_valid_installation() {
    let bins = fake_bins();
    let root = unique_temp_dir("adv04-rollback");
    let (old_exe, outcome) = stage_local_runtime(&bins.good, &root, false).unwrap();
    assert_eq!(outcome, InstallOutcome::Installed);
    let old_bytes = fs::read(&old_exe).unwrap();
    let old_receipt = fs::read(old_exe.parent().unwrap().join(RECEIPT_FILE_NAME)).unwrap();
    let old_sha = sha256_hex(&old_bytes);
    verify_managed_installation(&old_exe, "0.22.0").unwrap();

    // Compile a valid, byte-different source whose installed post-install probe fails.
    let dir = unique_temp_dir("adv04-source");
    let src_path = dir.join("post_install_mismatch.rs");
    let source_exe = dir.join(format!("source{}", std::env::consts::EXE_SUFFIX));
    fs::write(&src_path, POST_INSTALL_MISMATCH_RUNTIME_SRC).unwrap();
    let compiled = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&src_path)
        .arg("-o")
        .arg(&source_exe)
        .output()
        .expect("rustc for post-install mismatch fixture");
    assert!(
        compiled.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    assert_ne!(fs::read(&source_exe).unwrap(), old_bytes);
    assert_eq!(
        probe_runtime_info(&source_exe, 5_000)
            .unwrap()
            .engine_version,
        "0.22.0"
    );

    let err = stage_local_runtime(&source_exe, &root, true).unwrap_err();
    assert_eq!(err, "js_runtime_post_install_probe_mismatch");

    // Previous valid installation (binary + receipt) is fully restored.
    assert!(old_exe.is_file(), "previous valid runtime exe was lost");
    assert_eq!(fs::read(&old_exe).unwrap(), old_bytes);
    assert_eq!(sha256_hex(&fs::read(&old_exe).unwrap()), old_sha);
    assert_eq!(
        fs::read(old_exe.parent().unwrap().join(RECEIPT_FILE_NAME)).unwrap(),
        old_receipt
    );
    verify_managed_installation(&old_exe, "0.22.0").unwrap();
    assert_eq!(
        probe_runtime_info(&old_exe, 5_000).unwrap().engine_version,
        "0.22.0"
    );
    let root_entries: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(root_entries, vec![OsStr::new("0.22.0")]);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&dir);
}
