---
plan_id: PLAN-102
status: archived
completion_kind: delivered
feature_name: AGE M2动画播放状态与片段过渡AV扩展
author: [Codex]
created_at: 2026-11-17
updated_at: 2026-12-01
plan_revision: 2
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-034, auto-ui/PLAN-100, auto-lang/PLAN-985, auto-lang/PLAN-981]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/transform-clips-and-state-transitions.md]
touched_goals: [GOAL-008]
---

# PLAN-102：AGE M2动画播放状态与片段过渡AV扩展

## 0. 变更摘要

2026-11-17首版执行合同，drafting/0完成。仅规划；没有创建实现树/代码/测试/素材/构建/窗口、运行网络模型、派agent、合入或签章。可复用TRS动画clip导入/采样、同一时钟下play/pause/seek/loop与两clip切换/交叉淡化；状态选择来自普通Auto业务。

2026-12-01 r2 纳入 AutoLang 最小 LANGUAGE/SESSION 生产者，以同组两仓实现和复审。产品范围与 AC 保持原定义。

## 1. 目标

可复用TRS动画clip导入/采样、同一时钟下play/pause/seek/loop与两clip切换/交叉淡化；状态选择来自普通Auto业务。

非目标：骨骼蒙皮、IK、morph、ragdoll、完整物理/动画编辑器、glTF CUBICSPLINE；既有支持域不删除，未支持资源显式拒绝。

## 2. 架构方案

普通Auto Node源/资源→共同Schema/CST原span→共享类型/唯一verify→实际AV→同一Rust/FFI中立宿主→真实GPU/产品结果。Forge的编辑/Agent仅是该链的消费者，不复制语言或引擎。已有手工原型/旧SDK只作按身份限定的参考，不冒新链。

## 3. 技术栈

复用现ACE/AutoUI/Iced/wgpu与owner锁文件；MeshStore/SpriteStore/资源及既有driver，不指定未经核的最新版本。不新增平行renderer/parser/测试runner；实际依赖版本由T-01基于正式源码/SDK身份冻结。所有拟新模块/目标由work任务建立，本次均未创建。

## 4. 需求分析与背景调查

2026-12-01 执行授权：用户通过 `/goal 完成计划102` 启动本合同，授权计划范围内的执行、独立复审、修复、合入和清理。T-01 先核正式来源及所需最小接口；本轮的跨仓缺口和处理决定见 §10。

2026-12-01 用户追加授权沿用 PLAN-100/101 的双仓方式。AutoLang 生产本计划消费的最小 LANGUAGE/SESSION 扩展。AutoUI 消费冻结后的生产方；两仓同组工作、复审和合并，落主时先生产者后消费者。无新增预算或验收范围。

授权：用户本轮要求统一AGE M2三线strategy/设计、细化引擎首批后扩展、新版AutoForge架构和首批执行计划；复用研究/计划、不重复立项，**仅规划、不启动实施**。本包只承接下列现有owner未覆盖的增量；旧归档计划与M1签章不重开，现有在途进度/暂停不由本合同恢复。

取材基线：auto-lang `c2c77d80e355622acab97791726218a647c4746f`；auto-ui `2f42d6613c6b1d0f24f7bd5679979ae42601d0aa`；age-examples `ea0fc594b2c85620c75b570cda370c31e18b10f0`；auto-forge `e4feb73da57025584763cd9ed36c4caeab98d88c`。取材只证明文件/接口当前存在，不是已跑新能力。已读topdown2d-feasibility、node-editor-projects与node3d-directional-light-and-shadow现规范；本包新增支持不是已交声明。

复用/去重：UI006已交通用节点TRS采样/准入、UI034原clip/phase/yaw作者接口；新包只加播放状态/两clip过渡与ACE接面。UI006/022/034已交朝向/精灵帧/BobAnimation与查询/角色服务；不重复第一波碰撞或把固定bob样本叫通用动画。

实际来源路径：`experimental/autographics-prototype/src/render3d/anim.rs`；`experimental/autographics-prototype/src/assets/node_animation.rs`；`experimental/autographics-auto-driver/src/age_session.rs`。本包不信任旧snapshot自报PASS；T-01核source/hash/Schema/SDK/平台与原case，实际漂移后只失效相关证据。

## 5. 详细设计

现`assets/node_animation.rs::Animation::{preflight,from_parts,sample}`已支持有界通用TRS、LINEAR/STEP、层级、严格key准入、短弧插值及loop采样；这部分是复用基础，不能重写/重立项。`render3d/anim.rs`旧固定bob只是另一旧示例，不能据此声称现仓没有一般采样器。

