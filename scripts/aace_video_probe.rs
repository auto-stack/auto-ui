// PLAN-115 origin mapping, also usable with a local cache. If unset, the
// authored URL is passed to the desktop renderer without any changes.
fn aace_video_src(src: String) -> String {
    let mapped = aace_map_media_origin(src, std::env::var("AUTO_MEDIA_ORIGIN_MAP").ok().as_deref());
    if crate::tracing() && std::env::var("AUTOUI_AACE_VIDEO_PROBE").as_deref() == Ok("1") {
        aace_video_probe::observe(&mapped);
    }
    mapped
}

fn aace_map_media_origin(src: String, spec: Option<&str>) -> String {
    for pair in spec.unwrap_or_default().split(';') {
        if let Some((from, to)) = pair.split_once('=') {
            let from = from.trim();
            if !from.is_empty() {
                if let Some(rest) = src.strip_prefix(from) {
                    return format!("{}{rest}", to.trim());
                }
            }
        }
    }
    src
}

// Test-only controls. Never send commands to a URL or a non-fixture widget.
// This runs on the same UI thread as the player control bar. The normal
// redraw subscription keeps the real decoder and its snapshots advancing.
mod aace_video_probe {
    use auto_ui_runtime::ui::mpv::{host_channel, VideoHostBridge, VideoHostCommand};
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    enum Phase {
        Loading,
        Playing(f64),
        Pausing,
        Paused(Instant, f64),
        Done,
    }

    struct Probe {
        bridge: VideoHostBridge,
        phase: Phase,
    }

    impl Probe {
        fn poll(&mut self) {
            let snapshot = self.bridge.snapshot();
            let time = snapshot.time;
            match self.phase {
                Phase::Loading if snapshot.duration > 0.0 && !snapshot.playing => {
                    eprintln!(
                        "[aace video] ready time={time:.3} duration={:.3}",
                        snapshot.duration
                    );
                    self.bridge.push(VideoHostCommand::TogglePause);
                    self.phase = Phase::Playing(time);
                }
                Phase::Playing(start) if snapshot.playing && time >= start + 0.35 => {
                    eprintln!("[aace video] playing time={time:.3}");
                    self.bridge.push(VideoHostCommand::TogglePause);
                    self.phase = Phase::Pausing;
                }
                Phase::Pausing if !snapshot.playing => {
                    self.phase = Phase::Paused(Instant::now(), time);
                }
                Phase::Paused(at, paused) if at.elapsed() >= Duration::from_millis(180) => {
                    if !snapshot.playing && (time - paused).abs() < 0.05 {
                        eprintln!(
                            "[aace video] paused time={time:.3} held_ms={}",
                            at.elapsed().as_millis()
                        );
                    } else {
                        eprintln!("[aace video] pause did not hold");
                    }
                    self.phase = Phase::Done;
                }
                _ => {}
            }
        }
    }

    pub(super) fn observe(src: &str) {
        if std::env::var("AUTOUI_AACE_VIDEO_FIXTURE").as_deref() != Ok(src) {
            return;
        }
        let path = std::path::Path::new(src);
        if !path.is_absolute()
            || path.file_name().and_then(|x| x.to_str()) != Some("aace-probe.y4m")
        {
            return;
        }
        thread_local! {
            static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
        }
        PROBE.with(|state| {
            let mut state = state.borrow_mut();
            let probe = state.get_or_insert_with(|| Probe {
                bridge: host_channel(&format!("src:{src}")),
                phase: Phase::Loading,
            });
            probe.poll();
        });
    }
}
