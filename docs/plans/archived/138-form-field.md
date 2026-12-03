---
plan_id: PLAN-138
status: archived
feature_name: FormField 共用表单字段
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-03
plan_revision: 2
current_step: 8
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/form-field.md]
touched_goals: []
---

# PLAN-138 FormField 共用表单字段

## 0. 变更摘要

统一复用现有输入组件时的字段标签、说明、必填、错误和焦点反馈。以 PromptDialog 与 PropertyInspector 的真实字段交付证据。

## 1. 目标

在原生与 Vue 中由同一字段声明表达控件名称、帮助与错误，支持应用校验失败后将焦点交回指定字段。首版覆盖文本、数值、日期和 137 的可搜索选择。验证规则、草稿、提交事务、权限和数据保存由字段使用方继续控制。按现有组件能力实现一字段一主交互入口。

## 2. 架构方案

共用字段包负责标签、文本反馈、关联和请求聚焦的语义。应用传入稳定字段 ID、当前错误、必填/禁用状态以及必要的焦点请求。子控件继续处理编辑、输入法、动作与提交。容器与控件组合沿现有 slot、原生焦点与 Vue DOM 关联机制。

## 3. 技术栈

使用 AutoUI .at 源包、语义主题、VM 焦点管理和生成 Vue。用当前已交付控件做消费门，原生使用 MCP，Vue 同时使用 Playwright 与浏览器 MCP。

## 4. 需求分析与背景调查

基线 AutoUI `e9d4212a` 与 AutoOS `38a972c`。2026-12-02 用户授权起草计划。未来实现范围为 AutoUI 本仓正式包、纳入的消费者与定向测试。AutoOS 画廊仅作只读来源。

- [内置 schema](../../crates/auto-ui-compiler/schema/aura.at) 已有 form、form_field、form_label、form_message 等标签。[画廊 Form 页](../../../auto-os/widgets-gallery/src/front/pages/form.at) 和 [104](archived/104-autoui-u02-pages-and-forms-av-vue.md) 提供既有表单基线；[005 Login](../../examples/ui/005-login/src/front/app.at) 展示多字段校验回写模式。
- [PromptDialog](../../packages/prompt-dialog/prompt_dialog.at) 已有 label 与 validationMessage，同时用独立文字投影错误与提交状态。[PropertyInspector](../../packages/property-inspector/property_inspector.at) 已投影分组、字段错误和现有控件。[087 NumericField](../specs/ui/numeric-fields.md) 与 [128 DatePicker](../specs/ui/date-picker.md) 提供控件草稿/提交规则。
- [136](archived/136-ace-gaps-and-overlay-focus-return.md) 可作为焦点操作锚点参考，不能代替字段级绑定验证。独立 T-01…03 可基于现有输入先做；T-04 的 ComboBox 联验依赖 [137](137-searchable-combobox.md) 提供可消费版本。

## 5. 详细设计

- 拟建 `packages/form-field/`，公开名优先 `FormFieldLayout` 以避开内置标签。T-01 用真窗口与真实生成页面验证名称和 slot 传递，列出内置标签保留面。用已有焦点目标与 label/description/error 支持，平台尚缺的接缝限于证明实际缺口的最小面。
- 每字段一个可稳定寻址的主控件。分别保留业务 fieldId、挂载实例与主控件 target ID，标签、帮助与错误引用限定在本实例。Vue 在实际输入或触发器验证可访问名称、说明及无效状态，VM 从普通控件树读回名称、字段状态和实际焦点。对日期和可搜索选择，使用现有控件公开的触发器作为字段焦点入口，控件自己管理其弹层焦点。组件只描述和寻址，草稿及输入动作由子控件持有。
- 字段渲染应用传入的状态。应用发布校验错误后发送带表单/记录身份和序号的目标焦点请求，只对当前已挂载、启用且仍有错误的目标响应一次。已有控件和宿主负责移除节点时的正常焦点回退。异步业务拒绝保留控件里的值，也保持兄弟字段的错误状态。
- 两个消费者只迁移展现及关联。PromptDialog 的 pending、拒绝及单次提交沿 094；PropertyInspector 首次迁移一个文本和一个数值字段，保留修订、撤销及独立提交。项目示例同时验证 DatePicker 与 137 组合。字段外壳与 PropertyInspector 既有动态模型互补。
- 新增包依赖必须在被迁移包、示例及隔离 runner 完整声明。复用现有导入闭包检查，核对独立安装和移根。不得靠工作目录或仓库恰好相邻来解析。

### 界面参考

[界面参考图](../design/autoui/assets/138-form-field-reference-v1.png)。左侧参考 PromptDialog 标签、错误提示和独立焦点，右侧参考不同字段的堆叠节距，下方参考窄窗深色错误态。右侧的日期和选择框是组合示例。PropertyInspector 首批迁移文本与数值字段，日期沿 128 的 ISO 输入合同，单位和按钮状态由控件与应用决定。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
| --- | --- | --- | --- | --- | --- |
| SD-01 | add | docs/specs/ui/form-field.md | 局部标签和错误文本 → 字段身份、关联、焦点与状态语义 | 统一普通表单与复合字段 | AC-01…05 |

