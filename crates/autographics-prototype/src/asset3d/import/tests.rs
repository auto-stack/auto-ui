use super::*;
use crate::{
    asset3d::{
        rig_glb::{bind_glb, figure_glb},
        templates::BodyPlan,
    },
    assets::{encode_png_rgba, node_animation::deformation::DeformPhase},
};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("age_import_{name}_{}_{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        fs::write(self.0.join(name), data).unwrap();
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn static_and_skinned_glb_share_geometry_and_color_semantics() {
    let root = Project::new("skin");
    let original = figure_glb(BodyPlan::Humanoid).unwrap();
    let skinned = bind_glb(&original, BodyPlan::Humanoid, &Default::default()).unwrap();
    root.write("base.glb", original);
    root.write("walk.glb", skinned);
    let plain = load(&root.0, "base.glb").unwrap();
    let bound = load(&root.0, "walk.glb").unwrap();
    assert_eq!(plain.model.meshes, bound.model.meshes);
    let visual = plain.model.meshes[0].visual.as_ref().unwrap();
    assert!(visual
        .vertex_colors
        .as_ref()
        .unwrap()
        .iter()
        .any(|c| c[0] < 0.5));
    assert!(plain.animation.clips.is_empty());
    assert_eq!(bound.animation.clips[0].name, "walk");
    assert_eq!(bound.nodes[0].primitives, [0]);
    assert_eq!(bound.nodes.len(), bound.geometry.nodes.len());
    let pose = bound
        .animation
        .sample(
            DeformPhase {
                clip: Some(0),
                seconds: 0.27,
                looping: true,
            },
            None,
            0.,
        )
        .unwrap();
    assert_eq!(pose.joint_palette(&bound.geometry, 0).unwrap().len(), 22);
}

fn external(root: &Project) -> Value {
    fs::create_dir(root.0.join("models")).unwrap();
    let geometry: Vec<u8> = [0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 1.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    root.write("models/geo.bin", geometry);
    let poses: Vec<u8> = [
        0., 0., 0.1, 0., 0., 0.1, 0., 0., 0.1, 0., 1., 0., 0., 0., 2., 0., 0., 0., 1.,
    ]
    .into_iter()
    .flat_map(f32::to_le_bytes)
    .collect();
    root.write("models/poses.bin", poses);
    root.write("base color.png", encode_png_rgba(2, 2, &[255; 16]).unwrap());
    image::RgbImage::from_pixel(2, 2, image::Rgb([129, 128, 255]))
        .save(root.0.join("normal.jpg"))
        .unwrap();
    json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]},{"nodes":[2]}],
        "nodes":[{"children":[1]},{"name":"display","mesh":0},{"mesh":0}],
        "buffers":[{"uri":"geo.bin","byteLength":60},{"uri":"poses.bin","byteLength":76}],
        "bufferViews":[
            {"buffer":0,"byteLength":36},
            {"buffer":0,"byteOffset":36,"byteLength":24},
            {"buffer":1,"byteLength":36},
            {"buffer":1,"byteOffset":36,"byteLength":8},
            {"buffer":1,"byteOffset":44,"byteLength":24},
            {"buffer":1,"byteOffset":68,"byteLength":8}
        ],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"},
            {"bufferView":2,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0.1],"max":[0,0,0.1]},
            {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"},
            {"bufferView":5,"componentType":5126,"count":2,"type":"SCALAR"}
        ],
        "images":[{"uri":"../base%20color.png"},{"uri":"../normal.jpg"}],
        "textures":[{"source":0},{"source":1}],
        "materials":[{
            "normalTexture":{"index":1,"scale":0.6},"occlusionTexture":{"index":1},
            "pbrMetallicRoughness":{"baseColorTexture":{"index":0},
                "baseColorFactor":[0.5,1,1,1],"metallicRoughnessTexture":{"index":1}}
        }],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},
            "material":0,"targets":[{"POSITION":2}]}],"weights":[0]}],
        "animations":[{"samplers":[{"input":3,"output":4},{"input":3,"output":5}],
            "channels":[{"sampler":0,"target":{"node":0,"path":"translation"}},
                        {"sampler":1,"target":{"node":1,"path":"weights"}}]}]
    })
}

