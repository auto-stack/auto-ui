# AGE 2D 第三阶段（Phase 3）：对标 Godot 4 2D 源码级差距审计与深度对齐架构设计

> **2026-12-13 · target-state r1（承接 Phase 1 `W2D-1A..W2D-4` 与 Phase 2 `W2D-5..W2D-10` 全部交付；审计基准：本地 `D:\github\godot` Godot 4 源码树 vs `auto-ui` 提交 `550ade36`）**。  
> 本文档通过逐源码对比 Godot 4 的 2D 节点层（`scene/2d/*`、`scene/resources/2d/*`、`scene/animation/*`、`scene/gui/rich_text_label.h`）、服务层（`servers/physics_2d/*`、`servers/navigation_2d/*`、`servers/rendering/renderer_rd/*`、`servers/audio/effects/*`）与编辑器插件（`editor/scene/2d/*`），系统梳理 AGE 2D 目前存在的 **9 大板块功能缺口** 与 **11 个已实现子系统的细节深度差距**，并确立 Phase 3（**W2D-11 ～ W2D-15**）的优化与演进路线。

---

## 1. 审计总览：AGE 2D 当前水位 vs Godot 4 2D 标杆

截至 `W2D-10`（`PLAN-221 .. PLAN-233`）交付，AGE 2D 已经完成了商业 2D 引擎的基础核心闭环：`SceneTree2D` + `SignalBus2D` + `Tween2D` + `AnimationPlayer2D`、`InputMap` + XInput、`LightOccluder2D` + `LitSprite2d`、`CanvasMaterial2D` (WGSL) + `PostFx2dPass` + `GpuParticles2dSystem`、`PlatformerBody2d` + `rapier2d`、`AudioEngine` + `spatial2d`、`Skeleton2d` + `NavigationRegion2d` + `RvoCrowd2d` + `RichTextLabelState`、`age-2d-studio` 2.0 与 `.pck` 打包器。

但从**“架构完整度、表现细节、运行时一体化与交互式工作流”**四条标准对比 Godot 4 源码，仍存在两类显著差距：
1. **大块能力缺失（9 项）**：如 `CanvasLayer` / `CanvasGroup` / `BackBufferCopy` 合成图、`MultiMeshInstance2D` 实例化、Compute 2D SDF、`AnimationTree` 状态机与混合空间、`Path2D` / `Curve2D`、`VisibleOnScreenNotifier2D` / `Enabler2D`、带洞/多区/动态障碍物完整导航、真音频 DSP 效果链与连续空间音轨追踪、真 GPU 动态富文本字形渲染、以及工作台的鼠标交互式可视化编辑与 `.pck` 运行时挂载闭环。
2. **已有能力的细节深度缺失（11 项）**：例如 `PlatformerBody2d` 与 `PhysicsWorld2d` (`rapier2d`) 处于双轨分离、`lighting2d` 硬编码 2D shader 且缺少 `DirectionalLight2D` / 纹理光 / 点阵混合、`TileMapV2` 缺多边形碰撞/物理层与 Y-Sort 单瓦片精细锚点、`RichTextLabelState` 尚缺字体真渲染后端与自动换行、`PckPackager` 只打包尚未打通 `AssetSource` 运行时读取。

---

## 2. 大块能力缺失清单（9 大缺失板块）

