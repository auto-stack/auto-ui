// Plan 413 §3.1 ① core layer — the editor state machine.
//
// `CodeEditorCore` owns the cosmic-text ViEditor plus all interaction state
// (focus, drag, multi-click, modifiers, shift anchor, IME preedit, scroll
// geometry). It is rendering-backend agnostic: input arrives as
// `EditorInput` (backend-neutral), output is a `CoreOutput` plus the
// `EditorDrawList` produced by `render`. This module must never import iced
// (hard layering constraint, §8.3) — a separating-render backend maps host
// events onto the same `EditorInput`.
//
// License: MIT. Architecture inspired by cosmic-edit (GPL-3.0, System76);
// original implementation.

pub mod fold;
pub mod ape;
pub(crate) mod ape_parser;
pub mod m5;
pub mod search;
pub mod highlight;
pub mod render;
// Plan 673 T-04: self-implemented lightweight rope (document source of
// truth, §3.1/§3.2). Standalone in T-04 — not yet wired into the editor.
pub mod rope;
// PLAN-716 组A: tree-sitter 双轨高亮 runtime（feature 关=零语义——模块整体
// cfg 门控，syntect 基线逐字节等价）。
#[cfg(feature = "highlight-treesitter")]
pub mod treesitter;

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use cosmic_text::{
    Action, Attrs, Buffer, BufferRef, Cursor, Edit, Family, FontSystem, Metrics, Motion, Selection,
    Shaping, SyntaxEditor, ViEditor, Wrap,
};

use super::draw::Rect;

pub use super::draw::EditorDrawList;

/// Multi-click window (ms) for double/triple click detection.
const CLICK_TIMING: Duration = Duration::from_millis(400);
/// Scrollbar thumb thickness (logical px).
pub const SCROLLBAR_THICKNESS: f32 = 8.0;

// ---------------------------------------------------------------------------
// Backend-neutral input events
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditorModifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub logo: bool,
}

impl EditorModifiers {
    pub const fn none() -> Self {
        Self {
            shift: false,
            control: false,
            alt: false,
            logo: false,
        }
    }

    pub const fn shift(&self) -> bool {
        self.shift
    }

    pub const fn control(&self) -> bool {
        self.control
    }

    pub const fn alt(&self) -> bool {
        self.alt
    }

    pub const fn logo(&self) -> bool {
        self.logo
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorKey {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Backspace,
    Delete,
    Escape,
    Tab,
    /// A plain character key (already composed by the OS layout layer).
    Char(char),
    Other(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorButton {
    Left,
    Right,
    Middle,
    Other,
}

/// Backend-neutral editor input. Coordinates are logical, widget-local.
#[derive(Debug, Clone)]
pub enum EditorInput {
    KeyPressed {
        key: EditorKey,
        text: Option<String>,
        modifiers: EditorModifiers,
    },
    KeyReleased,
    ModifiersChanged(EditorModifiers),
    MousePressed {
        button: EditorButton,
        x: f32,
        y: f32,
    },
    MouseReleased {
        button: EditorButton,
    },
    MouseMoved {
        x: f32,
        y: f32,
    },
    /// Wheel scroll in "lines" (positive = down / right).
    WheelScrolled {
        dx: f32,
        dy: f32,
        shift: bool,
    },
    ImeOpened,
    ImePreedit(String),
    ImeCommit(String),
    ImeClosed,
    FocusGained,
    FocusLost,
    /// Display scale factor changed (fraction, 1.0 = 100%).
    Rescaled(f32),
}

/// What a handled input produced — the adapter turns these into messages,
/// redraws and captures.
#[derive(Debug, Clone, Default)]
pub struct CoreOutput {
    /// Buffer text changed since the previous output.
    pub text_changed: bool,
    /// Caret/selection moved.
    pub cursor_changed: bool,
    /// Right-click position (widget-local) for the context-menu callback.
    pub context_menu: Option<(f32, f32)>,
    /// The event was consumed (adapter should stop propagation).
    pub captured: bool,
    /// A repaint is needed.
    pub request_redraw: bool,
}

impl CoreOutput {
    fn captured(mut self) -> Self {
        self.captured = true;
        self.request_redraw = true;
        self
    }
}

/// Backend-neutral clipboard for copy/cut/paste.
pub trait EditorClipboard {
    fn read(&mut self) -> Option<String>;
    /// Write text to the clipboard. Returns `false` if the write failed or was
    /// denied; callers such as Cut MUST preserve the selection on `false`.
    fn write(&mut self, text: &str) -> bool;
}

/// A clipboard with nothing behind it (headless / tests).
pub struct NullClipboard;

impl EditorClipboard for NullClipboard {
    fn read(&mut self) -> Option<String> {
        None
    }
    fn write(&mut self, _text: &str) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// Static per-editor configuration (from the DSL `code_editor` tag).
#[derive(Debug, Clone, PartialEq)]
pub struct CodeEditorConfig {
    /// "rust" | "python" | "auto" (AutoLang grammar) | "none".
    pub lang: String,
    pub line_numbers: bool,
    pub wrap: bool,
    pub vi: bool,
    pub highlight_current_line: bool,
    /// PLAN-089(musk T-09): 只读查看器——buffer 变更键在 handle_key 门口
    /// 吞掉，导航/选择/复制/滚动照常；paste/cut/undo/IME 载荷同属变更面。
    pub readonly: bool,
    pub tab_width: u16,
    pub font_size: f32,
}

impl Default for CodeEditorConfig {
    fn default() -> Self {
        Self {
            lang: "none".to_owned(),
            line_numbers: true,
            wrap: false,
            vi: false,
            highlight_current_line: true,
            readonly: false,
            tab_width: 4,
            font_size: 15.0,
        }
    }
}

impl CodeEditorConfig {
    pub fn line_height(&self) -> f32 {
        (self.font_size * 4.0 / 3.0)
            .round()
            .max(self.font_size + 3.0)
    }
}

// ---------------------------------------------------------------------------
// Interaction state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClickKind {
    Single,
    Double,
    Triple,
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    None,
    /// Selecting text in the buffer.
    Buffer,
    /// Dragging the vertical scrollbar thumb (grab offset in px, scroll at
    /// grab time).
    ScrollbarV {
        grab_offset: f32,
    },
    /// Dragging the horizontal scrollbar thumb.
    ScrollbarH {
        grab_offset: f32,
    },
}

/// `ViEditor` behind a Send wrapper: syntect's onig engine holds raw
/// pointers, so the type is not automatically `Send`. Every access in this
/// module goes through the enclosing `Mutex`, so there is no concurrent
/// access; the onig regex objects themselves are thread-safe when not
/// shared across threads unsynchronized. This wrapper only asserts the
/// move-between-threads bound, matching how the leaked statics in this
/// module are used (single UI-thread app + serialized MCP access).
struct SendEditor {
    engine: ViEditor<'static, 'static>,
    ime_selection: Option<ImeSelectionUndo>,
}

impl SendEditor {
    fn new(engine: ViEditor<'static, 'static>) -> Self {
        Self {
            engine,
            ime_selection: None,
        }
    }
}

/// Caret and selection before the most recent IME replacement. The native
/// undo history stores the text edits. This state restores the selection
/// when undoing that replacement before another edit or history step.
struct ImeSelectionUndo {
    revision: u64,
    undone: bool,
    caret: Cursor,
    selection: Selection,
}

/// PLAN-728: files above this size load through the file-backed paged arm
/// (prescan + page table; the full-read `read_to_string` stays for small
/// files — frozen ② 零回退). 50MB aligns with the downstream big-file mode
/// boundary (auto-edit 013 域).
pub(crate) const PAGED_LOAD_THRESHOLD: u64 = 50 * 1024 * 1024;
/// PLAN-728: materialized head-window budget for a paged core's cosmic
/// Buffer view (viewport windowing — S2 — stays a downstream consumer
/// item; the window keeps the widget rendering while the rope holds the
/// full document).
pub(crate) const PAGED_WINDOW_BYTES: usize = 2 * 1024 * 1024;

/// PLAN-728: file-backed paged state. `Some` = the doc rope is file-backed
/// and the cosmic Buffer holds a WINDOW of the full document starting at
/// `window_base` bytes / `base_line` lines (typed edits in the window map
/// onto full-document intervals through the commit funnels).
pub(crate) struct PagedWindowState {
    pub(crate) store: Arc<rope::PageStore>,
    /// Doc byte offset where the buffer window starts (char boundary).
    pub(crate) window_base: usize,
    /// Doc line index where the window starts.
    pub(crate) base_line: usize,
    /// Window length in bytes.
    pub(crate) window_bytes: usize,
}

// SAFETY: see the struct docs — all accesses are serialized through the
// containing Mutex; the value is never touched from two threads at once.
unsafe impl Send for SendEditor {}

/// Plan 673 §4: one entry of the unified delta queue (read side). Offsets
/// are UTF-8 byte offsets into the document BEFORE the edit; both endpoints
/// are char boundaries by construction (producers only cut at boundaries).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TextDelta {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

/// A document position, using a zero-based line and a UTF-8 byte offset within
/// that line, before its line ending.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct EditorPosition {
    pub line: usize,
    pub byte: usize,
}

/// An ordered, half-open range in the editor document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EditorRange {
    pub start: EditorPosition,
    pub end: EditorPosition,
}

/// PLAN-049: directional selection (`anchor` may be > `focus` for backward selection).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectionalSelection {
    pub anchor: EditorPosition,
    pub focus: EditorPosition,
}

/// PLAN-049: truthful outcome for viewport reveal / restore requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RevealStatus {
    Applied,
    Unmounted,
    Disposed,
    Stale,
    CancelledByUserScroll,
}

/// PLAN-049: observable viewport state returned by reveal/query APIs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportReport {
    pub status: RevealStatus,
    pub first_visible_line: usize,
    pub scroll_y: f32,
    pub visible_lines: usize,
    pub revision: u64,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug)]
struct PendingReveal {
    range: EditorRange,
    expected_revision: u64,
    expected_gen: u64,
    user_scroll_epoch: u64,
}

static NEXT_INSTANCE_GEN: AtomicU64 = AtomicU64::new(1);

/// The editor state machine. Shared through the global registry as
/// `&'static CodeEditorCore` (interior mutability via Mutex/atomics — iced
/// is single-threaded on the UI thread, and MCP automation may call the
/// payload accessors from its own thread).
pub struct CodeEditorCore {
    key: String,
    config: Mutex<CodeEditorConfig>,
    /// The engine. Locked on the UI thread for every input/render; MCP
    /// set-text also takes this lock.
    editor: Mutex<SendEditor>,

    focused: std::sync::atomic::AtomicBool,
    drag: Mutex<Drag>,
    click: Mutex<Option<(ClickKind, Instant)>>,
    modifiers: Mutex<EditorModifiers>,
    shift_anchor: Mutex<Option<Cursor>>,
    preedit: Mutex<Option<String>>,
    scale: Mutex<f32>,
    /// The last value pushed from the outside (DSL content binding / MCP).
    /// `code_editor_set_text` diffs against THIS, not the live editor text —
    /// a view rebuild that re-syncs an unchanged DSL value must not clobber
    /// the user's in-progress edits.
    last_external: Mutex<Option<String>>,

    /// Geometry from the latest render (widget-local logical px) — drives
    /// scrollbar hit testing and IME caret placement.
    layout_info: Mutex<LayoutInfo>,
    /// Name of the currently applied syntect theme (tracks the semantic
    /// theme source; update_theme is only called on change).
    applied_theme: Mutex<Option<String>>,
    /// Regex search state: (pattern source, compiled). Empty pattern = off.
    search: Mutex<SearchState>,
    /// PLAN-035 (M6) single-file search session (sole owner for ACE apps).
    pub(crate) search_session: Mutex<Option<search::SearchSession>>,
    /// A consumer-owned marker, valid only for the document revision it marks.
    range_highlight: Mutex<Option<(u64, EditorRange)>>,
    /// Monotonic revision — bumped on every text change; adapters key
    /// raster caches on it.
    revision: AtomicU64,
    ape: Mutex<ape::EditorHighlight>,
    ape_paint: Mutex<ape::PaintSlot>,
    ape_outline: Mutex<ape::EditorOutline>,
    ape_diagnostics: Mutex<ape::EditorDiagnostics>,
    ape_parser_meta: Mutex<Option<ape_parser::ParserMeta>>,
    /// Plan 673 T-05: the rope is the DOCUMENT SOURCE OF TRUTH (design §3.1):
    /// O(1) summaries (bytes/chars/lines), O(log n) point↔offset conversion,
    /// and COW snapshots for background readers. The cosmic Buffer below is
    /// the materialized VIEW of the full document.
    ///
    /// S2 (视口物化 — windowing the Buffer into viewport rows) is DEFERRED
    /// with recorded evidence (commit "T-05 S2 视口物化延后裁定记录"):
    /// render.rs alone has 4 `layout_runs()` consumers (text runs, selection
    /// bands, caret, preedit) keyed by buffer-local line indices plus
    /// fold-map projections (`is_hidden`/`fold_bands`/`project_y`), mouse
    /// hit testing resolves clicks against buffer rows, and
    /// `sync_external_scroll` clamps against `b.lines.len()` — every one of
    /// these assumes buffer line == document line. A correct window needs a
    /// doc↔viewport map at all of those sites plus a row shift routine;
    /// cosmic Buffer exposes no line-window API, so shifts would re-`set_text`
    /// the viewport (full re-shape, defeating the purpose). Rushed, this
    /// breaks the G5 zero-regression gate — the pre-authorized fallback
    /// ruling lands S1 + snapshot API + receipts instead. 100MB receipts
    /// show the motivation quantitatively: open 7.8s debug (acceptable) but
    /// the per-keystroke O(n) delta snapshots cost ~25s at 100MB — the
    /// viewport-local diff (§4.3) that shrinks them also unblocks cheap
    /// window shifts; both land together in the follow-up.
    doc: Mutex<rope::Rope>,
    /// Plan 673 §4: unified delta queue (read side). Producers push on every
    /// text-changing edit; `code_editor_delta` drains it (destructive read).
    delta_queue: Mutex<Vec<TextDelta>>,
    /// Set by native-driven edits (menu/toolbar handlers: undo/redo/cut/
    /// paste) — they mutate the buffer outside the widget event flow, so
    /// the widget consumes this flag on its next `update` and republishes
    /// on_change/on_cursor. Without it, model bindings (e.g. 041's
    /// `.src_main`) go stale and a subsequent Save persists pre-edit text.
    external_dirty: std::sync::atomic::AtomicBool,
    /// LRU stamp for registry sweeping (§5.4 auto-dispose).
    last_used: AtomicU64,
    /// Cached gutter width for `digits` columns.
    gutter_width_cache: Mutex<(usize, f32)>,
    /// Plan 428 P1: folded opener lines (0-based). Fold state is view
    /// state — deliberately NOT in the undo stack; openers that stop being
    /// valid after an edit are pruned by the next render pass.
    folds: Mutex<BTreeSet<usize>>,
    /// PLAN-731 T-01: fold region cache, keyed by `revision` — the
    /// whole-document brace scan (`regions_from_texts`) ran on EVERY draw
    /// frame (O(total lines); 1MB 档 debug 6.3ms/帧 = 90% S5, release
    /// 0.78ms = 67%——T-00 勘定 #1 成本). Regions are pure text structure:
    /// revision bumps on every text change (edit/undo/redo/load), fold
    /// toggles don't touch them. 未编辑行缓存保持（725 脏域协同——编辑行
    /// 窄化失效域的载体）; recompute closures read buffer lines (render)
    /// or doc lines (fresh_fold_map) under their own locks — lock order
    /// cache → editor/doc, no reverse path exists.
    fold_regions_cache: Mutex<Option<(u64, Vec<fold::FoldRegion>)>>,
    /// PLAN-1295: APE `editor.folding/v1` override keyed by `(generation, revision)`.
    ape_fold_regions: Mutex<Option<(u64, u64, Vec<fold::FoldRegion>)>>,
    /// PLAN-1295: APE `editor.decoration/v1` readonly overlay keyed by `(generation, revision)`.
    ape_decorations: Mutex<Option<(u64, u64, Vec<crate::ui::code_editor::draw::DecorationDraw>)>>,
    /// Plan 428 P1: the fold map computed by the last render (regions +
    /// merged hidden ranges). Hit testing and the gutter read this.
    fold_map: Mutex<Arc<fold::FoldMap>>,
    /// PLAN-629 T-03: pending follow-scroll target (content-space y), set
    /// by the widget on keyboard/IME caret moves; drained by dispatch_app.
    caret_follow: Mutex<Option<f32>>,
    /// PLAN-728: file-backed paged state (see `PagedWindowState`). Cleared
    /// by any wholesale buffer rewrite (`rewrite`) — those paths rebuild
    /// the doc as an in-memory rope.
    paged: Mutex<Option<PagedWindowState>>,
    /// PLAN-049: monotonic per-instance generation, disposal flag, manual
    /// scroll epoch, and pending deferred reveal state.
    instance_gen: u64,
    disposed: std::sync::atomic::AtomicBool,
    user_scroll_epoch: AtomicU64,
    pending_reveal: Mutex<Option<PendingReveal>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct LayoutInfo {
    pub(crate) viewport_w: f32,
    pub(crate) viewport_h: f32,
    /// Text area rect (after gutter).
    pub(crate) text: Rect,
    pub(crate) scrollbar_v: Option<Rect>,
    pub(crate) scrollbar_h: Option<Rect>,
    /// Caret rect from the last render, text-area-local.
    pub(crate) caret: Option<Rect>,
    /// Widest line (px).
    pub(crate) max_line_width: f32,
    /// Number of visible layout lines.
    pub(crate) visible_lines: usize,
    /// Plan 428 P2: visible-line bands for folded-view hit testing —
    /// (original line_i, projected top, original top), render order.
    pub(crate) fold_bands: Vec<(usize, f32, f32)>,
    /// Plan 428 P3: the gutter's fold-tool column (chevron click zone),
    /// present only when line numbers are on.
    pub(crate) fold_column: Option<Rect>,
}

/// MutexGuard that derefs to the ViEditor (hides the Send wrapper).
pub(crate) struct EditorGuard<'a> {
    inner: std::sync::MutexGuard<'a, SendEditor>,
}

impl std::ops::Deref for EditorGuard<'_> {
    type Target = ViEditor<'static, 'static>;
    fn deref(&self) -> &Self::Target {
        &self.inner.engine
    }
}

impl std::ops::DerefMut for EditorGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner.engine
    }
}

/// Callback shape: run `with` while holding the shared font system lock.
/// The iced adapter installs one that locks its global
/// `RwLock<iced_graphics FontSystem>` and passes `raw()` — the exact same
/// cosmic-text instance its `fill_raw` pipeline rasterizes with (single
/// text stack, §8.3).
pub type FontSystemCall = fn(with: &mut dyn FnMut(&mut FontSystem));

static FONT_SYSTEM_CALL: OnceLock<FontSystemCall> = OnceLock::new();

/// Compiled regex search state (case-insensitive).
#[derive(Default)]
pub(crate) struct SearchState {
    pub(crate) pattern: String,
    pub(crate) regex: Option<regex::Regex>,
}

impl SearchState {
    fn set(&mut self, pattern: &str) -> bool {
        if self.pattern == pattern {
            return false;
        }
        self.pattern = pattern.to_owned();
        self.regex = if pattern.is_empty() {
            None
        } else {
            regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .ok()
        };
        true
    }
}

/// Install the font system access callback (backend init, once).
pub fn set_font_system_call(call: FontSystemCall) {
    let _ = FONT_SYSTEM_CALL.set(call);
}

/// PLAN-674 T-01：缺省字体系统安装（幂等）——无 iced 后端的宿主（RQ
/// 投影器/VM 进程：`auto run -r vm -q` 的 native-queue 臂）在注册表
/// 首次触达前安装进程级 FontSystem 源。OnceLock 语义：已装零影响
/// （不覆盖——混合进程先装缺省后 iced 同装不生效，双栈各自整形
/// 功能等价）。
pub fn ensure_font_system_call() {
    let _ = FONT_SYSTEM_CALL.set(default_font_system);
}

/// 缺省源：进程级单例 FontSystem（首次触达惰性建——FontSystem::new
/// 载字体表较贵，测试/无编辑器进程零成本）。
fn default_font_system(with: &mut dyn FnMut(&mut FontSystem)) {
    static DEFAULT: std::sync::Mutex<Option<FontSystem>> = std::sync::Mutex::new(None);
    let mut guard = DEFAULT.lock().unwrap();
    let fs = guard.get_or_insert_with(FontSystem::new);
    with(fs);
}

/// Run `f` with the shared font system (locks for the duration). Core code
/// never nests this call — input/render paths receive `&mut FontSystem`
/// from their callers.
pub fn with_font_system<R>(f: impl FnOnce(&mut FontSystem) -> R) -> R {
    let call = FONT_SYSTEM_CALL
        .get()
        .copied()
        .expect("code_editor: font system callback not installed (backend init missing)");
    let mut slot: Option<R> = None;
    let mut f = Some(f);
    call(&mut |fs| {
        if let Some(f) = f.take() {
            slot = Some(f(fs));
        }
    });
    slot.unwrap()
}

/// 014: 不 panic 变体——回调未安装(真实 iced 后端之外:headless 测试、
/// 非编辑器渲染路径)返回 None,调用方落近似值。terminal 组件的实测
/// 字宽走此门(PLAN-009 借道共享 font system,零新依赖)。
pub fn try_with_font_system<R>(f: impl FnOnce(&mut FontSystem) -> R) -> Option<R> {
    let call = FONT_SYSTEM_CALL.get().copied()?;
    let mut slot: Option<R> = None;
    let mut f = Some(f);
    (call)(&mut |fs| {
        if let Some(f) = f.take() {
            slot = Some(f(fs));
        }
    });
    slot
}

/// Family for editor body text. `Family::Monospace` goes through
/// cosmic-text's monospace fallback path, which on Windows picks a font
/// whose CJK glyphs come out as tofu boxes; a named real font uses the
/// ordinary fallback chain (→ Microsoft YaHei for Han) that renders CJK
/// correctly. Consolas ships with every Windows; elsewhere keep the generic
/// monospace family.
pub(crate) fn mono_family() -> Family<'static> {
    if cfg!(windows) {
        Family::Name("Consolas")
    } else {
        Family::Monospace
    }
}

