//! auto-ui-runtime — UI 运行/renderer/宿主域（PLAN-814）。
//!
//! 从 auto-lang 迁入的 VM 渲染轨与桌面宿主栈：iced renderer、desktop
//! session/protocol、编辑器/终端/媒体 widget、host adapter 与宿主能力
//! provider 实现（T-04 迁移面）。
//!
//! 边界合同：依赖 SDK（auto-lang-core）与 UI compiler（auto-ui-compiler）；
//! 不被任一反向依赖。宿主能力装配（`install_ui_host_capabilities` 族）
//! 收敛到本 crate，SDK 零隐式 UI 装配。
//!
//! r3 §5.3 边界：本 crate **不**经 inventory 登记 UI 文法表或宿主安装器
//! （登记权归旧 auto-lang 兼容包与 auto-ui-compiler）；纯 SDK 缺席/显式
//! 拒绝语义不变。

// ── 模块树（PLAN-814 T-04 自 auto-lang 整体随迁；cfg 门原名保持） ──

pub mod linux_package;

// Plan 015: AutoUI Core (feature-gated)
pub mod ui;

// PLAN-804: 宿主 OS 能力适配层（vm core 与 ui renderer 门之外的第三
// 落点——首员 = ui-dialog 单门控的 OS 文件对话框）。
pub mod host_adapters;

// PLAN-1316: VM-free native HTTP/media/photo/sys-kill proxy host.
pub mod native_proxy;

// PLAN-285: In-process native terminal engine (`Term.engine_*`) and host shims.
pub mod native_term;

#[cfg(all(feature = "ace-bridge", test))]
// placeholder: ui_tests removed in PLAN-1316
const _PLAN_1316_UI_TESTS_RETIRED: () = ();

// ── 根再导出：旧 crate 根路径在 runtime 内保持（迁移引用零改写） ──

pub use auto_diagnostics::error::AutoResult;
pub use auto_ui_dialect::{UiParser as Parser};
// PLAN-841: use-module resolution moved with the UI-owned pipeline; old
// crate-root paths stay valid for in-crate consumers.
pub use auto_ui_compiler::ui_ast::{resolve_use_module, UseModuleResolution};

// Re-export UI types when feature is enabled（与旧 auto-lang 根面同集）
pub use ui::{
    view_to_vtree, App, AppResult, Component, Style, VNode, VNodeId, VNodeKind, VNodeProps, VTree,
    View, ViewBuilder,
};

pub use ui::{
    event_router::{DynamicMessage, EventContext, EventRouter, EventType},
};

pub use ui::iced::{ComponentIced, IntoIcedElement};

/// Used by CLI to decide whether to run on main thread for iced.
pub fn has_ui_keywords(code: &str) -> bool {
    for line in code.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("widget ") || trimmed.starts_with("widget{") {
            return true;
        }
        if trimmed.starts_with("node ") || trimmed.starts_with("node{") {
            return true;
        }
        if trimmed.starts_with("app ") || trimmed.starts_with("app{") {
            return true;
        }
    }
    false
}

// ── 宿主能力装配单点（原 auto-lang 实装随迁） ──
//
// UI 文法由调用方经 parse_domain 显式组合；本安装器只注册宿主 provider。

