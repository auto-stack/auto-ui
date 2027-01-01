// Iced renderer - converts abstract View<M> into Iced Elements with style support
//
// Migrated from auto-ui-iced with style integration via IcedStyle adapter.
// Each View variant applies style properties (padding, gap/spacing, font_size,
// text_color, background_color, border, rounded, width, height) where Iced supports them.
// Unsupported properties (margin) are silently skipped.

use crate::ui::app::AppResult;
use crate::ui::component::Component;
use crate::ui::style::{Color, SizeValue, Style, StyleClass};
use crate::ui::style_iced_adapter::{
    IcedAlign, IcedFontSize, IcedFontWeight, IcedJustify, IcedOverflow, IcedShadowSize, IcedSize,
    IcedStyle,
};
use crate::ui::view::View as AbstractView;
use iced::widget::{
    button, checkbox, column, container, mouse_area, pick_list, row, scrollable, svg, text,
    text_editor, text_input, tooltip,
};
use std::collections::HashMap;
use std::fmt::Debug;

use crate::ui::event_router::DynamicMessage;
use crate::ui::syslog::SyslogLevel;
use auto_ui_dialect::UiParser;
use auto_host_runtime::session::CompilerSession;
use auto_ui_compiler::aura::{AuraNodeId, SpanInfo};

// Thread-local storage for the last input text value.
// Used by the static code path to pass input text from on_input callbacks
// to Component::on() handlers, since the generic message type M cannot carry String.
thread_local! {
    static INPUT_TEXT: std::cell::RefCell<String> = std::cell::RefCell::new(String::new());
}

// Plan 309 续篇 II: when true, interactive widgets are built WITHOUT their
// event handlers so they don't capture presses/hovers — letting the
// `wrap_debug` mouse_area capture inspect hover/click over EVERY element
// (buttons, inputs, sliders, …). Set once per view build at `dynamic_view`
// entry from `debug_mode && inspect_mode && !alt_held`. Read in `into_iced`
// (to gate handlers) and `wrap_debug` (to gate the capturing mouse_area).
thread_local! {
    static INSPECT_CAPTURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// Plan 453 T4c（裁定 M1 落地）：原 LAST_MODIFIERS thread-local 已删除——
// 修饰键唯一事实源为 `DesktopState.current_modifiers`：窗口事件订阅把
// `modifiers.bits()` 塞进 `__modifiers_changed` 消息载荷，update 既有臂解析
// 写回；view 直接读字段决定 INSPECT_CAPTURE（施工图 §4）。

/// Helper: is the inspect picker currently in "capture" mode (plain click =
/// inspect over all widgets)?
fn inspect_capture_active() -> bool {
    INSPECT_CAPTURE.with(|c| c.get())
}

/// Static storage for textarea editor contents.
/// Required because iced's `text_editor` widget needs `&'static Content<Renderer>`.
/// Each entry is a leaked Box that lives for the entire process lifetime.
/// We store `&'static mut` but only ever mutate under the Mutex, so the
/// shared references we hand out remain valid.
use std::sync::Mutex;
lazy_static::lazy_static! {
    static ref TEXTAREA_CONTENTS: Mutex<std::collections::HashMap<String, &'static mut text_editor::Content>> =
        Mutex::new(std::collections::HashMap::new());
    /// Plan 057 续(keydown 失焦修复):onkeydown.* 派发的 handler 消息键
    /// ("{widget}_{event}",如 PromptBar_AcceptGhost)→ 所属编辑器的 action key
    /// (如 PromptBar_OnInputComplete)。这些 handler 会改 input/ghost/suggestions,
    /// 重建时候选行显隐造成树位移丢焦点 —— update 据此映射触发重聚焦。
    static ref TEXTAREA_KEYDOWN_TO_EDITOR: Mutex<std::collections::HashMap<String, String>> =
        Mutex::new(std::collections::HashMap::new());
}

/// Plan 057 (ash-gui 光标可见): PlainText highlighter 的 to_format —— 把编辑器
/// 文字整体染透明(overlay 高亮层负责显示彩色文字),让 style.value 专职 caret 颜色。
fn text_editor_text_transparent(
    _highlight: &(),
    _theme: &iced::Theme,
) -> iced_widget::core::text::highlighter::Format<iced::Font> {
    iced_widget::core::text::highlighter::Format {
        color: Some(iced::Color::TRANSPARENT),
        font: None,
    }
}

/// Plan 057 续(Tab 补全):把 iced KeyPress 规范化为 .at onkeydown 的键名
/// ("tab"/"up"/"down"/"ctrl.r"/"ctrl.right"…)。修饰键前缀 ctrl./alt./shift.。
fn key_press_to_binding_name(kp: &text_editor::KeyPress) -> String {
    use iced::keyboard::{key, Key};
    let base = match &kp.key {
        Key::Named(n) => match n {
            key::Named::Tab => "tab".to_string(),
            key::Named::ArrowUp => "up".to_string(),
            key::Named::ArrowDown => "down".to_string(),
            key::Named::ArrowLeft => "left".to_string(),
            key::Named::ArrowRight => "right".to_string(),
            key::Named::Enter => "enter".to_string(),
            key::Named::Escape => "escape".to_string(),
            key::Named::Home => "home".to_string(),
            key::Named::End => "end".to_string(),
            key::Named::Delete => "delete".to_string(),
            key::Named::Backspace => "backspace".to_string(),
            key::Named::PageUp => "pageup".to_string(),
            key::Named::PageDown => "pagedown".to_string(),
            key::Named::Space => " ".to_string(),
            _ => String::new(),
        },
        Key::Character(c) => c.to_string(),
        _ => String::new(),
    };
    if base.is_empty() {
        return String::new();
    }
    let mut name = String::new();
    if kp.modifiers.control() {
        name.push_str("ctrl.");
    }
    if kp.modifiers.alt() {
        name.push_str("alt.");
    }
    if kp.modifiers.shift() && matches!(kp.key, Key::Named(_)) {
        name.push_str("shift.");
    }
    name + &base
}

// ═══ Plan 057 续(行内编辑 keymap):快捷键与功能分离 ═════════════════
// 三层架构:.at onkeydown.*(App 语义) → 模式键位表(emacs/vi-*) → iced
// 默认。纯编辑键(移动/词移/kill/yank/transpose)在渲染层直接执行
// (Content::perform 组合 + 合成 on_change 消息同步状态),不经 .at 往返;
// 语义键(Tab 补全/历史/ghost 接受/模式切换)派发 .at handler。

/// 独立 kill-ring(readline 语义:最近 16 条;不污染系统剪贴板)。
lazy_static::lazy_static! {
    static ref TEXTAREA_KILL_RING: Mutex<std::collections::VecDeque<String>> =
        Mutex::new(std::collections::VecDeque::new());
    /// echo 标志:update 检测到消息源自编辑器自身(编辑/光标动作)时置位;
    /// 下一次该 key 的 content 重建保持光标字节偏移(编辑点),而非钉到
    /// value 末尾 —— C-b 后继续打字光标不再被拽走(行内编辑地基)。
    static ref TEXTAREA_ECHO_KEYS: Mutex<std::collections::HashSet<String>> =
        Mutex::new(std::collections::HashSet::new());
}

// PLAN-725 T-02：键入载荷静态消费判定的绑定表面。render_dynamic_view 无
// state 访问，input_state_map（(b) 消费点）经此 thread_local 随帧下发
// （dynamic_view_impl 装配期填充；render 结束即清——防跨帧陈旧读）。
thread_local! {
    static P725_INPUT_BINDINGS: std::cell::RefCell<Option<std::collections::HashMap<String, String>>> =
        const { std::cell::RefCell::new(None) };
}

/// PLAN-725 T-02：编辑器 on_change 闭包的载荷消费判定（绑定表面随帧）。
/// 绑定表缺席时保守返回 true（宁缺勿错——判缺席=携带全文，行为同旧）。
fn editor_onchange_carries_text(event_name: &str) -> bool {
    P725_INPUT_BINDINGS.with(|b| {
        let guard = b.borrow();
        input_payload_consumed(event_name, guard.as_ref())
    })
}

fn input_payload_consumed(
    event_name: &str,
    bindings: Option<&std::collections::HashMap<String, String>>,
) -> bool {
    let _ = event_name;
    let _ = bindings;
    true
}

/// 与键位无关的行编辑功能抽象。表条目按模式声明,执行统一走 le_execute。
#[derive(Debug, Clone)]
enum LineEditOp {
    /// 纯 iced 原生绑定(Move/Backspace/Enter…)—— 编辑器自己执行,保持
    /// 捕获/选区语义;on_action 照常回投(状态同步 + echo 光标保持)。
    Native(text_editor::Binding<IcedMessage>),
    /// kill 到指定方向(End=行尾 C-k / Home=行首到光标 C-u / Word* =词)。
    Kill(text_editor::Motion),
    /// C-y:kill-ring 末条粘贴。
    Yank,
    /// C-t:交换光标两侧字符(行尾时交换最后两个)。
    TransposeChars,
    /// C-d:空输入(剥离 ghost 后)派发 .at 退出 handler;否则前删一字符。
    DeleteCharOrExit,
    /// vi x:前删一字符;空输入无动作(不退出)。
    DeleteForward,
    /// 语义键派发 .at handler(onkeydown 表)。
    Handler,
    /// 切换编辑模式(合成 SetEditMode 派发,input_value = 目标模式)。
    SetMode(&'static str),
    /// 复合操作(vi:append = 切 insert + 右移)。
    Seq(Vec<LineEditOp>),
    /// vi-normal 的 d 前缀进入 pending(dd/dw/db)。
    BeginPending,
    /// 吞掉按键(捕获但不动作)—— vi-normal 未映射可打印字符的兜底。
    Swallow,
}

fn le_push_kill(text: String) {
    let mut ring = TEXTAREA_KILL_RING.lock().unwrap();
    if ring.back().map(|b| b == &text).unwrap_or(false) {
        return; // 连续 kill 合并(readline 语义)
    }
    ring.push_back(text);
    while ring.len() > 16 {
        ring.pop_front();
    }
}

/// Content 光标 → 全文字节偏移(列即行内字节偏移,cosmic-text 语义)。
fn le_cursor_offset(c: &text_editor::Content) -> usize {
    let cur = c.cursor();
    let mut off = 0usize;
    for (i, line) in c.lines().enumerate() {
        if i == cur.position.line {
            return off + cur.position.column.min(line.text.len());
        }
        off += line.text.len() + 1; // '\n'
    }
    off
}

/// 全文字节偏移 → move_to(单/多行,列按字节)。
fn le_move_to_offset(c: &mut text_editor::Content, text: &str, off: usize) {
    let pos = le_offset_to_pos(text, off);
    c.move_to(text_editor::Cursor {
        position: pos,
        selection: None,
    });
}

fn le_offset_to_pos(text: &str, off: usize) -> iced_widget::core::text::editor::Position {
    let off = off.min(text.len());
    let mut line = 0usize;
    let mut before = 0usize;
    for (i, l) in text.split('\n').enumerate() {
        if before + l.len() >= off {
            line = i;
            break;
        }
        before += l.len() + 1;
        line = i + 1;
    }
    iced_widget::core::text::editor::Position {
        line,
        column: off.saturating_sub(before),
    }
}

fn ch_len_at(s: &str, i: usize) -> usize {
    s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1)
}

/// 在 key 的 Content 上删除显式字节范围 → 入 kill-ring。
/// 返回删除的文本(None = 范围空)。不用 cosmic 的 Select(motion)——其
/// 选区锚点会吸附词边界(实测起点 = 光标+1,跨空格错位);显式范围精确。
fn le_kill_range(key: &str, range: std::ops::Range<usize>) -> Option<String> {
    if range.start >= range.end {
        return None;
    }
    let mut map = TEXTAREA_CONTENTS.lock().unwrap();
    let content = map.get_mut(key)?;
    let text = content.text();
    let range = range.start.min(text.len())..range.end.min(text.len());
    if range.start >= range.end {
        return None;
    }
    let killed = text[range.clone()].to_string();
    // 不用 cosmic 选区删除 —— 显式选区 + Edit::Delete 的实测语义比设定
    // 范围多删一个字形起始(Affinity::Before)。改为手动拼接重建,光标
    // 落在删除起点(编辑点),完全确定性。
    let new_text = format!("{}{}", &text[..range.start], &text[range.end..]);
    **content = text_editor::Content::with_text(&new_text);
    le_move_to_offset(content, &new_text, range.start);
    Some(killed)
}

/// readline 语义的 kill 方向计算(基于当前光标,自算边界):
/// End = 光标→行尾;Home = 行首→光标;WordRight = 跳过空白再吃一个词;
/// WordLeft(unix-word-rubout)= 连空白带词向后吃。
fn le_kill_motion(key: &str, motion: text_editor::Motion) -> Option<String> {
    let (text, cur) = {
        let map = TEXTAREA_CONTENTS.lock().unwrap();
        let c = map.get(key)?;
        (c.text(), le_cursor_offset(c))
    };
    let line_start = text[..cur].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = text[cur..]
        .find('\n')
        .map(|i| cur + i)
        .unwrap_or(text.len());
    let range = match motion {
        text_editor::Motion::End => cur..line_end,
        text_editor::Motion::Home => line_start..cur,
        text_editor::Motion::DocumentEnd => cur..text.len(),
        text_editor::Motion::DocumentStart => 0..cur,
        text_editor::Motion::WordRight => {
            // 跳过空白,吃一个词(非空白连续段),停在词尾。
            let b = text.as_bytes();
            let mut i = cur;
            while i < b.len() && (b[i] as char).is_whitespace() {
                i += 1;
            }
            while i < b.len() && !(b[i] as char).is_whitespace() {
                i += 1;
            }
            cur..i
        }
        _ => {
            // WordLeft / 其他:向后连空白带词一起吃。
            let mut i = cur;
            let b = text.as_bytes();
            while i > 0 && (b[i - 1] as char).is_whitespace() {
                i -= 1;
            }
            while i > 0 && !(b[i - 1] as char).is_whitespace() {
                i -= 1;
            }
            i..cur
        }
    };
    le_kill_range(key, range)
}

/// 执行复合原生操作;文本变化时返回合成 on_change 消息(Custom 派发)。
fn le_execute(
    key: &str,
    op: LineEditOp,
    on_change: &IcedMessage,
) -> Option<text_editor::Binding<IcedMessage>> {
    use text_editor::Binding;
    let sync = |new_text: &str| -> Binding<IcedMessage> {
        Binding::Custom(IcedMessage {
            widget: on_change.widget.clone(),
            event: on_change.event.clone(),
            input_value: Some(strip_ghost_suffix(key, new_text)),
        })
    };
    let dispatch = |event: &str, val: &str| -> Binding<IcedMessage> {
        Binding::Custom(IcedMessage {
            widget: on_change.widget.clone(),
            event: event.to_string(),
            input_value: Some(val.to_string()),
        })
    };
    match op {
        LineEditOp::Native(b) => Some(b),
        LineEditOp::Swallow => Some(Binding::Sequence(vec![])),
        LineEditOp::Seq(ops) => {
            // 复合:依次执行,返回最后一个产生的绑定。
            let mut last = Binding::Sequence(vec![]);
            for sub in ops {
                if let Some(b) = le_execute(key, sub, on_change) {
                    last = b;
                }
            }
            Some(last)
        }
        LineEditOp::Kill(motion) => match le_kill_motion(key, motion) {
            Some(k) => {
                le_push_kill(k);
                let text = TEXTAREA_CONTENTS
                    .lock()
                    .unwrap()
                    .get(key)
                    .map(|c| c.text())
                    .unwrap_or_default();
                Some(sync(&text))
            }
            None => Some(Binding::Sequence(vec![])),
        },
        LineEditOp::Yank => {
            let yank_text = TEXTAREA_KILL_RING.lock().unwrap().back().cloned();
            match yank_text {
                Some(t) => {
                    let text = textarea_perform_action(
                        key,
                        text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(t))),
                    );
                    Some(sync(&text))
                }
                None => Some(Binding::Sequence(vec![])),
            }
        }
        LineEditOp::TransposeChars => {
            let mut map = TEXTAREA_CONTENTS.lock().unwrap();
            let content = map.get_mut(key)?;
            let text = content.text();
            if text.chars().count() < 2 {
                return Some(Binding::Sequence(vec![]));
            }
            let off = le_cursor_offset(content).min(text.len());
            // readline:光标在行尾时交换最后两个字符,否则交换光标前后字符。
            let (a, b, c1, c2) = if off >= text.len() {
                // 行尾:最后两个字符
                let mut idx = text.char_indices().collect::<Vec<_>>();
                idx.reverse();
                let last_start = idx.first().map(|(i, _)| *i).unwrap_or(0);
                let second_start = idx.get(1).map(|(i, _)| *i).unwrap_or(0);
                (
                    second_start,
                    text.len(),
                    text[second_start..last_start].chars().next().unwrap_or(' '),
                    text[last_start..].chars().next().unwrap_or(' '),
                )
            } else {
                let b_end = (off + ch_len_at(&text, off)).min(text.len());
                let mut a_start = 0;
                for (i, _) in text.char_indices() {
                    if i + ch_len_at(&text, i) >= off {
                        a_start = i;
                        break;
                    }
                }
                (
                    a_start,
                    b_end,
                    text[a_start..off].chars().last().unwrap_or(' '),
                    text[off..].chars().next().unwrap_or(' '),
                )
            };
            let _ = (a, b);
            // 选区 [a, b) → Delete → 按 c2、c1 顺序插入(净效果 = 交换)。
            content.move_to(text_editor::Cursor {
                position: le_offset_to_pos(&text, a),
                selection: Some(le_offset_to_pos(&text, b)),
            });
            content.perform(text_editor::Action::Edit(text_editor::Edit::Delete));
            content.perform(text_editor::Action::Edit(text_editor::Edit::Insert(c2)));
            content.perform(text_editor::Action::Edit(text_editor::Edit::Insert(c1)));
            let new_text = content.text();
            drop(map);
            Some(sync(&new_text))
        }
        LineEditOp::DeleteCharOrExit => {
            let mut map = TEXTAREA_CONTENTS.lock().unwrap();
            let content = map.get_mut(key)?;
            let stripped_len = strip_ghost_suffix(key, &content.text()).len();
            if stripped_len == 0 {
                drop(map);
                Some(dispatch("OnCtrlD", ""))
            } else {
                content.perform(text_editor::Action::Edit(text_editor::Edit::Delete));
                let t = content.text();
                drop(map);
                Some(sync(&t))
            }
        }
        LineEditOp::DeleteForward => {
            let mut map = TEXTAREA_CONTENTS.lock().unwrap();
            let content = map.get_mut(key)?;
            if content.text().is_empty() {
                return Some(Binding::Sequence(vec![]));
            }
            content.perform(text_editor::Action::Edit(text_editor::Edit::Delete));
            let t = content.text();
            drop(map);
            Some(sync(&t))
        }
        LineEditOp::SetMode(mode) => Some(dispatch("SetEditMode", mode)),
        LineEditOp::BeginPending => Some(Binding::Sequence(vec![])), // 闭包层处理
        LineEditOp::Handler => None, // 交由外层回落(.at 未声明则默认)
    }
}