| 编号 | 缺失板块 | Godot 4 源码对照（`D:\github\godot`） | AGE 2D 现状 | 商业游戏影响 |
| :--- | :--- | :--- | :--- | :--- |
| **G-01** | **统一 2D 合成图、作用域与 GPU SDF** | `scene/2d/canvas_group.h`、`back_buffer_copy.h`、`multimesh_instance_2d.h`、`mesh_instance_2d.h`、`servers/rendering/renderer_rd/shaders/canvas_sdf.glsl` | `window2d.rs` 为固定顺序手写渲染管线；`SubViewport2d` 未接入场景树节点；无 `CanvasLayer`（视差/HUD 独立相机与缩放）、无 `CanvasGroup`（子树统一不透明度/离屏合并）、无 `BackBufferCopy`（局部热浪/玻璃折射 `SCREEN_TEXTURE`）、无 GPU 2D SDF 距离场 | 无法实现半透明角色整体淡出不露内部关节、全局镜头转场滤镜（全屏冻结/水波折射局部窗口）、百万草叶/萤火零 CPU 实例化 (`MultiMesh2D`) 与 SDF 阴影/粒子弹性碰撞 |
| **G-02** | **`AnimationTree` 混合树与状态机** | `scene/animation/animation_tree.h`、`animation_node_state_machine.h`、`animation_blend_space_1d.h`、`animation_blend_space_2d.h`、`animation_blend_tree.h` | 仅有单一线性时间轴播放器 `AnimationPlayer2D`（`crates/autographics-prototype/src/scene2d/anim_player.rs`）与简单离散状态表 `SpriteAnimGraph` | 缺少按移动方向/速度连续混合的 2D 混合空间（`BlendSpace2D`）、状态机交叉淡入淡出（`Crossfade`）、骨骼局部覆盖混合（如边跑边挥剑）与树状逻辑节点（`OneShot`/`Add2`/`TimeScale`） |
| **G-03** | **`Path2D` / `Curve2D` 样条轨道系统** | `scene/2d/path_2d.h`（`Path2D`、`PathFollow2D`）与 `scene/resources/curve.h`（Cubic Bezier 弧长参数化 LUT） | 仅支持两极点直线插值或手动关键帧，无贝塞尔样条曲线 | 横版过山车/巡逻飞行物、Bullet-Hell 弹幕轨迹、相机运镜轨道、河流/道路程序化铺设缺乏标准曲线底座 |
| **G-04** | **视锥裁剪激活与远端同步节点** | `scene/2d/visible_on_screen_notifier_2d.h`（`VisibleOnScreenNotifier2D` / `VisibleOnScreenEnabler2D`）、`remote_transform_2d.h` | 无内置视口可见性通知节点，NPC/敌人/粒子在大世界地图仍全量每帧步进 | 开放世界 RPG/银河城（如 `120×120+` 大图）难以零成本实现离屏休眠（`Enabler2D`）与武器/挂件跨子树同步（`RemoteTransform2D`） |
| **G-05** | **`Area2D` 物理空间场与柔性/布娃娃骨骼** | `scene/2d/physics/area_2d.h`（`gravity_space_override`、点重力、`linear/angular_damp`、`audio_bus_override`）、`physical_bone_2d.h`、`skeleton_modification_2d_jiggle.h` | `Area2D` 仅做 AABB 重叠与 `area_entered/exited` 信号；`Skeleton2d` 仅刚性几何变换 | 缺少水体浮力/重力反转区、黑洞点吸引场、进水自动切换低通音频总线、角色披风/头发飘动 (`Jiggle`) 与击飞物理布娃娃 (`PhysicalBone2D`) |
| **G-06** | **完整多区域导航与动态障碍物生态** | `scene/2d/navigation/navigation_region_2d.h`、`navigation_link_2d.h`、`navigation_obstacle_2d.h`、`servers/navigation_2d/*` | 仅支持单个无洞简单多边形 `NavigationRegion2d` 与纯圆盘 RVO；无多区边缘缝合、无跳跃/传送捷径链路、无动态雕刻障碍 | 室内/广场有柱子（内部镂空/多边形挖洞）无法直接导航；跨越跨桥/传送门/梯子的多区联合寻路无法原生串联；放置箱子无法动态更新 NavMesh |
| **G-07** | **真音频 DSP 效果链与交互式音轨** | `servers/audio/effects/audio_effect_{reverb,eq,filter,compressor,limiter,delay,chorus,pitch_shift}.h`、`audio_stream_interactive`（或节奏/淡变切轨） | `BusEffectPreset` 仅在单次 `play_sfx_spatial` 时产生静态 1 tap delay 或音量乘法；BGM 仅单轨循环 | 缺乏真实实时流式 Biquad 低通/高通/EQ 滤波器、真多延迟线 Freeverb 混响尾音（不会对已播声音实时生效）、动态 BGM 分层无缝过渡与实时移动声源多普勒/持续追随 |
| **G-08** | **GPU 真富文本排版渲染与字体流式图集** | `scene/gui/rich_text_label.h`（30 种 `ItemType`：换行、居中/两端对齐、表格、`[img]`、`[url]` 元数据、轮廓/阴影、CJK 断词）、`TextServer` | `RichTextLabelState` 在 `window2d.rs` 中仅以彩色矩形色块演示，`TextRenderer` 固定 2048 字形容量且构造时静态预烘字符集（不支持运行期动态汉字） | 对话框无法真正渲染任意长段 CJK + 彩色高亮 + 波浪文字 + 表情图标 + 超链接点击交互 |
| **G-09** | **工作台交互式所见即所得与 `.pck` 运行时挂载** | `editor/scene/2d/*`（视口拖拽 Gizmo、多边形点编辑、TileSet 场景笔刷、可视时间轴）、运行时 `ProjectSettings.load_resource_pack` | `age-2d-studio` 2.0 具备 headless `SceneEditor2d`/`DebugOverlay2d`/`PckPackager` 数据内核，但工作台 UI 未直接渲染交互视口并响应鼠标拖拽；`Window2dSession` 尚未从 `.pck` 直接加载工程 | 开发者无法用鼠标真正在画面里拖拽节点/碰撞顶点/动画曲线，导出的 `.pck` 也无法一键脱离散落文件目录运行 |

