---
plan_id: PLAN-099
status: archived
feature_name: AGE M2图块地图与分块图层AV扩展
author: [Codex]
created_at: 2026-11-17
updated_at: 2026-11-30
plan_revision: 2
current_step: 10
total_steps: 10
completion_kind: delivered
depends_on: [auto-ui/PLAN-058, auto-lang/PLAN-985, auto-lang/PLAN-981]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/tilemap-chunks-and-layers.md]
touched_goals: [GOAL-008]
---

# PLAN-099：AGE M2图块地图与分块图层AV扩展

## 0. 变更摘要

2026-11-30 r2：用户授权同一计划纳入 auto-lang，在两仓兄弟树实现所需受检 MAP AV 接口和 AutoUI 生产消费，最后按原 AC 验证、独立复审、合入、归档。既定地图规格、预算、AV 交付口径和 T-01…T-10 不变。

2026-11-17首版执行合同，drafting/0完成。仅规划；没有创建实现树/代码/测试/素材/构建/窗口、运行网络模型、派agent、合入或签章。首个64×64格、2层、16×16格分块地图，镜头跨块可见集/遮挡序正确；图块不是逐格model实例，移动/query仍沿058，同Tick提交视觉/碰撞投影。

## 1. 目标

首个64×64格、2层、16×16格分块地图，镜头跨块可见集/遮挡序正确；图块不是逐格model实例，移动/query仍沿058，同Tick提交视觉/碰撞投影。

非目标：无限地图、联网世界、完整地图编辑器、刚体物理/导航网格；不改变058/旧M1的128行/8状态/32credits，也不把这些数当新地图永久语言上限。

## 2. 架构方案

普通Auto Node源/资源→共同Schema/CST原span→共享类型/唯一verify→实际AV→同一Rust/FFI中立宿主→真实GPU/产品结果。Forge的编辑/Agent仅是该链的消费者，不复制语言或引擎。已有手工原型/旧SDK只作按身份限定的参考，不冒新链。

## 3. 技术栈

复用现ACE/AutoUI/Iced/wgpu与owner锁文件；MeshStore/SpriteStore/资源及既有driver，不指定未经核的最新版本。不新增平行renderer/parser/测试runner；实际依赖版本由T-01基于正式源码/SDK身份冻结。所有拟新模块/目标由work任务建立，本次均未创建。

## 4. 需求分析与背景调查

授权：用户本轮要求统一AGE M2三线strategy/设计、细化引擎首批后扩展、新版AutoForge架构和首批执行计划；复用研究/计划、不重复立项，**仅规划、不启动实施**。本包只承接下列现有owner未覆盖的增量；旧归档计划与M1签章不重开，现有在途进度/暂停不由本合同恢复。

取材基线：auto-lang `c2c77d80e355622acab97791726218a647c4746f`；auto-ui `2f42d6613c6b1d0f24f7bd5679979ae42601d0aa`；age-examples `ea0fc594b2c85620c75b570cda370c31e18b10f0`；auto-forge `e4feb73da57025584763cd9ed36c4caeab98d88c`。取材只证明文件/接口当前存在，不是已跑新能力。已读topdown2d-feasibility、node-editor-projects与node3d-directional-light-and-shadow现规范；本包新增支持不是已交声明。

复用/去重：UI055/AG022已交容量与255/256/257计数证据、UI058的移动/query/sprite同Tick端口；UI022既有图集/动画；AG029两田玩法不重写。

实际来源路径：`experimental/autographics-prototype/src/render2d/mod.rs`；`experimental/autographics-prototype/src/renderer/sprite.rs`；`experimental/autographics-auto-driver/src/age_session.rs`。本包不信任旧snapshot自报PASS；T-01核source/hash/Schema/SDK/平台与原case，实际漂移后只失效相关证据。

2026-11-30 执行授权：用户「／ｇｏａｌ完成計劃099」授权按 r1 执行、独立复审、范围内修复、合并和归档。上述仅规划授权为历史记录。用户随后明确授权 auto-lang 加入 r2 并承担语言和会话产出，继续实作、验收、独立复审、合并和归档。两仓实现、测试、规范沉淀和本地合入均在授权范围。

## 5. 详细设计

拟新增`TileMapAsset/ChunkKey/TileLayer/MapBudget`（扩展现sprite/asset owner，不造场景树）：格坐标为有符号世界格，16×16分块，camera→可见块→SpriteStore instanced quads；非阻挡地面与碰撞位独立。空间块可见集按(cx,cy)去重计4，ChunkKey仍包含layer；首包map=64×64×2，合法cell索引0..255，最多4个resident空间块（每块两层，即最多8个layer-chunk）/2048可见quad、8张≤256² RGBA8图集、16MiB本包GPU owned buffer预算；地图元数据≤4MiB。超域具名拒/保旧，不扩大旧profile。T-02最低负载不成立则needs_replan，不能删层/隔帧更新/偷用逐格VM。
`ChunkKey=(map_sha,layer,cx,cy,generation)`；异步候选块全准入后按世界Tick发布可见集，迟到旧代回调零上传。query坐标由相同map transform派生，不能从纹理像素猜碰撞。相机x跨15→16时可见集变化、非阻挡底层不挡人物，上层按显式layer/order排；同层稳定次序固定(row,column,id)。255/256/257 cell数组完整长度由ACE表示读回，不回旧SDK截断编码。
拟议作者面（不是现有API）：`use resources: tiles`；`node MapDemo { model { var camera_x int = 0 } view-2d { tilemap ground { asset: tiles, layer: 0, camera_x: .camera_x } } }`。实际分行/分隔符沿共同AGE Schema，T-01在原字段表冻结；`resources.at`的`map2d.load(...) -> TileMapAsset`签名由本计划的 auto-lang 侧在 981 交付的 LANGUAGE/SESSION 共同路径注册，AutoUI 侧提供 typed Rust 资源及渲染服务。

### 阶段、最小前置与交付责任

