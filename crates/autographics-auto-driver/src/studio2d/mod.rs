//! Native `age-2d-studio` workbench (TileSet Editor + TileMap Level Editor +
//! IcedSurface UI + `Window2dSession` live play preview).

pub mod session;
pub mod studio_ui;
pub mod tilemap_editor;
pub mod tileset_editor;

pub use session::{Studio2dAction, Studio2dReport, Studio2dSession};
pub use studio_ui::{Studio2dUi, StudioUiMsg, StudioUiTab};
pub use tilemap_editor::TileMapEditor;
pub use tileset_editor::TileSetEditor;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::window2d::Game2dAction;
    use agp::render2d::autobump::AutoBumpConfig;
    use agp::render2d::{
        AutoTileMode, AutoTileRule, GridLayout, LayerPass, TerrainDef, TileSetAtlas, TileSetV2,
    };
    use agp::renderer::GpuDevice;

    fn write_test_atlas(dir: &std::path::Path) -> (String, Vec<u8>) {
        let mut rgba = vec![0u8; 64 * 32 * 4];
        // Left 16x16: solid green grass
        for y in 0..16 {
            for x in 0..16 {
                let i = (y * 64 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[80, 180, 75, 255]);
            }
        }
        // Col 1 (16..32, 0..16): brown road center
        for y in 0..16 {
            for x in 16..32 {
                let i = (y * 64 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[170, 145, 110, 255]);
            }
        }
        // Col 2 (32..48, 0..16): road E/W variant
        for y in 2..14 {
            for x in 32..48 {
                let i = (y * 64 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[185, 155, 115, 255]);
            }
        }
        // Col 3 (48..64, 0..32): tall tree with wide canopy (y 0..18) and narrow trunk (x 53..59, y 18..32)
        for y in 0..18 {
            for x in 49..63 {
                let i = (y * 64 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[40, 130, 50, 255]);
            }
        }
        for y in 18..32 {
            for x in 53..59 {
                let i = (y * 64 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[120, 75, 45, 255]);
            }
        }
        let png = agp::assets::encode_png_rgba(64, 32, &rgba).unwrap();
        let p = dir.join("studio_atlas.png");
        fs::write(&p, &png).unwrap();
        ("studio_atlas.png".into(), png)
    }

    #[test]
    fn studio2d_tileset_slice_autobump_lock_and_undo_redo() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio2d_ts_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (rel, png) = write_test_atlas(&dir);
        let img = agp::assets::decode_png_bytes(&png, &agp::renderer::capture::sha256_hex(&png)).unwrap();

        let mut ed = TileSetEditor::new(TileSetV2::empty());
        ed.add_atlas(TileSetAtlas {
            id: "main".into(),
            path: rel,
            sha256: None,
            width: 64,
            height: 32,
        })
        .unwrap();
        let ids = ed.slice_grid("main", 16, 16, 1).unwrap();
        assert_eq!(ids.len(), 8);
        assert!(ed.undo());
        assert_eq!(ed.tileset.tiles().len(), 0);
        assert!(ed.redo());
        assert_eq!(ed.tileset.tiles().len(), 8);

        assert!(ed.run_autobump(4, &img, &AutoBumpConfig::top_down_default()).unwrap());
        assert!(ed.tileset.tile(4).unwrap().solid);

        // Lock manual polygon and ensure batch AutoBump does NOT overwrite it.
        ed.set_manual_bump_polygon(4, vec![[-0.2, -0.2], [0.2, -0.2], [0.0, 0.2]], true)
            .unwrap();
        assert!(!ed.run_autobump(4, &img, &AutoBumpConfig::top_down_default()).unwrap());
        assert_eq!(ed.autobump_skipped_locked, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio2d_tilemap_terrain_brush_square_to_iso_save_and_play_preview() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio2d_full_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (rel, _) = write_test_atlas(&dir);

        let rules = (0u8..16)
            .map(|m| AutoTileRule {
                terrain: 1,
                mask: Some(m),
                peering: None,
                tile_id: if m == 10 { 3 } else { 2 },
            })
            .collect();

        let actions = vec![
            Studio2dAction::AddAtlas {
                id: "main".into(),
                path: rel,
                width: 64,
                height: 32,
            },
            Studio2dAction::SliceGrid {
                atlas_id: "main".into(),
                cell_w: 16,
                cell_h: 16,
                start_id: 1,
            },
            Studio2dAction::ConfigureTerrainSet {
                id: 1,
                name: "road".into(),
                mode: AutoTileMode::Cardinal4,
                terrains: vec![TerrainDef {
                    id: 1,
                    name: "dirt".into(),
                    default_tile: 2,
                }],
                rules,
            },
            Studio2dAction::EnsureLayer {
                name: "ground".into(),
                pass: LayerPass::Ground,
                order: 0,
                elevation: 0,
            },
            Studio2dAction::PaintTile {
                layer: 0,
                x: 1,
                y: 1,
                tile_id: 1,
            },
            Studio2dAction::PaintTerrain {
                layer: 0,
                x: 2,
                y: 2,
                terrain_set: 1,
                terrain_id: 1,
            },
            Studio2dAction::PaintTerrain {
                layer: 0,
                x: 3,
                y: 2,
                terrain_set: 1,
                terrain_id: 1,
            },
            Studio2dAction::PaintTerrain {
                layer: 0,
                x: 4,
                y: 2,
                terrain_set: 1,
                terrain_id: 1,
            },
            Studio2dAction::PlaceSpawn { pos: [2.5, 2.5] },
            Studio2dAction::CaptureViewport {
                label: "square_vp".into(),
            },
            Studio2dAction::SetProjection {
                layout: GridLayout::IsometricDiamond,
                tile_w: 2.0,
                tile_h: 1.0,
            },
            Studio2dAction::SetCamera {
                left: -5.0,
                top: 0.0,
                width: 12.0,
                height: 6.75,
            },
            Studio2dAction::CaptureViewport {
                label: "iso_vp".into(),
            },
            Studio2dAction::CaptureStudioUi {
                label: "studio_ui".into(),
            },
            Studio2dAction::SaveProject {
                tileset_file: "tileset.json".into(),
                tilemap_file: "map.json".into(),
                project_file: "project.json".into(),
                title: "studio_roundtrip".into(),
            },
            Studio2dAction::PlayPreview {
                label: "play".into(),
                actions: vec![
                    Game2dAction::Move {
                        dx: 1.0,
                        dy: 0.0,
                        steps: 10,
                        dt: 1.0 / 60.0,
                    },
                    Game2dAction::Capture {
                        label: "play_shot".into(),
                    },
                ],
            },
        ];

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess.run_script(&gpu, &actions, &dir.join("out")).unwrap();
        assert_eq!(rep.tile_count, 8);
        assert_eq!(rep.layout, GridLayout::IsometricDiamond);
        assert_eq!(rep.saved_files.len(), 3);
        assert_eq!(rep.viewport_captures.len(), 2);
        assert_eq!(rep.ui_captures.len(), 1);
        assert_eq!(rep.play_preview_captures.len(), 1);
        assert!(rep.validation_issues.is_empty());
        // Center road cell (3,2) should resolve E+W mask=10 -> tile_id=3
        assert_eq!(sess.map_editor.map.get_tile(0, 3, 2).unwrap().tile_id, 3);
        let _ = fs::remove_dir_all(&dir);
    }
}
