use super::{state_display, AceStateValue, NodeDesktopMsg};
use crate::ui::ace_widget_props::{
    conditional_classes, element_children, expression, flag, literal, optional_flag, self_field,
    square_style, style,
};
use crate::ui::aura_layout_helpers::{
    extract_absolute_position, fold_floats, rederive_layout, RederivedLayout,
};
use crate::ui::scroll::ScrollAxes;
use crate::ui::style::{SizeValue, StyleClass};
use crate::ui::style_iced_adapter::{IcedSize, IcedStyle};
use crate::ui::view::{AccordionItem, ScrollMetrics};
use crate::ui::{Style, View};
use ace_core::source::age_component::{
    ComponentClassPart, ComponentField, ComponentViewElement, ComponentViewItem,
};
use ace_core::source::ast::{Expr, ExprKind, TypeWord};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod composite;
mod media;
pub(super) use media::contains_media;
mod navigation_menu;
pub(super) use media::map_media_origin;
mod pointer;
pub(super) mod resources;
pub(super) use resources::{public_assets, PublicImages};
mod svg;

mod carousel;
pub use carousel::CarouselAction;
use carousel::CarouselState;
pub use navigation_menu::MenuAction;
pub(in crate::ui) use navigation_menu::is_literal_page as literal_navigation_menu_page;
use navigation_menu::{MenuControl, MenuControlKind, MenuState};

type WidgetView = View<NodeDesktopMsg>;

#[derive(Clone, Debug)]
pub enum Action {
    Focus(usize),
    DispatchButton(usize),
    Input { key: usize, text: String },
    Textarea { key: usize },
    Select { key: usize, index: usize },
    Accordion {
        key: usize,
        item: usize,
        open: bool,
        multiple: bool,
        collapsible: bool,
    },
    Collapsible {
        key: usize,
        field: Option<String>,
        open: bool,
    },
    Page {
        key: usize,
        page: u32,
    },
    /// PLAN-131 P2：单值开关（checkbox / switch / toggle）。`checked` 是切换后的状态。
    Toggle {
        key: usize,
        checked: bool,
    },
    /// PLAN-131 P2：单选组（radiogroup）。`index` 是按原源顺序的项序号。
    Radio {
        key: usize,
        index: usize,
    },
    /// PLAN-131 P3：浮层（dialog/sheet/drawer/popover/hover-card/tooltip/*-menu）开合。
    Overlay {
        key: usize,
        open: bool,
    },
    /// PLAN-131 P2：按钮组（togglegroup）。`pressed` 是该项按下后的状态。
    ToggleGroup {
        key: usize,
        item: usize,
        pressed: bool,
        multiple: bool,
    },
    Slide {
        key: usize,
        value: f32,
    },
    Scroll {
        key: usize,
        metrics: ScrollMetrics,
    },
    Carousel(CarouselAction),
    NavigationMenu(MenuAction),
}

#[derive(Clone, Debug)]
pub(super) struct State {
    focus: Option<usize>,
    public_assets: Option<Arc<resources::PublicImages>>,
    expanded: BTreeMap<usize, BTreeSet<usize>>,
    disclosure: BTreeMap<usize, bool>,
    inputs: BTreeMap<usize, String>,
    selected: BTreeMap<usize, usize>,
    bindings: BTreeMap<String, bool>,
    /// PLAN-131 P2：单值开关（按元素 span）与单选组选中项（按组 span）。
    checks: BTreeMap<usize, bool>,
    radios: BTreeMap<usize, usize>,
    /// PLAN-131 P3：浮层开合（按浮层根元素 span）。
    overlays: BTreeMap<usize, bool>,
    pages: BTreeMap<usize, u32>,
    slider: BTreeMap<usize, f32>,
    scroll: BTreeMap<usize, ScrollMetrics>,
    button_targets: Arc<BTreeMap<usize, usize>>,
    carousel: CarouselState,
    navigation_menu: MenuState,
}

impl State {
    pub fn new(bindings: BTreeMap<String, bool>) -> Self {
        Self {
            focus: None,
            public_assets: None,
            expanded: BTreeMap::new(),
            disclosure: BTreeMap::new(),
            inputs: BTreeMap::new(),
            selected: BTreeMap::new(),
            bindings,
            checks: BTreeMap::new(),
            radios: BTreeMap::new(),
            overlays: BTreeMap::new(),
            pages: BTreeMap::new(),
            slider: BTreeMap::new(),
            scroll: BTreeMap::new(),
            button_targets: Arc::default(),
            carousel: CarouselState::default(),
            navigation_menu: MenuState::default(),
        }
    }

    pub(super) fn bind_buttons(mut self, targets: Arc<BTreeMap<usize, usize>>) -> Self {
        self.button_targets = targets;
        self
    }

    pub(super) fn with_public_assets(mut self, root: Option<Arc<std::path::PathBuf>>) -> Self {
        self.public_assets = root.map(resources::PublicImages::new).map(Arc::new);
        self
    }

    pub(super) fn release_session(
        session: i32,
        tree: &[ComponentViewItem],
        states: &mut [Self],
    ) {
        resources::release_editors(session, states.len(), tree);
        for state in states {
            state.inputs.clear();
            state.public_assets = None;
            state.focus = None;
            state.navigation_menu = MenuState::default();
        }
    }

    pub(super) fn source_button_count(&self) -> usize {
        self.button_targets.len()
    }

    pub fn apply(&mut self, action: Action) {
        match action {
            Action::DispatchButton(_) => {} // Forwarded to the AV event queue by the window.
            Action::Input { key, text } => {
                self.inputs.insert(key, text);
            }
            Action::Textarea { key } => {
                self.inputs.insert(key, crate::ui::iced::renderer::last_input_text());
            }
            Action::Select { key, index } => {
                self.selected.insert(key, index);
            }
            Action::Focus(key) => {
                self.focus = Some(key);
            }
            Action::Accordion {
                key,
                item,
                open,
                multiple,
                collapsible,
            } => {
                let selected = self.expanded.entry(key).or_default();
                if open {
                    if !multiple {
                        selected.clear();
                    }
                    selected.insert(item);
                } else if multiple || collapsible {
                    selected.remove(&item);
                }
            }
            Action::Collapsible { key, field, open } => {
                if let Some(field) = field {
                    self.bindings.insert(field, open);
                } else {
                    self.disclosure.insert(key, open);
                }
            }
            Action::Overlay { key, open } => {
                self.overlays.insert(key, open);
                self.focus = Some(key);
            }
            Action::Toggle { key, checked } => {
                self.checks.insert(key, checked);
                self.focus = Some(key);
            }
            Action::Radio { key, index } => {
                self.radios.insert(key, index);
                self.focus = Some(key);
            }
            Action::ToggleGroup { key, item, pressed, multiple } => {
                let pressed_items = self.expanded.entry(key).or_default();
                if pressed {
                    if !multiple {
                        pressed_items.clear();
                    }
                    pressed_items.insert(item);
                } else {
                    pressed_items.remove(&item);
                }
                self.focus = Some(key);
            }
            Action::Page { key, page } => {
                self.pages.insert(key, page);
            }
            Action::Slide { key, value } => {
                self.slider.insert(key, value);
            }
            Action::Scroll { key, metrics } => {
                self.scroll.insert(key, metrics);
            }
            Action::Carousel(action) => {
                if let CarouselAction::Press(key) = action {
                    self.focus = Some(key);
                }
                self.carousel.apply(action);
            }
            Action::NavigationMenu(action) => {
                self.focus = Some(self.navigation_menu.apply(action));
            }
        }
    }

    pub fn evidence(&self) -> serde_json::Value {
        serde_json::json!({
            "focus": self.focus,
            "expanded": self.expanded,
            "disclosure": self.disclosure,
            "bindings": self.bindings,
            "checks": self.checks,
            "inputs": self.inputs,
            "selected": self.selected,
            "radios": self.radios,
            "overlays": self.overlays,
            "pages": self.pages,
            "slider": self.slider,
            "carousel": self.carousel.positions(),
            "navigation_menu": {
                "open": self.navigation_menu.open,
                "fragments": self.navigation_menu.fragments,
            },
            "scroll": self.scroll.iter().map(|(key, m)| serde_json::json!({
                "key": key, "offset": [m.offset_x, m.offset_y],
                "viewport": [m.viewport_w, m.viewport_h], "content": [m.content_w, m.content_h],
            })).collect::<Vec<_>>(),
        })
    }
}

pub(in crate::ui) fn initial_bools(fields: &[ComponentField]) -> BTreeMap<String, bool> {
    fields
        .iter()
        .filter_map(|field| match field.init.kind {
            ExprKind::BoolLit(value) => Some((field.name.clone(), value)),
            _ => None,
        })
        .collect()
}

pub(super) fn contains_preview(items: &[ComponentViewItem]) -> bool {
    fn find_preview(items: &[ComponentViewItem], allow_static: bool) -> bool {
        items.iter().any(|item| match item {
            ComponentViewItem::Element(element) if element.tag == "preview-card" => {
                allow_static || contains_control(&element.items)
            }
            ComponentViewItem::Element(element) => find_preview(&element.items, allow_static),
            _ => false,
        })
    }
    let static_view = static_layout(items);
    find_preview(items, static_view) || (static_view && composite::contains_panel(items))
}

fn static_layout(items: &[ComponentViewItem]) -> bool {
    items.iter().all(|item| match item {
        ComponentViewItem::Element(element) => static_layout(&element.items),
        ComponentViewItem::Cond(_) | ComponentViewItem::For(_) => false,
        _ => true,
    })
}

pub(super) fn contains_svg(items: &[ComponentViewItem]) -> bool {
    items.iter().any(|item| match item {
        ComponentViewItem::Element(element) => element.tag == "svg" || contains_svg(&element.items),
        _ => false,
    })
}

fn contains_control(items: &[ComponentViewItem]) -> bool {
    items.iter().any(|item| match item {
        ComponentViewItem::Element(element) => {
            matches!(
                element.tag.as_str(),
                "accordion" | "carousel" | "collapsible" | "pagination" | "progress" | "slider" | "svg" | "video"
            ) || scroll_axes(element, &style(element)).is_some()
                || contains_control(&element.items)
        }
        _ => false,
    })
}

pub(super) fn view(
    session: i32,
    instance: usize,
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
) -> WidgetView {
    let mut renderer = Renderer {
        session,
        instance,
        texts: CountingTexts::new(texts),
        values,
        state,
        targets: Vec::new(),
        panel_close: None,
    };
    let mut roots = renderer.items(tree);
    // CSS 块级根元素默认在行内拉伸（align-items: stretch）；iced 的 Shrink 列
    // 收缩到最宽子项并靠左，根列上的 `items-center` 便无可居中的余量
    // （001-helloworld 标题贴左）。未显式写宽度的单根布局容器补 `w-full`。
    if let [root] = roots.as_mut_slice() {
        stretch_root(root);
    }
    View::col()
        .spacing(10)
        .children(roots)
        .build()
}

/// 见 [`view`]：未声明宽度的根列/根行拉伸到整行宽。
fn stretch_root(root: &mut WidgetView) {
    let inner = match root {
        View::SelectionScope { child, .. } => child.as_mut(),
        other => other,
    };
    let style = match inner {
        View::Column { style, .. } | View::Row { style, .. } => style,
        _ => return,
    };
    let style = style.get_or_insert_with(Style::default);
    if !style.classes.iter().any(|class| {
        matches!(
            class,
            StyleClass::Width(_) | StyleClass::MaxWidth(_) | StyleClass::MaxWidthPct(_)
        )
    }) {
        style.classes.push(StyleClass::Width(SizeValue::Full));
    }
}

/// PLAN-131：渲染一遍后文本游标的收尾报告：提供的文本数、成功取到的个数、
/// `next()` 的调用次数。少消费时剩余 > 0；重复消费时调用次数 > 文本叶数。
pub(super) fn text_cursor_report(
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
) -> (usize, usize, usize) {
    let mut renderer = Renderer {
        session: 0,
        instance: 0,
        texts: CountingTexts::new(texts),
        values,
        state,
        targets: Vec::new(),
        panel_close: None,
    };
    renderer.items(tree);
    let taken = texts.len() - renderer.texts.len();
    (texts.len(), taken, renderer.texts.calls())
}

/// PLAN-131：按 `items()`/`skip_text_leaves` 的口径数一个视图树里的 AV 文本叶。
/// 含 `for` 循环时行数取决于数据，返回 `None`。
pub(super) fn text_leaf_count(tree: &[ComponentViewItem]) -> Option<usize> {
    fn walk(items: &[ComponentViewItem], total: &mut usize, saw_for: &mut bool) {
        for item in items {
            match item {
                ComponentViewItem::Text(_) => *total += 1,
                ComponentViewItem::Element(element) => {
                    if element.tag == "text" && element.label.is_some() {
                        *total += 1;
                    } else if element.tag != "input" {
                        walk(&element.items, total, saw_for);
                    }
                }
                ComponentViewItem::Cond(cond) => {
                    walk(&cond.then_items, total, saw_for);
                    walk(&cond.else_items, total, saw_for);
                }
                ComponentViewItem::For(_) => *saw_for = true,
                ComponentViewItem::Entry(_) => {}
            }
        }
    }
    let mut total = 0;
    let mut saw_for = false;
    walk(tree, &mut total, &mut saw_for);
    (!saw_for).then_some(total)
}

pub(super) const KEYS: &[&str] = &[
    "Tab",
    "Shift+Tab",
    "Enter",
    " ",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "Home",
    "End",
    "Escape",
];

pub(super) struct Control {
    key: usize,
    label: String,
    target: Target,
    parent: Option<usize>,
}

pub(super) enum Target {
    /// PLAN-131 P5：可键入的输入控件（`typecontrol` 脚本步按序号定位）。
    Input { key: usize },
    Button {
        action: Option<Action>,
        expanded: Option<bool>,
        selected: Option<bool>,
    },
    Slider {
        min: f32,
        max: f32,
        step: f32,
        value: f32,
    },
    Progress {
        max: f32,
        value: f32,
    },
    Carousel(carousel::Navigation),
    CarouselSlide,
    NavigationMenu(MenuControl),
}

impl Target {
    fn takes_focus(&self) -> bool {
        if let Self::NavigationMenu(control) = self {
            return control.takes_focus();
        }
        matches!(
            self,
            Self::Button {
                action: Some(_),
                ..
            } | Self::Slider { .. } | Self::Carousel(_)
        )
    }
}

