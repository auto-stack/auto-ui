---
plan_id: PLAN-090
status: archived
completion_kind: delivered
feature_name: MediaPlayer 与 TransportControls 通用媒体播放
author: [Codex]
created_at: 2026-11-14
updated_at: 2026-11-30
plan_revision: 3
current_step: 8
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/media-player.md]
touched_goals: []
---

# PLAN-090 通用媒体播放与播放控制条

## 0. 变更摘要

从020 Music Player和030 Video Player抽取MediaPlayer / TransportControls正式包。用于附件试听、教学视频、普通音视频预览，复用现有受控video/mpv/浏览器媒体链，不建设新播放器内核。路线CL-17，见[组件库strategy](../../design/autoui/component-library-extension-strategy.md)。正式包与 020/030 迁移已交付。r3 首批交付 Windows 原生 VM 与 Vue 浏览器，Linux 原生交付转入后续验收，见 §10。

## 1. 目标

音频/视频播放暂停、进度定位、音量/静音、倍速、时长/当前位置、加载/结束/错误状态，普通控件和键盘/MCP均可操作。首批 Windows 原生 VM 与 Vue 浏览器保持相同的受控语义。两轨各使用至少一份 PCM WAV 音频和一份已核定编码的 WebM 视频验证真实解码与回灌。Vue 浏览器门在 Windows 执行。Linux 原生交付延后，沿用相同的行为合同。

非目标：新解码器、媒体库扫描、播放队列业务、剪辑/波形/时间轴、直播/DVR、字幕编辑、DRM、跨进程共享播放器、多窗口画中画和全屏宿主重构。组件不保证所有媒体扩展名都能解码。

## 2. 架构方案

消费方提供已授权URI和播放状态 → 原video受控契约 → native mpv / Vue媒体元素 →真实时间/状态回灌→消费方。TransportControls只发播放/seek/音量等请求，不用timer伪造播放进度；MediaPlayer组合视口与控制条，保留业务状态owner。新增`packages/media-player/`。

控制下行与引擎回灌分开：seek target及其修订不是currentTime，不能每次timeupdate重新seek。默认每实例独立媒体身份；显式共享必须绑定同App/session及引用寿命，不延用示例字面key造成全局串音。

## 3. 技术栈

现有 `.at`、progress/onseek、video、mpv engine/contract/channel、Vue受控媒体、主题/MCP；不新增全局媒体服务。首版数值操作可用标准控件，087不是硬依赖。音频继续复用020的受控video媒体路径，保留非零生命周期挂载需求，不声称原audio标签已具备完整native能力。

## 4. 需求分析与背景调查

用户于 2026-11-30 授权延后 Linux 交付。r3 保留 Windows 原生 VM 与 Vue 的既有行为、视觉、回归和用例时限。AutoUI 按原流程实施、复审和交付，无新增跨仓修改或发布应用授权。执行树基线为 `b436658a`，实现提交为 `38191fe1`，证据提交为 `ec8ddf72`。用户同日授权继续执行至 PLAN-090 r3 完成，涵盖 Windows 原生和 Vue 实施验收、独立复审、合入、归档及守卫清理。固定的 AutoLang 修订 `0274a41f1e` 在 Linux 构建 `ace-av-core` 时首报 `platform_io.rs:4216` 的 `E0407`，共 26 个编译错误。

已读Specs索引、native验证、结构/主题/示例归属。当前无正式MediaPlayer组件Spec；示例SPEC中的旧媒体服务路径不能当作当前owner事实，T-01须核对实际pac依赖与可运行后端。某些文档引用的`crates/auto-media-core/tests/fixtures`在当前UI仓不存在，不将此假路径写为已有fixture。

| 已核路径 | 事实和复用点 |
|---|---|
| `examples/ui/030-video-player/src/front/{controls.at,viewport.at,player_store.at}` | 已有真实回灌/seek比例，controls直接依赖应用store，须改正式受控接口；controls SHA256 `8B944DA9B1609FF30F6963988646197317D305EFB11D31AC840B0D81D7D50B5A` |
| `examples/ui/020-music-player/src/front/{viewport.at,controls.at,player_store.at}` | 音频用video通道，1×1非零挂载避免引擎被裁掉；现key为media，抽包须按实例隔离 |
| `crates/auto-ui-runtime/src/ui/mpv/{contract.rs,engine.rs,channel.rs}` | volume=0…100、时间float秒、rate倍速、seek目标变化才下发及generation已有机制 |
| `crates/auto-ui-runtime/tests/{video_contract,mpv_contract,mpv_channel,mpv_engine}.rs` | 现有实际接线和后端回归目标；环境要求逐项核定，不以模型测试替代解码 |
| schema video/audio与`ui/iced/video_uplink.rs` | audio声明fallback不等于通用音频组件已交；保留原video兼容 |

## 5. 详细设计

- MediaPlayer与TransportControls按r2接口接收受控状态并发普通请求，T-01验证真实媒体链能承接，不让正式包import示例PlayerStore。
- 下行音量0…100、进度/时长秒、倍速与旧contract一致；以seek请求序号变化触发一次定位，而不是每次timeupdate或只看目标数值变化。反复渲染不得钉住播放或重置音量；回灌状态是实际引擎确认，不是请求即成功。
- 首版默认暂停，用户/MCP普通播放动作后开始，Vue沿真实浏览器播放限制；拒绝播放给出可恢复错误，不用全局关闭自动播放策略作通过证据。duration未知/不可seek时禁用定位；seek范围夹取到已知范围，非法数值具名拒绝。
- 提供播放/暂停、静音、音量加减、进度和可编辑定位时间的普通入口；按钮/键盘/拖动共用请求链。倍速候选按现有引擎已支持范围固定并展示，不能假装应用成功。
- 换src/seek/关闭按现有generation拒绝旧帧、旧time/end/error；错误不假装ended并跳到别的媒体。两个默认实例独立；卸载一实例不暂停或释放另一个，显式共享依原owner引用计数。
- 空src、加载、暂停、播放、结束、加载失败、后端不可用分别可观察。组件不扫描磁盘、不持有鉴权凭证、不把URI当shell路径。格式/缺libmpv/音频设备错误有明确能力反馈。
- 020和030都迁正式控制条及媒体包装，删除其控件对store的直接依赖；列表/收藏/目录仍归各应用。原声道/媒体服务不迁仓。
- 自动音频门允许静音或虚拟输出但必须真实解码、时钟/时长和引擎属性可观测；不以timer/mock PASS证明播放，不声称验证物理扬声器。视频用已知帧颜色/位置证明显示随seek变化。