新产品实现入口为已交 M2A-08、UI058 与 981/1075 支持的共同前门和 typed 会话。r2 由 T-01 在 auto-lang 侧接续原 LANGUAGE/SESSION 责任，产出受检签名、场景字段、错误 span 与端口身份，由 T-02 在同组 SDK/真实消费者重放最低合法输入。T-04 接入生产会话，最终随两仓独立复审正式合入。验收沿共同前门、唯一 verify 和真实 AV 拓扑。
本Plan交**中立公共实现＋AV作者产品切片**，本包完整AV验收通过后即可独立review/落主/归档清树；不每次开发构建A2R。其同源AC证据由1068/T-04＋981 FUSION/LANGUAGE的所用AC域格在UI-W2-AC后接；A2R由981 RUST/FUSION＋980 B-RUST在UI-W3-A2R后接，生成物真实rustc，缺口仍回实际能力owner。AG031扩展行最终收三端，不能把本包归档冒三端已交。UI-W1/2/3既有全UI分母**不反等新增扩展包**，否则形成循环。
所有新API/文件/命令为拟定，T-02/03使其存在后才运行。shared Rust渲染算法是engine实现，作者玩法/状态仍普通Auto，不能在host藏业务。保原M1 profile/Schema/hash/预算，新增支持用版本化扩展cap与独立metadata。

frontmatter为最终owner并集，不等整包依赖全部完成才做局部任务；**外部依赖只认已审正式 phase 来源，099 自有两仓变更使用同组提交在最终独立复审验证并按生产方优先落主**。最小缺口逐字段/操作交既有owner，必须保原合法输入/独立oracle，不许只为绕依赖做窄假样本。新Plan不反向成为985/A或UI-W1/2/3基础收据前置。

T-01 执行入口锚定 auto-lang `experimental/ace/crates/core/src/source/{age_resources.rs,age_package.rs,cst/frontdoor.rs}` 与 `av-core/src/age_gfx.rs`。沿既有资源注册表、场景投影、checked host 入口交付 MAP 事实。以真实多模块 `resources.at` 加普通 Node 验证资源构造符号、句柄类型与动态相机值。合法相邻例保留同一场景和表达式，变更资源端口、属性类型或移除绑定应在实际对应边界出具明确诊断。AutoUI 同一会话从映射结果取得资源身份和两个图层的相机值，在 V-MAP-CPU/DRAW/QUERY 中对比独立跨块、排序和碰撞判据，并串行验证失败后旧代与资源数。版本化 MAP 入口和 SDK 只在通过 代码、包和 ABI 身份核对后用于正式结果，原 UI058 用例继续执行。

### 规范增量

| delta_id | add/modify/retire | docs/specs target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-MAP-01 | add（拟议） | `docs/specs/auto-graphics/tilemap-chunks-and-layers.md`（新目标，当前无此能力Spec） | 交付时只沉淀本包实证支持域/接口/错误/资源/阶段与未交项，旧规范/源码锁保持 | 本包增量不冒全引擎/三端/旧产品 | AC-01..06 |
| SD-MAP-03 | modify（拟议） | auto-lang `docs/specs/ace-migration/m2-age.md` | 为已证 MAP 增加受检前门、资源和 AV 端口，记录阶段与跨仓身份 | 共享语言和会话由同一计划交付 | AC-01..06 |
| SD-MAP-02 | modify（交接，原owner后续沉淀） | `age-examples/docs/specs/auto-graphics/age-m2-acceptance.md`（AG031既定目标；本包只交来源，不跨仓写未来Spec） | 来源/原例/实际consumer/oracle/后端/平台逐项，未做端NOT_RUN/owner可追 | 防止AV阶段冒三端或产品总完成 | AC-03/06/07 |

## 6. 测试设计

以下均为拟议，T-02/03建立实际入口、永久source/expected及负控后才执行。本包新增target `experimental/autographics-prototype/tests/plan099_map.rs`（新路径），拟命令`cargo test --manifest-path experimental/autographics-prototype/Cargo.toml --test plan099_map -- --test-threads=1`。另需driver作者链命名测试（同号测试文件，由T-04在原driver tests建立），GPU/窗口单实例，只跑新增/受影响完整职责文件与必要消费者；零根语言改动不跑语言全仓。共享ACE变化明确选`cargo t ace-source ace-syntax ace-av`及真实触面组，不把正式ace-perf加每次收尾，不反复跑全AG套件。原Windows/Linux/ignored/环境条件保留，未运行不充PASS。

| Case / work任务 | 输入/状态/真实入口 | 独立oracle与拒绝/恢复边界 |
|---|---|---|
| V-MAP-CPU / T-03..T-06 | 格(-1,0)/(15,0)/(16,0)与独立floor-div/可见块集合；长度255/256/257，读回首尾值各不同 | 无截断/错负坐标，数据与画面同Tick |
| V-MAP-DRAW / T-03..T-06 | 两层重叠色块、相机跨块、图集第0/255格、不可见块移出 | 独立ROI/次序、可见集、上传计数；不画错误格或全图常驻 |
| V-MAP-QUERY / T-03..T-06 | 沿058一次移动/最近目标/两实例2:1，在格墙与非阻挡地面 | 独立轨迹/命中/精灵位置一致，原058业务/预算不重做 |
| V-MAP-FAIL / T-03..T-06 | 坏atlas索引/截短chunk/第五resident空间块/超字节/旧generation→修复 | 具名拒且旧接受集不变，迟到零效果，合法峰值恢复 |
| V-MAP-LIFE / T-03..T-06 | 一窗20轮Run/Stop/resize/空视口、chunk unload与最后pin | owner/上传/资源数有收支；不能只history.len=0 |
| V-MAP-SOURCE / T-03..T-06 | 同源Node AV真业务；变相机/图层数据、删实际map绑定反控 | CPU/ROI随源变，删除映射须红；交AC/A2R所需精确source/ABI账 |

### 旧成果到新Case的具体映射

| 原已存在路径 / 命名case | 本包消费/新增oracle |
|---|---|
| `experimental/autographics-prototype/tests/sprite_resources.rs::nearest_clamp_flip_alpha_and_warm_reuse_draw_real_pixels`、`frame_uv_and_capacity_are_bounded` | V-MAP-DRAW/FAIL复用纹理/UV/容量的既有判据，新增chunk/layer/camera真ROI与255/256/257数据长度，不改原expected |
| 同文件`identity_device_and_missing_texture_rules_reject_before_drawing` | V-MAP-FAIL/LIFE增加map generation与可见集事务，仍保device/缺纹理准入 |
| UI058 `V-S01..08`、AG023 `V-S01..07`（待实施，非已交测试） | 只消费其正式AV对应轨迹/query/sprite同Tick来源；V-MAP-QUERY验证地图投影，不重复实现移动/玩法 |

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

若当前 harness 提供 TODO，实施前登记下列 T-01…T-10。

