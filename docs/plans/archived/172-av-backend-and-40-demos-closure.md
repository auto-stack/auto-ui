---
plan_id: PLAN-172
status: archived
feature_name: AV backend 共性、外部 Rust 后端混合桥与 40 项 Demo 收口
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 2
current_step: 6
total_steps: 6
depends_on: [PLAN-160]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-172 AV backend 共性、外部 Rust 后端混合桥与 40 项 Demo 收口

## 0. 变更摘要

2026-12-10 r2。在 `auto-ui` 与 `auto-lang` 主干基础上完成所有 **40/40 AutoUI 示例（`demo/*`）+ `host-gallery/widgets-gallery` = 41/42 SHOT（`exit=0`）** 实窗截图闭环；`app/os-config` 暴露为混合后端仓库缺口（`auto-os-config-back` 仅注册 17/54 端点，且 `auto/src/back/api.at` 仍依赖 `any`/`json.get`/`Term.engine_*` 等旧 VM 语法），已在 `av_backend` 侧打通混合桥回退路径并明确转交 `PLAN-173` 在 `auto-os` 侧补齐。

- 主干合入提交：`auto-lang@8437af87b4`（特性提交 `08ed327e4f`），`auto-ui@3f1370c5`（特性提交 `3de07572`）。

## 1. 执行步骤

- [x] T-01 建立 PLAN-172 文档与隔离工作树（`.wt/plan-172/{auto-ui,auto-lang,auto-man}`）。
- [x] T-02 修复 `demo/ace-hello-minimal`（`auto-lang` `live_view.rs` 放行现代 `node` 入口根组件 checked view）。
- [x] T-03 修复外部 Rust `cdylib` 混合后端桥（`av_backend::spawn_external_bridge` 跳过未迁完的旧 `.at` 阻断，仅在请求未命中 `host_call` 时回退 AV `Backend`）。
- [x] T-04 修复 `av_backend` 与 `auto-lang` 共性及 12 项 Demo 后端兼容：
  - `auto-lang`：`lower_checked_age_package` 补齐模块全局初始化链 `append_checked_module_inits`（修复 `015`/`017`/`018`/`019`/`021`/`022`/`023` 首屏 `dyn-pack`/`list`/`DynTypeMismatch` 运行时 500），`lazy.rs` 清理增量句柄重复 `init`，缓存版本升至 `ace.widget-program-cache/v5`。
  - `auto-ui`：顶层 `use` 提升、`ResponseKind::Stream` 501 放行、`ParamSource::Meta` 绑定、`fs`/`sys`/`image` 宿主原语、`api <-> db` 共享 `types` 拆分、11 项 Demo `db.at`/`api.at`/`directory_index.at` 语法兼容。
- [x] T-05 修复 `demo/041-auto-edit` 惰性处理器 UI 阻塞（`item_tree.rs` 识别 `ui.focus`/`router.*` 并传递 `view_data_overrides`；`widget_lists.rs`/`binding.rs` 保留 `AgeStoreImports` 与 `WidgetList` 重投影；`age_component.rs` 按 `span.start` 顺序插回提升字段；冷启 4.08s / 热启 4.19s，`frames_rendered = 4`，`errors = []`）。
- [x] T-06 运行单元与集成测试，使用 `--release` 统一工具链完成 42 项截图回归并逐项视觉核验，复审合入、归档并清理工作树。

## 2. 验收结果

### 单测与集成测试
- `cargo test -j 4 -p ace-av plan118_join`：4 passed, 0 failed（含 `plan172_entry_node_view_is_emitted_for_the_live_root`、`plan172_widget_runtime_runs_sibling_module_global_inits`）。
- `cargo test -j 4 -p ace-av live_session::lazy`：10 passed, 0 failed。
- `cargo test -j 4 -p ace-core --lib`：183 passed, 0 failed, 1 ignored。
- `cargo test -j 4 -p auto-ui-runtime --features ace-bridge --test av_backend -- --nocapture`：4 passed, 0 failed（12 项 Demo 后端加载且 `013`/`015`/`017`/`018`/`019`/`021`/`022`/`023` 首屏 GET 路由实测返回有效 JSON；含 `ParamSource::Meta` 与混合桥回归）。

### `--release` 实窗截图回归（`plan-172`）
- 复测清单：`D:\autostack\plan-artifacts\plan-172\auto-ui\results.csv`（与 `results.json`）。
- 汇总：**41/42 SHOT**
  - `demo/*`：**40/40 SHOT**（`001`..`041` 与 `ace-*`/`remote-frame-e2e-*` 全数 `exit=0`；已逐张视觉核验 14 项新修示例，均正确渲染业务界面与种子数据）。
  - `host-gallery/widgets-gallery`：**SHOT**（`exit=0`，侧栏导航正常渲染；页面内容区 `app::index: module is missing` 属 `auto-os` 上游未实现路由）。
  - `app/os-config`：**FAIL**（`HTTP 404: external backend has no host call for modulesCount` —— 因其 `auto/src/back/api.at` 含旧 VM 语法导致 AV 回退跳过，而 `auto-os-config-back` 仅注册 17/54 个 `#[api]` 端点；转交 `PLAN-173` 在 `auto-os` 侧完成迁移与 29+1 应用全面收口）。
