//! P17-02 core live DOM form value model state-machine tests.
//!
//! Fixed semantics under test:
//! - `form_fill` replaces live value; `form_type` appends to live value.
//! - HTML `value` attribute is immutable and separate from live value.
//! - Password display surfaces (layout, snapshot, display_form_value) use fixed
//!   `********` mask; `input_value` returns real live value.
//! - No JS events are dispatched (no JS engine exists) and form POST is never run.

use aiweb_core::browser::{BrowserSession, FormValueError, MAX_FORM_VALUE_BYTES, PASSWORD_MASK};
use aiweb_core::html::NodeId;
use aiweb_core::http_client::FetchResponse;
use aiweb_core::layout::PaintItem;
use aiweb_core::url::Url;

fn session_with_html(html: &str) -> BrowserSession {
    let mut s = BrowserSession::new("p17-core-form", 1024.0).expect("session");
    s.load_generated_html("about:form-test", html)
        .expect("load form html");
    s
}

fn by_id(s: &BrowserSession, id: &str) -> NodeId {
    s.doc()
        .find_by_id(id)
        .unwrap_or_else(|| panic!("missing #{id}"))
}

fn interactive_label(s: &BrowserSession, node: NodeId) -> Option<String> {
    s.layout()
        .interactives
        .iter()
        .find(|r| r.node_id == node)
        .map(|r| r.label.clone())
}

#[test]
fn input_initial_value_from_attr_and_fill_preserves_html_attr() {
    let mut s = session_with_html(r#"<input id="t" type="text" value="init text">"#);
    let n = by_id(&s, "t");
    assert_eq!(s.input_value(n).unwrap(), "init text");
    s.form_fill(n, "replaced").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "replaced");
    assert_eq!(
        s.doc().attr(n, "value"),
        Some("init text"),
        "HTML value attribute must stay separate from live value"
    );
    assert_eq!(s.form_fill(n, ""), Ok(()));
    assert_eq!(s.input_value(n).unwrap(), "");
}

#[test]
fn textarea_initial_value_from_text_content_and_append_semantics() {
    let mut s = session_with_html("<textarea id=\"ta\">hello\nworld</textarea>");
    let n = by_id(&s, "ta");
    assert_eq!(s.input_value(n).unwrap(), "hello\nworld");
    s.form_type(n, "!").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "hello\nworld!");
    s.form_type(n, "?").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "hello\nworld!?");
    s.form_fill(n, "reset").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "reset");
}

#[test]
fn type_appends_and_never_overwrites() {
    let mut s = session_with_html(r#"<input id="t" value="abc">"#);
    let n = by_id(&s, "t");
    s.form_type(n, "def").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "abcdef");
    s.form_type(n, "ghi").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "abcdefghi");
}

#[test]
fn password_masked_in_layout_and_snapshot_but_real_in_input_value() {
    let secret = "pw-super-secret-xyz";
    let mut s = session_with_html(&format!(
        r#"<input id="pw" type="password" value="{secret}">"#
    ));
    let n = by_id(&s, "pw");
    assert_eq!(s.input_value(n).unwrap(), secret);
    assert_eq!(s.display_form_value(n).as_deref(), Some(PASSWORD_MASK));
    assert_eq!(interactive_label(&s, n).as_deref(), Some(PASSWORD_MASK));
    for item in &s.layout().paint_items {
        if let PaintItem::Text(run) = item {
            assert!(!run.text.contains(secret), "password leaked in paint text");
        }
    }
    let snap = s.take_snapshot("full").unwrap();
    assert!(snap
        .refs
        .iter()
        .any(|r| r.node_id == n && r.label == PASSWORD_MASK));
    assert!(snap.text_summary.contains(PASSWORD_MASK));
    assert!(!snap.text_summary.contains(secret));

    s.form_fill(n, "another-secret-999").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "another-secret-999");
    assert_eq!(interactive_label(&s, n).as_deref(), Some(PASSWORD_MASK));
    assert_eq!(s.display_form_value(n).as_deref(), Some(PASSWORD_MASK));
}

