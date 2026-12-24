---
plan_id: PLAN-289
status: delivered
implementation_commit: b59daa2bd37d64f615492969863636bf66f384a8
review_commit: e235efc37633865ecc09dcc3a3adf61533f726b6
base_commit: 494d9777cae0aa989fa260c859669b4678dd9b6b
date: 2026-12-24
---

# PLAN-289 Delivery Report · M4 · LSP 接入 AACE 工程诊断

## Summary

UI-289 完成显式 AACE 工程诊断在真实 `auto-lsp` 中的接入。显式启动配置把语言仓 1440 一期的 `m4-project-check` 作为受检诊断后端；未配置时默认 RACE 诊断、声明/补全/语义能力与现有 LSP 行为保持不变。Spark Linux ARM64 上以真实工具、真实 LSP 进程和预制备生成包验过未保存跨文件编辑、UTF-16/CRLF/emoji/EOF 位置、修复清空、失败保旧、迟到拒收、超时/取消/关服回收与私有快照清理；配置错误和工具失败均报告且不静默回退。

## Delivered Changes

- `crates/auto-lsp/src/m4_project.rs`（新增）：四环境项显式选择与运行时校验、M4PC/1 请求编码与限额/路径/同名拒绝、完整帧/载荷解码、当前快照/版本/打开代/内容/配置/包/前端身份核对、UTF-16 位置转换、`unloc` 保留且不虚构、进程启动/取消/超时回收与私有快照清理（默认 15s，可同启动配置覆盖）。
- `crates/auto-lsp/src/backend.rs`：禁用时保留原路径；启用时单飞调度、过期请求合并、读写门保护发布与文档变更、关文档/关服取消，`window/showMessage`/日志报告错误。
- `crates/auto-lsp/src/diagnostics.rs`：`DocumentSnapshot` 携带每文档 `open_epoch`；默认 RACE 诊断逻辑不变。
- `crates/auto-lsp/src/lib.rs`、`crates/auto-lsp/Cargo.toml`、`Cargo.lock`：模块声明与 `blake3`；`Cargo.lock` 按固定同级 `auto-lang@68a8f25d8` 的清单同步 `a2r-std` 依赖（去掉 `chrono`）。
- `crates/auto-lsp/tests/m4_aace_diagnostics.rs`（新增）：真实工具/进程验收、UTF-16/CRLF/emoji/EOF、注入失败、超时、关文档/关服取消清理、同名同版本重开、旧结果晚到、未定位与非法配置反例。
- `docs/specs/runtime/aace-lsp-diagnostics.md`（新增）与 `docs/specs/README.md`：SD-01 当前行为规范及入口。

## Inputs, Adoption & Identities

- 实现提交 `b59daa2b`（冻结修复版；`07206412` 为 Round 1 基线），复审 `e235efc3`（Round 2 focused re-review，Round 1 `6ee08ac2`；`docs/reviews/plan-289.md`），工作回执 `fa2e1b8e`（原始 `9ce2e0af`）与评审回执 `30c9369d`。
- 固定同级依赖：auto-lang `68a8f25d8`（1440 一期交付）、auto-parser `c72274c`、auto-web `f5ea253`、auto-down `c4c9e89`。
- 真实工具：`/home/zpm/.codex/worktrees/ui-289/auto-lang/target/debug/examples/m4-project-check`，sha256 `7ac7e32417e97a0346dee7109b2a3f5486231356abd4d1bbd8a8a5aa9f14e7b4`。
- 生成包：`/home/zpm/autostack/plan-artifacts/ui-plan-289` 中 `frontend` 与合并期新制备的 `merge-frontend`（身份一致 `265a267636d6e39b32530e4b8870ba56e8d0f60aa6ad5497ee6cd58572185107`；`IDENTITY`/`MANIFEST`/`units.bin` sha256 `5d994988…`/`6b4b242f…`/`9de68224…`）。
- 启动配置示例：`AUTO_LSP_M4_PROJECT_CHECK_TOOL=<绝对工具路径>`、`AUTO_LSP_M4_PROJECT_CHECK_FRONTEND=<绝对生成包目录>`、`AUTO_LSP_M4_PROJECT_CHECK_IDENTITY=<64 位身份>`、`AUTO_LSP_M4_PROJECT_CHECK_CONFIG=rules-v1`，可选 `AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT` 与 `AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS`。

## Verification Results

### Real AACE + Real `auto-lsp` process

