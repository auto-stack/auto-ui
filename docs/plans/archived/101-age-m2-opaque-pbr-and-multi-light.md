---
plan_id: PLAN-101
status: archived
completion_kind: delivered
feature_name: AGE M2不透明基础PBR与多灯AV扩展
author: [Codex]
created_at: 2026-11-17
updated_at: 2026-12-01
plan_revision: 2
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-080, auto-ui/PLAN-100, auto-lang/PLAN-985, auto-lang/PLAN-981]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/opaque-pbr-and-multi-light.md]
touched_goals: [GOAL-008]
---

# PLAN-101：AGE M2不透明基础PBR与多灯AV扩展

## 0. 变更摘要

2026-11-17首版执行合同，drafting/0完成。仅规划；没有创建实现树/代码/测试/素材/构建/窗口、运行网络模型、派agent、合入或签章。新opt-in profile的opaque metallic-roughness基础PBR与1..4方向灯；仍只有一个显式shadow caster，独立数学oracle和真实AV作者值/GPU生效。

2026-12-01 r2 将所需 ACE 受检源和 AV 投影纳入同组交付。原能力范围、AC、测试判据和任务 ID 沿用。

## 1. 目标

新opt-in profile的opaque metallic-roughness基础PBR与1..4方向灯；仍只有一个显式shadow caster，独立数学oracle和真实AV作者值/GPU生效。

非目标：完整three.js条目、透明/多shadow/点光聚光/IBL/环境卷积/normal map/HDR后处理；不称完整glTF PBR兼容或重做UI080单灯。

## 2. 架构方案

普通Auto Node源/资源→共同Schema/CST原span→共享类型/唯一verify→实际AV→同一Rust/FFI中立宿主→真实GPU/产品结果。Forge的编辑/Agent仅是该链的消费者，不复制语言或引擎。已有手工原型/旧SDK只作按身份限定的参考，不冒新链。

## 3. 技术栈

复用现ACE/AutoUI/Iced/wgpu与owner锁文件；MeshStore/SpriteStore/资源及既有driver，不指定未经核的最新版本。不新增平行renderer/parser/测试runner；实际依赖版本由T-01基于正式源码/SDK身份冻结。所有拟新模块/目标由work任务建立，本次均未创建。

## 4. 需求分析与背景调查

授权：用户本轮要求统一AGE M2三线strategy/设计、细化引擎首批后扩展、新版AutoForge架构和首批执行计划；复用研究/计划、不重复立项，**仅规划、不启动实施**。本包只承接下列现有owner未覆盖的增量；旧归档计划与M1签章不重开，现有在途进度/暂停不由本合同恢复。

取材基线：auto-lang `c2c77d80e355622acab97791726218a647c4746f`；auto-ui `2f42d6613c6b1d0f24f7bd5679979ae42601d0aa`；age-examples `ea0fc594b2c85620c75b570cda370c31e18b10f0`；auto-forge `e4feb73da57025584763cd9ed36c4caeab98d88c`。取材只证明文件/接口当前存在，不是已跑新能力。已读topdown2d-feasibility、node-editor-projects与node3d-directional-light-and-shadow现规范；本包新增支持不是已交声明。

2026-12-01 执行授权：用户通过 `/goal 完成计划101` 启动已定范围内的实施、复审、修复和合并。r1 将所需 ACE 新接口交给 981 的 LANGUAGE/SESSION 责任方，AutoUI 消费已审正式接口。

2026-12-01 用户追加授权沿用 PLAN-100 的双仓方式，PLAN-101 在 AutoLang 和 AutoUI 同组实施、复审并合并。AutoLang 交本计划使用的最小 LANGUAGE/SESSION 扩展，AutoUI 消费同组冻结生产方和正式 SDK。无新增预算或验收范围。

复用/去重：UI080正式LightParams/单硬阴影、UI034材质/贴图、既有MeshPipeline；UI080旧单灯profile与已交oracle不改、不重开。

实际来源路径：`experimental/autographics-prototype/src/render3d/pipeline.rs`；`experimental/autographics-prototype/src/render3d/light.rs`；`experimental/autographics-prototype/src/assets/textured.rs`。本包不信任旧snapshot自报PASS；T-01核source/hash/Schema/SDK/平台与原case，实际漂移后只失效相关证据。

## 5. 详细设计

