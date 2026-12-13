//! Best-lap, best-finish, and high-score persistence saved locally under `.save/records.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct CarBestRecord {
    #[serde(default)]
    pub best_total_time: Option<f32>,
    #[serde(default)]
    pub best_lap_time: Option<f32>,
    #[serde(default)]
    pub best_place: Option<u32>,
    #[serde(default)]
    pub best_skill_score: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct StageRecord {
    #[serde(default)]
    pub best_total_time: Option<f32>,
    #[serde(default)]
    pub best_lap_time: Option<f32>,
    #[serde(default)]
    pub best_place: Option<u32>,
    #[serde(default)]
    pub best_car: Option<String>,
    #[serde(default)]
    pub best_skill_score: u64,
    #[serde(default)]
    pub by_car: BTreeMap<String, CarBestRecord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct RecordsFile {
    #[serde(default)]
    stages: BTreeMap<String, StageRecord>,
}

/// Local track/car personal-best storage backed by `<manifest_root>/.save/records.json`.
#[derive(Clone, Debug, Default)]
pub(super) struct RecordsStore {
    path: Option<PathBuf>,
    data: RecordsFile,
}

impl RecordsStore {
    /// Load records from `<root>/.save/records.json` if present; errors degrade silently.
    pub fn load(manifest_root: &Path) -> Self {
        let path = manifest_root.join(".save").join("records.json");
        let data = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<RecordsFile>(&raw).ok())
            .unwrap_or_default();
        Self {
            path: Some(path),
            data,
        }
    }

    pub fn stage_record(&self, stage_id: &str) -> Option<&StageRecord> {
        self.data.stages.get(stage_id)
    }

    /// Record a completed race result in memory and return `true` if `total_time` set a new track record.
    pub fn record_finish(
        &mut self,
        stage_id: &str,
        car_id: &str,
        total_time: f32,
        best_lap: Option<f32>,
        place: u32,
        skill_score: u64,
    ) -> bool {
        if stage_id.is_empty() || !total_time.is_finite() || total_time <= 0.0 {
            return false;
        }
        let stage = self.data.stages.entry(stage_id.to_owned()).or_default();
        let new_track_best = stage
            .best_total_time
            .is_none_or(|prev| total_time + 1e-3 < prev);
        if new_track_best {
            stage.best_total_time = Some(total_time);
            if !car_id.is_empty() {
                stage.best_car = Some(car_id.to_owned());
            }
        }
        if let Some(lap) = best_lap.filter(|v| v.is_finite() && *v > 0.0) {
            if stage.best_lap_time.is_none_or(|prev| lap < prev) {
                stage.best_lap_time = Some(lap);
            }
        }
        if place > 0 && stage.best_place.is_none_or(|prev| place < prev) {
            stage.best_place = Some(place);
        }
        stage.best_skill_score = stage.best_skill_score.max(skill_score);

        if !car_id.is_empty() {
            let car = stage.by_car.entry(car_id.to_owned()).or_default();
            if car.best_total_time.is_none_or(|prev| total_time < prev) {
                car.best_total_time = Some(total_time);
            }
            if let Some(lap) = best_lap.filter(|v| v.is_finite() && *v > 0.0) {
                if car.best_lap_time.is_none_or(|prev| lap < prev) {
                    car.best_lap_time = Some(lap);
                }
            }
            if place > 0 && car.best_place.is_none_or(|prev| place < prev) {
                car.best_place = Some(place);
            }
            car.best_skill_score = car.best_skill_score.max(skill_score);
        }
        new_track_best
    }

    /// Persist records to disk when interactive; IO errors are ignored to keep gameplay uninterrupted.
    pub fn save_best_effort(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let _ = fs::write(path, format!("{json}\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip_and_improvement_detection() {
        let dir = std::env::temp_dir().join(format!("age_rally_records_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let mut store = RecordsStore::load(&dir);
        assert!(store.stage_record("prism-coast").is_none());

        assert!(store.record_finish("prism-coast", "coral_arrow", 54.2, Some(17.8), 2, 1200));
        assert!(!store.record_finish("prism-coast", "laferrari", 55.1, Some(18.1), 1, 1450));
        assert!(store.record_finish("prism-coast", "laferrari", 52.4, Some(17.1), 1, 1800));
        store.save_best_effort();

        let reloaded = RecordsStore::load(&dir);
        let rec = reloaded.stage_record("prism-coast").expect("saved stage record");
        assert!((rec.best_total_time.unwrap() - 52.4).abs() < 1e-4);
        assert!((rec.best_lap_time.unwrap() - 17.1).abs() < 1e-4);
        assert_eq!(rec.best_place, Some(1));
        assert_eq!(rec.best_car.as_deref(), Some("laferrari"));
        assert_eq!(rec.best_skill_score, 1800);
        assert!(rec.by_car.contains_key("coral_arrow"));
        assert!(rec.by_car.contains_key("laferrari"));

        let _ = fs::remove_dir_all(&dir);
    }
}
