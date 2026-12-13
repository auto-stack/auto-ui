//! Procedural environment meshes for the frozen squash scene (the sample
//! builds them from Godot primitive meshes in `Main.tscn`; T-06 needs the
//! same geometry, so it lives here, not in the probe).

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

use crate::assets::{ImageData, MaterialDef, MeshData, ModelData};
use crate::assets::textured::{MeshVisual, Sampling};
use glam::Vec3;
use sha2::{Digest, Sha256};

pub const MAX_PRIMITIVE_SEGMENTS: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProceduralError {
    Invalid(&'static str),
    Budget(&'static str),
}

impl std::fmt::Display for ProceduralError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(msg) => write!(out, "invalid procedural geometry: {msg}"),
            Self::Budget(msg) => write!(out, "procedural geometry budget exceeded: {msg}"),
        }
    }
}

impl std::error::Error for ProceduralError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PrimitiveKind {
    Box {
        width: f32,
        height: f32,
        depth: f32,
    },
    Sphere {
        radius: f32,
        width_segments: u32,
        height_segments: u32,
    },
    Cylinder {
        radius_top: f32,
        radius_bottom: f32,
        height: f32,
        radial_segments: u32,
    },
    Cone {
        radius: f32,
        height: f32,
        radial_segments: u32,
    },
    Capsule {
        radius: f32,
        length: f32,
        cap_segments: u32,
        radial_segments: u32,
    },
    Plane {
        width: f32,
        height: f32,
        width_segments: u32,
        height_segments: u32,
    },
    Torus {
        radius: f32,
        tube: f32,
        radial_segments: u32,
        tubular_segments: u32,
    },
}

