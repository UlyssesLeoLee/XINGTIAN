//! P18-05 event cursor (`next_cursor`/`has_more`) and bounded long-poll (`wait_ms`) tests.
//!
//! All tests use pure std, loopback-only sockets (with explicit timeouts) or
//! `about:`/`tab_select` in-memory pool operations, and bounded mpsc `recv_timeout`
//! guards so a regression fails via assertion (`rc=101`) rather than hanging.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_json::{field, parse_json, JsonValue};
use aiweb_console::headless_pool::HeadlessPool;
use aiweb_console::mcp_tools::call_tool_via_pool;

fn s(v: &str) -> JsonValue {
    JsonValue::str(v)
}

fn n(v: u64) -> JsonValue {
    JsonValue::num_u64(v)
}

fn ju64(v: &JsonValue, key: &str) -> u64 {
    v.get(key)
        .and_then(JsonValue::as_u64)
        .unwrap_or_else(|| panic!("expected u64 field '{key}' in {v:?}"))
}

fn jbool(v: &JsonValue, key: &str) -> bool {
    v.get(key)
        .and_then(JsonValue::as_bool)
        .unwrap_or_else(|| panic!("expected bool field '{key}' in {v:?}"))
}

fn create_session(pool: &HeadlessPool, sid: &str) -> JsonValue {
    pool.execute(
        "session_create",
        &JsonValue::obj(vec![field("session_id", s(sid))]),
    )
    .expect("create session")
}

fn push_tab_select_events(pool: &HeadlessPool, sid: &str, tab_id: u64, count: usize) {
    for _ in 0..count {
        pool.execute(
            "tab_select",
            &JsonValue::obj(vec![
                field("session_id", s(sid)),
                field("tab_id", n(tab_id)),
            ]),
        )
        .expect("tab_select pushes an event");
    }
}

fn read_events(pool: &HeadlessPool, sid: &str, extra: Vec<(String, JsonValue)>) -> JsonValue {
    let mut entries = vec![field("session_id", s(sid))];
    entries.extend(extra);
    pool.execute("events", &JsonValue::obj(entries))
        .expect("events op succeeds")
}

fn event_seqs(res: &JsonValue) -> Vec<u64> {
    res.get("events")
        .and_then(JsonValue::as_array)
        .expect("events array")
        .iter()
        .map(|ev| ju64(ev, "seq"))
        .collect()
}

// 1. Multi-page cursor traversal: 25 events, limit=7 -> 4 pages, 0 loss, 0 dup.
#[test]
fn next_cursor_paginates_without_loss_and_preserves_next_seq() {
    let pool = HeadlessPool::new();
    let sid = "lp_pages_25";
    let created = create_session(&pool, sid);
    let tab_id = ju64(&created, "active_tab_id");
    // Fresh session already has 2 events (session_create seq=1, tab_new seq=2).
    // Add 23 more so total is exactly 25 events with seqs 1..=25, next_event_seq=26.
    push_tab_select_events(&pool, sid, tab_id, 23);

    let mut cursor = 0u64; // first page since_seq = 0
    let mut all_seqs: Vec<u64> = Vec::new();
    let mut page_count = 0usize;
    let first_next_seq = 26u64;
    loop {
        let page = read_events(
            &pool,
            sid,
            vec![field("since_seq", n(cursor)), field("limit", n(7))],
        );
        page_count += 1;
        assert!(page_count <= 10, "pagination did not terminate");
        let seqs = event_seqs(&page);
        all_seqs.extend_from_slice(&seqs);
        // Legacy next_seq stays the global next event sequence number on EVERY page.
        assert_eq!(ju64(&page, "next_seq"), first_next_seq);
        if jbool(&page, "has_more") {
            let last_seq = *seqs.last().expect("non-empty page on has_more");
            assert_eq!(ju64(&page, "next_cursor"), last_seq + 1);
            assert!(
                page_count < 4,
                "expected only 4 pages for 25 events limit=7"
            );
            cursor = ju64(&page, "next_cursor");
        } else {
            assert_eq!(page_count, 4, "25 items at limit=7 must take 4 pages");
            break;
        }
    }
    assert_eq!(all_seqs, (1u64..=25).collect::<Vec<u64>>());

    // Old next_seq used as a page cursor jumps straight to the global end of log
    // and loses unread events 8..=25; next_cursor (8 after page 1) does not.
    let page1 = read_events(
        &pool,
        sid,
        vec![field("since_seq", n(0)), field("limit", n(7))],
    );
    assert_eq!(ju64(&page1, "next_cursor"), 8);
    assert_eq!(ju64(&page1, "next_seq"), 26);
    let via_legacy_next_seq = read_events(
        &pool,
        sid,
        vec![
            field("since_seq", n(ju64(&page1, "next_seq"))),
            field("limit", n(7)),
        ],
    );
    assert_eq!(ju64(&via_legacy_next_seq, "count"), 0);
}