### r2 执行接口与样例

按用户2026-11-14再次审核与样式参考要求细化；先读[执行与视觉指南](../../design/autoui/common-components-execution-and-visual-guide.md)中090布局/状态。视频和音频均复用同一受控媒体通道，不增新解码器。

| 接口 | r2合同 |
|---|---|
| MediaPlayer props | `src/resourceId/resourceRevision/label:str`, `revision:int=0`, `mediaKind:str="video"`（audio/video）, `paused:bool=true`, `volume:int=100`, `muted:bool=false`, `rate:float=1`, `seekPosition:float=0`, `seekRevision:int=0`, `sessionKey:str=""`（默认实例独立） |
| TransportControls props | 上述公开控制值加实际`currentTime:float=0`, `duration:float=0`, `seekable:bool=false`, `playbackState:str="idle"`, `disabled:bool=false`；不能把currentTime当seekPosition |
| 请求 | `requested(str)`，如`{"seq":4,"baseRevision":2,"action":"seek","position":10,"resourceId":"clip-a","resourceRevision":"1"}`；action取play/pause/seek/volume/mute/rate，参数按action固定类型 |
| 回灌 | `observed(str)`提供真实资源身份及state/time/duration/volume/muted/rate中已观测字段；不得根据请求提前伪造确认；错误用`error(str)`含code/message和资源身份 |
| 状态/能力 | idle/loading/paused/playing/ended/error/unavailable；duration未知或非正时seek禁用；倍速首版候选0.5/1/1.5/2，后端拒绝必须显示失败 |

Parent在接受seek请求时原子更新seekPosition与seekRevision；**即使position仍是10，只要新用户请求也增seekRevision**。MediaPlayer将每个新seekRevision恰好交给引擎一次；timeupdate和普通重绘不增它。现有`MediaContract`按last_seek_target数值去重，不能直接照搬为新公共请求协议；其position=None会清除last_seek_target，可作为候选适配接缝，但必须证明清除/再次请求确实依序到达引擎。T-01验证最小兼容适配/可选请求token，并保持旧video无token行为不变。渲染epoch也不能当seekRevision，否则每帧都重定位。

资源身份换代失效旧time/end/error/frame；currentTime回灌不会自动推进受控目标revision或重建引擎。play/pause是明确动作，不用toggle请求解释旧状态。volume超0…100、非有限seek/rate及非候选rate给具名invalid_control；有效seek夹取已知duration，未确认状态显示pending而非假paused/playing。

MediaPlayer可保留引擎实际状态的只读投影供内置TransportControls显示，并向外转发observed；这不是另一套请求状态。外置TransportControls由应用将同一真实观察值传入。任何观察值都不能自动重新变成requested，也不能用本地时钟预测成功。

requested参数固定：play/pause无额外值；seek用`position:float`；volume用`volume:int`；mute用`muted:bool`；rate用`rate:float`。observed的实际时间字段统一`currentTime`，能力字段`seekable`，状态字段`state`；总带resourceId/resourceRevision，其他值只在真实观测到时给出。这样020/030适配无需各自猜`value`或`position`的含义。

音频视口保持可驱动真实引擎的非零挂载，不照抄0×0隐藏；默认sessionKey为空时按真实App/组件实例分配，020显式共享只能在同App受控owner里复用，不跨App使用全局"media"。关闭/换源应按owner撤销回调和引用，不能杀共享消费者。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/media-player.md | 示例耦合控件→正式受控播放/定位/单位/能力反馈 | 媒体预览复用 | AC-01,AC-02,AC-03 |
| SD-02 | add | docs/specs/ui/media-player.md | 引擎 generation、实例寿命、MCP 和真实音视频证据。首批支持范围为验收通过的 Windows 原生 VM 与 Vue，Linux 原生标记待验收 | 固定已验证能力和平台范围 | AC-04,AC-05,AC-06,AC-08 |

执行树`D:/autostack/.wt/ui-090/auto-ui`、分支`codex/ui-090-media-player`。实现和独立复审在同一工作树依序进行。

## 6. 测试设计

`examples/media-preview/`、`crates/auto-ui-tools/tests/media_player_component.rs` 和 `tests/product/verify_media_player.py` 已在实现提交中。产品脚本以 `--prepare` 生成隔离夹具和前端材料，再用同一组 `--auto-bin/--ui-tool-bin/--out-dir/--backend native|vue` 参数运行。T-01 已核对片源来源、摘要、编码、后端、libmpv 和浏览器。实跑记录见 §9 和证据提交中的 `docs/reviews/plan090/evidence.md`。

V-01 至 V-06 的首批产品轨为 Windows 原生 VM 和 Vue 浏览器。各用例继续使用所属轨道的真实行为判据，包括 Windows 的原生窗口、MCP 和进程释放，以及 Vue 的浏览器控件及真实媒体元素回灌。Linux 原生轨记为 `not_run`，恢复条件见 §10。历史正例、失败和耗时按实际工具身份留存，结论限于当次运行范围。

| Case ID | AC / 实际入口 | 区分性断言 | work owner / 范围 |
|---|---|---|---|
| V-01 | AC-01,02 正式包普通play/pause/seek/音量/倍速，连续重绘 | 精确请求/真实确认值；播放自然推进，重绘不反复seek；暂停稳定，目标seek到已知视频帧 | T-02/03/05 |
| V-02 | AC-03 PCM WAV+核定WebM、损坏/过期URI、未知duration/缺后端 | 真实解码时长/状态/音频参数，视频帧像素变更；错误可恢复且不假ended；不可seek准确禁用 | T-01/04/05；声明格式 |
| V-03 | AC-04 A切B、seek、旧end/time/frame、双实例及关闭一个 | 旧回灌不串源、不误推进队列；另一实例仍播放；当前MCP正例成功，旧action拒绝 | T-03/05；实际generation和引擎引用 |
| V-04 | AC-05 020/030实际列表选择→普通播放控制→后端/画面 | 媒体身份、音量/进度/画面与选中条目一致；不再依赖全局store控件；无双引擎串音 | T-04/05 |
| V-05 | AC-04,06 Windows 原生 VM 和 Vue 浏览器，主题/小窗、移根、退出重开 | 实际控件树和可读状态、引擎退出、owned 进程与端口释放、新会话再次真实解码 | T-05/06。首批任一必需 runner/backend 缺席时仍待验证 |

先准备已绑定源码的 debug 工具、媒体夹具及测试二进制。Windows 验证使用带 `ace-vue,auto-ui-runtime/mpv-widget` 的 UI 工具，并记录 `AUTO_MPV_LIB` 路径和库摘要。

