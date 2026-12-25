---
plan_id: PLAN-292
status: delivered
implementation_commit: a7d2748738d6d0fd10b4ca2b9853ea531a7c3469
review_commit: 0cf155e6eebe25cb6ae7612d114bce08a28b02d5
base_commit: 0061b4b95a626ab6db5253aaecf6ddc37398f522
date: 2026-12-25
---

# PLAN-292 Delivery Report · M5 · LSP 组件事件诊断常驻回归

## Summary

UI-292 将 1454 r3 C4 的真实 `auto-lsp` 组件事件诊断探针固化为常驻集成测试 `crates/auto-lsp/tests/m5_aace_component_diagnostics.rs`（7 例），并等价抽取共享 stdio 测试辅助至 `crates/auto-lsp/tests/support/mod.rs`，保留 UI-289 原有 `m4_aace_diagnostics` 全部 10 例与显式启用语义。不改动生产后端、UI 发射、AGE、跨仓协议与 `Cargo.lock`（无 SD 项）。在 Spark Linux ARM64 上按合流后主线 `auto-lang@7f98e9c2a6` 两度于独立目录复建 `rules-v1` 与 `rules-age-component-v1` 前端包，身份与 C4 (`auto-lang@a62544e3e8`) 逐字节一致；独立复审在冻结提交 `a7d2748738` 上以 `PASS` 通过。

## Delivered Changes

- `crates/auto-lsp/tests/support/mod.rs`（新增，547 行）：等价提取 `LspCli`、`Prepared`/`prepared_or_skip`、`TempWorkspace`、独立 UTF-16 `position_oracle`/`range_slice`、`real_command`、`assert_snap_base_empty` 与 `assert_only_aace_sources`。
- `crates/auto-lsp/tests/m4_aace_diagnostics.rs`（复用 `mod support;`）：完整保留 UI-289 全部 10 例、断言、超时与 `M4_AACE_LSP=1` 显式启用语义。
- `crates/auto-lsp/tests/m5_aace_component_diagnostics.rs`（新增，1017 行）：锁定 C4 `COMP_SELECTDAY_GOOD`/`COMP_SELECTDAY_BAD`（`SelectDay(str, int)` `(.s, .d)` ↔ `(.d, .s)`）语法子集，新增 7 例覆盖正确打开清空、未保存错序双实参 UTF-16 独立区间 `(3,42)–(3,44)`→`.d` 与 `(3,46)–(3,48)`→`.s`、未保存修复清空且不改盘、协议层修复清空与迟到拒收、生产方直验 `config-mismatch`/`config-unknown`/`frontend-unknown`（退出 2、零物化）、真实 LSP 错配置与错身份不发布不回退、会话中配置失败保旧且关服清理快照。
- `docs/reviews/plan-292.md`（新增）：独立终审记录（`PASS`）。

## Inputs, Adoption & Identities

- **实现提交**：`a7d2748738d6d0fd10b4ca2b9853ea531a7c3469`（base `auto-ui/master@0061b4b95a626ab6db5253aaecf6ddc37398f522`；与 C4 `5edaca1e` 在 `crates/auto-lsp/`、`Cargo.toml`、`Cargo.lock` 零差异）。
- **独立复审提交**：`0cf155e6eebe25cb6ae7612d114bce08a28b02d5`（`docs/reviews/plan-292.md`，docs-only）。
- **只读同级构建依赖**：
  - `auto-lang`：`7f98e9c2a6839ae13bae692f6db83c4b490b60e4`（含 C4 `a62544e3e8`、1455 `67eb8bdc2d`、1458 `8267d6e1f1`；`Cargo.lock` sha256 `aba6d7b2…3016e3`）
  - `auto-parser`：`c72274ca65aeb6cad5f6ffbe3a600597f8321b4b`（同 C4）
  - `auto-web`：`f5ea2536d59ec9147fb449eab28cabcbab81c5ae`（同 C4）
  - `auto-down`：`ec81459e1beb996235032d3f077124276cb858ab`（与 `auto-ui/Cargo.lock` sha256 `6f07ec9c…cb3894` 兼容无改）
- **C4 与主线工具及前端包对照**：`git diff a62544e3e8..7f98e9c2a6 -- tests/aac-syntax/examples/m4-project-check.rs aac/` 在 `m4-project-check` 闭包内零改动。两度干净目录制备（`$P/{ordinary,component}` 与 `$P/rebuild2/{ordinary,component}`）所得身份均与 C4 逐字节一致：
  - `rules-v1`（`ordinary`）：`d7aba38612bd0ff7c4a90e70ebbb66281cd5728c0744e01bffa6aca7d61a9e17`
  - `rules-age-component-v1`（`component`）：`1da2f35d68ba6a0fc4635781c6f5276d4ea380203f3aabc769c017ea7ab2f124`