/// 各模式键位表。键名与 key_press_to_binding_name 规范一致。
fn line_edit_keymap(mode: &str) -> std::collections::HashMap<String, LineEditOp> {
    use text_editor::{Binding, Motion};
    let nat = |b: Binding<IcedMessage>| LineEditOp::Native(b);
    let mut m: std::collections::HashMap<String, LineEditOp> = std::collections::HashMap::new();
    // ── Emacs(readline)全集 ──
    m.insert("ctrl.a".into(), nat(Binding::Move(Motion::Home)));
    m.insert("ctrl.b".into(), nat(Binding::Move(Motion::Left)));
    m.insert("ctrl.e".into(), nat(Binding::Move(Motion::End)));
    m.insert("ctrl.f".into(), nat(Binding::Move(Motion::Right)));
    m.insert("ctrl.h".into(), nat(Binding::Backspace));
    m.insert("alt.b".into(), nat(Binding::Move(Motion::WordLeft)));
    m.insert("alt.f".into(), nat(Binding::Move(Motion::WordRight)));
    m.insert("ctrl.k".into(), LineEditOp::Kill(Motion::End));
    m.insert("ctrl.u".into(), LineEditOp::Kill(Motion::Home));
    m.insert("alt.d".into(), LineEditOp::Kill(Motion::WordRight));
    m.insert("alt.backspace".into(), LineEditOp::Kill(Motion::WordLeft));
    m.insert("ctrl.w".into(), LineEditOp::Kill(Motion::WordLeft));
    m.insert("ctrl.y".into(), LineEditOp::Yank);
    m.insert("ctrl.t".into(), LineEditOp::TransposeChars);
    m.insert("ctrl.d".into(), LineEditOp::DeleteCharOrExit);
    m.insert("enter".into(), nat(Binding::Enter));
    match mode {
        "vi-insert" => {
            // insert 态 = Emacs 等价 + Esc 回 normal。
            m.insert("escape".into(), LineEditOp::SetMode("vi-normal"));
        }
        "vi-normal" => {
            m.clear();
            m.insert("h".into(), nat(Binding::Move(Motion::Left)));
            m.insert("l".into(), nat(Binding::Move(Motion::Right)));
            m.insert("0".into(), nat(Binding::Move(Motion::Home)));
            m.insert("^".into(), nat(Binding::Move(Motion::Home)));
            m.insert("$".into(), nat(Binding::Move(Motion::End)));
            m.insert("w".into(), nat(Binding::Move(Motion::WordRight)));
            m.insert("b".into(), nat(Binding::Move(Motion::WordLeft)));
            m.insert("e".into(), nat(Binding::Move(Motion::WordRight)));
            m.insert("G".into(), nat(Binding::Move(Motion::End)));
            m.insert("x".into(), LineEditOp::DeleteForward);
            m.insert("X".into(), nat(Binding::Backspace));
            m.insert("D".into(), LineEditOp::Kill(Motion::End));
            m.insert("d".into(), LineEditOp::BeginPending);
            m.insert("i".into(), LineEditOp::SetMode("vi-insert"));
            m.insert(
                "I".into(),
                LineEditOp::Seq(vec![
                    LineEditOp::SetMode("vi-insert"),
                    LineEditOp::Native(Binding::Move(Motion::Home)),
                ]),
            );
            m.insert(
                "a".into(),
                LineEditOp::Seq(vec![
                    LineEditOp::SetMode("vi-insert"),
                    LineEditOp::Native(Binding::Move(Motion::Right)),
                ]),
            );
            m.insert(
                "A".into(),
                LineEditOp::Seq(vec![
                    LineEditOp::SetMode("vi-insert"),
                    LineEditOp::Native(Binding::Move(Motion::End)),
                ]),
            );
            m.insert("enter".into(), nat(Binding::Enter));
        }
        _ => {}
    }
    m
}

/// Plan 057 续(Tab 补全):给编辑器挂 key_binding — 声明过的 onkeydown 键
/// 以 Binding::Custom 派发 handler(不落入编辑器默认行为,Tab 不再被静默
/// 丢弃、up/down 走历史导航);未声明的键回落 iced 默认(输入/Enter/退格…)。
fn with_textarea_keydown<H>(
    editor: iced::widget::TextEditor<'static, H, IcedMessage>,
    keydown: std::collections::HashMap<String, IcedMessage>,
    ta_key: &str,
    keymap_mode: &str,
    on_change: Option<IcedMessage>,
) -> iced::widget::TextEditor<'static, H, IcedMessage>
where
    H: iced_widget::core::text::Highlighter,
{
    if keydown.is_empty() && keymap_mode == "emacs" {
        return editor; // 纯默认路径(无声明且默认模式),保持零开销
    }
    if keydown.is_empty() {
        return editor;
    }
    // Plan 057 续(keydown 失焦修复):登记 事件键 → 编辑器 action key,
    // update 里据此为 keydown 派发的 handler 触发重聚焦。
    {
        let mut reg = TEXTAREA_KEYDOWN_TO_EDITOR.lock().unwrap();
        for msg in keydown.values() {
            reg.insert(format!("{}_{}", msg.widget, msg.event), ta_key.to_string());
        }
    }
    // Plan 057 续(行内编辑 keymap):派发优先级 .at onkeydown 声明(App
    // 语义,含 ghost 门控) → 模式键位表(emacs/vi-*) → vi-normal 吞可打印
    // → iced 默认。复合原生操作(kill/yank/transpose)经 le_execute 在
    // Content 上直接执行并合成 on_change 消息同步状态。
    let mode = keymap_mode.to_string();
    let action_key = ta_key.to_string();
    let pending: std::rc::Rc<std::cell::RefCell<Option<&'static str>>> =
        std::rc::Rc::new(std::cell::RefCell::new(None));
    let pending2 = pending.clone();
    editor.key_binding(move |kp| {
        let name = key_press_to_binding_name(&kp);
        // vi pending(d 前缀):dd/dw/db;其他键取消 pending。
        if let Some(pfx) = pending2.borrow_mut().take() {
            if pfx == "d" {
                let op = match name.as_str() {
                    "d" => Some(LineEditOp::Kill(text_editor::Motion::Home)),
                    "w" => Some(LineEditOp::Kill(text_editor::Motion::WordRight)),
                    "b" => Some(LineEditOp::Kill(text_editor::Motion::WordLeft)),
                    _ => None,
                };
                if pfx == "d" && name == "d" {
                    // dd = kill 整行:先 kill 到行首,再 kill 到行尾
                    if let Some(oc) = on_change.as_ref() {
                        let _ = le_execute(
                            &action_key,
                            LineEditOp::Kill(text_editor::Motion::Home),
                            oc,
                        );
                        return le_execute(
                            &action_key,
                            LineEditOp::Kill(text_editor::Motion::End),
                            oc,
                        );
                    }
                    return Some(text_editor::Binding::Sequence(vec![]));
                }
                if let Some(op) = op {
                    if let Some(oc) = on_change.as_ref() {
                        return le_execute(&action_key, op, oc);
                    }
                }
                return Some(text_editor::Binding::Sequence(vec![]));
            }
        }
        if !name.is_empty() {
            // 1. .at 声明优先
            if let Some(msg) = keydown.get(&name) {
                return Some(text_editor::Binding::Custom(msg.clone()));
            }
            // 2. 模式表
            if let Some(op) = line_edit_keymap(&mode).get(&name).cloned() {
                match op {
                    LineEditOp::Handler => {}
                    LineEditOp::BeginPending => {
                        *pending2.borrow_mut() = Some("d");
                        return Some(text_editor::Binding::Sequence(vec![]));
                    }
                    op => {
                        if let Some(oc) = on_change.as_ref() {
                            if let Some(b) = le_execute(&action_key, op, oc) {
                                return Some(b);
                            }
                        }
                    }
                }
            }
        }
        // 3. vi-normal 兜底:吞掉可打印字符
        if mode == "vi-normal" {
            if let Some(t) = kp.text.as_deref() {
                if t.chars().any(|c| !c.is_control()) {
                    return Some(text_editor::Binding::Sequence(vec![]));
                }
            }
        }
        // 4. iced 默认
        text_editor::Binding::from_key_press(kp)
    })
}

/// Plan 057 续(富文本输入):textarea 的 on_action 事件接线 — Enter 走
/// on_submit(onenter),其余走 on_change(oninput);input_value 经 ghost 剥离。
/// 泛型于 Highlighter,使 PlainText(存量)与 SpanHighlighter(富文本)共用。
fn wire_textarea_actions<H>(
    editor: iced::widget::TextEditor<'static, H, IcedMessage>,
    on_change: Option<IcedMessage>,
    on_submit: Option<IcedMessage>,
) -> iced::Element<'static, IcedMessage>
where
    H: iced_widget::core::text::Highlighter,
{
    // In inspect-capture mode, render read-only (no on_action) so
    // wrap_debug's mouse_area can capture hover/click.
    let on_change = if inspect_capture_active() {
        None
    } else {
        on_change
    };
    let on_submit = if inspect_capture_active() {
        None
    } else {
        on_submit
    };
    // Plan 053 M4: Enter fires the on_submit (onenter) handler instead of
    // on_change. Plan 057 续:ghost 嵌入内容,派发前剥离已知后缀。
    let is_enter = |action: &text_editor::Action| {
        matches!(action, text_editor::Action::Edit(text_editor::Edit::Enter))
    };
    if let Some(msg) = on_change {
        let msg_clone = msg.clone();
        let submit_clone = on_submit.clone();
        editor
            .on_action(move |action| {
                let action_key = format!("{}_{}", msg_clone.widget, msg_clone.event);
                if is_enter(&action) {
                    if let Some(sm) = submit_clone.clone() {
                        let text = strip_ghost_suffix(
                            &action_key,
                            &textarea_perform_action(&action_key, action),
                        );
                        IcedMessage {
                            widget: sm.widget.clone(),
                            event: sm.event.clone(),
                            input_value: Some(text),
                        }
                    } else {
                        let text = strip_ghost_suffix(
                            &action_key,
                            &textarea_perform_action(&action_key, action),
                        );
                        IcedMessage {
                            widget: msg_clone.widget.clone(),
                            event: msg_clone.event.clone(),
                            input_value: Some(text),
                        }
                    }
                } else {
                    let text = strip_ghost_suffix(
                        &action_key,
                        &textarea_perform_action(&action_key, action),
                    );
                    IcedMessage {
                        widget: msg_clone.widget.clone(),
                        event: msg_clone.event.clone(),
                        input_value: Some(text),
                    }
                }
            })
            .into()
    } else if let Some(sm) = on_submit {
        let sm_clone = sm.clone();
        let action_key = format!("{}_{}", sm.widget, sm.event);
        editor
            .on_action(move |action| {
                let enter = is_enter(&action);
                let text =
                    strip_ghost_suffix(&action_key, &textarea_perform_action(&action_key, action));
                if enter {
                    IcedMessage {
                        widget: sm_clone.widget.clone(),
                        event: sm_clone.event.clone(),
                        input_value: Some(text),
                    }
                } else {
                    IcedMessage {
                        widget: sm_clone.widget.clone(),
                        event: sm_clone.event.clone(),
                        input_value: Some(text),
                    }
                }
            })
            .into()
    } else {
        editor.into()
    }
}

// ── Plan 057 续(富文本输入):原生着色 textarea ────────────────────────
// 语法着色不再走「透明文字 + 叠加层」,而是 text_editor 原生 Highlighter:
// (text, kind) 连续段 + ghost 建议后缀 → 逐段颜色/字重直接落进编辑器文字。

/// 语义着色段类型 — 对齐 .at DoTokenize 的 kind,外加 Ghost(灰色建议)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanKind {
    Command,
    ExternalCmd,
    String,
    Variable,
    Operator,
    Redirect,
    Comment,
    Flag,
    Whitespace,
    Arg,
    Ghost,
    /// PLAN-493: mention 命中段（textarea mentions 能力）——builder 期
    /// mention_segments 产出 kind "mention"。
    Mention,
    Plain,
}

fn parse_span_kind(kind: &str) -> SpanKind {
    match kind {
        "Command" => SpanKind::Command,
        "ExternalCmd" => SpanKind::ExternalCmd,
        "String" => SpanKind::String,
        "Variable" => SpanKind::Variable,
        "Operator" => SpanKind::Operator,
        "Redirect" => SpanKind::Redirect,
        "Comment" => SpanKind::Comment,
        "Flag" => SpanKind::Flag,
        "Whitespace" => SpanKind::Whitespace,
        "Arg" => SpanKind::Arg,
        "Ghost" => SpanKind::Ghost,
        "mention" => SpanKind::Mention,
        _ => SpanKind::Plain,
    }
}

/// 按行预切的着色段(字节范围已重定位到行内)。Highlighter 的 Settings。
pub type SpanLines = Vec<Vec<(std::ops::Range<usize>, SpanKind)>>;

/// 预计算着色的 Highlighter:lines 全量替换(update 时重置行游标,从行 0
/// 重着色 —— iced_highlighter 的 update 同款约定),highlight_line 顺序消费。
/// Plan 058(着色修复):Settings 携带完整文本参与相等比较。此前仅
/// SpanLines(范围+kind)时,"ls Cargo.toml" 与 "ls Cargo.lock" 的 spans
/// 完全相等(同长度同类型)→ iced settings-diff 判定无变化 → 不调
/// update()/不重置行游标 → cosmic 增量着色跳过变更行 → 残留旧属性
/// (Tab 轮换时 ls 时而普通色的根因)。文本入 Settings 后任何文本变化
/// 都触发 update + 重置,增量契约恢复。
#[derive(Debug, Clone, PartialEq)]
pub struct SpanSettings {
    pub text: String,
    pub lines: SpanLines,
}

pub struct SpanHighlighter {
    lines: SpanLines,
    line_idx: usize,
}

impl iced_widget::core::text::Highlighter for SpanHighlighter {
    type Settings = SpanSettings;
    type Highlight = SpanKind;
    type Iterator<'a> = std::vec::IntoIter<(std::ops::Range<usize>, SpanKind)>;

    fn new(settings: &Self::Settings) -> Self {
        Self {
            lines: settings.lines.clone(),
            line_idx: 0,
        }
    }

    fn update(&mut self, settings: &Self::Settings) {
        // 整体替换 → 重置游标,让增量 highlight 从行 0 重喂。
        self.lines = settings.lines.clone();
        self.line_idx = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.line_idx = line;
    }

    fn highlight_line(&mut self, _line: &str) -> Self::Iterator<'_> {
        let idx = self.line_idx;
        self.line_idx += 1;
        self.lines.get(idx).cloned().unwrap_or_default().into_iter()
    }

    fn current_line(&self) -> usize {
        self.line_idx
    }
}

/// kind → Format(颜色/字重)。调色板对齐 .at 视图层原有的 Tailwind 语义
/// (emerald-400/sky-300/amber-300/red-400/pink-400/gray-400/purple-300)。
fn span_kind_to_format(
    highlight: &SpanKind,
    _theme: &iced::Theme,
) -> iced_widget::core::text::highlighter::Format<iced::Font> {
    let c = |r: u8, g: u8, b: u8| iced::Color::from_rgb8(r, g, b);
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    match highlight {
        SpanKind::Command => iced_widget::core::text::highlighter::Format {
            color: Some(c(52, 211, 153)), // emerald-400
            font: Some(bold),
        },
        SpanKind::ExternalCmd => iced_widget::core::text::highlighter::Format {
            color: Some(c(125, 211, 252)), // sky-300
            font: None,
        },
        SpanKind::String => iced_widget::core::text::highlighter::Format {
            color: Some(c(252, 211, 77)), // amber-300
            font: None,
        },
        SpanKind::Variable => iced_widget::core::text::highlighter::Format {
            color: Some(c(248, 113, 113)), // red-400
            font: None,
        },
        SpanKind::Operator => iced_widget::core::text::highlighter::Format {
            color: Some(c(244, 114, 182)), // pink-400
            font: Some(bold),
        },
        SpanKind::Redirect | SpanKind::Comment => iced_widget::core::text::highlighter::Format {
            color: Some(c(156, 163, 175)), // gray-400
            font: None,
        },
        SpanKind::Flag => iced_widget::core::text::highlighter::Format {
            color: Some(c(216, 180, 254)), // purple-300
            font: None,
        },
        SpanKind::Ghost => iced_widget::core::text::highlighter::Format {
            // 低饱和半透明灰 — 对齐 vue 的 text-muted-foreground/35。
            color: Some(iced::Color::from_rgba(0.45, 0.48, 0.54, 0.45)),
            font: None,
        },
        SpanKind::Mention => iced_widget::core::text::highlighter::Format {
            // PLAN-493: mention 前景蓝 — 对齐 musk 的
            // text-[hsl(220_90%_56%)]（≈ blue-600）。iced Format 无 per-span
            // 背景，web 侧的 bg tint 不复刻（跨端差异登记）。
            color: Some(c(37, 99, 235)),
            font: None,
        },
        SpanKind::Whitespace | SpanKind::Arg | SpanKind::Plain => {
            iced_widget::core::text::highlighter::Format::default()
        }
    }
}