impl PrimitiveKind {
    pub fn default_box() -> Self {
        Self::Box {
            width: 1.0,
            height: 1.0,
            depth: 1.0,
        }
    }
    pub fn default_sphere() -> Self {
        Self::Sphere {
            radius: 0.5,
            width_segments: 24,
            height_segments: 16,
        }
    }
    pub fn default_cylinder() -> Self {
        Self::Cylinder {
            radius_top: 0.5,
            radius_bottom: 0.5,
            height: 1.0,
            radial_segments: 24,
        }
    }
    pub fn default_cone() -> Self {
        Self::Cone {
            radius: 0.5,
            height: 1.0,
            radial_segments: 24,
        }
    }
    pub fn default_capsule() -> Self {
        Self::Capsule {
            radius: 0.25,
            length: 0.5,
            cap_segments: 8,
            radial_segments: 24,
        }
    }
    pub fn default_plane() -> Self {
        Self::Plane {
            width: 1.0,
            height: 1.0,
            width_segments: 1,
            height_segments: 1,
        }
    }
    pub fn default_torus() -> Self {
        Self::Torus {
            radius: 0.5,
            tube: 0.2,
            radial_segments: 16,
            tubular_segments: 24,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrimitiveSpec {
    pub kind: PrimitiveKind,
    pub color: [f32; 3],
    pub image: Option<Arc<ImageData>>,
    pub double_sided: bool,
}

impl PrimitiveSpec {
    pub fn new(kind: PrimitiveKind) -> Self {
        Self {
            kind,
            color: [1.0, 1.0, 1.0],
            image: None,
            double_sided: false,
        }
    }
}

fn white_material(name: &str) -> MaterialDef {
    MaterialDef {
        name: name.to_string(),
        base_color: [1.0, 1.0, 1.0, 1.0],
        metallic: 0.0,
        roughness: 0.5,
    }
}

/// Ground box top: 60×60 quad at y=0 (Main.tscn lines 48–57: BoxMesh
/// 60×2×60 with top at y=0; the visible surface is the top face).
pub fn ground_mesh() -> MeshData {
    let h = 30.0f32;
    let positions = vec![[-h, 0.0, -h], [h, 0.0, -h], [h, 0.0, h], [-h, 0.0, h]];
    let normals = vec![[0.0, 1.0, 0.0]; 4];
    MeshData {
        visual: None,
        name: "ground#0".into(),
        positions,
        normals,
        indices: vec![0, 2, 1, 0, 3, 2],
        material: white_material("ground"),
    }
}

/// Decorative cylinder: `Main.tscn` lines 32–35, 108–126 — CylinderMesh with
/// `radial_segments = 24`, `rings = 1`, default radius 1 / height 2, albedo
/// (0.635294, 0.211765, 0.0235294). World positions (parent Cylinders at
/// (8,0,0) + child offsets): (14,1,−15), (−13,1,−15), (−13,1,16), (14,1,16).
pub const CYLINDER_ALBEDO: [f32; 3] = [0.635294, 0.211765, 0.0235294];
pub const CYLINDER_POSITIONS: [[f32; 3]; 4] = [
    [14.0, 1.0, -15.0],
    [-13.0, 1.0, -15.0],
    [-13.0, 1.0, 16.0],
    [14.0, 1.0, 16.0],
];

pub fn cylinder_mesh() -> MeshData {
    const SEGMENTS: usize = 24;
    let radius = 1.0f32;
    let half_h = 1.0f32; // height 2, centered
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();

    // Side surface: two vertices per segment (bottom, top).
    for i in 0..=SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        let n = [c, 0.0, s];
        positions.push([c * radius, -half_h, s * radius]);
        normals.push(n);
        positions.push([c * radius, half_h, s * radius]);
        normals.push(n);
    }
    for i in 0..SEGMENTS {
        let b = (i * 2) as u32;
        indices.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
    }
    // Top and bottom caps (fans), flat normals.
    let top_center = positions.len() as u32;
    positions.push([0.0, half_h, 0.0]);
    normals.push([0.0, 1.0, 0.0]);
    for i in 0..=SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        positions.push([c * radius, half_h, s * radius]);
        normals.push([0.0, 1.0, 0.0]);
    }
    for i in 0..SEGMENTS {
        indices.extend_from_slice(&[
            top_center,
            top_center + 1 + i as u32 + 1,
            top_center + 1 + i as u32,
        ]);
    }
    let bottom_center = positions.len() as u32;
    positions.push([0.0, -half_h, 0.0]);
    normals.push([0.0, -1.0, 0.0]);
    for i in 0..=SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        positions.push([c * radius, -half_h, s * radius]);
        normals.push([0.0, -1.0, 0.0]);
    }
    for i in 0..SEGMENTS {
        indices.extend_from_slice(&[
            bottom_center,
            bottom_center + 1 + i as u32,
            bottom_center + 1 + i as u32 + 1,
        ]);
    }

