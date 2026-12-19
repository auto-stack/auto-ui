#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use agp::assets::{decode_png_bytes, encode_png_rgba};
use agp::gameplay2d::{
    load_verified, save_atomic, AStarGrid2d, Container, CraftRecipe, CraftingBook, ItemDef,
    ItemQuality, ItemRegistry, RecipeIngredient, SaveV2Payload, WorldClock,
};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::physics2d::{
    BodyKind2d, BodySpec2d, ColliderShape2d, ElevationState, PhysicsWorld2d,
};
use agp::render2d::autobump::{autobump_rect, AutoBumpConfig};
use agp::render2d::lighting2d::{CanvasModulate, Lighting2dPass, PointLight2d};
use agp::render2d::particles2d::{ParticleEmitter2d, ParticleEmitterConfig, ParticlePreset};
use agp::render2d::sprite_fx::SpriteFxPipeline;
use agp::render2d::tilemap_v2::{
    TileCellV2, TileMapV2, TileMapV2Camera, TileMapV2Entity, TileMapV2Renderer,
};
use agp::render2d::{GridProjection, LayerPass, TileDef, TileSetAtlas, TileSetV2};
use agp::renderer::capture::{capture_png, sha256_hex};
use agp::renderer::sprite::SpriteStore;
use agp::renderer::target::OffscreenTarget;
use agp::renderer::GpuDevice;
use autographics_auto_driver::tilemap::{A2rTileMapModule, AcTileMapModule, PreparedTileMap};
use autographics_auto_driver::AssetProfile;

#[path = "../../autographics-prototype/tests/support/plan099.rs"]
mod fixture;

const RESOURCES_SRC: &str = "let grid = map2d.load(\"level.json\")\n";

const SINGLE_MAIN: &str = r#"use resources: grid
node MapDemo {
    model {
        var x int = 14
    }
    on Life.Tick {
        x = x + 1
    }
    view-2d {
        shape2d hero {
            kind: quad
            position: (15.5, 15.5)
            size: (0.4, 0.6)
        }
        tilemap ground {
            asset: grid
            layer: 0
            camera_x: .x
        }
        tilemap foreground {
            asset: grid
            layer: 1
            order: 4
            camera_x: .x
        }
    }
}

fn graphics_tick() int {
    let wall Sweep2D = query2d.sweep(0, true, 1.0, 0.0)
    let moved = row.shift(0, wall.t, 0.0)
    let x_now = row.world(0, 0)
    let token = render2d.spawn("hero", x_now, 15.5)
    let paint = render2d.frame(token, "atlas.png", 2, 0)
    let near Cast2D = query2d.segment(0, true, 15.5, 15.5, 18.5, 15.5)
    return near.node
}
"#;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("plan207_{tag}_{}_{nanos}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn decode_png(png: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .expect("png info");
    let mut bytes = vec![0u8; reader.output_buffer_size().expect("png buf")];
    let info = reader.next_frame(&mut bytes).expect("png frame");
    bytes.truncate(info.buffer_size());
    bytes
}