// 2. Empty result: next_cursor == since_seq and has_more == false.
#[test]
fn empty_result_keeps_next_cursor_equal_to_since_seq() {
    let pool = HeadlessPool::new();
    let sid = "lp_empty_cursor";
    create_session(&pool, sid); // only seq 1 and 2 exist
    let res = read_events(
        &pool,
        sid,
        vec![field("since_seq", n(5)), field("limit", n(7))],
    );
    assert_eq!(ju64(&res, "count"), 0);
    assert!(event_seqs(&res).is_empty());
    assert_eq!(ju64(&res, "next_cursor"), 5);
    assert_eq!(
        ju64(&res, "next_seq"),
        3,
        "legacy next_seq still global next seq"
    );
    assert!(!jbool(&res, "has_more"));

    // Tail-following at current global next seq is also immediately empty.
    let tail = read_events(&pool, sid, vec![field("since_seq", n(3))]);
    assert_eq!(ju64(&tail, "count"), 0);
    assert_eq!(ju64(&tail, "next_cursor"), 3);
    assert!(!jbool(&tail, "has_more"));
}

// 3. Exactly `limit` remaining -> has_more = false; follow-up page is empty.
#[test]
fn exact_limit_boundary_has_more_false() {
    let pool = HeadlessPool::new();
    let sid = "lp_exact_limit";
    let created = create_session(&pool, sid);
    push_tab_select_events(&pool, sid, ju64(&created, "active_tab_id"), 5); // 2 + 5 = 7 events

    let page1 = read_events(
        &pool,
        sid,
        vec![field("since_seq", n(1)), field("limit", n(7))],
    );
    assert_eq!(ju64(&page1, "count"), 7);
    assert_eq!(event_seqs(&page1), (1u64..=7).collect::<Vec<u64>>());
    assert!(
        !jbool(&page1, "has_more"),
        "exactly limit items left => has_more=false"
    );
    assert_eq!(ju64(&page1, "next_cursor"), 8);
    assert_eq!(ju64(&page1, "next_seq"), 8);

    let page2 = read_events(
        &pool,
        sid,
        vec![
            field("since_seq", n(ju64(&page1, "next_cursor"))),
            field("limit", n(7)),
        ],
    );
    assert_eq!(ju64(&page2, "count"), 0);
    assert!(!jbool(&page2, "has_more"));
    assert_eq!(ju64(&page2, "next_cursor"), ju64(&page1, "next_cursor"));
}

