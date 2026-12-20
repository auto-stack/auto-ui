//! Checked mesh-local glTF skin and Morph Target data. Static mesh loading is independent.

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::Mat4;
use gltf::accessor::{DataType, Dimensions};

use super::AssetError;

pub const MAX_SKIN_JOINTS: usize = 128;
pub const MAX_MORPH_TARGETS: usize = 28;
const MAX_DEFORM_BYTES: usize = 96 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<Mat4>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexInfluence {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct MorphTarget {
    pub positions: Option<Vec<[f32; 3]>>,
    pub normals: Option<Vec<[f32; 3]>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeformPrimitive {
    pub vertex_count: usize,
    pub influences: Option<Vec<VertexInfluence>>,
    pub targets: Vec<MorphTarget>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeformMesh {
    pub primitives: Vec<Option<Arc<DeformPrimitive>>>,
    pub weights: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeformNode {
    pub skin: Option<usize>,
    pub weights: Option<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeformAsset {
    pub skins: Vec<Skin>,
    pub meshes: Vec<DeformMesh>,
    pub nodes: Vec<DeformNode>,
    pub retained_bytes: usize,
}

impl DeformAsset {
    pub fn from_glb(bytes: &[u8]) -> Result<Self, AssetError> {
        let gltf = gltf::Gltf::from_slice(bytes)
            .map_err(|error| invalid(&format!("invalid container: {error}")))?;
        let bin = gltf
            .blob
            .as_deref()
            .ok_or_else(|| invalid("missing GLB binary chunk"))?;
        Self::decode(&gltf.document, bin)
    }

    pub fn decode(document: &gltf::Document, bin: &[u8]) -> Result<Self, AssetError> {
        if document.buffers().len() != 1
            || document.buffers().any(|buffer| {
                !matches!(buffer.source(), gltf::buffer::Source::Bin) || buffer.length() > bin.len()
            })
        {
            return Err(invalid("expected a single admitted GLB BIN buffer"));
        }
        let mut retained_bytes = 0usize;
        let mut skins = Vec::new();
        for skin in document.skins() {
            let count = skin.joints().len();
            if !(1..=MAX_SKIN_JOINTS).contains(&count) {
                return Err(invalid("skin joints must be in [1, 128]"));
            }
            charge(
                &mut retained_bytes,
                count,
                std::mem::size_of::<Mat4>() + std::mem::size_of::<usize>(),
            )?;
            let joints: Vec<_> = skin.joints().map(|joint| joint.index()).collect();
            if joints.iter().copied().collect::<BTreeSet<_>>().len() != count {
                return Err(invalid("duplicate skin joint"));
            }
            let inverse_bind = if let Some(accessor) = skin.inverse_bind_matrices() {
                if accessor.data_type() != DataType::F32
                    || accessor.dimensions() != Dimensions::Mat4
                    || accessor.normalized()
                {
                    return Err(invalid(
                        "inverse bind matrices require non-normalized float MAT4 rows",
                    ));
                }
                check_accessor(&accessor, bin)?;
                let reader = skin.reader(|_| Some(bin));
                let rows = reader
                    .read_inverse_bind_matrices()
                    .ok_or_else(|| invalid("unreadable inverse bind matrices"))?;
                if rows.len() != count {
                    return Err(invalid("inverse bind matrix count must equal joint count"));
                }
                rows.map(|matrix| {
                    let matrix = Mat4::from_cols_array_2d(&matrix);
                    let det = matrix.determinant();
                    if !matrix.is_finite() || !det.is_finite() || det == 0.0 {
                        return Err(invalid(
                            "inverse bind matrices must be finite and invertible",
                        ));
                    }
                    Ok(matrix)
                })
                .collect::<Result<Vec<_>, _>>()?
            } else {
                vec![Mat4::IDENTITY; count]
            };
            skins.push(Skin {
                joints,
                inverse_bind,
            });
        }

        let mut mesh_joint_limits = vec![None; document.meshes().len()];
        for node in document.nodes() {
            if let (Some(skin), Some(mesh)) = (node.skin(), node.mesh()) {
                let count = skins[skin.index()].joints.len();
                let bound = &mut mesh_joint_limits[mesh.index()];
                *bound = Some(bound.map_or(count, |current: usize| current.min(count)));
            }
        }
        let mut meshes = Vec::new();
        for mesh in document.meshes() {
            let mut target_count = None;
            let mut primitives = Vec::new();
            for primitive in mesh.primitives() {
                let targets = primitive.morph_targets().len();
                if targets > MAX_MORPH_TARGETS || target_count.is_some_and(|count| count != targets)
                {
                    return Err(invalid(
                        "mesh primitives must share a Morph Target count at most 28",
                    ));
                }
                target_count = Some(targets);
                let data = decode_primitive(
                    &primitive,
                    targets,
                    mesh_joint_limits[mesh.index()],
                    bin,
                    &mut retained_bytes,
                )?;
                primitives.push(data.map(Arc::new));
            }
            let weights = read_weights(mesh.weights(), target_count.unwrap_or(0))?;
            meshes.push(DeformMesh {
                primitives,
                weights,
            });
        }
        let nodes = document
            .nodes()
            .map(|node| {
                let skin = node.skin().map(|skin| skin.index());
                if skin.is_some() && node.mesh().is_none() {
                    return Err(invalid("a skinned node must reference a mesh"));
                }
                let weights = node
                    .weights()
                    .map(|weights| {
                        let mesh = node
                            .mesh()
                            .ok_or_else(|| invalid("node morph weights require a mesh"))?;
                        read_weights(Some(weights), meshes[mesh.index()].weights.len())
                    })
                    .transpose()?;
                Ok(DeformNode { skin, weights })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            skins,
            meshes,
            nodes,
            retained_bytes,
        })
    }
}

fn decode_primitive(
    primitive: &gltf::Primitive<'_>,
    target_count: usize,
    joint_limit: Option<usize>,
    bin: &[u8],
    retained: &mut usize,
) -> Result<Option<DeformPrimitive>, AssetError> {
    use gltf::Semantic;
    let joints = primitive.get(&Semantic::Joints(0));
    let weights = primitive.get(&Semantic::Weights(0));
    if primitive
        .attributes()
        .any(|(key, _)| matches!(key, Semantic::Joints(n) | Semantic::Weights(n) if n > 0))
    {
        return Err(invalid("only JOINTS_0 and WEIGHTS_0 are supported"));
    }
    if joints.is_some() != weights.is_some() || (joint_limit.is_some() && joints.is_none()) {
        return Err(invalid(
            "a skinned primitive requires both JOINTS_0 and WEIGHTS_0",
        ));
    }
    if joints.is_none() && target_count == 0 {
        return Ok(None);
    }
    let count = primitive
        .get(&Semantic::Positions)
        .ok_or_else(|| invalid("missing base POSITION"))?
        .count();
    let reader = primitive.reader(|_| Some(bin));
    let influences = if let (Some(joints), Some(weights)) = (joints, weights) {
        let weight_type = match weights.data_type() {
            DataType::F32 => !weights.normalized(),
            DataType::U8 | DataType::U16 => weights.normalized(),
            _ => false,
        };
        if joints.dimensions() != Dimensions::Vec4
            || !matches!(joints.data_type(), DataType::U8 | DataType::U16)
            || joints.normalized()
            || weights.dimensions() != Dimensions::Vec4
            || !weight_type
        {
            return Err(invalid("invalid JOINTS_0 or WEIGHTS_0 accessor type"));
        }
        for attr in [&joints, &weights] {
            check_accessor(attr, bin)?;
            if attr.count() != count {
                return Err(invalid("skin attributes must match the base vertex count"));
            }
        }
        charge(retained, count, std::mem::size_of::<VertexInfluence>())?;
        let joints = reader
            .read_joints(0)
            .ok_or_else(|| invalid("unreadable JOINTS_0"))?
            .into_u16();
        let weights = reader
            .read_weights(0)
            .ok_or_else(|| invalid("unreadable WEIGHTS_0"))?
            .into_f32();
        let limit = joint_limit.unwrap_or(MAX_SKIN_JOINTS);
        Some(
            joints
                .zip(weights)
                .map(|(joints, weights)| {
                    if joints.iter().any(|index| usize::from(*index) >= limit) {
                        return Err(invalid("JOINTS_0 references a missing skin joint"));
                    }
                    if !weights
                        .iter()
                        .all(|weight| weight.is_finite() && *weight >= 0.0)
                    {
                        return Err(invalid("WEIGHTS_0 must be finite and nonnegative"));
                    }
                    let total = weights.iter().map(|weight| f64::from(*weight)).sum::<f64>();
                    Ok(if total == 0.0 {
                        VertexInfluence {
                            joints: [0; 4],
                            weights: [1.0, 0.0, 0.0, 0.0],
                        }
                    } else {
                        VertexInfluence {
                            joints,
                            weights: weights.map(|weight| (f64::from(weight) / total) as f32),
                        }
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
    } else {
        None
    };
    let mut targets = Vec::new();
    for (descriptor, (positions, normals, _)) in
        primitive.morph_targets().zip(reader.read_morph_targets())
    {
        if descriptor.tangents().is_some() {
            return Err(invalid("Morph Target TANGENT deltas are unsupported"));
        }
        for accessor in [descriptor.positions(), descriptor.normals()]
            .into_iter()
            .flatten()
        {
            if accessor.data_type() != DataType::F32
                || accessor.dimensions() != Dimensions::Vec3
                || accessor.normalized()
            {
                return Err(invalid(
                    "Morph Target accessors require non-normalized float VEC3 rows",
                ));
            }
            check_accessor(&accessor, bin)?;
            if accessor.count() != count {
                return Err(invalid(
                    "Morph Target delta count must match the base vertex count",
                ));
            }
            charge(retained, count, std::mem::size_of::<[f32; 3]>())?;
        }
        let collect = |rows: Option<gltf::accessor::Iter<'_, [f32; 3]>>, expected: bool| {
            let Some(rows) = rows else {
                return if expected {
                    Err(invalid("unreadable Morph Target accessor"))
                } else {
                    Ok(None)
                };
            };
            Ok(Some(
                rows.map(|delta| {
                    if !delta.iter().all(|value| value.is_finite()) {
                        return Err(invalid("Morph Target deltas must be finite"));
                    }
                    Ok(delta)
                })
                .collect::<Result<Vec<_>, _>>()?,
            ))
        };
        targets.push(MorphTarget {
            positions: collect(positions, descriptor.positions().is_some())?,
            normals: collect(normals, descriptor.normals().is_some())?,
        });
    }
    Ok(Some(DeformPrimitive {
        vertex_count: count,
        influences,
        targets,
    }))
}

fn read_weights(weights: Option<&[f32]>, count: usize) -> Result<Vec<f32>, AssetError> {
    match weights {
        Some(values) if values.len() == count && values.iter().all(|value| value.is_finite()) => {
            Ok(values.to_vec())
        }
        Some(_) => Err(invalid(
            "morph weights must be finite and match the target count",
        )),
        None => Ok(vec![0.0; count]),
    }
}

fn check_accessor(accessor: &gltf::Accessor<'_>, bin: &[u8]) -> Result<(), AssetError> {
    let view = accessor
        .view()
        .ok_or_else(|| invalid("deformation accessor requires a buffer view"))?;
    if accessor.sparse().is_some() {
        return Err(invalid("sparse deformation accessors are unsupported"));
    }
    let stride = view.stride().unwrap_or(accessor.size());
    let valid = accessor
        .count()
        .checked_sub(1)
        .and_then(|last| last.checked_mul(stride))
        .and_then(|end| end.checked_add(accessor.size()))
        .and_then(|end| end.checked_add(accessor.offset()))
        .is_some_and(|end| end <= view.length());
    if !valid
        || stride < accessor.size()
        || view
            .offset()
            .checked_add(view.length())
            .is_none_or(|end| end > bin.len())
    {
        return Err(invalid("deformation accessor exceeds the BIN or view span"));
    }
    Ok(())
}

fn charge(retained: &mut usize, count: usize, element_bytes: usize) -> Result<(), AssetError> {
    *retained = count
        .checked_mul(element_bytes)
        .and_then(|bytes| retained.checked_add(bytes))
        .filter(|bytes| *bytes <= MAX_DEFORM_BYTES)
        .ok_or_else(|| invalid("deformation payload exceeds the 96 MiB budget"))?;
    Ok(())
}

fn invalid(reason: &str) -> AssetError {
    AssetError::Parse(format!("deformation: {reason}"))
}
