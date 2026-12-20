//! Ground-plane shadows shared by the 2D player and Studio viewport.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowMode2d {
    Contact,
    Projected,
    Blob,
    #[default]
    Combined,
}

/// A scene preset or complete prop override. Length is displacement per
/// world-space unit of height. The angle is clockwise in screen degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shadow2d {
    pub mode: ShadowMode2d,
    pub angle: f32,
    pub length: f32,
    pub opacity: f32,
    pub softness: f32,
    pub contact_size: f32,
    pub contact_opacity: f32,
    pub follow_sun: bool,
}

impl Default for Shadow2d {
    fn default() -> Self {
        Self {
            mode: ShadowMode2d::Combined,
            angle: 29.05,
            length: 0.515,
            opacity: 0.52,
            softness: 1.0,
            contact_size: 1.0,
            contact_opacity: 0.45,
            follow_sun: false,
        }
    }
}

impl Shadow2d {
    /// Returns the projection vector and opacity. When following the sun,
    /// angle denotes the 06:00 direction. Shadows shorten at noon and
    /// rotate 120 degrees by 18:00. Only contact shadows remain after dark.
    pub fn projection(&self, time_of_day: f32, dusk: bool) -> ([f32; 2], f32) {
        let mut angle = self.angle;
        let mut length = self.length.clamp(0.0, 3.0);
        let mut opacity = self.opacity.clamp(0.0, 1.0);
        if self.follow_sun {
            let hour = if dusk { 18.0 } else { time_of_day * 24.0 };
            let day = ((hour - 6.0) / 12.0).clamp(0.0, 1.0);
            angle += 120.0 * day;
            length *= 1.0 - 0.58 * (std::f32::consts::PI * day).sin();
            opacity *= (7.0 - (hour - 12.0).abs()).clamp(0.0, 1.0);
        }
        if dusk {
            opacity *= 0.5;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        ([length * cos, length * sin], opacity)
    }

    fn projected(&self) -> bool {
        matches!(self.mode, ShadowMode2d::Projected | ShadowMode2d::Combined)
    }

    fn contact(&self) -> bool {
        self.mode != ShadowMode2d::Projected
            && self.contact_size > 0.0
            && self.contact_opacity > 0.0
    }

    fn push_projection(
        &self,
        cmds: &mut Vec<SpriteFxCmd>,
        mut sprite: SpriteFxCmd,
        foot_y: f32,
        (direction, opacity): ([f32; 2], f32),
    ) {
        if self.projected() && opacity > 0.0 && self.length > 0.0 {
            sprite.color = [0.014, 0.023, 0.052, opacity];
            sprite.effect = SpriteEffect::SunShadow {
                direction,
                foot_y,
                softness: self.softness,
            };
            cmds.push(sprite);
        }
    }

    fn push_contact(
        &self,
        cmds: &mut Vec<SpriteFxCmd>,
        sprite: &SpriteFxCmd,
        foot_y: f32,
        (scale, fade): (f32, f32),
    ) {
        if !self.contact() {
            return;
        }
        let [w, h] = sprite.size;
        let (effect, width, height) = if self.mode == ShadowMode2d::Blob {
            (
                SpriteEffect::BlobShadow,
                w * 0.85,
                (h * 0.24).clamp(0.16, 0.8),
            )
        } else {
            (SpriteEffect::ContactShadow, w, (h * 0.14).clamp(0.12, 0.55))
        };
        let size = self.contact_size.min(3.0) * scale;
        let mut contact = SpriteFxCmd::simple(
            [sprite.center[0], foot_y],
            [width * size, height * size],
            sprite.uv,
            [0.008, 0.013, 0.025, self.contact_opacity.min(1.0) * fade],
            &sprite.texture,
        );
        contact.effect = effect;
        cmds.push(contact);
    }
}

impl Window2dSession {
    // Keep artist-authored ovals on their existing draw path in scenes
    // without sun casters, and for multi-layer paper dolls.
    pub(super) fn player_shadow_managed(&self) -> bool {
        self.paper_doll.is_none()
            && self.player_doc.shadow_atlas.is_some()
            && self.player_doc.shadow_rect.is_some()
            && self
                .props
                .iter()
                .any(|p| p.cast_sun_shadow || p.shadow.is_some())
    }

