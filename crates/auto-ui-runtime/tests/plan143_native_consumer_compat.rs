//! PLAN-143: External-crate native consumer compatibility tests for AutoScape.
//!
//! Verifies through the real Iced widget/operation pipeline (`ComponentIced::view_iced`,
//! `UserInterface::operate`, `UserInterface::draw`, and keyboard input):
//! - `FocusRequest::new(...).with_select_all()` + `select_all_operation()` selects the entire
//!   existing address so a single typed character replaces it;
//! - ordinary `FocusRequest::new(...)` focuses at the end so typing appends rather than replacing;
//! - a stale frame epoch makes both focus and select_all no-ops;
//! - `focus_target::is_input_focused` reflects actual Iced focus transitions: focus gain,
//!   takeover by another input, blur via `guarded_unfocus` (with stale-generation rejection),
//!   and view replacement/unmount when switching pages;
//! - `ace_node_desktop::selected_package_view` is publicly callable from an external crate.

#![cfg(feature = "ui-iced")]

use auto_ui_runtime::ui::component::{Component, FocusRequest};
use auto_ui_runtime::ui::iced::focus_target::{
    guarded_unfocus, is_input_focused, report_input_focus_status,
};
use auto_ui_runtime::ui::iced::ComponentIced;
use auto_ui_runtime::ui::View;
use iced::keyboard::{self, key::Code, key::Physical, Key, Location, Modifiers};
use iced::mouse;
use iced_test::runtime::core::clipboard;
use iced_test::runtime::core::renderer::Headless;
use iced_test::runtime::core::{Event, Size};
use iced_test::runtime::user_interface::{self, UserInterface};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

static FOCUS_TEST_LOCK: Mutex<()> = Mutex::new(());

const ADDR_PLACEHOLDER: &str = "地址";
const SEARCH_PLACEHOLDER: &str = "搜索";

fn fallback_id(placeholder: &str) -> String {
    format!("auto_input_{placeholder}_0_false")
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TestMsg {
    AddressChanged(String),
    SearchChanged(String),
    FocusAddress,
}

#[derive(Debug)]
struct OmniboxApp {
    address: String,
    search: String,
    show_address: bool,
    focus_pending: Option<FocusRequest>,
    focus_epoch: Arc<AtomicU64>,
}

impl OmniboxApp {
    fn new(address: &str) -> Self {
        Self {
            address: address.to_string(),
            search: "draft".to_string(),
            show_address: true,
            focus_pending: None,
            focus_epoch: Arc::new(AtomicU64::new(1)),
        }
    }
}

impl Component for OmniboxApp {
    type Msg = TestMsg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            TestMsg::AddressChanged(v) => self.address = v,
            TestMsg::SearchChanged(v) => self.search = v,
            TestMsg::FocusAddress => {
                let expected = self.focus_epoch.fetch_add(1, Ordering::AcqRel) + 1;
                self.focus_pending = Some(
                    FocusRequest::new(
                        fallback_id(ADDR_PLACEHOLDER),
                        Arc::clone(&self.focus_epoch),
                        expected,
                    )
                    .with_select_all(),
                );
            }
        }
    }

    fn key_bindings(&self) -> HashMap<String, String> {
        HashMap::from([("Ctrl+L".to_string(), "FocusAddress".to_string())])
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        (key == "Ctrl+L").then_some(TestMsg::FocusAddress)
    }

    fn take_focus_request(&mut self) -> Option<FocusRequest> {
        self.focus_pending.take()
    }

    fn view(&self) -> View<Self::Msg> {
        let mut col = View::col();
        if self.show_address {
            col = col.child(
                View::input(ADDR_PLACEHOLDER)
                    .value(&self.address)
                    .style("border-0 w-full")
                    .on_text(TestMsg::AddressChanged)
                    .build(),
            );
        }
        col = col.child(
            View::input(SEARCH_PLACEHOLDER)
                .value(&self.search)
                .on_text(TestMsg::SearchChanged)
                .build(),
        );
        col.build()
    }
}

fn new_renderer() -> iced::Renderer {
    iced_test::futures::futures::executor::block_on(iced::Renderer::new(
        iced::Font::DEFAULT,
        14.0_f32.into(),
        None,
    ))
    .expect("headless renderer")
}

fn draw_frame(
    ui: &mut UserInterface<'_, TestMsg, iced::Theme, iced::Renderer>,
    renderer: &mut iced::Renderer,
) {
    // Mirrors Iced's real RedrawAll cycle: `RedrawRequested` populates `TextInput::last_status`
    // before `ui.draw` invokes the `.style(...)` closure.
    let mut redraw_msgs = Vec::new();
    let _ = ui.update(
        &[Event::Window(iced::window::Event::RedrawRequested(
            Instant::now(),
        ))],
        mouse::Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut redraw_msgs,
    );
    ui.draw(
        renderer,
        &iced::Theme::Light,
        &iced::advanced::renderer::Style::default(),
        mouse::Cursor::Unavailable,
    );
}

