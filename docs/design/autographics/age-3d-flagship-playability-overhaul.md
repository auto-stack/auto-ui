# AGE 3D 旗舰示例可玩化攻坚路线图（Route A：从技术切片到真正可玩商业切片）

> **2026-12-12 · target-state r1（路线 A 优先执行：逐个打透四阶段旗舰 Demo 至真正可玩标准；首个立项里程碑 F1：`auto-ui/PLAN-191` + `age-examples/PLAN-049`）**。本设计承接 Wave 1–3 已交付的三端渲染与物理底层能力（[AGE 后 M2 3D 能力增强路线图](age-3d-enhancement-roadmap.md)）与旗舰品类选型框架（[AGE 3D 旗舰示例游戏演进路线图](age-3d-flagship-games-roadmap.md)），直面当前旗舰 Demo“太粗糙、几乎不可玩”的现实问题，确立**逐个打透、玩法闭环、实窗可玩**的攻坚路径。3DGS 专项规划见 [AGE 3DGS 生产级增强路线图](age-3dgs-production-roadmap.md)（暂缓立项，路线 A 阶段收敛后启动）。

---

## 1. 现状核查与“几乎不可玩”根因诊断

尽管 Wave 1–3 已经交付了 PBR、光影、Bloom、`rapier3d` 物理、`SkinnedMesh`、Terrain/Voxel、Compute 粒子、NavMesh/IK 与三端零像素差验收体系，但对 [showcases/ai-3d-games](../../../../age-examples/showcases/ai-3d-games) 下各旗舰目录做实盘代码核查后，可以确认它们当前仅达到**自动化门禁与首屏截图验证壳**水平，距离“让人愿意上手玩几分钟的 3D 游戏切片”存在代差：

| 旗舰目录 | 当前体量与运行形态 | 实盘暴露的致命短板 |
| :--- | :--- | :--- |
| **[arcade_rally_3d](../../../../age-examples/showcases/ai-3d-games/arcade_rally_3d/src/main.at)**<br>Stage 1 · Prism Coast Rally | `1492` 行；已有 `game.json` 与 `arcade-rally-3d.exe`；资产仅 1 个 23KB `.glb` + 4 张几 KB 贴图 + 1 个电机音轨 | 1. 用 **21 个 `view_space` 3D 小方块**（`digit_0_0..digit_2_6`）硬拼七段数码管当 HUD，粗糙且遮挡视线<br>2. 仅单车跑窄长方块拼合小圈，**没有 AI 对手竞速、没有发车倒计时、没有漂移攒氮气手感和完赛结算**<br>3. 赛道与车体美术密度单薄，缺乏商业赛车应有的高速反馈、弯道引导与护栏/海滨景深 |
| **[arena_fps_bot](../../../../age-examples/showcases/ai-3d-games/arena_fps_bot/src/main.at)**<br>Stage 2 · Signal Bastion | `986` 行；已有 `game.json` 与 `arena-fps-bot.exe`；资产仅 1 个 42KB `.glb` + 2 个枪声音效 | 1. **靶标只按正弦曲线左右晃动（`.bot_x = sin(...) * 1.25`），打中 3 下直接结束**，敌人不会巡逻、不会躲避、不会还击<br>2. **没有玩家血量/护盾、没有波次推进、没有多武器切换、没有真 2D 准星/弹药/命中反馈 HUD**<br>3. 缺第一人称武器 Viewmodel 独立深度渲染层（贴墙容易穿模或只能凑合摆放） |
| **[xianxia_cloud_realm](../../../../age-examples/showcases/ai-3d-games/xianxia_cloud_realm/src/main.at)**<br>Stage 3 · 仙侠云境 | `123` 行；**无资产、无 `game.json`、无独立 `.exe`** | 纯静态 `orbit` 相机景观展示：没有可控主角、没有连招/闪避/弹反、没有 Boss、没有 `AnimNotify` / Hitstop 顿帧 / 刀光拖尾 / 御剑滑翔，完全不可玩 |
| **[voxel_sunlit_sandbox](../../../../age-examples/showcases/ai-3d-games/voxel_sunlit_sandbox/src/main.at)**<br>Stage 4 · 光影体素沙盒 | `70` 行；**无资产、无 `game.json`、无独立 `.exe`** | 纯静态 `orbit` 相机 16×12×16 孤岛模型：不能第一人称走动跳跃、不能射线挖掘与放置方块、没有快捷栏与方块切换、没有昼夜变化与流式扩展 |
| **公共桌面宿主**<br>([age-3d-window.rs](../../../crates/autographics-auto-driver/src/bin/age-3d-window.rs)) | 支持 `Wave2` 以下 Profile；`IcedSurface` 2D HUD **硬编码仅服务旧 `neon_tunnel_runner`** | 1. 后续赛车/FPS/仙侠/体素无法复用真正清晰的 `IcedSurface` 2D HUD（被迫在 `.at` 里用 3D 方块拼假 UI）<br>2. 音频系统 `audio.rs` 仅支持 `primary` / `secondary` / `drive_loop` 三个固定槽位，无法支撑多事件游戏音效<br>3. `SceneProfile` 尚无 `Wave3` 分支，Stage 3 / Stage 4 无法直接以 `game.json` 零参数 `.exe` 启动 |

