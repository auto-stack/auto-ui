# AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图

> **2026-12-12 · target-state r1（已冻结决策 `D-2D-01..04`；旗舰载体：`age-examples/games/windrest-haven/`；首批立项计划：`auto-ui/PLAN-196` + `age-examples/PLAN-054`）**。本设计承接 AGE M2 已签章交付的 2D 基础（`TileMap v1`、`Oblique2dRenderer`、`SpritePipeline`、`agp::audio`）与 AGE 3D Wave 1–3 验证成熟的 **“引擎能力波次切片 + 轨道 A 单能力示例 + 轨道 B 旗舰游戏以战养战”** 模式，确立 AGE 2D 从“有限切片展示”演进为“可开发完整《星露谷物语》级 2D 游戏并配套可视化编辑工作台”的四波技术路线。

---

## 1. 起点基线与痛点诊断

截至 2026-12-12，AGE 2D 已经通过 `games/farming`（M2 最小三端闭环）与 `games/windrest-haven`（原 `fengqi-haven`，3/4 斜俯视角国风村落展示）验证了基础 2D 能力，但对标 **Godot 2D 工具链** 与 **《星露谷物语》级完整 2D 游戏** 进行实盘代码核查，现有底座存在六大结构性瓶颈：

| 维度 | 当前代码实况 | 制约完整 2D 游戏的瓶颈 |
| :--- | :--- | :--- |
| **TileMap 规格与可变性** | `crates/autographics-prototype/src/render2d/tilemap.rs` 硬编码 `MAP_EDGE = 64`、`LAYERS = 2`、`MAX_ATLAS_EDGE = 256`、`16×16` 图集网格，且地图资产**只读静态 JSON** | 完整农场/小镇需要 `120×120 × 6~8` 层动态稀疏地图，且必须支持**运行时局部改图**（锄地、浇水、种植、放箱子/栅栏/洒水器）与跨图流式加载 |
| **TileSet 与布局投影** | 仅有 `(atlas: u8, tile: u8)` 与 1-bit `solid: bool`；仅支持固定正交方格 | 缺乏独立 `TileSet` 资产模型、**AutoTile 自动拼接**、动画瓦片、地形语义属性（可耕种/脚步材质/高差），以及**等距（Isometric）布局**支持 |
| **碰撞与 2D 物理** | 3D 已有 `rapier3d`，**2D 无统一物理服务**；`windrest-haven/runner/src/world.rs` 手写 940 行定制宿主与手动 `[f32; 4]` 碰撞框 | 缺少 **AutoBump 自动碰撞标定**、不规则多边形/触发器（`Area2D`）、射线与范围查询、相邻实心瓦片合并去缝 |
| **2.5D 高度轴与光影表现** | `oblique2d.rs` / `sprite.rs` 仅支持 `center/size/uv/color/flip`，无旋转、混合模式、2D 光照与高度轴 | 俯视角中地面纵深 `y` 与垂直高度耦合，**无法支持跳跃越障、高台阶梯、桥上/桥下分层与抛物线掉落物**；缺少昼夜 `CanvasModulate` + `PointLight2D` 与 2D 粒子 |
| **角色动画与 RPG/农场系统** | `SpriteAnimClip` 仅按时间取帧名；无状态机、无帧事件、无标准游戏系统库 | 缺少 `AnimNotify` 帧事件、**Paper-Doll 分层纸娃娃**（身/发/衣/帽/工具）、`AStarGrid2D` 寻路、**背包/快捷栏/制作/箱子**、四季时钟、多图传送、NPC 日程对话与 Save v2 |
| **可视化编辑器与 AI 生成** | 零 2D 可视化工具，地图与图集依赖手工编写 Python 脚本（`build_map.py` / `pack_assets.py`） | 缺少 Godot 风格的 **TileSet Editor**、**TileMap Editor**、**Sprite Animation Editor** 以及 **AI 提示词自动生成序列帧动画** 的工程管线 |