## 6. 测试设计

| Case | AC | 入口与输入 | 观察与判据 |
| --- | --- | --- | --- |
| V-01 | AC-01/02 | 新表单示例中 A、B 同名且各有自己的帮助和错误，两个控件相邻并可分别聚焦 | 两个实际控件的名称、说明、错误关系指向各自内容；修改 A 的错误后 B 内容与关联不变。两端核对定位、文本和焦点。 |
| V-02 | AC-02/03 | 表单提交令 B 无效并请求聚焦。把焦点移回 A，逐项验证更换记录、重复请求及隐藏或禁用 B | 第一个有效请求将焦点移到 B；负控保持 A 的焦点。恢复有错误的可用 B 并发布新请求后成功。期间既有草稿仍可读。 |
| V-03 | AC-03/04 | 用 PromptDialog 真实提交入口遇到业务拒绝，修正后重提；两个 PropertyInspector 字段分别编辑 | 每次显式提交至多一次；pending 保留及错误读回正确；两个字段的请求与业务 ID 不串写。 |
| V-04 | AC-04 | 同一新示例分别输入数值、日期，打开 137 选择并确认 | child 控件按它自己的语义处理组合键，字段外壳保留真实值与错误；点击选项后的 ID 由应用读回。 |
| V-05 | AC-01/05 | 两个正式消费者分别从第二绝对根加载，核对浅深与 420×560 后退出重开 | 迁移后的包依赖闭包、错误可读和窄窗焦点通过。缺字段包具名失败，旧会话动作拒绝，新会话正常，资源回收。 |

复用 [PromptDialog 产品门](../../tests/product/verify_prompt_dialog.py)、[PropertyInspector 产品门](../../tests/product/verify_property_inspector.py) 的业务断言及 [129 runner](../../tests/product/verify_search_field_and_filter_bar.py) 的准备、浏览器 MCP 和收尾模式。T-05 拟增 `crates/auto-ui-tools/tests/form_field_component.rs` 和 `tests/product/verify_form_field.py`，包括 `--prepare`、`--backend native|vue`、`--case`、`--driver playwright|mcp`、`--browser-mcp-config`。新门与既有门只选择各自影响范围。拟新增用例尚未执行。

T-05 交付后，以 V-02 / 校验焦点 为起点复跑。拟支持的命令形态如下，`<case>` 使用 runner 登记的单用例标识。执行与准备参数保持相同，四轨各用独立输出目录。

```text
python tests/product/verify_form_field.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case> --prepare
python tests/product/verify_form_field.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case>
```

原生运行使用 AutoUI MCP；Vue 运行在已准备的目录另加 `--driver playwright` 或 `--driver mcp --browser-mcp-config <config>`。同一轨上两种浏览器驱动使用独立的运行/输出记录，绑定相同准备身份。

### 平台与运行要求

| 验收轨 | 实际入口与证据 |
| --- | --- |
| Windows 原生 VM | 用已绑定源码和工具的 `auto run -r vm` 开启真窗。AutoUI MCP 从当前会话的可见树发现普通控件，通过点击、输入和键盘操作，核对应用读回。 |
| Linux 原生 VM | 按现有 Linux runner 配置使用真窗和同一源夹具，验证键盘、MCP 和生命周期。若用 X11，记录会话类型和窗口归属。Windows 结果单独记载。 |
| Windows Vue | 使用正式入口生成 Vue，显式准备开发构建。真实 Chromium 中分别运行 Playwright 与浏览器 MCP，记录页面、普通动作和应用读回。 |
| Linux Vue | 在 Linux 上准备并运行同一生成入口，分别验证真实浏览器里的 Playwright 与浏览器 MCP，保留独立收据。 |

四轨均为计划发布门。runner 或浏览器 MCP 提供方缺席时具名记为 `not_run`，验收保留开放。准备阶段钉住源码、依赖、工具与生成产物摘要，执行阶段拒绝过期或缺失的工件。新增用例逐项记录首末时刻、结果、诊断和截图路径，含启动、操作、退出及清理的单用例墙钟 ≤10 秒。构建、安装依赖和冷准备单独计时，测试器不隐式构建，也不修改应用 Store 充当普通操作。新会话使用隔离目录和自有端口，只清理该用例创建的进程、窗口、浏览器上下文及服务，核对退出码和端口回收。

## 7. 验收标准

| ID | owner_stage | 验收结果 |
| --- | --- | --- |
| AC-01 | work | 两端真实导入、slot 和旧内置标签兼容；迁移后消费者可从第二绝对根加载完整依赖。 |
| AC-02 | work | 标签、说明、错误和必填语义可读，重复显示名的两个字段有正确独立的关联。 |
| AC-03 | work | 校验后焦点、无效请求、旧身份、草稿与受控提交均有正负控。 |
| AC-04 | work | PromptDialog 和 PropertyInspector 的实际业务动作通过；数值、日期与可搜索选择组合读回通过。 |
| AC-05 | work | 四轨实际普通操作、MCP、主题/窄窗、无人值守回收与重开验证通过。 |
| AC-06 | review | 候选提交的 AC-01…05、测试时间与 SD-01 有独立复审结果。 |
| AC-07 | merge | 正式包和规范落主，路线更新与归档清理可核验。 |

