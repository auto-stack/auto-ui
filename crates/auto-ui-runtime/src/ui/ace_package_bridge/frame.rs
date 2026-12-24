use std::collections::{BTreeMap, BTreeSet};

use ace_av::age_component::ComponentFieldValue;
use ace_av::age_package::{WidgetElement, WidgetEvent, WidgetViewItem};
use ace_av::age_package::live_session::{WidgetFocusRequest, WidgetNavigationRequest};
use ace_core::source::age_package::{
    AgePackageCompilation, AgePackageDescription, AgeWidgetProperty, AgeWidgetRef, AgeWidgetRefs,
    ForwardLiteral,
};

use crate::ui::ace_vue_script::channel_pascal;

use super::{AceStateValue, PackageEventInput};

/// PLAN-1135: one mounted child that waits for its visible item range.
/// `position` is the child instance's path in the composed frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageViewport {
    pub position: Vec<usize>,
    pub node: usize,
    pub handler: String,
}

/// A rendered package and the events offered by that exact revision.
#[derive(Debug)]
pub struct PackageFrame {
    #[cfg(all(windows, feature = "doc-surface"))]
    pub(crate) document_backend: std::sync::Weak<crate::native_proxy::FileBackendSession>,
    pub revision: u64,
    /// The fingerprint of the frame's events (see [`PackageFrame::structure`]).
    pub(super) structure: u64,
    pub view: Vec<WidgetViewItem>,
    /// PLAN-1135: mounted children of this frame that bind "widget:viewport".
    pub viewports: Vec<PackageViewport>,
    pub(super) states: Vec<(String, AceStateValue)>,
    pub(super) mounted: BTreeSet<usize>,
    pub(super) timer_enabled: Vec<bool>,
    pub(super) focus_requests: Vec<WidgetFocusRequest>,
    pub(in crate::ui) navigation_requests: Vec<WidgetNavigationRequest>,
    pub(super) actions: Vec<PackageAction>,
    pub(super) child_timers: Vec<ChildTimer>,
    pointers: BTreeMap<Vec<usize>, PointerEvents>,
    image_surfaces: BTreeMap<Vec<usize>, ImageSurfaceEvents>,
    clicks: BTreeMap<Vec<usize>, usize>,
    /// PLAN-118：canvas onhit 目标（tap 命中 id 经文本事件通道回程序）。
    hits: BTreeMap<Vec<usize>, usize>,
    /// PLAN-118：canvas 笔事件目标（onpenstart/onpenmove/onpenend）。
    pens: BTreeMap<Vec<usize>, (Option<usize>, Option<usize>, Option<usize>)>,
    /// PLAN-118：canvas 场景数据（五平行列表解析后的画布内容，按元素路径）。
    scenes: BTreeMap<Vec<usize>, crate::ui::view::CanvasScene>,
    links: BTreeMap<Vec<usize>, usize>,
    destinations: Vec<String>,
    widgets: BTreeSet<Vec<usize>>,
    controls: BTreeMap<Vec<usize>, PackageControl>,
    focus_targets: BTreeMap<(Vec<usize>, String), Option<String>>,
    focus_actions: BTreeMap<String, [Option<usize>; 2]>,
    queued_actions: BTreeMap<String, Option<usize>>,
    media: BTreeMap<Vec<usize>, MediaBindings>,
}

#[derive(Debug)]
struct MediaBindings {
    source: Option<(String, Option<String>)>,
    targets: BTreeMap<MediaKey, usize>,
    generation: u64,
}

/// One uplink of a controlled media element or of a seek bar, by the key the
/// author bound. The payload is produced by the host when the report arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MediaKey {
    TimeUpdate,
    LoadedMetadata,
    PlayState,
    Ended,
    MediaError,
    Seek,
}

impl MediaKey {
    /// The key an author bound, when it is a media uplink.
    pub(crate) fn from_binding(key: &str) -> Option<Self> {
        match key.to_ascii_lowercase().as_str() {
            "ontimeupdate" => Some(Self::TimeUpdate),
            "onloadedmetadata" => Some(Self::LoadedMetadata),
            "onplaystatechange" => Some(Self::PlayState),
            "onended" => Some(Self::Ended),
            "onmediaerror" => Some(Self::MediaError),
            "onseek" => Some(Self::Seek),
            _ => None,
        }
    }

    /// The types a handler of this uplink takes.
    fn payload(self) -> &'static [&'static str] {
        match self {
            Self::TimeUpdate | Self::LoadedMetadata | Self::Seek => &["float"],
            Self::PlayState => &["bool"],
            Self::Ended => &[],
            Self::MediaError => &["str"],
        }
    }
}

/// Whether a handler declares the payload a media report supplies (`float` is
/// also declared as `f32`).
fn takes_payload(declared: &[String], supplied: &[&str]) -> bool {
    declared.len() == supplied.len()
        && declared.iter().zip(supplied).all(|(declared, supplied)| {
            declared == supplied || (*supplied == "float" && declared == "f32")
        })
}

/// The fingerprint of a frame's events: key, message, owner, instance and
/// enabled state in walk order, then the number of navigation links.
fn structure_of(actions: &[PackageAction], destinations: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for action in actions {
        (
            action.source.key.as_str(),
            action.message.as_str(),
            action.node,
            action.instance.as_slice(),
            action.disabled,
        )
            .hash(&mut hasher);
    }
    destinations.hash(&mut hasher);
    hasher.finish()
}

#[derive(Debug, Default)]
pub(crate) struct PackageControl {
    pub focus: Option<String>,
    pub keys: Vec<(String, usize)>,
    pub context_menu: Option<usize>,
    pub double_click: Option<usize>,
    pub input: Option<usize>,
    pub terminal_menu: Option<usize>,
    /// PLAN-120（T-15）：`oncursor` 的受检事件目标（编辑器光标/选区变化）。
    pub cursor: Option<usize>,
    /// PLAN-120：这个 `oninput` 属于受检编辑器（内容变化），不是文本控件的
    /// 键入——只有它接受 `EditorChange`。
    pub editor_change: bool,
    /// PLAN-041: `on "open-wiki-link"` event target for `autodown_editor`.
    pub link: Option<usize>,
    editor_focus: Option<String>,
    pub submit: Option<usize>,
    pub on_focus: bool,
    pub on_blur: bool,
}

