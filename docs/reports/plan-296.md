# PLAN-296 交付报告：M6 B6 · 组件受检实参、跨代生成与保旧

- **计划编号**：`PLAN-296`（`plan_revision: 1`，归档于 [296-m6-aace-component-session.md](../plans/archive/296-m6-aace-component-session.md)）
- **目标平台**：Spark Linux ARM64（`aarch64-unknown-linux-gnu`），默认保持 **RACE**（默认生成逐字节不变、零工具调用），显式启用 AACE（保留 UI-291 单次路径）。
- **合并提交（`auto-ui/master`）**：
  - 实现主提交：`5abf779e90e6cb0e53093a1a975003f422ee664c`（`feat(m6): implement PLAN-296 session-bound component checked events, isolated staging, and atomic publish`）
  - 独立复审 R1（`needs_fix`）：`400d0a707fbe6a72f1cdedb2412647b9fc71d20c`（捕获 `F-01` `PermitVerifyTarget` 全轴校验缺口与 `F-02` `close_session` 执行/发布撤权缺口）
  - 修复与加固：`12ed7d32369d6e6352d6395a6400e67351956fff`（关闭 `F-01`、`F-02` 与 `N-01`～`N-04`）
  - 独立复审 R2（`pass`）：`c759e82f7d5caea508f537e5f4ecf74545b6b620`（[plan-296.md](../reviews/plan-296.md)）
- **配套语言仓提交与依赖锁**：
  - 语言仓只读构建与工具来源：`auto-lang@692c796e74d29302ed208477c6db643e8f8f73e0`（含已合入 PLAN-1470 / 1474 / 1475 / 1476 / 1478）
  - `auto-ui/Cargo.lock` 与 `Cargo.toml` 差额：**0 字节改动**（`--offline --locked` 直接通过）。

## 1. 制备工具、身份与双协议组件支持边界（`auto-lang@692c796e74`）

| 工件 / 配置 | 64 位十六进制身份 |
|---|---|
| `M5PS_COMPONENT_FRONTEND`（`rules-age-component-v1`） | `f434e255aa035a48f7f38b8b04d171ed0ece11da54b0d68eef2876bd87ba9456` |
| `M4CE_IDENTITY`（`compiler` / `package` / `checker`） | `28f1aeb3…1ea2c` / `591db9e8…89a8c` / `m4ce-event/1` |
| 无头支撑库 `M4_EVENTS_HARNESS` | `scripts/m4_prepare_event_harness.sh` → `libauto_ui_runtime.rlib`（247,546 字节） |

- **原样本 vs 双协议新样本分列**：原 UI-291 7 发送 `Calendar`（含行内 `if`、`for cell in [3, 5]`、`onchange: .Touch($event)`）完整保留于 `m4_aace_component_event_arguments`（10/10 绿），在 `M5PS/1` 锁定 1429 `age-component` 文法中诚实记录拒绝（`rc=16`, `CHECK syntax 50`）；新双协议真实 `widget Calendar`（856B，5 条带参发送，非 `node` 替代）同时通过 `M5PS/1`（`PUBLISH 856`）、`M4CE/1`（`status=ok`）、`RustGenerator` 与无头编译实跑。

## 2. 冻结提交验证证据（`c759e82f`，Spark Linux ARM64）

| 验证项 | 结果 | 计数 / 耗时 / 关键度量 |
|---|---|---|
| `M6_AACE_UI=1 cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --test m6_aace_component_session` | **PASS** | **8/8 PASS**（`8.97s` 并行，全单测 `<= 8.68s <= 10.000s`） |
| `M6_AACE_UI=1` 且缺 `M5PS_TOOL`（fail-closed 校验） | **PASS** | 报 `fail-closed config: 'M5PS_TOOL' is not set`（退出 101，零静默跳过） |
| `M4_AACE_EVENTS=1 ... --test m4_aace_component_event_arguments` | **PASS** | **10/10 PASS**（`0.76s`） |
| `cargo test --offline --locked -j 4 -p auto-ui-compiler --lib` | **PASS** | **1231/1231 PASS**（2 项既有 ignored，`1.79s`） |
| `cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --lib m4_checked_events` | **PASS** | **3/3 PASS**（`0.00s`） |
| `rustfmt --edition 2021 --check` / 新增告警 / 残留进程 | **PASS** | 零 diff、**0 警告**、`ZERO_LINGERING_PROCS` |

- **V-01 / AC-01**：双协议 `widget Calendar` 5 条发送按半开作者区间唯一绑定，纯生成零验证运行，无头编译执行验证 `SelectDay(str, int)` 实参顺序、值、分支与单次求值（`selected="yes-g1", idx="7", hits="3", dispatched=4`）。
- **V-02 / AC-02**：Gen 2 只互换两实参，独立定位两处 `source.type-mismatch`（`364..368`、 `370..379`），Gen 1 清单与逐文件 SHA-256 逐字节保真且 `PublishedArtifact::reopen` 可重开复跑；Gen 3 修复改值（`selected="yes-g3", idx="23"`）经绑定新 `candidate_artifact_digest` 许可原子替换发布，旧票/旧候选/旧重开句柄全被拒；注入生成、编译、运行失败均保旧且零暂存残留。
- **V-03 / AC-03**：预热缓存后撤权、换前端/M4CE 身份、错请求、同名异包、同字节异代、跨文件区间、外源会话/错快照全轴目标（F-01）、执行前与中途中止关会话（F-02）、`ResultHold` 自授/`ComponentExecute`/换候选摘要、真实 `M5PS/1` 取消后迟到、断线重连恢复均全通过，终态服务资源与暂存目录全部归零。
- **V-04 / AC-04**：默认 RACE 生成逐字节等于 `RustGenerator::new()` 基线且零工具调用；未验项明确列明为无头替身（非真窗 Iced 渲染）、视图层 `for` 循环、非输入 `$event` 闭包槽及 Windows/Aunix（归 M8.5）。

## 3. 规范沉淀与语言仓 SVC-14 / C2 / C3 交接

- **SD-01**：[native-codegen-semantics.md#plan-296-component-session-and-atomic-publish](../specs/runtime/native-codegen-semantics.md#plan-296-component-session-and-atomic-publish)
- **交语言仓 SVC-14 / C2 / C3**：**M6 B6 三案（UI-294 LSP、UI-295 AGE、UI-296 组件）已 3/3 全部归档并合入 `auto-ui/master`**（本案实现 `5abf779e`/`12ed7d32`，复审 `c759e82f`，构建/工具语言仓 `auto-lang@692c796e74`），可供语言仓 C2/C3 按实际提交复验。
