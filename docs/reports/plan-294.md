# PLAN-294 交付报告：M6 B6 · LSP 长驻工程会话与诊断持有

- **计划编号**：`PLAN-294`（`plan_revision: 1`，归档于 [294-m6-aace-lsp-session.md](../plans/archive/294-m6-aace-lsp-session.md)）
- **目标平台**：Spark Linux ARM64（`aarch64-unknown-linux-gnu`），默认保持 **RACE**，显式启用 AACE（保留 `M4PC/1` 单次路径）。
- **合并提交（`auto-ui/master`）**：
  - 实现主提交：`b3eedafd`（原 `30d410da`，`feat(auto-lsp): add PLAN-294 persistent M5PS/1 project-check session backend`）
  - 独立复审 R1（`needs_fix`）：`2d0b5c50`（原 `88e6faf5`，捕获 `F-01` 异步线程每编辑重复 BLAKE3 哈希与 `v03` 超 10s、`F-02` `v01_component` 串行对照超 10s）
  - 修复与优化：`086609e8`（原 `05733f34`，关闭 `F-01`、`F-02` 与非阻断项 #1）
  - 独立复审 R2（`pass`）：`262efc10`（原 `3e4d4e8f`，[plan-294.md](../reviews/plan-294.md)）
  - `git range-diff` 变基核对（基于 `auto-ui/master@e4b0f97f`）：4/4 精确 `=`（零冲突）。
- **配套语言仓提交与依赖锁**：
  - 语言仓只读构建与工具来源：`auto-lang@1675ec11f6888258e429f03bea7b424b97291d2d`（含已合入 PLAN-1470 / 1475 / 1476 / 1478）
  - `auto-ui/Cargo.lock` 差额：仅在 `auto-host-runtime` 下离线同步 +1 行 `"blake3"`（零外部依赖版本变动）。

## 1. 制备工具与前端包身份（`auto-lang@1675ec11f6`）

| 工件 / 配置 | 64 位十六进制身份 / 路径说明 |
|---|---|
| `M5PS_FRONTEND`（`rules-v1`） | `4b38015fd11b4257bc96d8532992e506ec2f44bb63f570d641bced7ee6ffe07c` |
| `M5PS_COMPONENT_FRONTEND`（`rules-age-component-v1`） | `f434e255aa035a48f7f38b8b04d171ed0ece11da54b0d68eef2876bd87ba9456` |
| `ORD_DIR`（`M4PC/1` `rules-v1` 对照） | `d7aba38612bd0ff7c4a90e70ebbb66281cd5728c0744e01bffa6aca7d61a9e17` |
| `COMP_DIR`（`M4PC/1` `rules-age-component-v1` 对照） | `1da2f35d68ba6a0fc4635781c6f5276d4ea380203f3aabc769c017ea7ab2f124` |

## 2. 冻结提交验证证据（`262efc10`，Spark Linux ARM64）

| 验证项 | 结果 | 计数 / 耗时 / 关键度量 |
|---|---|---|
| `M6_AACE_UI=1 cargo test --offline --locked -j 4 -p auto-lsp --test m6_aace_lsp_session` | **PASS** | **8/8 PASS**（`8.21s` 默认 / `11.29s` `--test-threads=4`，单测全 `<= 8.43s`） |
| `M6_AACE_UI=1` 且缺 `M5PS_TOOL`（fail-closed 校验） | **PASS** | 明确报 `PREPARATION MISSING: M5PS_TOOL is unset`（退出 101，零静默跳过） |
| `M4_AACE_LSP=1 M4PC_CONFIG=rules-v1 ... --test m4_aace_diagnostics` | **PASS** | **10/10 PASS** |
| `M4_AACE_LSP=1 M4PC_CONFIG=rules-age-component-v1 ... --test m5_aace_component_diagnostics` | **PASS** | **7/7 PASS** |
| 默认 RACE（清空全部 M4/M5/M6 环境变量）`integration_test` + `lsp_protocol_test` + `--lib m5_session` | **PASS** | `4/4 + 4/4 + 3/3` PASS（全量 `--lib` 26/28，仅保留既有的 2 项 Windows 路径 `diagnostics::tests` 失败） |
| `rustfmt --edition 2021 --check` / 新增告警 / 残留进程 | **PASS** | 4/4 `.rs` 零 diff、0 新增警告、`ZERO_LINGERING_PROCS` |

- **V-01 / AC-01**：真实 `auto-lsp` stdio 连续编辑稳定复用同一 `m5-project-session` PID 与会话、`seq` 严格递增；普通双文件 `util.at` UTF-16 `(0,28)..(0,34)`、CRLF/CJK/emoji/EOF 及组件三代 `SelectDay` `.d` `(3,42)..(3,44)` / `.s` `(3,46)..(3,48)` 均与独立 `M4PC/1` 对照逐项一致，修复显式清空且磁盘不变。
- **V-02 / AC-02**：覆盖迟到旧代、关闭重开、同版本换字节、启动与会话中错身份、跨工作区、取消、损坏响应及无用户代码执行；拒绝请求均保旧且不误清空，恢复后正常重检。
- **V-03 / AC-03**：30 轮连续编辑（`5.21s` 独立 / `5.81s` 并发，`confirmed_releases=30`、`confirmed_closes=1`、`remote_checks=30`、`final_stats=(sessions=0 results=0 holds=0 refs=0 rows=0 bytes=0)`、`exit_code=Some(0)`）、旧 `ResultHold` 跨替换与关会话只读存活至末次释放（`1.40s`）、超时（`m5.service/blocked` + 孙进程 `sleep 30` 回收）与外部 `SIGKILL`（`m5.service/disconnected` + 僵尸回收）重连递增 `connection_gen` 且零残留进程。
- **V-04 / AC-04**：M4+M5 混设（`m5.config/conflict`）、缺项、配置错配均零子进程且不回退；索引、符号、补全、悬停不触发会话启动。

## 3. 规范沉淀与语言仓 SVC-14 / C2 / C3 交接

- **SD-01**：[aace-lsp-diagnostics.md#plan-294-persistent-m5ps-session](../specs/runtime/aace-lsp-diagnostics.md#plan-294-persistent-m5ps-session)
- **交语言仓 SVC-14 / C2 / C3**：`auto-lsp` 已在 `auto-ui/master` 真实采纳 `M5PS/1` 长驻会话与 `auto.service-diagnostic/1` 诊断（实现 `b3eedafd`/`086609e8`，复审 `262efc10`，构建/工具语言仓 `auto-lang@1675ec11f6`）。未验范围：Windows/Aunix 与真实 IDE 实机操作（归 M8.5）；`UI-295`（AGE）与 `UI-296`（组件）保持各自独立状态。
