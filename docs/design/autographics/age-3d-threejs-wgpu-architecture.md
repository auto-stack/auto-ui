# AGE 后 M2 3D 架构设计：Three.js/WebGPU 能力层与 AGE 玩法骨架

> **2026-12-09 · target-state（仅设计，未立项或实施）**。AGE M2 已于 2026-12-06 正式签章交付（[AGE M2 联合验收合同](../../../../age-examples/docs/specs/auto-graphics/age-m2-acceptance.md)，`93b9f90e85720475bd47c7e15357167a1a49f321`）。本设计确立后 M2 阶段 AGE 3D 能力强化的总体技术路线与双轨示例复刻验收机制；配套分波实施路线见 [AGE 后 M2 3D 能力增强路线图](age-3d-enhancement-roadmap.md)。

## 1. 战略定位与路线裁定（2026-12-09）

### 1.1 当前起点基线

AGE M2 已交付并验证了可复用底座：

- **渲染与资产底座**：`crates/autographics-prototype/src/render3d/` 与 `assets/` 已具备静态 glTF 2.0 / GLB 导入（[scene-assets-and-material-import.md](../../specs/auto-graphics/scene-assets-and-material-import.md)）、单方向光硬阴影（[node3d-directional-light-and-shadow.md](../../specs/auto-graphics/node3d-directional-light-and-shadow.md)）、GGX Opaque PBR 与 1–4 方向光（[opaque-pbr-and-multi-light.md](../../specs/auto-graphics/opaque-pbr-and-multi-light.md)）、节点 TRS 动画过渡（[transform-clips-and-state-transitions.md](../../specs/auto-graphics/transform-clips-and-state-transitions.md)）以及基础相机、碰撞与程序化网格原型。
- **作者模型与三端闭环**：普通 Auto `node` / `view` / `view-2d` / `view-3d` / `model` / `on` 声明式模型已打通 ACE 共同前门与 **AV / AC / A2R** 三端执行（详见 [declarative-authoring-model.md](declarative-authoring-model.md)）。
- **Three.js 盘点基线**：`AG022` 已冻结 Three.js r187（commit `7e89746a687bb88271253698fa108b1dd59825d0`）共 621 项官方示例的能力与差距字典（[threejs-r187-coverage.md](../../../../age-examples/docs/design/threejs-r187-coverage.md)）。

### 1.2 核心裁定：Three.js/WebGPU 能力层 + AGE 轻量玩法骨架

面对近期强化 AGE 3D 能力的两种潜在参照——**重型 Godot 路线** vs **Three.js/WebGPU 路线**——本轮明确裁定：**近期以 Three.js/WebGPU 能力与表达层（类 React Three Fiber 声明式心智模型）为主干，叠加 AGE 既有的 Godot 式轻量游戏骨架，不走重型 Godot 一体化编辑器与重度 C++ 子系统路线。**

驱动该决策的三大核心依据：

1. **WebGPU / WGSL 底层同构，架构返工接近零**
   - Three.js 正加速转向 `WebGPURenderer` + WGSL/TSL，而 AGE 底层原生基于 Rust **`wgpu` + WGSL**。两者在 RenderPass、Pipeline、BindGroup、Storage/Uniform Buffer 与 Shader 语义上高度同构。
   - 在 `crates/autographics-prototype/src/render3d/` 上按 Three.js 图形能力维度（程序化几何、Instancing、多类型光源/环境/雾、材质与后处理、粒子与蒙皮、拾取与相机）做增量扩展，可直接复用现有 `wgpu` 设备生命周期、资源闭包与混合 UI 合成通道，无需重建渲染器。
   - 反观 Godot 路线，其核心护城河在于重型编辑器工程与全套 C++ 游戏子系统（Forward+ 聚类、复杂场景序列化、AnimationTree、NavigationServer 等），此前团队也已将 Godot/GDScript/TSCN 目标移出 ACE M2（见 [age-three-milestones-and-ace-m2.md](age-three-milestones-and-ace-m2.md)）。近期硬复制 Godot 会带来极高研发成本且偏离主线。

2. **精准契合「AI 生成 3D 游戏」趋势，与 AutoForge 形成闭环优势**
   - AI 生成 Three.js 3D 游戏爆发的核心在于 **Code-First（代码即场景）** 与 **声明式组件心智（R3F 风格）**：AI 不依赖手工拖拽重型场景和外部建模管线，仅靠程序化几何原语、材质/光照预设、简单状态机就能用几百行代码产出可玩、抓眼球的 3D 作品。
   - AGE 的 `node` / `view-3d` / `model` / `on` 天然就是 **Auto 语言版的强类型 R3F**。结合 [AutoForge 产品架构](../../../../auto-forge/docs/design/architecture.md)（`Agent 提案 → 共同 compile/verify → 隔离真实预览 → AV/AC/A2R 原生输出`），AGE 相比浏览器端 Three.js 具备三项差异化优势：
     - **强类型 + Schema 校验**：在编译与前门阶段拦截 AI 常见的字段拼写、类型越界与状态错误，降低运行时静默失败；
     - **原生性能与离线分发**：通过 AC / A2R 直接编译为原生 Rust / `wgpu` 独立可执行文件，突破浏览器沙箱与内存限制；
     - **UI / 2D / 3D 同源混排**：HUD、菜单、调试器直接使用 `view`（AutoUI）声明，消除 Canvas 与 DOM/CSS 胶水层的状态割裂。

