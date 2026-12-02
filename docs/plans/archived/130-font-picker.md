---
plan_id: PLAN-130
status: archived
completion_kind: delivered
feature_name: FontPicker 字体选择与预览
author: [Codex]
created_at: 2026-11-26
updated_at: 2026-12-02
plan_revision: 1
current_step: 8
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/font-picker.md]
touched_goals: []
---

# PLAN-130 FontPicker 字体选择与预览

## 0. 变更摘要

将组件库路线 CL-12 纳入实施。目标与进度登记见[组件扩展路线](../../design/autoui/component-library-extension-strategy.md)。当前为 r1，8/8，已归档，交付 `74e8a391`（复审 `531809ee` 的 rebase 等价提交）。

## 1. 目标

提供可搜索的字体列表、选中/禁用状态及一段真实字体预览。先用 AutoUI 阅读设置示例验证，可按 Reader 现有 font_id、默认族与自定义字体记录薄接入。

调用方提供可用目录和允许使用的字体资源，继续负责导入、注册/装载、删除、持久化及权限。首版选择已授权可用的字体，包括宿主提供的通用族和字体资源。系统全量枚举、文件导入实现、字体格式转换、跨平台字体同名等价和可变轴编辑留后续。

## 2. 架构方案

应用的字体目录提供 id、family、显示名、来源状态及已解析预览资源。FontPicker 同一列表完成搜索、预览和确认请求。渲染用现有样式字体族或宿主已加载的资源能力，调用方持有资源寿命和最终选中值。

新增正式包 `packages/font-picker/`。同一 `.at` 交互模型用于 native VM 与 Vue，通过普通可见控件、受控参数和 JSON 消息接入。实例局部焦点和草稿独立，外部业务数据继续由调用方持有。

## 3. 技术栈

复用正式包的 package.at/pac.at 依赖机制、现有主题及标准控件。原生走实际 VM/Iced，Vue 走实际生成页和浏览器。遇到缺失机制先依据 T-01 探针选取最小通用接缝。以现有包导入和[原生验证规范](../../specs/runtime/native-vm-app-validation.md)的普通操作作为基线。

## 4. 需求分析与背景调查

2026-11-26 用户授权制定四项实施计划。本轮交付本仓计划和路线索引。后续同一计划的实施范围为本仓组件、消费示例、必要共享接缝及回归。外部源码供只读核验。当前无指定模型、预算、并行或跨仓写入安排。2026-12-02 用户通过 `/goal 完成计划130` 授权端到端执行（work → review → 有界修复 → merge，归属工作树 `D:/autostack/.wt/ui-130/auto-ui`，分支 `codex/ui-130-font-picker`，基线 `e9d4212a`）。

本次观察 auto-ui HEAD `a69a3df4fe8c75ddf8d5d0d8af33d1e9e3810fcb`。现有交付以[规范入口](../../specs/README.md)与下列源码或归档为准。T-01 复核实施基线、实际源码摘要和依赖版本。

| 已核来源 | 复用位置及差额 |
|---|---|
| `D:/autostack/auto-reader/src/front/pages/reading_page.at`（只读）的 fonts_list、FontPick、PrefFontImport、NativeFontAccepted | Reader 有默认 serif/sans/mono、字体目录与业务保存/导入。FontPicker 接入映射以 font_id 而非显示名操作，导入继续借 Reader 原 FileDialog。产品迁移由 Reader 自身计划落地。 |
| `crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs` 的 font_family 分支与 `crates/auto-ui-runtime/src/ui/iced/assets/Inter-Regular.ttf` | 原生已有字体族和内置字体路径。T-01 验证可用映射/资源寿命及实际字形，验收字体从现存、许可可核实的资源中选，不假定任意字体在两端都已装载。 |
| [FileDialog](../../specs/ui/file-dialog.md)、[主题规范](../../specs/ui/theme-scope-and-publication.md)与[渲染字体规范](../../specs/runtime/rq-render-packets-and-resources.md) | 文件选择与字体资源各沿原 owner。选择一个应用内容字体不覆盖主题字体、系统字体或另一个实例。 |

## 5. 详细设计