- 用 `cargo test -p auto-ui-tools -p auto-ui-runtime --features auto-ui-tools/ace-vue,auto-ui-runtime/mpv-widget --test media_player_component --test video_contract --test mpv_contract --test mpv_channel --test mpv_engine --no-run` 准备测试目标。执行对应二进制并记录结果。为 MPV 通道的帧签名检查提供逐帧变化的片源，保留真实解码和纹理读回断言。
- 用 `python tests/product/verify_media_player.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <isolated> --backend native` 运行 Windows 原生轨，Vue 在独立目录以 `--backend vue` 运行。两轨记录真实解码、负例及关闭证据，缺 libmpv 的旧测试自跳过路径仍须单独记录。

保留源/工具/库/浏览器/fixture摘要、NVM窗口/操作/读回/失败对照及正常退出重开，Q-01受影响文字项关闭。测试不用物理前台焦点或直接写播放器状态代替普通操作。独立最终review在同树独立上下文，不在本轮创建会话。

### 补充验证与续跑入口

- **V-06**（AC-02/03/06，work，T-02/05）：播放到20秒→用户定位10秒→继续播放→再次输入10秒，第二次必须真正定位；未有新seekRevision时连续重绘/回灌不重复定位。配真实帧/时钟断言，并按指南§3.2验证paused按钮/文字一致、未知时长、错误及小窗。
- Vue借用旧030 Playwright结构时必须去掉其用户E盘依赖及`--autoplay-policy=no-user-gesture-required`；PCM WAV和WebM使用自有可再分发夹具。保留真实策略，普通点击Play后才能起播；缺后端/编码不被UI模拟时钟掩盖。
- 从执行树 `ec8ddf72` 继续 T-04，先复验 020/030 在当前工具下的 Vue 列表选择、播放和回灌，再进入 T-05。Windows 产品脚本最近整套耗时 11.774 秒，Vue 最终复验在浏览器就绪阶段超时。保留单例和整套验证脚本的 10 秒门限，并补齐帧、错误、视觉和退出重开证据。

## 7. 验收标准

| ID | owner_stage | 关闭依据 |
|---|---|---|
| AC-01 | work | 正式包真实导入、原video契约及移根兼容，无示例store依赖；V-01/05 |
| AC-02 | work | 请求/回灌/seek差量/时间音量倍速语义正确，连续重绘仍自然播放；V-01 |
| AC-03 | work | 已声明音频/视频真实解码与失败/能力反馈区分，不用timer假值；V-02 |
| AC-04 | work | MCP/键盘、generation、双实例/关闭释放及旧动作安全；V-03/05 |
| AC-05 | work | 020和030普通选择/播放业务身份及真实反馈通过，共用正式控件；V-04 |
| AC-06 | work | Windows 原生 VM 与 Vue 的视觉、移根、退出重开、后端身份证据齐全，受影响的 Q-01 闭环。见 V-05/06 和执行视觉指南 §3 |
| AC-07 | review | 对固定 reviewed commit 独立复核 Windows 原生 VM 与 Vue 的 AC-01…06、规范增量和真实解码判据，两轨必需门全部通过 |
| AC-08 | merge | 核验 Spec、交付、归档、路线与实际清理收据，记录已验收平台并保留 §10 的 Linux 后续入口 |

## 8. 执行步骤

有会话任务工具时，复工前登记下列任务 ID 并恢复已验证完成项。

- [x] T-01 核定播放链和夹具
  - owner_stage `work`，无前置。`docs/reviews/plan090/decisions.md` 记录实际后端、片源、回灌、实例 key、音频挂载、runner 与 Q-01。运行实际音视频解码与换源探针，对应 AC-01…06。
- [x] T-02 接入受控播放与控制条
  - owner_stage `work`，依赖 T-01。`packages/media-player/` 公开控制状态与 TransportControls 请求复用原合同。V-01/02 和原 video/mpv 回归核查回灌与定位请求分离，对应 AC-01…03。
- [x] T-03 接入组合播放器与实例生命周期
  - owner_stage `work`，依赖 T-02。组合媒体视口和控制条，适配 MCP、键盘和 generation。V-03 核查旧回灌、双实例、共享和关闭对照，对应 AC-04。
- [x] T-04 验证 020/030 的正式包迁移
  - owner_stage `work`，依赖 T-03。媒体预览示例和 020/030 迁移已入实现提交。按 V-04 验证两例在 Windows 原生 VM 和 Vue 的实际列表选择、播放操作和后端读回，核对控件无示例 store 耦合。Windows 原生和 Chrome 已分别从应用列表选中 fixture，由应用实际 /api/media/stream/<id> 路径完成真实播放/暂停并读回时长，见 §9，对应 AC-05。
- [x] T-05 完成 Windows 与 Vue 产品验收
  - owner_stage `work`，依赖 T-04。运行 §6 命令覆盖 V-01…06 和必要的原后端回归。真解码、负例、退出重开及视觉证据齐全，产品用例与整套验证脚本均满足 10 秒时限，对应 AC-01…06。
- [x] T-06 核对证据、文档与规范增量
  - owner_stage `work`，依赖 T-05。README、`docs/reviews/plan090/` 和 SD-01/02 记录接口、可运行例、视觉说明、后端指纹和 Q-01，写明首批平台及 Linux 原生后续验收，对应 AC-06。
- [x] T-07 独立复审首批交付
  - owner_stage `review`，依赖 T-06。在同一工作树暂停实施写入，在固定提交上复核 AC-01…06 和规范增量，失败回 work，对应 AC-07。
- [x] T-08 合入、归档并核验清理
  - owner_stage `merge`，依赖 T-07 通过。核对最终 Spec、归档、路线、已验收平台及实际清理收据，在归档及路线保留 §10 的 Linux 原生后续入口，对应 AC-08。

## 9. 复审记录

2026-11-14：stage: new；PLAN-090 r1；outcome: pass（规划可交接）；next: work，T-01。新增T-01…08、AC-01…08、SD-01/02，0/8；拟议代码/测试未执行。

2026-11-14修订交接：stage: new；PLAN-090 r2；outcome: pass（合同可进入T-01，非实施后独立复审通过）；next: work。依据[本轮复核记录](../../reviews/component-plans-087-093-2026-11-14/README.md)处理F-01/F-05/F-09/F-10，补§5接口/数据/状态、§6 V-06及视觉交接，AC-06同步加强；T-01/02/03/05/06执行仍按原8任务计数，当前0/8。Spec增量沿SD-01/02并纳入r2细节。本轮只读源码并修订计划/设计/图片资产，未运行产品门。

