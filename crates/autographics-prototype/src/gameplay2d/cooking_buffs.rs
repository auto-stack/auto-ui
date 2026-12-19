//! Stardew-style kitchen cooking recipes, timed food buffs, and cross-zone
//! artisan processing stations (`W2D-23`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::inventory::{
    Container, ItemQuality, ItemRegistry, ItemStack, MachineInstance, RecipeIngredient,
};

/// Active gameplay buff categories granted by cooked dishes or elixirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuffKind2d {
    SpeedBoost,
    MiningLuck,
    FishingFocus,
    FarmingYield,
}

/// Runtime timed buff entry tracked per frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiveBuff2d {
    pub kind: BuffKind2d,
    pub magnitude: f32,
    pub remaining_sec: f32,
    pub label: String,
}

/// Kitchen dish recipe producing an edible item and optional timed buff spec.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CookingRecipe {
    pub id: String,
    pub name: String,
    pub ingredients: Vec<RecipeIngredient>,
    pub output_item: String,
    pub stamina_restore: i32,
    pub hp_restore: i32,
    pub buff: Option<(BuffKind2d, f32, f32)>,
}

/// Result of cooking a recipe into a container.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CookedOutcome {
    pub stack: ItemStack,
    pub stamina_restore: i32,
    pub hp_restore: i32,
    pub buff: Option<ActiveBuff2d>,
}

/// Registry of unlocked kitchen recipes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CookingBook {
    pub recipes: BTreeMap<String, CookingRecipe>,
}

impl CookingBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_recipe(&mut self, recipe: CookingRecipe) {
        self.recipes.insert(recipe.id.clone(), recipe);
    }

    pub fn recipes(&self) -> impl Iterator<Item = &CookingRecipe> {
        self.recipes.values()
    }

    pub fn can_cook(&self, recipe_id: &str, bag: &Container) -> bool {
        let Some(rec) = self.recipes.get(recipe_id) else {
            return false;
        };
        rec.ingredients
            .iter()
            .all(|ing| bag.count_of(&ing.item_id) >= ing.count)
    }

    pub fn cook(
        &self,
        recipe_id: &str,
        bag: &mut Container,
        reg: &ItemRegistry,
    ) -> Result<CookedOutcome, String> {
        let rec = self
            .recipes
            .get(recipe_id)
            .ok_or_else(|| format!("cooking: unknown recipe {recipe_id:?}"))?;
        if !self.can_cook(recipe_id, bag) {
            return Err(format!("cooking: missing ingredients for {recipe_id:?}"));
        }
        let mut trial = bag.clone();
        for ing in &rec.ingredients {
            trial.remove_item(&ing.item_id, ing.count);
        }
        let leftover = trial.add_item(&rec.output_item, 1, ItemQuality::Normal, reg);
        if leftover > 0 {
            return Err(format!("cooking: backpack full cooking {recipe_id:?}"));
        }
        *bag = trial;
        let buff = rec.buff.map(|(kind, magnitude, duration)| ActiveBuff2d {
            kind,
            magnitude,
            remaining_sec: duration,
            label: rec.name.clone(),
        });
        Ok(CookedOutcome {
            stack: ItemStack {
                item_id: rec.output_item.clone(),
                count: 1,
                quality: ItemQuality::Normal,
            },
            stamina_restore: rec.stamina_restore,
            hp_restore: rec.hp_restore,
            buff,
        })
    }
}

/// Manages active timed player buffs and exposes aggregate gameplay multipliers.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BuffTracker2d {
    buffs: Vec<ActiveBuff2d>,
}

impl BuffTracker2d {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply_buff(&mut self, buff: ActiveBuff2d) {
        if let Some(existing) = self.buffs.iter_mut().find(|b| b.kind == buff.kind) {
            existing.magnitude = existing.magnitude.max(buff.magnitude);
            existing.remaining_sec = existing.remaining_sec.max(buff.remaining_sec);
            existing.label = buff.label;
        } else {
            self.buffs.push(buff);
        }
    }

    pub fn step(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        for b in &mut self.buffs {
            b.remaining_sec = (b.remaining_sec - dt).max(0.0);
        }
        self.buffs.retain(|b| b.remaining_sec > 0.0);
    }