// 4. limit + 1 remaining -> has_more = true and next page gets item limit + 1 exactly.
#[test]
fn one_past_limit_has_more_true_and_no_skipped_page() {
    let pool = HeadlessPool::new();
    let sid = "lp_over_limit";
    let created = create_session(&pool, sid);
    push_tab_select_events(&pool, sid, ju64(&created, "active_tab_id"), 6); // 2 + 6 = 8 events

    let page1 = read_events(
        &pool,
        sid,
        vec![field("since_seq", n(1)), field("limit", n(7))],
    );
    assert_eq!(ju64(&page1, "count"), 7);
    assert_eq!(event_seqs(&page1), (1u64..=7).collect::<Vec<u64>>());
    assert!(jbool(&page1, "has_more"));
    assert_eq!(ju64(&page1, "next_cursor"), 8);

    let page2 = read_events(
        &pool,
        sid,
        vec![
            field("since_seq", n(ju64(&page1, "next_cursor"))),
            field("limit", n(7)),
        ],
    );
    assert_eq!(ju64(&page2, "count"), 1);
    assert_eq!(event_seqs(&page2), vec![8]);
    assert!(!jbool(&page2, "has_more"));
    assert_eq!(ju64(&page2, "next_cursor"), 9);
}

// 5. wait_ms omitted or 0 returns immediately (default legacy behavior).
#[test]
fn wait_ms_default_and_zero_return_immediately() {
    let pool = HeadlessPool::new();
    let sid = "lp_wait_zero";
    create_session(&pool, sid);
    let t0 = Instant::now();
    let default_wait = read_events(&pool, sid, vec![field("since_seq", n(3))]);
    let d1 = t0.elapsed();

    let t1 = Instant::now();
    let zero_wait = read_events(
        &pool,
        sid,
        vec![field("since_seq", n(3)), field("wait_ms", n(0))],
    );
    let d2 = t1.elapsed();

    assert!(d1 < Duration::from_millis(500), "default wait took {d1:?}");
    assert!(d2 < Duration::from_millis(500), "wait_ms=0 took {d2:?}");
    assert_eq!(ju64(&default_wait, "next_cursor"), 3);
    assert_eq!(ju64(&zero_wait, "next_cursor"), 3);
    assert!(!jbool(&zero_wait, "has_more"));
}

