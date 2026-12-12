//! PLAN-201 W2D-2A tests: SpriteFxPipeline, CanvasModulate + PointLight2d /
//! Lighting2dPass, ParticleEmitter2d, Camera2d, and SpriteAnimGraph + PaperDollRig.

use std::collections::BTreeMap;

use agp::assets::encode_png_rgba;
use agp::render2d::{
    AnimClipDef, AnimNotifyDef, Camera2d, CanvasModulate, FacingDir, Lighting2dPass,
    PaperDollLayer, PaperDollRig, PaperDollSlot, ParticleEmitter2d, ParticleEmitterConfig,
    ParticlePreset, PointLight2d, SpriteAnimGraph, SpriteBlendMode, SpriteEffect, SpriteFxCmd,
    SpriteFxPipeline, evaluate_light_at,
};
use agp::renderer::{capture::capture_png, sprite::SpriteStore, GpuDevice, OffscreenTarget};

fn make_solid_png(rgba: [u8; 4], w: u32, h: u32) -> agp::assets::ImageData {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for px in buf.chunks_exact_mut(4) {
        px.copy_from_slice(&rgba);
    }
    let bytes = encode_png_rgba(w, h, &buf).expect("encode");
    agp::assets::decode_png_bytes(&bytes, &agp::renderer::capture::sha256_hex(&bytes)).expect("decode")
}

#[test]
fn sprite_fx_pipeline_renders_hitflash_outline_additive_and_multiply() {
    let gpu = GpuDevice::new().expect("GpuDevice");
    let target = OffscreenTarget::new(&gpu, 64, 64).expect("OffscreenTarget");
    let mut store = SpriteStore::default();
    let green_img = make_solid_png([40, 200, 60, 255], 8, 8);
    store.get_or_upload(&gpu, "green", &green_img).unwrap();
    let white_img = make_solid_png([255, 255, 255, 255], 8, 8);
    store.get_or_upload(&gpu, "white", &white_img).unwrap();

    // Sprite with transparent 2px margin around a 4x4 opaque red core (8x8)
    let mut ring = vec![0u8; 8 * 8 * 4];
    for y in 2..6 {
        for x in 2..6 {
            let idx = (y * 8 + x) * 4;
            ring[idx..idx + 4].copy_from_slice(&[220, 40, 40, 255]);
        }
    }
    let ring_bytes = encode_png_rgba(8, 8, &ring).unwrap();
    let ring_img = agp::assets::decode_png_bytes(
        &ring_bytes,
        &agp::renderer::capture::sha256_hex(&ring_bytes),
    )
    .unwrap();
    store.get_or_upload(&gpu, "ring", &ring_img).unwrap();

    let pipe = SpriteFxPipeline::new(&gpu, OffscreenTarget::FORMAT).expect("SpriteFxPipeline");
    pipe.set_ortho_camera_with(gpu.queue(), 0.0, 64.0, 64.0, 0.0, 0.5);

    // Clear target black first
    {
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.view(),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        gpu.queue().submit([enc.finish()]);
    }

    let cmds = vec![
        // Top-left quadrant: green sprite rotated + HitFlash -> pure white
        SpriteFxCmd {
            center: [16.0, 16.0],
            size: [16.0, 16.0],
            pivot: [0.5, 0.5],
            rotation: 0.35,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0; 4],
            texture: "green".into(),
            blend_mode: SpriteBlendMode::Alpha,
            effect: SpriteEffect::HitFlash {
                amount: 1.0,
                color: [1.0, 1.0, 1.0],
            },
        },
        // Top-right quadrant: ring sprite with bright cyan OutlineHighlight
        SpriteFxCmd {
            center: [48.0, 16.0],
            size: [16.0, 16.0],
            pivot: [0.5, 0.5],
            rotation: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0; 4],
            texture: "ring".into(),
            blend_mode: SpriteBlendMode::Alpha,
            effect: SpriteEffect::OutlineHighlight {
                color: [0.0, 1.0, 1.0, 1.0],
                thickness_uv: 0.14,
            },
        },
        // Bottom-left quadrant: green + red Additive -> yellow
        SpriteFxCmd::simple([16.0, 48.0], [16.0, 16.0], [0.0, 0.0, 1.0, 1.0], [0.0, 0.85, 0.0, 1.0], "white"),
        SpriteFxCmd {
            center: [16.0, 48.0],
            size: [16.0, 16.0],
            pivot: [0.5, 0.5],
            rotation: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [0.85, 0.0, 0.0, 1.0],
            texture: "white".into(),
            blend_mode: SpriteBlendMode::Additive,
            effect: SpriteEffect::None,
        },
        // Bottom-right quadrant: white quad multiplied by blue tint -> blue
        SpriteFxCmd::simple([48.0, 48.0], [16.0, 16.0], [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0], "white"),
        SpriteFxCmd {
            center: [48.0, 48.0],
            size: [16.0, 16.0],
            pivot: [0.5, 0.5],
            rotation: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [0.2, 0.2, 1.0, 1.0],
            texture: "white".into(),
            blend_mode: SpriteBlendMode::Multiply,
            effect: SpriteEffect::None,
        },
    ];

    pipe.render_with(gpu.device(), gpu.queue(), target.view(), &cmds, &store)
        .expect("render_with");
    let (_, img) = capture_png(&gpu, &target).expect("capture");

    let flash_px = img.get_pixel(16, 16);
    assert!(flash_px[0] > 230 && flash_px[1] > 230 && flash_px[2] > 230, "hitflash {flash_px:?}");

    // Outer transparent ring neighbor of core at (48, 16) sits around (42, 16)
    let outline_px = img.get_pixel(42, 16);
    assert!(outline_px[1] > 200 && outline_px[2] > 200 && outline_px[0] < 30, "outline {outline_px:?}");

    let add_px = img.get_pixel(16, 48);
    assert!(add_px[0] > 80 && add_px[1] > 180, "additive glow {add_px:?}");

    let mul_px = img.get_pixel(48, 48);
    assert!(mul_px[1] < 140 && mul_px[2] > 220, "multiply darkened white to blue tint {mul_px:?}");
}