---

## 2. “真正可玩”垂直切片五条硬标准

从本路线起，**任何旗舰 Demo 若未全部满足以下五条标准，均不得宣称“可玩交付”**：

1. **完整可玩核心闭环**：具备明确的 `起手/倒计时 → 实时操作与动态对抗/挑战 → 胜负/排名/阶段结算`，支持随时 `P`/`Esc` 暂停与 `R` 一键无缝重开。
2. **真 2D `IcedSurface` HUD + 多通道 `kira` 音效**：彻底禁止用 `view_space` 3D 小方块拼接数码管或血条；必须使用清晰高对比的 2D 合成 HUD，且每个核心动作（加速/漂移/开火/受击/弹反/挖块/结算）都有对应的离线 `.wav` 声效反馈。
3. **60fps 顺滑手感与立体镜头语言**：操控零粘滞、零物理卡死、出界自动复位；镜头具备品类标志性动态（赛车侧倾与氮气 FOV 拉扯、FPS 后坐力上跳与视角锁定、动作顿帧 Hitstop 与锁定弹簧臂、体素第一人称/飞行切换）。
4. **商业切片级视觉与资产密度**：允许结合高质量 CC0/MIT 合规 `.glb` 与精细程序化构建（多部件载具/武器/角色、高区分度 PBR 贴图、粒子特效、明确的地标与空间引导），所有资产严格离线并在 `assets/LICENSE.md` 登记完整来源。
5. **零参数独立 `.exe` + 玩法级实机回归 QA**：所有旗舰均可从所在目录双击或无参数运行独立 `.exe`；配套自动化脚本必须驱动**真实操作序列与状态跃迁**（加速、漂移、命中、掉血、挖掘、结算、重开），不得仅靠静态首帧截图哈希过关。

---

## 3. 逐个打透四里程碑路线（F1 → F2 → F3 → F4）

坚持**“集中火力逐个打透，每做完并实玩验透一个再开下一个”**的纪律，按引擎增量依赖由低到高依次推进四组里程碑：

### Milestone F1（Stage 1）：`arcade_rally_3d`（Prism Coast Rally）—— 首个立项

- **协同计划**：[auto-ui/PLAN-191](../../plans/191-age-f1-rally-vehicle-hud-and-audio-runtime.md) + [age-examples/PLAN-049](../../../../age-examples/docs/plans/049-age-f1-prism-coast-rally-playable-overhaul.md)
- **核心打磨内容**：
  - **引擎公共地基**：为 `age-3d-window` 建立可扩展的 `IcedSurface` 游戏 HUD 框架（先落 `"hud": "rally"`，同步预留 `"fps"` / `"action"` / `"voxel"` 扩展位）、多通道 `kira` 游戏音频清单、以及 `SceneProfile::Wave3` 支持；强化 `rapier3d` 载具手刹漂移侧滑、抗侧翻、氮气推进与 `ResetVehicle` 复位能力。
  - **赛车玩法重塑**：重设计宽阔带倾角与起伏的彩虹海滨闭环赛道（弯道引导牌、红白路肩、加速带、飞跃跳台、灯塔/棕榈/沙滩/观众台）；升级多部件跑车与 **3 台不同涂装 AI 对手车**（沿赛道样条巡航 + 橡皮筋竞争）；加入 `3-2-1-GO` 起步、手刹蓄力蓝/橙两段 **Mini-Turbo 漂移喷射**、3 圈检查点校验、出界 1.5s 自动回位、实时排名/小地图/圈速 2D HUD 与颁奖台结算。

### Milestone F2（Stage 2）：`arena_fps_bot`（Signal Bastion）—— F1 归档后启动

- **引擎专项突破**：
  - 第一人称武器 **Viewmodel 独立深度渲染层**（消除贴墙穿模，支持后坐力/换弹/切枪动画）。
  - `age-3d-window` 接入 `"hud": "fps"`（动态准星扩散、弹药/弹匣、HP/护盾条、受击方向指示、波次与击杀提示）。
