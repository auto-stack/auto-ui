# AGE W3-1 大规模场景性能与渲染规范（`age3d.large-scene-perf.v1`）

**状态**：candidate（`PLAN-186`）  
**能力键**：`CAP_AGE3D_LARGE_SCENE_PERF = "age3d.large-scene-perf.v1"`

---

## 1. 声明元件与预算边界

| 元件 | 核心属性 | 硬性预算 | 拒止诊断 |
|---|---|---|---|
| `batchedMesh3d` | `kind`, `count`, `spread`, `scale`, `lod_distances: [d0, d1]`, `frustum_culling`, `use_lod`, `use_bvh`, `pickable`, `seed`, `color`, `metallic`, `roughness`, `position` | `count in [1, 32_768]`；`0 < d0 < d1` | `source.age.large-scene-value` / `LightingEnvError::Budget` |
| `terrain3d` | `width`, `depth`, `segments_x`, `segments_z`, `height_scale`, `noise_freq`, `octaves`, `seed`, `position`, `color_low`, `color_high`, `roughness`, `metallic`, `pickable` | `segments_x, segments_z in [2, 256]`；`octaves in [1, 8]` | `source.age.large-scene-value` / `LightingEnvError::Budget` |
| `voxelChunk3d` | `dim_x`, `dim_y`, `dim_z`, `voxel_size`, `position`, `preset`, `greedy`, `ao_strength`, `seed`, `pickable` | `dim_* in [1, 32]`；总格数 `<= 32_768`；`ao_strength in [0, 1]` | `source.age.large-scene-value` / `LightingEnvError::Budget` |
| `clusteredLights3d` | `count`, `radius`, `energy`, `decay`, `spread_x`, `spread_y`, `spread_z`, `height_min`, `height_max`, `orbit_speed`, `seed` | `count in [1, 256]`；`height_max >= height_min` | `source.age.large-scene-value` / `LightingEnvError::Budget` |

所有 4 类元件在缺少 `CAP_AGE3D_LARGE_SCENE_PERF` 时均在共同前门以 `source.age.large-scene-capability` 具名拒止。

---

## 2. 运行时与 GPU 约束

1. **视锥剔除 + 3 级 LOD + 实例 BVH**：
   - 使用 Gribb-Hartmann 从 `wgpu` 投影矩阵（`z in [0, 1]`）提取 6 平面视锥；按相机距离分配 LOD0/LOD1/LOD2 桶并按每批 `<= 16_384` 实例合批提交；
   - `InstanceBvh` 使用最长轴中位数切分构建二元 AABB BVH，加速 `ScreenRay` 求交，保持与暴力求交相同的 `instance_id`。
2. **高度图地形（`TerrainMesh`）**：
   - 确定性多倍频 fBm + Ridge 合成高度场与有限差分法线；通过 2D 网格 DDA 遍历与三角形 Möller–Trumbore 完成精确表面拾取。
3. **体素块（`VoxelChunk`）**：
   - 按 6 轴向切片执行 Greedy Meshing（相同方块 ID 且四角 AO 元组完全一致时合并矩形面），并按 3 邻域遮挡计算每顶点 Voxel AO 与各向异性对角线翻转；
   - `SetVoxel` 变更后重算内容 SHA-256 与网格并增量上传，通过 3D Amanatides-Woo DDA 实现块级精确拾取。
4. **Clustered 点光源（`16 × 8 × 8`）**：
   - 保持 `wgpu::Limits::downlevel_defaults()` 下每着色器阶段 storage buffer `<= 4` 限制（Vertex=3, Fragment=2：`@group(0) @binding(4)` `clustered_lights` 与 `@binding(5)` `cluster_grid`）；
   - 当 `clustered_lights` 为空（`cluster_grid[3] == 0u`）时片元着色器直接跳过分箱循环，确保 Wave 1 / Wave 2 画面逐比特无退化。

---

## 3. 命令与观测契约

`LargeSceneCommand`（JSON `#[serde(tag = "command")]`）：
- `SetVoxel { id, x, y, z, block }`
- `ToggleCulling { id, enabled }`
- `ToggleLod { id, enabled }`
- `SetLightCount { id, count }`

越界坐标、未知节点 ID 或超限光源数量均返回错误并回滚保留上一帧合法状态与画面。