    MeshData {
        visual: None,
        name: "cylinder#0".into(),
        positions,
        normals,
        indices,
        material: MaterialDef {
            name: "cylinder".into(),
            base_color: [
                CYLINDER_ALBEDO[0],
                CYLINDER_ALBEDO[1],
                CYLINDER_ALBEDO[2],
                1.0,
            ],
            metallic: 0.0,
            roughness: 0.5,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cylinder_has_24_segments_and_caps() {
        let m = cylinder_mesh();
        // sides: 25 rings × 2 verts + caps: 2 centers + 2×25 rim = 100 verts
        assert_eq!(m.positions.len(), 25 * 2 + 2 + 2 * 25);
        // side quads: 24×2 triangles; caps: 24×2 triangles
        assert_eq!(m.indices.len(), (24 * 2 + 24 * 2) * 3);
        assert!(m.indices.iter().all(|i| (*i as usize) < m.positions.len()));
        // height 2 centered
        let min_y = m.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let max_y = m.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert_eq!((min_y, max_y), (-1.0, 1.0));
    }

    #[test]
    fn all_seven_primitives_have_valid_ccw_normals_and_uv0() {
        let specs = [
            PrimitiveSpec::new(PrimitiveKind::default_box()),
            PrimitiveSpec::new(PrimitiveKind::default_sphere()),
            PrimitiveSpec::new(PrimitiveKind::default_cylinder()),
            PrimitiveSpec::new(PrimitiveKind::default_cone()),
            PrimitiveSpec::new(PrimitiveKind::default_capsule()),
            PrimitiveSpec::new(PrimitiveKind::default_plane()),
            PrimitiveSpec::new(PrimitiveKind::default_torus()),
        ];
        for spec in specs {
            let model = generate_primitive(&spec).expect("valid default primitive");
            assert_eq!(model.meshes.len(), 1);
            let mesh = &model.meshes[0];
            assert!(!mesh.positions.is_empty());
            assert_eq!(mesh.positions.len(), mesh.normals.len());
            assert_eq!(mesh.indices.len() % 3, 0);
            let visual = mesh.visual.as_ref().expect("uv0 visual");
            assert_eq!(visual.uv.len(), mesh.positions.len());
            for n in &mesh.normals {
                let len = Vec3::from_array(*n).length();
                assert!((len - 1.0).abs() < 1e-4, "non-unit normal in {:?}: {n:?}", spec.kind);
            }
            for uv in &visual.uv {
                assert!(uv[0].is_finite() && uv[1].is_finite());
                assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
            }
            for tri in mesh.indices.chunks_exact(3) {
                let p0 = Vec3::from_array(mesh.positions[tri[0] as usize]);
                let p1 = Vec3::from_array(mesh.positions[tri[1] as usize]);
                let p2 = Vec3::from_array(mesh.positions[tri[2] as usize]);
                let face_n = (p1 - p0).cross(p2 - p0);
                assert!(face_n.length() > 1e-8, "degenerate tri in {:?}", spec.kind);
                let avg_n = (Vec3::from_array(mesh.normals[tri[0] as usize])
                    + Vec3::from_array(mesh.normals[tri[1] as usize])
                    + Vec3::from_array(mesh.normals[tri[2] as usize]))
                .normalize();
                assert!(
                    face_n.normalize().dot(avg_n) > 0.5,
                    "inverted winding in {:?}: face_n={face_n:?}, avg_n={avg_n:?}",
                    spec.kind
                );
            }
        }
    }

    #[test]
    fn primitive_validation_rejects_invalid_and_over_budget() {
        assert!(matches!(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Box {
                width: 0.0,
                height: 1.0,
                depth: 1.0
            })),
            Err(ProceduralError::Invalid(_))
        ));
        assert!(matches!(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
                radius: f32::NAN,
                width_segments: 16,
                height_segments: 8
            })),
            Err(ProceduralError::Invalid(_))
        ));
        assert!(matches!(
            generate_primitive(&PrimitiveSpec::new(PrimitiveKind::Sphere {
                radius: 1.0,
                width_segments: MAX_PRIMITIVE_SEGMENTS + 1,
                height_segments: 16
            })),
            Err(ProceduralError::Budget(_))
        ));
    }
}

