#![cfg(windows)]

use std::fs;
use std::path::PathBuf;

use ace_av::age_package::{ComputeShaderCommand, LargeSceneCommand, SplatCommand};
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::{
    PreparedWave3, Wave3Module, Wave3SceneProfile,
};
use glam::{Mat4, Vec3};

const PIXELS: [f32; 2] = [240.0, 160.0];
const EYE: Vec3 = Vec3::new(0.0, 4.5, 11.0);

fn view_proj() -> Mat4 {
    Camera3d {
        eye: EYE,
        target: Vec3::new(0.0, 1.0, 0.0),
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: PIXELS[0] / PIXELS[1],
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("plan190_w3_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn decode_png(png: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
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

const W3_1_SCENE: &str = r#"
node W31Parity {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 14.0
            pitch: -0.45
        }
        hemisphereLight hemi {
            sky_color: (0.7, 0.8, 0.95)
            ground_color: (0.2, 0.22, 0.25)
            energy: 1.0
        }
        terrain3d valley {
            width: 14.0
            depth: 14.0
            segments_x: 24
            segments_z: 24
            height_scale: 1.5
            seed: 7
        }
        voxelChunk3d blocks {
            dim_x: 6
            dim_y: 4
            dim_z: 6
            voxel_size: 0.45
            position: (2.0, 0.2, 0.0)
            preset: "hills"
            greedy: true
        }
        clusteredLights3d lamps {
            count: 32
            radius: 5.0
            energy: 2.0
        }
    }
}
"#;

const W3_2_SCENE: &str = r#"
node W32Parity {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 10.0
            pitch: -0.25
        }
        hemisphereLight hemi {
            sky_color: (0.7, 0.8, 0.95)
            ground_color: (0.2, 0.22, 0.25)
            energy: 1.0
        }
        computeParticles3d embers {
            count: 4096
            mode: "points"
            spread: 4.0
            particle_size: 0.08
            seed: 12
        }
        customMaterial3d jade {
            kind: "sphere"
            preset: "toon"
            position: (0.0, 1.0, 0.0)
            color: (0.25, 0.78, 0.62)
        }
    }
}
"#;

const W3_3_SCENE: &str = r#"
node W33Parity {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 12.0
            pitch: -0.35
        }
        hemisphereLight hemi {
            sky_color: (0.7, 0.8, 0.95)
            ground_color: (0.2, 0.22, 0.25)
            energy: 1.0
        }
        navMesh3d plaza {
            width: 10.0
            depth: 10.0
            cell_size: 0.5
            preset: "courtyard"
        }
        navAgent3d monk {
            navmesh: "plaza"
            start: [-3.0, 0.0, -3.0]
            goal: [3.0, 0.0, 3.0]
            speed: 3.0
        }
        ikChain3d arm {
            solver: "two_bone"
            root: [0.0, 1.0, 0.0]
            target: [1.5, 1.6, 0.0]
            lengths: [1.1, 1.0]
        }
        transmissionMaterial3d lens {
            kind: "sphere"
            position: (-1.5, 1.1, 0.5)
            ior: 1.5
            transmission: 0.92
            thickness: 1.2
        }
        postfxAdvanced3d adv_fx {
            ssao_enabled: true
            ssao_intensity: 0.9
            dof_enabled: true
            dof_focus_distance: 10.0
        }
    }
}
"#;

const W3_4_SCENE: &str = r#"
node W34Parity {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 5.5
            pitch: -0.22
        }
        hemisphereLight hemi {
            sky_color: (0.7, 0.8, 0.95)
            ground_color: (0.2, 0.22, 0.25)
            energy: 1.0
        }
        primitive3d pillar {
            kind: "box"
            width: 0.8
            height: 2.0
            depth: 0.4
            position: (0.0, 1.0, 1.1)
            color: (0.85, 0.15, 0.15)
        }
        splat3d hero {
            preset: "sculpture"
            count: 4096
            sort_mode: "gpu_radix"
            depth_test: true
            seed: 42
        }
    }
}
"#;

const W3_UNIFIED_SCENE: &str = r#"
node W3UnifiedParity {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 9.0
            pitch: -0.3
        }
        hemisphereLight hemi {
            sky_color: (0.72, 0.82, 0.96)
            ground_color: (0.22, 0.25, 0.28)
            energy: 1.0
        }
        terrain3d ground {
            width: 12.0
            depth: 12.0
            segments_x: 16
            segments_z: 16
            height_scale: 0.8
            seed: 3
        }
        voxelChunk3d altar {
            dim_x: 4
            dim_y: 3
            dim_z: 4
            voxel_size: 0.4
            position: (-2.5, 0.0, 0.0)
            preset: "flat"
            greedy: true
        }
        customMaterial3d relic {
            kind: "torus"
            preset: "hologram"
            position: (2.2, 1.2, 0.0)
            color: (0.3, 0.85, 1.0)
        }
        computeParticles3d mist {
            count: 2048
            mode: "points"
            spread: 3.5
            seed: 19
        }
        transmissionMaterial3d vitrine {
            kind: "box"
            position: (0.0, 1.1, 1.3)
            ior: 1.48
            transmission: 0.85
            thickness: 0.8
        }
        splat3d centerpiece {
            preset: "ring"
            count: 4096
            sort_mode: "gpu_radix"
            depth_test: true
            seed: 99
        }
    }
}
"#;

