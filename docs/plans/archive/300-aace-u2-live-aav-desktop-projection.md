---
roadmap_id: AACE-U2
plan_id: PLAN-300
status: archived
feature_name: aace-u2-live-aav-desktop-projection
author: [Antigravity]
created_at: 2026-12-31
updated_at: 2026-12-31
plan_revision: 1
lead_repo: auto-ui
depends_on: [UI-299, OS-PLAN-157-Phase1]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui/runtime, auto-ui/tools]
current_step: 4
total_steps: 4
---

# PLAN-300（AACE-U2）· 零 RACE `ui980` 直连宿主投影、AACE AAV 实时窗口交互闭环与复审加固

> 架构依据：[AutoOS Design 17](../../../../auto-os/docs/design/17-aace-desktop-parity.md) · [AACE 桌面齐平路线图 §4](../../../../auto-os/docs/roadmaps/autoos-aace-desktop-parity.md) · [UI-299 报告](../reports/plan-299.md) · [UI-299 复审](../reviews/plan-299.md)

---

## 0. 变更摘要

- **定位**：在 `UI-299`（纯 Auto `AaceAavEngine`）之上打通**真实桌面窗口生命周期（open → 初始文本/状态渲染 → 按钮点击入队 → `step()` 派发至纯 Auto `bin/aav age-dispatch` → 实时文本叶刷新 → close）**，且全程跳过 RACE `install_ui980_lane` / `av_call`（直连进程内 `hook_open` / `hook_apply_*` / `hook_poll_event` / `hook_close`），并收口 `UI-299` 复审加固建议。
- **基线**：`auto-ui@f7676b6b`（`master`），只读依赖 `auto-lang@8fa5460e5f`（`v0.6-M8.5`）及冻结离线 SDK `plan-artifacts/plan-1526/sdk-v1`。
- **本轮不做什么**：不改动 `auto-lang`（`AACE-L1` 负责反引号 f-string、`text` 换行与 `pub theme`）；不切换默认 `rust`（RACE）轨；不写 `.autoos/specs.json`。

---

## 1. 方案设计

1. **`AaceAavEngine` 文本叶投影与 `UI-299` 复审加固（`crates/auto-ui-runtime/src/ui/aace_aav_engine.rs`）**：
   - 从组件 `view` 块提取文本叶模板（`text f"Counter: ${.count}" {}` / `text "..." {}`），提供 `render_texts(identity)` 与 `render_texts_from_state(state)`，并在 `dispatch_bridge` 返回 `Some(rendered_texts)`。
   - **复审加固 #1**：`mount()` 在调用 `sync_all_instances()` 前快照 `self.instances` 与 `self.next_generation`，失败时原子回滚。
   - **复审加固 #2**：`parse_widget_hir` 以 `intrinsic ... { symbol: "module.global.get:..." }` 声明序交叉校验并重排 `globals`，防止未来 HIR 初始化函数重排导致 cell 错位。
2. **零 RACE `av_call` 宿主直连路径与 `NodeDesktopBridge::load_aace_aav`（`crates/auto-ui-runtime/src/ui/ace_node_desktop.rs` + `src/lib.rs`）**：
   - 新增 `NodeDesktopBridge::is_aace_aav()`，将全文件全部 6 处 `av_call(...)`（`open_lane`、`apply_initial_snapshot`、`apply_value`、`step_inner` poll、`refresh_texts`、`close`）在 `AaceAav` 轨直连进程内 `hook_open` / `hook_apply_*` / `hook_poll_event` / `hook_close`，**零 `install_ui980_lane()`、零 RACE `ace_av` 执行**。
   - 新增 `NodeDesktopBridge::load_aace_aav(sdk, entry_path, cache_dir, instances)`：先经 `AaceAavEngine::compile_with_validated_sdk` + `mount` 产生权威初值与文本叶，再仅用视图结构投影构造 `ViewShape` 按钮与布局，挂接 `BridgeEngine::AaceAav`。
   - 暴露 `auto_ui_runtime::run_ace_node_desktop_aace_aav_entry` 并在 `auto-ui-tools/src/run_vm.rs` 接线，使 `AUTO_UI_IMPL=auto && AUTO_UI_ENGINE=ace` 真正进入共享/独立桌面窗循环（保留 `AUTO_UI_AACE_HEADLESS_VERIFY=1` 无头快检通道）。

---

## 2. 验收标准（AC）

- **AC-01（文本渲染与复审加固）**：`AaceAavEngine` 准确插值 `Counter: ${.count}`；`parse_widget_hir` 按 `module.global.get` 序对齐全局 cell；`mount` 失败原子回滚。
- **AC-02（零 `av_call` 实时桥接闭环）**：在冻结 `m8.aace-sdk/1` 下，`NodeDesktopBridge::load_aace_aav` 完成 `open()` → 初始 `host_session_display` 断言 `["Counter: 0"]` → 推送点击事件并 `step()` 执行 `Inc`×2、`ToggleMode`、`UseSolarized`、`Reset` → `host_session_display` 实时刷新 `"Counter: 1"` → `"Counter: 2"` → `"Counter: 0"`，`engine_name == "aace-aav"`，`race_invocations == 0`，`LIVE_ALLOCS == 0`，`close()` 干净释放，且全过程零 `av_call` 触发。
- **AC-03（`run_vm` 双轨与耗时红线）**：`run_vm` 在 `AUTO_UI_IMPL=auto` × `ace` 接线至 `run_ace_node_desktop_aace_aav_entry`；全部新增用例 `<= 10.000s`，默认 `rust` 轨零回归。

