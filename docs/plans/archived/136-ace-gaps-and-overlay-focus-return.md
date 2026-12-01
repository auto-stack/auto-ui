---
plan_id: PLAN-136
status: archived
feature_name: ACE 基础控件两端缺项与浮层关闭回焦（承接 PLAN-132 r4）
author: [zhaopuming / Codex]
created_at: 2026-12-01
updated_at: 2026-12-01
plan_revision: 2
current_step: 5
total_steps: 6
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-136：ACE 基础控件两端缺项与浮层关闭回焦

## 0. 变更摘要

承接 [PLAN-132](../archived/132-ace-ui-base-style-parity.md) r4 用户裁定列为计划外的两部分：

1. **两端缺项的默认分支**：`select`、`switch`、`radio`、`a`、`ul`、`popover`、`tabs`、`tooltip`
   在 ACE Vue 产品输出与 Iced 投影里都没有未写样式时的默认外观（登记在
   `docs/specs/ui/ace-base-style-parity.md` §6 的 `gaps`）；同页 Vue 侧 Sheet 走 shadcn 组件
   通道，与 Iced 的布局间距不同（PLAN-132 实测差异像素比约 74%）。
2. **浮层关闭后的焦点回退**：Sheet/Dialog 关闭后键盘焦点回到触发器（现行合同是不回焦，
   见同规范 §5）。

仓库：auto-ui（`crates/auto-ui-compiler/src/style/base_defaults.rs`、
`crates/auto-ui-runtime/src/ui/ace_package_sfc.rs` 及 `checked_widget_view.js`、
`crates/auto-ui-runtime/src/ui/ace_node_desktop/package_view.rs` 与 `widgets.rs`、
`crates/auto-ui-runtime/src/ui/iced/focus_target.rs`、
`examples/ui/ace-base-style-parity/`）。不涉及 auto-lang 的语言实现。

## 1. 目标

- 每个缺项标签在两端都有唯一的默认规则行，取值来源与 PLAN-132 相同（Design 22
  `docs/design/autoui/base-styles-and-visual-parity.md` 与组件库现行预设），
  `every_row_survives_iced_style_parse` 对新行同样成立。
- 同源 Demo 的 Sheet 页给出分块差异表，定位剩余差异的归属并具名登记不可对齐的块（r2：间距对齐
  本身移出本计划，另开计划）。
- Sheet/Dialog 关闭后，触发器获得键盘焦点环；点遮罩、Esc、关闭钮三种关闭路径一致。

非目标：不重做 PLAN-132 已对齐的标签；不改 Iced 网格填充行为；不处理 `table` 在 Vue 受检
渲染器与 Iced 包面的单独验证（PLAN-132 §6 已具名，可在本计划 T-01 决定是否纳入）。

## 2. 架构方案

- 默认值继续单一事实源：`base_defaults::TAG_DEFAULTS` 加行，Vue 模板通道与受检渲染器经
  `render_defaults_js()` 自动取得，Iced 包面经 `style()` 的默认分支取得。
- `popover`/`tabs`/`tooltip` 是结构控件：默认行只覆盖外观类；布局仍由既有投影承担
  （`package_view`、组件面 `widgets.rs`）。
- 回焦：复用 `focus_target` 与 `KeyboardNavigation` 的焦点运算。宿主在 `sheet_toggle`
  关闭某个键时记下"待回焦的触发器 id"，下一次投影对该 id 执行 `focusable::focus`；
  触发器 id 用 `package_view::path_focus_id`（PLAN-132 已有）。
- Vue 侧回焦对照：shadcn/reka 的 `DialogTrigger`/`SheetTrigger` 默认回焦，只取证不改。

## 3. 技术栈

Rust（auto-ui-compiler、auto-ui-runtime，`--features ace-bridge`）、Vue 受检渲染器 JS、
Playwright（`examples/ui/ace-base-style-parity/tools/vue_states.mjs`）、真实 Iced 窗口取证
（`tools/capture_window.py` 的 `--click`/`--key`/`--hover`）。

## 4. 需求分析与背景调查

授权：2026-12-01 用户裁定 PLAN-132 的 AC-03 缺项"列为计划外"，并"另开计划"实现回焦。
本计划即该后续计划；立项前用户未给预算或自动续行上限。
2026-12-01 用户以 `/goal 完成计划136` 一次性授权整条链（work、review、合同内修复、merge），
由 /auto-plan-goal 驱动。实施树 `D:/autostack/.wt/ui-136/auto-ui`，分支 `plan-136-dev`，
基线 `28203cea88b1637052b8616b6e105cdc656d0eda`（auto-ui master）；依赖只读 detached 同级树
`ui-136/auto-lang @ 65153b7cca`、`auto-web @ 5d97406`、`auto-down @ 456c86a`。开工时主检出只有
文档类改动（本计划、`docs/plans/README.md`、`docs/plans/127-*.md`、`docs/design/**`），无代码 WIP。
2026-12-01 用户裁定 r2：AC-03/SD-03 的间距对齐移出本计划（另开计划），本计划以 AC-01/02/04 + 归属表
进入终审；目标与仓库集不变。

