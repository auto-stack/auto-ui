# AGE 后 M2 3D 能力增强路线图（Three.js 能力对标与示例复刻）

> **2026-12-12 · Wave 1–3 已全部交付归档（三波路线收官）**。后继演进拆分为两条新路线：[AGE 3D 旗舰示例可玩化攻坚路线图（Route A，当前优先）](age-3d-flagship-playability-overhaul.md) 与 [AGE 3DGS 生产级增强路线图（Route B，已记录暂缓）](age-3dgs-production-roadmap.md)。总体架构依据见 [AGE 后 M2 3D 架构设计](age-3d-threejs-wgpu-architecture.md)，轨道 B 旗舰示例游戏的四阶段品类选型与演进规划见 [AGE 3D 旗舰示例游戏演进路线图](age-3d-flagship-games-roadmap.md)。本路线以 **“每一波能力切片 + 对应 Three.js 官方示例复刻 + 社区 AI 生成 3D 游戏综合复刻”** 驱动迭代，优先补足 AI 无需重型美术管线即可写出高质量 3D 游戏与交互应用的关键能力。

## 1. 起点基线（AGE M2-ready）

截至 2026-12-06，AGE M2 已完成联合验收与正式签章（[age-m2-acceptance.md](../../../../age-examples/docs/specs/auto-graphics/age-m2-acceptance.md)，`93b9f90e85720475bd47c7e15357167a1a49f321`）：

- **已有 3D 基础能力**：
  - 基础 3D 场景、相机、单方向光与单 2048² 硬阴影（[node3d-directional-light-and-shadow.md](../../specs/auto-graphics/node3d-directional-light-and-shadow.md)）
  - 本地静态 glTF 2.0 / GLB 资产导入与闭包管理（[scene-assets-and-material-import.md](../../specs/auto-graphics/scene-assets-and-material-import.md)）
  - 不透明 GGX PBR 材质与 1–4 盏方向光（[opaque-pbr-and-multi-light.md](../../specs/auto-graphics/opaque-pbr-and-multi-light.md)）
  - 节点 TRS 动画播放与双 Clip 线性/短弧球面过渡（[transform-clips-and-state-transitions.md](../../specs/auto-graphics/transform-clips-and-state-transitions.md)）
  - UI + 2D + 3D 混合视口与 `AV / AC / A2R` 三端执行链
- **能力参照目录**：Three.js r187 固定目录与差距基线（[threejs-r187-coverage.md](../../../../age-examples/docs/design/threejs-r187-coverage.md)，commit `7e89746a687bb88271253698fa108b1dd59825d0`）。

---

## 2. 三波增强路线与「能力 ↔ 示例复刻」矩阵

### Wave 1：视觉表现质变（零外部美术资产即可呈现高级 3D 观感）

**核心目标**：解决当前“只能靠外部静态 GLB + 单调硬光”的瓶颈，让纯 Auto 代码凭借程序化几何、现代光照氛围和后处理即可做出视觉惊艳的 3D 场景。

