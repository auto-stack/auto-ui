# AGE 2D 第五阶段（Phase 5 · P1）：统一 2D 合批管线 / 自适应缩放 / 分块流式 / 分层 BGM（W2D-21）及 Studio 4.0 四区停靠 IDE（W2D-22）

> **2026-12-16 · target-state r1（承接 Phase 5 P0 `PLAN-244..245` / `PLAN-106..107` 全部交付；定向对标 `D:\github\godot\servers\rendering\renderer_canvas_cull.cpp`、`scene\main\window.cpp` 与 `editor\scene\2d\*`）**

---

## 1. Phase 5 P1 背景与目标

Phase 5 P0（`W2D-19` / `W2D-20`）已打通自适应游戏 UI 引擎与 AutoLang Scripting 2.0 零 Rust 闭环。面向商业级中大型 2D 游戏量产，Phase 5 P1 重点解决两大生产与性能短板：

1. **运行时合批、多分辨率缩放、大地图流式与交互音乐（`W2D-21`：`PLAN-246` / `PLAN-108`）**：
   - 将分散的 Sprite / Prop / 实体绘制统一纳入可排序、可裁剪、可按 `(layer, atlas_id, material_id, blend_mode)` 自动合批的 `CanvasBatcher2d`，建立 **10,000 Sprite 压测基线（Draw Call 节省率 ≥ 99%）**；
   - 提供 Godot 4 对齐的 `StretchMode2d`（`Disabled` / `Viewport` / `CanvasItems`）+ `StretchAspect2d`（`Ignore` / `Keep` / `KeepWidth` / `KeepHeight` / `Expand`）与 `Camera2d::snapped_subpixel_origin()`，彻底消除宽屏/小屏拉伸变形及像素抖动；
   - 提供按曼哈顿/切比雪夫半径按帧预算加载与卸载的 `ChunkStreamer2d` 支撑 `120×120` 乃至更大世界；
   - 在 `agp::audio` 增加多轨同步交叉淡变的交互式分层 BGM 混音器 `LayeredBgmMixer`（`explore` / `dusk` / `combat`）。
2. **`age-2d-studio` 4.0 四区停靠 IDE 与视口专项编辑器（`W2D-22`：`PLAN-247` / `PLAN-109`）**：
   - 将工具条 + 单画布重构为 **左（SceneTree + TileSet 选块/AutoTile 刷涂） / 中（主视口 + Polygon2D 顶点 / Path2D 控制柄 / LightOccluder 多边形可视化编辑） / 右（实时属性 Inspector + `@export` 表单） / 下（AnimationPlayer 关键帧时间轴 + Live Debugger 火焰图与开关层）**；
   - 保持无头脚本验证与真实桌面渲染窗口同源一致。

---

## 2. 定向架构设计

### 2.1 Wave `W2D-21`：统一 2D 合批、拉伸缩放、分块流式与分层 BGM

1. **`agp::render2d::canvas_batch`**：
   - `CanvasItem2d`、`CanvasBatchKey`（`layer` / `atlas_id` / `material_id` / `blend_mode`）、`CanvasBatch2d`、`CanvasBatchStats`（`submitted_items` / `culled_items` / `draw_calls` / `batch_savings_ratio`）与 `CanvasBatcher2d::flush_sorted(view_rect)`。
2. **`agp::render2d::camera2d`**：
   - 新增 `StretchMode2d`、`StretchAspect2d`、`StretchViewportResult`、`compute_stretch_viewport(base, window, mode, aspect)` 与 `Camera2d::snapped_subpixel_origin()`。
3. **`agp::render2d::chunk_stream`**：
   - 新增 `ChunkStreamConfig`、`ChunkStreamDelta`、`ChunkStreamer2d`（每帧按距离优先、受 `max_loads_per_frame` 限流加载，超越 `evict_radius_chunks` 自动卸载）。
4. **`agp::audio::layered_bgm`**：
   - 新增 `BgmLayerSpec`、`LayeredBgmState`、`LayeredBgmMixer`，挂载到 `AudioEngine::layered_bgm`，支持平滑 `transition_to(targets, fade_sec)` 与 `step(dt)`。
5. **`Window2dSession` 集成与门禁（`PLAN-246` / `PLAN-108`）**：
   - 支持 `stretch_mode` / `stretch_aspect` / `base_viewport` / `chunk_stream` / `layered_bgm` 配置、`SetStretchMode` / `SetBgmLayers` / `StepBgm` / `RunBatchBenchmark` 动作与全指标上报，并由隔离 `.pck` 门禁 `verify_w2d_21.py` 实机验收（`1280x720`、`1600x720 Keep Pillarbox`、`800x480 Expand`）。

### 2.2 Wave `W2D-22`：`age-2d-studio` 4.0 四区停靠 IDE（规划详情于 `W2D-21` 合并后细化）

- 四区布局状态模型与 IcedSurface 渲染、视口多边形/路径/遮挡器点编辑工具、`AnimationPlayer` 关键帧时间轴、`@export` 检查器读写及运行期 Live Debugger。
