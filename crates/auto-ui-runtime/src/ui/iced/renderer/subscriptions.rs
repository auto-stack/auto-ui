//! PLAN-014 T-06：订阅/任务责任（AppTickRecipe/frame pump、panic probe/exit generation、toast/MCP/shell 桥/http/keyboard/hotkey）（自 iced/renderer.rs 原样收编）。
//! 消息序/active判据/last-owner exit/纹理与external pin寿命零改——纯移动。
use super::*;

/// 探针事件匹配：DSL handler 名风格不一（`PanicProbe` / `panic_probe`），
/// 规范化为去下划线小写后比较。
pub(super) fn is_panic_probe_event(event: &str) -> bool {
    event.to_ascii_lowercase().replace('_', "") == "panicprobe"
}

/// PLAN-815 T-05（F03，R2 根修）：宿主退出请求代数（进程级单调计数）。
/// 嵌入式宿主（如 vm 会话子进程的 stdin 退出通道）调用
/// [`request_host_exit`] 递增；`run_session` 启动时快照当前代数，其订阅
/// 只在代数 **大于快照** 时收口事件循环（`iced::exit`）。代数单调递增、
/// 永不清零：会话启动前/初始化期间已到达的请求（代数 > 快照）不会丢，
/// 上一会话的陈旧请求（代数 ≤ 快照）不会误杀下一会话——R2 实测的
/// “启动清零吞掉本次请求”竞态在结构上不存在。CLI 直跑形态无人递增，
/// 零行为变化。
static HOST_EXIT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 请求当前 iced 会话退出（递增退出请求代数；返回新代数）。
pub fn request_host_exit() -> u64 {
    HOST_EXIT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
}

/// 当前退出请求代数（`run_session` 启动快照用）。
pub fn host_exit_generation() -> u64 {
    HOST_EXIT_GENERATION.load(std::sync::atomic::Ordering::SeqCst)
}

/// 当前退出窗口的启动快照（R3-02：窗口生命周期）。`u64::MAX` = 无窗口。
/// [`host_exit_window_begin`] 在 VM 执行的**最早边界**（内部执行臂启动/
/// `run_file_dynamic_ui_inner` 入口——组件构建之前）开启窗口；`run_session`
/// 消费快照，会话结束后关闭窗口（store MAX）。开启与消费之间的任何
/// 退出请求（含初始化/构建期间的 q）都 > 快照，不被吸收；上一会话的
/// 陈旧请求在新窗口开启时 ≤ 新快照，不误杀下一会话。
static CURRENT_SESSION_SINCE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(u64::MAX);

pub(super) fn current_host_exit_since() -> u64 {
    CURRENT_SESSION_SINCE.load(std::sync::atomic::Ordering::SeqCst)
}

