---
plan_id: PLAN-100
status: archived
completion_kind: delivered
feature_name: AGE M2场景资源与材质导入AV扩展
author: [Codex]
created_at: 2026-11-17
updated_at: 2026-12-01
plan_revision: 2
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-043, auto-lang/PLAN-985, auto-lang/PLAN-981]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/scene-assets-and-material-import.md]
touched_goals: [GOAL-008]
---

# PLAN-100：AGE M2场景资源与材质导入AV扩展

## 0. 变更摘要

2026-12-01 r2 纳入 auto-lang 同组生产方。目标、已定输入、验收与 T-01…T-10 保持沿用。

2026-11-17首版执行合同，drafting/0完成。仅规划；没有创建实现树/代码/测试/素材/构建/窗口、运行网络模型、派agent、合入或签章。将既有有限GLB读取提升为明确的静态scene/subresource身份与材质元数据链：同mesh两实例、两材质、节点TRS、外部依赖闭包与可恢复导入。

## 1. 目标

将既有有限GLB读取提升为明确的静态scene/subresource身份与材质元数据链：同mesh两实例、两材质、节点TRS、外部依赖闭包与可恢复导入。

非目标：完整glTF一致性、FBX/USD/远程URI、压缩扩展、skin/morph/任意动画；动画通道增量由后继CLIP包承接，不以静态导入宣称它们已支持。

## 2. 架构方案

普通Auto Node源/资源→共同Schema/CST原span→共享类型/唯一verify→实际AV→同一Rust/FFI中立宿主→真实GPU/产品结果。Forge的编辑/Agent仅是该链的消费者，不复制语言或引擎。已有手工原型/旧SDK只作按身份限定的参考，不冒新链。

## 3. 技术栈

复用现ACE/AutoUI/Iced/wgpu与owner锁文件；MeshStore/SpriteStore/资源及既有driver，不指定未经核的最新版本。不新增平行renderer/parser/测试runner；实际依赖版本由T-01基于正式源码/SDK身份冻结。所有拟新模块/目标由work任务建立，本次均未创建。

## 4. 需求分析与背景调查

授权：用户本轮要求统一AGE M2三线strategy/设计、细化引擎首批后扩展、新版AutoForge架构和首批执行计划；复用研究/计划、不重复立项，**仅规划、不启动实施**。本包只承接下列现有owner未覆盖的增量；旧归档计划与M1签章不重开，现有在途进度/暂停不由本合同恢复。

2026-12-01 执行授权：用户「/goal 完成计划100」授权原范围内的实施、独立复审、修复、合入和归档。用户随后明确授权将 `auto-lang` 纳入计划 100 的实施、复审和合入范围。r2 在同组 auto-lang 树承接所需的共同 ACE 端口，AutoUI 树负责资源闭包、宿主和渲染。前段为立项历史。

取材基线：auto-lang `c2c77d80e355622acab97791726218a647c4746f`；auto-ui `2f42d6613c6b1d0f24f7bd5679979ae42601d0aa`；age-examples `ea0fc594b2c85620c75b570cda370c31e18b10f0`；auto-forge `e4feb73da57025584763cd9ed36c4caeab98d88c`。取材只证明文件/接口当前存在，不是已跑新能力。已读topdown2d-feasibility、node-editor-projects与node3d-directional-light-and-shadow现规范；本包新增支持不是已交声明。

已核代码：现`glb.rs`已有递归node transform烘焙、primitive/material及metallic/roughness读取；UI005的`authoring/assets.rs`已有GLB＋外部PNG闭包、节点primitive关系/预算/stage，UI006已有轨道/层级，`textured.rs`已有采样/贴图。新增只补可保留scene/subresource身份、受控.gltf外部闭包与共享实例导入，不再实现这些旧算法。

复用/去重：既有MeshStore/SpriteStore/GLB解析与UI043模型模板、UI034贴图/动画；不新做第二资源管理器、不重做UI059研究。

实际来源路径：`experimental/autographics-auto-driver/src/authoring/assets.rs`；`experimental/autographics-prototype/src/assets/glb.rs`；`experimental/autographics-prototype/src/assets/textured.rs`；`experimental/autographics-prototype/src/render3d/pipeline.rs`。本包不信任旧snapshot自报PASS；T-01核source/hash/Schema/SDK/平台与原case，实际漂移后只失效相关证据。

## 5. 详细设计

