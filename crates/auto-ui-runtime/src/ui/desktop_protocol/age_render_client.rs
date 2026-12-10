//! CPU-side AGE command producer over the existing AutoUI headless frame source.
use super::age_scene::{AgeScene, CAP_AGE_SCENE};
use super::endpoint::{BitmapUpload, FrameSource};
use super::headless::HeadlessFrameSource;
use super::message::{CapabilitySet, ControlMsg, DisplayList, DisplayOp, DrawList, InputMsg};
use crate::ui::Component;

pub struct RenderClient<C: Component> {
    ui: HeadlessFrameSource<C>,
    scene: fn(&C) -> &AgeScene,
    pending_mesh: Option<u64>,
    sent_mesh: Option<(u64, u8, u64)>,
    mesh_acknowledged: Option<u64>,
}

impl<C: Component> RenderClient<C> {
    pub fn new(ui: HeadlessFrameSource<C>, scene: fn(&C) -> &AgeScene) -> Self {
        Self {
            ui,
            scene,
            pending_mesh: None,
            sent_mesh: None,
            mesh_acknowledged: None,
        }
    }

    pub fn component(&self) -> &C {
        self.ui.component()
    }
}

impl<C: Component> FrameSource for RenderClient<C> {
    fn required_capabilities(&self) -> &[&str] {
        &[CAP_AGE_SCENE]
    }

    fn revision(&self) -> u64 {
        self.ui.revision()
    }

    fn on_host_caps(&mut self, _caps: &CapabilitySet) {
        // v2 text remains usable in both direct and RQ without a font upload.
        self.pending_mesh = None;
        self.sent_mesh = None;
        self.mesh_acknowledged = None;
    }

    fn on_frame_sent(&mut self, frame_id: u64, slot: u8) {
        if let Some(generation) = self.pending_mesh.take() {
            self.sent_mesh = Some((frame_id, slot, generation));
        }
    }

    fn on_frame_ack(&mut self, frame_id: u64, returned_slot: u8) {
        if let Some((sent, submitted_slot, generation)) = self.sent_mesh {
            if frame_id == sent {
                // Acceptance returns the previous front. Rejection returns
                // the submitted slot, so the next frame must retry the mesh.
                if returned_slot != submitted_slot {
                    self.mesh_acknowledged = Some(generation);
                }
                self.sent_mesh = None;
            }
        }
    }

    fn render_frame(&mut self) -> DrawList {
        self.ui.render_frame()
    }

    fn render_frame_v2(&mut self) -> DisplayList {
        let mut list = self.ui.render_frame_v2();
        let mut scene = (self.scene)(self.component()).clone();
        if self.mesh_acknowledged == Some(scene.mesh_generation) {
            scene.mesh = None;
        }
        self.pending_mesh = scene.mesh.as_ref().map(|_| scene.mesh_generation);
        list.ops.push(DisplayOp::AgeScene(Box::new(scene)));
        list
    }

    fn on_input(&mut self, input: &InputMsg) {
        self.ui.on_input(input);
    }

    fn on_control(&mut self, control: &ControlMsg) {
        self.ui.on_control(control);
    }

    fn poll_tick(&mut self) {
        self.ui.poll_tick();
    }

    fn drain_bitmap_uploads(&mut self) -> Vec<BitmapUpload> {
        self.ui.drain_bitmap_uploads()
    }

    fn take_upload_budget_overrun(&mut self) -> bool {
        self.ui.take_upload_budget_overrun()
    }

    fn drain_resource_releases(&mut self) -> Vec<String> {
        self.ui.drain_resource_releases()
    }

    fn drain_window_controls(&mut self) -> Vec<ControlMsg> {
        self.ui.drain_window_controls()
    }
}
