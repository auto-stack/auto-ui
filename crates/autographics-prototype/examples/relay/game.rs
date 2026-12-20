//! Relay Dock. The interactive loop and recorded run use the same fixed-step
//! rules and the public entity API. No model-specific render path lives here.
#[path = "hud.rs"]
mod hud;
use agp::asset3d::{
    atom, quality,
    world::{World, WorldInstance},
    SceneRenderer, Shot,
};
use agp::renderer::{capture::capture_png, target::OffscreenTarget, GpuDevice};
use glam::{Mat4, Vec2, Vec3};
use serde::Deserialize;
use serde_json::json;
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    player: String,
    dock: String,
    cells: Vec<String>,
    bounds: [f32; 2],
    speed: f32,
    time_limit: f32,
    radius: f32,
}
impl Rules {
    pub fn open(dir: &Path) -> Result<(World, Self), String> {
        let entry = if dir.is_file() {
            dir.to_path_buf()
        } else {
            atom::find(dir, "entities.age3d")?
        };
        let world = World::load(&entry)?;
        let cfg = atom::find(entry.parent().ok_or("expected project directory")?, "relay")?;
        if fs::metadata(&cfg).map_err(|e| e.to_string())?.len() > 16384 {
            return Err("oversized relay rules".into());
        }
        let r: Self = serde_json::from_value(atom::decode(
            &cfg,
            &fs::read(&cfg).map_err(|e| e.to_string())?,
        )?)
        .map_err(|e| e.to_string())?;
        let mut ids = BTreeSet::new();
        for id in r.cells.iter().chain([&r.player, &r.dock]) {
            if !world.stats().sources.contains_key(id) || !ids.insert(id) {
                return Err(format!("missing or duplicate game entity '{id}'"));
            }
        }
        if r.cells.is_empty()
            || r.cells.len() > 12
            || !(0.1..=10.).contains(&r.speed)
            || !(0.15..=2.).contains(&r.radius)
            || !r.bounds.iter().all(|x| (1.0..=100.).contains(x))
            || !(1.0..=300.).contains(&r.time_limit)
        {
            return Err("invalid relay rules".into());
        }
        for (id, clip) in [(&r.player, "walk"), (&r.dock, "wave")] {
            if !world.stats().clips[id].iter().any(|n| n == clip) {
                return Err(format!("{id} needs {clip}"));
            }
        }
        Ok((world, r))
    }
}
struct Run {
    rules: Rules,
    home: Vec2,
    pos: Vec2,
    cells: Vec<(Mat4, bool)>,
    got: usize,
    elapsed: f32,
    time: f32,
    yaw: f32,
    moving: bool,
    won: bool,
    lost: bool,
    started: bool,
    carry: f32,
}
fn flat(m: Mat4) -> Vec2 {
    Vec2::new(m.w_axis.x, m.w_axis.z)
}
impl Run {
    fn new(r: Rules, world: &WorldInstance) -> Self {
        let origin = |id: &str| world.initial_transform(id).unwrap();
        Self {
            home: flat(origin(&r.dock)),
            pos: flat(origin(&r.player)),
            cells: r.cells.iter().map(|id| (origin(id), false)).collect(),
            rules: r,
            got: 0,
            elapsed: 0.,
            time: 0.,
            yaw: 0.,
            moving: false,
            won: false,
            lost: false,
            started: false,
            carry: 0.,
        }
    }
    fn advance(&mut self, world: &mut WorldInstance, dir: Vec2, dt: f32) -> Result<(), String> {
        self.carry += dt.min(0.1);
        while self.carry >= 1. / 60. {
            self.carry -= 1. / 60.;
            self.tick(world, dir)?;
        }
        Ok(())
    }
    fn tick(&mut self, world: &mut WorldInstance, dir: Vec2) -> Result<(), String> {
        let dt = 1. / 60.;
        self.time += dt;
        if self.won || self.lost {
            return Ok(());
        }
        self.started |= dir.length_squared() > 0.;
        let r = &self.rules;
        if self.started {
            self.elapsed += dt;
        }
        if self.elapsed >= r.time_limit {
            self.lost = true;
        }
        let direction = dir.normalize_or_zero();
        if direction != Vec2::ZERO && !self.lost {
            let bounds = Vec2::from_array(r.bounds);
            self.pos = (self.pos + direction * dt * r.speed).clamp(-bounds, bounds);
            let offset = self.pos - self.home;
            if offset.length() < 0.89 {
                self.pos = self.home + offset.normalize_or_zero() * 0.89;
            }
            self.yaw = direction.x.atan2(direction.y);
        }
        for (i, (rest, taken)) in self.cells.iter_mut().enumerate() {
            if *taken {
                continue;
            }
            let id = &r.cells[i];
            let angle = self.time * 1.75 + i as f32 * 1.7;
            let root = if !self.lost && self.pos.distance(flat(*rest)) < r.radius {
                self.got += 1;
                *taken = true;
                if self.got == r.cells.len() {
                    world.play(&r.dock, "wave", self.time, 0.32)?;
                }
                // Collected crystals line up above the charging station.
                Mat4::from_translation(Vec3::new(
                    self.home.x + 0.34 * (i as f32 - (r.cells.len() - 1) as f32 * 0.5),
                    1.94,
                    self.home.y,
                )) * Mat4::from_scale(Vec3::splat(0.59))
            } else {
                Mat4::from_translation(Vec3::Y * (angle.sin() * 0.085))
                    * *rest
                    * Mat4::from_rotation_y(angle)
            };
            world.set_transform(id, root)?;
        }
        self.won = !self.lost && self.got == r.cells.len() && self.pos.distance(self.home) < 1.33;
        let moving = direction != Vec2::ZERO && !self.won && !self.lost;
        if moving != self.moving {
            world.play(
                &r.player,
                if moving { "walk" } else { "idle" },
                self.time,
                0.16,
            )?;
            self.moving = moving;
        }
        let base = world.initial_transform(&r.player).unwrap();
        let rot = Mat4::from_rotation_y(self.yaw);
        world.set_transform(
            &r.player,
            Mat4::from_translation(Vec3::new(self.pos.x, 0., self.pos.y))
                * rot
                * Mat4::from_translation(-base.w_axis.truncate())
                * base,
        )?;
        Ok(())
    }
}