2026-11-30：stage: work；plan_id: PLAN-090；plan_revision: 2；outcome: blocked（完整验收）；worktree_path: `D:/autostack/.wt/ui-090/auto-ui`；branch: `codex/ui-090-media-player`；base_commit: `b436658a8dc860219b1ddf17e8cf6660ba1ce5fb`；code_commit: `38191fe1e27068f27e2ee1dd70a6a0131c949af6`；evidence_commit: `ec8ddf722d7c53afb2254e377d6b3c014bbc3863`；dependency_revisions: auto-lang `0274a41f1e` / auto-down `456c86ac` / auto-web `5d974063`；task_ids: T-01/T-02/T-03 完成，T-04/05/06 继续，T-07/08 待独立复审及合入；evidence: 执行树 `docs/reviews/plan090/{decisions,evidence}.md`，Windows 真实播放、同值 seek、共享寿命和旧 MCP 动作已验证，020/030 native 实际读回通过；blockers: Linux 的固定 auto-lang 修订编译 `ace-av-core` 报 E0407 等 26 错，产品边界前退出，需可构建的 Linux 依赖版本。Windows 最终产品用例 3/3，整体 11.774 秒超 10 秒。Vue 先前功能通过，最终浏览器就绪超时。T-04 最新 Vue 复验以及 T-05/06 的帧、视觉、缺后端和重开门保持待验证；next_responsible_role: work。

2026-11-30 r3 修订交接。stage: new | PLAN-090 r3 | outcome: pass（修订可进入 work）| next: work，T-04。用户授权延后 Linux 交付。受影响项为 V-01…06 的平台范围、AC-06…08、T-04…08 和 SD-02。r2 的执行结果及阻塞作为历史证据保留。执行进度维持 `executing`，3/8。

2026-11-30 r3 执行续跑，用户授权推进至完成（§4）。T-04 使用 t04/run-consumer.py <020-music-player|030-video-player> vue、真实本地 Rust 后端和 Chrome 普通列表控件，当前 UI 工具 SHA256 2b2bb188be211073e997861fb5cbc28dc6c544ee1bc516e474fb3c75fecb4ec1。020 读回 0.303 / 20 秒，030 读回 0.305 / 24.008 秒，每例只有一个加载中的媒体元素，且普通暂停经真实 paused 确认。原生 020/030 真实扫描、播放和暂停证据复用 §9 的 work 交接，当前修订未修改两例控制台接线。原始 t04/020-vue-r3.log SHA256 a07e31b950588b93f03c403f08689b338be44a4dd04f2fcb030308c8e63f3477，t04/030-vue-r3.log SHA256 9d2501c333e3cc495eed4123bf3bf29d5019ab1ae7924144d187c4b80e300965。T-04 完成，T-05 继续，4/8。

2026-11-30，stage: work | plan_id: PLAN-090 | plan_revision: r3 | outcome: pass | worktree_path: D:/autostack/.wt/ui-090/auto-ui | branch: codex/ui-090-media-player | base_commit: b436658a8dc860219b1ddf17e8cf6660ba1ce5fb | code_commit: 9a09f21a8293c9293c079dd802923c0e0752c8fd | dependency_revisions: auto-lang 0274a41f1eefdf1df366e8e433ce4a4ac88e4016 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e / auto-web 5d974063ba0d44c6052de0432c211595867f9d45 | task_ids: T-05、T-06 完成，6/8 | next_responsible_role: review。候选 Spec 为工作树 docs/specs/ui/media-player.md。已冻结工作树，等待 T-07 独立复审。已完成 AC-01…06；Linux 原生按 r3 延后。合入与清理仍待 T-08。

| 工作验证 | 结果 | 准备 | 测试工具墙钟 / 归档核对 |
|---|---|---:|---|
| verify_media_player.py --backend native | 5/5 | 0.565 秒 | 整套 9.723863 秒；内部 9.604100 秒；启动 1.499 秒、首窗清理 0.544 秒 |
| verify_media_player.py --backend vue | 5/5 | 18.094 秒 | 整套 3.720758 秒；内部 3.515265 秒；启动 1.024 秒 |
| verify_media_player.py --backend native --expect-unavailable | 1/1 | 复用 Native 准备 | 整套 2.617121 秒；内部 2.428531 秒 |
| relocated_media_preview_compiles_with_official_components | 1/1，重定位正式包入口 | 稳定 debug/test 构建合计 71 秒 | 2.134 秒，实际用例与清理 1.763 秒 |
| video_contract / mpv_contract / mpv_engine / mpv_channel | 4/4、15/15、11/11、10/10，无真实回归跳过 | 同上 | 0.747、3.556、1.337、2.407 秒，组墙钟 8.058 秒 |

新产品用例时间（Windows / Vue，秒）为 WAV 加载与实际音量倍速、播放暂停 1.972429 / 0.486245；WebM 的 20 秒蓝帧、两次 10 秒定位及红帧 2.231531 / 0.781051；双实例及旧控件失效 0.451529 / 0.233556；损坏与 HTTP 410 及清空 0.808592 / 0.192925；归属资源释放后重开 1.736843 / 0.301731；独立缺库 2.095478 / 不适用。原生窗口采集改用按 DPI 获取所属 Win32 窗口合成内容，Chrome 使用独立准备的 dev 产物。较早内部超时 12.320、10.145、10.273 秒已保留，当前修订外部墙钟通过。发现或其他清理未独立计时。

产品和回归收据路径相对 D:/autostack/plan-artifacts/plan-090。r3-accept-native/result.json SHA-256 c8a19e98498feb77b2bff3f73ea011dd9a7c89893587bcbf9926d998f33a0246，r3-accept-vue/result.json SHA-256 d6593ee013ff84204c4a71995f9d888b30fd0397fd94b1185eb727bb56115f6f、r3-accept-native/unavailable-result.json SHA-256 3d1c83cb9c6d15cfef8e2d8af8e033bb780ad5a8468771869020df6dd6e4a4dd。r3-runtime-summary.json SHA-256 5de2dd8c0ace11aee76ed8be8e3890198101d75ae3e148d62bc173b5bfe993c6。工具 SHA-256 150643f9fe77ee40861119a9b736efdf1e4f0c34bf1c002099153b928b9d1a2e，libmpv SHA-256 673e6397920ab64a9c5b3a618f7f16d38854efe72b58665f1f84e4e873b763a4。缺库的旧 mpv_engine 单例输出 SKIP，不作为产品证据。

