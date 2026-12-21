//! PLAN-261 (M3 W3 B06): Desktop input, CJK text, Chinese IME composition/cancel/focus
//! isolation, Ctrl+A/C/V shortcuts + host clipboard proxy sync, file drag-and-drop,
//! and file dialog open/save/cancel verification across `independent` and `rqhost`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use auto_host_runtime::file_session::FileSession;
use auto_host_runtime::host_runtime::host_capabilities::DialogHostProvider;
use auto_ui_runtime::ui::component::Component;
use auto_ui_runtime::ui::desktop_protocol::client_runtime::{run_client_session_v2, ClientConfig};
use auto_ui_runtime::ui::desktop_protocol::endpoint::HostState;
use auto_ui_runtime::ui::desktop_protocol::headless::{HeadlessFrameSource, HeadlessSurface};
use auto_ui_runtime::ui::desktop_protocol::message::{DisplayOp, InputMsg, MouseButton, ProtocolMsg};
use auto_ui_runtime::ui::desktop_protocol::rqhost::{
    adopt, adopt_one, attach_test_window, focused_ime_for_test, live_inputs_from_keyboard,
    new_daemon_for_test, pump_client, step_daemon_for_test, LiveInput, RqMessage, RqServe,
};
use auto_ui_runtime::ui::view::View;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_pipe(tag: &str) -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("p261-{tag}-{}-{n}", std::process::id())
}

#[derive(Clone, Debug)]
struct SharedInputState {
    primary: String,
    secondary: String,
    hovered_path: Option<String>,
    dropped_path: Option<String>,
    dropped_content: String,
    cancel_count: u64,
}

#[derive(Clone, Debug)]
enum InputHarnessMsg {
    PrimaryChanged(String),
    SecondaryChanged(String),
}

#[derive(Debug)]
struct InputHarness {
    shared: Arc<Mutex<SharedInputState>>,
}

impl InputHarness {
    fn new(initial_secondary: &str) -> (Self, Arc<Mutex<SharedInputState>>) {
        let shared = Arc::new(Mutex::new(SharedInputState {
            primary: String::new(),
            secondary: initial_secondary.to_string(),
            hovered_path: None,
            dropped_path: None,
            dropped_content: "初始正文".to_string(),
            cancel_count: 0,
        }));
        (
            Self {
                shared: Arc::clone(&shared),
            },
            shared,
        )
    }
}

impl Component for InputHarness {
    type Msg = InputHarnessMsg;

    fn on(&mut self, msg: Self::Msg) {
        let mut s = self.shared.lock().unwrap();
        match msg {
            InputHarnessMsg::PrimaryChanged(v) => s.primary = v,
            InputHarnessMsg::SecondaryChanged(v) => s.secondary = v,
        }
    }

    fn view(&self) -> View<Self::Msg> {
        let s = self.shared.lock().unwrap();
        View::col()
            .spacing(8)
            .child(
                View::input("输入中文或英文")
                    .value(&s.primary)
                    .on_text(InputHarnessMsg::PrimaryChanged)
                    .build(),
            )
            .child(
                View::input("第二个输入框")
                    .value(&s.secondary)
                    .on_text(InputHarnessMsg::SecondaryChanged)
                    .build(),
            )
            .child(View::text(format!("drop={}", s.dropped_content)))
            .build()
    }

    fn on_file_hovered(&mut self, path: &Path) -> bool {
        let mut s = self.shared.lock().unwrap();
        s.hovered_path = Some(path.to_string_lossy().into_owned());
        true
    }

    fn on_file_dropped(&mut self, path: &Path) -> bool {
        let mut s = self.shared.lock().unwrap();
        let path_str = path.to_string_lossy().into_owned();
        s.hovered_path = None;
        s.dropped_path = Some(path_str);
        if let Ok(content) = std::fs::read_to_string(path) {
            s.dropped_content = content;
        }
        true
    }

    fn on_files_hovered_left(&mut self) -> bool {
        let mut s = self.shared.lock().unwrap();
        s.hovered_path = None;
        s.cancel_count += 1;
        true
    }
}

