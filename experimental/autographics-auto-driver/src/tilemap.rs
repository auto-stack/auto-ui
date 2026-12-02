//! A checked AGE map scene mounted through the ordinary 2D composition runtime.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use ace_av::age_gfx::{AgeGfxCall, AgeGfxFault, AgeGfxHost, AgeGfxReturn, AgeGfxSession};
use ace_av::age_package::{observe_tilemap_rows, ExecLimits};
use ace_av_core::contract::Value;
use ace_core::source::age_component::ScenarioOp;
use ace_core::source::age_package::{
    AgePackageCompilation, AgePackageComponent, AgeRowLayer, AgeSceneElement, AgeSceneRow,
};
use agp::core::composition::{SurfaceId, ViewId};
use agp::core::scene::Color;
use agp::host::surface_runtime::{Game2dContent, SurfaceContent, SurfaceRuntime};
use agp::render2d::tilemap::{MapError, TileLayer, TileMapFrame, TileViewport};
use agp::render2d::tilemap_gpu::{MapSprite, TileMapFiles, TileMapGpu};
use agp::renderer::target::OffscreenTarget;

use crate::age_session::AgeSession;
use crate::authoring::document::Layer;
use crate::authoring::gfx_host_arms::{HostRow, NeutralGfxHost};

#[cfg(windows)]
use crate::a2r_asset::A2rAssetGuest;
#[cfg(windows)]
pub use crate::a2r_asset::A2rAssetModule as A2rTileMapModule;
#[cfg(windows)]
use crate::ac_asset::AcAssetGuest;
#[cfg(windows)]
pub use crate::ac_asset::AcAssetModule as AcTileMapModule;

pub struct TileMapScene {
    session: AgeSession,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    ac_tick: u64,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
    #[cfg(windows)]
    a2r_tick: u64,
    asset_root: PathBuf,
    files: Arc<TileMapFiles>,
    gfx: NeutralGfxHost,
    tick_hook: Option<String>,
    surface: SurfaceId,
    view: ViewId,
    viewport_size: [u32; 2],
    origin_y: i32,
    generation: u64,
}

/// Checked source, projection and assets ready to be mounted on a device.
pub struct PreparedTileMap {
    session: AgeSession,
    #[cfg(windows)]
    ac: Option<AcAssetGuest>,
    #[cfg(windows)]
    a2r: Option<A2rAssetGuest>,
    files: Arc<TileMapFiles>,
    asset_root: PathBuf,
    projection: MapProjection,
}

impl TileMapScene {
    pub fn mount(
        runtime: &mut SurfaceRuntime,
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        pixels: [f32; 2],
        viewport_size: [u32; 2],
        origin_y: i32,
    ) -> Result<Self, MapError> {
        PreparedTileMap::prepare(modules, entry, asset_root, viewport_size, origin_y)?
            .mount(runtime, pixels)
    }
}

impl PreparedTileMap {
    pub fn prepare(
        modules: &[(String, String)],
        entry: &str,
        asset_root: &Path,
        viewport_size: [u32; 2],
        origin_y: i32,
    ) -> Result<Self, MapError> {
        let session = AgeSession::open_tilemap_modules(modules, entry, 1).map_err(av_error)?;
        let projection = projection(session.compiled(), viewport_size, origin_y)?;
        let files = Arc::new(TileMapFiles::load(asset_root, &projection.path)?);
        Ok(Self {
            session,
            #[cfg(windows)]
            ac: None,
            #[cfg(windows)]
            a2r: None,
            files,
            asset_root: asset_root.to_owned(),
            projection,
        })
    }

    #[cfg(windows)]
    pub fn prepare_ac(
        module: Rc<AcTileMapModule>,
        asset_root: &Path,
        viewport_size: [u32; 2],
        origin_y: i32,
    ) -> Result<Self, MapError> {
        let session = AgeSession::open_tilemap_modules(&module.sources, &module.entry, 1)
            .map_err(av_error)?;
        let guest = AcAssetGuest::open(module, asset_root, &session.compiled().description)?;
        let projection = ac_projection(session.compiled(), viewport_size, origin_y, |name| {
            guest.camera(name)
        })?;
        let files = guest.map_files(&projection.path)?;
        Ok(Self {
            session,
            ac: Some(guest),
            a2r: None,
            files,
            asset_root: asset_root.to_owned(),
            projection,
        })
    }