本包拟新增`PlaybackState{clip_id,time,rate,paused,looping}`、`Transition{from,to,elapsed,duration}`及原动画owner的姿态混合/同Tick提交层。采样仍调用现Animation；统一world Tick推进一次，与render Frame/view数无关。rate∈[0,4]，seek/pause/loop边界和两clip过渡具名定义；TRS混合=translation/scale线性、rotation短弧slerp后层级组合，不线性混合矩阵。transition duration=0直接切换；>0按clamp(elapsed/duration,0,1)，两个输入pose在同一Tick采样，禁止每view推进。

独立最小样本：clipA x0→10/1s，t=.25为2.5；clipB x10→20/1s，同t为12.5，weight=.5混合得7.5。暂停不推进，seek后结果同独立oracle；不同实例不串状态。保现128nodes/16clips/128channels/8192samples及cpu_bytes预检的已交准入域，不抬额或重写GLB轨道loader；unsupported skin/IK/morph/cubic仍原分类。

正式普通 Node 面为 `view-3d` 下的 `model3d` 资产行，复用 `asset: character` 及 `instance: "actor"`。`clip` 为实际 AV 文本，`playing` / `looping` 为 bool，`rate` / `fade` 为 Float，`seek` / `seek_serial` 分别为 Float/i32 并成对声明。目标改变时按 `fade` 启动交叉淡化。实例首次见到或更改 seek 编号才定位。世界宿主显式提供 tick 和 step。`age3d.transform-clips.v1` 与资产闭包 v2 负责准入，既有静态资产配置 v1 保持原合同。原源状态改变经 AV 实际驱动 GPU；坏轨道、过渡、资源和旧代候选保留已发布画面。下一次有效更新或重开可恢复。

### 阶段、最小前置与交付责任

新产品实现取 M2A-08 正式收据和已交 981/980 的公共 AV、Schema、组件事件及资源基础。AutoLang 同组生产者补本包实际使用的受检 clip 字段和 AV 会话投影，AutoUI 在开发与复审中消费冻结的同组生产者，发布前核生产者已先落主。现有 981/980 基础通过原接口复用。T-02 沿 PLAN-100/101 已交的 `model3d` 资产行、CST 原跨度和逐实例值函数试通最小链，确定最终作者拼写和资产配置。载入与时钟受宿主独立检查，失败保留上次会话和 GPU 结果。
本Plan交**中立公共实现＋AV作者产品切片**，本包完整AV验收通过后即可独立review/落主/归档清树；不每次开发构建A2R。其同源AC证据由1068/T-04＋981 FUSION/LANGUAGE的所用AC域格在UI-W2-AC后接；A2R由981 RUST/FUSION＋980 B-RUST在UI-W3-A2R后接，生成物真实rustc，缺口仍回实际能力owner。AG031扩展行最终收三端，不能把本包归档冒三端已交。UI-W1/2/3既有全UI分母**不反等新增扩展包**，否则形成循环。
所有新API/文件/命令为拟定，T-02/03使其存在后才运行。shared Rust渲染算法是engine实现，作者玩法/状态仍普通Auto，不能在host藏业务。保原M1 profile/Schema/hash/预算，新增支持用版本化扩展cap与独立metadata。

frontmatter为最终owner并集，不等整包依赖全部完成才做局部任务；**gate只认已审正式phase来源，不认WIP/分支reviewed**。最小缺口逐字段/操作交既有owner，必须保原合法输入/独立oracle，不许只为绕依赖做窄假样本。新Plan不反向成为985/A或UI-W1/2/3基础收据前置。

### 规范增量

| delta_id | add/modify/retire | docs/specs target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-CLIP-01 | add（拟议） | `docs/specs/auto-graphics/transform-clips-and-state-transitions.md`（新目标，当前无此能力Spec） | 交付时只沉淀本包实证支持域/接口/错误/资源/阶段与未交项，旧规范/源码锁保持 | 本包增量不冒全引擎/三端/旧产品 | AC-01..06 |
| SD-CLIP-02 | modify（交接，原owner后续沉淀） | `age-examples/docs/specs/auto-graphics/age-m2-acceptance.md`（AG031既定目标；本包只交来源） | 来源/原例/实际consumer/oracle/后端/平台逐项，未做端NOT_RUN/owner可追 | 防止AV阶段冒三端或产品总完成 | AC-03/06/07 |
| SD-CLIP-03 | add（AutoLang） | `docs/specs/ace-migration/age-transform-clips-av.md` | 记录实际受检字段、类型、跨度和 AV 逐实例投影；GPU 资源与时钟域由 AutoUI 规范记录 | 约束共同前门与消费接口 | AC-01..03/06/07 |

## 6. 测试设计

