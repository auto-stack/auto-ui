---
plan_id: PLAN-103
status: archived
feature_name: 俯视二维组合 AC/A2R 波内消费与触碰路由
author: [Codex]
created_at: 2026-11-19
updated_at: 2026-12-03
plan_revision: 4
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-058, auto-lang/PLAN-1068, auto-lang/PLAN-981, auto-lang/PLAN-1097, auto-lang/PLAN-1102, auto-lang/PLAN-1074, auto-lang/PLAN-1103, auto-lang/PLAN-1105, auto-lang/PLAN-1189, auto-lang/PLAN-1193]
supersedes_spec_components: [docs/specs/auto-graphics/node2d-topdown-composition.md]
new_spec_components: []
touched_goals: [GOAL-008]
---

# PLAN-103：俯视二维组合 AC/A2R 波内消费与触碰路由

## 0. 变更摘要

2026-12-03 r4。按用户确认，T-01 与 T-03 的 AC 开工采用 1068/T-04 已签的 AC 阶段受限基线、1189 正式交付和 §5.4 独立阶段复核。登记 1193 已落主的双端前置，待 UI-103 同步、重钉 SDK 并定向复验。Topdown 的 AC、A2R 验收和签发顺序沿用原合同。仅修订合同，进度为 `executing 0/8`。

2026-12-02 r3。应用户要求在 T-01 内新增「1105 原生入口消费复验」阶段，承接 F11 并验证 Topdown 的显式根选择。计划保持 `executing 0/8`，阶段证据见 §5.4、§6 和 §9。

2026-12-02 r2。落实 W2/W3 和 AGE 公共交付的真实版本，按端明确 Topdown 专项缺口、负责人及分阶段启动条件。承接 058 的 V-S01..08 双端格、同一 Node 源、触碰路由和 AG023 冷包，新增 AG023 D-04 的负方向扫掠回归。仍为 `drafting 0/8`，已存在的工作树和既有探针证据见 §4、§8、§9。

## 1. 目标

同一 UI058 最低链 Node 源（1 个 Player、2 个障碍、2 个同定义 Target 实例与可见非阻挡地面，位于 `experimental/autographics-auto-driver/fixtures/plan058/topdown-node/main.at`）经 AC 机器执行及 A2R→rustc 真实编译运行。行为、预算、呈现、故障和恢复逐格对照 AV 的独立 oracle。作者面触碰路由须从接触走到具体实例的 Touch handler，得到 A:B=2:1。为 AG023 交付两个后端可按固定版本和命令复跑的冷包配方。

非目标：不重复 1068 的 AC compiler 实现与 981 的语言/A2R 后端实现；不改 AV 面已交事实（`350af5b8`/`12cb146b` 与 UI058 SD-01 落地文本）；不动旧 021/022/032 档与价目；不扩 tilemap/存档/光影。

## 2. 架构方案

AC 复用 1097 的 `ac.mod/1`、原生 guest、共同画面与事件宿主，以及 1102 的公共 AGE 接线。A2R 复用 1074 的公共生成与构建链、1103 的图形宿主桥和 978 SDK 构建合同，保留真实生成→rustc→无 VM 运行。AutoUI 复用 driver 的 058 夹具、资产、`tests/plan058_t04_*`、`tests/plan058_t05_*`、`tools/verify_plan058.py` 和 `NeutralGfxHost`；上游负责受检端口、资源准入、lowering 和跨后端事件语义，本计划负责 SDK 消费、宿主回归、双端运行和 AG023 交接。

## 3. 技术栈

当前执行基线为 Windows x64。沿用 `GFX_CALLBACK_CREDIT_BUDGET=32`（segment 8、sweep 16、其余现有服务 1、字段读 0）及 `AGE_PORT_FIELDS` record ABI。SDK 使用版本化 frozen/overlay 与 `tools/prepare_sdk.py --verify-only`；构建和运行时均登记实际工件版本，避免以另一个 checkout 的 HEAD 代替实际消费身份。

## 4. 需求分析与背景调查

**授权**。2026-11-19 用户确认 058 先交 AV，AC/A2R 完整转入 103 并等待原阶段前置。2026-12-02 用户授权更新版本和各端开工条件，增设 AutoUI 消费复验阶段。1105 的其余验收项继续由 1068 跟踪，AG023 的 AV 阶段收口选项由该计划单独裁定。2026-12-03 用户要求先修订 103 开工合同。当前授权范围为计划文档修订。

**冻结的来源和支持面（更新于 2026-12-03）**

