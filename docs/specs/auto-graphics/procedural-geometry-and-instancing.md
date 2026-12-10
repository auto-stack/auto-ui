# AGE 程序化几何原语与 GPU 实例化渲染（`age3d.procedural-instancing.v1`）

`age3d.procedural-instancing.v1` 是 `view-3d` 的显式能力配置，为零外部 `.glb` 资产的程序化 3D 几何生成与单批 GPU 实例化渲染提供中立引擎合同与 AV 作者运行接口。既有 [AGE 静态场景资产与材质导入](scene-assets-and-material-import.md)、[AGE 不透明 PBR 与方向光灯表](opaque-pbr-and-multi-light.md) 以及 `MAX_INSTANCES = 512` 旧路径保持不变。

## 作者接口

- **程序化原语行 `primitive3d`**：`kind` 支持 `"box"`、`"sphere"`、`"cylinder"`、`"cone"`、`"capsule"`、`"plane"`、`"torus"` 7 种原语字面量，提供单位默认尺寸与合理默认分段，并支持可选覆盖参数（`width`、`height`、`depth`、`radius`、`radius_top`、`radius_bottom`、`tube`、`segments`、`width_segments`、`height_segments`、`radial_segments`、`cap_segments`、`tubular_segments`、`double_sided`）及 `position`、`rotation`（欧拉 XYZ）、`scale`、`color`（线性 RGB 三元组）。
- **GPU 实例化行 `instancedMesh`**：接收任意上述原语参数与 `double_sided`，并声明 `count: int`、可选 `time: float`、`transform: <fn(int, float) -> Mat4>` 以及可选 `color: (r, g, b)` 或 `<fn(int, float) -> Vec3>`。
- 全量原语参数、实例变换与颜色均经共同 Schema、共享 verify 与 AV 宿主准入校验后再发布 GPU 表面；非有限数值（`NaN`/`Inf`）、越界尺寸/分段/实例数或无效原语名在发布前具名拒绝，保留当前在屏画面与会话代数。

## 几何规范与 GPU 管线

- 7 种原语统一输出右手系逆时针（CCW）绕序三角形、单位外法线与 `[0, 1]` 范围 UV0（存于 `MeshVisual`，按 `spec` 与 `double_sided` 计算确定性 SHA-256 内容键 `source_sha256`）。保留原有 Squash 冻结的 `ground_mesh()` 与 `cylinder_mesh()` 行为不变。
- GPU 实例化着色器（`instancing.wgsl`）采用每实例 `80B` 存储缓冲（`model: mat4x4<f32>` 64B + `color: vec4<f32>` 16B，颜色按 `inst.color * vert_color` 相乘；原型侧生成白色基础网格以共享同形体缓存），并通过 3×3 伴随余因子矩阵转换非等比缩放法线。
- 相同几何内容键在同设备 `MeshStore` 中共享，动态帧（`advance` / `step` / `set_instanced_frame`）仅刷新实例存储缓冲，不触发网格顶点/索引重传；每批单次 `draw_indexed(0..index_count, 0, first..first + instance_count)`，并在 `Render3dStats` 暴露 `draw_calls` 与 `instances` 供宿主观测。

## 版本化预算与生命周期

- **预算上限**：单批 `MAX_INSTANCED_BATCH = 16_384`（`1..=16_384`）；单 Surface 活跃总实例 `MAX_SURFACE_INSTANCES = 65_536`；单原语分段数 `MAX_PRIMITIVE_SEGMENTS = 256`；颜色 alpha 限于 `[0, 1]`。
- **隔离与恢复**：沿用 staged 候选暂存语义——坏候选、非有限矩阵/ambient 或设备代次不匹配（device-epoch mismatch）只失败返回并保持原表面及渲染计数不动；`clear_instancing()` 释放实例化缓冲区（`instanced_buffer_bytes() == 0`）。

## 产品入口与验证边界

- 产品 CLI 为 `age-scene-player <项目目录> <输出.png> --instancing [--tick SECONDS|--step SECONDS|--send EVENT|--stats-json PATH]`，输出含 `draw_calls`、`instances` 与 `mesh_uploads` 指标；AC 与 A2R 三端对齐留待 Wave 1 收口门统一验证（当前 `--instancing` 下传 `--ac-*`/`--a2r-*` 返回 `instancing.backend-unsupported` 具名拒绝）。
- 自动化校验：原型侧 `autographics-prototype --test plan163_procedural_instancing`（覆盖 `V-PRIM-GEOM`、`V-INST-DRAW` 1024/4096 单批、`V-INST-DYN` 60 帧零网格重传、`V-ADMIT-LIFE` 拒绝恢复与 20 轮生命周期）与驱动侧 `autographics-auto-driver --test plan163_w1_1`（覆盖真实 `.at` 多模块编译 → AV → GPU 读写 → CLI 统计及 `plan100`/`plan101` 回归）。