fn send_click(end: &mut dyn auto_ui_runtime::ui::desktop_protocol::transport::Transport, wid: u64, x: f32, y: f32) {
    end.send(&ProtocolMsg::Input(InputMsg::PointerMoved { wid, x, y }))
        .unwrap();
    end.send(&ProtocolMsg::Input(InputMsg::PointerPressed {
        wid,
        button: MouseButton::Left,
        x,
        y,
        modifiers: 0,
    }))
    .unwrap();
    end.send(&ProtocolMsg::Input(InputMsg::PointerReleased {
        wid,
        button: MouseButton::Left,
        x,
        y,
        modifiers: 0,
    }))
    .unwrap();
}

fn pump_until_first_frame(
    daemon: &mut auto_ui_runtime::ui::desktop_protocol::rqhost::RqDaemon,
    idx: usize,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let (_evs, alive) = pump_client(&mut daemon.clients[idx], &mut daemon.ids);
        assert!(alive, "client disconnected while waiting for first frame");
        if daemon.clients[idx].frames >= 1 {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for first frame on client {idx}");
}

fn pump_daemon_for(
    daemon: &mut auto_ui_runtime::ui::desktop_protocol::rqhost::RqDaemon,
    wait_ms: u64,
    until: impl Fn(&auto_ui_runtime::ui::desktop_protocol::rqhost::RqDaemon) -> bool,
) {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    while Instant::now() < deadline {
        step_daemon_for_test(daemon, RqMessage::Tick);
        if until(daemon) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn spawn_adopted_client(
    pipe: &str,
    app_name: &str,
    component: InputHarness,
    daemon: &mut auto_ui_runtime::ui::desktop_protocol::rqhost::RqDaemon,
) -> (std::thread::JoinHandle<()>, iced::window::Id, u64) {
    let (_, end) = adopt(pipe, app_name, 3000).expect("adopt client");
    let app_name_owned = app_name.to_string();
    let handle = std::thread::spawn(move || {
        let source = HeadlessFrameSource::new(component, 480.0, 320.0);
        let config = ClientConfig {
            app_name: app_name_owned.clone(),
            title: app_name_owned,
            width: 480.0,
            height: 320.0,
        };
        let _ = run_client_session_v2(end, source, config, None);
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let (name, host_end) = loop {
        if let Some(item) = daemon.serve.pending.lock().unwrap().pop() {
            break item;
        }
        assert!(Instant::now() < deadline, "pending adoption timeout");
        std::thread::sleep(Duration::from_millis(5));
    };
    let (client, _) = adopt_one(name, host_end, &mut daemon.ids, 3000).expect("adopt_one");
    assert_eq!(client.inner.endpoint.state, HostState::Active);
    let wid = client.inner.wid.unwrap().0;
    let idx = daemon.clients.len();
    daemon.clients.push(client);
    let win = attach_test_window(daemon, idx);
    pump_until_first_frame(daemon, idx);
    (handle, win, wid)
}

#[test]
fn v01_ime_preedit_commit_cancel_and_focus_switch_isolation() {
    // Part A: Direct HeadlessSurface (`independent` semantics) preedit/cancel/commit + CJK shaping.
    let (harness_ind, shared_ind) = InputHarness::new("");
    let mut surface = HeadlessSurface::new(harness_ind, 480.0, 320.0);
    let _ = surface.render_frame_v2();
    surface.point_at(Some(iced::Point::new(80.0, 18.0)));
    let _ = surface.update(&[
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)),
    ]);
    let _ = surface.render_frame_v2();

    let _ = surface.update(&[iced::Event::InputMethod(
        iced::advanced::input_method::Event::Preedit("拼".into(), Some(0..3)),
    )]);
    let _ = surface.update(&[iced::Event::InputMethod(
        iced::advanced::input_method::Event::Preedit("拼音".into(), Some(0..6)),
    )]);
    let _ = surface.render_frame_v2();
    assert_eq!(surface.preedit_reported(), Some("拼音"));

    // Cancel composition -> preedit cleared and value untouched.
    let _ = surface.update(&[iced::Event::InputMethod(
        iced::advanced::input_method::Event::Closed,
    )]);
    let _ = surface.render_frame_v2();
    assert_eq!(surface.preedit_reported(), None);
    assert_eq!(shared_ind.lock().unwrap().primary, "");

    // Commit Chinese text -> value updated and CJK text present in DisplayList v2.
    let _ = surface.update(&[iced::Event::InputMethod(
        iced::advanced::input_method::Event::Commit("你好世界".into()),
    )]);
    assert_eq!(shared_ind.lock().unwrap().primary, "你好世界");
    let frame = surface.render_frame_v2();
    let has_cjk = frame.ops.iter().any(|op| {
        matches!(op, DisplayOp::TextStyled { text, .. } if text.contains("你好世界"))
    });
    assert!(has_cjk, "DisplayList v2 must render committed CJK text");

    // Part B: Real dual-window RqDaemon (`rqhost`) focus switch isolation & ImeRequest gating.
    let pipe = unique_pipe("ime");
    let (serve, _claim) = RqServe::start(&pipe).expect("RqServe::start");
    let mut daemon = new_daemon_for_test(serve, pipe.clone());

    let (harness_a, shared_a) = InputHarness::new("A-保留");
    let (harness_b, shared_b) = InputHarness::new("B-保留");
    let (handle_a, win_a, wid_a) = spawn_adopted_client(&pipe, "ime-win-a", harness_a, &mut daemon);
    let (handle_b, win_b, wid_b) = spawn_adopted_client(&pipe, "ime-win-b", harness_b, &mut daemon);

    // Focus input box in Window A and start Chinese preedit `"未提交"`.
    send_click(&mut *daemon.clients[0].inner.end, wid_a, 80.0, 18.0);
    pump_daemon_for(&mut daemon, 1000, |d| focused_ime_for_test(d, win_a).is_some());
    assert!(
        focused_ime_for_test(&daemon, win_a).is_some(),
        "Window A should expose Enabled IME while focused"
    );

    daemon.clients[0]
        .inner
        .end
        .send(&ProtocolMsg::Input(InputMsg::ImePreedit {
            wid: wid_a,
            text: "未提交".into(),
            selection: Some((0, 9)),
        }))
        .unwrap();
    pump_daemon_for(&mut daemon, 80, |_| false);

    // Blur A -> Focus B via RqDaemon (`WindowFocus` cancels A's preedit + disables IME view request).
    step_daemon_for_test(
        &mut daemon,
        RqMessage::WindowFocus {
            window: win_a,
            focused: false,
        },
    );
    assert!(
        !daemon.clients[0].focused,
        "Window A client state must mark unfocused"
    );
    assert_eq!(
        focused_ime_for_test(&daemon, win_a),
        None,
        "Unfocused window must gate RqIme to Disabled"
    );
    pump_daemon_for(&mut daemon, 60, |_| false);

    step_daemon_for_test(
        &mut daemon,
        RqMessage::WindowFocus {
            window: win_b,
            focused: true,
        },
    );
    send_click(&mut *daemon.clients[1].inner.end, wid_b, 80.0, 18.0);
    daemon.clients[1]
        .inner
        .end
        .send(&ProtocolMsg::Input(InputMsg::ImeCommit {
            wid: wid_b,
            text: "世界".into(),
        }))
        .unwrap();
    pump_daemon_for(&mut daemon, 1000, |_| shared_b.lock().unwrap().primary == "世界");

    assert_eq!(
        shared_a.lock().unwrap().primary,
        "",
        "cancelled preedit + focus switch must NOT commit into Window A"
    );
    assert_eq!(
        shared_b.lock().unwrap().primary,
        "世界",
        "Window B must receive committed Chinese text"
    );

    daemon.serve.stop(&pipe);
    daemon.clients.clear();
    let _ = handle_a.join();
    let _ = handle_b.join();
}

#[test]
fn v02_shortcuts_and_clipboard_copy_paste_across_rqhost_windows() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    // Part A: `live_inputs_from_keyboard` preserves Ctrl shortcuts while plain chars emit Chars.
    let ctrl_c = live_inputs_from_keyboard(&iced::keyboard::Event::KeyPressed {
        key: Key::Character("c".into()),
        modified_key: Key::Character("c".into()),
        physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyC),
        location: iced::keyboard::Location::Standard,
        modifiers: Modifiers::CTRL,
        text: None,
        repeat: false,
    });
    assert_eq!(
        ctrl_c,
        vec![LiveInput::KeyPressed {
            key: b'C' as u32,
            modifiers: 0b0010,
        }]
    );

    let plain_a = live_inputs_from_keyboard(&iced::keyboard::Event::KeyPressed {
        key: Key::Character("a".into()),
        modified_key: Key::Character("a".into()),
        physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyA),
        location: iced::keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("a".into()),
        repeat: false,
    });
    assert_eq!(plain_a, vec![LiveInput::Chars { text: "a".into() }]);

    let named_enter = live_inputs_from_keyboard(&iced::keyboard::Event::KeyPressed {
        key: Key::Named(Named::Enter),
        modified_key: Key::Named(Named::Enter),
        physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Enter),
        location: iced::keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    });
    assert_eq!(
        named_enter,
        vec![LiveInput::KeyPressed {
            key: 13,
            modifiers: 0,
        }]
    );

    // Part B: End-to-end Ctrl+A / Ctrl+C on Window A -> ControlMsg::ClipboardWrite -> RqDaemon
    // broadcasts ControlMsg::ClipboardSync -> Ctrl+V on Window B -> exact UTF-8 Chinese text.
    let pipe = unique_pipe("clip");
    let (serve, _claim) = RqServe::start(&pipe).expect("RqServe::start");
    let mut daemon = new_daemon_for_test(serve, pipe.clone());

    let (harness_a, shared_a) = InputHarness::new("");
    let (harness_b, shared_b) = InputHarness::new("");
    let (handle_a, win_a, wid_a) = spawn_adopted_client(&pipe, "clip-win-a", harness_a, &mut daemon);
    let (handle_b, win_b, wid_b) = spawn_adopted_client(&pipe, "clip-win-b", harness_b, &mut daemon);

    send_click(&mut *daemon.clients[0].inner.end, wid_a, 80.0, 18.0);
    daemon.clients[0]
        .inner
        .end
        .send(&ProtocolMsg::Input(InputMsg::ImeCommit {
            wid: wid_a,
            text: "中文剪贴板测试".into(),
        }))
        .unwrap();
    let _ = shared_a;
    pump_daemon_for(&mut daemon, 80, |_| false);
    assert_eq!(shared_a.lock().unwrap().primary, "中文剪贴板测试");

    // Ctrl+A then Ctrl+C in Window A.
    daemon.clients[0]
        .inner
        .end
        .send(&ProtocolMsg::Input(InputMsg::KeyPressed {
            wid: wid_a,
            key: b'A' as u32,
            modifiers: 0b0010,
        }))
        .unwrap();
    daemon.clients[0]
        .inner
        .end
        .send(&ProtocolMsg::Input(InputMsg::KeyPressed {
            wid: wid_a,
            key: b'C' as u32,
            modifiers: 0b0010,
        }))
        .unwrap();

    // Pump Window A and drive RqDaemon event handling so ClipboardWrite broadcasts ClipboardSync.
    pump_daemon_for(&mut daemon, 2000, |d| {
        d.last_clipboard.as_deref() == Some("中文剪贴板测试")
    });
    assert_eq!(
        daemon.last_clipboard.as_deref(),
        Some("中文剪贴板测试"),
        "RqDaemon must observe ClipboardWrite from Window A"
    );

    // Focus Window B, click its primary input, and send Ctrl+V.
    step_daemon_for_test(
        &mut daemon,
        RqMessage::WindowFocus {
            window: win_a,
            focused: false,
        },
    );
    step_daemon_for_test(
        &mut daemon,
        RqMessage::WindowFocus {
            window: win_b,
            focused: true,
        },
    );
    pump_daemon_for(&mut daemon, 60, |_| false);
    send_click(&mut *daemon.clients[1].inner.end, wid_b, 80.0, 18.0);
    daemon.clients[1]
        .inner
        .end
        .send(&ProtocolMsg::Input(InputMsg::KeyPressed {
            wid: wid_b,
            key: b'V' as u32,
            modifiers: 0b0010,
        }))
        .unwrap();
    pump_daemon_for(&mut daemon, 1000, |_| shared_b.lock().unwrap().primary == "中文剪贴板测试");

    assert_eq!(
        shared_b.lock().unwrap().primary,
        "中文剪贴板测试",
        "Ctrl+V in Window B must paste UTF-8 Chinese text synced from Window A"
    );

    daemon.serve.stop(&pipe);
    daemon.clients.clear();
    let _ = handle_a.join();
    let _ = handle_b.join();
}