| 批次 | 核心引擎能力增量 | 配套 Three.js r187 官方示例复刻（轨道 A） | 拟验证的关键技术点与 Oracle |
|---|---|---|---|
| **W1-1**<br>程序化几何原语 + GPU 实例化 | • `view-3d` 一级几何原语（`box` / `sphere` / `cylinder` / `cone` / `capsule` / `plane` / `torus`）及自定义顶点/索引缓冲区<br>• **GPU 实例化渲染（`InstancedMesh`）**：单批支持上千至上万实例矩阵与逐实例颜色/自定义属性 | • `webgl_geometries`<br>• `webgl_geometry_cube`<br>• `webgl_instancing_dynamic`<br>• `webgl_instancing_performance` | 原语顶点数/法线/UV 校验、逐实例变换与颜色矩阵更新、帧率/DrawCall 预算计量、超限拒绝与恢复 |
| **W1-2**<br>基础光照扩展与环境氛围 | • **多类型光源**：`PointLight`、`SpotLight`、`HemisphereLight`（支持距离衰减与聚光锥角）<br>• **环境氛围**：程序化天空（`Sky`）、轻量 IBL 环境反射（立方体/等距柱状环境贴图或程序化环境）、线性/指数雾效（`Fog` / `FogExp2`） | • `webgl_lights_hemisphere`<br>• `webgpu_lights_pointlights`<br>• `webgpu_lights_spotlight`<br>• `webgpu_sky`<br>• `webgpu_materials_envmaps`<br>• `webgpu_fog_height` | 逐灯能量衰减解析对比、金属度在环境反射下的响应、不同高度/距离雾效像素色值梯度、设备重建恢复 |
| **W1-3**<br>材质扩展与基础后处理管线 | • **材质能力**：法线贴图（`normalMap`）、金属度/粗糙度贴图、Alpha 透明与混合排序（`transparent` / `blending`）<br>• **基础后处理**：HDR 离屏渲染目标 + `ACESFilmicToneMapping` + 多级降采样/升采样 **Bloom**（泛光） | • `webgl_materials_normalmap`<br>• `webgl_materials_blending`<br>• `webgpu_tonemapping`<br>• `webgpu_postprocessing_bloom`<br>• `webgpu_postprocessing_bloom_emissive` | 切线空间法线凹凸光影响应、透明前后排序与深度写入边界、高动态自发光 Bloom 阈值与 ToneMapping 色调曲线验证 |

* **Wave 1 社区 AI Three.js 游戏综合复刻样本（轨道 B）**：
  - 复刻 **1–2 款纯程序化几何 + 霓虹/低多边形风格的社区 AI 生成 3D 小游戏**（典型形态：霓虹太空/隧道躲避跑酷、或低多边形无尽飞行/轨道射击）。
  - **验收重点**：不依赖任何外部 `.glb` 模型与手工贴图，仅靠 `W1-1..W1-3` + 既有音频/HUD，验证视觉吸引力、60fps 稳定性及 Auto 声明式源码的简洁度。

---

### Wave 2：3D 玩法交互闭环（消除 AI 写 3D 游戏的最大痛点）

**核心目标**：补齐拾取、相机、物理、粒子与角色动画，让 AI 不必手写脆弱的 3D 数学碰撞和矩阵胶水，直接通过声明式节点完成常见 3D 游戏玩法。

| 批次 | 核心引擎能力增量 | 配套 Three.js r187 官方示例复刻（轨道 A） | 拟验证的关键技术点与 Oracle |
|---|---|---|---|
| **W2-1**<br>射线拾取、通用相机与 3D 数学人体工学 | • **3D Raycasting**：屏幕坐标/鼠标事件自动射线投射到 `view-3d` 节点与 `InstancedMesh` 实例 ID，返回命中点/法线/距离<br>• **通用相机控制器**：开箱即用的 `Orbit`、`Follow`（第三人称平滑跟随）、`FirstPerson` / `PointerLock` 模式<br>• **Auto 3D 数学增强**：`Vec3` / `Quat` / `Mat4` / `lerp` / `clamp` / 伪随机与噪声原语 | • `webgl_interactive_cubes`<br>• `webgl_instancing_raycast`<br>• `misc_controls_orbit`<br>• `misc_controls_pointerlock`<br>• `misc_controls_fly` | 像素拾取与实例 ID 命中准确度、窗口 resize 后的射线逆投影、Orbit/PointerLock 输入与焦点切换边界 |
| **W2-2**<br>轻量 3D 物理中立服务（`rapier3d`） | • 直接封装 Rust **`rapier3d`** 为 AGE 中立物理服务（不从零自研物理引擎）<br>• 支持静态/动态/运动学刚体、Box/Sphere/Capsule/Convex 碰撞体、Trigger 触发器、物理射线与形状投射查询、内置角色/载具控制器辅助 | • `physics_rapier_basic`<br>• `physics_rapier_instancing`<br>• `physics_rapier_character_controller`<br>• `physics_rapier_vehicle_controller` | 固定 `Life.Tick` 步长下的物理确定性（自由落体、堆叠、斜坡行走、载具转向与碰撞回调事件触发） |
| **W2-3**<br>轻量 3D 粒子与 glTF 骨骼蒙皮动画 | • **3D 粒子**：Instanced Billboard 粒子发射器（颜色/缩放/速度生命周期曲线、透明混合与软粒子基础）<br>• **骨骼蒙皮（`SkinnedMesh`）**：扩展 `UI100/102` glTF 导入器支持 `JOINTS_0` / `WEIGHTS_0` 与逆绑定矩阵，支持 GPU 蒙皮及动作混合过渡 | • `webgl_points_billboards`<br>• `webgpu_particles`<br>• `webgl_animation_skinning_blending`<br>• `webgl_animation_skinning_morph` | 粒子发射寿命与 billboard 朝向、骨骼层级采样在指定时间 `t` 的关节姿态与权重混合验证 |