沿现`authoring/assets.rs`的preflight/decode_in/Registry和`assets/glb.rs`/textured公共解码复用，不替换loader：首包GLB2静态triangle primitive；positions/normals/uv0、u16/u32索引、节点TRS/父子矩阵、同mesh两实例、baseColor/metallic/roughness元数据与PNG依赖。本包真实新格式增量是本地.gltf+外部bin/PNG闭包；现`authoring/assets.rs`仍拒external/data URI buffer，需在原准入owner增量读取，禁止直接启用`gltf::import_slice`任意文件IO。路径解析后须在授权asset root内，不下载URI，不因`..`/绝对路径/链接逃逸扩大根。未支持required extension/skin/morph/动画不得静默丢弃，报Unsupported原资源位置。
拟`SceneAssetKey=(root_hash,subresource_path,format_version)`，RuntimeHandle仍沿967/现renderer owner+generation；导入保存节点/材质/primitive关联和原标签，不把ordinal当长期作者ID。`SceneAsset`为不可变候选图；所有bufferView/accessor边界、count×stride checked、索引与有限矩阵先验，候选闭包全好才发布。复用MeshStore staged/pin，两个实例共享immutable mesh上传而独立transform。
已有贴图与材质读取沿旧profile原表现；新资源schema新增显式cap版本，旧SHA/锁/导入结果不自动升级。导入事实中PBR参数不能在首包被谎称已着色，本包只保真并供PBR包消费。拟议普通作者面：`use resources: room`；`node AssetDemo { view-3d { model3d left { asset: room, instance: "left" } model3d right { asset: room, instance: "right" } } }`，仅共同Schema与自动typed端口，非手写binding或旧AST路径。

### 阶段、最小前置与交付责任

M2A-08 正式收据已合入。T-01 在同组 auto-lang 树承接已归档 981 的 LANGUAGE/SESSION 共享实现责任，沿共同 Schema/CST、唯一 verify 和受检 AV 注册版本化的场景资产声明和实例投影。T-02 将最低合法源与错误对照通过生产 AV 会话重放，T-04 接 AutoUI 同一中立宿主。前门保留资源类型、原路径实参、场景实例选择和原 span，路径准入和闭包读写由 AutoUI 宿主负责。旧 parser/VM、手写业务 binding 或 Rust 代作者逻辑不构成交付证据。
本Plan交**中立公共实现＋AV作者产品切片**，本包完整AV验收通过后即可独立review/落主/归档清树；不每次开发构建A2R。其同源AC证据由1068/T-04＋981 FUSION/LANGUAGE的所用AC域格在UI-W2-AC后接；A2R由981 RUST/FUSION＋980 B-RUST在UI-W3-A2R后接，生成物真实rustc，缺口仍回实际能力owner。AG031扩展行最终收三端，不能把本包归档冒三端已交。UI-W1/2/3既有全UI分母**不反等新增扩展包**，否则形成循环。
所有新API/文件/命令为拟定，T-02/03使其存在后才运行。shared Rust渲染算法是engine实现，作者玩法/状态仍普通Auto，不能在host藏业务。保原M1 profile/Schema/hash/预算，新增支持用版本化扩展cap与独立metadata。

frontmatter为最终owner并集，不等整包依赖全部完成才做局部任务；**gate只认已审正式phase来源，不认WIP/分支reviewed**。最小缺口逐字段/操作交既有owner，必须保原合法输入/独立oracle，不许只为绕依赖做窄假样本。新Plan不反向成为985/A或UI-W1/2/3基础收据前置。

### 规范增量

| delta_id | add/modify/retire | docs/specs target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-ASSET-01 | add（拟议） | `docs/specs/auto-graphics/scene-assets-and-material-import.md`（新目标，当前无此能力Spec） | 交付时只沉淀本包实证支持域/接口/错误/资源/阶段与未交项，旧规范/源码锁保持 | 本包增量不冒全引擎/三端/旧产品 | AC-01..06 |
| SD-ASSET-02 | modify（交接，原owner后续沉淀） | `age-examples/docs/specs/auto-graphics/age-m2-acceptance.md`（AG031既定目标；本包只交来源，不跨仓写未来Spec） | 来源/原例/实际consumer/oracle/后端/平台逐项，未做端NOT_RUN/owner可追 | 防止AV阶段冒三端或产品总完成 | AC-03/06/07 |
| SD-ASSET-03 | add（拟议） | `auto-lang/docs/specs/ace-migration/age-scene-asset-av.md` | 沉淀已验证的资源声明、场景 leaf、capability、错误 span、checked AV 与宿主投影身份 | 共享语言侧和宿主侧独立可追 | AC-01/02/03/06 |

## 6. 测试设计

以下均为拟议，T-02/03建立实际入口、永久source/expected及负控后才执行。本包新增target `experimental/autographics-prototype/tests/plan100_asset.rs`（新路径），拟命令`cargo test --manifest-path experimental/autographics-prototype/Cargo.toml --test plan100_asset -- --test-threads=1`。另需driver作者链命名测试（同号测试文件，由T-04在原driver tests建立），GPU/窗口单实例，只跑新增/受影响完整职责文件与必要消费者；零根语言改动不跑语言全仓。共享ACE变化明确选`cargo t ace-source ace-syntax ace-av`及真实触面组，不把正式ace-perf加每次收尾，不反复跑全AG套件。原Windows/Linux/ignored/环境条件保留，未运行不充PASS。