- **FPS 玩法重塑**：
  - 多层 CS×Quake 立体竞技场（集装箱掩体、二层走廊、斜坡、多个能量 Jump Pad 与补给点）；
  - 双武器切换（突击步枪连射 + 高能轨道炮蓄力贯穿）；
  - **5 波次真 AI 武装机器人**（巡逻、追击、掩体侧移、发射可见弹道并造成伤害）；玩家 HP/Shield、回血/护盾拾取包、爆头/弱点反馈与战局结算。

### Milestone F3（Stage 3）：`xianxia_cloud_realm`（云海古台 Boss 战 → 开放滑翔）—— F2 归档后启动

- **引擎专项突破**：
  - **动作帧事件与判定窗（`AnimNotify`）**：动画时间轴驱动无敌帧（I-Frames）、武器扫掠 Hitbox 窗口、弹反窗口与派生取消。
  - **打击感三件套**：Hitstop 顿帧 / 局部时间缩放、动态 **Weapon Ribbon Trail（剑气刀光拖尾）**、受击闪白与镜头震动。
  - **双态锁定弹簧臂相机**：自由环绕 ↔ Boss 锁定双人构图平滑切换与地形防遮挡。
- **动作与开放世界切片**：
  - **3A 核心**：可操控国风剑修（轻/重连招、闪避、识破弹反、架势条/灵力值），对抗多阶段悬崖演武台镇山石傀 Boss（P1 挥砸横扫 → P2 跃起震地与灵石弹幕）；
  - **3B 延伸**：接入 `terrain3d` + `batchedMesh3d` 竹林草海 + Toon/Water WGSL，支持跃下古台触发**御剑滑翔**俯瞰山河并落入遗迹战局，输出独立 `game.json` + `.exe`。

### Milestone F4（Stage 4）：`voxel_sunlit_sandbox`（光影体素沙盒）—— F3 归档后启动

- **引擎专项突破**：
  - `voxelChunk3d` **运行时增量更新**：`set_voxel(x, y, z, id)`、局部 Dirty Chunk Greedy Remeshing 与对应 `rapier3d` 碰撞网格毫秒级增量重建；
  - 多区块（3×3 / 5×5 Chunk）异步构建与视距流式加载、体素 DDA 射线选中高光框。
- **沙盒玩法切片**：
  - 第一人称移动/跳跃/飞行切换、左键挖掘（带碎块粒子与音效）与右键放置；
  - 8+ 种材质方块快捷栏（草地、岩石、原木、琉璃灯笼、清水、红砖等，灯笼接入 `clusteredLights3d` 实时发光）；
  - 可调节昼夜循环（`sky3d` + `directionalLight` + 发光体素在夜晚联合 Bloom 点亮），输出独立 `game.json` + `.exe`。

---

## 4. 执行与质量门禁纪律

1. **严格串行打透**：同一时间只激活一个里程碑（当前先做 **F1**）；一个里程碑未通过**独立复审 + 玩法级实机验收 + 归档合并清理**，不分配下一里程碑 Plan 号。
2. **双仓协同工作流**：所有代码改造严格在各自仓库独立 `.worktree/plan-<NNN>`（或 `.wt/plan-<NNN>`）中进行；不破坏既有 `verify_wave1_gate.py` / `verify_wave2_gate.py` / `verify_wave3_gate.py` 回归基线。
3. **真实试玩闭环**：除自动化脚本外，每个里程碑收口前必须产出关键游戏状态截图（发车/漂移/战斗/挖掘/结算），供人工实玩手感和视觉质量把关。

---

## 5. F1.8+ World Tour 专项深化（2026-12-13）

在 F1.7 完成 3 赛道可玩与自动驾驶 1ST 证明后，面向《极限竞速：地平线》与《极品飞车》体验对标启动 **F1.8+ World Tour 赛车强化路线**（[专项设计文档](age-racing-world-tour-enhancement.md)）：涵盖 9 台高精度经典跑车（含 LaFerrari、Aventador SVJ、Veyron、仰望 U9 Extreme、小米 SU7 Ultra 等致敬建模）、3D 旋转车库展厅、随机发车格、9 种驾驶风格 AI、4 条新地貌赛道（沙漠/霓虹都市/草原/空岛，最高 10 车同场）、更柔和抗翻车的分段转向调校，以及视角/特技链/尾流/战绩塔等完整赛场反馈（`auto-ui/PLAN-210..215` + `age-examples/PLAN-069..073`）。
