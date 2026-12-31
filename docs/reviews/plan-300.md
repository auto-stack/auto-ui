# PLAN-300 独立终审记录（AACE-U2）

- **计划**：[PLAN-300（AACE-U2）· 零 RACE `ui980` 直连宿主投影、AACE AAV 实时窗口交互闭环与复审加固](../plans/300-aace-u2-live-aav-desktop-projection.md)（`plan_revision: 1`）
- **复审结论**：`final pass`（`review_scope: final`）
- **工作树与分支**：`/home/zpm/autostack/.wt/ui-300/auto-ui`（分支 `plan-300-dev`，基线 `f7676b6b`）
- **绑定实现提交（`reviewed_commit`）**：`f96e62113ca4c857981584c2ac3e7999c6768421`
- **附属抽查目标（`auto-os` PLAN-157 Phase 1 复审加固）**：`/home/zpm/autostack/.wt/os-157/auto-os`（分支 `plan-157-dev`，基线 `210ced1`，提交 `693a74c352d78234cf68c3b40f5fa1ad1787a753`）— **SPOT-CHECK PASS**
- **冻结只读依赖**：`auto-lang@8fa5460e5f`（只读，本计划未改动）；冻结离线 SDK `/home/zpm/autostack/plan-artifacts/plan-1526/sdk-v1`（`schema: m8.aace-sdk/1`，`sdk_version: 0.6.0-m8.1`，`sdk_digest: d44380cd6153ec87fdf639c87167789d76123bfc841b428973fe3e376fe51df9`）
- **复审日期**：2026-12-31
- **复审者与边界**：独立只读终审代理（会话 `a679d2df-e11c-4430-9927-6d38bc702211`），在同一已提交工作树完成全量 diff 审查、零 RACE / 零 `av_call` 审计、卫生与隔离检查、以及预构建 debug 测试二进制直跑与逐例计时验证（未改动任何代码文件；复审提交为纯文档提交）。

---

## 1. 基线冻结与卫生检查

| 检查项 | 实际观察 | 结论 |
|---|---|---|
| `auto-ui` 工作树洁净度 | `git rev-parse HEAD` = `f96e62113ca4c857981584c2ac3e7999c6768421`，`git status --short` 为空 | PASS |
| `auto-ui` 改动范围 | `f7676b6b..f96e6211` 共 6 个文件（`+985 / -112`）：`crates/auto-ui-runtime/src/lib.rs`、`aace_aav_engine.rs`、`ace_node_desktop.rs`、`crates/auto-ui-tools/src/run_vm.rs`、`docs/plans/.next-id`、PLAN-300 计划文档 | PASS |
| Symlink 检查 | `find /home/zpm/autostack/.wt/ui-300 -type l` 与 `find /home/zpm/autostack/plan-artifacts/plan-300 -type l` 均为空 | PASS |
| `.autoos/specs.json` 检查 | diff 中零 `specs.json` 写入 | PASS |
| 主检出隔离 | 未触碰 `/home/zpm/autostack/{auto-os,auto-ui,auto-lang}` 主检出；本计划仅只读消费冻结 `sdk-v1` | PASS |
| 预构建 debug 测试二进制时效 | `auto-ui` 改动源码最新 mtime 为 `13:23:23.943`（`aace_aav_engine.rs`）；`auto_ui_runtime-59bd81f27deff322` mtime `13:23:54.009`、`auto_ui_tools-1a93e769d90a5464` mtime `13:24:22.156`，均晚于全部源码修改；`auto-os` 改动源码最新 mtime 为 `13:15:57.229`，`ui_desktop-fa602db2fbe373b9` mtime `13:16:19.655`，均已绑定 HEAD 可直跑 | PASS |
| 机器占用检查 | 执行前巡检 `ps` 发现其他代理正在运行 `plan-1534` 与 `plan-160` 的 `cargo`/`rustc`；本次复审直接运行三份已绑定预构建 debug 测试二进制，未启动任何 `cargo` 构建，等待时间 `0.000s` | PASS |

---

## 2. 逐项验收标准与代码核验（AC-01 ～ AC-03）

