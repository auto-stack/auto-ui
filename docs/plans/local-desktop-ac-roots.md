---
plan_id: LOCAL-UI-DESKTOP-ROOTS
status: executing
feature_name: desktop-ac-roots
author: [Codex]
created_at: 2026-12-28
updated_at: 2026-12-31
plan_revision: 1
current_step: 1
total_steps: 3
depends_on: []
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---
# auto-ui · 多根原生桌面程序和 AutoUI 语法

> **2026-12-31 交接**　两仓从 `master` [接续](../design/autoui/desktop-release-roadmap.md#spark-handoff)。`codex/spark-desktop-handoff` 保留作历史对照。下文引用的本地工作树和授权范围对应各自验证阶段。

## 0. 变更摘要
最初仅在两仓本地实现和验证。沿用 Spark 集中取号规则，先登记本地标识。工作树与正式安装隔离。

## 1. 目标
AC 独立支持完整 AutoUI 界面语法及多个活动根。保持三个应用源码不变，Windows x64 编译完整独立 release EXE，和同源码的修正版 A2R 作对照。

## 2. 架构方案
官方语法和组件 IR 作为唯一声明来源。构建时生成原生界面与 AC 机器代码，静态链接宿主，声明与事件执行分开验收。拒绝未实现操作，禁止静默丢弃界面、服务和事件。按根隔离运行时资源与存储，显式定义生命周期及并发语义。

## 3. 技术栈
Rust、Cranelift、Windows x64 MSVC、AutoUI/Iced、Python 3。本地离线 SDK。

## 4. 需求分析与背景调查
auto-ui@dfa86fe86，参见 docs/plans/local-calc-ac-static.md 第 9 节、docs/specs/runtime/native-codegen-semantics.md 及 AutoLang Design 63。旧路径只有 Calc 标量、文本、单根。Calendar da2bd5e、Edit 47e6758（specs/auto-edit）、Jade 9530a1b，均有 store、后端与组件包。前端语法基准见 AutoUI crates/auto-ui-compiler/src/aura/types.rs 与 auto-ui-dialect。既有发布脚本含 AV 的应用须重新核验实际调用，不能充当原生对照。

## 5. 详细设计
接入官方 AutoUI 方言和 AURA，独立编译声明、循环、组件、路由和绑定，不依赖 Calc 的语法子集。
为 tools/ac-desktop 实现多活动根，验证存储、事件、缓存与资源隔离。
用三份实际源码生成两端发行程序，复测窗口、计算/编辑、重启、耗时与内存。
### 规范增量
SD-01 在 docs/specs/runtime/native-codegen-semantics.md 记录经测试的多活动根约定（AC-01）。SD-02 记录验收通过的实际语法和应用边界（AC-02、AC-03），不得超出实测范围。路线图及上线策略维持不动。

## 6. 测试设计
V-01 多根交错、相同键、销毁、复用、跨线程与错误恢复；V-02 官方语法、真实源码和旧子集负控，验证发射与调用；V-03 每应用核对输入哈希、静态清单、Release 构建、实际业务功能及新进程执行，条件齐全后同机交替对比。工作阶段新增短例小于等于 10 秒，分离编译准备和多轮性能实验。正式复审与合入阶段固定组后置。

## 7. 验收标准
AC-01 根可共存、存储及资源无串扰。AC-02 完整 AutoUI 声明到可用桌面控件与业务消息闭环，拒绝错误绑定。AC-03 三个应用双端同源码静态原生 release 可交付、可比较。不得用 AV、Web、替代应用或简化样例抵充。

## 8. 执行步骤
D:/autostack/.wt/desktop-ac-roots/auto-ui，local/desktop-ac-roots。证据 D:/autostack/plan-artifacts/desktop-ac-roots。
- [ ] T-01 work · 接入官方 AutoUI 方言和 AURA，独立编译声明、循环、组件、路由和绑定，不依赖 Calc 的语法子集。 V-02 / AC-02
- [x] T-02 work · 为 tools/ac-desktop 实现多活动根，验证存储、事件、缓存与资源隔离。 V-01 / AC-01
- [x] T-03 work · 用三份实际源码生成两端发行程序，复测窗口、计算/编辑、重启、耗时与内存。 V-03 / AC-03

## 9. 复审记录
stage: new · LOCAL-UI-DESKTOP-ROOTS r1 · outcome: pass · next: work。用户本轮已授权。

### 2026-12-29 本地执行
工作树 local/desktop-ac-roots。AC-01 已通过，AC-02、AC-03 仍在进行。未合并、未上传。
工具 tools/ac-desktop 提供官方方言与 AURA 声明生成、静态应用与显式互操作路径。已接入窗口、子组件消息、文件选择、菜单、编辑器、富文本受保护回退和阅读定位。完整语法到可执行语义仍需持续验证。单独生成清单不算完整应用成功。

- V-01 原生 ABI 两根交错、同名键、销毁、地址复用和跨线程 4×20 轮。桌面缓存与持久化、真实 Calendar 双根场景另测。见 lang/probe-roots-1/multi.log、host/matrix/test.log、cal-ac/host/count-7/test.log。
- V-02 官方前端读取三个应用及 Calc，主业务输入按 SHA-256 核验。Calc 181 个差分场景、1138 次事件未发现偏差。新生成器 133 项通过，2 项原有忽略，桌面工具测试 42 项通过，样式和排序另测 4 项通过，桌面入口相关 7 项通过。见 host/surface-test.log、compiler-final.log、host/unit-8.log。
- V-03 Calendar 编译出 AC 静态根和 Store，采用原生宿主投射与进程内后端。Edit 和 Jade 同样已完成 AC 静态根与 Store 的生成、实窗及工作流测试。Windows 盘符路径下 Jade 自动草稿保护判定有缺口。不得将这些结果当作三款独立 AC 应用验收通过。

正式入口默认不启动开发工具，显式选择渲染器时保留用户设置。Calendar A2R 与 AC 静态根生产构建月视图实窗逐像素一致。Edit 和 Jade 的原生构建由 editor_desktop.py 在目标目录从同源项目生成，混合目标均显式标注。新增 editor_link_probe.rs 通过真实 AC 静态包向原生控件分发编辑操作，双根模型状态验证见 edit-host/roundtrip-quit18/run.log。共享编辑器键的跨窗口并发仍需单独验证。

六个实测 EXE 在 local-release，按应用输入逐项核对。每侧预热一次再交替采样六次。结果仅适用于当前原生方案。独立 AC 仍需补齐应用模型、宿主及服务整合，且 Jade 同名处理器存在重复弹窗风险。阶段仍为执行中。

### 静态编译后续验证

binding6/edit-strict.json、binding6/jade-strict.json 分别生成 218、334 条根消息分发，未把无处理器声明计入。模型快照支持单精度坐标、64 位时间、字符串列表、整数列表和动态对象列表。共享 Store 的子组件按所属根转发事件。局部列表赋值到模型后的读取已修复，Calendar 复测见 cal-ac/host/count-18/test.log。

表 10 新增 38 个桌面接口，帧测试见 lang/v10/19/probe.log，原生测试见 edit-host/ac-ops/isolated-2oe6r9kh/test.log。8 个实链操作和实际 Edit 文件后端小程序分别见 edit-host/frames19b/run.log、edit-host/api-live1/run.log。APE 仅用隔离空目录。

组件定时器添加独立计数与布尔条件，6 项定向测试和 90 次原生脉冲通过。子组件转发实测使用 Calendar 的四个事件。记录见 binding6/timer-run.log、binding6/run.log、cal-ac/host/child19/run.log。完整应用若有未编译的处理器必须拒绝。见 static/reject19.log。

### 发布试验更新

完整 Edit 使用 AC 21 编译 474 个消息入口、431 个状态字段，未缺席处理器。窗口及业务测试采用原版 47e6758，生成时使用 AutoUI binding6，仍需 A2R 子控件和后端。初始化重复、缺失条件打印和循环对象所有权错误已修复。多层目录树释放后零残留。记录见 lang/contract-21/auto-edit、lang/verify-print.log、edit-host/roundtrip21/run.log、static/pair21/summary.json。当前开发版 AC 后续改动单独验证，不能以此宣称独立发布通过。

Calendar 和 Edit 完整构建分别为 A2R 111.03 秒、160.64 秒，AC 静态根与原生宿主 136.30 秒、196.91 秒。记录见 calendar/full-recheck/timings.json、static/full-build/timings.json。无显式 Init 的根已允许只调用构造器，三个原始应用的生成结果与上一轮逐字节一致，见 binding7/comparison.json。

Jade 原始应用在活动状态按控制流区域回收后，通过 1,029 个函数的 MIR 校验。第 23 轮在 LcImpactGo 的机器码发射阶段收到 Cranelift CodeTooLarge。保留所有校验与资源上限。见 edit-jade/ac-grammar/verify-regions-final.log 和 edit-jade/ac-grammar/guarded-jade23/result.log。

Jade 的 LcImpactGo 在 MIR 中有 289 个标量返回点。编译器现在共享正常标量返回时的释放代码，含所有权的返回值仍按槽分别转移。9 项状态测试通过。多返回值程序在变更前后分别执行 1,536 次事件，4,608 项值检查一致。见 edit-jade/ac-grammar/mir23-jade/counts.tsv、state-lane24-group.log、multi-owned/release24/abi-run.log。Calendar 重建版以 2028-02-29 为基准，两侧月视图无差异像素，各 432 个操作检查通过，见 calendar/full-recheck-verify/gui-1-verified.json。

第 24 轮 Jade 已生成 AC 静态包和可运行的 Windows x64 Release EXE。450 个字段、598 个处理器、26 个宿主接口。App 完整镜像和焦点队列通过结构校验和单元测试，焦点交互未做全覆盖，正文编辑通知通过当前文档的键回读文本。初次镜像和键读取问题的修复验证见 binding8/init-run.log、binding8/comparison.json、static/jade24c/check-0/results.log。两份静态桌面编辑器仍保留原生子组件和进程内服务。Jade A2R 构建用时 232.81 秒，AC 编包 278.46 秒，宿主构建 144.22 秒，合计 422.68 秒。完整构建与测试版生成源码逐字节相同。见 local-release/results.json、local-release/windows-inventory.json 和 edit-jade/static24-pair/raw.json。

已验证 App 与 Store 的静态编译和多活动根。尚未满足完整 AutoUI 语法独立生成，setup、watch、路由及全部宿主组合仍有限制。Jade 在 Windows 盘符路径上自动草稿保护失败，另存为等同名处理器的行为差异仍需处理。保留未通过的验收项，禁止将本轮数据用作纯 AC 与 A2R 的性能结论。

本地证据位于 D:/autostack/plan-artifacts/desktop-ac-roots。详细条件、局限和对照数据见 [验证报告](D:/autostack/plan-artifacts/desktop-ac-roots/验证报告.md)。

### 2026-12-29 独立桌面构建和同源比较

本地 Windows x64 使用 tools/ac-desktop/independent.py 构建三个未改动的应用。独立前端从 AutoUI AST 生成组件、声明、视图、子组件和辅助函数，无需旧 native.rs。App 和 Store 的事件处理由静态 AC 包提供，后端使用 AC 服务 COFF。点击与应用 API 在当前进程内同步完成。详细构建参数见 tools/ac-desktop/README.md。

- 增量投射跟踪版本，只对变化字段同步并分开消耗导航和焦点请求。当前列表仍有逐项读取成本。支持无服务根、无显式 Init、单次初始化、常驻子组件属性、静态路由参数和回退、原生同步 setup、即时及级联监听器。21 项 UI、4 项语言测试及 8 个实际链接用例通过，桌面工具 53 项全过。
- 桌面 SDK 依赖 auto-native-std。AC 路径在编译及链接时均不依赖 A2R 发射器或 a2r-std。A2R 对照通过兼容层共享相同的 SDK 和链接选项。三份原始应用的声明和根代码在生命周期补充完成后复核一致。新桌面构建不包含调试工作台、动态编译、Vue 或 AV 启动流程。
- 自动化覆盖有边界。单根支持本地模型或一个 Store，未绑定的 Store 调用报错。路由路径参数按同名文本属性或默认值投射，入页前安装，缺参和类型不符时报错。多 Store、Vue refs 以及临时循环子组件的生命周期仍明确拒绝。真实远端服务、实际 pending 调度和全部业务路径未验收。
- 三款应用均完成独立 Release 和 A2R 对照，程序及原始记录见 [本轮报告](D:/autostack/plan-artifacts/desktop-ac-roots/independent/验证报告.md)。Calendar 闰日、导航和增删改，Edit 保存冲突、对话框和分屏，Jade 手动保存、冲突和重开均通过。Jade 在带盘符路径仍报自动草稿 err:path。三应用通过不代表完整语言穷举通过，保持执行中。未修改应用源码、未上传或合入主线。

V-02 补充复核。重新生成三应用的 UI 源码并逐字节核验，以最新版 AC 重新构建的静态清单和全部对象摘要也一致。见 [静态包复核](D:/autostack/plan-artifacts/desktop-ac-roots/independent/final-checks.json) 与 [UI 源码及输入](D:/autostack/plan-artifacts/desktop-ac-roots/independent/source-rechecked.json)。

V-03 实测。两轮 Windows 实窗共 84 次启动和退出。第二轮交替测 6 次，另有预热，AC 与 A2R 的工作集中位数相差不到 1 MiB。三款 AC EXE 依次为 44.49、49.42、57.81 MiB。六步日历操作耗时低 8.5%，Edit 标签切换高 62.6%，Jade 阅读模式切换高 25.0%。编译时间为单轮，两端入口分配器不同，具体条件和原始样本见本轮报告。

另以不含 A2R 的本地 SDK 复建三款程序，构建参数中不引用旧 A2R 缓存。界面代码、原生服务对象、静态清单和 EXE 大小与对照版一致，重新链接后 EXE 哈希不同。三个窗口均通过[启动和退出复检](D:/autostack/plan-artifacts/desktop-ac-roots/independent/audit/isolated/results.json)。

### 2026-12-29 状态同步、体积和原生语法复验

本地工作树 D:/autostack/.wt/desktop-ac-roots，分支 local/desktop-ac-roots。未改动应用、正式安装与主线，无上传。

V-01 与 V-02 按根、调用位置、行标识及挂载代次管理带生命周期的循环子件。验证稳定键重排、隐藏再挂载、旧事件失效与属性监听。父子组件多 Store 按类型及当前模块别名绑定，消息可重名，字段仍须全局唯一。避免回写孩子持有的旧分区快照。独立前端 30 项 Rust 回归、12 个循环程序、9 个多 Store 程序及 4 个拒绝用例均通过。见 [语义规范](../specs/runtime/native-codegen-semantics.md)及[用例记录](D:/autostack/plan-artifacts/desktop-ac-roots/projection/multi/summary.json)。

列表以上次序列化长度估算容量，逐行读取并按字节判断，数据增长会重新申请。对全量清单检查 ABI 后，仅为子件需要的 Store 消息生成适配函数，已校验的对象打包为本地静态库供链接器选择。设置 AC_SURFACE_BIN、AC_BRIDGE_BIN 及 AC_SERDE_JSON_RLIB 后在 tools/ac-desktop 运行 python -B -m unittest discover，58 项通过，其中包含两项 Rust 行读取测试。按构建入参顺序重放三个应用，最终前端输出逐字节一致。Vue refs、HTML5 拖放等仍有明确边界，T-01 保持进行中。

本地基线 7f86dfee6，执行 9d19074c4、6c2eb02c6、c1c973cdd、14992d226。

V-03 对 Calendar、Edit 和 Jade 使用相同的 16、12、58 份应用 Auto 文件及各自同一份 Windows 资源。最终静态包沿用 Cranelift speed，AC 服务沿用 speed_and_size，未改 Cranelift 后端。以独立 SDK 编译 AC，以中性 SDK 复建 A2R，八个共享库摘要一致。两条路径各有三个 x64 GUI Release。

三款 AC 依次为 43.49、49.08、54.29 MiB，较上轮减少 1.00、0.34、3.52 MiB。42 个窗口均启动并正常结束。两批交互按上轮 AC / 新 AC / A2R 记录，Calendar 六步 13.19 / 13.37 / 14.54 ms，Edit 标签切换百次 63.99 / 47.01 / 38.76 ms，Jade 查找开关百次 58.02 / 55.14 / 61.74 ms、阅读切换百次 95.35 / 82.41 / 80.74 ms。独立探针的同步部分依次为 Edit 3.34 → 1.91 ms、Jade 查找 2.41 → 1.57 ms、Jade 阅读 7.09 → 3.57 ms。构建时间受其他进程影响，不作为固定加速比。

[完整报告](D:/autostack/plan-artifacts/desktop-ac-roots/projection/验证报告.md)含原始计时、输入验证和复现命令。Jade 的 AC 和 A2R 版均通过手工保存和重开校验，均在 Windows 盘符路径下复现自动草稿 err:path。通用异步、任意载荷和跨平台尚未验收，保留未完成项。

### 2026-12-29 事件派发、视图借用和记录类型

基线 64348885f，执行 3c127b3f6、4e12e1112、beec2dc78。T-01 继续。只读视图借用当前 Store，保留需要本地写入的组件副本。服务参数从已校验值栈按序借用，每根共享派发、错误与同步路径。补充单记录、字符串列表、扁平记录列表消息，状态按序列化数据读取。按真实参数类型判断字符串消息。跨 Store 重名字段、任意嵌套、通用异步、Vue refs、HTML5 拖放及带自有文本的整记录初始化仍有限制。

按 tools/ac-desktop/README.md 配置环境后运行 python -B -m unittest discover，[64 项工具测试](D:/autostack/plan-artifacts/desktop-ac-roots/render/desktop-suite.log)通过。另有 [32 项前端回归及双根实链](D:/autostack/plan-artifacts/desktop-ac-roots/render/views/checked2/summary.json)，[四套原生记录与列表用例](D:/autostack/plan-artifacts/desktop-ac-roots/render/features/)覆盖双根、错误恢复、Unicode 及列表。

V-03 在两仓库的 local/desktop-ac-roots 分支验证。未改三款应用或 Cranelift 后端，App 和 Store 保持 speed，服务保持 speed_and_size。Calendar、Edit、Jade 的 16、12、58 份 Auto 源文件在 AC、A2R 之间逐文件一致。六个 x64 GUI Release 共 42 次启动。三个 AC 包为 43.40、48.96、53.36 MiB，缩减 0.09、0.12、0.93 MiB，仍大于 A2R。最终前端重放与链接时静态清单、界面及 3389 个对象一致。

主测每组 12 次，按上轮 AC / 新 AC / A2R 计。Calendar 周月导航六步 14.23 / 13.51 / 14.83 ms，Edit 切换百次 49.06 / 50.87 / 45.90 ms，Jade 查找开关百次 62.21 / 49.78 / 65.09 ms，阅读切换百次 88.65 / 76.05 / 85.94 ms。分段计时中 Edit 事件 35.07 → 31.33 ms，Jade 视图 54.77 → 44.42 和 59.21 → 47.25 ms。另用相同处理器亲和性轮换 36 组 Edit 得到 56.82 / 52.35 / 44.51 ms。计时前一次文件对话框未在十次轮询内列出测试文件，已保留日志并重跑该组。暂不认定 Edit 整段稳定加速。

[完整报告及复现命令](D:/autostack/plan-artifacts/desktop-ac-roots/render/验证报告.md) · [交付物摘要](D:/autostack/plan-artifacts/desktop-ac-roots/render/windows-x64/SHA256SUMS.txt)。Jade 手动保存及重开通过，Windows 盘符自动草稿仍报 err:path。仅本机验证，未合并、未上传。

### 2026-12-29 文件服务、同名状态与紧凑宿主

前端基线 719f84339，执行 7d8fffa29、7d96033de、97c1b7b31，配套 auto-lang 9ca5e35c9c。T-01 进行中。嵌套服务调用只读参数借用父帧槽，写入时分离，文件读写与外部修改检查仍同步执行。使用经过校验的静态导入清单裁剪宿主操作。新增可选 --compact-host。多 Store 同名状态按类型投影，错误归属不静默选择。规范改动见 docs/specs/runtime/native-codegen-semantics.md。

V-02 工具目录运行 python -B -m unittest discover，65 项通过。用 views2/sdk.py 准备工具，views2/test.py 分开编译和执行 5 组共 33 项回归。views2/probe.py shared final run 实链两个根、同名字段和跨 Store 读取通过。io/closed_build.py 和 io/closed_pairs.py 复验生成的真实 Edit 服务，11 项测试通过。每百次写入 1017 与 65529 字节内容的累计分配下降 24.0%、20.1%，时间相近。[服务实测](D:/autostack/plan-artifacts/desktop-ac-roots/dispatch/io/api-closed/medians.json)

V-03 在 local/desktop-ac-roots 分支本地验证。Calendar、Edit 和 Jade 的两条构建路径分别核对 16、12、58 份应用 Auto 文件、资源和八份共享库摘要。未修改应用或 Cranelift，应用和 Store 保持 speed，服务保持 speed_and_size。两条宿主路径保持 opt-level=s、8 个代码生成单元。运行 finalbuild.py、a2r/render.py、instrument.py、timed.py、paired.py、gui.py、edit_pairs.py、inventory.py、source_check.py。详细命令和日志见[实测报告](D:/autostack/plan-artifacts/desktop-ac-roots/dispatch/验证报告.md)。构建时存在并发负载，单次耗时只供参考。

主测各取 12 次中位数。上轮 AC、本轮 AC、A2R 依次为 Calendar 周月导航六步 12.98 / 13.07 / 14.48 ms，Edit 标签切换百次 43.70 / 42.85 / 37.65 ms，Jade 查找开关百次 47.90 / 47.00 / 61.98 ms，阅读切换百次 70.18 / 68.98 / 79.22 ms。Edit 另行配对 36 组，46.60 / 46.45 / 40.73 ms，未确认整段稳定提速。正式包共 42 次启动。默认 AC 为 42.71、48.14、53.23 MiB，额外紧凑版为 42.08、47.29、52.15 MiB，分别只做一次额外窗口检查，另做 Calendar 自检。应用主构建后补了未解析字段诊断，重放三款界面逐字节相同。[正式版校验和](D:/autostack/plan-artifacts/desktop-ac-roots/dispatch/windows-x64/SHA256SUMS.txt) · [紧凑版校验和](D:/autostack/plan-artifacts/desktop-ac-roots/dispatch/compact/windows-x64/SHA256SUMS.txt)

嵌套记录缺少 record_entry 时无法在宿主完整读取，通用异步调度和浏览器专属操作仍未覆盖，Jade Windows 自动草稿仍见 err:path。仅本地 Windows x64 验证，未合并、未上传。

### 2026-12-30 嵌套记录、宿主与 Edit 会话验证

本轮位于 D:/autostack/.wt/desktop-ac-roots 下的 local/desktop-ac-roots 分支。

T-01 继续。基线 2a9724d86，33a2fea07、5237bd62a 共享状态投影代码，使用字段表统一解码，1,867 条服务请求结果不变。[体积对照](D:/autostack/plan-artifacts/desktop-ac-roots/session/size/README.md) 3a5e841af 对接语言侧 b6fc02af45，读写 int、bool 和 Str 叶字段，验证状态与参数嵌套记录。[实链回归](D:/autostack/plan-artifacts/desktop-ac-roots/session/records/README.md)

58e9dc074 修复显式 str()、to_str() 对动态 JSON 数字与布尔字段的处理。[原式复验](D:/autostack/plan-artifacts/desktop-ac-roots/session/field-conversion/README.md) b3813ed43 将窗口关闭请求交给根组件，未接收时关闭请求窗口。5f41609d6 支持宿主显式启用 --async-services，对接三个真实服务对象。现有应用仍走同步调用。通用异步 UI 事件、任意嵌套列表和浏览器专属操作仍未覆盖。[队列与实链](D:/autostack/plan-artifacts/desktop-ac-roots/session/async/README.md)

实测编译使用 finalbuild.py 和 matched 目录的本地 A2R 工具，编译期间存在并发负载。双方应用源文件逐一核验 16、12、58 份。Calendar、Jade 输入不变。Edit 在独立工作树修改 app.at 和 editor_store.at。运行工具 69 项回归、两批同源交互探针、42 次实窗、Calendar 自检与三次紧凑版开窗检查。上轮 AC、本轮 AC 和本轮 A2R 的交互中位数依次为 Calendar 周月导航六步 13.60 / 13.56 / 15.01，Edit 标签切换百次 55.99 / 20.48 / 24.15，Jade 查找开关百次 46.04 / 47.84 / 62.72，Jade 阅读切换百次 70.38 / 71.28 / 84.03 ms。Edit 含最后一次 Tick 整段用时 20.99 / 24.51 ms。

Jade 盘符路径在两种实现都触发草稿 err:path，用斜杠根路径打开同一实际文件后均保存成功。手动保存及重开验证通过。[路径对照](D:/autostack/plan-artifacts/desktop-ac-roots/session/latest/jade-paths/results.json) · [命令、构建和完整结果](D:/autostack/plan-artifacts/desktop-ac-roots/session/验证报告.md) · [交付物校验](D:/autostack/plan-artifacts/desktop-ac-roots/session/latest/windows-x64/SHA256SUMS.txt)。仅在本机验证，未合并、未上传。

### 2026-12-30 异步桌面读取与可选类型验证

T-01、V-02 与 AC-02 继续，stage: work，plan_revision: 1。工作树 D:/autostack/.wt/desktop-ac-roots/auto-ui，分支 local/desktop-ac-roots，基线 d3a0d8604，配套 auto-lang 5a9e37a87e。593505439 读取可选值和列表行中的嵌套列表，5189e4245 补静态视图的空值判断、强类型内层文本字段。三份 .at 程序通过 48 次 Component::on 和视图构建。[视图实测](D:/autostack/plan-artifacts/desktop-ac-roots/pulse/rendering/README.md)

fbd1f4bbb 合并状态快照重复实现和单动作子消息。父组件保持独立投递。Rust 内部共享消息类型，不能按子消息 TypeId 区分这些组件。交叉关闭回归及[同输入体积对照](D:/autostack/plan-artifacts/desktop-ac-roots/pulse/size/README.md)通过。

16ecdaf11 给 Calendar 的 RunSearch 和 ExportIcs 两个事件配置单次 GET 挂起与恢复。根状态只在成功时投影。检查票据、修订、URI 和顺序。实际 Iced 订阅可以取回结果并在空闲时停止，两个活动根独立，后续消息使用到达时参数按序分派。[计时和证据](D:/autostack/plan-artifacts/desktop-ac-roots/pulse/latest/case-summary.json) · [限制与用法](../../tools/ac-desktop/ASYNC_SERVICE.md)

只支持无既有定时器、只用 HTTP 的活动根，每个选定事件最多一个独立只读调用。任意 .wait、写入、浏览器专属操作、部分可选成员与列表语法尚未完成。协议与边界已登记至[原生语义](../specs/runtime/native-codegen-semantics.md)。

V-03 与 AC-03 由此次独立发布构建复查。使用 finalbuild.py、matched_regen.py、matched_a2r_build.py 和 verify_emit.py 编译与复核。两端逐一比对 16、12 和 58 份应用输入。Jade 在本轮授权下修复两个应用文件，源码冻结 e49aefe，Edit 输入保持上轮，Calendar 保持 da2bd5ee。78 项桌面回归通过。启动和退出 42 次，交互分两批每项合并 12 次，另做 Edit 36 组对照和三款紧凑版开窗。

标准 AC 与 A2R 对比，Calendar 六步 14.16 / 16.15 ms，Edit 切换百次带一次保存 21.96 / 25.32 ms，Jade 查找百次 53.74 / 70.14 ms。构建时有外部并发负载，耗时只供参考。编译、链接与交互分阶段执行。命令、原始记录与已知限制见[本机报告](D:/autostack/plan-artifacts/desktop-ac-roots/pulse/验证报告.md)及[校验和](D:/autostack/plan-artifacts/desktop-ac-roots/pulse/latest/windows-x64/SHA256SUMS.txt)。未发布、未合入，独立复审、合并门禁及主线回归尚未执行。

### 2026-12-30 · 交给 AACE 的材料

以上实测使用 RACE。后续的[宿主与应用设计](../design/autoui/m3-linux-runtime-and-delivery.md#desktop-parity)和[迁移与优化顺序](../design/autoui/desktop-release-roadmap.md)在本仓独立文档分支 `fix-desktop-aace-roadmap`，提交 `a10c756b45`。按最小反例、Calc 实窗、三应用全量源码的顺序，分别核 AAC 和 AA2R 的实际调用和业务结果。当前仅完成文档交接，AACE 真实应用复验仍待执行。

## 10. 待澄清事项
正式编号待 Spark 分配。