// 6. Invalid wait_ms values rejected as 400 invalid_argument at pool, MCP and REST JSON layers;
//    upper bound 30000 is accepted (returns immediately when events already exist).
#[test]
fn wait_ms_invalid_values_rejected_400_and_upper_bound_accepted() {
    let pool = HeadlessPool::new();
    let sid = "lp_wait_invalid";
    create_session(&pool, sid);

    let invalid_pool: Vec<JsonValue> = vec![
        n(30001),
        JsonValue::num_i64(-1),
        s("100"), // JSON body string must NOT be coerced
        JsonValue::Bool(true),
        JsonValue::Bool(false),
        JsonValue::num_f64(100.5),
    ];
    for bad in invalid_pool {
        let err = pool
            .execute(
                "events",
                &JsonValue::obj(vec![
                    field("session_id", s(sid)),
                    field("wait_ms", bad.clone()),
                ]),
            )
            .expect_err("invalid wait_ms must fail");
        assert_eq!(err.code, "invalid_argument", "bad={bad:?} err={err:?}");
        assert_eq!(err.http_status, 400, "bad={bad:?}");
    }

    // Boundary 30000 accepted: events already exist so no wait is needed.
    let t0 = Instant::now();
    let ok_max = read_events(
        &pool,
        sid,
        vec![field("since_seq", n(1)), field("wait_ms", n(30_000))],
    );
    assert!(ju64(&ok_max, "count") >= 2);
    assert!(t0.elapsed() < Duration::from_millis(500));

    // MCP layer error token for invalid wait_ms.
    let mcp_err = call_tool_via_pool(
        &pool,
        "browser_events",
        &JsonValue::obj(vec![
            field("session_id", s(sid)),
            field("wait_ms", n(30001)),
        ]),
    );
    assert_eq!(
        mcp_err.get("isError").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert!(mcp_err.to_json_string().contains("invalid_argument"));

    // REST JSON body errors over real HTTP (string "100" and bool true rejected).
    let (_guard, port) = spawn_browserd();
    let mut reader = BufReader::new(connect(port));
    for body in [
        "{\"session_id\":\"rest_b1\",\"wait_ms\":\"100\"}".to_string(),
        "{\"session_id\":\"rest_b1\",\"wait_ms\":true}".to_string(),
        "{\"session_id\":\"rest_b1\",\"wait_ms\":-1}".to_string(),
        "{\"session_id\":\"rest_b1\",\"wait_ms\":30001}".to_string(),
        "{\"session_id\":\"rest_b1\",\"wait_ms\":10.5}".to_string(),
    ] {
        let r = rest_roundtrip(
            &mut reader,
            &format!(
                "POST /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                body.len()
            ),
        );
        assert_eq!(r.status, 400, "body={body} -> {}", r.text());
        assert!(r.text().contains("invalid_argument"), "body={}", r.text());
    }
}

// 7. Early wake: event produced ~100ms after long poll starts wakes it well before 1000ms.
#[test]
fn long_poll_wakes_early_when_event_arrives() {
    let pool = Arc::new(HeadlessPool::new());
    let sid = "lp_early_wake";
    let created = create_session(&pool, sid);
    let tab_id = ju64(&created, "active_tab_id");
    let cursor = ju64(&read_events(&pool, sid, vec![]), "next_seq");

    let push_done = Arc::new(Mutex::new(None::<Instant>));
    let push_done_writer = Arc::clone(&push_done);
    let pool_prod = Arc::clone(&pool);
    let sid_prod = sid.to_string();
    let producer = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        pool_prod
            .execute(
                "tab_select",
                &JsonValue::obj(vec![
                    field("session_id", s(&sid_prod)),
                    field("tab_id", n(tab_id)),
                ]),
            )
            .expect("producer tab_select");
        let mut slot = push_done_writer.lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(Instant::now());
    });

    let t0 = Instant::now();
    let res = pool
        .execute(
            "events",
            &JsonValue::obj(vec![
                field("session_id", s(sid)),
                field("since_seq", n(cursor)),
                field("limit", n(100)),
                field("wait_ms", n(1000)),
            ]),
        )
        .expect("long poll returns Ok");
    let t_return = Instant::now();
    let total_elapsed = t_return.duration_since(t0);
    producer.join().expect("producer join");
    let push_done_instant = push_done
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .expect("push_done recorded");

    let wake_latency = t_return.saturating_duration_since(push_done_instant);
    eprintln!(
        "MEASURE early_wake: total_ms={:.2} wake_after_push_ms={:.2}",
        total_elapsed.as_secs_f64() * 1000.0,
        wake_latency.as_secs_f64() * 1000.0
    );
    assert!(
        total_elapsed < Duration::from_millis(800),
        "waited too long: {total_elapsed:?}"
    );
    assert!(
        wake_latency < Duration::from_millis(200),
        "wake latency too high: {wake_latency:?}"
    );

    let seqs = event_seqs(&res);
    assert!(
        seqs.contains(&cursor),
        "expected new event seq {cursor} in {seqs:?}"
    );
    assert_eq!(ju64(&res, "next_cursor"), *seqs.last().unwrap() + 1);
    assert!(!jbool(&res, "session_closed"));
}

// 8. No events: wait_ms=1000 returns in [1000ms, 1300ms] with empty events and next_cursor == since_seq.
#[test]
fn long_poll_timeout_returns_after_wait_ms() {
    let pool = HeadlessPool::new();
    let sid = "lp_timeout_1000";
    create_session(&pool, sid);
    let cursor = ju64(&read_events(&pool, sid, vec![]), "next_seq");

    let mut measured = Vec::new();
    for _ in 0..5 {
        let t0 = Instant::now();
        let res = read_events(
            &pool,
            sid,
            vec![
                field("since_seq", n(cursor)),
                field("limit", n(10)),
                field("wait_ms", n(1000)),
            ],
        );
        let elapsed = t0.elapsed();
        measured.push(elapsed.as_secs_f64() * 1000.0);
        assert!(
            elapsed >= Duration::from_millis(1000) && elapsed <= Duration::from_millis(1300),
            "timeout elapsed out of [1000, 1300]ms: {elapsed:?}"
        );
        assert_eq!(ju64(&res, "count"), 0);
        assert!(event_seqs(&res).is_empty());
        assert_eq!(ju64(&res, "next_cursor"), cursor);
        assert!(!jbool(&res, "has_more"));
    }
    eprintln!("MEASURE timeout_1000ms runs_ms={measured:.2?}");
}

