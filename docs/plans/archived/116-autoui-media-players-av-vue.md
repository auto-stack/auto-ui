---
plan_id: PLAN-116
status: archived
completion_kind: delivered
feature_name: U05 Music Player 与 Video Player 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-25
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978]
supersedes_spec_components: [docs/specs/ace-migration/m2-dynamic.md, docs/specs/ace-migration/m2-autoui.md, docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-116 U05 Music Player 与 Video Player 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [107](107-autoui-u05-media-chart-and-paint-apps-av-vue.md) 的 U05 原矩阵承接本页所列行。 [原分母与交付映射](../README.md)。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。本计划的 Widgets 交接取实际使用组件；独立 Widgets 页面由交付表对应计划负责。

| 原项目 | 原验收重点 |
|---|---|
| [020-music-player](../../../examples/ui/020-music-player/pac.at) | 音频播放暂停、曲目切换与结束状态 |
| [030-video-player](../../../examples/ui/030-video-player/pac.at) | 播放/暂停/seek、进度一致、关闭回收 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 的公共语言与领域接缝由现有 owner 单写，本计划在同组接入使用路径和永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。复用 090 管理的受控媒体接口和原媒体实现。冻结共享控制、时间回灌和实例边界，音频和视频各有项目记录。

## 3. 技术与实现入口

目标入口为 两个项目的 viewport.at、controls.at、player_store.at。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-116/{auto-ui,auto-lang}，每仓单一 plan-116-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

按同一媒体引擎接口核 090，公共组件版本仅在使用时消费。已备播放接线可逐项目验收。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

2026-11-23 用户通过 `/goal 完成计划116` 授权按 `/auto-plan-goal` 推进全链交付：在 `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}` 实施、独立复审、合同内有限修复与合并归档（目标、验收、范围与仓集不变）。截至 T-01，[PLAN-090](../090-media-player-and-transport-controls.md) 仍为 `drafting 0/8`（`packages/media-player/` 尚未建立），本计划按 §2/§4 约定直接以原 020/030 的受控 `<video>` / `mpv` / `progress.onseek` 引擎接口验收，不阻塞于 090。

2026-11-24 **基线复测与 B-03 恢复裁定**：`PLAN-117`（图片应用）与 `PLAN-118`（Paint）已分别于 11-24 双仓落主并归档（`docs/plans/archived/117-*`、`archived/118-*`），§10 原裁定所依据的"与 PLAN-117 共享 `auto-lang` 上游写面"冲突因此消失；`README.md` 交付表当前指示为"先在 117 后的基线复测 020/030，再按残余缺口处理 B-03"。据此本会话把 `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`）由 `8a52d7364` 快进到 `bced4dd79`（post-117/118，含 1124 的 Dyn/JSON 与 117/118 的包面闭合），并在 `auto-ui` 侧提交 `e5ce230f` 完成两处接口适配（`HttpProvider::http_poll` → `HttpFailure`、`ComponentStmt::Try` 在扁平重放车道具名拒绝）。

复测结论：**原样 020/030 的 AV 包面仍未闭合**，但缺口形态已从"上游整体缺失"收敛为 5 个可最小复现的具名缺口（见 §10）。由于 117/118 已落主、共享写面空闲，且 §4 `/goal` 授权的实施树本就包含 `auto-lang`，B-03 由"等待上游"转为**本计划在自有 `plan-116-dev` 工作树内逐项闭合**；目标、验收标准、交付范围与仓集均不变。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

### 规范增量

本计划拆分本身只迁交付归属。实际实现若调整共享语义或组件合同，在 T-01 正式定位 owner、对应规范及 AC 后由实现计划提出增量。

- **AutoLang `docs/specs/ace-migration/m2-dynamic.md`，AC-02/03。** 受检 AGE 的双 `Dyn` 等值比较按源码顺序各取值一次。右侧条件支取值发生在左值完成后。两侧为文本时使用现有文本内容比较，余下输入沿用整数路径和 `DynTypeMismatch`。规则适用于 `==` 和 `!=`，由现有受检 HIR 等值表达及 MIR 标签测试承载。受检 AGE 的 JavaScript widget 生成遵循同一规则。
- **AutoLang `docs/specs/ace-migration/m2-autoui.md`，AC-02/03。** AGE 包内可使用跨单元 store，并在 store handler 中用 store 名调用其消息。空的无类型 store 列表可写入，并可从检查后的视图读取。受检包面以 `[]` 初始化 `[]str` 或 `[]Str` 时，模型字段和 hook 局部量保留动态元素的兼容规则。组件场景和包面其他显式元素注解按声明定型。括号注解按解析后的元素和长度定型，空白与块注释沿用语法的 trivia 规则。受检 handler 的裸 `return` 提前结束当前 handler。受控 `video` 和 `progress` 可把 `$0` 或 `$event` 作为受检媒体事件的载荷转交，相应消息按事件类型和实例校验。其他宿主元素按既有准入规则处理。对运行中包会话有合法宿主 HTTP provider 时，初始化及后续派发可使用其 HTTP 能力，关闭会话取消待处理工作。
- **AutoUI `docs/specs/runtime/ace-package-widgets.md`，AC-02/03。** 受检包的 Iced `video` 将受控状态交给媒体引擎，时间、时长、播放状态、结束和错误交给同一播放源的当前绑定实例。播放源改变或绑定消失后，过期回报丢弃。mpv 按每次加载请求绑定上行。收到对应的文件加载完成事件后才读取时长与时间，结束与错误也归到本次请求。同一源自然结束后仍可回报停播。作者清空源会停播并丢弃挂起回报，恢复相同源会重新加载。带 `onseek` 的 `progress` 传递定位比例，普通 `progress` 显示当前值和上限。已关闭会话释放模型与事件绑定。脚本点击可在动作结构一致的模型更新间通过校验，原指针动作按其捕获的帧修订与当前绑定校验。只有脚本投递的动作计入脚本结算。桌面包会话使用 64 MiB 槽预算，常规 AV 默认沿用自身预算。受检 AV 缺少原生文件对话框效应时，播放器按空串取消处理，Vue 本地选择器保有原浏览器路径。

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。以真实资产核 020 播放暂停、换曲和结束；核 030 播放暂停、seek、进度与关闭回收。每个项目按自己的媒体资产、端侧和结果独立列收据。 |
| V-04 A2Vue | 同样的原项目和输入，经已交 A2Vue 生成、实际构建和真实浏览器观察适用行为、错误与关闭。引用证据逐行核 SDK、入口、资源和版本。 |
| V-05 交付 | 对所交目标记录实际命令、生成/构建/运行终态、独立预期、日志摘要及落主提交。保原平台条件、失败、资源与恢复。 |

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | 每个原项目/页面、原 oracle、适用端、实际前置和资源映射可复查。 |
| AC-02 | work | 所用接口及组件各有正反验证，真实 AV/Iced 的原行为、权限、恢复和关闭通过。 |
| AC-03 | work | A2Vue 的实际生成、构建、交互、失败和恢复按原矩阵通过。 |
| AC-04 | review | 收据与冻结版本对证，逐行核验缺失和临时代码，复审通过。 |
| AC-05 | merge | 可消费版本及两个目标的各自结果落主，各登记下游交接。 |

## 8. 执行步骤

当前 harness 如提供任务面板，开工时登记以下任务 ID。各目标按实际接口推进，阶段复核与最终复审分别覆盖对应结果。

- [x] T-01 固定原项目、依赖与验收矩阵
  - work，AC-01，核 §1 现有源和 §6 原运行入口，输出逐行的源、权限、预期和实际阻断。
  - 2026-11-23 完成：源冻结（020 13 文件 + 030 19 文件，SHA256 前 16 位见 §9）；工作树 `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}` @ `plan-116-dev`（基线 `auto-ui` `40abfb1f` / `auto-lang` `8a52d7364`）+ `auto-web` `0cfc7c7` / `auto-down` `456c86a`（detached）；工具/环境冻结（`rustc 1.98.0 88d9e12ae`、`ace_node_desktop_window.exe` SHA256 `35958D9B…`、`libmpv-2.dll` SHA256 `673E6397…`、Playwright/Chrome/`E:\Music`/`E:\Video` 在位）。AV/A2Vue 首轮基线与首阻断（B-01..B-04）实测记录见 §9。
- [x] T-02 接通本计划的具体运行接口
  - work，AC-02/03，按 §2–5 接实际缺口，使用已有 owner 的实现和定向正反用例。
  - 2026-11-23 部分完成（AutoUI 侧已闭环，AutoLang 共享运行期阻塞）：
    1. B-01 已解（`ace_source_prep.rs` `extract_quoted_style_literal` 剥除 `style X = "..." // comment` 尾注释）+ `ace_vue_script.rs`（`generate_sfcs_with_lane_product_stores` 传入 `same_file_module_fns` 使 `fmt_clock` 写入 `usePlayerStore.ts`）。
    2. B-02 已解（`ace_node_desktop/widgets/media.rs` + `widgets.rs` + `widgets/pointer.rs` + `ace_node_desktop.rs` 接通 `<video>` → `View::Video` + 5 路 `MediaEventHandler`/`onended` 上行 + `<progress onseek>` → `View::ProgressBar { on_seek }` + 条件分支与晚到关闭清理）。
    3. B-03 **阻断**：原样 020/030 多单元 + `PlayerStore` 在 `auto-lang` `age-package` / `WidgetSession` 缺少 `store` 包单元与跨单元 `.store.*`、`WidgetSession` `HttpProvider`（`Http.get_json("/api/media/scan")`）、`try/catch`、`Dyn`/`Object` JSON 迭代/字段、`var playlist = []`、`math.floor`/`dialog_open`，及视图 `.OnTime()`/`$0`/`use.web`/`view mini` 语法支持（与 `ui-117` 共享 `auto-lang` 上游写面）。
  - 2026-11-24 复测（post-117/118 基线 `auto-lang bced4dd79`，`auto-ui e5ce230f`）：`try/catch`、`Http`/JSON/Dyn、`math.floor`、`store` 声明本体、`widget` 包项、具名参数与 `var` 已被上游解除；`.store.*` 的**跨单元**可见性、`return` 早退、`use web component`、`$0` 四项仍缺，另有一项待定位（§10 R-01..R-05）。闭合按 R 编号推进，每项附最小复现与正反回归。
  - 2026-11-24 **R-01 已闭合**：`age-on-return`（裸形，两面同开，接 `age-on-stmt`/`age-on-widget-stmt`/`age-on-branch-stmt`）+ 早退按结构化控制流下沉（`auto-lang 05ee4ff8f`、`auto-ui 70a6a424`）。`020/player_store.at` 由 `expected fn, found store` 转为 OK；回归 `plan116_handler_return` 6/6，`ace-core` conformance 922 passed / 5 failed（与基线 916/5 的同一 5 项既有红）。余 R-02..R-05 见 §10。
  - 2026-11-24 **R-04a + R-07 已闭合**（`auto-lang 78b916591`）：跨单元 store 导入在最小 2 单元包上闭合（含"只写 `on`、无 `msg` 块"的 020 形态按参数注解补出消息）；AGE 面数值 `.to_string()` 与 `.str()` 同一显示物化。回归 `plan116_store_import` 3/3，conformance 925 passed / 5 failed。**R-04b**（无类型/动态 store 字段）新开并钉住具名拒绝。余 R-02/R-03/R-05/R-06 见 §10。
  - 2026-11-24 **R-04b 已闭合**（`auto-lang 174c6646b`）：无类型且初值 `[]` 的 store 字段投影为可变集合（`List`，元素型沿用 117 的 `List(Dyn)` 缺省），先定型后投影初值；非空无类型字面量仍只读（负控）。回归 `plan116_store_import` 5/5，conformance 927 passed / 5 failed；030 闭包前进到 R-03（`$0`），020 仍 R-05。余 R-02/R-03/R-05/R-06 见 §10。
  - 2026-11-24 **R-03 词法/文法半已闭合**（`auto-lang e528fcb53`）：`$0` 事件实参占位（`event-index-tok` + 两处实参位 alt）。回归 `plan116_view_event_arg` 4/4、`plan116_` 全 15/15，conformance 931 passed / 5 failed；030 闭包前进到 **R-02**（`use.web`）。**R-03b** 新开（宿主元素 `.Msg($0)` 被投影成 ChildEvent 而拒）并钉住。余 R-02/R-03b/R-05/R-06 见 §10。
  - 2026-11-24 **R-10/R-11 已闭合**（`auto-lang f59821dec`）：`age-view-if` 条件改走 `if-cond`（裸 pratt 会把 `if x == g {` 的 `{` 当结构字面量吞掉分支体）+ 包面回调作者实参臂（占位形仍先匹配）。回归 `plan116_view_if_cond` 3/3、`plan116_` 全 18/18，conformance 934 passed / 5 failed；030/playlist 去掉 `use.web` 行后整项解析通过。
  - 2026-11-24 **R-02 已闭合**（`auto-lang 979cd3427`）：`use.web component` 导入（`age-use-web-item`，仅 age-package）+ 宿主元素准入（元素侧无需改动）。回归 `plan116_web_component` 3/3，conformance 937 passed / 5 failed；030 闭包前进到 **R-12**（bracket 列表 model 字段的视图可观察性）。
  - 2026-11-24 **R-06 已闭合 / R-12 已锐化**（`auto-lang 563ee47de`）：视图回调的显式空参数表 `.Msg()`（`age-event-binding-args-empty`，零作者实参→裸消息引用=宿主供载荷）。回归 `plan116_` 全 24/24，conformance 940 passed / 5 failed。R-12 经最小复现钉在"`[]T` 拼写未接入视图列表观测通道"（与 store 内联无关；裸 `List` 可观察）。
  - 2026-11-24 **R-18 已闭合**（`auto-lang 46650fc58`）：包面视图发射（`age_package/live_view.rs`）此前只按键表（`open`/`disabled`/`active`/`checked`）识别布尔属性，其余非字面量属性值一律 `__fstr(value)`；现按**类型形状**（布尔字面量、比较/逻辑运算、取反、`bool` model 字段读）把布尔值发成与键表属性同一的 `if 值 { "true" } else { "false" }`。回归 `plan116_bool_property` 4/4（发射形状断言 + 文本位负控），conformance 946/5。
  - 2026-11-24 **R-20 已闭合**（`auto-ui 91cce380`，语言侧边界钉住 `auto-lang 7521ac4cb`）：R-18 之后 030 停在 `fmt_clock` 的 `return mm_str + ":" + ss_str`（五模块 `expected str, found Str`）。受检包面把结果位 `str` 当借用，且 `verify.borrow-escape` 是内存安全规则（owned 文本函数退出即释放）——不放宽；在使用路径归一拼写：包面 prep 把顶层 helper 的结果 `str` 等长改写为 `Str`。**030 原样多单元包闭包整包编译通过**（`PKG_PREPPED_CLOSURE 030: OK components=4`）；020 仍 R-05。
  - 2026-11-24 **R-05 已闭合（定位改判）**（`auto-ui eca72702`，语言侧边界钉住 `auto-lang b75a289cc`）：真因**不是**裸名赋值，而是**跨行字符串作二元运算的右操作数**——受检 parser 给运算符后的右操作数设"必须落在运算符所在行"的锚点，而跨行 token 的行按 PLAN-927 取结束行（新旧两套 parser 共有的冻结对齐）。字段赋值、`var` 声明位同样被拒；首个 primary 与括号内不设锚点。不改共享 parser 规则，在包面 prep 给这类右操作数加一对括号（语义中性，只在今天必然解析失败的输入上触发）。020 `app.at` 有 4 处。
  - 2026-11-24 **R-21 已闭合**（`auto-lang 17e04e4f3`）：020 mini 视图四个按钮的图标文案写作 `text { "⏮" }`（标签字面量在花括号里），视图文法五种 `text` 形态都不收。新增 `age-text-literal-body` 臂（两面同开）+ 投影按 `text "⏮" { }` 同义处理。回归 `plan116_text_literal_body` 4/4，conformance 953/5。**020 与 030 的原样多单元包闭包均整包编译通过**（`020: OK components=7`、`030: OK components=4`）——T-02 的具名缺口 R-01..R-21 全部闭合；T-02 是否整体完成取决于 T-03 真窗实跑是否再露出运行期缺口。
  - 2026-11-24 **T-03 宿主接线落地**（`auto-ui 1afad270`，全部 opt-in）：`NodeDesktopBridge::load_app`（入口 + `src/front` 兄弟单元 + 包面 prep，原始源先经调用方的内存态改写）；带受检视图的包会话上的脚本点击改进带修订号的包事件队列（此前只进旧车道、点击丢失）；证据新增 `package_actions`。窗口宿主新增 `--project`/`--app-id`/`--media-root`（真实 back proxy + 相对地址前缀化）。回归 `plan116_av_app_host` 3/3（受控变异确认）。未改共享路由（15 个语料应用的入口都导入兄弟单元，改默认路由会波及进行中的其它计划）——是否泛化留作复审裁定项。
  - 2026-11-24 **真窗首跑露出运行期缺口，已闭合四项**：R-22（store 限定自调用 `PlayerStore.SelectIndex(0)` 不被内联展开 → live 包被静默降级；`auto-lang 69ab60d03`）、R-24（VM 方言 `json.to_value`；`2d6ab2fea`）、R-25（hook 局部列表与同拼写 model 字段元素型不一致 → MIR 校验拒；`0cdac4be8`）、R-27（纠正本计划 R-03b 引入的回归：`$0` 只对受控媒体宿主元素 `video`/`progress` 放行；`bacae4f77`）。**未闭合两项**：R-23（`dialog_open`/`file_basename`，VM 内建，受检面无对应物，阻 030 装载）、R-26（桌面桥 live 包车道没有 HTTP provider，阻 020 挂载）。
  - 2026-11-25 **R-26/R-28/R-29/R-30 已闭合（均在 auto-ui，`plan-116-dev`）**：R-26 live 包车道 HTTP（`auto-lang 23b0554d1` + `auto-ui fb8145af`）；R-28 桌面槽预算（`d9e0216d`，实测每首曲目约 21 KB 槽数据、393 首需 8.5 MB，超 AV 探针默认 8 MiB）；R-29 包面受控媒体投影（`0f85e0fd`：包面视图此前把 `<video>` 当普通容器，播放引擎从不启动；另修子 widget 的 absolute 根被站点包装压成 0×0）；R-30 脚本点击按帧的事件结构核对（同提交）。同批宿主补充：脚本 typed 事件 `ScriptStep::Send` 与证据 `package_states`（`544fdfab`）、窗口脚本 `send`（`42801281`）、前缀化 origin 修正（`c04fa46b`）。**新开 R-31（间歇、未复现，未修）**。详见 §9 第 27 轮与 §10。
  - 2026-11-25 **R-23 已闭合（路线改判：按 VM 合同降级；`auto-ui 2207806c`）**：需要裁定的是"新增受检宿主效应"那条路线（新的共享语言面），留作具名缺口；"使用路径降级"是 VM 合同自己定义的缺省（宿主无此能力 ⇒ 空串即取消），与 R-05/R-14/R-20 同类，在 `/goal` 授权内直接闭合。包面 prep：`dialog_open(…)` → `""`；`file_basename(…)` → 注入的纯 Auto 实现。**030 原样包闭包首次整包编译通过**（components=4）并能在桌面宿主装载。**新开**：R-32（语言侧潜在缺陷，不阻）、**R-33（需用户裁定，阻 030 的 `Init`）**。详见 §9 第 28 轮与 §10。
  - 2026-11-25 R-33 方案 (a) 双文本比较已实现。第 33 轮复审在右侧含 `if` 值表达式时复现求值顺序颠倒。`F-116-01` 由 `auto-lang e84bd5568` 修复，复跑桌面宿主、AV 与生成 JavaScript 均按源序各求值一次。第 32 轮的冻结播放器证据保留。
  - 2026-11-25 合并门批准前发现 AutoUI 主线源码冲突，重开主线集成。AutoLang 的 25 个实施补丁已等价重基，详见 §9 第 36 轮。
  - 第 37 轮接入主线的每实例 HTTP、画布和文件授权机制，保留受检空文本列表与 Unicode 字面量。F-116-03 按新提交交复审。
  - 第 38 轮重开媒体来源校验与脚本结算（F-116-04、F-116-05），R-33 规则和双仓等价证据沿用。
  - 第 39 轮修复 F-116-04/05。旧播放源回报无法跨切源，真实指针点击无法代替未送达的脚本动作。
  - 第 45 轮在桌面引擎核对每次加载的文件身份。F-116-09 定向回归与原样播放窗口均通过，见本轮收据。
  - 第 46 轮复审确认非空源切换回归，发现 F-116-10，重开空源下的旧回报隔离。
  - 第 47 轮修复 F-116-10。显式空源停止旧媒体，迟到回报丢弃，恢复同一地址重新加载。
- [x] T-03 实跑 AV/Iced
  - work，AC-02，运行 V-03 真实窗口、操作和关闭，冻结可供 W1 复核的来源。
  - 2026-11-23 受控媒体宿主已实跑通过（`mpv_contract` 13/13、`mpv_channel` 10/10、`mpv_engine` 11/11、`plan116_av_media_widget` 2/2、`ace_node_desktop` 10/10 顺序 CPU 用例；`ace_node_desktop_window.exe --features ace-bridge,mpv-widget` 真窗播 `E:\Video\caelestia.mp4` 实测 `duration="49.429"` / `SeekMid=15` -> `OnTime="15"` / `TogglePause="true"` / `frames_rendered=10` / `errors=[]`）；**原样 020/030 多单元包入口因 B-03 阻塞无法在 `PackageStateEngine` 启动**。
  - 2026-11-24 **进行中（未完成）**：多单元应用已能经产品单元构建在真实窗口宿主里装载（`ace_node_desktop_window --project`），但原样 020/030 还跑不起来——030 停在 R-23（`dialog_open`）、020 停在 R-26（live 包车道缺 HTTP provider）。播放/暂停/换曲/结束、seek/进度/关闭回收的真窗证据尚未取得。
  - 2026-11-25 **020 通过（原样包 + 真实 `E:\Music` 曲库 393 首 + 真实 back proxy，真窗，静音）**：播放（引擎回报 `OnDuration 323.22` 与 `OnTime` 0.26s 步进）、暂停/恢复（store 翻转后下一帧写入 mpv，边缘 `OnPlayState(false/true)` 回报）、换曲（`Next`/`Prev` 含首尾回绕，新曲时长正确）、seek 与进度一致（`SeekFraction 0.98` 落到 316.75735，标签 `05:16 / 05:23`、百分比 98.0，随后 317.01…322.76 同步推进）、自然曲末（`OnEnded` → 顺序播放自动切下一首）、列表末尾播完即停（`OnEnded` → `is_playing=false`、回到第 1 首、进度清零，mpv 回报 `OnPlayState(false)`）、关闭（`closed=true`）。各场景 `errors=[]`、`stale_rejected=0`、`late_dropped=0`。R-23 闭合时 030 仍无法装载。
  - 2026-11-25 **030 进行中（未完成）**：R-23 之后包闭包编译通过、经真实 back proxy（`E:\Video`）装载成功，停在 `Init` 的曲库分组比较——**R-33**：两个动态值用 `==` 比较被受检面按整数比较（`DynTake ty=I32` + `EqI32`），运行时 `DynTypeMismatch`。需用户裁定路线。播放/暂停/seek/进度/关闭回收的真窗证据仍未取得。
  - 2026-11-25 T-03 收据见 §9 第 32 轮。原样 030 真窗加载 14 个视频、3 个分组，播放、暂停/恢复、seek、进度与会话清空已观察。较早重放在 seek 确认前收到一次旧 `OnTime`，一并交复审核验。
  - 第 37 轮在集成源码上分别重放 020 切曲与曲末、030 暂停与定位，关闭后模型和动作表清空。详见本轮收据。
  - 第 38 轮从原样 020 投影取得媒体回调，以确定顺序复现换曲后旧回报跳曲及覆盖新曲时长。修复后重放同源、换源、关闭和脚本对照。
  - 第 39 轮复跑原样 020/030 的 AV/Iced 真窗，并在原样 020 宿主重放第 38 轮反例。全部预期行为通过，见本轮记录。
  - 第 45 轮最终 020/030 真窗通过，另核实 020 末曲自然结束后的停播回报。
  - 第 46 轮重现原样 030 的重新扫描空源串进度，待按 F-116-10 重放通过。
  - 第 47 轮原样 030 重扫至空库和同一 URL 恢复的最小真窗验收通过。
- [x] T-04 独立复核 AV 阶段
  - review，AC-04，按实际入口与冻结版本核原行为、反例、资源和完整 AV 行。
  - 第 35 轮核准 AV 证据及 R-33 桌面产品反例，受影响统一回归进入合并阶段。
  - 第 40 轮复审通过。保留相邻两曲的实际时长证据，并新增同一 URL 卸载再挂载的旧回调拒收对照。
  - 第 48 轮终审通过，原样 030 完成空源隔离及原 URL 恢复。
- [x] T-05 交付 AV 收据
  - merge，AC-05，已审 AV 实现与证据按真实 owner 合入，向 W1 提交实际行。A2Vue 后续使用同组工作树。
- [x] T-06 实跑 A2Vue
  - work，AC-03，运行 V-04 的原项目、生成、冷构建和真实浏览器，逐行核适用既有收据。
  - 2026-11-23 完成：`plan116_a2vue_sites`（`p116_build_a2vue_sites` + `p116_a2vue_browser_e2e` 2/2 通过）：`020-music-player`（7 widget SFC + `PlayerStore` TS）与 `030-video-player`（4 widget SFC + `PlayerStore` TS + `FilePicker`）均冷构建 `vite build` 成功，并于真 Chrome + 真实 Rust `back_proxy`（`/apps/*/api/media/scan` 与 HTTP 206 `/api/media/stream/:id`）全项通过（020: 真实 `.wav` 起播/暂停/恢复/ProgressBar seek 1.8s/音量与静音/NextTrack/Shuffle-Single-Sequence 循环/短曲自然 `onended` 切歌/0 pageerror；030: 递归扫描 `nested`+根目录/1920x1080 H.264 解码 `duration=49.429s`/暂停/seek 24.9s/倍速 `1.25x`/音量静音/坏媒体 `errorCode=4` 恢复播放/本地 `FilePicker` `blob:` 起播/0 pageerror）。
  - 第 34 轮修复 `F-116-02`。原两站 Vite 构建由显式准备入口运行。消费最新产物的独立 Chrome 用例覆盖原 21 项断言，耗时 5.866/5.015 秒。缺失与过期产物均具名拒绝。见 §9 第 34 轮。
  - 第 37 轮重新生成两站并运行 Chrome。020 的 11 项为 5.606 s，030 的 10 项为 4.181 s。另重放 020 为 5.284 s。
  - 第 38 轮 21 项浏览器行为复验通过，020 整例 13.754 s 超预算（F-116-06）。保留全部行为断言并修复退出耗时。
  - 第 39 轮修复 F-116-06。020/030 的 21 项断言通过，两例 5.555/4.049 s。注入 Chrome 挂起退出后，020 仍在 5.464 s 完成并回收进程。
- [x] T-07 独立终审
  - review，AC-04，核两端差额、原验收和可复跑输入。共享实现变更后复核受影响的已交结果。
  - 第 35 轮针对两项修复复跑通过并核准规范增量。
  - 第 40 轮绑定 AutoUI fec5c3a9 / AutoLang dc1a305ea，两个浏览器和强制退出对照通过，批准本轮 §5 规范增量。
  - 第 48 轮核准当前双仓候选及 §5，合并门归 T-05/T-08。
- [x] T-08 正式交付与归档
  - merge，AC-05，发布 A2Vue 和最终主线收据，沉淀适用规范，归档和校验组清理。

## 9. 复审记录

2026-11-20 stage: new，拆分后的草案，实施及产品验证待执行。

2026-11-23 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-01 冻结矩阵与首阻断 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`）+ `auto-web` `0cfc7c7` / `auto-down` `456c86a`（detached） | base_commit: auto-ui `40abfb1f47732b4a65f592a3680fac9988ad6033` / auto-lang `8a52d7364e5b218e0a08b167038a5d71d54ee72f` | code_commit: -（工作树基线，T-01 仅观测） | task_ids: T-01 | evidence: `D:/autostack/plan-artifacts/plan-116/`（`av/t01-{020,030,020-pkg,030-pkg}.log`、`probes/t01-lane-probe.log`）

**源冻结（SHA256 前 16 位）。**
- `020-music-player`（13 tracked）：`pac.at` `C5ECE86EE7F76803`（752B）、`README.md` `BBDB2AF203E898E9`（2869B）、`src/back/api.at` `7B89C20DBFD50599`（419B）、`src/front/app.at` `D167CAC22F8FD9A1`（8467B）、`controls.at` `D04D2DD226F35221`（11553B）、`nav_sidebar.at` `CE88A5FB592FC229`（10744B）、`player_store.at` `ED6DBE0FE44A77C0`（14947B）、`queue_drawer.at` `3839FBBF5510F66E`（2983B）、`stage.at` `D91A89F720D80D07`（13969B）、`tracklist.at` `355BE0C3B2A1AE93`（13187B）、`viewport.at` `303175BAC4B23EC4`（2257B）、`tests/test_020_vm.py` `5E4371E5A256D976`（7160B）、`.gitignore` `C63523FE8FFE6B9B`。
- `030-video-player`（19 tracked）：`pac.at` `9760495B0464740A`（1385B）、`SPEC.md` `5D7D60F76A1032C6`（11740B）、`README.md` `B55006FFE9D7D675`（4259B）、`src/back/api.at` `D949A09CF2C7B897`（419B）、`src/front/app.at` `FE9E687F303374AF`（5228B）、`controls.at` `8B944DA9B1609FF3`（5782B）、`file_picker.vue` `700A33D685CF19BC`（1814B）、`player_store.at` `E5EB6F41F3353A0D`（18945B）、`playlist.at` `80D7A49BA1F9C539`（6632B）、`viewport.at` `38BD6F6901B93DFA`（5237B）、`tests/smoke.spec.ts` `FED5944F04368F9C`（14368B）、`tests/vm-smoke.mjs` `EBE4A842DAD44D0A`（11687B）及其余 7 测试/配置资产。

**工具与环境基线。** `rustc 1.98.0 (88d9e12ae 2026-08-18)`；AV 入口 `ace_node_desktop_window.exe`（Debug 构建 2m40s，SHA256 `35958D9BBC7CD234E68C0AB1ACB23DA01D7709367F0C82EE1C3872ACBFC2A259`）；原生解码库 `D:/autostack/tools/mpv/libmpv-2.dll`（SHA256 `673E6397920AB64A9C5B3A618F7F16D38854EFE72B58665F1F84E4E873B763A4`）；Playwright（`auto-os-config/node_modules/playwright`）、Chrome、`E:\Music`（真实 FLAC/MP3/WAV）、`E:\Video`（真实 `caelestia.mp4` 7.67MB + MKV）均在位。PLAN-090 当前 `drafting 0/8`，按 §2/§4 直接消费既有受控媒体接口。

**T-01 两端基线实测与首阻断。**
| 原输入 | AV/Iced（`--source` / `--package` / 单单元） | A2Vue lane（`plan116_t01_probe` 2/2 探针 1.61s） |
|---|---|---|
| `020-music-player` | `--source`: `source.age.structure: unexpected token in a bare element tag`（exit 4）；`--package`: `source.syntax: expected fn, found widget`（exit 4）；`player_store.at`: record literal 拒；`controls/nav_sidebar/queue_drawer/stage/tracklist`: `.store.*`（S1）；`viewport.at`: 装载 `frames=1` 但无 `video` 宿主投影 | 7 widget SFC + `PlayerStore` TS（11338B）**可生成**（`bodies=0`，handler 经旧 JS 域外体）；浏览器构建/运行待 T-06 |
| `030-video-player` | `--source`: `.store.*`（S1，`player_store` 探针失败未内联）；`--package`: `model has no field store`（exit 4）；`controls/viewport`: bare element tag（尾注释 + `$0`）；`playlist`: `source.use-rs.syntax: use.web is not a supported import` | `app/controls/playlist` 可生成 SFC；**`viewport.at` 解析失败**：`UnexpectedToken { expected: "Colon", found: ")", offset: 5302 }`（`ace_source_prep::local_styles` 未剥除 `style timecode = "..." // Phase B...` 尾注释，替换后注释吞掉元素右花括号） |

**具名阻断与写面归属（T-02 范围）。**
- **B-01（`ace_source_prep.rs`，`auto-ui`）**：`local_styles` 提取未剥除 `style X = "..." // comment` 尾注释，导致 `030/viewport.at` 在 A2Vue 与 AV 两端均在 `style: timecode }` 处破坏花括号配对；另有 `use.web` 未空白化（`030/playlist.at` 触发 `use-rs.syntax`）。
- **B-02（`ace_node_desktop/widgets.rs` + `ace_node_desktop.rs` + `Cargo.toml`，`auto-ui`）**：AV 桌面桥缺少 `"video"` 元素投影（未接 `View::Video` + `mpv-widget` / `VideoUplink` 上行事件泵与帧 tick）及 `"progress"` `onseek` 回调接线；`ace_node_desktop_window` 未启用 `mpv-widget`（或默认 `mpv`）。
- **B-03（跨单元 store + 多组件组合，`auto-ui` + `auto-lang`）**：020/030 的 `App` 经 `use <child>: <Child>` 组合子组件，且各组件共享 `PlayerStore`（含 `Http.get_json("/api/media/scan")`、`try/catch`、`for`、`??`、`fmt_clock`、`dialog_open` 等）；AV 单源/包面尚未把 `PlayerStore` 与多组件视图树打通到真窗运行。
- **B-04（真实后端 `/api/media/scan` 与 `/api/media/stream/:id` + 合成夹具，T-02/03/06）**：020/030 均消费媒体目录扫描与 HTTP 206 流，需在测试/宿主入口接通真实 `media_service`（含隔离合成 PCM WAV + WebM/MP4 夹具与损坏/不存在 URI 错误恢复对照），保持 `<=10s` 单例成本线。

**主检出预检。** `auto-ui` 主检出仅 `docs/plans/118-autoui-paint-av-vue.md` 与 `docs/plans/README.md` 有他会话计划簿记改动（非代码路径，本计划不触碰）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 1 | from: new | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: -（基线 auto-ui 40abfb1f / auto-lang 8a52d7364） | next: work/T-02

2026-11-23 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: A2Vue 双端全绿 + ace_node_desktop <video>/<progress>/mpv 真窗实播通过；原样 020/030 全应用 AV 遇 auto-lang 上游 B-03 阻断 | outcome: blocked | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}` | base_commit: `auto-ui 40abfb1f` / `auto-lang 8a52d7364` | code_commit: `auto-ui plan-116-dev 3067ce58`（`auto-lang` 未改，零触碰） | task_ids: T-01, T-02(partial), T-03(partial), T-06 | evidence:
- `ace_source_prep` 单测 `style_with_trailing_comment_strips_comment`（及 7 项通过，1 项基线既有 `022-kanban` `real_u03_apps_load_through_desktop_bridge` 失败同基线）
- `plan116_t01_probe` 3/3 passed（`2.43s`）
- `plan116_a2vue_sites` 2/2 passed（`54.84s`，`AUTO_UI_ACE_WEB_E2E=1`：Chrome Playwright + `back_proxy` `NativeMediaApp` 206 流，020 11/11 checks + 030 10/10 checks 全部 `failures:0`）
- `plan116_av_media_widget` 2/2 passed（`0.34s`，`<video>` + 5 路 `MediaEventHandler` + `<progress onseek>` + `Cond` 分支 + 关闭晚到丢弃）
- `ace_node_desktop` 顺序 CPU 10/10 passed（`0.71s`，`-- --test-threads=1 --skip byte_len`，需 `ACE_NODE_DESKTOP_PREPARED_RUSTC`）
- `ace_node_desktop::widgets::tests` 9/9 passed（`0.08s`）
- `mpv_contract` 13/13（`3.39s`）、`mpv_channel` 10/10（`3.39s`）、`mpv_engine` 11/11（`1.89s`）（均配 `AUTO_MPV_LIB=D:/autostack/tools/mpv/libmpv-2.dll` + `AUTO_SPIKE_VIDEO=E:/Video/caelestia.mp4`）
- `ace_node_desktop_window.exe --features ace-bridge,mpv-widget` 真窗实测（`D:/autostack/plan-artifacts/plan-116/probes/av_window_evidence.json`）：`duration="49.429"`、`last_time="15"`、`paused="true"`、`frames_rendered=10`、`errors=[]`
- 既有无关基线对照记录：`plan105_u03_sfc_status` 2 passed / 1 failed（`p105_u03_apps_sfc_status` 对 `016-calendar` 诊断文本版本差异）

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 1 | from: work | to: blocked | status: blocked | outcome: blocked | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 3067ce58 | next: user-decision (§10 B-03)

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 基线复测与 B-03 残余缺口定位 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`） | base_commit: `auto-ui 3067ce58` / `auto-lang bced4dd79`（由 `8a52d7364` `--ff-only` 快进；`plan-116-dev` 领先 0 提交、树干净） | code_commit: `auto-ui e5ce230f` | task_ids: T-02, T-03 | evidence: `D:/autostack/plan-artifacts/plan-116/probes/t02-recheck-20261124/`

