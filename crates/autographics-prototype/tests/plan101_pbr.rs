use agp::assets::{MaterialDef, MeshData, ModelData};
use agp::render3d::pbr::{DirectionalLight, DirectionalSet, OpaquePbrFrame, PbrError, PbrMaterial};
use agp::render3d::{sample_light, MeshInstance, MeshPipeline, MeshStore};
use agp::renderer::{capture::capture_png, target::OffscreenTarget, GpuDevice};
use glam::{DVec3, Mat4, Vec3};

const SIDE: u32 = 129;

fn quad(id: &str, half: f32, z: f32, normal: [f32; 3]) -> ModelData {
    ModelData {
        source_sha256: id.into(),
        meshes: vec![MeshData {
            visual: None,
            name: "quad".into(),
            positions: vec![
                [-half, -half, z],
                [half, -half, z],
                [half, half, z],
                [-half, half, z],
            ],
            normals: vec![normal; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            material: MaterialDef {
                name: "legacy".into(),
                base_color: [0.3, 0.2, 0.1, 1.0],
                metallic: 0.,
                roughness: 1.,
            },
        }],
    }
}

fn instance(model: &ModelData, transform: Mat4) -> MeshInstance {
    MeshInstance {
        mesh: (model.source_sha256.clone(), model.meshes[0].name.clone()),
        model: transform,
    }
}

fn light(direction: [f32; 3], color: [f32; 3], energy: f32) -> DirectionalLight {
    DirectionalLight::admit(direction, color, energy).unwrap()
}

fn frame(
    lights: Vec<DirectionalLight>,
    caster: Option<usize>,
    materials: Vec<PbrMaterial>,
) -> OpaquePbrFrame {
    OpaquePbrFrame::admit(
        DirectionalSet::admit(lights, caster, [0.; 3], [0., 0., 4.], (Vec3::ZERO, 1.5)).unwrap(),
        materials,
    )
    .unwrap()
}

fn material(base: [f32; 3], metal: f32, rough: f32) -> PbrMaterial {
    PbrMaterial::admit(base, metal, rough, [0.; 3], 1.).unwrap()
}

fn render(
    gpu: &GpuDevice,
    pipeline: &mut MeshPipeline,
    store: &MeshStore,
    instances: &[MeshInstance],
) -> (agp::render3d::Render3dStats, image::RgbaImage) {
    let target = OffscreenTarget::new(gpu, SIDE, SIDE).unwrap();
    let stats = pipeline.render(
        gpu,
        target.view(),
        SIDE,
        SIDE,
        [0., 0., 0., 1.],
        &Mat4::IDENTITY,
        &sample_light(),
        store,
        instances,
        true,
    );
    let (_, image) = capture_png(gpu, &target).unwrap();
    (stats, image)
}

fn srgb(x: f64) -> i32 {
    let x = x.clamp(0.0, 1.0);
    let encoded = if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (encoded * 255.).round() as i32
}

fn expect(image: &image::RgbaImage, x: u32, rgb: DVec3) {
    let pixel = image.get_pixel(x, SIDE / 2).0;
    for (actual, expected) in pixel[..3].iter().zip(rgb.to_array().map(srgb)) {
        assert!(
            (i32::from(*actual) - expected).abs() <= 3,
            "x={x} {pixel:?}, expected {rgb:?} linear ({:?} sRGB)",
            rgb.to_array().map(srgb)
        );
    }
    assert_eq!(pixel[3], 255);
}

// Independent f64 reference. Smith masking is written in lambda form and
// Schlick's fifth power is a scalar. Neither code nor constants are read from WGSL.
fn contribution(
    normal: DVec3,
    view: DVec3,
    incoming: DVec3,
    albedo: DVec3,
    metal: f64,
    rough: f64,
) -> DVec3 {
    let normal = normal.normalize();
    let v = view.normalize();
    let l = incoming.normalize();
    let nl = normal.dot(l);
    if nl <= 0. {
        return DVec3::ZERO;
    }
    let nv = normal.dot(v).max(0.);
    let h = (l + v).normalize();
    let t = normal.dot(h).max(0.);
    let a2 = rough.powi(4);
    let d = a2 / (std::f64::consts::PI * (1. + t * t * (a2 - 1.)).powi(2));
    let smith = |x: f64| {
        if x <= 0. {
            0.
        } else {
            let lambda = ((1. + a2 * (1. / (x * x) - 1.)).sqrt() - 1.) / 2.;
            1. / (1. + lambda)
        }
    };
    let base_reflection = DVec3::splat(0.04).lerp(albedo, metal);
    let f = base_reflection.lerp(DVec3::ONE, (1. - h.dot(v).clamp(0., 1.)).powi(5));
    let diffuse = (DVec3::ONE - f) * albedo * (1. - metal) / std::f64::consts::PI;
    let specular = f * (d * smith(nl) * smith(nv) / (4. * nv * nl).max(1e-6));
    (diffuse + specular) * nl
}

#[test]
fn analytic_and_off_axis_brdf_match_srgb_pixels() {
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let plane = quad("plane", 0.8, 0.3, [0., 0., 1.]);
    store.get_or_upload(&gpu, &plane, 0).unwrap();
    let mut pipeline = MeshPipeline::new_scene(&gpu, OffscreenTarget::FORMAT).unwrap();
    let plane_draws = [instance(&plane, Mat4::IDENTITY)];
    let white = light([0., 0., 1.], [1.; 3], 1.);
    let go = |pipeline: &mut MeshPipeline, lighting, surface| {
        pipeline
            .set_opaque_pbr(&gpu, Some(frame(vec![lighting], None, vec![surface])), 1)
            .unwrap();
        render(&gpu, pipeline, &store, &plane_draws).1
    };
    let reference = 0.97 / std::f64::consts::PI;
    expect(
        &go(&mut pipeline, white, material([1.; 3], 0., 1.)),
        64,
        DVec3::splat(reference),
    );
    expect(
        &go(
            &mut pipeline,
            light([0., 0., -1.], [1.; 3], 4.),
            material([1.; 3], 0., 1.),
        ),
        64,
        DVec3::ZERO,
    );
    expect(
        &go(
            &mut pipeline,
            light([0., 0., 1.], [1.; 3], 0.),
            material([1.; 3], 0., 1.),
        ),
        64,
        DVec3::ZERO,
    );
    let albedo = DVec3::new(0.2, 0.4, 0.7);
    expect(
        &go(&mut pipeline, white, material([0.2, 0.4, 0.7], 1., 1.)),
        64,
        albedo / (4. * std::f64::consts::PI),
    );
    let slanted = DVec3::new(0.3, -0.2, 1.);
    for rough in [0.04f32, 0.48] {
        let image = go(
            &mut pipeline,
            light([0.3, -0.2, 1.], [1.; 3], 1.),
            material([0.2, 0.4, 0.7], 1., rough),
        );
        expect(
            &image,
            64,
            contribution(DVec3::Z, DVec3::Z, slanted, albedo, 1., rough.into()),
        );
    }
    let narrow = go(
        &mut pipeline,
        light([0., 0., 1.], [1.; 3], 0.00001),
        material([0.2, 0.4, 0.7], 1., 0.04),
    );
    expect(
        &narrow,
        64,
        contribution(DVec3::Z, DVec3::Z, DVec3::Z, albedo, 1., f64::from(0.04f32)) * 0.00001,
    );

    let tilt = quad("tilted", 0.8, 0.3, [1., 0., 1.]);
    store.get_or_upload(&gpu, &tilt, 0).unwrap();
    let transform = Mat4::from_scale(Vec3::new(-2., 1., 0.5));
    let surface = material([0.2, 0.4, 0.7], 0.35, 0.48);
    pipeline
        .set_opaque_pbr(&gpu, Some(frame(vec![white], None, vec![surface])), 1)
        .unwrap();
    let tilted = render(&gpu, &mut pipeline, &store, &[instance(&tilt, transform)]).1;
    expect(
        &tilted,
        64,
        contribution(
            DVec3::new(-0.5, 0., 2.),
            DVec3::Z,
            DVec3::Z,
            albedo,
            0.35,
            0.48,
        ),
    );
}

#[test]
fn each_light_contributes_and_only_the_chosen_caster_is_shadowed() {
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let receiver = quad("receiver", 0.95, 0.3, [0., 0., 1.]);
    let occluder = quad("occluder", 0.18, 0.7, [0., 0., 1.]);
    for mesh in [&receiver, &occluder] {
        store.get_or_upload(&gpu, mesh, 0).unwrap();
    }
    let draws = [
        instance(&receiver, Mat4::IDENTITY),
        instance(&occluder, Mat4::IDENTITY),
    ];
    let mut pipe = MeshPipeline::new_scene(&gpu, OffscreenTarget::FORMAT).unwrap();
    let materials = vec![material([1.; 3], 0., 1.); 2];
    let directions = [[-1., 0., 1.], [0., 0., 1.], [0.2, -1., 1.], [1., 0.2, 1.]];
    let colors = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.3, 0.2, 0.4]];
    let energies = [0.7, 0.5, 0.4, 0.3];
    let sample = 83;
    let world_x = (f64::from(sample) + 0.5) / f64::from(SIDE) * 2. - 1.;
    let want: [DVec3; 4] = std::array::from_fn(|i| {
        contribution(
            DVec3::Z,
            DVec3::new(-world_x, 0., 3.7),
            DVec3::from_array(directions[i].map(f64::from)),
            DVec3::ONE,
            0.,
            1.,
        ) * DVec3::from_array(colors[i].map(f64::from))
            * f64::from(energies[i])
    });
    let run = |pipeline: &mut MeshPipeline, count, caster, muted| {
        let lights = (0..count)
            .map(|i| {
                light(
                    directions[i],
                    colors[i],
                    if muted == Some(i) { 0. } else { energies[i] },
                )
            })
            .collect();
        pipeline
            .set_opaque_pbr(
                &gpu,
                Some(frame(lights, caster, materials.clone())),
                draws.len(),
            )
            .unwrap();
        render(&gpu, pipeline, &store, &draws)
    };
    let (stats, unshadowed) = run(&mut pipe, 2, None, None);
    assert!(!stats.shadow_enabled);
    expect(&unshadowed, sample, want[0] + want[1]);
    let (stats, shadowed) = run(&mut pipe, 2, Some(0), None);
    assert!(stats.shadow_enabled);
    expect(&shadowed, sample, want[1]);
    let (_, other_caster) = run(&mut pipe, 2, Some(1), None);
    expect(&other_caster, sample, want[0] + want[1]);
    pipe.set_shadow_sabotage(true);
    let (stats, broken) = run(&mut pipe, 2, Some(0), None);
    assert!(!stats.shadow_enabled);
    expect(&broken, sample, want[0] + want[1]);
    assert_ne!(broken.get_pixel(sample, 64), shadowed.get_pixel(sample, 64));
    pipe.set_shadow_sabotage(false);
    let sum: DVec3 = want.iter().sum();
    expect(&run(&mut pipe, 4, None, None).1, sample, sum);
    for (i, expected) in want.iter().enumerate() {
        expect(&run(&mut pipe, 4, None, Some(i)).1, sample, sum - expected);
    }
}