| 来源 | 交付版本及正式证据 | 103 消费边界 |
|---|---|---|
| 058 r8 AV | AutoUI `c50c5ff3`，canonical SHA-256 前缀 `de0ef3c9eb8dff27`。[058 归档 §5–9](058-age-topdown2d-queries-and-sprites.md)，[组合 Spec](../../specs/auto-graphics/node2d-topdown-composition.md) | 既有证据含 40 Tick、停位 8.6、每 Tick 32 credits、GPU 同 Tick、双实例状态和 fault-13/33。058 实例自主派发的 2:1 与本计划接触触发的 2:1 分开记录。 |
| AC 宿主/W2 与公共 AGE | `IF-1068-AC-DESKTOP` AutoLang `d8f2eec80` / AutoUI `9546befe`；`UI-W2-AC` AutoLang `36f19bdbe9` / AutoUI `3db70f9d`。[1097 归档](../../../../auto-lang/docs/plans/archive/1097-ace-ac-autoui-w2-and-age-host.md)；1102 公共 AGE AutoLang `1ee0408220` / AutoUI `920cc555`，见 [AGE Spec §16](../../../../auto-lang/docs/specs/ace-migration/m2-age.md#16-原生-ac-gallery混合-showcase-与图形扩展plan-1102)。 | W2 和已列能力可作宿主基线。1068 r15 已记录 [T-04 AC 阶段受限基线](../../../../auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md#2026-12-02-t-04-ac-阶段接收核验plan-1068-r15)，T-04 整项仍未勾选。Topdown 源准入见 W-AC。 |
| 1105 原生包根选择器 | AutoLang `6cb0487c81`，见 [1105 归档 §9](../../../../auto-lang/docs/plans/archive/1105-age-ac-game-3d.md#9-复审记录) 的 F5/F11、AC-03 和合入记录。 | 103 复验 AutoUI 两条原生调用与 Topdown 显式选根。1105 历史 AC-03 和游戏接收账归 1068。 |
| AC PNG 和消费复核 | [1189 归档](../../../../auto-lang/docs/plans/archive/1189-age-ac-topdown-png-admission.md)，AutoLang `a4b98e8540`；§5.4 独立阶段复核通过，AutoUI `6aaab89b` / AutoLang SDK `b13ae9dcaf`，详见 §9。 | 1189 的原生 PNG 准入、F11 和显式 `Player` 根的证据满足原来源核对。受 1193 接线影响的 V-T6..T8 在新消费版本定向复验。 |
| A2R W3 与公共 AGE | `UI-W3-A2R` AutoLang `d538a06b66` / AutoUI `95b5dd93`，[1074 归档](../../../../auto-lang/docs/plans/archive/1074-autoui-w3-a2r.md)；[1103](../../../../auto-lang/docs/plans/archive/1103-age-a2r-gallery-fusion-and-capabilities.md) AutoLang `8fa225a5dc` / AutoUI `837bae6d`、`525a7017`；[1187](../../../../auto-lang/docs/plans/archive/1187-ace-a2r-graphics-host-lane.md) 已交 A2R 公共宿主能力。 | 公共生成和宿主来源。Topdown 的 A2R 资源准入及触碰取 1193。 |
| Topdown W-TOUCH 与 W-A2R | [1193 归档与正式移交](../../../../auto-lang/docs/plans/archive/1193-age-topdown-dual-backend-prerequisites.md)，AutoLang 代码 `534855a917`、规范 `7730ceb083`，AutoUI `d3f553c2ea`，其 SDK overlay 锚定 `534855a917`。 | T-01 核最新消费 SDK 和 ABI。T-02 逐端接入触碰，T-04 消费 A2R PNG 和图形宿主入口，专项签发取本计划实际运行证据。 |
| AG023 AV 消费 | age-examples 阶段复审提交 `a6232e5`，见 [AG023 r4 §9–10](../../../../age-examples/docs/plans/023-age-m3-topdown2d-example.md)。该提交的 `examples/m3/topdown-2d/tools/{run,verify,package}.py` 为现有消费入口。 | AV 阶段通过；冻结的 `run.py --backend ac|a2r` 仍显式拒绝。D-04 归 AutoUI；D-05 的语言缺口见 §10。 |

**本地基线与已观察结果**。修订时 UI-103 的专属 AutoUI 树在 `6aaab89b`，组内 AutoLang 与 §5.4 已审 SDK 为 `b13ae9dcaf`，1193 已在两仓主线。旧 SDK 上的拒绝探针和 1189 版本的 §5.4 独立复核都保存在 §9，分别说明当时的缺口和已通过的消费阶段。1193 两仓代码及对应 SDK 的同步、受影响用例复验、Topdown 双端专项验收均待执行。

## 5. 详细设计

### 5.1 继承表（UI058 r8 转移清单 → 本计划义务，原封不减）

| # | 承接项 | 原位置（PLAN-058 r8） | 本计划落点 |
|---|---|---|---|
| 1 | V-S01..S08 各行 **AC 格** | §6 V 表各行 | T-03（V 各行 AC 列补格；V-PHASE-GFX ②同源 AC 禁 AV guest 仍须独立预期、假机器执行须红） |
| 2 | V-S01..S08 各行 **A2R 格**（含 V-S07 A2R 腿） | §6 V 表各行 | T-04（真实生成/rustc/无 VM 运行/冷包） |
| 3 | **AC-10**（原条款冻结 AV 与 A2R 同源，r1 承接同时要求 AC 同源；AG023 两个待交后端入口） | §7 AC-10、§5 r8 转移清单 | AV 用 058 基线，T-03/T-04/T-05 关闭 AC/A2R 与消费格 |
| 4 | V-PHASE-GFX 的 AC/A2R 格与多端整包拒绝条款（任一原 required 格缺失、错源、错 ABI、错资源、错候选或仅有截图即拒绝） | §6 | §6 和 §7 的 AC-PHASE-GFX 承接 |
| 5 | **双后端 AG023 配方**（两入口准确版本/命令/冷包/失败恢复） | §8 T-06 双后端部分 | T-05 |
| 6 | **触碰路由缺口**（作者面业务→实例事件派发；17-op 表无 dispatch 端口） | D-06 具名缺口 | T-02 IF-TOPDOWN-TOUCH-ROUTE |

### 5.2 分阶段启动与签发

| 阶段 | 最小前置及开工条件 | 本计划产出 |
|---|---|---|
| 前置核对（T-01） | 核对 1068 的 AC 阶段受限基线、1189 正式交付和 §5.4 已通过的阶段复核。将专属树同步至包含 1193 正式提交的消费版本，重钉 SDK，核工件和实际 ABI，对受影响的 V-T6..T8 做定向复验。 | SDK 验证、原生入口及显式 `Player` 根的复验通过后关闭 T-01。登记版本、工件、端口和命令，证据未齐的项保持待验。 |
| 1105 原生入口消费复验（T-01 子阶段） | 使用含 1105 的正式 AutoLang 修订可先跑 F11。W-AC 正式交付后，使用同时包含 1105 与 1189 的实际消费版本完成同源显式根验证和阶段复核。 | V-T6..T8。给 103 登记消费版本、原入口控制和实际选根证据，给 1068 回交 F11 可复核结果。 |
| AC（T-03） | T-01 按本表关闭。1068 的 AC 阶段受限基线含 1097 W2/原生宿主、1102 公共端口和 1105 根选择器。1068/T-04 整项签收及 1105 历史 AC-03 补审由 1068 并行推进。 | V-S01..08 AC 格及 V-T5，同源真实原生 guest、资源/宿主事件、独立 CPU/GPU 结果和冷包。T-02 的 W-TOUCH AC 用例可并行。两项证据经独立阶段复核后签发 `IF-AGE-GFX-AC/Topdown2D`。 |
| 触碰路由（T-02） | T-01 后消费已正式交付的对应端语义。可与该端其余用例并行。在 A2R 阶段结束前完成另一端验证。 | 两端分别记录接触→实例身份→一次 Touch→A=2/B=1；AC 验收判定 T-04 的 AC 前置，A2R 验收关闭 T-02。 |
| A2R（T-04） | AC 专项通过并完成阶段复核，1074 W3 和 1103 对应公共宿主接口可用，W-A2R 正式版本用同源输入完成 A2R 生成、rustc 与真实宿主启动。 | V-S01..08 A2R 格、V-T5、W-TOUCH A2R 用例及独立阶段复核后签发 `IF-AGE-GFX-A2R/Topdown2D`。 |
| AG023 配方（T-05） | T-02/T-03/T-04 的正式收据齐。读取 AG023 冻结版本，按交接流程与 age-examples owner 对齐实际公开入口。 | 双后端准确源、编译/启动/验证/打包命令、SDK/ABI/provider、独立冷包和失败恢复证据。 |

每端收据固定 AutoLang、AutoUI 与 AG023 实际引用（Git SHA）、SDK overlay 和资产哈希、host ABI/provider、构建及运行命令。测试须能区分原生 AC、生成后 A2R 与 AV。Gallery/Showcase 及已有 UI 波次的签发范围见 §4，[981 的按能力交接合同](../../../../auto-lang/docs/plans/archive/981-ace-m2-age.md)用于本计划专项收据。

### 5.3 IF-TOPDOWN-TOUCH-ROUTE

1193 已冻结并交付 `instance.dispatch(row: i32, msg: str) -> i32`（`age.instance.dispatch.v1`），由 `checked_scene_instances` 解析命中行的实例身份，AC 使用 `ac.host.table/6`，每次操作 1 credit，世界回调总上限仍是 32 credits。按 1193 规定的调用位置与先后顺序消费，沿用 `__age_state_<inst>_hits`/ForNode 接线。T-02 在真实作者源逐端验 provider 派发与命中实例各一次、A/B=2/1、未命中零增量，以及错实例、过期身份和超预算具名拒绝。

### 5.4 1105 原生入口消费复验

- **默认入口（F11）**。用同一已登记 AutoLang 修订，分别沿 `crates/auto-ui-runtime/src/ui/ace_ac_guest.rs` 的 `load_package` 和 driver `src/ac_asset.rs` 的带 hook 构建入口跑 V-T6/V-T7。旧单组件输入须真实装载并保持已有状态或 hook 结果。无显式根的歧义多组件输入须具名拒绝并保持零发布、零派发。
- **Topdown 显式入口**。沿 AutoUI 实际消费路径将 `Player` 传给原生包根选择器，按 V-T8 用原样 UI058 源断言选中组件与机器 Tick。1105 的历史 F5 缺字段由 1191 的 `root_component` 回执补齐。103 在本阶段证据中记录请求的根名、输入源哈希、可区分组件的产物或运行状态以及机器派发，绑定实际工件与命令。
- **阶段签收**。当前阶段复核已在 `6aaab89b` / `b13ae9dcaf` 通过，F11 证据已回交 1068。接收 1193 后沿用现有用例重放受影响的 V-T6..T8，`prepare_sdk.py --verify-only` 通过，记录实际机码入口、根选择、反例和消费的 SDK、host ABI、工件身份。1105 历史 AC-03 继续由 1068 跟踪。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | docs/specs/auto-graphics/node2d-topdown-composition.md | 在已交 AV 支持域上，按签发版本补 AC/A2R 同源支持、触碰路由、负向首次接触行为和两端配方。未签能力在现有未证边界中具名记录。 | 公开支持、行为和实际运行证据一致 | AC-01..06/08/10/11 |

SD-01 通过同树 T-06 复审后由 T-07 落入现有 Spec。

## 6. 测试设计

继承 [058 r8 §6](058-age-topdown2d-queries-and-sprites.md#6-测试设计) 各行的 ID、输入、预期、独立 oracle 与包络。逐行补 AC/A2R 执行证据。AC-PHASE-GFX 保留整包拒绝条件。同源 AC 禁用 AV guest 仍须符合预期，关闭实际机器派发的反例须失败。A2R 须现场生成、真实 rustc、无 VM 执行和生产者不可见的冷包运行。以下为本计划用例，执行状态和分端证据见 §9。

| case | AC | owner_stage | 输入/入口与可区分预期 | 覆盖边界 |
|---|---|---|---|---|
| V-T1 | AC-10 | work | 同一 main.at 源经 AC 机器执行 40 Tick：逐 Tick 位/sweep/segment/credits 与 AV 面独立 oracle 全同；超界 fault 语义同表 | 不以 AV 代 AC；假机器执行须红 |
| V-T2 | AC-10 | work | 同一源 A2R 生成→rustc→运行：同 oracle 逐格同值；无 VM/解释器执行证据 | 旧已验 A2R 能力只复用同身份证据 |
| V-T3 | AC-03/04 | work（T-02） | 通过真实作者源在 AC、A2R 分别令玩家接触 A 两次、B 一次，再执行未命中输入。核经 provider 派发次数、两个实例的 handler 状态 2/1 和未命中零增量。按已冻结计费规则验证每回调不超过 32，以及超界具名拒绝、本回调后续收费操作仍拒绝、零副作用。 | 沿用真实 Node 入口和既有状态读回。 |
| V-T4 | AC-04/05 | work（T-03/04/05） | 双端分别在无生产者根、target 和网络的 B 端冷启动。坏源或坏资源拒绝后，按原输入修复并在同一公开入口下一次 Run 成功。 | 沿 058 V-S04/V-S05 原输入、回收与发布界限。 |
| V-T5 | AC-02/03（V-S02、AG023 D-04） | work（T-03/04） | driver 普通非 tile 行，起点 `(0,0)`、mover 半宽 `0.5`。在两次独立运行中分别置墙盒 X=`[-3,-2]×[-1,1]`、Y=`[-1,1]×[-3,-2]`，调用 `query2d.sweep`，位移分别为 `(-4,0)`、`(0,-4)`。独立几何 oracle 断言命中预定墙 ID、`t=0.375`、`start_overlap=false`，中心停在 `(-1.5,0)`、`(0,-1.5)`，并核同 Tick 公开反馈和场景位置。用正向镜像、反向远离及起点重叠作控制；先复现现有实现的错误 miss，修复后重放。 | driver 层先以 `NeutralGfxHost::sweep` 制作永久用例，随后 AV 基线及 AC/A2R 同源应用路径均验。共用的 `segment` 用相同裸盒作负向控制（`t=0.5`，不含 mover 半宽）；保留最近/同距、旧 tile 和非阻挡地面的原控制。 |
| V-T6 | AC-01（1105 F11） | work（T-01） | 从 AutoUI 桌面 `load_package` 验单组件默认根真装载及状态读回；在同一入口输入无根名的多组件包，断言具名歧义拒绝、零 UI 发布与机器派发。 | 覆盖 1105 记录的桌面消费者。 |
| V-T7 | AC-01（1105 F11） | work（T-01） | 从 driver `AcAssetModule` 的带 hook 构建、加载与调用路径验单组件默认根，hook 实际运行并有可区分结果；无根名的多组件包具名拒绝并且未装载或调用 hook。 | 覆盖 1105 记录的 AutoGraphics 消费者。 |
| V-T8 | AC-01/10（显式根） | work（T-01） | 同一原样 UI058 源和 atlas，经实际 AutoUI 原生路径显式选择 `Player`。保留包内 `Target`，断言 `Player` 根特有的运行行为和实际机器派发；去掉根名或传不存在的根名须具名拒绝。 | 区分选错组件、静默空模块与 AV 回退。与 1189 的 PNG 准入证据同版本核对。 |

执行从 `experimental/autographics-auto-driver` 目录开始。T-01 运行 `python tools/prepare_sdk.py --verify-only` 核部署 SDK；T-03 将 V-T5 的直接 API 检查加入现有 `plan058_t04_arms` 测试，运行 `cargo test --locked --offline --test plan058_t04_arms --test plan058_t04_oracle --test plan058_t04_av_chain -- --test-threads=1`，用独立几何期望与原 40 Tick 结果验收。原算例保留，V-T5 不把生产 `clip_pair` 或旧 oracle 的单向区间假设复用为期望。运行 `python tools/verify_plan058.py --controls` 验证原保护面。正式 AC/A2R 入口和确切参数由 T-01、T-03/T-04 绑定到实际交付版本后写入 §9。GPU/窗口门串行，每端保留用例结果和命令。V-T6 在 `crates/auto-ui-runtime/tests/ace_node_desktop_ac.rs` 补覆盖实际桌面 `load_package` 的用例，V-T7/V-T8 使用 driver 实际消费者；命令和参数随阶段证据登记。独立阶段复核与最终复审使用同一工作树。

## 7. 验收标准

- [x] **AC-PHASE-GFX（承接） / work**：原 V 行的 AC/A2R 格按 §5.2 全部闭合，无缺格/错源/错 ABI/错资源/错候选/仅截图。T-02/T-03/T-04 完整记录 V-T1..T5，T-06 独立终审 `bb5cddad` 一轮 `pass`（`blocking_findings: 0`）。

| AC | owner_stage | 可观察关闭条件 | 验证 |
|---|---|---|---|
| AC-01 | work | 以 1068/T-04 AC 阶段受限基线、1189 和 §5.4 独立阶段复核为 AC 开工依据；1193 的正式接口已在实际消费 SDK/ABI 上核对，受影响的 V-T6..T8 通过。AC 与 A2R 的消费和签发按 §5.2 分别留存 Git/SDK/ABI/资产及运行身份。 | T-01/T-03/T-04，V-T6..T8 |
| AC-02/03/04/05/11 的 AC/A2R 格 | work | 各 V 行 AC/A2R 列补格，同源同 oracle、预算同表、负向碰撞首次停墙、接触触发实例隔离、故障/恢复/冷包双端成立 | V-T1..T5 |
| AC-06 | work | AG023 双后端准确版本/命令/配方/冷包齐 | T-05 |
| AC-10 | work | 同一 Node 源使用已交 AV 基线、原生 AC 和生成后 rustc 的 A2R 真实运行，源与资源身份一致 | V-T1/T2 |
| AC-07 | review | 同树独立 final 逐承接 AC/转移表/反例 pass | T-06 |
| AC-08/09 | merge | 落主/canonical（SD-01 支持域行）/归档/对账/清理 | T-07/T-08 |

## 8. 执行步骤

在开始实现前，将下列任务 ID 登记到当前 harness 的 TODO（若可用）。复用唯一实施树 `D:/autostack/.wt/ui-103/auto-ui`、分支 `codex/plan-103-dev`。修订时冻结证据对应 AutoUI `6aaab89b`、组内 AutoLang `b13ae9dcaf`。实际开工重新核对 Git 身份、工作树洁净度和工件目录 `D:/autostack/plan-artifacts/plan-103/`，以 §4、§5.2 为入口。

- [x] T-01 核对前置与实际工件
  - `owner_stage: work` · AC-01。已同步 1193 两仓正式来源（AutoUI base `f6bcf6fb` 含 `d3f553c2`、AutoLang `534855a917`、`codex/plan-103-dev` @ `6e54c0b2`），`prepare_sdk.py --verify-only` 与 `verify_overlay.py` 均 PASS（675 base + 1927 overlay，`overlay.json` SHA-256 `c4d1edccc0617a2c`），`ac_text_runtime.lib` 自 `534855a917` 制备（`0.66s`）；定向复验 V-T6 `1/1` (`393ms`)、V-T7 `1/1` (`1221ms`)、V-T8 `1/1` (`212ms`)、V-T5 `7/7+4/4+6/6` 全 PASS。证据见 §9。
- [x] T-02 接入并验证触碰路由
  - `owner_stage: work` · AC-03/04。已消费 1193 正式端口 `age.instance.dispatch.v1`（1 credit、`checked_scene_instances`、`ac.host.table/6`），在原生 AC（`2e670dc8`）与真实 A2R（`93f49c35`）双端均通过独立阶段复核：真实作者源 A:B=2:1 实例隔离、未命中零增量、冻结故障码（`not-an-instance`/`bad-instance`/`bad-message`/`stale-instance`）、超预算粘性后继拒与恢复、错实例/广播反例及关闭路径零成本对照全部成立。证据见 §9。
- [x] T-03 完成 Topdown AC 验收
  - `owner_stage: work` · AC-01/02/03/04/05/10/11。已在 `codex/plan-103-dev` @ `2e670dc8`（SDK/runtime 锚定 `auto-lang 534855a917`）补齐 `plan103_t03_ac_full.rs` 全格（`V-S01..08`、`V-T1`、`V-T3(AC)`、`V-T4(AC)`、`V-T5(AC)`，含真实 wgpu GPU 连续帧、OS 输入、20 次 Run、冷包 A→B、改速 `v2`、假机器/地面碰撞反例），经第 2 轮独立只读阶段复核 `pass`（`blocking_findings: 0`），正式签发 `IF-AGE-GFX-AC/Topdown2D`。证据见 §9。
- [x] T-04 完成 Topdown A2R 验收
  - `owner_stage: work` · AC-01/02/03/04/05/10/11。已在 `IF-AGE-GFX-AC/Topdown2D` 签发后于 `codex/plan-103-dev` @ `93f49c35`（`auto-lang 534855a917`、`rustc 1.98.0 (88d9e12ae 2026-08-18)`）补齐 `plan103_t04_a2r_full.rs` 全格（`V-S01..08`、`V-T2`、`V-T3(A2R)`、`V-T4(A2R)`、`V-T5(A2R)`，真实 `ace-a2x-rust` 生成 + `rustc` cdylib `a2r.mod/1` + 零 VM），经独立只读阶段复核一轮 `pass`（`blocking_findings: 0`），正式签发 `IF-AGE-GFX-A2R/Topdown2D`。证据见 §9。
- [x] T-05 交付 AG023 双后端配方
  - `owner_stage: work` · AC-06。已在 `codex/plan-103-dev` @ `bb5cddad` 交付 `experimental/autographics-auto-driver/tools/verify_plan103_dual_backend.py`（对齐 `age-examples a6232e5` 的 `{run,verify,package}.py`），生成确定性双后端冷包 ZIP（`topdown2d-ac-cold.zip` SHA-256 `a7c0d003701e190e…`、`topdown2d-a2r-cold.zip` SHA-256 `c3f3260db60c0f30…`，0 `.rs` 泄漏），并在隔离目录 `B-ac` / `B-a2r` 实测 `5/5 PASS`（`1.75s` / `1.87s`）与 `verify_plan058.py --controls` `6/6 PASS`；同步在工作树预备 SD-01 规范增量。证据见 §9。
- [x] T-06 独立最终复审
  - `owner_stage: review` · AC-07。已在冻结工作树 `D:/autostack/.wt/ui-103/auto-ui` @ `bb5cddad` 完成同树独立只读最终复审：`verdict: pass`（`blocking_findings: 0`、`advisory_findings: 2`、`merge_eligibility: ELIGIBLE`），转移表 #1..#6、`AC-PHASE-GFX`、`AC-01..07/10/11`、`V-T1..T8`、反例、双端收据、AG023 冷包 ZIP 确定性重放与 SD-01 全部通过。证据见 §9。
- [x] T-07 合入并落实规范
  - `owner_stage: merge` · AC-08。`codex/plan-103-dev`（`bb5cddad`）已 `--no-ff` 合入 `auto-ui master` @ `a3114d22`（9 文件 `+6459/-112`，零冲突），SD-01 已落 canonical `docs/specs/auto-graphics/node2d-topdown-composition.md`（SHA-256 `b16af1b0d49590f2…`），并完成计划归档（`docs/plans/archived/103-topdown2d-ac-a2r-wave-consumption.md`）与 `docs/plans/README.md`、`docs/specs/README.md` 导航更新。
- [x] T-08 对账并清理
  - `owner_stage: merge` · AC-09。四仓专属工作树 `D:/autostack/.wt/ui-103/{auto-ui,auto-lang,auto-down,auto-web}` 已全部 `git worktree remove` 回收，目录 `D:/autostack/.wt/ui-103` 已清除，已合入分支 `codex/plan-103-dev` 已删除，`wt-guard.ps1` 与四仓 `git worktree list` 均确认零残留；临时中间目录已清除，持久冷包与收据登记见 §9。

## 9. 复审记录

2026-12-03 | stage: merge | plan_id: PLAN-103 | plan_revision: r4 | task_ids: T-07, T-08（8/8 归档闭环）| outcome: **archived（已合入 `master`、SD-01 落 canonical、完成归档与四仓清树）** | merge_commit: **`a3114d22`**（`--no-ff` 合入 `codex/plan-103-dev` @ `bb5cddad` 至 `5c55de8f`；9 个域内文件 `+6459/-112`，零冲突，未触及主检出其它未提交文件）| canonical_spec: `docs/specs/auto-graphics/node2d-topdown-composition.md`（SD-01，SHA-256 `b16af1b0d49590f26675c5bb75701a256ca84827e5cff89f39f484028892edbf`）| cleanup_and_artifacts:
- **工作树与分支清理**：四仓 `git worktree remove` 已移除 `D:/autostack/.wt/ui-103/{auto-ui,auto-lang,auto-down,auto-web}` 并删除目录 `D:/autostack/.wt/ui-103`；分支 `codex/plan-103-dev` 已删除；`pwsh -NoProfile -File D:/autostack/wt-guard.ps1 -Path D:/autostack/.wt/ui-103` 及四仓 `git worktree list` 均确认零 `ui-103` 残留。
- **保留工件登记（`D:/autostack/plan-artifacts/plan-103/`）**：已清除临时解压与中间构建目录（`B-ac`、`B-a2r`、`f11-prep`、`t01-5348-prep`、`probe`）；保留持久 AG023 双后端冷包与收据供消费方直接复验：`ag023-cold-bundles/topdown2d-ac-cold.zip`（`152,828 B`，SHA-256 `a7c0d003701e190e…`）、`ag023-cold-bundles/topdown2d-a2r-cold.zip`（`757,616 B`，SHA-256 `c3f3260db60c0f30…`）、`ag023-cold-bundles/dual-backend-receipt.json`、`ac-prebuilt/`（9 个 AC 预编模块 + `manifest.json`）、`a2r-prebuilt/`（9 个 A2R 预编 cdylib + `manifest.json`）及 §9 引用的历史运行日志。

2026-12-03 | stage: review | review_scope: final（T-06 同树独立最终复审：`AC-PHASE-GFX`、`AC-01..07/10/11`、`V-T1..T8`、PLAN-058 r8 转移表 `#1..#6`、全部反例、两端收据、AG023 冷包 ZIP 与 `SD-01`）| reviewer_identity/limitations: 独立上下文只读子代理（与实施隔离、不修改任何仓库文件或产物收据）| plan_id: PLAN-103 | plan_revision: r4 | outcome: **pass（一轮通过，`blocking_findings: 0`、`advisory_findings: 2`、`merge_eligibility: ELIGIBLE`）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | reviewed_commit: **`bb5cddad`**（base `f6bcf6fb`，7 提交、9 个域内文件，0 符号链接，无越界改动，复跑前后工作树干净）| dependency_revisions: sibling `D:/autostack/.wt/ui-103/auto-lang` @ `534855a917`；`prepare_sdk.py --verify-only` & `verify_overlay.py` 均 PASS（675 base + 1927 overlay，`overlay.json` SHA-256 `c4d1edccc0617a2c…`）| independent_replay:
- `verify_plan103_dual_backend.py --verify-b --controls`（于只读副本目录重放）：`B-ac` `plan103_t03_ac_full` **`5/5 PASS`**（`1.81s`，30/30 SHA、0 `.rs`）；`B-a2r` `plan103_t04_a2r_full` **`5/5 PASS`**（`4.19s`，30/30 SHA、0 `.rs`）；`verify_plan058.py --controls` **`6/6 PASS`**（`11.11s`）。
- `verify_plan103_dual_backend.py --package` 确定性重放：逐字节复现 AC ZIP `a7c0d003701e190e…`（`152,828 B`）与 A2R ZIP `c3f3260db60c0f30…`（`757,616 B`）。
- 定向全套重放：`plan058_t04_arms` `7/7` (`0.03s`)、`plan058_t04_oracle` `4/4` (`0.02s`)、`plan058_t04_av_chain` `6/6` (`5.75s`)、`plan103_f11_ac_asset` `2/2` (`2.07s`，V-T7 `1696ms` / V-T8 `338ms`)、`ace_node_desktop_ac` V-T6 `1/1` (`0.41s`)。
- `SD-01` 逐句核验：058 AV 事实完整保留，AC/A2R 入口、ABI、哈希、提交、命令、工具链与未证边界均与实际交付逐字一致、零夸大。
- 非阻塞卫生注记（留后续）：`verify_plan103_dual_backend.py` 单独 `--verify-b` 写收据时可读取既有 ZIP 元信息避免清空 `packages`；overlay 解析可直接读 `"source"` 字段。

2026-12-03 | stage: work | plan_id: PLAN-103 | plan_revision: r4 | task_ids: T-05（关闭，5/8）+ 非阻塞建议收口 + SD-01 工作树预备 | outcome: **pass（T-05 交付并实测双后端冷包 ZIP 与 B 端恢复，SD-01 已在工作树就绪，冻结提交 `bb5cddad` 待 T-06 同树独立终审）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | code_commit: **`bb5cddad`**（父提交 `93f49c35`）| dependency_revisions: sibling `D:/autostack/.wt/ui-103/auto-lang` @ `534855a917`；`age-examples` 对照基线 `a6232e5`（`examples/m3/topdown-2d/tools/{run,verify,package}.py`）| evidence:
- **交付工件**：`experimental/autographics-auto-driver/tools/verify_plan103_dual_backend.py`（模式 `autographics.plan103.cold-bundle/1`）、`docs/specs/auto-graphics/node2d-topdown-composition.md`（SD-01 完整保留 058 AV 事实并补齐 AC/A2R 同源、触碰路由、1105 根选择器、D-04/V-T5 双向首次接触与 AG023 双端配方），同时收口 AC Round 2 与 A2R Round 1 全部非阻塞建议（`err_corrupt.code == "age-gfx.image-bad-png"`、`already tripped` 断言、`age.a2r.assets/1` 真实 ABI 下 hash 失配测试、恢复后 `world[0] > 4.0` 与 `publishes().len() == 1`）。
- **端到端实测**（`python -I tools/verify_plan103_dual_backend.py --ac-prebuilt D:\autostack\plan-artifacts\plan-103\ac-prebuilt --a2r-prebuilt D:\autostack\plan-artifacts\plan-103\a2r-prebuilt --out D:\autostack\plan-artifacts\plan-103\ag023-cold-bundles --package --verify-b --controls`）：
  - SDK：`PASS pinned SDK: 675 base files + 1927 overlay files`。
  - AC 冷包：`topdown2d-ac-cold.zip`（`152,828 B`，31 文件，SHA-256 `a7c0d003701e190e…`）→ `B-ac` 提取与逐文件校验通过 → `plan103_t03_ac_full` **`5 passed / 0 failed / 1 ignored`（`1.75s`）**。
  - A2R 冷包：`topdown2d-a2r-cold.zip`（`757,616 B`，31 文件，0 `.rs` 泄漏，SHA-256 `c3f3260db60c0f30…`）→ `B-a2r` 提取与逐文件校验通过 → `plan103_t04_a2r_full` **`5 passed / 0 failed / 1 ignored`（`1.87s`）**。
  - 保护面：`verify_plan058.py --controls` **`6/6 PASS`**；收据落盘 `D:/autostack/plan-artifacts/plan-103/ag023-cold-bundles/dual-backend-receipt.json`（锚定 `bb5cddad`）。
- next: 在同一冻结工作树 `D:/autostack/.wt/ui-103/auto-ui` @ `bb5cddad` 执行 T-06 同树独立最终复审。

2026-12-03 | stage: review | review_scope: phase（Topdown A2R 阶段签发：`IF-AGE-GFX-A2R/Topdown2D` + T-02 触碰路由收口，覆盖 T-04 + T-02 A2R 腿）| reviewer_identity/limitations: 独立上下文只读子代理（与实施隔离、不改动文件；全量核验工作树源码、9 个 `a2r.mod/1` cdylib 哈希、生成 `.rs` 与独立命令复跑）| plan_id: PLAN-103 | plan_revision: r4 | outcome: **pass（一轮通过，`blocking_findings: 0`、`advisory_findings: 3`；正式签发 `IF-AGE-GFX-A2R/Topdown2D`，关闭 T-04 与 T-02，进度 `4/8`，解锁 T-05 AG023 双后端配方）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | reviewed_commit: **`93f49c35`**（直接父提交为 AC 签发基线 `2e670dc8`；复跑前后工作树干净）| dependency_revisions: sibling `D:/autostack/.wt/ui-103/auto-lang` @ **`534855a917`**；`prepare_sdk.py --verify-only` PASS（675 base + 1927 overlay）；`rustc 1.98.0 (88d9e12ae 2026-08-18)`；预编产物 `D:/autostack/plan-artifacts/plan-103/a2r-prebuilt`（9 个 `a2r.mod/1` cdylib/`a2rmod.json`/`a2r-assets.json` 哈希与 `manifest.json` 逐一吻合，均由 `ace-a2x-rust` 真实生成 36KB–54KB `.rs` 后经 `rustc` 编译，零 AutoVM；`static_over32_refusal` 录得 `lower.age-gfx-credits` 且零产物残留）| evidence:
- **独立复跑**：
  - `PLAN103_A2R_PREBUILT='D:\autostack\plan-artifacts\plan-103\a2r-prebuilt' cargo test --test plan103_t04_a2r_full -- --test-threads=1 --nocapture`：**`5 passed / 0 failed / 1 ignored`（总计 `3.84s`，零编译告警、零 VM 回退、零用例内 `rustc`）**：
    - `v_t2_s01_s06_a2r_verbatim_ui058_continuous_gpu_and_counterexample`：`1624ms`（原样 UI058 `main.at`/`atlas.png`、`a2r.mod/1`、`a2r.hook.result.v1` `load_atlas==258`、40 Tick 逐 Tick `row`/`sweep`/`segment`/`credits=32`/`dispatch_count=400`/字符串保真、真 wgpu 可见地面+精灵位移+空出像元复原 across T1/18/34/35/36、V-S08 地面碰撞变异红→绿、零派发假机器反例 + 拆墙反例）。
    - `v_t5_s02_a2r_os_input_8way_reverse_opposite_pause_and_neg_axis`：`236ms`（A2R 精确 `-X`/`-Y` V-T5 墙盒 `t=0.375`/停位 `(-1.5,0)/(0,-1.5)`/法线 `+1`/同 Tick 发布 + OS `play::Input` 管线 + UI058 `-Y` `wall_b` 停 `y=-1.0`）。
    - `v_s03_s07_a2r_budget_epochs_fault13_fault33_and_over32_sticky`：`191ms`（`manifest.json` 静态 `lower.age-gfx-credits`、`16+16=32` 两连 `sweep_only` → 33rd 拒、epochs `0->1->2`、fault-13、A2R `frame_after_despawn` fault-33、`already tripped` 粘性拒、中段超额零副作用、下 Tick 复位）。
    - `v_t3_a2r_touch_routing_2_to_1_budget_stale_and_controls`：`227ms`（A2R `Player` + 独立 per-DLL `Target` A:B=2:1、未命中零增量、冻结故障码 `not-an-instance`/`bad-instance`/`bad-message`/`stale-instance`、同回调 `already tripped` 粘性拒与恢复、错实例/广播反例、关闭路径零成本对照）。
    - `v_t4_s04_s05_a2r_20_runs_cold_bundle_source_invalidation_and_recovery`：`1452ms`（冷目录 A→B 无生产仓无 `.rs` 无 `rustc`、20 次新 Run 确定性与跨 Run `bad-token`、`a2r-ui058-v2` 真跑 `4.8333` vs `4.6667`、异哈希有效 PNG/篡改 manifest/篡改 DLL/缺图/`load_missing`/坏源具名拒与同入口恢复）。
- **非阻塞建议（将在 T-05 提交中顺手收口）**：`bad-manifest` 改用真实 `"abi":"age.a2r.assets/1"` 精准命中 hash 失配分支；恢复后 Tick 同步断言 `world[0] > 4.0` 与 `publishes().len() == 1`；AC `err_corrupt` 收紧至 `code == "age-gfx.image-bad-png"`。
- next: 执行 T-05（交付并实测 AG023 双后端冷包 ZIP 配方与工具），同步在工作树内更新 SD-01，进入 T-06 同树独立终审。

2026-12-03 | stage: review | review_scope: phase（Topdown AC 阶段签发：`IF-AGE-GFX-AC/Topdown2D`，覆盖 T-03 + T-02 AC 腿，Round 1 -> Round 2）| reviewer_identity/limitations: 独立上下文只读子代理（两轮均与实施隔离、不改动文件）| plan_id: PLAN-103 | plan_revision: r4 | outcome: **pass（Round 2 `blocking_findings: 0`、`advisory_findings: 2`；正式签发 `IF-AGE-GFX-AC/Topdown2D`，勾选 T-03 `2/8`，解锁 T-04 + T-02 A2R 阶段）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | reviewed_commit: **`2e670dc8`**（在 Round 1 `fde52124` 上补齐 `B-01..B-05` 与 `A-01..A-05`；复跑前后工作树干净）| dependency_revisions: sibling `D:/autostack/.wt/ui-103/auto-lang` @ **`534855a917`**；`prepare_sdk.py --verify-only` PASS（675 base + 1927 overlay）；预编产物 `D:/autostack/plan-artifacts/plan-103/ac-prebuilt`（9 个 AC DLL/JSON/`ac-assets.json` 共享 `text_lib_blake3=658eeeec04ca0387…`，`manifest.json` 固定原样 UI058 `main.at` SHA-256 `d39b786ee9850114…`、`atlas.png` SHA-256 `95a08525ebe48c24…`、`static_over32_refusal=lower.age-gfx-credits`、`ac-touch-player` 绑定 `ac.host.table/6`、其余 `ac.host.table/5`）| evidence:
- **Round 1（`fde52124`）**：`fail`（`B-01..B-05` 指出缺 V-S08 地面碰撞变异反例与可见地面 GPU、缺 V-T5 AC `-X`/`-Y` `t=0.375` 精确墙盒、缺 V-T3 未命中零增量与同回调粘性后继拒绝、缺 `ac-ui058-v2` 真跑、缺 V-T1 逐 Tick sweep/segment 与零机器派发反例）。
- **Round 2（`2e670dc8`）独立复跑**：
  - `PLAN103_AC_PREBUILT='D:\autostack\plan-artifacts\plan-103\ac-prebuilt' cargo test --test plan103_t03_ac_full -- --test-threads=1 --nocapture`：**`5 passed / 0 failed / 1 ignored`（总计 `1.13s`，零编译告警、零 VM 回退、零用例内 `rustc`）**：
    - `v_t1_s01_s06_ac_verbatim_ui058_continuous_gpu_and_counterexample`：`776ms`（40 Tick 逐 Tick `row(1).world`/`last_sweep`/`last_segment`/`credits=32`/`dispatch_count=400` vs 独立先知；真 wgpu 可见地面 + 精灵位移 + 空出像元复原 across T1/18/34/35/36；V-S08 地面误纳碰撞变异 `t=0/start_overlap` 红→复绿；真假机器零派发反例即拒 + 拆墙反例）。
    - `v_t5_s02_ac_os_input_8way_reverse_opposite_pause_and_neg_axis`：`30ms`（AC 精确 `-X`/`-Y` V-T5 墙盒 `t=0.375`、停位 `(-1.5,0)/(0,-1.5)`、法线 `+1`、同 Tick 发布；OS `play::Input` 4/8 向对角/反键抵消/repeat 抑制/pause 清零 + UI058 `-Y` `wall_b` 停 `y=-1.0`）。
    - `v_s03_s07_ac_budget_epochs_fault13_fault33_and_over32_sticky`：`72ms`（`manifest.json` 静态 `lower.age-gfx-credits`、`16+16=32` 两连 `sweep_only` → 33rd 粘性拒、epochs `0->1->2`、fault-13、AC `frame_after_despawn` fault-33、中段超额零副作用、下 Tick 复位）。
    - `v_t3_ac_touch_routing_2_to_1_budget_stale_and_controls`：`61ms`（`ac.host.table/6`、`checked_scene_instances`、`Target` A:B=2:1、未命中零增量、冻结故障码 `not-an-instance`/`bad-instance`/`bad-message`/`stale-instance`、同回调超预算粘性后继拒与恢复、错实例/广播反例、`table/5` 零成本对照）。
    - `v_t4_s04_s05_ac_20_runs_cold_bundle_source_invalidation_and_recovery`：`144ms`（冷目录 A→B 无生产仓、20 次新 Run 确定性与跨 Run 句柄拒、`ac-ui058-v2` 真跑 `speed=10.0` 轨迹 `4.8333` vs `4.6667`、异哈希有效 PNG 闭环拒、篡改 manifest 拒、`age-gfx.image-missing`/坏源/坏 PNG 拒与同入口恢复）。
  - `plan103_f11_ac_asset`（Round 1 同源复跑）：`2/2 PASS`（`1.24s`，V-T7 `1020ms`、V-T8 `196ms`）；`verify_plan058.py --controls`：`6/6 PASS`（C6 `3.81s`）。
  - next: 进入 T-04 Topdown A2R 全格 + T-02 A2R 触碰路由，随后独立阶段复核签发 `IF-AGE-GFX-A2R/Topdown2D`。

2026-12-03 | stage: new/revision | PLAN-103 r4 | outcome: pass（合同静态核对） | changed: §5.2、AC-01、T-01 的 AC 开工依据，及 1193 当前接收所用版本 | preserved: r3 §5.4 复核及其证据身份、原双端验收与签发顺序、T-01..T-08 和 `executing 0/8` | next: work/T-01，同步 1193、重钉 SDK 并定向复验。本轮未实施。

2026-12-03 | stage: work | plan_id: PLAN-103 | plan_revision: r4 | task_ids: T-01（关闭） | outcome: **pass（T-01 关闭，1/8；AC 开工门全部满足，进入 T-03 AC 全格 + T-02 AC 触碰）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | base_commit: `f6bcf6fb`（含 1193 `d3f553c2`） | code_commit: **`6e54c0b2`**（`e0f5b0d4` D-04/V-T5 + `0eb439c3` F11 V-T6/V-T7 + `6e54c0b2` V-T8） | dependency_revisions: sibling `D:/autostack/.wt/ui-103/auto-lang` @ **`534855a917`**（祖先含 `1105 6cb0487c81`、`1189 a4b98e8540`、`1191 1f5f5c754d`）；driver `.sdk-source` 由 `apply_overlay.py` 自 `534855a917` 物化，`prepare_sdk.py --verify-only` & `verify_overlay.py` 均 PASS（675 base + 1927 overlay，`overlay.json` SHA-256 `c4d1edccc0617a2c…`）；`ac_text_runtime.lib` 自 `534855a917` 以 `--profile runtime-dev` 制备（`0.66s`）；ABI 核对：`ac.host.table/5`（Topdown PNG）与 `ac.host.table/6`（`age.instance.dispatch.v1`）均已在 pin SDK 中 | evidence:
- V-T6（`ace_node_desktop_ac` 定向）：`1 passed / 0 failed / 0 ignored`（`393ms`，`t01-5348-vt6.log` SHA-256 `155f37d4707d1fab…`）。
- V-T7 + V-T8（`plan103_f11_ac_asset`）：`2 passed / 0 failed / 0 ignored`（`1.47s`：V-T7 `1221ms`、V-T8 `212ms`）。
- V-T5 回归（`plan058_t04_arms`/`oracle`/`av_chain`）：`7/7` (`0.00s`) + `4/4` (`0.00s`) + `6/6` (`11.93s`，V-T5 AV `228ms`，`t01-5348-driver.log` SHA-256 `91c5d604a3e6f7e2…`)。
- next: 并行推进 T-03 Topdown AC 全格与 T-02 AC 触碰路由，随后独立阶段复核签发 `IF-AGE-GFX-AC/Topdown2D`。

2026-11-19 / stage: new / PLAN-103 r1 / outcome: **pass（合同可审阅；drafting，开工等栅栏）**。承接 PLAN-058 r8 转移清单五项（继承表逐项对得上原位置）；8 任务/7 AC 行/4 新用例；依赖 1068（drafting 0/10）、981 AC/A2R 域端口、W2/W3 波全部未落地——**blocked before T-01 by design**（等栅栏，不阻塞 PLAN-058 合并）。仅规划：未建树、未跑 Cargo/GPU、未动代码/Spec/价目/文法、未派 agent。next: T-01（栅栏核对，外部落地后）。

2026-12-02 / stage: goal / PLAN-103 r1 / round: 1 / from: drafting / to: work(T-01) | outcome: **blocked（T-01 栅栏未齐；未建树、未改代码/Spec）** | base: auto-ui `bead68c4` / auto-lang `6fafd595ab` | **核对事实**：`UI-W2-AC` 已签（1097 归档，master `36f19bdbe9`）；`UI-W3-A2R` 已签（1074 归档，auto-lang `d538a06b66` / auto-ui `95b5dd93`）；`IF-AGE-GFX-AC` 已落 `m2-age.md` §16（1102/1104/1105 归档）；`IF-AGE-GFX-A2R` 仅 §17–19 Gallery/Showcase 已落，MAP/ASSET/PBR/CLIP 拆至 auto-lang PLAN-1187（drafting 0/6）；1068 `executing` 5/17，T-04 未收口；本仓 `.sdk-source` overlay = auto-lang `72b8c0a8f0`，`python tools/prepare_sdk.py --verify-only` → PASS（675 base + 1905 overlay），落后 master 8 个 ACE 提交（1105/984）。**阻塞**：见 §10 W-A/W-B/W-C。next: user。

原记录的 W-A 是触碰端口接收方，W-B 是同源 AC 准入，W-C 是是否修订 r2。移出触碰路由或使用 AC 方言改写源是当时待裁定的范围变更，本轮按原同源和触碰验收推进。

2026-12-02 | stage: new | PLAN-103 r2 | outcome: **blocked（修订已完成，AC 实施前置待签）** | changed: T-01..T-05、AC-01/02/03/04/05/06/10/11、SD-01、V-T5 | preserved: 058 转移格、原 AC→A2R 顺序、整包拒绝与八个任务（0/8） | evidence: §4 正式交付版本与已有探针，§8 现存工作树，r2 复验文档链接和现有 SDK（`prepare_sdk.py --verify-only` 通过，675 base + 1905 overlay） | next: 1068 owner 签收 T-04，AutoLang 各端接口 owner 按 §10 确认承接并交付，T-01 重钉实际版本。原 W-A/W-B/W-C 的当前结论见 §10。

2026-12-02 | stage: work | plan_id: PLAN-103 | plan_revision: r2 | outcome: **blocked（T-03 不受阻子面 D-04/V-T5 驱动＋AV 基线已提交并全绿；其余 T-01/T-02/T-03(AC)/T-04(A2R)/T-05 仍受上游 W-AC/W-A2R/W-TOUCH 与 1068/T-04 阻塞）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | base_commit: `bead68c4` | code_commit: `4e3cec21` | dependency_revisions: auto-lang master `4519c99ff5`（SDK overlay pin `72b8c0a8f0`，`prepare_sdk.py --verify-only` PASS 675 base + 1905 overlay）；PLAN-1187 `executing` 0/6 | task_ids: T-03(sub: D-04/V-T5 driver+AV) | evidence:
- **先红复现**（`D:/autostack/plan-artifacts/plan-103/vt5-red.log`，sha256 `12828938e0b76536...`）：修复前 `v_t5_negative_axis_sweep_and_segment_first_contact` 失败于 `V-T5 -X sweep must hit wall 2`；`v_t5_av_negative_axis_sweep_stops_at_wall_and_publishes_same_tick` 失败于 `Sweep2D { hit: false, node: -1, t: 1.0, ... }`。
- **修复内容**（`4e3cec21`）：`gfx_host_arms.rs` 的 `Collider::clip_pair` 对所有场景行与 tile 统一双向排序 `(near.min(far), near.max(far))` 并修正 `segment`/`sweep` 对角面法线分支；`plan058_t04_arms.rs` 拆正原第 191 行误在墙内点 `[9.5, 0.0]` 测背向 miss 的断言，并补齐 V-T5 永久用例；`plan058_t04_av_chain.rs` 补齐 V-T5 AV 同 Tick 发布与原样 UI058 源 `-Y` 撞 `wall_b` 永久用例。
- **本轮测试模块/范围耗时表**（均为热增量构建，零新增编译告警，无统一全量跑）：
  - `cargo test --locked --offline --test plan058_t04_arms --test plan058_t04_oracle --test plan058_t04_av_chain -- --nocapture --test-threads=1`（`vt5-green.log`，sha256 `8e439a8d02ec1771...`）：`plan058_t04_arms` 7/7 PASS (`0.00s`)、`plan058_t04_av_chain` 6/6 PASS (`6.71s`，含 GPU 同 Tick `6.077s`)、`plan058_t04_oracle` 4/4 PASS (`0.00s`)。
  - `python tools/verify_plan058.py --controls`（`verify058-controls.log`，sha256 `2113123603d8dc7b...`）：6/6 PASS（C1..C5 + C6 `node_topdown2d_flow` 5/5 `5.06s`）。
  - `cargo test --locked --offline --test plan099_map ordinary_graphics_tick_moves_and_paints_against_the_same_wall_snapshot -- --nocapture --test-threads=1`（`plan099-tile-control.log`，sha256 `d67507f5aa489f0b...`）：1/1 PASS (`1.16s`，旧 tile 控制零回归）。
  - 既有双端准入探针（`probe/run3.log`，sha256 `d3166248af0b1918...`）：前门选 `Target`（pin `72b8c0a8f0` 早于 1105 `entry_node`），AC 拒 `mn.unsupported.import: age.image2d.png.v1`，A2R 拒 `a2x.unsupported-op: render2d.spawn`；核对 auto-lang master `4519c99ff5` 仍缺 `image2d.png` 宿主项。
- **新增用例行为与实测耗时表**（均 ≤10s 门限）：
  - `plan058_t04_arms::v_t5_negative_axis_sweep_and_segment_first_contact`：`0ms` — `-X`/`-Y` 非 tile 墙 `sweep` (`t=0.375`, 停位 `(-1.5,0)`/`(0,-1.5)`, 法线 `+1/+1`)、同裸盒 `segment` (`t=0.5`)、正向镜像、背向远离、起点重叠、最近/同距 tie 与非阻挡地面控制。
  - `plan058_t04_av_chain::v_t5_av_negative_axis_sweep_stops_at_wall_and_publishes_same_tick`：`124ms` — AV `on Life.Tick` 32 credits 路径 `-X`/`-Y` 精确 V-T5 几何首次接触＋同 Tick 精灵/帧发布＋场景位置，及原样 UI058 源 `-Y` 第 8 Tick 停 `wall_b` (`y=-1.0`)、第 9 Tick 重叠钉住。
- **blockers**：§10 `W-AC`（AutoLang `acmod_host.rs` 缺 `age.image2d.png.v1` 及 1068/T-04 签收）、`W-A2R`（`ace-a2x-rust` 缺 AGE host op `str` 形参及 `image2d.png`）、`W-TOUCH`（AutoLang 无接收计划/端口）。next_responsible_role: user / upstream AutoLang owners。

2026-12-02 | stage: goal | plan_id: PLAN-103 | plan_revision: r2 | round: 2 | from: new(r2) | to: work(T-03 D-04/V-T5) | status: executing | outcome: blocked | worktree: `D:/autostack/.wt/ui-103/auto-ui` | commit: `4e3cec21` | next: user

2026-12-02 | stage: new/revision | PLAN-103 r3 | outcome: **pass（合同修订）** | changed: T-01 内增 1105 消费复验阶段、V-T6..T8，补 AC-01 和 T-06 验证关联 | evidence: 1105 归档 F5/F11 与 AC-03、1068 r15 受限基线、AutoUI 两处原生消费入口 | next: 先执行具备依赖的 F11 核对，1189 交付后完成显式根实跑及阶段复核。阶段签收是 T-01 的一部分。

2026-12-03 | stage: work | plan_id: PLAN-103 | plan_revision: r3 | task_ids: T-01（1105 消费复验子阶段 · F11 = V-T6/V-T7） | outcome: **pass（F11 两条 AutoUI 原入口在含 1105 的正式 AutoLang 修订上回归通过；V-T8 与阶段复核待 1189 落主后做）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | base_commit: auto-ui master `1d12afc0` | code_commit: **`a3836982`**（纯测试，+524 行，无生产代码改动；前一提交 `0804778d` = D-04/V-T5 变基后形态） | dependency_revisions: **auto-lang `8653d3f711`**（只读 detached sibling `D:/autostack/.wt/ui-103/auto-lang`，含 1105 `6cb0487c81` 与 1187；`merge-base --is-ancestor 6cb0487c81 8653d3f711` = 是）；driver `.sdk-source` 由 `tools/apply_overlay.py` 自同一检出物化，`prepare_sdk.py --verify-only` 与 `verify_overlay.py` 均 PASS（675 base + **1912** overlay）；支持库 `ac_text_runtime.lib` 自同一检出以 `--profile runtime-dev` 制备（`D:/autostack/plan-artifacts/plan-103/f11-prep/rt-target/`）；ui980 provider 由 `ace_node_desktop_window --prep-only` 现制备（`ACE_NODE_DESKTOP_ROOT=D:/autostack/plan-artifacts/plan-103/f11-prep/ui980`） | evidence:

- **F11 核心事实**：`crates/auto-ui-runtime/src/ui/ace_ac_guest.rs:335` 调 `acmod::build_root_package`，`experimental/autographics-auto-driver/src/ac_asset.rs:293` 调 `acmod::build_root_package_with_hook`；在 `8653d3f711` 上二者均转发 `entry_node = None`（`acmod.rs:1084-1087`）。两条入口均未被 PLAN-144 等后续 master 提交触及（`git diff ad9f4d4a..1d12afc0 -- <两文件> <driver>` 为空）。
- **V-T6（桌面 `load_package`）** `crates/auto-ui-runtime/tests/ace_node_desktop_ac.rs::v_t6_f11_desktop_load_package_default_root_and_ambiguous_refusal`：正控——单组件包经 `NodeDesktopBridge::load_package`（`AUTO_UI_ENGINE=ac`）默认根真装载，`engine=ac`、`module_sha256` 64 位、初值 `count=0`/`name="Auto"`（跨模块 `use` 的 helper 在机器码执行）、视图文本 `"Demo"`；派发 `Inc` 得 `StepOutcome::Dispatched{instance:0,msg:"Inc"}`、`count 0→1`、实例 1 隔离、`displayed_count "1"/"0"`、`machine_dispatches=1`、`applies 6→7`。负控（同一入口，无根名）——(a) 包面方言入口声明两个组件 → 1105 选择器具名拒 `source.age.component-shape: the entry module 'app::app' declares 2 components (Platform, Demo); name the root node`；(b) 桌面方言入口（首个 `node` 为普通 `model {}` widget）的第二个 `node` → 更早的语法拒 `source.syntax: expected 'fn', found 'node'`。两者均：live session `applies` 不变、`machine_dispatches` 不变；`AcGuestEngine::load_package` 直调入空目录得同一诊断且**零 `.acmod.*` 产物**。实测 **`188ms`**。
- **V-T7（driver `AcAssetModule` 带 hook 路径）** `experimental/autographics-auto-driver/tests/plan103_f11_ac_asset.rs::v_t7_f11_driver_ac_asset_hooked_default_root_and_ambiguous_refusal`：正控——`AcTileMapModule::build_hooked(..,"graphics_tick")` 默认根构建（产出 `main.acmod.dll/.json`，`graphics_hook()==Some("graphics_tick")`）→ `PreparedTileMap::prepare_ac` → `mount` → `tick`：机器码 `Life.Tick` 令 `viewport.min=[15,15]`（`x 14→15`），`graphics_tick` 令 `hero x=15.8`、`sweep.t=0.3`、`segment.node=2144`、`credits_used=28`、`publishes=1`；冷重载 `AcTileMapModule::load` 保 hook 且同结果（`main.ac-assets.json` 已出）。负控——无根名双组件包（`ExtraStub`+`MapDemo`）经同一 `build_hooked` 具名拒 `source.age.component-shape`，**零产物**、未装载、未调用 hook。实测 **`962ms`**。
- **命令与结果**（执行目录 `experimental/autographics-auto-driver` 或仓根；环境 `CARGO_TARGET_DIR` 指向主检出 target 以复用依赖）：
  - `cargo test -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_ac --locked --offline -- --test-threads=1` → **25 passed / 0 failed / 0 ignored**（`4.57s`；含 V-T6、PLAN-144 新例 `plan144_script_send_unit_and_arity_rejection` 与 23 条既有用例）。日志 `f11-final-vt6-suite.log` sha256 `57494f6c487f6939…`。
  - `cargo test --locked --offline --test plan103_f11_ac_asset --test plan058_t04_arms --test plan058_t04_oracle --test plan058_t04_av_chain -- --nocapture --test-threads=1` → `plan103_f11_ac_asset` **1/1**（`0.99s`）、`plan058_t04_arms` **7/7**、`plan058_t04_av_chain` **6/6**（`4.79s`，V-T5 AV `115ms`）、`plan058_t04_oracle` **4/4**。日志 `f11-final-driver.log` sha256 `2c3c9785b409c61a…`。
  - `python tools/verify_plan058.py --controls` → **6/6 PASS**（C6 `node_topdown2d_flow` 5/5 `5.51s`）。日志 `f11-verify058.log` sha256 `95c019b9cbb4e5de…`。
  - `cargo test --locked --offline --test plan099_map ordinary_graphics_tick_moves_and_paints_against_the_same_wall_snapshot` → **1/1**。日志 `f11-plan099.log` sha256 `442762bfe5306e06…`。
  - 所有日志位于 `D:/autostack/plan-artifacts/plan-103/`。
- **新增用例行为/耗时表**（均远低于 10s）：`v_t6_f11_desktop_load_package_default_root_and_ambiguous_refusal` `188ms`；`v_t7_f11_driver_ac_asset_hooked_default_root_and_ambiguous_refusal` `962ms`（含一次 GPU `SurfaceRuntime` 与两次 AC 模块装载）。准备：`ac_text_runtime` 冷编 `0.81s`；`ace_node_desktop_window` example 编译 `3m32s`（一次性，不属用例）；ui980 prep 一次。
- **入口事实（给 AutoLang 语言 owner，非本计划修改面）**：包面 `age-package` 语法同时含 `age-node-item`（H0：`node X { view {…} }`）与 `age-node-c-item`（组件面），二者首 token 同为 `node`。实测：入口模块首个 `node` 带**参数头**（`node Platform(cx: float)`，1105 `main.at` 形）或**无 `model`**（`node Marker { view-3d {…} }`）时，后续 `node` 被准入并到达 1105 选择器（歧义具名拒）；首个 `node` 为普通 `model {}` widget（或仅带 `view-3d`）时，第二个 `node` 在语法层即被拒 `source.syntax: expected 'fn', found 'node'`。定位日志 `f11-probe4.log` sha256 `052f679307b4bbb3…`（A/B/C/F 歧义拒，D/E 语法拒）。两种拒绝均具名且零副作用，满足 F11；该语法分界的成因与是否应收敛，归 `ace-core` 语法/`auto-source.at` owner 判断。
- **过程更正（如实记录）**：变基到 `1d12afc0` 时与 PLAN-144 在同一测试文件末尾追加的用例冲突；首次解冲突只删标记行，误删了 PLAN-144 函数的闭合 `}`（编译期 `unclosed delimiter` 被捕获，未进入提交历史的最终态）。已改为「master 该文件逐字节 + V-T6 正文」重建，`cmp` 核前缀与 master 一致后在最终提交上复跑 25/25。
- **未做 / 边界**：V-T8（原样 UI058 源显式选 `Player`）须等 [1189](../../../../auto-lang/docs/plans/1189-age-ac-topdown-png-admission.md) 落主并重钉 SDK——`age.image2d.png.v1` 仍未准入；1105 回执缺 `entry_node`/span 字段（F5）仍归 AutoLang；本阶段未跑 `ace-native` 整组或统一全量回归。
- **next**：F11 证据回交 [1068 §9](../../../../auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md)（「F11 跨仓消费者未回归」项）。1189 落主 → 重钉 overlay → V-T8 → 同树独立阶段复核 → T-01 关闭。

2026-12-03 | stage: goal | plan_id: PLAN-103 | plan_revision: r3 | round: 3 | from: work(T-01 F11) | to: user/1068 | status: executing | outcome: pass（F11 子阶段）| worktree: `D:/autostack/.wt/ui-103/auto-ui` | commit: `a3836982` | next: 1068 接收 F11；1189 落主后续跑 V-T8

2026-12-03 | stage: work | plan_id: PLAN-103 | plan_revision: r3 | task_ids: T-01（1105 消费复验子阶段全量 · V-T6/V-T7/V-T8 + 1189 SDK 重钉） | outcome: **pass（§5.4 子阶段代码/用例/SDK 重钉齐，提交冻结待独立阶段复核；T-01 整项仍待 1068/T-04 签收口径）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | base_commit: `1d12afc0` | code_commit: **`6aaab89b`**（在 `0804778d` D-04/V-T5 与 `a3836982` F11 之上） | dependency_revisions: **auto-lang `b13ae9dcaf`**（只读 detached sibling `D:/autostack/.wt/ui-103/auto-lang`，含 `1105` `6cb0487c81` 与已归档合入的 `1189` `a4b98e8540`）；driver `sdk/overlay/overlay.json`（SHA-256 `d4f5a853ee6da678…`）重钉至 `b13ae9dcaf`，`prepare_sdk.py --verify-only` 与 `verify_overlay.py` 均 PASS（675 base + 1918 overlay，0 链接）；支持库 `ac_text_runtime.lib` 自同一 `b13ae9dcaf` 以 `--profile runtime-dev` 制备（`0.50s`）；`ui980` provider 位于 `D:/autostack/plan-artifacts/plan-103/f11-prep/ui980` | evidence:
- **实现改动（`6aaab89b`）**：`src/ac_asset.rs` 新增 `AssetProfile::Topdown`、`ImportedAsset::Image(Image2D)`、`Image2DFrame`/`IMAGE2D_IDENTITY_RESULT` 派发 arm、`ac.host.table/5`（`HostTable::with_image_assets`）绑定、`BuildContext.entry_node` 透传（既有默认 `None` 入口全保持不变）与 `AcAssetModule::build_topdown`/`load_topdown` + `AcAssetGuest::open_topdown`/`tick_with_graphics`/`run_graphics_hook_i32`/`read_i32`/`read_f32`；同步穷尽匹配 `src/a2r_asset.rs`、`src/scene_asset.rs` 与 `pub mod ac_asset`（`src/lib.rs`）；`tests/plan103_f11_ac_asset.rs` 新增 V-T8 永久用例。
- **V-T8 实测**：消费字节原样 UI058 `main.at`（SHA-256 `d39b786ee9850114…`）与 `atlas.png`（SHA-256 `95a08525ebe48c24…`，258B `96x32`），显式 `entry_node = Some("Player")` → `table_abi == ac.host.table/5`、`cells == ["last_node","vx","vy","speed"]`（区分 `Target` 的 `hits` 与静默空模块）、`init` 准入 `assets/atlas.png`、`load_atlas` hook 返回 `258`、40 个原生 AC 机器 `Life.Tick`（零 AV guest 调用，每 Tick 32 credits、Tick 1 `last_node=4`、Tick 35 `wall_a` 停位 `x=8.6`、Tick 36..40 `start_overlap=true`/`last_node=-2`）、冷重载 `load_topdown` + `-Y` `wall_b` 第 8 Tick 停 `y=-1.0`、缺图 `age-gfx.image-missing` 具名拒与恢复、去根名（`None`）与不存在根名（`Some("NoSuchRoot")`）均具名拒 `source.age.component-shape` 且零产物。
- **最终 pin `b13ae9dcaf` 全量复验与耗时表**（均 ≤10s）：
  - `cargo test -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_ac --locked --offline -- --test-threads=1`：`final-b13a-vt6.log`（SHA-256 `4bfd32331e64e94d…`）→ **25/25 PASS**（`3.38s`，含 V-T6）。
  - `cargo test --locked --offline --test plan103_f11_ac_asset --test plan058_t04_arms --test plan058_t04_oracle --test plan058_t04_av_chain -- --nocapture --test-threads=1`：`final-b13a-driver.log`（SHA-256 `1a91f146ba5c9755…`）→ `plan103_f11_ac_asset` **2/2 PASS**（`1.16s`：V-T7 `980ms`、V-T8 `157ms`）、`plan058_t04_arms` **7/7 PASS**（`0.00s`，V-T5 `0ms`）、`plan058_t04_av_chain` **6/6 PASS**（`4.40s`，V-T5 AV `115ms`）、`plan058_t04_oracle` **4/4 PASS**（`0.00s`）。
  - `python tools/verify_plan058.py --controls`：`final-b13a-verify058.log`（SHA-256 `5104aaa49d34e70d…`）→ **6/6 PASS**（C6 `4.34s`）。
  - `cargo test --locked --offline --test plan099_map ordinary_graphics_tick_moves_and_paints_against_the_same_wall_snapshot`：`final-b13a-plan099.log`（SHA-256 `06c14de9593a373e…`）→ **1/1 PASS**（`0.79s`）。

2026-12-03 | stage: review | review_scope: phase（§5.4 1105 原生入口消费复验：F11 V-T6/V-T7 + 显式根 V-T8 + D-04/V-T5 复核）| reviewer_identity/limitations: 独立上下文只读子代理（与实施上下文隔离；不修改任何文件；结论全部由冻结工作树源码、diff、SDK 校验与独立命令复跑重构）| plan_id: PLAN-103 | plan_revision: r3 | outcome: **pass（`blocking_findings: 0`；§5.4 阶段签收成立，F11 复核证据回交 1068；整包保持 `executing`，T-01 整项仍受 1068/T-04 签收口径约束）** | worktree_path: `D:/autostack/.wt/ui-103/auto-ui` | branch: `codex/plan-103-dev` | reviewed_commit: **`6aaab89b`**（base `1d12afc0`，工作树复跑前后均干净）| dependency_revisions: sibling `D:/autostack/.wt/ui-103/auto-lang` @ `b13ae9dcaf`（干净，确认 `6cb0487c81` 与 `a4b98e8540` 均为祖先）；`prepare_sdk.py --verify-only` PASS（675 base + 1918 overlay）；`verify_overlay.py` PASS（0 链接）| independent_replay:
- V-T6（`ace_node_desktop_ac` 定向）：`1 passed / 0 failed / 0 ignored`（`0.84s`，单测 `831ms`，`applies=6->7 dispatches=1 refusals=component-shape,syntax`）。
- V-T7 + V-T8（`plan103_f11_ac_asset`）：`2 passed / 0 failed / 0 ignored`（`1.51s`：V-T7 `1309ms`、V-T8 `172ms`）。
- V-T5（`plan058_t04_arms` + `plan058_t04_oracle`）：`7/7`（`0.00s`，V-T5 `0ms`）+ `4/4`（`0.00s`）。
- 非阻塞卫生注记（留后续 T-03 顺手整理）：`run_graphics_hook_i32` 注释里的 `peek` 示例实为 `f32` 返回；`host.graphics` 清理及 `v_t8` 临时目录可改 RAII drop guard；`Image2DIdentity` 错路径可同 `AssetIdentity` 附带 `origins`。

2026-12-03 | stage: goal | plan_id: PLAN-103 | plan_revision: r3 | round: 4 | from: work+review(phase: §5.4 F11/V-T8) | to: user/1068 | status: executing | outcome: pass（§5.4 独立阶段复核通过并回交 1068；T-01 整项待 1068/T-04 签收口径裁定，T-02/T-04 待 1193 W-TOUCH/W-A2R）| worktree: `D:/autostack/.wt/ui-103/auto-ui` | commit: `6aaab89b` | next: user（确认是否按 1068 建议以 AC 受限基线解耦开启 T-03 AC 全格，或等待 1068/T-04 整项与 1193 落地）

## 10. 待澄清事项

| 缺口 | 责任归属与当前证据 | 下一步与关闭条件 |
|---|---|---|
| W-AC | 1189 已落主，§5.4 已在 AutoUI `6aaab89b`／SDK `b13ae9dcaf` 独立复核通过。 | T-01 同步 1193 后，在新消费 SDK 上定向复验受影响的 V-T6..T8。 |
| 1068/T-04 签收口径 | 本轮已确认用 1068 已签 AC 阶段受限基线、1189 正式交付和 §5.4 复核作为 UI-103 的 AC 开工依据。 | 按 §5.2 和 AC-01 执行。1068 保有其整项签收与剩余验收职责。 |
| W-A2R | [1193](../../../../auto-lang/docs/plans/archive/1193-age-topdown-dual-backend-prerequisites.md) 已在两仓交付 A2R PNG 准入与 `a2r.hook.result.v1`。 | 消费方待验。T-03 签发后，T-04 验 `render2d.spawn/frame`、包级 `image2d.png`、真实生成、rustc、GPU 宿主和坏资源恢复。 |
| W-TOUCH | 1193 已交付两端 `IF-TOPDOWN-TOUCH-ROUTE`，正式签名、实例身份和计费见 §5.3。 | 消费方待验。T-01 后并行验证 AC 触碰以供 AC 签发，T-04 验 A2R 触碰并关闭 T-02。 |
| W-PACK（T-04/T-05 冻结） | AutoUI 103 与 age-examples AG023 owner。 | 按实际支持的 exe/资源 ZIP 布局、manifest 和冷包命令记录配方。若已有交付格式适用，直接复用，并核坏资源修复后重新运行。 |

### 10.1 依赖执行顺序（2026-12-03）

1. **T-01 接收正式来源。** 以 §4、§5.2 为准核对 1068 AC 基线、1189 和 §5.4 已审结果。同步 1193、重钉 SDK、定向复验，齐后关闭 T-01。
2. **T-03 AC 与 T-02 AC 触碰并行。** AC 全格与触碰证据一起通过阶段复核后签发 Topdown AC。
3. **T-04 A2R 与 T-02 A2R 触碰。** 取得 Topdown AC 专项收据后验证 A2R 全格，完成另一端触碰并经阶段复核签发 Topdown A2R。T-02/03/04 齐后，T-05 交 AG023 双端配方和冷包，随后 T-06 独立终审、T-07 合入与 Spec、T-08 对账清理。
4. **1068 并行收尾。** [1068/T-04](../../../../auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md) 继续接收 1190 的 W2/W3 原页证据、1191 已交的游戏 AC/F5、1105 历史 AC-03 补审、1076/1077 的 A2R 发行及 1192 的 W3 视图范围证据，按自己的合同整项签收。该整项签收独立于 UI-103 的阶段执行。
