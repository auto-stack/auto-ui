---
plan_id: PLAN-131
status: archived
completion_kind: delivered
feature_name: W1 AV 缺收据行补证
author: [ZCode]
created_at: 2026-11-26
updated_at: 2026-11-28
delivered_commit: auto-ui `45d884d6`、auto-lang `91c89c829`
plan_revision: 4
current_step: 9
total_steps: 16
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-131 W1 AV 缺收据行补证（U 组后继计划）

## 0b. 2026-11-27 r4：alertdialog 判定获认可；AutoLang 修复并入本计划（P8）

**用户裁定**：① alertdialog 的判定改动（带 authored 按钮且含预览卡的页也走控件视图）**认可**，不再单列。② AutoLang 的缺口修复**并入本计划**，以新的阶段 P8 实现。

P8 的形态与约束：

- **工作树**：同组兄弟树 `D:/autostack/.wt/ui-131/auto-lang`，分支 `plan-131-dev`（基面 `4844f0fca`，即本计划 auto-ui 侧一直钉的配对版本）。auto-ui 侧的验证改用这条分支，不再用 detached 的基面。
- **写面**：只改 auto-lang 的语言/AV 语义与规范；不改 auto-ui 的协议。每个修复必须保留既有的具名拒绝，不新增隐式转换——`double`（f64）不降级成 `f32`。
- **测试**：auto-lang 自己的固定组（`cargo t ace-source ace-av` 及受影响的 `lexer`/`parser`/`infer`），不借 auto-ui 的结果当语言侧证据。
- **落主顺序**：auto-lang 与 auto-ui master 目前配不上（PLAN-1134 的 `DispatchState::Sliced` 侧未适配）；P8 的落主需与该批 owner 协调，或在 auto-ui 适配之后再落。T-08 记明顺序。
- **范围**：只做 AC-01 剩下的四条行（menubar、index、003、011）与 T-00 台账里 11 例不可复现的示例所需的语言缺口；不含 T-13（toast/sonner 的外部处理器）之外的额外能力扩展。

| 任务 | 目标 | 现状 |
|---|---|---|
| T-16 | menubar：FStr 插值收 `bool`（显示 `true`/`false`） | **已实现并复验**（auto-lang `plan-131-dev`）：`resolve.rs` 收 bool 分句（按前端的 `elem_view`/`age_package` 标记判定，因为组件面叶子走 text-record 解析 profile）；`av-core/src/av.rs` 的 `TEXT_DISPLAY` 显示 `true`/`false`；`mir_verify` 在 `av.owned/1` 面接受 bool 显示（其他 profile 仍拒）。真窗：menubar 页退出 0、`errors=[]`、`frames=2`、`text_cursor.provided/taken/calls/leaves = 3/3/3/3`、文本 `show_urls = false · profile = ada`、13 个 authored 菜单项在 `buttons` 里；证据 `plan-artifacts/plan-131/p8/menubar.json`。单测 `mir_verify::tests::text_display_admits_bool_only_on_the_owned_profile` 通过。提交 auto-lang `866254975`（代码＋用例）、`1f3cd597d`（规范 `m2-autoui.md`）。**契约变更**：PLAN-116 的负控 `p116_bool_in_a_text_position_keeps_its_named_refusal`（“文本位 bool 一律具名拒”）按用户裁定退休，改由 `plan131_age_faces_display_a_bool_in_a_text_position`（AGE 面显示）与 `plan131_bool_in_a_text_position_stays_refused_outside_age`（AGE 外仍拒）承接；已写进规范与用例头注。组测试已跑：auto-lang `cargo t ace-source ace-av`（准备清单重做后）：ace-core 1138 例 1136 通过、2 失败（基面同样失败的私有访问诊断码与列表默认类型）、1 跳过；ace-av 1830 例 1815 通过、15 失败（全部 av-providers 缺件，PLAN-1134 已记同 15 例）、33 跳过。**T-16 完成**。**T-20 补齐**：T-16 只补了 AV 执行面，留下 A2X-TS 与包面 MIR verify 两处缺口（`p107_chart_child_uses_the_parent_record_list_type` 因此变红）；已补，见 §9 |
| T-17 | 011-calculator：`button f"…" {` 裸标签位 + 包面私有函数 `prog_util.pdigit_val` | **未完成：反复尝试未推进，按计划“无进展即停”交 owner（试改均已回退，分支干净）**。用临时探针把准备后源（`plan-artifacts/plan-131/p8/011-prepared.at`）逐段编译后确认：①最小 `button f"X  ${.n}" { onclick: .Go }` 在**基线文法**上就能通过——格式串标签不是缺口；②唯一首错是 `button "Programmer" { style: if … { … } else { if .dark_mode { … } else { … } } }` 里的**嵌套条件值**：`age-if-else` 的 else 值只走 `pratt`，条件式不在一般表达式原子表里，报 `expected expression, found `if``；③给 `age-if-else` 加“else 值可以是条件式”的 alt、以及改成独立子规则 `age-if-or-expr` 两种写法都**未生效**（同一位置同一报错），说明该位置的有序选择/提交语义与我的假设不同，需要 owner 的语法知识；④包面私有函数 `prog_util.pdigit_val` 仍是 011 的第二个缺口，未开始。建议把准备后源与这三条诊断交 AutoLang owner |
| T-18 | 003-converter：组件切片收 `double`（f64）model 字段 | **已实现 f64 状态面（auto-lang `bba8282d2`、auto-ui `bace8bf9`），003 仍差一处显式合同外的宿主名面**。已做：`field_type` 收 `double`/`f64`；`InitialValue::Double`；`ComponentFieldValue::F64`（按位判等）与窄读回；Atom 文本只在程序用到时补 `t_f64`，`text-record.atom` 扩 `type.f64` 与 `add_f64…ne_f64` 共 11 个 binary 分支（既有 f32/i32 与 `256^i` 整数观测线格式均未动）；auto-ui 侧 `AceStateValue::F64` 贯通初值、反向映射、证据 JSON、显示文本与 TS 面名，不经 f32 中转。验收（判据来自用户方案）：两实例种子 `0.1`/`98.6` 逐位读回一致、实例隔离、`0.1+0.2` 按 f64 精度；f32 种子进 double 字段仍是具名宽度拒绝（`plan131_f64_state` 两例通过）。**剩余阻塞**：003 现停在 `math.round`——该调用绑到遗留 VM native 目录的 f32 签名（`verify.type-mismatch: param 0 (f32) vs eval_args[0] (f64)`）。980 §9 已记 `math.*` 属 **N4「内建/宿主名」面，今日无合同、只能经旧道**；给 `math.round` 加 f64 签名等于新立 N4 宿主名合同（新 native 条目＋shim＋描述符），超出“扩一处类型契约”。需裁定：新立 N4 的 `math.round` f64 条目，或 003 改口径。**T-21 已补**：窗口入口（事件车道）上 T-18 的两处缺口（不带 `d` 的字面量作初值、f64 div/rem 的 Atom 分支）已修，见 §9「003-converter（T-21）」 |
| T-19 | index 与 024-charts 的 `no local named self`（回退落在 auto-lang `8fd9a357e..ad02fc2f8`，PLAN-120 批次） | 未开始；需先定位到单提交 |
| T-20 | 013 Todo：按 105 原收据入口重放（`--source`＋`P105_MEM_BACKEND=1`，装载＋两次 `ToggleAll`）；包面模块去重 | **组件面已复现并取得收据**：真实窗口退出 0、`errors=[]`、`frames=1`，两次 `ToggleAll` 各有状态读回（`st_active_count` 4 → 0）。**首错不是 prep 产物的问题**：1106 之后窗口运行器走增量事件车道，该车道的字段门只收标量，列表字段一律落拒绝分支。实现见 §9「T-20」。**包面**：模块去重已修（装载编译通过、两个最小例在两入口均退出 0），打开阶段停在 `ace.desktop.todo-binding: host has not granted the local Todo service`——1112 之后 013 的包面依赖本地 Todo 服务。**用户裁定：包面收据走 1112 的 ASE 入口**，已在 131 候选版本上复跑通过（`ase_native_todo` 1/1 等，见 §9）。**T-20 完成** |
| T-21 | 003-converter：登记 `math.round(f64) -> f64` 受检合同（签名、无副作用、中点远离零）＋ 四类验收 | **已实现并验收**（auto-lang `plan-131-dev`）：合同登记在 `stdlib/ace/age/math.at` 的文档块，执行体在组件面事件车道以 AST 铸成（包面词法没有 `double`，写不出可编译的 `fn`）；`math.*` 绑定、未登记宿主名具名拒。正负中点、精度、签名不匹配、未登记宿主名 4 例通过。原版 003 零改动装载退出 0；**T-22：双向编辑在真实窗口取得收据**（入口 lambda 开派发面、运算位字面量按 f64 定型——用户已按限定范围追认）。见 §9 |

## 0. 变更摘要

**2026-11-27 r3 范围扩展（用户裁定 B）**。T-05 实测证明 34/35 页在 AV 宿主里没有可派发站点（§9「解锁后复测」），用户选定 B：**开 AutoUI 宿主实现刀，把这些控件族投影成可交互控件并接上派发**，再回来取页级收据。本计划因此新增实现职责，按族分七批（P1–P7，见 §5.1），每批独立验收、独立收据；收据标准仍是 V-02「操作＋读回」，只是现在由宿主补齐能力后逐页满足。


承接 [AutoLang PLAN-985](../../../auto-lang/docs/plans/985-ace-m2-certification.md) r36 W1 AV 收据对账的 D-985-W1-02：按 [1071 冻结分母](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)，39 行在 AutoUI 104–126 的归档计划里找不到页级或例级 AV/Iced 收据。用户裁定（2026-11-26）：这些行全部留在 W1 分母，由本计划补收据并沉到 `m2-autoui.md` §14，不具名移出。当前为 r2，0/8，只做了规划，未实施。

**2026-11-27 r2 范围更新（待用户确认后开工）**。AutoLang PLAN-1146 阶段二合入后，用含全部修复的 `ace_node_desktop_window.exe`（auto-ui `10045cc1`）对 35 个示例做了默认入口装载普查（[PLAN-1146 §9 round 8](../../../auto-lang/docs/plans/1146-age-component-notes-015-av-replay.md)，债务 **D-985-W1-03**）：

- 6 例装载并渲染：001、004、014、024、031-image-viewer、038。
- 7 例编译与 MIR 通过、只差真实后端或准备好的 provider：015（接真实后端后已通过）、017、019、021、022、023、041。
- **22 例装载失败**：002、003、005、006、007、008、009、010、011、012、013、016、018、020、025、026、027、028、029、030、031-paint、032。

985 r36 把其中多数记为「有归档收据」，依据是归档计划文字。各计划登记的入口与准备步骤不同（`--source`、`--project`、`--back-origin` 加真实后端、先准备 provider），普查不等于收据失效；但 012、013、018、022 已用改动前的 master 二进制对照，首错相同，即早已不可复现。本计划因此增加一项职责：**对 22 例按各自登记的入口逐例重放核实**，能复现的补记当前结果，不能复现的由本计划修复或具名移交。这是本计划体量的主要不确定项——015 一例的修复用了 PLAN-1146 两阶段共十余处适配。

## 1. 目标

为下列 39 行各补一条归档交付的 AV/Iced 页级或例级收据（真实窗口或 `ace_node_desktop` 生产入口，独立预期、错误与关闭），并把 W1 行统一登记到 auto-lang `docs/specs/ace-migration/m2-autoui.md` §14，供 1097 取完整 W1 矩阵。

| 类别 | 数量 | 行 |
|---|---|---|
| 示例 | 2 | 003-converter、011-calculator |
| U02 Widgets 页 | 25 | form/select/combobox/radiogroup/checkbox/switch/datepicker/dialog/alertdialog/popover/sheet/drawer/hovercard/tooltip/dropdownmenu/contextmenu/menubar/tabs/card/avatar/badge/breadcrumb/alert/separator/skeleton |
| U03 Widgets 页 | 4 | calendar、sidebar、toast、sonner |
| U01 Widgets 页 | 3 | button、label、input |
| 未进 1071 冻结表的页 | 4 | aspectratio、textarea、toggle、togglegroup |
| 画廊首页 | 1 | index（2026-11-26 装载级回放退出 4：`source.age.structure: expected spacer at the declared bare-tag slot @719`） |

规范源为 `auto-os/widgets-gallery/src/front/pages/`（只读，不写）与 `auto-ui/examples/ui/`（原源零改动）。

非目标：015-notes（已由 [AutoLang PLAN-1146](../../../auto-lang/docs/plans/1146-age-component-notes-015-av-replay.md) 交付）；A2Vue 收据；已交的 33 个 Widgets 页。

r2 新增职责：对普查中装载失败的 22 个示例按各自登记的入口逐例重放核实（D-985-W1-03）。

## 2. 架构方案

沿 104–126 各计划的既有做法：按组逐页（例）跑受检 AGE 桌面入口，遇到共享的语法/语义缺口时记录最小复现并交 AutoLang 对应 owner，不在本计划里改语言仓的共享语义。收据格式沿 `m2-autoui.md` §14 现有的「W1 原入口 / 实窗接收结果」两列表。

## 3. 技术评审

入口与命令沿用 1071 §9 与 105 附录：`ace_node_desktop_window.exe --source <app.at|page.at> --evidence <json> --instances 1 --hold-ms 2000 --min-frames 1`，必要时 `--project`。独立预期取各页规范源自身的声明与 125/123 的逐页表写法。

## 4. 需求分析与背景调查

2026-11-26 用户授权立项。对账明细、每行的现有证据边界见 AutoLang PLAN-985 §5「W1 AV 收据对账」与 KNOWN-DEBT D-985-W1-02。

本轮观察 auto-ui HEAD `1e004fc3`。已知起点：

| 行 | 现状 |
|---|---|
| 003-converter | 980 §9 记「003/010=example_theme_migration（主题面，旧道）」；003 有 `double`×2 model 字段与 `math.round`（980 D-④-3 首切片保留具名拒绝） |
| 011-calculator | `use prog_util: syms`＋`math.*`/`auto.clipboard`；980 记「011-pdigit 子面未动」 |
| 画廊 index | 装载级回放退出 4（见上） |
| button、form | 装载级回放退出 0、errors 为空；未做交互 oracle，不构成收据 |
| 其余 34 页 | 未实跑。「无收据」不等于「不能跑」 |

## 5. 详细设计

- 分母表以 PLAN-985 §5 的 39 行为准，不增不减；用户若后续裁定移出某行，在本节记录，不改分母合计。
- 每行收据至少含：入口命令、源路径与哈希、交付提交、独立预期、实际结果（值/帧/错误/关闭）、具名差异。
- 共享缺口按「最小复现＋owner＋关闭条件」记入本计划 §10，并回填 D-985-W1-02；本计划不自行改 auto-lang。

### 5.1 宿主实现分批（r3，用户裁定 B）

族划分按控件行为，不按页；每批都要：① 在 `widgets.rs` 的派发表加标签；② 加 `Action` 变体与 `State::apply`；③ 注册脚本可派发 target；④ 在证据 `widget_state` 暴露新状态字段；⑤ 真窗逐页复验并在 §9 记收据。

| 批 | 族 | 标签 | 覆盖页 | 目标 |
|---|---|---|---|---|
| P1 | 静态展示 | badge、alert、skeleton、breadcrumb*、label、avatar-fallback、card*、aspect-ratio、separator(label) | badge、alert、skeleton、breadcrumb、label、avatar、card、aspectratio、separator | 画出来（当前不可见），无派发 |
| P2 | 开关 | checkbox、switch、radiogroup/radioitem、toggle、togglegroup/item | checkbox、switch、radiogroup、toggle、togglegroup | 点击翻转、`checked`/`value` 绑定回模型、`widget_state.toggles` |
| P3 | 浮层 | dialog、alert-dialog、popover、sheet、drawer、hover-card、tooltip、dropdown-menu、context-menu | dialog、alertdialog、popover、sheet、drawer、hovercard、tooltip、dropdownmenu、contextmenu | 打开/关闭受 `open` 或内部状态控制，触发器可派发，项点击派发消息 |
| P4 | 选择 | select（补齐 trigger/item 渲染）、combobox/command、datepicker、calendar | select、combobox、datepicker、calendar | 打开列表、选项派发、选中值回读 |
| P5 | 输入 | form/form-label/form-description/form-message、input（绑定）、textarea（绑定） | form、input、textarea、label | 键入回模、校验消息 |
| P6 | 反馈 | toast-provider、toast/sonner 触发面 | toast、sonner | 触发消息产生可见提示、按时消失 |
| P7 | 导航/分栏 | tabs/tabs-list/tabs-trigger/tabs-content、sidebar/sidebar-menu* | tabs、sidebar | 切换面板、菜单按钮派发 |

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-W1-ROWS | modify | auto-lang `docs/specs/ace-migration/m2-autoui.md` §14 | §14 只登记 1071/110/116/117/121/122 的 W1 行 → 39 行补入，104/105/106/107/108/111–115/118–120/123–125 的既有 W1 行一并沉入 | 1097 需要单一消费入口 | AC-02 |

