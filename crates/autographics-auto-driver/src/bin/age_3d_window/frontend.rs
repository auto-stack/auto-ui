//! Frontend showroom state machine (`RaceFlow`), turntable choreography, and NFS/Horizon-style Iced HUD.

use std::f32::consts::TAU;

use agp::gameplay3d::racing::Difficulty;
use agp::host::iced_surface::SurfaceElement;
use glam::{Quat, Vec3};
use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Background, Border, Color, Length, Padding};
use serde::Deserialize;

use super::race::CarEntry;
use super::rally::{format_race_time, SteeringSensitivity};
use super::{hud_panel_style, LightingEnvSession};

pub(super) const TURNTABLE_TOP_Y: f32 = 0.14;
pub(super) const GARAGE_CHASSIS_GROUND_OFFSET: f32 = 0.48;
pub(super) const GARAGE_PARK_Y: f32 = -200.0;
pub(super) const SWAP_DURATION_SECS: f32 = 0.35;

const WHEEL_OFFSETS: [(&str, Vec3); 4] = [
    ("fl", Vec3::new(0.88, -0.13, 1.32)),
    ("fr", Vec3::new(-0.88, -0.13, 1.32)),
    ("rl", Vec3::new(0.88, -0.13, -1.32)),
    ("rr", Vec3::new(-0.88, -0.13, -1.32)),
];

fn default_turntable_speed() -> f32 {
    0.45
}

/// Optional `garage` block in `game.json` enabling the 3D Showroom + TrackSelect frontend.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct GarageManifest {
    pub project: String,
    #[serde(default = "default_turntable_speed")]
    pub turntable_speed: f32,
}

/// Top-level Racing frontend/gameplay state flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RaceFlow {
    Garage,
    TrackSelect,
    #[allow(dead_code)] // Tracked across --smoke-flow transition logging and WindowHost flow.
    Racing,
    #[allow(dead_code)] // Tracked across --smoke-flow transition logging and Results handling.
    Results,
}

impl RaceFlow {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Garage => "garage",
            Self::TrackSelect => "track_select",
            Self::Racing => "racing",
            Self::Results => "results",
        }
    }
}

/// Lightweight track metadata displayed inside the Garage TrackSelect overlay.
#[derive(Clone, Debug)]
pub(super) struct StageSummary {
    pub name: String,
    pub biome: String,
    pub difficulty: String,
    pub field_size: usize,
    pub total_laps: u32,
    pub best_time: Option<f32>,
    pub best_place: Option<u32>,
}

/// Live state for the 3D Spotlight Garage Showroom and Track Selection overlay.
#[derive(Clone)]
pub(super) struct GarageHudState {
    pub cars: Vec<CarEntry>,
    pub stages: Vec<StageSummary>,
    pub selected_car_idx: usize,
    pub outgoing_car_idx: Option<usize>,
    pending_park_cars: Vec<usize>,
    pub swap_timer: f32,
    pub turntable_angle: f32,
    pub turntable_speed: f32,
    pub flow: RaceFlow,
    pub selected_stage_idx: usize,
    pub difficulty: Difficulty,
    pub steer_sens: SteeringSensitivity,
    initialized_scene: bool,
}

impl GarageHudState {
    pub fn new(
        cars: Vec<CarEntry>,
        stages: Vec<StageSummary>,
        selected_car_id: Option<&str>,
        selected_stage_idx: usize,
        difficulty: Difficulty,
        steer_sens: SteeringSensitivity,
        turntable_speed: f32,
    ) -> Self {
        let car_idx = selected_car_id
            .and_then(|id| cars.iter().position(|c| c.id.eq_ignore_ascii_case(id)))
            .unwrap_or(0);
        let stage_idx = if stages.is_empty() {
            0
        } else {
            selected_stage_idx.min(stages.len() - 1)
        };
        Self {
            cars,
            stages,
            selected_car_idx: car_idx,
            outgoing_car_idx: None,
            pending_park_cars: Vec::new(),
            swap_timer: SWAP_DURATION_SECS,
            turntable_angle: 0.0,
            turntable_speed: if turntable_speed.is_finite() {
                turntable_speed
            } else {
                default_turntable_speed()
            },
            flow: RaceFlow::Garage,
            selected_stage_idx: stage_idx,
            difficulty,
            steer_sens,
            initialized_scene: false,
        }
    }

