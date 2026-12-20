use agp::{
    asset3d::world::{AssetType, World, WorldInstance},
    render3d::{InstancedLitBatch, MeshStore},
    renderer::device::GpuDevice,
};
use glam::{vec3, Mat4, Vec3};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

const FILES: [&str; 4] = ["charger.glb", "crystal.gltf", "crystal.bin", "crystal.png"];

// A three-joint procedural lever uses different names and dimensions than
// the imported service unit. There is no dependency on the demo's world file.
fn lever() -> Value {
    json!({
        "version":1,
        "meshes":{"block":{"kind":"box"}},
        "materials":{"paint":{"color":[0.1,0.3,0.5]}},
        "rigs":{"linkage":{
            "bones":[{"name":"post","offset":[0,1,0]},
                     {"name":"hinge","parent":"post","offset":[0.3,0,0]},
                     {"name":"tip","parent":"hinge","offset":[0,-0.4,0]}],
            "clips":{"bend":{"duration":2,"tracks":[{
                "kind":"keyframes","bone":"hinge","axis":[0,0,1],"keys":[[0,0],[1,90],[2,0]]
            }]}}
        }},
        "modules":{"lever":{"rig":"linkage","clip":"bend","parts":[
            {"mesh":"block","material":"paint","bone":"tip","scale":[0.1,0.1,0.1]}
        ]}},
        "root":[{"module":"lever"}],
        "shots":[{"name":"front","eye":[0,1,3],"target":[0,1,0]}]
    })
}

fn manifest() -> Value {
    let robot = json!({"source":"assets/charger.glb","type":"model"});
    let arm = json!({"source":"lever.age3d.json","type":"procedural"});
    json!({
        "version":1,
        "materials":{"orange":{"color":[0.75,0.25,0.125],"roughness":0.35}},
        "entities":[
            {"id":"lamp","asset":{"source":"assets/crystal.gltf"},
                "attach":{"entity":"alpha","bone":"hand"},"position":[0,-0.15,0.05]},
            {"id":"follower","asset":robot,"tint":[0.5,1,1],
                "overrides":{"charger Finish":"orange"},
                "retarget":{"source":"driver","bones":{"arm":"hinge"}}},
            {"id":"pointer","asset":arm,"clip":"",
                "retarget":{"source":"alpha","bones":{"hinge":"arm"}}},
            {"id":"alpha","asset":robot,"clip":"idle"},
            {"id":"beta","asset":robot,"clip":"idle","speed":0,"position":[2,0,0]},
            {"id":"driver","asset":arm}
        ]
    })
}

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("age-world-{label}-{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let project = Self(dir);
        let origin = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/relay/assets");
        let dest = project.0.join("assets");
        fs::create_dir(&dest).unwrap();
        for file in FILES {
            fs::copy(origin.join(file), dest.join(file)).unwrap();
        }
        fs::write(project.0.join("lever.age3d.json"), lever().to_string()).unwrap();
        project
    }

    fn load(&self, doc: Value) -> Result<World, String> {
        let path = self.0.join("stage.age3d.json");
        fs::write(&path, doc.to_string()).unwrap();
        World::load(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.canonicalize().as_ref().ok() == Some(&self.0)
            && self.0.parent() == std::env::temp_dir().canonicalize().ok().as_deref()
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn batch<'a>(instance: &'a WorldInstance, id: &str) -> &'a InstancedLitBatch {
    let range = instance.batch_range(id).unwrap();
    assert_eq!(range.len(), 1);
    &instance.batches()[range.start]
}

#[test]
fn mixed_material_retains_the_embedded_label_and_uses_a_generated_normal() {
    let fixture = Fixture::new("layer");
    let mut doc = manifest();
    doc["materials"]["orange"] =
        json!({"preset":"painted_plaster","size":64,"color":[0.6,1.0,1.0]});
    doc["entities"][1]["keep_color_maps"] = json!(true);
    let world = fixture.load(doc).unwrap();
    let gpu = GpuDevice::new().unwrap();
    let w = world.instantiate(&gpu, &mut MeshStore::default()).unwrap();
    let base = &batch(&w, "alpha").maps;
    let layer = &batch(&w, "follower").maps;
    assert!(Arc::ptr_eq(
        &base.albedo.as_ref().unwrap().rgba,
        &layer.albedo.as_ref().unwrap().rgba
    ));
    assert!(Arc::ptr_eq(
        &base.emissive.as_ref().unwrap().rgba,
        &layer.emissive.as_ref().unwrap().rgba
    ));
    assert_eq!(layer.normal.as_ref().unwrap().width, 64);
    assert_eq!(layer.roughness.as_ref().unwrap().width, 64);
    assert_eq!(base.roughness.as_ref().unwrap().width, 256);
}

