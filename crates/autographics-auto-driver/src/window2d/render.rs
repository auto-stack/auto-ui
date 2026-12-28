//! Offscreen & window rendering pipeline for [Window2dSession].

use super::*;
use agp::renderer::sprite::SpriteStore;

impl Window2dSession {
    pub(super) fn new_tile_renderer(&self, gpu: &GpuDevice, format: wgpu::TextureFormat) -> Result<TileMapV2Renderer, String> {
        let mut r = TileMapV2Renderer::new(gpu, format, DEFAULT_TILEMAP_V2_CAPACITY)?;
        if self.ui_tree.as_ref().is_some_and(|t| t.skin.is_some()) {
            r.register_atlas_image(gpu, "__ui_solid", &ImageData {
                width: 4, height: 4, rgba: vec![255;64], source_sha256: sha256_hex(&[255;64]),
            })?;
        }
        Ok(r)
    }

    pub fn render_to_view(
        &mut self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        view: &wgpu::TextureView,
    ) -> Result<(u64, usize), String> {
        let builder = self.builder_view()?;
        let need_scene_rt = self.postfx_cfg.enabled || !self.refraction_props.is_empty();
        let mut postfx_opt = self.postfx_pass.take();
        if need_scene_rt {
            let mut p = if let Some(existing) = postfx_opt {
                existing
            } else {
                PostFx2dPass::new(gpu, format, self.viewport[0], self.viewport[1])
                    .map_err(|e| format!("PostFx2dPass: {e}"))?
            };
            p.ensure_size(gpu, self.viewport[0], self.viewport[1])
                .map_err(|e| format!("PostFx2dPass::ensure_size: {e}"))?;
            postfx_opt = Some(p);
        }
        let world_view: &wgpu::TextureView = if let Some(p) = postfx_opt.as_ref() {
            if need_scene_rt {
                p.scene_view()
            } else {
                view
            }
        } else {
            view
        };

        let mut renderer = self.renderer.take().map(Ok).unwrap_or_else(|| {
            let mut r = self.new_tile_renderer(gpu, format)?;
            for (atlas_id, img) in &self.atlas_images {
                r.register_atlas_image(gpu, atlas_id, img)?;
            }
            r.register_tileset_atlases_from_source(gpu, self.asset_source.as_ref(), self.map.tileset())?;
            Ok::<TileMapV2Renderer, String>(r)
        })?;
        let cam_rect = [self.cam.left, self.cam.top, self.cam.width, self.cam.height];
        renderer.set_tile_skin(self.tile_skin())?;
        let ppos_opt = self.active_player_pos();
        let player = ppos_opt
            .filter(|_| self.paper_doll.is_none())
            .map(|p| self.player_sprite(p));
        let shadows = self.ground_shadows(&renderer, player.as_ref())?;
        let ents = self.build_entities(player);
        let (grass_back, grass_front) = self.meadow_layers(ppos_opt);
        if !shadows.is_empty() && self.fx_pipeline.is_none() {
            self.fx_pipeline =
                Some(SpriteFxPipeline::new(gpu, format).map_err(|e| format!("SpriteFxPipeline: {e}"))?);
        }
        if self.multimesh_pipeline.is_none()
            && (!grass_back.is_empty()
                || !grass_front.is_empty()
                || !self.multimesh_instances.is_empty())
        {
            self.multimesh_pipeline = Some(
                MultiMesh2dPipeline::new(gpu, format)
                    .map_err(|e| format!("MultiMesh2dPipeline: {e}"))?,
            );
        }
        let ents = self.with_world_visuals(ents, &renderer, builder.as_ref())?;
        let trampler = ppos_opt.map(|[x, y]| {
            let pressure = (1.0 - self.player_elev.z / 0.45).clamp(0.0, 1.0);
            [x, y, 0.9, 0.32 * pressure]
        });
        if let Some(mm) = &mut self.multimesh_pipeline {
            mm.meadow_tone = match (self.living_world && self.environment.seasonal, self.clock.season) {
                (true, Season::Autumn) => [0.72, 0.],
                (true, Season::Winter) => [0.6, 0.92],
                _ => [0.; 2],
            };
        }
        let mut weather_wind;
        let wind = if self.living_world && matches!(self.clock.weather, Weather::Breeze | Weather::Rain) {
            weather_wind = self.environment.wind.clone();
            weather_wind.strength *= 1.65;
            weather_wind.gust = (weather_wind.gust + 0.18).min(1.);
            &weather_wind
        } else {
            &self.environment.wind
        };
        let draw_grass = |instances: &[MultiMesh2dInstance]| {
            let Some(mm) = &self.multimesh_pipeline else {
                return Ok(0);
            };
            mm.render_meadow(gpu, world_view, cam_rect, self.elapsed_sec,
                wind, instances, &[])
                .map_err(|e| format!("meadow: {e}"))
        };
        let mut grass_drawn = 0;
        let mut ground = |store: &SpriteStore| {
            grass_drawn = draw_grass(&grass_back)?;
            if let Some(fx) = self.fx_pipeline.as_ref().filter(|_| !shadows.is_empty()) {
                fx.set_ortho_camera_with(
                    gpu.queue(),
                    self.cam.left,
                    self.cam.left + self.cam.width,
                    self.cam.top + self.cam.height,
                    self.cam.top,
                    self.elapsed_sec,
                );
                fx.render_with(gpu.device(), gpu.queue(), world_view, &shadows, store)
                    .map_err(|e| format!("ground shadows: {e}"))?;
            }
            Ok(())
        };
        let before = renderer.rebuilt_chunks;
        let res = renderer.sync_and_render_with_ground(
            gpu,
            world_view,
            &mut self.map,
            &self.cam,
            self.elapsed_sec,
            &ents,
            if shadows.is_empty() && grass_back.is_empty() {
                None
            } else {
                Some(&mut ground)
            },
        );
        let delta = renderer.rebuilt_chunks - before;
        let mut drawn = renderer.total_quads_drawn + shadows.len();
        if let Err(e) = res {
            self.renderer = Some(renderer);
            self.postfx_pass = postfx_opt;
            return Err(e);
        }

        let atlas_sizes: BTreeMap<String, [u32; 2]> = renderer
            .atlas_sizes()
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        let atlas_sizes_hm: HashMap<String, [u32; 2]> = atlas_sizes
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        self.occluded_props_count = if let Some(ppos) = ppos_opt {
            self.props
                .iter()
                .filter(|pr| self.is_prop_occluding_player(pr, ppos))
                .count()
        } else {
            0
        };

        let mut fx_cmds: Vec<SpriteFxCmd> = Vec::new();
        for layer in &self.parallax_layers {
            if !layer.foreground {
                fx_cmds.extend(layer.build_cmds_at(cam_rect, self.elapsed_sec, &atlas_sizes_hm)?);
            }
        }
        for prop in &self.props {
            if Self::has_fx_prop(prop) {
                if let Some(&dims) = atlas_sizes.get(&prop.atlas) {
                    let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                    let alpha = if ppos_opt.is_some_and(|p| self.is_prop_occluding_player(prop, p)) {
                        0.38
                    } else {
                        1.0
                    };
                    fx_cmds.push(SpriteFxCmd {
                        center: prop.world_pos,
                        size: prop.size,
                        pivot: prop.pivot,
                        rotation: prop.rotation,
                        uv,
                        color: [1.0, 1.0, 1.0, alpha],
                        texture: prop.atlas.clone(),
                        blend_mode: prop.blend_mode,
                        effect: prop.effect.unwrap_or(SpriteEffect::None),
                    });
                }
            }
        }
        let effect = match self.player_hit_flash {
            Some((amt, color)) if amt > 0.0 => SpriteEffect::HitFlash { amount: amt, color },
            _ => SpriteEffect::None,
        };
        if let Some(ppos) = self.active_player_pos() {
            if let Some(rig) = &self.paper_doll {
                let sample = self
                    .anim_graph
                    .as_ref()
                    .and_then(|g| g.sample())
                    .unwrap_or(agp::render2d::anim2d::AnimSample {
                        state: "idle".into(),
                        facing: FacingDir::South,
                        frame_index: 0,
                        rect: self.player_doc.rect,
                        flip_x: false,
                        finished: false,
                    });
                let doll_cmds = rig.compose(
                    &sample,
                    ppos,
                    self.player_doc.size,
                    self.player_elev.z,
                    self.map.projection().elev_scale,
                    effect,
                    &atlas_sizes,
                )?;
                self.paper_doll_layers_drawn = doll_cmds.len();
                fx_cmds.extend(doll_cmds);
            } else if self.player_hit_flash.is_some() {
                let body = self.player_sprite(ppos);
                if let Some(&dims) = atlas_sizes.get(&body.atlas) {
                    let uv = frame_uv(body.rect, dims[0], dims[1], body.flip_x)?;
                    fx_cmds.push(SpriteFxCmd {
                        center: body.world_pos,
                        size: body.size,
                        pivot: [0.5, 0.5],
                        rotation: 0.0,
                        uv,
                        color: [1.0; 4],
                        texture: body.atlas,
                        blend_mode: SpriteBlendMode::Alpha,
                        effect,
                    });
                }
            }
        }
        for em in self.emitters.values() {
            if let Some(&dims) = atlas_sizes.get(&em.config.atlas) {
                fx_cmds.extend(em.emit_cmds(dims)?);
            }
        }
        if let Some(&dims) = atlas_sizes.get("pasture_festival") {
            use agp::gameplay2d::livestock::AnimalSpecies;
            for animal in self.livestock.animals_in_zone(&self.current_map) {
                let phase = animal.phase_offset();
                let bob = (self.elapsed_sec * 3.0 + phase).sin().abs() * 0.06;
                let frame = ((self.elapsed_sec * 3.0 + phase) as usize) % 2;
                let rect = match animal.species {
                    AnimalSpecies::Hen => {
                        if frame == 0 { [0, 0, 64, 64] } else { [64, 0, 64, 64] }
                    }
                    AnimalSpecies::Duck => {
                        if frame == 0 { [128, 0, 64, 64] } else { [192, 0, 64, 64] }
                    }
                    AnimalSpecies::Cow => {
                        if frame == 0 { [256, 0, 64, 64] } else { [320, 0, 64, 64] }
                    }
                    AnimalSpecies::Sheep | AnimalSpecies::Custom(_) => {
                        if frame == 0 { [64, 0, 64, 64] } else { [0, 0, 64, 64] }
                    }
                };
                let art = self.animal_icons.get(&animal.def_id);
                let (texture, rect, image_dims) = art.and_then(|ic| {
                    Some((ic.atlas.as_str(),ic.rect,*atlas_sizes.get(&ic.atlas)?))
                }).unwrap_or(("pasture_festival",rect,dims));
                if let Ok(uv) = frame_uv(rect, image_dims[0], image_dims[1], false) {
                    let side = if art.is_some() && matches!(animal.species, AnimalSpecies::Cow) {1.55} else {1.05};
                    if art.is_some() {
                        let mut foot = SpriteFxCmd::simple(
                            [animal.pos[0], animal.pos[1]+0.1], [0.68*side,0.18*side], uv,
                            [0.015,0.010,0.032,0.41], texture,
                        );
                        foot.effect = SpriteEffect::BlobShadow;
                        fx_cmds.push(foot);
                    }
                    fx_cmds.push(SpriteFxCmd {
                        center: [animal.pos[0], animal.pos[1] - side/3.0 - bob],
                        size: [side, side],
                        pivot: [0.5, 0.5],
                        rotation: 0.0,
                        uv,
                        color: [1.0; 4],
                        texture: texture.into(),
                        blend_mode: SpriteBlendMode::Alpha,
                        effect: SpriteEffect::None,
                    });
                }
                if animal.ready_produce.is_some() {
                    if let Ok(uv) = frame_uv([672, 0, 32, 32], dims[0], dims[1], false) {
                        fx_cmds.push(SpriteFxCmd {
                            center: [animal.pos[0], animal.pos[1] - 1.05 - bob],
                            size: [0.52, 0.52],
                            pivot: [0.5, 0.5],
                            rotation: 0.0,
                            uv,
                            color: [1.0, 0.96, 0.65, 1.0],
                            texture: "pasture_festival".into(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        });
                    }
                }
            }
            for station in self.artisan_workshop.stations_in_zone(&self.current_map) {
                if station.machine.ready {
                    let pulse = (self.elapsed_sec * 4.5).sin().abs() * 0.08;
                    if let Ok(uv) = frame_uv([672, 0, 32, 32], dims[0], dims[1], false) {
                        fx_cmds.push(SpriteFxCmd {
                            center: [station.pos[0], station.pos[1] - 1.05 - pulse],
                            size: [0.55, 0.55],
                            pivot: [0.5, 0.5],
                            rotation: 0.0,
                            uv,
                            color: [1.0, 0.92, 0.45, 1.0],
                            texture: "pasture_festival".into(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        });
                    }
                }
            }
        }
        let mut unified_ysort: Vec<(i32, f32, SpriteFxCmd)> = Vec::new();
        for plot in &self.farm_plots {
            if plot.zone != self.current_map {
                continue;
            }
            let Some(cid) = &plot.crop_id else {
                continue;
            };
            let Some(def) = self.crop_defs.get(cid) else {
                continue;
            };
            if def.stages.is_empty() {
                continue;
            }
            let st_idx = plot.stage.saturating_sub(1).min(def.stages.len() - 1);
            let rect = def.stages[st_idx];
            if let Some(&dims) = atlas_sizes.get(&def.atlas) {
                if let Ok(uv) = frame_uv(rect, dims[0], dims[1], false) {
                    unified_ysort.push((
                        0,
                        plot.ty as f32 + 0.5,
                        SpriteFxCmd {
                            center: [plot.tx as f32 + 0.5, plot.ty as f32 + 0.35],
                            size: [1.22, 1.32],
                            pivot: [0.5, 0.5],
                            rotation: 0.0,
                            uv,
                            color: [1.0; 4],
                            texture: def.atlas.clone(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        },
                    ));
                }
            }
        }
        for aft in &self.afterimages {
            if let Some(&dims) = atlas_sizes.get(&aft.atlas) {
                if let Ok(uv) = frame_uv(aft.rect, dims[0], dims[1], false) {
                    let fade = (1.0 - aft.age / aft.max_age.max(1e-3)).clamp(0.0, 1.0);
                    unified_ysort.push((
                        0,
                        aft.world_pos[1] - 0.05,
                        SpriteFxCmd {
                            center: aft.world_pos,
                            size: aft.size,
                            pivot: [0.5, 0.5],
                            rotation: 0.0,
                            uv,
                            color: [aft.color[0], aft.color[1], aft.color[2], aft.color[3] * fade],
                            texture: aft.atlas.clone(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        },
                    ));
                }
            }
        }
        for e in &self.enemies {
            if !e.alive || e.doc.zone != self.current_map || e.doc.floor != self.mine_floor {
                continue;
            }
            if let Some(&dims) = atlas_sizes.get(&e.doc.atlas) {
                if let Ok(uv) = frame_uv(e.doc.rect, dims[0], dims[1], false) {
                    let effect = if e.hit_flash > 0.0 {
                        SpriteEffect::HitFlash {
                            amount: (e.hit_flash / 0.18).clamp(0.0, 1.0),
                            color: [1.0, 0.35, 0.35],
                        }
                    } else {
                        SpriteEffect::None
                    };
                    unified_ysort.push((
                        0,
                        e.pos[1],
                        SpriteFxCmd {
                            center: [e.pos[0], e.pos[1] - e.doc.size[1] * 0.4],
                            size: e.doc.size,
                            pivot: [0.5, 0.5],
                            rotation: 0.0,
                            uv,
                            color: [1.0; 4],
                            texture: e.doc.atlas.clone(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect,
                        },
                    ));
                }
            }
        }
        for drop_item in &self.loot_drops {
            if let Some(&dims) = atlas_sizes.get(&drop_item.atlas) {
                if let Ok(uv) = frame_uv(drop_item.rect, dims[0], dims[1], false) {
                    let bob = (self.elapsed_sec * 3.5).sin() * 0.06;
                    unified_ysort.push((
                        0,
                        drop_item.pos[1],
                        SpriteFxCmd {
                            center: [drop_item.pos[0], drop_item.pos[1] - 0.18 + bob],
                            size: [0.75, 0.75],
                            pivot: [0.5, 0.5],
                            rotation: 0.0,
                            uv,
                            color: [1.0; 4],
                            texture: drop_item.atlas.clone(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        },
                    ));
                }
            }
        }
        let elev_scale = self.map.projection().elev_scale;
        for nid in self.scene_tree.iter_preorder() {
            let Some(node) = self.scene_tree.get(nid) else {
                continue;
            };
            if !node.world_visible || node.queued_for_free {
                continue;
            }
            if let NodeKind2D::Sprite2D {
                atlas,
                rect,
                size,
                pivot,
                flip_h,
                flip_v,
            } = &node.kind
            {
                if let Some(&dims) = atlas_sizes.get(atlas) {
                    let mut uv = frame_uv(*rect, dims[0], dims[1], *flip_h)?;
                    if *flip_v {
                        uv.swap(1, 3);
                    }
                    let y_sort_val = if node.y_sort_enabled {
                        node.world.position[1]
                    } else {
                        0.0
                    };
                    unified_ysort.push((
                        node.z_index,
                        y_sort_val,
                        SpriteFxCmd {
                            center: [
                                node.world.position[0],
                                node.world.position[1] - node.elevation * elev_scale,
                            ],
                            size: [
                                size[0] * node.world.scale[0],
                                size[1] * node.world.scale[1],
                            ],
                            pivot: *pivot,
                            rotation: node.world.rotation,
                            uv,
                            color: node.modulate,
                            texture: atlas.clone(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        },
                    ));
                }
            }
        }
        unified_ysort.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        self.unified_ysort_items = unified_ysort.len();
        fx_cmds.extend(unified_ysort.into_iter().map(|(_, _, cmd)| cmd));

        if !fx_cmds.is_empty() {
            let fx = if let Some(p) = self.fx_pipeline.take() {
                p
            } else {
                SpriteFxPipeline::new(gpu, format)
                    .map_err(|e| format!("SpriteFxPipeline: {e}"))?
            };
            fx.set_ortho_camera_with(
                gpu.queue(),
                self.cam.left,
                self.cam.left + self.cam.width,
                self.cam.top + self.cam.height,
                self.cam.top,
                self.elapsed_sec,
            );
            let r = fx.render_with(gpu.device(), gpu.queue(), world_view, &fx_cmds, renderer.store());
            self.fx_pipeline = Some(fx);
            r.map_err(|e| format!("fx render_with: {e}"))?;
            drawn += fx_cmds.len();
        }

        grass_drawn += draw_grass(&grass_front)?;
        if let Some(mm) = &self.multimesh_pipeline {
            grass_drawn += mm.render_interactive(
                gpu, world_view, cam_rect, self.elapsed_sec, self.multimesh_wind[0],
                self.multimesh_wind[1].max(0.1), &self.multimesh_instances, Some(renderer.store()),
                self.multimesh_atlas.as_deref(), trampler.as_slice(),
            ).map_err(|e| format!("multimesh: {e}"))?;
        }
        self.multimesh_drawn = grass_drawn;
        self.foliage_culled_drawn = grass_drawn;
        drawn += grass_drawn;

        // CanvasGroup2d flattened subtree pass (uniform alpha without overlap seams)
        if !self.canvas_group_props.is_empty() {
            let mut cg = if let Some(g) = self.canvas_group_pass.take() {
                g
            } else {
                CanvasGroup2dPass::new(gpu, format, self.viewport[0], self.viewport[1])
                    .map_err(|e| format!("CanvasGroup2dPass: {e}"))?
            };
            let group_view = cg
                .begin_group(gpu, self.viewport[0], self.viewport[1])
                .map_err(|e| format!("CanvasGroup2dPass::begin_group: {e}"))?;
            let mut grp_cmds = Vec::with_capacity(self.canvas_group_props.len());
            for prop in &self.canvas_group_props {
                if let Some(&dims) = atlas_sizes.get(&prop.atlas) {
                    let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                    grp_cmds.push(SpriteFxCmd {
                        center: prop.world_pos,
                        size: prop.size,
                        pivot: prop.pivot,
                        rotation: prop.rotation,
                        uv,
                        color: [1.0; 4],
                        texture: prop.atlas.clone(),
                        blend_mode: prop.blend_mode,
                        effect: prop.effect.unwrap_or(SpriteEffect::None),
                    });
                }
            }
            if !grp_cmds.is_empty() {
                let fx = if let Some(p) = self.fx_pipeline.take() {
                    p
                } else {
                    SpriteFxPipeline::new(gpu, format)
                        .map_err(|e| format!("SpriteFxPipeline: {e}"))?
                };
                fx.set_ortho_camera_with(
                    gpu.queue(),
                    self.cam.left,
                    self.cam.left + self.cam.width,
                    self.cam.top + self.cam.height,
                    self.cam.top,
                    self.elapsed_sec,
                );
                let r = fx.render_with(gpu.device(), gpu.queue(), group_view, &grp_cmds, renderer.store());
                self.fx_pipeline = Some(fx);
                r.map_err(|e| format!("canvas_group fx render_with: {e}"))?;
                drawn += grp_cmds.len();
            }
            let modulate = if self.canvas_group.enabled {
                self.canvas_group.modulate
            } else {
                [1.0, 1.0, 1.0, 1.0]
            };
            cg.composite_to(gpu, world_view, modulate);
            self.canvas_group_pass = Some(cg);
        }

        self.renderer = Some(renderer);

        if self.lighting_enabled
            || !self.directional_lights.is_empty()
            || !self.dynamic_lights.is_empty()
            || self.camera2d.fade_alpha > 0.001
        {
            let mut lp = if let Some(p) = self.lighting_pass.take() {
                p
            } else {
                Lighting2dPass::new(gpu, format, self.viewport[0], self.viewport[1])
                    .map_err(|e| format!("Lighting2dPass: {e}"))?
            };
            lp.ensure_size(gpu, self.viewport[0], self.viewport[1]);
            let fade = if self.camera2d.fade_alpha > 0.001 {
                Some((self.camera2d.fade_color, self.camera2d.fade_alpha))
            } else {
                None
            };
            let combined_lights: Vec<PointLight2d> = self
                .lights
                .iter()
                .chain(self.dynamic_lights.values())
                .filter(|l| l.z_min <= 0 && l.z_max >= 0)
                .cloned()
                .map(|mut l| {
                    l.intensity = l.effective_intensity(self.elapsed_sec);
                    l
                })
                .collect();
            let r = lp.apply_full(
                gpu,
                world_view,
                [self.cam.left, self.cam.top, self.cam.width, self.cam.height],
                &self.modulate,
                &combined_lights,
                &self.directional_lights,
                &self.occluders,
                fade,
            );
            self.lighting_pass = Some(lp);
            r.map_err(|e| format!("Lighting2dPass::apply_full: {e}"))?;
        }

        // Draw normal/specular-mapped props AFTER Lighting2dPass so they receive
        // directional lighting + shadows without double-darkening from the lightmap multiply.
        self.lit_normal_sprites_drawn = 0;
        let lit_props: Vec<&PropDoc> = self
            .props
            .iter()
            .filter(|p| Self::has_lit_prop(p))
            .collect();
        if !lit_props.is_empty() {
            let mut lit_pipe = if let Some(p) = self.lit_pipeline.take() {
                p
            } else {
                LitSprite2dPipeline::new(gpu, format)
                    .map_err(|e| format!("LitSprite2dPipeline: {e}"))?
            };
            let mut lit_cmds = Vec::with_capacity(lit_props.len());
            for prop in lit_props {
                let Some(&dims) = atlas_sizes.get(&prop.atlas) else {
                    continue;
                };
                let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                let mut normal_key = prop.normal_atlas.clone();
                if let Some(nk) = &normal_key {
                    if !lit_pipe.has_linear_texture(nk) {
                        if let Some(img) = self.atlas_images.get(nk) {
                            lit_pipe
                                .register_linear_texture(gpu, nk, img)
                                .map_err(|e| format!("lit normal register {nk}: {e}"))?;
                        }
                    }
                } else if let Some(strength) = prop.auto_normal_strength {
                    let nk = format!("__auto_norm_{}", prop.atlas);
                    if !lit_pipe.has_linear_texture(&nk) {
                        if let Some(img) = self.atlas_images.get(&prop.atlas) {
                            let norm_img = generate_normal_map_from_rgba(img, strength);
                            lit_pipe
                                .register_linear_texture(gpu, &nk, &norm_img)
                                .map_err(|e| format!("lit auto normal register {nk}: {e}"))?;
                        }
                    }
                    normal_key = Some(nk);
                }

                let mut spec_key = prop.specular_atlas.clone();
                if let Some(sk) = &spec_key {
                    if !lit_pipe.has_linear_texture(sk) {
                        if let Some(img) = self.atlas_images.get(sk) {
                            lit_pipe
                                .register_linear_texture(gpu, sk, img)
                                .map_err(|e| format!("lit specular register {sk}: {e}"))?;
                        }
                    }
                } else if prop.auto_normal_strength.is_some() || prop.specular_strength.is_some() {
                    let sk = format!("__auto_spec_{}", prop.atlas);
                    if !lit_pipe.has_linear_texture(&sk) {
                        if let Some(img) = self.atlas_images.get(&prop.atlas) {
                            let spec_img = generate_specular_map_from_rgba(img, 0.35);
                            lit_pipe
                                .register_linear_texture(gpu, &sk, &spec_img)
                                .map_err(|e| format!("lit auto spec register {sk}: {e}"))?;
                        }
                    }
                    spec_key = Some(sk);
                }

                let mut cmd = LitSprite2dCmd::new(prop.world_pos, prop.size, uv, &prop.atlas);
                cmd.pivot = prop.pivot;
                cmd.rotation = prop.rotation;
                cmd.normal_texture = normal_key;
                cmd.specular_texture = spec_key;
                cmd.normal_strength = prop.auto_normal_strength.unwrap_or(1.0);
                cmd.specular_strength = prop.specular_strength.unwrap_or(0.65);
                cmd.shininess = prop.shininess.unwrap_or(24.0);
                lit_cmds.push(cmd);
            }
            if !lit_cmds.is_empty() {
                lit_pipe.set_ortho_camera(
                    self.cam.left,
                    self.cam.left + self.cam.width,
                    self.cam.top + self.cam.height,
                    self.cam.top,
                );
                let ambient = if self.lighting_enabled {
                    self.modulate.ambient
                } else {
                    [1.0, 1.0, 1.0]
                };
                let renderer_ref = self
                    .renderer
                    .as_ref()
                    .ok_or_else(|| "window2d: renderer missing before lit_pipe".to_string())?;
                let mut combined_lights = self.lights.clone();
                combined_lights.extend(self.dynamic_lights.values().cloned());
                let lr = lit_pipe.render_with(
                    gpu,
                    world_view,
                    &lit_cmds,
                    ambient,
                    &combined_lights,
                    &self.occluders,
                    renderer_ref.store(),
                );
                self.lit_normal_sprites_drawn = lit_cmds.len();
                drawn += lit_cmds.len();
                self.lit_pipeline = Some(lit_pipe);
                lr.map_err(|e| format!("LitSprite2dPipeline::render_with: {e}"))?;
            } else {
                self.lit_pipeline = Some(lit_pipe);
            }
        }

        // Custom WGSL material props
        self.custom_material_sprites_drawn = 0;
        let mat_props: Vec<PropDoc> = self
            .props
            .iter()
            .filter(|p| Self::has_custom_mat_prop(p))
            .cloned()
            .collect();
        if !mat_props.is_empty() {
            let store_opt = self.renderer.as_ref().map(|r| r.store());
            if let Some(store) = store_opt {
                for prop in &mat_props {
                    let Some(src) = &prop.custom_material else {
                        continue;
                    };
                    let Some(&dims) = atlas_sizes.get(&prop.atlas) else {
                        continue;
                    };
                    if !self.custom_mat_cache.contains_key(src) {
                        let mat = CanvasMaterial2D::from_source(gpu, format, src, prop.blend_mode)
                            .map_err(|e| format!("CanvasMaterial2D: {e}"))?;
                        self.custom_mat_cache.insert(src.clone(), mat);
                    }
                    let mat = self.custom_mat_cache.get(src).unwrap();
                    let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                    let mut cmd = CanvasMaterialCmd::new(prop.world_pos, prop.size, uv, &prop.atlas);
                    cmd.pivot = prop.pivot;
                    cmd.rotation = prop.rotation;
                    cmd.params = prop.material_params;
                    mat.render_with(
                        gpu,
                        world_view,
                        cam_rect,
                        self.elapsed_sec,
                        &[cmd],
                        store,
                        None,
                    )
                    .map_err(|e| format!("CanvasMaterial2D::render_with: {e}"))?;
                    self.custom_material_sprites_drawn += 1;
                    drawn += 1;
                }
            }
        }

        // BackBufferCopy2d snapshot + ScreenRefraction props
        if !self.refraction_props.is_empty() {
            if let Some(p) = postfx_opt.as_ref() {
                let mut bbc = self.back_buffer_copy.take().unwrap_or_else(|| {
                    BackBufferCopy2d::new(gpu, format, self.viewport[0], self.viewport[1])
                });
                bbc.copy_from_texture(gpu, p.scene_texture(), self.viewport[0], self.viewport[1], None)
                    .map_err(|e| format!("BackBufferCopy2d: {e}"))?;
                if let Some(store) = self.renderer.as_ref().map(|r| r.store()) {
                    for prop in &self.refraction_props {
                        let Some(&dims) = atlas_sizes.get(&prop.atlas) else {
                            continue;
                        };
                        let src = prop
                            .custom_material
                            .clone()
                            .unwrap_or(CanvasMaterialSource::Preset {
                                preset: CanvasMaterialPreset::ScreenRefraction,
                            });
                        if !self.custom_mat_cache.contains_key(&src) {
                            let mat = CanvasMaterial2D::from_source(gpu, format, &src, prop.blend_mode)
                                .map_err(|e| format!("CanvasMaterial2D refraction: {e}"))?;
                            self.custom_mat_cache.insert(src.clone(), mat);
                        }
                        let mat = self.custom_mat_cache.get(&src).unwrap();
                        let uv = frame_uv(prop.rect, dims[0], dims[1], false)?;
                        let mut cmd =
                            CanvasMaterialCmd::new(prop.world_pos, prop.size, uv, &prop.atlas);
                        cmd.pivot = prop.pivot;
                        cmd.rotation = prop.rotation;
                        cmd.params = prop.material_params;
                        mat.render_with(
                            gpu,
                            world_view,
                            cam_rect,
                            self.elapsed_sec,
                            &[cmd],
                            store,
                            Some(bbc.view()),
                        )
                        .map_err(|e| format!("ScreenRefraction::render_with: {e}"))?;
                        self.custom_material_sprites_drawn += 1;
                        drawn += 1;
                    }
                }
                self.back_buffer_copy = Some(bbc);
            }
        }

        // Update SceneTree2D visibility notifiers against current camera
        let _ = self.scene_tree.update_visibility_notifiers(cam_rect, &mut self.signal_bus);
        self.scene_tree.sync_remote_transforms();
        self.visible_notifiers_on_screen = self
            .scene_tree
            .iter_preorder()
            .into_iter()
            .filter(|id| {
                self.scene_tree.get(*id).is_some_and(|n| match n.kind {
                    NodeKind2D::VisibleOnScreenNotifier2D { on_screen, .. }
                    | NodeKind2D::VisibleOnScreenEnabler2D { on_screen, .. } => on_screen,
                    _ => false,
                })
            })
            .count();

        // SkinnedMesh2d GPU textured triangles driven by Skeleton2d + AnimationTree + IkConstraintStack2d
        self.skinned_meshes_drawn = 0;
        if !self.skinned_assets.is_empty() {
            let sp = if let Some(p) = self.skinned_pipeline.take() {
                p
            } else {
                SkinnedMesh2dPipeline::new(gpu, format)
                    .map_err(|e| format!("SkinnedMesh2dPipeline: {e}"))?
            };
            let store_opt = self.renderer.as_ref().map(|r| r.store());
            for asset in &self.skinned_assets {
                if let Some(skel) = self.skeletons.iter().find(|s| s.id == asset.skeleton_id) {
                    let poses = skel.world_poses();
                    let verts = asset.deform(&poses);
                    sp.render_triangles(
                        gpu,
                        world_view,
                        cam_rect,
                        &verts,
                        &asset.indices,
                        store_opt,
                        asset.atlas.as_deref(),
                    );
                    self.skinned_meshes_drawn += 1;
                    drawn += 1;
                }
            }
            self.skinned_pipeline = Some(sp);
        }

        // Vector2d primitives (Polygon2d, Line2d, Trail2d + platformer shapes)
        let trails: Vec<&Trail2d> = if self.trail.is_empty() {
            Vec::new()
        } else {
            vec![&self.trail]
        };
        let mut draw_polys = self.polygons.clone();
        let mut draw_lines = self.lines.clone();
        for (pts, width, col) in &self.weapon_trails {
            if pts.len() >= 2 {
                draw_lines.push(Line2d {
                    points: pts.clone(),
                    width: *width,
                    color_start: [col[0].min(1.0), col[1].min(1.0), col[2].min(1.0), 0.15],
                    color_end: *col,
                    closed: false,
                });
            }
        }
        if self.platformer_body.is_some()
            || !self.solid_boxes.is_empty()
            || !self.one_way_platforms.is_empty()
            || !self.slopes.is_empty()
            || !self.moving_platforms.is_empty()
        {
            for b in &self.solid_boxes {
                draw_polys.push(Polygon2d {
                    points: vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]],
                    fill_color: [0.22, 0.28, 0.38, 1.0],
                    outline_width: 0.05,
                    outline_color: [0.48, 0.62, 0.80, 1.0],
                });
            }
            for ow in &self.one_way_platforms {
                draw_lines.push(Line2d {
                    points: vec![[ow.min_x, ow.top_y], [ow.max_x, ow.top_y]],
                    width: 0.14,
                    color_start: [0.98, 0.82, 0.28, 1.0],
                    color_end: [0.98, 0.82, 0.28, 1.0],
                    closed: false,
                });
            }
            for sl in &self.slopes {
                draw_polys.push(Polygon2d {
                    points: vec![sl.a, sl.b, [sl.b[0], sl.a[1].max(sl.b[1]) + 0.35], [sl.a[0], sl.a[1].max(sl.b[1]) + 0.35]],
                    fill_color: [0.25, 0.56, 0.38, 1.0],
                    outline_width: 0.06,
                    outline_color: [0.62, 0.95, 0.68, 1.0],
                });
            }
            for mp in &self.moving_platforms {
                let a = mp.aabb();
                draw_polys.push(Polygon2d {
                    points: vec![[a[0], a[1]], [a[2], a[1]], [a[2], a[3]], [a[0], a[3]]],
                    fill_color: [0.24, 0.78, 0.92, 1.0],
                    outline_width: 0.05,
                    outline_color: [0.85, 0.98, 1.0, 1.0],
                });
            }
        }
        if let Some(nmap) = &self.nav_map {
            for (ri, (_, reg)) in nmap.regions.iter().enumerate() {
                let fill = if ri % 2 == 0 {
                    [0.14, 0.44, 0.48, 0.35]
                } else {
                    [0.16, 0.38, 0.56, 0.35]
                };
                for tri in &reg.triangles {
                    draw_polys.push(Polygon2d {
                        points: tri.vertices.to_vec(),
                        fill_color: fill,
                        outline_width: 0.04,
                        outline_color: [0.35, 0.85, 0.88, 0.75],
                    });
                }
            }
            for link in &nmap.links {
                draw_lines.push(Line2d {
                    points: vec![link.start, link.end],
                    width: 0.14,
                    color_start: [0.98, 0.82, 0.22, 0.95],
                    color_end: [0.32, 0.96, 0.65, 0.95],
                    closed: false,
                });
            }
        } else if let Some(nav) = &self.nav_region {
            for tri in &nav.triangles {
                draw_polys.push(Polygon2d {
                    points: tri.vertices.to_vec(),
                    fill_color: [0.14, 0.44, 0.48, 0.35],
                    outline_width: 0.04,
                    outline_color: [0.35, 0.85, 0.88, 0.75],
                });
            }
            if let Some(crowd) = &self.rvo_crowd {
                if let Some(first_ag) = crowd.agents.first() {
                    let path = nav.find_path(first_ag.pos, first_ag.goal);
                    if path.len() >= 2 {
                        draw_lines.push(Line2d {
                            points: path,
                            width: 0.08,
                            color_start: [1.0, 0.86, 0.25, 0.95],
                            color_end: [1.0, 0.55, 0.18, 0.95],
                            closed: false,
                        });
                    }
                }
            }
        }
        for hole in &self.nav_polygon_holes {
            if hole.len() >= 3 {
                draw_polys.push(Polygon2d {
                    points: hole.clone(),
                    fill_color: [0.58, 0.14, 0.18, 0.72],
                    outline_width: 0.07,
                    outline_color: [1.0, 0.32, 0.26, 0.95],
                });
            }
        }
        for obs in &self.nav_obstacles {
            if !obs.active {
                continue;
            }
            let pts = if obs.vertices.len() >= 3 {
                obs.vertices.clone()
            } else {
                (0..10)
                    .map(|s| {
                        let a = std::f32::consts::TAU * (s as f32 / 10.0);
                        [obs.pos[0] + obs.radius * a.cos(), obs.pos[1] + obs.radius * a.sin()]
                    })
                    .collect()
            };
            draw_polys.push(Polygon2d {
                points: pts,
                fill_color: [0.85, 0.26, 0.18, 0.75],
                outline_width: 0.06,
                outline_color: [1.0, 0.82, 0.32, 0.98],
            });
        }
        if self.render_baked_tile_overlays {
            for poly in &self.baked_physics_polys {
                draw_polys.push(Polygon2d {
                    points: poly.clone(),
                    fill_color: [0.95, 0.42, 0.18, 0.35],
                    outline_width: 0.05,
                    outline_color: [1.0, 0.65, 0.22, 0.95],
                });
            }
            for np in &self.baked_nav_polys {
                draw_polys.push(Polygon2d {
                    points: np.vertices.clone(),
                    fill_color: [0.16, 0.72, 0.78, 0.32],
                    outline_width: 0.05,
                    outline_color: [0.35, 0.95, 0.92, 0.95],
                });
            }
            for poly in &self.baked_occluder_polys {
                draw_polys.push(Polygon2d {
                    points: poly.clone(),
                    fill_color: [0.58, 0.24, 0.82, 0.38],
                    outline_width: 0.05,
                    outline_color: [0.85, 0.52, 1.0, 0.95],
                });
            }
            for (_, pos) in &self.scene_tile_instances {
                draw_polys.push(Polygon2d {
                    points: vec![
                        [pos[0], pos[1] - 0.28],
                        [pos[0] + 0.28, pos[1]],
                        [pos[0], pos[1] + 0.28],
                        [pos[0] - 0.28, pos[1]],
                    ],
                    fill_color: [1.0, 0.86, 0.25, 0.85],
                    outline_width: 0.05,
                    outline_color: [1.0, 1.0, 1.0, 0.95],
                });
            }
        }
        if self.queried_nav_map_path.len() >= 2 {
            draw_lines.push(Line2d {
                points: self.queried_nav_map_path.clone(),
                width: 0.12,
                color_start: [1.0, 0.90, 0.24, 0.98],
                color_end: [1.0, 0.42, 0.14, 0.98],
                closed: false,
            });
        }
        if let Some(crowd) = &self.rvo_crowd {
            for (idx, ag) in crowd.agents.iter().enumerate() {
                let mut ring = Vec::with_capacity(8);
                for s in 0..8 {
                    let ang = std::f32::consts::TAU * (s as f32 / 8.0);
                    ring.push([
                        ag.pos[0] + ag.radius * ang.cos(),
                        ag.pos[1] + ag.radius * ang.sin(),
                    ]);
                }
                let hue = if idx % 2 == 0 {
                    [0.32, 0.86, 0.98, 0.95]
                } else {
                    [0.98, 0.54, 0.32, 0.95]
                };
                draw_polys.push(Polygon2d {
                    points: ring,
                    fill_color: hue,
                    outline_width: 0.04,
                    outline_color: [1.0, 1.0, 1.0, 0.95],
                });
            }
        }
        for jc in &self.jiggle_chains {
            let pts = jc.points_with_anchor();
            if pts.len() >= 2 {
                draw_lines.push(Line2d {
                    points: pts,
                    width: jc.width,
                    color_start: jc.color,
                    color_end: [jc.color[0], jc.color[1] * 0.7, jc.color[2] * 0.7, jc.color[3]],
                    closed: false,
                });
            }
        }
        for path in &mut self.paths {
            let pts = path.curve.baked_points().to_vec();
            if pts.len() >= 2 {
                draw_lines.push(Line2d {
                    points: pts,
                    width: 0.05,
                    color_start: [0.42, 0.90, 0.98, 0.78],
                    color_end: [0.42, 0.90, 0.98, 0.78],
                    closed: false,
                });
            }
        }
        for pos in &self.path_follower_positions {
            let r = 0.22;
            draw_polys.push(Polygon2d {
                points: vec![
                    [pos[0], pos[1] - r],
                    [pos[0] + r, pos[1]],
                    [pos[0], pos[1] + r],
                    [pos[0] - r, pos[1]],
                ],
                fill_color: [1.0, 0.88, 0.28, 1.0],
                outline_width: 0.04,
                outline_color: [0.18, 0.14, 0.08, 1.0],
            });
        }
        for skel in &self.skeletons {
            for pose in skel.world_poses() {
                draw_lines.push(Line2d {
                    points: vec![pose.origin, pose.tip],
                    width: 0.14,
                    color_start: [0.98, 0.82, 0.28, 1.0],
                    color_end: [0.96, 0.42, 0.22, 1.0],
                    closed: false,
                });
                let r = 0.11;
                draw_polys.push(Polygon2d {
                    points: vec![
                        [pose.origin[0], pose.origin[1] - r],
                        [pose.origin[0] + r, pose.origin[1]],
                        [pose.origin[0], pose.origin[1] + r],
                        [pose.origin[0] - r, pose.origin[1]],
                    ],
                    fill_color: [1.0, 0.95, 0.82, 1.0],
                    outline_width: 0.03,
                    outline_color: [0.18, 0.16, 0.24, 1.0],
                });
            }
        }
        if !self.physics_body_visuals.is_empty()
            || self.physics.area_count() > 0
            || self.character_body.is_some()
        {
            for area in self.physics.area_specs() {
                if let Some(pts) = shape_outline_polygon(area.pos, &area.shape) {
                    draw_polys.push(Polygon2d {
                        points: pts,
                        fill_color: [0.16, 0.58, 0.86, 0.28],
                        outline_width: 0.06,
                        outline_color: [0.42, 0.90, 1.0, 0.88],
                    });
                }
            }
            for (spec, bid) in &self.physics_body_visuals {
                let pos = self.physics.body_pos(*bid).unwrap_or(spec.pos);
                if let Some(pts) = shape_outline_polygon(pos, &spec.shape) {
                    draw_polys.push(Polygon2d {
                        points: pts,
                        fill_color: [0.24, 0.30, 0.42, 1.0],
                        outline_width: 0.06,
                        outline_color: [0.58, 0.76, 0.96, 1.0],
                    });
                }
            }
            if let Some(cb) = &self.character_body {
                if let Some(pts) = shape_outline_polygon(
                    cb.pos,
                    &ColliderShape2d::Circle {
                        radius: self.player_doc.radius.max(0.24),
                    },
                ) {
                    draw_polys.push(Polygon2d {
                        points: pts,
                        fill_color: [0.98, 0.76, 0.26, 1.0],
                        outline_width: 0.06,
                        outline_color: [1.0, 0.96, 0.82, 1.0],
                    });
                }
            }
        }
        if self.rich_text.is_some() {
            let vw = self.viewport[0].max(320) as f32;
            let vh = self.viewport[1].max(240) as f32;
            let left_px = 40.0f32;
            let box_h_px = 108.0f32;
            let box_top_frac = (vh - box_h_px - 16.0) / vh;
            let box_bot_frac = (vh - 16.0) / vh;
            let box_l = self.cam.left + self.cam.width * (left_px / vw);
            let box_r = self.cam.left + self.cam.width * (1.0 - left_px / vw);
            let box_t = self.cam.top + self.cam.height * box_top_frac;
            let box_b = self.cam.top + self.cam.height * box_bot_frac;
            draw_polys.push(Polygon2d {
                points: vec![[box_l, box_t], [box_r, box_t], [box_r, box_b], [box_l, box_b]],
                fill_color: [0.05, 0.08, 0.15, 0.90],
                outline_width: 0.05,
                outline_color: [0.45, 0.78, 0.96, 0.95],
            });
        }
        if !self.environment_preview && self.current_map == "farm" && !self.crop_defs.is_empty() {
            let [ftx, fty] = self.facing_tile();
            let x0 = ftx as f32;
            let y0 = fty as f32;
            if self.ui_tree.as_ref().is_some_and(|t| t.skin.is_some()) {
                for (x,y,dx,dy) in [(0.,0.,1.,1.),(1.,0.,-1.,1.),(0.,1.,1.,-1.),(1.,1.,-1.,-1.)] {
                    let (x,y) = (x0+x+dx*0.05,y0+y+dy*0.05);
                    for (width,color) in [(0.085,[0.08,0.040,0.014,0.72]),(0.046,[1.,0.85,0.27,0.98])] {
                        draw_lines.push(Line2d {
                            points:vec![[x+dx*0.23,y],[x,y],[x,y+dy*0.23]],width,
                            color_start:color,color_end:color,closed:false,
                        });
                    }
                }
            } else {
                draw_lines.push(Line2d {
                    points: vec![[x0, y0], [x0 + 1.0, y0], [x0 + 1.0, y0 + 1.0], [x0, y0 + 1.0]],
                    width: 0.06,
                    color_start: [0.98, 0.85, 0.25, 0.88],
                    color_end: [0.98, 0.85, 0.25, 0.88],
                    closed: true,
                });
            }
        }
        let is_indoor = self
            .zone_docs
            .get(&self.current_map)
            .is_some_and(|z| z.indoor);
        if self.living_world {
            self.draw_accents(&mut draw_lines);
            if !is_indoor {
                self.draw_atmosphere(&mut draw_lines, &mut draw_polys);
            }
        } else if !is_indoor && matches!(self.clock.weather, Weather::Rain | Weather::Snow) {
            let is_rain = self.clock.weather == Weather::Rain;
            let count = if is_rain { 48 } else { 32 };
            for i in 0..count {
                let fx = ((i as f32 * 0.618 + self.elapsed_sec * if is_rain { 0.32 } else { 0.08 }) % 1.0)
                    * self.cam.width
                    + self.cam.left;
                let fy = ((i as f32 * 0.377 + self.elapsed_sec * if is_rain { 1.45 } else { 0.35 }) % 1.0)
                    * self.cam.height
                    + self.cam.top;
                let dx = if is_rain { -0.18 } else { 0.06 };
                let dy = if is_rain { 0.52 } else { 0.14 };
                draw_lines.push(Line2d {
                    points: vec![[fx, fy], [fx + dx, fy + dy]],
                    width: if is_rain { 0.035 } else { 0.07 },
                    color_start: if is_rain {
                        [0.62, 0.82, 1.0, 0.62]
                    } else {
                        [0.95, 0.98, 1.0, 0.82]
                    },
                    color_end: if is_rain {
                        [0.50, 0.72, 0.96, 0.30]
                    } else {
                        [0.90, 0.95, 1.0, 0.55]
                    },
                    closed: false,
                });
            }
        }
        for e in &self.enemies {
            if !e.alive || e.doc.zone != self.current_map || e.doc.floor != self.mine_floor {
                continue;
            }
            if e.hp < e.doc.max_hp && e.doc.max_hp > 0 {
                let frac = (e.hp.max(0) as f32 / e.doc.max_hp as f32).clamp(0.0, 1.0);
                let bw = 1.05f32;
                let bh = 0.13f32;
                let bx = e.pos[0] - bw * 0.5;
                let by = e.pos[1] - e.doc.size[1] - 0.18;
                draw_polys.push(Polygon2d {
                    points: vec![[bx, by], [bx + bw, by], [bx + bw, by + bh], [bx, by + bh]],
                    fill_color: [0.08, 0.08, 0.12, 0.88],
                    outline_width: 0.02,
                    outline_color: [0.85, 0.85, 0.90, 0.80],
                });
                if frac > 0.01 {
                    let fw = bw * frac;
                    draw_polys.push(Polygon2d {
                        points: vec![[bx, by], [bx + fw, by], [bx + fw, by + bh], [bx, by + bh]],
                        fill_color: if frac > 0.45 {
                            [0.24, 0.85, 0.36, 0.95]
                        } else {
                            [0.92, 0.28, 0.25, 0.95]
                        },
                        outline_width: 0.0,
                        outline_color: [0.0; 4],
                    });
                }
            }
            if (e.doc.combat_profile.is_some() || e.ai_state == EnemyAiState::Staggered)
                && e.stats.poise_max > 0.0
            {
                let pfrac = (e.poise / e.stats.poise_max).clamp(0.0, 1.0);
                let bw = 1.05f32;
                let bx = e.pos[0] - bw * 0.5;
                let py = e.pos[1] - e.doc.size[1] - 0.03;
                draw_polys.push(Polygon2d {
                    points: vec![[bx, py], [bx + bw * pfrac.max(0.08), py], [bx + bw * pfrac.max(0.08), py + 0.07], [bx, py + 0.07]],
                    fill_color: if e.ai_state == EnemyAiState::Staggered {
                        [1.0, 0.86, 0.22, 0.96]
                    } else {
                        [0.35, 0.84, 1.0, 0.88]
                    },
                    outline_width: 0.0,
                    outline_color: [0.0; 4],
                });
            }
        }
        self.draw_trade_fx(&mut draw_lines, &mut draw_polys);
        let tool_swing = self.trade_pose().is_some_and(|(job, ..)| job == "combat");
        for arc in self.slash_arcs.iter().filter(|_| !tool_swing) {
            let fade = (1.0 - arc.age / arc.max_age.max(1e-3)).clamp(0.0, 1.0);
            let pts = arc.to_polygon_points(8);
            if pts.len() >= 3 {
                draw_polys.push(Polygon2d {
                    points: pts,
                    fill_color: [arc.color[0], arc.color[1], arc.color[2], arc.color[3] * fade],
                    outline_width: 0.03,
                    outline_color: [1.0, 0.95, 0.82, 0.85 * fade],
                });
            }
        }
        for tele in &self.telegraphs {
            let progress = (tele.age / tele.duration.max(1e-3)).clamp(0.05, 1.0);
            let outer_r = match tele.shape {
                TelegraphShape::Circle { radius } => radius,
                TelegraphShape::Rect { size } => size[0].max(size[1]) * 0.5,
                TelegraphShape::Cone { radius, .. } => radius,
            };
            let inner_r = outer_r * progress;
            let segs = 20usize;
            let mut outer_pts = Vec::with_capacity(segs);
            let mut inner_pts = Vec::with_capacity(segs);
            for i in 0..segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                outer_pts.push([tele.origin[0] + a.cos() * outer_r, tele.origin[1] + a.sin() * outer_r]);
                inner_pts.push([tele.origin[0] + a.cos() * inner_r, tele.origin[1] + a.sin() * inner_r]);
            }
            draw_polys.push(Polygon2d {
                points: inner_pts,
                fill_color: [1.0, 0.22, 0.18, 0.34],
                outline_width: 0.0,
                outline_color: [0.0; 4],
            });
            draw_lines.push(Line2d {
                points: outer_pts,
                width: 0.06,
                color_start: [1.0, 0.30, 0.24, 0.92],
                color_end: [1.0, 0.30, 0.24, 0.92],
                closed: true,
            });
        }
        for pr in &self.skill_projectiles {
            let segs = 10usize;
            let mut pts = Vec::with_capacity(segs);
            for i in 0..segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                pts.push([pr.pos[0] + a.cos() * pr.radius, pr.pos[1] + a.sin() * pr.radius]);
            }
            draw_polys.push(Polygon2d {
                points: pts,
                fill_color: pr.color,
                outline_width: 0.04,
                outline_color: [1.0, 1.0, 1.0, 0.92],
            });
        }
        for pulse in &self.skill_aoe_pulses {
            let frac = (pulse.age / pulse.max_age.max(1e-3)).clamp(0.1, 1.0);
            let r = pulse.radius * frac;
            let segs = 20usize;
            let mut pts = Vec::with_capacity(segs);
            for i in 0..segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                pts.push([pulse.origin[0] + a.cos() * r, pulse.origin[1] + a.sin() * r]);
            }
            let fade = (1.0 - frac).max(0.15);
            draw_polys.push(Polygon2d {
                points: pts.clone(),
                fill_color: [pulse.color[0], pulse.color[1], pulse.color[2], 0.26 * fade],
                outline_width: 0.06,
                outline_color: [pulse.color[0], pulse.color[1], pulse.color[2], 0.95 * fade],
            });
        }
        for (_wid, wpos) in self
            .quest_dag_tracker
            .active_waypoints(&self.quest_dag_defs, &self.current_map)
        {
            let s = 0.26;
            draw_polys.push(Polygon2d {
                points: vec![
                    [wpos[0], wpos[1] - s],
                    [wpos[0] + s, wpos[1]],
                    [wpos[0], wpos[1] + s],
                    [wpos[0] - s, wpos[1]],
                ],
                fill_color: [1.0, 0.86, 0.22, 0.88],
                outline_width: 0.04,
                outline_color: [1.0, 1.0, 0.85, 0.98],
            });
            self.quest_dag_waypoints_rendered += 1;
        }
        if !draw_lines.is_empty() || !draw_polys.is_empty() || !trails.is_empty() {
            let vp = if let Some(p) = self.vector_pipeline.take() {
                p
            } else {
                Vector2dPipeline::new(gpu, format).map_err(|e| format!("Vector2dPipeline: {e}"))?
            };
            self.vector_primitives_drawn =
                vp.render(gpu, world_view, cam_rect, &draw_lines, &draw_polys, &trails);
            self.vector_pipeline = Some(vp);
        } else {
            self.vector_primitives_drawn = 0;
        }

        // GPU SDF Rebuild + Compute Particle systems
        if self.gpu_sdf_enabled && self.gpu_sdf_pass.is_none() {
            let sdf = GpuSdf2dPass::new(gpu, 128).map_err(|e| format!("GpuSdf2dPass: {e}"))?;
            self.sdf_grid_size = sdf.grid_size();
            self.gpu_sdf_pass = Some(sdf);
        }
        if let Some(sdf) = &mut self.gpu_sdf_pass {
            sdf.rebuild(gpu, cam_rect, &self.occluders);
        }
        if !self.gpu_particle_configs.is_empty() && self.gpu_particle_systems.is_empty() {
            for cfg in &self.gpu_particle_configs {
                let mut sys = GpuParticles2dSystem::new(gpu, format, cfg.clone())
                    .map_err(|e| format!("GpuParticles2dSystem: {e}"))?;
                sys.step_with_sdf(gpu, 0.016, self.gpu_sdf_pass.as_ref());
                sys.step_with_sdf(gpu, 0.016, self.gpu_sdf_pass.as_ref());
                self.gpu_particle_systems.push(sys);
            }
        }
        for sys in &mut self.gpu_particle_systems {
            sys.step_with_sdf(gpu, 0.016, self.gpu_sdf_pass.as_ref());
            sys.render(gpu, world_view, cam_rect);
        }

        // Foreground parallax layers (e.g. drifting mist / clouds / light veil) after world/lighting
        if self.parallax_layers.iter().any(|l| l.foreground) {
            let mut fg_cmds: Vec<SpriteFxCmd> = Vec::new();
            for layer in &self.parallax_layers {
                if layer.foreground {
                    fg_cmds.extend(layer.build_cmds_at(cam_rect, self.elapsed_sec, &atlas_sizes_hm)?);
                }
            }
            if !fg_cmds.is_empty() {
                if let Some(store) = self.renderer.as_ref().map(|r| r.store()) {
                    let fx = if let Some(p) = self.fx_pipeline.take() {
                        p
                    } else {
                        SpriteFxPipeline::new(gpu, format)
                            .map_err(|e| format!("SpriteFxPipeline: {e}"))?
                    };
                    fx.set_ortho_camera_with(
                        gpu.queue(),
                        self.cam.left,
                        self.cam.left + self.cam.width,
                        self.cam.top + self.cam.height,
                        self.cam.top,
                        self.elapsed_sec,
                    );
                    let r = fx.render_with(gpu.device(), gpu.queue(), world_view, &fg_cmds, store);
                    self.fx_pipeline = Some(fx);
                    r.map_err(|e| format!("fg parallax render_with: {e}"))?;
                    drawn += fg_cmds.len();
                }
            }
        }

        // Final PostFX composite (WaterReflection + Ripples + Bloom + Fog + Vignette + Grading)
        if need_scene_rt {
            if let Some(p) = postfx_opt.as_ref() {
                let mut cfg = if self.postfx_cfg.enabled {
                    self.postfx_cfg.clone()
                } else {
                    PostFx2dConfig {
                        enabled: true,
                        bloom_enabled: false,
                        vignette_strength: 0.0,
                        saturation: 1.0,
                        contrast: 1.0,
                        temperature: 0.0,
                        ..Default::default()
                    }
                };
                if is_indoor || self.is_dusk || matches!(self.clock.weather, Weather::Rain | Weather::Snow) {
                    cfg.canopy_light = 0.;
                }
                if self.living_world && !is_indoor {
                    self.outdoor_grade(&mut cfg);
                }
                p.composite_with_ripples(gpu, view, cam_rect, self.elapsed_sec, &cfg, &self.water_ripples)
                    .map_err(|e| format!("PostFx2dPass::composite_with_ripples: {e}"))?;
            }
        }
        self.postfx_pass = postfx_opt;

        if self.environment_preview {
            return Ok((delta, drawn));
        }

        // Crisp NinePatchRect UI overlays rendered on top after PostFX
        if !self.nine_patches.is_empty() {
            let mut ui_cmds = Vec::new();
            for np in &self.nine_patches {
                if let Some(&dims) = atlas_sizes.get(&np.atlas) {
                    ui_cmds.extend(np.build_cmds(dims)?);
                }
            }
            if !ui_cmds.is_empty() {
                if let Some(store) = self.renderer.as_ref().map(|r| r.store()) {
                    let fx = if let Some(p) = self.fx_pipeline.take() {
                        p
                    } else {
                        SpriteFxPipeline::new(gpu, format)
                            .map_err(|e| format!("SpriteFxPipeline: {e}"))?
                    };
                    fx.set_ortho_camera_with(
                        gpu.queue(),
                        self.cam.left,
                        self.cam.left + self.cam.width,
                        self.cam.top + self.cam.height,
                        self.cam.top,
                        self.elapsed_sec,
                    );
                    let r = fx.render_with(gpu.device(), gpu.queue(), view, &ui_cmds, store);
                    self.fx_pipeline = Some(fx);
                    r.map_err(|e| format!("nine_patch render_with: {e}"))?;
                    drawn += ui_cmds.len();
                }
            }
        }

        // Real GPU CJK+Latin RichText glyph overlay rendered post-PostFX in pixel coordinates
        if let Some(rt) = &self.rich_text {
            let vw = self.viewport[0].max(320) as f32;
            let vh = self.viewport[1].max(240) as f32;
            let mut dyn_txt = if let Some(dt) = self.dynamic_text.take() {
                dt
            } else {
                DynamicTextRenderer::load_default_with_cjk(gpu, format, 22.0)
                    .map_err(|e| format!("DynamicTextRenderer: {e}"))?
            };
            let origin = [58.0f32, vh - 106.0f32];
            let max_w = (vw - 116.0).max(160.0);
            let spans = rt.visible_spans();
            let layout = layout_rich_text(&spans, origin, max_w, 28.0, self.elapsed_sec, |ch| {
                dyn_txt.measure_char(ch)
            });
            let quads = dyn_txt.build_rich_quads(gpu, &layout, &RichTextRenderStyle::default());
            dyn_txt.set_ortho_camera(gpu, 0.0, vw, vh, 0.0);
            dyn_txt.render(gpu, view, &quads);
            self.rich_text_glyphs_drawn = quads.len();
            self.last_rich_text_layout = Some(layout);
            self.dynamic_text = Some(dyn_txt);
            drawn += quads.len();
        } else {
            self.rich_text_glyphs_drawn = 0;
        }

        // Update live CanvasBatcher2d telemetry across props unless benchmark-locked.
        if !self.benchmark_stats_locked && !self.props.is_empty() {
            let mut batcher = CanvasBatcher2d::with_capacity(self.props.len());
            for prop in &self.props {
                batcher.submit(CanvasItem2d {
                    layer: 0,
                    z_index: 0,
                    y_sort_key: prop.foot_y,
                    atlas_id: prop.atlas.clone(),
                    material_id: u32::from(prop.custom_material.is_some()),
                    blend_mode: prop.blend_mode,
                    rect: [
                        prop.world_pos[0] - prop.size[0] * 0.5,
                        prop.world_pos[1] - prop.size[1] * 0.5,
                        prop.size[0],
                        prop.size[1],
                    ],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    tint: [1.0; 4],
                    rotation: prop.rotation,
                });
            }
            let (_, stats) = batcher.flush_sorted(Some(cam_rect));
            self.last_batch_stats = stats;
        }

        let vw = self.viewport[0].max(1) as f32;
        let vh = self.viewport[1].max(1) as f32;
        let stretch = compute_stretch_viewport(
            self.base_viewport,
            self.viewport,
            self.stretch_mode,
            self.stretch_aspect,
        );

        // Adaptive game UI tree overlay (`UiTree2d`, W2D-19) + stretch letterbox bars (W2D-21)
        let mut overlay_polys: Vec<Polygon2d> = Vec::new();
        if stretch.letterboxed {
            let [rx, ry, rw, rh] = stretch.render_rect_px;
            let bar_col = [0.03, 0.04, 0.06, 1.0];
            let push_bar = |out: &mut Vec<Polygon2d>, x0: f32, y0: f32, x1: f32, y1: f32| {
                if x1 - x0 > 0.5 && y1 - y0 > 0.5 {
                    out.push(Polygon2d {
                        points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                        fill_color: bar_col,
                        outline_width: 0.0,
                        outline_color: [0.0; 4],
                    });
                }
            };
            push_bar(&mut overlay_polys, 0.0, 0.0, rx, vh);
            push_bar(&mut overlay_polys, rx + rw, 0.0, vw, vh);
            push_bar(&mut overlay_polys, 0.0, 0.0, vw, ry);
            push_bar(&mut overlay_polys, 0.0, ry + rh, vw, vh);
        }

        let mut overlay_sprites: Vec<UiSpriteDraw> = Vec::new();
        let mut overlay_texts = Vec::new();
        let ui_modal = self.ui_tree.as_ref().is_some_and(|t| t.active_modal().is_some());
        let skinned = self.ui_tree.as_ref().is_some_and(|t| t.skin.is_some());
        let mut ui_text_color = [0.96, 0.95, 0.92, 1.0];
        if let Some(tree) = &self.ui_tree {
            ui_text_color = tree.theme.text_color;
            let use_logical =
                self.stretch_mode != StretchMode2d::Disabled
                    && self.stretch_aspect != StretchAspect2d::Expand;
            let (ui_vp, ox, oy, sx, sy) = if use_logical {
                (
                    stretch.logical_size,
                    stretch.render_rect_px[0],
                    stretch.render_rect_px[1],
                    stretch.scale[0],
                    stretch.scale[1],
                )
            } else {
                ([vw, vh], 0.0, 0.0, 1.0, 1.0)
            };
            let layout = tree.compute_layout(ui_vp);
            tree.validate_textures(&layout, &atlas_sizes)?;
            let (mut polys, mut sprites, mut texts) = tree.build_draw_list_with_sprites(&layout);
            if ox.abs() > 1e-4 || oy.abs() > 1e-4 || (sx - 1.0).abs() > 1e-4 || (sy - 1.0).abs() > 1e-4 {
                for p in &mut polys {
                    for pt in &mut p.points {
                        pt[0] = ox + pt[0] * sx;
                        pt[1] = oy + pt[1] * sy;
                    }
                    p.outline_width *= sx.min(sy);
                }
                for sp in &mut sprites {
                    sp.dst_px[0] = ox + sp.dst_px[0] * sx;
                    sp.dst_px[1] = oy + sp.dst_px[1] * sy;
                    sp.dst_px[2] *= sx;
                    sp.dst_px[3] *= sy;
                    if let Some(c) = &mut sp.clip_rect {
                        *c = [ox + c[0] * sx, oy + c[1] * sy, c[2] * sx, c[3] * sy];
                    }
                }
                for t in &mut texts {
                    t.pos[0] = ox + t.pos[0] * sx;
                    t.pos[1] = oy + t.pos[1] * sy;
                    t.max_w *= sx;
                    t.line_h *= sy;
                    if skinned { t.font_scale *= sx.min(sy); }
                    if let Some(c) = &mut t.clip_rect {
                        *c = [ox + c[0] * sx, oy + c[1] * sy, c[2] * sx, c[3] * sy];
                    }
                }
            }
            overlay_polys.extend(polys);
            overlay_sprites = sprites;
            overlay_texts = texts;
        }
        if !ui_modal && self.fishing.phase != FishingPhase::Idle {
            let bx = vw - 92.0;
            let by = vh * 0.22;
            let bw = 28.0;
            let bh = vh * 0.46;
            overlay_polys.push(Polygon2d {
                points: vec![
                    [bx - 8.0, by - 8.0],
                    [bx + bw + 20.0, by - 8.0],
                    [bx + bw + 20.0, by + bh + 8.0],
                    [bx - 8.0, by + bh + 8.0],
                ],
                fill_color: [0.017, 0.112, 0.098, 0.96],
                outline_width: 2.0,
                outline_color: [0.96, 0.68, 0.25, 0.96],
            });
            overlay_polys.push(Polygon2d {
                points: vec![[bx, by], [bx + bw, by], [bx + bw, by + bh], [bx, by + bh]],
                fill_color: [0.10, 0.18, 0.30, 0.95],
                outline_width: 1.0,
                outline_color: [0.30, 0.55, 0.80, 0.85],
            });
            // FishingMiniGame measures bar_pos from the bottom edge, not its centre.
            let bar_top = (1.0 - self.fishing.bar_pos - self.fishing.bar_height).clamp(0.0, 1.0);
            let bar_bot = (1.0 - self.fishing.bar_pos).clamp(0.0, 1.0);
            overlay_polys.push(Polygon2d {
                points: vec![
                    [bx + 2.0, by + bar_top * bh],
                    [bx + bw - 2.0, by + bar_top * bh],
                    [bx + bw - 2.0, by + bar_bot * bh],
                    [bx + 2.0, by + bar_bot * bh],
                ],
                fill_color: [0.28, 0.88, 0.42, 0.92],
                outline_width: 1.0,
                outline_color: [0.75, 1.0, 0.80, 0.95],
            });
            let fy = by + (1.0 - self.fishing.fish_pos.clamp(0.0, 1.0)) * bh;
            let fx = bx + bw * 0.5;
            overlay_polys.push(Polygon2d {
                points: vec![
                    [fx - 11., fy],
                    [fx - 5., fy - 5.],
                    [fx + 1., fy - 5.],
                    [fx + 5., fy - 1.],
                    [fx + 10., fy - 5.],
                    [fx + 10., fy + 5.],
                    [fx + 5., fy + 1.],
                    [fx + 1., fy + 5.],
                    [fx - 5., fy + 5.],
                ],
                fill_color: [0.98, 0.84, 0.24, 0.98],
                outline_width: 1.5,
                outline_color: [1.0, 1.0, 1.0, 0.95],
            });
            let px = bx + bw + 6.0;
            let pw = 8.0;
            let ph = bh * self.fishing.progress.clamp(0.0, 1.0);
            overlay_polys.push(Polygon2d {
                points: vec![[px, by], [px + pw, by], [px + pw, by + bh], [px, by + bh]],
                fill_color: [0.05, 0.08, 0.14, 0.90],
                outline_width: 0.0,
                outline_color: [0.0; 4],
            });
            if ph > 1.0 {
                overlay_polys.push(Polygon2d {
                    points: vec![
                        [px, by + bh - ph],
                        [px + pw, by + bh - ph],
                        [px + pw, by + bh],
                        [px, by + bh],
                    ],
                    fill_color: [0.95, 0.72, 0.18, 0.96],
                    outline_width: 0.0,
                    outline_color: [0.0; 4],
                });
            }
        }
        if self.fade_alpha > 0.01 {
            overlay_polys.push(Polygon2d {
                points: vec![[0.0, 0.0], [vw, 0.0], [vw, vh], [0.0, vh]],
                fill_color: [0.02, 0.02, 0.04, self.fade_alpha.clamp(0.0, 1.0)],
                outline_width: 0.0,
                outline_color: [0.0; 4],
            });
        }

        if let Some(cfg) = &self.minimap_cfg {
            if cfg.enabled && cfg.illustrated {
                self.minimap_rendered = false;
                if !ui_modal && self.fishing.phase == FishingPhase::Idle {
                    let (visible, waypoints) = self.illustrated_minimap(cfg, stretch, &mut overlay_polys);
                    self.minimap_rendered = visible;
                    self.quest_dag_waypoints_rendered += waypoints;
                }
            } else if cfg.enabled {
                self.minimap_rendered = true;
                let mw = cfg.anchor_px[2].max(96.0).min(vw * 0.35);
                let mh = cfg.anchor_px[3].max(72.0).min(vh * 0.35);
                let mx = if cfg.anchor_px[0] + mw <= vw - 4.0 {
                    cfg.anchor_px[0].max(4.0)
                } else {
                    (vw - mw - 14.0).max(4.0)
                };
                let my = cfg.anchor_px[1].clamp(4.0, (vh - mh - 4.0).max(4.0));
                overlay_polys.push(Polygon2d {
                    points: vec![[mx, my], [mx + mw, my], [mx + mw, my + mh], [mx, my + mh]],
                    fill_color: [0.06, 0.08, 0.12, 0.88],
                    outline_width: 2.0,
                    outline_color: [0.88, 0.74, 0.34, 0.96],
                });
                let (bmin, bmax) = find_occupied_bounds(&self.map);
                let (wx0, wy0, wx1, wy1) = if bmax[0] >= bmin[0] && bmax[1] >= bmin[1] {
                    (
                        bmin[0] as f32,
                        bmin[1] as f32,
                        (bmax[0] + 1) as f32,
                        (bmax[1] + 1) as f32,
                    )
                } else {
                    (0.0, 0.0, 24.0, 18.0)
                };
                let span_w = (wx1 - wx0).max(1.0);
                let span_h = (wy1 - wy0).max(1.0);
                let inner_pad = 6.0;
                let iw = (mw - inner_pad * 2.0).max(20.0);
                let ih = (mh - inner_pad * 2.0).max(20.0);
                let proj = |wx: f32, wy: f32| -> [f32; 2] {
                    let u = ((wx - wx0) / span_w).clamp(0.0, 1.0);
                    let v = ((wy - wy0) / span_h).clamp(0.0, 1.0);
                    [mx + inner_pad + u * iw, my + inner_pad + v * ih]
                };
                let dot = |polys: &mut Vec<Polygon2d>, p: [f32; 2], r: f32, fill: [f32; 4]| {
                    polys.push(Polygon2d {
                        points: vec![
                            [p[0] - r, p[1] - r],
                            [p[0] + r, p[1] - r],
                            [p[0] + r, p[1] + r],
                            [p[0] - r, p[1] + r],
                        ],
                        fill_color: fill,
                        outline_width: 0.0,
                        outline_color: [0.0; 4],
                    });
                };
                let step = (((wx1 - wx0).max(wy1 - wy0) / 36.0).ceil() as i32).max(1);
                for ty in (bmin[1]..=bmax[1]).step_by(step as usize) {
                    for tx in (bmin[0]..=bmax[0]).step_by(step as usize) {
                        let solid = (0..self.map.layers().len()).any(|li| {
                            self.map
                                .get_tile(li, tx, ty)
                                .and_then(|c| self.map.tileset().tile(c.tile_id))
                                .is_some_and(|d| d.solid)
                        });
                        if solid {
                            dot(
                                &mut overlay_polys,
                                proj(tx as f32 + 0.5, ty as f32 + 0.5),
                                2.0,
                                [0.56, 0.52, 0.48, 0.72],
                            );
                        }
                    }
                }
                if cfg.show_plots {
                    for plot in &self.farm_plots {
                        if plot.zone == self.current_map {
                            dot(
                                &mut overlay_polys,
                                proj(plot.tx as f32 + 0.5, plot.ty as f32 + 0.5),
                                2.0,
                                if plot.crop_id.is_some() {
                                    [0.36, 0.84, 0.36, 0.92]
                                } else {
                                    [0.62, 0.44, 0.24, 0.85]
                                },
                            );
                        }
                    }
                }
                if cfg.show_npcs {
                    for npc in &self.npcs {
                        dot(&mut overlay_polys, proj(npc.pos[0], npc.pos[1]), 2.8, [0.36, 0.88, 0.98, 0.96]);
                    }
                }
                if cfg.show_enemies {
                    for e in &self.enemies {
                        if e.alive && e.doc.zone == self.current_map && e.doc.floor == self.mine_floor {
                            dot(&mut overlay_polys, proj(e.pos[0], e.pos[1]), 2.8, [0.96, 0.28, 0.30, 0.96]);
                        }
                    }
                }
                if cfg.show_nodes {
                    for nid in self.scene_tree.iter_preorder() {
                        if let Some(n) = self.scene_tree.get(nid) {
                            if n.world_visible && !n.queued_for_free && matches!(n.kind, NodeKind2D::Sprite2D { .. }) {
                                dot(
                                    &mut overlay_polys,
                                    proj(n.world.position[0], n.world.position[1]),
                                    2.5,
                                    [0.98, 0.74, 0.24, 0.92],
                                );
                            }
                        }
                    }
                }
                let c0 = proj(self.cam.left, self.cam.top);
                let c1 = proj(self.cam.left + self.cam.width, self.cam.top + self.cam.height);
                overlay_polys.push(Polygon2d {
                    points: vec![[c0[0], c0[1]], [c1[0], c0[1]], [c1[0], c1[1]], [c0[0], c1[1]]],
                    fill_color: [0.35, 0.65, 0.95, 0.10],
                    outline_width: 1.0,
                    outline_color: [0.85, 0.94, 1.0, 0.72],
                });
                for (_wid, wpos) in self
                    .quest_dag_tracker
                    .active_waypoints(&self.quest_dag_defs, &self.current_map)
                {
                    let wp = proj(wpos[0], wpos[1]);
                    overlay_polys.push(Polygon2d {
                        points: vec![
                            [wp[0], wp[1] - 4.5],
                            [wp[0] + 4.5, wp[1]],
                            [wp[0], wp[1] + 4.5],
                            [wp[0] - 4.5, wp[1]],
                        ],
                        fill_color: [1.0, 0.88, 0.22, 1.0],
                        outline_width: 1.0,
                        outline_color: [0.15, 0.10, 0.02, 0.95],
                    });
                    self.quest_dag_waypoints_rendered += 1;
                }
                let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
                let pp = proj(ppos[0], ppos[1]);
                dot(&mut overlay_polys, pp, 4.0, [1.0, 0.95, 0.30, 1.0]);
            } else {
                self.minimap_rendered = false;
            }
        } else {
            self.minimap_rendered = false;
        }
        if !ui_modal && !self.dialogue_runner.finished && self.dialogue_runner.current_node_id.is_some() {
            let bw = (vw - 220.0).clamp(420.0, 920.0);
            let bx = (vw - bw) * 0.5;
            let by = if skinned { vh - 140.0 - 106.0*stretch.scale[1] } else {vh - 196.0};
            let bh = 110.0;
            let badge = if skinned { [0.98,0.65,0.21,1.] } else { self.dialogue_runner.active_emotion.badge_color() };
            overlay_polys.push(Polygon2d {
                points: vec![[bx, by], [bx + bw, by], [bx + bw, by + bh], [bx, by + bh]],
                fill_color: if skinned {[0.008,0.053,0.047,0.96]} else {[0.06, 0.08, 0.14, 0.93]},
                outline_width: 2.0,
                outline_color: badge,
            });
            overlay_polys.push(Polygon2d {
                points: vec![
                    [bx + 12.0, by + 12.0],
                    [bx + 76.0, by + 12.0],
                    [bx + 76.0, by + bh - 12.0],
                    [bx + 12.0, by + bh - 12.0],
                ],
                fill_color: [badge[0] * 0.35, badge[1] * 0.35, badge[2] * 0.35, 0.95],
                outline_width: 1.5,
                outline_color: badge,
            });
            if skinned {
                let key = format!("portrait.{}", self.dialogue_runner.active_speaker);
                if let Some((atlas,rect)) = self.npc_portraits.get(&self.i18n.tr(&key)) {
                    overlay_sprites.push(UiSpriteDraw {
                        atlas: atlas.clone(), rect: *rect, node_id:"__speaker".into(),
                        dst_px:[bx+8.,by+14.,74.,82.], color:[1.;4],clip_rect:None,
                    });
                }
            }
            let choice_hint = self
                .dialogue_runner
                .active_choices
                .iter()
                .take(2)
                .enumerate()
                .map(|(i, (_, c))| format!("[{}] {}", i + 1, self.expand_ui_template(&c.label)))
                .collect::<Vec<_>>()
                .join("   ");
            overlay_texts.push(agp::gameplay2d::UiTextDraw {
                node_id: "__dlg_graph_hdr".into(),
                bbcode: if skinned {
                    format!("[b][color=#FFD889]{}[/color][/b]",self.expand_ui_template(&self.dialogue_runner.active_speaker))
                } else { format!(
                    "[b][color=#FFD166]{}[/color][/b]  [{}]",
                    self.dialogue_runner.active_speaker,
                    self.dialogue_runner.active_emotion.label()
                ) },
                pos: [bx + 90.0, by + 12.0],
                max_w: bw - 106.0,
                line_h: 22.0,
                align: agp::gameplay2d::TextAlign2d::Left,
                font_scale: 0.95,
                clip_rect: None,
            });
            overlay_texts.push(agp::gameplay2d::UiTextDraw {
                node_id: "__dlg_graph_body".into(),
                bbcode: if choice_hint.is_empty() {
                    self.dialogue_runner.active_text.clone()
                } else {
                    format!("{}\n[color=#8CE8FF]{}[/color]", self.expand_ui_template(&self.dialogue_runner.active_text), choice_hint)
                },
                pos: [bx + 90.0, by + 40.0],
                max_w: bw - 106.0,
                line_h: 22.0,
                align: agp::gameplay2d::TextAlign2d::Left,
                font_scale: 0.88,
                clip_rect: None,
            });
        }
        if self.last_combat_sim.is_some() || self.last_economy_sim.is_some() {
            let cw = 336.0f32;
            let ch = 156.0f32;
            let cx = vw - cw - 16.0;
            let cy = if self.minimap_cfg.as_ref().is_some_and(|m| m.enabled) {
                206.0
            } else {
                68.0
            };
            let has_alert = self
                .last_combat_sim
                .as_ref()
                .is_some_and(|r| !r.alerts.is_empty())
                || self
                    .last_economy_sim
                    .as_ref()
                    .is_some_and(|r| !r.alerts.is_empty());
            let border = if has_alert {
                [1.0, 0.36, 0.34, 0.96]
            } else {
                [0.42, 0.92, 0.62, 0.96]
            };
            overlay_polys.push(Polygon2d {
                points: vec![[cx, cy], [cx + cw, cy], [cx + cw, cy + ch], [cx, cy + ch]],
                fill_color: [0.06, 0.08, 0.14, 0.92],
                outline_width: 2.0,
                outline_color: border,
            });
            let mut combat_line = None;
            if let Some(cs) = &self.last_combat_sim {
                let bx0 = cx + 12.0;
                let by0 = cy + 32.0;
                let bw = cw - 24.0;
                overlay_polys.push(Polygon2d {
                    points: vec![[bx0, by0], [bx0 + bw, by0], [bx0 + bw, by0 + 14.0], [bx0, by0 + 14.0]],
                    fill_color: [0.16, 0.20, 0.30, 0.95],
                    outline_width: 1.0,
                    outline_color: [0.45, 0.58, 0.78, 0.80],
                });
                let fill_w = (bw * cs.win_rate.clamp(0.0, 1.0)).max(2.0);
                let fill_col = if cs.alerts.is_empty() {
                    [0.36, 0.88, 0.52, 0.95]
                } else {
                    [0.96, 0.34, 0.32, 0.95]
                };
                overlay_polys.push(Polygon2d {
                    points: vec![[bx0, by0], [bx0 + fill_w, by0], [bx0 + fill_w, by0 + 14.0], [bx0, by0 + 14.0]],
                    fill_color: fill_col,
                    outline_width: 0.0,
                    outline_color: [0.0; 4],
                });
                combat_line = Some(format!(
                    "MC {}x Win:{:.0}% TTK:{:.1}s DPS:{:.0}",
                    cs.trials,
                    cs.win_rate * 100.0,
                    cs.avg_ttk_sec,
                    cs.avg_dps
                ));
            }
            let mut econ_line = None;
            if let Some(es) = &self.last_economy_sim {
                let px0 = cx + 12.0;
                let py0 = cy + 72.0;
                let pw = cw - 24.0;
                let ph = 52.0;
                overlay_polys.push(Polygon2d {
                    points: vec![[px0, py0], [px0 + pw, py0], [px0 + pw, py0 + ph], [px0, py0 + ph]],
                    fill_color: [0.09, 0.12, 0.20, 0.95],
                    outline_width: 1.0,
                    outline_color: [0.38, 0.52, 0.72, 0.75],
                });
                let max_g = es.peak_gold.max(100.0);
                let n = es.daily_series.len().max(1);
                let bar_w = (pw - 8.0) / (n as f32);
                let bar_col = if es.alerts.is_empty() {
                    [0.42, 0.88, 1.0, 0.92]
                } else {
                    [1.0, 0.42, 0.32, 0.94]
                };
                for (i, samp) in es.daily_series.iter().enumerate() {
                    let h = ((samp.gold / max_g) * (ph - 8.0)).clamp(2.0, ph - 8.0);
                    let x0 = px0 + 4.0 + i as f32 * bar_w;
                    let x1 = (x0 + (bar_w - 1.5).max(1.5)).min(px0 + pw - 4.0);
                    let y0 = py0 + ph - 4.0 - h;
                    let y1 = py0 + ph - 4.0;
                    overlay_polys.push(Polygon2d {
                        points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                        fill_color: bar_col,
                        outline_width: 0.0,
                        outline_color: [0.0; 4],
                    });
                }
                econ_line = Some(format!(
                    "Econ {}d Final:{:.0}g Peak:{:.0}g {}",
                    es.days,
                    es.final_gold,
                    es.peak_gold,
                    if es.alerts.is_empty() { "BALANCED" } else { "ALERT!" }
                ));
            }
            overlay_texts.push(agp::gameplay2d::UiTextDraw {
                node_id: "__p13_bal_hdr".into(),
                bbcode: format!(
                    "[b][color={}]{}[/color][/b]",
                    if has_alert { "#FF6B6B" } else { "#66E0A3" },
                    if has_alert {
                        "BALANCE SIM · ALERT"
                    } else {
                        "BALANCE SIM · BALANCED"
                    }
                ),
                pos: [cx + 12.0, cy + 8.0],
                max_w: cw - 24.0,
                line_h: 20.0,
                align: agp::gameplay2d::TextAlign2d::Left,
                font_scale: 0.85,
                clip_rect: None,
            });
            if let Some(cl) = combat_line {
                overlay_texts.push(agp::gameplay2d::UiTextDraw {
                    node_id: "__p13_bal_mc".into(),
                    bbcode: cl,
                    pos: [cx + 12.0, cy + 49.0],
                    max_w: cw - 24.0,
                    line_h: 18.0,
                    align: agp::gameplay2d::TextAlign2d::Left,
                    font_scale: 0.72,
                    clip_rect: None,
                });
            }
            if let Some(el) = econ_line {
                overlay_texts.push(agp::gameplay2d::UiTextDraw {
                    node_id: "__p13_bal_ec".into(),
                    bbcode: el,
                    pos: [cx + 12.0, cy + 128.0],
                    max_w: cw - 24.0,
                    line_h: 18.0,
                    align: agp::gameplay2d::TextAlign2d::Left,
                    font_scale: 0.72,
                    clip_rect: None,
                });
            }
        }
        if let Some(err) = &self.last_script_error {
            let bw = (vw - 380.0).clamp(320.0, 720.0);
            let bx = (vw - bw) * 0.5;
            let by = 68.0;
            overlay_polys.push(Polygon2d {
                points: vec![[bx, by], [bx + bw, by], [bx + bw, by + 34.0], [bx, by + 34.0]],
                fill_color: [0.44, 0.06, 0.08, 0.94],
                outline_width: 1.5,
                outline_color: [1.0, 0.38, 0.38, 0.98],
            });
            let short_err: String = err.chars().take(42).collect();
            overlay_texts.push(agp::gameplay2d::UiTextDraw {
                node_id: "__sandbox_err".into(),
                bbcode: format!("[b][color=#FFD2D2]Sandbox:[/color][/b] {short_err}"),
                pos: [bx + 10.0, by + 6.0],
                max_w: bw - 20.0,
                line_h: 20.0,
                align: agp::gameplay2d::TextAlign2d::Left,
                font_scale: 0.85,
                clip_rect: None,
            });
        }

        if let Some(hud) = builder.as_ref().filter(|_| !ui_modal) {
            self.builder_markers(hud, &mut overlay_polys);
            builder_hud::draw(self.viewport, hud, &mut overlay_polys, &mut overlay_sprites, &mut overlay_texts);
        }
        if !overlay_polys.is_empty() {
            if self.vector_pipeline.is_none() {
                self.vector_pipeline = Some(
                    Vector2dPipeline::new(gpu, format)
                        .map_err(|e| format!("Vector2dPipeline ui_tree: {e}"))?,
                );
            }
            if let Some(vp) = &self.vector_pipeline {
                vp.render(gpu, view, [0.0, 0.0, vw, vh], &[], &overlay_polys, &[]);
            }
            drawn += overlay_polys.len();
        }
        if !overlay_sprites.is_empty() {
            let mut ui_fx = Vec::new();
            for sp in &overlay_sprites {
                let mut dst = sp.dst_px;
                let mut rect = sp.rect;
                let mut clipped_uv = None;
                if let Some([cx, cy, cw, ch]) = sp.clip_rect {
                    let x0 = dst[0].max(cx);
                    let y0 = dst[1].max(cy);
                    let x1 = (dst[0] + dst[2]).min(cx + cw);
                    let y1 = (dst[1] + dst[3]).min(cy + ch);
                    if x1 <= x0 + 0.5 || y1 <= y0 + 0.5 {
                        continue;
                    }
                    let u0 = ((x0 - dst[0]) / dst[2].max(1.0)).clamp(0.0, 1.0);
                    let v0 = ((y0 - dst[1]) / dst[3].max(1.0)).clamp(0.0, 1.0);
                    let u1 = ((x1 - dst[0]) / dst[2].max(1.0)).clamp(0.0, 1.0);
                    let v1 = ((y1 - dst[1]) / dst[3].max(1.0)).clamp(0.0, 1.0);
                    // Rounding each clipped edge to whole texels can sample the
                    // adjacent region on small, scaled-up images.
                    use agp::gameplay2d::ui_layout::{ControlKind2d, TextureFit2d};
                    let precise = self.ui_tree.as_ref().is_some_and(|tree| {
                        matches!(tree.find(&sp.node_id).map(|n| &n.kind),
                            Some(ControlKind2d::TextureRect { fit, .. })
                                if tree.strict_textures || *fit != TextureFit2d::Square)
                    });
                    if precise {
                        clipped_uv = Some([u0, v0, u1, v1]);
                    } else {
                        let rx = rect[0].saturating_add((rect[2] as f32 * u0).round() as u32);
                        let ry = rect[1].saturating_add((rect[3] as f32 * v0).round() as u32);
                        let rw = (rect[2] as f32 * (u1 - u0)).round().max(1.0) as u32;
                        let rh = (rect[3] as f32 * (v1 - v0)).round().max(1.0) as u32;
                        rect = [rx, ry, rw, rh];
                    }
                    dst = [x0, y0, x1 - x0, y1 - y0];
                }
                if let Some(&dims) = atlas_sizes.get(&sp.atlas) {
                    if let Ok(mut uv) = frame_uv(rect, dims[0], dims[1], false) {
                        if let Some([u0, v0, u1, v1]) = clipped_uv {
                            let [x, y, r, b] = uv;
                            uv = [x + u0 * (r - x), y + v0 * (b - y),
                                  x + u1 * (r - x), y + v1 * (b - y)];
                        }
                        ui_fx.push(SpriteFxCmd {
                            center: [dst[0] + dst[2] * 0.5, dst[1] + dst[3] * 0.5],
                            size: [dst[2], dst[3]],
                            pivot: [0.5, 0.5],
                            rotation: 0.0,
                            uv,
                            color: sp.color,
                            texture: sp.atlas.clone(),
                            blend_mode: SpriteBlendMode::Alpha,
                            effect: SpriteEffect::None,
                        });
                    }
                }
            }
            if !ui_fx.is_empty() {
                if let Some(store) = self.renderer.as_ref().map(|r| r.store()) {
                    let fx = if let Some(p) = self.fx_pipeline.take() {
                        p
                    } else {
                        SpriteFxPipeline::new(gpu, format)
                            .map_err(|e| format!("SpriteFxPipeline ui_sprites: {e}"))?
                    };
                    fx.set_ortho_camera_with(gpu.queue(), 0.0, vw, vh, 0.0, self.elapsed_sec);
                    let r = fx.render_with(gpu.device(), gpu.queue(), view, &ui_fx, store);
                    self.fx_pipeline = Some(fx);
                    r.map_err(|e| format!("ui_sprites render_with: {e}"))?;
                    drawn += ui_fx.len();
                }
            }
        }
        if !overlay_texts.is_empty() || !self.floating_texts.is_empty() {
            let mut dyn_txt = if let Some(dt) = self.dynamic_text.take() {
                dt
            } else {
                DynamicTextRenderer::load_default_with_cjk(gpu, format, 22.0)
                    .map_err(|e| format!("DynamicTextRenderer ui_tree: {e}"))?
            };
            let mut all_quads = Vec::new();
            let style = RichTextRenderStyle::default();
            let clean = RichTextRenderStyle {outline_px:0.,shadow_offset:[0.,0.],..Default::default()};
            let light = RichTextRenderStyle {outline_px:0.,shadow_offset:[0.,1.2],..Default::default()};
            for td in &overlay_texts {
                let expanded = self.expand_ui_template(&td.bbcode);
                if expanded.is_empty() { continue; }
                let spans = parse_bbcode(&expanded, ui_text_color, 180.0);
                let sc = td.font_scale.clamp(0.4, 3.0);
                let mut tl = layout_rich_text(
                    &spans,
                    td.pos,
                    td.max_w / sc,
                    td.line_h / sc,
                    self.elapsed_sec,
                    |ch| dyn_txt.measure_char(ch),
                );
                use agp::gameplay2d::TextAlign2d;
                if !matches!(td.align, TextAlign2d::Left) {
                    let fraction = if td.align == TextAlign2d::Right {1.} else {0.5};
                    let mut line = tl.glyphs.as_mut_slice();
                    while let Some(first) = line.first() {
                        let n = line.iter().take_while(|g| (g.y-first.y).abs()<td.line_h/sc*0.5).count().max(1);
                        let (row, rest) = line.split_at_mut(n);
                        let last = &row[n-1];
                        let dx = (td.max_w/sc - (last.x + last.advance - td.pos[0])).max(0.) * fraction;
                        for glyph in row {glyph.x += dx;}
                        line = rest;
                    }
                }
                if skinned || td.node_id == "__builder_hud" {
                    // BBCode hex colors are authored in sRGB. The glyph shader
                    // expects linear ink on the sRGB output attachment.
                    for glyph in &mut tl.glyphs {
                        for channel in &mut glyph.color[..3] {
                            *channel = if *channel <= 0.04045 { *channel / 12.92 }
                                else { ((*channel + 0.055) / 1.055).powf(2.4) };
                        }
                    }
                }
                let text_style = if td.node_id == "__builder_hud" {
                    &clean
                } else if !skinned || (td.line_h / sc <= 18.1 && !td.node_id.starts_with("__")) {
                    &style
                } else if tl.glyphs.first().is_some_and(|g| g.color[0]+g.color[1]+g.color[2] < 1.6) {
                    &clean
                } else { &light };
                all_quads.extend(dyn_txt.build_rich_quads_scaled(
                    gpu,
                    &tl,
                    text_style,
                    td.pos,
                    sc,
                    td.clip_rect,
                ));
            }
            let [rx, ry, rw, rh] = if self.stretch_mode != StretchMode2d::Disabled
                && self.stretch_aspect != StretchAspect2d::Expand
            {
                stretch.render_rect_px
            } else {
                [0.0, 0.0, vw, vh]
            };
            let mut notices = Vec::<[f32; 4]>::new();
            for ft in self.floating_texts.iter().rev().filter(|_| !ui_modal) {
                let sx = rx + ((ft.pos[0] - self.cam.left) / self.cam.width.max(0.01)) * rw;
                let sy = ry + ((ft.pos[1] - self.cam.top) / self.cam.height.max(0.01)) * rh;
                let spans = parse_bbcode(&ft.text, ft.color, 180.0);
                if skinned {
                    let scale = stretch.scale[0].clamp(0.7,1.8)*0.78;
                    let tl = layout_rich_text(&spans, [0.,0.], 360., 25., self.elapsed_sec,
                        |ch|dyn_txt.measure_char(ch));
                    let w = tl.glyphs.iter().map(|g|g.x+g.advance).fold(0.,f32::max)*scale;
                    let h = tl.total_height*scale + 4.;
                    let x = (sx-w*0.5).clamp(rx+6., (rx+rw-w-6.).max(rx+6.));
                    let mut y = sy;
                    for _ in 0..notices.len() {
                        let Some(r) = notices.iter().find(|r| x<r[2] && x+w>r[0] && y<r[3] && y+h>r[1]) else {break};
                        y = r[1]-h;
                    }
                    notices.push([x,y,x+w,y+h]);
                    let mut q = dyn_txt.build_rich_quads_scaled(gpu,&tl,&style,[0.,0.],scale,None);
                    for glyph in &mut q {glyph.dst[0]+=x; glyph.dst[1]+=y;}
                    all_quads.extend(q);
                } else {
                    let tl = layout_rich_text(&spans, [sx-40.,sy], 180.,24.,self.elapsed_sec,|ch|dyn_txt.measure_char(ch));
                    all_quads.extend(dyn_txt.build_rich_quads(gpu,&tl,&style));
                }
            }
            if !all_quads.is_empty() {
                dyn_txt.set_ortho_camera(gpu, 0.0, vw, vh, 0.0);
                dyn_txt.render(gpu, view, &all_quads);
                drawn += all_quads.len();
            }
            self.dynamic_text = Some(dyn_txt);
        }

        Ok((delta, drawn))
    }
}