/// (text, kind) 连续段 + ghost → 按行预切的字节范围段。spans 必须无缝覆盖
/// value(DoTokenize 语义);不满足时返回空(不着色,防错位)。
fn build_span_lines(highlight: &[(String, String)], value: &str, ghost: &str) -> SpanSettings {
    let mut full: Vec<(std::ops::Range<usize>, SpanKind)> = Vec::new();
    let mut concat = String::new();
    let mut off = 0usize;
    for (text, kind) in highlight {
        concat.push_str(text);
        let end = off + text.len();
        if end > off {
            full.push((off..end, parse_span_kind(kind)));
        }
        off = end;
    }
    // 防线:段文本拼接必须恰为 value —— CJK 字节钳制等来源可能造成缺口/重叠。
    if concat != value {
        return SpanSettings {
            text: String::new(),
            lines: Vec::new(),
        };
    }
    if !ghost.is_empty() {
        full.push((value.len()..value.len() + ghost.len(), SpanKind::Ghost));
    }
    let content = format!("{}{}", value, ghost);
    // 切行:段跨 \n 时拆成行内片段(Whitespace 段可含续行换行)。
    let mut lines: SpanLines = vec![Vec::new()];
    let mut line_start = 0usize;
    for (r, kind) in full {
        let mut s = r.start;
        while s < r.end {
            match content[s..r.end].find('\n') {
                Some(rel) => {
                    let nl = s + rel;
                    if nl > s {
                        lines
                            .last_mut()
                            .unwrap()
                            .push((s - line_start..nl - line_start, kind));
                    }
                    lines.push(Vec::new());
                    line_start = nl + 1;
                    s = nl + 1;
                }
                None => {
                    lines
                        .last_mut()
                        .unwrap()
                        .push((s - line_start..r.end - line_start, kind));
                    s = r.end;
                }
            }
        }
    }
    SpanSettings {
        text: content,
        lines,
    }
}

/// Plan 446 批五 U3: textarea 超大内容降级门槛(字节)。
///
/// 现场机理(auto-os-config roles 详情态,§P/U3):sidecar 数据被转义翻倍
/// bug 损坏成 ~1.31M 连续反斜杠进入 textarea(iced `text_editor`)——
/// cosmic-text 对 `-`/`\` 等字形的整形/布局代价约为常观数字的百倍量级
/// (corpus 实测近似线性 ≈60µs/字符:5K≈0.3s / 80K≈5s / 320K≈20s /
/// 655K+ 每帧分钟级),iced 事件循环被单帧渲染永久占用 —— 截图通道 10s
/// 超时只是最显眼症状,实质是整个 UI 冻结。分行/零宽断行符均无效(代价
/// 按字符计,与段落结构无关,corpus `ta_lines`/ZWSP 变体实证)。
///
/// 处方:超过本门槛的 textarea 值不再进编辑器,降级为**只读预览**
/// (`oversized_textarea_preview`:提示行 + 截断快照)。无编辑器即无
/// onchange 回流 —— store 原值完整保留,不存在截断落盘风险;正常尺寸
/// (<64KB)的编辑路径零变化。阈值取 64KB:现场健康 sidecar 为 KB 量级,
/// 误伤面可忽略。
const TEXTAREA_INLINE_EDIT_CAP: usize = 64 * 1024;

/// 预览快照展示的头部长度(字符)。只读预览是"看",不是"编"——完整内容
/// 始终在 store,外部编辑器工作流不受影响。
const TEXTAREA_PREVIEW_HEAD_CHARS: usize = 32 * 1024;

/// 判定 textarea 值是否超过内联编辑门槛(降级只读预览)。
pub(crate) fn textarea_needs_preview(value: &str) -> bool {
    value.len() > TEXTAREA_INLINE_EDIT_CAP
}

/// 超大 textarea 值的只读预览:提示行 + 截断快照(Plan 446 批五 U3)。
/// 泛型于消息类型:纯展示元素,不携带任何事件。
pub(crate) fn oversized_textarea_preview<M: Clone + std::fmt::Debug + 'static>(
    value: &str,
) -> iced::Element<'static, M> {
    let total_chars = value.chars().count();
    let head: String = value.chars().take(TEXTAREA_PREVIEW_HEAD_CHARS).collect();
    let hint = format!(
        "(autoui) value too large for inline editing ({} chars / {} bytes) — read-only preview of the first {} chars; full value is preserved in state.",
        total_chars,
        value.len(),
        TEXTAREA_PREVIEW_HEAD_CHARS
    );
    // 预览文本必须 Fill 宽度:text 默认 Shrink,其 min 宽 = 最长不可断行
    // (病态数据即百万像素),会把宿主行整体挤出窗口(实测主区只剩标题)。
    iced::widget::column![
        iced::widget::text(hint).size(11).width(iced::Length::Fill),
        iced::widget::text(head).width(iced::Length::Fill),
    ]
    .width(iced::Length::Fill)
    .into()
}

/// Get or create a `&'static text_editor::Content` for the given key, synced to `value`.
fn get_textarea_content(key: &str, value: &str) -> &'static text_editor::Content {
    // Phase 1: ensure the entry exists (under lock)
    {
        let mut map = TEXTAREA_CONTENTS.lock().unwrap();
        map.entry(key.to_string())
            .or_insert_with(|| Box::leak(Box::new(text_editor::Content::with_text(value))));
    }
    // Phase 2: update content in-place (under lock) — ONLY when the text
    // actually changed. Unconditionally replacing on every render reset the
    // cursor to offset 0 each frame, so every freshly typed character was
    // inserted at the START of the line (typing "ls" showed "sl").
    // When the value did change (e.g. handler wrote state), rebuild and park
    // the caret at the document end — the sane default for programmatic sets.
    {
        let mut map = TEXTAREA_CONTENTS.lock().unwrap();
        if let Some(content) = map.get_mut(key) {
            if content.text() != value {
                **content = text_editor::Content::with_text(value);
                content.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            }
        }
    }
    // Phase 3: get a raw pointer under lock, return as &'static outside lock.
    // SAFETY: The Box is leaked so the allocation lives for 'static.
    // We only mutate under the Mutex. The raw pointer is derived from
    // a &'static mut that came from Box::leak, so it remains valid.
    let ptr: *const text_editor::Content;
    {
        let map = TEXTAREA_CONTENTS.lock().unwrap();
        ptr = map.get(key).map(|c| &**c as *const _).unwrap();
    }
    // SAFETY: ptr points to a leaked Box that lives for 'static.
    unsafe { &*ptr }
}

/// Perform an action on a textarea content and return the resulting text.
fn textarea_perform_action(key: &str, action: text_editor::Action) -> String {
    let mut map = TEXTAREA_CONTENTS.lock().unwrap();
    if let Some(content) = map.get_mut(key) {
        content.perform(action);
        content.text()
    } else {
        String::new()
    }
}

// ── Plan 057 续(富文本输入):ghost 嵌入内容 + 编辑事件剥离 ────────────

/// 每个 textarea key 当前嵌入的 ghost 后缀(渲染时写入,编辑派发时读)。
lazy_static::lazy_static! {
    static ref TEXTAREA_GHOSTS: Mutex<std::collections::HashMap<String, String>> =
        Mutex::new(std::collections::HashMap::new());
    /// Plan 057 续(Ctrl+F 光标修复):每个 key 上次渲染的 (value, ghost)。
    /// 拼接文本相同但 (value,ghost) 边界移动时(如 Ctrl+F 接受全部 ghost:
    /// "ec"+"ho…" → "echo…"+""),content 文本不变但光标必须重定位到新
    /// input 末尾 —— 树位移重置的编辑器状态也会被全量重建纠正。
    static ref TEXTAREA_LAST_INPUT: Mutex<std::collections::HashMap<String, (String, String)>> =
        Mutex::new(std::collections::HashMap::new());
}

/// 富文本版内容缓存:content = value + ghost(ghost 经 Highlighter 染灰)。
/// value 或 ghost 变化才重建;重建后光标置于 **value 末尾**(DocumentEnd 再
/// 回退 ghost 字符数),避免后续键入落到 ghost 之后。
fn get_textarea_content_rich(key: &str, value: &str, ghost: &str) -> &'static text_editor::Content {
    {
        let mut map = TEXTAREA_CONTENTS.lock().unwrap();
        map.entry(key.to_string())
            .or_insert_with(|| Box::leak(Box::new(text_editor::Content::with_text(value))));
    }
    {
        let mut ghosts = TEXTAREA_GHOSTS.lock().unwrap();
        ghosts.insert(key.to_string(), ghost.to_string());
    }
    {
        let mut map = TEXTAREA_CONTENTS.lock().unwrap();
        let want = format!("{}{}", value, ghost);
        // Plan 057 续(Ctrl+F 光标修复):重建条件从「拼接文本变化」放宽为
        // 「(value, ghost) 变化」。Ctrl+F 接受全部 ghost 后拼接文本不变,
        // 但 input/ghost 边界移动了 —— 不重建的话光标停在旧 input 末尾
        // (或树位移重置后的行首),而期望在完整 input 末尾。
        let boundary_moved = {
            let mut last = TEXTAREA_LAST_INPUT.lock().unwrap();
            let moved = last
                .get(key)
                .map(|(v, g)| v != value || g != ghost)
                .unwrap_or(true);
            last.insert(key.to_string(), (value.to_string(), ghost.to_string()));
            moved
        };
        if let Some(content) = map.get_mut(key) {
            if content.text() != want || boundary_moved {
                // Plan 057 续(行内编辑):echo 重建(编辑器自身编辑/移动引起)
                // 保持光标字节偏移(编辑点,钳回 value 区);外部变更(历史/
                // 补全/ghost 接受)维持 value 末尾 —— C-b 后打字不再被拽尾。
                let echo = TEXTAREA_ECHO_KEYS.lock().unwrap().remove(key);
                let preserve = if echo {
                    Some(le_cursor_offset(content))
                } else {
                    None
                };
                **content = text_editor::Content::with_text(&want);
                match preserve {
                    Some(off) => {
                        le_move_to_offset(content, &want, off.min(value.len()));
                    }
                    None => {
                        content
                            .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                        for _ in 0..ghost.chars().count() {
                            content.perform(text_editor::Action::Move(text_editor::Motion::Left));
                        }
                    }
                }
            }
        }
    }
    let ptr: *const text_editor::Content;
    {
        let map = TEXTAREA_CONTENTS.lock().unwrap();
        ptr = map.get(key).map(|c| &**c as *const _).unwrap();
    }
    // SAFETY: 同 get_textarea_content —— Box::leak 的 'static 分配,仅锁内变更。
    unsafe { &*ptr }
}

/// 编辑事件剥离:新内容若以本编辑器已知 ghost 后缀结尾 → 剥掉;否则(用户
/// 改写/选中覆盖了 ghost)整段视为真实输入,ghost 由状态重算自愈。
fn strip_ghost_suffix(key: &str, text: &str) -> String {
    let ghosts = TEXTAREA_GHOSTS.lock().unwrap();
    if let Some(g) = ghosts.get(key) {
        if !g.is_empty() && text.len() >= g.len() && text.ends_with(g.as_str()) {
            return text[..text.len() - g.len()].to_string();
        }
    }
    text.to_string()
}

/// Retrieve the last input text value captured by an Input's on_input callback.
/// Called from generated Component::on() handlers to read user input.
pub fn last_input_text() -> String {
    INPUT_TEXT.with(|t| t.borrow().clone())
}

/// PLAN-025 T-02（D2 定案 A）：INPUT_TEXT 代写口——native queue 投影器
/// 聚焦框编辑后同线程写入（与 iced 窗口路径写点语义等价：写入 = 焦点框
/// 当前文本；MCP 派发臂 renderer.rs 同款先例），生成 `on()` 经
/// [`last_input_text`] 读面消费。同线程纪律：ClientPump 泵与
/// `component.on` 同线程。
pub fn store_input_text(text: &str) {
    INPUT_TEXT.with(|t| *t.borrow_mut() = text.to_string());
}

// PLAN-014 T-06：按职责家族拆分的子模块（原单文件条目的纯移动）。
// mod.rs 保留：文件头助手与 thread-locals/statics（INPUT_TEXT/
// INSPECT_CAPTURE/TEXTAREA_CONTENTS/P725_INPUT_BINDINGS/SpanHighlighter/
// IntoIcedElement trait）、IcedMessage 与 convert_view_messages、全部测试。
// 消息序/active 判据/last-owner exit/纹理与 external pin 寿命零改。
mod desktop_host;
mod host;
mod media;
#[cfg(windows)]
mod native_accessibility;
mod projection;
#[cfg(feature = "aace-retained-grid")]
mod retained_grid;
#[cfg(feature = "aace-retained-grid")]
pub use retained_grid::{retain_button_grids, grid_metrics};
#[cfg(not(feature = "aace-retained-grid"))]
pub fn retain_button_grids<M: PartialEq + 'static>() {}
#[cfg(not(feature = "aace-retained-grid"))]
pub fn grid_metrics() -> [u64; 5] { [0; 5] }
mod style_widgets;
mod subscriptions;

// PLAN-014 T-06：公开面恢复——外部经 `ui::iced::renderer::X` 的路径与拆分前逐名一致。
use devtools::*;
pub use devtools::{
    find_view_by_path_generic, run_app, run_app_devtools, run_app_with_task,
    run_app_with_task_devtools, run_app_with_title, run_native_iced_pixels, ComponentIced,
    DevToolsWrapper, NativePixelsMsg,
};
use host::*;
pub use host::{
    extract_root_view_fit_size, run_desktop_fullscreen, run_desktop_with_options,
    startup_window_fit, startup_window_hidden, startup_window_level, startup_window_position,
    startup_window_size, window_title, DesktopOptions,
};
use media::*;
use projection::*;
use shell_state::*;
use style_widgets::*;
pub use style_widgets::{
    GridCellSpec, IntoIcedElement, INTER_FONT, INTER_FONT_MEDIUM, INTER_FONT_REGULAR,
    INTER_FONT_SEMIBOLD, WALLPAPER_INKWASH, WALLPAPER_RICEPAPER,
};
use subscriptions::*;
pub use subscriptions::{
    host_exit_generation, host_exit_window_begin, inject_shell_event, request_host_exit,
};
pub(crate) use devtools::column_layer_partition;
pub(crate) use devtools::{component_shortcut_key, track_input_text};
pub(crate) use media::{load_image_bytes, lucide_svg_doc_with};
pub use media::shadcn_theme;
pub use devtools::run_app_with_theme;
pub(crate) use shell_state::{InspectorSections, ToastReq};
pub(crate) use style_widgets::rewrite_viewport_units;
pub(crate) use style_widgets::{
    build_column, dynamic_abs_layer_position, layout_hover_flag, wrap_layout_events,
};
pub(crate) use subscriptions::{DevToolsTab, InspectorSubTab};
mod devtools;
mod shell_state;
/// Sentinel event name for hot-reload tick messages.
const HOT_RELOAD_EVENT: &str = "__hot_reload";

/// Sentinel event name for periodic .Tick messages (stopwatch, timers, etc.)
const TICK_EVENT: &str = "__tick";

/// Send-safe message type for the iced boundary.
///
/// `DynamicMessage` contains `Vec<Value>` where `Value` uses `Rc<RefCell<T>>`
/// internally, making it NOT `Send`. This wrapper carries only the event name
/// and widget name — sufficient for all current AuraViewBuilder events (onclick
/// handlers always have empty args).
///
/// Since `IcedMessage` only has `String` fields, it IS `Send` by default.
#[derive(Clone, Debug)]
pub struct IcedMessage {
    pub widget: String,
    pub event: String,
    /// Carries the text value from input `on_input` callbacks.
    pub input_value: Option<String>,
}

/// Delimiter used to embed a typed onclick payload in the `event` String so it
/// survives iced's `Send` boundary. Pair with `decode_payload` in
/// `dynamic.rs`. `\u{1F}` (ASCII unit separator) cannot appear in a handler
/// name. Format: `{event}\u{1F}{typechar}\u{1F}{value}`.
// PLAN-814 R9-03：单源定义上移 ui::mcp_types（headless 同轨）；此处再
// 导出保旧路径与 const 值单源。
pub(crate) use crate::ui::mcp_types::PAYLOAD_SEP;

/// PLAN-765 T-02（纪要三附注，F-5）：update 通用路径的事件名推导——`.`
/// 前缀剥离 + 路径装饰 `::` 尾段截取。关键修正：`::` 截取**只作用于首个
/// [`PAYLOAD_SEP`] 之前的事件名段**——载荷体（HTTP 回填 JSON 的 body 含
/// 代码文本 `std::process` 等）携带 `::` 时，旧实现按全文 `rfind("::")`
/// 截断会把 handler 名截成载荷尾段，回填静默丢拍（musk K10"长寿实例
/// 空渲染/特定会话内容"观察同形）。
pub(crate) fn derive_event_name(raw: &str) -> String {
    let name = raw.trim_start_matches('.');
    let head_end = name.find(PAYLOAD_SEP).unwrap_or(name.len());
    let head = &name[..head_end];
    match head.rfind("::") {
        // 常见路径：事件名段无 `::` 装饰——整串（含载荷后缀）直接接管，
        // 与旧行为零差异。
        None => name.to_string(),
        // 罕见路径：装饰名（可能含载荷）——重组，载荷后缀原样保留。
        Some(pos) => format!("{}{}", &head[pos + 2..], &name[head_end..]),
    }
}

/// PLAN-044 T5/T6：ghost 占位 state 写入（OnEditorFocus 拦截与 __mcp_click
/// 合成点击共用一条写入路径）。ghost_id = "block-N" 字符串（vue
/// data-block-id 同源；空串 = 无 ghost）；ghost_height 带 +1e-3 强制分数
/// 形态（防 nanbox 整值丢标签，0.001px 误差不可见——043 T6 frac 同口径）。
/// id < 0 = 失焦变体（清空）。
/// PLAN-057：editor_drag 坐标序列解析（"x0,y0;x1,y1;..." → (x, y) 对）。
/// 纯字符串面（拦截臂与单测共用）；mcp_server 侧已整体校验，此处坏段
/// 防御跳过。
fn parse_drag_points(pts: &str) -> Vec<(f32, f32)> {
    pts.split(';')
        .filter(|s| !s.is_empty())
        .filter_map(|p| {
            let mut it = p.split(',');
            match (
                it.next()?.trim().parse::<f32>().ok(),
                it.next()?.trim().parse::<f32>().ok(),
            ) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => None,
            }
        })
        .collect()
}


/// Embed all onclick payload args (type-tagged) into the event string so they
/// can be carried by the `Send` `IcedMessage`. Each arg is encoded as
/// `{tc}{SEP}{val}` appended after the event name. Multi-arg handlers like
/// `.Reveal(cell.x, cell.y)` need both args; previously only the first was
/// encoded (Plan 402 bug 4). See `decode_payload`.
// PLAN-814 R9-03：单源上移 ui::mcp_types；此处再导出保旧路径。
pub(crate) use crate::ui::mcp_types::encode_payload;