    pub fn selected_car(&self) -> Option<&CarEntry> {
        self.cars.get(self.selected_car_idx)
    }

    pub fn select_car_index(&mut self, next_idx: usize) {
        if self.cars.is_empty() {
            return;
        }
        let target = next_idx % self.cars.len();
        if target != self.selected_car_idx {
            self.pending_park_cars.retain(|&idx| idx != target);
            if let Some(prev_out) = self.outgoing_car_idx.replace(self.selected_car_idx) {
                if prev_out != target && !self.pending_park_cars.contains(&prev_out) {
                    self.pending_park_cars.push(prev_out);
                }
            }
            self.selected_car_idx = target;
            self.swap_timer = 0.0;
        }
    }

    pub fn next_car(&mut self) {
        if self.cars.len() <= 1 {
            return;
        }
        let next = (self.selected_car_idx + 1) % self.cars.len();
        self.select_car_index(next);
    }

    pub fn prev_car(&mut self) {
        if self.cars.len() <= 1 {
            return;
        }
        let prev = (self.selected_car_idx + self.cars.len() - 1) % self.cars.len();
        self.select_car_index(prev);
    }

    pub fn open_track_select(&mut self) {
        self.flow = RaceFlow::TrackSelect;
    }

    pub fn close_track_select(&mut self) {
        self.flow = RaceFlow::Garage;
    }

    pub fn next_stage(&mut self) {
        if !self.stages.is_empty() {
            self.selected_stage_idx = (self.selected_stage_idx + 1) % self.stages.len();
        }
    }

    pub fn prev_stage(&mut self) {
        if !self.stages.is_empty() {
            self.selected_stage_idx =
                (self.selected_stage_idx + self.stages.len() - 1) % self.stages.len();
        }
    }

    pub fn next_difficulty(&mut self) {
        self.difficulty = match self.difficulty {
            Difficulty::Easy => Difficulty::Normal,
            Difficulty::Normal => Difficulty::Hard,
            Difficulty::Hard => Difficulty::Easy,
        };
    }

    pub fn prev_difficulty(&mut self) {
        self.difficulty = match self.difficulty {
            Difficulty::Easy => Difficulty::Hard,
            Difficulty::Normal => Difficulty::Easy,
            Difficulty::Hard => Difficulty::Normal,
        };
    }

    pub fn cycle_steer_sens(&mut self) -> SteeringSensitivity {
        self.steer_sens = self.steer_sens.next();
        self.steer_sens
    }

    /// Advances turntable rotation + `0.35s` car-swap ease-out animation and updates `scene` node poses.
    pub fn step_turntable(&mut self, dt: f32, scene: &mut LightingEnvSession) {
        if dt > 0.0 {
            self.turntable_angle = (self.turntable_angle + self.turntable_speed * dt).rem_euclid(TAU);
            if self.swap_timer < SWAP_DURATION_SECS {
                self.swap_timer = (self.swap_timer + dt).min(SWAP_DURATION_SECS);
            }
        }

        if !self.initialized_scene {
            for (idx, car) in self.cars.iter().enumerate() {
                if idx != self.selected_car_idx {
                    park_car(scene, &car.id);
                }
            }
            self.initialized_scene = true;
        }

        for idx in self.pending_park_cars.drain(..) {
            if idx != self.selected_car_idx && Some(idx) != self.outgoing_car_idx {
                if let Some(car) = self.cars.get(idx) {
                    park_car(scene, &car.id);
                }
            }
        }

        let t = (self.swap_timer / SWAP_DURATION_SECS).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3);

