#![cfg(windows)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("plan174_{}_{}_{}", std::process::id(), nanos, name))
}

#[test]
fn zero_arg_game_json_discovery_launches_smoke() {
    let exe = env!("CARGO_BIN_EXE_age-3d-window");
    let root = temp_dir("zero_arg");
    let src_dir = root.join("src");
    fs::create_dir_all(&src_dir).expect("create temp src dir");

    fs::write(
        root.join("game.json"),
        r#"{
  "project": "src",
  "profile": "postfx",
  "backend": "ac",
  "size": "640x360",
  "title": "ZeroArgTest",
  "game": "none"
}
"#,
    )
    .expect("write game.json");

    fs::write(
        src_dir.join("main.at"),
        r#"node ZeroArgScene {
    view-3d {
        camera3d cam {
            eye: (0.0, 1.5, 6.0)
            target: (0.0, 0.0, 0.0)
            fov: 50.0
        }
        pointLight key {
            position: (2.0, 3.0, 4.0)
            color: (0.4, 0.85, 1.0)
            energy: 12.0
            distance: 20.0
            decay: 2.0
        }
        postfx3d post {
            tonemapping: "aces"
            exposure: 1.0
            bloom_enabled: true
            bloom_threshold: 0.85
            bloom_strength: 0.4
            bloom_radius: 0.45
        }
        primitive3d cube {
            kind: "box"
            width: 1.2
            height: 1.2
            depth: 1.2
            position: (0.0, 0.0, 0.0)
            color: (0.3, 0.8, 0.95)
            metallic: 0.4
            roughness: 0.3
            emissive: (0.1, 0.35, 0.5)
        }
    }
}
"#,
    )
    .expect("write main.at");

    let out_png = root.join("out.png");
    let output = Command::new(exe)
        .current_dir(&root)
        .args(["--smoke-frames", "4", "--smoke-out"])
        .arg(&out_png)
        .output()
        .expect("run age-3d-window with zero positional project arg");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "zero-arg age-3d-window failed: status={:?}\nstdout={stdout}\nstderr={stderr}",
        output.status
    );

    let report: serde_json::Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("invalid JSON stdout `{stdout}`: {e}"));
    assert_eq!(report["width"], 640);
    assert_eq!(report["height"], 360);
    assert_eq!(report["backend"], "ac");
    assert_eq!(report["game_mode"], false);
    assert!(out_png.is_file(), "expected output PNG to be written");

    let _ = fs::remove_dir_all(&root);
}
