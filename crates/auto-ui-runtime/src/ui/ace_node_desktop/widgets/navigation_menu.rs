use super::{element_children, literal, Action, Control, Renderer, Target, WidgetView};
use crate::ui::view::{PopoverAnchor, PopoverPlacement};
use crate::ui::{Style, View};
use ace_core::source::age_component::{ComponentNode, ComponentViewElement, ComponentViewItem};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub(super) struct MenuState {
    pub open: BTreeMap<usize, usize>,
    pub fragments: BTreeMap<usize, String>,
}

#[derive(Clone, Debug)]
pub enum MenuAction {
    Change {
        menu: usize,
        trigger: Option<usize>,
        focus: usize,
    },
    Follow {
        menu: usize,
        fragment: String,
        focus: usize,
    },
}

impl MenuState {
    pub(super) fn apply(&mut self, action: MenuAction) -> usize {
        match action {
            MenuAction::Change {
                menu,
                trigger,
                focus,
            } => {
                if let Some(trigger) = trigger {
                    self.open.insert(menu, trigger);
                } else {
                    self.open.remove(&menu);
                }
                focus
            }
            MenuAction::Follow {
                menu,
                fragment,
                focus,
            } => {
                self.open.remove(&menu);
                self.fragments.insert(menu, fragment);
                focus
            }
        }
    }
}

pub(super) struct MenuControl {
    pub menu: usize,
    pub kind: MenuControlKind,
}

pub(super) enum MenuControlKind {
    Trigger {
        expanded: bool,
        first: Option<usize>,
        last: Option<usize>,
    },
    Link {
        fragment: Option<String>,
        owner: Option<usize>,
    },
}

impl MenuControl {
    pub fn takes_focus(&self) -> bool {
        matches!(
            self.kind,
            MenuControlKind::Trigger { .. }
                | MenuControlKind::Link {
                    fragment: Some(_),
                    ..
                }
        )
    }

    fn owner(&self) -> Option<usize> {
        match self.kind {
            MenuControlKind::Link { owner, .. } => owner,
            MenuControlKind::Trigger { .. } => None,
        }
    }

    pub fn activate(&self, key: usize) -> Option<Action> {
        match &self.kind {
            MenuControlKind::Trigger { expanded, .. } => {
                Some(change(self.menu, (!expanded).then_some(key), key))
            }
            MenuControlKind::Link { fragment, owner } => {
                Some(Action::NavigationMenu(MenuAction::Follow {
                    menu: self.menu,
                    fragment: fragment.clone()?,
                    focus: owner.unwrap_or(key),
                }))
            }
        }
    }
}

fn change(menu: usize, trigger: Option<usize>, focus: usize) -> Action {
    Action::NavigationMenu(MenuAction::Change {
        menu,
        trigger,
        focus,
    })
}

pub(super) fn exit(menu: &MenuControl, state: &MenuState, next: &Control) -> Option<Action> {
    if !state.open.contains_key(&menu.menu)
        || matches!(&next.target, Target::NavigationMenu(control) if control.menu == menu.menu)
    {
        return None;
    }
    Some(change(menu.menu, None, next.key))
}

pub(super) fn keyboard(
    current: &Control,
    menu: &MenuControl,
    targets: &[&Control],
    state: &MenuState,
    key: &str,
) -> Option<Action> {
    match key {
        "Enter" | " " => return menu.activate(current.key),
        "Escape" => return Some(change(menu.menu, None, *state.open.get(&menu.menu)?)),
        "ArrowDown" | "ArrowUp" => {
            if let MenuControlKind::Trigger { first, last, .. } = menu.kind {
                let link = if key == "ArrowDown" { first } else { last };
                return Some(change(menu.menu, Some(current.key), link?));
            }
        }
        _ => {}
    }

    let owner = menu.owner();
    if !matches!(
        (owner, key),
        (None, "ArrowLeft" | "ArrowRight" | "Home" | "End")
            | (Some(_), "ArrowUp" | "ArrowDown" | "Home" | "End")
    ) {
        return None;
    }
    let siblings: Vec<_> = targets.iter().filter(|control| {
        matches!(&control.target, Target::NavigationMenu(other) if other.menu == menu.menu && other.owner() == owner)
    }).collect();
    let index = siblings
        .iter()
        .position(|control| control.key == current.key)?;
    let count = siblings.len();
    let next = match key {
        "Home" => 0,
        "End" => count - 1,
        "ArrowRight" | "ArrowDown" => (index + 1) % count,
        _ => (index + count - 1) % count,
    };
    Some(change(menu.menu, owner, siblings[next].key))
}

fn is_tag(element: &ComponentViewElement, suffix: &str) -> bool {
    let tag = element.tag.replace('_', "-");
    tag.strip_prefix("navigation-menu")
        .or_else(|| tag.strip_prefix("nav-menu"))
        == Some(suffix)
}