以下均为拟议，T-02/03建立实际入口、永久source/expected及负控后才执行。本包新增target `experimental/autographics-prototype/tests/plan102_clip.rs`（新路径），拟命令`cargo test --manifest-path experimental/autographics-prototype/Cargo.toml --test plan102_clip -- --test-threads=1`。另需driver作者链命名测试（同号测试文件，由T-04在原driver tests建立），GPU/窗口单实例，只跑新增/受影响完整职责文件与必要消费者；零根语言改动不跑语言全仓。共享ACE变化明确选`cargo t ace-source ace-syntax ace-av`及真实触面组，不把正式ace-perf加每次收尾，不反复跑全AG套件。原Windows/Linux/ignored/环境条件保留，未运行不充PASS。

| Case / work任务 | 输入/状态/真实入口 | 独立oracle与拒绝/恢复边界 |
|---|---|---|
| V-CLIP-SAMPLE / T-03..T-06 | x线性0→10、STEP、rot q/-q、非均匀scale | 上述解析采样2.5/7.5与独立quaternion/矩阵oracle，GPU姿态一致 |
| V-CLIP-CLOCK / T-03..T-06 | 单/双view、pause/step/seek/loop边界、两实例不同state | 一个world Tick一次推进，不串实例、不随FPS变化 |
| V-CLIP-SOURCE / T-03..T-06 | 普通Auto切Idle/Move与rate、改源后pose/轨迹变化 | 行为确在AV，删state绑定或固定Rustclip应红 |
| V-CLIP-IMPORT / T-03..T-06 | 重复时间/NaN/越界target/零quat/skin/cubic | 具名拒绝与合法近邻；不把静态导入PASS当动画支持 |
| V-CLIP-RECOVER / T-03..T-06 | 播放中坏clip更新/卸载/旧代late→修复/重开 | last-good pose/owner不被失败污染，下一次实际read/sample仍好 |
| V-CLIP-COMPAT / T-03..T-06 | 复用UI034/BobAnimation及22帧动画原例 | 原源/原oracle保持，必要受影响case跑，不重跑全M1 |

### 旧成果到新Case的具体映射

| 原已存在路径 / 命名case | 本包消费/新增oracle |
|---|---|
| `experimental/autographics-prototype/tests/node_animation.rs::independent_slerp_hierarchy_step_shortest_arc_and_phase_boundaries` | 已有通用TRS/LINEAR/STEP/短弧/loop边界采样直接复用；V-CLIP-SAMPLE只补新状态/混合consumer，不另写采样器 |
| 同文件`malformed_tracks_and_unsupported_modes_are_classified_before_sampling`、`preflight_and_retention_agree_and_large_finite_linear_endpoints_do_not_overflow` | 继承原准入/预算/数值稳定性；V-CLIP-IMPORT/RECOVER新增状态发布与过渡/旧代回调 |
| 同文件`fixed_character_all_four_clips_keep_original_hierarchy_and_move_nodes` | 保现模型/4clips结果；V-CLIP-CLOCK/SOURCE新增Node播放状态、双view只推进一次、pause/seek/transition真实GPU |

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
| T-01 / work | 明确实施及双仓授权 | 核正式 M2A-08、公共 AV Schema/host、既有资产/原 case/准入域/资源版本，定位最小生产接口，登记两仓唯一工作树和材料。 | AC-01 | [x] M2A-08 与两仓基线见 §9。 |
| T-02 / work | T-01 正式基础及路径齐 | 建立同组最小生产接口的真实最长链、合法与非法近邻、独立 CPU oracle 及新测试目标；所定样本不可行先给反证 needs_replan。 | AC-01/02 | [x] AV→GPU 解析样本及反控通过。 |
| T-03 / work | T-02 go/已冻结机制 | 在§4原模块实现§5公共增量、参数/格式/预算/owner准入；建永久fixtures，保持旧profile。 | AC-02/04 | [x] 公共 TRS 局部混合、预算和 v2 导入已核。 |
| T-04 / work | T-03 及同组生产者受检接口冻结 | 接普通 Node Schema/自动 binding/AV 真实作者链及 driver 同号测试；创建运行入口和负控，真实改变源应改变结果。 | AC-02/03 | [x] 两个 AV 实例、真实事件和改源 GPU 轨迹，见 §9。 |
| T-05 / work | T-03/04 | 运行本包V全部合法/错误/资源/恢复/兼容与真实GPU/作者consumer，准确记录命令/数值/源/工具/排除/用时。 | AC-03/04 | [x] 测试模块、数量及实测时长见 §9。 |
| T-06 / work | T-05 | 冻结cap版本/源资源/ABI/原例映射/独立oracle、AV正式交接与AC/A2R待交字段给981/1068/AG031，不为每端另立Plan。 | AC-01/03/04 | [x] IF-AGE-GFX-AV/CLIP 候选及后端边界见 §9。 |
| T-07 / work | T-03..06完成 | 核本次全部受影响文件/必要consumer的冻结并集、health/格式/警告与SD候选；缺required不execution_done。 | AC-05 | [x] 两仓冻结 SHA、锁/格式、直接消费者及已知排除核对。 |
| T-08 / review | work全齐/停写冻结SHA | 同一唯一树独立重建全部AC/Case/资源/旧例/Spec/后延；needs_fix回work，phase总绿不替本包。 | AC-06 | [x] 两仓冻结复审、正反控和规范见 §9。 |
| T-09 / merge | T-08 pass | 核正式来源/冻结门、沉淀已交AV与中立Spec、合入/归档，交AV能力包；AC/A2R仍具名待交，不签总三端。 | AC-07 | [x] 两仓主线、规范、固定组与真实落主 GPU 结果见 §9。 |
| T-10 / merge | T-09 | 全输出/缓存/测试目录对账，摘要折Plan，清自有scope/树/分支（fresh wt-guard clean），更新登记；不删其他repo同号scope。 | AC-08 | [x] 双仓工作树、分支及自有材料已清理，登记已回读。 |