新增版本化`PbrMaterial {base_color_linear, metallic, roughness, emissive}`与`DirectionalSet{lights[1..4],shadow_caster:Option<index>}`；metallic∈[0,1]、roughness∈[.04,1]、opaque alpha=1，所有数有限。最多4灯、shadow caster最多1，沿080 shadowmap规格/epoch与设备owner；第五灯/多caster/未支持透明或贴图语义明确Unsupported，不修改080 energy∈[0,1]旧profile。新灯强度本包∈[0,4]，材质/数目/字节各独立计预算。
着色选定Cook-Torrance/GGX模型：a=roughness²；D=a²/(pi*(NoH²*(a²-1)+1)²)；G1(x)=2x/(x+sqrt(a²+(1-a²)*x²))；F=F0+(1-F0)*(1-VoH)^5，F0=mix(.04,base,metallic)；diffuse=(1-F)*(1-metallic)*base/pi；spec=D*G1(NoV)*G1(NoL)*F/max(4NoVNoL,epsilon)。linear结果=emissive+ambient*base*(1-metallic)+Σ((diffuse+spec)*color*energy*NoL*visibility)；明确归一化/零向量与epsilon，sRGB只做一次线性化/编码。CPU reference须独立实现并有解析样本，不复制shader后互比。
解析正控：ambient=0、base=(1,1,1)、metallic=0、roughness=1、N=V=L=(0,0,1)、单白灯energy1/visibility1，线性RGB=.97/pi；零灯贡献为0。GPU 回读按一次 sRGB 编码，独立 f64 预期每通道容许 ±3 个 8 位码值。能力 `age3d.opaque-pbr.v1` 沿已有场景行声明 `pbrMaterial`、`directionalLight` 和 `directionalSet`。实际 `model3d.pbr` 绑定具名材质或 `imported`，后者使用 PLAN-100 的图元因子。声明经过共同 Schema、普通表达式和唯一 verify。AV 通过实例状态求值，作者事件改变灯能量及材质，AutoUI 消费类型和原跨度。

### 阶段、最小前置与交付责任

正式 M2A-08、PLAN-080/100 及 981/980 已交基础均已核实。T-01 沿 `age_resources.rs`、`age_package.rs` 共同 Schema/CST 和受检场景值函数建立本包所用的类型、Float/tuple、灯表及材质投影，并经 `ace-av` 读取普通 Auto 表达式结果和原模块 span。T-02 在同组最低合法源上重放此链及错类型、无能力和缺绑定邻例。T-04 将投影接入同一 AutoUI 场景与设备事务。旧 parser/VM、手写 binding 和 Rust 代业务不能作为证据。
本Plan交**中立公共实现＋AV作者产品切片**，本包完整AV验收通过后即可独立review/落主/归档清树；不每次开发构建A2R。其同源AC证据由1068/T-04＋981 FUSION/LANGUAGE的所用AC域格在UI-W2-AC后接；A2R由981 RUST/FUSION＋980 B-RUST在UI-W3-A2R后接，生成物真实rustc，缺口仍回实际能力owner。AG031扩展行最终收三端，不能把本包归档冒三端已交。UI-W1/2/3既有全UI分母**不反等新增扩展包**，否则形成循环。
所有新API/文件/命令为拟定，T-02/03使其存在后才运行。shared Rust渲染算法是engine实现，作者玩法/状态仍普通Auto，不能在host藏业务。保原M1 profile/Schema/hash/预算，新增支持用版本化扩展cap与独立metadata。

上游前置采用正式来源。同组未落地的新增接口用于开发和复审证据，在发布 AutoUI 消费者前先快进 AutoLang 生产方并核 SDK 绑定。保原合法输入和独立 oracle。PLAN-101 不成为 985/A 或 UI-W1/2/3 基础收据的前置。

### 规范增量

| delta_id | add/modify/retire | docs/specs target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-PBR-01 | add（拟议） | `docs/specs/auto-graphics/opaque-pbr-and-multi-light.md`（新目标，当前无此能力Spec） | 交付时只沉淀本包实证支持域/接口/错误/资源/阶段与未交项，旧规范/源码锁保持 | 本包增量不冒全引擎/三端/旧产品 | AC-01..06 |
| SD-PBR-02 | modify（交接，原owner后续沉淀） | `age-examples/docs/specs/auto-graphics/age-m2-acceptance.md`（AG031既定目标；本包只交来源，不跨仓写未来Spec） | 来源/原例/实际consumer/oracle/后端/平台逐项，未做端NOT_RUN/owner可追 | 防止AV阶段冒三端或产品总完成 | AC-03/06/07 |
| SD-PBR-03 | add | `auto-lang/docs/specs/ace-migration/age-opaque-pbr-av.md`（新） | 沉淀已交共同声明、运行时字段投影、capability、诊断和宿主交界 | 版本化消费及按原阶段交接其它后端 | AC-01/02/03/06/07 |

## 6. 测试设计

