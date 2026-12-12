# AGE 3D 旗舰示例游戏演进路线图（以战养战四阶段规划）

> **2026-12-10 · target-state r2（D-01/D-02 已冻结：Stage 1 采纳阳光海滨彩虹赛道，Stage 1/2 直接纳入 Wave 2 `PLAN-043` 按旗舰标准落地，保留旧 `neon_tunnel_runner` 不删除；未分配新 Plan 号）**。本设计作为 [AGE 后 M2 3D 能力增强路线图](age-3d-enhancement-roadmap.md) 的轨道 B（旗舰可玩游戏）选型与品类演进指南，并与 [AGE 后 M2 3D 架构设计](age-3d-threejs-wgpu-architecture.md) 保持一致。

---

## 1. 背景与痛点复盘

在 Wave 1 阶段，AGE 已经通过 [neon_tunnel_runner](../../../../age-examples/showcases/ai-3d-games/neon_tunnel_runner/README.md) 完成了 `W1-1`～`W1-3` 渲染特性、`AV / AC / A2R` 三端像素对齐以及 `age-3d-window` 零参数 `.exe` 直启等技术闭环验证。然而，从“对外展示的 3D 旗舰示例游戏”视角实机试玩复盘，该原创小游戏暴露出三个明显短板：

1. **视觉效果偏死板，资产表现力不足**：核心场景与飞船/障碍物完全依赖程序化基础几何体（`cone`、`box`、`sphere`、`torus`）组合，缺乏真实比例与风格化的美术锚点，直观观感偏向技术演示而非完整商业级游戏切片。
2. **缺乏大众认知度与著名 IP 联想**：纯抽象原创太空隧道不是大众熟知的经典场景，难以让试玩者第一眼联想到《极品飞车》《反恐精英》《原神》《塞尔达》或《Minecraft》等耳熟能详的 3D 代表作，记忆点不足。
3. **未能充分体现真 3D 游戏的空间与视角精髓**：当前轨道采用慢速水平跟踪视角，缺少大幅度俯仰纵深、自由环绕、急转侧倾、动态 FOV 拉扯与立体垂直空间机动，未展现出 3D 引擎区别于 2D/2.5D 游戏的视觉张力。

---

## 2. 旗舰选型原则与“以战养战”演进策略

针对上述痛点，后续 3D 旗舰示例游戏不再追求“纯从零原创的抽象玩法”，而是确立以下四项选型准绳：

1. **强品类 / 经典游戏联想但不侵权**：选择玩家“一眼就能看懂”的经典 3D 品类与标志性视觉构图，激发强烈熟悉感；资产与代码严格采用原创、CC0 或 MIT / Apache-2.0 开源合规参考，不搬运任何受版权保护的商业 IP 美术资源。
2. **强 3D 视角与空间动态张力**：每个示例必须至少包含一种“只有真 3D 才能带来的镜头或空间冲击”（如高速漂移侧倾与动态 FOV、360° 指针锁定立体拉枪、悬崖俯冲滑翔与锁定对决、立体世界动态建造）。
3. **按引擎依赖从少到多梯度推进**：遵循“先零骨骼刚体吃满现有管线 → 再补物理与第一人称交互 → 再攻克骨骼蒙皮/动作系统/开放地形 → 最后挑战大规模动态流式体素网格”，让每一款旗舰作品精准倒逼下一阶段引擎核心能力沉淀。
4. **每阶段产出独立惊艳且可玩的 3D 切片**：每个阶段聚焦垂直切片（Vertical Slice），保证开箱即玩（`game.json` 零参数直启 `.exe`）与高出片率。

### 两个关键路线取舍说明

- **为何不直接复刻 1993 原版 Doom？**
  原版 Doom 虽然有源码且情怀极高，但其底层属于 **2.5D 空间**（无自由上下俯仰视角、房间无法垂直堆叠、敌人为 2D 纸片 Sprite）。直接复刻原版结构容易在视觉上显得复古简陋，反而无法体现真 3D 精髓；若吸取 id Software 竞技场爽感，应转向 **Quake III Arena 级别的真 3D 多层立体结构与跳板机动**。
