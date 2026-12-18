# AGE 2D 第二阶段（Phase 2）Godot 4 2D 对标路线图与 Wave 2D-5 架构设计

> **2026-12-13 · target-state r1（冻结决策 `D-2D-05 .. D-2D-08`；承接第一阶段 `W2D-1A..W2D-4` + `windrest-haven` 64×64 Blob47 重制版 `PLAN-067`）**。  
> 第一阶段已完成 `TileMapV2` / `TileSetV2` / `Blob47 AutoTile` / 等距与正交投影 / `AutoBump` / 2.5D 高度轴 / `rapier2d` / 基础光影粒子 / `Camera2D` / `AStarGrid2D` / 背包制作日程存档 / `age-2d-studio` v1。本设计在此基线上进一步对齐 **Godot 4 2D 商业级完整能力**，将复杂图形与物理子系统拆分为 **6 个独立演进波次（Wave 2D-5 ～ Wave 2D-10）**，避免将高复杂度图形管线与场景交互底座混在同一个批次。

---

## 1. 对标 Godot 4 2D 的 8 大能力缺口

| 维度 | 第一阶段基线 | Godot 4 2D 标杆能力 | 归属波次 |
| :--- | :--- | :--- | :--- |
| **1. 场景树与信号解耦** | 扁平 `Props/Entities` 数组；游戏逻辑手写 Rust runner 胶水 | `Node2D` 层次节点树（局部/世界坐标变换传播、`z_index`、`y_sort_enabled`、`Groups`、`queue_free`）+ **Prefab 嵌套实例化** + **`SignalBus2D` 信号槽** | **W2D-5A** |
| **2. 通用补间与轨道动画** | 仅有 `SpriteAnimGraph` 帧动画 | **`Tween2D`**（9×4 缓动曲线、并行/串行/延时/循环/回调）+ **`AnimationPlayer2D`**（任意属性关键帧轨道 + `MethodTrack` 信号回调） | **W2D-5A** |
| **3. 动作映射、手柄与热重载** | 硬编码键盘分支，无原生手柄与热重载 | **`InputMap`**（键鼠/滚轮/手柄按键/轴向映射 + Deadzone + **120ms 输入缓冲** + 运行时改键持久化）+ **Windows XInput** + **`HotReloadWatcher`** | **W2D-5B** |
| **4. 商业级 2D 实时光影** | 简化软光斑 + `CanvasModulate` | `LightOccluder2D` 实时 2D 硬/软阴影、2D Normal/Specular Map 像素立体光照、多光源混合与昼夜曲线 | **W2D-6** |
| **5. WGSL 2D 自定义材质与特效** | 固定 `SpriteFxPipeline` 枚举效果 | **`CanvasMaterial2D`**（WGSL 片段模板注入）、2D PostFX（Bloom/暗角/水面倒影）、`Parallax2D`、`Line2D`/`Polygon2D`/`NinePatchRect`、`SubViewport`、`GPUParticles2D` + `Trail2D` | **W2D-7** |
| **6. 跨品类物理与空间音频** | 偏俯视角 2.5D 碰撞；基础 `kira` 播放 | 单向平台、斜坡吸附、移动平台、`32-bit` 碰撞层掩码、2D 关节、CCD、`RayCast2D`/`ShapeCast2D` + `AudioStreamPlayer2D` + Audio Bus + **横版平台动作 Demo** | **W2D-8** |
| **7. 骨骼动画、NavMesh 与富文本** | `AStarGrid2D` 规则网格 + 静态文字 | `Skeleton2D` + 2D IK、`NavigationRegion2D` 多边形 NavMesh + RVO2 群体避障、`RichTextLabel` 打字机 + i18n | **W2D-9** |
| **8. `age-2d-studio` 2.0 & 导出** | 分页 Tile/Sprite 面板 | 可视化 2D 场景视口 Gizmo、节点树/Inspector/信号/AnimationPlayer 编辑器、Live Debug Overlay & Profiler、PCK 打包与桌面/Web 导出 | **W2D-10** |

---

## 2. 已冻结 Phase 2 架构决策（`D-2D-05` ～ `D-2D-08`）