拟分支 `codex/plan-131-w1-missing-rows`，工作树 `D:/autostack/.wt/ui-131/auto-ui`（需 auto-lang/auto-web/auto-down 兄弟树时同组补建）。

## 6. 测试设计

| Case | AC | 真实入口与输入 | 可区分的结果 |
|---|---|---|---|
| V-01 | AC-01 | 003、011 原样源经 `--source`/`--project` | 原值/事件轨迹/中文与非法输入/两实例隔离各有独立预期；被具名拒的输入零效果 |
| V-02 | AC-01 | 37 个 Widgets 页逐页经画廊外壳或 `--source` | 每页有自己的操作与读回（展开/选择/关闭/重开），不是只装载或只截图 |
| V-03 | AC-01 | 画廊 index 装载 | 退出 0、errors 为空，侧栏可进入目标页 |
| V-04 | AC-02 | `m2-autoui.md` §14 | 39 行齐；对账脚本按页名/例名逐行可命中 |

窗口回放单实例，错开其他窗口测试；AG 线只跑受影响文件。

## 7. 验收标准

| 编号 | 完成条件 |
|---|---|
| AC-01 | 39 行各有归档交付的 AV/Iced 页级或例级收据，原源零改动，独立预期可追溯 |
| AC-04 | 22 个已登记示例各有一行「按登记入口可复现／已修复／具名移出」的结论，985 §5 据此改准（D-985-W1-03 关闭） |
| AC-02 | W1 行沉入 `m2-autoui.md` §14，985 §5 对账表与 D-985-W1-02 同步关闭 |
| AC-03 | 同树冻结独立复审，实际窗口证据与交付提交绑定 |
| AC-05 | P1–P7 每批：新增标签在 AV 真窗可见/可交互，脚本可派发 target 数 > 0，`widget_state` 有对应字段；对应页的 V-02 操作＋读回收据入 §9 |

## 8. 执行步骤

- [x] **T-01｜work｜冻结 39 行的入口、独立预期与首阻断**。逐页（例）跑一次装载级回放，记录哪些能过、哪些被拒及诊断。
- [x] **T-00｜work｜22 个已登记示例按登记入口重放核实（r2）**。逐例查归档计划登记的入口、准备步骤与后端要求，在当前 master 二进制上重放：能复现的补记当前结果；不能复现的按首阻断分组，给出「本计划修复／移交 AutoLang owner／改口径」的建议与体量估计，**先报用户裁定再动手修**。
- [x] **T-02｜work｜U01 与 U02**：button/label/input/form 及 U02 的 25 页，加 003、011。
- [x] **T-03｜work｜U03 余页与未归属页**：calendar/sidebar/toast/sonner、aspectratio/textarea/toggle/togglegroup。
- [x] **T-04｜work｜画廊 index** 及共享缺口的最小复现与 owner 登记。
- [x] **T-05｜work｜交互 oracle**：对已装载的行逐页补操作与读回。
- [x] **T-06｜work｜规范沉淀**：W1 行写入 `m2-autoui.md` §14。
- [x] **T-09｜work｜P2 开关族**：checkbox/switch/radiogroup/toggle/togglegroup 投影＋派发＋证据字段，五页复验。
- [ ] **T-10｜work｜P3 浮层族**：dialog/alert-dialog/popover/sheet/drawer/hover-card/tooltip/dropdown-menu/context-menu。
- [ ] **T-11｜work｜P4 选择族**：select 补齐、combobox/command、datepicker/calendar。
- [x] **T-12｜work｜P5 输入族**：form 部件、input/textarea 绑定与回读。
- [ ] **T-13｜work｜P6 反馈族**：toast/sonner/toast-provider。
- [ ] **T-14｜work｜P7 导航与分栏**：tabs、sidebar。
- [ ] **T-15｜work｜P1 静态展示族**：badge/alert/skeleton/breadcrumb/card/avatar/aspect-ratio。
- [ ] **T-07｜review｜独立复审**。
- [ ] **T-08｜merge｜落主、归档、向 985 交收据**。

## 9. 复审记录

**2026-11-27 开工授权**：`/goal 完成计划131`。按 r2 范围（39 行收据＋22 例重放核实）开工；T-00 的「先报用户裁定再动手修」不因该授权豁免。工作树 `D:/autostack/.wt/ui-131/auto-ui`，分支 `codex/plan-131-w1-missing-rows`，基面 auto-ui `9c6e5484`（代码与 `10045cc1` 相同）。回放二进制：`D:/autostack/.wt/lang-1146/auto-ui/target/debug/examples/ace_node_desktop_window.exe`，debug，SHA256 `8fdcd7126e3ef8707cbc5064434962aa29f23d029895c4b699b7f1bf450f0510`（1146 普查所用同一文件）。规范源：AutoOS `f665ce6`（widgets-gallery 工作区干净）。证据目录 `D:/autostack/plan-artifacts/plan-131/`。本机另有他人 cargo/rustc 构建在跑，本轮未触发任何编译。

stage: work | plan_id: PLAN-131 | plan_revision: r2 | round: 1 | task_ids: T-01（装载级部分）, T-00 | outcome: waiting（T-00 裁定）| worktree_path: D:/autostack/.wt/ui-131/auto-ui | branch: codex/plan-131-w1-missing-rows | base_commit: 9c6e5484 | code_commit: 无（未改产品代码）| dependency_revisions: auto-ui 10045cc1（二进制）, auto-lang 0e2ef146a（只读）, auto-os f665ce6 | blockers: 见 §10 Q1–Q3 | next_responsible_role: user

**T-01 装载级回放（39 行，`t01_load.py`）**。命令：`ace_node_desktop_window.exe --source <src> --evidence <json> --instances 1 --hold-ms 2000 --min-frames 1`，`P105_MEM_BACKEND=1`。Widgets 页取 `auto-os/widgets-gallery/src/front/pages/<页>.at` 单页为单元；index 取画廊外壳 `src/front/app.at`。证据 `plan-artifacts/plan-131/t01-base/`（逐行 log＋json，`summary.tsv` SHA256 `263d665ac43e8da97bfbff2fb789a6fce91e57c8c0bfaa1546e45d27fff1a10f`）；旧二进制对照 `t01-oldbin/`（auto-ui 主检出 2026-11-26 13:50 构建，SHA256 `51d0c9f5f7d8c07a13f9abef5dcad6a4c04b13b3df23cd79b61e85a450719a32`）。

| 结果 | 行数 | 行与首个阻断 |
|---|---|---|
| 退出 0、`errors=[]`、`frames_rendered=1` | 35 | form select combobox radiogroup checkbox switch datepicker dialog alertdialog popover sheet drawer hovercard tooltip dropdownmenu contextmenu tabs card avatar badge breadcrumb alert separator skeleton calendar sidebar toast sonner button label input aspectratio textarea toggle togglegroup |
| 退出 4 | 1 | **menubar**：`source.age.leaf-expr: FStr interpolation admits Str/int parts, found bool @10778`。旧二进制停在更早的 `expected spacer @6809` |
| 退出 4 | 1 | **index**：`source.undefined: official::area_chart:89:22: no local named self @3236`。旧二进制同一命令退出 0（仅 plan412 `sticky` 降级告警）——1146 合入后的新阻断 |
| 退出 4 | 1 | **003-converter**：`source.age.component-unsupported: field celsius is double`。两二进制相同 |
| 退出 4 | 1 | **011-calculator**：`source.age.structure: expected spacer at the bare-tag slot @14593`（`button f"OCT  ${.poct}" {`）。两二进制相同 |

装载通过不构成收据：35 页里 29 页没有任何 `on {}` 事件绑定，交互是 Iced 控件内部状态。实测 dialog 页 `--script 4:click:0:0` 返回 `event target 0 has no button/input binding`、`widget_state.expanded={}`（`plan-artifacts/plan-131/probe/dialog-*.{log,json}`），窗口运行器的脚本驱动不了控件内部交互。T-05 需要操作系统级指针/键盘输入（125 的做法），另见 §10 Q4。

**T-01 逐行入口与独立预期（39 行，源自各自原源，2026-11-27）**。入口统一 `--source`；页取 AutoOS `widgets-gallery/src/front/pages/<页>.at`。读回字段指窗口证据里应随操作变化的字段（`widget_state.*` 按控件族，`applied`/`states`/`dispatch_log` 按绑定与模型），实测核对记在 T-05。带「未定」的是自动抽取没能确定的部分，T-05 逐页读源确认。

| 行 | 控件与原页可读默认 | 操作 | 独立预期 |
|---|---|---|---|
| form | `form`＋`form-label/description/message`＋`input`；初值 `Username`/`Email` | 填用户名、提交 | 输入内容进入模型字段；提交后无值项显示校验消息，有值项清空消息 |
| select | `select/trigger/value/item/group/content`；`Fruits` | 打开并选一项 | 触发器文字变为所选项，菜单收起，重开显示选中项 |
| combobox | `popover`＋`command`（input/empty/group/item），model `selected`/`picked` | 打开、输入过滤、选框架 | 列表按输入收窄；无命中显示 `No framework found.`；选择后按钮文字变所选 |
| radiogroup | `radiogroup`＋`radioitem` | 选第二项 | 仅一项选中，前项取消 |
| checkbox | `checkbox`＋`label`，三张卡（含 disabled、checked） | 点第一项、再点一次 | 勾选态翻转两次回到未选；disabled 卡无变化 |
| switch | `switch`，三张卡（含 label、disabled） | 点两次 | 开→关；`widget_state` 对应槽位翻转；disabled 无变化 |
| datepicker | `popover`＋`calendar`＋`button` | 打开日历选日 | 触发器显示所选日期，日历收起 |
| dialog | `dialog`＋`trigger/title/description/close` | 点 `Open Dialog`、点 `Save changes` | 弹出含 `Edit Profile` 的模态，背景不可交互；关闭后模态消失 |
| alertdialog | `alert-dialog`＋trigger/action/cancel；model `show` | 打开、取消、打开、确认 | 取消只关框不改状态；确认关框并落状态 |
| popover | `popover`＋trigger/content | 点触发器 | 内容出现，再点外部收起 |
| sheet | `sheet`＋trigger/title/description/content | 打开 | 侧板滑出显示 `Edit Profile`，关闭后消失 |
| drawer | `drawer`＋trigger/title/description | 打开 | 底部/侧面板出现，关闭后消失 |
| hovercard | `hovercard`＋trigger/content＋`avatar` | 悬停触发器 | 卡片出现含 `Vue component library`；移开消失 |
| tooltip | `tooltip`＋provider/trigger/content | 悬停 `Add to library` 按钮 | 提示出现，移开消失 |
| dropdownmenu | `dropdown-menu`＋trigger/content/item/separator | 打开、选 `Settings` | 菜单列表出现，选择后收起 |
| contextmenu | `context-menu`＋trigger/content/item/shortcut | 右键 `Right click here` | 菜单出现在指针处，含四个项与快捷键；Esc 收起 |
| menubar | `menubar/menu/trigger/content/checkbox/radio/sub`；`show_urls=false`、`profile="ada"` | 装载（当前红）／修复后开 View、切 Profiles | 见 §9：当前首个阻断是 FStr `bool` 插值，收据待修复 |
| tabs | `tabs/tabs-list/tabs-trigger/tabs-content` | 切到第二页 | 内容切为 `Change your password here.`，激活项高亮转移 |
| card | 四张卡：basic/login/project/notifications | 装载与卡内按钮 | 四个 `card-*` 标题与描述齐；按钮可点 |
| avatar | `avatar`＋image/fallback | 装载 | 有图显示图，坏图回退 `SC` |
| badge | `badge`＋两卡（basic/variants） | 装载 | 全部变体徽标与文字齐 |
| breadcrumb | `breadcrumb/list/item/link/page/separator` | 装载 | 层级与分隔符齐，末项为 `Breadcrumb` |
| alert | `alert`＋text，两卡（basic/variants） | 装载 | `This is an alert message.` 与各变体文案齐 |
| separator | `separator`（横/纵）＋文本 | 装载 | 内容行间有分隔线，纵向卡内左右分栏 |
| skeleton | `skeleton`＋两卡 | 装载 | 占位块出现，无文本 |
| calendar | `calendar` | 装载、切上一月 | 月历网格与当月标题，切月后标题与网格同步变化 |
| sidebar | `sidebar` 八张卡；`projOpen=true` | 装载、折叠组 | 侧栏项与分组齐；折叠组展开/收起 |
| toast | `toast-provider`＋四卡 | 触发 toast | 提示出现在指定位置并按时消失 |
| sonner | `toast-provider`＋按钮 | 点按钮 | 提示出现并可关闭 |
| button | `button`＋四卡（basic/variants/sizes/events） | 点 `Button` | 触发 `showClickToast`；toast 出现 |
| label | `label`＋`input` | 点标签 | 焦点进入对应输入框 |
| input | `input` 五卡（含 file/disabled/label/button） | 输入文本 | 文本进入模型；disabled 卡不可编辑 |
| aspectratio | `aspect-ratio`＋`img`＋文本 | 装载 | 两卡比例 1:1 与各比例成立 |
| textarea | `textarea`＋三卡 | 输入多行 | 多行文本进入模型；disabled 不可编辑 |
| toggle | `toggle`＋文本 | 点两次 | 按下态翻转，`B/I/U` 字形不变 |
| togglegroup | `togglegroup`＋`togglegroup-item`；`alignment="center"` | 单选卡点第二项；多选卡点两项 | 单选卡仅一项激活；多选卡两项同时激活 |
| 003-converter | `double` model 字段＋`math.round` | 装载（当前红） | 见 §9 与 §10 Q3 |
| 011-calculator | `button f"…"` 裸标签＋`use prog_util` | 装载（当前红） | 见 §9 与 §10 Q3 |
| 画廊 index | 画廊外壳＋`official` 组件闭包 | 装载（当前红） | 见 §9 与 §10 Q2 |

**T-00 登记入口核对（22 例）**。逐份读 AutoUI 104–122 归档计划，登记入口与本次结果如下。`--source` 走组件面、`--project` 走包面，两者结果不同：1146 普查的 `census-source-current/` 日志写的是 `project load failed`，其「`--project` 与 `--source` 两个入口的退出码逐例相同」不成立。本轮在 Plan 131 树重跑 35 例 `--source` 普查（`census131.py`，`census-ui131/`，`summary.tsv` SHA256 `c92ccc2d7db215e20028a9b6f405c4b08f20dfdc6facd3c3e37547d85650a999`），带额外开关的登记变体在 `t00-registered/`，登记脚本回放在 `t00-scripts/`。

| 结论 | 数量 | 例 | 依据 |
|---|---|---|---|
| 按登记入口可复现 | 9 | 002、005、006、008、009、010、016、028、032 | `--source` 退出 0、`errors=[]`。010 登记 `--script 3:click:0:0` → `Submit`、`submitted=true`、applies 16；028 登记 `--script 2:click:0:0,100:click:0:17,140:click:0:3` → 退出 0、88 帧、`errors=[]`、首派发 `Open`；005 三次派发 `UseAuto`/`UseSolarized` 等、`errors=[]`。006/008/009/016/032 只复现到装载级（登记收据亦为装载级或未带脚本；032 的 65 s slow server 未重跑）。002 的登记收据是 `ace-node-counter` 派生副本的 cargo 测试，不是原样源窗口运行 |
| 不能复现 | 11 → **10**（013 已由 T-20 复现） | 007、012、018、020、025、026、027、029、030、031-paint | 见下表 |
| 另：普查记为装载的两例换入口即失败 | 2 | 024、038 | `--project` 退出 0；`--source` 退出 4（024 `app::app:139:29: no local named self`；038 `source.view-escape: app::app:143:39`）。不属 22 例，记作 985 口径更正 |

不能复现的 11 例（登记入口、当前首错）：

