use agp::{
    asset3d::{
        binding::auto_bind,
        figures, mesh_audit,
        retopo::{infer_landmarks, process_glb, Options},
        rig_glb::{bind_glb, figure_glb},
        templates::BodyPlan,
    },
    assets::encode_png_rgba,
};
use serde_json::{json, Value};

fn source(
    points: &[[f32; 3]],
    indices: &[u8],
    textured: bool,
    edit: impl FnOnce(&mut Value),
) -> Vec<u8> {
    let mut bin = vec![];
    let mut accessors = vec![];
    let mut views = vec![];
    let mut add = |component: u32, kind: &str, rows: usize, data: Vec<u8>| {
        bin.resize(bin.len().next_multiple_of(4), 0);
        views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":data.len()}));
        bin.extend(data);
        accessors.push(
            json!({"bufferView":views.len()-1,"type":kind,"count":rows,"componentType":component}),
        );
    };
    let n = points.len();
    add(
        5126,
        "VEC3",
        n,
        points
            .iter()
            .flatten()
            .flat_map(|x| x.to_le_bytes())
            .collect(),
    );
    add(5121, "SCALAR", indices.len(), indices.to_vec());
    let mut attrs = json!({"POSITION":0});
    if textured {
        add(
            5126,
            "VEC2",
            n,
            points
                .iter()
                .flat_map(|p| [p[0] * 0.5, p[1]])
                .flat_map(f32::to_le_bytes)
                .collect(),
        );
        add(
            5121,
            "VEC4",
            n,
            points
                .iter()
                .flat_map(|p| [(p[0] * 100.) as u8, (p[1] * 100.) as u8, 128, 255])
                .collect(),
        );
        attrs = json!({"POSITION":0,"TEXCOORD_0":2,"COLOR_0":3});
    }
    let mut lo = points[0];
    let mut hi = lo;
    for &p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    accessors[0]["min"] = json!(lo);
    accessors[0]["max"] = json!(hi);
    let mut doc = json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":attrs,"indices":1}]}]
    });
    if textured {
        let image = encode_png_rgba(1, 1, &[4, 86, 177, 255]).unwrap();
        bin.resize(bin.len().next_multiple_of(4), 0);
        doc["images"] = json!([{"bufferView":views.len(),"mimeType":"image/png"}]);
        views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":image.len()}));
        bin.extend(image);
        accessors[3]["normalized"] = json!(true);
        doc["textures"] = json!([{"source":0}]);
        doc["materials"] =
            json!([{"name":"test","pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}]);
        doc["meshes"][0]["primitives"][0]["material"] = json!(0);
    }
    doc["buffers"] = json!([{"byteLength":bin.len()}]);
    doc["bufferViews"] = Value::Array(views);
    doc["accessors"] = Value::Array(accessors);
    edit(&mut doc);
    gltf::Glb {
        header: gltf::binary::Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: serde_json::to_vec(&doc).unwrap().into(),
        bin: Some(bin.into()),
    }
    .to_vec()
    .unwrap()
}

const PATCH: [[f32; 3]; 5] = [
    [0., 0., 0.],
    [1., 0., 0.],
    [1., 1., 0.],
    [0., 1., 0.],
    [2., 0., 0.],
];
const INDICES: [u8; 9] = [0, 1, 2, 0, 2, 3, 1, 4, 2];

#[test]
fn convex_pair_and_leftover_triangle_retain_existing_uv_and_material() {
    let input = source(&PATCH, &INDICES, true, |_| {});
    let result = process_glb(&input, Options::default()).unwrap();
    assert_eq!(result.report["quads"], 1);
    assert_eq!(result.report["triangles"], 1);
    assert_eq!(result.report["uv_set"], 1);
    assert_eq!(result.report["charts"], 1);
    assert_eq!(result.landmarks, json!({}));
    let obj = std::str::from_utf8(&result.obj).unwrap();
    let mut counts: Vec<_> = obj
        .lines()
        .filter(|l| l.starts_with("f "))
        .map(|l| l.split_whitespace().count() - 1)
        .collect();
    counts.sort_unstable();
    assert_eq!(counts, [3, 4]);
    let model = gltf::Gltf::from_slice(&result.glb).unwrap();
    let p = model.meshes().next().unwrap().primitives().next().unwrap();
    assert_eq!(p.material().name(), Some("test"));
    let bin = model.blob.as_deref().unwrap();
    let gltf::image::Source::View { view, .. } = model.images().next().unwrap().source() else {
        panic!("image not embedded")
    };
    assert_eq!(
        &bin[view.offset()..view.offset() + view.length()],
        encode_png_rgba(1, 1, &[4, 86, 177, 255])
            .unwrap()
            .as_slice()
    );
    let r = p.reader(|_| Some(bin));
    for (v, t) in r
        .read_positions()
        .unwrap()
        .zip(r.read_tex_coords(0).unwrap().into_f32())
    {
        assert_eq!(t, [0.5 * v[0], v[1]]);
    }
    assert!(r.read_tex_coords(1).is_some());
    assert_eq!(
        result.glb,
        process_glb(&input, Options::default()).unwrap().glb
    );
}

#[test]
fn full_quad_split_is_conforming_and_interpolates_colors_uvs_and_normals() {
    let input = source(&PATCH, &INDICES, true, |_| {});
    let result = process_glb(
        &input,
        Options {
            all_quads: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(result.report["quads"], 7);
    assert_eq!(result.report["triangles"], 0);
    assert_eq!(result.report["output_triangles"], 14);
    let text = std::str::from_utf8(&result.obj).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("v ")).count(), 13);
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with("f ") && l.split_whitespace().count() == 5)
            .count(),
        7
    );
    let report = mesh_audit::inspect(&result.glb).unwrap();
    let shape = &report["primitives"][0]["by_position"];
    assert_eq!(shape["boundary_edges"], 10);
    assert_eq!(shape["non_manifold_edges"], 0);
    let model = gltf::Gltf::from_slice(&result.glb).unwrap();
    let p = model.meshes().next().unwrap().primitives().next().unwrap();
    let r = p.reader(|_| model.blob.as_deref());
    let colors = r.read_colors(0).unwrap().into_rgba_u8();
    let uv = r.read_tex_coords(0).unwrap().into_f32();
    for ((v, c), t) in r.read_positions().unwrap().zip(colors).zip(uv) {
        assert_eq!(
            c,
            [
                (100. * v[0]).round() as u8,
                (100. * v[1]).round() as u8,
                128,
                255
            ]
        );
        assert_eq!(t, [0.5 * v[0], v[1]]);
    }
    assert!(r.read_normals().unwrap().all(|n| n == [0., 0., 1.]));
    let indices = r.read_indices().unwrap().into_u32().collect::<Vec<_>>();
    assert!(indices
        .chunks_exact(6)
        .all(|q| q[0] == q[3] && q[2] == q[4]));
}