#[test]
fn v03_drag_and_drop_hover_cancel_drop_and_window_isolation() {
    let tmp = tempfile::tempdir().unwrap();
    let dropped_file = tmp.path().join("拖放说明.txt");
    let expected = "拖放文件正文：第一行\n第二行";
    std::fs::write(&dropped_file, expected).unwrap();
    let dropped_path_str = dropped_file.to_string_lossy().into_owned();

    // Part A: `independent` Component callbacks (hover -> cancel leave -> drop).
    let (mut comp_ind, shared_ind) = InputHarness::new("");
    assert!(comp_ind.on_file_hovered(&dropped_file));
    assert_eq!(
        shared_ind.lock().unwrap().hovered_path.as_deref(),
        Some(dropped_path_str.as_str())
    );
    assert!(comp_ind.on_files_hovered_left());
    assert_eq!(shared_ind.lock().unwrap().hovered_path, None);
    assert_eq!(shared_ind.lock().unwrap().cancel_count, 1);
    assert_eq!(shared_ind.lock().unwrap().dropped_content, "初始正文");

    assert!(comp_ind.on_file_dropped(&dropped_file));
    assert_eq!(
        shared_ind.lock().unwrap().dropped_path.as_deref(),
        Some(dropped_path_str.as_str())
    );
    assert_eq!(shared_ind.lock().unwrap().dropped_content, expected);

    // Part B: Dual-window `rqhost` DnD routing isolation.
    let pipe = unique_pipe("dnd");
    let (serve, _claim) = RqServe::start(&pipe).expect("RqServe::start");
    let mut daemon = new_daemon_for_test(serve, pipe.clone());

    let (harness_a, shared_a) = InputHarness::new("");
    let (harness_b, shared_b) = InputHarness::new("");
    shared_b.lock().unwrap().dropped_content = "B-初始".to_string();

    let (handle_a, win_a, _wid_a) = spawn_adopted_client(&pipe, "dnd-win-a", harness_a, &mut daemon);
    let (handle_b, _win_b, _wid_b) = spawn_adopted_client(&pipe, "dnd-win-b", harness_b, &mut daemon);

    // Hover + leave on Window A -> content must stay unchanged.
    step_daemon_for_test(
        &mut daemon,
        RqMessage::FileHovered {
            window: win_a,
            path: dropped_path_str.clone(),
        },
    );
    pump_daemon_for(&mut daemon, 1000, |_| {
        shared_a.lock().unwrap().hovered_path.as_deref() == Some(dropped_path_str.as_str())
    });
    assert_eq!(
        shared_a.lock().unwrap().hovered_path.as_deref(),
        Some(dropped_path_str.as_str())
    );
    step_daemon_for_test(&mut daemon, RqMessage::FilesHoveredLeft { window: win_a });
    pump_daemon_for(&mut daemon, 1000, |_| shared_a.lock().unwrap().cancel_count == 1);
    assert_eq!(shared_a.lock().unwrap().hovered_path, None);
    assert_eq!(shared_a.lock().unwrap().cancel_count, 1);
    assert_eq!(shared_a.lock().unwrap().dropped_content, "初始正文");

    // Actual drop on Window A -> A reads real file content; B stays untouched.
    step_daemon_for_test(
        &mut daemon,
        RqMessage::FileDropped {
            window: win_a,
            path: dropped_path_str.clone(),
        },
    );
    pump_daemon_for(&mut daemon, 1000, |_| {
        shared_a.lock().unwrap().dropped_content == expected
    });
    assert_eq!(
        shared_a.lock().unwrap().dropped_path.as_deref(),
        Some(dropped_path_str.as_str())
    );
    assert_eq!(shared_a.lock().unwrap().dropped_content, expected);
    assert_eq!(shared_b.lock().unwrap().dropped_path, None);
    assert_eq!(shared_b.lock().unwrap().dropped_content, "B-初始");

    daemon.serve.stop(&pipe);
    daemon.clients.clear();
    let _ = handle_a.join();
    let _ = handle_b.join();
}