共享会话复验中两处 Windows 挂载均读 0.917 秒，关副视图后保留的时钟继续到 1.167 秒，只有一次引擎创建。Vue 关闭副视图仍为同一 HTMLVideoElement，时钟 0.408→0.812 秒。Native、Vue 日志摘要分别为 ba0e86929db62c9e328d51493b093227111a1685ff7e823a1a51defae3ecdc6c 和 76663d54f5e43d67f1dee9acb880071380449a45965734ea139834f397937994。Q-01 在 420×560 窄窗和 200% DPI 核对了实际字形、时钟、错误、明暗与焦点，原生可滚动到音量、倍速并应用，Vue 验证优先控件完整可达。原生无独立 hover 视觉，Vue 验证真实 hover/focus 命中。完整命令与原生窗口证据见工作树 docs/reviews/plan090/evidence.md。

stage: goal | plan_id: PLAN-090 | plan_revision: r3 | round: 1 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-090/auto-ui | commit: 9a09f21a8293c9293c079dd802923c0e0752c8fd | next: review

2026-11-30，stage: review | plan_id: PLAN-090 | plan_revision: r3 | review_scope: final | reviewer_context: /root/independent_review | reviewed_commit: 9a09f21a8293c9293c079dd802923c0e0752c8fd | outcome: needs_fix | status: executing | next: work。固定执行树、三项依赖和 Spec 源摘要已核验。AC-01、AC-03 通过；AC-02、AC-04 失败；AC-05、AC-06 待补证据；AC-07 未通过，AC-08 待合入。T-04…06 重开，3/8。

| Finding | 复审判据、复现与关闭条件 |
|---|---|
| R090-01 / AC-02 V-01、V-06 | 两端先定位到 23.5 秒，再普通播放至结束。Windows 结束后仍启用定位但按 10 秒后停在 23.5 / 24.008；Vue 正常抵达 10 秒红帧。probe review-r3/review_eos.py，Native 5.259906 秒失败、Vue 3.071749 秒通过。应在相同媒体代际能从结束状态定位，仍暂停并显示实际时间/画面，普通有活动文件的定位语义不退化。 |
| R090-02 / AC-04 V-03 | Windows 捕获 WebM 的播放 ID，换到 WAV 后旧 ID 仍成功播放 WAV。review-r3/review_action_hover.py native，4.661041 秒。丢弃旧动作身份，发现的新 ID 可按当前媒体正常操作，正常回灌仍保持同代动作 ID。 |
| R090-03 / AC-05 V-04 | 020/030 双端扫描、选中身份、真实时钟、暂停已有证据。补实际消费方音量以及 030 的帧判据，并记录修复后的工具身份。 |
| R090-04 / AC-06 V-05 | 两主题、窄窗、重开、Vue 悬停/焦点已核。Windows 需补准确命中播放按钮时的实窗悬停像素对照。 |

复审浏览器 DPI 2 的悬停/焦点探针外部墙钟 4.537467 秒，图像触发了真实 hover/focus 状态。该复审使用已准备的 debug 产物。PLAN-1168 在位构建，未启动统一回归。复审原始 Windows EOF 日志摘要 41b8f40544e5dbf13200f1cbaca1f1953fe1dc7488fff3639f5ee1082d4514b2，Vue EOF 2641223eb99d626bd0aad21ce13d6ff81934cd904fc28201047bb3ca03abcc8c，Windows 旧动作 5706d10365d6fee43aa488f8316d839ac0516db6ac646b26294905a67372cb01。

stage: goal | plan_id: PLAN-090 | plan_revision: r3 | round: 2 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-090/auto-ui | commit: 9a09f21a8293c9293c079dd802923c0e0752c8fd | next: work

R090-03/T-04 关闭。修复 Native 负向事件参数导致普通降低音量由 85% 落到 0% 的复现。正式控制条传方向并在 handler 计算目标。用修复工具 23afae1435646c28464c855319869c5fffbe4350e43b3b4bc459aa4206d4b036 及同组真实 Rust API 分别通过 020/030 的 Native 和 Vue。020 音量 85%→75%；030 80%→70%，两端均解码并读回起播红帧、14 秒定位蓝帧。真实扫描、206、当前流身份、播放/暂停均核对。Vue 先生成未压缩 development 前端，运行阶段用 Vite preview 的实际 API 代理，不包含前端或后端构建。Native 复验用 MCP 读真实音量投影及应用当前 URL；Vue 查 HTMLMediaElement.volume、paused、currentSrc 和视频像素。保留 020 Native/Vue 4.022/2.574 秒与 030 Native/Vue 4.146/4.030 秒。日志摘要见 t04/{repair-020-music-player-native-result.log:444c16444ee071b79e2cbfd708231d36941eb26fbeefaffa45d3c44b24ea1cd1, repair-020-music-player-vue-result.log:495828cb95b8365ea21b97796f0d20dc25435fc98609e22c31b7c79021b65c0e, repair-030-video-player-native-result.log:70feafc324bf9c3e60ee7ef42e02ea4853d277333864550fe91954de9f75abe8, candidate-030-video-player-vue-result.log:17d1c0f7768e8f5bef985ccd5ae637e3a021afe7a3adee8ca6061013754fcee5}。变更后的 Vue 定位显式读取输入值，Native 仍通过现有输入回调取得同一字符串。继续 T-05/06 修复后复验。

2026-11-30，stage: work | plan_id: PLAN-090 | plan_revision: r3 | outcome: pass | worktree_path: D:/autostack/.wt/ui-090/auto-ui | branch: codex/ui-090-media-player | base_commit: b436658a8dc860219b1ddf17e8cf6660ba1ce5fb | code_commit: cc9702e33cc33d636986a45faa1065af93f32640 | dependency_revisions: auto-lang 0274a41f1eefdf1df366e8e433ce4a4ac88e4016 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e / auto-web 5d974063ba0d44c6052de0432c211595867f9d45 | task_ids: T-04…06 复验关闭，6/8 | next_responsible_role: review。工具 SHA-256 23afae1435646c28464c855319869c5fffbe4350e43b3b4bc459aa4206d4b036。