| 决策号 | 选定方案 | 核心理由与工程约束 |
| :--- | :--- | :--- |
| **`D-2D-05`** | **自定义 2D Shader 走原生 WGSL 片段模板注入（非 OpenGL GLSL）** | 引擎基于 `wgpu 27`（DX12/Vulkan/Metal/WebGPU）；`CanvasMaterial2D` 在 W2D-7 自动注入顶点管线与 `TEXTURE / UV / COLOR / TIME / SCREEN_TEXTURE` 绑定，开发者只需编写核心片段逻辑与 `uniform` 参数 |
| **`D-2D-06`** | **代际安全 `SceneTree2D` + 确定性 `SignalBus2D`** | 所有节点通过 `NodeId { index, generation }` 寻址，杜绝销毁后悬空引用；树步进按声明序、`Area2D` 重叠检测按确定性排序、`SignalBus2D` 按队列顺序派发，保障无头确定性门禁可重复 |
| **`D-2D-07`** | **抽象 `GamepadBackend` Trait + Windows 原生 XInput 动态加载（无额外重依赖）** | 推荐方案：零新增外部 crate，Windows 侧通过 `LoadLibraryA("xinput1_4.dll" / "xinput9_1_0.dll") + GetProcAddress("XInputGetState")` 轻量直连主流手柄，非 Windows 回退 `NullGamepadBackend`，测试与 CI 使用 `MockGamepadBackend` 确定性注入 |
| **`D-2D-08`** | **双品类双载体持续验证** | 继续以《风栖桃源》（`games/windrest-haven/`）作为俯视角农场 RPG 旗舰，并在 `W2D-8` 引入横版平台动作 Demo，确保物理/相机/动画/输入能力不局限于单一俯视角 |

---

## 3. Phase 2 总体波次地图（Wave 2D-5 ～ Wave 2D-10）

| 波次 | 主题 | 核心引擎增量 | 验证载体 |
| :--- | :--- | :--- | :--- |
| **W2D-5** | **场景树、信号、Tween/AnimationPlayer 与 InputMap/热重载** | `W2D-5A`: `agp::scene2d`（`SceneTree2D`、`Prefab2D`、`SignalBus2D`、`Tween2D`、`AnimationPlayer2D`）+ `age.game2d/2`<br>`W2D-5B`: `agp::input2d`（`InputMap`、120ms Buffer、Windows XInput、`MockGamepadBackend`）+ `HotReloadWatcher` | `examples/2d/scene_tween_anim` + `games/windrest-haven` 接入 `InputMap` / `Tween2D` / `AnimationPlayer2D` / `F6` 热重载 |
| **W2D-6** | **商业级 2D 实时光影与阴影** | `LightOccluder2D` 多边形阴影投影、2D 法线/高光贴图、硬/软阴影滤镜、多光源融合 | 专项阴影光影示例 + 《风栖桃源》灯笼/火把真实遮挡阴影 |
| **W2D-7** | **2D WGSL Shader 材质、后处理与特效图元** | `CanvasMaterial2D`、PostFX（Bloom/暗角/水面倒影）、`Parallax2D`、`Line2D`/`Polygon2D`/`NinePatchRect`、`SubViewport`、`GPUParticles2D` + `Trail2D` | Shader/Parallax/Particle 示例 + 《风栖桃源》水面倒影与四季 GPU 粒子 |
| **W2D-8** | **跨品类 2D 物理与空间音频** | 单向平台、斜坡吸附、`AnimatableBody2D`、32-bit 碰撞掩码、2D 关节、CCD、`RayCast2D`/`ShapeCast2D` + `AudioStreamPlayer2D` + Audio Bus | 新增 **横版平台动作 Demo** + 《风栖桃源》洞穴空间音效/混响 |
| **W2D-9** | **骨骼动画、多边形 NavMesh 与富文本 UI** | `Skeleton2D` + 2D IK、`NavigationRegion2D` + RVO2 动态避障、`RichTextLabel` + i18n | 骨骼/NavMesh 示例 + 《风栖桃源》立绘对话与群体避障 |
| **W2D-10** | **`age-2d-studio` 2.0 与打包导出** | 所见即所得 2D 视口 Gizmo、节点树/Inspector/信号/时间轴可视化编辑、Debug Overlay/Profiler、PCK 打包导出 | 完整工程编辑导出闭环 |

