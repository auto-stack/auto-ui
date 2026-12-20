//! W1-2 Multi-light, Procedural Preetham Sky, Analytical IBL, and Fog/HeightFog
//! GPU pipeline (`age3d.lighting-env.v1`, PLAN-164 T-04).

use crate::renderer::error::RendererError;
use crate::renderer::UploadCounters;
use glam::{Mat4, Vec3};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;

use super::clustered_lights::ClusteredLightGrid;
use super::compute_particles::{ComputeParticlesDraw, ComputeParticlesGpu};
use super::ibl::{IblBakeSpec, IblEnvironment, IblGpu};
use super::splat::{SplatGpu, SplatSpec};
use super::custom_material::{CustomMaterialCompileStatus, CustomMaterialGpu, CustomMaterialPreset, CustomMaterialSpec};
use super::transmission::{TransmissionGpu, TransmissionSpec};
use super::instancing::{MAX_INSTANCED_BATCH, MAX_SURFACE_INSTANCES};
use super::pipeline::{MeshStore, Render3dStats};
use super::postfx::{PostFxDef, PostFxGpu, HDR_FORMAT};
use super::skinning::{DeformDraw, SkinningGpu};

pub const MAX_DIR_LIGHTS: usize = 4;
pub const MAX_POINT_LIGHTS: usize = 16;
pub const MAX_SPOT_LIGHTS: usize = 8;
const INSTANCE_LIT_STRIDE_BYTES: usize = 128; // Mat4 (64) + color (16) + pbr (16) + emissive (16) + uv_params (16)
const UNIFORM_BYTES: u64 = 1824;
const SKY_UNIFORM_BYTES: u64 = 144;
const SHADOW_MAP_SIZE: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalShadowDef {
    pub center: Vec3,
    pub radius: f32,
    pub bias: f32,
    pub strength: f32,
}