---

## 3. 已实现能力的细节深度缺失审计（11 个模块逐项清单）

以下对照本地 `D:\github\godot` 源码逐项核查 AGE 2D 已落地模块的内部实现细节：

| 模块 | AGE 源码位置 | 已实现能力 | 对标 Godot 4 的具体细节缺失 |
| :--- | :--- | :--- | :--- |
| **1. 横版角色物理** | `crates/autographics-prototype/src/physics2d/platformer.rs` | 土狼跳、跳跃缓冲、单向平台下穿、斜坡行进、移动平台水平跟随 | 1) **双轨割裂**：`PlatformerBody2d` 用独立纯数值 AABB 步进，未复用 `rapier2d` 世界（导致无法与动态 `RigidBody2D`/弹珠/关节/Polygon 交互）；<br>2) **缺失 Godot `CharacterBody2D` 关键机制**：`move_and_slide` 多轮迭代、`floor_constant_speed`（上下坡保持恒定切向速率）、`floor_stop_on_slope`、`is_on_wall()`/`is_on_ceiling()`、`get_slide_collision`、`platform_on_leave`（离开移动平台保留惯性动量）、斜坡防起飞 `apply_floor_snap` 与固定物理步（`FixedTimestep`）+ 帧间插值 |
| **2. 2D 物理世界与关节** | `crates/autographics-prototype/src/physics2d/world.rs` | `rapier2d` 静态/动态/运动学刚体、32-bit `CollisionLayerMask`、`Pin`/`Spring`/`Prismatic` 关节、CCD、`raycast_masked`、`shapecast_circle` | 1) 缺 `GrooveJoint2D` 滑槽长度上限与 `OneWay` 原生支持在通用刚体路径里；<br>2) 缺 `ShapeCast` 多矩形/胶囊通用接口与碰撞法线/穿透深度完整报告；<br>3) 碰撞事件缺每对 `(Body, Sensor)` `shape_index` 与稳定按序派发队列；<br>4) 缺失多边形自动凸分解（支持凹多边形 `ConcavePolygonShape2D` / `Chain` 段碰撞） |
| **3. 2D 实时光影与材质照射** | `crates/autographics-prototype/src/render2d/lighting2d.rs`、`lit_sprite2d.rs` | `PointLight2d`、`LightOccluder2D`、`ShadowFilter2D` (`None`/`Pcf5`/`Pcf13`)、`LightBlendMode` (`Add`/`Sub`)、`CanvasModulate`、`lit_sprite2d` 法线/高光计算 | 1) **缺 `DirectionalLight2D`**（全局太阳/月光平行方向阴影，参见 `light_2d.h:185`）；<br>2) **缺聚光/纹理投射光**（Godot `PointLight2D` 依赖 `texture` 衰减贴图与 `texture_offset/scale`，可做手电筒扇形光与彩色花窗投影）；<br>3) **缺 Light `Mix` 混合模式**、Light `z_min..z_max` 层范围过滤、与 `height` 伪 3D 高度角阴影偏移；<br>4) **GPU 遮挡器上限**（当前硬编码 `MAX_OCCLUDER_SEGMENTS_2D = 1024`，且大场景无 BVH/四叉树或 GPU SDF 加速裁剪） |
| **4. 2D 自定义 Shader 与后处理** | `crates/autographics-prototype/src/render2d/canvas_material2d.rs`、`postfx2d.rs` | WGSL 片段模板注入、4 套内置材质预设、separable Gaussian Bloom、水面倒影、暗角与调色、`SubViewport2d` | 1) **缺顶点着色器扩展钩子**（无法做旗帜/草叶顶点风动扭曲、`pixel_snap` 顶点级变换）；<br>2) **缺 `BackBufferCopy` / `SCREEN_TEXTURE` 机制**（当前 `CanvasMaterial2D` 不能采样当前已绘制屏幕背景实现透明折射、局部马赛克）；<br>3) **缺 `CanvasItemMaterial` 轻量配置**（Particles Animation Sheet 切帧、Shader `LightOnly` 只在光照下显形、`Unshaded` 无视阴影模式） |
| **5. GPU 2D 粒子系统** | `crates/autographics-prototype/src/render2d/gpu_particles2d.rs` | `@compute` 模拟（最多 16384 粒子）、Alpha/Additive、4 种粒子形状、季节预设 | 1) **无纹理与图集帧动画支持**（当前仅着色器数学形状 `shape: 0..3`，未绑定自定义 Sprite/Flipbook）；<br>2) **无粒子拖尾/条带**（Godot `GPUParticles2D.trail_enabled`、`trail_sections`、`trail_lifetime`）；<br>3) **无 Sub-Emitter 子发射器**（雨滴落地溅水花、`sub_emitter`）；<br>4) **无发射形状模式**（点/圆环/纹理像素 Mask 发射、`local_coords` 局部跟随 vs 世界空间残影、与 2D SDF 碰撞反弹） |
| **6. TileMapV2 与 TileSetV2** | `crates/autographics-prototype/src/render2d/tilemap_v2.rs`、`tileset.rs` | `16×16` 稀疏 Chunk、多图层、`Square`/`IsoDiamond`/`IsoStaggered`、`Cardinal4`/`Blob47`/`TerrainPeering`、动画瓦片、随机权重 | 1) **缺物理层（Physics Layers）**，瓦片只能标 `solid: bool` + 单一 AutoBump，不支持每个瓦片多个多边形碰撞体、单向平台边缘标记与摩擦力/弹性材质；<br>2) **缺导航层（Navigation Layer）**与 **光照遮挡层（Occlusion Layer）** 直接随瓦片绘制自动生成；<br>3) **缺 `Alternative Tiles`（镜像/旋转 90°/颜色调制复用同一图块）** 与 **Scenes Collection Source**（把宝箱/树/门场景作为瓦片笔刷直接刷进地图）；<br>4) **运行时合并批处理**：`TileSetV2` 多图集混用时缺自动排序合批减少 Draw Call |
| **7. 2D 骨骼与 IK** | `crates/autographics-prototype/src/render2d/skeleton2d.rs` | FK 变换计算、`TwoBoneIk2d` 解析解、`FabrikIk2d`、`SkeletonMeshDeformer2d` (CPU 蒙皮) | 1) **缺失 Godot `SkeletonModification2D` 堆栈与约束**：缺关节角度限制 (`min/max_angle` 防肘部反折)、`CCDIK`、`LookAt`、`Jiggle`（弹簧物理飘动）与 `PhysicalBones2D`；<br>2) **缺 GPU 蒙皮管线**：目前变形仅输出顶点坐标数组，未对接 GPU `Polygon2D` UV 纹理网格渲染管线；<br>3) **缺 `Bone2D` 与 `SceneTree2D` 节点融合**：骨骼尚未挂入 `SceneTree2D` 作为可附着武器/粒子/碰撞体的真场景节点 |
| **8. 2D 多边形导航与 RVO** | `crates/autographics-prototype/src/gameplay2d/navmesh2d.rs` | 单多边形耳切三角化、门户图 A*、Funnel 平滑、`RvoCrowd2d` 基本互避 | 1) **不支持带洞多边形（Holes / 内部柱子）与多 `NavigationRegion2d` 自动焊接合并**；<br>2) **缺乏完整 ORCA 线性规划解算**：当前 RVO 使用局部斥力+切向偏置，在 10+ 密集人群交叉口易出现抖动或卡滞（Godot 使用标准 RVO2/ORCA 半平面线性规划 + 静态多边形障碍避让 `NavigationObstacle2D`）；<br>3) **缺 `NavigationLink2D`（桥上/传送门跨层跳转）** 与 **寻路层掩码 (`navigation_layers`)**、走廊最大搜索深度限制与路径简化（RDP epsilon） |
| **9. 富文本与本地化渲染** | `crates/autographics-prototype/src/gameplay2d/richtext_i18n.rs`、`render2d/text.rs` | BBCode 解析、打字机速度/跳过、`I18nTable` 双语占位替换 | 1) **`TextRenderer` 静态字集硬限制**：必须提前传入固定 `&str` 预烘字形，`2048` 上限固定单页图集，无法在游戏运行时按需光栅化新增中文词句与变色多字号字符；<br>2) **`RichTextLabelState` 无排版与布局引擎**：缺少最大行宽自动折行（Word/CJK-Wrap）、行高控制、`[url]` 点击/悬停命中区域返回、`[img]` 图文混排；<br>3) **`I18nTable` 缺复数规则与本地化资源热重载**：仅 `key -> string` 扁平字典，缺 `tr_n` 复数规则与字体回退链（Fallback Font Chain） |
| **10. 空间音频与总线效果** | `crates/autographics-prototype/src/audio/{mod.rs, spatial2d.rs}` | `AudioBus`、`BusEffectPreset`、`AudioListener2d`、`AudioStreamPlayer2d` 距离衰减与左右声道平像 | 1) **空间参数非连续实时**：只在 `play_sfx_spatial()` 触发瞬时计算一次 pan/gain，长音效或循环环境声（如溪流、火把）在玩家走动时无法逐帧更新音量与左右声道；<br>2) **`CaveReverb` 仍为单次伪回声 tap**：复用 `kira::play` 延迟复播 1 个弱音副本，缺乏真实实时混响、水下低通滤波（`Biquad` LPF）、总线级联路由（如 `CaveSFX -> Reverb -> Master`）与总线动态限制器（防爆音）；<br>3) **缺声音传播 `Area2D` 覆盖** 与最大同时并发发声实例上限控制 (`max_polyphony`) |
| **11. Studio 2.0 与打包导出** | `crates/autographics-auto-driver/src/studio2d/{scene_editor.rs, debug_profiler.rs, packager.rs}` | 数据模型层完整（场景树增改、Gizmo 数据、Undo/Redo、Debug 离屏 PNG、Profiler JSON、`AGEPCK01` 打包校验） | 1) **`Studio2dUi` 面板尚处工具条文本摘要级**：未把 `OffscreenTarget` 纹理直接嵌入 `Iced` 视口画布支持鼠标拖拽 Gizmo、画刷实时预览与曲线拖点；<br>2) **动画关键帧/信号编辑未完全持久化写回 `.scene2d.json` / 供 `Window2dSession` 直接加载工程**；<br>3) **`PckPackager` 为单向归档器**：`Window2dSession`、`TileMapV2::load` 与 `agp::assets` 缺少统一 `AssetVfs` 抽象，无法直接从 `.pck` 读取纹理/图集/Auto 脚本 |

