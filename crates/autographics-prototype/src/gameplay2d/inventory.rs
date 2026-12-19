//! Item registry, stackable containers (Hotbar/Backpack/Chest/Shipping Bin),
//! crafting recipes, and background processing machines.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemQuality {
    #[default]
    Normal,
    Silver,
    Gold,
    Iridium,
}

impl ItemQuality {
    pub fn price_multiplier(self) -> f32 {
        match self {
            Self::Normal => 1.0,
            Self::Silver => 1.25,
            Self::Gold => 1.5,
            Self::Iridium => 2.0,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Tool,
    Seed,
    Crop,
    Fruit,
    Forage,
    Food,
    AnimalProduct,
    Fish,
    Mineral,
    Material,
    Equipment,
    Quest,
    #[default]
    Misc,
}

impl ItemCategory {
    pub fn display_label(self) -> &'static str {
        match self {
            Self::Tool => "工具",
            Self::Seed => "种子",
            Self::Crop => "作物",
            Self::Fruit => "水果",
            Self::Forage => "采集",
            Self::Food => "料理",
            Self::AnimalProduct => "畜产",
            Self::Fish => "鱼类",
            Self::Mineral => "矿物",
            Self::Material => "材料",
            Self::Equipment => "装备",
            Self::Quest => "任务",
            Self::Misc => "杂项",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Seed => "seed",
            Self::Crop => "crop",
            Self::Fruit => "fruit",
            Self::Forage => "forage",
            Self::Food => "food",
            Self::AnimalProduct => "animal_product",
            Self::Fish => "fish",
            Self::Mineral => "mineral",
            Self::Material => "material",
            Self::Equipment => "equipment",
            Self::Quest => "quest",
            Self::Misc => "misc",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "tool" => Self::Tool,
            "seed" => Self::Seed,
            "crop" => Self::Crop,
            "fruit" => Self::Fruit,
            "forage" => Self::Forage,
            "food" => Self::Food,
            "animal_product" | "animal" => Self::AnimalProduct,
            "fish" => Self::Fish,
            "mineral" => Self::Mineral,
            "material" => Self::Material,
            "equipment" | "equip" => Self::Equipment,
            "quest" => Self::Quest,
            _ => Self::Misc,
        }
    }

    pub const ALL: &'static [ItemCategory] = &[
        Self::Tool,
        Self::Seed,
        Self::Crop,
        Self::Fruit,
        Self::Forage,
        Self::Food,
        Self::AnimalProduct,
        Self::Fish,
        Self::Mineral,
        Self::Material,
        Self::Equipment,
        Self::Quest,
        Self::Misc,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsumableEffect2d {
    #[serde(default)]
    pub stamina_restore: i32,
    #[serde(default)]
    pub hp_restore: i32,
    #[serde(default = "default_true")]
    pub quality_scales: bool,
    #[serde(default)]
    pub buff_kind: Option<String>,
    #[serde(default)]
    pub buff_magnitude: f32,
    #[serde(default)]
    pub buff_duration_sec: f32,
    #[serde(default)]
    pub use_sfx: Option<String>,
    #[serde(default)]
    pub use_particles: Option<String>,
}

impl Default for ConsumableEffect2d {
    fn default() -> Self {
        Self {
            stamina_restore: 20,
            hp_restore: 10,
            quality_scales: true,
            buff_kind: None,
            buff_magnitude: 0.0,
            buff_duration_sec: 0.0,
            use_sfx: None,
            use_particles: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    #[serde(default = "default_max_stack")]
    pub max_stack: u32,
    #[serde(default)]
    pub sell_price: u32,
    #[serde(default)]
    pub edible: bool,
    #[serde(default)]
    pub tool_kind: Option<String>,
    #[serde(default)]
    pub category: ItemCategory,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub buy_price: u32,
    #[serde(default)]
    pub consumable: Option<ConsumableEffect2d>,
}

impl ItemDef {
    pub fn is_consumable(&self) -> bool {
        self.edible || self.consumable.is_some()
    }

    /// Returns `(stamina_restore, hp_restore)` scaled by item quality when enabled.
    pub fn effective_restore(&self, quality: ItemQuality) -> (i32, i32) {
        if let Some(c) = &self.consumable {
            let mul = if c.quality_scales {
                quality.price_multiplier()
            } else {
                1.0
            };
            (
                (c.stamina_restore as f32 * mul).round() as i32,
                (c.hp_restore as f32 * mul).round() as i32,
            )
        } else if self.edible {
            let mul = quality.price_multiplier();
            ((15.0 * mul).round() as i32, (8.0 * mul).round() as i32)
        } else {
            (0, 0)
        }
    }
}

fn default_max_stack() -> u32 {
    99
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemStack {
    pub item_id: String,
    pub count: u32,
    #[serde(default)]
    pub quality: ItemQuality,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ItemRegistry {
    defs: BTreeMap<String, ItemDef>,
}

impl ItemRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, def: ItemDef) {
        self.defs.insert(def.id.clone(), def);
    }

    pub fn get(&self, id: &str) -> Option<&ItemDef> {
        self.defs.get(id)
    }

    pub fn max_stack(&self, id: &str) -> u32 {
        self.defs.get(id).map(|d| d.max_stack.max(1)).unwrap_or(99)
    }

    pub fn all_defs(&self) -> Vec<&ItemDef> {
        self.defs.values().collect()
    }

    pub fn remove(&mut self, id: &str) -> Option<ItemDef> {
        self.defs.remove(id)
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
}

/// Fixed-capacity item slot container supporting merge, split, swap, sort, and shipping.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    pub slots: Vec<Option<ItemStack>>,
}

impl Container {
    pub fn new(capacity: usize) -> Self {
        Self {
            slots: vec![None; capacity],
        }
    }

    pub fn new_hotbar() -> Self {
        Self::new(12)
    }

    pub fn new_backpack() -> Self {
        Self::new(36)
    }

    pub fn new_chest() -> Self {
        Self::new(24)
    }

    pub fn new_shipping_bin() -> Self {
        Self::new(24)
    }

    /// Adds `count` of `(item_id, quality)`, merging into partial stacks first.
    /// Returns any unaccepted remainder if the container runs out of room.
    pub fn add_item(
        &mut self,
        item_id: &str,
        mut count: u32,
        quality: ItemQuality,
        reg: &ItemRegistry,
    ) -> u32 {
        if count == 0 {
            return 0;
        }
        let max_s = reg.max_stack(item_id);
        for slot in &mut self.slots {
            if count == 0 {
                break;
            }
            if let Some(st) = slot {
                if st.item_id == item_id && st.quality == quality && st.count < max_s {
                    let room = max_s - st.count;
                    let add = room.min(count);
                    st.count += add;
                    count -= add;
                }
            }
        }
        for slot in &mut self.slots {
            if count == 0 {
                break;
            }
            if slot.is_none() {
                let add = count.min(max_s);
                *slot = Some(ItemStack {
                    item_id: item_id.to_string(),
                    count: add,
                    quality,
                });
                count -= add;
            }
        }
        count
    }

    pub fn remove_item(&mut self, item_id: &str, mut count: u32) -> u32 {
        let mut removed = 0;
        for slot in &mut self.slots {
            if count == 0 {
                break;
            }
            let take = match slot {
                Some(st) if st.item_id == item_id => st.count.min(count),
                _ => 0,
            };
            if take > 0 {
                if let Some(st) = slot {
                    st.count -= take;
                    if st.count == 0 {
                        *slot = None;
                    }
                }
                count -= take;
                removed += take;
            }
        }
        removed
    }

    pub fn count_of(&self, item_id: &str) -> u32 {
        self.slots
            .iter()
            .filter_map(|s| s.as_ref())
            .filter(|s| s.item_id == item_id)
            .map(|s| s.count)
            .sum()
    }

    pub fn split_slot(&mut self, slot_idx: usize, take_count: u32) -> Option<ItemStack> {
        let slot = self.slots.get_mut(slot_idx)?;
        let st = slot.as_mut()?;
        if take_count == 0 || take_count > st.count {
            return None;
        }
        let quality = st.quality;
        let item_id = st.item_id.clone();
        if take_count == st.count {
            *slot = None;
        } else {
            st.count -= take_count;
        }
        Some(ItemStack {
            item_id,
            count: take_count,
            quality,
        })
    }

    pub fn swap_slots(&mut self, a: usize, b: usize) -> bool {
        if a >= self.slots.len() || b >= self.slots.len() {
            return false;
        }
        self.slots.swap(a, b);
        true
    }

    /// Merges matching `(item_id, quality)` stacks and sorts non-empty slots deterministically.
    pub fn sort(&mut self, reg: &ItemRegistry) {
        let cap = self.slots.len();
        let existing: Vec<ItemStack> = self.slots.iter_mut().filter_map(|s| s.take()).collect();
        let mut compacted = Self::new(cap);
        for st in existing {
            compacted.add_item(&st.item_id, st.count, st.quality, reg);
        }
        let mut items: Vec<ItemStack> = compacted.slots.into_iter().flatten().collect();
        items.sort_by(|a, b| a.item_id.cmp(&b.item_id).then_with(|| b.quality.cmp(&a.quality)));
        for (i, st) in items.into_iter().take(cap).enumerate() {
            self.slots[i] = Some(st);
        }
    }

    pub fn transfer_slot(
        &mut self,
        src_slot: usize,
        dst: &mut Container,
        reg: &ItemRegistry,
    ) -> bool {
        let Some(Some(st)) = self.slots.get(src_slot).cloned() else {
            return false;
        };
        let leftover = dst.add_item(&st.item_id, st.count, st.quality, reg);
        if leftover == st.count {
            return false;
        }
        if leftover == 0 {
            self.slots[src_slot] = None;
        } else if let Some(Some(cur)) = self.slots.get_mut(src_slot) {
            cur.count = leftover;
        }
        true
    }

    /// Liquidates all items placed in a shipping bin and clears it.
    pub fn settle_shipping_bin(&mut self, reg: &ItemRegistry) -> u64 {
        let mut gold = 0u64;
        for slot in &mut self.slots {
            if let Some(st) = slot.take() {
                let base = reg.get(&st.item_id).map(|d| d.sell_price).unwrap_or(0) as f32;
                let each = (base * st.quality.price_multiplier()).round() as u64;
                gold += each * u64::from(st.count);
            }
        }
        gold
    }

    pub fn item_totals(&self) -> BTreeMap<String, u32> {
        let mut map = BTreeMap::new();
        for st in self.slots.iter().flatten() {
            *map.entry(st.item_id.clone()).or_insert(0) += st.count;
        }
        map
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeIngredient {
    pub item_id: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CraftRecipe {
    pub id: String,
    pub output_id: String,
    #[serde(default = "default_one_u32")]
    pub output_count: u32,
    pub ingredients: Vec<RecipeIngredient>,
}

fn default_one_u32() -> u32 {
    1
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CraftingBook {
    recipes: BTreeMap<String, CraftRecipe>,
}

impl CraftingBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_recipe(&mut self, recipe: CraftRecipe) {
        self.recipes.insert(recipe.id.clone(), recipe);
    }

    pub fn recipes(&self) -> impl Iterator<Item = &CraftRecipe> {
        self.recipes.values()
    }

    pub fn can_craft(&self, recipe_id: &str, inv: &Container) -> bool {
        let Some(rec) = self.recipes.get(recipe_id) else {
            return false;
        };
        rec.ingredients
            .iter()
            .all(|ing| inv.count_of(&ing.item_id) >= ing.count)
    }

    pub fn craft(
        &self,
        recipe_id: &str,
        inv: &mut Container,
        reg: &ItemRegistry,
    ) -> Result<ItemStack, String> {
        let rec = self
            .recipes
            .get(recipe_id)
            .ok_or_else(|| format!("unknown recipe {recipe_id:?}"))?;
        if !self.can_craft(recipe_id, inv) {
            return Err(format!("missing ingredients for recipe {recipe_id:?}"));
        }
        let mut trial = inv.clone();
        for ing in &rec.ingredients {
            trial.remove_item(&ing.item_id, ing.count);
        }
        let leftover = trial.add_item(&rec.output_id, rec.output_count, ItemQuality::Normal, reg);
        if leftover > 0 {
            return Err(format!("inventory full crafting {recipe_id:?}"));
        }
        *inv = trial;
        Ok(ItemStack {
            item_id: rec.output_id.clone(),
            count: rec.output_count,
            quality: ItemQuality::Normal,
        })
    }
}

/// Time-based processing machine (e.g. rice mill, preserve jar, furnace) that
/// ticks regardless of whether the player is currently on that map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineInstance {
    pub id: String,
    pub map_id: String,
    #[serde(default)]
    pub pos: [f32; 2],
    #[serde(default)]
    pub output_id: Option<String>,
    #[serde(default = "default_one_u32")]
    pub output_count: u32,
    #[serde(default)]
    pub remaining_minutes: u32,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub ready: bool,
}

impl MachineInstance {
    pub fn start_processing(
        &mut self,
        output_id: impl Into<String>,
        output_count: u32,
        duration_minutes: u32,
    ) -> bool {
        if self.active || self.ready {
            return false;
        }
        self.output_id = Some(output_id.into());
        self.output_count = output_count.max(1);
        self.remaining_minutes = duration_minutes;
        if duration_minutes == 0 {
            self.active = false;
            self.ready = true;
        } else {
            self.active = true;
            self.ready = false;
        }
        true
    }

    pub fn tick_minutes(&mut self, delta: u32) {
        if !self.active || self.ready {
            return;
        }
        if delta >= self.remaining_minutes {
            self.remaining_minutes = 0;
            self.active = false;
            self.ready = true;
        } else {
            self.remaining_minutes -= delta;
        }
    }

    pub fn collect_ready(
        &mut self,
        inv: &mut Container,
        reg: &ItemRegistry,
    ) -> Result<Option<ItemStack>, String> {
        if !self.ready {
            return Ok(None);
        }
        let Some(out_id) = self.output_id.clone() else {
            self.ready = false;
            return Ok(None);
        };
        let leftover = inv.add_item(&out_id, self.output_count, ItemQuality::Normal, reg);
        if leftover > 0 {
            return Err("inventory full collecting machine output".into());
        }
        let st = ItemStack {
            item_id: out_id,
            count: self.output_count,
            quality: ItemQuality::Normal,
        };
        self.output_id = None;
        self.ready = false;
        Ok(Some(st))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_def_backwards_compat_and_quality_scaled_restore() {
        let legacy_json = r#"{"id":"old_berry","name":"Old Berry","max_stack":99,"sell_price":20,"edible":true,"tool_kind":null}"#;
        let legacy: ItemDef = serde_json::from_str(legacy_json).expect("legacy item deserializes");
        assert!(legacy.is_consumable());
        assert_eq!(legacy.category, ItemCategory::Misc);
        assert_eq!(legacy.effective_restore(ItemQuality::Normal), (15, 8));
        assert_eq!(legacy.effective_restore(ItemQuality::Gold), (23, 12));

        let peach_json = r#"{
            "id":"peach_berry",
            "name":"Peach Berry",
            "max_stack":99,
            "sell_price":110,
            "edible":true,
            "category":"fruit",
            "description":"Sweet orchard peach",
            "consumable":{"stamina_restore":28,"hp_restore":18,"quality_scales":true}
        }"#;
        let peach: ItemDef = serde_json::from_str(peach_json).expect("peach deserializes");
        assert_eq!(peach.category, ItemCategory::Fruit);
        assert_eq!(peach.effective_restore(ItemQuality::Normal), (28, 18));
        assert_eq!(peach.effective_restore(ItemQuality::Gold), (42, 27));
        assert_eq!(peach.effective_restore(ItemQuality::Iridium), (56, 36));
    }
}
