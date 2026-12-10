//! Replays admitted AGE command frames into a host-owned SurfaceRuntime.
use agp::assets::glb::{MaterialDef, MeshData, ModelData};
use agp::core::composition::{MountKind, PortalId, Rect, SurfaceId, ViewId};
use agp::host::iced_surface::{SurfaceElement, SurfaceUi};
use agp::host::surface_runtime::{IcedContent, Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::{MeshInstance, MeshPipeline, MeshStore};
use agp::renderer::{target::OffscreenTarget, GpuDevice, WindowTarget};
use glam::Mat4;
use iced::Color;

use super::age_scene::AgeScene;
use super::message::DisplayList;
use crate::ui::iced::broker_surface::displaylist_wgpu_element;

struct ReplayPanel(DisplayList);

impl SurfaceUi for ReplayPanel {
    type Message = String;
    fn view(&self) -> SurfaceElement<'_, String> {
        displaylist_wgpu_element(&self.0, 1.0)
    }
    fn update(&mut self, _: String) {}
    fn background(&self) -> Color {
        Color::from_rgb8(246, 247, 249)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

pub struct AgeRenderHost {
    runtime: SurfaceRuntime,
    ui: SurfaceId,
    view: ViewId,
    scene: Option<SceneTarget>,
    uploads: u64,
    size: [f32; 2],
}

struct SceneTarget {
    surface: SurfaceId,
    portal: PortalId,
    view: ViewId,
    generation: u64,
    instance: (String, String),
    viewport: super::message::WRect,
}

impl AgeRenderHost {
    pub fn new(
        gpu: GpuDevice,
        size: [f32; 2],
        format: iced_wgpu::wgpu::TextureFormat,
    ) -> Result<Self, String> {
        super::headless::ensure_headless_fonts();
        let ui = IcedContent::borrowed(
            &gpu,
            size,
            Box::new(ReplayPanel(DisplayList {
                clear: None,
                ops: Vec::new(),
            })),
        );
        let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
        runtime.set_window_format(format);
        let ui = runtime
            .add_surface(size, SurfaceContent::Iced(Box::new(ui)))
            .map_err(|error| error.to_string())?;
        let view = runtime
            .add_view(ui, true)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            runtime,
            ui,
            view,
            scene: None,
            uploads: 0,
            size,
        })
    }

    pub fn submit(&mut self, frame: &DisplayList) -> Result<(), String> {
        let command = frame.age_scene().ok_or("missing AGE scene command")?;
        let area = command.viewport;
        if area.x + area.w > self.size[0] || area.y + area.h > self.size[1] {
            return Err("AGE scene viewport exceeds parent surface".into());
        }
        let needs_mesh = self
            .scene
            .as_ref()
            .is_none_or(|scene| scene.generation != command.mesh_generation);
        let staged = if needs_mesh {
            Some(upload(self.runtime.gpu(), command)?)
        } else {
            None
        };
        if let Some(scene) = &mut self.scene {
            if scene.viewport != area {
                self.runtime
                    .resize_surface(scene.surface, [area.w, area.h])
                    .map_err(|error| error.to_string())?;
                self.runtime
                    .set_portal_mount(scene.portal, mount(command))
                    .map_err(|error| error.to_string())?;
                scene.viewport = area;
            }
            if let Some((store, instance)) = staged {
                self.runtime
                    .with_scene3d_mut(scene.surface, |content, _| {
                        content.store = store;
                    })
                    .ok_or("missing AGE scene surface")?;
                scene.instance = instance;
                scene.generation = command.mesh_generation;
                self.uploads += 1;
            }
        } else if let Some((store, instance)) = staged {
            let pipeline = MeshPipeline::new(self.runtime.gpu(), OffscreenTarget::FORMAT)
                .map_err(|error| error.to_string())?;
            let content = Scene3dContent {
                screen_overlay: None,
                text_overlay: None,
                hud_overlay: None,
                mesh: pipeline,
                store,
                instances: Vec::new(),
                sky: [0.05, 0.07, 0.1, 1.0],
                view_proj: Mat4::from_cols_array(&command.view_projection),
            };
            let surface = self
                .runtime
                .add_surface([area.w, area.h], SurfaceContent::Scene3d(Box::new(content)))
                .map_err(|error| error.to_string())?;
            let view = match self.runtime.add_view(surface, false) {
                Ok(view) => view,
                Err(error) => {
                    let _ = self.runtime.drop_surface(surface);
                    return Err(error.to_string());
                }
            };
            let portal = match self
                .runtime
                .add_portal(self.view, surface, mount(command), false)
            {
                Ok(portal) => portal,
                Err(error) => {
                    let _ = self.runtime.drop_viewed_surface(view);
                    return Err(error.to_string());
                }
            };
            self.scene = Some(SceneTarget {
                surface,
                portal,
                view,
                generation: command.mesh_generation,
                instance,
                viewport: area,
            });
            self.uploads += 1;
        }
        let scene = self.scene.as_ref().ok_or("missing AGE scene resource")?;
        self.runtime
            .with_scene3d_mut(scene.surface, |content, _| {
                content.view_proj = Mat4::from_cols_array(&command.view_projection);
                content.instances = vec![MeshInstance {
                    mesh: scene.instance.clone(),
                    model: Mat4::from_cols_array(&command.transform),
                }];
            })
            .ok_or("missing AGE scene target")?;
        self.runtime
            .with_ui_mut(self.ui, |ui| {
                if let Some(panel) = ui.as_any_mut().downcast_mut::<ReplayPanel>() {
                    panel.0 = frame.clone();
                    // The portal handles the AGE geometry independently of Iced.
                    panel
                        .0
                        .ops
                        .retain(|op| !matches!(op, super::message::DisplayOp::AgeScene(_)));
                }
            })
            .ok_or("missing AGE UI target")?;
        Ok(())
    }

    pub fn present(&mut self, target: &mut WindowTarget) -> Result<(), String> {
        self.runtime
            .frame(Some(target), &Default::default())
            .map_err(|error| error.to_string())
    }

    pub fn gpu(&self) -> &GpuDevice {
        self.runtime.gpu()
    }

    pub fn uploads(&self) -> u64 {
        self.uploads
    }

    pub fn capture_window(&mut self) -> Option<(String, Vec<u8>, u32, u32)> {
        self.runtime.capture(self.ui, "age-renderqueue-window")
    }

    pub fn capture_scene(&mut self) -> Option<(String, Vec<u8>, u32, u32)> {
        self.runtime
            .capture(self.scene.as_ref()?.surface, "age-renderqueue")
    }

    pub fn release(mut self) -> Result<usize, String> {
        if let Some(scene) = self.scene.take() {
            self.runtime
                .remove_portal(scene.portal)
                .map_err(|error| error.to_string())?;
            self.runtime
                .drop_viewed_surface(scene.view)
                .map_err(|error| error.to_string())?;
        }
        self.runtime
            .drop_viewed_surface(self.view)
            .map_err(|error| error.to_string())?;
        self.runtime
            .gpu()
            .device()
            .poll(iced_wgpu::wgpu::PollType::wait_indefinitely())
            .map_err(|error| error.to_string())?;
        Ok(self.runtime.live_target_slots())
    }
}