| 发现 → 机制 → 实际闭环 | 最新证据 |
|---|---|
| R090-01 → EOF 后定位仍成立 → 原生重新加载同资源，真实能力可用后提交一次新定位版本，先前文件代际不复用 | 两轨以普通控件定位 23.5 秒、真实运行到 EOF、仍保持暂停地回到 10 秒，读回红帧。旧 seek、重复同值定位、legacy video 与 MPV 有活动文件的 seek 正例保留。 |
| R090-02 → 外部持有动作地址不能跨代 → 控制条保留同代绑定，媒体换代产生新绑定，原生按有参提交身份派发，事件也校验当前绑定 | A 的播放、定位、提交地址在 WAV B 生效后全部失效；B 降音量至 40% 后选择普通播放；Native 暂停 ID 在普通回灌期间稳定，正常触发暂停。Vue 观察旧 DOM 已脱离。 |
| R090-03 → 正式消费者音量和画面 → 方向型操作参数避免把 85% 写成 0%，Vue 从输入取文本 | 020/030 四个组合的对应真实回灌与帧读回见上一条，重定位包的真实生成再通过。 |
| R090-04 → Windows 悬停和动作命中 → 从正式 .at 控件编译、走 Windows VM 和同一 Iced 原生布局、命中、绘制；外部离屏驱动无需桌面焦点 | desktop_behavior.exe --exact actual_media_controls_paint_hover_in_the_native_renderer，2.921243 秒，单例 2.574 秒。840×1120 图像的变化只在播放按钮 (24,16)–(112,80)，RGB (13,20,37)→(25,35,50)，同一点点击产生动作。Diff 和截图导出走真实 wgpu 帧。实窗两主题与 420×560、焦点、Q-01、滚动、错误和正常关闭由完整产品脚本继续覆盖。 |

| 修复后执行范围 | 执行数 | 准备与墙钟 |
|---|---|---|
| verify_media_player.py --backend native / vue | 5/5、5/5 | 原生材料已显式准备，整套 8.021504 / 4.953697 秒；内部门 7.893513 / 4.765287 秒；启动 1.495 / 1.639 秒，原生首窗关闭 0.518 秒 |
| verify_media_player.py --check-eof-and-rebind --backend native / vue | 2/2、2/2 | 同一已准备 debug/dev 源材料，整套 7.479993 / 4.284970 秒；内部门 7.282000 / 4.032948 秒；启动 3.511 / 1.805 秒，原生关闭 0.544 秒 |
| verify_media_player.py --backend native --expect-unavailable | 1/1 | 整套 2.350036 秒，内部 2.234760 秒 |
| 原生 VM Iced 实际 hover、截图和点击 | 1/1 | debug/test 构建 180 秒，实测 2.921243 秒，单例 2.574 秒 |
| mpv_contract、video_contract、media_player_component | 15/15、4/4、1/1 | debug/test 准备 38.59 秒，墙钟 3.436522、0.588379、1.730507 秒。重定位单例 1.455 秒。 |
| mpv_engine、mpv_channel | 分别复用 11 和 10 例 | 只变更 managed 播放合同与控制身份，原生解码引擎、纹理上传/格式生效代码未变。 |

产品用例（原生/Vue，秒）：WAV 初加载与实际音量倍速、暂停 0.849727/0.571921；WebM 同值定位与真帧 1.930866/0.797493；默认双实例 0.487337/0.302564；错误和清空 0.386187/0.273711；退出重开 1.927289/0.564962；EOF 后定位 2.233916/1.173474；旧按钮与输入失效和新动作 0.987313/0.588380；原生坏库对照 1.969188。Vue dev 准备 39.398 秒。修复期间记录早期浏览器导航失败及关闭耗时，已改为显式关闭页面和上下文，保留旧失败收据。没有计入单项发现耗时；已实际测量的启动/清理列在上表。

当前产物相对 D:/autostack/plan-artifacts/plan-090。candidate-native/result.json SHA-256 b4c1263b6922590366336244d8b564b493abd613983612a16a7332add5c3af65；candidate-native/eof-and-rebind-result.json e134350a1258e0b6e6a85bb48130d50ef9a97eca99aa0c1672261b395cf9f377；candidate-native/unavailable-result.json 747e4f503a856eacca693ddd9544f8955e7045a3760704a4a08791aeec0064d0；candidate-vue/result.json a24a168b8e3e8b0d881a5c5077b5b01c068ccaef6fdf698e171fd5e97e3b6027；candidate-vue/eof-and-rebind-result.json aeed7af36041b7d75064a0de0b23a94424a9bb98ae1bb4863103c91ea996c221；native-rendered-hover.log 7cc97be0c0bd387532c51ed1e2e0d18242221a8211357d5b5406165a371daad3（截图前后 1e3115345bcc9098db9d810bcde50b6c7b55da0983442da5c7ad5abf856e9e5c / 4dcc36f7d9a5bcb47ebd8684890feecdf25fa6ebd2efb67108e608ebe5aed053）。候选 Spec 已补 EOF 和动作换代语义，局部链接 4/4，工作树冻结。

stage: goal | plan_id: PLAN-090 | plan_revision: r3 | round: 3 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-090/auto-ui | commit: cc9702e33cc33d636986a45faa1065af93f32640 | next: review

2026-11-30，stage: review | plan_id: PLAN-090 | plan_revision: r3 | review_scope: final | reviewer_context: /root/independent_review | reviewed_commit: cc9702e33cc33d636986a45faa1065af93f32640 | outcome: needs_fix | status: executing | next: work。R090-01…04 独立关闭。AC-01、03、04、05、06 通过，AC-02 的 Vue 点击/拖动仍失败，AC-07 留待修复复审。T-05/06 重开，4/8。独立实测 Native EOF+旧动作 5.583606 秒（子例 2.167583 / 1.073459），Vue 5.890140 秒（1.472273 / 0.597285），Native Iced hover 2.232226 秒（子例 2.079）。候选 Spec SHA-256 f24d6e7beb30b2a819702fa493cfa92c441a26094350959ef7fe5eb66e531865。

R090-05 / AC-02 V-01。固定 Chrome 先用文本 10 秒显示红帧，实际按下进度条 75% 并拖到 85%，媒体仍读 10 秒。独立探针 2.605941 秒、退出 1。原始脚本 review-r3/recheck-cc9702e/review_progress.py SHA 509fac126b1ad6cd1b7c0e6696dcb363757d1b10895191de5807104e18064fb9，日志 progress.log SHA 56072bdb67c6800e7db646439b6592c1b68137a0f0d2e8cb8566dddb1709d557。

