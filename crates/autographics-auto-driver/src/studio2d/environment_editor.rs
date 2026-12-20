//! Studio edits the same ordered vegetation strokes, wind and casters as the runtime.
use super::environment_gizmos::{pick_prop, pick_region, wind_corner};
use super::environment_store::{save_config, PropChanges};
use super::{Studio2dSession, StudioViewMode};
use crate::window2d::{
    Environment2d, FoliagePatch2d, FoliageSpecies2d, Game2dProjectDoc, PropDoc, Shadow2d,
    ShadowMode2d, WindRegion2d, Window2dSession,
};
use std::{collections::BTreeMap, fs, mem, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentTool {
    Brush,
    Wind,
    Prop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowSource {
    Off,
    Scene,
    Custom,
}

impl ShadowSource {
    pub fn of(prop: &PropDoc) -> Self {
        if prop.shadow.is_some() {
            Self::Custom
        } else if prop.cast_sun_shadow {
            Self::Scene
        } else {
            Self::Off
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EnvironmentMsg {
    Zone(String),
    Tool(EnvironmentTool),
    Guides(bool),
    DrawRegion(bool),
    SelectRegion(usize),
    DeleteRegion,
    RaiseRegion(bool),
    RegionAngle(f32),
    RegionStrength(f32),
    Feather(f32),
    SelectProp(usize),
    CustomOnly(bool),
    Source(ShadowSource),
    EndSlider,
    Species(FoliageSpecies2d),
    Erase(bool),
    Round(bool),
    Radius(f32),
    Height(f32),
    Density(f32),
    Seed(u64),
    WindAngle(f32),
    Strength(f32),
    Speed(f32),
    Gust(f32),
    Mode(ShadowMode2d),
    Angle(f32),
    Length(f32),
    Opacity(f32),
    Softness(f32),
    ContactSize(f32),
    ContactOpacity(f32),
    Follow(bool),
    Seasonal(bool),
    Replace(bool),
    Interaction(f32),
    Hour(f32),
    Animate(bool),
    Undo,
    Redo,
    Save,
}

#[derive(Clone, Debug)]
pub struct EnvironmentPanel {
    pub zone: String,
    pub zones: Vec<String>,
    pub config: Environment2d,
    pub brush: FoliagePatch2d,
    pub radius: f32,
    pub hour: f32,
    pub animate: bool,
    pub dirty: bool,
    pub tool: EnvironmentTool,
    pub guides: bool,
    pub drawing: bool,
    pub region: Option<usize>,
    pub props: Vec<PropDoc>,
    pub prop: Option<usize>,
    pub custom_only: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

impl Default for EnvironmentPanel {
    fn default() -> Self {
        Self {
            zone: String::new(),
            zones: vec![],
            config: Environment2d::default(),
            brush: FoliagePatch2d::default(),
            radius: 1.0,
            hour: 12.0,
            animate: true,
            dirty: false,
            tool: EnvironmentTool::Brush,
            guides: true,
            drawing: false,
            region: None,
            props: vec![],
            prop: None,
            custom_only: false,
            can_undo: false,
            can_redo: false,
        }
    }
}

// Undo swaps just the data targeted by an edit. A drag, including a slider
// drag, contributes one entry. Strokes store only their appended tail.
enum Edit {
    Strokes(usize, Vec<FoliagePatch2d>),
    Wind(crate::window2d::Wind2d, Option<usize>),
    Prop(usize, bool, Option<Shadow2d>),
    Scene(Shadow2d),
    Ground(bool, bool, f32),
}

impl Edit {
    fn wind(p: &EnvironmentPanel) -> Self {
        Self::Wind(p.config.wind.clone(), p.region)
    }
    fn prop(p: &EnvironmentPanel, i: usize) -> Self {
        Self::Prop(i, p.props[i].cast_sun_shadow, p.props[i].shadow)
    }
    fn swap(&mut self, p: &mut EnvironmentPanel) {
        let cfg = &mut p.config;
        match self {
            Self::Strokes(index, tail) => {
                let old = cfg.foliage.split_off(*index);
                cfg.foliage.append(tail);
                *tail = old;
            }
            Self::Wind(wind, selected) => {
                mem::swap(&mut cfg.wind, wind);
                mem::swap(&mut p.region, selected);
            }
            Self::Prop(i, cast, value) => {
                p.prop = Some(*i);
                mem::swap(&mut p.props[*i].cast_sun_shadow, cast);
                mem::swap(&mut p.props[*i].shadow, value);
            }
            Self::Scene(shadow) => mem::swap(&mut cfg.shadow, shadow),
            Self::Ground(seasonal, replace, radius) => {
                mem::swap(&mut cfg.seasonal, seasonal);
                mem::swap(&mut cfg.replace_scatter, replace);
                mem::swap(&mut cfg.interaction_radius, radius);
            }
        }
    }
}

struct ZoneHistory {
    saved: Environment2d,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

enum DragKind {
    New,
    Move(WindRegion2d),
    Resize([f32; 2]),
}

struct WindDrag {
    start: [f32; 2],
    kind: DragKind,
    moved: bool,
}

pub(super) struct EnvironmentEditor {
    pub preview: Box<Window2dSession>,
    pub camera: [f32; 4],
    pub tick: Instant,
    original: String,
    pending: BTreeMap<String, Environment2d>,
    changes: PropChanges,
    // Only project-authored objects are editable. on_ready scripts can insert
    // or remove props, so the runtime index need not equal the JSON array index.
    authored: BTreeMap<String, Vec<(String, bool, Option<Shadow2d>)>>,
    slots: Vec<(usize, usize)>,
    history: BTreeMap<String, ZoneHistory>,
    slider: Option<mem::Discriminant<EnvironmentMsg>>,
    last_stamp: Option<[f32; 2]>,
    drag: Option<WindDrag>,
}

impl EnvironmentEditor {
    fn sync_props(&mut self, p: &mut EnvironmentPanel) {
        p.props.clear();
        self.slots.clear();
        let Some(source) = self.authored.get(&p.zone) else {
            return;
        };
        let mut by_id = BTreeMap::<_, std::collections::VecDeque<_>>::new();
        for (index, (id, ..)) in source.iter().enumerate() {
            by_id.entry(id).or_default().push_back(index);
        }
        for (slot, prop) in self.preview.props.iter().enumerate() {
            if let Some(index) = by_id.get_mut(&prop.id).and_then(|q| q.pop_front()) {
                p.props.push(prop.clone());
                self.slots.push((slot, index));
            }
        }
    }

    fn record(&mut self, p: &EnvironmentPanel, edit: Edit) {
        let h = self.history.get_mut(&p.zone).unwrap();
        h.undo.push(edit);
        h.redo.clear();
    }

    fn update_state(&self, p: &mut EnvironmentPanel) {
        let history = &self.history[&p.zone];
        p.can_undo = !history.undo.is_empty();
        p.can_redo = !history.redo.is_empty();
        p.dirty = !self.pending.is_empty() || !self.changes.is_empty();
    }

    fn preview_prop(&mut self, p: &EnvironmentPanel, i: usize) {
        let (slot, index) = self.slots[i];
        let prop = &p.props[i];
        let target = &mut self.preview.props[slot];
        target.cast_sun_shadow = prop.cast_sun_shadow;
        target.shadow = prop.shadow;
        let (_, cast, shadow) = &self.authored[&p.zone][index];
        let edits = self.changes.entry(p.zone.clone()).or_default();
        if *cast == prop.cast_sun_shadow && *shadow == prop.shadow {
            edits.remove(&index);
        } else {
            edits.insert(index, (prop.cast_sun_shadow, prop.shadow));
        }
        if edits.is_empty() {
            self.changes.remove(&p.zone);
        }
    }

    fn save(&mut self, root: &std::path::Path, p: &mut EnvironmentPanel) -> Result<(), String> {
        if !p.dirty {
            return Ok(());
        }
        self.original = save_config(root, &self.original, &self.pending, &self.changes)?;
        let mut root_changed = false;
        for (id, env) in mem::take(&mut self.pending) {
            self.history.get_mut(&id).unwrap().saved = env.clone();
            if let Some(doc) = self.preview.zone_docs.get_mut(&id) {
                doc.environment = Some(env);
            } else {
                self.preview.default_environment = env;
                root_changed = true;
            }
        }
        if root_changed {
            // A root map can coexist with other maps inheriting its environment.
            // After the batch save their old stroke/region indices are invalid.
            for (id, history) in &mut self.history {
                if self
                    .preview
                    .zone_docs
                    .get(id)
                    .is_some_and(|d| d.environment.is_none())
                {
                    history.saved.clone_from(&self.preview.default_environment);
                    history.undo.retain(|edit| matches!(edit, Edit::Prop(..)));
                    history.redo.retain(|edit| matches!(edit, Edit::Prop(..)));
                    if id == &p.zone {
                        p.config.clone_from(&history.saved);
                        p.region = None;
                        p.drawing = false;
                        self.preview.set_environment(p.config.clone());
                    }
                }
            }
        }
        for (id, changes) in mem::take(&mut self.changes) {
            let source = self.authored.get_mut(&id).unwrap();
            for (i, (cast, shadow)) in changes {
                source[i].1 = cast;
                source[i].2 = shadow;
            }
        }
        self.update_state(p);
        Ok(())
    }

    fn focus(&mut self, center: [f32; 2], size: [f32; 2]) {
        let [_, _, w, h] = self.camera;
        let ratio = h / w;
        let width = (size[0].max(size[1] / ratio) * 1.35)
            .max(w.min(18.))
            .clamp(1., 250.);
        self.camera = [
            center[0] - width * 0.5,
            center[1] - width * ratio * 0.5,
            width,
            width * ratio,
        ];
    }
}

impl Studio2dSession {
    pub(super) fn edit_environment(
        &mut self,
        zone: Option<&str>,
        config: Option<Environment2d>,
        camera: Option<[f32; 4]>,
        time: Option<f32>,
        hour: Option<f32>,
    ) -> Result<(), String> {
        if camera.is_some_and(|c| c[2] <= 0.0 || c[3] <= 0.0 || !c.iter().all(|v| v.is_finite())) {
            return Err("Environment preview requires a positive camera extent".into());
        }
        let panel = &mut self.ui.environment;
        if self.environment_editor.is_none() {
            let original = fs::read_to_string(self.work_dir.join("project.json"))
                .map_err(|e| e.to_string())?;
            let preview = Box::new(Window2dSession::load(&self.work_dir)?);
            let doc: Game2dProjectDoc =
                serde_json::from_str(&original).map_err(|e| e.to_string())?;
            let props = |v: Vec<PropDoc>| {
                v.into_iter()
                    .map(|p| (p.id, p.cast_sun_shadow, p.shadow))
                    .collect()
            };
            let mut authored: BTreeMap<_, _> = doc
                .zones
                .into_iter()
                .map(|(id, z)| (id, props(z.props)))
                .collect();
            if !doc.props.is_empty() {
                authored.insert(preview.current_map.clone(), props(doc.props));
            }
            panel.zones = preview.zone_docs.keys().cloned().collect();
            if !panel.zones.contains(&preview.current_map) {
                panel.zones.push(preview.current_map.clone());
            }
            self.environment_editor = Some(EnvironmentEditor {
                preview,
                camera: self.camera,
                tick: Instant::now(),
                original,
                authored,
                pending: BTreeMap::new(),
                changes: BTreeMap::new(),
                history: BTreeMap::new(),
                slots: Vec::new(),
                last_stamp: None,
                drag: None,
                slider: None,
            });
        }
        let editor = self.environment_editor.as_mut().unwrap();
        let game = &mut editor.preview;
        if let Some(zone) = zone {
            if zone != game.current_map {
                game.switch_zone(zone, None)?;
            }
        }
        if panel.zone != game.current_map || !editor.history.contains_key(&panel.zone) {
            panel.zone.clone_from(&game.current_map);
            editor
                .history
                .entry(panel.zone.clone())
                .or_insert_with(|| ZoneHistory {
                    saved: game.environment.clone(),
                    undo: vec![],
                    redo: vec![],
                });
            panel.config = editor
                .pending
                .get(&panel.zone)
                .unwrap_or(&game.environment)
                .clone();
            game.set_environment(panel.config.clone());
            editor.camera = [game.cam.left, game.cam.top, game.cam.width, game.cam.height];
            editor.last_stamp = None;
            editor.slider = None;
            editor.drag = None;
            panel.prop = None;
            panel.custom_only = false;
            panel.region = None;
            panel.drawing = false;
            editor.sync_props(panel);
            editor.update_state(panel);
        }
        if let Some(cam) = camera {
            editor.camera = cam;
        }
        if let Some(t) = time {
            editor.preview.elapsed_sec = t.max(0.0);
            panel.animate = false;
        }
        if let Some(h) = hour {
            panel.hour = h.clamp(0.0, 23.99);
        }
        editor.tick = Instant::now();
        self.ui.view_mode = StudioViewMode::Environment;
        self.ui.status_line = format!("Editing {}", panel.zone);
        if let Some(config) = config {
            panel.config = config;
            panel.region = None;
            let history = editor.history.get_mut(&panel.zone).unwrap();
            history.undo.clear();
            history.redo.clear();
            self.preview_changes(None);
        }
        Ok(())
    }

    fn preview_changes(&mut self, prop: Option<usize>) {
        let panel = &mut self.ui.environment;
        let editor = self
            .environment_editor
            .as_mut()
            .expect("active environment");
        if let Some(i) = prop {
            editor.preview_prop(panel, i);
        } else {
            if editor.history[&panel.zone].saved == panel.config {
                editor.pending.remove(&panel.zone);
            } else {
                editor
                    .pending
                    .insert(panel.zone.clone(), panel.config.clone());
            }
            editor.preview.set_environment(panel.config.clone());
        }
        editor.update_state(panel);
        self.ui.status_line = if panel.dirty {
            "Unsaved environment changes".into()
        } else {
            "Up to date".into()
        };
    }

    pub(super) fn add_patch(&mut self, patch: FoliagePatch2d) -> Result<(), String> {
        if self.ui.view_mode != StudioViewMode::Environment || self.environment_editor.is_none() {
            self.edit_environment(None, None, None, None, None)?;
        }
        let editor = self.environment_editor.as_mut().unwrap();
        let patches = &self.ui.environment.config.foliage;
        editor.record(&self.ui.environment, Edit::Strokes(patches.len(), vec![]));
        self.ui.environment.config.foliage.push(patch);
        self.preview_changes(None);
        Ok(())
    }

    /// Stamp at a fixed spacing in world coordinates regardless of event frequency.
    pub(super) fn paint_environment(&mut self, pos: [f32; 2], start: bool) {
        let Some(editor) = self.environment_editor.as_mut() else {
            return;
        };
        let panel = &mut self.ui.environment;
        let r = panel.radius;
        let spacing = r * 0.8;
        let prev = if start { None } else { editor.last_stamp };
        let [x, y] = prev.unwrap_or(pos);
        let [dx, dy] = [pos[0] - x, pos[1] - y];
        let distance = dx.hypot(dy);
        if prev.is_some() && distance < spacing {
            return;
        }
        if prev.is_none() {
            editor.record(panel, Edit::Strokes(panel.config.foliage.len(), vec![]));
        }
        let steps = ((distance / spacing) as usize).clamp(1, 64);
        for i in 1..=steps {
            let k = i as f32 / steps as f32;
            let (cx, cy) = (x + k * dx, y + k * dy);
            panel.config.foliage.push(FoliagePatch2d {
                min: [cx - r, cy - r],
                max: [cx + r, cy + r],
                seed: panel
                    .brush
                    .seed
                    .wrapping_add(panel.config.foliage.len() as u64),
                ..panel.brush.clone()
            });
        }
        editor.last_stamp = Some(pos);
        self.preview_changes(None);
    }

    pub(super) fn environment_pointer(&mut self, pos: [f32; 2], start: bool, pixel: f32) {
        let Some(editor) = self.environment_editor.as_mut() else {
            return;
        };
        let p = &mut self.ui.environment;
        if start {
            editor.slider = None;
            editor.drag = None;
        }
        match p.tool {
            EnvironmentTool::Brush => return self.paint_environment(pos, start),
            EnvironmentTool::Prop => {
                if start {
                    p.prop = pick_prop(&p.props, pos);
                    if p.prop.is_some_and(|i| p.props[i].shadow.is_none()) {
                        p.custom_only = false;
                    }
                }
                return;
            }
            EnvironmentTool::Wind => {}
        }

        let regions = &p.config.wind.regions;
        if start {
            let corner = p.region.and_then(|i| regions.get(i)).and_then(|r| {
                let [x, y] = wind_corner(r, pos, pixel)?;
                let ends = [r.min, r.max];
                Some([ends[1 - x][0], ends[1 - y][1]])
            });
            let kind = if p.drawing {
                DragKind::New
            } else if let Some(fixed) = corner {
                DragKind::Resize(fixed)
            } else {
                // A list selection can move a covered region. Clicking without
                // moving still selects the topmost region on mouse release.
                let hit = pick_region(regions, pos);
                let selected = p
                    .region
                    .filter(|&i| pick_region(&regions[i..=i], pos).is_some());
                p.region = selected.or(hit);
                let Some(i) = p.region else { return };
                DragKind::Move(regions[i].clone())
            };
            editor.drag = Some(WindDrag {
                start: pos,
                kind,
                moved: false,
            });
            return;
        }
        let Some(mut drag) = editor.drag.take() else {
            return;
        };
        let dx = pos[0] - drag.start[0];
        let dy = pos[1] - drag.start[1];
        if !drag.moved {
            if dx.hypot(dy) < 3.0 * pixel {
                editor.drag = Some(drag);
                return;
            }
            editor.record(p, Edit::wind(p));
            drag.moved = true;
            if matches!(drag.kind, DragKind::New) {
                let w = &mut p.config.wind;
                p.region = Some(w.regions.len());
                w.regions.push(WindRegion2d {
                    min: drag.start,
                    max: pos,
                    angle: w.angle,
                    strength: (w.strength * 1.7).clamp(0.15, 0.65),
                    feather: 0.0,
                });
                p.drawing = false;
            }
        }
        let r = &mut p.config.wind.regions[p.region.unwrap()];
        if let DragKind::Move(ref original) = drag.kind {
            r.min = [original.min[0] + dx, original.min[1] + dy];
            r.max = [original.max[0] + dx, original.max[1] + dy];
        } else {
            let fixed = match drag.kind {
                DragKind::Resize(fixed) => fixed,
                _ => drag.start,
            };
            for a in 0..2 {
                let d = pos[a] - fixed[a];
                let end = fixed[a] + d.abs().max(0.1).copysign(d);
                r.min[a] = fixed[a].min(end);
                r.max[a] = fixed[a].max(end);
            }
            if matches!(drag.kind, DragKind::New) {
                r.feather = ((r.max[0] - r.min[0]).min(r.max[1] - r.min[1]) * 0.15).min(1.0);
            }
        }
        editor.drag = Some(drag);
        self.preview_changes(None);
    }

    pub(super) fn end_environment_drag(&mut self) {
        let Some(editor) = self.environment_editor.as_mut() else {
            return;
        };
        editor.last_stamp = None;
        if let Some(WindDrag {
            start,
            kind: DragKind::Move(_),
            moved: false,
        }) = editor.drag.take()
        {
            let p = &mut self.ui.environment;
            p.region = pick_region(&p.config.wind.regions, start);
        }
    }

    pub(super) fn cancel_environment_drag(&mut self) {
        let Some(editor) = self.environment_editor.as_mut() else {
            return;
        };
        let changed = editor.last_stamp.take().is_some()
            || editor.drag.as_ref().is_some_and(|drag| drag.moved);
        editor.drag = None;
        self.ui.environment.drawing = false;
        if changed {
            let _ = self.environment_msg(EnvironmentMsg::Undo);
        }
    }

    pub(super) fn environment_msg(&mut self, msg: EnvironmentMsg) -> Result<(), String> {
        use EnvironmentMsg::*;
        if self.environment_editor.is_none() {
            self.edit_environment(None, None, None, None, None)?;
        }
        let editor = self.environment_editor.as_mut().unwrap();
        let p = &mut self.ui.environment;
        let slider = match msg {
            WindAngle(_) | Strength(_) | Speed(_) | Gust(_) | RegionAngle(_)
            | RegionStrength(_) | Feather(_) | Angle(_) | Length(_) | Opacity(_) | Softness(_)
            | ContactSize(_) | ContactOpacity(_) | Interaction(_) => Some(mem::discriminant(&msg)),
            _ => None,
        };
        let record = slider.is_none() || slider != editor.slider;
        editor.slider = slider;
        editor.drag = None;
        let mut changed_prop = None;
        match msg {
            Zone(zone) => return self.edit_environment(Some(&zone), None, None, None, None),
            Save => {
                editor.save(&self.work_dir, p)?;
                self.ui.status_line = "All environment changes saved to project.json".into();
                return Ok(());
            }
            Undo | Redo => {
                p.drawing = false;
                let h = editor.history.get_mut(&p.zone).unwrap();
                let (from, to) = if msg == Undo {
                    (&mut h.undo, &mut h.redo)
                } else {
                    (&mut h.redo, &mut h.undo)
                };
                let Some(mut edit) = from.pop() else {
                    return Ok(());
                };
                edit.swap(p);
                if let Edit::Prop(i, ..) = edit {
                    changed_prop = Some(i);
                }
                to.push(edit);
            }
            SelectRegion(i) => {
                let r = p.config.wind.regions.get(i).ok_or("Unknown wind region")?;
                p.tool = EnvironmentTool::Wind;
                p.region = Some(i);
                p.drawing = false;
                editor.focus(
                    [(r.min[0] + r.max[0]) * 0.5, (r.min[1] + r.max[1]) * 0.5],
                    [r.max[0] - r.min[0], r.max[1] - r.min[1]],
                );
                return Ok(());
            }
            SelectProp(i) => {
                let prop = p.props.get(i).ok_or("Unknown shadow caster")?;
                p.tool = EnvironmentTool::Prop;
                p.prop = Some(i);
                p.drawing = false;
                editor.focus(prop.world_pos, prop.size);
                return Ok(());
            }
            DeleteRegion | RaiseRegion(_) | RegionAngle(_) | RegionStrength(_) | Feather(_) => {
                let Some(i) = p
                    .region
                    .filter(|_| p.tool == EnvironmentTool::Wind && !p.drawing)
                else {
                    return Ok(());
                };
                let n = p.config.wind.regions.len();
                if matches!(msg, RaiseRegion(true)) && i + 1 >= n
                    || matches!(msg, RaiseRegion(false)) && i == 0
                {
                    return Ok(());
                }
                if record {
                    editor.record(p, Edit::wind(p));
                }
                let regions = &mut p.config.wind.regions;
                match msg {
                    DeleteRegion => {
                        regions.remove(i);
                        p.region = None;
                    }
                    RaiseRegion(up) => {
                        let j = if up { i + 1 } else { i - 1 };
                        regions.swap(i, j);
                        p.region = Some(j);
                    }
                    RegionAngle(v) => regions[i].angle = v,
                    RegionStrength(v) => regions[i].strength = v,
                    Feather(v) => regions[i].feather = v,
                    _ => unreachable!(),
                }
            }
            WindAngle(_) | Strength(_) | Speed(_) | Gust(_) => {
                if record {
                    editor.record(p, Edit::wind(p));
                }
                let wind = &mut p.config.wind;
                match msg {
                    WindAngle(v) => wind.angle = v,
                    Strength(v) => wind.strength = v,
                    Speed(v) => wind.speed = v,
                    Gust(v) => wind.gust = v,
                    _ => unreachable!(),
                }
            }
            Source(source) => {
                let i = p
                    .prop
                    .filter(|_| p.tool == EnvironmentTool::Prop)
                    .ok_or("Select a prop first")?;
                if ShadowSource::of(&p.props[i]) == source {
                    return Ok(());
                }
                editor.record(p, Edit::prop(p, i));
                let target = &mut p.props[i];
                if source == ShadowSource::Custom {
                    target.shadow = Some(p.config.shadow);
                } else {
                    target.shadow = None;
                    target.cast_sun_shadow = source == ShadowSource::Scene;
                }
                changed_prop = Some(i);
            }
            Mode(_) | Angle(_) | Length(_) | Opacity(_) | Softness(_) | ContactSize(_)
            | ContactOpacity(_) | Follow(_) => {
                let shadow = if p.tool == EnvironmentTool::Prop {
                    let i = p.prop.ok_or("Select a prop first")?;
                    if p.props[i].shadow.is_none() {
                        return Err("Choose Custom to edit this shadow".into());
                    }
                    if record {
                        editor.record(p, Edit::prop(p, i));
                    }
                    changed_prop = Some(i);
                    p.props[i].shadow.as_mut().unwrap()
                } else {
                    if record {
                        editor.record(p, Edit::Scene(p.config.shadow));
                    }
                    &mut p.config.shadow
                };
                match msg {
                    Mode(v) => shadow.mode = v,
                    Angle(v) => shadow.angle = v,
                    Length(v) => shadow.length = v,
                    Opacity(v) => shadow.opacity = v,
                    Softness(v) => shadow.softness = v,
                    ContactSize(v) => shadow.contact_size = v,
                    ContactOpacity(v) => shadow.contact_opacity = v,
                    Follow(v) => shadow.follow_sun = v,
                    _ => unreachable!(),
                }
            }
            Seasonal(_) | Replace(_) | Interaction(_) => {
                if record {
                    editor.record(
                        p,
                        Edit::Ground(
                            p.config.seasonal,
                            p.config.replace_scatter,
                            p.config.interaction_radius,
                        ),
                    );
                }
                match msg {
                    Seasonal(v) => p.config.seasonal = v,
                    Replace(v) => p.config.replace_scatter = v,
                    Interaction(v) => p.config.interaction_radius = v,
                    _ => unreachable!(),
                }
            }
            other => {
                match other {
                    Tool(t) => {
                        p.tool = t;
                        p.drawing = false;
                    }
                    Guides(v) => p.guides = v,
                    CustomOnly(v) => p.custom_only = v,
                    DrawRegion(v) => {
                        p.tool = EnvironmentTool::Wind;
                        p.drawing = v;
                        if v {
                            p.guides = true;
                        }
                    }
                    EndSlider => {}
                    Hour(v) => p.hour = v,
                    Animate(v) => p.animate = v,
                    Species(v) => p.brush.species = v,
                    Erase(v) => {
                        p.tool = EnvironmentTool::Brush;
                        p.drawing = false;
                        p.brush.erase = v;
                    }
                    Round(v) => p.brush.round = v,
                    Radius(v) => p.radius = v,
                    Height(v) => p.brush.height = v,
                    Density(v) => p.brush.density = v,
                    Seed(v) => p.brush.seed = v,
                    _ => unreachable!(),
                }
                return Ok(());
            }
        }
        self.preview_changes(changed_prop);
        Ok(())
    }
}
