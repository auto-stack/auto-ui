---
plan_id: PLAN-249
status: archived
feature_name: M3 W1 B01 Linux 入口和应用包决策
author: [Antigravity]
created_at: 2026-12-16
updated_at: 2026-12-16
plan_revision: 1
supersedes_spec_components: []
new_spec_components: [docs/specs/runtime/linux-entry-and-packaging-decision.md]
touched_goals: []
affects: [auto-ui, auto-man, auto-os]
current_step: 6
total_steps: 6
---

# [PLAN-249] M3 W1 B01 · Linux 入口和应用包决策

## 0. 变更摘要

依据 `auto-lang/docs/design/strategy/v06-m3-delivery-roadmap.md` §2.1、§2.2、§3 W1 B01 与 §4，以最小样本 **Counter** 为线索，跨 `auto-man`、`auto-ui`、`auto-os` 与 `auto-lang` 只读走查公开命令、受检前端、Rust 发射、装载、事件与 RQHost 宿主链，对比“预编译动态模块（`.so`）”与“整包链接可执行文件”两条生产路径，明确 M3 Linux（x86-64 NixOS COSMIC/Wayland）的入口选择、运行库/加载器/ABI 需求、负例边界、direct AC 当前最远可达边界以及 B02～B05 的接口合同与单写入者分工。

本计划为决策与设计冻结计划，不直接修改应用/引擎代码（B02～B05 分仓实现）。

## 1. 目标

1. 给出从公开命令到运行时窗/宿主的实测调用表（精确到仓库、文件与行号）。
2. 明确对比并锁定 M3 Linux 受检 A2R 应用包形态（预编译模块 vs 整包链接）及只读包目录与 XDG 可写实例目录边界。
3. 明确区分独立窗、独立 RQHost（M3 首选四格基线）与桌面嵌载 RQHost 的入口与责任。
4. 列出直接 AC 在 Linux 上的最远可达边界（控制台静态 ELF vs 桌面宿主/ABI 缺失），交接给 B10。
5. 锁定 B02～B05 的共享接口、文件写入所有权及验收负例。

## 2. 架构方案

- 规范落点：`docs/specs/runtime/linux-entry-and-packaging-decision.md`（与 `docs/specs/README.md` Runtime 分类一致，并更新该索引）。
- 审计基线：四仓只读采样 Counter 与关联入口，在专属工作树 `D:/autostack/.wt/ui-249/auto-ui` 完成规范文档与链路对账；`auto-ui` 主检出仅维护本计划簿记与归档。

## 3. 技术栈

- Windows 宿主主机交叉构建观察（`rustup target` / 链接器探测）、`auto-man` CLI、`auto-ui-runtime`（AV/A2R/Iced）、`auto-ui-tools`（`rust_ui`）、`auto-os` `ace_host` 与 RQHost 合同。

## 4. 需求分析与背景调查

- 承接 `auto-lang/docs/design/strategy/v06-m3-delivery-roadmap.md` §2.1、§2.2、§3 W1 B01（先跑通 `B01 → B03 → B05 → B07 → D04 → C03` 主路径）。
- 已知前置：`auto-os` `PLAN-062`（Windows RQHost 准入）、`auto-ui` `PLAN-181`（Notes 原生前端代码生成与 Linux 编译记录）、`auto-os/docs/specs/shell/rqhost-assembly-and-fidelity.md`（两类 RQHost 合同）。

## 5. 详细设计

1. **Counter 样本定位**：盘点 `auto-os`、`auto-ui`、`auto-lang` 中的 Counter 样本与既有测试脚本（如 `auto-os/scripts/tests/verify_linux_counter.py`）。
2. **全链路走查**：
   - `auto-man`: `crates/auto/src/cmd_run.rs` 与相关 `package`/`build` 命令。
   - `auto-ui`: `ace_node_desktop.rs`、`ace_a2r_guest.rs`、`age_session_core.rs`、`rust_ui.rs`、`tests/ace_node_desktop.rs`。
   - `auto-os`: `host/desktop/src/ace_host.rs`、`rqhost-assembly-and-fidelity.md`、`desktop-bootstrap.md`。
   - `auto-lang`: `language-native-lane.md`、`ace-linux-suite.md`、`windows-cross-compile-linux-aunix-guide.md`。
3. **打包与宿主决策**：输出对比表、选定方案、动态运行库清单、负例清单与 B02～B05 接口所有权表。

## 6. 测试设计

- 只读验证 CLI/代码门控（`-r av/rs` + `-q` 拒绝、non-Windows guest 拒绝）。
- 探测宿主机 Linux 交叉编译目标与链接工具链现状，记录为 B02/B03 环境前置。
- 文档链接、Markdown 格式与 `git diff --check` 验证。

## 7. 验收标准