| AC | 核验内容与证据路径 | 结果 |
|---|---|---|
| **AC-01（文本渲染与复审加固）** | `crates/auto-ui-runtime/src/ui/aace_aav_engine.rs` 新增 `extract_view_text_templates`、`interpolate_template`、`render_texts`、`render_texts_from_state`、`text_template_count`，并在 `dispatch_bridge` 中返回 `Some(rendered_texts)`；UTF-8 迭代按 `chars().next()` 安全推进。**UI-299 复审加固 #1**：`mount()` 在变更 `self.instances`/`self.next_generation` 前快照 `prev_instances` 与 `prev_gen`，`sync_all_instances()` 失败时完整回滚（由 `plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject` 缺失 `aav` 负例实证）。**UI-299 复审加固 #2**：`parse_widget_hir` 提取 `intrinsic ... { symbol: "module.global.get:<mangled>" }` 声明序并经 `decode_aac_global_field_name` 对齐 `globals`（含重排 HIR 回归单测）。 | PASS |
| **AC-02（零 `av_call` 实时桥接闭环）** | 全文件（11,745 行）审计 `crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`：全部 6 处业务调用点已收口至 7 个 `lane_*` 辅助函数（`lane_open`、`lane_apply_text`、`lane_apply_int`、`lane_apply_bool`、`lane_apply_str`、`lane_poll_event`、`lane_close`），`self.is_aace_aav()` 分支全部直连进程内 `hook_*`；无残留裸 `av_call(...)` 调用。`open_lane` 在 `is_aace_aav()` 时跳过 `install_ui980_lane()`；`can_dispatch_to_current_lane()` 在 `is_aace_aav()` 时不再要求 `provider_is_admitted(UI980_PROVIDER_NAME)`；`open_lane` 在 `view_items.is_empty() && text_leaf_count > 0` 时全可见并填充 `s.buttons`，与 `render_host_frame` 契合。冻结 `sdk-v1` 实跑 `plan300_node_desktop_bridge_aace_aav_open_click_refresh_close_zero_race` 验证 `open()` → 初始 `["Counter: 0", "Theme: Auto"]` → 5 次点击入队 + `step()` → 实时刷新 `"Counter: 1"` → `"Counter: 2"` → `"Theme: Solarized"` → `"Counter: 0"`、`engine == "aace-aav"`、`race_invocations == 0`、`live_allocs == 0`、`close_session()` 干净关闭且 `errors.is_empty()`，耗时 `2.463s`。 | PASS |
| **AC-03（`run_vm` 双轨与耗时红线）** | `crates/auto-ui-runtime/src/lib.rs` 暴露 `run_ace_node_desktop_aace_aav_entry`（`#[cfg(feature = "ace-bridge")]` 直连 `run_ace_node_desktop_aace_aav_ui`，无 feature 时 fail-closed 不回退 RACE）；`crates/auto-ui-tools/src/run_vm.rs` 保留 `AUTO_UI_AACE_HEADLESS_VERIFY=1` 无头校验通道，并将 `AUTO_UI_IMPL=auto` × `AUTO_UI_ENGINE=ace` 正式接线至 `run_ace_node_desktop_aace_aav_entry`（记录 `ace_impl="auto"`, `race_invocations=0`；失败经 `wrap_aace_err` fail-closed）。全部新增用例 `0.010s`～`2.463s`（均 `<= 10.000s`）；未设 `AUTO_AACE_SDK_ROOT` 时优雅跳过不 panic；默认 `rust` 轨 `concurrent_apply_hooks_write_to_calling_threads_session`（`0.009s`）与 12 个 `plan146_package_entry_tests`（`0.032s`）零回归。 | PASS |

---

## 3. 附属抽查：`auto-os` PLAN-157 Phase 1 复审加固（`693a74c3`）

- **目标**：`/home/zpm/autostack/.wt/os-157/auto-os`（分支 `plan-157-dev`，提交 `693a74c352d78234cf68c3b40f5fa1ad1787a753`，工作区干净）。
- **代码核验**：
  1. **Note #2（`rel_path` 强制校验）**：`host/desktop/src/ace_host.rs` `VerifiedAaceCandidate::verify` 遍历 5 个工具条目时将候选清单 `aace.tools.<key>.rel_path` 与 `validated.manifest.tools.<key>.rel_path` 严格比对，不符即以 `aace.sdk/rel-path-mismatch` fail-closed 拒绝，不回落 RACE。单测恢复 `bin/aav` 字节使 SDK 校验通过后，再篡改候选清单 `rel_path` 为 `../outside/evil-aav`，断言命中 `aace.sdk/rel-path-mismatch`。
  2. **Note #3（严格解析 `--aace-sdk-root`）**：新增 `resolve_optional_path_flag(args, flag)` 并在 `host/desktop/src/main.rs` 替换原先的 `flag_value(&args, "--aace-sdk-root")`，对裸 `--aace-sdk-root`、紧随 `--...` 或 `--aace-sdk-root=` 返回 `aace.cli/invalid-flag-value` fail-closed 拒收，避免静默遗漏 `aace` 段。