| T / owner_stage | 前置 | 动作/交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 / work | 明确后续实施指令；只读可准备 | 核已交基础、代码/原case/支持域/资源版本；在 auto-lang 实现 MAP 受检 AV 接口并登记两仓同组唯一树和材料。 | AC-01 | [x] `776b9fc86d` 受检前门与 AV 调度读回；SDK 681+1820 文件逐哈希通过 |
| T-02 / work | T-01实际接口齐 | 建立真实最长链最低负载/合法与非法近邻、独立CPU oracle及新测试目标；所定样本不可行先给反证needs_replan，不重做已交可行性研究。 | AC-01/02 | [x] 同源 Node/AV/driver GPU 实跑 go，64×64×2、最大驻留 4 块／2048 quads |
| T-03 / work | T-02 go/已冻结机制 | 在§4原模块实现§5公共增量、参数/格式/预算/owner准入；建永久fixtures，保持旧profile。 | AC-02/04 | [x] 64×64、两层、块索引、预算、碰撞与 GPU 资源事务均接入现有引擎 |
| T-04 / work | T-03 及同组 auto-lang MAP AV 端口已验 | 接普通Node Schema/自动binding/AV真实作者链及driver同号测试；创建运行入口/负控，真实改变源应改变结果，不写Rust业务。 | AC-02/03 | [x] 共同前门 → 受检 AV → 现有 UI058 图形宿主 → 2D 生产 surface，含原生运行入口 |
| T-05 / work | T-03/04 | 运行本包V全部合法/错误/资源/恢复/兼容与真实GPU/作者consumer，准确记录命令/数值/源/工具/排除/用时。 | AC-03/04 | [x] 12 新例、51 受影响旧例及 1 扩充原例通过，含 AV 文件身份和路径负控 |
| T-06 / work | T-05 | 冻结cap版本/源资源/ABI/原例映射/独立oracle、AV正式交接与AC/A2R待交字段给981/1068/AG031，不为每端另立Plan。 | AC-01/03/04 | [x] IF-AGE-GFX-AV/MAP 与直接加载端口收据见 §9 |
| T-07 / work | T-03..06完成 | 核本次全部受影响文件/必要consumer的冻结并集、health/格式/警告与SD候选；缺required不execution_done。 | AC-05 | [x] 两仓与两份规范已冻结，merge-owned 固定组待执行 |
| T-08 / review | work全齐/停写冻结SHA | 同一唯一树独立重建全部AC/Case/资源/旧例/Spec/后延；needs_fix回work，phase总绿不替本包。 | AC-06 | [x] R2 补证后复审通过，冻结代码和待合并门见 §9 |
| T-09 / merge | T-08 pass | 核正式来源/冻结门、沉淀已交AV与中立Spec、合入/归档，交AV能力包；AC/A2R仍具名待交，不签总三端。 | AC-07 | [x] AutoUI 与 auto-lang 已快转，落主规范与 SDK 逐文件验过 |
| T-10 / merge | T-09 | 全输出/缓存/测试目录对账，摘要折Plan，清自有scope/树/分支（fresh wt-guard clean），更新登记；不删其他repo同号scope。 | AC-08 | [x] 三树、两分支、自有产物范围均实际移除，已核登记 |

唯一同组树为 `D:/autostack/.wt/ui-099/{auto-ui,auto-lang}`，两仓各用 `codex/plan-ui-099-dev`，在 work 记录实际基线。需要时同组 auto-down 仅作 detached 构建依赖。禁止 junction/symlink。材料归 `D:/autostack/plan-artifacts/plan-099/` 下已具名的 auto-ui 与 auto-lang 目录，分别对账后清理。

## 9. 复审记录

规划预检：编号/目录/元数据/0–10节/AC与Case映射/旧成果具体复用/Spec owner/阶段依赖和新增本地链接已静态核对；8新Plan共74任务，阶段DAG无环。四仓`git diff --check`文档检查通过；没有运行拟议测试命令，不能用本条替代未来独立产品复审。

2026-11-17 stage:new / PLAN-099 r1 / outcome:pass（可审阅的规划合同，不是实现/独立产品review PASS） / 当前0/10、drafting。source路径/原owner/最小接口/数据与类型/区分case/AC/任务/SD和阶段边界已列；所有拟新命令/fixture/API/模型验证未执行。next:未来明确实施指令且所用正式输入齐时按T-01执行；本轮不自动work、不派agent、不建树或目标。

2026-11-30 stage: work | plan_id: PLAN-099 | plan_revision: r1 | outcome: blocked | worktree_path: 未创建（预定 `D:/autostack/.wt/ui-099/auto-ui`） | branch: 预定 `codex/plan-ui-099-dev` | base_commit: auto-ui 审计基线 `bbc730bd9` | code_commit: 无 | dependency_revisions: auto-lang master `5829341b2b`、driver SDK overlay `0a167f611` | task_ids: T-01 | blockers: §10 MAP 受检 AV 接口与跨仓责任 | next_responsible_role: ACE AV 语言/会话生产方

- `git merge-base --is-ancestor` 分别确认 M2A-08 `95c7fbad8` 和 UI058 `c50c5ff3` 均已落各自主线（退出 0）。UI058 仍供 `plan058_t04_av_chain::av_tick_chain_matches_the_oracle_and_stops_at_the_wall`、`plan058_t05_use_instances::two_instances_keep_2_1_event_state_isolation` 和 `plan058_t05_gpu_continuous` 对应 V-MAP-QUERY/DRAW。现有 sprite 资源三用例保留原像素、容量与拒绝断言。原型锁定 Iced 0.14.0、wgpu 27.0.1。当前主检出仅有其他计划的文档变更。
- `git grep -niE 'map2d|tilemap|TileMapAsset' <ref> -- experimental/ace stdlib/ace` 对 auto-lang 主线与 SDK overlay 来源均退出 1（零匹配）。共同前门 `core/src/source/cst/frontdoor.rs:2152` 的场景叶准入和 `av-core/src/age_gfx.rs:59` 的现有 typed host 已逐段核对。PLAN-981 §0 与 PLAN-1075 归档及 `m2-age.md` §5 确认共享前门基础已交，MAP 专用作者接口没有正式收据。
- 证据 `D:/autostack/plan-artifacts/plan-099/auto-ui/t01-prerequisites.txt`，SHA256 `9e5fea7fb5536c79175ce97fbe44ecd38d6f9992f89954b9cd4382c50ca8d1ae`。只读审计约 0.71 秒。未构建、未运行产品测试、无新增用例。T-01 仍打开，T-02…T-10 待前置。

