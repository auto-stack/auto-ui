# AGE 2D 第五阶段（Phase 5 · P0）：自适应游戏内 UI 布局与主题引擎（W2D-19）及 AutoLang 2.0 双向宿主脚本（W2D-20）

> **2026-12-15 · target-state r1（承接 Phase 4 `PLAN-240..243` / `PLAN-102..105` 全部交付；定向对照 `D:\github\godot\scene\gui\control.h`、`box_container.h` 与 `scene\main\node.h`）**

---

## 1. Phase 5 P0 背景与核心瓶颈

Phase 1～4 已完成 AGE 2D 底层渲染、物理、动画、导航、DSP 音频、Studio 3.0 桌面工作台、`WindRestHaven.pck` 单包发行以及第一代纯函数 `.at` 钩子。从**“用零 Rust 代码量产商业级 2D 游戏”**出发，当前仅剩 P0 级别的两大架构短板：

1. **分辨率自适应游戏内 UI 缺失（`W2D-19`）**：目前游戏弹窗（如《风栖桃源》`ui_render.rs`）多采用 `1280×720` 固定像素坐标定位，无法在不同视口分辨率（`800×480`、`1280×720`、`1920×1080`）下自动居中、按容器展开缩放并统一处理键鼠/手柄焦点路由。
2. **`.at` 脚本双向引擎指令与节点级挂载缺失（`W2D-20`）**：目前 `AutoScript2dHost` 仅暴露 9 个顶层数值纯函数钩子，脚本尚未挂接至 `SceneTree2D` 具体节点（含热重载保留的 `@export` 变量），也无法主动向引擎下发高阶实体/瓦片/菜单/信号/音频命令。

---

## 2. 定向架构设计

### 2.1 Wave `W2D-19`：自适应游戏内 UI 布局与主题引擎（`PLAN-244` / `PLAN-106`）

对照 `D:\github\godot\scene\gui\control.h` 的 `AnchorPreset` / `SizeFlags` / `FocusMode` / `get_combined_minimum_size` / 空间焦点路由，建立轻量化纯数据 + GPU 一体化游戏 UI 树：

1. **`agp::gameplay2d::ui_layout`**：
   - `AnchorPreset`（`TopLeft` / `TopRight` / `BottomLeft` / `BottomRight` / `Center` / `TopWide` / `BottomWide` / `LeftWide` / `RightWide` / `FullRect` / `Custom`）、`SizeFlags2d`（`ShrinkBegin` / `Fill` / `Expand` / `ExpandFill` / `ShrinkCenter` / `ShrinkEnd`）、`FocusMode2d`、`TextAlign2d`。
   - `StyleBox2d` & `UiTheme2d`（内置 `cozy_wood()` 与 `dark_slate()` 商业主题），支持背景、边框、内边距与可选 `nine_patch_sprite`。
   - `ControlKind2d` 容器与组件：`Panel`、`MarginContainer`、`VBoxContainer`、`HBoxContainer`、`GridContainer`、`Label`（支持 BBCode）、`Button`（含禁用状态与 `action_id`）、`ProgressBar`、`Spacer`。
   - `UiTree2d`：`compute_layout(viewport)`（Godot 等价 `a_l * pw + o_l` 锚点展开 + `ExpandFill` 主轴剩余空间分配）、`move_focus(dir)`（空间半平面加权 + 越界环绕）、`hit_test` / `click_at`、`set_text` / `set_visible` / `set_progress` 运行时变更，以及 `build_draw_list` 输出供 `Vector2dPipeline` + `DynamicTextRenderer` 统一绘制。
2. **运行时集成与《风栖桃源》迁移**：
   - 在 `Window2dSession`（`schema.rs` / `mod.rs` / `script.rs` / `render.rs`）中原生支持 `ui_tree` / `ui_tree_file`（走 `AssetSource` / `.pck`）及 `UiFocusMove`、`UiConfirm`、`UiClick`、`UiSetText`、`UiSetProgress`、`UiSetVisible`、`SetViewport` 动作。
   - 迁移《风栖桃源》`ui_render.rs` 的 Title / SaveSlots / Shop / Crafting / QuestLog 弹窗至 `UiTree2d`，消除 `1280×720` 坐标硬编码并验证 `1280×720` 与 `800×480` 多分辨率居中与聚焦正常。

### 2.2 Wave `W2D-20`：AutoLang 脚本 2.0 — 节点挂载与双向宿主命令流（`PLAN-245` / `PLAN-107`）

依托 `ace-av-core` 既有的 `av.text-entry.str/1`（`execute_entry_text`， guest 返回格式化命令流给 host 解析执行，安全且无需篡改 `ace-av-core` 沙盒 ABI）：

1. **节点脚本挂载 & `@export` 持久化**：
   - `NodeScript2dBinding`（将 `.at` 模块入口与参数绑定到 `SceneTree2D` 指定节点路径，如 `Player`、`GuardNPC`、`Boss`、`UIController`），驱动每节点 `on_node_ready` / `on_node_update` / `on_node_signal`。
   - 热重载（`F6`）重编 `.at` 时保留各节点的 `@export` 状态字段（`f32` / `i32`）。
2. **双向宿主命令流**：
   - 宿主以结构化状态行喂入 `.at` 节点处理入口（玩家位置、血量/金币、最近触发器、按下动作、UI 事件等）；`.at` 返回指令序列（如 `move_node`、`set_visible`、`spawn_prop`、`set_tile`、`emit_signal`、`play_sfx`、`ui_set_text`、`ui_set_progress`、`ui_show`、`set_banner`），由 `Window2dSession` 校验后原子执行。
3. **旗舰零 Rust 验证**：
   - 新增纯 `.at` + `.json`（零项目专用 Rust 代码）的可玩带自适应 UI 迷你 RPG Demo，在隔离 `.pck` 下完成交互、战斗/计数、UI 状态更新与按钮点击。
