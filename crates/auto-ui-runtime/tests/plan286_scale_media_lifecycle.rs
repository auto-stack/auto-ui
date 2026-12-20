//! PLAN-286 T-02/T-03: headless (tiny-skia) checks for two viewport scales and the
//! media poster lifecycle. No window, display, media engine, or tool build required.

use auto_ui_runtime::ui::{
    component::Component,
    desktop_protocol::{
        headless::HeadlessSurface,
        message::{DisplayList, DisplayOp},
    },
    media_poster,
    view::View,
};
use iced::Point;
use std::time::Instant;

const W: f32 = 320.;
const H: f32 = 240.;
const LABEL: &str = "中文缩放命中";
const BUTTON: &str = "点击";
const FW: u32 = 64;
const FH: u32 = 48;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    Click,
}

#[derive(Debug)]
struct Deck {
    clicks: u32,
    src: String,
    open: bool,
}

impl Component for Deck {
    type Msg = Msg;

    fn on(&mut self, msg: Msg) {
        if msg == Msg::Click {
            self.clicks += 1;
        }
    }

    fn view(&self) -> View<Msg> {
        let mut col = View::col().padding(16).spacing(12).child(View::text(LABEL));
        if self.open {
            col = col.child(
                View::container(View::Video {
                    src: self.src.clone(),
                    paused: true,
                    position: Some(0.0),
                    seek_revision: None,
                    tracking: None,
                    volume: 100,
                    muted: true,
                    rate: 1.0,
                    label: "deck".to_string(),
                    on_time_update: None,
                    on_loaded_metadata: None,
                    on_play_state: None,
                    on_ended: None,
                    on_media_error: None,
                    media_key: None,
                    style: None,
                    controls: false,
                })
                .width(200)
                .height(120)
                .build(),
            );
        }
        col.child(View::button(BUTTON).on_click(|_| Msg::Click).build())
            .build()
    }
}

/// Deterministic frame content: every pixel carries `n`, so distinct `n` are distinct bytes.
fn frame(n: u8) -> Vec<u8> {
    let mut v = vec![0u8; (FW * FH * 4) as usize];
    for (i, px) in v.chunks_exact_mut(4).enumerate() {
        px[0] = n;
        px[1] = (i as u8).wrapping_add(n);
        px[2] = 255 - n;
        px[3] = 255;
    }
    v
}

fn deck(src: &str) -> Deck {
    Deck {
        clicks: 0,
        src: src.into(),
        open: true,
    }
}

/// Logical origin and a hit point inside the first `LABEL` text run.
fn label(list: &DisplayList, want: &str) -> Option<(Point, Point)> {
    list.ops.iter().find_map(|op| match op {
        DisplayOp::TextStyled {
            text, x, y, size, ..
        } if text == want => Some((Point::new(*x, *y), Point::new(x + 4., y + size / 2.))),
        _ => None,
    })
}

/// `(font_size, first glyph x, baseline y)` of the first glyph run, in logical pixels.
fn first_glyph(list: &DisplayList) -> Option<(f32, f32, f32)> {
    list.ops.iter().find_map(|op| match op {
        DisplayOp::GlyphRun {
            font_size,
            line_offset,
            glyphs,
            ..
        } => glyphs.first().map(|g| (*font_size, g.x, g.y + line_offset)),
        _ => None,
    })
}

fn image(list: &DisplayList) -> Option<(f32, f32, f32, String)> {
    list.ops.iter().find_map(|op| match op {
        DisplayOp::Image { rect, src, .. } => Some((rect.x, rect.y, rect.h, src.clone())),
        _ => None,
    })
}

fn press(surface: &mut HeadlessSurface<Deck>, point: Point) -> usize {
    surface.point_at(Some(point));
    let messages = surface.update(&[
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: point }),
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ]);
    surface.point_at(None);
    // `update` already applied each message to the component.
    messages.len()
}