以下均为拟议，T-02/03建立实际入口、永久source/expected及负控后才执行。本包新增target `experimental/autographics-prototype/tests/plan101_pbr.rs`（新路径），拟命令`cargo test --manifest-path experimental/autographics-prototype/Cargo.toml --test plan101_pbr -- --test-threads=1`。另需driver作者链命名测试（同号测试文件，由T-04在原driver tests建立），GPU/窗口单实例，只跑新增/受影响完整职责文件与必要消费者；零根语言改动不跑语言全仓。共享ACE变化明确选`cargo t ace-source ace-syntax ace-av`及真实触面组，不把正式ace-perf加每次收尾，不反复跑全AG套件。原Windows/Linux/ignored/环境条件保留，未运行不充PASS。

| Case / work任务 | 输入/状态/真实入口 | 独立oracle与拒绝/恢复边界 |
|---|---|---|
| V-PBR-BRDF / T-03..T-06 | 上述解析样本、metallic0/1、roughness边界与NoL=0 | 独立CPU数学值与GPU ROI，不能用两端相等代oracle |
| V-PBR-LIGHT / T-03..T-06 | 1/2/4灯不同RGB/强度；逐一关灯/指定唯一caster | 线性贡献/投影区域可区分，禁shadow pass负控仍红 |
| V-PBR-SOURCE / T-03..T-06 | 同一Node源 AV改变material/energy、两个实例不同材质 | 业务值/typed端口/实际GPU联动；删除参数绑定必红 |
| V-PBR-REJECT / T-03..T-06 | 第5灯、双caster、NaN/Inf/roughness越界、透明/normalMap | GPU写前分类拒绝、保last-good，修复后同门绿 |
| V-PBR-COMPAT / T-03..T-06 | UI080旧profile/同原源、颜色空间与非均匀scale法线 | 旧签名/数值/oracle不变，不能用新profile扩大旧验收 |
| V-PBR-LIFE / T-03..T-06 | 材质共享/替换/卸载、resize/epoch/20轮 | owner/纹理/管线缓存收支与实际release，未测物理VRAM不冒已测 |

### 旧成果到新Case的具体映射

| 原已存在路径 / 命名case | 本包消费/新增oracle |
|---|---|
| `experimental/autographics-prototype/tests/node3d_lighting.rs::admitted_light_renders_lambert_and_shadow_pixels_on_real_gpu`、`frozen_port_rejects_unsupported_light_and_keeps_last_good` | V-PBR-COMPAT完整保原profile；V-PBR-LIGHT/REJECT新增多灯/PBR域，不能用Lambert绿充BRDF |
| `tests/textured_models.rs::sampling_modes_srgb_and_material_factor_match_an_independent_cpu_oracle`、`double_sided_shadow_culling_and_shadow_disable_controls_use_the_same_geometry`（同prototype根） | 保颜色空间/材质系数/shadow负控，新增明确GGX `.97/pi` 与多灯独立解析oracle |

原用例映射：不是复制旧expected造新oracle。首包用源路径+hash+原Case→新Case→受检producer→真实consumer→独立期望登记；原控件/游戏/资源/错误/生命周期与条件不删。实现者自检、同树停写后独立复审；本轮未指定模型/独立agent，不自动创建会话。普通新例以确定性小输入区分错误实现；资源/大规模或真实模型需要的门另具名计量，不偷偷缩样本/超时当成功。工具/模型/平台缺失必须NOT_RUN/BLOCKED，最终required没跑不能交付。

## 7. 验收标准

| AC / owner_stage | 关闭条件 | 证据/任务 |
|---|---|---|
| AC-01 / work | 实际普通源/当前范围/最小前置/原用例与各owner冻结，跨阶段不循环等待 | T-01/02，原源/Schema/SDK/接口与映射 |
| AC-02 / work | §5真实支持/typed语义/合法输入完成，未支持不静默丢失/回退 | T-03/04，V全部合法正例 |
| AC-03 / work | §6区分性错误/资源/取消/关闭/恢复与同源真实consumer通过；peer equality不代独立oracle | T-04..06，V全部反控/恢复 |
| AC-04 / work | 原规范/旧场景/业务/权限/预算不被破坏，未来端/平台有准确未交账 | T-05/06，旧受影响正反例及新合法邻例 |
| AC-05 / work | 冻结并集/零新增未处置warning/格式/无debug残留，命令/执行数/排除/计时/source身份真实 | 最后work任务；无全仓盲测 |
| AC-06 / review | 逐AC/Case/原义务与Spec delta独立重建；遗漏/延期/绕行和来源错配显式扫描，真实修复回work | 独立review任务、冻结SHA |
| AC-07 / merge | 审定来源正式合入/Spec只落已交范围/计划归档或正确phase fold，最终交付者可消费 | merge任务，不把实现正确性留merge |
| AC-08 / merge | 自有输出逐路径对账、证据摘要折Plan、材料与树guard后清理，未知scope不盲删 | 最后merge收尾，实际清理后才勾 |

