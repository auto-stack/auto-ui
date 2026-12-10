# AGE 多光源、程序化天空、分析 IBL 与雾效 GPU 管线（`age3d.lighting-env.v1`）

`age3d.lighting-env.v1` 在 W1-1 [`age3d.procedural-instancing.v1`](procedural-geometry-and-instancing.md) 之上扩展中立 3D GPU 渲染器与宿主会话，原生提供半球光、多方向光、带窗口衰减的点光源与聚光灯、Preetham 程序化天空盒、`Room`/`Sky`/`Studio` 分析程序化 IBL、线性/指数/高度雾以及动态相机视角。既有 [AGE 静态场景资产与材质导入](scene-assets-and-material-import.md)（`PLAN-100`）、[AGE 不透明 PBR 与方向光灯表](opaque-pbr-and-multi-light.md)（`PLAN-101`）及 W1-1 实例化管线保持零回归。

## Shader 与 GPU 管线（`LightingEnvGpu` + `MeshPipeline`）

- **实例化几何 + 多光源 PBR 着色器（`lighting_env.wgsl`）**：
  - 场景统一缓冲（`1664B`）携带 `vp`、`eye_pos`、`counts (dir, point, spot, hemi)`、半球光、IBL、雾效、天空太阳参数，以及硬上限数组 `dirs[4]`、`points[16]`、`spots[8]`；每实例存储缓冲从 `80B` 扩展为 `112B`（新增 `pbr.xy = (metallic, roughness)` 与 `emissive.rgb`）。
  - 光照模型实现 GGX 微表面 BRDF、Hemisphere irradiance 漫反射、Three.js 风格四次幂窗口距离衰减截断（`pow(clamp(1 - (d/distance)^4, 0, 1), 2) / max(pow(d, decay), 1e-4)`）、聚光灯内外锥角平滑滚降（含 `penumbra == 0.0` 防 `smoothstep` 退化保护）、无光时软环境保底、以及线性/平方指数/`height_min..height_max` 高度雾混色。
- **全屏程序化天空（`sky.wgsl`）**：
  - 按 `CompareFunction::LessEqual`、`depth_write_enabled: false` 与远平面 NDC `z = 1.0` 单三角形覆盖未被前景几何遮挡的背景像素，结合 `inv_vp` 反算视线射线计算 Preetham Rayleigh + Henyey-Greenstein Mie 太阳散射、色调映射与地平线雾融合。
- **管线挂载与变更指纹**：`MeshPipeline` 新增 `lighting_env` / `lighting_env_frame` / `lighting_env_revision` 与 `set_lighting_env_frame` / `clear_lighting_env` / `render_lighting_env(_with)`，`SurfaceRuntime` 的 `scene_fingerprint` 将 `lighting_env_revision` 纳入脏帧重绘依据，在 `instances.is_empty()` 分支中优先调度 `lighting_env_frame`（未设置时回落 `instanced_frame`）。

## 准入边界与生命周期

- 全部数据结构在 CPU 侧经 `admit()` 严格校验（`HemisphereLightDef`、`DirLightDef`、`PointLightDef`、`SpotLightDef`、`SkyDef`、`EnvLightDef`、`FogDef`、`InstancedLitItem`、`InstancedLitBatch`、`LightingEnvFrame`）：拒绝 `NaN`/`Inf`、超预算灯数（Dir > 4 / Point > 16 / Spot > 8）、非法枚举、退化方向/聚光靶点、超界张角与倒置 `near >= far` / `height_min >= height_max`。
- `MeshPipeline` 严格核验设备代次（`device_ordinal`）并保证拒绝无效帧时维持上一有效帧画面；`clear_lighting_env()` 释放管线与缓冲（`lighting_env_buffer_bytes() == 0`）并递增修订号驱动重绘；所有新增运行路径零 `.unwrap()`。

## 宿主会话、CLI 与验证矩阵

- **宿主与 CLI**：`age-ace-session` 新增 `AgeSession::open_lighting_env_modules` 授权 `CAP_AGE3D_PROCEDURAL_INSTANCING` + `CAP_AGE3D_LIGHTING_ENV`；`autographics-auto-driver` 新增 `LightingEnvSession`（支持 `send`/`advance`/`step`/`stage_update`/`publish_update`/`close` 与 `camera3d` 视角同步更新），`age-scene-player` 接入 `--lighting-env`（同时传 `--ac-*` / `--a2r-*` 时按 `lighting-env.backend-unsupported` 具名拒绝）。
- **自动化验证**：
  - 原型层 `autographics-prototype --test plan164_lighting_env`：覆盖 `V-HEMI-DIR` 与 CPU 参考精度对比（`<= 3/255`）及零光负控、`V-POINT-SPOT` 衰减与硬边聚光、`V-SKY-IBL` Preetham 日落渐变与 3 类 IBL 金属度粗糙度对比、`V-FOG-HEIGHT` 线性/指数/高度雾，以及 `V-ADMIT-LIFE` 20 轮缩放清零生命周期。
  - 驱动层 `autographics-auto-driver --test plan164_w1_2`：覆盖 `.at` 多灯/天空/IBL/雾/相机/实例化 PBR 全套渲染、`on <Msg>` 响应式状态变更、`advance` 零网格重传、实时热更新，与 `age-scene-player --lighting-env` CLI；并附带 `plan163`、`plan100`、`plan101` 全套回归。