pub fn generate_primitive(spec: &PrimitiveSpec) -> Result<ModelData, ProceduralError> {
    if !spec.color.into_iter().all(f32::is_finite) {
        return Err(ProceduralError::Invalid("color must be finite"));
    }
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    match spec.kind {
        PrimitiveKind::Box {
            width,
            height,
            depth,
        } => {
            check_pos(width, "box width")?;
            check_pos(height, "box height")?;
            check_pos(depth, "box depth")?;
            build_box(
                width * 0.5,
                height * 0.5,
                depth * 0.5,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
            );
        }
        PrimitiveKind::Sphere {
            radius,
            width_segments,
            height_segments,
        } => {
            check_pos(radius, "sphere radius")?;
            check_seg(width_segments, 3, "sphere width_segments")?;
            check_seg(height_segments, 2, "sphere height_segments")?;
            build_sphere(
                radius,
                width_segments,
                height_segments,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
            );
        }
        PrimitiveKind::Cylinder {
            radius_top,
            radius_bottom,
            height,
            radial_segments,
        } => {
            check_nonneg(radius_top, "cylinder radius_top")?;
            check_nonneg(radius_bottom, "cylinder radius_bottom")?;
            if radius_top == 0.0 && radius_bottom == 0.0 {
                return Err(ProceduralError::Invalid(
                    "cylinder requires positive top or bottom radius",
                ));
            }
            check_pos(height, "cylinder height")?;
            check_seg(radial_segments, 3, "cylinder radial_segments")?;
            build_cylinder(
                radius_top,
                radius_bottom,
                height,
                radial_segments,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
            );
        }
        PrimitiveKind::Cone {
            radius,
            height,
            radial_segments,
        } => {
            check_pos(radius, "cone radius")?;
            check_pos(height, "cone height")?;
            check_seg(radial_segments, 3, "cone radial_segments")?;
            build_cylinder(
                0.0,
                radius,
                height,
                radial_segments,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
            );
        }
        PrimitiveKind::Capsule {
            radius,
            length,
            cap_segments,
            radial_segments,
        } => {
            check_pos(radius, "capsule radius")?;
            check_pos(length, "capsule length")?;
            check_seg(cap_segments, 2, "capsule cap_segments")?;
            check_seg(radial_segments, 3, "capsule radial_segments")?;
            build_capsule(
                radius,
                length,
                cap_segments,
                radial_segments,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
            );
        }
        PrimitiveKind::Plane {
            width,
            height,
            width_segments,
            height_segments,
        } => {
            check_pos(width, "plane width")?;
            check_pos(height, "plane height")?;
            check_seg(width_segments, 1, "plane width_segments")?;
            check_seg(height_segments, 1, "plane height_segments")?;
            build_plane(
                width,
                height,
                width_segments,
                height_segments,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
            );
        }
        PrimitiveKind::Torus {
            radius,
            tube,
            radial_segments,
            tubular_segments,
        } => {
            check_pos(radius, "torus radius")?;
            check_pos(tube, "torus tube")?;
            check_seg(radial_segments, 3, "torus radial_segments")?;
            check_seg(tubular_segments, 3, "torus tubular_segments")?;
            build_torus(
                radius,
                tube,
                radial_segments,
                tubular_segments,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
            );
        }
    }

    let source_sha256 = spec_digest(spec);
    let mesh_name = primitive_name(spec.kind).to_string();
    Ok(ModelData {
        source_sha256,
        meshes: vec![MeshData {
            visual: Some(MeshVisual {
                uv: uvs,
                vertex_colors: None,
                image: spec.image.clone(),
                normal_image: None,
                normal_scale: 1.0,
                metallic_roughness_image: None,
                occlusion_in_mr: false,
                emissive_image: None,
                emissive_factor: [0.0; 3],
                alpha_mode: Default::default(),
                sampling: Sampling::default(),
                double_sided: spec.double_sided,
                node_index: 0,
                mesh_index: 0,
                primitive_index: 0,
                world: [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ],
            }),
            name: mesh_name.clone(),
            positions,
            normals,
            indices,
            material: MaterialDef {
                name: mesh_name,
                base_color: [spec.color[0], spec.color[1], spec.color[2], 1.0],
                metallic: 0.0,
                roughness: 0.5,
            },
        }],
    })
}

fn check_pos(value: f32, msg: &'static str) -> Result<(), ProceduralError> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(ProceduralError::Invalid(msg))
    }
}

fn check_nonneg(value: f32, msg: &'static str) -> Result<(), ProceduralError> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(ProceduralError::Invalid(msg))
    }
}