---

## 2. 已冻结架构决策（D-2D-01 ～ D-2D-04）

| 决策号 | 选定方案 | 核心理由与边界约束 |
| :--- | :--- | :--- |
| **`D-2D-01 = A`** | **2D 物理引入 `rapier2d`** | 与 3D 已采用的 `rapier3d` 完全对称，开箱支持 AutoBump 生成的凸多边形/胶囊体、防卡边滑移（`CharacterController2D`）、Sensor 触发器与 2D 射线/形状查询；引擎在其上叠加 **2.5D 高度层过滤** 以支持跳跃与立体高台 |
| **`D-2D-02 = A`** | **原生编辑器 `age-2d-studio` 落在 `auto-ui`** | 直接复用 `auto-ui` 已交的 `DockLayout`、`PropertyInspector`、`TreeView`、`AssetBrowser`、`ImageViewport` 与 `wgpu` 实时 2D 视口，立即可用；产出的 `.tileset.json` / `.tilemap.json` / `.sprite.json` 与 `auto-forge` 共享工程格式，后续无缝嵌入 AutoForge |
| **`D-2D-03 = A`** | **AI 提示词动画生成：可插拔 Provider + 本地 Rust 确定性后处理 + 离线兜底** | 云端优先对接图像生成 API（如火山方舟 Ark Seedream / Nano Banana）并预留本地 ComfyUI 接口；Rust 侧执行确定性后处理（去背/切帧/底脚对齐/色板量化/AutoBump）；无 API 时提供离线参数化/纸娃娃动作生成兜底，保证 CI 与无网可用 |
| **`D-2D-04 = A`** | **旗舰验证载体：《风栖桃源》（*WindRest Haven*）** | 将 `age-examples/games/fengqi-haven/` 正式更名为 `age-examples/games/windrest-haven/`，以此作为唯一的 2D 旗舰载体；逐步剥离其 940 行定制 Rust runner 胶水，全部迁移至通用 `age-2d-window` + 标准 `.at` 系统库，演化为国风《星露谷物语》级完整 2D 游戏 |

---

## 3. 核心子系统架构规格

### 3.1 `GridProjection` 与动态多图层 `TileMapV2`
- **统一投影服务（`GridProjection`）**：同时支撑 `Square`（3/4 斜俯视正交方格，如 `32×32`）、`IsometricDiamond`（2:1 菱形等距，如 `64×32`）与 `IsometricStaggered`（错行矩形等距）。统一提供 `cell_to_world(cx, cy, elev)`、`world_to_cell(wx, wy, elev)`（像素精确拾取）、`visible_cell_bounds(cam)` 与 `sort_key(wx, wy, layer, z_bias)`。
- **动态稀疏 `TileMapV2`**：
  - 解除 `64×64×2` 硬上限，采用 **16×16 稀疏动态 Chunk**（支持任意大地图按需分配）与 **N 个语义图层**（`Ground` / `Overlay` / `YSort` / `Canopy` / `Overhead`）。
  - 支持运行时 `set_tile(layer, x, y, tile)`、`clear_tile`、`paint_terrain`，仅重算受影响脏块（Dirty Chunk）并增量更新 GPU 实例缓冲；支持同帧内与物理碰撞增量同步。
  - **兼容纪律**：原有 M2 `TileMapAsset`（`tilemap.rs` / `tilemap_gpu.rs`）完整保留，确保 M2 回归门禁零破坏。