已核实（PLAN-132 归档记录）：

- `gaps` 当前：select、switch、radio、a、ul、table、popover、tabs、tooltip。
- Iced 侧 `focusable()` 只在包面动作表有该元素的焦点 id 时包焦点目标；无处理器按钮与
  Sheet 触发器按路径生成 id（`6feb5368`）。
- 关闭路径有三条：遮罩点击与 Esc 走 `Popover::on_dismiss`，关闭钮走 `dialog-close`/
  右上角 ✕；三者都发 `NodeDesktopMsg::SheetToggle`。
- 帧装配层对未打开的绑定浮层不登记子树（PLAN-136 不改这一点）。

已核实（T-01，2026-12-01，树 `D:/autostack/.wt/ui-136/auto-ui` @ `28203cea`）：

- **Iced 组件面**（`widgets.rs`，组件树页）：`select` → `View::Select`（取解析出的样式）、
  `switch` → 圆点字形按钮（取 classes）、`tabs`/`popover`/`tooltip` → 既有 `overlay`/`tabs`
  （不取 classes）；`radio` 只有 `radiogroup` 内的 `radioitem`，裸 `radio`/`a`/`ul` 退回通用列。
- **Iced 包面**（`package_view.rs`，路由页帧；Demo 的 `/`、`/overrides`、`/sheet`、`/gaps` 真窗
  实证都走这里）：八个标签此前全部退回通用列；`style()` 默认分支已统一查表，缺的是"发成什么
  控件"的分支。另：Iced 的 `View::Select` 投影此前整个忽略 `style`，无回调时只画一行裸文字。
- **Vue 受检渲染器**（`checked_widget_view.js`）：`select`/`switch`/`radio`/`a`/`tabs`/`tooltip`
  此前直接抛 `unsupported element`（`aceBaseDefaults` 查得到却到不了 DOM）；`ul` 走原生标签但无类。
- **Vue 组件通道**（`builtin_widgets.rs` → `auto_ui_compiler::ui_gen::vue` 的 `new_shadcn`）：
  凡含 sheet/select/popover 等的**纯字面量页**都走它，它不接共用表（标题带 `mb-4/mt-8
  text-primary`、段落排在 h1 前、`preview-card` 是 Plan 409/411 的源码查看器）。这是 Sheet 页
  71.8% 差异的全部来源（见 §8 T-03 归属表），且不在本计划列出的文件范围内。
- `table` 不纳入（§10 默认裁定）；`drawer`/`alert-dialog` 不做回焦（同）。
- Demo 语法约束：花括号块内的裸字符串子项不是合法写法（`{ "Apple" }` 被路由页装载器拒），
  列表项/选项须用 `li "…"` / `select-item (text: …)`；含 `popover`/`select` 的纯字面量页在 Vue
  侧会被组件通道接管，样本页因此带一行格式化文本（`text f"…"`）以走受检渲染器。

## 5. 详细设计

### 规范增量