3. **规避纯 Three.js 的游戏架构短板**
   - 纯 Three.js 只是渲染库，AI 编写稍复杂的游戏时容易把渲染循环、物理更新、输入状态和 UI 混成一团 `requestAnimationFrame` 意大利面代码。
   - AGE 已经吸收了 Godot 最具杠杆率的轻量运行时骨架：`node` 组件树与实例状态隔离、`msg`/`on` 强类型消息、固定逻辑步长 `Life.Tick(dt)` 与呈现步长 `Life.Frame(dt)` 分离、内置音频与触发器。因此 AGE 无需在“Godot 骨架”与“Three.js 渲染”间二选一，只需保留现有骨架并按需补齐轻量玩法服务（射线拾取、相机控制、集成 `rapier3d` 物理）。

---

## 2. 分层架构与模块归属

```mermaid
flowchart TD
  AUTH["Auto 声明式作者层<br/>node / view-3d / model / on + Vec3/Quat/Mat4 + 合理默认值"] --> FRONT["ACE 共同前门<br/>Schema / CST / 类型与唯一 verify"]
  FRONT --> EXEC["三端执行与编译<br/>AV 开发预览 / AC 字节码 / A2R 原生 Rust"]
  EXEC --> SERV["AGE 中立 3D 能力与玩法服务层<br/>几何原语与 Instancing · 光照/Sky/IBL/Fog · 透明/贴图/后处理<br/>Raycasting/相机控制 · 轻量物理 rapier3d · 粒子/蒙皮 · 3DGS splat3d"]
  SERV --> WGPU["既有 wgpu / WGSL 渲染器与资产闭包<br/>crates/autographics-prototype/src/{render3d,assets,renderer,core}"]
  WGPU --> OUT["混合 UI/2D/3D 宿主输出与预览"]
  EXAMPLES["age-examples 双轨复刻验证<br/>轨道 A: Three.js r187 官方示例 · 轨道 B: 社区 AI 3D 游戏"] --> FRONT
  FORGE["AutoForge R3 AI 创作提案"] --> AUTH
  OUT --> FORGE
```

### 2.1 既有 Owner 增量演进原则

严格延续既有代码归属，不另建第二套渲染器、场景格式或手工 Parser：

| 层次 | 现有主要 Owner | 后 M2 3D 增强职责 |
|---|---|---|
| 语言与数学标准库 | `auto-lang`（Schema / ACE / stdlib） | 暴露 `view-3d` 新增能力的类型化 Schema 槽位；补强 `Vec3`/`Quat`/`Mat4`/`lerp`/`clamp` 等 3D 数学原语与表达式支持 |
| 3D 渲染与资产引擎 | `auto-ui/crates/autographics-prototype/src/render3d/{pipeline,light,pbr,pbr.wgsl,camera,collision,anim,procedural}.rs`、`assets/{glb,textured,node_animation}.rs`、`renderer/` | 增量扩展程序化几何、GPU Instancing、点/聚光/半球光、Sky/IBL/Fog、法线/透明材质、HDR/ACES/Bloom 后处理、GPU 粒子、骨骼蒙皮及 3DGS 混合渲染（Compute GPU Radix Sort + 深度测试） |
| 3D 交互与物理服务 | `auto-ui/crates/autographics-prototype/src/render3d/`、`core/`、`autographics-auto-driver/`、`age-ace-session/` | 射线拾取（Raycasting）、Orbit/Follow/FirstPerson 相机辅助、基于 Rust `rapier3d` 的中立 3D 物理服务封装 |
| 复刻示例与独立 Oracle | `age-examples` | 承载 Three.js r187 官方示例复刻与开源社区 AI 生成 Three.js 3D 游戏复刻、素材许可档案与视觉/交互验收 |
| AI 创作闭环 | `auto-forge`（R3） | 消费新 3D 能力与数学原语，检验 AI 从零生成/迭代 3D 应用的真实体验与成功率 |

### 2.2 面向 AI 世界模型的混合 3D 渲染（Mesh + 3DGS）