#[test]
fn subject_gate_measures_only_visible_pixels_even_without_material_maps() {
    use agp::renderer::{capture::capture_png, target::OffscreenTarget};
    let f = Fixture::new("depth");
    let mesh = json!({"version":1,"meshes":{"plate":{"kind":"box"}},"materials":{"m":{}},
        "root":[{"mesh":"plate","material":"m"}],"shots":[{"name":"face","eye":[0,0,4],"target":[0,0,0]}]});
    fs::write(
        f.0.join("plate.age3d.json"),
        serde_json::to_vec(&mesh).unwrap(),
    )
    .unwrap();
    let scene = f
        .load(json!({"version":1,"width":256,"height":256,
            "shots":[{"name":"face","eye":[0,0,4],"target":[0,0,0],"subjects":["near","far"]}],
            "entities":[{"id":"near","asset":{"source":"plate.age3d.json"}},
                        {"id":"far","asset":{"source":"plate.age3d.json"},"position":[0,0,-2]}]
        }))
        .unwrap();
    let gpu = GpuDevice::new().unwrap();
    let target = OffscreenTarget::new(&gpu, 256, 256).unwrap();
    let mut renderer = scene.renderer(&gpu, target.format).unwrap();
    let mut pixels = |id| {
        renderer
            .render_entity_mask(&gpu, target.view(), [256, 256], &scene.shots()[0], id)
            .unwrap();
        capture_png(&gpu, &target)
            .unwrap()
            .1
            .pixels()
            .filter(|p| p[0] > 128)
            .count()
    };
    // A unit square at z=0.5 projects to about 82 x 82 pixels.
    assert!((6400..7200).contains(&pixels("near")));
    assert_eq!(pixels("far"), 0);
}

#[test]
fn mixed_assets_cache_geometry_and_keep_playback_and_overrides_local() {
    let project = Fixture::new("actors");
    let world = project.load(manifest()).unwrap();
    let stats = world.stats();
    assert_eq!(
        (stats.entities, stats.unique_assets, stats.cache_hits),
        (6, 3, 3)
    );
    assert_eq!((stats.model_entities, stats.procedural_entities), (4, 2));
    assert_eq!(
        (stats.attachments, stats.retargets, stats.material_overrides),
        (1, 2, 1)
    );
    assert_eq!(stats.sources["driver"], AssetType::Procedural);
    assert_eq!(stats.sources["lamp"], AssetType::Model);
    assert_eq!(stats.clips["alpha"], ["idle", "wave"]);
    assert!(stats.joints["alpha"].iter().any(|n| n == "hand"));
    assert_eq!(
        (stats.scene.unique_skins, stats.scene.skinned_draws),
        (1, 3)
    );
    assert!(stats.model_texture_bytes > 0);

    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let mut w = world.instantiate(&gpu, &mut store).unwrap();
    assert_eq!(store.uploaded_count(), 3);
    let a = batch(&w, "alpha");
    let b = batch(&w, "beta");
    let replacement = batch(&w, "follower");
    assert_eq!(a.mesh, b.mesh);
    assert_eq!(a.mesh, replacement.mesh);
    assert!(Arc::ptr_eq(
        &a.maps.albedo.as_ref().unwrap().rgba,
        &b.maps.albedo.as_ref().unwrap().rgba
    ));
    assert!(a.maps.metallic.is_some() && a.maps.emissive.is_some());
    assert!(replacement.maps.albedo.is_none() && replacement.deformation().is_some());
    assert_eq!(replacement.items[0].color, [0.375, 0.25, 0.125, 1.]);
    assert_eq!(replacement.items[0].roughness, 0.35);
    assert!(batch(&w, "lamp").maps.emissive.is_some());

    let frozen = w.joint("beta", "hand").unwrap();
    let initial_lamp = w.transform("lamp").unwrap();
    w.animate(1.).unwrap();
    // The procedural 90-degree turn reaches the imported arm. The receiving
    // shoulder stays at the GLB pivot.
    let driven = w.joint("follower", "arm").unwrap();
    assert!(driven.transform_vector3(Vec3::X).abs_diff_eq(Vec3::Y, 1e-4));
    assert!(driven
        .w_axis
        .truncate()
        .abs_diff_eq(vec3(0.35, 0.995, 0.), 1e-4));
    assert!(w
        .joint("driver", "tip")
        .unwrap()
        .w_axis
        .truncate()
        .abs_diff_eq(vec3(0.7, 1., 0.), 1e-4));

    let idle = w.joint("alpha", "hand").unwrap();
    w.play("alpha", "wave", 1., 1.2).unwrap();
    w.animate(1.).unwrap();
    assert!(w.joint("alpha", "hand").unwrap().abs_diff_eq(idle, 1e-4));
    w.animate(1.6).unwrap();
    let blended = w.joint("alpha", "hand").unwrap();
    assert!(!blended.abs_diff_eq(idle, 0.01));
    assert_eq!(w.clip("beta").unwrap(), "idle");
    assert!(w.joint("beta", "hand").unwrap().abs_diff_eq(frozen, 1e-5));
    assert!(batch(&w, "alpha").deformation() != batch(&w, "beta").deformation());
    // The reverse direction maps an imported pose onto the smaller linkage.
    let hinge = w.joint("pointer", "hinge").unwrap();
    let arm = w.joint("alpha", "arm").unwrap();
    assert!(hinge.x_axis.abs_diff_eq(arm.x_axis, 1e-4));
    let tip = w.joint("pointer", "tip").unwrap();
    assert!((tip.w_axis.distance(hinge.w_axis) - 0.4).abs() < 1e-4);
    assert!(batch(&w, "pointer").items[0]
        .model
        .w_axis
        .abs_diff_eq(tip.w_axis, 1e-4));
    let lamp_offset = w.initial_transform("lamp").unwrap();
    assert!(batch(&w, "lamp").items[0]
        .model
        .abs_diff_eq(blended * lamp_offset, 1e-4));

    // Interrupt the crossfade at its midpoint. The first new pose must match
    // the previous blended pose, and the final pose must reach bind space.
    assert!(w.play("alpha", "absent", 1.6, 0.1).is_err());
    assert_eq!(w.clip("alpha").unwrap(), "wave");
    w.play("alpha", "", 1.6, 0.3).unwrap();
    w.animate(1.6).unwrap();
    assert!(w.joint("alpha", "hand").unwrap().abs_diff_eq(blended, 1e-4));
    let shifted = Mat4::from_translation(Vec3::Z * 2.);
    w.set_transform("alpha", shifted).unwrap();
    w.animate(2.).unwrap();
    let rest = shifted * Mat4::from_translation(vec3(0.35, 0.55, 0.09));
    assert!(w.joint("alpha", "hand").unwrap().abs_diff_eq(rest, 1e-4));
    assert!(w
        .transform("lamp")
        .unwrap()
        .abs_diff_eq(rest * lamp_offset, 1e-4));
    assert!(w.set_transform("alpha", Mat4::ZERO).is_err());
    assert!(w.animate(f32::NAN).is_err());
    w.reset().unwrap();
    assert_eq!(w.clip("alpha").unwrap(), "idle");
    assert!(w.transform("lamp").unwrap().abs_diff_eq(initial_lamp, 1e-4));
    assert_eq!(store.uploaded_count(), 3);
}