// 9. Long poll waiting on session S never blocks session_info / navigate on S.
#[test]
fn long_poll_does_not_block_same_session_operations() {
    let pool = Arc::new(HeadlessPool::new());
    let sid = "lp_nonblocking";
    create_session(&pool, sid);
    let cursor = ju64(&read_events(&pool, sid, vec![]), "next_seq");

    let pool_a = Arc::clone(&pool);
    let sid_a = sid.to_string();
    let (tx_a, rx_a) = mpsc::channel();
    let handle_a = thread::spawn(move || {
        let t0 = Instant::now();
        let res = pool_a.execute(
            "events",
            &JsonValue::obj(vec![
                field("session_id", s(&sid_a)),
                field("since_seq", n(cursor)),
                field("wait_ms", n(1500)),
            ]),
        );
        let _ = tx_a.send((t0.elapsed(), res));
    });

    thread::sleep(Duration::from_millis(150));
    // Concurrent read-only session op on the SAME session must finish <500ms.
    let t_info = Instant::now();
    let info = pool.execute(
        "session_info",
        &JsonValue::obj(vec![field("session_id", s(sid))]),
    );
    let info_elapsed = t_info.elapsed();
    assert!(info.is_ok(), "session_info failed: {info:?}");
    assert!(
        info_elapsed < Duration::from_millis(500),
        "session_info blocked by long poll: {info_elapsed:?}"
    );

    // Concurrent write/navigation op on the SAME session also <500ms (and emits an
    // event that wakes the long poll cleanly before its 1500ms timeout).
    let t_nav = Instant::now();
    let nav = pool.execute(
        "navigate",
        &JsonValue::obj(vec![
            field("session_id", s(sid)),
            field("url", s("about:home")),
        ]),
    );
    let nav_elapsed = t_nav.elapsed();
    assert!(nav.is_ok(), "about:home navigate failed: {nav:?}");
    assert!(
        nav_elapsed < Duration::from_millis(500),
        "navigate blocked by long poll: {nav_elapsed:?}"
    );

    let (long_poll_elapsed, long_poll_res) = rx_a
        .recv_timeout(Duration::from_secs(5))
        .expect("long poll thread must report completion");
    let long_poll_val = long_poll_res.expect("long poll returns Ok");
    assert!(long_poll_elapsed < Duration::from_millis(1300));
    assert!(
        !event_seqs(&long_poll_val).is_empty(),
        "navigate event delivered"
    );
    eprintln!(
        "MEASURE nonblock: session_info_ms={:.2} navigate_ms={:.2} long_poll_total_ms={:.2}",
        info_elapsed.as_secs_f64() * 1000.0,
        nav_elapsed.as_secs_f64() * 1000.0,
        long_poll_elapsed.as_secs_f64() * 1000.0
    );
    handle_a.join().expect("join long poll thread");
}

