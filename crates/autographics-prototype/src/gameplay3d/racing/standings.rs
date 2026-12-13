//! Wrap-aware multi-lap progress tracking (including negative grid starts) and standings.

use serde::{Deserialize, Serialize};

/// Tracks unwrapped distance along a closed track from an initial `s` (possibly negative on grid).
#[derive(Clone, Debug)]
pub struct ProgressTracker {
    track_length: f32,
    prev_wrapped: f32,
    total_s: f32,
    max_total_s: f32,
}

impl ProgressTracker {
    pub fn new(track_length: f32, start_s_signed: f32) -> Self {
        let len = track_length.max(1e-3);
        Self {
            track_length: len,
            prev_wrapped: start_s_signed.rem_euclid(len),
            total_s: start_s_signed,
            max_total_s: start_s_signed,
        }
    }

    /// Updates unwrapped progress from the current wrapped track coordinate `wrapped_s`.
    pub fn update(&mut self, wrapped_s: f32) {
        let cur = wrapped_s.rem_euclid(self.track_length);
        let mut delta = (cur - self.prev_wrapped).rem_euclid(self.track_length);
        if delta > 0.5 * self.track_length {
            delta -= self.track_length;
        }
        self.total_s += delta;
        if self.total_s > self.max_total_s {
            self.max_total_s = self.total_s;
        }
        self.prev_wrapped = cur;
    }

    /// Total signed distance covered from `s = 0` on lap 0.
    pub fn progress(&self) -> f32 {
        self.total_s
    }

    /// Highest completed laps count (`>= 0`). Crossing `s = 0` from negative grid does not count.
    pub fn lap(&self) -> u32 {
        if self.max_total_s <= 0.0 {
            0
        } else {
            (self.max_total_s / self.track_length).floor() as u32
        }
    }
}

/// Entry submitted to `RaceStandings`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandingEntry {
    pub id: String,
    pub progress: f32,
    pub finished_time: Option<f32>,
}

/// Computes live race classification: finished racers first (ascending finish time),
/// followed by active racers (descending unwrapped progress).
#[derive(Clone, Debug, Default)]
pub struct RaceStandings {
    ordered: Vec<StandingEntry>,
}

impl RaceStandings {
    pub fn compute(mut entries: Vec<StandingEntry>) -> Self {
        entries.sort_by(|a, b| match (a.finished_time, b.finished_time) {
            (Some(ta), Some(tb)) => ta.total_cmp(&tb).then_with(|| a.id.cmp(&b.id)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => b
                .progress
                .total_cmp(&a.progress)
                .then_with(|| a.id.cmp(&b.id)),
        });
        Self { ordered: entries }
    }

    pub fn entries(&self) -> &[StandingEntry] {
        &self.ordered
    }

    /// 1-indexed race position for `id`, if present.
    pub fn place_of(&self, id: &str) -> Option<u32> {
        self.ordered
            .iter()
            .position(|entry| entry.id == id)
            .map(|idx| (idx + 1) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_tracker_wraps_without_false_lap_from_negative_start() {
        let len = 100.0;
        let mut tracker = ProgressTracker::new(len, -12.0);
        assert_eq!(tracker.lap(), 0);
        assert!((tracker.progress() + 12.0).abs() < 1e-4);

        // Move forward 10m (-2m before line, wrapped 98.0): still lap 0.
        tracker.update(98.0);
        assert_eq!(tracker.lap(), 0);
        assert!((tracker.progress() + 2.0).abs() < 1e-4);

        // Cross start/finish line (+5m to s=3.0): must STILL be lap 0!
        tracker.update(3.0);
        assert_eq!(tracker.lap(), 0);
        assert!((tracker.progress() - 3.0).abs() < 1e-4);

        // Complete a full lap around s=3 -> s=50 -> s=98 -> s=4: now lap 1.
        tracker.update(50.0);
        assert_eq!(tracker.lap(), 0);
        tracker.update(98.0);
        assert_eq!(tracker.lap(), 0);
        tracker.update(4.0);
        assert_eq!(tracker.lap(), 1);
        assert!((tracker.progress() - 104.0).abs() < 1e-4);
    }

    #[test]
    fn standings_orders_finished_before_active_and_by_progress() {
        let standings = RaceStandings::compute(vec![
            StandingEntry {
                id: "active_back".into(),
                progress: 120.0,
                finished_time: None,
            },
            StandingEntry {
                id: "fin_2".into(),
                progress: 305.0,
                finished_time: Some(52.4),
            },
            StandingEntry {
                id: "active_lead".into(),
                progress: 295.0,
                finished_time: None,
            },
            StandingEntry {
                id: "fin_1".into(),
                progress: 301.0,
                finished_time: Some(50.1),
            },
        ]);
        let ids: Vec<&str> = standings.entries().iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["fin_1", "fin_2", "active_lead", "active_back"]);
        assert_eq!(standings.place_of("fin_1"), Some(1));
        assert_eq!(standings.place_of("active_lead"), Some(3));
        assert_eq!(standings.place_of("missing"), None);
    }
}