| 例 | 登记入口 | 登记收据 | 当前首错 |
|---|---|---|---|
| 007 | 104 `--source` | 从未开窗（style-call 未交） | `source.age.style-call: stat_value = section_title(…)` |
| 012 | 105 `--source`＋`P105_MEM_BACKEND=1` | 装载＋`click:0:9` 两次，a_h 7→6→5 | 组件面：`field cities is []str`；包面：`storage calls require the owning host` |
| 013 | 105 同上 | 装载＋ToggleAll 两次 | **T-20 已在登记入口复现并取得收据**（真窗两次 `ToggleAll` 读回 4 → 0，见 §9）。此前首错：组件面 `field st_todos is []Todo`；包面 `duplicate declaration Todo`（已修；包面收据按用户裁定取自 1112 的 ASE 入口，131 候选版本复跑通过） |
| 018 | 105 `--source` | 仅装载 | `source.syntax: module app::fmt: expected , or ), found float` |
| 020 | 116 `--project`＋媒体根＋真实后端 | 播放/切曲/定位 | `source.type-mismatch: app::player_store:22:12: expected str, found Str`（编译期，后端未轮到） |
| 025 | 112 明写 `ace_node_desktop` 不是其 AV 入口 | **无 AV/Iced 收据**（VM 桌面路线） | 组件面：`use is not part of this source profile`；包面：`expected fn, found store` |
| 026 | 113 `--source` | 装载＋CommitTx/RollbackTx；SQLite 走测试例 | `source.syntax: expected fn, found widget` |
| 027 | 114 `--source --file-root` | 装载＋BootTick（源曾改） | `verify.type-mismatch: collection_view:37:74: owned clone requires the same owned source and result type` |
| 029 | 117 窗口探针（源曾改） | 搜索/坏图恢复 | `verify.type-mismatch: asset_browser:103:31: owned clone …` |
| 030 | 116 `--project`＋媒体 | 播放/定位 24.7145 s | 包面：`unknown function dialog_open`；组件面：`field st_playlist is []` |
| 031-paint | 118 `--source`（release 例程） | tap/pen/Save/New/Load | `verify widget runtime MIR: ownership worklist exceeded its defensive visit bound` |

本轮未改产品代码、未新增用例；以上全部是窗口运行器实跑，单次 3–22 s。T-01 的逐行独立预期表尚未写出（随 T-05 逐页补），T-01 不勾选。

## 10. 待澄清事项

- 003（`double` model 字段）与 011（`use prog_util`、`math.*`）在 980 是具名拒绝的首切片；若语言侧仍不收，这两例的收据无法取得，需要用户裁定是补语言能力还是改口径。
- 127–130 与本计划共用 auto-ui 的计划号段；`.next-id` 随本计划一并推进到 132。
- **Q1（T-00）已裁定（用户，2026-11-27）：11 例不能复现按首错分三类，各类开一个 AutoLang 实现刀；本计划只做最小复现与移交，不自行修。** 修复进度按下表在本计划内跟踪（T-00 的移交台账）；025 走补证还是具名移出分母尚未裁定，仍挂在 Q1 下。

**T-00 移交台账（三类 AutoLang 实现刀，owner 待各刀立项时确定）**

| 刀 | 类别与首错 | 涉及示例 | 本计划的最小复现 | AutoLang 计划号 | 状态 | 关闭条件 |
|---|---|---|---|---|---|---|
| A | 组件切片不收列表 model 字段；列表 owned clone 类型不一（`owned clone requires the same owned source and result type`） | 012（`cities []str`）、013（`st_todos []Todo`）、029（`asset_browser:103:31`）、030（`st_playlist []`） | 已做 1 条：`repro/apps/a012-list-str`（单个 `var cities []str = […]` model 字段＋`for`），`--source` 退出 4、首错逐字相同；`--project` 退出 0。029/030/013 的列表字段未缩出（`a013-*`、`a027-payload-refs` 迷你版两入口均退出 0），定位点留给各刀：`packages/asset-browser/asset_browser.at:103:31`、`examples/ui/030-video-player/src/front/player_store.at` | 未立项（AutoLang 修复并入 P8） | **013 组件面已由 T-20 修复**（auto-lang 事件车道收列表字段 cell；auto-ui prep 内存后端改写）——登记入口真窗收据已取得；012/029/030 仍待移交 | 四例在登记入口（105/117/116 的 `--source`/`--project`）装载退出 0、`errors=[]` |
| B | 源级语法与类型拒绝 | 007（参数化 style 调用 `stat_value = section_title(…)`）、018（`app::fmt` 遇 `float`）、020（`player_store:22:12` `Str`/`str`）、026（`expected fn, found widget`）、027（`collection_view:37:74` owned clone）、031-paint（`ownership worklist exceeded its defensive visit bound`） | 已做 3 条：007 `repro/apps/b007-style-call`（`style s = section_title(size: "text-sm")`），两入口均退出 4、首错相同；018 `repro/apps/b018-float-param`（模块函数 `fn pct(x float) str`），`--project` 首错相同；003 的 `repro/r2-double-field.at`（`var c double = 0.0`）退出 4，对照 `r2b-f32-field.at` 退出 0（同族，003 属 Q3）。未缩出：020（`apps/b020-str-concat` 照抄 `player_store.at:12–22` 的函数体，两入口退出 0）、026、027（`owned clone`）、031-paint（`ownership worklist` 上限疑为体量相关） | 未立项 | 待移交 | 六例按各自登记入口取得装载级以上结果 |
| C | 包面（`--project`）拒绝 | 已做 1 条：013 `repro/apps/a013-two-importers`（`types.at` 的 `Todo` 经 `store.at` 与 `app.at` 两条 `use` 到达同一模块），`--source` 退出 4 `type Todo is declared more than once`，与包面 `duplicate declaration Todo` 同因；删掉 `app.at` 那条 `use`（`a013-one-importer`）即不再报重复。012 的 `storage.*` 未缩出（`apps/c012*` 得到的是更早的 `no local named storage` 或 `expected fn, found widget`） | 未立项（并入 P8） | **013 已由 T-20 修复**：包面 prep 不再给原生导入的记录类型注入局部声明；装载编译通过，两个最小例在两入口均退出 0。包面收据按用户裁定取自 1112 的 ASE 入口（131 候选版本 `ase_native_todo` 1/1）。012 仍待移交 | 两例 `--project` 装载退出 0 |
| Q1 余项 | 025 从无 AV/Iced 收据 | 025 | 不适用 | — | **待裁定** | 补 AV 收据，或用户裁定具名移出后改 985 §5 |

最小复现的运行方式：`python plan-artifacts/plan-131/repro/run.py <二进制>`，对 `repro/apps/*/src/front/app.at` 逐个跑 `--source` 与 `--project`，输出 `run1.out`–`run4.out`（带 pac.at 的有效结果是 `run3.out`、`run4.out`；迷你工程需要 `pac.at`，否则 `--source` 在首个 `use` 处报 `use is not part of this source profile`）。

同族但不在 22 例内、随对应刀一并移交的行：index 与 024 的图表组件 `no local named self`（Q2，待裁定是否由本计划代跑二分）；menubar 的 FStr `bool` 插值、011 的 `button f"…" {}` 裸标签（缩到单文件尚未成功：`repro/r1-fstr-bool.at`、`r3-button-flabel.at` 均退出 0，原页才触发）。
- **裁定记录（用户，2026-11-27）**：① **025 具名移出** W1 的 AV 分母，并在 T-08 更正 985 §5（它从无 AV/Iced 收据，112 已明确其 AV 入口不是 `ace_node_desktop`）。② **`no local named self` 由本计划代跑二分**（只诊断、不改语言仓，定位到提交后交 AutoLang owner；注意 auto-ui master 与 auto-lang master 当前配不上，二分需同时钉两仓版本）。③ **003/011 补语言能力**，并入 T-00 移交台账的 B 类刀；011 的触发条件未缩出单文件复现，立项时如实写明。
- **Q2（待裁定）：index、menubar、003、011、024 的 `no local named self` 一族是 1146 合入后的回退还是此前未覆盖的路径。** index 与 024 都在图表组件里报 `self`，旧二进制 index 退出 0、新二进制退出 4。建议先由 AutoLang 做二分定位（1146 的 `plan-artifacts/plan-1146/bisect*` 脚本可复用），本计划不占位。请裁定是否由本计划代跑二分。
- **Q3（待裁定）：003 的 `double` model 字段与 011 的 `button f"…"` 裸标签。** 沿 2026-11-26 立项时的待定项：补语言能力，还是改口径（具名移出/改记 A2Vue 收据）。两者都是 `auto-ui/examples` 原源零改动前提下的语言缺口。
**T-05 首次实跑（2026-11-27，锁屏下的窗口级观察）**。工具：`plan-artifacts/plan-131/t05.py`（`PrintWindow` 抓客户区，不受锁屏与遮挡影响；`PostMessage` 送指针/键盘；截止时由宿主写证据 JSON）与 `plans/s-<页>.json`（35 页各一份，`--source`、hold 12 s、settle 4 s）。产物：`t05/s-<页>-a.png`（35 张 1280×800 客户区首屏，全部生成）。

- **抓屏可用**：`PrintWindow(hwnd, hdc, 2)` 在锁屏下返回 1、0.03 s，得到完整页面（例：`t05/dialog1-0.png`、`t05/d02`）。
- **输入不可用**：`SetForegroundWindow` 返回 0、`GetActiveWindow() != hwnd`；在 dialog 页按屏幕坐标点 `Open Dialog` 两次后，证据 `widget_state` 全空（`focus=null`、`expanded={}`）、`applies=2`、`errors=[]`，与点前相同。对照：`PostMessage(WM_CLOSE)` 能让进程 0.1 s 内退出（exit 7），说明消息通道通、但指针/键盘在没有活动窗口时不被接收。
- **渲染面的实测事实**（决定这些页能不能出“页级收据”）：
  - `alert`、`button`、`dialog`、`checkbox` 等页渲染的是文档正文与标签，控件本体要么不可见（checkbox 的 `Simple` 卡内 20–700 px 全白，`t05/crop-checkbox-simple.png`），要么只剩淡色文字（dialog 的 `Open Dialog`/`Edit Profile`/`Save changes`）。
  - `alertdialog` 落到诊断转储（画面为 `session generation 1` / `instance 0` / `t0: …` / `activeTab = preview` / `show = false` / `· alert-dialog-title: Are you absolutely sure?`），即该页没有 widget tree，走的是 `ace_node_desktop.rs:5267` 的文本回退。
- **结论**：这 35 页的“操作＋读回”型收据必须先解锁（拿到活动窗口）才能继续；同时已能看到，其中一部分页在 AV 宿主里根本没有可交互的控件投影——那属于宿主能力缺口，需要单列，不能算收据。
**2026-11-27 解锁后复测（关键结论）**。会话已解锁（`LogonUI` 不在、`SetForegroundWindow` 返回 1、`GetForegroundWindow` 为该窗口、点窗框关闭按钮能退出 7），合成指针点到页面控件上仍无变化（dialog 的 `Open Dialog`、select 的触发器、togglegroup 的 B/I/U、textarea 的输入框：点击后 `widget_state` 全空、像素差为 0、键入无回显）。改用宿主自带的脚本派发通道后拿到决定性结果：

| 探测 | 结果 |
|---|---|
| `--script 4:click:0:0`（alertdialog） | 退出 0、`dispatch_log=[openDialog]`、`states` 由 `show=false` 变 `show=true`、`errors=[]`（`t05/pc3.json`）|
| 同法点 toast / sonner / button / combobox / sidebar 的 target 0–3 | 全部 `event target N has no button/input binding`（`t05/a1.json`–`a20.json`）|
| 35 页证据里的 `buttons`（脚本可派发目标） | 只有 alertdialog 有 1 个（`openDialog`）；其余 34 页为 0 |

原因是 AV 组件渲染器只投影一小组标签（`ace_node_desktop/widgets.rs` 的派发表：input/textarea/icon/avatar(src)/separator/select/accordion/svg/video/carousel/collapsible/pagination/progress/slider/button/mouse-area/link/sidebar_menu_button/codeblock/text 等），其余标签按静态子节点渲染；只有被收进 `button_targets` 的原生点击按钮才能派发。逐页未被投影的控件族：

| 页 | 未被渲染器投影的标签 |
|---|---|
| form | form-label、form-description |
| select | scroll、select-trigger/value/item/label |
| combobox | command 全家、popover-content/trigger |
| radiogroup | radiogroup、radioitem |
| checkbox | checkbox |
| switch | switch |
| dialog | dialog-trigger/title/description/close |
| alertdialog | alert-dialog 全家（该页落到文本转储，见上轮） |
| popover / sheet / drawer / hovercard / tooltip / dropdownmenu / contextmenu / tabs | popover 系、sheet 系、drawer 系、avatar-image/fallback、tooltip 系、dropdown-menu-item、context-menu 系、tabs 系 |
| card | card 全家、avatar 系、select/switch 内嵌 |
| badge / alert / skeleton / avatar(src 缺)/ breadcrumb | badge、alert、skeleton、breadcrumb 系 |
| calendar / datepicker | calendar 本身 |
| sidebar | sidebar 容器与 collapsible-trigger（仅菜单按钮可点） |
| toast / sonner | toast-provider（页面无 onclick，只有 `on {}` 处理器，无派发站点） |
| aspectratio | aspect-ratio |
| toggle / togglegroup | toggle、togglegroup 系 |

**P2 开工记录（2026-11-27）**。工作树 `D:/autostack/.wt/ui-131/auto-ui`，同组兄弟树 `auto-lang`（固定 `4844f0fca`，即 PLAN-1146 合入点）、`auto-web`（`5d97406`）、`auto-down`（`456c86a`）。**依赖配对发现**：auto-lang master `cc32ca6fc` 已含 PLAN-1134 的 `DispatchState::Sliced`，而 auto-ui master 的 `ace_state_bridge.rs:597` 还没适配，两者直接配对编译失败（`non-exhaustive patterns`）；按 1146 的基面把兄弟树固定在 `4844f0fca` 才能构建。这条计入 §10 的跨仓事实，不属本计划修。已实现（未提交）：`widgets.rs` 加 `Action::Toggle`/`Radio`/`ToggleGroup`、状态 `checks`/`radios` 与证据字段、`checkbox`/`switch`/`toggle`/`radiogroup`/`togglegroup` 渲染与脚本 target 注册，附 3 个单测。

**T-09～T-15｜宿主实现 P2–P1 与脚本化派发（2026-11-27）**

提交（工作树 `D:/autostack/.wt/ui-131/auto-ui`，基面 `9c6e5484`）：`d1b4b559`（P2 开关族）、`b4448e3a`（P3 浮层）、`d1c61991`（P3 收尾＋`control` 脚本步）、`6bda7f78`（tabs、select、静态展示族）、`45d8f4ec`（嵌套折叠触发器、可键入控件＋`typecontrol` 脚本步）、`2ac67db5`（select 选项递归计数、calendar 静态网格）。

- **实现**：`widgets.rs` 新增 `Action::Toggle`/`Radio`/`ToggleGroup`/`Overlay` 与状态 `checks`/`radios`/`overlays`（均进证据 `widget_state`，另暴露 `selected`、`inputs`）；投影 `checkbox`/`switch`/`toggle`/`radiogroup`/`togglegroup`、`dialog`/`sheet`/`hovercard`/`tooltip`/`context-menu`（既有原生动层覆盖 `popover`/`drawer`/`dropdown-menu`/`datepicker`）、`tabs`、`calendar` 静态网格、`badge`/`alert`/`card`/`skeleton`/`avatar-fallback`/`aspect-ratio`；带 authored onclick 的任意标签按派发按钮渲染；折叠触发器递归查找。
- **脚本化派发**：OS 键盘注入会抢用户前台且随时序漂移，改用宿主脚本步 `tick:control:实例:序号`（取 widget tree 第 N 个控件的动作，走与键盘/指针相同的 `State::apply`）与 `tick:typecontrol:实例:序号:文本`（走 `Action::Input`）。禁用项或无动作项记 `script control i:N has no dispatching target`。
- **检查**：`cargo test -p auto-ui-runtime --features ace-bridge --lib widgets::tests` 17/17（0.11 s；新增 8 例：勾选翻转与禁用、switch/toggle 可见态、radiogroup 互斥与 togglegroup 多选、浮层开合与内容门控、hovercard 标签归一、`control` 按序号取动作、嵌套折叠触发器、输入控件可定位与键入）。`cargo test -p auto-ui-runtime --features ace-bridge --test ace_node_desktop -- --test-threads=1`（先 `ace_node_desktop_window --prep-only`、`ace_hello_window --prep-only --provider p980_nd_bytelen`，设 `ACE_NODE_DESKTOP_PREPARED_RUSTC`）11 通过、1 既有 ignored、0 失败（0.59 s）；未准备时 8 例报 `PREPARATION_REQUIRED`，属准备缺失。统一全量回归留给复审/合入。
- **收据**（`--source` 真实窗口、`--instances 1`、`--hold-ms 6000 --min-frames 2`、`P105_MEM_BACKEND=1`；证据 `plan-artifacts/plan-131/p3s/`、`p4s/`、`p5/`、`t05/p2-*`、`t05/s1-*-a.png`、`t05/contact-p1.png`）：