stage: goal | plan_id: PLAN-099 | plan_revision: r1 | round: 1 | from: work | to: user | status: executing | outcome: blocked | worktree: 未创建 | commit: auto-ui 审计基线 bbc730bd9 | next: user

stage: goal | plan_id: PLAN-099 | plan_revision: r1 | round: 2 | from: user | to: user | status: executing | outcome: waiting | worktree: 未创建 | commit: auto-ui 审计基线 bbc730bd9 | next: user

stage: goal | plan_id: PLAN-099 | plan_revision: r1 | round: 3 | from: user | to: user | status: executing | outcome: blocked | worktree: 未创建 | commit: auto-ui 审计基线 bbc730bd9 | next: user

2026-11-30 stage: new | plan_id: PLAN-099 | plan_revision: r2 | outcome: pass | 用户授权 auto-lang 共同前门和 AV 端口实施，同组两仓继续。影响 T-01/02/04、AC-01..06、SD-MAP-03，原验收和步骤保留。next: work。

stage: goal | plan_id: PLAN-099 | plan_revision: r2 | round: 4 | from: new | to: work | status: executing | outcome: pass | worktree: 两仓待创建 | commit: 无 | next: work

2026-11-30 stage: work | PLAN-099 r2 | T-01 pass（子任务，work 尚未完成） | auto-lang `776b9fc86d` | 同组 `D:/autostack/.wt/ui-099/{auto-ui,auto-lang,auto-down}`（两仓开发分支 `codex/plan-ui-099-dev`，AutoUI 基线 `bbc730bd9`，auto-lang 基线 `907c0ca5e0`，auto-down 只读 `456c86a`）。
- `cargo test --offline --manifest-path experimental/ace/Cargo.toml -p ace-core -p ace-av --test conformance plan099_tilemap -- --test-threads=1`：ace-core 3/3（源 origin/属性、缺资源绑定/错误类型、原 span 负控），ace-av 1/1（真实 2:1 Tick 调度产生 16/15，两层值一致）。测试分别 0.05s / 0.04s，命令准备和执行合计约 43s。初次 AV 降低拒 `lower.intrinsic`，改由既有 HostIdentity 车道后重放通过。当前基线仍有已存在 warning，冻结联合检查待后续。
- driver `refresh_overlay.py` 绑定语言提交，`prepare_sdk.py --verify-only` 通过 681 基座、1820 overlay、17 本地包。待生产 driver 同源 GPU 路径完成。
- T-02 中立预证，`plan099_map` 原型准备 93s，三个 case 分别 0.311s（四块/2048 quad/负坐标）、0.197s（边界失败/迟到零上传/恢复）、1.878s（真实 GPU atlas 0/255 ROI 与纹理复用），均通过。仍待同一普通 Node 源通过 driver 实际接线完成 V-MAP-SOURCE 和完整最低路径。

2026-11-30 stage: work | PLAN-099 r2 | T-02/03/04 pass（子任务） | ACE 生产代码 `d96d40fd7e`；driver 已实跑草案版同源 fixture。SDK v1 渲染桥保留 675 生效基座文件 + 1830 overlay 文件，6 个旧 bindgen 文件由同版完整 crate 替代。早期跨版本缺 `auto_bindgen::rust_import` 具名失败，补齐同 SHA 依赖且按两层分验后消除。根语言 crate 代码以外已验同仓 ACE 侧 3 核心 + 2 AV，包括 255/256/257 全长、首元素 11／末元素 203 与组合语言车道。
- 原型独立全峰值：4 空间块、8 layer-chunk、2048 quads；GPU ROI 读回图集 0/255、跨 15→16，新增 sprite 仍由既有 SpriteStore。
- driver 同源：错绑 Mesh2D 在共同前门被拒绝，移除 `asset` 后拒绝且旧像素仍在；调整相机业务和改资源数据均改变画面，资源 SHA 随实际文件变化。
- 同 Tick：实例调度 2:1 读回 16/15。实际受检回调收费 28 credits，mover 停在 x=15.8（sweep t=0.3），segment 最近地图格 ID=2144，图块上层与角色像素均从同一 GPU surface 读回。原生 Windows 隐藏窗口 20 轮真 wgpu WindowTarget Run/Stop/resize，空视口和独立 offscreen 纹理 weak pin 回收均通过。
- 当前最终兼容与收口联合检查仍待 T-05/07。已捕获一次旧 UI058 逆向裁剪回归与直启旧 GPU 测试的默认线程栈溢出，修复只令新地图格作双向 slab 夹取，旧行算法逐行为保留；GPU 旧重放使用现仓 ACE 的 16 MiB 测试栈约定。结果及准确计时随 T-05 记录。

2026-11-30 stage: work | PLAN-099 r2 | T-05 重放纠偏。原窗口用例 `twenty_runs_resize_and_close_on_one_native_gpu_window` 功能断言通过，单例实测 29.9008145s 超 10s。隐藏验证窗改用 `AutoNoVsync`，生产窗仍沿默认 FIFO，通过实际交换链呈现计数确认同一扇窗完成 20 轮、40 次呈现，首轮修复重放 5.416s（窗口内部约 1.221s）。随后的 `ordinary_graphics_tick_moves_and_paints_against_the_same_wall_snapshot` 在其他 Cargo 任务同时执行时功能通过，单例 10.692s。复用一次真实图像回读校验同一帧的两点，所有原地板、角色、遮挡与碰撞判据保留，结束验收前重放两项。

2026-11-30 stage: work | PLAN-099 r2 | outcome: pass | tasks: T-01..07 | auto-ui `0b74781d5d54a1a96af3c4f370272adc41eb5a40`（base `a357ff575fda5155c4b28e5427c7f3361d69389f`） | auto-lang `4b198fc6b35ae97e53e910167c69099a847705cb`（base `fbfbfad076fa830fc65c1027ae91ba1617113bb2`） | auto-down `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`（只读构建依赖） | next: review。

