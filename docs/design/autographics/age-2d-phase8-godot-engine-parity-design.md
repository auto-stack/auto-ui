# AGE 2D Phase 8 架构设计：品类无关脚本 3.0、UI 2.0、统一 Y-Sort 渲染与 Studio 5.0 闭环

> **2026-12-16 · target-state r1（冻结决策 `D-2D-20` ～ `D-2D-23`）**。  
> 在 Phase 7 补齐《风栖桃源》类星露谷玩法之后，Phase 8 面向 Godot 4（`D:\github\godot`）的通用引擎工程差距进行系统性补强，按单波统一引擎交付（`PLAN-255`）+ 三波零 Rust Pure-Auto 载体演进（`P8-A`、`P8-B`、`P8-C`）执行。

---

## 1. 已冻结架构决策（`D-2D-20` ～ `D-2D-23`）

| 决策号 | 选定方案 | 核心边界与工程约束 |
| :--- | :--- | :--- |
| **`D-2D-20`** | **品类无关 AutoLang Host API 3.0 + 脚本沙箱隔离** | 新增通用 `script_kv`（`kv_set`/`kv_add`/`kv_save`/`kv_load` 原子 JSON 读写）、通用 `SceneTree2D` 节点操控（`node_spawn`/`node_move`/`node_set_pos`/`node_set_rot`/`node_set_modulate`/`node_tween`/`node_free`）、实时物理查询 `physics_raycast`（回写 `ray.<tag>.*` 至 `script_kv`）与相机震动 `cam_shake`；开启 `sandbox_scripts` 时脚本异常捕获至 `last_script_error` 并显示屏幕诊断条而非崩溃宿主进程。 |
| **`D-2D-21`** | **UI 2.0 完整交互控件、多字号排版、NinePatch 皮肤与拖拽提示** | `agp::gameplay2d::ui_layout` 新增 `ScrollContainer`（支持滚轮与内容裁切）、`Slider`、`CheckBox`、`LineEdit`（支持字符录入与退格）、`TabContainer`、跨 `ItemSlot` 拖拽交换（Drag & Drop）、悬浮 `Tooltip`、`StyleBox2d` 九宫格图集切分以及控件级 `font_scale`（`DynamicTextRenderer::build_rich_quads_scaled`）。 |
| **`D-2D-22`** | **统一 `CanvasItem` Y-Sort 队列与实时 `SubViewport` Minimap** | `window2d/render.rs` 将动态作物、敌人、掉落物与 `SceneTree2D::Sprite2D` 纳入统一 `(z_index, y_sort_key)` 排序队列，并新增 `Minimap2dConfig` 实时缩略小地图叠加层（地形底色采样 + 玩家/NPC/敌人/动态节点实时标点）及桌面 60Hz 固定物理步长 `step_fixed`。 |
| **`D-2D-23`** | **`age-2d-studio` 5.0 WYSIWYG 闭环与 Web/Desktop 导出** | 扩展 `studio2d` 支持 UI 布局编辑器（加载/点选/拖拽/缩放/新增子节点/保存 `ui_tree` JSON）、项目资源扫描浏览器（`AssetBrowser`）、视口碰撞/导航/遮挡调试叠加层开关，以及一键生成 `.pck + manifest.json + WebGPU index.html` 导出包。 |

---

## 2. 波次规划与验收门禁

| 波次 | 仓库 & Plan | 核心交付 | 独立验收门禁 |
| :--- | :--- | :--- | :--- |
| **Engine** | `auto-ui` (`PLAN-255`) | `D-2D-20..23` 全量实现与 3 个新引擎单元测试 | `agp --lib ui_layout` + `window2d` + `studio2d` + `--release` |
| **P8-A** | `age-examples` (`PLAN-115`) | 全新**非农场品类**纯 Auto 示例 `examples/2d/p8a_pure_auto_arena/`（仅用通用 KV/节点/射线/震屏指令，零农场 RPG 专有动词） | `verify_p8a.py` + 4 张 PNG 视觉复核 + 链式 `verify_p7c.py` |
| **P8-B** | `age-examples` (`PLAN-116`) | 《风栖桃源》UI 2.0 全面升级：右上角实时 Minimap、`[O]` 设置与图鉴面板（`TabContainer`/`Slider`/`CheckBox`/`LineEdit`/`ScrollContainer`）、背包拖放换位与 Tooltip | `verify_p8b.py` + 5 张 PNG 视觉复核 + 链式 `verify_p8a` / `verify_p7c` |
| **P8-C** | `age-examples` (`PLAN-117`) | `age-2d-studio` 5.0 所见即所得 UI 编辑、资源浏览、调试叠加层、Play 预览与 Web/PCK 导出并在 `age-2d-window --pck` 重启闭环验证 | `verify_p8c.py` + 4 张 PNG 视觉复核 + 全链回归 |