/// V-02 · Same layout at viewport scale 1 and 2: the CJK label origin and hit point stay
/// logical, the image origin stays logical, glyph runs stay logical,
/// and only a logical coordinate is a hit.
#[test]
fn two_scales_keep_logical_cjk_layout_image_and_hit() {
    let start = Instant::now();
    media_poster::clear_all();
    assert!(media_poster::publish("scale.mp4", FW, FH, frame(7)));
    let mut base: Option<(Point, Point, (f32, f32, f32), (f32, f32, f32))> = None;
    for scale in [1.0f32, 2.0f32] {
        let mut surface = HeadlessSurface::new(deck("scale.mp4"), W, H);
        surface.set_viewport_scale(scale);
        let list = surface.render_frame_v2();
        assert_eq!(
            surface.drain_bitmap_uploads().len(),
            1,
            "one image upload per frame"
        );

        let (origin, _) = label(&list, LABEL).expect("CJK label lowered as text");
        let (button_origin, _) = label(&list, BUTTON).expect("button label lowered as text");
        let media = image(&list).expect("media frame drawn as image");
        assert_eq!(
            origin,
            Point::new(16., 16.),
            "padding is logical at scale {scale}"
        );
        assert!(
            media.0 >= 16. && media.1 > origin.y && media.2 > 0.,
            "image has bounds at {scale}"
        );
        assert!(
            button_origin.y > media.1 + media.2,
            "button sits below the media at {scale}"
        );
        assert!(media.3.starts_with("bitmap://"));

        surface.set_glyph_runs(true);
        let glyph = first_glyph(&surface.render_frame_v2()).expect("glyph run for the label");
        surface.set_glyph_runs(false);
        let hit = label(&list, BUTTON).expect("button label").1;
        match base {
            None => base = Some((origin, hit, glyph, (media.0, media.1, media.2))),
            Some((b_origin, b_hit, b_glyph, b_media)) => {
                assert_eq!(
                    (origin, hit),
                    (b_origin, b_hit),
                    "logical geometry is scale invariant"
                );
                assert_eq!(
                    (media.0, media.1, media.2),
                    b_media,
                    "image rect is logical at scale {scale}"
                );
                // The producer emits glyph runs in logical space whatever the viewport
                // scale; the host rasterizes them at its own device scale.
                assert_eq!(
                    (glyph.0, glyph.1, glyph.2),
                    (b_glyph.0, b_glyph.1, b_glyph.2),
                    "glyph run is logical at both viewport scales"
                );
            }
        }

        assert_eq!(
            press(&mut surface, hit),
            1,
            "logical point hits at scale {scale}"
        );
        assert_eq!(surface.component.clicks, 1);
        // F4: in-bounds negative control on the top CJK label (inside 320x240, outside button).
        assert_eq!(
            press(&mut surface, origin),
            0,
            "in-bounds non-button point does not hit at scale {scale}"
        );
        assert_eq!(surface.component.clicks, 1);
        if scale != 1.0 {
            // Device pixels read as logical land elsewhere and must not hit the button.
            let device = Point::new(hit.x * scale, hit.y * scale);
            assert_eq!(
                press(&mut surface, device),
                0,
                "device coordinate is not a hit"
            );
            assert_eq!(surface.component.clicks, 1);
        }
    }
    eprintln!(
        "two scales incl. cleanup: {:.3}s",
        start.elapsed().as_secs_f64()
    );
    media_poster::clear_all();
}

/// V-02 · Media playback advances one content identity per tick, a pause holds the
/// last identity, and a source switch shows only the new source.
#[test]
fn media_advances_pauses_and_switches_source() {
    let start = Instant::now();
    media_poster::clear_all();
    let mut surface = HeadlessSurface::new(deck("a.mp4"), W, H);
    let mut ids = Vec::new();
    for n in 1..=12u8 {
        assert!(media_poster::publish("a.mp4", FW, FH, frame(n)));
        ids.push(image(&surface.render_frame_v2()).expect("playing frame").3);
    }
    assert_eq!(
        media_poster::generation("a.mp4"),
        12,
        "generation increments monotonically on each publish"
    );
    assert_eq!(
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        12,
        "12 ticks = 12 distinct frames: {ids:?}"
    );

    // Pause: no republish, so every redraw still shows the last frame.
    for _ in 0..6 {
        assert_eq!(
            image(&surface.render_frame_v2()).map(|i| i.3),
            Some(ids[11].clone())
        );
    }

    // Source switch before the new source has a frame: the old source is gone.
    surface.component.src = "b.mp4".into();
    assert!(image(&surface.render_frame_v2()).is_none());
    assert!(media_poster::publish("b.mp4", FW, FH, frame(200)));
    let switched = image(&surface.render_frame_v2())
        .expect("new source frame")
        .3;
    assert!(!ids.contains(&switched), "only the new source is visible");
    eprintln!(
        "media lifecycle incl. cleanup: {:.3}s",
        start.elapsed().as_secs_f64()
    );
    media_poster::clear_all();
}