## 8. 执行步骤

| T / owner_stage | 前置 | 动作/交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 / work | 双仓授权，正式 M2A-08/080/100 | 核上游源、原 case 和支持域，登记两仓树和材料，在同组 AutoLang 树交最小受检 Schema、类型及 AV 投影。 | AC-01 | [x] `2e918de437` 受检 AV 证据见 §9。 |
| T-02 / work | T-01 同组受检接口 | 用生产 AV 重放最低合法源和非法近邻，建立独立 CPU oracle 和 GPU 测试入口；机制不可行则给反证并走 needs_replan。 | AC-01/02 | [x] AV 与原型真实 GPU 已重放。 |
| T-03 / work | T-02 go/已冻结机制 | 在§4原模块实现§5公共增量、参数/格式/预算/owner准入；建永久fixtures，保持旧profile。 | AC-02/04 | [x] 共用 MeshPipeline、MeshStore 与旧阴影深度资源。 |
| T-04 / work | T-03 及同组冻结 AV 接口 | 接普通 Node Schema/自动 binding/AV 的正式产品路径和 driver 同号测试。作者值实际改变设备输出，绑定反控可区分，宿主负责校验与提交。 | AC-02/03 | [x] 产品显式 `--pbr` 与作者事件回放。 |
| T-05 / work | T-03/04 | 运行本包V全部合法/错误/资源/恢复/兼容与真实GPU/作者consumer，准确记录命令/数值/源/工具/排除/用时。 | AC-03/04 | [x] 真实 GPU、负控和旧受影响用例见 §9。 |
| T-06 / work | T-05 | 冻结cap版本/源资源/ABI/原例映射/独立oracle、AV正式交接与AC/A2R待交字段给981/1068/AG031，不为每端另立Plan。 | AC-01/03/04 | [x] 双仓 Spec 及 IF-AGE-GFX-AV/PBR 候选见 §9。 |
| T-07 / work | T-03..06完成 | 核本次全部受影响文件/必要consumer的冻结并集、health/格式/警告与SD候选；缺required不execution_done。 | AC-05 | [x] 冻结、守恒和定向验证完成，固定组合并门待执行。 |
| T-08 / review | work全齐/停写冻结SHA | 同一唯一树独立重建全部AC/Case/资源/旧例/Spec/后延；needs_fix回work，phase总绿不替本包。 | AC-06 | [x] §9 双仓冻结版本终审通过。 |
| T-09 / merge | T-08 pass | 核正式来源/冻结门、沉淀已交AV与中立Spec、合入/归档，交AV能力包；AC/A2R仍具名待交，不签总三端。 | AC-07 | [x] 两仓快进、规范和落地烟测见 §9。 |
| T-10 / merge | T-09 | 全输出/缓存/测试目录对账，摘要折Plan，清自有scope/树/分支（fresh wt-guard clean），更新登记；不删其他repo同号scope。 | AC-08 | [x] 工作树、分支与登记的材料目录均已核实清理。 |

两仓各一棵实施树 `D:/autostack/.wt/ui-101/{auto-ui,auto-lang}`，两仓分支均为 `codex/plan-ui-101-dev`。构建所需 `auto-down` 在同组只读 detached。禁止 junction/symlink。材料为 `D:/autostack/plan-artifacts/plan-101/{auto-ui,auto-lang}/`，merge 只清本计划登记内容。开始实施前在当前执行环境有原生任务面板时登记 T-01 至 T-07。

## 9. 复审记录

规划预检：编号/目录/元数据/0–10节/AC与Case映射/旧成果具体复用/Spec owner/阶段依赖和新增本地链接已静态核对；8新Plan共74任务，阶段DAG无环。四仓`git diff --check`文档检查通过；没有运行拟议测试命令，不能用本条替代未来独立产品复审。

2026-11-17 stage:new / PLAN-101 r1 / outcome:pass（可审阅的规划合同，不是实现/独立产品review PASS） / 当前0/10、drafting。source路径/原owner/最小接口/数据与类型/区分case/AC/任务/SD和阶段边界已列；所有拟新命令/fixture/API/模型验证未执行。next:未来明确实施指令且所用正式输入齐时按T-01执行；本轮不自动work、不派agent、不建树或目标。

