//! PLAN-252 (M3 W2 B04): Unix standalone RQHost, permission/endpoint hardening,
//! multi-client adoption & isolation, invalid-frame rejection, and exit-on-EOF lifecycle.

use std::sync::atomic::{AtomicU64, Ordering};

use auto_ui_runtime::ui::component::Component;
use auto_ui_runtime::ui::desktop_protocol::client_runtime::{
    run_client_session_v2, ClientConfig, ClientExit,
};
use auto_ui_runtime::ui::desktop_protocol::endpoint::HostState;
use auto_ui_runtime::ui::desktop_protocol::headless::HeadlessFrameSource;
use auto_ui_runtime::ui::desktop_protocol::message::{
    DrawList, DrawOp, FrameMsg, HandshakeMsg, ProtocolMsg, Rgba8, WRect,
};
use auto_ui_runtime::ui::desktop_protocol::rqhost::{adopt, adopt_one, RqIds, RqServe};
use auto_ui_runtime::ui::desktop_protocol::shm::{draw_list_from_slot_payload, SharedFrameBuffer};
use auto_ui_runtime::ui::desktop_protocol::transport::{
    try_claim_pipe, TransportError, CLAIM_DENIED_MARKER,
};
use auto_ui_runtime::ui::desktop_protocol::PROTOCOL_VERSION;
use auto_ui_runtime::ui::view::View;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_name(tag: &str) -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("p252-{tag}-{}-{n}", std::process::id())
}

#[derive(Debug, Default)]
struct DummyWidget;

#[derive(Clone, Debug)]
struct DummyMsg;

impl Component for DummyWidget {
    type Msg = DummyMsg;
    fn on(&mut self, _msg: Self::Msg) {}
    fn view(&self) -> View<Self::Msg> {
        View::col().child(View::text("plan252")).build()
    }
}

fn sample_hello(app_name: &str, title: &str) -> ProtocolMsg {
    ProtocolMsg::Handshake(HandshakeMsg::Hello {
        version: PROTOCOL_VERSION,
        app_name: app_name.into(),
        title: title.into(),
        icon: None,
        width: 480.0,
        height: 320.0,
        fonts: vec![],
        surfaces: Vec::new(),
        theme_caps: Vec::new(),
    })
}

#[test]
fn v01_single_instance_claim_denies_duplicate_and_releases_on_drop() {
    let pipe = unique_name("claim");
    let first = try_claim_pipe(&pipe).expect("first instance claim succeeds");
    match try_claim_pipe(&pipe) {
        Err(TransportError::Io(marker)) => assert_eq!(marker, CLAIM_DENIED_MARKER),
        Ok(_) => panic!("duplicate claim must fail while first claim is held"),
        Err(other) => panic!("expected claim denied marker, got {other:?}"),
    }
    drop(first);
    let reclaimed = try_claim_pipe(&pipe).expect("claim succeeds after owner drops");
    drop(reclaimed);
}

#[test]
fn v02_shared_frame_and_invalid_payload_preserves_last_valid_frame() {
    let shm_name = unique_name("shm");
    let host_buf = SharedFrameBuffer::create(&shm_name, 2, 4096).expect("create shared buffer");
    let app_buf = SharedFrameBuffer::open(&shm_name, 2, 4096).expect("open shared buffer");

    let valid = DrawList {
        clear: Some(Rgba8::new(12, 34, 56, 255)),
        ops: vec![DrawOp::Quad {
            rect: WRect {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 40.0,
            },
            color: Rgba8::new(255, 255, 255, 255),
        }],
    };
    let mut bytes = Vec::new();
    valid.encode(&mut bytes);

    app_buf.write_slot(0, &bytes).expect("write valid frame slot 0");
    let decoded = draw_list_from_slot_payload(&host_buf.read_slot(0).expect("read slot 0"))
        .expect("valid DrawList decodes");
    assert_eq!(decoded, valid);

    // Invalid payload in slot 1 rejects decoding while slot 0 retains the last valid frame.
    app_buf
        .write_slot(1, &[0xFF, 0xFE, 0x01, 0x99])
        .expect("write malformed payload into slot 1");
    assert!(
        draw_list_from_slot_payload(&host_buf.read_slot(1).expect("read slot 1")).is_err(),
        "corrupted payload must reject cleanly"
    );
    let retained = draw_list_from_slot_payload(&host_buf.read_slot(0).expect("re-read slot 0"))
        .expect("last valid frame must stay intact");
    assert_eq!(retained, valid);
}

