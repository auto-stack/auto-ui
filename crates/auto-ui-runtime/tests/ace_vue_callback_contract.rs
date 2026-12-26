#![cfg(feature = "ace-bridge")]

use auto_ui_runtime::ui::ace_vue_script::generate_sfcs_with_lane_product;

const CALLBACK_PANEL_SRC: &str = r#"
type FpScheduleTaskRow {
    id int
    title str
    is_done bool
}

widget FpScheduleTasksPanel (date_label: str, draft_title: str, tasks: []FpScheduleTaskRow, on_draft_edit: msg, on_create: msg, on_toggle_done: msg, on_reschedule_next_day: msg, on_retry: msg) {
    msg { DraftEdit(str), Create, ToggleDone(int), RescheduleNextDay(int), Retry }

    model {
        var last_draft str = ""
    }

    view {
        col {
            text .date_label
            input { value: .draft_title, oninput: .DraftEdit, onenter: .Create }
            button { onclick: .Create text "添加" }
            button { onclick: .Retry text "重试" }
            for tk in .tasks {
                row {
                    key: tk.id
                    button { onclick: .RescheduleNextDay(tk.id) text "+1天" }
                    button { onclick: .ToggleDone(tk.id) text "完成" }
                }
            }
        }
    }

    on {
        .DraftEdit(v) -> {
            .last_draft = v
        }
        .Create -> { }
        .ToggleDone(id) -> { }
        .RescheduleNextDay(id) -> { }
        .Retry -> { }
    }
}
"#;

#[test]
fn carries_call_clean_callback_contract_handlers_and_preserves_emits() {
    let multi = generate_sfcs_with_lane_product(
        CALLBACK_PANEL_SRC,
        "fp_schedule_tasks_panel.at",
        "../a2x_rt.mjs",
        "../a2x_rt.mjs",
    )
    .expect("callback-contract panel should generate cleanly");
    assert_eq!(multi.widgets.len(), 1);
    let w = &multi.widgets[0];
    assert!(
        w.absent.is_empty(),
        "expected no absent handlers, got {:?} (carried={:?})",
        w.absent,
        w.carried
    );
    for expected in [
        ".DraftEdit",
        ".Create",
        ".ToggleDone",
        ".RescheduleNextDay",
        ".Retry",
    ] {
        assert!(
            w.carried.iter().any(|c| c == expected)
                || w.bodies.iter().any(|b| b.pattern == expected),
            "expected {expected} to be carried or derived; carried={:?}, bodies={:?}",
            w.carried,
            w.bodies.iter().map(|b| &b.pattern).collect::<Vec<_>>()
        );
    }
    assert!(w.sfc.contains("emit('Create')"), "missing emit('Create'):\n{}", w.sfc);
    assert!(
        w.sfc.contains("emit('DraftEdit', v)"),
        "missing emit('DraftEdit', v):\n{}",
        w.sfc
    );
    assert!(
        w.sfc.contains("emit('ToggleDone', id)"),
        "missing emit('ToggleDone', id):\n{}",
        w.sfc
    );
    assert!(
        w.sfc.contains("emit('RescheduleNextDay', id)"),
        "missing emit('RescheduleNextDay', id):\n{}",
        w.sfc
    );
    assert!(w.sfc.contains("emit('Retry')"), "missing emit('Retry'):\n{}", w.sfc);
}

#[test]
fn keeps_foreign_call_in_callback_contract_handler_absent() {
    let src = CALLBACK_PANEL_SRC.replace(".Create -> { }", ".Create -> { bogus_fn() }");
    let multi = generate_sfcs_with_lane_product(
        &src,
        "fp_schedule_tasks_panel.at",
        "../a2x_rt.mjs",
        "../a2x_rt.mjs",
    )
    .expect("foreign call should produce absent, not panic");
    let w = &multi.widgets[0];
    assert!(
        w.absent.iter().any(|a| a == ".Create"),
        "foreign call handler .Create must remain absent; absent={:?}, carried={:?}",
        w.absent,
        w.carried
    );
}

#[test]
fn keeps_unmatched_empty_handler_without_callback_prop_absent() {
    let src = r#"
widget PlainPanel (title: str, on_save: msg) {
    msg { Save, Unmatched }

    model {
        var count int = 0
    }

    view {
        text .title
    }

    on {
        .Save -> { }
        .Unmatched -> { }
    }
}
"#;
    let multi = generate_sfcs_with_lane_product(
        src,
        "plain_panel.at",
        "../a2x_rt.mjs",
        "../a2x_rt.mjs",
    )
    .expect("plain panel should generate");
    let w = &multi.widgets[0];
    assert!(
        w.absent.iter().any(|a| a == ".Unmatched"),
        "handler .Unmatched with no on_unmatched: msg prop must remain absent; absent={:?}, carried={:?}",
        w.absent,
        w.carried
    );
    assert!(
        !w.absent.iter().any(|a| a == ".Save"),
        "handler .Save with on_save: msg prop should be carried; absent={:?}, carried={:?}",
        w.absent,
        w.carried
    );
}