    #[cfg(windows)]
    pub fn prepare_a2r(
        module: Rc<A2rTileMapModule>,
        asset_root: &Path,
        viewport_size: [u32; 2],
        origin_y: i32,
    ) -> Result<Self, MapError> {
        let session = AgeSession::open_tilemap_modules(&module.sources, &module.entry, 1)
            .map_err(av_error)?;
        let guest = A2rAssetGuest::open(module, asset_root)
            .map_err(|detail| MapError::new("age.a2r.asset", detail))?;
        let projection = ac_projection(session.compiled(), viewport_size, origin_y, |name| {
            guest.camera(name)
        })?;
        let files = guest.map_files(&projection.path)?;
        Ok(Self {
            session,
            ac: None,
            a2r: Some(guest),
            files,
            asset_root: asset_root.to_owned(),
            projection,
        })
    }

    pub fn mount(
        self,
        runtime: &mut SurfaceRuntime,
        pixels: [f32; 2],
    ) -> Result<TileMapScene, MapError> {
        let Self {
            session,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            a2r,
            files,
            asset_root,
            projection,
        } = self;
        let mut gfx = NeutralGfxHost::new(rows(session.compiled())?, &asset_root);
        let mut game = Game2dContent::simple(runtime.gpu(), Color::rgb(0.0, 0.0, 0.0));
        let mut map = TileMapGpu::new(runtime.gpu(), OffscreenTarget::FORMAT)?;
        let generation = map.begin_generation()?;
        let candidate = map.prepare(
            Arc::clone(&files.asset),
            generation,
            0,
            projection.viewport,
            projection.layers,
        )?;
        let frame = map.publish(runtime.gpu(), candidate, &files.atlases)?;
        game.tilemap = Some(map);
        let surface = runtime
            .add_surface(pixels, SurfaceContent::Game2d(Box::new(game)))
            .map_err(surface_error)?;
        let view = match runtime.add_view(surface, true) {
            Ok(view) => view,
            Err(error) => {
                runtime.drop_surface(surface).map_err(surface_error)?;
                return Err(surface_error(error));
            }
        };
        gfx.set_tilemap(Some(frame));
        #[cfg(windows)]
        let tick_hook = ac
            .as_ref()
            .and_then(AcAssetGuest::graphics_hook)
            .or_else(|| a2r.as_ref().and_then(A2rAssetGuest::graphics_hook))
            .map(str::to_owned);
        #[cfg(not(windows))]
        let tick_hook = None;
        Ok(TileMapScene {
            session,
            #[cfg(windows)]
            ac,
            #[cfg(windows)]
            ac_tick: 0,
            #[cfg(windows)]
            a2r,
            #[cfg(windows)]
            a2r_tick: 0,
            asset_root,
            files,
            gfx,
            tick_hook,
            surface,
            view,
            viewport_size: projection.viewport.size,
            origin_y: projection.viewport.min[1],
            generation,
        })
    }
}

impl TileMapScene {
    pub fn surface(&self) -> SurfaceId {
        self.surface
    }

    pub fn view(&self) -> ViewId {
        self.view
    }

