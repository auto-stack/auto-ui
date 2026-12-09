//! Windows system accessibility for typed auto-ui `Component` windows.
use accesskit::{
    ActionRequest, ActionHandler, ActivationHandler, Node, NodeId, Role, TreeId, TreeInfo,
    TreeUpdate,
};
use accesskit_windows::SubclassingAdapter;
use iced_runtime::futures::MaybeSend;
use raw_window_handle::RawWindowHandle;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};

const ROOT: NodeId = NodeId(1);
const QUEUE_CAP: usize = 128;
type Shared = Arc<Mutex<WindowState>>;
static WINDOWS: OnceLock<Mutex<HashMap<iced::window::Id, Shared>>> = OnceLock::new();
fn windows() -> &'static Mutex<HashMap<iced::window::Id, Shared>> {
    WINDOWS.get_or_init(Default::default)
}
fn shared(window: iced::window::Id) -> Shared {
    windows()
        .lock()
        .unwrap()
        .entry(window)
        .or_insert_with(|| Arc::new(Mutex::new(WindowState::new())))
        .clone()
}

struct WindowState {
    typed_tree: Option<TreeUpdate>,
    typed_actions: VecDeque<ActionRequest>,
}
impl WindowState {
    fn new() -> Self {
        Self {
            typed_tree: None,
            typed_actions: VecDeque::new(),
        }
    }
    fn snapshot(&self) -> Option<TreeUpdate> {
        if let Some(tree) = &self.typed_tree {
            return Some(tree.clone());
        }
        let root = Node::new(Role::Window);
        Some(TreeUpdate {
            nodes: vec![(ROOT, root)],
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: ROOT,
        })
    }
}
struct Activate(Shared);
impl ActivationHandler for Activate {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.lock().unwrap().snapshot()
    }
}
struct Actions(Shared);
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        if request.target_tree != TreeId::ROOT {
            return;
        }
        let mut state = self.0.lock().unwrap();
        if let Some(tree) = &state.typed_tree {
            if state.typed_actions.len() < QUEUE_CAP
                && tree.nodes.iter().any(|(id, node)| {
                    *id == request.target_node && node.supports_action(request.action)
                })
            {
                state.typed_actions.push_back(request);
            }
        }
    }
}
thread_local! {
    static ADAPTERS: RefCell<HashMap<iced::window::Id, SubclassingAdapter>> = RefCell::new(HashMap::new());
}

fn install(window: iced::window::Id, native: &dyn iced_runtime::window::Window) {
    let Ok(handle) = native.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let state = shared(window);
    ADAPTERS.with(|adapters| {
        adapters.borrow_mut().entry(window).or_insert_with(|| {
            SubclassingAdapter::new(
                accesskit_windows::HWND(handle.hwnd.get() as _),
                Activate(state.clone()),
                Actions(state),
            )
        });
    });
}

/// Preserve the caller's hidden/pixels intent after installing the provider.
pub(super) fn install_task(window: iced::window::Id, show: bool) -> iced::Task<iced::window::Id> {
    iced::window::run(window, move |native| install(window, native)).then(move |_| {
        if show {
            iced::window::set_mode(window, iced::window::Mode::Windowed)
                .chain(iced::Task::done(window))
        } else {
            iced::Task::done(window)
        }
    })
}

fn publish(window: iced::window::Id) {
    let alive = windows()
        .lock()
        .unwrap()
        .keys()
        .copied()
        .collect::<Vec<_>>();
    let state = windows().lock().unwrap().get(&window).cloned();
    let tree = state.and_then(|state| state.lock().unwrap().snapshot());
    let events = ADAPTERS.with(|adapters| {
        let mut adapters = adapters.borrow_mut();
        adapters.retain(|id, _| alive.contains(id));
        tree.and_then(|tree| {
            adapters
                .get_mut(&window)
                .and_then(|adapter| adapter.update_if_active(|| tree))
        })
    });
    if let Some(events) = events {
        events.raise();
    }
}

pub(super) fn set_typed_tree(window: iced::window::Id, tree: TreeUpdate) -> bool {
    let shared = shared(window);
    let mut state = shared.lock().unwrap();
    if state.typed_tree.as_ref() == Some(&tree) {
        return false;
    }
    state.typed_tree = Some(tree);
    true
}

pub(super) fn publish_typed<M: MaybeSend + 'static>(window: iced::window::Id) -> iced::Task<M> {
    iced::window::run(window, move |_| publish(window)).discard()
}

pub(super) fn take_typed_actions(window: iced::window::Id) -> Vec<ActionRequest> {
    let state = windows().lock().unwrap().get(&window).cloned();
    state
        .map(|state| state.lock().unwrap().typed_actions.drain(..).collect())
        .unwrap_or_default()
}

pub(super) fn remove(window: iced::window::Id) {
    let mut registry = windows().lock().unwrap();
    registry.remove(&window);
}
