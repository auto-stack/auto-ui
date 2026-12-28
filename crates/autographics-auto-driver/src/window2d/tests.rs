use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "fixed_replay_tests.rs"]
mod fixed_replay_tests;
#[path = "browse_tests.rs"]
mod browse_tests;
#[path = "zone_tests.rs"]
mod zone_tests;

    #[test]
    fn window2d_loads_merges_colliders_and_jumps_fence() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[80, 160, 80, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]},
                    {"id": 2, "name": "fence", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true, "collider_height": 0.5}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cells = Vec::new();
        for y in 0..5 {
            cells.push(serde_json::json!({"x": 3, "y": y, "tile_id": 2}));
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ysort", "pass": "y_sort", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/1",
                "title": "win2d_test",
                "tilemap": "map.json",
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 2.5], "size": [1.0, 1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.5},
                "triggers": [{"id": "east_zone", "min": [4.2, 1.5], "max": [5.5, 3.5], "base_elevation": 0.0, "height": 2.0}]
            }))
            .unwrap(),
        )
        .unwrap();

        let mut session = Window2dSession::load(&dir).unwrap();
        assert_eq!(session.raw_solid_tiles, 5);
        assert_eq!(session.merged_collider_count, 1);

        session.jump(None);
        for _ in 0..36 {
            session.step_player(1.0, 0.0, 1.0 / 60.0).unwrap();
        }
        assert!(session.triggered_sensors.contains("east_zone"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_lighting_particles_paperdoll_and_anim_notify() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_2a_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 64 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[200, 200, 200, 255]);
        }
        let png = agp::assets::encode_png_rgba(64, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 64, "height": 32}],
                "tiles": [{"id": 1, "name": "ground", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 2, "y": 2, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/1",
                "title": "win2d_2a_test",
                "tilemap": "map.json",
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 6.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.5, 2.5], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0},
                "lighting": {"enabled": true, "time_of_day": 0.78, "lights": [{"position": [2.5, 2.5], "radius": 2.5, "color": [1.0, 0.85, 0.5], "intensity": 1.0}]},
                "particles": [{"id": "dust", "preset": "soil_burst", "atlas": "a", "rect": [16, 0, 8, 8], "origin": [2.5, 2.5], "initial_burst": 4}],
                "anim_clips": {
                    "idle:south": {"fps": 4.0, "looping": true, "frames": [[0, 0, 16, 16]]},
                    "tool_use:south": {"fps": 10.0, "looping": false, "frames": [[0, 0, 16, 16], [16, 0, 16, 16]], "notifies": [{"frame": 1, "event": "hoe_strike"}]}
                },
                "paper_doll": {
                    "layers": [
                        {"slot": "body", "atlas": "a", "z_order": 0},
                        {"slot": "shirt", "atlas": "a", "z_order": 1, "tint": [0.9, 0.3, 0.2, 1.0]}
                    ]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::TriggerAnim {
                        state: "tool_use".into(),
                        return_state: Some("idle".into()),
                    },
                    Game2dAction::Step {
                        steps: 15,
                        dt: 1.0 / 60.0,
                    },
                    Game2dAction::Capture {
                        label: "frame".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(report.paper_doll_layers_drawn, 2);
        assert!(report.anim_notifies.iter().any(|e| e.event == "hoe_strike"));
        assert!(report.active_particles > 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_astar_npcs_craft_ship_sleep_and_save_v2() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_2b_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[180, 180, 180, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16], "props": {"nav_cost": 1.0}},
                    {"id": 2, "name": "wall", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cells = Vec::new();
        for y in 0..5 {
            for x in 0..7 {
                let tid = if x == 3 && y >= 2 { 2 } else { 1 };
                cells.push(serde_json::json!({"x": x, "y": y, "tile_id": tid}));
            }
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/1",
                "title": "win2d_2b_test",
                "tilemap": "map.json",
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 7.0, "height": 5.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 1.5], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0},
                "nav_enabled": true,
                "initial_gold": 50,
                "items": [
                    {"id": "rice", "name": "Rice", "max_stack": 99, "sell_price": 40},
                    {"id": "onigiri", "name": "Onigiri", "max_stack": 99, "sell_price": 120}
                ],
                "recipes": [
                    {"id": "make_onigiri", "output_id": "onigiri", "output_count": 1, "ingredients": [{"item_id": "rice", "count": 2}]}
                ],
                "npcs": [
                    {"id": "elder", "name": "Elder", "atlas": "a", "rect": [0, 0, 16, 16], "map_id": "main", "pos": [1.5, 3.5], "speed": 4.0, "schedule": [{"start_minute": 360, "map_id": "main", "target_cell": [5, 3]}]}
                ],
                "machines": [
                    {"id": "mill", "map_id": "cottage", "pos": [2.0, 2.0]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepNpcs { steps: 60, dt: 0.05 },
                    Game2dAction::PickupItem { item_id: "rice".into(), count: 3, quality: ItemQuality::Normal },
                    Game2dAction::Craft { recipe_id: "make_onigiri".into() },
                    Game2dAction::ShipItem { item_id: "onigiri".into(), count: 1 },
                    Game2dAction::StartMachine { id: "mill".into(), output_id: "rice".into(), output_count: 2, duration_minutes: 120 },
                    Game2dAction::SleepAndSave { save_file: "save_slot1.json".into(), weather_seed: 2 },
                    Game2dAction::VerifySave { save_file: "save_slot1.json".into() },
                    Game2dAction::Capture { label: "frame".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(report.gold, 170);
        assert!(report.save_verified);
        assert!(report.machines_ready.contains(&"mill".to_string()));
        assert!(report.npc_positions["elder"][0] > 5.0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_scene2d_prefab_signals_tween_and_anim_player() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_5a_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[240, 190, 90, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 2, "y": 2, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("orb.prefab2d.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.prefab2d/1",
                "nodes": [{
                    "name": "orb",
                    "kind": "sprite2d",
                    "atlas": "a",
                    "rect": [0, 0, 16, 16],
                    "size": [1.0, 1.0],
                    "groups": ["orbs"]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("scene.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.scene2d/1",
                "nodes": [
                    {"name": "stage", "kind": "node2d", "transform": {"position": [2.0, 2.0]}},
                    {"name": "hero_node", "parent": "stage", "kind": "sprite2d", "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_5a_test",
                "tilemap": "map.json",
                "scene2d": "scene.json",
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 6.0, "height": 4.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.0, 1.0], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0},
                "track_anims": {
                    "pulse": {
                        "duration": 0.2,
                        "looping": false,
                        "tracks": [
                            {"node_path": "stage/hero_node", "property": "position_x", "interpolation": "linear", "keyframes": [{"time": 0.0, "value": {"type": "float", "value": 0.0}}, {"time": 0.2, "value": {"type": "float", "value": 2.0}}]}
                        ]
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::InstantiatePrefab {
                        prefab: "orb.prefab2d.json".into(),
                        name: "orb_a".into(),
                        parent: Some("stage".into()),
                        overrides: vec![NodeOverride {
                            target_path: ".".into(),
                            position: Some([1.5, 0.5]),
                            ..Default::default()
                        }],
                    },
                    Game2dAction::TweenNode {
                        target: "stage/orb_a".into(),
                        prop: TweenProp::Scale,
                        from: None,
                        to: TweenValue::Vec2([1.8, 1.8]),
                        duration: 0.2,
                        trans: TransitionType::Back,
                        ease: EaseType::Out,
                    },
                    Game2dAction::PlayTrackAnim {
                        name: "pulse".into(),
                        backwards: false,
                    },
                    Game2dAction::Step {
                        steps: 15,
                        dt: 1.0 / 60.0,
                    },
                    Game2dAction::Capture {
                        label: "frame".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(report.scene_nodes, 3);
        assert_eq!(report.active_tweens, 0);
        assert!(report.signals_dispatched.iter().any(|s| s.signal == "tween_finished"));
        assert!(report.signals_dispatched.iter().any(|s| s.signal == "animation_finished"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_handles_inputmap_gamepad_and_hot_reload() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_5b_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[120, 210, 140, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 1, "y": 1, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        InputMapDoc::default()
            .save_file(&dir.join("input_map.json"))
            .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_5b_test",
                "tilemap": "map.json",
                "input_map": "input_map.json",
                "hot_reload": true,
                "viewport": [128, 96],
                "camera": {"left": 0.0, "top": 0.0, "width": 6.0, "height": 4.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.0, 1.0], "size": [1.0, 1.0], "radius": 0.3, "speed": 4.0, "jump_impulse": 8.0}
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let mut gp = GamepadSnapshot {
            connected: true,
            ..Default::default()
        };
        gp.buttons.insert(agp::input2d::GamepadBtn::South);
        gp.axes[agp::input2d::GamepadAxis::LeftX.index()] = 1.0;

        let mut im_doc = InputMapDoc::default();
        im_doc.buffer_secs = 0.25;
        im_doc.save_file(&dir.join("input_map.json")).unwrap();

        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::InjectGamepad {
                        snapshot: gp,
                        dt: 0.05,
                    },
                    Game2dAction::TriggerHotReload,
                    Game2dAction::Capture {
                        label: "frame".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert!(report.player_pos[0] > 1.05);
        assert!(report.peak_player_z > 0.0);
        assert_eq!(report.hot_reload_count, 1);
        assert!((session.input_state.map.buffer_secs - 0.25).abs() < 1e-4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_renders_occluder_shadows_and_normal_lit_sprites() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d6_{stamp}"));
        fs::create_dir_all(&dir).unwrap();

        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let idx = (y * 32 + x) * 4;
                if y < 16 {
                    // Top tile: light neutral courtyard floor
                    rgba[idx..idx + 4].copy_from_slice(&[210, 210, 210, 255]);
                } else {
                    // Bottom tile: bright beveled crystal pillar
                    let c = if x < 16 { 90u8 } else { 230u8 };
                    rgba[idx..idx + 4].copy_from_slice(&[c, 220, 240, 255]);
                }
            }
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();

        // Explicit linear normal map for bottom tile: left half tilts -X, right half tilts +X
        let mut nrgba = vec![128u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let idx = (y * 32 + x) * 4;
                let nx = if x < 16 { 30u8 } else { 226u8 };
                nrgba[idx..idx + 4].copy_from_slice(&[nx, 128, 220, 255]);
            }
        }
        let npng = agp::assets::encode_png_rgba(32, 32, &nrgba).unwrap();
        fs::write(dir.join("atlas_n.png"), npng).unwrap();

        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [
                    {"id": "a", "path": "atlas.png", "width": 32, "height": 32},
                    {"id": "a_n", "path": "atlas_n.png", "width": 32, "height": 32}
                ],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();

        let mut cells = Vec::new();
        for y in 0..6 {
            for x in 0..8 {
                cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
            }
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();

        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d6_test",
                "tilemap": "map.json",
                "viewport": [160, 120],
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 6.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [0.5, 0.5], "size": [0.5, 0.5], "radius": 0.2, "speed": 2.0, "jump_impulse": 6.0},
                "props": [{
                    "id": "pillar",
                    "atlas": "a",
                    "rect": [0, 16, 16, 16],
                    "world_pos": [4.0, 3.0],
                    "size": [1.0, 1.0],
                    "foot_y": 3.5,
                    "normal_atlas": "a_n",
                    "specular_strength": 0.7,
                    "shininess": 24.0,
                    "occluder_box": [3.5, 2.5, 4.5, 3.5]
                }],
                "lighting": {
                    "enabled": true,
                    "ambient": [0.1, 0.1, 0.15],
                    "lights": [{
                        "position": [1.8, 3.0],
                        "radius": 7.0,
                        "color": [1.0, 0.9, 0.75],
                        "intensity": 1.5,
                        "falloff": 1.4,
                        "height": 0.3,
                        "shadow_enabled": true,
                        "shadow_filter": "none",
                        "shadow_smooth": 0.0
                    }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::Capture {
                        label: "left_light".into(),
                    },
                    Game2dAction::SetLightPos {
                        index: 0,
                        pos: [6.2, 3.0],
                    },
                    Game2dAction::SetShadowFilter {
                        index: 0,
                        filter: ShadowFilter2D::Pcf13,
                        smooth: Some(0.25),
                    },
                    Game2dAction::SetDayNightCurveTime { t: 0.78 },
                    Game2dAction::Capture {
                        label: "right_light_dusk".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.shadow_occluder_count, 1);
        assert_eq!(report.lit_normal_sprites_drawn, 1);
        assert_eq!(report.captures.len(), 2);
        assert_ne!(report.captures[0].sha256, report.captures[1].sha256);

        // Verify shadow cast to the right of pillar when light is on left, vs lit floor on left.
        let png_bytes = fs::read(&report.captures[0].path).unwrap();
        let im = decode_png_bytes(&png_bytes, &report.captures[0].sha256).unwrap();
        let px = |x: u32, y: u32| -> u32 {
            let idx = ((y * im.width + x) * 4) as usize;
            u32::from(im.rgba[idx])
        };
        let lit_floor_lum = px(52, 60);
        let shadow_floor_lum = px(112, 60);
        assert!(
            lit_floor_lum > shadow_floor_lum + 40,
            "expected lit floor ({lit_floor_lum}) brighter than shadowed behind pillar ({shadow_floor_lum})"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_renders_custom_material_postfx_primitives_and_gpu_particles() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d7_{stamp}"));
        fs::create_dir_all(&dir).unwrap();

        let mut rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let idx = (y * 32 + x) * 4;
                if y < 16 && x < 16 {
                    // Ground floor tile
                    rgba[idx..idx + 4].copy_from_slice(&[30, 38, 54, 255]);
                } else {
                    // Bright rune/panel sprite
                    let border = x == 16 || x == 31 || y == 16 || y == 31;
                    rgba[idx..idx + 4].copy_from_slice(if border {
                        &[210, 175, 90, 255]
                    } else {
                        &[70, 210, 240, 255]
                    });
                }
            }
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [
                    {"x": 0, "y": 0, "tile_id": 1},
                    {"x": 1, "y": 0, "tile_id": 1}
                ]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d7_test",
                "tilemap": "map.json",
                "viewport": [160, 120],
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 6.0},
                "player": {"atlas": "a", "rect": [16, 16, 16, 16], "spawn": [1.0, 2.0], "size": [0.8, 0.8], "radius": 0.2, "speed": 2.0, "jump_impulse": 6.0},
                "parallax": [{
                    "atlas": "a",
                    "rect": [0, 0, 16, 16],
                    "world_size": [4.0, 2.0],
                    "scroll_scale": [0.5, 1.0],
                    "repeat_x": true,
                    "repeat_y": false,
                    "origin": [0.0, 0.0]
                }],
                "props": [{
                    "id": "shrine",
                    "atlas": "a",
                    "rect": [16, 16, 16, 16],
                    "world_pos": [4.0, 2.2],
                    "size": [1.4, 1.4],
                    "foot_y": 2.8,
                    "custom_material": {"kind": "preset", "preset": "outline_glow"},
                    "material_params": [[1.5, 4.0, 0.15, 0.0], [1.0, 0.85, 0.25, 1.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]]
                }],
                "lines": [{
                    "points": [[1.5, 1.5], [6.5, 1.5]],
                    "width": 0.12,
                    "color_start": [0.4, 0.9, 1.0, 1.0],
                    "color_end": [1.0, 0.5, 0.9, 1.0]
                }],
                "polygons": [{
                    "points": [[5.5, 1.2], [6.5, 1.2], [6.5, 2.2], [5.5, 2.2]],
                    "fill_color": [0.2, 0.85, 0.4, 1.0]
                }],
                "nine_patches": [{
                    "atlas": "a",
                    "rect": [16, 16, 16, 16],
                    "margins": [4, 4, 4, 4],
                    "center": [1.5, 5.2],
                    "size": [2.2, 0.8],
                    "border_world": [0.18, 0.18, 0.18, 0.18]
                }],
                "gpu_particles": [{
                    "count": 512,
                    "origin": [4.0, 2.5],
                    "box_extents": [3.0, 2.0],
                    "vel_min": [-0.3, 0.2],
                    "vel_max": [0.3, 0.8],
                    "gravity": [0.0, 0.1],
                    "wind": [0.1, 0.0],
                    "turbulence": 1.0,
                    "lifetime_range": [1.0, 2.0],
                    "size_range": [0.08, 0.16],
                    "color_start": [1.0, 0.8, 0.9, 0.9],
                    "color_end": [1.0, 0.9, 1.0, 0.0],
                    "additive": false,
                    "seed": 42,
                    "shape": 1
                }],
                "postfx": {
                    "enabled": true,
                    "bloom_enabled": true,
                    "bloom_threshold": 0.55,
                    "bloom_intensity": 0.85,
                    "vignette_strength": 0.25,
                    "vignette_radius": 0.85,
                    "water_regions": [{
                        "min": [0.0, 3.4],
                        "max": [8.0, 6.0]
                    }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::PushTrailPoint { pos: [2.0, 2.0] },
                    Game2dAction::PushTrailPoint { pos: [3.2, 2.6] },
                    Game2dAction::Capture { label: "base".into() },
                    Game2dAction::MoveCamera { dx: 1.0, dy: 0.0 },
                    Game2dAction::Capture { label: "scrolled".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.custom_material_sprites_drawn, 1);
        assert_eq!(report.gpu_particle_count, 512);
        assert_eq!(report.vector_primitives_drawn, 3);
        assert!(report.postfx_enabled);
        assert_ne!(report.captures[0].sha256, report.captures[1].sha256);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_platformer_slopes_oneway_moving_and_spatial_audio() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d8_{stamp}"));
        fs::create_dir_all(&dir).unwrap();

        let rgba = [120u8, 200, 240, 255].repeat(16 * 16);
        let png = agp::assets::encode_png_rgba(16, 16, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 16, "height": 16}],
                "tiles": []
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": []}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d8_test",
                "tilemap": "map.json",
                "viewport": [160, 120],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 7.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 5.4], "size": [0.7, 0.9], "radius": 0.25, "speed": 4.0, "jump_impulse": 6.0},
                "platformer": {},
                "solid_boxes": [[0.0, 5.9, 3.0, 7.0]],
                "one_way_platforms": [{"id": "deck", "min_x": 6.0, "max_x": 9.0, "top_y": 4.0}],
                "slopes": [{"id": "ramp", "a": [2.8, 5.9], "b": [6.2, 4.0]}],
                "moving_platforms": [{"id": "ferry", "half_extents": [0.9, 0.2], "start": [7.5, 4.2], "end": [9.5, 4.2], "speed": 2.0}],
                "audio_emitters": [
                    {"id": "left_bell", "sound_key": "bell", "position": [0.5, 5.0]},
                    {"id": "right_bell", "sound_key": "bell", "position": [9.5, 5.0]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepPlatformer {
                        ix: 1.0,
                        jump: false,
                        drop_through: false,
                        steps: 35,
                        dt: 0.02,
                    },
                    Game2dAction::TriggerSpatialAudio {
                        emitter_id: "left_bell".into(),
                    },
                    Game2dAction::TriggerSpatialAudio {
                        emitter_id: "right_bell".into(),
                    },
                    Game2dAction::Capture {
                        label: "slope".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.platformer_on_floor);
        assert!(report.platformer_on_slope);
        assert_eq!(report.spatial_audio_samples.len(), 2);
        assert!(report.spatial_audio_samples[0].2 < -0.3);
        assert!(report.spatial_audio_samples[1].2 > 0.3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window2d_runs_skeleton_ik_navmesh_rvo_and_richtext_i18n() {
        let mut dir = std::env::temp_dir();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        dir.push(format!("age_win2d_w2d9_{unique}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let rgba = [90u8, 120, 160, 255].repeat(16 * 16);
        fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(16, 16, &rgba).unwrap()).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 16, "height": 16}],
                "tiles": []
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": []}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d9_test",
                "tilemap": "map.json",
                "viewport": [320, 240],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 7.5},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.0, 1.0], "size": [0.6, 0.6], "radius": 0.25, "speed": 3.0, "jump_impulse": 6.0},
                "skeletons": [{
                    "id": "crane",
                    "root_pos": [2.0, 2.0],
                    "bones": [
                        {"name": "b0", "parent": null, "local_pos": [0.0, 0.0], "local_angle_rad": 0.0, "length": 1.5},
                        {"name": "b1", "parent": 0, "local_pos": [1.5, 0.0], "local_angle_rad": 0.0, "length": 1.2}
                    ]
                }],
                "nav_region": {"vertices": [[0.5, 0.5], [9.0, 0.5], [9.0, 3.0], [3.0, 3.0], [3.0, 6.5], [0.5, 6.5]]},
                "rvo_crowd": {
                    "agents": [
                        {"id": "n1", "pos": [8.0, 1.8], "goal": [1.8, 5.5], "radius": 0.35, "max_speed": 2.6},
                        {"id": "n2", "pos": [1.8, 5.5], "goal": [8.0, 1.8], "radius": 0.35, "max_speed": 2.6}
                    ]
                },
                "i18n": {
                    "default_locale": "en",
                    "active_locale": "en",
                    "tables": {
                        "en": {"hello": "[b]Welcome[/b] to [wave]WindRest[/wave]!"},
                        "zh_CN": {"hello": "[b][color=#FFCC44]欢迎来到风栖桃源[/color][/b]！"}
                    }
                },
                "rich_text_key": "hello"
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepSkeletonIk {
                        skeleton_id: "crane".into(),
                        upper_idx: 0,
                        lower_idx: 1,
                        target: [3.6, 3.1],
                        bend_sign: 1.0,
                    },
                    Game2dAction::StepNavCrowd { steps: 30, dt: 0.03 },
                    Game2dAction::SetLocale {
                        locale: "zh_CN".into(),
                        text_key: Some("hello".into()),
                    },
                    Game2dAction::AdvanceRichText { dt: 0.05, skip: true },
                    Game2dAction::Capture { label: "w2d9".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.ik_end_effector_err < 1e-3);
        assert!(report.nav_path_len >= 2);
        assert!(report.rvo_min_clearance >= -0.02);
        assert_eq!(report.active_locale, "zh_CN");
        assert!(report.rich_text_rendered.contains("风栖桃源"));
        assert!(report.rich_text_visible >= 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d11_character_area_and_gpu_richtext() {
        let dir = std::env::temp_dir().join("age_win2d_w2d11_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let rgba = [64u8, 88, 128, 255].repeat(16 * 16);
        fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(16, 16, &rgba).unwrap()).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 16, "height": 16}],
                "tiles": []
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": []}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d11_test",
                "tilemap": "map.json",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 16.0, "height": 9.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.0, 3.0], "size": [0.6, 0.8], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "character_body": {"motion_mode": "grounded", "gravity": 22.0},
                "physics_bodies": [
                    {
                        "kind": "static",
                        "pos": [8.0, 5.8],
                        "shape": {"shape_type": "box", "half_extents": [8.0, 0.4]},
                        "tag": "floor"
                    },
                    {
                        "kind": "static",
                        "pos": [0.0, 0.0],
                        "shape": {"shape_type": "concave_polygon", "points": [[4.0, 5.4], [8.0, 4.0], [8.0, 5.4]]},
                        "tag": "ramp"
                    }
                ],
                "physics_areas": [
                    {
                        "name": "spirit_zone",
                        "pos": [6.5, 4.2],
                        "shape": {"shape_type": "box", "half_extents": [2.5, 2.0]},
                        "priority": 1,
                        "space_override": "replace",
                        "gravity_override": [0.0, 6.0],
                        "linear_damp_override": 0.4,
                        "audio_bus_override": "CaveReverb"
                    }
                ],
                "i18n": {
                    "default_locale": "zh_CN",
                    "active_locale": "zh_CN",
                    "tables": {
                        "zh_CN": {
                            "msg": "[b][color=#FFD966]风栖桃源[/color][/b]：前往[url=quest:elder]灵泉洞窟[/url]探索古代遗迹与四季物产。"
                        }
                    }
                },
                "rich_text_key": "msg"
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::StepCharacterBody {
                        move_x: 3.5,
                        move_y: 0.0,
                        jump: false,
                        dt: 1.0 / 60.0,
                        steps: 80,
                    },
                    Game2dAction::AdvanceRichText { dt: 0.1, skip: true },
                    Game2dAction::Capture { label: "w2d11".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.char_on_floor, "expected CharacterBody2d on floor/ramp");
        assert_eq!(report.char_active_area_bus.as_deref(), Some("CaveReverb"));
        assert!(report.area_enter_events >= 1);
        assert!(report.rich_text_glyphs_drawn >= 40, "expected real GPU glyphs drawn, got {}", report.rich_text_glyphs_drawn);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d12_compositor_sdf_multimesh_and_particles() {
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d12_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut atlas_rgba = vec![240u8; 32 * 32 * 4];
        for px in atlas_rgba.chunks_exact_mut(4) {
            px[0] = 64;
            px[1] = 210;
            px[2] = 180;
            px[3] = 255;
        }
        let png = agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [
                    {"x": 1, "y": 1, "tile_id": 1},
                    {"x": 2, "y": 1, "tile_id": 1},
                    {"x": 3, "y": 1, "tile_id": 1}
                ]}]
            }))
            .unwrap(),
        )
        .unwrap();
        let blades: Vec<serde_json::Value> = (0..128)
            .map(|i| {
                serde_json::json!({
                    "pos": [1.5 + (i % 16) as f32 * 0.5, 1.5 + (i / 16) as f32 * 0.45],
                    "size": [0.16, 0.36],
                    "rotation": 0.0,
                    "wind_phase": 0.85 + i as f32 * 0.07,
                    "color": [0.28, 0.82, 0.36, 1.0],
                    "uv_rect": [0.0, 0.0, 1.0, 1.0]
                })
            })
            .collect();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d12_test",
                "tilemap": "map.json",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 12.0, "height": 6.75},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.0, 3.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "canvas_layers": [
                    {"id": "bg", "layer": -1},
                    {"id": "world", "layer": 0},
                    {"id": "hud", "layer": 5}
                ],
                "canvas_group": {"enabled": true, "modulate": [1.0, 1.0, 1.0, 0.52]},
                "canvas_group_props": [
                    {"id": "canopy_a", "atlas": "a", "rect": [0, 0, 16, 16], "world_pos": [4.0, 3.0], "size": [1.6, 1.4], "foot_y": 3.5},
                    {"id": "canopy_b", "atlas": "a", "rect": [0, 0, 16, 16], "world_pos": [4.6, 3.0], "size": [1.6, 1.4], "foot_y": 3.5}
                ],
                "refraction_props": [
                    {"id": "creek_glass", "atlas": "a", "rect": [0, 0, 16, 16], "world_pos": [7.5, 4.2], "size": [3.0, 1.6], "foot_y": 5.0, "material_params": [[0.035, 16.0, 3.0, 0.0], [0.55, 0.88, 1.0, 0.25], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]]}
                ],
                "lighting": {
                    "enabled": true,
                    "ambient": [0.35, 0.38, 0.52],
                    "occluders": [
                        {"id": "wall", "polygon": [[5.2, 2.2], [6.2, 2.2], [6.2, 3.2], [5.2, 3.2]]}
                    ]
                },
                "directional_lights": [
                    {"direction": [0.8, 0.6], "color": [1.0, 0.85, 0.65], "intensity": 0.95, "shadow_enabled": true, "max_distance": 12.0}
                ],
                "multimesh_instances": blades,
                "multimesh_wind": [0.22, 2.4],
                "gpu_sdf_enabled": true,
                "gpu_particles": [{
                    "count": 256,
                    "origin": [5.7, 1.6],
                    "box_extents": [0.4, 0.2],
                    "vel_min": [-0.4, 1.2],
                    "vel_max": [0.4, 2.2],
                    "gravity": [0.0, 3.5],
                    "lifetime_range": [1.0, 2.0],
                    "size_range": [0.08, 0.14],
                    "color_start": [1.0, 0.85, 0.35, 1.0],
                    "color_end": [1.0, 0.45, 0.15, 0.0],
                    "collision_enabled": true,
                    "bounce": 0.65,
                    "trail_length": 0.18
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::SetCanvasGroupAlpha { alpha: 0.48 },
                    Game2dAction::SetDirectionalLight {
                        index: 0,
                        direction: Some([0.9, 0.45]),
                        intensity: Some(1.05),
                        color: None,
                        shadow_enabled: Some(true),
                    },
                    Game2dAction::StepGpuParticles { dt: 0.016, steps: 6 },
                    Game2dAction::Capture { label: "w2d12".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.canvas_layer_count, 3);
        assert!((report.canvas_group_alpha - 0.48).abs() < 0.01);
        assert!(report.back_buffer_copies >= 1);
        assert_eq!(report.directional_light_count, 1);
        assert!(report.sdf_grid_size >= 64);
        assert_eq!(report.multimesh_drawn, 128);
        assert!(report.gpu_particle_count >= 256);
        let cap_bytes = fs::read(&report.captures[0].path).unwrap();
        let cap_img = decode_png_bytes(&cap_bytes, &report.captures[0].sha256).unwrap();
        let lit = cap_img
            .rgba
            .chunks_exact(4)
            .filter(|p| p[0] > 15 || p[1] > 15 || p[2] > 15)
            .count();
        assert!(lit > 1000, "expected rendered W2D-12 scene pixels, got {lit}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d13_anim_tree_path_jiggle_and_visibility() {
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d13_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut atlas_rgba = vec![240u8; 32 * 32 * 4];
        for px in atlas_rgba.chunks_exact_mut(4) {
            px[0] = 70;
            px[1] = 190;
            px[2] = 230;
            px[3] = 255;
        }
        let png = agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 1, "y": 1, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("scene.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.scene2d/1",
                "nodes": [
                    {
                        "name": "vis_guard",
                        "transform": {"position": [5.0, 3.0], "rotation": 0.0, "scale": [1.0, 1.0]},
                        "kind": "visible_on_screen_enabler2d",
                        "half_extents": [0.8, 0.8]
                    }
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "win2d_w2d13_test",
                "tilemap": "map.json",
                "scene2d": "scene.json",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 12.0, "height": 6.75},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [2.0, 3.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "skeletons": [{
                    "id": "hero_rig",
                    "root_pos": [3.0, 3.0],
                    "bones": [
                        {"name": "torso", "parent": null, "local_pos": [0.0, 0.0], "local_angle_rad": 0.0, "length": 1.4},
                        {"name": "arm", "parent": 0, "local_pos": [1.4, 0.0], "local_angle_rad": 0.2, "length": 1.1, "min_angle": -1.0, "max_angle": 1.0}
                    ]
                }],
                "skinned_meshes": [{
                    "id": "cape_mesh",
                    "skeleton_id": "hero_rig",
                    "atlas": "a",
                    "vertices": [
                        {"rest_pos": [3.0, 2.5], "uv": [0.0, 0.0], "color": [0.95, 0.35, 0.45, 1.0], "bone_indices": [0, 0], "weights": [1.0, 0.0]},
                        {"rest_pos": [5.5, 2.5], "uv": [1.0, 0.0], "color": [0.95, 0.35, 0.45, 1.0], "bone_indices": [1, 0], "weights": [1.0, 0.0]},
                        {"rest_pos": [5.5, 3.5], "uv": [1.0, 1.0], "color": [0.85, 0.25, 0.55, 1.0], "bone_indices": [1, 0], "weights": [1.0, 0.0]},
                        {"rest_pos": [3.0, 3.5], "uv": [0.0, 1.0], "color": [0.85, 0.25, 0.55, 1.0], "bone_indices": [0, 0], "weights": [1.0, 0.0]}
                    ],
                    "indices": [0, 1, 2, 0, 2, 3]
                }],
                "anim_tree": {
                    "root_node": "loco",
                    "clips": {
                        "walk_e": {"name": "walk_e", "duration_sec": 1.0, "pose": {"bone_rotations": {"0": 0.2, "1": 0.4}}},
                        "walk_s": {"name": "walk_s", "duration_sec": 1.0, "pose": {"bone_rotations": {"0": 0.5, "1": -0.2}}}
                    },
                    "nodes": {
                        "loco": {
                            "node_type": "blend_space_2d",
                            "space": {
                                "param_name": "move",
                                "points": [
                                    {"pos": [1.0, 0.0], "clip": "walk_e"},
                                    {"pos": [0.0, 1.0], "clip": "walk_s"}
                                ]
                            }
                        }
                    }
                },
                "paths": [{
                    "id": "orbit",
                    "curve": {
                        "closed": true,
                        "points": [
                            {"pos": [6.0, 2.0], "in_ctrl": [-0.8, 0.0], "out_ctrl": [0.8, 0.0]},
                            {"pos": [9.0, 4.0], "in_ctrl": [0.0, -0.8], "out_ctrl": [0.0, 0.8]}
                        ]
                    }
                }],
                "path_followers": [{"path_id": "orbit", "speed": 4.0, "loop_path": true}],
                "jiggle_chains": [{
                    "id": "scarf",
                    "anchor": [3.0, 3.0],
                    "nodes": [
                        {"pos": [3.0, 3.4], "vel": [0.0, 0.0], "rest_length": 0.4},
                        {"pos": [3.0, 3.8], "vel": [0.0, 0.0], "rest_length": 0.4}
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::SetAnimTreeParam { name: "move".into(), value: [0.6, 0.4] },
                    Game2dAction::StepAnimTree { dt: 0.05, steps: 4 },
                    Game2dAction::StepPathFollow { dt: 0.1, steps: 5 },
                    Game2dAction::StepJiggle { dt: 0.016, steps: 15, wind: [7.0, 0.0] },
                    Game2dAction::Capture { label: "w2d13".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.anim_tree_blend_weights.len() >= 2);
        assert_eq!(report.path_follower_positions.len(), 1);
        assert_eq!(report.visible_notifiers_on_screen, 1);
        assert_eq!(report.skinned_meshes_drawn, 1);
        assert!(report.jiggle_tip_pos.unwrap()[0] > 3.05);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d14_holes_navmap_orca_and_audio_dsp() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("age_w2d14_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let atlas_rgba = vec![90u8; 32 * 32 * 4];
        let png = agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        let ts = serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
        });
        fs::write(dir.join("ts.json"), serde_json::to_vec(&ts).unwrap()).unwrap();
        let tm = serde_json::json!({
            "schema": "age.tilemap/2",
            "tileset": "ts.json",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "layers": [{
                "name": "ground",
                "pass": "ground",
                "order": 0,
                "elevation": 0,
                "visible": true,
                "cells": [{"x": 0, "y": 0, "tile_id": 1}, {"x": 15, "y": 9, "tile_id": 1}]
            }]
        });
        fs::write(dir.join("map.json"), serde_json::to_vec(&tm).unwrap()).unwrap();

        let mut agents = Vec::new();
        for i in 0..8 {
            let ang = std::f32::consts::TAU * (i as f32 / 8.0);
            agents.push(serde_json::json!({
                "id": format!("npc_{i}"),
                "pos": [4.0 + 2.2 * ang.cos(), 4.0 + 2.2 * ang.sin()],
                "vel": [0.0, 0.0],
                "goal": [4.0 - 2.2 * ang.cos(), 4.0 - 2.2 * ang.sin()],
                "radius": 0.25,
                "max_speed": 2.4
            }));
        }

        fs::write(
            dir.join("project.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d14_gate",
                "viewport": [640, 400],
                "camera": {"left": 0.0, "top": 0.0, "width": 16.0, "height": 10.0},
                "tilemap": "map.json",
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.5, 4.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "nav_regions": [
                    {
                        "vertices": [[0.5, 0.5], [7.5, 0.5], [7.5, 7.5], [0.5, 7.5]],
                        "holes": [[[3.2, 2.5], [4.6, 2.5], [4.6, 5.5], [3.2, 5.5]]],
                        "navigation_layers": 1
                    },
                    {
                        "vertices": [[9.5, 0.5], [15.5, 0.5], [15.5, 7.5], [9.5, 7.5]],
                        "holes": [],
                        "navigation_layers": 1
                    }
                ],
                "nav_links": [{
                    "id": "plank_bridge",
                    "start": [7.2, 4.0],
                    "end": [9.8, 4.0],
                    "bidirectional": true,
                    "cost": 1.0,
                    "navigation_layers": 1
                }],
                "nav_obstacles": [{
                    "id": "crate",
                    "pos": [4.0, 4.0],
                    "radius": 0.55,
                    "active": true
                }],
                "rvo_crowd": {
                    "agents": agents,
                    "neighbor_dist": 4.0,
                    "time_horizon": 1.5
                },
                "dsp_bus_preset": "cave_reverb",
                "continuous_audio": [{
                    "id": "waterfall",
                    "sound_key": "waterfall_loop",
                    "position": [11.0, 4.0],
                    "max_distance": 14.0,
                    "attenuation_exp": 1.4,
                    "base_volume": 0.9,
                    "bus": "ambience"
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::QueryNavMapPath {
                        start: [1.5, 4.0],
                        goal: [13.5, 4.0],
                        layer_mask: 1,
                    },
                    Game2dAction::StepNavCrowd { steps: 20, dt: 0.03 },
                    Game2dAction::ToggleNavObstacle {
                        id: "crate".into(),
                        active: false,
                    },
                    Game2dAction::StepSpatialAudio {
                        listener: [8.0, 4.0],
                        dt: 0.05,
                    },
                    Game2dAction::Capture { label: "w2d14".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(report.nav_map_path_len >= 3, "expected cross-region bridged path");
        assert_eq!(report.orca_agent_count, 8);
        assert!(report.dsp_reverb_tail_rms > 0.01);
        assert!(report.dsp_lpf_attenuation_db > 6.0);
        assert_eq!(report.spatial_stream_tracks.len(), 1);
        assert!(report.spatial_stream_tracks[0].1 > 0.0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d15_pck_vfs_and_tileset_baking() {
        use crate::studio2d::packager::{ExportPlatform, PckPackager};
        let base = std::env::temp_dir().join(format!("age_w2d15_{}", std::process::id()));
        let src_dir = base.join("src_proj");
        let pck_dir = base.join("pck_only");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&pck_dir).unwrap();

        let rgba_a = vec![75u8; 32 * 32 * 4];
        let mut rgba_b = vec![200u8; 32 * 32 * 4];
        for px in rgba_b.chunks_exact_mut(4) {
            px[0] = 220;
            px[1] = 170;
            px[2] = 60;
            px[3] = 255;
        }
        fs::write(src_dir.join("a.png"), agp::assets::encode_png_rgba(32, 32, &rgba_a).unwrap()).unwrap();
        fs::write(src_dir.join("b.png"), agp::assets::encode_png_rgba(32, 32, &rgba_b).unwrap()).unwrap();
        fs::write(
            src_dir.join("torch.prefab.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.prefab2d/1",
                "nodes": [{
                    "name": "TorchLight",
                    "transform": {"position": [0.0, 0.0], "rotation": 0.0, "scale": [1.0, 1.0]},
                    "kind": "node2d"
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("ts.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [
                    {"id": "a", "path": "a.png", "width": 32, "height": 32},
                    {"id": "b", "path": "b.png", "width": 32, "height": 32}
                ],
                "tiles": [{
                    "id": 1,
                    "name": "stone",
                    "atlas": "a",
                    "rect": [0, 0, 16, 16],
                    "physics_polygons": [[[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]]],
                    "nav_polygons": [[[0.5, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 1.0]]],
                    "occluder_polygons": [[[0.1, 0.1], [0.4, 0.1], [0.4, 0.9], [0.1, 0.9]]],
                    "alternatives": [{"id": 1, "flip_h": true, "modulate": [0.9, 0.95, 1.0, 1.0]}]
                }, {
                    "id": 2,
                    "name": "gold_trim",
                    "atlas": "b",
                    "rect": [0, 0, 16, 16]
                }],
                "scene_collection": [{
                    "id": 100,
                    "name": "torch",
                    "scene_path": "torch.prefab.json",
                    "offset": [0.0, 0.0]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "ts.json",
                "layers": [{
                    "name": "ground",
                    "pass": "ground",
                    "cells": [
                        {"x": 2, "y": 2, "tile_id": 1, "alternative_id": 0},
                        {"x": 4, "y": 2, "tile_id": 1, "alternative_id": 1},
                        {"x": 6, "y": 2, "tile_id": 2},
                        {"x": 5, "y": 4, "tile_id": 100}
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d15_pck_gate",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
                "tilemap": "map.json",
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [3.0, 3.0], "size": [0.7, 0.9], "radius": 0.3, "speed": 4.0, "jump_impulse": 9.0},
                "render_baked_tile_overlays": true
            }))
            .unwrap(),
        )
        .unwrap();

        let pck_file = pck_dir.join("game.pck");
        let man_file = pck_dir.join("manifest.json");
        PckPackager::pack_dir(&src_dir, "w2d15_pck_gate", ExportPlatform::DesktopWin64, "project.json", &pck_file, &man_file).unwrap();
        // Delete loose source files so only .pck remains on disk!
        fs::remove_dir_all(&src_dir).unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load_pck(&pck_file).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[Game2dAction::Capture { label: "w2d15".into() }],
                &pck_dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.vfs_source_kind, "pck");
        assert!(report.vfs_entry_count >= 6);
        assert_eq!(report.baked_physics_polys, 2);
        assert_eq!(report.baked_nav_polys, 2);
        assert_eq!(report.baked_occluder_polys, 2);
        assert_eq!(report.scene_tile_instances, 1);

        let png = fs::read(&report.captures[0].path).unwrap();
        let dec = decode_png_bytes(&png, &report.captures[0].sha256).unwrap();
        assert!(dec.rgba.chunks_exact(4).any(|p| p[0] > 40 || p[1] > 40));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_w2d16_autolang_script_bridge_in_pck_vfs() {
        use crate::studio2d::packager::{ExportPlatform, PckPackager};
        let base = std::env::temp_dir().join(format!("age_w2d16_{}", std::process::id()));
        let src_dir = base.join("src_proj");
        let pck_dir = base.join("pck_only");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(src_dir.join("scripts")).unwrap();
        fs::create_dir_all(&pck_dir).unwrap();

        let mut rgba = vec![42u8; 64 * 32 * 4];
        for y in 0..32u32 {
            for x in 32..64u32 {
                let idx = ((y * 64 + x) * 4) as usize;
                rgba[idx] = 220;
                rgba[idx + 1] = 175;
                rgba[idx + 2] = 55;
                rgba[idx + 3] = 255;
            }
        }
        fs::write(
            src_dir.join("atlas.png"),
            agp::assets::encode_png_rgba(64, 32, &rgba).unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("ts.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "main", "path": "atlas.png", "width": 64, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "floor", "atlas": "main", "rect": [0, 0, 32, 32]},
                    {"id": 2, "name": "chest_closed", "atlas": "main", "rect": [32, 0, 32, 32]},
                    {"id": 3, "name": "chest_open", "atlas": "main", "rect": [0, 0, 32, 32]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            src_dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "ts.json",
                "layers": [{
                    "name": "ground",
                    "pass": "ground",
                    "cells": [
                        {"x": 2, "y": 2, "tile_id": 1},
                        {"x": 3, "y": 2, "tile_id": 1},
                        {"x": 4, "y": 2, "tile_id": 1},
                        {"x": 5, "y": 2, "tile_id": 2}
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        fs::write(
            src_dir.join("scripts/rules.at"),
            r#"pub fn rule_dx(ix f32) f32 {
    return ix
}

pub fn rule_chest(tile_id i32, st i32) i32 {
    if tile_id == 2 {
        if st >= 1 {
            return 2
        }
    }
    return 0
}
"#,
        )
        .unwrap();

        fs::write(
            src_dir.join("scripts/main.at"),
            r#"use rules: rule_dx, rule_chest

pub fn on_ready() i32 {
    return 0
}

pub fn on_update_dx(px f32, py f32, ix f32, iy f32, dt f32, st i32) f32 {
    return rule_dx(ix)
}

pub fn on_update_dy(px f32, py f32, ix f32, iy f32, dt f32, st i32) f32 {
    return iy
}

pub fn on_sensor_enter(sensor_hash i32, st i32) i32 {
    return 3
}

pub fn on_interact(px f32, py f32, tx i32, ty i32, tile_id i32, st i32) i32 {
    return rule_chest(tile_id, st)
}

pub fn on_hud_score(st i32, coins i32) i32 {
    return st * 100 + coins * 10
}

node W2d16Host {
    model {
        ready i32 = 1
    }
}
"#,
        )
        .unwrap();

        fs::write(
            src_dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d16_scripted_pck",
                "viewport": [640, 360],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
                "tilemap": "map.json",
                "player": {"atlas": "main", "rect": [32, 0, 32, 32], "spawn": [2.2, 2.5], "size": [0.7, 0.9], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "triggers": [{"id": "shrine_rune", "min": [3.0, 2.0], "max": [4.0, 3.0]}],
                "auto_scripts": {
                    "modules": [
                        {"id": "rules", "path": "scripts/rules.at"},
                        {"id": "main", "path": "scripts/main.at"}
                    ],
                    "entry_module": "app::main",
                    "interact_replace_tile": 3
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let pck_file = pck_dir.join("game.pck");
        let man_file = pck_dir.join("manifest.json");
        PckPackager::pack_dir(&src_dir, "w2d16", ExportPlatform::DesktopWin64, "project.json", &pck_file, &man_file).unwrap();
        fs::remove_dir_all(&src_dir).unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load_pck(&pck_file).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::Capture { label: "f0".into() },
                    Game2dAction::ScriptStep { dx: 1.0, dy: 0.0, steps: 20, dt: 0.04 },
                    Game2dAction::ScriptInteract { target_tile: Some([5, 2]) },
                    Game2dAction::ScriptCall { func: "on_hud_score".into(), args_i32: vec![1, 1], args_f32: vec![] },
                    Game2dAction::Capture { label: "f1".into() },
                ],
                &pck_dir.join("out"),
            )
            .unwrap();

        assert!(report.script_loaded);
        assert_eq!(report.script_module_count, 2);
        assert!(report.script_entry_count >= 5);
        assert_eq!(report.script_ticks, 20);
        assert!(report.script_commands_executed >= 2);
        assert_eq!(report.script_state.get("state0").copied(), Some(1.0));
        assert_eq!(report.script_state.get("score").copied(), Some(10.0));
        assert_eq!(report.script_call_results.get("on_hud_score").copied(), Some(110.0));
        assert_eq!(session.map.get_tile(0, 5, 2).unwrap().tile_id, 3);
        assert_ne!(report.captures[0].sha256, report.captures[1].sha256);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_w2d19_adaptive_ui_layout_focus_click_and_multi_resolution() {
        let dir = std::env::temp_dir().join(format!("age_win2d_w2d19_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let rgba = vec![80u8; 32 * 32 * 4];
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "main", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "bg", "atlas": "main", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [
                    {"x": 1, "y": 1, "tile_id": 1},
                    {"x": 2, "y": 1, "tile_id": 1}
                ]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d19_adaptive_ui",
                "tilemap": "map.json",
                "viewport": [1280, 720],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 5.625},
                "player": {"atlas": "main", "rect": [0, 0, 16, 16], "spawn": [2.0, 2.0], "size": [0.7, 0.9], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "ui_tree": {
                    "root": {
                        "id": "modal",
                        "anchor": "center",
                        "min_size": [440.0, 260.0],
                        "kind": { "type": "panel" },
                        "children": [{
                            "id": "margin",
                            "anchor": "full_rect",
                            "kind": { "type": "margin_container", "left": 18.0, "top": 14.0, "right": 18.0, "bottom": 14.0 },
                            "children": [{
                                "id": "vbox",
                                "anchor": "full_rect",
                                "kind": { "type": "vbox_container", "spacing": 10.0 },
                                "children": [
                                    { "id": "hdr", "kind": { "type": "label", "text": "[color=#FFD166]Adaptive UI 19[/color]", "align": "center" } },
                                    { "id": "bar", "min_size": [200.0, 22.0], "kind": { "type": "progress_bar", "value": 40.0, "max_value": 100.0 } },
                                    { "id": "b_play", "focus_mode": "all", "kind": { "type": "button", "label": "Start Game", "action_id": "play" } },
                                    { "id": "b_opts", "focus_mode": "all", "kind": { "type": "button", "label": "Options", "action_id": "options" } }
                                ]
                            }]
                        }]
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let report = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::Capture { label: "ui_1280".into() },
                    Game2dAction::SetViewport { width: 800, height: 480 },
                    Game2dAction::UiFocusMove { dir: [0, 1] },
                    Game2dAction::UiConfirm,
                    Game2dAction::UiSetProgress { id: "bar".into(), value: 90.0 },
                    Game2dAction::UiSetText { id: "hdr".into(), text: "[color=#66E0A3]Resized 800x480[/color]".into() },
                    Game2dAction::Capture { label: "ui_800".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(report.ui_focused_id.as_deref(), Some("b_opts"));
        assert_eq!(report.ui_actions_triggered, vec!["options".to_string()]);
        assert_eq!(report.captures.len(), 2);
        assert_ne!(report.captures[0].sha256, report.captures[1].sha256);

        let b1 = fs::read(&report.captures[0].path).unwrap();
        let b2 = fs::read(&report.captures[1].path).unwrap();
        let img1 = agp::assets::decode_png_bytes(&b1, &report.captures[0].sha256).unwrap();
        let img2 = agp::assets::decode_png_bytes(&b2, &report.captures[1].sha256).unwrap();
        assert_eq!((img1.width, img1.height), (1280, 720));
        assert_eq!((img2.width, img2.height), (800, 480));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d20_node_scripts_bidirectional_commands_ui_and_hot_reload_exports() {
        let dir = std::env::temp_dir().join(format!("age_w2d20_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let mut rgba = vec![40u8; 32 * 32 * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[1] = 120;
            px[3] = 255;
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "main", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [
                    {"id": 1, "name": "grass", "atlas": "main", "rect": [0, 0, 16, 16]},
                    {"id": 2, "name": "trophy", "atlas": "main", "rect": [16, 0, 16, 16]}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [
                    {"x": 1, "y": 1, "tile_id": 1},
                    {"x": 2, "y": 1, "tile_id": 1}
                ]}]
            }))
            .unwrap(),
        )
        .unwrap();

        let script_v1 = r#"fn main() int {
    return 0
}

pub fn on_node_ready(ctx str) str {
    return "ui_set_text|boss_lbl|[color=#FFD166]Boss HP: 100[/color];ui_set_progress|boss_bar|100;set_banner|Encounter Started"
}

pub fn on_ui_cmd(ctx str) str {
    if ctx.contains("event=ui_action:attack") {
        if ctx.contains("boss_hp=100;") {
            return "set_export|boss_hp|60;ui_set_progress|boss_bar|60;ui_set_text|boss_lbl|[color=#FFCC66]Boss HP: 60[/color];play_sfx|sword_hit;set_banner|Strike 1 (-40)"
        }
        if ctx.contains("boss_hp=60;") {
            return "set_export|boss_hp|20;ui_set_progress|boss_bar|20;ui_set_text|boss_lbl|[color=#FF8866]Boss HP: 20[/color];play_sfx|sword_hit;set_banner|Strike 2 (-40)"
        }
        return "set_export|boss_hp|0;ui_set_progress|boss_bar|0;ui_set_text|boss_lbl|[color=#66E0A3]Boss Defeated![/color];play_sfx|sword_hit;emit_signal|BossCtrl|boss_defeated"
    }
    return ""
}

pub fn on_sig_cmd(ctx str) str {
    if ctx.contains("event=signal:boss_defeated") {
        return "set_tile|0|1|1|2;add_gold|50;play_sfx|victory_fanfare;set_banner|Boss Slain (+50g)"
    }
    return ""
}
"#;
        let script_path = dir.join("scripts").join("controller.at");
        fs::write(&script_path, script_v1).unwrap();

        let mut exports = BTreeMap::new();
        exports.insert("boss_hp".to_string(), 100.0f32);
        exports.insert("attack_power".to_string(), 40.0f32);

        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d20_scripting2_test",
                "tilemap": "map.json",
                "hot_reload": true,
                "viewport": [1280, 720],
                "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 5.625},
                "player": {"atlas": "main", "rect": [0, 0, 16, 16], "spawn": [2.0, 2.0], "size": [0.7, 0.9], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "ui_tree": {
                    "root": {
                        "id": "modal",
                        "anchor": "center",
                        "min_size": [440.0, 220.0],
                        "kind": { "type": "panel" },
                        "children": [{
                            "id": "margin",
                            "anchor": "full_rect",
                            "kind": { "type": "margin_container", "left": 16.0, "top": 12.0, "right": 16.0, "bottom": 12.0 },
                            "children": [{
                                "id": "vbox",
                                "anchor": "full_rect",
                                "kind": { "type": "vbox_container", "spacing": 8.0 },
                                "children": [
                                    { "id": "boss_lbl", "kind": { "type": "label", "text": "Init" } },
                                    { "id": "boss_bar", "min_size": [240.0, 22.0], "kind": { "type": "progress_bar", "value": 100.0, "max_value": 100.0 } },
                                    { "id": "btn_atk", "focus_mode": "all", "kind": { "type": "button", "label": "Attack", "action_id": "attack" } }
                                ]
                            }]
                        }]
                    }
                },
                "auto_scripts": {
                    "node_scripts": [{
                        "node_name": "BossCtrl",
                        "script": "scripts/controller.at",
                        "on_ready": "on_node_ready",
                        "on_ui_action": "on_ui_cmd",
                        "on_signal": "on_sig_cmd",
                        "exports": exports
                    }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let r1 = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::Capture { label: "ready".into() },
                    Game2dAction::UiConfirm,
                    Game2dAction::Capture { label: "hit1".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(r1.node_script_exports["BossCtrl"]["boss_hp"], 60.0);
        assert_eq!(r1.node_script_sfx_played, vec!["sword_hit".to_string()]);
        assert_eq!(r1.node_script_banner, "Strike 1 (-40)");
        assert_ne!(r1.captures[0].sha256, r1.captures[1].sha256);

        // Hot-reload controller.at with modified banner and confirm @export boss_hp == 60 is preserved.
        let script_v2 = script_v1.replace("Boss Slain (+50g)", "Reloaded Victory (+50g)");
        fs::write(&script_path, script_v2).unwrap();

        let r2 = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::TriggerHotReload,
                    Game2dAction::UiConfirm,
                    Game2dAction::UiConfirm,
                    Game2dAction::Capture { label: "victory".into() },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert!(r2.hot_reload_count >= 1, "expected hot_reload_count >= 1");
        assert_eq!(r2.node_script_exports["BossCtrl"]["boss_hp"], 0.0);
        assert_eq!(r2.gold, 50);
        assert_eq!(r2.node_script_banner, "Reloaded Victory (+50g)");
        assert!(r2.node_script_sfx_played.contains(&"victory_fanfare".to_string()));
        assert!(r2.signals_dispatched.iter().any(|s| s.signal == "boss_defeated"));
        assert_eq!(session.map.get_tile(0, 1, 1).map(|c| c.tile_id), Some(2));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_w2d21_batcher_stretch_chunk_stream_and_layered_bgm() {
        let dir = std::env::temp_dir().join(format!("age_w2d21_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let rgba = vec![90u8; 32 * 32 * 4];
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "main", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "bg", "atlas": "main", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [
                    {"x": 1, "y": 1, "tile_id": 1},
                    {"x": 20, "y": 20, "tile_id": 1},
                    {"x": 110, "y": 110, "tile_id": 1}
                ]}]
            }))
            .unwrap(),
        )
        .unwrap();

        let mut bgm_targets = BTreeMap::new();
        bgm_targets.insert("explore".to_string(), 0.0f32);
        bgm_targets.insert("combat".to_string(), 1.0f32);

        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "w2d21_perf_and_bgm",
                "tilemap": "map.json",
                "base_viewport": [1280, 720],
                "viewport": [1280, 720],
                "stretch_mode": "canvas_items",
                "stretch_aspect": "keep",
                "chunk_stream": {
                    "chunk_edge_tiles": 16,
                    "load_radius_chunks": 1,
                    "evict_radius_chunks": 2,
                    "max_loads_per_frame": 4
                },
                "layered_bgm": [
                    {"name": "explore", "sound_key": "bgm_exp", "initial_weight": 1.0},
                    {"name": "combat", "sound_key": "bgm_cmb", "initial_weight": 0.0}
                ],
                "camera": {"left": 0.0, "top": 0.0, "width": 16.0, "height": 9.0},
                "player": {"atlas": "main", "rect": [0, 0, 16, 16], "spawn": [24.0, 24.0], "size": [0.7, 0.9], "radius": 0.25, "speed": 40.0, "jump_impulse": 9.0},
                "ui_tree": {
                    "root": {
                        "id": "modal",
                        "anchor": "center",
                        "min_size": [420.0, 180.0],
                        "kind": { "type": "panel" },
                        "children": [{
                            "id": "lbl",
                            "kind": { "type": "label", "text": "[color=#FFD166]W2D-21 Stretch+Batch[/color]" }
                        }]
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Window2dSession::load(&dir).unwrap();
        let r1 = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::RunBatchBenchmark {
                        sprite_count: 10_000,
                        atlas_count: 3,
                    },
                    Game2dAction::SetBgmLayers {
                        targets: bgm_targets,
                        fade_sec: 1.0,
                    },
                    Game2dAction::StepBgm { dt: 0.1, steps: 10 },
                    Game2dAction::SetViewport {
                        width: 1600,
                        height: 720,
                    },
                    Game2dAction::Move {
                        dx: 1.0,
                        dy: 1.0,
                        steps: 10,
                        dt: 0.1,
                    },
                    Game2dAction::Capture {
                        label: "keep_1600".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(r1.batch_items_submitted, 10_000);
        assert!(r1.batch_draw_calls <= 6);
        assert!(r1.batch_savings_ratio >= 0.99);
        assert!(r1.stretch_letterboxed);
        assert_eq!(r1.stretch_render_rect, [160.0, 0.0, 1280.0, 720.0]);
        assert!(r1.active_streamed_chunks >= 4);
        assert!(r1.bgm_layer_weights["combat"] >= 0.99);
        assert!(r1.bgm_layer_weights["explore"] <= 0.01);

        let r2 = session
            .run_script(
                &gpu,
                &[
                    Game2dAction::SetStretchMode {
                        mode: StretchMode2d::CanvasItems,
                        aspect: StretchAspect2d::Expand,
                    },
                    Game2dAction::SetViewport {
                        width: 800,
                        height: 480,
                    },
                    Game2dAction::Capture {
                        label: "expand_800".into(),
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert!(!r2.stretch_letterboxed);
        assert_eq!(r2.stretch_render_rect, [0.0, 0.0, 800.0, 480.0]);
        let _ = fs::remove_dir_all(&dir);
    }

#[test]
fn test_w2d25_multi_zone_cozy_rpg_pure_auto_scripts() {
    let dir = std::env::temp_dir().join(format!("age_w2d25_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let mut rgba = vec![50u8; 64 * 32 * 4];
    for y in 0..32u32 {
        for x in 32..64u32 {
            let i = ((y * 64 + x) * 4) as usize;
            rgba[i] = 200;
            rgba[i + 1] = 160;
            rgba[i + 2] = 60;
            rgba[i + 3] = 255;
        }
    }
    let png = agp::assets::encode_png_rgba(64, 32, &rgba).unwrap();
    fs::write(dir.join("atlas.png"), &png).unwrap();

    let mut pf_rgba = vec![235u8; 704 * 64 * 4];
    for px in pf_rgba.chunks_exact_mut(4) {
        px[0] = 235;
        px[1] = 210;
        px[2] = 140;
        px[3] = 255;
    }
    fs::write(
        dir.join("pasture_festival.png"),
        agp::assets::encode_png_rgba(704, 64, &pf_rgba).unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "main", "path": "atlas.png", "width": 64, "height": 32}],
            "tiles": [
                {"id": 1, "name": "grass", "atlas": "main", "rect": [0, 0, 32, 32]},
                {"id": 2, "name": "gold_floor", "atlas": "main", "rect": [32, 0, 32, 32]}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("farm.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": [
                {"x": 1, "y": 1, "tile_id": 1},
                {"x": 2, "y": 1, "tile_id": 1},
                {"x": 3, "y": 1, "tile_id": 1}
            ]}]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("pasture.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": [
                {"x": 1, "y": 1, "tile_id": 2},
                {"x": 2, "y": 1, "tile_id": 1}
            ]}]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("scripts/cozy.at"),
        r#"pub fn on_ready(ctx str) str {
    return "ui_set_text|hud_lbl|Farm Ready;set_bgm|farm|0.0"
}

pub fn on_interact(ctx str) str {
    return "set_tile|0|2|1|2;add_gold|40;set_banner|Harvested"
}

pub fn on_ui_action(ctx str) str {
    if ctx.contains("event=ui_action:go_pasture") {
        return "warp_zone|bamboo_pasture|2.0|1.5;animal_feed_pet|all;sleep_day;animal_collect|all;artisan_load|all;artisan_advance|5.0;artisan_collect|all;set_banner|RanchDone"
    }
    if ctx.contains("event=ui_action:cook_and_fair") {
        return "cook_dish|bamboo_tea_cake;set_dusk|1;set_bgm|festival|0.0;fair_fill_best;fair_judge|moon_festival;save_slot|s1;load_slot|s1;warp_zone|farm|2.0|1.5;set_banner|FairWon"
    }
    return ""
}
"#,
    )
    .unwrap();

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "w2d25_pure_auto_cozy",
            "tilemap": "farm.json",
            "initial_map": "farm",
            "viewport": [640, 360],
            "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 4.5},
            "player": {"atlas": "main", "rect": [0, 0, 32, 32], "spawn": [2.0, 1.5], "size": [0.7, 0.9], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "extra_atlases": {"pasture_festival": "pasture_festival.png"},
            "zones": {
                "farm": {"tilemap": "farm.json", "spawn": [2.0, 1.5], "bgm_layer": "farm"},
                "bamboo_pasture": {
                    "tilemap": "pasture.json",
                    "spawn": [2.0, 1.5],
                    "bgm_layer": "pasture",
                    "props": [{
                        "id": "press_prop",
                        "atlas": "pasture_festival",
                        "rect": [384, 0, 64, 64],
                        "world_pos": [3.5, 1.5],
                        "size": [1.0, 1.0],
                        "foot_y": 2.0
                    }]
                }
            },
            "layered_bgm": [
                {"name": "farm", "sound_key": "bgm_f", "initial_weight": 1.0},
                {"name": "pasture", "sound_key": "bgm_p", "initial_weight": 0.0},
                {"name": "festival", "sound_key": "bgm_m", "initial_weight": 0.0}
            ],
            "items": [
                {"id": "fresh_milk", "name": "Milk", "max_stack": 99, "sell_price": 120, "edible": true, "tool_kind": null},
                {"id": "artisan_cheese", "name": "Cheese", "max_stack": 99, "sell_price": 240, "edible": true, "tool_kind": null},
                {"id": "tea_leaf", "name": "Tea Leaf", "max_stack": 99, "sell_price": 50, "edible": false, "tool_kind": null},
                {"id": "bamboo_tea_cake", "name": "Tea Cake", "max_stack": 99, "sell_price": 220, "edible": true, "tool_kind": null},
                {"id": "golden_pumpkin", "name": "Pumpkin", "max_stack": 99, "sell_price": 200, "edible": false, "tool_kind": null},
                {"id": "river_carp", "name": "Carp", "max_stack": 99, "sell_price": 190, "edible": false, "tool_kind": null},
                {"id": "spirit_crystal", "name": "Crystal", "max_stack": 99, "sell_price": 250, "edible": false, "tool_kind": null}
            ],
            "item_categories": {
                "fresh_milk": "animal_product",
                "artisan_cheese": "artisan",
                "bamboo_tea_cake": "cooking",
                "golden_pumpkin": "crop",
                "river_carp": "fish",
                "spirit_crystal": "mineral"
            },
            "initial_inventory": [
                {"item_id": "tea_leaf", "count": 2, "quality": "gold"},
                {"item_id": "golden_pumpkin", "count": 2, "quality": "gold"},
                {"item_id": "river_carp", "count": 2, "quality": "gold"},
                {"item_id": "spirit_crystal", "count": 2, "quality": "iridium"}
            ],
            "animal_defs": [{
                "id": "dairy_cow",
                "name": "Dairy Cow",
                "species": "cow",
                "produce_item": "fresh_milk",
                "deluxe_produce_item": "fresh_milk",
                "produce_interval_days": 1,
                "buy_price": 500
            }],
            "livestock": [{
                "id": "cow_1",
                "def_id": "dairy_cow",
                "name": "Bella",
                "zone": "bamboo_pasture",
                "pos": [2.5, 1.5]
            }],
            "artisan_stations": [{
                "id": "cheese_press",
                "label": "Cheese Press",
                "zone": "bamboo_pasture",
                "pos": [3.5, 1.5],
                "input_item": "fresh_milk",
                "output_item": "artisan_cheese",
                "process_hours": 4.0
            }],
            "cooking_recipes": [{
                "id": "bamboo_tea_cake",
                "name": "Bamboo Tea Cake",
                "ingredients": [{"item_id": "tea_leaf", "count": 1}],
                "output_item": "bamboo_tea_cake",
                "stamina_restore": 25,
                "hp_restore": 10,
                "buff": ["speed_boost", 0.30, 120.0]
            }],
            "festivals": [{
                "id": "moon_festival",
                "name": "Moon Festival",
                "season": "autumn",
                "day": 16,
                "zone": "moon_festival",
                "description": "Autumn Fair",
                "grand_prize_gold": 1000
            }],
            "ui_tree": {
                "root": {
                    "id": "hud_lbl",
                    "kind": { "type": "label", "text": "Init" }
                }
            },
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "CozyCtrl",
                    "script": "scripts/cozy.at",
                    "on_ready": "on_ready",
                    "on_interact": "on_interact",
                    "on_ui_action": "on_ui_action"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::TriggerNodeInteract { arg: None },
                Game2dAction::DispatchUiAction { action: "go_pasture".into() },
                Game2dAction::Capture { label: "pasture".into() },
                Game2dAction::DispatchUiAction { action: "cook_and_fair".into() },
                Game2dAction::Capture { label: "farm_after".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert_eq!(rep.zone_count, 2);
    assert_eq!(rep.visited_zones, vec!["bamboo_pasture".to_string(), "farm".to_string()]);
    assert_eq!(rep.current_map, "farm");
    assert_eq!(session.map.get_tile(0, 2, 1).map(|c| c.tile_id), Some(2));
    assert_eq!(rep.livestock_collected, 1);
    assert_eq!(rep.artisan_collected, 1);
    assert_eq!(rep.cooked_dishes_count, 1);
    assert!(rep.active_buff_speed_mult >= 1.25);
    assert!(rep.last_fair_score >= 90, "score={}", rep.last_fair_score);
    assert_eq!(rep.last_fair_rank, "First");
    assert_eq!(rep.gold, 1040);
    assert!(rep.save_verified);
    assert!(rep.bgm_layer_weights["festival"] >= 0.99);
    assert_ne!(rep.captures[0].sha256, rep.captures[1].sha256);
    let _ = fs::remove_dir_all(&dir);
}

fn write_test_wav(path: &Path) {
    let sample_rate: u32 = 22050;
    let num_samples: u32 = 2205;
    let data_bytes = num_samples * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..num_samples {
        let s = ((i as f32 * 0.08).sin() * 8000.0) as i16;
        buf.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, buf).unwrap();
}

#[test]
fn test_p7a_ui_icons_grid_farming_rain_disk_save_and_fade_warp() {
    let dir = std::env::temp_dir().join(format!("age_win2d_p7a_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();
    fs::create_dir_all(dir.join("audio")).unwrap();

    let mut rgba = vec![0u8; 32 * 32 * 4];
    for y in 0..32u32 {
        for x in 0..32u32 {
            let idx = ((y * 32 + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(if x < 16 {
                &[76, 175, 80, 255]
            } else {
                &[250, 200, 65, 255]
            });
        }
    }
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(32, 32, &rgba).unwrap()).unwrap();
    write_test_wav(&dir.join("audio/farm.wav"));

    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [
                {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]},
                {"id": 2, "name": "soil_wet_0", "atlas": "a", "rect": [16, 0, 16, 16]}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut cells = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    for name in ["farm.json", "town.json"] {
        fs::write(
            dir.join(name),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
    }

    fs::write(
        dir.join("scripts/farm.at"),
        r#"pub fn on_ready(ctx str) str {
    return "farm_hoe;farm_plant|parsnip;farm_water;set_weather|rain;sleep_day;farm_harvest;ship_item|parsnip|1;sleep_day;select_hotbar|2;sync_inv_ui;float_text|+35G|#ffd447;play_sfx|sfx_farm;save_slot|slot_p7a;load_slot|slot_p7a;fade_warp|town"
}
"#,
    )
    .unwrap();

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P7-A Farm Test",
            "tilemap": "farm.json",
            "initial_map": "farm",
            "viewport": [640, 360],
            "initial_gold": 100,
            "save_dir": "saves",
            "sound_assets": { "sfx_farm": "audio/farm.wav" },
            "extra_atlases": { "a": "atlas.png" },
            "zones": {
                "farm": {"tilemap": "farm.json", "spawn": [2.5, 2.5]},
                "town": {"tilemap": "town.json", "spawn": [3.5, 3.5]}
            },
            "item_icons": {
                "parsnip_seed": {"atlas": "a", "rect": [0, 0, 16, 16]},
                "parsnip": {"atlas": "a", "rect": [16, 0, 16, 16]}
            },
            "crop_defs": [{
                "id": "parsnip",
                "seed_item": "parsnip_seed",
                "harvest_item": "parsnip",
                "days_per_stage": 1,
                "atlas": "a",
                "stages": [[0, 0, 16, 16], [16, 0, 16, 16]],
                "sell_gold": 35
            }],
            "items": [
                {"id": "parsnip_seed", "name": "Parsnip Seed", "max_stack": 99, "sell_price": 10, "edible": false, "tool_kind": null},
                {"id": "parsnip", "name": "Parsnip", "max_stack": 99, "sell_price": 35, "edible": true, "tool_kind": null}
            ],
            "initial_inventory": [{"item_id": "parsnip_seed", "count": 5, "quality": "normal"}],
            "player": {"spawn": [2.5, 2.5], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 4.5},
            "ui_tree": {
                "root": {
                    "id": "root",
                    "kind": { "type": "vbox_container", "spacing": 4.0 },
                    "children": [
                        {"id": "hud_top", "kind": { "type": "label", "text": "{gold}G {weather} D{day}" }},
                        {"id": "hot_slot_0", "kind": { "type": "item_slot", "action_id": "hot_0" }},
                        {"id": "inv_slot_0", "kind": { "type": "item_slot", "action_id": "inv_0" }},
                        {"id": "portrait_tex", "kind": { "type": "texture_rect", "atlas": "a", "rect": [0, 0, 16, 16] }}
                    ]
                }
            },
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "FarmCtrl",
                    "script": "scripts/farm.at",
                    "on_ready": "on_ready"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::Step { dt: 0.05, steps: 20 },
                Game2dAction::Capture { label: "p7a".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert_eq!(rep.farm_harvested_count, 1);
    assert_eq!(rep.gold, 135);
    assert_eq!(rep.weather, "Rain");
    assert_eq!(rep.hotbar_slot, 2);
    assert!(rep.floating_texts_spawned >= 1);
    assert_eq!(rep.sounds_loaded, 1);
    assert!(rep.save_verified);
    let disk_path = rep.disk_save_path.as_ref().expect("disk_save_path");
    assert!(Path::new(disk_path).exists(), "save file missing on disk: {disk_path}");
    assert_eq!(rep.current_map, "town", "fade_warp should finish into town");
    let hud_label = session
        .ui_tree
        .as_ref()
        .and_then(|t| t.find("hud_top"))
        .and_then(|n| match &n.kind {
            agp::gameplay2d::ControlKind2d::Label { text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let expanded = session.expand_ui_template(&hud_label);
    assert!(expanded.contains("135G"), "expected expanded template in {expanded}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p7b_npc_dialogue_gifting_shop_and_quests() {
    let dir = std::env::temp_dir().join(format!("age_win2d_p7b_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let rgba = vec![140u8; 32 * 32 * 4];
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(32, 32, &rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut cells = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    fs::write(
        dir.join("town.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("scripts/town.at"),
        r#"pub fn on_ready(ctx str) str {
    return "npc_talk|li_po;dialogue_choose|0;npc_gift|li_po|golden_melon;shop_buy|parsnip_seed|2;shop_sell|parsnip|1;quest_advance|q_elder|1;quest_claim|q_elder"
}
"#,
    )
    .unwrap();

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P7-B Town Test",
            "tilemap": "town.json",
            "initial_map": "town",
            "viewport": [640, 360],
            "initial_gold": 200,
            "extra_atlases": { "a": "atlas.png" },
            "zones": {"town": {"tilemap": "town.json", "spawn": [2.5, 2.5]}},
            "items": [
                {"id": "golden_melon", "name": "Golden Melon", "max_stack": 99, "sell_price": 80, "edible": true, "tool_kind": null},
                {"id": "parsnip_seed", "name": "Parsnip Seed", "max_stack": 99, "sell_price": 10, "edible": false, "tool_kind": null},
                {"id": "parsnip", "name": "Parsnip", "max_stack": 99, "sell_price": 35, "edible": true, "tool_kind": null}
            ],
            "initial_inventory": [
                {"item_id": "golden_melon", "count": 4, "quality": "normal"},
                {"item_id": "parsnip", "count": 2, "quality": "normal"}
            ],
            "npcs": [{
                "id": "li_po",
                "name": "Elder Li",
                "atlas": "a",
                "rect": [0, 0, 16, 16],
                "map_id": "town",
                "pos": [3.0, 2.5],
                "schedule": [{"start_minute": 360, "map_id": "town", "target_cell": [5, 5]}]
            }],
            "npc_friendships": [{
                "npc_id": "li_po",
                "display_name": "Elder Li",
                "loved": ["golden_melon"],
                "portrait_atlas": "a",
                "portrait_rect": [16, 0, 16, 16]
            }],
            "dialogues": {
                "li_po": {
                    "root": "greet",
                    "nodes": {
                        "greet": {
                            "id": "greet",
                            "speaker": "Elder Li",
                            "text": "Welcome to WindRest Town.",
                            "choices": [{
                                "text": "Happy to help!",
                                "next_node": "thanks",
                                "effects": [
                                    {"op": "set_flag", "flag": "met_elder"},
                                    {"op": "friendship_delta", "delta": 20}
                                ]
                            }]
                        },
                        "thanks": {
                            "id": "thanks",
                            "speaker": "Elder Li",
                            "text": "Take care of the valley.",
                            "choices": []
                        }
                    }
                }
            },
            "shop_catalog": [
                {"item_id": "parsnip_seed", "buy_price": 20, "sell_price": 10},
                {"item_id": "parsnip", "buy_price": 60, "sell_price": 35}
            ],
            "quests": [{
                "id": "q_elder",
                "title": "Elder Harvest",
                "description": "Help Elder Li.",
                "goal_count": 1,
                "progress": 0,
                "reward_gold": 150,
                "claimed": false
            }],
            "player": {"spawn": [2.5, 2.5], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 4.5},
            "ui_tree": {
                "root": {
                    "id": "dlg_box",
                    "kind": { "type": "vbox_container", "spacing": 4.0 },
                    "children": [
                        {"id": "dlg_portrait", "kind": { "type": "texture_rect", "atlas": "a", "rect": [0, 0, 16, 16] }},
                        {"id": "dlg_speaker", "kind": { "type": "label", "text": "" }},
                        {"id": "dlg_text", "kind": { "type": "label", "text": "" }},
                        {"id": "dlg_choice_0", "kind": { "type": "button", "label": "0", "action_id": "choice_0" }}
                    ]
                }
            },
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "TownCtrl",
                    "script": "scripts/town.at",
                    "on_ready": "on_ready"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::Step { dt: 0.05, steps: 20 },
                Game2dAction::Capture { label: "p7b".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert!(rep.dialogue_lines_shown >= 2);
    assert!(rep.dialogue_flags.contains(&"met_elder".to_string()));
    assert!(rep.npc_hearts.get("li_po").copied().unwrap_or(0) >= 1);
    assert_eq!(rep.shop_transactions, 2);
    assert_eq!(rep.quests_completed, 1);
    assert_eq!(rep.quests_claimed, 1);
    // 200 - 2*20 + 35 + 150 = 345
    assert_eq!(rep.gold, 345);
    assert!(rep.npc_positions["li_po"][0] > 3.1, "NPC should walk toward [5,5]");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p7c_fishing_minigame_and_cave_combat() {
    let dir = std::env::temp_dir().join(format!("age_win2d_p7c_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let rgba = vec![90u8; 32 * 32 * 4];
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(32, 32, &rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "stone", "atlas": "a", "rect": [0, 0, 16, 16]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut cells = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    fs::write(
        dir.join("cave.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("scripts/adv.at"),
        r#"pub fn on_ready(ctx str) str {
    return "fish_cast|river_crucian"
}
"#,
    )
    .unwrap();

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P7-C Fishing & Cave Test",
            "tilemap": "cave.json",
            "initial_map": "cave",
            "viewport": [640, 360],
            "extra_atlases": { "a": "atlas.png" },
            "zones": {"cave": {"tilemap": "cave.json", "spawn": [2.5, 2.5]}},
            "items": [
                {"id": "river_crucian", "name": "River Crucian", "max_stack": 99, "sell_price": 45, "edible": true, "tool_kind": null},
                {"id": "earth_crystal", "name": "Earth Crystal", "max_stack": 99, "sell_price": 50, "edible": false, "tool_kind": null}
            ],
            "enemies": [{
                "id": "cave_slime_1",
                "name": "Cave Slime",
                "zone": "cave",
                "pos": [3.2, 2.5],
                "atlas": "a",
                "rect": [0, 0, 16, 16],
                "size": [1.0, 1.0],
                "max_hp": 30,
                "speed": 0.4,
                "aggro_radius": 2.0,
                "loot_item": "earth_crystal",
                "loot_gold": 15,
                "floor": 1
            }],
            "player": {"spawn": [2.5, 2.5], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 4.5},
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "AdvCtrl",
                    "script": "scripts/adv.at",
                    "on_ready": "on_ready"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    // Run 1 step so on_ready fires fish_cast from Auto script
    session
        .run_script(&gpu, &[Game2dAction::Step { dt: 0.016, steps: 1 }], &dir.join("out"))
        .unwrap();
    assert_eq!(session.fishing.phase, agp::gameplay2d::FishingPhase::Casting);
    // Advance until bite, hook, and track fish until caught
    for _ in 0..360 {
        if session.fishing.phase == agp::gameplay2d::FishingPhase::BiteAlert {
            session.fishing.hook_bite();
        }
        let hold = session.fishing.bar_pos < session.fishing.fish_pos;
        session.step_fishing(0.05, hold);
        if session.fish_caught_count >= 1 {
            break;
        }
    }
    assert_eq!(session.fish_caught_count, 1, "expected fish caught");

    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::MeleeSwing { damage: 35, range: 2.0 },
                Game2dAction::Step { dt: 0.05, steps: 25 },
                Game2dAction::Capture { label: "p7c".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert_eq!(rep.enemies_defeated, 1);
    assert!(rep.loot_collected_count >= 1);
    assert_eq!(rep.gold, 15);
    session.mine_descend();
    assert_eq!(session.mine_floor, 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p8a_generic_kv_scene_nodes_raycast_and_sandbox() {
    let dir = std::env::temp_dir().join("age_w2d_p8a_kv_nodes_sandbox");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let mut atlas = vec![0u8; 32 * 32 * 4];
    for p in atlas.chunks_exact_mut(4) {
        p.copy_from_slice(&[88, 176, 120, 255]);
    }
    fs::write(
        dir.join("atlas.png"),
        agp::assets::encode_png_rgba(32, 32, &atlas).unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "tile_px": 16,
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [
                {"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16], "solid": false},
                {"id": 2, "name": "wall", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true}
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let mut cells = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            let tid = if x == 5 && y == 2 { 2 } else { 1 };
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": tid}));
        }
    }
    fs::write(
        dir.join("arena.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("scripts/arena.at"),
        r#"fn main() int {
    return 0
}

pub fn on_ready(ctx str) str {
    return "kv_set|score|10;kv_add|hp|-25;node_spawn|orb|a|0|0|16|16|1.5|2.5|2;node_move|orb|0.5|0;node_set_rot|orb|0.5;node_set_modulate|orb|#FF8844;node_tween|orb|3.5|2.5|0.2;physics_raycast|laser|2.0|2.5|1.0|0.0|6.0;cam_shake|0.4;kv_save|slot1"
}

pub fn on_ui_action(ctx str) str {
    if ctx.contains("event=ui_action:reset_kv;") {
        return "kv_set|score|0;node_free|orb"
    }
    if ctx.contains("event=ui_action:reload_kv;") {
        return "kv_load|slot1"
    }
    if ctx.contains("event=ui_action:trigger_crash;") {
        let z = 0
        let boom = 1 / z
        if boom > 0 {
            return "kv_set|never|1"
        }
    }
    return ""
}
"#,
    )
    .unwrap();

    let p8a_ui = {
        use agp::gameplay2d::{ControlKind2d, ControlNode2d, TextAlign2d, UiTheme2d, UiTree2d};
        UiTree2d::new(
            ControlNode2d::new(
                "hud_label",
                ControlKind2d::Label {
                    text: "HP:{kv.hp} S:{kv.score} Ray:{kv.ray.laser.hit}".into(),
                    align: TextAlign2d::Left,
                    line_height: Some(22.0),
                },
            ),
            UiTheme2d::dark_slate(),
        )
    };
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P8-A Scripting 3.0",
            "tilemap": "arena.json",
            "viewport": [640, 360],
            "save_dir": "saves",
            "sandbox_scripts": true,
            "initial_kv": {"hp": "100", "score": "0"},
            "extra_atlases": {"a": "atlas.png"},
            "player": {"spawn": [2.0, 2.5], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 4.5},
            "ui_tree": p8a_ui,
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "ArenaCtrl",
                    "script": "scripts/arena.at",
                    "on_ready": "on_ready",
                    "on_ui_action": "on_ui_action"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    assert_eq!(session.script_kv.get("score").map(String::as_str), Some("10"));
    assert_eq!(session.script_kv.get("hp").map(String::as_str), Some("75"));
    assert_eq!(
        session.script_kv.get("ray.laser.hit").map(String::as_str),
        Some("1")
    );
    assert!(session.scene_tree.iter_preorder().iter().any(|&id| {
        session
            .scene_tree
            .get(id)
            .is_some_and(|n| n.name == "orb")
    }));
    assert!(session
        .expand_ui_template("HP:{kv.hp} S:{kv.score}")
        .contains("HP:75 S:10"));

    // Reset + NodeFree, then KvLoad restore, then trigger sandboxed panic
    session.step_fixed(1.0 / 30.0, [0.0, 0.0], false).unwrap();
    assert!(session.fixed_ticks >= 2);
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::DispatchUiAction { action: "reset_kv".into() },
                Game2dAction::DispatchUiAction { action: "reload_kv".into() },
                Game2dAction::DispatchUiAction { action: "trigger_crash".into() },
                Game2dAction::Step { dt: 0.016, steps: 2 },
                Game2dAction::Capture { label: "p8a".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert_eq!(rep.script_kv.get("score").map(String::as_str), Some("10"));
    assert!(rep.disk_save_path.is_some());
    assert!(rep.last_script_error.is_some());
    assert!(rep.script_error_count >= 1);
    assert!(rep.unified_ysort_items == 0); // orb was freed by reset_kv
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p8b_ui2_controls_drag_drop_minimap_and_unified_ysort() {
    let dir = std::env::temp_dir().join("age_w2d_p8b_ui2_minimap_ysort");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let mut atlas = vec![0u8; 32 * 32 * 4];
    for p in atlas.chunks_exact_mut(4) {
        p.copy_from_slice(&[210, 180, 90, 255]);
    }
    fs::write(
        dir.join("atlas.png"),
        agp::assets::encode_png_rgba(32, 32, &atlas).unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "tile_px": 16,
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16], "solid": false}]
        }))
        .unwrap(),
    )
    .unwrap();

    let mut cells = Vec::new();
    for y in 0..6 {
        for x in 0..8 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    fs::write(
        dir.join("farm.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("scripts/ui2.at"),
        r#"fn main() int {
    return 0
}
pub fn on_ready(ctx str) str {
    return "node_spawn|statue_a|a|0|0|16|16|2.0|1.5|0;node_spawn|statue_b|a|0|0|16|16|3.0|3.5|0"
}
pub fn on_ui_action(ctx str) str {
    return ""
}
"#,
    )
    .unwrap();

    let ui_tree = {
        use agp::gameplay2d::{AnchorPreset, ControlKind2d, ControlNode2d, TextAlign2d, UiTheme2d, UiTree2d};
        let scroll = ControlNode2d::new(
            "almanac_scroll",
            ControlKind2d::ScrollContainer {
                scroll_y: 0.0,
                step_px: 20.0,
            },
        )
        .with_min_size(240.0, 70.0)
        .with_children((0..5).map(|i| {
            ControlNode2d::new(
                format!("alm_{i}"),
                ControlKind2d::Label {
                    text: format!("Crop {i}"),
                    align: TextAlign2d::Left,
                    line_height: Some(26.0),
                },
            )
            .with_font_scale(0.85)
        }).collect());

        let tab_main = ControlNode2d::new("tab_main", ControlKind2d::VBoxContainer { spacing: 6.0 })
            .with_anchor(AnchorPreset::FullRect)
            .with_children(vec![
                ControlNode2d::new(
                    "vol_slider",
                    ControlKind2d::Slider {
                        value: 50.0,
                        min: 0.0,
                        max: 100.0,
                        step: 10.0,
                        action_id: "bgm_vol".into(),
                    },
                ),
                ControlNode2d::new(
                    "name_edit",
                    ControlKind2d::LineEdit {
                        text: "Farm".into(),
                        placeholder: "Name".into(),
                        max_len: 16,
                        action_id: "farm_name".into(),
                    },
                ),
                ControlNode2d::new("bag_row", ControlKind2d::HBoxContainer { spacing: 8.0 })
                    .with_children(vec![
                        ControlNode2d::new(
                            "bag_0",
                            ControlKind2d::ItemSlot {
                                atlas: String::new(),
                                rect: [0; 4],
                                count: 0,
                                quality_color: None,
                                selected: false,
                                action_id: "bag_0".into(),
                                hotkey_hint: None,
                            },
                        ),
                        ControlNode2d::new(
                            "bag_1",
                            ControlKind2d::ItemSlot {
                                atlas: String::new(),
                                rect: [0; 4],
                                count: 0,
                                quality_color: None,
                                selected: false,
                                action_id: "bag_1".into(),
                                hotkey_hint: None,
                            },
                        ),
                    ]),
            ]);

        let root = ControlNode2d::new(
            "settings_panel",
            ControlKind2d::Panel { style: None },
        )
        .with_anchor(AnchorPreset::TopLeft)
        .with_offset([16.0, 16.0, 320.0, 260.0])
        .with_children(vec![ControlNode2d::new(
            "tabs",
            ControlKind2d::TabContainer {
                active_tab: 0,
                tab_titles: vec!["Settings".into(), "Almanac".into()],
                action_id: "tabs".into(),
            },
        )
        .with_anchor(AnchorPreset::FullRect)
        .with_children(vec![tab_main, scroll])]);
        UiTree2d::new(root, UiTheme2d::cozy_wood())
    };

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P8-B UI2 Minimap YSort",
            "tilemap": "farm.json",
            "viewport": [640, 360],
            "extra_atlases": {"a": "atlas.png"},
            "minimap": {"enabled": true},
            "items": [{"id": "turnip", "name": "Turnip", "max_stack": 99, "sell_price": 60, "edible": true, "tool_kind": null}],
            "item_icons": {"turnip": {"atlas": "a", "rect": [0, 0, 16, 16]}},
            "initial_inventory": [{"item_id": "turnip", "count": 3, "quality": "normal"}],
            "enemies": [{
                "id": "slime_1", "name": "Slime", "zone": "main", "pos": [4.0, 2.5],
                "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0],
                "max_hp": 30, "speed": 0.2, "aggro_radius": 2.0, "loot_gold": 5, "floor": 1
            }],
            "player": {"spawn": [2.0, 2.5], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 4.5},
            "ui_tree": ui_tree,
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "Ui2Ctrl",
                    "script": "scripts/ui2.at",
                    "on_ready": "on_ready",
                    "on_ui_action": "on_ui_action"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let layout = session.ui_tree.as_ref().unwrap().compute_layout([640.0, 360.0]);
    let b0 = layout.rects["bag_0"].center();
    let b1 = layout.rects["bag_1"].center();
    let le = layout.rects["name_edit"].center();

    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::UiHover { px: b0 },
                Game2dAction::UiDragDrop { from_px: b0, to_px: b1 },
                Game2dAction::UiClick { px: le },
                Game2dAction::UiTypeText { text: "X".into() },
                Game2dAction::Capture { label: "p8b_on".into() },
                Game2dAction::SetMinimapEnabled { enabled: false },
                Game2dAction::Capture { label: "p8b_off".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert_eq!(rep.ui_drag_swaps, 1);
    assert!(session.backpack.slots[0].is_none());
    assert_eq!(
        session.backpack.slots[1].as_ref().map(|s| (s.item_id.as_str(), s.count)),
        Some(("turnip", 3))
    );
    assert!(rep.unified_ysort_items >= 3);
    assert!(!rep.minimap_rendered); // last capture had minimap disabled
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p9_scripting35_timers_areas_projectiles_lights_particles_audio_i18n_and_platformer() {
    let dir = std::env::temp_dir().join("age_w2d_p9_scripting35_platformer");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let mut atlas = vec![0u8; 32 * 32 * 4];
    for p in atlas.chunks_exact_mut(4) {
        p.copy_from_slice(&[220, 195, 110, 255]);
    }
    fs::write(
        dir.join("atlas.png"),
        agp::assets::encode_png_rgba(32, 32, &atlas).unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "tile_px": 16,
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [
                {"id": 1, "name": "air_bg", "atlas": "a", "rect": [0, 0, 16, 16], "solid": false},
                {"id": 2, "name": "brick", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true}
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let mut cells = Vec::new();
    for x in 0..10 {
        cells.push(serde_json::json!({"x": x, "y": 5, "tile_id": 2}));
    }
    for y in 1..5 {
        cells.push(serde_json::json!({"x": 7, "y": y, "tile_id": 2}));
    }
    fs::write(
        dir.join("level.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "terrain", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        dir.join("scripts/p9.at"),
        r#"fn main() int {
    return 0
}

pub fn on_ready(ctx str) str {
    return "timer_start|boot_t|0.05;area_spawn|gem_zone|3.5|4.0|0.8|1.5;light_spawn|torch|2.0|3.5|3.0|1.0|0.85|0.4|1.2;particles_burst|dust|2.0|4.0|8|soil;node_spawn|bolt|a|0|0|16|16|4.0|3.5|1;node_vel|bolt|12.0|0.0|2.0;audio_bus_vol|music|0.35;play_sfx_at|sfx_jump|2.0|4.0;nav_find_path|1|4|5|4;set_locale|zh_CN"
}

pub fn on_timer(ctx str) str {
    if ctx.contains("event=timer:boot_t;") {
        return "kv_set|timer_ok|1;light_move|torch|3.5|3.5"
    }
    return ""
}

pub fn on_area_enter(ctx str) str {
    if ctx.contains("event=area_enter:gem_zone;") {
        return "kv_set|area_ok|1;emit_signal|Ctrl|coin_picked"
    }
    return ""
}

pub fn on_signal(ctx str) str {
    if ctx.contains("proj_hit:bolt") || ctx.contains("coin_picked") {
        return "kv_set|sig_ok|1"
    }
    return ""
}
"#,
    )
    .unwrap();

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P9 Runtime 3.5 Platformer",
            "tilemap": "level.json",
            "viewport": [640, 360],
            "extra_atlases": {"a": "atlas.png"},
            "nav_enabled": true,
            "i18n": {
                "default_locale": "en",
                "active_locale": "en",
                "tables": {
                    "en": {"hud.greet": "Hello"},
                    "zh_CN": {"hud.greet": "你好"}
                }
            },
            "character_body": {"motion_mode": "grounded", "gravity": 22.0, "jump_speed": 10.0},
            "player": {"spawn": [2.0, 4.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 10.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "Ctrl",
                    "script": "scripts/p9.at",
                    "on_ready": "on_ready",
                    "on_timer": "on_timer",
                    "on_area_enter": "on_area_enter",
                    "on_signal": "on_signal"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::Step { steps: 10, dt: 1.0 / 60.0 },
                Game2dAction::Jump { impulse: None },
                Game2dAction::Move { dx: 1.0, dy: 0.0, steps: 35, dt: 1.0 / 60.0 },
                Game2dAction::Capture { label: "p9_runtime".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert!(rep.platformer_active);
    assert!(rep.player_pos[0] > 3.2, "expected player to move right, got {:?}", rep.player_pos);
    assert!(rep.timers_fired >= 1, "expected timer_start to fire");
    assert_eq!(rep.script_kv.get("timer_ok").map(String::as_str), Some("1"));
    assert!(rep.area_enter_events >= 1, "expected area_spawn enter");
    assert_eq!(rep.script_kv.get("area_ok").map(String::as_str), Some("1"));
    assert!(rep.node_kinematics_hits >= 1, "expected projectile wall hit");
    assert!(rep.signals_bridged_to_scripts >= 1, "expected bridged SignalBus2D signal");
    assert_eq!(rep.script_kv.get("sig_ok").map(String::as_str), Some("1"));
    assert!(rep.dynamic_lights_count >= 1);
    assert!(rep.spatial_sfx_played >= 1);
    assert!((rep.audio_bus_volumes.get("bgm").copied().unwrap_or(1.0) - 0.35).abs() < 0.02);
    assert_eq!(rep.active_locale, "zh_CN");
    assert_eq!(session.expand_ui_template("{tr.hud.greet}"), "你好");
    assert!(
        rep.script_kv
            .get("nav.len")
            .and_then(|v| v.parse::<usize>().ok())
            .is_some_and(|n| n > 0),
        "expected nav.len > 0, kv={:?}",
        rep.script_kv
    );
    let _ = fs::remove_dir_all(&dir);
}

fn write_p10_meadow(dir: &Path) {
    let mut atlas_rgba = vec![0u8; 32 * 32 * 4];
    for py in 0..32u32 {
        for px in 0..32u32 {
            let idx = ((py * 32 + px) * 4) as usize;
            let is_canopy = px >= 16;
            atlas_rgba[idx] = if is_canopy { 48 } else { 96 };
            atlas_rgba[idx + 1] = if is_canopy { 172 } else { 196 };
            atlas_rgba[idx + 2] = if is_canopy { 72 } else { 112 };
            // The canopy has a central opening with the same RGB as its opaque edges.
            let opening = (21..27).contains(&px) && (8..24).contains(&py);
            atlas_rgba[idx + 3] = if opening { 0 } else { 255 };
        }
    }
    let png = agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap();
    fs::write(dir.join("atlas.png"), png).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [
                {"id": 1, "name": "meadow", "atlas": "a", "rect": [0, 0, 16, 16]}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut cells = Vec::new();
    for y in 0..7 {
        for x in 0..10 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn tile_click_routes_visible_grid_cells_after_ui() {
    let dir = std::env::temp_dir().join(format!("age_tile_click_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    write_p10_meadow(&dir);
    fs::write(dir.join("pick.at"), r#"
pub fn pick(ctx str) str {
    if ctx.contains("event=tile_click:2,3;") { return "kv_add|picked|1" }
    return "kv_add|unexpected|1"
}
"#).unwrap();
    let project = serde_json::json!({
        "schema": "age.game2d/2", "title": "Pick", "tilemap": "map.json",
        "viewport": [800,600], "base_viewport": [600,600],
        "stretch_mode": "canvas_items", "stretch_aspect": "keep",
        "camera": {"left": 1.0, "top": 1.0, "width": 8.0, "height": 6.0},
        "player": {"spawn": [4,3], "atlas": "a", "rect": [0,0,16,16],
            "size": [1,1], "radius": 0.25, "speed": 1, "jump_impulse": 1},
        "ui_tree": {"skin": {"modals": ["dialog"]}, "root": {
            "id": "root", "anchor": "full_rect", "kind": {"type":"panel"},
            "children": [
                {"id": "button", "anchor": "center", "min_size": [80,40], "focus_mode": "all",
                    "kind": {"type":"button", "label": "Menu", "action_id": "menu"}},
                {"id": "dialog", "visible": false, "kind": {"type":"panel"}}
            ]
        }},
        "auto_scripts": {"node_scripts": [
            {"node_name":"Map", "script":"pick.at", "on_tile_click":"pick"}
        ]}
    });
    fs::write(dir.join("project.json"), serde_json::to_vec(&project).unwrap()).unwrap();
    let mut s = Window2dSession::load(&dir).unwrap();
    let px = [120.0, 240.0];
    assert_eq!(s.ui_click(px).unwrap(), None);
    assert_eq!(s.ui_click_controls(px).unwrap(), None);
    assert_eq!(s.script_kv["picked"], "1");
    assert_eq!(s.ui_click([400.0, 300.0]).unwrap().as_deref(), Some("menu"));
    for outside in [[99.0, 240.0], [700.0, 240.0], [120.0, -1.0], [120.0, 600.0]] {
        s.ui_click(outside).unwrap();
    }
    s.ui_tree.as_mut().unwrap().set_visible("dialog", true);
    s.ui_click(px).unwrap();
    s.ui_tree = None;
    s.map.clear_tile(0, 2, 3).unwrap();
    s.ui_click(px).unwrap();
    assert_eq!(s.script_kv["picked"], "1");
    assert!(!s.script_kv.contains_key("unexpected"));
    assert_eq!(s.ui_actions_triggered, ["menu"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn environment_zone_brush_round_trip_and_wind_on_gpu() {
    let dir = std::env::temp_dir().join(format!("age_meadow_zones_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    write_p10_meadow(&dir);
    let project = serde_json::json!({
        "schema": "age.game2d/2", "title": "Orchard", "tilemap": "map.json",
        "initial_map": "outside", "viewport": [320,192],
        "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
        "player": {"spawn": [8.0, 2.0], "atlas": "a", "rect": [0,0,16,16],
                   "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
        "environment": {"wind": {"strength": 0.0}, "shadow": {"mode": "blob"}},
        "zones": {
            "outside": {"tilemap":"map.json", "environment":{
                "wind":{"strength":0.18, "speed":2.2},
                "foliage":[{"min":[1,1], "max":[6,5], "species":"wildflower"},
                           {"min":[2,2], "max":[4,4], "erase":true}]
            }},
            "inside": {"tilemap":"map.json","indoor":true}
        }
    });
    fs::write(dir.join("project.json"),serde_json::to_vec(&project).unwrap()).unwrap();
    let mut s = Window2dSession::load(&dir).unwrap();
    let camera = [0.0,0.0,10.0,6.0];
    s.set_environment_preview_camera(camera);
    let original = s.meadow_layers(None).0;
    assert!(original.len() > 50 && original.iter().all(|t| t.uv_rect[1] == 0.25));
    let gpu = GpuDevice::new().unwrap();
    let target = OffscreenTarget::new(&gpu,320,192).unwrap();
    let frame = |s: &mut Window2dSession, time| {
        s.elapsed_sec = time;
        s.render_to_view(&gpu, target.format, target.view()).unwrap();
        capture_png(&gpu, &target).unwrap().0
    };
    assert_ne!(frame(&mut s, 0.0),frame(&mut s, 0.7));
    s.environment.wind.strength = 0.0;
    assert_eq!(frame(&mut s, 0.0),frame(&mut s, 0.7));
    // Local overrides must affect the same preview without rebuilding the roots.
    s.environment.wind.regions.push(WindRegion2d {
        min: [0.0, 0.0], max: [7.0, 6.0], angle: 165.0, strength: 0.3, feather: 0.4,
    });
    assert_ne!(frame(&mut s, 0.0), frame(&mut s, 0.7));
    s.environment.wind.regions[0].min = [7.0, 0.0];
    s.environment.wind.regions[0].max = [9.0, 6.0];
    assert_eq!(frame(&mut s, 0.0), frame(&mut s, 0.7));
    s.switch_zone("inside", None).unwrap();
    assert!(s.meadow_layers(None).0.is_empty());
    assert_eq!(s.environment.shadow.mode,ShadowMode2d::Blob);
    s.switch_zone("outside", None).unwrap();
    s.set_environment_preview_camera(camera);
    assert_eq!(s.meadow_layers(None).0, original);
    s.viewport = [48,27];
    let overview = s.meadow_layers(None).0;
    assert!(!overview.is_empty() && overview.len() < original.len());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_p10_sun_shadow_uses_sprite_alpha_and_stays_below_props() {
    let dir = std::env::temp_dir().join(format!("age_w2d_p10_shadow_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    write_p10_meadow(&dir);
    let project = serde_json::json!({
        "schema": "age.game2d/2",
        "title": "Shadow silhouette",
        "tilemap": "map.json",
        "viewport": [320, 192],
        "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
        "player": {"spawn": [8.0, 2.0], "atlas": "a", "rect": [0, 0, 16, 16],
                   "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
        "sun_shadow_dir": [0.25, 0.5],
        "props": [
            {"id": "canopy", "atlas": "a", "rect": [16, 0, 16, 32],
             "world_pos": [4.0, 2.0], "size": [4.0, 4.0], "foot_y": 4.0, "cast_sun_shadow": true},
            {"id": "marker", "atlas": "a", "rect": [16, 0, 4, 4],
             "world_pos": [5.75, 5.0], "size": [0.5, 0.5], "foot_y": 5.25}
        ]
    });
    fs::write(dir.join("project.json"), serde_json::to_vec(&project).unwrap()).unwrap();
    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let target = OffscreenTarget::new(&gpu, 320, 192).unwrap();
    session.render_to_view(&gpu, target.format, target.view()).unwrap();
    let (_, frame) = capture_png(&gpu, &target).unwrap();
    let sample = |x: f32, y: f32| frame.get_pixel((x * 32.0) as u32, (y * 32.0) as u32).0;

    // Halfway up the canopy, the shadow is offset by (+0.5, +1) from the foot.
    let ground = sample(8.5, 5.0);
    let shadow = sample(3.25, 5.0);
    assert!(
        ground[1].saturating_sub(shadow[1]) > 5,
        "expected a darker projected edge, got {shadow:?} against {ground:?}"
    );
    assert_eq!(sample(4.5, 5.0), ground, "the opening should transmit light");
    let canopy = sample(3.0, 2.0);
    assert_ne!(canopy, ground);
    assert_eq!(sample(5.75, 5.0), canopy, "the shadow should pass under the marker");
    // A custom, sun-following prop should lose its projection at midnight
    // even when the scene uses a fixed sun angle and the dusk tint is on.
    session.set_environment_preview_camera([0.0, 0.0, 10.0, 6.0]);
    session.set_dusk(true);
    session.clock.minutes_of_day = 0;
    session.props[0].shadow = Some(Shadow2d {
        mode: ShadowMode2d::Projected, angle: -90.0, follow_sun: true, ..Shadow2d::default()
    });
    let preview = |s: &mut Window2dSession| {
        s.render_to_view(&gpu, target.format, target.view()).unwrap();
        capture_png(&gpu, &target).unwrap().0
    };
    let night = preview(&mut session);
    session.props[0].shadow = None;
    session.props[0].cast_sun_shadow = false;
    assert_eq!(night, preview(&mut session));
    session.props[0].cast_sun_shadow = true;
    assert_ne!(night, preview(&mut session));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p10_atmosphere_water_ripples_interactive_foliage_occlusion_and_audio2() {
    let dir = std::env::temp_dir().join(format!("age_w2d_p10_suite_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();
    write_p10_meadow(&dir);
    fs::write(
        dir.join("scripts/p10.at"),
        r#"
fn on_ready(ctx str) str {
    return "foliage_scatter|1.0|1.0|8.5|5.5|220|77;water_ripple|5.5|3.5|1.4;postfx_grade|MistyJade|0.22;sfx_rand|leaf_pool;sfx_surface|water;bgm_stinger|fanfare|0.25|1.8;bgm_duck|0.35|2.0"
}
"#,
    )
    .unwrap();

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P10 Atmosphere Water Foliage Audio2",
            "tilemap": "map.json",
            "viewport": [640, 360],
            "extra_atlases": {"a": "atlas.png"},
            "sun_shadow_dir": [0.45, 0.25],
            "sfx_pools": {
                "leaf_pool": {
                    "variants": ["rustle_a", "rustle_b", "rustle_c"],
                    "pitch_jitter": 0.12,
                    "volume_jitter": 0.10
                }
            },
            "surface_audio": {
                "water": "splash_step"
            },
            "props": [
                {
                    "id": "canopy_oak",
                    "atlas": "a",
                    "rect": [16, 0, 16, 32],
                    "world_pos": [3.0, 2.75],
                    "size": [2.4, 2.4],
                    "foot_y": 4.0,
                    "occlusion_fade": true,
                    "cast_sun_shadow": true
                }
            ],
            "lighting": {
                "ambient": [0.72, 0.78, 0.88],
                "lights": [
                    {
                        "position": [4.5, 3.0],
                        "radius": 5.5,
                        "color": [1.0, 0.94, 0.72],
                        "intensity": 1.15,
                        "pattern_mode": 3,
                        "flicker_amp": 0.2,
                        "flicker_speed": 4.0,
                        "z_min": -1,
                        "z_max": 1
                    },
                    {
                        "position": [2.0, 2.0],
                        "radius": 4.0,
                        "color": [1.0, 0.5, 0.3],
                        "intensity": 1.0,
                        "z_min": 5,
                        "z_max": 8
                    }
                ]
            },
            "parallax": [
                {
                    "atlas": "a",
                    "rect": [0, 0, 16, 16],
                    "scroll_scale": [0.2, 0.0],
                    "autoscroll": [0.35, 0.0],
                    "fog_mix": 0.25,
                    "world_size": [4.0, 4.0],
                    "origin": [0.0, 0.0],
                    "color": [0.85, 0.95, 1.0, 0.35],
                    "repeat_x": true,
                    "repeat_y": false,
                    "foreground": false
                },
                {
                    "atlas": "a",
                    "rect": [16, 0, 16, 16],
                    "scroll_scale": [1.1, 1.0],
                    "autoscroll": [-0.25, 0.05],
                    "fog_mix": 0.4,
                    "world_size": [3.5, 3.5],
                    "origin": [1.0, 1.0],
                    "color": [0.88, 0.96, 0.94, 0.16],
                    "repeat_x": true,
                    "repeat_y": true,
                    "foreground": true
                }
            ],
            "postfx": {
                "enabled": true,
                "bloom_enabled": true,
                "bloom_threshold": 0.65,
                "bloom_intensity": 0.45,
                "vignette_strength": 0.2,
                "water_regions": [
                    {
                        "min": [4.2, 2.2],
                        "max": [8.5, 5.2],
                        "tint": [0.35, 0.72, 0.92, 0.42],
                        "foam_width": 0.14,
                        "caustic_strength": 0.48,
                        "deep_tint": [0.08, 0.22, 0.38]
                    }
                ]
            },
            "player": {"spawn": [3.0, 3.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "P10Ctrl",
                    "script": "scripts/p10.at",
                    "on_ready": "on_ready"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep_under_tree = session
        .run_script(
            &gpu,
            &[
                Game2dAction::Step { steps: 1, dt: 1.0 / 30.0 },
                Game2dAction::Capture { label: "p10_tree".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();
    assert!(
        rep_under_tree.occluded_props_count >= 1,
        "expected occluded tree fade when player stands under canopy, got {}",
        rep_under_tree.occluded_props_count
    );

    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::Move { dx: 1.0, dy: 0.25, steps: 24, dt: 1.0 / 30.0 },
                Game2dAction::Capture { label: "p10_water".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert!(rep.water_ripples_active >= 1, "expected active water ripples");
    assert!(rep.foliage_culled_drawn >= 1, "expected drawn scattered foliage blades");
    assert_eq!(rep.active_lut_preset, "MistyJade");
    assert!((rep.fog_density - 0.22).abs() < 0.02);
    assert!(rep.bgm_duck_gain < 0.9, "expected bgm ducking active, got {}", rep.bgm_duck_gain);
    assert!(rep.randomized_sfx_played >= 1);
    assert!(rep.surface_sfx_played >= 1);
    assert_eq!(rep.vector_primitives_drawn, 0, "shadows must not overlay the scene as polygons");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p11_action_combat_combo_parry_hitstop_telegraph_and_status() {
    let dir = std::env::temp_dir().join(format!("age_w2d_p11_combat_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let mut atlas_rgba = vec![0u8; 32 * 32 * 4];
    for py in 0..32u32 {
        for px in 0..32u32 {
            let idx = ((py * 32 + px) * 4) as usize;
            let is_boss = px >= 16;
            atlas_rgba[idx] = if is_boss { 210 } else { 80 };
            atlas_rgba[idx + 1] = if is_boss { 60 } else { 190 };
            atlas_rgba[idx + 2] = if is_boss { 75 } else { 220 };
            atlas_rgba[idx + 3] = 255;
        }
    }
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(32, 32, &atlas_rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut cells = Vec::new();
    for y in 0..6 {
        for x in 0..10 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("scripts/combat.at"),
        r#"
fn on_ui_action(ctx str) str {
    if ctx.contains("event=ui_action:attack;") {
        return "combat_action|slash_1"
    }
    if ctx.contains("event=ui_action:dash;") {
        return "combat_dash|1.5|0.0|0.25"
    }
    if ctx.contains("event=ui_action:parry_test;") {
        return "combat_telegraph|boss_slam|4.2|3.0|1.8|0.8;combat_guard|0.4|0.2;combat_enemy_strike|oni_boss;combat_status|oni_boss|burn|2|4.0"
    }
    return ""
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "P11 Action Combat",
            "tilemap": "map.json",
            "viewport": [640, 360],
            "extra_atlases": {"a": "atlas.png"},
            "player_stats": {"max_hp": 120, "attack": 24, "defense": 5, "crit_rate": 1.0, "crit_mult": 1.8, "armor_pen": 0.25, "poise_max": 50.0, "element_res": 0.0},
            "combat_moves": {
                "slash_1": {
                    "id": "slash_1",
                    "duration_sec": 0.28,
                    "active_window": [0.0, 0.20],
                    "cancel_window": [0.10, 0.28],
                    "next_combos": {"slash_1": "slash_2"},
                    "lunge_vel": [0.4, 0.0],
                    "hitboxes": [{
                        "id": "hb1",
                        "kind": "hitbox",
                        "offset": [0.9, 0.0],
                        "size": [1.8, 1.6],
                        "start_frame": 0,
                        "end_frame": 8,
                        "damage": 20,
                        "knockback": 0.2,
                        "hitstop_sec": 0.06,
                        "posture_damage": 25.0
                    }]
                },
                "slash_2": {
                    "id": "slash_2",
                    "duration_sec": 0.30,
                    "active_window": [0.0, 0.20],
                    "cancel_window": [0.15, 0.30],
                    "lunge_vel": [0.4, 0.0],
                    "hitboxes": [{
                        "id": "hb2",
                        "kind": "hitbox",
                        "offset": [0.9, 0.0],
                        "size": [2.0, 1.8],
                        "start_frame": 0,
                        "end_frame": 8,
                        "damage": 30,
                        "knockback": 0.2,
                        "hitstop_sec": 0.08,
                        "posture_damage": 35.0
                    }]
                }
            },
            "enemies": [{
                "id": "oni_boss",
                "name": "Oni",
                "zone": "main",
                "pos": [4.2, 3.0],
                "atlas": "a",
                "rect": [16, 0, 16, 16],
                "size": [1.4, 1.4],
                "max_hp": 300,
                "speed": 1.0,
                "aggro_radius": 6.0,
                "combat_profile": {"windup_sec": 0.6, "recover_sec": 0.5, "stagger_sec": 1.6, "attack_range": 2.0, "attack_damage": 18, "telegraph_radius": 1.8}
            }],
            "player": {"spawn": [3.0, 3.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "CombatCtrl",
                    "script": "scripts/combat.at",
                    "on_ui_action": "on_ui_action"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::DispatchUiAction { action: "attack".into() },
                Game2dAction::Step { steps: 3, dt: 0.03 },
                Game2dAction::DispatchUiAction { action: "attack".into() },
                Game2dAction::Step { steps: 6, dt: 0.03 },
                Game2dAction::DispatchUiAction { action: "dash".into() },
                Game2dAction::DispatchUiAction { action: "parry_test".into() },
                Game2dAction::Capture { label: "p11_combat".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert!(rep.max_combo_count >= 2, "expected buffered combo >= 2, got {}", rep.max_combo_count);
    assert!(rep.crit_hits >= 1, "expected crit hits >= 1");
    assert!(rep.hitstop_triggers >= 2, "expected hitstop triggers >= 2");
    assert!(rep.parry_count >= 1, "expected parry_count >= 1");
    assert!(rep.active_time_scale < 0.9, "expected slow-mo active after parry, got {}", rep.active_time_scale);
    assert!(rep.staggered_enemies >= 1, "expected staggered enemy after parry");
    assert!(rep.afterimages_spawned >= 3, "expected dash afterimages >= 3");
    assert!(rep.slash_arcs_spawned >= 2, "expected slash arcs >= 2");
    assert!(rep.telegraphs_shown >= 1, "expected telegraphs >= 1");
    assert!(rep.active_statuses.iter().any(|s| s.contains("Burn")), "expected Burn status, got {:?}", rep.active_statuses);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn window2d_p12_dialogue_quest_skill_equip_and_pity_loot() {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("age_win2d_p12_{stamp}"));
    fs::create_dir_all(dir.join("scripts")).unwrap();
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for p in rgba.chunks_exact_mut(4) {
        p.copy_from_slice(&[90, 140, 210, 255]);
    }
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(32, 32, &rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut cells = Vec::new();
    for y in 0..6 {
        for x in 0..10 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("scripts").join("rpg.at"),
        r#"fn main() int { return 0 }
pub fn on_ui_action(ctx str) str {
    if ctx.contains("event=ui_action:start_dlg;") {
        return "dlg_graph_start|elder_quest"
    }
    if ctx.contains("event=ui_action:accept_dlg;") {
        return "dlg_graph_choose|0"
    }
    if ctx.contains("event=ui_action:equip_set;") {
        return "equip_item|star_blade;equip_item|star_helm"
    }
    if ctx.contains("event=ui_action:cast_skill;") {
        return "skill_cast|star_bolt"
    }
    if ctx.contains("event=ui_action:roll_pity;") {
        return "loot_roll|boss_chest|7;loot_roll|boss_chest|8;loot_roll|boss_chest|9"
    }
    if ctx.contains("event=ui_action:finish_quest;") {
        return "quest_dag_advance|q_relic|defeat|1;quest_dag_claim|q_relic"
    }
    return ""
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "p12_test",
            "tilemap": "map.json",
            "minimap": {"enabled": true, "anchor_px": [1080.0, 12.0, 160.0, 110.0], "show_npcs": false, "show_enemies": true, "show_plots": false, "show_nodes": false},
            "dialogue_graphs": {
                "elder_quest": {
                    "id": "elder_quest",
                    "entry_node": "n0",
                    "nodes": {
                        "n0": {
                            "id": "n0", "speaker": "Elder Lin", "emotion": "thinking",
                            "text": "The relic sleeps.", "voice_clip": "sfx_voice_lin",
                            "choices": [{"label": "Accept", "next_node": "n1", "effects": [{"kind": "start_quest", "quest_id": "q_relic"}]}]
                        },
                        "n1": {"id": "n1", "speaker": "Elder Lin", "emotion": "happy", "text": "Go forth!"}
                    }
                }
            },
            "quest_dags": [{
                "id": "q_relic", "title": "Relic Hunt", "entry_stage": "s1",
                "stages": {
                    "s1": {
                        "id": "s1", "title": "Seek Core",
                        "objectives": [{"id": "defeat", "label": "Strike Core", "target_count": 1, "waypoint_pos": [5.5, 3.0]}],
                        "next_stage": "s2"
                    },
                    "s2": {"id": "s2", "title": "Done", "is_terminal": true, "reward_gold": 150}
                }
            }],
            "skills": [{
                "id": "star_bolt", "name": "Star Bolt", "cooldown_sec": 0.5, "mana_cost": 20.0, "duration_sec": 0.3,
                "events": [{"at_sec": 0.02, "kind": {"kind": "spawn_projectile", "speed": 10.0, "radius": 0.4, "damage": 35, "color": [0.4, 0.9, 1.0, 1.0], "ttl_sec": 1.0}}]
            }],
            "equipment_catalog": [
                {"id": "star_blade", "name": "Star Blade", "slot": "weapon", "rarity": "rare", "set_id": "starforge", "base_stats": {"attack": 12}},
                {"id": "star_helm", "name": "Star Helm", "slot": "head", "rarity": "rare", "set_id": "starforge", "base_stats": {"defense": 6}}
            ],
            "equipment_sets": [{"set_id": "starforge", "name": "Starforge", "required_pieces": 2, "bonus_stats": {"attack": 10, "defense": 4}, "bonus_tag": "Starforge 2pc"}],
            "loot_tables": [{
                "id": "boss_chest", "pity_threshold": 3, "pity_min_rarity": "rare",
                "entries": [
                    {"item_id": "scrap", "weight": 100000, "rarity": "common", "affix_rolls": 0},
                    {"item_id": "star_relic", "weight": 1, "rarity": "epic", "affix_rolls": 1}
                ]
            }],
            "affix_pool": [{"id": "of_ember", "label": "of Ember", "attack_bonus": 5}],
            "enemies": [{
                "id": "dummy", "name": "Dummy", "zone": "main", "pos": [5.0, 3.0],
                "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.4, 1.4], "max_hp": 400
            }],
            "player": {"spawn": [3.0, 3.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "auto_scripts": {"node_scripts": [{"node_name": "Rpg", "script": "scripts/rpg.at", "on_ui_action": "on_ui_action"}]}
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::DispatchUiAction { action: "start_dlg".into() },
                Game2dAction::Capture { label: "p12_dlg".into() },
                Game2dAction::DispatchUiAction { action: "accept_dlg".into() },
                Game2dAction::DispatchUiAction { action: "equip_set".into() },
                Game2dAction::DispatchUiAction { action: "cast_skill".into() },
                Game2dAction::Step { steps: 14, dt: 0.02 },
                Game2dAction::Capture { label: "p12_mid".into() },
                Game2dAction::DispatchUiAction { action: "roll_pity".into() },
                Game2dAction::DispatchUiAction { action: "finish_quest".into() },
                Game2dAction::Capture { label: "p12_end".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert!(rep.dialogue_graph_nodes_visited >= 2);
    assert_eq!(rep.dialogue_graph_last_voice.as_deref(), Some("sfx_voice_lin"));
    assert!(rep.quest_dag_completed_count >= 1);
    assert!(rep.quest_dag_waypoints_rendered >= 1);
    assert_eq!(rep.skills_cast_count, 1);
    assert!(rep.skill_projectiles_hit >= 1);
    assert_eq!(rep.active_set_bonuses, vec!["Starforge 2pc".to_string()]);
    assert!(rep.effective_attack >= 32);
    assert!(rep.loot_pity_triggers >= 1);
    assert_eq!(rep.loot_dropped_items.last().map(String::as_str), Some("star_relic"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn window2d_p13_curves_monte_carlo_combat_and_economy_sim() {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("age_win2d_p13_{stamp}"));
    fs::create_dir_all(dir.join("scripts")).unwrap();
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for p in rgba.chunks_exact_mut(4) {
        p.copy_from_slice(&[80, 140, 180, 255]);
    }
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(32, 32, &rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut cells = Vec::new();
    for y in 0..6 {
        for x in 0..10 {
            cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
        }
    }
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("scripts").join("bal.at"),
        r#"fn main() int { return 0 }
pub fn on_ui_action(ctx str) str {
    if ctx.contains("event=ui_action:eval_curve;") {
        return "curve_eval|yield_curve|15.0|yield_d15"
    }
    if ctx.contains("event=ui_action:sim_fair;") {
        return "sim_combat|fair_duel|1000;sim_economy|healthy_30d|30"
    }
    if ctx.contains("event=ui_action:sim_broken;") {
        return "sim_economy|hyper_30d|30"
    }
    return ""
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "p13_bal_test",
            "tilemap": "map.json",
            "balance_curves": {
                "yield_curve": {
                    "id": "yield_curve", "name": "Yield Growth", "x_min": 1.0, "x_max": 30.0,
                    "formula": {"kind": "linear", "base": 1.0, "slope": 0.02}
                }
            },
            "combat_sim_presets": {
                "fair_duel": {
                    "id": "fair_duel",
                    "player": {"name": "Hero", "stats": {"max_hp": 160, "attack": 18, "defense": 5, "crit_rate": 0.25, "crit_mult": 1.7, "armor_pen": 0.15, "poise_max": 50.0, "element_res": 0.0}, "base_damage": 14, "attack_interval_sec": 0.85},
                    "enemy": {"name": "Guard", "stats": {"max_hp": 210, "attack": 17, "defense": 5, "crit_rate": 0.22, "crit_mult": 1.75, "armor_pen": 0.15, "poise_max": 60.0, "element_res": 0.0}, "base_damage": 16, "attack_interval_sec": 0.90},
                    "trials": 1000, "seed": 42, "target_win_rate_range": [0.40, 0.95], "target_ttk_range": [3.0, 20.0]
                }
            },
            "economy_sim_presets": {
                "healthy_30d": {
                    "id": "healthy_30d", "days": 30, "starting_gold": 500.0,
                    "flows": [
                        {"id": "crops", "label": "Crops", "is_inflow": true, "daily_base": 160.0, "daily_linear_growth": 4.0, "curve_id": "yield_curve"},
                        {"id": "upkeep", "label": "Upkeep", "is_inflow": false, "daily_base": 165.0, "daily_linear_growth": 4.5}
                    ],
                    "inflation_peak_multiplier": 10.0, "deflation_floor_gold": 10.0, "min_sink_ratio": 0.45
                },
                "hyper_30d": {
                    "id": "hyper_30d", "days": 30, "starting_gold": 500.0,
                    "flows": [{"id": "faucet", "label": "Faucet", "is_inflow": true, "daily_base": 900.0, "daily_linear_growth": 40.0}],
                    "inflation_peak_multiplier": 6.0, "deflation_floor_gold": 0.0, "min_sink_ratio": 0.30
                }
            },
            "player": {"spawn": [3.0, 3.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "auto_scripts": {"node_scripts": [{"node_name": "Bal", "script": "scripts/bal.at", "on_ui_action": "on_ui_action"}]}
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::DispatchUiAction { action: "eval_curve".into() },
                Game2dAction::DispatchUiAction { action: "sim_fair".into() },
                Game2dAction::Capture { label: "p13_healthy".into() },
                Game2dAction::DispatchUiAction { action: "sim_broken".into() },
                Game2dAction::Capture { label: "p13_alert".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert_eq!(rep.balance_curves_evaluated, 1);
    assert_eq!(rep.script_kv.get("yield_d15").map(String::as_str), Some("1.30"));
    assert_eq!(rep.combat_sim_trials_run, 1000);
    assert!(rep.combat_sim_last_win_rate >= 0.40 && rep.combat_sim_last_win_rate <= 0.95);
    assert_eq!(rep.economy_sim_days_run, 30);
    assert!(rep.economy_sim_alerts.iter().any(|a| a.contains("INFLATION_ALERT")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p15_typed_script3_ffi_coros_fx_and_save_load() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("age_win2d_p15_{stamp}"));
    fs::create_dir_all(&dir).unwrap();
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for p in rgba.chunks_exact_mut(4) {
        p.copy_from_slice(&[90, 170, 90, 255]);
    }
    let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
    fs::write(dir.join("atlas.png"), png).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{ "id": "a", "path": "atlas.png", "width": 32, "height": 32 }],
            "tiles": [
                { "id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16], "solid": false },
                { "id": 2, "name": "wall", "atlas": "a", "rect": [16, 0, 16, 16], "solid": true }
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": { "layout": "square", "tile_w": 1.0, "tile_h": 1.0, "elev_scale": 0.45 },
            "tileset": "tileset.json",
            "layers": [{ "name": "ground", "pass": "ground", "elevation": 0, "cells": [{"x": 0, "y": 0, "tile_id": 1}, {"x": 6, "y": 3, "tile_id": 2}] }]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::create_dir_all(dir.join("scripts")).unwrap();
    fs::write(
        dir.join("scripts/spirit.at"),
        r###"
fn on_ready(ctx str) str {
    let me = node2d.self_id()
    let ok1 = state.set_i32(me, "ticks", 10)
    let ok2 = state.set_str(me, "mode", "patrol")
    let st = coro.set_stage(me, "patrol", 0)
    let w = coro.wait_frames(me, "patrol", 2)
    if ok1 > 0 && ok2 && st >= 0 && w {
        return "node_spawn|LanternSpirit|a|0|0|16|16|3.0|3.0|0.8|0.8|2"
    }
    return ""
}

fn on_update(ctx str) str {
    let me = node2d.self_id()
    let ticks = state.get_i32(me, "ticks", 0) + 1
    let w1 = state.set_i32(me, "ticks", ticks)
    let mv = node2d.move_by(me, 0.25, 0.0)
    let pl = node2d.find("Player")
    let d = vec2.dist(node2d.get_x(me), node2d.get_y(me), node2d.get_x(pl), node2d.get_y(pl))
    let df = state.set_f32(me, "dist_player", d)
    if coro.is_ready(me, "patrol") && w1 > 0 && mv && df >= 0.0 {
        let st = coro.stage(me, "patrol") + 1
        let ns = coro.set_stage(me, "patrol", st)
        let wf = coro.wait_frames(me, "patrol", 3)
        let sfx = fx2d.play_sfx("chime", 0.8)
        let burst = fx2d.spawn_burst(node2d.get_x(me), node2d.get_y(me), "sparkles", 4)
        let fl = fx2d.flash_tint(me, "#FFE066", 0.2)
        if ns >= 0 && wf && sfx && burst && fl {
            return ""
        }
    }
    return ""
}

fn on_ui_action(ctx str) str {
    let me = node2d.self_id()
    let mode = state.get_str(me, "mode", "none")
    if mode == "patrol" {
        let ok = state.set_str(me, "mode", "saved")
        if ok {
            return "kv_save|slot_p15"
        }
    }
    let ok2 = state.set_str(me, "mode", "dirty")
    if ok2 {
        return "kv_load|slot_p15"
    }
    return "kv_load|slot_p15"
}
"###,
    )
    .unwrap();

    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/1",
            "title": "P15 Script 3.0 Unit Test",
            "tilemap": "map.json",
            "player": {"spawn": [1.0, 1.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "auto_scripts": {
                "node_scripts": [{
                    "node_name": "LanternSpirit",
                    "script": "scripts/spirit.at",
                    "typed_ffi": true,
                    "on_ready": "on_ready",
                    "on_update": "on_update",
                    "on_ui_action": "on_ui_action"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    session.save_dir = Some(dir.join("saves"));
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::ScriptStep { dx: 0.0, dy: 0.0, steps: 1, dt: 0.016 },
                Game2dAction::ScriptStep { dx: 0.0, dy: 0.0, steps: 1, dt: 0.016 },
                Game2dAction::ScriptStep { dx: 0.0, dy: 0.0, steps: 1, dt: 0.016 },
                Game2dAction::DispatchUiAction { action: "save_p15".into() },
                Game2dAction::ScriptStep { dx: 0.0, dy: 0.0, steps: 1, dt: 0.016 },
                Game2dAction::DispatchUiAction { action: "load_p15".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert!(rep.script3_calls_executed >= 20, "expected >=20 script3 calls, got {}", rep.script3_calls_executed);
    assert!(rep.script3_state_keys >= 3, "expected persisted state keys");
    assert!(rep.script3_active_coros >= 1, "expected persisted coro entry");
    assert!(rep.node_script_sfx_played.contains(&"chime".to_string()));
    assert!(dir.join("saves/kv_slot_p15.json").is_file());
    // Restored ticks == 13 (from save checkpoint before step 4 which bumped to 14)
    let id = *session.script3_state.node_ids.get("LanternSpirit").unwrap();
    assert_eq!(
        session.script3_state.node_kv.get(&id).and_then(|m| m.get("ticks")),
        Some(&Script3Val::I32(13))
    );
    assert_eq!(
        session.script3_state.node_kv.get(&id).and_then(|m| m.get("mode")),
        Some(&Script3Val::Str("saved".into()))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_p17_skinned4_ik_stack_action_timeline_and_root_motion() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("age_win2d_p17_{stamp}"));
    fs::create_dir_all(&dir).unwrap();
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for p in rgba.chunks_exact_mut(4) {
        p.copy_from_slice(&[90, 180, 220, 255]);
    }
    let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
    fs::write(dir.join("atlas.png"), png).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{ "id": "a", "path": "atlas.png", "width": 32, "height": 32 }],
            "tiles": [
                { "id": 1, "name": "floor", "atlas": "a", "rect": [0, 0, 16, 16], "solid": false }
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": { "layout": "square", "tile_w": 1.0, "tile_h": 1.0, "elev_scale": 0.45 },
            "tileset": "tileset.json",
            "layers": [{ "name": "ground", "pass": "ground", "elevation": 0, "cells": [{"x": 0, "y": 0, "tile_id": 1}] }]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/1",
            "title": "P17 Skinned IK Action Unit Test",
            "tilemap": "map.json",
            "player": {"spawn": [2.0, 2.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "enemies": [{
                "id": "dummy_1",
                "name": "Training Dummy",
                "zone": "main",
                "floor": 1,
                "atlas": "a",
                "rect": [0, 0, 16, 16],
                "pos": [4.5, 2.0],
                "size": [1.0, 1.0],
                "max_hp": 120,
                "loot_item": "herb",
                "loot_gold": 10
            }],
            "skeletons": [{
                "id": "hero_rig",
                "root_pos": [2.0, 2.0],
                "bones": [
                    {"name": "upper", "parent": null, "local_pos": [0.0, 0.0], "local_angle_rad": 0.0, "length": 1.2, "rest_pos": [0.0, 0.0], "rest_angle_rad": 0.0},
                    {"name": "blade", "parent": 0, "local_pos": [1.2, 0.0], "local_angle_rad": 0.0, "length": 1.0, "rest_pos": [1.2, 0.0], "rest_angle_rad": 0.0, "min_angle": -1.2, "max_angle": 1.2}
                ]
            }],
            "skinned_meshes": [{
                "id": "cape_skin",
                "skeleton_id": "hero_rig",
                "atlas": "a",
                "auto_grid": {"origin": [2.0, 1.6], "size": [2.2, 0.8], "cols": 4, "rows": 2, "falloff": 2.0}
            }],
            "ik_stacks": [{
                "skeleton_id": "hero_rig",
                "enabled": true,
                "strength": 1.0,
                "constraints": [{
                    "id": "arm_reach",
                    "solver": "two_bone",
                    "upper_idx": 0,
                    "lower_idx": 1,
                    "bend_sign": 1.0,
                    "target": [3.8, 2.5],
                    "enabled": true,
                    "weight": 1.0,
                    "respect_limits": true
                }]
            }],
            "action_clips": [{
                "id": "dash_slash",
                "skeleton_id": "hero_rig",
                "fps": 20.0,
                "total_frames": 10,
                "looping": false,
                "box_tracks": [{
                    "id": "blade_hb",
                    "kind": "hitbox",
                    "keyframes": [
                        {"frame": 0, "active": false, "offset": [0.5, 0.0], "size": [0.8, 0.8], "damage": 0, "knockback": 0.0, "hitstop_sec": 0.0, "posture_damage": 0.0},
                        {"frame": 4, "active": true, "offset": [0.9, 0.0], "size": [1.6, 1.2], "damage": 35, "knockback": 0.4, "hitstop_sec": 0.04, "posture_damage": 20.0},
                        {"frame": 9, "active": false, "offset": [0.5, 0.0], "size": [0.8, 0.8], "damage": 0, "knockback": 0.0, "hitstop_sec": 0.0, "posture_damage": 0.0}
                    ]
                }],
                "root_motion": {
                    "keyframes": [
                        {"frame": 0, "pos": [0.0, 0.0]},
                        {"frame": 10, "pos": [2.0, 0.0]}
                    ]
                },
                "vfx_cues": [
                    {"id": "aft1", "start_frame": 1, "end_frame": 7, "type": "afterimage", "interval_sec": 0.05},
                    {"id": "sl1", "start_frame": 4, "end_frame": 6, "type": "slash_ribbon", "inner_radius": 0.5, "outer_radius": 1.5, "start_rad": -0.8, "end_rad": 0.8, "bone_idx": 1},
                    {"id": "tr1", "start_frame": 1, "end_frame": 9, "type": "weapon_trail", "bone_idx": 1, "width": 0.16, "max_points": 8}
                ]
            }]
        }))
        .unwrap(),
    )
    .unwrap();

    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut session = Window2dSession::load(&dir).unwrap();
    let rep = session
        .run_script(
            &gpu,
            &[
                Game2dAction::SetIkTarget {
                    skeleton_id: "hero_rig".into(),
                    constraint_id: "arm_reach".into(),
                    target: [3.6, 2.7],
                    weight: Some(1.0),
                },
                Game2dAction::PlayActionClip {
                    clip_id: "dash_slash".into(),
                    facing_x: 1.0,
                },
                Game2dAction::Move { dx: 0.0, dy: 0.0, steps: 14, dt: 0.05 },
                Game2dAction::Capture { label: "p17_unit".into() },
            ],
            &dir.join("out"),
        )
        .unwrap();

    assert!(rep.skinned_4bone_verts >= 15, "verts={}", rep.skinned_4bone_verts);
    assert!(rep.ik_stacks_solved >= 1);
    assert!(rep.ik_max_err < 0.25, "ik_max_err={}", rep.ik_max_err);
    assert_eq!(rep.action_clips_played, 1);
    assert!(rep.root_motion_distance >= 1.5, "rm_dist={}", rep.root_motion_distance);
    assert!(rep.action_vfx_cues_fired >= 2, "vfx={}", rep.action_vfx_cues_fired);
    assert!(rep.action_hitbox_hits >= 1, "hits={}", rep.action_hitbox_hits);
    assert!(rep.afterimages_spawned >= 1);
    assert!(rep.slash_arcs_spawned >= 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p273_consumable_vitals_passout_and_detail_card_sync() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("age_p273_vitals_{stamp}"));
    fs::create_dir_all(&dir).unwrap();
    let rgba = vec![200u8; 32 * 32 * 4];
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(32, 32, &rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]}]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 1, "y": 1, "tile_id": 1}]}]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("hud.json"),
        serde_json::to_vec(&serde_json::json!({
            "root": {
                "id": "root",
                "anchor": "full_rect",
                "kind": {"type": "panel"},
                "children": [
                    {"id": "stamina_bar", "kind": {"type": "progress_bar", "value": 100.0, "max_value": 100.0, "vertical": true}},
                    {"id": "hp_bar", "kind": {"type": "progress_bar", "value": 120.0, "max_value": 120.0, "vertical": true}},
                    {"id": "bag_0", "kind": {"type": "item_slot", "action_id": "bag_sel_0"}},
                    {"id": "item_detail_icon", "kind": {"type": "texture_rect", "atlas": "", "rect": [0,0,0,0]}},
                    {"id": "item_detail_name", "kind": {"type": "label", "text": ""}},
                    {"id": "item_detail_meta", "kind": {"type": "label", "text": ""}},
                    {"id": "item_detail_stats", "kind": {"type": "label", "text": ""}},
                    {"id": "item_detail_desc", "kind": {"type": "label", "text": ""}},
                    {"id": "btn_item_use", "kind": {"type": "button", "label": "Use", "action_id": "act_use_selected"}}
                ]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "p273_vitals",
            "tilemap": "map.json",
            "ui_tree_file": "hud.json",
            "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0},
            "player": {"atlas": "a", "rect": [0,0,16,16], "spawn": [1.5, 1.5], "size": [1.0,1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.0},
            "player_stats": {"max_hp": 120, "attack": 20, "defense": 4},
            "initial_stamina": 100.0,
            "initial_hp": 120,
            "initial_gold": 100,
            "items": [{
                "id": "peach_berry",
                "name": "桃莓",
                "max_stack": 99,
                "sell_price": 110,
                "edible": true,
                "category": "fruit",
                "description": "清甜多汁的桃莓，可回复体力与生命。",
                "consumable": {"stamina_restore": 28, "hp_restore": 18, "quality_scales": true, "buff_kind": "speed_boost", "buff_magnitude": 0.2, "buff_duration_sec": 30.0}
            }],
            "item_icons": {"peach_berry": {"atlas": "a", "rect": [0, 0, 16, 16]}},
            "initial_inventory": [{"item_id": "peach_berry", "count": 2, "quality": "gold"}],
            "enemies": [{"id": "slime_1", "name": "Slime", "zone": "main", "pos": [2.0, 1.5], "atlas": "a", "rect": [0,0,16,16], "size": [1.0, 1.0], "max_hp": 50, "stats": {"max_hp": 50, "attack": 20}}]
        }))
        .unwrap(),
    )
    .unwrap();

    let mut session = Window2dSession::load(&dir).unwrap();
    session.selected_bag_slot = 0;
    session.sync_inventory_slots();
    if let Some(tree) = &session.ui_tree {
        if let agp::gameplay2d::ControlKind2d::Label { text, .. } = &tree.find("item_detail_stats").unwrap().kind {
            assert!(text.contains("+42 体力") && text.contains("+27 生命"), "stats={text}");
        } else {
            panic!("missing item_detail_stats label");
        }
        if let agp::gameplay2d::ControlKind2d::Button { disabled, .. } = &tree.find("btn_item_use").unwrap().kind {
            assert!(!disabled);
        }
    }

    // Drain stamina & take unguarded enemy strike
    session.modify_stamina(-60.0);
    assert!((session.stamina - 40.0).abs() < 1e-3);
    session.resolve_enemy_strike("slime_1");
    assert!(session.player_hp < 120, "hp={}", session.player_hp);
    let hp_before = session.player_hp;

    // Eat gold peach berry -> +42 stamina, +27 HP + speed buff
    let summary = session.consume_item_at_slot(0).unwrap();
    assert!(summary.contains("桃莓"));
    assert_eq!(session.items_consumed, 1);
    assert!((session.stamina - 82.0).abs() < 1e-3, "sta={}", session.stamina);
    assert_eq!(session.player_hp, (hp_before + 27).min(120));
    assert!(session.buff_tracker.speed_multiplier() > 1.15);

    // Trigger pass-out when stamina drains to 0
    session.modify_stamina(-100.0);
    assert_eq!(session.pass_outs, 1);
    assert!((session.stamina - 50.0).abs() < 1e-3);
    assert_eq!(session.gold, 50);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p274_smart_farm_interact_state_machine_and_terrain_guard() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("age_p274_farm_{stamp}"));
    fs::create_dir_all(&dir).unwrap();
    let rgba = vec![120u8; 64 * 32 * 4];
    fs::write(dir.join("atlas.png"), agp::assets::encode_png_rgba(64, 32, &rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "atlas.png", "width": 64, "height": 32}],
            "tiles": [
                {"id": 1, "name": "grass_0", "atlas": "a", "rect": [0, 0, 16, 16]},
                {"id": 2, "name": "stone_0", "atlas": "a", "rect": [16, 0, 16, 16]},
                {"id": 3, "name": "water_f0", "atlas": "a", "rect": [32, 0, 16, 16]},
                {"id": 4, "name": "soil_dry_0", "atlas": "a", "rect": [48, 0, 16, 16]},
                {"id": 5, "name": "soil_wet_0", "atlas": "a", "rect": [0, 16, 16, 16]}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("map.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tilemap/2",
            "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
            "tileset": "tileset.json",
            "layers": [{
                "name": "ground",
                "pass": "ground",
                "cells": [
                    {"x": 0, "y": 0, "tile_id": 1},
                    {"x": 1, "y": 0, "tile_id": 2},
                    {"x": 2, "y": 0, "tile_id": 3}
                ]
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "p274_farm",
            "tilemap": "map.json",
            "camera": {"left": 0.0, "top": 0.0, "width": 6.0, "height": 4.0},
            "player": {"atlas": "a", "rect": [0,0,16,16], "spawn": [0.5, 0.5], "size": [1.0,1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.0},
            "initial_stamina": 100.0,
            "crop_defs": [{
                "id": "rice",
                "seed_item": "rice_seed",
                "harvest_item": "fresh_rice",
                "days_per_stage": 1,
                "atlas": "a",
                "stages": [[0,0,16,16],[16,0,16,16]],
                "sell_gold": 45
            }],
            "items": [
                {"id": "tool_hoe", "name": "Hoe", "max_stack": 1, "sell_price": 0, "edible": false, "tool_kind": "hoe"},
                {"id": "rice_seed", "name": "Rice Seed", "max_stack": 99, "sell_price": 10, "edible": false, "tool_kind": null},
                {"id": "fresh_rice", "name": "Fresh Rice", "max_stack": 99, "sell_price": 45, "edible": false, "tool_kind": null}
            ],
            "initial_inventory": [
                {"item_id": "tool_hoe", "count": 1, "quality": "normal"},
                {"item_id": "rice_seed", "count": 3, "quality": "normal"}
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let mut session = Window2dSession::load(&dir).unwrap();
    // Only grass can carry a patch. Roots in front of the player's boots
    // draw separately, and hoeing this cell removes both layers immediately.
    let mut patch = scatter_foliage_grid([0.0; 2], [3.0, 1.0], 4, 77, 0.14);
    for (tuft, pos) in patch.iter_mut().zip([[0.5, 0.4], [0.5, 0.6], [1.5, 0.6], [2.5, 0.6]]) {
        tuft.pos = pos;
    }
    session.zone_foliage.insert(session.current_map.clone(), patch);
    session.rebuild_meadow();
    let (back, front) = session.meadow_layers(Some([0.5, 0.5]));
    assert_eq!((back.len(), front.len()), (1, 1));
    assert_eq!(back[0].pos, [0.5, 0.4]);
    assert_eq!(front[0].pos, [0.5, 0.6]);
    // 1. Stone & water blocked
    assert_eq!(session.farm_interact_at(1, 0), "blocked");
    assert_eq!(session.farm_interact_at(2, 0), "blocked");
    assert!(!session.farm_water_at(1, 0));
    assert_eq!(session.farm_plots.len(), 0);
    assert_eq!(session.map.get_tile(0, 1, 0).unwrap().tile_id, 2);
    assert!((session.stamina - 100.0).abs() < 1e-3);

    // 2. Untiled grass while holding seeds -> need_hoe
    session.select_hotbar(1);
    assert_eq!(session.farm_interact_at(0, 0), "need_hoe");
    assert_eq!(session.farm_plots.len(), 0);

    // 3. Untiled grass with hoe -> hoed dry soil (NOT watered)
    session.select_hotbar(0);
    assert_eq!(session.farm_interact_at(0, 0), "hoed");
    assert_eq!(session.farm_plots.len(), 1);
    assert!(!session.farm_plots[0].watered);
    assert_eq!(session.map.get_tile(0, 0, 0).unwrap().tile_id, 4);
    assert_eq!(session.meadow_layers(None), (vec![], vec![]));

    // 4. Empty dry plot -> planted (stays dry!)
    assert_eq!(session.farm_interact_at(0, 0), "planted");
    assert_eq!(session.farm_plots[0].stage, 1);
    assert!(!session.farm_plots[0].watered);
    assert_eq!(session.backpack.count_of("rice_seed"), 2);

    // 5. Planted dry plot -> watered
    assert_eq!(session.farm_interact_at(0, 0), "watered");
    assert!(session.farm_plots[0].watered);
    assert_eq!(session.map.get_tile(0, 0, 0).unwrap().tile_id, 5);

    // 6. Planted watered plot -> non-destructive growing
    assert_eq!(session.farm_interact_at(0, 0), "growing");
    assert_eq!(session.farm_plots[0].stage, 1);

    // 7. Grow to mature & harvest
    session.advance_overnight_world();
    assert_eq!(session.farm_interact_at(0, 0), "harvested");
    assert_eq!(session.backpack.count_of("fresh_rice"), 1);
    assert!(session.farm_plots[0].crop_id.is_none());
    assert_eq!(session.farm_plots[0].stage, 0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan276_per_zone_water_regions_switch_and_isolation() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("age_p276_water_zones_{stamp}"));
    fs::create_dir_all(&dir).unwrap();
    let rgba = vec![96u8; 32 * 32 * 4];
    fs::write(dir.join("a.png"), agp::assets::encode_png_rgba(32, 32, &rgba).unwrap()).unwrap();
    fs::write(
        dir.join("tileset.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.tileset/2",
            "atlases": [{"id": "a", "path": "a.png", "width": 32, "height": 32}],
            "tiles": [{"id": 1, "name": "grass_0", "atlas": "a", "rect": [0, 0, 16, 16]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let map_bytes = serde_json::to_vec(&serde_json::json!({
        "schema": "age.tilemap/2",
        "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
        "tileset": "tileset.json",
        "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 0, "y": 0, "tile_id": 1}]}]
    }))
    .unwrap();
    fs::write(dir.join("map_a.json"), &map_bytes).unwrap();
    fs::write(dir.join("map_b.json"), &map_bytes).unwrap();
    fs::write(dir.join("map_c.json"), &map_bytes).unwrap();

    // Case 1: zone-scoped project isolates zones that omit water_regions from global fallback.
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "p276_scoped",
            "tilemap": "map_a.json",
            "initial_map": "zone_a",
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "player": {"atlas": "a", "rect": [0,0,16,16], "spawn": [0.5, 0.5], "size": [1.0,1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.0},
            "postfx": {
                "enabled": true,
                "water_regions": [
                    {"min": [9.0, 9.0], "max": [10.0, 10.0]}
                ]
            },
            "zones": {
                "zone_a": {
                    "tilemap": "map_a.json",
                    "water_regions": [
                        {"min": [1.0, 0.0], "max": [2.0, 4.0]},
                        {"min": [1.0, 5.0], "max": [2.0, 8.0]}
                    ]
                },
                "zone_b": {
                    "tilemap": "map_b.json",
                    "water_regions": [
                        {"min": [4.0, 2.0], "max": [6.0, 5.0]}
                    ]
                },
                "zone_c": {
                    "tilemap": "map_c.json"
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let mut session = Window2dSession::load(&dir).unwrap();
    assert_eq!(session.postfx_cfg.water_regions.len(), 2);
    assert_eq!(session.postfx_cfg.water_regions[0].min, [1.0, 0.0]);
    assert_eq!(session.postfx_cfg.water_regions[1].max, [2.0, 8.0]);

    // World-space feedback is local to the zone where it originated.
    session.i18n.load_json("en", r#"{"literal.已浇水":"Watered"}"#).unwrap();
    session.i18n.set_locale("en").unwrap();
    session.spawn_floating_text("已浇水", [1.0; 4]);
    assert_eq!(session.floating_texts.last().unwrap().text, "Watered");
    session.water_ripples.push([1.5, 1.5, 0.1, 0.5]);
    session.water_ripple_cooldown = 0.25;

    session.switch_zone("zone_b", None).unwrap();
    assert!(session.floating_texts.is_empty());
    assert_eq!(session.postfx_cfg.water_regions.len(), 1);
    assert_eq!(session.postfx_cfg.water_regions[0].min, [4.0, 2.0]);
    assert!(session.water_ripples.is_empty());
    assert_eq!(session.water_ripple_cooldown, 0.0);

    session.switch_zone("zone_c", None).unwrap();
    assert!(session.postfx_cfg.water_regions.is_empty());

    // Case 2: legacy fallback when NO zone specifies water_regions.
    let dir_legacy = std::env::temp_dir().join(format!("age_p276_water_legacy_{stamp}"));
    fs::create_dir_all(&dir_legacy).unwrap();
    fs::copy(dir.join("a.png"), dir_legacy.join("a.png")).unwrap();
    fs::copy(dir.join("tileset.json"), dir_legacy.join("tileset.json")).unwrap();
    fs::copy(dir.join("map_a.json"), dir_legacy.join("map_a.json")).unwrap();
    fs::copy(dir.join("map_b.json"), dir_legacy.join("map_b.json")).unwrap();
    fs::write(
        dir_legacy.join("project.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "age.game2d/2",
            "title": "p276_legacy",
            "tilemap": "map_a.json",
            "initial_map": "zone_a",
            "camera": {"left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0},
            "player": {"atlas": "a", "rect": [0,0,16,16], "spawn": [0.5, 0.5], "size": [1.0,1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.0},
            "postfx": {
                "enabled": true,
                "water_regions": [
                    {"min": [2.0, 2.0], "max": [5.0, 5.0]}
                ]
            },
            "zones": {
                "zone_a": {"tilemap": "map_a.json"},
                "zone_b": {"tilemap": "map_b.json"}
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let mut legacy = Window2dSession::load(&dir_legacy).unwrap();
    assert_eq!(legacy.postfx_cfg.water_regions.len(), 1);
    assert_eq!(legacy.postfx_cfg.water_regions[0].min, [2.0, 2.0]);
    legacy.switch_zone("zone_b", None).unwrap();
    assert_eq!(legacy.postfx_cfg.water_regions.len(), 1);
    assert_eq!(legacy.postfx_cfg.water_regions[0].min, [2.0, 2.0]);

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir_legacy);
}



