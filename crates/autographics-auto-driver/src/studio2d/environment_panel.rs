//! Environment workspace. The live game view is composited into the middle slot.
use agp::host::iced_surface::SurfaceElement;
use iced::widget::{button, checkbox, column, container, row, scrollable, slider, text};
use iced::{Alignment, Color, Length, Theme};

use super::environment_editor::EnvironmentMsg::{self, *};
use super::environment_editor::{EnvironmentPanel, EnvironmentTool, ShadowSource};
use super::{Studio2dUi, StudioUiMsg, StudioViewMode};
use crate::window2d::{FoliageSpecies2d, Shadow2d, ShadowMode2d};

type Element<'a> = SurfaceElement<'a, StudioUiMsg>;
const FG: Color = Color::from_rgb(0.94, 0.96, 0.99);
const ACCENT: Color = Color::from_rgb(0.46, 0.89, 0.72);
const MUTED: Color = Color::from_rgb(0.68, 0.77, 0.85);

fn control(active: bool, status: button::Status) -> button::Style {
    button::Style {
        background: Some(
            if active {
                ACCENT
            } else if status == button::Status::Hovered {
                Color::from_rgb(0.24, 0.34, 0.40)
            } else {
                Color::from_rgb(0.12, 0.17, 0.23)
            }
            .into(),
        ),
        text_color: if active {
            Color::from_rgb(0.01, 0.05, 0.04)
        } else {
            FG
        },
        border: iced::Border {
            radius: 5.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn choice(label: &'static str, active: bool, msg: EnvironmentMsg) -> Element<'static> {
    button(text(label).size(12).center().width(Length::Fill))
        .style(move |_: &Theme, status| control(active, status))
        .width(Length::Fill)
        .padding([6, 4])
        .on_press(StudioUiMsg::Environment(msg))
        .into()
}

fn scale(
    name: &'static str,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    msg: fn(f32) -> EnvironmentMsg,
) -> Element<'static> {
    let label = if step >= 1.0 {
        format!("{value:.0}")
    } else if step < 0.01 {
        format!("{value:.3}")
    } else {
        format!("{value:.2}")
    };
    row![
        text(name).size(11).width(78).color(FG),
        slider(min..=max, value.clamp(min, max), move |v| {
            StudioUiMsg::Environment(msg(v))
        })
        .step(step)
        .on_release(StudioUiMsg::Environment(EndSlider))
        .style(|theme: &Theme, status| {
            let mut style = slider::default(theme, status).with_circular_handle(5);
            style.handle.background = ACCENT.into();
            style.rail.backgrounds = (ACCENT.into(), Color::from_rgb(0.24, 0.29, 0.36).into());
            style
        }),
        text(label).size(11).width(39).color(MUTED),
    ]
    .align_y(Alignment::Center)
    .spacing(6)
    .into()
}

fn toggle(
    label: &'static str,
    checked: bool,
    on_toggle: fn(bool) -> EnvironmentMsg,
) -> Element<'static> {
    checkbox(checked)
        .label(label)
        .text_size(12)
        .size(14)
        .spacing(8)
        .style(|theme, status| checkbox::Style {
            text_color: Some(FG),
            ..checkbox::primary(theme, status)
        })
        .on_toggle(move |v| StudioUiMsg::Environment(on_toggle(v)))
        .into()
}

// Keep the rightmost slider position stable for the full turn endpoint.
fn degrees(angle: f32, start: f32) -> f32 {
    if (start..=start + 360.0).contains(&angle) {
        angle
    } else {
        (angle - start).rem_euclid(360.0) + start
    }
}

fn brush_tools(p: &EnvironmentPanel) -> Element<'static> {
    let brush = &p.brush;
    let species = |name, kind| choice(name, brush.species == kind, Species(kind));
    column![
        text("FOLIAGE BRUSH").size(13).color(ACCENT),
        row![
            choice("Paint  B", !brush.erase, Erase(false)),
            choice("Erase  X", brush.erase, Erase(true))
        ]
        .spacing(5),
        row![
            species("Grass", FoliageSpecies2d::Grass),
            species("Wildflower", FoliageSpecies2d::Wildflower)
        ]
        .spacing(5),
        row![
            species("Reed", FoliageSpecies2d::Reed),
            species("Shrub", FoliageSpecies2d::Shrub)
        ]
        .spacing(5),
        row![
            choice("Circle", brush.round, Round(true)),
            choice("Square", !brush.round, Round(false))
        ]
        .spacing(5),
        scale("Radius", p.radius, 0.25, 5.0, 0.05, Radius),
        scale("Height", brush.height, 0.1, 2.5, 0.05, Height),
        scale("Density", brush.density, 1.0, 32.0, 1.0, Density),
        scale("Seed", brush.seed as f32, 1.0, 999.0, 1.0, |v| Seed(
            v as u64
        )),
        text(format!("{} strokes", p.config.foliage.len()))
            .size(12)
            .color(MUTED),
        text("GROUND COVER").size(13).color(ACCENT),
        toggle("Seasonal colors", p.config.seasonal, Seasonal),
        toggle("Replace script scatter", p.config.replace_scatter, Replace),
        scale(
            "Interaction",
            p.config.interaction_radius,
            0.0,
            3.0,
            0.05,
            Interaction
        ),
        text(if p.config.ground_tiles.is_empty() {
            "All ground tiles".to_string()
        } else {
            format!("Ground mask   {}", p.config.ground_tiles.join(", "))
        })
        .size(11)
        .color(MUTED),
    ]
    .spacing(9)
    .into()
}

fn action(label: &'static str, enabled: bool, msg: EnvironmentMsg) -> Element<'static> {
    button(text(label).size(12).center().width(Length::Fill))
        .style(move |_: &Theme, status| {
            let mut style = control(false, status);
            if !enabled {
                style.text_color = Color::from_rgb(0.45, 0.52, 0.58);
            }
            style
        })
        .width(Length::Fill)
        .padding([6, 4])
        .on_press_maybe(enabled.then_some(StudioUiMsg::Environment(msg)))
        .into()
}

fn item(name: String, detail: String, selected: bool, msg: EnvironmentMsg) -> Element<'static> {
    button(
        row![
            text(name).size(12).width(Length::Fill),
            text(detail).size(11).color(if selected {
                Color::from_rgb(0.06, 0.21, 0.20)
            } else {
                MUTED
            }),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .style(move |_: &Theme, s| control(selected, s))
    .padding([7, 8])
    .width(Length::Fill)
    .on_press(StudioUiMsg::Environment(msg))
    .into()
}

fn heading(label: impl Into<String>) -> Element<'static> {
    text(label.into()).size(13).color(ACCENT).into()
}
fn hint(label: impl Into<String>) -> Element<'static> {
    text(label.into()).size(12).color(MUTED).into()
}

fn wind_tools(p: &EnvironmentPanel) -> Element<'static> {
    let regions = &p.config.wind.regions;
    let mut list = column![
        heading(format!("WIND REGIONS   {}", regions.len())),
        choice(
            if p.drawing {
                "Cancel drawing   Esc"
            } else {
                "+  Draw region   N"
            },
            p.drawing,
            DrawRegion(!p.drawing)
        ),
        hint(if regions.is_empty() {
            "Draw a rectangle on the map to add local wind."
        } else {
            "Select to locate on the map. Top rows take priority where regions overlap."
        })
    ]
    .spacing(9);
    for (i, r) in regions.iter().enumerate().rev() {
        list = list.push(item(
            format!("Region  {:02}", i + 1),
            format!("{:.0} deg   {:.2}", r.angle, r.strength),
            p.region == Some(i),
            SelectRegion(i),
        ));
    }
    list.into()
}

