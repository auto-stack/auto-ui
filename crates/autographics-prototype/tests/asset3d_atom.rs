use agp::asset3d::{atom, world::World, CompiledScene};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

fn example(s: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(s)
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "age-at-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if self.0.canonicalize().ok().as_ref() == Some(&self.0)
            && self.0.parent() == std::env::temp_dir().canonicalize().ok().as_deref()
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn native_atom_and_json5_and_json_build_the_same_runtime_asset() {
    let at = br#"recipe {
        version: 1
        seed: 4294967295
        mesh(tile) { kind: box }
        material(sky) { color: [0.25, 1, 1] }
        root { mesh: tile material: sky }
        shot(hero) { eye: [0, 1, 3] target: [0, 0, 0] }
    }"#;
    // The common, unextended syntax is also a native static Auto document.
    let native = std::str::from_utf8(at).unwrap().replace("4294967295", "18");
    assert!(auto_atom::AtomParser::parse(&native).unwrap().is_node());
    let json5 = br#"{version:1, seed:0xFFFFFFFF, // keep all 32 bits
      meshes:{tile:{kind:'box'}},materials:{sky:{color:[.25,1,1,]}},
      root:[{mesh:'tile',material:'sky'}],
      shots:[{name:'hero',eye:[+0,+1,3],target:[0,0,0]}],}"#;
    let expected = json!({"version":1,"seed":u32::MAX,"meshes":{"tile":{"kind":"box"}},
        "materials":{"sky":{"color":[0.25,1,1]}},"root":[{"mesh":"tile","material":"sky"}],
        "shots":[{"name":"hero","eye":[0,1,3],"target":[0,0,0]}]});
    let json = serde_json::to_vec(&expected).unwrap();
    let reference = CompiledScene::from_slice(&json).unwrap();
    let temp = Temp::new();
    for (ext, bytes) in [
        ("at", at.as_slice()),
        ("atom", at.as_slice()),
        ("json5", json5.as_slice()),
        ("json", json.as_slice()),
    ] {
        let file = temp.0.join(format!("tile.age3d.{ext}"));
        fs::write(&file, bytes).unwrap();
        assert_eq!(atom::decode(&file, bytes).unwrap(), expected);
        assert_eq!(
            CompiledScene::load(&file).unwrap().packed(),
            reference.packed()
        );
        assert_eq!(
            CompiledScene::from_slice(bytes).unwrap().packed(),
            reference.packed()
        );
    }
    assert!(atom::decode(Path::new("x.json"), json5).is_err());
}

#[test]
fn world_nodes_preserve_repeated_entities_and_sockets() {
    let text = r#"world {
       version:1
       entity(leader) {asset("a.glb") { type:model } clip:walk}
       entity(peer) {
         asset:"x.age3d.at"
         attach(leader) {bone: hand}
         retarget(leader) {bones: {hinge: forearm}}
       }
       environment { light { position:[1, 2, 3] } }
       shot(face) {eye:[0,1,5] target:[0,0,0] subjects:[leader,peer]}
    }"#;
    let doc = atom::parse(text.as_bytes()).unwrap();
    assert_eq!(
        doc["entities"][0]["asset"],
        json!({"type":"model","source":"a.glb"})
    );
    assert_eq!(doc["entities"][1]["attach"]["entity"], "leader");
    assert_eq!(doc["entities"][1]["asset"]["source"], "x.age3d.at");
    assert_eq!(
        doc["environment"]["lights"][0]["position"],
        json!([1, 2, 3])
    );
    let emitted = atom::encode(&doc).unwrap();
    assert_eq!(atom::parse(emitted.as_bytes()).unwrap(), doc);
}