* **Wave 2 社区 AI Three.js 游戏综合复刻样本（轨道 B）**：
  - 复刻 **1–2 款包含物理交互、拾取或角色/载具操控的社区 AI Three.js 3D 游戏**（典型形态：3D 街机赛车 / 3D 物理平台跳跃或塔防点击 / 第一人称简易射击切片，同时可对标官方 `games_fps` 示例）。
  - **验收重点**：验证 AI 常见高频痛点（物理穿模、斜坡卡顿、点击选中偏差、相机穿墙）是否被 AGE 声明式骨架与 `rapier3d` 服务彻底消解。

---

### Wave 3：高级图形、大规模场景与生产扩展（按真实场景与 AutoForge 反馈触发）

**核心目标**：支撑体素/地形类较大规模 3D 场景、可编程着色器与进阶角色表现，并与 AutoForge（R3）AI 创作工作流深度打通。

| 批次 | 核心引擎能力增量 | 配套 Three.js r187 官方示例复刻（轨道 A） | 拟验证的关键技术点与 Oracle |
|---|---|---|---|
| **W3-1**<br>大规模场景与性能优化 | • 视锥剔除（Frustum Culling）与多级 LOD / `BatchedMesh` 合批<br>• 地形高度图网格与体素分块（可与 `UI099` 分块思路协同）<br>• 多点光源 Clustered Shading 探索与多阴影优化 | • `webgl_batch_lod_bvh`<br>• `webgl_geometry_terrain_raycast`<br>• `webgpu_lights_clustered_city` | 万级静态/半静态对象剔除率、DrawCall 压降、地形碰撞与高精度射线拾取性能指标 |
| **W3-2**<br>Compute 粒子与自定义 WGSL 材质扩展 | • 向 `view-3d` 开放受控的自定义 WGSL 材质片段 / Uniform 绑定或面向未来的节点着色器入口<br>• `wgpu` Compute Shader 驱动大规模 GPU 粒子与顶点动画 | • `webgpu_compute_points`<br>• `webgpu_particles_soft` | Compute Buffer 读写屏障、百万级点云/粒子帧时验证、坏 WGSL 编译错误向共同前门的安全回传与保旧恢复 |
| **W3-3**<br>高级游戏系统按需接入 | • 3D 导航网格（NavMesh）与寻路辅助<br>• 高级动画（IK / 变形目标 Morph Targets）<br>• 进阶后处理（SSAO / DOF）与更多 glTF 扩展（Draco 压缩、玻璃折射 `Transmission`） | • `webgl_animation_skinning_ik`<br>• `webgl_materials_physical_transmission`<br>• `webgl_animation_keyframes` | 复杂角色与透明折射材质真实画面、大型压缩资产加载内存与解压耗时边界 |
| **W3-4**<br>3D Gaussian Splatting 混合渲染（`splat3d`）<br>*（在 `W3-2` Compute 后推进）* | • 在 `view-3d` 引入一等节点 `splat3d`（支持 `.spz` / `.splat` / `.ply` 内容哈希资产闭包）<br>• 基于 `wgpu` Compute Shader 实现视锥剔除、屏幕投影、GPU Radix Sort 与 Indirect Draw<br>• 与现有 Opaque PBR Mesh 共享深度缓冲实现正确前后遮挡；中长期参考 Spark 2.0（MIT）Rust LoD Splat Tree 思路支持恒定预算切片（`.rad`） | • `webgpu_gaussian_splat` | 百万级高斯点排序帧时、Mesh 与 Splat 交叉遮挡深度对照、`Raycaster` 拾取及超点预算拒绝/恢复 |