2026-12-01 stage: work | plan_id: PLAN-101 | plan_revision: r1 | outcome: blocked | worktree_path: 尚未创建 | branch: 预定 `codex/plan-ui-101-dev` | base_commit: AutoUI `fe87a3bc` | code_commit: 无 | dependency_revisions: auto-lang `23a0dd2a7b`，M2A-08 `95c7fbad8`，PLAN-100 交付 AutoUI `5a55c9ab` / auto-lang `0160b381bb` | task_ids: T-01（已核部分，0/10） | blockers: B-PBR-AV | next_responsible_role: ACE LANGUAGE/SESSION 接口责任方。

- `git merge-base --is-ancestor` 确认 M2A-08 与 PLAN-100 的两仓交付均已落主（退出 0）；PLAN-080 已交旧版单灯。980 桌面宿主来源 `7f431bd5f`、981 场景 Float 观察来源 `62d34e3df` 均可追。PLAN-100 的 `SceneAsset` 支持经共同前门检查的实例标签及 AV 三分量偏移，导入的 metallic/roughness 当前保留为资产元数据。
- 在 auto-lang 主线核对 `experimental/ace/crates/core/src/source/{age_resources,age_package}.rs`、`av-core/src/age_gfx.rs`、`av/src/age_package/` 和语法注册。已交资源和观察接口缺少新 PBR 材质、灯表及单阴影投射者的受检声明与 AV 投影。逐字段和退出界面见 §10。UI080 的旧灯参数语义由 `light_adapter.rs` 及 `node3d_lighting_flow::v04_age_author_chain_drives_gpu_light` 实证范围限定。
- 定位 §6 指定的四个兼容性用例：prototype `node3d_lighting.rs` 两例在 134/207 行，`textured_models.rs` 两例在 216/471 行。原型锁定 glTF 1.4.1、Iced 0.14.0 和 wgpu 27.0.1。只执行了静态来源核验，产品、GPU 和测试均未运行。依 §8，T-02 须待 T-01 实际接口齐。

stage: goal | plan_id: PLAN-101 | plan_revision: r1 | round: 1 | from: work | to: user | status: executing | outcome: blocked | worktree: 尚未创建 | commit: AutoUI `fe87a3bc` / auto-lang `23a0dd2a7b` | next: user

stage: goal | plan_id: PLAN-101 | plan_revision: r1 | round: 2 | from: user | to: user | status: executing | outcome: waiting | worktree: 尚未创建 | commit: AutoUI `fe87a3bc` / auto-lang `23a0dd2a7b` | next: user（B-PBR-AV）

stage: goal | plan_id: PLAN-101 | plan_revision: r1 | round: 3 | from: user | to: user | status: executing | outcome: blocked | worktree: 尚未创建 | commit: AutoUI `fe87a3bc` / auto-lang `23a0dd2a7b` | next: user（B-PBR-AV，待正式接口或双仓范围授权）

2026-12-01 stage: new | plan_id: PLAN-101 | plan_revision: r2 | outcome: pass | 用户授权同组交付 AutoLang 接口与 AutoUI 消费者 | 影响 T-01/02/04、SD-PBR-03 | next: work。

stage: goal | plan_id: PLAN-101 | plan_revision: r2 | round: 4 | from: new | to: work | status: executing | outcome: pass | worktree: 待创建 | commit: 无 | next: work

2026-12-01 stage: work | PLAN-101 r2 | T-01/02 通过 | AutoUI 基线 `fe87a3bc0301e77252b2a3486a5f2c792ce2c18a`，AutoLang 基线 `b98a7464e317318b6e5e188c5d3da2cd41785d97`；两仓 `D:/autostack/.wt/ui-101/{auto-ui,auto-lang}`、分支 `codex/plan-ui-101-dev`，兄弟 AutoDown 只读 `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`。材料已登记 `D:/autostack/plan-artifacts/plan-101/{auto-lang,auto-ui}/`。

- ACE 生产者 `2e918de437`，受检的名义场景绑定、逐实例值函数、MIR/ABC 与 AV 返回已重放。使用 `cargo test --offline --locked -p ace-av --test conformance --no-run -j 4` 准备调试二进制，最后一次 69s，新增 2 条和 099/100 兼容 4 条全过，1871 过滤，运行 0.23s。首轮测试曾将共享 Float 类型诊断误期望为 `verify.return-type`，实际为 `source.type-mismatch`，已改为精确匹配并重放。SDK 核 675 base、1886 overlay、17 包，清单 SHA-256 `04301d334878a6bcbdc0daf9b5d55938b90b56dcfc6b6eee1ce347646a989af9b`。
- 原型 `plan101_pbr` 按 f64 Smith λ 形式和解析 `.97/pi` 校验 sRGB GPU ROI，包含斜向、金属度、粗糙度端点、逐一移除灯、指定投射者和关闭实际阴影 pass 的反控。三条首跑全过，测试 3.71s，debug 准备 73s。产品矩阵与资源验证继续。

