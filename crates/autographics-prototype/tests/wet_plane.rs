use agp::render3d::lighting_env::{
    InstancedLitBatch, InstancedLitItem, LightingEnvError, LightingEnvFrame,
};
use agp::render3d::{
    generate_primitive, Camera3d, MeshPipeline, MeshStore, PrimitiveKind, PrimitiveSpec, Projection,
};
use agp::renderer::{capture::capture_png, device::GpuDevice, target::OffscreenTarget};
use glam::{vec3, Mat4, Vec3};

const WATER: f32 = 0.5;
const EYE: Vec3 = vec3(0., 2.5, 6.);
const BLACK: [f32; 4] = [0., 0., 0., 1.];

fn scene(batches: Vec<InstancedLitBatch>) -> LightingEnvFrame {
    LightingEnvFrame::admit(
        EYE,
        None,
        None,
        vec![],
        vec![],
        vec![],
        None,
        None,
        None,
        batches,
    )
    .unwrap()
}

#[test]
fn wet_plane_validates_parameters_and_zero_clears_the_setting() {
    let dry = scene(vec![]);
    assert!(dry.clone().with_shadow_size(1536).is_err());
    assert!(dry.clone().with_shadow_size(8192).is_err());
    assert!(dry.clone().with_light_shafts(f32::NAN).is_err());
    assert!(dry.clone().set_clouds(1.1, 0.).is_err());
    assert!(dry.clone().set_clouds(0.5, f32::NAN).is_err());
    for (height, strength, seconds) in [
        (f32::NAN, 0.5, 0.),
        (0., -0.01, 0.),
        (0., 1.01, 0.),
        (0., f32::NAN, 0.),
        (0., 0.5, f32::INFINITY),
    ] {
        assert!(matches!(
            dry.clone().with_wet_plane(height, strength, seconds),
            Err(LightingEnvError::Invalid(_))
        ));
    }
    let wet = dry.clone().with_wet_plane(WATER, 1., 2.).unwrap();
    assert_eq!(wet.with_wet_plane(WATER, 0., 2.).unwrap(), dry);
}

#[test]
fn reflected_markers_survive_resize_and_exclude_the_view_model() {
    let gpu = GpuDevice::new().unwrap();
    let mut target = OffscreenTarget::new(&gpu, 144, 108).unwrap();
    let mut renderer = MeshPipeline::new_scene(&gpu, target.format).unwrap();
    let mut store = MeshStore::default();
    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
        width: 1.,
        height: 1.,
        depth: 1.,
    }))
    .unwrap();
    let name = store.get_or_upload_scene(&gpu, &cube, 0).unwrap().0;
    let key = (cube.source_sha256, name);
    let batch = |pos, scale, light| {
        let model = Mat4::from_translation(pos) * Mat4::from_scale(scale);
        let item = InstancedLitItem::admit(model, BLACK, 0., 0.09, light).unwrap();
        InstancedLitBatch::admit(key.clone(), vec![item]).unwrap()
    };
    // Two identical emissive cubes over a black slab. The right cube can be
    // switched into the first-person pass without changing its screen position.
    let floor = batch(vec3(0., WATER - 0.1, 0.), vec3(12., 0.2, 12.), [0.; 3]);
    let red = batch(vec3(-1.2, WATER + 1.3, 0.), Vec3::ONE, [1., 0., 0.]);
    let green = batch(vec3(1.2, WATER + 1.3, 0.), Vec3::ONE, [0., 1., 0.]);
    let mut check =
        |target: &OffscreenTarget, receiver: bool, strength: f32, first_person: bool| {
            let (w, h) = (target.width, target.height);
            let vp = Camera3d {
                eye: EYE,
                target: Vec3::Y * WATER,
                up: Vec3::Y,
                projection: Projection::Perspective {
                    fov_y_deg: 55.,
                    aspect: w as f32 / h as f32,
                    near: 0.1,
                    far: 50.,
                },
            }
            .view_proj();
            let floor = if receiver {
                floor.clone().with_wet_surface()
            } else {
                floor.clone()
            };
            let frame = scene(vec![
                floor,
                red.clone(),
                green.clone().with_view_space(first_person),
            ])
            .with_wet_plane(WATER, strength, 1.25)
            .unwrap();
            renderer
                .render_lighting_env(&gpu, target.view(), w, h, BLACK, &vp, &store, &frame)
                .unwrap();
            let (_, pixels) = capture_png(&gpu, target).unwrap();
            // Probe the projected centre and its virtual image below the plane.
            for (x, channel) in [(-1.2, 0), (1.2, 1)] {
                let sample = |dy| {
                    let ndc = vp.project_point3(vec3(x, WATER + dy, 0.));
                    let u = ((1. + ndc.x) * 0.5 * w as f32) as u32;
                    let v = ((1. - ndc.y) * 0.5 * h as f32) as u32;
                    pixels.get_pixel(u, v).0
                };
                let direct = sample(1.3);
                assert!(direct[channel] > 200, "marker at x={x} missing: {direct:?}");
                let mirror = sample(-1.3);
                let visible = receiver && strength > 0. && !(first_person && channel == 1);
                let expected = if visible {
                    mirror[channel] > 65
                } else {
                    mirror[channel] < 8
                };
                assert!(
                    expected && mirror[1 - channel] < 8,
                    "{w}x{h} x={x} expected reflection={visible}, got {mirror:?}"
                );
            }
        };
    check(&target, false, 1., false);
    check(&target, true, 1., false);
    check(&target, true, 1., true);
    target.resize(&gpu, 211, 125).unwrap();
    check(&target, true, 1., true);
    check(&target, true, 0., false);
    check(&target, true, 1., false);
}