- **为何将体素沙盒（Minecraft / Veloren）排在 Stage 4？**
  体素方块天然偏低多边形/像素感，若在缺乏光影基础设施时先行制作，容易再次落入“视觉不够惊艳”的困境；将其放在 Stage 4，即可直接继承 Stage 1–3 已经成熟的**实时阴影、程序化天空/大气散射、水面着色与 ACES HDR Bloom**，开箱呈现“自带光影材质包（Shaders Mod）”的高颜值全年龄体素世界。

---

## 3. 四阶段 3D 旗舰示例 × AGE 引擎能力演进全景矩阵

| 阶段 | 旗舰品类与定位 | 经典联想标杆 | 3D 视觉亮点与视角精髓 | 开源参考与合规资产来源 | 对接 Wave / 倒逼引擎核心能力 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Stage 1** | **高速 3D 赛车漂移**<br>（阳光海滨彩虹赛道，`D-01=B`） | 《马力欧赛车》<br>《SuperTuxKart》<br>《极限竞速：地平线》 | 晴朗蓝天碧海、彩虹/海滨高架大坡道、鲜艳金属车漆反光与加速带、过弯甩尾侧倾（Roll）、氮气加速动态拉宽 FOV 与 HDR Bloom 尾焰 | `SuperTuxKart` 赛道/漂移参考；CC0 跑车与场景 `.glb` | **W1 既有能力 + W2-1/2/3**：样条赛道生成、动态阻尼 `Follow` 相机、`rapier3d` `vehicleController3d` 四轮悬架/漂移物理、Billboard 烟雾/火花/尾迹粒子 |
| **Stage 2** | **立体战术竞技场 FPS**<br>（CS 枪感 × Quake 机动） | 《反恐精英 CS》（Dust2 美学）<br>×《Quake III》/《Apex》 | 明朗砂岩/现代战术建筑、精致枪械 Viewmodel 后坐力、Jump Pad 能量跳板腾空 360° 拉枪、实时落影 | `Urban Terror` / `AssaultCube`（CS 战术）；`ioquake3` / `OpenArena` / `Xonotic`（Quake 立体）；Three.js `games_fps` | **W2-1/2/3 + 生产增量**：鼠标指针锁定（Pointer Lock）、3D Raycasting、`rapier3d` 胶囊体斜坡/台阶/跳板触发、Viewmodel 深度隔离防穿墙层、方向光实时阴影增强 |
| **Stage 3A** | **云海古台硬核动作 Boss 战**<br>（国风仙侠动作切片） | 《黑神话：悟空》<br>《只狼》 | 悬崖飞檐演武台与青峰云海、轻重变招、完美闪避残影慢动作、识破弹反与刀光拖尾、锁定双人构图镜头 | VRoid/VRM（glTF 骨骼角色）+ Mixamo 动作；延续 [风栖桃源](../../../../age-examples/docs/design/games/windrest-haven.md) 国风矩阵 | **W2-3 + 动作核心系统**：glTF `SkinnedMesh` 与动作混合、**动作帧事件与判定窗（`AnimNotify`）**、**打击感三件套（Hitstop 顿帧 / 刀光拖尾 / 闪白震屏）**、双态弹簧臂锁定相机 |
| **Stage 3B** | **明快国风仙侠开放世界**<br>（探索 × 动作闭环） | 《原神》（璃月）<br>《塞尔达：旷野之息》 | 青绿山谷、GPU 实例化风动草海与竹林、遗迹锚点、水面瀑布、**高空御剑/轻功滑翔俯冲**接 Boss 战 | 社区 MIT/CC0 BoTW/Genshin 草原与滑翔原型 + 3A 动作资产复用 | **W3-1/2/3**：高度图地形与视锥剔除/LOD、自定义 WGSL 国风三渲二（Toon Shading + 描边/青绿雾）、水面与云海着色、IK 贴地 |
| **Stage 4** | **光影体素沙盒**<br>（全年龄体素世界） | 《Minecraft》（光影包）<br>《Veloren》 | 继承 Stage 1–3 实时阴影/大气/水面/Bloom 的高颜值方块世界、昼夜变化与实时挖掘建造 | `Veloren`（Rust 开源体素参考）、`Luanti (Minetest)`、`Craft` | **W3-1 扩展**：运行时动态 Chunk 网格与 **Greedy Meshing**、异步流式区块加载/卸载、体素 AO 与高密度碰撞增量更新 |