/// 开启本进程的退出请求窗口（PLAN-815 T-05 R3-02）：以当前代数为快照。
/// 幂等且**不抬高**已开启窗口的快照（窗口已开则保持原值）。在 VM 执行
/// 的最早边界调用——内部执行臂进程启动处、或 `run_file_dynamic_ui_inner`
/// 入口（组件构建前）。
pub fn host_exit_window_begin() {
    let now = HOST_EXIT_GENERATION.load(std::sync::atomic::Ordering::SeqCst);
    CURRENT_SESSION_SINCE
        .compare_exchange(
            u64::MAX,
            now,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .ok();
}

/// 会话结束：关闭退出请求窗口（下一会话开启新窗口时以彼时快照吸收
/// 陈旧请求）。
pub(super) fn host_exit_window_end() {
    CURRENT_SESSION_SINCE.store(u64::MAX, std::sync::atomic::Ordering::SeqCst);
}

/// PLAN-098 T-02: MCP 动作注入门（唯一 rx 终生锁内，永不搬走——旧
/// `MCP_ACTION_RX` take-once 漂移死亡类结构上不可达，机制见
/// [`crate::ui::mcp_server::ActionGate`]）。由 `run_dynamic_iced`
/// （VM/iced 主路径）与 `DevToolsState::default`（rust 模式）各自
/// `set`，先到者赢（进程内只有一个 MCP server）。
/// `mcp_action_subscription` 与 devtools 16ms tick 均经 gate 非阻塞消费。
pub(super) static MCP_ACTION_GATE: std::sync::OnceLock<
    std::sync::Arc<crate::ui::mcp_server::ActionGate>,
> = std::sync::OnceLock::new();
/// 一条回流到 iced 的事件(执行器线程 / HTTP 客户端 → subscription)。
/// `event` 取 "command_output" | "command_result"。`payload` 是完整 JSON
/// (update 闭包按字段解析后写预置字段)。
pub(super) struct ShellStreamEvent {
    pub(super) event: String,
    pub(super) payload_json: String,
}

/// 执行器线程的共享句柄:取消标志 + HTTP 后端地址(若为 HTTP 模式)。
/// Plan 060:命令队列已迁至 vm::shell_bridge(shell.at 经 native 生产,
/// PendingShellCommand 退役,由 ShellExecRequest 顶替)。
pub(super) struct ShellExecutorHandle {
    /// block_id → cancel flag。Cancel 时插入 true;执行器轮询后清除。
    pub(super) cancel_flags: std::collections::HashMap<i64, bool>,
    /// HTTP 模式后端 base URL(如 "http://127.0.0.1:3000");None = merged 模式。
    pub(super) http_backend: Option<String>,
}

/// 执行器线程的事件回流 receiver(全局,subscription poll)。仿 MCP_ACTION_RX。
pub(super) static SHELL_EVENT_RX: std::sync::OnceLock<
    std::sync::Mutex<Option<std::sync::mpsc::Receiver<ShellStreamEvent>>>,
> = std::sync::OnceLock::new();

/// Plan 060 M3:事件注入 sender(全局)。ash-runner(auto-shell 仓)把进程内
/// ash_server 的 ShellEvent 广播转成 SSE 同格式 JSON 后,经
/// `inject_shell_event` 推入本通道 —— 与 merged_exec_loop / http_sse_loop
/// 的回流同源,前端事件泵与 blocks 回写零改动。
static SHELL_EVENT_TX: std::sync::OnceLock<
    std::sync::Mutex<Option<std::sync::mpsc::Sender<ShellStreamEvent>>>,
> = std::sync::OnceLock::new();

/// Plan 060 M3:向 shell 事件泵注入一条事件(pub,供 ash-runner 调用)。
/// `payload_json` 为 ash-server ShellEvent 的完整 JSON(与 http_sse_loop
/// 转发格式一致,含 event 判别键)。返回是否成功入队。
pub fn inject_shell_event(event: &str, payload_json: &str) -> bool {
    let guard = SHELL_EVENT_TX.get_or_init(|| std::sync::Mutex::new(None));
    let mut lock = match guard.lock() {
        Ok(l) => l,
        Err(_) => return false,
    };
    match lock.as_ref() {
        Some(tx) => tx
            .send(ShellStreamEvent {
                event: event.to_string(),
                payload_json: payload_json.to_string(),
            })
            .is_ok(),
        None => false,
    }
}

fn table_cell_text(cell: &auto_val::Value) -> String {
    if let auto_val::Value::Obj(o) = cell {
        if let Some(t) = o.get("Text") {
            return t.as_str().to_string();
        }
        if let Some(t) = o.get("Tagged") {
            if let auto_val::Value::Obj(tg) = t {
                return tg
                    .get("text")
                    .map(|v| v.as_str().to_string())
                    .unwrap_or_default();
            }
        }
    }
    String::new()
}

/// Plan 059:TableOutput → CSV 文本(复制/导出)。转义与 .at 侧一致:
/// 引号加倍;含逗号/引号/换行的字段整体加引号。
pub(super) fn table_to_csv(tbl: &auto_val::Obj) -> Option<String> {
    let cols: Vec<String> = match tbl.get("columns") {
        Some(auto_val::Value::Array(a)) => a
            .values
            .iter()
            .map(|v| csv_escape(&table_cell_text(v)))
            .collect(),
        _ => return None,
    };
    let mut out = cols.join(",");
    if let Some(auto_val::Value::Array(rows)) = tbl.get("rows") {
        for r in rows.values.iter() {
            if let auto_val::Value::Array(cells) = r {
                let line: Vec<String> = cells
                    .values
                    .iter()
                    .map(|c| csv_escape(&table_cell_text(c)))
                    .collect();
                out.push('\n');
                out.push_str(&line.join(","));
            }
        }
    }
    Some(out)
}

fn csv_escape(t: &str) -> String {
    if t.contains(',') || t.contains('"') || t.contains('\n') || t.contains('\n') {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t.to_string()
    }
}

/// 2026-08-22:结果底栏 copy(Table)→ TSV(制表符直连,不做转义 —— 直贴
/// Excel/Sheets 自动分列)。CSV 导出归 ExportCsv(table 图标)。
pub(super) fn table_to_tsv(tbl: &auto_val::Obj) -> Option<String> {
    let cols: Vec<String> = match tbl.get("columns") {
        Some(auto_val::Value::Array(a)) => a.values.iter().map(|v| table_cell_text(v)).collect(),
        _ => return None,
    };
    let mut out = cols.join("\t");
    if let Some(auto_val::Value::Array(rows)) = tbl.get("rows") {
        for r in rows.values.iter() {
            if let auto_val::Value::Array(cells) = r {
                let line: Vec<String> = cells.values.iter().map(|c| table_cell_text(c)).collect();
                out.push('\n');
                out.push_str(&line.join("\t"));
            }
        }
    }
    Some(out)
}

/// 数字前缀解析:返回 (值, 是否有效)。单位 K/M/G 缩放(B=1)。
fn table_numeric_prefix(t: &str) -> (f64, bool) {
    let mut num = String::new();
    let mut seen = false;
    for ch in t.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            num.push(ch);
            seen = true;
        } else if seen {
            break;
        }
    }
    if !seen {
        return (0.0, false);
    }
    let mut v: f64 = num.parse().unwrap_or(0.0);
    let rest = t[num.len()..].trim_start();
    let u = rest.chars().next().unwrap_or(' ').to_ascii_uppercase();
    v *= match u {
        'K' => 1024.0,
        'M' => 1048576.0,
        'G' => 1073741824.0,
        _ => 1.0,
    };
    (v, true)
}