- **基线快进**：`auto-lang` `plan-116-dev` `8a52d7364` → `bced4dd79`（+118 提交，含 117 包面/媒体、118 包面闭合、1124 Dyn/JSON）。`git merge-base --is-ancestor` 通过，快进后树干净。
- **接口适配（`e5ce230f`，2 处编译断裂，均已解）**：① `ace_state_bridge.rs` `UiHttpProvider::http_poll` 改为 `Option<Result<String, HttpFailure>>`（117/1124 的 provider 合约；本宿主只承载已发起请求，失败统一 `HttpFailure::Request`）；② `ace_package_sfc.rs` 对新增 `ComponentStmt::Try` 在扁平重放车道具名拒绝（`source.age.sfc-handler-stmt`），不放宽面。
- **复测绿（`cargo check` 0 error）**：`plan116_av_media_widget` 2/2（0.36s）、`plan116_t01_probe` 3/3（1.53s）、`p116_build_a2vue_sites` 1 passed/1 ignored（20.13s，浏览器门默认 ignore）——快进未回归已交付证据。
- **原样 020/030 包面复测（`pkg-diag-post117.log`）**：020 `app` `expected fn, found widget`、`controls`（空参回调）、`nav_sidebar`/`queue_drawer`/`stage`/`tracklist`/`viewport` `model has no field store`、`player_store` `expected fn, found store`；030 `app` `model has no field store`、`controls`/`viewport` `source.lex: unknown character '$'`、`playlist` `use.web is not a supported import`、`player_store` **OK**、闭包 `on Init assigns undeclared model field playlist`。
- **缺口定位（最小复现，见 §10 R-01..R-05）**：新增诊断入口 `plan116_t02_parse_one_unit`（`PLAN116_UNIT_FILE`）。交叉件 `A-020prefix-030store.at` OK / `B-030prefix-020store.at` 拒 → 020`player_store` 的**项内**构造致整项回退；`E-model-only` OK、`G-on-only` 拒 → 定位在 `on` 块；按处理器二分 → 第 2 个处理器 `.SelectIndex`；`V3/V7/V8` 最小化 → **handler 体 `return`（裸/带值）不支持**（`V6` if 无 return OK、`V1/V2/V4/V5` 具名参数与 `var` OK）；`W1` → 包面 `widget` 项**可**解析（证明 020/app 的报错位置是项首回退、真因在项内）；`U1` → `use web component … from` 在 `component` 处拒。
- **未改**：`auto-lang` 未写入（只做 checkout 快进）；主检出保持干净（本计划只动自己的计划文件）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 2 | from: blocked | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: e5ce230f | next: work/T-02（R-01..R-05）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-01 闭合（handler 裸 `return` 早退） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`） | base_commit: `auto-lang bced4dd79` / `auto-ui e5ce230f` | code_commit: `auto-lang 05ee4ff8f` + `auto-ui 70a6a424` | task_ids: T-02, T-03 | evidence: `D:/autostack/plan-artifacts/plan-116/probes/r01-return-20261124/`

- **语法面**：新增 `age-on-return`（**只收裸形**；带值 `return <expr>` 仍语法拒），接入 `age-on-stmt` / `age-on-widget-stmt` / `age-on-branch-stmt`，profiles = age-component + age-package。
- **语义**：`ComponentStmt::Return` 只带 span。`hook_stmts_lower` 不发明带值的 `Stmt::Return`（handler 无返回类型），而是把**本序列余量下沉到另一侧分支**——only-then 返回 → 余量成为 `els`；only-els 返回 → 余量接 then 尾；两侧都返回 → 余量不可达丢弃；不取反、不二次求值条件。循环体/`try`/`catch` 体内的 `return` 保持具名拒（fail-closed，不静默丢语句）。
- **消费者补齐**：`cst/project`（投影 `"age-on-return"`）、`frontdoor`（anchor span）、`legacy_record_lists`、`widget_selectors`×2、`age_package` 各 walker；`auto-ui` 扁平重放车道对 `Return` 具名拒（`source.age.sfc-handler-stmt`，与 try/catch 同款）。
- **回归**：新增 `plan116_handler_return` **6/6**（守卫臂正例、顶层正例、带值负控、循环体负控、try 体负控、store 单元整项解析）。`ace-core` conformance **922 passed / 5 failed**；基线 `bced4dd79` 同套 **916 passed / 5 failed**（同 5 项 `text_record_source::*` 既有红）→ **无新增红**，+6 即本轮新测试。`plan981_grammar_scope` 两面 grammar id 按既有"具名重基线"机制更新（`age-component 8507f3e0…→860c39dc…`、`age-package efb064f2…→b2a852c2…`），其余 13 邻居逐字节不变。
- **端到端**：`plan116_t01_package_diag_probe` 中 `020-music-player/player_store` 由 `expected fn, found store`（整项回退）→ **OK**；`PKG_CLOSURE 020` 仍在 `app` 项首回退（R-05 待定位）。
- **未采纳（记入 §10 基线观察）**：`syntax_grammar_data.at` 整份重生成。该文件在计划基线即与语法源不一致（`aac1046_grammar_data_identity_binding` 在未改动的 `bced4dd79` 上红；committed 344,941B vs 原始语法重生成 356,995B）。`ace-core` 由语法**源**编译（`cst/frontdoor.rs` `AUTO_SOURCE_GRAMMAR = include_str!(…)`），AV/auto-ui 面不依赖该数据；采纳重生成会静默重冻结全部 13 个 profile id 并引入未复核漂移。重生成产物留证（`data-with-return.at`）供 Auto 侧孪生 owner 后续一并对齐。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 3 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-lang 05ee4ff8f / auto-ui 70a6a424 | next: work/T-02（R-02）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-04a + R-07 闭合（跨单元 store 导入；数值 `to_string`） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 05ee4ff8f` / `auto-ui 70a6a424` | code_commit: `auto-lang 78b916591`（`auto-ui` 本轮未改） | task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/r01-return-20261124/`、`plan116_store_import` 用例

- **最小复现先行**：新增 `plan116_store_import`（2 单元最小包：`store PlayerStore` 单元 + `use player_store: PlayerStore` 消费者单元），把"每个子组件读 `.store.*` / 调 `.store.<Msg>()`"压到可迭代的规模；本轮的每个语法/绑定缺口都在这里先出现、再修。
- **R-04a（`inline_store_decl`）**：只写 `on`、无 `msg` 块的 store（020 真语料形）——按 handler 的参数注解补出消息声明；参数无注解时**具名拒**（不猜 payload 类型）。跨单元导入链（`AgeStoreImports` → `imported_store` → 内联字段前缀/AgeStore 消息限定）在最小包上闭合成 正例。
- **R-07（`resolve.rs`）**：AGE 面数值 `.to_string()` 与既有 `.str()` 同一显示物化节点（`RExprKind::TextDisplay`）——两拼写一语义，不新增 lowering。020 `fmt_clock` / `item_count_label` 依赖此形。
- **回归**：`plan116_store_import` **3/3**（跨单元导入正例、缺 `use … : <Store>` 负控、`var items = []` 无类型 store 字段的**具名缺口**钉住）；`ace-core` conformance **925 passed / 5 failed**（同一 5 项既有红，+3 = 本轮新用例）。
- **R-04b 新开**：`run_component_store_item` 对无 `ty` 的 model 字段 `continue`（按"只读 view-data"处理），内联后 store 自己的 `.playlist = …` 写报 `undeclared model field`。030 真正**写**这个字段，故需要动态/无类型 store 字段语义——本轮只钉住现状，未放宽。
- **诊断口径修正（记入 §10）**：`PKG_UNIT` 行以 `store_imports: None` 解析，**必然**看不到跨单元 store；判断 R-04 只能看 `PKG_CLOSURE`。这解释了本轮 PKG_UNIT 行全无变化而最小包已闭合。
- **未改**：`auto-ui` 无改动；`syntax_grammar_data.at` 仍未采纳重生成（§10 基线观察不变）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 4 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 78b916591 | next: work/T-02（R-04b/R-02/R-03/R-06）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-04b 闭合（无类型列表 store 字段 → 可变集合） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 78b916591` | code_commit: `auto-lang 174c6646b`（`auto-ui` 本轮未改） | task_ids: T-02 | evidence: `plan116_store_import` 用例（5 例）