pub struct Session {
    state: Run,
    hud: hud::Overlay,
    pub keys: [bool; 4],
}
impl Session {
    pub fn new(
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        rules: Rules,
        world: &WorldInstance,
    ) -> Result<Self, String> {
        Ok(Self {
            state: Run::new(rules, world),
            hud: hud::Overlay::new(gpu, format)?,
            keys: [false; 4],
        })
    }
    pub fn reset(&mut self, world: &mut WorldInstance) -> Result<(), String> {
        world.reset()?;
        self.keys = [false; 4];
        self.state = Run::new(self.state.rules.clone(), world);
        Ok(())
    }
    pub fn step(
        &mut self,
        world: &mut WorldInstance,
        shot: &mut Shot,
        dt: f32,
    ) -> Result<(), String> {
        let [up, left, down, right] = self.keys.map(|b| b as u8 as f32);
        self.state
            .advance(world, Vec2::new(right - left, down - up), dt)?;
        shot.time = self.state.time;
        Ok(())
    }
    pub fn paint(&self, gpu: &GpuDevice, view: &wgpu::TextureView, size: [u32; 2], paused: bool) {
        self.hud.draw(gpu, view, size, &self.state, paused)
    }
}
pub fn replay(dir: &Path, out: &Path) -> Result<bool, String> {
    let (world, rules) = Rules::open(dir)?;
    fs::create_dir(out).map_err(|e| format!("new replay directory: {e}"))?;
    let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
    let [w, h] = world.size();
    let target = OffscreenTarget::new(&gpu, w, h).map_err(|e| e.to_string())?;
    let mut renderer = world.renderer(&gpu, target.format)?;
    let mut game = Session::new(&gpu, target.format, rules, &renderer.instance)?;
    let mut shot = world.shots()[0].clone();
    let mut frames = vec![];
    let mut record = |name: &str,
                      game: &Session,
                      renderer: &mut SceneRenderer<WorldInstance>|
     -> Result<(), String> {
        shot.time = game.state.time;
        renderer.render(&gpu, target.view(), [w, h], &shot)?;
        let (_, raw) = capture_png(&gpu, &target).map_err(|e| e.to_string())?;
        let inspection = quality::inspect(&raw, world.quality(), None, None, false);
        if !inspection.failures.is_empty() {
            return Err(format!("{name}: {:?}", inspection.failures));
        }
        game.paint(&gpu, target.view(), [w, h], false);
        let (png, _) = capture_png(&gpu, &target).map_err(|e| e.to_string())?;
        fs::write(out.join(format!("{name}.png")), png).map_err(|e| e.to_string())?;
        frames.push(json!({"name":name,"position":game.state.pos.to_array(),"collected":game.state.got,"elapsed":game.state.elapsed,
            "player_clip":renderer.instance.clip(&game.state.rules.player)?,"dock_clip":renderer.instance.clip(&game.state.rules.dock)?,"inspection":inspection}));
        Ok(())
    };
    record("start", &game, &mut renderer)?;
    let mut path = game
        .state
        .cells
        .iter()
        .map(|c| flat(c.0))
        .collect::<Vec<_>>();
    path.push(game.state.home);
    for (i, goal) in path.iter().enumerate() {
        for _ in 0..3600 {
            let delta = *goal - game.state.pos;
            if i < path.len() - 1 && game.state.cells[i].1 || game.state.won || game.state.lost {
                break;
            }
            game.state.tick(&mut renderer.instance, delta)?;
        }
        if i < path.len() - 1 {
            record(&format!("cell-{}", i + 1), &game, &mut renderer)?;
        }
    }
    for _ in 0..32 {
        game.state.tick(&mut renderer.instance, Vec2::ZERO)?;
    }
    record("finish", &game, &mut renderer)?;
    let won = game.state.won;
    game.reset(&mut renderer.instance)?;
    game.state.tick(&mut renderer.instance, Vec2::X)?;
    for _ in 0..=(game.state.rules.time_limit * 60.) as u32 {
        game.state.tick(&mut renderer.instance, Vec2::ZERO)?;
    }
    let lost = game.state.lost;
    record("timeout", &game, &mut renderer)?;
    game.reset(&mut renderer.instance)?;
    let reset = game.state.got == 0
        && !game.state.started
        && renderer.instance.clip(&game.state.rules.dock)? == "idle";
    let report = json!({"passed":won&&lost&&reset,"won":won,"timeout":lost,"reset":reset,"frames":frames,
        "gpu":gpu.adapter_info().name,"backend":gpu.adapter_info().backend});
    fs::write(
        out.join("replay.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(won && lost && reset)
}