#[test]
fn sky_clock_shadow_resize_and_packed_orm_are_live() {
    use agp::render3d::lighting_env::{
        DirLightDef, DirectionalShadowDef, FogDef, MaterialImage, MaterialMaps, SkyDef,
    };
    let gpu = GpuDevice::new().unwrap();
    let target = OffscreenTarget::new(&gpu, 128, 96).unwrap();
    let mut pipeline = MeshPipeline::new_scene(&gpu, target.format).unwrap();
    let mut store = MeshStore::default();
    let cube = generate_primitive(&PrimitiveSpec::new(PrimitiveKind::default_box())).unwrap();
    let name = store.get_or_upload_scene_with_uv(&gpu, &cube, 0).unwrap().0;
    let item = InstancedLitItem::admit(Mat4::IDENTITY, [0.8; 4], 0.5, 0.45, [0.; 3]).unwrap();
    let batch = InstancedLitBatch::admit((cube.source_sha256, name), vec![item]).unwrap();
    let camera = Camera3d {
        eye: EYE,
        target: vec3(0., 3., 0.),
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 55.,
            aspect: 4. / 3.,
            near: 0.1,
            far: 100.,
        },
    };
    let vp = camera.view_proj();
    let sun = [0.5, 0.45, -0.75];
    let mut frame = scene(vec![batch]).with_shadow_size(512).unwrap();
    frame.sky = Some(SkyDef::admit(sun, 9., 0.9, 0.0015, 0.74, 0.85).unwrap());
    frame.directionals = vec![DirLightDef::admit(sun, [1.; 3], 2.).unwrap()];
    frame.directional_shadow =
        Some(DirectionalShadowDef::admit(Vec3::ZERO, 10., 0.001, 0.9).unwrap());
    frame.fog = Some(FogDef::admit("exp2", [0.25; 3], 0., 100., 0.02, 0., 0.).unwrap());
    let mut sample = |f: &LightingEnvFrame| {
        pipeline
            .render_lighting_env(&gpu, target.view(), 128, 96, BLACK, &vp, &store, f)
            .unwrap();
        let pixels = capture_png(&gpu, &target).unwrap().1;
        (pixels, pipeline.lighting_env_buffer_bytes())
    };
    let (_, base) = sample(&frame);
    let orm = MaterialImage::admit(64, 64, vec![165; 64 * 64 * 4], false).unwrap();
    frame.batches[0].maps = MaterialMaps {
        roughness: Some(orm.clone()),
        metallic: Some(orm),
        ao_in_roughness_r: true,
        ..Default::default()
    };
    let (clear, packed) = sample(&frame);
    let single_mip_chain: u64 = (0..=6).map(|n| 4u64 << (n * 2)).sum();
    assert_eq!(packed - base, single_mip_chain);
    frame.set_clouds(1., 0.).unwrap();
    let (overcast, _) = sample(&frame);
    frame.set_clouds(1., 12.).unwrap();
    let (later, _) = sample(&frame);
    assert_ne!(clear, overcast);
    assert_ne!(overcast, later);
    frame = frame
        .with_shadow_size(1024)
        .unwrap()
        .with_light_shafts(0.9)
        .unwrap();
    let (lit, _) = sample(&frame);
    frame = frame.with_light_shafts(0.).unwrap();
    let (unlit, _) = sample(&frame);
    assert_ne!(lit, unlit);
}
