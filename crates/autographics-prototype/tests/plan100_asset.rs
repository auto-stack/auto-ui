use agp::assets::glb::{MaterialDef, MeshData, ModelData};
use agp::render3d::pipeline::{sample_light, MeshInstance, MeshPipeline, MeshStore};
use agp::renderer::capture::capture_png;
use agp::renderer::device::GpuDevice;
use agp::renderer::target::OffscreenTarget;
use glam::{Mat4, Vec3};

#[test]
fn scene_upload_uses_u32_for_a_real_full_width_index_and_draws_both_windings() {
    let gpu = GpuDevice::new().unwrap();
    let target = OffscreenTarget::new(&gpu, 96, 64).unwrap();
    let mut positions = vec![[0.0; 3]; 65537];
    positions[0] = [-0.25, -0.25, 0.3];
    positions[1] = [0.25, -0.25, 0.3];
    positions[65536] = [0.0, 0.25, 0.3];
    let model = ModelData {
        source_sha256: "plan100-index-width".into(),
        meshes: vec![MeshData {
            visual: None,
            name: "wide".into(),
            positions,
            normals: vec![[0.0, 0.0, 1.0]; 65537],
            indices: vec![0, 1, 65536],
            material: MaterialDef {
                name: "red".into(),
                base_color: [1.0, 0.1, 0.1, 1.0],
                metallic: 0.0,
                roughness: 1.0,
            },
        }],
    };
    let mut store = MeshStore::default();
    assert!(store.get_or_upload(&gpu, &model, 0).is_err());
    assert_eq!(store.uploaded_count(), 0);
    let (name, count) = store.get_or_upload_scene(&gpu, &model, 0).unwrap();
    assert_eq!(count, 3);
    assert_eq!(
        store.get(&model.source_sha256, &name).unwrap().index_format,
        wgpu::IndexFormat::Uint32
    );
    let uploads = store.uploads.snapshot();
    assert_eq!(store.get_or_upload_scene(&gpu, &model, 0).unwrap().1, 3);
    let observed = store.uploads.snapshot();
    assert_eq!(
        (observed.buffer_rewrites, observed.bytes_rewritten),
        (uploads.buffer_rewrites, uploads.bytes_rewritten)
    );
    let mut pipeline = MeshPipeline::new_scene(&gpu, OffscreenTarget::FORMAT).unwrap();
    let instances = [
        MeshInstance {
            mesh: (model.source_sha256.clone(), name.clone()),
            model: Mat4::from_translation(Vec3::new(-0.5, 0.0, 0.0)),
        },
        MeshInstance {
            mesh: (model.source_sha256.clone(), name),
            model: Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0))
                * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
        },
    ];
    let stats = pipeline.render(
        &gpu,
        target.view(),
        96,
        64,
        [0.0, 0.0, 0.0, 1.0],
        &Mat4::IDENTITY,
        &sample_light(),
        &store,
        &instances,
        false,
    );
    assert_eq!(stats.instances, 2);
    assert_eq!(stats.draw_calls, 2);
    let (_, image) = capture_png(&gpu, &target).unwrap();
    let left = image.get_pixel(24, 32);
    let right = image.get_pixel(72, 32);
    assert_eq!(left, right);
    assert!(left[0] > left[1] * 2);
    assert_eq!(image.get_pixel(48, 32).0, [0, 0, 0, 255]);
    let foreign_gpu = GpuDevice::new().unwrap();
    assert_ne!(foreign_gpu.token().ordinal, gpu.token().ordinal);
    let denied = store
        .get_or_upload_scene(&foreign_gpu, &model, 0)
        .unwrap_err();
    assert!(denied.to_string().contains("device generation"));
    assert_eq!(store.uploaded_count(), 1);
}
