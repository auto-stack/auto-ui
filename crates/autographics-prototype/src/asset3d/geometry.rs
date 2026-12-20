//! Local, Y-up geometry recipes. The parent node supplies the world transform.

use crate::{
    assets::{textured::MeshVisual, MaterialDef, MeshData, ModelData},
    render3d::{generate_primitive, hard_surface, PrimitiveKind, PrimitiveSpec},
};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::f32::consts::TAU;

const LIMIT: u32 = 64;
const MIN_FEATURE: f32 = 1e-5;

fn segments() -> u32 {
    24
}
fn bevel_segments() -> u32 {
    2
}
fn bevel_radius() -> f32 {
    0.08
}
fn tube_inner() -> f32 {
    0.36
}
fn torus_tube() -> f32 {
    0.12
}
fn capped() -> bool {
    true
}

/// Primitives fit a unit cube. Figures use their own metre-scale rest pose.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Geometry {
    #[serde(skip_deserializing, rename = "human")]
    Human {
        body: super::human::Body,
        face: super::human::Face,
        outfit: super::human::Outfit,
    },
    #[serde(rename = "human")]
    Avatar(super::human::Profile),
    Figure {
        plan: super::templates::BodyPlan,
    },
    Technician {
        #[serde(default)]
        body: super::figures::Body,
        #[serde(default)]
        outfit: super::figures::Outfit,
    },
    // Empty struct variants make serde check extra keys even on these two shapes.
    Box {},
    /// Unit XZ square facing +Y.
    Plane {},
    Bevel {
        #[serde(default = "bevel_radius")]
        radius: f32,
        #[serde(default = "bevel_segments")]
        segments: u32,
    },
    Tube {
        #[serde(default = "tube_inner")]
        inner: f32,
        #[serde(default = "segments")]
        segments: u32,
    },
    Cylinder {
        #[serde(default = "segments")]
        segments: u32,
    },
    Sphere {
        #[serde(default = "segments")]
        segments: u32,
    },
    Cone {
        #[serde(default = "segments")]
        segments: u32,
    },
    /// Height 1, diameter 0.5, including both hemispheres.
    Capsule {
        #[serde(default = "segments")]
        segments: u32,
    },
    /// Outer radius 0.5, with a circular cross section of radius `tube`.
    Torus {
        #[serde(default = "torus_tube")]
        tube: f32,
        #[serde(default = "segments")]
        segments: u32,
    },
    /// Revolve 2..=64 [radius, y] pairs in ascending y order about +Y.
    /// A zero-radius endpoint closes at a pole. Other ends get disks by default.
    Lathe {
        profile: Vec<[f32; 2]>,
        #[serde(default = "capped")]
        caps: bool,
        #[serde(default = "segments")]
        segments: u32,
    },
}

impl Geometry {
    pub(super) fn human_profile(&self) -> Option<super::human::Profile> {
        match *self {
            Self::Human { body, face, outfit } => Some(super::human::Profile {
                body,
                face,
                outfit,
                ..Default::default()
            }),
            Self::Avatar(profile) => Some(profile),
            Self::Figure {
                plan: super::templates::BodyPlan::Human,
            } => Some(Default::default()),
            _ => None,
        }
    }
    pub(super) fn generate(
        &self,
    ) -> Result<(ModelData, Option<super::binding::BindingHints>), String> {
        match *self {
            Self::Human { .. } | Self::Avatar(_) => {
                let p = super::human::build(self.human_profile().unwrap())?;
                Ok((p.model, Some(p.hints)))
            }
            Self::Figure { plan } => super::figures::assemble(plan, None),
            Self::Technician { body, outfit } => {
                super::figures::assemble(super::templates::BodyPlan::Humanoid, Some((body, outfit)))
            }
            _ => Ok((self.build()?, None)),
        }
    }
    pub fn build(&self) -> Result<ModelData, String> {
        use PrimitiveKind as Kind;
        let radial = |n| {
            if (3..=LIMIT).contains(&n) {
                Ok(n)
            } else {
                Err("segments must be in 3..=64")
            }
        };
        let kind = match *self {
            Self::Human { .. }
            | Self::Avatar(_)
            | Self::Figure { .. }
            | Self::Technician { .. } => return Ok(self.generate()?.0),
            Self::Box {} => Kind::default_box(),
            Self::Plane {} => Kind::default_plane(),
            Self::Bevel { radius, segments } => {
                if !(1..=LIMIT).contains(&segments) {
                    return Err("bevel segments must be in 1..=64".into());
                }
                return hard_surface::rounded_box(radius, segments).map_err(|e| e.to_string());
            }
            Self::Tube { inner, segments } => {
                return hard_surface::tube(inner, radial(segments)?).map_err(|e| e.to_string());
            }
            Self::Cylinder { segments } => Kind::Cylinder {
                radius_top: 0.5,
                radius_bottom: 0.5,
                height: 1.0,
                radial_segments: radial(segments)?,
            },
            Self::Sphere { segments } => Kind::Sphere {
                radius: 0.5,
                width_segments: radial(segments)?,
                height_segments: (segments / 2).max(2),
            },
            Self::Cone { segments } => Kind::Cone {
                radius: 0.5,
                height: 1.0,
                radial_segments: radial(segments)?,
            },
            Self::Capsule { segments } => Kind::Capsule {
                radius: 0.25,
                length: 0.5,
                radial_segments: radial(segments)?,
                cap_segments: (segments / 3).max(2),
            },
            Self::Torus { tube, segments } => {
                if !(MIN_FEATURE..=0.25 - MIN_FEATURE).contains(&tube) {
                    return Err("torus tube must be positive and leave a central hole".into());
                }
                Kind::Torus {
                    radius: 0.5 - tube,
                    tube,
                    radial_segments: (segments / 2).max(6),
                    tubular_segments: radial(segments)?,
                }
            }
            Self::Lathe {
                ref profile,
                caps,
                segments,
            } => {
                return lathe(profile, caps, radial(segments)?);
            }
        };
        let mut model = generate_primitive(&PrimitiveSpec::new(kind)).map_err(|e| e.to_string())?;
        if matches!(self, Self::Plane {}) {
            // AGE's native plane faces +Z. Give this rotated mesh a distinct cache key.
            let mesh = &mut model.meshes[0];
            for p in &mut mesh.positions {
                *p = [p[0], 0.0, -p[1]];
            }
            mesh.normals.fill([0.0, 1.0, 0.0]);
            model.source_sha256 = format!("{:x}", Sha256::digest(b"age3d.asset.plane-xz.v1"));
        }
        Ok(model)
    }
}