- `M4_AACE_LSP=1 … cargo test --offline --locked -j 4 -p auto-lsp --test m4_aace_diagnostics -- --test-threads=4 --nocapture`：10/10 passed，8.93s（修复后冻结运行；使用新制备 `merge-frontend`）。
- 逐例时长（修复后）：未保存依赖+修复 8.61s；同名同版本重开+epoch 8.46s；注入失败保旧 4.24s；中文/emoji/CRLF 4.28s；EOF 1.91s；超时报告 0.51s（负例显式 500ms 预算）；关文档/关服取消清理 0.20s；非法配置 0.31s；纯无定位/晚到反例 <0.01s；全部低于 10s。
- 真实工具负例与正例：`util.at` 未保存 `nosuch` 输出 `bind.unresolved`（range 28..34、`source=aace`），主文档清空；修复 `return 1` 后发布空列表；磁盘原文不变；私有快照根为空；无孤儿 `m4-project-check`/`auto-lsp` 进程。
- 共享负载下首次合并门复现评审观察：3 个真实用例在 5s 预算触发 `m4.tool/timeout`；随后修复默认预算为 15s 并支持 `TIMEOUT_MS`，冻结版本复测 10/10，超时行为仍为具名报告且不发布/不清空。

### Unit / Protocol

- `cargo test --offline --locked -j 4 -p auto-lsp --lib m4_project::tests`：11/11 passed，0.51s；覆盖请求转义、路径/同名/限额拒绝、运行时配置、帧/传输损坏、版本/打开代/内容/包/配置/前端拒绝、范围/切片/声明伪造、无定位、取消/超时/启动失败回收与快照清理。

### Default selection disabled (V-04 applicability)

- 关闭显式选择（`M4_AACE_LSP`/`M4PC_*` 未设置）重放：`integration_test` 4/4、`lsp_protocol_test` 4/4；原有 lib 23/25（两项 `diagnostics::tests` 是基线已有的 Windows 路径断言，非本改动引入）；`lsp_cli_roundtrip_971` 1/2（`p971_lsp_cli_real_binary_roundtrip` 在 Linux 保持原 `ace.host/unavailable`，ACE 宿主为 Windows-only）；`lsp_ace_diagnostics_971` 在 Linux `cfg(windows)` 0 tests；`m4_aace_diagnostics` 的 5 个真实用例按显式门跳过、纯/注入用例运行通过。未把这些或 Windows/Aunix/IDE 计为已验。

### Review

- Round 1 final review：`docs/reviews/plan-289.md`（review doc commit `6ee08ac2`），PASS on `07206412`，无阻塞发现。
- Round 2 focused final review：`docs/reviews/plan-289.md` addendum（review doc commit `e235efc3`，Plan 回执 `30c9369d`），PASS on `b59daa2b`；修复差异复核无阻塞发现。

## Boundaries & Follow-ups

- 未验：Windows/Aunix 原生接入、真实 IDE/扩展实机、1432 后的受检事件诊断样本；归 M8.5-C 与 M4 联合冻结，不代签联合里程碑。
- 默认 15s 检查预算覆盖共享主机负载余量；真实工具自身 30s 上限。`SnapCleanup` 非 `NotFound` 清理失败会报告并拒绝发布，不重试（可选加固）。
- `didClose` 在关闭写门后取消在途请求；已发布前完成的读门结果按门顺序先完成，未观察到误发布/误清空（并发边界说明）。
- 原仓库 `rustfmt --check` 在基线即非全绿；本次未做无关风格清理。Windows 专属原测试与默认 Linux 失败保持记录，不改写归属。

## Landing, Roadmap & Cleanup

- 冻结实现 `b59daa2b`（`e235efc3` Round 2 复审通过）随 `auto-ui/master@e3cf2777` 快进合入（base `494d9777`）；SD-01、复审、本报告、计划簿及 UI 路线 §9 同步落位，归档移至 `docs/plans/archive/289-m4-aace-lsp-project-diagnostics.md`。
- 语言仓采用与适用范围已回填至 `docs/design/strategy/v06-m4-delivery-roadmap.md` §4A/实施顺序与 `docs/roadmap-v0.6.md`（commit `164128296d`），保留联合冻结的独立签收；Windows/Aunix/IDE 与 post-1432 event samples 未验项明确列出。
- 清理：已删 `plan-289-dev` 专树、孪生只读工作树（auto-lang `68a8f25d8`、auto-parser `c72274c`、auto-web `f5ea253`、auto-down `c4c9e89`）、`plan-artifacts/ui-plan-289`（39 files / 13,646,181 bytes）及遗留临时目录；`PLAN-289` 清理记录已登记 retention policy。所有耐久证据折叠在归档 Plan §9、复审与本报告中；无孤儿进程或私有快照残留。
