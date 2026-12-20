use agp::{asset3d::CompiledScene, render3d::MeshStore, renderer::device::GpuDevice};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/asset3d")
        .join(name)
}
fn recipe() -> Value {
    json!({
        "version":1,"seed":314,"width":320,"height":240,
        "meshes":{"block":{"kind":"box"},"alias":{"kind":"box"}},
        "materials":{"a":{"preset":"wood_crate","size":64},"b":{"preset":"wood_crate","size":64,"color":[0.8,0.3,0.2]}},
        "modules":{"unit":{"parts":[
            {"mesh":"block","material":"a"},
            {"mesh":"alias","material":"b","position":[0,1,0]}]}},
        "root":[{"module":"unit","position":[-1.5,0,0],"repeat":{"count":3,"step":[1.5,0,0],"jitter":[0,0.05,0]}}],
        "shots":[{"name":"test","eye":[0,2,7],"target":[0,0,0]}]
    })
}
fn compile(v: &Value) -> Result<CompiledScene, String> {
    CompiledScene::from_slice(&serde_json::to_vec(v).unwrap())
}

#[test]
fn compact_roundtrip_prunes_unused_definitions_without_losing_dependencies() {
    for f in ["beacon.age3d.json", "station.age3d.json"] {
        let scene = CompiledScene::load(example(f)).unwrap();
        let doc: Value = serde_json::from_slice(scene.packed()).unwrap();
        assert!(doc.get("libraries").is_none());
        assert!(doc["materials"].get("unused").is_none());
        let standalone = CompiledScene::from_slice(scene.packed()).unwrap();
        assert_eq!(standalone.packed(), scene.packed());
        assert_eq!(standalone.stats().instances, scene.stats().instances);
        assert_eq!(standalone.stats().sha256, scene.stats().sha256);
        assert!(standalone.stats().animated_instances > 0);
        assert!(standalone.stats().packed_bytes < 32 * 1024);
    }
}

#[test]
fn repeats_and_material_variants_reuse_mesh_and_packed_orm() {
    let scene = compile(&recipe()).unwrap();
    let s = scene.stats();
    assert_eq!(
        (s.instances, s.meshes, s.batches, s.materials, s.pbr_sets),
        (6, 1, 2, 2, 1)
    );
    assert_eq!(
        s.estimated_pbr_bytes,
        12 * (4096 + 1024 + 256 + 64 + 16 + 4 + 1)
    );
    assert_eq!(s.instanced_triangles, 6 * s.unique_triangles);
}

#[test]
fn invalid_documents_fail_on_cpu_before_upload() {
    let invalid = |v: Value, expected: &str| {
        let err = compile(&v).err().expect("invalid input was admitted");
        assert!(err.contains(expected), "{err} should mention {expected}");
    };
    let mut v = recipe();
    v["modules"]["cycle"] = json!({"parts":[{"module":"cycle"}]});
    invalid(v, "cycle");
    let mut v = recipe();
    v["modules"]["unit"]["parts"][0]["material"] = json!("misspelled");
    invalid(v, "modules.unit.parts[0]");
    let mut v = recipe();
    v["root"][0]["repeat"]["count"] = json!(0);
    invalid(v, "repeat");
    let mut v = recipe();
    v["root"][0]["scale"] = json!([1, -2, 3]);
    invalid(v, "scale");
    let mut v = recipe();
    v["materials"]["a"]["size"] = json!(1280);
    invalid(v, "materials.a");
    let mut v = recipe();
    v["root"][0]["clip"] = json!("walk");
    invalid(v, "rig");
    let mut v = recipe();
    v["root"][0]["bone"] = json!("head");
    invalid(v, "bone");
    let mut v = recipe();
    v["shots"][0]["motion"] = json!(true);
    invalid(v, "previous camera");
    let mut v = recipe();
    v["shots"][0]["name"] = json!("../tmp");
    invalid(v, "name");
    let mut v = recipe();
    v["root"][0]["unknown"] = json!(false);
    invalid(v, "unknown");
    let mut v = recipe();
    v["root"][0]["repeat"] = json!({"count":16384});
    v["modules"]["unit"]["parts"][0]["repeat"] = json!({"count":5});
    invalid(v, "instance budget");
    let mut v = recipe();
    for i in 0..5 {
        let name = format!("m{i}");
        v["materials"][&name] = json!({"preset":"wood_crate","size":2048,"seed":i});
        v["root"]
            .as_array_mut()
            .unwrap()
            .push(json!({"mesh":"block","material":name}));
    }
    invalid(v, "PBR set budget");
}

