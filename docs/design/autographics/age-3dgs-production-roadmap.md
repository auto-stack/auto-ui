# AGE 3DGS 生产级增强路线图（Route B：大规模 3D Gaussian Splatting 与混合漫游）

> **2026-12-12 · target-state r1（已记录规划，暂缓立项；优先执行路线 A 旗舰 Demo 可玩化攻坚）**。本设计承接 Wave 3 `W3-4`（[PLAN-189](../../plans/archive/189-age-w3-4-gaussian-splatting.md) / [age-examples/PLAN-047](../../../../age-examples/docs/plans/archived/047-age-w3-4-threejs-gaussian-splat-example.md)）交付的 `splat3d` 首版原型，规划如何从“技术验证切片”演进为支持百万级点数、流式 LoD、与物理/PBR Mesh 深度融合的生产级 3DGS 引擎路线。依据优先级决策：**待路线 A（[AGE 3D 旗舰示例可玩化攻坚路线图](age-3d-flagship-playability-overhaul.md)）完成关键里程碑并收敛后，再为本路线分配正式 Plan 编号并启动实施**（或由用户显式提前激活）。

---

## 1. 当前 W3-4 基线与实测差距

截至 Wave 3 收官（`PLAN-189` / `PLAN-190` 归档），`autographics-prototype` 已具备以下 `splat3d` 能力底座：

- **渲染管线**（[splat.rs](../../../crates/autographics-prototype/src/render3d/splat.rs) + `splat_project.wgsl` / `splat_sort.wgsl` / `splat_draw.wgsl`）：Compute 视锥裁剪与 2D 协方差投影、4-pass 4-bit GPU Radix Sort、以及与 PBR Mesh 共享深度的实例化椭圆绘制（严守 `wgpu::Limits::downlevel_defaults()`）。
- **资产加载**（[splat_loader.rs](../../../crates/autographics-prototype/src/render3d/splat_loader.rs)）：支持 `.splat` / `.ply` / `.spz` 解析及程序化预设云（`Bonsai` / `Garden` / `Ring` / `Sculpture`），`RawSplat`（64 字节）上传，单云上限 `MAX_SPLATS = 524_288`。
- **当前展示切片**（[splat_museum_hybrid](../../../../age-examples/showcases/ai-3d-games/splat_museum_hybrid/src/main.at)）：82 行静态 `orbit` 相机场景，渲染 32,768 个程序化 `"sculpture"` 测试 splat 搭配大理石基座、遮挡柱、折射玻璃展柜与晶体动画。

与**生产级 3DGS 应用与可漫游场景**相比，当前存在四个实质差距：

1. **规模与排序性能天花板**：当前仅 4-pass（16-bit depth key）单块级排序结构与固定上限 `MAX_SPLATS = 524_288`，缺乏跨工作组前缀和归约、屏幕像素覆盖率裁剪（Screen-Size / Alpha Culling）与多 Splat 云联合排序，实测百万级真实扫描场景会面临显存与排序瓶颈。
2. **视角相关性（SH 1–3）与压缩流式缺失**：虽然 `SplatSpec` 声明了 `sh_degree: u8`（`0..=3`），但 `RawSplat` 仅携带线性基色（SH-DC / 0 阶），尚未在 Compute 投影阶段完整计算 1–3 阶球谐函数视角高光；也尚未引入 Spark 2.0 风格的 Rust **LoD Splat Tree（`.rad`）** 分块流式加载与恒定显存预算调度。
3. **3DGS × Mesh 混合真实感不足**：目前仅做简单 `depth_test` 深度比较，缺乏混合透明排序边界处理、3DGS 对场景方向光阴影/环境光的近似响应（Lighting / Shadow Receiving）、以及针对真实扫描空间第一人称行走的 **Proxy Collider（代理碰撞体）** 自动绑定或射线拾取支持。
4. **旗舰切片尚不可玩**：`splat_museum_hybrid` 目前没有真实扫描 `.ply`/`.spz` 资产、没有第一人称漫游/碰撞/导览交互、`game.json` 与独立 `.exe` 尚未接入。