fn apply_focus_request(
    ui: &mut UserInterface<'_, TestMsg, iced::Theme, iced::Renderer>,
    renderer: &mut iced::Renderer,
    request: FocusRequest,
) {
    // Mirrors `TickWrap::update` in `renderer/devtools.rs`: focus first, then select_all.
    let select_op = request.select_all_operation::<()>();
    let mut focus_op = request.operation::<()>();
    ui.operate(renderer, &mut focus_op);
    if let Some(mut sel) = select_op {
        ui.operate(renderer, &mut sel);
    }
}

fn type_char(
    ui: &mut UserInterface<'_, TestMsg, iced::Theme, iced::Renderer>,
    renderer: &mut iced::Renderer,
    ch: &str,
) -> Vec<TestMsg> {
    let mut messages = Vec::new();
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character(ch.into()),
        modified_key: Key::Character(ch.into()),
        physical_key: Physical::Code(Code::KeyX),
        location: Location::Standard,
        modifiers: Modifiers::default(),
        text: Some(ch.into()),
        repeat: false,
    });
    let _ = ui.update(
        &[event],
        mouse::Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    messages
}

fn reset_focus_state() {
    report_input_focus_status(&fallback_id(ADDR_PLACEHOLDER), false);
    report_input_focus_status(&fallback_id(SEARCH_PLACEHOLDER), false);
}

#[test]
fn plan143_v03_ctrl_l_focus_select_all_replaces_existing_text() {
    let _lock = FOCUS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_focus_state();
    let started = Instant::now();

    let mut app = OmniboxApp::new("https://example.test/old");
    let addr_id = fallback_id(ADDR_PLACEHOLDER);
    let mut renderer = new_renderer();
    let size = Size::new(800.0, 200.0);

    let mut ui = UserInterface::build(
        app.view_iced(),
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );
    draw_frame(&mut ui, &mut renderer);
    assert!(
        !is_input_focused(&addr_id),
        "address input must start unfocused"
    );

    // Trigger Ctrl+L through Component::key_message -> on -> take_focus_request.
    let key_msg = app.key_message("Ctrl+L").expect("Ctrl+L binding");
    app.on(key_msg);
    let req = app.take_focus_request().expect("FocusRequest from Ctrl+L");
    assert!(req.select_all(), "Ctrl+L request must enable select_all");
    assert!(app.take_focus_request().is_none(), "request consumed once");

    apply_focus_request(&mut ui, &mut renderer, req);
    draw_frame(&mut ui, &mut renderer);
    assert!(
        is_input_focused(&addr_id),
        "drawing after Ctrl+L focus operation must report actual focus on address input"
    );

    // One typed character must replace the entire previously selected address.
    let msgs = type_char(&mut ui, &mut renderer, "x");
    assert_eq!(
        msgs,
        vec![TestMsg::AddressChanged("x".to_string())],
        "select_all must cover the full existing URL so one keystroke replaces it"
    );

    reset_focus_state();
    eprintln!(
        "plan143_v03_ctrl_l_focus_select_all_replaces_existing_text elapsed: {:?}",
        started.elapsed()
    );
}

#[test]
fn plan143_v03_ordinary_focus_appends_and_stale_epoch_is_noop() {
    let _lock = FOCUS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_focus_state();
    let started = Instant::now();

    let app = OmniboxApp::new("https://example.test/old");
    let addr_id = fallback_id(ADDR_PLACEHOLDER);
    let mut renderer = new_renderer();
    let size = Size::new(800.0, 200.0);

    let mut ui = UserInterface::build(
        app.view_iced(),
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );
    draw_frame(&mut ui, &mut renderer);

    // 1. Stale frame epoch: request created for epoch=1, then epoch advances to 2 before operate.
    let stale_req = FocusRequest::new(addr_id.clone(), Arc::clone(&app.focus_epoch), 1)
        .with_select_all();
    app.focus_epoch.store(2, Ordering::Release);
    apply_focus_request(&mut ui, &mut renderer, stale_req);
    draw_frame(&mut ui, &mut renderer);
    assert!(
        !is_input_focused(&addr_id),
        "stale epoch focus request must not focus the address input"
    );
    let stale_msgs = type_char(&mut ui, &mut renderer, "z");
    assert!(
        stale_msgs.is_empty(),
        "typing after a stale epoch focus request must produce no input messages: {stale_msgs:?}"
    );

    // 2. Ordinary focus (without select_all): focuses at end and typing appends.
    let plain_req = FocusRequest::new(addr_id.clone(), Arc::clone(&app.focus_epoch), 2);
    assert!(!plain_req.select_all());
    assert!(plain_req.select_all_operation::<()>().is_none());
    apply_focus_request(&mut ui, &mut renderer, plain_req);
    draw_frame(&mut ui, &mut renderer);
    assert!(
        is_input_focused(&addr_id),
        "ordinary focus request must focus the address input"
    );
    let plain_msgs = type_char(&mut ui, &mut renderer, "!");
    assert_eq!(
        plain_msgs,
        vec![TestMsg::AddressChanged("https://example.test/old!".to_string())],
        "ordinary focus must append at cursor end instead of replacing existing text"
    );

    reset_focus_state();
    eprintln!(
        "plan143_v03_ordinary_focus_appends_and_stale_epoch_is_noop elapsed: {:?}",
        started.elapsed()
    );
}