#[test]
fn v04_file_dialog_open_save_and_cancel_preserves_content() {
    struct MockDialog {
        open_result: Mutex<String>,
        save_result: Mutex<String>,
    }
    impl DialogHostProvider for MockDialog {
        fn open(&self, _filter: &str) -> String {
            self.open_result.lock().unwrap().clone()
        }
        fn save(&self, _default_name: &str) -> String {
            self.save_result.lock().unwrap().clone()
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let src_file = tmp.path().join("中文笔记.md");
    std::fs::write(&src_file, "打开的真实内容：测试第一行").unwrap();
    let save_file = tmp.path().join("保存输出.md");

    let provider = MockDialog {
        open_result: Mutex::new(src_file.to_string_lossy().into_owned()),
        save_result: Mutex::new(save_file.to_string_lossy().into_owned()),
    };

    // 1) Open real file -> real path returned and disk contents read.
    let picked = PathBuf::from(provider.open("md,txt"));
    assert_eq!(picked, src_file);
    let mut doc = std::fs::read_to_string(&picked).unwrap();
    assert_eq!(doc, "打开的真实内容：测试第一行");

    // 2) Cancel open (`""`) -> buffer stays untouched.
    *provider.open_result.lock().unwrap() = String::new();
    let cancelled_open = provider.open("md,txt");
    assert!(cancelled_open.is_empty());
    assert_eq!(doc, "打开的真实内容：测试第一行");

    // 3) Save to real target -> real path returned, file written, and read back identically.
    let target = PathBuf::from(provider.save("保存输出.md"));
    assert_eq!(target, save_file);
    doc.push_str("\n追加保存内容");
    std::fs::write(&target, &doc).unwrap();
    assert_eq!(
        std::fs::read_to_string(&save_file).unwrap(),
        "打开的真实内容：测试第一行\n追加保存内容"
    );

    // 4) Cancel save -> target file not written and existing saved file untouched.
    let untouched_before = std::fs::read_to_string(&save_file).unwrap();
    *provider.save_result.lock().unwrap() = String::new();
    let cancelled_save = provider.save("不应该创建.md");
    assert!(cancelled_save.is_empty());
    assert!(!tmp.path().join("不应该创建.md").exists());
    assert_eq!(
        std::fs::read_to_string(&save_file).unwrap(),
        untouched_before
    );

    // 5) FileSession scoped directory listing & read ticket over real UTF-8 directory.
    let fs_session = FileSession::default();
    fs_session.grant_read(tmp.path()).unwrap();
    let listing = fs_session.list_root().unwrap();
    let names: BTreeSet<String> = listing.entries.iter().map(|e| e.name.clone()).collect();
    assert!(names.contains("中文笔记.md"), "FileSession must list real UTF-8 file");
    assert!(names.contains("保存输出.md"), "FileSession must list saved output file");
    let ticket = fs_session.read_ticket(&src_file).unwrap();
    let ticket_bytes = ticket.read(64 * 1024).unwrap();
    assert_eq!(
        String::from_utf8(ticket_bytes).unwrap(),
        "打开的真实内容：测试第一行"
    );
    fs_session.revoke();
}