/// V-03 · A rejected (bad) frame leaves the current one, close drops the frame, and a
/// reopen starts from a fresh generation showing only its own frames.
#[test]
fn bad_source_close_and_reopen_leave_only_the_live_frame() {
    let start = Instant::now();
    media_poster::clear_all();
    assert!(media_poster::publish("b.mp4", FW, FH, frame(200)));
    let mut surface = HeadlessSurface::new(deck("b.mp4"), W, H);
    let live = image(&surface.render_frame_v2()).expect("first frame").3;

    // Bad source: wrong byte length or empty key is refused and nothing changes.
    assert!(!media_poster::publish("b.mp4", FW, FH, vec![0; 10]));
    assert!(!media_poster::publish("", FW, FH, frame(1)));
    assert_eq!(media_poster::generation("b.mp4"), 1);
    assert_eq!(
        image(&surface.render_frame_v2()).map(|i| i.3),
        Some(live.clone())
    );

    // Close, then reopen: the closed generation is gone and the new ones stand alone.
    media_poster::clear("b.mp4");
    assert!(media_poster::frame("b.mp4").is_none());
    assert!(image(&surface.render_frame_v2()).is_none());
    let mut reopened = Vec::new();
    for n in [3u8, 4, 5] {
        assert!(media_poster::publish("b.mp4", FW, FH, frame(n)));
        reopened.push(image(&surface.render_frame_v2()).expect("reopened frame").3);
    }
    assert_eq!(
        media_poster::generation("b.mp4"),
        3,
        "generation restarts after close"
    );
    assert!(!reopened.contains(&live), "closed frame is not shown again");
    eprintln!(
        "bad/close/reopen incl. cleanup: {:.3}s",
        start.elapsed().as_secs_f64()
    );
    media_poster::clear_all();
}

/// Open Gap ⑤: Verify that consumer-side rasterization (mirroring
/// `broker_surface.rs`) produces physical-resolution CJK glyph bitmaps when
/// multiplying logical `font_size` and `(x, y)` by `device_scale`.
#[test]
fn device_scale_rasterizes_cjk_glyphs_at_physical_resolution() {
    use auto_ui_runtime::ui::desktop_protocol::glyph_fonts::font_id_for_hash;
    use cosmic_text::{CacheKey, CacheKeyFlags, SwashCache, fontdb::Weight};

    let start = Instant::now();
    let mut surface = HeadlessSurface::new(deck("glyph-scale.mp4"), W, H);
    surface.set_glyph_runs(true);
    let list = surface.render_frame_v2();
    surface.set_glyph_runs(false);

    let (font_hash, font_size, weight, flags, glyphs) = list
        .ops
        .iter()
        .find_map(|op| match op {
            DisplayOp::GlyphRun {
                font_hash,
                font_size,
                weight,
                flags,
                glyphs,
                ..
            } if glyphs.len() >= 2 => {
                Some((*font_hash, *font_size, *weight, *flags, glyphs.clone()))
            }
            _ => None,
        })
        .expect("CJK glyph run with >= 2 glyphs");

    let font_id = font_id_for_hash(&font_hash).expect("font hash registered in font_system");
    let system = iced::advanced::graphics::text::font_system();
    let mut guard = system.write().expect("write font system");
    let mut swash = SwashCache::new();

    let mut checked = 0usize;
    for glyph in glyphs.iter().take(6) {
        let mut dims = Vec::new();
        for device_scale in [1.0f32, 2.0f32] {
            let (key, _, _) = CacheKey::new(
                font_id,
                glyph.glyph_id,
                font_size * device_scale,
                (glyph.x * device_scale, glyph.y * device_scale),
                Weight(weight),
                CacheKeyFlags::from_bits_truncate(flags),
            );
            let Some(img) = swash.get_image_uncached(guard.raw(), key) else {
                continue;
            };
            let w = img.placement.width;
            let h = img.placement.height;
            let ink = img.data.iter().filter(|&&b| b != 0).count();
            if w > 0 && h > 0 && ink > 0 {
                dims.push((w, h));
            }
        }
        if dims.len() == 2 {
            let (w1, h1) = dims[0];
            let (w2, h2) = dims[1];
            let rw = w2 as f32 / w1 as f32;
            let rh = h2 as f32 / h1 as f32;
            assert!(
                w2 > w1 && h2 > h1 && (1.7..=2.3).contains(&rw) && (1.7..=2.3).contains(&rh),
                "glyph {} expected ~2x physical bitmap: 1x=({w1},{h1}) 2x=({w2},{h2})",
                glyph.glyph_id
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 2,
        "expected >= 2 non-empty CJK glyphs rasterized at both scales, got {checked}"
    );
    eprintln!(
        "glyph rasterization ({checked} glyphs): {:.3}s",
        start.elapsed().as_secs_f64()
    );
}

/// V-03 · With no libmpv in this process the engine reports a named, handleable
/// reason instead of panicking, which is what the renderer degrades on.
#[cfg(feature = "mpv-native")]
#[test]
fn missing_media_engine_is_a_handleable_unavailable() {
    let start = Instant::now();
    use auto_ui_runtime::ui::mpv::engine::{MpvEngine, MpvUnavailable};
    match MpvEngine::new() {
        Err(MpvUnavailable::NoLibrary) => {}
        Err(other) => panic!("this host has no libmpv; expected NoLibrary, got {other}"),
        Ok(_) => panic!("this process has AUTO_MPV_LIB unset and no libmpv; fix the probe env"),
    }
    assert!(!MpvEngine::is_available());
    eprintln!("unavailable engine: {:.3}s", start.elapsed().as_secs_f64());
}