    pub fn backend(&self) -> &'static str {
        #[cfg(windows)]
        if self.a2r.is_some() {
            return "a2r";
        }
        #[cfg(windows)]
        if self.ac.is_some() {
            return "ac";
        }
        "av"
    }

    pub fn module_sha256(&self) -> Option<&str> {
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            return Some(guest.module_sha256());
        }
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            return Some(guest.module_sha256());
        }
        None
    }

    /// Select an ordinary, argument-free Auto function in the entry module
    /// for the existing typed graphics callback lane.
    pub fn set_graphics_tick(&mut self, name: &str) -> Result<(), MapError> {
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            if guest.graphics_hook() != Some(name) {
                return Err(MapError::new(
                    "tilemap.ac.gfx-hook",
                    format!("the AC module did not bind {name:?}"),
                ));
            }
        }
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            if guest.graphics_hook() != Some(name) {
                return Err(MapError::new(
                    "tilemap.a2r.gfx-hook",
                    format!("the A2R module did not bind {name:?}"),
                ));
            }
        }
        gfx_definition(self.session.compiled(), name)?;
        self.tick_hook = Some(name.to_owned());
        Ok(())
    }

    pub fn tick(&mut self, runtime: &mut SurfaceRuntime) -> Result<Arc<TileMapFrame>, MapError> {
        #[cfg(windows)]
        if let Some(guest) = &mut self.a2r {
            let tick = self
                .a2r_tick
                .checked_add(1)
                .ok_or_else(|| MapError::new("tilemap.tick", "tick counter exhausted"))?;
            let compiled = self.session.compiled();
            let mut gfx = self.gfx.clone();
            let files = &*self.files;
            let asset_root = &self.asset_root;
            let accepted_ticks = self.a2r_tick;
            let viewport_size = self.viewport_size;
            let origin_y = self.origin_y;
            let generation = self.generation;
            let has_hook = self.tick_hook.is_some();
            let (frame, gfx) = runtime.update_tilemap(self.surface, |gpu, map| {
                let (staged, host) = guest.tick_with(asset_root, accepted_ticks, move |state| {
                    let next = ac_projection(compiled, viewport_size, origin_y, |name| {
                        state.camera(name)
                    })?;
                    let pending = map.prepare(
                        Arc::clone(&files.asset),
                        generation,
                        tick,
                        next.viewport,
                        next.layers,
                    )?;
                    gfx.set_tilemap(Some(Arc::clone(&pending)));
                    gfx.clear_tick_observations();
                    gfx.clear_calls();
                    if has_hook {
                        gfx = with_graphics_tick(tick, gfx, |session| {
                            let callback = session
                                .begin_callback()
                                .map_err(|error| MapError::new("tilemap.gfx-hook", error))?;
                            state.run_graphics_hook(callback)
                        })?;
                    }
                    let actors = actors(compiled, &gfx, files)?;
                    let staged = map.stage_with_actors(gpu, pending, &files.atlases, &actors)?;
                    Ok((staged, gfx))
                })?;
                Ok((staged.publish(), host))
            })?;
            self.gfx = gfx;
            self.a2r_tick = tick;
            return Ok(frame);
        }
        #[cfg(windows)]
        if let Some(guest) = &mut self.ac {
            let tick = self
                .ac_tick
                .checked_add(1)
                .ok_or_else(|| MapError::new("tilemap.tick", "tick counter exhausted"))?;
            let compiled = self.session.compiled();
            let mut gfx = self.gfx.clone();
            let files = &*self.files;
            let viewport_size = self.viewport_size;
            let origin_y = self.origin_y;
            let generation = self.generation;
            let has_hook = self.tick_hook.is_some();
            let (frame, gfx) = runtime.update_tilemap(self.surface, |gpu, map| {
                let (staged, host) = guest.tick(move |state| {
                    let next = ac_projection(compiled, viewport_size, origin_y, |name| {
                        state.camera(name)
                    })?;
                    let pending = map.prepare(
                        Arc::clone(&files.asset),
                        generation,
                        tick,
                        next.viewport,
                        next.layers,
                    )?;
                    gfx.set_tilemap(Some(Arc::clone(&pending)));
                    gfx.clear_tick_observations();
                    gfx.clear_calls();
                    if has_hook {
                        gfx = with_graphics_tick(tick, gfx, |session| {
                            let callback = session
                                .begin_callback()
                                .map_err(|error| MapError::new("tilemap.gfx-hook", error))?;
                            state.run_graphics_hook(callback)
                        })?;
                    }
                    let actors = actors(compiled, &gfx, files)?;
                    let staged = map.stage_with_actors(gpu, pending, &files.atlases, &actors)?;
                    Ok((staged, gfx))
                })?;
                Ok((staged.publish(), host))
            })?;
            self.gfx = gfx;
            self.ac_tick = tick;
            return Ok(frame);
        }
        let tick = self
            .session
            .generation()
            .checked_add(1)
            .ok_or_else(|| MapError::new("tilemap.tick", "tick counter exhausted"))?;
        let (_, (frame, gfx)) = self
            .session
            .schedule_checked(vec![ScenarioOp::Tick { instance: 0 }], |compiled| {
                let next = projection(compiled, self.viewport_size, self.origin_y)
                    .map_err(report_projection)?;
                runtime
                    .update_tilemap(self.surface, |gpu, map| {
                        let pending = map.prepare(
                            Arc::clone(&self.files.asset),
                            self.generation,
                            tick,
                            next.viewport,
                            next.layers,
                        )?;
                        let mut staged = self.gfx.clone();
                        staged.set_tilemap(Some(Arc::clone(&pending)));
                        staged.clear_tick_observations();
                        staged.clear_calls();
                        if let Some(name) = &self.tick_hook {
                            staged = execute_graphics_tick(compiled, name, tick, staged)?;
                        }
                        let actors = actors(compiled, &staged, &self.files)?;
                        let frame =
                            map.publish_with_actors(gpu, pending, &self.files.atlases, &actors)?;
                        Ok((frame, staged))
                    })
                    .map_err(report_projection)
            })
            .map_err(av_error)?;
        self.gfx = gfx;
        Ok(frame)
    }

    pub fn update_module(
        &mut self,
        runtime: &mut SurfaceRuntime,
        module: &str,
        source: &str,
    ) -> Result<Arc<TileMapFrame>, MapError> {
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            let candidate = guest.replace_module(module, source)?;
            return self.update_ac(runtime, candidate);
        }
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            let candidate = guest.replace_module(module, source)?;
            return self.update_a2r(runtime, candidate);
        }
        let tick = self.session.generation();
        let previous_rows = rows(self.session.compiled())?;
        let (_, (files, generation, frame, gfx)) = self
            .session
            .update_module_checked(module, source, |compiled| {
                let next = projection(compiled, self.viewport_size, self.origin_y)
                    .map_err(report_projection)?;
                if let Some(name) = &self.tick_hook {
                    gfx_definition(compiled, name).map_err(report_projection)?;
                }
                let files =
                    TileMapFiles::load(&self.asset_root, &next.path).map_err(report_projection)?;
                let next_rows = rows(compiled).map_err(report_projection)?;
                let mut gfx = if next_rows == previous_rows {
                    self.gfx.clone()
                } else {
                    NeutralGfxHost::new(next_rows, &self.asset_root)
                };
                let actors = actors(compiled, &gfx, &files).map_err(report_projection)?;
                let (generation, frame) =
                    replace_projection(runtime, self.surface, &files, &next, tick, &actors)
                        .map_err(report_projection)?;
                gfx.set_tilemap(Some(Arc::clone(&frame)));
                Ok((files, generation, frame, gfx))
            })
            .map_err(av_error)?;
        self.files = Arc::new(files);
        self.generation = generation;
        self.gfx = gfx;
        Ok(frame)
    }

    #[cfg(windows)]
    fn update_ac(
        &mut self,
        runtime: &mut SurfaceRuntime,
        module: Rc<AcTileMapModule>,
    ) -> Result<Arc<TileMapFrame>, MapError> {
        let PreparedTileMap {
            session, ac, files, ..
        } = PreparedTileMap::prepare_ac(
            module,
            &self.asset_root,
            self.viewport_size,
            self.origin_y,
        )?;
        let mut guest = ac.expect("AC preparation owns a root");
        // The new source interprets the accepted Tick history from its own
        // initial values. This root can only access its admitted assets.
        for _ in 0..self.ac_tick {
            guest.tick(|_| Ok(()))?;
        }
        let compiled = session.compiled();
        let next = ac_projection(compiled, self.viewport_size, self.origin_y, |name| {
            guest.camera(name)
        })?;
        let next_rows = rows(compiled)?;
        let mut gfx = if next_rows == rows(self.session.compiled())? {
            self.gfx.clone()
        } else {
            NeutralGfxHost::new(next_rows, &self.asset_root)
        };
        let actors = actors(compiled, &gfx, &files)?;
        let (generation, frame) =
            replace_projection(runtime, self.surface, &files, &next, self.ac_tick, &actors)?;
        gfx.set_tilemap(Some(Arc::clone(&frame)));
        self.session = session;
        self.ac = Some(guest);
        self.files = files;
        self.gfx = gfx;
        self.generation = generation;
        Ok(frame)
    }

    #[cfg(windows)]
    fn update_a2r(
        &mut self,
        runtime: &mut SurfaceRuntime,
        module: Rc<A2rTileMapModule>,
    ) -> Result<Arc<TileMapFrame>, MapError> {
        let PreparedTileMap {
            session, a2r, files, ..
        } = PreparedTileMap::prepare_a2r(
            module,
            &self.asset_root,
            self.viewport_size,
            self.origin_y,
        )?;
        let mut guest = a2r.expect("A2R preparation owns a guest");
        for _ in 0..self.a2r_tick {
            guest.dispatch_tick()?;
        }
        let compiled = session.compiled();
        let next = ac_projection(compiled, self.viewport_size, self.origin_y, |name| {
            guest.camera(name)
        })?;
        let next_rows = rows(compiled)?;
        let mut gfx = if next_rows == rows(self.session.compiled())? {
            self.gfx.clone()
        } else {
            NeutralGfxHost::new(next_rows, &self.asset_root)
        };
        let actors = actors(compiled, &gfx, &files)?;
        let (generation, frame) =
            replace_projection(runtime, self.surface, &files, &next, self.a2r_tick, &actors)?;
        gfx.set_tilemap(Some(Arc::clone(&frame)));
        self.session = session;
        self.a2r = Some(guest);
        self.files = files;
        self.gfx = gfx;
        self.generation = generation;
        Ok(frame)
    }

    pub fn set_viewport(
        &mut self,
        runtime: &mut SurfaceRuntime,
        size: [u32; 2],
        origin_y: i32,
    ) -> Result<Arc<TileMapFrame>, MapError> {
        let next = self.current_projection(size, origin_y)?;
        let actors = actors(self.session.compiled(), &self.gfx, &self.files)?;
        let (generation, frame) = replace_projection(
            runtime,
            self.surface,
            &self.files,
            &next,
            self.tick_number(),
            &actors,
        )?;
        self.generation = generation;
        self.viewport_size = size;
        self.origin_y = origin_y;
        self.gfx.set_tilemap(Some(Arc::clone(&frame)));
        Ok(frame)
    }

    /// Access to the existing checked query/movement provider for this surface.
    pub fn gfx_mut(&mut self) -> &mut NeutralGfxHost {
        &mut self.gfx
    }

    pub fn stop(mut self, runtime: &mut SurfaceRuntime) -> Result<(), MapError> {
        #[cfg(windows)]
        let uses_native = self.ac.is_some() || self.a2r.is_some();
        #[cfg(not(windows))]
        let uses_native = false;
        if !uses_native {
            self.session
                .stop()
                .map_err(|error| MapError::new("tilemap.av", error))?;
        }
        self.gfx.set_tilemap(None);
        runtime.remove_view(self.view).map_err(surface_error)?;
        runtime.drop_surface(self.surface).map_err(surface_error)
    }

    fn current_projection(&self, size: [u32; 2], origin_y: i32) -> Result<MapProjection, MapError> {
        #[cfg(windows)]
        if let Some(guest) = &self.ac {
            return ac_projection(self.session.compiled(), size, origin_y, |name| {
                guest.camera(name)
            });
        }
        #[cfg(windows)]
        if let Some(guest) = &self.a2r {
            return ac_projection(self.session.compiled(), size, origin_y, |name| {
                guest.camera(name)
            });
        }
        projection(self.session.compiled(), size, origin_y)
    }

    fn tick_number(&self) -> u64 {
        #[cfg(windows)]
        if self.ac.is_some() {
            return self.ac_tick;
        }
        #[cfg(windows)]
        if self.a2r.is_some() {
            return self.a2r_tick;
        }
        self.session.generation()
    }
}