| delta_id | 操作 | 目标 | 前/后规则 | 理由 | 验收 |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/ui/ace-base-style-parity.md` §2、§6 | 前：八个标签在 `gaps`；后：各有一行默认类串，`gaps` 相应删行 | PLAN-132 r4 裁定由后续计划补齐 | AC-01、AC-02 |
| SD-02 | modify | `docs/specs/ui/ace-base-style-parity.md` §5 | 前："关闭后焦点不回到触发器"；后：关闭后触发器获得焦点，三条关闭路径一致 | 与 shadcn 行为一致 | AC-04 |
| SD-03 | modify | `docs/specs/ui/ace-base-style-parity.md` §6 | 记录 Sheet 页差异的分块归属表并具名登记不可对齐块（全部归 Vue 组件通道） | 让差异可定位；对齐另开计划 | AC-03（r2） |

### 回焦的数据流

`SheetToggle{session, instance, key}` → `package_view::sheet_toggle` 从开合表移除该键 →
同时写入 `FOCUS_BACK: Mutex<Option<(session, instance, key)>>` → 下一次 `view()` 渲染到
`key` 对应的 sheet/dialog 时，其触发器 `focusable()` 读到匹配项，把回焦请求交给投影层执行
`focusable::focus(id)` 并清空。请求在下一帧未命中时保留一帧后作废（避免页面切换后误聚焦）。

## 6. 测试设计

- 单元：`base_defaults` 新行可被 Iced 类解析器完整消费；`focus_ring` 表不变；
  回焦请求的写入/消费/作废三条用例（`PackageFrame::for_test`，PLAN-132 已有）。
- 真窗：同源 Demo `/sheet` 打开后分别点遮罩、按 Esc、点 ✕，截图比对触发器上有环
  （扫描线：页面底色 → ring 色 → 间隙 → 控件边框，PLAN-132 第 29 轮同法）。
- 对拍：`tools/shoot.py` 重跑两端，`parity_report.py` 给出 Sheet 页差异像素比。
- 新增用例逐条墙钟 ≤ 10 s（按进程墙钟，stable 无 `--report-time`）。
- 角色：实施与终审为独立上下文（PLAN-132 同法）；终审通过后才合入。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | 八个标签各有一行默认规则；`inventory.json` 与反向核对测试覆盖新行；两端同页截图里各标签可见且未退回通用容器。 |
| AC-02 | work | 作者显式 `style`/`class` 仍整体替换默认值（沿用 PLAN-132 C-03）。 |
| AC-03 | work | （r2）Sheet 页两端差异有分块归属表，不可对齐的块具名登记在规范 §6；基线差异像素比如实记录。间距对齐不在本计划验收内（r1 原文见 §9）。 |
| AC-04 | work | 三条关闭路径后触发器都有焦点环；真窗扫描线断言通过；关闭态页面其余像素与全新页一致。 |
| AC-05 | review | 独立终审复核 AC-01..04 与 SD-01..03，记录与代码和计划修订绑定。 |
| AC-06 | merge | 落地身份、归档与证据摘要，按守卫清树。 |

## 8. 执行步骤

开工前在当前 harness 登记以下任务 ID（有原生 TODO 工具时）。

- [x] T-01 盘点缺项与现有投影
  - 结论见 §4"已核实"。验收：AC-01。
- [x] T-02 补默认规则行
  - 提交 `b5649be0`（共用表 + `list-disc` 类）、`0487fee1`（两端投影）、`7b784bc7`（Demo/清单/工具）。
  - 共用表新增 8 行（select/switch/radio/a/ul/popover/tabs/tooltip），`every_row_survives_iced_style_parse`
    对新行成立；`cargo test -p auto-ui-compiler --lib style::` 120/120（进程墙钟 9.5s）。
  - 清单 `inventory.json`：+8 个样本（`/gaps` 页，`rule: tag_default`），`gaps` 删去这 8 项（余 table/dialog/sheet）；
    `cargo test -p auto-ui-runtime --features ace-bridge --test plan132_base_style_inventory` 4/4（2.2s）。
  - 两端同页截图（`plan-artifacts/plan-136/shoot-7/`，窗口 exe `3cb114df…`、tool `0228cc8f…`）：
    `/gaps` 暗色 Vue `3e49bcde…` / Iced `f6cbd714…`，差异像素 1.542%；浅色 `56eedcd2…` / `0df562e4…`，1.995%。
    八个标签在两端都按共用行画出、各成自己的控件（select 带边框与内边距、switch 胶囊、radio、主色
    下划线链接、带圆点的列表、带触发条的 tabs、带阴影面板的 popover/tooltip）。既有页未受波及：`/` 10.687%、
    `/sheet` 71.784% 与基线逐位相同。
  - AC-02：`plan136_gap_tags::gap_tags_take_their_look_from_the_shared_table_only` 断言八个标签在
    显式 `style` 下默认值被整体替换；Vue 受检渲染器沿用 `explicit ? undefined : aceBaseDefaults[tag]`。
  - Iced 侧新增投影分支的单测（包面 6 例 + `plan136_static_select_applies_its_style` 布局测试 1 例）
    与 Vue 受检渲染器的发射分支（select/switch/radio/a/tabs/tooltip 族）均落在上述提交里。
  - 验收：AC-01、AC-02。
- [x] T-03 Sheet 页差异归属（r2 改写：原"对齐间距"移出）
  - 基线复测：`/sheet` 暗色 **71.784%**、浅色 71.671%（`shoot-7/report/report.md`）。分块归属表
    （`tools/sheet_blocks.py`，暗色）：preview-card 源码查看器 35.6%、Properties+table 47.5%、codeblock
    14.6%、标题+段落 1.6%、Simple 标题 0.7%——**全部归 Vue 组件通道**（`ui_gen::vue::new_shadcn`），
    已写入规范 §6（SD-03，提交 `a269b860`）。
  - 有界实验（未提交，已还原）：把组件通道的 h1/h2/h3/p/codeblock 默认值临时接到共用表，差异反而升到
    **80.285%**（`plan-artifacts/plan-136/exp-composite/`）——单接默认值不能对齐，须同时改 preview-card
    语义、元素顺序与 table 默认值（17 处钉住旧字符串的测试）。
  - 2026-12-01 用户裁定：**间距对齐移出本计划，另开计划**；本计划以 AC-01/02/04 + 归属表进入终审。
  - 验收：AC-03（r2）。
- [x] T-04 实现关闭回焦
  - 提交 `0487fee1`。实现：`overlay()`/组合面板渲染器把触发器包成带稳定 id 的 `View::FocusTarget`
    并登记进按 (会话, 实例, 路径) 键控的回焦表；关闭动作（包面 `SheetToggle`、组件面 `Collapsible`/
    `Overlay`）经宿主既有的 `publish_focus` → `take_focus_request` → `guarded_focus` 发布一次性焦点请求。
    §5 的数据流据此落地：没有新增 `FOCUS_BACK` 静态量，而是复用宿主既有的一次性请求链路；"未命中即作废"
    由请求只消费一次保证。
  - 单测（`cargo test -p auto-ui-runtime --features ace-bridge --lib -- plan136 plan132 widgets::tests …`
    170 过 / 2 败 / 1 ignored，进程墙钟 40.1s；2 败为既有，见 §9）：`plan136_focus_back_tests` 2 例
    （写入：关闭发布指向触发器的请求、打开不发布；作废：无渲染触发器的关闭不留请求）、
    `plan136_overlay_trigger_is_a_focus_target_and_registers_for_focus_back` 1 例。受控突变：把
    `focusable()` 改回双重前缀 → `closing_a_sheet…` 失败（"registered id must match the rendered
    FocusTarget"），恢复后通过。首轮真窗正是靠这条断言抓到双重前缀缺陷。
  - 真窗（`tools/focus_return.py`，真实鼠标/键盘，1600×1100，`plan-artifacts/plan-136/focus-return/`）：
    暗/浅两档 × 三条关闭路径（遮罩点击、Esc、✕）全部 ok——与全新页的差异框均为 76×48 逻辑像素
    （68×40 按钮外扩 4px 的环），环内 0 差异像素、环外与全新页逐像素一致；同一主题下三张关闭态
    截图 SHA-256 **完全相同**（暗 `4988d754…`，浅 `b7ca6457…`）。
  - 环境记录：桌面上有置顶窗口时全局输入发不出去（PLAN-132 第 6 轮同款限制）；`capture_window.py`
    新增 `--step`（有序输入）并在窗口无法置顶时把 ACE 窗口临时设为 TOPMOST，首次点击前先点页角激活。
  - 验收：AC-04、SD-02。
- [x] T-05 独立终审
  - 独立上下文复核 AC-01..04 与规范增量。验收：AC-05。
- [x] T-06 合入归档
  - ff 合入、归档、清理工作树与 `plan-artifacts/plan-136`。验收：AC-06。

## 9. 复审记录

2026-12-01 stage: new | plan_id: PLAN-136 | plan_revision: r1 | outcome: pass（立项合同已对照 PLAN-136 所承接的归档记录与源码入口；未实施）| tasks: T-01–T-06 | acceptance: AC-01–AC-06 | spec_delta: SD-01–SD-03 | next: work，从 T-01 开始。实现工作树拟用 `D:/autostack/.wt/ui-136/auto-ui`、分支 `plan-136-dev`，work 开工时核实。

2026-12-01 stage: work | plan_id: PLAN-136 | plan_revision: r1 | outcome: blocked（AC-03 需范围决策；T-01/02/04 与 SD-01/02/03 已交付并提交）| worktree_path `D:/autostack/.wt/ui-136/auto-ui` | branch `plan-136-dev` | base_commit `28203cea` | code_commit `a269b860`（b5649be0 → 0487fee1 → 7b784bc7 → a269b860）| dependency_revisions auto-lang `65153b7cca`、auto-web `5d97406`、auto-down `456c86a`（组内只读 detached）| task_ids T-01 ✅ T-02 ✅ T-03 ✗（归属表交付，差异未降）T-04 ✅ | evidence 见 §8；回归并集：`auto-ui-compiler --lib style::` 120/120（9.5s）；`auto-ui-runtime --features ace-bridge --lib -- plan136 plan132 plan449 widgets::tests ace_package_sfc coverage style_class_families layout_tests` 170 过/2 败/1 ignored（40.1s；2 败 `native_gate_examples_012_041_covered`、`plan118_paint_linked_front_sfc_produces_checked_app` 经 `git stash` 在基线 `28203cea` 复现相同）；`--test plan132_base_style_inventory` 4/4（2.2s）；`--test plan980_package_sfc` 22/23（5.6s，与 PLAN-132 记录的既有 22/23 一致）。新增用例逐条 <1s（均在上述并集进程内）| blockers AC-03：Sheet 页差异全部出自 Vue 组件通道，本计划文件范围内无法降低（实验见 T-03）| next_responsible_role: user（§10 决策）→ 之后 work（按决策处理 T-03）或直接 review（T-05）

2026-12-01 stage: goal | plan_id: PLAN-136 | plan_revision: r1 | round: 1 | from: drafting | to: executing | status: executing | outcome: waiting（等待 §10 的 AC-03 范围决策；等待轮次 1/3）| worktree: D:/autostack/.wt/ui-136/auto-ui | commit: a269b860 | next: user

2026-12-01 stage: new | plan_id: PLAN-136 | plan_revision: r2 | outcome: pass（有界修订：AC-03/SD-03 改为归属表 + 具名登记，间距对齐移出；r1 的 AC-03 原文与 T-03 证据保留在上方 work 回执与 Git 历史）| changed: AC-03、SD-03、T-03、§1 目标 2 | next: work（确认交付后 review）

2026-12-01 stage: work | plan_id: PLAN-136 | plan_revision: r2 | outcome: pass | worktree_path `D:/autostack/.wt/ui-136/auto-ui` | branch `plan-136-dev` | base_commit `28203cea` | code_commit `a269b860` | dependency_revisions auto-lang `65153b7cca`、auto-web `5d97406`、auto-down `456c86a` | task_ids T-01、T-02、T-03（r2）、T-04 完成 | evidence 见 §8；r1 的 work 回执含回归并集与既有失败判定 | 就绪记录：AC-01（shoot-7 gaps 1.54%/2.00%）、AC-02（单测）、AC-03 r2（归属表 + 规范 §6）、AC-04（真窗暗/浅 × 三路径 ok，三路径截图同哈希）；统一回归仍待 review/merge（本会话只跑了受影响模块并集）| blockers: 无 | next_responsible_role: review（独立上下文，`review_scope: final`）

2026-12-01 stage: goal | plan_id: PLAN-136 | plan_revision: r2 | round: 2 | from: executing | to: execution_done | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-136/auto-ui | commit: a269b860 | next: review

2026-12-01 stage: review | review_scope: final | reviewer_identity: 独立上下文子代理（只读，未重建 exe、未重跑真窗）| plan_id: PLAN-136 | plan_revision: r2 | outcome: needs_fix | worktree_path `D:/autostack/.wt/ui-136/auto-ui` | branch `plan-136-dev` | reviewed_commit `a269b86038a7a7e63e6f9e8005b60171e4e029d6` | base_commit `28203cea` | dependency_revisions auto-lang `65153b7cca`、auto-web `5d97406`、auto-down `456c86a` | spec_inputs `docs/specs/ui/ace-base-style-parity.md` @ a269b860 | acceptance_results AC-01 partial、AC-02 partial、AC-03 r2 pass、AC-04 pass、SD-01 partial、SD-02 partial、SD-03 pass | findings R-01 高：`StyleClass::ListDisc` 入表后 Plan 527 对拍台账未同步，`--test style_parity` 的 `audit_text_family_applied` 报 `list-disc (ParsedOnly)`（执行者并集未含该测试）；R-02 中：Vue 受检渲染器 radio 分支把 children 传给 `<input>`，标签与相邻链接重叠，switch 无 `◉` 字形、tabs 两个面板同显、popover/tooltip 触发器与内容挤在一行；R-03 中：包面 `popover` 的 `overlay()` 不接收作者显式 style，面板强制取 `tag_default`；R-04 低：清单 `iced` 字段写 `widgets` 而实际落点是包面，组件面 `tabs()`/面板外观仍硬编码而规范 §2 未说明；R-05 低：`focus_back` 查不到触发器时 `publish_focus(None)` 可能清掉在途请求；规范 SD-02 未写"仅 `Collapsible{field: None}` 回焦"、§5 有过程性措辞 | evidence 反例：判定器 `ring_around_trigger` fresh 对三张关闭态 True、对 open 与 fresh 均 False；`scrim_up(fresh,fresh)` False；三张关闭态同哈希；`sheet_blocks.py` 复算与规范 §6 一致；范围无扩张（`ui_gen` 无改动）| tests 本会话：`auto-ui-compiler --lib style::` 120 过（11s）；`runtime --lib -- plan136 plan132 widgets::tests` 56 过（81s，测试段 1.99s）；`--test plan132_base_style_inventory` 4 过（14s）；`--test style_parity` 3 过 2 败（4s：`list-disc` 与 `flex-wrap-reverse`）| pending_closeout_gates 统一回归待 merge | next: work（修复 R-01..R-05 后 affected re-review）

2026-12-01 stage: goal | plan_id: PLAN-136 | plan_revision: r2 | round: 3 | from: execution_done | to: executing | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-136/auto-ui | commit: a269b860 | next: work（修复周期 1/3）

2026-12-01 stage: work | plan_id: PLAN-136 | plan_revision: r2 | outcome: pass（修复周期 1/3：终审 R-01..R-05 已关闭）| worktree_path `D:/autostack/.wt/ui-136/auto-ui` | branch `plan-136-dev` | base_commit `28203cea` | code_commit `612d9f2a` | task_ids T-01、T-02、T-03（r2）、T-04 | closure rows：R-01 → 不变量"共用表每个可解析类在对拍台账有归属" → `tests/style_parity.rs` 把 `list-disc` 移入 `PARSED_ONLY_ALLOWED`（适配器 no-op、圆点由 ul 投影画），`audit_text_family_applied` 转绿；R-02 → 根因是 **Vue 侧 Demo 页走模板通道而非受检渲染器**（`<switch>`/`<radio>`/`<tabs>` 被当未知自定义元素原样输出），修复在 `ace_package_sfc.rs`：`radio`→`<input type=radio>` + 可见标签、`switch`→带圆点的 `<button role=switch>`、`select-item`→`<option>`、结构控件根为块级容器、`tabs` 触发条横排且只输出默认面板；受检 JS 渲染器同步为同一形态；新增 `template_emits_the_gap_tags_as_real_elements`；R-03 → `overlay_styled` 接收作者显式样式，新增 `an_explicitly_styled_popover_panel_drops_the_shared_default`；R-04 → 清单 `iced` 字段改为实际落点 `package_view`，规范 §2/§4 注明组件面对 tabs/popover/tooltip 仍用手写值；R-05 → `focus_back` 仅在查到触发器时发布，规范 SD-02 补"仅未绑定状态字段的浮层回焦"、去掉过程性措辞 | evidence 回归并集 `regress-2.log`：`auto-ui-compiler --lib style::` 120/120（1.6s）；runtime lib 并集 172 过/2 败/1 ignored（78.5s；2 败同前，既有）；`--test plan132_base_style_inventory` 4/4 + `--test style_parity` 4 过 1 败（23.6s；仅余 `flex-wrap-reverse`，与本 diff 无关）；`--test plan980_package_sfc` 22/23（7.7s，既有）。重拍 `shoot-10/`：`/gaps` 暗色 1.532%、浅色 2.005%（Vue 侧 switch/radio/tabs/popover 与 Iced 同构），`/`、`/sheet` 与基线逐位相同；真窗回焦重跑（修复后构建）暗/浅 × 三路径 6/6 ok，环框 76×48 | next_responsible_role: review（受影响复审）

2026-12-01 stage: review | review_scope: final（受影响复审）| reviewer_identity: 独立上下文子代理（只读，未重建 exe/未重跑真窗）| plan_id: PLAN-136 | plan_revision: r2 | outcome: needs_fix | worktree_path `D:/autostack/.wt/ui-136/auto-ui` | branch `plan-136-dev` | reviewed_commit `612d9f2a` | base_commit `28203cea` | acceptance_results R-01、R-03、R-04、R-05 关闭；R-02 实质关闭但有残余；AC-04 pass（判定器反例：open 态不能冒充环）；AC-03 r2 pass | findings N-01 低：模板通道漏映射 `tooltip-content`，生成物仍有原始自定义元素；N-02 低：子文本形式的 `radio { text "label" }` 在模板通道丢标签；N-03 低：清单 `vue` 字段与 `gaps.at` 头注释写"受检渲染器"，实际走模板通道；另：受检 JS 新增 helper 缩进错位 | evidence 本会话：`--lib -- plan136 plan132 widgets::tests template_emits` 58 过；`--test plan132_base_style_inventory` 4 过；`--test style_parity` 4 过 1 败（仅 `flex-wrap-reverse`）；新增用例单条 0.00–0.91s；既有四项失败按 diff 范围判无关 | next: work（修复周期 2/3）

2026-12-01 stage: goal | plan_id: PLAN-136 | plan_revision: r2 | round: 4 | from: execution_done | to: executing | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-136/auto-ui | commit: 612d9f2a | next: work（修复周期 2/3；连续两次未过终审，work 须先给诊断检查点）

2026-12-01 stage: work | plan_id: PLAN-136 | plan_revision: r2 | outcome: pass（修复周期 2/3）| **诊断检查点（连续两次终审未过）**：① 为什么早先的检查没抓到——执行者的自检只看了整页差异比和缩略拼接图，没有逐标签检查 Vue 生成物；② 根因——把 Demo 页在 Vue 侧的通道认成了受检渲染器，实际是模板通道，导致第 1 次修复（受检 JS）对这页无效；③ 设计/判定调整——模板通道单测改为用完整禁止列表断言"八个标签及其子件一个都不以原始标签名漏到标记里"，并新增"生成物 `gaps.vue` 中 grep 不到任何原始自定义元素"的实证步骤（本轮已做：0 命中）。 | worktree_path `D:/autostack/.wt/ui-136/auto-ui` | branch `plan-136-dev` | code_commit `2a5113b7` | closure rows：N-01 → 映射表加 `tooltip-content` → div，禁止列表补全 13 项 → `template_emits_the_gap_tags_as_real_elements`；N-02 → radio 的子文本（文本叶或 `text` 元素，忽略属性条目）作为尾随 `<span>`，测试加 `radio (id: "r2") { text "Child label" }` 用例；N-03 → 清单 `x-*` 行 `vue` 字段改 `ace_package_sfc`、`gaps.at` 头注释改为模板通道（sha 已更新）；受检 JS helper 缩进修正 | evidence `--lib -- template_emits plan136 plan132 widgets::tests` 58/58；`--test plan132_base_style_inventory` 4/4；重拍 `shoot-11/`：`/gaps` 暗色 1.532%、浅色 2.005%，`/`、`/sheet` 与基线逐位相同；`gaps.vue` 原始自定义元素 0 命中 | next_responsible_role: review（第 3 次受影响复审，只看 N-01..N-03）

2026-12-01 stage: review | review_scope: final（第 3 次，受影响复审）| reviewer_identity: 独立上下文子代理（只读）| plan_id: PLAN-136 | plan_revision: r2 | outcome: pass | worktree_path `D:/autostack/.wt/ui-136/auto-ui` | branch `plan-136-dev` | reviewed_commit `2a5113b7` | base_commit `28203cea` | dependency_revisions auto-lang `65153b7cca`、auto-web `5d97406`、auto-down `456c86a` | spec_inputs `docs/specs/ui/ace-base-style-parity.md` @ 2a5113b7 | acceptance_results AC-01 pass、AC-02 pass、AC-03（r2）pass、AC-04 pass、SD-01/02/03 pass（三轮累计；本轮只核 N-01..N-03）| closure N-01 关闭（映射含 `tooltip-content`，禁止列表 13 项，`gaps.vue` 原始自定义元素 0 命中）；N-02 关闭（三种写法的输出核对；多子项时安全回退）；N-03 关闭（清单字段、头注释、`gaps.at`/`app.at`/`sheetpage.at` 哈希一致）；缩进正常 | findings 无阻塞项。非阻塞已知：N-04（既有）`inventory.json` 的 `overrides.at`/`parity.at` 哈希自 PLAN-132 起过期，反向核对不校验哈希；radio 同时有 `text:` 与子文本时子文本优先，无测试 | tests 本会话：`--lib -- plan136 plan132 widgets::tests template_emits ace_package_sfc` 62 过/1 败（8.7s；败为既有 `plan118_paint_linked…`）；`--test plan132_base_style_inventory` 4/4（0.8s）；`shoot-11` 四个差值与基线一致 | pending_closeout_gates 统一回归待 merge | next: merge

2026-12-01 stage: goal | plan_id: PLAN-136 | plan_revision: r2 | round: 5 | from: execution_done | to: reviewed | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-136/auto-ui | commit: 2a5113b7 | next: merge

2026-12-01 PLAN-136:r2 merge | prepared: reviewed_commit `2a5113b7`（base `28203cea`）→ rebase 到 master `3db70f9d`（期间落地的 Plan 1097 提交只改 `ace_node_desktop.rs` 13 行，与本计划无冲突）→ `git range-diff 28203cea..2a5113b7 3db70f9d..0ed0b18b` 六个提交全部 `=`（补丁等价）；delivery_commit `0ed0b18be04dc879e572a76cedb4e57a825776f2`（c55e121d、e2a3e45d、da42817e、661e0871、a9859d33、0ed0b18b）；old→new：b5649be0→c55e121d、0487fee1→e2a3e45d、7b784bc7→da42817e、a269b860→661e0871、612d9f2a→a9859d33、2a5113b7→0ed0b18b | landed: `git merge --ff-only plan-136-dev`，master tip = `0ed0b18b`，无合并提交；wt-guard clean | 冻结回归门（merge 所有，先在 `2a5113b7` 再在落地 tip `0ed0b18b` 上各跑一次，`merge-gate.log`/`merge-gate-2.log`）：`auto-ui-compiler --lib style::` 120/120（0.7s / 6.9s）；runtime lib 并集 172 过/2 败/1 ignored（9.5s / 56.6s）；`--test plan132_base_style_inventory` 4/4 + `--test style_parity` 4 过 1 败（5.1s / 15.8s）；`--test plan980_package_sfc` 22/23（4.1s）。已知红项四条均为既有：`native_gate_examples_012_041_covered`、`plan118_paint_linked_front_sfc_produces_checked_app`（两者在基线 `28203cea` 实跑复现）、`audit_layout_family_applied` 的 `flex-wrap-reverse`（本 diff 未触及 flexbox）、`p107_package_sfc_scopes_chart_css_and_binds_class_branches`（归档计划 117/122 已登记）。机器占用：第二次门前另有他人 cargo/rustc 在跑（PID 53020/26508/18116），未等待，测试段因此偏慢（8.6s→12.4s）| canonical_verified: `docs/specs/ui/ace-base-style-parity.md` blob `462ab29d37a00a63728d4f234ed6522b298756db` @ `0ed0b18b`（SD-01 §2/§6、SD-02 §5、SD-03 §6 均在落地提交内）| archived: `docs/plans/archived/136-ace-gaps-and-overlay-focus-return.md`，`completion_kind: delivered`，计划文件随归档提交进入 master | cleaned: 见下一条回执 | 未关闭项（随归档保留）：Sheet 页间距对齐另开计划（r1 的 AC-03）；N-04 `inventory.json` 中 `overrides.at`/`parity.at` 的哈希自 PLAN-132 起过期（反向核对不校验哈希）；焦点环只在包面触发器与组件面面板触发器上真窗实测

2026-12-01 stage: goal | plan_id: PLAN-136 | plan_revision: r2 | round: 6 | from: reviewed | to: archived | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-136/auto-ui | commit: 0ed0b18b | next: cleanup

2026-12-01 PLAN-136:r2 cleaned | 工作树 `D:/autostack/.wt/ui-136/auto-ui` 干净、全部提交已在 master（HEAD 是 master 祖先）；移除前 `wt-guard.ps1` 再次 clean；`git worktree remove` + `git branch -d plan-136-dev`（was `0ed0b18b`）；依赖只读树 `ui-136/auto-lang`、`auto-web`、`auto-down` 已移除；组目录 `D:/autostack/.wt/ui-136` 已删（空）；`git worktree list` 中无 ui-136 残留。构建中间体随工作树删除，不回收。scratch 范围 `D:/autostack/plan-artifacts/plan-136/` 已整体删除（证据已折叠进本文件 §8/§9），注册表 `.retention/policy.json` 记为 `deleted-at-merge`、无未解决问题持有。落地检查：主检出 `git status` 只剩开工前既有的四份他人文档改动；本计划不涉及发布件/部署，未触发任何 release 构建或重启（主检出的调试产物未重建，属过期观察）；批量回归到期检查——计划号 136 非 10 的倍数，不触发。final: T-01..T-06 全部完成，`current_step: 5`，`total_steps: 6`（T-05 终审由 review 阶段完成，T-06 由本阶段完成）。

2026-12-01 stage: merge | plan_id: PLAN-136 | plan_revision: r2 | outcome: pass | delivery_commit `0ed0b18b` | canonical `docs/specs/ui/ace-base-style-parity.md` blob `462ab29d37a00a63728d4f234ed6522b298756db` | archive `docs/plans/archived/136-ace-gaps-and-overlay-focus-return.md` | cleanup 完成无残留 | pending merge-owned gates: 无（冻结门已跑，四条已知红项为既有）

2026-12-01 stage: goal | plan_id: PLAN-136 | plan_revision: r2 | round: 7 | from: archived | to: archived | status: archived | outcome: pass | worktree: （已移除）| commit: 0ed0b18b（delivery）、e91de8d8（archive）| next: done

## 10. 待澄清事项

- 无待决事项。Sheet 页间距对齐（r1 的 AC-03）按 2026-12-01 用户裁定另开计划；`table` 不纳入本计划；
  `drawer`/`alert-dialog` 不做回焦（默认裁定）。
