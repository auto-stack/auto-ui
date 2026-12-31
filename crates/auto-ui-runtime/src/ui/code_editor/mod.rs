// Plan 413: cross-platform code editor widget (cosmic-text ViEditor engine,
// iced backend). Layering (§3.1):
//
//   core/   ① state machine + rendering contract — no iced imports
//   draw.rs ② EditorDrawList — backend-neutral data types
//   theme.rs② CodeEditorTheme — semantic-color synthesis
//   iced/   ③ adapter — the only iced dependency point
//
// License: MIT. Architecture inspired by cosmic-edit (GPL-3.0, System76);
// original implementation.

pub mod core;
pub mod diff;
pub mod draw;
pub mod theme;

pub mod iced;

pub use core::{
    code_editor, code_editor_ape_action, code_editor_ape_diff, code_editor_ape_diff_catalog,
    code_editor_ape_outline, code_editor_ape_state, code_editor_ape_tab_close,
    code_editor_ape_tab_event, code_editor_ape_tab_open, code_editor_ape_tab_view,
    code_editor_ape_task_cancel, code_editor_ape_task_catalog, code_editor_ape_task_poll,
    code_editor_ape_task_run, code_editor_ape_decorations, code_editor_ape_doc_event,
    code_editor_ape_folding, code_editor_ape_lsp_format, code_editor_ape_lsp_navigate,
    code_editor_ape_lsp_symbols, code_editor_ape_syntax_viewport, code_editor_caret_offset_y,
    code_editor_count,
    code_editor_cursor, code_editor_delta, code_editor_directional_selection, code_editor_dispose,
    code_editor_edit, code_editor_find, code_editor_load_file, code_editor_notify_user_scroll,
    code_editor_redo, code_editor_reveal_range, code_editor_save, code_editor_select_all,
    code_editor_selection, code_editor_set_cursor, code_editor_set_range_highlight,
    code_editor_set_selection, code_editor_set_text, code_editor_text, code_editor_undo,
    code_editor_viewport_state, code_editor_with, drain_caret_follows, editor_scroll_handle, ensure_font_system_call,
    set_font_system_call,
    m5 as m5_ops,
    search as search_ops,
    storage_key, with_font_system, CodeEditorConfig, CodeEditorCore, CoreOutput,
    DirectionalSelection, EditorButton, EditorClipboard, EditorInput, EditorKey, EditorModifiers,
    EditorPosition, EditorRange, NullClipboard, RevealStatus, TextDelta, ViewportReport,
};
// Plan 418: menu-driven clipboard ops (requires the arboard bridge).
pub use core::{code_editor_clipboard_op, ClipboardOp};
pub use diff::{
    diff_lines, diff_lines_parallel, diff_lines_windowed, diff_snapshots, refine_inline, DiffOpts,
    DiffOut, Hunk, Refinement,
};
pub use draw::EditorDrawList;
pub use theme::{current_theme, set_theme_source, CodeEditorTheme, Rgba};

pub use iced::CodeEditor as IcedCodeEditor;
