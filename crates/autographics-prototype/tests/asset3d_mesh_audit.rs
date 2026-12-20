use agp::asset3d::{
    mesh_audit::inspect,
    rig_glb::{bind_glb, figure_glb},
    templates::BodyPlan,
};
use serde_json::{json, Value};

const SEAM: [[f32; 3]; 6] = [
    [0., 0., 0.],
    [1., 0., 0.],
    [0., 1., 0.],
    [1., -0., 0.],
    [1., 1., 0.],
    [-0., 1., 0.],
];

struct Fixture {
    doc: Value,
    bin: Vec<u8>,
}

impl Fixture {
    fn new(points: &[[f32; 3]]) -> Self {
        let mut f = Self {
            doc: json!({
                "asset":{"version":"2.0"}, "buffers":[{}], "bufferViews":[], "accessors":[],
                "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
                "scene":0, "scenes":[{"nodes":[0]}], "nodes":[{"mesh":0}]
            }),
            bin: vec![],
        };
        f.rows("VEC3", 5126, points.len(), floats(points));
        for (name, func) in [("min", f32::min as fn(f32, f32) -> f32), ("max", f32::max)] {
            f.doc["accessors"][0][name] =
                json!([0usize, 1, 2].map(|k| points.iter().map(|p| p[k]).reduce(func).unwrap()));
        }
        f
    }

    fn rows(&mut self, ty: &str, component: u32, count: usize, bytes: Vec<u8>) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let views = self.doc["bufferViews"].as_array_mut().unwrap();
        let i = views.len();
        views.push(json!({"buffer":0,"byteOffset":self.bin.len(),"byteLength":bytes.len()}));
        self.bin.extend(bytes);
        self.doc["accessors"].as_array_mut().unwrap().push(json!({
            "type":ty,"componentType":component,"count":count,"bufferView":i
        }));
        i
    }

    fn indices(&mut self, triangles: &[[u8; 3]]) {
        let i = self.rows("SCALAR", 5121, triangles.len() * 3, triangles.concat());
        self.doc["meshes"][0]["primitives"][0]["indices"] = json!(i);
    }

    fn bytes(mut self) -> Vec<u8> {
        self.doc["buffers"][0]["byteLength"] = json!(self.bin.len());
        gltf::Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: serde_json::to_vec(&self.doc).unwrap().into(),
            bin: Some(self.bin.into()),
        }
        .to_vec()
        .unwrap()
    }
}

fn floats<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
    rows.iter()
        .flatten()
        .copied()
        .flat_map(f32::to_le_bytes)
        .collect()
}

#[test]
fn split_vertices_are_not_cracks_and_uv_mirrors_are_hints() {
    let mut f = Fixture::new(&SEAM);
    let uv = [[0., 0.], [1., 0.], [0., 1.], [0., 1.], [1., 0.], [0., 0.]];
    let i = f.rows("VEC2", 5126, 6, floats(&uv));
    f.doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = json!(i);
    let bytes = f.bytes();
    let original = bytes.clone();
    let result = inspect(&bytes).unwrap();
    assert_eq!(bytes, original);
    assert_eq!(result, inspect(&bytes).unwrap());
    assert_eq!(result["format"], "age.mesh-audit.v1");
    let p = &result["primitives"][0];
    assert_eq!(p["indexed"], false);
    assert_eq!(p["by_index"]["components"], 2);
    assert_eq!(p["by_index"]["boundary_edges"], 6);
    assert_eq!(p["by_position"]["vertices"], 4);
    assert_eq!(p["by_position"]["components"], 1);
    assert_eq!(p["by_position"]["boundary_edges"], 4);
    assert_eq!(p["uv"]["area"], 1.0);
    assert_eq!(p["uv"]["repeated_triangles"], 1);
    assert_eq!(p["uv"]["reuse_hint"], true);
    assert_eq!(p["weights"]["abnormal_vertices"], 0);
}

#[test]
fn uv_area_distinguishes_tiling_from_an_ordinary_chart() {
    for scale in [0., 1., 2.] {
        let mut f = Fixture::new(&SEAM);
        let uv = SEAM.map(|[x, y, _]| [x * scale, y]);
        let i = f.rows("VEC2", 5126, 6, floats(&uv));
        f.doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_1"] = json!(i);
        let result = inspect(&f.bytes()).unwrap();
        let stats = &result["primitives"][0]["uv"];
        assert_eq!(stats["set"], 1);
        assert_eq!(stats["area"], f64::from(scale));
        assert_eq!(
            stats["zero_area_triangles"],
            if scale == 0. { 2 } else { 0 }
        );
        assert_eq!(stats["repeated_triangles"], 0);
        assert_eq!(stats["reuse_hint"], scale > 1.);
    }
}

#[test]
fn coincident_faces_are_only_duplicates_after_grouping() {
    let mut split = SEAM;
    split[4] = split[0];
    let result = inspect(&Fixture::new(&split).bytes()).unwrap();
    let p = &result["primitives"][0];
    assert_eq!(p["by_index"]["duplicate_triangles"], 0);
    assert_eq!(p["by_position"]["duplicate_triangles"], 1);
    assert_eq!(p["by_position"]["boundary_edges"], 3);
    // Distinct surfaces separated by even a very small gap stay distinct.
    split[4][2] = 1e-12;
    let result = inspect(&Fixture::new(&split).bytes()).unwrap();
    assert_eq!(result["primitives"][0]["duplicate_triangles"], 0);
}