impl CodeEditorCore {
    pub fn new(
        key: impl Into<String>,
        config: CodeEditorConfig,
        font_system: &mut FontSystem,
    ) -> Self {
        let key = key.into();
        let attrs = Attrs::new().family(mono_family());

        let mut buffer = Buffer::new(
            font_system,
            Metrics::new(config.font_size, config.line_height()),
        );
        buffer.set_text(font_system, "", &attrs, Shaping::Advanced, None);
        buffer.set_wrap(
            font_system,
            if config.wrap { Wrap::Word } else { Wrap::None },
        );

        let arc = Arc::new(buffer);

        let system = highlight::syntax_system();
        let mut syntax_editor = SyntaxEditor::new(arc, system, "base16-eighties.dark")
            .expect("bootstrap syntax theme must exist in syntax defaults");
        if let Some(ext) = highlight::lang_to_extension(&config.lang) {
            syntax_editor.syntax_by_extension(ext);
        }
        let mut vi = ViEditor::new(syntax_editor);
        vi.set_passthrough(!config.vi);
        vi.set_auto_indent(true);
        vi.set_tab_width(font_system, config.tab_width.max(1));

        // Background warm-up for this language's highlighter (F: cold-start
        // regex compilation, seconds with onig in debug builds).
        highlight::warm_language(&config.lang);

        let this = Self {
            key,
            config: Mutex::new(config.clone()),
            editor: Mutex::new(SendEditor::new(vi)),
            focused: std::sync::atomic::AtomicBool::new(false),
            drag: Mutex::new(Drag::None),
            click: Mutex::new(None),
            modifiers: Mutex::new(EditorModifiers::none()),
            shift_anchor: Mutex::new(None),
            preedit: Mutex::new(None),
            scale: Mutex::new(1.0),
            last_external: Mutex::new(None),
            layout_info: Mutex::new(LayoutInfo::default()),
            applied_theme: Mutex::new(None),
            search: Mutex::new(SearchState::default()),
            search_session: Mutex::new(None),
            range_highlight: Mutex::new(None),
            revision: AtomicU64::new(0),
            ape: Mutex::new(ape::EditorHighlight::default()),
            ape_paint: Mutex::default(),
            ape_outline: Mutex::new(ape::EditorOutline::default()),
            ape_diagnostics: Mutex::new(ape::EditorDiagnostics::default()),
            ape_parser_meta: Mutex::new(None),
            delta_queue: Mutex::new(Vec::new()),
            doc: Mutex::new(rope::Rope::new()),
            paged: Mutex::new(None),
            external_dirty: std::sync::atomic::AtomicBool::new(false),
            last_used: AtomicU64::new(0),
            gutter_width_cache: Mutex::new((0, 0.0)),
            folds: Mutex::new(BTreeSet::new()),
            fold_regions_cache: Mutex::new(None),
            ape_fold_regions: Mutex::new(None),
            ape_decorations: Mutex::new(None),
            fold_map: Mutex::new(Arc::new(fold::FoldMap::default())),
            caret_follow: Mutex::new(None),
            instance_gen: NEXT_INSTANCE_GEN.fetch_add(1, Ordering::Relaxed),
            disposed: std::sync::atomic::AtomicBool::new(false),
            user_scroll_epoch: AtomicU64::new(0),
            pending_reveal: Mutex::new(None),
        };
        this.apply_config_locked(&config, font_system);
        this
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn config(&self) -> CodeEditorConfig {
        self.config.lock().unwrap().clone()
    }

    /// PLAN-089(musk T-09): readonly gate — user-reachable mutation surfaces
    /// (keyboard, IME commit, menu undo/redo/cut/paste) consult this.
    /// Programmatic `code_editor_edit` stays open on purpose: agent
    /// instrumentation is the app's own choice, not user input.
    fn is_readonly(&self) -> bool {
        self.config.lock().unwrap().readonly
    }

    /// Apply a (possibly changed) configuration. Diffs field by field so
    /// unchanged settings don't reset the editor.
    pub fn apply_config(&self, new_config: &CodeEditorConfig, font_system: &mut FontSystem) {
        self.apply_config_locked(new_config, font_system);
    }

    fn apply_config_locked(&self, new_config: &CodeEditorConfig, font_system: &mut FontSystem) {
        {
            let mut current = self.config.lock().unwrap();
            let lang_changed = current.lang != new_config.lang;
            // APE and plain text share the unstyled base editor. Rebuilding
            // ViEditor for an overlay switch discards undo and selections.
            let overlay_switch = lang_changed
                && highlight::lang_to_extension(&current.lang).is_none()
                && highlight::lang_to_extension(&new_config.lang).is_none();
            let wrap_changed = current.wrap != new_config.wrap;
            let vi_changed = current.vi != new_config.vi;
            let tab_changed = current.tab_width != new_config.tab_width;
            let font_changed = current.font_size != new_config.font_size;
            *current = new_config.clone();

            let mut editor = self.editor.lock().unwrap();
            if lang_changed {
                *self.ape.lock().unwrap() = ape::EditorHighlight::default();
                *self.ape_outline.lock().unwrap() = ape::EditorOutline::default();
                self.reset_ape_paint();
            }
            if lang_changed && !overlay_switch {
                // ViEditor does not expose a syntax setter — rebuild the
                // editor around the same buffer (text/cursor preserved;
                // undo history resets on language switch).
                if let BufferRef::Arc(arc) = editor.engine.buffer_ref().clone() {
                    let system = highlight::syntax_system();
                    let mut syntax_editor = SyntaxEditor::new(arc, system, "base16-eighties.dark")
                        .expect("bootstrap syntax theme must exist");
                    if let Some(ext) = highlight::lang_to_extension(&new_config.lang) {
                        syntax_editor.syntax_by_extension(ext);
                    }
                    let cursor = editor.engine.cursor();
                    let passthrough = !new_config.vi;
                    let mut vi = ViEditor::new(syntax_editor);
                    vi.set_passthrough(passthrough);
                    vi.set_auto_indent(true);
                    vi.set_tab_width(font_system, new_config.tab_width.max(1));
                    vi.set_cursor(cursor);
                    *editor = SendEditor::new(vi);
                    *self.applied_theme.lock().unwrap() = None; // force theme re-sync
                }
            }
            if wrap_changed {
                let wrap = if new_config.wrap {
                    Wrap::Word
                } else {
                    Wrap::None
                };
                editor.engine.with_buffer_mut(|b| b.set_wrap(font_system, wrap));
            }
            if vi_changed {
                editor.engine.set_passthrough(!new_config.vi);
            }
            if tab_changed {
                editor
                    .engine
                    .set_tab_width(font_system, new_config.tab_width.max(1));
            }
            let _ = font_changed; // metrics applied in render() each frame
        }
    }

    // ── text access ──────────────────────────────────────────────────────

    /// Full text of the document. Reads the ROPE — the document source of
    /// truth (T-05): O(n), same as the previous buffer join, but no editor
    /// lock and the save/readout path benefits from the rope's contiguous
    /// leaves. Line endings are exactly those of the loaded or typed text
    /// (PLAN-043).
    /// PLAN-703 供⑤: frozen rope snapshot for the diff engine — the
    /// snapshot-isolation reader face (background diff tasks hold this
    /// while the editor keeps mutating; zero lock contention).
    pub fn doc_snapshot(&self) -> rope::RopeSnapshot {
        self.doc.lock().unwrap().snapshot()
    }

    /// PLAN-703 供⑤ (probe/test face): wholesale buffer replacement — the
    /// diff_snapshots endpoint exercises two live buffers with distinct
    /// contents without driving the whole edit pipeline.
    pub fn doc_replace(&self, text: &str) {
        *self.doc.lock().unwrap() = rope::Rope::from_str(text);
        // PLAN-728: the doc is no longer file-backed; a stale paged window
        // would mis-map the commit funnels.
        *self.paged.lock().unwrap() = None;
    }

    pub fn text(&self) -> String {
        self.doc.lock().unwrap().to_string()
    }

    /// Full text read from the cosmic BUFFER view, each line followed by its
    /// own line ending (a CRLF file stays CRLF; the last line carries none).
    /// T-05: only the mutation funnels read this — it is the post-edit state
    /// the interval derivation diffs against the pre-edit rope snapshot.
    /// Everyone else goes through `text()` (rope).
    fn buffer_text(&self) -> String {
        self.editor_lock().with_buffer(|b| {
            let mut out = String::new();
            for l in b.lines.iter() {
                out.push_str(l.text());
                out.push_str(l.ending().as_str());
            }
            out
        })
    }

    /// Programmatic set (external value diff). Only rewrites when the text
    /// actually differs, preserving cursor/scroll when it matches (§5.4).
    pub fn set_text(&self, text: &str, font_system: &mut FontSystem) {
        // PLAN-728: paged cores compare by content digest first — a value
        // re-push of unchanged content must not materialize the whole
        // document (the rope's root digest is O(1); content-determined,
        // same ~n/2^61 bound the diff engine already trusts).
        if self.is_paged() {
            let digest = self.doc.lock().unwrap().content_hash();
            if digest == rope::Rope::content_hash_of(text) {
                return;
            }
        }
        let current = self.text();
        if current == text {
            return;
        }
        self.rewrite(text, font_system);
        self.revision.fetch_add(1, Ordering::Relaxed);
        // Plan 673 §4: a whole-document rewrite is one full-replace delta
        // (old_len measured from the pre-rewrite text; the equality guard
        // above already guarantees the text changed).
        self.push_delta(TextDelta {
            start: 0,
            end: current.len(),
            replacement: text.to_string(),
        });
    }

    /// Plan 673 §4.3 structured write (agent/programmatic edit). Splices
    /// `old[..start] + replacement + old[end..]` through the same rewrite
    /// machinery `set_text` uses, but queues the EXACT caller interval
    /// (the caller's offsets are authoritative — 报错不静默: invalid input
    /// logs the reason and returns false, never clamped). Returns true when
    /// the edit was applied (including a valid no-op edit).
    pub fn edit(
        &self,
        start: usize,
        end: usize,
        replacement: &str,
        font_system: &mut FontSystem,
    ) -> bool {
        // PLAN-728: file-backed docs edit the ROPE directly (byte offsets
        // are full-document coordinates) — no whole-document materialization.
        if self.is_paged() {
            return self.edit_paged(start, end, replacement, font_system);
        }
        let old = self.edit_baseline();
        let old_len = old.len();
        if start > end || end > old_len {
            eprintln!(
                "code_editor_edit: invalid range [{start}, {end}) for {old_len}-byte document"
            );
            return false;
        }
        if !old.is_char_boundary(start) || !old.is_char_boundary(end) {
            eprintln!("code_editor_edit: offsets [{start}, {end}) are not char boundaries");
            return false;
        }
        let mut new = String::with_capacity(old_len - (end - start) + replacement.len());
        new.push_str(&old[..start]);
        new.push_str(replacement);
        new.push_str(&old[end..]);
        if new == old {
            // Valid but effect-free (replacement == replaced span): nothing
            // to rewrite, nothing to queue.
            return true;
        }
        self.rewrite(&new, font_system);
        self.revision.fetch_add(1, Ordering::Relaxed);
        self.push_delta(TextDelta {
            start,
            end,
            replacement: replacement.to_string(),
        });
        true
    }

    /// PLAN-728: structured write on a file-backed doc — validate against
    /// the rope, apply `replace_bytes` (page fault-ins stay local), keep
    /// the buffer window coherent, queue the delta with FULL-DOCUMENT
    /// offsets. Same 报错不静默 contract as the memory arm.
    fn edit_paged(
        &self,
        start: usize,
        end: usize,
        replacement: &str,
        font_system: &mut FontSystem,
    ) -> bool {
        let mut doc = self.doc.lock().unwrap();
        let old_len = doc.len_bytes();
        if start > end || end > old_len {
            eprintln!(
                "code_editor_edit: invalid range [{start}, {end}) for {old_len}-byte document"
            );
            return false;
        }
        if !doc.is_char_boundary(start) || !doc.is_char_boundary(end) {
            eprintln!("code_editor_edit: offsets [{start}, {end}) are not char boundaries");
            return false;
        }
        if doc.slice_bytes(start, end) == *replacement {
            // Valid but effect-free — nothing to rewrite, nothing to queue.
            return true;
        }
        doc.replace_bytes(start, end, replacement);
        // Window bookkeeping while the doc guard is held (buffer/editor
        // locks come after — lock order per `rewrite`).
        let delta = replacement.len() as isize - (end - start) as isize;
        let mut rewindow = None;
        {
            let mut paged = self.paged.lock().unwrap();
            if let Some(st) = paged.as_mut() {
                st.store.prefetch_byte_range(start as u64, end as u64);
                if end <= st.window_base {
                    // Edit entirely before the window: shift the window.
                    st.window_base = (st.window_base as isize + delta) as usize;
                    st.base_line = doc.byte_to_point(st.window_base).0;
                } else if start < st.window_base + st.window_bytes {
                    // Intersecting (or inside): re-materialize at the same
                    // base line so the view tracks the edit.
                    rewindow = Some(Self::materialize_window(
                        &doc,
                        st.base_line,
                        PAGED_WINDOW_BYTES,
                    ));
                }
            }
        }
        drop(doc);
        if let Some((text, base, base_line)) = rewindow {
            self.set_buffer_window(&text, font_system);
            let mut paged = self.paged.lock().unwrap();
            if let Some(st) = paged.as_mut() {
                st.window_base = base;
                st.base_line = base_line;
                st.window_bytes = text.len();
            }
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
        self.push_delta(TextDelta {
            start,
            end,
            replacement: replacement.to_string(),
        });
        true
    }

    /// PLAN-728: rewrite ONLY the buffer view (viewport-presizing, lazy
    /// shaping, cursor clamp/reset) — the buffer-half of `rewrite`, used by
    /// paged window (re)materialization where the doc rope is already in
    /// place and must NOT be rebuilt from the window text.
    fn set_buffer_window(&self, text: &str, font_system: &mut FontSystem) {
        let attrs = Attrs::new().family(mono_family());
        // Give the buffer a viewport before rewriting: with no size set,
        // Buffer::set_text's internal shape_until_scroll treats the scroll
        // window as infinite and shapes/highlights the WHOLE document (26s
        // on a 1MB file). Any finite size keeps it lazy; render() applies
        // the real viewport each frame.
        let info = self.layout_info.lock().unwrap().clone();
        let (w, h) = (
            if info.viewport_w > 1.0 {
                info.viewport_w
            } else {
                800.0
            },
            if info.viewport_h > 1.0 {
                info.viewport_h
            } else {
                1.0
            },
        );
        let mut editor = self.editor_lock();
        editor.with_buffer_mut(|b| {
            b.set_size(font_system, Some(w), Some(h));
            b.set_text(font_system, text, &attrs, Shaping::Advanced, None)
        });
        // Clamp the cursor to the new text and drop any selection — a
        // stale selection past the end would panic the engine later. A byte
        // offset that was valid in the previous text can land inside a
        // multi-byte char in the replacement (e.g. a CJK edit reverted by a
        // value re-sync), so walk back to the nearest char boundary — a
        // mid-char cursor would panic the engine's next insert_at.
        editor.set_selection(Selection::None);
        let mut cursor = editor.cursor();
        editor.with_buffer(|b| {
            cursor.line = cursor.line.min(b.lines.len().saturating_sub(1));
            let text = b.lines.get(cursor.line).map(|l| l.text()).unwrap_or("");
            let mut index = cursor.index.min(text.len());
            while !text.is_char_boundary(index) {
                index -= 1;
            }
            cursor.index = index;
        });
        editor.set_cursor(cursor);
    }

    /// Rewrite the buffer with new content AND rebuild the doc rope from
    /// it (the document source of truth). Serves the LOW-frequency
    /// full-document paths (set_text re-sync, agent `code_editor_edit`),
    /// which already pay an O(n) buffer rewrite, so the O(n) rope rebuild
    /// is the same asymptotics (justified per design §3.2: the per-
    /// keystroke paths go through the interval edit instead). Lock order:
    /// the editor guard is dropped before the doc lock. A wholesale
    /// rewrite ends any paged windowing (PLAN-728) — the doc becomes an
    /// in-memory rope.
    fn rewrite(&self, text: &str, font_system: &mut FontSystem) {
        self.set_buffer_window(text, font_system);
        *self.doc.lock().unwrap() = rope::Rope::from_str(text);
        *self.paged.lock().unwrap() = None;
    }

    /// PLAN-728: doc byte range of the head window starting at
    /// `from_line`, capped at `budget` bytes and cut back to a char
    /// boundary. Returns (text, base_byte, base_line).
    fn materialize_window(
        doc: &rope::Rope,
        from_line: usize,
        budget: usize,
    ) -> (String, usize, usize) {
        let total_lines = doc.line_count();
        let from_line = from_line.min(total_lines.saturating_sub(1));
        let base = doc.line_start_byte(from_line);
        let mut end = (base + budget).min(doc.len_bytes());
        while end > base && !doc.is_char_boundary(end) {
            end -= 1;
        }
        let text = doc.slice_bytes(base, end).into_owned();
        (text, base, from_line)
    }

    /// PLAN-728 T-07 load arm: install a file-backed rope as the document
    /// source of truth and materialize the head window into the buffer.
    /// Full-viewport windowing (S2) stays a downstream consumer item; the
    /// window keeps the widget renderable while summaries/jumps/edits/save
    /// answer over the full paged document.
    pub(crate) fn set_doc_file_backed(
        &self,
        rope: rope::Rope,
        store: Arc<rope::PageStore>,
        font_system: &mut FontSystem,
    ) {
        let (text, base, base_line) = Self::materialize_window(&rope, 0, PAGED_WINDOW_BYTES);
        *self.doc.lock().unwrap() = rope;
        self.set_buffer_window(&text, font_system);
        *self.paged.lock().unwrap() = Some(PagedWindowState {
            store,
            window_base: base,
            base_line,
            window_bytes: text.len(),
        });
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    /// PLAN-728: whether this core's doc is file-backed (paged).
    pub(crate) fn is_paged(&self) -> bool {
        self.paged.lock().unwrap().is_some()
    }

    /// PLAN-728: re-materialize the buffer window so it covers doc line
    /// `line` (jump/find landing outside the current window). Returns the
    /// window's base line (cursor rows are window-relative afterwards).
    fn rewindow_to_line(&self, line: usize, font_system: &mut FontSystem) -> usize {
        let (text, base, base_line) = {
            let doc = self.doc.lock().unwrap();
            let target = line.min(doc.line_count().saturating_sub(1));
            Self::materialize_window(&doc, target.saturating_sub(50), PAGED_WINDOW_BYTES)
        };
        self.set_buffer_window(&text, font_system);
        let mut paged = self.paged.lock().unwrap();
        if let Some(st) = paged.as_mut() {
            st.window_base = base;
            st.base_line = base_line;
            st.window_bytes = text.len();
            st.store
                .prefetch_byte_range(base as u64, (base + text.len()) as u64);
        }
        base_line
    }

    /// Plan 673 §4: append one delta to the unified queue. T-01 producer is
    /// `set_text`; T-02 instruments the remaining edit sites (keystrokes,
    /// undo/redo, cut/paste).
    pub(crate) fn push_delta(&self, d: TextDelta) {
        self.delta_queue.lock().unwrap().push(d);
    }

    /// Plan 673 §4.3: derive the single minimal contiguous interval between
    /// a pre-edit and post-edit text (PURE — no rope side effects; the unit
    /// test drives it with arbitrary pairs). Prefix/suffix scans walk char
    /// boundaries only (never slice mid-char). Identical texts give None.
    /// The one-interval form is exact for any single localized edit —
    /// keystroke, IME commit, undo/redo, cut/paste — and needs no diff
    /// dependency.
    fn derive_interval(old: &str, new: &str) -> Option<TextDelta> {
        if old == new {
            return None;
        }
        let old_len = old.len();
        let new_len = new.len();
        // Common prefix, char-boundary exclusive end.
        let mut prefix = 0;
        for ((_, oc), (ni, nc)) in old.char_indices().zip(new.char_indices()) {
            if oc != nc {
                break;
            }
            prefix = ni + nc.len_utf8();
        }
        // Common suffix (byte length), char-boundary start; never overlaps
        // the prefix region on EITHER string (the replacement slice is
        // new[prefix..new_len - suffix] — both guards keep it valid).
        let mut suffix = 0;
        for ((oi, oc), (ni, nc)) in old.char_indices().rev().zip(new.char_indices().rev()) {
            if oc != nc || oi < prefix || ni < prefix {
                break;
            }
            suffix += oc.len_utf8();
        }
        Some(TextDelta {
            start: prefix,
            end: old_len - suffix,
            replacement: new[prefix..new_len - suffix].to_string(),
        })
    }

    /// Plan 673 T-05: the single commit path for typed/native edits — derive
    /// the interval (pure), apply it to the ROPE (the document source of
    /// truth — one code path keeps interval derivation, rope mutation, and
    /// delta emission consistent by construction), and queue the delta.
    ///
    /// Callers pass `old` = the pre-edit ROPE text and `new` = the post-edit
    /// BUFFER text (`buffer_text()`), so the rope stays the diff baseline.
    fn push_delta_from_texts(&self, old: &str, new: &str) {
        let Some(d) = Self::derive_interval(old, new) else {
            return;
        };
        // PLAN-728: on a paged core `old`/`new` are WINDOW texts — the
        // derived interval is window-local, so it applies at window_base
        // in the full document, and the queued delta carries full-document
        // offsets like every other producer.
        let mut paged = self.paged.lock().unwrap();
        if let Some(st) = paged.as_mut() {
            let base = st.window_base;
            st.window_bytes = (st.window_bytes as isize + d.replacement.len() as isize
                - (d.end - d.start) as isize) as usize;
            drop(paged);
            self.doc
                .lock()
                .unwrap()
                .replace_bytes(base + d.start, base + d.end, &d.replacement);
            self.push_delta(TextDelta {
                start: base + d.start,
                end: base + d.end,
                replacement: d.replacement,
            });
        } else {
            drop(paged);
            // The delta interval IS the rope edit — O(log n) locate + O(k).
            self.doc
                .lock()
                .unwrap()
                .replace_bytes(d.start, d.end, &d.replacement);
            self.push_delta(d);
        }
    }

    /// PLAN-728: the pre-edit baseline for the commit funnels — the FULL
    /// doc text on memory cores, the WINDOW text on paged cores (the
    /// buffer IS the window there; diffing it against the full document
    /// would materialize gigabytes per keystroke).
    fn edit_baseline(&self) -> String {
        if self.is_paged() {
            self.buffer_text()
        } else {
            self.text()
        }
    }

    /// Plan 673 §4: destructive read — drain everything queued since the
    /// last call, paired with the current revision (post-consumption
    /// watermark). A same-watermark re-read returns empty deltas.
    pub fn take_deltas(&self) -> (u64, Vec<TextDelta>) {
        let deltas = std::mem::take(&mut *self.delta_queue.lock().unwrap());
        (self.revision.load(Ordering::Relaxed), deltas)
    }

    /// Mark that a native-driven edit (undo/redo/cut/paste from a menu or
    /// toolbar handler) changed the buffer outside the widget event flow.
    /// The iced widget consumes this on its next `update` and republishes
    /// on_change/on_cursor so model bindings resync.
    pub fn mark_external_dirty(&self) {
        self.external_dirty.store(true, Ordering::Release);
    }

    /// Consume the external-dirty flag (see `mark_external_dirty`).
    pub fn take_external_dirty(&self) -> bool {
        self.external_dirty.swap(false, Ordering::AcqRel)
    }

    /// (line_0based, char_col, selection_bytes)
    pub fn cursor_info(&self) -> (usize, usize, usize) {
        let editor = self.editor_lock();
        let cursor = editor.cursor();
        let col = editor.with_buffer(|b| {
            b.lines
                .get(cursor.line)
                .map(|l| {
                    l.text()
                        .get(..cursor.index)
                        .map(|s| s.chars().count())
                        .unwrap_or(0)
                })
                .unwrap_or(0)
        });
        let sel = editor
            .selection_bounds()
            .map(|(start, end)| {
                editor.with_buffer(|b| {
                    let mut bytes = end.index.saturating_sub(start.index);
                    for line in start.line..end.line {
                        bytes += b.lines.get(line).map(|l| l.text().len()).unwrap_or(0);
                    }
                    bytes
                })
            })
            .unwrap_or(0);
        (cursor.line, col, sel)
    }

    fn selection_range(&self) -> Option<EditorRange> {
        let base_line = || self.paged.lock().unwrap().as_ref().map_or(0, |window| window.base_line);
        let revision = self.revision();
        let base = base_line();
        let (start, end) = self.editor_lock().selection_bounds()?;
        if (start.line == end.line && start.index == end.index)
            || self.revision() != revision
            || base_line() != base
        {
            return None;
        }
        Some(EditorRange {
            start: EditorPosition { line: base + start.line, byte: start.index },
            end: EditorPosition { line: base + end.line, byte: end.index },
        })
    }

    fn set_range_highlight(&self, range: Option<EditorRange>) -> bool {
        let expected_revision = self.revision();
        if let Some(range) = range {
            let doc = self.doc_snapshot();
            let valid = |point: EditorPosition| {
                point.line < doc.line_count()
                    && doc.line(point.line).trim_end_matches(['\r', '\n']).is_char_boundary(point.byte)
            };
            if range.start >= range.end || !valid(range.start) || !valid(range.end) {
                return false;
            }
        }
        *self.range_highlight.lock().unwrap() = range.map(|range| (expected_revision, range));
        true
    }

    fn range_highlight(&self) -> Option<EditorRange> {
        let mut highlight = self.range_highlight.lock().unwrap();
        if highlight.is_some_and(|(rev, _)| rev != self.revision()) {
            *highlight = None;
        }
        highlight.map(|(_, range)| range)
    }

    /// PLAN-701 供②a: programmatic cursor placement (session restore /
    /// goto-line). 0-based `line` and `char_col` — the SAME convention as
    /// the read side [`Self::cursor_info`] (downstream SyncCursor persists
    /// 1-based and converts at its own boundary). Out-of-range line/col
    /// clamp to the nearest valid position (mirrors the rewrite-side clamp);
    /// any selection is dropped (`Selection::None`, same as rewrite). The
    /// placement does not republish on_cursor — the next widget event flow
    /// (or the caller's own read) observes the new position.
    pub fn set_cursor_position(&self, line: usize, char_col: usize) {
        // PLAN-728: a jump outside the materialized window re-materializes
        // around the target line first, then rebases the target into the
        // window's coordinate system (cursor rows are window-relative).
        let mut line = line;
        if self.is_paged() {
            let (base_line, win_lines) = {
                let paged = self.paged.lock().unwrap();
                let st = paged.as_ref().expect("is_paged");
                let win_lines = self.editor_lock().with_buffer(|b| b.lines.len());
                (st.base_line, win_lines)
            };
            if line < base_line || line >= base_line + win_lines {
                let base = with_font_system(|fs| self.rewindow_to_line(line, fs));
                line -= base;
                self.mark_external_dirty();
            }
        }
        let mut editor = self.editor_lock();
        let cursor = {
            let (line, index) = editor.with_buffer(|b| {
                let line = line.min(b.lines.len().saturating_sub(1));
                let text = b.lines.get(line).map(|l| l.text()).unwrap_or("");
                let mut index = text.len();
                for (ci, (bo, _)) in text.char_indices().enumerate() {
                    if ci >= char_col {
                        index = bo;
                        break;
                    }
                }
                (line, index)
            });
            Cursor::new(line, index)
        };
        editor.set_selection(Selection::None);
        editor.set_cursor(cursor);
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    /// PLAN-049: unique monotonic generation for this core instance.
    pub fn instance_gen(&self) -> u64 {
        self.instance_gen
    }

    /// PLAN-049: whether this editor instance has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    /// PLAN-049: mark this core disposed and drop any pending reveal requests.
    pub fn mark_disposed(&self) {
        self.disposed.store(true, Ordering::Release);
        self.reset_ape_paint();
        ape::forget_lsp_document(self.key());
        *self.pending_reveal.lock().unwrap() = None;
        *self.caret_follow.lock().unwrap() = None;
    }

    /// PLAN-049: true once a non-zero viewport has been measured and the
    /// instance has not been disposed.
    pub fn is_mounted(&self) -> bool {
        !self.is_disposed() && self.layout_info.lock().unwrap().viewport_h > 0.0
    }

    /// PLAN-049: record a manual user scroll, cancelling any pending deferred
    /// reveal so late programmatic scrolling never fights the user.
    pub fn notify_user_scroll(&self) {
        self.user_scroll_epoch.fetch_add(1, Ordering::AcqRel);
        *self.pending_reveal.lock().unwrap() = None;
        *self.caret_follow.lock().unwrap() = None;
    }

    pub fn user_scroll_epoch(&self) -> u64 {
        self.user_scroll_epoch.load(Ordering::Acquire)
    }

    /// Clamp an `EditorPosition` (0-based line, UTF-8 byte offset within line)
    /// to a valid UTF-8 char boundary inside the current buffer.
    fn clamp_position_in_buffer(b: &Buffer, pos: EditorPosition) -> Cursor {
        if b.lines.is_empty() {
            return Cursor::new(0, 0);
        }
        let line = pos.line.min(b.lines.len() - 1);
        let text = b.lines.get(line).map(|l| l.text()).unwrap_or("");
        let mut byte = pos.byte.min(text.len());
        while byte > 0 && !text.is_char_boundary(byte) {
            byte -= 1;
        }
        Cursor::new(line, byte)
    }

    /// PLAN-049: set directional selection `(anchor, focus)`, preserving
    /// backward direction (`anchor > focus`) and safely clamping when the
    /// document has shrunk. Returns `false` if disposed.
    pub fn set_selection_directional(&self, anchor: EditorPosition, focus: EditorPosition) -> bool {
        if self.is_disposed() {
            return false;
        }
        let base = self.paged.lock().unwrap().as_ref().map_or(0, |w| w.base_line);
        let rel_anchor = EditorPosition {
            line: anchor.line.saturating_sub(base),
            byte: anchor.byte,
        };
        let rel_focus = EditorPosition {
            line: focus.line.saturating_sub(base),
            byte: focus.byte,
        };
        let mut editor = self.editor_lock();
        let (anchor_c, focus_c) = editor.with_buffer(|b| {
            (
                Self::clamp_position_in_buffer(b, rel_anchor),
                Self::clamp_position_in_buffer(b, rel_focus),
            )
        });
        editor.set_cursor(focus_c);
        if anchor_c.line == focus_c.line && anchor_c.index == focus_c.index {
            editor.set_selection(Selection::None);
        } else {
            editor.set_selection(Selection::Normal(anchor_c));
        }
        true
    }

    /// PLAN-049: read directional selection (`anchor` and `focus`), preserving
    /// backward direction (`anchor > focus`). Returns `None` if disposed.
    pub fn directional_selection(&self) -> Option<DirectionalSelection> {
        if self.is_disposed() {
            return None;
        }
        let base = self.paged.lock().unwrap().as_ref().map_or(0, |w| w.base_line);
        let editor = self.editor_lock();
        let focus = editor.cursor();
        let anchor = match editor.selection() {
            Selection::Normal(a) | Selection::Line(a) | Selection::Word(a) => a,
            Selection::None => focus,
        };
        Some(DirectionalSelection {
            anchor: EditorPosition {
                line: base + anchor.line,
                byte: anchor.index,
            },
            focus: EditorPosition {
                line: base + focus.line,
                byte: focus.index,
            },
        })
    }

    fn actual_viewport_report(&self, status: RevealStatus) -> ViewportReport {
        let info = self.layout_info.lock().unwrap().clone();
        let lh = self.config.lock().unwrap().line_height().max(1.0);
        let visible_lines = if info.visible_lines > 0 {
            info.visible_lines
        } else if info.viewport_h > 0.0 {
            (info.viewport_h / lh).floor().max(1.0) as usize
        } else {
            0
        };
        let (first_visible_line, scroll_y) = self.editor_lock().with_buffer(|b| {
            let s = b.scroll();
            (s.line, s.line as f32 * lh + s.vertical)
        });
        ViewportReport {
            status,
            first_visible_line,
            scroll_y,
            visible_lines,
            revision: self.revision(),
            generation: self.instance_gen,
        }
    }

    /// PLAN-049: report the actual viewport state (`Disposed` / `Unmounted` / `Applied`).
    pub fn viewport_state(&self) -> ViewportReport {
        if self.is_disposed() {
            return self.actual_viewport_report(RevealStatus::Disposed);
        }
        if !self.is_mounted() {
            return self.actual_viewport_report(RevealStatus::Unmounted);
        }
        self.actual_viewport_report(RevealStatus::Applied)
    }

    /// PLAN-049: reveal `range` into the visible viewport and return the ACTUAL
    /// viewport state. Rejects disposed, stale (revision/generation mismatch),
    /// or unmounted instances without mutating scroll position.
    pub fn reveal_range(
        &self,
        range: EditorRange,
        expected_revision: Option<u64>,
        expected_gen: Option<u64>,
        font_system: &mut FontSystem,
    ) -> ViewportReport {
        if self.is_disposed() {
            return self.actual_viewport_report(RevealStatus::Disposed);
        }
        if expected_gen.is_some_and(|g| g != self.instance_gen)
            || expected_revision.is_some_and(|r| r != self.revision())
        {
            return self.actual_viewport_report(RevealStatus::Stale);
        }
        if !self.is_mounted() {
            return self.actual_viewport_report(RevealStatus::Unmounted);
        }
        let total_lines = self.doc.lock().unwrap().line_count().max(1);
        let target_line = range.start.line.min(total_lines - 1);
        self.unfold_line(target_line);

        let info = self.layout_info.lock().unwrap().clone();
        let lh = self.config.lock().unwrap().line_height().max(1.0);
        let visible_lines = if info.visible_lines > 0 {
            info.visible_lines
        } else {
            (info.viewport_h / lh).floor().max(1.0) as usize
        };

        let target_scroll_y = {
            let mut editor = self.editor_lock();
            editor.with_buffer_mut(|b| {
                let mut scroll = b.scroll();
                let max_first = b.lines.len().saturating_sub(1);
                let in_view = target_line >= scroll.line
                    && target_line < scroll.line.saturating_add(visible_lines.max(1));
                if !in_view {
                    let context_margin = (visible_lines / 3).min(4);
                    scroll.line = target_line.saturating_sub(context_margin).min(max_first);
                    scroll.vertical = 0.0;
                    b.set_scroll(scroll);
                    b.shape_until_scroll(font_system, false);
                    b.set_redraw(true);
                }
                let actual = b.scroll();
                actual.line as f32 * lh + actual.vertical
            })
        };
        self.request_caret_follow(target_scroll_y);
        self.actual_viewport_report(RevealStatus::Applied)
    }

    /// PLAN-049: queue a deferred reveal bound to revision, generation, and
    /// current `user_scroll_epoch`. A manual user scroll cancels it before apply.
    pub fn schedule_reveal(
        &self,
        range: EditorRange,
        expected_revision: u64,
        expected_gen: u64,
    ) -> RevealStatus {
        if self.is_disposed() {
            return RevealStatus::Disposed;
        }
        if expected_gen != self.instance_gen || expected_revision != self.revision() {
            return RevealStatus::Stale;
        }
        let epoch = self.user_scroll_epoch();
        *self.pending_reveal.lock().unwrap() = Some(PendingReveal {
            range,
            expected_revision,
            expected_gen,
            user_scroll_epoch: epoch,
        });
        if self.is_mounted() {
            RevealStatus::Applied
        } else {
            RevealStatus::Unmounted
        }
    }

    /// PLAN-049: apply a previously scheduled reveal if it has not been
    /// invalidated by disposal, user scroll, or revision/generation change.
    pub fn apply_pending_reveal(&self, font_system: &mut FontSystem) -> ViewportReport {
        if self.is_disposed() {
            *self.pending_reveal.lock().unwrap() = None;
            return self.actual_viewport_report(RevealStatus::Disposed);
        }
        let pending = match *self.pending_reveal.lock().unwrap() {
            Some(p) => p,
            None => return self.actual_viewport_report(RevealStatus::CancelledByUserScroll),
        };
        if pending.user_scroll_epoch != self.user_scroll_epoch() {
            *self.pending_reveal.lock().unwrap() = None;
            return self.actual_viewport_report(RevealStatus::CancelledByUserScroll);
        }
        if pending.expected_gen != self.instance_gen
            || pending.expected_revision != self.revision()
        {
            *self.pending_reveal.lock().unwrap() = None;
            return self.actual_viewport_report(RevealStatus::Stale);
        }
        if !self.is_mounted() {
            return self.actual_viewport_report(RevealStatus::Unmounted);
        }
        *self.pending_reveal.lock().unwrap() = None;
        self.reveal_range(
            pending.range,
            Some(pending.expected_revision),
            Some(pending.expected_gen),
            font_system,
        )
    }

    pub fn is_focused(&self) -> bool {
        self.focused.load(Ordering::Relaxed)
    }

    pub fn set_focused(&self, focused: bool) {
        self.focused.store(focused, Ordering::Relaxed);
    }

    /// Caret rectangle in widget-local coordinates (for the IME input-area
    /// request). Valid after the first render.
    pub fn caret_rect(&self) -> Option<Rect> {
        let info = self.layout_info.lock().unwrap().clone();
        info.caret
            .map(|c| Rect::new(info.text.x + c.x, info.text.y + c.y, c.w, c.h))
    }

    pub fn preedit(&self) -> Option<String> {
        self.preedit.lock().unwrap().clone()
    }

    /// Make sure the syntect highlight theme matches the semantic theme
    /// source (dark + accent). Cheap when nothing changed; on change the
    /// synthesized theme is registered under its stable name and the
    /// editor re-highlights.
    pub fn sync_syntax_theme(&self, dark: bool, accent: &str) {
        // PLAN-601 T-10: the key carries the ACTIVE theme id — switching
        // themes (set_theme / set_theme_composed + epoch invalidation)
        // produces a new key and the editor re-applies with theme-derived
        // bg/fg (active_code_theme).
        let theme_id = crate::ui::style::theme::theme_name();
        let name = highlight::theme_name(&theme_id, dark, accent);
        let mut applied = self.applied_theme.lock().unwrap();
        if applied.as_deref() == Some(name.as_str()) {
            return;
        }
        let theme = crate::ui::code_editor::theme::active_code_theme(dark, accent);
        highlight::register_theme(&name, theme.syntax_theme());
        self.editor_lock().update_theme(&name);
        *applied = Some(name);
    }

    pub fn scale(&self) -> f32 {
        *self.scale.lock().unwrap()
    }

    /// Set the regex search pattern ("" clears). Returns true when the
    /// pattern changed (the adapter should request a repaint). Invalid
    /// regexes clear highlighting and keep the pattern for the next edit.
    pub fn set_search(&self, pattern: &str) -> bool {
        self.search.lock().unwrap().set(pattern)
    }

    /// Current search pattern.

    /// Jump to the next regex match after the caret, selecting it and
    /// scrolling it into view (wraps around). Returns false when there is
    /// no active search or no match.
    ///
    /// Plan 673 T-05: the line scan runs over a ROPE SNAPSHOT taken before
    /// the editor lock — snapshot isolation (design §3.1) in a real path:
    /// the search reads a stable document while edits proceed, and never
    /// competes for the editor lock.
    pub fn find_next(&self, font_system: &mut FontSystem) -> bool {
        let regex = match self.search.lock().unwrap().regex.clone() {
            Some(r) => r,
            None => return false,
        };
        let snap = self.doc.lock().unwrap().snapshot();
        let mut editor = self.editor_lock();
        let start = editor.cursor();
        let line_count = snap.line_count();

        // (line, byte start, byte end) of the next match at-or-after the
        // caret, wrapping around the document.
        let mut found: Option<(usize, usize, usize)> = None;
        for offset in 0..=line_count {
            let line_i = (start.line + offset) % line_count.max(1);
            let text = snap.line(line_i).into_owned();
            let from = if offset == 0 { start.index } else { 0 };
            let hit = regex
                .find_iter(&text[from.min(text.len())..])
                .next()
                .map(|m| {
                    let s = from + m.start();
                    let e = from + m.end();
                    (line_i, s, e)
                });
            if let Some(hit) = hit {
                // On the wrap-around pass, stop before reaching the start
                // position again.
                found = Some(hit);
                break;
            }
        }
        let Some((line, s, e)) = found else {
            return false;
        };

        // PLAN-728: on a paged core the buffer holds a window — a match
        // outside it re-materializes the window around the match line
        // (rows are window-relative afterwards).
        let row = {
            let paged = self.paged.lock().unwrap();
            if let Some(st) = paged.as_ref() {
                let win_lines = editor.with_buffer(|b| b.lines.len());
                if line < st.base_line || line >= st.base_line + win_lines {
                    drop(editor);
                    drop(paged);
                    let base = with_font_system(|fs| self.rewindow_to_line(line, fs));
                    let mut editor = self.editor_lock();
                    editor.set_cursor(Cursor::new(line - base, e));
                    editor.set_selection(Selection::Normal(Cursor::new(line - base, s)));
                    drop(editor);
                    self.unfold_line(line);
                    let mut editor = self.editor_lock();
                    editor.with_buffer_mut(|b| {
                        let mut scroll = b.scroll();
                        let target = (line - base).saturating_sub(2);
                        if target < scroll.line || (line - base) >= scroll.line + 20 {
                            scroll.line = target;
                            b.set_scroll(scroll);
                        }
                        b.set_redraw(true);
                    });
                    return true;
                }
            }
            line
        };
        let line = row;

        editor.set_cursor(Cursor::new(line, e));
        editor.set_selection(Selection::Normal(Cursor::new(line, s)));
        // Plan 428 P4: a match inside a folded region reveals it — the
        // caret must never rest on an invisible line. `unfold_line`
        // re-locks the editor itself (fresh region discovery), so the
        // guard must be released here and re-taken for the scroll adjust.
        drop(editor);
        self.unfold_line(line);
        let mut editor = self.editor_lock();
        editor.with_buffer_mut(|b| {
            // Bring the matched line a few lines below the viewport top.
            let mut scroll = b.scroll();
            let target = line.saturating_sub(2);
            if target < scroll.line || line >= scroll.line + 20 {
                scroll.line = target;
                b.set_scroll(scroll);
            }
            b.set_redraw(true);
        });
        let _ = font_system;
        true
    }

    pub(crate) fn editor_lock(&self) -> EditorGuard<'_> {
        EditorGuard {
            inner: self.editor.lock().unwrap(),
        }
    }

    pub(crate) fn record_layout(&self, info: LayoutInfo) {
        *self.layout_info.lock().unwrap() = info;
    }
    pub(crate) fn gutter_width_cache(&self) -> (usize, f32) {
        *self.gutter_width_cache.lock().unwrap()
    }

    pub(crate) fn set_gutter_width_cache(&self, digits: usize, width: f32) {
        *self.gutter_width_cache.lock().unwrap() = (digits, width);
    }

    pub(crate) fn search_regex(&self) -> Option<regex::Regex> {
        self.search.lock().unwrap().regex.clone()
    }

    pub(crate) fn clear_search_session(&self) {
        *self.search_session.lock().unwrap() = None;
    }

    pub(crate) fn search_highlights_for_render(&self) -> Option<search::RenderHighlights> {
        let rev = self.revision();
        let guard = self.search_session.lock().unwrap();
        let session = guard.as_ref()?;
        if !session.is_valid_for(rev) || session.matches.is_empty() {
            return None;
        }
        Some(search::RenderHighlights {
            matches: session.matches.clone(),
            active_index: session.active_index,
            window_base: session.window_base,
        })
    }

    // ── Plan 428 P1: code folding ────────────────────────────────────────

    /// Toggle the fold at `line_0` (0-based). Returns `true` when the region
    /// is folded afterwards, `false` when unfolded or the line carries no
    /// foldable opener. Toggling is view state — no undo entry, no
    /// `text_changed` (revision untouched).
    pub fn fold_toggle(&self, line_0: usize) -> bool {
        // Region validity is computed FRESH (native callers may toggle
        // before any render stored a map); the render map only owns the
        // y-projection geometry.
        let map = self.fresh_fold_map();
        if map.region_at(line_0).is_none() {
            return false;
        }
        let mut folds = self.folds.lock().unwrap();
        if !folds.insert(line_0) {
            folds.remove(&line_0);
            false
        } else {
            true
        }
    }

    /// Regions + merged bodies computed from the CURRENT text (the render
    /// map may be stale or absent — natives and tests toggle headless).
    /// Plan 673 T-05: reads the rope (document source of truth) — O(n) line
    /// walk over rope slices without touching the editor lock.
    fn fresh_fold_map(&self) -> fold::FoldMap {
        let folded = self.folds.lock().unwrap().clone();
        let line_height = self.config.lock().unwrap().line_height();
        // PLAN-728: fold region discovery is a whole-document scan — on a
        // paged core that would fault every page of a gigabyte document
        // for a navigation nicety the downstream big-file mode already
        // skips. No regions, no folds (receipt note: fold UI on >50MB
        // docs rides the downstream S2 windowing consumer item).
        if self.is_paged() {
            return fold::FoldMap::build(Vec::new(), &BTreeSet::new(), line_height);
        }
        // PLAN-731 T-01: region scan retires to the revision-keyed cache —
        // only recompute when text actually changed (closure reads the
        // rope; owned line materialization only on the stale path).
        let regions = self.cached_fold_regions(|| {
            let doc = self.doc.lock().unwrap();
            let owned: Vec<String> = doc.lines().map(|l| l.into_owned()).collect();
            let texts: Vec<&str> = owned.iter().map(|s| s.as_str()).collect();
            fold::regions_from_texts(&texts)
        });
        fold::FoldMap::build(regions, &folded, line_height)
    }

    /// PLAN-731 T-01: revision-keyed fold region cache. Cache hit = clone of
    /// the small region vec (foldable opener lines only); miss (revision
    /// bumped by any text change) = `recompute` under the caller's own
    /// buffer/doc lock. 失效域=编辑行窄化载体：未编辑帧零重扫。
    pub fn cached_fold_regions(
        &self,
        recompute: impl FnOnce() -> Vec<fold::FoldRegion>,
    ) -> Vec<fold::FoldRegion> {
        let rev = self.revision.load(Ordering::Relaxed);
        if let Some((_, cached_rev, regions)) = self.ape_fold_regions.lock().unwrap().as_ref() {
            if *cached_rev == rev {
                return regions.clone();
            }
        }
        // Do not perform a second, whole-buffer brace scan while the parser
        // is preparing its first fold map or serving a bounded projection.
        if self.ape_paint.lock().unwrap().active() {
            return Vec::new();
        }
        let mut cache = self.fold_regions_cache.lock().unwrap();
        if let Some((cached_rev, regions)) = cache.as_ref() {
            if *cached_rev == rev {
                return regions.clone();
            }
        }
        let regions = recompute();
        *cache = Some((rev, regions.clone()));
        regions
    }

    /// Whether `line_0` currently opens a folded region.
    pub fn fold_is_folded(&self, line_0: usize) -> bool {
        self.folds.lock().unwrap().contains(&line_0)
    }

    /// Unfold every region whose body contains `line_0` (P4 auto-expand:
    /// cursor or search landing inside a hidden range reveals it).
    /// Returns `true` when anything was unfolded.
    pub fn unfold_line(&self, line_0: usize) -> bool {
        let map = self.fresh_fold_map();
        let Some((a, b)) = map.hidden_range_containing(line_0) else {
            return false;
        };
        // The hidden range body [a, b] may merge several folded regions
        // (nested folds); drop every opener whose body intersects it.
        let mut folds = self.folds.lock().unwrap();
        let before = folds.len();
        folds.retain(|opener| {
            map.region_at(*opener)
                .map(|r| r.end < a || r.opener + 1 > b)
                .unwrap_or(true)
        });
        folds.len() != before
    }

    /// Plan 428 P4: reveal any fold hiding the caret's line (keyboard
    /// motion can walk into a folded body; the caret must never rest on an
    /// invisible line). Merges a repaint request into `out` when it fires.
    pub(crate) fn auto_unfold_at_cursor(&self, out: &mut CoreOutput) {
        let line = self.editor_lock().cursor().line;
        if self.unfold_line(line) {
            out.request_redraw = true;
        }
    }

    /// Number of lines currently hidden by folding (tests / MCP assertions).
    pub fn fold_hidden_count(&self) -> usize {
        self.fresh_fold_map().hidden_count()
    }

    /// The fold map snapshot from the last render (hit testing).
    pub(crate) fn fold_map_snapshot(&self) -> Arc<fold::FoldMap> {
        self.fold_map.lock().unwrap().clone()
    }

    /// Currently folded opener lines (render builds the map from these).
    pub(crate) fn folded_openers(&self) -> BTreeSet<usize> {
        self.folds.lock().unwrap().clone()
    }

    /// Render-side update: store the freshly computed map and prune fold
    /// openers that are no longer valid foldable lines (text changed under
    /// them). Returns the number of hidden lines for the cache key.
    pub(crate) fn set_fold_map(&self, map: fold::FoldMap) -> usize {
        let hidden = map.hidden_count();
        {
            let mut folds = self.folds.lock().unwrap();
            folds.retain(|opener| map.region_at(*opener).is_some());
        }
        *self.fold_map.lock().unwrap() = Arc::new(map);
        hidden
    }

    // ── input handling ───────────────────────────────────────────────────

    /// Feed one backend-neutral input. The caller owns the font system
    /// guard (single UI-thread lock discipline: editor lock is taken inside,
    /// never the font system lock re-entrantly).
    pub fn handle_input(
        &self,
        font_system: &mut FontSystem,
        input: EditorInput,
        clipboard: &mut dyn EditorClipboard,
    ) -> CoreOutput {
        match input {
            EditorInput::FocusGained => {
                self.focused.store(true, Ordering::Relaxed);
                CoreOutput {
                    request_redraw: true,
                    ..CoreOutput::default()
                }
            }
            EditorInput::FocusLost => {
                self.focused.store(false, Ordering::Relaxed);
                *self.preedit.lock().unwrap() = None;
                *self.drag.lock().unwrap() = Drag::None;
                CoreOutput {
                    request_redraw: true,
                    ..CoreOutput::default()
                }
            }
            EditorInput::Rescaled(f) => {
                *self.scale.lock().unwrap() = f;
                CoreOutput::default()
            }
            EditorInput::ModifiersChanged(m) => {
                // Track the shift anchor: pressing shift marks the current
                // caret as the selection anchor; releasing clears it.
                let mut anchor = self.shift_anchor.lock().unwrap();
                if m.shift && !anchor.is_some() {
                    *anchor = Some(self.editor_lock().cursor());
                } else if !m.shift {
                    *anchor = None;
                }
                *self.modifiers.lock().unwrap() = m;
                CoreOutput::default()
            }
            EditorInput::KeyReleased => CoreOutput::default(),

            EditorInput::KeyPressed {
                key,
                text,
                modifiers,
            } => {
                *self.modifiers.lock().unwrap() = modifiers;
                if !self.focused.load(Ordering::Relaxed) {
                    return CoreOutput::default();
                }
                let mut out = self.handle_key(font_system, key, text, modifiers, clipboard);
                // Plan 428 P4: arrow/edit motion may walk the caret into a
                // folded body — reveal it before the frame paints.
                self.auto_unfold_at_cursor(&mut out);
                out
            }

            EditorInput::MousePressed { button, x, y } => {
                self.handle_mouse_press(font_system, button, x, y)
            }
            EditorInput::MouseReleased { button } => {
                *self.drag.lock().unwrap() = Drag::None;
                if button == EditorButton::Left || button == EditorButton::Right {
                    CoreOutput::default().captured()
                } else {
                    CoreOutput::default()
                }
            }
            EditorInput::MouseMoved { x, y } => self.handle_mouse_move(font_system, x, y),
            EditorInput::WheelScrolled { dx, dy, shift } => {
                self.handle_wheel(font_system, dx, dy, shift).captured()
            }

            EditorInput::ImeOpened => CoreOutput {
                request_redraw: true,
                ..CoreOutput::default()
            },
            EditorInput::ImePreedit(p) => {
                *self.preedit.lock().unwrap() = if p.is_empty() { None } else { Some(p) };
                CoreOutput {
                    request_redraw: true,
                    ..CoreOutput::default()
                }
                .captured()
            }
            EditorInput::ImeCommit(content) => {
                *self.preedit.lock().unwrap() = None;
                // Plan 673 §4.3: IME commits are typed edits — same stream.
                // PLAN-089: readonly viewer swallows them (no buffer change).
                if self.is_readonly() {
                    return CoreOutput::default();
                }
                if content.is_empty() {
                    return CoreOutput {
                        request_redraw: true,
                        ..CoreOutput::default()
                    }
                    .captured();
                }
                let old = self.edit_baseline();
                let mut editor = self.editor_lock();
                let caret = editor.cursor();
                let selection = editor.selection();
                // Close any pending Vi insert group. The deletion of the
                // selected text and the committed string are one change.
                let _ = editor.finish_change();
                editor.start_change();
                editor.insert_string(&content, None);
                let _ = editor.finish_change();
                self.bump_after_edit();
                editor.inner.ime_selection = (!matches!(selection, Selection::None)).then_some(
                    ImeSelectionUndo {
                        revision: self.revision(),
                        undone: false,
                        caret,
                        selection,
                    },
                );
                drop(editor);
                self.push_delta_from_texts(&old, &self.buffer_text());
                CoreOutput {
                    text_changed: true,
                    cursor_changed: true,
                    ..CoreOutput::default()
                }
                .captured()
            }
            EditorInput::ImeClosed => {
                *self.preedit.lock().unwrap() = None;
                CoreOutput {
                    request_redraw: true,
                    ..CoreOutput::default()
                }
                .captured()
            }
        }
    }

    /// Plan 673 §4.3 三来源同流: typed keys join the same delta queue as
    /// agent writes and set_text. Wraps `handle_key_inner` with a
    /// before/after text snapshot, deriving one minimal interval delta per
    /// actual mutation. Pure motions/selection keys skip the O(N) read
    /// (`key_may_mutate`). Text comparison filters out no-op edit commands.
    fn handle_key(
        &self,
        font_system: &mut FontSystem,
        key: EditorKey,
        text: Option<String>,
        modifiers: EditorModifiers,
        clipboard: &mut dyn EditorClipboard,
    ) -> CoreOutput {
        // PLAN-089(musk T-09): readonly viewer — mutating keys are swallowed
        // at the door; motions/selection/copy/scroll still reach
        // `handle_key_inner` (the mutate classifier below is the exact
        // complement).
        if self.is_readonly() && Self::key_may_mutate(&key, text.as_deref(), modifiers) {
            return CoreOutput::default();
        }
        if !Self::key_may_mutate(&key, text.as_deref(), modifiers) {
            return self.handle_key_inner(font_system, key, text, modifiers, clipboard);
        }
        let old = self.edit_baseline();
        let out = self.handle_key_inner(font_system, key, text, modifiers, clipboard);
        self.push_delta_from_texts(&old, &self.buffer_text());
        out
    }

    /// Whether a key event can mutate the buffer text — motions, selection
    /// and scroll inputs are excluded (delta snapshot skipped).
    fn key_may_mutate(key: &EditorKey, text: Option<&str>, modifiers: EditorModifiers) -> bool {
        // These map to buffer-mutating actions REGARDLESS of modifiers — the
        // action mapping below ignores modifiers for them (Ctrl+Backspace/
        // Delete = word delete, Ctrl+Enter still inserts a newline). T-05:
        // an over-strict gate here desyncs the rope (the document source of
        // truth) from the buffer, since text() now reads the rope.
        match key {
            EditorKey::Enter | EditorKey::Backspace | EditorKey::Delete => return true,
            _ => {}
        }
        if modifiers.control() || modifiers.alt() || modifiers.logo {
            // Only the X/V/Z/Y chords mutate (cut/paste/undo/redo); C/A are
            // copy/select-all and unhandled chords bubble out.
            return matches!(
                key,
                EditorKey::Char('x' | 'X' | 'v' | 'V' | 'z' | 'Z' | 'y' | 'Y')
            );
        }
        match key {
            // Ctrl/Alt+Tab bubbles without an action (early return inside).
            EditorKey::Tab => true,
            EditorKey::Char(c) => !c.is_control(),
            // Non-character keys mutate only when carrying a text payload
            // (the Char/Other arm inserts it).
            EditorKey::Other(_) => text
                .map(|t| !t.is_empty() && !t.chars().any(|c| c.is_control()))
                .unwrap_or(false),
            _ => false,
        }
    }

    /// PLAN-043: the line ending a new line inherits — the current line's
    /// own ending; on the last line (no ending) the previous line's; with no
    /// sample at all LF.
    fn adjacent_ending(&self) -> String {
        let editor = self.editor_lock();
        Self::adjacent_ending_of(&*editor)
    }

    fn adjacent_ending_of(editor: &ViEditor<'static, 'static>) -> String {
        let line_i = editor.cursor().line;
        editor.with_buffer(|b| {
            let ending = |i: usize| {
                b.lines
                    .get(i)
                    .map(|l| l.ending())
                    .unwrap_or(cosmic_text::LineEnding::None)
            };
            let own = ending(line_i);
            if own != cosmic_text::LineEnding::None {
                return own.as_str().to_owned();
            }
            if line_i > 0 {
                let previous = ending(line_i - 1);
                if previous != cosmic_text::LineEnding::None {
                    return previous.as_str().to_owned();
                }
            }
            "\n".to_owned()
        })
    }

    /// PLAN-048: raw-source Markdown/AutoDown list & blockquote Enter rules.
    /// Returns `Some((replace_from_col, replace_to_col, inserted))` when a
    /// list/task/quote prefix should be continued or exited on Enter, or `None`
    /// when inside a fenced code block or on a regular line.
    fn compute_markdown_source_enter(
        lines_before: &[&str],
        current_line: &str,
        col: usize,
        line_break: &str,
    ) -> Option<(usize, usize, String)> {
        // 1. Check whether `lines_before` leaves an unclosed fenced code block.
        let mut fence_char: Option<u8> = None;
        let mut fence_len: usize = 0;
        fn parse_fence(line: &str) -> Option<(u8, usize, &str)> {
            let bytes = line.as_bytes();
            let mut i = 0;
            while i < bytes.len() && i < 3 && bytes[i] == b' ' {
                i += 1;
            }
            if i >= bytes.len() {
                return None;
            }
            let ch = bytes[i];
            if ch != b'`' && ch != b'~' {
                return None;
            }
            let start = i;
            while i < bytes.len() && bytes[i] == ch {
                i += 1;
            }
            let count = i - start;
            if count < 3 {
                return None;
            }
            Some((ch, count, &line[i..]))
        }
        for &prev in lines_before {
            if let Some(fc) = fence_char {
                if let Some((ch, count, rest)) = parse_fence(prev) {
                    if ch == fc && count >= fence_len && rest.bytes().all(|b| b == b' ' || b == b'\t') {
                        fence_char = None;
                        fence_len = 0;
                    }
                }
            } else if let Some((ch, count, rest)) = parse_fence(prev) {
                if ch == b'~' || !rest.contains('`') {
                    fence_char = Some(ch);
                    fence_len = count;
                }
            }
        }
        if fence_char.is_some() || parse_fence(current_line).is_some() {
            return None;
        }

        // Thematic break (---, ***, - - -, etc.) is never a list item.
        let trimmed = current_line.trim();
        if trimmed.len() >= 3 {
            let mut chars = trimmed.chars().filter(|c| !c.is_whitespace());
            if let Some(first) = chars.next() {
                if matches!(first, '-' | '*' | '_') {
                    let count = 1 + chars.clone().take_while(|&c| c == first).count();
                    let all_same = chars.all(|c| c == first);
                    if all_same && count >= 3 {
                        return None;
                    }
                }
            }
        }

        let bytes = current_line.as_bytes();
        let len = bytes.len();
        let mut i = 0;
        while i < len && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        let indent = &current_line[..i];

        // 2. Blockquote: one or more `>` markers (e.g. `> `, `> > `).
        if i < len && bytes[i] == b'>' {
            let mut p = i;
            while p < len {
                let mut q = p;
                while q < len && (bytes[q] == b' ' || bytes[q] == b'\t') {
                    q += 1;
                }
                if q < len && bytes[q] == b'>' {
                    p = q + 1;
                    if p < len && (bytes[p] == b' ' || bytes[p] == b'\t') {
                        p += 1;
                    }
                } else {
                    break;
                }
            }
            if col < p {
                return None;
            }
            let content = &current_line[p..];
            if content.trim().is_empty() {
                return Some((0, len, String::new()));
            }
            let raw_prefix = &current_line[..p];
            let next_prefix = if raw_prefix.ends_with(' ') || raw_prefix.ends_with('\t') {
                raw_prefix.to_owned()
            } else {
                format!("{raw_prefix} ")
            };
            return Some((col, col, format!("{line_break}{next_prefix}")));
        }

        // 3. Task list & Unordered list: `- `, `* `, `+ ` (and `- [ ] ` / `- [x] `).
        if i < len && matches!(bytes[i], b'-' | b'*' | b'+') {
            let bullet = bytes[i] as char;
            let mut sp1_end = i + 1;
            while sp1_end < len && (bytes[sp1_end] == b' ' || bytes[sp1_end] == b'\t') {
                sp1_end += 1;
            }
            if sp1_end > i + 1 {
                let sp1 = &current_line[i + 1..sp1_end];
                // Task list: `[ ]` / `[x]` / `[X]`
                if sp1_end + 3 <= len
                    && bytes[sp1_end] == b'['
                    && matches!(bytes[sp1_end + 1], b' ' | b'x' | b'X')
                    && bytes[sp1_end + 2] == b']'
                {
                    let after_box = sp1_end + 3;
                    let mut sp2_end = after_box;
                    while sp2_end < len && (bytes[sp2_end] == b' ' || bytes[sp2_end] == b'\t') {
                        sp2_end += 1;
                    }
                    // Valid task item if followed by space/tab or at end of line.
                    if sp2_end > after_box || after_box == len {
                        if col < sp2_end {
                            return None;
                        }
                        let content = &current_line[sp2_end..];
                        if content.trim().is_empty() {
                            return Some((0, len, String::new()));
                        }
                        let sp2 = if sp2_end > after_box {
                            &current_line[after_box..sp2_end]
                        } else {
                            " "
                        };
                        return Some((
                            col,
                            col,
                            format!("{line_break}{indent}{bullet}{sp1}[ ]{sp2}"),
                        ));
                    }
                }

                // Plain unordered list item.
                if col < sp1_end {
                    return None;
                }
                let content = &current_line[sp1_end..];
                if content.trim().is_empty() {
                    return Some((0, len, String::new()));
                }
                return Some((col, col, format!("{line_break}{indent}{bullet}{sp1}")));
            }
        }

        // 4. Ordered list: `1. ` / `1) `.
        if i < len && bytes[i].is_ascii_digit() {
            let num_start = i;
            let mut num_end = i;
            while num_end < len && bytes[num_end].is_ascii_digit() {
                num_end += 1;
            }
            if num_end < len && matches!(bytes[num_end], b'.' | b')') {
                let delim = bytes[num_end] as char;
                let mut sp_end = num_end + 1;
                while sp_end < len && (bytes[sp_end] == b' ' || bytes[sp_end] == b'\t') {
                    sp_end += 1;
                }
                if sp_end > num_end + 1 {
                    if col < sp_end {
                        return None;
                    }
                    let content = &current_line[sp_end..];
                    if content.trim().is_empty() {
                        return Some((0, len, String::new()));
                    }
                    if let Ok(n) = current_line[num_start..num_end].parse::<u64>() {
                        let sp = &current_line[num_end + 1..sp_end];
                        let next_n = n.saturating_add(1);
                        return Some((
                            col,
                            col,
                            format!("{line_break}{indent}{next_n}{delim}{sp}"),
                        ));
                    }
                }
            }
        }

        None
    }

    /// PLAN-043 / PLAN-048: split the line at the caret with
    /// [`Self::adjacent_ending`] and apply Markdown/AutoDown list & blockquote
    /// continuation when editing Markdown/AutoDown source (falling back to
    /// leading space/tab indentation). The whole edit is one change group so
    /// one undo restores the exact prior bytes.
    fn insert_newline(&self) {
        let is_md = matches!(
            self.config().lang.to_ascii_lowercase().as_str(),
            "markdown" | "md" | "autodown" | "ad"
        );
        let mut editor = self.editor_lock();
        let had_selection = editor.selection_bounds().is_some();
        let _ = editor.finish_change();
        editor.start_change();
        if had_selection {
            editor.delete_selection();
        }
        let line_break = Self::adjacent_ending_of(&*editor);
        let at = editor.cursor();

        if is_md && !had_selection {
            let md_edit = editor.with_buffer(|b| {
                let current_line = b.lines.get(at.line).map(|l| l.text())?;
                let before: Vec<&str> = b.lines[..at.line].iter().map(|l| l.text()).collect();
                Self::compute_markdown_source_enter(&before, current_line, at.index, &line_break)
            });
            if let Some((from_col, to_col, inserted)) = md_edit {
                if from_col != to_col {
                    editor.set_cursor(Cursor::new(at.line, from_col));
                    editor.set_selection(Selection::Normal(Cursor::new(at.line, to_col)));
                    editor.delete_selection();
                }
                let cursor = if inserted.is_empty() {
                    Cursor::new(at.line, from_col)
                } else {
                    editor.insert_at(Cursor::new(at.line, from_col), &inserted, None)
                };
                editor.set_cursor(cursor);
                let _ = editor.finish_change();
                return;
            }
        }

        let indent = editor.with_buffer(|b| {
            b.lines
                .get(editor.cursor().line)
                .map(|l| l.text())
                .unwrap_or("")
                .chars()
                .take_while(|c| matches!(c, ' ' | '\t'))
                .collect::<String>()
        });
        let mut inserted = line_break;
        inserted.push_str(&indent);
        let cursor = editor.insert_at(at, &inserted, None);
        editor.set_cursor(cursor);
        let _ = editor.finish_change();
    }

    /// PLAN-043: a pasted block takes the adjacent line ending (its new
    /// lines inherit it); text without a line break is inserted as typed.
    fn normalize_pasted(&self, text: &str) -> String {
        if !text.contains(['\n', '\r']) {
            return text.to_owned();
        }
        let lf = text.replace("\r\n", "\n").replace('\r', "\n");
        let target = self.adjacent_ending();
        if target == "\n" {
            lf
        } else {
            lf.replace('\n', &target)
        }
    }

    /// PLAN-043: the selection with each line's real ending (cosmic-text's
    /// `copy_selection` joins a multi-line selection with "\n").
    fn selection_text_exact(editor: &ViEditor<'static, 'static>) -> Option<String> {
        let (start, end) = editor.selection_bounds()?;
        editor.with_buffer(|b| {
            let line_text =
                |i: usize| b.lines.get(i).map(|l| l.text()).unwrap_or("");
            let ending = |i: usize| {
                b.lines
                    .get(i)
                    .map(|l| l.ending())
                    .unwrap_or(cosmic_text::LineEnding::None)
                    .as_str()
            };
            let mut out = String::new();
            if start.line == end.line {
                out.push_str(&line_text(start.line)[start.index..end.index]);
                return Some(out);
            }
            out.push_str(&line_text(start.line)[start.index..]);
            out.push_str(ending(start.line));
            for i in start.line + 1..end.line {
                out.push_str(line_text(i));
                out.push_str(ending(i));
            }
            out.push_str(&line_text(end.line)[..end.index]);
            Some(out)
        })
    }

    fn handle_key_inner(
        &self,
        font_system: &mut FontSystem,
        key: EditorKey,
        text: Option<String>,
        modifiers: EditorModifiers,
        clipboard: &mut dyn EditorClipboard,
    ) -> CoreOutput {
        // Clipboard / history shortcuts first (work in both passthrough and
        // vi modes; the vi parser gets the raw keys for everything else).
        // Non-character ctrl combos (Ctrl+Backspace/Delete, Ctrl+arrows)
        // fall through to the regular mapping below.
        if modifiers.control() {
            if let EditorKey::Char(c) = &key {
                let out = match c {
                    'c' | 'C' => {
                        if let Some(selection) = Self::selection_text_exact(&*self.editor_lock()) {
                            clipboard.write(&selection);
                        }
                        CoreOutput::default()
                    }
                    'x' | 'X' => {
                        let mut editor = self.editor_lock();
                        if let Some(selection) = Self::selection_text_exact(&*editor) {
                            if !clipboard.write(&selection) {
                                return CoreOutput::default().captured();
                            }
                            editor.action(font_system, Action::Backspace);
                            drop(editor);
                            self.bump_after_edit();
                            CoreOutput {
                                text_changed: true,
                                cursor_changed: true,
                                ..CoreOutput::default()
                            }
                        } else {
                            CoreOutput::default()
                        }
                    }
                    'v' | 'V' => {
                        if let Some(contents) = clipboard.read() {
                            let contents = self.normalize_pasted(&contents);
                            // PLAN-043 / PLAN-048: flush prior group and wrap
                            // paste in one change group so one undo reverts it.
                            let mut editor = self.editor_lock();
                            let _ = editor.finish_change();
                            editor.start_change();
                            editor.insert_string(&contents, None);
                            let _ = editor.finish_change();
                            drop(editor);
                            self.bump_after_edit();
                            CoreOutput {
                                text_changed: true,
                                cursor_changed: true,
                                ..CoreOutput::default()
                            }
                        } else {
                            CoreOutput::default()
                        }
                    }
                    'z' | 'Z' => {
                        self.move_history(modifiers.shift);
                        CoreOutput {
                            text_changed: true,
                            cursor_changed: true,
                            ..CoreOutput::default()
                        }
                    }
                    'y' | 'Y' => {
                        self.move_history(true);
                        CoreOutput {
                            text_changed: true,
                            cursor_changed: true,
                            ..CoreOutput::default()
                        }
                    }
                    'a' | 'A' => {
                        let mut editor = self.editor_lock();
                        let end = editor.with_buffer(|b| {
                            Cursor::new(
                                b.lines.len().saturating_sub(1),
                                b.lines.last().map(|l| l.text().len()).unwrap_or(0),
                            )
                        });
                        editor.set_cursor(Cursor::new(0, 0));
                        editor.set_selection(Selection::Normal(end));
                        CoreOutput {
                            cursor_changed: true,
                            ..CoreOutput::default()
                        }
                    }
                    // Unhandled ctrl+letters must BUBBLE: the app-level
                    // shortcut layer (action-config fallback, Plan 418 P2-4)
                    // only receives uncaptured events — force-capturing here
                    // would eat shortcuts like Ctrl+J/Ctrl+D/Ctrl+S whenever
                    // the editor holds focus (same principle as Ctrl+Tab
                    // bubbling below).
                    _ => return CoreOutput::default(),
                };
                return out.captured();
            }
        }

        let motion = match key {
            EditorKey::Left => Some(Motion::Left),
            EditorKey::Right => Some(Motion::Right),
            EditorKey::Up => Some(Motion::Up),
            EditorKey::Down => Some(Motion::Down),
            EditorKey::Home => Some(Motion::Home),
            EditorKey::End => Some(Motion::End),
            EditorKey::PageUp => Some(Motion::PageUp),
            EditorKey::PageDown => Some(Motion::PageDown),
            _ => None,
        };
        if let Some(motion) = motion {
            self.apply_motion(font_system, motion, modifiers);
            return CoreOutput {
                cursor_changed: true,
                ..CoreOutput::default()
            }
            .captured();
        }

        let action = match key {
            EditorKey::Escape => {
                // PLAN-035: in passthrough mode (vi off) with no active IME
                // preedit, let Escape bubble to the app layer so it closes
                // the topmost overlay (Goto / Find / Diff).
                if !self.config().vi && self.preedit.lock().unwrap().is_none() {
                    return CoreOutput::default();
                }
                Action::Escape
            }
            EditorKey::Tab => {
                if modifiers.control() || modifiers.alt() {
                    return CoreOutput::default();
                }
                if modifiers.shift {
                    Action::Unindent
                } else {
                    Action::Indent
                }
            }
            EditorKey::Backspace => {
                // Ctrl+Backspace: delete the word behind the caret.
                if modifiers.control() {
                    self.select_word_before(font_system, Motion::PreviousWord);
                }
                Action::Backspace
            }
            EditorKey::Delete => {
                if modifiers.control() {
                    self.select_word_after(font_system, Motion::NextWord);
                }
                Action::Delete
            }
            // Motions were handled above; anything else unexpected is a no-op.
            EditorKey::Left
            | EditorKey::Right
            | EditorKey::Up
            | EditorKey::Down
            | EditorKey::Home
            | EditorKey::End
            | EditorKey::PageUp
            | EditorKey::PageDown => return CoreOutput::default(),
            // PLAN-043: Enter splits the line with the adjacent line ending
            // (a CRLF file stays CRLF) instead of cosmic-text's "\n".
            EditorKey::Enter => {
                self.insert_newline();
                return CoreOutput {
                    text_changed: true,
                    cursor_changed: true,
                    ..CoreOutput::default()
                }
                .captured();
            }
            EditorKey::Char(_) | EditorKey::Other(_) => {
                // Plain text input only without chord modifiers (matches
                // upstream text_editor and cosmic-edit).
                if modifiers.logo || modifiers.control || modifiers.alt {
                    return CoreOutput::default();
                }
                if let Some(text) = text.filter(|t| !t.is_empty()) {
                    if text.chars().any(|c| c.is_control()) {
                        return CoreOutput::default();
                    }
                    let mut editor = self.editor_lock();
                    for c in text.chars() {
                        editor.action(font_system, Action::Insert(c));
                    }
                    drop(editor);
                    self.bump_after_edit();
                    return CoreOutput {
                        text_changed: true,
                        cursor_changed: true,
                        ..CoreOutput::default()
                    }
                    .captured();
                }
                // Fallback: some platforms/layouts deliver plain characters
                // as Key::Char without a `text` payload (e.g. Windows with the
                // IME context disabled). Insert the character directly — but
                // only while no IME composition is active, or the raw letters
                // would double up with the committed text.
                if self.preedit.lock().unwrap().is_none() {
                    if let EditorKey::Char(c) = key {
                        if !c.is_control() {
                            let mut editor = self.editor_lock();
                            editor.action(font_system, Action::Insert(c));
                            drop(editor);
                            self.bump_after_edit();
                            return CoreOutput {
                                text_changed: true,
                                cursor_changed: true,
                                ..CoreOutput::default()
                            }
                            .captured();
                        }
                    }
                }
                return CoreOutput::default();
            }
        };

        let mut editor = self.editor_lock();
        editor.action(font_system, action);
        drop(editor);
        self.bump_after_edit();
        CoreOutput {
            text_changed: true,
            cursor_changed: true,
            ..CoreOutput::default()
        }
        .captured()
    }

    /// Cursor motion with Ctrl word/buffer jumps and Shift selection
    /// (anchored by the shift-anchor tracked on modifier changes).
    fn apply_motion(
        &self,
        font_system: &mut FontSystem,
        motion: Motion,
        modifiers: EditorModifiers,
    ) {
        let motion = match (motion, modifiers.control()) {
            (Motion::Left, true) => Motion::LeftWord,
            (Motion::Right, true) => Motion::RightWord,
            (Motion::Home, true) => Motion::BufferStart,
            (Motion::End, true) => Motion::BufferEnd,
            (m, _) => m,
        };
        let mut editor = self.editor_lock();
        if modifiers.shift {
            if matches!(editor.selection(), Selection::None) {
                let anchor = self
                    .shift_anchor
                    .lock()
                    .unwrap()
                    .unwrap_or_else(|| editor.cursor());
                editor.set_selection(Selection::Normal(anchor));
            }
        } else if !matches!(editor.selection(), Selection::None) {
            editor.set_selection(Selection::None);
        }
        editor.action(font_system, Action::Motion(motion));
    }

    /// Select from the caret to the previous word boundary (for
    /// Ctrl+Backspace, which then deletes the selection).
    fn select_word_before(&self, font_system: &mut FontSystem, motion: Motion) {
        let mut editor = self.editor_lock();
        let caret = editor.cursor();
        editor.set_selection(Selection::Normal(caret));
        editor.action(font_system, Action::Motion(motion));
    }

    /// Select from the caret to the next word boundary (Ctrl+Delete).
    fn select_word_after(&self, font_system: &mut FontSystem, motion: Motion) {
        let mut editor = self.editor_lock();
        let caret = editor.cursor();
        editor.set_selection(Selection::Normal(caret));
        editor.action(font_system, Action::Motion(motion));
    }

    fn handle_mouse_press(
        &self,
        font_system: &mut FontSystem,
        button: EditorButton,
        x: f32,
        y: f32,
    ) -> CoreOutput {
        let info = self.layout_info.lock().unwrap().clone();

        if !Rect::new(0.0, 0.0, info.viewport_w, info.viewport_h)
            .contains(super::draw::Pt::new(x, y))
        {
            // Click outside the widget unfocuses (cosmic-edit behavior).
            self.focused.store(false, Ordering::Relaxed);
            return CoreOutput {
                request_redraw: true,
                ..CoreOutput::default()
            };
        }
        self.focused.store(true, Ordering::Relaxed);
        let mut out = CoreOutput {
            request_redraw: true,
            ..CoreOutput::default()
        };

        match button {
            EditorButton::Right => {
                out.context_menu = Some((x, y));
                return out.captured();
            }
            EditorButton::Left => {}
            _ => return out,
        }

        // Scrollbar hit testing (on top of the buffer).
        if let Some(sb) = info.scrollbar_v {
            if sb.contains(super::draw::Pt::new(x, y)) {
                let grab_offset = (y - sb.y).clamp(0.0, sb.h);
                *self.drag.lock().unwrap() = Drag::ScrollbarV { grab_offset };
                self.drag_scrollbar_v(font_system, y);
                return out.captured();
            }
        }
        if let Some(sb) = info.scrollbar_h {
            if sb.contains(super::draw::Pt::new(x, y)) {
                let grab_offset = (x - sb.x).clamp(0.0, sb.w);
                *self.drag.lock().unwrap() = Drag::ScrollbarH { grab_offset };
                self.drag_scrollbar_h(font_system, x);
                return out.captured();
            }
        }

        // Plan 428 P3: fold-column hit — a click on a foldable opener's
        // chevron band toggles that region. The bands are the projected
        // visible-line tops from the last render.
        if let Some(fc) = info.fold_column {
            if fc.contains(super::draw::Pt::new(x, y)) {
                let map = self.fold_map_snapshot();
                let mut hit_line = None;
                for &(line_i, proj_top, _orig) in info.fold_bands.iter() {
                    if proj_top <= y && y < proj_top + map.line_height {
                        hit_line = Some(line_i);
                    }
                }
                if let Some(line_i) = hit_line {
                    if map.region_at(line_i).is_some() {
                        self.fold_toggle(line_i);
                        // Folding is view state — no text_changed, but
                        // the frame must repaint (chevron + body).
                        return out.captured();
                    }
                }
                // A miss in the fold column falls through to text click
                // (the column overlaps nothing else).
            }
        }

        // Click inside the text area: multi-click cycle + shift anchor.
        let (scroll_x, scroll_y) = {
            let editor = self.editor_lock();
            editor.with_buffer(|b| {
                let s = b.scroll();
                (s.horizontal, s.vertical)
            })
        };
        // Plan 428 P2: y arrives in FOLDED-VIEW coordinates; map back to
        // the original document y through the visible bands before handing
        // it to cosmic's hit machinery (which knows nothing of folding).
        let by_view = (y - info.text.y).max(0.0);
        let by_orig_view = if info.fold_bands.is_empty() {
            by_view
        } else {
            self.fold_map_snapshot()
                .unfold_y(by_view, &info.fold_bands)
                .unwrap_or(by_view)
        };
        let bx = (x - info.text.x + scroll_x).max(0.0) as i32;
        let by = (by_orig_view + scroll_y).max(0.0) as i32;

        let click_kind = {
            let mut click = self.click.lock().unwrap();
            let kind = match click.take() {
                Some((kind, at)) if at.elapsed() < CLICK_TIMING => match kind {
                    ClickKind::Single => ClickKind::Double,
                    ClickKind::Double => ClickKind::Triple,
                    ClickKind::Triple => ClickKind::Single,
                },
                _ => ClickKind::Single,
            };
            *click = Some((kind, Instant::now()));
            kind
        };

        {
            let mut editor = self.editor_lock();
            // Shift+click extends the current selection from its anchor.
            let anchor = if self.modifiers.lock().unwrap().shift {
                self.shift_anchor.lock().unwrap().or(Some(editor.cursor()))
            } else {
                None
            };
            if let Some(anchor) = anchor {
                editor.set_selection(Selection::Normal(anchor));
            }
            let action = match click_kind {
                ClickKind::Single => Action::Click { x: bx, y: by },
                ClickKind::Double => Action::DoubleClick { x: bx, y: by },
                ClickKind::Triple => Action::TripleClick { x: bx, y: by },
            };
            editor.action(font_system, action);
        }
        *self.drag.lock().unwrap() = Drag::Buffer;
        out.cursor_changed = true;
        out.captured()
    }

    fn handle_mouse_move(&self, font_system: &mut FontSystem, x: f32, y: f32) -> CoreOutput {
        let info = self.layout_info.lock().unwrap().clone();
        // PLAN-626 rev2 T-09: clone the drag state out — the match scrutinee
        // temporary held the `drag` mutex across the whole match body, and
        // drag_scrollbar_v/h re-lock it → guaranteed self-deadlock on the
        // first mouse move of any scrollbar drag ("not responding").
        let drag = *self.drag.lock().unwrap();
        match drag {
            Drag::None => CoreOutput::default(),
            Drag::Buffer => {
                // Auto-scroll when dragging past the visible edges.
                let (scroll_x, scroll_y) = {
                    let editor = self.editor_lock();
                    editor.with_buffer(|b| {
                        let s = b.scroll();
                        (s.horizontal, s.vertical)
                    })
                };
                // Plan 428 P2: same folded-view → original y mapping as the
                // press path (drag selection must follow the drawn lines).
                let by_view = (y - info.text.y).max(0.0);
                let by_fold = if info.fold_bands.is_empty() {
                    by_view
                } else {
                    self.fold_map_snapshot()
                        .unfold_y(by_view, &info.fold_bands)
                        .unwrap_or(by_view)
                };
                let mut by = (by_fold + scroll_y).max(0.0) as i32;
                if y > info.viewport_h {
                    let mut editor = self.editor_lock();
                    editor.action(
                        font_system,
                        Action::Scroll {
                            pixels: info.viewport_h - y,
                        },
                    );
                    by = (info.viewport_h - info.text.y + scroll_y).max(0.0) as i32;
                } else if y < info.text.y {
                    let mut editor = self.editor_lock();
                    editor.action(
                        font_system,
                        Action::Scroll {
                            pixels: y - info.text.y,
                        },
                    );
                    by = scroll_y.max(0.0) as i32;
                }
                let bx = (x - info.text.x + scroll_x).max(0.0) as i32;
                let mut editor = self.editor_lock();
                editor.action(font_system, Action::Drag { x: bx, y: by });
                CoreOutput {
                    cursor_changed: true,
                    request_redraw: true,
                    ..CoreOutput::default()
                }
                .captured()
            }
            Drag::ScrollbarV { .. } => {
                self.drag_scrollbar_v(font_system, y);
                CoreOutput {
                    request_redraw: true,
                    ..CoreOutput::default()
                }
                .captured()
            }
            Drag::ScrollbarH { .. } => {
                self.drag_scrollbar_h(font_system, x);
                CoreOutput {
                    request_redraw: true,
                    ..CoreOutput::default()
                }
                .captured()
            }
        }
    }

    /// Map a vertical scrollbar drag to a buffer scroll line.
    fn drag_scrollbar_v(&self, font_system: &mut FontSystem, y: f32) {
        self.notify_user_scroll();
        let info = self.layout_info.lock().unwrap().clone();
        let grab = match *self.drag.lock().unwrap() {
            Drag::ScrollbarV { grab_offset } => grab_offset,
            _ => return,
        };
        let Some(track_h) = info.scrollbar_v.map(|sb| sb.h) else {
            return;
        };
        let total_lines = self.editor_lock().with_buffer(|b| b.lines.len()).max(1);
        // Thumb of height `thumb_h` moves in a track of `track_h`; line
        // position proportional to thumb center.
        let thumb_h = (info.viewport_h * (info.visible_lines.max(1) as f32 / total_lines as f32))
            .clamp(SCROLLBAR_THICKNESS, track_h);
        let travel = (track_h - thumb_h).max(1.0);
        let center = (y - grab + thumb_h / 2.0 - info.scrollbar_v.map(|s| s.y).unwrap_or(0.0))
            .clamp(0.0, track_h);
        let line = ((center - thumb_h / 2.0).max(0.0) / travel * (total_lines as f32 - 1.0)).round()
            as usize;
        let mut editor = self.editor_lock();
        editor.with_buffer_mut(|b| {
            let mut scroll = b.scroll();
            scroll.line = line;
            // PLAN-626 rev2 T-09: drag lands the target line at the viewport
            // top — zero the intra-line offset, then shape + normalize so the
            // next frame's layout_runs always sees shaped lines. Previously
            // the stale vertical + unshaped target line made layout_runs end
            // early (first_visible_line stuck at usize::MAX → NaN scrollbar
            // geometry → frozen frame loop while dragging).
            scroll.vertical = 0.0;
            b.set_scroll(scroll);
            b.shape_until_scroll(font_system, false);
        });
    }

    /// Map a horizontal scrollbar drag to a horizontal pixel scroll.
    fn drag_scrollbar_h(&self, _font_system: &mut FontSystem, x: f32) {
        self.notify_user_scroll();
        let info = self.layout_info.lock().unwrap().clone();
        let grab = match *self.drag.lock().unwrap() {
            Drag::ScrollbarH { grab_offset } => grab_offset,
            _ => return,
        };
        let Some(sb) = info.scrollbar_h else { return };
        let max_w = info.max_line_width.max(1.0);
        let frac = ((x - grab - sb.x).clamp(0.0, sb.w)) / sb.w.max(1.0);
        let mut editor = self.editor_lock();
        editor.with_buffer_mut(|b| {
            let mut scroll = b.scroll();
            scroll.horizontal =
                (frac * (max_w - b.size().0.unwrap_or(max_w)).max(0.0)).clamp(0.0, max_w);
            b.set_scroll(scroll);
        });
    }

    fn handle_wheel(
        &self,
        font_system: &mut FontSystem,
        dx: f32,
        dy: f32,
        shift: bool,
    ) -> CoreOutput {
        self.notify_user_scroll();
        let config = self.config.lock().unwrap().clone();
        let mut editor = self.editor_lock();
        let before = editor.with_buffer(|b| b.scroll());
        if (shift && dx == 0.0) || dx != 0.0 {
            // Shift+wheel (or horizontal wheel) → horizontal scroll.
            let amount = if dx != 0.0 { dx } else { dy };
            editor.with_buffer_mut(|b| {
                let mut scroll = b.scroll();
                scroll.horizontal = (scroll.horizontal + amount * config.font_size * 0.8).max(0.0);
                b.set_scroll(scroll);
            });
        } else {
            // PLAN-626 rev2 T-08: winit 滚轮向下 y 为负，而 cosmic-text 的
            // scroll.vertical 向下增大——取负对齐（此前方向反直觉）。
            // Action::Scroll 只累加不归一：scroll.line 停在 0，每帧
            // layout_runs 从头全文件行走，大文件（T-05 起打开真实仓库
            // 文件）滚轮风暴拖垮事件循环 = 窗口"未响应"；且上下游都不
            // 钳制，越过底/顶后内容滚丢、永远停不住。滚轮后立即
            // shape_until_scroll 归一 scroll.line 并钳进有效区间。
            let pixels = -dy * config.line_height();
            editor.action(font_system, Action::Scroll { pixels });
            editor.with_buffer_mut(|b| b.shape_until_scroll(font_system, false));
        }
        let after = editor.with_buffer(|b| b.scroll());
        if before == after {
            // Scroll position unchanged (already at a boundary): no repaint.
            return CoreOutput::default();
        }
        CoreOutput {
            request_redraw: true,
            ..CoreOutput::default()
        }
    }

    fn bump_after_edit(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    // ── PLAN-629 T-01: hosted-scroller integration ─────────────────────
    // The widget lives inside the COMMON AutoUI scroller (Plan 629): the
    // scroller owns the scrollbar UI + wheel handling; the editor owns
    // virtualized rendering. Three contract pieces:
    //   content_height      → 高度上报（scroller 更新滚动范围/thumb 比例）
    //   sync_external_scroll → scroller offset → 内部 scroll（归一化复用
    //                          PLAN-626 T-08 的 shape_until_scroll 机制）
    //   caret_offset_y       → 光标跟随（scroll_to 命令的目标位）

    /// Fold-aware content height: effective visible line count × line
    /// height. Backed by the last render's fold map; before any render it
    /// degrades to the full line count. The scroller re-measures whenever
    /// this changes (folds toggling → request_layout → 高度变化通知).
    pub fn content_height(&self) -> f32 {
        // Plan 673 T-05: total from the rope summary — O(1), no editor lock.
        let total = self.doc.lock().unwrap().line_count().max(1);
        // PLAN-725 T-00① 根因修复：无折叠快道。fresh_fold_map 为 O(n) 全文档
        // 逐行物化（Vec<String>），而本函数经 hosted 模式 size() → iced
        // scrollable 构造期 size_hint **每帧 Element 重建**都被调（1MB 档
        // 实测 95ms/帧）。无折叠时 hidden 恒 0（fresh_fold_map 空折叠集的
        // 退化形态），快道结果与慢路径逐值等价——宁缺勿错纪律下零行为差。
        if self.folds.lock().unwrap().is_empty() {
            let line_height = self.config.lock().unwrap().line_height();
            return total as f32 * line_height;
        }
        // Fresh fold map (not the last render's snapshot): folds toggle in
        // update — the height report must be current by the time the next
        // layout pass queries it, one frame earlier than a render would be.
        let hidden = self.fresh_fold_map().hidden_count();
        let effective = total.saturating_sub(hidden).max(1);
        let line_height = self.config.lock().unwrap().line_height();
        effective as f32 * line_height
    }

    /// Sync the editor's internal scroll to an ABSOLUTE content-space pixel
    /// offset (the hosted scroller is the source of truth). Form (b) from
    /// the plan's bounded verification: coarse line pre-position first
    /// (uniform line height), then `shape_until_scroll` fixes the residual
    /// and clamps both ends. Form (a) — raw vertical + normalize — advances
    /// one line per pass (O(N) scan each) and janks deep thumb jumps on
    /// large files.
    pub fn sync_external_scroll(&self, font_system: &mut FontSystem, offset_y: f32) {
        let config = self.config.lock().unwrap().clone();
        let offset = offset_y.max(0.0);
        let lh = config.line_height().max(1.0);
        let mut editor = self.editor_lock();
        editor.with_buffer_mut(|b| {
            let coarse = ((offset / lh) as usize).min(b.lines.len().saturating_sub(1));
            let residual = offset - coarse as f32 * lh;
            let mut scroll = b.scroll();
            if scroll.line == coarse && (scroll.vertical - residual).abs() < 1.0 {
                return; // already converged (idempotent per frame)
            }
            scroll.line = coarse;
            scroll.vertical = residual;
            b.set_scroll(scroll);
            b.shape_until_scroll(font_system, false);
        });
    }

    /// Caret top in content space — the scroll-to-caret command target.
    /// Computed directly (fold projection over the uniform line-height grid)
    /// instead of reading the last render's layout record: the caret is
    /// usually OFF-viewport when a follow-scroll is needed, so a render-
    /// derived value would not exist. Wrap mode under-estimates by prior
    /// wrapped rows (uniform-height approximation; auto-edit ships wrap off).
    /// Queue a follow-scroll to `target_y` (content-space offset). The
    /// session funnel drains it the same message pass (scroll_to task).
    pub fn request_caret_follow(&self, target_y: f32) {
        *self.caret_follow.lock().unwrap() = Some(target_y);
    }

    /// Drain the pending follow-scroll request, if any.
    pub fn take_caret_follow(&self) -> Option<f32> {
        self.caret_follow.lock().unwrap().take()
    }

    /// Line height from the active config (hosted follow-scroll math).
    pub fn config_line_height(&self) -> f32 {
        self.config.lock().unwrap().line_height()
    }

    pub fn caret_offset_y(&self) -> Option<f32> {
        let map = self.fresh_fold_map();
        let editor = self.editor_lock();
        let cursor = editor.cursor();
        if map.is_hidden(cursor.line) {
            // P4 auto-expand reveals it on the next input; nothing sane to
            // scroll to while still hidden.
            return None;
        }
        let line_height = self.config.lock().unwrap().line_height();
        Some(map.project_y(cursor.line, cursor.line as f32 * line_height))
    }

    // ── Plan 418: programmatic actions (menu/toolbar handlers) ──────────
    // Same semantics as the Ctrl+Z/Y/A/C/X/V arms of handle_key, callable
    // from VM handler natives via the registry functions below. The OS
    // clipboard goes through the arboard bridge (`ui::clipboard`) — handler
    // context has no iced clipboard handle to pass as EditorClipboard.

    fn do_undo(&self) {
        // Plan 673 §4.3: native-driven edits join the same delta queue.
        let old = self.edit_baseline();
        self.move_history(false);
        self.push_delta_from_texts(&old, &self.buffer_text());
    }

    fn do_redo(&self) {
        let old = self.edit_baseline();
        self.move_history(true);
        self.push_delta_from_texts(&old, &self.buffer_text());
    }

    fn move_history(&self, redo: bool) {
        let mut editor = self.editor_lock();
        let revision = self.revision();
        let ime_selection = editor.inner.ime_selection.take();
        // A selection may point into text removed by the history step.
        editor.set_selection(Selection::None);
        if redo {
            editor.redo();
        } else {
            editor.undo();
        }
        self.bump_after_edit();
        if let Some(mut state) =
            ime_selection.filter(|state| state.revision == revision && state.undone == redo)
        {
            if !redo {
                editor.set_cursor(state.caret);
                editor.set_selection(state.selection);
            }
            state.revision = self.revision();
            state.undone = !redo;
            editor.inner.ime_selection = Some(state);
        }
    }

    fn do_select_all(&self) {
        let mut editor = self.editor_lock();
        let end = editor.with_buffer(|b| {
            Cursor::new(
                b.lines.len().saturating_sub(1),
                b.lines.last().map(|l| l.text().len()).unwrap_or(0),
            )
        });
        editor.set_cursor(Cursor::new(0, 0));
        editor.set_selection(Selection::Normal(end));
    }

    fn do_copy(&self) -> bool {
        if let Some(selection) = Self::selection_text_exact(&*self.editor_lock()) {
            crate::ui::clipboard::clipboard_set(&selection)
        } else {
            false
        }
    }

    fn do_cut(&self, font_system: &mut FontSystem) -> bool {
        struct OsClipboard;
        impl EditorClipboard for OsClipboard {
            fn read(&mut self) -> Option<String> {
                crate::ui::clipboard::clipboard_get()
            }
            fn write(&mut self, text: &str) -> bool {
                crate::ui::clipboard::clipboard_set(text)
            }
        }
        let mut clip = OsClipboard;
        self.do_cut_with_clipboard(font_system, &mut clip)
    }

    fn do_cut_with_clipboard(
        &self,
        font_system: &mut FontSystem,
        clipboard: &mut dyn EditorClipboard,
    ) -> bool {
        let old = self.edit_baseline();
        let mut editor = self.editor_lock();
        if let Some(selection) = Self::selection_text_exact(&*editor) {
            if !clipboard.write(&selection) {
                return false;
            }
            let _ = editor.finish_change();
            editor.start_change();
            editor.action(font_system, Action::Backspace);
            let _ = editor.finish_change();
            drop(editor);
            self.bump_after_edit();
            self.push_delta_from_texts(&old, &self.buffer_text());
            true
        } else {
            false
        }
    }

    fn do_paste(&self) -> bool {
        if let Some(contents) = crate::ui::clipboard::clipboard_get() {
            let contents = self.normalize_pasted(&contents);
            let old = self.edit_baseline();
            let mut editor = self.editor_lock();
            let _ = editor.finish_change();
            editor.start_change();
            editor.insert_string(&contents, None);
            let _ = editor.finish_change();
            drop(editor);
            self.bump_after_edit();
            self.push_delta_from_texts(&old, &self.buffer_text());
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Global keyed storage (TEXTAREA_CONTENTS pattern, §1.3 / §5.4)
// ---------------------------------------------------------------------------

lazy_static::lazy_static! {
    /// Global editor registry. PLAN-034: entries are `Arc` so explicitly
    /// closed managed documents can actually be released (no leaked
    /// `&'static` allocation); unmanaged consumers keep the legacy LRU cap.
    static ref CODE_EDITORS: Mutex<HashMap<String, Arc<CodeEditorCore>>> =
        Mutex::new(HashMap::new());
}

/// Namespace prefix for editor storage keys (mirrors the textarea's
/// `__code_editor_{widget}_{event}` convention).
pub fn storage_key(widget: &str) -> String {
    format!("__code_editor_{widget}")
}

/// Normalize a payload key: the registry stores editors under
/// `__code_editor_{key}`, but `.at` handlers and a2r codegen call the payload
/// natives with the raw DSL key (e.g. `code_editor_text("editor1")`). Accept
/// both forms — prefix the raw key, pass full storage keys through unchanged.
fn normalize_payload_key(key: &str) -> String {
    if key.starts_with("__code_editor_") {
        key.to_string()
    } else {
        storage_key(key)
    }
}

/// Get or create the core for `key`, applying `config` (diffed). The core
/// is leaked once and lives for the process (explicit disposal via
/// [`code_editor_dispose`], §5.4).
/// Registry capacity: editors beyond this are auto-disposed LRU (the
/// leaked cores themselves persist, but their registry slots — and thus
/// their identity/state — recycle, bounding growth for long-running apps
/// that route across many pages; §5.4).
const CODE_EDITOR_LRU_CAP: usize = 32;

fn lru_tick() -> u64 {
    use std::sync::atomic::AtomicU64 as A64;
    static TICK: A64 = A64::new(0);
    TICK.fetch_add(1, Ordering::Relaxed)
}

pub fn code_editor(key: &str, config: &CodeEditorConfig) -> Arc<CodeEditorCore> {
    let mut map = CODE_EDITORS.lock().unwrap();
    if let Some(core) = map.get(key) {
        let core = core.clone();
        core.last_used.store(lru_tick(), Ordering::Relaxed);
        with_font_system(|fs| core.apply_config(config, fs));
        return core;
    }
    if m5::was_closed(key) {
        drop(map);
        // A stale view can outlive its managed document for one frame.
        // Supply an inert, unregistered editor. A new document_open clears
        // the close marker and allocates its own generation.
        let core = Arc::new(with_font_system(|fs| {
            CodeEditorCore::new(key, CodeEditorConfig::default(), fs)
        }));
        core.mark_disposed();
        return core;
    }
    // LRU sweep: only unmanaged entries participate. Explicitly opened
    // documents are pinned by the managed registration and never evicted
    // by view churn; unmanaged consumers keep the 32-entry bound.
    let mut stamped: Vec<(u64, String)> = map
        .iter()
        .filter(|(k, _)| !m5::is_managed_key(k))
        .map(|(k, core)| (core.last_used.load(Ordering::Relaxed), k.clone()))
        .collect();
    let unmanaged_len = stamped.len();
    if unmanaged_len >= CODE_EDITOR_LRU_CAP {
        stamped.sort_unstable();
        let excess = unmanaged_len + 1 - CODE_EDITOR_LRU_CAP;
        for (_, k) in stamped.into_iter().take(excess) {
            if let Some(core) = map.remove(&k) {
                core.mark_disposed();
                *core.ape.lock().unwrap() = ape::EditorHighlight::default();
                core.set_range_highlight(None);
            }
        }
    }
    let core: Arc<CodeEditorCore> =
        Arc::new(with_font_system(|fs| CodeEditorCore::new(key, config.clone(), fs)));
    core.last_used.store(lru_tick(), Ordering::Relaxed);
    map.insert(key.to_owned(), core.clone());
    core
}

/// Explicitly dispose an editor (route-change cleanup, §5.4).
pub fn code_editor_dispose(key: &str) {
    let key = normalize_payload_key(key);
    m5::clear_meta(&key);
    let mut map = CODE_EDITORS.lock().unwrap();
    // Dropping the map entry releases the registry slot; the last Arc drops
    // the core once no view/snapshot still holds it.
    if let Some(core) = map.remove(&key) {
        core.mark_disposed();
        *core.ape.lock().unwrap() = ape::EditorHighlight::default();
        core.set_range_highlight(None);
    }
}

/// Read the current text of an editor (payload accessor, §3.2).
pub fn code_editor_text(key: &str) -> Option<String> {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).map(|core| core.text())
}

/// Read the active APE outline JSON array (`"[]"` if unavailable).
pub fn code_editor_ape_outline(key: &str) -> Option<String> {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).map(|core| core.ape_outline_json())
}

/// Read the host APE state JSON (`"{}"` if unavailable).
pub fn code_editor_ape_state() -> String {
    ape::ape_state_json()
}

/// Dispatch a host APE control action JSON (`refresh`/`sideload`/`approve`/`revoke`/`authorize`/`uninstall`).
pub fn code_editor_ape_action(action_json: &str) -> String {
    ape::ape_action_json(action_json)
}

/// PLAN-1239: list active authorized `diff.provider/v1` and `diff.filter/v1` contributions as JSON.
pub fn code_editor_ape_diff_catalog() -> String {
    ape::ape_diff_catalog_json()
}

/// PLAN-1239: run APE extended diff with optional `diff.provider/v1`, `diff.filter/v1`, and automatic fallback.
pub fn code_editor_ape_diff(
    path_a: &str,
    path_b: &str,
    ctx: usize,
    provider_id: &str,
    filter_id: &str,
    hide_unimportant: bool,
) -> String {
    ape::ape_diff_json(
        path_a,
        path_b,
        ctx,
        provider_id,
        filter_id,
        hide_unimportant,
    )
}

/// PLAN-1241: open an `ui.editor_tab/v1` plugin tab instance and return its snapshot JSON.
pub fn code_editor_ape_tab_open(plugin_id: &str, tab_type: &str, init_json: &str) -> String {
    ape::ape_tab_open_json(plugin_id, tab_type, init_json)
}

/// PLAN-1241: dispatch an interaction event to an open `ui.editor_tab/v1` tab instance.
pub fn code_editor_ape_tab_event(tab_id: &str, action: &str, payload_json: &str) -> String {
    ape::ape_tab_event_json(tab_id, action, payload_json)
}

/// PLAN-1241: close and reclaim an `ui.editor_tab/v1` tab instance.
pub fn code_editor_ape_tab_close(tab_id: &str) -> String {
    ape::ape_tab_close_json(tab_id)
}

/// PLAN-1241: read the current view snapshot JSON of an `ui.editor_tab/v1` tab instance.
pub fn code_editor_ape_tab_view(tab_id: &str) -> String {
    ape::ape_tab_view_json(tab_id)
}

/// PLAN-1244: list authorized `process.task/v1` tasks as JSON.
pub fn code_editor_ape_task_catalog() -> String {
    ape::ape_task_catalog_json()
}

/// PLAN-1244: start a controlled `process.task/v1` task in `workspace_root`.
pub fn code_editor_ape_task_run(
    plugin_id: &str,
    task_id: &str,
    args_json: &str,
    workspace_root: &str,
) -> String {
    ape::ape_task_run_json(plugin_id, task_id, args_json, workspace_root)
}

/// PLAN-1244: incrementally poll a `process.task/v1` run since `since_seq`.
pub fn code_editor_ape_task_poll(run_id: &str, since_seq: u64) -> String {
    ape::ape_task_poll_json(run_id, since_seq)
}

/// PLAN-1244: cancel and reap a running `process.task/v1` task.
pub fn code_editor_ape_task_cancel(run_id: &str) -> String {
    ape::ape_task_cancel_json(run_id)
}

/// PLAN-1295: run `editor.syntax/v2` on a viewport line slice.
pub fn code_editor_ape_syntax_viewport(
    key: &str,
    start_line: usize,
    end_line: usize,
    carry_state: &str,
) -> String {
    ape::ape_syntax_viewport_json(key, start_line, end_line, carry_state)
}

/// PLAN-1295: run `editor.folding/v1` and cache APE fold regions on the editor.
pub fn code_editor_ape_folding(key: &str, start_line: usize, end_line: usize) -> String {
    ape::ape_folding_json(key, start_line, end_line)
}

/// PLAN-1295: run `editor.decoration/v1` and cache readonly decorations on the editor.
pub fn code_editor_ape_decorations(key: &str, start_line: usize, end_line: usize) -> String {
    ape::ape_decorations_json(key, start_line, end_line)
}

/// PLAN-1296: dual-track LSP documentSymbol + syntax outline fallback.
pub fn code_editor_ape_lsp_symbols(key: &str, file_path: &str) -> String {
    ape::ape_lsp_symbols_json(key, file_path)
}

/// PLAN-1296: LSP definition / references navigation.
pub fn code_editor_ape_lsp_navigate(
    key: &str,
    file_path: &str,
    mode: &str,
    line: usize,
    col: usize,
) -> String {
    ape::ape_lsp_navigate_json(key, file_path, mode, line, col)
}

/// PLAN-1296: LSP document formatting.
pub fn code_editor_ape_lsp_format(
    key: &str,
    file_path: &str,
    tab_size: u32,
    insert_spaces: bool,
) -> String {
    ape::ape_lsp_format_json(key, file_path, tab_size, insert_spaces)
}

/// PLAN-1296: document lifecycle event hook (`did_open|did_change|did_save|did_close`).
pub fn code_editor_ape_doc_event(key: &str, kind: &str, file_path: &str) -> String {
    ape::ape_doc_event_json(key, kind, file_path)
}

impl CodeEditorCore {
    pub(crate) fn set_ape_fold_regions(
        &self,
        generation: u64,
        revision: u64,
        regions: Vec<fold::FoldRegion>,
    ) {
        *self.ape_fold_regions.lock().unwrap() = Some((generation, revision, regions));
    }

    pub(crate) fn clear_ape_fold_regions(&self) {
        *self.ape_fold_regions.lock().unwrap() = None;
    }

    pub(crate) fn set_ape_decorations(
        &self,
        generation: u64,
        revision: u64,
        items: Vec<crate::ui::code_editor::draw::DecorationDraw>,
    ) {
        *self.ape_decorations.lock().unwrap() = Some((generation, revision, items));
    }

    pub(crate) fn clear_ape_decorations(&self) {
        *self.ape_decorations.lock().unwrap() = None;
    }

    pub(crate) fn ape_decorations_snapshot(&self) -> Vec<crate::ui::code_editor::draw::DecorationDraw> {
        let rev = self.revision.load(Ordering::Relaxed);
        if let Some((_, cached_rev, items)) = self.ape_decorations.lock().unwrap().as_ref() {
            if *cached_rev == rev {
                return items.clone();
            }
        }
        Vec::new()
    }

    /// Extract `[start_line, end_line)` UTF-8 text slice + `(revision, lang, start, total_lines)`.
    pub(crate) fn viewport_slice(
        &self,
        start_line: usize,
        end_line: usize,
    ) -> (u64, String, usize, usize, String) {
        let rev = self.revision.load(Ordering::Relaxed);
        let lang = self.config().lang;
        let doc = self.doc_snapshot();
        let total = doc.line_count();
        let start = start_line.min(total);
        let end = if end_line == 0 { total } else { end_line.min(total).max(start) };
        let text = if !self.is_paged() && doc.len_bytes() < 50 * 1024 * 1024 {
            ape::viewport_text(&doc, start, end).map(|(_, s)| s).unwrap_or_default()
        } else {
            String::new()
        };
        (rev, lang, start, total, text)
    }
}

/// Read the active APE diagnostics JSON array (`"[]"` if unavailable).
pub fn code_editor_ape_diagnostics(key: &str) -> Option<String> {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).map(|core| core.ape_diagnostics_json())
}

/// Plan 673 §4.2: destructive read of the unified delta queue, serialized
/// as `{"revision":N,"deltas":[{"start":n,"end":n,"replacement":"s"},...]}`.
/// Shape is constant — an empty queue yields `"deltas":[]` at the current
/// watermark. None = no editor registered for `key`.
pub fn code_editor_delta(key: &str) -> Option<String> {
    #[derive(serde::Serialize)]
    struct Envelope {
        revision: u64,
        deltas: Vec<TextDelta>,
    }
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).map(|core| {
        let (revision, deltas) = core.take_deltas();
        serde_json::to_string(&Envelope { revision, deltas })
            .expect("delta envelope serialization cannot fail")
    })
}

/// PLAN-629 T-01: caret top in content space (hosted-scroller scroll-to-
/// caret command target). None = unknown editor or no layout record yet.
pub fn code_editor_caret_offset_y(key: &str) -> Option<f32> {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).and_then(|core| core.caret_offset_y())
}

/// An Iced scrollable owns the displayed offset. An editor-only cursor move
/// would be reset by sync_external_scroll on the next draw. Wait for the
/// target tab's first layout, then send its measured offset to the host.
pub(crate) fn drain_editor_reveals() -> Vec<(String, f32)> {
    let pending: Vec<_> = CODE_EDITORS.lock().unwrap().iter()
        .filter(|(_, core)| core.pending_reveal.lock().unwrap().is_some() && core.is_mounted())
        .map(|(key, core)| (key.clone(), Arc::clone(core)))
        .collect();
    pending.into_iter().filter_map(|(key, core)| {
        let report = with_font_system(|fs| core.apply_pending_reveal(fs));
        if report.status != RevealStatus::Applied {
            return None;
        }
        let handle = editor_scroll_handle(key.strip_prefix("__code_editor_").unwrap_or(&key));
        core.take_caret_follow().map(|y| (handle, y))
    }).collect()
}

/// Read the cursor position of an editor: (line 0-based, char column,
/// selection length in bytes).
pub fn code_editor_cursor(key: &str) -> Option<(usize, usize, usize)> {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).map(|core| core.cursor_info())
}

/// Read the bounds of the real selection, independent of drag direction.
pub fn code_editor_selection(key: &str) -> Option<EditorRange> {
    code_editor_with(key, CodeEditorCore::selection_range).flatten()
}

/// PLAN-049: set directional selection (`anchor`, `focus`), preserving backward
/// selection (`anchor > focus`) and safely clamping when text has shrunk.
pub fn code_editor_set_selection(
    key: &str,
    anchor: EditorPosition,
    focus: EditorPosition,
) -> bool {
    code_editor_with(key, |core| core.set_selection_directional(anchor, focus)).unwrap_or(false)
}

/// PLAN-049: read directional selection (`anchor`, `focus`), preserving backward
/// selection (`anchor > focus`).
pub fn code_editor_directional_selection(key: &str) -> Option<DirectionalSelection> {
    code_editor_with(key, CodeEditorCore::directional_selection).flatten()
}

/// PLAN-049: reveal `range` into the visible viewport and report actual
/// viewport coordinates (`Applied` / `Unmounted` / `Disposed` / `Stale`).
pub fn code_editor_reveal_range(
    key: &str,
    range: EditorRange,
    expected_revision: Option<u64>,
    expected_gen: Option<u64>,
) -> ViewportReport {
    let key = normalize_payload_key(key);
    let core = CODE_EDITORS.lock().unwrap().get(&key).cloned();
    match core {
        Some(core) => with_font_system(|fs| {
            core.reveal_range(range, expected_revision, expected_gen, fs)
        }),
        None => ViewportReport {
            status: RevealStatus::Disposed,
            first_visible_line: 0,
            scroll_y: 0.0,
            visible_lines: 0,
            revision: 0,
            generation: 0,
        },
    }
}

/// PLAN-049: report actual viewport metrics for the editor registered under `key`.
pub fn code_editor_viewport_state(key: &str) -> ViewportReport {
    code_editor_with(key, CodeEditorCore::viewport_state).unwrap_or(ViewportReport {
        status: RevealStatus::Disposed,
        first_visible_line: 0,
        scroll_y: 0.0,
        visible_lines: 0,
        revision: 0,
        generation: 0,
    })
}

/// PLAN-049: notify the editor that the user manually scrolled, cancelling any
/// pending deferred reveal.
pub fn code_editor_notify_user_scroll(key: &str) -> bool {
    code_editor_with(key, |core| {
        core.notify_user_scroll();
        true
    })
    .unwrap_or(false)
}

/// Show a verified range independently of the caret, selection and search.
/// A text revision invalidates the marker. Passing `None` clears it explicitly.
pub fn code_editor_set_range_highlight(key: &str, range: Option<EditorRange>) -> bool {
    code_editor_with(key, |core| core.set_range_highlight(range)).unwrap_or(false)
}

/// Programmatic set-text by key (MCP automation / app code). Returns true
/// when the text changed. The diff is against the last EXTERNAL value, not
/// the live editor text: the DSL content binding re-pushes its value on
/// every view rebuild, and an unchanged value must leave the user's
/// in-progress edits alone (a naive current-text diff would revert every
/// keystroke).
pub fn code_editor_set_text(key: &str, text: &str) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    if let Some(core) = map.get(&key) {
        let mut last = core.last_external.lock().unwrap();
        if last.as_deref() == Some(text) {
            return false;
        }
        *last = Some(text.to_owned());
        drop(last);
        with_font_system(|fs| core.set_text(text, fs));
        true
    } else {
        false
    }
}