impl IcedMessage {
    /// Convert a `DynamicMessage` reference into an `IcedMessage`.
    ///
    /// `Value` is not `Send`, so the typed payload `args` cannot ride in the
    /// `Send` `IcedMessage` directly. Instead `encode_payload` embeds the first
    /// onclick payload arg (type-tagged) into the `event` String; the renderer's
    /// dispatcher (`DynamicComponent::on_with_input`) decodes it back and
    /// forwards it to `call_handler`. Without this, `onclick: .SelectDay(cell.date)`
    /// arrives with no payload and the handler runs with the wrong arg count.
    fn from_dynamic(msg: &DynamicMessage) -> Self {
        match msg {
            DynamicMessage::Typed {
                widget_name,
                event_name,
                args,
            } => IcedMessage {
                widget: widget_name.clone(),
                event: encode_payload(event_name, args),
                input_value: None,
            },
            // PLAN-041 T-02: instance-bound events carry the identity across
            // the Send boundary embedded in the widget name (U+0001 marker,
            // stripped at the on_with_input_for entry — same convention as
            // the `@seq` path decoration).
            DynamicMessage::TypedInst {
                widget_name,
                event_name,
                args,
                instance,
            } => IcedMessage {
                widget: format!("{}\u{1}{}", widget_name, instance),
                event: encode_payload(event_name, args),
                input_value: None,
            },
            DynamicMessage::String(name) => IcedMessage {
                widget: String::new(),
                event: name.clone(),
                input_value: None,
            },
        }
    }
}

// ============================================================================
// PLAN-737：wikilink 激活合成通道派发表
// ============================================================================

/// PLAN-737：storage key → VM 轨 wikilink 激活回调（IcedMessage 产物）。
///
/// 为什么需要：PLAN-732 的激活出口在 widget `publish`（真实事件泵路径）；
/// 而 MCP 合成通道 `__mcp_drag_ade` 直调 `core.handle_input`（057 keyed
/// 寻址、不经 widget）——其抬起腿放行的 `DocOutput.link_activated` 此前
/// 被整条丢弃，真实 merged 生产窗口经该通道的完整点击**永远零激活**
/// （jade PLAN-037 T-02 解锁缺陷根因，本仓探针 + 插桩定谳：点击门
/// same=true 恒成立、ACTIVATED publish 恒不发生）。
///
/// 装配：lower 期 `convert_view_messages` AutodownEditor 臂注册（同 key
/// 覆写）——与 widget `on_link` 共用**同一 LinkCallback 闭包**（消息构造
/// 单源，无第二套事件名/载荷拼装）。消费：`__mcp_drag_ade` 抬起腿经
/// [`ade_link_dispatch_message`]。
///
/// 契约边界（不弱化 SD-01）：真实事件泵路径零变化——widget 仍经自身
/// on_link 发布（C-04 结构性实例绑定不动摇）；本表是 MCP 合成通道的
/// keyed 寻址补充（与 `__mcp_key`/`__mcp_drag_ade` 既有寻址模型同域），
/// 生命周期与编辑壳 core 注册表同键同域（同 key 覆写、无 dispose 面
/// ——core 注册表同样无过期，两表一致）。`__mcp_click`（press-only
/// ghost 语义）不受影响——门不闭合零激活（K-04 冻结负例锚）。
#[cfg(feature = "autodown")]
static ADE_LINK_DISPATCH: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, crate::ui::view::LinkCallback<IcedMessage>>>,
> = std::sync::OnceLock::new();

/// PLAN-737：合成通道派发注册（lowering 装配期；同 key 覆写）。
#[cfg(feature = "autodown")]
pub(crate) fn ade_link_dispatch_register(sk: &str, cb: crate::ui::view::LinkCallback<IcedMessage>) {
    ADE_LINK_DISPATCH
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap()
        .insert(sk.to_string(), cb);
}

/// PLAN-737：合成通道激活消费——抬起腿放行的 link_activated → 注册回调
/// 构造 IcedMessage（`IcedMessage::from_dynamic` 同款 Send 边界封装在
/// 装配闭包内）。None = 该 key 无装配（未挂载/泛型轨/缺回调——与既有
/// keyed 通道语义一致，零派发）。
#[cfg(feature = "autodown")]
pub(crate) fn ade_link_dispatch_message(
    sk: &str,
    act: &crate::ui::autodown_editor::LinkActivation,
) -> Option<IcedMessage> {
    // 键归一：MCP 载荷 sk 为裸键（`wiki/Src.ad`），装配注册键为 storage
    // key 归一形——幂等归一后同键域（PLAN-737 探针 MISS 实录后定谳）。
    let sk = crate::ui::autodown_editor::core::normalize_payload_key(sk);
    let cb = {
        let map = ADE_LINK_DISPATCH
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap();
        let cb = map.get(&sk).cloned();
        if cb.is_none() {
            crate::ui::autodown_editor::core::ade_trace(&format!(
                "link_dispatch MISS {sk} (table keys={:?})",
                map.keys().cloned().collect::<Vec<_>>()
            ));
        }
        cb
    }?;
    Some(cb.call(crate::ui::view::WikiLinkMetrics {
        target: act.target.clone(),
        anchor: act.anchor.clone(),
    }))
}

// ============================================================================
// Dynamic Todo List helpers
// ============================================================================


/// Recursively convert `View<DynamicMessage>` to `View<IcedMessage>`.
///
/// Each variant that carries a message is mapped through
/// [`IcedMessage::from_dynamic`]. Variants without messages are passed through
/// unchanged. Navigation callback variants (Accordion, Tabs, NavigationRail)
/// and Slider use function-pointer or Arc-callback types that cannot be
/// trivially converted, so they are mapped to `View::Empty` as fallback.
fn convert_view_messages(view: AbstractView<DynamicMessage>) -> AbstractView<IcedMessage> {
    match view {
        AbstractView::Empty => AbstractView::Empty,

        AbstractView::Text {
            content,
            style,
            selectable,
        } => AbstractView::Text {
            content,
            style,
            selectable,
        },

        AbstractView::Button {
            label,
            content,
            onclick,
            style,
            on_right_click,
            disabled,
            keyboard,
        } => AbstractView::Button {
            label,
            content: content.map(|c| Box::new(convert_view_messages(*c))),
            onclick: IcedMessage::from_dynamic(&onclick),
            style,
            disabled,
            on_right_click: on_right_click.map(|rc| IcedMessage::from_dynamic(&rc)),
            keyboard: keyboard.map(|bindings| bindings.map(|msg| IcedMessage::from_dynamic(&msg))),
        },

        AbstractView::Row {
            children,
            spacing,
            padding,
            style,
            onclick,
            on_right_click,
        } => AbstractView::Row {
            children: children.into_iter().map(convert_view_messages).collect(),
            spacing,
            padding,
            style,
            // Plan 490 G4：布局件 onclick 穿透转换（DynamicMessage → IcedMessage）。
            onclick: onclick.map(|d| IcedMessage::from_dynamic(&d)),
            // PLAN-002 B：布局件右键同穿透（D-GAP 第四例教训——新字段
            // 每条消息桥臂都必须显式接）。
            on_right_click: on_right_click.map(|d| IcedMessage::from_dynamic(&d)),
        },

        AbstractView::Column {
            children,
            spacing,
            padding,
            style,
            onclick,
            on_right_click,
        } => AbstractView::Column {
            children: children.into_iter().map(convert_view_messages).collect(),
            spacing,
            padding,
            style,
            onclick: onclick.map(|d| IcedMessage::from_dynamic(&d)),
            on_right_click: on_right_click.map(|d| IcedMessage::from_dynamic(&d)),
        },

        AbstractView::Input {
            placeholder,
            accessibility,
            value,
            on_change,
            on_text,
            on_submit,
            navigation,
            width,
            password,
            style,
            disabled,
        } => AbstractView::Input {
            placeholder,
            accessibility,
            value,
            on_change: on_change.map(|m| IcedMessage::from_dynamic(&m)),
            on_text: on_text.map(|callback| {
                crate::ui::view::TextInputCallback::new(move |text| {
                    IcedMessage::from_dynamic(&callback.call(text))
                })
            }),
            on_submit: on_submit.map(|m| IcedMessage::from_dynamic(&m)),
            navigation: navigation.into_iter().map(|(key, msg)| (key, IcedMessage::from_dynamic(&msg))).collect(),
            width,
            password,
            style,
            disabled,
        },

        AbstractView::Textarea {
            placeholder,
            value,
            on_change,
            on_text,
            editor_id,
            on_submit,
            height,
            style,
            disabled,
            highlight,
            ghost,
            keydown,
            keymap,
        } => AbstractView::Textarea {
            placeholder,
            value,
            on_change: on_change.map(|m| IcedMessage::from_dynamic(&m)),
            on_text: on_text.map(|callback| {
                crate::ui::view::TextInputCallback::new(move |text| IcedMessage::from_dynamic(&callback.call(text)))
            }),
            editor_id,
            on_submit: on_submit.map(|m| IcedMessage::from_dynamic(&m)),
            height,
            style,
            disabled,
            highlight,
            ghost,
            keydown: keydown
                .into_iter()
                .map(|(k, m)| (k, IcedMessage::from_dynamic(&m)))
                .collect(),
            keymap,
        },

        AbstractView::CodeEditor {
            key,
            value,
            lang,
            line_numbers,
            wrap,
            vi,
            highlight_current_line,
            readonly,
            tab_width,
            font_size,
            on_change,
            on_cursor,
            on_context_menu,
            search,
            style,
        } => AbstractView::CodeEditor {
            key,
            value,
            lang,
            line_numbers,
            wrap,
            vi,
            highlight_current_line,
            readonly,
            tab_width,
            font_size,
            on_change: on_change.map(|m| IcedMessage::from_dynamic(&m)),
            on_cursor: on_cursor.map(|m| IcedMessage::from_dynamic(&m)),
            on_context_menu: on_context_menu.map(|m| IcedMessage::from_dynamic(&m)),
            search,
            style,
        },

        AbstractView::AutodownEditor {
            key,
            value,
            is_final,
            on_change,
            on_focus,
            on_link,
            placeholder,
            style,
        } => {
            // PLAN-732: wikilink 激活回调跨消息类型包装（LinkCallback
            // newtype；Typed args 双 Str 经 from_dynamic→encode_payload 过
            // Send 边界，decode 后直达 VM handler 形参——499 M2 同路）。
            let on_link = on_link.map(|cb| {
                crate::ui::view::LinkCallback::new(move |m| IcedMessage::from_dynamic(&cb.call(m)))
            });
            // PLAN-737：装配期注册合成通道派发表（同 key 覆写）——
            // __mcp_drag_ade 完整点击门放行的激活经同款回调构造消息
            // （单源闭包；真实事件泵的 widget publish 路径零变化）。
            #[cfg(feature = "autodown")]
            if let Some(cb) = &on_link {
                ade_link_dispatch_register(
                    &crate::ui::autodown_editor::storage_key(&key),
                    cb.clone(),
                );
            }
            #[cfg(not(feature = "autodown"))]
            let _ = &on_link;
            AbstractView::AutodownEditor {
                key,
                value,
                is_final,
                on_change: on_change.map(|m| IcedMessage::from_dynamic(&m)),
                // Plan 044 T2: 块聚焦读出回调跨消息类型包装（FocusCallback newtype）。
                on_focus: on_focus.map(|cb| {
                    crate::ui::view::FocusCallback::new(move |m| {
                        IcedMessage::from_dynamic(&cb.call(m))
                    })
                }),
                on_link,
                placeholder,
                style,
            }
        }

        AbstractView::Checkbox {
            is_checked,
            label,
            on_toggle,
            style,
        } => AbstractView::Checkbox {
            is_checked,
            label,
            on_toggle: on_toggle.map(|m| IcedMessage::from_dynamic(&m)),
            style,
        },

        // PLAN-063 T-04d-2: 锚槽递归转换 child（缺臂会掉进 _ => Empty——
        // 右栏整体消失，本计划实测）。
        AbstractView::AnchorSlot { index, child } => AbstractView::AnchorSlot {
            index,
            child: Box::new(convert_view_messages(*child)),
        },

        // PLAN-781 T-01: 锚点标记递归转换 child（同锚槽纪律）。
        AbstractView::ScrollAnchorMark { pane, key, child } => AbstractView::ScrollAnchorMark {
            pane,
            key,
            child: Box::new(convert_view_messages(*child)),
        },
        AbstractView::FocusTarget { id, activation, keys, on_focus, on_blur, child } => AbstractView::FocusTarget {
            id,
            activation: activation.map(|value| IcedMessage::from_dynamic(&value)),
            keys: keys.into_iter().map(|(key, value)| (key, IcedMessage::from_dynamic(&value))).collect(),
            on_focus: on_focus.map(|value| IcedMessage::from_dynamic(&value)),
            on_blur: on_blur.map(|value| IcedMessage::from_dynamic(&value)),
            child: Box::new(convert_view_messages(*child)),
        },

        AbstractView::Container {
            child,
            padding,
            width,
            height,
            center_x,
            center_y,
            style,
            onclick,
            on_right_click,
        } => AbstractView::Container {
            child: Box::new(convert_view_messages(*child)),
            padding,
            width,
            height,
            center_x,
            center_y,
            style,
            onclick: onclick.map(|d| IcedMessage::from_dynamic(&d)),
            on_right_click: on_right_click.map(|d| IcedMessage::from_dynamic(&d)),
        },

        AbstractView::Scrollable {
            child,
            width,
            height,
            style,
            auto_scroll,
            offset,
            on_scroll,
            axes,
            scrollbar_policy,
            controller,
            measure_key,
        } => AbstractView::Scrollable {
            child: Box::new(convert_view_messages(*child)),
            width,
            height,
            style,
            auto_scroll,
            offset,
            // Plan 043 T1: 滚动读出回调跨消息类型包装（ScrollCallback newtype）。
            on_scroll: on_scroll.map(|cb| {
                crate::ui::view::ScrollCallback::new(move |m| {
                    IcedMessage::from_dynamic(&cb.call(m))
                })
            }),
            // PLAN-656: 纯数据透传。
            axes,
            scrollbar_policy,
            controller,
            // PLAN-126 T-03: pane 作用域 key 透传（probe 认领视口几何）。
            measure_key,
        },

        AbstractView::Radio {
            label,
            is_selected,
            on_select,
            style,
        } => AbstractView::Radio {
            label,
            is_selected,
            on_select: on_select.map(|m| IcedMessage::from_dynamic(&m)),
            style,
        },

        AbstractView::List {
            items,
            spacing,
            style,
        } => AbstractView::List {
            items: items.into_iter().map(convert_view_messages).collect(),
            spacing,
            style,
        },

        AbstractView::Table {
            headers,
            rows,
            spacing,
            col_spacing,
            style,
            table_key,
            col_widths,
            on_col_resize,
        } => AbstractView::Table {
            headers: headers.into_iter().map(convert_view_messages).collect(),
            rows: rows
                .into_iter()
                .map(|r| r.into_iter().map(convert_view_messages).collect())
                .collect(),
            spacing,
            col_spacing,
            style,
            table_key,
            col_widths,
            // Plan 045 T1: 列宽拖拽回调跨消息类型包装（ScrollCallback 同款）。
            on_col_resize: on_col_resize.map(|cb| {
                crate::ui::view::ColResizeCallback::new(move |m| {
                    IcedMessage::from_dynamic(&cb.call(m))
                })
            }),
        },

        AbstractView::ProgressBar {
            progress,
            style,
            on_seek,
        } => AbstractView::ProgressBar {
            progress,
            style,
            on_seek: on_seek.map(|h| {
                crate::ui::view::PointerMoveHandler::new(move |x, y| {
                    IcedMessage::from_dynamic(&h.call(x, y))
                })
            }),
        },

        AbstractView::Image { src, style } => AbstractView::Image { src, style },
        AbstractView::ImageSurface {
            src,
            alt,
            width,
            height,
            quality,
            fit,
            zoom,
            offset_x,
            offset_y,
            rotation,
            filter,
            on_error,
            on_loaded,
            on_wheel,
            on_pan,
            on_double_click,
            style,
        } => AbstractView::ImageSurface {
            src,
            alt,
            width,
            height,
            quality,
            fit,
            zoom,
            offset_x,
            offset_y,
            rotation,
            filter,
            on_error: on_error.map(|m| IcedMessage::from_dynamic(&m)),
            on_loaded: on_loaded.map(|m| IcedMessage::from_dynamic(&m)),
            // PLAN-089 T-02: 输入三臂随消息类型重映射（载荷回调保留；
            // Video on_time_update 臂同款 Arc 包装）。
            on_wheel: on_wheel
                .map(|cb| cb.map_message(std::sync::Arc::new(|m: DynamicMessage| IcedMessage::from_dynamic(&m)))),
            on_pan: on_pan
                .map(|cb| cb.map_message(std::sync::Arc::new(|m: DynamicMessage| IcedMessage::from_dynamic(&m)))),
            on_double_click: on_double_click
                .map(|cb| cb.map_message(std::sync::Arc::new(|m: DynamicMessage| IcedMessage::from_dynamic(&m)))),
            style,
        },

        // PLAN-617 T-19: `video` **必须**显式臂——否则掉进下方 `_ => Empty`
        // 兜底，VM 动态路径下整个播放面静默消失（与上面 Grid / MouseArea / select
        // 同一坑：这已经是第四次踩它了）。
        // PLAN-712 T-04: 上行 handler 随消息类型重映射（DynamicMessage →
        // IcedMessage，ScrollCallback 臂同款 Arc 包装）。
        AbstractView::Video {
            src,
            paused,
            position,
            seek_revision,
            tracking,
            volume,
            muted,
            rate,
            label,
            on_time_update,
            on_loaded_metadata,
            on_play_state,
            on_ended,
            on_media_error,
            media_key,
            style,
            controls,
        } => AbstractView::Video {
            src,
            paused,
            position,
            seek_revision,
            tracking: tracking.map(|tracked| tracked.map(|message| IcedMessage::from_dynamic(&message))),
            volume,
            muted,
            rate,
            label,
            on_time_update: on_time_update.map(|cb| {
                crate::ui::view::MediaEventHandler::new(move |p| {
                    IcedMessage::from_dynamic(&cb.call(p))
                })
            }),
            on_loaded_metadata: on_loaded_metadata.map(|cb| {
                crate::ui::view::MediaEventHandler::new(move |p| {
                    IcedMessage::from_dynamic(&cb.call(p))
                })
            }),
            on_play_state: on_play_state.map(|cb| {
                crate::ui::view::MediaEventHandler::new(move |p| {
                    IcedMessage::from_dynamic(&cb.call(p))
                })
            }),
            on_ended: on_ended.map(|m| IcedMessage::from_dynamic(&m)),
            on_media_error: on_media_error.map(|cb| {
                crate::ui::view::MediaEventHandler::new(move |p| {
                    IcedMessage::from_dynamic(&cb.call(p))
                })
            }),
            media_key,
            style,
            controls,
        },

        // Plan 319: recurse into Grid cells. MUST be explicit — the `_ => Empty`
        // catch-all below would silently drop the entire grid (the calendar's
        // dates vanished because Grid hit the wildcard).
        AbstractView::Grid {
            cols,
            gap,
            cells,
            style,
        } => AbstractView::Grid {
            cols,
            gap,
            cells: cells.into_iter().map(convert_view_messages).collect(),
            style,
        },

        // Overlay has no messages of its own, but both layers must survive the
        // DynamicMessage → IcedMessage bridge. Otherwise absolute-positioned
        // gallery examples lose their entire preview before reaching the renderer.
        AbstractView::Overlay {
            base,
            content,
            position,
        } => AbstractView::Overlay {
            base: Box::new(convert_view_messages(*base)),
            content: Box::new(convert_view_messages(*content)),
            position,
        },

        // Plan 422: Popover 携带 on_dismiss 消息 —— MUST be explicit,否则掉进
        // 下方 `_ => Empty` 兜底,弹层在 VM 模式整体消失(menubar 迁移的生命线)。
        AbstractView::Popover {
            anchor,
            content,
            placement,
            open,
            on_dismiss,
        } => {
            use crate::ui::view::PopoverAnchor;
            let anchor = match anchor {
                PopoverAnchor::Widget(w) => {
                    PopoverAnchor::Widget(Box::new(convert_view_messages(*w)))
                }
                PopoverAnchor::Point { x, y } => PopoverAnchor::Point { x, y },
            };
            AbstractView::Popover {
                anchor,
                content: Box::new(convert_view_messages(*content)),
                placement,
                open,
                on_dismiss: on_dismiss.map(|m| IcedMessage::from_dynamic(&m)),
            }
        }

        // PLAN-002 A2 根因修复: window_thumbnail 纯数据变体(无消息回调)此前
        // 掉进 `_ => Empty` 兜底——VM 模式(Vue 壳/桌面 shell 经
        // convert_view_messages 过桥)下 dock hover 缩略整件消失,面板只剩
        // p-1 空壳(8×8 亮点+首开定位漂移,526 KNOWN-DEBT 🟢×2 的真根因;
        // 497 交付时只加了 into_iced 臂,本映射通道漏臂——Grid 319/menubar
        // 422/496 MouseArea 同坑第四例)。
        AbstractView::WindowThumbnail {
            wid,
            fallback_icon,
            style,
        } => AbstractView::WindowThumbnail {
            wid,
            fallback_icon,
            style,
        },

        // PLAN-012 W3：显式臂——A1 fence（缺臂落 Empty 兜底，PLAN-002
        // 同坑第五例防线）。
        AbstractView::WorkspacePreview {
            ws,
            fallback_icon,
            style,
        } => AbstractView::WorkspacePreview {
            ws,
            fallback_icon,
            style,
        },

        // PLAN-760：宿主数据叶透传臂——显式（A1 fence 同坑防线；无消息
        // 回调，输入经渲染臂注册表直发不经 View 消息面）。
        AbstractView::RemoteFrame { url, style } => AbstractView::RemoteFrame { url, style },

        // OS-013 T3: terminal 显式臂——PLAN-009 P1 只接了 at-gen 直渲染
        // (Component → into_iced)与检视占位,VM 动态应用经本转换落
        // `_ => Empty` 兜底,视口整件消失(496 MouseArea 同坑)。select/
        // menu/input 三消息经 from_dynamic 映射;行文本/光标格原样透传
        // (数据已在 convert_terminal 物化)。
        // PLAN-656 T-06: managed content 纯数据透传。
        AbstractView::ManagedScrollContent {
            key,
            logical_w,
            logical_h,
            axes,
        } => AbstractView::ManagedScrollContent {
            key,
            logical_w,
            logical_h,
            axes,
        },

        AbstractView::Terminal {
            key,
            cols,
            rows,
            lines,
            scroll_offset,
            preedit,
            on_select,
            on_menu,
            on_input,
            cursor_row,
            cursor_col,
            history,
            scheme,
            shortcuts,
            style,
        } => AbstractView::Terminal {
            key,
            cols,
            rows,
            lines,
            scroll_offset,
            preedit,
            on_select: on_select.map(|m| IcedMessage::from_dynamic(&m)),
            on_menu: on_menu.map(|m| IcedMessage::from_dynamic(&m)),
            on_input: on_input.map(|m| IcedMessage::from_dynamic(&m)),
            cursor_row,
            cursor_col,
            history,
            scheme,
            shortcuts: shortcuts
                .iter()
                .map(|(k, m)| (k.clone(), IcedMessage::from_dynamic(m)))
                .collect(),
            style,
        },

        // Plan 496 M5: MouseArea 必须显式臂——此前 VM 动态路径走 `_ => Empty`
        // 兜底(484 图表族经 Rust codegen 不经本转换,故未暴露)。桌面图标
        // 双击臂依赖本臂;enter/exit/double_click 三消息递归映射。
        // Plan 498 M0: 增 on_click 映射(chart legend 点击切换显隐)。
        // Plan 499 M2: on_move handler 递归复合(调用产出 DynamicMessage 经
        // from_dynamic 编码为 IcedMessage;逻辑坐标在闭包现场追加)。
        AbstractView::MouseArea {
            content,
            on_enter,
            on_exit,
            on_double_click,
            on_click,
            on_context_menu,
            on_release,
            on_move,
            logical_extent,
            style,
        } => AbstractView::MouseArea {
            content: Box::new(convert_view_messages(*content)),
            on_enter: on_enter.map(|m| IcedMessage::from_dynamic(&m)),
            on_exit: on_exit.map(|m| IcedMessage::from_dynamic(&m)),
            on_double_click: on_double_click.map(|m| IcedMessage::from_dynamic(&m)),
            on_click: on_click.map(|m| IcedMessage::from_dynamic(&m)),
            on_context_menu: on_context_menu.map(|m| IcedMessage::from_dynamic(&m)),
            on_release: on_release.map(|m| IcedMessage::from_dynamic(&m)),
            on_move: on_move.map(|h| h.map(|message| IcedMessage::from_dynamic(&message))),
            logical_extent,
            style,
        },

        // Plan 563: 画布 —— 显式臂(缺臂落 Empty 兜底,496 MouseArea
        // 同坑);pen handler 包装同 on_move。
        AbstractView::Canvas {
            scene,
            logical_extent,
            clear,
            on_pen_start,
            on_pen_move,
            on_pen_end,
            on_hit,
            style,
        } => {
            AbstractView::Canvas {
                scene,
                logical_extent,
                clear,
                on_pen_start: on_pen_start.map(|h| {
                    crate::ui::view::PointerMoveHandler::new(move |x, y| {
                        IcedMessage::from_dynamic(&h.call(x, y))
                    })
                }),
                on_pen_move: on_pen_move.map(|h| {
                    crate::ui::view::PointerMoveHandler::new(move |x, y| {
                        IcedMessage::from_dynamic(&h.call(x, y))
                    })
                }),
                on_pen_end: on_pen_end.map(|h| {
                    crate::ui::view::PointerMoveHandler::new(move |x, y| {
                        IcedMessage::from_dynamic(&h.call(x, y))
                    })
                }),
                // PLAN-661 T-05：onhit 换型包装（ElementHitHandler）。
                on_hit: on_hit.map(|h| {
                    crate::ui::view::ElementHitHandler::new(move |id| {
                        IcedMessage::from_dynamic(&h.call(id))
                    })
                }),
                style,
            }
        }

        // PLAN-641：Tabs 显式臂——on_select 是 Arc 回调，与 PointerMoveHandler
        // 同款 from_dynamic 包装即可跨消息类型转换（此前落 `_ => Empty`，VM
        // live 树中 Tabs 整枝被折空）。
        AbstractView::Tabs {
            labels,
            contents,
            selected,
            position,
            on_select,
            style,
            variant,
        } => AbstractView::Tabs {
            labels,
            contents: contents.into_iter().map(convert_view_messages).collect(),
            selected,
            position,
            on_select: on_select.map(|cb| {
                crate::ui::view::TabsSelectCallback::new(move |idx| {
                    IcedMessage::from_dynamic(&cb.call(idx))
                })
            }),
            style,
            variant,
        },

        // PLAN-082 T-01：Rich 段落显式直通——此前漏臂被下方 `_ => Empty`
        // 兜底摊平，markdown 段落/表格单元格/引用正文/列表项正文（autodown
        // render_inlines 的 Rich 承载）在 VM 动态路径整体不可见（080 期
        // 「into_iced Rich 臂零命中」的真因：Rich 在本函数上游臂就被吞，
        // 永远到不了 into_iced）。RichSpanView 仅 content+style，无消息
        // 载荷需要转换，原样透传即可。
        AbstractView::Rich { spans, style, on_selection, on_link } => AbstractView::Rich {
            spans,
            style,
            on_selection: on_selection.map(|cb| {
                crate::ui::view::RichSelectionCallback::new(move |a, b| {
                    cb.call(a, b).map(|message| IcedMessage::from_dynamic(&message))
                })
            }),
            on_link: on_link.map(|cb| {
                crate::ui::view::RichLinkCallback::new(move |metrics| {
                    IcedMessage::from_dynamic(&cb.call(metrics))
                })
            }),
        },

        // PLAN-029 T-02：Custom（NativeWidgetRegistry Element 通道，View::
        // Custom）显式直通——此前漏臂落 `_ => Empty`（PLAN-082 Rich 同族
        // 坑），doc-surface 等外部原生组件在 VM 动态路径整体不可见（永远
        // 到不了 into_iced）。events 消息经 IcedMessage::from_dynamic 转换
        // （Button onclick 同式）。
        AbstractView::Custom {
            name,
            props,
            events,
            style,
        } => AbstractView::Custom {
            name,
            props,
            events: events
                .into_iter()
                .map(|(k, m)| (k, IcedMessage::from_dynamic(&m)))
                .collect(),
            style,
        },

        // PLAN-126 T-03：虚拟列表占位/构建带标记显式透传——此前落下方
        // `_ => Empty` 兜底，窗口化构建的整段行（含屏外逻辑高度）在
        // DynamicMessage→IcedMessage 转换处被整体吞掉：渲染树里没有行、
        // 内容高退化为视口高，probe 的构建带 rect 也永远等不到
        // （PLAN-082 Rich / PLAN-029 Custom 同族坑，实测定罪）。
        AbstractView::SpacePx { width, height } => AbstractView::SpacePx { width, height },
        AbstractView::VirtualMark {
            key,
            start,
            end,
            child,
        } => AbstractView::VirtualMark {
            key,
            start,
            end,
            child: Box::new(convert_view_messages(*child)),
        },
        AbstractView::SelectionScope { instance_id, child } => AbstractView::SelectionScope {
            instance_id,
            child: Box::new(convert_view_messages(*child)),
        },

        // Select, Slider, Accordion, Sidebar, NavigationRail use
        // callback types (SelectCallback, fn pointers, Arc<...>) that
        // cannot be trivially converted. Map them to Empty as fallback.
        _ => AbstractView::Empty,
    }
}