#[test]
fn v04_two_clients_isolated_and_eof_disconnect_exits_cleanly() {
    let pipe = unique_name("multi");
    let (serve, _claim) = RqServe::start(&pipe).expect("RqServe::start");
    let mut ids = RqIds::default();

    // Adopt client A (`counter-a`) directly to HostState::Active.
    let (_, mut end_a) = adopt(&pipe, "counter-a", 3000).expect("adopt counter-a");
    end_a.send(&sample_hello("counter-a", "Counter A")).unwrap();
    let (_, host_end_a) = {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if let Some(item) = serve.pending.lock().unwrap().pop() {
                break item;
            }
            assert!(std::time::Instant::now() < deadline, "counter-a pending timeout");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let (client_a, _) = adopt_one("counter-a".into(), host_end_a, &mut ids, 3000)
        .expect("adopt_one counter-a");
    assert_eq!(client_a.inner.endpoint.state, HostState::Active);
    assert!(matches!(
        end_a.recv_wait(2000),
        Some(Ok(ProtocolMsg::Handshake(HandshakeMsg::Welcome { .. })))
    ));
    assert!(matches!(
        end_a.recv_wait(2000),
        Some(Ok(ProtocolMsg::Frame(FrameMsg::BufferAlloc { .. })))
    ));

    // Adopt client B (`counter-b`) and drive real `run_client_session_v2` (exit-on-EOF).
    let (_, end_b) = adopt(&pipe, "counter-b", 3000).expect("adopt counter-b");
    let client_b_handle = std::thread::spawn(move || {
        let source = HeadlessFrameSource::new(DummyWidget, 480.0, 320.0);
        let config = ClientConfig {
            app_name: "counter-b".into(),
            title: "Counter B".into(),
            width: 480.0,
            height: 320.0,
        };
        let (exit, _source) = run_client_session_v2(end_b, source, config, None);
        exit
    });

    let (_, host_end_b) = {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if let Some(item) = serve.pending.lock().unwrap().pop() {
                break item;
            }
            assert!(std::time::Instant::now() < deadline, "counter-b pending timeout");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let (client_b, _) = adopt_one("counter-b".into(), host_end_b, &mut ids, 3000)
        .expect("adopt_one counter-b");
    assert_eq!(client_b.inner.endpoint.state, HostState::Active);
    assert_ne!(
        client_a.inner.endpoint.surface, client_b.inner.endpoint.surface,
        "distinct clients must allocate distinct SHM surfaces"
    );

    // Close client A; client B must remain healthy, then close host side of B -> clean exit-on-EOF.
    drop(end_a);
    drop(client_a);
    std::thread::sleep(std::time::Duration::from_millis(40));
    drop(client_b);
    let exit_b = client_b_handle.join().expect("client B join");
    assert!(
        matches!(exit_b, ClientExit::HostLost),
        "dropping host end must exit-on-EOF via HostLost, got {exit_b:?}"
    );

    serve.stop(&pipe);
}

#[cfg(unix)]
#[test]
fn v01_unix_runtime_root_and_segment_perms_and_sweep() {
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
    use auto_ui_runtime::ui::desktop_protocol::linux_ipc::{runtime_root, seg_path, sweep_stale_segments};

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ENV_LOCK.lock().unwrap();
    let prev = std::env::var_os("XDG_RUNTIME_DIR");

    let base = tempfile::tempdir().unwrap();
    let bad = base.path().join("bad-755");
    std::fs::create_dir(&bad).unwrap();
    std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &bad);
    assert!(runtime_root().is_err());

    let link = base.path().join("bad-link");
    symlink(&bad, &link).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &link);
    assert!(runtime_root().is_err());

    let good = base.path().join("good-700");
    std::fs::create_dir(&good).unwrap();
    std::fs::set_permissions(&good, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &good);

    let root = runtime_root().expect("0700 XDG_RUNTIME_DIR succeeds");
    assert_eq!(std::fs::metadata(&root).unwrap().mode() & 0o777, 0o700);

    let seg_name = unique_name("privseg");
    let _buf = SharedFrameBuffer::create(&seg_name, 2, 4096).expect("create shm segment");
    let seg_file = seg_path(&seg_name).unwrap();
    assert_eq!(std::fs::metadata(&seg_file).unwrap().mode() & 0o777, 0o600);

    // Dead PID segment removed, live PID segment kept.
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let dead_pid = child.id();
    child.wait().unwrap();
    let dead_seg = root.join(format!("autodesk-shm-{dead_pid}-1.seg"));
    let live_seg = root.join(format!("autodesk-shm-{}-1.seg", std::process::id()));
    std::fs::write(&dead_seg, b"dead").unwrap();
    std::fs::write(&live_seg, b"live").unwrap();
    let removed = sweep_stale_segments(&root);
    assert!(removed >= 1);
    assert!(!dead_seg.exists());
    assert!(live_seg.exists());
    let _ = std::fs::remove_file(&live_seg);

    match prev {
        Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
        None => std::env::remove_var("XDG_RUNTIME_DIR"),
    }
}
