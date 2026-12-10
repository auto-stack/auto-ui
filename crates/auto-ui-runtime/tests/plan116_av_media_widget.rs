//! PLAN-116 T-03: AV host projection & live dispatch for controlled `<video>` (`View::Video`)
//! and seekable `<progress onseek>` (`View::ProgressBar { on_seek }`).

#![cfg(feature = "ace-bridge")]

use auto_ui_runtime::ui::ace_node_desktop::{
    install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopBridge, NodeDesktopMsg,
};
use auto_ui_runtime::ui::ace_state_bridge::AceStateValue;
use auto_ui_runtime::ui::component::Component;
use auto_ui_runtime::ui::view::{MediaEventPayload, View};

const SAMPLE_VIDEO_WIDGET: &str = r#"widget VideoDeck {
    msg Msg {
        TogglePause,
        OnTime(float),
        OnDuration(float),
        OnPlayState(bool),
        OnEnded,
        OnMediaError(str),
        SeekFrac(float),
    }

    model {
        var src str = "sample.mp4"
        var paused bool = false
        var volume int = 75
        var muted bool = false
        var rate float = 1.25
        var progress int = 20
        var last_time float = 0.0
        var duration float = 0.0
        var playing_seen bool = false
        var ended_count int = 0
        var last_error str = ""
        var last_seek float = 0.0
    }

    view {
        col {
            video {
                src: .src
                paused: .paused
                volume: .volume
                muted: .muted
                rate: .rate
                key: "deck-0"
                title: "Deck"
                ontimeupdate: .OnTime
                onloadedmetadata: .OnDuration
                onplaystatechange: .OnPlayState
                onended: .OnEnded
                onmediaerror: .OnMediaError
            }
            progress {
                value: .progress
                max: 100
                onseek: .SeekFrac
            }
            button "Pause" {
                onclick: .TogglePause
            }
        }
    }

    on {
        .TogglePause -> {
            .paused = !.paused
        }
        .OnTime(t) -> {
            .last_time = t
        }
        .OnDuration(d) -> {
            .duration = d
        }
        .OnPlayState(p) -> {
            .playing_seen = p
        }
        .OnEnded -> {
            .ended_count = .ended_count + 1
        }
        .OnMediaError(err) -> {
            .last_error = err
        }
        .SeekFrac(f) -> {
            .last_seek = f
        }
    }
}
"#;

fn find_video_and_progress(
    view: &View<NodeDesktopMsg>,
) -> (
    Option<(String, bool, i32, bool, f64, Option<String>)>,
    Option<NodeDesktopMsg>,
    Option<NodeDesktopMsg>,
    Option<NodeDesktopMsg>,
    Option<NodeDesktopMsg>,
    Option<NodeDesktopMsg>,
    Option<NodeDesktopMsg>,
) {
    let mut video_props = None;
    let mut on_time = None;
    let mut on_dur = None;
    let mut on_play = None;
    let mut on_err = None;
    let mut on_end = None;
    let mut on_seek = None;

    fn walk(
        v: &View<NodeDesktopMsg>,
        video_props: &mut Option<(String, bool, i32, bool, f64, Option<String>)>,
        on_time: &mut Option<NodeDesktopMsg>,
        on_dur: &mut Option<NodeDesktopMsg>,
        on_play: &mut Option<NodeDesktopMsg>,
        on_err: &mut Option<NodeDesktopMsg>,
        on_end: &mut Option<NodeDesktopMsg>,
        on_seek: &mut Option<NodeDesktopMsg>,
    ) {
        match v {
            View::Video {
                src,
                paused,
                volume,
                muted,
                rate,
                media_key,
                on_time_update,
                on_loaded_metadata,
                on_play_state,
                on_media_error,
                on_ended,
                ..
            } => {
                *video_props = Some((
                    src.clone(),
                    *paused,
                    *volume,
                    *muted,
                    *rate,
                    media_key.clone(),
                ));
                *on_time = on_time_update
                    .as_ref()
                    .map(|h| h.call(MediaEventPayload::Time(12.5)));
                *on_dur = on_loaded_metadata
                    .as_ref()
                    .map(|h| h.call(MediaEventPayload::Duration(49.4)));
                *on_play = on_play_state
                    .as_ref()
                    .map(|h| h.call(MediaEventPayload::Playing(true)));
                *on_err = on_media_error
                    .as_ref()
                    .map(|h| h.call(MediaEventPayload::Error("bad codec".into())));
                *on_end = on_ended.clone();
            }
            View::ProgressBar { on_seek: seek, .. } => {
                *on_seek = seek.as_ref().map(|h| h.call(0.5, 0.0));
            }
            View::Column { children, .. } | View::Row { children, .. } => {
                for c in children {
                    walk(c, video_props, on_time, on_dur, on_play, on_err, on_end, on_seek);
                }
            }
            View::Container { child, .. } | View::Scrollable { child, .. } => {
                walk(child, video_props, on_time, on_dur, on_play, on_err, on_end, on_seek);
            }
            _ => {}
        }
    }

    walk(
        view,
        &mut video_props,
        &mut on_time,
        &mut on_dur,
        &mut on_play,
        &mut on_err,
        &mut on_end,
        &mut on_seek,
    );
    (video_props, on_time, on_dur, on_play, on_err, on_end, on_seek)
}