/// PLAN-687 (auto-edit PLAN-007 supply): bulk load endpoint — the dual of
/// the registered `code_editor_save(key, path)` want. Reads `path` fully
/// NATIVE-side (std::fs, one pass — borrow Rust's implementation) and sets
/// the editor text in ONE rewrite, so the full text never transits the VM
/// heap/pool. Guard posture mirrors `code_editor_edit`: `last_external` is
/// NOT touched — callers align it to their binding value beforehand (a
/// view re-push of the stale bound value must stay a no-op). The
/// full-replace delta queued by set_text is drained and discarded here (a
/// file-sized replacement must not sit resident in the unbounded delta
/// queue). Returns total bytes loaded; None = no editor / IO error /
/// invalid UTF-8.
pub fn code_editor_load_file(key: &str, path: &str) -> Option<i64> {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    let core = map.get(&key)?;
    // PLAN-728 面⑦: oversized files load through the file-backed paged arm
    // (prescan page table + head window — the full read lives on ONLY in
    // the small-file arm, frozen ②). Returns the file size (loaded bytes).
    let file_len = match std::fs::metadata(path) {
        Ok(m) => m.len(),
        Err(_) => return None,
    };
    if file_len > PAGED_LOAD_THRESHOLD {
        let paged = rope::Rope::open_file_backed(Path::new(path), rope::PageConfig::default());
        match paged {
            Ok((rope, store)) => {
                with_font_system(|fs| core.set_doc_file_backed(rope, store, fs));
                let _ = core.take_deltas();
                Some(file_len as i64)
            }
            Err(e) => {
                // 报错不静默 (None still signals failure to the .at face).
                eprintln!("code_editor_load_file: paged open {path:?} failed: {e}");
                None
            }
        }
    } else {
        let text = std::fs::read_to_string(path).ok()?;
        with_font_system(|fs| core.set_text(&text, fs));
        let _ = core.take_deltas();
        Some(text.len() as i64)
    }
}