        if let Some(old_idx) = self.outgoing_car_idx {
            if let Some(old_car) = self.cars.get(old_idx) {
                if t >= 1.0 {
                    park_car(scene, &old_car.id);
                } else {
                    let out_scale = (1.0 - 0.85 * ease).max(0.08);
                    let out_drop = -0.25 * ease;
                    pose_car(scene, &old_car.id, self.turntable_angle, out_scale, out_drop);
                }
            }
            if t >= 1.0 {
                self.outgoing_car_idx = None;
            }
        }

        if let Some(active) = self.cars.get(self.selected_car_idx) {
            let (in_scale, in_drop) = if self.outgoing_car_idx.is_some() && t < 1.0 {
                (0.82 + 0.18 * ease, (1.0 - ease) * 0.22)
            } else {
                (1.0, 0.0)
            };
            pose_car(scene, &active.id, self.turntable_angle, in_scale, in_drop);
        }
    }

    pub(super) fn view_garage<'a>(
        &'a self,
        fps_smooth: f32,
        toast: Option<&'a (String, f32)>,
    ) -> SurfaceElement<'a, String> {
        let cyan = Color::from_rgb8(96, 224, 245);
        let gold = Color::from_rgb8(255, 210, 74);
        let emerald = Color::from_rgb8(96, 232, 162);
        let slate = Color::from_rgb8(178, 198, 222);

        let top_bar = container(
            row![
                text("PRISM COAST RALLY  //  GARAGE SHOWROOM")
                    .size(16)
                    .color(Color::WHITE),
                Space::new().width(Length::Fill),
                text(format!(
                    "CAR {} / {}   |   {:.0} FPS",
                    self.selected_car_idx + 1,
                    self.cars.len().max(1),
                    fps_smooth,
                ))
                .size(13)
                .color(cyan),
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 18])
        .style(move |_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.45)));

        let left_panel: SurfaceElement<'a, String> = if let Some(car) = self.selected_car() {
            let car_accent = Color::from_rgb(car.color[0], car.color[1], car.color[2]);
            let engine_label = car.engine_kind().map_or("V8", |k| k.as_str()).to_uppercase();
            let top_speed_label = if car.stats.top_speed_kmh_real > 0 {
                format!("{} KM/H", car.stats.top_speed_kmh_real)
            } else {
                "330+ KM/H".to_owned()
            };
            let power_label = if car.stats.power_hp > 0 {
                format!("{} HP", car.stats.power_hp)
            } else {
                "-- HP".to_owned()
            };
            let zero_label = if car.stats.zero_100_s > 0.0 {
                format!("{:.1} s", car.stats.zero_100_s)
            } else {
                "-- s".to_owned()
            };
            let weight_label = if car.stats.weight_kg > 0 {
                format!("{} KG", car.stats.weight_kg)
            } else {
                "-- KG".to_owned()
            };
            let drive_label = if car.stats.drivetrain.is_empty() {
                "AWD".to_owned()
            } else {
                car.stats.drivetrain.to_uppercase()
            };

            container(
                column![
                    row![
                        container(Space::new().width(6.0).height(40.0)).style(move |_| {
                            iced::widget::container::Style {
                                background: Some(Background::Color(car_accent)),
                                border: Border {
                                    radius: 3.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }
                        }),
                        column![
                            row![
                                text(car.maker.to_uppercase()).size(11).color(slate),
                                Space::new().width(8),
                                container(
                                    text(format!("{} | {}", car.class.to_uppercase(), engine_label))
                                        .size(10)
                                        .color(gold),
                                )
                                .padding([2, 7])
                                .style(move |_| iced::widget::container::Style {
                                    background: Some(Background::Color(Color::from_rgba8(24, 34, 48, 0.92))),
                                    border: Border {
                                        color: Color::from_rgba8(255, 210, 74, 0.55),
                                        width: 1.0,
                                        radius: 4.0.into(),
                                    },
                                    ..Default::default()
                                }),
                            ]
                            .align_y(Alignment::Center),
                            text(car.name.to_uppercase()).size(22).color(Color::WHITE),
                        ]
                        .spacing(3),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    Space::new().height(4),
                    rating_bar("SPEED", car.ratings.speed, cyan),
                    rating_bar("ACCEL", car.ratings.accel, emerald),
                    rating_bar("HANDLING", car.ratings.handling, gold),
                    rating_bar("BRAKING", car.ratings.braking, Color::from_rgb8(255, 134, 96)),
                    Space::new().height(4),
                    row![
                        spec_chip("POWER", power_label, slate),
                        spec_chip("0-100", zero_label, slate),
                        spec_chip("TOP", top_speed_label, slate),
                    ]
                    .spacing(10),
                    row![
                        spec_chip("WEIGHT", weight_label, slate),
                        spec_chip("DRIVE", drive_label, cyan),
                        spec_chip("STEER", self.steer_sens.label().to_owned(), gold),
                    ]
                    .spacing(10),
                ]
                .spacing(8),
            )
            .width(296.0)
            .padding([14, 15])
            .style(move |_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.48)))
            .into()
        } else {
            Space::new().width(0).into()
        };

        let right_overlay: SurfaceElement<'a, String> = if self.flow == RaceFlow::TrackSelect {
            let mut stage_rows: Vec<SurfaceElement<'a, String>> = Vec::with_capacity(self.stages.len());
            for (idx, st) in self.stages.iter().enumerate() {
                let active = idx == self.selected_stage_idx;
                let border_c = if active {
                    gold
                } else {
                    Color::from_rgba8(96, 224, 245, 0.25)
                };
                let bg_c = if active {
                    Color::from_rgba8(32, 48, 72, 0.88)
                } else {
                    Color::from_rgba8(14, 20, 32, 0.72)
                };
                let title_c = if active { gold } else { Color::WHITE };
                let badge = if st.biome.is_empty() {
                    st.difficulty.to_uppercase()
                } else {
                    st.biome.to_uppercase()
                };
                let meta_line = match (st.best_time, st.best_place) {
                    (Some(bt), Some(bp)) => format!(
                        "[{badge}] {}C  BEST {} P{bp}",
                        st.field_size,
                        format_race_time(bt)
                    ),
                    (Some(bt), None) => format!(
                        "[{badge}] {}C  BEST {}",
                        st.field_size,
                        format_race_time(bt)
                    ),
                    _ => format!("[{badge}]  {} CARS  {} LAPS", st.field_size, st.total_laps),
                };
                stage_rows.push(
                    container(
                        row![
                            text(format!("{}. {}", idx + 1, st.name.to_uppercase()))
                                .size(13)
                                .color(title_c),
                            Space::new().width(Length::Fill),
                            text(meta_line)
                                .size(11)
                                .color(slate),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([5, 10])
                    .style(move |_| iced::widget::container::Style {
                        background: Some(Background::Color(bg_c)),
                        border: Border {
                            color: border_c,
                            width: if active { 1.5 } else { 1.0 },
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    })
                    .into(),
                );
            }

            let chosen_name = self
                .selected_car()
                .map_or("CAR", |c| c.name.as_str())
                .to_uppercase();
            let diff_text = match self.difficulty {
                Difficulty::Easy => "<  EASY  >",
                Difficulty::Normal => "<  NORMAL  >",
                Difficulty::Hard => "<  HARD  >",
            };
            container(
                column![
                    text("SELECT TRACK & RACE SETTINGS")
                        .size(15)
                        .color(gold),
                    text(format!("SELECTED CAR: {chosen_name}"))
                        .size(12)
                        .color(cyan),
                    column(stage_rows).spacing(4),
                    row![
                        text("AI DIFFICULTY").size(12).color(slate),
                        Space::new().width(Length::Fill),
                        text(diff_text).size(13).color(emerald),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        text("STEER SENSITIVITY").size(12).color(slate),
                        Space::new().width(Length::Fill),
                        text(self.steer_sens.label()).size(12).color(gold),
                    ]
                    .align_y(Alignment::Center),
                    text("[W/S] Track  |  [A/D] Difficulty  |  [T] Steer  |  [ENTER] Start  |  [ESC] Back")
                        .size(11)
                        .color(slate),
                ]
                .spacing(7),
            )
            .width(452.0)
            .padding([12, 16])
            .style(move |_| hud_panel_style(gold))
            .into()
        } else {
            Space::new().width(0).into()
        };

        let toast_banner: SurfaceElement<'a, String> = if let Some((msg, _)) = toast {
            container(text(msg.clone()).size(14).color(gold))
                .padding([6, 16])
                .style(move |_| hud_panel_style(gold))
                .into()
        } else {
            Space::new().height(0).into()
        };

        let controls_hint = if self.flow == RaceFlow::TrackSelect {
            "[W / S] Select Track   |   [A / D] Difficulty   |   [ENTER] Start Race   |   [ESC] Back to Garage"
        } else {
            "[A / D] Browse Cars   |   [ENTER] Select Track   |   [DRAG] Orbit   |   [T] Steer   |   [ESC] Quit"
        };

        let bottom_bar = container(
            row![
                carousel_pills(&self.cars, self.selected_car_idx, cyan, slate),
                Space::new().width(Length::Fill),
                text(controls_hint).size(12).color(Color::WHITE),
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 16])
        .style(move |_| hud_panel_style(Color::from_rgba8(96, 224, 245, 0.40)));

        container(
            column![
                top_bar,
                toast_banner,
                row![
                    left_panel,
                    Space::new().width(Length::Fill),
                    right_overlay,
                ]
                .height(Length::Fill)
                .align_y(Alignment::Center),
                bottom_bar,
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 16.0,
            right: 20.0,
            bottom: 16.0,
            left: 20.0,
        })
        .into()
    }
}

