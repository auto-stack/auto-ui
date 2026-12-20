use agp::{
    asset3d::{
        geometry::Geometry,
        mesh_audit,
        rig_glb::{bind_glb, figure_glb},
        templates::BodyPlan,
        topology::{lods, process_glb, simplify, Options},
    },
    assets::{encode_png_rgba, glb::VertexInfluence, MeshData},
};
use glam::Vec3;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn grid(n: u32) -> MeshData {
    let mut m = Geometry::Bevel {
        radius: 0.1,
        segments: 1,
    }
    .build()
    .unwrap()
    .meshes
    .remove(0);
    m.positions.clear();
    m.indices.clear();
    for y in 0..=n {
        for x in 0..=n {
            m.positions
                .push([x as f32 / n as f32, y as f32 / n as f32, 0.]);
            if x < n && y < n {
                let a = y * (n + 1) + x;
                let b = a + n + 1;
                m.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
    }
    attributes(&mut m);
    m
}

fn attributes(m: &mut MeshData) {
    m.normals = vec![[0., 0., 1.]; m.positions.len()];
    let visual = m.visual.as_mut().unwrap();
    visual.uv = m.positions.iter().map(|p| [p[0], p[1]]).collect();
    visual.vertex_colors = Some(vec![[1.; 4]; m.positions.len()]);
}

fn rigid(joint: u16) -> VertexInfluence {
    VertexInfluence {
        joints: [joint, 0, 0, 0],
        weights: [1., 0., 0., 0.],
    }
}

#[test]
fn high_contrast_painted_stripe_survives_skinned_lods() {
    let mut m = grid(16);
    let colors = m.visual.as_mut().unwrap().vertex_colors.as_mut().unwrap();
    for x in 0..17 {
        colors[8 * 17 + x] = [0., 0., 0., 1.];
    }
    let weights = vec![rigid(0); m.positions.len()];
    let level = lods(&m, Some(&weights), &[0.25]).unwrap().remove(0);
    assert!(level.indices.len() < m.indices.len());
    for i in 7 * 17..10 * 17 {
        assert!(level.source_vertices.contains(&i));
    }
}

#[test]
fn cleanup_preserves_split_normals_uv_color_and_joint_rows() {
    let mut original = grid(1);
    original
        .positions
        .extend([[0., -0., 0.], [0.5, 0., 0.], [9.; 3]]);
    original.indices = vec![0, 1, 3, 4, 3, 2, 3, 1, 0, 0, 1, 5, 1, 1, 2];
    attributes(&mut original);
    let clean = simplify(&original, None, Options::default()).unwrap();
    assert_eq!(clean.source_vertices, [0, 1, 2, 3]);
    assert_eq!(clean.indices, [0, 1, 3, 0, 3, 2]);
    assert_eq!(clean.report["welded_vertices"], 1);
    assert_eq!(clean.report["duplicate_triangles"], 1);
    assert_eq!(clean.report["degenerate_triangles"], 2);
    assert_eq!(clean.report["unused_vertices"], 1);
    for difference in 0..5 {
        let mut mesh = original.clone();
        let mut weights = vec![rigid(0); mesh.positions.len()];
        let v = mesh.visual.as_mut().unwrap();
        let mut options = Options::default();
        match difference {
            0 => options.weld = false,
            1 => mesh.normals[4] = [1., 0., 0.],
            2 => v.uv[4] = [0.25, 0.],
            3 => v.vertex_colors.as_mut().unwrap()[4][0] = 0.4,
            _ => weights[4] = rigid(3),
        }
        let out = simplify(&mesh, Some(&weights), options).unwrap();
        assert_eq!(out.source_vertices, [0, 1, 2, 3, 4]);
        assert_eq!(out.indices, [0, 1, 3, 4, 3, 2]);
    }
}

#[test]
fn progressive_levels_are_repeatable_oriented_and_keep_the_boundary() {
    let mesh = grid(20);
    let input = mesh.clone();
    let ratios = [1., 0.5, 0.22];
    let weights = vec![rigid(4); mesh.positions.len()];
    let levels = lods(&mesh, Some(&weights), &ratios).unwrap();
    let again = lods(&mesh, Some(&weights), &ratios).unwrap();
    assert_eq!(input, mesh);
    for (i, m) in levels.iter().enumerate() {
        assert_eq!(m.source_vertices, again[i].source_vertices);
        assert_eq!(m.indices, again[i].indices);
        assert_eq!(m.report, again[i].report);
        assert!(m.source_vertices.windows(2).all(|w| w[0] < w[1]));
        if i > 0 {
            let prev = &levels[i - 1];
            assert!(m
                .source_vertices
                .iter()
                .all(|v| prev.source_vertices.binary_search(v).is_ok()));
            assert!(m.indices.len() < prev.indices.len());
        }
        let mut area = 0.;
        let mut edges = BTreeMap::new();
        for t in m.indices.chunks_exact(3) {
            let ids = [t[0], t[1], t[2]].map(|v| m.source_vertices[v as usize] as usize);
            let [a, b, c] = ids.map(|v| Vec3::from_array(mesh.positions[v]));
            let signed = (b - a).cross(c - a).z;
            assert!(signed > 0.);
            area += 0.5 * signed;
            let [x, y, z] = ids;
            for (u, v) in [(x, y), (y, z), (z, x)] {
                *edges.entry((u.min(v), u.max(v))).or_insert(0) += 1;
            }
        }
        assert!((area - 1.).abs() < 1e-4);
        assert!(edges.values().all(|&count| count <= 2));
        assert_eq!(edges.values().filter(|&&count| count == 1).count(), 80);
    }
    assert!(levels[2].indices.len() <= mesh.indices.len() / 3);
}

#[test]
fn skin_discontinuity_and_open_edges_are_fixed() {
    let mesh = grid(2);
    let options = Options {
        ratio: 0.25,
        weld: true,
    };
    let free = simplify(&mesh, None, options).unwrap();
    assert_eq!(free.indices.len(), 18);
    assert!(!free.source_vertices.contains(&4));
    let mut skin = vec![rigid(0); 9];
    skin[4] = rigid(1);
    let locked = simplify(&mesh, Some(&skin), options).unwrap();
    assert_eq!(locked.indices, mesh.indices);
    assert_eq!(locked.report["stop"], "constraints");
}

#[test]
fn invalid_or_empty_results_fail_explicitly() {
    let mut m = grid(1);
    for ratios in [&[][..], &[0.], &[1.1], &[f32::NAN], &[0.5, 0.8], &[1.; 9]] {
        assert!(lods(&m, None, ratios).is_err());
    }
    assert!(simplify(&m, Some(&[rigid(0)]), Options::default()).is_err());
    let mut invalid = vec![rigid(0); 4];
    invalid[0].weights = [0.; 4];
    assert!(simplify(&m, Some(&invalid), Options::default()).is_err());
    m.indices = vec![0, 1, 999];
    assert!(simplify(&m, None, Options::default()).is_err());
    m.indices = vec![1, 1, 2];
    assert!(simplify(&m, None, Options::default()).is_err());
    m.indices = vec![0, 1, 2];
    m.positions[0][0] = f32::NAN;
    assert!(simplify(&m, None, Options::default()).is_err());
}

// Two primitives share interleaved rows. The fourth color byte is stride
// padding and there is an unreferenced trailing payload in the source BIN.
fn fixture(mutator: impl FnOnce(&mut Value)) -> (Vec<u8>, Vec<u8>) {
    let m = grid(8);
    let mut bin = vec![];
    for p in &m.positions {
        bin.extend(p.iter().chain(&p[..2]).flat_map(|x| x.to_le_bytes()));
        bin.extend([255, 127, 17, 0]);
    }
    let index_start = bin.len();
    bin.extend(m.indices.iter().flat_map(|&i| (i as u16).to_le_bytes()));
    let image_start = bin.len();
    let png = encode_png_rgba(1, 1, &[12, 125, 79, 255]).unwrap();
    bin.extend_from_slice(&png);
    bin.extend([0xab; 8192]);
    let primitive =
        json!({"attributes":{"POSITION":0,"TEXCOORD_0":1,"COLOR_0":2},"indices":3,"material":0});
    let mut raw = json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0,"translation":[1,2,3]}],
        "meshes":[{"name":"grid","primitives":[primitive,primitive],"extras":{"author":"test","age_binding_v1":{}}}],
        "buffers":[{"byteLength":bin.len()}],
        "bufferViews":[
            {"buffer":0,"byteLength":index_start,"byteStride":24},
            {"buffer":0,"byteOffset":index_start,"byteLength":image_start-index_start},
            {"buffer":0,"byteOffset":image_start,"byteLength":png.len()}
        ],
        "accessors":[
            {"bufferView":0,"type":"VEC3","componentType":5126,"min":[0,0,0],"max":[1,1,0],"count":81},
            {"bufferView":0,"byteOffset":12,"type":"VEC2","componentType":5126,"count":81},
            {"bufferView":0,"byteOffset":20,"type":"VEC3","componentType":5121,"normalized":true,"count":81},
            {"bufferView":1,"type":"SCALAR","componentType":5123,"count":384}
        ],
        "images":[{"mimeType":"image/png","bufferView":2}],"textures":[{"source":0}],
        "materials":[{"name":"A","pbrMetallicRoughness":{"baseColorTexture":{"index":0}}},{"name":"B","doubleSided":true}]
    });
    raw["meshes"][0]["primitives"][1]["material"] = json!(1);
    mutator(&mut raw);
    let bytes = gltf::Glb {
        header: gltf::binary::Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: serde_json::to_vec(&raw).unwrap().into(),
        bin: Some(bin.into()),
    }
    .to_vec()
    .unwrap();
    (bytes, png)
}

