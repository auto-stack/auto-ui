use super::{game::Game, hud::Hud, models, skyline, yard};
use agp::{
    render3d::{hard_surface, lighting_env::DirectionalShadowDef, *},
    renderer::device::GpuDevice,
};
use glam::{vec3, Mat4, Quat, Vec3};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub enum Shape {
    Box,
    Bevel,
    Cylinder,
    Sphere,
    Ring,
    Panel,
}
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub enum Finish {
    Plain,
    Paint,
    Steel,
    Rubber,
    Concrete,
    Asphalt,
    Rib,
    Sign(&'static str),
    Rain,
}

type Rgb = [f32; 3];
type Key = (String, String);
pub struct Draw {
    items: BTreeMap<(Shape, Finish), Vec<InstancedLitItem>>,
    camera: Option<Mat4>,
}
impl Draw {
    pub(super) fn new(camera: Option<Mat4>) -> Self {
        Self {
            items: BTreeMap::new(),
            camera,
        }
    }
    pub fn part(&mut self, shape: Shape, finish: Finish, model: Mat4, color: Rgb, emission: Rgb) {
        let (metal, rough, normal, scale, albedo_gain) = match finish {
            Finish::Plain => (0.17, 0.52, 1., 0., 1.),
            Finish::Paint => (0.23, 0.61, 0.44, 0., 1.),
            Finish::Steel => (0.85, 0.91, 0.6, 0., 2.1),
            Finish::Rubber => (0.0, 1., 0.52, 0., 1.),
            Finish::Concrete => (0.0, 0.83, 0.9, 0.18, 1.),
            Finish::Asphalt => (0.0, 0.94, 0.67, 0.24, 1.),
            Finish::Rib => (0.9, 1., 1.1, 0.32, 1.),
            Finish::Sign(_) => (0., 0.62, 0.6, 0., 1.),
            Finish::Rain => (0., 0.7, 1., 0., 1.),
        };
        let [r, g, b] = color.map(|x| x * albedo_gain);
        let alpha = if finish == Finish::Rain { 0.2 } else { 1. };
        let mut i = InstancedLitItem::admit(
            self.camera.map_or(model, |m| m * model),
            [r, g, b, alpha],
            metal,
            rough,
            emission,
        )
        .unwrap();
        i.normal_scale = normal;
        i.triplanar_scale = scale;
        if matches!(finish, Finish::Paint | Finish::Steel | Finish::Rubber) {
            let density = if self.camera.is_some() { 5.0 } else { 1.3 };
            i.uv_scale = [
                (model.x_axis.length() * density).clamp(0.3, 16.),
                (model.y_axis.length() * density).clamp(0.3, 16.),
            ];
        }
        self.items.entry((shape, finish)).or_default().push(i);
    }
    fn batches(self, assets: &Assets) -> Vec<InstancedLitBatch> {
        self.items
            .into_iter()
            .map(|((shape, f), items)| {
                let maps = assets.maps.get(&f).cloned().unwrap_or_default();
                let blend = if f == Finish::Rain {
                    BlendMode::Additive
                } else {
                    BlendMode::Opaque
                };
                let mut batch = InstancedLitBatch::admit(assets.keys[&shape].clone(), items)
                    .unwrap()
                    .with_material(false, blend, maps)
                    .with_view_space(self.camera.is_some())
                    .with_alpha_mask(matches!(f, Finish::Sign(_)));
                if f == Finish::Asphalt {
                    batch = batch.with_wet_surface();
                }
                batch
            })
            .collect()
    }
}

struct Assets {
    store: MeshStore,
    keys: BTreeMap<Shape, Key>,
    maps: BTreeMap<Finish, MaterialMaps>,
}
impl Assets {
    fn new(gpu: &GpuDevice) -> Self {
        let mut store = MeshStore::default();
        let mut keys = BTreeMap::new();
        let primitive = |kind| generate_primitive(&PrimitiveSpec::new(kind)).unwrap();
        for (shape, model) in [
            (Shape::Box, primitive(PrimitiveKind::default_box())),
            (Shape::Panel, primitive(PrimitiveKind::default_plane())),
            (Shape::Sphere, primitive(PrimitiveKind::default_sphere())),
            (
                Shape::Cylinder,
                primitive(PrimitiveKind::Cylinder {
                    radius_top: 0.5,
                    radius_bottom: 0.5,
                    height: 1.,
                    radial_segments: 36,
                }),
            ),
            (Shape::Bevel, hard_surface::rounded_box(0.09, 2).unwrap()),
            (Shape::Ring, hard_surface::tube(0.39, 40).unwrap()),
        ] {
            let name = store.get_or_upload_scene_with_uv(gpu, &model, 0).unwrap().0;
            keys.insert(shape, (model.source_sha256, name));
        }
        let mut maps = BTreeMap::new();
        let baker = ProceduralPbrBaker::new(gpu.device()).unwrap();
        use ProceduralMaterialPreset::*;
        for (f, preset, size, wear, bump, gain) in [
            (Finish::Asphalt, AsphaltWet, 2048, 0.45, 2.5, 0.64),
            (Finish::Concrete, WeatheredConcrete, 1024, 0.83, 1.5, 1.0),
            (Finish::Rib, CorrugatedSteel, 512, 0.54, 1.5, 2.4),
            (Finish::Steel, GunmetalPhosphate, 512, 0.48, 1.4, 4.0),
            (Finish::Rubber, TacticalPolymer, 256, 0.55, 1.25, 1.0),
            (Finish::Paint, RustMetal, 512, 0.04, 0.85, 3.1),
        ] {
            let spec = ProceduralPbrSpec::admit(preset, size, 12.7, bump, wear, [gain; 3]).unwrap();
            let mut m = baker.bake(gpu, &spec).unwrap();
            if f == Finish::Rubber {
                m.albedo = None;
            }
            if f == Finish::Paint {
                m.metallic = None;
            }
            maps.insert(f, m);
        }
        Self { store, keys, maps }
    }
    fn signs(&mut self, d: &Draw) {
        let font = fontdue::Font::from_bytes(
            include_bytes!("../../assets/breakout/fonts/FiraMono-Medium.ttf") as &[u8],
            Default::default(),
        )
        .unwrap();
        for &(_, f) in d.items.keys() {
            let Finish::Sign(text) = f else {
                continue;
            };
            // A shared cutout label, generated only once per unique stencil.
            let width = 80 * text.len();
            let mut data = vec![0u8; width * 128 * 4];
            for (i, c) in text.chars().enumerate() {
                let (m, a) = font.rasterize(c, 128.);
                for (j, v) in a.into_iter().enumerate() {
                    let x = i as i32 * 80 + m.xmin + (j % m.width) as i32;
                    let y = 110 - m.ymin - m.height as i32 + (j / m.width) as i32;
                    if x >= 0 && y >= 0 && x < width as i32 && y < 128 {
                        let ix = (y as usize * width + x as usize) * 4;
                        data[ix..ix + 4].copy_from_slice(&[255, 255, 255, v]);
                    }
                }
            }
            self.maps.insert(
                f,
                MaterialMaps {
                    albedo: Some(MaterialImage::admit(width as u32, 128, data, true).unwrap()),
                    ..Default::default()
                },
            );
        }
    }
}

pub struct Renderer {
    assets: Assets,
    pub walls: Vec<(Vec3, Vec3)>,
    scene: LightingEnvFrame,
    static_batches: usize,
    pipeline: MeshPipeline,
    hud: Hud,
}
impl Renderer {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        let mut assets = Assets::new(gpu);
        let mut draw = Draw::new(None);
        skyline::build(&mut draw);
        let walls = yard::build(&mut draw);
        assets.signs(&draw);
        let batches = draw.batches(&assets);
        let static_batches = batches.len();
        let sun = [0.37, 0.35, -0.74];
        let scene = LightingEnvFrame::admit(
            Vec3::ZERO,
            None,
            Some(HemisphereLightDef::admit([0.41, 0.57, 0.69], [0.22, 0.18, 0.15], 0.32).unwrap()),
            vec![
                DirLightDef::admit(sun, [1.0, 0.78, 0.54], 2.05).unwrap(),
                DirLightDef::admit([-0.45, 0.42, 0.76], [0.4, 0.73, 1.0], 0.65).unwrap(),
            ],
            vec![],
            vec![],
            Some(SkyDef::admit(sun, 9., 0.9, 0.0015, 0.74, 0.85).unwrap()),
            Some(
                EnvLightDef::admit(
                    "sky",
                    0.52,
                    [0.34, 0.5, 0.66],
                    [0.61, 0.65, 0.69],
                    [0.09, 0.1, 0.13],
                )
                .unwrap(),
            ),
            Some(FogDef::admit("exp2", [0.174, 0.241, 0.303], 0., 100., 0.023, 0., 0.).unwrap()),
            batches,
        )
        .unwrap()
        .with_pmrem_ibl(true)
        .with_shadow_size(4096)
        .unwrap()
        .with_light_shafts(0.54)
        .unwrap()
        .with_world_weathering(0.94)
        .with_directional_shadow(Some(
            DirectionalShadowDef::admit(vec3(0., 2., 0.), 26., 0.00065, 0.92).unwrap(),
        ));
        println!(
            "{} shared meshes, {} generated material/label sets, {} static instances",
            assets.keys.len(),
            assets.maps.len(),
            scene.total_instances
        );
        Self {
            assets,
            walls,
            scene,
            static_batches,
            pipeline: MeshPipeline::new_scene(gpu, format).unwrap(),
            hud: Hud::new(gpu, format),
        }
    }
    pub fn render(
        &mut self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        [w, h]: [u32; 2],
        g: &Game,
        paused: bool,
        wet: bool,
    ) -> Render3dStats {
        let aspect = w as f32 / h as f32;
        let camera = |fov_y_deg, near, far| Camera3d {
            eye: g.eye,
            target: g.eye + g.forward(),
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg,
                aspect,
                near,
                far,
            },
        };
        let world = camera(68. - g.zoom * 26., 0.1, 200.);
        let cam = world.view();
        let vp = world.view_proj();
        let near = camera(58., 0.025, 6.).view_proj();
        let mut actors = Draw::new(None);
        let mut lights = yard::lighting();
        for bot in &g.bots {
            models::bot(
                &mut actors,
                Mat4::from_rotation_translation(Quat::from_rotation_y(bot.yaw), bot.pos),
                g.time,
                bot.air,
                bot.hit,
            );
            lights.push(
                PointLightDef::admit(
                    (bot.pos + vec3(0., 0., 0.42)).to_array(),
                    [1., 0.08, 0.019],
                    1.5 + bot.hit * 5.,
                    2.7,
                    2.,
                )
                .unwrap(),
            );
        }
        let mut hands = Draw::new(Some(cam.inverse()));
        models::view(&mut hands, g.time, g.stride, g.pulse, g.zoom, g.energy);
        lights.push(
            PointLightDef::admit(
                (g.eye + g.forward() * 0.72).to_array(),
                [0.04, 0.68, 1.],
                g.pulse * 0.44,
                3.,
                2.,
            )
            .unwrap(),
        );
        yard::weather(&mut actors, g);
        let mut dynamic = actors.batches(&self.assets);
        dynamic.extend(hands.batches(&self.assets));
        let scene = &mut self.scene;
        scene
            .replace_batch_suffix(self.static_batches, dynamic)
            .unwrap();
        scene.eye_pos = g.eye;
        scene.camera_vp = Some(vp);
        scene.view_vp = Some(near);
        scene.points = lights;
        scene.set_clouds(0.96, g.time).unwrap();
        scene
            .set_wet_plane(0., if wet { 0.97 } else { 0. }, g.time)
            .unwrap();
        let cin = PostFxCinematicDef {
            damage_flash: g.damage,
            ads_blur: g.zoom * 0.24,
            time_seconds: g.time,
            film_grain: 0.009,
            chromatic_aberration: 0.0004,
            ..PostFxCinematicDef::fps_tactical()
        };
        scene.postfx = Some(
            PostFxDef::admit("aces", 1., true, 0.84, 0.32, 0.68)
                .unwrap()
                .with_ssao_dof(true, 0.73, 1.55, false, 6., 4., 2.)
                .unwrap()
                .with_cinematic(cin)
                .unwrap(),
        );
        let stats = self
            .pipeline
            .render_lighting_env(
                gpu,
                view,
                w,
                h,
                [0.22, 0.31, 0.37, 1.],
                &vp,
                &self.assets.store,
                scene,
            )
            .unwrap();
        self.hud.render(gpu, view, w, h, g, paused);
        stats
    }
}