| 页 | 脚本 | 读回 |
|---|---|---|
| checkbox | `control 0` / `control 2` | `checks{727:true}` / `checks{1329:false}`（序号 1 为禁用项，具名拒绝） |
| switch | `control 0` / `1` | `checks{659:true}` / `{832:true}` |
| toggle | `control 0` / `1` / `2` | `checks{697/829/963:true}` |
| radiogroup | `control 0` / `1` | `radios{722:0}` / `{722:1}` |
| togglegroup | `control 0` / `1` / `2` | `expanded{969:[0]/[1]/[2]}` |
| dialog | `control 0`；`0,0` | `overlays{748:true}`；再点回 `false` |
| sheet | `control 0` | `disclosure{677:true}` |
| hovercard | `control 0` | `overlays{766:true}` |
| tooltip | `control 0` | `overlays{739:true}` |
| contextmenu | `control 0` | `overlays{727:true}` |
| popover / drawer | `control 0` | `disclosure{912:true}` / `{724:true}` |
| dropdownmenu | `control 0`；`0,1` | `disclosure{735:true}`；选首项后 `false` |
| combobox | `control 0` | `overlays{884:true}` |
| datepicker | `control 0` | `disclosure{670:true}` |
| select | `control 0`；`0,0,0` | `selected{680:0}`；`{680:2}` |
| tabs | `control 0` / `1` | `pages{701:0}` / `{701:1}` |
| sidebar | `control 0` | `bindings{projOpen:false}` |
| input | `typecontrol 0/1/2: hello` | `inputs{675/972/1427:"hello"}` |
| textarea / form | `typecontrol 0: …` | `inputs{635:"hello world"}` / `{839:"ada"}` |
| badge、alert、skeleton、separator、card、avatar、aspectratio、calendar、toast、sonner | 装载截图 | 展示级：均已画出 |

以上逐页 `errors=[]`（具名拒绝的探测除外）。P2 另有 OS 键盘协议的早期收据（Tab 定位＋Space，`t05/p2-*`、`t05/p2-cb-after-crop.png`），与脚本步结果一致。**具名缺口的续修（auto-ui `05216c27`，用户指示“继续实现”）**：① 任意标签上的 authored `onclick`（键名不分大小写，画廊页写 `onClick`）都收进事件按钮表；② 带 authored 按钮且含预览卡的页也走控件视图（原判定退回文本转储），按钮在控件树里按 `button_targets` 派发；③ 浮层与折叠的 `open: .field` 读模型实时值，触发器带 authored 按钮时派发其处理器；④ `control` 步派发 AV 事件时等事件被取走再 settle。检查：`widgets::tests` 17/17，`ace_node_desktop` 11 通过、1 既有 ignored。

| 页 | 脚本 | 读回 | 结论 |
|---|---|---|---|
| alertdialog | `control 0` | `dispatch=[openDialog]`，模型 `show=true` | 打开 ✓（经模型绑定）；`Cancel`/`Continue` 的处理器调用外部 `toast()`，AV 车道未编译该处理器（`no on confirmAction handler is declared`），具名 |
| combobox | `control 0`，再 `1` | `dispatch=[PickVue]`，模型 `selected="Vue"` | 选项派发 ✓；序号 2 一次触发 `PickReact` 并连带派发其余四项（待查，具名） |
| sidebar | `control 0` / `2` | `dispatch=[AddProject]` / `[MessageMore]` | 菜单按钮派发 ✓ |
| sidebar | `control 1` | `bindings{projOpen:false}`，模型 `projOpen` 仍 `true` | 触发器无 authored 处理器；组件车道没有模型字段回写通道（写回只在包车道 `dispatch_input` 里），具名 |
| toast / sonner | `control 0` | `no on showToast handler is declared` | 按钮已收集，但处理器体是外部 `toast()`，AV 车道不编译（104 记过的 foreign handler 边界），只有展示级 |

**受影响回归（2026-11-27，`reg-affected.log`、`p114base.log`、`p114fail.log`、`p104fail.log`）**：

| 范围 | 结果 | 判定 |
|---|---|---|
| `plan105_u03_sites` | 1 通过、1 ignored | 通过 |
| `plan110_av_lane` | 4 通过 | 通过 |
| `plan114_file_session` | 3 通过 | 通过 |
| `plan111_package_text_input` | 1 通过 | 通过 |
| `plan106_window_render`（`AUTO_UI_ACE_NODE_E2E=1`） | 3 通过，9.50 s | 通过 |
| `plan113_026_sqlite_bridge`（E2E） | 1 通过，3.37 s | 通过 |
| `plan104_window_render`（E2E） | 4 通过、1 失败 | 失败例是 `p104_007`：示例 007 自身装载失败（`style-call`，即 T-00 已登记的 007 不可复现），与本计划改动无关 |
| `plan114_widget_packages` | 58 通过、3 失败 | 3 例（`desktop_package_button_delivers…`、`desktop_package_routes_typed…`、`p107_chart_builder_uses_types…`）在**基面源码**上同样失败（把三个改动文件切回 `9c6e5484` 复跑结果一致），属 auto-ui master 与 auto-lang `4844f0fca` 配对下的既有红，不是本计划引入 |

未跑：auto-ui 全量固定组（留给复审/合入按受影响并集执行）。

**T-06 规范沉淀（2026-11-27）**。auto-ui：`docs/specs/runtime/ace-package-widgets.md` 新增「Gallery control projections and script activation (PLAN-131)」（`0a47cc90`、`b6bc6433`、`7715daad`）。auto-lang：分支 `plan-131-spec`（工作树 `D:/autostack/.wt/ui-131/auto-lang-spec`，基面 `20e805f2c`）提交 `3630a63bb`——`docs/specs/ace-migration/m2-autoui.md` §14 新增「AutoUI PLAN-131 的 W1 补收据（39 行）」，`docs/plans/985-ace-m2-certification.md` §5 更正 025 行为具名移出。两处都随 T-08 落主。

**T-04 `no local named self` 二分（2026-11-27）**。auto-lang `8fd9a357e`（旧二进制基面，index 退出 0）→ `4844f0fca`（退出 4）。`git bisect run`（`plan-artifacts/plan-131/bisect.sh`，每步重编窗口例程后跑画廊外壳）在两端点得到 好=0 / 坏=4，但中间 20 余个提交与当前 auto-ui 源码配不上、编译失败被跳过（`bisect-steps.log`）；其中 `ad02fc2f8`（PLAN-120 合入点，11-26 17:24）已坏，故**回退落在 auto-lang `8fd9a357e..ad02fc2f8`（PLAN-120 批次）**。报错位置是 `official::area_chart` 的 `.Init` 里读 `self.data` / `self.fields`（`for d in .data { for f in .fields { var v = d[f] … } }`），即包内子组件处理器里的字段简写在降级后落到 `self`。该批次里改到组件降级中 `self` 的提交是 `ba60dfd33`（bind store delegation payloads and dynamic-list row operations）与 `25fe0111a`（type the float and dynamic-row seams），交 AutoLang owner 按配对的 auto-ui 版本复核；本计划不改语言仓。

**T-05 已取得的收据（2026-11-27，`--source` 真实窗口）**

交互级（操作＋读回）：

| 页 | 入口与脚本 | 读回 | 结论 |
|---|---|---|---|
| alertdialog | `--source pages/alertdialog.at --script 4:click:0:0 --instances 1 --hold-ms 6000 --min-frames 1`，`P105_MEM_BACKEND=1` | 退出 0；`dispatch_log=[openDialog]`；`states` `show=false → true`；`errors=[]`（`t05/pc3.json`）| 打开动作真派发；`Cancel`/`Continue` 不在可派发目标里，句柄链到此为止（具名） |

展示级（真实窗口装载＋结构读回，无操作站点，见 Q5）：35 页统一 `--source`、`--instances 1`、`--hold-ms 2000–12000`、`--min-frames 1`、`P105_MEM_BACKEND=1`，全部退出 0、`errors=[]`、`frames_rendered=1`；首屏截图在 `t05/s-<页>-a.png`（`avatar` 缺）。下表是逐页读回；“可派发”= 证据里 `buttons` 的脚本目标数。

| 页 | frames | errors | applies | labels | 可派发 | 首屏 | 未投影控件族（前 4） |
|---|---|---|---|---|---|---|---|
| form | 1 | 0 | 2 | 27 | 0 | 有 | form-description,form-label |
| select | 1 | 0 | 2 | 21 | 0 | 有 | scroll,select-item,select-label,select-trigger |
| combobox | 1 | 0 | 8 | 24 | 0 | 有 | command,command-empty,command-group,command-input |
| radiogroup | 1 | 0 | 2 | 18 | 0 | 有 | label,radiogroup,radioitem |
| checkbox | 1 | 0 | 2 | 26 | 0 | 有 | checkbox,label |
| switch | 1 | 0 | 2 | 17 | 0 | 有 | label,switch |
| datepicker | 1 | 0 | 2 | 27 | 0 | 有 | — |
| dialog | 1 | 0 | 2 | 28 | 0 | 有 | dialog-close,dialog-description,dialog-title,dialog-trigger |
| alertdialog | 1 | 0 | 3 | 23 | 1 | 有 | alert-dialog,alert-dialog-action,alert-dialog-cancel,alert-dialog-description |
| popover | 1 | 0 | 4 | 20 | 0 | 有 | h4 |
| sheet | 1 | 0 | 3 | 19 | 0 | 有 | sheet,sheet-description,sheet-title |
| drawer | 1 | 0 | 2 | 27 | 0 | 有 | drawer-description,drawer-title,drawer-trigger |
| hovercard | 1 | 0 | 3 | 27 | 0 | 有 | avatar-fallback,avatar-image,h4 |
| tooltip | 1 | 0 | 3 | 22 | 0 | 有 | — |
| dropdownmenu | 1 | 0 | 2 | 31 | 0 | 有 | dropdown-menu-item |
| contextmenu | 1 | 0 | 3 | 43 | 0 | 有 | context-menu-content,context-menu-item,context-menu-shortcut,context-menu-trigger |
| tabs | 1 | 0 | 4 | 19 | 0 | 有 | tabs,tabs-content,tabs-trigger |
| card | 1 | 0 | 12 | 45 | 0 | 有 | avatar-fallback,avatar-image,card,card-content |
| avatar | 1 | 0 | 2 | 24 | 0 | 无 | — |
| badge | 1 | 0 | 2 | 22 | 0 | 有 | badge |
| breadcrumb | 1 | 0 | 2 | 20 | 0 | 有 | breadcrumb-link,breadcrumb-page |
| alert | 1 | 0 | 5 | 15 | 0 | 有 | alert |
| separator | 1 | 0 | 6 | 15 | 0 | 有 | — |
| skeleton | 1 | 0 | 2 | 15 | 0 | 有 | skeleton |
| calendar | 1 | 0 | 2 | 26 | 0 | 有 | — |
| sidebar | 1 | 0 | 29 | 78 | 0 | 有 | collapsible-trigger,sidebar |
| toast | 1 | 0 | 14 | 35 | 0 | 有 | — |
| sonner | 1 | 0 | 2 | 23 | 0 | 有 | — |
| button | 1 | 0 | 3 | 36 | 0 | 有 | — |
| label | 1 | 0 | 2 | 21 | 0 | 有 | label |
| input | 1 | 0 | 2 | 39 | 0 | 有 | label |
| aspectratio | 1 | 0 | 10 | 19 | 0 | 有 | aspect-ratio |
| textarea | 1 | 0 | 2 | 29 | 0 | 有 | label |
| toggle | 1 | 0 | 5 | 25 | 0 | 有 | toggle |
| togglegroup | 1 | 0 | 10 | 24 | 0 | 有 | togglegroup,togglegroup-item |

**后果（需用户裁定，见 §10 Q5）**：35 个可装载页里，只有 alertdialog 能做出“操作＋读回”型收据；其余 34 页在 AV 宿主里没有可派发站点，无法按 V-02 取得交互收据。这不是解锁能解决的，是宿主组件投影的覆盖问题。

- **批量抓屏结果**：35 页里 34 页拿到首屏（`t05/s-<页>-a.png`，1280×800），`avatar` 未出图（窗口 40 s 内没出现，日志 `deadline reached (frames=4/1)`，`PrintWindow` 返回空图，待解锁后重测）。`contact.png` 是 34 张的总览拼图。
- **首屏渲染的初判**（仅据画面，逐页最终判定留到解锁后的交互回放）：`toast`（深色/绿色提示卡）、`aspectratio`（比例框与图片）、`togglegroup`（B/I/U 控件）、`skeleton`（灰块）、`separator`（分隔线）等确实画出了控件；`checkbox`、`switch` 的卡片区基本是空白（控件未画出）；`alertdialog` 是文本回退转储。初判不能替代读回，本行不作收据。

- **具名缺口（T-07 阶段复审 M6，2026-11-28）：对 `double` 字段取负在事件车道上报内部错误。** `-.c`（c 为 double）⇒ `source.internal: generated Atom text failed to bind … neg_f64 is not a case of enum UnaryOp (cases: neg_i32, not_bool, neg_f32)`。这是 T-18 的既有缺口（Atom 的 `UnaryOp` 枚举没有 f64 分支），不在「运算位字面量按 f64 定型」的追认范围内；`0.0d - .c` 可用。原版 003 不触发。补法是给 Atom 的 `expr.unary` 加 `neg_f64` 并对齐发射侧，交 T-18 的 owner 或 T-08 前的终审。同批具名未改的小项见 §9「T-07 阶段复审」M5。
- **Q5（T-05，待裁定，2026-11-27）：34/35 页在 AV 宿主里没有可派发站点，“操作＋读回”型页级收据无法取得。** 见 §9「解锁后复测」：渲染器只投影一小组标签，`buttons` 只有 alertdialog 有 1 个目标。三条路：(A) 接受“展示级收据”（真实窗口、`errors=[]`、叶/标签/首屏截图齐，加逐页命名的未投影控件族），把这些行按展示级记账；(B) 开 AutoUI 宿主实现刀，把 checkbox/switch/select/dialog/popover/tabs/toggle 等投影成可交互控件并接上派发（体量大，可能要按族拆几个计划）；(C) 这些行暂不签发 `UI-W1-AV`，等宿主补能力。请裁定走哪条；选 (A) 的话是否同时接受把 (B) 记为具名债务。
- **Q4（T-05 环境阻塞，2026-11-27）：当前会话锁屏，操作系统级输入拿不到可核对的画面。** 证据：`LogonUI.exe` 在跑（session 1，与本会话同一 session）、`Graphics.CopyFromScreen` 抛「句柄无效」、全屏截图只得到桌面壁纸，而同一次运行的窗口证据为 `frames_rendered=1211`、`errors=[]`、`closed=false`、25.7 s、退出 6（deadline）——窗口在离屏渲染。另测出两条驱动约束：对 Iced 窗口调用 `ShowWindow(SW_RESTORE)` 会让 `accesskit_windows` 在 `subclass.rs:168` panic（必须先于首次显示建立 subclass），所以驱动只能 `SetForegroundWindow`、不能 restore；在同一进程里先聚焦再 `sleep` 会让驱动线程停摆，已改为 PowerShell 驱动（`plan-artifacts/plan-131/drive.ps1` + `plans/*.json`）。**解锁动作**：保持 console 会话登录且不锁屏（或接入一个活动的 RDP/ToDesk 画面），之后重跑 T-05。脚本与步骤已在手，解锁即可续。

2026-11-27 复测：仍锁屏（全屏截图是锁屏画面：大时钟 03:2x、11月27日，`LogonUI.exe` 仍在）。另试了不依赖画面的替代路线——UI Automation：`uia_probe.ps1` 能拿到窗口（`AutoUI Widgets`，矩形随每次运行漂移），但 `Descendants` 只有 6 个，全是系统标题栏（`系统菜单栏`/最小化/最大化/关闭），AccessKit 没有把 Iced 内容挂进 UIA 树。所以这条路线也给不出控件级读回，仍需解锁后走坐标点击。
- 主检出当前有三份未提交的文档改动（`docs/design/README.md`、`docs/design/autoui/component-library-extension-strategy.md`、`docs/plans/README.md`），非本计划所有，合入前需其所有者提交或移走。

