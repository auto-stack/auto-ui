//! Input and simulation for Breakwater. No window or GPU is needed to run the tests.
use agp::render3d::{NavMeshGrid, NavMeshPreset, NavMeshSpec, NavObstacleSpec};
use glam::{vec3, Quat, Vec3};

type Wall = (Vec3, Vec3);
const EYE_OFFSET: Vec3 = vec3(0.0, 0.75, 0.0);
const PLAYER: Vec3 = vec3(0.32, 0.9, 0.32);
const ROBOT: Vec3 = vec3(0.55, 0.52, 0.55);
const GATE: Vec3 = vec3(0.0, 0.0, -15.0);

#[derive(Default)]
pub struct Input {
    pub forward: f32,
    pub right: f32,
    pub sprint: bool,
    pub jump: bool,
    pub fire: bool,
    pub focus: bool,
}

pub struct Bot {
    pub pos: Vec3,
    pub air: bool,
    pub hit: f32,
    pub yaw: f32,
    charge: u8,
    wake: f32,
    next_attack: f32,
    next_path: f32,
    waypoint: Vec3,
}

pub struct Game {
    pub time: f32,
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub stride: f32,
    pub pulse: f32,
    pub zoom: f32,
    pub energy: f32,
    pub health: f32,
    pub damage: f32,
    pub hit: f32,
    pub bots: Vec<Bot>,
    pub impact: Vec3,
    pub spark_time: f32,
    pub spark_duration: f32,
    pub won: bool,
    vertical: f32,
    grounded: bool,
    jump_held: bool,
    next_pulse: f32,
    layout: Vec<Wall>,
    routes: Option<[NavMeshGrid; 2]>,
}

impl Default for Game {
    fn default() -> Self {
        let eye = vec3(0.0, 1.65, 13.0);
        let bots = [
            (vec3(-1.6, 2.5, 5.6), true, 1.8),
            (vec3(0.05, 0.6, 5.4), false, 3.5),
            (vec3(-2.35, 0.6, -4.5), false, 7.0),
            (vec3(2.5, 2.6, -7.5), true, 10.0),
            (vec3(0.0, 0.6, -12.2), false, 14.0),
        ]
        .into_iter()
        .map(|(pos, air, wake)| Bot {
            pos,
            air,
            wake,
            yaw: (eye.x - pos.x).atan2(eye.z - pos.z),
            hit: 0.0,
            charge: if air { 2 } else { 3 },
            next_attack: 0.0,
            next_path: 0.0,
            waypoint: pos,
        })
        .collect();
        Self {
            eye,
            bots,
            impact: Vec3::ZERO,
            spark_time: 0.0,
            spark_duration: 0.0,
            time: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            stride: 0.0,
            pulse: 0.0,
            zoom: 0.0,
            energy: 1.0,
            health: 1.0,
            damage: 0.0,
            hit: 0.0,
            won: false,
            vertical: 0.0,
            grounded: true,
            jump_held: false,
            next_pulse: 0.0,
            layout: Vec::new(),
            routes: None,
        }
    }
}

fn flat(v: Vec3) -> Vec3 {
    vec3(v.x, 0.0, v.z)
}

// Clip a finite segment against each expanded obstacle. Zero-length components
// matter when looking straight down a lane or moving parallel to its walls.
fn blocked(a: Vec3, b: Vec3, padding: Vec3, walls: &[Wall]) -> bool {
    let delta = b - a;
    walls.iter().any(|&(min, max)| {
        let lo = min - padding - a;
        let hi = max + padding - a;
        let (mut enter, mut exit) = (0.0_f32, 1.0_f32);
        for k in 0..3 {
            if delta[k].abs() < 1e-7 {
                if lo[k] > 0.0 || hi[k] < 0.0 {
                    return false;
                }
            } else {
                let x = lo[k] / delta[k];
                let y = hi[k] / delta[k];
                enter = enter.max(x.min(y));
                exit = exit.min(x.max(y));
            }
        }
        enter <= exit
    })
}

fn slide(mut p: Vec3, step: Vec3, half: Vec3, walls: &[Wall]) -> Vec3 {
    for k in [1, 0, 2] {
        if step[k] == 0.0 {
            continue;
        }
        let mut dest = p[k] + step[k];
        for &(min, max) in walls {
            let lo = min - half;
            let hi = max + half;
            if (0..3).any(|i| i != k && (p[i] <= lo[i] + 1e-5 || p[i] >= hi[i] - 1e-5)) {
                continue;
            }
            if p[k] <= lo[k] && dest > lo[k] {
                dest = lo[k];
            } else if p[k] >= hi[k] && dest < hi[k] {
                dest = hi[k];
            }
        }
        p[k] = dest;
    }
    p.x = p.x.clamp(-14.5, 14.5);
    p.z = p.z.clamp(-17.5, 15.5);
    p.y = p.y.max(half.y);
    p
}