#[test]
fn closeup_skin_preserves_legacy_material_and_requires_explicit_dielectric_mask() {
    let root = Project::new("skin_closeup");
    let mut doc = external(&root);
    let path = "models/skin.gltf";
    let import = |doc: &Value| {
        root.write(path, serde_json::to_vec(doc).unwrap());
        load(&root.0, path)
    };
    doc["materials"][0]["extras"] = json!({"age_skin_scatter":true});
    let original = import(&doc).unwrap();
    assert_eq!(original.skin_scatter, vec![true]);
    assert_eq!(original.surface, vec![(false, false, false)]);

    doc["materials"][0]["extras"]["age_skin_closeup_v1"] = json!(true);
    assert!(import(&doc).unwrap_err().contains("dielectric"));
    doc["materials"][0]["pbrMetallicRoughness"]["metallicFactor"] = json!(0.);
    let opted = import(&doc).unwrap();
    assert_eq!(opted.surface, vec![(false, false, true)]);
    assert_eq!(opted.eye_optics, vec![false]);
    doc["materials"][0]["extras"]["age_eye_optics_v1"] = json!(true);
    assert_eq!(import(&doc).unwrap().eye_optics, vec![true]);
    doc["materials"][0]["extras"]["age_skin_closeup_v1"] = json!(false);
    assert!(import(&doc).unwrap_err().contains("requires age_skin_closeup_v1"));
    doc["materials"][0]["extras"]["age_skin_closeup_v1"] = json!(true);
    doc["materials"][0]["extras"]["age_eye_optics_v1"] = json!(1);
    assert!(import(&doc).unwrap_err().contains("boolean age_eye_optics_v1"));
    doc["materials"][0]["extras"]["age_eye_optics_v1"] = json!(false);
    assert_eq!(opted.dermis, vec![false]);
    doc["materials"][0]["extras"]["age_dermis_v1"] = json!(true);
    assert_eq!(import(&doc).unwrap().dermis, vec![true]);
    assert_eq!(opted.cornea_v2, vec![false]);
    doc["materials"][0]["extras"]["age_cornea_v2"] = json!(true);
    assert!(import(&doc).unwrap_err().contains("age_cornea_v2 requires"));
    doc["materials"][0]["extras"]["age_eye_optics_v1"] = json!(true);
    assert_eq!(import(&doc).unwrap().cornea_v2, vec![true]);
    doc["materials"][0]["extras"]["age_dermis_v1"] = json!(false);
    assert!(import(&doc).unwrap_err().contains("age_cornea_v2 requires"));
    doc["materials"][0]["extras"]["age_dermis_v1"] = json!(true);
    doc["materials"][0]["extras"]["age_cornea_v2"] = json!(1);
    assert!(import(&doc).unwrap_err().contains("boolean age_cornea_v2"));
    doc["materials"][0]["extras"]["age_cornea_v2"] = json!(false);
    doc["materials"][0]["extras"]["age_eye_optics_v1"] = json!(false);
    doc["materials"][0]["extras"]["age_skin_closeup_v1"] = json!(false);
    assert!(import(&doc).unwrap_err().contains("age_dermis_v1 requires"));
    doc["materials"][0]["extras"]["age_skin_closeup_v1"] = json!(true);
    doc["materials"][0]["extras"]["age_dermis_v1"] = json!(1);
    assert!(import(&doc).unwrap_err().contains("boolean age_dermis_v1"));
    doc["materials"][0]["extras"]["age_dermis_v1"] = json!(false);
    assert_eq!(opted.texture_bytes, original.texture_bytes);
    assert_eq!(opted.model.meshes[0].positions, original.model.meshes[0].positions);
    for flag in ["age_complexion_v1", "age_groom_v1"] {
        doc["materials"][0]["extras"][flag] = json!(true);
        assert!(import(&doc).unwrap_err().contains("portrait atlas"));
        doc["materials"][0]["extras"][flag] = json!(false);
    }
    doc["materials"][0]["extras"]["age_skin_closeup_v1"] = json!(1);
    assert!(import(&doc).unwrap_err().contains("boolean"));
    doc["materials"][0]["extras"]["age_skin_closeup_v1"] = json!(true);
    doc["materials"][0]["pbrMetallicRoughness"]
        .as_object_mut()
        .unwrap()
        .remove("metallicRoughnessTexture");
    assert!(import(&doc).unwrap_err().contains("dielectric"));
}

#[test]
fn external_images_buffers_and_morphs_preserve_source_indices() {
    let root = Project::new("external");
    let doc = external(&root);
    let path = "models/external.gltf";
    root.write(path, serde_json::to_vec(&doc).unwrap());
    let data = load(&root.0, path).unwrap();
    assert_eq!(data.dependencies.len(), 5);
    assert_eq!(data.texture_bytes, 40); // Two images, each with 2x2 and 1x1 levels.
    assert_eq!(data.nodes[1].parent, Some(0));
    assert_eq!(data.nodes[1].primitives, [0]);
    assert!(data.nodes[2].primitives.is_empty());
    let mesh = &data.model.meshes[0];
    let visual = mesh.visual.as_ref().unwrap();
    assert_eq!(mesh.material.name, "material_0");
    assert_eq!(mesh.material.base_color[0], 0.5);
    assert_eq!(visual.vertex_colors.as_ref().unwrap()[0], [1.; 4]);
    assert_eq!(visual.normal_scale, 0.6);
    assert_eq!(visual.uv[1], [1., 0.]);
    assert_eq!(mesh.normals[0], [0., 0., 1.]);
    assert!(data.maps[0].albedo.as_ref().unwrap().srgb);
    assert!(!data.maps[0].normal.as_ref().unwrap().srgb);
    assert!(data.maps[0].ao_in_roughness_r);
    assert_eq!(data.animation.clips[0].name, "animation_0");
    let pose = data
        .animation
        .sample(
            DeformPhase {
                clip: Some(0),
                seconds: 0.5,
                looping: false,
            },
            None,
            0.,
        )
        .unwrap();
    assert_eq!(pose.worlds[1].w_axis.x, 1.);
    assert_eq!(pose.morph_weights[1], [0.5]);
    root.write("base color.png", encode_png_rgba(2, 2, &[50; 16]).unwrap());
    assert_ne!(
        data.model.source_sha256,
        load(&root.0, path).unwrap().model.source_sha256
    );
}

#[test]
fn paths_and_spans_stay_inside_their_original_scope() {
    let root = Project::new("paths");
    let path = "models/invalid.gltf";
    let mut doc = external(&root);
    for bad in [
        "https://invalid/geo.bin",
        "/geo.bin",
        "%2e%2e/../geo.bin",
        "D:/geo.bin",
        "data:geo.bin",
    ] {
        doc["buffers"][0]["uri"] = json!(bad);
        root.write(path, serde_json::to_vec(&doc).unwrap());
        assert!(load(&root.0, path).is_err());
    }
    doc["buffers"][0]["uri"] = json!("geo.bin");
    doc["bufferViews"][1]["byteLength"] = json!(28);
    root.write(path, serde_json::to_vec(&doc).unwrap());
    assert!(load(&root.0, path).unwrap_err().contains("source buffer"));
    assert!(load(&root.0, "../model.glb").is_err());
}