impl DirectionalShadowDef {
    pub fn admit(center: Vec3, radius: f32, bias: f32, strength: f32) -> Result<Self, LightingEnvError> {
        if !center.is_finite() || ![radius, bias, strength].into_iter().all(f32::is_finite) {
            return Err(LightingEnvError::Invalid("directional shadow fields must be finite"));
        }
        if !(0.5..=super::light::SHADOW_RADIUS_MAX).contains(&radius) {
            return Err(LightingEnvError::Invalid("directional shadow radius must be in [0.5, 32]"));
        }
        if !(0.0..=super::light::SHADOW_BIAS_MAX).contains(&bias) {
            return Err(LightingEnvError::Invalid("directional shadow bias must be in [0, 0.01]"));
        }
        if !(0.0..=1.0).contains(&strength) {
            return Err(LightingEnvError::Invalid("directional shadow strength must be in [0, 1]"));
        }
        Ok(Self { center, radius, bias, strength })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LightingEnvError {
    Invalid(&'static str),
    Budget(&'static str),
    MissingMesh(String),
    Shader(String),
}

impl std::fmt::Display for LightingEnvError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(msg) => write!(out, "invalid lighting-env input: {msg}"),
            Self::Budget(msg) => write!(out, "lighting-env budget exceeded: {msg}"),
            Self::MissingMesh(key) => write!(out, "missing mesh in store: {key}"),
            Self::Shader(msg) => write!(out, "lighting-env shader error: {msg}"),
        }
    }
}

impl std::error::Error for LightingEnvError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HemisphereLightDef {
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub energy: f32,
}

impl HemisphereLightDef {
    pub fn admit(
        sky_color: [f32; 3],
        ground_color: [f32; 3],
        energy: f32,
    ) -> Result<Self, LightingEnvError> {
        if !sky_color
            .into_iter()
            .chain(ground_color)
            .chain([energy])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("hemisphere light fields must be finite"));
        }
        if !(0.0..=8.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("hemisphere light energy must be in [0, 8]"));
        }
        Ok(Self {
            sky_color,
            ground_color,
            energy,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirLightDef {
    pub dir_to_light: Vec3,
    pub color: [f32; 3],
    pub energy: f32,
}

impl DirLightDef {
    pub fn admit(direction: [f32; 3], color: [f32; 3], energy: f32) -> Result<Self, LightingEnvError> {
        let dir = Vec3::from_array(direction);
        if !dir.is_finite() || !color.into_iter().chain([energy]).all(f32::is_finite) {
            return Err(LightingEnvError::Invalid("directional light fields must be finite"));
        }
        if dir.length_squared() <= 1e-8 {
            return Err(LightingEnvError::Invalid("directional light direction must be non-zero"));
        }
        if !(0.0..=8.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("directional light energy must be in [0, 8]"));
        }
        Ok(Self {
            dir_to_light: dir.normalize(),
            color,
            energy,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLightDef {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub energy: f32,
    pub distance: f32,
    pub decay: f32,
}

impl PointLightDef {
    pub fn admit(
        position: [f32; 3],
        color: [f32; 3],
        energy: f32,
        distance: f32,
        decay: f32,
    ) -> Result<Self, LightingEnvError> {
        if !position
            .into_iter()
            .chain(color)
            .chain([energy, distance, decay])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("point light fields must be finite"));
        }
        if !(0.0..=100.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("point light energy must be in [0, 100]"));
        }
        if distance < 0.0 || !(0.0..=4.0).contains(&decay) {
            return Err(LightingEnvError::Invalid("point light distance/decay out of domain"));
        }
        Ok(Self {
            position,
            color,
            energy,
            distance,
            decay,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpotLightDef {
    pub position: [f32; 3],
    pub dir_from_light: Vec3,
    pub color: [f32; 3],
    pub energy: f32,
    pub distance: f32,
    pub decay: f32,
    pub cos_inner: f32,
    pub cos_outer: f32,
}

impl SpotLightDef {
    #[allow(clippy::too_many_arguments)]
    pub fn admit(
        position: [f32; 3],
        target: [f32; 3],
        color: [f32; 3],
        energy: f32,
        distance: f32,
        decay: f32,
        angle: f32,
        penumbra: f32,
    ) -> Result<Self, LightingEnvError> {
        if !position
            .into_iter()
            .chain(target)
            .chain(color)
            .chain([energy, distance, decay, angle, penumbra])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("spot light fields must be finite"));
        }
        let dir = Vec3::from_array(target) - Vec3::from_array(position);
        if dir.length_squared() <= 1e-8 {
            return Err(LightingEnvError::Invalid("spot light target must differ from position"));
        }
        if !(0.0..=100.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("spot light energy must be in [0, 100]"));
        }
        if distance < 0.0 || !(0.0..=4.0).contains(&decay) {
            return Err(LightingEnvError::Invalid("spot light distance/decay out of domain"));
        }
        if !(0.001..=1.569).contains(&angle) || !(0.0..=1.0).contains(&penumbra) {
            return Err(LightingEnvError::Invalid("spot light angle/penumbra out of domain"));
        }
        let cos_outer = angle.cos();
        let cos_inner = (angle * (1.0 - penumbra)).cos();
        Ok(Self {
            position,
            dir_from_light: dir.normalize(),
            color,
            energy,
            distance,
            decay,
            cos_inner,
            cos_outer,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyDef {
    pub sun_direction: Vec3,
    pub turbidity: f32,
    pub rayleigh: f32,
    pub mie_coefficient: f32,
    pub mie_directional_g: f32,
    pub exposure: f32,
}

impl SkyDef {
    pub fn admit(
        sun_direction: [f32; 3],
        turbidity: f32,
        rayleigh: f32,
        mie_coefficient: f32,
        mie_directional_g: f32,
        exposure: f32,
    ) -> Result<Self, LightingEnvError> {
        let dir = Vec3::from_array(sun_direction);
        if !dir.is_finite()
            || ![turbidity, rayleigh, mie_coefficient, mie_directional_g, exposure]
                .into_iter()
                .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("sky fields must be finite"));
        }
        if dir.length_squared() <= 1e-8 {
            return Err(LightingEnvError::Invalid("sky sun_direction must be non-zero"));
        }
        if !(1.0..=20.0).contains(&turbidity)
            || !(0.0..=10.0).contains(&rayleigh)
            || !(0.0..=0.1).contains(&mie_coefficient)
            || !(0.0..=0.999).contains(&mie_directional_g)
            || !(0.01..=4.0).contains(&exposure)
        {
            return Err(LightingEnvError::Invalid("sky parameters out of domain"));
        }
        Ok(Self {
            sun_direction: dir.normalize(),
            turbidity,
            rayleigh,
            mie_coefficient,
            mie_directional_g,
            exposure,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvLightKind {
    Room = 1,
    Sky = 2,
    Studio = 3,
}

impl EnvLightKind {
    pub fn parse(kind: &str) -> Result<Self, LightingEnvError> {
        match kind {
            "room" => Ok(Self::Room),
            "sky" => Ok(Self::Sky),
            "studio" => Ok(Self::Studio),
            _ => Err(LightingEnvError::Invalid("envLight kind must be room, sky, or studio")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvLightDef {
    pub kind: EnvLightKind,
    pub intensity: f32,
    pub sky_color: [f32; 3],
    pub horizon_color: [f32; 3],
    pub ground_color: [f32; 3],
}

impl EnvLightDef {
    pub fn admit(
        kind: &str,
        intensity: f32,
        sky_color: [f32; 3],
        horizon_color: [f32; 3],
        ground_color: [f32; 3],
    ) -> Result<Self, LightingEnvError> {
        let kind = EnvLightKind::parse(kind)?;
        if !sky_color
            .into_iter()
            .chain(horizon_color)
            .chain(ground_color)
            .chain([intensity])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("envLight fields must be finite"));
        }
        if !(0.0..=4.0).contains(&intensity) {
            return Err(LightingEnvError::Invalid("envLight intensity must be in [0, 4]"));
        }
        Ok(Self {
            kind,
            intensity,
            sky_color,
            horizon_color,
            ground_color,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FogMode {
    Linear = 1,
    Exp2 = 2,
    Height = 3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogDef {
    pub mode: FogMode,
    pub color: [f32; 3],
    pub param_a: f32, // near or height_min
    pub param_b: f32, // far or height_max
    pub density: f32,
}

impl FogDef {
    pub fn admit(
        mode: &str,
        color: [f32; 3],
        near: f32,
        far: f32,
        density: f32,
        height_min: f32,
        height_max: f32,
    ) -> Result<Self, LightingEnvError> {
        if !color
            .into_iter()
            .chain([near, far, density, height_min, height_max])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("fog fields must be finite"));
        }
        let mode_enum = match mode {
            "linear" => FogMode::Linear,
            "exp2" => FogMode::Exp2,
            "height" => FogMode::Height,
            _ => return Err(LightingEnvError::Invalid("fog mode must be linear, exp2, or height")),
        };
        if !(0.0..=2.0).contains(&density) {
            return Err(LightingEnvError::Invalid("fog density must be in [0, 2]"));
        }
        match mode_enum {
            FogMode::Linear => {
                if near < 0.0 || near >= far {
                    return Err(LightingEnvError::Invalid("linear fog requires 0 <= near < far"));
                }
                Ok(Self {
                    mode: mode_enum,
                    color,
                    param_a: near,
                    param_b: far,
                    density,
                })
            }
            FogMode::Exp2 => Ok(Self {
                mode: mode_enum,
                color,
                param_a: near,
                param_b: far,
                density,
            }),
            FogMode::Height => {
                if height_min >= height_max {
                    return Err(LightingEnvError::Invalid("height fog requires height_min < height_max"));
                }
                Ok(Self {
                    mode: mode_enum,
                    color,
                    param_a: height_min,
                    param_b: height_max,
                    density,
                })
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BlendMode {
    #[default]
    Opaque = 0,
    Normal = 1,
    Additive = 2,
    Multiply = 3,
}

impl BlendMode {
    pub fn parse(mode: &str) -> Result<Self, LightingEnvError> {
        match mode {
            "opaque" => Ok(Self::Opaque),
            "normal" => Ok(Self::Normal),
            "additive" => Ok(Self::Additive),
            "multiply" => Ok(Self::Multiply),
            _ => Err(LightingEnvError::Invalid(
                "blending must be opaque, normal, additive, or multiply",
            )),
        }
    }

    pub fn is_blended(self) -> bool {
        self != Self::Opaque
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    pub srgb: bool,
    pub sha256: String,
}

impl MaterialImage {
    pub fn admit(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        srgb: bool,
    ) -> Result<Self, LightingEnvError> {
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err(LightingEnvError::Invalid(
                "material texture dimensions must be in 1..=4096",
            ));
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4));
        if expected != Some(rgba.len()) {
            return Err(LightingEnvError::Invalid("material texture RGBA payload length mismatch"));
        }
        let mut hasher = Sha256::new();
        hasher.update(width.to_le_bytes());
        hasher.update(height.to_le_bytes());
        hasher.update([u8::from(srgb)]);
        hasher.update(&rgba);
        let sha256 = format!("{:x}", hasher.finalize());
        Ok(Self {
            width,
            height,
            rgba: Arc::new(rgba),
            srgb,
            sha256,
        })
    }

    pub fn from_png_bytes(bytes: &[u8], srgb: bool) -> Result<Self, LightingEnvError> {
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .map_err(|_| LightingEnvError::Invalid("material texture PNG decode failed"))?;
        let rgba = img.into_rgba8();
        let (width, height) = rgba.dimensions();
        Self::admit(width, height, rgba.into_raw(), srgb)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialMaps {
    pub albedo: Option<MaterialImage>,
    pub normal: Option<MaterialImage>,
    pub roughness: Option<MaterialImage>,
    pub metallic: Option<MaterialImage>,
    pub emissive: Option<MaterialImage>,
    pub ao_in_roughness_r: bool,
}

impl MaterialMaps {
    pub fn is_empty(&self) -> bool {
        self.albedo.is_none()
            && self.normal.is_none()
            && self.roughness.is_none()
            && self.metallic.is_none()
            && self.emissive.is_none()
    }

    pub fn with_ao_in_roughness_r(mut self, enabled: bool) -> Self {
        self.ao_in_roughness_r = enabled;
        self
    }

    fn flags(&self, blending: BlendMode) -> u32 {
        let mut f = 0u32;
        if self.albedo.is_some() {
            f |= 1;
        }
        if self.normal.is_some() {
            f |= 2;
        }
        if self.roughness.is_some() {
            f |= 4;
        }
        if self.metallic.is_some() {
            f |= 8;
        }
        if self.emissive.is_some() {
            f |= 16;
        }
        if blending == BlendMode::Multiply {
            f |= 32;
        }
        if self.ao_in_roughness_r && self.roughness.is_some() {
            f |= 1024;
        }
        f
    }

    fn cache_key(&self) -> String {
        fn slot(img: &Option<MaterialImage>) -> &str {
            match img {
                Some(i) => i.sha256.as_str(),
                None => "-",
            }
        }
        format!(
            "{}:{}:{}:{}:{}",
            slot(&self.albedo),
            slot(&self.normal),
            slot(&self.roughness),
            slot(&self.metallic),
            slot(&self.emissive)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstancedLitItem {
    pub model: Mat4,
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub normal_scale: f32,
    pub uv_scale: [f32; 2],
    pub triplanar_scale: f32,
}

impl Default for InstancedLitItem {
    fn default() -> Self {
        Self {
            model: Mat4::IDENTITY,
            color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            emissive: [0.0; 3],
            normal_scale: 1.0,
            uv_scale: [1.0, 1.0],
            triplanar_scale: 0.0,
        }
    }
}

impl InstancedLitItem {
    pub fn admit(
        model: Mat4,
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
        emissive: [f32; 3],
    ) -> Result<Self, LightingEnvError> {
        if !model
            .to_cols_array()
            .into_iter()
            .chain(color)
            .chain(emissive)
            .chain([metallic, roughness])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("instance fields must be finite"));
        }
        if !(0.0..=1.0).contains(&color[3])
            || !(0.0..=1.0).contains(&metallic)
            || !(0.04..=1.0).contains(&roughness)
        {
            return Err(LightingEnvError::Invalid("instance alpha/metallic/roughness out of range"));
        }
        Ok(Self {
            model,
            color,
            metallic,
            roughness,
            emissive,
            normal_scale: 1.0,
            uv_scale: [1.0, 1.0],
            triplanar_scale: 0.0,
        })
    }

    pub fn with_normal_scale(mut self, normal_scale: f32) -> Result<Self, LightingEnvError> {
        if !normal_scale.is_finite() || !(0.0..=4.0).contains(&normal_scale) {
            return Err(LightingEnvError::Invalid("normal_scale must be in [0, 4]"));
        }
        self.normal_scale = normal_scale;
        Ok(self)
    }

    pub fn with_uv_scale(mut self, uv_scale: [f32; 2]) -> Result<Self, LightingEnvError> {
        if !uv_scale.into_iter().all(|v| v.is_finite() && v > 0.0 && v <= 64.0) {
            return Err(LightingEnvError::Invalid("uv_scale must be in (0, 64]"));
        }
        self.uv_scale = uv_scale;
        Ok(self)
    }

    pub fn with_triplanar_scale(mut self, triplanar_scale: f32) -> Result<Self, LightingEnvError> {
        if !triplanar_scale.is_finite() || !(0.0..=16.0).contains(&triplanar_scale) {
            return Err(LightingEnvError::Invalid("triplanar_scale must be in [0, 16]"));
        }
        self.triplanar_scale = triplanar_scale;
        Ok(self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstancedLitBatch {
    pub mesh: (String, String),
    pub items: Vec<InstancedLitItem>,
    pub transparent: bool,
    pub blending: BlendMode,
    pub maps: MaterialMaps,
    pub double_sided: bool,
    pub alpha_mask: bool,
    view_space: bool,
    wet_surface: bool,
    skin_scatter: bool,
    skin_closeup: bool,
    eye_optics: bool,
    dermis: bool,
    cornea_v2: bool,
    character_surface: u32,
    billboards: bool,
    deformation: Option<DeformDraw>,
}

impl InstancedLitBatch {
    pub fn admit(
        mesh: (String, String),
        items: Vec<InstancedLitItem>,
    ) -> Result<Self, LightingEnvError> {
        if items.is_empty() {
            return Err(LightingEnvError::Invalid("instanced batch cannot be empty"));
        }
        if items.len() > MAX_INSTANCED_BATCH {
            return Err(LightingEnvError::Budget("instanced batch exceeds 16384 instances"));
        }
        Ok(Self {
            mesh,
            items,
            transparent: false,
            blending: BlendMode::Opaque,
            maps: MaterialMaps::default(),
            double_sided: false,
            alpha_mask: false,
            view_space: false,
            wet_surface: false,
            skin_scatter: false,
            skin_closeup: false,
            eye_optics: false,
            dermis: false,
            cornea_v2: false,
            character_surface: 0,
            billboards: false,
            deformation: None,
        })
    }

    pub fn with_double_sided(mut self, double_sided: bool) -> Self {
        self.double_sided = double_sided;
        self
    }

    pub fn with_alpha_mask(mut self, alpha_mask: bool) -> Self {
        self.alpha_mask = alpha_mask;
        self
    }

    pub fn with_material(
        mut self,
        transparent: bool,
        blending: BlendMode,
        maps: MaterialMaps,
    ) -> Self {
        self.transparent = transparent || blending.is_blended();
        self.blending = if self.transparent && blending == BlendMode::Opaque {
            BlendMode::Normal
        } else {
            blending
        };
        self.maps = maps;
        self
    }

    pub(super) fn with_billboards(mut self) -> Self {
        self.billboards = true;
        self
    }

    /// Interpret ORM alpha as a mask for wrapped diffuse lighting.
    pub fn with_skin_scatter(mut self, enabled: bool) -> Self {
        self.skin_scatter = enabled;
        self
    }
    /// Dielectric skin on any UV chart. ORM blue is thinness, alpha is
    /// coverage. Use a standard tangent-space normal map for surface detail.
    pub fn with_skin_closeup(mut self, enabled: bool) -> Self {
        self.skin_closeup = enabled;
        self.eye_optics &= enabled;
        self.dermis &= enabled;
        self.cornea_v2 &= enabled;
        self
    }
    /// Opt in to the V10 eye chart on a dielectric close-up skin.
    pub fn with_eye_optics(mut self, enabled: bool) -> Self {
        self.eye_optics = enabled && self.skin_closeup;
        self.cornea_v2 &= self.eye_optics;
        self
    }
    /// Select the regional dermal response only on close-up skin texels.
    pub fn with_dermis(mut self, enabled: bool) -> Self {
        self.dermis = enabled && self.skin_closeup;
        self.cornea_v2 &= self.dermis;
        self
    }
    /// Use the V12 eye island's packed optical controls on a close-up dermis.
    pub fn with_cornea_v2(mut self, enabled: bool) -> Self {
        self.cornea_v2 = enabled && self.eye_optics && self.dermis;
        self
    }
    /// Enable only for meshes that carry the AGE portrait UV layout.
    pub fn with_character_surface(mut self, complexion: bool, groom: bool) -> Self {
        self.character_surface = (u32::from(complexion) << 13) | (u32::from(groom) << 14);
        self
    }
    /// Receive the frame's horizontal reflection. Mark only coplanar ground batches.
    /// The roughness map controls the distribution of shallow puddles.
    pub fn with_wet_surface(mut self) -> Self {
        self.wet_surface = true;
        self
    }

    pub fn with_view_space(mut self, view_space: bool) -> Self {
        self.view_space = view_space;
        self
    }

    pub fn set_view_space(&mut self, view_space: bool) {
        self.view_space = view_space;
    }

    pub fn with_deformation(mut self, deformation: DeformDraw) -> Self {
        self.deformation = Some(deformation);
        self
    }

    /// Update an animated batch without cloning the instance array or material.
    pub fn set_deformation(&mut self, deformation: DeformDraw) {
        self.deformation = Some(deformation);
    }

    pub fn deformation(&self) -> Option<&DeformDraw> {
        self.deformation.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightingEnvFrame {
    pub eye_pos: Vec3,
    pub camera_vp: Option<Mat4>,
    pub hemisphere: Option<HemisphereLightDef>,
    pub directionals: Vec<DirLightDef>,
    pub points: Vec<PointLightDef>,
    pub spots: Vec<SpotLightDef>,
    pub sky: Option<SkyDef>,
    pub env: Option<EnvLightDef>,
    pub fog: Option<FogDef>,
    pub batches: Vec<InstancedLitBatch>,
    pub total_instances: usize,
    pub postfx: Option<PostFxDef>,
    pub clustered_lights: Vec<PointLightDef>,
    pub clustered_far: f32,
    pub compute_particles: Vec<ComputeParticlesDraw>,
    pub custom_batches: Vec<CustomMaterialSpec>,
    pub custom_time: f32,
    pub transmission_batches: Vec<TransmissionSpec>,
    pub splat_batches: Vec<SplatSpec>,
    pub directional_shadow: Option<DirectionalShadowDef>,
    pub stylized_cel_rim: f32,
    pub pmrem_ibl: bool,
    pub world_weathering: f32,
    pub view_vp: Option<Mat4>,
    wet_plane: Option<[f32; 3]>,
    clouds: [f32; 2],
    shadow_size: u32,
    shaft_strength: f32,
}

impl LightingEnvFrame {
    #[allow(clippy::too_many_arguments)]
    pub fn admit(
        eye_pos: Vec3,
        camera_vp: Option<Mat4>,
        hemisphere: Option<HemisphereLightDef>,
        directionals: Vec<DirLightDef>,
        points: Vec<PointLightDef>,
        spots: Vec<SpotLightDef>,
        sky: Option<SkyDef>,
        env: Option<EnvLightDef>,
        fog: Option<FogDef>,
        batches: Vec<InstancedLitBatch>,
    ) -> Result<Self, LightingEnvError> {
        if !eye_pos.is_finite() {
            return Err(LightingEnvError::Invalid("camera eye must be finite"));
        }
        if let Some(vp) = &camera_vp {
            if !vp.to_cols_array().into_iter().all(f32::is_finite) {
                return Err(LightingEnvError::Invalid("camera_vp must be finite"));
            }
        }
        if directionals.len() > MAX_DIR_LIGHTS {
            return Err(LightingEnvError::Budget("directional lights exceed 4"));
        }
        if points.len() > MAX_POINT_LIGHTS {
            return Err(LightingEnvError::Budget("point lights exceed 16"));
        }
        if spots.len() > MAX_SPOT_LIGHTS {
            return Err(LightingEnvError::Budget("spot lights exceed 8"));
        }
        let total_instances = checked_batch_total(batches.iter())?;
        Ok(Self {
            eye_pos,
            camera_vp,
            hemisphere,
            directionals,
            points,
            spots,
            sky,
            env,
            fog,
            batches,
            total_instances,
            postfx: None,
            clustered_lights: Vec::new(),
            clustered_far: 200.0,
            compute_particles: Vec::new(),
            custom_batches: Vec::new(),
            custom_time: 0.0,
            transmission_batches: Vec::new(),
            splat_batches: Vec::new(),
            directional_shadow: None,
            stylized_cel_rim: 0.0,
            pmrem_ibl: false,
            world_weathering: 0.0,
            view_vp: None,
            wet_plane: None,
            clouds: [0.0; 2],
            shadow_size: SHADOW_MAP_SIZE,
            shaft_strength: 0.0,
        })
    }

    /// Size of the depth map for the first directional light. Limited by
    /// max_texture_dimension_2d on the active adapter.
    pub fn with_shadow_size(mut self, size: u32) -> Result<Self, LightingEnvError> {
        if !size.is_power_of_two() || !(512..=4096).contains(&size) {
            return Err(LightingEnvError::Invalid("shadow map size must be a power of two in [512, 4096]"));
        }
        self.shadow_size = size;
        Ok(self)
    }

    /// Opt into 24 shadow samples per world fragment along the view ray.
    /// Requires fog and a shadow-casting directional light.
    pub fn with_light_shafts(mut self, strength: f32) -> Result<Self, LightingEnvError> {
        if !(0.0..=1.0).contains(&strength) {
            return Err(LightingEnvError::Invalid("light shaft strength must be in [0, 1]"));
        }
        self.shaft_strength = strength;
        Ok(self)
    }

    /// Set the cloud coverage and animation clock for both sky passes.
    pub fn set_clouds(&mut self, coverage: f32, seconds: f32) -> Result<(), LightingEnvError> {
        if !seconds.is_finite() || !(0.0..=1.0).contains(&coverage) {
            return Err(LightingEnvError::Invalid("clouds require finite time and coverage in [0, 1]"));
        }
        self.clouds = [coverage, seconds];
        Ok(())
    }

    /// Render opaque lit geometry and the sky from a reflected camera at half
    /// resolution. View models, particles and transparent objects are excluded.
    pub fn with_wet_plane(mut self, y: f32, strength: f32, seconds: f32) -> Result<Self, LightingEnvError> {
        self.set_wet_plane(y, strength, seconds)?;
        Ok(self)
    }

    pub fn set_wet_plane(&mut self, y: f32, strength: f32, seconds: f32) -> Result<(), LightingEnvError> {
        if !y.is_finite() || !seconds.is_finite() || !(0.0..=1.0).contains(&strength) {
            return Err(LightingEnvError::Invalid("wet plane requires finite height/time and strength in [0, 1]"));
        }
        self.wet_plane = (strength > 0.0).then_some([y, strength, seconds]);
        Ok(())
    }

    pub fn with_view_vp(mut self, view_vp: Option<Mat4>) -> Self {
        self.view_vp = view_vp.filter(|vp| vp.to_cols_array().into_iter().all(f32::is_finite));
        self
    }

    pub fn with_directional_shadow(mut self, shadow: Option<DirectionalShadowDef>) -> Self {
        self.directional_shadow = shadow;
        self
    }

    pub fn with_stylized_cel_rim(mut self, cel_rim: f32) -> Self {
        self.stylized_cel_rim = if cel_rim.is_finite() { cel_rim.clamp(0.0, 1.0) } else { 0.0 };
        self
    }

    pub fn with_pmrem_ibl(mut self, enabled: bool) -> Self {
        self.pmrem_ibl = enabled;
        self
    }

    pub fn with_world_weathering(mut self, strength: f32) -> Self {
        self.world_weathering = if strength.is_finite() {
            strength.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self
    }

    pub fn set_transmission(&mut self, batches: Vec<TransmissionSpec>) {
        self.transmission_batches = batches;
    }

    pub fn set_splat_batches(&mut self, batches: Vec<SplatSpec>) {
        self.splat_batches = batches;
    }

    pub fn set_compute_and_custom(
        &mut self,
        compute_particles: Vec<ComputeParticlesDraw>,
        custom_batches: Vec<CustomMaterialSpec>,
        time: f32,
    ) {
        self.compute_particles = compute_particles;
        self.custom_batches = custom_batches;
        self.custom_time = if time.is_finite() { time } else { 0.0 };
    }

    pub fn with_postfx(mut self, postfx: Option<PostFxDef>) -> Self {
        self.postfx = postfx;
        self
    }

    pub fn with_clustered_lights(
        mut self,
        lights: Vec<PointLightDef>,
        far: f32,
    ) -> Result<Self, LightingEnvError> {
        self.set_clustered_lights(lights, far)?;
        Ok(self)
    }

    pub fn set_clustered_lights(
        &mut self,
        lights: Vec<PointLightDef>,
        far: f32,
    ) -> Result<(), LightingEnvError> {
        if lights.len() > super::clustered_lights::MAX_CLUSTERED_POINT_LIGHTS {
            return Err(LightingEnvError::Budget("clustered point lights exceed 256"));
        }
        self.clustered_lights = lights;
        self.clustered_far = if far.is_finite() && far > 1.0 { far } else { 200.0 };
        Ok(())
    }

    pub fn replace_batch_suffix(&mut self, start: usize, batches: Vec<InstancedLitBatch>) -> Result<(), LightingEnvError> {
        let retained = self.batches.get(..start).ok_or(LightingEnvError::Invalid("lighting batch suffix starts outside the frame"))?;
        let total = checked_batch_total(retained.iter().chain(&batches))?;
        self.batches.truncate(start);
        self.batches.extend(batches);
        self.total_instances = total;
        Ok(())
    }
}

fn checked_batch_total<'a>(batches: impl Iterator<Item = &'a InstancedLitBatch>) -> Result<usize, LightingEnvError> {
    let mut geometry = 0usize;
    let mut particles = 0usize;
    for batch in batches {
        if batch.items.is_empty() {
            return Err(LightingEnvError::Invalid("instanced batch cannot be empty"));
        }
        if batch.items.len() > MAX_INSTANCED_BATCH {
            return Err(LightingEnvError::Budget("instanced batch exceeds 16384 instances"));
        }
        if batch.billboards {
            particles = particles.checked_add(batch.items.len())
                .filter(|n| *n <= super::particles::MAX_SURFACE_PARTICLES)
                .ok_or(LightingEnvError::Budget("particles.surface: particle capacity exceeds 65536"))?;
        } else {
            geometry = geometry.checked_add(batch.items.len())
                .filter(|n| *n <= MAX_SURFACE_INSTANCES)
                .ok_or(LightingEnvError::Budget("surface instances exceed 65536"))?;
        }
    }
    Ok(geometry + particles)
}

struct ReflectionTarget {
    size: [u32; 2],
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    uniform: wgpu::Buffer,
    sky_uniform: wgpu::Buffer,
    sky_bg: wgpu::BindGroup,
    scene_bg: wgpu::BindGroup,
}

pub(super) struct LightingEnvGpu {
    reflection: Option<ReflectionTarget>,
    present_format: wgpu::TextureFormat,
    pipelines: [wgpu::RenderPipeline; 4],
    sky_pipeline: wgpu::RenderPipeline,
    hdr_sky_pipeline: Option<wgpu::RenderPipeline>,
    maps_pipelines: HashMap<(bool, u8, bool, bool), wgpu::RenderPipeline>,
    shader: wgpu::ShaderModule,
    sky_shader: wgpu::ShaderModule,
    scene_layout: wgpu::BindGroupLayout,
    sky_layout: wgpu::BindGroupLayout,
    _empty_layout: wgpu::BindGroupLayout,
    empty_bg: wgpu::BindGroup,
    maps_layout: wgpu::BindGroupLayout,
    maps_pipeline_layout: wgpu::PipelineLayout,
    mat_sampler: wgpu::Sampler,
    _neutral_white_tex: wgpu::Texture,
    neutral_white_view: wgpu::TextureView,
    _neutral_normal_tex: wgpu::Texture,
    neutral_normal_view: wgpu::TextureView,
    neutral_bg: wgpu::BindGroup,
    material_bgs: HashMap<String, (wgpu::BindGroup, Vec<wgpu::Texture>, u64)>,
    bind_group: wgpu::BindGroup,
    sky_bind_group: wgpu::BindGroup,
    uniform_buf: wgpu::Buffer,
    sky_uniform_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    skinning: SkinningGpu,
    clustered_lights_buf: wgpu::Buffer,
    cluster_grid_buf: wgpu::Buffer,
    clustered_lights_cap: usize,
    cluster_grid_cap: usize,
    clustered_active: bool,
    instance_capacity: usize,
    postfx: Option<PostFxGpu>,
    compute_particles: ComputeParticlesGpu,
    splat: SplatGpu,
    custom_materials: CustomMaterialGpu,
    transmission: TransmissionGpu,
    shadow_pass_layout: wgpu::BindGroupLayout,
    shadow_pass_bg: wgpu::BindGroup,
    shadow_pipelines: Option<[wgpu::RenderPipeline; 2]>,
    _dummy_shadow_tex: wgpu::Texture,
    dummy_shadow_view: wgpu::TextureView,
    shadow_tex: Option<wgpu::Texture>,
    shadow_view: Option<wgpu::TextureView>,
    shadow_sampler: wgpu::Sampler,
    _dummy_ibl_cube_tex: wgpu::Texture,
    dummy_ibl_cube_view: wgpu::TextureView,
    _dummy_ibl_lut_tex: wgpu::Texture,
    dummy_ibl_lut_view: wgpu::TextureView,
    ibl_sampler: wgpu::Sampler,
    ibl_gpu: Option<IblGpu>,
    cached_ibl: Option<([u32; 16], IblEnvironment)>,
    ibl_bound: bool,
}

impl LightingEnvGpu {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: wgpu::TextureFormat,
        texture_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, RendererError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d lighting env"),
            source: wgpu::ShaderSource::Wgsl(concat!(
                include_str!("lighting_env.wgsl"), "\n",
                include_str!("particles.wgsl"), "\n", include_str!("skinning.wgsl")
            ).into()),
        });
        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d procedural sky"),
            source: wgpu::ShaderSource::Wgsl(include_str!("sky.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d lighting env uniform"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d sky uniform"),
            size: SKY_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial_cap = 256usize;
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d lighting env storage"),
            size: (initial_cap * INSTANCE_LIT_STRIDE_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let skinning = SkinningGpu::new(device);
        let compute_particles = ComputeParticlesGpu::new(device, target)
            .map_err(|e| RendererError::BadShader { stage: "compute_particles", message: e.to_string() })?;
        let splat = SplatGpu::new(device, target)
            .map_err(|e| RendererError::BadShader { stage: "splat", message: e.to_string() })?;
        let custom_materials = CustomMaterialGpu::new(device, target);
        let transmission = TransmissionGpu::new(device)
            .map_err(|e| RendererError::BadShader { stage: "transmission", message: e.to_string() })?;
        let empty_grid = ClusteredLightGrid::empty();
        let clustered_lights_cap = 16usize;
        let cluster_grid_cap = empty_grid.grid_words.len().max(1);
        let clustered_lights_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d clustered lights storage"),
            size: (clustered_lights_cap * 48) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cluster_grid_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d cluster grid storage"),
            size: (cluster_grid_cap * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grid_bytes: Vec<u8> = empty_grid
            .grid_words
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect();
        queue.write_buffer(&cluster_grid_buf, 0, &grid_bytes);

        let vertex_storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let fragment_storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d lighting env bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                vertex_storage(1),
                vertex_storage(2),
                vertex_storage(3),
                fragment_storage(4),
                fragment_storage(5),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                tex_bgl_entry(12),
            ],
        });
        let shadow_pass_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d shadow pass bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                vertex_storage(1),
                vertex_storage(2),
                vertex_storage(3),
            ],
        });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp3d shadow cmp sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let dummy_shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d dummy shadow depth"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_shadow_view = dummy_shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());
        {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp3d dummy shadow clear"),
            });
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp3d dummy shadow clear pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &dummy_shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            queue.submit([enc.finish()]);
        }
        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d sky bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let ibl_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp3d ibl linear sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let dummy_ibl_cube_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d dummy ibl cube"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let dummy_ibl_zeros = [0u8; 8 * 6];
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &dummy_ibl_cube_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &dummy_ibl_zeros,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
        );
        let dummy_ibl_cube_view = dummy_ibl_cube_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let dummy_ibl_lut_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d dummy ibl brdf lut"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &dummy_ibl_lut_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[0u8; 8],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_ibl_lut_view = dummy_ibl_lut_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = make_scene_bg(
            device,
            &scene_layout,
            &uniform_buf,
            &instance_buf,
            &skinning,
            &clustered_lights_buf,
            &cluster_grid_buf,
            &dummy_shadow_view,
            &shadow_sampler,
            &dummy_ibl_cube_view,
            &dummy_ibl_cube_view,
            &dummy_ibl_lut_view,
            &ibl_sampler,
            &dummy_ibl_lut_view,
        );
        let shadow_pass_bg = make_shadow_pass_bg(
            device,
            &shadow_pass_layout,
            &uniform_buf,
            &instance_buf,
            &skinning,
        );
        let sky_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d sky bg"),
            layout: &sky_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sky_uniform_buf.as_entire_binding(),
            }],
        });

        let plain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d lighting env plain layout"),
            bind_group_layouts: &[&scene_layout],
            push_constant_ranges: &[],
        });
        let textured_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d lighting env textured layout"),
            bind_group_layouts: &[&scene_layout, texture_layout],
            push_constant_ranges: &[],
        });
        let sky_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d sky layout"),
            bind_group_layouts: &[&sky_layout],
            push_constant_ranges: &[],
        });
        let empty_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d lighting env empty bgl"),
            entries: &[],
        });
        let empty_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d lighting env empty bg"),
            layout: &empty_layout,
            entries: &[],
        });
        let maps_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d pbr maps bgl"),
            entries: &[
                tex_bgl_entry(0),
                tex_bgl_entry(1),
                tex_bgl_entry(2),
                tex_bgl_entry(3),
                tex_bgl_entry(4),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let maps_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d lighting env maps layout"),
            bind_group_layouts: &[&scene_layout, &empty_layout, &maps_layout],
            push_constant_ranges: &[],
        });
        let mat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp3d pbr map sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let neutral_white_tex = create_solid_texture(device, queue, "agp3d neutral white", [255, 255, 255, 255], false);
        let neutral_white_view = neutral_white_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let neutral_normal_tex = create_solid_texture(device, queue, "agp3d neutral normal", [128, 128, 255, 255], false);
        let neutral_normal_view = neutral_normal_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let neutral_bg = make_maps_bg(
            device,
            &maps_layout,
            &neutral_white_view,
            &neutral_normal_view,
            &neutral_white_view,
            &neutral_white_view,
            &neutral_white_view,
            &mat_sampler,
        );

        let attrs = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 12,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 24,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 40,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x2,
            },
        ];
        let targets = [Some(wgpu::ColorTargetState {
            format: target,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipelines = std::array::from_fn(|kind| {
            let textured = kind >= 2;
            let double_sided = kind % 2 == 1;
            crate::renderer::record_pipeline_creation();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("agp3d lighting env pipeline"),
                layout: Some(if textured { &textured_layout } else { &plain_layout }),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(if textured { "vs_textured" } else { "vs_plain" }),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: if textured { 48 } else { 40 },
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: if textured { &attrs[..4] } else { &attrs[..3] },
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if textured { "fs_textured" } else { "fs_plain" }),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: if double_sided { None } else { Some(wgpu::Face::Back) },
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        });

        crate::renderer::record_pipeline_creation();
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d sky pipeline"),
            layout: Some(&sky_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: Some("vs_sky"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            primitive: wgpu::PrimitiveState {
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "lighting_env",
                message,
            });
        }

        Ok(Self {
            present_format: target,
            pipelines,
            sky_pipeline,
            hdr_sky_pipeline: None,
            maps_pipelines: HashMap::new(),
            shader,
            sky_shader,
            scene_layout,
            sky_layout,
            _empty_layout: empty_layout,
            empty_bg,
            maps_layout,
            maps_pipeline_layout,
            mat_sampler,
            _neutral_white_tex: neutral_white_tex,
            neutral_white_view,
            _neutral_normal_tex: neutral_normal_tex,
            neutral_normal_view,
            neutral_bg,
            material_bgs: HashMap::new(),
            bind_group,
            sky_bind_group,
            uniform_buf,
            sky_uniform_buf,
            instance_buf,
            skinning,
            clustered_lights_buf,
            cluster_grid_buf,
            clustered_lights_cap,
            cluster_grid_cap,
            clustered_active: false,
            instance_capacity: initial_cap,
            postfx: None,
            compute_particles,
            splat,
            custom_materials,
            transmission,
            shadow_pass_layout,
            shadow_pass_bg,
            shadow_pipelines: None,
            _dummy_shadow_tex: dummy_shadow_tex,
            dummy_shadow_view,
            shadow_tex: None,
            shadow_view: None,
            shadow_sampler,
            _dummy_ibl_cube_tex: dummy_ibl_cube_tex,
            dummy_ibl_cube_view,
            _dummy_ibl_lut_tex: dummy_ibl_lut_tex,
            dummy_ibl_lut_view,
            ibl_sampler,
            ibl_gpu: None,
            cached_ibl: None,
            ibl_bound: false,
            reflection: None,
        })
    }

    fn rebuild_scene_bg(&mut self, device: &wgpu::Device) {
        let (ibl_pref, ibl_irr, ibl_lut, ibl_samp) = match (
            self.ibl_bound,
            self.cached_ibl.as_ref(),
            self.ibl_gpu.as_ref(),
        ) {
            (true, Some((_, env)), Some(ibl)) => (
                &env.prefiltered_cube_view,
                &env.irradiance_cube_view,
                ibl.brdf_lut_view(),
                ibl.sampler(),
            ),
            _ => (
                &self.dummy_ibl_cube_view,
                &self.dummy_ibl_cube_view,
                &self.dummy_ibl_lut_view,
                &self.ibl_sampler,
            ),
        };
        self.bind_group = make_scene_bg(
            device,
            &self.scene_layout,
            &self.uniform_buf,
            &self.instance_buf,
            &self.skinning,
            &self.clustered_lights_buf,
            &self.cluster_grid_buf,
            self.shadow_view.as_ref().unwrap_or(&self.dummy_shadow_view),
            &self.shadow_sampler,
            ibl_pref,
            ibl_irr,
            ibl_lut,
            ibl_samp,
            self.reflection.as_ref().map_or(&self.dummy_ibl_lut_view, |r| &r.color),
        );
        if let Some(r) = &mut self.reflection {
            // The reflected pass cannot sample its own attachment.
            r.scene_bg = make_scene_bg(
                device, &self.scene_layout, &r.uniform, &self.instance_buf, &self.skinning,
                &self.clustered_lights_buf, &self.cluster_grid_buf,
                self.shadow_view.as_ref().unwrap_or(&self.dummy_shadow_view),
                &self.shadow_sampler, ibl_pref, ibl_irr, ibl_lut, ibl_samp, &self.dummy_ibl_lut_view,
            );
        }
        self.shadow_pass_bg = make_shadow_pass_bg(
            device,
            &self.shadow_pass_layout,
            &self.uniform_buf,
            &self.instance_buf,
            &self.skinning,
        );
    }

    fn resize_reflection(&mut self, device: &wgpu::Device, size: Option<[u32; 2]>) -> bool {
        if self.reflection.as_ref().map(|r| r.size) == size {
            return false;
        }
        self.reflection = size.map(|[width, height]| {
            let view = |format, usage| device.create_texture(&wgpu::TextureDescriptor {
                label: Some("AGE planar reflection"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            }).create_view(&Default::default());
            let buffer = |size| device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("AGE mirror camera"),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let sky_uniform = buffer(SKY_UNIFORM_BYTES);
            let sky_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("AGE reflected sky"),
                layout: &self.sky_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: sky_uniform.as_entire_binding() }],
            });
            ReflectionTarget {
                size: [width, height],
                color: view(HDR_FORMAT, wgpu::TextureUsages::TEXTURE_BINDING),
                depth: view(wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::empty()),
                uniform: buffer(UNIFORM_BYTES),
                sky_uniform,
                sky_bg,
                scene_bg: self.bind_group.clone(), // replaced in rebuild_scene_bg
            }
        });
        true
    }

    fn ensure_shadow_resources(&mut self, device: &wgpu::Device, size: u32) -> Result<bool, LightingEnvError> {
        let current = self.shadow_tex.as_ref().is_some_and(|t| t.width() == size);
        if self.shadow_pipelines.is_some() && current {
            return Ok(false);
        }
        let mut bg_dirty = false;
        if !current {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("agp3d dir shadow map"),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.shadow_tex = Some(tex);
            self.shadow_view = Some(view);
            bg_dirty = true;
        }
        if self.shadow_pipelines.is_none() {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("agp3d dir shadow pass layout"),
                bind_group_layouts: &[&self.shadow_pass_layout],
                push_constant_ranges: &[],
            });
            let attrs = [
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 40,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x2,
                },
            ];
            device.push_error_scope(wgpu::ErrorFilter::Validation);
            let mut built = Vec::with_capacity(2);
            for has_uv in [false, true] {
                crate::renderer::record_pipeline_creation();
                built.push(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("agp3d dir shadow pipeline"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &self.shader,
                        entry_point: Some(if has_uv { "vs_shadow_textured" } else { "vs_shadow_plain" }),
                        compilation_options: Default::default(),
                        buffers: &[wgpu::VertexBufferLayout {
                            array_stride: if has_uv { 48 } else { 40 },
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: if has_uv { &attrs[..4] } else { &attrs[..3] },
                        }],
                    },
                    fragment: None,
                    primitive: wgpu::PrimitiveState {
                        front_face: wgpu::FrontFace::Ccw,
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: true,
                        depth_compare: wgpu::CompareFunction::Less,
                        stencil: Default::default(),
                        bias: wgpu::DepthBiasState {
                            constant: 2,
                            slope_scale: 2.0,
                            clamp: 0.0,
                        },
                    }),
                    multisample: Default::default(),
                    multiview: None,
                    cache: None,
                }));
            }
            if let Some(msg) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
                return Err(LightingEnvError::Shader(msg));
            }
            let p1 = built.pop().unwrap();
            let p0 = built.pop().unwrap();
            self.shadow_pipelines = Some([p0, p1]);
        }
        Ok(bg_dirty)
    }

    pub fn custom_material_status(
        &self,
        id: &str,
        preset: CustomMaterialPreset,
    ) -> Option<CustomMaterialCompileStatus> {
        self.custom_materials.status(id, preset)
    }

    pub fn compute_particles_dispatches(&self, id: &str) -> u64 {
        self.compute_particles.dispatch_count(id)
    }

    pub fn splat_count(&self, id: &str) -> u32 {
        self.splat.splat_count(id)
    }

    pub fn splat_radix_dispatches(&self, id: &str) -> u32 {
        self.splat.radix_dispatches(id)
    }

    pub(super) fn buffer_bytes(&self) -> u64 {
        let maps_bytes: u64 = self.material_bgs.values().map(|(_, _, b)| *b).sum();
        let pf_bytes = self.postfx.as_ref().map_or(0, PostFxGpu::buffer_bytes);
        let ibl_bytes = self.cached_ibl.as_ref().map_or(0, |(_, e)| e.byte_size);
        self.uniform_buf.size()
            + self.sky_uniform_buf.size()
            + self.instance_buf.size()
            + self.skinning.buffer_bytes()
            + maps_bytes
            + pf_bytes
            + ibl_bytes
            + self.reflection.as_ref().map_or(0, |r| {
                u64::from(r.size[0]) * u64::from(r.size[1]) * 12 + UNIFORM_BYTES + SKY_UNIFORM_BYTES
            })
    }

    fn ensure_maps_pipeline(
        &mut self,
        device: &wgpu::Device,
        hdr: bool,
        blend: BlendMode,
        double_sided: bool,
        has_uv: bool,
    ) -> Result<(), LightingEnvError> {
        let key = (hdr, blend as u8, double_sided, has_uv);
        if self.maps_pipelines.contains_key(&key) {
            return Ok(());
        }
        let target_fmt = if hdr { HDR_FORMAT } else { self.present_format };
        let blend_state = match blend {
            BlendMode::Opaque => None,
            BlendMode::Normal => Some(wgpu::BlendState::ALPHA_BLENDING),
            BlendMode::Additive => Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Max,
                },
            }),
            BlendMode::Multiply => Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Dst,
                    dst_factor: wgpu::BlendFactor::Zero,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            }),
        };
        let attrs = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 12,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 24,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 40,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x2,
            },
        ];
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d lighting env maps pipeline"),
            layout: Some(&self.maps_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some(if has_uv { "vs_textured" } else { "vs_plain" }),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: if has_uv { 48 } else { 40 },
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: if has_uv { &attrs[..4] } else { &attrs[..3] },
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fs_maps"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_fmt,
                    blend: blend_state,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: if double_sided { None } else { Some(wgpu::Face::Back) },
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: !blend.is_blended(),
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        if let Some(msg) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(LightingEnvError::Shader(msg));
        }
        self.maps_pipelines.insert(key, pipeline);
        Ok(())
    }

    fn ensure_hdr_sky_pipeline(&mut self, device: &wgpu::Device) -> Result<(), LightingEnvError> {
        if self.hdr_sky_pipeline.is_some() {
            return Ok(());
        }
        let sky_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d hdr sky layout"),
            bind_group_layouts: &[&self.sky_layout],
            push_constant_ranges: &[],
        });
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d hdr sky pipeline"),
            layout: Some(&sky_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.sky_shader,
                entry_point: Some("vs_sky"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.sky_shader,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        if let Some(msg) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(LightingEnvError::Shader(msg));
        }
        self.hdr_sky_pipeline = Some(pipe);
        Ok(())
    }

    fn ensure_material_bg(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        maps: &MaterialMaps,
        uploads: &UploadCounters,
    ) -> Option<String> {
        if maps.is_empty() {
            return None;
        }
        let key = maps.cache_key();
        if self.material_bgs.contains_key(&key) {
            return Some(key);
        }
        let mut owned_tex = Vec::new();
        let mut bytes = 0u64;
        let mut upload_slot = |opt: &Option<MaterialImage>, label: &str, kind: MipKind| -> Option<wgpu::TextureView> {
            opt.as_ref().map(|img| {
                let effective_kind = if img.srgb { MipKind::SrgbColor } else { kind };
                let mip_levels = build_rgba8_mip_chain(img.width, img.height, &img.rgba, effective_kind);
                let fmt = if img.srgb {
                    wgpu::TextureFormat::Rgba8UnormSrgb
                } else {
                    wgpu::TextureFormat::Rgba8Unorm
                };
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: img.width,
                        height: img.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: mip_levels.len() as u32,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: fmt,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                for (mip_level, (mw, mh, data)) in mip_levels.iter().enumerate() {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &tex,
                            mip_level: mip_level as u32,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        data,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(4 * *mw),
                            rows_per_image: Some(*mh),
                        },
                        wgpu::Extent3d {
                            width: *mw,
                            height: *mh,
                            depth_or_array_layers: 1,
                        },
                    );
                    uploads.record(data.len() as u64);
                    bytes += data.len() as u64;
                }
                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                owned_tex.push(tex);
                view
            })
        };

        let alb_v = upload_slot(&maps.albedo, "agp3d pbr albedo", MipKind::SrgbColor);
        let nrm_v = upload_slot(&maps.normal, "agp3d pbr normal", MipKind::NormalTangent);
        let rgh_v = upload_slot(&maps.roughness, "agp3d pbr roughness", MipKind::LinearData);
        // Packed ORM is shared by both slots, including the full mip chain.
        let met_v = match (&maps.roughness, &maps.metallic) {
            (Some(r), Some(m)) if r.sha256 == m.sha256 => rgh_v.clone(),
            _ => upload_slot(&maps.metallic, "agp3d pbr metallic", MipKind::LinearData),
        };
        let ems_v = upload_slot(&maps.emissive, "agp3d pbr emissive", MipKind::SrgbColor);

        let bg = make_maps_bg(
            device,
            &self.maps_layout,
            alb_v.as_ref().unwrap_or(&self.neutral_white_view),
            nrm_v.as_ref().unwrap_or(&self.neutral_normal_view),
            rgh_v.as_ref().unwrap_or(&self.neutral_white_view),
            met_v.as_ref().unwrap_or(&self.neutral_white_view),
            ems_v.as_ref().unwrap_or(&self.neutral_white_view),
            &self.mat_sampler,
        );
        self.material_bgs.insert(key.clone(), (bg, owned_tex, bytes));
        Some(key)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        depth_tex: &wgpu::Texture,
        depth_view: &wgpu::TextureView,
        clear: [f32; 4],
        default_vp: &Mat4,
        store: &MeshStore,
        frame: &LightingEnvFrame,
        uploads: &UploadCounters,
    ) -> Result<Render3dStats, LightingEnvError> {
        let mut total = 0usize;
        let mut active_particles = 0usize;
        let mut resolved_meshes = Vec::with_capacity(frame.batches.len());
        for batch in &frame.batches {
            let Some(mesh) = store.get(&batch.mesh.0, &batch.mesh.1) else {
                return Err(LightingEnvError::MissingMesh(format!(
                    "{}:{}",
                    batch.mesh.0, batch.mesh.1
                )));
            };
            if !batch.maps.is_empty() && !mesh.has_uv {
                return Err(LightingEnvError::Invalid(
                    "material maps require mesh uploaded with UV coordinates",
                ));
            }
            resolved_meshes.push(mesh);
            if batch.billboards {
                active_particles += batch.items.len();
            }
            total += batch.items.len();
        }
        if active_particles > super::particles::MAX_SURFACE_PARTICLES {
            return Err(LightingEnvError::Budget("particles.surface: particle capacity exceeds 65536"));
        }
        if total - active_particles > MAX_SURFACE_INSTANCES {
            return Err(LightingEnvError::Budget("surface instances exceed 65536"));
        }

        let active_vp = frame.camera_vp.as_ref().unwrap_or(default_vp);
        let mut cluster_buffers_changed = false;
        if !frame.clustered_lights.is_empty() {
            let grid = ClusteredLightGrid::build(
                &frame.clustered_lights,
                *active_vp,
                frame.eye_pos,
                width,
                height,
                frame.clustered_far,
            )?;
            if frame.clustered_lights.len() > self.clustered_lights_cap {
                let next_cap = frame.clustered_lights.len().next_power_of_two();
                self.clustered_lights_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("agp3d clustered lights storage"),
                    size: (next_cap * 48) as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.clustered_lights_cap = next_cap;
                cluster_buffers_changed = true;
            }
            if grid.grid_words.len() > self.cluster_grid_cap {
                let next_cap = grid.grid_words.len().next_power_of_two();
                self.cluster_grid_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("agp3d cluster grid storage"),
                    size: (next_cap * 4) as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.cluster_grid_cap = next_cap;
                cluster_buffers_changed = true;
            }
            queue.write_buffer(&self.clustered_lights_buf, 0, &grid.lights_bytes);
            let grid_bytes: Vec<u8> = grid
                .grid_words
                .iter()
                .flat_map(|w| w.to_le_bytes())
                .collect();
            queue.write_buffer(&self.cluster_grid_buf, 0, &grid_bytes);
            uploads.record((grid.lights_bytes.len() + grid_bytes.len()) as u64);
            self.clustered_active = true;
        } else if self.clustered_active {
            let zero = 0u32.to_le_bytes();
            queue.write_buffer(&self.cluster_grid_buf, 12, &zero);
            self.clustered_active = false;
        }

        let (deform_poses, skin_buffers_changed) = self.skinning.stage(
            device, queue, frame.batches.iter().map(|batch| batch.deformation.as_ref()), uploads,
        )?;
        let resize_instances = total > self.instance_capacity;
        if resize_instances {
            let next_cap = total.next_power_of_two();
            self.instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("agp3d lighting env storage"),
                size: (next_cap * INSTANCE_LIT_STRIDE_BYTES) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.instance_capacity = next_cap;
        }
        let want_shadow = frame.directional_shadow.is_some() && !frame.directionals.is_empty();
        let shadow_size = frame.shadow_size.min(device.limits().max_texture_dimension_2d);
        let shadow_bg_dirty = if want_shadow {
            self.ensure_shadow_resources(device, shadow_size)?
        } else {
            false
        };
        let mut ibl_bg_dirty = false;
        if let Some(env) = frame.env.as_ref().filter(|_| frame.pmrem_ibl) {
            if self.ibl_gpu.is_none() {
                let ibl = IblGpu::new_from_device(device, queue)
                    .map_err(|e| LightingEnvError::Shader(e.to_string()))?;
                self.ibl_gpu = Some(ibl);
            }
            let mut spec = IblBakeSpec::from_env_and_sky(env, frame.sky.as_ref());
            if frame.sky.is_none() {
                if let Some(d0) = frame.directionals.first() {
                    spec.sun_direction = d0.dir_to_light;
                    spec.sun_color = d0.color;
                }
            }
            let key = spec.cache_key();
            if self.cached_ibl.as_ref().is_none_or(|(k, _)| *k != key) {
                if let Some(ibl) = self.ibl_gpu.as_ref() {
                    let env_gpu = ibl.bake_from_device(device, queue, &spec)?;
                    uploads.record(env_gpu.byte_size);
                    self.cached_ibl = Some((key, env_gpu));
                    ibl_bg_dirty = true;
                }
            }
            if !self.ibl_bound {
                self.ibl_bound = true;
                ibl_bg_dirty = true;
            }
        } else if self.ibl_bound {
            self.ibl_bound = false;
            ibl_bg_dirty = true;
        }
        let shadow_vp = if let (Some(sh), Some(d0)) = (frame.directional_shadow, frame.directionals.first()) {
            super::light::shadow_vp_look_at(d0.dir_to_light, sh.center, sh.radius, 1.0, 160.0)
                .unwrap_or(Mat4::IDENTITY)
        } else {
            Mat4::IDENTITY
        };
        let shadow_params = match (frame.directional_shadow, want_shadow) {
            (Some(sh), true) => [sh.strength, sh.bias, 1.0 / shadow_size as f32, frame.stylized_cel_rim],
            _ => [0.0, 0.001, 1.0 / shadow_size as f32, frame.stylized_cel_rim],
        };

        let wet = frame.wet_plane.filter(|p| frame.eye_pos.y > p[0]
            && frame.batches.iter().any(|b| b.wet_surface && !b.view_space));
        let mirror_dirty = self.resize_reflection(device, wet.map(|_| [width.div_ceil(2), height.div_ceil(2)]));
        if resize_instances || skin_buffers_changed || cluster_buffers_changed || shadow_bg_dirty || ibl_bg_dirty || mirror_dirty {
            self.rebuild_scene_bg(device);
        }

        let uniform_bytes = pack_scene_uniform(active_vp, frame.eye_pos, frame, &shadow_vp, shadow_params, wet, false);
        queue.write_buffer(&self.uniform_buf, 0, &uniform_bytes);
        uploads.record(uniform_bytes.len() as u64);
        if let (Some(r), Some([y, _, _])) = (&self.reflection, wet) {
            // Flip clip X to preserve triangle winding. The receiver undoes
            // this flip when sampling, so pitched and rolled cameras work too.
            let mirror = Mat4::from_translation(Vec3::Y * (2.0 * y)) * Mat4::from_scale(Vec3::new(1., -1., 1.));
            let vp = Mat4::from_scale(Vec3::new(-1., 1., 1.)) * *active_vp * mirror;
            let eye = mirror.transform_point3(frame.eye_pos);
            let data = pack_scene_uniform(&vp, eye, frame, &shadow_vp, shadow_params, wet, true);
            queue.write_buffer(&r.uniform, 0, &data);
            uploads.record(UNIFORM_BYTES);
            if let Some(sky) = &frame.sky {
                queue.write_buffer(&r.sky_uniform, 0, &pack_sky_uniform(&vp, eye, sky, frame));
                uploads.record(SKY_UNIFORM_BYTES);
            }
        }

        if let Some(sky) = &frame.sky {
            let sky_bytes = pack_sky_uniform(active_vp, frame.eye_pos, sky, frame);
            queue.write_buffer(&self.sky_uniform_buf, 0, &sky_bytes);
            uploads.record(sky_bytes.len() as u64);
        }

        // A forced UV upload has a 48-byte vertex stride even when its material
        // is temporarily absent (e.g. a visibility pass). The legacy untextured
        // pipeline reads 40-byte vertices and cannot draw that layout.
        let use_w13 = resolved_meshes.iter().any(|m| m.has_uv && m.texture_bind_group.is_none())
            || frame.postfx.is_some()
            || wet.is_some()
            || want_shadow
            || frame.stylized_cel_rim > 0.0
            || frame.view_vp.is_some()
            || !frame.compute_particles.is_empty()
            || !frame.custom_batches.is_empty()
            || !frame.transmission_batches.is_empty()
            || !frame.splat_batches.is_empty()
            || frame.batches.iter().any(|b| {
                b.transparent
                    || b.double_sided
                    || b.alpha_mask
                    || b.view_space
                    || b.blending != BlendMode::Opaque
                    || !b.maps.is_empty()
                    || b.items.iter().any(|it| (it.normal_scale - 1.0).abs() > 1e-6)
            });

        if !use_w13 {
            if total > 0 {
                let mut inst_bytes = Vec::with_capacity(total * INSTANCE_LIT_STRIDE_BYTES);
                for (batch, deformation) in frame.batches.iter().zip(&deform_poses) {
                    for item in &batch.items {
                        push_lit_item(&mut inst_bytes, item, 0, *deformation);
                    }
                }
                queue.write_buffer(&self.instance_buf, 0, &inst_bytes);
                uploads.record(inst_bytes.len() as u64);
            }
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp3d lighting env frame"),
            });
            let mut draw_calls = 0u32;
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp3d lighting env pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: clear[0] as f64,
                                g: clear[1] as f64,
                                b: clear[2] as f64,
                                a: clear[3] as f64,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_bind_group(0, &self.bind_group, &[]);
                let mut first = 0u32;
                for (batch, mesh) in frame.batches.iter().zip(resolved_meshes.iter()) {
                    let count = batch.items.len() as u32;
                    let kind = usize::from(mesh.texture_bind_group.is_some()) * 2
                        + usize::from(mesh.double_sided);
                    pass.set_pipeline(&self.pipelines[kind]);
                    if let Some(tex_bg) = &mesh.texture_bind_group {
                        pass.set_bind_group(1, tex_bg, &[]);
                    }
                    pass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
                    pass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
                    pass.draw_indexed(0..mesh.index_count, 0, first..first + count);
                    draw_calls += 1;
                    first += count;
                }
                if frame.sky.is_some() {
                    pass.set_pipeline(&self.sky_pipeline);
                    pass.set_bind_group(0, &self.sky_bind_group, &[]);
                    pass.draw(0..3, 0..1);
                    draw_calls += 1;
                }
            }
            queue.submit([encoder.finish()]);
            return Ok(Render3dStats {
                draw_calls,
                instances: total as u32,
                active_particles: 0,
                shadow_enabled: false,
            });
        }

        // W1-3 path: material maps + back-to-front transparent sorting + HDR/Bloom/ToneMapping
        let effective_postfx = frame
            .postfx
            .or_else(|| (wet.is_some() || !frame.transmission_batches.is_empty()).then(PostFxDef::passthrough));
        let hdr = effective_postfx.is_some();
        if hdr {
            if self.postfx.is_none() {
                let pf = PostFxGpu::new(device, self.present_format)
                    .map_err(|e| LightingEnvError::Shader(e.to_string()))?;
                self.postfx = Some(pf);
            }
            if let Some(pf) = self.postfx.as_mut() {
                pf.ensure_targets(device, width, height);
            }
            if frame.sky.is_some() {
                self.ensure_hdr_sky_pipeline(device)?;
            }
        }

        // In a billboard pass, the VP Z row orders both perspective and
        // orthographic depths without changing order under lateral movement.
        let view_depth = (active_particles > 0)
            .then(|| active_vp.transpose().z_axis.truncate().as_dvec3());
        let depth_key = |position: glam::DVec3| {
            view_depth.map_or_else(
                || f64::from((position.as_vec3() - frame.eye_pos).length_squared()),
                |axis| axis.dot(position),
            )
        };
        let mut map_keys = Vec::with_capacity(frame.batches.len());
        let mut opaque_draws: Vec<(usize, u32, u32)> = Vec::new();
        enum TransparentItems<'a> {
            Mesh(&'a InstancedLitItem),
            Billboards(Vec<&'a InstancedLitItem>),
        }
        struct TransItem<'a> {
            batch_idx: usize,
            depth: f64,
            items: TransparentItems<'a>,
            flags: u32,
        }
        let mut trans_items = Vec::new();
        let mut inst_bytes = Vec::with_capacity(total * INSTANCE_LIT_STRIDE_BYTES);
        let mut next_first = 0u32;

        for (b_idx, batch) in frame.batches.iter().enumerate() {
            let mesh = resolved_meshes[b_idx];
            let effective_blend = if batch.transparent && batch.blending == BlendMode::Opaque {
                BlendMode::Normal
            } else {
                batch.blending
            };
            let ds = mesh.double_sided || batch.double_sided;
            self.ensure_maps_pipeline(device, hdr, effective_blend, ds, mesh.has_uv)?;
            let bg_key = self.ensure_material_bg(device, queue, &batch.maps, uploads);
            map_keys.push((bg_key, effective_blend, ds, mesh.has_uv));

            let flags = batch.maps.flags(effective_blend)
                | if batch.alpha_mask { 256 } else { 0 }
                | if batch.view_space { 512 } else { 0 }
                | if batch.wet_surface { 2048 } else { 0 }
                | if batch.skin_scatter { 4096 } else { 0 }
                | if batch.skin_closeup { 32768 } else { 0 }
                | if batch.eye_optics { 65536 } else { 0 }
                | if batch.dermis { 131072 } else { 0 }
                | if batch.cornea_v2 { 262144 } else { 0 }
                | batch.character_surface;
            if !batch.transparent && !effective_blend.is_blended() {
                let first = next_first;
                let count = batch.items.len() as u32;
                for item in &batch.items {
                    push_lit_item(&mut inst_bytes, item, flags, deform_poses[b_idx]);
                }
                opaque_draws.push((b_idx, first, count));
                next_first += count;
            } else if batch.billboards {
                let position = |item: &InstancedLitItem| item.model.w_axis.truncate().as_dvec3();
                let mut sorted: Vec<_> = batch.items.iter().collect();
                sorted.sort_by(|a, b| depth_key(position(b)).total_cmp(&depth_key(position(a))));
                let center = sorted.iter().map(|item| position(item)).sum::<glam::DVec3>()
                    / sorted.len() as f64;
                trans_items.push(TransItem {
                    batch_idx: b_idx,
                    depth: depth_key(center),
                    items: TransparentItems::Billboards(sorted),
                    flags: flags | 64,
                });
            } else {
                for item in &batch.items {
                    // A fully transparent normal blend contributes neither color nor depth.
                    if effective_blend == BlendMode::Normal && item.color[3] == 0.0 {
                        continue;
                    }
                    trans_items.push(TransItem {
                        batch_idx: b_idx,
                        depth: depth_key(item.model.w_axis.truncate().as_dvec3()),
                        items: TransparentItems::Mesh(item),
                        flags,
                    });
                }
            }
        }

        // Sort back to front using the same key for all items in the pass.
        trans_items.sort_by(|a, b| b.depth.total_cmp(&a.depth));
        let mut trans_draws: Vec<(usize, u32, u32)> = Vec::new();
        for ti in trans_items {
            let count = match ti.items {
                TransparentItems::Mesh(item) => {
                    push_lit_item(&mut inst_bytes, item, ti.flags, deform_poses[ti.batch_idx]);
                    1
                }
                TransparentItems::Billboards(items) => {
                    let count = items.len() as u32;
                    for item in items {
                        push_lit_item(&mut inst_bytes, item, ti.flags, None);
                    }
                    count
                }
            };
            if let Some(last) = trans_draws.last_mut().filter(|d| d.0 == ti.batch_idx) {
                last.2 += count;
            } else {
                trans_draws.push((ti.batch_idx, next_first, count));
            }
            next_first += count;
        }

        if !inst_bytes.is_empty() {
            queue.write_buffer(&self.instance_buf, 0, &inst_bytes);
            uploads.record(inst_bytes.len() as u64);
        }

        let scene_target_view = if hdr {
            match self.postfx.as_ref().and_then(PostFxGpu::hdr_view) {
                Some(hv) => hv,
                None => return Err(LightingEnvError::Shader("missing hdr render target".into())),
            }
        } else {
            view
        };

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("agp3d lighting env w13 frame"),
        });
        let primary_light_dir = frame.directionals.first().map_or([0.4, 0.85, 0.35, 1.4], |d| {
            [d.dir_to_light.x, d.dir_to_light.y, d.dir_to_light.z, d.energy]
        });
        let mut custom_meshes = Vec::with_capacity(frame.custom_batches.len());
        let mut custom_opaque = Vec::new();
        let mut custom_trans = Vec::new();
        for (idx, cb) in frame.custom_batches.iter().enumerate() {
            let Some(mesh) = store.get(&cb.mesh.0, &cb.mesh.1) else {
                return Err(LightingEnvError::MissingMesh(format!("{}:{}", cb.mesh.0, cb.mesh.1)));
            };
            self.custom_materials.prepare(
                device,
                queue,
                cb,
                mesh,
                active_vp,
                frame.eye_pos.into(),
                frame.custom_time,
                primary_light_dir,
                hdr,
                uploads,
            )?;
            custom_meshes.push(mesh);
            if cb.transparent {
                custom_trans.push(idx);
            } else {
                custom_opaque.push(idx);
            }
        }
        self.compute_particles.prepare_and_dispatch(
            device,
            queue,
            &mut encoder,
            &frame.compute_particles,
            active_vp,
            frame.eye_pos,
            width,
            height,
            hdr,
            uploads,
        )?;
        let compute_particle_count: usize = frame
            .compute_particles
            .iter()
            .map(|c| c.spec.count as usize)
            .sum();

        self.splat.prepare_and_dispatch(
            device,
            queue,
            &mut encoder,
            &frame.splat_batches,
            *active_vp,
            width,
            height,
            hdr,
            uploads,
        )?;
        let splat_total_count: usize = frame
            .splat_batches
            .iter()
            .map(|s| self.splat.splat_count(&s.id) as usize)
            .sum();

        let mut transmission_meshes = Vec::with_capacity(frame.transmission_batches.len());
        for tb in &frame.transmission_batches {
            let Some(mesh) = store.get(&tb.mesh.0, &tb.mesh.1) else {
                return Err(LightingEnvError::MissingMesh(format!("{}:{}", tb.mesh.0, tb.mesh.1)));
            };
            self.transmission.prepare(
                device,
                queue,
                tb,
                mesh,
                active_vp,
                frame.eye_pos.into(),
                width,
                height,
                primary_light_dir,
                uploads,
            )?;
            transmission_meshes.push(mesh);
        }

        let mut draw_calls = 0u32;
        if want_shadow {
            if let (Some(sh_view), Some(sh_pipes)) = (&self.shadow_view, &self.shadow_pipelines) {
                let mut spass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp3d directional shadow pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: sh_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                spass.set_bind_group(0, &self.shadow_pass_bg, &[]);
                for &(b_idx, first, count) in &opaque_draws {
                    if frame.batches[b_idx].view_space {
                        continue;
                    }
                    let mesh = resolved_meshes[b_idx];
                    spass.set_pipeline(&sh_pipes[usize::from(mesh.has_uv)]);
                    spass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
                    spass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
                    spass.draw_indexed(0..mesh.index_count, 0, first..first + count);
                    draw_calls += 1;
                }
            }
        }
        let has_view_space = frame.batches.iter().any(|batch| batch.view_space);
        for (reflected, is_view_pass) in [(true, false), (false, false), (false, true)] {
            let mirror = self.reflection.as_ref().filter(|_| reflected);
            if reflected && mirror.is_none() {
                continue;
            }
            if is_view_pass && !has_view_space {
                break;
            }
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(if reflected {
                        "agp3d planar reflection"
                    } else if is_view_pass {
                        "agp3d camera-space pass"
                    } else {
                        "agp3d lighting env w13 pass"
                    }),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: mirror.map_or(scene_target_view, |r| &r.color),
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if is_view_pass {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(wgpu::Color {
                                    r: clear[0] as f64,
                                    g: clear[1] as f64,
                                    b: clear[2] as f64,
                                    a: clear[3] as f64,
                                })
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: mirror.map_or(depth_view, |r| &r.depth),
                        depth_ops: Some(wgpu::Operations {
                            load: if is_view_pass {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(1.0)
                            },
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                if is_view_pass {
                    pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 0.02);
                }
                pass.set_bind_group(0, mirror.map_or(&self.bind_group, |r| &r.scene_bg), &[]);
                pass.set_bind_group(1, &self.empty_bg, &[]);

                for (b_idx, first, count) in opaque_draws.iter().copied() {
                    if frame.batches[b_idx].view_space != is_view_pass || (reflected && frame.batches[b_idx].wet_surface) {
                        continue;
                    }
                    let (ref bg_key, blend, ds, has_uv) = map_keys[b_idx];
                    if let Some(pipe) = self.maps_pipelines.get(&(hdr, blend as u8, ds, has_uv)) {
                        pass.set_pipeline(pipe);
                        let map_bg = bg_key
                            .as_ref()
                            .and_then(|k| self.material_bgs.get(k).map(|(bg, _, _)| bg))
                            .unwrap_or(&self.neutral_bg);
                        pass.set_bind_group(2, map_bg, &[]);
                        let mesh = resolved_meshes[b_idx];
                        pass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
                        pass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
                        pass.draw_indexed(0..mesh.index_count, 0, first..first + count);
                        draw_calls += 1;
                    }
                }

                if !is_view_pass && !reflected {
                    for &c_idx in &custom_opaque {
                        if self.custom_materials.draw(&mut pass, &frame.custom_batches[c_idx].id, custom_meshes[c_idx]) {
                            draw_calls += 1;
                        }
                    }
                }

                if !is_view_pass && frame.sky.is_some() {
                    let sky_pipe = if hdr {
                        self.hdr_sky_pipeline.as_ref().unwrap_or(&self.sky_pipeline)
                    } else {
                        &self.sky_pipeline
                    };
                    pass.set_pipeline(sky_pipe);
                    pass.set_bind_group(0, mirror.map_or(&self.sky_bind_group, |r| &r.sky_bg), &[]);
                    pass.draw(0..3, 0..1);
                    draw_calls += 1;
                    if !reflected {
                        pass.set_bind_group(0, &self.bind_group, &[]);
                        pass.set_bind_group(1, &self.empty_bg, &[]);
                    }
                }
                if reflected { continue; }

                if is_view_pass
                    || (frame.compute_particles.is_empty()
                        && frame.transmission_batches.is_empty()
                        && frame.splat_batches.is_empty())
                {
                    for (b_idx, first, count) in trans_draws.iter().copied() {
                        if frame.batches[b_idx].view_space != is_view_pass {
                            continue;
                        }
                        let (ref bg_key, blend, ds, has_uv) = map_keys[b_idx];
                        if let Some(pipe) = self.maps_pipelines.get(&(hdr, blend as u8, ds, has_uv)) {
                            pass.set_pipeline(pipe);
                            let map_bg = bg_key
                                .as_ref()
                                .and_then(|k| self.material_bgs.get(k).map(|(bg, _, _)| bg))
                                .unwrap_or(&self.neutral_bg);
                            pass.set_bind_group(2, map_bg, &[]);
                            let mesh = resolved_meshes[b_idx];
                            pass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
                            pass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
                            pass.draw_indexed(0..mesh.index_count, 0, first..first + count);
                            draw_calls += 1;
                        }
                    }
                    if !is_view_pass {
                        for &c_idx in &custom_trans {
                            if self.custom_materials.draw(&mut pass, &frame.custom_batches[c_idx].id, custom_meshes[c_idx]) {
                                draw_calls += 1;
                            }
                        }
                    }
                }
            }

            if !is_view_pass
                && (!frame.compute_particles.is_empty()
                    || !frame.transmission_batches.is_empty()
                    || !frame.splat_batches.is_empty())
            {
                if !frame.compute_particles.is_empty() {
                    self.compute_particles.copy_scene_depth(&mut encoder, depth_tex, width, height);
                }
                if !frame.transmission_batches.is_empty() {
                    if let Some(hdr_tex) = self.postfx.as_ref().and_then(PostFxGpu::hdr_texture) {
                        self.transmission.copy_backdrop(&mut encoder, hdr_tex, width, height);
                    }
                }
                let mut tpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp3d lighting env soft-particles & trans pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: scene_target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                tpass.set_bind_group(0, &self.bind_group, &[]);
                tpass.set_bind_group(1, &self.empty_bg, &[]);
                for (b_idx, first, count) in trans_draws.iter().copied() {
                    if frame.batches[b_idx].view_space {
                        continue;
                    }
                    let (ref bg_key, blend, ds, has_uv) = map_keys[b_idx];
                    if let Some(pipe) = self.maps_pipelines.get(&(hdr, blend as u8, ds, has_uv)) {
                        tpass.set_pipeline(pipe);
                        let map_bg = bg_key
                            .as_ref()
                            .and_then(|k| self.material_bgs.get(k).map(|(bg, _, _)| bg))
                            .unwrap_or(&self.neutral_bg);
                        tpass.set_bind_group(2, map_bg, &[]);
                        let mesh = resolved_meshes[b_idx];
                        tpass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
                        tpass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
                        tpass.draw_indexed(0..mesh.index_count, 0, first..first + count);
                        draw_calls += 1;
                    }
                }
                for &c_idx in &custom_trans {
                    if self.custom_materials.draw(&mut tpass, &frame.custom_batches[c_idx].id, custom_meshes[c_idx]) {
                        draw_calls += 1;
                    }
                }
                for (t_idx, tb) in frame.transmission_batches.iter().enumerate() {
                    if self.transmission.draw(&mut tpass, tb, transmission_meshes[t_idx]) {
                        draw_calls += 1;
                    }
                }
                if !frame.compute_particles.is_empty() {
                    draw_calls += self.compute_particles.draw_pass(&mut tpass, &frame.compute_particles, hdr);
                }
                if !frame.splat_batches.is_empty() {
                    draw_calls += self.splat.draw_pass(&mut tpass, &frame.splat_batches, hdr);
                }
            }
        }

        if let Some(pf_def) = &effective_postfx {
            if let Some(pf) = &self.postfx {
                pf.encode(device, queue, &mut encoder, view, Some(depth_tex), pf_def, uploads);
            }
        }
        queue.submit([encoder.finish()]);
        Ok(Render3dStats {
            draw_calls,
            instances: next_first,
            active_particles: (active_particles + compute_particle_count + splat_total_count) as u32,
            shadow_enabled: want_shadow,
        })
    }
}

