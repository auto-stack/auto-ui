//! Optional construction palette for the fixed integer world. The UI never
//! implements placement rules. It asks the authority to try the same ordered
//! commands with disposable state, including already queued commands.
use super::{
    FixedCommand, FixedSimulation, State, Window2dSession, WorldController, WorldInputConfig,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuilderConfig {
    pub tools: Vec<BuilderTool>,
    pub remove_command: String,
    #[serde(default)]
    pub production: Option<ProductionConfig>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionConfig {
    pub cargo_rect: [u32; 4],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuilderTool {
    pub command: String,
    pub label: String,
    pub rect: [u32; 4],
}

#[derive(Clone, Debug, Serialize)]
pub struct BuilderCard {
    pub label: String,
    pub rect: [u32; 4],
    pub size: i32,
    pub funds: i32,
    pub alloy: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    pub cell: [i32; 2],
    pub anchor: [i32; 2],
    pub size: i32,
    pub reason: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct BuilderHud {
    pub funds: i32,
    pub alloy: i32,
    pub count: i32,
    pub tools: Vec<BuilderCard>,
    pub selected: usize,
    pub hovered: Option<usize>,
    pub reason: Option<i32>,
    pub valid: usize,
    pub total: usize,
    pub atlas: String,
    pub previews: Vec<Candidate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production: Option<ProductionView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProductionNode {
    pub anchor: [i32; 2],
    pub kind: i32,
    pub direction: usize,
    pub entry: usize,
    pub cargo: i32,
    pub blocked: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProductionView {
    pub nodes: Vec<ProductionNode>,
    pub cargo_rect: [u32; 4],
    pub direction: usize,
    pub phase: i32,
    pub mined: i32,
    pub transit: i32,
    pub stored: i32,
    pub capacity: i32,
    pub depot_size: i32,
    pub shipped: i32,
    pub recovered: i32,
    pub paused: bool,
}

impl ProductionView {
    fn read(state: &State, paused: bool, spec: &ProductionConfig) -> Result<Self, String> {
        let get = |key: &str| state.get(key).copied().unwrap_or(0);
        let required = |key: &str, max: i32| {
            state
                .get(key)
                .copied()
                .filter(|n| (0..=max).contains(n))
                .ok_or_else(|| format!("invalid production field {key}"))
        };
        let mut nodes = Vec::new();
        for i in 0..required("count", 65536)? {
            let key = required(&format!("site/{i}"), 65535)?;
            let kind = required(&format!("kind/{key}"), 3)?;
            let dir = |field: &str| get(&format!("{field}/{key}")).rem_euclid(4) as usize;
            if kind == 0 {
                return Err(format!("production site {i} has no facility"));
            }
            nodes.push(ProductionNode {
                anchor: [key % 256 - 128, key / 256 - 128],
                kind,
                direction: dir("dir"),
                entry: dir("entry"),
                cargo: get(&format!("cargo/{key}")),
                blocked: get(&format!("blocked/{key}")),
            });
        }
        Ok(Self {
            nodes,
            cargo_rect: spec.cargo_rect,
            paused,
            direction: required("direction", 3)? as usize,
            phase: required("phase", 11)?,
            mined: required("mined", i32::MAX)?,
            transit: required("transit", i32::MAX)?,
            stored: required("stored", i32::MAX)?,
            capacity: required("capacity", i32::MAX)?,
            depot_size: required("depot_size", i32::MAX)?.max(1),
            shipped: required("shipped", i32::MAX)?,
            recovered: required("recovered", i32::MAX)?,
        })
    }
}

pub(super) struct Builder {
    pub cards: Vec<BuilderCard>,
    pub selected: usize,
    pub hovered: Option<usize>,
    pub hover_cell: Option<[i32; 2]>,
    pub outside: bool,
    pub last: Option<i32>,
}

impl Builder {
    pub(super) fn new(
        spec: &BuilderConfig,
        config: &WorldInputConfig,
        actions: &[String],
        initial: &State,
    ) -> Result<Self, String> {
        let value = |name: &str| {
            initial
                .get(name)
                .copied()
                .filter(|n| *n >= 0)
                .ok_or_else(|| format!("builder requires a nonnegative initial {name}"))
        };
        for key in ["funds", "alloy", "count", "result"] {
            value(key)?;
        }
        let [l, t, r, b] = config.bounds;
        if config.display.is_none()
            || spec.tools.len() != 3
            || !actions.contains(&spec.remove_command)
        {
            return Err(
                "builder needs a display, three tools and a declared remove command".into(),
            );
        }
        let mut actions_seen = BTreeSet::from([&spec.remove_command]);
        let mut cards = vec![];
        for (i, tool) in spec.tools.iter().enumerate() {
            let id = i + 1;
            let size = value(&format!("size/{id}"))?;
            if !(1..=(r - l).min(b - t)).contains(&size)
                || !actions.contains(&tool.command)
                || !actions_seen.insert(&tool.command)
                || tool.label.trim().is_empty()
                || tool.label.contains(['[', ']', '\n', '\r'])
                || (i == 0 && (config.command != tool.command || config.footprint != [size; 2]))
            {
                return Err(format!("invalid builder tool {id}"));
            }
            cards.push(BuilderCard {
                label: tool.label.clone(),
                rect: tool.rect,
                size,
                funds: value(&format!("cost/{id}"))?,
                alloy: value(&format!("alloy_cost/{id}"))?,
            });
        }
        if let Some(prod) = &spec.production {
            if value("depot_size")? == 0 {
                return Err("production requires a positive depot_size".into());
            }
            ProductionView::read(initial, false, prod)?;
            if !["turn", "ship"]
                .iter()
                .all(|k| actions.iter().any(|s| s == k))
                || cards[1].size != 1
                || cards[0].size != 2
                || cards[2].size != 2
            {
                return Err(
                    "production needs turn and ship commands and drill, belt, depot tools".into(),
                );
            }
        }
        Ok(Self {
            cards,
            selected: 0,
            hovered: None,
            hover_cell: None,
            outside: false,
            last: None,
        })
    }
}

impl WorldController {
    pub(super) fn select_tool(&mut self, index: usize) {
        if !self
            .builder
            .as_ref()
            .is_some_and(|b| index <= b.cards.len())
        {
            return;
        }
        let hover = self.builder.as_ref().unwrap().hover_cell;
        self.cancel(false);
        let b = self.builder.as_mut().unwrap();
        b.hover_cell = hover;
        b.selected = index;
        b.last = None;
        let spec = self.config.builder.as_ref().unwrap();
        if let Some(tool) = spec.tools.get(index) {
            self.config.command = tool.command.clone();
            self.config.footprint = [b.cards[index].size; 2];
        } else {
            self.config.command = spec.remove_command.clone();
            self.config.footprint = [1, 1];
        }
    }

    pub(super) fn reset_tools(&mut self) {
        self.cancel(true);
        self.select_tool(0);
    }
}

impl FixedSimulation {
    // Evaluate the front of the queue in dispatch order. Never drain it or
    // derive it from the recording (ordinary play may disable recording).
    fn projected_state(&mut self) -> Result<State, String> {
        let mut state = self.state.clone();
        let tick = self
            .schedule
            .clock
            .tick()
            .checked_add(1)
            .ok_or("world tick overflow")?;
        if let Some(q) = self.schedule.pending.get(&tick) {
            for entry in q.iter() {
                self.vm.invoke(
                    &self.command_hook,
                    &entry.payload.hook_context(),
                    &mut state,
                )?;
            }
        }
        Ok(state)
    }

    fn candidates(&mut self, preview: bool) -> Result<Vec<Candidate>, String> {
        let world = self.world.as_ref().unwrap();
        let b = world.builder.as_ref().unwrap();
        let mut anchors = world.preview().to_vec();
        if preview && anchors.is_empty() {
            anchors.extend(b.hover_cell);
        }
        if anchors.is_empty() {
            return Ok(vec![]);
        }
        let remove = b.selected == b.cards.len();
        let action = world.config.command.clone();
        let size = world.config.footprint[0];
        let mut state = self.projected_state()?;
        let world = self.world.as_ref().unwrap();
        let b = world.builder.as_ref().unwrap();
        let prefix = &world.config.display.as_ref().unwrap().owner_prefix;
        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        for cell in anchors {
            let code = (cell[1] + 128) * 256 + cell[0] + 128;
            let mut item = Candidate {
                cell,
                anchor: cell,
                size,
                reason: 0,
            };
            if remove {
                // Read ownership before any speculative removal. A stroke through
                // four occupied cells must remove the facility just once.
                if let Some(token) = state
                    .get(&format!("{prefix}{code}"))
                    .copied()
                    .filter(|t| (1..=65536).contains(t))
                {
                    if !seen.insert(token) {
                        continue;
                    }
                    let key = token - 1;
                    item.anchor = [key % 256 - 128, key / 256 - 128];
                    if let Some(card) = state
                        .get(&format!("kind/{key}"))
                        .and_then(|k| usize::try_from(*k).ok())
                        .and_then(|n| n.checked_sub(1))
                        .and_then(|n| b.cards.get(n))
                    {
                        item.size = card.size;
                    }
                }
            }
            items.push(item);
        }
        // Release only needs canonical targets. The next tick executes the actions.
        if !preview {
            return Ok(items);
        }
        for (i, item) in items.iter_mut().enumerate() {
            let cmd = self.stroke_command(&action, i, item.cell)?;
            self.vm
                .invoke(&self.command_hook, &cmd.hook_context(), &mut state)?;
            item.reason = state.get("result").copied().unwrap_or(1);
        }
        Ok(items)
    }

    pub(super) fn removal_cells(&mut self) -> Result<Vec<[i32; 2]>, String> {
        Ok(self
            .candidates(false)?
            .into_iter()
            .map(|p| p.cell)
            .collect())
    }
}

impl Window2dSession {
    pub fn builder_view(&mut self) -> Result<Option<BuilderHud>, String> {
        let Some(f) = &mut self.fixed else {
            return Ok(None);
        };
        if f.world.as_ref().and_then(|w| w.builder.as_ref()).is_none() {
            return Ok(None);
        }
        let previews = f.candidates(true)?;
        let production = if let Some(spec) = f
            .cfg
            .world_input
            .as_ref()
            .and_then(|w| w.builder.as_ref())
            .and_then(|b| b.production.as_ref())
        {
            let mut view = ProductionView::read(&f.state, f.schedule.paused, spec)?;
            // Match the next placement even if a turn was just queued while paused.
            if let Some(q) = f
                .schedule
                .pending
                .get(&f.schedule.clock.tick().saturating_add(1))
            {
                let turns = q.iter().filter(|e| e.payload.action == "turn").count();
                view.direction = (view.direction + turns) % 4;
            }
            Some(view)
        } else {
            None
        };
        let world = f.world.as_ref().unwrap();
        let b = world.builder.as_ref().unwrap();
        let valid = previews.iter().filter(|item| item.reason == 0).count();
        let reason = if b.outside {
            Some(2)
        } else if previews.is_empty() {
            b.last
        } else {
            Some(
                previews
                    .iter()
                    .find(|p| p.reason != 0)
                    .map_or(0, |p| p.reason),
            )
        };
        let amount = |k: &str| f.state.get(k).copied().unwrap_or(0);
        Ok(Some(BuilderHud {
            funds: amount("funds"),
            alloy: amount("alloy"),
            count: amount("count"),
            tools: b.cards.clone(),
            selected: b.selected,
            hovered: b.hovered,
            reason,
            valid,
            total: previews.len(),
            atlas: world.config.display.as_ref().unwrap().atlas.clone(),
            previews,
            production,
        }))
    }
}