#[test]
fn password_mask_is_fixed_and_does_not_leak_length() {
    let s1 = session_with_html(r#"<input id="p" type="password" value="a">"#);
    let s2 = session_with_html(
        r#"<input id="p" type="password" value="a-very-long-password-value-0123456789">"#,
    );
    let n1 = by_id(&s1, "p");
    let n2 = by_id(&s2, "p");
    assert_eq!(s1.display_form_value(n1), s2.display_form_value(n2));
    assert_eq!(PASSWORD_MASK, "********");
}

#[test]
fn select_initial_value_selected_then_first_non_disabled_then_text_value() {
    let s = session_with_html(
        r#"
        <select id="s1">
          <option value="a">Alpha</option>
          <option value="b" selected>Beta</option>
        </select>
        <select id="s2">
          <option value="x" disabled>Disabled X</option>
          <option value="y">Enabled Y</option>
        </select>
        <select id="s3">
          <option disabled>Disabled first</option>
          <option>  Plain Text Value  </option>
        </select>
        "#,
    );
    assert_eq!(s.input_value(by_id(&s, "s1")).unwrap(), "b");
    assert_eq!(s.input_value(by_id(&s, "s2")).unwrap(), "y");
    assert_eq!(s.input_value(by_id(&s, "s3")).unwrap(), "Plain Text Value");
}

#[test]
fn select_fill_and_type_validate_option_existence() {
    let mut s = session_with_html(
        r#"<select id="s"><option value="a">A</option><option value="ab">AB</option><option value="b">B</option></select>"#,
    );
    let n = by_id(&s, "s");
    assert_eq!(s.input_value(n).unwrap(), "a");
    s.form_fill(n, "b").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "b");

    let err = s.form_fill(n, "missing-option").unwrap_err();
    assert!(matches!(err, FormValueError::InvalidOption(_)));
    assert_eq!(
        s.input_value(n).unwrap(),
        "b",
        "failed select fill must not mutate"
    );

    // type appends to current value, then validates the resulting option exists.
    s.form_fill(n, "a").unwrap();
    s.form_type(n, "b").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "ab");
    let err = s.form_type(n, "z").unwrap_err();
    assert!(matches!(err, FormValueError::InvalidOption(_)));
    assert_eq!(s.input_value(n).unwrap(), "ab");
}

