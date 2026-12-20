"""Measure one RGB face slot locally. See docs/research/age-human-m1-landmarks.md."""
import atexit
from functools import cache
from hashlib import sha256
from pathlib import Path
import sys

import numpy as np

DEPS = Path(__file__).resolve().parents[4] / "artifacts/age-human-m1/vision-deps"
MODEL = DEPS / "face_landmarker.task"
MODEL_SHA256 = "64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff"
VERSION = "1.4.0"
MARGINS = (0., .025, .05)

# Indices on FaceMesh V2. Suffixes are screen left/right, not anatomical.
INDICES = {
    "eye_l": 468, "eye_r": 473, "eye_outer_l": 33, "eye_outer_r": 263,
    "eye_inner_l": 133, "eye_inner_r": 362, "eye_upper_l": 159, "eye_upper_r": 386,
    "eye_lower_l": 145, "eye_lower_r": 374, "cheek_l": 234, "cheek_r": 454,
    "nose_root": 168, "nose_tip": 1, "nose_base": 2, "ala_l": 64, "ala_r": 294,
    "mouth_l": 61, "mouth_r": 291, "lip_top": 0, "lip_bottom": 17,
    "lip_upper": 13, "lip_lower": 14, "jaw_l": 172, "jaw_r": 397,
    "chin_l": 149, "chin_r": 378, "chin": 152,
}


@cache
def _model():
    """Load only on demand. The observer never downloads its own dependencies."""
    if not MODEL.is_file():
        raise FileNotFoundError(f"Install face observation dependencies first: {MODEL}")
    bundle = MODEL.read_bytes()
    if sha256(bundle).hexdigest() != MODEL_SHA256:
        raise ValueError("Unexpected Face Landmarker bundle hash")
    sys.path.insert(0, str(DEPS))
    try:
        import mediapipe as mp
    finally:
        sys.path.remove(str(DEPS))
    if mp.__version__ != VERSION:
        raise RuntimeError(f"Expected MediaPipe {VERSION}, found {mp.__version__}")
    options = mp.tasks.vision.FaceLandmarkerOptions(
        base_options=mp.tasks.BaseOptions(model_asset_buffer=bundle),
        running_mode=mp.tasks.vision.RunningMode.IMAGE,
        num_faces=2, min_face_detection_confidence=.5, min_face_presence_confidence=.5,
        output_facial_transformation_matrixes=True)
    task = mp.tasks.vision.FaceLandmarker.create_from_options(options)
    atexit.register(task.close)
    return mp, task


def _points(p):
    points = {name: p[index] for name, index in INDICES.items()}
    points.update(brow_l=(p[52]+p[105])*.5, brow_r=(p[282]+p[334])*.5,
                  eye_center=(p[468]+p[473])*.5, mouth_center=(p[13]+p[14])*.5)
    return points


def _measure(q, width):
    # The image-plane vertical is perpendicular to the eye line, down positive.
    dx, dy = q["eye_r"] - q["eye_l"]
    down = np.array([-dy, dx]) / np.hypot(dx, dy)

    def span(a, b):
        return float(np.linalg.norm(q[b]-q[a]) / width)

    def drop(a, b):
        return float((q[b]-q[a]) @ down / width)

    return dict(
        ipd=span("eye_l", "eye_r"),
        eye_width=.5*(span("eye_outer_l", "eye_inner_l")+span("eye_inner_r", "eye_outer_r")),
        eye_open=.5*(drop("eye_upper_l", "eye_lower_l")+drop("eye_upper_r", "eye_lower_r")),
        brow_height=.5*(drop("brow_l", "eye_l")+drop("brow_r", "eye_r")),
        nose_width=span("ala_l", "ala_r"), mouth_width=span("mouth_l", "mouth_r"),
        lip_height=drop("lip_top", "lip_bottom"), jaw_width=span("jaw_l", "jaw_r"),
        chin_width=span("chin_l", "chin_r"), eye_nose=drop("eye_center", "nose_base"),
        eye_mouth=drop("eye_center", "mouth_center"), eye_chin=drop("eye_center", "chin"),
        nose_chin=drop("nose_base", "chin"))


def _reject(view, reason, count=0):
    return dict(ok=False, view=view, reason=reason, confidence=0., points={}, features={},
                width_px=0., yaw_deg=None, samples=count, scatter=None)


def observe(rgb, view):
    """Measure a complete, single-person uint8 RGB slot in its own pixel frame.

    Output is JSON-ready. Confidence describes repeatability, not correctness.
    Profiles cannot supply a projected bilateral ruler. Use the silhouette path.
    """
    if view not in ("face", "oblique", "profile"):
        raise ValueError("view must be face, oblique or profile")
    if not isinstance(rgb, np.ndarray) or rgb.dtype != np.uint8 or rgb.ndim != 3 or rgb.shape[2] != 3:
        raise ValueError("Expected uint8 H x W x 3 RGB")
    height, width = rgb.shape[:2]
    if min(height, width) < 80:
        return _reject(view, "too_small")
    if view == "profile":
        return _reject(view, "profile_requires_contour")

    mp, task = _model()
    observations, angles = [], []
    for margin in MARGINS:
        x, y = int(margin*width), int(margin*height)
        # Change only the input bounds. Never resample, mirror or save the slot.
        crop = rgb[y:height-y, x:width-x]
        image = mp.Image(image_format=mp.ImageFormat.SRGB, data=np.ascontiguousarray(crop))
        result = task.detect(image)
        if len(result.face_landmarks) > 1:
            return _reject(view, "multiple_faces")
        if not result.face_landmarks:
            continue
        landmarks = result.face_landmarks[0]
        if len(landmarks) != 478 or len(result.facial_transformation_matrixes) != 1:
            raise ValueError("Unexpected FaceMesh V2 output")
        p = np.array([(k.x, k.y) for k in landmarks]) * crop.shape[1::-1]
        m = result.facial_transformation_matrixes[0]
        yaw = np.degrees(np.arctan2(m[0, 2], m[2, 2]))
        if not np.isfinite(p).all() or not np.isfinite(yaw):
            continue
        if np.any(p < 0.) or np.any(p >= crop.shape[1::-1]):
            continue
        observations.append(p + (x, y))
        angles.append(yaw)

    count = len(observations)
    if count < 2:
        return _reject(view, "insufficient_detections", count)
    yaw = float(np.median(angles))
    if abs(yaw) > 55 or (abs(yaw) <= 15) != (view == "face"):
        return _reject(view, "view_mismatch", count)
    q = _points(np.median(observations, axis=0))
    ruler = float(np.linalg.norm(q["cheek_r"] - q["cheek_l"]))
    if ruler < 80:
        return _reject(view, "face_too_small", count)
    # Use all measured landmarks, including the four derived centres.
    residuals = [np.linalg.norm(value-q[name]) for p in observations
                 for name, value in _points(p).items()]
    scatter = float(np.percentile(residuals, 95) / ruler)
    if scatter > .04:
        return _reject(view, "unstable_landmarks", count)
    if q["eye_l"][0] >= q["eye_r"][0]:
        return _reject(view, "invalid_eye_order", count)
    features = _measure(q, ruler)
    if not (0. < features["eye_nose"] < features["eye_mouth"] < features["eye_chin"]):
        return _reject(view, "invalid_landmark_order", count)
    return dict(ok=True, view=view, reason="", width_px=ruler, samples=count,
                yaw_deg=yaw, scatter=scatter,
                confidence=float(count/len(MARGINS)*np.exp(-scatter/.04)),
                points={k: v.tolist() for k, v in q.items()}, features=features)
