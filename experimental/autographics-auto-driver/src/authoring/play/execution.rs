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
    use crate::authoring::behavior::Api;
    use ace_native::acmod::generated_world::{
        self, Argument, Frame, ScalarKind, World, WORLD_ENTRY,
    };
    use auto_lang_core::{
        ast::{Expr, Stmt, StoreKind, Type},
        parser::Parser,
    };
    use auto_val::Op;
    use std::collections::{BTreeMap, BTreeSet};

    fn tables(api: Api) -> BTreeMap<String, ScalarKind> {
        use ScalarKind::{Float, Int};
        let mut tables = BTreeMap::from([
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
        ]);
        if matches!(api, Api::CharacterV1 | Api::Camera2V1 | Api::Objects2V1) {
            tables.extend([
                ("_ag_char_ids", Int),
                ("_ag_char_member", Int),
                ("_ag_char_nodes", Int),
                ("_ag_char_solids", Int),
                ("_ag_char_w", Float),
            ]);
        }
        if matches!(api, Api::Character3V1 | Api::Camera3V1) {
            tables.extend([
                ("ag_char3_move::_ag_char3_eff", Int),
                ("_ag_char3_ids", Int),
                ("_ag_char3_member", Int),
                ("_ag_char3_nodes", Int),
                ("_ag_char3_solids", Int),
                ("_ag_char3_w", Float),
            ]);
        }
        if api == Api::Objects2V1 {
            tables.extend([
                ("_ag_obj_gen", Int),
                ("_ag_obj_ids", Int),
                ("_ag_obj_live", Int),
                ("_ag_obj_nodes", Int),
                ("_ag_obj_tmpl", Int),
                ("_ag_obj_vis", Int),
                ("_ag_obj_x", Float),
                ("_ag_obj_y", Float),
                ("_ag_obj_z", Float),
            ]);
        }
        tables
            .into_iter()
            .map(|(name, kind)| (name.to_owned(), kind))
            .collect()
    }

    fn frames(api: Api) -> BTreeMap<String, Frame> {
        use ScalarKind::{Float, Int};
        let call = |args| Frame::Scalar { args, result: None };
        let float_read = |args| Frame::Scalar {
            args,
            result: Some(Float),
        };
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
            frames.insert(name.into(), float_read(&[Int, Int]));
        }
        if matches!(api, Api::CharacterV1 | Api::Camera2V1 | Api::Objects2V1) {
            for name in ["_ag_char_map", "_ag_char_input"] {
                frames.insert(name.into(), call(&[Int, Int]));
            }
        }
        if matches!(api, Api::Character3V1 | Api::Camera3V1) {
            for name in ["_ag_char3_map", "_ag_char3_input"] {
                frames.insert(name.into(), call(&[Int, Int]));
            }
        }
        if matches!(api, Api::Camera2V1 | Api::Objects2V1) {
            for name in [
                "_ag_cam2_status",
                "_ag_cam2_target",
                "_ag_cam2_run",
                "_ag_cam2_tick",
            ] {
                frames.insert(name.into(), Frame::Read(0));
            }
            for name in [
                "_ag_cam2_min_x_v",
                "_ag_cam2_min_y_v",
                "_ag_cam2_max_x_v",
                "_ag_cam2_max_y_v",
                "_ag_cam2_view_w_v",
                "_ag_cam2_view_h_v",
            ] {
                frames.insert(name.into(), float_read(&[]));
            }
        }
        if api == Api::Objects2V1 {
            frames.insert("_ag_obj_map".into(), call(&[Int, Int]));
            for name in [
                "_ag_obj_status",
                "_ag_obj_count",
                "_ag_obj_run",
                "_ag_obj_tick",
            ] {
                frames.insert(name.into(), Frame::Read(0));
            }
            for name in ["_ag_obj_gv", "_ag_obj_tv", "_ag_obj_vv"] {
                frames.insert(name.into(), Frame::Read(1));
            }
            for name in ["_ag_obj_xv", "_ag_obj_yv", "_ag_obj_zv"] {
                frames.insert(name.into(), float_read(&[Int]));
            }
        }
        if api == Api::Camera3V1 {
            frames.insert("_ag_cam3_basis".into(), call(&[Float, Float, Float, Float]));
            frames.insert("_ag_cam3_orbit".into(), call(&[Float, Float, Float]));
            for name in [
                "_ag_cam3_status",
                "_ag_cam3_target",
                "_ag_cam3_run",
                "_ag_cam3_tick",
                "_ag_cam3_proj_v",
            ] {
                frames.insert(name.into(), Frame::Read(0));
            }
            for name in [
                "_ag_cam3_yaw_v",
                "_ag_cam3_pitch_v",
                "_ag_cam3_dist_v",
                "_ag_cam3_size_v",
            ] {
                frames.insert(name.into(), float_read(&[]));
            }
        }
        frames
    }

    fn admitted_api(snapshot: &SourceSnapshot) -> Result<Api, String> {
        let api = Api::parse(&snapshot.version)?;
        match api {
            Api::SegmentV3
            | Api::SweepV4
            | Api::CharacterV1
            | Api::Character3V1
            | Api::Camera2V1
            | Api::Camera3V1
            | Api::Objects2V1 => Ok(api),
            _ => Err(format!(
                "AC spatial playback has no checked frame contract for {}",
                snapshot.version
            )),
        }
    }

    fn float_locals(api: Api, author: &str) -> Result<BTreeSet<String>, String> {
        let mut locals = BTreeSet::new();
        if !matches!(api, Api::Character3V1 | Api::Camera3V1) {
            return Ok(locals);
        }
        let parsed = Parser::from(author)
            .parse()
            .map_err(|e| format!("generated movement layout: {e:?}"))?;
        for statement in parsed.stmts {
            let Stmt::Fn(function) = statement else {
                continue;
            };
            let mut integer_differences = BTreeSet::new();
            let mut float_factors = BTreeSet::new();
            for statement in &function.body.stmts {
                match statement {
                    Stmt::Store(store) if matches!(store.kind, StoreKind::Var) => {
                        match (&store.ty, &store.expr) {
                            (Type::Unknown, Expr::Bina(left, Op::Sub, right))
                                if matches!(left.as_ref(), Expr::Ident(_))
                                    && matches!(right.as_ref(), Expr::Ident(_)) =>
                            {
                                integer_differences.insert(store.name.as_str());
                            }
                            (_, Expr::Float(..)) => {
                                float_factors.insert(store.name.as_str());
                            }
                            _ => {}
                        }
                    }
                    Stmt::Expr(Expr::Bina(target, Op::Asn, value)) => {
                        let Expr::Ident(name) = target.as_ref() else {
                            continue;
                        };
                        let Expr::Bina(left, Op::Mul, factor) = value.as_ref() else {
                            continue;
                        };
                        if integer_differences.contains(name.as_str())
                            && matches!(left.as_ref(), Expr::Ident(left) if left == name)
                            && matches!(factor.as_ref(), Expr::Ident(factor) if float_factors.contains(factor.as_str()))
                        {
                            locals.insert(format!("{}::{name}", function.name));
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(locals)
    }

    fn sources<'a>(
        snapshot: &'a SourceSnapshot,
        scene_digest: &'a str,
    ) -> Result<[(String, &'a str); 3], String> {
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
        let api = admitted_api(snapshot)?;
        let snapshot = SourceSnapshot::from_bytes_for(&snapshot.path, snapshot.bytes.clone(), api)?;
        let scene_digest = editor.document.hash()?;
        let sources = sources(&snapshot, &scene_digest)?;
        let locals = float_locals(api, sources[1].1)?;
        generated_world::build_with_layout(
            &sources,
            &frames(api),
            out,
            collections_lib,
            &tables(api),
            &locals.iter().map(String::as_str).collect::<Vec<_>>(),
        )
        .map_err(|e| e.to_string())
    }

    pub(super) fn open(
        editor: &Editor,
        snapshot: &SourceSnapshot,
        path: &Path,
    ) -> Result<World, String> {
        let api = admitted_api(snapshot)?;
        let scene_digest = editor.document.hash()?;
        let sources = sources(snapshot, &scene_digest)?;
        let locals = float_locals(api, sources[1].1)?;
        World::open_with_layout(
            path,
            &sources,
            &frames(api),
            &tables(api),
            &locals.iter().map(String::as_str).collect::<Vec<_>>(),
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