唯一工作树为 `D:/autostack/.wt/ui-102/auto-ui` 和 `D:/autostack/.wt/ui-102/auto-lang`，两仓分支均为 `codex/plan-ui-102-dev`。同组 SDK 按 owner 现规约解析，禁止 junction/symlink。材料使用 `D:/autostack/plan-artifacts/plan-102/` 下独立的 `auto-ui`、`auto-lang` 两个范围。

## 9. 复审记录

规划预检：编号/目录/元数据/0–10节/AC与Case映射/旧成果具体复用/Spec owner/阶段依赖和新增本地链接已静态核对；8新Plan共74任务，阶段DAG无环。四仓`git diff --check`文档检查通过；没有运行拟议测试命令，不能用本条替代未来独立产品复审。

2026-11-17 stage:new / PLAN-102 r1 / outcome:pass（可审阅的规划合同，不是实现/独立产品review PASS） / 当前0/10、drafting。source路径/原owner/最小接口/数据与类型/区分case/AC/任务/SD和阶段边界已列；所有拟新命令/fixture/API/模型验证未执行。next:未来明确实施指令且所用正式输入齐时按T-01执行；本轮不自动work、不派agent、不建树或目标。

2026-12-01 stage: work | plan_id: PLAN-102 | plan_revision: r1 | outcome: blocked | worktree_path: 尚未创建 | branch: 预定 `codex/plan-ui-102-dev` | base_commit: AutoUI `bd15eac12bec64e02e7dc6efb53c755b1886297c` | code_commit: 无 | dependency_revisions: AutoLang `06d8bf82229805d5672fb01360494b6f6e813f41`；M2A-08 `95c7fbad85`；AutoUI 静态资产 SDK `5a55c9ab`、PBR AV `99dabd22` | task_ids: T-01（部分核对，0/10） | blockers: B-CLIP-AV | next_responsible_role: ACE LANGUAGE/SESSION 接口责任方，或双仓范围授权后的本计划执行者。

- `git -C D:/autostack/auto-lang branch --contains 95c7fbad8 --list master` 确认 M2A-08 在主线。AutoUI driver SDK `sdk/overlay/overlay.json` 绑定 `06d8bf8222`，SHA-256 `25508f2107c531f3792a62bf0669b4342ba1587ab74538a15469e91c68435781`。981 r22 将 AGE 产品公共 LANGUAGE/SESSION 格交 1075；1075 已归档，其 §5 保留公共接线并将 CLIP 的 AV 实现与自身 oracle 归本计划。当前缺的是本计划要消费的最小 AutoLang 公共前门和会话生产接口。
- 核对 AutoLang 主线 `core/src/source/age_package.rs` 与 `av/src/age_package/{scene_asset,opaque_pbr}.rs`。现有受检 `SceneAsset`、组件状态及 PBR 实例值函数可复用；两个正式投影只公开静态场景和 PBR 值，未导出 clip 选择、播放/循环、速率、seek 或过渡。PLAN-100 规范明确静态 profile 拒绝动画。AutoUI `authoring/textured_models.rs` 的独立 GLB 动画 profile 已调用 `Animation::{preflight,from_parts}` 并核预检字节一致，可连同 `tests/node_animation.rs` 的解析采样、非法输入、保留预算和四 clip 原例复用。仍需正式作者能力把这些输入接到真实 AV 会话及宿主。
- `git worktree list --porcelain` 未发现本计划已有实施树。AutoUI 根 `Cargo.lock` 有本轮开始前的未提交依赖刷新，PLAN-101 合入记录已将它列为既有变化。根锁和两个图形项目独立锁均只读。没有新增测试或运行构建、测试和 GPU，本轮仅做 Git、源码与文档核查。