2026-12-01 stage: work | PLAN-101 r2 | outcome: pass | T-01…T-07 | 冻结 AutoUI `99dabd221663ebc378936be8ecca17af7bbaec41`，基线 `fe87a3bc`，AutoLang `06d8bf82229805d5672fb01360494b6f6e813f41`，基线 `5960781dcf707dff2b34b6f00e6e1cfa1037eb58`，AutoDown `456c86ac` | next: review。

- IF-AGE-GFX-AV/PBR 候选。正式源为 driver `tests/fixtures_plan101/main.at`（SHA-256 `541e4472842156f5e594ba2edfb4ffa9d4ba83296dea8d240c1845c13b34a2bc`）和 PLAN-100 的同闭包 `resources.at`、`room.gltf`、几何、PNG。共同前门 → 实例函数 → 唯一 verify → MIR/ABC/AV → `SceneAssetSession` 同设备提交 → 真实 wgpu 回读。ACE SDK overlay 1889 项、675 base、17 包，清单 SHA-256 `25508f2107c531f3792a62bf0669b4342ba1587ab74538a15469e91c68435781`。技术身份 glTF 1.4.1、Iced 0.14.0、wgpu 27.0.1、Rust 1.98.0 Windows x86_64。新能力和版本化作者/宿主交界供 981/1068 后续同源 AC、A2R 消费，AG031 仍需联合验证。
- V-PBR-BRDF/LIGHT/COMPAT。解析正控、斜向 GGX 参考、m=0/1、r=0.04/1、NoL=0、一次 sRGB、镜像非均匀法线、2/4 灯逐一关闭、唯一投射者及故意跳过真实阴影 pass。旧原型 `node3d_lighting` 2/2（命令 2.2140s）、`textured_models` 4/4（3.8786s），旧 driver `node3d_lighting_flow` 6/6（5.8497s），M1 单灯 oracle 全保留。
- V-PBR-SOURCE/REJECT/LIFE。真实 `Boost` 与 `Glow` 改动物光和材质，四个 ROI 独立核对具名材质和实际导入因子。错类型、删除绑定、第五灯、双投射者、越界、AV 除零陷阱、NaN/Inf、透明和 normalMap 均保旧场景及写入计数，修复邻例复用已上传内容。拒绝事件保 AV 历史；取消/过代候选、异设备、20 轮更新、resize、卸载、最后一个网格 pin 和关闭重试均实际执行。物理 VRAM 未测。旧 `plan100_asset` 6/6（3.1336s）和 live bridge `s1/s3/s4` 17/17（模块 0.07/0.08/0.17s，准备 101s）通过。
- 初次 driver 暴露纯 3D 关闭观察缺口。补 PBR 状态读，并先准备 Stop 快照再事务释放表面。计量中排除另建异设备运行时的 3 个无关 pipeline，将陷阱与实际 NaN/Inf 分别测。AutoLang 两提交等价移基，range-diff 两条 `=`，随后关闭修复形成当前冻结提交。当前 ACE 定向 6/6、1871 过滤、执行 0.51s，准备 28.01s。driver 主要编译最后 13.50s，改负控后重编 12.97s。
- 产品烟测 `age-scene-player` 调试版 480×320：PBR 初始 1.9243s / SHA-256 `03afb89d…`，`--send Boost` 1.9185s / `b05252de…`，旧 PLAN-100 1.7081s / `52db740600757e45b5a7d0f2c2f696e4e0cd756627a40741861c938388aaaba7` 与旧收据一致。
- 两仓 `git diff --check`、新/重写 Rust 文件 `rustfmt --check` 通过，新代码无新增编译警告。无测试内部编译。Windows 真机验证，Linux 和非本包完整 AG 里程碑组未运行。AutoLang 固定组 `ace-source ace-syntax ace-av` 归合并。

| 新用例 | 独立进程墙钟（含准备运行与清理，编译另计） |
|---|---:|
| ACE 指定实例状态、材质和灯值、绑定移除与纯场景 Stop 状态 | 0.2834424s |
| ACE 源跨度、类型、出口、权限与错绑定 | 0.0724764s |
| 原型解析、斜向和镜像法线 BRDF | 1.4716871s |
| 原型逐灯贡献与阴影 GPU 反控 | 0.9753897s |
| 原型非法数值与独立预算 | 0.0617869s |
| 产品作者事件、四 ROI 与事务关闭 | 3.1942028s |
| 产品坏源、实际非有限值、资源未写入与修复 | 1.9515801s |
| 产品 20 轮、resize、异设备、资源归还与关闭重试 | 4.0046564s |