---

## 4. Wave 2D-5 详细技术规格

### 4.1 `W2D-5A`：`agp::scene2d` 与 `age.game2d/2`

1. **`agp::scene2d::tree`**
   - **`NodeId`**：`{ index: u32, generation: u32 }`，配合 `Slot` 回收表防止悬空访问。
   - **`Transform2D`**：`position: [f32; 2]`、`rotation: f32`（弧度）、`scale: [f32; 2]`；父子节点每帧在拓扑序中按 `world = Transform2D::combine(parent.world, local)` 级联传播，`world_visible = visible && parent.world_visible`。
   - **`NodeKind2D`**：
     - `Node2D`（通用容器节点）
     - `Sprite2D { atlas, rect, size, pivot, flip_h, flip_v }`
     - `Timer2D { wait_time, elapsed, one_shot, autostart, running }`（到时发射 `"timeout"`）
     - `Area2D { half_extents, monitoring, monitorable, overlapping: BTreeSet<NodeId> }`（AABB 重叠进入/退出发射 `"area_entered"` / `"area_exited"`）
     - `PointLight2D { color, intensity, radius }`
     - `Camera2D { zoom, active }`
     - `Marker2D`
   - **Prefab & Scene Schema**：`SceneDoc2D`（`age.scene2d/1`）与 `Prefab2D`（`age.prefab2d/1`），支持 `NodeOverride` 属性覆写、组标签 `groups` 及声明式 `connections` 信号连线；`queue_free()` 递归标记整棵子树并在每帧 `step()` 末统一摘除及自动清理 `SignalBus2D` 连接。

2. **`agp::scene2d::signals`**
   - `SignalPayload`：`Empty | Int(i64) | Float(f32) | Bool(bool) | Str(String) | Node(NodeId) | Vec2([f32; 2])`。
   - `SignalBus2D`：支持 `connect(..., one_shot)`、`disconnect`、`disconnect_node`、`emit`、`drain_dispatched`，同时保留可审查事件历史，确保 `Window2dSession` 无头断言与宿主逻辑解耦。

3. **`agp::scene2d::tween`**
   - 9 种 `TransitionType`（`Linear / Sine / Quad / Cubic / Quart / Back / Bounce / Elastic / Expo`）× 4 种 `EaseType`（`In / Out / InOut / OutIn`）。
   - 支持 **`parallel()` 并行组、`chain` 串行推进、`tween_interval(secs)`、`tween_callback(target, signal, payload)`、`set_loops(n)`**；驱动 `Position / PositionX / PositionY / Scale / ScaleX / ScaleY / Rotation / Alpha / Modulate / Elevation / Custom(String)`，结束时自动向 `SignalBus2D` 发射 `"tween_finished"`。

4. **`agp::scene2d::anim_player`**
   - 支持同一剪辑内多条属性轨道同步插值：`InterpolationMode::{Nearest, Linear, Cubic}`，`TrackValue::{Float, Vec2, Color, SpriteRect, Bool, Method { signal, payload }}`。
   - 支持 `play(name)`、`play_backwards(name)`、`queue(name)`、`seek(t, update_now)`、`stop()`；每帧严格单次触发越过时间点的 `Method` 回调，播放完毕自动发射 `"animation_finished"`。

5. **`age-2d-window`（`age.game2d/2`）**
   - 兼容 `age.game2d/1`，支持 `scene2d` 与 `track_anims` 加载、`SceneTree2D` 中的可见 `Sprite2D` 按 `Transform2D + z_index + y_sort_enabled + elevation + modulate` 送入 `SpriteFxPipeline` 渲染；`actions.json` 新增 `instantiate_prefab`、`tween_node`、`play_track_anim`、`emit_signal`。