pub(super) fn keyboard_action(
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
    key: &str,
) -> Option<Action> {
    let controls = controls(tree, texts, values, state);
    let targets: Vec<_> = controls
        .iter()
        .filter(|control| control.target.takes_focus())
        .collect();
    let focus = state
        .focus
        .and_then(|focus| targets.iter().position(|control| control.key == focus));
    if matches!(key, "Tab" | "Shift+Tab") {
        let n = targets.len();
        if n == 0 {
            return None;
        }
        let next = if key == "Shift+Tab" {
            focus.map_or(n - 1, |i| (i + n - 1) % n)
        } else {
            focus.map_or(0, |i| (i + 1) % n)
        };
        let next = targets[next];
        if let Some(Target::NavigationMenu(menu)) = focus.map(|index| &targets[index].target) {
            if let Some(action) = navigation_menu::exit(menu, &state.navigation_menu, next) {
                return Some(action);
            }
        }
        return Some(Action::Focus(next.key));
    }
    let control = targets[focus?];
    if let Target::NavigationMenu(menu) = &control.target {
        return navigation_menu::keyboard(control, menu, &targets, &state.navigation_menu, key);
    }
    let carousel = match &control.target {
        Target::Carousel(nav) => Some(nav),
        _ => control.parent.and_then(|parent| {
            controls.iter().find_map(|control| match &control.target {
                Target::Carousel(nav) if control.key == parent => Some(nav),
                _ => None,
            })
        }),
    };
    if let Some(action) = carousel.and_then(|nav| nav.keyboard(key)) {
        return Some(Action::Carousel(action));
    }
    match &control.target {
        Target::Button { action, .. } if matches!(key, "Enter" | " ") => action.clone(),
        Target::Slider {
            min,
            max,
            step,
            value,
        } => {
            let value = match key {
                "Home" => *min,
                "End" => *max,
                "ArrowLeft" | "ArrowDown" => value - step,
                "ArrowRight" | "ArrowUp" => value + step,
                _ => return None,
            }
            .clamp(*min, *max);
            Some(Action::Slide {
                key: control.key,
                value,
            })
        }
        _ => None,
    }
}

/// PLAN-131：第 `index` 个控件的可派发动作（脚本 `control` 步用；与键盘同一条路径）。
pub(super) fn control_action(
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
    index: usize,
) -> Option<Action> {
    match &controls(tree, texts, values, state).get(index)?.target {
        Target::Button { action: Some(action), .. } => Some(action.clone()),
        _ => None,
    }
}

/// PLAN-131 P5：第 `index` 个控件若是输入控件，返回它的键（`typecontrol` 脚本步用）。
pub(super) fn control_input_key(
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
    index: usize,
) -> Option<usize> {
    match &controls(tree, texts, values, state).get(index)?.target {
        Target::Input { key } => Some(*key),
        _ => None,
    }
}

fn controls(
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
) -> Vec<Control> {
    let mut renderer = Renderer {
        session: 0,
        instance: 0,
        texts: CountingTexts::new(texts),
        values,
        state,
        targets: Vec::new(),
        panel_close: None,
    };
    renderer.items(tree);
    renderer.targets
}

#[cfg(windows)]
pub(super) fn accessibility_tree(
    session: i32,
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
) -> accesskit::TreeUpdate {
    use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};

    let root = NodeId(1);
    let mut window = Node::new(Role::Window);
    window.set_label("AutoUI Widgets");
    let mut nodes = Vec::new();
    let mut children: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    let mut focus = root;
    for control in controls(tree, texts, values, state) {
        let id = NodeId((session as u64) << 32 | control.key as u64);
        if state.focus == Some(control.key) && control.target.takes_focus() {
            focus = id;
        }
        let parent = control
            .parent
            .map_or(root, |key| NodeId((session as u64) << 32 | key as u64));
        children.entry(parent).or_default().push(id);
        nodes.push((id, control.accesskit_node()));
    }
    nodes.push((root, window));
    for (id, node) in &mut nodes {
        if let Some(group) = children.remove(id) {
            node.set_children(group);
        }
    }
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(root)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

#[cfg(windows)]
pub(super) fn accessibility_action(
    session: i32,
    tree: &[ComponentViewItem],
    texts: &[String],
    values: &[(String, AceStateValue)],
    state: &State,
    request: accesskit::ActionRequest,
) -> Option<Action> {
    use accesskit::{Action as Request, ActionData};

    if request.target_tree != accesskit::TreeId::ROOT
        || request.target_node.0 >> 32 != session as u64
    {
        return None;
    }
    let key = request.target_node.0 as u32 as usize;
    let control = controls(tree, texts, values, state)
        .into_iter()
        .find(|control| control.key == key)?;
    if !control.accesskit_node().supports_action(request.action) {
        return None;
    }
    match control.target {
        _ if request.action == Request::Focus => Some(Action::Focus(key)),
        Target::Input { key } => Some(Action::Focus(key)),
        Target::Button { action, .. } => action,
        Target::NavigationMenu(control) => control.activate(key),
        Target::Slider {
            min,
            max,
            step,
            value,
        } => {
            let target = match (request.action, request.data) {
                (Request::Increment, _) => value + step,
                (Request::Decrement, _) => value - step,
                (Request::SetValue, Some(ActionData::NumericValue(value))) => value as f32,
                (Request::SetValue, Some(ActionData::Value(value))) => value.parse().ok()?,
                _ => return None,
            };
            if !target.is_finite() {
                return None;
            }
            let value = if target >= max {
                max
            } else {
                (min + ((target - min) / step).round() * step).clamp(min, max)
            };
            Some(Action::Slide { key, value })
        }
        Target::Progress { .. } | Target::Carousel(_) | Target::CarouselSlide => None,
    }
}

#[cfg(windows)]
impl Control {
    fn accesskit_node(&self) -> accesskit::Node {
        use accesskit::{Action as Request, AriaCurrent, Node, Role};

        let mut node = match &self.target {
            Target::Input { .. } => {
                let mut node = Node::new(Role::TextInput);
                node.add_action(Request::Focus);
                node
            }
            Target::Button {
                action,
                expanded,
                selected,
            } => {
                let mut node = Node::new(Role::Button);
                if let Some(value) = expanded {
                    node.set_expanded(*value);
                    let cannot_collapse = matches!(
                        action,
                        Some(Action::Accordion {
                            multiple: false,
                            collapsible: false,
                            ..
                        })
                    );
                    if action.is_some() && (!value || !cannot_collapse) {
                        node.add_action(if *value {
                            Request::Collapse
                        } else {
                            Request::Expand
                        });
                    }
                }
                if *selected == Some(true) {
                    node.set_aria_current(AriaCurrent::Page);
                }
                if action.is_some() {
                    node.add_action(Request::Click);
                    node.add_action(Request::Focus);
                } else {
                    node.set_disabled();
                }
                node
            }
            Target::Slider {
                min,
                max,
                step,
                value,
            } => {
                let mut node = Node::new(Role::Slider);
                node.set_min_numeric_value(*min as f64);
                node.set_max_numeric_value(*max as f64);
                node.set_numeric_value_step(*step as f64);
                node.set_numeric_value(*value as f64);
                node.add_action(Request::Focus);
                node.add_action(Request::SetValue);
                node.add_action(Request::Increment);
                node.add_action(Request::Decrement);
                node
            }
            Target::Progress { max, value } => {
                let mut node = Node::new(Role::ProgressIndicator);
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(*max as f64);
                node.set_numeric_value(*value as f64);
                node
            }
            Target::Carousel(_) => {
                let mut node = Node::new(Role::Region);
                node.set_role_description("carousel");
                node.add_action(Request::Focus);
                node
            }
            Target::CarouselSlide => {
                let mut node = Node::new(Role::Group);
                node.set_role_description("slide");
                node
            }
            Target::NavigationMenu(control) => {
                let mut node = match &control.kind {
                    MenuControlKind::Trigger { expanded, .. } => {
                        let mut node = Node::new(Role::Button);
                        node.set_expanded(*expanded);
                        node.add_action(if *expanded { Request::Collapse } else { Request::Expand });
                        node
                    }
                    MenuControlKind::Link { fragment, .. } => {
                        let mut node = Node::new(Role::Link);
                        if let Some(fragment) = fragment {
                            node.set_url(fragment.as_str());
                        }
                        node
                    }
                };
                if control.takes_focus() {
                    node.add_action(Request::Click);
                    node.add_action(Request::Focus);
                } else {
                    node.set_disabled();
                }
                node
            }
        };
        node.set_label(self.label.as_str());
        node
    }
}

/// PLAN-131：计数用的文本游标。`calls()` 记录 `next()` 被调用的次数——重复消费
/// 时迭代器已空，成功取到的个数看不出来，但调用次数会多出来。
#[derive(Clone)]
pub(super) struct CountingTexts<'a>(std::slice::Iter<'a, String>, usize);

impl<'a> CountingTexts<'a> {
    pub(super) fn new(texts: &'a [String]) -> Self {
        Self(texts.iter(), 0)
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn calls(&self) -> usize {
        self.1
    }
}

impl<'a> Iterator for CountingTexts<'a> {
    type Item = &'a String;

    fn next(&mut self) -> Option<&'a String> {
        self.1 += 1;
        self.0.next()
    }
}

struct Renderer<'a> {
    session: i32,
    instance: usize,
    texts: CountingTexts<'a>,
    values: &'a [(String, AceStateValue)],
    state: &'a State,
    targets: Vec<Control>,
    panel_close: Option<usize>,
}