#[test]
fn disjoint_shells_get_separate_chart_rectangles_with_two_gutters() {
    let mut points = PATCH[..4].to_vec();
    points.extend(PATCH[..4].iter().map(|p| [p[0], p[1], 1.]));
    let input = source(
        &points,
        &[0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        false,
        |_| {},
    );
    let opts = Options {
        padding: 0.014,
        all_quads: true,
    };
    let result = process_glb(&input, opts).unwrap();
    assert_eq!(result.report["uv_set"], 0);
    assert_eq!(result.report["charts"], 2);
    assert_eq!(result.report["subdivided"], false);
    let model = gltf::Gltf::from_slice(&result.glb).unwrap();
    let p = model.meshes().next().unwrap().primitives().next().unwrap();
    let r = p.reader(|_| model.blob.as_deref());
    let (mut lo, mut hi) = ([[1f32; 2]; 2], [[0f32; 2]; 2]);
    for (p, uv) in r
        .read_positions()
        .unwrap()
        .zip(r.read_tex_coords(0).unwrap().into_f32())
    {
        let i = p[2] as usize;
        for k in 0..2 {
            assert!(uv[k] >= opts.padding - 1e-6 && uv[k] <= 1. - opts.padding + 1e-6);
            lo[i][k] = lo[i][k].min(uv[k]);
            hi[i][k] = hi[i][k].max(uv[k]);
        }
    }
    assert!(
        (0..2).any(|k| (lo[1][k] - hi[0][k]).max(lo[0][k] - hi[1][k]) >= 2. * opts.padding - 1e-6)
    );
}

#[test]
fn humanoid_sections_follow_arm_height_and_output_bindable_landmarks() {
    let mut human = figures::build(BodyPlan::Humanoid).unwrap().meshes.remove(0);
    let (base, report) = infer_landmarks(&human.positions).unwrap();
    assert_eq!(report["supported"], true);
    assert_eq!(base.as_object().unwrap().len(), 22);
    let marks = serde_json::from_value(base.clone()).unwrap();
    auto_bind(BodyPlan::Humanoid, &human.positions, &human.indices, &marks).unwrap();
    for p in &mut human.positions {
        if p[0].abs() > 0.35 {
            p[1] += 0.04;
        }
    }
    let (edited, _) = infer_landmarks(&human.positions).unwrap();
    let wrist = |v: &Value| v["left_hand"][1].as_f64().unwrap();
    assert!((wrist(&edited) - wrist(&base) - 0.04).abs() < 0.001);
    for plan in [BodyPlan::Vehicle, BodyPlan::Quadruped] {
        let model = figures::build(plan).unwrap();
        let (map, summary) = infer_landmarks(&model.meshes[0].positions).unwrap();
        assert_eq!(map, json!({}));
        assert_eq!(summary["supported"], false);
    }
}

#[test]
fn rejected_conflicts_and_budget_failures_are_explicit() {
    let input = source(&PATCH, &INDICES, true, |raw| {
        raw["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"] = json!(1);
    });
    assert!(process_glb(&input, Options::default())
        .unwrap_err()
        .contains("TEXCOORD_1"));
    let model = figure_glb(BodyPlan::Humanoid).unwrap();
    let actor = bind_glb(&model, BodyPlan::Humanoid, &Default::default()).unwrap();
    assert!(process_glb(&actor, Options::default()).is_err());
    for padding in [0., 0.06, f32::NAN] {
        assert!(process_glb(
            &model,
            Options {
                all_quads: false,
                padding
            }
        )
        .is_err());
    }
    assert!(process_glb(&model[..25], Options::default()).is_err());
    assert!(infer_landmarks(&[[f32::INFINITY; 3]]).is_err());
}