### 3.2 `TileSetV2` 与 `AutoTile` 求解器
- **`.tileset.json` 资产模型**：图集支持升至 `2048×2048`（带 SHA-256 校验）；单个瓦片支持帧序列动画（`anim_frames` + `fps`）、随机权重变体（打散重复草皮）、自定义语义属性（`tillable`、`water`、`surface` 脚步材质、`elevation`、`y_sort_origin`、`light_emit`）。
- **`AutoTile` 三模式求解器（编辑期与运行期共用同一 Rust 内核）**：
  1. **Mode A — 4-bit Cardinal（16 格）**：上/右/下/左四邻接掩码，适配栅栏、石墙、灌溉渠与小径。
  2. **Mode B — 8-bit Minimal Blob（47 格）**：对角位仅在相邻两侧同时匹配时生效（Godot `MATCH_CORNERS_AND_SIDES` 标准），完美拼接耕地、草地、水岸与悬崖内外转角。
  3. **Mode C — Terrain Set Peering Bits（跨地形过渡）**：支持“草地 ↔ 泥土 ↔ 浅水 ↔ 深水”多地形混拼；修改任意格时自动重算当前格与 3×3 邻域的最终 Tile ID。

### 3.3 `AutoBump` 自动碰撞标定
针对俯视角 2D 美术“树冠/屋檐高出碰撞底座”的特点，内置三种自动化模式与后处理：
1. **Top-Down Footprint Mode（俯视角底脚模式，默认）**：扫描精灵/瓦片 PNG Alpha 通道（可配阈值），仅截取底部 `foot_ratio`（默认底端 `25%–35%`）非透明像素拟合 AABB、胶囊体或凸包，同时自动推算 `y_sort_origin`；上方视觉区自动标记为遮挡区（可附带半透明淡出 Trigger）。
2. **Full-Silhouette Mode（全轮廓多边形模式）**：通过 **Marching Squares 提取外轮廓 → Ramer-Douglas-Peucker（RDP）简化 → 凸包/凸分解** 生成紧凑碰撞多边形，适配岩石、水岸、投射物与怪物 Hitbox。
3. **Chunk Solid Merger（实心瓦片合并去缝）**：运行 Greedy Rectangular Merging 将相邻实心瓦片合并为最小矩形集合，消除角色贴墙滑移时的瓦片接缝卡顿（Ghost Vertex）。
4. **人工微调锁定**：结果写入 `.tileset.json` / `.sprite.json`，编辑器支持可视化拖拽顶点微调并标记 `locked: true` 防止批处理覆盖。

### 3.4 2.5D 高度/跳跃轴与 `rapier2d` 物理服务
- **三轴分离模型**：每个 2D 动态实体维护地面逻辑坐标 `(x, y)`、**垂直高度 `elevation`（跳跃/高台）** 与垂直速度 `vel_z`。
  - **渲染投影**：地面阴影始终绘制在 `(x, y)` 并随 `elevation` 升高衰减缩放；实体绘制在 `(x, y - elevation * elev_scale)`；**Y-Sort 排序键锚定在 `foot_y = y + elevation_layer_bias`**，确保跳起时遮挡关系严格正确。
  - **物理与越障**：由 `rapier2d` 提供刚体、多边形/胶囊体、`CharacterController2D`、`Area2D` Trigger 与射线/形状查询；叠加 `elevation` 高度过滤，支持**跳跃越过低矮栅栏/溪流**、**阶梯升降高台**、**高架木桥（桥上行走与桥下流水互不干扰）**以及**采摘/砍树掉落物的弹跳抛物线**。

### 3.5 2D 视觉增强、光影、粒子与分层角色动画
- **渲染管线增强**：`SpriteCmd` 扩展 `rotation`、`pivot`、`blend_mode`（Alpha / Additive / Multiply）与受控 2D Shader 参数（受击闪白、轮廓选中高亮、草木风动摇曳、水面波纹）。
- **2D 光影与天气**：`CanvasModulate` 驱动清晨→正午→黄昏→深夜环境色温平滑过渡；离屏 Lightmap 叠加 `PointLight2D` / 聚光（灯笼、农舍窗光、矿洞火把）；`ParticleEmitter2D` 支撑雨雪、落花、萤火虫、锄土与水花。
- **Pixel-Perfect `Camera2D`**：死区平滑跟随、边界钳制、整数/像素网格对齐缩放、Trauma 震屏与过场淡入淡出。
- **角色动画升级**：`SpriteAnimGraph`（`Idle`/`Walk`/`ToolUse`/`Jump`/`Hurt` 状态机与 4/8 向自动镜像）+ **`AnimNotify` 帧事件**（挥锄第 3 帧触发翻土）+ **Paper-Doll 分层纸娃娃**（同锚点同步渲染躯干/裤装/上衣/发型/帽子/手持工具）。

