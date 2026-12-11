use crate::core::scene::Transform;
use glam::{Quat, Vec3};
use rapier3d::math::{Pose, Rotation, Vector};

pub(super) fn to_physics_vector(value: Vec3) -> Vector {
    Vector::from_array(value.to_array())
}

pub(super) fn from_physics_vector(value: Vector) -> Vec3 {
    Vec3::from_array(value.to_array())
}

pub(super) fn to_physics_pose(transform: Transform) -> Pose {
    Pose::from_parts(
        to_physics_vector(transform.translation),
        Rotation::from_array(transform.rotation.normalize().to_array()),
    )
}

pub(super) fn from_physics_pose(pose: &Pose, scale: Vec3) -> Transform {
    Transform {
        translation: from_physics_vector(pose.translation),
        rotation: Quat::from_array(pose.rotation.to_array()),
        scale,
    }
}