- props 为 fonts、selectedId、sampleText、disabled、revision、scopeId、label。fonts 记录为 {id,label,family,sourceLabel,previewKey,state,errorMessage}，id 唯一非空，state 为 available/loading/unavailable。sourceLabel 和 errorMessage 可省略。previewKey 是调用方已授权且能解析的资源键，普通字体可由宿主按 family 绑定。候选集由应用提供，空目录、重复 ID 和不可用字体原因可见。重复 ID 具名错误并阻止歧义选择。
- 本地搜索采用 label/family 子串，ASCII A-Z 折叠，非 ASCII 按原字符匹配。保持提供顺序，重复显示名用来源/族辅助区分，操作按 ID。上下键移动活跃候选，跳过不可用项，Enter 或具名确认发 selectionRequested(str)。Escape 取消活跃候选或关闭上层弹层，不修改应用字体。
- 选择消息 JSON 含 instanceToken/scopeId/baseRevision/seq/fontId。浏览或移动焦点只改变本地预览，父层接受并更新受控 selectedId 才改变已选标记和内容字体。同 ID 更换 previewKey 或 revision 使旧资源显示和操作失效。请求消费前复验字体可用。加载失败显示明确不可预览并禁用确认，现有受控选中保留。
- 预览使用固定样本文本和真实目标字体，fallback 要可区分，不作为选中的目标字体通过。用两种外形显著不同的字体作正例（T-01 固定实际资源和摘要），用不可用字体/无字形作反例，验证适用的真实字形或形状证据。同名字体按 ID，中文无目标覆盖可正常回退并显示状态。Reader 适配说明列默认族、自定义 font_id、安装状态、权重可用性及实际持久化入口。
- 实例身份绑定真实挂载，重绘稳定，卸载重建不复用。仅事件 ACK 不足以验收，普通动作须在调用方读回相应状态。相同 revision 下若影响动作的实际内容改变，仍须废弃旧动作。错误、焦点、禁用和等待态可由界面及工具发现。
- 样式用现有主题、字段和操作区。浅深色、长中文文案、420×560 窄窗按实际截图和操作核验，文字缺失按 Q-01 记录。消费方仍掌握正常页面布局。

### 界面参考图

