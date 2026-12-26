---
plan_id: PLAN-293
status: completed
feature_name: default-display-text-selection
author: [codex]
created_at: 2026-12-25
updated_at: 2026-12-26
plan_revision: 1
current_step: 9
total_steps: 9
depends_on: []
affects: [auto-ui/compiler, auto-ui/runtime, auto-ui/tools]
supersedes_spec_components: [docs/specs/runtime/ace-package-widgets.md, docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: [docs/specs/ui/text-selection.md]
touched_goals: []
---

# PLAN-293 · AutoUI 普通显示文字默认可选、全选与复制

## 0. 变更摘要

承接 [ACS-20A](../design/autoui/display-text-selection-roadmap.md#default)。先修已复现的非原点命中、旧范围越界和等长换文误拷，再统一原生与 Web 显示文字的默认行为。应用无需逐处加属性。本案只负责 AutoUI，应用组合由 AutoOS 联验。r1 为立项合同，尚无实施结果。

## 1. 目标

在设置中点入字段名，按 Ctrl+A 和 Ctrl+C，将字段名原样粘到另一应用。说明、错误、标题、段落、静态表格文字和单段代码均可直接拖选。保留显式禁选、受保护字段与已有交互。浏览器、截图、Lens 服务全部缺席时仍可复制。

不在本案实施跨块连续选择、全窗口取字、冲突控件的强制取字模式、图像 OCR、采集快照外发或独立应用。后续由 [20B 和 Lens](../../../auto-os/docs/roadmaps/autoos-capability-system.md#acs-lens) 接续。

## 2. 架构方案

声明保留属性是否存在，投影结合文字角色确定结果，窗口协调唯一活动目标，文字组件复用原有排版和命中。Web 优先使用 DOM Range。普通复制只向现有剪贴板通道交付一次。失效、拒绝或无范围时零写入。使用原有 API 的消费者不因新增默认规则丢失显式 false 或收到两次事件。

## 3. 技术栈

AutoUI schema、Rust 的 AV/ACE 视图与 A2R 生成器、Iced 和 cosmic-text、RQHost、A2Vue、Vue 3、DOM Selection/Range、Playwright。使用本仓已有依赖。测试选择规则见 [UI-018](../specs/build/ui-test-selection.md)。

## 4. 需求分析与背景调查

- **授权与归属。** 用户确认先统一 AutoUI 的文字选择，要求更新设计、路线并建立计划。主办仓 `auto-ui`，本次只创建文档和合同。执行范围为本仓相关编译、投影、渲染、宿主、样例与测试。AutoOS 更新指针并提供组合验证，AutoLang、AutoDown 与应用仓提供只读对照。确需跨仓实现时在责任仓明确变更面。
- **依据。** [AutoUI 设计](../design/autoui/display-text-selection-design.md)、[框架路线](../design/autoui/display-text-selection-roadmap.md)、[AutoLens §3](../../../auto-os/docs/design/14-autolens.md#selection)、[检查报告](../../../auto-os/docs/reports/autolens-selection-audit.md)和[组合债务](../../../auto-os/docs/plans/DEBTS.md#acs-text-selection)。[原 PLAN-481](../../../auto-lang/docs/plans/archive/481-autoui-text-selection-copy.md)与[旧规范](../../../auto-lang/docs/specs/auto-lang/ui/overview.md#L746)采用显式开启，不能照搬其缺省断言。
- **基线。** 检查报告在 AutoUI `6cc5cf6e6` 对独立组件与 Vue 金样取证。立项本机 master `a9fd21a31`，原生选择模块未变。编辑器在途工作已修改 `clipboard.rs`、包投影、快捷键和渲染。远端 master 另有编译器和受检包变更。开工核对最终基线、未合提交的所有者和实际启用的通道，防止覆盖编辑器、诊断或窗口工作。不能把旧探针写成新基线验收。
- **变更必要性。** 现有 [原生叶测试](../../crates/auto-ui-runtime/tests/ace_native_window.rs#L157)写死缺省 false。[Vue 测试](../../crates/auto-ui-compiler/src/ui_gen/vue/mod.rs#L2345)锁定两处样式。[原生控件](../../crates/auto-ui-runtime/src/ui/iced/selectable_text.rs)未实现 Ctrl+A，事件与局部坐标混用，换文只重建行表。[包控件合同](../specs/runtime/ace-package-widgets.md#L442)要求文本按序只消费一次，嵌套标签不能重复读。
- **运行范围。** 已有复现限于无窗口 Iced 测试和 Edge 中的 Vue 011 样本。Windows 独立原生窗、共享桌面、完整 Vue 应用与 A2R 生成程序均为计划回归范围，跨进程粘贴待验。跨平台按 [Spark、Windows 和 Aunix 分工](../design/autoui/m3-linux-runtime-and-delivery.md)另列实际结果。Spark X11 上验证共享原生行为，Aunix 纯 Wayland 验宿主剪贴板和焦点。平台未验不计通过，发行组合另行签收。

## 5. 详细设计

### 5.1 声明与输出

| 实际入口 | 决策与兼容约束 |
|---|---|
| [aura.at](../../crates/auto-ui-compiler/schema/aura.at)、[回退表](../../crates/auto-ui-compiler/src/aura/schema.rs)、[加载器](../../crates/auto-ui-compiler/src/aura/schema_loader.rs) | 缺省按角色，显式 true 和 false 各自保留。不能在加载时把省略补成不可区分的固定布尔值。对已支持绑定跟踪值变化。不扩展语言语法 |
| [ACE 快照](../../crates/auto-ui-runtime/src/ui/ace_native.rs)、[组件](../../crates/auto-ui-runtime/src/ui/ace_node_desktop/widgets.rs)、[受检包](../../crates/auto-ui-runtime/src/ui/ace_node_desktop/package_view.rs)、[Node 转换](../../crates/auto-ui-runtime/src/ui/node_converter.rs) | 清点 flag、字面值、写死 false 及默认构造器。区分输入声明与实际有效状态。复用 [View](../../crates/auto-ui-runtime/src/ui/view.rs) 与 [VNode](../../crates/auto-ui-runtime/src/ui/vnode_converter.rs) 传递有效选择性。禁止一刀切打开按钮内部 text |
| [A2R](../../crates/auto-ui-compiler/src/ui_gen/rust.rs) | 快速路径与通用路径覆盖字面量、绑定、循环和带样式文本。保留可点击文字的消息和动态样式。旧显式 false 不得被生成器丢弃 |
| [Vue 属性](../../crates/auto-ui-compiler/src/ui_gen/vue/shadcn_attrs.rs)、[普通模板](../../crates/auto-ui-compiler/src/ui_gen/vue/template_media.rs)、[包 SFC](../../crates/auto-ui-runtime/src/ui/ace_package_sfc.rs)、[受检 JS](../../crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js) | 独立正文在装饰性禁选父级下仍可选。局部 false 明确禁选。核实 Label、for、关联控件和嵌套文字的真实映射。绑定变更和重新挂载后不重复注册事件。全局快捷键不得提前阻断活动文字目标 |

默认覆盖 `text/label` 及其别名、普通裸文字、span、p、标题、说明、只读值、错误、静态徽标、只读单元格、对话框正文、通知和日志中的普通文字。支持单块 Rich 和等宽代码选字。以实际支持的标签和转换路径为准，T-01 记录输入到输出的覆盖表，普通显示文字走回退分支丢失选择性属于本案缺陷。图表数据选择、按钮内标题、拖放手柄等交互所有权不变。标签短按仍能激活关联输入，完成拖选不再触发点击。

### 5.2 命中、状态与键盘

原生 [投影](../../crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs)不再让 font-mono、下划线和高亮路径绕过选择。保留裁剪、对齐、段落及行高。段落命中与绘制使用同一坐标系，按下、移动、反向与滚动后只做一次对应变换。UTF-8 字节半开区间须来自当前原文，换算 Web 或阅读回调时使用 UTF-16，扩选不拆字素。连续 span 不重复复制，保留硬换行、缩进和制表符。隐藏和省略部分不得静默复制。

活动范围绑定窗口、实例、文字块、内容修订与两端。卸载、失焦、复用、改文或权限变化要清理，包括双击与拖动。等长替换、同位置同文换实例也须失效。样式重排且身份与原文未变时重算高亮。复制前复查边界和所有权。每次有效复制只提交一次，拒绝或失败不可伪报成功。排队和已落系统剪贴板区分记录，沿 [RQ 现行语义](../specs/runtime/rq-execution-input-and-host-services.md#L186)保留平台所有权。

单击普通文字或键盘定位后，Ctrl+A 限当前块，Ctrl+C 只复制高亮。支持正反拖选、双击、Shift 方向键、右键全选与复制。首个 Esc 有选区时只清选区，再按可交给弹层。无目标或无选区按原有规则传递。拒绝读取密码、策略禁取内容和 IME 未提交串，安全限制优先于显式 true。编辑器、终端与快查修饰键优先权不变。

### 规范增量

| ID | 目标路径 | 现状 → 交付后应写回 | 对应验收 |
|---|---|---|---|
| SD-01 | `docs/specs/ui/text-selection.md`（新增） | 各路径零散约定 → 统一普通文字角色、默认/显式值、命中与失效、全选范围、复制结果、权限和平台边界 | AC-01、02、03、04、05 |
| SD-02 | `docs/specs/runtime/ace-package-widgets.md` | 已约定文本单次消费 → 保持游标与按钮语义，补组件及包内标签、普通文字选择与焦点例外 | AC-01、03、04 |
| SD-03 | `docs/specs/runtime/native-codegen-semantics.md` | 未规定文字选择属性的输出 → 明确 A2R 快速与普通分支保留角色、显式禁选和消息 | AC-01、04、05 |

独立记录设计、路线与 AutoOS 交接。复审核定后按实测更新支持范围，归档时迁移现行链接。在旧规范维护入口指向新合同，不改历史验收。未改变 RQ 线协议或 AutoDown 定位协议。

## 6. 测试设计

下列均为 **待运行**。work 先在实际基线证明反例，再在候选提交保留可重复断言。review 独立重放高风险输入和真实复制。命令均从 auto-ui 实施树运行。以下是已有入口，执行前以 `--list` 对账，过滤到零条不能判通过。

```sh
cargo test --locked -p auto-ui-compiler --lib aura::
cargo tu
cargo test --locked -p auto-ui-runtime --features ace-bridge --lib -- ui::iced::selection::tests:: ui::iced::selectable_text::tests:: test_text_selectable_passthrough --test-threads=1
cargo test --locked -p auto-ui-runtime --features ace-bridge --lib -- ace_package_sfc:: empty_text_keeps_the_following_av_observation every_provided_text_is_consumed_once_on_the_example_sources checked_book_surface_delivers_the_original_selection_and_target --test-threads=1
cargo test --locked -p auto-ui-runtime --features ace-bridge --test plan112_a2vue_lane_store
cargo test --locked -p auto-ui-runtime --features ace-bridge --test plan261_desktop_input_and_file_services -- v01_ime_preedit_commit_cancel_and_focus_switch_isolation v02_shortcuts_and_clipboard_copy_paste_across_rqhost_windows --test-threads=1
cargo test --locked -p auto-ui-runtime --features ace-bridge --test ace_native_window -- p980_native_001_loads_with_props_and_states p980_native_multi_leaf_props_align_by_declaration_order --test-threads=1
```

最后一条为 Windows 测试。`cargo tu` 覆盖 ui_gen，日常 nextest 过滤不覆盖全部 Iced 模拟器。T-01 核实当前工具链与各平台实际入口。T-06 新增独立验证样例与驱动，在交接前写回确切包路径、运行命令和复现实录。Vue 用 Playwright 真实键鼠，原生按受支持的 AV/Iced 与 A2R 构建、运行，通过 AutoUI MCP 配合系统输入和外部粘贴核对。不能靠注入选区状态代替真实手势。

| 用例 | 输入与区分性检查 | 观测与边界 | 验收 |
|---|---|---|---|
| V-01 | 同一组普通 Text、Label 包 Text、显式 true、显式 false、空叶、隐藏分支、按钮文字、动态值和循环 | 对比 schema 两源、生成代码、运行时叶游标、VNode、实际命中与 DOM 结果。按钮仅激活一次，无错位。更新旧 P980 和 011 金样并保留 false 负例 | AC-01、04 |
| V-02 | 160×24，局部 (10,10) 到 (68,10)，原点和偏移 (100,80)、(100,0)、(0,80)，正反向、滚动、居中、缩放 | 仅平移时用相同局部落点。滚动、对齐、缩放后按实际字形位置换算同一对可见原文边界。各组应选中同一段非空原文且高亮紧贴字形。比较换行、下划线、截断和代码样式。不能只断言事件被消费 | AC-02 |
| V-03 | 选中 hello，复用原树换为 a、中文、other 和同文新实例，再按 Ctrl+C。另验空值、关闭、权限收回和纯重排 | 前四种撤销范围，系统哨兵内容不变、写入计数为零、无 panic。纯重排可继续复制原文 | AC-02、03 |
| V-04 | 相邻两块、富文本跨 span、代码、中文、组合音标、emoji、硬换行与制表符。Vue 011 分别置于普通和 select-none 父级 | 双击、扩选、拖选和键盘全选对照预期原文。仅本块高亮，Ctrl+C 与菜单输出一致，软折行无新增换行，显式 false 仍不可选 | AC-01、03 |
| V-05 | 输入框、密码、IME 组合、编辑器、终端、表单标签、按钮、排序表头、弹层和两窗切焦 | 普通点击与拖选互斥。首个 Esc 只清选区，空选区不拦截。Ctrl+Shift+L、终端 Ctrl+C 与 Ctrl+Shift+C 保留。失焦和保护区零写入 | AC-03、04 |
| V-06 | 在 Vue、AV 独立窗、A2R 和共享桌面选字，复制到另一真实应用。对照[设置字段](../../../auto-os/apps/auto-os-config/auto/src/front/config_editor.at#L196)，再测拒绝和代理排队 | 一次手势一次写入，另一进程实际粘贴逐字匹配。区分异步失败、排队与成功，不使用剪贴板缓存自证。记录平台、窗口、输入、结果和恢复 | AC-04、05 |
| V-07 | 同一机器、版本配置与语料下对照大量只读行、长代码段的首帧、滚动和拖选 | 记录基线与候选耗时、内存和重排范围。不得逐帧复制整树或选区全文。若可重复退化，定位并处理后复测 | AC-05 |

## 7. 验收标准

- **AC-01** · work · V-01、04。四类消费者对普通文字默认可选、显式关闭、样式和角色解析一致，无需业务逐项改写。
- **AC-02** · work · V-02、03。非原点和滚动命中正确，内容和身份变化无崩溃、错拷或串实例。
- **AC-03** · work · V-03～05。当前块全选、扩选、菜单、复制、清除与实际高亮一致。用户原文逐字匹配，无过期数据。
- **AC-04** · work · V-01、05、06。敏感内容不得外泄，控件、编辑焦点和 IME 不回归。一次操作只由一个所有者处理。
- **AC-05** · work · V-06、07。真实粘贴、平台限制、失败与性能对照可重放，受影响通道不得以跳过或空断言通过。
- **AC-06** · review · 独立核验候选提交、全部用例证据与反例，重新验证换文、嵌套、焦点和真实复制。未通过项交回原树修正。
- **AC-07** · merge · 核已复审版本、受影响组、规范增量、路线和归档引用。平台与产品的实际范围分别登记，不能由单端推定整套系统已交付。

## 8. 执行步骤

实施拟用 `D:/autostack/.wt/ui-293/auto-ui`、`plan-293-dev`。本仓主检出维护唯一合同。工作树只在 work 建立，复审顺序复用同一树。先核验分支、实际依赖和并发写入。按 [Cargo 路径](../../crates/auto-ui-runtime/Cargo.toml#L99) 在同组准备 `auto-lang`、`auto-parser`、`auto-web`、`auto-down` 的独立检出，记录各仓提交及锁文件版本。设置环境变量不会改写 Cargo 相对路径。禁止链接，清理前运行 `bash D:/autostack/wt-guard.sh D:/autostack/.wt/ui-293/auto-ui`。依[管理规则](README.md#管理规则)管理计划材料。

- [x] T-01 · work · 无前置。核对本机、远端及同组依赖版本，用 `cargo metadata --locked --format-version 1` 检查依赖路径并核对现有测试入口，在 §5 各路径追踪角色、属性与实例。把 V-02、03 的旧行为固定为可复现反例，记录 V-01、07 基线，确定各端真实运行方式。AC-01、02、05。
- [x] T-02 · work · 接 T-01。修正 `iced/selectable_text.rs` 与 `iced/selection.rs` 命中、内容修订与防御性取值。增加非原点、更新与复用回归。V-02、03，AC-02。
- [x] T-03 · work · 接 T-02。在 `view.rs`、Iced 投影和事件分发落实单一目标、Rich 和普通文字范围、全选、复制及清除，保留专用控件优先级。V-02～05，AC-02～04。
- [x] T-04 · work · 接 T-03。对齐 schema、AV 组件、受检包、Node/VNode 与 A2R 生成，更新受影响旧断言并补足显式 false 对照。V-01、04、05，AC-01、03、04。
- [x] T-05 · work · 接 T-04。覆盖普通 Vue 生成、包模板与受检渲染，核对 `ui_gen/vue/script.rs` 快捷键，更新 A2Vue 011 并补禁选父级和关联 Label。V-01、04、05，AC-01、03、04。
- [x] T-06 · work · 接 T-05。拟新增 `tests/display-text-selection/` 样例和双端驱动，执行真实应用互粘、共享桌面、权限失败与性能对照，固化验证入口。V-01～07，AC-01～05。
- [x] T-07 · work · 接 T-06。整理实测矩阵、未通过项与复现记录，提交候选并交接。必验项有缺口时保留 executing。AC-01～05。
- [x] T-08 · review · 接 T-07。在同一树独立核验，复查 V-01～07 与 SD-01～03，记录可重放结论。AC-06。
- [x] T-09 · merge · 接 T-08 通过。复核受影响组与 SD-01～03，更新框架路线、AutoOS 指针和实际交付证据。按本仓约定归档，核对任务计数及受保护清理。AC-07。

## 9. 复审记录

2026-12-25 · stage: new · auto-ui/PLAN-293 r1 · outcome: pass · next: work / T-01。依据用户确认的普通显示文字默认可选、[框架设计 r1](../design/autoui/display-text-selection-design.md)和[路线首段](../design/autoui/display-text-selection-roadmap.md#default)。源基线见 §4。此为立项交接，未执行 V-01～07，尚无独立复审、合入或平台交付结论。

2026-12-26 · stage: work · auto-ui/PLAN-293 r1 · T-01..T-07 完成，待 T-08 独立复审。
- **工作树与依赖基线**：隔离工作树 `/home/zpm/autostack/.wt/ui-293/auto-ui`（`plan-293-dev`，基于 `auto-ui/master@3e8727dc`；0 个符号链接；`Cargo.lock` 保持干净）。同组独立检出 `auto-lang@ce746efe05`、`auto-parser@1f0973b`、`auto-web@f5ea253`、`auto-down@ec81459`（因 `auto-lang` HEAD 略领先 `auto-ui/master` 锁文件，测试以 `--offline` 运行后还原 `Cargo.lock`）。
- **核心变更**：
  1. Iced 选区内核与控件（`selection.rs`、`selectable_text.rs`、`iced_widget/src/text/{mod,rich}.rs`、`text_input.rs`、`text_editor.rs`、`terminal/iced/widget.rs`）：修复非原点双减命中、新增 `content_rev`/`selection_rev`/`last_instance_id`/`protected` 修订失效与 UTF-8/字素簇安全扩选、接入跨控件共享单活动所有者协调器、支持块内 `Ctrl/Cmd+A`、`Ctrl/Cmd+C`、`Shift+Arrow`、首 `Esc` 清选区与 `Widget::operate` 文本发现。
  2. 视图与投影（`view.rs`、`media.rs`、`projection.rs`）：`View::text`/`View::text_styled`/`ViewBuilderKind::Text` 默认 `selectable: true`，新增 `with_selectable` 递归传播与按钮内容 `disable_text_selection`；`font-mono`、`underline`/`line-through`、`View::Rich` 不再绕过选字。
  3. Schema / ACE / Node / VNode / A2R（`aura.at`、`schema.rs`、`ace_widget_props.rs`、`widgets.rs`、`package_view.rs`、`ace_native.rs`、`node_converter.rs`、`vnode_converter.rs`、`ui_gen/rust.rs`、`ace_native_window.rs`）：默认普通显示文字可选、保留显式 `false` 与动态绑定、补齐条件样式求值出错时 `skip_text_leaves` 单次消费不变式。
  4. Vue / A2Vue / 包 SFC / 受检渲染器（`vue/{mod,shadcn_attrs,template_media,script}.rs`、`ace_package_sfc.rs`、`checked_widget_view.js`、A2Vue 金样 `011_text_selectable` 等 9 处）：独立显示文字显式发 `user-select: text`（在装饰性 `select-none` 父级下仍可选）、显式 `false` 发 `user-select: none`、按钮与禁选子树内文本不开启选择、补全受检渲染器 `<label for>` 映射与拖选防抢焦、每 `Document` 幂等安装块内 `Ctrl+A` 与首 `Esc` 清选区。
  5. 规范与验证样例：新增 SD-01 `docs/specs/ui/text-selection.md`，更新 SD-02 `docs/specs/runtime/ace-package-widgets.md` 与 SD-03 `docs/specs/runtime/native-codegen-semantics.md`；新增 `tests/display-text-selection/sample.at`、`tests/display-text-selection/verify-web-chromium.mjs` 与 `crates/auto-ui-runtime/tests/plan293_display_text_selection.rs`。
- **Spark Linux ARM64 实测证据**：
  - `cargo test --offline -p auto-ui-compiler --lib` → **1230 passed; 0 failed; 2 ignored**（0.96s，含 `aura::` 55/55、`test_text_selectable_emits_user_select` 与全部 `test_a2vue_*`）。
  - `cargo test --offline -p auto-ui-runtime --features ace-bridge --lib -- ui::iced::selection::tests:: ui::iced::selectable_text::tests:: test_text_selectable_passthrough empty_text_keeps_the_following_av_observation every_provided_text_is_consumed_once_on_the_example_sources checked_book_surface_delivers_the_original_selection_and_target ui::ace_package_sfc::plan132_checked_defaults_tests:: ui::ace_package_sfc::p980_cond_render_tests::p980_ ui::iced::layout_tests::popover_panel_item_click_publishes_item ui::iced::layout_tests::popover_anchor_click_dismisses_without_trigger --test-threads=1` → **44 passed; 0 failed**（注：既有 `plan118_paint_linked_front_sfc_produces_checked_app` 因 `auto-lang@ce746efe05` 生成 `auto.widget.storage.set.v1` 符号与本案无关，已在原状保留并实录）。
  - `cargo test --offline -p auto-ui-runtime --features ace-bridge --test plan293_display_text_selection -- --test-threads=1 --nocapture` → **5 passed; 0 failed**（V-01～V-05、V-07：300 只读行 + 5040B 代码块 build=307µs、layout=877ms、total=877ms）。
  - `cargo test --offline -p auto-ui-runtime --features ace-bridge --test plan112_a2vue_lane_store` → **6 passed; 0 failed**（0.40s）。
  - `cargo test --offline -p auto-ui-runtime --features ace-bridge --test plan261_desktop_input_and_file_services -- v01_ime_preedit_commit_cancel_and_focus_switch_isolation v02_shortcuts_and_clipboard_copy_paste_across_rqhost_windows --test-threads=1` → **2 passed; 0 failed**（0.61s）。
  - `bun tests/display-text-selection/verify-web-chromium.mjs`（真实无头 Chromium 147.0.7727.0 CDP 鼠标拖选 + `Ctrl+A` + `Ctrl+C`/`Ctrl+V` 互粘 + `select-none` 父级 + 显式 `false` + `<label for>` 短按/拖选互斥 + 按钮点击隔离 + 输入框切焦 + 首/次 `Escape`）→ **7/7 checks PASSED**。
- **平台边界（如实登记）**：Windows AMD64 独立原生窗（含 Windows-only `tests/ace_native_window.rs` 运行期）与 Aunix 纯 Wayland 跨进程系统剪贴板实机粘贴待目标平台实测签收；本轮不以单端结果替代跨平台签收。

2026-12-26 · stage: review · auto-ui/PLAN-293 r1 · outcome: pass · bound_commit: `f23e505f`。首轮（`d171961f`）发现 3 项 P1（交互式 `MouseArea` 抢占点击、`Scrollable` 内 `CursorMoved` 坐标平移、`SelectableText::update` 缺少 `request_redraw`）与 4 项 P2，经 `44dbb36d` 全量修复；二轮发现 `Cursor::Levitating` 视口外裁切文本抢占外部按钮回归，经 `f23e505f` 修复并锁定回归测试后终审通过。详录见 [plan-293.md](../../reviews/plan-293.md)。

2026-12-26 · stage: merge · auto-ui/PLAN-293 r1 · outcome: completed · 9/9。快进合入 `auto-ui/master`（`d171961f` → `44dbb36d` → `f23e505f`），落盘 SD-01～SD-03、独立复审 [plan-293.md](../../reviews/plan-293.md) 与交付报告 [plan-293.md](../../reports/plan-293.md)，归档计划并同步路线与 AutoOS 指针，无符号链接、无 `Cargo.lock` 漂移。

## 10. 待澄清事项

没有阻塞 T-01 的产品决定。T-01 由执行者核对实际基线、平台命令、受检包 Label 与 for 的映射和旧包属性存在性。须给出真实输入到最终控件的跟踪及兼容对照，才可进入相应投影修改。遇到未覆盖的跨仓协议变化，先记录生产者、消费者与影响并修订合同。不得通过缩小默认文字范围绕开问题。
