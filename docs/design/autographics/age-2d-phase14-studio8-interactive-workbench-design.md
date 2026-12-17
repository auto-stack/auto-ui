# AGE 2D Phase 14 架构设计：交互式编辑底座、通用节点图画布与多轨时间轴 2.0 (`Studio 8.0`)

- **状态**: 已冻结（Phase 14 基准规范）
- **关联路线图**: [age-2d-godot-parity-roadmap.md](./age-2d-godot-parity-roadmap.md)
- **实施计划**: `PLAN-262` (`auto-ui`), `PLAN-133..135` (`age-examples`)

---

## 1. 架构决策冻结 (`D-2D-48` .. `D-2D-52`)

### `D-2D-48`：全功能交互式 Inspector 与 Dock 事件桥 (`Studio 8.0`)
- `Studio2dUi` 从 5 个基础 Iced 控件升级为完整原生 Iced 0.14 交互控件栈：`button`、`checkbox`、`text_input`、`slider`、`pick_list`、`scrollable`、`container`。
- Inspector 新增属性过滤输入框（`inspector_filter`）、节点 `Visible` 勾选、位置 `X/Y` 文本直改、视口缩放滑块、实时 **ColorPicker**（RGBA 滑动条 + Hex 颜色输入 + 实时色块预览）、大气 LUT 下拉框、雾浓度滑块、Audio Bus 音量滑块与 `@export` 连续调节滑块；左右停靠栏包裹为 `scrollable`，并支持拖拽左右下停靠边线（Dock Splitter ±5px 命中区）动态调整尺寸。
- `Studio2dWorkbench` 与 `age-2d-studio` 补齐 `winit -> IcedSurface` 指针捕获（`iced_pointer_captured`）、停靠栏滚轮事件路由、以及完整键盘文本/退格/删除/回车/方向键转发；当 Iced 输入框持焦时（`caret.is_some()`）自动屏蔽单键视口热键（`V/B/X/P/C/W/E/R`）。

### `D-2D-49`：通用四域 2D 节点连线画布与 WGSL 实时代码生成 (`studio2d/node_graph.rs`)
- 定义统一抽象 `NodeGraph2d`，覆盖四个核心编辑域（`NodeGraphDomain`）：
  1. `Dialogue`：与 `DialogueGraph2d` 双向同步，可视化编辑对白节点、选项分支连线、说话人/台词参数；
  2. `QuestDag`：与 `QuestDagDef` 双向同步，内置有向无环图校验（拒绝成环连线）；
  3. `AnimStateMachine`：构建动画状态机（`Idle` / `Walk` / `Attack` / `Parry`）与条件迁移边，支持导出状态机 JSON；
  4. `VisualShader`：拓扑排序有向端口图，生成兼容 `CanvasMaterial2D`（`uv / time / base_color`）的 WGSL 片段着色代码并预览/导出 `.wgsl`。
- 在中心 GPU 视口 `StudioViewMode::NodeGraph` 下直接渲染暗色网格、节点卡片（域色顶栏 + 选中高亮）、输入/输出类型端口与三次贝塞尔连接线；支持画布拖拽移动节点、端口拖拽连线、类型兼容校验、一键拓扑自动分层排版（`auto_layout`）与 `Undo/Redo`。

### `D-2D-50`：多轨缓动关键帧时间轴 2.0 (`TimelineEditor2d`)
- 在保留 `TimelineTrack2d::keyframes: Vec<(f32, f32)>` 向后兼容的前提下，扩展逐关键帧 `KeyframeEasing`（`Linear | Step | EaseIn | EaseOut | EaseInOut | Bezier`）、轨道静音（`muted`）/锁定（`locked`）/颜色标记与撤销重做栈。
- 新增 `add_keyframe_eased`、`move_keyframe`、`set_keyframe_easing`、`sample_eased`、`apply_to_scene_editor`（按播放头将 `position.x/y`、`scale.x/y`、`rotation`、`modulate.r/g/b/a` 实时应用回 `SceneEditor2d` 节点）及 `.anim.json` 序列化保存/加载。
- 底部停靠栏升级为连续播放头滑块 + 关键帧 `t/v` 数值直改 + `Easing` 下拉选择 + 可滚动画轨 DopeSheet；开启 `show_curve_overlay` 时在视口叠加缓动采样曲线与红线播放头。

### `D-2D-51`：`Studio2dAction` / `Studio2dReport` 向后兼容扩展契约
- 新增脚本动作与对应 `Studio2dReport` 字段全部使用 `#[serde(default)]`，严格保持 Phase 7–13 既有脚本协议、端口语义与 18 条链式门禁零破坏。

### `D-2D-52`：三波次端到端视觉与行为回归（`P14-A/B/C`）
- **P14-A (`PLAN-133`)**：`p14a_studio8_inspector_timeline` — 验证 Dock Splitter、属性过滤、ColorPicker、滑动条与多轨缓动时间轴 2.0 驱动节点变换及 `.anim.json` 导出。
- **P14-B (`PLAN-134`)**：`p14b_node_graph_suite` — 验证 `Dialogue`、`QuestDag`（含环路拦截）、`AnimStateMachine` JSON 导出与 `VisualShader` WGSL 代码编译导出。
- **P14-C (`PLAN-135`)**：`verify_p14c.py` — 在旗舰项目《风栖桃源》（`games/windrest-haven/`）中贯穿 Studio 8.0 编辑、`.anim.json` / 节点图整理、Web+PCK 导出与 `age-2d-window.exe` 回放，并串联 P7–P14 全部 21 条商业回归门禁。