#[test]
fn shipped_examples_roundtrip_at_field_and_packed_levels() {
    for plan in [
        "humanoid",
        "vehicle",
        "quadruped",
        "crew",
        "beacon",
        "station",
    ] {
        let p = example(&format!("asset3d/{plan}.age3d.json"));
        let reference = CompiledScene::load(&p).unwrap();
        let packed: Value = serde_json::from_slice(reference.packed()).unwrap();
        let source = atom::encode(&packed).unwrap();
        assert_eq!(
            CompiledScene::from_slice(source.as_bytes())
                .unwrap()
                .packed(),
            reference.packed(),
            "{plan}"
        );
    }
    for name in ["scout", "lamp"] {
        let json =
            CompiledScene::load(example(&format!("relay/assets/{name}.age3d.json"))).unwrap();
        let at = CompiledScene::load(example(&format!("relay/assets/{name}.age3d.at"))).unwrap();
        assert_eq!(json.packed(), at.packed());
    }
}

#[test]
fn export_and_bundle_reload_mixed_world() {
    let dir = Temp::new();
    let a = World::load(example("relay/entities.age3d.json")).unwrap();
    let handwritten = World::load(example("relay/relay.age3d.at")).unwrap();
    let dest = dir.0.join("source");
    let entry = a.export_atom(&dest).unwrap();
    assert_eq!(entry, dest.join("entities.age3d.at"));
    let converted = World::load(entry).unwrap();
    let rebuilt = World::load(converted.bundle(dir.0.join("build")).unwrap()).unwrap();
    for other in [&handwritten, &converted, &rebuilt] {
        assert_eq!(a.stats().clips, other.stats().clips);
        assert_eq!(a.stats().joints, other.stats().joints);
        assert_eq!(a.stats().sources, other.stats().sources);
        assert_eq!(
            a.stats().scene.instanced_triangles,
            other.stats().scene.instanced_triangles
        );
    }
    assert_eq!(converted.stats().scene.sha256, rebuilt.stats().scene.sha256);
    assert!(dest.join("assets/deck.age3d.at").is_file());
    for f in ["crystal.gltf", "crystal.bin", "crystal.png", "charger.glb"] {
        assert_eq!(
            fs::read(dest.join("assets").join(f)).unwrap(),
            fs::read(example("relay/assets").join(f)).unwrap()
        );
    }
}

#[test]
fn sibling_libraries_mix_and_invalid_input_fails_closed() {
    assert!(CompiledScene::from_slice(b"null")
        .err()
        .unwrap()
        .contains("null"));
    assert!(CompiledScene::from_slice(br#"{"x":null}"#)
        .err()
        .unwrap()
        .contains("null"));
    let temp = Temp::new();
    let path = temp.0.join("shape.age3d.at");
    fs::write(
        temp.0.join("parts.atom"),
        "library { mesh(tile) { kind: box } }",
    )
    .unwrap();
    fs::write(
        temp.0.join("paint.json5"),
        "{materials:{ice:{color:[.1,1,1],},}}",
    )
    .unwrap();
    let input = r#"recipe {version:1 libraries:["parts.atom","paint.json5"]
        root {mesh:tile material:ice} shot(front){eye:[1,1,3] target:[0,0,0]}}"#;
    fs::write(&path, input).unwrap();
    assert_eq!(CompiledScene::load(&path).unwrap().stats().meshes, 1);
    fs::write(&path, input.replace("parts.atom", "../parts.atom")).unwrap();
    assert!(CompiledScene::load(&path).is_err());
    for bad in [
        "world {entity(a){id:b}}",
        "world {entities:[] entity(dupe){}}",
        "recipe {mesh(a){} mesh(a){} root{}}",
        "world {entity(a, b){}}",
        "recipe { version:1 version:2 root{} }",
        "{a:null}",
        "{a:NaN}",
        "world { run(){} }",
        "world { entity(x) { value:run() } }",
        "{a:1 /*",
        r#"{ "a":1, "\u0061": 2 }"#,
        "{let x=9}",
    ] {
        assert!(
            atom::parse(bad.as_bytes()).is_err(),
            "unexpected valid input: {bad}"
        );
    }
    let path = temp.0.join("entities.age3d.at");
    fs::write(&path, "{}").unwrap();
    assert_eq!(atom::find(&temp.0, "entities.age3d").unwrap(), path);
    fs::write(temp.0.join("entities.age3d.json"), "{}").unwrap();
    assert!(atom::find(&temp.0, "entities.age3d").is_err());
}
