//! Chrome/real proxy acceptance for the two frozen PLAN-116 players.
//!
//! Run `plan116_a2vue_prepare` with a new artifact directory, then point
//! `PLAN116_A2VUE_PREPARED` to that directory and run this target with `--ignored`.
//! Builds and media preparation belong to the example.

#![cfg(feature = "ace-bridge")]

#[path = "support/plan116_a2vue_prepared.rs"]
mod prepared;

use auto_ui_runtime::native_proxy::{start, BackProxyConfig, NativeMediaApp};
use prepared::{BrowserFixture, MUSIC, VIDEO};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
#[ignore = "requires prepared fixture, Chrome and Playwright"]
fn music_player_020_in_chrome() {
    check_player(MUSIC);
}

#[test]
#[ignore = "requires prepared fixture, Chrome and Playwright"]
fn video_player_030_in_chrome() {
    check_player(VIDEO);
}

fn check_player(fixture: BrowserFixture) {
    let prepared =
        PathBuf::from(std::env::var_os("PLAN116_A2VUE_PREPARED").expect(
            "PREPARATION_REQUIRED: run plan116_a2vue_prepare and set PLAN116_A2VUE_PREPARED",
        ));
    let prepared = std::env::current_dir().unwrap().join(prepared);
    let actual = fixture
        .receipt(&prepared)
        .unwrap_or_else(|error| panic!("PREPARATION_REQUIRED: {error}"));
    let receipt = fixture.receipt_path(&prepared);
    let expected = fs::read_to_string(&receipt)
        .unwrap_or_else(|error| panic!("PREPARATION_REQUIRED: {}: {error}", receipt.display()));
    assert_eq!(
        actual, expected,
        "PREPARATION_REQUIRED: rebuild stale fixture {}",
        fixture.app
    );
    let media = fixture.media(&prepared);
    let proxy = start(BackProxyConfig {
        lazy_sessions: false,
        port: 0,
        sessions: Vec::new(),
        native_media: vec![NativeMediaApp {
            app_id: fixture.app.into(),
            media_root: Some(media.to_string_lossy().into_owned()),
        }],
        native_photos: Vec::new(),
    })
    .expect("start the media proxy");
    let node = std::env::var_os("A2TS_NODE").unwrap_or_else(|| "node".into());
    let output = Command::new(node)
        .arg("verify.mjs")
        .current_dir(fixture.site(&prepared))
        .env("P116_PROXY_PORT", proxy.port.to_string())
        .env(
            "P116_PLAYWRIGHT",
            "D:/autostack/auto-os-config/node_modules/playwright/index.mjs",
        )
        .env("P116_LOCAL_VIDEO", media.join("nested/caelestia.mp4"))
        .output()
        .expect("start the Chrome check");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    println!("{stdout}");
    assert!(
        output.status.success() && stdout.contains("RESULT {\"failures\":0}"),
        "{} Chrome verification failed:\n{stderr}",
        fixture.app,
    );
}
