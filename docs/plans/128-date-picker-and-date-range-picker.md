---
plan_id: PLAN-128
status: drafting
feature_name: DatePicker 与 DateRangePicker 日期选择
author: [Codex]
created_at: 2026-11-26
updated_at: 2026-11-26
plan_revision: 1
current_step: 0
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/date-picker.md]
touched_goals: []
---

# PLAN-128 DatePicker 与 DateRangePicker 日期选择

## 0. 变更摘要

将组件库路线 CL-11 纳入实施。目标与进度登记见[组件扩展路线](../design/autoui/component-library-extension-strategy.md)。当前为 r1，0/8。

## 1. 目标

提供单日期和日期范围的可输入、可清除、可键盘/MCP 操作的日历组合。复用现有 Calendar 和 016 的日期网格算法，首批迁移 016 的日期选择与月份导航。

日期是无时区的公历日历值。首版范围为公历 0001–9999 年，默认周日起始，可显式设置周一。支持规范输入 YYYY-MM-DD。时间、时区、重复日程、格式猜测和本地系统日历弹窗留后续。

## 2. 架构方案

应用持已确认日期及上下界。共享日期函数负责解析、公历计算、日期比较和月格投影。单日期和范围共用同一月份/键盘/校验逻辑，使用标准输入、按钮、同应用弹层及现有主题。

新增正式包 `packages/date-picker/`。同一 `.at` 交互模型用于 native VM 与 Vue，通过普通可见控件、受控参数和 JSON 消息接入。实例局部焦点和草稿独立，外部业务数据继续由调用方持有。

## 3. 技术栈

复用正式包的 package.at/pac.at 依赖机制、现有主题及标准控件。原生走实际 VM/Iced，Vue 走实际生成页和浏览器。遇到缺失机制先依据 T-01 探针选取最小通用接缝。以现有包导入和[原生验证规范](../specs/runtime/native-vm-app-validation.md)的普通操作作为基线。

## 4. 需求分析与背景调查

2026-11-26 用户授权制定四项实施计划。本轮交付本仓计划和路线索引。后续同一计划的实施范围为本仓组件、消费示例、必要共享接缝及回归。外部源码供只读核验。当前无指定模型、预算、并行或跨仓写入安排。

本次观察 auto-ui HEAD `a69a3df4fe8c75ddf8d5d0d8af33d1e9e3810fcb`。现有交付以[规范入口](../specs/README.md)与下列源码或归档为准。T-01 复核实施基线、实际源码摘要和依赖版本。

| 已核来源 | 复用位置及差额 |
|---|---|
| `examples/ui/016-calendar/src/front/{app.at,calendar_store.at,calendar_util.at}` | 应用当前使用 build_month_grid 与 SelectDay。抽取纯日期运算并保留 016 日程/已选日的应用行为。按不同后端核对星期/除法及月份跨年。 |
| `crates/auto-ui-compiler/schema/aura.at` 的 calendar、date-picker-trigger 与 `crates/auto-ui-runtime/src/ui/aura_view_builder/tracked.rs` 的 convert_calendar | 已有 Vue 映射与原生月格。原生该转换用 onclick=None 绘制日期容器，所以显示有格子不足以证明可选。优先复用现成可操作路径，必要时以 016 的可点击日期按钮组合月格。 |
| auto-os 只读 `widgets-gallery/src/front/pages/datepicker.at` 与[主题规范](../specs/ui/theme-scope-and-publication.md) | 旧画廊是日期外观/交互参考。正式包沿已有主题与焦点语义，应用迁移限本仓。 |

## 5. 详细设计

