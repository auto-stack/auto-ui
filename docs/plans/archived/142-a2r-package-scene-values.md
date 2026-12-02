---
plan_id: PLAN-142
status: archived
feature_name: 修复 A2R 包入口漏传场景值
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-02
plan_revision: 1
current_step: 4
total_steps: 4
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-142 修复 A2R 包入口漏传场景值

## 0. 变更摘要

恢复 auto-ui 主线与 auto-lang Plan 1102 的包编译接口兼容。在 A2R 包入口透传已受检的场景值，并通过真实构建的 DLL 验证场景值可按源读回。修复独立落入 auto-ui `master`，向 [auto-os/PLAN-064](../../../../auto-os/docs/plans/064-ace-desktop-and-app-migration-batches.md#10-待澄清事项) 提供主线交付提交与验证收据。

## 1. 目标

补齐 `ComponentEventProgram.scene_values`，恢复同组主线下 auto-ui 的锁定构建。有场景值的包保留生成器所需的值与声明顺序。普通包继续构建、加载、派发和读回状态。范围限于 auto-ui A2R 包适配与对应回归，包能力准入、桌面渲染、auto-man 锁及 064 的桌面派发切片各沿原归属处理。

## 2. 架构方案

`compile_age_package_event_program` → `PackageEventChecked.scene_values` → `ComponentEventProgram.scene_values` → `build_program_module` → `assemble_event_program_module` → `rustc` 生成 DLL。使用现有受检数据和生成器，保留条目顺序及类型。

## 3. 技术栈

Rust、`auto-ui-runtime` 的 `ace-bridge` feature、`ace-core` 包编译、`ace-a2x-rust` 模块生成、Windows DLL 与既有 `libloading`。同组兄弟源码使用仓库现有路径解析，每个需用的兄弟源码记录 Git 修订。

## 4. 需求分析与背景调查

2026-12-02 用户要求在 auto-ui 建立独立修复计划，并以 `/goal 完成计划142` 授权沿 `/auto-plan-goal` 端到端交付（work → review → 有界修复 → merge/归档/清理）。本轮在唯一组树 `D:/autostack/.wt/ui-142/auto-ui`（分支 `codex/plan-142-dev`）执行与复核，共享计划留在主检出。[auto-ui/PLAN-103](../103-topdown2d-ac-a2r-wave-consumption.md) 的俯视二维波次消费照原合同。

| 来源 | 已观察事实 |
| --- | --- |
| [auto-os/PLAN-064](../../../../auto-os/docs/plans/064-ace-desktop-and-app-migration-batches.md#10-待澄清事项) | 064 记载在纯 auto-ui `d12a0865` 与对应 auto-lang 组源上复现初始化缺字段，报 E0063。064 的派发切片未改该初始化。 |
| [auto-ui A2R 包入口](../../../crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs#L1022)，规划时 `master` 为 `87ffcdcb` | `build_package_module` 初始化缺 `scene_values`，随后消费该结构生成真实 DLL。 |
| [auto-lang/PLAN-1102](../../../../auto-lang/docs/plans/archive/1102-age-ac-gallery-fusion-and-capabilities.md)，`44f02bda9f` | 上游增加必填字段。当前 [包编译结果](../../../../auto-lang/experimental/ace/crates/core/src/source/age_package.rs#L873) 的实际类型是 `PackageEventChecked`，对应 [原生包入口](../../../../auto-lang/experimental/ace/crates/native/src/acmod.rs#L1112) 已直接透传。 |
| [A2R 生成器](../../../../auto-lang/experimental/ace/crates/a2x-rust/src/module.rs#L515) 与 [现有普通包回归](../../../crates/auto-ui-runtime/tests/ace_node_desktop_a2r.rs#L367) | 生成器按场景读声明顺序导出 `a2r.scene.<ordinal>.v1`。普通包回归已覆盖 DLL 构建、加载、状态派发和文本。 |
| [包控件规范](../../specs/runtime/ace-package-widgets.md) 与 [AGE 场景资产规范](../../specs/auto-graphics/scene-assets-and-material-import.md) | 分别约定包控件投影和已有 AV 场景资产能力。两者均无需为这个内部字段适配扩大产品支持面。 |

## 5. 详细设计

在 `crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs` 的 `build_package_module` 中补 `scene_values: checked.scene_values,`。沿用 `PACKAGE_CAPABILITIES`、现有包编译和动态库构建。对同一受检输入，场景值为空时不产生场景读导出，非空时由现有生成器生成并按声明序读回。用有场景值的回归区分「正确透传」和「填空后仅能编译」。

### 规范增量

无。本修复恢复既有编译和生成数据流，保持现有语法、能力准入、DLL 导出约定及渲染支持口径。

## 6. 测试设计

以下验证由 work 执行，本轮仅静态核对入口。在 Windows 和同组兄弟主线的干净候选上运行，记录 auto-ui 基底、auto-lang 与其他实际读取的兄弟仓修订、命令和退出码。

| 验证 | 入口与可观测结果 |
| --- | --- |
| V-01 · AC-01 | `cargo check --locked -p auto-ui-runtime --features ace-bridge`。同组源上的修复前记录须能定位到 E0063 或已有 064 复现。候选在提交态的锁下通过。如果锁在当时主线已经自洽，复用该锁。若锁另有问题，记录具体仓、命令及差异，沿既有锁维护线处理。 |
| V-02 · AC-02 | `cargo test --locked -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_a2r plan1074_package_module_builds_and_loads -- --ignored --exact`。必须实际执行一个用例。现有测试构建并加载无场景值的普通包，文本为 `x`，一次 `Inc` 后计数从 0 到 1。 |
| V-03 · AC-03 | 在现有 Windows A2R 显式构建测试中新增聚焦用例。T-01 先以当前包能力探查可用的静态场景输入，优先选无外部资产、带两个不同 Float 坐标的层级场景。经实际 `build_package_module` 生成 DLL，用 `libloading` 查找并调用对应 `a2r.scene.*.v1`，按生成器的 `f32` 位模式解码并与源中的常量逐项比较。以编译器登记序定位导出，以源字面量作独立预期。将透传暂换为空的控制应因缺导出而失败。若现有包能力下没有找到合适输入，记录具体输入、诊断和受限边界，提请 A2R 维护方裁定。直接调用生成器可辅助定位，V-03 保持待验。 |

V-03 的 DLL 读回验证字段透传和导出，当中没有桌面渲染断言。真窗消费需要的宿主支持由 A2R 维护线按独立需求承接。

## 7. 验收标准

| ID | owner_stage | 完成条件 |
| --- | --- | --- |
| AC-01 | work | 同组干净候选下 auto-ui runtime 的 `--locked` 构建成功，原缺字段错误关闭，来源和锁可复现。 |
| AC-02 | work | V-02 的普通包构建、加载、派发和状态读回实际通过。 |
| AC-03 | work | V-03 经实际包入口构建的 DLL 按声明顺序导出非空场景值，调用导出能读回源中的预期值。有证据排除空值占位。 |
| AC-04 | review | 独立复核绑定代码与依赖修订，逐项核对 V-01 至 V-03 的可复现性、验证范围和包能力边界。 |
| AC-05 | merge | 修复独立落 auto-ui `master`，归档收据给出主线提交和验证结果。从 064 的交接项可定位本修复。 |

## 8. 执行步骤

当前 harness 支持原生 TODO 时，实施前登记下列任务 ID。主检出保存计划。拟在唯一组树 `D:/autostack/.wt/ui-142/auto-ui` 的 `codex/plan-142-dev` 执行并复核，实施时确认 Git 状态、有效兄弟源码及实际基底。

- [x] T-01 对齐主线并确认场景输入 · owner_stage: work
  - 2026-12-02：建组树 `D:/autostack/.wt/ui-142/`（`auto-ui` 分支 `codex/plan-142-dev` @ `87ffcdcbf7b75eae127dc03c0e0e5f3d0e0e8466`，兄弟 detached：`auto-lang` `a9ee7f01cffe042ffed55a6a0f163226fda3ac07`、`auto-web` `5d974063ba0d44c6052de0432c211595867f9d45`、`auto-down` `ae969d001e7bdab4271017f98d3b621da9c53561`）。修复前运行 `cargo check --locked -p auto-ui-runtime --features ace-bridge`（exit 101）：主线 `Cargo.lock` 已自洽（未触锁变更），唯一编译错为 `crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs:1080` `error[E0063]: missing field 'scene_values' in initializer of 'ComponentEventProgram'`。探明 `age_package.rs:append_static_scene_reads` 在既有 `PACKAGE_CAPABILITIES`（无需新增能力或外部资产）下对无 model/msg/on 的 `view-2d` `group2d` 层级场景生成 `EventSceneValue`（`position` Float 坐标），由 `ace-a2x-rust` 按登记序导出为 `a2r.scene.<ordinal>.v1`。关联 AC-01、AC-03。
- [x] T-02 透传字段并验证真实模块 · owner_stage: work
  - 2026-12-02：在 `crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs:1085` 补 `scene_values: checked.scene_values,`；在 `crates/auto-ui-runtime/tests/ace_node_desktop_a2r.rs` 新增显式构建用例 `plan142_package_module_exports_scene_values`（`group2d root`/`group2d child`/`shape2d leaf` 共 6 个互异非零二元浮点坐标，按编译器登记序定位 `a2r.scene.0..5.v1` 并与源字面量位模式逐项比对，断言无 `a2r.scene.6.v1` 与非 `i64::MIN` 哨兵），提交 `936547f75c88de9523d3a1cbd08a04fc465f91db`（`Cargo.toml`/`Cargo.lock` 零改动）。V-01 (`--locked` + 默认 feature)、V-02（1 passed，0.45s）、V-03（1 passed，0.23s <=10s 门限）全绿；空 `scene_values: Vec::new()` 负控制以 `GetProcAddress failed` 在 `a2r.scene.0.v1` 失败（exit 101，0.29s）。关联 AC-01 至 AC-03。
- [x] T-03 独立复核 · owner_stage: review
  - 2026-12-02：独立只读复核上下文在冻结提交 `936547f75c88de9523d3a1cbd08a04fc465f91db` 与 `D:/autostack/.wt/ui-142/auto-ui` 上复查全量差异、唯一调用点、兄弟修订、`PACKAGE_CAPABILITIES` 边界、无规范增量结论与 2026-11-14 测试纪律，独立重跑 V-01（1.294s）、默认 feature check（1.573s）、V-02（0.81s）、V-03（0.43s <=10s）及日常档排除检查（0 passed / 1 ignored），结论 `pass`，无缺陷。关联 AC-04。
- [x] T-04 落主并交 064 · owner_stage: merge
  - 2026-12-02：以 `git merge --ff-only codex/plan-142-dev` 将 `936547f75c88de9523d3a1cbd08a04fc465f91db` 独立落入 `auto-ui` `master`（主检出 `--locked` smoke exit 0，75.01s）；归档至 `docs/plans/archived/142-a2r-package-scene-values.md`（提交 `43a5aa480792bca0b2a43652c853ef5db11c9250`，11/11 内部链接 + `064→142` 链接校验通过）；已回填 `auto-os/PLAN-064` §10 交付指针与提交（`auto-man` 锁另沿其维护线处理）；`wt-guard.ps1` 复检 4 树 clean 后移除 `D:/autostack/.wt/ui-142/`、删除已合分支 `codex/plan-142-dev`、删除 `D:/autostack/plan-artifacts/plan-142/`（8 文件 / 2,301,622 B）并更新 `.retention/policy.json`。关联 AC-05。

## 9. 复审记录

2026-12-02 · stage: new · PLAN-142 r1 · outcome: pass（计划合同）· 核对缺字段、包编译返回类型、DLL 生成路径及现有普通包回归。新增 AC-01 至 AC-05、T-01 至 T-04。产品构建和测试待执行。next: work / T-01。

2026-12-02 · stage: work | plan_id: PLAN-142 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-142/auto-ui | branch: codex/plan-142-dev | base_commit: 87ffcdcbf7b75eae127dc03c0e0e5f3d0e0e8466 | code_commit: 936547f75c88de9523d3a1cbd08a04fc465f91db | dependency_revisions: auto-lang=a9ee7f01cffe042ffed55a6a0f163226fda3ac07, auto-web=5d974063ba0d44c6052de0432c211595867f9d45, auto-down=ae969d001e7bdab4271017f98d3b621da9c53561 | task_ids: T-01, T-02 | evidence: 修复前 V-01 `cargo check --locked -p auto-ui-runtime --features ace-bridge` exit=101 复现唯一 `E0063: missing field scene_values` 且 `Cargo.lock` 自洽；修复后 V-01 exit=0（`v01.log` sha256=`DB976572183816ED`），默认 feature `cargo check --locked -p auto-ui-runtime` exit=0；V-02 `plan1074_package_module_builds_and_loads` 1 passed（0.45s，`v02.log` sha256=`46DE873819150E09`）；V-03 `plan142_package_module_exports_scene_values` 1 passed（0.23s，`v03.log` sha256=`C2AFAEC408F76339`）；负控制 `scene_values: Vec::new()` 触发 `a2r.scene.0.v1` `GetProcAddress failed` exit=101（0.29s，`v03_mutant.log` sha256=`DB3107E69B0C9AAF`）。工作树与主检出代码路径均 clean；AC-01/AC-02/AC-03 满足，AC-04（review）与 AC-05（merge）保持待办 | blockers: none | next_responsible_role: review

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
| --- | --- | --- | --- | --- | --- | --- |
| `cargo check --locked -p auto-ui-runtime --features ace-bridge` (final, dev profile) | pass (exit 0) | 6.308s (compile check) | n/a | n/a | 0s | 6.308s |
| `cargo test --locked -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_a2r plan1074_package_module_builds_and_loads -- --ignored --exact --nocapture` | 1 passed, 0 failed, 6 filtered out (exit 0) | 25.145s (dev test rebuild) | included | 0.45s | included | 25.595s |
| `cargo test --locked -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_a2r plan142_package_module_exports_scene_values -- --ignored --exact --nocapture` | 1 passed, 0 failed, 6 filtered out (exit 0) | 0.849s (warm dev) | included | 0.23s | included (`DirGuard`) | 1.079s |
| Negative control (`scene_values: Vec::new()`, same V-03 command) | 0 passed, 1 failed (`a2r.scene.0.v1` `GetProcAddress failed`, exit 101) | rebuilt in run | included | 0.29s | included | unobserved |

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
| --- | --- | --- | --- | --- |
| `auto-ui-runtime::tests/ace_node_desktop_a2r::plan142_package_module_exports_scene_values` | 经真实 `build_package_module` 为静态 2D 层级场景（`group2d root`/`child`/`shape2d leaf`）构建 DLL，以编译器登记序定位 `a2r.scene.0..5.v1`，调用 `a2r.init.v1` 与全部导出，校验非 `i64::MIN`、`u32` 位模式解码与源字面量 `(20.0, 12.5, -3.25, 7.5, 5.0, -1.5)` 逐位一致且无 `a2r.scene.6.v1` | `test` (dev debug, `--locked`, explicit build lane `#[ignore]`) | 0.23s (prev run 0.54s) | Pass (<=10.000s) |

2026-12-02 · stage: goal | plan_id: PLAN-142 | plan_revision: r1 | round: 1 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-142/auto-ui | commit: 936547f75c88de9523d3a1cbd08a04fc465f91db | next: review

2026-12-02 · stage: review | review_scope: final | reviewer_identity/limitations: independent fresh-context read-only review subagent (same host model family; reconstructed independently from Plan, git diff, and re-executed checks without modifying any file) | plan_id: PLAN-142 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-142/auto-ui | branch: codex/plan-142-dev | reviewed_commit: 936547f75c88de9523d3a1cbd08a04fc465f91db | base_commit: 87ffcdcbf7b75eae127dc03c0e0e5f3d0e0e8466 | dependency_revisions: auto-lang=a9ee7f01cffe042ffed55a6a0f163226fda3ac07 (main b79be8b6ec45ef15f1669141d2e86c44403c9005 仅有 11 笔 docs-only 提交), auto-web=5d974063ba0d44c6052de0432c211595867f9d45, auto-down=ae969d001e7bdab4271017f98d3b621da9c53561 | spec_inputs: 无规范增量（`supersedes_spec_components: []`, `new_spec_components: []`, `touched_goals: []`；未触及 `.autoos/specs.json`；`ace-package-widgets.md` 与 `scene-assets-and-material-import.md` 均无需扩面） | acceptance_results: AC-01=pass, AC-02=pass, AC-03=pass, AC-04=pass, AC-05=pending(merge/T-04) | pending_closeout_gates: merge to auto-ui master, archive Plan & delete plan-artifacts/plan-142, wt-guard clean & remove D:/autostack/.wt/ui-142, backfill auto-os/PLAN-064 §10 pointer | findings: none | evidence: 唯一 `ComponentEventProgram` 初始化与 `compile_age_package_event_program` 生产调用点核实；`ace_a2r_guest.rs:1085` 透传 `scene_values: checked.scene_values`，`Cargo.toml`/`Cargo.lock` 零改动；独立重跑 V-01/默认 check/V-02/V-03/日常档排除全绿，复核前后工作树均 clean 无漂移 | next: merge

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
| --- | --- | --- | --- | --- | --- | --- |
| `cargo check --locked -p auto-ui-runtime --features ace-bridge` (V-01, dev profile) | pass (exit 0) | 1.17s (warm dev) | n/a | n/a | 0s | 1.294s |
| `cargo check --locked -p auto-ui-runtime` (default features, dev profile) | pass (exit 0) | 1.37s (warm dev) | n/a | n/a | 0s | 1.573s |
| `cargo test --locked -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_a2r plan1074_package_module_builds_and_loads -- --ignored --exact` (V-02) | 1 passed, 0 failed, 0 ignored, 6 filtered out (exit 0) | 1.34s (warm dev) | included | 0.81s | included | 2.384s |
| `cargo test --locked -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_a2r plan142_package_module_exports_scene_values -- --ignored --exact` (V-03) | 1 passed, 0 failed, 0 ignored, 6 filtered out (exit 0) | 1.03s (warm dev) | included | 0.43s | included (`DirGuard`) | 1.686s |
| Daily-tier exclusion check (`-- --list`, `-- --ignored --list`, default `--exact`) | 7 total / 2 ignored; default exact: 0 passed, 0 failed, 1 ignored, 6 filtered out (exit 0) | warm | 0.00s | 0.00s (ignored) | 0s | <1s |

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
| --- | --- | --- | --- | --- |
| `auto-ui-runtime::tests/ace_node_desktop_a2r::plan142_package_module_exports_scene_values` | 经真实 `build_package_module` 为无外部资产静态 2D 层级场景构建 DLL，按编译器登记序定位 `a2r.scene.0..5.v1`，校验 `a2r.init.v1 == 0`、非 `i64::MIN` 哨兵、`u32` 位模式解码与源字面量 `(20.0, 12.5, -3.25, 7.5, 5.0, -1.5)` 逐位一致且无 `a2r.scene.6.v1` | `test` (dev debug, `--locked`, `#[ignore = "explicit build lane: invokes rustc"]`) | 0.43s | Pass (<=10.000s) |

2026-12-02 · stage: goal | plan_id: PLAN-142 | plan_revision: r1 | round: 2 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-142/auto-ui | commit: 936547f75c88de9523d3a1cbd08a04fc465f91db | next: merge

2026-12-02 · stage: merge (archive checkpoint) | key: PLAN-142:r1 | completion_kind: delivered | delivery_commit: 936547f75c88de9523d3a1cbd08a04fc465f91db | checkpoints: prepared=ok (reviewed baseline `936547f75c88de9523d3a1cbd08a04fc465f91db`, 无规范增量), landed=ok (`git merge --ff-only codex/plan-142-dev`, `master` 87ffcdcb..936547f7 无合并提交; 主检出 `--locked` smoke `cargo check --locked -p auto-ui-runtime --features ace-bridge` exit=0, 75.01s, 对齐 `auto-lang` main `b79be8b6ec45ef15f1669141d2e86c44403c9005`), canonical_verified=ok (已核准无规范增量 `supersedes_spec_components=[]`, `new_spec_components=[]`, `touched_goals=[]`, 未触及 `docs/specs/` 或 `.autoos/specs.json`), archived=ok (`docs/plans/archived/142-a2r-package-scene-values.md`, 归档链接已重基, `auto-os/PLAN-064` §10 交付指针与提交已回填), cleaned=pending (待执行 `wt-guard.ps1` 复检、移除 `D:/autostack/.wt/ui-142` 四树、删除 `codex/plan-142-dev` 及删除 `D:/autostack/plan-artifacts/plan-142/` 并刷新 retention 登记)

2026-12-02 · stage: merge | key: PLAN-142:r1 | outcome: pass | completion_kind: delivered | delivery_commit: 936547f75c88de9523d3a1cbd08a04fc465f91db | archive_commit: 43a5aa480792bca0b2a43652c853ef5db11c9250 | archive_path: docs/plans/archived/142-a2r-package-scene-values.md | canonical_specs: none (approved no-impact delta; `docs/specs/` & `.autoos/specs.json` untouched) | acceptance_results: AC-01=pass, AC-02=pass, AC-03=pass, AC-04=pass, AC-05=pass | checkpoints: prepared=ok, landed=ok (ff-only), canonical_verified=ok, archived=ok, cleaned=ok (`wt-guard.ps1` clean x4 -> removed `D:/autostack/.wt/ui-142/{auto-ui,auto-lang,auto-web,auto-down}` & empty group dir; `git branch -d codex/plan-142-dev`; deleted `D:/autostack/plan-artifacts/plan-142/` 8 files / 2,301,622 bytes & refreshed `D:/autostack/plan-artifacts/.retention/policy.json`) | deployment_observation: `D:/autostack/auto-ui/target/release` 不存在，无预构建 release 产物需刷新；本次未触发任何隐式 `--release` 构建或生产重启 | batch_regression_due_check: not due (PLAN-142 属 `auto-ui`，编号非 10 的倍数且非 `auto-lang` 里程碑) | next: done

| Test module / actual scope (merge stage) | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
| --- | --- | --- | --- | --- | --- | --- |
| Main checkout smoke: `cargo check --locked -p auto-ui-runtime --features ace-bridge` (`master` @ `936547f7`, dev profile) | pass (exit 0) | 75.01s (cold main target check) | n/a | n/a | 0s | 75.01s |
| Archived links & task-count check (`142-a2r-package-scene-values.md` + `064→142`) | 12/12 links OK, tasks 4/4 | 0s | n/a | <0.2s | 0s | <0.2s |
| Reused frozen review evidence (`936547f7` worktree): V-01 (`1.294s`), default check (`1.573s`), V-02 (`0.81s`), V-03 (`0.43s`, `<=10.000s` gate pass), daily-tier exclusion | reused unchanged from T-03 review | n/a (reused) | n/a (reused) | n/a (reused) | n/a | n/a (reused) |

2026-12-02 · stage: goal | plan_id: PLAN-142 | plan_revision: r1 | round: 3 | from: merge | to: done | status: archived | outcome: pass | worktree: removed (D:/autostack/.wt/ui-142) | commit: 936547f75c88de9523d3a1cbd08a04fc465f91db | next: done

## 10. 待澄清事项

T-01 已闭环确认两项前置：
1. 现有 `PACKAGE_CAPABILITIES`（`ac.runtime.text.v1`、`json.value/1`、`age.packages/1`）无需扩容即可编译无外部资产的 `view-2d` `group2d` 静态层级场景并触发 `append_static_scene_reads` 产出非空 `scene_values`。
2. `auto-ui` 当前主线（`87ffcdcbf7b75eae127dc03c0e0e5f3d0e0e8466`）的 `Cargo.lock` 与同组兄弟主线（`auto-lang` `a9ee7f01cf`、`auto-web` `5d97406`、`auto-down` `ae969d0`）已自洽，`--locked` 构建零锁漂移。