---

## 4. 各阶段详细规划与引擎能力倒逼清单

### 4.1 Stage 1：高速 3D 赛车漂移（`neon_tunnel_runner` 全方位上位替代）

* **定位与预期效果**：作为当前投入产出比最高的“第一张 3D 王牌名片”，直接替代隧道跑酷承担视觉惊艳展示职责。跑车结构天然属于**刚体车身 + 4 个独立转向/滚动车轮**，**零骨骼蒙皮依赖**，能第一时间将 AGE Wave 1 的 PBR 金属车漆、多光源、程序化天空、`Fog3D`、GPU Instancing（路灯/护栏/建筑群）、ACES HDR Bloom 与 `kira` 引擎声浪全部打满。
* **3D 视角与操控精髓**：
  * 赛道包含大幅度上下坡道、立体高架桥与急弯护栏；
  * 过弯漂移时触发相机弹性甩尾滞后与车身侧倾（Dynamic Roll）；
  * 氮气加速时动态拉宽相机 FOV（如 `60° → 82°`）并叠加轻微高频震动与尾焰 Bloom。
* **开源参考与合规资产**：玩法与赛道物理参考 `SuperTuxKart`，车辆与赛道道具优先选用 CC0 `.glb` 或纯程序化/原创建模。
* **对接引擎能力**：
  * 承接 `W2-1`（动态阻尼 `Follow` 相机、样条曲线/噪声）、`W2-2`（`rapier3d` `vehicleController3d` 四轮悬架、漂移摩擦力与跳台飞跃）与 `W2-3`（Billboard 轮胎青烟、刹车火花与氮气粒子）。
  * 与 [age-examples/PLAN-043](../../../../age-examples/docs/plans/archived/043-age-w2-closing-gate-track-b-and-three-backend.md) 中的 `arcade_rally_3d` 方向对齐，将其升级为具备高辨识度商业感的赛车旗舰。
* **已冻结美术风格（`D-01 = B`，2026-12-10）**：
  * **选定主风格 — 阳光海滨彩虹赛道（《马力欧赛车》/《SuperTuxKart》风）**：晴朗蓝天碧海 + 高饱和鲜艳跑车 + 彩虹/海滨悬崖高架与道具加速带，色彩明快通透、全年龄友好，且与 `SuperTuxKart` 玩法/赛道结构参考高度契合；
  * **保留远期主题备选**：选项 A（都市霓虹夜赛 / 《极品飞车》风）与选项 C（日落黄金海岸高架 / 《地平线》风）保留为后续扩展赛道皮肤备选，不纳入首秀阻塞项。

---

### 4.2 Stage 2：立体战术竞技场 FPS（CS 枪感与建筑美学 × Quake 立体垂直机动）

* **融合设计原则（“CS 定视觉与枪感，Quake 定立体空间与机动性”）**：
  * **取自 CS（一眼联想 + 硬核枪感）**：借鉴 Dust2 炙热沙城 / 现代战术训练场的明朗阳光建筑几何、清晰木箱/集装箱掩体、第一人称精致步枪/狙击枪 Viewmodel、经典动态准星、后坐力上跳与脆爽枪声；
  * **取自 Quake III（拉满 3D 纵深与高速机动）**：构建多层上下错落的立体竞技场、**Jump Pad 能量跳板**瞬间弹飞抢占高台、空中高速变向，以及高能副武器（如能量火箭筒/轨道炮）的垂直压制体验。
* **避坑与工程巧思**：
  * 规避原版 1993 Doom 的 2.5D 平面/纸片限制，直接采用真 3D 多层交错空间；
  * 第一版对手优先设计为**硬表面战术机甲与浮空武装无人机**，既契合轻科幻战术竞技氛围，又能仅用刚体层级旋转流畅运行，后续再平滑升级至 `W2-3` 骨骼蒙皮靶标。