// ===========================================================================
// Plan 459：per-App 订阅基建
// ===========================================================================
//
// `Subscription::map`/`filter_map` 组合子的闭包被 const 检查强制零尺寸
// （不可捕获 —— 453 时代 `map_to_app` fn 指针的由来），因此打标不能走
// 组合子。这里用两个 iced_futures 的正式扩展点承载按 App 打标：
//
// 1. `AppTickRecipe`（自定义 `Recipe`）：tokio interval 驱动的周期 tick /
//    全局通道轮询，消息直接产成 `DesktopMessage::App`；Recipe 身份含
//    (AppId, 事件名/轮询函数, 间隔)，多 App 订阅去重互不误伤。
// 2. `iced_futures::subscription::filter_map`（自由函数版，闭包可捕获）：
//    per-App 键盘订阅 —— bindings 随闭包按 App 捕获 + 本窗事件过滤。

#[cfg(test)]
mod tests {
    use super::*;

    // ── PLAN-663 C1b: 视口边界重写 ──

    fn col(style: &str, children: Vec<AbstractView<IcedMessage>>) -> AbstractView<IcedMessage> {
        AbstractView::Column {
            children,
            spacing: 0,
            padding: 0,
            style: Style::parse(style).ok(),
            onclick: None,
            on_right_click: None,
        }
    }