#[test]
fn bundle_reloads_with_relative_gltf_dependencies_and_checks_source_identity() {
    let project = Fixture::new("bundle");
    let world = project.load(manifest()).unwrap();
    let dest = project.0.join("export");
    let entry = world.bundle(&dest).unwrap();
    assert!(world.bundle(&dest).is_err());
    for name in FILES {
        let file = Path::new("assets").join(name);
        assert!(
            fs::read(project.0.join(&file)).unwrap() == fs::read(dest.join(file)).unwrap(),
            "bundled {name} differs from source"
        );
    }
    let source = project.0.join("assets/crystal.png");
    let mut png = fs::read(&source).unwrap();
    png[0] ^= 1;
    fs::write(source, png).unwrap();
    assert!(world.bundle(project.0.join("stale")).is_err());
    let repacked = World::load(entry).unwrap();
    assert_eq!(repacked.stats().scene.sha256, world.stats().scene.sha256);
    assert_eq!(
        repacked.stats().scene.packed_bytes,
        world.stats().scene.packed_bytes
    );
    assert_eq!(repacked.stats().clips, world.stats().clips);
}

#[test]
fn invalid_entity_graphs_and_references_fail_before_upload() {
    let project = Fixture::new("invalid");
    let reject = |entities: Value, reason: &str| {
        let err = project
            .load(json!({"version":1,"entities":entities}))
            .err()
            .expect("invalid world accepted");
        assert!(err.contains(reason), "expected {reason:?}, got {err}");
    };
    let a = json!({"id":"a","asset":{"source":"lever.age3d.json"}});
    reject(json!([a, a]), "duplicate");
    reject(
        json!([{"id":"a","asset":{"source":"../lever.age3d.json"}}]),
        "project-relative",
    );
    reject(
        json!([{"id":"a","asset":{"source":"assets/charger.glb","seed":2}}]),
        "seed",
    );
    for (field, value, reason) in [
        ("clipp", json!("bend"), "unknown field"),
        ("clip", json!("missing"), "unknown clip"),
        ("overrides", json!({"wrong":"paint"}), "slot"),
        (
            "attach",
            json!({"entity":"a","bone":"missing"}),
            "unknown joint",
        ),
        (
            "retarget",
            json!({"source":"a","bones":{"hinge":"oops"}}),
            "unknown joint",
        ),
    ] {
        let mut b = a.clone();
        b["id"] = json!("b");
        b[field] = value;
        reject(json!([a, b]), reason);
    }
    reject(
        json!([
            {"id":"a","asset":a["asset"],"attach":{"entity":"b"}},
            {"id":"b","asset":a["asset"],"retarget":{"source":"a","bones":{"hinge":"hinge"}}}
        ]),
        "cycle",
    );
}