stage: goal | plan_id: PLAN-131 | plan_revision: r2 | round: 1 | from: work | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: none | next: user

stage: goal | plan_id: PLAN-131 | plan_revision: r2 | round: 2 | from: user | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: none | next: user

stage: goal | plan_id: PLAN-131 | plan_revision: r2 | round: 3 | from: work | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: none | next: user

stage: goal | plan_id: PLAN-131 | plan_revision: r2 | round: 4 | from: user | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: none | next: user（解锁 console 会话；裁定 025/Q2/Q3）

stage: goal | plan_id: PLAN-131 | plan_revision: r2 | round: 5 | from: work | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: none | next: user（解锁 console 会话；裁定 025/Q2/Q3）

stage: goal | plan_id: PLAN-131 | plan_revision: r2 | round: 6 | from: work | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: none | next: user（Q5 收据口径；025/Q2/Q3）

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 7 | from: work | to: work | status: executing | outcome: pass（P2 交付）| worktree: D:/autostack/.wt/ui-131/auto-ui | commit: d1b4b559 | next: work（P3 浮层族）

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 8 | from: work | to: work | status: executing | outcome: pass（P3 部分）| worktree: D:/autostack/.wt/ui-131/auto-ui | commit: b4448e3a | next: work（P3 余 sheet/hovercard/alertdialog）

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 9 | from: work | to: work | status: executing | outcome: pass（P3 收尾＋P4/P7/P1 首批）| worktree: D:/autostack/.wt/ui-131/auto-ui | commit: 6bda7f78 | next: work（P4 余项、P5、P6、P7 sidebar、P1 核对）

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 10 | from: work | to: work | status: executing | outcome: pass（P4/P5/P6/P7/P1 首轮）| worktree: D:/autostack/.wt/ui-131/auto-ui | commit: 45d8f4ec | next: work（T-04 二分与移交、T-06 沉淀）

**T-07 阶段复审（review_scope: phase；2026-11-27）**

stage: review | review_scope: phase | reviewer_identity: 独立上下文子代理（与实现不同上下文；未做像素核对，两次抓屏抓到前台浏览器后弃用）| plan_id: PLAN-131 | plan_revision: r3 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-131/auto-ui | branch: codex/plan-131-w1-missing-rows | reviewed_commit: 7715daad | base_commit: 9c6e5484 | dependency_revisions: auto-lang 4844f0fca（固定）、auto-web 5d97406、auto-down 456c86a | spec_inputs: `docs/specs/runtime/ace-package-widgets.md`「Gallery control projections and script activation」| acceptance_results: AC-05 P2 partial、P3 partial、P4 fail、P5 partial、P6 fail、P7 partial、P1 partial | pending_closeout_gates: auto-ui 全量固定组 | findings: 见下 | evidence: `plan-artifacts/plan-131/review/NOTES.md` 与同目录证据、`src/` 反例源 | next: work

| ID | 级别 | 位置 | 问题 |
|---|---|---|---|
| F-131-R1-01 | blocker | `widgets.rs` | P6 没有实现：toast/sonner 触发按钮的处理器是外部 `toast()`，AV 车道不编译；T-13 不应勾选 |
| F-131-R1-02 | major | `widgets.rs` `label()`、默认分支 | 只认裸标签与 `span`/`td` 的 `text:`；`button (text: "Show Dialog")`、tabs 触发器、菜单项、`label (text:)` 全是空白。判定改动后这些页从文本转储改走控件视图，空白成为页面级回退 |
| F-131-R1-03 | major | `composite.rs` `native_select` | 可见的下拉只读直接子项，选项嵌在 `select-group`/`scroll` 里时为空且禁用；脚本 target 却按递归计数推进 `selected` |
| F-131-R1-04 | major | `widgets.rs` overlay/tabs | 关闭的浮层内容、未激活的面板被跳过时没有消费文本叶，其后的 `text` 错位（反例 `ce_text_after_overlay.at`：尾部文本显示成浮层内的文本） |
| F-131-R1-05 | major | `widgets.rs` 派发分支 | authored onclick 元素只画成按钮，子节点丢失（sidebar 的 `sidebar_group_action` 只剩空按钮） |
| F-131-R1-06 | minor | `widgets.rs` overlay | 触发器带 authored 按钮而 `open:` 未绑定时永远打不开 |
| F-131-R1-07 | minor | `widgets.rs` overlay | 触发器自身的 onclick 不被识别（与 `collapsible()` 不一致） |
| F-131-R1-08 | minor | `widgets.rs` `select_control` | 零选项的 select 不登记控件，后续序号整体前移（反例点到后面的 checkbox） |
| F-131-R1-09 | minor | `widgets.rs` `togglegroup` | 不读初始 `value:`；单选模式可取消到空 |
| F-131-R1-10 | minor | `widgets.rs` | 重复 `collect_tag`、空操作、无效截断、被原生动层抢先的标签 |
| F-131-R1-11 | minor | `widgets.rs` `radiogroup` | 单选项无文字 |

规范（E）：`select` 保留原生下拉（对嵌套选项不成立）、四个浮层根经 `overlays`（字面面板仍走 `render_panel` 记 `disclosure`）、任意标签的 onclick 都渲染为派发按钮（有专属分支的标签不然）三句与代码不符；缺零选项 select、`value:`、未绑定触发器、子节点丢失、文本游标、面板按位置匹配、日历硬编码等事实。combobox 连带派发：复审未能复现（`0:0,40:0:2` 只派发 `PickReact` 一次），**未定论**。plan114_widget_packages 复审跑出 17 失败（作者跑出 3），均为包车道用例，未进 `flat_widget_view`；基面对照只做过那 3 例。

检查计时（复审实测）：`widgets::tests` 17 通过 0.11 s；`ace_node_desktop` 11 通过 1 ignored 4.3 s；`plan106_window_render` 3/3 4.3 s；`plan113_026_sqlite_bridge` 1/1 4.1 s；`plan104_window_render` 4 通过 1 失败（007）；新增 8 个单测各 0.04 s。

处置：T-10、T-11、T-13、T-14、T-15 重新打开；T-13（P6）因处理器在 AV 车道不可编译，改为具名移交给 AutoLang 刀（外部 `toast()` 处理器），不再计为本计划可交付项。

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 11 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: 7715daad | next: work

**T-07 阶段复审的修复（work，auto-ui `b8afec79`，2026-11-27）**

stage: work | plan_id: PLAN-131 | plan_revision: r3 | outcome: pass（修复提交，待复审）| worktree_path: D:/autostack/.wt/ui-131/auto-ui | branch: codex/plan-131-w1-missing-rows | code_commit: b8afec79 | task_ids: T-10、T-11、T-14、T-15（T-13 改为移交）| blockers: 无 | next_responsible_role: review

| finding → 不变量 | 受影响路径 | 修复与永久用例 | 当前结果 | 剩余 |
|---|---|---|---|---|
| F-02 `text:` 字面量不进标签 → 控件文字＝裸标签或 `text:` | `label()`、默认分支、事件按钮标签 | `label()` 兜底 `text:`；默认分支对所有标签显示 `text:`；装载步的按钮标签也读 `text:`；单测 `text_literal_is_the_label_of_buttons_and_plain_elements` | 真窗证据 `buttons[0].label="Show Dialog"`；tabs 截图见 `Account`/`Password` | — |
| F-03 下拉看不见嵌套选项 → 可见控件与脚本 target 数同一组选项 | `native_select`、`select_control` | 两处都递归收集 `select-item`；单测 `select_lists_nested_options_and_keeps_its_index_when_empty` | 下拉 `options=["A","B"]` 且启用 | — |
| F-04 未挂载内容让文本错位 → 跳过的子树消费自己的文本叶 | overlay 关闭内容、tabs 未激活面板 | 两处调用 `skip_text_leaves`；单测 `skipped_subtrees_keep_the_following_texts_aligned` | 尾部文本对齐，切换面板后仍对齐 | — |
| F-05 派发元素丢子节点 → 派发按钮后跟其子节点 | 任意标签 onclick 分支 | 按钮＋子节点成行；单测 `dispatching_element_keeps_its_children` | 子节点文本保留 | — |
| F-06/F-07 触发器 | overlay | 触发器自身 onclick 也识别；只有 `open:` 绑定模型时才按原样渲染，否则宿主开合（规范已写明处理器不运行） | 代码路径统一 | 未绑定且带 authored 处理器的触发器仍是具名限制 |
| F-08 零选项 select | `select_control` | 仍登记无动作控件；并入 select 单测 | 后续序号不变 | — |
| F-09 togglegroup | `togglegroup` | 读 `value:`；单选再按保持按下；单测 `togglegroup_honours_its_initial_value_and_single_mode_stays_pressed` | — | — |
| F-10 死代码 | overlay、breadcrumb | 删除重复收集与空操作 | — | overlay 分支里的 popover/drawer/dropdown-menu 标签保留（非字面面板时才到达） |
| F-11 单选项无文字 | radiogroup | 文字在同级 `label (text:)`，随 F-02 显示 | — | — |
| F-01 P6 未实现 | toast/sonner | **不在本计划修**：处理器体是外部 `toast()`，AV 车道不编译，宿主侧无法产出提示。T-13 保持未勾选，改为具名移交给 AutoLang 刀（并入 T-00 台账 B 类） | — | 等 AutoLang |

检查（修复提交上）：`widgets::tests` 22/22（0.12 s，新增 5 例各 <0.1 s）；`ace_node_desktop` 11 通过、1 ignored（0.58 s）；`plan106_window_render` 3/3（9.42 s）；`plan113_026_sqlite_bridge` 1/1；`plan110_av_lane` 4/4；`plan114_file_session` 3/3；`plan114_widget_packages` 58 通过、3 失败（与基面相同的 3 例，53.27 s）；`plan104_window_render` 4 通过、1 失败（007 自身装载失败）。复审报告里 plan114 的 17 例失败在准备齐两个 provider 后未再出现，实测只有那 3 例基面红。规范段已按复审 E 项整段重写。

**T-07 阶段复审第二轮（review_scope: phase；2026-11-27）**

stage: review | review_scope: phase | reviewer_identity: 独立上下文子代理（新上下文；未做像素核对）| plan_id: PLAN-131 | plan_revision: r3 | outcome: needs_fix | reviewed_commit: b8afec79 | base_commit: 9c6e5484 | dependency_revisions: auto-lang 4844f0fca | acceptance_results: 首轮 F-02/03/05/06/07/08/09/11 关闭，F-04 代码已关但用例不具判别力，F-10 部分关闭，F-01 改判为外部依赖 | findings: F-131-R2-01～07 | evidence: `plan-artifacts/plan-131/review/NOTES-R2.md`、`review/R2/` | next: work

| ID | 级别 | 问题 |
|---|---|---|
| F-131-R2-01 | major（回退） | 派发元素先经 `label()` 再经 `items()`，同一批文本叶被消费两次（combobox 的 `command-item`） |
| F-131-R2-02 | minor | 新用例传空 texts，游标对齐无从判别（F-04 的用例不加修复也能过） |
| F-131-R2-03 | minor | alertdialog 打开后关不上：`.show = false` 与 `toast()` 在同一个被丢弃的外部处理器里；规范漏写后果 |
| F-131-R2-04 | minor | 单选 togglegroup 已按下项无动作，被画成禁用 |
| F-131-R2-05 | minor | `skip_text_leaves` 不进 `button`、对 `For` 只走一次（既有函数） |
| F-131-R2-06 | minor | 下拉只读第一个直接子 `select-content`，脚本 target 按整棵子树计数 |
| F-131-R2-07 | minor | `label()` 的 `text:` 兜底只认字面量；单选项无文字 |

对 F-01 的独立判断：同意归为外部依赖——语言核心把含非宿主裸调用的处理器体标为 `body_foreign` 并从处理器表丢弃（`age_component.rs:199–235`），宿主没有不发明语义就能弹提示的路径；阶段判定不依赖它。实测 plan114 为 58 通过 3 失败（与作者一致，首轮的 17 例未再现）。

**两轮未过后的诊断（work，2026-11-27）**

- **根因不变量**：渲染器的文本游标是按视图顺序共享的——每个文本叶在一次渲染里必须恰好被消费一次：只渲染标签不渲染子节点的分支用 `label()` 消费；渲染子节点的分支用 `items()`；跳过的子树用 `skip_text_leaves`。两轮的 major 都出在违反它：首轮漏消费（F-04），修复时又让一个分支两头消费（R2-01）。
- **此前检查为何没抓到**：单测全部传空 texts，叶子取不到 token 就回落到自身字面量，错位看不出来；真窗收据只读 `widget_state`，不读文本序列。
- **调整**：对齐类用例改为传入 token 序列并断言显示的 token 顺序；新增 `label_peek`（只看不消费）给“按钮＋子节点”分支；以后凡新增分支，先判定它属于上面三类中的哪一类。

| finding → 不变量 | 修复与永久用例 | 当前结果 |
|---|---|---|
| R2-01 → 每叶恰消费一次 | 派发分支改用 `label_peek`，子节点经 `items()`；`dispatching_element_keeps_its_children` 传 `["t0","t1"]` 并断言子文本与尾文本顺序 | combobox 打开后文本序列无重复无错位（`p6/cb-r2.json`） |
| R2-02 → 用例须能判别对齐 | `skipped_subtrees_keep_the_following_texts_aligned` 传 5 个 token，断言 `["t1","t2","t4"]`，切面板后 `["t1","t3","t4"]` | 不加 `skip_text_leaves` 时结果为 `["t0","t1","t2"]`，具判别力 |
| R2-03 | 规范补写“打开后关不上”及关闭条件（语言侧把 `toast` 收为宿主操作） | 已写 |
| R2-04 | 已按下的单项保留“按下”动作；用例断言动作与状态不变 | 不再显示为禁用 |
| R2-05 | 属既有 `skip_text_leaves` 的边界；规范写明未挂载内容里的 `for` 循环是例外 | 具名 |
| R2-06 → 两处同一口径 | `select_control` 只数第一个 `select-content` 子树，与下拉一致 | 已改 |
| R2-07 | 单选项文字在同级 `label (for:)`，由默认分支画出；若再取一次会重复显示，故保持不带文字并在规范写明 | 具名 |

检查（auto-ui `5e143b13`）：`widgets::tests` 22/22（0.10 s）；`ace_node_desktop` 11 通过、1 ignored（1.07 s）；`plan106_window_render` 首次 2/3（`close_then_late…` 失败，套件耗时 32.44 s，机器争用），随后连续两次 3/3（10.54 s、11.55 s），判为偶发；plan114 未在本提交重跑（上一次在 `b8afec79` 上为 58 通过 3 基面红）。

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 12 | from: review | to: work | status: executing | outcome: needs_fix → 已修复 | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: 5e143b13 | next: review（第三轮）

**T-07 阶段复审第三轮（review_scope: phase；2026-11-27）**

stage: review | review_scope: phase | reviewer_identity: 独立上下文子代理（新上下文；在仓库外的归档副本上做了变异探针；未做像素核对）| plan_id: PLAN-131 | plan_revision: r3 | outcome: needs_fix | reviewed_commit: 5e143b13 | base_commit: 9c6e5484 | dependency_revisions: auto-lang 4844f0fca | acceptance_results: R2-01/02/03/04 关闭，R2-05/06 部分关闭，R2-07 未关闭；对齐用例经变异验证具判别力；F-01 已在规范登记，不作阻塞 | findings: F-131-R3-01～06 | evidence: `plan-artifacts/plan-131/review/NOTES-R3.md`、`review/R3/` | next: work

| ID | 级别 | 问题 |
|---|---|---|
| F-131-R3-01 | major | radiogroup 页的 `label (text:)` 在组内，`radiogroup()` 只返回空文字的单选项，选项文字从未渲染；规范与注释写的是相反的事实 |
| F-131-R3-02 | major（回退） | datatable 页的 `button (onclick: …) { text … }` 标签为空且不消费文本叶；因本计划放宽了控件视图判定，该页后续文字整体提前三叶 |
| F-131-R3-03 | minor | 派发元素的第一个叶显示两次；`label_peek` 漏掉 `text (text:)` |
| F-131-R3-04 | minor | 未挂载内容里带文本叶的按钮仍让后续文本错位（`skip_text_leaves` 原先不下探 `button`） |
| F-131-R3-05 | minor | 下拉丢掉没有字面 `text:` 的项，脚本 target 仍计入 |
| F-131-R3-06 | minor | 绑定到字段的 `text:` 显示空白 |