---

## 4. Phase 3 核心架构决策建议（`D-2D-09` ～ `D-2D-13`）

为防止后续继续堆叠临时胶水代码，建议在开启 **W2D-11** 前冻结以下 5 项架构决策：

| 决策号 | 架构决策 | 解决的痛点与设计约束 |
| :--- | :--- | :--- |
| **`D-2D-09`** | **物理内核统一收口至 `rapier2d`（废除双轨分离）** | 让 `PlatformerBody2d` 演化为 `CharacterBody2D`（底层调用 `PhysicsWorld2d::shapecast`/多轮 `move_and_slide` 查询，直接与 `rapier2d` 刚体、`ConcavePolygon` 链式碰撞、`MovingPlatform`、`Area2D` 物理场、2.5D 高度过滤交互），并引入固定物理步（如 `60Hz`）+ 渲染位置插值。 |
| **`D-2D-10`** | **引入 GPU 2D SDF 统一加速管线（Compute Jump-Flood）** | 新增低分辨率世界空间 2D SDF Compute Pass，一次生成同时服务 3 处：**动态软阴影光追**、**GPU 粒子反弹碰撞**、与 **`CanvasMaterial2D` SDF 边缘发光/水域岸线泡沫着色器**。 |
| **`D-2D-11`** | **构建流式动态字形图集与真 `RichText` GPU 合批渲染器** | 升级 `render2d::text::TextRenderer` 为 LRU 按需光栅化动态页图集（支持任意运行时中文字符、字重描边、阴影与内联 `[img]` Atlas 图标），由 `RichTextLabelState` 完成折行布局后直接送 GPU 渲染真实图文与点击热区。 |
| **`D-2D-12`** | **真流式音频 DSP 效果链与连续空间声源句柄** | 在 `agp::audio` 中基于 `kira` Track/Effect 或内置实时音频样本回调图构建 `LowPassFilter`、`Reverb`、`Compressor/Limiter` 与总线路由，同时为 `AudioStreamPlayer2D` 维护可循环、可逐帧 `update_spatial(listener)` 调参的播放句柄。 |
| **`D-2D-13`** | **`AssetVfs` 虚拟文件系统打通“编辑器 → `.pck` → 运行时”闭环** | 抽象 `AssetSource` Trait（实现 `DirSource` 与 `PckVfsSource`，优先读内存索引表并在 `0` 拷贝切片内校验 SHA-256），使 `age-2d-window` 支持 `age-2d-window --pck game.pck` 单文件独立启动，且继续保持热重载兼容。 |