- 两仓使用同组 `D:/autostack/.wt/ui-099` 和 `codex/plan-ui-099-dev`。语言侧叠到 PLAN-1167 正式基础后重做 SDK 与相关回放。UI 的 `2c9f0e5e` → `febe0e6b` 与 `a2024eb0` → `08cfb469` 由 `git range-diff` 核为相等补丁，主线从 `bbc730bd` 到 `a357ff57` 无 AGE 会话、原型、driver 或本次规范输入漂移。`git diff --check` 通过，新 Rust 源按所在 crate 格式检查，日志只见既有 ACE/driver 警告。验证 Rust/Cargo 1.98.0，Windows MSVC，wgpu 27.0.1，Iced 0.14.0，测试构建使用 dev/test，原 ACE 测试栈 16 MiB。
- SDK overlay SHA-256 `6238b4a5aeefc3f39391da69320e99d7ad4b841c55e6a8c5880f14aba7016511`。`python tools/prepare_sdk.py --verify-only` 验了 675 生效基座文件、1832 同版 overlay 文件与 17 个本地包。候选规范 SHA-256 为 AutoUI `00b85de3df001c8f8e127a51b53dfe58bfa10955872feb755e1fe622fe6624cc`、auto-lang `a8df5d721ff41d4e62e258c8657f75a5c659a92e3c4a1806f077a612a403eaf9`。

| 实际模块和入口 | 执行/排除 | 编译准备 | 发现/测试/清理 |
|---|---|---|---|
| ACE core、AV `cargo test --offline --manifest-path experimental/ace/Cargo.toml -p ace-core -p ace-av --test conformance plan099_tilemap -- --test-threads=1`，另精确过滤逐例计时 | 3+2 通过，测试过滤外 1070+1810，其所属固定组留到合并 | Cargo 42.76s | cargo 测试体 0.07s+0.11s，逐例 wall 见下，独立阶段未量 |
| AutoUI prototype `cargo test --offline --manifest-path experimental/autographics-prototype/Cargo.toml --test plan099_map --test sprite_resources --test surface_contract --no-run -j1`，准备后逐目标单线程运行 | 3+3+29 通过，0 跳过 | 50.731s | 3 新例见下，sprite_resources 2.779969s，surface_contract 61.556461s（早先同职责快照 4.5401266s）；子测清理计入各自 wall |
| AutoUI driver `cargo test --offline --manifest-path experimental/autographics-auto-driver/Cargo.toml --test plan099_map --no-run -j1`，准备后逐例单线程运行 | 4 通过，Windows 窗口适用，无跳过 | 183.061s | 四个测试进程 wall 见下，包含 fixture 和子进程清理 |
| UI058 `plan058_t04_arms` / `plan058_t04_av_chain` / `plan058_t05_gfx_epochs` / `plan058_t05_gpu_continuous` / `plan058_t05_use_instances` 的已准备 debug 测试目标，单线程 | 6/5/4/1/3 均通过，0 跳过 | 与之前 driver 重放同准备 103.726s | 0.4014043/58.7130037/2.1609327/8.5731887/0.6252388s，沿用同 SDK、图形宿主和相关原文件；后续仅增加准备窗模式、呈现计数和新例的像素合读 |

| 新例完整测试函数 | 区分性判据 | test wall 秒 |
|---|---|---:|
| ACE core `plan099_tilemap::checked_rows_keep_resource_origin_layer_order_and_signed_camera` | 模块资源 origin、分层、次序和有符号相机 | 8.043 |
| ACE core `plan099_tilemap::wrong_resource_port_and_removed_binding_are_rejected` | 同源错端口及删实际资源绑定 | 0.587 |
| ACE core `plan099_tilemap::layer_camera_and_exit_reject_at_the_original_source` | 属性类型、层越界、原跨度及不支持出口 | 0.197 |
| ACE AV `plan099_tilemap::tilemap_camera_is_read_from_the_scheduled_av_instance` | 2:1 实例调度得 16/15，两层相机共源 | 1.027 |
| ACE AV `plan099_tilemap::tile_index_arrays_keep_255_256_and_257_elements_in_av` | 255/256/257 逐组验长和首尾 11/203 | 0.247 |
| prototype `four_resident_chunks_project_two_layers_and_signed_world_coordinates` | 4 空间块、8 带层块、2048 quads、负格和独立碰撞 | 0.448806 |
| prototype `invalid_chunks_and_late_candidates_preserve_the_last_frame` | 255/257 块长、非法图集和预算、拒绝保旧、迟到零上传、可恢复 | 0.223573 |
| prototype `actual_tilemap_sprite_batches_paint_atlas_endpoints_and_reuse_texture` | atlas 0/255、层遮挡及 15→16 的独立 GPU ROI，纹理复用 | 1.030394 |
| driver `ordinary_node_av_drives_gpu_projection_and_rejected_edits_keep_current` | 普通源、视口预算、坏/缺绑定保画面、真改源与资源改变 ABI 对应画面 | 2.510209 |
| driver `repeated_mount_stop_and_empty_view_release_real_owner_pins` | 启停卸载、空视口、外部 weak/strong pin 的生命周期 | 1.711324 |
| driver `ordinary_graphics_tick_moves_and_paints_against_the_same_wall_snapshot` | 实际受检回调、28 credits、15.8/0.3/2144、同帧蓝角色与绿墙 | 1.096157 |
| driver `twenty_runs_resize_and_close_on_one_native_gpu_window` | 同一 Windows 原生窗 20 轮、40 次呈现、各轮释放空视口与 surface | 2.927771 |

IF-AGE-GFX-AV/MAP 交接使用同一普通 `main.at` 与 `resources.at` 测试输入，位于 `experimental/autographics-auto-driver/tests/plan099_map.rs`，地图及图集生成器位于 `experimental/autographics-prototype/tests/support/plan099.rs`。生产出口为 `age-map-player`，语言能力 `age2d.tilemap.v1`，加载 `age.map2d.load.v1` → `TileMapAsset`，验证后的图层与实例相机由 `observe_tilemap_rows` 交宿主，在 UI058 `NeutralGfxHost` typed Arm 的同 Tick 取同图块碰撞及 sprite 投影。上述冻结 SHA 和测得 ROI、轨迹、预算与平台供接收方对账。AC 接 1068/T-04、981 LANGUAGE/FUSION 与 UI-W2 消费线，A2R 接 981 RUST/FUSION、980 B-RUST 与 UI-W3，AG031 按 cap 收正式三端与平台。AC、A2R 与额外 GPU 平台为 NOT_RUN。

