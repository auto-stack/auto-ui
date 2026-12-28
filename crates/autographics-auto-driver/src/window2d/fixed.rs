//! Opt-in, integer-only Auto simulation. Wall time is never a replay input.
use super::{script_vm::FixedVm, AssetSource, Game2dAction, Game2dProjectDoc, Window2dSession};
use agp::core::{ActionQueue, SessionId, TickClock};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

#[path = "builder.rs"]
mod builder;
pub use builder::{BuilderConfig, BuilderHud, BuilderTool};

#[path = "world_input.rs"]
mod world_input;
pub use world_input::{WorldInputConfig, WorldPointer};
use world_input::WorldController;

const STEP: Duration = Duration::from_nanos(16_666_667);
const CAP: u32 = 4;
const MODE: &str = "fixed_v1";
type State = BTreeMap<String, i32>;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Simulation2dConfig {
    pub mode: String,
    pub commands: Vec<String>,
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
    #[serde(default)]
    pub initial: State,
    #[serde(default)]
    pub world_input: Option<WorldInputConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FixedCommand {
    pub session: u64,
    pub target_tick: u64,
    pub seq: u64,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arg: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    QueueCommand(FixedCommand),
    Pause,
    Resume,
    SingleStep,
    ResetSession,
    /// Retry the attempted step even though stop_tick is the last committed tick.
    FailedTick {
        paused: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Submission {
    at: u64,
    #[serde(flatten)]
    input: Input,
}

/// Preserve order at the point of submission, including paused boundaries.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FixedRecording {
    version: u32,
    mode: String,
    project: String,
    content: String,
    initial: State,
    events: Vec<Submission>,
    stop_tick: u64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct FixedStep {
    pub session: u64,
    pub tick: u64,
    pub commands: Vec<FixedCommand>,
    pub command_calls: usize,
    pub tick_calls: u32,
    pub state: State,
}

#[derive(Clone, Debug, Serialize)]
pub struct FixedError {
    pub message: String,
    pub tick: u64,
    pub node: String,
    pub hook: String,
    pub staged: State,
    pub commands: Vec<FixedCommand>,
    pub command_calls: usize,
    pub tick_calls: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct FixedReport {
    pub session: u64,
    pub tick: u64,
    pub paused: bool,
    pub state: State,
    pub trace: Vec<FixedStep>,
    pub error: Option<FixedError>,
    pub recording: FixedRecording,
    pub dropped_ns: u128,
    pub remainder_ns: u128,
}

struct Schedule {
    clock: TickClock,
    remainder_ns: u128,
    dropped_ns: u128,
    paused: bool,
    session: u64,
    runtime: SessionId,
    last_seq: u64,
    pending: BTreeMap<u64, ActionQueue<FixedCommand>>,
}

impl Schedule {
    fn new(session: u64) -> Self {
        Self {
            clock: TickClock::new(STEP),
            remainder_ns: 0,
            dropped_ns: 0,
            paused: false,
            session,
            runtime: SessionId::new(),
            last_seq: 0,
            pending: BTreeMap::new(),
        }
    }
    fn feed(&mut self, elapsed: Duration) -> u64 {
        if self.paused {
            return 0;
        }
        let total = self.remainder_ns + elapsed.as_nanos();
        let count = self.clock.feed_capped(elapsed, CAP);
        let rest = total - u128::from(count) * STEP.as_nanos();
        // feed_capped drops *all* debt only when a fifth whole tick is due.
        if rest >= STEP.as_nanos() {
            self.remainder_ns = 0;
            self.dropped_ns += rest;
        } else {
            self.remainder_ns = rest;
        }
        count
    }
    fn enqueue(&mut self, cmd: &FixedCommand, cfg: &Simulation2dConfig) -> Result<(), String> {
        let reject = |why: &str| {
            format!(
                "fixed_v1: {why}: session={} seq={} target_tick={} action={}",
                cmd.session, cmd.seq, cmd.target_tick, cmd.action
            )
        };
        if cmd.session != self.session {
            return Err(reject("stale session"));
        }
        if cmd.target_tick <= self.clock.tick() {
            return Err(reject("closed target_tick"));
        }
        if cmd.seq <= self.last_seq {
            return Err(reject("seq must increase"));
        }
        if !cfg.commands.contains(&cmd.action) {
            return Err(reject("unknown action"));
        }
        self.pending
            .entry(cmd.target_tick)
            .or_insert_with(|| ActionQueue::new(self.runtime))
            .push_external(self.runtime, cmd.clone())
            .map_err(|_| reject("stale session"))?;
        self.last_seq = cmd.seq;
        Ok(())
    }
}

pub(super) struct FixedSimulation {
    cfg: Simulation2dConfig,
    world: Option<WorldController>,
    vm: FixedVm,
    command_hook: String,
    tick_hook: String,
    schedule: Schedule,
    state: State,
    error: Option<FixedError>,
    trace: Vec<FixedStep>,
    recording: FixedRecording,
    record_inputs: bool,
    trace_steps: bool,
}

fn control(action: &str) -> Option<Input> {
    Some(match action {
        "pause" => Input::Pause,
        "resume" => Input::Resume,
        "single_step" => Input::SingleStep,
        "reset_session" => Input::ResetSession,
        _ => return None,
    })
}

impl FixedCommand {
    fn hook_context(&self) -> String {
        let mut ctx = format!("event=fixed_command:{};fixed_tick={};session={};seq={};",
            self.action, self.target_tick, self.session, self.seq);
        if let Some(arg) = self.arg {
            ctx.push_str(&format!("arg={arg};"));
        }
        ctx
    }
}

impl FixedSimulation {
    pub(super) fn load(
        source: &dyn AssetSource,
        doc: &Game2dProjectDoc,
        bytes: &[u8],
    ) -> Result<Option<Self>, String> {
        let Some(cfg) = doc.simulation.as_ref() else {
            if let Some(binding) = doc
                .auto_scripts
                .iter()
                .flat_map(|c| &c.node_scripts)
                .find(|b| b.on_fixed_command.is_some() || b.on_fixed_tick.is_some())
            {
                return Err(format!(
                    "node {}: fixed hooks require simulation.mode = fixed_v1",
                    binding.node_name
                ));
            }
            return Ok(None);
        };
        if doc.schema != super::GAME2D_V2_SCHEMA {
            return Err("simulation requires age.game2d/2".into());
        }
        if cfg.mode != MODE {
            return Err(format!("unsupported simulation.mode: {}", cfg.mode));
        }
        let mut seen = BTreeSet::new();
        for name in &cfg.commands {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
                || control(name).is_some()
                || name == "close_modal"
                || !seen.insert(name)
            {
                return Err(format!(
                    "simulation.commands: invalid or duplicate action {name:?}"
                ));
            }
        }
        for (key, action) in &cfg.keys {
            if key.is_empty() || (!cfg.commands.contains(action) && control(action).is_none()) {
                return Err(format!(
                    "simulation.keys: invalid binding {key:?} -> {action:?}"
                ));
            }
        }
        let scripts = doc
            .auto_scripts
            .as_ref()
            .ok_or("fixed_v1 requires auto_scripts")?;
        let vm = FixedVm::new(source, scripts)?;
        // FixedVm validates the unique authority, both hooks and its script.
        let b = &scripts.node_scripts[0];
        let mut hash = Sha256::new();
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
        hash.update(vm.script_hash);
        let recording = FixedRecording {
            version: 1,
            mode: MODE.into(),
            project: doc.title.clone(),
            content: format!("{:x}", hash.finalize()),
            initial: cfg.initial.clone(),
            events: vec![],
            stop_tick: 0,
        };
        Ok(Some(Self {
            world: cfg.world_input.as_ref()
                .map(|config| WorldController::new(config, &cfg.commands, &cfg.initial))
                .transpose()?,
            cfg: cfg.clone(),
            vm,
            command_hook: b.on_fixed_command.clone().unwrap(),
            tick_hook: b.on_fixed_tick.clone().unwrap(),
            schedule: Schedule::new(1),
            state: cfg.initial.clone(),
            error: None,
            trace: vec![],
            recording,
            record_inputs: true,
            trace_steps: true,
        }))
    }

    fn report(&self) -> FixedReport {
        let s = &self.schedule;
        FixedReport {
            session: s.session,
            tick: s.clock.tick(),
            paused: s.paused,
            state: self.state.clone(),
            trace: self.trace.clone(),
            error: self.error.clone(),
            recording: self.recording.clone(),
            dropped_ns: s.dropped_ns,
            remainder_ns: s.remainder_ns,
        }
    }

    fn check_running(&self) -> Result<(), String> {
        match &self.error {
            Some(e) => Err(e.message.clone()),
            None => Ok(()),
        }
    }

    /// A rejected input does not consume a sequence number. Only a failed VM
    /// step freezes the interactive runtime. Script validation stops at first error.
    fn submit(&mut self, input: Input) -> Result<(), String> {
        let at = self.schedule.clock.tick();
        if input != Input::ResetSession {
            self.check_running()?
        }
        match &input {
            Input::QueueCommand(c) => self.schedule.enqueue(c, &self.cfg)?,
            Input::Pause => self.schedule.paused = true,
            Input::Resume => self.schedule.paused = false,
            Input::SingleStep => {
                if !self.schedule.paused {
                    return Err("single_step requires pause".into());
                }
                self.advance_one_tick()?;
            }
            Input::FailedTick { paused } => {
                if self.schedule.paused != *paused {
                    return Err("replay: wrong pause state at fault".into());
                }
                return self
                    .advance_one_tick()
                    .and_then(|_| Err("replay: expected a failed tick".into()));
            }
            Input::ResetSession => {
                self.schedule = Schedule::new(self.schedule.session + 1);
                if let Some(world) = &mut self.world {
                    world.reset_tools();
                }
                self.state = self.cfg.initial.clone();
                self.error = None;
                self.recording.stop_tick = 0;
            }
        }
        if self.record_inputs {
            self.recording.events.push(Submission { at, input })
        }
        Ok(())
    }

    fn advance(&mut self, steps: u64) -> Result<(), String> {
        self.check_running()?;
        if !self.schedule.paused {
            for _ in 0..steps {
                self.advance_one_tick()?
            }
        }
        Ok(())
    }

    fn advance_one_tick(&mut self) -> Result<(), String> {
        let tick = self.schedule.clock.tick() + 1;
        let session = self.schedule.session;
        let commands: Vec<_> = self
            .schedule
            .pending
            .remove(&tick)
            .map(|mut q| q.drain().map(|entry| entry.payload).collect())
            .unwrap_or_default();
        let mut staged = self.state.clone();
        let mut command_calls = 0;
        let mut tick_calls = 0;
        let mut invoke = |hook: &str, ctx: &str| {
            self.vm
                .invoke(hook, ctx, &mut staged)
                .map_err(|e| (hook.to_string(), e))
        };
        let result = commands
            .iter()
            .try_for_each(|c| {
                command_calls += 1;
                invoke(&self.command_hook, &c.hook_context())
            })
            .and_then(|()| {
                tick_calls += 1;
                invoke(&self.tick_hook, &format!("event=fixed_tick;fixed_tick={tick};session={session};"))
            });
        if let Err((hook, e)) = result {
            let node = self.vm.node_name().to_owned();
            let message =
                format!("fixed_v1 session={session} tick={tick} node={node} hook={hook}: {e}");
            if self.record_inputs {
                self.recording.events.push(Submission {
                    at: tick - 1,
                    input: Input::FailedTick {
                        paused: self.schedule.paused,
                    },
                });
            }
            self.error = Some(FixedError {
                message: message.clone(),
                tick,
                node,
                hook,
                staged,
                commands,
                command_calls,
                tick_calls,
            });
            return Err(message);
        }
        if !commands.is_empty() {
            if let Some(builder) = self.world.as_mut().and_then(|w| w.builder.as_mut()) {
                builder.last = staged.get("result").copied();
            }
        }
        self.state = staged;
        self.schedule.clock.advance();
        self.recording.stop_tick = tick;
        if self.trace_steps {
            self.trace.push(FixedStep {
                session,
                tick,
                commands,
                command_calls,
                tick_calls,
                state: self.state.clone(),
            });
        }
        Ok(())
    }

    fn reach(&mut self, tick: u64) -> Result<(), String> {
        let now = self.schedule.clock.tick();
        if tick < now || (self.schedule.paused && tick != now) {
            return Err(format!("unreachable replay boundary {tick} at tick {now}"));
        }
        self.advance(tick - now)
    }

    fn replay(&mut self, recording: FixedRecording) -> Result<(), String> {
        if self.schedule.session != 1
            || self.schedule.clock.tick() != 0
            || !self.schedule.pending.is_empty()
            || !self.recording.events.is_empty()
        {
            return Err("replay requires a fresh fixed_v1 session".into());
        }
        if recording.mode != MODE || recording.version != 1 {
            return Err("unsupported replay mode/version".into());
        }
        if recording.project != self.recording.project
            || recording.content != self.recording.content
            || recording.initial != self.recording.initial
        {
            return Err("replay project/content/initial mismatch".into());
        }
        let mut events = recording.events.into_iter().peekable();
        while let Some(event) = events.next() {
            if self.error.is_some()
                && event.at == self.schedule.clock.tick()
                && event.input == Input::ResetSession
            {
                self.submit(event.input)?;
                continue;
            }
            self.reach(event.at)?;
            if let Err(e) = self.submit(event.input) {
                // A desktop user can explicitly recover from a fault with reset.
                if self.error.is_none()
                    || !events.peek().is_some_and(|next| {
                        next.at == event.at && next.input == Input::ResetSession
                    })
                {
                    return Err(e);
                }
            }
        }
        self.reach(recording.stop_tick)
    }

    fn record_rejection(&mut self, message: String) {
        if self.error.is_none() {
            self.error = Some(FixedError {
                message,
                tick: self.schedule.clock.tick(),
                node: self.vm.node_name().into(),
                hook: "input".into(),
                staged: self.state.clone(),
                commands: vec![],
                command_calls: 0,
                tick_calls: 0,
            })
        }
    }

    fn action(&mut self, action: &Game2dAction) -> Result<(), String> {
        use Game2dAction as A;
        match action {
            A::AdvanceTicks { steps } => self.advance(*steps),
            A::QueueCommand(cmd) => self.submit(Input::QueueCommand(cmd.clone())),
            A::Pause => self.submit(Input::Pause),
            A::Resume => self.submit(Input::Resume),
            A::SingleStep => self.submit(Input::SingleStep),
            A::ResetSession => self.submit(Input::ResetSession),
            _ => Err(
                "fixed_v1 rejects legacy world actions; use queue_command or advance_ticks".into(),
            ),
        }
    }

    fn local(&mut self, action: &str) -> Result<(), String> {
        let input = control(action).unwrap_or_else(|| {
            Input::QueueCommand(FixedCommand {
                session: self.schedule.session,
                target_tick: self.schedule.clock.tick() + 1,
                seq: self.schedule.last_seq.saturating_add(1),
                action: action.into(),
                arg: None,
            })
        });
        self.submit(input)
    }
}

impl Window2dSession {
    /// Read only the latest successful tick (or the initial state). Rendering
    /// must not depend on recording, the error's staged data or a world view.
    pub(super) fn expand_fixed_labels(&self, text: &mut String) {
        const PREFIX: &str = "{fixed.";
        let Some(fixed) = &self.fixed else { return };
        let mut cursor = 0;
        while let Some(offset) = text[cursor..].find(PREFIX) {
            let start = cursor + offset;
            let key_start = start + PREFIX.len();
            let Some(len) = text[key_start..].find(['{', '}']) else {
                break;
            };
            let end = key_start + len;
            // Leave malformed tokens literal and resume at the next token.
            if len == 0 || text.as_bytes()[end] == b'{' {
                cursor = end;
                continue;
            }
            let key = &text[key_start..end];
            let value = fixed.state.get(key).map(i32::to_string).unwrap_or_default();
            text.replace_range(start..=end, &value);
            cursor = start + value.len();
        }
    }

    pub(super) fn world_visuals(&self) -> Option<(
        &super::WorldDisplayConfig,
        [i32; 2],
        &State,
        &[[i32; 2]],
    )> {
        let fixed = self.fixed.as_ref()?;
        let world = fixed.world.as_ref()?;
        Some((world.config.display.as_ref()?, world.config.footprint, &fixed.state, world.preview()))
    }

    pub fn is_fixed(&self) -> bool {
        self.fixed.is_some()
    }
    pub fn fixed_report(&self) -> Option<FixedReport> {
        self.fixed.as_ref().map(FixedSimulation::report)
    }
    /// Window input may resume or reset while no redraws are delivered.
    pub fn fixed_clock_state(&self) -> Option<(u64, bool)> {
        self.fixed
            .as_ref()
            .map(|f| (f.schedule.session, f.schedule.paused))
    }

    pub fn fixed_error(&self) -> Option<&str> {
        self.fixed
            .as_ref()?
            .error
            .as_ref()
            .map(|e| e.message.as_str())
    }
    /// The desktop player need not keep an unbounded trace in ordinary play.
    pub fn set_fixed_diagnostics(&mut self, record: bool, trace: bool) {
        if let Some(f) = &mut self.fixed {
            f.record_inputs = record || trace;
            f.trace_steps = trace;
        }
    }
    pub fn feed_fixed(&mut self, elapsed: Duration) -> Result<(), String> {
        let f = self
            .fixed
            .as_mut()
            .ok_or("requires simulation.mode = fixed_v1")?;
        f.check_running()?;
        let steps = f.schedule.feed(elapsed);
        let result = f.advance(steps);
        self.fixed_ticks = f.schedule.clock.tick();
        result
    }
    pub fn replay_fixed(&mut self, recording: FixedRecording) -> Result<(), String> {
        let f = self
            .fixed
            .as_mut()
            .ok_or("replay requires simulation.mode = fixed_v1")?;
        let result = f.replay(recording);
        if let Err(e) = &result {
            f.record_rejection(e.clone());
        }
        self.fixed_ticks = f.schedule.clock.tick();
        result
    }

    pub(super) fn run_fixed_action(&mut self, action: &Game2dAction) -> Result<(), String> {
        let f = self
            .fixed
            .as_mut()
            .ok_or("action requires simulation.mode = fixed_v1")?;
        let result = if let Game2dAction::WorldPointer { event } = action {
            self.world_pointer(*event)
        } else {
            f.action(action)
        };
        let f = self.fixed.as_mut().unwrap();
        if let Err(e) = &result {
            f.record_rejection(e.clone());
        }
        self.fixed_ticks = f.schedule.clock.tick();
        result
    }

    pub fn fixed_key(&mut self, key: &str) -> Result<(), String> {
        if self
            .ui_tree
            .as_ref()
            .is_some_and(|t| t.active_modal().is_some())
            || self.has_focused_line_edit()
        {
            return Ok(());
        }
        let f = self.fixed.as_mut().ok_or("fixed key requires fixed_v1")?;
        let Some(action) = f.cfg.keys.get(key).cloned() else {
            if let Some(index) = ["key_1", "key_2", "key_3", "key_4"]
                .iter().position(|k| *k == key)
            {
                if let Some(world) = &mut f.world {
                    world.select_tool(index);
                }
            }
            return Ok(());
        };
        let result = f.local(&action);
        self.fixed_ticks = f.schedule.clock.tick();
        result
    }

    pub(super) fn fixed_ui_action(&mut self, action: &str) -> Result<(), String> {
        if action.is_empty() && self.has_world_input() {
            // Focus-only widgets have no simulation command.
            return Ok(());
        }
        if action == "close_modal" {
            if let Some(tree) = &mut self.ui_tree {
                if let Some(id) = tree.active_modal().map(|m| m.id.clone()) {
                    tree.set_visible(&id, false);
                }
            }
        } else {
            let f = self
                .fixed
                .as_mut()
                .ok_or("fixed action requires fixed_v1")?;
            f.local(action)?;
            self.fixed_ticks = f.schedule.clock.tick();
        }
        self.ui_actions_triggered.push(action.to_string());
        Ok(())
    }
}