#[test]
fn duplicate_winding_and_degenerates_do_not_hide_nonmanifold_edges() {
    let mut f = Fixture::new(&[
        [0., 0., 0.],
        [1., 0., 0.],
        [0., 1., 0.],
        [0., -1., 0.],
        [0., 0., 1.],
        [0.5, 0., 0.],
        [9., 9., 9.],
    ]);
    f.indices(&[
        [0, 1, 2],
        [1, 0, 3],
        [0, 1, 4],
        [1, 0, 2],
        [1, 0, 5],
        [4, 4, 0],
    ]);
    let r = inspect(&f.bytes()).unwrap();
    let p = &r["primitives"][0];
    assert_eq!(p["triangles"], 6);
    assert_eq!(p["unused_vertices"], 1);
    assert_eq!(p["duplicate_triangles"], 1);
    assert_eq!(p["degenerate_triangles"], 2);
    assert_eq!(p["by_index"]["unique_triangles"], 3);
    assert_eq!(p["by_index"]["components"], 1);
    assert_eq!(p["by_index"]["edges"], 7);
    assert_eq!(p["by_index"]["boundary_edges"], 6);
    assert_eq!(p["by_index"]["non_manifold_edges"], 1);
    assert_eq!(p["uv"]["missing"], true);
}

#[test]
fn closed_primitives_remain_separate_and_instances_are_not_double_counted() {
    let mut f = Fixture::new(&[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
    f.indices(&[[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]);
    let first = f.doc["meshes"][0]["primitives"][0].clone();
    f.doc["meshes"][0]["primitives"] = json!([first, first]);
    f.doc["nodes"] = json!([{"mesh":0},{"mesh":0}]);
    f.doc["scenes"][0]["nodes"] = json!([0, 1]);
    let r = inspect(&f.bytes()).unwrap();
    assert_eq!(r["vertices"], 8);
    assert_eq!(r["triangles"], 8);
    assert_eq!(r["warnings"], json!(["missing_uv"]));
    assert_eq!(r["primitives"][1]["primitive"], 1);
    assert_eq!(r["primitives"][1]["by_position"]["boundary_edges"], 0);
}

#[test]
fn raw_weight_anomalies_survive_diagnosis_before_renderer_normalization() {
    let mut f = Fixture::new(&SEAM);
    f.doc["nodes"] = json!([{"mesh":0,"skin":0},{}]);
    f.doc["skins"] = json!([{"joints":[1]}]);
    let mut joints = vec![0; 24];
    joints[16] = 1;
    let j = f.rows("VEC4", 5121, 6, joints);
    let w = f.rows(
        "VEC4",
        5126,
        6,
        floats(&[
            [1., 0., 0., 0.],
            [0.; 4],
            [0.25, 0., 0., 0.],
            [-1., 2., 0., 0.],
            [1., 0., 0., 0.],
            [f32::NAN, 0., 0., 0.],
        ]),
    );
    f.doc["meshes"][0]["primitives"][0]["attributes"] =
        json!({"POSITION":0,"JOINTS_0":j,"WEIGHTS_0":w});
    let r = inspect(&f.bytes()).unwrap();
    let stats = &r["primitives"][0]["weights"];
    assert_eq!(stats["abnormal_vertices"], 5);
    assert_eq!(stats["invalid_joint_vertices"], 1);
    assert_eq!(stats["zero_sum_vertices"], 1);
    assert_eq!(stats["non_unit_vertices"], 2);
    assert_eq!(stats["out_of_range_vertices"], 1);
    assert_eq!(stats["non_finite_vertices"], 1);
}

#[test]
fn rejects_invalid_spans_external_data_and_aggregate_budget_overruns() {
    assert!(inspect(b"glTF").is_err());
    let mut f = Fixture::new(&SEAM);
    f.indices(&[[0, 1, 6]]);
    assert!(inspect(&f.bytes())
        .unwrap_err()
        .contains("mesh 0 primitive 0: triangle 0"));
    let mut f = Fixture::new(&SEAM);
    f.doc["bufferViews"][0]["byteOffset"] = json!(u64::MAX);
    assert!(inspect(&f.bytes()).is_err());
    let mut f = Fixture::new(&SEAM);
    f.doc["buffers"][0]["uri"] = json!("external.bin");
    assert!(inspect(&f.bytes()).is_err());
    let mut f = Fixture::new(&[[0.; 3]; 3003]);
    let p = f.doc["meshes"][0]["primitives"][0].clone();
    f.doc["meshes"][0]["primitives"] = Value::Array(vec![p; 334]);
    assert!(inspect(&f.bytes()).unwrap_err().contains("1M vertices"));
}

#[test]
fn age_figure_binding_leaves_geometry_and_uv_statistics_intact() {
    let plan = BodyPlan::Humanoid;
    let bytes = figure_glb(plan).unwrap();
    let bound = bind_glb(&bytes, plan, &Default::default()).unwrap();
    let original = inspect(&bytes).unwrap();
    let skinned = inspect(&bound).unwrap();
    let p = &skinned["primitives"][0];
    for field in ["by_index", "by_position", "uv", "vertices", "triangles"] {
        assert_eq!(p[field], original["primitives"][0][field]);
    }
    assert_eq!(p["weights"]["joint_limit"], 22);
    assert_eq!(p["weights"]["abnormal_vertices"], 0);
}
