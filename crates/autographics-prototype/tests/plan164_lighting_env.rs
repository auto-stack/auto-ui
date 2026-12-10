use agp::core::composition::{SurfaceId, ViewId};
use agp::host::surface_runtime::{Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::instancing::{MAX_INSTANCED_BATCH, MAX_SURFACE_INSTANCES};
use agp::render3d::lighting_env::{
    DirLightDef, EnvLightDef, FogDef, HemisphereLightDef, InstancedLitBatch, InstancedLitItem,
    LightingEnvError, LightingEnvFrame, PointLightDef, SkyDef, SpotLightDef, MAX_DIR_LIGHTS,
    MAX_POINT_LIGHTS, MAX_SPOT_LIGHTS,
};
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

const CLEAR_BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn linear_to_srgb_u8(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let srgb = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

fn perspective_vp(eye: Vec3, target: Vec3, fov_y_deg: f32, aspect: f32) -> Mat4 {
    Camera3d {
        eye,
        target,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg,
            aspect,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

fn ortho_vp(eye: Vec3, target: Vec3, size: f32, aspect: f32) -> Mat4 {
    Camera3d {
        eye,
        target,
        up: Vec3::Y,
        projection: Projection::Orthographic {
            size,
            aspect,
            near: 0.1,
            far: 100.0,
        },
    }
    .view_proj()
}

fn mount_lighting_env_surface(
    runtime: &mut SurfaceRuntime,
    store: MeshStore,
    frame: LightingEnvFrame,
    size: [f32; 2],
    view_proj: Mat4,
) -> (SurfaceId, ViewId) {
    let gpu = runtime.gpu();
    let mut mesh = MeshPipeline::new_scene(gpu, OffscreenTarget::FORMAT).unwrap();
    mesh.set_lighting_env_frame(gpu, Some(frame)).unwrap();
    let content = Scene3dContent {
        screen_overlay: None,
        text_overlay: None,
        hud_overlay: None,
        mesh,
        store,
        instances: Vec::new(),
        sky: CLEAR_BLACK,
        view_proj,
    };
    let surface = runtime
        .add_surface(size, SurfaceContent::Scene3d(Box::new(content)))
        .unwrap();
    let view = runtime.add_view(surface, true).unwrap();
    (surface, view)
}

fn cpu_direct_brdf(
    base: Vec3,
    metallic: f32,
    roughness: f32,
    n: Vec3,
    v: Vec3,
    l: Vec3,
    radiance: Vec3,
) -> Vec3 {
    let pi = std::f32::consts::PI;
    let nl = n.dot(l).clamp(0.0, 1.0);
    if nl <= 0.0 {
        return Vec3::ZERO;
    }
    let nv = n.dot(v).clamp(0.0, 1.0);
    let r = roughness.clamp(0.04, 1.0);
    let a = r * r;
    let a2 = a * a;
    let f0 = Vec3::splat(0.04).lerp(base, metallic);

    let h = (v + l).normalize();
    let nh = n.dot(h).clamp(0.0, 1.0);
    let vh = v.dot(h).clamp(0.0, 1.0);
    let nh2 = nh * nh;
    let slope = (1.0 - nh2) + nh2 * a2;
    let dist_d = a2 / (pi * slope * slope).max(0.000001);
    let fresnel = f0 + (Vec3::ONE - f0) * (1.0 - vh).powf(5.0);
    let diffuse = (Vec3::ONE - fresnel) * (1.0 - metallic) * base / pi;
    let geom = |cos: f32| 2.0 * cos / (cos + (a2 + (1.0 - a2) * cos * cos).sqrt()).max(0.00001);
    let g = geom(nv) * geom(nl);
    let spec = dist_d * g * fresnel / (4.0 * nv * nl).max(0.000001);
    (diffuse + spec) * radiance * nl
}

fn cpu_dist_atten(d: f32, distance_limit: f32, decay: f32) -> f32 {
    let mut cutoff = 1.0f32;
    if distance_limit > 0.0 {
        let ratio = d / distance_limit;
        let r2 = ratio * ratio;
        let r4 = r2 * r2;
        let w = (1.0 - r4).clamp(0.0, 1.0);
        cutoff = w * w;
    }
    cutoff / d.max(0.0001).powf(decay).max(0.0001)
}

fn assert_pixel_close(actual: [u8; 4], expected_lin: Vec3, tol: i32, ctx: &str) {
    let er = linear_to_srgb_u8(expected_lin.x) as i32;
    let eg = linear_to_srgb_u8(expected_lin.y) as i32;
    let eb = linear_to_srgb_u8(expected_lin.z) as i32;
    let ar = actual[0] as i32;
    let ag = actual[1] as i32;
    let ab = actual[2] as i32;
    assert!(
        (ar - er).abs() <= tol && (ag - eg).abs() <= tol && (ab - eb).abs() <= tol,
        "{ctx}: expected sRGB [{er}, {eg}, {eb}] (lin {expected_lin:?}), got {actual:?} (tol {tol})"
    );
}

#[test]
fn v_hemi_dir_analytical_readback_and_zero_light_negative_control() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 2.0,
        height: 2.0,
        depth: 1.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &box_model, 0).unwrap().0;
    let key = (box_model.source_sha256.clone(), mesh_name);

    let eye = Vec3::new(0.0, 0.0, 4.0);
    let vp = ortho_vp(eye, Vec3::ZERO, 2.5, 1.0);

    // 1. Hemisphere + 2 Directional Lights vs CPU math
    let hemi = HemisphereLightDef::admit([0.2, 0.4, 0.8], [0.1, 0.05, 0.02], 0.8).unwrap();
    let dir0 = DirLightDef::admit([0.0, 0.0, 1.0], [0.9, 0.45, 0.2], 1.1).unwrap();
    let dir1 = DirLightDef::admit([0.6, 0.8, 0.5], [0.2, 0.5, 0.9], 0.7).unwrap();
    let item = InstancedLitItem::admit(
        Mat4::IDENTITY,
        [0.8, 0.75, 0.7, 1.0],
        0.1,
        0.55,
        [0.02, 0.01, 0.0],
    )
    .unwrap();
    let frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        vec![dir0, dir1],
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key.clone(), vec![item]).unwrap()],
    )
    .unwrap();

    let (surface, _) = mount_lighting_env_surface(&mut runtime, store, frame, [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let px = runtime.probe_pixels(surface, &[[64.0, 64.0]]).unwrap()[0];

    // Front face of Box(2,2,1) at z = 0.5, n = (0,0,1), v = (0,0,1)
    let n = Vec3::Z;
    let v = Vec3::Z;
    let base = Vec3::new(0.8, 0.75, 0.7);
    let hemi_irr = Vec3::from_array(hemi.ground_color)
        .lerp(Vec3::from_array(hemi.sky_color), 0.5)
        * hemi.energy;
    let mut expected = Vec3::new(0.02, 0.01, 0.0) + (1.0 - 0.1) * base * hemi_irr;
    for d in [dir0, dir1] {
        expected += cpu_direct_brdf(
            base,
            0.1,
            0.55,
            n,
            v,
            d.dir_to_light,
            Vec3::from_array(d.color) * d.energy,
        );
    }
    assert_pixel_close(px, expected, 3, "V-HEMI-DIR");

    // 2. Negative control: active zero-energy hemisphere -> emissive only (no fallback soft ambient)
    let zero_hemi = HemisphereLightDef::admit([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 0.0).unwrap();
    let dark_item =
        InstancedLitItem::admit(Mat4::IDENTITY, [0.9, 0.9, 0.9, 1.0], 0.0, 0.6, [0.0, 0.0, 0.0])
            .unwrap();
    let dark_frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(zero_hemi),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![dark_item]).unwrap()],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(dark_frame)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let dark_px = runtime.probe_pixels(surface, &[[64.0, 64.0]]).unwrap()[0];
    assert_eq!(dark_px, [0, 0, 0, 255], "0-energy light must leave surface pure black");
}