/// PLAN-701 供①: rope→disk direct write — the dual of
/// [`code_editor_load_file`] and the registered `code_editor_save(key, path)`
/// want (auto-edit PLAN-013 big-file guard relief). The full text is
/// materialized NATIVE-side straight from the rope (document source of
/// truth) and written in one `std::fs::write` — it never transits the VM
/// heap/pool (the old path read it out via `code_editor_text` + `write_text`,
/// two full-text VM string crossings).
///
/// Byte-fidelity ownership (PLAN-701 T-03 勘定): the endpoint writes the
/// rope bytes BARE — no BOM prepend, no EOL rewriting (the rope holds what
/// was loaded/edited, LF as loaded). BOM/EOL wrapping stays the FRONT's
/// WriteFidelity concern (downstream keeps its per-file bom/eol metadata
/// wrapping); the probe 对拍 must guard against double wrapping on the
/// consumer side.
///
/// Returns true when the file was written; false = no editor for `key` /
/// IO error (reported on stderr, 报错不静默).
pub fn code_editor_save(key: &str, path: &str) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    let Some(core) = map.get(&key) else {
        eprintln!("code_editor_save: no editor registered for key {key:?}");
        return false;
    };
    // PLAN-728 面⑤: file-backed docs save through the streaming merge
    // writer (unchanged base spans copy disk→disk; temp file + atomic
    // rename; external-modification refusal) — no whole-document
    // materialization. Small files keep the 701 direct write untouched.
    if core.is_paged() {
        let doc = core.doc.lock().unwrap();
        return match doc.write_backed(Path::new(path)) {
            Ok(_) => true,
            Err(e) => {
                eprintln!("code_editor_save: {e}");
                false
            }
        };
    }
    let text = core.text();
    match std::fs::write(path, text.as_bytes()) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("code_editor_save: write {path:?} failed: {e}");
            false
        }
    }
}

