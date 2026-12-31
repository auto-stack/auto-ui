# PLAN-299 独立终审记录（AACE-U1）

- **计划**：[PLAN-299（AACE-U1）· 纯 Auto AACE AAV 组件执行引擎、主题包解析与双轨收口](../plans/299-aace-u1-pure-auto-aav-engine-and-theme-resolution.md)（`plan_revision: 1`）
- **复审结论**：`final pass`（`review_scope: final`）
- **工作树与分支**：`/home/zpm/autostack/.wt/ui-299/auto-ui`（分支 `plan-299-dev`，基线 `5a84e46b`）
- **绑定实现提交（`reviewed_commit`）**：`fdfd038bc741a72ba809af5c5269d105333fa425`
- **冻结只读依赖**：`auto-lang@8fa5460e5f`（只读，本计划未改动）；冻结离线 SDK `/home/zpm/autostack/plan-artifacts/plan-1526/sdk-v1`（`schema: m8.aace-sdk/1`，`sdk_version: 0.6.0-m8.1`，`sdk_digest: d44380cd6153ec87fdf639c87167789d76123bfc841b428973fe3e376fe51df9`）
- **复审日期**：2026-12-31
- **复审者与边界**：独立只读终审代理（会话 `a56642cf-8027-4fcc-afd2-e2fa701d6af6`），在同一已提交工作树完成全量 diff 审查、卫生与隔离检查、以及预构建 debug 测试二进制直跑与逐例计时验证（未改动任何代码文件；复审提交为纯文档提交）。

---

## 1. 基线冻结与卫生检查

| 检查项 | 实际观察 | 结论 |
|---|---|---|
| 工作树洁净度 | `git rev-parse HEAD` = `fdfd038bc741a72ba809af5c5269d105333fa425`，`git status --short` 为空 | PASS |
| 改动范围 | `5a84e46b..fdfd038b` 共 6 个文件（`+1212 / -13`）：`aace_aav_engine.rs`、`ace_node_desktop.rs`、`ui/mod.rs`、`run_vm.rs`、`docs/plans/.next-id`、PLAN-299 计划文档 | PASS |
| Symlink 检查 | `find . -maxdepth 4 -type l`（工作树）与 `find /home/zpm/autostack/plan-artifacts/plan-299 -type l` 均为空 | PASS |
| `.autoos/specs.json` 检查 | diff 中零 `specs.json` 写入 | PASS |
| `auto-lang` 隔离 | PLAN-299 diff 仅位于 `auto-ui`；`/home/zpm/autostack/auto-lang` 工作区虽存在其他并发计划（`auto-ape`、`1538`/`1539`）未提交改动，均与本计划无关；本计划仅只读消费冻结 `sdk-v1` | PASS |
| 预构建 debug 测试二进制时效 | 改动源码最新 mtime 为 `2026-12-31 11:54:17`（`ace_node_desktop.rs`）；`auto_ui_runtime-17d57ca6975bc663` mtime `11:55:21`、`auto_ui_tools-1c1a7be818b34ab8` mtime `11:56:41`，均晚于全部源码修改，可直接复用且无隐式编译 | PASS |
| 机器占用检查 | 执行前巡检 `ps` 发现其他代理正在 `auto-lang`（`lang-1533` / `1535`）运行 `cargo`/`rustc`；本次复审直接运行已绑定预构建 debug 测试二进制，未启动任何 `cargo` 构建，等待时间 `0.000s` | PASS |

---

## 2. 逐项验收标准与代码核验（AC-01 ～ AC-04）

