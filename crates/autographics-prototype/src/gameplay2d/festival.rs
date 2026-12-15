//! Seasonal village festival calendar and 9-slot Stardew grange fair
//! judging system (`W2D-23`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::inventory::ItemQuality;
use super::world_sim::Season;

/// Definition of a seasonal town celebration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FestivalDef {
    pub id: String,
    pub name: String,
    pub season: Season,
    pub day: u32,
    pub zone: String,
    pub description: String,
    pub grand_prize_gold: u64,
}

/// Fair display categories rewarded for grange display diversity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FairCategory {
    Crop,
    AnimalProduct,
    Artisan,
    Fish,
    Mineral,
    Cooking,
}

/// Item submitted to one of the 9 grange fair display table slots.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FairDisplaySlot {
    pub item_id: String,
    pub quality: ItemQuality,
    pub category: FairCategory,
    pub sell_price: u32,
}

/// Placement awarded by the festival judges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FairRank {
    First,
    Second,
    Third,
    Participation,
}

/// Detailed scoring result of evaluating the 9-slot grange fair display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FairJudgment {
    pub festival_id: String,
    pub total_score: u32,
    pub filled_slots: usize,
    pub category_diversity: usize,
    pub rank: FairRank,
    pub gold_reward: u64,
    pub star_tokens: u32,
}

/// Manages seasonal festivals and the player's 9-slot fair exhibition table.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FestivalBook {
    pub festivals: Vec<FestivalDef>,
    pub display_slots: [Option<FairDisplaySlot>; 9],
    pub completed_festivals: BTreeSet<String>,
    pub last_judgment: Option<FairJudgment>,
    pub star_tokens: u32,
}

impl Default for FestivalBook {
    fn default() -> Self {
        Self::new()
    }
}

impl FestivalBook {
    pub fn new() -> Self {
        Self {
            festivals: Vec::new(),
            display_slots: std::array::from_fn(|_| None),
            completed_festivals: BTreeSet::new(),
            last_judgment: None,
            star_tokens: 0,
        }
    }

    pub fn register_festival(&mut self, def: FestivalDef) {
        if !self.festivals.iter().any(|f| f.id == def.id) {
            self.festivals.push(def);
        }
    }

    pub fn active_festival(&self, season: Season, day: u32) -> Option<&FestivalDef> {
        self.festivals
            .iter()
            .find(|f| f.season == season && f.day == day)
    }

    pub fn submit_display_slot(
        &mut self,
        slot_idx: usize,
        item: FairDisplaySlot,
    ) -> Result<(), String> {
        if slot_idx >= 9 {
            return Err(format!("festival: slot {slot_idx} out of range 0..9"));
        }
        self.display_slots[slot_idx] = Some(item);
        Ok(())
    }

    pub fn clear_display(&mut self) {
        self.display_slots = std::array::from_fn(|_| None);
    }

    pub fn filled_count(&self) -> usize {
        self.display_slots.iter().flatten().count()
    }

    pub fn evaluate_fair(&mut self, festival_id: &str) -> Result<FairJudgment, String> {
        let fest = self
            .festivals
            .iter()
            .find(|f| f.id == festival_id)
            .ok_or_else(|| format!("festival: unknown festival {festival_id:?}"))?
            .clone();

        let mut cats = BTreeSet::new();
        let mut filled = 0usize;
        let mut item_pts = 0u32;

        for slot in self.display_slots.iter().flatten() {
            filled += 1;
            cats.insert(slot.category);
            let q_pts = match slot.quality {
                ItemQuality::Normal => 2,
                ItemQuality::Silver => 3,
                ItemQuality::Gold => 4,
                ItemQuality::Iridium => 5,
            };
            let v_pts = if slot.sell_price >= 180 {
                3
            } else if slot.sell_price >= 90 {
                2
            } else if slot.sell_price >= 35 {
                1
            } else {
                0
            };
            item_pts += (q_pts + v_pts).min(8);
        }

        let diversity = cats.len();
        let diversity_pts = (diversity.min(6) as u32) * 5;
        let total_score = if filled == 0 {
            0
        } else {
            14 + diversity_pts + item_pts
        };

        let (rank, gold_reward, star_tokens) = if total_score >= 90 {
            (FairRank::First, fest.grand_prize_gold, 500)
        } else if total_score >= 75 {
            (FairRank::Second, fest.grand_prize_gold / 2, 250)
        } else if total_score >= 60 {
            (FairRank::Third, fest.grand_prize_gold / 4, 100)
        } else {
            (FairRank::Participation, 100, 25)
        };

        let judgment = FairJudgment {
            festival_id: fest.id.clone(),
            total_score,
            filled_slots: filled,
            category_diversity: diversity,
            rank,
            gold_reward,
            star_tokens,
        };
        self.completed_festivals.insert(fest.id);
        self.star_tokens += star_tokens;
        self.last_judgment = Some(judgment.clone());
        Ok(judgment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_book() -> FestivalBook {
        let mut book = FestivalBook::new();
        book.register_festival(FestivalDef {
            id: "moon_harvest_fair".into(),
            name: "Moon Harvest Fair".into(),
            season: Season::Autumn,
            day: 3,
            zone: "moon_festival".into(),
            description: "Grange exhibition & lantern gala".into(),
            grand_prize_gold: 1000,
        });
        book
    }

    #[test]
    fn diverse_high_quality_grange_wins_first_place() {
        let mut book = sample_book();
        assert!(book.active_festival(Season::Autumn, 3).is_some());
        let entries = [
            ("fresh_rice", ItemQuality::Gold, FairCategory::Crop, 110),
            ("tea_leaf", ItemQuality::Iridium, FairCategory::Crop, 140),
            ("large_milk", ItemQuality::Gold, FairCategory::AnimalProduct, 160),
            ("fresh_egg", ItemQuality::Silver, FairCategory::AnimalProduct, 70),
            ("artisan_cheese", ItemQuality::Gold, FairCategory::Artisan, 220),
            ("osmanthus_tea", ItemQuality::Gold, FairCategory::Artisan, 195),
            ("golden_koi", ItemQuality::Iridium, FairCategory::Fish, 260),
            ("spirit_ingot", ItemQuality::Normal, FairCategory::Mineral, 200),
            ("cheese_tea", ItemQuality::Normal, FairCategory::Cooking, 240),
        ];
        for (i, (id, quality, category, sell_price)) in entries.into_iter().enumerate() {
            book.submit_display_slot(
                i,
                FairDisplaySlot {
                    item_id: id.into(),
                    quality,
                    category,
                    sell_price,
                },
            )
            .unwrap();
        }
        let res = book.evaluate_fair("moon_harvest_fair").unwrap();
        assert_eq!(res.rank, FairRank::First);
        assert!(res.total_score >= 90);
        assert_eq!(res.category_diversity, 6);
        assert_eq!(res.gold_reward, 1000);
        assert_eq!(book.star_tokens, 500);
    }

    #[test]
    fn sparse_low_tier_display_gets_participation_rank() {
        let mut book = sample_book();
        book.submit_display_slot(
            0,
            FairDisplaySlot {
                item_id: "fresh_rice".into(),
                quality: ItemQuality::Normal,
                category: FairCategory::Crop,
                sell_price: 25,
            },
        )
        .unwrap();
        let res = book.evaluate_fair("moon_harvest_fair").unwrap();
        assert_eq!(res.rank, FairRank::Participation);
        assert!(res.total_score < 60);
        assert_eq!(res.gold_reward, 100);
    }
}
