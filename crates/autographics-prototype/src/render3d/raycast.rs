//! CPU picking against the same indexed triangles and transforms used for drawing.

use std::fmt;

use glam::{Mat4, Vec2, Vec3, Vec4};

use super::Camera3d;
use crate::assets::MeshData;

pub const MAX_PICKABLE_INSTANCES: usize = 65_536;
pub const MAX_PICK_TRIANGLES: usize = 500_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaycastError {
    InvalidViewport,
    InvalidCamera,
    InvalidMesh,
    InvalidTransform,
    InstanceBudget,
    TriangleBudget,
}

impl fmt::Display for RaycastError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "raycast3d: {self:?}")
    }
}

impl std::error::Error for RaycastError {}

#[derive(Debug, Clone, Copy)]
pub struct Viewport3d {
    pub physical_size: [u32; 2],
    pub scale_factor: f32,
}

impl Viewport3d {
    pub fn surface_size(pixels: [f32; 2], scale_factor: f32) -> Self {
        Self {
            physical_size: pixels.map(|value| value.round().max(1.0) as u32),
            scale_factor,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ScreenRay {
    origin: Vec3,
    direction: Vec3,
    near: f32,
    far: f32,
}

impl ScreenRay {
    /// The pointer is viewport-relative, in logical pixels measured from the top left.
    /// Use the same physical dimensions for picking and the camera projection.
    pub fn from_logical_pointer(
        camera: &Camera3d,
        viewport: Viewport3d,
        position: Vec2,
    ) -> Result<Option<Self>, RaycastError> {
        let [width, height] = viewport.physical_size;
        if !camera.is_valid() {
            return Err(RaycastError::InvalidCamera);
        }
        let mut camera = camera.clone();
        camera.set_aspect(width as f32 / height.max(1) as f32);
        Self::from_render_projection(camera.view_proj(), viewport, position)
    }

    /// Use the exact matrix published with the rendered scene, including
    /// custom host projections and viewport dimensions.
    pub fn from_render_projection(
        view_projection: Mat4,
        viewport: Viewport3d,
        position: Vec2,
    ) -> Result<Option<Self>, RaycastError> {
        let [width, height] = viewport.physical_size;
        let scale = viewport.scale_factor;
        let size = Vec2::new(width as f32, height as f32);
        let pixel = position * scale;
        if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 || !pixel.is_finite() {
            return Err(RaycastError::InvalidViewport);
        }
        if pixel.cmplt(Vec2::ZERO).any() || pixel.cmpge(size).any() {
            return Ok(None);
        }
        let determinant = view_projection.determinant();
        if !determinant.is_finite() || determinant == 0.0 {
            return Err(RaycastError::InvalidCamera);
        }
        let inverse = view_projection.inverse();
        let ndc = pixel / size * 2.0 - Vec2::ONE;
        let unproject = |z| {
            let world = inverse * Vec4::new(ndc.x, -ndc.y, z, 1.0);
            world.truncate() / world.w
        };
        let near = unproject(0.0);
        let far = unproject(1.0);
        let direction = (far - near)
            .try_normalize()
            .ok_or(RaycastError::InvalidCamera)?;
        let origin = if view_projection.row(3).truncate() == Vec3::ZERO {
            near
        } else {
            // A perspective camera's center maps to the homogeneous clip Z axis.
            let center = inverse * Vec4::Z;
            center.truncate() / center.w
        };
        let ray = Self {
            origin,
            direction,
            near: (near - origin).dot(direction).max(0.0),
            far: (far - origin).dot(direction),
        };
        if !ray.origin.is_finite() || !ray.far.is_finite() || ray.far <= ray.near {
            return Err(RaycastError::InvalidCamera);
        }
        Ok(Some(ray))
    }

    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    pub fn direction(&self) -> Vec3 {
        self.direction
    }

    pub fn near(&self) -> f32 {
        self.near
    }

    pub fn far(&self) -> f32 {
        self.far
    }
}

/// Local-space geometry and bounds shared by all instances of one mesh.
pub struct PickMesh<'a> {
    mesh: &'a MeshData,
    min: Vec3,
    max: Vec3,
}

impl<'a> PickMesh<'a> {
    pub fn new(mesh: &'a MeshData) -> Result<Self, RaycastError> {
        if mesh.positions.is_empty()
            || mesh.indices.len() % 3 != 0
            || mesh
                .indices
                .iter()
                .any(|index| *index as usize >= mesh.positions.len())
        {
            return Err(RaycastError::InvalidMesh);
        }
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &position in &mesh.positions {
            let position = Vec3::from_array(position);
            if !position.is_finite() {
                return Err(RaycastError::InvalidMesh);
            }
            min = min.min(position);
            max = max.max(position);
        }
        Ok(Self { mesh, min, max })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RaycastHit<'a> {
    pub node_id: &'a str,
    pub instance_id: Option<u32>,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

pub struct RaycastQuery<'a> {
    ray: ScreenRay,
    instances: usize,
    triangles: usize,
    closest: Option<RaycastHit<'a>>,
}

impl<'a> RaycastQuery<'a> {
    pub fn new(ray: ScreenRay) -> Self {
        Self {
            ray,
            instances: 0,
            triangles: 0,
            closest: None,
        }
    }

    pub fn test_mesh(
        &mut self,
        node_id: &'a str,
        instance_id: Option<u32>,
        mesh: &PickMesh<'_>,
        local_to_world: Mat4,
    ) -> Result<(), RaycastError> {
        if instance_id.is_some() {
            self.instances += 1;
            if self.instances > MAX_PICKABLE_INSTANCES {
                return Err(RaycastError::InstanceBudget);
            }
        }
        let determinant = local_to_world.determinant();
        if !local_to_world.is_finite()
            || local_to_world.row(3) != Vec4::W
            || !determinant.is_finite()
            || determinant == 0.0
        {
            return Err(RaycastError::InvalidTransform);
        }
        let world_to_local = local_to_world.inverse();
        let origin = world_to_local.transform_point3(self.ray.origin);
        // Keep the local direction unnormalized so t remains a world-space distance.
        let direction = world_to_local.transform_vector3(self.ray.direction);
        if !origin.is_finite() || !direction.is_finite() {
            return Err(RaycastError::InvalidTransform);
        }
        let limit = self
            .closest
            .as_ref()
            .map_or(self.ray.far, |hit| hit.distance);
        if !hits_box(origin, direction, mesh.min, mesh.max, self.ray.near, limit) {
            return Ok(());
        }
        self.triangles += mesh.mesh.indices.len() / 3;
        if self.triangles > MAX_PICK_TRIANGLES {
            return Err(RaycastError::TriangleBudget);
        }
        let facing = if mesh
            .mesh
            .visual
            .as_ref()
            .is_some_and(|visual| visual.double_sided)
        {
            0.0
        } else {
            determinant.signum()
        };
        for triangle in mesh.mesh.indices.chunks_exact(3) {
            let vertex = |i: usize| Vec3::from_array(mesh.mesh.positions[triangle[i] as usize]);
            let a = vertex(0);
            let ab = vertex(1) - a;
            let ac = vertex(2) - a;
            let Some(distance) = triangle_distance(origin - a, direction, ab, ac, facing) else {
                continue;
            };
            if !(self.ray.near..=self.ray.far).contains(&distance)
                || self.closest.as_ref().is_some_and(|hit| {
                    (hit.distance, hit.node_id, hit.instance_id) <= (distance, node_id, instance_id)
                })
            {
                continue;
            }
            let Some(normal) = world_to_local
                .transpose()
                .transform_vector3(ab.cross(ac))
                .try_normalize()
            else {
                continue;
            };
            self.closest = Some(RaycastHit {
                node_id,
                instance_id,
                point: self.ray.origin + self.ray.direction * distance,
                normal,
                distance,
            });
        }
        Ok(())
    }

    pub fn finish(self) -> Option<RaycastHit<'a>> {
        self.closest
    }
}

fn hits_box(
    origin: Vec3,
    direction: Vec3,
    min: Vec3,
    max: Vec3,
    mut near: f32,
    mut far: f32,
) -> bool {
    for axis in 0..3 {
        if direction[axis] == 0.0 {
            if origin[axis] < min[axis] || origin[axis] > max[axis] {
                return false;
            }
            continue;
        }
        let a = (min[axis] - origin[axis]) / direction[axis];
        let b = (max[axis] - origin[axis]) / direction[axis];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return false;
        }
    }
    true
}

fn triangle_distance(
    offset: Vec3,
    direction: Vec3,
    ab: Vec3,
    ac: Vec3,
    facing: f32,
) -> Option<f32> {
    let cross = direction.cross(ac);
    let det = ab.dot(cross);
    if det == 0.0 || !det.is_finite() || det * facing < 0.0 {
        return None;
    }
    let u = offset.dot(cross) / det;
    let q = offset.cross(ab);
    let v = direction.dot(q) / det;
    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
        return Some(ac.dot(q) / det);
    }
    None
}
