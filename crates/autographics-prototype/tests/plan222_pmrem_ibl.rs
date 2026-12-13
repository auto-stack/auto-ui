use agp::render3d::ibl::{
    readback_rgba16f, IblBakeSpec, IblGpu, IBL_BRDF_LUT_SIZE, IBL_IRRADIANCE_SIZE,
    IBL_PREFILTER_MIPS,
};
use agp::render3d::lighting_env::{EnvLightDef, EnvLightKind, SkyDef};
use agp::renderer::device::GpuDevice;

fn mean_rgb(px: &[[f32; 4]]) -> [f32; 3] {
    let n = px.len().max(1) as f32;
    let mut sum = [0.0f32; 3];
    for p in px {
        sum[0] += p[0];
        sum[1] += p[1];
        sum[2] += p[2];
    }
    [sum[0] / n, sum[1] / n, sum[2] / n]
}

fn luma_stats(px: &[[f32; 4]]) -> (f32, f32, f32) {
    let n = px.len().max(1) as f32;
    let lumas: Vec<f32> = px
        .iter()
        .map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2])
        .collect();
    let max_l = lumas.iter().copied().fold(0.0f32, f32::max);
    let mean = lumas.iter().sum::<f32>() / n;
    let var = lumas.iter().map(|l| (l - mean) * (l - mean)).sum::<f32>() / n;
    (max_l, mean, var.sqrt())
}

#[test]
fn v_brdf_lut_energy_conservation_and_grazing_fresnel() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let ibl = IblGpu::new(&gpu).unwrap();
    let lut = readback_rgba16f(
        &gpu,
        ibl.brdf_lut_texture(),
        0,
        0,
        IBL_BRDF_LUT_SIZE,
        IBL_BRDF_LUT_SIZE,
    )
    .unwrap();
    assert_eq!(lut.len(), (IBL_BRDF_LUT_SIZE * IBL_BRDF_LUT_SIZE) as usize);

    for px in &lut {
        assert!(
            px[0].is_finite() && px[1].is_finite() && px[0] >= 0.0 && px[1] >= 0.0,
            "BRDF LUT entries must be finite non-negative: {px:?}"
        );
        assert!(
            px[0] + px[1] <= 1.05,
            "Split-Sum BRDF energy must be conserved (scale+bias <= 1.05): {px:?}"
        );
    }

    let at = |x: u32, y: u32| lut[(y * IBL_BRDF_LUT_SIZE + x) as usize];
    // High NdotV (x ~ 245), low roughness (y ~ 8): scale near 1.0, bias tiny
    let smooth_headon = at(245, 8);
    assert!(
        smooth_headon[0] > 0.85 && smooth_headon[1] < 0.08,
        "smooth head-on BRDF LUT expected scale>0.85, bias<0.08: {smooth_headon:?}"
    );
    // Grazing angle (NdotV near 0 -> x ~ 4), low roughness (y ~ 16): strong Fresnel bias
    let grazing = at(4, 16);
    assert!(
        grazing[1] > smooth_headon[1] + 0.15,
        "grazing Fresnel bias must exceed head-on bias: grazing={grazing:?}, headon={smooth_headon:?}"
    );
}