stage: goal | plan_id: PLAN-101 | plan_revision: r2 | round: 5 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-101` | commit: AutoUI `99dabd22` / AutoLang `06d8bf8222` | next: review

2026-12-01 stage: review | review_scope: final | PLAN-101 r2 | outcome: pass | reviewer: Codex 在实施会话停写，在两棵冻结树从源码、证据和额外反例重建，未另开复审会话 | reviewed: AutoUI `99dabd221663ebc378936be8ecca17af7bbaec41`，AutoLang `06d8bf82229805d5672fb01360494b6f6e813f41` | bases: `fe87a3bc` / `5960781dcf` | AutoDown `456c86ac` | next: merge。

| AC | 复审结论与证据 |
|---|---|
| AC-01 | PASS。核 080、100 和 M2A-08 源身份，SDK 清单逐个与当前生产者 1889 个 Git blob 哈希一致。核同源两个资产实例、模块标签/路径跨度和 AV 实例定向。 |
| AC-02 | PASS。顺代码重建 CST、允许域、受检调用、MIR/ABC、宿主资源验证与 GPU 入口。四个像素独立核 authored/imported 和实际纹理，事件使 AV 灯/材质分别变化。两/四灯与单阴影正反控信号独立。 |
| AC-03 | PASS。确认候选投影先于 GPU 事务，拒绝后旧内容或事件序列可继续使用。额外四次产品回放验证资产中的真实 `normalTexture` 拒绝（`app::resources @24..42`）、缺能力拒绝和修复回读。两个负例退出 1，已有 480×320 PNG 均不改，修复后恢复 SHA-256 `a447bda95e33b34d745e4db3c62e57ca1eb4d72add56d142ac67f992b25cc205`，四次总 4.7256483s。核 20 轮、resize、异 epoch、关闭拒绝重试和最后 pin。 |
| AC-04 | PASS。默认产品仍以原能力打开，同旧立项源生成同 SHA-256；旧光强域和旧纹理 oracle 均执行。新 shader 与旧 3D 共用网格、深度、单地图及设备归属。AC/A2R 和 AG031 各自后续消费。 |
| AC-05 | PASS。对照工作范围与 8 个新增用例，单进程最长 4.0046564s。检查测试无隐式构建、旧 warning 位点、新 Rust 格式、干净提交和 diff。复审未新增永久用例，复用同源分模块通过证据。 |
| AC-06 | PASS。检查遗漏、静默回退、旧 profile 扩域、来源失配及 SD-PBR-01/02/03。磁盘 Spec SHA-256 为 AutoUI `05506798b815923638cb00a4585e62dfe9200fbbf43b88b5f6d61e9047331a96`、AutoLang `75f89835120706a9e5a945087c0d2a1fba66830c174467432af194e2dd2926e5`。 |

合并待执行 AutoLang 固定组 `ace-source ace-syntax ace-av`，选择配置 SHA-256 `fcaafb6430024f5b2be7123985a155d89c8b502ee9eaea7d9e5754196c82598b`。其后执行生产方在先的两仓快进、canonical 来源验真、归档及清树。

stage: goal | plan_id: PLAN-101 | plan_revision: r2 | round: 6 | from: review | to: merge | status: reviewed | outcome: pass | worktree: `D:/autostack/.wt/ui-101` | commit: AutoUI `99dabd22` / AutoLang `06d8bf8222` | next: merge

2026-12-01 stage: merge | checkpoint: prepared | PLAN-101 r2 | reviewed commits `99dabd221663ebc378936be8ecca17af7bbaec41` / `06d8bf82229805d5672fb01360494b6f6e813f41`；两份规范与复审 SHA-256 一致 | fixed-group source-state `98f3114ca3dc6c4aa11775cce5b0ea104915f442058721a46410553ca6890e2a`，config SHA-256 `fcaafb6430024f5b2be7123985a155d89c8b502ee9eaea7d9e5754196c82598b`。

- 等另一组 `auto-ui-runtime` ACE bridge / 日期选择器准备完成，资源等待 131.593s。调试 `prepare-av-providers` 构建 40.5273s、执行 9.4731s。已准备 f0_text、py。C 端从同机既有调试输入取用，ABI 与 foreign-contract 编译源在 `0160b381bb..06d8bf8222` 无差异，三个 C 源文件与 descriptor 逐项匹配，DLL SHA-256 `1f32d65bfdec0b896ad0a38db198ae003d866383abed07c8265b2558b670680a`。
- `cargo t ace-source ace-syntax ace-av --prepare-only --debug-tools` 392.4482s，随后同冻结态 `--run-prepared` 188.7168s，原退出 1。Linux、性能及既定 ignored 按固定配置排除。

| 固定组 | Nextest 统计 | 执行阶段 |
|---|---|---:|
| `ace-source` | 1211 执行，1206 通过，5 失败，1 跳过 | 10.099s |
| `ace-syntax` | 170 执行全过，3 跳过 | 2.462s |
| `ace-av` | 2072 执行，2067 通过，5 失败，34 跳过 | 163.989s |

- 对当时 AutoLang 主线 `5960781dcf707dff2b34b6f00e6e1cfa1037eb58` 用 `cargo nextest run --offline --locked` 按 10 个全名串行重放，源码组 1.8145s、AV 组 34.8801s（含准备）。逐条比较，失败位置与断言消息均与冻结提交一致。归原责任方的十项为包私有诊断、legacy list 类型、1072 未类型化 scalar、981 两个 grammar hash、1147 两个 console lane、1100/1101 原语法及 981 chart handler 形状。保持原断言和实际红结果，固定组判定本包无新增红。

2026-12-01 stage: merge | checkpoints: landed、canonical_verified | 两仓 `git merge --ff-only`，生产方 AutoLang `5960781dcf→06d8bf8222`，消费者 AutoUI `fe87a3bc→99dabd22`，交付区间无合并提交，冻结重放 SHA 未变。交付路径与两仓既有主检出改动无重叠，AutoUI 根锁 SHA-256 合入前后相同。

- 已验证 AutoUI `docs/specs/auto-graphics/opaque-pbr-and-multi-light.md` blob `32ad62dcf1bbeb4aa116c0bfd0021b8bc74e598b`，AutoLang `docs/specs/ace-migration/age-opaque-pbr-av.md` blob `b8ca57ebfe588f47830161dfa70783d3e8931f9b`。工作区字节、主线 blob 与复审 SHA-256 三方一致。SDK 到生产方的源身份也一致。
- 用与交付提交同源的调试版 `age-scene-player`，读取主检出正式作者输入，`--pbr --send Boost` 真实 GPU 回读 480×320，1.5104902s，PNG SHA-256 `b05252de8dde4689807218fa24a6311a156e2ace3f4749db8edce925beb56716`。主检出未安装发布版 `age-scene-player.exe`。本次为源码交付与调试验收。
- IF-AGE-GFX-AV/PBR 已交；AC、A2R、AG031 联合验证按原责任跟进。归档移动及导航核对后，T-10 继续清理。

2026-12-01 stage: merge | checkpoint: archived `ccb51a89ec99e646a42841538df66a8dfa247594`。已核归档位置和两处导航，状态 `archived`，`completion_kind: delivered`，T-01 至 T-09 共 9/10。清理盘点的登记 scope 只有 `auto-lang`（5423 文件，323301072 字节）和 `auto-ui`（20398 文件，19495241639 字节），无 reparse、无本计划存活构建或测试进程，保留结论已折入本节。仓内产物为 AutoUI SDK、AutoLang worktree 的 Cargo target 和只读 AutoDown 依赖树。主线基线重放使用主检出既有调试缓存，原始日志在上述材料目录。

2026-12-01 stage: merge | checkpoint: cleaned | PLAN-101 r2 | outcome: pass。fresh `wt-guard.ps1` 确认 AutoUI、AutoLang、只读 AutoDown 与材料目录均无 reparse。三工作树、两开发分支及空组目录均已移除，登记的 25,821 个材料文件（19,818,542,711 字节）移入 Windows 回收站，原路径不存在，保留登记更新为 `deleted-at-merge`。T-01 至 T-10 全部确认。编号 101 本次未触发 AutoLang 整仓批量回归。

stage: goal | plan_id: PLAN-101 | plan_revision: r2 | round: 7 | from: merge | to: done | status: archived | outcome: pass | worktree: cleaned | commit: AutoUI `99dabd221663ebc378936be8ecca17af7bbaec41` / AutoLang `06d8bf82229805d5672fb01360494b6f6e813f41` | next: done

## 10. 待澄清事项

不再把本包增量统称“待后继立项”；责任已由本合同明确。T-01只核实际源漂移/具体适配/版本与等价实现，T-02所需机制不能支撑最低合法样本时给真实反证needs_replan，不缩源/oracle或偷偷回旧引擎。共享语言/ABI公共支持改变须沿原owner设计/版本交接。规划不是实施授权；缺正式接口/工具/平台/真实模型时具名阻塞，不要求本轮用户重复确认已定产品方向。

**B-PBR-AV 的范围阻塞经 r2 授权解除。** T-01/02 建立、验证 §5 所列受检字段和 AV 投影，T-04 接生产消费。已归档的 PLAN-981 提供共用路径，PLAN-100 的场景资产端口提供相邻接口先例。
