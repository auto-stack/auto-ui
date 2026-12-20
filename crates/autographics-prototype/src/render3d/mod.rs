//! 3D renderer: perspective/orthographic camera with depth, lit mesh
//! pipeline with directional shadow mapping, and the frozen squash
//! environment (flat sky-horizon clear color, ground, decorative cylinders).
//!
//! wgpu 27 conventions per `renderer/`; the sample itself uses an
//! ORTHOGRAPHIC camera (`Main.tscn` lines 101–106: projection=1, size=24) —
//! perspective is implemented and tested too, but the sample view is ortho.

pub mod anim;
pub mod camera;
pub mod camera_controls;
pub mod clustered_lights;
pub mod collision;
pub mod compute_particles;
pub mod culling;
pub mod custom_material;
pub mod editor_grid;
pub mod hard_surface;
pub mod ibl;
pub mod ik;
pub mod instancing;
pub mod keyframe_anim;
pub mod light;
pub mod lighting_env;
pub mod navmesh;
pub mod particles;
pub mod skinning;
pub mod splat;
pub mod splat_loader;
pub mod pbr;
pub mod pipeline;
pub mod postfx;
pub mod procedural;
pub mod procedural_pbr;
pub mod raycast;
pub mod physics_sync;
pub mod terrain;
pub mod transmission;
pub mod voxel;

pub use anim::BobAnimation;
pub use camera::{Camera3d, Projection};
pub use compute_particles::{
    ComputeParticleBlend, ComputeParticleMode, ComputeParticlesDraw, ComputeParticlesSpec,
    ComputeParticlesStats, MAX_COMPUTE_PARTICLES,
};
pub use custom_material::{
    CustomMaterialCompileStatus, CustomMaterialPreset, CustomMaterialSpec, MAX_CUSTOM_WGSL_BYTES,
};
pub use ik::{
    solve_ccd, solve_two_bone, IkChainSpec, IkChainState, IkChainStats, IkSolverKind,
    MAX_IK_JOINTS,
};
pub use keyframe_anim::{KeyframePreset, KeyframeRigSpec, KeyframeRigState, KeyframeRigStats};
pub use navmesh::{
    NavAgentSpec, NavAgentState, NavAgentStats, NavMeshGrid, NavMeshPreset, NavMeshSpec,
    NavObstacleSpec, MAX_NAVMESH_GRID_CELLS,
};
pub use splat::{SplatSpec, SplatStats};
pub use splat_loader::{SplatPreset, SplatSortMode, MAX_SPLATS};
pub use transmission::{TransmissionSpec, MAX_TRANSMISSION_SURFACES};
pub use collision::*;
pub use ibl::{
    IblBakeSpec, IblEnvironment, IblGpu, IBL_BRDF_LUT_SIZE, IBL_DEFAULT_FACE_SIZE,
    IBL_IRRADIANCE_SIZE, IBL_PREFILTER_MIPS,
};
pub use instancing::{
    InstancedBatch, InstancedFrame, InstancedItem, InstancingError, MAX_INSTANCED_BATCH,
    MAX_SURFACE_INSTANCES,
};
pub use light::{LightError, LightParams, shadow_vp_look_at, AMBIENT};
pub use lighting_env::{
    BlendMode, DirLightDef, EnvLightDef, EnvLightKind, FogDef, FogMode, HemisphereLightDef,
    InstancedLitBatch, InstancedLitItem, LightingEnvError, LightingEnvFrame, MaterialImage,
    MaterialMaps, PointLightDef, SkyDef, SpotLightDef, MAX_DIR_LIGHTS, MAX_POINT_LIGHTS,
    MAX_SPOT_LIGHTS,
};
pub use pipeline::{sample_light, LightDef, MeshInstance, MeshPipeline, MeshStore, Render3dStats};
pub use postfx::{PostFxCinematicDef, PostFxDef, ToneMapping};
pub use procedural::{
    cylinder_mesh, generate_primitive, ground_mesh, PrimitiveKind, PrimitiveSpec, ProceduralError,
    CYLINDER_POSITIONS, MAX_PRIMITIVE_SEGMENTS,
};
pub use procedural_pbr::{ProceduralMaterialPreset, ProceduralPbrBaker, ProceduralPbrSpec};