* **Wave 3 社区 AI Three.js 游戏综合复刻样本（轨道 B）**：
  - 复刻 **1 款体素建造/地形探索或中等规模关卡制 3D 游戏**，以及 **1 个“传统 Mesh 角色 + 物理代理进入 3DGS AI 世界场景”的混合可玩切片**，并纳入 **AutoForge** 端到端测试：由 Agent 在现有工程上提案修改场景、物理参数与光影氛围，验证“AI 提案 → 编译预览 → 原生导出”全链路。

---

## 3. 推进节奏、跨仓协作与三端策略

### 3.1 跨仓职责边界

| 仓库 | 职责 |
|---|---|
| `auto-ui` | 公共 3D 渲染管线（`render3d`）、资产加载（`assets`）、`rapier3d` 物理封装、宿主 Surface 与版本化能力合同 |
| `age-examples` | 轨道 A（Three.js r187 官方复刻）与轨道 B（社区 AI Three.js 游戏复刻）源码、离线合规资产闭包、视觉/物理 Oracle 与回归脚本 |
| `auto-lang` | 共同前门 Schema 槽位扩展、3D 数学标准库（`Vec3`/`Quat`/`Mat4` 等）、AV/AC/A2R 端口增量 |
| `auto-forge` | 作为重要消费方，在每波结束时以真实 AI 3D 创作任务验证能力人体工学与编译预览闭环 |

### 3.2 推荐交付节奏（继承 M2 已验证模式）

为避免每个小图形切片都重复拉长三端联合编译周期，建议沿用 M2 `UI099–102` + `1102/1187` 验证过的高效节奏：

1. **单能力切片（`W*-*`）：中立实现 + AV + 轨道 A 官方示例复刻先行**
   - 优先打通 `auto-ui` 公共 Rust 实现、Schema/AV 作者接入，并在 `age-examples` 落地对应的 Three.js 官方示例复刻与像素/数值 Oracle，快速迭代手感和默认参数。
2. **每波收尾（Wave Gate）：轨道 B 游戏复刻 + AC / A2R 三端补齐**
   - 整波基础能力齐备后，集中完成该波的 **社区 AI 3D 游戏综合复刻**，并统一补齐整波能力的 **AC 字节码与 A2R 原生编译验收**，形成可对外演示和 AutoForge 消费的阶段里程碑。

---

## 4. 已确认启动决策与 W1-1 首包范围（2026-12-09）

### 4.1 已确认的三项启动决策

1. **首包切入**：优先启动 **`W1-1`（程序化几何原语 + GPU `InstancedMesh`）**，同步搭配 **`Vec3` / `Quat` / `Mat4` / `lerp` / `clamp` 等基础 3D 数学表达前置**。
2. **双轨复刻目录与选型规范**：在 `age-examples` 中固定使用 `examples/threejs/` 存放 r187 官方单能力复刻、使用 `showcases/ai-3d-games/` 存放开源社区 AI 3D 游戏综合复刻；社区样本优先 **MIT / Apache-2.0 / CC0** 开源项目或纯玩法规格 + 程序化/原创资产复刻，严禁无许可搬运外部美术资产。
3. **三端交付节奏**：单能力切片采用 **中立 Rust 实现 + AV 作者接入 + 轨道 A 官方示例复刻** 快速闭环；每波收尾时集中交付 **轨道 B 社区 AI 3D 游戏综合复刻** 并统一补齐 **AC / A2R 三端验收**。

### 4.2 W1-1 首包实查落位与协同计划（已交付归档 `10/10`）