| Case / work任务 | 输入/状态/真实入口 | 独立oracle与拒绝/恢复边界 |
|---|---|---|
| V-ASSET-GRAPH / T-03..T-06 | 自行构造最小合法GLB/.gltf闭包：两个node共享mesh、两个primitive/material、不同TRS | 独立预期节点/primitive/材质/依赖hash与world矩阵，源标签不丢 |
| V-ASSET-GPU / T-03..T-06 | 同mesh两实例，平移一实例/变材质引用、冷/暖导入 | 两ROI不同且上传计数证明immutable共享，不只看handle相同 |
| V-ASSET-ADMIT / T-03..T-06 | 截短buffer/越界accessor/count乘法溢出/坏索引/循环node/NaN矩阵 | 消费前具名拒，不OOM/不panic；合法边界邻例仍接受 |
| V-ASSET-CLOSURE / T-03..T-06 | 外链../越根/绝对路径/required压缩扩展/缺图片→精确修复 | 零越权读取/旧图保持，修复同入口真实导入；未支持不静默略过 |
| V-ASSET-RESTORE / T-03..T-06 | 资源内容改但名字不变、坏digest/旧generation、冷恢复 | 身份失效/重导入正确；下一次实际read仍正确，不用当前fallback代持久修复 |
| V-ASSET-LIFE / T-03..T-06 | 卸载一个实例/最后实例/外部pin，device epoch与20轮 | owner归属可核，最后pin释放后可回收；准确报告残留 |

### 旧成果到新Case的具体映射

| 原已存在路径 / 命名case | 本包消费/新增oracle |
|---|---|
| `experimental/autographics-prototype/tests/threed_contract.rs::glb_loads_frozen_mob_model_with_node_transform_baked`、`glb_failure_taxonomy_missing_and_corrupt` | 保旧baked模型及错误类；V-ASSET-GRAPH新增保留scene graph/subresource身份与共享mesh，不重做原GLB读取 |
| `tests/textured_models.rs::sampling_modes_srgb_and_material_factor_match_an_independent_cpu_oracle`、`staged_texture_candidates_share_uploads_and_drop_failed_owners_on_the_same_device`（同prototype根） | V-ASSET-GPU/CLOSURE/LIFE复用已有纹理/材质数据和staged事务，新增外部依赖闭包/候选场景身份 |
| `tests/asset_resources.rs::staged_same_device_last_pin_u16_boundary_and_aligned_actual_draw`（同根） | V-ASSET-RESTORE/LIFE保既有pin/device/索引语义，新增subresource共享和内容身份失效 |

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

实施前在可用的任务面板中按 T-01…T-07 跟踪 work 阶段任务。

| T / owner_stage | 前置 | 动作/交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 / work | 两仓授权、正式 M2A-08 | 核上游源、原 case 和支持域，冻结 SDK/ABI、Schema 与 typed AV 资源及投影字段，在同组 auto-lang 树实现并验证受检端口，登记两仓树和材料。 | AC-01 | [x] `age3d.scene-asset.v1`，ACE 定向用例 2/2，见 §9。 |
| T-02 / work | T-01实际接口齐 | 建立真实最长链最低负载/合法与非法近邻、独立CPU oracle及新测试目标；所定样本不可行先给反证needs_replan，不重做已交可行性研究。 | AC-01/02 | [x] 同源 GLB/glTF、CPU 矩阵与材质、源 span 及越域对照。 |
| T-03 / work | T-02 go/已冻结机制 | 在§4原模块实现§5公共增量、参数/格式/预算/owner准入；建永久fixtures，保持旧profile。 | AC-02/04 | [x] 两格式导入，闭包身份、准入和 per-device 共享路径。 |
| T-04 / work | T-03 及 T-01 同组 AV 端口已验 | 接普通Node Schema/自动binding/AV真实作者链及driver同号测试；创建运行入口/负控，真实改变源应改变结果，不写Rust业务。 | AC-02/03 | [x] checked AV、宿主身份实参、生产 surface 与 `age-scene-player`。 |
| T-05 / work | T-03/04 | 运行本包V全部合法/错误/资源/恢复/兼容与真实GPU/作者consumer，准确记录命令/数值/源/工具/排除/用时。 | AC-03/04 | [x] §9 各新增用例以及旧 GLB、PNG、u16 与 tilemap 正反例。 |
| T-06 / work | T-05 | 冻结cap版本/源资源/ABI/原例映射/独立oracle、AV正式交接与AC/A2R待交字段给981/1068/AG031，不为每端另立Plan。 | AC-01/03/04 | [x] §9 `IF-AGE-GFX-AV/ASSET` 候选，后端交接具名。 |
| T-07 / work | T-03..06完成 | 核本次全部受影响文件/必要consumer的冻结并集、health/格式/警告与SD候选；缺required不execution_done。 | AC-05 | [x] 两仓冻结基线、旧例相关文件与格式已核，合并固定组门待执行。 |
| T-08 / review | work全齐/停写冻结SHA | 同一唯一树独立重建全部AC/Case/资源/旧例/Spec/后延；needs_fix回work，phase总绿不替本包。 | AC-06 | [x] r2 双仓 final pass，固定组归合并。 |
| T-09 / merge | T-08 pass | 核正式来源/冻结门、沉淀已交AV与中立Spec、合入/归档，交AV能力包；AC/A2R仍具名待交，不签总三端。 | AC-07 | [x] 两仓 ff-only、canonical 验真、主源 GPU smoke 与归档。 |
| T-10 / merge | T-09 | 全输出/缓存/测试目录对账，摘要折Plan，清自有scope/树/分支（fresh wt-guard clean），更新登记；不删其他repo同号scope。 | AC-08 | [x] |

