//! Bidirectional AutoLang 2.0 node-script host protocol (`W2D-20`).
//!
//! Formats deterministic node state contexts into `str` inputs for sandboxed
//! AutoVM `(ctx str) str` entries (`av.text-entry.str/1`) and parses/executes
//! returned host commands atomically against [`Window2dSession`].

use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum HostScriptCmd {
    SetExport { key: String, value: f32 },
    AddExport { key: String, delta: f32 },
    MoveNode { node: String, dx: f32, dy: f32 },
    SetVisible { node: String, visible: bool },
    SpawnProp { id: String, atlas: String, x: f32, y: f32, w: f32, h: f32 },
    SetTile { layer: usize, tx: i32, ty: i32, tile_id: u32 },
    EmitSignal { emitter: String, signal: String },
    PlaySfx { id: String },
    UiSetText { id: String, text: String },
    UiSetProgress { id: String, value: f32 },
    UiShow { id: String, visible: bool },
    SetBanner { text: String },
    AddGold { delta: i64 },
}

fn fmt_scalar(v: f32) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}")
    }
}

/// Serializes node & session context into a deterministic key=value line.
pub fn format_node_ctx(
    node: &str,
    event: &str,
    arg: &str,
    px: f32,
    py: f32,
    gold: u64,
    tick: u64,
    exports: &BTreeMap<String, f32>,
) -> String {
    let mut out = format!(
        "event={event}:{arg};node={node};px={};py={};gold={gold};tick={tick};",
        fmt_scalar(px),
        fmt_scalar(py),
    );
    for (k, v) in exports {
        out.push_str(k);
        out.push('=');
        out.push_str(&fmt_scalar(*v));
        out.push(';');
    }
    out
}

/// Parses semicolon/newline-separated `op|arg1|arg2...` commands from `.at` output.
pub fn parse_host_commands(raw: &str) -> Vec<HostScriptCmd> {
    let mut cmds = Vec::new();
    for segment in raw.split([';', '\n']) {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('|').collect();
        match parts.as_slice() {
            ["set_export", key, val] => {
                if let Ok(value) = val.trim().parse::<f32>() {
                    if !key.trim().is_empty() && value.is_finite() {
                        cmds.push(HostScriptCmd::SetExport {
                            key: key.trim().to_string(),
                            value,
                        });
                    }
                }
            }
            ["add_export", key, delta] => {
                if let Ok(d) = delta.trim().parse::<f32>() {
                    if !key.trim().is_empty() && d.is_finite() {
                        cmds.push(HostScriptCmd::AddExport {
                            key: key.trim().to_string(),
                            delta: d,
                        });
                    }
                }
            }
            ["move_node", node, dx, dy] => {
                if let (Ok(dx), Ok(dy)) = (dx.trim().parse::<f32>(), dy.trim().parse::<f32>()) {
                    if !node.trim().is_empty() && dx.is_finite() && dy.is_finite() {
                        cmds.push(HostScriptCmd::MoveNode {
                            node: node.trim().to_string(),
                            dx,
                            dy,
                        });
                    }
                }
            }
            ["set_visible", node, vis] => {
                if let Some(visible) = parse_bool_flag(vis.trim()) {
                    if !node.trim().is_empty() {
                        cmds.push(HostScriptCmd::SetVisible {
                            node: node.trim().to_string(),
                            visible,
                        });
                    }
                }
            }
            ["spawn_prop", id, atlas, x, y, w, h] => {
                if let (Ok(x), Ok(y), Ok(w), Ok(h)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    w.trim().parse::<f32>(),
                    h.trim().parse::<f32>(),
                ) {
                    if !id.trim().is_empty() && w > 0.0 && h > 0.0 {
                        cmds.push(HostScriptCmd::SpawnProp {
                            id: id.trim().to_string(),
                            atlas: atlas.trim().to_string(),
                            x,
                            y,
                            w,
                            h,
                        });
                    }
                }
            }
            ["set_tile", layer, tx, ty, tile_id] => {
                if let (Ok(layer), Ok(tx), Ok(ty), Ok(tile_id)) = (
                    layer.trim().parse::<usize>(),
                    tx.trim().parse::<i32>(),
                    ty.trim().parse::<i32>(),
                    tile_id.trim().parse::<u32>(),
                ) {
                    cmds.push(HostScriptCmd::SetTile {
                        layer,
                        tx,
                        ty,
                        tile_id,
                    });
                }
            }
            ["emit_signal", emitter, signal] => {
                if !signal.trim().is_empty() {
                    cmds.push(HostScriptCmd::EmitSignal {
                        emitter: emitter.trim().to_string(),
                        signal: signal.trim().to_string(),
                    });
                }
            }
            ["play_sfx", id] => {
                if !id.trim().is_empty() {
                    cmds.push(HostScriptCmd::PlaySfx {
                        id: id.trim().to_string(),
                    });
                }
            }
            ["ui_set_text", id, text] => {
                if !id.trim().is_empty() {
                    cmds.push(HostScriptCmd::UiSetText {
                        id: id.trim().to_string(),
                        text: (*text).to_string(),
                    });
                }
            }
            ["ui_set_progress", id, val] => {
                if let Ok(value) = val.trim().parse::<f32>() {
                    if !id.trim().is_empty() && value.is_finite() {
                        cmds.push(HostScriptCmd::UiSetProgress {
                            id: id.trim().to_string(),
                            value,
                        });
                    }
                }
            }
            ["ui_show", id, vis] => {
                if let Some(visible) = parse_bool_flag(vis.trim()) {
                    if !id.trim().is_empty() {
                        cmds.push(HostScriptCmd::UiShow {
                            id: id.trim().to_string(),
                            visible,
                        });
                    }
                }
            }
            ["set_banner", text] => {
                cmds.push(HostScriptCmd::SetBanner {
                    text: (*text).to_string(),
                });
            }
            ["add_gold", delta] => {
                if let Ok(d) = delta.trim().parse::<i64>() {
                    cmds.push(HostScriptCmd::AddGold { delta: d });
                }
            }
            _ => {}
        }
    }
    cmds
}