* **协同计划**：[auto-ui/PLAN-163](../../plans/archive/163-age-w1-1-procedural-geometry-instancing-and-math3d.md)（`auto-lang` `306a82d9a1`、`auto-ui` `6e77f64a`）→ [age-examples/PLAN-033](../../../../age-examples/docs/plans/archived/033-age-w1-1-threejs-geometry-and-instancing-examples.md)（`d44294e`，轨道 A 首批 4 例全绿归档）。

### 4.3 W1-2 光照、天空、IBL 与雾效协同计划（已交付归档 `10/10`）

* **协同计划**：[auto-ui/PLAN-164](../../plans/archive/164-age-w1-2-lighting-sky-ibl-and-fog.md)（`auto-lang` `db9d8718e4`、`auto-ui` `af914315`/`9b049e83`）→ [age-examples/PLAN-034](../../../../age-examples/docs/plans/archived/034-age-w1-2-threejs-lighting-and-environment-examples.md)（`d8068b6`，轨道 A 第二批 6 例 `9/9` 全绿归档）。

### 4.4 W1-3 PBR 贴图、透明混合与 HDR Bloom 协同计划（已交付归档 `10/10`）

* **协同计划**：[auto-ui/PLAN-165](../../plans/archive/165-age-w1-3-materials-blending-and-hdr-bloom.md)（`auto-lang` `0f5dacd52f`、`auto-ui` `edc21f24`）→ [age-examples/PLAN-035](../../../../age-examples/docs/plans/archived/035-age-w1-3-threejs-materials-and-postfx-examples.md)（`1bb2668`，轨道 A 第三批 5 例 `9/9 <= 3.94s` 全绿归档）。
* **`auto-lang` 能力与 Schema 前置**：启用 `age3d.materials-postfx.v1`（`CAP_AGE3D_MATERIALS_POSTFX`），为 `primitive3d`/`instancedMesh` 增加 5 通道 PBR 贴图（`albedo_map`/`normal_map`/`roughness_map`/`metallic_map`/`emissive_map` + `normal_scale`）、透明度与混合（`opacity`/`transparent`/`blending`）及 `postfx3d`（`tonemapping`/`exposure`/`bloom_*`），前门强制拦截路径穿越并经 `IF-AGE-GFX-AV/W1-3` 同步到 AV。
* **`auto-ui` GPU 管线与宿主**：`MeshStore::get_or_upload_scene_with_uv` 按需上传 UV0、`lighting_env.wgsl` 切线空间导数法线扰动 + 透明实例后向距离排序、`postfx.rs`/`postfx.wgsl` `Rgba16Float` HDR 离屏与 4 级 Bloom/5 曲线 ToneMapping，以及 `LightingEnvSession::mount_materials_postfx` 与 `age-scene-player --postfx` E2E 闭环。

### 4.5 Wave 1 收口门协同计划（已完成并归档：`PLAN-170` + `PLAN-036`）

* **协同计划**：[auto-ui/PLAN-170](../../plans/archive/170-age-w1-ac-a2r-three-backend-parity.md)（archived 10/10，`auto-lang` `344ca261d9`、`auto-ui` `a2948227`，已重建 `release/age-scene-player.exe` 并验证 W1-1..W1-3 AV/AC/A2R `max_channel_diff <= 1`）→ [age-examples/PLAN-036](../../../../age-examples/docs/plans/archived/036-age-w1-closing-gate-track-b-and-three-backend.md)（archived 10/10，`age-examples` `cd45ff4`，轨道 B 旗舰 AI 3D 游戏复刻 `neon_tunnel_runner` 6 draws / 55 instances 四态 + W1-1..W1-3 代表例 `verify_wave1_gate.py --controls` 144.63s 全项 AV/AC/A2R `max_diff = 0`，`r187_full_coverage_count = 0 / 621`）。

### 4.6 Wave 1 实机可玩窗口与直启 `.exe` 扩展打磨（已交付归档：`PLAN-171/173/174` + `PLAN-037/038/039`）

