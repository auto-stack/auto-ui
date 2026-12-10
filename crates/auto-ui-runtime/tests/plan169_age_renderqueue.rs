use std::sync::Arc;

use auto_ui_runtime::ui::desktop_protocol::{
    age_scene::{AgeMesh, AgeScene, CAP_AGE_SCENE},
    codec::Reader,
    host::SurfaceStore,
    message::{CapabilitySet, DisplayList, DisplayOp, Rgba8, WRect},
};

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