| AC | 核验内容与证据路径 | 结果 |
|---|---|---|
| **AC-01（纯 Auto AAV 引擎闭环）** | `crates/auto-ui-runtime/src/ui/aace_aav_engine.rs` 仅依赖 `auto_host_runtime::aace_cli::validate_sdk_manifest` 与 `std::process::Command`，零调用 `ace_av` / `ace_core` / `AceStateEngine` / `PackageStateEngine`（`race_invocations() -> const 0`）。`run_aac_compile` 与 `sync_all_instances` 均使用 `env_clear()` 隔离执行，严格校验 `STATUS=OK`、`CODE=ok`、`REJECTED=0`、`LIVE_ALLOCS=0` 及 stderr `MN-COLL` 零泄漏。实跑 `plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject` 在冻结 `sdk-v1` 上完成 6 事件 Counter 闭环（`Inc`×3、`Dec`、`UseSolarized`、`ToggleMode` → `2, true, "Solarized"`；`Reset` → `0, true, "Solarized"`），耗时 `2.527s`。 | PASS |
| **AC-02（原子保旧与 Fail-Closed）** | `dispatch` 在未知消息时直接返回 `aace.aav/unknown-handler` 且不触碰实例状态；运行时失败/拒绝通过先解析全部 `INST_*` 行再写回 + 失败回滚 `events.pop()` 保证原子保旧。缺失/篡改/摘要不匹配 SDK 均经 `validate_sdk_manifest` 与 `AUTO_AACE_SDK_DIGEST` fail-closed 拒收（零 RACE 回退）。`non_empty_parent("app.at") == "."` 已接入 `aace_aav_engine.rs:136`、`run_vm.rs:492` 与 `run_vm.rs:751`，修复空父目录边界。 | PASS |
| **AC-03（主题包解析与 `run_vm` 接线）** | `BridgeEngine::AaceAav`（`ace_node_desktop.rs:86`）为跨平台变体（无 `#[cfg(windows)]` 门控），实现 `mount`/`read_all`/`dispatch` 并报告 `engine_name = "aace-aav"`。`discover_aace_theme_package`（`run_vm.rs:483`）准确解析 `002-counter/src/front/app.at` → `packages/themes/themes.at` 且对无主题导入返回 `None`。`execute_aace_desktop_entry` 在 `AUTO_UI_IMPL=auto` + `AUTO_UI_ENGINE=ace` 下驱动 `AaceAavEngine` 并在 `AUTO_UI_ACE_ENTRY_TRACE` 落盘 `ace_impl="auto"`、`race_invocations=0`、`stage="aace_aav_mounted"`。独立探针确认：含 `use themes.themes: Auto, Solarized` 的有效组件经冻结 `aac1053-compile.exe` 输出 `ERROR source.module-missing ...`，与 `run_vm.rs:715`/`781` 的 `aace.ui/theme-dsl-unsupported` 诊断映射一致。 | PASS |
| **AC-04（耗时与默认零回归）** | 全部 4 个新增 `plan299_*` 用例实测壁钟耗时 `0.007s`～`2.527s`（均 `<= 10.000s`，debug/test profile，无隐式编译）；未设 `AUTO_AACE_SDK_ROOT` 时 2 个 live SDK 用例均干净跳过不 panic（`0.006s`、`0.005s`）；4 个既有 `plan157_*` 用例全绿；`run_vm.rs:157-182` 默认 `AUTO_UI_IMPL` 缺省/`rust` 轨零 SDK 探测，12 个既有非 AACE `plan146_package_entry_tests` 用例全绿（`0.038s`）。 | PASS |

---

## 3. 本次独立复审实测记录（debug/test profile，无重编）

