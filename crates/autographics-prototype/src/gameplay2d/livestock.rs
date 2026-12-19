//! Stardew-style barn/coop livestock care, friendship/mood progression,
//! daily produce generation with quality tiers, and grazing simulation (`W2D-23`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::inventory::{Container, ItemQuality, ItemRegistry, ItemStack};

/// Livestock species category supporting classic farm animals plus custom species.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimalSpecies {
    Hen,
    Duck,
    Cow,
    Sheep,
    Custom(String),
}

/// Static definition for a registerable livestock breed/species.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimalDef {
    pub id: String,
    pub name: String,
    pub species: AnimalSpecies,
    pub produce_item: String,
    pub deluxe_produce_item: Option<String>,
    pub produce_interval_days: u32,
    pub buy_price: u64,
}

/// Runtime state for an individual farm animal living in a map zone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimalInstance {
    pub id: String,
    pub def_id: String,
    pub name: String,
    pub species: AnimalSpecies,
    pub zone: String,
    pub pos: [f32; 2],
    pub home_pos: [f32; 2],
    pub friendship: u16,
    pub mood: u8,
    pub fed_today: bool,
    pub petted_today: bool,
    pub grazed_outside: bool,
    pub days_since_produce: u32,
    pub ready_produce: Option<ItemStack>,
}

impl AnimalInstance {
    /// Friendship expressed as 0..=5 half-star-free full hearts (200 pts per heart).
    pub fn hearts(&self) -> u8 {
        (self.friendship / 200).min(5) as u8
    }

    pub fn phase_offset(&self) -> f32 {
        let mut h = 0u32;
        for b in self.id.bytes() {
            h = h.wrapping_mul(31).wrapping_add(u32::from(b));
        }
        (h % 360) as f32 * 0.017_453_3
    }
}

/// Feedback returned when petting an animal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetResult {
    pub animal_id: String,
    pub hearts: u8,
    pub mood: u8,
    pub already_petted: bool,
}

/// Registry and live manager for all farm livestock.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LivestockBook {
    pub defs: BTreeMap<String, AnimalDef>,
    pub animals: Vec<AnimalInstance>,
}

