---
plan_id: PLAN-216
status: archived
delivered_commit: fcaead4fa69628553b1dabcb1c2585ddbf0563c8
delivered_at: 2026-12-20
feature_name: reader-ace-vue-routes-and-document-surface
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-20
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: []
affects: [auto-ui, auto-reader]
supersedes_spec_components: [docs/specs/runtime/ace-route-page-loading.md, docs/specs/runtime/ace-package-widgets.md, docs/specs/ui/autodown-reading.md]
new_spec_components: []
touched_goals: []
---

# PLAN-216 · ACE Vue 路由的 Web 端口、Store 作用域与阅读表面

## 0. 变更摘要

恢复 Reader 的四个受检 Vue 页面。书架、详情和阅读页需要 Web 端口，设置页应能独立加载。交付给 READER-012 T-00 复验。

## 1. 目标

真实路由可打开书架、详情、正文、设置并返回。Vue 页面自己装载文档，文件端口选择浏览器实现。保留非法页面诊断、共享 Store 的单一实例及桌面既有选择规则。

## 2. 架构方案

AutoUI 主导，仅改本仓。Reader 提供只读消费样本，负责导入、原件、服务会话、Notes 与 PDF 业务。若受检模块缺少可表达外部函数的接口，T-00 给出最小对照及实际 owner，独立交付后续行。框架不识别 Reader 的文件名、路由、业务类型或 DOM id。

## 3. 技术栈

Windows、Rust dev/test、auto-ui-tools 的 ace-vue、auto-ui-runtime 的包编译和文档表面、Vue/Vite 与离线浏览器。固定依赖与工具指纹，独立测试数据、输出、进程、端口和浏览器目录。禁止改写生成物、切回旧生成器或向页面注入适配器。

## 4. 需求分析与背景调查

源自 [Reader 执行顺序](../../../../auto-reader/docs/design/06-reader-notes-execution-sequence.md)、[路线](../../../../auto-reader/docs/roadmap-v0.6.md) 和 [READER-012 §9](../../../../auto-reader/docs/plans/012-pdf-product-reading-and-page-locators.md)。用户要求补齐 012 前置。核对 [PLAN-124](124-autoui-u03-routes-and-outlet.md)、[路由合同](../../specs/runtime/ace-route-page-loading.md)、[包组件合同](../../specs/runtime/ace-package-widgets.md)。原 124 夹具含故意损坏页。D-1153-04 记录过设置页现象，原生异步能力无法证明 Web 端口可用。