fn table_row_text(row: &auto_val::Value, col: i64) -> String {
    if col < 0 {
        return String::new();
    }
    if let auto_val::Value::Array(cells) = row {
        if let Some(c) = cells.values.get(col as usize) {
            return table_cell_text(c);
        }
    }
    String::new()
}

pub(super) fn sort_table_rows(block: &mut auto_val::Obj, sort_col: i32, sort_dir: i32) {
    use auto_val::Value;
    // 取 output.Table.rows(原序由服务端/SSE 写入 —— 注意:一旦原地重排,
    // "原序"丢失;接受此限制:清空过滤/切换排序均基于当前序的稳定重排,
    // bash 也无"恢复原序"键;列指示 ● 未排序态在首次点击后不再出现)。
    let query = block
        .get("table_filter_q")
        .map(|v| v.as_str().to_lowercase())
        .unwrap_or_default();
    let mut rows: Vec<Value> = {
        let out = match block.get("output") {
            Some(Value::Obj(o)) => o.clone(),
            _ => return,
        };
        let tbl = match out.get("Table") {
            Some(Value::Obj(t)) => t.clone(),
            _ => return,
        };
        match tbl.get("rows") {
            Some(Value::Array(a)) => a.values.clone(),
            _ => return,
        }
    };
    // 过滤(大小写不敏感,任一单元格命中)
    if !query.is_empty() {
        rows.retain(|r| {
            let cells = match r {
                Value::Array(a) => &a.values,
                _ => return false,
            };
            cells
                .iter()
                .any(|c| table_cell_text(c).to_lowercase().contains(&query))
        });
    }
    // 排序(稳定:选择排序取"应排最前"者,按方向)
    if sort_col >= 0 {
        let sc = sort_col as usize;
        let mut out: Vec<Value> = Vec::with_capacity(rows.len());
        let mut remaining = rows;
        while !remaining.is_empty() {
            let mut best = 0usize;
            for i in 1..remaining.len() {
                let ta = table_row_text(&remaining[i], sc as i64);
                let tb = table_row_text(&remaining[best], sc as i64);
                let (na, va) = table_numeric_prefix(&ta);
                let (nb, vb) = table_numeric_prefix(&tb);
                let a_first = if va && vb { na < nb } else { ta < tb };
                let take = if sort_dir > 0 {
                    a_first
                } else {
                    !a_first && ta != tb
                };
                if take {
                    best = i;
                }
            }
            out.push(remaining.remove(best));
        }
        rows = out;
    }
    // 写回 output.Table.rows
    if let Some(Value::Obj(out)) = block.get_mut("output") {
        if let Some(Value::Obj(tbl)) = out.get_mut("Table") {
            tbl.set("rows", Value::Array(auto_val::Array { values: rows }));
        }
    }
}
/// 键盘/窗口事件 → IcedMessage（原 listen_with 闭包体的纯函数化；
/// F12 toggle、Captured 过滤、bindings 查找、shifted 兜底、Tab 聚焦）。
/// `allow_devtools=false`（Plan 462 desktop 模式）时 F12 不展开 DevTools
/// 面板（固定 widget id 在同窗多 App 下会互相撞车，见订阅处注记）。
pub(super) fn keyboard_event_message(
    event: iced::Event,
    status: iced::event::Status,
    key_bindings: &HashMap<String, String>,
    allow_devtools: bool,
) -> Option<IcedMessage> {
    // F12 → DevTools toggle (always active, even when a widget has focus)
    // Must be checked BEFORE the Captured guard, otherwise F12 is swallowed
    // when a text input is focused (Plan 371: F12 reliability fix).
    if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) = &event {
        if allow_devtools
            && matches!(
                key,
                iced::keyboard::Key::Named(iced::keyboard::key::Named::F12)
            )
        {
            return Some(IcedMessage {
                widget: String::new(),
                event: DEBUG_TOGGLE_EVENT.to_string(),
                input_value: None,
            });
        }
    }

    // Skip events already consumed by a focused widget (e.g., text input)
    if matches!(status, iced::event::Status::Captured) {
        return None;
    }

    match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            // Build key string for lookup (PLAN-048: preserve Shift+ distinctly
            // from unshifted Ctrl/Alt/Named combos).
            let key_str = match &key {
                // Named keys
                iced::keyboard::Key::Named(named) => {
                    if matches!(named, iced::keyboard::key::Named::Space) {
                        let mut prefix = String::new();
                        if modifiers.control() {
                            prefix.push_str("Ctrl+");
                        }
                        if modifiers.alt() {
                            prefix.push_str("Alt+");
                        }
                        if modifiers.shift() && (modifiers.control() || modifiers.alt()) {
                            prefix.push_str("Shift+");
                        }
                        format!("{prefix} ")
                    } else {
                        let name = match named {
                            iced::keyboard::key::Named::Enter => "Enter",
                            iced::keyboard::key::Named::Escape => "Escape",
                            iced::keyboard::key::Named::Backspace => "Backspace",
                            iced::keyboard::key::Named::Tab => "Tab",
                            iced::keyboard::key::Named::ArrowUp => "ArrowUp",
                            iced::keyboard::key::Named::ArrowDown => "ArrowDown",
                            iced::keyboard::key::Named::ArrowLeft => "ArrowLeft",
                            iced::keyboard::key::Named::ArrowRight => "ArrowRight",
                            iced::keyboard::key::Named::Delete => "Delete",
                            iced::keyboard::key::Named::Home => "Home",
                            iced::keyboard::key::Named::End => "End",
                            iced::keyboard::key::Named::F1 => "F1",
                            iced::keyboard::key::Named::F2 => "F2",
                            iced::keyboard::key::Named::F3 => "F3",
                            iced::keyboard::key::Named::F4 => "F4",
                            iced::keyboard::key::Named::F5 => "F5",
                            iced::keyboard::key::Named::F6 => "F6",
                            iced::keyboard::key::Named::F7 => "F7",
                            iced::keyboard::key::Named::F8 => "F8",
                            iced::keyboard::key::Named::F9 => "F9",
                            iced::keyboard::key::Named::F10 => "F10",
                            iced::keyboard::key::Named::F11 => "F11",
                            iced::keyboard::key::Named::F12 => "F12",
                            _ => return None,
                        };
                        let mut prefix = String::new();
                        if modifiers.control() {
                            prefix.push_str("Ctrl+");
                        }
                        if modifiers.alt() {
                            prefix.push_str("Alt+");
                        }
                        if modifiers.shift() {
                            prefix.push_str("Shift+");
                        }
                        format!("{prefix}{name}")
                    }
                }
                // Character keys: with Ctrl/Alt held, preserve Shift+ explicitly
                // and lowercase single-char keys so "Ctrl+Shift+O" matches
                // `normalize_shortcut("Ctrl+Shift+O") == "Ctrl+Shift+o"`.
                iced::keyboard::Key::Character(c) => {
                    if modifiers.control() || modifiers.alt() {
                        let mut prefix = String::new();
                        if modifiers.control() {
                            prefix.push_str("Ctrl+");
                        }
                        if modifiers.alt() {
                            prefix.push_str("Alt+");
                        }
                        if modifiers.shift() {
                            prefix.push_str("Shift+");
                        }
                        let base = if c.chars().count() == 1 {
                            c.to_lowercase()
                        } else {
                            c.to_string()
                        };
                        format!("{prefix}{base}")
                    } else {
                        c.to_string()
                    }
                }
                _ => return None,
            };

            // Look up handler from this App's captured bindings
            // Platform compatibility: on Windows, Shift+= returns Character("=") with
            // SHIFT modifier (NOT Character("+")). This fallback maps the base key to its
            // shifted symbol so bind { "+" -> ... } works on all platforms.
            // Only applies when no Ctrl/Alt modifier is held.
            let handler: Option<String> = key_bindings
                .get(&key_str)
                .cloned()
                .or_else(|| {
                    if modifiers.shift() && !modifiers.control() && !modifiers.alt() {
                        let shifted_map: &[(&str, &str)] =
                            &[("=", "+"), ("8", "*"), ("-", "_"), ("/", "?")];
                        shifted_map
                            .iter()
                            .find(|(from, _)| *from == key_str.as_str())
                            .and_then(|(_, to)| key_bindings.get(*to))
                            .cloned()
                    } else {
                        None
                    }
                })
                // Plan 418 P2-4: config-declared shortcuts (auto-edit.at via
                // pac.at `ui_config:`) are a fallback layer UNDER the
                // DSL-declared bindings — same key lookup form ("Ctrl+n").
                .or_else(|| {
                    crate::ui::action_config::action_config()
                        .and_then(|cfg| cfg.handler_for_key(&key_str).map(str::to_owned))
                });
            if std::env::var("AUTO_DEBUG_KEYS").is_ok() {
                eprintln!("[464-BIND] key_str={key_str:?} handler={handler:?} status={status:?}");
            }
            if let Some(handler) = handler {
                // Strip the leading dot from ".Digit1" → "Digit1"
                let event_name = if let Some(stripped) = handler.strip_prefix('.') {
                    stripped.to_string()
                } else {
                    handler.clone()
                };
                Some(IcedMessage {
                    widget: String::new(),
                    event: event_name,
                    input_value: None,
                })
            } else if key_str == "Escape" {
                // PLAN-646: Esc → 采集面板关闭/清 marquee。app 级 Escape
                // binding 优先（上方 handler 命中即短路）；无 binding 时
                // 发 __select_esc，update 臂在无采集态时忽略（no-op）。
                Some(IcedMessage {
                    widget: String::new(),
                    event: "__select_esc".to_string(),
                    input_value: None,
                })
            } else if key_str == "Tab" || key_str == "Shift+Tab" {
                // Plan 491（057 语义收窄为「无 input 聚焦时」）：事件到达
                // 这里 = 未被任何聚焦件捕获（iced text_input 无 Tab 臂；
                // prompt 编辑器持焦时其 Tab 补全为 Captured，不会到达此
                // 臂）。按 shift 分派焦点环遍历：Tab → 前进（下一项，尾
                // 回环），Shift+Tab → 后退（上一项，首回环）；当前无
                // input 聚焦/无 input 视图时 update 臂回落登记表首个或
                // 057 prompt 链（等价旧 __focus_prompt 语义）。
                // Named 臂不加修饰前缀——Shift+Tab 与 Tab 同命中 "Tab"，
                // 须在此按 modifiers 分流（旧状：Shift+Tab 被当前进处理）。
                let event = if modifiers.shift() {
                    FOCUS_PREV_INPUT_EVENT
                } else {
                    FOCUS_NEXT_INPUT_EVENT
                };
                Some(IcedMessage {
                    widget: String::new(),
                    event: event.to_string(),
                    input_value: None,
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(super) const DEBUG_TOGGLE_EVENT: &str = "__toggle_debug";
/// Plan 057 (ash-gui)：无 input 视图的未捕获 Tab → prompt 编辑器聚焦。
/// Plan 491 后无生产派发点（Tab 分派改 next/prev 两事件）；消费臂保留
/// 供无 input 视图回落与外部注入兼容。
pub(super) const FOCUS_PROMPT_EVENT: &str = "__focus_prompt";
/// Plan 491: 未捕获 Tab → input 焦点环前进（下一项，尾回环；无聚焦/不在
/// 登记表 → 首项）。
pub(super) const FOCUS_NEXT_INPUT_EVENT: &str = "__focus_next_input";
/// Plan 491: 未捕获 Shift+Tab → input 焦点环后退（上一项，首回环；无聚焦/
/// 不在登记表 → 首项，与 next 同臂）。
pub(super) const FOCUS_PREV_INPUT_EVENT: &str = "__focus_prev_input";
pub(super) const DEBUG_HOVER_MOVE: &str = "__hover_";
pub(super) const DEBUG_HOVER_EXIT: &str = "__hover_exit_";
pub(super) const DEBUG_SELECT_PREFIX: &str = "__select_";
pub(super) const DEBUG_EDIT_PREFIX: &str = "__edit_";
pub(super) const DEBUG_EDIT_APPLY: &str = "__edit_apply";
pub(super) const DEBUG_EDIT_CANCEL: &str = "__edit_cancel";
pub(super) const SRC_CLICK_PREFIX: &str = "__src_click_";
/// Select a VNode by its u64 id (Plan 307 Task 14): `__vnode_select_<id>`.
///
/// NOTE (Plan 309 续篇): this prefix MUST NOT share a leading segment with
/// `DEBUG_SELECT_PREFIX` (`"__select_"`). The select-widget handler does
/// `event.strip_prefix("__select_")`, and `"__select_vnode_"` is prefixed by
/// it — so a tree-node click message was hijacked by the widget handler (id
/// misread as `"vnode_42"`) and the VNode block never ran, making tree nodes
/// un-selectable. Renaming the prefix breaks the overlap.
pub(super) const DEBUG_SELECT_VNODE_PREFIX: &str = "__vnode_select_";
/// Switch the inspector right-panel inner sub-tab (Plan 307 Task 15):
/// `__inspector_subtab_<Variant>`.
pub(super) const DEBUG_INSPECTOR_SUBTAB_PREFIX: &str = "__inspector_subtab_";
/// Toggle a collapsible section inside the 检视 sub-tab (Plan 307 续篇 IV):
/// `__inspector_section_<box|computed|props>`.
pub(super) const DEBUG_INSPECTOR_SECTION_PREFIX: &str = "__inspector_section_";
/// PLAN-646 Select Anything: switch the Select tab view — `__select_view_<Auto|Json|Atom>`.
pub(super) const SELECT_VIEW_PREFIX: &str = "__select_view_";

/// DevTools panel top-level mode (Plan 309 续篇: 元素树与检视已统一为同屏
/// 分屏，不再是互斥 tab；控制台仍为独立整宽模式).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DevToolsTab {
    /// 同屏分屏：左元素树 (VTree) | 右检视 (面包屑 + 子标签).
    Inspect,
    /// 控制台占满整宽.
    Console,
    /// PLAN-646 Select Anything：框选结果信封（Auto/JSON/Atom 三视图 + 复制）。
    Select,
}

/// Inspector right-panel inner sub-tab (Plan 307 Task 15; 续篇 IV collapsed
/// Box/Computed/Properties into the single 检视 tab). AutoUI and Source remain
/// standalone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InspectorSubTab {
    /// Combined: a single scrollable column of collapsible Box / Computed /
    /// Properties sections (Chrome-DevTools style).
    Inspect,
    AutoUI,
    Source,
}