    pub fn active_buffs(&self) -> &[ActiveBuff2d] {
        &self.buffs
    }

    pub fn speed_multiplier(&self) -> f32 {
        let bonus: f32 = self
            .buffs
            .iter()
            .filter(|b| b.kind == BuffKind2d::SpeedBoost)
            .map(|b| b.magnitude)
            .sum();
        (1.0 + bonus).max(0.5)
    }

    pub fn mining_bonus(&self) -> i32 {
        self.buffs
            .iter()
            .filter(|b| b.kind == BuffKind2d::MiningLuck)
            .map(|b| b.magnitude.round() as i32)
            .sum()
    }

    pub fn fishing_bonus(&self) -> f32 {
        self.buffs
            .iter()
            .filter(|b| b.kind == BuffKind2d::FishingFocus)
            .map(|b| b.magnitude)
            .sum()
    }
}

/// Zone-placed artisan processing unit (cheese press, tea roaster, mayo maker) preserving quality.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtisanStation {
    pub id: String,
    pub label: String,
    pub zone: String,
    pub pos: [f32; 2],
    pub input_item: String,
    pub output_item: String,
    pub process_hours: f32,
    pub machine: MachineInstance,
    pub queued_quality: ItemQuality,
}

/// Manages artisan stations across all world zones.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ArtisanWorkshop {
    pub stations: Vec<ArtisanStation>,
}

impl ArtisanWorkshop {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_station(&mut self, station: ArtisanStation) {
        self.stations.push(station);
    }

    pub fn stations_in_zone(&self, zone: &str) -> Vec<&ArtisanStation> {
        self.stations.iter().filter(|s| s.zone == zone).collect()
    }