#[test]
fn plan190_w3_1_to_w3_4_av_ac_a2r_parity() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let root = temp_root("tiers");
    let vp = view_proj();

    let cases = [
        ("w31", W3_1_SCENE, Wave3SceneProfile::LargeScene),
        ("w32", W3_2_SCENE, Wave3SceneProfile::ComputeShader),
        ("w33", W3_3_SCENE, Wave3SceneProfile::AdvancedSim),
        ("w34", W3_4_SCENE, Wave3SceneProfile::GaussianSplat),
    ];

    for (tag, src, profile) in cases {
        let proj = root.join(format!("{tag}_proj"));
        let ac_dir = root.join(format!("{tag}_ac"));
        let a2r_dir = root.join(format!("{tag}_a2r"));
        fs::create_dir_all(&proj).unwrap();
        fs::write(proj.join("main.at"), src).unwrap();
        let modules = vec![("main".to_string(), src.to_string())];

        let mut s_av =
            PreparedWave3::prepare_av(&modules, "main", proj.clone(), profile, PIXELS, EYE, vp)
                .expect("av prepare")
                .mount(&mut runtime, PIXELS, EYE, vp)
                .expect("av mount");
        let w_av = s_av.wave3_witness().unwrap();
        let (_, png_av, _, _) = runtime.capture(s_av.surface(), &format!("{tag}-av")).unwrap();
        s_av.close(&mut runtime).unwrap();

        let mut s_ac = PreparedWave3::prepare_module(
            &modules,
            "main",
            proj.clone(),
            Wave3Module::Ac {
                directory: &ac_dir,
                prebuilt: false,
                profile,
            },
            PIXELS,
            EYE,
            vp,
        )
        .expect("ac prepare")
        .mount(&mut runtime, PIXELS, EYE, vp)
        .expect("ac mount");
        let w_ac = s_ac.wave3_witness().unwrap();
        let (_, png_ac, _, _) = runtime.capture(s_ac.surface(), &format!("{tag}-ac")).unwrap();
        assert_eq!(max_channel_diff(&png_av, &png_ac), 0, "{tag} AV != AC");
        assert_eq!(w_av, w_ac, "{tag} AV != AC witness");
        s_ac.close(&mut runtime).unwrap();

        let mut s_a2r = PreparedWave3::prepare_module(
            &modules,
            "main",
            proj,
            Wave3Module::A2r {
                directory: &a2r_dir,
                prebuilt: false,
                profile,
            },
            PIXELS,
            EYE,
            vp,
        )
        .expect("a2r prepare")
        .mount(&mut runtime, PIXELS, EYE, vp)
        .expect("a2r mount");
        let w_a2r = s_a2r.wave3_witness().unwrap();
        let (_, png_a2r, _, _) = runtime.capture(s_a2r.surface(), &format!("{tag}-a2r")).unwrap();
        assert_eq!(max_channel_diff(&png_av, &png_a2r), 0, "{tag} AV != A2R");
        assert_eq!(w_av, w_a2r, "{tag} AV != A2R witness");
        s_a2r.close(&mut runtime).unwrap();
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn plan190_w3_unified_commands_prebuilt_and_tamper_controls() {
    let gpu = GpuDevice::new().expect("headless gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let root = temp_root("unified");
    let proj = root.join("proj");
    let ac_dir = root.join("ac");
    let a2r_dir = root.join("a2r");
    fs::create_dir_all(&proj).unwrap();
    fs::write(proj.join("main.at"), W3_UNIFIED_SCENE).unwrap();
    let modules = vec![("main".to_string(), W3_UNIFIED_SCENE.to_string())];
    let vp = view_proj();

    let run_seq = |rt: &mut SurfaceRuntime, mut sess: autographics_auto_driver::lighting_env_scene::LightingEnvSession, tag: &str| {
        let (_, p0, _, _) = rt.capture(sess.surface(), &format!("{tag}-0")).unwrap();
        sess.large_scene_command(
            rt,
            &LargeSceneCommand::SetVoxel {
                id: "altar".into(),
                x: 1,
                y: 2,
                z: 1,
                block: 2,
            },
        )
        .unwrap();
        sess.compute_shader_command(
            rt,
            &ComputeShaderCommand::SetCustomUniforms {
                id: "relic".into(),
                slot: 0,
                value: [1.0, 0.2, 0.4, 1.0],
            },
        )
        .unwrap();
        sess.gaussian_splat_command(
            rt,
            &SplatCommand::SetSplatParams {
                id: "centerpiece".into(),
                splat_scale: 1.4,
                opacity_scale: 0.9,
                sort_mode: "none".into(),
                depth_test: false,
            },
        )
        .unwrap();
        let w1 = sess.wave3_witness().unwrap();
        let (_, p1, _, _) = rt.capture(sess.surface(), &format!("{tag}-1")).unwrap();
        assert!(max_channel_diff(&p0, &p1) > 10, "{tag}: commands had no effect");
        sess.send(rt, "Restart").unwrap();
        let (_, p_reset, _, _) = rt.capture(sess.surface(), &format!("{tag}-r")).unwrap();
        let dr = max_channel_diff(&p0, &p_reset);
        let a = decode_png(&p0);
        let b = decode_png(&p_reset);
        let diff_px = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(x, y)| x != y).count();
        assert_eq!((dr, diff_px), (0, 0), "{tag}: Restart mismatch max={dr} pixels={diff_px}");
        sess.close(rt).unwrap();
        (p0, p1, w1)
    };

    let s_av = PreparedWave3::prepare_av(
        &modules,
        "main",
        proj.clone(),
        Wave3SceneProfile::Unified,
        PIXELS,
        EYE,
        vp,
    )
    .unwrap()
    .mount(&mut runtime, PIXELS, EYE, vp)
    .unwrap();
    let (av0, av1, wav) = run_seq(&mut runtime, s_av, "u-av");

    // Compile AC & A2R fresh
    let s_ac = PreparedWave3::prepare_module(
        &modules,
        "main",
        proj.clone(),
        Wave3Module::Ac {
            directory: &ac_dir,
            prebuilt: false,
            profile: Wave3SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .unwrap()
    .mount(&mut runtime, PIXELS, EYE, vp)
    .unwrap();
    let (ac0, ac1, wac) = run_seq(&mut runtime, s_ac, "u-ac");
    assert_eq!(max_channel_diff(&av0, &ac0), 0);
    assert_eq!(max_channel_diff(&av1, &ac1), 0);
    assert_eq!(wav, wac);

    let s_a2r = PreparedWave3::prepare_module(
        &modules,
        "main",
        proj.clone(),
        Wave3Module::A2r {
            directory: &a2r_dir,
            prebuilt: false,
            profile: Wave3SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .unwrap()
    .mount(&mut runtime, PIXELS, EYE, vp)
    .unwrap();
    let (a2r0, a2r1, wa2r) = run_seq(&mut runtime, s_a2r, "u-a2r");
    assert_eq!(max_channel_diff(&av0, &a2r0), 0);
    assert_eq!(max_channel_diff(&av1, &a2r1), 0);
    assert_eq!(wav, wa2r);

    // Prebuilt cold load AC & A2R
    let s_ac_load = PreparedWave3::prepare_module(
        &modules,
        "main",
        proj.clone(),
        Wave3Module::Ac {
            directory: &ac_dir,
            prebuilt: true,
            profile: Wave3SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .unwrap()
    .mount(&mut runtime, PIXELS, EYE, vp)
    .unwrap();
    let (ac_l0, _, _) = run_seq(&mut runtime, s_ac_load, "u-ac-load");
    assert_eq!(max_channel_diff(&av0, &ac_l0), 0);

    let s_a2r_load = PreparedWave3::prepare_module(
        &modules,
        "main",
        proj.clone(),
        Wave3Module::A2r {
            directory: &a2r_dir,
            prebuilt: true,
            profile: Wave3SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .unwrap()
    .mount(&mut runtime, PIXELS, EYE, vp)
    .unwrap();
    let (a2r_l0, _, _) = run_seq(&mut runtime, s_a2r_load, "u-a2r-load");
    assert_eq!(max_channel_diff(&av0, &a2r_l0), 0);

    // Negative controls: missing dir + tampered AC/A2R receipts
    let missing = root.join("missing_dir");
    assert!(PreparedWave3::prepare_module(
        &modules,
        "main",
        proj.clone(),
        Wave3Module::Ac {
            directory: &missing,
            prebuilt: true,
            profile: Wave3SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .is_err());

    let ac_receipt = ac_dir.join("main.wave2-textures.json");
    let orig_ac_receipt = fs::read(&ac_receipt).unwrap();
    fs::write(&ac_receipt, b"{}").unwrap();
    assert!(PreparedWave3::prepare_module(
        &modules,
        "main",
        proj.clone(),
        Wave3Module::Ac {
            directory: &ac_dir,
            prebuilt: true,
            profile: Wave3SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .is_err());
    fs::write(&ac_receipt, orig_ac_receipt).unwrap();

    let a2r_receipt = a2r_dir.join("main.a2rmod.json");
    fs::write(&a2r_receipt, b"{\"abi\":\"bad\"}").unwrap();
    assert!(PreparedWave3::prepare_module(
        &modules,
        "main",
        proj,
        Wave3Module::A2r {
            directory: &a2r_dir,
            prebuilt: true,
            profile: Wave3SceneProfile::Unified,
        },
        PIXELS,
        EYE,
        vp,
    )
    .is_err());

    let _ = fs::remove_dir_all(&root);
}
