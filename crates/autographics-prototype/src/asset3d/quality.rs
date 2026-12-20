//! Screenshot checks in display-encoded RGB, composited over black. All limits
//! are fractions in [0, 1]. Two neighbours share one edge, counted only once.

use image::{Rgba, RgbaImage};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Quality {
    /// Pixels with all RGB channels at most 6.
    pub max_black_fraction: f32,
    /// Pixels with all RGB channels at least 250.
    pub max_clipped_fraction: f32,
    /// Horizontal and vertical pairs whose luma differs by at least 12.
    pub min_edge_fraction: f32,
    /// Mean absolute RGB channel difference from the baseline, divided by 255.
    pub max_baseline_mae: f32,
    /// Pixels changing by 8 or more in any channel since the previous frame.
    pub min_motion_fraction: f32,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            max_black_fraction: 0.97,
            max_clipped_fraction: 0.35,
            min_edge_fraction: 0.002,
            max_baseline_mae: 0.04,
            min_motion_fraction: 0.001,
        }
    }
}

impl Quality {
    pub fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("max_black_fraction", self.max_black_fraction),
            ("max_clipped_fraction", self.max_clipped_fraction),
            ("min_edge_fraction", self.min_edge_fraction),
            ("max_baseline_mae", self.max_baseline_mae),
            ("min_motion_fraction", self.min_motion_fraction),
        ] {
            if !(0.0..=1.0).contains(&value) {
                return Err(format!(
                    "quality.{name} must be finite and in [0, 1], got {value}"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Default, serde::Serialize)]
pub struct Inspection {
    pub width: u32,
    pub height: u32,
    pub black_fraction: f32,
    pub clipped_fraction: f32,
    pub edge_fraction: f32,
    pub baseline_mae: Option<f32>,
    pub motion_fraction: Option<f32>,
    pub failures: Vec<String>,
}

fn visible_rgb(&Rgba([r, g, b, a]): &Rgba<u8>) -> [u8; 3] {
    if a == 255 {
        return [r, g, b];
    }
    [r, g, b].map(|c| ((u16::from(c) * u16::from(a) + 127) / 255) as u8)
}

pub fn inspect(
    pixels: &RgbaImage,
    limits: &Quality,
    baseline: Option<&RgbaImage>,
    previous: Option<&RgbaImage>,
    require_motion: bool,
) -> Inspection {
    let (width, height) = pixels.dimensions();
    let mut result = Inspection {
        width,
        height,
        ..Inspection::default()
    };
    if let Err(error) = limits.validate() {
        result.failures.push(error);
    }
    let baseline = baseline.filter(|image| {
        let (w, h) = image.dimensions();
        if (w, h) != (width, height) {
            result.failures.push(format!(
                "baseline size {w}x{h} differs from capture {width}x{height}"
            ));
            return false;
        }
        true
    });
    let previous = previous.filter(|image| image.dimensions() == (width, height));
    if require_motion && previous.is_none() {
        result.failures.push(format!(
            "motion check needs a previous frame of size {width}x{height}"
        ));
    }
    let count = u64::from(width) * u64::from(height);
    if count == 0 {
        result.failures.push("empty screenshot".into());
        return result;
    }

    let (mut black, mut clipped, mut edges, mut error, mut changed) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut above = vec![0u8; width as usize];
    let mut left = 0;
    for (x, y, pixel) in pixels.enumerate_pixels() {
        let rgb = visible_rgb(pixel);
        let [r, g, b] = rgb.map(u16::from);
        black += u64::from(r.max(g).max(b) <= 6);
        clipped += u64::from(r.min(g).min(b) >= 250);
        let luma = ((54 * r + 183 * g + 19 * b + 128) >> 8) as u8;
        let up = &mut above[x as usize];
        edges += u64::from(x > 0 && luma.abs_diff(left) >= 12);
        edges += u64::from(y > 0 && luma.abs_diff(*up) >= 12);
        *up = luma;
        left = luma;
        if let Some(base) = baseline {
            let reference = visible_rgb(base.get_pixel(x, y));
            for i in 0..3 {
                error += u64::from(rgb[i].abs_diff(reference[i]));
            }
        }
        if let Some(last) = previous {
            let before = visible_rgb(last.get_pixel(x, y));
            changed += u64::from((0..3).any(|i| rgb[i].abs_diff(before[i]) >= 8));
        }
    }

    let pairs = 2 * count - u64::from(width) - u64::from(height);
    result.black_fraction = black as f32 / count as f32;
    result.clipped_fraction = clipped as f32 / count as f32;
    result.edge_fraction = edges as f32 / pairs.max(1) as f32;
    result.baseline_mae = baseline.map(|_| error as f32 / (765. * count as f32));
    result.motion_fraction = previous.map(|_| changed as f32 / count as f32);

    for (metric, value, max) in [
        (
            "black_fraction",
            result.black_fraction,
            limits.max_black_fraction,
        ),
        (
            "clipped_fraction",
            result.clipped_fraction,
            limits.max_clipped_fraction,
        ),
        (
            "baseline_mae",
            result.baseline_mae.unwrap_or(0.),
            limits.max_baseline_mae,
        ),
    ] {
        if value > max {
            result
                .failures
                .push(format!("{metric} {value:.6} exceeds {max:.6}"));
        }
    }
    if result.edge_fraction < limits.min_edge_fraction {
        result.failures.push(format!(
            "edge_fraction {:.6} below {:.6}",
            result.edge_fraction, limits.min_edge_fraction,
        ));
    }
    if let Some(value) = result.motion_fraction {
        if require_motion && value < limits.min_motion_fraction {
            result.failures.push(format!(
                "motion_fraction {value:.6} below {:.6}",
                limits.min_motion_fraction
            ));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker() -> RgbaImage {
        RgbaImage::from_fn(4, 4, |x, y| {
            let c = if (x + y) % 2 == 0 { 32 } else { 192 };
            Rgba([c, c, c, 255])
        })
    }

    #[test]
    fn defaults_allow_partial_configuration_but_reject_typos_and_invalid_limits() {
        let q: Quality = serde_json::from_str(r#"{"max_black_fraction":0.9}"#).unwrap();
        assert_eq!(q.max_black_fraction, 0.9);
        assert_eq!(q.min_edge_fraction, Quality::default().min_edge_fraction);
        assert!(serde_json::from_str::<Quality>(r#"{"min_edges":0.01}"#).is_err());
        for value in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            assert!(Quality {
                min_edge_fraction: value,
                ..q.clone()
            }
            .validate()
            .is_err());
        }
    }

    #[test]
    fn detects_empty_transparent_black_flat_and_clipped_frames() {
        let check = |image: &RgbaImage| inspect(image, &Quality::default(), None, None, false);
        assert!(!check(&RgbaImage::new(0, 2)).failures.is_empty());
        for (color, reason) in [
            ([255, 255, 255, 0], "black_fraction"),
            ([0, 0, 0, 255], "black_fraction"),
            ([98, 110, 127, 255], "edge_fraction"),
            ([250, 251, 252, 255], "clipped_fraction"),
        ] {
            let report = check(&RgbaImage::from_pixel(5, 3, Rgba(color)));
            assert!(
                report.failures.iter().any(|f| f.contains(reason)),
                "{report:?}"
            );
        }
    }

    #[test]
    fn motion_is_opt_in_and_counts_pixels_once() {
        let image = checker();
        let check = |last, required| inspect(&image, &Quality::default(), None, last, required);
        let still = check(Some(&image), false);
        assert_eq!(still.edge_fraction, 1.);
        assert_eq!(still.motion_fraction, Some(0.));
        assert!(still.failures.is_empty());
        assert!(!check(Some(&image), true).failures.is_empty());
        assert!(!check(None, true).failures.is_empty());
        let mut last = image.clone();
        last.put_pixel(0, 0, Rgba([40, 40, 40, 255]));
        last.put_pixel(2, 0, Rgba([39, 39, 39, 255]));
        let moved = check(Some(&last), true);
        assert_eq!(moved.motion_fraction, Some(1. / 16.));
        assert!(moved.failures.is_empty());
    }

    #[test]
    fn baseline_reports_normalized_color_error_and_rejects_wrong_dimensions() {
        let image = checker();
        let check = |base| inspect(&image, &Quality::default(), Some(base), None, false);
        let exact = check(&image);
        assert_eq!(exact.baseline_mae, Some(0.));
        assert!(exact.failures.is_empty());
        let mut other = image.clone();
        for pixel in other.pixels_mut() {
            pixel[0] += 51;
        }
        let drift = check(&other);
        assert!((drift.baseline_mae.unwrap() - 51. / 765.).abs() < 1e-6);
        assert!(drift.failures[0].contains("baseline_mae"));
        let mismatch = check(&RgbaImage::new(8, 2));
        assert!(mismatch.baseline_mae.is_none());
        assert!(mismatch.failures[0].contains("baseline size"));
    }
}