fn rating_bar<'a>(label: &'static str, value: f32, fill_color: Color) -> SurfaceElement<'a, String> {
    let track_w = 144.0_f32;
    let norm = (value / 10.0).clamp(0.0, 1.0);
    let fill_w = track_w * norm;
    row![
        text(label).size(11).color(Color::from_rgb8(190, 206, 226)).width(66),
        container(
            row![
                container(Space::new().width(fill_w).height(7.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(fill_color)),
                        border: Border {
                            radius: 3.5.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }),
                Space::new().width(Length::Fill),
            ],
        )
        .width(track_w)
        .height(7.0)
        .style(|_| iced::widget::container::Style {
            background: Some(Background::Color(Color::from_rgba8(22, 32, 48, 0.92))),
            border: Border {
                radius: 3.5.into(),
                ..Default::default()
            },
            ..Default::default()
        }),
        text(format!("{value:.1}")).size(11).color(Color::WHITE).width(32),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn spec_chip<'a>(label: &'static str, value: String, value_color: Color) -> SurfaceElement<'a, String> {
    container(
        column![
            text(label).size(9).color(Color::from_rgb8(136, 156, 182)),
            text(value).size(12).color(value_color),
        ]
        .spacing(1),
    )
    .width(Length::Fill)
    .padding([5, 8])
    .style(|_| iced::widget::container::Style {
        background: Some(Background::Color(Color::from_rgba8(18, 26, 40, 0.86))),
        border: Border {
            color: Color::from_rgba8(96, 224, 245, 0.24),
            width: 1.0,
            radius: 5.0.into(),
        },
        ..Default::default()
    })
    .into()
}

