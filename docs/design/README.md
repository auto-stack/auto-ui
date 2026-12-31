# auto-ui设计索引

## AC 与 A2R 桌面应用移交 AACE（2026-12-30 提案）

[Spark 接续与 020–024 验收](autoui/desktop-release-roadmap.md#spark-handoff) · [实现边界与宿主契约](autoui/m3-linux-runtime-and-delivery.md#desktop-parity) · [后续优化与验收路线](autoui/desktop-release-roadmap.md) · [语言仓双轨路线](https://github.com/auto-stack/auto-lang/blob/fix-aace-hello/docs/design/strategy/v06-m9-m13-delivery-roadmap.md#desktop-parity)

## M6 B6 · Spark（2026-12-26 草案）

[三类宿主的会话、许可与交付边界](autoui/m3-linux-runtime-and-delivery.md#m6-ui) · [UI-294～296 排期](../plans/README.md#m6-ui)

## M5 第三批 · Spark（2026-12-25）

[LSP 组件事件诊断设计和迁移](autoui/m3-linux-runtime-and-delivery.md#m5-lsp) · [UI-292 与实施顺序](../plans/README.md#m5-ui)

## AGE 3D 资产与数字人（2026-12-17）

[统一资产与 Human 2.0 设计](autographics/age-human-2-design.md) · [里程碑、验收和下一步](autographics/age-human-2-roadmap.md) · [八人多视角拟合实测](../research/age-human-m1-multiview.md) · [修订 02 灰模](../research/age-human-m1-revision.md) · [M1 首轮](../research/age-human-m1-results.md) · [现有资产工具](../../crates/autographics-prototype/examples/asset3d/README.md)

最新专项为[面部 V15.11 三维与视觉平衡](../research/age-human-m1-face-v15-11.md)。包含牙弓与牙冠校准、三维二阶差、同动作跨人验证、真实视靶和[AGE 两版逐帧复评](../../artifacts/age-human-m1/face-v15-11-lab/index.html)。

上一轮为[面部 V15.10 多视角真人表情与实机还原](../research/age-human-m1-face-v15-10.md)。包括同步说话、闭唇、笑中眨眼、上视回落、三机位照片留出、接触检查及 V15.9 对照。

[面部 V15.2 眼周、皮肤与换光验证](../research/age-human-m1-face-v15-2.md)。包含 F1、M1 四灯原生实机、[角膜材质契约](../specs/auto-graphics/age-asset-cornea-v2.md)、六机位同人回归和眼周分项诊断。

[面部 V15.1 真人静态重建](../research/age-human-m1-face-v15-1.md)。用两位已知人物的扫描、训练照片和六个复评机位，区分形体、肤色和静态视线的影响。深度拟合改善，面颊和鼻部的明暗结构仍待改进。

[面部 V14 分区面形、眼动和独立头模验证](../research/age-human-m1-face-v14.md)。F1、M1 在相同 AGE 镜头和灯光下分离形体、眼睑、材质和发型。按来源分列 HUTUBS 独立组、两组 AST 回归及 HSRD 标定机位，另有实测左眼轨迹转译和发缘微移检查。

[数字人系统设计](autographics/age-human-2-design.md)另收录[面部 V10 新身份、表情与运行时分级](../research/age-human-m1-face-v10.md)。覆盖 26 人的 104 份标准化面部网格、两轮留出验证、七组实机角色、六机位彩色回归及双档压缩资产。

[面部 V9 同人拟合、眼唇拓扑与资产分级](../research/age-human-m1-face-v9.md)。含两份同人标定照片和面扫、六机位实测、保形对照与五组合成角色复评。

[面部 V8 整脸拓扑、独立眨眼与实拍标定](../research/age-human-m1-face-v8.md)。包含两名成人和三种鼻型的整脸、表情与 V7 对比，以及两组同次采集的照片和扫描验证。

[面部 V7 稠密迁移、眼周表情与口腔接触](../research/age-human-m1-face-v7.md)。包含五组原图与 V6 对照、三向换光、分区退步约束和独立面扫结果。

[面部 V6 鼻唇和面颊联动](../research/age-human-m1-face-v6.md)。含配对供体、异拓扑面扫留出、原图与 V5 的 100 帧实机复评、鼻部单项退步和复现方法。

[鼻部 V5 高维形变、剖面与独立身份验证](../research/age-human-m1-nose-v5.md)。含五组与 V4 的 AGE 对照、四位独立受试者的区域留出及局限。[鼻部 V4 实拍重建、分区拟合与近景光照](../research/age-human-m1-nose-v4.md)对两套真实拍摄按相机留出，五组原合成图另做逐镜复评，记录标定异常和退步项。[鼻部 V3 多供体基底、精细模型和换灯对照](../research/age-human-m1-nose-v3.md)包含 11 个供体、三套新鼻型、原两人复评、退步项和独立包复现。[V2 曲面、曲率与实扫迁移](../research/age-human-m1-nose-v2.md)与[V1 的原始六视角实测](../research/age-human-m1-nose.md)保留历史基线。

**每个可独立验收的小里程碑结束时，由执行者在当次工作中同步文档。** 适用范围包括 AGE 3D 资产和数字人。重要决定被推翻、实测失败导致改道或会话需要交接时也及时记录。

1. 从会话精选影响后续工作的结论。长期取舍、原因与兼容边界写入主题设计。把提议、已确认决定和已验证行为分开，保留被否决方案的关键教训。省略聊天原文、临时路径和重复讨论。
2. 在主题路线图更新对应任务的状态、证据、未决问题和下一步。已有 Plan 时同步实施记录。实测细节留在报告或研究记录，复现命令和限制随证据保存。实际接口变化同步规范、样例与 AI 指南。
3. 检查链接、证据和 Git 状态，区分工作区文件与已提交版本。只有通过对应验收的工作才能标为完成。小改动更新原条目即可，新增主题时再更新本索引。

简短交接格式为 `日期 · 任务编号 · 状态｜结论与依据｜验证及限制｜下一步`。下次会话先读对应路线图和最近一条交接。

## AutoUI 显示文字选择与复制（2026-12-25）

[框架设计](autoui/display-text-selection-design.md) · [实施路线](autoui/display-text-selection-roadmap.md) · [UI-293](../plans/293-default-display-text-selection.md)。普通文字默认可选，优先修复选区刷新和坐标命中。已立项，尚未实施。

## AutoUI Charting 与数据可视化（2026-12-13）

**Charting 成为 AutoUI 独立技术路线，从 v0.7 开始深入设计与实现。** 首个候选场景是 AutoMonitor 实时趋势与 AutoCharts 制图导出共用绘图计算。当前未立项，后续阶段按验证结果排期。

[设计方向与职责](autoui/charting-design.md) · [v0.7 启动与候选路线图](autoui/charting-roadmap.md) · [现状、对标与抽测](autoui/charting-assessment.md)

## AutoUI Diagram（2026-12-13）

**Diagram** 的实施安排在 v0.7 开展，当前只保留[设计与 D2 对照实验](autoui/diagram-design.md)和[候选路线图](autoui/diagram-roadmap.md)。DG0 尚未立项。

## AutoUI Flow 节点编排界面（2026-12-13）

**Flow 暂归 AutoUI，v0.7 再讨论实现。** 沿用 CL-25 NodeGraphEditor，覆盖工作流、AI 视频生成和节点式 AI 管线。当前未立项，交付版本待定。

[设计与职责](autoui/flow-design.md) · [v0.7 评审问题与候选路线图](autoui/flow-roadmap.md)

## AGE 后 M2 3D 增强战略与路线（2026-12-09，当前）

AGE M2 已于 2026-12-06 正式签章交付（[age-m2-acceptance.md](../../../age-examples/docs/specs/auto-graphics/age-m2-acceptance.md)，`93b9f90e85720475bd47c7e15357167a1a49f321`）。后 M2 阶段 3D 能力强化确立为 **Three.js/WebGPU 能力与表达层 + AGE 轻量玩法骨架 + 双轨示例复刻**：

| 设计 | 范围 |
|---|---|
| [AGE 后 M2 3D 架构设计](autographics/age-3d-threejs-wgpu-architecture.md) | 2026-12-09 target-state：Three.js/WebGPU 与 `wgpu` 同构路线、AutoForge 协同及双轨复刻验收机制 |
| [AGE 后 M2 3D 能力增强路线图](autographics/age-3d-enhancement-roadmap.md) | 2026-12-09 target-state：Wave 1–3 能力矩阵与 Three.js r187 官方示例 / 社区 AI 3D 游戏配套复刻（Wave 1–3 已全量交付归档） |
| [AGE 3D 旗舰示例游戏演进路线图](autographics/age-3d-flagship-games-roadmap.md) | 2026-12-10 target-state r2（D-01=B 阳光海滨彩虹赛道、D-02 直接纳入 Wave 2 PLAN-043 落地，保留 `neon_tunnel_runner`）：四阶段 3D 旗舰示例选型与引擎能力倒逼阶梯 |
| [AGE 3D 旗舰示例可玩化攻坚路线图（Route A）](autographics/age-3d-flagship-playability-overhaul.md) | 2026-12-12 target-state r1（当前优先）：逐个打透 Stage 1→4 旗舰 Demo 至真正可玩标准（F1 赛车先行立项：`PLAN-191` / `PLAN-049`） |
| [AGE 3DGS 生产级增强路线图（Route B）](autographics/age-3dgs-production-roadmap.md) | 2026-12-12 target-state r1（已记录暂缓）：GS-1 大规模 GPU 排序剔除 → GS-2 完整 SH/压缩与 `.rad` LoD 流式 → GS-3 混合碰撞漫游切片 |

## AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线（2026-12-12，当前）

| 设计 | 范围 |
|---|---|
| [AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图](autographics/age-2d-enhancement-roadmap.md) | 2026-12-12 target-state r1（冻结 `D-2D-01..04`）：`GridProjection`（正交/等距）+ `TileSetV2`/`AutoTile`/`AutoBump` + 2.5D 高度跳跃/`rapier2d` + 2D 光影/纸娃娃/背包游戏系统 + `age-2d-studio`（含 AI 提示词动画生成）；Wave 2D-1A 先行立项（`PLAN-196` / `PLAN-054`） |
| [AGE 2D Phase 2 Godot 4 2D 对标路线图](autographics/age-2d-godot-parity-roadmap.md) | 2026-12-13 target-state r1（冻结 `D-2D-05..08`，Wave 2D-5..W2D-10 已全量交付归档）：`SceneTree2D` + `Tween2D` + `AnimationPlayer2D`、`InputMap` + XInput、`LightOccluder2D` + 2D 法线光、`CanvasMaterial2D` (WGSL) + PostFX + GPU 粒子、`PlatformerBody2d` + `rapier2d` + `AudioEngine`、`Skeleton2d` + `NavigationRegion2d` + RVO2 + `age-2d-studio` 2.0 / PCK |
| [AGE 2D Phase 3 Godot 4 2D 深度对齐架构设计](autographics/age-2d-phase3-godot-deep-parity-design.md) | 2026-12-13 target-state r1（冻结 `D-2D-09..13`；对标 `D:\github\godot` 源码级差距审计，规划 **W2D-11..W2D-15**）：统一 `CharacterBody2d` / `PhysicsArea2d`、动态 GPU 富文本字体图集、2D 合成图/`MultiMesh2D`/`CanvasGroup`、真实时音频 DSP/流式追踪、`AnimationTree`/`Path2D`/带洞 NavMesh 及工作台真交互与 `.pck` 挂载 |
| [《风栖桃源》（WindRest Haven）设计基线](../../../age-examples/docs/design/games/windrest-haven.md) | 2D 旗舰载体（`games/windrest-haven/`），从 3/4 斜俯视村落展示演进为国风《星露谷物语》级完整 2D 游戏 |

## v0.6 AGE × AutoUI 生产融合、桌面合成与 WebGPU 跨仓路线（2026-12-10，当前）

| 设计 | 范围 |
|---|---|
| [v0.6 跨仓设计路线图（Design 10）](../../../auto-os/docs/design/10-v0.6-age-autoui-desktop-web-roadmap.md) | 2026-12-10 target-state r1（跨仓唯一权威入口，未取新 Plan 号）：冻结 D-01～D-04；`auto-ui` 主责 **Track A**（生产 UI + `view-2d`/`view-3d` 统一 `AgeViewport` 契约融合）与 **Track C**（WebGPU-first、纯 `<canvas>` 零 DOM、Dev `AV-in-WASM`/Release `a2r→WASM` 与 `A2Vue` `<AgeViewport>` 同构），并对齐 `auto-os` 主责 **Track B**（`PLAN-075` 共享 wgpu 桌面合成及后续 AGE 桌面接入）的接口边界与阶段验收门 |

## AGE M2三路线当前入口（2026-11-17，仅规划）

| 设计 | 范围 |
|---|---|
| [统一strategy](../../../auto-lang/docs/design/strategy/age-m2-three-route-strategy.md) | R1生产UI替代、R2首批后2D/3D增强、R3新版AutoForge；A/B和三波有向交接 |
| [共同架构](../../../auto-lang/docs/design/autographics/age-m2-three-route-architecture.md) | 单一Schema/Node、typed资源/事件/FFI、阶段来源与真实验收边界 |
| [引擎详细合同](autographics/age-m2-engine-extension-contract.md) | UI099–102四有界AV合同；AC/A2R由981/1068既有owner承接，AG031增量required |
| [AutoForge产品架构](../../../auto-forge/docs/design/architecture.md) | 工程/源码往返/隔离预览/恢复/Agent不可信提案；新仓独立产品 |
| [AutoForge首批执行路线](../../../auto-forge/docs/strategy/roadmap.md) | 001→002→003先AV整包，004先AC阶段再A2R，不反卡985/A或AG031 |

UI080已归档10/10，保有限单方向光/硬阴影的实际已交范围；旧M3/M4文件名和下方日期状态为历史映射，当前调度以上述入口及Plan实际正式来源为准。

AGE（Auto Graphics Engine；旧称AG/AutoGraphics）实验代码与实现计划已归本仓；旧canonical Specs与历史设计继续按明确跨仓链接引用，以下只登记新增本仓设计。

| 专题 | 范围/状态 |
|---|---|
| [AutoUI 组件库扩展路线 strategy](autoui/component-library-extension-strategy.md) | r19，2026-12-13。组件交付记录和专业组件候选。CL-25 关联 Flow 设计与路线图，CL-31 与 CL-32 的图表扩展接续 Charting 独立路线。 |
| [AGE两阶段当前路线与ACE M2接洽](autographics/age-three-milestones-and-ace-m2.md) | 2026-11-09：原M2增强与M3融合合并M2，执行/二维/三维/生产融合四线并行规划；979 r5、980 r4、981 r7、UI058/AG023 r2；传统UI全支持与完整AGE语法为独立必需门，仍未实施。下方旧M3/M4文件名/日期快照为历史映射，当前口径以本路线为准 |
| [两游戏Windows独立运行与二进制发行](autographics/games-windows-player-and-release.md) | UI072已交5fd25be8、10/10；AG028已归档11/11，原两游戏exe＋资源便携包已交。ACE/A2R新发行归981，不重做原游戏 |
| [RQ完整功能与直接渲染一致性](autoui/renderqueue-complete-fidelity.md) / [子路线](autoui/renderqueue-refactoring-roadmap.md) | UI061–063及OS063草案r3；VM/Rust六格、三类Host、ACE/AGE；异步批量/复用/调度/隔离与direct性能对照，仅规划 |
| [下一批M3组合/研究与执行顺序](autographics/m3-next-wave-execution-order.md) | UI058俯视组合/059方向光研究/AG023二维小例；先行准备与真实交付门分明，仅规划 |
| [全AGE计划状态快照](autographics/plan-status-and-execution-order-2026-11-05.md) | 迁仓后逐项合同/实际交付与当前8项未完、并行和顺序；不重复计历史映射 |
| [原子Reload与浏览器实例第二批](autoui/atomic-reload-and-live-isolation-stage-two.md) | 语言940坏源恢复→UI056原子多文件Reload；UI057真实Vue隔离独立并行，全部仅规划 |
| [M2最后缺口与M3首轮预研](autographics/m2-closure-and-m3-first-wave.md) | UI054补公共混合接线；UI055俯视二维研究/AG022种田切片与three.js盘点可并行准备；仅规划 |
| [M3二维/2DHD与复杂三维增强](autographics/m3-2d-3d-capability-roadmap.md) | 国风种田切片＋three.js固定目录；首轮UI055/AG022研究合同已规划，未实施产品能力 |
| [M4与现有AutoUI融合](autographics/m4-autoui-integration-roadmap.md) | 原M3融合顺延；等ACE Schema成熟及旧编译器替换实际启动，再从001逐步跑通UI Demo；无新Plan或实施 |
| [M2新语法UI/2D/3D同应用](autographics/m2-mixed-ui-2d-3d-composition.md) | M2-10；048/049已交付有限切片，UI054→AG021 r2补公共区域/寿命与最终验收，原分母保持 |
| [AGE命名与内容仓目录](autographics/age-naming-and-content-repository.md) | 正式Auto Graphics Engine（AGE）；ag-examples/020 r2仅规划更名，默认019＋021/扩展M2收口后，历史号/SHA/schema不变 |
| [模型对象组件与Node源码诊断](autographics/node-resource-components-and-source-diagnostics.md) | UI043/044均已交付，原合同/来源与预算边界保留，不自动升级旧游戏 |
| [M2编辑教程与同版发行收口](autographics/m2-editor-and-release-convergence.md) | 040/AG018/019均已交付，OS等具名边界保持；新M2-10另接补齐设计，不重开旧合同 |
| [三维查询、完整G3与G05后继](autographics/node3d-queries-and-complete-game.md) | 历史批次；035/039/AG016/017已交付，来源限制/原验收保持，当前见M2路线 |
| [3D表现/音画与G10新作者迁移](autographics/node3d-presentation-audio-and-g10-migration.md) | 历史批次；034/035/AG015已交付，相关独立证据/hold据实保留 |
| [M2游戏优先三线并行](autographics/m2-game-first-three-lane-roadmap.md) | v10；Gallery22/22、两游戏/019旧候选已交；054→AG021 r2及必需门收M2，055/AG022预研M3 |
| [AGE声明与组件作者模型](autographics/declarative-authoring-model.md) | AutoUI式声明/组件/绑定/事件，AG-A01..09与历史收据身份保持 |
| [G11/2d Node完整作者能力](autographics/g11-2d-node-authoring-completion.md) | 017/AG007已实际交付；完整目标草图未全部实现，旧三维及runner裁决边界保留 |
| [Gallery全量Node作者迁移](autographics/gallery-node-authoring-migration.md) | 当前22/22；AG017+1/AG018+2已落主，源码迁完仍不等M2 |
| [Node局部组件、二维查询与精灵](autographics/node-components-queries-and-sprites.md) | 2026-11-01规划v1；020补子model/msg/on→021查询/022精灵；AG008已合并并固定019，与下一波能力合同独立 |
| [UI/Man结构收口](autoui/ui-man-structure-closure.md) | target-state r1；[本仓014](../plans/archived/014-ui-man-structure-closure.md) drafting0/11；U890后收CLI/Vue/Aura/renderer，U014后按007原门推进主题/示例；仅规划 |
| [AG M2表现与资源](autographics/m2-presentation-and-resources.md) | 004/005/006底层表现已交付；历史拆分保留，当前新作者接线见034/035/G10设计 |
| [树状主题与官方系列](autoui/theme-conventions-and-pilot.md) | 主题约定、真实demo首批与全部应用后继接入；auto-ui/007 r3 drafting |
| [示例归属与搬迁](autoui/examples-ownership-and-relocation.md) | examples/ui 拟从语言仓归位本仓；同007先搬来源、后主题改写，不新建 ui-examples |
| [Button树状主题](autoui/button-theme-atom.md) | 普通use、token引用、模式、widget局部设计；未实施 |
| [主题迁移逐项清单](autoui/theme-migration-inventory.md) | 当前源目录与旧样式静态盘点，不是运行通过证明 |
| [数据优先模型](autoui/design-data-model.md) | 当前方向；[抽象研究](autoui/design-system-abstractions.md)与[旧语言方案](autoui/button-design-syntax.md)为讨论依据 |
| [AG公共声音与HUD](autographics/m2-public-audio-and-hud.md) | 012/013/023有限game与AG006、025通用服务均已交付；006固定023不自动重开，声学等具名gap保持 |
| [Node声音/HUD与下一轮Gallery](autographics/node-audio-hud-and-gallery-followups.md) | 历史拆分；025/AG006/035已交付，当前19/22，正式G3归AG016合同 |
| [3D Node基础与通用声音/HUD接线](autographics/node3d-foundation-and-generic-presentation.md) | 024/025/027/028/030及AG011/012/013均已交付；后继034表现→035三维音画，原预算/验收保持 |
| [3D角色/运行相机与Gallery三维迁移](autographics/node3d-runtime-and-gallery-migration.md) | 027已交付f3dea0d，原模型/角色/相机能力供011/012固定消费；原拆分快照保留 |
| [三维实例/触发/新局与角色相机内容](autographics/node3d-instances-triggers-and-gallery-motion.md) | 028与AG012已实际交付，012固定027；原拆分快照保留，当前三线见新设计 |
| [三维具名引用与G11迁移](autographics/node3d-symbolic-bindings-and-g11-migration.md) | 030已交付且独立final补齐；AG013已交付b48b304，原25/完整双维包保持；新批见034/035/AG015 |