---

## 5. Phase 3 演进路线图（Wave 2D-11 ～ Wave 2D-15）

继续沿用验证成功的 **“引擎波次切片 + 轨道 A 专项门禁 Demo + 轨道 B 旗舰游戏演进”** 双轨节奏，建议按依赖顺序推进 5 个波次：

| 波次 | 主题 | 核心引擎能力与细节补齐清单 | 建议验证载体与门禁 |
| :--- | :--- | :--- | :--- |
| **W2D-11**<br>*(P0 基础大一统)* | **统一 2D 物理 (`CharacterBody2D` + `Area2D` 场) 与真 `RichText` 字体管线** | 1. **`physics2d` 统一**：`CharacterBody2D`（接 `rapier2d`、恒速斜坡、离开平台动量、多轮 `move_and_slide`、凸/凹多边形自动分解）；`Area2D` 重力/阻尼/音频总线空间覆盖；`GrooveJoint2D` & 固定步物理插值。<br>2. **真 `RichText` GPU 文本渲染**：动态 CJK 字体 LRU 图集、自动折行、描边/阴影、`[img]`/`[url]` 命中测试、`tr_n` 复数表。 | - 物理+UI 专项回归：角色跨斜坡/刚体箱/水中低重力区、点击富文本选项并实时清晰渲染全中文折行对话。<br>- 《风栖桃源》对话系统从占位框升级为真实高清中英双语 BBCode 渲染框。 |
| **W2D-12**<br>*(P0 渲染与特效率)* | **2D 合成图（`CanvasLayer` / `CanvasGroup` / `BackBufferCopy`）、GPU 2D SDF 与粒子增强** | 1. **渲染合成图**：`CanvasLayer`、`CanvasGroup`（整体透明合成）、`BackBufferCopy`（向 `CanvasMaterial2D` 暴露 `SCREEN_TEXTURE` 折射/畸变）。<br>2. **光影与粒子细节**：`DirectionalLight2D`、纹理贴图聚光、`LightBlendMode::Mix`、Jump-Flood GPU 2D SDF、GPU 粒子支持纹理切帧/拖尾/子发射器与 SDF 碰撞、`MultiMeshInstance2D`。 | - 新增 **合成/SDF/粒子 2D Showcase**：实现角色水下透明群组、火把+月光阴影、玻璃窗实时屏幕折射、火星粒子落地弹跳。<br>- 《风栖桃源》加入水面局部折射与整体人物淡出进门遮挡半透。 |
| **W2D-13**<br>*(P1 动画与曲线)* | **`AnimationTree` 混合状态机、`Path2D` 样条与骨骼深度化** | 1. **`AnimationTree`**：状态机交叉淡入淡出、`BlendSpace1D/2D`、骨骼掩码过滤与 `Add2` 混合节点。<br>2. **骨骼增强 & GPU 蒙皮**：接入 `Polygon2D` GPU 蒙皮渲染、关节角度限制、`LookAt`、`CCDIK` 与 `Jiggle` 物理飘动。<br>3. **`Path2D` / `Curve2D` / `PathFollow2D`** 与 **`VisibleOnScreenNotifier2D` / `Enabler2D` / `RemoteTransform2D`**。 | - 新增 **动画混合与样条轨道 Demo**：演示 `BlendSpace2D` 8 向平滑过渡、NPC 挥砍上身掩码融合、飘逸披风 `Jiggle` IK 与沿贝塞尔巡逻轨道运镜。 |
| **W2D-14**<br>*(P1 导航与真 DSP 音频)* | **多区带洞 NavMesh、标准 ORCA 避障与实时音频 DSP 效果链** | 1. **完整多边形导航生态**：支持带洞边界裁切（`clipper`/约束三角化）、多区域邻边自动焊接、`NavigationLink2D`（桥/传送门/梯子链路）、`NavigationObstacle2D` 动态雕刻与规范化 ORCA 半平面人群解算。<br>2. **实时流式音频 DSP**：真实时 `Reverb` / `Biquad LowPass` / `EQ` / `Limiter`、可循环 `AudioStreamPlayer2DHandle` 逐帧位置追踪、`AudioBus` 层级路由与最大并发控制。 | - 更新 `skeleton_navmesh_richtext_2d` 升级为带多根柱子/多区域桥接与 20+ NPC 流畅交叉避让的广场测试。<br>- 《风栖桃源》入洞真混响与溪水走近连续立体声追随。 |
| **W2D-15**<br>*(P1 Studio 3.0 & 单包闭环)* | **工作台交互视口 (`age-2d-studio` 3.0)、`TileSet` 物理/导航烘焙与 `.pck` 运行时 VFS** | 1. **运行时 `.pck` VFS 闭环**：`AssetSource` (`DirSource` + `PckVfsSource`)，打通 `age-2d-window --pck game.pck` 单文件执行。<br>2. **TileSet 生态升级**：Tile 物理多边形层、导航多边形自动烘焙、光遮挡层自动烘焙与 `ScenesCollectionSource` 场景瓦片笔刷。<br>3. **`age-2d-studio` 3.0 交互化**：Iced 内嵌实时交互 2D 画布（鼠标拖拽 Gizmo、多边形顶点拖拽、时间轴轨与属性 Inspector 双向写盘），并与 `WindRestHaven` 打包单 `.pck` 发布包通过总验收。 | - 商业级闭环门禁：用 `age-2d-studio` 修改场景并导出单包 `windrest_haven.pck`，脱离原始散落工程目录通过 `age-2d-window --pck` 启动并完整通关核心循环。 |

