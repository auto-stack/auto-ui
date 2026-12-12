# AGE W3-3 Spec: NavMesh Pathfinding, Procedural IK, Keyframe/Morph, Physical Transmission & SSAO/DOF (`age3d.advanced-sim-render.v1`)

- **Upstream Plans**: `auto-ui/PLAN-188`, `age-examples/PLAN-046`
- **Capability Token**: `age3d.advanced-sim-render.v1`

## 1. Schema & Budgets (`ace-core` / `ace-av`)

| Element | Key Attributes | Budget / Constraints |
| --- | --- | --- |
| `navMesh3d` | `width`, `depth`, `cell_size`, `agent_radius`, `preset` (`arena`/`maze`/`courtyard`/`custom`), `obstacles`, `seed` | `grid_cells <= 16_384` |
| `navAgent3d` | `navmesh`, `start`, `goal`, `speed`, `radius`, `color` | Finite vectors; references a valid `navMesh3d` |
| `ikChain3d` | `solver` (`two_bone`/`ccd`), `root`, `target`, `pole`, `lengths`, `max_iterations`, `tolerance`, `follow_agent`, `orbit_speed`, `color` | `2 <= lengths.len() <= 16` (`two_bone` requires `2`) |
| `keyframeRig3d` | `preset` (`clockwork`/`diorama`/`crystal`), `position`, `scale`, `duration`, `speed`, `morph_weight`, `playing` | Finite timing & `morph_weight in [0.0, 1.0]` |
| `transmissionMaterial3d` | `kind`, `position`, `scale`, `rotation`, `ior`, `transmission`, `thickness`, `roughness`, `dispersion`, `attenuation_color`, `color`, `double_sided` | `<= 32` surfaces per component; `ior in [1.0, 2.5]` |
| `postfxAdvanced3d` | `ssao_enabled`, `ssao_radius`, `ssao_intensity`, `dof_enabled`, `dof_focus_distance`, `dof_focus_range`, `dof_bokeh_radius` | Non-negative bounded radii & intensities |

AV command protocol (`AdvancedSimCommand`): `SetNavGoal`, `SetIkTarget`, `SetTransmissionParams`, `SetPostFxAdvanced`, `SetKeyframeMorph`.

## 2. Runtime & Shader Contracts (`agp`)

1. **`render3d/navmesh.rs`**: Agent-radius-inflated occupancy grid, 8-connected A* search with diagonal corner clearance, and line-of-sight string pulling.
2. **`render3d/ik.rs`**: Analytical two-bone law-of-cosines solver + clamped-reach & pole vector, plus iterative CCD solver preserving root anchor & bone lengths.
3. **`render3d/keyframe_anim.rs`**: Cubic Hermite scalar tracks driving multi-part transforms alongside CPU-evaluated vertex morph targets uploaded via versioned `ModelData` keys.
4. **`render3d/transmission.{rs,wgsl}`**: Forces HDR rendering (`PostFxDef::passthrough` if no `postfx3d` was set), copies the opaque + sky HDR framebuffer into a `TEXTURE_BINDING` backdrop prior to drawing transmissive meshes, and evaluates Schlick Fresnel, screen-space normal refraction, RGB chromatic dispersion, roughness multi-tap filtering, and Beer-Lambert thickness absorption (`0` storage buffers).
5. **`render3d/postfx.{rs,wgsl}`**: Enlarges uniform slot to 64 bytes and adds `scene_depth: texture_depth_2d` at binding 4; skips SSAO/DOF sampling completely when both flags are false so legacy W1/W2/W3-1/W3-2 outputs remain bit-identical.