#[test]
fn v_pmrem_sky_cubemap_roughness_progression_and_irradiance() {
    let gpu = GpuDevice::new().expect("headless GPU adapter available");
    let ibl = IblGpu::new(&gpu).unwrap();

    let mut sky_spec = IblBakeSpec::dust2_courtyard();
    sky_spec.face_size = 64;
    let env = ibl.bake_environment(&gpu, &sky_spec).unwrap();
    assert_eq!(env.face_size, 64);
    assert_eq!(env.mip_count, IBL_PREFILTER_MIPS);

    // Sun direction in dust2_courtyard is (0.46, 0.76, 0.32).normalize(), which sits in +Y (face 2).
    let mip0_top = readback_rgba16f(&gpu, &env.prefiltered_tex, 0, 2, 64, 64).unwrap();
    let mip4_top = readback_rgba16f(&gpu, &env.prefiltered_tex, 4, 2, 4, 4).unwrap();
    assert!(mip0_top.iter().flatten().all(|v| v.is_finite()));
    assert!(mip4_top.iter().flatten().all(|v| v.is_finite()));

    let (max0, _, std0) = luma_stats(&mip0_top);
    let (max4, _, std4) = luma_stats(&mip4_top);
    assert!(
        max0 > max4 + 0.5,
        "mip 0 solar glint peak must exceed blurred mip 4 peak: max0={max0:.3}, max4={max4:.3}"
    );
    assert!(
        std4 < std0,
        "mip 4 prefilter must smooth spatial variance vs mip 0: std0={std0:.3}, std4={std4:.3}"
    );

    // Diffuse irradiance: +Y sky face (2) vs -Y ground face (3)
    let irr_up =
        readback_rgba16f(&gpu, &env.irradiance_tex, 0, 2, IBL_IRRADIANCE_SIZE, IBL_IRRADIANCE_SIZE)
            .unwrap();
    let irr_down =
        readback_rgba16f(&gpu, &env.irradiance_tex, 0, 3, IBL_IRRADIANCE_SIZE, IBL_IRRADIANCE_SIZE)
            .unwrap();
    let up_rgb = mean_rgb(&irr_up);
    let down_rgb = mean_rgb(&irr_down);
    let up_luma = up_rgb[0] + up_rgb[1] + up_rgb[2];
    let down_luma = down_rgb[0] + down_rgb[1] + down_rgb[2];
    assert!(
        up_luma > down_luma + 0.25 && up_rgb[2] > down_rgb[2],
        "irradiance +Y sky must be brighter & bluer than -Y ground: up={up_rgb:?}, down={down_rgb:?}"
    );

    // Room and Studio presets also bake cleanly via from_env_and_sky
    for kind in ["room", "studio", "sky"] {
        let env_def =
            EnvLightDef::admit(kind, 1.0, [0.5, 0.7, 0.95], [0.75, 0.7, 0.6], [0.2, 0.18, 0.15])
                .unwrap();
        let sky_def = SkyDef::admit([0.3, 0.8, 0.4], 2.2, 1.4, 0.005, 0.78, 1.0).unwrap();
        let mut s = IblBakeSpec::from_env_and_sky(&env_def, Some(&sky_def));
        s.face_size = 32;
        let baked = ibl.bake_environment(&gpu, &s).unwrap();
        let face = readback_rgba16f(&gpu, &baked.prefiltered_tex, 0, 4, 32, 32).unwrap();
        let m = mean_rgb(&face);
        assert!(
            m[0].is_finite() && (m[0] + m[1] + m[2]) > 0.05,
            "preset {kind} baked non-zero HDR cubemap face: {m:?}"
        );
    }
}

#[test]
fn v_ibl_spec_validation_rejects_invalid_inputs() {
    assert!(IblBakeSpec::admit(
        EnvLightKind::Sky,
        48, // non-power-of-two
        [0.4, 0.6, 0.9],
        [0.8, 0.7, 0.6],
        [0.2, 0.2, 0.2],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 1.0],
        1.0,
    )
    .is_err());

    assert!(IblBakeSpec::admit(
        EnvLightKind::Sky,
        64,
        [0.4, 0.6, 0.9],
        [0.8, 0.7, 0.6],
        [0.2, 0.2, 0.2],
        [0.0, 0.0, 0.0], // zero sun vector
        [1.0, 1.0, 1.0],
        1.0,
    )
    .is_err());

    assert!(IblBakeSpec::admit(
        EnvLightKind::Room,
        64,
        [f32::NAN, 0.6, 0.9],
        [0.8, 0.7, 0.6],
        [0.2, 0.2, 0.2],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 1.0],
        1.0,
    )
    .is_err());
}