stage: goal | plan_id: PLAN-102 | plan_revision: r1 | round: 1 | from: work | to: user | status: executing | outcome: blocked | worktree: 尚未创建 | commit: AutoUI `bd15eac1` / AutoLang `06d8bf8222` | next: user

2026-12-01 stage: new | plan_id: PLAN-102 | plan_revision: r2 | outcome: pass | affected: T-01/T-02/T-04/T-09/T-10、SD-CLIP-03 | next: work。用户授权双仓实现、复审与正式发布顺序，原目标和 AC 保持，B-CLIP-AV 转为本计划工作。

stage: goal | plan_id: PLAN-102 | plan_revision: r2 | round: 2 | from: new | to: work | status: executing | outcome: pass | worktree: 待创建 | commit: 无 | next: work

2026-12-01 T-01 完成。唯一树：AutoUI `D:/autostack/.wt/ui-102/auto-ui` @`bd15eac1`、AutoLang `D:/autostack/.wt/ui-102/auto-lang` @`06d8bf8222`，分支均为 `codex/plan-ui-102-dev`。通过 `git rev-parse --show-toplevel`、`git branch --show-current`、`git worktree list` 和目录 reparse 检查确认。材料登记 `.retention/policy.json` 的 `scopes[plan-102]`，仅拥有 `auto-lang` 与 `auto-ui` 两个子范围。独立 Cargo 锁、原 034 角色及正式 SDK 基线已定位。T-02 试通 `model3d` 上的受检 `clip`、`playing`、`rate`、`looping`、`fade` / `seek` / `seek_serial` 直达实例 AV 值函数，再由同一图形宿主加载节点动画配置。