// 10. Session closed during wait_ms=10000 long poll: long poll exits well before 1500ms after close.
#[test]
fn session_close_exits_suspended_long_poll_without_hang() {
    let pool = Arc::new(HeadlessPool::new());
    let sid = "lp_close_exit";
    create_session(&pool, sid);
    let cursor = ju64(&read_events(&pool, sid, vec![]), "next_seq");

    let pool_a = Arc::clone(&pool);
    let sid_a = sid.to_string();
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let t0 = Instant::now();
        let res = pool_a.execute(
            "events",
            &JsonValue::obj(vec![
                field("session_id", s(&sid_a)),
                field("since_seq", n(cursor)),
                field("wait_ms", n(10_000)),
            ]),
        );
        let _ = tx.send((t0.elapsed(), res));
    });

    thread::sleep(Duration::from_millis(150));
    let t_close = Instant::now();
    let closed = pool.execute(
        "session_close",
        &JsonValue::obj(vec![field("session_id", s(sid))]),
    );
    assert!(closed.is_ok(), "session_close failed: {closed:?}");
    let close_elapsed = t_close.elapsed();

    // Bounded recv_timeout guarantees the test itself can never hang forever.
    let (lp_elapsed, lp_res) = rx
        .recv_timeout(Duration::from_millis(1500))
        .expect("long poll must exit within 1500ms after session close");
    let val = lp_res.expect("closed long poll returns Ok (not 500)");
    assert_eq!(ju64(&val, "next_cursor"), cursor);
    assert!(event_seqs(&val).is_empty());
    assert!(!jbool(&val, "has_more"));
    assert!(
        jbool(&val, "session_closed"),
        "session_closed flag expected"
    );
    assert!(lp_elapsed < Duration::from_secs(2));

    // Subsequent lookups fail cleanly with 404 session_not_found.
    let err = pool
        .execute(
            "events",
            &JsonValue::obj(vec![field("session_id", s(sid)), field("wait_ms", n(1000))]),
        )
        .expect_err("closed session must not be found");
    assert_eq!(err.code, "session_not_found");
    assert_eq!(err.http_status, 404);

    eprintln!(
        "MEASURE close_wake: close_op_ms={:.2} long_poll_total_ms={:.2}",
        close_elapsed.as_secs_f64() * 1000.0,
        lp_elapsed.as_secs_f64() * 1000.0
    );
    handle.join().expect("join closed long poll thread");
}

// 11. End-to-end REST GET /api/v1/events with wait_ms query over HTTP keep-alive:
//     HTTP 200 after >=200ms, keep-alive socket reusable for subsequent long-poll/normal/400 requests.
#[test]
fn rest_events_wait_ms_end_to_end_and_keep_alive_reuse() {
    let (_guard, port) = spawn_browserd();
    let mut reader = BufReader::new(connect(port));
    let sid = "rest_lp_e2e";

    let body = format!("{{\"session_id\":\"{sid}\"}}");
    let created = http_post_json(&mut reader, "/api/v1/session_create", &body);
    assert_eq!(created.status, 200, "create body={}", created.text());

    // Baseline events read to obtain global next seq cursor.
    let base = http_get(
        &mut reader,
        &format!("/api/v1/events?session_id={sid}&limit=50"),
    );
    assert_eq!(base.status, 200, "base body={}", base.text());
    let base_json = json_body_of(&base);
    let cursor = ju64(&base_json, "next_seq");

    // 1) Long poll over keep-alive with wait_ms=200 and no new events: 200 after >=200ms.
    let t0 = Instant::now();
    let r1 = http_get(
        &mut reader,
        &format!("/api/v1/events?session_id={sid}&since_seq={cursor}&wait_ms=200&limit=10"),
    );
    let d1 = t0.elapsed();
    assert_eq!(r1.status, 200, "long poll body={}", r1.text());
    assert!(
        d1 >= Duration::from_millis(200),
        "REST long poll returned early: {d1:?}"
    );
    assert!(d1 < Duration::from_millis(1500));
    let j1 = json_body_of(&r1);
    assert_eq!(ju64(&j1, "count"), 0);
    assert_eq!(ju64(&j1, "next_cursor"), cursor);
    assert!(!jbool(&j1, "has_more"));
    assert_ne!(
        r1.header("connection").map(|v| v.to_ascii_lowercase()),
        Some("close".to_string()),
        "keep-alive connection must stay open after long poll"
    );

    // 2) Second request on the SAME socket (keep-alive reuse) with numeric query wait_ms=100.
    let t1 = Instant::now();
    let r2 = http_get(
        &mut reader,
        &format!("/api/v1/events?session_id={sid}&since_seq={cursor}&wait_ms=100"),
    );
    let d2 = t1.elapsed();
    assert_eq!(r2.status, 200);
    assert!(
        d2 >= Duration::from_millis(100),
        "query wait_ms=100 not honored: {d2:?}"
    );
    assert_eq!(ju64(&json_body_of(&r2), "next_cursor"), cursor);

    // 3) Numeric query "100" parsed to 100ms; out-of-range/negative query strings 400 invalid_argument.
    for bad_q in ["-1", "30001", "abc"] {
        let rb = http_get(
            &mut reader,
            &format!("/api/v1/events?session_id={sid}&wait_ms={bad_q}"),
        );
        assert_eq!(rb.status, 400, "query wait_ms={bad_q} body={}", rb.text());
        assert!(rb.text().contains("invalid_argument"), "{}", rb.text());
    }

    // 4) Connection still healthy for a normal non-waiting request after long polls and 400s.
    let after = http_get(
        &mut reader,
        &format!("/api/v1/events?session_id={sid}&since_seq=1"),
    );
    assert_eq!(after.status, 200);
    assert!(ju64(&json_body_of(&after), "count") >= 2);

    eprintln!(
        "MEASURE rest_longpoll: wait200_ms={:.2} wait100_ms={:.2}",
        d1.as_secs_f64() * 1000.0,
        d2.as_secs_f64() * 1000.0
    );
}

