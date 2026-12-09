use agp::assets::node_animation::{Animation, Playback, PlaybackControls};
use glam::Vec3;
use serde_json::json;

fn translation_fixture() -> Animation {
    let metadata =
        include_bytes!("../../autographics-auto-driver/tests/fixtures_plan102/actor.gltf");
    let bytes = include_bytes!("../../autographics-auto-driver/tests/fixtures_plan102/actor.bin");
    let mut document: serde_json::Value = serde_json::from_slice(metadata).unwrap();
    // The actual asset loader packs the authorized external buffer into the
    // bounded BIN chunk before it hands the document to the common sampler.
    document["buffers"][0]
        .as_object_mut()
        .unwrap()
        .remove("uri");
    Animation::from_parts(&document, bytes).unwrap()
}

fn controls(clip: usize) -> PlaybackControls {
    PlaybackControls {
        clip,
        rate: 1.0,
        paused: false,
        looping: false,
        duration: 0.5,
    }
}

fn assert_x(clock: &Playback, animation: &Animation, x: f32) {
    let pose = clock.sample(animation).unwrap();
    for transform in pose {
        assert!(
            (transform.transform_point3(Vec3::ZERO).x - x).abs() < 2e-5,
            "{transform:?} != {x}"
        );
    }
}

#[test]
fn paired_clips_sample_at_one_tick_and_pause_step_seek_and_retarget() {
    let animation = translation_fixture();
    let mut left = Playback::new(&animation, controls(0)).unwrap();
    let mut right = left.clone();
    left.set(&animation, controls(1), None).unwrap();
    left.advance(&animation, 0.25).unwrap();
    right.advance(&animation, 0.25).unwrap();
    assert_x(&right, &animation, 2.5);
    assert_x(&left, &animation, 7.5);
    assert_x(&left, &animation, 7.5);

    // Retargeting a fade starts from its last blended local pose.
    left.set(&animation, controls(0), None).unwrap();
    assert_x(&left, &animation, 7.5);
    left.advance(&animation, 0.25).unwrap();
    assert_x(&left, &animation, 5.0);
    left.advance(&animation, 0.25).unwrap();
    assert_x(&left, &animation, 5.0);

    let paused = PlaybackControls {
        paused: true,
        looping: true,
        rate: 2.0,
        ..controls(0)
    };
    left.set(&animation, paused, Some(1.0)).unwrap();
    assert_x(&left, &animation, 0.0);
    left.advance(&animation, 1.0).unwrap();
    assert_x(&left, &animation, 0.0);
    left.step(&animation, 0.125).unwrap();
    assert_x(&left, &animation, 2.5);
    left.advance(&animation, 0.125).unwrap();
    assert_x(&left, &animation, 2.5);

    let immediate = PlaybackControls {
        duration: 0.0,
        ..controls(1)
    };
    left.set(&animation, immediate, Some(3.0)).unwrap();
    assert_x(&left, &animation, 20.0);
    for bad in [f32::NAN, f32::INFINITY, -0.5, 4.001] {
        assert!(left
            .set(
                &animation,
                PlaybackControls {
                    rate: bad,
                    ..immediate
                },
                None
            )
            .is_err());
    }
    assert!(left.set(&animation, immediate, Some(-0.1)).is_err());
    assert!(left.advance(&animation, f32::NAN).is_err());
    assert_x(&left, &animation, 20.0);
    assert_x(&right, &animation, 2.5);
}

#[test]
fn fade_blends_local_scale_and_short_arc_rotation_before_child_composition() {
    // A holds 30 degrees about Z by STEP at t=.25. B uses the negated
    // quaternion for 150 degrees. Halfway gives 90 degrees, then applies B's
    // sampled nonuniform scale halfway to A's unit base scale.
    let (sin15, cos15) = 15f32.to_radians().sin_cos();
    let (sin75, cos75) = 75f32.to_radians().sin_cos();
    let values = [
        0.0, 1.0, 0.0, 0.0, sin15, cos15, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -sin75, -cos75, 0.0, 0.0,
        -sin75, -cos75, 3.0, 2.0, 1.0, 7.0, 6.0, 1.0,
    ];
    let bytes: Vec<_> = values.into_iter().flat_map(f32::to_le_bytes).collect();
    let document = json!({
        "nodes": [{"children": [1]}, {"translation": [1, 1, 0]}],
        "bufferViews": [
            {"buffer":0,"byteOffset":0,"byteLength":8},
            {"buffer":0,"byteOffset":8,"byteLength":32},
            {"buffer":0,"byteOffset":40,"byteLength":32},
            {"buffer":0,"byteOffset":72,"byteLength":24}
        ],
        "accessors": [
            {"bufferView":0,"componentType":5126,"count":2,"type":"SCALAR"},
            {"bufferView":1,"componentType":5126,"count":2,"type":"VEC4"},
            {"bufferView":2,"componentType":5126,"count":2,"type":"VEC4"},
            {"bufferView":3,"componentType":5126,"count":2,"type":"VEC3"}
        ],
        "animations": [
            {"name":"A","samplers":[{"input":0,"output":1,"interpolation":"STEP"}],"channels":[{"sampler":0,"target":{"node":0,"path":"rotation"}}]},
            {"name":"B","samplers":[{"input":0,"output":2},{"input":0,"output":3}],"channels":[{"sampler":0,"target":{"node":0,"path":"rotation"}},{"sampler":1,"target":{"node":0,"path":"scale"}}]}
        ],
    });
    let animation = Animation::from_parts(&document, &bytes).unwrap();
    let mut clock = Playback::new(&animation, controls(0)).unwrap();
    clock.set(&animation, controls(1), None).unwrap();
    clock.advance(&animation, 0.25).unwrap();
    let pose = clock.sample(&animation).unwrap();
    // B's scale at .25 is (4,3,1), mixed scale is (2.5,2,1). A 90 degree
    // rotation maps the resulting child offset (2.5,2,0) to (-2,2.5,0).
    assert!((pose[1].transform_point3(Vec3::ZERO) - Vec3::new(-2.0, 2.5, 0.0)).length() < 2e-5);
    assert!((pose[0].transform_vector3(Vec3::X) - Vec3::new(0.0, 2.5, 0.0)).length() < 2e-5);
}
