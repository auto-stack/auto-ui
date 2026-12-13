use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::lighting_env::{
    DirLightDef, HemisphereLightDef, InstancedLitBatch, InstancedLitItem, LightingEnvFrame,
};
use agp::render3d::{
    generate_primitive, solve_ccd, solve_two_bone, Camera3d, KeyframePreset, KeyframeRigSpec,
    KeyframeRigState, MeshPipeline, MeshStore, NavAgentSpec, NavAgentState, NavMeshGrid,
    NavMeshPreset, NavMeshSpec, PostFxDef, PrimitiveKind, PrimitiveSpec, Projection,
    TransmissionSpec,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

const CLEAR_DARK: [f32; 4] = [0.03, 0.04, 0.06, 1.0];

fn perspective_vp(eye: Vec3, target: Vec3, aspect: f32) -> Mat4 {
    Camera3d {
        eye,
        target,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn diff_count(a_png: &[u8], b_png: &[u8]) -> usize {
    let a = image::load_from_memory(a_png).unwrap().to_rgba8();
    let b = image::load_from_memory(b_png).unwrap().to_rgba8();
    a.as_raw()
        .chunks_exact(4)
        .zip(b.as_raw().chunks_exact(4))
        .filter(|(pa, pb)| {
            pa[0].abs_diff(pb[0])
                .max(pa[1].abs_diff(pb[1]))
                .max(pa[2].abs_diff(pb[2]))
                > 4
        })
        .count()
}

#[test]
fn v_w33_navmesh_astar_and_ik_accuracy() {
    let grid = NavMeshGrid::build(&NavMeshSpec {
        width: 20.0,
        depth: 20.0,
        cell_size: 0.5,
        agent_radius: 0.35,
        preset: NavMeshPreset::Maze,
        custom_obstacles: Vec::new(),
        seed: 188,
    })
    .expect("navmesh build");
    assert!(grid.walkable_cells > 0 && grid.blocked_cells > 0);

    let mut agent = NavAgentState::new(
        "maze".into(),
        &NavAgentSpec {
            start: [-6.0, 0.0, -6.0],
            goal: [6.0, 0.0, 6.0],
            speed: 5.0,
            radius: 0.35,
            color: [0.2, 0.9, 0.5],
        },
        &grid,
    )
    .expect("agent init");
    let st0 = agent.stats(&grid);
    assert!(st0.path_length > Vec3::new(-6.0, 0.0, -6.0).distance(Vec3::new(6.0, 0.0, 6.0)));
    assert!(!st0.reached);

    for _ in 0..80 {
        agent.step(0.1);
    }
    let st1 = agent.stats(&grid);
    assert!(st1.reached, "agent should reach goal along A* path: {st1:?}");

    // Two-Bone analytical IK
    let tb = solve_two_bone(
        Vec3::ZERO,
        Vec3::new(1.4, 1.2, 0.6),
        Vec3::new(0.0, 2.0, -1.0),
        1.6,
        1.4,
    );
    assert!(tb.effector_error < 0.01, "two-bone error too high: {}", tb.effector_error);

    // CCD 4-joint IK
    let ccd = solve_ccd(
        Vec3::ZERO,
        Vec3::new(1.8, 1.4, -0.8),
        &[1.1, 0.9, 0.8, 0.6],
        24,
        0.004,
    );
    assert!(ccd.effector_error < 0.02, "CCD error too high: {}", ccd.effector_error);
}

#[test]
fn v_w33_keyframe_morph_transmission_and_ssao_dof_gpu() {
    let gpu = GpuDevice::new().expect("gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let width = 320u32;
    let height = 240u32;
    let eye = Vec3::new(0.0, 3.0, 8.5);
    let vp = perspective_vp(eye, Vec3::new(0.0, 1.0, 0.0), width as f32 / height as f32);

    let mut store = MeshStore::default();
    let backdrop_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.0,
        height: 1.0,
        depth: 1.0,
    }))
    .unwrap();
    let (back_name, _) = store.get_or_upload_scene(runtime.gpu(), &backdrop_model, 0).unwrap();
    let back_key = (backdrop_model.source_sha256.clone(), back_name);

    let sphere_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
        radius: 1.0,
        width_segments: 24,
        height_segments: 16,
    }))
    .unwrap();
    let (sph_name, _) = store.get_or_upload_scene(runtime.gpu(), &sphere_model, 0).unwrap();
    let sph_key = (sphere_model.source_sha256.clone(), sph_name);

    let mut rig = KeyframeRigState::new(KeyframeRigSpec {
        preset: KeyframePreset::Diorama,
        position: [-2.2, 0.0, -2.5],
        scale: 0.7,
        duration: 4.0,
        speed: 1.0,
        morph_weight: 0.2,
        playing: true,
    })
    .unwrap();
    for (k, m) in rig.model_uploads() {
        store.get_or_upload_scene(runtime.gpu(), m, 0).unwrap();
        let _ = k;
    }

    let make_frame = |elapsed: f32, rig_state: &mut KeyframeRigState, trans: f32, ssao: bool, dof: bool| {
        rig_state.rebuild_morph(elapsed);
        let mut batches = vec![InstancedLitBatch::admit(
            back_key.clone(),
            vec![
                InstancedLitItem {
                    model: Mat4::from_scale_rotation_translation(
                        Vec3::new(8.0, 4.0, 0.4),
                        glam::Quat::IDENTITY,
                        Vec3::new(0.0, 1.5, -2.2),
                    ),
                    color: [0.95, 0.28, 0.14, 1.0],
                    metallic: 0.1,
                    roughness: 0.5,
                    normal_scale: 1.0,
                    emissive: [0.15, 0.04, 0.02],
                    ..Default::default()
                },
                InstancedLitItem {
                    model: Mat4::from_scale_rotation_translation(
                        Vec3::new(9.0, 0.3, 9.0),
                        glam::Quat::IDENTITY,
                        Vec3::new(0.0, -0.2, -1.0),
                    ),
                    color: [0.22, 0.32, 0.48, 1.0],
                    metallic: 0.1,
                    roughness: 0.65,
                    normal_scale: 1.0,
                    emissive: [0.0; 3],
                    ..Default::default()
                },
            ],
        )
        .unwrap()];
        batches.extend(rig_state.render_batches(elapsed).unwrap());

        let mut frame = LightingEnvFrame::admit(
            eye,
            Some(vp),
            Some(HemisphereLightDef::admit([0.7, 0.8, 0.95], [0.22, 0.24, 0.3], 1.0).unwrap()),
            vec![DirLightDef::admit([0.4, 0.85, 0.4], [1.0, 0.96, 0.9], 1.6).unwrap()],
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            batches,
        )
        .unwrap()
        .with_postfx(Some(
            PostFxDef::admit("aces", 1.1, false, 1.0, 0.2, 0.5)
                .unwrap()
                .with_ssao_dof(ssao, 0.9, 2.2, dof, 8.5, 2.5, 4.0)
                .unwrap(),
        ));
        frame.set_transmission(vec![TransmissionSpec {
            id: "crystal".into(),
            mesh: sph_key.clone(),
            model: Mat4::from_scale_rotation_translation(
                Vec3::splat(1.35),
                glam::Quat::IDENTITY,
                Vec3::new(0.4, 1.3, 0.8),
            ),
            ior: 1.54,
            transmission: trans,
            thickness: 1.4,
            roughness: 0.06,
            dispersion: 0.6,
            attenuation_color: [0.85, 0.96, 1.0],
            color: [0.95, 0.98, 1.0],
            double_sided: false,
        }]);
        frame
    };

    let mut mesh = MeshPipeline::new_scene(runtime.gpu(), OffscreenTarget::FORMAT).unwrap();
    let f0 = make_frame(0.0, &mut rig, 0.94, false, false);
    mesh.set_lighting_env_frame(runtime.gpu(), Some(f0)).unwrap();

    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: CLEAR_DARK,
        view_proj: vp,
    };
    let surface = runtime
        .add_surface([width as f32, height as f32], SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    runtime.add_view(surface, true).unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let img_trans = runtime.capture(surface, "w33-trans").unwrap().1;

    // 1. Toggle transmission -> opaque
    let f_opaque = make_frame(0.0, &mut rig, 0.0, false, false);
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_opaque)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let img_opaque = runtime.capture(surface, "w33-opaque").unwrap().1;
    assert!(diff_count(&img_trans, &img_opaque) > 400, "transmission should refract backdrop significantly");

    // 2. Keyframe + morph animation step
    let f_anim = make_frame(1.1, &mut rig, 0.94, false, false);
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            for (_, m) in rig.model_uploads() {
                scene.store.get_or_upload_scene(gpu, m, 0).unwrap();
            }
            scene.mesh.set_lighting_env_frame(gpu, Some(f_anim)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let img_anim = runtime.capture(surface, "w33-anim").unwrap().1;
    assert!(diff_count(&img_trans, &img_anim) > 300, "keyframe + morph should animate frame");

    // 3. SSAO & DOF PostFX contrast
    let f_fx = make_frame(0.0, &mut rig, 0.94, true, true);
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(f_fx)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let img_fx = runtime.capture(surface, "w33-fx").unwrap().1;
    assert!(diff_count(&img_trans, &img_fx) > 300, "SSAO+DOF should modify composite image");
}