struct MapProjection {
    path: String,
    viewport: TileViewport,
    layers: [TileLayer; 2],
}

fn projection(
    compiled: &AgePackageCompilation,
    size: [u32; 2],
    origin_y: i32,
) -> Result<MapProjection, MapError> {
    let (index, _) = map_component(compiled)?;
    let rows = observe_tilemap_rows(compiled, index, 0, &ExecLimits::default())
        .map_err(|error| MapError::new("tilemap.av", error))?;
    project_rows(&rows, size, origin_y)
}

#[cfg(windows)]
fn ac_projection(
    compiled: &AgePackageCompilation,
    size: [u32; 2],
    origin_y: i32,
    read_camera: impl FnMut(&str) -> Result<i32, String>,
) -> Result<MapProjection, MapError> {
    let (index, _) = map_component(compiled)?;
    let rows = ace_av::age_package::project_tilemap_rows(&compiled.description, index, read_camera)
        .map_err(|error| MapError::new("tilemap.ac.projection", error))?;
    project_rows(&rows, size, origin_y)
}

fn project_rows(
    rows: &[ace_av::age_package::ObservedTileMapRow],
    size: [u32; 2],
    origin_y: i32,
) -> Result<MapProjection, MapError> {
    let [low, high] = rows else {
        return Err(MapError::new(
            "tilemap.layers",
            "expected two checked tilemap rows",
        ));
    };
    if (&low.asset_module, &low.asset_name, low.camera_x)
        != (&high.asset_module, &high.asset_name, high.camera_x)
    {
        return Err(MapError::new(
            "tilemap.view",
            "layers need the same map and camera",
        ));
    }
    Ok(MapProjection {
        path: low.path.clone(),
        viewport: TileViewport {
            min: [low.camera_x, origin_y],
            size,
        },
        layers: [low, high].map(|row| TileLayer {
            layer: row.layer,
            order: row.order,
        }),
    })
}