第二次连续退回后的诊断检查点。旧定位验收全从普通按钮或 Enter 提交，未经过 Vue 专用 progress 生成分支。该分支只保存 handler 名，在脚本侧调用时丢失模板局部媒体绑定。修复须保留参数与事件发生时的真实分数，并限制拖动归属在当前进度条上。定向输入包含已复现的原生/浏览器普通文本定位正例、Vue 真实指针按下与拖动录像时钟/帧、Native 同一正式包比例动作、其余无绑定的老 onseek 生成与未声明 onseek 的静态进度条。以前两个独立 verdict 的同源材料为验收起点，证明修复对 R090-05 的故障可区分，再送复审。保留范围、平台和 10 秒门。

stage: goal | plan_id: PLAN-090 | plan_revision: r3 | round: 4 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-090/auto-ui | commit: cc9702e33cc33d636986a45faa1065af93f32640 | next: work

用户解锁后补拍实窗。R090-04 实窗 420×560、192 DPI，同一点悬停由 RGB (255,255,255) 变为 (241,245,249)，并通过实际点击播放确认命中。随后坐标已核的进度条 75% 原生按下同样停在 0.25 秒。查原生 progress 适配将第二个坐标占位一并发给只接受一个比例量的消息，绑定后实际 3 个实参，VM 的参数个数保护会拒绝。R090-05 因此同时覆盖 Vue 丢模板入参与原生多发入参。原始 native-live-hover-and-seek.log SHA 67d579359cc0749380051b2255e73b9e9fddfb5c2ac8eb02a369f9ba6c5864b3，实窗前后截图 2d18a64a50ae4fb2bdbbaaabadce98df119fa974db31ac5640f9ded817d1e036 / ee3ab5c18805fee4b542a7dfcc0f70d262e3bda21a0d2f5331ffb891460e9c93。保留上述修前失败与实窗悬停正例。

2026-11-30，stage: work | plan_id: PLAN-090 | plan_revision: r3 | outcome: pass | worktree_path: D:/autostack/.wt/ui-090/auto-ui | branch: codex/ui-090-media-player | base_commit: b436658a8dc860219b1ddf17e8cf6660ba1ce5fb | code_commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | dependency_revisions: auto-lang 0274a41f1eefdf1df366e8e433ce4a4ac88e4016 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e / auto-web 5d974063ba0d44c6052de0432c211595867f9d45 | task_ids: T-05、T-06 复验关闭，6/8 | next_responsible_role: review。

R090-05 闭环。Vue 在模板上下文生成指针处理器闭包，同时保留媒体绑定和比例。每个实际进度条按元素和 pointerId 跟踪拖动。Windows 去掉进度条消息多余的纵向坐标，使 VM 精确接收绑定和横向比例。新版工具 SHA-256 70f0cc2be9b1c2d2d9ee4256b08486d433daa864ddce63b750025bcc5255bbc0。最新实窗正常按下/拖动读回 18.012907→20.406868 秒，解码蓝帧。旧文本定位与关闭、独立共享实例均从真实验收复用或定向复验。用户解锁后实窗的 hover 补拍结果与此前离屏 proof 相符，同坐标实际点击起播。

| 本修复验证 | 结果 | 计时 |
|---|---|---|
| Vue 完整产品 verify_media_player.py --backend vue | 6/6，含真实点击位置和拖动后蓝帧 | 5.289553 秒，内部 5.072402，启动 2.067；dev 准备 24.076 秒 |
| Native 实窗 native-physical-progress.py | 1/1，192 DPI 实窗 hover、点击确认、两段实际时间和蓝帧 | 3.983187 秒，内部 3.833983 秒 |
| Native desktop_behavior.exe --exact actual_media_controls_paint_hover_in_the_native_renderer | 1/1，离屏填充变化与同点命中、点击和拖动均给两个正确参数 | 1.780547 秒，子例和截图清理 1.666 秒 |
| Native verify_media_player.py --check-eof-and-rebind | 2/2，真实结束后定位、换源旧动作失败、新动作成功 | 5.718603 秒，内部 5.587388 秒 |
| media_player_component | 1/1 | 1.790983 秒，单例 1.523 秒 |
| 旧 Vue progress 生成对照 | 2/2，传统 .Seek($0) 转发，静态 progress 零指针包裹 | 0.973211 秒 |

本修复包含生产工具和原生测试的明确 debug 构建，首次组合准备 175 秒，最终测试夹具增量 27.03 秒。未启动语言或跨仓全量回归。此次 Vue 每例时间（秒）：WAV 0.455964、正式 WebM 重复定位 0.826826、双实例 0.230167、实际进度条点击/拖动 0.381729、坏/过期地址 0.299755、重开 0.310716。原生 EOF 2.218012、旧控件 1.069181。刷新宿主前端配置和其他独立清理阶段未单列。已审 020/030 的音量与原采样沿同一 source owner/控件路径，只有进度投影分支变更。

原始进度记录（相对 D:/autostack/plan-artifacts/plan-090）native-physical-progress.log SHA-256 11fb9c288ee5aedba260a01b74f35de45e1304cfde35913fb7e6cf721a7b031e、progress-native/visual-pointer-blue.png 3e0dfc946e30fbc319b2ce51178252f76fbb2935c1d3cc409e169d3e098400be、progress-vue/result.json f08569c6e98b08e5027e3c5a9cd9259932ba78887b2dd4c908e70523b5b818f5、progress-native/eof-and-rebind-result.json b7e1c5af148396b0aa377fb97354e406fc102264a75f467639c49d87fff967f9、progress-native-rendered.log e47db44a2eebf1434a00e103acd1fd8ecfcddd12677fc4a0f3fad717bc2bac46。

stage: goal | plan_id: PLAN-090 | plan_revision: r3 | round: 5 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-090/auto-ui | commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | next: review

2026-11-30，stage: review | plan_id: PLAN-090 | plan_revision: r3 | review_scope: final | reviewer_context: /root/independent_review | reviewed_commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | base_commit: b436658a8dc860219b1ddf17e8cf6660ba1ce5fb | branch: codex/ui-090-media-player | worktree: D:/autostack/.wt/ui-090/auto-ui | outcome: pass | status: reviewed | next: merge。AC-01…07 通过，R090-01…05 全部关闭，T-07 完成，7/8；AC-08/T-08 待合入。独立复审固定依赖 auto-lang 0274a41f1eefdf1df366e8e433ce4a4ac88e4016、auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e、auto-web 5d974063ba0d44c6052de0432c211595867f9d45。SD-01、SD-02 通过，docs/specs/ui/media-player.md Git blob b9d55f69ae2712b8da294d621406ee5d6d06710a，SHA-256 f24d6e7beb30b2a819702fa493cfa92c441a26094350959ef7fe5eb66e531865。Linux 原生按 r3 延后。