- 单日期 props 为 value:str，范围 props 为 startDate/endDate:str。共用 minDate/maxDate/today/revision/disabled/readOnly/allowClear/weekStart。空值表示未选，无边界用空串，上下界均包含。today 由宿主提供本地日历日，可留空。初始月依次取当前合法选择、today、minDate、maxDate，再回退 2000-01，并按配置边界夹取。没有 today 时省略今日标记。夹具固定该值，日期算法以日历字段计算，月格导航在公历范围内停住。
- 普通事件 changed(str) 为 JSON，含 instanceToken/baseRevision/seq。单选含 value，范围含 startDate/endDate。一轮合法确认最多一条，清空经 allowClear 发送全空。范围草稿只选起点时不写业务，点选反序日期时将两端排正再等待确认，手输反序以错误提示留草稿。相同值确认不重复通知。外部 revision/当前值真实变化时废弃旧草稿与动作。
- 无效文本、不存在的日、半空范围、越界和 minDate>maxDate 分别给输入或配置错误。错误态保留原值，范围两端要么均空要么都合法。左右移动一天、上下移动一周，前后月有具名按钮。Enter 只提交已完整有效的当前草稿，Esc/取消放弃，组合输入的 Enter 不提前提交，Tab 可到所有字段和按钮，关闭恢复焦点。
- 2000-02-29 可提交，1900-02-29/2023-02-29 不可提交。2024-12-31→2025-01-01 应为相邻日。范围夹具 2024-02-28…2024-03-01 横跨闰日且两端保留，时区不同的 runner 输出同样日期。独立示例提供可读回的单日期和日期范围，016 验证实际所选日期/业务日程不串。
- 实例身份绑定真实挂载，重绘稳定，卸载重建不复用。仅事件 ACK 不足以验收，普通动作须在调用方读回相应状态。相同 revision 下若影响动作的实际内容改变，仍须废弃旧动作。错误、焦点、禁用和等待态可由界面及工具发现。
- 样式用现有主题、字段和操作区。浅深色、长中文文案、420×560 窄窗按实际截图和操作核验，文字缺失按 Q-01 记录。消费方仍掌握正常页面布局。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/date-picker.md | 局部实现或已有基础标签 → 统一组件、受控数据、事件和失败语义 | 一个正式包供多个应用复用 | AC-01,AC-02 |
| SD-02 | add | docs/specs/ui/date-picker.md | 分散消费 → 真实应用接入、运行矩阵和自动验收 | 固定可交付范围与运行证据 | AC-03,AC-04,AC-05 |

拟实施树 `D:/autostack/.wt/ui-128/auto-ui`，分支 `codex/ui-128-date-picker-and-date-range-picker`。执行和复审使用同一树。T-01 产出新增 `docs/reviews/plan128/decisions.md`，记录最小夹具、实际依赖、命令、失败边界及下一可执行任务。

## 6. 测试设计

以下是尚待实施的用例。T-05 使定向工具测试和产品脚本可运行。实施、自检、独立评审按阶段接续，实际命令及受测版本写入收据。

| Case | AC | 真实入口与输入 | 可区分的结果 |
|---|---|---|---|
| V-01 | AC-01,AC-02 | 两端实际运行的单日期、范围、数值边界和同源日期运算 | 跨月、跨年、闰日正确。构造不存在日期和越界对照，零错误提交。 |
| V-02 | AC-02,AC-04 | 输入、普通月格动作、键盘、清空、半范围关闭和外部更新 | 选择确认只写一次完整日期，取消零写，旧会话不覆盖新值。两端普通控件和 MCP 读回。 |
| V-03 | AC-03 | 016 真实月份与选择及独立日期范围例 | 正常页面显示实际选中日，日程保持。明确日历日与业务数据的所有权。 |
| V-04 | AC-01,AC-04,AC-05 | 正式包从第二绝对根导入运行，缺依赖对照，四平台操作及启动/关闭/重开 | 正常包闭包可复现，缺包具名失败。工具实际调用、应用读回、截图、拥有进程与端口回收齐备。 |

拟议命令。T-01 找到可用工具及实际启动配置，T-05 新增下列入口并沿现有产品门的 runner、端口和会话设施。

```text
cargo test -p auto-ui-tools --test date_picker_and_date_range_picker_component
python tests/product/verify_date_picker_and_date_range_picker.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <native-proof> --backend native
python tests/product/verify_date_picker_and_date_range_picker.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <vue-proof> --backend vue --browser-mcp-config <config>
```