- **实测结果**：直跑预构建 `ui_desktop-fa602db2fbe373b9`，全部 4 项 `p157_*` 用例全绿（总计 `0.042s`，最慢 `0.023s`）。

---

## 4. 本次独立复审实测记录（debug/test profile，无重编）

**执行说明**：直接复用已绑定 HEAD 的预构建 debug 测试二进制逐例 `--exact` 执行，由 Python `time.perf_counter()` 实测壁钟耗时；本次会话构建与资源等待均为 `0.000s`。

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| `auto-ui-runtime` (`plan300_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 2 passed, 0 failed, 0 ignored (1730 filtered out each) | 0.000s (reused bound debug bin) | included | 2.473s (sum of 2 exact runs) | included | 2.473s |
| `auto-ui-runtime` (`plan300_*`, `AUTO_AACE_SDK_ROOT` unset) | 2 passed (live case cleanly skipped), 0 failed | 0.000s (reused bound debug bin) | included | 0.013s (sum of 2 exact runs) | included | 0.013s |
| `auto-ui-runtime` (`plan299_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 2 passed, 0 failed, 0 ignored | 0.000s (reused bound debug bin) | included | 2.484s (sum of 2 exact runs) | included | 2.484s |
| `auto-ui-runtime` (`concurrent_apply_hooks_write_to_calling_threads_session`, default `rust` track) | 1 passed, 0 failed, 0 ignored | 0.000s (reused bound debug bin) | included | 0.009s | included | 0.009s |
| `auto-ui-tools` (`plan157_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 4 passed, 0 failed, 0 ignored | 0.000s (reused bound debug bin) | included | 0.037s (sum of 4 exact runs) | included | 0.037s |
| `auto-ui-tools` (`plan299_*`, `AUTO_AACE_SDK_ROOT=sdk-v1`) | 2 passed, 0 failed, 0 ignored | 0.000s (reused bound debug bin) | included | 2.246s (sum of 2 exact runs) | included | 2.246s |
| `auto-ui-tools` (`plan146_package_entry_tests::` `--skip plan157 --skip plan299`, default `rust` track) | 12 passed, 0 failed, 0 ignored (285 filtered out) | 0.000s (reused bound debug bin) | included | 0.032s | included | 0.032s |
| `auto-os` `os-desktop` (`p157_*`, spot-check `@693a74c`) | 4 passed, 0 failed, 0 ignored | 0.000s (reused bound debug bin) | included | 0.042s (sum of 4 exact runs) | included | 0.042s |

### 新增与加固用例逐例实测明细（`<= 10.000s` 门禁）

| Case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
|---|---|---|---|---|
| `auto-ui-runtime :: ui::ace_node_desktop::ui980_tls_isolation_tests::plan300_extract_aace_view_descriptor_parses_single_and_multiline_buttons` | `extract_aace_view_descriptor` 解析单行与多行 `button` 标签及 `onclick` 消息名（带/不带前导 `.`）与顶层 widget 名 | debug test bin (`--exact`) | 0.010s | PASS (`<= 10.000s`) |
| `auto-ui-runtime :: ui::ace_node_desktop::ui980_tls_isolation_tests::plan300_node_desktop_bridge_aace_aav_open_click_refresh_close_zero_race` | 冻结 `sdk-v1` 上 `NodeDesktopBridge::load_aace_aav` → `open()` → 初始文本/状态 → 5 次点击入队与 `step()` 实时文本刷新 → `engine=="aace-aav"`、`race_invocations==0`、`live_allocs==0`、`close_session()` 干净释放（零 `av_call` / 零 `install_ui980_lane`） | debug test bin (`--exact`) | 2.463s | PASS (`<= 10.000s`) |
| `auto-ui-runtime :: ui::ace_node_desktop::ui980_tls_isolation_tests::plan300_node_desktop_bridge_aace_aav_open_click_refresh_close_zero_race` (`AUTO_AACE_SDK_ROOT` unset) | 环境变量未设置时优雅跳过不 panic（打印 skip 提示并 PASS） | debug test bin (`--exact`) | 0.007s | PASS (`<= 10.000s`) |
| `auto-ui-runtime :: ui::aace_aav_engine::tests::plan299_decode_hir_and_on_handlers_match_counter_shape` | 新增 `extract_view_text_templates`、`interpolate_template` 及重排 HIR `module.global.get:` 对齐校验 | debug test bin (`--exact`) | 0.009s | PASS (`<= 10.000s`) |
| `auto-ui-runtime :: ui::aace_aav_engine::tests::plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject` | 6 事件 Counter 闭环 + 新增 `mount()` 缺失 `aav` 失败原子回滚 `instances`/`next_generation` | debug test bin (`--exact`) | 2.475s | PASS (`<= 10.000s`) |
| `auto-ui-runtime :: ui::ace_node_desktop::ui980_tls_isolation_tests::concurrent_apply_hooks_write_to_calling_threads_session` | 默认 `rust` 轨多线程 TLS 钩子隔离无回归 | debug test bin (`--exact`) | 0.009s | PASS (`<= 10.000s`) |
| `auto-ui-tools :: run_vm::plan146_package_entry_tests::plan157_*` (4 cases) | `0.016s`, `0.006s`, `0.008s`, `0.007s`（fail-closed 与缓存隔离） | debug test bin (`--exact`) | 0.037s total | PASS (`<= 10.000s`) |
| `auto-ui-tools :: run_vm::plan146_package_entry_tests::plan299_*` (2 cases) | `0.008s`（主题解析）+ `2.238s`（`run_vm` 无头实跑零 RACE 轨迹） | debug test bin (`--exact`) | 2.246s total | PASS (`<= 10.000s`) |
| `auto-os :: ace_host::tests::p157_*` (4 cases, `@693a74c`) | `0.023s`, `0.004s`, `0.002s`, `0.013s`（含 `rel_path` 篡改拒收与裸 `--aace-sdk-root` 拒收） | debug test bin (`--exact`) | 0.042s total | PASS (`<= 10.000s`) |

---

## 5. 冻结文档变更（SD Delta）与待合入收口项

- **SD Delta**：无对外规范变更（`supersedes_spec_components: []`、`new_spec_components: []`、`touched_goals: []`）。默认 `rust`（RACE）轨契约保持不变；`AUTO_UI_IMPL=auto` × `AUTO_UI_ENGINE=ace` 显式选入轨现已完整接入零 RACE `NodeDesktopBridge::load_aace_aav` 与进程内 `hook_*` 投影。
- **待合入收口项（Merge 拥有）**：
  1. 将 `plan-300-dev` 合入 `auto-ui` 主分支，写交付报告并归档 `PLAN-300`（勾选 `T-04`），清理 `/home/zpm/autostack/.wt/ui-300/auto-ui` 工作树。
  2. 在 `auto-os` 侧按节奏收口 `plan-157-dev`（含本次抽查通过的 `693a74c3`）并更新路线图 `AACE-U2` 状态。

---

## 6. 非阻塞后续加固注记（Wave 2 / 后续切片可参考）

1. **统一 `view` 块轻扫描器的语法与引号感知**：`extract_aace_view_descriptor`（`ace_node_desktop.rs:9804`）已支持 `fn view` / `view ` / `view{`，而 `extract_view_text_templates`（`aace_aav_engine.rs:653`）目前仅匹配 `view {` 且未对字符串字面量内的 `{`/`}`/`//` 做引号跳过。后续接入更丰富组件文本（如 URL `http://...` 或含花括号文本）或 `fn view() {` 时，建议合并为单一引号感知的轻扫描器（或直接消费纯 Auto AACE 编译产物导出的视图描述符）。
2. **`extract_aace_view_descriptor` 首声明提前退出条件**：`ace_node_desktop.rs:9784` 使用 `if node_name != fallback_name { break; }`，当文件 stem 恰与顶层 widget 同名（例如 `App.at` 声明 `widget App`）时会继续扫描后续行；建议改为显式 `found_name: bool` 标志提前退出。
3. **`auto-ui-tools` 窗体路径直接单测与 `aace.ui/theme-dsl-unsupported` 固化**：当前 `plan299_*` 覆盖了 `AUTO_UI_AACE_HEADLESS_VERIFY=1` 路径，桌面桥接闭环由 `auto-ui-runtime` 的 `plan300_*` 实证；后续可在 `auto-ui-tools` 补充一条带脚本/无显示环境或 `pub theme` 诊断映射的专项回归用例。
4. **`auto-os` `resolve_optional_path_flag` 重复旗标行为**：当前在首次匹配即返回（与既有 `resolve_impl_from_args` 一致），若后续 CLI 需严格校验重复传参（例如 `--aace-sdk-root /ok --aace-sdk-root`），可在 Wave 2 统一升级为扫描全部参数并拒绝重复或尾部裸旗标。