#[test]
fn nested_attachments_follow_pose_and_seeded_layout_is_stable_on_gpu() {
    let mut v = recipe();
    v["rigs"] = json!({"hinge":{"bones":[{"name":"root","offset":[0,0,0]}],"clips":{"turn":{"duration":4,"tracks":[
        {"kind":"spin","bone":"root","axis":[0,1,0]}]}}}});
    v["modules"]["arm"] = json!({"rig":"hinge","clip":"turn","parts":[{"module":"unit","position":[1,0,0],"bone":"root"}]});
    v["root"][0]["module"] = json!("arm");
    let gpu = GpuDevice::new().unwrap();
    let mut store = MeshStore::default();
    let positions = |v: &Value| {
        let mut store = MeshStore::default();
        let scene = compile(v).unwrap();
        let instance = scene.instantiate(&gpu, &mut store).unwrap();
        instance.frame().batches[0]
            .items
            .iter()
            .map(|i| i.model.w_axis)
            .collect::<Vec<_>>()
    };
    let scene = compile(&v).unwrap();
    let mut instance = scene.instantiate(&gpu, &mut store).unwrap();
    let initial = positions(&v);
    let batches = &instance.frame().batches;
    assert_eq!(initial[0], batches[0].items[0].model.w_axis);
    assert!(std::sync::Arc::ptr_eq(
        &batches[0].maps.normal.as_ref().unwrap().rgba,
        &batches[1].maps.normal.as_ref().unwrap().rgba
    ));
    v["seed"] = json!(315);
    assert_ne!(initial, positions(&v));
    instance.animate(1.).unwrap();
    let at = instance.frame().batches[0].items[0].model.w_axis;
    assert!((at.z + 1.).abs() < 1e-5);
    assert_ne!(at, initial[0]);
    assert!(instance.set_clip("hinge", Some("bad")).is_err());
    instance.set_clip("hinge", Some("")).unwrap();
    instance.animate(1.).unwrap();
    assert_eq!(
        initial[0],
        instance.frame().batches[0].items[0].model.w_axis
    );
    assert_eq!(store.uploaded_count(), 1);
}

#[test]
fn cli_fails_invisible_and_static_frames_even_with_animated_sky() {
    let dir = std::env::temp_dir().join(format!(
        "age3d-qa-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let mut scene = recipe();
    scene["shots"] = json!([
        {"name":"a","eye":[0,2,7],"target":[0,0,0]},
        {"name":"b","eye":[0,2,7],"target":[0,0,0],"motion":true,"time":3},
        {"name":"c","eye":[0,2,7],"target":[0,4,8]}
    ]);
    let file = dir.join("test.json");
    fs::write(&file, scene.to_string()).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_age-asset"))
        .arg("check")
        .arg(&file)
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{:?}", result);
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["shots"][1]["inspection"]["motion_fraction"], 0.0);
    assert_eq!(report["shots"][2]["coverage"], 0.0);
    assert!(report["shots"][2]["inspection"]["failures"]
        .to_string()
        .contains("no visible geometry"));
    for file in [
        "test.json",
        "a.png",
        "b.png",
        "c.png",
        "report.json",
        "report.html",
    ] {
        fs::remove_file(dir.join(file)).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}
