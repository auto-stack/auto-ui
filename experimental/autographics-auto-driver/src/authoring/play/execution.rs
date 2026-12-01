use crate::{Progress, ResultKind, Scalar, Session};
use std::path::Path;

use super::super::{behavior::SourceSnapshot, session::Editor};

pub(super) enum Execution {
    Sdk(Session),
    #[cfg(windows)]
    Generated {
        world: ace_native::acmod::generated_world::World,
        owner: std::rc::Rc<()>,
    },
}

impl Execution {
    pub(super) fn open(
        editor: &Editor,
        source: &str,
        snapshot: Option<&SourceSnapshot>,
        modules: Option<&Path>,
    ) -> Result<Self, String> {
        if let Some(dir) = modules {
            let snapshot = snapshot.ok_or("AC Run requires an accepted behavior source")?;
            #[cfg(windows)]
            return Ok(Self::Generated {
                world: native::open(editor, snapshot, dir)?,
                owner: std::rc::Rc::new(()),
            });
            #[cfg(not(windows))]
            {
                let _ = (editor, snapshot, dir);
                return Err("AC spatial playback requires Windows".into());
            }
        }
        let sdk = if let Some(snapshot) = snapshot {
            Session::new_with_diagnostics(source, |stage, error| {
                snapshot.sdk_diagnostic(stage, error)
            })?
        } else {
            Session::new(source)?
        };
        Ok(Self::Sdk(sdk))
    }

    pub(super) fn compile_us(&self) -> u128 {
        match self {
            Self::Sdk(sdk) => sdk.compile_us,
            #[cfg(windows)]
            Self::Generated { .. } => 0,
        }
    }

    pub(super) fn callback_high_water(&self) -> Option<(u64, usize)> {
        match self {
            Self::Sdk(sdk) => Some((sdk.max_call_steps, sdk.max_call_slices)),
            #[cfg(windows)]
            Self::Generated { .. } => None,
        }
    }

    pub(super) fn owner_probe(&self) -> Box<dyn Fn() -> bool> {
        match self {
            Self::Sdk(sdk) => Box::new(sdk.owner_probe()),
            #[cfg(windows)]
            Self::Generated { owner, .. } => {
                let weak = std::rc::Rc::downgrade(owner);
                Box::new(move || weak.strong_count() != 0)
            }
        }
    }

    pub(super) fn start(
        &mut self,
        name: &str,
        args: &[Scalar],
        kind: ResultKind,
    ) -> Result<Progress, String> {
        match self {
            Self::Sdk(sdk) => sdk.start(name, args, kind),
            #[cfg(windows)]
            Self::Generated { world, .. } => {
                native::invoke(world, name, args, kind).map(Progress::Complete)
            }
        }
    }

    pub(super) fn pump(&mut self) -> Result<Progress, String> {
        match self {
            Self::Sdk(sdk) => sdk.pump(),
            #[cfg(windows)]
            Self::Generated { .. } => Err("a generated AC invocation cannot be pending".into()),
        }
    }

    pub(super) fn int(&mut self, name: &str, args: &[Scalar]) -> Result<i32, String> {
        match self {
            Self::Sdk(sdk) => sdk.int(name, args),
            #[cfg(windows)]
            Self::Generated { world, .. } => {
                match native::invoke(world, name, args, ResultKind::Int)? {
                    Some(Scalar::Int(value)) => Ok(value),
                    _ => Err(format!("unexpected result from generated entry {name:?}")),
                }
            }
        }
    }
}

#[cfg(windows)]
pub(super) use native::prebuild;

#[cfg(windows)]
mod native {
    use super::{Editor, Path, ResultKind, Scalar, SourceSnapshot};
    use ace_native::acmod::generated_world::{
        self, Argument, Frame, ScalarKind, World, WORLD_ENTRY,
    };
    use std::collections::BTreeMap;

    fn tables() -> BTreeMap<String, ScalarKind> {
        use ScalarKind::{Float, Int};
        [
            ("_ag_dimensions", Int),
            ("_ag_effective", Int),
            ("_ag_fields", Float),
            ("_ag_flags", Int),
            ("_ag_identities", Int),
            ("_ag_kinds", Int),
            ("_ag_parents", Int),
            ("_ag_resources", Int),
            ("_ag_spatial_boxes", Float),
            ("_ag_worlds", Float),
        ]
        .into_iter()
        .map(|(name, kind)| (name.to_owned(), kind))
        .collect()
    }

