---
plan_id: PLAN-155
status: archived
feature_name: AutoUI 示例与 AutoOS 应用 AV 启动截图审计
author: [Codex]
created_at: 2026-12-08
updated_at: 2026-12-13
plan_revision: 2
current_step: 4
total_steps: 4
depends_on: [auto-man/PLAN-005, PLAN-146]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-155 AutoUI 示例与 AutoOS 应用 AV 启动截图审计

## 0. 变更摘要

2026-12-08 r1。建立 Windows 公开 AV CLI 的逐项启动、实窗截图和异常报告合同。

## 1. 目标

核实此前公开命令覆盖，逐项用 `auto run -r av` 启动 AutoUI `examples/ui` 中的界面项目与 AutoOS 当前登记的应用。保存实际可见窗口，按项目报告编译、启动和首屏异常。

## 2. 架构方案

串行执行公开 CLI，固定 CLI 与工具二进制。以工具进程树、ACE 入口跟踪和 Windows 窗口事件交叉确认受检 ACE/AGE/AV 启动，通过原生窗口捕获首屏。每项目保存命令、启动日志、退出与清理记录，并将窗口截图链接到总表。

## 3. 技术栈

AutoMan CLI、AutoUI Tool、ACE/AGE/AV、本地 Iced、Windows HWND 和 Python。

## 4. 需求分析与背景调查

- 2026-12-08 用户授权盘点、立项、运行、截图与汇总。AutoUI 为计划主仓，AutoOS 和 AutoLang 提供只读应用清单、源和运行时。
- [AutoMan 005](../../../auto-man/docs/plans/archived/005-cli-explicit-av-run.md) 的正向公开 CLI 验证仅包括 002 与带后端的测试夹具。[AutoLang 1071](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md) 等以前的验收有生产 AV 工具和定向用例收据。历史入口与当前逐个执行的公开 CLI 是两项不同证据。
- 示例来源见 [示例归属](../specs/ui/examples-ownership.md)；产品分母使用 [AutoOS 注册表](../../../auto-os/apps.manifest)，结合 AutoOS gitlink 和外部入口源码核对。包含声明原生专用但在注册表内的产品，以实际命令结果记录兼容性。

## 5. 详细设计

扫描一级示例目录，同时覆盖有明确项目入口的嵌套夹具和无 pac.at 但有默认前端源的目录。纯工具和辅助包单独登记。AutoOS 以注册表 active 条目为主，核对在库产品入口与排除项。产品固定相对入口和本机版本。运行使用隔离数据及可写目录；对需要桌面宿主、守护进程或真实数据的首屏，记录独立启动边界。保留用户要求的 PNG、逐项日志、执行矩阵和视觉索引。

### 规范增量

纯验收调查，产品接口与规范无增量。

## 6. 测试设计

| ID | 运行与观察 |
| --- | --- |
| V-01 | 枚举候选与辅助目录，记录实际输入、来源和二进制 SHA-256。以 002 试跑核对 AV 跟踪和窗口捕获。 |
| V-02 | 为每个示例发起一次公开命令，捕获可见窗口。按编译拒绝、异常退出、超时、出窗后异常或正常分类。 |
| V-03 | 为每个产品发起同一命令，保留适用的宿主及数据边界。隔离后端与运行数据。 |
| V-04 | 对账次数、截图路径及可读性，逐张观察首屏，按复现诊断写报告。 |

## 7. 验收标准

| ID | 关闭条件 |
| --- | --- |
| AC-01 | 所有候选都进清单，运行或排除原因可复核。V-01。 |
| AC-02 | 每个示例有公开命令收据，有实窗即保存对应截图。V-02。 |
| AC-03 | 每个应用有公开命令收据，有实窗即保存对应截图。V-03。 |
| AC-04 | 汇报所有首屏检查及失败，保留证据目录、视觉索引、原图和逐项日志。V-04。 |

## 8. 执行步骤

本轮只验收，使用计划专属隔离副本和输出目录 `D:/autostack/plan-artifacts/plan-155/auto-ui/`。产品与框架无需源码改动或实现分支。

- [x] T-01 冻结矩阵、候选及采集控制，AC-01，work。
- [x] T-02 逐项启动并拍摄 AutoUI Demo，AC-02，work。
- [x] T-03 逐项启动并拍摄 AutoOS 应用，AC-03，work。
- [x] T-04 复核截图与诊断，汇总交付，AC-04，work。

## 9. 复审记录