fn max_channel_diff(a_png: &[u8], b_png: &[u8]) -> u8 {
    let a = decode_png(a_png);
    let b = decode_png(b_png);
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

fn assert_non_blank(png: &[u8], label: &str) {
    let px = decode_png(png);
    assert!(px.len() >= 16, "{label}: too few bytes");
    let first = &px[0..4];
    let varies = px.chunks_exact(4).any(|p| p != first);
    assert!(varies, "{label}: rendered frame is uniform/blank");
}

fn create_tilemap_fixture(root: &Path) {
    let mut rgba = vec![0u8; 16 * 16 * 4];
    rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
    rgba[8..12].copy_from_slice(&[0, 0, 255, 255]);
    rgba[1020..1024].copy_from_slice(&[0, 255, 0, 255]);
    let png = encode_png_rgba(16, 16, &rgba).expect("encode png");
    fs::write(root.join("atlas.png"), &png).expect("write atlas.png");
    let map = fixture::document(&sha256_hex(&png));
    fs::write(
        root.join("level.json"),
        serde_json::to_vec(&map).expect("serialize level.json"),
    )
    .expect("write level.json");
}

fn build_synthetic_64x64_atlas_png() -> Vec<u8> {
    let mut rgba = vec![0u8; 64 * 64 * 4];
    let colors = [
        [72u8, 152, 68, 255],  // tile 1: meadow grass
        [156, 128, 86, 255],   // tile 2: stone path
        [52, 118, 178, 255],   // tile 3: pond water
        [192, 110, 62, 255],   // tile 4: wooden beam / roof
    ];
    for ty in 0..2u32 {
        for tx in 0..2u32 {
            let col = colors[(ty * 2 + tx) as usize];
            for ly in 0..32u32 {
                for lx in 0..32u32 {
                    let px = tx * 32 + lx;
                    let py = ty * 32 + ly;
                    let i = ((py * 64 + px) * 4) as usize;
                    let shade = if lx == 0 || ly == 0 { 12i16 } else { 0i16 };
                    rgba[i] = (col[0] as i16 - shade).clamp(0, 255) as u8;
                    rgba[i + 1] = (col[1] as i16 - shade).clamp(0, 255) as u8;
                    rgba[i + 2] = (col[2] as i16 - shade).clamp(0, 255) as u8;
                    rgba[i + 3] = 255;
                }
            }
        }
    }
    encode_png_rgba(64, 64, &rgba).expect("encode 64x64 atlas")
}

#[test]
fn w2d_4_av_ac_a2r_2d_tilemap_and_graphics_hook_parity() {
    let scratch = TempDir::new("tri2d");
    let assets_root = scratch.path().join("assets");
    fs::create_dir_all(&assets_root).unwrap();
    create_tilemap_fixture(&assets_root);

    let sources = vec![
        ("main".to_string(), SINGLE_MAIN.to_string()),
        ("resources".to_string(), RESOURCES_SRC.to_string()),
    ];

    let mut runtime = SurfaceRuntime::new(GpuDevice::new().expect("GpuDevice")).expect("runtime");

    // 1) AV
    let mut s_av = PreparedTileMap::prepare(&sources, "main", &assets_root, [16, 16], 15)
        .expect("prepare av")
        .mount(&mut runtime, [128.0, 128.0])
        .expect("mount av");
    assert_eq!(s_av.backend(), "av");
    s_av.set_graphics_tick("graphics_tick").expect("av hook");
    for _ in 0..1 {
        s_av.tick(&mut runtime).expect("av tick");
    }
    runtime.frame(None, &Default::default()).expect("av frame");
    let (_, av_png, _, _) = runtime.capture(s_av.surface(), "av").expect("av capture");
    assert_non_blank(&av_png, "av");
    let av_rows = s_av.gfx_mut().rows()[0].world;
    s_av.stop(&mut runtime).expect("stop av");

    // 2) AC (fresh build + cold load)
    let ac_dir = scratch.path().join("ac-out");
    let ac_mod = AcTileMapModule::build_hooked(sources.clone(), "main", &ac_dir, "graphics_tick")
        .expect("ac build");
    let mut s_ac = PreparedTileMap::prepare_ac(ac_mod, &assets_root, [16, 16], 15)
        .expect("prepare ac")
        .mount(&mut runtime, [128.0, 128.0])
        .expect("mount ac");
    assert_eq!(s_ac.backend(), "ac");
    for _ in 0..1 {
        s_ac.tick(&mut runtime).expect("ac tick");
    }
    runtime.frame(None, &Default::default()).expect("ac frame");
    let (_, ac_png, _, _) = runtime.capture(s_ac.surface(), "ac").expect("ac capture");
    assert_eq!(max_channel_diff(&av_png, &ac_png), 0, "AV vs AC pixel diff");
    assert!((s_ac.gfx_mut().rows()[0].world[0] - av_rows[0]).abs() < 1e-5);
    s_ac.stop(&mut runtime).expect("stop ac");

    let ac_cold = AcTileMapModule::load(sources.clone(), "main", &ac_dir).expect("ac load");
    let mut s_ac_cold = PreparedTileMap::prepare_ac(ac_cold, &assets_root, [16, 16], 15)
        .expect("prepare ac cold")
        .mount(&mut runtime, [128.0, 128.0])
        .expect("mount ac cold");
    for _ in 0..1 {
        s_ac_cold.tick(&mut runtime).expect("ac cold tick");
    }
    runtime.frame(None, &Default::default()).expect("ac cold frame");
    let (_, ac_cold_png, _, _) = runtime
        .capture(s_ac_cold.surface(), "ac_cold")
        .expect("ac cold capture");
    assert_eq!(max_channel_diff(&av_png, &ac_cold_png), 0, "AV vs AC cold diff");
    s_ac_cold.stop(&mut runtime).expect("stop ac cold");

    // 3) A2R (fresh build + cold load)
    let a2r_dir = scratch.path().join("a2r-out");
    let a2r_mod = A2rTileMapModule::build_with_hook(
        sources.clone(),
        "main",
        &a2r_dir,
        AssetProfile::Map,
        Some("graphics_tick"),
    )
    .expect("a2r build");
    let mut s_a2r = PreparedTileMap::prepare_a2r(a2r_mod, &assets_root, [16, 16], 15)
        .expect("prepare a2r")
        .mount(&mut runtime, [128.0, 128.0])
        .expect("mount a2r");
    assert_eq!(s_a2r.backend(), "a2r");
    s_a2r.set_graphics_tick("graphics_tick").expect("a2r hook");
    for _ in 0..1 {
        s_a2r.tick(&mut runtime).expect("a2r tick");
    }
    runtime.frame(None, &Default::default()).expect("a2r frame");
    let (_, a2r_png, _, _) = runtime.capture(s_a2r.surface(), "a2r").expect("a2r capture");
    assert_eq!(max_channel_diff(&av_png, &a2r_png), 0, "AV vs A2R pixel diff");
    assert!((s_a2r.gfx_mut().rows()[0].world[0] - av_rows[0]).abs() < 1e-5);
    s_a2r.stop(&mut runtime).expect("stop a2r");

    let a2r_cold =
        A2rTileMapModule::load(sources, "main", &a2r_dir, AssetProfile::Map).expect("a2r load");
    let mut s_a2r_cold = PreparedTileMap::prepare_a2r(a2r_cold, &assets_root, [16, 16], 15)
        .expect("prepare a2r cold")
        .mount(&mut runtime, [128.0, 128.0])
        .expect("mount a2r cold");
    s_a2r_cold.set_graphics_tick("graphics_tick").expect("a2r cold hook");
    for _ in 0..1 {
        s_a2r_cold.tick(&mut runtime).expect("a2r cold tick");
    }
    runtime.frame(None, &Default::default()).expect("a2r cold frame");
    let (_, a2r_cold_png, _, _) = runtime
        .capture(s_a2r_cold.surface(), "a2r_cold")
        .expect("a2r cold capture");
    assert_eq!(max_channel_diff(&av_png, &a2r_cold_png), 0, "AV vs A2R cold diff");
    s_a2r_cold.stop(&mut runtime).expect("stop a2r cold");
}

#[test]
fn w2d_4_wave2d_runtime_systems_deterministic_parity() {
    let run_once = |tag: &str| -> String {
        let dir = TempDir::new(tag);
        let atlas_png = build_synthetic_64x64_atlas_png();
        let atlas_sha = sha256_hex(&atlas_png);
        fs::write(dir.path().join("atlas.png"), &atlas_png).unwrap();
        let atlas_img = decode_png_bytes(&atlas_png, &atlas_sha).unwrap();
        let bump = autobump_rect(&atlas_img, [32, 0, 32, 32], &AutoBumpConfig::top_down_default())
            .expect("autobump");

        let mut ts = TileSetV2::empty();
        ts.add_atlas(TileSetAtlas {
            id: "main".into(),
            path: "atlas.png".into(),
            sha256: Some(atlas_sha),
            width: 64,
            height: 64,
        })
        .unwrap();
        let mut t1 = TileDef::new(1, "grass", "main", [0, 0, 32, 32]);
        t1.solid = false;
        let mut t2 = TileDef::new(2, "wall", "main", [32, 0, 32, 32]);
        t2.solid = true;
        t2.bump = Some(bump.shape);
        ts.upsert_tile(t1).unwrap();
        ts.upsert_tile(t2).unwrap();

        let mut map = TileMapV2::new(GridProjection::square(1.0), ts).unwrap();
        map.add_layer("ground", LayerPass::Ground, 0, 0);
        for y in 0..8 {
            for x in 0..8 {
                let id = if x == 4 && y != 3 { 2 } else { 1 };
                map.set_tile(0, x, y, TileCellV2::new(id)).unwrap();
            }
        }

        // AStarGrid2d + Physics + Elevation jump + Container/Craft + SaveV2 check
        let astar = AStarGrid2d::from_tilemap_v2(&map, [0, 0], [7, 7], false);
        let path = astar.find_path([1, 1], [6, 6]).expect("path through gap");
        assert!(path.contains(&[4, 3]));

        let mut phys = PhysicsWorld2d::new([0.0, 0.0]);
        let hero = phys
            .add_body(BodySpec2d {
                kind: BodyKind2d::Kinematic,
                pos: [1.5, 1.5],
                shape: ColliderShape2d::Box {
                    half_extents: [0.3, 0.3],
                },
                is_sensor: false,
                base_elevation: 0.0,
                height: 0.4,
                tag: "hero".into(),
            })
            .expect("add_body");
        let _ = phys.move_character_2d(hero, [0.5, 0.0], 0.016, 0.25);
        let mut elev = ElevationState::new(0.0);
        assert!(elev.jump(8.5));
        elev.step(0.1, 22.0);
        assert!(elev.z > 0.2);

        let mut reg = ItemRegistry::new();
        reg.register(ItemDef {
            id: "rice".into(),
            name: "Rice".into(),
            max_stack: 99,
            sell_price: 40,
            edible: false,
            tool_kind: None,
        category: Default::default(),
        description: String::new(),
        buy_price: 0,
        consumable: None,
        });
        reg.register(ItemDef {
            id: "cake".into(),
            name: "Cake".into(),
            max_stack: 99,
            sell_price: 120,
            edible: true,
            tool_kind: None,
        category: Default::default(),
        description: String::new(),
        buy_price: 0,
        consumable: None,
        });
        let mut bag = Container::new_backpack();
        bag.add_item("rice", 4, ItemQuality::Normal, &reg);
        let mut book = CraftingBook::new();
        book.add_recipe(CraftRecipe {
            id: "bake".into(),
            output_id: "cake".into(),
            output_count: 1,
            ingredients: vec![RecipeIngredient {
                item_id: "rice".into(),
                count: 2,
            }],
        });
        book.craft("bake", &mut bag, &reg).unwrap();
        let save_path = dir.path().join("save2.json");
        let payload = SaveV2Payload {
            clock: WorldClock::default(),
            gold: 500,
            current_map: "farm".into(),
            player_pos: [2.0, 1.5],
            backpack: bag,
            shipping_bin: Container::new_shipping_bin(),
            machines: vec![],
            dialogue_flags: Default::default(),
            npc_friendship: Default::default(),
            npc_positions: Default::default(),
        };
        save_atomic(&save_path, &payload).unwrap();
        let loaded = load_verified(&save_path).unwrap();
        assert_eq!(loaded, payload);

        // GPU Render (TileMapV2 + Lighting2dPass + ParticleEmitter2d + SpriteFxPipeline)
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 640, 360).expect("OffscreenTarget");
        let mut tm_r = TileMapV2Renderer::new(&gpu, OffscreenTarget::FORMAT, 16_384).unwrap();
        tm_r.register_tileset_atlases(&gpu, dir.path(), map.tileset())
            .unwrap();
        let lighting = Lighting2dPass::new(&gpu, OffscreenTarget::FORMAT, 640, 360).unwrap();
        let fx = SpriteFxPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
        let mut store = SpriteStore::default();
        store.get_or_upload(&gpu, "atlas.png", &atlas_img).unwrap();

        let mut emitter = ParticleEmitter2d::new(ParticleEmitterConfig::preset(
            ParticlePreset::Fireflies,
            "atlas.png",
            [0, 0, 32, 32],
            [3.5, 3.5],
        ));
        emitter.burst(24);
        emitter.step(0.25);
        let fx_cmds = emitter.emit_cmds([64, 64]).unwrap();

        let cam = TileMapV2Camera {
            left: 0.0,
            top: 0.0,
            width: 8.0,
            height: 4.5,
            clear_color: iced_wgpu::wgpu::Color {
                r: 0.05,
                g: 0.08,
                b: 0.12,
                a: 1.0,
            },
        };
        tm_r.sync_and_render(&gpu, target.view(), &mut map, &cam, 0.25, &[])
            .unwrap();
        fx.set_ortho_camera_with(
            gpu.queue(),
            cam.left,
            cam.left + cam.width,
            cam.top + cam.height,
            cam.top,
            0.25,
        );
        fx.render_with(gpu.device(), gpu.queue(), target.view(), &fx_cmds, &store)
            .unwrap();
        let mod_light = CanvasModulate::from_time_of_day(0.75);
        let lights = [PointLight2d::radial([3.5, 3.5], 3.2, [1.0, 0.85, 0.5], 1.2)];
        lighting
            .apply(
                &gpu,
                target.view(),
                [cam.left, cam.top, cam.width, cam.height],
                &mod_light,
                &lights,
                None,
            )
            .unwrap();
        let (png, _) = capture_png(&gpu, &target).expect("capture parity");
        assert_non_blank(&png, tag);
        sha256_hex(&png)
    };

    let sha_a = run_once("det_a");
    let sha_b = run_once("det_b");
    assert_eq!(sha_a, sha_b, "Wave 2D GPU output must be deterministic");
}