2026-12-01 stage: work | plan_id: PLAN-102 | plan_revision: r2 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-102/{auto-lang,auto-ui}` | branch: `codex/plan-ui-102-dev` | base_commit: AutoLang `06d8bf8222` / AutoUI `bd15eac1` | code_commit: AutoLang `7281ffbf80751d290bb5f006ced4249070d8639c` / AutoUI `14d1038f034b848a3852194272c555a970db5f5d` | task_ids: T-01..T-07 | blockers: 无 | next_responsible_role: final review。固定组 `ace-source ace-syntax ace-av` 合入门待 merge，已用 `cargo t … --select-only` 核注册。

| 工作阶段实际范围 | 结果 | 调试准备 | 执行总时长（含进程、发现和退出） |
|---|---|---:|---:|
| AutoLang `ace-av` conformance：102 与 099/100/101 | 8 PASS（各筛选 1877 或 1878 过滤，原分母保持） | 62s 冷准备、11.17s 局部修复准备 | 0.541s |
| AutoUI driver `plan102_clip`、`plan100_asset`、`plan101_pbr` | 4+6+3 PASS | 最终 `--no-run` 17.46s | 9.786s |
| AutoUI driver `node_animation_lifecycle`、`node_animation_pixels` | 5+5 PASS | 同 driver 构建 | 35.710s |
| 原型 `plan102_clip`、`node_animation`、`threed_contract`（含 `BobAnimation`） | 2+5+10 PASS | 54.92s | 0.178s |
| 独立 `age-ace-session` 的 s1/s3/s4 及库 | 4+3+10+0 PASS | 52.86s | 0.702s |

新增逐例含启动/清理实测（秒）：AutoLang 定向 clip、速率、暂停、seek 与删除 evaluator 反控 `0.0892`，CST/typed 错型、错出口和能力 `0.0571`；原型短弧及非均匀缩放的父子解析 oracle `0.0098`，双 clip `2.5→7.5`、暂停/step/seek/重定向 `0.0068`；driver PBR 同 surface `1.0032`、双 view 与两个动画状态的独立 GPU 轨迹 `1.0205`、两格式及坏轨道合法近邻 `0.0879`、资源与坏事件/旧代/关闭恢复 `1.1107`。所有新增用例低于 10 秒。

- 入口 `cargo test --offline --locked --no-run` 分别按 `experimental/ace` conformance、driver 五个测试目标、原型三个目标、独立 session 准备；按当前二进制直接 `--test-threads=1` 串行重放。旧两组首轮直接执行漏传 Cargo 既有 `RUST_MIN_STACK=16777216` 导致栈溢出，补齐原配置后原样 10/10。AutoLang 首轮实际 AV 字段通过，关闭的状态观察因无文本叶拒绝；把受检动画行接入既有纯场景标量观察，回归通过。未引入编译警告或变更 lock；`git diff --check` 双仓通过。
- V-CLIP-SAMPLE/CLOCK/SOURCE：实际语言见 `fixtures_plan102/main.at`，GPU 提交与独立三角形探针中 `Move` 后产生 7.5/1.25，暂停后 top 保持 7.5，step 到 11.25，seek 到 12.1875，循环回到 10，修改源中 rate 表达式后到 14.5。短弧和层级 CPU oracle 预期 child `(-2,2.5,0)`。V-CLIP-IMPORT/RECOVER：GLB 和外部 buffer glTF、NaN/重复时间、错误 target/quat、skin/morph/cubic 及重复名称；删除 buffer 保持原 GPU/事件状态，过时候选拒，修完后新端点实际产出 8.0。V-CLIP-COMPAT：原 22 帧轨迹涉及 43596 顶点（最大误差 `2.50e-7`）、2074207 GPU 探针，旧原型 15 条、角色 GPU/生命周期 10 条、静态/PBR 9 条均通过。
- IF-AGE-GFX-AV/CLIP 候选：`age3d.transform-clips.v1`，SceneIdentity v2；沿 100/101 已交 `SceneAsset` opaque 端口，复用公共 Node→CST→verify→AV→同设备宿主，采用 Windows x86_64 / rustc 1.98.0 / wgpu 27.0.1 / glTF 1.4.1。SDK `675` base + `1892` overlay / `17` packages，`overlay.json` SHA-256 `fbe278d206e6c1dd7a4ae4fa1d98c39c8414b9e1cf6f79dc3105b4e9ebb87ed2`。作者 `main.at` `50942224…3f595`，Windows 运行文件 `actor.gltf` `efdfc831…1df48`，`actor.bin` `a8290cec…ff61`。命令 `age-scene-player … --clips --tick 0.025 --send Pause --step 0.01` 真 GPU 回读 480×320，PNG `beaf9272…dd7c6`。AC（1068）、A2R（981/980 后继）及 AG031 联合格、Linux 均未运行，按对应责任交接。
- 原始证据：`D:/autostack/plan-artifacts/plan-102/auto-lang/work-conformance-second.log` SHA-256 `97a2eb36d90987dec0afecef204dfa261de140e6fabb4cf0835ad0cbead63fe6`；`auto-ui/work-driver-plan102_clip-av_drives_two_instances_on_one_world_clock_with_real_gpu_views.log` `fa5fde7851a7a1ef5c8aa95c1162d875aff0600a6927de6dd5667c667aab3043`；`auto-ui/work-driver-node_animation_pixels-replay.log` `3dbc6867ff99c984499b60a598208d05ea1e2b2de036791e6c06af78fba4319a`。

stage: goal | plan_id: PLAN-102 | plan_revision: r2 | round: 3 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-102` | commit: AutoLang `7281ffbf80` / AutoUI `14d1038f` | next: review