// The engine grid is centred at the origin. This yard is centred at z = -1.
fn grid(walls: &[Wall], height: f32) -> NavMeshGrid {
    let custom_obstacles = walls
        .iter()
        .filter(|(lo, hi)| hi.y >= height - 0.65 && lo.y <= height + 0.65)
        .map(|&(lo, hi)| NavObstacleSpec {
            center: (0.5 * (lo + hi) + Vec3::Z).to_array(),
            half_extents: (0.5 * (hi - lo)).to_array(),
        })
        .collect();
    NavMeshGrid::build(&NavMeshSpec {
        width: 29.0,
        depth: 33.0,
        cell_size: 0.5,
        agent_radius: 0.78,
        preset: NavMeshPreset::Custom,
        custom_obstacles,
        seed: 0,
    })
    .expect("the fixed yard grid fits AGE's navigation budget")
}

impl Game {
    pub fn forward(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch) * -Vec3::Z
    }

    pub fn step(&mut self, dt: f32, input: &Input, walls: &[Wall]) {
        if !dt.is_finite() || dt <= 0.0 || self.won || self.health <= 0.0 {
            return;
        }
        if self.layout != walls {
            self.layout = walls.to_vec();
            self.routes = Some([grid(walls, 0.6), grid(walls, 2.6)]);
            for bot in &mut self.bots {
                bot.next_path = 0.0;
            }
        }
        // Bound catch-up after a window stall and keep every substep <= 1/120 s.
        let dt = dt.min(0.25);
        let n = (dt * 120.0).ceil() as u32;
        for _ in 0..n {
            self.tick(dt / n as f32, input, walls);
            if self.health <= 0.0 || self.won {
                break;
            }
        }
    }

    fn tick(&mut self, dt: f32, input: &Input, walls: &[Wall]) {
        self.time += dt;
        self.hit = (self.hit - 5.0 * dt).max(0.0);
        self.spark_time = (self.spark_time - dt).max(0.0);
        self.damage = (self.damage - 2.3 * dt).max(0.0);
        self.pulse = (self.pulse - 7.5 * dt).max(0.0);
        self.zoom += (u8::from(input.focus) as f32 - self.zoom) * (13.0 * dt);
        let movement = Quat::from_rotation_y(self.yaw)
            * vec3(input.right, 0.0, -input.forward).clamp_length_max(1.0);
        let speed = if input.focus {
            2.1
        } else if input.sprint {
            7.3
        } else {
            4.5
        };
        if input.jump && !self.jump_held && self.grounded {
            self.vertical = 6.4;
        }
        self.jump_held = input.jump;
        self.vertical -= 18.0 * dt;
        let delta = (movement * speed + self.vertical * Vec3::Y) * dt;
        let old = self.eye - EYE_OFFSET;
        let moved = slide(old, delta, PLAYER, walls);
        self.grounded = moved.y > old.y + delta.y + 1e-6;
        if self.grounded || moved.y < old.y + delta.y - 1e-6 {
            self.vertical = 0.0;
        }
        self.eye = moved + EYE_OFFSET;
        let pace = if self.grounded {
            (flat(moved - old).length() / (dt * 6.0)).min(1.0)
        } else {
            0.0
        };
        self.stride += (pace - self.stride) * (11.0 * dt);
        if self.time >= self.next_pulse {
            self.energy = (self.energy + 0.49 * dt).min(1.0);
            if input.fire && self.energy >= 0.095 {
                self.discharge(walls);
            }
        }
        self.pursuit(dt, walls);
        self.won = self.bots.is_empty() && flat(self.eye).distance(GATE) < 1.8;
    }

    fn discharge(&mut self, walls: &[Wall]) {
        self.pulse = 1.0;
        self.next_pulse = self.time + 0.15;
        self.energy -= 0.095;
        let direction = self.forward();
        let target = self
            .bots
            .iter()
            .enumerate()
            .filter_map(|(i, bot)| {
                let delta = bot.pos - self.eye;
                let t = delta.dot(direction);
                let radius = if bot.air { 0.48 } else { 0.57 };
                if t <= 0.0
                    || (delta - t * direction).length_squared() > radius * radius
                    || blocked(self.eye, self.eye + t * direction, Vec3::ZERO, walls)
                    || blocked(self.eye, bot.pos, Vec3::ZERO, walls)
                {
                    return None;
                }
                Some((i, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = target {
            self.hit = 1.0;
            let bot = &mut self.bots[i];
            self.impact = bot.pos - direction * 0.4;
            self.spark_time = if bot.charge == 1 { 0.46 } else { 0.22 };
            self.spark_duration = self.spark_time;
            bot.wake = 0.0;
            bot.hit = 1.0;
            bot.charge -= 1;
            bot.pos = slide(bot.pos, flat(direction) * 0.28, ROBOT, walls);
            if bot.charge == 0 {
                self.bots.remove(i);
            }
        }
    }

    fn pursuit(&mut self, dt: f32, walls: &[Wall]) {
        for i in 0..self.bots.len() {
            let at = self.bots[i].pos;
            let mut separate = Vec3::ZERO;
            for other in &self.bots {
                let away = at - other.pos;
                if away.length_squared() < 2.56 {
                    separate += flat(away).normalize_or_zero() * (1.6 - away.length());
                }
            }
            let bot = &mut self.bots[i];
            bot.hit = (bot.hit - dt * 5.0).max(0.0);
            if bot.air {
                bot.pos.y = 2.6 + 0.10 * (self.time * 2.2 + at.x).sin();
            }
            let to_player = flat(self.eye - bot.pos);
            let distance = to_player.length();
            bot.yaw = to_player.x.atan2(to_player.z);
            if distance < 5.0 {
                bot.wake = 0.0;
            }
            if self.time < bot.wake || bot.hit > 0.25 {
                continue;
            }
            let range = if bot.air { 4.1 } else { 1.6 };
            let clear = !blocked(bot.pos, self.eye, Vec3::ZERO, walls);
            let mut velocity = 1.8 * separate;
            if distance > range || !clear {
                let mut goal = bot.pos + to_player;
                if blocked(bot.pos, goal, ROBOT, walls) {
                    if let Some(routes) = &self.routes {
                        if self.time >= bot.next_path {
                            let route = routes[bot.air as usize]
                                .find_path(bot.pos + Vec3::Z, goal + Vec3::Z);
                            bot.waypoint = route.get(1).copied().unwrap_or(route[0]) - Vec3::Z;
                            bot.next_path = self.time + 0.32;
                        }
                        goal = bot.waypoint;
                    }
                }
                let speed = if bot.air { 1.9 } else { 2.2 };
                velocity += flat(goal - bot.pos).normalize_or_zero() * speed;
            } else if self.time >= bot.next_attack && self.damage == 0.0 {
                self.health = (self.health - if bot.air { 0.09 } else { 0.14 }).max(0.0);
                self.damage = 1.0;
                bot.next_attack = self.time + 1.55;
            }
            bot.pos = slide(bot.pos, velocity * dt, ROBOT, walls);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(game: &mut Game, point: Vec3) {
        let dir = (point - game.eye).normalize();
        game.yaw = (-dir.x).atan2(-dir.z);
        game.pitch = dir.y.asin();
        assert!(game.forward().dot(dir) > 0.999);
    }

    #[test]
    fn obstruction_stops_pulses_and_player_but_allows_sliding() {
        let mut game = Game::default();
        let wall = [(vec3(-12.0, 0.0, 9.0), vec3(12.0, 4.0, 10.0))];
        let bot = game.bots[0].pos;
        face(&mut game, bot);
        game.step(
            0.02,
            &Input {
                fire: true,
                ..Default::default()
            },
            &wall,
        );
        assert_eq!(game.hit, 0.0);
        assert!(game.energy < 1.0);
        game.yaw = 0.0;
        for _ in 0..90 {
            game.step(
                1.0 / 60.0,
                &Input {
                    forward: 1.0,
                    right: 1.0,
                    ..Default::default()
                },
                &wall,
            );
        }
        assert!((game.eye.z - 10.32).abs() < 1e-4 && game.eye.x > 4.0);
        assert_eq!(game.energy, 1.0);
    }

    #[test]
    fn robots_route_around_cover_and_defeat_idle_player() {
        let mut game = Game::default();
        game.bots.truncate(1);
        let wall = [(vec3(-3.0, 0.0, 8.0), vec3(3.0, 4.0, 9.0))];
        for _ in 0..300 {
            game.step(0.1, &Input::default(), &wall);
        }
        assert!(game.bots[0].pos.z > 9.0);
        assert_eq!(game.health, 0.0);
        assert!(!game.won);
    }

    #[test]
    fn clear_yard_then_reach_exit() {
        let mut game = Game::default();
        let walls = crate::yard::build(&mut crate::Draw::new(None));
        for _ in 0..480 {
            let Some(target) = game.bots.first().map(|b| b.pos) else {
                break;
            };
            face(&mut game, target);
            game.step(
                1.0 / 60.0,
                &Input {
                    fire: true,
                    ..Default::default()
                },
                &walls,
            );
        }
        assert!(game.bots.is_empty() && !game.won);
        game.yaw = 0.0;
        for i in 0..460 {
            game.step(
                1.0 / 60.0,
                &Input {
                    forward: 1.0,
                    jump: i == 0,
                    ..Default::default()
                },
                &walls,
            );
            if i == 12 {
                assert!(game.eye.y > 2.0);
            }
        }
        assert!(game.won && game.health > 0.0);
    }
}
