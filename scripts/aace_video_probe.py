"""Offline Windows playback fixture and assertions for the 019 desktop window.

Merge video_env(test_dir) into a fresh tracing process's environment, redirect
stderr into test_dir/process.log and navigate to /watch/1. wait_video(test_dir)
requires the actual mpv widget to decode, play multiple frames, then stay paused.
"""

from hashlib import sha256
import os
from pathlib import Path
import re
import time


SOURCE = "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/BigBuckBunny.mp4"
CLIP = "aace-probe.y4m"


def _fixture():
    """Four seconds of synthetic, silent YUV420 frames with a moving bright bar."""
    width, height, fps = 160, 90, 24
    yield f"YUV4MPEG2 W{width} H{height} F{fps}:1 Ip A1:1 C420jpeg\n".encode("ascii")
    chroma = bytes([128]) * (width * height // 2)
    for frame in range(fps * 4):
        x = frame * 3 % (width - 16)
        row = bytes([32]) * x + bytes([220]) * 16 + bytes([32]) * (width - 16 - x)
        yield b"FRAME\n" + row * height + chroma


def _library(lib):
    explicit = lib or os.environ.get("AUTO_MPV_LIB")
    if explicit:
        path = Path(explicit).resolve(strict=True)
        if not path.is_file():
            raise ValueError(f"not an mpv library: {path}")
        return path
    if os.name != "nt":
        for candidate in (
            Path("/lib/aarch64-linux-gnu/libmpv.so.2"),
            Path("/usr/lib/aarch64-linux-gnu/libmpv.so.2"),
            Path("/lib/x86_64-linux-gnu/libmpv.so.2"),
            Path("/usr/lib/x86_64-linux-gnu/libmpv.so.2"),
            Path("/usr/lib/libmpv.so.2"),
        ):
            if candidate.is_file():
                return candidate
    for parent in Path(__file__).resolve().parents:
        path = parent / "tools/mpv/libmpv-2.dll"
        if path.is_file():
            return path
    raise FileNotFoundError("set AUTO_MPV_LIB for the local media test")


def video_env(folder, lib=None):
    """Create a fixture and return child-only environment additions."""
    library = _library(lib)
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    clip = folder / CLIP
    source = clip.as_posix()
    if ";" in source:
        raise ValueError("media mapping path cannot contain a semicolon")
    # Never overwrite a caller's media file or silently reuse unrelated content.
    with clip.open("xb") as output:
        output.writelines(_fixture())
    blocked = (folder / "unmapped-media").as_posix() + "/"
    return {
        "AUTO_MPV_LIB": str(library),
        "AUTO_MEDIA_ORIGIN_MAP": f"{SOURCE}={source};https://={blocked};http://={blocked}",
        "AUTOUI_AACE_VIDEO_PROBE": "1",
        "AUTOUI_AACE_VIDEO_FIXTURE": source,
        "P115_MEDIA_DIAG": "1",
    }


def _evidence(log):
    def require(condition, message):
        if not condition:
            raise AssertionError(message)

    start = re.search(r"\[aace video\] ready time=([\d.]+) duration=([\d.]+)", log)
    playing = re.search(r"\[aace video\] playing time=([\d.]+)", log)
    paused = re.search(r"\[aace video\] paused time=([\d.]+) held_ms=(\d+)", log)
    require("[p115 media] mpv engine created" in log, "missing native mpv engine")
    require(start and playing and paused, "incomplete native video control sequence")
    require(start.start() < playing.start() < paused.start(), "video commands out of order")
    initial, duration = map(float, start.groups())
    running = float(playing[1])
    stopped, held = float(paused[1]), int(paused[2])
    require(abs(duration - 4) < 0.1 and initial < 0.1, "unexpected clip or initial position")
    require(running - initial >= 0.34 and running <= stopped + 0.05 and stopped < duration,
            "playback did not advance or ended before pause")
    require(held >= 180, "pause not observed across redraws")
    section = log[start.end():paused.start()]
    commands = re.findall(r"\[p115 media\] host command TogglePause -> Ok\(\(\)\).*?playing=(true|false)", section)
    require(commands == ["true", "false"], f"native play/pause was not acknowledged: {commands}")
    frames = section.count("[p115 media] new frame presented")
    require(frames >= 3, f"too few presented frames: {frames}")
    return dict(duration=duration, playing_at=running, paused_at=stopped, pause_ms=held,
                presented_frames=frames, commands=["play", "pause"])


def verify_video(folder):
    """Require native commands, observed playback position and real presentation."""
    folder = Path(folder)
    report = _evidence((folder / "process.log").read_text(encoding="utf8", errors="replace"))
    actual = sha256((folder / CLIP).read_bytes()).hexdigest()
    if actual != sha256(b"".join(_fixture())).hexdigest():
        raise AssertionError("changed probe media")
    return dict(report, fixture_sha256=actual)


def wait_video(folder, timeout=2.5):
    """Wait only for this launch's child log, without injecting extra UI input."""
    path = Path(folder) / "process.log"
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        data = path.read_bytes()
        if b"[aace video] paused time=" in data or b"[aace video] pause did not hold" in data:
            break
        time.sleep(0.02)
    return verify_video(folder)