- AC-01: 调用链逐列核实到真实代码（仓库、文件、符号、行号）及 Windows vs Linux 阻塞点。
- AC-02: 明确预编译模块 vs 整包链接的对比结论、只读包与可写状态分离规则、运行时库与 ABI 清单。
- AC-03: 明确独立窗、独立 RQHost、桌面嵌载 RQHost 三者边界，及 direct AC Linux 最远可达边界。
- AC-04: 列出 B02～B05 接口边界、单写入者责任矩阵及 6+ 项负例判据。
- AC-05: 独立复审通过、`git diff --check` 无错、归档并清理工作树与临时材料。

## 8. 执行步骤

- [x] `T-01`: 在 `auto-ui` 建立 `PLAN-249`、专属工作树 `D:/autostack/.wt/ui-249/auto-ui` 及材料登记。
- [x] `T-02`: 定位 Counter 样本与跨仓入口，只读走查 `auto-man`、`auto-ui`、`auto-os`、`auto-lang` 代码并记录行号与阻塞点。
- [x] `T-03`: 核查 Linux 交叉编译工具链与当前负控行为，整理运行时库与 AC 边界证据。
- [x] `T-04`: 在工作树撰写 `docs/specs/runtime/linux-entry-and-packaging-decision.md` 并更新 `docs/specs/README.md`，将摘要回填本计划 §9。
- [x] `T-05`: 独立复审全部引用、链接、判据与 `git diff --check`，翻转 `status: reviewed`。
- [x] `T-06`: 线性合入 `auto-ui` `master`，归档 `PLAN-249`，更新 `docs/plans/README.md`，执行 `wt-guard.ps1` 并清理工作树与材料。

## 9. 复审记录

- 2026-12-16 · stage: work · PLAN-249 · 完成 T-01～T-04：
  - 四仓基线：`auto-ui` `cc5a07758d2d0045bafafe288f09ad562471e4f3`、`auto-man` `0ad75870c7a0a3329943293d089c1bf44d5b9282`、`auto-os` `84604e5f625b94b49e5b18ba9653579f2dae6070`、`auto-lang` `5aed6925e0056a475392c14e6fc70807a81f958b`。
  - 宿主机工具链实测：`rustup target list --installed` 含 `x86_64-unknown-linux-gnu` 与 `x86_64-unknown-linux-musl`；`zig.exe` 位于 `D:\soft\zig\zig.exe`。
  - `auto-man` 门控单测实跑通过：
    - `cargo test --manifest-path D:/autostack/auto-man/Cargo.toml -p auto --bin auto cmd_run::tests -- --nocapture` → exit 0（1 passed, 0 failed, 29 filtered out）。
    - `cargo test --manifest-path D:/autostack/auto-man/Cargo.toml -p auto --bin auto cmd_autodesk::tests -- --nocapture` → exit 0（2 passed, 0 failed, 28 filtered out）。
  - 核心架构裁定（详见 `docs/specs/runtime/linux-entry-and-packaging-decision.md`）：
    1. M3 发行 A2R 应用采用**预编译整包链接原生 ELF64**（`x86_64-unknown-linux-gnu.2.42`），只读包目录与 `$XDG_CONFIG_HOME` / `$XDG_DATA_HOME` / `$XDG_RUNTIME_DIR/autoos-rq` 严格分离，目标机零源码、零 `rustc`。`ace_a2r_guest`（`.a2rmod.so`）由 B03 同步解除 `#[cfg(windows)]` 与 `.dll` 硬编码并改写实例副本到 `$XDG_RUNTIME_DIR`，但不阻塞整包发行主线。
    2. 窗口形态：M3 四格基线锁定为 **独立窗（`independent`）+ 独立 RQHost（`rq` → `auto rqhost` UDS/mmap）**；桌面嵌载 RQHost（`desktop`）延后除非 C01 清单显式要求。
    3. Direct AC 最远边界：Linux 当前仅达控制台静态 `musl` ELF64（`ace-linux-bundle/3`），桌面 GUI AC 因 `ace_ac_guest` 绑定 Windows `.acmod.dll` 而在 B10 前阻断。
    4. 明确 B02～B05 单写入者接口分工与 6+ 项负例契约。
- 2026-12-16 · stage: review · PLAN-249 · outcome: pass · next: merge：
  - 独立复核全链路行号引用（`cmd_run.rs:243-260`、`ace_node_desktop.rs:73-80,3489-3497,3513-3687,9459-9474`、`ace_a2r_guest.rs:201,802,1003,1139`、`iced_a2r.rs:23-30`、`ace_host.rs:39,89`、`verify_linux_counter.py:30-89`、`linux_ipc.rs:43-112`、`shm.rs:188-260`），确认 `docs/specs/README.md` 索引可解析、`git diff --check` 无空白错误、AC-01～AC-04 均满足。

## 10. 待澄清事项

- 无。若走查发现未文档化的代码级矛盾，先记录实测现状与选项，不在 B01 内修改生产代码。