#[test]
fn plan143_v03_focus_status_clears_on_takeover_blur_and_unmount() {
    let _lock = FOCUS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_focus_state();
    let started = Instant::now();

    let mut app = OmniboxApp::new("https://example.test/page");
    let addr_id = fallback_id(ADDR_PLACEHOLDER);
    let search_id = fallback_id(SEARCH_PLACEHOLDER);
    let mut renderer = new_renderer();
    let size = Size::new(800.0, 200.0);

    let mut ui = UserInterface::build(
        app.view_iced(),
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );

    // 1. Focus address input.
    let req_addr = FocusRequest::new(addr_id.clone(), Arc::clone(&app.focus_epoch), 1);
    apply_focus_request(&mut ui, &mut renderer, req_addr);
    draw_frame(&mut ui, &mut renderer);
    assert!(is_input_focused(&addr_id));
    assert!(!is_input_focused(&search_id));

    // 2. Another control (search input) takes focus.
    let req_search = FocusRequest::new(search_id.clone(), Arc::clone(&app.focus_epoch), 1);
    apply_focus_request(&mut ui, &mut renderer, req_search);
    draw_frame(&mut ui, &mut renderer);
    assert!(
        !is_input_focused(&addr_id),
        "previous input must lose focus when another input takes over"
    );
    assert!(is_input_focused(&search_id));

    // 3. Stale unfocus does not clear focus; current unfocus blurs active input.
    let modal_gen = Arc::new(AtomicU64::new(5));
    let mut stale_unfocus = guarded_unfocus::<()>(Arc::clone(&modal_gen), 4);
    ui.operate(&mut renderer, &mut stale_unfocus);
    draw_frame(&mut ui, &mut renderer);
    assert!(
        is_input_focused(&search_id),
        "stale guarded_unfocus must not clear active input focus"
    );
    let mut active_unfocus = guarded_unfocus::<()>(modal_gen, 5);
    ui.operate(&mut renderer, &mut active_unfocus);
    draw_frame(&mut ui, &mut renderer);
    assert!(
        !is_input_focused(&search_id),
        "active guarded_unfocus must clear focus on blur"
    );

    // 4. Focus address input, then switch/replace view so address input is unmounted.
    let req_addr_again = FocusRequest::new(addr_id.clone(), Arc::clone(&app.focus_epoch), 1);
    apply_focus_request(&mut ui, &mut renderer, req_addr_again);
    draw_frame(&mut ui, &mut renderer);
    assert!(is_input_focused(&addr_id));

    let cache = ui.into_cache();
    app.show_address = false;
    let mut ui_after_switch =
        UserInterface::build(app.view_iced(), size, cache, &mut renderer);
    assert!(
        !is_input_focused(&addr_id),
        "removing the focused input on view/page switch must invalidate stale focus immediately"
    );
    draw_frame(&mut ui_after_switch, &mut renderer);
    assert!(!is_input_focused(&addr_id));

    reset_focus_state();
    eprintln!(
        "plan143_v03_focus_status_clears_on_takeover_blur_and_unmount elapsed: {:?}",
        started.elapsed()
    );
}

#[cfg(feature = "ace-bridge")]
#[test]
fn plan143_v02_selected_package_view_is_public_and_empty_without_session() {
    let started = Instant::now();
    // External crate can call `selected_package_view` directly; with no selected session
    // it returns `None` rather than fabricating fallback content.
    let view = auto_ui_runtime::ui::ace_node_desktop::selected_package_view();
    assert!(
        view.is_none(),
        "selected_package_view must return None when no package session is selected"
    );
    eprintln!(
        "plan143_v02_selected_package_view_is_public_and_empty_without_session elapsed: {:?}",
        started.elapsed()
    );
}
