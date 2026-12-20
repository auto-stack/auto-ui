//! Native `age-2d-studio` workbench (TileSet Editor + TileMap Level Editor +
//! Sprite Animation Editor + AI Prompt-to-Animation Pipeline +
//! IcedSurface UI + `Window2dSession` live play preview).

pub mod ai_anim;
pub mod debug_profiler;
pub mod environment_editor;
mod environment_gizmos;
mod environment_panel;
mod environment_store;
pub mod node_graph;
pub mod packager;
pub mod postprocess;
pub mod productivity;
pub mod rig_action_editor;
pub mod scene_editor;
pub mod script_dap;
pub mod script_lsp;
pub mod session;
pub mod sprite_editor;
pub mod studio_ui;
pub mod tilemap_editor;
pub mod tileset_editor;
pub mod viewport_editors;
pub mod workbench;

pub use ai_anim::{CloudProviderConfig, PromptAnimRequest, PromptToAnimOutput, PromptToAnimPipeline};
pub use debug_profiler::{
    DebugOverlay2d, DebugOverlayFlags, DebugOverlayScene, FrameProfiler2d, FrameProfilerSummary,
    ProfileFrameSample,
};
pub use node_graph::{
    domain_node_color, GraphEdge2d, GraphNode2d, GraphPort, NodeGraph2d, NodeGraphDomain,
    PortDataType, PortDirection,
};
pub use packager::{ExportManifest, ExportPlatform, PckEntry, PckPackager, PCK_MAGIC};
pub use postprocess::{
    calibrate_sheet_autobump, extract_palette_from_image, quantize_palette,
    remove_background_chroma, slice_and_align_foot_centroid, ChromaKeyConfig,
};
pub use productivity::{
    AssetThumbInfo, AssetThumbnailCache, DocumentTabManager, HistoryDomain, HistoryEntryRecord,
    HotReloadSummary, SceneDocumentTab, StudioAssetEntry, UndoHistoryLog,
};
pub use rig_action_editor::RigActionEditor2d;
pub use scene_editor::{
    AlignMode2d, Gizmo2dMode, InspectorPropPatch, SceneEditor2d, SignalBindingRecord,
};
pub use script_dap::{DapFrameInfo, DapPausedSnapshot, ScriptDapServer};
pub use script_lsp::{LspDiagnostic, ScriptLspServer};
pub use session::{Studio2dAction, Studio2dReport, Studio2dSession};
pub use sprite_editor::{SpriteAnimEditor, SpriteFrameMeta, SpriteSheetDoc, SPRITE_SHEET_SCHEMA};
pub use studio_ui::{Studio2dUi, StudioToolMode, StudioUiMsg, StudioUiTab, StudioViewMode};
pub use tilemap_editor::{AutoTilePreviewCell, TileMapEditor};
pub use tileset_editor::TileSetEditor;
pub use viewport_editors::{
    EditablePath2d, EditablePolygon2d, KeyframeEasing, LiveDebuggerState, PolygonLayerKind,
    TimelineEditor2d, TimelineTrack2d,
};
pub use workbench::{DockRects, Studio2dWorkbench};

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

    #[test]
    fn postprocess_chroma_key_and_foot_alignment_eliminates_jitter() {
        let fw = 32u32;
        let fh = 32u32;
        let cols = 4u32;
        let w = fw * cols;
        let h = fh;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[255, 0, 255, 255]);
        }
        // Paint 4 sprites with wildly varying vertical offsets (jitter 5px across cells)
        let foot_offsets = [24u32, 27, 29, 25];
        for (c, &foot_y) in foot_offsets.iter().enumerate() {
            let cx = c as u32 * fw + 14;
            for y in (foot_y - 10)..=foot_y {
                for x in (cx - 4)..=(cx + 4) {
                    let p = ((y * w + x) * 4) as usize;
                    rgba[p..p + 4].copy_from_slice(&[240, 210, 80, 255]);
                }
            }
        }
        let png = agp::assets::encode_png_rgba(w, h, &rgba).unwrap();
        let mut img = agp::assets::ImageData {
            width: w,
            height: h,
            rgba,
            source_sha256: agp::renderer::capture::sha256_hex(&png),
        };
        let cleared = remove_background_chroma(&mut img, &ChromaKeyConfig::default());
        assert!(cleared > 3000);
        let (aligned, mut frames, max_jitter) =
            slice_and_align_foot_centroid(&img, fw, fh).unwrap();
        assert_eq!(frames.len(), 4);
        assert!(
            max_jitter <= 1.0,
            "expected max_foot_jitter_px <= 1.0, got {max_jitter}"
        );
        let cal =
            calibrate_sheet_autobump(&aligned, &mut frames, &AutoBumpConfig::top_down_default())
                .unwrap();
        assert_eq!(cal, 4);
        assert!(frames.iter().all(|f| f.bump.is_some()));
    }

    #[test]
    fn prompt_to_anim_generates_4way_sheet_notifies_autobump_and_onion_skin() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio2d_sprite_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (rel, _) = write_test_atlas(&dir);

        let actions = vec![
            Studio2dAction::AddAtlas {
                id: "main".into(),
                path: rel,
                width: 64,
                height: 32,
            },
            Studio2dAction::GeneratePromptAnim {
                name: "village_duckling".into(),
                prompt: "cute yellow duckling villager, top-down 16x16 pixel art".into(),
                frame_w: 32,
                frame_h: 32,
                frames_per_dir: 4,
                directions: 4,
                fps: 8.0,
                provider: "offline_procedural".into(),
                seed: 42,
                atlas_rel_path: Some("duckling.png".into()),
                palette_ref_atlas: Some("main".into()),
                chroma_key: None,
                palette_size: 16,
            },
            Studio2dAction::EditSpriteNotify {
                clip: "walk_down".into(),
                frame: 1,
                event: "quack_step".into(),
            },
            Studio2dAction::SetSpriteSocket {
                name: "beak".into(),
                offset: [0.55, 0.34],
            },
            Studio2dAction::CaptureOnionSkin {
                label: "duck_onion_f1".into(),
                clip: "walk_down".into(),
                frame: 1,
            },
            Studio2dAction::CaptureStudioUi {
                label: "studio_sprite_ui".into(),
            },
            Studio2dAction::SaveSpriteSheet {
                json_file: "duckling.sprite.json".into(),
            },
        ];

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess.run_script(&gpu, &actions, &dir.join("out")).unwrap();
        assert_eq!(rep.sprite_frames, 16);
        assert_eq!(rep.sprite_clips, 5); // 4 directional clips + idle
        assert!(rep.sprite_max_foot_jitter_px <= 1.0);
        assert!(rep.sprite_notifies >= 9); // 8 footsteps + 1 quack_step
        assert!(rep.sprite_sockets >= 3); // hat, hand_r, beak
        assert_eq!(rep.onion_skin_captures.len(), 1);
        assert_eq!(rep.saved_files.len(), 2); // duckling.png + duckling.sprite.json
        assert!(rep.validation_issues.is_empty());

        let reloaded = SpriteAnimEditor::load(&dir, "duckling.sprite.json").unwrap();
        assert_eq!(reloaded.doc.schema, SPRITE_SHEET_SCHEMA);
        assert_eq!(reloaded.doc.frames.len(), 16);
        assert!(reloaded.doc.frames.iter().all(|f| f.bump.is_some()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio2d_v2_scene_editor_debug_overlay_profiler_and_pck_export() {
        let mut dir = std::env::temp_dir();
        let uniq = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        dir.push(format!("age_studio2d_w2d10_{uniq}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sample.json"), br#"{"hello":"studio2"}"#).unwrap();

        let actions = vec![
            Studio2dAction::SwitchTab {
                tab: "scene2d".into(),
            },
            Studio2dAction::SceneAddNode {
                name: "Player".into(),
                parent: None,
                pos: [2.0, 2.5],
                kind: agp::scene2d::NodeKind2D::Node2D,
            },
            Studio2dAction::SceneAddNode {
                name: "Lantern".into(),
                parent: None,
                pos: [6.0, 2.2],
                kind: agp::scene2d::NodeKind2D::Node2D,
            },
            Studio2dAction::SceneSelectNode {
                path: "Root/Player".into(),
            },
            Studio2dAction::SceneSetGizmo {
                mode: Gizmo2dMode::Rotate,
            },
            Studio2dAction::SceneGizmoTransform {
                delta_pos: [1.5, 0.5],
                delta_rot: 0.25,
                scale_mul: [1.0, 1.0],
            },
            Studio2dAction::SceneInspectorSet {
                patch: InspectorPropPatch::ZIndex { value: 4 },
            },
            Studio2dAction::SceneAddSignal {
                source: "Root/Player".into(),
                signal: "interacted".into(),
                target: "Root/Lantern".into(),
                method: "toggle".into(),
            },
            Studio2dAction::SceneAddAnimKey {
                clip: "glow".into(),
                node_path: "Root/Lantern".into(),
                property: "alpha".into(),
                duration: 0.4,
                time: 0.4,
                value: agp::scene2d::TrackValue::Float(1.0),
            },
            Studio2dAction::AddDebugShapes {
                solid_rects: vec![[1.0, 4.0, 9.0, 5.2]],
                nav_polys: vec![vec![[0.8, 0.8], [9.2, 0.8], [9.2, 3.6], [0.8, 3.6]]],
                light_circles: vec![([6.0, 2.2], 1.8)],
            },
            Studio2dAction::CaptureDebugOverlay {
                label: "studio_debug_overlay".into(),
                flags: DebugOverlayFlags::default(),
            },
            Studio2dAction::RecordProfileFrame {
                frame_ms: 3.2,
                draw_calls: 18,
                pass_ms: std::collections::BTreeMap::from([("shadow".into(), 0.7)]),
            },
            Studio2dAction::ExportPck {
                title: "Studio2Demo".into(),
                platform: ExportPlatform::DesktopWin64,
                entry_point: "sample.json".into(),
                out_pck: "dist/demo.pck".into(),
                out_manifest: "dist/export_manifest.json".into(),
            },
        ];

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess.run_script(&gpu, &actions, &dir.join("out")).unwrap();
        assert!(rep.scene_nodes >= 3);
        let pos = rep.scene_selected_pos.unwrap();
        assert!((pos[0] - 3.5).abs() < 1e-4);
        assert_eq!(rep.scene_signal_bindings, 1);
        assert_eq!(rep.scene_anim_clips, 1);
        assert_eq!(rep.debug_overlay_captures.len(), 1);
        assert_eq!(rep.profiler_summary.frame_count, 1);
        assert!(rep.pck_verified_entries >= 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio3_interactive_pick_drag_and_scene_roundtrip_with_pck() {
        use agp::assets::{AssetSource, PckAssetSource};
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio3_rt_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let _ = write_test_atlas(&dir);

        let actions = vec![
            Studio2dAction::SceneAddNode {
                name: "Shrine".into(),
                parent: None,
                pos: [4.0, 2.0],
                kind: agp::scene2d::NodeKind2D::Node2D,
            },
            Studio2dAction::SceneAddNode {
                name: "Marker".into(),
                parent: None,
                pos: [8.0, 4.0],
                kind: agp::scene2d::NodeKind2D::Node2D,
            },
            Studio2dAction::ViewportPanZoom {
                pan: [0.0, 0.0],
                zoom: 1.0,
                snap_grid: 0.5,
            },
            Studio2dAction::ViewportPick {
                screen_px: [128.0, 64.0],
                px_per_unit: 32.0,
                pick_radius: 0.5,
            },
            Studio2dAction::SceneSetGizmo {
                mode: Gizmo2dMode::Translate,
            },
            Studio2dAction::DragGizmo {
                start_world: [4.0, 2.0],
                end_world: [5.4, 3.1],
            },
            Studio2dAction::SaveScene2d {
                scene_file: "edited.scene2d.json".into(),
            },
            Studio2dAction::LoadScene2d {
                scene_file: "edited.scene2d.json".into(),
            },
            Studio2dAction::CaptureDebugOverlay {
                label: "studio3_roundtrip".into(),
                flags: DebugOverlayFlags::default(),
            },
            Studio2dAction::ExportPck {
                title: "Studio3Gate".into(),
                platform: ExportPlatform::DesktopWin64,
                entry_point: "edited.scene2d.json".into(),
                out_pck: "dist/studio3.pck".into(),
                out_manifest: "dist/studio3.manifest.json".into(),
            },
        ];

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess.run_script(&gpu, &actions, &dir.join("out")).unwrap();
        assert_eq!(rep.scene_nodes, 3);
        let reloaded = sess.scene_editor.tree.find_by_path("Root/Shrine").unwrap();
        let p = sess.scene_editor.tree.get(reloaded).unwrap().local.position;
        assert!((p[0] - 5.5).abs() < 1e-4 && (p[1] - 3.0).abs() < 1e-4);

        let pck = PckAssetSource::from_file(&dir.join("out/dist/studio3.pck")).unwrap();
        assert!(pck.exists("edited.scene2d.json"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio3_workbench_gui_renders_chrome_live_viewport_gizmo_drag_and_tile_paint() {
        use std::collections::BTreeSet;

        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio3_wb_gui_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (atlas_rel, _) = write_test_atlas(&dir);

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut author = Studio2dSession::new(&dir).unwrap();
        let author_actions = vec![
            Studio2dAction::AddAtlas {
                id: "main".into(),
                path: atlas_rel,
                width: 64,
                height: 32,
            },
            Studio2dAction::SliceGrid {
                atlas_id: "main".into(),
                cell_w: 16,
                cell_h: 16,
                start_id: 1,
            },
            Studio2dAction::EnsureLayer {
                name: "ground".into(),
                pass: LayerPass::Ground,
                order: 0,
                elevation: 0,
            },
            Studio2dAction::PaintTile {
                layer: 0,
                x: 4,
                y: 2,
                tile_id: 1,
            },
            Studio2dAction::PaintTile {
                layer: 0,
                x: 5,
                y: 2,
                tile_id: 1,
            },
            Studio2dAction::PaintTile {
                layer: 0,
                x: 4,
                y: 3,
                tile_id: 1,
            },
            Studio2dAction::PaintTile {
                layer: 0,
                x: 5,
                y: 3,
                tile_id: 2,
            },
            Studio2dAction::PlaceSpawn { pos: [5.0, 3.0] },
            Studio2dAction::SetCamera {
                left: 0.0,
                top: 0.0,
                width: 10.0,
                height: 6.0,
            },
            Studio2dAction::SaveProject {
                tileset_file: "tileset.json".into(),
                tilemap_file: "map.json".into(),
                project_file: "project.json".into(),
                title: "Studio3WorkbenchGate".into(),
            },
        ];
        author
            .run_script(&gpu, &author_actions, &dir.join("out_author"))
            .unwrap();

        let mut sess = Studio2dSession::new(&dir).unwrap();
        let actions = vec![
            Studio2dAction::OpenProject,
            Studio2dAction::CaptureWorkbench {
                label: "wb_init".into(),
                width: 1024,
                height: 640,
            },
            // Drag selected Player node from 4-pane center [512, 296] -> [614.4, 345]
            Studio2dAction::WorkbenchDrag {
                start_px: [512.0, 296.0],
                end_px: [614.4, 345.0],
                middle: false,
            },
            Studio2dAction::WorkbenchWheel { delta_y: 1.5 },
            Studio2dAction::WorkbenchTool {
                tool: StudioToolMode::PaintTile,
                tile_id: Some(2),
                gizmo: None,
            },
            Studio2dAction::WorkbenchClick {
                px: [300.0, 300.0],
                middle: false,
            },
            Studio2dAction::CaptureWorkbench {
                label: "wb_edited".into(),
                width: 1024,
                height: 640,
            },
        ];
        let rep = sess.run_script(&gpu, &actions, &dir.join("out")).unwrap();
        assert_eq!(rep.workbench_captures.len(), 2);

        let png1 = fs::read(&rep.workbench_captures[0]).unwrap();
        let png2 = fs::read(&rep.workbench_captures[1]).unwrap();
        assert_ne!(png1, png2, "edited workbench frame must visually differ");

        let img1 = agp::assets::decode_png_bytes(&png1, &agp::renderer::capture::sha256_hex(&png1))
            .unwrap();
        assert_eq!((img1.width, img1.height), (1024, 640));

        let mut chrome_colors = BTreeSet::new();
        for y in 10..130usize {
            for x in (10..980usize).step_by(4) {
                let i = (y * 1024 + x) * 4;
                chrome_colors.insert([img1.rgba[i], img1.rgba[i + 1], img1.rgba[i + 2]]);
            }
        }
        assert!(
            chrome_colors.len() >= 6,
            "top chrome must render readable Iced widgets, got {} colors",
            chrome_colors.len()
        );

        let mut canvas_colors = BTreeSet::new();
        for y in 165..620usize {
            for x in (10..1010usize).step_by(4) {
                let i = (y * 1024 + x) * 4;
                canvas_colors.insert([img1.rgba[i], img1.rgba[i + 1], img1.rgba[i + 2]]);
            }
        }
        assert!(
            canvas_colors.len() >= 4,
            "bottom canvas must render live tilemap/grid/gizmo, got {} colors",
            canvas_colors.len()
        );

        let player_id = sess.scene_editor.tree.find_by_path("Root/Player").unwrap();
        let p = sess.scene_editor.tree.get(player_id).unwrap().local.position;
        assert!(
            p[0] > 5.5 && p[1] > 3.2,
            "Player node must have moved via gizmo drag, got {p:?}"
        );
        assert!(sess.scene_editor.viewport_zoom > 1.1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio4_four_pane_ide_polygon_path_timeline_and_inspector() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio4_wb_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (atlas_rel, _) = write_test_atlas(&dir);

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let actions = vec![
            Studio2dAction::AddAtlas {
                id: "main".into(),
                path: atlas_rel,
                width: 64,
                height: 32,
            },
            Studio2dAction::SliceGrid {
                atlas_id: "main".into(),
                cell_w: 16,
                cell_h: 16,
                start_id: 1,
            },
            Studio2dAction::EnsureLayer {
                name: "ground".into(),
                pass: LayerPass::Ground,
                order: 0,
                elevation: 0,
            },
            Studio2dAction::PaintTile {
                layer: 0,
                x: 4,
                y: 2,
                tile_id: 1,
            },
            Studio2dAction::PaintTile {
                layer: 0,
                x: 5,
                y: 3,
                tile_id: 2,
            },
            Studio2dAction::SetCamera {
                left: 0.0,
                top: 0.0,
                width: 10.0,
                height: 6.0,
            },
            Studio2dAction::SceneAddNode {
                name: "BossCtrl".into(),
                parent: None,
                pos: [5.0, 3.0],
                kind: agp::scene2d::NodeKind2D::Node2D,
            },
            Studio2dAction::AddPolygon {
                id: "col_arena".into(),
                kind: PolygonLayerKind::Collision,
                vertices: vec![[1.5, 1.5], [4.0, 1.5], [4.0, 4.0], [1.5, 4.0]],
            },
            Studio2dAction::AddPolygon {
                id: "nav_bridge".into(),
                kind: PolygonLayerKind::NavMesh,
                vertices: vec![[5.5, 1.2], [8.5, 1.2], [8.5, 3.6], [5.5, 3.6]],
            },
            Studio2dAction::AddPath2d {
                id: "patrol_route".into(),
                points: vec![[2.0, 4.6], [5.0, 2.2], [8.2, 4.5]],
                closed: false,
            },
            Studio2dAction::MovePolygonVertex {
                id: "col_arena".into(),
                index: 1,
                pos: [4.5, 1.8],
            },
            Studio2dAction::MovePathPoint {
                id: "patrol_route".into(),
                index: 1,
                pos: [5.0, 2.8],
            },
            Studio2dAction::AddTimelineKeyframe {
                target: "BossCtrl".into(),
                prop: "x".into(),
                time: 0.0,
                value: 2.0,
            },
            Studio2dAction::AddTimelineKeyframe {
                target: "BossCtrl".into(),
                prop: "x".into(),
                time: 1.0,
                value: 8.0,
            },
            Studio2dAction::ScrubTimeline { time: 0.5 },
            Studio2dAction::SetInspectorExport {
                node: "BossCtrl".into(),
                key: "boss_hp".into(),
                value: 80.0,
            },
            Studio2dAction::SetLiveDebugger {
                colliders: true,
                navmesh: true,
                lights: true,
                gizmos: true,
                draw_calls: 3,
                batch_savings: 0.9997,
                active_chunks: 9,
            },
            Studio2dAction::CaptureWorkbench {
                label: "studio4_ide".into(),
                width: 1280,
                height: 720,
            },
        ];
        let rep = sess.run_script(&gpu, &actions, &dir.join("out")).unwrap();
        assert_eq!(rep.polygon_count, 2);
        assert_eq!(rep.path_count, 1);
        assert_eq!(rep.timeline_key_count, 2);
        assert_eq!(rep.timeline_playhead, 0.5);
        assert_eq!(rep.inspector_exports["BossCtrl"]["boss_hp"], 80.0);
        assert_eq!(rep.workbench_captures.len(), 1);
        let png = fs::read(&rep.workbench_captures[0]).unwrap();
        let img = agp::assets::decode_png_bytes(&png, &agp::renderer::capture::sha256_hex(&png))
            .unwrap();
        assert_eq!((img.width, img.height), (1280, 720));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio5_ui_editor_asset_browser_debug_overlays_and_web_export() {
        use agp::gameplay2d::{AnchorPreset, ControlKind2d, ControlNode2d, UiTheme2d, UiTree2d};

        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio5_p8c_{stamp}"));
        fs::create_dir_all(dir.join("ui")).unwrap();
        let (atlas_rel, _) = write_test_atlas(&dir);

        let mut ed = TileSetEditor::new(TileSetV2::empty());
        ed.add_atlas(TileSetAtlas {
            id: "a".into(),
            path: atlas_rel,
            sha256: None,
            width: 64,
            height: 32,
        })
        .unwrap();
        let _ = ed.slice_grid("a", 16, 16, 1).unwrap();
        ed.tileset.save(&dir.join("tileset.json")).unwrap();
        let mut tm = agp::render2d::TileMapV2::new(
            agp::render2d::GridProjection::square(1.0),
            ed.tileset,
        )
        .unwrap();
        tm.add_layer("ground", LayerPass::Ground, 0, 0);
        tm.set_tile(0, 0, 0, agp::render2d::TileCellV2::new(1)).unwrap();
        tm.set_tile(0, 1, 0, agp::render2d::TileCellV2::new(1)).unwrap();
        tm.save(&dir.join("map.json"), Some("tileset.json")).unwrap();

        let ui_tree = UiTree2d::new(
            ControlNode2d::new("hud_root", ControlKind2d::Panel { style: None })
                .with_anchor(AnchorPreset::TopLeft)
                .with_offset([20.0, 20.0, 280.0, 120.0]),
            UiTheme2d::cozy_wood(),
        );
        fs::write(
            dir.join("ui/hud.json"),
            serde_json::to_string_pretty(&ui_tree).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "Studio5 Verification",
                "tilemap": "map.json",
                "ui_tree_file": "ui/hud.json",
                "player": {"spawn": [1.0, 1.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0},
                "lighting": {"enabled": true, "lights": [{"position": [2.0, 2.0], "color": [1.0, 0.9, 0.7], "radius": 3.0, "intensity": 1.0}]}
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let actions = vec![
            Studio2dAction::OpenProject,
            Studio2dAction::ScanAssets,
            Studio2dAction::SwitchTab { tab: "ui_layout".into() },
            Studio2dAction::LoadUiTree { rel_path: "ui/hud.json".into() },
            Studio2dAction::AddUiChild {
                parent_id: "hud_root".into(),
                id: "badge_title".into(),
                kind: "label".into(),
                label: "WindRest v2".into(),
            },
            Studio2dAction::MoveUiNode { id: "hud_root".into(), dx: 12.0, dy: 8.0 },
            Studio2dAction::ResizeUiNode { id: "hud_root".into(), w: 300.0, h: 140.0 },
            Studio2dAction::SaveUiTree { rel_path: "ui/hud.json".into() },
            Studio2dAction::SetLiveDebugger {
                colliders: true,
                navmesh: true,
                lights: true,
                gizmos: true,
                draw_calls: 2,
                batch_savings: 0.95,
                active_chunks: 1,
            },
            Studio2dAction::CaptureWorkbench {
                label: "studio5_ui".into(),
                width: 1280,
                height: 720,
            },
            Studio2dAction::ExportWebBundle { out_dir: "out_web".into() },
        ];
        let rep = sess.run_script(&gpu, &actions, &dir.join("out")).unwrap();
        assert!(rep.ui_nodes_count >= 2);
        assert_eq!(rep.selected_ui_node.as_deref(), Some("badge_title"));
        assert!(rep.assets_scanned >= 4);
        assert_eq!(rep.web_bundle_files.len(), 3);
        for f in &rep.web_bundle_files {
            assert!(std::path::Path::new(f).is_file(), "missing web bundle file {f}");
        }
        assert!(dir.join("out_web/index.html").is_file());
        assert!(dir.join("out_web/manifest.json").is_file());
        assert!(dir.join("out_web/game.pck").is_file());
        let saved_ui = fs::read_to_string(dir.join("ui/hud.json")).unwrap();
        assert!(saved_ui.contains("badge_title"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio55_script_diagnostics_layer_visibility_prefab_and_reload() {
        let dir = std::env::temp_dir().join("age_studio55_diag_layer_prefab_reload");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let mut atlas = vec![0u8; 32 * 32 * 4];
        for p in atlas.chunks_exact_mut(4) {
            p.copy_from_slice(&[90, 175, 110, 255]);
        }
        fs::write(
            dir.join("atlas.png"),
            agp::assets::encode_png_rgba(32, 32, &atlas).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "tile_px": 16,
                "atlases": [{"id": "a", "path": "atlas.png", "width": 32, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16], "solid": false}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 1, "y": 1, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();

        let valid_at = r#"fn main() int {
    return 0
}
pub fn on_ready(ctx str) str {
    return "kv_set|ready|1"
}
"#;
        fs::write(dir.join("scripts/ctrl.at"), valid_at).unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "Studio 5.5 Verify",
                "tilemap": "map.json",
                "player": {"spawn": [1.0, 1.0], "atlas": "a", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0},
                "auto_scripts": {
                    "node_scripts": [{
                        "node_name": "Player",
                        "script": "scripts/ctrl.at",
                        "on_ready": "on_ready"
                    }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep_clean = sess
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenProject,
                    Studio2dAction::ValidateScripts,
                    Studio2dAction::SetLayerVisible {
                        layer: 0,
                        visible: false,
                    },
                    Studio2dAction::SavePrefab {
                        node_name: "Player".into(),
                        rel_path: "prefabs/player.prefab.json".into(),
                    },
                    Studio2dAction::InstantiatePrefab {
                        rel_path: "prefabs/player.prefab.json".into(),
                        instance_name: "PlayerClone".into(),
                        offset: [3.0, 2.0],
                    },
                    Studio2dAction::CaptureWorkbench {
                        label: "studio55_clean".into(),
                        width: 1280,
                        height: 720,
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(rep_clean.script_error_count, 0);
        assert_eq!(rep_clean.hidden_layer_count, 1);
        assert_eq!(rep_clean.prefab_count, 2);
        assert!(dir.join("prefabs/player.prefab.json").is_file());
        assert!(rep_clean.scene_nodes >= 3);

        // Inject a syntax error and confirm ValidateScripts detects it, then fix + ReloadProject.
        fs::write(dir.join("scripts/ctrl.at"), "pub fn broken( { ???").unwrap();
        let rep_err = sess
            .run_script(&gpu, &[Studio2dAction::ValidateScripts], &dir.join("out"))
            .unwrap();
        assert!(rep_err.script_error_count >= 1);

        fs::write(dir.join("scripts/ctrl.at"), valid_at).unwrap();
        let rep_fixed = sess
            .run_script(
                &gpu,
                &[
                    Studio2dAction::SetLayerVisible {
                        layer: 0,
                        visible: true,
                    },
                    Studio2dAction::ReloadProject,
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(rep_fixed.script_error_count, 0);
        assert!(rep_fixed.reload_count >= 1);
        assert_eq!(rep_fixed.hidden_layer_count, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    fn write_meadow_project(dir: &std::path::Path) {
        fs::create_dir_all(dir).unwrap();
        let (rel, _) = write_test_atlas(dir);
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "tile_px": 16,
                "atlases": [{"id": "main", "path": rel, "width": 64, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "main", "rect": [0, 0, 16, 16], "solid": false}]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cells = Vec::new();
        for y in 0..5 {
            for x in 0..8 {
                cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
            }
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "Studio 6.0 Test",
                "tilemap": "map.json",
                "player": {"spawn": [2.0, 2.0], "atlas": "main", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0}
            }))
            .unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn studio_environment_paint_erase_preview_and_safe_save() {
        use crate::window2d::{FoliageSpecies2d, ShadowMode2d, Window2dSession};
        use environment_editor::EnvironmentMsg::*;
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_environment_{stamp}"));
        write_meadow_project(&dir);
        let mut session = Studio2dSession::new(&dir).unwrap();
        let gpu = GpuDevice::new().unwrap();
        let actions: Vec<Studio2dAction> = serde_json::from_value(serde_json::json!([
            {"op":"open_project"},
            {"op":"edit_environment", "time":0.5, "hour":9.0},
            {"op":"capture_workbench","label":"before","width":1280,"height":760},
            {"op":"workbench_drag","start_px":[580,330],"end_px":[800,330]},
            {"op":"foliage_stroke","patch":{"species":"reed","min":[2,1],"max":[4,3],"seed":14}},
            {"op":"capture_workbench","label":"after","width":1280,"height":760}
        ])).unwrap();
        let out = dir.join("out");
        session.run_script(&gpu, &actions, &out).unwrap();
        assert_ne!(fs::read(out.join("before.png")).unwrap(), fs::read(out.join("after.png")).unwrap());
        let count = session.ui.environment.config.foliage.len();
        assert!(count >= 3);
        session.environment_msg(Undo).unwrap();
        session.environment_msg(Undo).unwrap();
        assert!(session.ui.environment.config.foliage.is_empty());
        session.environment_msg(Redo).unwrap();
        session.environment_msg(Redo).unwrap();
        for operation in [Mode(ShadowMode2d::Blob), Follow(true), WindAngle(128.0), Erase(true)] {
            session.apply_ui_msg(StudioUiMsg::Environment(operation)).unwrap();
        }
        session.paint_environment([3.0, 2.0], true);
        session.environment_msg(Undo).unwrap();
        assert_eq!(session.ui.environment.config.foliage.len(), count);
        session.environment_msg(Redo).unwrap();
        session.environment_msg(Save).unwrap();
        let cfg = Window2dSession::load(&dir).unwrap().environment;
        assert_eq!(cfg.foliage[count-1].species, FoliageSpecies2d::Reed);
        assert!(cfg.foliage[count].erase);
        assert_eq!(cfg.shadow.mode, ShadowMode2d::Blob);
        assert!(cfg.shadow.follow_sun);
        assert_eq!(cfg.wind.angle, 128.0);

        let path = dir.join("project.json");
        let external = fs::read_to_string(&path).unwrap() + "\n";
        fs::write(&path, &external).unwrap();
        session.environment_msg(Strength(0.24)).unwrap();
        assert!(session.environment_msg(Save).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), external);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio_root_environment_save_refreshes_inherited_wind_and_cancels_drag() {
        use environment_editor::EnvironmentMsg::*;
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_root_environment_{stamp}"));
        write_meadow_project(&dir);
        let path = dir.join("project.json");
        let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        doc["zones"] = serde_json::json!({"town":{"tilemap":"map.json"}});
        fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        let mut s = Studio2dSession::new(&dir).unwrap();
        s.open_project().unwrap();
        s.edit_environment(None, None, None, None, None).unwrap();
        let mut wb = Studio2dWorkbench::new();
        wb.on_key_pressed(&mut s, "KeyW", false);
        wb.on_key_pressed(&mut s, "KeyN", false);
        wb.on_cursor_moved(&mut s, 400., 260.);
        wb.on_mouse_button(&mut s, true, false, true);
        wb.on_cursor_moved(&mut s, 700., 420.);
        assert!(s.ui.environment.dirty);
        wb.on_key_pressed(&mut s, "Escape", false);
        wb.on_cursor_moved(&mut s, 735., 410.);
        wb.on_mouse_button(&mut s, true, false, false);
        assert_eq!(s.ui.view_mode, StudioViewMode::Environment);
        assert!(s.ui.environment.config.wind.regions.is_empty());
        assert!(!s.ui.environment.dirty);
        for msg in [Strength(0.42), Zone("town".into()), Save] {
            s.environment_msg(msg).unwrap();
        }
        assert_eq!(s.ui.environment.config.wind.strength, 0.42);
        s.environment_msg(Zone("main".into())).unwrap();
        assert_eq!(s.ui.environment.config.wind.strength, 0.42);
        assert!(!s.ui.environment.dirty);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio_wind_gestures_and_shadow_overrides_round_trip_across_maps() {
        use crate::window2d::{ShadowMode2d, Window2dSession};
        use environment_editor::{EnvironmentMsg::*, EnvironmentTool, ShadowSource};
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_local_environment_{stamp}"));
        write_meadow_project(&dir);
        let path = dir.join("project.json");
        let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let prop = serde_json::json!({"id":"tree","atlas":"main","rect":[0,0,16,16],
            "world_pos":[4.0,2.5],"size":[1.0,2.0],"foot_y":3.5,"cast_sun_shadow":true});
        doc["zones"] = serde_json::json!({
            "main":{"tilemap":"map.json","props":[prop]},
            "town":{"tilemap":"map.json","props":[prop]}
        });
        fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        let mut s = Studio2dSession::new(&dir).unwrap();
        s.open_project().unwrap();
        s.edit_environment(None, None, None, Some(1.0), Some(9.0)).unwrap();
        let mut wb = Studio2dWorkbench::new();
        wb.on_key_pressed(&mut s, "KeyW", false);
        wb.on_key_pressed(&mut s, "KeyN", false);
        let mut drag = |s: &mut Studio2dSession, a: [f32; 2], b: [f32; 2]| {
            wb.on_cursor_moved(s, a[0], a[1]);
            wb.on_mouse_button(s, true, false, true);
            wb.on_cursor_moved(s, (a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
            wb.on_cursor_moved(s, b[0], b[1]);
            wb.on_mouse_button(s, true, false, false);
        };
        drag(&mut s, [800., 470.], [400., 190.]);
        let first = s.ui.environment.config.wind.regions[0].clone();
        assert!(first.max[0] > first.min[0] && first.max[1] > first.min[1]);
        drag(&mut s, [500., 300.], [550., 330.]);
        let moved = s.ui.environment.config.wind.regions[0].clone();
        assert!(moved.min[0] > first.min[0] && moved.max[1] > first.max[1]);
        drag(&mut s, [450., 220.], [380., 160.]);
        let resized = &s.ui.environment.config.wind.regions[0];
        assert_eq!(resized.max, moved.max);
        assert!(resized.min[0] < moved.min[0]);
        s.environment_msg(Undo).unwrap();
        assert_eq!(s.ui.environment.config.wind.regions, [moved.clone()]);
        s.environment_msg(Redo).unwrap();
        for msg in [RegionAngle(74.), RegionAngle(175.), EndSlider, Undo] {
            s.environment_msg(msg).unwrap();
        }
        assert_eq!(s.ui.environment.config.wind.regions[0].angle, first.angle);
        for msg in [Redo, RegionStrength(0.45), Feather(0.3), DeleteRegion, Undo] {
            s.environment_msg(msg).unwrap();
        }
        s.environment_msg(DrawRegion(true)).unwrap();
        drag(&mut s, [450., 240.], [710., 420.]);
        s.environment_msg(RaiseRegion(false)).unwrap();
        assert_eq!(s.ui.environment.region, Some(0));
        s.environment_msg(DeleteRegion).unwrap();
        assert!(s.ui.environment.config.foliage.is_empty());
        let edited = s.ui.environment.config.clone();
        assert_eq!(edited.wind.regions.len(), 1);
        assert_eq!(edited.wind.regions[0].angle, 175.);
        assert_eq!(s.environment_editor.as_ref().unwrap().preview.environment, edited);

        wb.on_key_pressed(&mut s, "KeyP", false);
        wb.on_cursor_moved(&mut s, 624., 324.);
        wb.on_mouse_button(&mut s, true, false, true);
        wb.on_mouse_button(&mut s, true, false, false);
        assert_eq!(s.ui.environment.tool, EnvironmentTool::Prop);
        assert_eq!(s.ui.environment.prop, Some(0));
        assert!(s.environment_msg(Length(2.)).is_err());
        for msg in [Source(ShadowSource::Custom), Mode(ShadowMode2d::Projected),
                    Follow(true), Length(1.25), Opacity(0.8), Softness(1.5)] {
            s.environment_msg(msg).unwrap();
        }
        let shadow = s.ui.environment.props[0].shadow.unwrap();
        assert_eq!(s.ui.environment.config.shadow, edited.shadow);
        assert_eq!(s.environment_editor.as_ref().unwrap().preview.props[0].shadow, Some(shadow));
        s.environment_msg(Zone("town".into())).unwrap();
        assert!(s.ui.environment.prop.is_none() && s.ui.environment.region.is_none());
        assert!(!s.ui.environment.can_undo);
        assert!(s.ui.environment.props[0].shadow.is_none());
        for msg in [SelectProp(0), Source(ShadowSource::Off), Zone("main".into()), Save] {
            s.environment_msg(msg).unwrap();
        }
        assert!(!s.ui.environment.dirty);
        let mut game = Window2dSession::load(&dir).unwrap();
        assert_eq!(game.environment, edited);
        assert_eq!(game.props[0].shadow, Some(shadow));
        game.switch_zone("town", None).unwrap();
        assert_eq!(ShadowSource::of(&game.props[0]), ShadowSource::Off);
        assert!(game.zone_docs["town"].environment.is_none());
        for msg in [SelectProp(0), Source(ShadowSource::Scene), Undo] {
            s.environment_msg(msg).unwrap();
        }
        assert!(!s.ui.environment.dirty);
        for msg in [Redo, Save] { s.environment_msg(msg).unwrap(); }
        let game = Window2dSession::load(&dir).unwrap();
        assert_eq!(ShadowSource::of(&game.props[0]), ShadowSource::Scene);
        assert_eq!(game.environment, edited);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio6_foliage_scatter_atmosphere_preview_and_audio_mixer() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio6_p10_{stamp}"));
        write_meadow_project(&dir);

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenProject,
                    Studio2dAction::ScatterFoliage {
                        min: [0.5, 0.5],
                        max: [7.5, 4.5],
                        count: 160,
                        seed: 99,
                    },
                    Studio2dAction::SetAtmospherePreview {
                        lut: "WarmGolden".into(),
                        fog_density: 0.18,
                    },
                    Studio2dAction::SetAudioBusVolume {
                        bus: "bgm".into(),
                        volume: 0.45,
                    },
                    Studio2dAction::SaveFoliageJson { rel_path: None },
                    Studio2dAction::CaptureWorkbench {
                        label: "studio60_p10".into(),
                        width: 1280,
                        height: 720,
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(rep.foliage_instance_count, 160);
        assert_eq!(rep.atmosphere_lut, "WarmGolden");
        assert!((rep.atmosphere_fog - 0.18).abs() < 0.01);
        assert!((rep.audio_mixer_buses.get("bgm").copied().unwrap_or(1.0) - 0.45).abs() < 0.01);
        assert!(dir.join("foliage.json").is_file());
        assert!(!rep.workbench_captures.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio65_combat_hitbox_hurtbox_socket_editor() {
        use agp::gameplay2d::{CombatBox2d, CombatBoxKind};

        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio65_p11_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (rel, _) = write_test_atlas(&dir);
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "tile_px": 16,
                "atlases": [{"id": "main", "path": rel, "width": 64, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "main", "rect": [0, 0, 16, 16], "solid": false}]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cells = Vec::new();
        for y in 0..5 {
            for x in 0..8 {
                cells.push(serde_json::json!({"x": x, "y": y, "tile_id": 1}));
            }
        }
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": cells}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "Studio 6.5 Combat",
                "tilemap": "map.json",
                "player": {"spawn": [2.5, 2.5], "atlas": "main", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0}
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenProject,
                    Studio2dAction::AddCombatBox {
                        move_id: "slash_1".into(),
                        combat_box: CombatBox2d {
                            id: "hb_slash".into(),
                            kind: CombatBoxKind::Hitbox,
                            offset: [0.95, 0.0],
                            size: [1.5, 1.3],
                            start_frame: 1,
                            end_frame: 4,
                            damage: 25,
                            knockback: 0.5,
                            hitstop_sec: 0.06,
                            posture_damage: 20.0,
                        },
                    },
                    Studio2dAction::AddCombatBox {
                        move_id: "body".into(),
                        combat_box: CombatBox2d {
                            id: "hu_body".into(),
                            kind: CombatBoxKind::Hurtbox,
                            offset: [0.0, -0.3],
                            size: [0.8, 1.1],
                            start_frame: 0,
                            end_frame: 8,
                            damage: 0,
                            knockback: 0.0,
                            hitstop_sec: 0.0,
                            posture_damage: 0.0,
                        },
                    },
                    Studio2dAction::AddCombatBox {
                        move_id: "guard".into(),
                        combat_box: CombatBox2d {
                            id: "gb_shield".into(),
                            kind: CombatBoxKind::Guardbox,
                            offset: [0.45, -0.2],
                            size: [0.6, 1.2],
                            start_frame: 0,
                            end_frame: 8,
                            damage: 0,
                            knockback: 0.0,
                            hitstop_sec: 0.0,
                            posture_damage: 0.0,
                        },
                    },
                    Studio2dAction::SetSpriteSocket {
                        name: "weapon_tip".into(),
                        offset: [0.85, -0.3],
                    },
                    Studio2dAction::SaveCombatBoxesJson { rel_path: None },
                    Studio2dAction::CaptureWorkbench {
                        label: "studio65_combat".into(),
                        width: 1280,
                        height: 720,
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(rep.combat_hitbox_count, 1);
        assert_eq!(rep.combat_hurtbox_count, 1);
        assert_eq!(rep.combat_guardbox_count, 1);
        assert!(rep.sprite_socket_names.contains(&"weapon_tip".to_string()));
        assert!(dir.join("combat_boxes.json").is_file());
        assert!(!rep.workbench_captures.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio2d_7_rpg_content_dialogue_quest_skill_and_pbr2d() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio2d_7_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (_, _) = write_test_atlas(&dir);
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "main", "path": "studio_atlas.png", "width": 64, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "main", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 2, "y": 2, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "studio7_rpg",
                "tilemap": "map.json",
                "player": {"spawn": [2.5, 2.5], "atlas": "main", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0}
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenProject,
                    Studio2dAction::AddDialogueNode {
                        graph_id: "intro".into(),
                        entry_node: Some("n0".into()),
                        node: agp::gameplay2d::DialogueGraphNode {
                            id: "n0".into(),
                            speaker: "Elder".into(),
                            portrait_atlas: None,
                            portrait_rect: None,
                            emotion: agp::gameplay2d::PortraitEmotion::Thinking,
                            text: "Seek the ember".into(),
                            voice_clip: None,
                            camera_focus: None,
                            camera_zoom: None,
                            choices: Vec::new(),
                            next_node: Some("n1".into()),
                            pos_hint: [1.5, 2.0],
                        },
                    },
                    Studio2dAction::AddDialogueNode {
                        graph_id: "intro".into(),
                        entry_node: None,
                        node: agp::gameplay2d::DialogueGraphNode {
                            id: "n1".into(),
                            speaker: "Elder".into(),
                            portrait_atlas: None,
                            portrait_rect: None,
                            emotion: agp::gameplay2d::PortraitEmotion::Happy,
                            text: "Farewell".into(),
                            voice_clip: None,
                            camera_focus: None,
                            camera_zoom: None,
                            choices: Vec::new(),
                            next_node: None,
                            pos_hint: [3.8, 2.0],
                        },
                    },
                    Studio2dAction::ValidateDialogueGraph { graph_id: "intro".into() },
                    Studio2dAction::AiAssistDialogue {
                        graph_id: "intro".into(),
                        node_id: "n1".into(),
                        persona: "warm_elder".into(),
                    },
                    Studio2dAction::SaveDialogueGraphJson { rel_path: None },
                    Studio2dAction::AddQuestDag {
                        quest: agp::gameplay2d::QuestDagDef {
                            id: "q_main".into(),
                            title: "Ember".into(),
                            entry_stage: "s1".into(),
                            stages: std::collections::BTreeMap::from([(
                                "s1".into(),
                                agp::gameplay2d::QuestStageDef {
                                    id: "s1".into(),
                                    title: "Start".into(),
                                    description: String::new(),
                                    objectives: Vec::new(),
                                    next_stage: None,
                                    branches: Vec::new(),
                                    is_terminal: true,
                                    reward_gold: 100,
                                    reward_items: Vec::new(),
                                    waypoint_zone: None,
                                    waypoint_pos: Some([4.5, 2.5]),
                                },
                            )]),
                        },
                    },
                    Studio2dAction::SaveQuestDagJson { rel_path: None },
                    Studio2dAction::AddSkillTimeline {
                        skill: agp::gameplay2d::SkillTimelineDef {
                            id: "ember_arc".into(),
                            name: "Ember Arc".into(),
                            cooldown_sec: 1.0,
                            mana_cost: 20.0,
                            stamina_cost: 0.0,
                            duration_sec: 0.4,
                            events: Vec::new(),
                        },
                    },
                    Studio2dAction::SaveSkillsJson { rel_path: None },
                    Studio2dAction::GeneratePbr2dPack {
                        atlas_id: "main".into(),
                        bump_strength: 1.4,
                        emissive_threshold: 0.7,
                        out_prefix: Some("pbr/main".into()),
                    },
                    Studio2dAction::CaptureWorkbench {
                        label: "studio7_rpg".into(),
                        width: 1280,
                        height: 720,
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(rep.dialogue_graph_nodes, 2);
        assert!(rep.dialogue_validation_issues.is_empty());
        assert_eq!(rep.ai_dialogue_suggestions, 1);
        assert_eq!(rep.quest_dag_count, 1);
        assert_eq!(rep.skill_timeline_count, 1);
        assert_eq!(rep.pbr2d_generated_files.len(), 4);
        for f in &rep.pbr2d_generated_files {
            assert!(dir.join(f).is_file(), "missing pbr output {f}");
        }
        assert!(dir.join("dialogue_graphs.json").is_file());
        assert!(dir.join("quest_dags.json").is_file());
        assert!(dir.join("skills.json").is_file());
        assert!(!rep.workbench_captures.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio2d_75_balance_curves_csv_json_sync_and_monte_carlo_sim() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio2d_75_{stamp}"));
        fs::create_dir_all(dir.join("data")).unwrap();
        let (_, _) = write_test_atlas(&dir);
        fs::write(
            dir.join("data").join("items.csv"),
            "id,tier,sell_price\nsword_1,2,125.5\nshield_1,1,45.0\n",
        )
        .unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "main", "path": "studio_atlas.png", "width": 64, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "main", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 2, "y": 2, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "studio75_bal",
                "tilemap": "map.json",
                "player": {"spawn": [2.5, 2.5], "atlas": "main", "rect": [0, 0, 16, 16], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0},
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0}
            }))
            .unwrap(),
        )
        .unwrap();

        let schema = agp::gameplay2d::BalanceTableSchema {
            primary_key: Some("id".into()),
            columns: vec![
                agp::gameplay2d::BalanceColumnSchema {
                    name: "id".into(),
                    field_type: agp::gameplay2d::BalanceFieldType::Str,
                    required: true,
                    min: None,
                    max: None,
                    allowed_values: Vec::new(),
                },
                agp::gameplay2d::BalanceColumnSchema {
                    name: "tier".into(),
                    field_type: agp::gameplay2d::BalanceFieldType::Int,
                    required: true,
                    min: Some(1.0),
                    max: Some(5.0),
                    allowed_values: Vec::new(),
                },
                agp::gameplay2d::BalanceColumnSchema {
                    name: "sell_price".into(),
                    field_type: agp::gameplay2d::BalanceFieldType::Float,
                    required: true,
                    min: Some(1.0),
                    max: Some(9999.0),
                    allowed_values: Vec::new(),
                },
            ],
        };
        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenProject,
                    Studio2dAction::SetBalanceCurve {
                        curve: agp::gameplay2d::BalanceCurve2d {
                            id: "xp_growth".into(),
                            name: "XP".into(),
                            x_min: 1.0,
                            x_max: 20.0,
                            formula: agp::gameplay2d::CurveFormula::Power {
                                base: 50.0,
                                coeff: 10.0,
                                exponent: 1.4,
                            },
                            monotonic_non_decreasing: true,
                        },
                    },
                    Studio2dAction::SyncBalanceCsvJson {
                        table_id: "items".into(),
                        csv_rel_path: "data/items.csv".into(),
                        json_rel_path: "data/items.json".into(),
                        schema: schema.clone(),
                        direction: "csv_to_json".into(),
                    },
                    Studio2dAction::SyncBalanceCsvJson {
                        table_id: "items".into(),
                        csv_rel_path: "data/items_roundtrip.csv".into(),
                        json_rel_path: "data/items.json".into(),
                        schema,
                        direction: "json_to_csv".into(),
                    },
                    Studio2dAction::RunCombatMonteCarlo {
                        config: agp::gameplay2d::CombatSimConfig {
                            id: "mc_duel".into(),
                            player: agp::gameplay2d::CombatSimActor {
                                name: "Hero".into(),
                                stats: agp::gameplay2d::StatBlock2d {
                                    max_hp: 160,
                                    attack: 18,
                                    defense: 5,
                                    crit_rate: 0.25,
                                    crit_mult: 1.7,
                                    armor_pen: 0.15,
                                    poise_max: 50.0,
                                    element_res: 0.0,
                                },
                                base_damage: 14,
                                attack_interval_sec: 0.85,
                                posture_damage: 18.0,
                            },
                            enemy: agp::gameplay2d::CombatSimActor {
                                name: "Guard".into(),
                                stats: agp::gameplay2d::StatBlock2d {
                                    max_hp: 210,
                                    attack: 17,
                                    defense: 5,
                                    crit_rate: 0.22,
                                    crit_mult: 1.75,
                                    armor_pen: 0.15,
                                    poise_max: 60.0,
                                    element_res: 0.0,
                                },
                                base_damage: 16,
                                attack_interval_sec: 0.90,
                                posture_damage: 16.0,
                            },
                            trials: 1000,
                            seed: 42,
                            max_duration_sec: 60.0,
                            target_win_rate_range: [0.40, 0.95],
                            target_ttk_range: [3.0, 20.0],
                        },
                        save_report_rel: Some("reports/combat_1k.json".into()),
                    },
                    Studio2dAction::RunEconomySim {
                        config: agp::gameplay2d::EconomySimConfig {
                            id: "econ_30".into(),
                            days: 30,
                            starting_gold: 500.0,
                            flows: vec![agp::gameplay2d::EconomySourceSink {
                                id: "crops".into(),
                                label: "Crops".into(),
                                is_inflow: true,
                                daily_base: 140.0,
                                daily_linear_growth: 2.0,
                                curve_id: None,
                            }],
                            inflation_peak_multiplier: 12.0,
                            deflation_floor_gold: 0.0,
                            min_sink_ratio: 0.0,
                        },
                        save_report_rel: Some("reports/econ_30.json".into()),
                    },
                    Studio2dAction::CaptureWorkbench {
                        label: "studio75_bal".into(),
                        width: 1280,
                        height: 720,
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(rep.balance_curve_count, 1);
        assert_eq!(rep.balance_table_rows, 2);
        assert!(rep.balance_schema_errors.is_empty());
        assert_eq!(rep.combat_sim_trials, 1000);
        assert_eq!(rep.economy_sim_days, 30);
        assert!(dir.join("data/items.json").is_file());
        assert!(dir.join("data/items_roundtrip.csv").is_file());
        assert!(dir.join("reports/combat_1k.json").is_file());
        assert!(dir.join("reports/econ_30.json").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio8_timeline2_easing_move_and_scene_apply() {
        let mut scene = SceneEditor2d::new().unwrap();
        let hero = scene
            .add_node("Hero", None, [0.0, 0.0], agp::scene2d::NodeKind2D::Node2D)
            .unwrap();
        let mut tl = TimelineEditor2d::default();
        tl.add_keyframe_eased("Hero", "position.x", 0.0, 1.0, KeyframeEasing::EaseInOut);
        tl.add_keyframe_eased("Hero", "position.x", 1.0, 5.0, KeyframeEasing::Linear);
        tl.add_keyframe_eased("Hero", "modulate.a", 0.0, 0.2, KeyframeEasing::Step);
        tl.add_keyframe_eased("Hero", "modulate.a", 1.0, 1.0, KeyframeEasing::Linear);
        tl.scrub(0.5);
        assert_eq!(tl.apply_to_scene_editor(&mut scene), 2);
        let n = scene.tree.get(hero).unwrap();
        assert!((n.local.position[0] - 3.0).abs() < 1e-4);
        assert!((n.modulate[3] - 0.2).abs() < 1e-4);
        tl.move_keyframe(0, 1, 1.5, 9.0).unwrap();
        assert!((tl.sample_eased("Hero", "position.x", 1.5).unwrap() - 9.0).abs() < 1e-4);
    }

    #[test]
    fn studio8_interactive_inspector_timeline_and_node_graph_workbench() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio8_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let gpu = GpuDevice::new().unwrap();
        let mut sess = Studio2dSession::new(&dir).unwrap();
        let rep = sess
            .run_script(
                &gpu,
                &[
                    Studio2dAction::SetDockSizes {
                        left_w: Some(230),
                        right_w: Some(260),
                        bottom_h: Some(156),
                    },
                    Studio2dAction::SceneAddNode {
                        name: "Lantern".into(),
                        parent: None,
                        pos: [2.0, 3.0],
                        kind: agp::scene2d::NodeKind2D::PointLight2D {
                            color: [1.0, 0.85, 0.4],
                            intensity: 1.2,
                            radius: 4.0,
                        },
                    },
                    Studio2dAction::InspectorEditNode {
                        visible: Some(true),
                        position: Some([3.25, 2.5]),
                        scale: None,
                        z_index: Some(2),
                        modulate: None,
                        color_hex: Some("#FFAA33FF".into()),
                    },
                    Studio2dAction::TimelineAddKeyframeEased {
                        target: "Lantern".into(),
                        prop: "position.x".into(),
                        time: 0.0,
                        value: 1.0,
                        easing: KeyframeEasing::EaseInOut,
                    },
                    Studio2dAction::TimelineAddKeyframeEased {
                        target: "Lantern".into(),
                        prop: "position.x".into(),
                        time: 1.0,
                        value: 6.0,
                        easing: KeyframeEasing::Bezier,
                    },
                    Studio2dAction::ScrubTimeline { time: 0.5 },
                    Studio2dAction::TimelineApplyPlayhead,
                    Studio2dAction::SaveTimelineAnim {
                        rel_path: "anims/lantern.anim.json".into(),
                    },
                    Studio2dAction::CaptureWorkbench {
                        label: "studio8_scene".into(),
                        width: 1280,
                        height: 760,
                    },
                    Studio2dAction::OpenNodeGraph {
                        domain: NodeGraphDomain::VisualShader,
                        source_id: None,
                    },
                    Studio2dAction::GraphAutoLayout,
                    Studio2dAction::GraphSyncOrExport {
                        out_rel_path: Some("shaders/glow.wgsl".into()),
                    },
                    Studio2dAction::CaptureWorkbench {
                        label: "studio8_graph".into(),
                        width: 1280,
                        height: 760,
                    },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert_eq!(rep.graph_domain, NodeGraphDomain::VisualShader);
        assert!(rep.graph_node_count >= 6);
        assert!(rep.compiled_wgsl_bytes > 80);
        assert_eq!(rep.timeline_applied_samples, 1);
        assert_eq!(rep.workbench_dock_sizes, [80, 156, 230, 260]);
        assert_eq!(rep.workbench_captures.len(), 2);
        assert!(dir.join("anims/lantern.anim.json").is_file());
        assert!(dir.join("shaders/glow.wgsl").is_file());
        let b0 = fs::read(&rep.workbench_captures[0]).unwrap();
        let b1 = fs::read(&rep.workbench_captures[1]).unwrap();
        assert_ne!(b0, b1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_p15_script3_lsp_dap_and_studio85_ide() {
        use serde_json::json;

        // 1. Real LSP JSON-RPC 2.0 flow
        let mut lsp = ScriptLspServer::default();
        let init_resp = lsp.handle_message(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}
        }));
        assert_eq!(init_resp.len(), 1);
        assert!(init_resp[0]["result"]["capabilities"]["hoverProvider"].as_bool() == Some(true));

        let good_src = r#"fn on_update(ctx str) str {
    let me = node2d.self_id()
    let c = state.get_i32(me, "cnt", 0) + 1
    let s = state.set_i32(me, "cnt", c)
    if s > 0 {
        return ""
    }
    return ""
}"#;
        let open_msgs = lsp.handle_message(&json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "spirit.at", "text": good_src } }
        }));
        assert_eq!(open_msgs[0]["params"]["diagnostics"].as_array().unwrap().len(), 0);

        let comp = lsp.handle_message(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/completion",
            "params": { "textDocument": { "uri": "spirit.at" }, "position": { "line": 1, "character": 18 } }
        }));
        let labels: Vec<&str> = comp[0]["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|it| it["label"].as_str())
            .collect();
        assert!(labels.contains(&"node2d.self_id"));

        let hover = lsp.handle_message(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/hover",
            "params": { "textDocument": { "uri": "spirit.at" }, "position": { "line": 2, "character": 16 } }
        }));
        let htxt = hover[0]["result"]["contents"]["value"].as_str().unwrap_or("");
        assert!(htxt.contains("state.get_i32"), "unexpected hover: {htxt}");

        let bad_msgs = lsp.handle_message(&json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": "spirit.at" },
                "contentChanges": [{ "text": "fn bad() int { let x = unknown_sym(1) }" }]
            }
        }));
        assert!(!bad_msgs[0]["params"]["diagnostics"].as_array().unwrap().is_empty());

        // 2. Real DAP AutoVM PausedRun JSON-RPC flow
        let dap_src = r#"fn compute() int {
    let me = node2d.self_id()
    let prev = state.set_i32(me, "hp_boost", 42)
    let total = prev + 8
    return total
}"#;
        let mut dap = ScriptDapServer::default();
        let d_init = dap.handle_message(&json!({ "seq": 1, "type": "request", "command": "initialize", "arguments": {} }));
        assert_eq!(d_init[0]["success"], true);
        let d_launch = dap.handle_message(&json!({
            "seq": 2, "type": "request", "command": "launch",
            "arguments": { "program": "compute.at", "source": dap_src, "entry_fn": "compute", "stopOnEntry": false }
        }));
        assert_eq!(d_launch[0]["success"], true, "dap launch failed: {d_launch:?}");
        let d_bps = dap.handle_message(&json!({
            "seq": 3, "type": "request", "command": "setBreakpoints",
            "arguments": { "breakpoints": [{ "line": 4 }] }
        }));
        assert_eq!(d_bps[0]["body"]["breakpoints"][0]["verified"], true);
        let d_cfg = dap.handle_message(&json!({ "seq": 4, "type": "request", "command": "configurationDone", "arguments": {} }));
        assert_eq!(d_cfg[1]["event"], "stopped");
        assert_eq!(d_cfg[1]["body"]["line"], 4);

        let d_stack = dap.handle_message(&json!({ "seq": 5, "type": "request", "command": "stackTrace", "arguments": { "threadId": 1 } }));
        assert_eq!(d_stack[0]["body"]["stackFrames"][0]["line"], 4);
        let d_vars1 = dap.handle_message(&json!({ "seq": 6, "type": "request", "command": "variables", "arguments": { "variablesReference": 1 } }));
        assert!(!d_vars1[0]["body"]["variables"].as_array().unwrap().is_empty());
        let d_vars2 = dap.handle_message(&json!({ "seq": 7, "type": "request", "command": "variables", "arguments": { "variablesReference": 2 } }));
        let s3_names: Vec<&str> = d_vars2[0]["body"]["variables"].as_array().unwrap().iter().filter_map(|v| v["name"].as_str()).collect();
        assert!(s3_names.iter().any(|n| n.contains("hp_boost")), "expected hp_boost in Script3 State vars: {s3_names:?}");

        let d_cont = dap.handle_message(&json!({ "seq": 8, "type": "request", "command": "continue", "arguments": { "threadId": 1 } }));
        assert!(d_cont.iter().any(|m| m["event"] == "terminated"));

        // 3. Studio 8.5 ScriptIde capture test
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio_p15_{stamp}"));
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(dir.join("scripts/compute.at"), dap_src).unwrap();
        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Studio2dSession::new(&dir).unwrap();
        let rep = session
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenScriptIde { script_path: "scripts/compute.at".into() },
                    Studio2dAction::ScriptDapStart {
                        script_path: "scripts/compute.at".into(),
                        entry_fn: Some("compute".into()),
                        breakpoints: vec![4],
                        stop_on_entry: false,
                    },
                    Studio2dAction::CaptureWorkbench { label: "studio85_ide".into(), width: 1280, height: 760 },
                ],
                &dir.join("out"),
            )
            .unwrap();
        assert!(rep.script_ide_active);
        assert_eq!(rep.lsp_diag_count, 0);
        assert_eq!(rep.dap_stop_line, 4);
        assert!(rep.dap_call_stack_len >= 1);
        assert_eq!(rep.workbench_captures.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_p16_studio9_multigizmo_tabs_history_autotile_thumbs_hotreload() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio_p16_{stamp}"));
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let (_rel, _) = write_test_atlas(&dir);
        fs::write(
            dir.join("scripts/hero.at"),
            "fn main() int {\n    return 0\n}\n",
        )
        .unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{ "id": "main", "path": "studio_atlas.png", "width": 64, "height": 32 }],
                "tiles": [
                    { "id": 1, "name": "grass", "atlas": "main", "rect": [0, 0, 16, 16] },
                    { "id": 2, "name": "road_center", "atlas": "main", "rect": [16, 0, 16, 16] },
                    { "id": 3, "name": "road_ew", "atlas": "main", "rect": [32, 0, 16, 16] }
                ],
                "terrain_sets": [{
                    "id": 1,
                    "name": "roads",
                    "mode": "cardinal4",
                    "terrains": [{ "id": 1, "name": "dirt_road", "default_tile": 2 }],
                    "rules": [
                        { "tile_id": 2, "terrain": 1, "mask": 15 },
                        { "tile_id": 3, "terrain": 1, "mask": 10 },
                        { "tile_id": 2, "terrain": 1, "mask": 0 }
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": { "layout": "square", "tile_w": 1.0, "tile_h": 1.0 },
                "tileset": "tileset.json",
                "layers": [{
                    "name": "ground",
                    "pass": "ground",
                    "elevation": 0,
                    "visible": true,
                    "cells": [
                        { "x": 2, "y": 2, "tile_id": 2, "terrain": [1, 1] }
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "Studio 9.0 Unit Gate",
                "tilemap": "map.json",
                "camera": { "left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0 },
                "viewport": [1280, 720],
                "player": { "atlas": "main", "rect": [0, 0, 16, 16], "spawn": [2.0, 2.0], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0 }
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Studio2dSession::new(&dir).unwrap();
        let rep = session
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenProject,
                    Studio2dAction::SceneAddNode { name: "N1".into(), parent: None, pos: [1.2, 2.1], kind: agp::scene2d::NodeKind2D::Node2D },
                    Studio2dAction::SceneAddNode { name: "N2".into(), parent: None, pos: [3.2, 2.1], kind: agp::scene2d::NodeKind2D::Node2D },
                    Studio2dAction::SceneAddNode { name: "N3".into(), parent: None, pos: [5.2, 4.1], kind: agp::scene2d::NodeKind2D::Node2D },
                    Studio2dAction::SceneMarqueeSelect { min: [0.5, 1.5], max: [6.0, 4.5], additive: false },
                    Studio2dAction::SetGizmoSnap { grid: 0.5, rot_deg: 15.0, scale_step: 0.25 },
                    Studio2dAction::SceneMultiTransform { delta_pos: [0.4, 0.2], delta_rot_deg: 14.0, scale_mul: [1.2, 1.2] },
                    Studio2dAction::SceneAlignSelected { mode: AlignMode2d::DistributeX },
                    Studio2dAction::DocTabNew { id: "sub".into(), title: "SubScene".into() },
                    Studio2dAction::SceneAddNode { name: "SubOnly".into(), parent: None, pos: [4.0, 3.0], kind: agp::scene2d::NodeKind2D::Node2D },
                    Studio2dAction::DocTabSwitch { id: "main".into() },
                    Studio2dAction::HistoryJumpTo { target_cursor: 1 },
                    Studio2dAction::PreviewAutoTileBrush { layer: 0, x: 3, y: 2, terrain_set: 1, terrain_id: 1 },
                    Studio2dAction::BuildAssetThumbnails { open_assets_tab: false },
                    Studio2dAction::BuildAssetThumbnails { open_assets_tab: true },
                    Studio2dAction::CaptureWorkbench { label: "studio9_assets".into(), width: 1280, height: 760 },
                    Studio2dAction::PaintAutoTileBrush { layer: 0, x: 3, y: 2, terrain_set: 1, terrain_id: 1 },
                    Studio2dAction::SaveScriptFile {
                        script_path: "scripts/hero.at".into(),
                        content: "fn main() int {\n    let x = 7\n    return x\n}\n".into(),
                    },
                    Studio2dAction::HotReloadCheck,
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert!(rep.multi_selected_count >= 3, "expected >=3 selected nodes: {rep:?}");
        assert_eq!(rep.doc_tab_count, 2);
        assert_eq!(rep.active_doc_tab, "main");
        assert!(rep.history_total == 2 && rep.history_cursor == 2, "unexpected history: {rep:?}"); // jumped to 1, then +1 PaintAutoTileBrush
        assert!(rep.thumbnail_count >= 3);
        assert!(rep.thumbnail_cache_misses >= 3);
        assert!(rep.thumbnail_cache_hits >= 3);
        assert!(rep.hot_reload_count >= 1);
        assert!(rep.hot_reloaded_scripts.iter().any(|p| p.ends_with("scripts/hero.at")));
        assert_eq!(rep.workbench_captures.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_p17_studio95_rig_action_workbench() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("age_studio95_{stamp}"));
        fs::create_dir_all(&dir).unwrap();

        let mut rgba = vec![0u8; 32 * 32 * 4];
        for p in rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&[72, 168, 210, 255]);
        }
        let png = agp::assets::encode_png_rgba(32, 32, &rgba).unwrap();
        fs::write(dir.join("atlas.png"), png).unwrap();
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{ "id": "main", "path": "atlas.png", "width": 32, "height": 32 }],
                "tiles": [{ "id": 1, "name": "floor", "atlas": "main", "rect": [0, 0, 16, 16], "solid": false }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": { "layout": "square", "tile_w": 1.0, "tile_h": 1.0 },
                "tileset": "tileset.json",
                "layers": [{ "name": "ground", "pass": "ground", "elevation": 0, "visible": true, "cells": [{ "x": 1, "y": 1, "tile_id": 1 }] }]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "Studio 9.5 Rig Unit",
                "tilemap": "map.json",
                "camera": { "left": 0.0, "top": 0.0, "width": 10.0, "height": 6.0 },
                "viewport": [1280, 720],
                "player": { "atlas": "main", "rect": [0, 0, 16, 16], "spawn": [2.0, 2.0], "size": [1.0, 1.0], "radius": 0.25, "speed": 4.0, "jump_impulse": 9.0 },
                "skeletons": [{
                    "id": "hero_rig",
                    "root_pos": [2.0, 2.5],
                    "bones": [
                        { "name": "upper", "parent": null, "local_pos": [0.0, 0.0], "local_angle_rad": 0.0, "length": 1.2, "rest_pos": [0.0, 0.0], "rest_angle_rad": 0.0 },
                        { "name": "lower", "parent": 0, "local_pos": [1.2, 0.0], "local_angle_rad": 0.0, "length": 1.0, "rest_pos": [1.2, 0.0], "rest_angle_rad": 0.0 }
                    ]
                }]
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut session = Studio2dSession::new(&dir).unwrap();
        let rep = session
            .run_script(
                &gpu,
                &[
                    Studio2dAction::OpenProject,
                    Studio2dAction::OpenRigActionEditor,
                    Studio2dAction::RigBuildAutoMesh {
                        mesh_id: "cape_4b".into(),
                        skeleton_id: "hero_rig".into(),
                        origin: [2.0, 2.0],
                        size: [2.2, 1.0],
                        cols: 4,
                        rows: 2,
                        falloff: 2.0,
                    },
                    Studio2dAction::RigPaintWeight {
                        mesh_id: Some("cape_4b".into()),
                        vert_idx: 0,
                        bone_idx: 1,
                        target_weight: 0.7,
                    },
                    Studio2dAction::RigAddIkConstraint {
                        skeleton_id: "hero_rig".into(),
                        constraint: agp::render2d::skeleton2d::IkConstraint2d {
                            id: "reach".into(),
                            kind: agp::render2d::skeleton2d::IkConstraintKind::TwoBone {
                                upper_idx: 0,
                                lower_idx: 1,
                                bend_sign: 1.0,
                            },
                            target: [3.6, 3.2],
                            enabled: true,
                            weight: 1.0,
                            respect_limits: true,
                        },
                    },
                    Studio2dAction::RigSolveIk {
                        skeleton_id: Some("hero_rig".into()),
                        constraint_id: Some("reach".into()),
                        target: Some([3.6, 3.2]),
                        weight: Some(1.0),
                    },
                    Studio2dAction::ActionAddBoxKey {
                        clip_id: "dash".into(),
                        track_id: "hb".into(),
                        kind: agp::gameplay2d::CombatBoxKind::Hitbox,
                        key: agp::gameplay2d::BoxKeyframe2d {
                            frame: 4,
                            active: true,
                            offset: [1.0, 0.0],
                            size: [1.4, 1.0],
                            damage: 25,
                            knockback: 0.5,
                            hitstop_sec: 0.05,
                            posture_damage: 15.0,
                        },
                    },
                    Studio2dAction::ActionAddRootMotionKey {
                        clip_id: "dash".into(),
                        key: agp::gameplay2d::RootMotionKey2d { frame: 4, pos: [1.5, 0.0] },
                    },
                    Studio2dAction::ActionAddVfxCue {
                        clip_id: "dash".into(),
                        cue: agp::gameplay2d::ActionVfxCue2d {
                            id: "arc".into(),
                            start_frame: 3,
                            end_frame: 6,
                            kind: agp::gameplay2d::ActionVfxKind::SlashRibbon {
                                inner_radius: 0.5,
                                outer_radius: 1.4,
                                start_rad: -0.8,
                                end_rad: 0.8,
                                color: [1.0, 0.7, 0.2, 0.9],
                                bone_idx: Some(1),
                            },
                        },
                    },
                    Studio2dAction::ActionScrubFrame { clip_id: Some("dash".into()), frame: 4 },
                    Studio2dAction::ActionSaveClip { rel_path: "actions/dash.action.json".into() },
                    Studio2dAction::CaptureWorkbench { label: "studio95_rig".into(), width: 1280, height: 760 },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(rep.rig_bone_count, 2);
        assert_eq!(rep.rig_mesh_vert_count, 15);
        assert_eq!(rep.rig_ik_constraint_count, 1);
        assert!(rep.rig_ik_residual_err < 0.05, "err={}", rep.rig_ik_residual_err);
        assert_eq!(rep.action_scrub_frame, 4);
        assert_eq!(rep.action_active_boxes, 1);
        assert!((rep.action_root_motion_pos[0] - 1.5).abs() < 1e-3);
        assert!(rep.action_active_vfx.contains(&"arc".into()));
        assert!(rep.action_saved_files.contains(&"actions/dash.action.json".into()));
        assert!(dir.join("actions/dash.action.json").is_file());
        assert_eq!(rep.workbench_captures.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p273_studio_item_db_editor_roundtrip_and_dock_height() {
        use agp::gameplay2d::{ConsumableEffect2d, ItemCategory, ItemDef};
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("age_p273_studio_itemdb_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let (atlas_name, _) = write_test_atlas(&dir);
        fs::write(
            dir.join("tileset.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tileset/2",
                "atlases": [{"id": "a", "path": atlas_name, "width": 64, "height": 32}],
                "tiles": [{"id": 1, "name": "grass", "atlas": "a", "rect": [0, 0, 16, 16]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("map.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.tilemap/2",
                "projection": {"layout": "square", "tile_w": 1.0, "tile_h": 1.0},
                "tileset": "tileset.json",
                "layers": [{"name": "ground", "pass": "ground", "cells": [{"x": 0, "y": 0, "tile_id": 1}]}]
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::to_vec(&serde_json::json!({
                "schema": "age.game2d/2",
                "title": "p273_studio_items",
                "tilemap": "map.json",
                "camera": {"left": 0.0, "top": 0.0, "width": 8.0, "height": 5.0},
                "player": {"atlas": "a", "rect": [0, 0, 16, 16], "spawn": [1.0, 1.0], "size": [1.0, 1.0], "radius": 0.3, "speed": 5.0, "jump_impulse": 9.0},
                "items": []
            }))
            .unwrap(),
        )
        .unwrap();

        let gpu = GpuDevice::new().unwrap();
        let mut session = Studio2dSession::new(&dir).unwrap();
        session.open_project().unwrap();
        let peach = ItemDef {
            id: "peach_berry".into(),
            name: "桃莓".into(),
            max_stack: 99,
            sell_price: 110,
            edible: true,
            tool_kind: None,
            category: ItemCategory::Fruit,
            description: "清甜多汁的桃莓".into(),
            buy_price: 0,
            consumable: Some(ConsumableEffect2d {
                stamina_restore: 28,
                hp_restore: 18,
                quality_scales: true,
                buff_kind: None,
                buff_magnitude: 0.0,
                buff_duration_sec: 0.0,
                use_sfx: Some("sfx_gift".into()),
                use_particles: None,
            }),
        };
        let rep = session
            .run_script(
                &gpu,
                &[
                    Studio2dAction::SetViewMode { mode: StudioViewMode::ItemDb },
                    Studio2dAction::UpsertItemDef { item: peach.clone() },
                    Studio2dAction::SelectItemDef { id: "peach_berry".into() },
                    Studio2dAction::SetUiThemePreset { preset: "bamboo_scroll".into() },
                    Studio2dAction::CaptureWorkbench { label: "itemdb".into(), width: 1280, height: 760 },
                ],
                &dir.join("out"),
            )
            .unwrap();

        assert_eq!(rep.item_defs_count, 1);
        assert_eq!(rep.workbench_dock_sizes[0], 80);

        let raw: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("project.json")).unwrap()).unwrap();
        let items: Vec<ItemDef> = serde_json::from_value(raw["items"].clone()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "peach_berry");
        assert_eq!(items[0].consumable.as_ref().unwrap().stamina_restore, 28);
        assert_eq!(items[0].consumable.as_ref().unwrap().hp_restore, 18);
        let _ = fs::remove_dir_all(&dir);
    }
}