### 3.6 完整 2D 游戏通用系统（标准 `.at` 模块 + 宿主持久化）
不再为每款游戏编写专用 Rust runner，通用能力沉淀为标准服务与 `.at` 模块：
- **`AStarGrid2D` 寻路**：直接读取 `TileMapV2` 碰撞与地形代价层（优先走青石板路、绕开水体与障碍）。
- **背包与物品系统**：`ItemDef` 注册表（堆叠上限、品质星级、工具动作、买卖价）、`Container`（快捷栏 Hotbar + 36 格背包 + 储物箱 + 出货箱）、拾取合并/拆分/交换/整理、配方制作与加工机（Crafting / Machine Tick）。
- **世界时钟、四季与多图传送**：游戏时间/星期/四季/天气、跨场景 Warp 传送门（农场 ↔ 农舍 ↔ 村落广场 ↔ 矿洞）、离场场景后台时钟推进、NPC 日程与分支对话树、**Save v2** 原子快照存档与校验恢复。
- **AutoUI 游戏内 UI 合成**：通过 `IcedSurface` + AutoUI 声明式组件渲染快捷栏、背包面板、商店/制作台、宣纸对话框、时钟金钱 HUD 与暂停/存读档菜单。

### 3.7 `age-2d-studio` 可视化工具集与 AI 动画生成
基于 AutoUI 控件 + `wgpu` 2D 视口构建原生创作工作台，包含 Undo/Redo、实时工程校验与一键运行预览：
1. **TileSet Editor**：图集切片、AutoTile 4-bit/47-tile/Terrain Peering Bits 可视化刷涂、AutoBump 一键标定与多边形顶点微调、动画瓦片与自定义属性编辑。
2. **TileMap Level Editor**：多图层绘制、正交/等距视图切换、Terrain 自动拼接画刷、实体/出生点/Warp 传送点放置、保存并直接拉起 `age-2d-window` 试玩。
3. **Sprite Animation Editor + AI Prompt-to-Animation**：
   - Dope Sheet 时间轴、洋葱皮（Onion Skinning）、脚底锚点与手持挂点（Socket）、`AnimNotify` 帧事件、Paper-Doll 实时叠加预览；
   - **AI 提示词自动生成动画**：输入风格参考图 + 动作提示词 → 调用可插拔图像生成 Provider（云端 Ark Seedream / Nano Banana 或本地 ComfyUI）→ Rust 原生确定性后处理（去杂边抠图、网格/连通域切帧、**底脚重心对齐防抖动**、像素重采样与调色板量化、AutoBump 生成底脚碰撞）→ 一键导出 `.sprite.json` + `.png`；同时提供离线参数化/纸娃娃动作生成兜底。

---

## 4. 四波演进路线（Wave 2D-1 ～ Wave 2D-4）