#[test]
fn lighting2d_pass_modulates_dusk_and_illuminates_point_light() {
    let gpu = GpuDevice::new().expect("GpuDevice");
    let target = OffscreenTarget::new(&gpu, 64, 64).expect("OffscreenTarget");
    let mut store = SpriteStore::default();
    let white = make_solid_png([240, 240, 240, 255], 4, 4);
    store.get_or_upload(&gpu, "white", &white).unwrap();

    let pipe = SpriteFxPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
    pipe.set_ortho_camera_with(gpu.queue(), 0.0, 16.0, 16.0, 0.0, 0.0);
    pipe.render_with(
        gpu.device(),
        gpu.queue(),
        target.view(),
        &[SpriteFxCmd::simple(
            [8.0, 8.0],
            [16.0, 16.0],
            [0.0, 0.0, 1.0, 1.0],
            [1.0; 4],
            "white",
        )],
        &store,
    )
    .unwrap();

    let light_pass = Lighting2dPass::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();
    let dusk = CanvasModulate::from_time_of_day(0.78);
    let lights = vec![PointLight2d::radial([12.0, 8.0], 4.5, [1.0, 0.85, 0.55], 1.2)];
    light_pass
        .apply(&gpu, target.view(), [0.0, 0.0, 16.0, 16.0], &dusk, &lights, None)
        .unwrap();

    let (_, img) = capture_png(&gpu, &target).unwrap();
    let dark_corner = img.get_pixel(4, 4);
    let lit_center = img.get_pixel(48, 32);
    assert!(
        lit_center[0] > dark_corner[0] + 40 && dark_corner[2] > dark_corner[0],
        "expected dusk blue corner {dark_corner:?} and warm lit pool {lit_center:?}"
    );

    let cpu_dark = evaluate_light_at(dusk.ambient, &lights, [1.0, 1.0]);
    let cpu_lit = evaluate_light_at(dusk.ambient, &lights, [12.0, 8.0]);
    assert!(cpu_lit[0] > cpu_dark[0] + 0.35);
}

#[test]
fn particle_emitter_is_deterministic_and_supports_all_presets() {
    for preset in [
        ParticlePreset::Rain,
        ParticlePreset::Snow,
        ParticlePreset::Petals,
        ParticlePreset::Fireflies,
        ParticlePreset::SoilBurst,
        ParticlePreset::WaterSplash,
    ] {
        let cfg = ParticleEmitterConfig::preset(preset, "atlas", [0, 0, 8, 8], [5.0, 5.0]);
        let mut a = ParticleEmitter2d::new(cfg.clone());
        let mut b = ParticleEmitter2d::new(cfg);
        a.burst(8);
        b.burst(8);
        for _ in 0..10 {
            a.step(1.0 / 60.0);
            b.step(1.0 / 60.0);
        }
        assert!(a.active_count() > 0);
        let cmds_a = a.emit_cmds([64, 64]).unwrap();
        let cmds_b = b.emit_cmds([64, 64]).unwrap();
        assert_eq!(cmds_a, cmds_b);
    }
}