---

## 3. 任务清单

- [x] **T-01**：扩展 `aace_aav_engine.rs`（视图文本叶插值、`mount` 原子回滚、`module.global.get` 序对齐）及单测。
- [x] **T-02**：在 `ace_node_desktop.rs` / `lib.rs` / `run_vm.rs` 实现 6 处 `av_call` 零 RACE 钩子直连、`NodeDesktopBridge::load_aace_aav`、`run_ace_node_desktop_aace_aav_entry` 与端到端实时桥接测试。
- [x] **T-03**：在 debug profile 下编译并实测全部新旧用例（含冻结 M8.5 SDK 实跑与逐例耗时 `<=10.000s`）。
- [x] **T-04**：独立终审（`auto-plan:review`）与合入归档（`auto-plan:merge`）。

### T-03 实测记录（debug / `CARGO_PROFILE_DEV_DEBUG=0`）

- 冻结 SDK：`/home/zpm/autostack/plan-artifacts/plan-1526/sdk-v1`（`sdk_digest=d44380cd6153ec87fdf639c87167789d76123bfc841b428973fe3e376fe51df9`）
- 预编译测试产物（供独立复审直接复跑免重编）：
  - `auto-ui-runtime`: `/home/zpm/autostack/plan-artifacts/plan-300/target-ui/debug/build/auto-ui-runtime/59bd81f27deff322/out/auto_ui_runtime-59bd81f27deff322`
  - `auto-ui-tools`: `/home/zpm/autostack/plan-artifacts/plan-300/target-ui/debug/build/auto-ui-tools/1a93e769d90a5464/out/auto_ui_tools-1a93e769d90a5464`
- 实测耗时（全部新增用例 `<= 2.50s`，远低于 `10.000s` 红线）：
  - `auto-ui-runtime` `plan300_*`（冻结 SDK 实跑：`open` → 初始文本 `Counter: 0` / `Theme: Auto` → 5 次真实点击 → `Counter: 1` → `Counter: 2` → `Theme: Solarized` → `Counter: 0` → `engine=="aace-aav"` → `race_invocations==0` → `LIVE_ALLOCS==0` → `close`）：2 passed in **2.39s**
  - `auto-ui-runtime` `plan300_*`（未设 `AUTO_AACE_SDK_ROOT` 优雅跳过）：2 passed in **0.00s**
  - `auto-ui-runtime` `plan299_*`（含文本模板提取/插值、重排 HIR globals 对齐、`mount()` 原子回滚）：2 passed in **2.50s**
  - `auto-ui-tools` `plan157_*`（4 例 fail-closed / 缓存隔离）：4 passed in **0.01s**
  - `auto-ui-tools` `plan299_*`（含 `run_vm` 无头实跑与主题解析）：2 passed in **2.23s**
  - `auto-ui-runtime` `concurrent_apply_hooks_write_to_calling_threads_session`（默认 `rust` 轨 TLS 钩子隔离）：1 passed in **0.00s**

---

## 4. 阶段交接记录

| 日期 | 阶段 | 计划版本 | 结论 | 下一步 | 说明 |
|---|---|---|---|---|---|
| 2026-12-31 | `new` | `PLAN-300 r1` | `pass` | `work` | 基于 `auto-ui@f7676b6b`（`UI-299` 已归档）立项，`.next-id` 推进至 `301`。 |
| 2026-12-31 | `work` | `PLAN-300 r1` | `execution_done` | `review` | T-01～T-03 全部实现并在冻结 M8.5 SDK 下零 RACE 实测通过（全部用例 `<=2.50s`），待独立终审。 |
| 2026-12-31 | `review (final)` | `PLAN-300 r1` | `final pass` (`reviewed`) | `merge` | 独立终审绑定实现提交 `f96e62113ca4c857981584c2ac3e7999c6768421`（基线 `f7676b6b`，冻结 SDK `d44380cd6153ec87...`），并同步抽查 `auto-os@693a74c3`。`AC-01`～`AC-03` 全部实证通过：全部新增与加固用例 `0.007s`～`2.475s`（均 `<=10.000s`），无 SDK 优雅跳过，默认 `rust` 轨与 `auto-os` 4 项 `p157_*` 全绿，零 `av_call`/零 `install_ui980_lane`/零 symlink/零 `specs.json` 写入。详见 [独立终审记录](../reviews/plan-300.md)。 |
| 2026-12-31 | `merge` | `PLAN-300 r1` | `archived` | `AACE-L1` | 已写入交付报告 `docs/reports/plan-300.md`、更新 `m3-linux-runtime-and-delivery.md §10` 并归档合入 `auto-ui/master`。 |