两仓各一棵实施树 `D:/autostack/.wt/ui-100/{auto-ui,auto-lang}`，两仓分支均为 `codex/plan-ui-100-dev`。若编译需要，`auto-down` 在同组只读 detached。按 owner 现规约解析正式 SDK 和兄弟依赖，禁止 junction/symlink。自有材料为 `D:/autostack/plan-artifacts/plan-100/{auto-ui,auto-lang}/`，merge 只清本计划登记的内容。

## 9. 复审记录

规划预检：编号/目录/元数据/0–10节/AC与Case映射/旧成果具体复用/Spec owner/阶段依赖和新增本地链接已静态核对；8新Plan共74任务，阶段DAG无环。四仓`git diff --check`文档检查通过；没有运行拟议测试命令，不能用本条替代未来独立产品复审。

2026-11-17 stage:new / PLAN-100 r1 / outcome:pass（可审阅的规划合同，不是实现/独立产品review PASS） / 当前0/10、drafting。source路径/原owner/最小接口/数据与类型/区分case/AC/任务/SD和阶段边界已列；所有拟新命令/fixture/API/模型验证未执行。next:未来明确实施指令且所用正式输入齐时按T-01执行；本轮不自动work、不派agent、不建树或目标。

2026-12-01 stage: work | plan_id: auto-ui/PLAN-100 | plan_revision: r1 | outcome: blocked | worktree_path: 未创建，尚无实施改动 | branch: 预定 `codex/plan-ui-100-dev` | base_commit: auto-ui 审计基线 `2332d5da` | code_commit: 无 | dependency_revisions: auto-lang `87319337fe`、M2A-08 `95c7fbad8` | task_ids: T-01（部分） | blockers: B-ASSET-AV | next_responsible_role: 共享 ACE 前门与 AV 端口生产方。

- 用户将实施顺序设为先完成 AutoUI 100–102。101 与 102 的 frontmatter 均以 100 正式 ASSET 为前置，另分别复用已归档的 080 和 034。
- M2A-08 与 099 双仓交付在各自 master 可达，043 已归档。原五个命名 GLB/纹理/资源用例已用 `git grep` 对到当前路径。其验证义务继续保留。
- 现 `age_resources.rs` 注册 `model3d.glb` 与 `Model3D`，`age_gfx.rs::is_host_symbol` 仍明确排除此符号。PLAN-1101 已记录该 GLB 输入在 AV 观察路径报 `lower.intrinsic`。099 的 `map2d.load` 提供了已交的受检身份与 typed 宿主接线先例。当前未找到 PLAN-100 的场景资产闭包、子资源及双实例投影的正式 ACE 端口。AutoUI 原 `authoring/assets.rs::preflight` 仍拒外置/数据 URI buffer，属于本计划原定实现面。
- 本轮为静态核查。产品构建、实机/GPU 验收和新增用例均未执行。T-01 未勾，0/10。

stage: goal | plan_id: PLAN-100 | plan_revision: r1 | round: 1 | from: work | to: user | status: executing | outcome: blocked | worktree: 未创建 | commit: AutoUI 审计基线 `2332d5da` | next: user

stage: goal | plan_id: PLAN-100 | plan_revision: r1 | round: 2 | from: user | to: user | status: executing | outcome: waiting | worktree: 未创建 | commit: AutoUI `2332d5da`、auto-lang `87319337fe` | next: user

stage: goal | plan_id: PLAN-100 | plan_revision: r1 | round: 3 | from: user | to: user | status: executing | outcome: blocked | worktree: 未创建 | commit: AutoUI `2332d5da`、auto-lang `87319337fe` | next: user

2026-12-01 stage: new | plan_id: PLAN-100 | plan_revision: r2 | outcome: pass | 用户授权 auto-lang 同组交付场景资产 AV 接口，影响 T-01/02/04、SD-ASSET-03，既定 AC 和原任务 ID 沿用 | next: work。

stage: goal | plan_id: PLAN-100 | plan_revision: r2 | round: 4 | from: new | to: work | status: executing | outcome: pass | worktree: 待创建 | commit: 无 | next: work