| 波次 | 主题与核心目标 | 核心引擎与工具增量 | 轨道 A 单能力示例（`examples/2d/`） | 轨道 B 旗舰演进（`games/windrest-haven/`） |
| :--- | :--- | :--- | :--- | :--- |
| **Wave 2D-1**<br>地图、高度轴与 2D 物理地基 | 打破静态 64×64 限制，补齐空间投影、AutoTile、AutoBump、高度轴与 `rapier2d` | • **W2D-1A**：`GridProjection`（正交 + 等距）、`TileSetV2`、`AutoTile`（4-bit/47-tile/Terrain）、动态多图层 `TileMapV2`<br>• **W2D-1B**：`AutoBump`（底脚/轮廓/瓦片合并）、2.5D 高度/跳跃轴、`rapier2d` 物理/触发器、统一 `age-2d-window` | • `tilemap_square_dynamic`<br>• `tilemap_isometric`<br>• `autotile_terrain`<br>• `autobump_jump_physics` | • 地形与耕地切换 `.tileset.json` + AutoTile 实时拼接<br>• 消除手写碰撞表，支持跳跃越篱笆、木桥分层与掉落物弹跳 |
| **Wave 2D-2**<br>表现氛围、动画与完整游戏系统 | 补齐商业 2D 游戏所需的表现层、AI 寻路与星露谷核心玩法系统 | • **W2D-2A**：Sprite 旋转/混合/2D Shader、`CanvasModulate` + `PointLight2D`、`ParticleEmitter2D`、`Camera2D`、`SpriteAnimGraph` + `AnimNotify` + Paper-Doll<br>• **W2D-2B**：`AStarGrid2D`、背包/快捷栏/箱子/制作、四季时钟/Warp、NPC 日程对话、Save v2、AutoUI 游戏 UI | • `lighting_particles_2d`<br>• `paperdoll_anim_notify`<br>• `astar_npc_schedule`<br>• `inventory_crafting_ui` | • 跑通完整“一天循环”：起床→多图传送→锄种浇收→弹跳入包→背包/制作→黄昏点灯→NPC 交谈→睡眠过夜结算与 Save v2 存档<br>• 彻底退出 940 行定制 Rust runner |
| **Wave 2D-3**<br>Godot 风格 2D Studio 与 AI 动画生成 | 摆脱 Python 脚本拼图，形成原生可视化编辑与 AI 造图闭环 | • **W2D-3A**：`age-2d-studio` TileSet Editor（AutoTile/AutoBump）+ TileMap 多图层正交/等距编辑器<br>• **W2D-3B**：`age-2d-studio` 精灵动画编辑器（洋葱皮/挂点/帧事件）+ AI Prompt-to-Animation 管线 | • 端到端编辑器回归：从零配置等距/正交关卡并一键运行；提示词生成 4 向动画直接入库 | • 《风栖桃源》扩展地图与新增 NPC/动物/工具动画完全通过 `age-2d-studio` 编辑与 AI 管线产出 |
| **Wave 2D-4**<br>三端对齐与《风栖桃源》完全体收口 | 完成三端兼容性、大容量性能门禁与旗舰完整可玩发布 | • Wave 2D-1..2 核心能力的 **AV / AC / A2R 三端对齐**<br>• 大图性能门禁（120×120×6 层 + 百级实体 + 实时 2D 光照稳定 60fps）<br>• 完整内容打磨与零参数 `.exe` 发行 | • `verify_age2d_gate.py` 全链路玩法 + 三端像素/状态回归门禁 | • 交付国风《星露谷》级完整旗舰：农场/农舍/青溪镇/灵石矿洞（含跳跃与战斗）、四季天气、背包商店制作、3–5 名日程 NPC、完整音乐音效与存档 |

---

## 5. 跨仓 Plan 规划蓝图与执行纪律

### 5.1 协同 Plan 映射（严格串行打透，按波取号）