2026-12-08 · `stage: new | plan_id: auto-ui/PLAN-155 | plan_revision: 1 | outcome: pass | next: work`。公共 CLI 审计约定按 AutoMan 005；用户同轮已授权执行。

2026-12-08 · `stage: work | plan_id: auto-ui/PLAN-155 | plan_revision: 1 | outcome: execution_done | next: review`。T-01–T-04 均执行完毕。

- AutoUI 40 个入口，20 个出窗并保存原始 PNG。10 个首屏未见明显异常，10 个首屏异常，20 个未出窗（13 个 CLI 拒绝 Rust 后端，7 个其他启动错误）。
- AutoOS 29 个 active 应用，15 个出窗并保存原始 PNG。5 个首屏未见明显异常，4 个首屏异常，6 个出窗后受服务/宿主或数据限制，14 个未出窗（12 个 CLI 拒绝 Rust 后端，2 个其他启动错误）。
- 另外执行两个 AutoOS 验证画廊。Widgets Gallery 出窗。UI Gallery 在预生成阶段触发 `ace_source_prep.rs:8458` 字节索引越界 panic，65 秒未出窗。
- `041-auto-edit` 补齐隔离副本漏带的 `packages/blueprints` 后出窗，首屏报 `invalid_slot`。AutoOS Monitor 延后 6 秒复拍，Iced 内容区和 Windows 原生窗均为空。系统设置在审计目录构建并加载外置后端后出窗，独立运行时没有默认设置服务，界面提示模块加载失败。
- 71 项均有公开命令、退出与进程清理收据。对账校验 36 个目标的 PNG 文件、尺寸及 HWND/工具 PID 与 ACE 跟踪的一致性，确认没有本计划遗留的 CLI/工具进程。公共窗口检查覆盖默认首屏与关窗。
- CLI 哈希 `ce22a346…`。主体矩阵和 AutoEdit/Monitor 复测使用 AutoUI Tool `f324dd35…`。共享二进制于 11:59 被重建，系统设置最后一次复测使用 `02c37526…`。详细指纹、启动时间和复核收据已入取证目录。
- [逐项报告](../../../plan-artifacts/plan-155/auto-ui/report.md) · [截图索引](../../../plan-artifacts/plan-155/auto-ui/index.html) · [逐项 CSV](../../../plan-artifacts/plan-155/auto-ui/results.csv) · [收据复核](../../../plan-artifacts/plan-155/auto-ui/verification.json)。原始 PNG 和逐项日志作为用户要求的交付件保留。



2026-12-13 · `stage: review | plan_id: auto-ui/PLAN-155 | plan_revision: 2 | outcome: pass（文档复核，证据目录已缺失） | next: archive`。跨仓簿记（auto-lang PLAN-1351）。

- **范围**：纯验收调查，§5 明示产品接口与规范无增量；`supersedes_spec_components` / `new_spec_components` 均为空，复核确认无需规范沉淀，也没有代码差异需要重放。
- **AC-01～04（文档对账）**：71 项 = AutoUI 40 入口 + AutoOS 29 个 active 应用 + 2 个验证画廊；出窗 36 = 20 + 15 + 1；分类计数自洽（示例 10+10+20=40，应用 5+4+6+14=29）。已归档的 [PLAN-180](180-av-71-gallery-and-dual-lane-reverification.md) §7.2/§7.3 以本计划矩阵为基线逐项重跑 71/71，并记录“155 留存图按原 CSV 核 SHA-256”“155 原图 36 张”，与本计划 §9 的 36/71 一致。
- **证据现状（如实记录）**：§9 链接的 `D:/autostack/plan-artifacts/plan-155/auto-ui/`（report.md、index.html、results.csv、verification.json 及 36 张原始 PNG）在本机已不存在，PLAN-180 的证据根同样已清理。因此本次**没有**重放任何启动或核对任何原图字节；上面对账只依据两份已归档计划的文字记录。§9 的四个取证链接现为失效链接，保留原路径作为历史记录。
- **结论**：四项验收在执行时有收据，计数与下游独立复验一致，作为 PLAN-180 的历史输入其用途已完成；原始证据缺失不改变该用途，但此后不能再用本计划的截图作新结论的依据。同意归档。

2026-12-13 · `stage: archive | plan_id: auto-ui/PLAN-155 | plan_revision: 2 | outcome: archived`。`git add`（此前未跟踪）后移入 `docs/plans/archive/`，与 PLAN-180 同目录；180 与 plans/README 的链接同步改为归档路径。

## 10. 待澄清事项

暂无。发现的问题按实际结果和限制记录，不依赖应用修复才能交付截图审计。