    fn frames() -> BTreeMap<String, Frame> {
        use ScalarKind::{Float, Int};
        let call = |args| Frame::Scalar { args, result: None };
        let mut frames = BTreeMap::from([
            ("app_start".into(), Frame::Call),
            ("app_update".into(), Frame::CallFloat),
            ("_ag_start".into(), Frame::Call),
            ("_ag_reset".into(), call(&[Int, Int, Int])),
            ("_ag_identity".into(), call(&[Int, Int, Int, Int])),
            ("_ag_action".into(), call(&[Int, Int, Int, Int])),
            ("_ag_visibility".into(), Frame::CallInt),
            ("_ag_bind_resource".into(), Frame::CallInt),
            ("_ag_append_field".into(), Frame::CallFloat),
            ("_ag_derive".into(), Frame::Call),
            ("_ag_tick".into(), call(&[Int, Float])),
            ("_ag_spatial_reset".into(), Frame::CallInt),
            ("_ag_spatial_config".into(), call(&[Int, Float])),
        ]);
        for name in [
            "_ag_profile",
            "_ag_version",
            "_ag_status",
            "_ag_error_node",
            "_ag_error_argument",
            "_ag_run_id",
            "_ag_tick_id",
            "_ag_count",
        ] {
            frames.insert(name.into(), Frame::Read(0));
        }
        for name in [
            "_ag_id",
            "_ag_kind",
            "_ag_dimension",
            "_ag_parent",
            "_ag_resource",
            "_ag_local_visible",
            "_ag_visible",
        ] {
            frames.insert(name.into(), Frame::Read(1));
        }
        for name in ["_ag_local", "_ag_field"] {
            frames.insert(
                name.into(),
                Frame::Scalar {
                    args: &[Int, Int],
                    result: Some(Float),
                },
            );
        }
        frames
    }

    fn sources<'a>(
        snapshot: &'a SourceSnapshot,
        scene_digest: &'a str,
    ) -> Result<[(String, &'a str); 3], String> {
        use super::super::super::behavior::{VERSION3, VERSION4};
        if !matches!(snapshot.version.as_str(), VERSION3 | VERSION4) {
            return Err(format!(
                "AC spatial playback has no checked frame contract for {}",
                snapshot.version
            ));
        }
        let author = std::str::from_utf8(&snapshot.bytes).map_err(|e| e.to_string())?;
        Ok([
            (WORLD_ENTRY.to_owned(), &snapshot.source),
            ("world::author".to_owned(), author),
            ("world::scene".to_owned(), scene_digest),
        ])
    }

    pub(crate) fn prebuild(
        editor: &Editor,
        snapshot: &SourceSnapshot,
        out: &Path,
        collections_lib: &Path,
    ) -> Result<(), String> {
        let snapshot = SourceSnapshot::from_bytes_for(
            &snapshot.path,
            snapshot.bytes.clone(),
            super::super::super::behavior::Api::parse(&snapshot.version)?,
        )?;
        generated_world::build_with_tables(
            &sources(&snapshot, &editor.document.hash()?)?,
            &frames(),
            out,
            collections_lib,
            &tables(),
        )
        .map_err(|e| e.to_string())
    }

    pub(super) fn open(
        editor: &Editor,
        snapshot: &SourceSnapshot,
        path: &Path,
    ) -> Result<World, String> {
        World::open_with_tables(
            path,
            &sources(snapshot, &editor.document.hash()?)?,
            &frames(),
            &tables(),
        )
        .map_err(|e| e.to_string())
    }

    pub(super) fn invoke(
        world: &mut World,
        name: &str,
        args: &[Scalar],
        kind: ResultKind,
    ) -> Result<Option<Scalar>, String> {
        let kind = match kind {
            ResultKind::Unit => None,
            ResultKind::Int => Some(ScalarKind::Int),
            ResultKind::Float => Some(ScalarKind::Float),
        };
        if world.result_kind(name).map_err(|e| e.to_string())? != kind {
            return Err(format!(
                "unexpected result frame for generated entry {name:?}"
            ));
        }
        let payload: Vec<_> = args
            .iter()
            .map(|arg| match *arg {
                Scalar::Int(value) => Argument::Int(value),
                Scalar::Float(value) => Argument::Float(value),
            })
            .collect();
        world
            .invoke(name, &payload)
            .map_err(|e| e.to_string())
            .map(|result| {
                result.map(|value| match value {
                    Argument::Int(value) => Scalar::Int(value),
                    Argument::Float(value) => Scalar::Float(value),
                })
            })
    }
}