fn replace_projection(
    runtime: &mut SurfaceRuntime,
    surface: SurfaceId,
    files: &TileMapFiles,
    projection: &MapProjection,
    tick: u64,
    actors: &[MapSprite],
) -> Result<(u64, Arc<TileMapFrame>), MapError> {
    runtime.update_tilemap(surface, |gpu, map| {
        map.replace(
            gpu,
            files,
            tick,
            projection.viewport,
            projection.layers,
            actors,
        )
    })
}

fn map_component(
    compiled: &AgePackageCompilation,
) -> Result<(usize, &AgePackageComponent), MapError> {
    let mut candidates =
        compiled
            .description
            .components
            .iter()
            .enumerate()
            .filter(|(_, component)| {
                component.module == compiled.description.entry
                    && component
                        .scene
                        .iter()
                        .any(|row| matches!(row.element, AgeSceneElement::TileMap(_)))
            });
    let root = candidates
        .next()
        .ok_or_else(|| MapError::new("tilemap.component", "entry needs a tilemap node"))?;
    if candidates.next().is_some() {
        return Err(MapError::new(
            "tilemap.component",
            "entry must select one tilemap node",
        ));
    }
    Ok(root)
}

fn scene_vec2(row: &AgeSceneRow, key: &str) -> Result<[f32; 2], MapError> {
    row.cpu
        .iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| value.as_floats())
        .and_then(|value| value.try_into().ok())
        .filter(|value: &[f32; 2]| value.iter().all(|axis| axis.is_finite()))
        .ok_or_else(|| {
            MapError::new(
                "tilemap.actor",
                format!("{} requires a finite {key} pair", row.name),
            )
        })
}

