---
roadmap_id: AACE-U1
plan_id: PLAN-299
status: archived
feature_name: aace-u1-pure-auto-aav-engine-and-theme-resolution
author: [Antigravity]
created_at: 2026-12-31
updated_at: 2026-12-31
plan_revision: 1
lead_repo: auto-ui
depends_on: [OS-PLAN-157-Phase1]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui/runtime, auto-ui/tools]
current_step: 4
total_steps: 4
---

# PLAN-299（AACE-U1）· 纯 Auto AACE AAV 组件执行引擎、主题包解析与双轨收口

> 架构依据：[AutoOS Design 17](../../../../../auto-os/docs/design/17-aace-desktop-parity.md) · [AACE 桌面齐平路线图 §4](../../../../../auto-os/docs/roadmaps/autoos-aace-desktop-parity.md) · [AutoUI M3 接入设计 §10](../../design/autoui/m3-linux-runtime-and-delivery.md#aace-desktop-parity) · [OS PLAN-157 阶段 1 复审](../../../../../auto-os/docs/reviews/plan-157-phase1.md)

---

## 0. 变更摘要

- **定位**：落地路线图 Wave 1.5 的 `auto-ui` 侧承接项 **`AACE-U1`**，利用冻结 `m8.aace-sdk/1` 已内置的纯 Auto 多实例组件执行器 `bin/aav age-dispatch`，为桌面共享窗口运行时建立**零 RACE 执行器、零泄漏（`LIVE_ALLOCS=0`）的纯 Auto AAV 组件引擎**，并补齐 `themes.themes` 主题包解析与 `PLAN-157` 阶段 1 复审非阻塞加固项。
- **基线**：`auto-ui@5a84e46b`（`master`），只读依赖 `auto-lang@8fa5460e5f`（`v0.6-M8.5`）及冻结离线 SDK `plan-artifacts/plan-1526/sdk-v1`（`d44380cd6153ec87...`）。
- **本轮不做什么**：不改动 `auto-lang`（`AACE-L1` 负责反引号 f-string、`text` 换行、`view` `for` 作用域与 `pub theme` 语法）；不切换默认 `rust`（RACE）轨；不写 `.autoos/specs.json`。

---

## 1. 背景与实证发现

在 `OS PLAN-157` 阶段 1 实测基础上进一步探针验证发现：
1. 冻结 `m8.aace-sdk/1` 的 `bin/aav` 已内置纯 Auto 多实例组件事件分发器 `aav age-dispatch <abc> <instances> <events-spec> [fuel]`（`aav/host/age_session.at`），支持 `init=<fn>`、`ev=<inst>:<handler>[:args]`、`cells=<indices>`，并保证原子回滚与 `LIVE_ALLOCS=0`。
2. 隔离 `002-counter` 的两处 `AACE-L1` 前端语法差异后，`sdk/bin/aac1053-compile.exe` 可直接将含 6 个事件与 `int`/`bool`/`str` 模型的完整 `widget App` 编译为 `1970B` `.abc`，并在 `sdk/bin/aav age-dispatch` 上实测通过 8 步事件序列（`INST_0=i32:2,bool:true,str:Solarized`, `STEPS=50`, `LIVE_ALLOCS=0`）。
3. `auto-ui-runtime` 与 `auto-ui-tools` 尚未封装消费该纯 Auto `aav age-dispatch` 的 `BridgeEngine` 实现，也尚未解析 `use themes.themes: ...` 主题包依赖及修补 `run_vm.rs:613` 相对单文件空父目录边界。

---

## 2. 边界与约束

- **工作树隔离**：`/home/zpm/autostack/.wt/ui-299/auto-ui`（分支 `plan-299-dev`），制品目录 `/home/zpm/autostack/plan-artifacts/plan-299/`，零 symlink。
- **默认零回归**：`AUTO_UI_IMPL` 缺省或为 `rust` 时不构造 `AaceAavEngine`，零 SDK 探测。
- **零 RACE 执行保证**：`AaceAavEngine` 所有编译、初始化与事件派发只调用经 `validate_sdk_manifest` 校验的 `sdk/bin/aac1053-compile.exe` 与 `sdk/bin/aav`（`env_clear()` 隔离），严禁调用 `ace_av`/`ace_core` 执行业务逻辑，`race_invocations() == 0`。
- **测试纪律**：新增单测均在 debug/test profile 下 `<= 10.000s`，无隐式编译。

---

## 3. 方案设计

### 3.1 `crates/auto-ui-runtime/src/ui/aace_aav_engine.rs`（`AaceAavEngine`）
- **SDK 校验与编译**：调用 `auto_host_runtime::aace_cli::validate_sdk_manifest(sdk_root)`；在隔离的 AACE 缓存目录运行 `aac1053-compile.exe`（`AAC1047_HIR=verify` 获取完整 HIR 声明表；`AAC1047_HIR=mir` + `AAC1055_ABC` 生成 `.abc` 字节码）。
- **HIR 声明与处理器映射**：
  - 从 verified HIR 解析 `function d<id> ... { name: "__aac_init_<mangled>_<field>" }` 与 `intrinsic ... { symbol: "module.global.get:<mangled>_<field>" }`，确定每个模型字段名与 cell 索引的映射关系；
  - 解析 `function d<id> ... { name: "__age_handler_<id>" }` 并按源文件中 `on { .Msg -> ... }` 声明顺序关联语义消息名（同时支持直接按 ABC 符号名 `d<id>` 派发，供受检桥接精确寻址）。
- **多实例纯 Auto 执行**：
  - `mount(identity)` 为每个实例维护确定性事件历史；每次 `mount` / `dispatch(identity, msg)` 以 `env_clear()` 调用 `sdk/bin/aav age-dispatch <abc> <instances> <spec> <fuel>`。
  - 严格校验 `STATUS=OK`、`CODE=ok`、`LIVE_ALLOCS=0` 及 stderr `MN-COLL` 零泄漏（`live=0`/`bytes=0`/`invalid=0`）；解析 `INST_<idx>=<type>:<val>,...` 回填 `Vec<(String, AceStateValue)>`。
  - 遇到未知消息或 trap 时保持原状态不变（原子保旧）并返回具名错误。

### 3.2 `BridgeEngine::AaceAav` + `run_vm.rs` 主题包解析与阶段 1 非阻塞收口
- 在 `crates/auto-ui-runtime/src/ui/ace_node_desktop.rs` 为 `BridgeEngine` 增加跨平台变体 `AaceAav(super::aace_aav_engine::AaceAavEngine)`（不限 `#[cfg(windows)]`），实现 `mount` / `read_all` / `dispatch` 委托。
- 在 `crates/auto-ui-tools/src/run_vm.rs`：
  - 新增 `discover_aace_theme_package(entry)`：解析 `use themes.themes:` 或祖先目录 `pac.at` / `packages/themes/themes.at`，将官方主题包定位并给出准确诊断（当冻结 SDK 暂不支持 `pub theme` 顶层声明时返回明确 `aace.ui/theme-dsl-unsupported:`，不再误报通用模块缺失）。
  - 在 `execute_aace_desktop_entry` 中：修复 `entry.parent()` 空路径（`"app.at"` → `"."`）；当 `AUTO_UI_ENGINE=ace` 且 `aac1053-compile.exe` 验编通过时，直接交由 `AaceAavEngine::compile_and_mount` 在纯 Auto `bin/aav age-dispatch` 上完成初始化验证，并将 `aav_steps`、`aav_live_allocs=0`、`race_invocations=0` 写入 `AUTO_UI_ACE_ENTRY_TRACE`！

---

## 4. 验收标准（AC）

- **AC-01（纯 Auto AAV 引擎闭环）**：`AaceAavEngine` 在冻结 `m8.aace-sdk/1` 上真实编译并执行 6 事件 Counter 组件（`Inc`×3、`Dec`、`UseSolarized`、`ToggleMode` → `count=2, dark_mode=true, theme_name="Solarized"`；`Reset` → `count=0`），`LIVE_ALLOCS == 0`、`race_invocations == 0`。
- **AC-02（原子保旧与 Fail-Closed）**：未知消息名、篡改 SDK、空相对路径文件名均 fail-closed 拒收且不破坏已有实例状态、不回落 RACE。
- **AC-03（主题包解析与 `run_vm` 接线）**：`discover_aace_theme_package` 准确解析 `002-counter` 所需的 `packages/themes/themes.at`；`run_vm.rs` 在 `AUTO_UI_IMPL=auto` + `AUTO_UI_ENGINE=ace` 下对 AACE 可编组件真实驱动 `AaceAavEngine` 并产出 `race_invocations=0` 见证，对 `use themes.themes` 返回具名 `aace.ui/theme-dsl-unsupported`。
- **AC-04（耗时与默认零回归）**：全部新增单测（含冻结 SDK 实跑用例）均 `<= 10.000s`，默认 `rust` 路径零回归。

---

## 5. 任务清单

- [x] **T-01**：实现 `crates/auto-ui-runtime/src/ui/aace_aav_engine.rs`（`AaceAavEngine` 编译、HIR 映射、纯 Auto `aav age-dispatch` 执行与零泄漏校验）及单元测试。
- [x] **T-02**：在 `ace_node_desktop.rs` 接入 `BridgeEngine::AaceAav`，在 `auto-ui-tools/src/run_vm.rs` 实现 `discover_aace_theme_package`、修复空父目录边界、并将 `AUTO_UI_IMPL=auto && AUTO_UI_ENGINE=ace` 接线至 `AaceAavEngine`。
- [x] **T-03**：在 debug profile 下编译并实测全部单测与冻结 `m8.aace-sdk/1` 端到端 Counter 用例，记录逐例耗时（均 `<=10.000s`）。
- [x] **T-04**：独立复审（`auto-plan:review`）与合入归档（`auto-plan:merge`），并同步更新 `auto-os` 路线图状态。

---

## 6. 阶段交接记录

| 日期 | 阶段 | 计划版本 | 结论 | 下一步 | 说明 |
|---|---|---|---|---|---|
| 2026-12-31 | `new` | `PLAN-299 r1` | `pass` | `work` | 基于 `auto-ui@5a84e46b` 与 `OS PLAN-157` 阶段 1 复审结论立项，`.next-id` 推进至 `300`。 |
| 2026-12-31 | `work` | `PLAN-299 r1` | `pass` (`execution_done`) | `review`（独立终审） | 专树 `/home/zpm/autostack/.wt/ui-299/auto-ui`（`plan-299-dev`，基线 `5a84e46b`），只读依赖 `auto-lang@8fa5460e5f`、冻结 SDK `plan-artifacts/plan-1526/sdk-v1`（`d44380cd6153ec87...`）。`T-01`～`T-03` 全部完成，8 项单测与冻结 M8.5 SDK 实跑用例全绿（最慢 `3.93s` 墙钟 / `3.52s` 用例耗时，远低于 `10s` 红线）。 |
| 2026-12-31 | `review (final)` | `PLAN-299 r1` | `final pass` (`reviewed`) | `merge` | 独立终审绑定实现提交 `fdfd038bc741a72ba809af5c5269d105333fa425`（基线 `5a84e46b`，冻结 SDK `d44380cd6153ec87...`）。`AC-01`～`AC-04` 全部实证通过：4 个新增 `plan299_*` 用例 `0.007s`～`2.527s`（均 `<=10.000s`），无 SDK 干净跳过，4 个 `plan157_*` 与 12 个默认 `rust` 轨用例全绿，零 symlink / 零 `specs.json` 写入 / 零 RACE 调用。详见 [独立终审记录](../../reviews/plan-299.md)。 |
| 2026-12-31 | `merge` | `PLAN-299 r1` | `pass`（`archived`） | 清理 `.wt/ui-299` 并同步 `auto-os` 路线图 | 交付报告 [plan-299.md](../../reports/plan-299.md)、更新 M3 设计 §10、移入 `docs/plans/archive/` 并快进推送至 `auto-ui/master`；受保护清理专树 `.wt/ui-299`。 |

### 本阶段实测记录（2026-12-31，debug/test profile）

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| `auto-ui-runtime --features ace-bridge --lib` (`plan299_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 2/2 PASS（1728 filtered out） | 66.34s（增量 debug） | included | 3.53s | included | 4.36s |
| `auto-ui-tools --lib` (`plan299_*` + `plan157_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 6/6 PASS（296 filtered out） | 80.20s（增量 debug） | included | 2.19s | included | 4.81s |

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
|---|---|---|---|---|
| `ui::aace_aav_engine::tests::plan299_decode_hir_and_on_handlers_match_counter_shape` | HIR 全局初始化/处理器解析、`on` 映射、实例行解析与 `non_empty_parent("app.at") == "."` | cargo test (debug) | 0.43s (test 0.01s) | PASS (<=10s) |
| `ui::aace_aav_engine::tests::plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject` | 冻结 `m8.aace-sdk/1` 编译并纯 Auto `bin/aav age-dispatch` 跑 6 事件 Counter（`Inc`×3,`Dec`,`UseSolarized`,`ToggleMode` → `2,true,"Solarized"`，`NoSuchMsg` 原子保旧，`Reset` → `0`，`LIVE_ALLOCS=0`, `race_invocations=0`） | cargo test (debug) | 3.93s (test 3.52s) | PASS (<=10s) |
| `run_vm::...::plan299_discover_aace_theme_package_resolves_counter_themes_at` | `002-counter/src/front/app.at` 解析官方 `packages/themes/themes.at`，无主题导入返回 `None` | cargo test (debug) | 0.44s (test 0.00s) | PASS (<=10s) |
| `run_vm::...::plan299_live_frozen_sdk_run_vm_headless_aav_mount_records_zero_race` | `run_ace_entry_file` 在 `AUTO_UI_IMPL=auto`×`ace` 经冻结 SDK 编译挂载纯 Auto AAV 并落盘 `ace_impl="auto", race_invocations=0, stage="aace_aav_mounted"` | cargo test (debug) | 2.59s (test 2.18s) | PASS (<=10s) |