- **探路先证**：先加一条"显式 `List` 类型字段"的对照用例，证明包面接受 `var items List = []` 且可写——由此确定 R-04b 不必引入新类型词，只需为 `var x = []` 合成既有 `List` 拼写（元素型走 117 round-20 的 `List(Dyn)` 缺省）。
- **实现（`cst/project.rs`）**：无类型且初值文本恰为 `[]` 的 store 字段投影为可变集合字段（`ty="List"`、`mutable` 取作者 `var`）。关键顺序：**先定型、后投影初值**——无类型初值是 `age-view-data-lit` 原始文本节点，`project_expr_sync` 会报 `expected expression, found '['`；第一版正是踩了这个顺序，改用显式合成空 `ArrayLit` 才通。
- **不放宽**：无类型且非空字面量的 store 字段仍按只读 view-data 跳过，写它继续报 `undeclared model field`（负控用例钉住）。
- **回归**：`plan116_store_import` **5/5**；`ace-core` conformance **927 passed / 5 failed**（同一 5 项既有红，+2 = 本轮新用例）。
- **真实语料效果**：`PKG_CLOSURE 030` 由 `on Init assigns undeclared model field playlist` → **`source.lex: module app::controls: unknown character '$'`**（即 R-03），说明 store 导入 / 字段内联 / store 自身写这条链在真源上已通。`PKG_CLOSURE 020` 仍在 `app` 项首回退（R-05）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 5 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 174c6646b | next: work/T-02（R-03）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-03 词法/文法半闭合（`$0` 事件实参占位）+ R-03b 新开 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 174c6646b` | code_commit: `auto-lang e528fcb53`（`auto-ui` 本轮未改） | task_ids: T-02 | evidence: `plan116_view_event_arg` 用例（4 例）

- **先判语义再改文法**：确认 AGE 视图回调的实参本来就是**宿主通道**（`age-event-binding` 注释与投影均丢弃实参、载荷由宿主供），所以 `$0` 不需要新求值语义，只缺**词法准入**——这决定了改动只在 token 表 + 两处实参位，而不进 resolve/lowering。
- **改动**：新增 `event-index-tok` 字面 token（`$0`，两面）；`age-event-arg` 增 `alt`（组件面）；新增 `age-child-event-payload`（`$event` / `$0` 两臂）供 `age-child-event-binding`（包面）使用。两面 grammar id 具名重基线（`age-component 860c39dc…→d390e581…`、`age-package b2a852c2…→aa593326…`），其余 13 邻居未变。
- **回归**：`plan116_view_event_arg` **4/4**（两面 parse 正例、handler 体 `$0` 负控、`child-event-site` 缺口钉住）；`plan116_` 全部 **15/15**；`ace-core` conformance **931 passed / 5 failed**（同一 5 项既有红，+4 = 本轮新用例）。
- **真实语料效果**：030 的 `controls`/`viewport` 不再报 `unknown character '$'`；`PKG_CLOSURE 030` 由 R-03 前进到 **R-02（`use.web` in app::playlist）**。
- **R-03b 新开（语义半）**：`video`/`progress` 是受控宿主元素而非声明的子 widget，包面却把 `.Msg($0)` 投影为 `ChildEvent`，语义层因此报 `source.age.child-event-site`。宿主元素上的 `$0` 应等价于裸 `.Msg`。已用 `p116_host_element_event_arg_is_a_named_gap` 钉住当前具名拒绝。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 6 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: e528fcb53 | next: work/T-02（R-02）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-10/R-11 闭合（视图 if 条件面 + 包面作者实参回调） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang e528fcb53` | code_commit: `auto-lang f59821dec`（`auto-ui` 本轮未改） | task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/r02-useweb-20261124/`（f1..k6 最小复现）、`plan116_view_if_cond` 用例

- **定位法**：R-02（`use.web`）开工前先确认它是不是唯一余量——把 `playlist.at` 的该行去掉后仍 `expected fn, found widget`，说明后面的缺口被它挡住了。于是用**删构造**法（e1..e4）+ 最小件（f1..k6）逐层二分，把 030/playlist 的余量逼到两条：①`if item.rel_dir == g {`（视图 if 条件的裸 ident 操作数）；②`onclick: .SelectIndex(i)`（包面作者实参回调）。
- **R-10（`age-view-if`）**：条件从裸 `pratt` 改走 `if-cond`（handler 面一直如此）——裸 pratt 把 ident 后的 `{` 当结构字面量吞掉整个分支体，于是整项在 `widget` 处回退。`k5`/`i3` 由拒转 OK。
- **R-11（`age-entry-value`）**：包面在 `$event`/`$0` 占位臂**之后**增通用 `age-event-binding` 臂——作者实参投影为 self 方法调用、实参保留（组件面既有语义）；占位形仍先匹配（回归里专门钉住这条优先级）。
- **回归**：`plan116_view_if_cond` **3/3**；`plan116_` 全 **18/18**；`ace-core` conformance **934 passed / 5 failed**（同一 5 项既有红，+3 = 本轮新用例）；两面 grammar id 再次具名重基线（`age-component d390e581…→cbb9b3bb…`、`age-package aa593326…→33362f8e…`）。
- **效果**：030/playlist（去掉仍不支持的 `use.web` 行）现在整项解析通过；`PKG_CLOSURE 030` 仍停在 **R-02**（该 import 语句本身），020 仍 R-05。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 7 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: f59821dec | next: work/T-02（R-02）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-02 闭合（`use.web component` 导入 + 宿主元素准入）；R-12 新开 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang f59821dec` | code_commit: `auto-lang 979cd3427`（`auto-ui` 本轮未改） | task_ids: T-02 | evidence: `plan116_web_component` 用例（3 例）

- **先读语料自带的设计**：030 的注释把两端的差别写死了——Vue 端渲染隐藏的 `<input type="file">`，**VM 端该组件不渲染**（`size: 0` 占位、`onready` 从不触发、`local_pick_ready` 恒 false、按钮走诚实降级）。所以 AV 面不需要"渲染 web 组件"，只需要接纳 import 并把该名字的元素当宿主元素。这也避免了为 AV 造一个假组件。
- **改动**：新增 `age-use-web-item`（`use.web component <Name> from "<path>"`，仅 age-package，排在 `use.rs`/`use.c` 臂之前）；`web`/`component` 两个词不是通配——`use.web widget` 仍具名拒（负控）。
- **元素侧零改动**：先写了"元素是否被准入"的用例，结果最小 2 单元包（store + 带 `FilePicker { … }` 的消费者）**直接编译通过**——说明元素早已按宿主元素准入，本轮不需要动视图投影。
- **回归**：`plan116_web_component` **3/3**；`ace-core` conformance **937 passed / 5 failed**（同一 5 项既有红，+3 = 本轮新用例）。
- **grammar 影响面**：只有 age-package 漂移（`33362f8e…→57daa4a6…`）；age-component 与 13 个邻居**逐字节不变**——这验证了规则的 profile 门控是收窄的。
- **真实语料效果**：`PKG_CLOSURE 030` 越过 `use.web`，前进到 **R-12**（`package view cannot observe bracket list model field 'st_groups'`，即内联 store 的 `groups` 在视图里被 `for` 迭代）；020 仍 R-05。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 8 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 979cd3427 | next: work/T-02（R-12）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-06 闭合（显式空参数表视图回调）+ R-12 锐化并钉住 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 979cd3427` | code_commit: `auto-lang 563ee47de`（`auto-ui` 本轮未改） | task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/{r12-list-view-20261124,r06-empty-args-20261124}/`、`plan116_store_list_view` / `plan116_view_event_arg` 用例

- **R-06（`age-event-binding-args-empty`）**：020 的写法是 `onseek: .SeekFraction()`——**显式空参数表**，与 030 的 `($0)` 同义（不写作者实参=宿主供载荷）。文法增空参臂（两面同开，镜像 118 的 handler 空参数形态）；投影侧把"零作者实参"落成**裸消息引用**而不是零实参方法调用——后者会与消息载荷 arity 相撞。020/controls 由此越过第 148 行。
- **R-12 锐化（未闭合，已钉住）**：先按"store 内联丢失字段信息"假设去查，被最小复现否掉——**widget 自己的 `[]str` 字段同样被拒**；而同一视图循环换成裸 `List` 即通过（对照用例）。所以缺口的形状是"**拼写** `[]T` 未接入视图循环的列表观测通道"，不是 store、也不是列表观测本身。拒绝点在 `FieldBinding::package_field` 的 `[` 前缀守卫；试给 `model_list_type` 增加 `[]T` 分支不改变该路径（视图循环的 iter 仍走 package_field），故不纳入本轮改动（已回退，不留半成品）。
- **回归**：`plan116_` 全 **24/24**（新增 R-06 正例 + R-12 钉住/对照两例）；`ace-core` conformance **940 passed / 5 failed**（同一 5 项既有红，+3 = 本轮新用例）；两面 grammar id 具名重基线（`age-component cbb9b3bb…→9c705b7d…`、`age-package 57daa4a6…→2c7c971e…`）。
- **真实语料**：`PKG_UNIT 020/controls` 越过 `)` 错误（下一处是逐单元预期的 `.store` 限制）；`PKG_CLOSURE 030` 仍 R-12、`020` 仍 R-05。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 9 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 563ee47de | next: work/T-02（R-12）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-12 根因定位（未闭合）+ R-05 定位（未闭合）；无源代码改动 | outcome: pass（诊断收敛） | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 563ee47de` | code_commit: `auto-lang 42a52c2ab`（仅测试/证据；`auto-ui` 未改） | task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/{r12-list-view-20261124,r05-020app-20261124}/`、`plan116_app_init_gap` / `plan116_store_list_view` 用例

- **R-12 回栈实测定根因**：临时 panic + backtrace 证明拒绝来自**视图发射**通道 `ViewScope::with_binding`（`age_package.rs:2241` → `rename` → `package_field`），不是检查通道——所以"给检查通道加列表占位"必然无效（实测如此，已回退）。同时确认列表字段**按设计没有状态函数**（`instance_states` 只铸内建类型），故裸 `List` 只是没被 `[` 守卫拦下、会在函数解析期失败：两种拼写在发射期都缺列表访问器。收窄守卫的尝试也回退（只把错误换成 `unknown function __age_state_*`）。
- **R-05 定位**：`.Init` 的触发形是**裸名赋值 + 跨行字符串**（`pins = pins + "…⏎"`）。已排除字符串内容、`var` 声明、`.store` 绑定，并用插桩证明 `unbracketed expression cannot continue across a newline` 守卫**未命中**——真因仍在行敏感的赋值/表达式面。最小复现 + 字段赋值对照已落 `plan116_app_init_gap`。
- **不留半成品**：本轮两处尝试（检查通道占位、收窄 `[` 守卫）全部回退，提交里只有测试与证据。`ace-core` conformance **942 passed / 5 failed**（同一 5 项既有红，+2 = 本轮钉住用例）。
- **下一轮入口**：R-12 需给列表字段一条运行时观测通道（状态函数返回列表 / 视图作用域读 model 二选一）；R-05 用 `plan116_app_init_gap` 从"裸名赋值面为何对跨行 token 行敏感"切。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 10 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 42a52c2ab | next: work/T-02（R-12 通道 / R-05）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-03b 闭合（宿主元素事件实参=宿主回调） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 42a52c2ab` | code_commit: `auto-lang 7d579aab4`（`auto-ui` 未改） | task_ids: T-02 | evidence: `plan116_view_event_arg` 用例（翻转项）、`plan-artifacts/plan-116/probes/r03b-20261124/`

- **分界线用标签大小写**：AGE 语料里声明的子 widget 一律 CamelCase（`FilePicker`/`Playlist`），受控宿主元素一律小写（`video`/`progress`）。投影据此把**小写标签**上的 `ChildEvent` 改投影为裸消息引用——即"载荷由宿主供给"，与裸 `.Msg` 同义；CamelCase 标签仍走子 widget 事件（既有语义不动）。
- **不加宽**：没有放宽 `child-event-site` 检查本身，只是把"宿主元素上的占位实参"在投影期归到正确的事件类；错误仍对真正的子 widget 误用保留。
- **回归**：`plan116_` 全 **26/26**（R-03b 由钉住翻转为正例）；`ace-core` conformance **942 passed / 5 failed**（同一 5 项既有红）。无文法改动 → 无 grammar id 重基线。
- **真实语料**：030 不再停在 `child-event-site`；其闭包现**只剩 R-12**（`package view cannot observe bracket list model field 'st_groups'`）。020 仍 R-05。
- **R-05 本轮无进展**（尝试在 Auto 侧解析器定位 pratt 行敏感的续行门，未落地即收手，未留半成品）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 11 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 7d579aab4 | next: work/T-02（R-12）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-12 三次实验（均回退）+ 关键定位：第二条视图发射（live_view）是拦路者 | outcome: pass（诊断；无源码改动） | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 7d579aab4` | code_commit: -（实验全部回退，树干净） | task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/r12b-20261124/`

- **实验一（检查通道列表占位）**：只影响 `view_check_loop_sources`，而失败发生在发射通道 → 无效。
- **实验二（列表状态访问器）**：在 `compile_age_component` 的状态函数环里为列表字段补访问器（返回 `List<T>`，不进 `instance_states`），并放开 `[` 守卫 + 让 `model_list_type` 认 `[]T`——实测仍报 `unknown function __age_state_0_groups`，说明**包路径并不使用该处发射的状态函数**；已回退。
- **实验三（决定性的阅读）**：`widget_runtime::add_model` 的绑定是
  `model_param.map_or_else(|| state_at(...), |m| runtime_at(...))`，而
  `runtime_model_param` 只要求 `!fields.is_empty()`——**包运行时视图本来就按 model 读字段，列表天然可读**。真正拦路的是 `live_view::add_widget_views` 这**第二条**视图发射（子 widget 渲染，走 `state_at` 状态通道；列表字段按设计无状态函数）。
- **结论（下一轮入口）**：先确认包路径 `__age_state_*` 的发射归属（`compile_age_component` 对包单元是否运行、`state_functions_present` 在 `bound.origins` 找 `_at` 名），再二选一：给列表字段铸访问器（走状态通道）或让 live_view 也用 model 绑定（与运行时一致）。三处实验都已回退，工作树干净，`plan116_store_list_view` 仍钉住边界。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 12 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: -(无源码改动) | next: work/T-02（R-12）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-12 闭合（动态列表字段的状态访问器）+ R-13 新开 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 7d579aab4` | code_commit: `auto-lang bcc955fae`（`auto-ui` 未改） | task_ids: T-02 | evidence: `plan116_store_list_view`（翻转正例）、`plan-artifacts/plan-116/probes/r12b-20261124/`

- **真因（前两轮诊断的落点）**：包前门 `cst/frontdoor.rs` 在发射 `__age_state_*` 时对**所有** `[` 开头字段 `continue`；而子 widget 视图由 `ace_av::evaluate_widget_view` 以 `widget_view_fn_name_at(node, instance)` + **只传 inputs** 求值（状态通道），列表字段没有访问器 → 循环无通道可调 → 语义层报"不能观察"。
- **改法（两处，最小）**：① 动态 `[]T` 也发访问器（定长 `[N]T` 仍不发，`package_field` 守卫也只拦定长）；② `model_type` 对"动态列表拼写 + **空字面量**初值"取包面动态缺省（裸 `List` → `List(Dyn)`）——声明型 `List<T>` 与空字面量推出的 `List(Dyn)` 会在模型构造与循环处双报 `expected list, found list`，这是本轮第二个真因。
- **验证**：`plan116_` 全 **26/26**（R-12 由钉住翻正例）；`ace-core` conformance **942 passed / 5 failed**（同一 5 项既有红）；**030 闭包越过该阻**，前进到 R-13（`unknown module stylekit.styles`）。020 仍 R-05。
- **R-13 新开**：`playlist.at` 的 `use stylekit.styles: caption_text` 引用的模块不在包输入里；需确认供给方（宿主 stdlib 单元 / 计划侧 / 语言侧），并与 020 的 `use themes.themes` 一并核对。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 13 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: bcc955fae | next: work/T-02（R-13 / R-05）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-13 定位（pac 依赖在包面缺消费路径）+ 新探针 | outcome: pass（诊断） | worktree_path: `D:/autostack/.wt/ui-116/auto-ui`（`plan-116-dev`） | base_commit: `auto-ui 70a6a424` / `auto-lang bcc955fae` | code_commit: `auto-ui f3af2f07`（探针；`auto-lang` 本轮未改） | task_ids: T-02 | evidence: `plan116_t01_package_closure_with_pac_deps` 输出

- **先证伪"用 prep 补依赖"**：`ace_source_prep` 确实能把 `use stylekit.styles` 内联成 style 常量，但它同时把 store 内联进**每个**单元（`PKG_PREP_SNIPPET` 实测：每个消费者单元都带一份 `store PlayerStore { … }`）、并把 `[]` 改写成 `List<Str>.new()`——那是 **lane 形态**，用于包编译立刻变成重复 store。该方向已回退，未留改动。
- **再证"给包单元"部分可行**：新探针 `plan116_t01_package_closure_with_pac_deps` 把 `pac.at` 声明的 dep 根下 `.at` 作为独立包单元加入（排除 `pac.at`/`package.at` 元数据）：`stylekit.styles` 解析通过，`themes.themes` 报 `` `pub` is not part of this source profile``（`themes.at` 是按 packages 面写的，age-package 单元面收不了）。
- **结论（下一轮入口）**：pac 依赖在包面缺一条消费路径，二选一——(a) 给 style/theme 包补包面模块形态；(b) 加"包面 prep"（只内联 style/theme 导入、**不**内联 store）。后者更小且与 prep 既有语义同族。
- **回归/门禁**：`plan116_t01_probe` 5/5（含新探针）；`auto-lang` 源码未改（conformance 沿用上轮 942/5）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 14 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-ui | commit: f3af2f07 | next: work/T-02（R-13 方案 b / R-05）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-13 闭合（包面依赖 prep）+ R-14 新开 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-ui`（`plan-116-dev`） | base_commit: `auto-ui f3af2f07` / `auto-lang bcc955fae` | code_commit: `auto-ui 85811b6b`（`auto-lang` 未改） | task_ids: T-02 | evidence: `plan116_t01_package_closure_prepped` 输出

- **实现（auto-ui 侧）**：`prepare_package_source(project_root, src)`——pac `dep` 的 `use <dep>.<module>: <成员>` 行**等长空白化**，成员里能取到 style 字面量的追加为包面本就支持的 `style NAME = "…"` 项；store/helper/record **一律不内联**。配套 `project_root_of`（向上找 `pac.at`）。接线到产品多单元构建 `front_package_units`。
- **为何不复用 lane prep**：`prepare_component_source` 会把 store 内联进**每个**单元并把 `[]` 改写成 `List<Str>.new()`——包编译立刻重复 store（上一轮实测，已回退）。包面需要的是"只动导入面"的窄版本。
- **诊断**：新增 `plan116_t01_package_closure_prepped`（prep 后的单元编译闭包）。030 由 `unknown module stylekit.styles` 前进到 **R-14**（`unknown function fmt_clock`：store 顶层 helper 在消费单元不可见）；020 仍 R-05。
- **门禁**：`plan116_t01_probe` 5/5；`auto-ui-runtime --lib` **2553 passed / 30 failed**——30 个全部落在**未触碰**的环境敏感模块（clipboard / native_dock / iced renderer / accessibility / terminal pixels），改动路径内无红；该 30 项是否基线既有尚未在本轮核对（T-04/合并门禁需补基线对照）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 15 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-ui | commit: 85811b6b | next: work/T-02（R-14）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-14 闭合（store 顶层 helper 随导入带到消费单元）+ R-15 新开 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-ui`（`plan-116-dev`） | base_commit: `auto-ui 85811b6b` / `auto-lang bcc955fae` | code_commit: `auto-ui f4866903`（`auto-lang` 未改） | task_ids: T-02 | evidence: `plan116_t01_package_closure_prepped` 输出

- **R-14**：`prepare_package_source` 现在跟随 `use <unit>: <Store>`——当目标单元确以 `store <Store> {` 声明时，把它顶层 `fn` 追加到消费单元（同名跳过）。包面按模块编译、各持一份合法；helper 是模块级纯函数（`fmt_clock`），不引用 model。030 由此越过 `unknown function fmt_clock`。
- **R-15 新开**：下一阻是 `unknown function std::age_math.floor`。查证：`math` 解析到 `std::age_math`（只有 sin/cos/atan2/sqrt），`std/math.at` 只有 `square`/`cube`——`math.floor` 是 VM/TS 内建，checked AGE 面没有。尝试在 `stdlib/ace/age/math.at` 写纯 Auto `floor` **失败并已回退**：文法 `num-ty-word` 的 profile 表不含 `age-package`，`.to(float)` 被判 `expected ',' or ')'`——即该面写不出 int→float 转换。
- **纪律**：失败的 stdlib 改动已 `git checkout` 复原，共享 stdlib 未留半成品（否则任何注入 `std::age_math` 的编译都会红）。
- **门禁**：`plan116_t01_probe` 5/5（含 prepped 闭包探针）；`auto-lang` 源码未改。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 16 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-ui | commit: f4866903 | next: work/T-02（R-15）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-15 三条路探完（均回退，未采纳） | outcome: pass（诊断；无源码改动） | worktree_path: `D:/autostack/.wt/ui-116/{auto-lang,auto-ui}` | base_commit: `auto-lang bcc955fae` / `auto-ui f4866903` | code_commit: -（实验全部回退，树干净） | task_ids: T-02 | evidence: `plan116_t01_package_closure_prepped` 输出（基线 = `unknown function std::age_math.floor`）

- **① 纯 Auto `floor`**：`stdlib/ace/age/math.at` 里的 `floor` 需要 `float→int→float` 两步，但 `.to(T)` 的 age-package 臂只收 `int`（`num-ty-word` 的 profile 表不含该面），`.to(float)` 直接 `expected ',' or ')'`。
- **② 扩文法 + stdlib**：新增 `age-to-target-word`（int/float/f32）后 `floor` 能解析，但**同时** `app::playlist` 报 `unknown type 'g'`（span 落在 `text g` 的循环变量上）。
- **③ 隔离**：只改文法（不加 stdlib floor）→ 回到基线 `unknown function std::age_math.floor`，干净。故 ② 的串扰只在"文法扩面 + stdlib 新增 floor"同现时出现，机制未明；改文法会波及**所有** AGE 单元，不做无解释落盘。
- **纪律**：两处改动 `git checkout` 全部复原（含共享 stdlib——上一轮已吃过"坏 stdlib 会让所有注入它的编译全红"的教训）。
- **下一轮入口**：给 checked 面加 `floor` 内建/接枝（与 `graft_package_integer_parse` 同族，不动文法），或先查清 ② 的串扰机制。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 17 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-lang,auto-ui} | commit: -（无源码改动） | next: work/T-02（R-15 内建路线）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-15 闭合（纯 Auto `floor`）+ R-16 新开；并纠正 round-16 的误判 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang bcc955fae` | code_commit: `auto-lang 2c3365fc1`（`auto-ui` 未改） | task_ids: T-02 | evidence: `plan116_t01_package_closure_prepped`、`ace-core` conformance 942/5

- **R-15 的解法换了一条完全不同的路**：前两轮都卡在"需要 int→float 转换"。改用**纯 float 运算**——按二进制位累加出 ≤ x 的最大整数（float32 尾数界定循环次数），负数 `-floor(-x)` 并对非整数退一。没有转换、没有文法改动，只加一个 stdlib 函数。
- **纠正 round-16 的判断**：当时把 `unknown type 'g'` 记成"文法扩面 × stdlib 的串扰"。本轮在**不改文法**的纯 Auto 实现下同样出现该错误——说明它只是 floor 之后的**下一处真实缺口**；round-16 的"只改文法"隔离实验因为 floor 还没就绪，根本走不到那里。已在 §10 注明纠正。
- **门禁**：`ace-core` conformance **942 passed / 5 failed**（同一 5 项既有红，stdlib 改动无新增红）；030 由 `std::age_math.floor` 前进到 **R-16**（`unknown type 'g'`，`text g` 处循环变量被按类型解析）；020 仍 R-05。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 18 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 2c3365fc1 | next: work/T-02（R-16）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-17 闭合（无类型空列表字段 → List(Dyn)）+ R-18/R-19 新开 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 11135f79c` | code_commit: `auto-lang 4ae346563`（`auto-ui` 未改） | task_ids: T-02 | evidence: `plan116_t01_probe` 5/5、`ace-core` conformance 942/5

- **R-17 根因**：store 投影给无类型空列表字段（`var playlist = []`）合成 `"List"` 拼写，而 `model_type` 把它解释成**旧拼写 `List<str>`**——030 的 handler 对每个条目读 `item.id`/`item.url` 等成员，于是 `item` 是 `Str`，报"字段访问需要记录值"并连带 i32 上的 `clone`（三条诊断都锚在 store 导入行，所以 span 落到 `use player_store: …` 上）。
- **改法（1 行 + 注释）**：合成**动态**拼写 `"[]"` 而不是 `"List"`，走"动态列表 + 空字面量"分支 → `List(Dyn)`；与空字面量自身推断一致，也正是 JSON 记录条目需要的类型。
- **验证**：`ace-core` conformance **942/5**（无新增红）、`plan116_t01_probe` 5/5；030 越过 Str/clone 三连，露出两个新的、互相独立的视图面缺口：R-18（`icon (…, state: .store.show_playlist)` 的 bool 属性被当 FStr 插值）、R-19（条件样式分支里 `self` 越界）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 20 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 4ae346563 | next: work/T-02（R-18 / R-19）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-16 闭合（文本叶标签的 ctor 误解析还原）+ R-17 新开 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 2c3365fc1` | code_commit: `auto-lang 11135f79c`（`auto-ui` 未改） | task_ids: T-02 | evidence: `plan116_t01_probe` 5/5、`ace-core` conformance 942/5

- **定位**：临时在 `Binding::type_name` 插桩 + backtrace 拿到调用链，落点是 `ExprKind::CtorNamed`——即 `text g { … }` 里的 `g {` 被解析成记录构造，`g` 于是以**类型名**进绑定。与 R-10 同族的问题（跟 `{` 相邻的表达式位），但这次在文本叶标签位。
- **为何不改文法**：age-component 面本就用"仅具名字段的构造"回避该竞争（`condition-ctor`），但把它套到 age-package 会把 `text g { style: … }` 继续吞（属性体本身就是具名字段），而改共享 pratt 表波及所有 AGE 单元。改在**投影**还原作者形状（标签 = 构造名，字段 = 元素属性项）——影响面仅限"此前只会报错"的情形。
- **验证**：`ace-core` conformance **942/5**（无新增红）；`plan116_t01_probe` 5/5；030 越过 `unknown type g`，新阻是 `app::app` 的 `Str` 字段访问 + i32 `clone`（同一合成 span `13:1`），记 **R-17**。
- **纪律**：本轮中途的插桩（`binding.rs`）与两处文法试探（`age-text-item`/`age-text-props` 改 `condition-expr`）**全部回退**，最终只保留 `cst/project.rs` 的投影还原。

## 10. 待澄清事项

**R-33 裁定（2026-11-25，用户确认方案 (a)）。** 仅在受检 AGE 的两个操作数静态类型均为 `Dyn` 时，对 `==` / `!=` 检查两侧运行时标签。双文本走现有文本内容比较，其余输入走现有整数比较路径并保留类型不匹配诊断。每个操作数按源码顺序求值恰一次。复用 MIR `DynIs` / `DynTake` 及现有文本比较。030 原样源码在 `player_store.at:165` 和 `playlist.at:92` 都依赖该规则。只替换诊断副本的 store 比较后，视图仍在 `EqI32` 陷阱。两个位置都使用带类型的诊断 helper 后，会话读到 14 项。该结果用于定位，不计入原样验收。按 AC-02 回归文本等值/非等值、整数等值、混合标签诊断、操作数求值次数以及 030 原样真窗播放、暂停、seek、进度和关闭回收。

**B-03 已裁定（2026-11-24，本计划自有工作树内闭合）。** 原 A/B 选择的前提是"`PLAN-117` 正在 `auto-lang` 同一写面上持续改动"，该前提已随 117/118 双仓落主归档而消失；`README.md` 交付表现指示"在 117 后的基线复测，再按残余缺口处理 B-03"。`/goal` 授权的实施树本就含 `auto-lang`（见 §4），故无需再次拍板：**按残余缺口逐项闭合，目标/验收/范围/仓集不变**。若任一缺口经定位后需要改动已冻结的共享语义或超出本计划仓集，再按 §5 停下请示。

复测基线：`auto-lang bced4dd79`（`plan-116-dev`，原 `8a52d7364`）+ `auto-ui e5ce230f`（`plan-116-dev`）。诊断产物：`D:/autostack/plan-artifacts/plan-116/probes/t02-recheck-20261124/`（`pkg-diag-post117.log`、最小复现 `V3/V7/V8`、`U1`、`A/B` 交叉件）。诊断手段：`plan116_t02_parse_one_unit`（`PLAN116_UNIT_FILE=<path>`）。

| ID | 缺口（最小复现） | 归属 | 现状 |
|---|---|---|---|
| R-01 | handler 体 `return`（`V7-bare-return`、`V8-return-value` 均拒） | `ace-core` cst/grammar + `ComponentStmt` | **已闭合**（2026-11-24，`auto-lang 05ee4ff8f` / `auto-ui 70a6a424`）：`age-on-return` 规则 + 三处语句面 alt（两面同开）；早退按结构化控制流下沉（余量进另一侧分支），不为 return 发明带值 AST 节点；循环/try 体具名拒。回归 `plan116_handler_return` 6/6；`020/player_store.at` 由 `expected fn, found store` 转为 **OK**。 |
| R-02 | `use web component <Name> from "<path>"`（`U1-use-web` @`component`） | `ace-core` cst/grammar（包面 import） | **已闭合**（2026-11-24，`auto-lang 979cd3427`）：新增 `age-use-web-item`（仅 age-package，排在 `use.rs`/`use.c` 臂之前）；`web`/`component` 拼写非通配，错误声明词仍具名拒。元素侧无需改动——`FilePicker { … }` 本就按宿主元素准入；最小 2 单元包编译通过。仅 age-package grammar id 漂移（`age-component` 与 13 邻居逐字节不变）。 |
| R-03 | 视图表达式 `$0`（`source.lex: unknown character '$'`） | `ace-core` lexer/cst | **词法/文法半已闭合**（2026-11-24，`auto-lang e528fcb53`）：新增 `event-index-tok` 字面 token，接入 `age-event-arg`（组件面）与新的 `age-child-event-payload` alt（包面）；两面 grammar id 具名重基线。030 不再停在 `unknown character '$'`。**R-03b 新开**：见下。 |
| R-03b | 受控宿主元素上的 `.Msg($0)` 归类（`source.age.child-event-site: '$event' requires an event binding on a declared child widget`） | `age_package`/投影的宿主事件面 | **已闭合**（2026-11-24，`auto-lang 7d579aab4`）：投影按**标签大小写**分界（AGE 子 widget 为 CamelCase、宿主元素小写）——小写标签上的 `ChildEvent` 改投影为裸消息引用（=宿主供载荷，与裸 `.Msg` 同义）。无文法改动、无 grammar id 重基线。030/viewport 不再触发该检查。 |
| R-04a | 跨单元 store 导入（`use player_store: PlayerStore` + `.store.<field>`/`.store.<Msg>()`） | `packages`/`inline_store_decl` | **已闭合**（`auto-lang 78b916591`）：导入链在包面生效；**只写 `on`、无 `msg` 块**的 store（020 形态）按 handler 参数注解补出消息声明（无注解仍具名拒）。回归 `plan116_store_import` 2 正例 + 1 负控。 |
| R-04b | **无类型/动态 store 字段**（`var playlist = []`，030 写它） | `age_component` store 投影 | **已闭合**（2026-11-24，`auto-lang 174c6646b`）：无类型且初值恰为 `[]` 的 store 字段投影为**可变集合字段**（`ty = "List"`，元素型沿用 117 round-20 的 `List(Dyn)` 缺省）；定型判定先于初值投影（无类型初值是 `age-view-data-lit` 原始文本节点，`project_expr_sync` 不承载）。其余无类型形态仍按只读跳过（负控钉住）。回归 `plan116_store_import` 5/5；**真实效果**：030 闭包由 `undeclared model field playlist` 前进到 R-03。 |
| R-05 | 跨行字符串作**二元运算的右操作数**（020 `app.at` `.Init` 四处 `pins = pins + "…⏎"` → 整个 `widget` 项回退 `expected fn, found widget`） | 使用路径：包面 prep（`prepare_package_source`）。语言侧是两套 parser 共有的行敏感规则 | **已闭合（2026-11-24，定位改判；`auto-ui eca72702`，语言侧边界钉住 `auto-lang b75a289cc`）**。上轮记作"裸名赋值 + 跨行字符串"并判 `unbracketed expression cannot continue across a newline` 守卫未命中——两点都不对：字段赋值与 `let` 位同样被拒，而 `pins = "…⏎"` 通过；真正拦下的是**运行时不带诊断文本的锚点检查**（`syntax_runtime::parse` 的 `consume()`：运算符后的右操作数首个 token 必须落在运算符所在行），跨行 token 的 `line` 按 PLAN-927 取结束行是为与旧 parser 逐字节对齐的冻结决定，`parser.rs` 的 anchored primary 是同一条判定。不改共享 parser 规则（属语言 owner 裁定）；包面 prep 给这类右操作数加一对括号（括号内不设锚点，语义中性，只在今天必然解析失败的输入上触发）。回归：`plan116_app_init_gap` 2 例（`plan116_` 全 33/33）、prep 单测 2 例（13 形逐字比对 + 真实 4 处）；真实语料红/绿对照成立。**上游观察**：锚点检查对跨行 token 按起始行判更符合规则本意（换行在 token 内部，表达式并未续写），留给语言 owner。 |
| R-12 | 包面视图**观察括号列表 model 字段**（`var groups []str = []` → `for g in .store.groups`） | `age_component`/`frontdoor` 状态访问器 | **已闭合**（2026-11-24，`auto-lang bcc955fae`）：包前门原本对**所有** `[` 开头字段跳过 `__age_state_*` 访问器发射，而子 widget 视图由 `evaluate_widget_view` 只传 inputs（状态通道）求值——循环因此无通道可调。改为：动态 `[]T` 也发访问器（定长 `[N]T` 仍不发/仍拒）；`model_type` 对"动态列表拼写 + 空字面量初值"取包面动态缺省（裸 `List` → `List(Dyn)`），与空字面量自身推断一致（否则 `expected list, found list`）。回归翻转成正例；030 闭包越过该阻。 |
| R-13 | 包面 `use stylekit.styles: <name>`（030 `playlist.at` → `unknown module stylekit.styles`） | 包闭包的依赖包消费路径（auto-ui 侧） | **已闭合**（2026-11-24，`auto-ui 85811b6b`）：新增**包面 prep** `ace_source_prep::prepare_package_source`——pac `dep` 的样式导入落成本地 `style NAME = "…"` 项并等长空白化导入行；**不**内联 store/helper/record（lane prep 会内联 store，用于包编译即重复 store）。配套 `project_root_of`（向上找 `pac.at`）与产品侧接线（`front_package_units`）。诊断探针 `plan116_t01_package_closure_prepped` 证明 030 越过该阻。 |
| R-14 | 跨单元 store 内联后其**顶层 helper** 不可见（030 `unknown function fmt_clock`） | 包面 prep（`prepare_package_source`） | **已闭合**（2026-11-24，`auto-ui f4866903`）：`use <unit>: <Store>` 且该单元确声明此 store 时，把它顶层的 `fn` 一并带到消费单元（本单元已定义同名则跳过）。包面按模块编译、各持一份合法；helper 是模块级纯函数、不引用 model。 |
| R-15 | checked AGE 面缺 `math.floor`（030 `unknown function std::age_math.floor`） | `stdlib/ace/age/math.at` | **已闭合**（2026-11-24，`auto-lang 2c3365fc1`）：在 AGE math 模块用**纯 float 运算**实现 `floor`——按二进制位累加出 ≤ x 的最大整数（float32 尾数界定循环），负数按 `-floor(-x)` 并对非整数退一（floor 向负无穷，与内建同语义）。**不需要 int→float 转换**（该面`.to(float)` 不受理），也不动文法。030 由 `unknown function std::age_math.floor` 前进到 R-16。 |
| R-16 | `text g { … }` 的标签被当构造字面量（030 `unknown type 'g'`） | `cst/project` 文本叶投影 | **已闭合**（2026-11-24，`auto-lang 11135f79c`）：age-package 面把"裸 ident + `{`"解析成记录构造，`text g { style: … }` 于是成为标签 `g { … }`、`g` 进绑定期被当类型名。文法层属该面的形状竞争（age-component 只用"字段具名"的构造回避），改共享 pratt 表波及面太大；改在**投影**还原作者形状：标签投影成"仅具名字段"的 `CtorNamed` 时，取构造名作标签、字段回填为元素属性项。这些情形此前只会报错，故不影响既有通路。 |
| R-17 | 无类型空列表字段被定型成 `List<str>`（030 `field access … found Str` + i32 `clone`） | `cst/project` store 字段定型 | **已闭合**（2026-11-24，`auto-lang 4ae346563`）：store 投影为无类型空列表字段合成 `"List"` 拼写，而 `model_type` 把它当**旧拼写 `List<str>`**——于是 `item.id` 之类成员访问撞上 `Str`，并连带 i32 上的 `clone` 报错（三条诊断同锚在 store 导入行）。改为合成**动态**拼写 `"[]"`，走"动态列表 + 空字面量"分支 → `List(Dyn)`（与空字面量自身推断一致，也是 JSON 记录条目所需）。 |
| R-18 | 布尔属性的值被 FStr 包住（030 `app::app:98:68` `state:`、`app::viewport:58:29` `paused:` → `FStr interpolation … found bool`） | 视图属性发射（`age_package/live_view`） | **已闭合**（2026-11-24，`auto-lang 46650fc58`）：真因在**发射通道** `live_view::entry`——布尔属性只按键表（`open`/`disabled`/`active`/`checked`）识别，其余非字面量属性值一律 `display()`=`__fstr(value)`，而 `__fstr` 只收 `Str`/`int`/`float`（上轮怀疑的"第二条包装路径"即此；检查通道的键分类不是成因）。布尔判定增**类型形状**臂（布尔字面量、比较/逻辑运算、取反、`bool` model 字段读），命中后与键表属性同一发射（`if 值 { "true" } else { "false" }`）。类型不可由形状判定的值仍保留显示通道的具名拒绝；文本位的布尔值不受影响（负控）。回归 `plan116_bool_property` 4/4（发射形状断言）。 |
| R-19 | 条件样式值里的 `.store.*` 未被重写（030 `app::playlist:95:58` → `no local named self in scope`） | `rewrite_store_view_items` 的 Entry 分支 | **已闭合**（2026-11-24，`auto-lang 2cc998b4b`）：store 内联已重写文本叶/元素标签/循环/`Expr`/`Lambda`，但 `ComponentEntryValue::If`（条件样式）与 `ClassList` 整段跳过——`.store.current_id` 原样进发射代码，落到无 `self` 绑定的隐藏函数。Entry 分支现重写条件、两支、每个 else-if 链臂与条件类名列表的每一部分。 |
| R-20 | 顶层 helper 的 `str` **结果位**返回 owned 拼接（030 `fmt_clock` 的 `return mm_str + ":" + ss_str`，五个模块 `expected str, found Str`） | 使用路径：包面 prep（`prepare_package_source`） | **已闭合**（2026-11-24，`auto-ui 91cce380`；语言侧边界钉住 `auto-lang 7521ac4cb`）：受检包面把结果位 `str` 当**借用**结果，`verify.borrow-escape` 拒绝它返回 owned 临时值——这是内存安全规则（资源规划对 owned 文本有真实释放计划），**不放宽**（两次放宽试验到这道门即撤回）。VM/TS 语料的拼写是"返回位 `str` = owned"，与 `type-representation.md` 的 a2r 映射一致；`language-parity.md` 则记 AV 语言"结果位保留借用"。语言级规则属语言 owner 裁定，本计划不替它定。冻结输入不改源，由包面 prep 把列 0 的 `fn`/`pub fn` 结果词 `str` **等长**归一为 `Str`（本单元自己的与随 store 搬来的 helper 同等处理）。同时去掉 prep 在"无 pac 依赖"时的提前返回（它使 R-14 的 helper 搬运依赖样式依赖在位；对现有语料是空操作）。**效果：030 原样多单元包闭包整包编译通过**（`PKG_PREPPED_CLOSURE 030: OK components=4`）。 |
| R-21 | `text { "<label>" }`——标签字面量写在花括号里的文本叶简写（020 `app.at` mini 视图四个按钮的图标文案 → 整个 `widget` 项回退） | `ace-core` 视图文法 + `cst/project` 文本叶投影 | **已闭合**（2026-11-24，`auto-lang 17e04e4f3`）：视图文法五种 `text` 形态都不收这一形（`age-text-item` 要求花括号体为空，其余要求标签在花括号之前）。新增 `age-text-literal-body` 臂（两面同开，置于 `age-text-item` 之前），投影把字面量解码为文本叶——与 `text "<label>" { }` 同义、同一发射。花括号里另有属性行的形不在本臂（负控）。回归 `plan116_text_literal_body` 4/4；conformance 953/5；两面 grammar id 具名重基线，其余 13 profile 不变。T-01 怀疑过的具名视图 `view mini` 与 `design` 块经二分排除。**效果：020 与 030 的原样包闭包均整包编译通过。** |
| R-22 | store 单元内的**限定自调用** `PlayerStore.SelectIndex(0)` 不被内联展开（030 `open failed: handler Init carries a body outside the checked script domain`） | `ace-core` store 内联（`inline_store_decl`） | **已闭合**（2026-11-24，`auto-lang 69ab60d03`）。外层诊断来自非 live 的回退车道，真因是 live 包被静默降级：`cannot emit a checked widget transition for handler Init`——内联只认 `store.<Msg>(…)`，限定形留在调用方 handler 里，`body_foreign` 不复位。内联前把"接收者是本 store 名字"的调用归一成 `store` 接收者（store 自身与消费方的 handler 同等），其它接收者不动、未知调用仍具名拒。020 有 10 处、030 有 6 处，023 的消费方写 `AuthStore.Init()`。判据：两种拼写经 live 过渡真跑出 `count 1 index 0`（含实参引用 store 字段）+ 负控。 |
| R-23 | 原生文件对话框 `dialog_open(filter)` 与 `file_basename(p)` 在受检 AGE 面不存在（030 `unknown function dialog_open`） | auto-ui 包面 prep（使用路径）；受检宿主效应面（语言 owner，未做） | **已闭合（按 VM 合同降级，路线改判；2026-11-25，`auto-ui 2207806c`）**。两者位于 store 的 `.LocalPick`（VM 本地播放分支）。包面 prep 在内存态改写、冻结源不动：`dialog_open(…)` → `""`——VM 合同对"宿主没有这个能力"的回答就是空串，调用方当取消，030 的 handler 随即什么都不做（它自己的注释："诚实降级分支，不做假动作"）；`file_basename(…)` → 注入的纯 Auto 实现 `__p116_file_basename`（路径最后一段），随 store 的 helper 带到消费单元。注释行与字符串字面量不动。**效果**：030 原样包闭包首次整包编译通过（components=4）。**具名缺口（留给复审/用户否决）**：AV 面上"打开本地视频文件"按钮等于取消，没有对话框；补上它需要新增受检宿主效应（新的共享语言面，PLAN-108 的 Http 当初即由用户裁定）。§1 对 030 的验收重点（播放/暂停、seek、进度、关闭回收）不含本地文件选择。 |
| R-24 | VM 方言 `json.to_value(x)` 不在受检 JSON 值原语封闭集内（020 `unsupported json value primitive json.to_value`） | `ace-core` resolve（`try_resolve_json_value`） | **已闭合**（2026-11-24，`auto-lang 2d6ab2fea`）。受检面上 `Http.get_json` 的结果已在 JSON 值域（`VT::Dyn`），"入域"就是既有的 Dyn coerce：直接返回入域后的实参，不新增原语或符号。元数不对与未知动词仍具名拒。判据 `plan116_json_to_value` 3/3。 |
| R-25 | hook 局部量 `var kept []str = []` 与同拼写 model 字段元素型不一致（020 `mir.list-type: list-push value != element type`） | `ace-core` 投影（hook-local 列表注解） | **已闭合**（2026-11-24，`auto-lang 0cdac4be8`）。model 字段按 R-12 取包面动态缺省 `List(Dyn)`，hook 局部量却是 `List<Str>`；循环变量（Dyn）push 进局部量时 AV 的 MIR 校验拒，前端放过了。包面 hook-local 的"动态列表拼写 + 空字面量初值"改为与 model 字段同律；组件面、非空字面量、定长列表不变。判据：改前复现同一条 MIR 拒绝，改后校验通过并渲染出拷贝长度。 |
| R-26 | 桌面桥 live 包车道没有 HTTP provider（020 `open failed: … no http provider installed in this session lane`） | auto-ui 宿主（`ace_package_bridge` / `ace_node_desktop` 包面车道） | **已闭合**（2026-11-24，`auto-lang 23b0554d1` + `auto-ui fb8145af`）。live 会话新增 `open_with_http_worker`（打开与 `Init` 都在 worker 作用域内等应答；无 worker 照旧 fail-closed）。引擎取宿主 HTTP 车道（`set_http_provider`，桌面桥装载包时安装 `UiHttpProvider`），只改变**确实等应答**的包的路径：挂载在宿主 worker 上执行并只等待它；派发不再阻塞调用线程（worker 上执行、立即返回 `InFlight`，`step` 收完成并发布，失败具名落账）；在途期间不取新事件、不跑定时器；卸载/重挂取消并等 worker，迟到结果不应用；不用 HTTP 的包路径不变，用 HTTP 而无宿主车道的仍 fail-closed。`script_settled` 同时等在途操作。判据：`plan116_av_app_http` 4/4（本地 HTTP 服务：Init 经车道读到后端；不应答走 `catch`；派发不阻塞且经 `step` 发布；等待中关闭即取消、迟到不写回）+ `plan116_av_app_host` 3/3。 |
| R-28 | 真实曲库超过 AV 槽字节预算（原样 020 + `E:\Music` 393 首：`open failed: … live slot data would reach 8492851 bytes, above budget 8388608`） | auto-ui 宿主（`frame_limits`） | **已闭合**（2026-11-25，`auto-ui d9e0216d`）。AV 账本对一条扫描曲目（17 字段、约 750 字节 JSON）记约 21 KB 槽数据：AV 级按条数二分默认预算实测 **21,233 字节/条、线性**；真实 020 包对真实回复实测 300 首可开、350/380/392/393 首均超。8 MiB 是 PLAN-798 的探针默认；桌面宿主的 `frame_limits` 已为真语料上调过步数与墙钟，槽预算按同一先例在宿主侧取 64 MiB（约 3,000 首），**AV 默认不变**。判据：`plan116_av_app_http` `a_library_past_the_probe_default_opens_on_the_desktop_host`（420 首 ≈ 8.9 MB 可开；受控变异回到默认预算即红 `would reach 8915694 bytes`）。**留给语言 owner 的观察**：750 字节载荷记 21 KB 是 AV 的成本模型，更大的曲库仍会撞上限。 |
| R-29 | 包面（checked package lane）不投影受控媒体：`<video>` 被当普通容器，播放引擎从不启动，五个上行与 seek 没有派发路径（原样 020 真窗打开后 `duration`/`current_time` 恒 0） | auto-ui 宿主（`package_view` / `frame` / 包面车道队列） | **已闭合**（2026-11-25，`auto-ui 0f85e0fd`）。此前 B-02 的媒体接线只落在组件面渲染器（`widgets/media.rs`），而原样 020/030 跑在包面车道。① 包面帧把每个 `video` 与可 seek 的 `progress` 的上行登记为受检事件（按元素路径 + 键，归属子组件与实例；handler 载荷须与报告一致，否则装配时具名拒 `ace.desktop.media: … needs one float payload`；媒体绑定不是点击目标）。② 投影：`video` → `View::Video`（下行取自已求值属性），可 seek 的 `progress` → `View::ProgressBar { on_seek }`；报告经 `NodeDesktopMsg::PackageMedia` 进带修订号的队列，按元素与键跨修订号重解析，元素不再绑定该键时拒收并计数，派发到所属子组件、以报告载荷为实参。③ **子 widget 的 absolute 根**直接交给父布局：包面给子 widget 站点套的无样式列包装会让它留在父列的流里，iced 对流内无内容的子节点不给空间——020 视觉隐藏的 1×1 媒体宿主被排成 0×0，空裁剪矩形使 iced 整层跳过、驱动播放的 `prepare` 从不执行（对照：同形结构作为单 widget 包或走组件面均排成 1×1）。④ 脚本 `Send` 的消息若被某媒体元素绑定，按该元素的上行报告投递（与指针拖动进度条同一条路）。判据 `plan116_av_package_media` 4/4 + 三处受控变异（报告不入队 / 恢复站点包装 / 关掉规则各变红）。 |
| R-30 | 播放期间每次上行都发布新帧，按上一帧准备的点击被判过期（首个完整脚本场景里暂停/恢复/换曲三次脚本点击全部 `stale_rejected`） | auto-ui 宿主（包面车道 `step_package_lane`） | **已闭合（仅脚本点击）**（2026-11-25，`auto-ui 0f85e0fd`）。帧携带其事件结构的指纹（键、消息、归属、实例、启用态，按遍历序）；脚本点击按"事件结构未变"核对，只有模型值前进的帧不作废它。**指针点击的修订号纪律不变**（plan114 钉有"过期修订号的点击一律拒收"，含结构未变的重放场景）。判据：`a_scripted_click_survives_a_frame_that_only_moved_the_model_on`（排在媒体报告之后的脚本点击被取用；重放的指针点击仍拒收并计数；受控变异变红）。**留给包面 owner 的观察**：帧率低时，播放中的媒体应用的真实指针点击也可能大面积被判过期（脚本点击与指针点击此前走同一条排队路径，实测 3/3）；是否改为按事件结构核对属合同变更，需其裁定。 |
| R-31 | 换曲后 `onloadedmetadata` 偶发报上一首的时长，旧结束回报也可能派发给新曲 | AutoUI 播放引擎契约与受检宿主媒体绑定 | **非空换源与空源修复均已复审通过**。F-116-04 约束宿主队列中的来源代。F-116-09 约束 libmpv 本身的加载代。第 44 轮真窗重现第 2 首误报 323.22177 秒，第 45 轮旧库重放重现旧 EOF 串源。修复后依次上报 323.22177、316.93332、323.22177、316.93332 秒，切源后的首个时间均为 0 秒，末曲 379.76 秒的自然结束与停播回报另作真窗对照。见 §9 第 38、39、44、45 轮。 |
| R-32 | 把**借用的 `str`** 传给 **owned `Str` 形参**的函数后，同一值再用一次过不了 MIR 校验（030 首版装载：`mir.use-after-move: read of moved slot …_p (call argument)`） | auto-lang 受检面（调用实参的降级规则） | **新开（语言侧潜在缺陷，未修，不阻 030）**。AV 级最小复现：store handler 里 `var p str = .title` 后 `store.Two(p, __helper(p))`，`__helper` 取 owned `Str` 形参 → `read of moved slot __age_s_0_st_title (clone source)`；形参改成借用 `str` 即通过。即借用视图传给 owned 形参时源槽被标成已 move（对 model 字段的视图连字段槽也被标）。源码形状 `LocalPicked(p, file_basename(p))` 是 030 原样自带的。本计划注入的 helper 改取借用形参绕开；修复属语言 owner。复现：`probes/r32-move/probe-store.rs.txt`。 |
| R-33 | 双 `Dyn` 的 `==` / `!=` 将字符串按整数取用，030 的 store 分组和列表过滤陷阱 | AutoLang 受检 AGE 等值表达、AV MIR、JavaScript widget 生成 | 方案 (a) 的双文本分流经原样 030 真窗验收。复审发现的右侧 `if` 值提前求值由 `auto-lang e84bd5568` 修复，AV 和生成 JavaScript 均通过源序回归，见 §9 第 34 轮。 |

| R-27 | 本计划 R-03b 引入的回归：按"标签首字母小写"分界宿主元素，(1) 子 widget 的小写别名 `collection-picker` 丢了子事件载荷通路；(2) `button (onclick: .Msg($0))` 被静默放行，违反 plan114 的负控 | `ace-core` 投影（`collect_view_items`） | **已闭合**（2026-11-24，`auto-lang bacae4f77`）。只对**受控媒体宿主元素** `video`/`progress` 放行（载荷确由桌面宿主供给，auto-ui `widgets/media.rs`）；其余回到既定合同——`$event` 只属于声明的子 widget，别名交给语义层按声明解析，其它元素具名拒 `source.age.child-event-site`。plan114 `declared_child_event_passes_the_authored_payload_to_its_parent` 转绿。**留给复审的设计项**：语言投影里写死了两个宿主标签（与 auto-ui 的受控媒体元素同源）；另一条路是由宿主在包面 prep 里把这两个元素上的 `($0)`/`($event)` 归一成裸消息、语言面完全不认 `$0`（宿主知识留在宿主仓，但多一处文本改写）。 |
| R-06 | 视图**空参回调**（`020/controls.at` `expected expression, found ')'` @148） | `ace-core` cst/grammar（view 属性位） | **已闭合**（2026-11-24，`auto-lang 563ee47de`）：`age-event-binding` 增显式空参数表臂（`age-event-binding-args-empty`，两面同开，镜像 118 的 handler 空参数）；**零作者实参**投影为裸消息引用（宿主供载荷），不是零实参方法调用——否则与消息载荷 arity 相撞。020/controls 越过该行。 |
| R-10 | 视图 `if` 条件取**裸标识符**操作数（`if item.rel_dir == g {`） | `age-view-if` 条件面 | **已闭合**（2026-11-24，`auto-lang f59821dec`）：条件从裸 `pratt` 改走 `if-cond`（与 `age-on-if` 同一条件面）——此前 ident 后的 `{` 被当结构字面量吞掉整个分支体，整项回退。030/playlist 的分组过滤形。 |
| R-11 | 包面视图回调的**作者实参**（`onclick: .SelectIndex(i)`） | `age-entry-value`/`age-event-binding` | **已闭合**（`f59821dec`）：包面 `age-entry-value` 在占位臂之后增通用 `age-event-binding` 臂（`$event`/`$0` 仍先匹配），作者实参投影为 self 方法调用、实参保留（与组件面同语义）。 |
| R-07 | 数值 `.to_string()`（020 `fmt_clock`/`item_count_label`） | `ace-core` resolve | **已闭合**（`78b916591`）：AGE 面数值 `.to_string()` 与既有 `.str()` 同一显示物化节点（`RExprKind::TextDisplay`），不新增语义。**注意**：float 显示格式（`math.floor` 结果 → "3" 还是 "3.0"）须在 T-03 真窗按 020 时钟文案复核。 |

**诊断口径提醒**：`plan116_t01_package_diag_probe` 的 `PKG_UNIT` 行走 `parse_package_source_age(…, store_imports: None)`，**永远**看不到跨单元 store（因此 `.store.*` 在逐单元行里必然报 `model has no field store`）；跨单元导入只能看 `PKG_CLOSURE`。判断 R-04 是否推进须看闭包行，不看逐单元行。

**基线观察（非本计划引入，未修）**：`experimental/ace/aac/syntax/syntax_grammar_data.at` 在计划基线上**已与 `grammars/auto-source.at` 不一致**——`aac1046_grammar_data_identity_binding` 在未改动的 `auto-lang bced4dd79` 上即红（committed 344,941B vs 原始语法重生成 356,995B，约 12KB 漂移）。因 `ace-core` 由语法**源**编译（`cst/frontdoor.rs` `AUTO_SOURCE_GRAMMAR = include_str!(…)`），`auto-ui`/AV 面不依赖该数据文件，故本轮只改语法源与 Rust 侧，**不采纳**整份重生成（否则会静默重冻结全部 13 个 profile id 并引入未复核的上游漂移）。该漂移属 Auto 侧孪生（aac）的数据归属，需其 owner 重生成时一并纳入 `age-on-return`；证据 `plan-artifacts/plan-116/probes/r01-return-20261124/{control-data.posix.log,data-with-return.at}`。

**下一步**：T-02 只余 **R-33（阻 030 的 `Init`，需用户裁定）**——两个动态值用 `==` 比较时受检面一律按整数比较，030 的曲库分组 `g == item.rel_dir`（两侧都是 Dyn）运行时陷阱。建议路线 (a)：两侧都是 Dyn 的 `==`/`!=`，都是文本时按文本比较，否则维持整数比较（现有指令，不新增）；见 §10 R-33。裁定后实施并跑 030 真窗脚本（播放/暂停、seek、进度、关闭回收，真实 `E:\Video`），再进 T-04。不阻 T-03 的未决：**R-31**（换曲后偶发报上一首时长，未复现，媒体契约 owner）、**R-32**（借用值传 owned 形参被标 move，语言 owner）；以及上游观察留给语言 owner / 复审（见 §9 第 23、26、27 轮）：AGE 面结果位的 `str` 应否取 owned；锚点检查对跨行 token 应否按起始行判；`video`/`progress` 的 `$0` 例外应留在语言投影还是改由宿主 prep 归一；AV 槽账本对 750 字节载荷记 21 KB 的成本模型。R-23 的降级（AV 面"打开本地视频文件"等于取消）留作具名缺口，复审可否决。

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-19 闭合（条件样式里的 store 引用）+ R-18 半定位 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`） | base_commit: `auto-lang 4ae346563` | code_commit: `auto-lang 2cc998b4b`（`auto-ui` 未改） | task_ids: T-02 | evidence: `plan116_t01_probe` 5/5、`ace-core` conformance 942/5

- **R-19**：store 内联的重写面漏了 `ComponentEntryValue::If`（条件样式）和 `ClassList`——`.store.current_id` 原样进了发射代码，最终报 `no local named self in scope`。Entry 分支现在覆盖条件、两支、每个 else-if 链臂与条件类名列表。
- **R-18（半定位，未闭合）**：`__fstr` 的参数类型面只收 `Str`/`int`/`float`（`resolve.rs:23558`）；`frontdoor.rs:1727` 把 `text/label/class/style/d/fill/stroke` 在**循环内**归为 `ScopedViewCheck::Text` 并加 `__fstr`。但 030 的两处报错（`state:`、`paused:`）既不在该键表、`paused:` 也不在循环里——说明另有第二条把属性值包成 FStr 的路径，下一轮从"谁给 `paused:` 加 `__fstr`"切入（可直接在 `check_scoped_view_value` 插桩看调用者）。
- **门禁**：`ace-core` conformance **942/5**、`plan116_t01_probe` 5/5。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 21 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 2cc998b4b | next: work/T-02（R-18）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-18 闭合（布尔类型的属性值按布尔分支发射，不走显示）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`）| base_commit: `auto-lang 2cc998b4b` / `auto-ui f4866903` | code_commit: `auto-lang 46650fc58`（`auto-ui` 本轮未改）| task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/r18-fix-20261124/`（`red.log`、`green-2.log`、`atom-text.txt`、`plan116-all.log`、`conformance.log`、`pkg-prepped-post-r18.log`）、`plan116_bool_property` 用例（4 例）

- **上轮遗留的"第二条包装路径"找到了**：不是检查通道，而是**发射通道** `age_package::live_view`——`entry()` 只按键表（`open`/`disabled`/`active`/`checked`）判定布尔属性，其余非字面量属性值一律 `display()` = `__fstr(value)`；`__fstr` 只收 `Str`/`int`/`float`，于是 `state: .store.show_playlist`（循环内）与 `paused: .store.is_playing == false`（循环外）同报 `source.fstr-arg`。
- **红阶段**：最小 2 单元包（store + 消费者，入口 live 根 1 实例）一次复现 030 的三种布尔形（比较、取反、循环内 store 字段读），全部 `FStr interpolation admits Str/int/float parts, found bool`。视图发射只在该场景运行，`instances: 0` 的纯解析编译看不到本缺口。
- **改法**：`entry()` 的布尔判定增一条**类型形状**臂 `is_bool_value`（布尔字面量、比较/逻辑运算、`!`、声明为 `bool` 的 model 字段读——store 内联后的 `st_*` 字段同在此列）；命中后与键表属性同一发射（值为分支条件，两支各推 `"true"`/`"false"`）。不新增显示语义，共享 f-string 规则未动；类型不可由形状判定的值（函数调用结果、循环行成员）仍走显示通道并保留具名拒绝。
- **判据是发射形状，不只是"能编译"**：用例从 `atom_text` 切出视图函数体的 MIR 断言——布尔操作数后一行不得是 `text_display`/`fstr`，同一视图里的文本/float/int 属性值仍显示/克隆，`fstr` 恰 3 处；文本位（循环内 `label:`）的布尔值仍由 f-string 规则具名拒（负控）。**受控变异**（把所有值都当布尔）使 4 例中 3 例失败，判据能区分"把所有非字面量值都当条件"的错误实现。
- **门禁**：`plan116_bool_property` 4/4（合计 0.09s）；`plan116_` 全 30/30（0.13s）；`ace-core` conformance **946 passed / 5 failed**（同 5 项既有 `text_record_source::*` 红，+4）。
- **真实语料**：030 的三处 FStr 错误全部消失，前进到 **R-20**（`fmt_clock` 的 `return` 处 `expected str, found Str`，五个模块同报）；020 仍 R-05。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 22 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 46650fc58 | next: work/T-02（R-20）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-20 闭合（包面 prep 把顶层 helper 的结果 `str` 归一为 `Str`）；030 原样包闭包整包编译通过 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`）| base_commit: `auto-ui f4866903` / `auto-lang 46650fc58` | code_commit: `auto-ui 91cce380`（prep 归一 + 探针片段打印）+ `auto-lang 7521ac4cb`（仅测试：钉住语言侧边界，语言源码零改动）| task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/r20-helper-20261124/`（`variants-2.log`、`green-1.log`/`green-2.log`（两次放宽后的下一道门）、`lang-boundary.log`、`prep-unit-full.log`、`pkg-prepped-sites.log`、`pkg-prepped-post-r20.log`、`probe-all.log`、`conformance.log`）

- **缺口**：`player_store.at` 顶部 `fn fmt_clock(sec float) str { … return mm_str + ":" + ss_str }`。`fmt_clock` 只被 **store 的 handler** 调用；store 内联进每个消费单元后 handler 体在各消费模块编译，所以 R-14 把 helper 带过去，于是五个模块同报 `source.type-mismatch: expected str, found Str`（落点都是那条 `return`，不是赋值行——给探针加了 prep 后源行打印才看清）。
- **变异定位**：包面上**任何** `fn … str` 返回非字面量文本都失败（`return s`、`return "a" + "b"`、`return s + ":" + s`），只有写成 `Str` 才通过；`return "a"` 与 `return <str 参数>` 通过。普通 Auto 受检面对 `fn f(x float) str { return "a" + "b" }` 同样精确拒绝。
- **两次放宽均已撤回（不留半成品）**：① 放宽 typecheck 的 `Return` 检查 → 下一道门 `verify.type-mismatch: return value type does not match function result`；② 再放宽 verify 的同一检查 → 再下一道门 `verify.borrow-escape: returned borrowed str must not read owned or mut parameters, owned locals, or view temporaries`。这道门在 `text_resources.rs` 的**资源规划**里：受检管线对 owned 文本有真实释放计划（函数退出释放 owned 临时值），借用结果指向它即悬垂。**所以这不是漏放行，是内存安全规则**——放宽会让受检面接受悬垂引用。
- **落点裁定**：两份规范对结果位说法不一致——`docs/specs/auto-lang/types/design/type-representation.md` 记"`str` 在参数位映借用，在变量/字段/容器/**返回位**映 owned"，`docs/specs/auto-av/language-parity.md` 记"普通参数和**结果位置**的单独 `str` 保留借用"。语言级规则（AGE 面结果位 `str` = owned）会波及所有 AGE 单元与发射的隐藏函数（含保留环境的签名漂移守卫），属语言 owner 的裁定，本计划不替它定。020/030 是冻结输入不能改源，故按 §2"本计划在同组接入使用路径"在**包面 prep** 归一拼写：`prepare_package_source` 把列 0 的 `fn`/`pub fn` 结果词 `str` 等长改成 `Str`（跳过字符串与 `//` 注释，支持多行参数表与 `->`，只在结果词恰为 `str` 时替换）。与 lane prep 既有的 `rewrite_model_text_fields`/`rewrite_record_text_fields`（owned 存储位 `str`→`Str`）同族。写成 `Str` 后：返回 owned 拼接直接成立；返回借用局部/参数按语言既有规则按值拷贝；全部内存安全。
- **顺带修正 R-14 的隐患**：`prepare_package_source` 原先在工程无 pac 依赖时**提前返回**（早于 R-14 的结构），helper 搬运因此依赖样式依赖在位。已去掉早退。对现有语料是空操作：只有 020、030、041 有"带顶层 fn 的 store 单元"，三者都声明了依赖（041 属未开工的 PLAN-120，同形状受益）。
- **语言侧边界钉住**（`auto-lang 7521ac4cb`，仅测试）：`-> str` 返回 owned 拼接/局部/完整 `fmt_clock` 形 → 具名拒；`-> Str` 返回 owned 拼接、字面量、借用局部、借用参数、owned helper 的调用结果 → 通过；非文本值 → 仍拒。使 prep 的归一不会被误当成"可以撤掉的放宽"。
- **门禁**：auto-lang `plan116_helper_fn` 3/3、`plan116_` 全 33/33（0.17s），conformance **949 passed / 5 failed**（同 5 项既有红，+3）。auto-ui `ace_source_prep::tests` **10 passed / 1 failed**——新用例 `package_prep_normalizes_a_helper_result_to_owned_text`、`package_prep_normalizes_the_store_unit_and_carries_its_helper` 均过；唯一失败 `real_u03_apps_load_through_desktop_bridge` 是已记录的 015-notes AV 基线缺口（`for-in iterates a List local…`），该测只走 `prepare_component_source`，与本轮 diff 无交集。`plan116_t01_probe` 5/5（4.55s）。
- **真实语料**：**`PKG_PREPPED_CLOSURE 030-video-player: OK components=4`**——原样 5 单元（app/controls/player_store/playlist/viewport）在受检 AGE 包面上整包编译通过。020 仍停在 R-05。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 23 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 91cce380 / auto-lang 7521ac4cb | next: work/T-02（R-05）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-05 闭合（定位改判：跨行字符串作二元运算右操作数；包面 prep 加括号） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`）| base_commit: `auto-ui 91cce380` / `auto-lang 7521ac4cb` | code_commit: `auto-ui eca72702`（prep 加括号 + 单单元探针的 `PLAN116_UNIT_PREP` 开关）+ `auto-lang b75a289cc`（仅测试：把上轮的错误钉住改成修正后的边界；语言源码零改动）| task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/{r05c-20261124,r21-020app-20261124}/`（`r05c`：`diag.log` 16 形矩阵、`trace-v*.log` 运行时步进跟踪、`diag-wrap.log`、`prep-unit-full.log`；`r21`：`bisect-1.log`/`bisect-2.log` 删构造二分）

- **上一轮的定位是错的，本轮改判**：R-05 记作"裸名赋值 + 跨行字符串"，并把 `unbracketed expression cannot continue across a newline` 守卫判为"未命中"。16 形矩阵（`r05c/diag.log`）显示**与赋值形式无关**：`.field = .field + "…⏎"`、`var q = x + "…⏎"` 同样被拒；而 `pins = "…⏎"`（右值就是这个字符串）、`pins = pins` 通过。真正的触发形是**跨行字符串作二元运算的右操作数**。
- **机理（运行时步进跟踪 `AC787_TRACE` 对比通过/失败形得到）**：`pratt` 在运算符之后给右操作数设锚点 `anchor: Some(last_line)`，`consume()` 要求右操作数**首个 token 的 `line` 等于锚点**，否则静默 `Err`（不带诊断文本，所以外层只看得到 `expected fn, found widget`）。跨行 token（多行字符串）的 `line` 取**结束行**——`lexer/mod.rs` 的 PLAN-927 注释写明这是有意的冻结决定，为的是与旧的手写 parser 逐字节对齐；`parser.rs` 的 anchored primary 确实是同一条判定。所以上轮"插桩未命中"是因为插在了带诊断文本的那几处，而实际拦下的是运行时这条不带文本的检查。首个 primary 的锚点是 `None`、括号内 `bracket > 0` 不设锚点——这解释了全部 16 形：`x = "…⏎"` 通过、`"…⏎" + x` 通过、`(x + "…⏎")` 通过、`x + "…⏎"` 失败。
- **落点裁定**：这是两套 parser 共有的行敏感规则（PLAN-927 的对齐记录在案），改它等于改共享语言语义、且要两套同步——属语言 owner 裁定，本计划不替它定。冻结输入不改源，按 §2 在**包面 prep** 归一：`prepare_package_source` 给"跨行字符串且前一个有效 token 是二元运算符且圆括号深度为 0"的字符串加一对括号（`x + "…⏎"` → `x + ("…⏎")`）。括号内不设锚点，且给字面量加括号语义中性；**只在今天必然解析失败的输入上触发**，所以只会把失败变成功。跳过注释与字符串内部，认 f-string 前缀，深度只数圆括号（与 parser 计数器一致）。020 `app.at` 的 `.Init` 共 4 处（全是日志拼接以跨行字符串收尾）；030 无。
- **语言侧边界钉住**（`auto-lang b75a289cc`，仅测试）：裸名/无自引用裸名/字段/`let` 四种右操作数形具名拒；右值整体、左操作数、括号内、括号内操作数四形通过。使 prep 的加括号不会被误当成多余的迁就。
- **实现中自查出的两处错误（均在提交前修正）**：① 第一版扫描器把空白当作 token，会清掉"前一个是运算符"的标记（`+ "…"` 中间的空格），单测直接抓出；② 逐字节 `push` 会拆开多字节字符、两字节切片可能落在字符中间——改为按偏移冲洗源片段。
- **门禁**：auto-lang `plan116_` 全 33/33（0.18s）。auto-ui `ace_source_prep::tests` **12 passed / 1 failed**——新增 `package_prep_parenthesizes_a_multiline_string_right_operand`（13 形逐字比对）与 `package_prep_parenthesizes_the_020_init_log_appends`（真实 4 处）均过；唯一失败仍是已记录的 `real_u03_apps_load_through_desktop_bridge`（015-notes AV 基线缺口）。**基线观察**：该失败测试持 `mem_backend_env_lock()` 时 panic 会毒化互斥锁，令其后取锁的 `diagw82_span_013` 连带失败（顺序相关：本轮第一次跑红、第二次绿）；根因是那项既有失败，未在本计划修。
- **真实语料红/绿对照**：同一份（去掉 mini 视图的）020 `app.at`，不过 prep → `expected fn, found widget`；过 prep → 解析通过。其余 7 个 020 单元过 prep 后只剩逐单元预期的 `.store` 限制。
- **余量**：020 `app.at` 整项仍回退，但成因已换成 **R-21**（见下轮）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 24 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui eca72702 / auto-lang b75a289cc | next: work/T-02（R-21）

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-21 闭合（`text { "<label>" }` 文本叶简写）；**020 与 030 的原样包闭包均整包编译通过** | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/auto-lang`（`plan-116-dev`）| base_commit: `auto-lang b75a289cc` / `auto-ui eca72702` | code_commit: `auto-lang 17e04e4f3`（`auto-ui` 本轮未改）| task_ids: T-02 | evidence: `plan-artifacts/plan-116/probes/r21-020app-20261124/`（`bisect-1.log`、`bisect-2.log`、`red.log`、`green-1.log`、`conformance.log`、`pkg-prepped-post-r21.log`）、`plan116_text_literal_body` 用例（4 例）

- **删构造二分**：去掉 `design { … }` 块仍失败；去掉 `view mini { … }` 块即通过 → 余量在 mini 视图内。再二分：把四处 `text { "⏮" }` 改成 `text "⏮" { }` 即通过；去掉 play/pause 按钮仍失败（另两个按钮同形）；把 `view mini` 改名仍失败（具名视图本身不是问题，T-01 的怀疑排除）。
- **缺口**：视图文法的五种 `text` 形态（`text: x` 行、`text "x" (…)`、`text [expr] { }`、`text <expr> { props }`、裸 `text <expr>`）都不收"标签字面量写在花括号里"的简写；`age-text-item` 要求花括号体为空。全语料只有 020 `app.at` 这 4 处，且都是单行 `text { "<字面量>" }`。
- **改法**：新增 `age-text-literal-body`（两面同开）——`text` `{` `str-lit` `}`，接在 `age-view-item` 的 alt 里并置于 `age-text-item` 之前；投影把字面量叶解码为文本叶（与 `text "<label>" { }` 同义，属性体为空）。花括号里除字面量外还有属性行的形不在本臂（负控钉住）。
- **判据**：解析正例；发射断言（`atom_text` 里视图带 `text: "⏮"` 的文本格，即与标签前置形**同一发射**）；属性行负控；标签前置形对照。
- **门禁**：`plan116_text_literal_body` 4/4（合计 0.05s）；`ace-core` conformance **953 passed / 5 failed**（同 5 项既有红，+4）；`ace-syntax-grammar` 48/48；两面 grammar id 具名重基线（`age-component 9c705b7d…→a40eb818…`、`age-package 2c7c971e…→5ba0d4a6…`），冻结值测试通过即其余 13 个 profile 逐字节不变。
- **真实语料**：**`PKG_PREPPED_CLOSURE 020-music-player: OK components=7`、`030-video-player: OK components=4`**——两个原样多单元包都在受检 AGE 包面上整包编译通过。T-02 的具名缺口 R-01..R-21 至此全部闭合。
- **T-02 未勾选的理由**：包闭包编译通过只证明静态面闭合；T-03 真窗实跑可能再露出运行期缺口（宿主服务接线、发射形状、资源释放）。T-02 是否整体完成由 T-03 的结果定。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 25 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/auto-lang | commit: 17e04e4f3 | next: work/T-03

2026-11-24 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-03 宿主接线 + 真窗首跑露出的运行期缺口（R-22/R-24/R-25/R-27 闭合；R-23/R-26 新开） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`）| base_commit: `auto-ui eca72702` / `auto-lang 17e04e4f3` | code_commit: `auto-ui 1afad270`（宿主接线）+ `auto-lang 69ab60d03`（R-22）、`2d6ab2fea`（R-24）、`0cdac4be8`（R-25）、`bacae4f77`（R-27）| task_ids: T-02, T-03 | evidence: `plan-artifacts/plan-116/probes/{r22-store-selfcall,t03-*,r18-…}/`（`t03-build-window.log`、`t03-app-host-1.log`、`t03-neighbors.log`、`t03-neighbors-planstart.log`）、`plan-artifacts/plan-116/av/t03/`（`030-load-{1,2}`、`020-load-{1,2,3}` 的日志与证据 JSON）

- **宿主接线（`auto-ui 1afad270`，全部 opt-in）**。020/030 入口 `app.at` 经 `use <unit>: <Widget>` 组合兄弟单元并共享 store、且**没有 `route` 成员**——桌面桥此前只给带 `route` 的应用走多单元（入口 + `src/front` 兄弟单元 + 包面 prep），这类应用落到单源组件面而装载失败；窗口宿主的 `--package` 又只读原始单元文件、不过 prep。三处补充：① `NodeDesktopBridge::load_app(app_at, instances, rewrite)`——走与路由应用同一条单元构建，每个单元的原始源先经调用方的 `rewrite`（内存态，磁盘语料不动）再过包面 prep；② 带受检视图的包会话上的**脚本点击**改进带修订号的包事件队列（与指针点击同一边界）——此前只进旧车道队列，包会话从不消费，点击丢失、脚本永不结算；③ 证据新增 `package_actions`（当前帧按 target 列出受检事件：key/message/node/实例路径/disabled）。窗口宿主新增 `--project <app.at>`，配 `--app-id`/`--media-root` 时起真实 back proxy 的原生 media 路由，并用 VM 桌面同款函数把相对 `/api/…` 地址前缀化。未改共享路由：15 个语料应用的入口都导入兄弟单元，改默认路由会波及进行中的 110/112/118/119/120/126，是否泛化留作 T-04/合并前的裁定项。
- **判据**：`plan116_av_app_host` 3/3（合计 0.27s）——多单元装载并编译**改写后**的文本、兄弟 widget 与共享 store 进同一个包；子组件按钮上的脚本点击被派发并改动共享 store 字段；越界 target 不派发。受控变异（脚本点击退回旧队列）使第 2 例失败（`dispatched through the package lane: []`）。
- **真窗首跑（`ace_node_desktop_window --project`，Debug 构建 + `mpv-widget`，真实 back proxy）**逐个露出运行期缺口——包闭包编译通过只证明静态面，运行期还有一整层：
  - **030 → R-22（已闭合，`auto-lang 69ab60d03`）**：`open failed: handler Init carries a body outside the checked script domain`。回溯证明这是**非 live 的回退车道**在报错：`LivePackage::prepare` 把纯 `widget-runtime-*` 诊断静默降级成 `None`，真因是 `cannot emit a checked widget transition for handler Init`——App 的 `Init -> { store.Load() }` 展开后仍 `body_foreign`。内联只认 `store.<Msg>(…)` 一种拼写；030 的 store 在 `Load` 体里写的是**限定自调用** `PlayerStore.SelectIndex(0)`（020 有 10 处、030 有 6 处，023 的消费方直接写 `AuthStore.Init()`）。限定形原样留在调用方 handler 里，标记不复位。改法：内联前把"接收者是本 store 名字"的调用归一成 `store` 接收者（store 自己的 handler 与消费方的 handler 同等处理），其它接收者不动。判据：`qualified_store_self_call_runs_through_the_live_transition`（两种拼写、实参引用 store 字段，渲染出 `count 1 index 0`）+ 负控 `a_call_on_another_receiver_stays_outside_the_checked_domain`。
  - **030 → R-23（新开，未闭合）**：`project load failed: source.module-symbol: unknown function dialog_open`。030 的 `.LocalPick`（VM 本地播放分支）调用原生文件对话框 `dialog_open("mp4, …")` 与 `file_basename(p)`（041 同款，各有 VM native 2927/2928 与 2929）。两者在 handler 里位于 store 单元，内联进每个消费单元，整包编译不过。受检 AGE 面没有对应物：宿主侧现成（VM 的 `DialogHostProvider`，AV 窗口进程已安装），缺的是受检语言的**效应面**。详见 §10 R-23。
  - **020 → R-24（已闭合，`auto-lang 2d6ab2fea`）**：`source.json-unsupported: unsupported json value primitive json.to_value`。020 写的是 `let data = json.to_value(Http.get_json(…))`（VM 的响应对象要先入 JSON 值域）。受检面上 `Http.get_json` 的结果已在值域（`VT::Dyn`），"入域"就是既有的 Dyn coerce——直接返回入域后的实参，不新增原语/符号。判据 `plan116_json_to_value` 3/3（020 原形、int/文本/已解析值入域、元数与未知动词负控）。
  - **020 → R-25（已闭合，`auto-lang 0cdac4be8`）**：`verify widget runtime MIR … mir.list-type: list-push value 1 != element type 4`。handler 13 是 store 的 `ToggleLike`：`var new_liked []str = []` 之后 `new_liked.push(id)`。model 字段 `[]str = []` 按 R-12 取包面动态缺省（`List(Dyn)`），同拼写的 hook 局部量却仍是 `List<Str>`；循环变量来自 model 字段（Dyn），AV 的 MIR 校验拒绝把它 push 进文本列表——前端放过了，整个 live 包因此准备失败。改法：包面 hook-local 的"动态列表拼写 + 空字面量初值"与 model 字段同律（组件面不变，非空字面量与定长列表不变）。判据 `a_hook_local_list_shares_the_dynamic_element_type_of_the_same_spelling`（改前复现同一条 MIR 拒绝，改后校验通过并渲染出拷贝后的长度）。
  - **020 → R-26（新开，未闭合）**：`open failed: … http.client: no http provider installed in this session lane (plan108 M1 fail-closed)`。`Init -> store.Load()` 真的开始执行了，停在 `Http.get_json`：桌面桥的 live 包车道从没装过 HTTP provider（PLAN-108 只给组件面车道装了），挂载与派发都是同步调用。live 会话自带 `with_http_worker`（在非 UI 线程上阻塞等待、可取消、可超时），宿主需要把挂载/派发改成带 provider 的异步执行并处理取消与迟到隔离。详见 §10 R-26。
- **R-27（`auto-lang bacae4f77`，纠正本计划自己引入的回归）**。跑受影响的邻居套件时发现 plan114 的 `declared_child_event_passes_the_authored_payload_to_its_parent` 失败：对照 auto-lang `05ee4ff8f`（只含 R-01）该用例通过，说明是 R-01 之后的提交引入的。定位到 **R-03b**（`7d579aab4`，上一轮会话）：它按"标签首字母小写"把宿主元素与子 widget 分界，于是①声明的子 widget 的**小写别名**（`collection-picker` → `widget CollectionPicker`）被误当成宿主元素，子事件载荷丢掉了到父消息的通路；②普通宿主元素（`button (onclick: .Msg($0))`）被静默放行，而同一用例要求具名拒 `child-event-site`。两次改判：第一次按语义层同款判据收窄成"小写且不含 `-`/`_`"——别名修好了，但 `button` 仍被放过（负控第 3 项）；第二次改为**只对受控媒体宿主元素 `video`/`progress` 放行**（载荷确由桌面宿主供给，auto-ui `widgets/media.rs`），其余一律回到既定合同（`$event` 只属于声明的子 widget；别名交给语义层按声明解析）。判据：`a_kebab_alias_of_a_declared_child_still_passes_its_event_payload`（按大小写的规则下失败：别名站点无事件）+ `p116_event_arg_on_an_ordinary_host_element_keeps_its_named_refusal`；plan114 该用例转绿。
- **邻居套件基线定性**：plan114 `desktop_package_button_delivers_the_authored_id_from_current_instance_state`、`desktop_package_routes_typed_node_ids_to_the_selected_instance` 与 plan124 `av_package_routes_preserve_owner_across_navigation_and_reopen` 在只含 R-01 的 `05ee4ff8f` 上即红；进一步量**计划起点**（`auto-ui e5ce230f` / `auto-lang bced4dd79`）：plan114 **44 passed / 2 failed**、plan124 **4 passed / 1 failed**，与 HEAD 上的失败集合逐项相同——**基线既有红，非本计划引入**。`ace_node_desktop` 10 passed、`plan980_closure_window` 4 passed。
- **门禁汇总**：auto-lang `plan116_` 全 **41/41**（0.20s）；`ace-core` conformance **957 passed / 5 failed**（同 5 项既有红）；`ace-av --lib` **37/37**。auto-ui `plan116_av_app_host` 3/3。各新用例均远低于 10s。
- **纪律记录**：① 三处临时诊断打印（回溯/门计数/降级诊断）在提交前全部撤除；② 定位用的二分脚本用游离 checkout，一度把 auto-lang 留在游离 HEAD，R-27 的修订版因此落在游离 HEAD 上——已把分支从第一版（`95c13e5a0`，仅存 reflog）改指到修订版 `bacae4f77`，并核对两仓都在 `plan-116-dev`、树干净；③ frontmatter `current_step` 原记 3，而勾选完成的可执行任务只有 T-01、T-06，按"已完成任务数"的含义更正为 2。
- **未闭合**：R-23（`dialog_open`/`file_basename`，阻 030 装载）、R-26（live 包车道 HTTP provider，阻 020 挂载）。两项闭合前 T-03 的真窗实跑无法进行。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 26 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 1afad270 / auto-lang bacae4f77 | next: work/T-02（R-26 / R-23）

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-26/R-28/R-29/R-30 闭合 + T-03 原样 020 真窗实跑通过（真实曲库）；R-31 间歇新开；R-23 待用户裁定 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`）| base_commit: `auto-ui 1afad270` / `auto-lang bacae4f77` | code_commit: `auto-lang 23b0554d1`（R-26 av 侧）；`auto-ui fb8145af`（R-26）、`544fdfab`（脚本 typed 事件 + `package_states`）、`c04fa46b`（前缀化 origin 修正）、`d9e0216d`（R-28）、`42801281`（窗口脚本 `send`）、`0f85e0fd`（R-29/R-30）| task_ids: T-02, T-03 | evidence: `plan-artifacts/plan-116/av/t03/`（`020-end-1.json` SHA256 `3d8063848236ef0f…`、`020-end-2.json` `d60496f77f86022f…`、`020-timing.json` `1b186dc1457e5306…`、`020-scn2-trace.json` `7db77b4383658d8b…`、`020-race-{1..6}.json`、`020-prev-trace-{1..3}.json`、`020-scenario-{1,2,3}.json`、`020-open-2.json`、`slot-probe-*.log`、`r29-*.log`、`r30-mutation.log`、`r31-*.log`）、`probes/{r26-http,r28-http,r29-media,r31-contract}/`

- **R-26 已闭合（live 包车道的 HTTP；`auto-lang 23b0554d1` + `auto-ui fb8145af`）**。`Init -> store.Load()` 执行到 `Http.get_json` 即以 `no http provider installed in this session lane` 失败——PLAN-108 只给组件面车道装过 provider，live 包的挂载与派发都是无 provider 的同步调用。av 侧：`open_with_http_worker`（打开与 `Init` 都在 worker 作用域内执行并等应答；没有 worker 时照旧 fail-closed）。宿主侧：引擎取宿主 HTTP 车道（桌面桥装载包时安装 `UiHttpProvider`），**只改变确实等应答的包**的路径——挂载在宿主 worker 上执行并只等待它（HTTP 等待不占 UI 线程）；派发不再阻塞调用线程，worker 上执行、立即返回 `InFlight`，`step()` 收完成、发布新帧并把它作为该步的结果上报，失败具名落账 `http completion dropped: …`；在途期间不取新事件、不跑定时器；卸载与同身份重挂取消在途操作并等 worker，迟到结果不应用；不用 HTTP 的包路径不变，用 HTTP 而无宿主车道的仍 fail-closed。`script_settled` 同时等在途操作。判据 `plan116_av_app_http` 4/4（测试内本地 HTTP 服务）+ `plan116_av_app_host` 3/3。
- **前缀化 origin 修正（`c04fa46b`，本计划上一轮 T-03 接线的缺陷）**。窗口宿主把含完整子前缀的 `base_url_for(id)` 交给 `prefix_api_url_literals`，而该函数自己会拼 `/apps/{id}`——020 的扫描请求落到 `/apps/020-music-player/apps/020-music-player/api/media/scan`，代理答 404 `unknown app`，`Init` 走 `catch` 臂。首次"打开成功"因此是**空曲库**（`item_count 0`、失败分支的状态文案），一度被误读为 HTTP 已通。产品桌面路径只传 origin，其注释明确警告过这一点（`ui/back_provision.rs`）；窗口宿主改为同样只传 origin。代理本身无需改动：直接询问时，对 LF 行尾（宿主 HTTP 客户端的形态）与 CRLF 两种请求都答 200、393 条。
- **脚本与证据补充（`544fdfab`、`42801281`）**。`ScriptStep::Send { instance, message, value }`：受检包会话上与脚本点击走同一条带修订号的队列（同序取用、不在操作在途时取、需要有已发布帧；入队项带消息与实参、不绑定帧的 target），组件面即时派发；被拒具名、仍计为已取走。证据新增 `package_states`（每实例当前帧的模型，保留类型）。窗口脚本语法 `tick:send:实例:消息:数值`（带小数点为 float，否则 int）。判据 `plan116_av_app_host` 5/5（int/float 载荷各按类型到达、与同拍点击同序；未声明消息具名拒且脚本仍结算），受控变异（去掉入队）两例变红。
- **R-28 已闭合（桌面槽预算；`d9e0216d`）**。R-26 之后 020 停在 `live slot data would reach 8492851 bytes, above budget 8388608`。AV 账本对一条扫描曲目记约 21 KB：AV 级对最小包按条数二分默认预算，1→390 条线性、**21,233 字节/条**；真实 020 包对真实回复的前 N 条实测 300 首可开、350/380/392/393 首均超。8 MiB 是 PLAN-798 的探针默认；桌面宿主的 `frame_limits` 已为真语料上调过步数与墙钟（PLAN-107 r2），槽预算按同一先例在宿主侧取 64 MiB，AV 默认与其余宿主不变。判据 `a_library_past_the_probe_default_opens_on_the_desktop_host`（420 首 ≈ 8.9 MB 可开）；受控变异（回到默认预算）即红 `would reach 8915694 bytes`。
- **R-29 已闭合（包面受控媒体投影；`0f85e0fd`）**。曲库加载后 020 能打开（393 首、首曲已选、`本地曲库已就绪（393 首）`），但 `duration`/`current_time` 恒 0。定位链：① 包面视图投影（`package_view.rs`）对 `video`/`progress` 没有任何分支——11-23 的媒体接线（B-02）落在**组件面**渲染器 `widgets/media.rs`，而原样 020/030 跑在包面车道；② 补上投影后仍无上行：临时插桩证明事件泵每帧在跑、mpv 引擎已建好，但驱动播放的 shader `prepare` **一次都没进**——`<video>` 的样式正确解析为 1×1，而布局给它的上限是 0×0；原因是包面给子 widget 站点套了一层无样式列包装，Viewport 的 `absolute` 根于是留在父列的流里，iced 对流内无内容的子节点不给空间，空裁剪矩形使 iced 整层跳过。对照：同形的 1×1 结构作为单 widget 包（包面）或走组件面都排成 1×1 并正常回灌。改法见 §10 R-29。
- **R-30 已闭合（仅脚本点击；`0f85e0fd`）**。R-29 之后首个完整脚本场景里 `SeekFraction` 经进度条绑定送达（`seek_target 316.76`），但暂停/恢复/换曲三次点击全部 `stale_rejected`：包面输入绑定"准备时的帧修订号"，而播放中每次 `OnTime` 都发布新帧；脚本点击排在媒体报告之后，取到时帧已前进。没有放宽指针点击（plan114 钉有"过期修订号的点击一律拒收"，含事件结构未变的重放场景）。改法见 §10 R-30。
- **T-03 原样 020 真窗实跑通过**（`ace_node_desktop_window --project …/020-music-player/src/front/app.at --app-id 020-music-player --media-root E:\Music --instances 1`，Debug + `mpv-widget`，真实 back proxy，真实曲库 393 首，脚本第 1 拍静音；二进制由 `0f85e0fd` 构建）。逐项与证据文件：
  - **播放**：`020-end-1.json` #1 `OnDuration 323.22177`（粉雪 05:23），`OnTime` 0.26s 步进（#28–#39：7.25→10.12）。
  - **暂停/恢复**：`020-timing.json`——三处墙钟探针实测：mpv 侧每 ~260ms 读到的 `time-pos` 0→2.34 实时前进，暂停写入当帧即出现 `PlayStateChange(false)`（轮询 t=2339ms 读到 2.34，t=2378ms 泵出边缘），store 收到 `OnPlayState(false)`；`020-scn2-trace.json` #5–#16：`PlayPause` → `OnPlayState(false)` → `PlayPause` → `OnPlayState(true)`。
  - **换曲**：`Next`（`020-scn2-trace.json` #15–#18：第 2 首「世界が終るまでは…」，`OnDuration 316.93332`）；`Prev` 自第 1 首回绕到末曲（`020-end-2.json` #8–#15：第 393 首「葬花吟」，`OnDuration 379.76`）。两个时长与 FLAC 流头按 采样数/采样率 独立算出的 316.93 s / 379.76 s 一致。
  - **seek 与进度一致**：`020-end-1.json` #40–#81：`SeekFraction 0.98` → `seek_target 316.75735`，mpv 落到 `OnTime 316.75735`（与目标逐位一致），标签 `05:16 / 05:23`、百分比 98.0，其后 317.01…322.76、`05:17…05:22 / 05:23` 同步推进。
  - **自然曲末**：`020-end-1.json` #82–#83：`OnEnded` → 顺序播放自动切到第 2 首，`OnDuration 316.93332`。
  - **列表末尾播完即停**：`020-end-2.json` #106–#107：末曲 `OnEnded` → 原样 store 的停止分支（`is_playing=false`、`current_index=0`、进度清零），mpv 回报 `OnPlayState(false)`。
  - **关闭**：四份证据均 `closed=true`、`errors=[]`、`stale_rejected=0`、`late_dropped=0`。
  - `020-timing` 与 `020-scn2-trace` 由带诊断打印的构建产出（仅 `eprintln`，逻辑与 `0f85e0fd` 相同；插桩已在提交前全部撤除，两仓树干净）；`020-end-1/2` 由 `0f85e0fd` 的构建产出。重复换曲的辅助运行：`020-race-{1..6}.json`（`Next`，6/6 时长正确）、`020-prev-trace-{1..3}.json`（`Prev`，3/3 时长 379.76）。
- **R-31 新开（间歇、未复现、未修）**。`020-scenario-2.json` #23 与 `020-scenario-3.json` #18 在换曲后报了**上一首**的 `323.22177`（两首真实时长 316.93 / 379.76 秒）。这两次出自同一次较早的构建；此后带插桩的 11 次真窗换曲与 6 次契约层探针都读到正确的新时长，`loadfile` 之后立刻读 `duration` 为 `None`、随后即新值。按"先最小复现再修"本轮不落修复；候选方向是把 `LoadedMetadata` 门在 mpv 的 `FILE_LOADED` 之后。详见 §10 R-31。
- **观察项（未改）**：① **回灌延迟随宿主负载增长**：媒体报告从入队到派发在三处墙钟探针下相隔约 340ms/条（约 3 条/秒，低于 mpv 的约 4 条/秒），播放期间 store 落后 mpv 的秒数逐秒累积——同一段脚本在机器负载轻时帧率 43fps、全程无延迟（`020-end-1`，2836 帧），负载重时约 4fps（`020-scenario-2`，135 帧）。这是 Debug 宿主每条回灌要跑 AV 解释 + 视图求值 + 投影 + 整帧重绘的成本，Release 未测；事件顺序始终不变。② 日志里"暂停之后还在出现的 `OnTime`"是上述延迟造成的顺序滞后，不是 mpv 继续播放（`020-timing` 的轮询读数在暂停写入处即停在 2.34）。③ 经 back proxy 的 HTTP 流上 seek 落地需要数秒（MP3 约 4.5s；FLAC 在重负载的几次运行里到关窗尚未落地），未定位，属媒体引擎与代理之间的事。
- **门禁汇总**：auto-ui `plan116_av_package_media` 4/4、`plan116_av_app_host` 5/5、`plan116_av_app_http` 5/5、`plan116_av_media_widget` 2/2、`ace_node_desktop` 11 passed / 1 ignored（备好字节长度对照 provider 后不带过滤全量）、`plan980_closure_window` 4/4、`mpv_contract` 13/13、`mpv_channel` 10/10、`mpv_engine` 11/11；邻居套件与实测基线逐项相同（plan114 44/2、plan124 4/1、plan980_f32 2/1）。auto-lang 本轮未改（`23b0554d1`：`plan116_` 41/41、conformance 957/5、`ace-av --lib` 38/38）。各新用例均远低于 10s。
- **纪律记录**：① 定位 R-29/R-31 用的插桩（mpv widget、video uplink、media renderer、媒体契约、桌面桥）与 AV 级/宿主级临时探针测试**全部撤除**，提交前两仓 `git status` 干净，`grep` 无残留；② `plan116_av_app_http` 的放行助手等待上限由 5s 提到 20s——并行构建造成的机器负载下有一次装载超过 5s 而误报（通过时间不变，约 1s；连续 12 次通过）；③ **对用户环境的副作用**：T-03 需要真窗，本轮在桌面上弹出约 30 次 020 窗口（不足 1 秒到 65 秒）与 4 次静音的对照窗口。按证据逐份核对：22 次静音播放、6 次未起播（空曲库或装载失败）、**3 次未静音**——`020-media-1`（点击序号因动作表变化落到了切换视图，约 22 秒）、`020-probe-media-1`（脚本只有关窗，约 20 秒；期间窗口收到过 6 次真实点击）、`020-probe-send-3`（同 `020-media-1` 的原因，约 8 秒）——即 020 在桌面上出声播放过约 50 秒；其余播放均在第 1 拍静音。
- **未闭合**：R-23（`dialog_open`/`file_basename`，阻 030 装载，需用户裁定路线）；R-31（间歇、未复现）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 27 | from: work | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 0f85e0fd / auto-lang 23b0554d1 | next: work/T-02（R-23 待用户裁定）

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: T-02 R-23 闭合（按 VM 合同降级，路线改判）+ 030 原样包闭包首次编译通过并能在桌面宿主装载；R-32/R-33 新开（R-33 待用户裁定） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}`（`plan-116-dev`）| base_commit: `auto-ui 0f85e0fd` / `auto-lang 23b0554d1` | code_commit: `auto-ui 2207806c`（`auto-lang` 本轮未改）| task_ids: T-02, T-03 | evidence: `plan-artifacts/plan-116/av/t03/`（`030-open-1.log`、`030-prepped-dump.log`、`r32-probe-{1..5}.log`、`r32-scratch-*.log`、`r23-test-1.log`、`r23-mutation-{dialog,basename}.log`）、`probes/r32-move/`

- **R-23 已闭合（`auto-ui 2207806c`）；路线改判**。上轮把 (a)"新增受检宿主效应"与 (b)"使用路径按 VM 合同降级"并列，记作"需用户裁定"。改判依据：需要裁定的是 (a)——它是新的共享语言面（PLAN-108 的 Http 当初即由用户裁定）；(b) 是 VM 合同**自己定义**的缺省（"宿主没有这个能力 ⇒ 回答空串"），调用方把它当取消，030 的 `.LocalPick` 随即什么都不做——正是它源码注释写明的"诚实降级分支，不做假动作"。这与 R-05/R-14/R-20 同类，不改共享语义，故在 `/goal` 授权内直接闭合；(a) 作为具名缺口留给复审否决。改法（包面 prep，内存态，冻结源不动）：`dialog_open(…)` → `""`；`file_basename(…)` → 注入的纯 Auto 实现 `__p116_file_basename`（路径最后一段，`\` 与 `/`），随 store 的其它 helper 带到消费单元（R-14 同路）。注释行与字符串字面量里的同样拼写不动。
- **判据**：prep 单测（对话框回答空串；helper 只追加一次并带到消费单元；注释与字符串里的拼写保留；没有这两种调用的 store 不注入）；`plan116_av_app_natives`（经产品路径：Windows 路径、POSIX 路径、无分隔符三者的 basename 正确；脚本点击"选择"按钮走取消分支、无选中、无错误）；两处受控变异（对话框回答一个路径 / basename 差一）各自变红；`plan116_t01_package_closure_prepped` 由"只打印"改为**断言**两个原样包闭包都编译（020 components=7、**030 components=4，首次**）。新增可选项诊断 `plan116_t03_project_probe`（环境变量驱动：不开窗，按产品路径装载并打开一个工程，走真实 back proxy 或现成扫描应答）。
- **R-32 新开（语言侧潜在缺陷，未修，不再阻 030）**。R-23 首版给 helper 的形参写成 owned `path Str`，030 装载即 `mir.use-after-move: read of moved slot __age_hl_0_20_0_p`。AV 级最小复现：store handler 里 `var p str = .title` 后 `store.Two(p, __helper(p))`，而 `__helper` 取 owned `Str` 形参 → `read of moved slot __age_s_0_st_title (clone source)`；形参改借用 `str` 即通过。即**把借用的 `str` 传给 owned `Str` 形参时，受检面把源槽标成已 move**，同一值再用一次就过不了 MIR 校验（对 model 字段的视图连字段槽都被标 move）。源码形状 `LocalPicked(p, file_basename(p))` 是 030 原样自带的。本计划的 helper 改取借用形参绕开；修复属语言 owner（降级规则），留复现于 `probes/r32-move/probe-store.rs.txt`。
- **R-33 新开（需用户裁定，阻 030 的 `Init`）**。R-23 之后 030 能装载（真实 back proxy、`E:\Video`、不开窗的 `plan116_t03_project_probe` 实测），停在会话入口：`Trap { kind: DynTypeMismatch }`（span 锚在 store 导入行，即内联进来的 store handler）。按整文件变体二分 `.Load`：`for item in .playlist`、`SelectIndex`、`.current_title = item.title`（Dyn → str 字段）都正常；`if g == item.rel_dir` 处陷阱。AV 插桩 + MIR 转储实证：**两个动态值用 `==` 比较被降级成整数比较**——
  `ListGet g` → `DynTake ty=I32`；`item.rel_dir` → `DynTake ty=I32`；`Bin EqI32`；运行时 `g` 是字符串 → `DynTypeMismatch`（`have=Str want=I32`）。规则在解析器 `Task::Combine`：两侧都是 `VT::Dyn` 时，`And/Or` 归一到 `Bool`，**其余一律归一到 `I32`**（PLAN-964 动态值封闭运算集的无标注缺省）。030 的 `.groups` 声明为 `[]str`，但按 R-12/R-17（117 round-20 的缺省）"`[]T` + 空字面量 → `List(Dyn)`"，循环变量 `g` 是 Dyn；`item.rel_dir` 也是 Dyn，于是两侧都是 Dyn。020 的 `id == .current_id` 是 Dyn 对 str（单侧），走既有的单侧 coerce，所以没事。可选路线：
  (a) **解析器规则扩展（建议）**：两侧都是 Dyn 的 `==`/`!=`，先用现有 `DynIs` 判两侧是否都是文本，是则按文本比较，否则维持现在的整数比较。不新增指令；今天能跑的（整数对整数）结果不变，今天会陷阱的（字符串）变为可比较。属共享语言面的运算语义，故请裁定。
  (b) 带元素类型的 `[]str` 字段按声明取元素类型（空字面量服从声明）。更贴近声明，但推翻 R-12/R-17 与 117 的 `List(Dyn)` 缺省，且 `push` 侧还要补 Dyn → 元素型的强转，回归面大。
  (c) 不改语言、在使用路径改写 030 的这一处比较：prep 不知道类型，只能是针对性补丁，不建议。
- **030 现状**：包闭包编译通过；能装载；`Init` 在曲库分组处陷阱（R-33）。播放/暂停/seek/进度/关闭回收的真窗证据仍未取得。
- **门禁汇总**：auto-ui `plan116_t01_probe` 5/5（含闭包断言）、`plan116_av_app_natives` 1/1、`plan116_av_app_host` 5/5、`plan116_av_app_http` 5/5、`plan116_av_package_media` 4/4、`plan116_av_media_widget` 2/2、`ace_node_desktop` 11/1 ignored、`plan980_closure_window` 4/4；邻居套件与基线逐项相同（plan114 44/2、plan124 4/1、plan980_f32 2/1）。auto-lang 本轮未改（`23b0554d1`）。各新用例均远低于 10s。
- **纪律记录**：① 第一轮二分在中途留下了一个多余的 `return`，其后几个变体的"OK"是空转——发现后弃用增量改写，改为**每次从原始文件整份生成变体**重跑，结论以重跑为准；② R-23 的首个受控变异（去掉对话框改写）让 prep 的 `while` 循环不前进而挂死，测试进程被手动结束后把循环改为按偏移推进（不依赖改写后的文本），并顺带让名字匹配跳过字符串字面量；变异改为"对话框回答一个路径"后干净变红；③ 定位用的 AV 插桩（`DynTake` 失败分支）已撤除，auto-lang 树干净；auto-ui 工作树里的 030 暂存副本（`examples/ui/zz-p116-scratch-030`，其 `pac.at` 依赖是相对路径，副本必须放在那个位置才解析得到）已删除，提交前两仓 `git status` 干净。
- **未闭合**：**R-33（需用户裁定，阻 030 `Init`）**；R-31（间歇、未复现）；R-32（语言侧潜在缺陷，不阻）。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 28 | from: work | to: blocked | status: blocked | outcome: blocked | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 2207806c / auto-lang 23b0554d1 | next: user-decision (§10 R-33)

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: R-33 裁定提案 | outcome: blocked | task_ids: T-02, T-03 | evidence: 已读既有 `av/t03/r33-scratch-trace2.log`（SHA256 `a4418515523b968c…`）与 `av/t03/030-scratch-states.log`（`2896678221d1eedf…`），分别见视图 `EqI32` 陷阱和诊断副本的 `item_count=14`。本轮核对源码、工作树与既有日志，未运行产品测试、未新增用例。AutoUI 实施树中已有未提交的诊断探针和副本，本轮保留其现状。 | blockers: 是否在 PLAN-116 实施 §10 的受检 AGE 动态文本等值规则 | next_responsible_role: user

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 29 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 2207806c / auto-lang 23b0554d1 | next: user (§10 R-33)

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 30 | from: user | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 2207806c / auto-lang 23b0554d1 | next: user (§10 R-33，裁定尚未收到)

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 31 | from: work | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 2207806c / auto-lang 23b0554d1 | next: user（连续三轮等待，确认 §10 R-33 方案 (a) 后恢复 T-02）

2026-11-25 用户明确确认 R-33 方案 (a)。按 §10 的语义范围恢复 T-02，目标、验收和仓集延续 r1。

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}` | branch: `plan-116-dev` | base_commit: `auto-lang 23b0554d1` | code_commit: `auto-lang c3bf02ca50957f52c92228a7ac7ee485d505f225` | dependency_revisions: `auto-ui 2207806c`, `auto-web 0cfc7c7`, `auto-down 456c86a` | task_ids: T-02, T-03, T-06（复验） | next_responsible_role: independent review（T-04、T-07）

- **R-33 闭合。** 受检 HIR 保留双 `Dyn` 的 `Eq/Ne`。AV 按  `DynIs(Str)` 分支，双文本以 `DynTake(Str)`、文本视图和 `StrCmp` 比较，其余值以原 `DynTake(I32)` 和整数等值比较。JavaScript widget 生成使用相同标签规则。冻结的 020/030 示例文件与本次实现前相同。
- **AV 定向回归 5/5。** `ace-av --test conformance` 的 R-33 两项、PLAN-118 两个列表/视图用例及既有 JSON 数值/视图修订用例。准备 19.48 s，执行 0.155 s，1535 项筛除。新增用例 `compares_dynamic_strings_in_handlers_and_views_and_preserves_integer_equality`（0.148 s）核 Unicode 双文本等值/不等值、视图、整数和混合标签 trap。`dynamic_equality_evaluates_operands_once_in_source_order`（0.089 s）用进程内 HTTP provider 核请求确为 `/left`、`/right` 各一次。`av/t03/r33-language-final.log` SHA256 `3b612d9f1763c8c5…`。
- **JavaScript 定向回归 2/2。** `ace-a2x-ts --test ts_runtime_and_provider` 的既有 JSON 类型用例和新增 `checked_widget_dynamic_equality_uses_the_runtime_labels`，准备 1.69 s，执行 0.145 s，6 项筛除。新增用例（0.145 s）经受检 widget 生成片段和 Node 核等值、不等值与混合标签 trap。该用例在生成器仍走 JS 对象身份比较时观察到 `0 !== 1`，接通分流后通过。`av/t03/r33-js-final.log` SHA256 `f2c72a292c4e88f5…`。
- **030 原样 AV/Iced 真窗。** `cargo build --offline --locked -p auto-ui-runtime --example ace_node_desktop_window --features ace-bridge,mpv-widget -j 2` exit 0，准备 59.34 s。窗口以 `--project examples/ui/030-video-player/src/front/app.at --app-id 030-video-player --media-root E:/Video --instances 1 --hold-ms 28000 --min-frames 530 --script '5:click:0:29,150:click:0:27,265:click:0:27,390:send:0:SeekFraction:0.5,515:close'` 和 `AUTO_MPV_LIB=D:/autostack/tools/mpv/libmpv-2.dll` 执行，exit 0。窗口执行、发现和清理分项计时未单列。可执行件 SHA256 `d42acde884aa8f03…`。530 帧、28 次派发，14 个视频、3 个分组，`caelestia` 时长 49.429 s。暂停时钟为 0.52090204 s，停播期间保持该值，恢复后继续。seek 目标与回报均为 24.7145 s（50%，标签 `00:24 / 00:49`），随后推进至 26.54517 s，各次正时长状态的进度与秒数比值误差在 0.001 个百分点以内，标签与秒数匹配。关闭后会话状态和动作均清空，`errors=[]`、`stale_rejected=0`、`late_dropped=0`。`av/t03/030-original-r33-transport.json` SHA256 `6ad310e3c10a62f5…`。较早一轮在 seek 确认前收到 1 次旧 `OnTime=1.2918371`，随即收到 24.7145 s；长跑未再出现。留媒体宿主 owner 定位回报时序，复审核其与现有验收的边界。早轮 `av/t03/030-original-r33-playback.json` SHA256 `19a598da81732d23…`。
- **A2Vue Chrome 复验。** `AUTO_UI_ACE_WEB_E2E=1 cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --test plan116_a2vue_sites p116_a2vue_browser_e2e -j 2 -- --ignored --nocapture` exit 0。准备 49.84 s，单用例 56.79 s，筛除 1 项。020、030 均经各自 Vite 构建和 Chrome 操作检查回报 `failures=0`，含 030 坏媒体后恢复和 Vue 本地文件选择。`av/t03/r33-a2vue-browser.log` SHA256 `80aefdd36d3a1ede…`。
- 020 既有 AV 完整收据沿用第 27 轮（R-33 触发条件为双 `Dyn`，020 原比较为 `Dyn` 对具体文本）。工作阶段复验完成，统一回归由复审/合并安排。实验用 030 副本与诊断探针已转入 `probes/r33-preserved-worktree-notes/`，两实施树 `git status` 干净。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 32 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 2207806c / auto-lang c3bf02ca5 | next: review（T-04、T-07）

2026-11-25 stage: review | review_scope: final | reviewer_identity/limitations: 同一会话复审，重新核对冻结提交、原始收据和独立构造的反例 | plan_id: PLAN-116 | plan_revision: r1 | outcome: needs_fix | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}` | branch: `plan-116-dev` | reviewed_commit: `auto-ui 2207806c40b4eaa4f8b2901ae48d14e5be61cab0`, `auto-lang c3bf02ca50957f52c92228a7ac7ee485d505f225` | base_commit: `auto-ui 40abfb1f47732b4a65f592a3680fac9988ad6033`, `auto-lang bced4dd79` | dependency_revisions: `auto-web 0cfc7c7`, `auto-down 456c86a` | spec_inputs: AutoLang `docs/specs/ace-migration/m2-dynamic.md` SHA256 `660e882ca4e0754…`，AutoUI 主线 `docs/specs/runtime/ace-package-widgets.md` SHA256 `100e115099e7bec…` | findings: F-116-01, F-116-02 | next: work（T-02、T-06 后按变更范围复审）

- **F-116-01（P1，AC-02、T-02，R-33 源序）。** 最小反例使用包 `widget App` 的 `Init` 和两个 HTTP 请求，条件为 `Http.get_json("…/left").label == (if true { Http.get_json("…/right").label } else { Http.get_json("…/unselected").label })`。三个端点均可报 `{"label":"same"}`。对照为去除右侧 `if` 后的同一动态比较。通过 `NodeDesktopBridge::load_app`、`open` 和实际 AV，在对照观察 `[/left, /right]`，反例观察 `[/right, /left]`，两者模型计数均为 2。右侧条件值在 `resolve_age_if_value` 解析时通过语句前置发射，早于 `lower_dynamic_equality` 看到左操作数。已有两个裸调用的顺序用例覆盖 MIR 下沉，未覆盖可发射前置语句的操作数。修复后须在同一入口观察 `/left`、被选的右侧、各一次，非选中分支 0 次，保留普通双调用、文本、整数与混合标签对照。检查共享前端的影响和生成的 JavaScript 结果。
- **F-116-02（P1，AC-03、T-06，新增测试成本与准备分离）。** `crates/auto-ui-runtime/tests/plan116_a2vue_sites.rs` 由 `3067ce58` 新增，`p116_build_a2vue_sites` 的常规入口直接执行两次 `run_vite_build`，复用较早记录中 20.13 s 的单例结果。`p116_a2vue_browser_e2e` 在同一 `#[test]` 下再次生成并 Vite 构建两站点，再串行执行两组 Chrome 驱动。重用第 32 轮同基线 Debug 实测，Rust 准备 49.84 s，单例含内部构建和浏览器运行 56.79 s，两站点行为 `failures=0`。按 §9 T-01 冻结的单例上限和测试纪律，显式拆出源码绑定的生成与构建准备，测试消费已准备产物，按独立行为用例安排和实测。保留 020/030 全部既有真实代理、媒体、浏览器断言和失败恢复。逐项记录新增用例的真实耗时，包含启动与清理。
- **本轮复审执行。** `cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --test plan116_t03_project_probe --no-run -j 2` exit 0，准备 38.91 s。随后 `python D:/autostack/plan-artifacts/plan-116/av/t03/review-33-order-probe.py target/debug/deps/plan116_t03_project_probe-5ef6d82fa330be1b.exe`，测试本体直式 0.31 s、反例 0.18 s，命令总计 1.63 s，子进程和 provider 清理包含在命令时间中。两个子进程的测试 runner 均 exit 0，该探针的断言证据为端点调用顺序而非 runner 状态。临时探针和日志 SHA256 分别为 `ea374ea6999bb140…`、`aba2d2116c72be5a…`，无新增仓内用例。
- **验收映射。** AC-01 通过，冻结输入 `40abfb1f..2207806c` 逐路径 diff 空，原样 020 13 文件、030 19 文件。AC-02 部分通过，020 的自然结束、切曲与关闭原始收据，030 长跑的 530 帧、2 个播放边缘、seek 及关闭收据已复核，R-33 求值顺序由 F-116-01 阻断。较早的 030 回灌在确认 seek 前有一次旧时间，确认后定位正确；原 030 公开 smoke 验证最终定位区间，故保留早轮现象和长跑数据，待媒体 owner 继续处理。AC-03 的原两端 Vite/Chrome 行为断言通过，交付测试门由 F-116-02 阻断。AC-04 本轮 `needs_fix`，AC-05 保持待合并。两实施树和依赖版本复核无漂移。
- **规范待复核。** R-33 的 AutoLang 规范条款仍应包含源序，F-116-01 修复后才可核准。在 AutoUI 的 `docs/specs/runtime/ace-package-widgets.md` 补核受控 `video` 与带 `onseek` 的 `progress`、按组件实例路由及关闭回收，保留普通只读 progress 条目。规范写入及统一受影响回归归合并阶段。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 33 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 2207806c / auto-lang c3bf02ca5 | next: work（F-116-01、F-116-02）

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}` | branch: `plan-116-dev` | base_commit: `auto-ui 2207806c`, `auto-lang c3bf02ca5` | code_commit: `auto-ui 3a7922d3220ec2daa38d86d48b02651bbffaa1b0`, `auto-lang e84bd5568fb05485b69e5b9263de9b1139429d71` | dependencies: `auto-web 0cfc7c7`, `auto-down 456c86a` | tasks: T-02, T-06 | next: final review（F-116-01、F-116-02）

- **F-116-01** → 受检 AGE 双动态等值按源码顺序求值 → 旧 `Visit` 将右侧 `if` 的语句提前放入当前语句块。本次在计算等值操作数期间收集右侧语句。两个操作数均为 `Dyn` 且右侧有前置语句时，在释放该语句块前取一次左值。右侧分支使用原有控制流。已通过两个直接调用、右侧 `if`、文本不等/等值、整数和混合类型拒绝对照。新增右侧条件输入的红控实测 `[/right, /left]`，`repair-34-order-red.log` exit 101（`ec14b638f8465089…`）。同一桌面宿主探针的两例绿控均为 `[/left, /right]`，未选中分支零次，模型计数均为 2，见 `repair-34-order-product-final.log`（`59a5b6d2d3c281d3…`）。该探针测试本体 0.40/0.18 s，含 provider 清理命令墙钟 1.404 s，Rust 测试产物准备 38.32 s。因宿主准备缓存缺失的首次重放观察到 `PREPARATION_REQUIRED` 等效拒绝，经 `ace_node_desktop_window --prep-only` 恢复，Rust 准备 20.49 s。
- **F-116-02** → A2Vue 真浏览器用例消费已准备的源绑定产物，每例 ≤10 s → `plan116_a2vue_prepare` 生成原样 020/030、冷建 Vite、准备真实媒体夹具，记录四个仓的源及各站脚本/产物/媒体摘要。两个 Chrome 用例各自启动现有媒体代理并验证准备收据。缺失/旧源产物皆 exit 101、含 `PREPARATION_REQUIRED`，测试入口无构建回退。第一次拆分 020 6.998 s、030 29.313 s，均通过行为断言，030 的首个播放观测已约 25 s。现让 030 等 DOM 就绪，并以原有队列/真实解码行为判断后续就绪，保留全部 11+10 个断言。两项目的冻结文件对 `40abfb1f` 的逐路径 diff 均为空。第一次拆分日志 `repair-34-chrome.log`（`ac5d5ffdcd3e48ad…`）。
- **验证命令与实测。** Windows Debug。下表运行时间包含相应用例自身设置、子进程和清理，Cargo 准备单列。未单独计时的 runner 发现/清理阶段不列为已测。

| 实跑范围 | 结果 | 准备 | 用例/命令运行 |
|---|---|---:|---:|
| `cargo nextest run --offline --locked -p ace-av -p ace-a2x-ts --test conformance --test ts_runtime_and_provider -E 'test(plan116_dynamic_equality) \| test(checked_widget_dynamic_equality_uses_the_runtime_labels) \| test(checked_widget_json_preserves_value_types_and_rejects_bad_inputs) \| test(live_age_package_checks_view_revisions_and_materializes_json_numbers)'` | 5/5，1543 筛除，`repair-34-ace.log` `a068f459f4154426…` | 36.18 s | 0.211 s，AV 源序含新增右条件输入 0.103 s、文本与诊断 0.163 s |
| `cargo nextest run --offline --locked -p ace-a2x-ts --test ts_runtime_and_provider -E 'test(checked_widget_dynamic_equality_uses_the_runtime_labels)'` | 1/1，7 筛除，`repair-34-js-order.log` `df31047d6d85d713…` | 9.85 s | 0.442 s，扩展的生成 JavaScript 用例 0.436 s，依次挂起 `/left`、`/right` 后返回结果 3 |
| `cargo run --offline --locked -p auto-ui-runtime --features ace-bridge --example plan116_a2vue_prepare -j 2 -- D:/autostack/plan-artifacts/plan-116/repair-34-ready` | 020/030 都产出 Vite dist；`repair-34-vue-prepare-final.log` `fc22dba8ca1ab612…` | Cargo 37.91 s | 020 准备 13.400 s（生成 1.749、Vite 10.986）；030 准备 4.210 s（生成 0.987、Vite 2.816） |
| `PLAN116_A2VUE_PREPARED=<上述目录> cargo nextest run --offline --locked -p auto-ui-runtime --features ace-bridge --test plan116_a2vue_sites --run-ignored only --test-threads 1 --status-level pass --success-output final` | 2/2，0 筛除，两个 `failures=0`，`repair-34-chrome-final.log` `4210c36d57238a68…` | 1.08 s | 10.883 s；新用例 `music_player_020_in_chrome` 11 项 5.866 s，`video_player_030_in_chrome` 10 项 5.015 s |

- 冷重编说明：第一次 Rust 准备失败，运行中发现增量对象路径被清空。该失败保留在 `repair-34-browser-compile.log`。原 Debug 配置冷构建 4m38s 成功。两个浏览器用例无本地编译工作。原样 AV 全行为证据沿用第 27、32 轮。R-33 的修补路径只涉及右操作数带前置语句的双动态等值，冻结播放器相关比较为直接读取；本轮独立桌面宿主复跑覆盖该新增路径。复审/合并统一受影响回归及规范落地仍待执行。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 34 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 3a7922d3 / auto-lang e84bd5568 | next: review（F-116-01、F-116-02）

2026-11-25 stage: review | review_scope: final | reviewer_identity/limitations: 在实施会话内复审，另构造桌面宿主输入和重跑浏览器判据 | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-116/{auto-ui,auto-lang}` | branch: `plan-116-dev` | reviewed_commit: `auto-ui 3a7922d3220ec2daa38d86d48b02651bbffaa1b0`, `auto-lang e84bd5568fb05485b69e5b9263de9b1139429d71` | base_commit: `auto-ui 40abfb1f47732b4a65f592a3680fac9988ad6033`, `auto-lang bced4dd79` | dependency_revisions: `auto-web 0cfc7c78446650631d244a9ea442d28635072958`, `auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e` | spec_inputs: `m2-dynamic.md` SHA256 `660e882ca4e0754…`, `m2-autoui.md` `9fea03df960f5585…`, `ace-package-widgets.md` `100e115099e7bec…` | acceptance_results: AC-01/02/03/04 pass | pending_closeout_gates: AC-05、T-05/T-08、统一受影响回归、主线规范与归档、落主核验与清理 | findings: F-116-01/F-116-02 closed | next: merge

- **F-116-01。** 检查修复只在受检 AGE 等值算子的两个 `Dyn` 输入且右侧产生前置语句时插入左值绑定。复用第 34 轮原反例正反结果，新用相同真实桌面包入口验证 `if false` 的 `==` 和 `!=`，请求均为 `/left`、`/else` 各一次，模型结果分别为 2 和 0。左侧 HTTP 503 只请求 `/failed-left`，模型进入 catch（-1）。零次请求非选中分支。`python review-35-order-holdouts.py target/debug/deps/plan116_t03_project_probe-5ef6d82fa330be1b.exe` exit 0，复用第 34 轮准备，三个探针均 0.16 s，命令墙钟 1.190 s。脚本/日志 SHA256 `c68cde3bd51dfd2a…`、`437bf3f8e5270d75…`。
- **F-116-02。** 浏览器入口验四仓现有源码及准备产物摘要，再启动真实媒体代理和 Chrome。前置缺失及过期的第 34 轮具名拒绝有效，代码无触发 Vite 构建的路径。030 仅替换导航等待条件，仍单独验证解码、暂停、seek、坏媒体恢复和本地文件选择。重用 `repair-34-ready` 新鲜 Vite 产物，复跑第 34 轮的 `plan116_a2vue_sites` nextest 命令，2/2，0 筛除，020 的 11 个断言 7.157 s，030 的 10 个断言 5.329 s，均 `failures=0`。Cargo 准备 2.24 s，runner 12.487 s，发现与清理分项未单列。`review-35-chrome.log` SHA256 `4145ebb002ff2a12…`。
- **受影响语言回归。** 用第 34 轮 `ace-av` + `ace-a2x-ts` 的 5 例过滤重跑，5/5、1543 筛除，Cargo 准备 53.35 s，runner 0.160 s。现有 AV 源序、双文本/整数和混合诊断、已有 Vue JSON 及 AV JSON 用例通过。扩展的 AV 源序和生成 JavaScript 源序用例本次 0.086 s、0.157 s，文本/整数/混合诊断 0.113 s。`review-35-language.log` SHA256 `36c7488690ca7120…`。本轮只增加仓外复审探针。
- **验收与规范。** AC-01 原项目 13/19 个冻结文件仍逐路径相同，四仓干净。AC-02 沿用第 27、32 轮原样 AV 收据以及第 33 轮关于 seek 确认前旧时间回报的范围核验，本轮重跑受影响的真实桌面包分支、AV、生成 JavaScript。AC-03 两个 Browser 门均完成。两项 prior finding 均已修复，AC-04 通过。复核后的规范增量位于 §5，合并在主线应用并验源。现有用户改动 `docs/plans/README.md` 保持原内容，合并阶段处理主检出协调。AC-05 待可消费版本落主、W1 与双端收据、归档和清理。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 35 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 3a7922d3 / auto-lang e84bd5568 | next: merge（T-05、T-08）

第 35 轮核准的 §5 规范增量正文 UTF-8/LF SHA256 `b3ad95a90b778c375518bfbc3a711c9555faf9122352debb57a0c60f6075973a`。

2026-11-25 stage: merge | plan_id: PLAN-116 | plan_revision: r1 | outcome: needs_fix | checkpoint: preflight | reviewed_commit: `auto-ui 3a7922d3220ec2daa38d86d48b02651bbffaa1b0`, `auto-lang e84bd5568fb05485b69e5b9263de9b1139429d71` | main_tips: `auto-ui ea5fd88c97dd91847b45bb1d340137f9cb7aeb82`, `auto-lang c990eec6d4d525d4e642d757f87ae681a0637475` | working_tips: `auto-ui 3a7922d3`, `auto-lang 30540b96b07c3327a406d939a3db0317b6a8fd6e` | next: work（主线集成冲突与双端复验）

- **AutoLang 已等价重基。** 在 `D:/autostack/.wt/ui-116/auto-lang`，`git rebase master` exit 0。`git range-diff bced4dd79..e84bd5568 master..HEAD` 25/25 条均为 `=`，R-33 的两条映射为 `c3bf02ca5 → a468bd104`、`e84bd5568 → 30540b96b`。`git merge-base --is-ancestor c990eec6d HEAD` exit 0。日志 `merge-36-auto-lang-range-diff.log` SHA256 `6b496eb33856e71c…`。保留新工作树基线；原第 35 轮收据继续证明旧联合输入。
- **F-116-03（主线集成，AC-02/03/04，T-02/03/04/06/07）。** AutoUI `git merge-tree --write-tree --name-only master HEAD` exit 1。冲突范围 12 个文件：`ace_node_desktop_window.rs`、`ace_node_desktop.rs`、`ace_node_desktop/{package_view,widgets}.rs`、`ace_package_bridge.rs`、`ace_package_bridge/{frame,live}.rs`、`ace_package_sfc.rs`、`ace_route.rs`、`ace_source_prep.rs`、`ace_state_bridge.rs`、`ace_vue_script.rs`。实际 `git -c rebase.autoStash=false rebase master` 在回放 `3067ce58` 时即因 `widgets.rs`、`ace_source_prep.rs`、`ace_vue_script.rs` 三处重叠 exit 1。已中止此次尝试，确认 AutoUI 工作树干净且仍为 `3a7922d3`。预演/重放日志 SHA256 `a5ce6174da8e0e7a…`、`d12e615d8d9c2bf6…`。
- **修复边界。** 同一 `ui-116` 工作树内适配现有主线 package/live/路由和 Vue 生成机制，保留 PLAN-112/117/118/119 已交能力，并在处理主线新增的组件状态/媒体分派时按原有公共合同给出对照。重新绑定原样 020/030 的 AV/Iced、动态等值、A2Vue 冷准备和浏览器断言。AutoUI 主线中两个原示例目录相对 `40abfb1f` 的逐路径 diff 为空，T-01 冻结记录可复用。初选 AutoLang 合并组 `ace-source`、`ace-av`、`ace-lowering`、`ace-a2x`、`ace-stdlib`，集成后按最终影响核定。两仓默认分支、三份规范、归档与清理仍待交付，本轮只跑 Git 预检与重基验证，没有执行产品测试。主检出 `docs/plans/README.md` 的既有改动保持原内容。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 36 | from: merge | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 3a7922d3 / auto-lang 30540b96b | next: work（F-116-03 主线集成及影响复验）

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | finding: F-116-03 | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | code_commit: auto-ui 76ff18e81a38aeb01df9ea68aabadd18923aa1ff / auto-lang dc1a305ea51d5b9ee250f3844587bc6e5563d8e0 | base_commit: auto-ui c12ca867 / auto-lang 714baf23d | dependencies: auto-web 0cfc7c7 / auto-down 456c86a | task_ids: T-02, T-03, T-06 | next: final review

- **冲突处理。** AutoUI 在 c12ca867 上重放旧 18 条提交，保留主线的 PLAN-112 store helper、后端导入、文件授权、画布 hit/pen、焦点、快捷键和每实例 HTTP 派发。将 HTTP 初始化接入既有 provider，将媒体回报和脚本输入接入同一队列，按各自规则校验。桌面预算同时保留主线绘制限制和 64 MiB 槽。R-23 保持 AV 取消契约，030 的 Vue 本地文件选择通过。AutoLang 在 714baf23d 上 25/25 补丁等价，R-33 对应 e04d415f8 与 dc1a305ea。两仓默认分支随后新增的提交只改其他计划文档。Git 对照见 rebase-37-auto-ui-final-range-diff.log（d1355b67a706141e…）和 rebase-37-auto-lang-final-range-diff.log（a4287bf895f7f263…）。020/030 对 40abfb1f 的原样路径 diff 为空。
- **集成后发现并修复。** 初构建后两应用装载分别以 source.view-escape 和 source.move-required 拒绝。主线 store prep 将空 []str 改成了具所有权约束的 List<str>。5422f2a7 保留空文本列表的原生 AGE 动态解释，[]int/[]Rec 的主线转换通过。真实库装载 020 有 393 首，030 有 14 项和 3 组。020 Chrome 初跑循环模式取不到文本（37.368 s），生成物对照表明主线语句拆分使用 UTF-8 首字节重建 Unicode。a5403c7d 按字符读取并保留字符串转义。修复后 11 项全过，但浏览器关闭卡住，已停止该用例的专属 Node 进程，失败计时 91.949 s。ee774661 先释放媒体连接再关闭浏览器，行为通过但 020 仍为 19.898 s。76ff18e8 改为等待真实曲目可见，实测 5.606 s 和 5.284 s，原 11 项全部保留。失败和慢跑见 rebase-37-chrome.log（597f50f38a63e2c4…）、rebase-37-utf8-chrome.log（adcff7b1944b38dd…）及 rebase-37-final-chrome.log（cff5b57aad5d2a4e…）。
- **原样 AV/Iced。** 同一集成 Rust 源的窗口产物 SHA256 0aa1df2d4ac904ed…。020 播放、暂停、恢复、前后换曲及 316.93332/323.22177 s 元数据出现在 1410 帧的组合重放中，定位在关窗前未确认（rebase-37-020-transport.json，9e1055e29805069f…）。静音独立曲末重放用 1:click:0:20,440:send:0:SeekFraction:0.98,2250:close，2281 帧 108 次派发，316.75735 s 确认前收到 14 次旧 OnTime，确认时标签 05:16 / 05:23。之后 OnEnded 切到第 2 首并回报 316.93332 s。列表末尾停播的首次实测沿用第 27 轮。030 重放 5:click:0:29,150:click:0:27,265:click:0:27,390:send:0:SeekFraction:0.5,515:close，531 帧 29 次派发，暂停/恢复边缘完整，50% 定位确认为 24.7145 s。早一轮 030 在确认前收到 1 次旧 OnTime，最新重放确认前无该现象。两例正时长进度误差分别小于 0.000007 和 0.000006 个百分点，关闭后模型和动作表清空，错误、迟到、过期计数为零。收据 rebase-37-final-020-near-end.json（2d9477023e4aa90d…）及 rebase-37-final-030-transport.json（f0deab30a5db417e…）。
- **本轮命令和耗时，Windows Debug。** 测试发现和独立进程清理分项未观测。Chrome 020 另计脚本自身的启动、断言和清理。

| 实跑模块和入口 | 结果 | 准备 | 执行和总墙钟 |
|---|---|---:|---:|
| cargo check --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --example ace_node_desktop_window -j 3 | exit 0，rebase-37-check.log cb3dd27deb2bd0b9… | 4m58s | 仅编译检查 |
| cargo build --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --example ace_node_desktop_window --example plan116_a2vue_prepare -j 3 | exit 0，UTF-8 修复后，rebase-37-utf8-build.log c7a21c571139cef1… | 71 s | 命令 72.040 s |
| ace_node_desktop_window --project，真实 E:/Music、E:/Video 与 Windows mpv | 020 组合重放、020 独立曲末、030 最终重放均 exit 0，按上述收据核验 | provider 已显式准备 | 39.894 s / 61.187 s / 15.726 s |
| cargo nextest run --offline --locked --build-jobs 3 -p auto-ui-runtime --features ace-bridge,mpv-widget --lib --test plan116_av_app_host --test plan116_av_app_http --test plan116_av_app_natives --test plan116_av_package_media --test plan116_av_media_widget --test plan112_a2vue_lane_store -E 'test(~p112_types_bracket_lists_in_the_store_model_only) \| test(~plan119_guard_return_becomes_flag_and_guarded_rest) \| binary(~plan116_) \| binary(=plan112_a2vue_lane_store)' --test-threads 1 | 25/25，2902 筛除，rebase-37-final-runtime.log e1f2c158eaec773b…，实验后仅改浏览器驱动 | 1m46s | runner 6.493 s，命令 114.034 s |
| plan116_a2vue_prepare D:/autostack/plan-artifacts/plan-116/rebase-37-timed-ready | 两站从冻结源生成及 Vite 构建，rebase-37-timed-prepare.log 9d9ed30403131b39… | Rust builder 41.56 s | 020 18.237 s，030 6.916 s，命令 25.255 s |
| PLAN116_A2VUE_PREPARED 指向上述目录，cargo nextest run --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --test plan116_a2vue_sites --run-ignored only --test-threads 1 --status-level pass --success-output final | 2/2，无筛除，020/030 各 failures=0，rebase-37-timed-chrome.log 84a2331a668c66dc… | 1.81 s | runner 9.789 s，命令 12.560 s |
| 上述 Chrome 命令加 -E 'test(~music_player_020_in_chrome)' | 1/1，1 筛除，failures=0，rebase-37-timed-chrome-repeat.log 60e6883a9984b251… | 0.98 s | runner 5.285 s，命令 7.525 s |

- **用例成本。** 020 的 11 项共 5.606 s（JS 启动 1.156 s、断言 3.463 s、清理 0.215 s），重放为 5.284 s（0.810 / 3.471 / 0.347 s）。030 的 10 项共 4.181 s。两个扩充的源预处理用例为 0.067 s（空 []str 的原生动态解释）和 0.142 s（守卫早退重写保全中文文本）。各 PLAN-116 回归的用例耗时见上述 runner 记录，桌面每例 0.147–0.337 s，Chrome 两例均在 10 s 内。另 6 项为主线 PLAN-112 对照。
- **交复审。** AC-01/02/03 已在集成源码上复验。原第 34/35 轮的 R-33 AV、生成 JavaScript 和真实 HTTP 源序收据按 AutoLang 等价补丁复用。AC-04/05 留给新冻结版本的复审、合并和下游交接。双实施树 git status 干净，git diff --check 及 Windows wt-guard.ps1 通过。默认分支原有 docs/plans/README.md 改动保持原内容。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 37 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 76ff18e8 / auto-lang dc1a305ea | next: final review（F-116-03）

2026-11-25 stage: review | review_scope: final | reviewer_identity/limitations: 同实施会话复审，独立构造原样 020 宿主队列顺序并重新运行 Chrome | plan_id: PLAN-116 | plan_revision: r1 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | reviewed_commit: auto-ui 76ff18e81a38aeb01df9ea68aabadd18923aa1ff / auto-lang dc1a305ea51d5b9ee250f3844587bc6e5563d8e0 | base_commit: auto-ui c12ca8672d0906c15d3c95a087ffe87c81c6e97d / auto-lang 714baf23d9d7cd1c0d2bd9c8c3f144cad276df9c | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: ace-package-widgets.md SHA256 100e115099e7bec… / m2-dynamic.md 660e882ca4e0754e… / m2-autoui.md 9fea03df960f5585… | findings: F-116-04, F-116-05, F-116-06 | next: work T-02/T-03/T-06

- **F-116-04（P1，AC-02，T-02/T-03）。** 原样 020 从真实 native media back proxy 读取已准备的四曲 WAV 库，以 NodeDesktopBridge::load_app/open 与 AceNodeDesktopWindow::view/on/step 进入产品包面。先取第 1 首当前 Video 投影上的 OnEnded 或 OnDuration(123.0)，随后在处理队列前先送当前原生 Next 按钮消息，再送旧回报。没有 mpv 调度参与，回报顺序由探针固定。仅 Next 的对照是 index=1、duration=0、dispatches=[Next]。旧结束回报反例得 index=2、dispatches=[Next, OnEnded]。旧元数据反例得 index=1、duration=123、dispatches=[Next, OnDuration]。两例 stale=0。代码在 ace_node_desktop.rs 的 PackageMedia 入队入口忽略消息原修订和目标，随后只凭当前帧的元素路径和事件键重新解析回报。换曲保留这两个值，因此会把旧源报告发给新曲。同源跨修订对照连续两次用初始捕获的 metadata，仍保持 index=0、duration=123，均送达。修复闭合判据是旧源回报在已入队或换源之后送达时均不得覆盖新曲或误触发续播。同源帧刷新、新源正常回报及会话关闭仍需有对照。该反例解释 R-31 的一种宿主路径。早期真窗是否另有 mpv 时序原因仍未定位，同源定位确认前的旧 OnTime 也需按原验收口径区分。
- **F-116-05（P1，AC-02/04，T-02/T-03）。** 相同原样 020、同一宿主入口，安装 tick=1、target=usize::MAX 的脚本点击，再通过窗口入队真实 Next 按钮点击。最后唯一派发是 Next，index=1、stale=1，说明脚本点击已拒收。script_settled 却为 true。已有未知脚本目标对照在没有指针事件时通过。ace_node_desktop.rs 步进时对非媒体输入都递增脚本结算使用的 consumed_events，真实点击因而替代未送达的脚本步骤。修复后此组合应保持脚本未结算，并覆盖合法脚本点击、Send、主线 TypeText/Tap/Pen 的结算及既有普通指针时效规则。
- **F-116-06（P1，AC-03/04，T-06）。** 复用第 37 轮 rebase-37-timed-ready 两站，四仓源及产物摘要经测试入口重验。两站 21 项断言全过，但 Debug 下 music_player_020_in_chrome 耗时 13.754 s，超过 10 s。其 Node 计时为启动 0.907 s、行为 3.478 s、清理 8.445 s。追加的 pw:api/pw:browser 跟踪次跑耗时 5.577 s、清理 0.171 s，其中 Chrome 正常退出约 0.151 s。它证明快速路径存在，未捕获慢次跑中的退出子阶段。后续按可观测、可重复的浏览器资源回收诊断慢点，保原断言、真实代理、独立准备和无残留进程，按用例总时限复验。前一轮的停止、修复和两次快速记录均保留。
- **复核结果。** AC-01 通过，原样 020/030 相对 40abfb1f 的逐路径 diff 空，四仓按上述版本冻结并干净。F-116-03 的 Git 冲突处理本身通过，AutoLang 25/25 补丁等价，R-33 双动态等值与源序仍由第 34/35 轮有效证据覆盖。AC-02 中当前媒体路径与脚本结算由 F-116-04/05 阻断，保留已验证原播放器正常路径、HTTP 取消和权限相关证据。AC-03 行为通过，020 成本由 F-116-06 阻断。AC-04 未通过。AC-05、统一受影响回归、规范落主和归档待修复后处理。规范增量文字与第 35 轮通过版本一致，本轮按节正文去首尾空白、UTF-8/LF 的 SHA256 为 d182f055f11ae2a17e95938b0bc2cf24cb17bbf10ac856eb52467d564f3305ed。三份现行规范输入未漂移。主检出 docs/plans/README.md 既有未提交改动保持原内容。
- **本轮验证，Windows Debug。** 未新增仓内用例。复审探针在计划暂存区显式用 rustc 链接当前产物 libauto_ui_runtime-55c7448980966a7e.rlib，使用既有 UI980 provider。原样入口 examples/ui/020-music-player/src/front/app.at，媒体根 rebase-37-timed-ready/media/020-music-player。编译先修正探针 i32 类型和 Windows 依赖库搜索位置，两次成功准备 24.345 s、30.060 s。探针源码 review-38-media-source.rs（6abd964c3cabac7d…）。四个原始模式 next-only、same-source、late-end、late-metadata 分别 exit 0/0/101/101，墙钟 8.992/11.197/10.521/10.035 s。补充 pointer-settlement exit 101，墙钟 14.297 s。反例日志哈希分别为 076a4b000708df10…、1be94068835f44e4…、1b387ca13b3b0e1b…。这些是临时复审探针，墙钟含四曲 HTTP 装载和实际宿主初始化。未分测其发现、退出回收。

| 本轮执行入口 | 准备 | 测试与计数 | 总墙钟 |
|---|---:|---|---:|
| cargo nextest run --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --test plan116_av_app_http --test plan116_av_app_host --test plan116_av_package_media，过滤取消在途、拒未知脚本目标、脚本跨模型帧、媒体按所有者派发，--test-threads 1 | 1.57 s | 4/4，10 筛除，runner 1.362 s，各例 0.342/0.334/0.435/0.249 s | 5.208 s |
| cargo nextest run --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --test plan116_a2vue_sites --run-ignored only --test-threads 1 --status-level pass --success-output final --no-fail-fast | 0.84 s，消费已准备产物 | 2/2，0 筛除，runner 20.880 s。020/030 为 13.754/7.125 s，断言 11/10 项均通过。020 清理 8.445 s，成本未过 | 22.548 s |
| 同一 Chrome 入口加 -E 'test(~music_player_020_in_chrome)'，A2TS_NODE 以临时包装记录 pw:api,pw:browser | 1.12 s | 1/1，1 筛除，runner 5.578 s，用例 5.577 s | 7.615 s |

- 测试发现与独立进程清理分项未单测，020 的脚本内部清理单列见上。原始收据位于 D:/autostack/plan-artifacts/plan-116/，review-38-controls.log（b5565422b33c15c5…）、review-38-chrome.log（9b24807a8901237b…）、review-38-chrome-trace.log（12303e2a0ab67bf7…）及 review-38-chrome-browser.trace（d6fc9cdf5867942d…）。统一回归本轮未启动。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 38 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui 76ff18e8 / auto-lang dc1a305ea | next: work（F-116-04、F-116-05、F-116-06）

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | findings: F-116-04, F-116-05, F-116-06 | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | base_commit: auto-ui 76ff18e81a38aeb01df9ea68aabadd18923aa1ff / auto-lang dc1a305ea51d5b9ee250f3844587bc6e5563d8e0 | code_commit: auto-ui fec5c3a90d144f8a2bcad93b2319c97b54a2593e / auto-lang dc1a305ea51d5b9ee250f3844587bc6e5563d8e0 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02, T-03, T-06 | next: final review

- **F-116-04。** 先前回报只按路径和 MediaKey 重选目标，路径在换曲后仍有效。e63c1bdd 让已发布的连续播放源及其受检绑定共用一代，回调、宿主队列的接收和取用均核对代号。源变更、绑定更换或离开后重新进入会产生新代，回到同一 URL 也不会承接第一次的回调。Iced 事件泵按 mpv 已应用的源过滤尚未上送的批次，提交新源时清空旧批次。第 38 轮同一探针重链后，next-only 和 same-source 对照保持原值。两个上一源反例都只派发 Next，index=1、duration=0、stale=1。新永久用例覆盖排队后换源、换源后才收到旧回调、新源正常上行、A→B→A 与关闭后迟到。原样 020 的 393 曲真窗组合重放中，Next/Prev/OnEnded 都切到预期曲目并得到正确的 316.93332/323.22177 s 元数据。316.75735 s 定位确认前还收到同一源 10 次旧 OnTime，确认后曲末正常。此修复关闭第 38 轮复现的宿主串源路径。更早真窗的偶发元数据是否另有 mpv 层时序原因仍未确证。
- **F-116-05。** e63c1bdd 把真实输入和脚本输入的来源标志贯穿包面及原 provider 队列。只有脚本项被取用才计入结算，跨模型帧的额外放宽仍限于脚本点击。第 38 轮的 pointer-settlement 探针在唯一派发 Next、stale=1 时得到 script_settled=false。永久用例锁定该反例，既有脚本点击、Send、未知目标、普通指针时效和旧 provider TypeText 对照通过。031 Paint 同宿主控制验证观察到 HexInput → SurfDown → SurfMove → SurfUp → PaintHit，零 stale 和错误，窗口按脚本结算退出。最初误用 --project 停在该入口的 storage 预处理边界。改用原 --source 后首跑要求 25 个展示帧，实际有 4 帧且 script_settled=true。复跑采用归档门的至少 1 帧，五个实际派发全部保留。
- **F-116-06。** 第 38 轮慢次跑 8.445 s 位于清理阶段，常规近似 0.17 s，真实慢点未在跟踪快跑复现。fec5c3a9 由测试持有只绑定回环地址的 Chrome 服务器和进程句柄，在 finally 中先关闭媒体入口。正常退出超过 600 ms 时回收本例启动的整个浏览器进程树，并核对其退出状态。保留 020 原 11 项行为断言和真实代理。单独重建四仓绑定的两站后，正常跑 020/030 分别 5.555/4.049 s。用仓外临时 Node/Playwright 包装把正常退出挂起，020 仍在 5.464 s 完成，TIMING 显示 forcedExit=true、cleanupMs=828。正常 020 清理 150 ms。复跑后未发现 Playwright 启动的 Chrome 进程。
- **原样 AV/Iced。** 窗口产物 SHA256 bd365d8432abcea3…，带 ace-bridge,mpv-widget。020 用真实 E:/Music、393 曲、2285 帧、109 次派发，脚本 1:click:0:20,120:click:0:15,235:click:0:15,350:click:0:16,500:click:0:14,770:send:0:SeekFraction:0.98,2250:close，确认暂停恢复、前后换曲、seek 和曲末自动续播。窗口证据 stale=10、late=0、errors=[]，脚本所需事件均派发。030 用真实 E:/Video、14 个视频/3 组、531 帧、31 次派发，脚本 5:click:0:29,150:click:0:27,265:click:0:27,390:send:0:SeekFraction:0.5,515:close，暂停恢复回报完整，50% 定位到 24.7145 s，stale=0、late=0、errors=[]。两个会话关闭后状态和动作表清空。证据 repair-39-020-window.json（cbb5de194eed0a72…）与 repair-39-030-window.json（6fd0cb6bc5ef43a4…）。列表末尾停播的完整场景沿用第 27 轮，当前重放再次验证自然结束和正确换源。
- **本轮实跑，Windows Debug。** 不另推算测试发现与独立进程清理耗时。阶段计时可精确取得时单列。上一轮红控保留。

| 模块/执行入口 | 准备 | 执行和结果 | 总墙钟 |
|---|---:|---|---:|
| cargo build --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --example ace_node_desktop_window --example plan116_a2vue_prepare -j 3 | 2m34s | exit 0，repair-39-build.log e72ae2fc53831af2… | Cargo 2m34s |
| cargo nextest run --offline --locked --build-jobs 3 -p auto-ui-runtime --features ace-bridge,mpv-widget --test plan116_av_package_media --test plan116_av_app_host --test plan116_av_app_http --test ace_node_desktop，选全部前两模块及 HTTP 关闭取消、旧 provider 文本输入，--test-threads 1 | 1m05s | 13/13，15 筛除，runner 2.759 s，repair-39-runtime.log 236265ea35fc1a49… | 68.956 s |
| 第 38 轮 review-38-media-source.rs，以新同树产品 rlib 重链，执行 next-only/same-source/late-end/late-metadata/pointer-settlement | 21.792 s | 5/5，墙钟各 8.869/9.848/11.981/11.349/9.728 s，含原工程装载和必要的队列等待。仓外复审探针复用，无新增产品用例 | 逐例见前列 |
| ace_node_desktop_window --project 真实 020/030，分别用上文脚本 | 复用显式准备 provider 和例程 | 2/2 exit 0 | 60.906 / 15.229 s |
| ace_node_desktop_window --source examples/ui/031-paint/src/front/app.at --min-frames 1 --script 1:type:0:15:#FF0000FF,4:pen:0:5:10:10:start,8:pen:0:6:15:15:move,12:pen:0:7:20:20:end,16:tap:0:4:210:50 | 同上 | exit 0，五项按序，repair-39-paint-script-confirmed.json c11916900393739c… | 25.875 s |
| plan116_a2vue_prepare D:/autostack/plan-artifacts/plan-116/repair-39-ready | 上述 Rust 构建 | 两原项目各自 Vite 构建 exit 0，020 11.032 s、030 3.909 s，repair-39-vue-prepare.log 6edb8b3b3360db34… | 15.090 s |
| cargo nextest run --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --test plan116_a2vue_sites --run-ignored only --test-threads 1，PLAN116_A2VUE_PREPARED 指向上述产物 | 16.63 s | 2/2，0 筛除，runner 9.610 s，例 5.555/4.049 s，repair-39-chrome.log 7d9a399818928ed0… | 29.344 s |
| 同一浏览器入口选 music_player_020_in_chrome，A2TS_NODE 包装注入正常退出挂起 | 0.78 s | 1/1，1 筛除，runner 5.464 s，repair-39-chrome-forced.log 2031481342688240… | 7.052 s |

- **两项新增永久用例。** plan116_av_package_media::old_video_reports_cannot_cross_a_source_change_or_return_to_the_same_url 验证两种旧回报、换回同 URL、有效新回报和关闭后迟到，Debug 0.258 s。an_ordinary_pointer_click_does_not_settle_a_refused_scripted_click 验证真实指针送达、无效脚本拒收和未结算，Debug 0.253 s。两项含设置和清理均小于 10 s。Chrome 保留原 21 项行为断言，正常与挂起退出对照均过成本线。真实窗口及复审探针属于已有验收和诊断运行。
- **交复审。** AC-01/02/03 本轮受影响路径复验通过。R-33 的冻结实现与两个原项目源码未变，保留第 34/35 轮动态比较及源序和第 37 轮集成证据。§5 更新同源回报和脚本结算的已有合同。双树 Git 状态干净，diff 检查和 Windows worktree guard 通过。旧媒体时间的观测已保留供复核。受影响统一回归、规范落主、下游交接及归档归复审和合并阶段。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 39 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui fec5c3a9 / auto-lang dc1a305ea | next: final review（F-116-04、F-116-05、F-116-06）

2026-11-25 stage: review | review_scope: final | reviewer_identity/limitations: 同一实施会话，复查原始记录并另构造卸载重挂、慢退出对照 | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | reviewed_commit: auto-ui fec5c3a90d144f8a2bcad93b2319c97b54a2593e / auto-lang dc1a305ea51d5b9ee250f3844587bc6e5563d8e0 | base_commit: auto-ui c12ca8672d0906c15d3c95a087ffe87c81c6e97d / auto-lang 714baf23d9d7cd1c0d2bd9c8c3f144cad276df9c | repair_base: auto-ui 76ff18e8 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: ace-package-widgets.md SHA256 100e115099e7bec… / m2-dynamic.md 660e882ca4e0754e… / m2-autoui.md 9fea03df960f5585… | acceptance_results: AC-01/02/03/04 pass | findings: F-116-04/05/06 closed | pending_closeout_gates: AC-05, T-05/T-08 | next: merge

- **F-116-04。** 检查代号出自已发布的连续帧，来源/绑定改变时更新。入队、帧更新清扫和步进取用各自验证身份，渲染器只将应用源的挂起批次交给同源回调。核对第 39 轮原样 020 的重放日志，旧结束和旧元数据反例均只派发 Next，index=1、duration=0、stale=1，同源回报对照送达。复审重跑现有用例覆盖切源后迟到、A→B→A、新源上行和关闭。另构造同源卸载/重挂的组合，在原 URL 的 Void→Video 过渡中，捕获的旧时长回调只增加一次 stale，新挂载的回调写入 49.4 s。真实窗口收据再核 020 的 2285 帧、109 次派发，四次元数据依次为 323.22177 / 316.93332 / 323.22177 / 316.93332 s，曲末续播成功。030 的 531 帧、31 次派发，暂停/恢复边缘完整并定位至 24.7145 s。两会话均在关闭后清空状态和动作表。020 确认定位前仍有同源旧时间，定位确认和曲末 oracle 通过。早期真窗偶发旧时长的 mpv 层根因未由本轮确证，当前复跑无错配。
- **F-116-05。** 包面及旧 provider 队列都根据脚本来源计数。已核查脚本点击的结构适配未扩到真实指针、笔或键。原样 020 的混合输入探针只派发真实 Next，无效脚本 stale=1，script_settled=false。复审重跑同类永久对照、同结构脚本点击和媒体 typed Send、旧 provider 多实例文本输入及 HTTP 关闭取消。第 39 轮 031 Paint 的同版二进制实测五项按序派发作为笔和画布路径对照复用。
- **F-116-06。** 检查正常、挂起及脚本异常会进入 finally 的关闭路径。Vite 仍由显式准备例程生成，测试验证源和产物收据后启动真实代理和 Chrome。复审复用冻结的 repair-39-ready，正常 020/030 分别 5.290/4.177 s，原 11+10 项均通过。再次注入正常退出挂起，020 为 5.911 s，forcedExit=true，清理为 0.888 s。正常 020 清理为 0.186 s。退出时检查了专用 Chrome 子进程退出；事后枚举无 Playwright 测试 Chrome 残留。
- **验收与规范。** 两个原样来源相对 40abfb1f 的逐路径 diff 空，四仓干净，今轮 Rust 稳定 Debug，AC-01 通过。AC-02 包含原样窗口、拒收/保留、HTTP 和 close、文件权限以及此前未变的 R-33 动态文本与求值次序对照。AC-03 两个真实浏览器的行为与费用线通过。AC-04 核准受检媒体的连续来源与脚本计数，将 §5 的语义适配明确限于“脚本点击”，与用户原 R-30 一致。三份现行 Spec 源与第 38 轮一致，实际写入归合并阶段。AC-05 待统一受影响回归、快进落主、W1 和 Vue 双端交付行、规范持久化与归档清理。两仓对当时主线的 Git merge-tree 预检均 exit 0。AutoLang 冻结后主线额外的 PLAN-1099 AV conformance 项进入合并后的组运行。
- **合并回归范围。** AutoLang 选择 ace-source（受检语法、resolver、verify）、ace-av（live 包会话、HTTP 和执行）、ace-lowering（HIR 等值下沉）、ace-a2x（含实际 ace-a2x-ts 执行消费者）、ace-stdlib（math 标准操作及装配）。通过现行 cargo t 固定组入口验证合并后的范围，平台和性能排除按仓规列明。AutoUI 相关范围包括 plan116_av_app_http、plan116_av_app_host、plan116_av_app_natives、plan116_av_media_widget、plan116_av_package_media、相关桌面/媒体模块和双 Chrome 入口，按内容和配置身份复用仍有效的真窗及浏览器收据。未启动统一回归。主检出已有的 docs/plans/README.md 改动保持原内容。

| 本轮执行入口 | 准备 | 执行结果 | 总墙钟 |
|---|---:|---|---:|
| AutoUI cargo nextest run，ace-bridge,mpv-widget，plan116_av_package_media 全部及 plan116_av_app_http 的关闭取消、ace_node_desktop 的 p980_u01 输入，经 -E 选取，--test-threads 1 | 1.87 s | 8/8，15 筛除，runner 2.831 s。用例 0.269–0.456 s | 6.417 s |
| 仓外 review-40-media-remount.rs，rustc --test 链接当前 libauto_ui_runtime-55c7448980966a7e.rlib，--exact remounting_the_same_url_cannot_revive_an_old_callback --test-threads 1 | 27.891 s | 1/1，6 筛除，runner 0.27 s | 测试命令 0.528 s |
| cargo nextest run，ace-bridge,mpv-widget，--test plan116_a2vue_sites --run-ignored only --test-threads 1 --status-level pass --success-output final --no-fail-fast，PLAN116_A2VUE_PREPARED=repair-39-ready | 0.93 s | 2/2，0 筛除，runner 9.468 s，020/030 5.290/4.177 s | 11.552 s |
| 上述 Chrome 入口，筛选 music_player_020_in_chrome，A2TS_NODE 注入挂起关闭 | 1.15 s | 1/1，1 筛除，runner 5.912 s，单例 5.911 s | 8.653 s |

- 本轮未新增仓内用例。第 39 轮新增的两例在本轮分别为旧视频来源回报 0.337 s、指针不可结算脚本 0.332 s。Chrome 指定独立准备，单例耗时计设置和退出。runner 发现和单独进程清理未细分，媒体源卸载探针只作独立反例补充。日志在 D:/autostack/plan-artifacts/plan-116/，review-40-runtime.log（d7cb5aed6edcc532…）、review-40-media-remount.rs（5230cb44d3ee5543…）、review-40-media-remount.log（b27993b8987894cf…）、review-40-chrome.log（fb04295874569181…）、review-40-chrome-forced.log（df3e6912bf3dd20f…）。

第 40 轮核准的 §5 规范增量，按正文去首尾空白、UTF-8/LF 的 SHA256 为 851921c3de8847aad0103043b213233b633d7ce2d1bb091479b90b32b7c28985。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 40 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: auto-ui fec5c3a9 / auto-lang dc1a305ea | next: merge（T-05、T-08）

### 2026-11-25 第 41 轮：合并固定组发现类型化列表回归

2026-11-25 stage: merge | key: PLAN-116:r1 | outcome: needs_fix | reviewed_commit: AutoUI fec5c3a90d144f8a2bcad93b2319c97b54a2593e / AutoLang dc1a305ea51d5b9ee250f3844587bc6e5563d8e0 | integrated_code: AutoUI 8249e9ec354008c1515489c868f897c079147169 / AutoLang 7d0fb910922836de174c8f1e41596553ed70a386 | prepared: AutoUI 63520dd60433c551c682e610bb0a68f1504246a7 / AutoLang 53a2c35faab4e0722d32ce1e3b943eeb16ae3bae | findings: F-116-07 | next: work T-02

- **准备与身份。** AutoUI 两次重基分别核对 25/25、26/26 补丁等价。AutoLang 24 条 range-diff 等价，R-33 首条的清单上下文加入主线 PLAN-1099。两份 R-33 补丁以零上下文的 `git patch-id --stable` 核对，改动身份同为 `a107f945404ddbc0e0b3d697f53d2ef0cab6e094`。集成树均与 `git merge-tree` 预检相同。AutoWeb 为 `0cfc7c78446650631d244a9ea442d28635072958`，AutoDown 为 `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`，原样 020/030 路径相对 `40abfb1f` 的 Git 差分为空。两仓工作树 guard 和 `git diff --check` 通过。冻结的 §5 增量保持 `851921c3de8847aad0103043b213233b633d7ce2d1bb091479b90b32b7c28985`。三份准备规范 SHA256 为 AutoLang `m2-dynamic.md c527467254c8724e…`、`m2-autoui.md 203f0f134f45bcdc…`（含 W1 和 A2Vue 两行）及 AutoUI `ace-package-widgets.md b3529da2304efb4a…`。
- **合并门。** 在同组 AutoLang 工作树运行 `cargo t ace-source ace-av ace-lowering ace-a2x ace-stdlib --prepare-only --debug-tools --out <scope>/language-prepared`，随后用同五组 `--run-prepared <scope>/language-prepared/prepared.json --out <scope>/language-run`。Windows 常规 test/debug，离线，构建最多 3 并发。固定配置 SHA256 `a560d21924cbef243572962499fb7a0eff661b1614767a469118ec3009df8a5f`，runner 源状态 `0adf71c78cc361fc7fe96be246050bb220e0d504462c57823660e4f4781e8b3b`。依仓规排除性能命名空间、tower milestone 和 Linux/WSL，表内排除数是已发现用例的 ignore 数。先等 PLAN-1054、PLAN-1068、PLAN-122 等车道，11:41:37 开始准备。准备结束后又等 171.304 秒，11:55:11 开始执行。准备命令 exit 0，总墙钟 642.274 秒，包含下表归档、共享 worker 和运行库准备。执行命令 exit 1，总墙钟 186.130 秒，runner 183.314 秒。表列命令墙钟含 runner 本身的进程收尾，独立清理时间未单测。
- **F-116-07（P1，AC-02，T-02）。** `ace-av` 的 `plan105_list_handlers` 有六项在本候选失败，PLAN-122 同机 Debug 固定组的对应六项通过。两项 `p105_record_list_push_and_project_field`、`p105_record_ctor_str_literal_lands_owned` 在 `List<Todo>` 元素应有文本字段的位置得到 Dyn，`.text.len()` 报 `source.undefined`。四项 `p105_elem_field_text_owned_position_read`、`p105_elem_field_text_view_bracket_read`、`p105_elem_field_text_view_value_read`、`p105_ctor_consumes_str_local_in_loop` 在状态读回时陷阱 `DynTypeMismatch`。六项的共同输入是显式类型 `var todos []Todo = []`。R-12 的 `9e76dbc5e` 在共享 `age_component::model_type` 入口把所有 `[]T = []` 先降为 `List(Dyn)`，抢在原集合/字段注解解析前生效。修复须恢复既有组件场景中类型化列表的元素字段读，保留 030 的动态 Store 列表、包面状态访问和用户批准的 R-33。用相同测试选择核对主线和修复后的六项，并重放 030 原样受检入口及受影响消费者。
- **失败归因状态。** `ace-source` 的五项 `text_record_source` 与前轮对照同为 `verify.double-move`。其余 66 个 AV 失败 ID 和 PLAN-122 同机固定组一致，包含 8 个 C provider 缺准备、`std::list` 的受检 profile 拒绝以及旧文本和布局断言，逐项以最终主线和同配置证据复核。PLAN-1099 新增的 7 项 AV 对照全部通过。本轮未启动 AutoUI 合并门，已完成的原样双端收据保留作修复对照。两份规范暂存提交留在计划工作树，主线代码、规范发布及归档仍待。AutoUI 主检出其他计划文档和 README 改动保持原样。

| 固定组 | 通过 / 执行，排除 | 测试归档准备（秒） | 发现（秒） | 执行命令（秒） |
|---|---:|---:|---:|---:|
| ace-source | 1071 / 1076，1 | 41.653 | 3.108 | 12.504 |
| ace-av | 1699 / 1771，0 | 60.708 | 4.817 | 45.935 |
| ace-lowering | 9 / 9，0 | 24.649 | 1.390 | 1.572 |
| ace-a2x | 391 / 391，4 | 28.922 | 9.859 | 97.535 |
| ace-stdlib | 2 / 2，0 | 189.787 | 1.982 | 4.415 |
| AutoUI 桌面与浏览器合并入口 | 未执行 | — | — | — |

- **计划用例成本。** 本轮未新增用例。41 项 `ace-source` 的 `plan116_` 用例全过，最慢 0.206205 秒。R-33 的 `dynamic_equality_evaluates_operands_once_in_source_order` 为 0.153491 秒，`compares_dynamic_strings_in_handlers_and_views_and_preserves_integer_equality` 为 0.225454 秒，两项均过。A2Vue 所用 TS 运行时的 `checked_widget_dynamic_equality_uses_the_runtime_labels` 通过，1.093455 秒。正式验证日志在 `D:/autostack/plan-artifacts/plan-116/merge-41/`，`language-prepared/prepared.json` SHA256 `62c2628d0c8471db…`，`language-run/results.json` SHA256 `855595a96b26ee41…`，占用和阶段计时见 `occupancy.log`、`phases.log`。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 41 | from: merge | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI 63520dd6 / AutoLang 53a2c35fa | next: work（F-116-07，T-02）

### 2026-11-25 第 42 轮：恢复显式元素类型并重放两端

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | base_commit: AutoLang 53a2c35faab4e0722d32ce1e3b943eeb16ae3bae | code_commit: AutoUI 63520dd60433c551c682e610bb0a68f1504246a7 / AutoLang 97702576e076e27ae026662bb5932447bb8180e7 | dependencies: AutoWeb 0cfc7c78446650631d244a9ea442d28635072958 / AutoDown 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02 | finding: F-116-07 | next: review T-04/T-07

- **F-116-07 关闭证据。** 第 41 轮候选的六项 PLAN-105 回归失败。以当轮 AutoLang 主线 `1665a741dc994274f95304ee954d689ad2d69b80` 在计划工作树临时检出，原样 `plan105_list_handlers::` 12/12，通过后恢复修复分支。修复提交将 `age_component::model_type` 中的动态分支收窄到受检包面的空文本列表和无类型空 Store 列表。hook 局部量只沿用空文本列表兼容。组件场景及包面其他显式元素类型走既有注解。修复上 PLAN-105 整组 12/12（含原六项）、R-12 列表视图 2/2、Store 导入 5/5、R-25 文本列表 1/1、R-33 AV 2/2。R-33 的 Checked HIR、MIR 和 TS 实现未改，上一轮的 TS 检查（1.093455 秒）没有进入本轮改变的列表注解分支，按原收据复用。
- **新包面对照。** `ace-av::age_package::live_session::tests::package_empty_integer_lists_retain_their_element_annotation` 走受检包编译、MIR 准入及真实 live session。整数模型列表和 hook 局部列表各存一值，打开后视图显示 16。分别替换为文本，均得到 `source.type-mismatch`、`expected i32, found str`。第一次运行中生产代码正确拒绝了文本，测试断言错误地期待 `list-type`，单例 0.058 秒。只修断言后，单例以同样两个负控通过，0.060 秒。
- **原样 AV/Iced。** 两个项目与 `40abfb1f` 的逐路径差分为空。Debug 窗口产物 SHA256 `277dcc0bf67fbc7b…`，经真实后端和 `libmpv-2.dll` 重跑第 39 轮回放。020 读取 `E:/Music` 的 393 首，2252 帧、92 次派发。播放暂停、恢复、前后切曲、98% seek 和自然曲末续播通过。时长依源为 323.22177 → 316.93332 → 323.22177 → 316.93332 秒，seek 316.75735 秒。定位确认前同源收到 16 次旧时间，确认后继续推进。旧来源拒收计数 11，关闭后晚到计数 0。030 读取 `E:/Video` 的 14 项、3 组，531 帧、26 次派发。播放暂停、恢复和 50% seek 到 24.7145 秒通过，确认前有 1 次旧时间，旧来源和关闭后晚到均为 0。两例 `errors=[]`，关闭后的模型和动作表均为空。原列表末尾停播沿用第 27 轮收据。
- **原样 A2Vue。** 用绑定上述四仓 HEAD 的新目录明确生成并冷建两站。初跑 21 项行为检查通过，单例 19.154/12.950 秒超过 10 秒。结束时观察到另一车道 PLAN-122 的 `ace-a2x` 与 rustc/link 在运行，020 日志拆分为启动 3.360 秒、断言 4.412 秒、强制回收 7.083 秒。保留原次结果。检查车道空闲后，复用同一已准备的产物串行重放，020/030 为 4.642/3.989 秒（11/10 项全过），020 正常回收 0.149 秒。再注入正常退出挂起，020 共 6.098 秒，强制回收 1.016 秒，结束后枚举不到 Playwright Chrome 残留。两档均在 10 秒内。030 首跑未分测子阶段。
- **候选与规范。** §5 澄清已验证的文本列表例外，增量 SHA256 `2433c1844e4316c6094ce7e314524110af901969543b4ea4739abc99e2b96c10`。本轮改动集中在 AutoLang 三个文件。两工作树干净，`git diff --check` 和 Windows worktree guard 通过。AutoLang 主线自第 41 轮新增文件限于文档。AutoUI 主线新增 PLAN-1128 Gallery 代码以及运行时 `sha2` 直接引用与锁文件入口，两仓 `git merge-tree` 预检均 exit 0，集成复验进入合并门。本轮证据绑定上述实际旧基面。主检出既有 `docs/plans/README.md` 改动保持原样。

| 模块/范围（Windows Debug） | 准备/构建（秒） | 执行及筛除 | 整体墙钟（秒） |
|---|---:|---|---:|
| `ace-core`/`ace-av` 的 `plan105_list_handlers`、`plan116_dynamic_equality`、`plan116_store_list_view`、`plan116_store_import`、R-25 与包面整数新例 | 50.250 | 22/23，2706 筛除，runner 1.435 秒。仅新例首测断言错 | 53.056 |
| `ace-av --lib` 的包面整数新例，修断言后单独复跑 | 约 60 | 1/1，38 筛除，runner 0.060 秒 | 61.368 |
| 第 41 轮主线 `ace-av --test conformance` 的 `plan105_list_handlers::` | 39.160 | 12/12，1599 筛除，runner 2.711 秒 | 42.837 |
| 桌面 example、provider 与原样 020/030 真窗 | 51.095 + 0.478 | 两例 exit 0，实际 Window 55.388/23.578 秒 | 两窗口分列 |
| Vite 两站准备与 Chrome 初跑 | 18.211 + 27.830 | 2/2 行为通过，0 筛除，runner 32.113 秒，单例超时线 | 66.091（Chrome 命令） |
| 同一产物的空车道 Chrome 复跑 | 约 1 | 2/2，0 筛除，runner 8.632 秒 | 10.238 |
| 同产物 020 挂起退出对照 | 约 1 | 1/1，1 筛除，runner 6.098 秒 | 8.271 |

- 运行前资源等候分列为修复定向 648.720 秒、宿主和浏览器产物准备 200.381 秒、空车道 Chrome 复跑 95.463 秒。发现、独立清理和未插桩的子阶段未单测。两次 Chrome 清理的已测子阶段见上。
- 原始材料位于 `D:/autostack/plan-artifacts/plan-116/repair-42/`。SHA256 前缀为 `focused-ace.log 6ea24f8c775b4133`、`typed-control.log eb35ca85c1bc2a39`、`main-plan105.log 0900abcfa6f430d6`、两个原窗 `ac4d7a5d16f5c9b2`/`f99336e89752b2d4`、Chrome 初跑 `fdd8c04ec01cd6e6`、复跑 `e4e22818be16eace`、强退 `1032d02bc0f58be0`。
- **交复审。** T-02 恢复完成，T-04/T-07 待绑定修复版本终审。T-05/T-08、集成后的固定组、主线既有失败对照、规范及归档仍归合并。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 42 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI 63520dd6 / AutoLang 97702576e | next: review（T-04/T-07）

### 2026-11-25 第 43 轮：终审发现包面列表注解的词法退化

2026-11-25 stage: review | review_scope: final | reviewer_identity/limitations: 同一实施会话，以独立构造的包面输入重放两版 Debug 库 | plan_id: PLAN-116 | plan_revision: r1 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | reviewed_commit: AutoUI 63520dd60433c551c682e610bb0a68f1504246a7 / AutoLang 97702576e076e27ae026662bb5932447bb8180e7 | repair_base: AutoLang 53a2c35faab4e0722d32ce1e3b943eeb16ae3bae | dependencies: AutoWeb 0cfc7c78446650631d244a9ea442d28635072958 / AutoDown 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: m2-dynamic.md SHA256 660e882ca4e0754e… / m2-autoui.md 9fea03df960f5585… / ace-package-widgets.md 100e115099e7becf… | findings: F-116-08 | next: work T-02

- **F-116-08（P2，AC-02/T-02）。** 受检 AGE 的 `age-block-comment` 在组件面和包面是 trivia。包面 `age-list-ty` 从括号、可选长度和元素类型构成。向有效输入 `var groups []str = []` 的括号与 `str` 之间插入 `/* element */`，类型 token 序列保持相同。两份探针覆盖 widget 自有模型和由另一单元导入的 Store。均经 `compile_age_package_widget_runtime → WidgetProgram::prepare → open → view`，初始化后从该字段复制到文本列表局部量，最后比较 JSON 中的同值文本并要求视图内容为 1。第 41 轮两套均 3/3。第 42 轮两套均 2/3，仅模型位有块注释的输入在绑定时报 `source.module-symbol: unknown type`。widget 和跨单元 Store 中类型名分别包含 `/* the element type follows */ str` 和 `/* element */ str`。纯空格加大写的 `[] Str`、普通 `[]str` 及仅 hook 局部注解有同样注释仍通过。
- **原因及修复判据。** `age_component::model_type` 现在对保留源码片段的 `ComponentField.ty` 做 `strip_prefix("[]").map(str::trim)`，将合法 trivia 当成元素类型的一部分，接着 `field_ann` 把这段文本当作名义类型。hook 局部路径识别 CST 的 `elem` 和 `len`，未落入该故障。修复要在 widget 字段和 Store 字段都按实际元素注解识别空文本列表，保留有长度的括号形及其他元素类型的既有规则。用两个原探针、PLAN-105 记录列表、包面整数列表的正负控和 020/030 文本动态等值复核。无需扩大 R-33 语义。
- **验收重核。** AC-01 通过，四仓身份与工作收据一致且所有工作树干净，原样播放器目录对 `40abfb1f` 的差分为空。作为 F-116-07 的原反例，PLAN-105 组件路径在主线和修复版各 12/12，包面显式整数对照在修复版 0.060 秒。F-116-08 阻断共享列表类型一项，AC-02 未通过。第 42 轮原样 AV/Iced、R-33 与符合费用线的 Chrome 4.642/3.989 秒、强退 6.098 秒收据继续覆盖其绑定输入。保留 Chrome 受占用初跑的超时记录，本轮未重复浏览器。AC-03 原矩阵在当前原样输入通过，AC-04 未通过，AC-05 仍待合并。§5 增量仍为 `2433c1844e4316c6094ce7e314524110af901969543b4ea4739abc99e2b96c10`，三份现行规范本轮未漂移。规范所写列表边界的核准待 F-116-08 修复。

| 本轮独立检查 | Debug 链接准备（秒） | 运行（秒）和结果 | 发现/独立清理 |
|---|---:|---|---|
| widget 自有模型，修复候选 | 4.604 | 0.300，2/3，exit 101 | 随 runner，未单测 |
| 同一探针，第 41 轮 Debug 库 | 2.827 | 0.169，3/3，exit 0 | 同上 |
| 导入 Store 的模型与 hook 控制，修复候选 | 4.953 | 0.200，2/3，exit 101 | 同上 |
| 同一探针，第 41 轮 Debug 库 | 1.111 | 0.167，3/3，exit 0 | 同上 |

- 使用 `rustc --edition=2021 --test -C link-arg=/STACK:33554432`，显式链接工作树 Debug 库及 Windows import lib，随后测试程序 `--test-threads=1 --nocapture`。初次给自有模型探针链接未给出 Windows import lib，0.373 秒 exit 1，补正确依赖目录后如表。候选 rlib 为 AutoUI r42 产物的 `libace_core-652f3fdf808cc07f.rlib` 与 `libace_av-e4ae0fdd868eaac8.rlib`。预修复对照为 r41 `ace-av` Debug 准备的 `libace_core-3ce5e95400d29d5e.rlib` 与 `libace_av-9464e4994ac082e6.rlib`。两次实际对照的完整 SHA256 见 `review-43/{baseline-link-inputs,link-inputs}.txt`。
- 原始探针及日志位于 `D:/autostack/plan-artifacts/plan-116/review-43/`，SHA256 前缀为 `list-trivia.rs 45e179a72c76a3eb`、候选 `214421686e8d8c21`、对照 `afc19678a90e960a`、`store-trivia.rs d879218ee8bd5a78`、候选 `f2420b2a0cf5d317`、对照 `dfdeafa8201c7bfe`。本轮没有新增仓内用例，没有启动统一回归。AutoUI 主检出既有 `docs/plans/README.md` 改动保持原样。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 43 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI 63520dd6 / AutoLang 97702576e | next: work（F-116-08，T-02）

### 2026-11-25 第 44 轮：列表注解修复与真实换曲反例

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: partial | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | base_commit: AutoUI 63520dd60433c551c682e610bb0a68f1504246a7 / AutoLang 97702576e076e27ae026662bb5932447bb8180e7 | code_commit: AutoUI db8949ddb07d7393a9e22d7e071909fd421d049a / AutoLang 37304306122b400df86a0e5b061aa6ae445d5a8f | dependencies: AutoWeb 0cfc7c78446650631d244a9ea442d28635072958 / AutoDown 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02/T-03 | finding: F-116-08 closed in focused checks, F-116-09 open | next: work T-02/T-03

- **F-116-08。** widget 模型和 Store 模型共用 `project_model_field_type`。括号形从 CST 的 `elem` 和 `len` 生成规范类型拼写，诊断保留原来的注解 span。其他显式类型继续进入已有定型分支。复用第 43 轮两个原反例脚本和对照，在新编译的 `ace-core`、`ace-av` Debug rlib 上各 3/3。PLAN-105 的 12 项、R-25 文本局部复制、整数模型/局部正负控、R-33 两项和 Store 导入均通过。原样 020/030 闭包各编译成功，组件 7/4，源相对 `40abfb1f` 的差分为空。
- **新增永久用例。** `plan116_dynamic_equality::widget_model_text_list_ignores_type_trivia` 同时验证括号后注释和括号内注释加大写文本型，在 live handler 中读取动态列表并用 R-33 比较，视图结果为 1，0.075 秒。`plan116_dynamic_equality::imported_store_text_list_ignores_type_trivia` 从另一个包单元导入带注释的模型、复制到 hook 局部并运行相同比较，0.067 秒。`plan116_store_list_view::p116_fixed_length_list_with_trivia_stays_unobservable` 为带注释的固定长度列表保留具名拒绝，0.046 秒。首个 widget 形状最初错误地把一行裸局部文本循环的期望设为直接显示文本，0.053 秒失败。以完全相同视图重链第 41 轮库及修复库，三种拼写均观察到同一空展示。将永久断言改为第 43 轮已验证的模型/handler/标量视图链，只重跑该用例。首跑及对照留档。
- **临时诊断清理。** `plan116_t03_project_probe` 是第 28 轮新增的自定义工程诊断，模型结果、装载失败和打开失败都仅输出文字且测试返回成功，自动发现时无环境可直接空过。此次真库诊断读取 020 的 393 条和 030 的 14 条，020 测于 12.998 秒，检查空车道后同输入仍为 13.124 秒。临时分段测得 12.873 秒，其中 `load_app` 11.726 秒、`open` 1.086 秒、状态十微秒、关闭 9 毫秒。临时源码已恢复。移除无业务断言的诊断测试文件，保留 5ab4de4f 中的历史入口、实跑与分段证据。验收继续走真窗的同一 `NodeDesktopBridge::load_app`、真实后端、播放和关闭断言。永久的 HTTP 与大曲库预算用例继续随既有范围执行。
- **F-116-09（AC-02，T-02/T-03，R-31 实机反例）。** 本轮 Debug 窗口 SHA256 `bffecb02639e3a63…`，复用第 42 轮脚本和真实 Windows 媒体目录。030 的 14 项、3 组、播放暂停恢复、50% 定位 24.7145 秒、530 帧、25 次派发及会话清空全过。020 真窗退出 0，读到 393 首，2251 帧，暂停恢复、切曲事件、98% 定位 316.75735 秒、曲末续播及关闭均观测到。精确的时长断言失败。派发 15 是 `Next`，index 1，时长 0。派发 16 的 `OnDuration` 给 index 1 上报 323.22177 秒，与 index 0 同值。派发 17 新模型的 `OnTime=3.3578522` 也携该时长。回到 index 0 后时长依旧 323.22177。自然曲末再次切到同一 index 1 及同一 ID 后才上报该曲的 316.93332。020 的 `errors=[]`、stale 12、late 0、关闭后模型与动作表清空。第 42 轮相同素材与脚本的四项时长正确。可复用 oracle 是 `repair-42/check-windows.py` 对新轨迹的 metadata 序列对照。020 不计通过。
- **路径定位。** `ui/mpv/contract.rs` 的 `MediaContract::apply` 在 `loadfile` 命令接受后立即切换请求的源并清空 `emitted_metadata`。渲染在同一帧立刻调用 `poll`。`poll` 收集结束/错误后立即从 mpv 读 `duration` 和 `time-pos`，没有用源对应的加载完成身份判断读数属于哪一代。该层把读数入队后，现有上行守卫用已经切换的请求源派发，保护不了刚读到的上一源属性值。当前轨迹与此相符。下一轮核实 mpv 文件生命周期各事件与正确当前文件的关系，验证加载中的旧时长、时间及结束回报都不能发给新一代。对照正常新源、失败装载、同源暂停/定位、快速 A→B→A 和关闭，重跑原样 020 时长序列与 030。
- **规格与状态。** §5 澄清已存在的括号类型 trivia 规则，SHA256 `1ea578d04d9a8c6fb537aae15b2c3af39e94a696fa4401c9877f2979d5943418`。两仓工作树干净，`git diff --check` 与主线合成树预检通过。前次 A2Vue 真实浏览器收据继续绑定它的实际输入，本轮未执行 Chrome。因 F-116-09，T-02 保持待验，T-03 重开。T-04/T-07、合并固定组及归档仍待。

| 本轮范围 | 准备（秒） | 运行及结果 | 命令墙钟（秒） |
|---|---:|---|---:|
| `ace-core`/`ace-av` 定向 26 项 | 18.380 | 初跑 25/26，2706 筛除，runner 1.554。修复断言后仅重跑 widget 新例 1/1，2731 筛除，0.080 秒 | 21.336，重跑 5.850（其中构建 4.800） |
| 两个终审原探针重链接新库 | 0.951/0.927 | 3/3 + 3/3，0.153/0.163 | 逐项如前 |
| 原样包闭包 `plan116_t01_package_closure_prepped` | 含于命令 | 1/1，5 筛除，3.585 秒，原项目 7/4 组件 | 78.592 |
| 临时宿主诊断实际 020/030 | 含于命令 | 各 1/1，12.998/3.220 秒，020 空车道复测 13.124 秒，分段测 12.873 秒 | 15.411/4.996，020 复测 15.951 |
| 原样 020/030 真窗 `--project` | 41.563 + provider 0.521 | 020 时长断言失败，030 通过。窗口进程均 exit 0 | 55.416/24.526 |

- 定向测试、原样闭包准备、020 计时复测分别等车道 72.229、301.978、589.273 秒。单个真窗示例构建等待 384.719 秒后，以一项构建任务提前推进功能验收。发现及未插桩清理未单测。材料在 `D:/autostack/plan-artifacts/plan-116/repair-44/`，SHA256 前缀：`focused-ace.log 46f00f59db5838ee`、`widget-model-final.log 34a72b1137a52eb2`、`list-trivia.log 2bff632f1b9f0a3f`、`store-trivia.log e5c279c425e29bd4`、`020-host-profile.log 077d31b67901cd3f`、两个真窗 JSON `35043560c9a22b63`/`4b191e3fbe4b37d5`。主检出已有 README 改动保持原样。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 44 | from: work | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI db8949dd / AutoLang 373043061 | next: work（F-116-09，T-02/T-03）

### 2026-11-25 第 45 轮：mpv 源身份、末曲停播与真窗复验

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | base_commit: AutoUI db8949ddb07d7393a9e22d7e071909fd421d049a / AutoLang 37304306122b400df86a0e5b061aa6ae445d5a8f | code_commit: AutoUI 85457607da58d6f0b81fea7ca23d34a38894b8b9 / AutoLang 37304306122b400df86a0e5b061aa6ae445d5a8f | dependencies: AutoWeb 0cfc7c78446650631d244a9ea442d28635072958 / AutoDown 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02/T-03 | finding: F-116-09 closed in work | next: review T-04/T-07

- **F-116-09 / R-31。** `loadfile` 返回时旧文件可能仍在播放。实际 libmpv 2.5 的 `mpv_command_ret` 为每次请求分配条目 ID，`START_FILE`、`FILE_LOADED`、`END_FILE` 按生命周期到达。`71158cf7` 将报告绑定到请求条目。当前请求加载完成后开始采集时间、时长和播放状态。结束与错误按文件 ID 匹配，读取 `END_FILE` 负载中的错误码。新请求清空上一请求的匹配状态，重复装载同一 URL 也有新 ID。受信重定向从匹配的播放列表展开事件继承条目范围。原样项目源相对 `40abfb1f` 的差分为空。
- **最小反例及边界。** 新用例 `replacing_source_ignores_queued_events_from_the_previous_load` 用真实 libmpv 和两段短 WAV，把旧文件的加载事件及自然 EOF 留在队列，再更换为新文件。旧版得到 `[Ended, LoadedMetadata(1.5), TimeUpdate(0.0)]`，exit 101，0.93 秒。候选和最终库均通过，0.747 / 0.745 秒，覆盖旧 EOF、排队的旧加载事件及 A→B→A。现有错误用例在当前源得到 `loading failed` 和错误码 -13。独立 C ABI 探针核了两处加载、错误与 M3U 展开，未修改产品源码用于插桩。
- **同源结束分支。** `71158cf7` 初版在 EOF 后一并关掉暂停采集，原样 020 最后一首保持同源并由 `OnEnded` 指令停播，因而缺少 `OnPlayState(false)`。扩充现有 `real_eof_reports_ended_not_error`，重链初版库得到 `[]`，exit 101，0.58 秒。`85457607` 在已确认 EOF 的同源上保留停播边缘，时钟与时长采集仍须等下一次加载完成。现有用例在最终版 0.337 秒通过。正常播放、暂停、定位、快切、当前源错误均同跑。
- **最终真实 Windows 窗口。** 同一 Debug 二进制 SHA256 `6ce77e03118f8aa0…`，原样 020 使用 `E:/Music` 的 393 首。组合场景 2551 帧、126 次派发，暂停/恢复边缘齐全，Next/Prev/自然续播依次到第 2、1、2 首，各切换首个 `OnTime` 为 0。98% 定位回报 316.75735 秒后继续推进，确认前同源有 12 次旧时间，保留原验收对该现象的边界。末曲场景 1818 帧，从第 1 首回绕至第 393 首，时长 379.76 秒，98% 定位 372.16483 秒。原样 store 收到末曲 `OnEnded` 后停播、索引和进度归零，收到 `OnPlayState(false)`，没有后续时钟回报。030 用 `E:/Video` 读到 14 个视频、3 组，531 帧、30 次派发，暂停/恢复、50% 定位至 24.7145 秒后推进，确认前同源有 2 次旧时间。三例均无媒体或宿主错误，关闭后模型和动作表清空，晚到计数 0。过期计数分别为 17、12、0。
- **验收重放调整。** 初版在第 42 轮紧凑脚本下已得到正确的四次曲长及每次切源从 0 秒起播，首次 `Next` 前缺一条 `OnPlayState(true)`，原断言保留。延长恢复到切曲的帧间隔后按原断言通过，最终候选复用这一时序。最终 030 首次 `exit 6`，期限内只完成 1 帧，宿主当时有其他构建，退出附近系统报告可用物理内存极低。可用内存恢复后，用相同二进制、素材及脚本重放通过。初跑证据一并留档。首次最终脚本的准备命令成功退出且无输出，脚本读缺失日志早退。补上空输出处理后复用已校验哈希的构建和准备产物。

| 本轮范围 | 准备 | 结果及耗时 |
|---|---:|---|
| `mpv_contract` / `mpv_channel` / `mpv_engine`，`cargo nextest run --offline --locked --build-jobs 1 -p auto-ui-runtime --features ace-bridge,mpv-widget`，三目标串行执行 | 2m33s | 35/35，0 跳过，runner 22.339 s，命令 181.126 s |
| 最终 `mpv_contract`，相同参数仅选此目标 | 1m17s | 14/14，0 跳过，runner 12.830 s，命令 91.958 s。后续改动只涉及媒体契约的 EOF 响应，其他两目标的初版收据继续适用 |
| 最终 `ace_node_desktop_window --project`，Debug `cargo build --offline --locked -p auto-ui-runtime --features ace-bridge,mpv-widget --example ace_node_desktop_window -j 1` | 29.985 s + provider 0.180 s | 020 组合 63.493 s，末曲 49.191 s，030 首次 79.128 s / 重试 15.662 s，三份最终行为校验通过 |

- **材料与交接。** `D:/autostack/plan-artifacts/plan-116/repair-45/`。旧库排队反例日志 SHA256 前缀 `6c85fe9cf2b6a914`，初版 EOF 反例 `c4f442112ed90a56`，35 项日志 `ad403b345d0b8e96`，14 项最终日志 `db3f60a563b27049`。`final-windows/` 下的最终 020、末曲、030 JSON 分别为 `cc4950039449e955`、`b6cfae0bda2cbb7c`、`1789ae1de910353c`，030 早退 JSON `9d206be928599b24`，三例合并校验 `7c62c3044cd77eae`。本轮只改 native libmpv 契约、测试及提案规格。A2Vue 继续引用第 42 轮原输入实际运行的 21 项收据，受检源与生成路径本轮未变。统一回归归后续门禁，独立终审与合并未执行。双仓合成树预检通过，用户在主检出的 README 改动保持原样。

- §5 规范增量正文按 UTF-8/LF 计 SHA256 `8cfbb40678182beb7690b49d42c4f98528c8a26835ea4db98f054cc51b167de4`。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 45 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI 85457607 / AutoLang 373043061 | next: review（T-04/T-07）

### 2026-11-25 第 46 轮：终审核对换源和空选源

2026-11-25 stage: review | review_scope: final | reviewer_context: 同一 Codex 会话按提交与原始证据重新核验，未另设评审代理 | plan_id: PLAN-116 | plan_revision: r1 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | reviewed_commit: AutoUI 85457607da58d6f0b81fea7ca23d34a38894b8b9 / AutoLang 37304306122b400df86a0e5b061aa6ae445d5a8f | base_commit: AutoUI d3aaaea337d2dc33cc486e9502d7a00501cd2fe9 / AutoLang 1665a741dc994274f95304ee954d689ad2d69b80 | dependency_revisions: AutoWeb 0cfc7c78446650631d244a9ea442d28635072958 / AutoDown 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | findings: F-116-10 | next: work T-02/T-03

- **F-116-10（P1，AC-02，T-02/T-03）。** 受检 Iced 绑定应丢弃来源改变后的旧回报。原样 030 的 `Rescan` 在媒体根不可用时把 `current_url` 置空，此时旧文件的进度仍会进入空源代。用第 45 轮已绑定可执行件 `6ce77e03118f8aa0…` 再跑原 030 的 `--project` 与真实 native proxy。唯一素材为复制到本轮临时根的 `caelestia.mp4`。确认 mpv 应用了旧源后仅暂时撤下临时根，现有 `Rescan` 按钮重新扫描。`run-original-030-rescan.py` 运行，501 帧，exit 0。第 18 条 `OnTime` 是 4.1533256 秒，第 19 条 `Rescan` 显示 0 项、`root_missing=true`、URL 空。此后仍收到 13 次无来源 `OnTime`，从 4.6742277 到 7.792695 秒，旧时长为 49.429 秒。会话可关闭且宿主未报错。
- **同因的加载中、结束和恢复反例。** 取 `clear-source.at` 的同一稳定 key `<video>`，以真实 mpv 播放 3 秒 WAV。使用 `ace_node_desktop_window --package review::clear=<scratch>/clear-source.at --entry review::clear --instances 1 --hold-ms 14000 --min-frames 381 --script '50:click:0:0,240:click:0:1,380:close' --evidence <scratch>/clear-source.json`。`Clear` 把源、时长和进度清空，随后仍派发 `OnDuration(3)`、11 个 `OnTime`（最大 2.588903 秒）及 `OnEnded`（空源状态的计数变成 1）。`Restore` 重新给同一 URL 后还能收到真实时长和从接近 0 开始的新进度。382 帧，exit 0。该反例的 Clear 早于第一次元数据，实况 030 的 Rescan 在旧源已开始播放后发生。020 原样重新扫描同样可将 `current_url` 置空，已核原 `tracklist` 到 `store.Load()` 的路径。020 原样诊断首跑未取到扫描派发，退出 6，未用作行为证据。
- **确认机制与修复证明。** `package_view::video` 保留空源上的作者处理器。`render_video` 将空 `src` 传为 `None`，`MediaContract::apply` 保存 `applied.src=None`，只在 `Some` 换片时清理 `PlaybackFile`，旧条目继续产出媒体事件。`VideoPrimitive::prepare` 虽清空上一批，紧接着把 `poll` 的旧事件装进当前批。`drain_events_for_source` 看到两侧 `None` 后交给空源新的处理器，包装成新帧的代号，宿主队列因而无法分辨。关闭判据是原样 030 的空源窗口期无旧进度，最小用例在清空之后到恢复之前无旧时长、进度、结束或错误，恢复到同一 URL 后的新回报通过。同源暂停、当前源失败、旧源替换、EOF 停播和关闭作对照。判据针对 Iced 作者面的源解绑，适配器内部 `None` 的既有不换片语义由实施核对其调用方。
- **F-116-08 / R-33。** 在相同 AutoLang 373043061 的已准备 Debug 测试二进制执行 `conformance-ebfba50ae3b3e249.exe plan116_dynamic_equality --nocapture --test-threads=1`，4/4、1613 筛除。两份第 43 轮原反例用第 44 轮从同一 HEAD 编译的可执行件各 3/3。检视用例实际断言 Unicode 文本值、整数、标签不匹配受控错误、回滚及 HTTP 左右求值顺序。检查了原 020/030 中 `[]str` 的紧凑拼写和本轮浏览器路径差分，承接第 42 轮真实浏览器 11/10 项、4.642/3.989 秒及强制退出 6.098 秒收据。
- **F-116-09 正例。** 已准备的最终 `mpv_contract` 独立重放旧 EOF/重复 URL、末曲同源停播、当前源错误和 seek，4/4。第 45 轮三份真实窗口产物按原断言重放，正确轨迹 exit 0。单独篡改 020 第二首时长和移除末曲的停播回报，校验分别 exit 1，证明命令能识别两种回归。本轮另跑原样 030 的 `caelestia.mp4 → z-broken.mp4 → caelestia.mp4`，实际报告 `OnMediaError(-17)` 且播放停止，切回后重新报告 49.429 秒并继续计时，501 帧，正常闭合。
- **验收与规范。** AC-01 两源码目录对 `40abfb1f` 的路径差分为空，双实现树和两附属树均干净，原样已到真实入口。AC-02 因 F-116-10 退回。AC-03 继续采用上述第 42 轮输入绑定的通过收据。AC-04 本轮未通过。AC-05 的落主、W1/Vue 两条交接、归档与回归门继续待办。§5 规范 SHA256 `8cfbb40678182beb7690b49d42c4f98528c8a26835ea4db98f054cc51b167de4`。核准动态等值文本及现行括号规则的文字，`m2-autoui.md` 准备件仍待同步 §5 的模型和 hook 空文本列表及注解 trivia 规则。Iced 规范的旧源丢弃规则因 F-116-10 仍待证。三份准备件 SHA256 前缀依次为 `m2-dynamic.md c527467254c8724e`、`m2-autoui.md 203f0f134f45bcdc` 和 `ace-package-widgets.md 86abb97119165b0a`。未发布规范。未开启统一回归。

| 本轮执行范围 | 结果 | 发现、运行和墙钟 |
|---|---|---|
| R-33 定向 4 项与两个原括号反例可执行件 | 4/4、3/3、3/3 | R-33 发现 0.314 s，测试 0.140 s，运行命令 0.230 s。两个反例分别为 0.170/0.180 s 命令墙钟 |
| 最终 `mpv_contract` 四条 `--exact` | 4/4，每条另筛除 13 | 换源、末曲、当前源错误、seek 命令墙钟 0.943/0.709/0.683/0.198 s |
| 三份真窗收据的正负控制 | 正例通过，两个篡改分别拒绝 | 0.181/0.217/0.378 s |
| 最小空源、原 030 重新扫描、原 030 坏媒体恢复 | 两个旧源反例重现，坏媒体恢复通过 | 9.178/14.217/14.845 s。发现和独立清理时间未单列 |

- 本轮没有新增仓内用例或准备构建。继承第 44/45 轮新增测试的单例计时与保留的早跑结果。本轮证据均在 `D:/autostack/plan-artifacts/plan-116/review-46/`，`clear-source.at`、`clear-source.json`、`run-original-030-rescan.py`、`030-original-rescan.json`、`030-recovery.json` 的 SHA256 前缀依次为 `771826bfdf6b4e58`、`b297f160bfd50c31`、`3c5fb34352ca17c4`、`3a3cbd4c3c4fcbdd`、`64a1b461b6b60deb`。原样重新扫描实验仅撤下并恢复本轮临时复制的根目录。主检出的用户改动保持原样。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 46 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI 85457607 / AutoLang 373043061 | next: work（F-116-10，T-02/T-03）

### 2026-11-25 第 47 轮：空源显式停播与原样重放

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | base_commit: AutoUI 85457607da58d6f0b81fea7ca23d34a38894b8b9 / AutoLang 37304306122b400df86a0e5b061aa6ae445d5a8f | code_commit: AutoUI c993fedd9019e9c00c24b45925bc8eff4a4aa60c / AutoLang f4c359cd1e10564532b379d8b1c4d4d2fd76c5f6 | dependencies: AutoWeb 0cfc7c78446650631d244a9ea442d28635072958 / AutoDown 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02/T-03 | finding: F-116-10 closed in work | next: review T-04/T-07

- **F-116-10。** Iced 保留作者明确给出的空 `src`。`MediaContract` 把空字符串解释成停播和解绑，并在 `stop` 前清理旧加载身份、时钟、暂停和错误回报。旧帧代随之失效。内部 `None` 仍可更新下行参数并继续既有媒体。已应用空源的图元丢弃事件及显示目标，处理 libmpv 留下的渲染更新。上行收集要求有效非空且已应用的源，宿主原有绑定代校验继续覆盖排队回报。同一 URL 恢复时重新加载。`m2-autoui.md` 同步 §5 已验证的模型和 hook 空文本列表与括号注解规则，语言实现与测试输入无变化。
- **原样及最小真窗。** 先用新的断言对第 46 轮绑定的最小真窗原始 JSON 验证，旧输出被拒绝，exit 1。然后以 `review-46/clear-source.at`、相同素材、同一脚本及最终 Debug 可执行件 `acf62ff2832b5990…` 重放。382 帧，清空到恢复期间 0 个派发。恢复同一地址后时长 3 秒，首个时间 0.0000063 秒，随后达到 2.6289535 秒，会话正常关闭。原样 030 使用第 46 轮同一 `--project` 路径和媒体（`caelestia.mp4` SHA256 `f619e2a111080267…`），mpv 应用非空源后撤下本轮复制的临时根。实际按钮 `Rescan` 清空 URL，窗口 502 帧，空源无旧报告，正常关闭且无错误。两份冻结应用源码相对 `40abfb1f` 的逐路径差分为空。
- **永久回归与同源对照。** `mpv_contract::clearing_source_stops_playback_and_reloading_the_same_path_recovers` 用真实 libmpv 及现有 `AUTO_SPIKE_VIDEO` 样本验证 `None` 保持加载、空字符串发送 `stop`、引擎进入 idle、旧渲染代不能恢复已解绑媒体、重复空源无操作，重新设置同一路径时收到新时长且位置从接近 0 开始。新用例耗时 0.101 秒。整个 `mpv_contract` 通过，含原 R-31 非空换源及 A→B→A、旧 EOF、自然结束停播、当前源错误、同源暂停和 seek。同一媒体路径的第 46 轮坏媒体恢复、以及第 45 轮原样 020/030 非空源完整播放证据继续适用所绑定的输入。

| 本轮范围 | 准备 | 运行与墙钟 |
|---|---:|---|
| `cargo nextest run --offline --locked --build-jobs 1 -p auto-ui-runtime --features ace-bridge,mpv-widget --test mpv_contract --test-threads 1` | 58.120 s | 15/15，0 跳过，runner 13.100 s，命令 73.368 s |
| Debug `ace_node_desktop_window`，相同 features，`-j 1` | 38.162 s + provider 0.291 s | 最小真窗 10.077 s、独立校验 0.175 s、原样 030 重扫 15.334 s，均为手工入口重放。发现与独立清理未分测 |

- **交接。** 遗留的统一回归、终审与合并归后续门。复用第 42 轮 A2Vue 21 项，生成路径及原输入未受本轮改动。合成树双方预检 exit 0。主检出用户的 README 改动原样保留。材料在 `D:/autostack/plan-artifacts/plan-116/repair-47/`。SHA256 前缀为 `mpv-contract.log ac5e5219fbc96c38`、`clear-source.json dac0abe0303817b6`、`030-original-rescan.json 0b0b20b692438ef5`、`030-original-rescan-result.log 5d3fc1c469d52b49`。

- §5 规范增量正文按 UTF-8/LF 计 SHA256 `8ccf0bb1e48218e910cac0cf873a47814ab926eb1b3b9ba7a4e31ade265f4f24`。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 47 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI c993fedd / AutoLang f4c359cd1 | next: review（T-04/T-07）

### 2026-11-25 第 48 轮：空源修复终审与合并交接

2026-11-25 stage: review | review_scope: final | reviewer_context: 同一 Codex 会话，依据候选差分和原始收据另做原样恢复控制 | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | branch: plan-116-dev | reviewed_commit: AutoUI c993fedd9019e9c00c24b45925bc8eff4a4aa60c / AutoLang f4c359cd1e10564532b379d8b1c4d4d2fd76c5f6 | base_commit: AutoUI d3aaaea337d2dc33cc486e9502d7a00501cd2fe9 / AutoLang 1665a741dc994274f95304ee954d689ad2d69b80 | repair_base: AutoUI 85457607da58d6f0b81fea7ca23d34a38894b8b9 / AutoLang 37304306122b400df86a0e5b061aa6ae445d5a8f | dependencies: AutoWeb 0cfc7c78446650631d244a9ea442d28635072958 / AutoDown 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | acceptance_results: AC-01/02/03/04 pass | findings: F-116-10 closed | pending_closeout_gates: AC-05, T-05/T-08 | next: merge

- **F-116-10。** 独立检查第 46 和第 47 轮四份原始 JSON，对最小用例按 Clear/Restore 截取空源区间，对原样 030 按 Rescan 至关闭截取，分别观察到修复前 13/13、修复后 0/0 条媒体回报，四份收据均可正常关闭。检查路径确认显式空 `src` 进入停播分支，清空旧请求和待派发事件，Iced 回灌要求非空且已应用的源。携旧 epoch 的图元不能恢复已停播的旧请求。原样 `None` 的底层控制对照由永久用例覆盖。
- **原样 030 恢复控制。** 在候选可执行件 `acf62ff2832b5990…` 上运行 `python review-030-clear-and-restore.py`。脚本只操作复制的 `caelestia.mp4` 临时库。原应用先播放，再在首次原生 Rescan 前撤下素材根。实际观察到空源下行后恢复该根，第二次原生 Rescan 加载原来完全相同的 URL。脚本为 `5:click:0:16,300:click:0:11,550:click:0:10,720:close`，731 帧，两个 Rescan 位于派发序号 18/19，中间无数据回报，再次报告时长 49.429 秒并从 0 秒推进到 2.597565 秒。关闭释放模型和动作表，错误和关闭后晚到均为 0。
- **正例与边界。** 当前 `mpv_contract` Debug 可执行件重跑显式清空/同一路径恢复、非空源切换并隔离旧 EOF、自然结束后停播及当前源错误，4/4。第 47 轮正式 `mpv_contract` 15/15，新用例 0.101 秒。第 45 轮的 020 普通换曲和末曲、030 播放和定位、第 46 轮原样 030 坏媒体恢复仍适用。本轮差分在非空源保留原来 loadfile 和 URL 前缀化，源码项目、宿主事件队列和 A2Vue 生成路径无变动。第 46 轮 R-33 与注解 4+3+3 项继续适用。第 42 轮的独立 Chrome 行为 11+10 项及闲时 4.642/3.989 秒、强制退出 6.098 秒按原构建身份保留。
- **验收与规范。** AC-01 再核两原样项目路径相对 `40abfb1f` 差分为空，四仓干净。AC-02 的原样台面播放、受控来源、错误与关闭均有实跑。AC-03 两站的真实代理、冷构建和 Chrome 收据与冻结源和生成代码一致。AC-04 核准 §5 正文 SHA256 `8ccf0bb1e48218e910cac0cf873a47814ab926eb1b3b9ba7a4e31ade265f4f24`。三份准备规范分别为 `m2-dynamic.md c527467254c8724e…`、`m2-autoui.md 25df891e9dd87786…`、`ace-package-widgets.md af2125163a5f5615…`，包含 W1 与 Vue 接收条目、动态等值、类型化列表及空源停播。无旧账本或手工索引写入。AC-05 的主线写入、交接、归档与清理由合并收据证明。
- **冻结合并门。** AutoLang 的 `ace-source ace-av ace-lowering ace-a2x ace-stdlib` 使用项目固定组选取、Debug 前置及准备后执行。新集成工作树按同一环境复核第 41 轮记录的既有红与 provider 前置，并保留 PLAN-105 六项及原 R-33 的测试结果。AutoUI 覆盖 `plan116_av_app_http`、`plan116_av_app_host`、`plan116_av_app_natives`、`plan116_av_media_widget`、`plan116_av_package_media`、`ace_node_desktop` 和受影响 `mpv_contract`/`mpv_engine`/`mpv_channel`，复核两份真实原窗和双 Chrome 证据的相关输入身份。统一门交给合并阶段。

| 本轮范围 | 验证结果及实际命令墙钟 |
|---|---|
| `mpv_contract-06107107da5bb817.exe` 四条 `--exact`，已准备 Debug，串行 | 4/4，每条另筛除 14。0.443 / 0.994 / 0.403 / 0.297 s |
| 两轮最小/原样窗口轨迹独立对照 | 4 份均满足相应正负预期，Python 对照内部 0.007 s |
| `python review-030-clear-and-restore.py`，已准备 `ace_node_desktop_window --project` | 731 帧，exit 0。窗口和断言命令墙钟 19.827 s，未单列发现/清理 |

- 未添加仓内用例或启动构建，沿用核验过的已准备产物。原样实窗为单次手工复审。日志位于 `D:/autostack/plan-artifacts/plan-116/review-48/`，SHA256 前缀 `review-030-clear-and-restore.py a2d4d56232a0593f`、`030-clear-and-restore.json d2bbfdff1956e260`、`030-clear-and-restore-result.log 0b08a2537fc7b6f`、`mpv-checks.log 6f407b3d00a8b7c`、`previous-oracle.log 0e49e02a079122d6`。主检出用户的 README 改动保持原样。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 48 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI c993fedd / AutoLang f4c359cd1 | next: merge（T-05/T-08）

### 2026-11-25 第 49 轮：合并集成准备与语言候选门

2026-11-25 stage: merge | key: PLAN-116:r1 | checkpoint: prepared | outcome: partial | reviewed: AutoUI c993fedd9019e9c00c24b45925bc8eff4a4aa60c / AutoLang f4c359cd1e10564532b379d8b1c4d4d2fd76c5f6 | integration_base: AutoUI 529ba7c954010d2e81a3c6ff65ac9c54af986e0b / AutoLang d809e1d702c6b6abe6deab6e9a0b7c997870f688 | prepared_delivery: AutoUI 01c2ead1c690774d464a7f29c4247929819a670c / AutoLang 37fa7a3ab3501f084766d0d9d531f02ae3eb3c4a | next: merge gate, main baseline and AutoUI

- 两仓原工作树重基并各以 `git range-diff` 逐一核对等价。AutoUI 30 个补丁、AutoLang 29 个补丁。合成树分别为 `48a347bd3cbabe6c02853303b332f053e8435446`、`f39b60da420bc6c67ef4aee51957aa2f90b68a6f`，均与预检相同。`git diff --check` 及 `wt-guard.ps1` 通过。三份候选规范的 SHA256 与第 48 轮相同，原样源无差分。AutoWeb `0cfc7c78446650631d244a9ea442d28635072958`、AutoDown `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`。
- 语言候选五组 `ace-source ace-av ace-lowering ace-a2x ace-stdlib` 已从 `--prepare-only --debug-tools` 归档执行。配置 SHA256 `a560d21924cbef243572962499fb7a0eff661b1614767a469118ec3009df8a5f`。准备 156.080 秒，Debug `prepare-av-providers` 构建 27.912 秒、物化 1.382 秒，C 和 Python 的描述符与 DLL 哈希核对通过。候选固定组执行 204.495 秒，exit 1。`ace-source` 1072/1077，`ace-av` 1723/1774。`ace-lowering` 9/9，`ace-a2x` 395/395，`ace-stdlib` 2/2。51 条 AV 和 5 条 source 的失败 ID 与第 33 轮 PLAN-122 同配置归档一致，归一线程和路径后的诊断文本无差异。PLAN-105、R-33 与已显式准备的 C/Python 受影响对照通过。与当前实际主线的同配置对照待完成，该候选原始退出仍为非零。
- 本轮材料在 `D:/autostack/plan-artifacts/plan-116/merge-49/`。候选 `language-prepared/prepared.json` SHA256 `4a18349bcd7c0231…`，源状态 `f12e81db2bcbf4f9…`，占用记录和命令计时分别在 `occupancy.log`、`phases.log`。主线对照已选择 `ace-source ace-av`，实质准备等共享车道。AutoUI 合并门与快进落主、规范验证、归档留待本阶段后续收据。

- 合并门排队期间，PLAN-122 已落主至 AutoUI `9fbcbc72` 和 AutoLang `19d96ce9f`（随后测试治理文档提交为 `dcebd8fee`）。两仓的 `git merge-tree --write-tree master plan-116-dev` 分别报告一处及七处重叠冲突，涉及生产源、语法和共享规范。第 48 轮终审和本轮语言门证据保留为原候选证据。新基线上的合并前重新验证为必需。无快进、归档或清理副作用。

2026-11-25 stage: merge | key: PLAN-116:r1 | checkpoint: prepared integration drift | outcome: needs_fix | main: AutoUI 9fbcbc72 / AutoLang dcebd8fee | changes: PLAN-122 source, tests and shared canonical spec | next: work and affected final review

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 49 | from: merge | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI 01c2ead1 / AutoLang 37fa7a3ab | next: work

### 2026-11-25 第 50 轮：与已落主的 Launcher 版本组合

2026-11-25 stage: work | plan_id: PLAN-116 | plan_revision: r1 | checkpoint: PLAN-122 composition | outcome: partial | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | base_commit: AutoUI acf9288e / AutoLang dcebd8fee | current_commit: AutoUI f1abe3cbd929cd111423d5af94035ce1e1a6cb51 / AutoLang 35646ee7acd20c50ab059b1c01639de9d26baf2a | next: grammar and affected integration evidence

- 已在相同开发分支完成重基。AutoUI 同时保留两计划的源预处理回归模块，独立格式补丁已由上游等价覆盖。AutoLang 使用主线已有的 handler 早退能力，保留组件面的裸早退、媒体占位、作者实参、122 的输入捕获、对话框布尔属性及原 JSON 参数规则。两个计划的 W1 与 Vue 交接分别留在各自条目。现阶段只完成文本冲突解决、`git diff --check`、两树 `wt-guard.ps1` 和三个示例原样路径检查，未执行重基后的回归。
- 第 49 轮未进入主检出的构建或测试。老主线对照仅发现完成，因基线推进取消。第 49 轮原记录的 `ace-a2x` 为 391/391，通过分母排除 4 条；395/395 是 PLAN-122 对照结果。
- 原样 020/030 相对 `40abfb1f` 无差分，028 相对已落主 Launcher 无差分。第 48 轮的 §5 合同未变。合并后的共享规范 `m2-autoui.md` SHA256 `e09ce766e1b6cc8b5077893dc3feb776b63e56a9c1783502a7d7d0c5b30b9618`。其余两份规范哈希同第 49 轮。工作树中没有本计划的旧账本或手写索引变更。
- 合并语法指纹探针和单例／固定组、实窗及浏览器控制器放在 `D:/autostack/plan-artifacts/plan-116/integration-50/`。语法探针等待 PLAN-1136 的固定组、PLAN-1139 的回归归档以及 PLAN-1054 的 Gen1 准备。空闲后才开始 Debug 准备；T-04、T-07 仍等组合版本复审。

- **2026-11-25 用户调整合并验证。** 用户确认合并后的代码无需再跑测试，直接继续合并清理。已取消候选运行队列，未启动其准备和测试。保留第 48 轮通过的原样验收及第 49 轮固定组的原始非零结果，证据分别绑定原候选。合成后的 AutoLang、AutoUI 运行回归和落主 smoke 依此次授权均记为 NOT_RUN。
- **语法数据同步。** 用当前候选的 Debug 语法编译器计算主线和合成语法的身份。只有 `age-component`（变更后 `a73ba1367d1fba89…`）、`age-package`（`08082239308af1ab…`）和继承包面规则的 `aac`（`15d0e105b6353835…`）变化。按既有生成器更新固定身份及 AAC 数据，数据文件八种 profile 中仅 `age_package` 和 `aac` 字节变化。新生成字节 SHA256 分别为 `205da52c60a3b144b99cf240616358cc81f87be3264c7a52178fff9dd022911b` 和 `5f5058673887e75706c547c62b8f3215fe81569fe80f668b3616814e3405d87a`。这一过程生成交付数据，未执行测试。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 50 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI f1abe3cb / AutoLang adb96dbd5 | next: review

### 2026-11-25 第 51 轮：合成差分复审与用户授权交接

2026-11-25 stage: review | review_scope: final | reviewer_context: 本会话独立查看合成差分、冻结契约与原终审收据 | plan_id: PLAN-116 | plan_revision: r1 | outcome: pass（用户明确免重跑，运行证据沿用原版本） | reviewed_commit: AutoUI f1abe3cbd929cd111423d5af94035ce1e1a6cb51 / AutoLang adb96dbd50b68e955305f0cac957e8ae5782c1cf | spec_delta: 8ccf0bb1e48218e910cac0cf873a47814ab926eb1b3b9ba7a4e31ade265f4f24 | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | next: merge

- 两仓逐笔 `git range-diff` 核对上游与合成差分。语法、回调投影、布尔属性和 JSON 重载保留两个计划的输入路径。第 48 轮 R-33、020/030 原样验收及当前冻结差分分别保留各自提交身份。AC-05 后续核实实际快进、规范、归档和清理。合成版本未运行测试或部署。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 51 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} | commit: AutoUI f1abe3cb / AutoLang adb96dbd5 | next: merge

### 2026-11-25 第 52 轮：双仓落主、规范接收和收尾

2026-11-25 stage: merge | key: PLAN-116:r1 | checkpoint: prepared | outcome: pass | reviewed: AutoUI f1abe3cbd929cd111423d5af94035ce1e1a6cb51 / AutoLang adb96dbd50b68e955305f0cac957e8ae5782c1cf | delivery: AutoUI 0d4f4c245e4c18505607e86f0333b92d2205cd38 / AutoLang 081794df75a24aeffd9ed3a053d2b512f680c3a3

- 相对第 51 轮基面新增提交仅触及计划文档。再次重基并核对 AutoUI 29/29、AutoLang 30/30 个补丁完全等价。合成树与落主树一致，对应 AutoUI `d8996aef72b11109429722c2f35edbcefa0e9f79` 和 AutoLang `a8bf110be36fea3750917433f62c361e391fcd63`。`git diff --check` 与两树 `wt-guard.ps1` 均通过。
- 合成代码的受影响完整组和落主运行均按 2026-11-25 用户明确指示记为 NOT_RUN。先前固定组原始退出和 56 条原有失败保留在第 49 轮。原样窗和 Chrome 的既有证据保留在此前绑定的收据。

2026-11-25 stage: merge | key: PLAN-116:r1 | checkpoint: landed | outcome: pass | AutoUI: e1d04d553667fb1f97f67307552526c48835e4da -> 0d4f4c245e4c18505607e86f0333b92d2205cd38 | AutoLang: f29a0f70b9f595555eaf2f8517902a05ec641a27 -> 081794df75a24aeffd9ed3a053d2b512f680c3a3

- 两仓 `git merge --ff-only` 均退出 0，实际主线当次 HEAD 分别等于交付提交。既有工作区文档编辑均按原范围保留。

2026-11-25 stage: merge | key: PLAN-116:r1 | checkpoint: canonical_verified | outcome: pass | AutoUI: 0d4f4c245e4c18505607e86f0333b92d2205cd38 | AutoLang: 081794df75a24aeffd9ed3a053d2b512f680c3a3

- 主线 Git blob 与本机文件复核一致。AutoUI `docs/specs/runtime/ace-package-widgets.md` SHA256 `af2125163a5f5615d553eec158aaef56e9bb0e0b424e3f44ac4982c72b66483a`。AutoLang `docs/specs/ace-migration/m2-dynamic.md` SHA256 `c527467254c8724e76503c2054d296f1b8236b74a281ec52ff7bfea0c82fc873`，`m2-autoui.md` SHA256 `e09ce766e1b6cc8b5077893dc3feb776b63e56a9c1783502a7d7d0c5b30b9618`。W1 §14 和 A2Vue §15 已收录两个原样播放器并引用归档。原项目源保持冻结版本。未改旧账本或生成索引。
- R-32 的最小条件已折入本计划 §10。受检 store handler 中 `var p str = .title` 后调用 `store.Two(p, __helper(p))`，若 `__helper` 取 owned `Str`，读源字段槽时报 `mir.use-after-move … (clone source)`。同样的 helper 改用借用 `str` 就通过。原实验源 SHA256 `23d17f88582d846f53acc830422af89c3103fbf6e60fc20d6e8a579008ef9668`。归 AutoLang 受检调用降级 owner 跟进。
- 当前 AutoLang 生产向 `experimental/ace/target/release/av-worker.exe` 时间为 2026-11-22 20:52:01 UTC+8，早于本次落主。主检出两示例预期路径下无现成 `dist/index.html`。未构建 release 或部署，先前实跑使用计划工作树产物。

2026-11-25 stage: merge | key: PLAN-116:r1 | checkpoint: archived | outcome: delivered | archive: docs/plans/archived/116-autoui-media-players-av-vue.md | next: guarded cleanup

- 实际归档路径下核对 7/8，T-08 保留待清理。10 条相对链接均可解析，计划索引、PLAN-121、归档 PLAN-112 及 AutoLang W1/A2Vue 的入链都指向本归档。原 README 的其他工作改动保留。

五组分项计时（第 49 轮归档证据）。候选 `37fa7a3ab`，原始结果 SHA256 `1722a83fb3c16647b9fcf4428f90783e8a4d1f068b74136845a224b3c5ba3a78`，来源在清理前为 `plan-artifacts/plan-116/merge-49/language-run/results.json`。

| 固定组 | 通过／已执行 | 排除 | 实际测试进程墙钟 |
|---|---:|---:|---:|
| ace-source | 1072/1077 | 1 | 13.899 s |
| ace-av | 1723/1774 | 0 | 54.438 s |
| ace-lowering | 9/9 | 0 | 1.637 s |
| ace-a2x | 391/391 | 4 | 106.929 s |
| ace-stdlib | 2/2 | 0 | 4.363 s |

- 五组准备 156.080 秒，C/Python Debug provider 构建 27.912 秒，物化 1.382 秒，合并命令执行 204.495 秒，退出 1。该次等待 71.681、189.186、243.055、4.334 秒，分别归选择、准备、provider 和执行。组发现与清理未分开计时。
- 与冻结的 PLAN-122 对照，source 5 条 `text_record_source` 的 `verify.double-move` 和 AV 51 条既有失败身份及诊断匹配。C 8、Python 7、PLAN-105 的 12 条回归通过。R-33 AV 的求值顺序 0.396 秒，模型注解空白 0.337 秒，导入 store 注解 0.380 秒，文本及整数等值 0.465 秒。JavaScript 双 Dyn 标签用例 0.764 秒。
- 合成后没有增加运行样本。AutoUI 受影响回归与 AutoLang 重跑按用户指示取消。第 48 轮的原样 AV/Iced 和 A2Vue 保留其各自可执行件、源码与受控输入。

2026-11-25 stage: merge | key: PLAN-116:r1 | checkpoint: cleaned | outcome: pass | delivered: AutoUI 0d4f4c245e4c18505607e86f0333b92d2205cd38 / AutoLang 081794df75a24aeffd9ed3a053d2b512f680c3a3 | archive: docs/plans/archived/116-autoui-media-players-av-vue.md

- 四棵工作树逐一确认提交、干净状态、主线祖先关系及最新 `wt-guard.ps1`。四树和两条已合并的 `plan-116-dev` 均已移除。组目录和 Git 注册复查为空。构建产物随各工作树移除。仓外临时范围的 22 个 `node_modules` junction 只解除链接，随后通过 guard。该范围已移入 Windows 回收站，原位置不存在。保留登记仅更新 PLAN-116。
- 终态核验 8/8，归档与四个入链可解析，两仓交付提交在主线历史中。批量回归按主线新治理，在上次 `b1835f26` 窗口内未发现新的十倍数交付，本计划只完成两个播放器的交付。用户指示本次合成与合并后不重跑测试。主线原有文档工作改动保留。

stage: goal | plan_id: PLAN-116 | plan_revision: r1 | round: 52 | from: merge | to: done | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-116/{auto-ui,auto-lang} removed | commit: AutoUI 0d4f4c24 / AutoLang 081794df7 | next: done