fn rows(compiled: &AgePackageCompilation) -> Result<Vec<HostRow>, MapError> {
    let (_, component) = map_component(compiled)?;
    component
        .scene
        .iter()
        .filter(|row| matches!(row.element, AgeSceneElement::Shape2d))
        .enumerate()
        .map(|(ordinal, row)| {
            if ordinal >= 128 {
                return Err(MapError::new(
                    "tilemap.actor-budget",
                    "UI058 row limit is 128",
                ));
            }
            let half = scene_vec2(row, "size")?.map(|side| side * 0.5);
            if half.iter().any(|&side| side <= 0.0) {
                return Err(MapError::new(
                    "tilemap.actor",
                    format!("{} must have positive size", row.name),
                ));
            }
            let visible = row
                .cpu
                .iter()
                .find(|(name, _)| name == "visible")
                .and_then(|(_, value)| value.as_bool())
                .unwrap_or(true);
            Ok(HostRow {
                ordinal,
                world: scene_vec2(row, "position")?,
                half,
                layer: match row.layer {
                    Some(AgeRowLayer::RenderOnly) => Layer::RenderOnly,
                    None => Layer::Collision,
                },
                visible,
            })
        })
        .collect()
}

fn actors(
    compiled: &AgePackageCompilation,
    host: &NeutralGfxHost,
    files: &TileMapFiles,
) -> Result<Vec<MapSprite>, MapError> {
    let (_, component) = map_component(compiled)?;
    host.tokens()
        .iter()
        .filter(|token| token.alive)
        .filter_map(|token| {
            host.frames()
                .iter()
                .rev()
                .find(|frame| frame.token == token.token)
                .map(|frame| (token, frame))
        })
        .map(|(token, frame)| {
            let atlas = files
                .asset
                .atlases()
                .iter()
                .position(|atlas| atlas.path == frame.image)
                .ok_or_else(|| MapError::new("tilemap.actor-atlas", &frame.image))?;
            let row = component
                .scene
                .iter()
                .find(|row| {
                    matches!(row.element, AgeSceneElement::Shape2d) && row.name == token.leaf
                })
                .ok_or_else(|| MapError::new("tilemap.actor", &token.leaf))?;
            let tile = u8::try_from(frame.ordinal)
                .map_err(|_| MapError::new("tilemap.actor-frame", frame.ordinal.to_string()))?;
            Ok(MapSprite {
                world: [token.x, token.y],
                size: scene_vec2(row, "size")?,
                atlas: atlas as u8,
                tile,
                flip: frame.flip != 0,
            })
        })
        .collect()
}