    fn classes_of(v: &AbstractView<IcedMessage>) -> &Vec<StyleClass> {
        match v {
            AbstractView::Column { style: Some(s), .. }
            | AbstractView::Container { style: Some(s), .. }
            | AbstractView::Scrollable { style: Some(s), .. } => &s.classes,
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    fn height_of(v: &AbstractView<IcedMessage>) -> SizeValue {
        classes_of(v)
            .iter()
            .find_map(|c| match c {
                StyleClass::Height(sv) => Some(*sv),
                _ => None,
            })
            .expect("no Height class")
    }

    #[test]
    fn p663_boundary_rewrites_screen_child() {
        let mut root = col(
            "w-full h-[720px] overflow-hidden",
            vec![col("w-full h-screen bg-background", vec![])],
        );
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        assert_eq!(height_of(&children[0]), SizeValue::Pixels(720.0));
    }

    #[test]
    fn p663_no_boundary_keeps_screen() {
        let mut root = col("w-full", vec![col("h-screen", vec![])]);
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        assert_eq!(height_of(&children[0]), SizeValue::Screen);
    }

    #[test]
    fn p663_min_height_screen_rewritten() {
        let mut root = col("h-[720px]", vec![col("min-h-screen", vec![])]);
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        let classes = classes_of(&children[0]);
        let mh = classes
            .iter()
            .find_map(|c| match c {
                StyleClass::MinHeight(m) => Some(*m),
                _ => None,
            })
            .expect("no MinHeight");
        assert_eq!(mh, 720.0);
    }

    #[test]
    fn p663_width_axis_independent() {
        // 只有定宽边界：w-screen 重写、h-screen 不动
        let mut root = col("w-[1024px]", vec![col("w-screen h-screen", vec![])]);
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        let classes = classes_of(&children[0]);
        let w = classes
            .iter()
            .find_map(|c| match c {
                StyleClass::Width(sv) => Some(*sv),
                _ => None,
            })
            .expect("no Width");
        assert_eq!(w, SizeValue::Pixels(1024.0));
        assert_eq!(height_of(&children[0]), SizeValue::Screen);
    }

    #[test]
    fn p663_nested_boundary_overrides() {
        let mut root = col(
            "h-[720px]",
            vec![
                col("h-[400px]", vec![col("h-screen", vec![])]),
                col("h-screen", vec![]),
            ],
        );
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        let AbstractView::Column {
            children: inner, ..
        } = &children[0]
        else {
            panic!()
        };
        assert_eq!(
            height_of(&inner[0]),
            SizeValue::Pixels(400.0),
            "嵌套边界换锚"
        );
        assert_eq!(
            height_of(&children[1]),
            SizeValue::Pixels(720.0),
            "外层边界直达子"
        );
    }

    #[test]
    fn p663_spacing_height_is_not_boundary() {
        // spacing 定高（h-44=176px）不建立边界（PLAN-663 px-only 裁定）
        let mut root = col("h-44", vec![col("h-screen", vec![])]);
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        assert_eq!(height_of(&children[0]), SizeValue::Screen);
    }

    #[test]
    fn p663_margin_y_auto_expands_in_definite_column() {
        let mut root = col(
            "w-full h-[600px] bg-background",
            vec![col("h-10", vec![]), col("my-auto w-40", vec![])],
        );
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        assert!(
            matches!(classes_of(&children[0])[0], StyleClass::Height(_)),
            "非 auto 子不动"
        );
        // my-auto 子被包进 h-full justify-center 包裹列
        let AbstractView::Column {
            children: wrap,
            style: Some(ws),
            ..
        } = &children[1]
        else {
            panic!("my-auto 子应被包裹");
        };
        assert_eq!(wrap.len(), 1, "包裹列恰含原子");
        assert!(
            ws.classes
                .iter()
                .any(|c| matches!(c, StyleClass::JustifyCenter)),
            "包裹列须 justify-center"
        );
        assert!(
            ws.classes
                .iter()
                .any(|c| matches!(c, StyleClass::Height(SizeValue::Full))),
            "包裹列须 h-full"
        );
    }

    #[test]
    fn p663_margin_y_auto_skips_indefinite_and_overflow_columns() {
        // 无定高：不展开
        let mut root = col("w-full", vec![col("my-auto", vec![])]);
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        assert!(matches!(
            classes_of(&children[0])[0],
            StyleClass::MarginYAuto
        ));

        // overflow-y-auto 定高列：不展开（滚动语义归 T-12 机制）
        let mut root2 = col("h-[720px] overflow-y-auto", vec![col("my-auto", vec![])]);
        rewrite_viewport_units(&mut root2);
        let AbstractView::Column { children: c2, .. } = &root2 else {
            panic!()
        };
        assert!(matches!(classes_of(&c2[0])[0], StyleClass::MarginYAuto));
    }

    #[test]
    fn p663_chain_through_scrollable_and_container() {
        let mut root = col(
            "h-[720px]",
            vec![AbstractView::Scrollable {
                child: Box::new(AbstractView::Container {
                    child: Box::new(col("h-screen", vec![])),
                    padding: 0,
                    width: None,
                    height: None,
                    center_x: false,
                    center_y: false,
                    style: None,
                    onclick: None,
                    on_right_click: None,
                }),
                width: None,
                height: None,
                style: None,
                auto_scroll: false,
                offset: None,
                on_scroll: None,
                axes: crate::ui::scroll::ScrollAxes::Y,
                scrollbar_policy: crate::ui::scroll::ScrollbarPolicy::Auto,
                controller: None,
                measure_key: None,
            }],
        );
        rewrite_viewport_units(&mut root);
        let AbstractView::Column { children, .. } = &root else {
            panic!()
        };
        let AbstractView::Scrollable { child, .. } = &children[0] else {
            panic!()
        };
        let AbstractView::Container { child, .. } = child.as_ref() else {
            panic!()
        };
        assert_eq!(height_of(child), SizeValue::Pixels(720.0));
    }

    /// PLAN-057：editor_drag 坐标序列解析——正常序列、坏段防御跳过、空串。
    #[test]
    fn plan057_parse_drag_points() {
        assert_eq!(
            parse_drag_points("10,20;30,20;50,20"),
            vec![(10.0, 20.0), (30.0, 20.0), (50.0, 20.0)]
        );
        // 单点序列（仅 MousePressed + Release，无 Dragged 段）。
        assert_eq!(parse_drag_points("5,7"), vec![(5.0, 7.0)]);
        // 坏段（缺 y / 非数字）防御跳过；空串 → 空。
        assert_eq!(
            parse_drag_points("10,20;bad;30,40"),
            vec![(10.0, 20.0), (30.0, 40.0)]
        );
        assert_eq!(parse_drag_points("1,2;oops"), vec![(1.0, 2.0)]);
        assert!(parse_drag_points("").is_empty());
    }

    /// Plan 547 Task 26: ImageSurface uses the dedicated renderer path,
    /// accepts the media URI contract, and builds a clipped element without
    /// invoking the legacy synchronous Image loader.
    #[test]
    fn image_surface_renderer() {
        let view = AbstractView::<()>::ImageSurface {
            src: "/api/__auto/media/opaque/1".into(),
            alt: "preview".into(),
            width: 640,
            height: 480,
            quality: 90,
            fit: "contain".into(),
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            rotation: 0,
            filter: "high".into(),
            on_error: None,
            on_loaded: None,
            on_wheel: None,
            on_pan: None,
            on_double_click: None,
            style: None,
        };
        let _element = view.into_iced();
        assert_eq!(
            crate::ui::iced::image_surface::ImageSurfaceFit::parse("fit-width"),
            crate::ui::iced::image_surface::ImageSurfaceFit::Width
        );
    }

    #[test]
    fn native_media_uri_resolves_registry_before_http_fallback() {
        let registry = auto_media_core::image_pipeline::global_media_registry();
        let ticket = registry.queue(
            auto_media_core::image_pipeline::MediaAssetKey {
                source_fingerprint: "renderer-fixture".into(),
                orientation: Default::default(),
                rendition: auto_media_core::image_pipeline::RenditionSpec::original(),
                revision: 1,
            },
            auto_media_core::image_pipeline::MediaMetadata::default(),
        );
        let uri = format!("/api/__auto/media/{}/{}", ticket.id, ticket.revision);
        assert!(
            load_image_bytes(&uri).is_none(),
            "pending ticket should not fall back to a file"
        );
        registry
            .transition(
                ticket.id,
                auto_media_core::image_pipeline::MediaAssetState::Reading,
            )
            .unwrap();
        registry
            .transition(
                ticket.id,
                auto_media_core::image_pipeline::MediaAssetState::Decoding,
            )
            .unwrap();
        registry
            .transition(
                ticket.id,
                auto_media_core::image_pipeline::MediaAssetState::Transforming,
            )
            .unwrap();
        registry
            .publish_ready(
                ticket.id,
                ticket.revision,
                std::sync::Arc::<[u8]>::from([0, 255, 2]),
            )
            .unwrap();
        assert_eq!(load_image_bytes(&uri), Some(vec![0, 255, 2]));
        assert!(
            load_image_bytes("relative/path.png").is_none(),
            "ordinary file fallback remains available"
        );
    }

    #[test]
    fn plan606_load_image_bytes_data_urls() {
        // SVG data URL (utf8 / plain)
        let svg_url = "data:image/svg+xml;utf8,<svg viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>";
        let svg_bytes = load_image_bytes(svg_url).expect("SVG data URL should decode");
        let svg_text = String::from_utf8(svg_bytes).expect("Valid utf8");
        assert!(svg_text.contains("<svg") && svg_text.contains("circle"));

        // Base64 data URL (1x1 PNG)
        let png_b64 = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let png_bytes = load_image_bytes(png_b64).expect("PNG base64 data URL should decode");
        assert_eq!(&png_bytes[0..4], &[0x89, b'P', b'N', b'G']);

        // Malformed data URL without comma
        assert!(load_image_bytes("data:no-comma").is_none());
    }

    /// PLAN-530 步骤5 回归（B 内存崩塌主源）：lucide_svg 同名 icon 必须命中
    /// 去重缓存（同一 &'static str），不得每次调用 Box::leak 一份新 16×16
    /// 文档——每帧每图标 ~350B 的无界泄漏随重建频率线性增长（homepage 实测
    /// ~67MB/min 的主分量）。指针同一性 = 缓存命中的可观测契约。
    #[test]
    fn p530_lucide_svg_same_name_returns_same_static() {
        let a = lucide_svg("bell").expect("bell 已登记");
        let b = lucide_svg("bell").expect("bell 已登记");
        assert!(
            std::ptr::eq(a, b),
            "同名 icon 返回了不同的 'static 串——缓存未命中，正在泄漏"
        );
        let c = lucide_svg("copy").expect("copy 已登记");
        assert!(!std::ptr::eq(a, c), "不同 icon 不应串缓存");
    }

    /// PLAN-530 步骤5 回归：placeholder 'static 化必须按文本去重——text_editor
    /// placeholder 契约要求 &'static str，旧实现每次重建 Box::leak 一份新串。
    #[test]
    fn p530_leaked_placeholder_dedupes_same_text() {
        let a = leaked_placeholder("Search widgets...");
        let b = leaked_placeholder("Search widgets...");
        assert!(
            std::ptr::eq(a, b),
            "同文本 placeholder 返回了不同的 'static 串——正在泄漏"
        );
        assert_eq!(a, "Search widgets...");
    }

    /// PLAN-530 步骤3 回归（W10/W11 双份叠印根因）：Column 叠层分区只认
    /// absolute 脱流子；z-index-only 子必须留在流内。472 时代的"前缀
    /// overlay"路径把 0..=elev_idx 整段重渲染进叠层 → 非提升子被 base +
    /// overlay 双渲染（widgets-gallery 首页 <768 整页 ×2 叠印实测 73/75
    /// widget id 布局两次），且 base 压 compact 把正文顶进 header 之下。
    #[test]
    fn p530_column_layer_partition_zindex_stays_in_flow() {
        use crate::ui::style::Style;
        let styled = |classes: &'static str| AbstractView::<IcedMessage>::Container {
            child: Box::new(AbstractView::Empty),
            padding: 0,
            width: None,
            height: None,
            center_x: false,
            center_y: false,
            style: Style::parse(classes).ok(),
            onclick: None,
            on_right_click: None,
        };
        // widgets-gallery app.at 骨架同构：header(sticky z-40) / 正文 /
        // 移动底栏(fixed z-40) / 帮助浮层(absolute z-50)。
        let children = vec![
            styled("sticky z-40"),
            styled(""),
            styled("fixed z-40"),
            styled("absolute z-50"),
        ];
        let (flow, floating) = super::column_layer_partition(&children);
        assert_eq!(floating, vec![3], "仅 absolute 子脱流入叠层");
        assert_eq!(
            flow,
            vec![0, 1, 2],
            "z-index-only 子保持流内（每子恰渲染一次）"
        );
    }

    /// PLAN-022 T-03 空层判定加固:声明背景色的空容器(分隔条 = bg div
    /// + mouse-area 子件;codegen 缺臂时代内层落空 col)不再判空入栈
    /// 跳过——bg 即可见 chrome。纯透明空层(backdrop 族)语义不变。
    #[test]
    fn plan022_empty_layer_with_background_stays_in_stack() {
        use crate::ui::style::Style;
        let empty_col = |classes: &'static str| AbstractView::<IcedMessage>::Column {
            children: vec![],
            spacing: 0,
            padding: 0,
            style: Style::parse(classes).ok(),
            onclick: None,
            on_right_click: None,
        };
        // 分隔条内层形态:bg 薄条 + Fill 空子(空 col)。
        let divider_inner = AbstractView::<IcedMessage>::Column {
            children: vec![empty_col("w-full h-full")],
            spacing: 0,
            padding: 0,
            style: Style::parse("absolute z-20 w-[8px] h-[410px] bg-[#8899aa]").ok(),
            onclick: None,
            on_right_click: None,
        };
        assert!(
            !super::is_empty_stack_layer(&divider_inner),
            "带 bg 的空容器不得判空(分隔条 chrome 消失回归)"
        );
        // 无 bg 的纯空 col(旧 backdrop 形态):保持判空。
        assert!(super::is_empty_stack_layer(&empty_col("w-full h-full")));
    }

    /// PLAN-526 T6：boot 对齐匹配核——双向后缀命中（相对源路径 vs 绝对
    /// 注册表 entry）+ 无关路径不命中。
    #[test]
    #[test]
    fn plan527_t6_variant_button_status_applied() {
        use crate::ui::style::{Style, Variant};
        let s = Style::parse(
            "bg-surface hover:bg-primary/20 focus:bg-blue-500 active:bg-muted disabled:opacity-50",
        )
        .unwrap();
        let base = build_button_style(&crate::ui::style_iced_adapter::IcedStyle::from_style(&s));
        // hover:变体色覆盖 base(既有先例)
        let hover = build_button_style(
            &crate::ui::style_iced_adapter::IcedStyle::merged_with_variant(&s, Variant::Hover),
        );
        assert!(hover.background.is_some());
        // focus/active/disabled:同构合并,各自底色生效
        let focus = build_button_style(
            &crate::ui::style_iced_adapter::IcedStyle::merged_with_variant(&s, Variant::Focus),
        );
        let active = build_button_style(
            &crate::ui::style_iced_adapter::IcedStyle::merged_with_variant(&s, Variant::Active),
        );
        let disabled = build_button_style(
            &crate::ui::style_iced_adapter::IcedStyle::merged_with_variant(&s, Variant::Disabled),
        );
        let bg_of = |st: &iced::widget::button::Style| {
            st.background.map(|b| match b {
                iced::Background::Color(c) => (c.r, c.g, c.b),
                _ => (-1.0, -1.0, -1.0),
            })
        };
        let (fb, ab, db) = (bg_of(&focus), bg_of(&active), bg_of(&disabled));
        assert!(
            fb.is_some() && fb != bg_of(&base),
            "focus:bg-blue-500 生效(合并面)"
        );
        assert!(ab.is_some() && ab != bg_of(&base), "active:bg-muted 生效");
        // disabled:opacity-50 不改底色但改透明度——锁定 opacity 生效
        if let Some(iced::Background::Color(c)) = disabled.background {
            assert!(c.a < 1.0, "disabled:opacity-50 半透明生效,got a={}", c.a);
        } else {
            panic!("disabled 状态应有底色");
        }
    }

    /// Plan 043 T1: Scrollable offset 绑定写入的消费测——build_scrollable
    /// 首次见 (id, offset) 入队，排空取走；同值重建不重复入队（去抖）。
    /// build_scrollable 本体无法在 headless 下断言滚动效果，这里锁
    /// pending 队列的登记/排空/去抖语义（发射面 = update_inner 尾部
    /// 排空 → operation::scroll_to）。
    #[test]
    fn p043_scrollable_offset_pending_registry() {
        use super::{build_scrollable, drain_pending_scroll_offsets};

        let id = format!("p043_test_scroll_{}", std::process::id());
        // 清残留（同进程其它用例可能用过同 id）
        {
            let mut reg = super::pending_scroll_offsets().lock().unwrap();
            reg.remove(&id);
        }
        let child: iced::Element<'static, IcedMessage> = iced::widget::text("body").into();
        let _el = build_scrollable(
            child,
            None,
            None,
            None,
            Some(id.clone()),
            Some((0.0, 100.0)),
            None,
            crate::ui::scroll::ScrollAxes::Y,
            crate::ui::scroll::ScrollbarPolicy::Auto,
            None,
            None,
        );
        let drained = drain_pending_scroll_offsets();
        assert!(
            drained
                .iter()
                .any(|(i, (x, y))| i == &id && *x == 0.0 && *y == 100.0),
            "first build must enqueue: got {:?}",
            drained
        );
        // 同值重建 → 不再入队
        let child: iced::Element<'static, IcedMessage> = iced::widget::text("body").into();
        let _el = build_scrollable(
            child,
            None,
            None,
            None,
            Some(id.clone()),
            Some((0.0, 100.0)),
            None,
            crate::ui::scroll::ScrollAxes::Y,
            crate::ui::scroll::ScrollbarPolicy::Auto,
            None,
            None,
        );
        let drained = drain_pending_scroll_offsets();
        assert!(
            !drained.iter().any(|(i, _)| i == &id),
            "same-offset rebuild must not re-enqueue: got {:?}",
            drained
        );
        // 值变化（>0.5px）→ 再入队
        let child: iced::Element<'static, IcedMessage> = iced::widget::text("body").into();
        let _el = build_scrollable(
            child,
            None,
            None,
            None,
            Some(id.clone()),
            Some((0.0, 250.0)),
            None,
            crate::ui::scroll::ScrollAxes::Y,
            crate::ui::scroll::ScrollbarPolicy::Auto,
            None,
            None,
        );
        let drained = drain_pending_scroll_offsets();
        assert!(
            drained.iter().any(|(i, (_, y))| i == &id && *y == 250.0),
            "changed offset must re-enqueue"
        );
        // 微抖（≤0.5px）→ 不入队
        let child: iced::Element<'static, IcedMessage> = iced::widget::text("body").into();
        let _el = build_scrollable(
            child,
            None,
            None,
            None,
            Some(id.clone()),
            Some((0.0, 250.3)),
            None,
            crate::ui::scroll::ScrollAxes::Y,
            crate::ui::scroll::ScrollbarPolicy::Auto,
            None,
            None,
        );
        let drained = drain_pending_scroll_offsets();
        assert!(
            !drained.iter().any(|(i, _)| i == &id),
            "sub-epsilon jitter must not re-enqueue"
        );
    }

    /// PLAN-057 T8：musk 图标桥全量锁定——icons.web.at 的 use.web component
    /// 名单（lucide-vue-next 44 项）经 pascal_to_kebab_icon 规则（大写断词、
    /// 数字前补划线）必须全部命中 lucide_svg 字形表。054 R2 已扩容到位，
    /// 本测锁死"新增图标必同步字形表"的回归面（未命中→VM 实机 [Image]
    /// 空图标/ext-stub 警告）。
    #[test]
    fn p057_musk_icon_bridge_full_coverage() {
        let musk_icons: &[(&str, &str)] = &[
            ("ArrowDown", "arrow-down"),
            ("ArrowUp", "arrow-up"),
            ("BookOpen", "book-open"),
            ("Check", "check"),
            ("ChevronDown", "chevron-down"),
            ("ChevronRight", "chevron-right"),
            ("ChevronUp", "chevron-up"),
            ("Clock", "clock"),
            ("Copy", "copy"),
            ("CopyCheck", "copy-check"),
            ("Download", "download"),
            ("ExternalLink", "external-link"),
            ("Eye", "eye"),
            ("File", "file"),
            ("FileIcon", "file-icon"),
            ("FileText", "file-text"),
            ("Folder", "folder"),
            ("FolderInput", "folder-input"),
            ("FolderOpen", "folder-open"),
            ("FolderPlus", "folder-plus"),
            ("HelpCircle", "help-circle"),
            ("Inbox", "inbox"),
            ("Info", "info"),
            ("ListTodo", "list-todo"),
            ("Loader2", "loader-2"),
            ("MessageSquare", "message-square"),
            ("Monitor", "monitor"),
            ("Moon", "moon"),
            ("Orbit", "orbit"),
            ("PanelLeft", "panel-left"),
            ("Pencil", "pencil"),
            ("Plus", "plus"),
            ("Scroll", "scroll"),
            ("Search", "search"),
            ("Send", "send"),
            ("Settings", "settings"),
            ("Square", "square"),
            ("Sun", "sun"),
            ("Terminal", "terminal"),
            ("Trash2", "trash-2"),
            ("Unlink", "unlink"),
            ("UploadCloud", "upload-cloud"),
            ("Wrench", "wrench"),
            ("X", "x"),
        ];
        let mut missing = Vec::new();
        for (pascal, kebab) in musk_icons {
            if lucide_svg(kebab).is_none() {
                missing.push(format!("{pascal}→{kebab}"));
            }
        }
        assert!(
            missing.is_empty(),
            "musk 图标桥字形缺失（lucide_svg 表补齐后重跑）：{:?}",
            missing
        );
    }

    /// Plan 504：pac `window: "fit"` env 解析（大小写不敏感；"WxH" / 缺席 → false）。
    #[test]
    fn startup_window_fit_parses_env() {
        std::env::set_var("AUTO_VM_WINDOW", "fit");
        assert!(startup_window_fit());
        std::env::set_var("AUTO_VM_WINDOW", "FIT");
        assert!(startup_window_fit());
        std::env::set_var("AUTO_VM_WINDOW", "800x600");
        assert!(!startup_window_fit());
        std::env::remove_var("AUTO_VM_WINDOW");
        assert!(!startup_window_fit());
    }

    /// Plan 504：`__fit_measured` 回执 desktop 臂——虚拟窗矩形收缩到
    /// 内容 + chrome（TITLEBAR_H + 2·BORDER），fit_pending 清除、
    /// window_size 写内容尺寸、在飞标记复位。
    #[test]
    /// PLAN-002 A1 教训第五例 fence（PLAN-012 W3）：convert_view_messages
    /// 必须保留 WorkspacePreview——VM 轨切换器分区卡整桌面预览不被 Empty
    /// 通配符吞掉。
    #[test]
    fn test_convert_view_messages_preserves_workspace_preview() {
        let view: AbstractView<DynamicMessage> = AbstractView::WorkspacePreview {
            ws: "0".to_string(),
            fallback_icon: "app-window".to_string(),
            style: crate::ui::style::Style::parse("w-44 h-16 rounded").ok(),
        };

        let converted = convert_view_messages(view);

        match converted {
            AbstractView::WorkspacePreview { ws, fallback_icon, style } => {
                assert_eq!(ws, "0");
                assert_eq!(fallback_icon, "app-window");
                assert!(style.is_some(), "style must survive the bridge");
            }
            _ => panic!(
                "convert_view_messages dropped the WorkspacePreview (hit the _ => Empty wildcard) — 切换器整桌面预览在 VM 轨消失"
            ),
        }
    }