* **实窗桌面交互试玩**：[auto-ui/PLAN-171](../../plans/archive/171-age-3d-interactive-game-window.md)（`31c4548a`）→ [age-examples/PLAN-037](../../../../age-examples/docs/plans/archived/037-neon-tunnel-runner-playable-window-polish.md)（`521d22a`），交付原生桌面可玩窗口 `age-3d-window` 与完整试玩游戏循环。
* **玩法重塑与物理手感**：[auto-ui/PLAN-173](../../plans/archive/173-age-3d-window-smooth-steering-and-multi-obstacles.md)（`eddd059b`）→ [age-examples/PLAN-038](../../../../age-examples/docs/plans/archived/038-neon-tunnel-runner-gameplay-and-visual-overhaul.md)（`5d6c369`），交付 60 Hz 连续线性加减速转向、弯曲 3D 隧道、双型陨石 PBR 与护眼深空配色。
* **四层 3D 爆炸与零参数 `.exe` 直启**：[auto-ui/PLAN-174](../../plans/archive/174-age-3d-window-direct-exe-and-explosion-fx.md)（`6f26bff3`）→ [age-examples/PLAN-039](../../../../age-examples/docs/plans/archived/039-neon-tunnel-runner-explosion-fx-and-direct-exe.md)（`5383fcc`），交付同级 `game.json` 零参数 `.exe` 自动直启与 4 层 3D 爆炸 / `.ShieldBurst` / 30 Hz 相机震动，主仓 `verify_wave1_gate.py --controls` 213.52s 全绿（`max_diff = 0`, `0/621`）。

---

## 5. Wave 2 协同实施计划清单（已交付归档）

依据第 2 节 Wave 2 目标与第 3.2 节双轨交付节奏，已交付归档 4 组协同实施计划（`W2-1` → `W2-2` ∥ `W2-3` → `Wave 2 收口门`）：

| 批次 | 引擎/语言侧 Plan（`auto-ui` 同组统筹 `auto-lang`） | 内容/示例侧 Plan（`age-examples`） | 核心交付与验证入口 | 当前状态 |
|---|---|---|---|---|
| **W2-1**<br>射线拾取 + 相机控制 + 数学/噪声 | [auto-ui/PLAN-175](../../plans/archive/175-age-w2-1-raycasting-camera-controls-and-math3d.md) | [age-examples/PLAN-040](../../../../age-examples/docs/plans/archived/040-age-w2-1-threejs-raycasting-and-camera-examples.md) | `math3d.at` 噪声/阻尼/Ray3、Raycasting、`Orbit`/`Follow`/`FirstPerson`/`Fly`、轨道 A 5 例 + `verify_threejs_w2_1.py` | 引擎与示例已交付归档 |
| **W2-2**<br>轻量 3D 物理（`rapier3d`） | [auto-ui/PLAN-176](../../plans/archive/176-age-w2-2-rapier3d-physics-service.md) | [age-examples/PLAN-041](../../../../age-examples/docs/plans/archived/041-age-w2-2-threejs-rapier3d-physics-examples.md) | `rapier3d` 世界/刚体/碰撞体/Sensor、`Character`/`Vehicle` 控制器、轨道 A 4 例 + `verify_threejs_w2_2.py` | 引擎与示例已交付归档 |
| **W2-3**<br>Billboard 粒子 + glTF 骨骼蒙皮 | [auto-ui/PLAN-177](../../plans/archive/177-age-w2-3-billboard-particles-and-skinned-mesh.md) | [age-examples/PLAN-042](../../../../age-examples/docs/plans/archived/042-age-w2-3-threejs-particles-and-skinning-examples.md) | `particleEmitter3d`（单 DrawCall Billboard）、glTF `SkinnedMesh`（<=128 骨骼）与 Morph、轨道 A 4 例 + `verify_threejs_w2_3.py` | 引擎与示例已交付归档 |
| **Wave 2 收口门**<br>三端对齐 + 轨道 B 综合游戏 | [auto-ui/PLAN-178](../../plans/archive/178-age-w2-ac-a2r-three-backend-parity.md) | [age-examples/PLAN-043](../../../../age-examples/docs/plans/archived/043-age-w2-closing-gate-track-b-and-three-backend.md) | W2-1..W2-3 AV/AC/A2R 三端对齐 + 轨道 B 2 款游戏（`arena_fps_bot` / `arcade_rally_3d`）+ `verify_wave2_gate.py` | 引擎、轨道 A/B 与三端总验收已交付归档 |