#[test]
fn v_point_spot_cutoff_attenuation_and_penumbra_parity() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 4.0,
        height: 4.0,
        depth: 1.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let mesh_name = store.get_or_upload_scene(runtime.gpu(), &box_model, 0).unwrap().0;
    let key = (box_model.source_sha256.clone(), mesh_name);

    let eye = Vec3::new(0.0, 0.0, 5.0);
    let vp = ortho_vp(eye, Vec3::ZERO, 3.0, 1.0);
    let base_item =
        InstancedLitItem::admit(Mat4::IDENTITY, [0.9, 0.9, 0.9, 1.0], 0.0, 0.7, [0.0, 0.0, 0.0])
            .unwrap();

    // 1. PointLight inside range vs outside cutoff distance
    let pt_in = PointLightDef::admit([0.0, 0.0, 2.0], [1.0, 0.3, 0.1], 4.5, 4.0, 2.0).unwrap();
    let pt_far = PointLightDef::admit([0.0, 0.0, 10.0], [0.0, 1.0, 0.0], 10.0, 5.0, 2.0).unwrap();
    let frame_pt = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        vec![pt_in, pt_far],
        Vec::new(),
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key.clone(), vec![base_item]).unwrap()],
    )
    .unwrap();

    let (surface, _) =
        mount_lighting_env_surface(&mut runtime, store, frame_pt, [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let px_pt = runtime.probe_pixels(surface, &[[64.0, 64.0]]).unwrap()[0];

    let wp = Vec3::new(0.0, 0.0, 0.5);
    let d_in = (Vec3::from_array(pt_in.position) - wp).length();
    let atten_in = cpu_dist_atten(d_in, pt_in.distance, pt_in.decay);
    let expected_pt = cpu_direct_brdf(
        Vec3::splat(0.9),
        0.0,
        0.7,
        Vec3::Z,
        Vec3::Z,
        Vec3::Z,
        Vec3::from_array(pt_in.color) * (pt_in.energy * atten_in),
    );
    assert_pixel_close(px_pt, expected_pt, 3, "V-POINT-CUTOFF");

    // 2. SpotLight aiming straight onto box center vs hard-edge penumbra == 0.0 + off-cone SpotLight
    let spot_hit = SpotLightDef::admit(
        [0.0, 0.0, 2.5],
        [0.0, 0.0, 0.5],
        [0.2, 0.75, 1.0],
        5.0,
        6.0,
        2.0,
        0.5,
        0.0, // zero penumbra hard-edge (must NOT hit smoothstep UB)
    )
    .unwrap();
    let spot_miss = SpotLightDef::admit(
        [0.0, 0.0, 2.5],
        [4.0, 0.0, 0.5],
        [1.0, 0.0, 0.0],
        8.0,
        10.0,
        1.0,
        0.2,
        0.5,
    )
    .unwrap();
    let frame_sp = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        vec![spot_hit, spot_miss],
        None,
        None,
        None,
        vec![InstancedLitBatch::admit(key, vec![base_item]).unwrap()],
    )
    .unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, gpu| {
            scene.mesh.set_lighting_env_frame(gpu, Some(frame_sp)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_sp = runtime.probe_pixels(surface, &[[64.0, 64.0]]).unwrap()[0];

    let d_sp = 2.0f32;
    let atten_sp = cpu_dist_atten(d_sp, spot_hit.distance, spot_hit.decay);
    let expected_sp = cpu_direct_brdf(
        Vec3::splat(0.9),
        0.0,
        0.7,
        Vec3::Z,
        Vec3::Z,
        Vec3::Z,
        Vec3::from_array(spot_hit.color) * (spot_hit.energy * atten_sp),
    );
    assert_pixel_close(px_sp, expected_sp, 3, "V-SPOT-SHARP-EDGE");
}

#[test]
fn v_sky_ibl_preetham_gradient_and_procedural_env_metallic_contrast() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let sphere_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
        radius: 0.7,
        width_segments: 32,
        height_segments: 24,
    }))
    .unwrap();
    let store = MeshStore::default();

    let eye = Vec3::new(0.0, 0.2, 4.5);
    let vp = perspective_vp(eye, Vec3::new(0.0, 0.2, 0.0), 45.0, 1.0);

    // 1. Preetham sky: upper sky vs lower ground + sunset shift
    let sky_noon = SkyDef::admit([0.2, 0.85, -0.5], 4.0, 2.0, 0.005, 0.8, 0.6).unwrap();
    let frame_sky = LightingEnvFrame::admit(
        eye,
        Some(vp),
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Some(sky_noon),
        None,
        None,
        Vec::new(),
    )
    .unwrap();
    let (sky_surface, _) =
        mount_lighting_env_surface(&mut runtime, store, frame_sky, [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let noon_px = runtime
        .probe_pixels(sky_surface, &[[64.0, 16.0], [64.0, 118.0]])
        .unwrap();
    assert_ne!(noon_px[0], [0, 0, 0, 255], "Preetham sky top must shade non-black");
    assert!(
        noon_px[0][2] > noon_px[0][0],
        "noon zenith sky should be bluer than red: {:?}",
        noon_px[0]
    );
    assert_ne!(noon_px[0], noon_px[1], "sky zenith and ground must differ");

    let sky_sunset = SkyDef::admit([0.0, 0.05, -1.0], 6.0, 2.0, 0.008, 0.85, 0.65).unwrap();
    runtime
        .with_scene3d_mut(sky_surface, |scene, gpu| {
            let f = LightingEnvFrame::admit(
                eye,
                Some(vp),
                None,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Some(sky_sunset),
                None,
                None,
                Vec::new(),
            )
            .unwrap();
            scene.mesh.set_lighting_env_frame(gpu, Some(f)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let sunset_px = runtime.probe_pixels(sky_surface, &[[64.0, 64.0]]).unwrap()[0];
    assert!(
        sunset_px[0] > sunset_px[2],
        "low sun should produce warmer horizon tint: {sunset_px:?}"
    );

    // 2. Procedural IBL: metallic smooth vs rough spheres under room/sky/studio
    let mut store_ibl = MeshStore::default();
    let ibl_name = store_ibl
        .get_or_upload_scene(runtime.gpu(), &sphere_model, 0)
        .unwrap()
        .0;
    let ibl_key = (sphere_model.source_sha256.clone(), ibl_name);
    let ibl_eye = Vec3::new(0.0, 0.0, 4.0);
    let ibl_vp = ortho_vp(ibl_eye, Vec3::ZERO, 2.5, 2.0);
    let smooth_metal = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(-1.0, 0.0, 0.0)),
        [0.95, 0.95, 0.95, 1.0],
        1.0,
        0.05,
        [0.0, 0.0, 0.0],
    )
    .unwrap();
    let rough_metal = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0)),
        [0.95, 0.95, 0.95, 1.0],
        1.0,
        0.92,
        [0.0, 0.0, 0.0],
    )
    .unwrap();
    let batch = InstancedLitBatch::admit(ibl_key, vec![smooth_metal, rough_metal]).unwrap();

    let mut samples_by_kind = Vec::new();
    for kind in ["room", "sky", "studio"] {
        let env = EnvLightDef::admit(
            kind,
            1.2,
            [0.2, 0.45, 0.95],
            [0.75, 0.65, 0.55],
            [0.12, 0.10, 0.08],
        )
        .unwrap();
        let frame_ibl = LightingEnvFrame::admit(
            ibl_eye,
            Some(ibl_vp),
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
            Some(env),
            None,
            vec![batch.clone()],
        )
        .unwrap();
        let (surf, _) = mount_lighting_env_surface(
            &mut runtime,
            MeshStore::default(),
            frame_ibl.clone(),
            [256.0, 128.0],
            ibl_vp,
        );
        // Upload mesh into mounted surface store
        runtime
            .with_scene3d_mut(surf, |scene, gpu| {
                scene.store.get_or_upload_scene(gpu, &sphere_model, 0).unwrap();
            })
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
        let pxs = runtime
            .probe_pixels(surf, &[[77.0, 64.0], [179.0, 64.0]])
            .unwrap();
        assert!(
            pxs[0][0] > pxs[1][0],
            "{kind} smooth metal {:?} must reflect brighter than rough {:?}",
            pxs[0],
            pxs[1]
        );
        samples_by_kind.push(pxs[0]);
    }
    assert_ne!(samples_by_kind[0], samples_by_kind[1], "room vs sky IBL must differ");
    assert_ne!(samples_by_kind[1], samples_by_kind[2], "sky vs studio IBL must differ");
}