fn prop_tools(p: &EnvironmentPanel) -> Element<'static> {
    let custom = p.props.iter().filter(|v| v.shadow.is_some()).count();
    let mut list = column![
        heading(format!("MAP PROPS   {}", p.props.len())),
        row![
            choice("All", !p.custom_only, CustomOnly(false)),
            choice("Custom", p.custom_only, CustomOnly(true))
        ]
        .spacing(5),
        hint(format!("Custom shadows    {custom}")),
    ]
    .spacing(6);
    for (i, prop) in p.props.iter().enumerate() {
        if p.custom_only && prop.shadow.is_none() {
            continue;
        }
        let label = match ShadowSource::of(prop) {
            ShadowSource::Off => "Off",
            ShadowSource::Scene => "Scene",
            ShadowSource::Custom => "Custom",
        };
        list = list.push(item(
            prop.id.clone(),
            label.to_string(),
            p.prop == Some(i),
            SelectProp(i),
        ));
    }
    list.into()
}

fn scene_wind(p: &EnvironmentPanel) -> Element<'static> {
    let wind = &p.config.wind;
    column![
        heading("SCENE WIND"),
        scale(
            "Angle (deg)",
            degrees(wind.angle, 0.),
            0.,
            360.,
            1.,
            WindAngle
        ),
        scale("Strength", wind.strength, 0., 0.65, 0.005, Strength),
        scale("Speed", wind.speed, 0., 8., 0.05, Speed),
        scale("Gust", wind.gust, 0., 1., 0.01, Gust),
    ]
    .spacing(9)
    .into()
}