fn carousel_pills<'a>(
    cars: &'a [CarEntry],
    active_idx: usize,
    cyan: Color,
    slate: Color,
) -> SurfaceElement<'a, String> {
    if cars.is_empty() {
        return Space::new().width(0).into();
    }
    let n = cars.len();
    let prev_idx = (active_idx + n - 1) % n;
    let next_idx = (active_idx + 1) % n;
    let mut indices = Vec::with_capacity(3);
    if n >= 3 {
        indices.extend([prev_idx, active_idx, next_idx]);
    } else if n == 2 {
        indices.extend([active_idx, next_idx]);
    } else {
        indices.push(active_idx);
    }

    let mut pills: Vec<SurfaceElement<'a, String>> = Vec::with_capacity(indices.len());
    for idx in indices {
        let car = &cars[idx];
        let is_active = idx == active_idx;
        let label_color = if is_active { cyan } else { slate };
        let border_color = if is_active {
            cyan
        } else {
            Color::from_rgba8(96, 224, 245, 0.22)
        };
        pills.push(
            container(text(car.name.to_uppercase()).size(11).color(label_color))
                .padding([4, 9])
                .style(move |_| iced::widget::container::Style {
                    background: Some(Background::Color(if is_active {
                        Color::from_rgba8(24, 44, 68, 0.92)
                    } else {
                        Color::from_rgba8(12, 18, 30, 0.72)
                    })),
                    border: Border {
                        color: border_color,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .into(),
        );
    }
    row(pills).spacing(6).align_y(Alignment::Center).into()
}

pub(super) fn compute_car_wheel_poses(
    angle: f32,
    scale: f32,
    drop_y: f32,
) -> (Vec3, Quat, [(&'static str, Vec3); 4]) {
    let body_pos = Vec3::new(
        0.0,
        TURNTABLE_TOP_Y + GARAGE_CHASSIS_GROUND_OFFSET * scale + drop_y,
        0.0,
    );
    let rot = Quat::from_rotation_y(angle);
    let wheels = [
        (WHEEL_OFFSETS[0].0, body_pos + rot * (WHEEL_OFFSETS[0].1 * scale)),
        (WHEEL_OFFSETS[1].0, body_pos + rot * (WHEEL_OFFSETS[1].1 * scale)),
        (WHEEL_OFFSETS[2].0, body_pos + rot * (WHEEL_OFFSETS[2].1 * scale)),
        (WHEEL_OFFSETS[3].0, body_pos + rot * (WHEEL_OFFSETS[3].1 * scale)),
    ];
    (body_pos, rot, wheels)
}

fn pose_car(
    scene: &mut LightingEnvSession,
    car_id: &str,
    angle: f32,
    scale: f32,
    drop_y: f32,
) {
    let (body_pos, rot, wheels) = compute_car_wheel_poses(angle, scale, drop_y);
    let scale_vec = Vec3::splat(scale);
    scene.set_node_pose(&format!("car_{car_id}"), body_pos, rot, scale_vec);
    for (wname, wpos) in wheels {
        scene.set_node_pose(&format!("car_{car_id}_wheel_{wname}"), wpos, rot, scale_vec);
    }
}

fn park_car(scene: &mut LightingEnvSession, car_id: &str) {
    let parked = Vec3::new(0.0, GARAGE_PARK_Y, 0.0);
    scene.set_node_pose(&format!("car_{car_id}"), parked, Quat::IDENTITY, Vec3::ONE);
    for (wname, _) in WHEEL_OFFSETS {
        scene.set_node_pose(
            &format!("car_{car_id}_wheel_{wname}"),
            parked,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::{CarAudioSpec, CarRatings, CarStats};

    fn sample_cars(n: usize) -> Vec<CarEntry> {
        (0..n)
            .map(|i| CarEntry {
                id: format!("car_{i}"),
                name: format!("Car {i}"),
                maker: "Maker".into(),
                class: "S1".into(),
                model: format!("assets/cars/car_{i}.glb"),
                wheel: format!("assets/cars/car_{i}-wheel.glb"),
                color: [0.8, 0.2, 0.2],
                stats: CarStats {
                    power_hp: 700 + i as u32 * 50,
                    zero_100_s: 2.8,
                    top_speed_kmh_real: 330,
                    weight_kg: 1400,
                    drivetrain: "RWD".into(),
                },
                ratings: CarRatings {
                    speed: 8.5,
                    accel: 8.5,
                    handling: 8.5,
                    braking: 8.5,
                },
                handling: None,
                audio: CarAudioSpec {
                    engine: "v8".into(),
                    pitch: 1.0,
                },
            })
            .collect()
    }

    fn sample_stages() -> Vec<StageSummary> {
        vec![
            StageSummary {
                name: "Prism Coast".into(),
                biome: "Coast".into(),
                difficulty: "Beginner".into(),
                field_size: 6,
                total_laps: 3,
                best_time: None,
                best_place: None,
            },
            StageSummary {
                name: "Azure Canyon".into(),
                biome: "Canyon".into(),
                difficulty: "Intermediate".into(),
                field_size: 6,
                total_laps: 3,
                best_time: None,
                best_place: None,
            },
            StageSummary {
                name: "Skyway Coaster".into(),
                biome: "Skyway".into(),
                difficulty: "Expert 3D".into(),
                field_size: 4,
                total_laps: 3,
                best_time: None,
                best_place: None,
            },
        ]
    }

    #[test]
    fn garage_car_and_stage_selection_wrap_and_track_swap() {
        let mut g = GarageHudState::new(
            sample_cars(9),
            sample_stages(),
            Some("car_0"),
            0,
            Difficulty::Normal,
            SteeringSensitivity::Medium,
            0.45,
        );
        assert_eq!(g.flow, RaceFlow::Garage);
        assert_eq!(g.selected_car_idx, 0);

        g.prev_car();
        assert_eq!(g.selected_car_idx, 8);
        assert_eq!(g.outgoing_car_idx, Some(0));
        assert_eq!(g.swap_timer, 0.0);

        g.next_car();
        assert_eq!(g.selected_car_idx, 0);
        assert_eq!(g.outgoing_car_idx, Some(8));

        g.open_track_select();
        assert_eq!(g.flow, RaceFlow::TrackSelect);
        g.prev_stage();
        assert_eq!(g.selected_stage_idx, 2);
        g.next_stage();
        assert_eq!(g.selected_stage_idx, 0);

        g.next_difficulty();
        assert_eq!(g.difficulty, Difficulty::Hard);
        g.next_difficulty();
        assert_eq!(g.difficulty, Difficulty::Easy);
        g.prev_difficulty();
        assert_eq!(g.difficulty, Difficulty::Hard);

        assert_eq!(g.cycle_steer_sens(), SteeringSensitivity::High);
        g.close_track_select();
        assert_eq!(g.flow, RaceFlow::Garage);
    }

    #[test]
    fn wheel_pose_sits_flush_on_turntable_top() {
        let (_body, _rot, wheels) = compute_car_wheel_poses(0.75, 1.0, 0.0);
        for (_, wpos) in wheels {
            let tire_bottom_y = wpos.y - 0.35;
            assert!(
                (tire_bottom_y - TURNTABLE_TOP_Y).abs() < 1e-4,
                "expected tire bottom flush on turntable top {TURNTABLE_TOP_Y}, got {tire_bottom_y}"
            );
        }
    }

    #[test]
    fn rapid_car_switch_queues_earlier_outgoing_car_for_parking() {
        let mut g = GarageHudState::new(
            sample_cars(9),
            sample_stages(),
            Some("car_0"),
            0,
            Difficulty::Normal,
            SteeringSensitivity::Medium,
            0.45,
        );
        g.next_car();
        assert_eq!(g.selected_car_idx, 1);
        assert_eq!(g.outgoing_car_idx, Some(0));
        assert!(g.pending_park_cars.is_empty());

        // Second rapid tap before 0.35s finishes queues car 0 for parking.
        g.next_car();
        assert_eq!(g.selected_car_idx, 2);
        assert_eq!(g.outgoing_car_idx, Some(1));
        assert_eq!(g.pending_park_cars, vec![0]);

        // Cycling directly back to queued car 0 removes car 0 from pending_park_cars and queues car 1.
        g.select_car_index(0);
        assert_eq!(g.selected_car_idx, 0);
        assert_eq!(g.outgoing_car_idx, Some(2));
        assert_eq!(g.pending_park_cars, vec![1]);
    }
}
