// ICED backend - renders View<M> using the Iced GUI framework
//
// This module provides adapter traits to convert the abstract View<M>
// into Iced's Element for rendering, with full style support via IcedStyle.

mod layout_collector;
#[cfg(all(windows, feature = "ace-bridge"))]
pub(crate) mod native_pointer_time;
// Plan 422: 锚定弹层原语(iced overlay wrapper,Tooltip 同型)。
pub mod keyboard_navigation;
pub mod popover;
// Plan 499 M2: 指针移动限频 widget(mouse-area onmousemove 臂承载,
// 坐标换算 + ≤30Hz 限频 + 量化去重)。
pub mod pointer_area;

/// `progress` 的 `onseek` 在 iced 端的指针承载（可拖拽进度条）。
pub mod seek_area;
// PLAN-712 T-04: video 契约上行事件泵 wrapper（每帧从 mpv 运行时取走
// pending 事件,按 View::Video 携带的 on* handler 合成宿主消息）。
#[cfg(feature = "mpv-widget")]
pub mod video_uplink;
// PLAN-115：`<video controls>` 的原生控件条（依赖 mpv 运行时通道）。
#[cfg(feature = "mpv-widget")]
pub mod video_controls;
// PLAN-002 B: 布局件 hover 态 widget(row/col/div 的 `hover:` 变体类消费;
// 共享标志 + request_redraw,无 view 重建)。
pub mod focus_target;
pub mod hover_area;
// PLAN-631 F-7: 指针按下记忆根 wrapper(popover placement "pointer" 锚源;
// 窗口根单包装,ButtonPressed 现场记账窗口逻辑坐标到会话级单槽,纯委托)。
pub mod right_press_area;
// PLAN-631 F-7: pointer placement headless 测试(iced_test 管线,
// iced_test dev 依赖（PLAN-018 T-03） 门控)。
#[cfg(test)]
mod pointer_placement_tests;
// PLAN-731 T-00: S5 分段根包装探针(layout/draw 括号计量,纯委托)。
pub mod frame_probe;
// Plan 547: native display surface backed by the shared media registry.
pub mod image_surface;
// PLAN-089 T-01/T-02: ImageSurface native 输入适配（wheel/pan/dblclick 载荷
// 回调 + PointerArea 同型包装 widget——Plan 547 Task 25 缺口的落地）。
pub mod image_surface_input;
// Plan 563: pen 事件层 widget(canvas onpenstart/onpenmove/onpenend 承载,
// 按下门控 + ≤30Hz 限频 + 出界收笔,PointerArea 同型扩展)。
pub mod pen_area;
pub mod renderer;
// Plan 045 T3: 表格列宽拖拽 widget（View::Table::on_col_resize 的 iced
// 承载——自持网格布局 + Drag 态临时宽实时重排 + 松手落定消息）。
pub mod table_resize;
// Plan 497 T2: 每窗口真缩略快照核心(裁剪式整窗快照,T1 定案)。
pub mod scroll_anchor;
pub mod snapshot;
// Plan 515 D1: native 窗口真图标（HICON→RGBA）缓存（486 占位清偿）。
pub mod native_icon;
// PLAN-018: iconfile:<stem> 双主题位图图标后端（回退链 iconfile→hicon→lucide）。
pub mod icon_file;

/// PLAN-617 后续：lucide 全量字形表（由 scripts/gen-lucide-table.mjs 生成，勿手改）。
/// PLAN-706: pub(crate) — vue 生成器用 `is_known` 校验字面量图标名，防非法 import。
// PLAN-814 T-03：lucide 全量表迁 auto-ui-compiler（vue 生成器同源消费），
// 本地路径经再导出保持。
pub(crate) use auto_ui_compiler::lucide_generated;

/// PLAN-748 T-02：lucide 名集成员资格（kebab 名二分查全量表）。图标组件/
/// 网页生态组件的判别真值源——`Plus`/`Info` 等 PascalCase lucide 名命中
/// （走 glyph 路径），`AppViewport` 等 ∉ 表（走 web 占位卡，PLAN-625
/// T-09(b) 意图保持）。勿在生成文件内改可见性，经本包装暴露。
pub(crate) fn lucide_icon_known(kebab: &str) -> bool {
    lucide_generated::lookup(kebab).is_some()
}
// Plan 462 T3/T4: VirtualWindow 组合层（单 OS 窗口多 App，路线 A）。
pub mod broker_surface;
// PLAN-012 W3: 整桌面等比预览（workspace_preview 布局件宿主数据面）。
pub mod workspace_preview;

// PLAN-760: remote-frame 宿主客户端注册表 + canvas 画师（元件 iced 臂）。
pub mod remote_frame_registry;
// Plan 481: SelectableText 的选区纯逻辑（归一/词界/扩展/清空，全平台单测）。
pub mod selection;
// Plan 481: 可选文本 widget（text 的选择/复制变体，advanced Widget）。
pub mod selectable_text;
// ACS-20B (PLAN-297): 跨块选区与取字模式的纯数据与算法层（全平台单测，无 iced 依赖）。
pub mod text_surface;
// ACS-20B (PLAN-297 T-02): 跨块选区作用域与按需表面采集器。
pub mod cross_block_scope;
// ACS-20B (PLAN-297 T-03): 交互控件与复合表面零误触取字模式。
pub mod text_pickup_overlay;
// PLAN-655: items-stretch 行两阶段等高布局（CSS align-items:stretch 原语）。
pub mod stretch_line;
// PLAN-656 T-06: synthetic managed scroll content iced widget（logical
// extent 布局 + draw 期 viewport 观察；capability-test 专用，非 public widget）。
pub mod managed_content;
// PLAN-656 review F-4: scrollable 六测量读回 operation（controller 注册表
// 预热/校正通道）。
pub mod scroll_state_reader;

// Plan 414 §8.2: headless layout testbench — `iced_test`-based bounds
// assertions (feature `iced_test dev 依赖（PLAN-018 T-03）`; see layout_tests.rs header).
#[cfg(test)]
mod layout_tests;
// PLAN-010 T8: terminal 组件像素级 headless 自动化(同款 iced_test 管线)。
#[cfg(test)]
mod terminal_pixel_tests;
// 014 直键入:terminal 键盘捕获 → 键入队列 → on_input 消息的集成轨。
#[cfg(test)]
mod p022_stack_click_tests;
mod terminal_input_tests;

pub use layout_collector::{BoundsMap, LayoutCollector};
pub(crate) use renderer::encode_payload;
pub use renderer::{
    last_input_text, run_app, run_app_devtools, run_app_with_task, run_app_with_task_devtools,
    run_app_with_title, run_desktop_fullscreen, run_desktop_with_options, run_native_iced_pixels,
    store_input_text, ComponentIced, DesktopOptions, IcedMessage, IntoIcedElement,
};
// PLAN-077 (auto-musk): `max-w-[N%]` 百分比上限委托 widget——layout 期按
// 父级 offered 宽度收窄 limits.max_width（iced Container::max_width 只收像素）。
pub mod max_width;