impl LivestockBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_def(&mut self, def: AnimalDef) {
        self.defs.insert(def.id.clone(), def);
    }

    pub fn add_animal(
        &mut self,
        id: impl Into<String>,
        def_id: impl Into<String>,
        name: impl Into<String>,
        zone: impl Into<String>,
        pos: [f32; 2],
    ) -> Result<(), String> {
        let def_key = def_id.into();
        let def = self
            .defs
            .get(&def_key)
            .ok_or_else(|| format!("livestock: unknown def {def_key:?}"))?
            .clone();
        self.animals.push(AnimalInstance {
            id: id.into(),
            def_id: def_key,
            name: name.into(),
            species: def.species,
            zone: zone.into(),
            pos,
            home_pos: pos,
            friendship: 120,
            mood: 150,
            fed_today: false,
            petted_today: false,
            grazed_outside: false,
            days_since_produce: 0,
            ready_produce: None,
        });
        Ok(())
    }

    pub fn animals_in_zone(&self, zone: &str) -> Vec<&AnimalInstance> {
        self.animals.iter().filter(|a| a.zone == zone).collect()
    }

    pub fn find_nearest_in_zone(&self, zone: &str, pos: [f32; 2], max_dist: f32) -> Option<String> {
        let mut best: Option<(f32, &str)> = None;
        for a in &self.animals {
            if a.zone != zone {
                continue;
            }
            let d = (a.pos[0] - pos[0]).hypot(a.pos[1] - pos[1]);
            if d <= max_dist && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, a.id.as_str()));
            }
        }
        best.map(|(_, id)| id.to_string())
    }

    pub fn feed_animal(&mut self, animal_id: &str) -> Result<bool, String> {
        let a = self
            .animals
            .iter_mut()
            .find(|x| x.id == animal_id)
            .ok_or_else(|| format!("livestock: unknown animal {animal_id:?}"))?;
        if a.fed_today {
            return Ok(false);
        }
        a.fed_today = true;
        a.mood = a.mood.saturating_add(35).min(255);
        a.friendship = (a.friendship + 10).min(1000);
        Ok(true)
    }

    pub fn pet_animal(&mut self, animal_id: &str) -> Result<PetResult, String> {
        let a = self
            .animals
            .iter_mut()
            .find(|x| x.id == animal_id)
            .ok_or_else(|| format!("livestock: unknown animal {animal_id:?}"))?;
        if a.petted_today {
            return Ok(PetResult {
                animal_id: a.id.clone(),
                hearts: a.hearts(),
                mood: a.mood,
                already_petted: true,
            });
        }
        a.petted_today = true;
        a.friendship = (a.friendship + 45).min(1000);
        a.mood = a.mood.saturating_add(40).min(255);
        Ok(PetResult {
            animal_id: a.id.clone(),
            hearts: a.hearts(),
            mood: a.mood,
            already_petted: false,
        })
    }

    pub fn graze_all_in_zone(&mut self, zone: &str, sunny: bool) -> usize {
        if !sunny {
            return 0;
        }
        let mut count = 0;
        for a in &mut self.animals {
            if a.zone == zone && !a.grazed_outside {
                a.grazed_outside = true;
                a.fed_today = true;
                a.mood = a.mood.saturating_add(45).min(255);
                a.friendship = (a.friendship + 12).min(1000);
                count += 1;
            }
        }
        count
    }

    /// Rolls overnight produce and updates mood/daily flags. Returns newly spawned produce count.
    pub fn advance_day(&mut self, _reg: &ItemRegistry) -> usize {
        let mut spawned = 0;
        for a in &mut self.animals {
            let Some(def) = self.defs.get(&a.def_id) else {
                continue;
            };
            if a.fed_today {
                a.days_since_produce += 1;
                if a.ready_produce.is_none()
                    && a.days_since_produce >= def.produce_interval_days.max(1)
                {
                    a.days_since_produce = 0;
                    let score = u32::from(a.friendship) + u32::from(a.mood) * 2;
                    let quality = if score >= 1150 {
                        ItemQuality::Iridium
                    } else if score >= 820 {
                        ItemQuality::Gold
                    } else if score >= 520 {
                        ItemQuality::Silver
                    } else {
                        ItemQuality::Normal
                    };
                    let item_id = if a.friendship >= 600 && a.mood >= 200 {
                        def.deluxe_produce_item
                            .clone()
                            .unwrap_or_else(|| def.produce_item.clone())
                    } else {
                        def.produce_item.clone()
                    };
                    a.ready_produce = Some(ItemStack {
                        item_id,
                        count: 1,
                        quality,
                    });
                    spawned += 1;
                }
            } else {
                a.mood = a.mood.saturating_sub(35);
                a.friendship = a.friendship.saturating_sub(15);
            }
            a.fed_today = false;
            a.petted_today = false;
            a.grazed_outside = false;
        }
        spawned
    }

    pub fn collect_produce(
        &mut self,
        animal_id: &str,
        bag: &mut Container,
        reg: &ItemRegistry,
    ) -> Result<Option<ItemStack>, String> {
        let a = self
            .animals
            .iter_mut()
            .find(|x| x.id == animal_id)
            .ok_or_else(|| format!("livestock: unknown animal {animal_id:?}"))?;
        let Some(stack) = a.ready_produce.take() else {
            return Ok(None);
        };
        let leftover = bag.add_item(&stack.item_id, stack.count, stack.quality, reg);
        if leftover > 0 {
            a.ready_produce = Some(stack);
            return Err("livestock: backpack full collecting produce".into());
        }
        Ok(Some(stack))
    }

    pub fn step_wander(&mut self, _dt: f32, elapsed: f32) {
        for a in &mut self.animals {
            let ph = a.phase_offset();
            a.pos[0] = a.home_pos[0] + (elapsed * 0.65 + ph).sin() * 0.85;
            a.pos[1] = a.home_pos[1] + (elapsed * 0.45 + ph * 1.3).cos() * 0.35;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay2d::inventory::ItemDef;

    fn sample_reg() -> ItemRegistry {
        let mut reg = ItemRegistry::new();
        for id in ["fresh_egg", "fresh_milk", "large_milk"] {
            reg.register(ItemDef {
                id: id.into(),
                name: id.into(),
                max_stack: 99,
                sell_price: 50,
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
    fn livestock_feed_pet_produce_quality_and_collect_work() {
        let reg = sample_reg();
        let mut book = LivestockBook::new();
        book.register_def(AnimalDef {
            id: "cow".into(),
            name: "Pasture Cow".into(),
            species: AnimalSpecies::Cow,
            produce_item: "fresh_milk".into(),
            deluxe_produce_item: Some("large_milk".into()),
            produce_interval_days: 1,
            buy_price: 400,
        });
        book.add_animal("qing_niu", "cow", "QingNiu", "bamboo_pasture", [14.0, 9.0])
            .unwrap();

        assert!(book.feed_animal("qing_niu").unwrap());
        assert!(!book.feed_animal("qing_niu").unwrap());
        let p1 = book.pet_animal("qing_niu").unwrap();
        assert!(!p1.already_petted);
        let p2 = book.pet_animal("qing_niu").unwrap();
        assert!(p2.already_petted);

        assert_eq!(book.advance_day(&reg), 1);
        let mut bag = Container::new(12);
        let got = book
            .collect_produce("qing_niu", &mut bag, &reg)
            .unwrap()
            .expect("produce ready");
        assert_eq!(got.item_id, "fresh_milk");
        assert!(got.quality >= ItemQuality::Silver);
        assert_eq!(bag.count_of("fresh_milk"), 1);

        // Push friendship high to unlock deluxe item and higher quality tier
        book.animals[0].friendship = 700;
        book.animals[0].mood = 240;
        book.feed_animal("qing_niu").unwrap();
        assert_eq!(book.advance_day(&reg), 1);
        let deluxe = book
            .collect_produce("qing_niu", &mut bag, &reg)
            .unwrap()
            .expect("deluxe produce");
        assert_eq!(deluxe.item_id, "large_milk");
        assert_eq!(deluxe.quality, ItemQuality::Iridium);
    }

    #[test]
    fn unfed_animal_loses_mood_and_skips_produce_and_wanders_bounded() {
        let reg = sample_reg();
        let mut book = LivestockBook::new();
        book.register_def(AnimalDef {
            id: "hen".into(),
            name: "Hen".into(),
            species: AnimalSpecies::Hen,
            produce_item: "fresh_egg".into(),
            deluxe_produce_item: None,
            produce_interval_days: 1,
            buy_price: 150,
        });
        book.add_animal("xiao_hua", "hen", "XiaoHua", "bamboo_pasture", [10.0, 10.0])
            .unwrap();
        let before_mood = book.animals[0].mood;
        assert_eq!(book.advance_day(&reg), 0);
        assert!(book.animals[0].mood < before_mood);
        assert!(book.animals[0].ready_produce.is_none());

        book.step_wander(0.016, 1.5);
        assert!((book.animals[0].pos[0] - 10.0).abs() <= 0.9);
        assert!((book.animals[0].pos[1] - 10.0).abs() <= 0.4);
    }
}