#[test]
fn repack_preserves_transforms_interleaved_attributes_materials_and_png() {
    let (input, png) = fixture(|_| {});
    let opts = Options {
        ratio: 0.5,
        weld: true,
    };
    let (bytes, report) = process_glb(&input, opts).unwrap();
    assert_eq!(process_glb(&input, opts).unwrap().0, bytes);
    assert!(bytes.len() < input.len());
    assert_eq!(report["dropped_binding_hints"], json!([0]));
    let audit = mesh_audit::inspect(&bytes).unwrap();
    assert_eq!(audit["triangles"], report["output_triangles"]);
    assert!(audit["triangles"].as_u64().unwrap() < 256);
    let gltf = gltf::Gltf::from_slice(&bytes).unwrap();
    assert_eq!(gltf.accessors().len(), 4);
    assert_eq!(gltf.views().len(), 5);
    let bin = gltf.blob.as_ref().unwrap();
    let image = gltf.images().next().unwrap();
    let gltf::image::Source::View { view, .. } = image.source() else {
        panic!("lost PNG")
    };
    assert_eq!(
        &bin[view.offset()..view.offset() + view.length()],
        png.as_slice()
    );
    assert_eq!(
        gltf.nodes().next().unwrap().transform().decomposed().0,
        [1., 2., 3.]
    );
    for p in gltf.meshes().next().unwrap().primitives() {
        assert_eq!(p.material().name(), Some(["A", "B"][p.index()]));
        let reader = p.reader(|_| Some(bin.as_slice()));
        let xyz: Vec<_> = reader.read_positions().unwrap().collect();
        let uv: Vec<_> = reader.read_tex_coords(0).unwrap().into_f32().collect();
        let colors: Vec<_> = reader.read_colors(0).unwrap().into_rgb_u8().collect();
        assert_eq!(colors, vec![[255, 127, 17]; xyz.len()]);
        assert!(xyz.iter().zip(uv).all(|(p, u)| [p[0], p[1]] == u));
        assert!(reader
            .read_indices()
            .unwrap()
            .into_u32()
            .all(|i| (i as usize) < xyz.len()));
    }
}