    pub fn find_nearest_in_zone(&self, zone: &str, pos: [f32; 2], max_dist: f32) -> Option<String> {
        let mut best: Option<(f32, &str)> = None;
        for st in &self.stations {
            if st.zone != zone {
                continue;
            }
            let d = (st.pos[0] - pos[0]).hypot(st.pos[1] - pos[1]);
            if d <= max_dist && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, st.id.as_str()));
            }
        }
        best.map(|(_, id)| id.to_string())
    }

    pub fn load_station(
        &mut self,
        station_id: &str,
        bag: &mut Container,
    ) -> Result<bool, String> {
        let st = self
            .stations
            .iter_mut()
            .find(|s| s.id == station_id)
            .ok_or_else(|| format!("artisan: unknown station {station_id:?}"))?;
        if st.machine.active || st.machine.ready {
            return Ok(false);
        }
        // Pick the highest quality input stack present in the bag.
        let mut best_idx: Option<(usize, ItemQuality)> = None;
        for (idx, slot) in bag.slots.iter().enumerate() {
            if let Some(item) = slot {
                if item.item_id == st.input_item && item.count > 0 {
                    if best_idx.is_none_or(|(_, q)| item.quality > q) {
                        best_idx = Some((idx, item.quality));
                    }
                }
            }
        }
        let Some((slot_idx, quality)) = best_idx else {
            return Err(format!("artisan: missing input {}", st.input_item));
        };
        if let Some(Some(slot)) = bag.slots.get_mut(slot_idx) {
            if slot.count <= 1 {
                bag.slots[slot_idx] = None;
            } else {
                slot.count -= 1;
            }
        }
        st.queued_quality = quality;
        let minutes = (st.process_hours * 60.0).round().max(1.0) as u32;
        Ok(st
            .machine
            .start_processing(st.output_item.clone(), 1, minutes))
    }

    pub fn advance_hours(&mut self, hours: f32) {
        if hours <= 0.0 {
            return;
        }
        let delta = (hours * 60.0).round().max(1.0) as u32;
        for st in &mut self.stations {
            st.machine.tick_minutes(delta);
        }
    }

    pub fn collect_station(
        &mut self,
        station_id: &str,
        bag: &mut Container,
        reg: &ItemRegistry,
    ) -> Result<Option<ItemStack>, String> {
        let st = self
            .stations
            .iter_mut()
            .find(|s| s.id == station_id)
            .ok_or_else(|| format!("artisan: unknown station {station_id:?}"))?;
        if !st.machine.ready {
            return Ok(None);
        }
        let Some(out_id) = st.machine.output_id.clone() else {
            st.machine.ready = false;
            return Ok(None);
        };
        let quality = st.queued_quality;
        let count = st.machine.output_count.max(1);
        let leftover = bag.add_item(&out_id, count, quality, reg);
        if leftover > 0 {
            return Err("artisan: backpack full collecting output".into());
        }
        st.machine.output_id = None;
        st.machine.ready = false;
        Ok(Some(ItemStack {
            item_id: out_id,
            count,
            quality,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay2d::inventory::ItemDef;

    fn sample_reg() -> ItemRegistry {
        let mut reg = ItemRegistry::new();
        for id in [
            "fresh_milk",
            "artisan_cheese",
            "tea_leaf",
            "osmanthus_tea",
            "cheese_tea",
        ] {
            reg.register(ItemDef {
                id: id.into(),
                name: id.into(),
                max_stack: 99,
                sell_price: 80,
                edible: true,
                tool_kind: None,
        category: Default::default(),
        description: String::new(),
        buy_price: 0,
        consumable: None,
            });
        }
        reg
    }

    #[test]
    fn artisan_load_advance_and_collect_preserves_quality() {
        let reg = sample_reg();
        let mut bag = Container::new(12);
        bag.add_item("fresh_milk", 1, ItemQuality::Gold, &reg);

        let mut ws = ArtisanWorkshop::new();
        ws.add_station(ArtisanStation {
            id: "cheese_press_1".into(),
            label: "Cheese Press".into(),
            zone: "bamboo_pasture".into(),
            pos: [12.0, 8.0],
            input_item: "fresh_milk".into(),
            output_item: "artisan_cheese".into(),
            process_hours: 3.0,
            machine: MachineInstance {
                id: "cheese_press_1".into(),
                map_id: "bamboo_pasture".into(),
                pos: [12.0, 8.0],
                output_id: None,
                output_count: 1,
                remaining_minutes: 0,
                active: false,
                ready: false,
            },
            queued_quality: ItemQuality::Normal,
        });

        assert!(ws.load_station("cheese_press_1", &mut bag).unwrap());
        assert_eq!(bag.count_of("fresh_milk"), 0);
        ws.advance_hours(1.5);
        assert!(ws
            .collect_station("cheese_press_1", &mut bag, &reg)
            .unwrap()
            .is_none());
        ws.advance_hours(2.0);
        let produced = ws
            .collect_station("cheese_press_1", &mut bag, &reg)
            .unwrap()
            .expect("cheese ready");
        assert_eq!(produced.item_id, "artisan_cheese");
        assert_eq!(produced.quality, ItemQuality::Gold);
        assert_eq!(bag.count_of("artisan_cheese"), 1);
    }

    #[test]
    fn cooking_and_buff_tracker_apply_and_expire() {
        let reg = sample_reg();
        let mut bag = Container::new(12);
        bag.add_item("artisan_cheese", 1, ItemQuality::Normal, &reg);
        bag.add_item("osmanthus_tea", 1, ItemQuality::Normal, &reg);

        let mut cookbook = CookingBook::new();
        cookbook.add_recipe(CookingRecipe {
            id: "cheese_tea".into(),
            name: "Osmanthus Cheese Tea".into(),
            ingredients: vec![
                RecipeIngredient {
                    item_id: "artisan_cheese".into(),
                    count: 1,
                },
                RecipeIngredient {
                    item_id: "osmanthus_tea".into(),
                    count: 1,
                },
            ],
            output_item: "cheese_tea".into(),
            stamina_restore: 45,
            hp_restore: 20,
            buff: Some((BuffKind2d::SpeedBoost, 0.25, 60.0)),
        });

        let out = cookbook.cook("cheese_tea", &mut bag, &reg).unwrap();
        assert_eq!(bag.count_of("cheese_tea"), 1);
        assert_eq!(out.stamina_restore, 45);

        let mut tracker = BuffTracker2d::new();
        tracker.apply_buff(out.buff.unwrap());
        assert!((tracker.speed_multiplier() - 1.25).abs() < 1e-4);
        tracker.step(65.0);
        assert!((tracker.speed_multiplier() - 1.0).abs() < 1e-4);
    }
}