fn wind_inspector(p: &EnvironmentPanel) -> Element<'static> {
    let regions = &p.config.wind.regions;
    let mut local = column![].spacing(10);
    if p.drawing {
        local = local.push(heading("DRAW REGION")).push(hint(
            "Drag across the map. A new region has the highest priority.",
        ));
    } else if let Some(i) = p.region {
        let r = &regions[i];
        let (w, h) = (r.max[0] - r.min[0], r.max[1] - r.min[1]);
        local = local
            .push(heading(format!("LOCAL WIND   /   {:02}", i + 1)))
            .push(hint(format!(
                "Origin   {:.2},  {:.2}     Size   {:.1} x {:.1}",
                r.min[0], r.min[1], w, h
            )))
            .push(scale(
                "Angle (deg)",
                degrees(r.angle, 0.),
                0.,
                360.,
                1.,
                RegionAngle,
            ))
            .push(scale(
                "Strength",
                r.strength,
                0.,
                0.65,
                0.005,
                RegionStrength,
            ))
            .push(scale(
                "Feather",
                r.feather,
                0.,
                (0.5 * w.min(h)).max(r.feather).max(0.05),
                0.01,
                Feather,
            ))
            .push(hint(
                "Feather softens the inner edges. Speed and gust follow the scene.",
            ))
            .push(
                row![
                    action("Raise", i + 1 < regions.len(), RaiseRegion(true)),
                    action("Lower", i > 0, RaiseRegion(false))
                ]
                .spacing(5),
            )
            .push(choice("Delete region   Del", false, DeleteRegion));
    } else {
        local = local.push(heading("LOCAL WIND")).push(hint(
            "Select a region or draw a new one to adjust its angle, strength and feather.",
        ));
    }
    column![local, scene_wind(p)].spacing(22).into()
}

fn shadow_controls(shadow: Shadow2d) -> Element<'static> {
    let mode = |name, m| choice(name, shadow.mode == m, Mode(m));
    let mut controls = column![
        row![
            mode("Contact", ShadowMode2d::Contact),
            mode("Projected", ShadowMode2d::Projected)
        ]
        .spacing(6),
        row![
            mode("Blob", ShadowMode2d::Blob),
            mode("Combined", ShadowMode2d::Combined)
        ]
        .spacing(6)
    ]
    .spacing(9);
    if matches!(
        shadow.mode,
        ShadowMode2d::Projected | ShadowMode2d::Combined
    ) {
        controls = controls
            .push(toggle("Follow sun", shadow.follow_sun, Follow))
            .push(scale(
                if shadow.follow_sun {
                    "Dawn angle"
                } else {
                    "Angle (deg)"
                },
                degrees(shadow.angle, -180.),
                -180.,
                180.,
                1.,
                Angle,
            ))
            .push(scale("Length", shadow.length, 0., 3., 0.01, Length))
            .push(scale("Opacity", shadow.opacity, 0., 1., 0.01, Opacity))
            .push(scale("Softness", shadow.softness, 0., 3., 0.05, Softness));
    }
    if shadow.mode != ShadowMode2d::Projected {
        controls = controls
            .push(scale(
                "Foot size",
                shadow.contact_size,
                0.,
                3.,
                0.05,
                ContactSize,
            ))
            .push(scale(
                "Foot alpha",
                shadow.contact_opacity,
                0.,
                1.,
                0.01,
                ContactOpacity,
            ));
    }
    controls.into()
}

fn prop_inspector(p: &EnvironmentPanel) -> Element<'static> {
    let mut inspector = column![heading("PROP SHADOW")].spacing(11);
    let Some(i) = p.prop else {
        return inspector
            .push(hint(if p.props.is_empty() {
                "This map has no editable props."
            } else {
                "Click a prop on the map or select its name in the list to edit its shadow."
            }))
            .into();
    };
    let prop = &p.props[i];
    let source = ShadowSource::of(prop);
    let option = |name, v| choice(name, source == v, Source(v));
    inspector = inspector
        .push(text(prop.id.clone()).size(16).color(FG))
        .push(hint(format!(
            "Object {}    /    Ground   {:.1},  {:.1}",
            i + 1,
            prop.world_pos[0],
            prop.foot_y
        )))
        .push(
            row![
                option("Off", ShadowSource::Off),
                option("Scene", ShadowSource::Scene),
                option("Custom", ShadowSource::Custom)
            ]
            .spacing(5),
        );
    match prop.shadow {
        Some(s) => inspector.push(shadow_controls(s)).push(hint(
            "Only this prop changes. Choose Scene to restore the scene preset.",
        )),
        None if prop.cast_sun_shadow => inspector.push(hint(format!(
            "Using the scene preset ({:?}). Choose Custom to adjust this prop independently.",
            p.config.shadow.mode
        ))),
        None => inspector.push(hint(
            "Shadow disabled. Choose Scene to use the scene preset or Custom to edit an independent shadow.",
        )),
    }.into()
}

