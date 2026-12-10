use glam::{Mat4, Vec3};
use serde_json::{json, Value};

pub fn pack_glb(document: &Value, bin: &[u8]) -> Vec<u8> {
    let mut json = serde_json::to_vec(document).unwrap();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut bin = bin.to_vec();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut result = Vec::new();
    result.extend_from_slice(b"glTF");
    result.extend_from_slice(&2u32.to_le_bytes());
    result.extend_from_slice(&((28 + json.len() + bin.len()) as u32).to_le_bytes());
    result.extend_from_slice(&(json.len() as u32).to_le_bytes());
    result.extend_from_slice(b"JSON");
    result.extend_from_slice(&json);
    result.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    result.extend_from_slice(b"BIN\0");
    result.extend_from_slice(&bin);
    result
}

pub fn two_joint_fixture() -> (Value, Vec<u8>, usize) {
    let mut bin = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut store = |bytes: Vec<u8>, shape: &str, component: u32, count: usize| {
        bin.resize(bin.len().next_multiple_of(4), 0);
        let offset = bin.len();
        views.push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": bytes.len() }));
        bin.extend(bytes);
        let index = accessors.len();
        accessors.push(json!({ "bufferView": index, "type": shape, "componentType": component, "count": count }));
        (index, offset)
    };
    let floats = |values: &[f32]| {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>()
    };
    let (positions, _) = store(
        floats(&[-0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.8, 0.0]),
        "VEC3",
        5126,
        3,
    );
    let (normals, _) = store(floats(&[0.0, 0.0, 1.0].repeat(3)), "VEC3", 5126, 3);
    let (joints, joints_offset) = store([0, 1, 0, 0].repeat(3), "VEC4", 5121, 3);
    let (weights, _) = store(
        floats(&[0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 3.0, 1.0, 0.0, 0.0]),
        "VEC4",
        5126,
        3,
    );
    let (indices, _) = store(
        [0u16, 1, 2]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect(),
        "SCALAR",
        5123,
        3,
    );
    let (morph_positions, _) = store(
        floats(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.6, 0.0]),
        "VEC3",
        5126,
        3,
    );
    let (morph_normals, _) = store(floats(&[0.0, 0.25, 0.0].repeat(3)), "VEC3", 5126, 3);
    let inverse = [
        Mat4::IDENTITY.to_cols_array(),
        Mat4::from_translation(Vec3::NEG_Y * 0.25).to_cols_array(),
    ]
    .concat();
    let (bind, _) = store(floats(&inverse), "MAT4", 5126, 2);
    let (times, _) = store(floats(&[0.0, 1.0]), "SCALAR", 5126, 2);
    let (idle, _) = store(floats(&[0.0, 0.25, 0.0, 0.0, 0.25, 0.0]), "VEC3", 5126, 2);
    let (reach, _) = store(floats(&[0.0, 0.25, 0.0, 1.0, 0.25, 0.0]), "VEC3", 5126, 2);
    let (morph_curve, _) = store(floats(&[0.1, 1.0]), "SCALAR", 5126, 2);
    accessors[positions]["min"] = json!([-0.5, 0.0, 0.0]);
    accessors[positions]["max"] = json!([0.5, 0.8, 0.0]);
    accessors[morph_positions]["min"] = json!([0.0, 0.0, 0.0]);
    accessors[morph_positions]["max"] = json!([0.0, 0.6, 0.0]);
    accessors[times]["min"] = json!([0.0]);
    accessors[times]["max"] = json!([1.0]);
    let document = json!({
        "asset": { "version": "2.0", "generator": "AGE PLAN-177 test fixture" },
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": views,
        "accessors": accessors,
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            { "name": "Surface", "mesh": 0, "skin": 0, "weights": [0.1] },
            { "name": "Root joint", "children": [2] },
            { "name": "Tip joint", "translation": [0.0, 0.25, 0.0] }
        ],
        "meshes": [{
            "weights": [0.0],
            "primitives": [{
                "attributes": { "POSITION": positions, "NORMAL": normals, "JOINTS_0": joints, "WEIGHTS_0": weights },
                "indices": indices,
                "targets": [{ "POSITION": morph_positions, "NORMAL": morph_normals }]
            }]
        }],
        "skins": [{ "joints": [1, 2], "skeleton": 1, "inverseBindMatrices": bind }],
        "animations": [
            {
                "name": "Idle",
                "samplers": [{ "input": times, "output": idle }],
                "channels": [{ "sampler": 0, "target": { "node": 2, "path": "translation" } }]
            },
            {
                "name": "Reach",
                "samplers": [{ "input": times, "output": reach }, { "input": times, "output": morph_curve }],
                "channels": [
                    { "sampler": 0, "target": { "node": 2, "path": "translation" } },
                    { "sampler": 1, "target": { "node": 0, "path": "weights" } }
                ]
            }
        ]
    });
    (document, bin, joints_offset)
}
