//! Godot-style 2D SceneTree hierarchy, Prefab instantiation, deterministic SignalBus,
//! composable Tween engine, and multi-track AnimationPlayer (`PLAN-221` / `W2D-5A`).

pub mod anim_player;
pub mod anim_tree;
pub mod path2d;
pub mod signals;
pub mod tree;
pub mod tween;

pub use anim_player::{
    AnimKeyframe, AnimTrack, AnimTrackClip, AnimationPlayer2D, InterpolationMode, TrackValue,
};
pub use anim_tree::{
    AnimBoneMask, AnimPoseSample, AnimStateMachine2D, AnimStateTransition, AnimTreeClipSample,
    AnimTreeNode, AnimationTree2D, BlendPoint1D, BlendPoint2D, BlendSpace1D, BlendSpace2D,
};
pub use path2d::{Curve2D, Curve2DPoint, Path2D, PathFollow2D};
pub use signals::{DispatchedSignal, SignalBus2D, SignalConnection, SignalPayload};
pub use tree::{
    NodeId, NodeKind2D, NodeOverride, Prefab2D, PrefabInstanceDoc, SceneConnectionDoc, SceneDoc2D,
    SceneNode2D, SceneNodeDoc, SceneTree2D, Transform2D, PREFAB2D_SCHEMA, SCENE2D_SCHEMA,
};
pub use tween::{sample_ease, EaseType, TransitionType, Tween2D, TweenManager, TweenProp, TweenValue};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    #[test]
    fn generational_node_id_rejects_stale_access_after_free() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let a = tree
            .spawn("a", None, Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();
        assert!(tree.get(a).is_some());
        tree.queue_free(a);
        assert_eq!(tree.flush_freed(&mut bus), 1);
        assert!(tree.get(a).is_none());

        let b = tree
            .spawn("b", None, Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();
        assert_eq!(b.index, a.index);
        assert!(b.generation > a.generation);
        assert!(tree.get(a).is_none());
        assert!(tree.get(b).is_some());
    }

    #[test]
    fn parent_child_transform_hierarchy_and_visibility_cascade() {
        let mut tree = SceneTree2D::new();
        let mut parent_xform = Transform2D::from_pos(10.0, 5.0);
        parent_xform.rotation = FRAC_PI_2;
        parent_xform.scale = [2.0, 2.0];
        let parent = tree
            .spawn("pivot", None, parent_xform, NodeKind2D::Node2D)
            .unwrap();
        let child = tree
            .spawn("orb", Some(parent), Transform2D::from_pos(1.0, 0.0), NodeKind2D::Marker2D)
            .unwrap();

        tree.propagate_transforms();
        let cw = tree.get(child).unwrap().world;
        // Scaled local (2, 0) rotated 90 deg -> (0, 2) + (10, 5) = (10, 7)
        assert!((cw.position[0] - 10.0).abs() < 1e-4, "wx={}", cw.position[0]);
        assert!((cw.position[1] - 7.0).abs() < 1e-4, "wy={}", cw.position[1]);
        assert!((cw.rotation - FRAC_PI_2).abs() < 1e-4);

        tree.get_mut(parent).unwrap().visible = false;
        tree.mark_dirty_recursive(parent);
        tree.propagate_transforms();
        assert!(!tree.get(child).unwrap().world_visible);
    }

    #[test]
    fn reparent_guards_cycles_and_updates_world_pose() {
        let mut tree = SceneTree2D::new();
        let root = tree
            .spawn("root", None, Transform2D::from_pos(4.0, 3.0), NodeKind2D::Node2D)
            .unwrap();
        let mid = tree
            .spawn("mid", Some(root), Transform2D::from_pos(1.0, 2.0), NodeKind2D::Node2D)
            .unwrap();
        let leaf = tree
            .spawn("leaf", Some(mid), Transform2D::from_pos(0.5, 0.5), NodeKind2D::Marker2D)
            .unwrap();

        assert!(tree.reparent(root, Some(leaf)).is_err());
        tree.reparent(leaf, None).unwrap();
        let lw = tree.get(leaf).unwrap().world;
        assert!((lw.position[0] - 0.5).abs() < 1e-5);
        assert!(tree.find_by_path("leaf").is_some());
    }

    #[test]
    fn prefab_instantiation_applies_overrides_groups_and_connections() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let prefab = Prefab2D {
            schema: PREFAB2D_SCHEMA.into(),
            nodes: vec![
                SceneNodeDoc {
                    name: "chest".into(),
                    parent: None,
                    transform: Transform2D::from_pos(0.0, 0.0),
                    z_index: 1,
                    y_sort_enabled: true,
                    visible: true,
                    modulate: [1.0, 1.0, 1.0, 1.0],
                    elevation: 0.0,
                    groups: vec!["interactables".into()],
                    kind: NodeKind2D::Node2D,
                    custom_props: BTreeMap::new(),
                },
                SceneNodeDoc {
                    name: "timer".into(),
                    parent: Some("chest".into()),
                    transform: Transform2D::identity(),
                    z_index: 0,
                    y_sort_enabled: false,
                    visible: true,
                    modulate: [1.0, 1.0, 1.0, 1.0],
                    elevation: 0.0,
                    groups: vec![],
                    kind: NodeKind2D::Timer2D {
                        wait_time: 0.2,
                        elapsed: 0.0,
                        one_shot: true,
                        autostart: true,
                        running: false,
                    },
                    custom_props: BTreeMap::new(),
                },
            ],
            connections: vec![SceneConnectionDoc {
                source: "timer".into(),
                signal: "timeout".into(),
                target: "chest".into(),
                handler: "on_open".into(),
                one_shot: true,
            }],
        };

        let ov = NodeOverride {
            target_path: ".".into(),
            position: Some([12.0, 8.0]),
            custom_props: BTreeMap::from([("loot".into(), 50.0)]),
            ..Default::default()
        };
        let inst = tree
            .instantiate_prefab(&prefab, Some("chest_a"), None, &[ov], &mut bus)
            .unwrap();
        assert_eq!(tree.get(inst).unwrap().local.position, [12.0, 8.0]);
        assert_eq!(tree.get(inst).unwrap().custom_props.get("loot"), Some(&50.0));
        assert_eq!(tree.nodes_in_group("interactables"), vec![inst]);

        tree.step(0.25, &mut bus);
        let events = bus.drain_dispatched();
        assert!(events
            .iter()
            .any(|e| e.signal == "timeout" && e.handler.as_deref() == Some("on_open")));
        assert!(bus.connections().is_empty(), "one-shot connection must disconnect");
    }

    #[test]
    fn queue_free_cascades_children_and_disconnects_signals() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let parent = tree
            .spawn("p", None, Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();
        let child = tree
            .spawn("c", Some(parent), Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();
        let other = tree
            .spawn("o", None, Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();

        bus.connect(child, "ping", other, "on_ping", false);
        bus.connect(other, "pong", parent, "on_pong", false);
        assert_eq!(bus.connections().len(), 2);

        tree.queue_free(parent);
        tree.step(0.016, &mut bus);
        assert!(tree.get(parent).is_none());
        assert!(tree.get(child).is_none());
        assert_eq!(tree.live_count(), 1);
        assert!(bus.connections().is_empty());
    }

    #[test]
    fn area2d_emits_deterministic_enter_and_exit_signals() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let sensor = tree
            .spawn(
                "sensor",
                None,
                Transform2D::from_pos(5.0, 5.0),
                NodeKind2D::Area2D {
                    half_extents: [1.0, 1.0],
                    monitoring: true,
                    monitorable: false,
                    overlapping: Default::default(),
                },
            )
            .unwrap();
        let actor = tree
            .spawn(
                "actor",
                None,
                Transform2D::from_pos(8.0, 5.0),
                NodeKind2D::Area2D {
                    half_extents: [0.5, 0.5],
                    monitoring: false,
                    monitorable: true,
                    overlapping: Default::default(),
                },
            )
            .unwrap();

        tree.step(0.016, &mut bus);
        bus.drain_dispatched();

        tree.get_mut(actor).unwrap().local.position[0] = 5.5;
        tree.mark_dirty_recursive(actor);
        tree.step(0.016, &mut bus);
        let entered = bus.drain_dispatched();
        assert!(entered
            .iter()
            .any(|e| e.source == sensor && e.signal == "area_entered" && e.payload == SignalPayload::Node(actor)));

        tree.get_mut(actor).unwrap().local.position[0] = 10.0;
        tree.mark_dirty_recursive(actor);
        tree.step(0.016, &mut bus);
        let exited = bus.drain_dispatched();
        assert!(exited
            .iter()
            .any(|e| e.source == sensor && e.signal == "area_exited" && e.payload == SignalPayload::Node(actor)));
    }

    #[test]
    fn all_tween_transitions_and_eases_respect_endpoints() {
        let transitions = [
            TransitionType::Linear,
            TransitionType::Sine,
            TransitionType::Quad,
            TransitionType::Cubic,
            TransitionType::Quart,
            TransitionType::Back,
            TransitionType::Bounce,
            TransitionType::Elastic,
            TransitionType::Expo,
        ];
        let eases = [
            EaseType::In,
            EaseType::Out,
            EaseType::InOut,
            EaseType::OutIn,
        ];
        for tr in transitions {
            for ez in eases {
                let s0 = sample_ease(0.0, tr, ez);
                let s1 = sample_ease(1.0, tr, ez);
                let smid = sample_ease(0.5, tr, ez);
                assert!(s0.abs() < 1e-4, "{tr:?}/{ez:?} s0={s0}");
                assert!((s1 - 1.0).abs() < 1e-4, "{tr:?}/{ez:?} s1={s1}");
                assert!(smid.is_finite());
            }
        }
        assert!(sample_ease(0.75, TransitionType::Back, EaseType::Out) > 1.0);
    }

    #[test]
    fn tween_parallel_chain_interval_callback_and_completion() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let mut mgr = TweenManager::new();

        let node = tree
            .spawn("card", None, Transform2D::from_pos(0.0, 0.0), NodeKind2D::Node2D)
            .unwrap();
        let tw = mgr.create_tween(node);
        tw.tween_property(
            node,
            TweenProp::PositionX,
            None,
            TweenValue::Float(10.0),
            0.2,
            TransitionType::Quad,
            EaseType::Out,
        )
        .parallel()
        .tween_property(
            node,
            TweenProp::Scale,
            None,
            TweenValue::Vec2([2.0, 2.0]),
            0.2,
            TransitionType::Back,
            EaseType::Out,
        )
        .chain()
        .tween_interval(0.1)
        .tween_callback(node, "mid_point", SignalPayload::Int(7))
        .tween_property(
            node,
            TweenProp::Alpha,
            None,
            TweenValue::Float(0.25),
            0.1,
            TransitionType::Linear,
            EaseType::In,
        );

        mgr.step(0.1, &mut tree, &mut bus);
        let n = tree.get(node).unwrap();
        assert!(n.local.position[0] > 7.0 && n.local.scale[0] > 1.5);
        assert!((n.modulate[3] - 1.0).abs() < 1e-5);

        for _ in 0..4 {
            mgr.step(0.1, &mut tree, &mut bus);
        }
        let n_end = tree.get(node).unwrap();
        assert!((n_end.local.position[0] - 10.0).abs() < 1e-4);
        assert!((n_end.modulate[3] - 0.25).abs() < 1e-4);
        assert_eq!(mgr.active_count(), 0);

        let events = bus.drain_dispatched();
        assert!(events.iter().any(|e| e.signal == "mid_point" && e.payload == SignalPayload::Int(7)));
        assert!(events.iter().any(|e| e.signal == "tween_finished"));
    }

    #[test]
    fn tween_loops_and_cancels_when_owner_freed() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let mut mgr = TweenManager::new();
        let node = tree
            .spawn("bob", None, Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();
        mgr.create_tween(node)
            .set_loops(2)
            .tween_property(
                node,
                TweenProp::PositionY,
                Some(TweenValue::Float(0.0)),
                TweenValue::Float(4.0),
                0.1,
                TransitionType::Linear,
                EaseType::In,
            );
        mgr.step(0.15, &mut tree, &mut bus);
        assert_eq!(mgr.active_count(), 1);
        mgr.step(0.1, &mut tree, &mut bus);
        assert_eq!(mgr.active_count(), 0);

        let doomed = tree
            .spawn("doomed", None, Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();
        mgr.create_tween(doomed).set_loops(-1).tween_interval(0.5);
        tree.queue_free(doomed);
        tree.flush_freed(&mut bus);
        mgr.step(0.016, &mut tree, &mut bus);
        assert_eq!(mgr.active_count(), 0);
    }

    #[test]
    fn animation_player_interpolates_multi_track_fires_method_and_queues() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let hero = tree
            .spawn(
                "hero",
                None,
                Transform2D::identity(),
                NodeKind2D::Sprite2D {
                    atlas: "actors.png".into(),
                    rect: [0, 0, 64, 64],
                    size: [1.0, 1.0],
                    pivot: [0.5, 0.5],
                    flip_h: false,
                    flip_v: false,
                },
            )
            .unwrap();

        let mut player = AnimationPlayer2D::new(hero);
        player.add_clip(
            "dash",
            AnimTrackClip {
                duration: 0.4,
                looping: false,
                tracks: vec![
                    AnimTrack {
                        node_path: "hero".into(),
                        property: "position_x".into(),
                        interpolation: InterpolationMode::Linear,
                        keyframes: vec![
                            AnimKeyframe {
                                time: 0.0,
                                value: TrackValue::Float(0.0),
                            },
                            AnimKeyframe {
                                time: 0.4,
                                value: TrackValue::Float(8.0),
                            },
                        ],
                    },
                    AnimTrack {
                        node_path: "hero".into(),
                        property: "sprite_rect".into(),
                        interpolation: InterpolationMode::Nearest,
                        keyframes: vec![
                            AnimKeyframe {
                                time: 0.0,
                                value: TrackValue::SpriteRect([0, 0, 64, 64]),
                            },
                            AnimKeyframe {
                                time: 0.2,
                                value: TrackValue::SpriteRect([64, 0, 64, 64]),
                            },
                        ],
                    },
                    AnimTrack {
                        node_path: "hero".into(),
                        property: "method".into(),
                        interpolation: InterpolationMode::Nearest,
                        keyframes: vec![AnimKeyframe {
                            time: 0.25,
                            value: TrackValue::Method {
                                signal: "footstep_dust".into(),
                                payload: SignalPayload::Str("dash".into()),
                            },
                        }],
                    },
                ],
            },
        );
        player.add_clip(
            "idle",
            AnimTrackClip {
                duration: 0.2,
                looping: true,
                tracks: vec![AnimTrack {
                    node_path: ".".into(),
                    property: "custom:charge".into(),
                    interpolation: InterpolationMode::Linear,
                    keyframes: vec![
                        AnimKeyframe {
                            time: 0.0,
                            value: TrackValue::Float(0.0),
                        },
                        AnimKeyframe {
                            time: 0.2,
                            value: TrackValue::Float(100.0),
                        },
                    ],
                }],
            },
        );

        player.play("dash").unwrap();
        player.queue("idle").unwrap();
        player.step(0.2, &mut tree, &mut bus);
        assert!((tree.get(hero).unwrap().local.position[0] - 4.0).abs() < 1e-4);
        if let NodeKind2D::Sprite2D { rect, .. } = tree.get(hero).unwrap().kind {
            assert_eq!(rect, [64, 0, 64, 64]);
        } else {
            panic!("expected Sprite2D");
        }

        player.step(0.25, &mut tree, &mut bus);
        assert_eq!(player.current_clip(), Some("idle"));
        let evs = bus.drain_dispatched();
        let method_hits = evs.iter().filter(|e| e.signal == "footstep_dust").count();
        assert_eq!(method_hits, 1);
        assert!(evs
            .iter()
            .any(|e| e.signal == "animation_finished" && e.payload == SignalPayload::Str("dash".into())));
    }

    #[test]
    fn animation_player_backwards_and_seek() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let n = tree
            .spawn("gate", None, Transform2D::identity(), NodeKind2D::Node2D)
            .unwrap();
        let mut player = AnimationPlayer2D::new(n);
        player.add_clip(
            "slide",
            AnimTrackClip {
                duration: 1.0,
                looping: false,
                tracks: vec![AnimTrack {
                    node_path: ".".into(),
                    property: "position_y".into(),
                    interpolation: InterpolationMode::Cubic,
                    keyframes: vec![
                        AnimKeyframe {
                            time: 0.0,
                            value: TrackValue::Float(0.0),
                        },
                        AnimKeyframe {
                            time: 1.0,
                            value: TrackValue::Float(10.0),
                        },
                    ],
                }],
            },
        );
        player.play_backwards("slide").unwrap();
        player.step(0.5, &mut tree, &mut bus);
        assert!((tree.get(n).unwrap().local.position[1] - 5.0).abs() < 1e-4);
        player.seek(0.0, true, &mut tree, &mut bus);
        assert!((tree.get(n).unwrap().local.position[1] - 0.0).abs() < 1e-4);
    }

    #[test]
    fn scene_doc_loads_nodes_instances_and_signals() {
        let doc = SceneDoc2D {
            schema: SCENE2D_SCHEMA.into(),
            nodes: vec![SceneNodeDoc {
                name: "stage".into(),
                parent: None,
                transform: Transform2D::from_pos(2.0, 3.0),
                z_index: 0,
                y_sort_enabled: false,
                visible: true,
                modulate: [1.0, 1.0, 1.0, 1.0],
                elevation: 0.0,
                groups: vec!["root".into()],
                kind: NodeKind2D::Node2D,
                custom_props: BTreeMap::new(),
            }],
            instances: vec![PrefabInstanceDoc {
                prefab: "orb.prefab2d.json".into(),
                name: "orb_1".into(),
                parent: Some("stage".into()),
                overrides: vec![NodeOverride {
                    target_path: ".".into(),
                    position: Some([1.0, 2.0]),
                    ..Default::default()
                }],
            }],
            connections: vec![],
        };
        let prefab = Prefab2D {
            schema: PREFAB2D_SCHEMA.into(),
            nodes: vec![SceneNodeDoc {
                name: "orb".into(),
                parent: None,
                transform: Transform2D::identity(),
                z_index: 2,
                y_sort_enabled: false,
                visible: true,
                modulate: [1.0, 1.0, 1.0, 1.0],
                elevation: 0.0,
                groups: vec!["orbs".into()],
                kind: NodeKind2D::Marker2D,
                custom_props: BTreeMap::new(),
            }],
            connections: vec![],
        };
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        tree.load_scene_doc(&doc, |_| Ok(prefab.clone()), &mut bus)
            .unwrap();
        let orb = tree.find_by_path("stage/orb_1").unwrap();
        assert_eq!(tree.get(orb).unwrap().world.position, [3.0, 5.0]);
    }

    #[test]
    fn visibility_notifier_enabler_and_remote_transform_sync_cleanly() {
        let mut tree = SceneTree2D::new();
        let mut bus = SignalBus2D::new();
        let host = tree
            .spawn("host", None, Transform2D::from_pos(20.0, 4.0), NodeKind2D::Node2D)
            .unwrap();
        let follower = tree
            .spawn("follower", None, Transform2D::identity(), NodeKind2D::Marker2D)
            .unwrap();
        let _remote = tree
            .spawn(
                "remote",
                Some(host),
                Transform2D::from_pos(1.0, 0.5),
                NodeKind2D::RemoteTransform2D {
                    target: Some(follower),
                    update_pos: true,
                    update_rot: true,
                    update_scale: true,
                },
            )
            .unwrap();
        let enabler = tree
            .spawn(
                "enabler",
                None,
                Transform2D::from_pos(18.0, 4.0),
                NodeKind2D::VisibleOnScreenEnabler2D {
                    half_extents: [1.0, 1.0],
                    on_screen: false,
                    pause_when_offscreen: true,
                },
            )
            .unwrap();

        tree.propagate_transforms();
        tree.sync_remote_transforms();
        let follower_pos = tree.get(follower).unwrap().world.position;
        assert!((follower_pos[0] - 21.0).abs() < 1e-4 && (follower_pos[1] - 4.5).abs() < 1e-4);

        let (entered, _exited) = tree.update_visibility_notifiers([0.0, 0.0, 10.0, 10.0], &mut bus);
        assert_eq!(entered, 0);
        assert!(tree.is_node_paused_by_enabler(enabler));

        let (entered2, exited2) = tree.update_visibility_notifiers([15.0, 0.0, 10.0, 10.0], &mut bus);
        assert_eq!((entered2, exited2), (1, 0));
        assert!(!tree.is_node_paused_by_enabler(enabler));
        assert!(bus.history().iter().any(|s| s.signal == "screen_entered"));
    }
}