/// PLAN-701 供②a: programmatic cursor write — the sister of the
/// [`code_editor_cursor`] read. 0-based (line, char col), clamped into the
/// document; selection dropped. Returns false when no editor is registered
/// for `key`.
pub fn code_editor_set_cursor(key: &str, line: usize, char_col: usize) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    match map.get(&key) {
        Some(core) => {
            core.set_cursor_position(line, char_col);
            if !core.is_paged() {
                let pos = EditorPosition { line, byte: 0 };
                core.schedule_reveal(
                    EditorRange { start: pos, end: pos }, core.revision(), core.instance_gen(),
                );
            }
            true
        }
        None => {
            eprintln!("code_editor_set_cursor: no editor registered for key {key:?}");
            false
        }
    }
}

/// PLAN-701 供②b: the scroll registry handle for an editor's hosted
/// scroller — ONE convention shared by the renderer bind site, the
/// scroll-offset read, and the scroll-to write. (The iced widget Id is the
/// same string; see renderer's `editor-scroll-{key}` scroller.)
pub fn editor_scroll_handle(key: &str) -> String {
    format!("editor-scroll-{key}")
}

/// Plan 673 §4.3 structured write (agent edit): `code_editor_edit(key,
/// start, end, replacement)` — one API, three forms (insert/delete/replace
/// per the interval shape). Returns false on invalid input (no such editor,
/// start > end, out of bounds, or offsets not on char boundaries — 报错不
/// 静默) and queues nothing.
///
/// This path intentionally does NOT touch `last_external` (the registry
/// `code_editor_set_text` diff guard): after an agent edit, a view rebuild
/// re-pushing the stale DSL value hits the `last_external` equality
/// early-return at `code_editor_set_text` and does not clobber the edit.
/// The queued delta enters the SAME stream as human typing — consumers of
/// `code_editor_delta` see agent and human writes identically.
pub fn code_editor_edit(key: &str, start: usize, end: usize, replacement: &str) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    match map.get(&key) {
        Some(core) => with_font_system(|fs| core.edit(start, end, replacement, fs)),
        None => {
            eprintln!("code_editor_edit: no editor registered for key {key:?}");
            false
        }
    }
}

/// Run a closure with the core registered under `key` (if any).
pub fn code_editor_with<R>(key: &str, f: impl FnOnce(&CodeEditorCore) -> R) -> Option<R> {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).map(|core| f(core))
}

/// Jump to the next search match of the editor under `key` (wraps).
/// Returns false when the editor, pattern or match is missing.
pub fn code_editor_find(key: &str) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    if let Some(core) = map.get(&key) {
        with_font_system(|fs| core.find_next(fs))
    } else {
        false
    }
}

/// Plan 418: programmatic undo on the editor under `key`. Returns true when
/// an editor exists (undo itself no-ops on empty history). PLAN-089: false
/// on readonly viewers (menu undo would mutate).
pub fn code_editor_undo(key: &str) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key)
        .map(|core| {
            if core.is_readonly() {
                return false;
            }
            core.do_undo();
            core.mark_external_dirty();
            true
        })
        .unwrap_or(false)
}

/// Plan 418: programmatic redo (mirrors the Ctrl+Y arm of handle_key).
pub fn code_editor_redo(key: &str) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key)
        .map(|core| {
            if core.is_readonly() {
                return false;
            }
            core.do_redo();
            core.mark_external_dirty();
            true
        })
        .unwrap_or(false)
}

/// Plan 418: select all text (mirrors the Ctrl+A arm of handle_key).
pub fn code_editor_select_all(key: &str) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    map.get(&key).map(|core| core.do_select_all()).is_some()
}

/// Plan 418: menu-driven cut/copy/paste via the OS clipboard (arboard
/// bridge — handler context has no iced clipboard handle). Cut needs the
/// font system for the deletion action, same as the Ctrl+X arm.
pub fn code_editor_clipboard_op(key: &str, op: ClipboardOp) -> bool {
    let key = normalize_payload_key(key);
    let map = CODE_EDITORS.lock().unwrap();
    if let Some(core) = map.get(&key) {
        // PLAN-089: readonly viewer — Copy stays available, Cut/Paste mutate.
        if core.is_readonly() && !matches!(op, ClipboardOp::Copy) {
            return false;
        }
        let ok = match op {
            // Cut/Paste change the text → resync model bindings via the
            // external-dirty flag; Copy only touches the OS clipboard.
            ClipboardOp::Cut => with_font_system(|fs| core.do_cut(fs)),
            ClipboardOp::Copy => core.do_copy(),
            ClipboardOp::Paste => core.do_paste(),
        };
        if ok && !matches!(op, ClipboardOp::Copy) {
            core.mark_external_dirty();
        }
        ok
    } else {
        false
    }
}

/// Which clipboard operation `code_editor_clipboard_op` performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardOp {
    Cut,
    Copy,
    Paste,
}

/// Shared lock for tests that touch the global editor registry (the LRU
/// sweep in `code_editor()` can evict editors other tests are using).
#[cfg(test)]
pub(crate) static REGISTRY_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Number of live editors (diagnostics/tests).
pub fn code_editor_count() -> usize {
    CODE_EDITORS.lock().unwrap().len()
}

/// Resolve the effective theme for an editor and make sure the syntect
/// theme is registered under its stable name.