impl Renderer<'_> {
    fn action(&self, action: Action) -> NodeDesktopMsg {
        NodeDesktopMsg::Widget {
            session: self.session,
            instance: self.instance,
            action,
        }
    }

    fn button(
        &mut self,
        key: usize,
        label: String,
        classes: &str,
        action: Option<Action>,
        expanded: Option<bool>,
        selected: Option<bool>,
    ) -> WidgetView {
        self.targets.push(Control {
            key,
            label: label.clone(),
            parent: None,
            target: Target::Button {
                action: action.clone(),
                expanded,
                selected,
            },
        });
        self.button_view(key, label, classes, action)
    }

    /// PLAN-131：子节点作为按钮内容渲染的按钮。标签只“看”不消费（裸标签或 `text:`
    /// 字面量），子节点经 `items()` 消费文本叶——每个文本叶恰好消费一次。
    fn button_with_children(
        &mut self,
        el: &ComponentViewElement,
        key: usize,
        classes: &str,
        action: Option<Action>,
        expanded: Option<bool>,
        selected: Option<bool>,
    ) -> WidgetView {
        let label = el
            .label
            .as_ref()
            .and_then(|expr| self.display(expr))
            .or_else(|| literal(el, "text").map(str::to_owned))
            .unwrap_or_default();
        self.targets.push(Control {
            key,
            label: label.clone(),
            parent: None,
            target: Target::Button { action: action.clone(), expanded, selected },
        });
        let mut children = self.items(&el.items);
        let content = match children.len() {
            0 => None,
            1 => children.pop().map(Box::new),
            _ => Some(Box::new(View::col().spacing(4).children(children).build())),
        };
        let classes = if self.state.focus == Some(key) {
            format!("{classes} border-2 border-blue-700")
        } else {
            classes.to_owned()
        };
        View::Button {
            // PLAN-132：禁用只来自 `disabled` 属性。没有处理器的按钮此前一律按
            // disabled 渲染（Iced 禁用态不画面），variant 预设因此永远显不出来。
            disabled: flag(el, "disabled"),
            label,
            onclick: action
                .map(|action| self.action(action))
                .unwrap_or(NodeDesktopMsg::BridgeTick),
            on_right_click: None,
            style: Some(Style::parse(&classes).unwrap_or_default()),
            content,
            keyboard: None,
        }
    }

    fn button_view(&self, key: usize, label: String, classes: &str, action: Option<Action>) -> WidgetView {
        let classes = if self.state.focus == Some(key) {
            format!("{classes} border-2 border-blue-700")
        } else {
            classes.to_owned()
        };
        View::Button {
            disabled: false,
            label,
            onclick: action
                .map(|action| self.action(action))
                .unwrap_or(NodeDesktopMsg::BridgeTick),
            on_right_click: None,
            style: Some(Style::parse(&classes).unwrap_or_default()),
            content: None,
            keyboard: None,
        }
    }

    /// PLAN-131 P5：原生输入框/文本域，另登记一个脚本可键入的控件。
    fn input_control(&mut self, el: &ComponentViewElement, key: usize, parsed: Style, area: bool) -> WidgetView {
        let view = if area { self.native_textarea(el, parsed) } else { self.native_input(el, parsed) };
        if !flag(el, "disabled") {
            self.targets.push(Control {
                key,
                label: literal(el, "placeholder").unwrap_or_default().to_owned(),
                parent: None,
                target: Target::Input { key },
            });
        }
        view
    }

    /// PLAN-131 P4：`select` 保留原生下拉，同时登记一个脚本/键盘可派发的控件
    /// （每次激活把选中项推进到下一项，循环）。
    fn select_control(&mut self, el: &ComponentViewElement, key: usize, parsed: Style) -> WidgetView {
        let view = self.native_select(el, parsed);
        // 与原生下拉同一口径：第一个 select-content 子树里的 select-item（递归）。
        let mut items = Vec::new();
        if let Some(content) = element_children(el)
            .find(|child| matches!(child.tag.as_str(), "select-content" | "select_content"))
        {
            Self::collect_tag(&content.items, "select-item", &mut items);
        }
        let options = items
            .iter()
            .filter(|item| literal(item, "text").is_some())
            .count();
        let current = self.state.selected.get(&key).copied();
        let next = current.map_or(0, |index| (index + 1) % options.max(1));
        // 零选项也占一个序号（无动作），后续控件的序号不因此前移。
        let label = if options > 0 {
            format!("select → option {next}")
        } else {
            "select (no options)".to_owned()
        };
        self.targets.push(Control {
            key,
            label,
            parent: None,
            target: Target::Button {
                action: (options > 0 && !flag(el, "disabled"))
                    .then_some(Action::Select { key, index: next }),
                expanded: None,
                selected: None,
            },
        });
        view
    }

    /// PLAN-131 P7：标签页。触发器按原源顺序成为可派发控件，只挂载激活的面板。
    fn tabs(&mut self, el: &ComponentViewElement, key: usize) -> WidgetView {
        let mut triggers = Vec::new();
        Self::collect_tag(&el.items, "tabs-trigger", &mut triggers);
        let mut panels = Vec::new();
        Self::collect_tag(&el.items, "tabs-content", &mut panels);
        let default = literal(el, "default").map(str::to_owned);
        let active = self.state.pages.get(&key).copied().map(|page| page as usize).or_else(|| {
            default.as_ref().and_then(|value| {
                triggers.iter().position(|trigger| literal(trigger, "value") == Some(value.as_str()))
            })
        }).unwrap_or(0);
        let mut bar = View::row().spacing(4);
        for (index, trigger) in triggers.iter().enumerate() {
            let trigger_key = trigger.span.start;
            let label = self.label(trigger);
            self.targets.push(Control {
                key: trigger_key,
                label: label.clone(),
                parent: Some(key),
                target: Target::Button {
                    action: Some(Action::Page { key, page: index as u32 }),
                    expanded: None,
                    selected: Some(index == active),
                },
            });
            let style = if index == active {
                "rounded-md bg-slate-800 text-white px-3 py-1.5"
            } else {
                "rounded-md px-3 py-1.5"
            };
            bar = bar.child(self.button_view(trigger_key, label, style, Some(Action::Page { key, page: index as u32 })));
        }
        let mut view = View::col().spacing(8).child(bar.build());
        for (index, panel) in panels.iter().enumerate() {
            if index == active {
                view = view.child(
                    View::container(View::col().spacing(6).children(self.items(&panel.items)).build())
                        .padding(8)
                        .build(),
                );
            } else {
                self.skip_text_leaves(&panel.items);
            }
        }
        view.build()
    }

    /// PLAN-131：`open: .field` 绑定字段的实时模型值（有则优先于宿主本地状态）。
    fn bound_bool(&self, el: &ComponentViewElement, name: &str) -> Option<bool> {
        let field = expression(el, name).and_then(self_field)?;
        self.values.iter().find(|(key, _)| key == field).map(|(_, value)| {
            matches!(value, AceStateValue::Bool(true))
                || matches!(value, AceStateValue::Str(v) if v == "true")
        })
    }

    /// PLAN-131 P3：浮层根——触发器是可派发按钮，内容只在打开时渲染。
    fn overlay(
        &mut self,
        el: &ComponentViewElement,
        key: usize,
        trigger_tag: &str,
        content_tag: &str,
    ) -> WidgetView {
        let bound = self.bound_bool(el, "open");
        let open = bound
            .or_else(|| self.state.overlays.get(&key).copied())
            .unwrap_or_else(|| flag(el, "open"));
        let mut view = View::col().spacing(8);
        // PLAN-132（AC-09）：sheet/drawer 的内容是贴视口边的浮层，触发器是它的锚。
        let edge = edge_placement(el);
        let mut last_trigger: Option<WidgetView> = None;
        let mut edge_panel: Option<WidgetView> = None;
        for child in element_children(el) {
            if child.tag == trigger_tag {
                // 触发器自身或其内按钮带 authored onclick、且 `open:` 绑定了模型字段时，
                // 按原样渲染：按钮派发处理器，浮层随模型字段开合。
                let mut buttons = Vec::new();
                Self::collect_tag(&child.items, "button", &mut buttons);
                let authored = self.state.button_targets.contains_key(&child.span.start)
                    || buttons
                        .iter()
                        .any(|button| self.state.button_targets.contains_key(&button.span.start));
                if authored && bound.is_some() {
                    view = view.children(self.items(std::slice::from_ref(
                        &ComponentViewItem::Element(child.clone()),
                    )));
                    continue;
                }
                let mut label = self.label(child);
                if label.is_empty() {
                    label = buttons
                        .first()
                        .and_then(|button| literal(button, "text"))
                        .map(str::to_owned)
                        .unwrap_or_else(|| trigger_tag.trim_end_matches("-trigger").to_owned());
                }
                let child_key = child.span.start;
                self.targets.push(Control {
                    key: child_key,
                    label: label.clone(),
                    parent: Some(key),
                    target: Target::Button {
                        action: Some(Action::Overlay { key, open: !open }),
                        expanded: Some(open),
                        selected: None,
                    },
                });
                let action = Some(Action::Overlay { key, open: !open });
                // PLAN-132：触发器里的按钮保留自己的 variant/size 预设（Gallery 的
                // `button (text: "Open", variant: "outline")` 此前被画成通用描边按钮）。
                let trigger_view = match buttons.first() {
                    Some(button) => {
                        let mut classes = style(button);
                        if classes.is_empty() {
                            classes = plan132_default_classes(button).unwrap_or_default();
                        }
                        self.button_with_children(button, button.span.start, &classes, action, Some(open), None)
                    }
                    None => self.button_view(
                        child_key,
                        label,
                        "rounded-md border border-border px-3 py-1.5",
                        action,
                    ),
                };
                // PLAN-136（AC-04）：触发器登记为可聚焦目标（共用焦点环由
                // FocusTarget 画），并把它的焦点 id 记进回焦表——浮层关闭后
                // 焦点回到这里（宿主在应用关闭动作时发布请求）。
                let focus = super::package_view::focus_id(
                    self.session,
                    self.instance,
                    &format!("ace-overlay-trigger:{key}"),
                );
                super::package_view::remember_trigger_focus(
                    self.session,
                    self.instance,
                    &[key],
                    Some(focus.clone()),
                );
                let trigger_view = WidgetView::FocusTarget {
                    id: focus,
                    activation: Some(self.action(Action::Overlay { key, open: !open })),
                    keys: Vec::new(),
                    on_focus: None,
                    on_blur: None,
                    child: Box::new(trigger_view),
                };
                if edge_placement(el).is_some() {
                    last_trigger = Some(trigger_view);
                    continue;
                }
                view = view.child(trigger_view);
            } else if child.tag == content_tag {
                if edge.is_some() {
                    if open {
                        let panel = self.items(&child.items);
                        let close = View::row().child(View::button_styled(
                            "✕",
                            self.action(Action::Overlay { key, open: false }),
                            "ml-auto h-7 w-7 px-0 py-0 rounded-md border border-border text-sm",
                        )).build();
                        let vertical = matches!(edge, Some(crate::ui::view::PopoverPlacement::EdgeLeft | crate::ui::view::PopoverPlacement::EdgeRight));
                        edge_panel = Some(match vertical {
                            true => View::col().spacing(16).style("w-96 h-full bg-background border p-6 gap-4").child(close).children(panel).build(),
                            false => View::col().spacing(16).style("w-full h-64 bg-background border p-6 gap-4").child(close).children(panel).build(),
                        });
                    } else {
                        self.skip_text_leaves(&child.items);
                    }
                    continue;
                }
                if open {
                    let panel = self.items(&child.items);
                    view = view.child(
                        View::container(View::col().spacing(8).children(panel).build())
                            .padding(12)
                            .style("rounded-md border-2 border-blue-700 bg-background")
                            .build(),
                    );
                } else {
                    // 未挂载的内容仍要消费它的文本叶，否则其后的文本错位。
                    self.skip_text_leaves(&child.items);
                }
            } else {
                view = view.children(self.items(std::slice::from_ref(&ComponentViewItem::Element(child.clone()))));
            }
        }
        if let (Some(placement), Some(trigger)) = (edge, last_trigger) {
            return View::Popover {
                anchor: crate::ui::view::PopoverAnchor::Widget(Box::new(trigger)),
                content: Box::new(edge_panel.unwrap_or_else(View::empty)),
                placement,
                open,
                on_dismiss: Some(self.action(Action::Overlay { key, open: false })),
            };
        }
        view.build()
    }

    /// PLAN-131 P2：单值开关的当前状态——已写过的状态优先，其次 `checked` 字面量。
    fn toggle_state(&self, el: &ComponentViewElement, key: usize) -> bool {
        self.state
            .checks
            .get(&key)
            .copied()
            .unwrap_or_else(|| flag(el, "checked"))
    }

    fn toggle_control(
        &mut self,
        el: &ComponentViewElement,
        key: usize,
        classes: &str,
        switch_look: bool,
    ) -> WidgetView {
        let checked = self.toggle_state(el, key);
        let disabled = flag(el, "disabled");
        let label = self.label(el);
        let action = (!disabled).then_some(Action::Toggle { key, checked: !checked });
        self.targets.push(Control {
            key,
            label: label.clone(),
            parent: None,
            target: Target::Button {
                action: action.clone(),
                expanded: None,
                selected: Some(checked),
            },
        });
        if switch_look {
            let glyph = if checked { "◉" } else { "○" };
            let text = if label.is_empty() { glyph.to_owned() } else { format!("{glyph} {label}") };
            self.button_view(key, text, classes, action)
        } else if el.tag == "toggle" {
            let text = if checked { format!("[{label}]") } else { label };
            self.button_view(key, text, classes, action)
        } else {
            let (session, instance) = (self.session, self.instance);
            View::Checkbox {
                is_checked: checked,
                label,
                on_toggle: action.map(|action| NodeDesktopMsg::Widget { session, instance, action }),
                style: Some(Style::parse(classes).unwrap_or_default()),
            }
        }
    }

    /// 收集 `items` 里（递归）指定标签的元素，保持原源顺序。
    fn collect_tag<'a>(
        items: &'a [ComponentViewItem],
        tag: &str,
        out: &mut Vec<&'a ComponentViewElement>,
    ) {
        for item in items {
            match item {
                ComponentViewItem::Element(element) => {
                    if element.tag == tag {
                        out.push(element);
                    }
                    Self::collect_tag(&element.items, tag, out);
                }
                ComponentViewItem::Cond(condition) => {
                    Self::collect_tag(&condition.then_items, tag, out);
                    Self::collect_tag(&condition.else_items, tag, out);
                }
                ComponentViewItem::For(each) => Self::collect_tag(&each.items, tag, out),
                _ => {}
            }
        }
    }

    fn radiogroup(&mut self, el: &ComponentViewElement, key: usize) -> WidgetView {
        let mut items = Vec::new();
        Self::collect_tag(&el.items, "radioitem", &mut items);
        let default = literal(el, "default").map(str::to_owned);
        let selected = self.state.radios.get(&key).copied().or_else(|| {
            default.as_ref().and_then(|value| {
                items
                    .iter()
                    .position(|item| literal(item, "value") == Some(value.as_str()))
            })
        });
        let disabled = flag(el, "disabled");
        // 先按原源顺序登记全部单选项，再按页面写法渲染（选项与它的文字常成对嵌在行里）。
        let mut radios = BTreeMap::new();
        for (index, item) in items.iter().enumerate() {
            let item_key = item.span.start;
            let value = literal(item, "value").unwrap_or_default().to_owned();
            let is_selected = selected == Some(index);
            let on_select =
                (!(disabled || flag(item, "disabled"))).then_some(Action::Radio { key, index });
            self.targets.push(Control {
                key: item_key,
                label: value,
                parent: Some(key),
                target: Target::Button {
                    action: on_select.clone(),
                    expanded: None,
                    selected: Some(is_selected),
                },
            });
            let (session, instance) = (self.session, self.instance);
            let message = on_select.map(|action| NodeDesktopMsg::Widget { session, instance, action });
            radios.insert(item_key, (is_selected, message));
        }
        let views = self.radiogroup_views(&el.items, &radios);
        View::col().spacing(4).children(views).build()
    }

    /// 单选组的渲染：`radioitem` 换成单选控件，含单选项的容器按行/列摆，其余照常渲染。
    fn radiogroup_views(
        &mut self,
        items: &[ComponentViewItem],
        radios: &BTreeMap<usize, (bool, Option<NodeDesktopMsg>)>,
    ) -> Vec<WidgetView> {
        fn has_radio(items: &[ComponentViewItem]) -> bool {
            items.iter().any(|item| match item {
                ComponentViewItem::Element(element) => {
                    element.tag == "radioitem" || has_radio(&element.items)
                }
                _ => false,
            })
        }
        let mut out = Vec::new();
        let mut run: Vec<ComponentViewItem> = Vec::new();
        for item in items {
            match item {
                ComponentViewItem::Element(element) if element.tag == "radioitem" => {
                    if !run.is_empty() {
                        out.extend(self.items(&run));
                        run.clear();
                    }
                    let (is_selected, message) = radios.get(&element.span.start).cloned().unwrap_or_default();
                    out.push(View::Radio {
                        label: String::new(),
                        is_selected,
                        on_select: message,
                        style: None,
                    });
                }
                ComponentViewItem::Element(element) if has_radio(&element.items) => {
                    if !run.is_empty() {
                        out.extend(self.items(&run));
                        run.clear();
                    }
                    let inner = self.radiogroup_views(&element.items, radios);
                    let style = Style::parse(&style(element)).unwrap_or_default();
                    out.push(if element.tag == "row" {
                        View::row().spacing(8).with_style(style).children(inner).build()
                    } else {
                        View::col().spacing(8).with_style(style).children(inner).build()
                    });
                }
                other => run.push(other.clone()),
            }
        }
        if !run.is_empty() {
            out.extend(self.items(&run));
        }
        out
    }

    fn togglegroup(&mut self, el: &ComponentViewElement, key: usize, classes: &str) -> WidgetView {
        let mut items = Vec::new();
        Self::collect_tag(&el.items, "togglegroup-item", &mut items);
        let multiple = literal(el, "type") == Some("multiple");
        // 初始 `value:` 字面量决定先按下哪一项（只在还没写过状态时生效）。
        let initial = literal(el, "value").and_then(|value| {
            items
                .iter()
                .position(|item| literal(item, "value") == Some(value))
        });
        let mut views = Vec::new();
        for (index, item) in items.into_iter().enumerate() {
            let item_key = item.span.start;
            let pressed = self
                .state
                .expanded
                .get(&key)
                .map(|items| items.contains(&index))
                .unwrap_or_else(|| initial == Some(index));
            // 单选模式再按已按下的一项保持按下（不允许取消到空）：动作仍是“按下”，
            // 这样它不会因为无动作而被画成禁用。
            let action = if pressed && !multiple {
                Some(Action::ToggleGroup { key, item: index, pressed: true, multiple })
            } else {
                Some(Action::ToggleGroup { key, item: index, pressed: !pressed, multiple })
            };
            let label = self.label(item);
            self.targets.push(Control {
                key: item_key,
                label: label.clone(),
                parent: Some(key),
                target: Target::Button {
                    action: action.clone(),
                    expanded: None,
                    selected: Some(pressed),
                },
            });
            let text = if pressed { format!("[{label}]") } else { label };
            views.push(self.button_view(item_key, text, classes, action));
        }
        View::row().spacing(4).children(views).build()
    }

    pub(super) fn display(&self, expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::StrLit(value) => Some(value.clone()),
            ExprKind::IntLit(value) => Some(value.to_string()),
            ExprKind::BoolLit(value) => Some(value.to_string()),
            ExprKind::TypedLit { ty, bits } => match ty {
                TypeWord::Float => Some(f32::from_bits(*bits as u32).to_string()),
                TypeWord::Double | TypeWord::F64 => Some(f64::from_bits(*bits).to_string()),
                _ => Some((*bits as i64).to_string()),
            },
            _ => self_field(expr)
                .and_then(|field| self.values.iter().find(|(name, _)| name == field))
                .map(|(_, value)| state_display(value)),
        }
    }

    pub(super) fn number(&self, el: &ComponentViewElement, prop: &str, default: f32) -> f32 {
        expression(el, prop)
            .and_then(|expr| self.display(expr))
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(default)
    }

    fn append_conditional_classes(
        &self,
        el: &ComponentViewElement,
        classes: &mut String,
    ) -> Result<(), String> {
        for item in &el.items {
            if let ace_core::source::age_component::ComponentViewItem::Entry(entry) = item {
                if matches!(entry.key.as_str(), "style" | "class") {
                    if let ace_core::source::age_component::ComponentEntryValue::If {
                        cond,
                        then_value,
                        else_value,
                        ..
                    } = &entry.value
                    {
                        let chosen = if super::eval_view_cond(cond, self.values)? {
                            then_value
                        } else {
                            else_value
                        };
                        if let ExprKind::StrLit(value) = &chosen.kind {
                            if !classes.is_empty() {
                                classes.push(' ');
                            }
                            classes.push_str(value);
                        }
                    }
                }
            }
        }
        for part in conditional_classes(el) {
            let value = match part {
                ComponentClassPart::Value(value) => value,
                ComponentClassPart::If { cond, then_value, else_value } => {
                    if super::eval_view_cond(cond, self.values)? {
                        then_value
                    } else {
                        else_value
                    }
                }
            };
            let ExprKind::StrLit(value) = &value.kind else {
                return Err("ace.desktop.style: class list item is not text".into());
            };
            classes.push(' ');
            classes.push_str(value);
        }
        Ok(())
    }

    fn items(&mut self, items: &[ComponentViewItem]) -> Vec<WidgetView> {
        let mut out = Vec::new();
        for item in items {
            match item {
                ComponentViewItem::Text(leaf) => {
                    let text = self
                        .texts
                        .next()
                        .cloned()
                        .or_else(|| self.display(&leaf.expr))
                        .unwrap_or_default();
                    out.push(View::text(text));
                }
                ComponentViewItem::Cond(cond) => {
                    match super::eval_view_cond(&cond.cond, self.values) {
                        Ok(true) => {
                            out.extend(self.items(&cond.then_items));
                            self.skip_text_leaves(&cond.else_items);
                        }
                        Ok(false) => {
                            self.skip_text_leaves(&cond.then_items);
                            out.extend(self.items(&cond.else_items));
                        }
                        Err(err) => {
                            // 条件求值失败时两个分支都不渲染，但都要消费各自的文本叶，
                            // 否则其后的文字错位（PLAN-131）。
                            self.skip_text_leaves(&cond.then_items);
                            self.skip_text_leaves(&cond.else_items);
                            out.push(View::text(err));
                        }
                    }
                }
                ComponentViewItem::Element(el) => {
                    let mut classes = style(el);
                    // PLAN-132：未写 style/class 的标签取共用默认表（与 Vue 产品
                    // 输出同一来源）；显式样式在后，照常覆盖。
                    if classes.is_empty() {
                        if let Some(default) = plan132_default_classes(el) {
                            classes = default;
                        }
                    }
                    if let Err(error) = self.append_conditional_classes(el, &mut classes) {
                        self.skip_text_leaves(std::slice::from_ref(item));
                        out.push(View::text(error));
                        continue;
                    }
                    let parsed = native_style(&classes);
                    let hidden = parsed.is_hidden();
                    let first_target = self.targets.len();
                    let view = self.element(el, &classes, parsed);
                    if hidden {
                        // Keep the AV text cursor aligned with the checked view tree.
                        self.targets.truncate(first_target);
                    } else if let Some(id_tag) = literal(el, "key")
                        .or_else(|| literal(el, "id"))
                        .filter(|v| !v.is_empty())
                    {
                        out.push(view.with_selection_instance(
                            View::<NodeDesktopMsg>::selection_instance_hash(id_tag),
                        ));
                    } else {
                        out.push(view);
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn element(&mut self, el: &ComponentViewElement, classes: &str, parsed: Style) -> WidgetView {
        let key = el.span.start;
        if let Some(view) = self.render_navigation_menu(el, &parsed) {
            return view;
        }
        if let Some(view) = self.render_panel(el).or_else(|| self.panel_close_button(el, classes)) {
            return view;
        }
        match el.tag.as_str() {
            "input" => self.input_control(el, key, parsed, false),
            "textarea" => self.input_control(el, key, parsed, true),
            "icon" => self.native_icon(el, parsed),
            "avatar" if literal(el, "src").is_some() => self.native_image(
                el,
                native_style(&format!("rounded-full w-10 h-10 {classes}")),
            ),
            "divider" | "separator" | "sep" => {
                let vertical = literal(el, "direction").or_else(|| literal(el, "orientation"))
                    == Some("vertical");
                let line = if vertical { "w-px h-6" } else { "w-full h-px" };
                let separator = View::container(View::empty())
                    .with_style(native_style(&format!("{line} bg-border {classes}")))
                    .build();
                if let Some(label) = literal(el, "label") {
                    View::col().child(View::text(label)).child(separator).build()
                } else {
                    separator
                }
            }
            "native_button" => {
                let label = self.label(el);
                let action = (!flag(el, "disabled")).then_some(Action::Focus(key));
                self.button(key, label, classes, action, None, None)
            }
            "select" => self.select_control(el, key, parsed),
            // PLAN-131 P4：日历——静态月网格（展示级）。
            "calendar" => {
                let mut grid = View::grid().cols(7).spacing(4);
                for name in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
                    grid = grid.child(View::text_styled(name, "text-xs text-slate-500"));
                }
                for day in 1..=30 {
                    grid = grid.child(View::text(day.to_string()));
                }
                View::col()
                    .spacing(6)
                    .child(View::text_styled("November 2026", "font-semibold"))
                    .child(grid.build())
                    .build()
            }
            // PLAN-131 P7：标签页——触发器切换面板。
            "tabs" => self.tabs(el, key),
            // PLAN-131 P1：静态展示族（只画出来，不派发）。
            "badge" => {
                let label = self.label(el);
                View::container(View::text(label))
                    .with_style(native_style(&format!("rounded-full border px-2.5 py-0.5 text-xs {classes}")))
                    .build()
            }
            "alert" | "card" => View::container(View::col().spacing(8).children(self.items(&el.items)).build())
                .padding(if el.tag == "card" { 16 } else { 12 })
                .with_style(native_style(&format!("rounded-lg border bg-card {classes}")))
                .build(),
            "skeleton" => View::container(View::empty())
                .with_style(native_style(&format!("h-5 w-48 rounded-md bg-slate-200 {classes}")))
                .build(),
            "avatar-fallback" => {
                let label = self.label(el);
                View::container(View::text(label)).center_x().center_y()
                    .with_style(native_style("rounded-full w-10 h-10 bg-slate-200 text-sm"))
                    .build()
            }
            "card-header" | "card-content" | "card-footer" | "alert-title" | "alert-description" => {
                View::col().spacing(6).children(self.items(&el.items)).build()
            }
            "card-title" => View::text_styled(self.label(el), "font-semibold"),
            "card-description" => View::text_styled(self.label(el), "text-sm text-slate-500"),
            "breadcrumb" | "breadcrumb-list" => View::row().spacing(6).children(self.items(&el.items)).build(),
            "breadcrumb-item" => View::row().spacing(6).children(self.items(&el.items)).build(),
            "aspect-ratio" => View::container(View::col().children(self.items(&el.items)).build())
                .with_style(native_style(&format!("relative w-full overflow-hidden {classes}")))
                .build(),
            "image" | "imagesurface" | "image-surface" | "image_surface" => self.native_image(el, parsed),
            "autodown_editor" | "autodown-editor" | "code_editor" | "code-editor" => {
                self.native_editor(el, parsed)
            }
            "workspace_preview" | "workspace-preview" => View::WorkspacePreview {
                ws: literal(el, "ws").unwrap_or_default().into(),
                fallback_icon: literal(el, "fallback").unwrap_or("app-window").into(),
                style: Some(parsed),
            },
            "remote-frame" => View::RemoteFrame {
                url: literal(el, "url").unwrap_or_default().into(),
                style: Some(parsed),
            },
            "accordion" => self.accordion(el, key),
            "svg" => self.svg(el),
            "video" => self.video(el, parsed),
            "mouse-area" | "mouse_area" => self.mouse_area(el),
            "link" | "sidebar_menu_button" | "sidebar_menu_sub_button" | "nav-item"
                if self.state.button_targets.contains_key(&key) =>
            {
                let target = self.state.button_targets[&key];
                let children = self.label(el);
                let label = literal(el, "text").or_else(|| literal(el, "label"))
                    .or_else(|| (!children.is_empty()).then_some(children.as_str()))
                    .or_else(|| literal(el, "to")).or_else(|| literal(el, "href"))
                    .unwrap_or_default().to_owned();
                self.button(key, label, classes, Some(Action::DispatchButton(target)), None, None)
            }
            "button" if self.state.button_targets.contains_key(&key) => {
                let target = self.state.button_targets[&key];
                let label = el.label.as_ref().or_else(|| expression(el, "text"))
                    .and_then(|label| self.display(label)).unwrap_or_default();
                self.button(key, label, classes, Some(Action::DispatchButton(target)), None, None)
            }
            "carousel" => self.carousel(el),
            "collapsible" => self.collapsible(el, key),
            "pagination" => self.pagination(el, key),
            "progress" => {
                let max = self.number(el, "max", 100.0).max(f32::EPSILON);
                let value = self.number(el, "value", 0.0).clamp(0.0, max);
                let on_seek = match self.progress_seek(el) {
                    Ok(handler) => handler,
                    Err(err) => return View::text(err),
                };
                self.targets.push(Control {
                    key,
                    label: "Progress".into(),
                    parent: None,
                    target: Target::Progress { max, value },
                });
                View::col()
                    .spacing(5)
                    .children(self.items(&el.items))
                    .child(View::ProgressBar {
                        progress: value / max,
                        style: Some(parsed),
                        on_seek,
                    })
                    .child(View::text(format!("{value} / {max}")))
                    .build()
            }
            // PLAN-131 P2：开关族——checkbox / switch / toggle 单值，radiogroup 单选组，
            // togglegroup 单/多选组。状态进 `widget_state.checks` / `widget_state.radios`
            // / `widget_state.expanded`，每个可操作项都注册脚本可派发 target。
            "checkbox" => self.toggle_control(el, key, classes, false),
            "switch" => self.toggle_control(el, key, classes, true),
            "toggle" => self.toggle_control(el, key, classes, false),
            "dialog" | "alert-dialog" | "sheet" | "drawer" | "popover" | "hover-card" | "hovercard"
            | "tooltip" | "dropdown-menu" | "context-menu" => {
                // 页面写 `hovercard`，子标签却是 `hover-card-*`
                let tag = if el.tag == "hovercard" { "hover-card".to_owned() } else { el.tag.clone() };
                self.overlay(el, key, &format!("{tag}-trigger"), &format!("{tag}-content"))
            }
            "radiogroup" => self.radiogroup(el, key),
            "togglegroup" => self.togglegroup(el, key, classes),
            "slider" => {
                let min = self.number(el, "min", 0.0);
                let max = self.number(el, "max", 100.0).max(min);
                let step = self.number(el, "step", 1.0).max(f32::EPSILON);
                let value = self
                    .state
                    .slider
                    .get(&key)
                    .copied()
                    .unwrap_or_else(|| self.number(el, "value", min))
                    .clamp(min, max);
                self.targets.push(Control {
                    key,
                    label: "Slider".into(),
                    parent: None,
                    target: Target::Slider {
                        min,
                        max,
                        step,
                        value,
                    },
                });
                let (session, instance) = (self.session, self.instance);
                let slider = View::slider(min..=max, value)
                    .step(step)
                    .with_style(parsed)
                    .on_change(move |value| NodeDesktopMsg::Widget {
                        session,
                        instance,
                        action: Action::Slide { key, value },
                    })
                    .build();
                let slider = if self.state.focus == Some(key) {
                    View::container(slider)
                        .style("border-2 border-blue-700")
                        .build()
                } else {
                    slider
                };
                View::col()
                    .spacing(5)
                    .child(slider)
                    .child(View::text(format!("{value}")))
                    .build()
            }
            "text" => View::Text {
                content: self.text(el).unwrap_or_default(),
                style: Some(parsed),
                selectable: optional_flag(el, "selectable").unwrap_or(true),
            },
            "button" => self.button_with_children(el, key, classes, None, None, None),
            "square" => {
                let mut children = self.items(&el.items);
                if children.is_empty() {
                    if let Some(text) = literal(el, "text") {
                        children.push(View::text(text));
                    }
                }
                View::container(View::col().children(children).build())
                    .center_x()
                    .center_y()
                    .with_style(Style::parse(&square_style(el)).unwrap_or_default())
                    .build()
            }
            "center" => {
                let mut children = self.items(&el.items);
                let child = match children.as_mut_slice() {
                    [] => View::empty(),
                    [_] => children.remove(0),
                    _ => View::col().style("items-center").children(children).build(),
                };
                View::container(child)
                    .center_x()
                    .center_y()
                    .with_style(native_style(&format!("w-full h-full {classes}")))
                    .build()
            }
            "spacer" => {
                let style = match expression(el, "size").and_then(|expr| self.display(expr))
                    .and_then(|value| value.parse::<u16>().ok())
                {
                    Some(size) => native_style(&format!("w-[{size}px] h-[{size}px] {classes}")),
                    None if classes.is_empty() => native_style("flex-1"),
                    None => parsed,
                };
                View::container(View::empty()).with_style(style).build()
            }
            // PLAN-132：表格单元格是带内边距与下分隔线的容器（文本元素不支持
            // 内边距/边框类），表头取 muted 底。
            "th" | "td" => {
                let text = self.text(el).unwrap_or_default();
                let text_style = Style::parse("text-sm text-foreground").ok();
                View::container(View::Text {
                    content: text,
                    style: text_style,
                    selectable: optional_flag(el, "selectable").unwrap_or(true),
                })
                    .with_style(parsed)
                    .build()
            }
            // PLAN-136（AC-01）：PLAN-132 r4 列为计划外的缺项标签的组件面分支——
            // 外观取共用默认表（已解析进 `parsed`/`classes`），这里只决定发成
            // 什么控件；带 authored onclick 的 `a` 落到下方的派发按钮臂。
            "radio" => View::Radio {
                label: self.label(el),
                is_selected: flag(el, "checked"),
                on_select: self
                    .state
                    .button_targets
                    .get(&key)
                    .map(|target| self.action(Action::DispatchButton(*target))),
                style: Some(parsed),
            },
            "a" if !self.state.button_targets.contains_key(&key) => {
                let text = self.label(el);
                View::text_styled(text, classes)
                    .with_selectable(optional_flag(el, "selectable").unwrap_or(true))
            }
            "ul" | "ol" => {
                // 默认行带 `list-disc` 时在 `li` 与文本叶前画圆点。
                let disc = parsed.classes.iter().any(|class| *class == StyleClass::ListDisc);
                let mut items = Vec::new();
                for item in &el.items {
                    match item {
                        ComponentViewItem::Text(leaf) if disc => {
                            let text = self
                                .texts
                                .next()
                                .cloned()
                                .or_else(|| self.display(&leaf.expr))
                                .unwrap_or_default();
                            items.push(View::text(format!("• {text}")));
                        }
                        ComponentViewItem::Element(child) if child.tag == "li" && disc => {
                            let inner = self.items(std::slice::from_ref(item));
                            items.push(View::row().spacing(4).child(View::text("•")).children(inner).build());
                        }
                        other => items.extend(self.items(std::slice::from_ref(other))),
                    }
                }
                View::col().with_style(parsed).children(items).build()
            }
            "codeblock" => {
                // PLAN-132：代码块是带圆角边框与 muted 底的容器（共用默认值）；
                // 写了 `lang` 时带一行头部（语言标签 + Copy），与 Vue 通道和旧版参考一致。
                let text = literal(el, "code").unwrap_or_default();
                let body = View::text_styled(text, "text-sm font-mono text-foreground");
                let block = match literal(el, "lang") {
                    Some(lang) if !lang.is_empty() => {
                        let copy = View::Button {
                            label: "Copy".to_owned(),
                            onclick: NodeDesktopMsg::BridgeTick,
                            style: Style::parse("text-xs text-muted-foreground rounded-sm px-1").ok(),
                            on_right_click: None,
                            content: None,
                            disabled: false,
                            keyboard: None,
                        };
                        let header = View::row()
                            .style("justify-between items-center border-b border-border pb-2")
                            .child(View::text_styled(lang.to_owned(), "text-xs text-muted-foreground"))
                            .child(copy)
                            .build();
                        View::col().spacing(8).child(header).child(body).build()
                    }
                    _ => body,
                };
                View::container(block).with_style(parsed).build()
            }
            _ if self.state.button_targets.contains_key(&key) => {
                // PLAN-131 P4：带 authored onclick 的任意标签（如 command-item）按派发按钮渲染。
                let target = self.state.button_targets[&key];
                self.button_with_children(el, key, classes, Some(Action::DispatchButton(target)), None, None)
            }
            _ => {
                let mut children = self.items(&el.items);
                let label = el.label.as_ref().or_else(|| expression(el, "text"));
                if let Some(label) = label.and_then(|expr| self.display(expr)) {
                    // PLAN-132：标题/正文的字号字重前景取共用默认表；容器已带同一
                    // 类串（间距在外层），文字这里只取排版部分。
                    let label_view = if matches!(
                        el.tag.as_str(),
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "text" | "label" | "span"
                    ) && !classes.is_empty()
                    {
                        View::text_styled(label, classes)
                    } else {
                        let heading = match auto_ui_compiler::style::base_defaults::tag_default(&el.tag) {
                            Some(_) if matches!(el.tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "text" | "label") => "",
                            _ => "text-foreground",
                        };
                        if heading.is_empty() { View::text(label) } else { View::text_styled(label, heading) }
                    };
                    let label_view = if let Some(selectable) = optional_flag(el, "selectable") {
                        label_view.with_selectable(selectable)
                    } else {
                        label_view
                    };
                    children.insert(0, label_view);
                }
                if optional_flag(el, "selectable") == Some(false) {
                    children = children
                        .into_iter()
                        .map(|child| child.with_selectable(false))
                        .collect();
                }
                if let Some(axes) = scroll_axes(el, classes) {
                    let inner = if axes == ScrollAxes::X {
                        View::row().spacing(8)
                    } else {
                        View::col().spacing(8)
                    };
                    let (session, instance) = (self.session, self.instance);
                    return View::scrollable(inner.children(children).build())
                        .axes(axes)
                        .with_style(parsed)
                        .on_scroll(move |metrics| NodeDesktopMsg::Widget {
                            session,
                            instance,
                            action: Action::Scroll { key, metrics },
                        })
                        .build();
                }
                let mut floats = Vec::new();
                let children = children
                    .into_iter()
                    .filter_map(|child| match extract_absolute_position(&child) {
                        Some(position) => {
                            floats.push((child, position));
                            None
                        }
                        None => Some(child),
                    })
                    .collect::<Vec<_>>();
                let styled_cols = parsed.classes.iter().rev().find_map(|class| match class {
                    StyleClass::GridCols(cols) => Some(usize::from(*cols).max(1)),
                    _ => None,
                });
                if el.tag == "grid" || styled_cols.is_some() {
                    let cols = styled_cols.unwrap_or_else(|| {
                        let columns = self.number(el, "columns", 1.0);
                        self.number(el, "cols", columns).clamp(1.0, u16::MAX as f32) as usize
                    });
                    let gap = parsed
                        .classes
                        .iter()
                        .rev()
                        .find_map(|class| match class {
                            StyleClass::Gap(size) => Some(size.to_pixels()),
                            _ => None,
                        })
                        .unwrap_or_else(|| self.number(el, "gap", 0.0) as u16);
                    let grid = View::grid()
                        .cols(cols)
                        .spacing(gap)
                        .with_style(parsed)
                        .children(children)
                        .build();
                    return fold_floats(grid, floats);
                }
                let is_row = match rederive_layout(Some(&parsed)) {
                    Some(RederivedLayout::Row) => true,
                    Some(RederivedLayout::Column) => false,
                    _ => matches!(el.tag.as_str(), "row" | "tr" | "table-row"),
                };
                // PLAN-132：行/列默认间距 16（共用表的 `gap-4`；Iced 渲染器不消费
                // Gap 类，显式写入 spacing）。显式 gap-* 照旧生效，否则保持 8。
                let spacing = auto_ui_compiler::style::base_defaults::gap_px(classes).map(|v| v as u16).unwrap_or(if style(el).is_empty() { 16 } else { 8 });
                let base = if is_row {
                    View::row()
                        .spacing(spacing)
                        .with_style(parsed)
                        .children(children)
                        .build()
                } else if el.tag == "preview-card" {
                    // PLAN-132：对齐/伸展类落在内层列（示例区双向居中），外层
                    // 容器承载边框、底色与内边距。
                    let mut inner_style = parsed.clone();
                    inner_style.classes.retain(|class| {
                        matches!(class,
                            StyleClass::Flex | StyleClass::FlexCol | StyleClass::FlexRow
                            | StyleClass::ItemsCenter | StyleClass::JustifyCenter
                            | StyleClass::MinHeight(_) | StyleClass::Gap(_))
                    });
                    // 以触发器为锚的浮层（sheet/dialog）其锚部件占满整行：把锚本身换成
                    // 一行居中容器，触发器就落在预览区中央（旧版参考：Open 居中）。
                    let children = children.into_iter().map(|child| match child {
                        View::Popover {
                            anchor: crate::ui::view::PopoverAnchor::Widget(anchor),
                            content,
                            placement,
                            open,
                            on_dismiss,
                        } => View::Popover {
                            anchor: crate::ui::view::PopoverAnchor::Widget(Box::new(
                                View::row().style("justify-center").child(*anchor).build(),
                            )),
                            content,
                            placement,
                            open,
                            on_dismiss,
                        },
                        other => other,
                    }).collect::<Vec<_>>();
                    let inner = View::col().spacing(8).children(children);
                    let inner = if inner_style.classes.is_empty() { inner.build() } else { inner.with_style(inner_style).build() };
                    View::container(inner).with_style(parsed).build()
                } else {
                    View::col()
                        .spacing(spacing)
                        .with_style(parsed)
                        .children(children)
                        .build()
                };
                fold_floats(base, floats)
            }
        }
    }

    fn text(&mut self, element: &ComponentViewElement) -> Option<String> {
        match &element.label {
            Some(label) => self.texts.next().cloned().or_else(|| self.display(label)),
            None => expression(element, "text").and_then(|value| self.display(value)),
        }
    }

    fn label(&mut self, element: &ComponentViewElement) -> String {
        let mut parts = Vec::new();
        if let Some(value) = element.label.as_ref().and_then(|expr| self.display(expr)) {
            parts.push(value);
        }
        for item in &element.items {
            match item {
                ComponentViewItem::Text(leaf) => {
                    if let Some(value) = self
                        .texts
                        .next()
                        .cloned()
                        .or_else(|| self.display(&leaf.expr))
                    {
                        parts.push(value);
                    }
                }
                ComponentViewItem::Element(text) if text.tag == "text" => {
                    if let Some(value) = self.text(text) {
                        parts.push(value);
                    }
                }
                _ => {}
            }
        }
        if parts.is_empty() {
            // PLAN-131：`button (text: "…")`、`label (text: "…")`、菜单项等都靠 `text:` 字面量。
            if let Some(text) = literal(element, "text") {
                parts.push(text.to_owned());
            }
        }
        // PLAN-131：`label()` 取标签而不渲染子节点，所以它必须把整棵子树的文本叶
        // 都消费掉（直接叶与 `text` 子项已在上面消费，这里补上更深的嵌套）。
        for item in &element.items {
            if let ComponentViewItem::Element(nested) = item {
                if !matches!(nested.tag.as_str(), "text" | "input") {
                    self.skip_text_leaves(&nested.items);
                }
            }
        }
        parts.join(" ")
    }

    fn accordion(&mut self, el: &ComponentViewElement, key: usize) -> WidgetView {
        let multiple = literal(el, "type") == Some("multiple");
        let collapsible = flag(el, "collapsible");
        let selected = self.state.expanded.get(&key);
        let items = element_children(el)
            .filter(|item| item.tag == "accordion-item")
            .enumerate()
            .map(|(index, item)| {
                let open = selected.is_some_and(|items| items.contains(&index));
                let panel_targets = self.targets.len();
                let mut title = String::new();
                let mut panels = Vec::new();
                for child in element_children(item) {
                    match child.tag.as_str() {
                        "accordion-trigger" => title = self.label(child),
                        "accordion-content" => panels.extend(self.items(&child.items)),
                        _ => {}
                    }
                }
                if !open {
                    self.targets.truncate(panel_targets);
                }
                let key_for_header = item.span.start;
                self.targets.insert(
                    panel_targets,
                    Control {
                        key: key_for_header,
                        label: title.clone(),
                        parent: None,
                        target: Target::Button {
                            action: Some(Action::Accordion {
                                key,
                                item: index,
                                open: !open,
                                multiple,
                                collapsible,
                            }),
                            expanded: Some(open),
                            selected: None,
                        },
                    },
                );
                if self.state.focus == Some(key_for_header) {
                    title.insert_str(0, "› ");
                }
                AccordionItem::new(title)
                    .with_icon(if open { '▾' } else { '▸' })
                    .with_children(panels)
                    .with_expanded(open)
            })
            .collect();
        let (session, instance) = (self.session, self.instance);
        View::accordion()
            .allow_multiple(multiple)
            .items(items)
            .on_toggle(move |item, open| NodeDesktopMsg::Widget {
                session,
                instance,
                action: Action::Accordion {
                    key,
                    item,
                    open,
                    multiple,
                    collapsible,
                },
            })
            .build()
    }

    fn collapsible(&mut self, el: &ComponentViewElement, key: usize) -> WidgetView {
        let field = expression(el, "open").and_then(self_field);
        // PLAN-131：绑定的模型字段有实时值时以它为准（触发器派发 authored 处理器）。
        let open = self
            .bound_bool(el, "open")
            .or_else(|| field.and_then(|name| self.state.bindings.get(name)).copied())
            .or_else(|| self.state.disclosure.get(&key).copied())
            .unwrap_or_else(|| flag(el, "open"));
        // PLAN-131 P7：触发器与内容可能嵌在分组容器里（如 sidebar 的 sidebar_group），递归找；
        // 容器里其余的子项（分组标签等）照常渲染，不丢也不漏消费。
        let mut triggers = Vec::new();
        let mut contents = Vec::new();
        let mut others: Vec<ComponentViewItem> = Vec::new();
        Self::collapsible_parts(&el.items, &mut triggers, &mut contents, &mut others);
        let mut view = View::col().spacing(8).children(self.items(&others));
        for child in triggers.iter().chain(contents.iter()) {
            match child.tag.as_str() {
                "collapsible-trigger" => {
                    let label = self.label(child);
                    let action = match self.state.button_targets.get(&child.span.start) {
                        Some(target) => Some(Action::DispatchButton(*target)),
                        None => (!flag(el, "disabled")).then(|| Action::Collapsible {
                            key,
                            field: field.map(str::to_owned),
                            open: !open,
                        }),
                    };
                    view = view.child(self.button(
                        child.span.start,
                        label,
                        &format!("{} bg-slate-100 text-slate-900 rounded-md", style(child)),
                        action,
                        Some(open),
                        None,
                    ));
                }
                "collapsible-content" => {
                    let panel_targets = self.targets.len();
                    let panel = self.items(&child.items);
                    if open {
                        view = view.children(panel);
                    } else {
                        self.targets.truncate(panel_targets);
                    }
                }
                _ => {}
            }
        }
        view.build()
    }

    /// 拆出折叠部件：触发器、内容，以及容器里不属于这两者的子项。
    fn collapsible_parts<'a>(
        items: &'a [ComponentViewItem],
        triggers: &mut Vec<&'a ComponentViewElement>,
        contents: &mut Vec<&'a ComponentViewElement>,
        others: &mut Vec<ComponentViewItem>,
    ) {
        fn has_parts(items: &[ComponentViewItem]) -> bool {
            items.iter().any(|item| match item {
                ComponentViewItem::Element(element) => {
                    matches!(element.tag.as_str(), "collapsible-trigger" | "collapsible-content")
                        || has_parts(&element.items)
                }
                _ => false,
            })
        }
        for item in items {
            match item {
                ComponentViewItem::Element(element) => match element.tag.as_str() {
                    "collapsible-trigger" => triggers.push(element),
                    "collapsible-content" => contents.push(element),
                    _ if has_parts(&element.items) => {
                        Self::collapsible_parts(&element.items, triggers, contents, others)
                    }
                    _ => others.push(item.clone()),
                },
                _ => others.push(item.clone()),
            }
        }
    }

    fn pagination(&mut self, el: &ComponentViewElement, key: usize) -> WidgetView {
        let total = self.number(el, "total", 0.0).max(0.0);
        let per_page = self.number(el, "per_page", 10.0).max(1.0);
        let last = (total / per_page).ceil().max(1.0) as u32;
        let page = self
            .state
            .pages
            .get(&key)
            .copied()
            .unwrap_or_else(|| self.number(el, "page", 1.0) as u32)
            .clamp(1, last);
        let mut row = View::row().spacing(8);
        for list in element_children(el).filter(|child| child.tag == "pagination-list") {
            for child in element_children(list) {
                let (label, target, selected) = match child.tag.as_str() {
                    "pagination-previous" => {
                        ("Previous".to_owned(), (page > 1).then(|| page - 1), false)
                    }
                    "pagination-next" => {
                        ("Next".to_owned(), (page < last).then(|| page + 1), false)
                    }
                    "pagination-item" => {
                        let value = (self.number(child, "value", 0.0) as u32).clamp(1, last);
                        (self.label(child), Some(value), page == value)
                    }
                    "pagination-ellipsis" => {
                        row = row.child(View::text("…"));
                        continue;
                    }
                    _ => continue,
                };
                let classes = if selected {
                    "font-bold bg-blue-600 text-white rounded-md"
                } else {
                    "bg-slate-100 text-slate-900 rounded-md"
                };
                row = row.child(self.button(
                    child.span.start,
                    label,
                    classes,
                    target.map(|page| Action::Page { key, page }),
                    None,
                    (child.tag == "pagination-item").then_some(selected),
                ));
            }
        }
        View::col()
            .spacing(5)
            .child(row.build())
            .child(View::text(format!("Page {page} / {last}")))
            .build()
    }
}

fn native_style(classes: &str) -> Style {
    let normalized = classes
        .split_whitespace()
        .map(|class| {
            let fixed_rem_width = class
                .strip_prefix("w-[")
                .and_then(|width| width.strip_suffix("rem]"))
                .and_then(|width| width.parse::<f32>().ok())
                .filter(|width| width.is_finite() && *width > 0.0);
            match fixed_rem_width {
                Some(width) => format!("w-[{}px]", width * 16.0),
                None => class.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut style = Style::parse(&normalized).unwrap_or_default();
    if !style
        .classes
        .iter()
        .any(|class| matches!(class, StyleClass::MinWidth(_) | StyleClass::MinHeight(_)))
    {
        return style;
    }
    let dimensions = IcedStyle::from_style(&style);
    if let Some(width) = fixed_minimum(dimensions.width.as_ref(), dimensions.min_width) {
        style.classes.push(StyleClass::Width(width));
    }
    if let Some(height) = fixed_minimum(dimensions.height.as_ref(), dimensions.min_height) {
        style.classes.push(StyleClass::Height(height));
    }
    style
}

fn fixed_minimum(size: Option<&IcedSize>, minimum: Option<f32>) -> Option<SizeValue> {
    let minimum = minimum.filter(|value| *value > 0.0 && *value < 9999.0)?;
    match size {
        Some(IcedSize::Fixed(size)) if *size < minimum => Some(SizeValue::Pixels(minimum)),
        _ => None,
    }
}

fn scroll_axes(element: &ComponentViewElement, classes: &str) -> Option<ScrollAxes> {
    let mut axes = None;
    for class in classes.split_whitespace() {
        match class {
            "overflow-auto" => return Some(ScrollAxes::BOTH),
            "overflow-x-auto" => {
                axes = Some(if axes == Some(ScrollAxes::Y) {
                    ScrollAxes::BOTH
                } else {
                    ScrollAxes::X
                })
            }
            "overflow-y-auto" => {
                axes = Some(if axes == Some(ScrollAxes::X) {
                    ScrollAxes::BOTH
                } else {
                    ScrollAxes::Y
                })
            }
            _ => {}
        }
    }
    axes.or_else(|| (element.tag == "scroll").then_some(ScrollAxes::Y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ace_core::source::age_component::project_component_candidates;

    // An authored id adds a selection scope without changing layout (PLAN-293).
    fn scoped<'a>(view: &'a WidgetView, id: &str) -> &'a WidgetView {
        let View::SelectionScope { instance_id, child } = view else {
            panic!("expected selection scope for {id}");
        };
        assert_eq!(*instance_id, WidgetView::selection_instance_hash(id));
        child.as_ref()
    }

    fn preview_card<'a>(roots: &'a [WidgetView], id: &str) -> &'a [WidgetView] {
        let View::Container { child, .. } = scoped(&roots[0], id) else {
            panic!("expected preview card container");
        };
        let View::Column { children, .. } = child.as_ref() else {
            panic!("expected preview card contents");
        };
        children
    }

    /// PLAN-132（AC-03）：未写样式的按钮取共用预设；variant 与 size 生效，裸按钮
    /// 保持 chromeless；没有处理器的按钮不再被当作 disabled。
    #[test]
    fn plan132_button_takes_shared_variant_preset() {
        let source = r#"
widget Buttons {
    view {
        col {
            button (text: "Bare") {}
            button (text: "Default", variant: "default") {}
            button (text: "Primary", variant: "primary", size: "lg") {}
        }
    }
}
"#;
        let nodes = project_component_candidates(source).expect("buttons project");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected a column");
        };
        let View::Column { children, .. } = &children[0] else {
            panic!("expected the page column, got {:?}", children[0]);
        };
        let classes = |view: &WidgetView| match view {
            View::Button { style, disabled, .. } => {
                let style = style.as_ref().expect("button style");
                (*disabled, style.classes.iter().map(|c| format!("{c:?}")).collect::<Vec<String>>())
            }
            other => panic!("expected a button, got {other:?}"),
        };
        let (bare_disabled, bare) = classes(&children[0]);
        let (default_disabled, default) = classes(&children[1]);
        let (primary_disabled, primary) = classes(&children[2]);
        assert!(!bare_disabled && !default_disabled && !primary_disabled);
        assert!(bare.is_empty(), "bare button stays chromeless: {bare:?}");
        assert!(default.iter().any(|c| c.contains("Background")), "default: {default:?}");
        assert!(primary.iter().any(|c| c.contains("Height")), "primary takes the size preset: {primary:?}");
        assert!(primary.iter().any(|c| c.contains("PaddingLeft")) || primary.iter().any(|c| c.contains("Padding")), "{primary:?}");
    }

    #[test]
    fn native_layout_preview_projects_absolute_children_without_changing_flow() {
        let source = r#"
widget Layout {
    view {
        preview-card (id: "layout") {
            row (style: "relative w-full") {
                text "flow" {}
                button "close" { style: "absolute top-2 right-2 z-10" }
                col (style: "absolute inset-0") { text "still in flow" {} }
            }
        }
    }
}
"#;
        let nodes = project_component_candidates(source).expect("layout projects");
        let tree = &nodes[0].view.tree;
        assert!(contains_preview(tree));
        let state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected preview view");
        };
        let children = preview_card(&children, "layout");
        let View::Overlay { base, content, position } = &children[0] else {
            panic!("expected the close button to float");
        };
        assert!(position.top.is_some() && position.right.is_some());
        assert!(matches!(content.as_ref(), View::Button { label, .. } if label == "close"));
        assert!(matches!(base.as_ref(), View::Row { children, .. } if children.len() == 2));
    }

    #[test]
    fn native_layout_hidden_views_preserve_following_av_text() {
        let source = r#"
widget Layout {
    view {
        col {
            row (style: "hidden") { text "Hidden" {} }
            text "Visible" {}
        }
    }
}
"#;
        let nodes = project_component_candidates(source).expect("layout projects");
        let texts = vec!["AV hidden".into(), "AV visible".into()];
        let state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(1, 0, &nodes[0].view.tree, &texts, &[], &state)
        else {
            panic!("expected frame");
        };
        let View::Column { children, .. } = &children[0] else {
            panic!("expected authored column");
        };
        assert!(matches!(&children[..], [View::Text { content, .. }] if content == "AV visible"));
    }

    #[test]
    fn empty_text_keeps_the_following_av_observation() {
        use crate::ui::ace_node_desktop::{mark_leaf_visibility, project_view_shape, ViewShape};

        let source = r#"widget Preview {
    view {
        row {
            text (selectable: true) {}
            text "Following" {}
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked text view");
        let tree = &nodes[0].view.tree;
        let mut shape = ViewShape::default();
        project_view_shape(tree, &mut shape, false, &mut 0).unwrap();
        assert_eq!(shape.text_leaf_count, 1);
        let mut visible = Vec::new();
        mark_leaf_visibility(tree, &[], true, &mut visible).unwrap();
        assert_eq!(visible, [true]);

        let state = State::new(BTreeMap::new());
        let texts = ["AV observation".into()];
        let View::Column { children, .. } = view(1, 0, tree, &texts, &[], &state) else {
            panic!("expected a frame column");
        };
        let [View::Row { children, .. }] = children.as_slice() else {
            panic!("expected the authored row");
        };
        assert!(matches!(
            children.as_slice(),
            [
                View::Text { content: empty, selectable: true, .. },
                View::Text { content: following, .. },
            ] if empty.is_empty() && following == "AV observation"
        ));
    }

    #[test]
    fn progress_caption_preserves_following_av_text() {
        let source = r#"widget Preview {
    view {
        col {
            progress { text "Caption" {} }
            text "Sibling" {}
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked progress view");
        let state = State::new(BTreeMap::new());
        let texts = ["AV caption".into(), "AV sibling".into()];
        let view = view(1, 0, &nodes[0].view.tree, &texts, &[], &state);
        let rendered = format!("{view:?}");
        let caption = rendered.find("AV caption").expect("progress caption rendered");
        let sibling = rendered.find("AV sibling").expect("sibling text rendered");
        assert!(caption < sibling, "{rendered}");
    }

    #[test]
    fn native_select_keeps_the_authored_prompt_across_page_mounts() {
        let source = r#"widget Preview {
    view {
        select {
            select-trigger { select-value (placeholder: "Choose an option") {} }
            select-content { select-item (text: "Sample option", value: "sample") {} }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked select view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected a frame column");
        };
        let [View::Select {
            options,
            placeholder,
            selected_index,
            on_select,
            ..
        }] = children.as_slice() else {
            panic!("expected a select");
        };
        assert_eq!(placeholder.as_deref(), Some("Choose an option"));
        assert_eq!(*selected_index, None);
        assert_eq!(options, &["Sample option"]);
        let callback = on_select.as_ref().expect("enabled original select");
        let NodeDesktopMsg::Widget { session: 1, action, .. } = callback.call(0, "Sample option")
        else {
            panic!("expected a page-owned choice");
        };
        state.apply(action);
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected a frame column");
        };
        assert!(matches!(&children[0], View::Select { selected_index: Some(0), .. }));
        let state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(2, 0, tree, &[], &[], &state) else {
            panic!("expected a remounted frame");
        };
        assert!(matches!(
            &children[0],
            View::Select { placeholder: Some(prompt), selected_index: None, .. }
                if prompt == "Choose an option"
        ));
    }

    const WIDGETS: &str = r#"
widget Preview {
    model { var isOpen bool = false }
    view {
        preview-card (id: "example") {
            collapsible (open: .isOpen) {
                collapsible-trigger { text "Toggle" {} }
                collapsible-content { text "Open" {} }
            }
            slider (min: 2, max: 20, step: 3, value: 8) {}
            progress (value: 33) {}
        }
    }
}
"#;

    #[test]
    fn native_widget_keyboard_targets_the_bound_disclosure_and_bounded_slider() {
        let original = project_component_candidates(WIDGETS).expect("widget source");
        let tree = &original[0].view.tree;
        let mut state = State::new(initial_bools(&original[0].fields));
        assert!(contains_preview(tree));
        assert!(keyboard_action(tree, &[], &[], &state, "Enter").is_none());
        let mut press = |key| {
            let action = keyboard_action(tree, &[], &[], &state, key).expect(key);
            state.apply(action);
            state.evidence()
        };
        press("Tab");
        assert_eq!(press("Enter")["bindings"]["isOpen"], true);
        assert_eq!(press(" ")["bindings"]["isOpen"], false);
        press("Tab");
        for (key, value) in [
            ("ArrowRight", 11.0),
            ("End", 20.0),
            ("ArrowRight", 20.0),
            ("Home", 2.0),
            ("ArrowLeft", 2.0),
        ] {
            let result = press(key);
            assert_eq!(
                result["slider"]
                    .as_object()
                    .unwrap()
                    .values()
                    .next()
                    .unwrap()
                    .as_f64(),
                Some(value)
            );
        }
        press("Shift+Tab");
        assert_eq!(press("Enter")["bindings"]["isOpen"], true);
    }

    #[cfg(windows)]
    #[test]
    fn native_widget_accessibility_shares_live_values_and_rejects_closed_sessions() {
        use accesskit::{Action as Request, ActionData, ActionRequest, Role, TreeId};

        let original = project_component_candidates(WIDGETS).expect("widget source");
        let tree = &original[0].view.tree;
        let mut state = State::new(initial_bools(&original[0].fields));
        let snapshot = accessibility_tree(7, tree, &[], &[], &state);
        let (disclosure_id, disclosure) = &snapshot.nodes[0];
        let (slider_id, slider) = &snapshot.nodes[1];
        let (_, progress) = &snapshot.nodes[2];
        assert_eq!(disclosure.is_expanded(), Some(false));
        assert_eq!(slider.numeric_value(), Some(8.0));
        assert_eq!(progress.role(), Role::ProgressIndicator);
        assert_eq!(progress.numeric_value(), Some(33.0));
        assert_eq!(progress.max_numeric_value(), Some(100.0));

        let request = |action, target_node, data| ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data,
        };
        let expand = || request(Request::Expand, *disclosure_id, None);
        assert!(accessibility_action(8, tree, &[], &[], &state, expand()).is_none());
        state.apply(accessibility_action(7, tree, &[], &[], &state, expand()).unwrap());
        assert_eq!(state.evidence()["bindings"]["isOpen"], true);
        assert!(accessibility_action(7, tree, &[], &[], &state, expand()).is_none());

        let set = request(Request::SetValue, *slider_id, Some(ActionData::NumericValue(19.0)));
        state.apply(accessibility_action(7, tree, &[], &[], &state, set).unwrap());
        let updated = accessibility_tree(7, tree, &[], &[], &state);
        assert_eq!(updated.nodes[0].1.is_expanded(), Some(true));
        assert_eq!(updated.nodes[1].1.numeric_value(), Some(20.0));
    }

    #[cfg(windows)]
    #[test]
    fn native_widget_accessibility_marks_only_the_current_page() {
        use accesskit::{Action as Request, ActionRequest, AriaCurrent, TreeId};

        let original = project_component_candidates(r#"
widget Pager {
    view {
        pagination (total: 20, per_page: 10) {
            pagination-list {
                pagination-item (value: 1) { text "1" {} }
                pagination-item (value: 2) { text "2" {} }
            }
        }
    }
}
"#).expect("pagination source");
        let tree = &original[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let initial = accessibility_tree(1, tree, &[], &[], &state);
        assert_eq!(initial.nodes[0].1.aria_current(), Some(AriaCurrent::Page));
        assert_eq!(initial.nodes[1].1.aria_current(), None);

        let request = ActionRequest {
            action: Request::Click,
            target_tree: TreeId::ROOT,
            target_node: initial.nodes[1].0,
            data: None,
        };
        state.apply(accessibility_action(1, tree, &[], &[], &state, request).unwrap());
        let after = accessibility_tree(1, tree, &[], &[], &state);
        assert_eq!(after.nodes[0].1.aria_current(), None);
        assert_eq!(after.nodes[1].1.aria_current(), Some(AriaCurrent::Page));
    }

    #[cfg(windows)]
    #[test]
    fn native_disclosure_excludes_closed_panel_controls_from_keyboard_and_accessibility() {
        use accesskit::{Action as Request, ActionRequest, Role, TreeId};

        let original = project_component_candidates(r#"
widget Preview {
    view {
        collapsible {
            collapsible-trigger { text "Collapsible" {} }
            collapsible-content { slider (value: 45) {} }
        }
        accordion (type: "single", collapsible: true) {
            accordion-item (value: "first") {
                accordion-trigger { text "Accordion" {} }
                accordion-content { progress (value: 35) {} }
            }
        }
    }
}
"#).expect("nested disclosure source");
        let tree = &original[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let roles = |snapshot: &accesskit::TreeUpdate| {
            snapshot
                .nodes
                .iter()
                .map(|(_, node)| node.role())
                .collect::<Vec<_>>()
        };
        let request = |action, target_node| ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        };
        let closed = accessibility_tree(7, tree, &[], &[], &state);
        assert_eq!(roles(&closed), [Role::Button, Role::Button, Role::Window]);
        state.apply(keyboard_action(tree, &[], &[], &state, "Tab").unwrap());
        state.apply(keyboard_action(tree, &[], &[], &state, "Tab").unwrap());
        assert_eq!(
            accessibility_tree(7, tree, &[], &[], &state).focus,
            closed.nodes[1].0
        );

        for (button, _) in &closed.nodes[..2] {
            let action = accessibility_action(
                7, tree, &[], &[], &state, request(Request::Expand, *button),
            )
            .unwrap();
            state.apply(action);
        }
        let opened = accessibility_tree(7, tree, &[], &[], &state);
        assert_eq!(
            roles(&opened),
            [Role::Button, Role::Slider, Role::Button, Role::ProgressIndicator, Role::Window]
        );
        assert_eq!(opened.nodes[1].1.numeric_value(), Some(45.0));
        assert_eq!(opened.nodes[3].1.numeric_value(), Some(35.0));

        let collapse = request(Request::Collapse, closed.nodes[0].0);
        state.apply(accessibility_action(7, tree, &[], &[], &state, collapse).unwrap());
        let queued = request(Request::Increment, opened.nodes[1].0);
        assert!(accessibility_action(7, tree, &[], &[], &state, queued).is_none());
    }
/// PLAN-131 P2：checkbox 的初始态、点击派发、禁用拒绝与重绘。
    #[test]
    fn checkbox_toggle_state_dispatches_and_marks_disabled() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "cb") {
            row {
                checkbox (id: "terms1") {}
                checkbox (id: "terms2", checked: "true") {}
                checkbox (id: "terms3", disabled: "true") {}
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked checkbox view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected frame column");
        };
        let card = preview_card(&children, "cb");
        let View::Row { children: boxes, .. } = &card[0] else {
            panic!("expected checkbox row");
        };
        let action_of = |view: &View<NodeDesktopMsg>| match view {
            View::Checkbox {
                on_toggle: Some(NodeDesktopMsg::Widget { action, .. }),
                ..
            } => Some(action.clone()),
            _ => None,
        };
        assert!(matches!(scoped(&boxes[0], "terms1"), View::Checkbox { is_checked: false, .. }));
        assert!(matches!(scoped(&boxes[1], "terms2"), View::Checkbox { is_checked: true, .. }));
        assert!(matches!(scoped(&boxes[2], "terms3"), View::Checkbox { is_checked: false, .. }));
        assert!(
            action_of(scoped(&boxes[2], "terms3")).is_none(),
            "disabled checkbox must not dispatch"
        );
        let action = action_of(scoped(&boxes[0], "terms1")).expect("enabled checkbox dispatches");
        let Action::Toggle { key, checked } = action else {
            panic!("expected a toggle action");
        };
        assert!(checked, "the action carries the flipped state");
        state.apply(action);
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected frame column after the toggle");
        };
        let card = preview_card(&children, "cb");
        let View::Row { children: boxes, .. } = &card[0] else { panic!("expected row") };
        assert!(matches!(scoped(&boxes[0], "terms1"), View::Checkbox { is_checked: true, .. }));
        assert_eq!(state.checks.get(&key), Some(&true));
        assert_eq!(state.focus, Some(key));
    }

    /// PLAN-131 P2：switch 与 toggle 的可见状态跟随点击。
    #[test]
    fn switch_and_toggle_show_their_pressed_state() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "toggles") {
            row {
                switch (id: "airplane") {}
                toggle (aria-label: "Toggle bold") { text "B" }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked toggle view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let controls = |state: &State| -> Vec<View<NodeDesktopMsg>> {
            let View::Column { children, .. } = view(1, 0, tree, &[], &[], state) else {
                panic!("expected frame column");
            };
            let card = preview_card(&children, "toggles");
            let View::Row { children: controls, .. } = &card[0] else { panic!("expected row") };
            let [switch, toggle] = controls.as_slice() else { panic!("expected switch and toggle") };
            vec![scoped(switch, "airplane").clone(), toggle.clone()]
        };
        let labels = |state: &State| {
            controls(state)
                .iter()
                .map(|view| match view {
                    View::Button { label, .. } => label.clone(),
                    other => panic!("expected buttons for switch and toggle, got {other:?}"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&state), vec!["○".to_owned(), "B".to_owned()]);
        let mut actions = Vec::new();
        for control in controls(&state) {
            let View::Button {
                onclick: NodeDesktopMsg::Widget { action, .. },
                ..
            } = &control
            else {
                panic!("expected a dispatching button");
            };
            actions.push(action.clone());
        }
        for action in actions {
            state.apply(action);
        }
        assert_eq!(labels(&state), vec!["◉".to_owned(), "[B]".to_owned()]);
    }

    /// PLAN-131 P2：radiogroup 互斥、togglegroup 多选。
    #[test]
    fn radiogroup_is_exclusive_and_togglegroup_honours_its_mode() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "groups") {
            col {
                radiogroup (default: "option-one") {
                    radioitem (value: "option-one") {}
                    radioitem (value: "option-two") {}
                }
                togglegroup (type: "multiple") {
                    togglegroup-item (value: "bold") { text "B" }
                    togglegroup-item (value: "italic") { text "I" }
                }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked group view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let groups = |state: &State| -> (Vec<View<NodeDesktopMsg>>, Vec<View<NodeDesktopMsg>>) {
            let View::Column { children, .. } = view(1, 0, tree, &[], &[], state) else {
                panic!("expected frame column");
            };
            let card = preview_card(&children, "groups");
            let View::Column { children: inner, .. } = &card[0] else { panic!("expected inner column") };
            let View::Column { children: radios, .. } = &inner[0] else { panic!("expected radio column") };
            let View::Row { children: group, .. } = &inner[1] else { panic!("expected toggle group row") };
            (radios.clone(), group.clone())
        };
        let selections = |state: &State| {
            let (radios, group) = groups(state);
            let radio_state = radios
                .iter()
                .map(|view| matches!(view, View::Radio { is_selected: true, .. }))
                .collect::<Vec<_>>();
            let group_state = group
                .iter()
                .map(|view| matches!(view, View::Button { label, .. } if label.starts_with('[')))
                .collect::<Vec<_>>();
            (radio_state, group_state)
        };
        assert_eq!(selections(&state), (vec![true, false], vec![false, false]));

        let (radios, _) = groups(&state);
        let View::Radio {
            on_select: Some(NodeDesktopMsg::Widget { action, .. }),
            ..
        } = &radios[1]
        else {
            panic!("expected a dispatching radio");
        };
        state.apply(action.clone());
        assert_eq!(selections(&state), (vec![false, true], vec![false, false]));

        let (_, group) = groups(&state);
        let mut actions = Vec::new();
        for item in group {
            let View::Button {
                onclick: NodeDesktopMsg::Widget { action, .. },
                ..
            } = &item
            else {
                panic!("expected a dispatching toggle item");
            };
            actions.push(action.clone());
        }
        for action in actions {
            state.apply(action);
        }
        assert_eq!(selections(&state), (vec![false, true], vec![true, true]));
    }

    /// PLAN-131 P3：浮层触发器派发开合，内容只在打开时挂载并贡献控件。
    #[test]
    fn overlay_trigger_toggles_and_gates_its_content_targets() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "d") {
            dialog {
                dialog-trigger "Open"
                dialog-content {
                    button "Inside" {}
                }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked overlay view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let action_at = |state: &State, index: usize| {
            control_action(tree, &[], &[], state, index)
        };
        // 关闭时只有触发器一个可派发控件；内容里的按钮不挂载。
        assert!(action_at(&state, 0).is_some());
        assert!(action_at(&state, 1).is_none());
        state.apply(action_at(&state, 0).expect("trigger dispatches"));
        let Some(key) = state.overlays.keys().next().copied() else {
            panic!("the overlay records its open state");
        };
        assert_eq!(state.overlays.get(&key), Some(&true));
        // 打开后内容挂载：触发器变成关闭动作，内容按钮成为第二个控件。
        let Action::Overlay { open: false, .. } = action_at(&state, 0).expect("trigger now closes") else {
            panic!("expected a close action");
        };
        assert!(action_at(&state, 1).is_none(), "plain buttons without targets do not dispatch");
        state.apply(Action::Overlay { key, open: false });
        assert_eq!(state.overlays.get(&key), Some(&false));
    }

    /// PLAN-132（AC-09）：`sheet` 的内容是贴视口边的浮层
    /// 触发器保留内部按钮的 variant，带遮罩关闭；开合沿用浮层状态。
    #[test]
    fn plan132_sheet_is_an_edge_popover_with_its_trigger_as_anchor() {
        for (side, edge) in [("right", "EdgeRight"), ("left", "EdgeLeft"), ("top", "EdgeTop"), ("bottom", "EdgeBottom")] {
            let source = format!(r#"widget SheetPage {{
    view {{
        preview-card (id: "p") {{
            sheet (side: "{side}") {{
                sheet-trigger {{ button (text: "Open", variant: "outline") {{}} }}
                sheet-content {{ sheet-title (text: "Edit Profile") {{}} }}
            }}
        }}
    }}
}}"#);
            let nodes = project_component_candidates(&source).expect("sheet view");
            let tree = &nodes[0].view.tree;
            let mut state = State::new(BTreeMap::new());
            let closed = format!("{:?}", view(1, 0, tree, &[], &[], &state));
            assert!(closed.contains("Popover {"), "{side}: the sheet renders as a popover");
            assert!(closed.contains(&format!("placement: {edge}")), "{side}: placed on its edge");
            assert!(closed.contains("open: false"), "{side}: closed by default");
            assert!(closed.contains("on_dismiss: Some("), "{side}: a click on the scrim dismisses");
            assert!(closed.contains("BorderColor") && closed.contains("Background"), "{side}: the trigger keeps its outline preset");
            // 组合面板常驻内容、由浮层的关闭态隐藏（既有设计）。
            state.apply(control_action(tree, &[], &[], &state, 0).expect("trigger dispatches"));
            let opened = format!("{:?}", view(1, 0, tree, &[], &[], &state));
            assert!(opened.contains("open: true"), "{side}: the trigger opened it");
            assert!(opened.contains("Edit Profile"), "{side}: the open content holds the panel");
        }
    }

    /// PLAN-136（AC-04，组件面）：浮层触发器是带稳定 id 的焦点目标（共用焦点环
    /// 画在它外侧），并把自己的 id 登记进回焦表；关闭后宿主据此发布焦点请求。
    #[test]
    fn plan136_overlay_trigger_is_a_focus_target_and_registers_for_focus_back() {
        let source = r#"widget SheetPage {
    view {
        preview-card (id: "p") {
            sheet (side: "right") {
                sheet-trigger { button (text: "Open", variant: "outline") {} }
                sheet-content { text "Body" }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(&source).expect("sheet view");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        let closed = format!("{:?}", view(77, 0, tree, &[], &[], &state));
        assert!(closed.contains("ace-package-focus/77/0/ace-panel-trigger:"), "the trigger is a focus target: {closed}");
        assert!(closed.contains("FocusTarget {"), "wrapped as a focus target");
        let (key, id) = super::super::package_view::trigger_focuses(77)
            .into_iter()
            .find(|(_, id)| id.contains("ace-panel-trigger"))
            .expect("the trigger id is registered for focus return");
        {
            let mut host = super::super::host().write().ok().expect("host");
            if host.get(77).is_none() {
                host.sessions.push(super::super::HostSession::new(77, 1, 1));
            }
            host.get(77).unwrap().publish_focus(None);
        }
        super::super::package_view::focus_back(77, 0, &key);
        let request = super::super::host().write().ok().and_then(|mut host| host.get(77).unwrap().focus_request.take())
            .map(|request| format!("{request:?}")).expect("closing publishes a request");
        assert!(request.contains(&id), "request {request} targets the trigger {id}");
    }

    /// PLAN-131 P3：页面写 `hovercard`，子标签是 `hover-card-*`。
    #[test]
    fn hovercard_root_matches_its_hyphenated_children() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "h") {
            hovercard {
                hover-card-trigger { avatar-fallback "SC" }
                hover-card-content { h4 "@shadcn" }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked hovercard view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let action = control_action(tree, &[], &[], &state, 0).expect("hovercard trigger dispatches");
        state.apply(action);
        assert!(state.overlays.values().any(|open| *open));
    }

    /// PLAN-131：`control` 脚本步按序号取到的动作与键盘同源，禁用项具名拒绝。
    #[test]
    fn control_action_follows_source_order_and_skips_disabled_items() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "cb") {
            row {
                checkbox (id: "a") {}
                checkbox (id: "b", disabled: "true") {}
                checkbox (id: "c") {}
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked checkbox view");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        let first = control_action(tree, &[], &[], &state, 0).expect("first checkbox");
        // 禁用项仍占一个序号，但没有可派发动作——脚本步据此具名拒绝。
        assert!(control_action(tree, &[], &[], &state, 1).is_none());
        let second = control_action(tree, &[], &[], &state, 2).expect("third checkbox");
        let (Action::Toggle { key: a, .. }, Action::Toggle { key: b, .. }) = (first, second) else {
            panic!("expected toggle actions");
        };
        assert_ne!(a, b, "the disabled checkbox contributes no control");
    }

    /// PLAN-131 P7：折叠触发器嵌在分组容器里时仍是可派发控件。
    #[test]
    fn collapsible_finds_a_trigger_nested_in_a_group() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "c") {
            collapsible (open: "true") {
                sidebar-group {
                    collapsible-trigger { text "General" }
                    collapsible-content { text "body" }
                }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked collapsible view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let action = control_action(tree, &[], &[], &state, 0).expect("nested trigger dispatches");
        let Action::Collapsible { open, .. } = action else {
            panic!("expected a collapsible action");
        };
        assert!(!open, "an open group closes on its trigger");
        state.apply(Action::Collapsible { key: 0, field: None, open: false });
        assert_eq!(state.disclosure.get(&0), Some(&false));
    }

    /// PLAN-131 P5：输入控件按序号可定位，键入进入实例状态。
    #[test]
    fn input_controls_are_addressable_and_record_typed_text() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "i") {
            col {
                input (placeholder: "Email") {}
                input (placeholder: "Locked", disabled: "true") {}
                textarea (placeholder: "Notes") {}
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked input view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let first = control_input_key(tree, &[], &[], &state, 0).expect("first input");
        let second = control_input_key(tree, &[], &[], &state, 1).expect("textarea follows the disabled input");
        assert_ne!(first, second);
        assert!(control_input_key(tree, &[], &[], &state, 2).is_none(), "only two inputs are addressable");
        state.apply(Action::Input { key: first, text: "ada".to_owned() });
        assert_eq!(state.inputs.get(&first).map(String::as_str), Some("ada"));
    }

    fn labels_of(views: &[View<NodeDesktopMsg>]) -> Vec<String> {
        let mut out = Vec::new();
        for view in views {
            match view {
                View::Button { label, .. } => out.push(label.clone()),
                View::Column { children, .. } | View::Row { children, .. } => out.extend(labels_of(children)),
                View::Container { child, .. } => out.extend(labels_of(std::slice::from_ref(&**child))),
                // PLAN-136：浮层触发器包在焦点目标里（关闭回焦）。
                View::FocusTarget { child, .. } => out.extend(labels_of(std::slice::from_ref(&**child))),
                _ => {}
            }
        }
        out
    }

    fn texts_of(views: &[View<NodeDesktopMsg>], out: &mut Vec<String>) {
        for view in views {
            match view {
                View::Text { content, .. } => out.push(content.clone()),
                View::Column { children, .. } | View::Row { children, .. } => texts_of(children, out),
                View::Container { child, .. } => texts_of(std::slice::from_ref(&**child), out),
                View::FocusTarget { child, .. } => texts_of(std::slice::from_ref(&**child), out),
                _ => {}
            }
        }
    }

    /// PLAN-131 复审 F-02：`text:` 字面量是按钮、标签与菜单项的文字。
    #[test]
    fn text_literal_is_the_label_of_buttons_and_plain_elements() {
        let source = r#"widget Preview {
    view {
        preview-card (id: "d") {
            dialog {
                dialog-trigger "Open"
                dialog-content {
                    dialog-title "Edit Profile"
                    dialog-description "Make changes"
                    dialog-close (text: "Save changes") {}
                }
            }
            label (text: "Airplane Mode", for: "airplane-mode") {}
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked label view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        let render = |state: &State| {
            let View::Column { children, .. } = view(1, 0, tree, &[], &[], state) else {
                panic!("expected frame column")
            };
            let inner = preview_card(&children, "d");
            let mut texts = Vec::new();
            texts_of(inner, &mut texts);
            let labels = labels_of(inner);
            (texts, labels)
        };
        let (texts, labels) = render(&state);
        assert_eq!(labels, vec!["Open".to_owned()], "the trigger shows its bare label");
        assert_eq!(texts, vec!["Airplane Mode".to_owned()], "a closed dialog mounts no content");
        state.apply(control_action(tree, &[], &[], &state, 0).expect("trigger dispatches"));
        let (texts, labels) = render(&state);
        assert_eq!(labels, vec!["Open".to_owned()]);
        assert_eq!(
            texts,
            vec!["Edit Profile".to_owned(), "Make changes".to_owned(), "Save changes".to_owned(), "Airplane Mode".to_owned()],
            "open content shows every `text:` literal in source order"
        );
    }

    /// PLAN-131 复审 F-04：未挂载的浮层内容与未激活的标签面板要消费文本叶。
    #[test]
    fn skipped_subtrees_keep_the_following_texts_aligned() {
        let source = r#"widget Preview {
    view {
        col {
            dialog {
                dialog-trigger "Open"
                dialog-content { text "SECRET-BODY" }
            }
            text "AFTER-OVERLAY"
            tabs (default: "a") {
                tabs-list {
                    tabs-trigger (text: "A", value: "a") {}
                    tabs-trigger (text: "B", value: "b") {}
                }
                tabs-content (value: "a") { text "PANEL-A" }
                tabs-content (value: "b") { text "PANEL-B" }
            }
            text "AFTER-TABS"
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked alignment view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        // 源里的文本叶依次是 SECRET-BODY、AFTER-OVERLAY、PANEL-A、PANEL-B、AFTER-TABS；
        // 游标按消费顺序取 token，错位会直接体现在显示的 token 上。
        let tokens: Vec<String> = (0..5).map(|i| format!("t{i}")).collect();
        let top_texts = |state: &State| {
            let View::Column { children, .. } = view(1, 0, tree, &tokens, &[], state) else {
                panic!("expected frame column")
            };
            let mut texts = Vec::new();
            texts_of(&children, &mut texts);
            texts
        };
        assert_eq!(
            top_texts(&state),
            vec!["t1".to_owned(), "t2".to_owned(), "t4".to_owned()],
            "the closed overlay and the inactive panel consume their own leaves"
        );
        // 第二个控件是标签页的第二个触发器：切换后只挂载 PANEL-B。
        state.apply(control_action(tree, &[], &[], &state, 2).expect("second tab dispatches"));
        assert_eq!(
            top_texts(&state),
            vec!["t1".to_owned(), "t3".to_owned(), "t4".to_owned()]
        );
    }

    /// PLAN-131 复审 F-03/F-08：嵌套选项进下拉；零选项仍占一个无动作的序号。
    #[test]
    fn select_lists_nested_options_and_keeps_its_index_when_empty() {
        let nested = r#"widget Preview {
    view {
        select {
            select-trigger { select-value (placeholder: "Choose") {} }
            select-content {
                select-group {
                    select-item (text: "A", value: "a") {}
                    select-item (text: "B", value: "b") {}
                }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(nested).expect("checked nested select");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected frame column")
        };
        let View::Select { options, on_select, .. } = &children[0] else {
            panic!("expected a select")
        };
        assert_eq!(options, &["A".to_owned(), "B".to_owned()]);
        assert!(on_select.is_some(), "a select with options is enabled");

        let empty = r#"widget Preview {
    view {
        col {
            select { select-trigger { select-value (placeholder: "Empty") {} } }
            checkbox (id: "after") {}
        }
    }
}"#;
        let nodes = project_component_candidates(empty).expect("checked empty select");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        assert!(control_action(tree, &[], &[], &state, 0).is_none(), "an empty select has no action");
        assert!(
            matches!(control_action(tree, &[], &[], &state, 1), Some(Action::Toggle { .. })),
            "the following checkbox keeps index 1"
        );
    }

    /// PLAN-131 复审 F-09：togglegroup 读初始 `value:`，单选模式不取消到空。
    #[test]
    fn togglegroup_honours_its_initial_value_and_single_mode_stays_pressed() {
        let source = r#"widget Preview {
    view {
        col {
            togglegroup (type: "single", value: "right") {
                togglegroup-item (value: "left") { text "Left" }
                togglegroup-item (value: "right") { text "Right" }
            }
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked group view");
        let tree = &nodes[0].view.tree;
        let mut state = State::new(BTreeMap::new());
        assert!(
            matches!(
                control_action(tree, &[], &[], &state, 1),
                Some(Action::ToggleGroup { pressed: true, multiple: false, item: 1, .. })
            ),
            "the item named by value: starts pressed and only re-presses"
        );
        state.apply(
            control_action(tree, &[], &[], &state, 0).expect("the unpressed item dispatches"),
        );
        let group = state.expanded.values().next().expect("the group recorded a press");
        assert_eq!(group, &std::collections::BTreeSet::from([0]));
        // 再按已按下的一项：仍是“按下”动作（控件不会因无动作而被画成禁用），状态不变。
        match control_action(tree, &[], &[], &state, 0) {
            Some(Action::ToggleGroup { pressed: true, multiple: false, item: 0, .. }) => {}
            other => panic!("re-pressing a single-mode item keeps it pressed, got {other:?}"),
        }
        state.apply(Action::ToggleGroup { key: 73, item: 0, pressed: true, multiple: false });
        assert_eq!(state.expanded.values().next(), Some(&std::collections::BTreeSet::from([0])));
    }

    /// PLAN-131 复审 F-05：带 authored onclick 的元素保留子节点。
    #[test]
    fn dispatching_element_keeps_its_children() {
        let source = r#"widget Preview {
    view {
        col {
            sidebar_group_action (onclick: .AddProject) { text "plus" }
            text "after"
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked dispatch view");
        let tree = &nodes[0].view.tree;
        let mut keys = Vec::new();
        fn spans(items: &[ComponentViewItem], out: &mut Vec<usize>) {
            for item in items {
                if let ComponentViewItem::Element(element) = item {
                    if element.tag == "sidebar_group_action" {
                        out.push(element.span.start);
                    }
                    spans(&element.items, out);
                }
            }
        }
        spans(tree, &mut keys);
        let key = keys[0];
        let state = State::new(BTreeMap::new()).bind_buttons(Arc::new(BTreeMap::from([(key, 0)])));
        let tokens = vec!["t0".to_owned(), "t1".to_owned()];
        // 两个文本叶（子节点的 “plus” 与页尾的 “after”）：各取一次，不能重复消费。
        let (provided, taken, calls) = text_cursor_report(tree, &tokens, &[], &state);
        assert_eq!((provided, taken, calls), (2, 2, 2), "no leaf is consumed twice");
        let View::Column { children, .. } = view(1, 0, tree, &tokens, &[], &state) else {
            panic!("expected frame column")
        };
        let View::Column { children: inner, .. } = &children[0] else { panic!("expected inner column") };
        let View::Button { label, onclick, content, .. } = &inner[0] else { panic!("expected one button") };
        assert!(
            matches!(onclick, NodeDesktopMsg::Widget { action: Action::DispatchButton(0), .. }),
            "the button dispatches the authored handler"
        );
        assert_eq!(label, "", "a child-only element adds no second copy of its text");
        let mut inside = Vec::new();
        texts_of(content.as_deref().map(std::slice::from_ref).unwrap_or_default(), &mut inside);
        assert_eq!(inside, vec!["t0".to_owned()], "the child text is the button content");
        let mut texts = Vec::new();
        texts_of(inner, &mut texts);
        assert_eq!(texts, vec!["t1".to_owned()], "the trailing text takes the token after the child's");
    }

    /// PLAN-131 复审 R3-01：单选项与它的文字成对嵌在行里时，文字各出现一次。
    #[test]
    fn radiogroup_renders_the_option_labels_nested_beside_each_item() {
        let source = r#"widget Preview {
    view {
        radiogroup (default: "one") {
            row {
                radioitem (value: "one", id: "one") {}
                label (text: "Option One", for: "one") {}
            }
            row {
                radioitem (value: "two", id: "two") {}
                label (text: "Option Two", for: "two") {}
            }
        }
        text "AFTER"
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked radiogroup view");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        let View::Column { children, .. } = view(1, 0, tree, &[], &[], &state) else {
            panic!("expected frame column")
        };
        fn count_radios(views: &[View<NodeDesktopMsg>], radios: &mut usize, all_selected: &mut usize) {
            for view in views {
                match view {
                    View::Radio { is_selected, .. } => {
                        *radios += 1;
                        if *is_selected {
                            *all_selected += 1;
                        }
                    }
                    View::Column { children, .. } | View::Row { children, .. } => count_radios(children, radios, all_selected),
                    _ => {}
                }
            }
        }
        let mut radios = 0;
        let mut all_selected = 0;
        count_radios(&children, &mut radios, &mut all_selected);
        assert_eq!(all_selected, 1, "exactly the default item is selected");
        let mut texts = Vec::new();
        texts_of(&children, &mut texts);
        assert_eq!(radios, 2);
        assert_eq!(
            texts,
            vec!["Option One".to_owned(), "Option Two".to_owned(), "AFTER".to_owned()]
        );
        assert_eq!(controls(tree, &[], &[], &state).len(), 2, "both items are controls");
    }

    /// PLAN-131 复审 R3-02/R3-04：按钮里的嵌套文字是按钮内容；跳过的按钮同样消费它的叶。
    #[test]
    fn nested_button_text_is_content_and_stays_aligned_when_skipped() {
        let source = r#"widget Preview {
    view {
        col {
            button (variant: "ghost") { row { text "Name" icon (name: "arrow") {} } }
            text "AFTER"
            dialog {
                dialog-trigger "Open"
                dialog-content {
                    button (variant: "ghost") { text "HIDDEN" }
                }
            }
            text "LAST"
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked button view");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        let tokens = vec!["t0".to_owned(), "t1".to_owned(), "t2".to_owned()];
        let View::Column { children, .. } = view(1, 0, tree, &tokens, &[], &state) else {
            panic!("expected frame column")
        };
        let View::Column { children: inner, .. } = &children[0] else { panic!("expected the page column") };
        let View::Button { content, .. } = &inner[0] else { panic!("expected the sort button") };
        let mut inside = Vec::new();
        texts_of(content.as_deref().map(std::slice::from_ref).unwrap_or_default(), &mut inside);
        assert_eq!(inside, vec!["t0".to_owned()], "the nested text is the button content");
        let mut texts = Vec::new();
        texts_of(inner, &mut texts);
        assert_eq!(
            texts,
            vec!["t1".to_owned(), "LAST".to_owned()],
            "AFTER takes t1; the hidden button's leaf consumes t2, so LAST falls back to its literal"
        );
    }

    /// PLAN-131：文本游标收尾断言。渲染一遍后每个文本叶必须**恰好**取到一个文本：
    /// 少取（taken < leaves）与重复取（calls > leaves）都让其后的文字错位。对仓库内
    /// 每个不含 `for` 的示例源做一遍。
    fn text_leaf_count(items: &[ComponentViewItem]) -> usize {
        items
            .iter()
            .map(|item| match item {
                ComponentViewItem::Text(_) => 1,
                ComponentViewItem::Element(element) => {
                    usize::from(element.tag == "text" && element.label.is_some())
                        + text_leaf_count(&element.items)
                }
                ComponentViewItem::Cond(cond) => {
                    text_leaf_count(&cond.then_items) + text_leaf_count(&cond.else_items)
                }
                ComponentViewItem::For(each) => text_leaf_count(&each.items),
                ComponentViewItem::Entry(_) => 0,
            })
            .sum()
    }

    fn contains_for(items: &[ComponentViewItem]) -> bool {
        items.iter().any(|item| match item {
            ComponentViewItem::For(_) => true,
            ComponentViewItem::Element(element) => contains_for(&element.items),
            ComponentViewItem::Cond(cond) => {
                contains_for(&cond.then_items) || contains_for(&cond.else_items)
            }
            _ => false,
        })
    }

    #[test]
    fn every_provided_text_is_consumed_once_on_the_example_sources() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ui");
        let mut checked = 0;
        let mut skipped_for = 0;
        let mut offenders = Vec::new();
        let mut sources: Vec<std::path::PathBuf> = std::fs::read_dir(&root)
            .expect("examples/ui exists")
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("src/front/app.at"))
            .filter(|path| path.is_file())
            .collect();
        sources.sort();
        for path in sources {
            let Ok(source) = std::fs::read_to_string(&path) else { continue };
            let Ok(nodes) = project_component_candidates(&source) else { continue };
            let tree = &nodes[0].view.tree;
            if contains_for(tree) {
                // `for` 的行数取决于数据，静态算不出叶数。
                skipped_for += 1;
                continue;
            }
            let leaves = text_leaf_count(tree);
            let tokens: Vec<String> = (0..leaves).map(|index| format!("t{index}")).collect();
            let state = State::new(BTreeMap::new());
            let (provided, taken, calls) = text_cursor_report(tree, &tokens, &[], &state);
            checked += 1;
            if taken != leaves || calls != leaves || provided != leaves {
                offenders.push(format!(
                    "{}: provided {provided}, taken {taken}, calls {calls}, leaves {leaves}",
                    path.display()
                ));
            }
        }
        assert!(checked >= 10, "expected to check the example sources, checked {checked}, skipped for loops {skipped_for}");
        assert!(
            offenders.is_empty(),
            "{} source(s) leave AV texts unconsumed:\n{}",
            offenders.len(),
            offenders.join("\n")
        );
    }

    /// PLAN-131：折叠部件所在的容器里，不属于触发器/内容的子项照常渲染并被消费。
    #[test]
    fn collapsible_keeps_the_group_label_around_its_parts() {
        let source = r#"widget Preview {
    view {
        col {
            collapsible (open: "true") {
                sidebar-group {
                    sidebar_group_label (text: "General") {}
                    collapsible-trigger { text "Toggle" }
                    collapsible-content { text "Body" }
                }
            }
            text "AFTER"
        }
    }
}"#;
        let nodes = project_component_candidates(source).expect("checked collapsible view");
        let tree = &nodes[0].view.tree;
        let state = State::new(BTreeMap::new());
        // 三个文本叶：触发器的 “Toggle”、内容里的 “Body”、页尾的 “AFTER”。
        let tokens = vec!["t0".to_owned(), "t1".to_owned(), "t2".to_owned()];
        let (provided, taken, calls) = text_cursor_report(tree, &tokens, &[], &state);
        assert_eq!((provided, taken, calls), (3, 3, 3), "each leaf takes its own token exactly once");
        let View::Column { children, .. } = view(1, 0, tree, &tokens, &[], &state) else {
            panic!("expected frame column")
        };
        let View::Column { children: inner, .. } = &children[0] else { panic!("expected the page column") };
        let mut texts = Vec::new();
        texts_of(inner, &mut texts);
        // 组标签取自 `text:` 字面量（不占叶）；触发器拿 t0 作按钮标签，内容拿 t1，页尾拿 t2。
        assert_eq!(
            texts,
            vec!["General".to_owned(), "t1".to_owned(), "t2".to_owned()],
            "the group label is literal; the content and the trailing text keep their own tokens"
        );
        assert!(matches!(control_action(tree, &[], &[], &state, 0), Some(Action::Collapsible { open: false, .. })));
    }
}


/// PLAN-132：贴视口边的浮层形态。`sheet` 按 `side`（缺省右），`drawer` 按
/// `direction`/`placement`（缺省下）；其余浮层返回 `None`（保持锚点定位）。
fn edge_placement(el: &ComponentViewElement) -> Option<crate::ui::view::PopoverPlacement> {
    let side = || literal(el, "side").or_else(|| literal(el, "direction")).or_else(|| literal(el, "placement"));
    match el.tag.as_str() {
        "sheet" => Some(match side() {
            Some("left") => crate::ui::view::PopoverPlacement::EdgeLeft,
            Some("top") => crate::ui::view::PopoverPlacement::EdgeTop,
            Some("bottom") => crate::ui::view::PopoverPlacement::EdgeBottom,
            _ => crate::ui::view::PopoverPlacement::EdgeRight,
        }),
        "drawer" => Some(match side() {
            Some("left") => crate::ui::view::PopoverPlacement::EdgeLeft,
            Some("right") => crate::ui::view::PopoverPlacement::EdgeRight,
            Some("top") => crate::ui::view::PopoverPlacement::EdgeTop,
            _ => crate::ui::view::PopoverPlacement::EdgeBottom,
        }),
        _ => None,
    }
}

/// PLAN-132：标签在未写 `style`/`class` 时的共用默认类串。按钮按 variant/size
/// 取预设表；其余取基础默认表；表内无行的标签返回 `None`。
pub(super) fn plan132_default_classes(el: &ComponentViewElement) -> Option<String> {
    if el.tag == "button" {
        let variant = literal(el, "variant").unwrap_or_default();
        let size = literal(el, "size").unwrap_or_default();
        let classes = auto_ui_compiler::style::base_defaults::button_default(variant, size);
        return (!classes.is_empty()).then_some(classes);
    }
    auto_ui_compiler::style::base_defaults::tag_default(&el.tag).map(str::to_owned)
}