2026-12-01 stage: review | review_scope: final | reviewer_identity/limitations: 同一 Codex 会话，停止实现写入后从冻结 Git、原始日志和新反控独立重建证据；未启动其他会话 | plan_id: PLAN-102 | plan_revision: r2 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-102/{auto-lang,auto-ui}` | branch: `codex/plan-ui-102-dev` | reviewed_commit: AutoLang `7281ffbf80751d290bb5f006ced4249070d8639c` / AutoUI `14d1038f034b848a3852194272c555a970db5f5d` | base_commit: AutoLang `06d8bf8222` / AutoUI `bd15eac1` | pending_closeout_gates: AutoLang `ace-source ace-syntax ace-av`、双仓正式来源及合入、归档后 guard 和清理 | findings: 无 | next: merge。

| 验收 | 冻结证据与判断 |
|---|---|
| AC-01 | PASS。M2A-08 在主线祖先；980/981 公共基础和 034/100/101 场景接口沿用。对 `git archive` 逐文件核 SDK 1892 个 SHA-256 全等，真实 fixture 从具名 Auto Node，经目录闭包与受检函数进入 GPU。 |
| AC-02 | PASS。共用绑定和 typed 值函数原样走 verify/MIR/ABC。核局部 TRS 混合、slerp 和层级顺序，两实例按世界 tick。CLI 全新零速率对照：缩小 clip 坐标到可见区后，0.25s / 0.5s 预测中心 264 / 288，实测 263.5 / 287.5；说明片段时钟停住而过渡世界时钟仍前进。 |
| AC-03 | PASS。新对照 rate 4.01 退出 1、无 PNG。重放 `plan102_clip` 核对删除 buffer 报错时原画面与 AV 历史保留、旧代拒绝、新闭包实际产出、存在外部视图时关闭失败可重试。旧动态截图确实走旧入口。 |
| AC-04 | PASS。检查资源闭包 v1/v2、SHA、外部 buffer 准入与 CPU 资源计量。核原 034 映射、旧静态/PBR、原 22 帧源与独立资产/作用域 oracle；复用同提交的兼容和计时证据。Linux、AC、A2R、AG031 由已列责任接收。 |
| AC-05 | PASS。冻结区间 `git diff --check`、两树状态、编译命令、风险与警告路径核对；不改依赖锁或测试配置。新增 8 条均具名计时，最慢 1.111s。固定组由 merge 执行。 |
| AC-06 | PASS。复审夹具具有独立预期，错误实际到达共享前门、资源或 GPU 消费。SD-CLIP-01 工程规范 SHA-256 `fcdc2acb5b1a0e004a4a506c72fe1c3c683eb3b1134697f70f5618f5ba97280e`；SD-CLIP-03 语言规范 `0fae5a6f385749f2bea92712aa83a91108195d1895371a1c646deea4a6c8a5fc`。SD-CLIP-02 仅保验收来源交接。 |

复审重放现有调试二进制，无重新准备或新增永久用例。`plan102_transform_clips` 2 通过、1877 过滤，进程总 0.294s；driver `plan102_clip` 4 通过，总 3.123s；同生产 CLI 的零速率双正邻与 4.01 反控实际进程分别 1.1824、1.0009、0.9056s。其余上述兼容和新增逐例时间复用同 SHA 证据。临时反控 480×320 PNG SHA-256 分别 `39b77191e6c4c341f4a9820f5580477b21e5a3e4019df5df5ca5a2237013ecc9` 和 `e35fafc8e8154a0f329bc3d81542ed1626449d7535714b99bee59cb4ad41fb10`。

stage: goal | plan_id: PLAN-102 | plan_revision: r2 | round: 4 | from: review | to: merge | status: reviewed | outcome: pass | worktree: `D:/autostack/.wt/ui-102` | commit: AutoLang `7281ffbf80` / AutoUI `14d1038f` | next: merge

2026-12-01 stage: merge | checkpoint: prepared | PLAN-102 r2。当前两仓 master 分别为冻结基面 `06d8bf8222` / `bd15eac1`，复审 SHA 是候选交付提交。规范 blob AutoLang `3ed30ea7ba1958f229cd042f187230456c500d99`，AutoUI `b10e73e84b33a10561d5716c02eb9cb64e2e4761`。两仓交付路径与主检出已存在的无关未提交文件没有重叠。AutoUI 根锁当时 SHA-256 `ecd6a5d6578b45d0be54ea550f3861c90a7c9e369ca4ef90777ffedd021c86be`。归档导航从 AutoUI 计划 README 和扩展设计各更新一行。

2026-12-01 固定组首轮原始结果（候选 `7281ffbf80`）：`cargo t ace-source ace-syntax ace-av --prepare-only --debug-tools` 构建/打包三组用时 428.998s，准备清单 SHA-256 `de84157bc838342f8aa1a322a915bcd82c9d13d8b261aa15eb53ffdfc2f5e90a`。为日期选择器和随后 PLAN-982/1173/1180 编译、测试避让，机器空闲后于 23:32:43 开始 `--run-prepared`，总 362.130s，原退出 1。`ace-source` 1206/1211、`ace-syntax` 170/170、`ace-av` 2053/2074；既定排除分别 1/3/34。前两组执行时间 9.070/3.105s，AV 331.914s。AV 中 12 条提示 `foreign.prepared` 找不到 worker 相邻的 `py.descriptor.json`，4 条旧用例触发原执行时限，其余 5 条与相同基面的既有失败条目待比对。保留首轮统计。

提供者恢复：ABI、foreign-contract、ACE Cargo.lock、auto-bindgen 在基面与候选之间无变更；逐项核对原源码、rustc stamp 和 DLL 内容后复用既有 debug 闭包。f0/py/C DLL SHA-256 分别 `e6fae69f…86fe8`、`fc7f29b0…5827`、`1f32d65b…0680a`。将同一组十文件内容放入明确要求的 worker 相邻路径，沿冻结 nextest archive 仅重放 1148/1094 的 12 条，12/12 通过、2096 过滤，测试 3.975s，含解包、启动和清理 7.841s。代码与验收阈值保持冻结。

- 原执行时限的四条旧用例：两条 KV/ZIP、1 条 BSTR 定向串行通过，分别 25.497、3.651、52.736s；4 条该次重放合计 91.837s，D-06 仍报同一 wall budget。随后单例在冻结 archive 上通过（测试 9.406s，含解包/清理 14.129s），同一用例在主线基面也通过（测试 5.010s，含准备/清理 6.431s）。无修改用例、环境阈值或样本。
- 剩余 10 条固定组失败逐条在 `06d8bf8222` 上用 `cargo nextest run --offline --locked --no-fail-fast` 和全名串行重放，`ace-source` 5 条 1.688s、`ace-av` 5 条 2.071s（已准备调试产物，两段均原退出 100）。断言、行号和诊断一致。归原责任方的十项为包私有诊断、legacy list 类型、1072 未类型化 scalar、981 两个 grammar hash、1147 两个 console lane、1100/1101 原语法、981 chart handler 形状。固定组对账为 3455 执行，3445 通过，10 条基线已知红，0 本批新增失败。首轮原始汇总 SHA-256 `886f061958df2d96869564d9db6a03e24d603ad04d239d90474fcf9ae52edfac`，基线比较 `3dbcdae57e9f375406af97b1b7009260222fcb17fbf2c41fcd08447ac4798205`，D-06 候选重放 `6a1edaebcde1d3dfa2f89af2eae7b26e8e2d7e576d5d4f064d3a7b6e9323b287`，原始路径分别为本材料范围 `auto-lang/fixed-run/results.json`、`auto-lang/baseline-compare.json`、`auto-lang/replay-spawn.stdout`。

2026-12-01 stage: merge | checkpoints: landed、canonical_verified | PLAN-102 r2。两仓先 AutoLang `06d8bf8222→7281ffbf80751d290bb5f006ced4249070d8639c`，再 AutoUI `bd15eac1→14d1038f034b848a3852194272c555a970db5f5d` 执行 `git merge --ff-only`。无合并提交，主线规范 blob 与已复审版本一致，依赖 SDK 保持冻结。用同 SHA 的调试 `age-scene-player` 读取 AutoUI 主检出的正式作者源，`--clips --tick 0.025 --send Pause --step 0.01` 实际 GPU 回读 480×320，1.728s，SHA-256 `beaf9272cca3d3721df7f26114f6d09cc8becd3d289306e63c1d8c3e780dd7c6`，与冻结证据一致。IF-AGE-GFX-AV/CLIP 正式交付。机器未安装该播放器的主线发布产物，本次完成源码与调试验收。

2026-12-01 stage: merge | checkpoint: archived | PLAN-102 r2。计划归档到 `docs/plans/archived/102-age-m2-transform-clips-and-state-transitions.md`，导航从 AutoUI 计划 README 与扩展设计指向正式归档。T-01 至 T-09 共 9/10，T-10 待独立材料和工作树清理。

2026-12-01 stage: merge | checkpoint: cleaned | PLAN-102 r2 | outcome: pass。归档提交 `34cd305beb7ca37fbd869a1ddac0119cb35c5081` 已在 AutoUI `master`。移除前两工作树、材料分别经 fresh `wt-guard.ps1` clean；`git worktree remove` 和 `git branch -d` 成功，已验证两树、两分支和空组均消失。材料范围 `plan-102/{auto-lang,auto-ui}` 共 5191 个文件、184525450 字节移入回收站，原路径已核不存在，登记回读为 `deleted-at-merge`。无留存 hold。两主检出在计划交付路径上干净，原有其他会话修改与根锁不在任何本计划提交中。本计划未触发 AutoLang 整仓批量回归。

stage: goal | plan_id: PLAN-102 | plan_revision: r2 | round: 5 | from: merge | to: done | status: archived | outcome: pass | worktree: cleaned | commit: AutoLang `7281ffbf80751d290bb5f006ced4249070d8639c` / AutoUI `14d1038f034b848a3852194272c555a970db5f5d` | next: done

## 10. 待澄清事项

不再把本包增量统称“待后继立项”；责任已由本合同明确。T-01只核实际源漂移/具体适配/版本与等价实现，T-02所需机制不能支撑最低合法样本时给真实反证needs_replan，不缩源/oracle或偷偷回旧引擎。共享语言/ABI公共支持改变须沿原owner设计/版本交接。规划不是实施授权；缺正式接口/工具/平台/真实模型时具名阻塞，不要求本轮用户重复确认已定产品方向。

**B-CLIP-AV 已由 r2 的双仓授权解除。** T-02/T-04 核验受检动画资产和场景字段、clip 选择、play/pause、loop、有限 Float rate、seek 和两 clip 过渡。沿现有 Node 事件和实例身份，保持源跨度、错型诊断及失败状态隔离。
