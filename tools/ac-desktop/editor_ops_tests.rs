//! Standalone rustc --test target. Link the same Release auto_ui_runtime
//! (autodown + code-editor) and serde_json libraries as the generated app.
#[path = "../../crates/auto-ui-compiler/src/ui_gen/editor_ops.rs"]
mod editor_ops;
#[path = "../../crates/auto-ui-compiler/src/ui_gen/editor_bridge.rs"]
mod ops;
use auto_ui_runtime::ui::code_editor as ce;
use serde_json::json;

const DOC: &str = "中🙂x\n汉X";
fn setup(k: &str) {
    ce::ensure_font_system_call();
    let _ = ce::code_editor(&ce::storage_key(k), &ce::CodeEditorConfig::default());
    assert!(ce::code_editor_set_text(k, DOC));
    assert_eq!(ce::code_editor_text(k).unwrap(), DOC);
}
fn status(k: &str) -> serde_json::Value {
    ops::parse_json(&ce::search_ops::execute(k, r#"{"action":"status"}"#))
}

#[test]
fn selection() {
    let k = "test-view";
    setup(k);
    assert!(ops::focus(k));
    assert!(ops::reveal_range(k, 1, 2, true));
    let view = ops::parse_json(&ops::get_selection(k));

    assert_eq!(view["from"], 1);
    assert_eq!(view["to"], 2);
    let snapshot = r#"{"anchor":2,"head":1,"scrollTop":0}"#;
    assert_eq!(
        ops::parse_json(&ops::view_restore(k, snapshot, 0))["status"],
        "applied"
    );
    let back = ops::parse_json(&ops::view_snapshot(k));
    assert_eq!(back["anchor"], 2);
    assert_eq!(back["head"], 1);
    assert_eq!(
        ops::parse_json(&ops::view_restore(k, snapshot, 9001))["status"],
        "stale"
    );
    assert!(ops::reveal_range(k, 4, 4, true));
    let view = ops::parse_json(&ops::get_selection(k));

    assert_eq!(view["from"], 4);
    assert_eq!(view["to"], 4);
    assert!(!ops::reveal_range(k, 4, -1, true));
    assert!(!ops::reveal_range(k, 4, 44, true));
    assert!(!ops::reveal_range(k, 0, i64::MAX, true));
}
#[test]
fn highlights() {
    let k = "test-highlight";
    setup(k);
    let hits = r#"[{"from":0,"to":1},{"from":1,"to":2}]"#;
    assert!(ops::set_find_highlights(k, hits, 1));

    assert_eq!(status(k)["count"], 2);
    assert_eq!(status(k)["index"], 2);
    assert!(!ops::set_find_highlights(k, hits, 2));
    assert!(!ops::set_find_highlights(
        k,
        r#"[{"from":0,"to":3},{"from":1,"to":2}]"#,
        0
    ));
    let rev = ce::code_editor_with(k, |e| e.revision()).unwrap();
    for (revision, end) in [(rev, 2), (rev + 1, 3)] {
        let bad = json!({"action":"set_ranges","revision":revision,"active":0,"ranges":[{"start":0,"end":end}]});
        assert_eq!(
            ops::parse_json(&ce::search_ops::execute(k, &bad.to_string()))["status"],
            "rejected"
        );
    }
    assert_eq!(status(k)["count"], 2);
    assert!(ops::set_find_highlights(k, "[]", -1));
    assert_eq!(status(k)["count"], 0);
}
#[test]
fn replace_and_undo() {
    let k = "test-edit";
    setup(k);
    assert!(ops::replace_batch(
        k,
        r#"[{"from":4,"to":5,"insert":"次"},{"from":0,"to":1,"insert":"first"}]"#
    ));
    assert_eq!(ce::code_editor_text(k).unwrap(), "first🙂x\n次X");
    assert!(ce::code_editor_undo(k));
    assert_eq!(ce::code_editor_text(k).unwrap(), DOC);
    assert!(ops::replace_range(k, 1, 2, "🌞"));
    assert_eq!(ce::code_editor_text(k).unwrap(), "中🌞x\n汉X");
    assert!(ce::code_editor_undo(k));
    assert!(!ops::replace_batch(
        k,
        r#"[{"from":1,"to":5,"insert":"A"},{"from":0,"to":2,"insert":"B"}]"#
    ));
    assert!(!ops::replace_batch(k, "{"));
    assert!(!ops::replace_batch(k, "[]"));
    assert!(!ops::replace_range(k, -1, 2, "A"));
    assert!(!ops::replace_range(k, 4, 3, "A"));
    assert_eq!(ce::code_editor_text(k).unwrap(), DOC);
    ce::code_editor_dispose(k);
    assert!(!ops::focus(k));
    assert!(!ops::replace_range(k, 0, 1, "A"));
}
use auto_ui_runtime::ui::autodown_editor::core as ad;
use ce::{EditorKey as K, EditorModifiers as Mod};
#[derive(Default)]
struct MockClip(String);
impl ce::EditorClipboard for MockClip {
    fn read(&mut self) -> Option<String> {
        Some("bad insert".to_owned())
    }
    fn write(&mut self, txt: &str) {
        self.0 = txt.into();
    }
}
#[test]
fn read_mode() {
    ce::ensure_font_system_call();
    ad::begin_read_frame();
    let k = ad::read_view_key("doc#1");
    let active = ad::autodown_editor(&k);
    assert!(active.sync_external("中🙂\n\n乙ABC", true));
    let previous = active.emit_document();
    assert!(ad::read_mode_select_all());
    assert_eq!(ad::read_mode_selection().as_deref(), Some("中🙂\n\n乙ABC"));
    assert!(active.focus_text_range(0, 0, 3));
    assert_eq!(ad::read_mode_selection().as_deref(), Some("中"));
    let mut clip = MockClip::default();
    let key = |key: K, ctrl: bool| ad::DocInput::KeyPressed {
        key,
        text: Some("bad".into()),
        modifiers: Mod {
            control: ctrl,
            ..Mod::none()
        },
    };
    let input =
        |evt, cb: &mut MockClip| ce::with_font_system(|fs| active.handle_input(fs, evt, cb));
    assert!(input(key(K::Char('c'), true), &mut clip).captured);
    assert_eq!(clip.0, "中");
    assert!(input(key(K::Char('a'), true), &mut clip).captured);
    assert!(input(key(K::Char('c'), true), &mut clip).captured);
    assert_eq!(clip.0, "中🙂\n\n乙ABC");
    for evt in [
        ad::DocInput::ImeCommit("坏".into()),
        ad::DocInput::ImePreedit("bad".into()),
        key(K::Char('x'), true),
        key(K::Char('v'), true),
        key(K::Char('z'), true),
        key(K::Char('Z'), false),
        key(K::Enter, false),
        key(K::Backspace, false),
        key(K::Delete, false),
    ] {
        assert!(!input(evt, &mut clip).text_changed);
    }
    assert_eq!(active.emit_document(), previous);
    let alt = ad::read_view_key("doc#2");
    let second = ad::autodown_editor(&alt);
    assert!(second.sync_external("另一页", true));
    ce::with_font_system(|fs| {
        second.handle_input(
            fs,
            ad::DocInput::MousePressed {
                x: 4.0,
                y: 7.0,
                button: ce::EditorButton::Left,
            },
            &mut clip,
        );
    });
    assert!(ad::read_mode_select_all());
    assert_eq!(ad::read_mode_selection().as_deref(), Some("另一页"));
    ad::begin_read_frame();
    ad::read_view_key("doc#1");
    assert_eq!(ad::read_mode_selection().as_deref(), Some("中🙂\n\n乙ABC"));
    ad::begin_read_frame();
    assert!(!ad::read_mode_select_all());
    assert!(ad::read_mode_selection().is_none());
}
#[test]
fn native_view_callback() {
    use auto_ui_runtime::ui::view::{LinkCallback, View, WikiLinkMetrics};
    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Follow(String, String),
    }
    let panel = View::AutodownEditor {
        key: ad::read_view_key("reader"),
        value: "[[中#标]]".into(),
        is_final: true,
        on_change: None,
        on_focus: None,
        on_link: Some(LinkCallback::new(|m| Msg::Follow(m.target, m.anchor))),
        placeholder: None,
        style: None,
    };
    let View::AutodownEditor {
        on_link: Some(link),
        ..
    } = &panel
    else {
        unreachable!()
    };
    assert_eq!(
        link.call(WikiLinkMetrics {
            target: "中".into(),
            anchor: "标".into()
        }),
        Msg::Follow("中".into(), "标".into())
    );
    let _ = View::col()
        .style(&("w-full".to_string()))
        .child(panel)
        .build();
}
#[test]
fn real_read_scroller_and_stale_frames() {
    use auto_ui_runtime::ui::iced::IntoIcedElement;
    use auto_ui_runtime::ui::view::View;
    let body = "第一段。\n\n第二段。\n\n## 最后的标题";
    ce::ensure_font_system_call();
    ad::begin_read_frame();
    let raw = "read:test#7";
    let k = ad::read_view_key(raw);
    let active = ad::autodown_editor(&k);
    let page = View::<()>::AutodownEditor {
        key: k,
        value: body.into(),
        is_final: true,
        on_change: None,
        on_focus: None,
        on_link: None,
        placeholder: None,
        style: None,
    };
    let col = View::col()
        .style("flex-1 min-h-0 w-full overflow-y-auto px-8 py-6")
        .child(View::col().style("w-full").child(page).build())
        .build()
        .with_overflow_scroll();
    assert!(!ad::queue_read_scroll(raw, body, 2));
    let _real_scrollable = col.into_iced();
    assert!(!ad::queue_read_scroll(raw, body, 2));
    ce::with_font_system(|fs| {
        active.render_frame(
            fs,
            560.0,
            ce::Rgba {
                r: 0.,
                g: 0.,
                b: 0.,
                a: 1.,
            },
            None,
        )
    });
    assert_eq!(active.block_rects().len(), 3);
    assert!(!ad::queue_read_scroll(raw, body, 3));
    assert!(!ad::queue_read_scroll(raw, "stale", 2));
    assert!(!ad::queue_read_scroll("read:test#8", body, 2));
    assert_eq!(active.anchor_block(), -1);
    assert!(ad::queue_read_scroll(raw, body, 2));
    assert!(active.block_rects()[2].y > 0.);
    assert_eq!(active.anchor_block(), 2);
    assert!(active.sync_external("不同的视图", true));
    assert_eq!(active.anchor_block(), -1);
    assert!(!ad::queue_read_scroll(raw, "不同的视图", 0));
    ad::begin_read_frame();
    assert!(!ad::queue_read_scroll(raw, body, 2));
}