---

## 6. Wave 3 协同实施计划清单（2026-12-12，`archived`）

依据第 2 节 Wave 3 目标与 [AGE 3D 旗舰示例游戏演进路线图](age-3d-flagship-games-roadmap.md)（Stage 3A/3B & Stage 4），立项 5 组协同实施计划（**推进顺序：`W3-1` → `W3-2` → `W3-3` → `W3-4` → `Wave 3 收口门`**）：

| 批次 | 引擎/语言侧 Plan（`auto-ui` 同组统筹 `auto-lang`） | 内容/示例侧 Plan（`age-examples`） | 核心交付与验证入口 | 当前状态 |
|---|---|---|---|---|
| **W3-1**<br>视锥剔除/LOD/BVH + 地形/体素 + Clustered 光照 | [auto-ui/PLAN-186](../../plans/archive/186-age-w3-1-lod-terrain-voxel-and-clustered-lights.md) | [age-examples/PLAN-044](../../../../age-examples/docs/plans/archived/044-age-w3-1-threejs-lod-terrain-and-clustered-examples.md) | `batchedMesh3d`、`terrain3d`、`voxelChunk3d`、`clusteredLights3d`、轨道 A 3 例 + `verify_threejs_w3_1.py` | 已交付归档 |
| **W3-2**<br>Compute 粒子 + 自定义 WGSL 材质 | [auto-ui/PLAN-187](../../plans/archive/187-age-w3-2-compute-particles-and-custom-wgsl.md) | [age-examples/PLAN-045](../../../../age-examples/docs/plans/archived/045-age-w3-2-threejs-compute-and-particles-examples.md) | `computeParticles3d`、`customMaterial3d`（受控 WGSL 片段 + Uniform + 编译保旧回退）、轨道 A 2 例 + `verify_threejs_w3_2.py` | 已交付归档 |
| **W3-3**<br>NavMesh + IK/Morph + Transmission/SSAO/DOF | [auto-ui/PLAN-188](../../plans/archive/188-age-w3-3-navmesh-ik-transmission-and-postfx.md) | [age-examples/PLAN-046](../../../../age-examples/docs/plans/archived/046-age-w3-3-threejs-ik-transmission-and-keyframes.md) | `navMesh3d`、`navAgent3d`、`ikChain3d`、`keyframeRig3d`、`transmissionMaterial3d`、`postfxAdvanced3d`、轨道 A 3 例 + `verify_threejs_w3_3.py` | 已交付归档 |
| **W3-4**<br>3D Gaussian Splatting（`splat3d`） | [auto-ui/PLAN-189](../../plans/archive/189-age-w3-4-gaussian-splatting.md) | [age-examples/PLAN-047](../../../../age-examples/docs/plans/archived/047-age-w3-4-threejs-gaussian-splat-example.md) | `splat3d`（`.splat`/`.ply`/`.spz`、Compute 剔除/投影/GPU Radix Sort + Mesh 深度遮挡）、轨道 A 1 例 + `verify_threejs_w3_4.py` | 已交付归档 |
| **Wave 3 收口门**<br>三端对齐 + Stage 3/4 旗舰复刻 | [auto-ui/PLAN-190](../../plans/archive/190-age-w3-closing-gate-three-backend-and-flagships.md) | [age-examples/PLAN-048](../../../../age-examples/docs/plans/archived/048-age-w3-closing-gate-flagship-showcases.md) | W3-1..W3-4 AV/AC/A2R 三端对齐 + Stage 3B 仙侠开放世界/Stage 4 光影体素沙盒/3DGS 混合切片 + `verify_wave3_gate.py` | 已交付归档 |