    pub(super) fn ground_shadows(
        &self,
        renderer: &TileMapV2Renderer,
        player: Option<&TileMapV2Entity>,
    ) -> Result<Vec<SpriteFxCmd>, String> {
        let mut cmds = Vec::new();
        let scene = self.environment.shadow;
        let time = self.clock.time_of_day_01();
        // Studio's clock can be scrubbed independently of the dusk color tint.
        // Resolve this per caster, including overrides on a fixed-sun map.
        let project = |s: Shadow2d| {
            let (dir, mut alpha) = s.projection(time, self.is_dusk && !(self.environment_preview && s.follow_sun));
            if self.living_world && matches!(self.clock.weather, Weather::Snow | Weather::Rain)
                && !self.zone_docs.get(&self.current_map).is_some_and(|z| z.indoor) {
                alpha *= 0.32;
            }
            (dir, alpha)
        };
        let projection = project(scene);
        for prop in self
            .props
            .iter()
            .filter(|p| p.cast_sun_shadow || p.shadow.is_some())
        {
            let art = self.prop_sprite(prop);
            let Some(&dims) = renderer.atlas_sizes().get(&art.atlas) else {
                continue;
            };
            let (cfg, sun) = if let Some(custom) = prop.shadow {
                (custom, project(custom))
            } else {
                (scene, projection)
            };
            let [w, h] = prop.size;
            let x = prop.world_pos[0];
            let y = prop.foot_y;
            // Include casters whose silhouettes project into view from outside.
            let reach = (w + h) * (1.0 + cfg.length.max(cfg.contact_size).clamp(0.0, 3.0));
            if x + reach < self.cam.left
                || x - reach > self.cam.left + self.cam.width
                || y + reach < self.cam.top
                || y - reach > self.cam.top + self.cam.height
            {
                continue;
            }
            let mut sprite = SpriteFxCmd::from_atlas_rect(
                &art.atlas,
                dims,
                art.rect,
                art.world_pos,
                art.size,
                art.flip_x,
                [1.0; 4],
            )?;
            sprite.pivot = prop.pivot;
            sprite.rotation = prop.rotation;
            cfg.push_contact(&mut cmds, &sprite, y, (1.0, 1.0));
            cfg.push_projection(&mut cmds, sprite, y, sun);
        }

        for npc in self.npcs.iter().filter(|n| n.map_id == self.current_map) {
            let Some(body) = self.actor_sprite(&npc.id, npc.pos, npc.size) else { continue };
            let Some(&dims) = renderer.atlas_sizes().get(&body.atlas) else { continue };
            let sprite = SpriteFxCmd::from_atlas_rect(
                &body.atlas, dims, body.rect, body.world_pos, body.size, body.flip_x, [1.; 4],
            )?;
            scene.push_contact(&mut cmds, &sprite, body.foot_y, (1., 1.));
            scene.push_projection(&mut cmds, sprite, body.foot_y, projection);
        }
        let Some(body) = player.filter(|_| self.player_shadow_managed()) else {
            return Ok(cmds);
        };
        let Some(&dims) = renderer.atlas_sizes().get(&body.atlas) else {
            return Ok(cmds);
        };
        let (scale, fade) = project_shadow_scale(self.player_elev.z, 0.0);
        let sprite = SpriteFxCmd::from_atlas_rect(
            &body.atlas,
            dims,
            body.rect,
            body.world_pos,
            body.size,
            body.flip_x,
            [1.0; 4],
        )?;
        let foot = if self.living_world { body.foot_y } else { body.foot_y + body.size[1] * 0.05 };
        // In combined mode retain the authored oval and jump attenuation.
        let oval = self
            .player_doc
            .shadow_atlas
            .as_ref()
            .zip(self.player_doc.shadow_rect)
            .and_then(|(key, rect)| {
                renderer
                    .atlas_sizes()
                    .get(key)
                    .map(|&dims| (key, rect, dims))
            });
        if let Some((atlas, rect, dims)) =
            oval.filter(|_| scene.mode == ShadowMode2d::Combined && scene.contact())
        {
            let size = scene.contact_size.min(3.0) * scale;
            cmds.push(SpriteFxCmd::from_atlas_rect(
                atlas,
                dims,
                rect,
                [body.world_pos[0], body.foot_y + body.size[1] * 0.025],
                [body.size[0] * 0.75 * size, body.size[1] * 0.35 * size],
                false,
                [1.0, 1.0, 1.0, (1.6 * scene.contact_opacity).min(1.0) * fade],
            )?);
        } else {
            scene.push_contact(&mut cmds, &sprite, foot, (scale, fade));
        }
        scene.push_projection(&mut cmds, sprite, foot, (projection.0, projection.1 * fade));
        Ok(cmds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solar_projection_rotates_shortens_and_fades_while_static_preset_keeps_legacy_direction() {
        let fixed = Shadow2d::default();
        let ([x, y], opacity) = fixed.projection(0.25, false);
        assert!((x - 0.45).abs() < 0.001 && (y - 0.25).abs() < 0.001);
        assert_eq!(fixed.projection(0.75, false), ([x, y], opacity));
        assert_eq!(fixed.projection(0.25, true), ([x, y], opacity * 0.5));
        let sun = Shadow2d {
            follow_sun: true,
            ..fixed
        };
        let ([mx, my], _) = sun.projection(0.5, false);
        assert!(mx.hypot(my) < 0.5 * fixed.length);
        assert!(sun.projection(0.75, false).0[0] < 0.0);
        assert_eq!(sun.projection(0.0, false).1, 0.0);
        assert_eq!(sun.projection(0.25, true).0, sun.projection(0.75, false).0);
    }

    #[test]
    fn shadow_modes_emit_only_the_selected_passes() {
        use ShadowMode2d::*;
        let sprite = SpriteFxCmd::simple(
            [3.0, 2.0],
            [2.0, 3.0],
            [0.0, 0.0, 1.0, 1.0],
            [1.0; 4],
            "tree",
        );
        let cast = SpriteEffect::SunShadow {
            direction: [0.5, 0.0],
            foot_y: 3.5,
            softness: 0.3,
        };
        for (mode, expected) in [
            (Contact, vec![SpriteEffect::ContactShadow]),
            (Projected, vec![cast]),
            (Blob, vec![SpriteEffect::BlobShadow]),
            (Combined, vec![SpriteEffect::ContactShadow, cast]),
        ] {
            let cfg = Shadow2d {
                mode,
                angle: 0.0,
                length: 0.5,
                softness: 0.3,
                ..Shadow2d::default()
            };
            let mut cmds = Vec::new();
            cfg.push_contact(&mut cmds, &sprite, 3.5, (1.0, 1.0));
            cfg.push_projection(&mut cmds, sprite.clone(), 3.5, cfg.projection(0.5, false));
            assert_eq!(
                cmds.iter().map(|cmd| cmd.effect).collect::<Vec<_>>(),
                expected
            );
        }
    }
}