2026-12-01 stage: work | PLAN-100 r2 | T-01 子任务通过 | AutoUI 基线 `2332d5dacddd14e3a4ad27a77f6c4eb4d66ddc4c`；auto-lang 基线 `f8d97404d6bfd7c0fab30a1aea63edc0f7d131e2`，受检端口 `f0b702056f`、实际 AV 字符串选择 `da305e4645`；auto-down 只读 `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`。实际树 `D:/autostack/.wt/ui-100/{auto-ui,auto-lang,auto-down}`，两仓开发分支 `codex/plan-ui-100-dev`。已登记本计划材料 `D:/autostack/plan-artifacts/plan-100/{auto-ui,auto-lang}/`。

- 冻结 `age3d.scene-asset.v1`、`scene3d.load(Str) -> SceneAsset` 与宿主符号 `age.scene3d.load.v1`。视图叶 `model3d` 的新属性为受检 `asset`、非空 `instance` 字符串和可选三分量 `position`，保留资源路径与选择标签原模块 span，原 `model:` 继续使用 `Model3D`。Prototype 锁定 gltf 1.4.1、Iced 0.14.0、wgpu 27.0.1，旧 GLB/纹理/资源五个原用例路径已定位。
- `cargo test --offline --locked -p ace-av --test conformance plan100_scene_asset:: -j 4 -- --test-threads=1` 通过 2/2，1812 过滤，编译 9.50s、测试阶段 0.06s。冻结二进制分别精确重放，核查导入来源、选择标签与独立偏移 2.4052232s，核查错资源、退出面、选择/偏移错误和 capability 0.1090309s（均含进程启动）。PLAN-099 同二进制 AV 回归 2/2、0.10s。SDK `prepare_sdk.py --verify-only` 通过 675 基座与 1866 overlay 文件、17 本地包。AutoUI 产品和 GPU 验收另见后续记录。

2026-12-01 stage: work | PLAN-100 r2 | outcome: pass | T-01…T-07 | 冻结 AutoUI `bf82761c1a2befef781cef41d8b7e4254931c175`，基线 `95b5dd93f5aed8b9235d3e60e018a70157ac74a0`；auto-lang `8ec56cb9a6d3f970ad0cd69fad2e2f9976c75b84`，基线 `83e7747037385f2bfeaf2e43dcb4922594f578ee`；两仓同组 `codex/plan-ui-100-dev`，auto-down 仍只读 `456c86ac` | next: review。

- `IF-AGE-GFX-AV/ASSET` 候选。输入在 driver `tests/fixtures_plan100/`，`main.at` SHA-256 `ae0d25fc…`，`resources.at` `f2ba6680…`，`room.gltf` `487fd001…`，`room.glb` `c6570634…`。共享 Schema → 名义端口验证 → AV 标签／独立位置函数及宿主构造调用 → confined GLB/glTF → SurfaceRuntime 3D draw → GPU 回读。SDK manifest `3939ee0a596dd7a00a540612fbd279ee1110658c0cfead7c743bac64d9efb143`，675 基座、1868 overlay 和 17 包复核通过。供应方 rebase `9fd799408a→8ec56cb9a6` 仅主线 Plan 簿记，range-diff 三条 `=`，overlay 输入字节清单相同。AutoUI rebase `fe2f94d2→bf82761c` 只接 PLAN-1074 根 runtime，range-diff `=`，验证目录内容未变。AC/A2R 待实际后端消费；981/1068 可用同一源和本收据，AG031 仍需三端及联合用例。
- V-ASSET-GRAPH/CLOSURE/ADMIT。两种原字节载入，三节点、两个具名材质、两个 mesh-local primitive、两实例独立 TRS 与三条外链摘要。两种正例对照截断、越界、accessor 溢出、错误索引、坏矩阵、循环、越根／绝对／网络文本、缺 PNG、required 压缩、skin、morph、动画和 buffer 预算。路径错误保留资源模块范围。旧平色 GLB baked、贴图和 u16 行为同步重放。
- V-ASSET-GPU/RESTORE/LIFE。源改一实例的 AV Float 及替换材质引用均达到独立 GPU 像素；四个 draw 实例仅两个 mesh 上传、一个纹理上传，热更新几何和 PNG 写入计数不增。原路径改依赖字节形成新闭包，坏持久摘要拒绝，修复后实际冷读正确。旧代与放弃候选、缺件热编辑均保旧，移除最后实例后 cache 归零，外部 pin 是唯一持有者并可释放，第二 view 拒绝关闭会保当前 view，20 轮同设备真实渲染与清理全部通过。原型另以索引 65536 实际绘制并拒绝异设备 epoch。
- 构建和运行。`cargo test --offline --locked -p ace-av --test conformance --no-run -j 4` 40.88s；精确执行新增 2/2、tilemap AV 2/2。driver `cargo test --locked --offline -j 4 --test plan100_asset --test plan099_map --no-run` 40.92s；新增 6/6，旧 tilemap 4/4（含 native GPU 窗口，进程 7.8271146s）。prototype `cargo test --offline --locked --test plan100_asset --test threed_contract --test textured_models --test asset_resources -j 4 -- --test-threads=1`，增量准备 1.60s；旧用例三文件 1/1、10/10、4/4，测试 2.52s、0.01s、4.13s。最终新 prototype 测例含异设备对照，单测准备 5.80s。Windows 执行，Linux 与全 AG 里程碑组未执行。过程中关闭用例捕获 mounted/viewed 错误，改成 graph 事务再回放；旧 asset_resources 测试为已有 Scene3dContent 补 `hud_overlay: None` 后保原断言执行。`rustfmt --check` 针对新 Rust 文件与 GLB reader、两仓 `git diff --check` 干净，改动位置无新增编译 warning。
- 产品 smoke `age-scene-player tests/fixtures_plan100 <plan-artifacts>/asset-demo.png` 成功，480×320，1.7566993s，PNG SHA-256 `52db740600757e45b5a7d0f2c2f696e4e0cd756627a40741861c938388aaaba7`。原始证据位于 plan-artifacts，最终合入门须按最新冻结基线核对。