### 4.2 `W2D-5B`：`agp::input2d`、`HotReloadWatcher` 与《风栖桃源》接入

1. **`agp::input2d`**
   - **`GamepadBackend`**：抽象轮询接口，Windows 默认使用动态加载的 `XInputGamepadBackend`（`xinput1_4.dll` -> `xinput9_1_0.dll`，按死区归一化摇杆与扳机），非 Windows 为 `NullGamepadBackend`，自动化测试使用 `MockGamepadBackend`。
   - **`InputMapDoc`（`age.inputmap/1`）**：支持 `Key`、`MouseButton`、`MouseWheel`、`GamepadButton`、`GamepadAxis { axis, direction, deadzone }` 绑定、运行时改键与 JSON 保存/加载。
   - **`InputState2D`**：提供 `is_action_pressed`、`is_action_just_pressed`、`is_action_just_released`、`get_axis`、`get_vector` 以及可配置的 **Input Buffer（默认 120ms）**（`is_buffered` / `consume_buffered`）。

2. **`agp::core::hot_reload::HotReloadWatcher`**
   - 纯标准库实现，按允许后缀扫描监听目录并记录 `(size, mtime, sha256)` 指纹；即使在粗粒度时间戳文件系统下也能准确捕获 `.at` / `.json` / `.png` 内容修改并返回 `ReloadDelta`。