---

## 2. 三阶段生产演进路线（GS-1 → GS-2 → GS-3）

| 阶段 | 核心目标 | 关键技术交付与引擎能力增量 | 目标量化指标 / 验收门 |
| :--- | :--- | :--- | :--- |
| **GS-1**<br>GPU 大规模排序与剔除管线 | 打通 30 万～100 万+ 真实 Splat 的稳定 60fps 渲染 | • 多工作组 GPU Radix Sort（Device-wide Prefix Sum / Blelloch Reduce-Then-Scan，保持 `<= 4` storage buffers `downlevel` 兼容）<br>• 视锥剔除 + 亚像素/低不透明度早期剔除 + 24/32-bit 深度 Key 精度提升<br>• 多 `splat3d` 实例全局或分层深度混合排序 | • 单场景 500k–1M splats 实机 >= 60fps（Windows `wgpu`）<br>• 严格无可见排序闪烁（Popping）<br>• `AV / AC / A2R` 三端一致且显存受控 |
| **GS-2**<br>完整 SH、`.spz` 与 `.rad` LoD 流式加载 | 从“全量常驻内存”转向“恒定预算大场景流式渲染” | • `.ply` / `.spz` 完整 1–3 阶球谐（SH）解码与按需/压缩 GPU Buffer 布局（`f16` / 打包协方差与 SH 系数）<br>• **Rust LoD Splat Tree（`.rad`）**：离线预构建八叉树/层次简化树 + 后台异步分块流式加载/LRU 卸载<br>• 恒定 Splat 绘制预算（如每帧上限 `250k` 活跃渲染点，视距自适应降级） | • 支持真实户外/室内扫描 `.ply` / `.spz` / `.rad` 资产零报错加载<br>• 视角变化下的高光反射与金属质感随视角正确变化<br>• 内存/VRAM 占用封顶于配置预算 |
| **GS-3**<br>混合交互、代理碰撞与旗舰漫游切片 | 让真实 3DGS 扫描空间变成“可走进、可交互、可放道具”的场景 | • **3DGS × Mesh 精确融合**：Mesh 深度预通（Depth Pre-pass）+ 可选近似阴影投射/接收（Shadow Modulation）+ 半透明玻璃/特效与 Splat 正确混合<br>• **Proxy Collider 代理碰撞 & Raycast**：为 `splat3d` 空间挂载低多边形不可见 `rapier3d` 碰撞壳与导览热点传感器（Sensor / Raycast）<br>• 全面重做 `splat_museum_hybrid`：使用合规 CC0/自采真实 `.ply`/`.spz` 馆藏扫描件，改为“第一人称 + 轨道切换”可漫游交互展览馆，输出独立 `.exe` + 导览 HUD | • 玩家可第一人称走入真实 3DGS 展厅，不穿墙、不穿地、与透明玻璃/动态 Mesh/交互面板实时互动<br>• 可双击运行 `splat-museum-hybrid.exe`，含导览 UI 与操作回归脚本 |

---

## 3. 立项触发与依赖约定

1. **当前状态**：本路线已完成架构摸底与阶段划分，**暂不分配 `auto-ui` / `age-examples` 新 Plan 号**。
2. **启动条件**：待路线 A（[AGE 3D 旗舰示例可玩化攻坚路线图](age-3d-flagship-playability-overhaul.md)）完成阶段性攻坚（或用户明确下达“启动 3DGS 路线”指令）后，按 `GS-1 → GS-2 → GS-3` 顺序在 `auto-ui` 与 `age-examples` 分别分配协同 Plan 并沿 `worktree + 独立复审` 规范推进。
3. **合规资产前提**：`GS-2` 与 `GS-3` 引入的真实 `.ply`/`.spz`/`.rad` 扫描场景必须全部登记至 `age-examples/licenses/` 并附可复现下载或程序化生成脚本，严禁联网运行时拉取。