#[test]
fn invalid_values_and_independent_budgets_reject_in_the_neutral_port() {
    let simple = material([1.; 3], 0., 1.);
    for rough in [f32::NAN, f32::INFINITY] {
        assert!(matches!(
            PbrMaterial::admit([1.; 3], 0., rough, [0.; 3], 1.),
            Err(PbrError::Invalid(_))
        ));
    }
    for (metal, rough, alpha) in [
        (0., 0.039, 1.),
        (0., 1.001, 1.),
        (1.01, 1., 1.),
        (0., 1., 0.99),
    ] {
        assert!(matches!(
            PbrMaterial::admit([1.; 3], metal, rough, [0.; 3], alpha),
            Err(PbrError::Unsupported(_))
        ));
    }
    assert!(matches!(
        DirectionalLight::admit([0.; 3], [1.; 3], 1.),
        Err(PbrError::Invalid(_))
    ));
    assert!(matches!(
        DirectionalLight::admit([0., 0., 1.], [1.; 3], 4.01),
        Err(PbrError::Unsupported(_))
    ));
    let white = light([0., 0., 1.], [1.; 3], 4.);
    let admit = |lights, caster| {
        DirectionalSet::admit(lights, caster, [0.; 3], [0., 0., 4.], (Vec3::ZERO, 1.))
    };
    assert!(matches!(
        admit(vec![white; 5], None),
        Err(PbrError::Unsupported(_))
    ));
    assert!(matches!(admit(vec![], None), Err(PbrError::Unsupported(_))));
    assert!(matches!(
        admit(vec![white; 4], Some(4)),
        Err(PbrError::Unsupported(_))
    ));
    let lighting = admit(vec![white; 4], Some(3)).unwrap();
    let limit = agp::render3d::pipeline::MAX_INSTANCES;
    assert!(OpaquePbrFrame::admit(lighting.clone(), vec![simple; limit]).is_ok());
    assert!(matches!(
        OpaquePbrFrame::admit(lighting, vec![simple; limit + 1]),
        Err(PbrError::Budget(_))
    ));
}
