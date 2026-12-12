# AGE W3-2 Spec: Compute Particles & Controlled Custom WGSL Materials (`age3d.compute-custom-wgsl.v1`)

- **Upstream Plans**: `auto-ui/PLAN-187`, `age-examples/PLAN-045`
- **Capability Token**: `age3d.compute-custom-wgsl.v1`

## 1. Schema & Budgets (`ace-core` / `ace-av`)

| Element | Key Attributes | Budget / Constraints |
| --- | --- | --- |
| `computeParticles3d` | `count`, `mode` (`points` / `soft_quads`), `position`, `spread`, `particle_size`, `speed`, `curl_strength`, `soft_depth_range`, `color_a`, `color_b`, `alpha`, `blending`, `playing`, `seed` | `1 <= count <= 1_048_576`, `spread > 0`, `particle_size in [0.002, 16.0]`, `soft_depth_range >= 0` |
| `customMaterial3d` | `kind`, `position`, `scale`, `rotation`, `preset` (`custom` / `toon` / `water` / `hologram`), `wgsl_fragment`, `color`, `u0..u3`, `transparent`, `double_sided` | `wgsl_fragment.len() <= 16_384` bytes; finite transforms & uniforms |

AV command protocol (`ComputeShaderCommand`): `SetParticleCount`, `SetParticleSoftRange`, `SetCustomWgsl`, `SetCustomUniforms`.

## 2. GPU Runtime & `downlevel_defaults()` Constraints (`agp`)

1. **Compute Particles (`render3d/compute_particles.{rs,wgsl}`)**:
   - Compute pass uses 1 `uniform` + 1 `read_write` storage buffer (`ComputeParticle` = 32B/particle, max 32 MiB <= 128 MiB limit) across `cs_init` and `cs_step` (workgroup 64).
   - Draw pass binds 1 `read` storage buffer in VERTEX and `scene_depth: texture_depth_2d` in FRAGMENT (`0` storage buffers in Fragment), safely within the `4` storage-buffers-per-stage `downlevel_defaults()` limit.
   - `MeshPipeline` allocates depth textures with `RENDER_ATTACHMENT | COPY_SRC`; `LightingEnvGpu::render` copies opaque depth after opaque/sky draws into a `COPY_DST | TEXTURE_BINDING` `Depth32Float` copy texture prior to resuming the transparent & soft-particle render pass.
   - Fragment linearizes `scene_depth` vs fragment depth for both Perspective and Orthographic projections and computes `soft_fade = clamp((scene_z - frag_z) / soft_depth_range, 0.0, 1.0)`.

2. **Controlled Custom WGSL (`render3d/custom_material.rs`)**:
   - Author fragments execute inside `eval_custom_fragment(in: CustomVarying)` with `time`, `eye_pos`, `base_color`, `light_dir`, `u0..u3`, and helper `safe_norm` in scope (`0` storage buffers).
   - Built-in presets: `toon` (3-band cel + rim), `water` (vertex ripple + Fresnel specular), `hologram` (scanline + Fresnel alpha), `custom`.
   - Shader compilation and pipeline creation are guarded by `device.push_error_scope(ErrorFilter::Validation)` / `pop_error_scope_blocking`. Validation failure retains the last valid pipeline (or falls back to `toon` on first build), sets `compile_ok = false`, `fallback_active = true`, increments `compile_errors`, and records `last_error` without panic or blanking.