[FontPicker 界面设计图](../../design/autoui/assets/130-font-picker-reference-v1.png)。宽面板中用勾选标记区分应用当前字体，用边框标记正在预览的候选，预览区显示真实样本文字。窄窗按列表、预览、操作栏向下排列，预览失败时提示原因并禁用确认。示例字体名称用于说明布局，实际资源由 T-01 按宿主可用字体核定。窄窗图的轮廓用来指示预览失败的资源，键盘导航仍跳过不可用项。T-03 参考布局，T-05 记录实际字形和选择读回。见[生成提示](../../design/autoui/assets/component-references-127-130-prompts.md#130-fontpicker)。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/font-picker.md | 局部实现或已有基础标签 → 统一组件、受控数据、事件和失败语义 | 一个正式包供多个应用复用 | AC-01,AC-02 |
| SD-02 | add | docs/specs/ui/font-picker.md | 分散消费 → 真实应用接入、运行矩阵和自动验收 | 固定可交付范围与运行证据 | AC-03,AC-04,AC-05 |

拟实施树 `D:/autostack/.wt/ui-130/auto-ui`，分支 `codex/ui-130-font-picker`。执行和复审使用同一树。T-01 产出新增 `docs/reviews/plan130/decisions.md`，记录最小夹具、实际依赖、命令、失败边界及下一可执行任务。

## 6. 测试设计

以下是尚待实施的用例。T-05 使定向工具测试和产品脚本可运行。实施、自检、独立评审按阶段接续，实际命令及受测版本写入收据。

| Case | AC | 真实入口与输入 | 可区分的结果 |
|---|---|---|---|
| V-01 | AC-01,AC-02 | 固定实际字体的两端预览、未知 previewKey、目标缺字 | 至少两种已加载字体可区分，正确解析；失败有占位，零虚假成功。 |
| V-02 | AC-02,AC-04 | 同名字体、键盘、搜索、撤权/旧响应、双实例和重开 | 仅正确 fontId 发请求。移除后旧节点零修改，新条目可用，另一预览和主题不变。 |
| V-03 | AC-03 | 阅读设置示例的普通选择→应用保存→实际内容重排/重开 | 内容显示采用正确字体并持久读回 ID，取消或失败不改偏好。Reader 适配以源对照留证，产品回放归后续 Reader 计划。 |
| V-04 | AC-01,AC-04,AC-05 | 正式包从第二绝对根导入运行，缺依赖对照，四平台操作及启动/关闭/重开 | 正常包闭包可复现，缺包具名失败。工具实际调用、应用读回、截图、拥有进程与端口回收齐备。 |

拟议命令。T-01 找到可用工具及实际启动配置，T-05 新增下列入口并沿现有产品门的 runner、端口和会话设施。

```text
cargo test -p auto-ui-tools --test font_picker_component
python tests/product/verify_font_picker.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <native-proof> --backend native
python tests/product/verify_font_picker.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <vue-proof> --backend vue --browser-mcp-config <config>
```

- Windows native VM、Linux native VM、Windows Vue、Linux Vue 各自留证。native 使用 `auto run -r vm` 与应用实际后端，按本轮窗口和非空 MCP 树归属操作。Vue 启动真实生成页，以普通浏览器输入及已有浏览器 MCP 提供方操作。Playwright 回放和 MCP 结果各自记录。Linux 按路线现有 VMware 方案，环境或提供方缺失记 not_run，保持对应验收开放。字体可用集合按实际宿主记录。本计划的相同资源夹具验证身份、选择与失败语义一致，每个平台的系统字体集合可不同。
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

- [x] T-01 验证现有接缝和最小消费 [✅ 已完成 2026-12-02。原生只有 generic 三档且 `style_obj` 不被消费（Vue 已支持、VM 不可达），`text`/`label` 的字体入口定为 `fontFamily` prop；键盘/IME 走既有 `onkeydown.up/down` + `onenter`；固定字体内置 Inter、系统 Georgia/Consolas（sha256 见 decisions）。见 `docs/reviews/plan130/decisions.md`。]
  - owner_stage: work。无前置待交付组件。用固定文本与两种宿主已可用、可显著区分的字体跑真实双端，记录实际字体解析/字形证据。加入未装载资源和移除当前项对照。确定模板局部字体绑定能否复用，记录最小实现接缝及 Reader 对照映射。 写 `docs/reviews/plan130/decisions.md`，记录探针入口、工具、依赖和分平台可运行路径。AC-01/04。
- [x] T-02 实现正式组件模型 [✅ 已完成 `84c3323c`/`c066583e`。`packages/font-picker/`（font_picker_util / font_picker / package.at / pac.at）：目录校验、签名、行构建、键步进、回退提示；身份、协议与 `action_epoch` 语义按 §5；tools 门 V-01/V-02 覆盖。]
  - owner_stage: work。依赖 T-01。新增 `packages/font-picker/` 下 package.at、pac.at 和组件源码。完成 §5 模型、身份和协议，由 V-01 的正反例区分行为。AC-01/02。
- [x] T-03 接入视图、键盘和语义 [✅ 已完成。wide/narrow 两布局、真实字体预览（`fontFamily` → 双端）、搜索/清除、方向键跳过不可用、Enter/Escape、禁用与等待态可见；`examples/font-picker/` 带应用读回面板与动作按钮。]
  - owner_stage: work。依赖 T-02。同包接现有主题和事件，新增 `examples/font-picker/`。完成本地草稿、焦点及可发现动作。V-01/02，AC-02/04。
- [x] T-04 迁移并验证消费者 [✅ 已完成 `examples/reading-settings-fonts`：`custom:<font_id>`、同字体再选回 `serif`、移除/卸载回落并重存、`{font_family}` 持久化读回；原生产品门 `reading-settings` 2.21 s（case）通过；Reader 适配点逐项写入 README 与 decisions §6。]
  - owner_stage: work。依赖 T-03。交付真实阅读设置示例，写明 Reader 现有目录、选择、预览和持久化的适配点。示例验证实际字体与持久读回，后续 Reader 产品迁移沿此合同。 使用 §6 真实入口检验，AC-03。
- [x] T-05 完成四平台及无人值守验收 [✅ 已完成。新增 `crates/auto-ui-tools/tests/font_picker_component.rs`（12/12，0.24–5.26 s）与 `tests/product/verify_font_picker.py`：Windows native 10/10（2.54–5.79 s；`keyboard` 记 not_run：原生 input 无 escape 接缝）、Windows Vue 10/10（2.74–4.01 s；`negative` 记 not_run：原生专用）、Vue 浏览器 MCP 驱动 not_run（无提供方）、Linux 两轨 not_run（无 runner）。逐例计时与断言见 `docs/reviews/plan130/evidence.md`。]
  - owner_stage: work。依赖 T-04。新增 `crates/auto-ui-tools/tests/font_picker_component.rs`、`tests/product/verify_font_picker.py` 及必要夹具，以 §6 命令和 V-01…04 验证。AC-01…05。
- [x] T-06 准备规范与交接 [✅ 已完成。包与两个示例 README、`docs/specs/ui/font-picker.md`（SD-01/02，`docs/specs/README.md` 已加索引行）、`docs/reviews/plan130/{decisions,evidence}.md`。]
  - owner_stage: work。依赖 T-05。产出包 README、可运行导入示例、`docs/reviews/plan130/` 证据及 SD-01/02 提案。AC-05。
- [x] T-07 独立复审 [✅ 2026-12-02 final pass（实施会话内自审，见 §9）；AC-06 pass，AC-04 partial（Linux 两轨 / Vue MCP 驱动 / 原生 Escape 记 not_run，合并阶段登记债务）]
  - owner_stage: review。依赖 T-01…06。用同一树核对版本、原消费回归与验收负控，逐项决定 AC-01…05、SD-01/02。AC-06。
- [x] T-08 合并与归档 [✅ 2026-12-02 落主 `74e8a391`、规范字节核验、债务登记、归档与清理完成]
  - owner_stage: merge。依赖 T-07 pass。落主后核验规范字节、包版本、路线链接、归档和实际清理。AC-07。

## 9. 复审记录

- 批量回归 due check：PLAN-130（÷10）触发批次的到期条件。本次未执行：落主时另一会话正在编译（cargo/rustc 13:18–13:22 起，test-discipline 要求等待），且本交付不含 auto-lang 变更；`cargo t all` 仍为 auto-lang 主检出的到期单实例门（receipt `docs/plans/.last-batch-regression.json` 覆盖 `1180` / `b267cf95`），留待空闲窗口执行，本回执不声称已运行。

2026-12-02。stage: merge | PLAN-130:r1 | outcome: **pass** | checkpoints: `prepared`, `landed`, `canonical_verified`, `archived`, `cleaned`（wt-guard clean，移除 `D:/autostack/.wt/ui-130/{auto-ui,auto-lang,auto-down,auto-web}` 与空组目录，删分支 `codex/ui-130-font-picker`，删除 `D:/autostack/plan-artifacts/plan-130/` 并刷新 `.retention/policy.json`，无 hold）| delivery_commit `74e8a3912dfaacd239e832d8465a266bd8724cc0`（rebase 自 reviewed `531809ee` 到 master `9b9101a8`，`git range-diff master..531809ee master..74e8a391` 3/3 提交全等：`84c3323c→73b4f723`、`c066583e→bdf29769`、`531809ee→74e8a391`；`--ff-only` 落主无合并提交）| canonical `docs/specs/ui/font-picker.md` sha256 前 16 位 `56983af10b06e361`（工作树 CRLF 视图为 `afd023cc17b10404`，落地 blob 为 LF——内容等价，`git show 74e8a391:` 取哈希）、`docs/specs/README.md` 索引行 `c827400457fcf88b` | archived `docs/plans/archived/130-font-picker.md` | 平台债务见 [debts.md](../debts.md#debt-017-fontpicker-的-linux-平台验收与-vue-浏览器-mcp-驱动)。

- 合并阶段实测（复用冻结提交上的本会话证据，rebase 经 `range-diff` 证明补丁全等，输入/依赖/配置未变）：tools 门 `cargo nextest run -p auto-ui-tools --test font_picker_component` 12/12（0.24–5.26 s，全部 ≤10 s）；受影响回归 `cargo nextest run -p auto-ui-runtime --lib plan449` 2/2（0.084 s）；`cargo nextest run -p auto-ui-compiler` 325/326（唯一失败 `vue_theme_container::theme_widget_projects_vars_to_container_root` 为基线既有，涉事 `script.rs`/测试文件在本计划 diff 中零改动）。产品门 Windows native 10/10（2.54–5.79 s）、Windows Vue 10/10（2.74–4.01 s），逐例计时见 `docs/reviews/plan130/evidence.md`。
- 机器占用与未重复构建：落主时另一会话正在编译（cargo/rustc 进程 13:18–13:22 起），按 test-discipline 未启动竞争构建；rebase 补丁全等，故复用已冻结基线证据，`wt-guard.ps1` 报 clean。
- 证据折叠：`docs/reviews/plan130/{decisions,evidence}.md` 随交付提交落主；原始 scratch `D:/autostack/plan-artifacts/plan-130/` 在归档后整域删除并刷新 `.retention/policy.json`，无保留 hold。
- 落地产物新鲜度观察（不隐式触发 release 构建）：主检出 `D:/autostack/auto-ui/target/debug/auto-ui-tool.exe` 早于本计划在 `auto-ui-compiler` 新增的 `fontFamily` 发射接缝；后续在主检出执行 `auto gen` / Vue 构建前需按需增量重编 `auto-ui-tool`。
- 输入漂移观察（不属本计划）：主检出 `Cargo.lock` 自本会话开始即为另一位写入者的未提交刷新（HEAD 的锁无法 `--locked` 解析当前路径依赖）；本计划提交未包含该文件，落主后主检出仍保留该未提交改动。

2026-12-02。stage: review | review_scope: final | reviewer：实施会话内自审（无独立上下文；结论由已提交代码、原始 report.json 与门输出重建，未采用实施摘要）| PLAN-130 r1 | outcome: **pass** | worktree `D:/autostack/.wt/ui-130/auto-ui` | branch `codex/ui-130-font-picker` | reviewed_commit `531809ee4ad56962b937c7b76cbd4320a2fd0461` | base `e9d4212a`（master 复审时已前进到 `16819b66`，本分支不含他人提交）| deps auto-lang `c7261b5334` / auto-down `456c86a` / auto-web `5d97406` | spec_inputs `docs/specs/ui/font-picker.md`（sha256 前 16 位 `afd023cc17b10404`，工作树内已备未发布）、`docs/specs/README.md`（`c827400457fcf88b`）| acceptance_results：AC-01 pass（移根闭包 + strict 缺依赖具名失败 + 双端生成）；AC-02 pass（tools 门 12/12 覆盖 §5 正反例：预览解析与失败占位、同名按 ID、键盘跳过、搜索折叠、同 revision 内容变化废弃旧动作、撤权失效、重复 ID 配置错误、禁用零事件、双实例、重开新身份）；AC-03 pass（`examples/reading-settings-fonts` 原生产品门读回 `custom:f0a1`→`serif` 回退与持久化）；AC-04 **partial**（Windows native 10/10、Windows Vue 10/10；Linux native / Linux Vue 无 runner、Vue 浏览器 MCP 驱动无提供方配置、原生 Escape 无 `onkeydown.escape` 接缝 → 记 not_run，对应轨道保持开放）；AC-05 pass（exit/reopen 生命周期与进程/端口回收、关闭端口有界拒绝、420×560 浅/深截图、负控、README 与规范；受影响回归 `plan449` 2/2 通过）| pending_closeout_gates：冻结基线统一回归（空闲机）、Linux 两轨与 Vue 浏览器 MCP 驱动（合并阶段登记债务）| findings：无未关闭的合同内缺陷。基线既有红：`auto-ui-compiler::vue_theme_container::theme_widget_projects_vars_to_container_root`（该断言来自 Plan 031/033，所涉 `ui_gen/vue/script.rs` 与测试文件在本计划 diff 中零改动，本计划新增的 `fontFamily`/`StyleClass::FontFamily` 路径该 fixture 不触发）| evidence：`docs/reviews/plan130/{decisions,evidence}.md`、`D:/autostack/plan-artifacts/plan-130/*/report.json`

- 本次复审执行的检查（debug/test profile，隔离 `CARGO_TARGET_DIR=D:/autostack/plan-artifacts/plan-130/target`）：`cargo nextest run -p auto-ui-tools --test font_picker_component` **12/12**（0.24–5.26 s，无 >10 s）；`cargo nextest run -p auto-ui-runtime --lib plan449` **2/2**（0.084 s，覆盖改动的样式变体匹配）；`cargo nextest run -p auto-ui-compiler` **325/326**（唯一失败为上述基线既有断言，涉事文件零改动）。产品门证据复用同一冻结提交上的本会话运行（`c531809ee` 仅新增 `docs/reviews/plan130/`，实现文件未变）。
- 新增用例耗时（≤10 s 门槛）：tools 12 例 0.24–5.26 s；产品门 native 2.54–5.79 s/例、Vue 2.74–4.01 s/例。逐例表见 `docs/reviews/plan130/evidence.md` §2–§3。
- 规范增量核对：SD-01（统一组件/受控数据/事件/失败语义）与 SD-02（真实接入/运行矩阵/自动验收）均体现在 `docs/specs/ui/font-picker.md`，含 props/记录/消息/派生语义/预览渲染缝/消费闭包/交付门；`docs/specs/README.md` 索引行已加；`new_spec_components` 与实际文件一致，`supersedes_spec_components` 为空成立（新增组件，无替代）。
- 实现边界复核：`text`/`label` 的 `fontFamily` 是计划 §5「用现有样式字体族或宿主已加载的资源能力」的最小共享接缝；`font-mono` 代码高亮由 `is_code_mono` 独占，显式字体族不劫持代码块；动态族名经 intern 表，fontdb 探测按 face 数缓存。
- 覆盖边界（记录，不阻断）：V-02「移除后旧节点零修改」以撤权后确认被拒 + 原生 `stale` 拒绝 + 重开新身份组合覆盖，未单独构造"删除后点击旧 vnode"用例；原生截图哈希只证明两种字体渲染不同，族名强证据在 Vue `getComputedStyle` 与原生 fontdb 探测。
- 工作树状态：实现提交 `531809ee`；仅 `Cargo.lock` 未提交——该漂移在计划开始前即存在于主检出（HEAD 的锁无法 `--locked` 解析当前路径依赖，另一会话的构建产物），不属于本计划改动，合并阶段按输入漂移处理。
- next：merge/T-08。

2026-12-02。stage: work | PLAN-130 r1 | outcome: pass | worktree `D:/autostack/.wt/ui-130/auto-ui` | branch `codex/ui-130-font-picker` | base `e9d4212a` | code `c066583e`（`84c3323c` 组件/接缝/门、`c066583e` 性能与双端修正）| deps auto-lang `c7261b5334` / auto-down `456c86a` / auto-web `5d97406`（只读 detached 同组树）| tasks T-01…T-06 | evidence `docs/reviews/plan130/{decisions,evidence}.md`、`D:/autostack/plan-artifacts/plan-130/` | blockers 无 | next review/T-07。

- 工作侧 AC：AC-01 移根闭包 + strict 缺依赖具名失败 + 双端生成（tools 门）；AC-02 §5 合同经 tools 门 12 例（预览正反例、同名按 ID、键盘跳过、搜索折叠、同 revision 内容变化废弃旧动作、撤权失效、重复 ID 配置错误、禁用零事件、双实例、重开新身份）；AC-03 `examples/reading-settings-fonts` 原生产品门读回 `custom:f0a1` → `serif` 回退与持久化；AC-04 Windows native 10/10、Windows Vue 10/10，`keyboard`（原生 escape 接缝）与 `negative`（Vue 原生专用）及 Vue MCP 驱动、Linux 两轨记 not_run 并保持开放；AC-05 无人值守生命周期（exit/reopen、进程与端口回收、关闭端口拒绝）、420×560 浅/深截图、负控、README 与规范。
- 实现延伸（合同内）：`text`/`label` 新增 `fontFamily` prop（schema + Vue `:style` + 原生 `StyleClass::FontFamily` + iced fontdb 解析），`font-mono` 代码高亮由 `is_code_mono` 独占；`ICED Style`/coverage/probe/parity 的穷尽匹配同步补齐。
- 受影响回归：`font_picker_component` 12/12；受检路径与既有包未改动（`text` 新增 prop 为增量）。
- 未运行：Linux native / Linux Vue（无 runner）、Vue 浏览器 MCP 驱动（无提供方配置）、原生 Escape 用例。
- 本会话测试模块与逐例计时、新增用例行为与耗时表见 `docs/reviews/plan130/evidence.md`。

2026-11-26。stage: new / PLAN-130 r1 / outcome: pass / next: work/T-01。新增 T-01…08、AC-01…07、SD-01/02。当前 0/8，静态核对来源、计划结构和引用。上述产品用例为待实施合同。

## 10. 待澄清事项

2026-12-02（review）：无待用户决策事项。AC-04 的 Linux 两轨、Vue 浏览器 MCP 驱动与原生 Escape 用例保持开放，合并阶段登记平台债务（DEBT 条目）。

2026-12-02（work）：无待用户决策事项。Linux native / Linux Vue（无 runner）、Vue 浏览器 MCP 驱动（无提供方配置）与原生 Escape 用例记 not_run，AC-04 对应轨道保持开放，由合并阶段登记平台债务。`text`/`label` 的 `fontFamily` 是计划 §5「渲染用现有样式字体族或宿主已加载的资源能力」的最小共享接缝（见 decisions §3），未改变支持范围。

当前无须用户补充产品决策。T-01 按 §5/§8 核验源码接缝、运行器与工具证据。发现共享机制缺口时记录最小复现、影响范围及归属。不同平台的不可用路径按 §6 保持显式，支持范围变更单列修订。
