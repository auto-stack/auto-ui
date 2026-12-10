use std::sync::Arc;

use auto_ui_runtime::ui::desktop_protocol::{
    age_render_client::RenderClient,
    age_scene::{AgeMesh, AgeScene, CAP_AGE_SCENE},
    codec::Reader,
    endpoint::{AppEndpoint, FrameSource, ProtocolError},
    headless::HeadlessFrameSource,
    host::SurfaceStore,
    message::{CapabilitySet, DisplayList, DisplayOp, FrameMsg, ProtocolMsg, Rgba8, WRect},
    rqhost::{adopt_one_with_capabilities, composed_v2, pump_client, RqIds},
    shm::{display_list_from_slot_payload, SharedFrameBuffer},
    transport::{connect, listen},
};
use auto_ui_runtime::ui::{Component, View};

fn scene(generation: u64, register: bool) -> AgeScene {
    AgeScene {
        viewport: WRect::new(16.0, 76.0, 320.0, 220.0),
        mesh_generation: generation,
        mesh: register.then(|| {
            Arc::new(AgeMesh {
                vertices: vec![
                    [0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                    [0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                ],
                indices: vec![0, 1, 2],
                color: [0.2, 0.4, 0.6, 1.0],
            })
        }),
        transform: [1.0; 16],
        view_projection: [0.5; 16],
    }
}

fn receive(scene: AgeScene) -> DisplayList {
    let list = DisplayList {
        clear: None,
        ops: vec![DisplayOp::AgeScene(Box::new(scene))],
    };
    let mut bytes = Vec::new();
    list.encode(&mut bytes);
    let mut reader = Reader::new(&bytes);
    let decoded = DisplayList::decode(&mut reader).unwrap();
    reader.finish().unwrap();
    assert_eq!(list, decoded);
    decoded
}

#[test]
fn old_list_still_uses_version_two_and_old_host_rejects_age() {
    let mut surfaces = SurfaceStore::new();
    let id = surfaces.alloc(400.0, 320.0);
    let old = DisplayList {
        clear: Some(Rgba8 {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        }),
        ops: Vec::new(),
    };
    let mut wire = Vec::new();
    old.encode(&mut wire);
    assert_eq!(wire[0], 2);
    surfaces.compose_v2(id, 0, old.clone()).unwrap();
    let error = surfaces
        .compose_v2(id, 1, receive(scene(1, true)))
        .unwrap_err();
    assert!(error.to_string().contains(CAP_AGE_SCENE));
    assert_eq!(surfaces.front_v2(id), Some(&old));
}

#[test]
fn validated_mesh_survives_bad_frames_and_is_scoped_to_surface() {
    let mut surfaces = SurfaceStore::new();
    let mut caps = CapabilitySet::all_optional();
    caps.optional.push(CAP_AGE_SCENE.into());
    surfaces.set_capabilities(caps);
    let id = surfaces.alloc(400.0, 320.0);
    let front = receive(scene(2, true));
    surfaces.compose_v2(id, 0, front.clone()).unwrap();

    let mut bad_mesh = scene(3, true);
    Arc::make_mut(bad_mesh.mesh.as_mut().unwrap()).indices[0] = 3;
    assert!(surfaces
        .compose_v2(id, 1, receive(bad_mesh))
        .unwrap_err()
        .to_string()
        .contains("indices"));
    let mut bad_camera = scene(2, false);
    bad_camera.view_projection[0] = f32::INFINITY;
    assert!(surfaces
        .compose_v2(id, 1, receive(bad_camera))
        .unwrap_err()
        .to_string()
        .contains("camera"));
    assert!(surfaces
        .compose_v2(id, 1, receive(scene(1, false)))
        .unwrap_err()
        .to_string()
        .contains("stale"));
    assert_eq!(surfaces.front_v2(id), Some(&front));

    let mut next = scene(2, false);
    next.view_projection[0] = 2.0;
    surfaces.compose_v2(id, 1, receive(next)).unwrap();
    let previous_mesh = front.age_scene().unwrap().mesh.as_ref().unwrap();
    let updated = surfaces.front_v2(id).unwrap().age_scene().unwrap();
    assert_eq!(updated.view_projection[0], 2.0);
    assert!(Arc::ptr_eq(previous_mesh, updated.mesh.as_ref().unwrap()));

    assert!(surfaces.release(id));
    let reopened = surfaces.alloc(400.0, 320.0);
    assert!(surfaces
        .compose_v2(reopened, 0, receive(scene(2, false)))
        .is_err());
    surfaces
        .compose_v2(reopened, 0, receive(scene(2, true)))
        .unwrap();
}

#[derive(Debug)]
struct CameraFixture(AgeScene);

impl Component for CameraFixture {
    type Msg = ();

    fn on(&mut self, _: ()) {}

    fn view(&self) -> View<()> {
        View::col().build()
    }
}

#[cfg(windows)]
#[test]
fn rejected_shared_registration_returns_credit_and_is_retried() {
    let client = RenderClient::new(
        HeadlessFrameSource::new(CameraFixture(scene(1, true)), 400.0, 320.0),
        |fixture| &fixture.0,
    );
    let mut app = AppEndpoint::new(client, "age-camera", "age-camera", 400.0, 320.0);
    let pipe = format!("plan169-shared-registration-{}", std::process::id());
    let listener = listen(&pipe).unwrap();
    let mut app_end = connect(&pipe, 500).unwrap();
    let host_end = listener.wait_connect().unwrap();
    let mut caps = CapabilitySet::all_optional();
    caps.optional.push(CAP_AGE_SCENE.into());
    let mut ids = RqIds::default();
    app_end.send(&app.connect().unwrap()).unwrap();
    let (mut host, _) =
        adopt_one_with_capabilities("age-camera".into(), host_end, &mut ids, 500, caps).unwrap();
    let buffer = loop {
        let reply = app_end
            .recv_wait(500)
            .expect("host handshake reply")
            .unwrap();
        let buffer = if let ProtocolMsg::Frame(FrameMsg::BufferAlloc {
            shm: Some(name),
            slots,
            ..
        }) = &reply
        {
            Some(SharedFrameBuffer::open(name, *slots, 16384).unwrap())
        } else {
            None
        };
        for response in app.on_message(reply).unwrap() {
            app_end.send(&response).unwrap();
        }
        if let Some(buffer) = buffer {
            break buffer;
        }
    };

    // Reject an unknown tag, an invalid viewport, and a UI-only frame. The
    // last rejected frame must also preserve the first accepted front.
    for attempt in 0..5 {
        let frame = app.produce_frame_shared_v2(&buffer, None).unwrap();
        let ProtocolMsg::Frame(FrameMsg::FrameReadyShared { frame_id, slot, .. }) = frame else {
            panic!("expected shared AGE frame");
        };
        let raw = buffer.read_slot(slot).unwrap();
        let mut list = display_list_from_slot_payload(&raw).unwrap();
        assert_eq!(list.age_scene().unwrap().mesh.is_some(), attempt < 3);
        let mut submitted = frame;
        if attempt == 0 {
            buffer.write_slot(slot, &[0xff]).unwrap();
        } else if attempt == 1 {
            let Some(DisplayOp::AgeScene(scene)) = list.ops.last_mut() else {
                panic!("expected AGE scene command");
            };
            scene.viewport.x = 400.0;
            let mut invalid = Vec::new();
            list.encode(&mut invalid);
            buffer.write_slot(slot, &invalid).unwrap();
        } else if attempt == 3 {
            let ProtocolMsg::Frame(FrameMsg::FrameReadyShared { wid, revision, .. }) = submitted
            else {
                unreachable!();
            };
            submitted = ProtocolMsg::Frame(FrameMsg::FrameReadyV2 {
                wid,
                frame_id,
                slot,
                revision,
                damage: None,
                payload: DisplayList {
                    clear: None,
                    ops: Vec::new(),
                },
            });
        }

        app.session.on_frame_sent(frame_id, slot);
        assert!(matches!(
            app.produce_frame_shared_v2(&buffer, None),
            Err(ProtocolError::Backpressure { resource: "frame" })
        ));
        app_end.send(&submitted).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        let ack = loop {
            assert!(pump_client(&mut host, &mut ids).1);
            if let Some(reply) = app_end.recv_wait(5) {
                break reply.unwrap();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "host returned slot credit"
            );
        };
        assert!(matches!(ack, ProtocolMsg::Frame(FrameMsg::FrameAck {
            frame_id: received, slot: returned, ..
        }) if received == frame_id && (returned == slot) == matches!(attempt, 0 | 1 | 3)));
        app.on_message(ack).unwrap();

        let front = composed_v2(&host).and_then(DisplayList::age_scene);
        if attempt < 2 {
            assert!(front.is_none());
        } else {
            assert_eq!(
                front.unwrap().mesh.as_deref(),
                scene(1, true).mesh.as_deref()
            );
        }
    }
}