fn mount(command: &AgeScene) -> MountKind {
    let rect = command.viewport;
    MountKind::Flat2d {
        offset: [rect.x, rect.y],
        scale: [1.0, 1.0],
        clip: Rect::at(rect.x, rect.y, rect.w, rect.h),
    }
}

fn upload(gpu: &GpuDevice, command: &AgeScene) -> Result<(MeshStore, (String, String)), String> {
    let mesh = command.mesh.as_ref().ok_or("unresolved AGE mesh")?;
    let name = "mesh".to_owned();
    let identity = format!("age-static/{}", command.mesh_generation);
    let model = ModelData {
        source_sha256: identity.clone(),
        meshes: vec![MeshData {
            visual: None,
            name: name.clone(),
            positions: mesh.vertices.iter().map(|v| [v[0], v[1], v[2]]).collect(),
            normals: mesh.vertices.iter().map(|v| [v[3], v[4], v[5]]).collect(),
            indices: mesh.indices.clone(),
            material: MaterialDef {
                name: name.clone(),
                base_color: mesh.color,
                metallic: 0.0,
                roughness: 0.5,
            },
        }],
    };
    let mut store = MeshStore::default();
    store
        .get_or_upload(gpu, &model, 0)
        .map_err(|error| error.to_string())?;
    Ok((store, (identity, name)))
}