独立定向复验。Chrome 文本定位 10 秒红帧，进度条按下 18.006 秒、拖到 20.4068 秒显示蓝帧，释放后仅悬停不改变时钟，换源后旧进度条脱离且新 WAV 在 0/4 秒暂停。外部墙钟 3.1368985 秒、启动 1.5125224 秒、单例 0.7439157 秒。Windows 同包 Iced 走真实按下与拖动，墙钟 1.6630836 秒、单例 1.556 秒，1/1。另独立核验实窗 192 DPI 悬停、命中和 814×1049 解码图的 2,630 个蓝色像素，以及旧 Vue .Seek($0) 和静态进度对照。复用冻结的 Vue 6/6、Windows EOF 换源、解码、缺库和 020/030 证据。同期 PLAN-1097 在构建、PLAN-132 在做实窗自动化，复审定向使用已准备工具和离屏输入。工具 SHA-256 70f0cc2be9b1c2d2d9ee4256b08486d433daa864ddce63b750025bcc5255bbc0。历史收据相对 plan-artifacts/plan-090/review-r3，recheck-4868944.py SHA-256 159d8c77a56d1df2ae60384586256b37619b810125a52a1aeccf93f60de004cd，recheck-4868944/vue-pointer.log 52b3541f457ace85b2861c76ec1aa2342c8a600178bf9151825bb938070e70a8，recheck-4868944/native-renderer.log bad692c82faf042a5935c11078d281b4bc4e0d3dbc8d1006106d844e9ce53677。

stage: goal | plan_id: PLAN-090 | plan_revision: r3 | round: 6 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-090/auto-ui | commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | next: merge

2026-11-30，stage: merge | plan_id: PLAN-090 | plan_revision: r3 | checkpoint: prepared → landed → canonical_verified | reviewed_commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | delivery_commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | status: reviewed | next: archive。执行树干净，wt-guard 通过；rebase master 无改写。从 b436658a8dc860219b1ddf17e8cf6660ba1ce5fb 快进，核验 master tip 与评审提交一致，原生、Vue 共用的源码和脚本来自此提交。auto-down 与 auto-web 依赖提交一致；auto-lang 主树 6fab306c5c771edd8ae0a9febd3150a800b0edf8 与验收 0274a41f1eefdf1df366e8e433ce4a4ac88e4016 之间仅有 5 个计划文档变更，运行源码一致。规范 docs/specs/ui/media-player.md Git blob b9d55f69ae2712b8da294d621406ee5d6d06710a，SHA-256 f24d6e7beb30b2a819702fa493cfa92c441a26094350959ef7fe5eb66e531865，主树读回与独立验收一致。未改旧账本。适用门为 AutoUI 产品验证与定向合入 smoke。

主树 Windows 原生真实媒体集成 smoke（verify_media_player.py --check-eof-and-rebind，2/2）。使用已独立复审的 debug tool，显式材料准备 1.0018251 秒；执行墙钟 6.5574241 秒，内部 6.3059448 秒；启动 2.3470887 秒、关闭 0.5271202 秒。真实 EOF 后定位 2.3356031 秒，换源拒绝旧控件地址 1.0419200 秒。阶段无新构建，复用冻结提交的 Vue 6/6 与其他已通过用例。历史 landing-native/eof-and-rebind-result.json 的 SHA-256 为 241bc579710429ba139ed834d6a2866ccf9d0e2d85e942e3ff7b0c8414404e8a。

2026-11-30，stage: merge | plan_id: PLAN-090 | plan_revision: r3 | checkpoint: archived | completion_kind: delivered | archive_path: docs/plans/archived/090-media-player-and-transport-controls.md | next: cleanup。核对归档元数据、7/8 与待清理的 T-08、活动路径消失、相对文档链接以及 CL-17、计划目录与历史导航。路线保留规范和 §10 Linux 原生后续入口；11 月 14 日的历史复审快照保持原验收状态。

2026-11-30，stage: merge | plan_id: PLAN-090 | plan_revision: r3 | outcome: pass | checkpoint: cleaned | completion_kind: delivered | delivery_commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | archive_checkpoint_commit: e3eb8a4b553931f02f1e3a885eb0174268f2386c | archive_path: docs/plans/archived/090-media-player-and-transport-controls.md | task_ids: T-08 完成，8/8 | AC-08: pass。快进前固定提交，归档提交后主检出干净。随后原有四项本地文档改动恢复并保留为未提交，只同步其中两处 PLAN-090 路线引用。本计划实现和归档均已提交到本地 master。

D:/autostack/.wt/ui-090/auto-ui、auto-lang、auto-down、auto-web 的绝对路径、干净状态、已包含提交和各自的 wt-guard 均核对，通过后由对应主库删去四个工作树。确认 codex/ui-090-media-player 和空组目录已删除。核验并登记范围所属后，将历史运行证据摘要与来源折入本归档，删除整个 D:/autostack/plan-artifacts/plan-090。范围清理用时 53.275409 秒，删除前盘点约 6.87 GB，登记为 deleted-at-merge、remaining_bytes=0、无留存。上文原始日志和截图名是历史身份，摘要和可重跑的验证入口已分别进入本归档及 docs/reviews/plan090/evidence.md。

发布产物观察。主检出 target/debug/auto-ui-tool.exe 构建于 2026-11-30 15:46:04 +08:00，早于交付，未发现 target/release/auto-ui-tool.exe。020 与 030 的 Vue dist/index.html 分别为 2026-11-10 14:45:46 和 14:48:52 +08:00，早于交付。本次验收和 smoke 使用独立准备且绑定给交付提交的 debug/dev 工具，常驻构建产物与部署不在此次执行范围。AutoLang 跨计划批量回归门不适用于此 AutoUI 计划。

stage: goal | plan_id: PLAN-090 | plan_revision: r3 | round: 7 | from: merge | to: done | status: archived | outcome: pass | completion_kind: delivered | commit: 48689447230fd0afa8c46d8a7655a24fccd11ec7 | next: done

## 10. 待澄清事项

Linux 原生 VM 列入后续交付，主责为 AutoUI。待上游提供能通过 Linux 构建的 AutoLang 依赖修订，由后续计划绑定首批交付版本、依赖和运行材料，补齐 V-01…06 中原 Linux 原生轨的真实音视频解码、控制语义、实例生命周期、020/030 消费、视觉和退出重开证据。当前 Linux 原生状态为 `not_run`。后续平台验收通过后更新支持范围。

Windows 原生与 Vue 的独立复审已通过。