## 8. 执行步骤

执行环境提供任务列表时，开工前登记以下任务 ID。

- [x] T-01 核验字段关联与焦点接缝
  - owner_stage: work。先在复用的 005/画廊语义形态上做两字段最小包。证明 shell/slot 中两个真实输入可分别关联；对照动态 ID、实际标签和校验聚焦，记录 Vue DOM 与 VM 控件树的来源，以及 PromptDialog 的原主控件入口。T-01…03 可独立推进，137 接缝留 T-04。AC-01…03。
- [x] T-02 实现受控字段外壳
  - owner_stage: work。依赖 T-01。新增正式包与最小示例，覆盖 V-01/02 的独立身份、错误及焦点。AC-01…03。
- [x] T-03 迁移两个现有消费者
  - owner_stage: work。依赖 T-02。迁移 PromptDialog 一个字段、PropertyInspector 文本和数值各一，更新已迁移包的依赖闭包，重放 V-03。AC-03/04。
- [x] T-04 验证复合控件与包移根
  - owner_stage: work。依赖 T-02/03 与 137 可消费版本。用真实 NumericField、DatePicker、SearchableSelect 跑 V-04，核对移根解析。AC-01/04。
- [x] T-05 完成四轨自动验收
  - owner_stage: work。依赖 T-03/04。实现拟新增工具/产品门，复用 094/092 受影响的真实操作及 V-01…05，保存四轨独立收据。AC-01…05。
- [x] T-06 准备规范与接入说明
  - owner_stage: work。依赖 T-05。包说明、示例、SD-01 及依赖闭包说明与真实实现一致。AC-01…05。
- [x] T-07 独立复审
  - owner_stage: review。依赖 T-01…06。核候选提交、两个真实消费者、负控与规范增量。AC-06。
- [x] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 通过。落主核验、路线与归档机制、清理收据。AC-07。

## 9. 复审记录

2026-12-02。stage: new | plan_id: PLAN-138 | plan_revision: r1 | outcome: pass | tasks: T-01…08 | acceptance: AC-01…07 | spec_delta: SD-01 | next: work / T-01。拟工作树 `D:/autostack/.wt/ui-138/auto-ui`，分支 `codex/ui-138-form-field`。本次仅静态核对合同与源码。

2026-12-02。stage: new | plan_id: PLAN-138 | plan_revision: r2 | outcome: pass | next: work / T-01。基于 AutoUI `a2bcffde` 静态复核，明确业务字段、挂载身份和实际焦点目标的关系。补两个同名字段与无效焦点请求的否定判据，以及 T-04 对 137 可消费版本的依赖和参考图。维持既定四轨发布门和 0/8，产品用例待执行。

2026-12-03。stage: goal | plan_id: PLAN-138 | plan_revision: r2 | round: 1 | from: drafting | to: executing | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-138/auto-ui | commit: ac82e0e5 | next: work / T-01。PLAN-137 已合入归档；按 `/goal` 授权顺序启动 PLAN-138 并创建工作树。

2026-12-03。stage: work | plan_id: PLAN-138 | plan_revision: r2 | outcome: pass | worktree: D:/autostack/.wt/ui-138/auto-ui | branch: codex/ui-138-form-field | base: ac82e0e5 | code: a90b7b60b728a9b343bba2280446dd005352a8b7 | tasks: T-01…06 | evidence: docs/reviews/plan138/{decisions,evidence}.md | next: review / T-07。cargo test form_field_component 4/4 (8.34s)；Windows Native VM 9/9 (2.541–6.312s)；Windows Vue Playwright 9/9 (0.970–1.944s)；Linux 两轨与 Vue Browser MCP 记 not_run。

2026-12-03。stage: review | review_scope: final | plan_id: PLAN-138 | plan_revision: r2 | outcome: pass | reviewed_commit: a90b7b60b728a9b343bba2280446dd005352a8b7 | spec: docs/specs/ui/form-field.md | next: merge / T-08。独立复审子代理验证 AC-01..05、PromptDialog/PropertyInspector 迁移、负控、≤10s 预算及 SD-01 一致性，无阻塞发现。

2026-12-03。stage: merge | plan_id: PLAN-138 | plan_revision: r2 | outcome: pass | delivery_commit: a90b7b60b728a9b343bba2280446dd005352a8b7 | spec: docs/specs/ui/form-field.md | archived: docs/plans/archived/138-form-field.md | next: done。已 `--ff-only` 合入 master，更新组件路线与 DEBT-019，归档计划并清理 ui-138 工作树与临时产物。

## 10. 待澄清事项

T-01 确认原生可发现名称、焦点穿过复合组件的真实支持与最小接缝。T-04 使用 137 的实际发布结果确定适配符号，现阶段可先按依赖顺序推进 T-01…03。