fn check_seg(value: u32, min: u32, msg: &'static str) -> Result<(), ProceduralError> {
    if value < min {
        Err(ProceduralError::Invalid(msg))
    } else if value > MAX_PRIMITIVE_SEGMENTS {
        Err(ProceduralError::Budget(msg))
    } else {
        Ok(())
    }
}

fn primitive_name(kind: PrimitiveKind) -> &'static str {
    match kind {
        PrimitiveKind::Box { .. } => "primitive:box",
        PrimitiveKind::Sphere { .. } => "primitive:sphere",
        PrimitiveKind::Cylinder { .. } => "primitive:cylinder",
        PrimitiveKind::Cone { .. } => "primitive:cone",
        PrimitiveKind::Capsule { .. } => "primitive:capsule",
        PrimitiveKind::Plane { .. } => "primitive:plane",
        PrimitiveKind::Torus { .. } => "primitive:torus",
    }
}

fn spec_digest(spec: &PrimitiveSpec) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"age3d.procedural.v1:");
    match spec.kind {
        PrimitiveKind::Box {
            width,
            height,
            depth,
        } => {
            hasher.update(format!(
                "box:{:08x}:{:08x}:{:08x}",
                width.to_bits(),
                height.to_bits(),
                depth.to_bits()
            ));
        }
        PrimitiveKind::Sphere {
            radius,
            width_segments,
            height_segments,
        } => {
            hasher.update(format!(
                "sphere:{:08x}:{width_segments}:{height_segments}",
                radius.to_bits()
            ));
        }
        PrimitiveKind::Cylinder {
            radius_top,
            radius_bottom,
            height,
            radial_segments,
        } => {
            hasher.update(format!(
                "cylinder:{:08x}:{:08x}:{:08x}:{radial_segments}",
                radius_top.to_bits(),
                radius_bottom.to_bits(),
                height.to_bits()
            ));
        }
        PrimitiveKind::Cone {
            radius,
            height,
            radial_segments,
        } => {
            hasher.update(format!(
                "cone:{:08x}:{:08x}:{radial_segments}",
                radius.to_bits(),
                height.to_bits()
            ));
        }
        PrimitiveKind::Capsule {
            radius,
            length,
            cap_segments,
            radial_segments,
        } => {
            hasher.update(format!(
                "capsule:{:08x}:{:08x}:{cap_segments}:{radial_segments}",
                radius.to_bits(),
                length.to_bits()
            ));
        }
        PrimitiveKind::Plane {
            width,
            height,
            width_segments,
            height_segments,
        } => {
            hasher.update(format!(
                "plane:{:08x}:{:08x}:{width_segments}:{height_segments}",
                width.to_bits(),
                height.to_bits()
            ));
        }
        PrimitiveKind::Torus {
            radius,
            tube,
            radial_segments,
            tubular_segments,
        } => {
            hasher.update(format!(
                "torus:{:08x}:{:08x}:{radial_segments}:{tubular_segments}",
                radius.to_bits(),
                tube.to_bits()
            ));
        }
    }
    hasher.update(format!(
        ":{:08x}:{:08x}:{:08x}:{}",
        spec.color[0].to_bits(),
        spec.color[1].to_bits(),
        spec.color[2].to_bits(),
        u8::from(spec.double_sided)
    ));
    if let Some(img) = &spec.image {
        hasher.update(b":img:");
        hasher.update(img.source_sha256.as_bytes());
    }
    let out = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in out {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

fn build_box(
    hx: f32,
    hy: f32,
    hz: f32,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) {
    let faces = [
        // +Z
        (
            [0.0, 0.0, 1.0],
            [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]],
        ),
        // -Z
        (
            [0.0, 0.0, -1.0],
            [[hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]],
        ),
        // +X
        (
            [1.0, 0.0, 0.0],
            [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]],
        ),
        // -X
        (
            [-1.0, 0.0, 0.0],
            [[-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]],
        ),
        // +Y
        (
            [0.0, 1.0, 0.0],
            [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]],
        ),
        // -Y
        (
            [0.0, -1.0, 0.0],
            [[-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]],
        ),
    ];
    let face_uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for (n, corners) in faces {
        let base = positions.len() as u32;
        for i in 0..4 {
            positions.push(corners[i]);
            normals.push(n);
            uvs.push(face_uvs[i]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn build_plane(
    width: f32,
    height: f32,
    ws: u32,
    hs: u32,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) {
    let base = positions.len() as u32;
    let hw = width * 0.5;
    let hh = height * 0.5;
    for iy in 0..=hs {
        let v_frac = iy as f32 / hs as f32;
        let y = -hh + height * v_frac;
        for ix in 0..=ws {
            let u_frac = ix as f32 / ws as f32;
            let x = -hw + width * u_frac;
            positions.push([x, y, 0.0]);
            normals.push([0.0, 0.0, 1.0]);
            uvs.push([u_frac, 1.0 - v_frac]);
        }
    }
    let row = ws + 1;
    for iy in 0..hs {
        for ix in 0..ws {
            let a = base + iy * row + ix;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
}

fn build_sphere(
    radius: f32,
    ws: u32,
    hs: u32,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) {
    let base = positions.len() as u32;
    for iy in 0..=hs {
        let v_frac = iy as f32 / hs as f32;
        let phi = v_frac * PI;
        let (sin_p, cos_p) = phi.sin_cos();
        let ny = -cos_p;
        for ix in 0..=ws {
            let u_frac = ix as f32 / ws as f32;
            let theta = u_frac * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let nx = sin_p * cos_t;
            let nz = -sin_p * sin_t;
            positions.push([radius * nx, radius * ny, radius * nz]);
            normals.push([nx, ny, nz]);
            uvs.push([u_frac, 1.0 - v_frac]);
        }
    }
    let row = ws + 1;
    for iy in 0..hs {
        for ix in 0..ws {
            let a = base + iy * row + ix;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            if iy > 0 {
                indices.extend_from_slice(&[a, b, d]);
            }
            if iy + 1 < hs {
                indices.extend_from_slice(&[a, d, c]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_cylinder(
    radius_top: f32,
    radius_bottom: f32,
    height: f32,
    segments: u32,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) {
    let half_h = height * 0.5;
    let slope = (radius_bottom - radius_top) / height;
    let side_base = positions.len() as u32;
    for iy in 0..=1 {
        let v_frac = iy as f32;
        let y = -half_h + height * v_frac;
        let r = if iy == 0 { radius_bottom } else { radius_top };
        for ix in 0..=segments {
            let u_frac = ix as f32 / segments as f32;
            let theta = u_frac * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let n = Vec3::new(cos_t, slope, -sin_t).normalize();
            positions.push([r * cos_t, y, -r * sin_t]);
            normals.push(n.to_array());
            uvs.push([u_frac, 1.0 - v_frac]);
        }
    }
    let row = segments + 1;
    for ix in 0..segments {
        let a = side_base + ix;
        let b = a + 1;
        let c = a + row;
        let d = c + 1;
        if radius_bottom > 0.0 {
            indices.extend_from_slice(&[a, b, d]);
        }
        if radius_top > 0.0 {
            indices.extend_from_slice(&[a, d, c]);
        }
    }
    if radius_top > 0.0 {
        let center = positions.len() as u32;
        positions.push([0.0, half_h, 0.0]);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push([0.5, 0.5]);
        for ix in 0..=segments {
            let theta = (ix as f32 / segments as f32) * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            positions.push([radius_top * cos_t, half_h, -radius_top * sin_t]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push([0.5 + 0.5 * cos_t, 0.5 + 0.5 * sin_t]);
        }
        for ix in 0..segments {
            indices.extend_from_slice(&[center, center + 1 + ix, center + 2 + ix]);
        }
    }
    if radius_bottom > 0.0 {
        let center = positions.len() as u32;
        positions.push([0.0, -half_h, 0.0]);
        normals.push([0.0, -1.0, 0.0]);
        uvs.push([0.5, 0.5]);
        for ix in 0..=segments {
            let theta = (ix as f32 / segments as f32) * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            positions.push([radius_bottom * cos_t, -half_h, -radius_bottom * sin_t]);
            normals.push([0.0, -1.0, 0.0]);
            uvs.push([0.5 + 0.5 * cos_t, 0.5 - 0.5 * sin_t]);
        }
        for ix in 0..segments {
            indices.extend_from_slice(&[center, center + 2 + ix, center + 1 + ix]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_capsule(
    radius: f32,
    length: f32,
    cap_segments: u32,
    radial_segments: u32,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) {
    let half_l = length * 0.5;
    let total_h = length + 2.0 * radius;
    let mut profile: Vec<(f32, f32, f32, f32)> = Vec::new();
    // Bottom hemisphere: phi from 0 (-Y pole) to FRAC_PI_2 (equator at -half_l)
    for i in 0..=cap_segments {
        let phi = (i as f32 / cap_segments as f32) * FRAC_PI_2;
        let (sin_p, cos_p) = phi.sin_cos();
        let y = -half_l - radius * cos_p;
        profile.push((y, radius * sin_p, sin_p, -cos_p));
    }
    // Top hemisphere: phi from 0 (equator at +half_l) to FRAC_PI_2 (+Y pole)
    for i in 0..=cap_segments {
        let phi = (i as f32 / cap_segments as f32) * FRAC_PI_2;
        let (sin_p, cos_p) = phi.sin_cos();
        let y = half_l + radius * sin_p;
        profile.push((y, radius * cos_p, cos_p, sin_p));
    }

    let base = positions.len() as u32;
    let rings = profile.len() as u32;
    for (y, ring_r, nr, ny) in &profile {
        let v_frac = ((*y + half_l + radius) / total_h).clamp(0.0, 1.0);
        for ix in 0..=radial_segments {
            let u_frac = ix as f32 / radial_segments as f32;
            let theta = u_frac * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            positions.push([ring_r * cos_t, *y, -ring_r * sin_t]);
            normals.push([nr * cos_t, *ny, -nr * sin_t]);
            uvs.push([u_frac, 1.0 - v_frac]);
        }
    }
    let row = radial_segments + 1;
    for iy in 0..(rings - 1) {
        for ix in 0..radial_segments {
            let a = base + iy * row + ix;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            if iy > 0 {
                indices.extend_from_slice(&[a, b, d]);
            }
            if iy + 2 < rings {
                indices.extend_from_slice(&[a, d, c]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_torus(
    radius: f32,
    tube: f32,
    radial_segments: u32,
    tubular_segments: u32,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
) {
    let base = positions.len() as u32;
    for iv in 0..=radial_segments {
        let v_frac = iv as f32 / radial_segments as f32;
        let v_ang = v_frac * TAU;
        let (sin_v, cos_v) = v_ang.sin_cos();
        for iu in 0..=tubular_segments {
            let u_frac = iu as f32 / tubular_segments as f32;
            let u_ang = u_frac * TAU;
            let (sin_u, cos_u) = u_ang.sin_cos();
            let ring_r = radius + tube * cos_v;
            let x = ring_r * cos_u;
            let y = tube * sin_v;
            let z = -ring_r * sin_u;
            let nx = cos_v * cos_u;
            let ny = sin_v;
            let nz = -cos_v * sin_u;
            positions.push([x, y, z]);
            normals.push([nx, ny, nz]);
            uvs.push([u_frac, v_frac]);
        }
    }
    let row = tubular_segments + 1;
    for iv in 0..radial_segments {
        for iu in 0..tubular_segments {
            let a = base + iv * row + iu;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
}
