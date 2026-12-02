---
plan_id: PLAN-143
status: archived
completion_kind: delivered
feature_name: AutoScape 原生消费接口兼容
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-02
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: [PLAN-141]
supersedes_spec_components: [docs/specs/runtime/ase-m0-frame-consumption.md]
new_spec_components: []
touched_goals: []
---

# PLAN-143 AutoScape 原生消费接口兼容

## 0. 变更摘要

在包含 AutoUI 141 的主线恢复 AutoScape 独立构建所需的包视图和焦点公开接口。用真实 AutoScape 锁定构建与代表性用例证明接口可消费，交付给 AutoScape 017 T-03。

## 1. 目标

- AutoScape 使用包含 UI-141 的 AutoUI 提交及匹配的 AutoLang 等依赖，作为外部 crate 完成 Windows 锁定构建。
- 保留已选 guest 包视图的真实投影与消息转发。地址栏可读取实际焦点，Ctrl+L 聚焦并选中文本，过期的焦点请求在视图替换后失效。
- 验证 UI-141 受管身份门与正常服务路径。交付上游提交、配套依赖及锁文件依据。017 的桌面真实鼠标、正式下载交接、唯一任务及下载中心定位沿其原验收继续。

## 2. 架构方案

优先在 AutoUI 当前实现上延续 AutoLang 1138 与 AutoScape 已发布版本的可消费接口。guest 视图沿既有受检包投影，焦点异步操作沿当前 Iced 渲染器的代次保护与焦点事件。选取最小公开面并保持语义一致。有等价公开入口时，T-01 可选择经记录的外部迁移，范围限 AutoScape 对这些接口的调用，必须通过同一套行为验收。

## 3. 技术栈

Rust、`auto-ui-runtime` 的 `ace-bridge` 和默认 Iced 后端，Windows 独立 AutoScape 外壳，ACE/AGE 原生包。AutoUI 实施工作树拟用 `D:/autostack/.wt/ui-143/auto-ui` 和 `codex/plan-143-dev`。外部验证用同组独立 AutoScape 工作树和固定兄弟仓版本。已有 017 工作树留作其正式验收。计划材料拟存 `D:/autostack/plan-artifacts/auto-ui/plan-143/`。

## 4. 需求分析与背景调查

2026-12-02 用户转交 017 的编译回归与上游修复建议。AutoUI 承担公开接口修复，AutoScape 仅做兼容消费验证和依赖移交。用户已通过 `/goal 完成计划UI-143` 授权全链路执行（work、review、有界修复与 merge 交付）。正式 T-03 仍按 017 验收。