    /// PLAN-002 B：布局件右键穿透消息桥（D-GAP 第四例教训的护栏——新增
    /// View 字段必须在 convert_view_messages 显式接；漏接即静默丢臂）。
    #[test]
    fn test_convert_view_messages_preserves_layout_right_click() {
        let view: AbstractView<DynamicMessage> = AbstractView::Column {
            children: vec![],
            spacing: 0,
            padding: 0,
            style: crate::ui::style::Style::parse("p-2 hover:bg-primary/10").ok(),
            onclick: None,
            on_right_click: Some(DynamicMessage::Typed {
                widget_name: "Desktop".to_string(),
                event_name: "BlankMenu".to_string(),
                args: vec![],
            }),
        };

        let converted = convert_view_messages(view);

        match converted {
            AbstractView::Column {
                on_right_click,
                style,
                ..
            } => {
                assert!(
                    on_right_click.is_some(),
                    "on_right_click must survive the bridge"
                );
                assert!(style.is_some(), "style must survive the bridge");
            }
            _ => panic!("convert_view_messages dropped the Column (hit the _ => Empty wildcard)"),
        }
    }

    /// PLAN-002 B：hover 标志门控——只有声明 `hover:` 变体类的样式才构造
    /// 标志（无声明走零开销原路径）。
    #[test]
    fn test_layout_hover_flag_only_with_hover_variant() {
        let plain = crate::ui::style::Style::parse("w-full p-2 bg-card").ok();
        assert!(
            layout_hover_flag(plain.as_ref()).is_none(),
            "无 hover: 类不应构造标志"
        );

        let hovered = crate::ui::style::Style::parse("w-full p-2 bg-card hover:bg-primary/10").ok();
        assert!(
            layout_hover_flag(hovered.as_ref()).is_some(),
            "hover: 类应构造标志"
        );
        assert!(layout_hover_flag(None).is_none());
    }

    /// PLAN-002 B：样式闭包按标志在 base/hover 两套样式间二选一（hover 类
    /// 经 merged_with_variant 覆盖 base——背景色是 pilot 的主消费面）。
    #[test]
    fn test_layout_style_fn_selects_hover_on_flag() {
        let base_is = IcedStyle::from_style(
            &crate::ui::style::Style::parse("w-full bg-transparent").unwrap(),
        );
        let hover_is = IcedStyle::merged_with_variant(
            &crate::ui::style::Style::parse("w-full bg-transparent hover:bg-primary/10").unwrap(),
            crate::ui::style::Variant::Hover,
        );
        let base_cs = build_container_style(&base_is);
        let hover_cs = build_container_style(&hover_is);
        assert_ne!(
            base_cs.background, hover_cs.background,
            "hover 类应改变背景"
        );

        let flag = crate::ui::iced::hover_area::HoverFlag::default();
        let style_fn = layout_style_fn(base_cs, Some(hover_cs), Some(flag.clone()));
        let theme = iced::Theme::Light;
        assert_eq!(style_fn(&theme), base_cs, "标志未置位 = base");

        flag.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(style_fn(&theme), hover_cs, "标志置位 = hover 合并样式");

        // 无 hover 声明时闭包恒等 base（零行为变化）。
        let plain_fn = layout_style_fn(base_cs, None, None);
        assert_eq!(plain_fn(&theme), base_cs);
    }

    // PLAN-002 N5：vwin 客户区根节点默认底角圆角（round_bottom_root_default）。
    #[test]
    fn test_round_bottom_root_default_pushes_only_when_radius_absent() {
        use crate::ui::style::Style;
        use crate::ui::style::{RoundedSize, StyleClass};
        use crate::ui::view::View;
        // 无 radius 类的 col 根 → 推 rounded-b-2xl(底角 16px 与窗框
        // 对齐;顶部保持方角——2026-09-20 复测裁定,用户明确不要顶角)。
        let mut bare = View::Column {
            children: vec![],
            spacing: 0,
            padding: 0,
            style: Style::parse("h-full bg-background").ok(),
            onclick: None::<()>,
            on_right_click: None,
        };
        round_bottom_root_default(&mut bare);
        let View::Column { style: Some(s), .. } = &bare else {
            panic!("col root must keep its style");
        };
        assert!(
            s.classes
                .contains(&StyleClass::RoundedB(Some(RoundedSize::Xxl))),
            "无 radius 声明的根应获得默认底角"
        );
        assert!(
            !s.classes
                .contains(&StyleClass::RoundedT(Some(RoundedSize::Xxl))),
            "顶部保持方角(PLAN-024 复测裁定)"
        );
        // 应用作者已声明 radius（任意角）→ 不干预。
        let mut authored = View::Column {
            children: vec![],
            spacing: 0,
            padding: 0,
            style: Style::parse("rounded-xl bg-background").ok(),
            onclick: None::<()>,
            on_right_click: None,
        };
        round_bottom_root_default(&mut authored);
        let View::Column { style: Some(s), .. } = &authored else {
            panic!("col root must keep its style");
        };
        assert!(
            !s.classes
                .contains(&StyleClass::RoundedB(Some(RoundedSize::Xxl))),
            "显式 radius 声明优先，不追加默认"
        );
        // 根无 style（透明）与 非 style 化根（text）都不动。
        let mut transparent = View::Column {
            children: vec![],
            spacing: 0,
            padding: 0,
            style: None,
            onclick: None::<()>,
            on_right_click: None,
        };
        round_bottom_root_default(&mut transparent);
        let View::Column { style, .. } = &transparent else {
            panic!("variant unchanged");
        };
        assert!(style.is_none(), "透明根不处理");
    }

}

// ═══ Plan 057 续(行内编辑)单元测试:Content 纯数据结构,无需窗口 ════
#[cfg(test)]
mod line_edit_tests {
    use super::*;
    // PLAN-018：layout 族修编——UiCode/UiStmt 自 dialect 域模型显式导入
    //（841 迁移后测试门未重编，导入漂移在此补齐）。
    use auto_ui_dialect::{UiCode, UiStmt};

    /// 每个测试独立的 key(避免 TEXTAREA_CONTENTS 全局残留)。
    fn setup(key: &str, text: &str) {
        TEXTAREA_CONTENTS.lock().unwrap().insert(
            key.to_string(),
            Box::leak(Box::new(text_editor::Content::with_text(text))),
        );
        TEXTAREA_GHOSTS
            .lock()
            .unwrap()
            .insert(key.to_string(), String::new());
    }

    fn content_text(key: &str) -> String {
        TEXTAREA_CONTENTS
            .lock()
            .unwrap()
            .get(key)
            .map(|c| c.text())
            .unwrap_or_default()
    }

    fn set_cursor(key: &str, text: &str, off: usize) {
        let mut map = TEXTAREA_CONTENTS.lock().unwrap();
        if let Some(c) = map.get_mut(key) {
            le_move_to_offset(c, text, off);
        }
    }

    fn dummy_on_change() -> IcedMessage {
        IcedMessage {
            widget: "W".into(),
            event: "E".into(),
            input_value: None,
        }
    }

    #[test]
    fn test_cursor_offset_roundtrip() {
        let key = "ut_rt";
        setup(key, "echo hi");
        set_cursor(key, "echo hi", 5);
        let off = {
            let map = TEXTAREA_CONTENTS.lock().unwrap();
            le_cursor_offset(map.get(key).unwrap())
        };
        assert_eq!(off, 5);
    }

    #[test]
    fn test_cursor_offset_multibyte() {
        // 中文字节偏移(3 字节/字符):"你好" 光标在两字之间 = 3
        let key = "ut_cjk";
        setup(key, "你好");
        set_cursor(key, "你好", 3);
        let off = {
            let map = TEXTAREA_CONTENTS.lock().unwrap();
            le_cursor_offset(map.get(key).unwrap())
        };
        assert_eq!(off, 3);
    }

    #[test]
    fn test_kill_to_end() {
        let key = "ut_ke";
        setup(key, "echo hi");
        set_cursor(key, "echo hi", 4); // echo| hi
        let killed = le_kill_motion(key, text_editor::Motion::End);
        assert_eq!(killed.as_deref(), Some(" hi"));
        assert_eq!(content_text(key), "echo");
    }

    #[test]
    fn test_kill_to_home() {
        let key = "ut_kh";
        setup(key, "echo hi");
        set_cursor(key, "echo hi", 4); // |echo hi 前缀删除
        let killed = le_kill_motion(key, text_editor::Motion::Home);
        assert_eq!(killed.as_deref(), Some("echo"));
        assert_eq!(content_text(key), " hi");
    }

    #[test]
    fn test_kill_word_right() {
        let key = "ut_kw";
        setup(key, "echo hi world");
        set_cursor(key, "echo hi world", 4); // echo| hi world
        let killed = le_kill_motion(key, text_editor::Motion::WordRight);
        assert_eq!(killed.as_deref(), Some(" hi"));
        assert_eq!(content_text(key), "echo world");
    }

    #[test]
    fn test_kill_empty_selection_noop() {
        let key = "ut_kn";
        setup(key, "abc");
        set_cursor(key, "abc", 3); // 光标在行尾,kill-to-end 选区为空
        let killed = le_kill_motion(key, text_editor::Motion::End);
        assert_eq!(killed, None);
        assert_eq!(content_text(key), "abc");
    }

    #[test]
    fn test_transpose_mid() {
        let key = "ut_tm";
        setup(key, "ab");
        set_cursor(key, "ab", 1); // 光标在 a b 之间 → 交换 → ba
        le_execute(key, LineEditOp::TransposeChars, &dummy_on_change());
        assert_eq!(content_text(key), "ba");
    }

    #[test]
    fn test_transpose_at_end() {
        let key = "ut_te";
        setup(key, "ab");
        set_cursor(key, "ab", 2); // 行尾 → 交换最后两个 → ba
        le_execute(key, LineEditOp::TransposeChars, &dummy_on_change());
        assert_eq!(content_text(key), "ba");
    }

    #[test]
    fn test_transpose_short_noop() {
        let key = "ut_ts";
        setup(key, "a");
        le_execute(key, LineEditOp::TransposeChars, &dummy_on_change());
        assert_eq!(content_text(key), "a");
    }

    #[test]
    fn test_yank_after_kill() {
        let key = "ut_yk";
        setup(key, "hello world");
        set_cursor(key, "hello world", 5); // hello| world
        le_execute(
            key,
            LineEditOp::Kill(text_editor::Motion::End),
            &dummy_on_change(),
        );
        assert_eq!(content_text(key), "hello");
        le_execute(key, LineEditOp::Yank, &dummy_on_change());
        assert_eq!(content_text(key), "hello world");
    }

    #[test]
    fn test_kill_ring_merge_consecutive() {
        le_push_kill("ab".into());
        le_push_kill("ab".into()); // 相同内容合并
        let len = TEXTAREA_KILL_RING.lock().unwrap().len();
        assert!(len >= 1);
    }

    #[test]
    fn test_delete_forward() {
        let key = "ut_df";
        setup(key, "abc");
        set_cursor(key, "abc", 0);
        le_execute(key, LineEditOp::DeleteForward, &dummy_on_change());
        assert_eq!(content_text(key), "bc");
    }

    #[test]
    fn test_echo_cursor_preserved_on_rebuild() {
        let key = "ut_echo";
        setup(key, "ab");
        set_cursor(key, "ab", 1); // 光标在 a|b
        TEXTAREA_ECHO_KEYS.lock().unwrap().insert(key.to_string());
        // echo 重建:新 value "aZb"(行中插入 Z 的等价外部重算),光标应保持 1→2?
        // 语义:保持偏移(编辑点)。这里 value 变 "aZ" 光标钳 value 区。
        get_textarea_content_rich(key, "aZ", "");
        let off = {
            let map = TEXTAREA_CONTENTS.lock().unwrap();
            le_cursor_offset(map.get(key).unwrap())
        };
        // 重建后光标保持字节偏移 1(echo 语义:编辑点)
        assert_eq!(off, 1);
        assert_eq!(content_text(key), "aZ");
    }

    #[test]
    fn test_external_change_cursor_to_value_end() {
        let key = "ut_ext";
        setup(key, "ab");
        set_cursor(key, "ab", 0);
        // 不置 echo(外部变更):光标钉 value 末尾
        get_textarea_content_rich(key, "abcd", "");
        let off = {
            let map = TEXTAREA_CONTENTS.lock().unwrap();
            le_cursor_offset(map.get(key).unwrap())
        };
        assert_eq!(off, 4);
    }

    #[test]
    fn test_keymap_tables_sanity() {
        let em = line_edit_keymap("emacs");
        for k in [
            "ctrl.a", "ctrl.b", "ctrl.e", "ctrl.f", "ctrl.k", "ctrl.u", "ctrl.y", "ctrl.t",
            "alt.b", "alt.f", "alt.d", "ctrl.w",
        ] {
            assert!(em.contains_key(k), "emacs 缺 {}", k);
        }
        let vi = line_edit_keymap("vi-normal");
        for k in ["h", "l", "0", "$", "w", "b", "e", "x", "i", "a", "A", "d"] {
            assert!(vi.contains_key(k), "vi-normal 缺 {}", k);
        }
        let vii = line_edit_keymap("vi-insert");
        assert!(vii.contains_key("escape"));
        assert!(vii.contains_key("ctrl.k"));
    }

    // ---- Plan 483: VM 双 input 双焦点/键盘双投递(上游 auto-musk 011) ----
    // 042-two-inputs-child / musk 登录页同构:条件渲染子 widget 内两个
    // input(不同 placeholder、各自 on_change)。走 VM 主路径
    // render_dynamic_view(非泛型 IntoIcedElement 路径)构建 Element。

    /// 双 input 列(VM 主路径同构输入)。on_change 挂 IcedMessage,
    /// widget/event 对齐 042 example 的 LoginChild/UserChanged|PassChanged。
    fn p483_two_input_view() -> AbstractView<IcedMessage> {
        let user = AbstractView::Input {
            placeholder: "Enter username".to_string(),
            accessibility: None,
            value: String::new(),
            on_change: Some(IcedMessage {
                widget: "LoginChild".to_string(),
                event: "UserChanged".to_string(),
                input_value: None,
            }),
            on_text: None,
            on_submit: None,
            navigation: Vec::new(),
            width: None,
            password: false,
            style: None,
            disabled: false,
        };
        let pass = AbstractView::Input {
            placeholder: "Enter password".to_string(),
            accessibility: None,
            value: String::new(),
            on_change: Some(IcedMessage {
                widget: "LoginChild".to_string(),
                event: "PassChanged".to_string(),
                input_value: None,
            }),
            on_text: None,
            on_submit: None,
            navigation: Vec::new(),
            width: None,
            password: true,
            style: None,
            disabled: false,
        };
        AbstractView::Column {
            children: vec![user, pass],
            spacing: 8,
            padding: 8,
            style: None,
            onclick: None,
            on_right_click: None,
        }
    }

    /// derive_input_id 契约:主键唯一性 + 跨调用稳定性 + 三元组兜底。
    #[test]
    fn p483_derive_input_id_unique_and_stable() {
        let a = derive_input_id(
            Some(("LoginChild", "UserChanged")),
            "Enter username",
            None,
            false,
        );
        let b = derive_input_id(
            Some(("LoginChild", "PassChanged")),
            "Enter password",
            None,
            true,
        );
        assert_ne!(
            format!("{a:?}"),
            format!("{b:?}"),
            "widget+event 主键必须互异"
        );
        // 同参数重复派生稳定(跨重建不变)。
        let a2 = derive_input_id(
            Some(("LoginChild", "UserChanged")),
            "Enter username",
            None,
            false,
        );
        assert_eq!(format!("{a:?}"), format!("{a2:?}"));
        // 主键互异优先于同参:两框同 placeholder/width/password 也不撞。
        let c = derive_input_id(Some(("X", "A")), "same", None, false);
        let d = derive_input_id(Some(("X", "B")), "same", None, false);
        assert_ne!(format!("{c:?}"), format!("{d:?}"));
        // 无主键兜底:三元组(泛型路径行为持平)。
        let e = derive_input_id(None, "ph", Some(120), true);
        assert!(format!("{e:?}").contains("auto_input_ph_120_true"));
    }

    /// keyboard_event_message 的形状;status 由调用方传 Ignored)。
    fn p491_tab_event(shift: bool) -> iced::Event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
            modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: if shift {
                iced::keyboard::Modifiers::SHIFT
            } else {
                iced::keyboard::Modifiers::default()
            },
            repeat: false,
            text: None,
        })
    }

    #[test]
    fn p122_named_space_keeps_the_authored_shortcut_modifiers() {
        use iced::keyboard::{key, Event, Key, Modifiers};

        let key = Key::Named(key::Named::Space);
        let physical_key = key::Physical::Unidentified(key::NativeCode::Unidentified);
        let bindings = [
            (" ".to_owned(), "Space".to_owned()),
            ("Ctrl+ ".to_owned(), "Open".to_owned()),
            ("Ctrl+Alt+ ".to_owned(), "Alternate".to_owned()),
        ].into_iter().collect();
        for (modifiers, expected) in [
            (Modifiers::empty(), "Space"),
            (Modifiers::CTRL, "Open"),
            (Modifiers::CTRL | Modifiers::ALT, "Alternate"),
        ] {
            let event = iced::Event::Keyboard(Event::KeyPressed {
                key: key.clone(), modified_key: key.clone(), physical_key,
                location: iced::keyboard::Location::Standard, modifiers, repeat: false, text: None,
            });
            let message = keyboard_event_message(event, iced::event::Status::Ignored, &bindings, true).unwrap();
            assert_eq!(message.event, expected);
        }
    }

    /// T4 控制组(修复前后都须绿):聚焦中的 prompt 编辑器 Tab 补全
    /// (onkeydown.tab)是 Captured 事件——根本到不了未捕获 fallback,
    /// Tab/Shift+Tab 遍历臂与 prompt 编辑器捕获路径零交集。
    #[test]
    fn p491_prompt_tab_captured_not_fallback() {
        for shift in [false, true] {
            let msg = keyboard_event_message(
                p491_tab_event(shift),
                iced::event::Status::Captured,
                &std::collections::HashMap::new(),
                true,
            );
            assert!(
                msg.is_none(),
                "Captured Tab(shift={shift}) must not reach the uncaptured fallback; got {msg:?}"
            );
        }
    }
}

/// autodown doc editor 本文字色（暗/亮两档基础灰阶；主题变量接线登记余量）。
fn ade_fg_dark() -> crate::ui::code_editor::theme::Rgba {
    crate::ui::code_editor::theme::Rgba {
        r: 0.92,
        g: 0.93,
        b: 0.95,
        a: 1.0,
    }
}
fn ade_fg_light() -> crate::ui::code_editor::theme::Rgba {
    crate::ui::code_editor::theme::Rgba {
        r: 0.12,
        g: 0.13,
        b: 0.15,
        a: 1.0,
    }
}