#[test]
fn full_resolution_material_split_retains_one_region_for_both_primitives() {
    let (input, _) = fixture(|doc| {
        doc["nodes"][0]["translation"] = json!([0, 0, 0]);
        doc["accessors"][0]["max"][2] = json!(0.25);
        doc["meshes"][0]["extras"]["age_binding_v1"] = json!({
            "plan":"humanoid",
            "regions":[{"name":"patch","first":0,"count":81,"bones":["head"]}]
        });
    });
    // Lift one point to give the rest skeleton a nonzero depth.
    let mut container = gltf::Glb::from_slice(&input).unwrap();
    container.bin.as_mut().unwrap().to_mut()[8..12].copy_from_slice(&0.25_f32.to_le_bytes());
    let (bytes, report) = process_glb(&container.to_vec().unwrap(), Options::default()).unwrap();
    assert_eq!(report["dropped_binding_hints"], json!([]));
    let bound = bind_glb(&bytes, BodyPlan::Humanoid, &Default::default()).unwrap();
    let model = gltf::Gltf::from_slice(&bound).unwrap();
    let head = model
        .skins()
        .next()
        .unwrap()
        .joints()
        .position(|n| n.name() == Some("head"))
        .unwrap() as u16;
    let bin = model.blob.as_deref().unwrap();
    let mut positions = vec![];
    for p in model.meshes().next().unwrap().primitives() {
        positions.push(p.get(&gltf::Semantic::Positions).unwrap().index());
        let reader = p.reader(|_| Some(bin));
        let joints = reader.read_joints(0).unwrap().into_u16();
        assert!(joints.into_iter().all(|row| row[0] == head));
    }
    assert_eq!(positions.len(), 2);
    assert_eq!(positions[0], positions[1]);
}

#[test]
fn never_silently_drops_animation_or_external_data() {
    let static_bytes = figure_glb(BodyPlan::Humanoid).unwrap();
    let bound = bind_glb(&static_bytes, BodyPlan::Humanoid, &Default::default()).unwrap();
    assert!(process_glb(&bound, Options::default()).is_err());
    let (external, _) = fixture(|doc| doc["images"][0] = json!({"uri":"other.png"}));
    assert!(process_glb(&external, Options::default()).is_err());
    let (malformed, _) = fixture(|doc| doc["bufferViews"][0]["byteOffset"] = json!(u64::MAX));
    assert!(process_glb(&malformed, Options::default()).is_err());
    assert!(process_glb(&static_bytes[..32], Options::default()).is_err());
}