| 批次 | 引擎/工具侧 Plan（`auto-ui`） | 内容/旗舰侧 Plan（`age-examples`） | 状态 |
| :--- | :--- | :--- | :--- |
| **W2D-1A** | [PLAN-196](../../plans/archive/196-age-w2d-1a-tileset-v2-projections-and-autotile.md)（`GridProjection` + `TileSetV2` + `AutoTile` + `TileMapV2`） | [PLAN-054](../../../../age-examples/docs/plans/archived/054-age-w2d-1a-tilemap-projections-and-autotile-examples.md)（`examples/2d/` 3 例 + `windrest-haven` 试点） | **已交付归档** |
| **W2D-1B** | [PLAN-198](../../plans/archive/198-age-w2d-1b-autobump-elevation-rapier2d-and-window2d.md)（`AutoBump` + 2.5D 高度/跳跃轴 + `rapier2d` + `age-2d-window`） | [PLAN-056](../../../../age-examples/docs/plans/archived/056-age-w2d-1b-autobump-jump-physics-and-windrest-upgrade.md)（物理跳跃示例 + 《风栖桃源》接入） | **已交付归档** |
| **W2D-2A** | [PLAN-201](../../plans/archive/201-age-w2d-2a-sprite-fx-lighting-particles-camera2d-and-paperdoll.md)（Sprite 进阶 + 2D 光影/粒子 + `Camera2D` + 纸娃娃/`AnimNotify`） | [PLAN-059](../../../../age-examples/docs/plans/archived/059-age-w2d-2a-lighting-particles-paperdoll-examples-and-windrest-upgrade.md)（光影粒子/纸娃娃示例 + 《风栖桃源》氛围动画升级） | **已交付归档** |
| **W2D-2B** | [PLAN-202](../../plans/archive/202-age-w2d-2b-astar-inventory-clock-schedule-save-v2-and-hud.md)（`AStarGrid2D` + 背包/制作/日程/Warp/Save v2 + AutoUI HUD） | [PLAN-060](../../../../age-examples/docs/plans/archived/060-age-w2d-2b-astar-inventory-examples-and-windrest-day-cycle.md)（寻路日程/背包制作示例 + 《风栖桃源》完整一天循环） | **已交付归档** |
| **W2D-3A** | [PLAN-204](../../plans/archive/204-age-w2d-3a-studio2d-tileset-and-tilemap-editor.md)（`age-2d-studio` TileSet & TileMap 编辑器） | [PLAN-062](../../../../age-examples/docs/plans/archived/062-age-w2d-3a-studio-authoring-roundtrip-gate.md)（编辑器闭环回归） | **已交付归档** |
| **W2D-3B** | [PLAN-205](../../plans/archive/205-age-w2d-3b-sprite-anim-editor-and-prompt-to-anim.md)（`age-2d-studio` 精灵动画编辑器 + AI 提示词动画生成） | [PLAN-063](../../../../age-examples/docs/plans/archived/063-age-w2d-3b-prompt-anim-roundtrip-and-windrest-critter.md)（提示词动画生成与风栖桃源 NPC/生物资产闭环） | **已交付归档** |
| **W2D-4** | [PLAN-207](../../plans/archive/207-age-w2d-4-three-backend-parity-and-large-map-perf-gate.md)（AV/AC/A2R 三端对齐 + 大地图 60fps 门禁） | [PLAN-065](../../../../age-examples/docs/plans/archived/065-age-w2d-4-windrest-haven-complete-edition-and-final-gate.md)（《风栖桃源》完全体收官与总验收门禁） | **已交付归档** |

### 5.2 执行纪律
1. **全路线闭环完成**：`W2D-1A`、`W2D-1B`、`W2D-2A`、`W2D-2B`、`W2D-3A`、`W2D-3B` 与最终批次 `W2D-4` 全部完成独立复审、真机/无头 GPU 与三端回归门禁，并已完成归档合并与 worktree 清理。
2. **双仓工作流**：代码改造均在独立 `.worktree/plan-<NNN>`（或 `.wt/plan-<NNN>`）中实施；严格保护既有 M2 `TileMap v1` 与 `games/farming` 回归基线不被破坏。
3. **离线合规与零参数体验**：`windrest-haven` 所有像素图集、音效与字体资产均须登记完整许可（`LICENSE.txt`）并保持完全离线可运行，延续零参数 `.exe` 直启体验。