pub(super) fn view(ui: &Studio2dUi) -> Element<'_> {
    let p = &ui.environment;
    // The live canvas occupies a separate GPU layer, so avoid popup menus that
    // extend into it and would be clipped by the workbench compositor.
    let zone: Element<'_> = if p.zones.len() < 2 {
        text(&p.zone).size(13).color(FG).into()
    } else {
        let i = p.zones.iter().position(|z| z == &p.zone).unwrap_or(0);
        let n = p.zones.len();
        let switch = |id: usize| StudioUiMsg::Environment(Zone(p.zones[id % n].clone()));
        row![
            button(text("<").size(12))
                .style(|_, s| control(false, s))
                .on_press(switch(i + n - 1)),
            text(&p.zone).size(13).color(FG),
            button(text(">").size(12))
                .style(|_, s| control(false, s))
                .on_press(switch(i + 1))
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    };
    let top = container(
        row![
            button(text("Back to scene").size(12))
                .style(|_, s| control(false, s))
                .on_press(StudioUiMsg::SetViewMode(StudioViewMode::Scene2d)),
            text("ENVIRONMENT").color(ACCENT).size(15),
            zone,
            text(&ui.project_title)
                .color(MUTED)
                .width(Length::Fill)
                .size(13),
            text(if p.dirty { "Unsaved" } else { "Saved" })
                .color(if p.dirty {
                    Color::from_rgb(1.0, 0.78, 0.4)
                } else {
                    ACCENT
                })
                .size(12),
            button(text("Save environment").size(13))
                .style(|_, s| control(true, s))
                .on_press(StudioUiMsg::Environment(Save)),
        ]
        .align_y(Alignment::Center)
        .spacing(15),
    )
    .padding(14)
    .center_y(ui.dock_top_h)
    .width(Length::Fill);

    use EnvironmentTool::{Brush, Prop, Wind};
    let tool = |name, t| choice(name, p.tool == t, Tool(t));
    let (left, right, help) = match p.tool {
        Brush => (
            brush_tools(p),
            column![
                scene_wind(p),
                heading("SCENE SHADOW"),
                shadow_controls(p.config.shadow)
            ]
            .spacing(11)
            .into(),
            "Drag to paint or erase",
        ),
        Wind => (
            wind_tools(p),
            wind_inspector(p),
            if p.drawing {
                "Drag to draw a region   /   Esc to cancel"
            } else {
                "Drag inside to move   /   Drag corners to resize"
            },
        ),
        Prop => (
            prop_tools(p),
            prop_inspector(p),
            "Click a prop to select   /   Choose Custom to edit",
        ),
    };
    let scroll = |content: Element<'static>| {
        iced::widget::keyed_column([(
            p.tool,
            scrollable(container(content).padding(12).width(Length::Fill))
                .height(Length::Fill)
                .width(Length::Fill)
                .into(),
        )])
        .height(Length::Fill)
    };
    let tools = column![
        row![
            tool("Brush", Brush),
            tool("Wind", Wind),
            tool("Props", Prop)
        ]
        .spacing(4),
        row![
            action("Undo", p.can_undo, Undo),
            action("Redo", p.can_redo, Redo)
        ]
        .spacing(5),
    ]
    .padding([8, 12])
    .spacing(9);
    let middle = row![
        column![tools, scroll(left)]
            .width(ui.dock_left_w)
            .height(Length::Fill),
        container(text("")).width(Length::Fill).height(Length::Fill),
        scroll(right).width(ui.dock_right_w),
    ]
    .height(Length::Fill)
    .width(Length::Fill);
    let minutes = (p.hour * 60.0).round() as u32;
    let footer = container(column![
        row![
            text("PREVIEW").color(ACCENT).size(12),
            button(text(if p.animate {"Pause wind"} else {"Play wind"}).size(12)).style(|_, s| control(false, s))
                .on_press(StudioUiMsg::Environment(Animate(!p.animate))),
            toggle("Guides   G", p.guides, Guides),
            text(format!("Time   {:02}:{:02}",minutes/60,minutes%60)).color(FG).size(12),
            slider(0.0..=23.75,p.hour,|v| StudioUiMsg::Environment(Hour(v))).step(0.25_f32).width(Length::Fill),
            text(format!("Pointer   {:.1}, {:.1}",ui.cursor_world[0],ui.cursor_world[1])).size(12).color(MUTED),
        ].spacing(18).align_y(Alignment::Center),
        text(format!("{help}     /     Middle drag to pan     /     Scroll to zoom     /     Ctrl+S to save")).size(12).color(MUTED),
        text(&ui.status_line).size(12).color(FG),
    ].spacing(12)).padding(14).width(Length::Fill).height(ui.dock_bottom_h);
    column![top, middle, footer]
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}