fn push_lit_item(out: &mut Vec<u8>, item: &InstancedLitItem, flags: u32, deform_pose: Option<u32>) {
    let flags = if deform_pose.is_some() { flags | 128 } else { flags };
    push_f32s(out, &item.model.to_cols_array());
    push_f32s(out, &item.color);
    push_f32s(out, &[item.metallic, item.roughness, item.normal_scale, flags as f32]);
    push_f32s(out, &[item.emissive[0], item.emissive[1], item.emissive[2], deform_pose.unwrap_or(0) as f32]);
    push_f32s(out, &[item.uv_scale[0], item.uv_scale[1], item.triplanar_scale, 0.0]);
}

#[derive(Clone, Copy)]
enum MipKind {
    SrgbColor,
    NormalTangent,
    LinearData,
}

fn srgb_u8_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Generates a full RGBA8 mipmap chain for PBR material textures (linear-space sRGB box filtering
/// for color/emissive maps, unit-length tangent-space normalization for normal maps).
fn build_rgba8_mip_chain(
    width: u32,
    height: u32,
    rgba: &[u8],
    kind: MipKind,
) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels = Vec::new();
    let mut cur_w = width.max(1);
    let mut cur_h = height.max(1);
    let mut cur = rgba.to_vec();
    levels.push((cur_w, cur_h, cur.clone()));

    let srgb_lut: Option<[f32; 256]> = matches!(kind, MipKind::SrgbColor).then(|| {
        let mut lut = [0.0f32; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = srgb_u8_to_linear(i as u8);
        }
        lut
    });

    while cur_w > 1 || cur_h > 1 {
        let next_w = (cur_w / 2).max(1);
        let next_h = (cur_h / 2).max(1);
        let mut next = vec![0u8; (next_w * next_h * 4) as usize];
        for ny in 0..next_h {
            let y0 = (ny * 2).min(cur_h - 1);
            let y1 = (y0 + 1).min(cur_h - 1);
            for nx in 0..next_w {
                let x0 = (nx * 2).min(cur_w - 1);
                let x1 = (x0 + 1).min(cur_w - 1);
                let idx = [
                    ((y0 * cur_w + x0) * 4) as usize,
                    ((y0 * cur_w + x1) * 4) as usize,
                    ((y1 * cur_w + x0) * 4) as usize,
                    ((y1 * cur_w + x1) * 4) as usize,
                ];
                let dst = ((ny * next_w + nx) * 4) as usize;
                match kind {
                    MipKind::SrgbColor => {
                        let lut = srgb_lut.as_ref().unwrap();
                        let mut r = 0.0f32;
                        let mut g = 0.0f32;
                        let mut b = 0.0f32;
                        let mut a = 0u32;
                        for k in idx {
                            r += lut[usize::from(cur[k])];
                            g += lut[usize::from(cur[k + 1])];
                            b += lut[usize::from(cur[k + 2])];
                            a += u32::from(cur[k + 3]);
                        }
                        next[dst] = linear_to_srgb_u8(r * 0.25);
                        next[dst + 1] = linear_to_srgb_u8(g * 0.25);
                        next[dst + 2] = linear_to_srgb_u8(b * 0.25);
                        next[dst + 3] = ((a + 2) / 4) as u8;
                    }
                    MipKind::NormalTangent => {
                        let mut sum = Vec3::ZERO;
                        let mut a = 0u32;
                        for k in idx {
                            let v = Vec3::new(
                                f32::from(cur[k]) / 127.5 - 1.0,
                                f32::from(cur[k + 1]) / 127.5 - 1.0,
                                f32::from(cur[k + 2]) / 127.5 - 1.0,
                            );
                            sum += v;
                            a += u32::from(cur[k + 3]);
                        }
                        let n = (sum * 0.25).normalize_or(Vec3::Z);
                        next[dst] = ((n.x * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                        next[dst + 1] = ((n.y * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                        next[dst + 2] = ((n.z * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                        next[dst + 3] = ((a + 2) / 4) as u8;
                    }
                    MipKind::LinearData => {
                        for c in 0..4 {
                            let s: u32 = idx.iter().map(|&k| u32::from(cur[k + c])).sum();
                            next[dst + c] = ((s + 2) / 4) as u8;
                        }
                    }
                }
            }
        }
        cur_w = next_w;
        cur_h = next_h;
        cur = next;
        levels.push((cur_w, cur_h, cur.clone()));
    }
    levels
}

fn tex_bgl_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn create_solid_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    rgba: [u8; 4],
    srgb: bool,
) -> wgpu::Texture {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    tex
}

#[allow(clippy::too_many_arguments)]
fn make_maps_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    albedo: &wgpu::TextureView,
    normal: &wgpu::TextureView,
    roughness: &wgpu::TextureView,
    metallic: &wgpu::TextureView,
    emissive: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("agp3d pbr maps bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(albedo),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(normal),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(roughness),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(metallic),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(emissive),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn push_f32s(out: &mut Vec<u8>, words: &[f32]) {
    for w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

fn push_u32s(out: &mut Vec<u8>, words: &[u32; 4]) {
    for w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

fn pack_scene_uniform(
    vp: &Mat4,
    eye: Vec3,
    frame: &LightingEnvFrame,
    shadow_vp: &Mat4,
    shadow_params: [f32; 4],
    wet: Option<[f32; 3]>,
    reflected: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(UNIFORM_BYTES as usize);
    push_f32s(&mut out, &vp.to_cols_array());
    push_f32s(&mut out, &[eye.x, eye.y, eye.z, 1.0]);
    push_u32s(
        &mut out,
        &[
            frame.directionals.len() as u32,
            frame.points.len() as u32,
            frame.spots.len() as u32,
            u32::from(frame.hemisphere.is_some()),
        ],
    );
    if let Some(h) = &frame.hemisphere {
        push_f32s(
            &mut out,
            &[h.sky_color[0], h.sky_color[1], h.sky_color[2], h.energy],
        );
        push_f32s(
            &mut out,
            &[h.ground_color[0], h.ground_color[1], h.ground_color[2], 0.0],
        );
    } else {
        push_f32s(&mut out, &[0.0; 8]);
    }

    let pmrem_flag = if frame.pmrem_ibl && frame.env.is_some() { 1.0 } else { 0.0 };
    let weathering = if frame.world_weathering.is_finite() {
        frame.world_weathering.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if let Some(e) = &frame.env {
        push_f32s(&mut out, &[e.kind as u32 as f32, e.intensity, pmrem_flag, weathering]);
        push_f32s(&mut out, &[e.sky_color[0], e.sky_color[1], e.sky_color[2], 0.0]);
        push_f32s(
            &mut out,
            &[e.horizon_color[0], e.horizon_color[1], e.horizon_color[2], 0.0],
        );
        push_f32s(
            &mut out,
            &[e.ground_color[0], e.ground_color[1], e.ground_color[2], 0.0],
        );
    } else {
        push_f32s(&mut out, &[0.0, 0.0, 0.0, weathering]);
        push_f32s(&mut out, &[0.0; 12]);
    }

    if let Some(f) = &frame.fog {
        push_f32s(&mut out, &[f.color[0], f.color[1], f.color[2], f.mode as u32 as f32]);
        push_f32s(&mut out, &[f.param_a, f.param_b, f.density, frame.shaft_strength]);
    } else {
        push_f32s(&mut out, &[0.0; 8]);
    }

    if let Some(s) = &frame.sky {
        push_f32s(
            &mut out,
            &[s.sun_direction.x, s.sun_direction.y, s.sun_direction.z, s.turbidity],
        );
        push_f32s(
            &mut out,
            &[s.rayleigh, s.mie_coefficient, s.mie_directional_g, s.exposure],
        );
    } else {
        push_f32s(&mut out, &[0.3, 0.4, -0.85, 4.0, 2.0, 0.005, 0.8, 0.5]);
    }

    for i in 0..MAX_DIR_LIGHTS {
        if let Some(d) = frame.directionals.get(i) {
            push_f32s(
                &mut out,
                &[d.dir_to_light.x, d.dir_to_light.y, d.dir_to_light.z, 0.0],
            );
            push_f32s(&mut out, &[d.color[0], d.color[1], d.color[2], d.energy]);
        } else {
            push_f32s(&mut out, &[0.0; 8]);
        }
    }
    for i in 0..MAX_POINT_LIGHTS {
        if let Some(p) = frame.points.get(i) {
            push_f32s(&mut out, &[p.position[0], p.position[1], p.position[2], p.distance]);
            push_f32s(&mut out, &[p.color[0], p.color[1], p.color[2], p.energy]);
            push_f32s(&mut out, &[p.decay, 0.0, 0.0, 0.0]);
        } else {
            push_f32s(&mut out, &[0.0; 12]);
        }
    }
    for i in 0..MAX_SPOT_LIGHTS {
        if let Some(sp) = frame.spots.get(i) {
            push_f32s(
                &mut out,
                &[sp.position[0], sp.position[1], sp.position[2], sp.distance],
            );
            push_f32s(
                &mut out,
                &[
                    sp.dir_from_light.x,
                    sp.dir_from_light.y,
                    sp.dir_from_light.z,
                    sp.cos_inner,
                ],
            );
            push_f32s(&mut out, &[sp.color[0], sp.color[1], sp.color[2], sp.energy]);
            push_f32s(&mut out, &[sp.decay, sp.cos_outer, 0.0, 0.0]);
        } else {
            push_f32s(&mut out, &[0.0; 16]);
        }
    }
    push_f32s(&mut out, &shadow_vp.to_cols_array());
    push_f32s(&mut out, &shadow_params);
    push_f32s(&mut out, &frame.view_vp.unwrap_or(*vp).to_cols_array());
    let [y, strength, time] = wet.unwrap_or_default();
    push_f32s(&mut out, &[y, strength, time, if reflected { 1.0 } else { 0.0 }]);
    debug_assert_eq!(out.len(), UNIFORM_BYTES as usize);
    out
}

fn pack_sky_uniform(vp: &Mat4, eye_pos: Vec3, sky: &SkyDef, frame: &LightingEnvFrame) -> Vec<u8> {
    let mut out = Vec::with_capacity(SKY_UNIFORM_BYTES as usize);
    let inv_vp = vp.inverse();
    push_f32s(&mut out, &inv_vp.to_cols_array());
    push_f32s(&mut out, &[eye_pos.x, eye_pos.y, eye_pos.z, frame.clouds[1]]);
    push_f32s(
        &mut out,
        &[
            sky.sun_direction.x,
            sky.sun_direction.y,
            sky.sun_direction.z,
            sky.turbidity,
        ],
    );
    push_f32s(
        &mut out,
        &[sky.rayleigh, sky.mie_coefficient, sky.mie_directional_g, sky.exposure],
    );
    if let Some(f) = frame.fog.as_ref() {
        push_f32s(&mut out, &[f.color[0], f.color[1], f.color[2], f.mode as u32 as f32]);
        push_f32s(&mut out, &[f.param_a, f.param_b, f.density, frame.clouds[0]]);
    } else {
        push_f32s(&mut out, &[0.0; 7]);
        push_f32s(&mut out, &[frame.clouds[0]]);
    }
    debug_assert_eq!(out.len(), SKY_UNIFORM_BYTES as usize);
    out
}

#[allow(clippy::too_many_arguments)]
fn make_scene_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    instance_buf: &wgpu::Buffer,
    skinning: &SkinningGpu,
    clustered_lights_buf: &wgpu::Buffer,
    cluster_grid_buf: &wgpu::Buffer,
    shadow_view: &wgpu::TextureView,
    shadow_sampler: &wgpu::Sampler,
    ibl_prefiltered_view: &wgpu::TextureView,
    ibl_irradiance_view: &wgpu::TextureView,
    ibl_brdf_lut_view: &wgpu::TextureView,
    ibl_sampler: &wgpu::Sampler,
    reflection_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("agp3d lighting env bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: instance_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: skinning.vertices.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: skinning.poses.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: clustered_lights_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: cluster_grid_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(shadow_view),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Sampler(shadow_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::TextureView(ibl_prefiltered_view),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::TextureView(ibl_irradiance_view),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::TextureView(ibl_brdf_lut_view),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: wgpu::BindingResource::Sampler(ibl_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 12,
                resource: wgpu::BindingResource::TextureView(reflection_view),
            },
        ],
    })
}

fn make_shadow_pass_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    instance_buf: &wgpu::Buffer,
    skinning: &SkinningGpu,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("agp3d shadow pass bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: instance_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: skinning.vertices.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: skinning.poses.as_entire_binding(),
            },
        ],
    })
}