* **开源参考与合规资产**：`Urban Terror` / `AssaultCube`（现代 CS 战术玩法与地图节奏）、`ioquake3` / `OpenArena` / `Xonotic`（立体跳板与竞技场设计）、Three.js r187 `games_fps`；与 [age-examples/PLAN-043](../../../../age-examples/docs/plans/archived/043-age-w2-closing-gate-track-b-and-three-backend.md) 主力旗舰 `arena_fps_bot` 品质对齐并拔高。
* **倒逼引擎能力清单**：
  * `W2-1`：第一人称鼠标指针锁定（`PointerLock` / 相对鼠标增量）与精确 3D Raycasting 命中判定；
  * `W2-2`：`rapier3d` `characterController3d` 胶囊体碰撞（平滑上台阶/斜坡、空中控制、Jump Pad 区域触发器）；
  * `W2-3`：枪口火焰、弹壳/火花与击中爆炸 Billboard 粒子；
  * **FPS 专项生产增量**：枪械 Viewmodel 独立深度渲染层（防止贴近墙壁时枪模穿模）、方向光实时阴影增强（强化立体高台与掩体空间感）、动态准星扩散与受击方向 HUD 反馈。

---

### 4.3 Stage 3：明快国风仙侠 3D 动作开放世界（《原神/塞尔达》探索 × 类魂/《黑神话：悟空》战斗）

* **战略定位与品牌联动**：
  * 视觉基调保持**明快通透的东方青绿山水仙侠风**（对标《原神》璃月与《塞尔达：旷野之息》的阳光、云海与色彩通透感），避免传统魂类游戏偏阴暗压抑造成的截图辨识度损失；
  * 玩法深度对标**《黑神话：悟空》/《只狼》级别的硬核动作战斗**，使之既具备开放世界的大作外观，又具备 3D 动作游戏的最高操作上限；
  * 与仓库既有 2D 国风村落作品 [风栖桃源](../../../../age-examples/docs/design/games/windrest-haven.md) 形成呼应，共同构成 **AGE 2D → 3D 国风原创旗舰产品矩阵**。
* **分步演进策略（拆分为可独立演示的 Stage 3A → Stage 3B）**：

#### Stage 3A：云海古台硬核 Boss 战切片（先打透骨骼与动作手感）
* **场景聚焦**：一座视野开阔的**悬崖飞檐古亭 / 云海演武石台**，远景衬以层叠青峰与翻涌云海（前期无需整张大地图即可产出顶级大片观感）。
* **核心玩法**：轻重攻击派生连招、完美闪避（触发残影 + 局部慢动作）、识破/弹反硬直、架势条（Posture）与 1 只招式大开大合的东方 Boss（如镇山石傀儡/妖将）。
* **倒逼引擎核心能力**：
  * 完整消化 `W2-3` glTF `SkinnedMesh` 骨骼蒙皮与多 Clip 动画混合过渡；
  * **动作帧事件与判定窗系统（`AnimNotify`）**：支持在动作时间轴声明前摇、武器胶囊体扫掠判定（Hitbox Sweep）、无敌帧（I-Frames）、识破弹反窗与变招取消窗；
  * **打击感三件套（Game Feel）**：**顿帧与局部时间缩放（Hitstop / Time Dilation）**、**刀光/棍风武器轨迹拖尾（Weapon Ribbon Trail）**、受击闪白/火花点光源/镜头微震；
  * **双态弹簧臂相机**：支持“自由环绕”与“Boss 锁定双人构图（Lock-on Orbit）”的平滑切换与防穿墙遮挡缩进。

#### Stage 3B：山河探索与御剑滑翔扩展（补完开放世界体验）
* **场景与玩法扩展**：以云海演武台为制高点，向外延展高度图连绵山谷、随风起伏的竹林与草海、古代遗迹传送锚点及水面瀑布；新增**纵身跃下悬崖展开“御剑/轻功滑翔”俯瞰整片山谷并空降切入战斗**的完整开放世界闭环。
* **倒逼引擎核心能力**：
  * `W3-1`：高度图地形网格与高精度地形射线采样、万级植被 GPU 实例化视锥剔除（Frustum Culling）与多级 LOD；
  * `W3-2`：自定义 WGSL 材质入口，落地**国风三渲二（Toon Shading + 边缘光/可控描边 + 青绿距离/高度雾）**及动态水面/云海翻涌着色器；
  * `W3-3`：角色足部地形 IK 贴合等进阶动作表现。
* **合规参考与资产**：角色可基于 VRoid/VRM（标准 glTF 骨骼格式）与 Mixamo 免费动作库重构或原创改造，草原/滑翔手感参考社区 MIT/CC0 BoTW/Genshin 开源原型。