fn parse_bool_flag(raw: &str) -> Option<bool> {
    match raw {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

impl Window2dSession {
    /// Runs every matching `NodeScript2dBinding` hook for `event` (`ready | update | ui_action | signal`).
    pub(super) fn dispatch_node_scripts(
        &mut self,
        event: &str,
        arg: &str,
        depth: u8,
    ) -> Result<(), String> {
        if depth >= 4 {
            return Ok(());
        }
        let Some(cfg) = &self.auto_script_cfg else {
            return Ok(());
        };
        if cfg.node_scripts.is_empty() {
            return Ok(());
        }
        let Some(host) = &self.auto_script else {
            return Ok(());
        };

        let fallback_script = cfg.modules.first().map(|m| m.path.clone());
        let mut pending: Vec<(String, String, String)> = Vec::new();
        for binding in &cfg.node_scripts {
            let hook_opt = match event {
                "ready" => binding.on_ready.as_ref(),
                "update" => binding.on_update.as_ref(),
                "signal" => binding.on_signal.as_ref(),
                "ui_action" => binding.on_ui_action.as_ref(),
                _ => None,
            };
            let Some(hook_name) = hook_opt else {
                continue;
            };
            let Some(script_path) = binding.script.as_ref().or(fallback_script.as_ref()) else {
                continue;
            };
            let key = format!("{script_path}::{hook_name}");
            if host.has_text_entry(&key) {
                pending.push((binding.node_name.clone(), key, arg.to_string()));
            }
        }

        if pending.is_empty() {
            return Ok(());
        }

        let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
        for (node_name, key, hook_arg) in pending {
            let ctx = {
                let exports = self
                    .node_script_exports
                    .get(&node_name)
                    .cloned()
                    .unwrap_or_default();
                format_node_ctx(
                    &node_name,
                    event,
                    &hook_arg,
                    ppos[0],
                    ppos[1],
                    self.gold,
                    self.script_ticks,
                    &exports,
                )
            };
            let raw_out = {
                let Some(host) = &self.auto_script else {
                    break;
                };
                host.call_text(&key, &ctx)?
            };
            let cmds = parse_host_commands(&raw_out);
            self.apply_host_script_commands(&node_name, &cmds, depth)?;
        }
        Ok(())
    }

    fn apply_host_script_commands(
        &mut self,
        owner_node: &str,
        cmds: &[HostScriptCmd],
        depth: u8,
    ) -> Result<(), String> {
        let mut emitted_signals: Vec<String> = Vec::new();
        for cmd in cmds {
            match cmd {
                HostScriptCmd::SetExport { key, value } => {
                    self.node_script_exports
                        .entry(owner_node.to_string())
                        .or_default()
                        .insert(key.clone(), *value);
                }
                HostScriptCmd::AddExport { key, delta } => {
                    let entry = self
                        .node_script_exports
                        .entry(owner_node.to_string())
                        .or_default()
                        .entry(key.clone())
                        .or_insert(0.0);
                    *entry += *delta;
                }
                HostScriptCmd::MoveNode { node, dx, dy } => {
                    let target = self
                        .scene_tree
                        .find_by_path(node)
                        .or_else(|| {
                            self.scene_tree.iter_preorder().into_iter().find(|&id| {
                                self.scene_tree
                                    .get(id)
                                    .is_some_and(|n| n.name == *node)
                            })
                        });
                    if let Some(id) = target {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.local.position[0] += *dx;
                            n.local.position[1] += *dy;
                            self.scene_tree.mark_dirty_recursive(id);
                        }
                        self.scene_tree.propagate_transforms();
                    }
                }
                HostScriptCmd::SetVisible { node, visible } => {
                    let target = self
                        .scene_tree
                        .find_by_path(node)
                        .or_else(|| {
                            self.scene_tree.iter_preorder().into_iter().find(|&id| {
                                self.scene_tree
                                    .get(id)
                                    .is_some_and(|n| n.name == *node)
                            })
                        });
                    if let Some(id) = target {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.visible = *visible;
                        }
                        self.scene_tree.propagate_transforms();
                    }
                }
                HostScriptCmd::SpawnProp {
                    id,
                    atlas,
                    x,
                    y,
                    w,
                    h,
                } => {
                    self.props.push(PropDoc {
                        id: id.clone(),
                        atlas: atlas.clone(),
                        rect: [0, 0, 16, 16],
                        world_pos: [*x, *y],
                        size: [*w, *h],
                        foot_y: *y + *h,
                        autobump: None,
                        foot_ratio: None,
                        collider_height: None,
                        effect: None,
                        blend_mode: SpriteBlendMode::Alpha,
                        rotation: 0.0,
                        pivot: [0.5, 0.5],
                        normal_atlas: None,
                        specular_atlas: None,
                        auto_normal_strength: None,
                        specular_strength: None,
                        shininess: None,
                        occluder_box: None,
                        custom_material: None,
                        material_params: [[0.0; 4]; 4],
                    });
                }
                HostScriptCmd::SetTile {
                    layer,
                    tx,
                    ty,
                    tile_id,
                } => {
                    if *layer < self.map.layers().len() {
                        let _ = self.map.set_tile(*layer, *tx, *ty, TileCellV2::new(*tile_id));
                    }
                }
                HostScriptCmd::EmitSignal { emitter, signal } => {
                    let src_id = self
                        .scene_tree
                        .find_by_path(emitter)
                        .or_else(|| self.scene_tree.roots().first().copied())
                        .unwrap_or(NodeId::INVALID);
                    self.signal_bus.emit(
                        src_id,
                        signal.clone(),
                        SignalPayload::Str(owner_node.to_string()),
                    );
                    emitted_signals.push(signal.clone());
                }
                HostScriptCmd::PlaySfx { id } => {
                    self.node_script_sfx_played.push(id.clone());
                }
                HostScriptCmd::UiSetText { id, text } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_text(id, text.clone());
                    }
                }
                HostScriptCmd::UiSetProgress { id, value } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_progress(id, *value);
                    }
                }
                HostScriptCmd::UiShow { id, visible } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_visible(id, *visible);
                    }
                }
                HostScriptCmd::SetBanner { text } => {
                    self.node_script_banner = text.clone();
                }
                HostScriptCmd::AddGold { delta } => {
                    if *delta >= 0 {
                        self.gold = self.gold.saturating_add(*delta as u64);
                    } else {
                        self.gold = self.gold.saturating_sub(delta.unsigned_abs());
                    }
                }
            }
            self.node_script_commands_executed += 1;
            self.script_commands_executed += 1;
        }
        for sig in emitted_signals {
            self.dispatch_node_scripts("signal", &sig, depth + 1)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w2d20_format_ctx_and_parse_commands_roundtrip() {
        let mut exports = BTreeMap::new();
        exports.insert("boss_hp".into(), 100.0);
        exports.insert("step".into(), 0.25);
        let ctx = format_node_ctx("BossCtrl", "ui_action", "attack", 2.0, 3.5, 50, 7, &exports);
        assert!(ctx.contains("event=ui_action:attack;"));
        assert!(ctx.contains("node=BossCtrl;"));
        assert!(ctx.contains("gold=50;"));
        assert!(ctx.contains("boss_hp=100;"));
        assert!(ctx.contains("step=0.25;"));

        let parsed = parse_host_commands(
            "add_export|boss_hp|-40;ui_set_progress|boss_bar|60;\n\
             ui_set_text|status|[color=#FFD166]Hit![/color];emit_signal|BossCtrl|boss_hit;\
             play_sfx|sword_hit;set_tile|0|2|1|2;set_banner|Boss struck!;add_gold|25;invalid|line",
        );
        assert_eq!(parsed.len(), 8);
        assert_eq!(
            parsed[0],
            HostScriptCmd::AddExport {
                key: "boss_hp".into(),
                delta: -40.0
            }
        );
        assert_eq!(
            parsed[4],
            HostScriptCmd::PlaySfx {
                id: "sword_hit".into()
            }
        );
        assert_eq!(parsed[7], HostScriptCmd::AddGold { delta: 25 });
    }
}