#[test]
fn v_fog_height_linear_exp2_and_height_attenuation() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.0,
        height: 1.0,
        depth: 1.0,
    }))
    .unwrap();
    let mut store = MeshStore::default();
    let name = store.get_or_upload_scene(runtime.gpu(), &box_model, 0).unwrap().0;
    let key = (box_model.source_sha256, name);

    let eye = Vec3::new(0.0, 0.0, 8.0);
    let vp = ortho_vp(eye, Vec3::ZERO, 3.0, 2.0);
    let hemi = HemisphereLightDef::admit([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 1.0).unwrap();

    // Left box low (y = -0.8) & close; Right box high (y = +0.8) & further back (z = -6)
    let low_item = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(-1.0, -0.8, 0.0)),
        [0.9, 0.1, 0.1, 1.0],
        0.0,
        0.8,
        [0.0, 0.0, 0.0],
    )
    .unwrap();
    let high_far_item = InstancedLitItem::admit(
        Mat4::from_translation(Vec3::new(1.0, 0.8, -6.0)),
        [0.9, 0.1, 0.1, 1.0],
        0.0,
        0.8,
        [0.0, 0.0, 0.0],
    )
    .unwrap();
    let batch = InstancedLitBatch::admit(key, vec![low_item, high_far_item]).unwrap();

    let fog_color = [0.2, 0.5, 0.9];
    // 1. Linear fog: near=8.5, far=13.0 -> low (dist=7.5) unfogged, high_far (dist=13.5) fully fogged
    let linear_fog = FogDef::admit("linear", fog_color, 8.5, 13.0, 0.0, 0.0, 1.0).unwrap();
    let frame_lin = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(hemi),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
        None,
        Some(linear_fog),
        vec![batch.clone()],
    )
    .unwrap();
    let (surf, _) =
        mount_lighting_env_surface(&mut runtime, store, frame_lin, [256.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    // Low box x=-1 (ndc -1/3 => px 85.3), y=-0.8 (ndc -0.8/1.5 => py 98.1)
    // High far box x=1 (ndc +1/3 => px 170.6), y=0.8 (ndc +0.8/1.5 => py 29.9)
    let px_lin = runtime
        .probe_pixels(surf, &[[85.3, 98.1], [170.6, 29.9]])
        .unwrap();
    assert!(px_lin[0][0] > px_lin[0][2], "near box remains red: {:?}", px_lin[0]);
    assert!(px_lin[1][2] > px_lin[1][0], "far box turns blue fog: {:?}", px_lin[1]);

    // 2. Exp2 fog
    let exp2_fog = FogDef::admit("exp2", fog_color, 0.0, 1.0, 0.16, 0.0, 1.0).unwrap();
    runtime
        .with_scene3d_mut(surf, |scene, gpu| {
            let f = LightingEnvFrame::admit(
                eye,
                Some(vp),
                Some(hemi),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                None,
                None,
                Some(exp2_fog),
                vec![batch.clone()],
            )
            .unwrap();
            scene.mesh.set_lighting_env_frame(gpu, Some(f)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_exp = runtime
        .probe_pixels(surf, &[[85.3, 98.1], [170.6, 29.9]])
        .unwrap();
    assert!(
        px_exp[1][2] > px_exp[0][2],
        "far box must receive heavier exp2 fog than near box: {px_exp:?}"
    );

    // 3. Height fog: height_min=-0.5, height_max=0.2, high density -> low box strongly fogged blue, high box clear red
    let height_fog = FogDef::admit("height", fog_color, 0.0, 1.0, 0.35, -0.5, 0.2).unwrap();
    runtime
        .with_scene3d_mut(surf, |scene, gpu| {
            let f = LightingEnvFrame::admit(
                eye,
                Some(vp),
                Some(hemi),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                None,
                None,
                Some(height_fog),
                vec![batch],
            )
            .unwrap();
            scene.mesh.set_lighting_env_frame(gpu, Some(f)).unwrap();
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let px_h = runtime
        .probe_pixels(surf, &[[85.3, 98.1], [170.6, 29.9]])
        .unwrap();
    assert!(
        px_h[0][2] > px_h[0][0],
        "low box inside height band must be fogged blue: {:?}",
        px_h[0]
    );
    assert!(
        px_h[1][0] > px_h[1][2],
        "high box above height_max must remain clear red: {:?}",
        px_h[1]
    );
}

#[test]
fn v_admit_life_validation_device_epoch_and_clear_lifecycle() {
    // 1. Admission validation & budget bounds (pure CPU)
    assert!(matches!(
        HemisphereLightDef::admit([f32::NAN, 0.0, 0.0], [0.0; 3], 1.0),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        DirLightDef::admit([0.0, 0.0, 0.0], [1.0; 3], 1.0),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        PointLightDef::admit([0.0; 3], [1.0; 3], 1.0, -1.0, 2.0),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        SpotLightDef::admit([0.0; 3], [0.0; 3], [1.0; 3], 1.0, 5.0, 2.0, 0.5, 0.5),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        SpotLightDef::admit([0.0, 1.0, 0.0], [0.0; 3], [1.0; 3], 1.0, 5.0, 2.0, 2.0, 0.5),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        EnvLightDef::admit("cave", 1.0, [0.0; 3], [0.0; 3], [0.0; 3]),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        FogDef::admit("linear", [0.0; 3], 10.0, 5.0, 0.1, 0.0, 1.0),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        FogDef::admit("height", [0.0; 3], 0.0, 1.0, 0.1, 5.0, 2.0),
        Err(LightingEnvError::Invalid(_))
    ));
    assert!(matches!(
        InstancedLitItem::admit(Mat4::IDENTITY, [1.0; 4], 1.5, 0.5, [0.0; 3]),
        Err(LightingEnvError::Invalid(_))
    ));
    let many_dirs = vec![DirLightDef::admit([0.0, 1.0, 0.0], [1.0; 3], 1.0).unwrap(); MAX_DIR_LIGHTS + 1];
    assert!(matches!(
        LightingEnvFrame::admit(Vec3::Z, None, None, many_dirs, vec![], vec![], None, None, None, vec![]),
        Err(LightingEnvError::Budget(_))
    ));
    let many_pts = vec![PointLightDef::admit([0.0; 3], [1.0; 3], 1.0, 5.0, 2.0).unwrap(); MAX_POINT_LIGHTS + 1];
    assert!(matches!(
        LightingEnvFrame::admit(Vec3::Z, None, None, vec![], many_pts, vec![], None, None, None, vec![]),
        Err(LightingEnvError::Budget(_))
    ));
    let many_spots = vec![
        SpotLightDef::admit([0.0, 2.0, 0.0], [0.0; 3], [1.0; 3], 1.0, 5.0, 2.0, 0.5, 0.2).unwrap();
        MAX_SPOT_LIGHTS + 1
    ];
    assert!(matches!(
        LightingEnvFrame::admit(Vec3::Z, None, None, vec![], vec![], many_spots, None, None, None, vec![]),
        Err(LightingEnvError::Budget(_))
    ));
    let item = InstancedLitItem::admit(Mat4::IDENTITY, [1.0; 4], 0.0, 0.5, [0.0; 3]).unwrap();
    assert!(matches!(
        InstancedLitBatch::admit(("a".into(), "b".into()), vec![item; MAX_INSTANCED_BATCH + 1]),
        Err(LightingEnvError::Budget(_))
    ));
    let batches_over = (0..5)
        .map(|i| InstancedLitBatch::admit((format!("m{i}"), "n".into()), vec![item; 14_000]).unwrap())
        .collect();
    assert!(14_000 * 5 > MAX_SURFACE_INSTANCES);
    assert!(matches!(
        LightingEnvFrame::admit(Vec3::Z, None, None, vec![], vec![], vec![], None, None, None, batches_over),
        Err(LightingEnvError::Budget(_))
    ));

    // 2. Device epoch guard, clear_lighting_env buffer release, and 20-round lifecycle
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let mut runtime = SurfaceRuntime::new(gpu).unwrap();
    let box_model = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let mut store = MeshStore::default();
    let name = store.get_or_upload_scene(runtime.gpu(), &box_model, 0).unwrap().0;
    let key = (box_model.source_sha256, name);

    let eye = Vec3::new(0.0, 1.5, 3.5);
    let vp = perspective_vp(eye, Vec3::ZERO, 45.0, 1.0);
    let frame = LightingEnvFrame::admit(
        eye,
        Some(vp),
        Some(HemisphereLightDef::admit([0.7, 0.85, 1.0], [0.2, 0.15, 0.1], 1.0).unwrap()),
        vec![DirLightDef::admit([0.4, 0.8, 0.4], [1.0, 0.95, 0.9], 1.2).unwrap()],
        Vec::new(),
        Vec::new(),
        Some(SkyDef::admit([0.3, 0.7, -0.5], 4.0, 2.0, 0.005, 0.8, 0.6).unwrap()),
        None,
        None,
        vec![InstancedLitBatch::admit(
            key,
            vec![InstancedLitItem::admit(Mat4::IDENTITY, [0.9, 0.3, 0.3, 1.0], 0.2, 0.4, [0.0; 3]).unwrap()],
        )
        .unwrap()],
    )
    .unwrap();

    let (surface, _view) =
        mount_lighting_env_surface(&mut runtime, store, frame.clone(), [128.0, 128.0], vp);
    runtime.frame(None, &Default::default()).unwrap();
    let (baseline_digest, _, _, _) = runtime.capture(surface, "w12_base").unwrap();

    let foreign_gpu = GpuDevice::new().unwrap();
    runtime
        .with_scene3d_mut(surface, |scene, _gpu| {
            let err = scene.mesh.set_lighting_env_frame(&foreign_gpu, Some(frame.clone()));
            assert!(err.is_err(), "foreign device epoch must be rejected");
            assert!(scene.mesh.lighting_env_buffer_bytes() > 0);
            scene.mesh.clear_lighting_env();
            assert_eq!(scene.mesh.lighting_env_buffer_bytes(), 0);
            assert!(scene.mesh.last_render_stats().is_none());
        })
        .unwrap();
    runtime.frame(None, &Default::default()).unwrap();
    let (cleared_digest, _, _, _) = runtime.capture(surface, "w12_cleared").unwrap();
    assert_ne!(cleared_digest, baseline_digest);

    for round in 0..20 {
        let size = if round % 2 == 0 {
            [128.0, 128.0]
        } else {
            [160.0, 96.0]
        };
        runtime.resize_surface(surface, size).unwrap();
        let active = if round % 3 == 0 { None } else { Some(frame.clone()) };
        runtime
            .with_scene3d_mut(surface, |scene, gpu| {
                scene.mesh.set_lighting_env_frame(gpu, active).unwrap();
            })
            .unwrap();
        runtime.frame(None, &Default::default()).unwrap();
    }
}