#[test]
fn w2d_4_large_map_120x120x6_100_entities_lighting_60fps_gate() {
    let dir = TempDir::new("perf120");
    let atlas_png = build_synthetic_64x64_atlas_png();
    let atlas_sha = sha256_hex(&atlas_png);
    fs::write(dir.path().join("atlas.png"), &atlas_png).unwrap();
    let atlas_img = decode_png_bytes(&atlas_png, &atlas_sha).unwrap();

    let mut ts = TileSetV2::empty();
    ts.add_atlas(TileSetAtlas {
        id: "main".into(),
        path: "atlas.png".into(),
        sha256: Some(atlas_sha),
        width: 64,
        height: 64,
    })
    .unwrap();
    for (id, name, rect) in [
        (1u32, "grass", [0, 0, 32, 32]),
        (2, "stone", [32, 0, 32, 32]),
        (3, "water", [0, 32, 32, 32]),
        (4, "roof", [32, 32, 32, 32]),
    ] {
        ts.upsert_tile(TileDef::new(id, name, "main", rect))
            .unwrap();
    }

    let mut map = TileMapV2::new(GridProjection::square(1.0), ts).unwrap();
    let layers = [
        ("ground", LayerPass::Ground, 0, 0),
        ("terrain_blend", LayerPass::Ground, 1, 0),
        ("water_anim", LayerPass::Ground, 2, 0),
        ("decor", LayerPass::Overlay, 3, 0),
        ("objects_ysort", LayerPass::YSort, 4, 0),
        ("roofs_overlay", LayerPass::Overhead, 5, 1),
    ];
    for (l_idx, (name, pass, order, elev)) in layers.into_iter().enumerate() {
        map.add_layer(name, pass, order, elev);
        for y in 0..120i32 {
            for x in 0..120i32 {
                let tile_id = match l_idx {
                    0 => 1,
                    1 if (x + y) % 7 == 0 => 2,
                    2 if x % 24 == 5 => 3,
                    3 if (x * 3 + y) % 19 == 0 => 2,
                    4 if (x % 12 == 3) && (y % 10 == 4) => 4,
                    5 if (x % 20 == 2) && (y % 20 == 2) => 4,
                    _ => continue,
                };
                map.set_tile(l_idx, x, y, TileCellV2::new(tile_id)).unwrap();
            }
        }
    }

    let gpu = GpuDevice::new().expect("GpuDevice");
    let target = OffscreenTarget::new(&gpu, 1280, 720).expect("OffscreenTarget");
    let mut tm_r = TileMapV2Renderer::new(&gpu, OffscreenTarget::FORMAT, 262_144).unwrap();
    tm_r.register_tileset_atlases(&gpu, dir.path(), map.tileset())
        .unwrap();
    let lighting = Lighting2dPass::new(&gpu, OffscreenTarget::FORMAT, 1280, 720).unwrap();
    let fx = SpriteFxPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
    let mut store = SpriteStore::default();
    store.get_or_upload(&gpu, "atlas.png", &atlas_img).unwrap();

    let mut entities: Vec<TileMapV2Entity> = (0..120)
        .map(|i| {
            let ex = 10.0 + (i % 15) as f32 * 2.5;
            let ey = 10.0 + (i / 15) as f32 * 2.5;
            TileMapV2Entity {
                atlas: "main".into(),
                rect: [32, 32, 32, 32],
                world_pos: [ex, ey],
                size: [0.9, 1.1],
                foot_y: ey + 0.5,
                flip_x: i % 2 == 0,
                color: [1.0, 1.0, 1.0, 1.0],
            }
        })
        .collect();

    let lights: Vec<PointLight2d> = (0..16)
        .map(|i| {
            let lx = 14.0 + (i % 4) as f32 * 8.0;
            let ly = 12.0 + (i / 4) as f32 * 6.0;
            PointLight2d::radial([lx, ly], 5.5, [1.0, 0.84, 0.48], 1.1)
        })
        .collect();
    let modulate = CanvasModulate::from_time_of_day(0.74);

    let mut emitter = ParticleEmitter2d::new(ParticleEmitterConfig::preset(
        ParticlePreset::Fireflies,
        "atlas.png",
        [0, 0, 32, 32],
        [24.0, 20.0],
    ));
    emitter.burst(200);

    // Warm up chunk uploads and pipelines for 5 frames
    for f in 0..5u32 {
        let cam = TileMapV2Camera {
            left: 10.0,
            top: 8.0,
            width: 32.0,
            height: 18.0,
            clear_color: iced_wgpu::wgpu::Color {
                r: 0.08,
                g: 0.12,
                b: 0.16,
                a: 1.0,
            },
        };
        tm_r.sync_and_render(&gpu, target.view(), &mut map, &cam, f as f32 * 0.016, &entities)
            .unwrap();
        let _ = gpu
            .device()
            .poll(iced_wgpu::wgpu::PollType::wait_indefinitely());
    }

    let rebuilt_before = tm_r.rebuilt_chunks;
    let mut frame_ms = Vec::with_capacity(60);

    for f in 0..60u32 {
        let t0 = Instant::now();
        let t = f as f32 * (1.0 / 60.0);
        for (idx, ent) in entities.iter_mut().enumerate() {
            let phase = t + idx as f32 * 0.1;
            ent.world_pos[1] += phase.sin() * 0.005;
            ent.foot_y = ent.world_pos[1] + 0.5;
        }
        emitter.step(1.0 / 60.0);
        let fx_cmds = emitter.emit_cmds([64, 64]).unwrap();

        let cam = TileMapV2Camera {
            left: 8.0 + (f as f32 * 0.25),
            top: 6.0 + (f as f32 * 0.12),
            width: 32.0,
            height: 18.0,
            clear_color: iced_wgpu::wgpu::Color {
                r: 0.08,
                g: 0.12,
                b: 0.16,
                a: 1.0,
            },
        };
        tm_r.sync_and_render(&gpu, target.view(), &mut map, &cam, t, &entities)
            .unwrap();
        fx.set_ortho_camera_with(
            gpu.queue(),
            cam.left,
            cam.left + cam.width,
            cam.top + cam.height,
            cam.top,
            t,
        );
        fx.render_with(gpu.device(), gpu.queue(), target.view(), &fx_cmds, &store)
            .unwrap();
        lighting
            .apply(
                &gpu,
                target.view(),
                [cam.left, cam.top, cam.width, cam.height],
                &modulate,
                &lights,
                None,
            )
            .unwrap();
        let _ = gpu
            .device()
            .poll(iced_wgpu::wgpu::PollType::wait_indefinitely());
        frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    assert_eq!(
        tm_r.rebuilt_chunks - rebuilt_before,
        0,
        "camera panning over cached 120x120x6 map must trigger 0 chunk rebuilds"
    );

    let (final_png, _) = capture_png(&gpu, &target).expect("capture perf final");
    assert_non_blank(&final_png, "perf_120x120x6");

    let sum_ms: f64 = frame_ms.iter().sum();
    let avg_ms = sum_ms / frame_ms.len() as f64;
    let mut sorted = frame_ms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p95_ms = sorted[((sorted.len() as f64 * 0.95) as usize).min(sorted.len() - 1)];
    let fps = 1000.0 / avg_ms.max(0.001);
    println!("PERF_GATE_120x120x6 avg_ms={avg_ms:.3} p95_ms={p95_ms:.3} fps={fps:.1}");

    #[cfg(not(debug_assertions))]
    assert!(
        avg_ms <= 16.67,
        "Release 120x120x6 + 120 entities + 16 lights must sustain >= 60fps (<=16.67ms), got {avg_ms:.3}ms"
    );
    #[cfg(debug_assertions)]
    assert!(
        avg_ms <= 80.0,
        "Debug 120x120x6 frame time regression: {avg_ms:.3}ms"
    );
}
