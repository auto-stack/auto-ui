//! PLAN-014 T-06：桌面 shell 状态变更责任（toast/notes/通知、switcher/launcher/dashboard、壁纸/dock/图标栅格/dnd/主题执行族）（自 iced/renderer.rs 原样收编）。
//! 消息序/active判据/last-owner exit/纹理与external pin寿命零改——纯移动。
use super::devtools::*;
use super::media::*;
use super::subscriptions::*;
use super::*;

impl Default for InspectorSubTab {
    fn default() -> Self {
        InspectorSubTab::Inspect
    }
}

impl InspectorSubTab {
    /// Display label for the sub-tab chip. Also used verbatim as the
    /// `__inspector_subtab_<label>` message-tail key (parsed below).
    pub(super) fn label(self) -> &'static str {
        match self {
            InspectorSubTab::Inspect => "检视",
            InspectorSubTab::AutoUI => "AutoUI",
            InspectorSubTab::Source => "源码",
        }
    }

    /// Parse a sub-tab name from a `__inspector_subtab_<name>` message tail.
    /// Returns `None` for unknown names so `update()` can ignore garbage.
    pub(super) fn from_message_tail(tail: &str) -> Option<Self> {
        Some(match tail {
            "检视" => InspectorSubTab::Inspect,
            "AutoUI" => InspectorSubTab::AutoUI,
            "源码" => InspectorSubTab::Source,
            _ => return None,
        })
    }
}

/// Collapsed state of the three sections inside the 检视 sub-tab (Plan 307
/// 续篇 IV). All default expanded (`false`).
#[derive(Default, Clone, Copy)]
pub(crate) struct InspectorSections {
    pub(super) box_collapsed: bool,
    pub(super) computed_collapsed: bool,
    pub(super) props_collapsed: bool,
}

/// Plan 453 T4c：`DynamicState` 已溶解——运行循环 State 即
/// `crate::ui::session::DesktopSession`（R3 退化桌面）。原平铺成员的读写经
/// `DesktopSession::split_mut/split_ref` 拆借视图承接（session.rs，字段名
/// 与旧 DynamicState 一一对应）；窗口登记由 `windows` 注册表接管。

/// Plan 412 续(toast VM 化):一条悬浮通知。kind(default/success/error/
/// warning/info)决定配色,position 支持 top-/bottom-/center × -left/-center/
/// -right(加正中 "center"),duration_ms 到期自动消失(默认 4000ms,
/// 与 vue-sonner 对齐)。
pub(crate) struct ToastReq {
    pub(super) id: u64,
    pub(super) kind: String,
    pub(super) msg: String,
    pub(super) position: String,
    pub(super) shown_at: std::time::Instant,
    pub(super) duration_ms: u64,
}