/// UI 宿主能力 provider 装配单点（frame/clipboard/scroll/terminal/
/// code-editor/dnd/dialog + autodown 引擎 + i18n lookup 钩子）。
///
/// PLAN-804: 两槽并入（2927/2928 + 2938）——本入口的门同时扩为
/// `any(ui, ui-dialog)`：dialog adapter 走 ui-dialog 单门控，**ui-dialog
/// only（无 ui）构建恢复迁移前高层对话框路径**（不把 OS 实现藏在 ui
/// renderer 门后）；dnd adapter 走 windows+native-dnd 双门控（模块本身
/// 在 ui 门内=三分），缺席槽=false/VMError 同旧。
/// PLAN-980 NATIVE：`AUTO_UI_ENGINE=ace` 的 run 通道入口（无条件编译——
/// feature 关闭时具名拒绝；开启时走 `ui::ace_native` 真窗）。旧 vm 通道不因
/// 本入口改变；出面外源由 ACE 面具名拒（不静默回退旧 VM）。
pub fn run_ace_native_entry(code: &str, path: &str) -> Result<String, String> {
    #[cfg(feature = "ace-bridge")]
    {
        crate::ui::ace_native::run_ace_native_ui(code, path)
            .map(|_| "ace native window closed".to_string())
    }
    #[cfg(not(feature = "ace-bridge"))]
    {
        let _ = (code, path);
        Err(
            "AUTO_UI_ENGINE=ace requires the ace-bridge feature (build auto-ui-runtime with              --features ace-bridge)"
                .to_string(),
        )
    }
}

/// PLAN-980 NATIVE r13：`AUTO_UI_ENGINE=ace` 的 MIN-A-UI 通用入口（无条件
/// 编译——feature 关闭时具名拒绝；开启时走 `ui::ace_node_desktop`：Node/
/// widget 兼容源 → AV→ui980 受检 FFI 实际 UI 更新 → Iced 真窗 + typed 事件
/// 回 AV）。r11 `run_ace_native_entry`（宿主直读快照面）保留给自己的测试。
pub fn run_ace_node_desktop_entry(code: &str, path: &str) -> Result<String, String> {
    run_ace_node_desktop_entry_with_access(code, path, None)
}

/// Run an ACE window with an optional file grant from the trusted application host.
pub fn run_ace_node_desktop_entry_with_access(
    code: &str,
    path: &str,
    access: Option<(&std::path::Path, auto_host_runtime::file_session::FileWritePermissions)>,
) -> Result<String, String> {
    #[cfg(feature = "ace-bridge")]
    {
        crate::ui::ace_node_desktop::run_ace_node_desktop_ui_with_access(code, path, 1, access)
            .map(|_| "ace node desktop window closed".to_string())
    }
    #[cfg(not(feature = "ace-bridge"))]
    {
        let _ = (code, path, access);
        Err(
            "AUTO_UI_ENGINE=ace requires the ace-bridge feature (build auto-ui-runtime with              --features ace-bridge)"
                .to_string(),
        )
    }
}

/// PLAN-300 (AACE-U2): Pure-Auto AACE AAV desktop window entry (`AUTO_UI_IMPL=auto`,
/// `AUTO_UI_ENGINE=ace`). Executes on verified `m8.aace-sdk/1` with ZERO RACE invocations.
pub fn run_ace_node_desktop_aace_aav_entry(
    sdk: auto_host_runtime::aace_cli::ValidatedAaceSdk,
    entry_path: &std::path::Path,
    cache_dir: &std::path::Path,
) -> Result<String, String> {
    #[cfg(feature = "ace-bridge")]
    {
        crate::ui::ace_node_desktop::run_ace_node_desktop_aace_aav_ui(
            sdk,
            entry_path,
            cache_dir,
            1,
        )
        .map(|_| "aace aav desktop window closed".to_string())
    }
    #[cfg(not(feature = "ace-bridge"))]
    {
        let _ = (sdk, entry_path, cache_dir);
        Err(
            "AUTO_UI_IMPL=auto AUTO_UI_ENGINE=ace requires the ace-bridge feature (build auto-ui-runtime with --features ace-bridge)"
                .to_string(),
        )
    }
}