// 12. MCP browser_events passes wait_ms through call_tool_via_pool into pool op.
#[test]
fn mcp_browser_events_forwards_wait_ms_to_pool_op() {
    let pool = HeadlessPool::new();
    let sid = "lp_mcp_wait";
    let created = create_session(&pool, sid);
    let tab_id = ju64(&created, "active_tab_id");
    let cursor = ju64(&read_events(&pool, sid, vec![]), "next_seq");

    // Timeout path: wait_ms=100 honored through MCP argument map.
    let t0 = Instant::now();
    let timed = call_tool_via_pool(
        &pool,
        "browser_events",
        &JsonValue::obj(vec![
            field("session_id", s(sid)),
            field("since_seq", n(cursor)),
            field("wait_ms", n(100)),
            field("limit", n(10)),
        ]),
    );
    let timeout_elapsed = t0.elapsed();
    assert_eq!(
        timed.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "mcp result: {timed}"
    );
    assert!(timeout_elapsed >= Duration::from_millis(100));
    assert!(timeout_elapsed < Duration::from_millis(1000));
    let sc = timed.get("structuredContent").expect("structuredContent");
    assert_eq!(sc.get("count").and_then(JsonValue::as_u64), Some(0));
    assert_eq!(ju64(sc, "next_cursor"), cursor);
    assert!(!jbool(sc, "has_more"));

    // Wake path: pre-existing event returns immediately with cursor/has_more fields.
    push_tab_select_events(&pool, sid, tab_id, 3);
    let woken = call_tool_via_pool(
        &pool,
        "browser_events",
        &JsonValue::obj(vec![
            field("session_id", s(sid)),
            field("since_seq", n(cursor)),
            field("wait_ms", n(1000)),
            field("limit", n(2)),
        ]),
    );
    assert_eq!(
        woken.get("isError").and_then(JsonValue::as_bool),
        Some(false)
    );
    let sc2 = woken.get("structuredContent").expect("structuredContent");
    assert_eq!(sc2.get("count").and_then(JsonValue::as_u64), Some(2));
    assert_eq!(ju64(sc2, "next_cursor"), cursor + 2);
    assert!(jbool(sc2, "has_more"));
}

