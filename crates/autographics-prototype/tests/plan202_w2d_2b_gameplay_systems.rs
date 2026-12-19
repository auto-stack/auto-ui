//! PLAN-202 W2D-2B tests: AStarGrid2d, Inventory/Crafting/Machine,
//! WorldClock/Warp/NpcSchedule/Dialogue, SaveV2 atomic+tamper, and IcedSurface HUD.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use agp::assets::encode_png_rgba;
use agp::gameplay2d::{
    check_warp, load_verified, save_atomic, AStarGrid2d, Container, CraftRecipe, CraftingBook,
    DialogueChoice, DialogueEffect, DialogueNode, DialogueSession, DialogueTree, Game2dHudUi,
    HudAction, ItemDef, ItemQuality, ItemRegistry, MachineInstance, NpcAgent, NpcScheduleEntry,
    RecipeIngredient, SaveV2Payload, Season, WarpPortal, WorldClock,
};
use agp::host::iced_surface::{IcedSurface, SurfaceUi};
use agp::render2d::{GridProjection, LayerPass, TileCellV2, TileMapV2, TileSetV2};
use agp::renderer::{capture::capture_png, GpuDevice};
use iced_wgpu::core::{mouse, Size};

#[test]
fn astar_reads_tilemap_v2_blocks_solids_and_prefers_low_cost_road() {
    let ts_bytes = serde_json::to_vec(&serde_json::json!({
        "schema": "age.tileset/2",
        "atlases": [{"id": "a", "path": "a.png", "width": 64, "height": 16}],
        "tiles": [
            {"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16], "props": {"nav_cost": 1.0}},
            {"id": 2, "name": "road", "atlas": "a", "rect": [16, 0, 16, 16], "props": {"nav_cost": 0.4}},
            {"id": 3, "name": "wall", "atlas": "a", "rect": [32, 0, 16, 16], "solid": true}
        ]
    }))
    .unwrap();
    let ts = TileSetV2::from_json_bytes(&ts_bytes).expect("tileset");

    let mut map = TileMapV2::new(GridProjection::square(1.0), ts).expect("TileMapV2");
    let layer = map.add_layer("ground", LayerPass::Ground, 0, 0);
    for y in 0..5 {
        for x in 0..7 {
            map.set_tile(layer, x, y, TileCellV2::new(1)).unwrap();
        }
    }
    // High-speed stone road along y=1 detouring around a wall at x=3, y=2..=4
    for x in 0..7 {
        map.set_tile(layer, x, 1, TileCellV2::new(2)).unwrap();
    }
    for y in 2..=4 {
        map.set_tile(layer, 3, y, TileCellV2::new(3)).unwrap();
    }

    let grid = AStarGrid2d::from_tilemap_v2(&map, [0, 0], [6, 4], false);
    let path = grid.find_path([0, 2], [6, 2]).expect("path");
    assert!(path.iter().all(|c| !(c[0] == 3 && c[1] >= 2)));
    assert!(path.iter().any(|c| *c == [3, 1]), "must route via road opening");
    assert!(grid.path_cost(&path) < 7.0);
}

#[test]
fn inventory_merge_split_sort_craft_shipping_and_machine_tick() {
    let mut reg = ItemRegistry::new();
    reg.register(ItemDef {
        id: "wheat".into(),
        name: "Wheat".into(),
        max_stack: 5,
        sell_price: 25,
        edible: false,
        tool_kind: None,
        category: Default::default(),
        description: String::new(),
        buy_price: 0,
        consumable: None,
    });
    reg.register(ItemDef {
        id: "flour".into(),
        name: "Flour".into(),
        max_stack: 99,
        sell_price: 60,
        edible: false,
        tool_kind: None,
        category: Default::default(),
        description: String::new(),
        buy_price: 0,
        consumable: None,
    });
    reg.register(ItemDef {
        id: "bread".into(),
        name: "Bread".into(),
        max_stack: 99,
        sell_price: 150,
        edible: true,
        tool_kind: None,
        category: Default::default(),
        description: String::new(),
        buy_price: 0,
        consumable: None,
    });

    let mut bag = Container::new_backpack();
    assert_eq!(bag.add_item("wheat", 7, ItemQuality::Normal, &reg), 0);
    assert_eq!(bag.count_of("wheat"), 7);
    let split = bag.split_slot(0, 2).expect("split");
    assert_eq!(split.count, 2);
    assert_eq!(bag.count_of("wheat"), 5);
    assert_eq!(bag.add_item("wheat", 2, ItemQuality::Gold, &reg), 0);
    bag.sort(&reg);
    assert_eq!(bag.count_of("wheat"), 7);

    let mut book = CraftingBook::new();
    book.add_recipe(CraftRecipe {
        id: "bake_bread".into(),
        output_id: "bread".into(),
        output_count: 1,
        ingredients: vec![RecipeIngredient {
            item_id: "wheat".into(),
            count: 3,
        }],
    });
    let crafted = book.craft("bake_bread", &mut bag, &reg).expect("craft");
    assert_eq!(crafted.item_id, "bread");
    assert_eq!(bag.count_of("wheat"), 4);

    let mut bin = Container::new_shipping_bin();
    assert!(bag.transfer_slot(0, &mut bin, &reg)); // transfer Bread
    let gold = bin.settle_shipping_bin(&reg);
    assert_eq!(gold, 150);

    let mut mill = MachineInstance {
        id: "mill_1".into(),
        map_id: "farm".into(),
        pos: [2.0, 2.0],
        output_id: None,
        output_count: 1,
        remaining_minutes: 0,
        active: false,
        ready: false,
    };
    assert!(mill.start_processing("flour", 2, 120));
    mill.tick_minutes(60);
    assert!(!mill.ready);
    mill.tick_minutes(60);
    assert!(mill.ready);
    let out = mill.collect_ready(&mut bag, &reg).unwrap().expect("collected");
    assert_eq!(out.item_id, "flour");
    assert_eq!(out.count, 2);
}

#[test]
fn world_clock_warp_npc_schedule_and_branching_dialogue() {
    let mut clock = WorldClock::default(); // Y1 Spring D01 06:00
    assert_eq!(clock.formatted_time(), "Y1 Spring D01 06:00");
    let slept = clock.sleep_to_next_day(1);
    assert_eq!(slept, 1440);
    assert_eq!(clock.day, 2);

    // Advance 27 more days to wrap into Summer
    for d in 0..27 {
        clock.sleep_to_next_day(d);
    }
    assert_eq!(clock.season, Season::Summer);
    assert_eq!(clock.day, 1);

    let portals = vec![WarpPortal {
        id: "to_cottage".into(),
        from_map: "farm".into(),
        min: [8.0, 6.0],
        max: [9.0, 7.0],
        to_map: "cottage".into(),
        target_pos: [3.0, 5.0],
    }];
    let w = check_warp(&portals, "farm", [8.5, 6.5]).expect("warp");
    assert_eq!(w.to_map, "cottage");

    let mut grid = AStarGrid2d::new([0, 0], [8, 4], false);
    grid.set_blocked([3, 2], true);
    let mut grids = BTreeMap::new();
    grids.insert("farm".into(), grid);

    let mut elder = NpcAgent::new(
        "elder",
        "Lin Bo",
        "a",
        [0, 0, 16, 16],
        "farm",
        [1.5, 2.5],
        3.0,
        vec![NpcScheduleEntry {
            start_minute: 360,
            map_id: "farm".into(),
            target_cell: [6, 2],
        }],
    );
    for _ in 0..60 {
        elder.step_schedule(&clock, &grids, 0.05);
    }
    assert!((elder.pos[0] - 6.5).abs() < 0.2);

    let mut nodes = BTreeMap::new();
    nodes.insert(
        "n0".into(),
        DialogueNode {
            id: "n0".into(),
            speaker: "Lin Bo".into(),
            text: "Take this gift!".into(),
            choices: vec![DialogueChoice {
                text: "Accept Seeds".into(),
                next_node: None,
                require_flag: None,
                effects: vec![
                    DialogueEffect::SetFlag {
                        flag: "met_elder".into(),
                    },
                    DialogueEffect::GiveItem {
                        item_id: "seed".into(),
                        count: 3,
                    },
                ],
            }],
        },
    );
    let mut sess = DialogueSession::start(
        "elder",
        DialogueTree {
            root: "n0".into(),
            nodes,
        },
    );
    let mut flags = BTreeSet::new();
    let effs = sess.choose(0, &mut flags).unwrap();
    assert!(!sess.active);
    assert!(flags.contains("met_elder"));
    assert_eq!(effs.len(), 2);
}

#[test]
fn save_v2_atomic_roundtrip_and_tamper_rejection() {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("age_save_v2_{stamp}"));
    let path = dir.join("slot1.json");
    let payload = SaveV2Payload {
        clock: WorldClock::default(),
        gold: 420,
        current_map: "farm".into(),
        player_pos: [12.5, 9.5],
        backpack: Container::new_backpack(),
        shipping_bin: Container::new_shipping_bin(),
        machines: vec![],
        dialogue_flags: ["met_elder".to_string()].into_iter().collect(),
        npc_friendship: BTreeMap::new(),
        npc_positions: BTreeMap::new(),
    };
    let sha = save_atomic(&path, &payload).expect("save_atomic");
    assert_eq!(sha.len(), 64);
    let loaded = load_verified(&path).expect("load_verified");
    assert_eq!(loaded, payload);

    // Tamper gold field directly in JSON without updating sha256
    let raw = fs::read_to_string(&path).unwrap().replace("420", "999999");
    fs::write(&path, raw).unwrap();
    assert!(load_verified(&path).is_err(), "tampered save must be rejected");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn iced_surface_renders_game2d_hud_and_toggles_backpack() {
    let gpu = GpuDevice::new().expect("GpuDevice");
    let mut surf = IcedSurface::new(&gpu, Size::new(640.0, 200.0), 1.0).expect("IcedSurface");
    let mut ui = Game2dHudUi::default();
    surf.frame(&mut ui, &[], mouse::Cursor::Unavailable);
    let (_, img1) = capture_png(&gpu, surf.target()).expect("capture1");
    let png1 = encode_png_rgba(img1.width(), img1.height(), img1.as_raw()).unwrap();
    assert!(img1.pixels().any(|p| p[0] > 120), "expected rendered HUD text/buttons");

    ui.update(HudAction::ToggleBackpack);
    surf.frame(&mut ui, &[], mouse::Cursor::Unavailable);
    let (_, img2) = capture_png(&gpu, surf.target()).expect("capture2");
    let png2 = encode_png_rgba(img2.width(), img2.height(), img2.as_raw()).unwrap();
    assert_ne!(png1, png2, "opening backpack must alter rendered HUD");
}