/// PLAN-1134（T-03，G-01）：产品多单元入口——带兄弟单元的工程经 `load_app`
/// 装载（入口 + 兄弟单元 + store 预处理 + 后端契约），再跑同一真窗。
pub fn run_ace_node_desktop_app_entry_with_access(
    app_at: &std::path::Path,
    access: Option<(&std::path::Path, auto_host_runtime::file_session::FileWritePermissions)>,
) -> Result<String, String> {
    #[cfg(feature = "ace-bridge")]
    {
        crate::ui::ace_node_desktop::run_ace_node_desktop_app_ui_with_access(app_at, 1, access)
            .map(|_| "ace node desktop window closed".to_string())
    }
    #[cfg(not(feature = "ace-bridge"))]
    {
        let _ = (app_at, access);
        Err(
            "AUTO_UI_ENGINE=ace requires the ace-bridge feature (build auto-ui-runtime with              --features ace-bridge)"
                .to_string(),
        )
    }
}

pub fn install_ui_host_capabilities() {
    // PLAN-814: i18n lookup 钩子注册（原 shim_i18n_t 的 ui 直连边收口；
    // i18n_lookup 模块在 ui-interpreter 门——钩子注册随同门，R9-03 补齐）。
    auto_host_runtime::set_i18n_lookup_hook(crate::ui::i18n_lookup::lookup);
    {
        crate::ui::frame_provider::install_process_default();
        // PLAN-814 R3-04：autodown 文档引擎（feature 同 owner；SDK 侧
        // natives dispatch 槽未设时经宿主钩子回调至此注册）。
        #[cfg(feature = "autodown")]
        crate::ui::autodown_engine::install();
        crate::ui::clipboard_provider::install_process_default();
        #[cfg(windows)]
        crate::ui::clipboard_media_provider::install_process_default();
        crate::ui::scroll_host_provider::install_process_default();
        // PLAN-808: terminal 域 adapter（ui 单门控——引擎服务 + UI 输入/
        // 投影/menu/scroll/window/palette 接线恢复；34 native 全族）。
        crate::ui::terminal_provider::install_process_default();
        // PLAN-802: code editor host adapter（code-editor 单门控——editor
        // 注册表接线恢复，22 native 全族）。
        crate::ui::code_editor_provider::install_process_default();
        // PLAN-804: dnd adapter（委托 ui::native_dnd 既有
        // parse_payload_json + win32::start_drag；模块在 ui 门内，此处
        // 双门控即有效三分 windows ∧ native-dnd ∧ ui）。
        #[cfg(all(windows, feature = "native-dnd"))]
        crate::ui::dnd_host_provider::install_process_default();
    }
    // PLAN-804: dialog adapter（host_adapters 落点，ui-dialog 单门控——
    // 与 ui renderer 门无关，ui-dialog-only 形态同装）。
    crate::host_adapters::dialog::install_process_default();
}

/// 无 renderer 构建形态：纯 no-op 安装器（旧 auto-lang 同形——文法装配
/// 与钩子注册在旧兼容包侧完成，本 crate 无 UI 实现可装）。

// ── PLAN-900 T-03：SDK 装配钩子自注册（原 auto-lang facade 迁入） ──
//
// 旧 facade 在 install_ui_host_capabilities 里注册
// `auto_host_runtime::set_ui_host_install_hook` 并 inventory-submit
// UiCompatInstaller（plan814_sdk_hook_install / plan814_ui_compat_install）。
// 依赖方向反转后（facade 零 auto-ui 依赖），装配扇入单点归本 crate：
// SDK 旧公开入口（create_vm_from_source/abt、eval_config、execute 族等）
// 经钩子回调至此，本 crate 被链接即经 inventory 生效，语义与旧 facade
// 包装逐位一致（PLAN-779/785/790/794/802/804 装配合同保持）。
fn plan900_ui_compat_install() {
    // 与旧 facade plan814_ui_compat_install 逐位同语义：注册 SDK 钩子
    //（幂等 OnceLock）并立即装配——inventory 收集点被 SDK
    // install_ui_host_capabilities 迭代到时即生效，首轮直达调用不落空。
    auto_host_runtime::set_ui_host_install_hook(install_ui_host_capabilities);
    install_ui_host_capabilities();
}

inventory::submit!(auto_host_runtime::UiCompatInstaller(plan900_ui_compat_install));