检查（复审实测）：`widgets::tests` 22 通过；`ace_node_desktop` 11 通过 1 ignored；`plan106` 连跑两次均 3/3；`plan104` 4 通过 1 失败（007）；`plan114` 58 通过 3 失败（同前三轮的 3 例）。

**第三轮修复（work，auto-ui `a4f4916e`）**

| finding → 不变量 | 修复与永久用例 | 当前结果 |
|---|---|---|
| R3-01 → 组内每个元素要么渲染要么消费 | `radiogroup` 先按原源顺序登记控件，再按页面结构渲染：`radioitem` 换成单选控件，含选项的容器按行/列摆，其余照常；单测 `radiogroup_renders_the_option_labels_nested_beside_each_item` | 两个选项、两个文字各一次、默认项唯一选中 |
| R3-02/R3-03 → 每叶恰消费一次且只显示一次 | 普通 `button` 与派发元素统一为“子节点即按钮内容”的 `button_with_children`：标签只取裸标签或 `text:` 字面量，子节点经 `items()` 进 `content`；事件按钮标签取子树第一个字面文字；单测 `nested_button_text_is_content_and_stays_aligned_when_skipped`、`dispatching_element_keeps_its_children` | datatable 页事件按钮标签为 `Status/Email/Amount`，文本序列顺序正确（`r3/datatable.json`） |
| R3-04 | `skip_text_leaves` 对 `button` 同样下探（与新按钮臂一致） | 并入上面的单测 |
| R3-05 | `select_control` 只数带字面 `text:` 的项，与下拉一致 | — |
| R3-06 | 绑定字段的 `text:` 仍为空白：属表达式显示，规范写明 | 具名 |

检查（`a4f4916e`）：`widgets::tests` 24/24（0.13 s）；`ace_node_desktop` 11 通过 1 ignored；`plan106_window_render` 3/3（9.32 s）；`plan114_widget_packages` 58 通过 3 失败（同前）；`plan104_window_render` 4 通过 1 失败（007）；`plan110_av_lane`、`plan114_file_session`、`plan113` 在上一提交均通过，本提交未重跑。

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 13 | from: review | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: a4f4916e | next: user（是否授权第四轮阶段复审）

**游标断言（用户授权后加，work，auto-ui `ddaa3ec7`，2026-11-27）**

- **不变量**：渲染器按视图顺序共享一个文本游标，每个文本叶在一次渲染里恰好消费一次（渲染 / 作为标签读取 / 随子树跳过），条件求值失败时两个分支都消费。
- **落地**：① `widgets::text_cursor_leftover` 在渲染后返回 `(提供的文本数, 剩余数)`；② 会话证据新增 `text_cursor: {provided, leftover}`；③ 单测 `every_provided_text_is_consumed_once_on_the_example_sources` 对仓库内 12 个不含 `for` 的示例源断言剩余为 0；④ 为此修掉三处违例——`label()` 现在消费整棵子树的文本叶、视图条件求值失败时消费两个分支、折叠部件所在容器里不属于触发器/内容的子项照常渲染（新增单测 `collapsible_keeps_the_group_label_around_its_parts`）。
- **实测**：画廊 70 页里走控件视图的 59 页 `text_cursor.leftover` 全为 0、`errors` 全空（`plan-artifacts/plan-131/cursor/summary3.txt`，SHA256 `c373cd82df5ebe135ac6bc07730992625ede600bdfd3d2a1656f014d7c535fda`）；其余 11 页没有控件树（图表/表格类走文本回退）或本就装载失败（code-editor、filetree、flow-diagram、index、menubar、treeview）。
- **检查**：`widgets::tests` 26/26（0.63 s）；`ace_node_desktop` 11 通过 1 ignored；`plan106_window_render` 3/3；`plan110_av_lane` 4/4；`plan114_file_session` 3/3；`plan113_026_sqlite_bridge` 1/1；`plan114_widget_packages` 58 通过 3 失败（基面同样的 3 例）；`plan104_window_render` 4 通过 1 失败（007）。一次链接器偶发错误（`rust-lld` 未定义符号）在重跑后消失。

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 14 | from: user | to: review | status: executing | outcome: pass（游标断言已加）| worktree: D:/autostack/.wt/ui-131/auto-ui | commit: ddaa3ec7 | next: review（第四轮，用户已授权）

**游标“恰好一次”检查（work，auto-ui `111031dc`，2026-11-27）**

用户指出“剩余为 0”只能发现少消费、发现不了重复消费——重复时迭代器已空，成功取到的个数看不出来。改为计数口径：

- `CountingTexts` 包住文本游标并记录 `next()` 的调用次数；证据字段改为 `text_cursor: {provided, taken, calls, leaves, ok}`，`ok` 要求 `taken == calls == leaves`（少调用＝有叶没消费，多调用＝有叶被取两次，两者都会让后面的文字错位）。
- 含 `for` 的页面叶数取决于数据，`leaves: null`，只判 `taken == provided`（已写入规范）。
- 单测 `every_provided_text_is_consumed_once_on_the_example_sources` 改为断言精确相等；`dispatching_element_keeps_its_children`、`collapsible_keeps_the_group_label_around_its_parts` 也加了同一断言——后者当场抓出我自己数错叶数（3 叶只给 2 个 token，`calls=3`），说明这条检查确实能分辨。

实测：画廊走控件视图的 59 页全部 `ok: true`（`provided == taken == calls == leaves`，`errors` 全空；`plan-artifacts/plan-131/cursor/summary4.txt`，SHA256 `74435256509eb0b063146dd68845d28d4841318dc62be41664cc6b7011e84e35`）。其余 11 页无控件树或本计划已知装载失败。

检查（`111031dc`）：`widgets::tests` 26/26（0.64 s）；`ace_node_desktop` 11 通过 1 ignored（3.15 s）；`plan106_window_render` 3/3（9.48 s）；`plan110_av_lane` 4/4；`plan114_file_session` 3/3；`plan113_026_sqlite_bridge` 1/1；`plan114_widget_packages` 58 通过 3 失败（基面同 3 例，99.49 s）；`plan104_window_render` 4 通过 1 失败（007）。

**第四轮复审未能执行**：复审代理在 `1 308` 处被账号 5 小时限额终止（限额 14:12 重置），未产出结论；其临时写入落在仓库外的副本上，工作树复检干净（`git status --short` 空）。第四轮需在限额重置后重跑。

stage: goal | plan_id: PLAN-131 | plan_revision: r3 | round: 15 | from: user | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-131/auto-ui | commit: 111031dc | next: user（限额重置后授权第四轮复审）
stage: goal | plan_id: PLAN-131 | plan_revision: r4 | round: 16 | from: work | to: work | status: executing | outcome: pass（T-16 待组测）| worktree: D:/autostack/.wt/ui-131/auto-lang | commit: 866254975 / 1f3cd597d | next: work（T-16 组测，然后 T-17）

**T-20 013 Todo（work，2026-11-27；用户指示：013 可独立继续，先按 105 原收据入口重放）**

入口（105 W107 原样）：`ace_node_desktop_window.exe --source examples/ui/013-todo/src/front/app.at --evidence <json> --instances 1 --hold-ms 9000 --min-frames 1 --script "3:click:0:0,6:click:0:0"`，`P105_MEM_BACKEND=1`。

**为什么此前不能复现（逐墙，均已实测定位，不是推测）**

| # | 首错 | 真因 | 修复 |
|---|---|---|---|
| 1 | `source.age.component-unsupported: … field st_todos is []Todo` | **不是 prep 产物的问题。** 1106 之后窗口运行器走增量事件车道，`compile_component_event_program` 的字段门只收标量，列表字段落拒绝分支（底层全局 cell 读写本身按类型通用） | auto-lang：列表字段落 `store` cell（`event_list_type`/`event_cell_type`/`list_init_stmts`）；会话侧列表字段不进可观测状态与 seed 形参 |
| 2 | `handler calls require a declared widget message…`（`create_todo(.input)`） | 1112 的 `a1ae5117` 改了 013 源：store 列表字段写成 `List<Todo>`、加 `Env.track() == "vm" \|\| … == "vue"` 双轨守卫与服务请求分支；prep 的内存后端改写只认 `[]T` 拼写，**整段静默跳过** | auto-ui prep：改写认 `List<<Elem>>`；内存后端所在分支的守卫定为 `true`（其他拼写不改写，仍由 `no local named Env` 具名拒） |
| 3 | `source.duplicate: type Todo is declared more than once` | 同一记录经两条路前置（store 依赖内联与内存后端改写），文本不同，按整块比较去不掉 | prep：`dedupe_type_blocks` 按类型名去重，同名保留已做 owned 文本改写的那块；store 依赖类型也走同一改写（`a013-one-importer` 的 `verify.field-borrow`） |
| 4 | `handler TodoFinished payload slot #0 carries type TodoCompletion` | 记录载荷绑不了，此前是**整程序拒绝**，一条 handler 让其余可执行 handler 一起消失 | 缺席而不拖垮：`absent_handlers` 记消息与原因，派发时具名拒（与场景车道“载荷不可承载 ⇒ 不铸”同一纪律） |
| 5 | `source.list-value-context: List-typed fields…`（`TodoCompletion.rows`） | 带 List 字段的记录是 aggregates 面形状，collections 面在类型位拒；场景车道同样拒 | 有列表字段或带 List 字段的记录 ⇒ Auto profile（与包面同一先例），verify 走 `verify_auto_language_age_elem_view` |
| 6 | `lower.domain: HIR domain source-closures-draft is outside the av.owned/1 profile` | 会话只调 owned 面降落 | 按 `hir_profile` 选 `lower_checked_auto_language_with_init` |
| 7 | `source.age.text-type … numeric receiver has no method clone`（`view mini` 的 `text .store.active_count`） | 事件车道文本叶一律 clone；场景车道按静态类型选 `TextDisplay` | 与场景车道同一判（int 叶走显示节点；collections/Auto profile 下 owned 文本按值返回） |
| 8 | 桥仍报第 5 条的首错 | 事件程序的叶函数覆盖命名视图（`view mini`，7 叶），桥的 `shape` 只数主视图（叶数不等）⇒ 退回场景车道并被拒 | 叶数等于投影叶数时同样复用会话文本并采纳观测叶数 |
| 9 | （顺带发现）事件车道 `cell_value_to_field` 没有 f64 分支 | T-18 的 f64 状态面漏了事件车道的 cell 读回；`zero_literal` 把 `Double` 落到 f32 零值 | 补 f64 读回与零值；用例钉住按位精确 |

**收据（组件面）**

- 真实窗口（登记入口）：退出 0、`errors=[]`、`frames=1`；`dispatch_log` 两条 `ToggleAll` 各带状态读回——第 1 次后 `st_active_count=4`、`st_preview1..3` 为三个未完成种子；第 2 次后 `st_active_count=0`、预览清空。证据 `plan-artifacts/plan-131/p8/013/src-toggleall.json`（装载级 `src-load.json`）。
- 桥集成用例（不开窗，`tests/plan131_013_todo_component_lane.rs`）：`Init` 后 `st_active_count=3`、`st_preview1="Build a TodoMVC app"`；`ToggleAll` ⇒ 0、预览清空；再 `ToggleAll` ⇒ 4、`st_preview1="Learn Auto Language"`；`st_next_id=4`；`errors` 为空。**列表 cell 被真实修改并跨事件读回**，比 105 原收据（未派发 `Init`，两次都是 0）更强。
- 永久用例：auto-lang `plan131_event_lists`（4 例：列表字段 cell 跨事件、缺席 handler、字段门负控、f64 cell 读回）；auto-ui `plan131_memory_backend_accepts_the_list_generic_spelling`、`plan131_dedupe_type_blocks_keeps_one_rewritten_block_per_name`、`plan131_package_prep_does_not_inject_natively_imported_types`、`plan131_bridge_reuses_session_texts_for_named_views`。

**具名边界（不是收据的一部分）**：① `TodoFinished`/`St_CompleteTodo` 缺席（记录载荷）；② `St_ToggleTodo`/`St_CommitEdit`/`St_ToggleAll` 的 store 级入口按既有 `body_foreign` 规则不铸（App 级 `ToggleAll` 带内联体，可派发）；③ 列表字段不是可观测状态（值域只收标量），只能经派生计数间接读回；④ 键入新增（`SetInput`/`AddTodo`）未验，沿 105 的“打字两段语义”债。

**包面（`--project src/front/app.at`）**：`source.module-duplicate-declaration: duplicate declaration Todo` 的真因是包面 prep 给消费单元**注入**一份局部 `type Todo`，而单元经 `use types: …` 原生导入同一记录（或经 store 的导入带入）——局部声明与导入符号同名。修：原生导入的名字算「已有」，不再注入（无原生导入时仍按既有规则注入，对照用例钉住）。结果：装载编译通过；最小例 `a013-two-importers` 与 `a013-one-importer` 在 `--source`、`--project` 都退出 0。**下一道墙（具名）**：打开阶段 `ace.desktop.todo-binding: host has not granted the local Todo service`——1112 之后 013 的包面带 `bind { "service:todo" -> .TodoFinished }`，依赖本地 Todo 服务；`ace_node_desktop_window` 不授予，该入口是 1112 的 ASE 原生宿主（`ase_m0_sessions_window --todo-project …`）。`P105_MEM_BACKEND` 也不作用于包面。包面收据需用户裁定走哪条路。

**配对回归与“45 项失败”归因（同配置、同机、`run_pair.sh`）**。配置：auto-ui 受影响 12 组（`AUTO_UI_ACE_NODE_E2E=1`，先做两个 provider 准备；当前树另加新增的 1 组）＋ auto-lang `ace-core`/`ace-av` conformance（`--no-fail-fast`）。基面 = auto-ui `111031dc` + auto-lang `1f3cd597d`（T-18 之前）；对照 = 当前树。

| 范围 | 基面 | 当前树（T-18＋T-20） | 判定 |
|---|---|---|---|
| auto-ui 13 组 | 7 例失败 | 7 例失败，**逐组逐例同名** | T-18、T-20 未新增失败 |
| `plan114_widget_packages` | 57 通过 4 失败 | 57 通过 4 失败 | 第 4 例 `p107_chart_child_uses_the_parent_record_list_type` 是 **T-16 引入的回归**（基面含 T-16 提交） |
| `plan105_p013_sfc`、`plan105_u03_sfc_status` | 各 1 例失败 | 同名 | 基面红，此前未入记录 |
| auto-lang `ace-core` | 1022/1022 | 1022/1022 | 一致 |
| auto-lang `ace-av` | 1663 例，22 失败 | 1669 例，18 失败（最终一遍），**全部落在基面 22 例内** | 无新增；差集全是慢测试/准备件的时间抖动 |

基面即红的 7 例 auto-ui：`p105_p013_package_lane_reports_store_gap`、`p105_u03_apps_sfc_status`、`desktop_package_button_delivers_the_authored_id_from_current_instance_state`、`desktop_package_routes_typed_node_ids_to_the_selected_instance`、`p107_chart_builder_uses_types_of_selected_bound_record_fields`、`p104_007_real_window_labels_from_state`，加上 T-16 的那一例。ace-av 的 18–22 例全属缺准备件/性能门族：内存硬门 ×3、`c_provider_1125` ×8、`py_lane_probe_1094` ×7（基面另有 `av_owned_cache_compat`、`kv_zip_1064`、`closures_*_performance` 的抖动）。

**T-16 补齐之后的最终一遍（同配置）**：auto-ui 6 例失败，全部在基面内（`plan114_widget_packages` 58 通过 3 失败）；auto-lang `ace-core` 1022/1022，`ace-av` 1669 例 18 失败、全部在基面 22 例内。中间有一遍 `ace-av` 报 441 例 `exec failed`，是 fixture 的 release 构建报 `os error 2/3`（找不到文件/路径）所致，不是用例失败，紧接着单独重跑未复现（`pair-current-lang.final2.log`）。真窗复验：menubar 退出 0、`errors=[]`、`frames=2`、`text_cursor` 3/3/3/3、`buttons` 14 个（T-16 行写的 13 是笔误，T-16 的证据文件 `p8/menubar.json` 里也是 14）；013 两次 `ToggleAll` 读回 4 → 0 不变。证据：`plan-artifacts/plan-131/p8/pair-{baseline,current}-*.log`、`summarize_pair.py`、`run_pair.sh`。