- Windows native VM、Linux native VM、Windows Vue、Linux Vue 各自留证。native 使用 `auto run -r vm` 与应用实际后端，按本轮窗口和非空 MCP 树归属操作。Vue 启动真实生成页，以普通浏览器输入及已有浏览器 MCP 提供方操作。Playwright 回放和 MCP 结果各自记录。Linux 按路线现有 VMware 方案，环境或提供方缺失记 not_run，保持对应验收开放。日期值在不同时区/不同平台逐字节一致，系统本地时钟仅影响调用方传入的 today。
- 由当前 live 树发现实际节点，走当前会话普通 action/type/keyboard，在应用状态或正常持久层读取结果。旧节点和失败用例配当前有效正例。原生通过正常工具操作，无系统前台焦点前置。驱动不使用直接改状态或调用内部 handler 模拟用户成功。
- 无人值守脚本用隔离数据、独立端口/浏览器配置和有限等待。正常退出后验证本轮拥有的进程与端口释放，重开并触发一次有效动作。失败保留最后树、日志与截图并清理自有进程。每格 report.json 记录实际命令、程序与包版本摘要、断言、失败负控、视觉和重开。已关闭端口的 MCP 负控要求有界连接拒绝。缺运行或实际业务读回不得汇总为通过。

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
|---|---|---|
| AC-01 | work | 正式包两端可导入、运行和移根。对比缺依赖及现有注册入口。 |
| AC-02 | work | §5 组件状态、身份、键盘和消息合同经 §6 正反例实测，合法操作与调用方读回一致。 |
| AC-03 | work | 真实消费者接入正式包，原业务路径和本计划目标均有应用读回。 |
| AC-04 | work | 四平台逐项验证普通操作、MCP、业务结果及负控。平台/提供方验收缺失单列。 |
| AC-05 | work | 无人值守生命周期、实际截图、受影响回归、正式包用法和增量提案可复核。 |
| AC-06 | review | 独立复审按实际实现提交核对 AC-01…05 与 SD，必需条件均有证据。 |
| AC-07 | merge | 以评审版本落主，沉淀正式规范及路线、归档和清理收据。 |

## 8. 执行步骤

若执行环境提供任务列表，实施前登记以下任务 ID。

- [ ] T-01 验证现有接缝和最小消费
  - owner_stage: work。无前置待交付组件。用 016 的一个月格与标准输入走真窗口/浏览器的选择、输入、确认、取消及应用日期读回。用 2024-02 和跨年探针核对同源运算，记录可复用月格路径和键盘焦点接线。 写 `docs/reviews/plan128/decisions.md`，记录探针入口、工具、依赖和分平台可运行路径。AC-01/04。
- [ ] T-02 实现正式组件模型
  - owner_stage: work。依赖 T-01。新增 `packages/date-picker/` 下 package.at、pac.at 和组件源码。完成 §5 模型、身份和协议，由 V-01 的正反例区分行为。AC-01/02。
- [ ] T-03 接入视图、键盘和语义
  - owner_stage: work。依赖 T-02。同包接现有主题和事件，新增 `examples/date-picker/`。完成本地草稿、焦点及可发现动作。V-01/02，AC-02/04。
- [ ] T-04 迁移并验证消费者
  - owner_stage: work。依赖 T-03。迁移 016 Calendar 的日期导航/选择，并在独立示例消费 DateRangePicker。复查 016 原月格/日程和主题表现。 使用 §6 真实入口检验，AC-03。
- [ ] T-05 完成四平台及无人值守验收
  - owner_stage: work。依赖 T-04。新增 `crates/auto-ui-tools/tests/date_picker_and_date_range_picker_component.rs`、`tests/product/verify_date_picker_and_date_range_picker.py` 及必要夹具，以 §6 命令和 V-01…04 验证。AC-01…05。
- [ ] T-06 准备规范与交接
  - owner_stage: work。依赖 T-05。产出包 README、可运行导入示例、`docs/reviews/plan128/` 证据及 SD-01/02 提案。AC-05。
- [ ] T-07 独立复审
  - owner_stage: review。依赖 T-01…06。用同一树核对版本、原消费回归与验收负控，逐项决定 AC-01…05、SD-01/02。AC-06。
- [ ] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 pass。落主后核验规范字节、包版本、路线链接、归档和实际清理。AC-07。

## 9. 复审记录

2026-11-26。stage: new / PLAN-128 r1 / outcome: pass / next: work/T-01。新增 T-01…08、AC-01…07、SD-01/02。当前 0/8，静态核对来源、计划结构和引用。上述产品用例为待实施合同。

## 10. 待澄清事项

当前无须用户补充产品决策。T-01 按 §5/§8 核验源码接缝、运行器与工具证据。发现共享机制缺口时记录最小复现、影响范围及归属。不同平台的不可用路径按 §6 保持显式，支持范围变更单列修订。
