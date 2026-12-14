# AGE 2D 第四阶段（Phase 4）：工程收口治理、AutoLang 脚本直驱、Studio 3.0 桌面工作台与商业级交付架构

> **2026-12-14 · target-state r1（承接 Phase 3 `W2D-11 .. W2D-15` 全部交付：`agp 163/163`、`window2d 14/14`、`studio2d 12/12`、WindRest Haven `73/73`）**。  
> 本文档规划 AGE 2D 从“内核与 headless 能力完备”迈向**“零 Rust 壳脚本开发 → 可视化桌面编辑 → 商业单包交付”**的四步演进路线：**Step 0（工程治理）→ Phase 4A（AutoLang 2D 脚本桥接）→ Phase 4B（Studio 3.0 实时桌面 GUI）→ Phase 4C（《风栖桃源》商业级打磨与单 `.pck` 发行）**。

---

## 1. 阶段背景与核心问题

经过 Phase 1～3 连续 15 个波次的演进，AGE 2D 底层引擎已基本对标 Godot 4 2D 核心子系统（统一 `CharacterBody2D` + `Area2D`、`CanvasGroup`/`BackBufferCopy` + GPU SDF、`AnimationTree`/`Path2D`/`Jiggle`/GPU 蒙皮、带洞 NavMesh + ORCA、`AudioBusGraph` DSP、真 GPU 富文本、`TileSetV2` 烘焙 + `.pck` VFS）。

但从“高效开发与商业交付”视角，当前存在 **四类关键工程与工作流瓶颈**：