* **生态与技术验证**：Three.js r187 已原生提供 `webgpu_gaussian_splat`（`GaussianSplat` / `SPLATLoader` / `SPZLoader`），World Labs 开源的 MIT 引擎 Spark（`sparkjsdev/spark`）进一步验证了 `SplatMesh` 与传统三角形 `Mesh` 共享深度缓冲混合渲染、Rust 侧 LoD Splat Tree 恒定渲染预算切片（`.spz` / `.rad`）以及动态可编程 Splat（Dyno）的工程可行性。
* **AGE 的原生优势与接入形式**：AGE 基于原生 Rust + `wgpu` Compute Shader，天然规避浏览器端 WASM 内存上限与 Worker 拷贝开销。未来在 `view-3d` 中引入与 `model3d` 同级的一等声明节点 **`splat3d`**，渲染管线采用 **“先绘制 Opaque PBR Mesh 写入深度缓冲 → 再执行 3DGS 深度测试混合（不写深度）”**，从而承接 **AI 世界模型生成的高写实 3DGS 空间舞台 + AGE 传统 Mesh 角色、物理碰撞代理、触发器与 UI HUD 叠加**。
* **排期约束**：3DGS 缺乏精确三角面拓扑，无法替代物理碰撞、骨骼动画与程序化拼装，因此 `splat3d` 安排在 **Wave 3（`W3-2` Compute 能力之后）** 落地，不抢占 Wave 1–2 传统 Mesh 根基。

---

## 3. 能力—示例双轨复刻与验收机制（核心要求）

为确保每一项 3D 能力不仅在引擎单元测试中“理论上可用”，而且能在**真实 Auto/AGE 作者语义下对齐 Three.js 表现力与 AI 可编程性**，建立 **“能力交付必配双轨示例复刻”** 机制：

### 3.1 两条互补复刻轨道

1. **轨道 A：Three.js 官方示例复刻（单能力 / 机制精准对齐）**
   - **锚定来源**：复用 `AG022` 冻结的 Three.js r187 目录（[threejs-r187-coverage.md](../../../../age-examples/docs/design/threejs-r187-coverage.md)，commit `7e89746a687bb88271253698fa108b1dd59825d0`）。
   - **执行规则**：每交付一个 3D 能力切片，必须同步在 `age-examples` 中完成至少 **1–3 个对应的 r187 官方示例复刻**（用正常 Auto `node`/`view-3d`/`model`/`on` 编写）。
   - **验收价值**：作为图形数学、着色响应、交互坐标与错误恢复的独立 Oracle，同时持续消化 r187 覆盖矩阵中的真实能力缺口。

2. **轨道 B：开源社区 AI 生成 Three.js 3D 游戏复刻（综合可玩性与 AI 表达力基准）**
   - **选取范围**：每一波（Wave）能力收尾前，从开源社区选取 1–2 个具有代表性的 AI 生成 Three.js 3D 小游戏或交互应用（例如跑酷躲避、低多边形赛车、体素建造、第一人称射击切片、物理推箱/塔防等）。
   - **执行规则**：用纯 Auto/AGE 完整复刻其核心玩法循环、画面氛围、相机/输入手感与 UI HUD，并作为后续 AutoForge（R3）的真实 AI Benchmark 基准用例。
   - **验收价值**：专门检验**“不靠重型美术管线，AI 仅用代码是否能丝滑写出有玩头、观感在线的 3D 游戏”**——直接暴露语言表达繁琐、数学函数缺失或引擎默认参数不合理的问题。

### 3.2 复刻守则

- **表现与机制等价，拒绝 JS 胶水兼容层**：复刻对齐的是视觉效果、几何/物理/光照机制和交互体验，源码必须采用地道的 Auto `node` + `view-3d` + `model` + `on` 声明式结构，不模拟 Three.js 命令式 JS/WebGL 对象模型。
- **许可与资产合规**：明确区分 Three.js MIT 源码许可与外部模型/HDR/贴图素材的第三方许可。轨道 B 优先选取 **MIT / Apache-2.0 / CC0** 开源社区项目，或仅复用公开玩法规则并配合**纯程序化几何 / 原创离线资产闭包**，严禁无许可搬运外部美术资产。
- **可观测独立 Oracle**：每个复刻示例均需附带可复现启动入口、关键帧/像素 ROI 或交互状态检查，以及异常输入/资源缺失的恢复边界。

---

## 4. 关键设计约束与防踩坑清单

1. **避免被 621 项全目录绑架进度**
   - [threejs-r187-coverage.md](../../../../age-examples/docs/design/threejs-r187-coverage.md) 中的 621 项（含 WebGL 历史遗留、DOM/CSS3D、WebXR、冷门实验特技）定位是**能力查漏字典**，不是机械刷完的 KPI。近期优先聚焦覆盖 80% AI 3D 游戏与交互场景的帕累托核心子集。
2. **同步补强 Auto 3D 数学与声明人体工学**
   - M2 阶段的 `UI100/101/102` 为确保早期验收边界，将部分位置/向量参数限制在固定字面量或受限表达。面向 AI 创作 3D 游戏时，必须同步推进 `Vec3`/`Quat`/`Mat4`/颜色与随机/噪声/插值函数，并为灯光、相机、材质提供**开箱即用的合理默认值**，让 AI 少写样板代码、提高首遍编译通过率。
3. **坚持既定 Profile 预算与 M1/M2 不回退纪律**
   - 新引入的几何数量、实例上限、光源数量、后处理 Pass、物理刚体数等，均须通过版本化 Profile（如 `age3d.*.v1`）明确准入域与超限拒绝行为，不静默抬高旧 Profile 限额，不破坏已交付的 M1 / M2 验收基线。