#[test]
fn file_input_rejected_for_both_fill_and_type() {
    let mut s = session_with_html(r#"<input id="f" type="file" value="C:\fake\a.txt">"#);
    let n = by_id(&s, "f");
    let e1 = s.form_fill(n, "payload.txt").unwrap_err();
    let e2 = s.form_type(n, "more").unwrap_err();
    assert!(matches!(e1, FormValueError::InvalidElement(_)), "{e1}");
    assert!(matches!(e2, FormValueError::InvalidElement(_)), "{e2}");
    assert!(e1.to_string().contains("file"), "{e1}");
}

#[test]
fn checkbox_radio_and_button_inputs_rejected() {
    let mut s = session_with_html(
        r#"<input id="c" type="checkbox" value="on"><input id="r" type="radio"><input id="b" type="submit" value="Go">"#,
    );
    for id in ["c", "r", "b"] {
        let n = by_id(&s, id);
        assert!(matches!(
            s.form_fill(n, "x"),
            Err(FormValueError::InvalidElement(_))
        ));
        assert!(matches!(
            s.form_type(n, "x"),
            Err(FormValueError::InvalidElement(_))
        ));
    }
}

#[test]
fn non_form_elements_and_out_of_bounds_nodes_rejected() {
    let mut s = session_with_html(
        r#"<div id="d">div</div><button id="btn">B</button><a id="a" href="about:home">L</a>"#,
    );
    for id in ["d", "btn", "a"] {
        let n = by_id(&s, id);
        assert!(matches!(
            s.form_fill(n, "x"),
            Err(FormValueError::InvalidElement(_))
        ));
        assert!(s.input_value(n).is_err());
        assert_eq!(s.display_form_value(n), None);
    }
    assert_eq!(
        s.form_fill(999_999, "x").unwrap_err(),
        FormValueError::NoSuchElement
    );
    assert_eq!(
        s.input_value(usize::MAX).unwrap_err(),
        FormValueError::NoSuchElement
    );
}

#[test]
fn value_size_boundary_65536_bytes_allowed_65537_rejected_ascii_and_utf8() {
    let mut s = session_with_html(r#"<input id="t">"#);
    let n = by_id(&s, "t");
    assert_eq!(MAX_FORM_VALUE_BYTES, 65536);

    let exact = "a".repeat(65_536);
    s.form_fill(n, &exact).unwrap();
    assert_eq!(s.input_value(n).unwrap().len(), 65_536);

    let over = "a".repeat(65_537);
    let err = s.form_fill(n, &over).unwrap_err();
    assert_eq!(err, FormValueError::ValueTooLarge { len: 65_537 });
    assert_eq!(
        s.input_value(n).unwrap().len(),
        65_536,
        "overlimit fill must leave old value"
    );

    // Multibyte UTF-8 measured in bytes, not chars.
    let multi_exact = format!("{}a", "中".repeat(21_845)); // 21845*3 + 1 = 65536
    assert_eq!(multi_exact.len(), 65_536);
    s.form_fill(n, &multi_exact).unwrap();
    let multi_over = format!("{}ab", "中".repeat(21_845)); // 65537
    assert!(s.form_fill(n, &multi_over).is_err());
    assert_eq!(s.input_value(n).unwrap(), multi_exact);

    // Append boundary: 65536 + 1 byte rejected atomically, +0 allowed.
    assert!(s.form_type(n, "x").is_err());
    assert_eq!(s.input_value(n).unwrap(), multi_exact);
    s.form_type(n, "").unwrap();
}

#[test]
fn successful_navigation_resets_live_values_and_failed_navigation_keeps_old() {
    let fetcher = |u: &Url| -> Result<FetchResponse, String> {
        match u.path.as_str() {
            "/one" => Ok(FetchResponse {
                final_url: u.to_url_string(),
                status: 200,
                reason: "OK".into(),
                headers: vec![],
                body: br#"<input id="q" value="init-one">"#.to_vec(),
            }),
            "/two" => Ok(FetchResponse {
                final_url: u.to_url_string(),
                status: 200,
                reason: "OK".into(),
                headers: vec![],
                body: br#"<input id="q" value="init-two">"#.to_vec(),
            }),
            _ => Err("simulated_fetch_failure".to_string()),
        }
    };
    let mut s = BrowserSession::with_fetcher(
        "p17-nav-live",
        1024.0,
        Box::new(fetcher),
        "http://127.0.0.1:9/one",
    )
    .unwrap();
    let n1 = by_id(&s, "q");
    s.form_fill(n1, "typed-on-one").unwrap();

    let err = s.navigate("http://127.0.0.1:9/fail").unwrap_err();
    assert!(err.contains("simulated_fetch_failure"));
    assert!(s.current_url().ends_with("/one"));
    assert_eq!(
        s.input_value(n1).unwrap(),
        "typed-on-one",
        "failed nav must preserve old live values"
    );

    s.navigate("http://127.0.0.1:9/two").unwrap();
    let n2 = by_id(&s, "q");
    assert_eq!(
        s.input_value(n2).unwrap(),
        "init-two",
        "successful nav resets live values to new DOM initial"
    );

    s.go_back().unwrap();
    let n_back = by_id(&s, "q");
    assert_eq!(s.input_value(n_back).unwrap(), "init-one");
}

#[test]
fn agent_fill_and_agent_type_enforce_epoch_and_handoff_fencing() {
    let mut s = session_with_html(r#"<input id="t" value="v0">"#);
    let n = by_id(&s, "t");
    let e1 = s.epoch();
    s.agent_fill(e1, n, "v1").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "v1");

    // Human takeover: agent fenced even with current epoch.
    s.hand_off("manual review").unwrap();
    assert!(matches!(
        s.agent_fill(s.epoch(), n, "blocked"),
        Err(FormValueError::ControlConflict(_))
    ));
    assert!(matches!(
        s.agent_type(s.epoch(), n, "blocked"),
        Err(FormValueError::ControlConflict(_))
    ));
    assert_eq!(s.input_value(n).unwrap(), "v1");

    // Release back to agent bumps epoch: old e1 is permanently stale.
    let e3 = s.user_release().unwrap();
    assert_ne!(e1, e3);
    assert!(matches!(
        s.agent_fill(e1, n, "stale-epoch"),
        Err(FormValueError::ControlConflict(_))
    ));
    assert!(matches!(
        s.agent_type(e1, n, "stale-epoch"),
        Err(FormValueError::ControlConflict(_))
    ));
    assert_eq!(s.input_value(n).unwrap(), "v1");
    s.agent_type(e3, n, "+ok").unwrap();
    assert_eq!(s.input_value(n).unwrap(), "v1+ok");
}

#[test]
fn layout_interactive_label_and_paint_runs_track_live_values() {
    let mut s =
        session_with_html(r#"<input id="t" value="before"><textarea id="ta">old area</textarea>"#);
    let t = by_id(&s, "t");
    let ta = by_id(&s, "ta");
    s.form_fill(t, "live input text").unwrap();
    s.form_fill(ta, "live textarea text").unwrap();
    assert_eq!(interactive_label(&s, t).as_deref(), Some("live input text"));
    assert_eq!(
        interactive_label(&s, ta).as_deref(),
        Some("live textarea text")
    );

    let texts: Vec<&str> = s
        .layout()
        .paint_items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Text(run) => Some(run.text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("live input text")),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("live textarea text")),
        "{texts:?}"
    );

    // Relayout via resize/zoom must keep live values and masks.
    s.set_viewport_size(800.0, 600.0);
    s.set_zoom(1.25);
    assert_eq!(interactive_label(&s, t).as_deref(), Some("live input text"));
    assert_eq!(s.input_value(t).unwrap(), "live input text");
}

#[test]
fn failed_operations_leave_live_value_and_layout_unchanged() {
    let mut s = session_with_html(r#"<input id="t" value="stable">"#);
    let n = by_id(&s, "t");
    let before_label = interactive_label(&s, n);
    assert!(s.form_fill(n, &"x".repeat(65_537)).is_err());
    assert!(s.form_fill(n, "ok").is_ok());
    assert_eq!(s.input_value(n).unwrap(), "ok");
    assert_eq!(interactive_label(&s, n).as_deref(), Some("ok"));
    assert_ne!(before_label.as_deref(), Some("ok"));
}

#[test]
fn find_in_page_matches_live_text_but_never_password_secret() {
    let mut s =
        session_with_html(r#"<input id="t"><input id="p" type="password" value="findme-secret">"#);
    let t = by_id(&s, "t");
    s.form_fill(t, "FindNeedle Live Token").unwrap();
    assert!(!s.find_in_page("findneedle live").is_empty());
    assert!(s.find_in_page("findme-secret").is_empty());
}

#[test]
fn reload_resets_live_values_from_html_attribute() {
    let fetcher = |u: &Url| -> Result<FetchResponse, String> {
        Ok(FetchResponse {
            final_url: u.to_url_string(),
            status: 200,
            reason: "OK".into(),
            headers: vec![],
            body: br#"<input id="q" value="default-val">"#.to_vec(),
        })
    };
    let mut s = BrowserSession::with_fetcher(
        "p17-reload-live",
        1024.0,
        Box::new(fetcher),
        "http://127.0.0.1:9/page",
    )
    .unwrap();
    let n = by_id(&s, "q");
    s.form_fill(n, "edited").unwrap();
    s.reload().unwrap();
    let n2 = by_id(&s, "q");
    assert_eq!(s.input_value(n2).unwrap(), "default-val");
}