#[derive(Debug)]
pub(crate) struct PackageFocusNotice {
    target: String,
    gained: bool,
    source: WidgetEvent,
    node: usize,
    message: String,
}

#[derive(Clone, Debug)]
pub struct PackageQueuedAction {
    control: String,
    node: usize,
    instance: Vec<usize>,
    message: String,
    source: WidgetEvent,
}

#[derive(Debug)]
pub struct PackageAction {
    pub source: WidgetEvent,
    pub(super) node: usize,
    pub(super) instance: Vec<usize>,
    pub(super) message: String,
    pub(super) anchor: ace_core::atom_text::Span,
    pub(super) input_value: Option<usize>,
    /// PLAN-120：`oninput` 属于受检编辑器（接受 `EditorChange`）而非文本控件。
    pub(super) editor_change: bool,
    /// PLAN-110：`input (value: .field)` 绑定的模型字段；键入全文先写回它。
    pub(super) value_field: Option<String>,
    disabled: bool,
    queued_control: Option<String>,
}

/// One checked event offered by a package frame revision. `target` is the index a
/// pointer or a script uses; `node` is the owning component and `instance` its
/// child-instance path (empty for the root).
#[derive(Debug, PartialEq, Eq)]
pub struct PackageActionRow<'a> {
    pub target: usize,
    pub key: &'a str,
    pub message: &'a str,
    pub node: usize,
    pub instance: &'a [usize],
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ChildTimerOwner {
    Scenario { path: Vec<usize>, node: usize, instance: Vec<usize> },
    Live(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ChildTimerKey {
    pub owner: ChildTimerOwner,
    pub message: String,
    pub every_ms: u32,
}

#[derive(Debug, Clone)]
pub(super) struct ChildTimer {
    pub key: ChildTimerKey,
    pub node: usize,
    pub instance: Vec<usize>,
    pub anchor: usize,
}

#[derive(Debug, Default)]
pub(crate) struct PointerEvents {
    pub(crate) enter: Option<usize>,
    pub(crate) leave: Option<usize>,
    pub(crate) motion: Option<usize>,
    pub(crate) press: Option<usize>,
    pub(crate) release: Option<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct ImageSurfaceEvents {
    pub(crate) loaded: Option<usize>,
    pub(crate) error: Option<usize>,
    pub(crate) wheel: Option<usize>,
    pub(crate) pan: Option<usize>,
    pub(crate) double_click: Option<usize>,
}

impl PackageAction {
    /// PLAN-118：证据面读回动作消息与事件键。
    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn key(&self) -> &str {
        &self.source.key
    }

    pub(crate) fn args_empty_for_ctx(&self) -> bool {
        self.source.args.is_empty()
    }
}

impl PackageFrame {
    /// PLAN-118：渲染出的视图项（证据面读回文本叶/元素树）。
    pub fn view(&self) -> &[WidgetViewItem] {
        &self.view
    }

    /// PLAN-118：帧携带的标量状态（事件证据/状态读回）。
    pub fn states(&self) -> &[(String, AceStateValue)] {
        &self.states
    }

    pub fn focus_requests(&self) -> &[WidgetFocusRequest] {
        &self.focus_requests
    }

    pub fn actions(&self) -> &[PackageAction] {
        &self.actions
    }

    /// PLAN-118：canvas onhit 事件目标（渲染层 tap 命中后按此派发）。
    pub(crate) fn hit(&self, path: &[usize]) -> Option<usize> {
        self.hits.get(path).copied()
    }

    /// PLAN-118：脚本 tap 的场景命中——与渲染层同一条 `canvas_hit_test`。
    pub(crate) fn hit_id_at(&self, target: usize, x: f32, y: f32) -> Option<String> {
        for (path, t) in &self.hits {
            if *t != target {
                continue;
            }
            let scene = self.scenes.get(path)?;
            if let Some(id) = crate::ui::view::canvas_hit_test(&scene.nodes, x, y) {
                return Some(id);
            }
        }
        None
    }

    /// PLAN-118：canvas 场景数据读回（五平行列表解析结果）。
    pub fn scene(&self, path: &[usize]) -> Option<&crate::ui::view::CanvasScene> {
        self.scenes.get(path)
    }

    /// PLAN-118：由 live 会话读回的场景数据回填（按元素路径）。
    pub(super) fn set_scene(&mut self, path: Vec<usize>, scene: crate::ui::view::CanvasScene) {
        self.scenes.insert(path, scene);
    }

    /// PLAN-118：canvas 笔事件目标（start/move/end）。
    pub(crate) fn pen(
        &self,
        path: &[usize],
    ) -> Option<(Option<usize>, Option<usize>, Option<usize>)> {
        self.pens.get(path).copied()
    }

    /// One reachable checked event of this revision, for scripts and evidence.
    pub fn action_rows(&self) -> Vec<PackageActionRow<'_>> {
        self.actions
            .iter()
            .enumerate()
            .map(|(target, action)| PackageActionRow {
                target,
                key: action.source.key.as_str(),
                message: action.message.as_str(),
                node: action.node,
                instance: action.instance.as_slice(),
                disabled: action.disabled,
            })
            .collect()
    }

    pub(crate) fn click(&self, path: &[usize]) -> Option<usize> {
        self.clicks.get(path).copied()
    }

    pub(crate) fn pointer(&self, path: &[usize]) -> Option<&PointerEvents> {
        self.pointers.get(path)
    }

    pub(crate) fn pointer_paths(&self) -> Vec<Vec<usize>> {
        self.pointers.keys().cloned().collect()
    }

    pub(crate) fn image_surface(&self, path: &[usize]) -> Option<&ImageSurfaceEvents> {
        self.image_surfaces.get(path)
    }

    /// The checked event a media element at `path` bound to `key`, if it did.
    pub(crate) fn media(&self, path: &[usize], key: MediaKey) -> Option<(usize, u64)> {
        let binding = self.media.get(path)?;
        let target = *binding.targets.get(&key)?;
        self.enabled_action(target)?;
        Some((target, binding.generation))
    }

    pub(crate) fn media_target(&self, path: &[usize], key: MediaKey, generation: u64) -> Option<usize> {
        let (target, current) = self.media(path, key)?;
        (current == generation).then_some(target)
    }

    /// Retain the callback identity only while the same source and checked
    /// bindings continue across consecutive published frames.
    pub(super) fn inherit_media_generations(&mut self, previous: Option<&Self>) {
        for (path, binding) in &mut self.media {
            binding.generation = self.revision;
            let Some(previous) = previous else { continue };
            let Some(before) = previous.media.get(path) else { continue };
            if binding.source == before.source
                && binding.targets.len() == before.targets.len()
                && binding.targets.iter().all(|(key, target)| {
                    let Some(old_target) = before.targets.get(key) else { return false };
                    let old = &previous.actions[*old_target];
                    let new = &self.actions[*target];
                    old.node == new.node && old.instance == new.instance
                        && old.message == new.message && old.source == new.source
                        && old.disabled == new.disabled
                })
            {
                binding.generation = before.generation;
            }
        }
    }

    /// A fingerprint of the events the frame offers, in walk order: their key,
    /// message, owner, instance and enabled state. Two frames with the same
    /// fingerprint offer the same events at the same targets, whatever their
    /// model values.
    pub(crate) fn structure(&self) -> u64 {
        self.structure
    }

    /// The checked event, element and key of the media binding that carries
    /// `message`, if one does.
    pub(crate) fn media_binding(&self, message: &str) -> Option<(usize, Vec<usize>, MediaKey, u64)> {
        self.media.iter().find_map(|(path, bindings)| {
            bindings.targets.iter().find_map(|(key, target)| {
                let action = self.enabled_action(*target)?;
                (action.message == message).then(|| (*target, path.clone(), *key, bindings.generation))
            })
        })
    }

    pub(crate) fn link(&self, path: &[usize]) -> Option<usize> {
        self.links.get(path).map(|index| self.actions.len() + index)
    }

    pub(crate) fn navigation_target(&self, target: usize) -> Option<&str> {
        let index = target.checked_sub(self.actions.len())?;
        self.destinations.get(index).map(String::as_str)
    }

    pub(crate) fn accepts_target(&self, target: usize, input: &PackageEventInput) -> bool {
        self.enabled_action(target).is_some_and(|action| {
            MediaKey::from_binding(&action.source.key).is_none()
                && !action.source.key.eq_ignore_ascii_case("onfocus")
                && !action.source.key.eq_ignore_ascii_case("onblur")
                && input.matches_surface(action)
                // `input`/`textarea` 的 oninput 只收文本；受检编辑器的 oninput
                // 是内容变化（不带载荷，处理器读注册表）。
                && match input {
                    PackageEventInput::Text(_) => {
                        action.source.key.eq_ignore_ascii_case("oninput")
                            || action.source.key.eq_ignore_ascii_case("onbookselect")
                    }
                    PackageEventInput::EditorChange | PackageEventInput::EditorText(_) => {
                        action.editor_change
                            && action.source.key.eq_ignore_ascii_case("oninput")
                    }
                    _ => !action.source.key.eq_ignore_ascii_case("oninput")
                        && !action.source.key.eq_ignore_ascii_case("onbookselect"),
                }
                && match input {
                    PackageEventInput::Pen { .. } => {
                        action.source.key.to_ascii_lowercase().starts_with("onpen")
                    }
                    PackageEventInput::Hit(_) => {
                        action.source.key.eq_ignore_ascii_case("onhit")
                    }
                    PackageEventInput::ContextMenu { .. } => {
                        action.source.key.eq_ignore_ascii_case("oncontextmenu")
                    }
                    PackageEventInput::EditorLink { .. } => {
                        let key = action.source.key.to_ascii_lowercase();
                        key == "on:open-wiki-link" || key == "onopenwikilink"
                    }
                    PackageEventInput::Activation => {
                        let key = action.source.key.to_ascii_lowercase();
                        !key.starts_with("onpen") && key != "onhit"
                    }
                    _ => true,
                }
        }) || (matches!(input, PackageEventInput::Activation) && self.navigation_target(target).is_some())
    }

    pub(crate) fn enabled_action(&self, target: usize) -> Option<&PackageAction> {
        self.actions.get(target).filter(|action| !action.disabled)
    }

    pub(crate) fn action_message(&self, target: usize) -> Option<&str> {
        self.enabled_action(target).map(|action| action.message.as_str())
    }

    pub(crate) fn model_values(&self) -> &[(String, AceStateValue)] {
        &self.states
    }

    pub(crate) fn is_widget(&self, path: &[usize]) -> bool {
        self.widgets.contains(path)
    }

    pub(crate) fn control(&self, path: &[usize]) -> Option<&PackageControl> {
        self.controls.get(path)
    }

    pub(crate) fn activation_focus(&self, target: usize) -> Option<String> {
        let path = self.clicks.iter().find_map(|(path, &click)| (click == target).then_some(path))?;
        self.route_focus(path)
    }

    pub(crate) fn route_focus(&self, path: &[usize]) -> Option<String> {
        if let Some(focus) = self.control(path).and_then(|control| control.focus.as_ref()) {
            return Some(focus.clone());
        }
        let action = self.enabled_action(*self.clicks.get(path)?)?;
        Some(format!("activation:{}", action.queued_control.as_ref()?))
    }

    pub(crate) fn focus_target(&self) -> Option<&str> {
        self.focus_requests.iter().rev().find_map(|request| {
            let target = focus_target_id(&request.target);
            self.focus_targets.get(&(request.component.clone(), target.to_owned()))?.as_deref()
        })
    }

    pub(crate) fn legacy_input_focus(&self) -> Option<(&[usize], &str)> {
        if !self.states.iter().any(|(name, value)| name == "__focus_input"
            && matches!(value, AceStateValue::Str(flag) if flag == "1"))
        {
            return None;
        }
        self.controls.iter().find_map(|(path, control)| {
            control.editor_focus.as_deref().map(|target| (path.as_slice(), target))
        })
    }

    fn focus_action(&self, target: &str, gained: bool) -> Option<(usize, &PackageAction)> {
        let action = self.focus_actions.get(target)?[usize::from(gained)]?;
        Some((action, self.enabled_action(action)?))
    }

    pub(crate) fn focus_notice(&self, target: String, gained: bool) -> Option<PackageFocusNotice> {
        let (_, action) = self.focus_action(&target, gained)?;
        Some(PackageFocusNotice {
            target,
            gained,
            source: action.source.clone(),
            node: action.node,
            message: action.message.clone(),
        })
    }

    // A click or the other half of a focus transfer can publish first.
    // Continue only if the same control still offers the exact checked event.
    pub(crate) fn focus_notice_target(&self, notice: &PackageFocusNotice) -> Option<usize> {
        let (target, action) = self.focus_action(&notice.target, notice.gained)?;
        (action.node == notice.node && action.message == notice.message && action.source == notice.source)
            .then_some(target)
    }

    /// The authored identity of a checked event that has no queued control
    /// (an editor change, a context menu): enough to find it again in a later
    /// frame that re-indexed its events.
    pub(crate) fn action_identity(&self, target: usize) -> Option<PackageFocusNotice> {
        let action = self.enabled_action(target)?;
        Some(PackageFocusNotice {
            target: String::new(),
            gained: false,
            source: action.source.clone(),
            node: action.node,
            message: action.message.clone(),
        })
    }

    /// The single enabled event with this authored identity in this frame.
    pub(crate) fn identity_target(&self, notice: &PackageFocusNotice) -> Option<usize> {
        let mut found = None;
        for (index, action) in self.actions.iter().enumerate() {
            if action.disabled
                || action.node != notice.node
                || action.message != notice.message
                || action.source != notice.source
            {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some(index);
        }
        found
    }

    pub(crate) fn queued_action(&self, target: usize) -> Option<PackageQueuedAction> {
        let action = self.enabled_action(target)?;
        Some(PackageQueuedAction {
            control: action.queued_control.clone()?,
            node: action.node,
            instance: action.instance.clone(),
            message: action.message.clone(),
            source: action.source.clone(),
        })
    }

    // Edits can share a frame with Enter, and selection with a double-click.
    // Re-resolve only the same authored control and checked action.
    pub(crate) fn queued_action_target(&self, notice: &PackageQueuedAction) -> Option<usize> {
        let target = (*self.queued_actions.get(&notice.control)?)?;
        let action = self.enabled_action(target)?;
        (action.node == notice.node && action.instance == notice.instance
            && action.message == notice.message && action.source == notice.source)
            .then_some(target)
    }
}

impl PackageFocusNotice {
    pub(crate) fn gained(&self) -> bool {
        self.gained
    }
}

fn focus_target_id(target: &str) -> &str {
    target.strip_prefix('#')
        .or_else(|| target.strip_prefix("[id='")?.strip_suffix("']"))
        .or_else(|| target.strip_prefix("[id=\"")?.strip_suffix("\"]"))
        .unwrap_or(target)
}

pub(super) fn render(
    compiled: &AgePackageCompilation,
    root: usize,
    revision: u64,
) -> Result<PackageFrame, String> {
    let limits = super::frame_limits();
    let view = ace_av::age_package::evaluate_package_view(compiled, 0, &limits)?;
    let states = ace_av::age_package::observe_package_scalar_states_with_limits(compiled, root, 0, &limits)?
        .into_iter()
        .map(|(name, value)| (name, AceStateValue::from(&value)))
        .collect();
    let timer_enabled = compiled.description.components[root].members.iter()
        .filter(|row| row.role == "timer")
        .enumerate()
        .map(|(index, row)| match row.value {
            Some(_) => ace_av::age_package::evaluate_package_timer(compiled, root, 0, index, &limits),
            None => Ok(true),
        })
        .collect::<Result<Vec<_>, _>>()?;
    assemble(&compiled.description, &compiled.widget_refs, root, revision, view, states, timer_enabled, false)
}

pub(super) fn assemble(
    description: &AgePackageDescription,
    widget_refs: &AgeWidgetRefs,
    root: usize,
    revision: u64,
    view: Vec<WidgetViewItem>,
    states: Vec<(String, AceStateValue)>,
    timer_enabled: Vec<bool>,
    live_children: bool,
) -> Result<PackageFrame, String> {
    let mut frame = ViewBindings {
        description,
        widget_refs,
        nodes: vec![(root, None, Vec::new())],
        live_children,
        mounted: BTreeSet::from([root]),
        active_widgets: BTreeSet::new(),
        actions: Vec::new(),
        child_timers: Vec::new(),
        pointers: BTreeMap::new(),
        image_surfaces: BTreeMap::new(),
        clicks: BTreeMap::new(),
        hits: BTreeMap::new(),
        pens: BTreeMap::new(),
        scenes: BTreeMap::new(),
        links: BTreeMap::new(),
        destinations: Vec::new(),
        widgets: BTreeSet::new(),
        controls: BTreeMap::new(),
        focus_targets: BTreeMap::new(),
        focus_actions: BTreeMap::new(),
        queued_actions: BTreeMap::new(),
        outline: Vec::new(),
        media: BTreeMap::new(),
    };
    frame.walk(&view, &mut Vec::new())?;
    let structure = structure_of(&frame.actions, frame.destinations.len());
    Ok(PackageFrame {
        #[cfg(all(windows, feature = "doc-surface"))]
        document_backend: Default::default(),
        viewports: Vec::new(),
        revision,
        structure,
        view,
        states,
        timer_enabled,
        focus_requests: Vec::new(),
        navigation_requests: Vec::new(),
        mounted: frame.mounted,
        actions: frame.actions,
        child_timers: frame.child_timers,
        pointers: frame.pointers,
        image_surfaces: frame.image_surfaces,
        clicks: frame.clicks,
        hits: frame.hits,
        pens: frame.pens,
        scenes: frame.scenes,
        links: frame.links,
        destinations: frame.destinations,
        widgets: frame.widgets,
        controls: frame.controls,
        focus_targets: frame.focus_targets,
        focus_actions: frame.focus_actions,
        queued_actions: frame.queued_actions,
        media: frame.media,
    })
}

impl PackageFrame {
    /// 仅供单元测试：按给定的视图树和点击表造一帧，不经编译。
    #[cfg(test)]
    pub(crate) fn for_test(view: Vec<WidgetViewItem>, clicks: Vec<(Vec<usize>, usize)>) -> Self {
        Self {
            #[cfg(all(windows, feature = "doc-surface"))]
            document_backend: Default::default(),
            revision: 1,
            structure: 0,
            view,
            viewports: Vec::new(),
            states: Vec::new(),
            mounted: BTreeSet::new(),
            timer_enabled: Vec::new(),
            focus_requests: Vec::new(),
            navigation_requests: Vec::new(),
            actions: Vec::new(),
            child_timers: Vec::new(),
            pointers: BTreeMap::new(),
            image_surfaces: BTreeMap::new(),
            clicks: clicks.into_iter().collect(),
            hits: BTreeMap::new(),
            pens: BTreeMap::new(),
            scenes: BTreeMap::new(),
            links: BTreeMap::new(),
            destinations: Vec::new(),
            widgets: BTreeSet::new(),
            controls: BTreeMap::new(),
            focus_targets: BTreeMap::new(),
            focus_actions: BTreeMap::new(),
            queued_actions: BTreeMap::new(),
            media: BTreeMap::new(),
        }
    }
}

struct ViewBindings<'a> {
    description: &'a AgePackageDescription,
    widget_refs: &'a AgeWidgetRefs,
    nodes: Vec<(usize, Option<&'a AgeWidgetRef>, Vec<usize>)>,
    live_children: bool,
    mounted: BTreeSet<usize>,
    active_widgets: BTreeSet<usize>,
    actions: Vec<PackageAction>,
    child_timers: Vec<ChildTimer>,
    pointers: BTreeMap<Vec<usize>, PointerEvents>,
    image_surfaces: BTreeMap<Vec<usize>, ImageSurfaceEvents>,
    clicks: BTreeMap<Vec<usize>, usize>,
    /// PLAN-118：canvas onhit 目标（tap 命中 id 经文本事件通道回程序）。
    hits: BTreeMap<Vec<usize>, usize>,
    /// PLAN-118：canvas 笔事件目标（onpenstart/onpenmove/onpenend）。
    pens: BTreeMap<Vec<usize>, (Option<usize>, Option<usize>, Option<usize>)>,
    /// PLAN-118：canvas 场景数据（五平行列表解析后的画布内容，按元素路径）。
    scenes: BTreeMap<Vec<usize>, crate::ui::view::CanvasScene>,
    links: BTreeMap<Vec<usize>, usize>,
    destinations: Vec<String>,
    widgets: BTreeSet<Vec<usize>>,
    controls: BTreeMap<Vec<usize>, PackageControl>,
    focus_targets: BTreeMap<(Vec<usize>, String), Option<String>>,
    focus_actions: BTreeMap<String, [Option<usize>; 2]>,
    queued_actions: BTreeMap<String, Option<usize>>,
    outline: Vec<(usize, Option<String>, usize)>,
    media: BTreeMap<Vec<usize>, MediaBindings>,
}

impl ViewBindings<'_> {
    fn walk(&mut self, items: &[WidgetViewItem], path: &mut Vec<usize>) -> Result<(), String> {
        let mut occurrences = BTreeMap::<usize, usize>::new();
        for (index, item) in items.iter().enumerate() {
            if let WidgetViewItem::Element(element) = item {
                let occurrence = occurrences.entry(element.site).or_default();
                let key = element.identity_key().map(str::to_owned);
                self.outline.push((element.site, key.clone(), if key.is_some() { 0 } else { *occurrence }));
                *occurrence += 1;
                path.push(index);
                self.element(element, path)?;
                path.pop();
                self.outline.pop();
            } else if let WidgetViewItem::Timer(timer) = item {
                if path.is_empty() || self.live_children {
                    continue;
                }
                let (node, message, instance, _) = self.route(&timer.message)?;
                let component = &self.description.components[node];
                if !component.messages.iter().any(|row| row.name == message && row.payload.is_empty()) {
                    return Err(format!("ace.desktop.widget-timer: '{message}' must take no payload"));
                }
                let timer = ChildTimer {
                    key: ChildTimerKey {
                        owner: ChildTimerOwner::Scenario { path: path.clone(), node, instance: instance.clone() },
                        message,
                        every_ms: timer.every_ms,
                    },
                    node,
                    instance,
                    anchor: component.head_span.start,
                };
                if self.child_timers.iter().any(|existing| existing.key == timer.key) {
                    return Err(format!("ace.desktop.widget-timer: duplicate '{}'", timer.key.message));
                }
                self.child_timers.push(timer);
            }
        }
        Ok(())
    }

    fn element(&mut self, element: &WidgetElement, path: &mut Vec<usize>) -> Result<(), String> {
        if element.projected_slot {
            if self.nodes.len() < 2 {
                return Err("ace.desktop.widget-view: projected slot has no parent widget".into());
            }
            let child = self.nodes.pop().expect("projected slot has a child scope");
            let result = self.walk(&element.children, path);
            self.nodes.push(child);
            return result;
        }
        let (owner, _, _) = self.nodes.last().expect("view has an owner");
        if let Some(site) = child_site(self.description, self.widget_refs, *owner, element) {
            let (index, child) = self
                .description
                .components
                .iter()
                .enumerate()
                .find(|(_, child)| child.module == site.module && child.name == site.node)
                .ok_or("widget layout references an unknown component")?;
            let requires_unique_state = !child.handler_msgs.is_empty()
                && (!child.fields.is_empty() || child.handler_msgs.len() != child.handler_forwards.len());
            if requires_unique_state && !self.live_children && !self.active_widgets.insert(index) {
                return Err(format!(
                    "ace.desktop.widget-state-sites: repeated stateful component `{}`",
                    child.name,
                ));
            }
            self.mounted.insert(index);
            self.widgets.insert(path.clone());
            self.nodes.push((index, Some(site), path.clone()));
            self.walk(&element.children, path)?;
            self.nodes.pop();
            return Ok(());
        }
        if matches!(element.tag.as_str(), "link" | "sidebar_menu_button") {
            if let Some((_, to)) = element.properties.iter().rev().find(|(key, _)| key == "to") {
                self.links.insert(path.clone(), self.destinations.len());
                self.destinations.push(to.clone());
            }
        }
        // PLAN-132：带触发器的 dialog（触发器驱动）由宿主记开合，内容随时可点，
        // 子树照常登记；其余浮层在未打开时不登记子树。
        // 与包面的判定同一条：元素自己带 onclose（绑定）时不算触发器驱动。
        let trigger_driven_dialog = element.tag == "dialog"
            && !element.events.iter().any(|event| event.key.eq_ignore_ascii_case("onclose"))
            && element.children.iter().any(|child| {
                matches!(child, WidgetViewItem::Element(child) if child.tag == "dialog-trigger")
            });
        if matches!(element.tag.as_str(), "drawer" | "alert-dialog" | "dialog")
            && property(element, "open") != Some("true")
            && !trigger_driven_dialog
        {
            return Ok(());
        }
        let event_key = if matches!(element.tag.as_str(), "drawer" | "dialog") { "onclose" } else { "onclick" };
        let disabled = property(element, "disabled") == Some("true");
        // A controlled media element or a seek bar reports through the host.
        // Each key it binds is a checked event of the frame, kept by element.
        if matches!(element.tag.as_str(), "video" | "progress") {
            let mut bindings = BTreeMap::new();
            for event in &element.events {
                let Some(key) = MediaKey::from_binding(&event.key) else { continue };
                if bindings.contains_key(&key) {
                    return Err(format!("ace.desktop.media: repeated binding for `{}`", event.key));
                }
                let target = self.action(event, disabled)?;
                let action = &self.actions[target];
                let component = &self.description.components[action.node];
                let typed = component.messages.iter().any(|message| {
                    message.name == action.message && takes_payload(&message.payload, key.payload())
                });
                if !event.args.is_empty() || !typed {
                    return Err(format!(
                        "ace.desktop.media: `{}` on `{}` needs {}",
                        action.message,
                        event.key,
                        match key.payload() {
                            [] => "no payload".to_string(),
                            types => format!("one {} payload", types[0]),
                        }
                    ));
                }
                bindings.insert(key, target);
            }
            if !bindings.is_empty() {
                let source = (element.tag == "video").then(|| (
                    property(element, "src").unwrap_or_default().to_owned(),
                    property(element, "key").filter(|key| !key.is_empty()).map(str::to_owned),
                ));
                self.media.insert(path.clone(), MediaBindings { source, targets: bindings, generation: 0 });
            }
        }
        let is_toggle_tag = matches!(element.tag.as_str(), "checkbox" | "switch" | "radio");
        if let Some(event) = element.events.iter().find(|event| {
            event.key.eq_ignore_ascii_case(event_key)
                || (event_key == "onclick"
                    && is_toggle_tag
                    && (event.key.eq_ignore_ascii_case("onchange")
                        || event.key.eq_ignore_ascii_case("ontoggle")))
        }) {
            let target = self.action(event, disabled)?;
            if !disabled && event_key == "onclick" {
                self.bind_queued_action(target, event_key, None);
            }
            self.clicks.insert(path.clone(), target);
        }
        if matches!(element.tag.as_str(), "image_surface" | "image-surface" | "imagesurface") {
            self.image_surface_bindings(element, path, disabled)?;
        }
        // PLAN-118：canvas onhit —— tap 命中元素 id 经文本事件通道回事件程序
        // （`.PaintHit(id)` 范式；命中判定在渲染层 canvas_hit_test）。
        if element.tag == "canvas" {
            if let Some(event) = element.events.iter().find(|e| e.key.eq_ignore_ascii_case("onhit")) {
                let target = self.action(event, disabled)?;
                self.hits.insert(path.clone(), target);
            }
            let mut pen = (None, None, None);
            for event in &element.events {
                let key = event.key.to_ascii_lowercase();
                let slot = match key.as_str() {
                    "onpenstart" => &mut pen.0,
                    "onpenmove" => &mut pen.1,
                    "onpenend" => &mut pen.2,
                    _ => continue,
                };
                if slot.is_none() {
                    *slot = Some(self.action(event, disabled)?);
                }
            }
            if pen != (None, None, None) {
                self.pens.insert(path.clone(), pen);
            }
        }
        if !disabled {
            self.control(element, path)?;
        }
        if !disabled && element.tag == "mouse-area" {
            let mut pointer = PointerEvents::default();
            for event in &element.events {
                let key = event.key.to_ascii_lowercase();
                let slot = match key.as_str() {
                    "onmouseenter" => &mut pointer.enter,
                    "onmouseleave" => &mut pointer.leave,
                    "onmousemove" => &mut pointer.motion,
                    "onmousedown" => &mut pointer.press,
                    "onmouseup" => &mut pointer.release,
                    _ => continue,
                };
                if slot.is_some() {
                    return Err(format!("ace.desktop.pointer: repeated binding for `{key}`"));
                }
                let target = self.action(event, false)?;
                if key == "onmousemove" {
                    let action = &self.actions[target];
                    let component = &self.description.components[action.node];
                    let typed = component.messages.iter().any(|message| {
                        message.name == action.message && message.payload.len() == 2
                            && message.payload.iter().all(|ty| matches!(ty.as_str(), "float" | "f32"))
                    });
                    if !event.args.is_empty() || !typed {
                        return Err(format!("ace.desktop.pointer: `{}` needs two f32 coordinates", action.message));
                    }
                }
                *slot = Some(target);
            }
            self.pointers.insert(path.clone(), pointer);
        }
        self.walk(&element.children, path)
    }

    fn image_surface_bindings(
        &mut self,
        element: &WidgetElement,
        path: &[usize],
        disabled: bool,
    ) -> Result<(), String> {
        let mut bindings = ImageSurfaceEvents::default();
        let source = property(element, "src").unwrap_or_default();
        let identity = serde_json::to_string(&(source, property(element, "cache_identity"))).unwrap();
        for event in &element.events {
            let key = event.key.to_ascii_lowercase();
            let slot = match key.as_str() {
                "onload" | "onloaded" | "on_loaded" => &mut bindings.loaded,
                "onerror" | "on_error" => &mut bindings.error,
                "onwheel" if !disabled => &mut bindings.wheel,
                "onpan" if !disabled => &mut bindings.pan,
                "ondblclick" if !disabled => &mut bindings.double_click,
                _ => continue,
            };
            if slot.is_some() {
                return Err(format!("ace.desktop.image-surface: repeated binding for `{key}`"));
            }
            let target = self.action(event, false)?;
            self.bind_queued_action(target, &key, Some(&identity));
            *slot = Some(target);
        }
        self.image_surfaces.insert(path.to_vec(), bindings);
        Ok(())
    }

    fn action(&mut self, event: &WidgetEvent, disabled: bool) -> Result<usize, String> {
        let (node, message, instance, carried) = self.route(&event.message)?;
        let forwarded = (!carried.is_empty()).then(|| WidgetEvent { args: carried, ..event.clone() });
        let event = forwarded.as_ref().unwrap_or(event);
        let target = self.actions.len();
        self.actions.push(PackageAction {
            source: event.clone(),
            node,
            instance,
            message,
            anchor: self.description.components[node].head_span,
            input_value: event.input_text,
            editor_change: false,
            value_field: None,
            disabled,
            queued_control: None,
        });
        Ok(target)
    }

    fn control(&mut self, element: &WidgetElement, path: &[usize]) -> Result<(), String> {
        let mut control = PackageControl::default();
        for event in &element.events {
            let name = event.key.to_ascii_lowercase();
            let mut parts = name.split('.');
            match parts.next() {
                Some("onbookselect") if element.tag == "autodown" && name == "onbookselect" => {
                    if control.input.is_some() || !event.args.is_empty() {
                        return Err("ace.desktop.book: expected one implicit selection binding".into());
                    }
                    let disabled = property(element, "disabled") == Some("true");
                    let target = self.action(event, disabled)?;
                    let action = &mut self.actions[target];
                    let message = self.description.components[action.node].messages.iter()
                        .find(|message| message.name == action.message);
                    if !message.is_some_and(|message| matches!(
                        message.payload.as_slice(), [kind] if kind.eq_ignore_ascii_case("str")
                    )) || !action.source.args.is_empty() {
                        return Err("ace.desktop.book: selection requires one text argument".into());
                    }
                    // Never replay a selection on a replacement chapter or card.
                    action.input_value = Some(0);
                    control.input = Some(target);
                }
                Some("oninput")
                    if matches!(
                        element.tag.as_str(),
                        "input" | "textarea" | "code_editor" | "code-editor" | "terminal"
                            | "autodown_editor" | "autodown-editor"
                    ) && name == "oninput" =>
                {
                    let editor = matches!(
                        element.tag.as_str(),
                        "code_editor" | "code-editor" | "autodown_editor" | "autodown-editor"
                    );
                    let pane = (element.tag == "terminal").then(|| property(element, "key")).flatten();
                    let target = self.editor_action(event, true, pane)?;
                    self.actions[target].editor_change = editor;
                    self.actions[target].value_field = bound_field(element);
                    control.input = Some(target);
                    if element.tag == "input" {
                        control.editor_focus = Some(crate::ui::view::fallback_input_id(
                            property(element, "placeholder").unwrap_or_default(), None,
                            property(element, "type") == Some("password"),
                        ));
                    }
                }
                // PLAN-120（T-15）：编辑器光标/选区变化——事件不带载荷，处理
                // 器经 `code_editor_cursor_*`/`selection_len` 读回。
                Some("oncursor")
                    if matches!(element.tag.as_str(), "code_editor" | "code-editor") =>
                {
                    control.cursor = Some(self.action(event, false)?);
                }
                Some("onenter") if element.tag == "input" && name == "onenter" => {
                    control.submit = Some(self.editor_action(event, false, None)?);
                }
                Some("oncontextmenu") => control.context_menu = Some(self.action(event, false)?),
                Some("ondblclick") if !self.image_surfaces.contains_key(path) => {
                    let target = self.action(event, false)?;
                    self.bind_queued_action(target, &event.key, None);
                    control.double_click = Some(target);
                }
                Some("on:open-wiki-link") | Some("onopenwikilink")
                    if matches!(element.tag.as_str(), "autodown_editor" | "autodown-editor") =>
                {
                    control.link = Some(self.action(event, false)?);
                }
                Some("onmenu") if element.tag == "terminal" => {
                    control.terminal_menu = Some(self.action(event, false)?);
                }
                Some("onkeydown") if element.tag == "terminal" => {
                    if let Some(binding) = name.strip_prefix("onkeydown.") {
                        control.keys.push((binding.to_owned(), self.action(event, false)?));
                    }
                }
                Some("onkeydown") => {
                    if let Some(key) = parts.find(|key| matches!(*key,
                        "left" | "right" | "up" | "down" | "home" | "end" | "enter" | "space" | "escape"))
                    {
                        let target = self.action(event, false)?;
                        self.bind_queued_action(target, &event.key, None);
                        control.keys.push((key.to_owned(), target));
                    }
                }
                _ => {}
            }
        }
        let focusable = matches!(element.tag.as_str(), "button" | "alert-dialog-action" | "alert-dialog-cancel")
            && self.clicks.contains_key(path)
            || matches!(element.tag.as_str(), "input" | "textarea")
            || property(element, "tabindex").is_some_and(|value| value.parse::<i32>().is_ok())
            || !control.keys.is_empty();
        if focusable {
            let (_, _, scope) = self.nodes.last().expect("view has an owner");
            let id = property(element, "id").filter(|id| !id.is_empty());
            let on_focus = element.events.iter().find(|event| event.key.eq_ignore_ascii_case("onfocus"));
            let on_blur = element.events.iter().find(|event| event.key.eq_ignore_ascii_case("onblur"));
            if id.is_some() || !control.keys.is_empty() || on_focus.is_some() || on_blur.is_some() {
                let focus = serde_json::to_string(&(&self.outline, id)).unwrap();
                if let Some(id) = id {
                    self.focus_targets.entry((scope.clone(), id.to_owned()))
                        .and_modify(|previous| *previous = None)
                        .or_insert_with(|| Some(focus.clone()));
                }
                let blur = on_blur.map(|event| self.action(event, false)).transpose()?;
                let gain = on_focus.map(|event| self.action(event, false)).transpose()?;
                control.on_blur = blur.is_some();
                control.on_focus = gain.is_some();
                if control.on_blur || control.on_focus {
                    self.focus_actions.insert(focus.clone(), [blur, gain]);
                }
                control.focus = Some(focus);
            }
        }
        if control.focus.is_some() || control.context_menu.is_some() || control.double_click.is_some()
            || control.input.is_some() || control.submit.is_some() || control.terminal_menu.is_some()
            || control.link.is_some()
        {
            self.controls.insert(path.to_vec(), control);
        }
        Ok(())
    }

    fn editor_action(&mut self, event: &WidgetEvent, input: bool, pane: Option<&str>) -> Result<usize, String> {
        let target = self.action(event, false)?;
        let action = &mut self.actions[target];
        if input && event.args.is_empty() {
            let component = &self.description.components[action.node];
            if let Some(message) = component.messages.iter().find(|m| m.name == action.message) {
                if !message.payload.is_empty() {
                    let [kind] = message.payload.as_slice() else {
                        return Err(format!("ace.desktop.widget-input: '{}' requires one text argument", action.message));
                    };
                    if !kind.eq_ignore_ascii_case("str") {
                        return Err(format!("ace.desktop.widget-input: '{}' requires a text argument", action.message));
                    }
                    action.input_value = Some(0);
                }
            }
        }
        self.bind_queued_action(target, &event.key, pane);
        Ok(target)
    }

    fn bind_queued_action(&mut self, target: usize, event: &str, source: Option<&str>) {
        let key = serde_json::to_string(&(&self.outline, event, source)).unwrap();
        self.actions[target].queued_control = Some(key.clone());
        self.queued_actions.entry(key).and_modify(|previous| *previous = None).or_insert(Some(target));
    }

    /// Resolve an event to `(component, message, instance path, forwarded payload)`.
    ///
    /// PLAN-110: a unit handler whose body only calls a channel is a pass-through.
    /// A live stateful component still runs that handler itself (the verified code
    /// delivers the channel call); a pass-through skipped here keeps the author's
    /// constant payload as the event payload instead of dropping it.
    fn route(&self, message: &str) -> Result<(usize, String, Vec<usize>, Vec<ComponentFieldValue>), String> {
        let mut message = message;
        let mut carried = Vec::new();
        for (node, site, position) in self.nodes.iter().rev() {
            let component = &self.description.components[*node];
            let forward = component.handler_forwards.get(message);
            let handled = component.handler_msgs.iter().any(|handler| handler == message);
            let literals = forward.map(|(_, literals)| literals.as_slice()).unwrap_or_default();
            let stateful = forward.is_none()
                || component.handler_msgs.len() != component.handler_forwards.len()
                || !component.fields.is_empty();
            if handled && (forward.is_none() || (self.live_children && stateful && !literals.is_empty())) {
                return Ok((*node, message.to_owned(), position.clone(), carried));
            }
            if !literals.is_empty() {
                carried = literals.iter().map(forwarded_literal).collect();
            }
            message = site
                .and_then(|site| {
                    if let Some(event) = site.events.iter().find(|event| event.name == message) {
                        return Some(event.target.as_str());
                    }
                    site.properties.iter().find_map(|prop| {
                        let AgeWidgetProperty::Message { name, target, .. } = prop else {
                            return None;
                        };
                        let matches = match forward {
                            Some((channel, _)) => name == channel,
                            None => channel_pascal(name) == message,
                        };
                        matches.then_some(target.as_str())
                    })
                })
                .ok_or_else(|| {
                    format!(
                "ace.desktop.widget-event-route: `{}` has no handler or callback for `{message}`",
                component.name,
            )
                })?;
        }
        Err(format!(
            "ace.desktop.widget-event-route: unresolved callback `{message}`"
        ))
    }
}

/// PLAN-110: a constant payload of a unit handler keeps the author's literal kind
/// (`"42"` stays a string; it is not re-inferred from its text).
fn forwarded_literal(literal: &ForwardLiteral) -> ComponentFieldValue {
    match literal {
        ForwardLiteral::Str(text) => ComponentFieldValue::Str(text.clone()),
        ForwardLiteral::Int(value) => ComponentFieldValue::Int(*value),
        ForwardLiteral::Bool(value) => ComponentFieldValue::Bool(*value),
    }
}

/// PLAN-110：`input (value: .field)` 绑定的模型字段；键入全文先写回它。
fn bound_field(element: &WidgetElement) -> Option<String> {
    (element.tag == "input").then(|| element.value_field.clone()).flatten()
}

fn property<'a>(element: &'a WidgetElement, name: &str) -> Option<&'a str> {
    element.properties.iter().rev().find_map(|(key, value)| (key == name).then_some(value.as_str()))
}

pub(super) fn child_site<'a>(
    description: &'a AgePackageDescription,
    widget_refs: &'a AgeWidgetRefs,
    owner: usize,
    element: &WidgetElement,
) -> Option<&'a AgeWidgetRef> {
    let component = &description.components[owner];
    widget_refs
        .get(&(component.module.clone(), component.name.clone()))?
        .iter()
        .find(|site| site.span.start == element.site && site.authored_node == element.tag)
}