#[test]
fn camera2d_handles_deadzone_bounds_snap_trauma_and_fade() {
    let mut cam = Camera2d {
        position: [10.0, 10.0],
        view_size: [10.0, 6.0],
        zoom: 1.0,
        integer_zoom: false,
        deadzone: [1.5, 1.0],
        smooth_speed: 10.0,
        bounds: Some([0.0, 0.0, 20.0, 16.0]),
        pixels_per_unit: Some(16.0),
        ..Default::default()
    };
    // Target inside deadzone does not move camera.
    cam.follow([11.0, 10.5], 0.1);
    assert!((cam.position[0] - 10.0).abs() < 1e-5);

    // Target far outside bounds clamps cleanly to [5..15, 3..13].
    for _ in 0..60 {
        cam.follow([40.0, 40.0], 0.05);
    }
    assert!(cam.position[0] <= 15.0 + 1e-4 && cam.position[1] <= 13.0 + 1e-4);

    // Trauma shake decays and fades advance monotonically.
    cam.add_trauma(0.8);
    cam.start_fade(1.0, 4.0);
    cam.step_effects(0.05);
    let rect = cam.visible_rect();
    assert!((rect[0] * 16.0 - (rect[0] * 16.0).round()).abs() < 1e-4);
    assert!(cam.fade_alpha > 0.15);
    assert!(cam.trauma < 0.8);
}

#[test]
fn anim_graph_mirrors_fires_notifies_once_and_composes_paperdoll() {
    let mut g = SpriteAnimGraph::new("idle");
    g.add_clip(
        "idle:south",
        AnimClipDef {
            fps: 4.0,
            looping: true,
            frames: vec![[0, 0, 16, 16]],
            notifies: vec![],
        },
    );
    g.add_clip(
        "walk:east",
        AnimClipDef {
            fps: 8.0,
            looping: true,
            frames: vec![[0, 0, 16, 16], [16, 0, 16, 16]],
            notifies: vec![],
        },
    );
    g.add_clip(
        "tool_use:south",
        AnimClipDef {
            fps: 10.0,
            looping: false,
            frames: vec![[0, 16, 16, 16], [16, 16, 16, 16], [32, 16, 16, 16]],
            notifies: vec![AnimNotifyDef {
                frame: 1,
                event: "hoe_strike".into(),
            }],
        },
    );
    g.facing = FacingDir::from_delta(-1.0, 0.0, true).unwrap();
    assert_eq!(g.facing, FacingDir::West);
    g.set_state("walk", None);
    let sample_w = g.sample().unwrap();
    assert!(sample_w.flip_x, "West reuses East clip with horizontal flip");

    g.facing = FacingDir::South;
    g.set_state("tool_use", Some("idle".into()));
    let mut events = Vec::new();
    for _ in 0..8 {
        events.extend(g.step(0.05));
    }
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event, "hoe_strike");
    assert_eq!(g.state, "idle");

    let rig = PaperDollRig {
        layers: vec![
            PaperDollLayer {
                slot: PaperDollSlot::Body,
                atlas: "doll".into(),
                rect_offset: [0, 0],
                tint: [1.0; 4],
                z_order: 0,
                visible: true,
            },
            PaperDollLayer {
                slot: PaperDollSlot::Pants,
                atlas: "doll".into(),
                rect_offset: [0, 32],
                tint: [0.3, 0.4, 0.8, 1.0],
                z_order: 1,
                visible: true,
            },
            PaperDollLayer {
                slot: PaperDollSlot::Shirt,
                atlas: "doll".into(),
                rect_offset: [0, 64],
                tint: [0.9, 0.3, 0.2, 1.0],
                z_order: 2,
                visible: true,
            },
            PaperDollLayer {
                slot: PaperDollSlot::Hair,
                atlas: "doll".into(),
                rect_offset: [0, 96],
                tint: [0.2, 0.15, 0.1, 1.0],
                z_order: 3,
                visible: true,
            },
            PaperDollLayer {
                slot: PaperDollSlot::Hat,
                atlas: "doll".into(),
                rect_offset: [0, 128],
                tint: [0.95, 0.85, 0.5, 1.0],
                z_order: 4,
                visible: true,
            },
            PaperDollLayer {
                slot: PaperDollSlot::Tool,
                atlas: "doll".into(),
                rect_offset: [0, 160],
                tint: [1.0; 4],
                z_order: 5,
                visible: true,
            },
        ],
    };
    let mut atlas_sizes = BTreeMap::new();
    atlas_sizes.insert("doll".into(), [128, 256]);
    let cmds = rig
        .compose(&sample_w, [4.0, 5.0], [1.0, 1.5], 0.5, 0.75, SpriteEffect::None, &atlas_sizes)
        .unwrap();
    assert_eq!(cmds.len(), 6);
    assert!(cmds.iter().all(|c| c.center == cmds[0].center && c.uv[0] > c.uv[2]));
}