pub(super) fn is_menu(element: &ComponentViewElement) -> bool {
    is_tag(element, "")
}

pub(in crate::ui::ace_node_desktop) fn is_literal_page(node: &ComponentNode) -> bool {
    fn contains_menu(items: &[ComponentViewItem]) -> bool {
        element_children_of(items).any(|element| is_menu(element) || contains_menu(&element.items))
    }
    fn element_children_of(
        items: &[ComponentViewItem],
    ) -> impl Iterator<Item = &ComponentViewElement> {
        items.iter().filter_map(|item| match item {
            ComponentViewItem::Element(element) => Some(element),
            _ => None,
        })
    }

    let [ComponentViewItem::Element(root)] = node.view.tree.as_slice() else {
        return false;
    };
    node.params.is_empty()
        && node.package_imports.is_empty()
        && node.members.is_empty()
        && node.design.is_empty()
        && node.handlers.is_empty()
        && node.messages.is_empty()
        && node.stores.is_empty()
        && node.view.named_trees.is_empty()
        && node.view.node_refs.is_empty()
        && super::composite::literal_panel(root)
        && (is_menu(root) || contains_menu(&root.items))
}

impl Renderer<'_> {
    pub(super) fn render_navigation_menu(
        &mut self,
        element: &ComponentViewElement,
        style: &Style,
    ) -> Option<WidgetView> {
        if !is_menu(element) || !super::composite::literal_panel(element) {
            return None;
        }
        let menu = element.span.start;
        let list = element_children(element).find(|child| is_tag(child, "-list"))?;
        let mut items = Vec::new();
        for item in element_children(list).filter(|child| is_tag(child, "-item")) {
            for child in element_children(item) {
                if is_tag(child, "-link") {
                    items.push(self.navigation_link(child, menu, None));
                } else if is_tag(child, "-trigger") {
                    let content = element_children(item).find(|child| is_tag(child, "-content"));
                    items.push(self.navigation_panel(menu, child, content));
                }
            }
        }
        Some(
            View::row()
                .spacing(4)
                .with_style(style.clone())
                .children(items)
                .build(),
        )
    }

    fn navigation_panel(
        &mut self,
        menu: usize,
        trigger: &ComponentViewElement,
        content: Option<&ComponentViewElement>,
    ) -> WidgetView {
        let key = trigger.span.start;
        let expanded = self.state.navigation_menu.open.get(&menu) == Some(&key);
        let label = self.label(trigger);
        let index = self.targets.len();
        let anchor = self.navigation_button(
            key,
            label,
            menu,
            MenuControlKind::Trigger {
                expanded,
                first: None,
                last: None,
            },
        );
        let mut links = Vec::new();
        let mut children = Vec::new();
        if let Some(content) = content {
            for child in element_children(content) {
                if is_tag(child, "-link") {
                    let view = self.navigation_link(child, menu, Some(key));
                    if self
                        .targets
                        .last()
                        .is_some_and(|control| control.target.takes_focus())
                    {
                        links.push(child.span.start);
                    }
                    children.push(view);
                }
            }
        }
        self.targets[index].target = Target::NavigationMenu(MenuControl {
            menu,
            kind: MenuControlKind::Trigger {
                expanded,
                first: links.first().copied(),
                last: links.last().copied(),
            },
        });
        if !expanded {
            self.targets.truncate(index + 1);
        }
        let content = View::col()
            .style("w-52 gap-2 p-3 rounded-md border bg-popover")
            .children(children)
            .build();
        View::Popover {
            anchor: PopoverAnchor::Widget(Box::new(anchor)),
            content: Box::new(content),
            placement: PopoverPlacement::BottomStart,
            open: expanded,
            on_dismiss: Some(self.action(change(menu, None, key))),
        }
    }

    fn navigation_link(
        &mut self,
        element: &ComponentViewElement,
        menu: usize,
        owner: Option<usize>,
    ) -> WidgetView {
        let fragment = literal(element, "href")
            .filter(|href| href.starts_with('#'))
            .map(str::to_owned);
        let label = self.label(element);
        self.navigation_button(
            element.span.start,
            label,
            menu,
            MenuControlKind::Link { fragment, owner },
        )
    }

    fn navigation_button(
        &mut self,
        key: usize,
        label: String,
        menu: usize,
        kind: MenuControlKind,
    ) -> WidgetView {
        let control = MenuControl { menu, kind };
        let action = control.activate(key);
        self.targets.push(Control {
            key,
            label: label.clone(),
            parent: None,
            target: Target::NavigationMenu(control),
        });
        self.button_view(
            key,
            label,
            "px-3 py-2 rounded-md border border-border",
            action,
        )
    }
}