3. **旗舰载体《风栖桃源》升级**
   - 引入 [input_map.json](file:///d:/autostack/age-examples/games/windrest-haven/assets/input_map.json) 统一键盘/鼠标/手柄操作与 120ms 跳跃/交互缓冲。
   - 作物种植/浇水/收获及背包开关接入 `Tween2D` Q 弹动画；切图与入睡过夜接入 `AnimationPlayer2D` 幕布淡入淡出轨与 `SignalBus2D` 事件。
   - 按 `F6` 触发 `HotReloadWatcher` 热重载 `src/*.at` 与 `input_map.json`，无缝保留角色位置、所在场景、金币与背包物品。

---

## 5. Phase 2 完成交付台账（W2D-5 ～ W2D-10 · 全部完成）

| 波次 | 状态 | 核心交付 | `auto-ui` Plan | `age-examples` Plan / 门禁 |
| :--- | :--- | :--- | :--- | :--- |
| **W2D-5** | 已完成 | `agp::scene2d`（`SceneTree2D`/`Prefab2D`/`SignalBus2D`/`Tween2D`/`AnimationPlayer2D`）+ `agp::input2d`（`InputMapDoc`/120ms Buffer/XInput）+ `HotReloadWatcher` | `PLAN-221`, `PLAN-224` | `PLAN-076`, `PLAN-077` |
| **W2D-6** | 已完成 | `LightOccluder2D` 多边形阴影投射、`lit_sprite2d` Normal/Specular 立面光照、`DayNightCurve2D` 与《风栖桃源》洞穴光影遮挡 | `PLAN-226` | `PLAN-078`, `PLAN-079` |
| **W2D-7** | 已完成 | `CanvasMaterial2D`（WGSL 注入）、`PostFx2dPass`（Bloom/Vignette/水面倒影）、`Parallax2D`、`Line2D`/`Polygon2D`/`NinePatchRect`、`GpuParticles2dSystem` + `Trail2D` | `PLAN-228` | `PLAN-082`, `PLAN-083` (`verify_w2d_7b.py`) |
| **W2D-8** | 已完成 | `physics2d::platformer`（单向平台/斜坡/移动平台/土狼跳）、32-bit 掩码/关节/CCD/`shapecast_circle`、`audio::spatial2d` + AudioBus 环境混响 + 横版平台 Demo | `PLAN-231` | `PLAN-084`, `PLAN-085` (`verify_w2d_8a.py`, `verify_w2d_8b.py`) |
| **W2D-9** | 已完成 | `render2d::skeleton2d`（FK / 2-Bone IK / FABRIK / 蒙皮）、`gameplay2d::navmesh2d`（耳切多边形 NavMesh + A* + Funnel + RVO 避障）、`richtext_i18n`（BBCode 打字机 + `I18nTable`） | `PLAN-232` | `PLAN-086`, `PLAN-087` (`verify_w2d_9a.py`, `verify_w2d_9b.py`) |
| **W2D-10** | 已完成 | `age-2d-studio` 2.0：`SceneEditor2d`（节点树/Gizmo/Undo-Redo/Inspector/信号/关键帧）、`DebugOverlay2d`、`FrameProfiler2d`、`PckPackager` (`AGEPCK01` + SHA-256 清单) | `PLAN-233` | `PLAN-088` (`verify_w2d_10.py` 全量总门禁) |

---

## 6. 下一阶段演进（Phase 3：`W2D-11` ～ `W2D-15` Godot 4 源码级深度对齐与优化）

> **详细源码级审计与架构规范已单独立档至 [age-2d-phase3-godot-deep-parity-design.md](./age-2d-phase3-godot-deep-parity-design.md)**（对标 `D:\github\godot` 源码树完成 9 大缺失板块与 11 个已有子系统细节短板的逐项审计，并建议冻结 `D-2D-09 .. D-2D-13` 五项架构决策）。

| 波次 | 优先度 | 主题 | 核心增量与细节补齐 |
| :--- | :--- | :--- | :--- |
| **W2D-11** | P0 | **统一 2D 物理 (`CharacterBody2D` + `Area2D` 场) & 真 `RichText` GPU 字体管线** | 收口 `PlatformerBody2d` 回 `rapier2d`（恒速斜坡、离开平台动量、多轮 `move_and_slide`、`Area2D` 重力/阻尼/音频总线覆盖、`GrooveJoint2D`、固定步插值）；升级 `TextRenderer` 为动态 CJK LRU 图集 + 描边/阴影/折行/`[img]`/`[url]` |
| **W2D-12** | P0 | **2D 合成图、GPU 2D SDF 与粒子深度增强** | `CanvasLayer`、`CanvasGroup`（整体透明合成）、`BackBufferCopy` (`SCREEN_TEXTURE` 折射)、`DirectionalLight2D`、纹理聚光、`LightBlendMode::Mix`、Compute Jump-Flood 2D SDF（软阴影/粒子碰撞/着色器边缘）、GPU 粒子 Flipbook/拖尾/SubEmitter 与 `MultiMeshInstance2D` |
| **W2D-13** | P1 | **`AnimationTree` 混合图、`Path2D` 样条与骨骼扩展** | `AnimationNodeStateMachine` / `BlendSpace1D` / `BlendSpace2D` / 骨骼掩码融合；`Path2D` / `Curve2D` / `PathFollow2D`；`Skeleton2D` GPU `Polygon2D` 蒙皮 + 关节角约束 + `CCDIK` / `LookAt` / `Jiggle`；`VisibleOnScreenNotifier2D` / `Enabler2D` / `RemoteTransform2D` |
| **W2D-14** | P1 | **多区带洞 NavMesh、标准 ORCA 与实时音频 DSP 链** | 带洞多边形裁切与多区域焊接、`NavigationLink2D`、`NavigationObstacle2D`、标准 ORCA 半平面避障；真流式音频 DSP（`Reverb` / `Biquad LPF` / `EQ` / `Limiter`）、连续空间音轨逐帧追踪与总线路由 |
| **W2D-15** | P1 | **Studio 3.0 实时交互视口、`TileSet` 物理/导航烘焙 & `.pck` 运行时 VFS** | `AssetSource` / `PckVfs` 统一虚拟文件系统（打通 `age-2d-window --pck` 单包直启）；`TileSetV2` 多边形物理/导航/遮挡自动烘焙与 `ScenesCollection` 笔刷；`age-2d-studio` Iced 内嵌实时拖拽视口与曲线编辑器 |

---

## 7. Phase 3 – Phase 9 完成交付台账（全部完成）

| 阶段 / 波次 | 状态 | 核心交付 | `auto-ui` Plan | `age-examples` Plan / 门禁 |
| :--- | :--- | :--- | :--- | :--- |
| **Phase 3 (`W2D-11..15`)** | 已完成 | `CharacterBody2D`/`Area2D`/真 `RichText` GPU 字体、`CanvasGroup`/`BackBufferCopy`/GPU 2D SDF/`MultiMesh`、`AnimationTree`/`Path2D`/`Skeleton2D` IK & 蒙皮、带洞 NavMesh/ORCA/DSP 音频链、`.pck` VFS & Studio 3.0 | `PLAN-236..240` | `PLAN-091..098` (`verify_w2d_11a..15.py`) |
| **Phase 4–5 (`W2D-16..22`)** | 已完成 | AutoLang 脚本 2.0 双向宿主机协议、`UiTree2d` 自适应布局与焦点导航、`CanvasBatcher2d`/`ChunkStreamer2d`/`LayeredBgmMixer`、`Studio 4.0` 四窗格工作台 | `PLAN-241..247` | `PLAN-099..107` (`verify_w2d_16..22.py`) |
| **Phase 6–7 (`W2D-23..25`)** | 已完成 | 畜牧/工坊/烹饪/集市/钓鱼/矿洞系统；《风栖桃源》全量零 Rust 纯 `.at` 迁移与 `age-2d-window --pck` 通用运行时验证 | `PLAN-248, 253, 254` | `PLAN-108..114` (`verify_w2d_23/25`, `verify_p7a..c.py`) |
| **Phase 8** | 已完成 | Scripting 3.0（通用 KV/Scene 节点/射线/沙盒容错）、UI 2.0（Slider/CheckBox/LineEdit/Tab/Scroll/拖拽/Tooltip/Minimap/全局 Y-Sort）、`AGE Studio 5.0` Web+PCK 导出 | `PLAN-255` | `PLAN-115..117` (`verify_p8a..c.py`) |
| **Phase 9** | 已完成 | Scripting 3.5（`node_vel`/`timer_start`/`area_spawn`/动态光/粒子/寻路/音频总线/`SignalBus2D->on_signal` 守卫）、横版 `CharacterBody2d` 对接、实时 EN/ZH `{tr.*}`、`AGE Studio 5.5`（脚本诊断/图层显隐/Prefab/热重载）与《云端尖塔》纯 `.at` 横版 Demo | `PLAN-256` | `PLAN-118..120` (`verify_p9a..c.py`) |

---

## 8. 下一阶段商业级 2D 与 RPG 生产力演进（Phase 10 ～ Phase 13）

对标 Godot 4 `scene/2d/`、HD-2D 渲染标准及完整商业 RPG 研发闭环，规划以下四个阶段：

| 阶段 | 状态 | 主题 | 核心架构增量与编辑器工具链 |
| :--- | :--- | :--- | :--- |
| **Phase 10** | 已完成 | **次世代 2D 氛围质感、水体 2.0、交互植被与动态音频 (`Studio 6.0`)** | 详见 [age-2d-phase10-atmosphere-water-foliage-audio-studio6-design.md](./age-2d-phase10-atmosphere-water-foliage-audio-studio6-design.md)：灯光树影斑驳/体积光束/闪烁/Z 范围过滤；水体岸边泡沫/焦散/深度渐染/实时互动涟漪；大气高度雾与 LUT 校色预设；`MultiMesh2d` 角色踩草压弯 + 视锥裁剪 + Studio 植被散布笔刷；`Parallax2D` `autoscroll`/`limit`/`foreground`/`fog_mix`；2.5D 遮挡半透明与斜投影；`SfxRandomizerPool`/材质脚步声/BGM 侧链闪避与节拍过渡；《风栖桃源》与《Whispering Lake & Meadow》纯 `.at` 验证（`PLAN-257`, `PLAN-121..123`） |
| **Phase 11** | 已完成 | **高阶动作战斗、打击感与骨骼/判定框工作台 (`Studio 6.5`)** | 详见 [age-2d-phase11-action-combat-hitstop-ai-studio65-design.md](./age-2d-phase11-action-combat-hitstop-ai-studio65-design.md)：动画帧级 `Hitbox`/`Hurtbox`/`Guardbox`/i-frame/Cancel Window；顿帧（Hitstop）与全局 `TimeScale` 子弹时间；武器刀光 Ribbon、冲刺残影（Afterimage）、弹反（Parry）与连招输入缓冲（Combo Graph）；通用属性/词条/暴击护甲状态伤害管线；敌人行为状态机（Idle/Chase/Windup/Attack/Recover/Staggered）与预警提示（Telegraph）；Studio 6.5 判定框与骨骼/Socket 可视化编辑（`PLAN-258`, `PLAN-124..126`） |
| **Phase 12** | 已完成 | **RPG 内容生产中台 & AI 辅助编辑工作台 (`Studio 7.0`)** | 详见 [age-2d-phase12-rpg-content-ai-studio7-design.md](./age-2d-phase12-rpg-content-ai-studio7-design.md)：可视化剧本对话图（条件/事件/镜头/立绘表情/配音/静态检查/AI 人设扩写与中英双语润色）；DAG 多阶段任务流（子目标/旗标分支/环检测/小地图与世界航点追踪）；声明式技能时间轴资产；装备槽位/随机词条/套装/保底掉落表（联动 `PaperDollRig` 换装）；PBR-2D 分层法线/高度/粗糙/自发光素材辅助生成与 Studio 7.0 工作台（`PLAN-259`, `PLAN-127..129`） |
| **Phase 13** | 已完成 | **数值平衡与商业级全流程仿真工作台 (`Studio 7.5`)** | 详见 [age-2d-phase13-balance-sim-studio75-design.md](./age-2d-phase13-balance-sim-studio75-design.md)：成长/经济曲线编辑器；无依赖 RFC-4180 CSV/TSV <-> JSON 双向同步与强类型 Schema 校验；确定性 SplitMix64 千局无头蒙特卡洛战斗仿真（胜率/P50/P95 TTK/DPS/暴击比/异常告警）；30 天日级经济流入消耗通胀/通缩告警仿真；`window2d` 平衡图表叠加与 Studio 7.5 工作台及全流程商业闭环回归验收（`PLAN-260`, `PLAN-130..132`） |
| **Phase 14** | 已完成 | **交互式编辑底座、通用节点图与时间轴 2.0 (`Studio 8.0`)** | 详见 [age-2d-phase14-studio8-interactive-workbench-design.md](./age-2d-phase14-studio8-interactive-workbench-design.md)：补齐 `text_input`/`slider`/`pick_list`/`checkbox`/`scrollable`/RGBA-Hex `ColorPicker`/Dock Splitter 与键盘指针事件全转发；通用四域 2D 节点连线画布（`Dialogue` / `QuestDag` / `AnimStateMachine` / `VisualShader` WGSL 代码生成）；多轨缓动时间轴 2.0（DopeSheet + 曲线叠加 + 节点实时驱动 + `.anim.json`）；P14-A/B/C 三波次示例与 P7–P14 全量 21 项回归验收（`PLAN-262`, `PLAN-133..135`） |
| **Phase 15** | 已完成 | **AutoLang 强类型 Native/FFI 句柄脚本 3.0 + LSP/DAP (`Studio 8.5`)** | 详见 [age-2d-phase15-typed-script3-ffi-lsp-dap-design.md](./age-2d-phase15-typed-script3-ffi-lsp-dap-design.md)：`auto-lang` 新增 `CAP_AGE2D_SCRIPT3` 与 44 个 `node2d.*`/`vec2.*`/`state.*`/`phys2d.*`/`coro.*`/`fx2d.*` 强类型 FFI（零破坏兼容 UI058 既有 17 算子与 32 信用额度，并豁免 host symbols 链接检查与开放单元级 `import_symbol_at`）；`window2d` 同步 `AgeGfxHost` 桥接与 Per-Instance 持久化状态/协程跨帧与存档槽序列化；标准 JSON-RPC `age-2d-studio --lsp` 与 AutoVM `PausedRun` 真实 `--dap`；`Studio 8.5` Script IDE 工作台、P15-A/B/C 零 Rust 验证与 P7–P15 全量 24 项门禁回归（`auto-lang/PLAN-1387..1388`, `auto-ui/PLAN-267`, `age-examples/PLAN-136..138`） |
| **Phase 16** | **已完成** | **编辑易用性与生产力飞跃 (`Studio 9.0`)** | 详见 [age-2d-phase16-studio9-productivity-design.md](./age-2d-phase16-studio9-productivity-design.md)：场景多选框选与围绕共享质心的 Transform Gizmo 2.0（网格/角度/缩放吸附与对齐分布）、多标签/多文档场景无缝切换（`DocumentTabManager`）、统一可视化 Undo/Redo 历史栈（`jump_to`）与 SHA-256 资产 `4×4` 马赛克缩略图缓存、内置 TileSet AutoTile 3×3 实时笔刷虚影预览、基于 `HotReloadWatcher` 的 `.at`/`.png`/`.json` 一键增量热重载与 P16-A/B/C 零 Rust 验证（27 项 P7–P16 全量门禁通过：`auto-ui/PLAN-268`, `age-examples/PLAN-139..141`） |
| **Phase 17** | **已完成** | **骨骼蒙皮与商业级动作管线增强 (`Studio 9.5`)** | 详见 [age-2d-phase17-skeletal-skinning-action-pipeline-design.md](./age-2d-phase17-skeletal-skinning-action-pipeline-design.md)：4-Bone 权重 `Mesh2D`/`Polygon2D` 蒙皮与胶囊自动绑骨、关节限位 `IkConstraintStack2d`（TwoBone/FABRIK/CCD/LookAt）、`ActionTimelineClip2d` 内嵌 Hitbox/Hurtbox/Guardbox 帧数据、碰撞安全 `RootMotionTrack2d` 位移驱动、残影/刀光/武器拖尾统一特效轨道与 `AGE Studio 9.5` 蒙皮动作工作台（30 项 P7–P17 全量门禁通过：`auto-ui/PLAN-269`, `age-examples/PLAN-142..144`） |
| **Phase 18** | 规划中 | **工程导出、性能分析器与真机管线 (`Profiler + Multi-Target`)** | 实时帧耗时/DrawCall/Batch/VRAM Profiler 面板与火焰图、`.pck` 资源分包与按需流式加载、WebGPU/Desktop 一键打包与自动化冒烟验证管线 |

---

## Godot 4 2D 四维度对标差距审计摘要（2026-12）

| 评估维度 | 当前 parity 估算 | 已有强项 | 关键短板与后续对应波次 |
| :--- | :---: | :--- | :--- |
| **1. 编辑器工具链 (Tooling)** | **~65%–70%** | Studio 8.0 四域节点图、时间轴 2.0、TileMap/Particle/Shader 编辑器、Monte Carlo 数值平衡台 | 缺乏标准脚本 LSP/DAP IDE 工作台（**Phase 15**）、Gizmo 多选变换/多文档撤销历史面板/资产缩略图（**Phase 16**）、内置实时帧 Profiler（**Phase 18**） |
| **2. 脚本能力 (Auto vs GDScript)** | **~40%–45%** | AutoVM 字节码编译执行、`HostScriptCmd` 字符串命令桥、`AGE_GFX_SERVICE_OPS` 基础图形口 | 节点脚本长期停留在无状态 `fn on_tick(ctx str) str` 胶水层，缺强类型节点/向量/物理/状态/协程 FFI 与断点单步调试（**Phase 15 优先补齐**） |
| **3. 画面表现能力 (Visuals)** | **~85%–90%** | 2D 动态光影与阴影投射、水面反射折射、MultiMesh 大规模植被风场、视差远近景、PostFX Bloom/Vignette、VisualShader WGSL 生成 | Mesh2D 骨骼变形与复杂光影调试视图（**Phase 17 / 18**） |
| **4. 动作与物理能力 (Action & Physics)** | **~85%** | Y-Sort、AutoBump 碰撞、Platformer/TopDown 物理、Kinematic 角色、HitStop/连招取消、基础动画状态机 | 骨骼权重蒙皮与 IK 约束、动画轨道内嵌 Hitbox/Hurtbox 帧数据编辑（**Phase 17**） |


