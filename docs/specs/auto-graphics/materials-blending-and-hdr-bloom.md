# AGE 完备 PBR 贴图、透明混合与 HDR Bloom 管线（`age3d.materials-postfx.v1`）

`age3d.materials-postfx.v1` 在 W1-1 [`procedural-geometry-and-instancing.md`](procedural-geometry-and-instancing.md) 与 W1-2 [`lighting-sky-ibl-and-fog.md`](lighting-sky-ibl-and-fog.md) 之上扩展中立 3D GPU 渲染器与宿主会话，新增全套 PBR 材质贴图（`albedo_map`、`normal_map`、`roughness_map`、`metallic_map`、`emissive_map` + `normal_scale`）、透明度与混合模式（`Normal` / `Additive` / `Multiply`）按距离后向排序渲染，以及 `Rgba16Float` HDR 离屏目标 + 4 级 Bloom 辉光链与 5 种 ToneMapping 合成。既有 `PLAN-100`、`PLAN-101` 与 W1-1 / W1-2 渲染路径保持零回归。

## Shader 与 GPU 管线（`LightingEnvGpu` + `PostFxGpu`）

- **UV0 网格上传与 PBR 贴图绑定（`pipeline.rs` + `lighting_env.wgsl`）**：
  - `MeshStore::get_or_upload_scene_with_uv` 以 `(sha256, "{mesh}#uv")` 键按需上传 `48B` 含 UV0 顶点格式（`position + normal + color + uv0`）；旧 `get_or_upload_scene` 保持 `40B` 无 UV 快速路径不变。
  - `lighting_env.wgsl` 在 `@group(2)` 绑定 5 张材质纹理（`mat_albedo` / `mat_normal` / `mat_roughness` / `mat_metallic` / `mat_emissive`）与共用过滤采样器 `mat_sampler`（`@group(1)` 通过零绑定空布局保持 W1-2 `@group(0/1)` 布局连续性）。
  - `perturb_normal` 基于 `dpdx`/`dpdy` 2x2 UV 雅可比逆正交投影构建手性无关的切线空间 `{T, B, N}`（免疫 WebGPU 与 OpenGL 屏幕 Y 轴手性差异），结合 `normal_scale` 扰动法线后进入统一 GGX + IBL `shade_lit`。
- **透明通道与混合排序（`lighting_env.rs`）**：
  - 支持 `BlendMode::{Opaque, Normal, Additive, Multiply}` 与 `transparent: bool`。
  - Opaque 批先绘制并写入深度；混合/半透明实例关闭深度写入并按视点距离平方从远到近（back-to-front）稳定排序绘制；`Multiply` 在着色器中按表面 alpha 与 `1.0` 混合目标调制。
- **HDR 离屏、Bloom 与色调映射（`postfx.rs` + `postfx.wgsl`）**：
  - 启用 `PostFxDef` 时主几何与程序化天空均先渲染至 `Rgba16Float` HDR 离屏纹理（`hdr_sky_pipeline` 懒构建），再执行阈值软膝盖提取 `fs_prefilter`、4 级 `13-tap` 降采样、叠加混合 `9-tap` 升采样以及 `fs_composite`（支持 `none` / `linear` / `reinhard` / `aces` / `agx` 与 `exposure` 缩放）。
  - 未配置 `postfx3d` 时完全沿用 W1-2 直接呈现快速路径。

## 准入边界与生命周期

- `MaterialImage::admit` / `from_png_bytes` 严格限制尺寸（`1..=2048`）与 RGBA8 长度并计算 SHA-256 缓存键（`albedo`/`emissive` 为 `Rgba8UnormSrgb`，`normal`/`roughness`/`metallic` 为 `Rgba8Unorm`）；`BlendMode::parse`、`ToneMapping::parse`、`InstancedLitItem::with_normal_scale`（`0.0..=4.0`）、`PostFxDef::admit`（有限域与值域校验）全部在 CPU 准入拦截。
- `LightingEnvSession::mount_materials_postfx` 在宿主侧经 `load_material_image` 规范化路径（`fs::canonicalize` + `starts_with` 校验），拒绝空路径、绝对路径、盘符前缀及 `..` / 符号链接逃逸并具名报 `materials-postfx.path-escape`（无根目录报 `materials-postfx.no-root`）。
- 全部新增/修改运行代码零 `.unwrap()` / `.expect()`，零编译告警；`clear_lighting_env()` 同步清理 `material_bgs` 与 `postfx` 资源并归零 `lighting_env_buffer_bytes()`。

## 宿主会话、CLI 与验证矩阵

- **宿主与 CLI**：`age-ace-session` 新增 `AgeSession::open_materials_postfx_modules` 授权 `CAP_AGE3D_PROCEDURAL_INSTANCING` + `CAP_AGE3D_LIGHTING_ENV` + `CAP_AGE3D_MATERIALS_POSTFX`；`autographics-auto-driver` 扩展 `LightingEnvSession::mount_materials_postfx` 与 `age-scene-player --postfx`（同时传 `--ac-*` / `--a2r-*` 按 `postfx.backend-unsupported` 具名拒绝）。
- **自动化验证**：
  - 原型层 `autographics-prototype --test plan165_materials_postfx`：覆盖 `V-NORMAL-MAP`（+X/-X 切线扰动与 5 贴图）、`V-BLEND-SORT`（输入序无关后向排序一致摘要 + `Normal`/`Additive`/`Multiply`）、`V-TONEMAP`（5 种色调映射与曝光对比）、`V-BLOOM`（高能自发光立方体辉光外溢与关闭对照）及 `V-ADMIT-LIFE` 20 轮生命周期。
  - 驱动层 `autographics-auto-driver --test plan165_w1_3`：覆盖真实 PNG 贴图端到端渲染、`on DisableBloom` 响应更新、路径穿越逃逸负控与 `age-scene-player --postfx` CLI；并附带 `plan164`、`plan163`、`plan100`、`plan101` 全套回归。