**执行说明**：直接使用提交 `fdfd038b` 对应的预构建 debug 测试二进制（`auto_ui_runtime-17d57ca6975bc663`、`auto_ui_tools-1c1a7be818b34ab8`）逐例 `--exact` 执行并由 `time.perf_counter()` 实测壁钟耗时。Preparation/build 为复用的已绑定预构建二进制（本次会话构建 `0.000s`），资源等待 `0.000s`。

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| `auto-ui-runtime` (`plan299_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 2 passed, 0 failed, 0 ignored (1728 filtered out) | 0.000s (reused bound debug bin) | included | 2.535s (sum of 2 exact runs) | included | 2.535s |
| `auto-ui-tools` (`plan299_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 2 passed, 0 failed, 0 ignored (296 filtered out) | 0.000s (reused bound debug bin) | included | 2.162s (sum of 2 exact runs) | included | 2.162s |
| `auto-ui-tools` (`plan157_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 4 passed, 0 failed, 0 ignored (296 filtered out) | 0.000s (reused bound debug bin) | included | 0.048s (sum of 4 exact runs) | included | 0.048s |
| `auto-ui-runtime` + `auto-ui-tools` (`plan299_live_frozen_sdk_*`, `AUTO_AACE_SDK_ROOT` unset) | 2 passed (clean skip, no panic), 0 failed | 0.000s (reused bound debug bin) | included | 0.011s (sum of 2 exact runs) | included | 0.011s |
| `auto-ui-tools` (`run_vm::plan146_package_entry_tests::` `--skip plan157 --skip plan299`, default `rust` track) | 12 passed, 0 failed, 0 ignored (285 filtered out) | 0.000s (reused bound debug bin) | included | 0.038s | included | 0.038s |

### 新增用例逐例实测明细（`<= 10.000s` 门禁）

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
|---|---|---|---|---|
| `ui::aace_aav_engine::tests::plan299_decode_hir_and_on_handlers_match_counter_shape` | HIR `__aac_init_*`/`__age_handler_*` 解码、`on` 处理器名提取、`INST_0` 行解析与 `non_empty_parent("app.at") == "."` | debug test bin (`--exact`) | 0.008s | PASS (`<= 10.000s`) |
| `ui::aace_aav_engine::tests::plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject` | 冻结 `m8.aace-sdk/1` 编译并经纯 Auto `bin/aav age-dispatch` 执行 6 事件 Counter（`Inc`×3,`Dec`,`UseSolarized`,`ToggleMode` → `2,true,"Solarized"`；`NoSuchMsg` 原子保旧；`Reset` → `0`；`LIVE_ALLOCS=0`, `race_invocations=0`） | debug test bin (`--exact`) | 2.527s | PASS (`<= 10.000s`) |
| `run_vm::plan146_package_entry_tests::plan299_discover_aace_theme_package_resolves_counter_themes_at` | `002-counter/src/front/app.at` 解析 `packages/themes/themes.at`；无主题导入返回 `None` | debug test bin (`--exact`) | 0.007s | PASS (`<= 10.000s`) |
| `run_vm::plan146_package_entry_tests::plan299_live_frozen_sdk_run_vm_headless_aav_mount_records_zero_race` | `run_ace_entry_file` 在 `AUTO_UI_IMPL=auto` × `AUTO_UI_ENGINE=ace` 下完成纯 Auto AAV 挂载并落盘 `ace_impl="auto"`, `race_invocations=0`, `stage="aace_aav_mounted"` | debug test bin (`--exact`) | 2.155s | PASS (`<= 10.000s`) |

### 既有回归用例逐例实测明细（`auto-ui-tools` `plan157_*`）

| Case ID | Actual elapsed seconds | Result |
|---|---|---|
| `run_vm::plan146_package_entry_tests::plan157_resolve_desktop_ace_impl_and_cache_disjointness` | 0.021s | PASS |
| `run_vm::plan146_package_entry_tests::plan157_auto_impl_fails_closed_without_sdk_and_records_zero_race_trace` | 0.009s | PASS |
| `run_vm::plan146_package_entry_tests::plan157_invalid_impl_env_fails_closed_with_zero_race_trace` | 0.008s | PASS |
| `run_vm::plan146_package_entry_tests::plan157_auto_impl_ac_lane_refuses_with_isolated_cache_and_zero_race` | 0.010s | PASS |

---

## 4. 冻结文档变更（SD Delta）与待合入收口项

- **SD Delta**：无对外规范变更（`supersedes_spec_components: []`、`new_spec_components: []`、`touched_goals: []`）。`AaceAavEngine` 与 `BridgeEngine::AaceAav` 均为 `AUTO_UI_IMPL=auto` 显式选入轨下的内部/可选实现，默认 `rust` 契约零变化。
- **待合入收口项（Merge 拥有）**：
  1. 将 `plan-299-dev` 合入 `auto-ui` 主分支并归档 `PLAN-299`（勾选 `T-04`）。
  2. 同步更新 `auto-os` 路线图（`AACE-U1` 状态），清理 `/home/zpm/autostack/.wt/ui-299/auto-ui` 工作树。

---

## 5. 非阻塞后续加固注记（Wave 2 / 后续切片可参考）

1. **`AaceAavEngine::mount` 失败回滚**：`dispatch` 在 `sync_all_instances` 失败时已回滚 `events.pop()`，而 `mount` 在调用 `sync_all_instances()?` 前先推入/清空了 `InstanceSlot`；后续重挂载场景可先快照旧 slot 并在失败时恢复。
2. **HIR `module.global.get` 索引显式校验**：当前 `parse_widget_hir` 依赖 `__aac_init_*` 声明顺序与 cell 索引一致（在 3 字段 Counter 实测中即使源码声明顺序与 HIR 顺序不同也完全匹配）；后续可同步解析 `module.global.get:<mangled>_<field>` 索引以抵御未来 HIR 重排。
3. **`parse_aav_instance_row` 字符串逗号边界**：当前按 `,` 分割 `INST_<idx>` 行，后续支持含逗号的任意字符串模型值时建议升级为转义或长度前缀编码。
4. **`aace.ui/theme-dsl-unsupported` 专项单测**：独立探针已实证 `use themes.themes: Auto, Solarized` 配合有效组件在冻结 SDK 下触发 `source.module-missing` 并映射到 `aace.ui/theme-dsl-unsupported`；后续可在 `run_vm.rs` 增加一条冻结 SDK 专项单测固化该分支。
5. **缓存 `.abc` 文件回收**：`aav-module-{stem}-{pid}-{seq}.abc` 在隔离缓存目录中按序列号落盘，Wave 2 可引入按源内容摘要复用或 `Drop` 清理策略。
