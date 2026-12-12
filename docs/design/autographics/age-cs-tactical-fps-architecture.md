# AGE 3D Counter-Strike Tactical FPS Architecture

## 1. Open-Source Counter-Strike Research Summary

This architecture adapts core mechanics from classic open-source GoldSrc/Source Counter-Strike implementations (`ReHLDS` / `Regamedll` `pmove.c`, `Xash3D FWGS`, `de_dust2` spatial geometry, and `aim_botz` training range design) onto the AGE `wgpu` + `rapier3d` + `iced` runtime.

### 1.1 Movement & Stance Physics (`pmove.c` Alignment)
- **Weapon Weight Speed Scaling**:
  - Tactical Knife: `1.00x` (~250 u/s equivalent)
  - Desert Eagle: `0.92x`
  - AK-47 / M4 Rifle: `0.86x`
  - AWP Sniper: `0.78x` (unscoped), `0.46x` (scoped)
  - Walk (`Shift`): `0.52x` with reduced movement inaccuracy
  - Crouch (`Ctrl` / `C`): `0.38x` speed, smooth eye-height drop (`-0.38m`), reduced recoil (`0.62x`) and spread (`0.56x`)
- **Jump & Crouch-Jump**:
  - `Space` triggers vertical impulse via `CharacterController`; holding `Ctrl`/`C` while airborne enters `crouch_jump` state for elevated clearance and compact silhouette.
  - Grounded state is queried directly from Rapier `character_grounded()`.
- **360° Turning & Quick 180° Tactical Snap-Turn (`X`)**:
  - Unconstrained 360° yaw + ±82° pitch mouse look.
  - Pressing `X` triggers a smooth `0.18s` `π` radian (`180°`) snap-turn through the camera look pipeline.
- **Wall-Hug Cover (`F` + Proximity Detection) & Corner Peek/Lean (`Q`/`E`)**:
  - Four chest-height horizontal physics raycasts (`left`, `right`, `front`, `back`, `1.05m` reach) continuously detect adjacent walls.
  - Near a wall, the player gains Tactical Wall Brace (`0.84x` recoil). Pressing `F` (when no weapon pickup is within grab range) toggles explicit Wall-Hug (`0.72x` recoil, extended `0.60m` peek reach).
  - Holding `Q` / `E` shifts the camera laterally (`±0.50m` normal, `±0.60m` wall-hugging) with wall-collision raycast clamping (`0.22m` clearance) and a `±7.5°` (`0.13 rad`) tactical roll tilt.

### 1.2 Weapon, Ballistics & Utility Systems
- **Inventory & Drop/Pickup (`G` / `F`)**:
  - 4 primary slots (`[1]` AK-47, `[2]` AWP, `[3]` Deagle, `[4]` Tactical Knife) plus `[5]`/`[H]` HE Frag Grenade.
  - `[G]` drops the active firearm (cannot drop knife) into the 3D world with forward velocity and bounce; `[F]` picks up or swaps with a nearby dropped weapon (`2.8m` reach), and walking over an unowned weapon (`1.35m`) auto-picks it up. Eliminated Terrorists drop their AK-47s on death.
- **Animated Reload (`R`)**:
  - Transfers rounds from per-slot `reserve_ammo` (`[90, 20, 35, 0]`, infinite in Shooting Range).
  - 3-phase 3D viewmodel animation (mag eject tilt → mag insert impulse → bolt rack) paired with HUD reload progress bar.
- **ADS Iron-Sight (`RMB` Rifle/Pistol) & 2-Stage Optic (`RMB` AWP)**:
  - Rifle/Pistol ADS smoothly narrows FOV (`72° → 54°` AK-47, `72° → 58°` Deagle), centers the 3D viewmodel, reduces mouse sensitivity (`0.72x`), and tightens inaccuracy (`0.58x`).
  - AWP cycles `2.2x` (`32°` FOV) → `4.2x` (`16°` FOV) → unscoped, hides the 3D viewmodel, and renders the optic reticle overlay.
- **1P / 3P Camera Toggle (`V`)**:
  - `1P`: Renders active PBR weapon GLB in camera view-space (`view_space_poses`) and hides 3P body (`ct-police.glb`).
  - `3P`: Positions an over-the-shoulder spring-arm camera (`dist = 3.1m`, `offset = (0.52, 0.28, 0.0)`) clamped against scene geometry via physics raycast, reveals the articulated CT Police avatar + held 3P weapon, and hides 1P viewmodel. Scoping temporarily enters 1P optic view and restores 3P on unscope.
- **HE Grenade Physics (`5` / `H`)**:
  - Swept physics raycasts bounce active HE grenades off Dust2 walls, crates, doors, and floors using true surface normals (`vel' = vel - 2(vel·n)n * restitution`) while updating 3D grenade node poses.

### 1.3 `de_dust2` & `aim_botz` Scene Design
- **4-Stage Progression (`arena_fps_bot/game.json`)**:
  1. `dust2-long-a` (Default): Dust2 Long A, Long Doors, A Ramp, A Site Default/Goose crates, elevated Catwalk (`y = 2.4m`), and Mid Xbox jump crate.
  2. `shooting-range` (`[F2]`): Dedicated `aim_botz`-inspired CS Shooting Range — zero enemies, zero player damage, infinite reserve ammo, wall-hug/peek cover bays, weapon rack pickups, 4 static targets (`10m / 16m / 23m / 3.2m balcony`) and 4 dynamic targets (`horizontal / fast strafe / peek / vertical pop-up`).
  3. `dust2-b-tunnels` (`[F3]`): Dust2 Bombsite B enclosed courtyard, Upper Tunnels archways, elevated B-Window sniper nest, Big Box central cover, and Back Platform.
  4. `dust2-citadel` (`[F4]`): Dust2 Mid Double-Door & Twin-Balcony assault culminating in Heavy Terrorist Commander (`terrorist-heavy.glb`).
- **Wave 2 Parity**: `arena_fps_bot/src/main.at` and `src/resources.at` remain untouched; all new `LightingEnvSession` fields default to exact no-ops.

## 2. Control Map
| Input | Action |
|---|---|
| `WASD` | Move |
| `Mouse` / `Arrows` | 360° Aim |
| `LMB` | Fire / Knife Slash |
| `RMB` | ADS (Rifle/Pistol) / 2-Stage Scope (AWP) / Heavy Stab (Knife) |
| `R` | Reload (or Restart after match end) |
| `Space` | Jump |
| `Ctrl` / `C` | Crouch / Crouch-Jump (while airborne) |
| `Shift` | Silent Walk |
| `Q` / `E` | Left / Right Corner Peek & Lean |
| `F` | Pick Up Weapon / Toggle Wall-Hug Cover |
| `G` | Drop Active Firearm |
| `V` | Toggle First-Person / Third-Person |
| `X` | Quick 180° Tactical Turn |
| `T` | Quick-Switch Last Weapon |
| `1..4` / Wheel | Select AK-47 / AWP / Deagle / Knife |
| `5` / `H` | Throw HE Frag Grenade |
| `Tab` | Scoreboard |
| `F1..F4` / `N` | Switch Stage / Advance Stage |