| 来源 | 已观察事实 |
|---|---|
| [AutoUI 141 交付](141-managed-autoget-service-identity.md) | AutoUI `56815f55` 和 AutoOS `c4cbf85d` 已交付身份核验。起草时 AutoUI 主线为 `bead68c4`；[UI-142](142-a2r-package-scene-values.md) 是另一条主线构建修复。 |
| Git 版本对照 | 旧 pin `b5874336` 不是 `56815f55` 的祖先。AutoLang 1112 对应的 AutoUI `a1ae5117` 引入 crate 内的包投影。AutoLang 1138 对应的 AutoUI `050d70bd` 将该投影和焦点请求构造公开给外部消费者。旧 pin 另包含地址栏的焦点查询、全选请求和渲染入口。当前差异来自换用主线组合，属于已发消费面的兼容落差。 |
| [017 T-03 工作记录](../../../../auto-scape/docs/plans/017-download-product-integration.md#8-执行步骤) | 017 分支 `d7aa133` 使用旧 AutoUI `b5874336`、AutoLang `c2dc31a5`，切到 UI-141 交付版后报告三处编译断点。报告中的 AutoLang `69f5f23ad0` 是 141 的验证组合。T-01 要为当前修复候选确认真实兄弟依赖和锁。 |
| [ASE 公共消费规范](../../specs/runtime/ase-m0-frame-consumption.md) · [AutoLang 1138](../../../../auto-lang/docs/plans/1138-autoscape-independent-app-migration.md) | 独立 AutoScape 直接消费已选 guest 包视图。AutoScape 的 `src/auto_shell.rs`、`src/browser_shell.rs` 调用 `selected_package_view`，后者还读取 `is_input_focused` 并为地址栏构造带全选的 `FocusRequest`。012 用例读取 `select_all()`，主线缺这个旧接口及 `with_select_all()`，只恢复构造函数仍不足。 |

## 5. 详细设计

| 调用面 | 兼容合同 |
|---|---|
| `ace_node_desktop::selected_package_view` | 外部宿主能嵌入当前选中 guest 的受检视图，消息沿现有 `NodeDesktopMsg` 路径转发给该会话。无已选包时返回空。保留当前包身份、选中状态和输入路由。 |
| `iced::focus_target::is_input_focused` | 外部宿主能读取目标输入的实际焦点。失焦、另一控件接管、关闭或切页后旧结果失效。T-01 评估当前焦点事件能否直接作为等价公开接缝。 |
| `component::FocusRequest` 与渲染器消费 | 外部宿主可创建按 frame epoch 保护的焦点请求，支持普通聚焦和聚焦后全选两种意图。保留 AutoScape 的 `with_select_all()` 和验证读取，或提供等价迁移。主线已有 `guarded_focus`、`guarded_select_all`，T-01 确认如何沿当前渲染器调用，窗口和 frame 生命周期内按现有入口执行。 |
| 交付组合 | 修复提交保有 141 的身份核验，锁与固定源码组合可复现。T-03 记录候选 AutoUI/AutoLang/AutoWeb/AutoDown 修订以及 AutoScape 使用方式，正式 pin 切换与桌面 T-03 留在 017 工作树。 |

### 规范增量

| delta_id | 操作 | 目标 | 交付后规则 | 理由 | 验收 |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/ase-m0-frame-consumption.md` | 记录独立 Windows 宿主消费已选包视图、焦点反馈、聚焦全选和代次保护的可用公开入口。 | 独立应用能够按公开合同升级宿主版本。 | AC-01–03 |

## 6. 测试设计

下列验证待执行。记录旧 pin、交付版和最终候选的仓库修订、Windows 目标、Cargo feature、锁与真实命令。在隔离工作树验证，测试数据和目标目录沿计划材料管理。

| 用例 | 验收 / 所有者 | 可观察结果 |
|---|---|---|
| V-01 外部编译 | AC-01 · T-01/T-03 | 以 AutoScape 017 的源码与可用兄弟依赖复现接口错误。最终候选在独立 AutoScape 运行 `cargo check --locked --all-targets` 通过，外部 crate 确实触及上述入口。若选公开替代，保留最小调用迁移及锁差异。 |
| V-02 真实包视图 | AC-02 · T-02/T-03 | 运行 `autoscape_auto_shell` 中原生 outlet 与 Todo 输入用例。选中 Todo 时可见包视图，真实输入事件到达所选会话并读回状态。切到 Gallery 或关页后视图撤出。通过视图与状态断言区分文本回退。 |
| V-03 焦点与全选 | AC-03 · T-02/T-03 | 运行 `autoscape_plan012_omnibox_focus_and_select`，并用当前 Iced 正常操作入口验证 Ctrl+L 后选区覆盖现有地址、一次输入替换整段。覆盖实际焦点切入与离开、普通聚焦、frame 过期操作无效。仅有 `req.select_all()` 标志或测试覆写的用例作为补充。 |
| V-04 141 回归 | AC-04 · T-03 | 从候选运行 `cargo test --locked -p auto-ui-runtime --features ace-bridge --test featurepack_daemon_hosting plan141_v -- --test-threads=1`。实际执行三例，确认受管 PID 投递、拒绝误投递与重启代次。作为宿主回归，017 的真实桌面交接单独取证。 |

## 7. 验收标准

- AC-01 · work。V-01 在外部 AutoScape crate 使用公开面完成受锁构建，候选与兄弟依赖可复现。
- AC-02 · work。V-02 从正常外壳入口验证当前 guest 的实际包视图和事件，切换或关闭后无旧视图残留。
- AC-03 · work。V-03 实证实际焦点、全选及过期操作，保留 Ctrl+L 的完整用户行为。
- AC-04 · work。V-04 通过，记录 017 可接用的上游版本、锁和恢复联验入口。
- AC-05 · review。独立核对外部复现与修复、生产视图和焦点路径、141 回归与 SD-01。
- AC-06 · merge。归档并沉淀公开合同，把交付引用写入 017 T-03。

## 8. 执行步骤

开始实施时，如当前工具提供任务列表，先登记以下 ID。

- [x] T-01 复现外部编译并冻结接口方案
  - owner_stage: work。用 017 分支和 UI-141 交付组合复核接口错误，检查全部外部调用与渲染器消费。确认 1138 公开面的最小回迁或可验的公开替代，固定修复候选的兄弟版本。绑定 AC-01。
  - 证据（2026-12-02）：在隔离工作树组 `D:/autostack/.wt/ui-143/` 固定候选组合：`auto-ui` 基线 `bead68c4`（含 UI-141 `56815f55`）、`auto-scape` `d7aa133`（017 HEAD）、`auto-lang` `6fafd595ab`（含 `69f5f23ad0`）、`auto-web` `5d97406`、`auto-down` `ab065c6`。
  - 复现：旧锁 `cargo check --offline --locked --all-targets` 报锁文件需新增 3 个依赖（`ace-session-host`、`auto-ace-session`、`auto-ape`）；`cargo check --offline --all-targets` 编过 `auto-lang-core` 与 `auto-ui-runtime` 后在 `auto-scape` 复现 6 处 lib 错误（`src/browser_shell.rs:1053` `E0425` 缺 `is_input_focused`、`src/auto_shell.rs:22` 与 `src/browser_shell.rs:37` `E0603` `selected_package_view` 私有、`src/browser_shell.rs:2152,4489` `E0624` `FocusRequest::new` 私有、`src/browser_shell.rs:2157` `E0599` 缺 `with_select_all`），另有测试 `tests/autoscape_plan012_omnibox_focus_and_select.rs:62` 调用 `req.select_all()`。日志：`D:/autostack/plan-artifacts/auto-ui/plan-143/t01-repro-errors.log`。
  - 冻结方案：最小公开面回迁（AutoScape 源码零修改）：(1) `ace_node_desktop::selected_package_view` 恢复 `pub`；(2) `component::FocusRequest` 恢复 `pub fn new`、`with_select_all`、`select_all`、`select_all_operation` 并在 `TickWrap::update` 串接 `operate(focus).chain(operate(select_all)).chain(RedrawAll)`；(3) `iced::focus_target` 恢复 `report_input_focus_status`/`is_input_focused`，由 `build_input_shape` 独立于 PLAN-132 `ring_outside` 上报实际 `Status::Focused`（并保留 `border-0` 聚焦边框宽 0），补齐帧投影未见输入时清旧焦点、`guarded_unfocus` 生效清焦点与 `TickWrap::drop` 关窗清焦点。
- [x] T-02 落地包视图与焦点兼容
  - owner_stage: work。依赖 T-01。沿 `ace_node_desktop.rs`、`component.rs`、`ui/iced/focus_target.rs` 与实际渲染入口实施，按 V-02/03 验证。绑定 AC-02/03。
  - 证据（2026-12-02，工作树 `D:/autostack/.wt/ui-143/auto-ui`，分支 `codex/plan-143-dev`，提交 `34ef5cb9` + `8f3bf058`）：
    - `crates/auto-ui-runtime/src/ui/ace_node_desktop.rs:1192`：`selected_package_view()` 恢复 `pub`。
    - `crates/auto-ui-runtime/src/ui/component.rs:190`：`FocusRequest` 新增 `select_all: bool`，公开 `FocusRequest::new`、`with_select_all`、`select_all`、`select_all_operation`。
    - `crates/auto-ui-runtime/src/ui/iced/focus_target.rs`：恢复 `report_input_focus_status` 与 `is_input_focused`，新增 `clear_input_focus`（由 `guarded_unfocus` 生效路径和 `TickWrap::drop` 调用）及 `with_input_focus_frame`/`note_input_projected`（单帧视图投影未见已聚焦输入框时立即清除旧焦点）。
    - `crates/auto-ui-runtime/src/ui/iced/renderer/style_widgets.rs` & `projection.rs` & `devtools.rs`：`build_input_shape` 统一 `derive_input_id_str` 并独立于 PLAN-132 `focus_ring_is_outside` 上报实际 `Status::Focused`、保留 `border-0` 聚焦边框宽 0；`ComponentIced::view_iced` 包裹 `with_input_focus_frame`；`TickWrap::update` 串接 `operate(focus).chain(operate(select_all)).chain(RedrawAll)`；`TickWrap::drop` 关窗清焦点。
    - 规范增量 SD-01 已在工作树更新 `docs/specs/runtime/ase-m0-frame-consumption.md`。
    - 新增永久测试（debug/test，rustc 1.98.0，全部 ≤10.000 s）：
      - `crates/auto-ui-runtime/src/ui/iced/renderer/devtools.rs`：`tick_wrap_drop_clears_reported_input_focus`（0.00s，通过）
      - `crates/auto-ui-runtime/tests/plan143_native_consumer_compat.rs`：4/4 通过（1.72s；外部 crate 真实 Iced `UserInterface` 管道：`Ctrl+L` 聚焦全选后单键替换原 URL、普通聚焦追加、过期 frame epoch 空操作、切入/接管/失焦/视图卸载清焦点、无会话 `selected_package_view().is_none()`）
      - `crates/auto-ui-runtime/tests/plan143_package_view_compat.rs`：1/1 通过（2.49s，消费预备 UI980 provider，零 rustc：`selected_package_view()` 真实交互控件投影区分文本回退、Todo `SetInput`/`AddTodo` 状态回读 `st_active_count` 3→4、切到 Gallery 撤出为 `None`、切回保留状态、关页撤出与资源 `(0,0,0)`）
- [x] T-03 运行外部构建和受管身份回归
  - owner_stage: work。依赖 T-02。完成 V-01 至 V-04，记录实际修订、锁、行为证据和 017 接续入口。绑定 AC-01–04。
  - 证据（2026-12-02，候选组合：`auto-ui` `8f3bf058`［基线 `bead68c4` 含 UI-141 `56815f55`］、`auto-scape` `d7aa133`［017 HEAD，源码零修改，仅 `Cargo.lock` 新增 3 个本地 crate：`ace-session-host`/`auto-ace-session`/`auto-ape`，SHA-256 `b40100df605f9b15318df9569b82e190a8a53a59a6c16374555b606a530f322b`］、`auto-lang` `6fafd595ab`、`auto-web` `5d97406`、`auto-down` `ab065c6`；目标 `x86_64-pc-windows-msvc`，debug/test，feature `ace-bridge` + 默认 `ui-iced`）：
    - **V-01 外部锁定构建**：`cd D:/autostack/.wt/ui-143/auto-scape && cargo check --offline --locked --all-targets -j 6` 通过（7.13s；日志 `v01-locked-check.log` `c40f6813…`，锁差异 `v01-cargo-lock.diff` `c7da6217…`，99 行仅本地 crate）。
    - **V-02 真实包视图**：先预备 `./target/debug/auto-scape.exe --prep-only`（0.90s，日志 `v02-prep.log` `e3b0c442…`），设 `ACE_NODE_DESKTOP_PREPARED_RUSTC="rustc 1.98.0 (88d9e12ae 2026-08-18)"`。`autoscape_auto_shell` 3/3 通过（`p001_v01_auto_shell_address_tabs_and_real_outlet` 3.94s、`p001_v04_auto_shell_todo_input_bookmark_and_close` 11.28s、`p001_v04_auto_shell_todo_restart_reopen_from_favorite` 11.19s，总 26.44s，日志 `v02-auto-shell.log` `a6ff4556…`）；`autoscape_native_gallery` `p1128_v01_todo_input_persists_and_releases` 1/1 通过（2.45s，断言 `host.evidence()["package_view"] == true`，日志 `v02-native-gallery.log` `2c27d25d…`）；`auto-ui-runtime` `plan143_package_view_compat` 1/1 通过（2.49s，日志 `v02-package-view-compat.log` `13930879…`）。
    - **V-03 焦点与全选**：`auto-scape` `autoscape_plan012_omnibox_focus_and_select` 2/2 通过（`p012_v01` 3.52s、`p012_v02` 7.97s，总 11.50s，日志 `v03-autoscape-plan012.log` `cefb035d…`）；`auto-ui-runtime` `plan143_native_consumer_compat` 4/4 通过（1.72s）+ `tick_wrap_focus_tests` 1/1（0.00s）+ `focus_target` 4/4（0.00s）。
    - **V-04 UI-141 受管身份回归**：`cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --test featurepack_daemon_hosting plan141_v -j 6 -- --test-threads=1 --nocapture` 3/3 通过（5.41s，`plan141_v01`/`v02`/`v03` 全绿，日志 `v04-plan141.log` `4d45bd66…`）。
    - **本轮实跑测试耗时表（debug/test，无竞态任务）**：

      | 测试模块 / 实际范围 | 结果与执行/排除数 | 准备/构建 | 发现 | 测试 | 清理 | 总耗时 |
      |---|---|---:|---:|---:|---:|---:|
      | `auto-scape` `cargo check --offline --locked --all-targets` | 通过（全部目标） | 7.13s | — | — | — | 7.13s |
      | `auto-ui-runtime --lib tick_wrap_focus_tests` | 1/1 通过（2693 过滤） | 44.53s | <0.1s | 0.00s | — | 44.53s |
      | `auto-ui-runtime --lib focus_target` | 4/4 通过（2690 过滤） | 0.75s | <0.1s | 0.00s | — | 0.75s |
      | `auto-ui-runtime --features ace-bridge --test plan143_native_consumer_compat` | 4/4 通过 | 18.71s | <0.1s | 1.72s | — | 20.43s |
      | `auto-ui-runtime --features ace-bridge --test plan143_package_view_compat` | 1/1 通过（复用预备 UI980） | 4.28s | <0.1s | 2.49s | — | 6.77s |
      | `auto-ui-runtime --features ace-bridge --test featurepack_daemon_hosting plan141_v` | 3/3 通过（5 过滤） | 11.08s | <0.1s | 5.41s | — | 16.49s |
      | `auto-scape --test autoscape_plan012_omnibox_focus_and_select` | 2/2 通过 | 160.0s（首编 bin+test） | <0.1s | 11.50s | — | 171.50s |
      | `auto-scape --prep-only` + `--test autoscape_auto_shell`（3 精确用例） | 3/3 通过（7 过滤） | 0.90s prep + 9.99s 编译 | <0.1s | 26.44s | — | 37.33s |
      | `auto-scape --test autoscape_native_gallery`（1 精确用例） | 1/1 通过（3 过滤） | 4.07s | <0.1s | 2.45s | — | 6.52s |

    - **新增用例表（全部 ≤10.000s 门禁通过）**：

      | 新用例 ID | 验证行为与判据 | Profile | 实测秒数 | 结果 / ≤10s 门 |
      |---|---|---|---:|---|
      | `ui::iced::renderer::devtools::tick_wrap_focus_tests::tick_wrap_drop_clears_reported_input_focus` | `TickWrap` 析构（关窗）后 `is_input_focused` 归假 | debug/test | 0.000s | Pass |
      | `plan143_native_consumer_compat::plan143_v02_selected_package_view_is_public_and_empty_without_session` | 外部 crate 调用公开 `selected_package_view()` 无会话返回 `None` | debug/test | 0.0001s | Pass |
      | `plan143_native_consumer_compat::plan143_v03_ctrl_l_focus_select_all_replaces_existing_text` | 真实 Iced `UserInterface` 跑 `Ctrl+L` → `operation()` + `select_all_operation()` → `RedrawRequested`+`draw` 上报焦点 → 单键 `'x'` 替换整段 URL | debug/test | 1.004s | Pass |
      | `plan143_native_consumer_compat::plan143_v03_ordinary_focus_appends_and_stale_epoch_is_noop` | 过期 epoch 聚焦+全选双空操作；普通聚焦不设 `select_all`，键入 `'!'` 追加到末尾 | debug/test | 0.322s | Pass |
      | `plan143_native_consumer_compat::plan143_v03_focus_status_clears_on_takeover_blur_and_unmount` | 另一输入框接管、当前代次 `guarded_unfocus`（拒过期代次）、切页卸载输入框后 `is_input_focused` 均归假 | debug/test | 0.336s | Pass |
      | `plan143_package_view_compat::plan143_v02_selected_package_view_todo_input_switch_and_close` | 选 Todo 后 `selected_package_view()` 含真实 `Input`+`Button`（非文本回退）、`SetInput`+`AddTodo` 读回 `st_active_count=4`、切 Gallery/关页撤出为 `None`、资源 `(0,0,0)` | debug/test | 2.491s | Pass |

    - **017 接续入口（供 merge 回填 017 T-03）**：待本计划合入 `auto-ui` 主干后，017 在 `D:/autostack/.wt/scape-017/auto-scape` 更新 `upstreams.json` 至合入后 `auto-ui` 提交 + `auto-lang 6fafd595ab` + `auto-web 5d97406` + `auto-down ab065c6`，离线刷新 `Cargo.lock`（仅增 `ace-session-host`/`auto-ace-session`/`auto-ape`），无需修改 AutoScape 业务源码，随后启用 `plan-artifacts/auto-scape/plan-017/t03/autoscape_managed_handoff.rs.draft` 完成 017 T-03 正式桌面联验。
- [x] T-04 独立复审兼容证据
  - owner_stage: review。复核外部 crate、可见行为、受管身份和规范增量。绑定 AC-05。
  - 证据（2026-12-02，独立复审子上下文，只读检查 + 冻结提交 `8f3bf058a53239c99fe181936d27585efe77e96b` 实跑重放，机器空载等待 `0.000s`，debug/test）：
    - 逐项核对 `git diff bead68c4..8f3bf058`（9 文件 +811/-18）、默认特性编译（`auto-ui-runtime --lib --test plan143_native_consumer_compat --test plan143_package_view_compat` 1.17s 通过；全 `--tests` 无 `ace-bridge` 仅 4 个既有无关测试缺特性门控）、零隐式 `rustc` 触发（`plan143_package_view_compat` 断言 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 并走 fail-closed `register_prepared_source_provider`）、零旧 ledger 写入与 SD-01 文本（`docs/specs/runtime/ase-m0-frame-consumption.md`，SHA-256 `7259b2863634f6718af142713da5451ac4a4ce0b34e862637e36a492da40a16a`）。
    - 独立重跑：`auto-scape` `cargo check --offline --locked --all-targets`（1.63s，仅 `M Cargo.lock` SHA-256 `b40100df…`，零源码改动）；`tick_wrap_focus_tests` 1/1（0.00s）；`focus_target` 4/4（0.00s）；`plan143_native_consumer_compat` 默认 3/3（1.59s）与 `ace-bridge` 4/4（1.25s）；`plan143_package_view_compat` 1/1（2.604s）；`featurepack_daemon_hosting plan141_v` 3/3（5.27s）；`auto-scape` `autoscape_plan012_omnibox_focus_and_select` 2/2（11.64s）与 `autoscape_native_gallery p1128_v01` 1/1（2.72s）；复用同基线未变 `v02-auto-shell.log`（`a6ff4556…` 3/3 26.44s）。
    - 全部 6 个新增用例均 `<= 2.604s`（≤10.000s 门禁通过），阻塞发现为无。AC-01–05 全通过。
- [x] T-05 合入归档并交付 017
  - owner_stage: merge。交付可消费提交与验证收据，落地 SD-01，回填 017。绑定 AC-06。
  - 证据（2026-12-02）：
    - `prepared`：复审基线 `8f3bf058a53239c99fe181936d27585efe77e96b`（`codex/plan-143-dev`，基线 `bead68c4` 无并发提交漂移，无需 rebase）。
    - `landed`：`git merge --ff-only codex/plan-143-dev` 将 `auto-ui` `master` 线性快进至 `8f3bf058a53239c99fe181936d27585efe77e96b`（`34ef5cb9` + `8f3bf058`，零合并提交）。
    - `canonical_verified`：`docs/specs/runtime/ase-m0-frame-consumption.md` 已随交付提交落地 `master`，SHA-256 `7259b2863634f6718af142713da5451ac4a4ce0b34e862637e36a492da40a16a` 与独立复审完全一致；零旧 ledger 写入。
    - `017 回填`：已将交付提交 `auto-ui 8f3bf058`、配套兄弟修订（`auto-lang 6fafd595ab`、`auto-web 5d97406`、`auto-down ab065c6`）、`Cargo.lock` 摘要（`b40100df…`，仅增 3 个本地 path crate、AutoScape 源码零改动）及恢复入口写入 `D:/autostack/auto-scape/docs/plans/017-download-product-integration.md` §8 T-03。
    - `cleaned`：全部 5 个工作树（`D:/autostack/.wt/ui-143/{auto-ui,auto-scape,auto-lang,auto-web,auto-down}`）经 `pwsh -NoProfile -File D:/autostack/wt-guard.ps1` 复检 clean 后移除，已合入分支 `codex/plan-143-dev` 删除（`branch -d`），空组目录 `D:/autostack/.wt/ui-143/` 删除；暂存材料 `D:/autostack/plan-artifacts/auto-ui/plan-143/` 整目录删除（全部证据已折叠至本归档计划）并刷新 `D:/autostack/plan-artifacts/.retention/policy.json`。
    - `archived`：计划移至 `docs/plans/archived/143-autoscape-native-consumer-compat.md`（相对链接全部校正并验证目标存在），同步更新 `docs/plans/README.md` 索引条目并提交归档记录至 `master`。
    - `deployment_observation`：本计划仅交付 `auto-ui` 公开源码与规范，未触发任何 release 构建或桌面重启；AutoScape 017 在其独立工作树切换 pin 后按其 T-03 流程重建消费产物。

## 9. 复审记录

2026-12-02 · stage: new · PLAN-143 r1 · outcome: pass（计划合同）· 已核对两条 Git 版本线、外部调用和旧版全选链，验证待执行。next: work T-01。

2026-12-02 · stage: work | plan_id: PLAN-143 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-143/auto-ui | branch: codex/plan-143-dev | base_commit: bead68c4 | code_commit: 8f3bf058 | dependency_revisions: auto-scape d7aa133 (Cargo.lock sha256 b40100df, 源码零改), auto-lang 6fafd595ab, auto-web 5d97406, auto-down ab065c6 | task_ids: T-01、T-02、T-03 完成（T-04 review、T-05 merge 待执行） | evidence: §8 T-01/T-02/T-03（V-01 外部锁定构建 7.13s 通过；V-02 autoscape_auto_shell 3/3 26.44s + autoscape_native_gallery 1/1 2.45s + plan143_package_view_compat 1/1 2.49s；V-03 autoscape_plan012 2/2 11.50s + plan143_native_consumer_compat 4/4 1.72s + tick_wrap_focus_tests 1/1 0.00s + focus_target 4/4 0.00s；V-04 plan141_v 3/3 5.41s；SD-01 已在工作树备齐；6 个新增用例全部 ≤10.000s） | blockers: none | next_responsible_role: review (T-04)

2026-12-02 · stage: goal | plan_id: PLAN-143 | plan_revision: r1 | round: 1 | from: drafting | to: work | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-143/auto-ui | commit: 8f3bf058 | next: review

2026-12-02 · stage: review | review_scope: final | reviewer_identity: independent subagent (fresh read-only context on shared frozen worktree) | plan_id: PLAN-143 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-143/auto-ui | branch: codex/plan-143-dev | reviewed_commit: 8f3bf058a53239c99fe181936d27585efe77e96b | base_commit: bead68c4f588e9ba88fab3ab46ba5e1121f11100 | dependency_revisions: auto-scape d7aa133 (Cargo.lock b40100df, 源码零改), auto-lang 6fafd595ab, auto-web 5d97406, auto-down ab065c6 | spec_inputs: docs/specs/runtime/ase-m0-frame-consumption.md sha256 7259b2863634f6718af142713da5451ac4a4ce0b34e862637e36a492da40a16a (base 9426b43e) | acceptance_results: AC-01 pass, AC-02 pass, AC-03 pass, AC-04 pass, AC-05 pass | pending_closeout_gates: T-05/AC-06 (merge to master, land SD-01, archive PLAN-143, wt-guard cleanup, delete plan-artifacts, backfill 017 T-03) | findings: none (blocking); non-blocking: devtools.rs:3644 redundant .id() identical to build_input_shape, 4 unrelated pre-existing tests lack cfg(feature = "ace-bridge") | evidence: §8 T-04（独立重跑 10 组命令 + 6 新例 ≤2.604s 全部通过，机器等待 0.000s） | next: merge (T-05)

2026-12-02 · stage: goal | plan_id: PLAN-143 | plan_revision: r1 | round: 2 | from: work | to: review | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-143/auto-ui | commit: 8f3bf058 | next: merge

2026-12-02 · stage: merge | key: PLAN-143:r1 | outcome: pass | completion_kind: delivered | delivery_commit: 8f3bf058a53239c99fe181936d27585efe77e96b | base_commit: bead68c4f588e9ba88fab3ab46ba5e1121f11100 | checkpoints: prepared=8f3bf058; landed=master@8f3bf058(--ff-only); canonical_verified=docs/specs/runtime/ase-m0-frame-consumption.md@sha256:7259b2863634f6718af142713da5451ac4a4ce0b34e862637e36a492da40a16a; cleaned=wt-guard-clean+5-worktrees-removed+branch-codex/plan-143-dev-deleted+plan-artifacts/auto-ui/plan-143-deleted+policy.json-refreshed; archived=docs/plans/archived/143-autoscape-native-consumer-compat.md+017-T-03-backfilled | session_tests: merge stage reused frozen T-04 review evidence on identical un-rebased commit 8f3bf058 (no new cases added in merge; no release build triggered) | deployment_observation: source/spec delivery only; AutoScape 017 rebuilds against 8f3bf058 when resuming 017 T-03 | next: done

2026-12-02 · stage: goal | plan_id: PLAN-143 | plan_revision: r1 | round: 3 | from: review | to: merge | status: archived | outcome: pass | worktree: removed (D:/autostack/.wt/ui-143) | commit: 8f3bf058 | next: done

## 10. 待澄清事项

- T-01 确认上游当前可复用的焦点事件及渲染操作入口，选择最小兼容改动。
- 017 的真实鼠标输入仍待验。其准备好的受管交接用例在兼容版本交付后启用。