起草检出 AutoUI 02722d4189c498ca80a258e0b8105086037bb475。Reader d3f9d579ff632b04fd7ef2974759bb348b45b3dc 的 src/front/app.at 引入 BooksStore。三个 pages/*.at 的 use.web 引用 ports/*.at。engine_host.web.at 经 engine_host.ts 导出 mountProductEngine，file_host.web.at 转发文件函数，picker_mode.web.at 有本地实现。隔离生成的前 3 页均为 source.use-rs.syntax，设置页报 BooksStore has no checked widget consumer。原工具指纹与路径见 §9，需重建核对。主检出另有设计稿，勿混入。

## 5. 详细设计

1. 跟踪 crates/auto-ui-tools/src/vue.rs 的 VueProject::from_workspace_with_request、ace_front 和 incremental_compile_changed 到 crates/auto-ui-runtime/src/ui/ace_route.rs 的 resolve_page、route_candidates 及 ace_package_sfc.rs 的 generate_route_file、prepare_page。分别冻结导入解析、路由模块闭包、受检调用、SFC、ext 资源和浏览器运行结果。先区分生成器与服务端问题。
2. 在投影前按 Web 目标解析本地端口，复用现有目标选择与资源复制规则。保留声明、形参、返回和值等待语义，绑定选定的 .web.at 本地函数或转发的 TS 导出。核对导入别名、资源路径、依赖变更和卸载行为。ace_source_prep.rs 的 resolve_useweb_in_package_units 供桌面参照，不能把 .vm.at、空函数或常量成功值发给浏览器。
3. 检查 entry_units 与 prepare_store_units 在壳、实际消费页和无消费页的依赖。仅带入可达声明，壳拥有一个共享状态，保留实质孤立、未知名和重名诊断。逐页保留 ROUTE_DIAGNOSTIC_SFC_PREFIX 和出错模式。清洁与增量构建结果一致。
4. 验证真实页面加载、实际调用及离开后清理。若首错解除后暴露其他缺口，记录下一实错和归属。Reader 负责服务端过期与会话回收，AutoUI 核实宿主挂载和卸载通知边界。

### 规范增量

| ID | 文件 | 变更与理由 | AC |
|---|---|---|---|
| SD-01 | docs/specs/runtime/ace-route-page-loading.md | 在逐页诊断基础上定义可达 Store 闭包和错误隔离，使无消费者的兄弟页可打开 | AC-01、02 |
| SD-02 | docs/specs/runtime/ace-package-widgets.md | 增补路由页本地 Web 端口的受检绑定、目标选择、资源与刷新语义，避免错误后端或占位调用 | AC-01、03 |

交付时记录 Reader 复验所需提交和命令，Reader 自行更新其执行顺序与路线。无其它设计或路线变更。

## 6. 测试设计

均待执行。沿 crates/auto-ui-tools/tests/plan124_ace_vue_routes.rs，新增同目录 plan216_ace_vue_ports.rs。目标为 AUTO_UI_ACE_VUE=1。准备与运行分账。先在同级依赖齐备的隔离工作树运行 `cargo test --offline --locked -p auto-ui-tools --features ace-vue --test plan124_ace_vue_routes --test plan216_ace_vue_ports --no-run`，再去掉 --no-run 并追加 `-- --test-threads=1`。预构建真实工具，记录命令、指纹、依赖、准备和清理时间。每个新增用例含清理不超过 10 s，缺项、零选择、错误页和超时均不能过门。

| 用例 | 操作与判据 | AC |
|---|---|---|
| V1 | 本地 .web.at 函数与转发 TS 函数返回不同动态值，另设 .vm.at 区分。实际点击、等待并读回值。删出口、错参数、同名冲突、越界导入均须具名拒绝，恢复后通过。改 TS/端口并增量刷新，与清洁构建对拍 | 01 |
| V2 | 壳和两消费页共享 Store，切页后值保持。无消费设置页可进出。故意破坏一页只该页带对应诊断。真正孤立或未声明的 Store 仍拒绝。复跑 124 原样例 | 02 |
| V3 | 隔离复制固定 Reader、依赖包及资产。重建前端并用真实服务经四条路由，浏览器选文件、打开 EPUB、进入 PDF 样本，看到真实正文和画布、返回、重开，核无重复挂载。追跟 TS、同源资产和错误日志。对照 TXT/MD、桌面 AV 原有 EPUB 与默认关闭 PDF 开关。记录宿主退出和服务记录各自状态 | 03 |

## 7. 验收标准

- AC-01 work · V1 的合法值、失败诊断、恢复和资源更新均可观察。
- AC-02 work · V2 的状态、路由隔离与原 124 回归全部成立。
- AC-03 work · V3 四页无诊断占位，真实文档与端口工作，原格式和桌面无回归。保留 Reader 自己的双端与 Notes 验收。
- AC-04 review · 独立上下文在同树精确提交复演 V1～3 的关键正反例、实际消费和增量刷新。
- AC-05 merge · 交付受审提交、合同及可复建回执，再交 Reader 复验。

## 8. 执行步骤

使用 C:/Users/zhaop/.codex/worktrees/reader-216/auto-ui，分支 codex/reader-216。共享计划留主检出。独立输出 D:/autostack/plan-artifacts/plan-216/。有任务跟踪器时按以下编号登记。

- [x] T-00 work，无依赖。固定工具与消费提交，在 vue.rs 和 ace_route.rs 上用 V1～3 分离首错、核现有可用实现、冻结责任和实际复现，记录 AC-01～03 基线。
- [x] T-01 work，依赖 T-00。修复路由页实际依赖闭包和 Store 作用域，补 V2 与 SD-01，验 AC-02。
- [x] T-02 work，依赖 T-00、01 及已确认的接口。接通受检端口与资源，补 V1、V3 和 SD-02，复跑 V2，验 AC-01～03。
- [x] T-03 review，依赖 T-02。冻结实施写入，独立复演 V1～3 并绑定提交，验 AC-04。
- [x] T-04 merge，依赖 T-03 通过。交付、归档、核对合同和消费回执，验 AC-05。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-216 r1 · outcome: pass · next: work T-00。起草证据为 Reader 的 D:/autostack/plan-artifacts/plan-012/continue-012/vue/auto-reader/gen/front/vue/src/pages/ace-route-error-{0..3}.vue。历史命令 `auto run -r vue --server vm -B 17927 -F 17926` 仅取生成结果，工具 SHA-256 为 1cd45d0571e8eced87fc5da728b79563781d63f6a7fbf54c395e0f2b6bff622e。尚无当前 AutoUI 重建、产品通过、独立复审或交付结论。

### 2026-12-13 · stage: work · r1 · outcome: blocked · 2/5

工作树与分支见 §8，基线 7eaa00c2。依赖为同级 git archive 的 AutoLang aced76190406ae5f4eaa9315837efdbaf908065f、AutoWeb 9d263973a289f36bfa5b4588db818fd4b1ad1055 和 AutoDown 84f67df7be8546eaece576146506f46a5fa128b2，取材分别 24.926、0.408、3.066 s。只跑定向用例，无统一队列等待。目录 D:/autostack/plan-artifacts/plan-216/。Reader 只读消费提交 d3f9d579ff632b04fd7ef2974759bb348b45b3dc，复制 pac.at、src、vendor 和同级 Notes 组件。浏览器离线依赖 pnpm install --offline --ignore-scripts --config.node-linker=hoisted，17.118 s。

**T-00。** cargo build --offline --locked -j 4 -p auto-ui-tools --bin auto-ui-tool --features ace-vue，518.380 s。工具 9110d5812cf7919b31c3cae64b6c99c25936eece10fc5ad935ef5b717a4e5f8e。case.py 通过 gen-vue 生成普通三页成功 0.9869 s；Store 显式与别名的设置页均失败 0.6349、0.8074 s；孤立 Store 正确拒绝 0.1838 s；本地函数、转发 TS、缺实现均误报 use.web，0.4524、0.4699、0.4386 s。首次完整生成准备 50 s 超时，独立重做 149.396 s 退出 0，四页均为 §4 所述错误。V1 最小实参、负控与接口责任见 [AutoLang PLAN-1350 §9](../../../../auto-lang/docs/plans/archive/1350-checked-vue-web-function-bindings.md)。受检组件路径只识别已登记的挂起操作。绑定 ES 导出及 Promise 返回需要可复用的受检接口，不能用 VM 空函数替代。

**T-01、V2、AC-02。** 7922a19a03e4df71257c4a16964bc0b5e3c3aa1e 按壳已绑定的独立 Store 模块及投影后的导入保留消费者，设置页不再带无关 Store。显式、别名恢复，孤立仍拒绝，0.6539、0.6293、0.1541 s。受检 VueProject 复核 17.165 s 暴露字符串 Init 错误，再用完整 widget 转移后 37.728 s 产出 settings.vue。浏览器宿主接存储前改字号仅当前页可见，刷新验证失败。接通后最小三页 Vite 打包 2.416 s，static3.py 真实按钮计数 0→1→2，进入设置改大字号并返回仍为 2，设置页刷新仍为 large，1.763895 s。此前开发服务器和隔离冷启动超时 56.003、9.712、40.049 s，切预构建静态发布件实测。首轮准备 59.914 s，124 与新增测试 3+2 通过，18.914 s。后续准备 43.683 s，三项 1.81 s。一次并发链接磁盘空间不足 33.768 s，改 -j 1 和系统临时目录，5.991 s 成功，3+3 通过 20.674 s。

**实际入口的后续故障。** Reader 生成 100.168 s、打包 1.946 s，首测静态服务缺 /api/books，4.592 s，接真实服务仍报 ace.widget.http: invalid request，8.220 s。定位到 crates/a2x-ts/src/lower/mod.rs 发出带 method GET 的文本请求，checked_widget_view.js 只接收字符串 GET。1fef4facd73722f45eea2653c3052c7a2a215a2c 补上文本 GET 和同型 PATCH，写请求保持不可重试。初次准备 40.420 s，回归 33.563 s，新夹具模型字段发生语法拒绝。改为明确的 report_text 字段并保留实际 GET 和 PATCH。http-check.py 通过同源 HTTP 服务独立读回 GET 无请求体、PATCH 为 patch-body，浏览器显示 observed→updated，1.252974 s。

**最终复验。** §6 命令 -j 1，准备 4.396 s、运行 17.989 s。原 124 为 3/3、15.64 s，216 为 4/4、1.47 s，逐例另测含进程退出依次为共享及增量 0.787122 s、字符串 0.611993 s、孤立 0.130158 s、HTTP 0.655229 s。工具 SHA-256 fb99de7a829bc007d84cfec5e75ccc0f1ecd7bb56dd79b53fcdb2df0a56cf095。Reader 全量 gen-vue 113.379 s，vite build 2.028 s。settings-http.py 将 /api 转发到隔离 Reader 生成服务 9577b421…，访问 /#/settings，实际点 A Large、Compact，读 localStorage 的 br-font-size 与 br-line-height 后刷新，两个选中样式都保留，零页面异常，含清理 1.799637 s。reader-settings.png SHA-256 22679215970ce99562794b3f3ac739b762241700112b40694ebb47ede302f1fd。测试服务转发只作独立验证。其余三个页面仍为 source.use-rs.syntax，构建成功不能计 V3 通过。

**接续。** T-02、AC-01/03 待 1350 确认接口，AutoUI 仍需完成本地端口解析、依赖与资源更新、受检调用、错误隔离、四页产品、旧格式和桌面复验。AC-04/05 未执行。仅实施分支，未发布。

### 2026-12-13 · stage: work · r1 · outcome: blocked · 2/5

AutoLang PLAN-1350 已合并，T-02 接入其 `AgeWebImports`。原实施工作树已被清理，按分支重建于 C:/Users/zhaop/.codex/worktrees/reader-216/auto-ui，先并入 master 0a006fd3（无冲突）；master 此后前进到 b2ff32a5（PLAN-226/227），分支尚未再同步。同级依赖取各仓 master 的 git archive：AutoLang d9230278aedffe27cddbb142782753559cfb76d1、AutoWeb 10db13179af1f1cf35ba9f5ca7d05bd9e37082f0、AutoDown 84f67df7be8546eaece576146506f46a5fa128b2。实施提交 ed7de172、97fc939a、c86144f2、6e63c911、82c3869a，未发布。输出仍用 D:/autostack/plan-artifacts/plan-216/，`CARGO_TARGET_DIR` 指向其 `target`。工具 `cargo build --offline --locked -j 4 -p auto-ui-tools --bin auto-ui-tool --features ace-vue`：依赖快照更换后全量 183 s，其后增量 45–63 s，SHA-256 0f426a8bf67c403af497dea5bc10089ba78abf1d4acc279f0c57933b05dfe5c8。

**T-02 实施。**

1. `crates/auto-ui-runtime/src/ui/ace_web_ports.rs`：投影前按 Web 目标解析 `use.web <fn>` 导入。`.at` 路径优先 `X.web.at`，与 ext 复用同一选择规则，`.vm.at` 不进浏览器。端口内声明的函数是 `Local` 绑定，端口文件作为同级单元进页面闭包；端口转发的导出或直接写的 `.ts` 是 `Host` 绑定，签名读自模块导出（`export [async] function`、`export const … =>`，参数与结果为 string/boolean/number，`Promise<T>` 表示须 `.wait`）。绝对路径与 `..` 具名拒绝 `ace.web-port`；其余留 `Unresolved`，由绑定器以 `source.use-web.signature` 具名拒绝。
2. `ace_package_sfc.rs`：`generate_route_file` 先解析端口，页面在 `compile_age_package_widget_runtime_web` 下编译。声明了函数导入的页面一律走受检 widget 通道，因为只有该通道发射调用。场景编译与运行时编译都失败时，报带绑定那一次的诊断。
3. `checked_widgets.rs`、`checked_widget_view.js`：SFC 从 `@/ext/<path>` 导入每个导出，在视图工厂内按调用符号登记 `globalThis.__a2xWebImports`，按实例引用计数，最后一个实例卸载时释放。挂起宿主等待 Web 调用交出的 Promise 并回传结算值，不取消、不重试。
4. `vue.rs`：导出模块在完整构建（ext 集）与增量构建（`write_if_changed`）里都复制到 `src/ext/<path>`。
5. 真实产品暴露的宿主缺口：Web 等待期间，兄弟过渡替换页面模型或改动共享 Store 时，挂起的过渡会被取消或续段被跳过，没有任何报错，选中的文件就此丢失。现在 Web 等待跨兄弟发布保持挂起，回包时接管当前所有者并带上等待前的改动；没有写 Store 字段的过渡按 Store 当前值提交，写了的仍按原基准丢弃（`currentStoreBase`、`rebaseWebWait`）。HTTP 等待的既有语义不变。
6. 受检渲染器补 `scroll-pane`（轴到滚动类、原生滚动、所有权标记）、`image`/`img`、`progress`、`doc-surface` 挂载点。超过 4 MiB 而拆成 `X.ace.js` 的页面，登记随 import 留在工厂内。
7. SD-02 写入 `docs/specs/runtime/ace-package-widgets.md`。SD-01 已在 7922a19a。

**V1、AC-01。** `plan216_ace_vue_ports::checked_web_ports_bind_local_and_forwarded_functions`：本地 `.web.at` 函数、转发的同步与异步导出并存，`.vm.at` 不入页面。错参数（导出为 `source.use-web.argument`，本地函数为 `source.argument`）、同名两路径（`source.use-web.conflict`）、缺实现、越界（`ace.web-port`）、删导出各落在单页诊断，兄弟页照常生成；恢复后与首次生成逐字节一致。改端口与导出模块后，增量结果与清洁构建逐字节一致，ext 副本同步。浏览器实测（Playwright Chromium，预构建静态件，`t2/run.py`）：`start → web start`（本地函数，不是 `.vm.at` 的值）→ `ts 1`（等待异步导出）→ `ts ts 1`（同步导出）；离开页面后注册表清空，返回后重新绑定；零页面异常，1.535 s。

**测试。** §6 命令 -j 1：124 为 3/3（16.97 s），216 为 5/5（2.48 s），plan1072 为 1/1（2.43 s），准备 88.6 s。`auto-ui-runtime --lib ace_web_ports` 单元 3/3（0.00 s，链接 140 s）。运行时套件：`plan980_package_sfc` 22/23、`plan980_closure_sfc` 2/2、`plan105_p013_sfc` 4/5、`plan120_a2vue` 1/1、`plan124_routes` 5/10。四处失败（p057 的 store drain、p980 tool wiring 的 fp_editor 组件通道、p105 的缺 Store 单元拒绝、p107 图表图例的 `source.age.view-list`）把本次改动文件切回 0a006fd3 后逐条同文复现，属既有失败，非本计划引入。`plan124_routes` 另有 5 例要求预置的 `ACE_NODE_DESKTOP_PREPARED_RUSTC`，未执行，不计通过。

**V3、AC-03。** Reader 消费 d3f9d579 隔离复制（pac.at、src、vendor 与同级 Notes 组件），`gen-vue` 3m7s 至 5m27s，退出 0。书架、正文、设置三页是真实受检页面，无诊断占位；详情页仍是诊断页。后端用现存的 `auto-reader-0f93a0e7-back.exe`，与消费版本匹配的 `reader-4fa17f92-back.exe` 已不存在。真实服务走查（`v3/run.py`，7.2 至 8.1 s）：

- 书架页空库、导航与 Demo 列表正常。点「导入书籍」，经隐藏文件输入选一份真实 TXT，页面自身的 Web 端口依次完成 `uploads/begin`、上传、`import-upload`，服务记录了这本 txt 书。
- 之后页面在解析 `import-upload` 响应时 trap（`dynamic value does not match object,dyn`）：该替代后端把响应双重编码为 JSON 字符串，页面按对象解析。归 Reader 页面与后端的契约及后端版本，本轮未下结论。
- 阅读页挂载并渲染真实界面（工具栏、搜索、注释、目录、进度条、上一章与下一章），零页面异常；本章显示「内容缺失」，真实正文没有出现。
- 设置页本轮因前一步失败没有走到，仍是 T-01 记录的 1.80 s 结果。

**下一实错与归属。**

1. AutoLang。AGE 包面把 `text .book.title {}` 这类文本叶脱糖成隐藏函数时，字段若不是具名记录类型（`var book = null`，或对象字面量初值），隐藏函数没有模型参数，诊断 `source.undefined: no local named self in scope`。最小复现不带 `use.web`，与分支重复无关；`type Book` 具名记录、属性绑定、处理器内读取都通过。详情页因此停在诊断页。复现件在 `t2/dup`。
2. AutoUI。受检渲染器的 `scroll-pane` 没有控制器语义，`controller`、`anchor-target`、`anchor-revision` 的定位与恢复未接，目前只有原生滚动。
3. Reader。`import-upload` 的响应形态与后端版本；真实正文需要与消费版本匹配的后端。EPUB 与 PDF 样本、TXT/MD 对照、桌面 AV 原有 EPUB 与默认关闭的 PDF 开关均未执行。

**接续。** AC-01、AC-02 成立；AC-03 未成立，三页真实，详情页与正文内容受上述三项限制；AC-04/05 未执行。T-02 保持未勾，计划留在 executing，分支未发布。D-1350-01 的 AutoUI 接入腿已由 V1 与书架页的真实导入证实，可在 AutoLang 侧关闭。

### 2026-12-20 · r1 · 独立复核受阻 · 2/5

保留前两条 12 月 13 日的实测和失败记录。后续实施在 `codex/reader-216`，尚未向 master 交付运行时代码。Reader 联合开发版本已能使用受检四页、离线文档宿主和预构建桌面路由。旧记录中的详情页占位与正文缺失已在新组合中复核。分支报告及回执可由以下命令取得。

```powershell
git show ad71c991c:docs/reports/216-reader-ace-verification.md
git show 74e6140e9:docs/reviews/216-reader-ace-vue-routes-and-document-surface.md
```

独立复核 abb8f7eed 记录了两项正常运行和 asi 首次导航超时。该项含浏览器退出共 121.4751684 s。后续候选 ad71c991c 显式使用完整 Chromium 1248 和独立临时环境，增加资源预检。复核 74e6140e9 在 03:22:41 测得 CPU 占用 100%，可用内存 5,374,865,408 字节。首项在 1.164156 s 内返回 BLOCKED 和退出码 75，没有启动浏览器。其余五项未运行，R4 与 AC-04 未关闭。保留 T-02 至 T-04 未勾选，未修改 10 s 限额。

### 2026-12-20 · r1 · 独立复核通过 · 4/5

[实施核验](../../reports/216-reader-ace-verification.md) 和 [最终复核](../../reviews/216-reader-ace-vue-routes-and-document-surface.md) 对应受审提交 `ad71c991c1493037c4040545760c4a3cb197f003`，签收提交 `7cf10af70944346c046b09791ffb3cbac0b7c607`。R1～R3 的端口反例和 R5 的 Reader 复演已通过。R4 先通过两例，另一次预检以 75 拒绝，恢复后其余四例通过。六个正式场景含清理耗时 1.461 至 2.227 s，均确认真实调用、离页释放、返回重绑和正常退出。前次失败和过载拒绝原样保留。AC-01～04 通过，AC-05 尚需核实合入树和真实消费。

规范清单按审查回执补列 [AutoDown 选区合同](../../specs/ui/autodown-reading.md)，对应真实文章与卡片选区，配合 SD-01、SD-02 交付。Reader 的 PDF、双端和 Notes 业务仍由 Reader 验收。

### 2026-12-20 · r1 · T-04 本地交付与归档 · 5/5

- 受审代码在 `c6efaccf0` 上重放，`94fe5f566` 的树与合成预演一致。主干窗口主题及打开前验证均保留。补充复核为 `51c2ece97`，独立签收 `319c81ca4`。最终两条提交只更新复核和交付报告。
- `git merge --ff-only` 已将本地 master 从 `c6efaccf0` 推进到 `fcaead4fa69628553b1dabcb1c2585ddbf0563c8`。三个规范的 Git 文件与受审内容逐一相同，摘要与复建命令见 [T-04 报告](../../reports/216-reader-ace-verification.md)。合入前后 55 个既有未提交文件内容与 5280 个未跟踪文件的路径清单一致。未推送。
- 工具采用原锁和 AutoLang `1dfc38494c9fbc8087a56a4410f9ed5400b8b4e9`，dev 准备 824.334 s。tools 与 runtime 两组定向准备 68.863、428.132 s。实跑拓扑 4、1072 恢复 1、原 124 路由 3、216 端口 7 和 runtime 8 项，合计 23/23。原图库 12.157 s 为既有用例。新增测试保留全部失败、预检退出及正常退出记录。
- 真实 Reader 输入固定在 `7368fb17`。新工具重建四页，24 份 Vue 源码相同，开发件只差 13 处源路径。桌面 EPUB 原文、默认关闭 PDF 负控和 Web PDF 上传、关闭与偏好恢复均通过。独立复核者在合成版本重验 document 1.596 s、book 1.456 s、PDF 5.812 s。AC-05 已完成，新工具 SHA-256 `1559f541fe05c16d6d8813e55b73cdcb28a0e1b7651adc4f061fc236ebec201a` 与输入交给 READER-012。后续开关策略、双端和 Notes 验收由 Reader 承接。
- 归档提交 `9f08ad3c850ff3603dffe9385ca3df7c8072ef23` 已写入本地 master。复核合入祖先、专用检出干净且无忽略文件，再经 `wt-guard.ps1` 确认无重解析点，已移除专用 AutoUI 工作树和已合入的 `codex/reader-216` 分支。原审身份仍在本地 `refs/plan-recovery/216-reviewed-r1`。
- 已在 `D:/autostack/plan-artifacts/.retention/policy.json` 登记 `ui-216`。READER-012 持有交付工具、四仓离线快照及原始失败和复演材料。Reader 双端验收完成并转存必要证据后，由持有者复核范围和清理条件。未移除同级依赖目录。

## 10. 待澄清事项

12 月 13 日的核查结论保留如下。AutoLang PLAN-1350 的受检调用接口已由 T-02 消费。解除 T-02 余下部分需要三件事：AutoLang 修正非具名记录字段的文本叶脱糖（详情页）；AutoUI 为受检渲染器的 `scroll-pane` 接上控制器语义，或由 PLAN 另行安排；Reader 提供与消费 d3f9d57 匹配的后端，并确认 `import-upload` 的响应形态。Reader 的解除条件仍是获得可重建提交并复验真实路由，不取决于计划编号。

上述早期事项已由具名记录、滚动控制器及同版本服务复演解除。AutoLang 017 及更高版本的锁文件更新不在本次交付范围。