static BRIDGE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn p116_av_node_desktop_projects_video_and_progress_seek() {
    let _guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();

    let mut bridge = NodeDesktopBridge::load(SAMPLE_VIDEO_WIDGET, "video_deck.at", 1)
        .expect("video widget loads through AV bridge");
    bridge.open().expect("open video widget bridge");
    install_bridge(bridge);

    let mut win = AceNodeDesktopWindow::default();
    let root_view = win.view();
    let (video_props, on_time, on_dur, on_play, on_err, on_end, on_seek) =
        find_video_and_progress(&root_view);

    let (src, paused, volume, muted, rate, media_key) =
        video_props.expect("View::Video must be projected from <video>");
    assert_eq!(src, "sample.mp4");
    assert!(!paused);
    assert_eq!(volume, 75);
    assert!(!muted);
    assert!((rate - 1.25).abs() < 0.01, "rate={rate}");
    assert_eq!(media_key.as_deref(), Some("deck-0"));

    win.on(on_dur.expect("onloadedmetadata handler"));
    win.on(on_time.expect("ontimeupdate handler"));
    win.on(on_play.expect("onplaystatechange handler"));
    win.on(on_err.expect("onmediaerror handler"));
    win.on(on_end.expect("onended handler"));
    win.on(on_seek.expect("progress onseek handler"));

    let states = with_bridge(|b| b.states(0).unwrap()).expect("bridge states");
    let get = |k: &str| {
        states
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("missing state `{k}` in {states:?}"))
    };
    assert_eq!(get("duration"), AceStateValue::F32(49.4));
    assert_eq!(get("last_time"), AceStateValue::F32(12.5));
    assert_eq!(get("playing_seen"), AceStateValue::Bool(true));
    assert_eq!(get("ended_count"), AceStateValue::Int(1));
    assert_eq!(get("last_error"), AceStateValue::Str("bad codec".into()));
    assert_eq!(get("last_seek"), AceStateValue::F32(0.5));

    // Close session and confirm host recorded zero errors.
    let err_count = with_bridge(|b| {
        let errs = b.errors.len();
        b.close_session().expect("close");
        errs
    })
    .unwrap();
    assert_eq!(err_count, 0);
}

const CONDITIONAL_MEDIA_WIDGET: &str = r#"widget MediaCondDeck {
    msg Msg {
        SetError(str),
        ClearError,
        OnTime(float),
    }

    model {
        var src str = "clip.mp4"
        var paused bool = true
        var media_error str = ""
        var pos float = 0.0
    }

    view {
        col {
            if .media_error != "" {
                text .media_error
            } else {
                video {
                    src: .src
                    paused: .paused
                    ontimeupdate: .OnTime
                }
            }
            text "footer"
        }
    }

    on {
        .SetError(e) -> { .media_error = e }
        .ClearError -> { .media_error = "" }
        .OnTime(t) -> { .pos = t }
    }
}
"#;

#[test]
fn p116_av_node_desktop_handles_conditional_video_branch() {
    let _guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();

    let mut bridge = NodeDesktopBridge::load(CONDITIONAL_MEDIA_WIDGET, "media_cond.at", 1)
        .expect("conditional media widget loads");
    let session = bridge.open().expect("open");
    install_bridge(bridge);

    let mut win = AceNodeDesktopWindow::default();
    let v0 = win.view();
    assert!(
        find_video_and_progress(&v0).0.is_some(),
        "initially active else branch projects View::Video"
    );

    // Switch to error branch via AceStateEngine dispatch and verify View::Video disappears and footer stays aligned.
    with_bridge(|b| {
        b.dispatch_typed(0, "SetError", &[AceStateValue::Str("decode error".into())]);
    });
    let v1 = win.view();
    assert!(
        find_video_and_progress(&v1).0.is_none(),
        "when media_error != \"\", View::Video must be hidden"
    );
    let rendered = format!("{v1:?}");
    assert!(rendered.contains("decode error"), "{rendered}");
    assert!(rendered.contains("footer"), "{rendered}");

    // Recover back to video branch, close session, and confirm late MediaEvent is dropped safely.
    with_bridge(|b| {
        b.dispatch_typed(0, "ClearError", &[]);
    });
    let v2 = win.view();
    let on_time = find_video_and_progress(&v2).1.expect("OnTime handler restored");
    with_bridge(|b| b.close_session().expect("close"));
    win.on(on_time);
    let late_dropped = with_bridge(|_| {
        auto_ui_runtime::ui::ace_node_desktop::host_session_stats(session)
            .map(|s| s.late_dropped)
            .unwrap_or(0)
    })
    .unwrap();
    assert!(late_dropped >= 1, "closed session must drop late MediaEvent: {late_dropped}");
}