fn gfx_definition(compiled: &AgePackageCompilation, name: &str) -> Result<String, MapError> {
    compiled
        .symbol_of_in(&compiled.description.entry, name)
        .map(|symbol| format!("d_{symbol}"))
        .ok_or_else(|| MapError::new("tilemap.gfx-hook", name))
}

struct StagedGraphics(Rc<RefCell<NeutralGfxHost>>);

impl AgeGfxHost for StagedGraphics {
    fn dispatch(&mut self, symbol: &str, args: &[Value]) -> Result<AgeGfxReturn, AgeGfxFault> {
        self.0.borrow_mut().dispatch(symbol, args)
    }

    fn dispatch_with_ctx(
        &mut self,
        symbol: &str,
        args: &[Value],
        ctx: &AgeGfxCall<'_>,
    ) -> Result<AgeGfxReturn, AgeGfxFault> {
        self.0.borrow_mut().dispatch_with_ctx(symbol, args, ctx)
    }
}

fn execute_graphics_tick(
    compiled: &AgePackageCompilation,
    hook: &str,
    tick: u64,
    gfx: NeutralGfxHost,
) -> Result<NeutralGfxHost, MapError> {
    let def = gfx_definition(compiled, hook)?;
    with_graphics_tick(tick, gfx, |session| {
        session
            .run_def(&compiled.checked, &def)
            .map(|_| ())
            .map_err(|error| MapError::new("tilemap.gfx-hook", error))
    })
}

fn with_graphics_tick(
    tick: u64,
    gfx: NeutralGfxHost,
    execute: impl FnOnce(&mut AgeGfxSession) -> Result<(), MapError>,
) -> Result<NeutralGfxHost, MapError> {
    let staged = Rc::new(RefCell::new(gfx));
    let mut session =
        AgeGfxSession::after_tick(Box::new(StagedGraphics(Rc::clone(&staged))), tick - 1);
    session.begin_tick();
    execute(&mut session)?;
    session.stop();
    Rc::try_unwrap(staged)
        .map(RefCell::into_inner)
        .map_err(|_| MapError::new("tilemap.gfx-hook", "staged host pin survived the callback"))
}

fn surface_error(error: agp::core::composition::CompositionError) -> MapError {
    MapError::new("tilemap.surface", format!("{error:?}"))
}

fn av_error(errors: Vec<String>) -> MapError {
    MapError::new("tilemap.av", errors.join("\n"))
}

fn report_projection(error: MapError) -> Vec<String> {
    vec![error.to_string()]
}