---

### 4.4 Stage 4：光影体素沙盒（类 Veloren / Minecraft，全年龄适配）

* **定位与预期效果**：瞄准全年龄段最高认知度的方块沙盒品类，并用来压测 AGE 在大规模可破坏动态世界下的极限吞吐。由于直接复用 Stage 1–3 已建成的方向光实时阴影、程序化天空与大气雾、水面反射和 ACES HDR Bloom，AGE 体素切片天生具备**“自带光影材质包”**的高级视觉观感，一举打破体素游戏画面简陋的刻板印象。
* **倒逼引擎核心能力**：
  * `W3-1` 大规模体素分块管线：运行时动态 Chunk 网格生成与 **Greedy Meshing** 合并优化；
  * **异步流式加载/卸载**：后台线程区块生成与主线程平滑上传预算控制；
  * **体素环境光遮蔽（Voxel AO）**与实时挖掘/放置破坏交互、对应物理碰撞体增量重建。
* **开源参考**：[Veloren](https://github.com/veloren/veloren)（Rust 原生体素开源标杆，架构与代码极具参考价值）、`Luanti (Minetest)`、`Craft`。

---

## 5. 与现有 Wave 1–3 路线及在途 Plan 的衔接边界

1. **Wave 1 既有资产完整保留（不删除）**：[neon_tunnel_runner](../../../../age-examples/showcases/ai-3d-games/neon_tunnel_runner/README.md) 及对应 `PLAN-036..039` / `PLAN-170..174` 已交付归档，**完整保留、不删除**，继续作为 Wave 1 历史验收基准与 `verify_wave1_gate.py` 回归门禁，不重开已归档合同。
2. **Wave 2 在途计划衔接（`PLAN-175..178` / `PLAN-040..043`）**：
   * 引擎侧 `W2-1`～`W2-3` 草案（[PLAN-175](../../plans/archive/175-age-w2-1-raycasting-camera-controls-and-math3d.md)、[PLAN-176](../../plans/archive/176-age-w2-2-rapier3d-physics-service.md)、[PLAN-177](../../plans/archive/177-age-w2-3-billboard-particles-and-skinned-mesh.md)、[PLAN-178](../../plans/archive/178-age-w2-ac-a2r-three-backend-parity.md)）已天然覆盖赛车、FPS 与骨骼蒙皮的底层原语需求；
   * 依据已冻结的 `D-02`，Stage 1（`arcade_rally_3d`，阳光海滨彩虹赛道）与 Stage 2（`arena_fps_bot`，CS×Quake 立体竞技场）**直接纳入 [age-examples/PLAN-043](../../../../age-examples/docs/plans/archived/043-age-w2-closing-gate-track-b-and-three-backend.md)（`r2`）按旗舰标准落地**，不再在 Wave 1 另起临时过渡切片。
3. **Wave 3 长期牵引**：Stage 3（尤其 Stage 3A 动作框架与 Stage 3B 地形/Toon 着色）与 Stage 4 作为 `W3-1`～`W3-3` 的真实业务牵引输入，当前暂不分配新 Plan 号。

---

## 6. 已冻结决策与执行纪律

1. **已冻结 Decision D-01（2026-12-10）**：Stage 1 赛车采纳 **B — 阳光海滨彩虹赛道**（《马力欧赛车》/《SuperTuxKart》明快风格）。
2. **已冻结 Decision D-02（2026-12-10）**：Stage 1 与 Stage 2 **直接在 Wave 2 `PLAN-043` 中按旗舰标准落地**；**旧的 `neon_tunnel_runner` 完整保留不删除**。
3. **离线合规资产纪律**：所有新增 `.glb` 模型、贴图、骨骼动作与音效必须登记完整的 CC0 / MIT / Apache-2.0 来源许可（延续 `age-examples/licenses/` 校验体系）并保持完全离线可运行。

Stage 1 与 Stage 2 已随 Wave 2 交付，可分别从 Prism Coast Rally 与 Signal Bastion 的 Windows 游戏目录零参数运行。三端总门禁、四段检查点与回合收据见 [PLAN-043 交付报告](../../../../age-examples/docs/reports/043-age-w2-closing-gate-track-b-and-three-backend.md)。