---

## 6. 优先行动建议

如果按 **投入产出比与实际游戏可玩性提升** 排序，推荐最先启动的两个波次：
1. **W2D-11（统一 `CharacterBody2D` + 真 GPU `RichText` 中文渲染）**：直接消除当前横版物理/刚体双轨割裂和对话框仅为色块演示的两大痛点，让《风栖桃源》和横版 Demo 都立刻获得商业级交互手感与真中英文排版画面。
2. **W2D-12（`CanvasGroup` / `BackBufferCopy` / GPU SDF / `MultiMesh2D`）**：一次性补齐 2D 渲染合成的现代管线缺口，达到与 Godot 4 Forward+ 2D 渲染器正面看齐的效果表现与大地图性能上限。

---

## 7. Phase 3 交付总览（`W2D-11 .. W2D-15` 全部完成）

Phase 3 全部 **5 个波次** 已按“引擎切片 + 轨道 A 门禁 Demo + 轨道 B《风栖桃源》演进”全部完成、复审归档并合并至 `master`：

| 波次 | 引擎计划 (`auto-ui`) | 示例与旗舰计划 (`age-examples`) | 核心交付与实测门禁 | 状态 |
| :--- | :--- | :--- | :--- | :--- |
| **W2D-11** | `PLAN-234` | `PLAN-090` / `PLAN-091` | 统一 `CharacterBody2D` (`rapier2d` `move_and_slide` + `Area2D` 物理/音频空间场 + `GrooveJoint2D`) 与真 GPU CJK/BBCode 富文本图集渲染（`TextRenderer` + `RichTextLabelState` + `tr_n`）；《风栖桃源》双语折行对话框上线 | `COMPLETED` |
| **W2D-12** | `PLAN-236` | `PLAN-095` / `PLAN-096` | `CanvasLayer` / `CanvasGroup` / `BackBufferCopy` 合成图、`DirectionalLight2D` + 聚光衰减纹理、`Jump-Flood GPU 2D SDF`、`MultiMeshInstance2D`、GPU 粒子纹理切帧/拖尾/子发射器；《风栖桃源》溪流局部折射与屋檐遮挡半透上线 | `COMPLETED` |
| **W2D-13** | `PLAN-237` | `PLAN-097` / `PLAN-098` | `AnimationTree` (`StateMachine` / `BlendSpace1D` / `BlendSpace2D` / `BoneMask` / `Add2`)、`Curve2D` 弧长 LUT + `PathFollow2D`、`JiggleChain2d` / `CCDIK` / `LookAt` / `SkinnedMesh2D` GPU 蒙皮、`VisibleOnScreenNotifier2D` / `Enabler2D` / `RemoteTransform2D` | `COMPLETED` |
| **W2D-14** | `PLAN-238` | `PLAN-099` / `PLAN-100` | 带洞多边形 NavMesh（Eberly 桥接裁切）、`NavigationLink2D` / `NavigationMap2d` 跨区寻路、`NavigationObstacle2D` + RVO2/ORCA 线性规划密集避障、`BiquadFilter` / `FreeverbReverb` / `PeakLimiter` / `AudioBusGraph` 实时音频 DSP 与连续 `SpatialStreamHandle` | `COMPLETED` |
| **W2D-15** | `PLAN-239` | `PLAN-101` | `AssetSource` VFS（`DirAssetSource` + `PckAssetSource` `AGEPCK01`）、`age-2d-window --pck` 零散落文件单包直启、`TileSetV2` 多边形物理/导航/遮挡自动烘焙、`TileAlternative`、`ScenesCollectionSource`、以及 `age-2d-studio` 3.0 交互视口拾取/拖拽/`.scene2d.json` 保存与打包闭环 | `COMPLETED` |

### 最终基线数据（`2026-12-14`）
- `autographics-prototype` (`agp --lib`): **163 / 163 passed**（0 warnings）
- `autographics-auto-driver` (`window2d` / `studio2d`): **14 / 14** & **12 / 12 passed**（修改模块 0 warnings），`age-2d-window.exe` & `age-2d-studio.exe` `--release` 同步就位
- `windrest-haven-runner`（`age-examples` 旗舰游戏）: **73 / 73 passed**（0 warnings `--release` 构建），`verify_w2d_15.py` 全量门禁通过（含 Studio 3.0 导出 + 空目录纯 `.pck` 独立启动渲染验收）