**T-16 的缺口补齐**：`p107_chart_child_uses_the_parent_record_list_type` 的后半段断言“布尔字段不能进文本插值”（`source.fstr-arg … found bool`），这正是用户在 T-16 裁定退休的契约（规范写明「AGE 面（组件/包/H0）另接受 bool」）。T-16 只补了 AV 执行面，留下两处：A2X-TS 不认 `TextDisplay of Bool`（拒绝从具名变成后端 `unsupported-expr`）；包面车道的 MIR verify 仍拒 bool 显示（`mir.text-display`）。修：A2X-TS 增 `a2x_str_display_bool`；AGE 包面的 MIR 带元素视图标记，verify 据此放行（带 `av.language-values/1` 的动态包面不加——两套能力集同挂会报 `mir.capability-unknown`，动态 AGE 包面的 bool 显示仍停在 `mir.text-display`，是具名边界）；该用例后半段改为新契约（SFC 含 bool 显示、AV 在第二个调用点显示 `true`）。

**003-converter（T-21，work，2026-11-27）**。用户选 A：只登记 `math.round(f64) -> f64` 这一条受检合同。

起点（最小例实测，事件车道）：原版 003 有四道墙，`math.round` 不是第一道——

| # | 墙 | 依据 |
|---|---|---|
| 1 | `var c double = 0.0`（不带 `d` 的字面量作 `double` 字段初值）⇒ `verify.type-mismatch: param 0 (f32) does not match eval_args[0] (f64)` | T-18 只验了带后缀字面量与种子；窗口入口对原版 003 的首错 |
| 2 | `math.round` 在组件面无绑定（`no local named math`） | 包面有 PLAN-116 `math.floor` 的先例（库源＋绑定器嫁接 `std::age_math`），组件面没有 |
| 3 | f64 除法/取余的 Atom 分支要求 `overflow` 字段（发射侧不带）⇒ `generated Atom text failed to bind` | T-18 写 11 个分支时把加减的 `require` 抄给了 div/rem |
| 4 | 原版 003 的两个输入是 `oninput: () => {…}` 入口 lambda | 规范 PLAN-104 补记（2026-11-19 用户裁定）：entry-λ `oninput` 在 AV 场景面无派发面 |

实现（auto-lang `plan-131-dev`）：

- **合同登记**：`stdlib/ace/age/math.at` 文档块写明签名 `round(x: double) double`、纯函数无副作用、中点远离零（与旧 VM `Math.round` 即 `f64::round` 逐位一致，`round(-0.25)` 为 `-0.0`）、不用 `floor(x + 0.5)` 的原因。**执行体不在该文件里写成 `fn`**：包面词法没有 `double` 类型词（实测 `unknown type double`，带红了 `p107_package_chart_math_uses_the_checked_stdlib`），所以组件面事件车道用 AST 直接铸（`age_component.rs` 的 `ROUND_FAMILY`：`round`/`round_neg`/`round_pos`/`round_abs`/`round_floor`/`round_floor_scaled`/`round_acc`，幅值上取精确 floor 再看小数部分；合成局部在受检 fn 面不可读、循环体内给外层局部赋值被拒，故全部写成值经实参传递的递归）。
- **组件面绑定**：源里出现 `math.` 时，`rename_expr_with_params` 把 `math.round(args)` 改写成对 `__age_math_round` 的调用；不用 `math.` 的程序逐字节不变。
- **未登记宿主名**：`math.bogus` ⇒ `source.import.unresolved: … is not a registered host name on the checked math catalog (registered: …)`，不再落 `no local named math`。库里的 f32 族（`math.floor`/`sin`/…）在组件面**具名拒**（`source.import.unsupported`，登记在包面）。
- **顺带修的两处 T-18 缺口**：`double` 字段的不带后缀字面量初值按字段声明类型定型（`double_field_init`，按原文重新解析、不经 f32；运算位的混合宽度仍是具名拒绝）；Atom 的 `div_f64`/`rem_f64` 分支改为不带 `overflow`（与 f32 及发射侧一致）。

验收（`av/tests/cases/plan131_math_round.rs`，4 例）：

| 类别 | 用例与判据 |
|---|---|
| 正负中点 | `plan131_math_round_rounds_midpoints_away_from_zero`：2.5→3、-2.5→-3、1.5→2、-1.5→-2、±0.5、2.4→2、-2.6→-3、`0.49999999999999994`→0、`4503599627370495.5`；另与 `f64::round` 逐位对照 ±9.5、±0.25、±1e12.5、±1e300；±0 保持符号；另一个字段不变（无副作用） |
| 精度 | `plan131_math_round_keeps_f64_precision`：`round(.c * 100) / 100` 对 0.1、2.675、1.005、98.6 与 `f64::round` 位模式相同，且不等于 f32 中转的结果 |
| 签名不匹配 | f32 实参、int 实参 ⇒ `type-mismatch`；两个实参 ⇒ `expects 1 argument(s), found 2` |
| 未登记宿主名 | `math.bogus` ⇒ `source.import.unresolved`，消息点名并给出登记名，且不含 `no local named` |

连同 T-18/T-20 的用例，`plan131_*` 共 10 例全过；包面数学库的使用者（`plan981_age_package_av`、`plan116_bool`）不受影响。

**T-21 之后的最终回归（同配置，`pair-current-{ui,lang}.t21.log`）**：auto-ui 6 例失败，全部在基面内；auto-lang `ace-core` 1022/1022；`ace-av` 1673 例（比基面多 10 例，都是新增用例）19 失败，全部落在基面 22 例内。

**原版 003 的摄氏／华氏双向编辑（T-22，零改动，`--source`，真实窗口）**。我先请用户裁定三项，未获答复时按目标原话「最后跑原版 003 的摄氏／华氏双向编辑」与「原源零改动」推进了两项解读；**用户随后裁定（2026-11-27）：「1、2 按当前限定范围追认，013 包面走 1112 的 ASE 入口」**。追认的范围与实现逐条对应如下，范围边界由永久用例钉住（`plan131_f64_literal_typing_stays_within_the_ratified_scope`、`plan131_entry_lambda_writes_the_bound_field_before_the_lambda_body`）。

实现：

- **入口 lambda 的派发面**（追认范围：003 所需的 AV 组件输入事件；绑定字段先接收类型正确的值，再执行 lambda，非法输入报错且字段与事件状态都不变。auto-lang `age_component.rs`、auto-ui `ace_node_desktop.rs`）：视图事件位上的内联 lambda 在事件车道上编成隐藏 handler（`__age_view_lambda_<序>`，序＝视图遍历序，两仓同一算法）。输入框绑定了字段时，载荷就是该字段的类型，handler 的第一条语句把载荷写进字段，再跑 lambda 体（先写值、再派发）；桥的输入车道按字段类型解析键入文本（double 按 f64，解析失败具名拒、零效果）。
- **运算位的字面量**（追认范围：仅当运算另一侧已是 f64 时，无后缀十进制浮点**字面量**按原文定型为 f64；显式 f32 字面量与已定型的 f32 值仍按原规则拒绝混宽运算，普通 Auto 入口沿用现行规则。auto-lang `resolve.rs`）：事件车道编译入口登记源里不带后缀的十进制浮点字面量（span → 按原文解析的 f64）；运算一侧是 f64 时，另一侧的这种字面量取 f64。作用域门就是这个登记表——别的入口不受影响。

收据（`plan-artifacts/plan-131/p8/003/edit-*.json`，源文件与 HEAD `2eba4f9a` 逐字节相同）：

| 脚本（`type:实例:输入序号:文本`） | 读回（`celsius` / `fahrenheit`） | 独立预期 |
|---|---|---|
| `3:type:0:0:100` | 100 / 212 | 100×9/5+32 |
| `3:type:0:1:37` | 2.78 / 37 | (37−32)×5/9=2.777… → 2.78 |
| `3:type:0:0:100,6:type:0:1:37` | 100/212 → 2.78/37 | 两向先后 |
| `3:type:0:1:37,6:type:0:0:100,9:type:0:1:459.67` | 2.78/37 → 100/212 → 237.59/459.67 | 459.67 → 237.594… → 237.59 |
| `3:type:0:0:36.6,6:type:0:1:97.88` | 36.6/97.88 → 36.6/97.88 | 往返一致 |
| `3:type:0:0:abc,6:type:0:0:-40,9:type:0:1:98.6` | `abc` 具名拒 `invalid numeric input for celsius`；−40/−40；37/98.6 | 非法输入零效果 |
| `3:type:0:1:32,6:type:0:0:0` | 0/32 → 0/32 | 边界值 |

全部退出 0；除非法输入那一例（具名拒绝计入 `errors`）外 `errors=[]`。**非法输入零效果**（`003/invalid-*.json`）：`abc`、`xyz`、`1e400`、`nan` 各报 `invalid numeric input for …`，不派发，字段保持原值（如 `100 → abc 被拒 → 36.6`：只派发两次，终态 36.6/97.88）。永久用例 `plan131_entry_lambda_inputs_dispatch_and_take_f64_literals_on_operators`（源形取自 003）通过；`plan131_*` 共 11 例。

**T-22 之后的最终回归（同配置，`pair-current-{ui,lang}.t22.log`）**：auto-ui 6 例失败，全部在基面内；auto-lang `ace-core` 1022/1022；`ace-av` 1674 例（比基面多 11 例，都是新增用例）18 失败，全部落在基面 22 例内。

**裁定（用户，2026-11-27）**：1、2 两项按上述限定范围**追认**；013 包面收据走 1112 的 ASE 入口（见下面的 ASE 复跑）。规范已沉淀：auto-lang `docs/specs/ace-migration/m2-autoui.md` 的「PLAN-131 T-21/T-22 补记」（提交 `86330a58c`），2026-11-19 的 entry-λ 口径注明场景面仍无派发面、事件车道由 T-22 放开。

**013 包面：按 1112 的 ASE 入口复跑（131 候选版本）**。用户裁定：`ace_node_desktop_window` 不增接 Todo 服务，组件面收据（两次 `ToggleAll`）保留，包面收据取自 ASE 入口。在 `D:/autostack/.wt/ui-131/auto-ui`（auto-ui `1545e2ec`＋auto-lang `plan-131-dev`）上先做 `ase_m0_sessions_window --prep-only` 准备，再跑 1112 的消费侧固定组（`--test-threads=1`，证据 `plan-artifacts/plan-131/p8/013/ase/*.log`）：

| 组 | 结果 | 覆盖 |
|---|---|---|
| `ase_native_todo` | 1/1，5.85 s | 真实 Gallery 013 经 ASE 打开：种子 `st_active_count=3`；`SetInput`＋`AddTodo` ⇒ 4 且 durable 写 1 次；切到 Counter 再切回，列表含新增项；第二个 Todo 页签草稿隔离；重开恢复持久化行 |
| `ase_m0_sessions` | 9/9（含 `AUTO_UI_ASE_M0_E2E=1` 的窗口 E2E：OS resize/focus 排窗，3.17 s） | 会话级关闭、重开、路由 |
| `ase_clock_lifecycle` | 5/5 | 吊销车道取消时钟、关停释放全部会话 |

`plan114_widget_packages` 在同一候选上为 58 通过 3 失败（3 例基面红，见配对回归）。**013 两面收据齐**：组件面 `--source`＋`P105_MEM_BACKEND=1`（两次 `ToggleAll`，4 → 0）；包面 ASE 入口（装载、新增、持久化、重开、草稿隔离）。

**T-07 阶段复审（review_scope: phase；范围＝P8 的 T-20/T-21/T-22 与 T-16 补齐；2026-11-28）**

stage: review | review_scope: phase | reviewer_identity: 独立上下文子代理（新上下文，只读；只读 diff 与周边代码，未构建未运行，标 `[needs run]` 的条目由作者实跑确认）| plan_id: PLAN-131 | plan_revision: r4 | outcome: needs_fix → 已修复 | reviewed_commit: auto-lang `86330a58c`、auto-ui `1545e2ec` | dependency_revisions: 基面同配对回归 | findings: 下表 | next: work

| ID | 级别 | 问题 | 处置 |
|---|---|---|---|
| B1 | major | 两仓对入口 lambda 的编号是两套遍历：宿主的 `text`/`input`/`button`/`checkbox` 分支不下探，嵌在它们下面的 lambda 被跳过，其后的输入框都映射到前一个序号 | **已修**（auto-ui `aed7a591`）：这四个分支把子树里其余 lambda 一次计入。永久用例 `plan131_entry_lambda_numbering_matches_the_language_side` 对嵌套形状、003、010 与四个画廊页断言总数等于 auto-lang 的条数，并对 003 与嵌套形状断言逐输入框映射；关掉修复即失败（变异检查实测）。**修复过程中我自己先后引入过多计一次（输入框映射到序号 2）与方向相反的错，都是这条用例与 003 真窗复验抓出来的** |
| B2 | major | 列表 cell 不具事务性：`global_cells()` 的备份只是句柄克隆（共享缓冲），`push`/`remove` 立刻改到 cell，handler 中途 trap 后追加的行留在列表里 | **已修**（auto-lang `bbd380adf`）：派发时把每个列表 cell 换成隔离缓冲，执行放进全局事务；失败连缓冲一起回滚，成功/挂起保留。用例 `plan131_trapping_handler_leaves_list_cells_unchanged` |
| B3 | major `[needs run]` | 会话文本复用放宽后，主视图带循环体叶的页可能不再展开循环行 | **已修**：只有「多出的叶全部来自命名视图」时才复用。010（`span` ＋ `for i, f in .faqs`）真窗装载 `errors=[]`，四组问答行都在文本里（`p8/t07-010.json`） |
| B4 | major `[needs run]` | `store_imported` 是包内所有纯 store 单元导入名的并集，可能让某个消费单元得不到注入 | **未改，判定不成立**：store 内联会把 store 的导入带进消费单元；最小例 `a013-two-importers`（消费单元自己不导入该记录）在 `--project` 下装载退出 0，`plan114_widget_packages` 58/3 与基面相同 |
| S1 | 超出意图 | `payload_type` 全局收 `double`/`f64`，一般 handler 也能绑 f64 载荷 | **已收回**：f64 载荷只对入口 lambda 的隐藏 handler 开放（`field_payload_type`）。用例 `plan131_f64_payloads_stay_closed_for_declared_handlers` |
| S2 | 超出意图 | 装载期对 F64/F32 字段的接受、按字段类型解析也作用于带名消息的输入 | **已收回**：两项都只对入口 lambda 输入生效；带名消息的输入保持原规则 |
| S3 | 超出意图 | 文本叶函数的发射对所有 profile 改变 | **保留**：只把此前的 verify 失败变成成功（int 叶走显示节点），与场景车道同一判 |
| S4 | 超出意图 | 嫁接由 `src.contains("math.")` 触发，注释/字符串里出现也会嫁接 | **已收窄**：只在真的调用了登记名时嫁接 |
| M1 | minor | 续跑前读状态出错时我把挂起态放了回去，会每次 poll 重试 | **已还原**为原语义（读错即弃） |
| M2 | minor | 绑定 `float`/`bool` 字段的入口 lambda：宿主发 `Str`，派发时被拒 | **已修**：按字段类型解析（f32 / `true`/`false`/`1`/`0`） |
| M3 | minor | 带负号的字面量、负的不带后缀初值 | **追查出真问题并已修**：`.c * -9.0` 曾算成 **+9.0**、`.c + (-1.5)` 算成 **2.5**（折叠后 span 落在内层字面量，按原文重解析丢了负号）；`var c double = -1.5` 仍过不了。现在幅值取原文、符号取折叠后的位模式。用例 `plan131_negated_unsuffixed_literal_keeps_its_sign`，并钉住 `2.0 * 9.0` 是已定型的 f32 值、仍拒绝 |
| M4 | minor | 诊断文案（span 0,0、长串空格）、过时注释 | **已整理** |
| M5 | minor | `dedupe_type_blocks` 对所有源生效、同名的两条不同记录被静默合一条；`MEM_BACKEND_TRACK_GUARD` 会替换字符串/注释里的同文；`imported_type_names` 只认单行 `use`；`math.round(x: 1.0)` 的具名实参原样透传 | **未改，具名**：前三项只在各自开关/路径下生效，013 之外的受影响组与基面逐例相同；后一项是错误输入、落到函数实参不匹配的拒绝。留给 T-08 前的终审 |
| M6 | minor | 对 double 字段取负 `-.c` 报内部错误（`neg_f64 is not a case of enum UnaryOp`） | **未改**：T-18 的既有缺口（Atom 的 `UnaryOp` 枚举没有 `neg_f64`），不在本次追认范围内；记入 §10 |

