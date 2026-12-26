# PLAN-295 交付报告：M6 B6 · AGE 采用已发布 ABC 与实例执行许可

- **计划编号**：`PLAN-295`（`plan_revision: 1`，归档于 [295-m6-aace-age-session.md](../plans/archive/295-m6-aace-age-session.md)）
- **目标平台**：Spark Linux ARM64（`aarch64-unknown-linux-gnu`），产品默认保持 **RACE**，显式启用 AACE（完整保留 `open` 与 `open_checked`）。
- **合并提交（`auto-ui/master`）**：
  - 实现主提交：`f72ba22fdb14ae8902aa79ec3e02777530f46ab8`（`feat(age-ace-session): adopt PLAN-295 published ABC and execution permits`）
  - 独立复审（一次 `pass`，0 阻断项）：`049e7822346e1525bacc97553fe39b8b177acb4e`（[plan-295.md](../reviews/plan-295.md)）
- **配套语言仓提交与依赖锁**：
  - 语言仓只读构建与工具来源：`auto-lang@1675ec11f6888258e429f03bea7b424b97291d2d`（含已合入 PLAN-1470 / 1475 / 1476 / 1478）
  - `auto-ui/Cargo.lock` 差额：仅在 `age-ace-session` 下离线同步 +2 行（`"auto-host-runtime"`、`"auto-lang-ace-host"`，零外部依赖版本变动）。

## 1. 制备工具与前端包身份（`auto-lang@1675ec11f6`）

| 工件 / 配置 | 64 位十六进制身份 |
|---|---|
| `M5PS_COMPONENT_FRONTEND`（`rules-age-component-v1`） | `f434e255aa035a48f7f38b8b04d171ed0ece11da54b0d68eef2876bd87ba9456` |
| `M5PS_PACKAGE_FRONTEND`（`rules-age-package-v1`） | `bc0fdb7c2597c8fa45d7aabcfa1c647684c4ba4b190b689b26254a8d5fd0e7e5` |
| `M4CE_IDENTITY`（`compiler` / `package` / `checker`） | `708a646a…4dad` / `591db9e8…89a8c` / `m4ce-event/1` |

## 2. 冻结提交验证证据（`049e7822`，Spark Linux ARM64）

| 验证项 | 结果 | 计数 / 耗时 / 关键度量 |
|---|---|---|
| `M6_AACE_UI=1 cargo test --offline --locked -j 4 -p age-ace-session --test m6_aace_age_session` | **PASS** | **8/8 PASS**（`6.40s` 默认 / `9.67s` `--test-threads=4`，全单测 `--exact` `3.10s`～`6.34s <= 10.000s`） |
| `M6_AACE_UI=1` 且缺 `M5PS_TOOL`（fail-closed 校验） | **PASS** | 明确报 `PREPARATION MISSING: M6_AACE_UI=1 requires M5PS_TOOL`（退出 101，零静默跳过） |
| `AUTO_UI_M4_AACE=1 cargo test --offline --locked -j 4 -p age-ace-session --test m4_aace_checked_events` | **PASS** | **10/10 PASS**（`6.93s`，原 Counter `(7,7) -> (12,5)` 绿） |
| `legacy_ui_events_and_lifecycle_1297` + `s3` + `legacy_ui_reload_and_diagnostics_1297` | **PASS** | **32/32 PASS**（`15 + 3 + 14`，`0.32s`） |
| 默认全包 `cargo test --offline --locked -j 4 -p age-ace-session`（清空全部 AACE 环境变量） | **PASS** | **79/79 PASS**（`0.65s`） |
| `rustfmt --edition 2021 --check` / 新增告警 / 残留进程 | **PASS** | 零 diff、**0 警告**、`ZERO_LINGERING_PROCS` |

- **V-01 / AC-01**：真实 `Panel` 双实例：`panel-a` `[0,0,0] → Add(7) [7,0,7] → Add(5) [12,0,5]`（派发 2 次），`panel-b` 保持 `[0,0,0]`（派发 0 次）；`published_abc_blake3 == loaded_abc_blake3`；每事件 `external_process_spawns_on_dispatch == 0`、`local_race_compiles == 0`；`Counter` 零参 `Reset` 经票据与许可复位 `[0,0]`，未支持消息 `Tick` 入队前拒绝。
- **V-02 / AC-02**：同长度换字节、错版本/摘要/实例/发布方、无发布载荷、部分回显、别次请求合法载荷、错消息/参数个数/类型/`i32` 溢出、持有无许可、`CompileTimeEval`/外源/错实例/撤权许可均在预期阶段拒绝（入队前 `0` 入队，在途 `0` 执行与 `0` 提交），已提交状态 `[7,0,7]` 丝毫未污染。
- **V-03 / AC-03**：坏版 `gen2_bad_swapped.at` 发布 2 条 `source.type-mismatch` 诊断并保旧（旧实例仅在原许可有效期内运行）；修复版 `gen3_repaired.at` 原子换代（`[6,0,5]` / `[11,0,4]`）并失效旧票与旧许可；积压后撤权、跨代积压、重连（`connection_gen` 递增）、同名实例重用与关停迟到全通过；终态 `m5ps_stats().is_zero_resources() == true`、`live_instances == 0`、`active_call_leases == 0`。
- **V-04 / AC-04**：默认 RACE 与 UI-290 单次入口零退化，`rules-age-package-v1` 亦可实跑 `Panel`，跨配置与 `rules-v1` 具名拒绝。

## 3. 规范沉淀与语言仓 SVC-14 / C2 / C3 交接

- **SD-01**：[age-checked-events.md#plan-295-m6-published-abc-and-permits](../specs/runtime/age-checked-events.md#plan-295-m6-published-abc-and-permits)
- **交语言仓 SVC-14 / C2 / C3**：`age-ace-session` 已在 `auto-ui/master` 真实采纳 `M5PS/1` 持有会话、`M4CE/1` 发布 ABC、PLAN-1478 执行许可与 PLAN-1476 进程内派发（实现 `f72ba22f`，复审 `049e7822`，构建/工具语言仓 `auto-lang@1675ec11f6`）。未验范围：Windows/Aunix 与真实窗口联验（归 M8.5）；`UI-296`（组件）保持独立推进状态。