1. **巨型单文件与 `--release` 编译内存压力**：[`window2d.rs`](file:///d:/autostack/auto-ui/crates/autographics-auto-driver/src/window2d.rs)（5,444 行）与 [`world.rs`](file:///d:/autostack/age-examples/games/windrest-haven/runner/src/world.rs)（4,630 行）单翻译单元过大，默认 `opt-level = 3` 下易触发主机 `rustc` `0x80000003` 内存/LLVM 优化崩溃。
2. **游戏逻辑仍重度耦合 Rust Runner**：目前《风栖桃源》仅少量数值留在 `src/*.at`，完整玩法依赖专用 Rust `windrest-haven-runner`；开发者尚无法仅靠 **AutoLang (`.at`) + `.scene2d.json` + `.pck`** 零 Rust 代码写出完整 2D 游戏并交由 `age-2d-window --pck` 直接运行。
3. **`age-2d-studio` 尚未开放所见即所得桌面窗体**：底层交互式拾取、Gizmo 拖拽、Undo/Redo、多边形编辑、Debug 覆盖层与 `.pck` 打包已完备，但 `age-2d-studio` 仍以 `--script` 无头运行为主，缺少 `winit + wgpu + Iced` 实时交互视口窗口。
4. **旗舰作品距离可长时游玩的商业切片还有 UI 与玩法完备度差距**：需补齐通用 2D 游戏内 UI/菜单体系、标题/存档槽界面、钓鱼/好感度/送礼等系统，并将《风栖桃源》整包打入 `WindRestHaven.pck` 实现零散落文件独立游玩。

---

## 2. 总体演进序列（Step 0 → 4A → 4B → 4C）

| 阶段 | 波次 | 主题 | 核心架构设计与交付边界 | 验收门禁 |
| :--- | :--- | :--- | :--- | :--- |
| **Step 0** | `PLAN-240` / `PLAN-102` | **工程治理：巨文件模块化拆分 + 开箱即用 `--release` 稳定性** | 1. 拆分 `window2d.rs` → `window2d/{mod.rs,schema.rs,render.rs,script.rs,tests.rs}`（零对外 API 与行为变化）。<br>2. 拆分 `world.rs` → `world/{mod.rs,types.rs,systems.rs,gameplay.rs,tests.rs}`（零测试退化）。<br>3. 在独立二进制包 `Cargo.toml` 中通过 `[profile.release.package.{agp,autographics-auto-driver,windrest-haven-runner}] opt-level = 1` 消除 `rustc` `0x80000003`，同时保持其余 300+ 热路径依赖 `opt-level = 3`。 | 原生 `cargo build --release`（无任何 `--config` 参数）一次性编译通过；`window2d 14/14`、`studio2d 12/12`、`windrest-haven 73/73` 与 `verify_w2d_15.py` 全绿。 |
| **Phase 4A** | `W2D-16` | **AutoLang (`.at`) ↔ AGE 2D 脚本桥接（零 Rust 壳开发游戏）** | 1. 在 `Window2dSession` 中内置 **AGE 2D Script Host**（接入 `ace-core` / `ace-lowering` / `ace-av-core`）。<br>2. 向 `.at` 暴露标准 2D 宿主原语：`scene2d`（节点查询/移动/显隐/生成）、`input2d`（动作检测）、`tilemap`（瓦片/属性读写）、`physics2d`/`area2d`（重叠/射线）、`audio`（SFX/BGM）、`dialogue`（富文本/i18n）、`save_v2`。<br>3. 从 `AssetSource`（目录或 `.pck`）自动加载脚本生命周期钩子 `on_ready()` / `on_update(dt)` / `on_action(name)` / `on_signal(sig)`。 | 新增 **纯 `.at` + `.scene2d.json` + `.pck` 可玩小游戏 Demo**（零游戏专用 Rust 代码），通过 `age-2d-window --pck` 独立启动完成交互关卡并截图目检。 |
| **Phase 4B** | `W2D-17` | **`age-2d-studio` 3.0 实时交互桌面工作台 GUI** | 1. 为 `age-2d-studio` 新增 `--window` 实时桌面编辑模式（`winit + wgpu + Iced`），复用既有无头 [`Studio2dSession`](file:///d:/autostack/auto-ui/crates/autographics-auto-driver/src/studio2d/session.rs) 与 [`SceneEditor2d`](file:///d:/autostack/auto-ui/crates/autographics-auto-driver/src/studio2d/scene_editor.rs)。<br>2. 中央视口展示实时 `wgpu` 离屏画面，响应鼠标滚轮缩放、中键/空格平移、左键拾取节点并拖拽平移/旋转/缩放 Gizmo、TileMap 画笔涂抹与 AutoTile 实时刷新。<br>3. 左侧场景树/TileSet 面板、右侧属性 Inspector 与底部时间轴；支持一键“Play 预览”与一键“导出 `.pck`”。 | `--script` 无头 CI 全部通过 + `--window` 真窗口启动、鼠标拖拽改场景写盘、导出 `.pck` 并在 `age-2d-window --pck` 验证无误。 |
| **Phase 4C** | `W2D-18` | **《风栖桃源》商业级玩法打磨与单 `.pck` 独立发行** | 1. 沉淀通用 2D 游戏内 UI 容器与焦点导航（标题菜单、多存档槽、像素风背包/商店/锻造合成/任务日志弹窗，支持键鼠与手柄切换）。<br>2. 补齐完整核心体验：钓鱼小游戏（抛竿/咬钩/拉扯条）、NPC 好感度与送礼反应、完整四季天候反馈与场景音效/BGM 资源。<br>3. 将全部素材、地图、图集与 `.at` 脚本打入单一 `WindRestHaven.pck`，验证脱离松散目录单包完整启动与通关关键日循环。 | 空目录 `age-2d-window --pck WindRestHaven.pck`（或原生包加载器）完成“新建存档 → 耕种/钓鱼/送礼/交易/入洞/存档”长流程自动化验收 + 全高清截图目检。 |

---

## 3. 核心架构约束（Phase 4 冻结项）

1. **零双轨回退**：Phase 4A 新增的 `.at` 脚本宿主直接操作 `Window2dSession` 现有的 `SceneTree2D` / `TileMapV2` / `PhysicsWorld2d` / `AudioEngine` / `AssetSource`，不再新造并行渲染或物理状态。
2. **单一工具契约**：Studio 3.0 桌面模式（Phase 4B）与 headless 脚本模式（`--script`）共享同一套 `Studio2dAction` / `SceneEditor2d` 状态机与验证报告格式，任何交互操作均可由回放脚本回归验证。
3. **翻译单元控制**：新增模块均保持单文件 `< 1,200` 行，遵循 `mod.rs` + 职责子文件组织，确保 `opt-level = 3` / `1` 均无编译期内存抖动且保持零警告基线。

---

## 4. Phase 4 全部交付收口与验证基线（2026-12-14）

| 阶段 | `auto-ui` Plan & 合并提交 | `age-examples` Plan & 合并提交 | 实测验证基线 |
| :--- | :--- | :--- | :--- |
| **Step 0（工程治理）** | [PLAN-240](../../plans/archive/240-age-phase4-step0-window2d-split-release-profile.md) (`3f51ae56`) | `PLAN-102` (`f1d0dd9`) | `window2d.rs` → `window2d/*` 拆分、`world.rs` → `world/*` 拆分；原生 `cargo build --release` 零参数通过。 |
| **Phase 4A（`W2D-16`）** | [PLAN-241](../../plans/archive/241-age-w2d-16-autolang-scripting-bridge.md) (`850034c8`) | `PLAN-103` (`7b2172c`) | `AutoScript2dHost` + `autolang_scripted_rpg_2d` 纯 `.at` 零 Rust 示例经 `age-2d-window --pck` 独立启动与 `verify_w2d_16.py` 门禁通过；`window2d 15/15`。 |
| **Phase 4B（`W2D-17`）** | [PLAN-242](../../plans/archive/242-age-w2d-17-studio3-live-desktop-gui.md) (`52b1032a`) | `PLAN-104` (`2474ecf`) | `Studio2dWorkbench`（`IcedSurface` 顶部工作台 + `TileMapV2`/`Vector2dPipeline` 实时交互视口）与 `age-2d-studio --window` 落地；`studio2d 13/13`（零告警）、`verify_w2d_17.py` 双张 `1024x640` 合成 PNG 目检通过。 |
| **Phase 4C（`W2D-18`）** | [PLAN-243](../../plans/archive/243-age-w2d-18-ingame-ui-fishing-friendship.md) (`65171edc`) | `PLAN-105` (`c17b7e0`) | `agp::gameplay2d::ui_menu`（`UiFocusNav`、`MenuScreenKind`、`SaveSlotSummary`、`FishingMiniGame`、`FriendshipBook`、`QuestLog`）`169/169` 通过；《风栖桃源》`81/81` 通过（零告警），`WindRestHaven.pck`（`4.62 MiB` / `35` 项 VFS 资源）空目录 `--pck` 独立启动与 `verify_w2d_18.py` 5 张 `1280x720` 全高清截图（标题/存档槽/钓鱼/送礼心级/任务领奖）目检通过。 |