stage: goal | plan_id: PLAN-099 | plan_revision: r2 | round: 5 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-099` | commit: `0b74781d5d` / `4b198fc6b3` | next: review

2026-11-30 stage: review | scope: final | PLAN-099 r2 | outcome: needs_fix | reviewer: Codex，同一会话按冻结文件重建 | AutoUI `0b74781d5d` / auto-lang `4b198fc6b3` | F-099-R1-01，AC-02/03/05 与 T-05/06/07。`map2d.load` 资源声明与宿主真实读文件已覆盖，Spec 另承诺函数经 `age.map2d.load.v1` 返回字节长度与 SHA-256；当前测试缺直接受检调用的返回对账。补同源 callback 的 AV→NeutralGfxHost 调度并读回两字段，负控保留资产根目录拒绝，补记 av-core 原 allowlist 新增 v1/v2 分支的精确计时。其他 V 与旧例冻结证据维持，合并固定组待执行。next: work。

stage: goal | plan_id: PLAN-099 | plan_revision: r2 | round: 6 | from: review | to: work | status: executing | outcome: needs_fix | worktree: `D:/autostack/.wt/ui-099` | commit: `0b74781d5d` / `4b198fc6b3` | next: work

2026-11-30 stage: work | PLAN-099 r2 | outcome: pass | F-099-R1-01 修复 | AutoUI `1d8ca573b2adc4aa7f355fcb5315aa8ca98d2b26`，auto-lang、SDK 和两份 Spec 与上一轮相同。提交只扩充 driver 原命名验收例，文件 SHA-256 `b5850e1eb187336a3a191e269f525abfaff5fca21b657cad27fd418f097c9dc4`。

- `ordinary_node_av_drives_gpu_projection_and_rejected_edits_keep_current` 使用同一工程源码和实际 `NeutralGfxHost` 执行三个受检回调。文件自身的独立字节长度与 SHA-256 均吻合，`../level.json` 按 `tilemap.asset-path` 拒绝，GPU 与同源编辑旧判据全部照跑。首次 probe 试图把拥有者局部的借用 str 返回，受 `verify.borrow-escape` 拒绝（0.399938s，退出 101）。改用借用存活期内的实际逐值等式，现有语言与实现不改。增量准备 3.250s，修后单例 1.530932s，通过 1，过滤同文件其他 3 例（内容及生产输入相同，复用上一轮实跑）。
- `cargo test --offline --manifest-path experimental/ace/Cargo.toml -p ace-av-core --lib --no-run -j1` 准备 12.996s。随后精确运行 `age_gfx::tests::host_symbols_are_the_graphics_service_families_only`，新增 v1 准入和 v2 拒绝分支，1 通过，109 过滤，单例 0.212020s。合并固定组负责全量。12 新例以及该扩充例的当前 wall 均低于 10s。

stage: goal | plan_id: PLAN-099 | plan_revision: r2 | round: 7 | from: work | to: review | status: execution_done | outcome: pass | worktree: `D:/autostack/.wt/ui-099` | commit: `1d8ca573b2` / `4b198fc6b3` | next: review

2026-11-30 stage: review | review_scope: final | round: R2 | reviewer: Codex，同一实现会话内以冻结源码、实际断言和进程收据重建结果，未启用独立执行者 | plan_id: PLAN-099 | plan_revision: r2 | outcome: pass | worktree: `D:/autostack/.wt/ui-099/{auto-ui,auto-lang}` | branch: 两仓 `codex/plan-ui-099-dev` | reviewed_commit: AutoUI `1d8ca573b2adc4aa7f355fcb5315aa8ca98d2b26`、auto-lang `4b198fc6b35ae97e53e910167c69099a847705cb` | base_commit: AutoUI `a357ff575fda5155c4b28e5427c7f3361d69389f`、auto-lang `fbfbfad076fa830fc65c1027ae91ba1617113bb2` | dependency/spec_inputs: 同 §9 冻结 SHA-256 | pending: `ace-source ace-syntax ace-av` 固定组、双仓线性合入、正式来源验证与归档清理 | next: merge。

| AC | 复审结论及核对项 |
|---|---|
| AC-01 | T-01/02/06 的产品依赖沿各仓祖先核验。冻结 SDK 与同源入口可追，AV 后续接线沿既有 owner。 |
| AC-02 | 共同前门检查出口、名义资源、层和相机，AV 读真实实例字段，地图不是 VM 逐格生成。最小合同 64×64×2 已以 4/8/2048 oracle 与 atlas 0/255 GPU ROI 验过。 |
| AC-03 | T-04..06 的源保旧、旧代零上传、第五块、超 metadata、错图集、正反长度、同 Tick 碰撞与绘图、原生窗与纹理释放可从各自断言定位。R1 缺的实际加载 ABI 正例及路径负控由修后查验关闭。 |
| AC-04 | UI058 五职责目标合计 19、原型 sprite/surface 合计 32 已重放，保 UI058 上限和原裁剪，直接列明接收方待交 AC/A2R 环节与未跑平台。 |
| AC-05/06 | 同组干净与基线、`git diff --check`、新 Rust 格式、实跑/过滤数和逐例 wall 核完。测试体未构建前置，原生唯一子进程为已准备的项目 binary。SD-MAP-01/03 与执行域、错误和预算相符，SD-MAP-02 保留既定交接。 |
| AC-07/08 | 转合并阶段，待实际固定门、主线字节、归档及清树核验。 |

stage: goal | plan_id: PLAN-099 | plan_revision: r2 | round: 8 | from: review | to: merge | status: reviewed | outcome: pass | worktree: `D:/autostack/.wt/ui-099` | commit: `1d8ca573b2` / `4b198fc6b3` | next: merge

2026-11-30 stage: merge | preflight，正式门待运行。`cargo t --list` 0.804s、`cargo t ace-source ace-syntax ace-av --select-only` 0.217s，静态选出三项 Nextest 调用。`ace-source` 为 `ace-core --lib --tests`；`ace-syntax` 为 syntax runtime/grammar/core/artifacts；`ace-av` 为 `ace-av-core`/`ace-av --features ace-av/test-case-batch`。配置 SHA-256 `8f68dfda75db1298a1e8696606aecf4eddaec090190784ff3a33d6857c5b67c5`，nextest 配置 `27736e2a0092a016ff0148b92b59840a48dbb1f0faa4159921be7da2881e711d`。常规隐式匹配只接受非 debug 工具 manifest，本次按日常规则用官方 `--prepare-only --debug-tools` 和 `--run-prepared` 路径。14:46 起观察到主工作树 `ace-native --prepare-only` 和 PLAN-1142 编译，之后主树进入 `ace-native` 执行，PLAN-1163 进入 `case-ac-language-parity` 的准备和运行，待测试/编译占用结束方开始 099 构建。

2026-11-30 stage: merge | provenance replay。auto-lang 主线推进到 `97a31b99aa3de84988f905010fd22068b135c7dd`，差异为其他计划的两份账本文件。`git rebase master` 四个补丁 range-diff 各 `=`，`4b198fc6b35ae97e53e910167c69099a847705cb` → `5dd6df3e030aa474cde8c9ef40784ad2a4ab932e`。ACE、auto-tool-execution、stdlib/ace、auto-bindgen 的 Git tree ID 相同，`scripts`、`.config`、`Cargo.lock` 与 ACE 规范 blob 同一。AutoUI `8995630e5d5cf439f19b0b5069ecc2b144819476` 是 `1d8ca573b2adc4aa7f355fcb5315aa8ca98d2b26` 的仅 provenance 后继。`refresh_overlay.py` 重新从 Git archive 得到同一 1832 项文件清单，overlay 只变源提交字样，`prepare_sdk.py --verify-only` 重验通过。新 manifest SHA-256 `88d6b8ac464d0214dff1d8f665ddd09a54cbdf3909a6b19868a3895153eb3e29`。产品、SDK、测试输入均字节相同，沿用冻结验收；正式固定门在新语言交付提交执行。

2026-11-30 stage: merge | debug preparation pass，测试体待执行。15:04:36 +08:00 确认无测试/编译进程和固定组租约后启动 `cargo t ace-source ace-syntax ace-av --prepare-only --debug-tools --out <plan-099>/auto-lang/fixed-prepared`，`CARGO_BUILD_JOBS=4` 和离线依赖。准备 604.201s（runner 内部 603.362s），三组归档各 71.807s、45.090s、95.777s，其余时间为复用和准备原组登记工具。输出 manifest SHA-256 `4c249280e72a2607684263d36ccb0c6fc912c2c9a75c83a5e6d699a8498344db`，源态 `360ca257031b8868353b46ecbf33f1a9d85e066f8121f8df5ea133c97ac74ea0`，工具链 `1fb10dcd2dd67ff767f95bad0b2d205e34c03d0a346f60593f2cbc35abf4bf52`。同机随后有 PLAN-1163 `ace-source --prepare-only`、AutoUI `nextest run --workspace --lib --features auto-ui-runtime/ace-bridge`，等待执行资源，未开始固定组测试体。

2026-11-30 stage: merge | 固定组首次运行。15:22:31 +08:00 确认机器空闲后，执行 `cargo t ace-source ace-syntax ace-av --run-prepared <同一 manifest> --out <plan-099>/auto-lang/fixed-results`，外部 wall 114.034s，runner 112.618s。准备前资源等待约 18m35s，准备后等待约 7m51s，均单列，不计测试体。

| 固定组 | 执行结果与排除 | 发现 wall | 测试进程 wall | 结论 |
|---|---|---:|---:|---|
| ace-source | 1198 执行，1196 过，2 败，1 跳过 | 0.567s | 14.573s | 失败集等于主线已登记存量红，见下 |
| ace-syntax | 166 过，0 败，0 跳过 | 0.952s | 3.243s | PASS |
| ace-av | 2002 执行，1982 过，20 败，33 跳过 | 3.330s | 89.799s | 独立补 C/Python 准备后重放，非 PASS |

- `ace-source` 两个具名红是 `packages_reject_private_access_const_assign_store_export_and_templates`（`use lib.x.f.g` 实际 `source.module-missing`，断言 `source.module-path`）和 `age_package_legacy_list_default_types_match_their_elements`（旧 widget List 默认元素类型断言）。在无 099 的实际 auto-lang master `ed2ec9a74ffed785effd598f13926887c058c4e5` 以 `cargo test --offline --manifest-path experimental/ace/Cargo.toml -p ace-core --lib --no-run -j2` 准备 74.889s，逐例精确过滤观察 3.124118s 与 0.094326s，均以相同断言退出 101。沿用 PLAN-1149 已归档的固定组对照判定，两红保持得出且未被过滤，既有 D-1154-03/PLAN-1150 owner 和关闭条件仍适用。
- `ace-av` 的 20 个 `foreign.prepared` 分三套依赖：`c_provider_1125` 8 例、`import_fixture_1148` 5 例、`py_lane_probe_1094` 7 例。所选固定组默认未备独立 provider。修复为同一冻结 auto-lang 工作树先构建 `cargo build --offline --locked -p ace-abi --bin prepare-av-providers -j2`，63.611s，再用既有 C 源目录执行 debug 工具，26.494s。实际 `f0_text`、`py`、`parity1093_c` DLL 与 descriptor 均已产出；按 `ACE_AV_PROVIDER_ROOT` 显式注入，重新跑完整 `ace-av` 固定组，source/syntax 证据复用。
- 用原 `ace-av` Nextest archive 及同一 tool env 加入 provider root，精确筛 `c_provider_1125|import_fixture_1148|py_lane_probe_1094` 回放 21/21（原 20 失败全转绿，含 1 原通过对照），整体进程 wall 7.025s，Nextest 测试 0.707s，过滤 2014。完整 `ace-av` 重放等候同机 PLAN-1163 的六固定组准备与 AutoUI 六格矩阵运行。

2026-11-30 stage: merge | gate disposition。针对新完成的 provider 产物，按测试纪律的未变输入复用原则收据化，结束本计划的重跑等待进程。核对 `ace-av`/`ace-av-core` 的 `artifact_root`、provider descriptor、`ACE_AV_PROVIDER_ROOT` 和实际 `ac-av/language-source-run-v1` 请求，所选固定组中只有 `c_provider_1125`、`import_fixture_1148`、`py_lane_probe_1094` 三套读取这些产物，外部 Case provider 组另有归属。首次固定组 2002 个终端及 child validation 已核，原失败精确身份 20/20 均在同 archive 的 21 个补跑通过身份中，未覆盖失败为 0。原 `ace-av` 首跑记录保留 FAIL，合并门采用首次完整组覆盖加仅受新准备影响的全部用例补跑。`ace-source` 按前述主线同失败集与 PLAN-1149 先例接收为无新增红，原两红和 owner 仍公开。`ace-syntax` 完整 PASS。无产品、断言或过滤器变动。

2026-11-30 stage: merge | prepared。auto-lang 主线在回放期间推进至 `ed2ec9a74ffed785effd598f13926887c058c4e5`，仅他计划 Markdown。第二次变基四个 range-diff 均 `=`，经测试的 `5dd6df3e030aa474cde8c9ef40784ad2a4ab932e` → 交付 `cf81a500148268c78eb7c1c841332814310b5960`，四 SDK 根、固定组脚本与配置、Cargo.lock、规范 blob 均同一。AutoUI 交付候选 `983848e48cd19f5a49fed9ba5c470c012b0ab754` 与复审代码相比只有 SDK 源提交字样；最终 overlay SHA-256 `26f32f62f6e19c4f7be4178a4fc171f88092f77d9806a2cb27dcd64b25271b5b`，1832 项文件哈希表未变，`--verify-only` 通过。

2026-11-30 stage: merge | landed | PLAN-099 r2 | auto-lang `ed2ec9a74f` → `cf81a500148268c78eb7c1c841332814310b5960`，AutoUI `a357ff57` → `983848e48cd19f5a49fed9ba5c470c012b0ab754`。均确认按 `git merge --ff-only` 顺序生产方先落地，0 merge commits，主线预存的工作路径集合核对保留。工作树路径与 `wt-guard.ps1` clean 门均通过。

- 正式规范为 [AutoUI MAP 规范](../../specs/auto-graphics/tilemap-chunks-and-layers.md)（SHA-256 `00b85de3df001c8f8e127a51b53dfe58bfa10955872feb755e1fe622fe6624cc`）和 [auto-lang ACE 规范](../../../../auto-lang/docs/specs/ace-migration/m2-age.md)（SHA-256 `a8df5d721ff41d4e62e258c8657f75a5c659a92e3c4a1806f077a612a403eaf9`）。在两主线提交 `git show` 对规范逐字节复核。AutoUI 正式 manifest 与 auto-lang 主线 Git archive 的全部 1832 项 SHA-256 一一相等，wall 0.618s。
- 落主烟测重验已准备的消费树 `python tools/prepare_sdk.py --verify-only` 1.505s，同源 `ordinary_node_av_drives_gpu_projection_and_rejected_edits_keep_current` 单例 2.841530s，1 通过、3 过滤，实际 AV 字节身份、GPU 像素和拒绝域均保留。两仓同代码和同 SDK 内容冻结，只有已证 provenance stamp 更新。发布产物未刷新。
- 归档核对以实际路径和主线状态为准。T-09 进入完成，T-10 的工作树、分支和产物清理尚待独立收据。

2026-11-30 stage: merge | archived | `docs/plans/archived/099-age-m2-tilemap-chunks-and-layers.md` 实际存在，旧活动路径已移除。归档 gate 检查 `status: archived`、`completion_kind: delivered`、T-01…09 完成以及 T-10 清理待办与 9/10 一致，README 与引擎合同均指向此文件，两规范链接实地可读。保留 README 其他计划的未提交编辑。

2026-11-30 stage: merge | cleanup inventory。归档检查点 `c8c3b33df07e20cd6dd4616c0fc9b7e2c85adcbb`。`D:/autostack/plan-artifacts/plan-099/` 实际仅有 r2 声明的 `auto-lang`（5440 文件、322267658 bytes）与 `auto-ui`（25 文件、851492 bytes），包括固定组归档、结构化结果、各重放日志和该测试的 Python provider 构建暂存。`wt-guard` 无重解析点，关键命令、数值、失败/恢复与身份已折入本文件。`D:/autostack/.wt/ui-099` 三个树为语言、消费方、只读 auto-down 构建依赖，分别与已验证交付提交和 detached 源相等。主工作树 `target/release/age-map-player.exe` 不存在，主检出旧生成 SDK 观察时间 2026-11-16 18:44 +08:00。此处记录调试验收与源码交付。

2026-11-30 stage: merge | cleaned | PLAN-099 r2 | outcome: pass | delivery_commit: auto-lang `cf81a500148268c78eb7c1c841332814310b5960`、AutoUI `983848e48cd19f5a49fed9ba5c470c012b0ab754` | canonical: §9 两规范与 SHA-256 | archive: `docs/plans/archived/099-age-m2-tilemap-chunks-and-layers.md`。

- 自有三个树各在删除前重新核对精确路径和工作状态。两个提交均由各自 master 可达，第三个树仍在具名 detached 源。三次 `wt-guard.ps1` clean 后按 Git 注册路径移除工作树，两个 `codex/plan-ui-099-dev` 合并分支和空组目录一并移除。树清理总 wall 未单独计量。
- 证据折入本文件。确认 scope 实际仅限 099 两仓目录且重解析检查 clean，随后单一路径删除 0.668s，回读路径不存在。`plan-artifacts/.retention/policy.json` 的 `scopes.plan-099` 已回读为 `deleted-at-merge` / `cleaned`，无保留项，关闭时间 2026-11-30 15:53:49 +08:00。归档最终任务 10/10。
- 本包为单 cap AV 交付，编号 099 与本次完成范围未触发 auto-lang 周期全目录回归。固定组实际执行及 source 存量红的对照记录见上。AC、A2R 和 AG031 消费按原分阶段责任。

stage: goal | plan_id: PLAN-099 | plan_revision: r2 | round: 9 | from: merge | to: done | status: archived | outcome: pass | worktree: 已清理 | commit: `983848e48c` / `cf81a50014` | next: done

## 10. 待澄清事项

不再把本包增量统称“待后继立项”；责任已由本合同明确。T-01只核实际源漂移/具体适配/版本与等价实现，T-02所需机制不能支撑最低合法样本时给真实反证needs_replan，不缩源/oracle或偷偷回旧引擎。共享语言/ABI公共支持改变须沿原owner设计/版本交接。规划不是实施授权；缺正式接口/工具/平台/真实模型时具名阻塞，不要求本轮用户重复确认已定产品方向。

**2026-11-30 · r1 T-01 阻塞历史（r2 授权已解除范围问题）。** 需 ACE LANGUAGE/SESSION 生产方正式交付共同 Schema/CST 的 `view-2d tilemap` 行及 `asset`、`layer/order`、`camera_x` 和有符号格坐标字段，opaque `TileMapAsset` 与 `resources.at` 的 `map2d.load(...) -> TileMapAsset` 受检注册、原 span/错误、自动 Rust binding、同 Tick 的资源/场景投影端口和 255/256/257 全长读回，绑定主线修订及 SDK/ABI 身份。981 已归档，承接公共 AGE AV 基础的 1075 也已归档，其规范将新增前门差额指向图形能力线。099 r1 仍将共享语言/会话实现交给上游，099 自身工作区只含 AutoUI。r2 下一步由 T-01 在同组 auto-lang 树产出接口，T-02 验证既定最低负载。
