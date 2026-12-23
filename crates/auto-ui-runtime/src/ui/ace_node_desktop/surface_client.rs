//! Inherited pipes only, scoped to Launcher and Syslog by the parent desktop.
//! Delegates to the shared `desktop_surface_client` module so AV and A2R use
//! one wire implementation.
use super::AceStateValue;
use crate::ui::desktop_surface_client as shared;

pub use shared::{accept_surface_caps, accept_surface_receipt, accept_surface_snapshot};

pub(super) struct SurfaceClient {
    inner: shared::DesktopSurfaceClient,
}

impl SurfaceClient {
    pub(super) fn connect() -> Option<Self> {
        shared::DesktopSurfaceClient::connect().map(|inner| Self { inner })
    }

    pub(super) fn receive(&self) -> Option<String> {
        self.inner.receive()
    }

    /// One pending `autoos.launch.result` payload formatted for `LaunchResult`,
    /// launcher only.
    pub(super) fn receive_receipt(&self) -> Option<String> {
        self.inner.receive_receipt()
    }

    pub(super) fn publish(&mut self, states: &[(String, AceStateValue)]) {
        if !self.inner.is_launcher() {
            return;
        }
        let get = |field: &str| states.iter().find(|s| s.0 == field).map(|s| &s.1);
        let Some(AceStateValue::Int(seq)) = get("launch_seq") else {
            return;
        };
        let Some(AceStateValue::Str(cmd)) = get("__desktop_cmd") else {
            return;
        };
        self.inner.publish_cmd(*seq, cmd);
    }
}
