//! Integration tests for the extracted `ui_sections` pure builders and scope rules.

use aiweb_console::ui;
use aiweb_console::ui_sections::{compose_html, panels, stage, theme};

#[test]
fn p18_page_html_composes_extracted_sections_in_order() {
    let page = ui::page_html();
    let stage_markup = stage::stage_markup();
    let expected = compose_html(&[
        "<!doctype html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>AIWEB fixture console</title>\n",
        theme::theme_css(),
        stage_markup.as_str(),
        panels::control_panels_markup(),
    ]);
    assert!(expected.starts_with("<!doctype html>"));
    assert!(page.starts_with(&expected));
    assert!(page.starts_with("<!doctype html>\n<html lang=\"zh-CN\">"));
    assert!(page.ends_with("</script>\n</body>\n</html>"));

    let markers = [
        "<style>",
        "</style>",
        "id=\"ego-3d-panel\"",
        "id=\"ego-semantics-panel\"",
        "id=\"scenario-panel\"",
        "id=\"batch-panel\"",
        "id=\"contract-panel\"",
        "id=\"diagnostics-panel\"",
        "<script>",
        "</script>",
        "</html>",
    ];
    let mut last_pos = 0;
    for marker in markers {
        let rel = page[last_pos..]
            .find(marker)
            .unwrap_or_else(|| panic!("missing ordered marker {marker}"));
        let pos = last_pos + rel;
        if marker != "</html>" {
            assert_eq!(
                page[pos..].matches(marker).count(),
                1,
                "marker must appear once: {marker}"
            );
        }
        last_pos = pos + marker.len();
    }

    // Extracted fragments are byte-for-byte substrings of the rendered page.
    assert!(page.contains(theme::theme_css()));
    assert!(page.contains(stage_markup.as_str()));
    assert!(page.contains(panels::control_panels_markup()));
}

#[test]
fn p18_compose_html_preserves_arbitrary_parts_and_empty_input() {
    assert_eq!(compose_html(&[]), "");
    assert_eq!(compose_html(&["", "a", "\n", "b"]), "a\nb");
    let left = "x".repeat(10_000);
    assert_eq!(compose_html(&[&left, "tail"]).len(), 10_004);
}

#[test]
fn p18_snapshot_scope_whitelist_accepts_only_three_canonical_scopes() {
    for valid in stage::SNAPSHOT_SCOPES {
        assert!(
            stage::is_valid_snapshot_scope(valid),
            "expected valid {valid}"
        );
    }
    assert_eq!(stage::SNAPSHOT_SCOPES, ["viewport", "full", "iframe"]);
    for invalid in [
        "",
        "space",
        "session",
        "workspace",
        "Viewport",
        " viewport",
        "viewport ",
        "viewport\n",
        "viewport\"><script>",
    ] {
        assert!(
            !stage::is_valid_snapshot_scope(invalid),
            "must reject non-canonical scope {invalid:?}"
        );
    }
}

#[test]
fn p18_normalize_snapshot_scope_trims_or_falls_back_to_default() {
    assert_eq!(stage::DEFAULT_SNAPSHOT_SCOPE, "viewport");
    assert_eq!(stage::normalize_snapshot_scope("viewport"), "viewport");
    assert_eq!(stage::normalize_snapshot_scope("  full\n"), "full");
    assert_eq!(stage::normalize_snapshot_scope("\tiframe\t"), "iframe");
    for fallback in ["", "   ", "space", "FULL", "viewport extra"] {
        assert_eq!(
            stage::normalize_snapshot_scope(fallback),
            stage::DEFAULT_SNAPSHOT_SCOPE
        );
    }
}

#[test]
fn p18_render_snapshot_scope_options_enforces_non_empty_whitelist() {
    assert_eq!(stage::render_snapshot_scope_options(&[]), None);
    assert_eq!(stage::render_snapshot_scope_options(&["space"]), None);
    assert_eq!(
        stage::render_snapshot_scope_options(&["viewport", "invalid"]),
        None
    );
    assert_eq!(
        stage::render_snapshot_scope_options(&[" viewport"]),
        None,
        "non-canonical padded entry must not be interpolated"
    );

    let one = stage::render_snapshot_scope_options(&["full"]).expect("one valid scope");
    assert_eq!(one, "            <option value=\"full\">full</option>");

    let reversed =
        stage::render_snapshot_scope_options(&["iframe", "viewport"]).expect("reordered valid");
    assert_eq!(
        reversed,
        "            <option value=\"iframe\">iframe</option>\n            <option value=\"viewport\">viewport</option>"
    );

    let all =
        stage::render_snapshot_scope_options(&stage::SNAPSHOT_SCOPES).expect("default scopes");
    let select = format!("<select id=\"ego-snapshot-scope\">\n{all}\n          </select>");
    assert!(ui::page_html().contains(&select));
    assert_eq!(select.matches("<option ").count(), 3);
}
