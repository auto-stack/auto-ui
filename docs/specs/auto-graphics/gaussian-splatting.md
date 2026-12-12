# AGE W3-4 Spec: 3D Gaussian Splatting (`age3d.gaussian-splat.v1`)

- **Upstream Plans**: `auto-ui/PLAN-189`, `age-examples/PLAN-047`
- **Capability Token**: `age3d.gaussian-splat.v1`

## 1. Schema & Budgets (`ace-core` / `ace-av`)

| Element | Key Attributes | Budget / Constraints |
| --- | --- | --- |
| `splat3d` | `source`, `preset` (`bonsai`/`garden`/`ring`/`sculpture`), `count`, `position`, `rotation`, `scale`, `splat_scale`, `opacity_scale`, `sh_degree`, `sort_mode` (`gpu_radix`/`none`), `depth_test`, `seed` | `count in [1, 524_288]`; `scale in (0, 256]`; `splat_scale in [0.01, 32.0]`; `opacity_scale in [0, 4]`; `sh_degree in [0, 3]` |

AV command protocol (`SplatCommand`): `SetSplatParams` (`splat_scale`, `opacity_scale`, `sort_mode`, `depth_test`), `SetSplatPose` (`position`, `rotation`, `scale`).

## 2. Asset Parsers & Procedural Cloud (`agp/render3d/splat_loader.rs`)

1. **`.splat`**: 32-byte binary Antimatter15 records (`pos: [f32; 3]`, `scale: [f32; 3]`, `rgba: [u8; 4]`, `rot_wxyz: [u8; 4]`), validated for non-zero size, multiple-of-32 framing, finite values, and `<= 524_288`.
2. **`.ply`**: ASCII 1.0 & `binary_little_endian 1.0` headers + vertex records (`x/y/z`, `f_dc_0..2` or `red/green/blue`, `opacity` logit -> sigmoid, `scale_0..2` log-scale -> exp, `rot_0..3`), rejecting truncated bodies or missing properties.
3. **`.spz`**: Niantic `NGSP` v1..v3 fixed-point quantized positions (`i24 x 3`), alpha, color, log-scale, and 3-component packed quaternion, rejecting bad magic or truncated payloads.
4. **Procedural generator**: Deterministic `generate_procedural_cloud(preset, count, seed)` producing oriented anisotropic 3D Gaussians for `Bonsai`, `Garden`, `Ring`, and `Sculpture`.

## 3. Compute + GPU Radix Sort + Shared-Depth Draw (`agp/render3d/splat.{rs,wgsl}`)

Within `wgpu::Limits::downlevel_defaults()` (`<= 4` storage buffers per stage):
1. **`splat_project.wgsl` (`cs_project`)**: Frustum culling, world model transform, exact pixel-space EWA Jacobian from `view_proj` rows (supporting both perspective and orthographic cameras), 2D covariance inverse conic & 3-sigma quad radius, and 16-bit inverted NDC depth keys (`3` storage buffers).
2. **`splat_sort.wgsl`**: 4-pass 4-bit LSD GPU Radix Sort (`shift = 0, 4, 8, 12`) with `cs_histogram` (`2` storage buffers), `cs_prefix_sum` (`2` storage buffers), and deterministic workgroup-local stable rank `cs_scatter` (`4` storage buffers) ping-ponging `pairs_a <-> pairs_b`. Skipped when `sort_mode == "none"`.
3. **`splat_draw.wgsl`**: Instanced 6-vertex quad expansion (`2` vertex storage buffers, `0` fragment storage buffers), EWA quadratic attenuation (`discard` when `alpha < 1/255`), `ALPHA_BLENDING`, and shared `Depth32Float` depth test (`CompareFunction::LessEqual`, `depth_write_enabled: false` when `depth_test: true`; `CompareFunction::Always` when `depth_test: false`) in the `LoadOp::Load` pass after opaque meshes.