## Verification Results (Frozen `a7d2748738`, Spark Linux ARM64, dev/debug)

| Test module / actual scope | Result & counts | Prep/build | Tests | Total wall |
|---|---|---|---|---|
| `m5_aace_component_diagnostics`（复审独立重放，`M4_AACE_LSP=1`，`rules-age-component-v1`） | **PASS 7/7**（0 fail, 0 ignored） | 0.22s | 8.47s | 8.729s |
| `m5_aace_component_diagnostics`（T-04 第二干净目录 `$P/rebuild2/component`） | **PASS 7/7**（最大单测 8.221s） | 3.66s | 8.22s | 11.937s |
| `m4_aace_diagnostics`（复审空闲主机独立重放，`M4_AACE_LSP=1`，`rules-v1`） | **PASS 10/10**（最大单测 9.201s；共享并发构建首跑 7/10 超时已登记） | 0.23s | 9.40s | 9.675s |
| 显式启用且撤 `M4PC_TOOL`（`m5` / `m4`） | **预期失败 0/1 各一**（`PREPARATION MISSING: M4PC_TOOL is unset`，exit 101） | 0.24s / 0.23s | 0.00s | 0.289s / 0.276s |
| 默认 RACE 无工具（`unset M4_AACE_LSP M4PC_*`）：`auto-lsp --lib` | **23 passed / 2 既有基线失败**（`diagnostics::tests` 两项 Windows 路径断言，见 `aace-lsp-diagnostics.md` L69） | 0.22s | 0.51s | 0.763s |
| 默认 RACE 无工具：`--test integration_test --test lsp_protocol_test` | **PASS 8/8**（4/4 + 4/4） | 0.24s | 0.00s | 0.292s |
| 默认环境跳过与发现（`m4` + `m5`） | **PASS 17/17**（11 真实用例打印 `SKIP`，6 纯/伪用例运行通过） | 0.24s | 0.51s | 0.801s |

### 新增 7 例单测计时与 ≤10.000s 门禁（复审重放，dev/debug）

- `m5_lsp_component_open_good_publishes_empty`：7.546s（单测串行基线 7.734s）· PASS
- `m5_lsp_component_unsaved_swapped_args_locates_both_spans`：7.980s · PASS
- `m5_lsp_component_unsaved_repair_clears_diagnostics_and_preserves_disk`：8.001s · PASS
- `m5_lsp_component_repair_clears_prior_errors_and_refuses_late_bad_result`：0.001s · PASS
- `m5_producer_rejects_config_mismatch_unknown_and_wrong_identity_without_materializing`：0.015s · PASS
- `m5_lsp_component_bad_config_and_wrong_identity_never_publish_or_fallback`：0.488s · PASS
- `m5_lsp_component_config_failures_preserve_prior_visible_diagnostics`：8.022s · PASS

健康检查：触面零新增编译告警、`rustfmt --edition 2021 --check` 通过、`git diff --check` 干净、零符号链接、无 `/tmp` 或孤儿进程残留。

## Boundaries & Handoff to PLAN-1462

- **范围边界**：本案仅固化 `M4PC/1` 单次检查下的 LSP 组件事件诊断回归（Spark Linux ARM64、`rules-age-component-v1`、`SelectDay(str, int)` 锁定语法子集）。`M5PS/1` 持有会话、三类宿主（LSP/AGE/组件）联验归 [PLAN-1462](../../../auto-lang/docs/plans/1462-m5-aace-host-session-integration.md)；完整 `component-selectday` 由 `m4-checked-events`/UI-291 覆盖；Windows/Aunix、实机 IDE 与默认 RACE 切换归 M8.5。
- **1462 续接注记**：dev/debug 下单次 `rules-age-component-v1` 检查约 7.5–8.0s，为遵守新用例 ≤10.000s 门禁，本案将 open-good / unsaved-bad / unsaved-repair 拆为三例单检实测，并配合真实进程多步保旧与协议层迟到拒收；待 1462 接入 `M5PS/1` 持有会话降低单次检查时延后，可在单会话内连续实跑 `didOpen(GOOD) → didChange(BAD) → didChange(GOOD)`。
- **独立复建命令**：以目标 `auto-lang` 主线提交构建 `m4-project-check`（dev profile），分别 `prepare --config rules-v1` 与 `prepare --config rules-age-component-v1`，再以 `M4_AACE_LSP=1 M4PC_CONFIG=... M4PC_FRONTEND=... M4PC_IDENTITY=... M4PC_TOOL=...` 依次运行 `cargo test --offline --locked -j 4 -p auto-lsp --test m4_aace_diagnostics` 与 `--test m5_aace_component_diagnostics`（空闲主机，防共享构建争抢超时）。