// ---------------------------------------------------------------------------
// Core-layer tests — no backend required (layering promise: the state
// machine and render contract run headless, without iced).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::RwLock;

    fn none_mods() -> EditorModifiers {
        EditorModifiers::none()
    }

    fn ctrl_mods() -> EditorModifiers {
        EditorModifiers {
            control: true,
            ..EditorModifiers::none()
        }
    }

    fn shift_mods() -> EditorModifiers {
        EditorModifiers {
            shift: true,
            ..EditorModifiers::none()
        }
    }

    #[test]
    fn component_source_range_uses_selection_bounds_and_paints_only_that_range() {
        let key = "plan-168-range";
        ensure_font_system_call();
        let mut fs = FontSystem::new();
        let core = code_editor(&storage_key(key), &CodeEditorConfig::default());
        let source = "中😀abc\n中😀abc\n末行";
        core.set_text(source, &mut fs);

        let marked = EditorRange {
            start: EditorPosition { line: 1, byte: 3 },
            end: EditorPosition { line: 1, byte: 7 },
        };
        let selected = EditorRange {
            start: EditorPosition { line: 0, byte: 3 },
            end: EditorPosition { line: 1, byte: 7 },
        };
        for (anchor, caret) in [(Cursor::new(0, 3), Cursor::new(1, 7)), (Cursor::new(1, 7), Cursor::new(0, 3))] {
            let mut editor = core.editor_lock();
            editor.set_cursor(caret);
            editor.set_selection(Selection::Normal(anchor));
            drop(editor);
            assert_eq!(code_editor_selection(key), Some(selected));
        }
        let invalid = EditorRange { start: EditorPosition { line: 1, byte: 4 }, ..marked };
        let rev = core.revision();
        assert!(!code_editor_set_range_highlight(key, Some(invalid)));
        assert!(code_editor_set_range_highlight(key, Some(marked)));
        let marked_draw = render::render(&core, &mut fs, 640.0, 320.0, None);
        assert_eq!(marked_draw.search_matches.len(), 1);
        core.set_search("abc");
        let both_draw = render::render(&core, &mut fs, 640.0, 320.0, None);
        assert_eq!(both_draw.search_matches.len(), 3);
        assert_eq!(code_editor_selection(key), Some(selected));
        assert_eq!(core.revision(), rev);
        assert_eq!(core.text(), source);

        core.set_text("更改", &mut fs);
        core.set_search("");
        assert!(render::render(&core, &mut fs, 640.0, 320.0, None).search_matches.is_empty());
        assert_eq!(code_editor_selection(key), None);
        code_editor_dispose(key);
        assert!(!code_editor_set_range_highlight(key, None));
    }

    // ── PLAN-043 (jade): source editing keeps every byte it did not touch ──

    fn plan043_core(key: &str, text: &str, fs: &mut FontSystem) -> CodeEditorCore {
        let core = CodeEditorCore::new(key, CodeEditorConfig::default(), fs);
        core.set_focused(true);
        core.set_text(text, fs);
        core
    }

    fn plan043_press(key: EditorKey, text: Option<&str>, m: EditorModifiers) -> EditorInput {
        EditorInput::KeyPressed {
            key,
            text: text.map(|t| t.to_owned()),
            modifiers: m,
        }
    }

    /// Every directed source shape (042 fixture forms), with the line a
    /// "type X at the first heading" edit targets (`None` = empty document).
    fn plan043_samples() -> Vec<(&'static str, &'static str, Option<usize>, usize)> {
        vec![
            ("empty", "", None, 0),
            ("lf", "# 标题\n正文\n", Some(0), 0),
            ("bom-yaml-crlf", "\u{FEFF}---\r\ntitle: a\r\n---\r\n# 标题\r\n正文\r\n", Some(3), 0),
            ("mixed", "a\r\n# b\nc\r\n", Some(1), 0),
            ("cjk-emoji", "# 中文😀 标题\n第二行 🎉\n", Some(0), 0),
            ("no-final-newline", "x\n# y", Some(1), 0),
            ("indented-heading", "  - item\n    # not a heading\n", Some(1), 4),
        ]
    }

    #[test]
    fn plan043_native_local_edit_and_undo_change_only_the_typed_byte() {
        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        for (name, source, heading, col) in plan043_samples() {
            let core = plan043_core(&format!("test-plan043-edit-{name}"), source, &mut fs);
            assert_eq!(core.text(), source, "{name}: load is byte-exact");
            // Place the caret where the edit goes (a real Home / Ctrl+Home
            // key would do the same in the window).
            match heading {
                Some(line) => core.set_cursor_position(line, col),
                None => core.set_cursor_position(0, 0),
            }
            let (line, column, _) = core.cursor_info();
            let out = core.handle_input(
                &mut fs,
                plan043_press(EditorKey::Char('X'), Some("X"), none_mods()),
                &mut clip,
            );
            assert!(out.text_changed && out.captured, "{name}: the key is an edit");
            let expected = match heading {
                Some(l) => {
                    let mut lines: Vec<String> =
                        source.split('\n').map(|l| l.to_owned()).collect();
                    lines[l].insert_str(col, "X");
                    lines.join("\n")
                }
                None => "X".to_owned(),
            };
            assert_eq!(core.text(), expected, "{name}: only the typed byte is added");
            let (line_after, column_after, _) = core.cursor_info();
            assert_eq!((line_after, column_after), (line, column + 1), "{name}: caret moved one column");
            let out = core.handle_input(
                &mut fs,
                plan043_press(EditorKey::Char('z'), None, ctrl_mods()),
                &mut clip,
            );
            assert!(out.text_changed, "{name}: undo is a text change");
            assert_eq!(core.text(), source, "{name}: one undo restores every byte");
            assert_eq!(
                core.cursor_info(),
                (line, column, 0),
                "{name}: undo restores the caret"
            );
            let out = core.handle_input(
                &mut fs,
                plan043_press(EditorKey::Char('y'), None, ctrl_mods()),
                &mut clip,
            );
            assert!(out.text_changed, "{name}: redo is a text change");
            assert_eq!(core.text(), expected, "{name}: redo restores the edit");
        }
    }

    #[test]
    fn plan043_native_enter_inherits_the_adjacent_line_ending() {
        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        // (name, source, caret line, expected after Enter)
        let cases = [
            ("crlf", "a\r\nb\r\n", 0, "a\r\n\r\nb\r\n"),
            ("lf", "a\nb\n", 0, "a\n\nb\n"),
            ("crlf-last-line-without-eol", "a\r\nb", 1, "a\r\nb\r\n"),
            ("empty", "", 0, "\n"),
            ("lf-after-crlf-line", "a\r\nb\n", 1, "a\r\nb\n\n"),
            ("cr-only", "a\rb\r", 0, "a\r\rb\r"),
        ];
        for (name, source, line, expected) in cases {
            let core = plan043_core(&format!("test-plan043-enter-{name}"), source, &mut fs);
            core.set_cursor_position(line, usize::MAX);
            core.handle_input(&mut fs, plan043_press(EditorKey::End, None, none_mods()), &mut clip);
            core.handle_input(&mut fs, plan043_press(EditorKey::Enter, None, none_mods()), &mut clip);
            assert_eq!(core.text(), expected, "{name}: the new line takes the adjacent ending");
            assert_eq!(core.cursor_info().0, line + 1, "{name}: caret on the new line");
            core.handle_input(&mut fs, plan043_press(EditorKey::Char('z'), None, ctrl_mods()), &mut clip);
            assert_eq!(core.text(), source, "{name}: one undo restores the bytes");
            core.handle_input(&mut fs, plan043_press(EditorKey::Char('y'), None, ctrl_mods()), &mut clip);
            assert_eq!(core.text(), expected, "{name}: redo restores the new line");
        }
        // Enter over a selection is one undo step as well.
        let core = plan043_core("test-plan043-enter-selection", "a\r\nb\r\n", &mut fs);
        core.set_cursor_position(0, 1);
        core.handle_input(&mut fs, EditorInput::ModifiersChanged(shift_mods()), &mut clip);
        core.handle_input(&mut fs, plan043_press(EditorKey::Down, None, shift_mods()), &mut clip);
        assert!(core.cursor_info().2 > 0, "the selection spans the break");
        core.handle_input(&mut fs, plan043_press(EditorKey::Enter, None, none_mods()), &mut clip);
        assert_eq!(core.text(), "a\r\n\r\n", "Enter replaced the selection with a CRLF break");
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('z'), None, ctrl_mods()), &mut clip);
        assert_eq!(core.text(), "a\r\nb\r\n", "one undo restores the selection edit");
    }

    #[test]
    fn plan043_native_copy_and_paste_carry_real_line_endings() {
        let mut fs = FontSystem::new();
        let mut clip = Plan043Clipboard(None);
        let core = plan043_core("test-plan043-copy", "one\r\ntwo\r\nthree\r\n", &mut fs);
        core.set_cursor_position(0, 0);
        core.handle_input(&mut fs, EditorInput::ModifiersChanged(shift_mods()), &mut clip);
        core.handle_input(&mut fs, plan043_press(EditorKey::Down, None, shift_mods()), &mut clip);
        core.handle_input(&mut fs, plan043_press(EditorKey::End, None, shift_mods()), &mut clip);
        core.handle_input(&mut fs, EditorInput::ModifiersChanged(none_mods()), &mut clip);
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('c'), None, ctrl_mods()), &mut clip);
        assert_eq!(clip.read().as_deref(), Some("one\r\ntwo"), "copy keeps CRLF");
        // An LF block pasted into a CRLF document takes the adjacent ending.
        let mut clip = Plan043Clipboard(Some("x\ny".to_owned()));
        core.set_cursor_position(2, 5);
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('v'), None, ctrl_mods()), &mut clip);
        assert_eq!(core.text(), "one\r\ntwo\r\nthreex\r\ny\r\n", "pasted lines inherit CRLF");
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('z'), None, ctrl_mods()), &mut clip);
        assert_eq!(core.text(), "one\r\ntwo\r\nthree\r\n", "undo restores the paste");
        // Cut then paste back is byte-neutral.
        core.set_cursor_position(1, 0);
        core.handle_input(&mut fs, EditorInput::ModifiersChanged(shift_mods()), &mut clip);
        core.handle_input(&mut fs, plan043_press(EditorKey::End, None, shift_mods()), &mut clip);
        core.handle_input(&mut fs, EditorInput::ModifiersChanged(none_mods()), &mut clip);
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('x'), None, ctrl_mods()), &mut clip);
        assert_eq!(core.text(), "one\r\n\r\nthree\r\n", "cut removes the line text");
        assert_eq!(clip.read().as_deref(), Some("two"), "cut copied the line text");
        clip.read();
        let mut clip = Plan043Clipboard(Some("two".to_owned()));
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('v'), None, ctrl_mods()), &mut clip);
        assert_eq!(core.text(), "one\r\ntwo\r\nthree\r\n", "paste back restores the bytes");
    }

    struct Plan043Clipboard(Option<String>);

    impl EditorClipboard for Plan043Clipboard {
        fn read(&mut self) -> Option<String> {
            self.0.clone()
        }
        fn write(&mut self, text: &str) -> bool {
            self.0 = Some(text.to_owned());
            true
        }
    }

    struct Plan048FailingClipboard;

    impl EditorClipboard for Plan048FailingClipboard {
        fn read(&mut self) -> Option<String> {
            None
        }
        fn write(&mut self, _text: &str) -> bool {
            false
        }
    }

    #[test]
    fn plan048_failing_clipboard_cut_preserves_selection() {
        let mut fs = FontSystem::new();
        let orig = "第一段中文 📝\n第二段中文内容\n第三段\n";
        let core = plan043_core("test-plan048-cut-fail", orig, &mut fs);
        core.do_select_all();

        let mut fail_clip = Plan048FailingClipboard;
        let out = core.handle_input(
            &mut fs,
            plan043_press(EditorKey::Char('x'), None, ctrl_mods()),
            &mut fail_clip,
        );
        assert!(!out.text_changed, "Ctrl+X with failing clipboard must not change text");
        assert_eq!(core.text(), orig, "Ctrl+X preserves exact original text on failure");

        assert!(
            !core.do_cut_with_clipboard(&mut fs, &mut fail_clip),
            "menu do_cut returns false when clipboard write fails"
        );
        assert_eq!(core.text(), orig, "menu do_cut preserves exact original text on failure");
    }

    #[test]
    fn plan048_paste_is_single_undo_step() {
        let mut fs = FontSystem::new();
        let mut clip = Plan043Clipboard(Some("粘贴中文📝".to_owned()));
        let core = plan043_core("test-plan048-paste-undo", "前", &mut fs);
        core.set_cursor_position(0, 1);
        core.handle_input(
            &mut fs,
            plan043_press(EditorKey::Char('X'), Some("X"), none_mods()),
            &mut clip,
        );
        assert_eq!(core.text(), "前X");
        core.handle_input(
            &mut fs,
            plan043_press(EditorKey::Char('v'), None, ctrl_mods()),
            &mut clip,
        );
        assert_eq!(core.text(), "前X粘贴中文📝");
        core.handle_input(
            &mut fs,
            plan043_press(EditorKey::Char('z'), None, ctrl_mods()),
            &mut clip,
        );
        assert_eq!(core.text(), "前X", "one Ctrl+Z undoes only the paste");
        core.handle_input(
            &mut fs,
            plan043_press(EditorKey::Char('y'), None, ctrl_mods()),
            &mut clip,
        );
        assert_eq!(core.text(), "前X粘贴中文📝", "Ctrl+Y redoes the paste");
    }

    #[test]
    fn plan048_ime_preedit_cancel_focus_lost_zero_write() {
        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        let core = plan043_core("test-plan048-ime-zero", "原文", &mut fs);
        let rev0 = core.revision();

        let p1 = core.handle_input(&mut fs, EditorInput::ImePreedit("zhong".into()), &mut clip);
        assert!(!p1.text_changed);
        let c1 = core.handle_input(&mut fs, EditorInput::ImeClosed, &mut clip);
        assert!(!c1.text_changed);

        let p2 = core.handle_input(&mut fs, EditorInput::ImePreedit("wen".into()), &mut clip);
        assert!(!p2.text_changed);
        let blur = core.handle_input(&mut fs, EditorInput::FocusLost, &mut clip);
        assert!(!blur.text_changed);
        assert!(core.preedit.lock().unwrap().is_none());

        assert_eq!(core.text(), "原文");
        assert_eq!(core.revision(), rev0, "preedit/cancel/focus-lost must not advance revision");
    }

    #[test]
    fn plan048_markdown_enter_list_quote_and_fence_rules() {
        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        let mut run_enter = |id: &str, initial: &str, line: usize, col_chars: usize| -> (String, String) {
            let cfg = CodeEditorConfig {
                lang: "markdown".into(),
                ..CodeEditorConfig::default()
            };
            let core = CodeEditorCore::new(id, cfg, &mut fs);
            core.set_text(initial, &mut fs);
            core.handle_input(&mut fs, EditorInput::FocusGained, &mut clip);
            core.set_cursor_position(line, col_chars);
            core.handle_input(&mut fs, plan043_press(EditorKey::Enter, None, none_mods()), &mut clip);
            let after_enter = core.text();
            core.handle_input(&mut fs, plan043_press(EditorKey::Char('z'), None, ctrl_mods()), &mut clip);
            let after_undo = core.text();
            (after_enter, after_undo)
        };

        // Unordered list `- `, `* `, `+ `
        let (a, u) = run_enter("ul-dash", "- 条目一", 0, 5);
        assert_eq!(a, "- 条目一\n- ");
        assert_eq!(u, "- 条目一");

        let (a, u) = run_enter("ul-star", "  * 缩进项", 0, 7);
        assert_eq!(a, "  * 缩进项\n  * ");
        assert_eq!(u, "  * 缩进项");

        let (a, u) = run_enter("ul-plus", "+ 加号项", 0, 5);
        assert_eq!(a, "+ 加号项\n+ ");
        assert_eq!(u, "+ 加号项");

        // Ordered list `1. ` -> `2. `, `9) ` -> `10) `
        let (a, u) = run_enter("ol-dot", "1. 第一项", 0, 6);
        assert_eq!(a, "1. 第一项\n2. ");
        assert_eq!(u, "1. 第一项");

        let (a, u) = run_enter("ol-paren", "  9) 第九项", 0, 8);
        assert_eq!(a, "  9) 第九项\n  10) ");
        assert_eq!(u, "  9) 第九项");

        // Task list `- [ ] ` and `- [x] ` -> `- [ ] `
        let (a, u) = run_enter("task-unchecked", "- [ ] 待办", 0, 8);
        assert_eq!(a, "- [ ] 待办\n- [ ] ");
        assert_eq!(u, "- [ ] 待办");

        let (a, u) = run_enter("task-checked", "  - [x] 已完成", 0, 11);
        assert_eq!(a, "  - [x] 已完成\n  - [ ] ");
        assert_eq!(u, "  - [x] 已完成");

        // Blockquote `> ` and nested `> > `
        let (a, u) = run_enter("quote", "> 引用内容", 0, 6);
        assert_eq!(a, "> 引用内容\n> ");
        assert_eq!(u, "> 引用内容");

        let (a, u) = run_enter("quote-nested", "> > 嵌套引用", 0, 8);
        assert_eq!(a, "> > 嵌套引用\n> > ");
        assert_eq!(u, "> > 嵌套引用");

        // Empty items exit list/quote cleanly and undo in one step
        for empty_case in ["- ", "2. ", "- [ ] ", "- [x] ", "> "] {
            let (a, u) = run_enter("empty-exit", empty_case, 0, empty_case.chars().count());
            assert_eq!(a, "", "empty marker {empty_case:?} exits on Enter");
            assert_eq!(u, empty_case, "one Ctrl+Z restores exited marker {empty_case:?}");
        }

        // Fenced code block: MUST NOT continue `- ` or `> `
        let fence_doc = "```md\n- 代码内列表";
        let (a, u) = run_enter("fence-ul", fence_doc, 1, 7);
        assert_eq!(a, "```md\n- 代码内列表\n");
        assert_eq!(u, fence_doc);

        let fence_quote = "~~~\n> 代码内引用";
        let (a, u) = run_enter("fence-quote", fence_quote, 1, 7);
        assert_eq!(a, "~~~\n> 代码内引用\n");
        assert_eq!(u, fence_quote);

        // After closing fence, continuation works again
        let after_fence = "```\n- inside\n```\n- outside";
        let (a, u) = run_enter("after-fence", after_fence, 3, 9);
        assert_eq!(a, "```\n- inside\n```\n- outside\n- ");
        assert_eq!(u, after_fence);

        // CRLF line endings preserved on continuation
        let crlf_list = "- 第一行\r\n- 第二行";
        let (a, u) = run_enter("crlf-list", crlf_list, 1, 5);
        assert_eq!(a, "- 第一行\r\n- 第二行\r\n- ");
        assert_eq!(u, crlf_list);
    }

    #[test]
    fn plan043_native_same_value_repush_keeps_caret_and_history() {
        let mut fs = FontSystem::new();
        let mut clip = NullClipboard;
        let core = plan043_core("test-plan043-repush", "a\r\n# b\r\nc\r\n", &mut fs);
        core.set_cursor_position(1, 2);
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('X'), Some("X"), none_mods()), &mut clip);
        assert_eq!(core.text(), "a\r\n# Xb\r\nc\r\n");
        let before = core.cursor_info();
        let revision = core.revision();
        // What a view rebuild does on every frame while the bound value
        // has not changed: nothing may move and the history must survive.
        core.set_text("a\r\n# Xb\r\nc\r\n", &mut fs);
        assert_eq!(core.revision(), revision, "an unchanged re-push does not rewrite");
        assert_eq!(core.cursor_info(), before, "an unchanged re-push keeps the caret");
        // And after the source control is shown again following a preview.
        core.set_focused(false);
        core.set_focused(true);
        assert_eq!(core.cursor_info(), before, "re-focus keeps the caret");
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('z'), None, ctrl_mods()), &mut clip);
        assert_eq!(core.text(), "a\r\n# b\r\nc\r\n", "undo still reaches the pre-edit bytes");
    }

    #[test]
    fn plan043_native_readonly_leaves_the_loaded_bytes_alone() {
        let mut fs = FontSystem::new();
        let source = "\u{FEFF}---\r\ntitle: a\r\n---\r\n# 标题\r\n正文\r\n";
        let config = CodeEditorConfig {
            readonly: true,
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("test-plan043-readonly", config, &mut fs);
        core.set_focused(true);
        core.set_text(source, &mut fs);
        let mut clip = Plan043Clipboard(Some("x\ny\n".to_owned()));
        let revision = core.revision();
        core.set_cursor_position(3, 0);
        let mut out = core.handle_input(&mut fs, plan043_press(EditorKey::Char('X'), Some("X"), none_mods()), &mut clip);
        assert!(!out.text_changed, "readonly: typing does not change the text");
        out = core.handle_input(&mut fs, plan043_press(EditorKey::Enter, None, none_mods()), &mut clip);
        assert!(!out.text_changed, "readonly: Enter does not change the text");
        out = core.handle_input(&mut fs, plan043_press(EditorKey::Char('v'), None, ctrl_mods()), &mut clip);
        assert!(!out.text_changed, "readonly: paste does not change the text");
        out = core.handle_input(&mut fs, EditorInput::ImeCommit("中文".to_owned()), &mut clip);
        assert!(!out.text_changed, "readonly: IME commit does not change the text");
        core.handle_input(&mut fs, plan043_press(EditorKey::Right, None, none_mods()), &mut clip);
        assert_eq!(core.text(), source, "readonly: the bytes are the loaded bytes");
        assert_eq!(core.revision(), revision, "readonly: no edit revision");
        assert_eq!(core.cursor_info().1, 1, "readonly: the caret still moves");
        // Flipping readonly off is what a writable document gets.
        core.apply_config(&CodeEditorConfig::default(), &mut fs);
        core.set_cursor_position(3, 0);
        core.handle_input(&mut fs, plan043_press(EditorKey::Char('X'), Some("X"), none_mods()), &mut clip);
        assert!(core.text().starts_with("\u{FEFF}---\r\ntitle: a\r\n---\r\nX"), "writable: typing edits");
    }

    #[test]
    fn core_pipeline_types_selects_undoes_and_renders() {
        let mut fs = FontSystem::new();
        let config = CodeEditorConfig {
            lang: "rust".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("test-core-pipeline", config, &mut fs);
        core.set_focused(true);
        core.set_text("hello world", &mut fs);
        assert_eq!(core.text(), "hello world");

        let mut clip = NullClipboard;
        let press =
            |key: EditorKey, text: Option<&str>, m: EditorModifiers| EditorInput::KeyPressed {
                key,
                text: text.map(|t| t.to_owned()),
                modifiers: m,
            };

        // End + type
        let out = core.handle_input(&mut fs, press(EditorKey::End, None, none_mods()), &mut clip);
        assert!(out.cursor_changed);
        let out = core.handle_input(
            &mut fs,
            press(EditorKey::Char('!'), Some("!"), none_mods()),
            &mut clip,
        );
        assert!(out.text_changed && out.captured);
        assert_eq!(core.text(), "hello world!");

        // Shift+Home selects
        core.handle_input(
            &mut fs,
            EditorInput::ModifiersChanged(shift_mods()),
            &mut clip,
        );
        core.handle_input(
            &mut fs,
            press(EditorKey::Home, None, shift_mods()),
            &mut clip,
        );
        let (start, end) = core.editor_lock().selection_bounds().expect("selection");
        assert_eq!((start.index, end.index), (0, 12));

        // Undo removes the '!'
        core.handle_input(
            &mut fs,
            press(EditorKey::Char('z'), None, ctrl_mods()),
            &mut clip,
        );
        assert_eq!(core.text(), "hello world");

        // IME commit inserts
        core.handle_input(&mut fs, EditorInput::ImeCommit("你".to_owned()), &mut clip);
        assert!(core.text().contains('你'));

        // Ctrl+Backspace deletes a word
        core.handle_input(
            &mut fs,
            press(EditorKey::Backspace, None, ctrl_mods()),
            &mut clip,
        );
        assert!(!core.text().contains("你"));

        // Render contract: text + gutter + caret present
        let list = render::render(&core, &mut fs, 400.0, 300.0, None);
        assert!(!list.text_runs.is_empty(), "body text runs must be present");
        assert!(list.gutter.is_some(), "gutter section must be present");
        assert!(list.caret.is_some(), "caret must be placed");
        assert!(!list.gutter.as_ref().unwrap().numbers.is_empty());
        // PLAN-601 T-10: background derives from the ACTIVE theme's
        // Background token (stella dark by default), not a hardcoded preset.
        assert_eq!(
            list.background.map(|(_, c)| c),
            Some(crate::ui::code_editor::theme::active_code_theme(true, "indigo").background)
        );
    }

    #[test]
    fn ime_commit_undoes_and_redoes_as_one_edit() {
        let mut fs = FontSystem::new();
        let mut clipboard = NullClipboard;
        let cases = [
            ("single-line", "正文", EditorKey::End, none_mods(), "正文中", "正文中文"),
            ("after-newline", "标题", EditorKey::Enter, none_mods(), "标题\n", "标题\n文"),
            ("replace-selection", "原稿\n保留", EditorKey::Char('a'), ctrl_mods(), "原稿\n保留", "文"),
        ];
        for (case, source, start_key, modifiers, before, after) in cases {
            let core = CodeEditorCore::new(case, CodeEditorConfig::default(), &mut fs);
            core.set_focused(true);
            core.set_text(source, &mut fs);

            let press = |key, modifiers| EditorInput::KeyPressed { key, text: None, modifiers };
            core.handle_input(&mut fs, press(EditorKey::End, none_mods()), &mut clipboard);
            core.handle_input(&mut fs, press(start_key, modifiers), &mut clipboard);
            if case == "single-line" {
                core.handle_input(&mut fs, EditorInput::ImeCommit("中".to_owned()), &mut clipboard);
            }
            assert_eq!(core.text(), before, "{case}: before composition");
            let selected = core.selection_range();
            core.take_deltas();
            let preedit = core.handle_input(&mut fs, EditorInput::ImePreedit("wen".to_owned()), &mut clipboard);
            assert!(!preedit.text_changed, "{case}: preedit");
            let empty = core.handle_input(&mut fs, EditorInput::ImeCommit(String::new()), &mut clipboard);
            assert!(!empty.text_changed && core.preedit().is_none(), "{case}: empty commit");
            assert_eq!(core.selection_range(), selected, "{case}: empty commit preserves selection");
            assert!(core.take_deltas().1.is_empty(), "{case}: no composition deltas");

            core.handle_input(&mut fs, EditorInput::ImePreedit("wen".to_owned()), &mut clipboard);
            let commit = core.handle_input(&mut fs, EditorInput::ImeCommit("文".to_owned()), &mut clipboard);
            assert!(commit.text_changed && commit.captured, "{case}: commit");
            assert_eq!(core.text(), after, "{case}: committed text");
            assert_eq!(core.take_deltas().1.len(), 1, "{case}: one commit delta");
            assert!(core.selection_range().is_none(), "{case}: selection collapsed");

            core.handle_input(&mut fs, press(EditorKey::Char('z'), ctrl_mods()), &mut clipboard);
            assert_eq!(core.text(), before, "{case}: one undo");
            assert_eq!(core.selection_range(), selected, "{case}: undo restores selection");
            assert_eq!(core.take_deltas().1.len(), 1, "{case}: one undo delta");

            core.handle_input(&mut fs, press(EditorKey::Char('y'), ctrl_mods()), &mut clipboard);
            assert_eq!(core.text(), after, "{case}: one redo");
            assert!(core.selection_range().is_none(), "{case}: redo collapses selection");
            core.do_undo();
            assert_eq!(core.text(), before, "{case}: menu undo");
            assert_eq!(core.selection_range(), selected, "{case}: menu restores selection");
            core.do_redo();
            assert_eq!(core.text(), after, "{case}: menu redo");
        }
    }

    /// Plan 414 §4: the line-number gutter keeps at least two digit columns
    /// even for single-digit line counts.
    #[test]
    fn gutter_minimum_two_digits() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-gutter-min", CodeEditorConfig::default(), &mut fs);
        core.set_text("one line only", &mut fs);
        let list = render::render(&core, &mut fs, 400.0, 200.0, None);
        let gutter = list.gutter.expect("gutter present");
        assert_eq!(gutter.digits, 2, "short files keep a 2-digit slot");
    }

    /// Plan 414 §5 Phase A: block-opener lines (trim ends with `{`) carry a
    /// fold chevron; brace-free text carries none.
    #[test]
    fn gutter_fold_chevrons_on_block_openers() {
        let mut fs = FontSystem::new();
        let config = CodeEditorConfig {
            lang: "auto".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("test-gutter-folds", config, &mut fs);
        core.set_text(
            "// header
fn add(a int, b int) int {
    return a + b
}
",
            &mut fs,
        );
        let list = render::render(&core, &mut fs, 400.0, 200.0, None);
        let gutter = list.gutter.expect("gutter present");
        assert_eq!(gutter.folds.len(), 1, "one opener line (fn add ... brace)");
        // The chevron y matches the opener line's top (line 2 of 4).
        let expected_y = gutter
            .numbers
            .iter()
            .find(|n| n.number == 2)
            .map(|n| n.y)
            .expect("line 2 visible");
        assert!((gutter.folds[0].y - expected_y).abs() < 0.5);
        // Plan 428 P3: unfolded openers show the expanded state.
        assert!(!gutter.folds[0].folded, "fresh render: nothing folded yet");

        // Brace-free text has no fold markers.
        let core2 =
            CodeEditorCore::new("test-gutter-nofolds", CodeEditorConfig::default(), &mut fs);
        core2.set_text(
            "plain
text
only
",
            &mut fs,
        );
        let list2 = render::render(&core2, &mut fs, 400.0, 200.0, None);
        assert!(list2.gutter.expect("gutter").folds.is_empty());
    }

    /// PLAN-725 T-00①: content_height 无折叠快道与慢路径逐值等价——
    /// 无折叠时 hidden=0，快道 = total×line_height；有折叠时仍走
    /// fresh_fold_map 慢路径（收缩高度）。回归锚：快道不得改变任一
    /// 形态的高度报告。
    #[test]
    fn content_height_fold_fastpath_equivalence() {
        let mut fs = FontSystem::new();
        let config = CodeEditorConfig {
            lang: "auto".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("test-p725-height", config, &mut fs);
        core.set_text(
            "// header
fn add(a int, b int) int {
    return a + b
}
",
            &mut fs,
        );
        let lh = core.config.lock().unwrap().line_height();
        // 无折叠：快道 = 5 行（4 换行 + 1，rope 惯例）× 行高（fresh_fold_map
        // 空折叠集退化形态）。
        assert!((core.content_height() - 5.0 * lh).abs() < f32::EPSILON);
        // 折叠 fn 体（行 2 opener）：高度 = 可见行数 × 行高（语义对拍
        // fold_hidden_count——不硬编码折叠藏行数）。
        assert!(core.fold_toggle(1), "fold opener at line 2 (0-based 1)");
        let hidden = core.fold_hidden_count();
        assert!(hidden > 0, "folding hides at least the body line");
        assert!(
            (core.content_height() - (5.0 - hidden as f32) * lh).abs() < f32::EPSILON,
            "folded height = (5-{hidden})×lh"
        );
        // 再展开：回到 5 行（慢路径 → 快道值一致）。
        assert!(!core.fold_toggle(1));
        assert!((core.content_height() - 5.0 * lh).abs() < f32::EPSILON);
    }

    /// PLAN-731 T-01：fold 域 revision 缓存——命中零重扫（未编辑帧缓存
    /// 保持；AC-02 失效域窄化单测）。
    #[test]
    fn p731_fold_regions_cache_hit_no_rescan() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-p731-fold-cache-hit");
        code_editor_dispose(&key);
        let core = code_editor(&key, &CodeEditorConfig::default());
        code_editor_set_text(&key, "fn a() {\n    body\n}\nfn b() {\n    body\n}\n");

        let scans = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let s2 = scans.clone();
        let r1 = core.cached_fold_regions(move || {
            s2.fetch_add(1, Ordering::Relaxed);
            vec![fold::FoldRegion { opener: 0, end: 2 }]
        });
        let s3 = scans.clone();
        let r2 = core.cached_fold_regions(move || {
            s3.fetch_add(1, Ordering::Relaxed);
            vec![fold::FoldRegion { opener: 9, end: 9 }]
        });
        assert_eq!(scans.load(Ordering::Relaxed), 1, "revision 未变不得重扫");
        assert_eq!(r1, r2, "命中返回缓存同一区域集");
    }

    /// PLAN-731 T-01：编辑（revision bump）失效缓存——重扫一次后新值入缓。
    #[test]
    fn p731_fold_regions_cache_edit_invalidates() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-p731-fold-cache-inval");
        code_editor_dispose(&key);
        let core = code_editor(&key, &CodeEditorConfig::default());
        code_editor_set_text(&key, "fn a() {\n    body\n}\n");

        let scans = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let probe = |n: &std::sync::Arc<std::sync::atomic::AtomicUsize>| {
            let n = n.clone();
            move || {
                n.fetch_add(1, Ordering::Relaxed);
                Vec::new()
            }
        };
        let _ = core.cached_fold_regions(probe(&scans));
        // set_text → revision bump → 缓存失效。
        code_editor_set_text(&key, "fn b() {\n}\n");
        let _ = core.cached_fold_regions(probe(&scans));
        let _ = core.cached_fold_regions(probe(&scans));
        assert_eq!(
            scans.load(Ordering::Relaxed),
            2,
            "两次 revision 间各重扫一次；末次命中"
        );
    }

    /// PLAN-731 T-01：render 路径缓存等价——同一未编辑态两次 render，fold
    /// 区域/fold map 逐值一致（缓存不改变渲染语义）。
    #[test]
    fn p731_render_fold_cache_equivalence() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-p731-fold-cache-equiv");
        code_editor_dispose(&key);
        let config = CodeEditorConfig::default();
        let core = code_editor(&key, &config);
        core.set_text("fn a() {\n    body\n}\nplain\n", &mut FontSystem::new());

        let l1 = with_font_system(|fs| render::render(&core, fs, 400.0, 200.0, None));
        let hidden1 = l1.fold_hidden;
        let l2 = with_font_system(|fs| render::render(&core, fs, 400.0, 200.0, None));
        assert_eq!(l1.fold_hidden, l2.fold_hidden);
        assert_eq!(hidden1, l2.fold_hidden);
        // 折叠态一致性经 fresh_fold_map（同缓存源）。
        assert!(core.fold_toggle(0));
        assert_eq!(core.content_height(), 3.0 * config.line_height());
    }

    /// External-dirty handshake: natives mark, the widget consumes once.
    #[test]
    fn core_external_dirty_roundtrip() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-ext-dirty");
        code_editor_dispose(&key);
        let core = code_editor(&key, &CodeEditorConfig::default());
        assert!(!core.take_external_dirty(), "fresh core is clean");

        // Text-mutating natives mark the flag.
        code_editor_undo(&key);
        assert!(core.take_external_dirty());
        assert!(!core.take_external_dirty(), "consume-once semantics");

        // Copy must NOT mark (clipboard-only op).
        code_editor_clipboard_op(&key, ClipboardOp::Copy);
        assert!(!core.take_external_dirty(), "copy is not a text change");
        // PLAN-048 safe-cut contract: Cut with no selection (or failing OS clipboard)
        // returns false and must NOT mutate or spuriously mark external_dirty.
        let empty_cut_ok = code_editor_clipboard_op(&key, ClipboardOp::Cut);
        assert!(!empty_cut_ok, "cut on empty buffer returns false");
        assert!(!core.take_external_dirty(), "no-op cut must not mark dirty");
        // Redo marks external_dirty unconditionally.
        code_editor_redo(&key);
        assert!(core.take_external_dirty(), "redo marks external_dirty");
        // With text + selection, Cut marks external_dirty iff clipboard write succeeded.
        with_font_system(|fs| core.set_text("hello", fs));
        core.do_select_all();
        let cut_ok = code_editor_clipboard_op(&key, ClipboardOp::Cut);
        assert_eq!(
            core.take_external_dirty(),
            cut_ok,
            "cut marks external_dirty iff cut succeeded"
        );
        code_editor_dispose(&key);
    }

    /// PLAN-089(musk T-09): readonly viewer — mutating keys (Char/Enter/
    /// Backspace/Ctrl+V chord) are swallowed at `handle_key`, navigation
    /// still moves the caret, and the menu undo/redo/clipboard natives
    /// refuse. The non-readonly twin keeps typing (regression guard).
    #[test]
    fn core_readonly_gates_mutating_keys_keeps_navigation() {
        // with_font_system + registry natives need the backend init first.
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);

        let mut fs = FontSystem::new();
        let cfg = CodeEditorConfig {
            readonly: true,
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("test-readonly-gate", cfg, &mut fs);
        core.set_text("hello world", &mut fs);

        with_font_system(|fs| {
            core.set_focused(true);
            // Mutating keys swallowed.
            for key in [EditorKey::Char('X'), EditorKey::Enter, EditorKey::Backspace] {
                core.handle_input(
                    fs,
                    EditorInput::KeyPressed {
                        key,
                        text: None,
                        modifiers: EditorModifiers::none(),
                    },
                    &mut NullClipboard,
                );
            }
            // Paste chord swallowed.
            core.handle_input(
                fs,
                EditorInput::KeyPressed {
                    key: EditorKey::Char('v'),
                    text: None,
                    modifiers: EditorModifiers {
                        control: true,
                        ..EditorModifiers::none()
                    },
                },
                &mut NullClipboard,
            );
            assert_eq!(
                core.text(),
                "hello world",
                "readonly swallows mutating keys"
            );

            // Navigation reaches the caret: Home → col 0.
            core.handle_input(
                fs,
                EditorInput::KeyPressed {
                    key: EditorKey::Home,
                    text: None,
                    modifiers: EditorModifiers::none(),
                },
                &mut NullClipboard,
            );
        });
        let (row, col, _) = core.cursor_info();
        assert_eq!((row, col), (0, 0), "Home motion works in readonly");

        // Menu undo/redo refuse on a registry-registered readonly editor
        // (Copy-only exemption asserted in core_external_dirty_roundtrip).
        let ro_key = storage_key("test-readonly-menu");
        code_editor_dispose(&ro_key);
        let ro_cfg = CodeEditorConfig {
            readonly: true,
            ..CodeEditorConfig::default()
        };
        let _ro = code_editor(&ro_key, &ro_cfg);
        assert!(!code_editor_undo(&ro_key), "menu undo refused");
        assert!(!code_editor_redo(&ro_key), "menu redo refused");
        code_editor_dispose(&ro_key);

        // Non-readonly twin still types (gate is config-scoped).
        let mut fs2 = FontSystem::new();
        let live = CodeEditorCore::new("test-readonly-live", CodeEditorConfig::default(), &mut fs2);
        live.set_text("abc", &mut fs2);
        with_font_system(|fs| {
            live.set_focused(true);
            live.handle_input(
                fs,
                EditorInput::KeyPressed {
                    key: EditorKey::End,
                    text: None,
                    modifiers: EditorModifiers::none(),
                },
                &mut NullClipboard,
            );
            live.handle_input(
                fs,
                EditorInput::KeyPressed {
                    key: EditorKey::Char('d'),
                    text: Some("d".to_owned()),
                    modifiers: EditorModifiers::none(),
                },
                &mut NullClipboard,
            );
        });
        assert_eq!(live.text(), "abcd", "non-readonly typing unchanged");
    }

    /// Config diffs: wrap toggling flips the horizontal scrollbar, and vi
    /// mode on top of wrap keeps the cursor anchored (line 0). This test sat
    /// dead (no `#[test]`) after an editing accident — reactivated with the
    /// 413 search-highlight fix batch.
    #[test]
    fn core_config_diff_toggles_wrap_and_vi() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-core-config", CodeEditorConfig::default(), &mut fs);
        core.set_text("aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii jjjj", &mut fs);
        let list = render::render(&core, &mut fs, 120.0, 100.0, None);
        assert!(
            list.scrollbar_h.is_some(),
            "wide single line in a narrow viewport shows the h scrollbar"
        );

        let wrapped = CodeEditorConfig {
            wrap: true,
            ..CodeEditorConfig::default()
        };
        core.apply_config(&wrapped, &mut fs);
        let vi = CodeEditorConfig {
            vi: true,
            wrap: true,
            ..CodeEditorConfig::default()
        };
        core.apply_config(&vi, &mut fs);
        let (line, _col, _sel) = core.cursor_info();
        assert_eq!(line, 0);
    }

    #[test]
    fn core_search_highlights_and_finds() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-core-search", CodeEditorConfig::default(), &mut fs);
        core.set_text(
            "let alpha = 1;
let beta = alpha + 2;
",
            &mut fs,
        );

        // No pattern → no matches.
        let list = render::render(&core, &mut fs, 400.0, 200.0, None);
        assert!(list.search_matches.is_empty());

        // Highlight matches on visible lines.
        assert!(core.set_search("alpha"));
        assert!(!core.set_search("alpha")); // diffed no-op
        let list = render::render(&core, &mut fs, 400.0, 200.0, None);
        assert_eq!(list.search_matches.len(), 2, "alpha appears twice");

        // Invalid regex clears highlighting without panicking.
        assert!(core.set_search("(unclosed"));
        let list = render::render(&core, &mut fs, 400.0, 200.0, None);
        assert!(list.search_matches.is_empty());

        // find_next jumps + selects (case-insensitive).
        assert!(core.set_search("BETA"));
        assert!(core.find_next(&mut fs));
        let (line, _col, sel) = core.cursor_info();
        assert_eq!(line, 1);
        assert_eq!(sel, 4); // "beta" is 4 bytes
        let no_more = core.set_search("zzz-not-there");
        assert!(no_more);
        assert!(!core.find_next(&mut fs));
    }

    #[test]
    fn registry_lru_caps_growth() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let config = CodeEditorConfig::default();
        // Fill beyond the cap with distinct keys.
        for i in 0..40 {
            let _ = code_editor(&storage_key(&format!("lru-{i}")), &config);
        }
        assert!(
            code_editor_count() <= 32,
            "registry must stay within the LRU cap, got {}",
            code_editor_count()
        );
        // Recently used keys survive.
        assert!(code_editor_text(&storage_key("lru-39")).is_some());
        assert!(
            code_editor_text(&storage_key("lru-0")).is_none(),
            "oldest swept"
        );
    }

    // ── global registry keying (Plan 413 §5.4) ──────────────────────────

    // Uses the crate-shared registry test lock (see REGISTRY_TEST_LOCK
    // at the core module level).

    /// PLAN-626 rev2 T-08: wheel semantics — winit's wheel-down y is
    /// negative and must scroll DOWN (cosmic-text scroll.vertical grows
    /// downwards); hammering past the bottom must clamp (shape_until_scroll
    /// normalizes scroll.line instead of accumulating an unbounded vertical,
    /// which used to walk the whole file per frame = "not responding" on
    /// large files); wheel at a boundary is a no-op without repaint.
    #[test]
    fn plan626_wheel_direction_clamps_at_bottom_and_noops_at_boundary() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-wheel-clamp");
        code_editor_dispose(&key);
        let config = CodeEditorConfig::default();
        let line_height = config.line_height();
        let core = code_editor(&key, &config);
        let line_count = 60usize;
        let text = (0..line_count)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        with_font_system(|fs| core.set_text(&text, fs));
        // Simulate the iced draw-path sizing (render normally does this).
        with_font_system(|fs| {
            let mut editor = core.editor_lock();
            editor.with_buffer_mut(|b| b.set_size(fs, Some(300.0), Some(200.0)));
        });
        let scroll_of = || {
            with_font_system(|fs| {
                let editor = core.editor_lock();
                editor.with_buffer(|b| b.scroll())
            })
        };

        // 1) Wheel DOWN (winit y negative) scrolls down.
        with_font_system(|fs| core.handle_wheel(fs, 0.0, -3.0, false));
        let after_down = scroll_of();
        assert!(
            after_down.line > 0 || after_down.vertical > 0.0,
            "wheel down must scroll down, got {after_down:?}"
        );

        // 2) Hammering far past the bottom clamps and stays stable.
        for _ in 0..60 {
            with_font_system(|fs| core.handle_wheel(fs, 0.0, -3.0, false));
        }
        let bottom = scroll_of();
        let viewport_lines = (200.0 / line_height).floor().max(1.0);
        assert!(
            bottom.line as f32 + viewport_lines >= line_count as f32 - 1.0,
            "bottom must be reachable: scroll {bottom:?} vs {line_count} lines"
        );
        let out = with_font_system(|fs| core.handle_wheel(fs, 0.0, -3.0, false));
        assert_eq!(
            scroll_of(),
            bottom,
            "clamped at bottom: no further movement"
        );
        assert!(
            !out.request_redraw,
            "at-boundary wheel must not request a repaint"
        );

        // 3) Wheel UP past the top clamps back to line 0 / vertical 0.
        for _ in 0..80 {
            with_font_system(|fs| core.handle_wheel(fs, 0.0, 3.0, false));
        }
        let top = scroll_of();
        assert_eq!(top.line, 0, "top clamp");
        assert_eq!(top.vertical, 0.0, "top clamp");
        let out = with_font_system(|fs| core.handle_wheel(fs, 0.0, 3.0, false));
        assert!(
            !out.request_redraw,
            "at-top wheel must not request a repaint"
        );
    }

    /// PLAN-629 T-01: hosted-scroller contract — content height reporting,
    /// absolute-offset sync (coarse line + normalize), bottom clamping,
    /// fold shrink, and the caret offset readback.
    #[test]
    fn plan629_content_height_external_scroll_and_caret() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-scroller-sync");
        code_editor_dispose(&key);
        let config = CodeEditorConfig::default();
        let line_height = config.line_height();
        let core = code_editor(&key, &config);
        let text = "fn f() {
    a
    b
    c
}
"
        .to_string()
            + &(5..60)
                .map(|i| format!("fill {i}"))
                .collect::<Vec<_>>()
                .join(
                    "
",
                )
                .as_str();
        with_font_system(|fs| core.set_text(&text, fs));
        with_font_system(|fs| {
            let mut editor = core.editor_lock();
            editor.with_buffer_mut(|b| b.set_size(fs, Some(300.0), Some(200.0)));
        });

        // Height report: 60 lines, nothing folded.
        let h0 = core.content_height();
        assert!(
            (h0 - 60.0 * line_height).abs() < 1.0,
            "content height, got {h0}"
        );

        // Absolute-offset sync lands the viewport near the request.
        with_font_system(|fs| core.sync_external_scroll(fs, 300.0));
        let abs = with_font_system(|fs| {
            let editor = core.editor_lock();
            editor.with_buffer(|b| {
                let s = b.scroll();
                s.line as f32 * line_height + s.vertical
            })
        });
        assert!(
            (abs - 300.0).abs() <= line_height,
            "absolute offset ≈ request, got {abs}"
        );

        // Clamps past the bottom: content_height - viewport_h.
        with_font_system(|fs| core.sync_external_scroll(fs, 100_000.0));
        let abs_bottom = with_font_system(|fs| {
            let editor = core.editor_lock();
            editor.with_buffer(|b| {
                let s = b.scroll();
                s.line as f32 * line_height + s.vertical
            })
        });
        let want = (h0 - 200.0).max(0.0);
        assert!(
            (abs_bottom - want).abs() <= 2.0 * line_height,
            "bottom clamp ≈ {want}, got {abs_bottom}"
        );

        // Folding the fn block hides its 4-line body (lines 1-4 — the `…`
        // marker rides on the opener line), shrinking the height by 4 lines.
        core.fold_toggle(0);
        let h1 = core.content_height();
        assert!(
            (h1 - (h0 - 4.0 * line_height)).abs() < 1.0,
            "fold shrink: {h0} -> {h1}"
        );

        // Caret readback: computed directly, no render dependency — the
        // caret sits on line 0 (the visible fold opener), content y 0.
        let caret = core.caret_offset_y();
        assert!(
            matches!(caret, Some(y) if y.abs() < line_height),
            "caret offset at line 0 ≈ 0, got {caret:?}"
        );
        // Registry getter mirrors it.
        assert_eq!(
            code_editor_caret_offset_y(&key),
            core.caret_offset_y(),
            "registry getter matches core"
        );
    }

    /// PLAN-626 rev2 T-09: scrollbar drag — pressing the thumb then moving
    /// must land shaped, normalized scroll (vertical zeroed, target lines
    /// shaped) so the next frame's layout_runs never degenerates (the old
    /// path left first_visible_line at usize::MAX → NaN scrollbar geometry →
    /// frozen drag).
    #[test]
    fn plan626_scrollbar_drag_lands_shaped_normalized_scroll() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-wheel-drag");
        code_editor_dispose(&key);
        let core = code_editor(&key, &CodeEditorConfig::default());
        let line_count = 60usize;
        let text = (0..line_count)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        with_font_system(|fs| core.set_text(&text, fs));

        // A render pass populates layout_info (scrollbar rects, visible
        // lines) exactly like the iced draw path does.
        with_font_system(|fs| {
            crate::ui::code_editor::core::render::render(&core, fs, 300.0, 200.0, None);
        });
        let sb = core
            .layout_info
            .lock()
            .unwrap()
            .scrollbar_v
            .clone()
            .expect("v scrollbar after render");

        // Press on the thumb, then drag well below it.
        let grab_y = sb.y + sb.h / 2.0;
        with_font_system(|fs| {
            core.handle_mouse_press(fs, EditorButton::Left, sb.x + 1.0, grab_y);
        });
        let drag_y = sb.y + sb.h * 4.0;
        with_font_system(|fs| core.handle_mouse_move(fs, sb.x + 1.0, drag_y));

        let (line, vertical) = with_font_system(|fs| {
            let editor = core.editor_lock();
            editor.with_buffer(|b| {
                let s = b.scroll();
                (s.line, s.vertical)
            })
        });
        assert!(
            line > 0,
            "dragging down must advance scroll.line, got {line}"
        );
        assert!(
            vertical.abs() < line_count as f32 * 100.0,
            "vertical must stay normalized, got {vertical}"
        );

        // The next frame must be sane: finite scrollbar geometry.
        let list = with_font_system(|fs| {
            crate::ui::code_editor::core::render::render(&core, fs, 300.0, 200.0, None)
        });
        let sb2 = list.scrollbar_v.expect("scrollbar present after drag");
        assert!(
            sb2.thumb.x.is_finite() && sb2.thumb.y.is_finite(),
            "scrollbar geometry must stay finite after drag: {:?}",
            sb2.thumb
        );
    }

    /// Test font-system callback: one process-wide FontSystem behind a
    /// RwLock, mirroring the iced adapter's install.
    fn test_font_system(with: &mut dyn FnMut(&mut FontSystem)) {
        static FS: OnceLock<RwLock<FontSystem>> = OnceLock::new();
        let fs = FS.get_or_init(|| RwLock::new(FontSystem::new()));
        let mut guard = fs.write().unwrap();
        with(&mut guard);
    }

    #[test]
    fn registry_keys_dispose_and_recreates() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-registry-key");
        code_editor_dispose(&key);

        let config = CodeEditorConfig {
            lang: "rust".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = code_editor(&key, &config);
        with_font_system(|fs| core.set_text("one", fs));
        assert_eq!(code_editor_text(&key).as_deref(), Some("one"));
        assert_eq!(code_editor_cursor(&key).map(|(l, _, _)| l), Some(0));

        // Same key returns the same instance (config diffed, text kept).
        let again = code_editor(&key, &config);
        assert_eq!(again.text(), "one");
        assert_eq!(code_editor_count() >= 1, true);

        // Dispose drops the registration; a new core starts fresh.
        code_editor_dispose(&key);
        assert_eq!(code_editor_text(&key), None);
        let fresh = code_editor(&key, &config);
        assert_eq!(fresh.text(), "");

        // Programmatic set-text by key (MCP automation path).
        assert!(code_editor_set_text(&key, "changed"));
        assert!(!code_editor_set_text(&key, "changed")); // no-op on equal
        assert_eq!(code_editor_text(&key).as_deref(), Some("changed"));
    }

    /// Plan 413 regression: a view rebuild re-syncs the DSL content value on
    /// every frame; re-pushing an UNCHANGED value must not revert the user's
    /// in-progress edits (the naive current-text diff did exactly that).
    #[test]
    fn registry_resync_does_not_clobber_user_edits() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-resync-keeps-edit");
        code_editor_dispose(&key);
        let config = CodeEditorConfig {
            lang: "rust".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = code_editor(&key, &config);
        // First external push seeds the editor (top-level: the registry
        // wrapper takes the font-system lock internally — must never be
        // called from inside a with_font_system closure, it would deadlock).
        assert!(code_editor_set_text(&key, "hello world"));
        // A keystroke diverges the live text from the external value.
        with_font_system(|fs| {
            core.set_focused(true);
            core.handle_input(
                fs,
                EditorInput::KeyPressed {
                    key: EditorKey::End,
                    text: None,
                    modifiers: EditorModifiers::none(),
                },
                &mut NullClipboard,
            );
            core.handle_input(
                fs,
                EditorInput::KeyPressed {
                    key: EditorKey::Char('!'),
                    text: Some("!".to_owned()),
                    modifiers: EditorModifiers::none(),
                },
                &mut NullClipboard,
            );
        });
        assert_eq!(core.text(), "hello world!");
        // View rebuild re-syncs the SAME external value — the user's edit
        // must survive.
        assert!(!code_editor_set_text(&key, "hello world"));
        assert_eq!(
            core.text(),
            "hello world!",
            "unchanged re-sync must not revert the user's edit"
        );
        // A genuinely changed external value still rewrites.
        assert!(code_editor_set_text(&key, "reset"));
        assert_eq!(core.text(), "reset");
    }

    // ── Plan 673 T-01: unified delta queue (read side) ─────────────────

    /// PLAN-687: bulk load endpoint — text lands in one pass, the
    /// full-replace delta is drained (queue empty after), `last_external`
    /// stays untouched (guard posture mirrors `code_editor_edit`), and the
    /// return is the byte total. Missing editor/file → None.
    #[test]
    fn load_file_sets_text_drains_delta_and_skips_last_external() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-load-file-687");
        code_editor_dispose(&key);
        let config = CodeEditorConfig::default();
        let core = code_editor(&key, &config);
        // Stale-bound guard alignment, as the downstream caller does
        // (editor_store RunPendingLoad protocol). Return value is
        // irrelevant (fresh core may already hold last_external ==
        // Some("")); what matters is the post-load re-push below staying
        // a guard no-op.
        let _ = code_editor_set_text(&key, "");
        let dir = std::env::temp_dir().join("auto_lang_load_file_687");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("load.txt");
        std::fs::write(&p, b"fn main() { 42 }\n// CJK \xe4\xbd\xa0\xe5\xa5\xbd\n").unwrap();
        let n = code_editor_load_file(&key, p.to_str().unwrap())
            .expect("load must succeed for a registered editor");
        assert_eq!(n, 31, "byte total of the loaded file");
        assert!(core.text().contains("fn main()"));
        assert!(core.text().contains("CJK"));
        // Delta queue drained by the endpoint itself.
        let (_, deltas) = core.take_deltas();
        assert!(deltas.is_empty(), "load must not leave a resident delta");
        // last_external untouched: a re-push of the stale bound value ("")
        // must remain a no-op (the loaded text survives view rebuilds).
        assert!(!code_editor_set_text(&key, ""));
        assert!(core.text().contains("fn main()"));
        // Missing editor / missing file → None.
        assert!(code_editor_load_file("no-such-editor-687", p.to_str().unwrap()).is_none());
        assert!(
            code_editor_load_file(&key, dir.join("definitely_missing.txt").to_str().unwrap())
                .is_none()
        );
        code_editor_dispose(&key);
        std::fs::remove_file(&p).ok();
    }

    // ── PLAN-701 供①: rope→disk direct write (code_editor_save) ────────

    /// PLAN-701 T-03: save writes the ROPE bytes bare (zero full-text VM
    /// transit is a runtime property; the testable half is the byte 对拍:
    /// CRLF content round-trips load→save byte-identical — the endpoint
    /// neither prepends a BOM nor rewrites EOL, front wrapping stays the
    /// consumer's concern). Missing editor / unwritable path → false.
    #[test]
    fn save_writes_rope_bytes_bare_and_reports_failures() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-save-701");
        code_editor_dispose(&key);
        let config = CodeEditorConfig::default();
        let core = code_editor(&key, &config);
        let dir = std::env::temp_dir().join("auto_lang_save_701");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("save_src.txt");
        let dst = dir.join("save_dst.txt");
        // CRLF + CJK payload: byte fidelity is the contract (裸写).
        let payload: &[u8] = b"fn main() { 42 }\r\n// CJK \xe4\xbd\xa0\xe5\xa5\xbd\r\ntail";
        std::fs::write(&src, payload).unwrap();
        std::fs::remove_file(&dst).ok();
        let loaded = code_editor_load_file(&key, src.to_str().unwrap()).expect("load");
        assert_eq!(loaded, payload.len() as i64);
        assert!(
            code_editor_save(&key, dst.to_str().unwrap()),
            "save must succeed"
        );
        let written = std::fs::read(&dst).expect("dst readable");
        assert_eq!(
            written, payload,
            "save must write the rope bytes bare (CRLF preserved, no BOM, no EOL rewrite)"
        );
        // In-editor edits (outside the load path) are visible to save too:
        // edit the rope, save again, bytes follow.
        assert!(code_editor_edit(&key, 0, 2, "FN"));
        assert!(code_editor_save(&key, dst.to_str().unwrap()));
        let written2 = std::fs::read(&dst).unwrap();
        assert_eq!(&written2[..2], b"FN", "post-edit save persists the edit");
        // Missing editor → false; unwritable path (dir-as-file) → false.
        assert!(!code_editor_save(
            "no-such-editor-701",
            dst.to_str().unwrap()
        ));
        assert!(!code_editor_save(&key, dir.to_str().unwrap()));
        code_editor_dispose(&key);
        std::fs::remove_file(&src).ok();
        std::fs::remove_file(&dst).ok();
    }

    // ── PLAN-701 供②a: set-cursor (write side of code_editor_cursor) ───

    /// PLAN-701 T-04: 0-based (line, char col) placement — the read-side
    /// convention. In-range placement lands exactly (selection dropped);
    /// out-of-range line/col clamp (last line / line end); missing editor
    /// → false.
    #[test]
    fn set_cursor_places_clamps_and_reports_missing() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-set-cursor-701");
        code_editor_dispose(&key);
        let config = CodeEditorConfig::default();
        let core = code_editor(&key, &config);
        code_editor_set_text(&key, "abc\n你好de\nxyz");
        // In-range: line 1, char col 2 (multi-byte line — char col, not byte).
        assert!(code_editor_set_cursor(&key, 1, 2));
        assert_eq!(
            code_editor_cursor(&key),
            Some((1, 2, 0)),
            "0-based line/char-col round-trip"
        );
        // Out-of-range line clamps to last; out-of-range col clamps to EOL.
        assert!(code_editor_set_cursor(&key, 99, 0));
        assert_eq!(code_editor_cursor(&key).map(|(l, _, _)| l), Some(2));
        assert!(code_editor_set_cursor(&key, 0, 999));
        assert_eq!(
            code_editor_cursor(&key),
            Some((0, 3, 0)),
            "col clamps to line char count"
        );
        // Missing editor → false.
        assert!(!code_editor_set_cursor("no-such-editor-701", 0, 0));
        code_editor_dispose(&key);
    }

    /// PLAN-701 供②b: the scroll registry handle convention — raw
    /// `editor-scroll-{key}` (the iced widget Id), NOT storage-key prefixed.
    #[test]
    fn editor_scroll_handle_shape() {
        assert_eq!(editor_scroll_handle("main"), "editor-scroll-main");
    }

    /// A successful `set_text` rewrite pushes exactly one full-replace
    /// delta: `start: 0`, `end` = byte length of the pre-rewrite text,
    /// `replacement` = the new text (§4.3).
    #[test]
    fn set_text_pushes_full_replace_delta() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-delta-set-text", CodeEditorConfig::default(), &mut fs);
        // Fresh core: old text is empty → old_len 0.
        core.set_text("hello world", &mut fs);
        let (rev, deltas) = core.take_deltas();
        assert_eq!(rev, 1, "one edit bumps the watermark to 1");
        assert_eq!(
            deltas,
            vec![TextDelta {
                start: 0,
                end: 0,
                replacement: "hello world".to_string()
            }]
        );
        // Second rewrite: end = byte length of the PREVIOUS text (11 bytes).
        core.set_text("héllo", &mut fs);
        let (rev2, deltas2) = core.take_deltas();
        assert_eq!(rev2, 2);
        assert_eq!(
            deltas2,
            vec![TextDelta {
                start: 0,
                end: 11,
                replacement: "héllo".to_string()
            }]
        );
    }

    /// Core-level no-change `set_text` (same text twice) rewrites nothing
    /// and therefore pushes nothing — no noise deltas.
    #[test]
    fn set_text_no_change_pushes_nothing() {
        let mut fs = FontSystem::new();
        let core =
            CodeEditorCore::new("test-delta-no-change", CodeEditorConfig::default(), &mut fs);
        core.set_text("same", &mut fs);
        let (_, deltas) = core.take_deltas();
        assert_eq!(deltas.len(), 1);
        core.set_text("same", &mut fs); // early return — no rewrite
        let (_, deltas) = core.take_deltas();
        assert!(
            deltas.is_empty(),
            "no-change set_text must not push a delta"
        );
    }

    /// Plan 673 §4.2 registry read面: `code_editor_delta` serializes
    /// `{"revision":N,"deltas":[...]}`, drains destructively (a second call
    /// at the same watermark returns `"deltas":[]`), and tracks old_len
    /// across successive edits.
    #[test]
    fn registry_code_editor_delta_destructive_read() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-delta-registry");
        code_editor_dispose(&key);
        let config = CodeEditorConfig {
            lang: "rust".to_owned(),
            ..CodeEditorConfig::default()
        };
        let _core = code_editor(&key, &config);

        // Unknown key → None (mirrors code_editor_text).
        assert!(code_editor_delta("no-such-editor-673").is_none());

        assert!(code_editor_set_text(&key, "hello"));
        let json = code_editor_delta(&key).expect("delta envelope");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["revision"], serde_json::json!(1));
        assert_eq!(
            v["deltas"],
            serde_json::json!([{"start": 0, "end": 0, "replacement": "hello"}])
        );

        // Destructive read: second call drains nothing new, same watermark,
        // shape恒定 (no special-casing to an empty string).
        let json2 = code_editor_delta(&key).expect("delta envelope");
        assert_eq!(json2, r#"{"revision":1,"deltas":[]}"#);

        // The next edit queues the next delta at the next watermark
        // (old_len = 5 bytes of "hello").
        assert!(code_editor_set_text(&key, "hello!"));
        let json3 = code_editor_delta(&key).expect("delta envelope");
        let v3: serde_json::Value = serde_json::from_str(&json3).unwrap();
        assert_eq!(v3["revision"], serde_json::json!(2));
        assert_eq!(
            v3["deltas"],
            serde_json::json!([{"start": 0, "end": 5, "replacement": "hello!"}])
        );
    }

    // ── Plan 673 T-02: write side + three-source same stream ───────────

    /// `derive_interval` (pure): the single minimal contiguous interval,
    /// scanned on char boundaries only — mid-string insertion, multi-byte
    /// CJK deletion, 4-byte emoji replacement, append, whole-doc replace,
    /// and no-change → None.
    #[test]
    fn push_delta_from_texts_interval_derivation() {
        let d = |old: &str, new: &str| CodeEditorCore::derive_interval(old, new);

        // Mid-string insertion (suffix absorbs the shared " world").
        assert_eq!(
            d("hello world", "hello brave world"),
            Some(TextDelta {
                start: 6,
                end: 6,
                replacement: "brave ".to_string()
            })
        );
        // Deletion of a CJK char (3-byte boundaries).
        assert_eq!(
            d("你好world", "你world"),
            Some(TextDelta {
                start: 3,
                end: 6,
                replacement: "".to_string()
            })
        );
        // Replacement touching a 4-byte emoji.
        assert_eq!(
            d("a😀b", "a🎉b"),
            Some(TextDelta {
                start: 1,
                end: 5,
                replacement: "🎉".to_string()
            })
        );
        // Append at the end.
        assert_eq!(
            d("abc", "abc!"),
            Some(TextDelta {
                start: 3,
                end: 3,
                replacement: "!".to_string()
            })
        );
        // Whole-document replace.
        assert_eq!(
            d("old", "new"),
            Some(TextDelta {
                start: 0,
                end: 3,
                replacement: "new".to_string()
            })
        );
        // No change → None.
        assert_eq!(d("same", "same"), None);
    }

    /// T-05: the commit path applies the derived interval to the ROPE
    /// (document source of truth) and queues the same interval as the delta —
    /// rope, buffer view, and delta stream cannot drift by construction.
    #[test]
    fn commit_derived_edit_syncs_rope_and_delta() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-delta-commit", CodeEditorConfig::default(), &mut fs);
        core.set_text("hello world", &mut fs);
        core.take_deltas();
        // Simulate a typed edit: pre-edit rope text + post-edit buffer text.
        core.push_delta_from_texts("hello world", "hello brave world");
        assert_eq!(
            core.text(),
            "hello brave world",
            "rope must receive the derived interval"
        );
        assert_eq!(
            core.take_deltas().1,
            vec![TextDelta {
                start: 6,
                end: 6,
                replacement: "brave ".to_string()
            }]
        );
        // No-change commit: rope untouched, nothing queued.
        core.push_delta_from_texts(core.text().as_str(), "hello brave world");
        assert_eq!(core.text(), "hello brave world");
        assert!(core.take_deltas().1.is_empty());
    }

    /// `code_editor_edit` three forms produce the EXACT caller-interval delta
    /// (not a prefix/suffix derivation); invalid input is refused and queues
    /// nothing (报错不静默).
    #[test]
    fn registry_code_editor_edit_forms_and_validation() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        set_font_system_call(test_font_system);
        let key = storage_key("test-edit-registry");
        code_editor_dispose(&key);
        let config = CodeEditorConfig {
            lang: "rust".to_owned(),
            ..CodeEditorConfig::default()
        };
        let _core = code_editor(&key, &config);
        assert!(code_editor_set_text(&key, "hello world"));
        // Drain the seeding full-replace delta.
        let (_, initial) = code_editor_with(&key, |c| c.take_deltas()).unwrap();
        assert_eq!(initial.len(), 1);

        // Insert form (start == end).
        assert!(code_editor_edit(&key, 5, 5, ","));
        let (_, d) = code_editor_with(&key, |c| c.take_deltas()).unwrap();
        assert_eq!(
            d,
            vec![TextDelta {
                start: 5,
                end: 5,
                replacement: ",".to_string()
            }]
        );
        assert_eq!(code_editor_text(&key).as_deref(), Some("hello, world"));

        // Replace form.
        assert!(code_editor_edit(&key, 0, 5, "goodbye"));
        let (_, d) = code_editor_with(&key, |c| c.take_deltas()).unwrap();
        assert_eq!(
            d,
            vec![TextDelta {
                start: 0,
                end: 5,
                replacement: "goodbye".to_string()
            }]
        );
        assert_eq!(code_editor_text(&key).as_deref(), Some("goodbye, world"));

        // Delete form (empty replacement): drop ", world" (bytes 7..14).
        assert!(code_editor_edit(&key, 7, 14, ""));
        let (_, d) = code_editor_with(&key, |c| c.take_deltas()).unwrap();
        assert_eq!(
            d,
            vec![TextDelta {
                start: 7,
                end: 14,
                replacement: "".to_string()
            }]
        );
        assert_eq!(code_editor_text(&key).as_deref(), Some("goodbye"));

        // Invalid: start > end, out of bounds, non-char boundary on CJK —
        // all refused, queue untouched.
        assert!(!code_editor_edit(&key, 4, 2, "x"));
        assert!(!code_editor_edit(&key, 0, 99, "x"));
        assert!(code_editor_set_text(&key, "你好"));
        let _ = code_editor_with(&key, |c| c.take_deltas()); // drain the reseed
        assert!(!code_editor_edit(&key, 1, 3, "x"));
        assert!(!code_editor_edit(&key, 3, 1, "x"));
        let (_, d) = code_editor_with(&key, |c| c.take_deltas()).unwrap();
        assert!(d.is_empty(), "invalid edits must queue nothing");
        // Unknown key → false.
        assert!(!code_editor_edit("no-such-editor-673", 0, 0, "x"));
    }

    /// Plan 673 §4.3 三来源同流: an agent structured write, a human typed
    /// keystroke, and an undo land in ONE ordered delta queue — the exact
    /// interval sequence a consumer of `code_editor_delta` would apply.
    #[test]
    fn three_sources_share_one_delta_stream() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-delta-3src", CodeEditorConfig::default(), &mut fs);
        core.set_text("fn main() {", &mut fs);
        core.take_deltas(); // drain the seeding full-replace

        // Source 1: agent structured write (insert at the top).
        assert!(core.edit(0, 0, "// ", &mut fs));
        // Source 2: human typing — End, then '!'.
        core.set_focused(true);
        let mut clip = NullClipboard;
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::End,
                text: None,
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('!'),
                text: Some("!".to_owned()),
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        // Source 3: undo (native menu path) removes the typed '!'.
        core.do_undo();

        let (_, deltas) = core.take_deltas();
        assert_eq!(
            deltas,
            vec![
                TextDelta {
                    start: 0,
                    end: 0,
                    replacement: "// ".to_string()
                },
                TextDelta {
                    start: 14,
                    end: 14,
                    replacement: "!".to_string()
                },
                TextDelta {
                    start: 14,
                    end: 15,
                    replacement: "".to_string()
                },
            ],
            "agent write, typed keystroke and undo must share one ordered stream"
        );
        assert_eq!(core.text(), "// fn main() {");
    }

    /// Plan 413 §6.4 performance criterion: a ~1MB source shapes and renders
    /// without pathological stalls. Ignored by default (slow init); run with
    /// `cargo test --lib code_editor -- --ignored`.
    #[test]
    #[ignore = "perf smoke: ~1MB shaping"]
    fn large_file_renders() {
        set_font_system_call(test_font_system);
        let line = "    let value = compute_something(x_i + y_i * 3) / total; // keep going\n";
        let n_lines = 1_000_000 / line.len();
        let big: String = line.repeat(n_lines);
        let config = CodeEditorConfig {
            lang: "rust".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = code_editor(&storage_key("test-large"), &config);
        let t0 = std::time::Instant::now();
        code_editor_set_text(&storage_key("test-large"), &big);
        let set = t0.elapsed();
        // Optional: give the background syntax warm-up time to finish, to
        // measure the warmed cold-render (AUTO_CE_WARMUP_WAIT=1).
        if std::env::var("AUTO_CE_WARMUP_WAIT").is_ok() {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        let t1 = std::time::Instant::now();
        let list = with_font_system(|fs| render::render(&core, fs, 800.0, 600.0, None));
        let rendered = t1.elapsed();
        let t2 = std::time::Instant::now();
        with_font_system(|fs| render::render(&core, fs, 800.0, 600.0, None));
        let rendered2 = t2.elapsed();
        assert!(!list.text_runs.is_empty());
        assert!(list.gutter.is_some());
        // shape_as_needed only shapes the visible window; both phases stay
        // well under a frame budget on a dev machine (generous CI margin).
        assert!(set.as_secs() < 10, "set_text took {set:?}");
        assert!(rendered.as_secs() < 10, "render took {rendered:?}");
        eprintln!("large file: set={set:?} render1={rendered:?} render2={rendered2:?}");
    }

    /// Plan 673 T-05 S3 — 100MB smoke receipt (AC-05 material for plan §9).
    /// Ignored by default (CI unaffected, no heavy-tier registration); run
    /// manually and capture the printed receipts:
    ///   cargo test -p auto-lang --lib --features ui-iced smoke_100mb -- --ignored --nocapture
    ///
    /// Generates ~100MB of varied-length code-ish lines in the system temp
    /// dir (deleted after). Phase receipts:
    ///   1. open        — rope build + full initial buffer materialization
    ///   2. summaries   — O(1) root accessors under repetition
    ///   3. locate      — line_start_byte + byte_to_point at 100 depths
    ///   4. typed edit  — ONE keystroke via handle_input (the wrapper's
    ///                    before/after snapshots are the honest current-state
    ///                    per-keystroke cost — windowing/local-diff deferred)
    ///   5. agent edit  — code_editor_edit path (full O(n) rewrite receipt)
    ///   6. save        — text() readout through the rope
    ///   7. concurrency — snapshot to_string on a worker thread while the
    ///                    main rope takes edits (snapshot isolation receipt)
    ///
    /// No cross-platform RSS in-repo: peak is approximated by holding the
    /// corpus (100MB) + rope + buffer + one readout copy, and reported as
    /// the corpus size + phase notes instead.
    #[test]
    #[ignore = "100MB smoke: manual receipt run only (Plan 673 T-05 S3)"]
    fn smoke_100mb_rope_receipts() {
        use std::time::Instant;

        // ── corpus generation (~100MB, varied line lengths) ──
        let t_gen = Instant::now();
        let target_bytes = 100 * 1024 * 1024usize;
        let templates = [
            "    let value_{i} = compute_something(x_{i} + y_{i} * 3) / total_{i};",
            "    if value_{i} > threshold {{ return fallback({i}); }}",
            "    // comment line padding to vary lengths a bit more {i}",
            "fn helper_{i}(a int, b int) int {{",
            "    return a + b - {i}",
            "}}",
        ];
        let mut text = String::with_capacity(target_bytes + 4096);
        let mut i = 0usize;
        while text.len() < target_bytes {
            let t = templates[i % templates.len()];
            let mut line = t.replace("{i}", &i.to_string());
            // Vary length deterministically within a small band.
            let extra = i % 17;
            line.push_str(&" ".repeat(extra));
            line.push('\n');
            text.push_str(&line);
            i += 1;
        }
        let path = std::env::temp_dir().join("auto_lang_673_smoke_100mb.txt");
        std::fs::write(&path, &text).unwrap();
        println!(
            "[receipt] corpus: {} bytes, {} lines (gen {:?}, {:?} avg/line)",
            text.len(),
            text.bytes().filter(|&b| b == b'\n').count() + 1,
            t_gen.elapsed(),
            t_gen.elapsed() / i.max(1) as u32,
        );

        let mut fs = FontSystem::new();
        let config = CodeEditorConfig {
            lang: "rust".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("smoke-100mb", config, &mut fs);

        // ── Phase 1: open (rope build + full buffer materialization) ──
        let t = Instant::now();
        core.set_text(&text, &mut fs);
        let open = t.elapsed();
        let lines = core.doc.lock().unwrap().line_count();
        println!("[receipt] phase 1 open: {open:?} (rope build + materialize {lines} lines)");

        // ── Phase 2: O(1) summaries ──
        let t = Instant::now();
        for _ in 0..100_000 {
            std::hint::black_box(core.doc.lock().unwrap().line_count());
            std::hint::black_box(core.doc.lock().unwrap().len_bytes());
        }
        println!(
            "[receipt] phase 2 summaries: {:?} for 100k×(line_count+len_bytes)",
            t.elapsed()
        );

        // ── Phase 3: locate at 100 depths (O(log n) each) ──
        let t = Instant::now();
        let mut check = 0usize;
        {
            let doc = core.doc.lock().unwrap();
            for k in 0..100 {
                let line = (lines - 2) * k / 100;
                let b = doc.line_start_byte(line);
                assert_eq!(doc.byte_to_point(b), (line, 0));
                check += b;
            }
        }
        println!("[receipt] phase 3 locate: {:?} for 100×(line_start_byte+byte_to_point) (checksum {check})", t.elapsed());

        // ── Phase 4: one typed keystroke at EOF (wrapper snapshot cost) ──
        core.set_focused(true);
        let t = Instant::now();
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('!'),
                text: Some("!".to_owned()),
                modifiers: EditorModifiers::none(),
            },
            &mut NullClipboard,
        );
        println!(
            "[receipt] phase 4 typed edit (1 keystroke, incl. O(n) snapshots): {:?}",
            t.elapsed()
        );

        // ── Phase 5: agent edit (code_editor_edit = full rewrite path) ──
        let mid = text.len() / 2;
        let t = Instant::now();
        assert!(core.edit(mid, mid, "// agent\n", &mut fs));
        let agent = t.elapsed();
        assert!(core.edit(mid, mid + 9, "", &mut fs));
        println!(
            "[receipt] phase 5 agent edit: {agent:?} (edit + inverse, full O(n) rewrite each)"
        );

        // ── Phase 6: save readout through the rope ──
        let expected_len = core.text().len(); // corpus + phase-4 '!' (phase 5 cancels out)
        let t = Instant::now();
        let saved = core.text();
        let save = t.elapsed();
        assert_eq!(
            saved.len(),
            expected_len,
            "save readout must match the live document"
        );
        println!(
            "[receipt] phase 6 save readout: {save:?} for {} bytes",
            saved.len()
        );

        // ── Phase 7: snapshot isolation under concurrent edits ──
        let snap = core.doc.lock().unwrap().snapshot();
        let t = Instant::now();
        let worker = std::thread::spawn(move || {
            let tw = Instant::now();
            let s = snap.to_string();
            (s.len(), tw.elapsed())
        });
        {
            let mut doc = core.doc.lock().unwrap();
            for k in 0..100 {
                let at = doc.line_start_byte(k * 1000);
                doc.insert_bytes(at, "// x\n");
                doc.delete_bytes(at, at + 5);
            }
        }
        let (snap_len, snap_time) = worker.join().unwrap();
        assert_eq!(
            snap_len, expected_len,
            "snapshot sees the frozen pre-edit document"
        );
        println!(
            "[receipt] phase 7 concurrency: worker to_string({} bytes) {:?} WHILE main rope applied 100 edit pairs ({:?} total)",
            snap_len, snap_time, t.elapsed()
        );

        std::fs::remove_file(&path).ok();
        println!(
            "[receipt] cleanup: corpus file deleted; corpus was {:.1} MB on disk",
            target_bytes as f64 / 1024.0 / 1024.0
        );
    }
    // ── Plan 428: folding render + interaction integration ──────────────

    const FOLD_SRC: &str = "// header
fn add(a int, b int) int {
    let s = a + b
    return s
}
fn sub(a int, b int) int {
    return a - b
}
// tail
";

    /// P1+P2: toggle → render skips the body, projects y, marks the opener.
    #[test]
    fn fold_toggle_projects_render() {
        set_font_system_call(test_font_system);
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-fold-render", CodeEditorConfig::default(), &mut fs);
        core.set_text(FOLD_SRC, &mut fs);

        // Fold `fn add` (opener line index 1).
        assert!(core.fold_toggle(1), "line 2 opens a region");
        assert!(core.fold_is_folded(1));
        assert_eq!(core.fold_hidden_count(), 3, "body = lines 3-5 hidden");

        let list = render::render(&core, &mut fs, 400.0, 200.0, None);
        assert_eq!(list.fold_hidden, 3);
        let gutter = list.gutter.expect("gutter");
        // The opener's chevron is folded; `fn sub`'s is not.
        assert!(gutter.folds.iter().any(|f| f.folded), "folded chevron");
        assert!(gutter.folds.iter().any(|f| !f.folded), "expanded chevron");
        // Hidden line numbers are absent from the gutter.
        for n in &gutter.numbers {
            assert!(
                !(3..=5).contains(&n.number),
                "hidden line {} leaked into gutter",
                n.number
            );
        }
        // Hidden body text is absent from the text runs; the fold marker
        // rides after the opener line.
        let joined: String = list.text_runs.iter().map(|r| r.text.as_str()).collect();
        assert!(!joined.contains("let s = a + b"), "body text hidden");
        assert!(!joined.contains("return s"), "body text hidden");
        assert!(joined.contains('⋯'), "fold marker present");
        assert!(joined.contains("fn sub"), "later blocks still visible");

        // Unfold → everything back.
        assert!(!core.fold_toggle(1));
        assert_eq!(core.fold_hidden_count(), 0);
        let list2 = render::render(&core, &mut fs, 400.0, 200.0, None);
        let joined2: String = list2.text_runs.iter().map(|r| r.text.as_str()).collect();
        assert!(joined2.contains("let s = a + b"), "body text restored");
        assert!(!joined2.contains('⋯'), "marker gone");
    }

    /// P3: clicking a chevron band in the fold column toggles the fold.
    #[test]
    fn fold_column_click_toggles() {
        set_font_system_call(test_font_system);
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-fold-click", CodeEditorConfig::default(), &mut fs);
        core.set_text(FOLD_SRC, &mut fs);
        // First render records the fold column + bands.
        let _ = render::render(&core, &mut fs, 400.0, 200.0, None);

        // Click the opener's chevron: x inside the fold column, y on the
        // opener's projected band (read from the gutter of a fresh list).
        let list = render::render(&core, &mut fs, 400.0, 200.0, None);
        let gutter = list.gutter.expect("gutter");
        let opener_y = gutter
            .numbers
            .iter()
            .find(|n| n.number == 2)
            .map(|n| n.y)
            .expect("opener visible");
        let fc_x = gutter.bounds.w - 9.5; // middle of the 19px fold column
        let mut clip = NullClipboard;
        let out = core.handle_input(
            &mut fs,
            EditorInput::MousePressed {
                button: EditorButton::Left,
                x: fc_x,
                y: opener_y + 1.0,
            },
            &mut clip,
        );
        assert!(out.captured, "fold click captured");
        assert!(core.fold_is_folded(1), "fold engaged by click");
        assert_eq!(core.fold_hidden_count(), 3);

        // Click again (projected band unchanged — opener stays put).
        let _ = render::render(&core, &mut fs, 400.0, 200.0, None);
        let _ = core.handle_input(
            &mut fs,
            EditorInput::MousePressed {
                button: EditorButton::Left,
                x: fc_x,
                y: opener_y + 1.0,
            },
            &mut clip,
        );
        assert!(!core.fold_is_folded(1), "second click unfolds");
        assert_eq!(core.fold_hidden_count(), 0);
    }

    /// P4: caret motion into a folded body auto-expands.
    #[test]
    fn cursor_into_fold_auto_expands() {
        set_font_system_call(test_font_system);
        let mut fs = FontSystem::new();
        let core =
            CodeEditorCore::new("test-fold-autoexpand", CodeEditorConfig::default(), &mut fs);
        core.set_text(FOLD_SRC, &mut fs);
        assert!(core.fold_toggle(1));

        // Park the caret ON the hidden line 3 (0-based 2) — keyboard-only
        // state — then press Down: auto-expand must reveal it.
        {
            let mut editor = core.editor_lock();
            editor.set_cursor(Cursor::new(2, 0));
        }
        let mut clip = NullClipboard;
        let none_mods = EditorModifiers::none();
        core.handle_input(&mut fs, EditorInput::FocusGained, &mut clip);
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Down,
                text: None,
                modifiers: none_mods,
            },
            &mut clip,
        );
        assert_eq!(
            core.fold_hidden_count(),
            0,
            "caret inside a folded body auto-expands it"
        );
    }

    #[test]
    fn core_value_diff_preserves_cursor() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-core-diff", CodeEditorConfig::default(), &mut fs);
        core.set_text(
            "line one
line two",
            &mut fs,
        );
        // Move cursor to line 2
        core.set_focused(true);
        let mut clip = NullClipboard;
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Down,
                text: None,
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        let (line, _, _) = core.cursor_info();
        assert_eq!(line, 1);
        // Same-value set_text is a no-op (cursor must not jump)
        core.set_text(
            "line one
line two",
            &mut fs,
        );
        let (line, col, _) = core.cursor_info();
        assert_eq!((line, col), (1, 0));
    }

    /// Plan 413 regression: clicking into a line containing multi-byte UTF-8
    /// (CJK) must never leave the cursor on a non-char-boundary byte offset —
    /// the next typed character would panic cosmic-text's `insert_at`
    /// (`String::split_off`). Sweeps a grid of click x-positions across the
    /// first (CJK) line, typing after each click.
    #[test]
    fn cjk_click_keeps_cursor_on_char_boundary() {
        let mut fs = FontSystem::new();
        let config = CodeEditorConfig {
            lang: "auto".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("test-cjk-click", config, &mut fs);
        core.set_text(
            "// 预填文本显示测试 — 你好世界\nfn add(a int, b int) int {\n    return a + b\n}\n",
            &mut fs,
        );
        core.set_focused(true);
        // Establish layout (records the text rect for hit testing).
        render::render(&core, &mut fs, 600.0, 400.0, None);

        let mut clip = NullClipboard;
        let line_h = core.config().line_height();
        let mut clicked_line: Option<usize> = None;
        for x in (0..560).step_by(8) {
            for y in [line_h / 2.0, line_h * 1.5, line_h * 2.5] {
                core.handle_input(
                    &mut fs,
                    EditorInput::MousePressed {
                        button: EditorButton::Left,
                        x: x as f32,
                        y,
                    },
                    &mut clip,
                );
                let (line, col, _) = core.cursor_info();
                clicked_line = Some(line);
                // Typing must not panic regardless of where the click landed.
                core.handle_input(
                    &mut fs,
                    EditorInput::KeyPressed {
                        key: EditorKey::Char('x'),
                        text: Some("x".to_owned()),
                        modifiers: EditorModifiers::none(),
                    },
                    &mut clip,
                );
            }
        }
        assert!(clicked_line.is_some());
        assert!(core.text().contains('x'));
    }

    /// Plan 428 实机验收发现(413 期回归):编辑器强制捕获未处理的
    /// Ctrl+字母,而应用级快捷键层(action-config 回退层,Plan 418 P2-4)
    /// 只收未捕获事件——Ctrl+J/Ctrl+D/Ctrl+S 在编辑器有焦点时全部失效。
    /// 未识别组合必须放行;编辑器自己处理的组合保持捕获。
    #[test]
    fn unhandled_ctrl_letter_bubbles_for_app_shortcuts() {
        let mut fs = FontSystem::new();
        let core = CodeEditorCore::new("test-ctrl-bubble", CodeEditorConfig::default(), &mut fs);
        core.set_text("some text\nmore", &mut fs);
        core.set_focused(true);
        let mut clip = NullClipboard;
        let ctrl = EditorModifiers {
            control: true,
            ..EditorModifiers::none()
        };
        let press = |key: EditorKey| EditorInput::KeyPressed {
            key,
            text: None,
            modifiers: ctrl,
        };
        let out_j = core.handle_input(&mut fs, press(EditorKey::Char('j')), &mut clip);
        assert!(
            !out_j.captured,
            "Ctrl+J is the app's console toggle — must bubble"
        );
        let out_s = core.handle_input(&mut fs, press(EditorKey::Char('s')), &mut clip);
        assert!(!out_s.captured, "Ctrl+S is the app's save — must bubble");
        // Handled combos stay captured (editor bindings keep working).
        let out_a = core.handle_input(&mut fs, press(EditorKey::Char('a')), &mut clip);
        assert!(out_a.captured, "Ctrl+A select-all is an editor binding");
    }

    /// Plan 413 regression: an external value diff that rewrites the buffer
    /// (view rebuild re-syncs `content:` to the DSL value) must not leave the
    /// cursor on a mid-char byte offset when the old text had multi-byte
    /// chars the new one lacks. Sequence: click into CJK text → type → the
    /// framework rewrites the buffer back to the original value → type again.
    #[test]
    fn set_text_resync_after_edit_keeps_cursor_on_boundary() {
        let mut fs = FontSystem::new();
        let config = CodeEditorConfig {
            lang: "auto".to_owned(),
            ..CodeEditorConfig::default()
        };
        let core = CodeEditorCore::new("test-cjk-resync", config, &mut fs);
        let original =
            "// 预填文本显示测试 — 你好世界\nfn add(a int, b int) int {\n    return a + b\n}\n";
        core.set_text(original, &mut fs);
        core.set_focused(true);
        render::render(&core, &mut fs, 600.0, 400.0, None);

        let mut clip = NullClipboard;
        // Click after "// " (byte 3: start of the first Han char).
        core.handle_input(
            &mut fs,
            EditorInput::MousePressed {
                button: EditorButton::Left,
                x: 60.0,
                y: core.config().line_height() / 2.0,
            },
            &mut clip,
        );
        // Type one character — the editor now differs from the DSL value.
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('x'),
                text: Some("x".to_owned()),
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        assert!(
            core.text() != original,
            "edit must diverge from the DSL value"
        );
        // The framework re-syncs the value: buffer rewritten + cursor clamped.
        core.set_text(original, &mut fs);
        // The next keystroke must not panic (cursor on a char boundary).
        core.handle_input(
            &mut fs,
            EditorInput::KeyPressed {
                key: EditorKey::Char('y'),
                text: Some("y".to_owned()),
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
    }

    // -----------------------------------------------------------------------
    // PLAN-049: directional selection, text-shrink clamping, real viewport
    // reveal, disposed/stale rejection, and user-scroll reveal cancellation.
    // -----------------------------------------------------------------------

    #[test]
    fn plan049_directional_selection_preserves_backward_and_clamps_on_shrink() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        ensure_font_system_call();
        let key = &storage_key("plan049-sel-dir");
        code_editor_dispose(key);
        let core = code_editor(key, &CodeEditorConfig::default());
        let long_text = (0..30)
            .map(|i| format!("第{i}行 原文范围🚀 sample"))
            .collect::<Vec<_>>()
            .join("\n");
        with_font_system(|fs| core.set_text(&long_text, fs));

        // Backward multi-line selection: anchor (line 20, byte 12) -> focus (line 5, byte 3)
        let anchor = EditorPosition { line: 20, byte: 12 };
        let focus = EditorPosition { line: 5, byte: 3 };
        assert!(code_editor_set_selection(key, anchor, focus));
        let dir = code_editor_directional_selection(key).expect("directional selection");
        assert_eq!(dir.anchor.line, 20);
        assert_eq!(dir.focus.line, 5);
        assert!(dir.anchor > dir.focus, "backward direction (anchor > focus) must be preserved");
        // Ordered range still returns start <= end
        let ordered = code_editor_selection(key).expect("ordered range");
        assert_eq!(ordered.start, dir.focus);
        assert_eq!(ordered.end, dir.anchor);

        // Shrink text dramatically and restore stale out-of-bounds + mid-UTF-8 byte offsets
        with_font_system(|fs| core.set_text("短行\n中🚀", fs));
        assert!(code_editor_set_selection(
            key,
            EditorPosition { line: 99, byte: 99 },
            EditorPosition { line: 1, byte: 2 }, // byte 2 is mid-'中' (3 bytes)
        ));
        let clamped = code_editor_directional_selection(key).expect("clamped selection");
        assert_eq!(clamped.anchor.line, 1);
        assert_eq!(clamped.anchor.byte, "中🚀".len());
        assert_eq!(clamped.focus.line, 1);
        assert_eq!(clamped.focus.byte, 0, "mid-UTF-8 byte offset clamps safely to char boundary");
        assert!(clamped.anchor > clamped.focus);

        code_editor_dispose(key);
        assert!(
            !code_editor_set_selection(key, anchor, focus),
            "disposed editor rejects set_selection"
        );
        assert_eq!(code_editor_directional_selection(key), None);
    }

    #[test]
    fn plan056_focus_return_and_resize_preserve_selection_and_zero_rev_bump() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        ensure_font_system_call();
        let key = &storage_key("plan056-focus-resize");
        code_editor_dispose(key);
        let core = code_editor(key, &CodeEditorConfig::default());
        let original = "# 第一章：架构与写作流\r\n\r\n段落保留选区与修订不漂移。\r\n第二段内容。";
        with_font_system(|fs| core.set_text(original, fs));

        let anchor = EditorPosition { line: 2, byte: 18 };
        let focus = EditorPosition { line: 2, byte: 6 };
        assert!(code_editor_set_selection(key, anchor, focus));
        let rev_before = core.revision();
        let text_before = core.text();

        // Simulate real viewport renders across 1440x900 -> 1100x750 -> 640x480 -> 1440x900
        for (w, h) in [(1440.0_f32, 900.0_f32), (1100.0, 750.0), (640.0, 480.0), (1440.0, 900.0)] {
            with_font_system(|fs| {
                render::render(&core, fs, w, h, None);
            });
        }
        // Simulate focus leaving to sidebar/drawer and returning to active editor
        core.set_focused(false);
        assert!(!core.is_focused());
        core.set_focused(true);
        assert!(core.is_focused());

        assert_eq!(core.revision(), rev_before, "resize and focus return must never bump revision");
        assert_eq!(core.text(), text_before, "resize and focus return must never mutate text");
        let dir = code_editor_directional_selection(key).expect("selection intact after resize/focus return");
        assert_eq!(dir.anchor, anchor);
        assert_eq!(dir.focus, focus);

        code_editor_dispose(key);
    }

    #[test]
    fn plan039_jump_reveals_target_on_first_paint_and_after_mount() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        ensure_font_system_call();
        let key = &storage_key("plan039-jump");
        code_editor_dispose(key);
        let core = code_editor(key, &CodeEditorConfig::default());
        let text = (0..130).map(|i| format!("行 {i}")).collect::<Vec<_>>().join("\n");
        with_font_system(|fs| core.set_text(&text, fs));
        for line in [70, 5, 122] {
            assert!(code_editor_set_cursor(key, line, 2));
            with_font_system(|fs| { render::render(&core, fs, 600.0, 240.0, None); });
            // A hosted editor is synchronized to the outer widget on every frame.
            with_font_system(|fs| core.sync_external_scroll(fs, 0.0));
            let offset = drain_editor_reveals().into_iter()
                .find(|(handle, _)| handle == "editor-scroll-plan039-jump")
                .expect("forward programmatic jump to the mounted scrollable").1;
            with_font_system(|fs| {
                core.sync_external_scroll(fs, offset);
                render::render(&core, fs, 600.0, 240.0, None);
            });
            let view = core.viewport_state();
            assert_eq!(core.cursor_info(), (line, 2, 0));
            assert!(view.first_visible_line <= line && line < view.first_visible_line + view.visible_lines,
                "jump to {line} left viewport at {view:?}");
        }
        code_editor_dispose(key);
    }

    #[test]
    fn plan049_reveal_range_reports_actual_viewport_and_rejects_unmounted() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        ensure_font_system_call();
        let key = &storage_key("plan049-reveal-real");
        code_editor_dispose(key);
        let core = code_editor(key, &CodeEditorConfig::default());
        let text = (0..120)
            .map(|i| format!("Line {i:03}: 原文匹配行"))
            .collect::<Vec<_>>()
            .join("\n");
        with_font_system(|fs| core.set_text(&text, fs));

        // Before first render (unmounted): MUST report Unmounted, NOT unconditional Applied/true!
        let target = EditorRange {
            start: EditorPosition { line: 80, byte: 0 },
            end: EditorPosition { line: 80, byte: 8 },
        };
        let unmounted = code_editor_reveal_range(key, target, None, None);
        assert_eq!(unmounted.status, RevealStatus::Unmounted);
        assert_eq!(unmounted.first_visible_line, 0);

        // Mount with real 600x240 viewport
        with_font_system(|fs| {
            render::render(&core, fs, 600.0, 240.0, None);
        });
        let applied = code_editor_reveal_range(key, target, Some(core.revision()), Some(core.instance_gen()));
        assert_eq!(applied.status, RevealStatus::Applied);
        assert!(applied.visible_lines > 0);
        assert!(
            applied.first_visible_line <= 80 && 80 < applied.first_visible_line + applied.visible_lines,
            "target line 80 must be inside actual visible viewport [{}, {})",
            applied.first_visible_line,
            applied.first_visible_line + applied.visible_lines
        );
        assert!(applied.scroll_y > 0.0, "actual scroll_y moved past top");

        // viewport_state reflects the actual moved viewport
        let state = code_editor_viewport_state(key);
        assert_eq!(state.status, RevealStatus::Applied);
        assert_eq!(state.first_visible_line, applied.first_visible_line);
        assert_eq!(state.scroll_y, applied.scroll_y);

        code_editor_dispose(key);
    }

    #[test]
    fn plan049_reveal_range_rejects_disposed_and_stale_revision() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        ensure_font_system_call();
        let key = &storage_key("plan049-reveal-stale");
        code_editor_dispose(key);
        let core = code_editor(key, &CodeEditorConfig::default());
        let text = (0..100).map(|i| format!("row {i}")).collect::<Vec<_>>().join("\n");
        with_font_system(|fs| {
            core.set_text(&text, fs);
            render::render(&core, fs, 600.0, 220.0, None);
        });
        let rev0 = core.revision();
        let gen0 = core.instance_gen();
        let target = EditorRange {
            start: EditorPosition { line: 70, byte: 0 },
            end: EditorPosition { line: 70, byte: 5 },
        };

        // Stale revision rejected with zero scroll movement
        let stale_rev = code_editor_reveal_range(key, target, Some(rev0 + 99), Some(gen0));
        assert_eq!(stale_rev.status, RevealStatus::Stale);
        assert_eq!(stale_rev.first_visible_line, 0);

        // Stale generation rejected with zero scroll movement
        let stale_gen = code_editor_reveal_range(key, target, Some(rev0), Some(gen0 + 1));
        assert_eq!(stale_gen.status, RevealStatus::Stale);
        assert_eq!(stale_gen.first_visible_line, 0);

        // Disposed instance (both via registry key AND via held Arc) rejected
        code_editor_dispose(key);
        assert_eq!(
            code_editor_reveal_range(key, target, Some(rev0), Some(gen0)).status,
            RevealStatus::Disposed
        );
        let direct_disposed = with_font_system(|fs| core.reveal_range(target, Some(rev0), Some(gen0), fs));
        assert_eq!(direct_disposed.status, RevealStatus::Disposed);
    }

    #[test]
    fn plan049_user_scroll_cancels_pending_reveal() {
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        ensure_font_system_call();
        let key = &storage_key("plan049-user-scroll-cancel");
        code_editor_dispose(key);
        let core = code_editor(key, &CodeEditorConfig::default());
        let text = (0..120).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        with_font_system(|fs| {
            core.set_text(&text, fs);
            render::render(&core, fs, 600.0, 220.0, None);
        });

        let target = EditorRange {
            start: EditorPosition { line: 90, byte: 0 },
            end: EditorPosition { line: 90, byte: 5 },
        };
        let sched = core.schedule_reveal(target, core.revision(), core.instance_gen());
        assert_eq!(sched, RevealStatus::Applied);

        // User scrolls manually with wheel before deferred reveal executes
        let mut clip = NullClipboard;
        with_font_system(|fs| {
            core.handle_input(
                fs,
                EditorInput::WheelScrolled {
                    dx: 0.0,
                    dy: -3.0,
                    shift: false,
                },
                &mut clip,
            );
        });
        let user_line = core.viewport_state().first_visible_line;
        let report = with_font_system(|fs| core.apply_pending_reveal(fs));
        assert_eq!(report.status, RevealStatus::CancelledByUserScroll);
        assert_eq!(
            report.first_visible_line, user_line,
            "cancelled reveal must not overwrite user's manual scroll position"
        );

        code_editor_dispose(key);
    }

    #[test]
    fn plan049_provider_scroll_to_rejects_unmounted_or_disposed() {
        use auto_host_runtime::host_runtime::host_capabilities::CodeEditorHostProvider;
        let _guard = REGISTRY_TEST_LOCK.lock().unwrap();
        ensure_font_system_call();
        let provider = crate::ui::code_editor_provider::CodeEditorRegistryProvider;
        let key = &storage_key("plan049-provider-scroll");
        code_editor_dispose(key);

        // Non-existent / disposed editor -> MUST return false (not unconditional true)
        assert!(!provider.scroll_to(key, 0.0, 200.0));

        // Registered but unmounted editor -> MUST return false
        let core = code_editor(key, &CodeEditorConfig::default());
        let text = (0..60).map(|i| format!("p {i}")).collect::<Vec<_>>().join("\n");
        with_font_system(|fs| core.set_text(&text, fs));
        assert!(!provider.scroll_to(key, 0.0, 200.0));

        // Mounted editor -> succeeds and moves actual scroll
        with_font_system(|fs| render::render(&core, fs, 600.0, 220.0, None));
        assert!(provider.scroll_to(key, 0.0, 200.0));
        assert!(core.viewport_state().scroll_y > 0.0);

        code_editor_dispose(key);
        assert!(!provider.scroll_to(key, 0.0, 100.0));
    }
}
