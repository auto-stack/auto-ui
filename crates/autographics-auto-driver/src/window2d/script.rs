//! Deterministic action script runner (Game2dAction) for [Window2dSession].

use super::*;

impl Window2dSession {
    pub fn run_script(
        &mut self,
        gpu: &GpuDevice,
        actions: &[Game2dAction],
        out_dir: &Path,
    ) -> Result<Game2dReport, String> {
        let report = self.run_script_report(gpu, actions, out_dir)?;
        match self.fixed_error() {
            Some(message) => Err(message.to_owned()),
            None => Ok(report),
        }
    }

    /// For diagnostic front ends that must save a failure report before exiting.
    /// Inspect fixed.error before declaring the run successful.
    pub fn run_script_report(
        &mut self,
        gpu: &GpuDevice,
        actions: &[Game2dAction],
        out_dir: &Path,
    ) -> Result<Game2dReport, String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("game2d.out: {}: {e}", out_dir.display()))?;
        let mut target = OffscreenTarget::new(gpu, self.viewport[0], self.viewport[1])
            .map_err(|e| format!("OffscreenTarget: {e}"))?;
        let mut captures = Vec::new();
        if !self.node_script_ready_fired {
            self.node_script_ready_fired = true;
            self.dispatch_node_scripts("ready", "", 0)?;
        }

        for action in actions {
            if self.is_fixed() && !matches!(action, Game2dAction::Capture { .. }) {
                // Preserve the failed step's diagnostic for the CLI before exiting.
                if self.run_fixed_action(action).is_err() {
                    break;
                }
                continue;
            }
            match action {
                Game2dAction::WorldPointer { event } if self.has_browse_camera() => {
                    self.world_pointer(*event)?;
                }
                Game2dAction::AdvanceTicks { .. } | Game2dAction::QueueCommand(_)
                | Game2dAction::Pause | Game2dAction::Resume | Game2dAction::SingleStep
                | Game2dAction::WorldPointer { .. }
                | Game2dAction::ResetSession => return Err("action requires simulation.mode = fixed_v1".into()),
                Game2dAction::Move { dx, dy, steps, dt } => {
                    for _ in 0..*steps {
                        self.step_player(*dx, *dy, *dt)?;
                    }
                }
                Game2dAction::Jump { impulse } => {
                    self.jump(*impulse);
                }
                Game2dAction::Step { steps, dt } => {
                    for _ in 0..*steps {
                        self.step_player(0.0, 0.0, *dt)?;
                    }
                }
                Game2dAction::Raycast {
                    origin,
                    dir,
                    max_toi,
                } => {
                    let hit = self.physics.raycast(
                        *origin,
                        *dir,
                        *max_toi,
                        self.player_elev.z,
                        Some(self.player_body),
                    );
                    let rec = hit.map(|h| RaycastHitRecord {
                        tag: self.physics.body_tag(h.body_id).unwrap_or("").to_string(),
                        point: h.point,
                        toi: h.toi,
                    });
                    self.raycast_hits.push(rec);
                }
                Game2dAction::SetTimeOfDay { t } => {
                    self.modulate = CanvasModulate::from_time_of_day(*t);
                    self.modulate.enabled = self.lighting_enabled;
                }
                Game2dAction::SetDayNightCurveTime { t } => {
                    let sample = self
                        .day_night_curve
                        .as_ref()
                        .unwrap_or(&DayNightCurve2D::stardew_default())
                        .sample(*t);
                    self.modulate.ambient = sample.ambient;
                    self.modulate.enabled = self.lighting_enabled;
                }
                Game2dAction::SetLightPos { index, pos } => {
                    if let Some(l) = self.lights.get_mut(*index) {
                        l.position = *pos;
                    }
                }
                Game2dAction::SetShadowFilter {
                    index,
                    filter,
                    smooth,
                } => {
                    if let Some(l) = self.lights.get_mut(*index) {
                        l.shadow_filter = *filter;
                        if let Some(sm) = smooth {
                            l.shadow_smooth = *sm;
                        }
                    }
                }
                Game2dAction::TriggerAnim {
                    state,
                    return_state,
                } => {
                    if let Some(g) = &mut self.anim_graph {
                        g.set_state(state, return_state.clone());
                    }
                }
                Game2dAction::AddTrauma { amount } => {
                    self.camera2d.add_trauma(*amount);
                }
                Game2dAction::BurstParticle { id, count } => {
                    if let Some(em) = self.emitters.get_mut(id) {
                        em.burst(*count);
                    }
                }
                Game2dAction::SetPaperDollTint { slot, color } => {
                    if let Some(rig) = &mut self.paper_doll {
                        rig.set_slot_tint(*slot, *color);
                    }
                }
                Game2dAction::SetPlayerHitFlash { amount, color } => {
                    if *amount > 0.0 {
                        self.player_hit_flash = Some((*amount, *color));
                    } else {
                        self.player_hit_flash = None;
                    }
                }
                Game2dAction::AdvanceClock { minutes } => {
                    self.clock.advance_minutes(*minutes);
                    self.day = self.clock.day;
                    self.season = self.clock.season.label().into();
                    for m in &mut self.machines {
                        m.tick_minutes(*minutes);
                    }
                    if self.lighting_enabled {
                        let mut cm = CanvasModulate::from_time_of_day(self.clock.time_of_day_01());
                        cm.enabled = true;
                        self.modulate = cm;
                    }
                }
                Game2dAction::StepNpcs { steps, dt } => {
                    for _ in 0..*steps {
                        self.step_villagers(*dt);
                    }
                }
                Game2dAction::PickupItem {
                    item_id,
                    count,
                    quality,
                } => {
                    self.backpack
                        .add_item(item_id, *count, *quality, &self.item_registry);
                }
                Game2dAction::Craft { recipe_id } => {
                    self.crafting_book
                        .craft(recipe_id, &mut self.backpack, &self.item_registry)?;
                }
                Game2dAction::ShipItem { item_id, count } => {
                    let removed = self.backpack.remove_item(item_id, *count);
                    if removed > 0 {
                        self.shipping_bin.add_item(
                            item_id,
                            removed,
                            ItemQuality::Normal,
                            &self.item_registry,
                        );
                    }
                }
                Game2dAction::SortInventory => {
                    self.backpack.sort(&self.item_registry);
                }
                Game2dAction::StartMachine {
                    id,
                    output_id,
                    output_count,
                    duration_minutes,
                } => {
                    if let Some(m) = self.machines.iter_mut().find(|m| m.id == *id) {
                        m.start_processing(output_id.clone(), *output_count, *duration_minutes);
                    }
                }
                Game2dAction::CollectMachine { id } => {
                    if let Some(m) = self.machines.iter_mut().find(|m| m.id == *id) {
                        m.collect_ready(&mut self.backpack, &self.item_registry)?;
                    }
                }
                Game2dAction::SleepAndSave {
                    save_file,
                    weather_seed,
                } => {
                    if !is_safe_relative(save_file) {
                        return Err(format!("game2d.save: unsafe path {save_file:?}"));
                    }
                    self.gold += self.shipping_bin.settle_shipping_bin(&self.item_registry);
                    let slept = self.clock.sleep_to_next_day(*weather_seed);
                    self.day = self.clock.day;
                    self.season = self.clock.season.label().into();
                    for m in &mut self.machines {
                        m.tick_minutes(slept);
                    }
                    let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
                    let payload = SaveV2Payload {
                        clock: self.clock.clone(),
                        gold: self.gold,
                        current_map: self.current_map.clone(),
                        player_pos: ppos,
                        backpack: self.backpack.clone(),
                        shipping_bin: self.shipping_bin.clone(),
                        machines: self.machines.clone(),
                        dialogue_flags: self.dialogue_flags.clone(),
                        npc_friendship: self
                            .npcs
                            .iter()
                            .map(|n| (n.id.clone(), n.friendship))
                            .collect(),
                        npc_positions: self
                            .npcs
                            .iter()
                            .map(|n| (n.id.clone(), n.pos))
                            .collect(),
                    };
                    let save_path = resolve_safe_relative(out_dir, save_file)?;
                    agp::gameplay2d::world_sim::save_atomic_extended(&save_path, &payload, self.trade_save_data()?)?;
                }
                Game2dAction::VerifySave { save_file } => {
                    if !is_safe_relative(save_file) {
                        return Err(format!("game2d.save: unsafe path {save_file:?}"));
                    }
                    let save_path = resolve_safe_relative(out_dir, save_file)?;
                    let loaded = load_verified(&save_path)?;
                    self.save_verified = loaded.gold == self.gold;
                }
                Game2dAction::StartDialogue { npc_id } => {
                    let tree = self
                        .dialogues
                        .get(npc_id)
                        .cloned()
                        .ok_or_else(|| format!("game2d.dialogue: unknown npc {npc_id:?}"))?;
                    self.active_dialogue = Some(DialogueSession::start(npc_id.clone(), tree));
                }
                Game2dAction::ChooseDialogue { choice } => {
                    let Some(mut sess) = self.active_dialogue.take() else {
                        return Err("game2d.dialogue: no active dialogue".into());
                    };
                    let effects = sess.choose(*choice, &mut self.dialogue_flags)?;
                    for eff in effects {
                        match eff {
                            DialogueEffect::SetFlag { flag } => {
                                self.dialogue_flags.insert(flag);
                            }
                            DialogueEffect::FriendshipDelta { delta } => {
                                if let Some(npc) = self.npcs.iter_mut().find(|n| n.id == sess.npc_id)
                                {
                                    npc.friendship += delta;
                                }
                            }
                            DialogueEffect::GiveItem { item_id, count } => {
                                self.backpack.add_item(
                                    &item_id,
                                    count,
                                    ItemQuality::Normal,
                                    &self.item_registry,
                                );
                            }
                        }
                    }
                    if sess.active {
                        self.active_dialogue = Some(sess);
                    }
                }
                Game2dAction::CheckWarp => {
                    if let Some(ppos) = self.physics.body_pos(self.player_body) {
                        if let Some(w) = check_warp(&self.warps, &self.current_map, ppos).cloned() {
                            if self.zone_maps.contains_key(&w.to_map) {
                                self.switch_zone(&w.to_map, Some(w.target_pos))?;
                            } else {
                                self.current_map = w.to_map;
                                self.physics.set_body_pos(self.player_body, w.target_pos)?;
                                if self.camera_fx_enabled {
                                    self.camera2d.snap_to(w.target_pos);
                                    self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
                                }
                            }
                        }
                    }
                }
                Game2dAction::InstantiatePrefab {
                    prefab,
                    name,
                    parent,
                    overrides,
                } => {
                    if !is_safe_relative(prefab) {
                        return Err(format!("game2d.prefab: unsafe path {prefab:?}"));
                    }
                    let pb = self.asset_source.read_bytes(prefab)?;
                    let pf = Prefab2D::from_json_bytes(&pb)?;
                    let pid = match parent {
                        None => None,
                        Some(ppath) => Some(
                            self.scene_tree
                                .find_by_path(ppath)
                                .ok_or_else(|| format!("game2d.prefab: parent {ppath:?} missing"))?,
                        ),
                    };
                    self.scene_tree.instantiate_prefab(
                        &pf,
                        Some(name),
                        pid,
                        overrides,
                        &mut self.signal_bus,
                    )?;
                }
                Game2dAction::TweenNode {
                    target,
                    prop,
                    from,
                    to,
                    duration,
                    trans,
                    ease,
                } => {
                    let tid = self
                        .scene_tree
                        .find_by_path(target)
                        .ok_or_else(|| format!("game2d.tween: target {target:?} missing"))?;
                    self.tween_mgr.create_tween(tid).tween_property(
                        tid,
                        prop.clone(),
                        from.clone(),
                        to.clone(),
                        *duration,
                        *trans,
                        *ease,
                    );
                }
                Game2dAction::PlayTrackAnim { name, backwards } => {
                    if *backwards {
                        self.track_anim_player.play_backwards(name)?;
                    } else {
                        self.track_anim_player.play(name)?;
                    }
                }
                Game2dAction::EmitSignal {
                    source,
                    signal,
                    payload,
                } => {
                    let sid = if source == "." {
                        NodeId::INVALID
                    } else {
                        self.scene_tree
                            .find_by_path(source)
                            .ok_or_else(|| format!("game2d.signal: source {source:?} missing"))?
                    };
                    self.signal_bus.emit(sid, signal, payload.clone());
                }
                Game2dAction::InjectInput {
                    keys_down,
                    keys_up,
                    wheel_dir,
                    dt,
                } => {
                    for k in keys_down {
                        self.input_state.set_key(k, true);
                    }
                    for k in keys_up {
                        self.input_state.set_key(k, false);
                    }
                    if *wheel_dir != 0 {
                        self.input_state.push_wheel_step(*wheel_dir);
                    }
                    self.input_state.step(*dt);
                    if self.input_state.consume_buffered("jump") {
                        self.jump(None);
                    }
                    let v = self.input_state.get_vector("move_left", "move_right", "move_up", "move_down");
                    self.step_player(v[0], v[1], *dt)?;
                }
                Game2dAction::InjectGamepad { snapshot, dt } => {
                    self.input_state.set_gamepad(snapshot.clone());
                    self.input_state.step(*dt);
                    if self.input_state.consume_buffered("jump") {
                        self.jump(None);
                    }
                    let v = self.input_state.get_vector("move_left", "move_right", "move_up", "move_down");
                    self.step_player(v[0], v[1], *dt)?;
                }
                Game2dAction::TriggerHotReload => {
                    let _ = self.hot_reload()?;
                }
                Game2dAction::SetPostFx { config } => {
                    self.postfx_cfg = config.clone();
                }
                Game2dAction::SetPropMaterialParams { prop_id, params } => {
                    if let Some(p) = self.props.iter_mut().find(|p| p.id == *prop_id) {
                        p.material_params = *params;
                    }
                }
                Game2dAction::PushTrailPoint { pos } => {
                    self.trail.push_point(*pos);
                }
                Game2dAction::MoveCamera { dx, dy } => {
                    self.cam.left += *dx;
                    self.cam.top += *dy;
                }
                Game2dAction::StepPlatformer {
                    ix,
                    jump,
                    drop_through,
                    steps,
                    dt,
                } => {
                    for i in 0..*steps {
                        self.elapsed_sec += *dt;
                        for mp in &mut self.moving_platforms {
                            mp.step(*dt);
                        }
                        if let Some(pb) = &mut self.platformer_body {
                            pb.step(
                                *dt,
                                *ix,
                                *jump && i == 0,
                                *drop_through && i == 0,
                                &self.solid_boxes,
                                &self.one_way_platforms,
                                &self.slopes,
                                &self.moving_platforms,
                            );
                            let ppos = pb.pos;
                            self.physics.set_body_pos(self.player_body, ppos)?;
                            if self.camera_fx_enabled {
                                self.camera2d.follow(ppos, *dt);
                                self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
                            }
                        }
                    }
                }
                Game2dAction::TriggerSpatialAudio { emitter_id } => {
                    if let Some(em) = self
                        .audio_emitters
                        .iter()
                        .find(|e| e.id == *emitter_id)
                        .cloned()
                    {
                        if !self.audio_engine.has_sound(&em.sound_key) {
                            let wav = build_dummy_wav_bytes(22050, 880);
                            self.audio_engine.load_bytes(&em.sound_key, wav)?;
                        }
                        let lpos = self
                            .platformer_body
                            .as_ref()
                            .map(|p| p.pos)
                            .or_else(|| self.physics.body_pos(self.player_body))
                            .unwrap_or([0.0, 0.0]);
                        let listener = AudioListener2d {
                            position: lpos,
                            pan_range: 6.0,
                        };
                        let sample = self.audio_engine.play_sfx_spatial(&em, listener, 1.0)?;
                        self.spatial_audio_samples.push((
                            em.id,
                            sample.volume,
                            sample.pan,
                        ));
                    }
                }
                Game2dAction::StepSkeletonIk {
                    skeleton_id,
                    upper_idx,
                    lower_idx,
                    target,
                    bend_sign,
                } => {
                    if let Some(sk) = self.skeletons.iter_mut().find(|s| s.id == *skeleton_id) {
                        TwoBoneIk2d::apply_to_skeleton(sk, *upper_idx, *lower_idx, *target, *bend_sign);
                        if let Some(tip) = sk.end_effector(*lower_idx) {
                            self.ik_end_effector_err =
                                (tip[0] - target[0]).hypot(tip[1] - target[1]);
                        }
                    }
                }
                Game2dAction::StepSkeletonFabrik {
                    skeleton_id,
                    chain,
                    target,
                    max_iters,
                } => {
                    if let Some(sk) = self.skeletons.iter_mut().find(|s| s.id == *skeleton_id) {
                        self.ik_end_effector_err =
                            FabrikIk2d::apply_to_chain(sk, chain, *target, *max_iters);
                    }
                }
                Game2dAction::StepNavCrowd { steps, dt } => {
                    let nav_ref = self.nav_region.as_ref();
                    let obs = &self.nav_obstacles;
                    if let Some(crowd) = &mut self.rvo_crowd {
                        for _ in 0..*steps {
                            self.elapsed_sec += *dt;
                            crowd.step_with_obstacles(*dt, nav_ref, obs);
                        }
                    }
                }
                Game2dAction::AdvanceRichText { dt, skip } => {
                    self.elapsed_sec += *dt;
                    if let Some(rt) = &mut self.rich_text {
                        if *skip {
                            rt.skip();
                        } else {
                            rt.step(*dt);
                        }
                    }
                }
                Game2dAction::SetLocale { locale, text_key } => {
                    self.i18n.set_locale(locale)?;
                    self.refresh_trades();
                    self.sync_inventory_slots();
                    self.sync_vitals_ui();
                    let k = text_key
                        .clone()
                        .or_else(|| self.rich_text_key.clone());
                    if let Some(key) = k {
                        let txt = self.i18n.tr(&key);
                        self.rich_text_key = Some(key);
                        self.rich_text =
                            Some(RichTextLabelState::new(txt, [0.95, 0.96, 1.0, 1.0], 24.0));
                    }
                }
                Game2dAction::StepCharacterBody {
                    move_x,
                    move_y,
                    jump,
                    dt,
                    steps,
                } => {
                    for i in 0..*steps {
                        self.elapsed_sec += *dt;
                        self.physics.step(*dt);
                        if let Some(cb) = &mut self.character_body {
                            cb.velocity[0] = *move_x;
                            if cb.config.motion_mode == MotionMode2d::Floating {
                                cb.velocity[1] = *move_y;
                            }
                            if *jump && i == 0 {
                                cb.queue_jump();
                            }
                            cb.move_and_slide(&mut self.physics, *dt)?;
                            let events = self.physics.step_area_overlaps();
                            self.area_enter_events +=
                                events.into_iter().filter(|e| e.entered).count();
                            if self.camera_fx_enabled {
                                self.camera2d.follow(cb.pos, *dt);
                                self.cam = self.camera2d.to_tilemap_camera(self.cam.clear_color);
                            }
                        }
                    }
                }
                Game2dAction::ClickRichText { screen_x, screen_y } => {
                    if let Some(hit) = self
                        .last_rich_text_layout
                        .as_ref()
                        .and_then(|l| l.hit_test_url([*screen_x, *screen_y]))
                    {
                        self.clicked_url = Some(hit.to_string());
                    }
                }
                Game2dAction::SetCanvasGroupAlpha { alpha } => {
                    self.canvas_group.enabled = true;
                    self.canvas_group.modulate[3] = alpha.clamp(0.0, 1.0);
                }
                Game2dAction::SetDirectionalLight {
                    index,
                    direction,
                    intensity,
                    color,
                    shadow_enabled,
                } => {
                    if let Some(dl) = self.directional_lights.get_mut(*index) {
                        if let Some(d) = direction {
                            dl.direction = *d;
                        }
                        if let Some(inten) = intensity {
                            dl.intensity = *inten;
                        }
                        if let Some(c) = color {
                            dl.color = *c;
                        }
                        if let Some(se) = shadow_enabled {
                            dl.shadow_enabled = *se;
                        }
                    }
                }
                Game2dAction::StepGpuParticles { dt, steps } => {
                    if !self.gpu_particle_configs.is_empty() && self.gpu_particle_systems.is_empty() {
                        for cfg in &self.gpu_particle_configs {
                            let sys = GpuParticles2dSystem::new(gpu, target.format, cfg.clone())
                                .map_err(|e| format!("GpuParticles2dSystem: {e}"))?;
                            self.gpu_particle_systems.push(sys);
                        }
                    }
                    if self.gpu_sdf_enabled && self.gpu_sdf_pass.is_none() {
                        let mut sdf =
                            GpuSdf2dPass::new(gpu, 128).map_err(|e| format!("GpuSdf2dPass: {e}"))?;
                        let cam_rect = [
                            self.cam.left,
                            self.cam.top,
                            self.cam.width,
                            self.cam.height,
                        ];
                        sdf.rebuild(gpu, cam_rect, &self.occluders);
                        self.sdf_grid_size = sdf.grid_size();
                        self.gpu_sdf_pass = Some(sdf);
                    }
                    for _ in 0..*steps {
                        self.elapsed_sec += *dt;
                        for sys in &mut self.gpu_particle_systems {
                            sys.step_with_sdf(gpu, *dt, self.gpu_sdf_pass.as_ref());
                        }
                    }
                }
                Game2dAction::SetAnimTreeParam { name, value } => {
                    if let Some(tree) = &mut self.anim_tree {
                        tree.set_param(name, *value);
                    }
                }
                Game2dAction::TravelAnimState { state } => {
                    if let Some(tree) = &mut self.anim_tree {
                        tree.travel(state);
                    }
                }
                Game2dAction::StepAnimTree { dt, steps } => {
                    if let Some(tree) = &mut self.anim_tree {
                        let mut last_pose = None;
                        for _ in 0..*steps {
                            self.elapsed_sec += *dt;
                            last_pose = Some(tree.step(*dt));
                        }
                        if let Some(pose) = last_pose {
                            if let Some(skel) = self.skeletons.first_mut() {
                                for (bi, rot) in pose.bone_rotations {
                                    if let Some(b) = skel.bones.get_mut(bi) {
                                        b.local_angle_rad = rot;
                                        b.clamp_local_rot();
                                    }
                                }
                            }
                        }
                    }
                }
                Game2dAction::StepPathFollow { dt, steps } => {
                    let mut next_positions = Vec::with_capacity(self.path_followers.len());
                    for _ in 0..*steps {
                        self.elapsed_sec += *dt;
                        next_positions.clear();
                        for pf in &mut self.path_followers {
                            if let Some(path) = self.paths.iter_mut().find(|p| p.id == pf.path_id) {
                                let (pos, _) = pf.advance(*dt, &mut path.curve);
                                next_positions.push(pos);
                            }
                        }
                    }
                    if !next_positions.is_empty() {
                        self.path_follower_positions = next_positions;
                    }
                }
                Game2dAction::StepJiggle { dt, steps, wind } => {
                    for _ in 0..*steps {
                        self.elapsed_sec += *dt;
                        for jc in &mut self.jiggle_chains {
                            jc.step(*dt, *wind);
                        }
                    }
                }
                Game2dAction::StepSkeletonCcd {
                    skeleton_id,
                    chain,
                    target,
                    max_iters,
                } => {
                    if let Some(sk) = self.skeletons.iter_mut().find(|s| s.id == *skeleton_id) {
                        self.ik_end_effector_err =
                            CcdIk2d::apply_to_chain(sk, chain, *target, *max_iters);
                    }
                }
                Game2dAction::StepSpatialAudio { listener, dt } => {
                    self.elapsed_sec += *dt;
                    self.spatial_stream_tracks = self.audio_engine.step_spatial_streams(
                        AudioListener2d {
                            position: *listener,
                            pan_range: 6.0,
                        },
                        *dt,
                    );
                }
                Game2dAction::ToggleNavObstacle { id, active } => {
                    for o in &mut self.nav_obstacles {
                        if o.id == *id {
                            o.active = *active;
                        }
                    }
                    if let Some(map) = &mut self.nav_map {
                        for o in &mut map.obstacles {
                            if o.id == *id {
                                o.active = *active;
                            }
                        }
                    }
                }
                Game2dAction::QueryNavMapPath {
                    start,
                    goal,
                    layer_mask,
                } => {
                    if let Some(map) = &self.nav_map {
                        self.queried_nav_map_path = map.find_path(*start, *goal, *layer_mask);
                    } else if let Some(reg) = &self.nav_region {
                        self.queried_nav_map_path = reg.find_path(*start, *goal);
                    }
                }
                Game2dAction::ScriptStep { dx, dy, steps, dt } => {
                    for _ in 0..*steps {
                        self.step_scripted(*dx, *dy, *dt)?;
                    }
                    self.dispatch_node_scripts("update", "", 0)?;
                }
                Game2dAction::ScriptInteract { target_tile } => {
                    let _ = self.trigger_script_interact(*target_tile)?;
                }
                Game2dAction::ScriptCall {
                    func,
                    args_i32,
                    args_f32,
                } => {
                    use ace_av_core::contract::Value;
                    let mut vals = Vec::with_capacity(args_i32.len() + args_f32.len());
                    for &v in args_i32 {
                        vals.push(Value::I32(v));
                    }
                    for &v in args_f32 {
                        vals.push(Value::F32(v));
                    }
                    let res = if let Some(host) = &self.auto_script {
                        host.call_numeric(func, &vals)?
                    } else {
                        return Err("game2d.script_call: no auto_scripts configured".into());
                    };
                    self.script_call_results.insert(func.clone(), res);
                }
                Game2dAction::PreviewTrade { key, tier, direction, time } => {
                    self.preview_trade(key, *tier, *direction, *time)?;
                }
                Game2dAction::UiFocusMove { dir } => {
                    self.ui_focus_move(*dir);
                }
                Game2dAction::UiConfirm => {
                    let _ = self.ui_confirm()?;
                }
                Game2dAction::UiClick { px } => {
                    if self.has_browse_camera() {
                        self.world_pointer(WorldPointer::Cancel)?;
                    }
                    let _ = self.ui_click(*px)?;
                }
                Game2dAction::UiSetText { id, text } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_text(id, text.clone());
                    }
                }
                Game2dAction::UiSetProgress { id, value } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_progress(id, *value);
                    }
                }
                Game2dAction::UiSetVisible { id, visible } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_visible(id, *visible);
                    }
                }
                Game2dAction::SetViewport { width, height } => {
                    self.viewport = [(*width).max(16), (*height).max(16)];
                    target = OffscreenTarget::new(gpu, self.viewport[0], self.viewport[1])
                        .map_err(|e| format!("OffscreenTarget resize: {e}"))?;
                    if self.has_browse_camera() {
                        self.world_resize(self.viewport);
                    }
                }
                Game2dAction::SetStretchMode { mode, aspect } => {
                    self.stretch_mode = *mode;
                    self.stretch_aspect = *aspect;
                    if self.has_browse_camera() {
                        self.world_resize(self.viewport);
                    }
                }
                Game2dAction::SetBgmLayers { targets, fade_sec } => {
                    self.audio_engine.layered_bgm.transition_map(targets, *fade_sec);
                }
                Game2dAction::StepBgm { dt, steps } => {
                    for _ in 0..(*steps).max(1) {
                        let _ = self.audio_engine.step_layered_bgm(*dt);
                    }
                }
                Game2dAction::RunBatchBenchmark {
                    sprite_count,
                    atlas_count,
                } => {
                    let ac = (*atlas_count).max(1);
                    let mut batcher = CanvasBatcher2d::with_capacity(*sprite_count);
                    for i in 0..*sprite_count {
                        batcher.submit(CanvasItem2d {
                            layer: 0,
                            z_index: 0,
                            y_sort_key: 0.0,
                            atlas_id: format!("atlas_{}", i % ac),
                            material_id: 0,
                            blend_mode: SpriteBlendMode::Alpha,
                            rect: [
                                (i % 100) as f32 * 0.2,
                                (i / 100) as f32 * 0.2,
                                0.5,
                                0.5,
                            ],
                            uv: [0.0, 0.0, 1.0, 1.0],
                            tint: [1.0; 4],
                            rotation: 0.0,
                        });
                    }
                    let (_, stats) = batcher.flush_sorted(None);
                    self.last_batch_stats = stats;
                    self.benchmark_stats_locked = true;
                }
                Game2dAction::DispatchUiAction { action } => {
                    self.dispatch_ui_action(action)?;
                }
                Game2dAction::TriggerNodeInteract { arg } => {
                    self.trigger_node_interact(arg.as_deref().unwrap_or("e"))?;
                }
                Game2dAction::WarpZone { zone, spawn } => {
                    self.switch_zone(zone, *spawn)?;
                }
                Game2dAction::SelectHotbar { slot } => {
                    self.select_hotbar(*slot);
                }
                Game2dAction::SetSeason { season } => self.set_season(*season),
                Game2dAction::StepWeather { weather } => {
                    self.set_weather(*weather);
                }
                Game2dAction::TriggerFadeWarp { zone, spawn } => {
                    self.trigger_fade_warp(zone, *spawn);
                }
                Game2dAction::StepFishing {
                    hold_reel,
                    steps,
                    dt,
                } => {
                    for _ in 0..(*steps).max(1) {
                        self.step_fishing(*dt, *hold_reel);
                    }
                }
                Game2dAction::MeleeSwing { damage, range } => {
                    let _ = self.melee_swing(*damage, *range);
                }
                Game2dAction::UiScroll { px, delta_y } => {
                    let _ = self.ui_scroll(*px, *delta_y);
                }
                Game2dAction::UiTypeText { text } => {
                    for ch in text.chars() {
                        let _ = self.ui_type_char(ch)?;
                    }
                }
                Game2dAction::UiDragDrop { from_px, to_px } => {
                    let _ = self.ui_drag_drop(*from_px, *to_px)?;
                }
                Game2dAction::UiHover { px } => {
                    self.ui_hover(*px);
                }
                Game2dAction::SetMinimapEnabled { enabled } => {
                    let cfg = self.minimap_cfg.get_or_insert_with(Minimap2dConfig::default);
                    cfg.enabled = *enabled;
                }
                Game2dAction::SetIkTarget {
                    skeleton_id,
                    constraint_id,
                    target,
                    weight,
                } => {
                    self.set_ik_target_and_solve(skeleton_id, constraint_id, *target, *weight);
                }
                Game2dAction::PlayActionClip { clip_id, facing_x } => {
                    self.start_action_clip(clip_id, *facing_x);
                }
                Game2dAction::Capture { label } => {
                    if !is_safe_relative(&format!("{label}.png")) {
                        return Err(format!("game2d.capture: unsafe label {label:?}"));
                    }
                    let (delta, drawn) =
                        self.render_to_view(gpu, target.format, target.view())?;
                    let (png, _) = capture_png(gpu, &target)
                        .map_err(|e| format!("capture_png: {e}"))?;
                    let sha = sha256_hex(&png);
                    let png_path = resolve_safe_relative(out_dir, &format!("{label}.png"))?;
                    fs::write(&png_path, &png)
                        .map_err(|e| format!("write {}: {e}", png_path.display()))?;
                    captures.push(CaptureRecord {
                        label: label.clone(),
                        path: png_path.to_string_lossy().into_owned(),
                        sha256: sha,
                        rebuilt_chunks_delta: delta,
                        total_quads_drawn: drawn,
                    });
                }
            }
        }

        self.script_summary(captures)
    }

    /// Diagnostics for a stream that cannot render or mutate the legacy world.
    /// Uses exactly the same per-action dispatcher as the capture-capable path.
    pub fn fixed_action_report(&mut self, actions: &[Game2dAction]) -> Result<Game2dReport, String> {
        if !self.is_fixed() {
            return Err("fixed actions require fixed_v1".into());
        }
        for action in actions {
            if self.run_fixed_action(action).is_err() {
                break;
            }
        }
        self.script_summary(Vec::new())
    }

    fn script_summary(&mut self, captures: Vec<CaptureRecord>) -> Result<Game2dReport, String> {
        let player_pos = self.active_player_pos().unwrap_or([0.0, 0.0]);
        let active_particles: usize = self.emitters.values().map(|e| e.active_count()).sum();
        let camera_rect = [
            self.cam.left,
            self.cam.top,
            self.cam.width,
            self.cam.height,
        ];
        let npc_positions: BTreeMap<String, [f32; 2]> =
            self.npcs.iter().map(|n| (n.id.clone(), n.pos)).collect();
        let npc_paths_len: BTreeMap<String, usize> = self
            .npcs
            .iter()
            .map(|n| (n.id.clone(), n.current_path.len()))
            .collect();
        let machines_ready: Vec<String> = self
            .machines
            .iter()
            .filter(|m| m.ready)
            .map(|m| m.id.clone())
            .collect();
        Ok(Game2dReport {
            fixed: self.fixed_report(),
            builder: self.builder_view()?,
            title: self.title.clone(),
            raw_solid_tiles: self.raw_solid_tiles,
            merged_collider_count: self.merged_collider_count,
            autobump_footprints: self.autobump_footprints.clone(),
            player_pos,
            player_z: self.player_elev.z,
            peak_player_z: self.peak_player_z,
            triggered_sensors: self.triggered_sensors.iter().cloned().collect(),
            raycast_hits: self.raycast_hits.clone(),
            captures,
            anim_notifies: self.anim_notifies.clone(),
            active_particles,
            camera_rect,
            ambient_rgb: self.modulate.ambient,
            paper_doll_layers_drawn: self.paper_doll_layers_drawn,
            clock_text: self.clock.formatted_time(),
            gold: self.gold,
            current_map: self.current_map.clone(),
            inventory_counts: self.backpack.item_totals(),
            npc_positions,
            npc_paths_len,
            dialogue_flags: self.dialogue_flags.iter().cloned().collect(),
            machines_ready,
            save_verified: self.save_verified,
            scene_nodes: self.scene_tree.live_count(),
            signals_dispatched: self.signal_bus.history().to_vec(),
            active_tweens: self.tween_mgr.active_count(),
            anim_player_clip: self.track_anim_player.current_clip().map(str::to_string),
            hot_reload_count: self.hot_reload_count,
            input_vector: self.input_state.get_vector("move_left", "move_right", "move_up", "move_down"),
            shadow_occluder_count: self.occluders.len(),
            lit_normal_sprites_drawn: self.lit_normal_sprites_drawn,
            custom_material_sprites_drawn: self.custom_material_sprites_drawn,
            gpu_particle_count: self
                .gpu_particle_systems
                .iter()
                .map(|s| s.active_count())
                .sum(),
            vector_primitives_drawn: self.vector_primitives_drawn,
            postfx_enabled: self.postfx_cfg.enabled,
            platformer_on_floor: self.platformer_body.as_ref().is_some_and(|p| p.on_floor),
            platformer_on_slope: self.platformer_body.as_ref().is_some_and(|p| p.on_slope),
            platformer_carried_by: self
                .platformer_body
                .as_ref()
                .and_then(|p| p.carried_by.clone()),
            spatial_audio_samples: self.spatial_audio_samples.clone(),
            ik_end_effector_err: self.ik_end_effector_err,
            nav_path_len: self
                .nav_region
                .as_ref()
                .zip(self.rvo_crowd.as_ref())
                .and_then(|(nav, cr)| cr.agents.first().map(|ag| nav.find_path(ag.pos, ag.goal).len()))
                .unwrap_or(0),
            rvo_min_clearance: self
                .rvo_crowd
                .as_ref()
                .map(|cr| cr.min_pairwise_clearance())
                .unwrap_or(0.0),
            rich_text_visible: self
                .rich_text
                .as_ref()
                .map(|rt| rt.visible_count())
                .unwrap_or(0),
            rich_text_rendered: self
                .rich_text
                .as_ref()
                .map(|rt| rt.visible_text())
                .unwrap_or_default(),
            active_locale: self.i18n.active_locale.clone(),
            char_on_floor: self.character_body.as_ref().is_some_and(|c| c.on_floor),
            char_on_wall: self.character_body.as_ref().is_some_and(|c| c.on_wall),
            char_on_ceiling: self.character_body.as_ref().is_some_and(|c| c.on_ceiling),
            char_floor_normal: self
                .character_body
                .as_ref()
                .map(|c| c.floor_normal)
                .unwrap_or([0.0, 0.0]),
            char_wall_normal: self
                .character_body
                .as_ref()
                .map(|c| c.wall_normal)
                .unwrap_or([0.0, 0.0]),
            char_active_area_bus: self
                .character_body
                .as_ref()
                .and_then(|c| c.active_space.audio_bus.clone()),
            char_effective_gravity: self
                .character_body
                .as_ref()
                .map(|c| c.active_space.gravity)
                .unwrap_or([0.0, 0.0]),
            area_enter_events: self.area_enter_events,
            rich_text_glyphs_drawn: self.rich_text_glyphs_drawn,
            rich_text_line_count: self
                .last_rich_text_layout
                .as_ref()
                .map(|l| l.line_count)
                .unwrap_or(0),
            clicked_url: self.clicked_url.clone(),
            canvas_layer_count: self.canvas_layers.len(),
            canvas_group_alpha: self.canvas_group.modulate[3],
            back_buffer_copies: self
                .back_buffer_copy
                .as_ref()
                .map_or(0, |b| b.copy_count()),
            directional_light_count: self.directional_lights.len(),
            sdf_grid_size: self.sdf_grid_size,
            multimesh_drawn: self.multimesh_drawn,
            anim_tree_state: self
                .anim_tree
                .as_ref()
                .and_then(|t| t.active_state_name()),
            anim_tree_blend_weights: self
                .anim_tree
                .as_ref()
                .map(|t| t.last_weights.clone())
                .unwrap_or_default(),
            path_follower_positions: self.path_follower_positions.clone(),
            visible_notifiers_on_screen: self.visible_notifiers_on_screen,
            skinned_meshes_drawn: self.skinned_meshes_drawn,
            jiggle_tip_pos: self
                .jiggle_chains
                .first()
                .and_then(|j| j.nodes.last().map(|n| n.pos)),
            nav_map_path_len: self.queried_nav_map_path.len(),
            orca_agent_count: self.rvo_crowd.as_ref().map_or(0, |c| c.agents.len()),
            dsp_reverb_tail_rms: if self.dsp_bus_preset.is_some() {
                measure_reverb_tail_rms(44100)
            } else {
                0.0
            },
            dsp_lpf_attenuation_db: if self.dsp_bus_preset.is_some() {
                (-measure_lpf_attenuation_db(44100, 700.0, 5500.0)).max(0.0)
            } else {
                0.0
            },
            spatial_stream_tracks: self.spatial_stream_tracks.clone(),
            vfs_source_kind: self.asset_source.source_kind().to_string(),
            vfs_entry_count: self.asset_source.entry_count(),
            baked_physics_polys: self.baked_physics_polys.len(),
            baked_nav_polys: self.baked_nav_polys.len(),
            baked_occluder_polys: self.baked_occluder_polys.len(),
            scene_tile_instances: self.scene_tile_instances.len(),
            script_loaded: self.auto_script.is_some() || self.is_fixed(),
            script_module_count: self.auto_script.as_ref().map_or(0, |s| s.module_count()),
            script_entry_count: self.auto_script.as_ref().map_or(0, |s| s.entry_count()),
            script_ticks: self.script_ticks,
            script_state: self.script_state.clone(),
            script_commands_executed: self.script_commands_executed,
            script_call_results: self.script_call_results.clone(),
            ui_actions_triggered: self.ui_actions_triggered.clone(),
            ui_focused_id: self.ui_tree.as_ref().and_then(|t| t.focused_id.clone()),
            node_script_exports: self.node_script_exports.clone(),
            node_script_commands_executed: self.node_script_commands_executed,
            node_script_sfx_played: self.node_script_sfx_played.clone(),
            node_script_banner: self.node_script_banner.clone(),
            stretch_render_rect: compute_stretch_viewport(
                self.base_viewport,
                self.viewport,
                self.stretch_mode,
                self.stretch_aspect,
            )
            .render_rect_px,
            stretch_letterboxed: compute_stretch_viewport(
                self.base_viewport,
                self.viewport,
                self.stretch_mode,
                self.stretch_aspect,
            )
            .letterboxed,
            batch_items_submitted: self.last_batch_stats.submitted_items,
            batch_draw_calls: self.last_batch_stats.draw_calls,
            batch_savings_ratio: self.last_batch_stats.batch_savings_ratio,
            active_streamed_chunks: self
                .chunk_streamer
                .as_ref()
                .map_or(0, |cs| cs.active_chunks().len()),
            bgm_layer_weights: self.audio_engine.layered_bgm.weights(),
            zone_count: if self.zone_maps.is_empty() {
                1
            } else {
                self.zone_maps.len() + 1
            },
            visited_zones: self.visited_zones.iter().cloned().collect(),
            season: self.season.clone(),
            day: self.day,
            stamina: self.stamina,
            player_hp: self.player_hp,
            player_max_hp: self.player_max_hp(),
            items_consumed: self.items_consumed,
            pass_outs: self.pass_outs,
            selected_bag_slot: self.selected_bag_slot,
            is_dusk: self.is_dusk,
            livestock_count: self.livestock.animals.len(),
            livestock_collected: self.livestock_collected,
            artisan_station_count: self.artisan_workshop.stations.len(),
            artisan_collected: self.artisan_collected,
            cooked_dishes_count: self.cooked_dishes_count,
            active_buff_speed_mult: self.buff_tracker.speed_multiplier(),
            last_fair_score: self.last_fair_score,
            last_fair_rank: self.last_fair_rank.clone(),
            festival_star_tokens: self.festival_book.star_tokens,
            weather: format!("{:?}", self.clock.weather),
            hotbar_slot: self.hotbar_slot,
            farm_plots_count: self.farm_plots.len(),
            farm_harvested_count: self.farm_harvested_count,
            shipping_bin_value: self.shipping_bin_value(),
            floating_texts_spawned: self.floating_texts_spawned,
            sounds_loaded: self.sounds_loaded,
            disk_save_path: self.disk_save_path.clone(),
            npc_hearts: self
                .friendship_book
                .npcs
                .iter()
                .map(|(k, v)| (k.clone(), FriendshipBook::hearts(v.points)))
                .collect(),
            quests_completed: self.quest_log.completed_count(),
            quests_claimed: self.quests_claimed,
            shop_transactions: self.shop_transactions,
            dialogue_lines_shown: self.dialogue_lines_shown,
            fish_caught_count: self.fish_caught_count,
            fishing_phase: format!("{:?}", self.fishing.phase),
            enemies_defeated: self.enemies_defeated,
            loot_collected_count: self.loot_collected_count,
            mine_floor: self.mine_floor,
            script_kv: self.script_kv.clone(),
            last_script_error: self.fixed_error().map(str::to_owned).or_else(|| self.last_script_error.clone()),
            script_error_count: self.script_error_count + if self.fixed_error().is_some() { 1 } else { 0 },
            minimap_rendered: self.minimap_rendered,
            unified_ysort_items: self.unified_ysort_items,
            ui_drag_swaps: self.ui_drag_swaps,
            fixed_ticks: self.fixed_ticks,
            timers_fired: self.timers_fired,
            dynamic_lights_count: self.dynamic_lights.len(),
            node_kinematics_hits: self.node_kinematics_hits,
            signals_bridged_to_scripts: self.signals_bridged_to_scripts,
            audio_bus_volumes: BTreeMap::from([
                ("master".into(), self.audio_engine.bus_volume(AudioBus::Master)),
                ("bgm".into(), self.audio_engine.bus_volume(AudioBus::Bgm)),
                ("sfx".into(), self.audio_engine.bus_volume(AudioBus::Sfx)),
                ("ambience".into(), self.audio_engine.bus_volume(AudioBus::Ambience)),
                ("voice".into(), self.audio_engine.bus_volume(AudioBus::Voice)),
            ]),
            spatial_sfx_played: self.spatial_sfx_played,
            platformer_active: self.character_body.is_some() || self.platformer_body.is_some(),
            water_ripples_active: self.water_ripples.len(),
            foliage_culled_drawn: self.foliage_culled_drawn,
            occluded_props_count: self.occluded_props_count,
            active_lut_preset: format!("{:?}", self.postfx_cfg.lut_preset),
            fog_density: self.postfx_cfg.fog_density,
            bgm_duck_gain: self.audio_engine.bgm_duck_gain() as f32,
            randomized_sfx_played: self.randomized_sfx_played,
            surface_sfx_played: self.surface_sfx_played,
            hitstop_triggers: self.combat_time.hitstop_triggers,
            active_time_scale: self.combat_time.time_scale,
            combo_count: self.combat_ctrl.combo_count,
            max_combo_count: self.combat_ctrl.max_combo_count,
            parry_count: self.combat_ctrl.parry_count,
            perfect_dodges: self.combat_ctrl.perfect_dodges,
            crit_hits: self.crit_hits,
            telegraphs_shown: self.telegraphs_shown,
            afterimages_spawned: self.afterimages_spawned,
            slash_arcs_spawned: self.slash_arcs_spawned,
            active_statuses: self
                .player_statuses
                .iter()
                .map(|s| format!("player:{:?}", s.kind))
                .chain(self.enemies.iter().filter(|e| e.alive).flat_map(|e| {
                    let id = e.doc.id.clone();
                    e.statuses.iter().map(move |s| format!("{id}:{:?}", s.kind))
                }))
                .collect(),
            staggered_enemies: self
                .enemies
                .iter()
                .filter(|e| e.alive && e.ai_state == EnemyAiState::Staggered)
                .count(),
            dialogue_graph_nodes_visited: self.dialogue_runner.visited_nodes,
            dialogue_graph_active_emotion: self
                .dialogue_runner
                .current_node_id
                .as_ref()
                .map(|_| self.dialogue_runner.active_emotion.label().to_string()),
            dialogue_graph_last_voice: self.dialogue_runner.last_voice.clone(),
            quest_dag_active_stage: self.quest_dag_tracker.active_stage_map(),
            quest_dag_completed_count: self.quest_dag_tracker.completed_count(),
            quest_dag_waypoints_rendered: self.quest_dag_waypoints_rendered,
            skills_cast_count: self.skill_runtime.casts_count,
            skill_projectiles_hit: self.skill_projectiles_hit,
            equipped_items: self.equipment_loadout.equipped_ids(),
            active_set_bonuses: self
                .equipment_loadout
                .active_set_bonuses(&self.equipment_sets),
            effective_attack: self.effective_player_stats().attack,
            effective_defense: self.effective_player_stats().defense,
            loot_rolls_count: self.loot_roller.total_rolls,
            loot_pity_triggers: self.loot_roller.pity_triggers,
            loot_dropped_items: self.loot_dropped_items.clone(),
            balance_curves_evaluated: self.balance_curves_evaluated,
            combat_sim_trials_run: self.last_combat_sim.as_ref().map_or(0, |r| r.trials),
            combat_sim_last_win_rate: self.last_combat_sim.as_ref().map_or(0.0, |r| r.win_rate),
            combat_sim_last_avg_ttk: self.last_combat_sim.as_ref().map_or(0.0, |r| r.avg_ttk_sec),
            combat_sim_alerts: self
                .last_combat_sim
                .as_ref()
                .map(|r| r.alerts.clone())
                .unwrap_or_default(),
            economy_sim_days_run: self.last_economy_sim.as_ref().map_or(0, |r| r.days),
            economy_sim_final_gold: self.last_economy_sim.as_ref().map_or(0.0, |r| r.final_gold),
            economy_sim_alerts: self
                .last_economy_sim
                .as_ref()
                .map(|r| r.alerts.clone())
                .unwrap_or_default(),
            script3_state_keys: self.script3_state.total_keys(),
            script3_active_coros: self.script3_state.active_coros(),
            script3_calls_executed: self.script3_calls_executed,
            ik_stacks_solved: self.ik_stacks_solved,
            ik_max_err: self.ik_max_err,
            skinned_4bone_verts: self.skinned_assets.iter().map(|a| a.vertices.len()).sum(),
            action_clips_played: self.action_clips_played,
            root_motion_distance: self.root_motion_distance,
            action_vfx_cues_fired: self.action_vfx_cues_fired,
            action_hitbox_hits: self.action_hitbox_hits,
        })
    }
}