// 13. Multiple concurrent long polls on one session are all woken by a single notify_all event push.
#[test]
fn multiple_concurrent_long_polls_all_woken_by_notify_all() {
    let pool = Arc::new(HeadlessPool::new());
    let sid = "lp_broadcast";
    let created = create_session(&pool, sid);
    let tab_id = ju64(&created, "active_tab_id");
    let cursor = ju64(&read_events(&pool, sid, vec![]), "next_seq");

    let mut handles = Vec::new();
    let mut receivers = Vec::new();
    for _ in 0..4 {
        let p = Arc::clone(&pool);
        let sid_t = sid.to_string();
        let (tx, rx) = mpsc::channel();
        handles.push(thread::spawn(move || {
            let res = p.execute(
                "events",
                &JsonValue::obj(vec![
                    field("session_id", s(&sid_t)),
                    field("since_seq", n(cursor)),
                    field("wait_ms", n(2000)),
                ]),
            );
            let _ = tx.send(res);
        }));
        receivers.push(rx);
    }
    thread::sleep(Duration::from_millis(120));
    let t_push = Instant::now();
    push_tab_select_events(&pool, sid, tab_id, 1);
    for rx in receivers {
        let res = rx
            .recv_timeout(Duration::from_millis(800))
            .expect("every long poll woken within 800ms")
            .expect("long poll Ok");
        assert!(event_seqs(&res).contains(&cursor));
    }
    let elapsed = t_push.elapsed();
    assert!(elapsed < Duration::from_millis(600));
    for h in handles {
        h.join().expect("join broadcaster waiter");
    }
}

// ---------- Loopback HTTP helpers (aiweb-browserd child process) ----------

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_browserd() -> (ChildGuard, u16) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aiweb-browserd"))
        .args(["--port", "0", "--host", "127.0.0.1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-browserd");
    let stderr = child.stderr.take().expect("stderr piped");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let reader = BufReader::new(stderr);
        let mut sent = false;
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if !sent {
                if let Some(pos) = line.find("http://127.0.0.1:") {
                    let after = &line[pos + "http://127.0.0.1:".len()..];
                    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let Ok(port) = digits.parse::<u16>() {
                        if port > 0 {
                            let _ = tx.send(port);
                            sent = true;
                        }
                    }
                }
            }
        }
    });
    let port = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("browserd listening port line");
    (ChildGuard(child), port)
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback browserd");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .expect("write timeout");
    let _ = stream.set_nodelay(true);
    stream
}

struct ParsedResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl ParsedResponse {
    fn text(&self) -> &str {
        std::str::from_utf8(&self.body).expect("utf8 body")
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn read_response(reader: &mut BufReader<TcpStream>) -> ParsedResponse {
    let mut status_line = String::new();
    let n = reader
        .read_line(&mut status_line)
        .expect("read status line");
    assert!(n > 0, "EOF before HTTP status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad status line: {status_line:?}"));
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).expect("read header line");
        assert!(n > 0, "EOF inside HTTP headers");
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        let (k, v) = trimmed.split_once(':').expect("header colon");
        headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    let content_length: usize = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .map(|(_, v)| v.parse().expect("numeric content-length"))
        .expect("Content-Length header present");
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body).expect("read exact body");
    ParsedResponse {
        status,
        headers,
        body,
    }
}

fn rest_roundtrip(reader: &mut BufReader<TcpStream>, raw_req: &str) -> ParsedResponse {
    let stream = reader.get_mut();
    stream
        .write_all(raw_req.as_bytes())
        .expect("write HTTP request");
    stream.flush().expect("flush HTTP request");
    read_response(reader)
}

fn http_get(reader: &mut BufReader<TcpStream>, path: &str) -> ParsedResponse {
    rest_roundtrip(
        reader,
        &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive\r\n\r\n"),
    )
}

fn http_post_json(reader: &mut BufReader<TcpStream>, path: &str, body: &str) -> ParsedResponse {
    rest_roundtrip(
        reader,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
            body.len()
        ),
    )
}

fn json_body_of(resp: &ParsedResponse) -> JsonValue {
    parse_json(resp.text()).expect("parse response JSON")
}