fn lathe(profile: &[[f32; 2]], caps: bool, segments: u32) -> Result<ModelData, String> {
    if !(2..=LIMIT as usize).contains(&profile.len()) {
        return Err("lathe profile requires 2..=64 [radius, y] points".into());
    }
    let last = profile.len() - 1;
    let mut key = Sha256::new();
    key.update(b"age3d.asset.lathe.v1");
    key.update([segments as u8, caps as u8]);
    for (i, &[r, y]) in profile.iter().enumerate() {
        let pole = r == 0.0 && (i == 0 || i == last);
        if !pole && !(MIN_FEATURE..=0.5).contains(&r) {
            return Err(format!(
                "lathe profile[{i}] requires radius in 0..=0.5, zero only at ends"
            ));
        }
        if !(-0.5..=0.5).contains(&y) || (i > 0 && y - profile[i - 1][1] < MIN_FEATURE) {
            return Err(format!(
                "lathe profile[{i}] requires increasing y in -0.5..=0.5"
            ));
        }
        key.update(r.to_le_bytes());
        key.update(y.to_le_bytes());
    }
    if profile.len() == 2 && profile[0][0] == 0.0 && profile[1][0] == 0.0 {
        return Err("lathe profile must have a nonzero radius".into());
    }

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    // Duplicate the +X seam exactly. U runs from 0 to 1 around the circumference.
    let ring: Vec<_> = (0..=segments)
        .map(|i| {
            let (sin, cos) = (TAU * (i % segments) as f32 / segments as f32).sin_cos();
            Vec3::new(cos, 0.0, -sin)
        })
        .collect();
    let height = profile[last][1] - profile[0][1];
    for pair in profile.windows(2) {
        let [[ra, ya], [rb, yb]] = [pair[0], pair[1]];
        let base = positions.len() as u32;
        // Split the rings at each profile corner to keep hard shoulders and
        // smooth circumferential highlights on each conical band.
        for &[radius, y] in pair {
            let v = (profile[last][1] - y) / height;
            for (i, &dir) in ring.iter().enumerate() {
                positions.push((radius * dir + y * Vec3::Y).to_array());
                normals.push(
                    ((yb - ya) * dir + (ra - rb) * Vec3::Y)
                        .normalize()
                        .to_array(),
                );
                uv.push([i as f32 / segments as f32, v]);
            }
        }
        for i in 0..segments {
            let a = base + i;
            let b = a + segments + 1;
            if ra > 0.0 {
                indices.extend([a, a + 1, b + 1]);
            }
            if rb > 0.0 {
                indices.extend([a, b + 1, b]);
            }
        }
    }
    if caps {
        for ([radius, y], sign) in [(profile[0], -1.0_f32), (profile[last], 1.0)] {
            if radius == 0.0 {
                continue;
            }
            let center = positions.len() as u32;
            positions.push([0.0, y, 0.0]);
            normals.push([0.0, sign, 0.0]);
            uv.push([0.5, 0.5]);
            for &dir in &ring {
                positions.push((radius * dir + y * Vec3::Y).to_array());
                normals.push([0.0, sign, 0.0]);
                uv.push([0.5 + 0.5 * dir.x, 0.5 + 0.5 * dir.z * sign]);
            }
            for i in 0..segments {
                let a = center + 1 + i;
                indices.extend(if sign > 0.0 {
                    [center, a, a + 1]
                } else {
                    [center, a + 1, a]
                });
            }
        }
    }
    Ok(ModelData {
        source_sha256: format!("{:x}", key.finalize()),
        meshes: vec![MeshData {
            name: "primitive:lathe".into(),
            positions,
            normals,
            indices,
            material: MaterialDef {
                name: "primitive:lathe".into(),
                base_color: [1.0; 4],
                metallic: 0.0,
                roughness: 0.5,
            },
            visual: Some(MeshVisual {
                uv,
                vertex_colors: None,
                image: None,
                normal_image: None,
                normal_scale: 1.0,
                metallic_roughness_image: None,
                occlusion_in_mr: false,
                emissive_image: None,
                emissive_factor: [0.0; 3],
                alpha_mode: Default::default(),
                sampling: Default::default(),
                double_sided: false,
                node_index: 0,
                mesh_index: 0,
                primitive_index: 0,
                world: Mat4::IDENTITY.to_cols_array_2d(),
            }),
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_str, json, to_string};

    fn check(model: &ModelData) {
        assert_eq!(model.meshes.len(), 1);
        let mesh = &model.meshes[0];
        let uv = &mesh.visual.as_ref().unwrap().uv;
        assert_eq!(uv.len(), mesh.positions.len());
        assert_eq!(mesh.normals.len(), uv.len());
        assert!(uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        assert!(mesh.positions.iter().flatten().all(|v| v.abs() <= 0.50001));
        assert!(mesh
            .normals
            .iter()
            .all(|n| (Vec3::from_array(*n).length() - 1.0).abs() < 1e-5));
        assert!(!mesh.indices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        for tri in mesh.indices.chunks_exact(3) {
            let ids = [tri[0], tri[1], tri[2]].map(|i| i as usize);
            let [a, b, c] = ids.map(|i| Vec3::from_array(mesh.positions[i]));
            let normal = (b - a).cross(c - a);
            for i in ids {
                assert!(normal.dot(Vec3::from_array(mesh.normals[i])) > 0.0);
            }
        }
    }

    #[test]
    fn strict_geometry_recipes_and_defaults() {
        for kind in [
            "box", "bevel", "tube", "cylinder", "sphere", "cone", "capsule", "torus", "plane",
        ] {
            let geometry: Geometry = serde_json::from_value(json!({"kind": kind})).unwrap();
            let model = geometry.build().unwrap();
            check(&model);
            let copy: Geometry = from_str(&to_string(&geometry).unwrap()).unwrap();
            assert_eq!(model.source_sha256, copy.build().unwrap().source_sha256);
            assert!(serde_json::from_value::<Geometry>(json!({"kind": kind, "typo": 1})).is_err());
        }
        let plane = Geometry::Plane {}.build().unwrap();
        assert!(plane.meshes[0]
            .normals
            .iter()
            .all(|n| *n == [0.0, 1.0, 0.0]));
        assert!(Geometry::Cylinder { segments: 65 }.build().is_err());
        assert!(Geometry::Bevel {
            segments: 65,
            radius: 0.1
        }
        .build()
        .is_err());
        assert!(Geometry::Torus {
            segments: 12,
            tube: 0.25
        }
        .build()
        .is_err());
    }

    #[test]
    fn lathe_caps_poles_seam_and_identity() {
        let geometry: Geometry =
            from_str(r#"{"kind":"lathe","profile":[[0.2,-0.5],[0.5,0],[0.3,0.5]]}"#).unwrap();
        let solid = geometry.build().unwrap();
        check(&solid);
        let mesh = &solid.meshes[0];
        assert_eq!(mesh.indices.len(), 24 * 6 * 3);
        assert_eq!(mesh.positions[0], mesh.positions[24]);
        let uv = &mesh.visual.as_ref().unwrap().uv;
        assert_eq!([uv[0], uv[24]], [[0.0, 1.0], [1.0, 1.0]]);
        let open = lathe(&[[0.2, -0.5], [0.5, 0.0], [0.3, 0.5]], false, 24).unwrap();
        assert_ne!(solid.source_sha256, open.source_sha256);
        assert_eq!(open.meshes[0].indices.len(), 24 * 4 * 3);
        let poles = lathe(&[[0.0, -0.5], [0.4, 0.0], [0.0, 0.5]], true, 8).unwrap();
        check(&poles);
        assert_eq!(poles.meshes[0].indices.len(), 8 * 2 * 3);
    }

    #[test]
    fn rejects_invalid_profiles_before_mesh_allocation() {
        for points in [
            vec![],
            vec![[0.2, 0.0]],
            vec![[0.2, 0.0]; 65],
            vec![[0.5, 0.0], [0.4, -0.1]],
            vec![[0.0, -0.4], [0.0, 0.4]],
            vec![[0.2, -0.5], [0.0, 0.0], [0.2, 0.5]],
            vec![[0.2, -0.5], [0.8, 0.5]],
            vec![[0.2, -0.5], [0.2, f32::NAN]],
        ] {
            assert!(lathe(&points, true, 24).is_err());
        }
    }
}