| 新用例与实际行为 | 单例进程 wall，含 setup/cleanup |
|---|---:|
| ACE 受检标签原 span、AV 分量与源移位 | 0.0628335s |
| ACE 错端口、未授权、错误出口／标签／元组 | 0.0539796s |
| driver 结构／路径准入和修复近邻 | 0.170912s |
| driver GPU 各 ROI、共享上传、源换材质、旧代与坏编辑恢复 | 1.3076514s |
| driver GLB/glTF 图、材质、闭包与独立 CPU 真值 | 0.0744128s |
| driver 受检 AV 调宿主返回摘要与长度、同会话缺件拒绝 | 0.1626177s |
| driver 持久摘要、依赖变更和冷读修复 | 0.0872502s |
| driver 最后一 pin、关闭拒绝重试和 20 轮渲染清理 | 1.5038141s |
| prototype 全宽 u32 真实绘制、镜像 winding、异设备 epoch | 1.3349028s |

stage: goal | plan_id: PLAN-100 | plan_revision: r2 | round: 5 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-100` | commit: AutoUI `bf82761c`、auto-lang `8ec56cb9a6` | next: review

2026-12-01 stage: review | scope: final | PLAN-100 r2 | outcome: pass | reviewer: Codex 在同一会话停写后从两个冻结树、受检源和运行产物重建，无另派 reviewer | worktrees: `D:/autostack/.wt/ui-100/{auto-ui,auto-lang}`、`codex/plan-ui-100-dev` | reviewed: AutoUI `bf82761c1a2befef781cef41d8b7e4254931c175`、auto-lang `8ec56cb9a6d3f970ad0cd69fad2e2f9976c75b84` | bases: `95b5dd93`、`83e7747037` | auto-down `456c86ac` | next: merge。

| AC | 复审结论与实际证据 |
|---|---|
| AC-01 | PASS。M2A-08 `95c7fbad8` 主线收据、归档 UI043 和 981/1075 基础可达。核 `scene3d.load` 路径来源、端口名与作者输入；独立 AV 标签／三分量位置与模块 span 断言实际执行。SDK 的 1868 字节条目回绑语言 HEAD。 |
| AC-02 | PASS。审阅两个受检 `model3d` 行经共同 binder、AV 字符串与 Float 观察、宿主加载到 SurfaceRuntime。两个数据格式都从原 source 导入，共享网格跨不同世界矩阵，材质引用、镜像与 full-width u32 由真实 GPU 消费。 |
| AC-03 | PASS。对照闭包读、源跨度、CPU 候选和 GPU staged store 边界。临时复制正式源，先渲染 480×320，再以 `instance: "absent"` 和已实际存在的越根 PNG `../../green.png` 分别走同一产品入口。均退出 1，分别报告 `app::main @245..253` 与 `app::resources @24..42`，持久输出未改。修复后 GPU PNG 获同一哈希 `52db7406…`。四次进程含启动 3.9376376s，无新增永久用例。复用 §9 已定量的冷恢复、过时、pin 和 20 轮证据。临时新建 junction 的额外探针被执行策略拦截；已查同一 `assets::regular_path` 在本路径和既有外链 PNG 路径复用，祖先 reparse 检查在读取前运行。 |
| AC-04 | PASS。检查 legacy `preflight_static(false)`、GLB baked reader、旧纹理和 u16 路径。已有 prototype 15 例和 tilemap driver/AV 6 例冻结证据有效，无跨格式或资源 owner 转嫁。AC、A2R 和 AG031 联合消费挂原阶段。 |
| AC-05 | PASS。逐个断言检查 9 个新测试的准备、耗时与限制，均低于 10s；新增测试无编译子进程。两仓 diff check、可格式化新文件、SDK 成员及产物源锚点已核，未发现新增警告与临时写入。 |
| AC-06 | PASS。review 在同一唯一树，未改源码，已核来源错配、已知边界、旧承诺和 SD-ASSET-01/02/03。AutoUI Spec SHA-256 `b1b437e31f6234ea4ae50b4c3b5372f7d6af1ffbb43bdf973d4dac853fb6e204`，auto-lang Spec `5bce8a445756f6d431c2aa99fed121871b2c9a5bc1af39e66c18d5e0b37b98d8`（核工作树）。 |

复审无实现发现。合并待跑基于同一内容冻结的 `ace-source ace-syntax ace-av` debug 准备及完整固定组（select-only config SHA-256 `527079427bf0f07162fa7354813101e32f78c4fd64fa40647e0a37dbe4e5f801`），再做来源验真、两仓快进、归档及 guard 清理。主检出的 PLAN-1074 相关根 `Cargo.lock` 与其他变更范围独立，保留并在合并时重新对账。

stage: goal | plan_id: PLAN-100 | plan_revision: r2 | round: 6 | from: review | to: merge | status: reviewed | outcome: pass | worktree: `D:/autostack/.wt/ui-100` | commit: AutoUI `bf82761c`、auto-lang `8ec56cb9a6` | next: merge

2026-12-01 stage: merge | PLAN-100 r2 | checkpoint: prepared（固定组待跑）。auto-lang `8ec56cb9a6→efd8da0a5ccc4b4551fb3a5ded0a2fccdd9da6e5`，基线 `7561e2a987`，受测源码/工具/配置过渡无差异，range-diff 三条 `=`。AutoUI `bf82761c→eb74f061`、导航补丁 `b103561b→01e35403`，基线 `70b35a04`，PLAN-1074 根锁已由原计划提交。配送候选 AutoUI `d5d0e51be51da368c6357129df55724866a48383` 增加仅 SDK source stamp 的子提交，1868 项内容哈希完全相同，`prepare_sdk.py --verify-only` 已过。manifest SHA-256 `a4003f6046b538e1905a15a73ca05f43d6db69a61122f3654b19c7bae67a7c64`。规范两文档字节不变。额外以正式 `age-scene-player` 把同项目资源换为内嵌 PNG 的 GLB，实机输出原 480×320 像素帧同哈希，1.3562717s。

2026-12-01 stage: merge | fixed-group gate `efd8da0a5c`、Windows x86_64 rustc 1.98.0 `88d9e12ae`、debug source-state `9181929f6bb852a698d64d5eaee0e11808b2c8462d6d53fa99d431c7e7957fc4`。占用等待见其他会话 PID 与阶段（1147 provider、1177 `ace-source/ace-native/ace-lowering/ace-av`、1142 AAC 准备），与本计时分列。`cargo build --offline --locked -p ace-abi --bin prepare-av-providers` 46.5948718s，执行调试版 staging 工具 21.9049812s，确备 f0_text、py、parity1093_c。`cargo t ace-source ace-syntax ace-av --prepare-only --debug-tools` 543.5672994s；同源 `--run-prepared` 首跑 123.8063232s、原退出 1，保留以下原始统计和判定：

| 固定组 | 首跑实际 | Nextest 测试墙钟 | 核定 |
|---|---|---:|---|
| `ace-source` | 1204 执行，1199 通过，5 失败；1 排除 | 11.984s | 5 项在未含本包的主线 `7465f615c9` 相同断言重现：package 私有路径诊断、legacy list 默认类型、1072 未类型化 scalar、981 两个 grammar hash。 |
| `ace-syntax` | 170 执行全过；3 排除 | 2.260s | PASS。 |
| `ace-av` | 2004 执行，1999 通过，5 失败；33 排除 | 98.646s | 3 项在主线相同断言重现：1100/1101 原语法具名拒与 981 chart 的 handler record shape。两项 1064 KV/ZIP 首跑 `ExecutionWall`，原 AV 归档与工具、同输入串行重放 2/2 PASS。 |

主线定向 `cargo nextest run` 对五个源码/三个 AV 用例分别墙钟 4.0833656s、43.3040581s（后者含准备），相同失败 8/8。期间主线 `7465f615c9→ac220088cd` 发生纯计划簿记，编译器、工具、stdlib 和测试配置 diff 为空。原归档 `nextest --archive-file ... --test-threads 1` 定向回放 KV/ZIP 用时 11.192s 与 6.345s，2/2、过程 21.0032418s（两者为已有用例）。八个主线红保留原断言与归原语法/包/事件 owner，目标门以同输入基线＋串行重放确认无本包新增失败。Linux/性能及既定 ignored 类照原固定配置排除。

合入前吸收 AutoLang `29f8706704`。来向为 1142 的 AAC 域实验与 1177 的 record `clone()` 专用分支、原生 `SlotRep::Agg` 处理和用例，未改本包 resolver 的 capability/端口登记、AV 标签/偏移观察或固定组配置。两处 AAC `.at` 来源在本包消费与固定组的 Rust 源无引用。`efd8da0a5c→0160b381bbf2f11ddeb48d2cb8a7ecf7342a2220` range-diff 三条 `=`。受影响交界复审补验 `cargo nextest run --offline --locked -p ace-core -p ace-av --test conformance --test-threads 1 -E …` 14/14（100 两条、099 五条、1177 七条，运行 0.849s、过程 105.8478412s）。AutoUI pin `5a55c9abd85877f9602ba034b75f0dbdb4e44c97`，清单 SHA-256 `ae16da2a9b00a597eaa18c04f7aba66e48e3ddb1afbdf9c183971016d6ef7f78`，675 基座、1869 overlay、17 本地包。driver `cargo test --locked --offline --test plan100_asset --test plan099_map -j 4 -- --test-threads=1` 重新通过 6/6 场景资产＋4/4 tilemap（构建 30.12s，各套测试 2.19s／28.25s，过程 80.7589792s）。原语法组、已冻结 AV/源码其余证据按未受此专用分支变更的读集复用。

2026-12-01 stage: merge | PLAN-100 r2 | checkpoints: landed、canonical_verified、archive commit stage | auto-lang `29f8706704→0160b381bbf2f11ddeb48d2cb8a7ecf7342a2220`，AutoUI `70b35a04→5a55c9abd85877f9602ba034b75f0dbdb4e44c97`，生产方先落主，两仓 `git merge --ff-only` 且落主 tip 一致，本包交付区间没有 merge commit。

- AutoUI `docs/specs/auto-graphics/scene-assets-and-material-import.md` blob `a1c71bb6650a63880cb62bd2533868b89d1dafc9`、SHA-256 `b1b437e31f6234ea4ae50b4c3b5372f7d6af1ffbb43bdf973d4dac853fb6e204`。auto-lang `docs/specs/ace-migration/age-scene-asset-av.md` blob `bb25845cde1657ce4ca543161a3cbd8e5fd0dc1e`、SHA-256 `5bce8a445756f6d431c2aa99fed121871b2c9a5bc1af39e66c18d5e0b37b98d8`。两份规范均在各自交付提交与主检出核一致。
- 过落地门后，用绑定的调试 `age-scene-player` 读取主检出的 `tests/fixtures_plan100` 正式输入，实机 480×320 PNG，1.230572s，SHA-256 `52db740600757e45b5a7d0f2c2f696e4e0cd756627a40741861c938388aaaba7`。主检出当前无发布版 `age-scene-player.exe`，本次交付为源码与调试验证。交付来源为本包 AV 和共同引擎，AC、A2R 与 AG031 联合门按前置收据消费。
- 归档 `docs/plans/archived/100-age-m2-scene-assets-and-material-import.md`，`completion_kind: delivered`。设计导航与计划 README 指向同一归档目标。T-10 保持待清理直到实际完成。README 同文件已有其他计划编辑，归档提交只纳入计划 100 行的路径与状态。

2026-12-01 stage: merge | checkpoint: archived `7692defd49e931d6bf705b8a55fdca97ae797225`。实际归档、导航和 9/10（仅 T-10 待办）已检。清理盘点：登记的 `plan-100/auto-lang` 5412 文件、322441296 bytes（临时 fixed-group、目标平台 provider 与诊断）；`plan-100/auto-ui` 1886 文件、35070724 bytes（临时 SDK overlay、产品画面和日志）。两目录在同一登记 scope 下，零 reparse、无本计划活动进程。构建输出随 `ui-100` 实施树处理：driver `.sdk-source` 和调试 target、ACE `experimental/ace/target` 与根 `target`；只读 auto-down 为同组依赖。原始证据的结论已折入本节，无具名保留件。

2026-12-01 stage: merge | checkpoint: cleaned。AutoUI、auto-lang 与只读 auto-down 工作树均经 fresh `wt-guard` 核为 clean 后移除。两仓 `codex/plan-ui-100-dev` 分支与 `D:/autostack/.wt/ui-100` 已清理。已登记的 `D:/autostack/plan-artifacts/plan-100`（7298 文件、357512020 bytes）移入 Windows 回收站，原路径核实不存在，保留登记项更新为 `deleted-at-merge`。源码与调试验收收据已归档，T-01 至 T-10 全部完成。

stage: goal | plan_id: PLAN-100 | plan_revision: r2 | round: 7 | from: merge | to: done | status: archived | outcome: pass | worktree: cleaned | commit: AutoUI `5a55c9abd85877f9602ba034b75f0dbdb4e44c97`、auto-lang `0160b381bbf2f11ddeb48d2cb8a7ecf7342a2220` | next: done

## 10. 待澄清事项

不再把本包增量统称“待后继立项”；责任已由本合同明确。T-01只核实际源漂移/具体适配/版本与等价实现，T-02所需机制不能支撑最低合法样本时给真实反证needs_replan，不缩源/oracle或偷偷回旧引擎。共享语言/ABI公共支持改变须沿原owner设计/版本交接。规划不是实施授权；缺正式接口/工具/平台/真实模型时具名阻塞，不要求本轮用户重复确认已定产品方向。

**B-ASSET-AV 已由 r2 解除范围阻塞。** T-01 在同组 auto-lang 树产出并验证共同 Schema、资源身份与 typed AV→GPU 宿主端口，T-02 验最低合法负载。101/102 在 100 正式交付后各自核所用接口。
