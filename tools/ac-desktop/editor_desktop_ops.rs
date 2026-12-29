// Native Edit services for ac.host.table/10, in service order (66..103).
// This module shares the rendered widgets' registry. AC and Rust handlers
// therefore observe the same cursor, undo state, managed documents and APE.
use auto_ui_runtime::ui::{code_editor as ce, frame_bench, scroll};

fn pos(value: i32) -> usize {
    value.max(0) as usize
}

pub(super) fn editor_edit(key: &str, start: i32, end: i32, text: &str) -> bool {
    ce::code_editor_edit(key, pos(start), pos(end), text)
}

pub(super) fn editor_delta(key: &str) -> String {
    // The host frame catches a missing editor as a failed call. An empty
    // queue on a registered editor instead yields a JSON revision envelope.
    ce::code_editor_delta(key)
        .unwrap_or_else(|| panic!("code_editor_delta: no editor registered for key {key:?}"))
}

pub(super) fn editor_load_file(key: &str, path: &str) -> i32 {
    ce::code_editor_load_file(key, path)
        .and_then(|n| i32::try_from(n).ok())
        .unwrap_or(-1)
}

pub(super) fn editor_set_cursor(key: &str, line: i32, col: i32) -> bool {
    ce::code_editor_set_cursor(key, pos(line), pos(col))
}

pub(super) fn diff_snapshots(left: &str, right: &str) -> String {
    ce::diff::envelope::diff_snapshots_envelope(left, right)
}

pub(super) fn editor_ape_outline(key: &str) -> String {
    ce::code_editor_ape_outline(key).unwrap_or_else(|| "[]".to_owned())
}

pub(super) fn editor_ape_state() -> String {
    ce::code_editor_ape_state()
}

pub(super) fn editor_ape_action(action: &str) -> String {
    ce::code_editor_ape_action(action)
}

pub(super) fn editor_ape_diff_catalog() -> String {
    ce::code_editor_ape_diff_catalog()
}

pub(super) fn editor_ape_diff(
    left: &str,
    right: &str,
    context: i32,
    provider: &str,
    filter: &str,
    hide_unimportant: bool,
) -> String {
    ce::code_editor_ape_diff(
        left,
        right,
        pos(context),
        provider,
        filter,
        hide_unimportant,
    )
}

pub(super) fn editor_ape_tab_open(plugin: &str, tab_type: &str, init: &str) -> String {
    ce::code_editor_ape_tab_open(plugin, tab_type, init)
}

pub(super) fn editor_ape_tab_event(tab: &str, action: &str, payload: &str) -> String {
    ce::code_editor_ape_tab_event(tab, action, payload)
}

pub(super) fn editor_ape_tab_close(tab: &str) -> String {
    ce::code_editor_ape_tab_close(tab)
}

pub(super) fn editor_ape_tab_view(tab: &str) -> String {
    ce::code_editor_ape_tab_view(tab)
}

pub(super) fn editor_ape_task_catalog() -> String {
    ce::code_editor_ape_task_catalog()
}

pub(super) fn editor_ape_task_run(plugin: &str, task: &str, args: &str, workspace: &str) -> String {
    ce::code_editor_ape_task_run(plugin, task, args, workspace)
}

pub(super) fn editor_ape_task_poll(run: &str, since: i32) -> String {
    ce::code_editor_ape_task_poll(run, since.max(0) as u64)
}

pub(super) fn editor_ape_task_cancel(run: &str) -> String {
    ce::code_editor_ape_task_cancel(run)
}

pub(super) fn editor_ape_syntax_viewport(key: &str, start: i32, end: i32, state: &str) -> String {
    ce::code_editor_ape_syntax_viewport(key, pos(start), pos(end), state)
}

pub(super) fn editor_ape_folding(key: &str, start: i32, end: i32) -> String {
    ce::code_editor_ape_folding(key, pos(start), pos(end))
}

pub(super) fn editor_ape_decorations(key: &str, start: i32, end: i32) -> String {
    ce::code_editor_ape_decorations(key, pos(start), pos(end))
}

pub(super) fn editor_ape_lsp_symbols(key: &str, path: &str) -> String {
    ce::code_editor_ape_lsp_symbols(key, path)
}

pub(super) fn editor_ape_lsp_navigate(
    key: &str,
    path: &str,
    mode: &str,
    line: i32,
    col: i32,
) -> String {
    ce::code_editor_ape_lsp_navigate(key, path, mode, pos(line), pos(col))
}

pub(super) fn editor_ape_lsp_format(key: &str, path: &str, size: i32, spaces: bool) -> String {
    ce::code_editor_ape_lsp_format(key, path, size.max(1) as u32, spaces)
}

pub(super) fn editor_ape_doc_event(key: &str, kind: &str, path: &str) -> String {
    ce::code_editor_ape_doc_event(key, kind, path)
}

pub(super) fn scroll_to(handle: &str, axis: &str, offset: f32) -> bool {
    scroll::enqueue_intent(
        handle,
        scroll::ScrollIntent::ScrollTo {
            axis: if axis == "x" {
                scroll::Axis::X
            } else {
                scroll::Axis::Y
            },
            offset: f64::from(offset),
            source: scroll::ScrollSource::Programmatic,
        },
    );
    true
}

pub(super) fn shell_add_recent(path: &str) -> bool {
    auto_host_runtime::host_runtime::shell_shims::shell_add_recent(path)
}

pub(super) fn frame_begin_ms() -> i64 {
    frame_bench::frame_begin_ms()
}

pub(super) fn frame_present_ms() -> i64 {
    frame_bench::frame_present_ms()
}

pub(super) fn editor_document_open(key: &str, meta: &str) -> bool {
    ce::m5_ops::document_open(key, meta)
}

pub(super) fn editor_document_close(key: &str) -> bool {
    ce::m5_ops::document_close(key)
}

pub(super) fn editor_document_load(key: &str, request: &str) -> String {
    ce::m5_ops::document_load(key, request)
}

pub(super) fn editor_document_save(key: &str, request: &str) -> String {
    ce::m5_ops::document_save(key, request)
}

pub(super) fn editor_document_state(key: &str) -> String {
    ce::m5_ops::document_state(key)
}

pub(super) fn editor_disk_stamp(path: &str) -> String {
    ce::m5_ops::disk_stamp(path)
}

pub(super) fn editor_apply_edits(key: &str, request: &str) -> String {
    ce::m5_ops::apply_edits(key, request)
}

pub(super) fn editor_draft(key: &str, request: &str) -> String {
    ce::m5_ops::draft(key, request)
}

pub(super) fn editor_search(key: &str, request: &str) -> String {
    ce::search_ops::execute(key, request)
}