// ── PLAN-080 UAT F-UAT-1：CJK 用户气泡 pct-hug 布局 ─────────────────────
// 真机实证（2026-09-21 musk UAT）：中文消息气泡空文本。定罪链：headless
// 同构泡测宽 CJK/latin 均正确（112 vs 86px，本模块 GEOM 回归钉）→ 测宽
// 层无罪；真机缺陷在 v-html 降级链（VM length=字符数/sub=字节切片语义
// 不一致 × musk render_mentions 逐字符扫描），修于 musk 22960ca。
// 本模块保留两笔资产：①pct-hug 路径 CJK/latin 测宽对等回归钉；②bisect
// 文档化测试——历史上 MaxWidthPct 子树内的 text 节点对 iced_selector/Find
// 操作不可见（operate 递归一层过深）；76b0340c（2026-11-02）修复
// `MaxWidthPct::operate` 转发自身布局节点后 text 候选已可见（MCP 快照
// 被包节点文本上报缺口闭合，§10-11 capped 盒伪影家族历史态）。
#[cfg(test)]
mod plan080_uat_cjk_bubble_tests {
    use super::*;

    /// musk user_message.at 气泡同构：外层行（max-w-[70%] self-end）>
    /// 泡 col（px-14/py-10 圆角）> 文本。
    fn bubble_view(text: &str) -> AbstractView<IcedMessage> {
        AbstractView::Column {
            children: vec![AbstractView::Column {
                children: vec![AbstractView::Text {
                    content: text.to_string(),
                    style: Style::parse("break-words whitespace-pre-wrap").ok(),
                    selectable: false,
                }],
                spacing: 0,
                padding: 0,
                style: Style::parse("px-[14px] py-[10px] rounded-xl break-words bg-primary").ok(),
                onclick: None,
                on_right_click: None,
            }],
            spacing: 0,
            padding: 0,
            style: Style::parse("flex flex-col gap-[3px] max-w-[70%] self-end items-end").ok(),
            onclick: None,
            on_right_click: None,
        }
    }

    /// F-UAT-2 探针：Rich 段落布局尺寸（容器包 Rich，dump 容器 bounds）。
    #[test]
    fn plan080_uat_fuat2_rich_layout_bounds() {
        for (label, spans) in [
            (
                "latin-rich",
                vec![
                    ("This is a bold paragraph with code.", false),
                    (" tail", false),
                ],
            ),
            ("cjk-rich", vec![("这是中文段落加粗测试。", false)]),
        ] {
            let rich_spans: Vec<crate::ui::view::RichSpanView> = spans
                .into_iter()
                .map(|(c, _)| crate::ui::view::RichSpanView {
                    content: c.to_string(),
                    style: None,
                    link: None,
                })
                .collect();
            let el = AbstractView::<IcedMessage>::Column {
                children: vec![AbstractView::Rich {
                    spans: rich_spans,
                    style: None,
                    on_selection: None,
                    on_link: None,
                }],
                spacing: 0,
                padding: 0,
                style: Style::parse("w-full").ok(),
                onclick: None,
                on_right_click: None,
            }
            .into_iced();
            let mut ui = iced_test::simulator(el);
            let seen = std::sync::Mutex::new(Vec::new());
            let dump = |c: iced_test::selector::Candidate<'_>| -> Option<()> {
                use iced_test::selector::Candidate::*;
                match c {
                    Container { bounds, .. } => {
                        seen.lock().unwrap().push(format!("container@{bounds:?}"));
                        None
                    }
                    Text {
                        bounds, content, ..
                    } => {
                        seen.lock().unwrap().push(format!(
                            "text@{bounds:?}={}",
                            content.chars().take(16).collect::<String>()
                        ));
                        None
                    }
                    _ => None,
                }
            };
            let _ = ui.find(dump);
            eprintln!("[RICH-GEOM] {label:?} -> {:?}", seen.lock().unwrap());
        }
    }

    /// 回归钉：pct-hug 路径 CJK 测宽必须与 latin 同量级（全角 ≈ 2× 半角）。
    /// 读法用闭包收集器（不走 text 选择器——见模块头②）。    /// 回归钉：pct-hug 路径 CJK 测宽必须与 latin 同量级（全角 ≈ 2× 半角）。
    /// 读法用闭包收集器（不走 text 选择器——见模块头②）。
    #[test]
    fn plan080_uat_cjk_bubble_hug_width_not_collapsed() {
        for (label, floor) in [("你好世界早上好", 100.0f32), ("hello world!", 50.0f32)] {
            let el = bubble_view(label).into_iced();
            let mut ui = iced_test::simulator(el);
            let seen = std::sync::Mutex::new(Vec::new());
            let dump = |c: iced_test::selector::Candidate<'_>| -> Option<()> {
                use iced_test::selector::Candidate::*;
                match c {
                    Container { bounds, .. } => {
                        seen.lock().unwrap().push(format!("{bounds:?}"));
                        None
                    }
                    _ => None,
                }
            };
            let _ = ui.find(dump);
            let containers = seen.lock().unwrap();
            let last = containers.last().expect("innermost padding container");
            let width: f32 = last
                .split("width: ")
                .nth(1)
                .expect("width field")
                .split(',')
                .next()
                .expect("width value")
                .trim()
                .parse()
                .expect("width parse");
            assert!(
                width >= floor,
                "F-UAT-1 回归钉：{label:?} 泡宽 {width} < 下限 {floor}（测宽塌缩）"
            );
        }
    }

    /// F-UAT-2 复现探针：autodown 文档（标题+段落+行内 marks）→
    /// simulator 布局，dump 全部候选 bounds——验证 Rich 段落是否零尺寸。
    #[test]
    #[cfg(feature = "autodown")]
    fn plan080_uat_fuat2_rich_paragraph_geometry() {
        let doc = "# Heading

This is a **bold** and *italic* paragraph with `code` and [link](https://x).

这是中文段落，**加粗**测试。
";
        let view = crate::ui::autodown_render::render_document::<IcedMessage>(doc, true);
        let el = view.into_iced();
        let mut ui = iced_test::simulator(el);
        let seen = std::sync::Mutex::new(Vec::new());
        let dump = |c: iced_test::selector::Candidate<'_>| -> Option<()> {
            use iced_test::selector::Candidate::*;
            match c {
                Text {
                    bounds, content, ..
                } => {
                    seen.lock().unwrap().push(format!(
                        "text@{bounds:?}={}",
                        content.chars().take(24).collect::<String>()
                    ));
                }
                Container { bounds, .. } => {
                    seen.lock().unwrap().push(format!("container@{bounds:?}"));
                }
                _ => {}
            }
            None
        };
        let _ = ui.find(dump);
        eprintln!("[F-UAT-2] tree={:?}", seen.lock().unwrap());
        // PLAN-082 T-02 升断言：文档列几何下限——两段落 Rich 各占一行高
        // （~20.8px），列高应 ≥90；Rich 被吞成 Empty（零高 Space）时列高
        // 塌到 heading 附近（~69）。iced_test 对 Rich 无 text 候选（模块头
        // ②观测盲区），几何是本探针可断言的存活信号。
        let max_h = seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|s| {
                s.strip_prefix("container@")?
                    .split("height: ")
                    .nth(1)?
                    .split(' ')
                    .next()?
                    .trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.')
                    .parse::<f32>()
                    .ok()
            })
            .fold(0.0f32, |a, b| a.max(b));
        assert!(
            max_h >= 90.0,
            "文档列高 {max_h} < 90：Rich 段落疑似被吞（Empty 化），tree={:?}",
            seen.lock().unwrap()
        );
    }

    /// PLAN-082 T-02 回归钉：VM 动态主链的 convert_view_messages 必须保
    /// Rich——漏臂曾落 `_ => Empty` 兜底，markdown 段落/表格单元格/引用
    /// 正文在 VM 动态路径整体不可见（080 KNOWN-DEBT ②「表格单元格空文本」
    /// + 081 r6「粗体 CJK 段落不进逻辑树」的统一根因；View 新变体四站点
    /// 显式臂定律的转换链站点）。生产链形态：render_document（Dynamic）
    /// → convert_view_messages（Iced）。
    #[test]
    #[cfg(feature = "autodown")]
    fn plan082_convert_view_messages_preserves_rich() {
        let doc = "中文 **粗体** 与 `码`。\n\n| 名 | 值 |\n| --- | --- |\n| 甲 | 乙 |\n";
        let view = crate::ui::autodown_render::render_document::<DynamicMessage>(doc, true);
        let converted = convert_view_messages(view);
        fn collect(v: &AbstractView<IcedMessage>, rich: &mut Vec<String>, text: &mut Vec<String>) {
            match v {
                AbstractView::Rich { spans, .. } => {
                    rich.push(spans.iter().map(|s| s.content.clone()).collect())
                }
                AbstractView::Text { content, .. } => text.push(content.clone()),
                AbstractView::AnchorSlot { child, .. } => collect(child, rich, text),
                AbstractView::Container { child, .. } => collect(child, rich, text),
                AbstractView::Column { children, .. } | AbstractView::Row { children, .. } => {
                    children.iter().for_each(|c| collect(c, rich, text))
                }
                AbstractView::Table { headers, rows, .. } => {
                    for h in headers {
                        collect(h, rich, text);
                    }
                    for row in rows {
                        for cell in row {
                            collect(cell, rich, text);
                        }
                    }
                }
                _ => {}
            }
        }
        let mut rich = Vec::new();
        let mut text = Vec::new();
        collect(&converted, &mut rich, &mut text);
        assert!(
            rich.iter().any(|t| t == "中文 粗体 与 码。"),
            "段落 Rich 必须存活且 spans 全文保留，rich={rich:?} text={text:?}"
        );
        for cell in ["名", "值", "甲", "乙"] {
            assert!(
                rich.iter().any(|t| t == cell),
                "表格 cell「{cell}」必须存活（Rich 承载），rich={rich:?}"
            );
        }
        // PLAN-082 review 补强：引用正文/列表项正文与段落同走 render_inlines
        // →Rich→convert 单点（AC-03 离线面）。
        let doc2 = "> 引用正文存活。

- 列表项甲：正文
- 列表项乙：正文
";
        let view2 = crate::ui::autodown_render::render_document::<DynamicMessage>(doc2, true);
        let converted2 = convert_view_messages(view2);
        let mut rich2 = Vec::new();
        let mut text2 = Vec::new();
        collect(&converted2, &mut rich2, &mut text2);
        for piece in ["引用正文存活。", "列表项甲：正文", "列表项乙：正文"] {
            assert!(
                rich2.iter().any(|t| t.contains(piece)) || text2.iter().any(|t| t.contains(piece)),
                "「{piece}」必须存活（引用/列表正文 Rich 承载），rich={rich2:?} text={text2:?}"
            );
        }
    }

    /// PLAN-082 T-05 回归钉：自然宽表格跨行列对齐——同列 cell 的 x 坐标
    /// 必须一致。旧 per-row Row lowering 各行独立 hug（用户截图实证列
    /// 错位：表头「类型/名称/说明」与数据行的列起点逐行漂移）；现在
    /// col_widths/on_col_resize 皆 None 分派 TableAlign 自持整表布局
    /// （每列宽=该列 header+body 最大内容宽）。直构 AbstractView::Table
    /// （cell 用 Text——autodown 链的 cell 是 Rich，iced_test 候选盲区，
    /// 见模块头②；本钉断言 lowering 层的几何）。
    #[test]
    fn plan082_table_columns_align_across_rows() {
        let cell = |s: &str| AbstractView::<IcedMessage>::Text {
            content: s.to_string(),
            style: None,
            selectable: false,
        };
        let view = AbstractView::<IcedMessage>::Table {
            headers: vec![cell("类型"), cell("名称"), cell("说明")],
            rows: vec![
                vec![
                    cell("DIR"),
                    cell("crates/"),
                    cell("Rust workspace 子 crate"),
                ],
                vec![cell("FILE"), cell("README.md"), cell("项目说明")],
            ],
            spacing: 0,
            col_spacing: 8,
            style: None,
            table_key: None,
            col_widths: None,
            on_col_resize: None,
        };
        let el = view.into_iced();
        let mut ui = iced_test::simulator(el);
        let seen = std::sync::Mutex::new(Vec::new());
        let dump = |c: iced_test::selector::Candidate<'_>| -> Option<()> {
            use iced_test::selector::Candidate::*;
            match c {
                Text {
                    bounds, content, ..
                } => {
                    seen.lock()
                        .unwrap()
                        .push(format!("{}@{},{}", content, bounds.x, bounds.y));
                }
                _ => {}
            }
            None
        };
        let _ = ui.find(dump);
        let texts = seen.lock().unwrap();
        let x_of = |label: &str| {
            texts
                .iter()
                .find(|s| s.contains(label))
                .and_then(|s| s.rsplit('@').next())
                .and_then(|xy| xy.split(',').next())
                .and_then(|x| x.parse::<f32>().ok())
                .unwrap_or_else(|| panic!("cell {label:?} not found, texts={texts:?}"))
        };
        // 第 2 列：crates/ 与 README.md 同列 x。
        assert_eq!(
            x_of("crates/"),
            x_of("README.md"),
            "第 2 列跨行 x 必须对齐，texts={texts:?}"
        );
        // 第 3 列：两行说明同列 x，且在名称列右侧。
        let dx1 = x_of("Rust workspace");
        let dx2 = x_of("项目说明");
        assert_eq!(dx1, dx2, "第 3 列跨行 x 必须对齐，texts={texts:?}");
        assert!(dx1 > x_of("crates/"), "说明列必须在名称列右侧");
    }

    /// 文档化：MaxWidthPct 子树 text 节点对 Find 操作的可见性——76b0340c
    ///（2026-11-02）修复 `MaxWidthPct::operate` 转发自身布局节点（此前递归
    /// 一层过深，内容件拿的是首个子叶节点——2026-09-21 bisect 记录的
    /// 「operate traverse 修复无效」态）后，pct 包裹的 text 候选**已可见**：
    /// MCP 快照对被包节点的文本上报缺口随之闭合（模块头②的历史态已翻）。
    #[test]
    fn plan080_uat_max_width_pct_operation_visibility_bisect() {
        for (outer, expect_text) in [("flex flex-col", true), ("max-w-[70%]", true)] {
            let el = AbstractView::<IcedMessage>::Column {
                children: vec![AbstractView::Text {
                    content: "bisect text".into(),
                    style: None,
                    selectable: false,
                }],
                spacing: 0,
                padding: 0,
                style: Style::parse(outer).ok(),
                onclick: None,
                on_right_click: None,
            }
            .into_iced();
            let mut ui = iced_test::simulator(el);
            let seen_text = std::sync::Mutex::new(false);
            let dump = |c: iced_test::selector::Candidate<'_>| -> Option<()> {
                use iced_test::selector::Candidate::*;
                if matches!(c, Text { .. }) {
                    *seen_text.lock().unwrap() = true;
                }
                None
            };
            let _ = ui.find(dump);
            assert_eq!(
                *seen_text.lock().unwrap(),
                expect_text,
                "outer={outer:?}: text 候选可见性文档化（true=无 pct 对照组）"
            );
        }
    }
}

#[cfg(test)]
mod plan082_focus_tests {
    use super::*;
    use crate::ui::view::{PopoverAnchor, PopoverPlacement};
    use iced::advanced::widget::Operation;
    use iced_test::runtime::{
        core::{clipboard, renderer::Headless, Size},
        user_interface,
    };
    fn msg(event: &str) -> IcedMessage {
        IcedMessage {
            widget: "Picker".into(),
            event: event.into(),
            input_value: None,
        }
    }
    fn column(children: Vec<AbstractView<IcedMessage>>) -> AbstractView<IcedMessage> {
        AbstractView::Column {
            children,
            spacing: 6,
            padding: 6,
            style: None,
            onclick: None,
            on_right_click: None,
        }
    }
    fn button(event: &str, disabled: bool) -> AbstractView<IcedMessage> {
        AbstractView::Button {
            keyboard: None,
            label: event.into(),
            onclick: msg(event),
            style: None,
            on_right_click: None,
            content: None,
            disabled,
        }
    }
    fn input() -> AbstractView<IcedMessage> {
        AbstractView::Input {
            placeholder: "Path".into(),
            accessibility: None,
            value: String::new(),
            on_change: Some(msg("PathChanged")),
            on_text: None,
            on_submit: Some(msg("Navigate")),
            navigation: Vec::new(),
            width: None,
            password: false,
            style: None,
            disabled: false,
        }
    }
    fn view(open: bool) -> AbstractView<IcedMessage> {
        column(vec![
            button("Trigger", false),
            AbstractView::Popover {
                anchor: PopoverAnchor::Widget(Box::new(AbstractView::Empty)),
                content: Box::new(column(vec![
                    input(),
                    AbstractView::Checkbox {
                        is_checked: false,
                        label: "book.txt".into(),
                        on_toggle: Some(msg("Choose")),
                        style: None,
                    },
                    button("Unavailable", true),
                    button("Cancel", false),
                ])),
                placement: PopoverPlacement::ModalExplicit,
                open,
                on_dismiss: Some(msg("Cancel")),
            },
        ])
    }
    #[test]
    fn command_palette_input_keeps_ime_enter_and_navigation_inside_composition() {
        use iced_test::runtime::core::input_method::Event::{Closed, Commit, Opened, Preedit};
        use iced::keyboard::key::Named;

        INPUT_TEXT.with(|s| s.borrow_mut().clear());
        let view = AbstractView::input("Search commands")
            .on_change(msg("Edit"))
            .on_submit(msg("Submit"))
            .navigation(vec![("down".into(), msg("Move"))])
            .build();
        let mut ui = iced_test::simulator(view.into_iced());
        ui.click("Search commands").unwrap();
        ui.simulate([
            iced::Event::InputMethod(Opened),
            iced::Event::InputMethod(Preedit("深色".into(), None)),
        ]);
        ui.tap_key(Named::ArrowDown);
        ui.tap_key(Named::Enter);
        ui.simulate([
            iced::Event::InputMethod(Preedit(String::new(), None)),
            iced::Event::InputMethod(Commit("深色".into())),
            iced::Event::InputMethod(Preedit("外观".into(), None)),
        ]);
        ui.tap_key(Named::Enter);
        ui.simulate([iced::Event::InputMethod(Closed)]);
        ui.tap_key(Named::ArrowDown);
        ui.tap_key(Named::Enter);

        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(
            messages.iter().map(|message| message.event.as_str()).collect::<Vec<_>>(),
            ["Edit", "Move", "Submit"]
        );
        assert_eq!(INPUT_TEXT.with(|s| s.borrow().clone()), "深色");
    }

}