复审确认正确的部分：`ROUND_FAMILY` 与 `f64::round` 逐位一致（±0、NaN、±inf、次正规数、≥2^52、负中点），递归 floor 精确且有界；字面量定型不会命中 int 字面量、带后缀字面量、指数形式或 f32 值；登记表不会跨编译/线程泄漏；缺席 handler 的各处处理；绑定字段的 lambda 先写后跑；非嵌套形状下两仓编号一致。

检查（修复提交上，`pair-current-{ui,lang}.t07.log`）：auto-ui 13 组与基面逐例相同（6 例基面红）；`ace-core` 1022/1022；`ace-av` 1679 例 18 失败，全部在基面 22 例内。`plan131_*` 共 17 例全过（auto-lang 13、auto-ui 4＋编号用例）。真窗：003 双向编辑三组脚本读回不变（`100/212 → 2.78/37`、`36.6/97.88` 往返、`459.67/237.59`，`abc` 具名拒且零效果），010 循环行显示正常。

**对齐两仓 master（用户裁定「先对齐」，2026-11-28）**

前提复核：本轮早期记的「auto-ui master 没适配 `DispatchState::Sliced`」已不成立——auto-ui master `882df947`（PLAN-1134 落主）已含该适配。落后的是两条计划分支：auto-lang `plan-131-dev` 落后 master 73 个提交，auto-ui 计划分支落后 48 个。做法是把各自的 master 合进计划分支：

| 仓 | 合并提交 | 冲突与解法 |
|---|---|---|
| auto-lang | `afbc7a761`（master `bc7568b86` → `plan-131-dev`） | 1 处：`component_event_sessions.rs::entry`——master 给执行调用加了 `slice_steps` 参数与 `Sliced` 结果分支，本计划在同一处加了列表 cell 事务。保留事务包装，补上 `slice_steps` 实参，并把 `Sliced`（分片让出、帧保留）与成功/挂起同样当作「事务提交、保留副本」 |
| auto-ui | `9ce72d77`（master `882df947` → `codex/plan-131-w1-missing-rows`） | 2 处。① `ace_source_prep.rs`：master 已独立加了同类的 `imported_names`（025 的 `SegRow`/`DiskInfo`）——以 master 的辅助函数为准，本计划只保留它没覆盖的那一半（store 单元的导入随内联进入消费单元）；`imported_type_names` 删除。② `ace-package-widgets.md`：两边各在文件尾追加了一节，两节都留 |
| auto-lang `plan-131-spec`（T-06 的 §14/985 沉淀） | 干净合并 master | 无 |

合后：两仓一起构建通过；`plan131_*` 与邻近组（`plan1134`/`plan108`/`plan116`/`plan1146`/`plan981_age`）110/110；013 `--source` 两次 `ToggleAll` 4 → 0、两个最小例两入口退出 0、003 双向编辑 `100/212 → 2.78/37` 均不变（`p8/align/`）。

**配对回归（基面＝两仓 master；`run_pair.sh current` vs `basemaster`；`summarize_by_binary.py` 按测试二进制归因）**

| 范围 | 两仓 master | 对齐后的计划分支 |
|---|---|---|
| auto-ui 16 组 | 9 例失败 | **8 例失败，没有任何 master 之外的失败**；少的一例是 `ase_native_todo`（master 装不了，见下） |
| auto-lang `ace-core` | 1030/1030 | 1031/1031 |
| auto-lang `ace-av` | 1673 例，18 失败 | 1689 例（多 16 例新增用例），**同样的 18 例** |

master 即红、对齐后仍红的 8 例（与本计划无关，按来源分）：

- PLAN-1134 归档记录里登记为未关闭的 3 例：`plan114_widget_packages` 的 `desktop_package_button_delivers_the_authored_id_from_current_instance_state`、`desktop_package_routes_typed_node_ids_to_the_selected_instance`、`p107_chart_builder_uses_types_of_selected_bound_record_fields`。
- **不在 PLAN-1134 清单里的 2 例**：`plan110_av_lane` 的 `a_stateful_child_forward_is_replayed_on_the_root_and_publishes_once`（`condition not reached: note is You`）、`a_stream_event_arriving_during_an_in_flight_transition_is_queued_not_dropped`（`the second event waits for the worker`）。两例在两仓 master 与对齐后的分支上都稳定红（单独连跑 3 次），而对齐前本计划分支上是 4/4——是随 master（PLAN-1134 的 owner 线程/在途发布改动）带进来的。
- 本计划早已登记的基面红 3 例：`p105_p013_package_lane_reports_store_gap`、`p105_u03_apps_sfc_status`、`p104_007_real_window_labels_from_state`。

过程说明：第一遍配对的日志被先前被我停掉的那次运行遗留的子进程交错写入，汇总错位，已作废重跑（作废日志在 `p8/garbled/`）；重跑时 `ase_native_todo` 在整轮里失败过一次（等待上限 10 s），单独运行、带 E2E 开关、接在各组窗口用例之后以及再次整轮运行都通过，判为负载抖动。回归脚本也改了两处：基线阶段只弹出自己压入的 stash（工作树干净时 `stash pop` 会动到仓库里别人已有的 stash——这次没有发生，发现时工作树与 stash 列表都完好）；加了按二进制归因的汇总。

**ASE 入口在 master 上的现状**：`ase_native_todo` 在两仓 master 上装载即失败——`load refused for todo: source.module-duplicate-declaration: duplicate declaration Todo`，正是本计划 T-20 修掉的那个包面重复声明。合入本计划后该用例通过（1/1）。也就是说 1112 留下的 ASE Todo 验收自 PLAN-1134/1146 的 prep 改动之后在 master 上已经跑不起来，本计划的分支是当前唯一能跑通它的版本。

stage: goal | plan_id: PLAN-131 | plan_revision: r4 | round: 20 | from: work | to: user | status: executing | outcome: pass（两仓 master 已对齐；对齐后的分支无新增失败）| worktree: D:/autostack/.wt/ui-131 | commit: auto-lang `plan-131-dev`＝`afbc7a761`、`plan-131-spec` 已合 master；auto-ui `codex/plan-131-w1-missing-rows`＝`9ce72d77` | next: user（T-08 落主前确认，见下）

三条分支都已与各自 master 齐平（只领先、不落后），未推送、未落主干：auto-lang `plan-131-dev` 领先 8 个提交、`plan-131-spec` 领先 2 个；auto-ui 计划分支领先 19 个。计划文档留在主检出，未提交（主检出另有他人未提交的文档改动）。已按计划流程提交到两仓的**计划分支**（未落主干；用户回复「继续」后提交，T-22 仍未获明确追认，提交说明里已标明）：auto-lang `plan-131-dev`、auto-ui `codex/plan-131-w1-missing-rows`。回退 T-22 需要三处：`f97b4916c` 整个提交；`age_component.rs` 的 `view_lambda_entries` 及其编译段与 `with_f64_literal_texts`；auto-ui `ace_node_desktop.rs` 的 lambda 输入臂、lambda 计数与键入解析。计划文档留在主检出，未提交（主检出另有他人未提交的文档改动）。

**修红点（用户裁定「请在本计划把能修复的红点修复」，2026-11-28）**

对齐后仍红的 9 例（`p107_chart_builder` 不计，它在两仓 master 上同样红）逐一处理，结果：**8 例转绿、1 例判为需裁定、0 例改小或跳过**。

| 用例 | 归因 | 处置 |
|---|---|---|
| `p104_007_real_window_labels_from_state` | 产品缺口：包面 prep 不折叠**带参数的本地样式**（`style stat_value = section_title(size: "text-sm")` 与别名 `style hint_sm = caption_text`），帧读不到标签 | 修 `ace_source_prep.rs`：按参数表右括号之后的第一个 `=` 切分声明，具名实参优先、位置实参补未绑定项、其余取默认值；扫描时跳过纯注释行。顺带把内存后端改写收窄到真正导入 `create_todo` 的源（此前 015/022 的 store 也被改写） |
| `p105_p013_package_lane_reports_store_gap` | 过时钉点：S1 早已落地，013 整包（app＋store＋todo_list＋types，入口 `app::app`）已能生成 | 翻转为结构断言（渲染函数、三个 handler、子组件引用），另加一例「缺 store 单元按名拒绝」 |
| `p105_u03_apps_sfc_status` | 对齐 master 后 016/015 的首个阻断前移（返回类型注解、`unknown type`） | 只扩宽钉点的可接受首错 |
| `plan110` ×2：`a_stateful_child_forward…` | **产品回归**：PLAN-1134 的属主路径在 `update_session` 成功后、尾步成功后都没有收集子→根转发，根上收不到 | 修 `ace_package_bridge/live.rs`：两处成功分支后补 `collect_root_forwards` |
| `plan110` ×2：`a_stream_event_arriving_during_an_in_flight_transition…` | 过时钉点：与 PLAN-1134 合同（两条都到后端，先 x 后 y）不一致 | 改写为 PLAN-1134 合同 |
| `plan114` `desktop_package_button_delivers…` | 过时路径：原用 `bridge.buttons()`＋`push_session_event`，自 PLAN-107 r2 起对受检包面不生效 | 改走 `install_script` 点击。追查中还发现用例读的是 `evidence()["sessions"][0]`——主机会话表跨用例累积，整组串行时那是前面用例的会话；改为按本用例的 `bridge.session` 取 |
| `plan114` `desktop_package_routes_typed_node_ids…` | 产品缺口：受检帧的文本表只收 `Text(..)` 项，`text (text: f"…") {}`（属性形式）是 `Element { tag: "text", label }`，读出空表 | 修 `ace_package_bridge.rs::read_snapshot`：`text` 元素的标签按文本叶收集 |
| `plan114` `p107_chart_builder_uses_types_of_selected_bound_record_fields` | **语言缺口，未修** | 见下 |

`p107_chart_builder` 的归因（临时探针，已删除）：`var selected List = []` 之后 `selected.push(row[field])`——元素类型是 `Dyn` 的列表收入一个 `f32` 字段值时**按原值入槽**，语言只给文本和 json 值开了物化通道；随后插值 `${.coordinates[0]}` 对它做 `DynTake`、要取的类型是 `Str`，运行时报 `dyn-take operand holds f32 (admission violation)`。把字段名换成字面量同样失败，所以与「按变量名取字段」的元素类型推断无关。试过最窄的修法（操作数具体类型恰好等于要取的类型时物化）——不成立，因为要取的是 `Str`。要转绿需要两处语言语义裁定：① 数值进 `Dyn` 列表的物化通道；② `Dyn` 数值的插值显示——现行规则是「非文本 `Dyn` 值在插值处 fail-closed」，是有意拒绝的。试验改动已撤回，auto-lang 无改动。

**检查**（`run_pair.sh current`，基面＝两仓 master；日志 `p8/pair-current-ui.redfix.log`）：auto-ui 16 组，**1 例失败**（`p107_chart_builder`，master 亦红）；只在 master 侧红的 8 例全部转绿；本侧没有 master 之外的失败。`plan114_widget_packages` 61 例 60 过。auto-lang 本轮无改动，沿用第 20 轮的 `ace-core` 1031/1031、`ace-av` 同样 18 例基面红。

提交：auto-ui `codex/plan-131-w1-missing-rows`＝`45d884d6`（领先 master 20 个）；auto-lang `plan-131-dev` 仍为 `afbc7a761`。auto-lang master 其后只多 1 条文档提交（`7a6aab5a4`），无代码，基面仍有效。未落主干、未推送。

stage: goal | plan_id: PLAN-131 | plan_revision: r4 | round: 21 | from: work | to: user | status: executing | outcome: pass（可修的红点已修：8 绿；1 例为语言语义缺口，需裁定）| worktree: D:/autostack/.wt/ui-131 | commit: auto-lang `plan-131-dev`＝`afbc7a761`；auto-ui `codex/plan-131-w1-missing-rows`＝`45d884d6` | next: user（① `p107_chart_builder` 是否在本计划内立语言裁定项；② T-08 落主前确认）

**T-08 合并与归档（用户裁定「另开计划；快进合并」，2026-11-28）**

`p107_chart_builder` 的语言语义缺口不并入本计划，另立 **auto-lang PLAN-1149**（`auto-lang/docs/plans/1149-age-dyn-list-values-and-interpolation.md`，起草 r1，待裁定）备材料、立裁定项。号码取 auto-lang 自己的登记序列。

| 检查点 | 证据 |
|---|---|
| `prepared` | 复审基线 r4；冻结的规范增量＝auto-lang `docs/specs/ace-migration/m2-autoui.md`（＋17 行）、`docs/plans/985-ace-m2-certification.md`（025 行更正）；auto-ui `docs/specs/runtime/ace-package-widgets.md` 随计划分支 |
| `landed` | auto-lang：`plan-131-dev` 先线性化再变基到 master `052c4bced`（两次变基，master 新进的都只是文档提交）。线性重放时丢了合并提交里对 master `Sliced` 结果的处理，补为适配提交 `30886b7cc`；补后 `experimental/`、`stdlib/` 与已验证的 `afbc7a761` 逐字节相同（差异 0 行），`git range-diff` 其余 6 个提交逐一 `=`。master `052c4bced` → `91c89c829`，`--ff-only`，合并提交 0 个。auto-ui：master `882df947` → `45d884d6`，`--ff-only`。**auto-ui 的这段历史里有 1 个合并提交**（`9ce72d77`，第 20 轮对齐时 master → 计划分支）：auto-lang 在落主前做了线性化，auto-ui 没有，快进后它进了主干；主干不改写，如实记录 |
| `canonical_verified` | `git show --stat 91c89c829`＝上述两份规范文件；`stdlib/ace/age/math.at`、`av/tests/cases/plan131_math_round.rs`、auto-ui `tests/plan131_013_todo_component_lane.rs` 均在 master 树上 |
| 落主后冒烟 | 主检出（auto-ui master 对 auto-lang master）：provider 需先在主检出自带构建一次（`ace_node_desktop_window.exe --prep-only`，不带 `ACE_NODE_DESKTOP_PREPARED_RUSTC`，退出 0），否则 `require_prepared` 报「prepared Rust provider missing or stale」。随后 `plan131_013_todo_component_lane` 1/1、`ase_native_todo` 1/1、`plan105_p013_sfc` 5/5、`plan110_av_lane` 4/4，共 11/11。未重跑整套；整套证据见第 20、21 轮 |
| `archived` | `docs/plans/131-w1-av-missing-row-receipts.md` → `docs/plans/archived/`（`git mv`），`status: archived` |

**遗留给 auto-lang PLAN-1149**：`plan114_widget_packages::p107_chart_builder_uses_types_of_selected_bound_record_fields`——具体数值进入元素类型为 `Dyn` 的列表时不物化，`Dyn` 数值在插值处按设计拒绝；master 上仍红（归档时唯一的已知红）。

**观察（未处理）**：auto-lang 的 `docs/plans/985-ace-m2-certification.md`、`docs/plans/KNOWN-DEBT-AND-RISKS.md` 仍按归档前的路径指向本计划；规范 `m2-autoui.md:738` 已指向归档路径。主检出里他人未提交的 132 草案以相对路径链接本计划，归档后需由其作者改为 `archived/`。`docs/plans/README.md` 与 `.next-id` 的未提交改动属 132 的作者，本次没有提交它们。

stage: merge | plan_id: PLAN-131 | plan_revision: r4 | PLAN-131:r4 | outcome: pass | delivery_commit: auto-ui `45d884d6`、auto-lang `91c89c829` | canonical: auto-lang `docs/specs/ace-migration/m2-autoui.md`、auto-ui `docs/specs/runtime/ace-package-widgets.md` | archive: `docs/plans/archived/131-w1-av-missing-row-receipts.md` | cleaned: 见下

**清理（2026-11-28）**：移除前 5 个工作树逐一重跑 `wt-guard.ps1` 均 clean，工作树均洁净、提交均已在各自 master 上。已移除 `D:/autostack/.wt/ui-131/{auto-ui,auto-lang,auto-lang-spec,auto-down,auto-web}` 与空的组目录；已删分支 `codex/plan-131-w1-missing-rows`（`45d884d6`）、`plan-131-dev`（`30886b7cc`）、`plan-131-spec`（`91c89c829`）。`plan-artifacts/plan-131/`（196 MB，日志、探针、回退脚本、二进制备份）按「合并即删」整范围删除，无持有项；登记表 `.retention/policy.json` 已记 `plan-131`＝`deleted-at-merge`。批回归到期检查：131 不是 10 的倍数、无具名里程碑，不触发。发布产物不在本次交付范围，未检查、未重建。
