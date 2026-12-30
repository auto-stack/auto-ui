use crate::{Progress, ResultKind, Scalar, Session};
use std::path::Path;

use super::super::{behavior::SourceSnapshot, session::Editor};
#[cfg(windows)]
use super::a2r_world::A2rWorld;

#[cfg(windows)]
pub(super) enum GenWorld {
    Ac(ace_native::acmod::generated_world::World),
    A2r(A2rWorld),
}

pub(super) enum Execution {
    Sdk(Session),
    #[cfg(windows)]
    Generated {
        world: GenWorld,
        owner: std::rc::Rc<()>,
    },
}

impl Execution {
    pub(super) fn open(
        editor: &Editor,
        source: &str,
        snapshot: Option<&SourceSnapshot>,
        modules: Option<&Path>,
        a2r: bool,
    ) -> Result<Self, String> {
        if let Some(dir) = modules {
            let snapshot = snapshot.ok_or("AC Run requires an accepted behavior source")?;
            #[cfg(windows)]
            return Ok(Self::Generated {
                world: if a2r {
                    native::open_a2r(editor, snapshot, dir)?
                } else {
                    native::open(editor, snapshot, dir)?
                },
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

    pub(super) fn backend_name(&self) -> &'static str {
        match self {
            Self::Sdk(_) => "sdk",
            #[cfg(windows)]
            Self::Generated {
                world: GenWorld::Ac(_),
                ..
            } => "ac",
            #[cfg(windows)]
            Self::Generated {
                world: GenWorld::A2r(_),
                ..
            } => "a2r",
        }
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
                native::invoke_raw(world, name, args, kind).map(Progress::Complete)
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
                match native::invoke_raw(world, name, args, ResultKind::Int)? {
                    Some(Scalar::Int(value)) => Ok(value),
                    _ => Err(format!("unexpected result from generated entry {name:?}")),
                }
            }
        }
    }
}

#[cfg(windows)]
pub(super) use native::{prebuild, prebuild_a2r_source_with};

#[cfg(windows)]
pub(super) fn a2r_frames(
    api: super::super::behavior::Api,
) -> std::collections::BTreeMap<String, ace_native::acmod::generated_world::Frame> {
    native::frames(api)
}

#[cfg(windows)]
mod native {
    use super::super::a2r_world;
    use super::{Editor, GenWorld, Path, ResultKind, Scalar, SourceSnapshot};
    use crate::authoring::behavior::Api;
    use crate::authoring::runtime_objects::Dim;
    use ace_native::acmod::generated_world::{
        self, Argument, Frame, ScalarKind, World, WORLD_ENTRY,
    };
    use auto_ui_dialect::{
        ir::{Expr, Stmt, StoreKind, Type},
        UiParser as Parser,
    };
    use auto_val::Op;
    use std::collections::{BTreeMap, BTreeSet};

    fn character(api: Api) -> Option<Dim> {
        match api {
            Api::CharacterV1 | Api::Camera2V1 => Some(Dim::TwoD),
            Api::Character3V1 | Api::Camera3V1 => Some(Dim::ThreeD),
            _ => api.objects(),
        }
    }

    fn camera(api: Api) -> Option<Dim> {
        if matches!(api, Api::CharacterV1 | Api::Character3V1) {
            None
        } else {
            character(api)
        }
    }

    pub(super) fn tables(api: Api) -> BTreeMap<String, ScalarKind> {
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
            ("_ag_worlds", Float),
        ]);
        if api != Api::V1 {
            tables.insert("_ag_spatial_boxes", Float);
        }
        if character(api) == Some(Dim::TwoD) {
            tables.extend([
                ("_ag_char_ids", Int),
                ("_ag_char_member", Int),
                ("_ag_char_nodes", Int),
                ("_ag_char_solids", Int),
                ("_ag_char_w", Float),
            ]);
        }
        if character(api) == Some(Dim::ThreeD) {
            tables.extend([
                ("ag_char3_move::_ag_char3_eff", Int),
                ("_ag_char3_ids", Int),
                ("_ag_char3_member", Int),
                ("_ag_char3_nodes", Int),
                ("_ag_char3_solids", Int),
                ("_ag_char3_w", Float),
            ]);
        }
        if api.objects().is_some() {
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
        if api.triggers().is_some() {
            tables.extend([
                ("_ag_trg_bg", Int),
                ("_ag_trg_bound", Int),
                ("_ag_trg_e_bg", Int),
                ("_ag_trg_e_geo", Int),
                ("_ag_trg_e_pair", Int),
                ("_ag_trg_e_phase", Int),
                ("_ag_trg_e_sg", Int),
                ("_ag_trg_e_sk", Int),
                ("_ag_trg_e_sr", Int),
                ("_ag_trg_e_st", Int),
                ("_ag_trg_ids", Int),
                ("_ag_trg_nodes", Int),
                ("_ag_trg_prev", Int),
                ("_ag_trg_radius", Float),
                ("_ag_trg_sg", Int),
                ("_ag_trg_shape", Int),
                ("_ag_trg_sk", Int),
                ("_ag_trg_sr_id", Int),
                ("_ag_trg_sr", Int),
                ("_ag_trg_st", Int),
                ("_ag_trg_subj_id", Int),
                ("_ag_trg_subj", Int),
            ]);
        }
        if api.sprites() {
            tables.extend(
                [
                    "_ag_spr_ah",
                    "_ag_spr_assets",
                    "_ag_spr_aw",
                    "_ag_spr_df",
                    "_ag_spr_dh",
                    "_ag_spr_dw",
                    "_ag_spr_dx",
                    "_ag_spr_dy",
                    "_ag_spr_f",
                    "_ag_spr_h",
                    "_ag_spr_ids",
                    "_ag_spr_nodes",
                    "_ag_spr_sa",
                    "_ag_spr_seen",
                    "_ag_spr_sf",
                    "_ag_spr_sgen",
                    "_ag_spr_sh",
                    "_ag_spr_sw",
                    "_ag_spr_sx",
                    "_ag_spr_sy",
                    "_ag_spr_w",
                    "_ag_spr_x",
                    "_ag_spr_y",
                ]
                .into_iter()
                .map(|name| (name, Int)),
            );
        }
        if api.node_animation() {
            tables.extend([
                ("_ag_vis_assets", Int),
                ("_ag_vis_c", Int),
                ("_ag_vis_counts", Int),
                ("_ag_vis_ids", Int),
                ("_ag_vis_l", Int),
                ("_ag_vis_nodes", Int),
                ("_ag_vis_p", Float),
                ("_ag_vis_sc", Int),
                ("_ag_vis_sg", Int),
                ("_ag_vis_sl", Int),
                ("_ag_vis_sp", Float),
                ("_ag_vis_sy", Float),
                ("_ag_vis_y", Float),
            ]);
        }
        if api.audio() {
            tables.extend([
                ("_ag_audio_ord", Int),
                ("_ag_audio_cue", Int),
                ("_ag_audio_gain", Float),
                ("_ag_audio_vk", Int),
                ("_ag_audio_ve", Int),
            ]);
        }
        if api.hud() {
            tables.extend([("_ag_hud_chars", Int), ("_ag_hud_put::codes", Int)]);
        }
        tables
            .into_iter()
            .map(|(name, kind)| (name.to_owned(), kind))
            .collect()
    }

    pub(super) fn frames(api: Api) -> BTreeMap<String, Frame> {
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
        ]);
        if api != Api::V1 {
            frames.insert("_ag_spatial_reset".into(), Frame::CallInt);
            frames.insert("_ag_spatial_config".into(), call(&[Int, Float]));
        }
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
        if character(api) == Some(Dim::TwoD) {
            for name in ["_ag_char_map", "_ag_char_input"] {
                frames.insert(name.into(), call(&[Int, Int]));
            }
        }
        if character(api) == Some(Dim::ThreeD) {
            for name in ["_ag_char3_map", "_ag_char3_input"] {
                frames.insert(name.into(), call(&[Int, Int]));
            }
        }
        if camera(api) == Some(Dim::TwoD) {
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
        if api.objects().is_some() {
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
        if camera(api) == Some(Dim::ThreeD) {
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
        if api.triggers().is_some() {
            frames.insert("_ag_trg_map".into(), call(&[Int, Int]));
            for name in [
                "_ag_trg_status",
                "_ag_trg_run",
                "_ag_trg_tick",
                "_ag_trg_count_v",
                "_ag_trg_req_v",
                "_ag_trg_req_tick_v",
                "_ag_trg_seq_v",
                "_ag_trg_zero",
            ] {
                frames.insert(name.into(), Frame::Read(0));
            }
            for index in 0..8 {
                frames.insert(format!("_ag_trg_b{index}"), Frame::Read(1));
                frames.insert(format!("_ag_trg_e{index}"), Frame::Read(1));
            }
            frames.insert("_ag_trg_b8".into(), float_read(&[Int]));
        }
        if api.sprites() {
            for name in ["_ag_spr_map", "_ag_spr_img", "_ag_spr_defh"] {
                frames.insert(name.into(), call(&[Int, Int, Int]));
            }
            frames.insert("_ag_spr_def".into(), call(&[Int, Int, Int, Int]));
            for name in [
                "_ag_spr_status",
                "_ag_spr_count",
                "_ag_spr_run",
                "_ag_spr_tick",
            ] {
                frames.insert(name.into(), Frame::Read(0));
            }
            frames.insert("_ag_spr_pv".into(), Frame::Read(2));
            frames.insert(
                "_ag_spr_qv".into(),
                Frame::Transaction {
                    args: &[Int, Int],
                    result: Int,
                },
            );
        }
        if api.node_animation() {
            frames.insert("_ag_vis_map".into(), call(&[Int, Int, Int, Int]));
            for name in [
                "_ag_vis_status",
                "_ag_vis_count",
                "_ag_vis_run",
                "_ag_vis_tick",
            ] {
                frames.insert(name.into(), Frame::Read(0));
            }
            frames.insert("_ag_vis_pi".into(), Frame::Read(2));
            frames.insert("_ag_vis_pf".into(), float_read(&[Int, Int]));
            for (name, result) in [("_ag_vis_qi", Int), ("_ag_vis_qf", Float)] {
                frames.insert(
                    name.into(),
                    Frame::Transaction {
                        args: &[Int, Int],
                        result,
                    },
                );
            }
        }
        if api.audio() {
            frames.insert("_ag_audio_config".into(), Frame::CallInt);
            for name in [
                "_ag_audio_run",
                "_ag_audio_tick",
                "_ag_audio_bundle_id",
                "_ag_audio_count",
            ] {
                frames.insert(name.into(), Frame::Read(0));
            }
            frames.insert("_ag_audio_i".into(), Frame::Read(2));
            frames.insert("_ag_audio_g".into(), float_read(&[Int]));
        }
        if api.hud() {
            frames.insert("_ag_hud_config".into(), call(&[Int, Int, Int]));
            frames.insert("_ag_hud_config_code".into(), call(&[Int, Int]));
            frames.insert("_ag_hud_visible".into(), Frame::Read(1));
            frames.insert("_ag_hud_length".into(), Frame::Read(1));
            frames.insert("_ag_hud_code".into(), Frame::Read(2));
        }
        frames
    }

    fn admitted_api(snapshot: &SourceSnapshot) -> Result<Api, String> {
        let api = Api::parse(&snapshot.version)?;
        match api {
            Api::V1
            | Api::SegmentV3
            | Api::SweepV4
            | Api::CharacterV1
            | Api::Character3V1
            | Api::Camera2V1
            | Api::Camera3V1
            | Api::Objects2V1
            | Api::Objects3V1
            | Api::Triggers2V1
            | Api::Triggers3V1
            | Api::Sprites2V1
            | Api::NodeAnimation3V1
            | Api::Hud2V1
            | Api::Hud3V1
            | Api::Audio2V1
            | Api::Audio3V1
            | Api::Components2V1
            | Api::Components3V1 => Ok(api),
            _ => Err(format!(
                "AC playback has no checked frame contract for {}",
                snapshot.version
            )),
        }
    }

    pub(super) fn float_locals(api: Api, author: &str) -> Result<BTreeSet<String>, String> {
        let mut locals = BTreeSet::new();
        if character(api) != Some(Dim::ThreeD) {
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

    pub(crate) fn prebuild_a2r_source_with(
        source: &str,
        author: &str,
        api: Api,
        out: &Path,
        frames: &std::collections::BTreeMap<String, Frame>,
    ) -> Result<(), String> {
        let locals = float_locals(api, author)?;
        a2r_world::build(
            source,
            frames,
            out,
            &tables(api),
            &locals.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    }

    pub(crate) fn prebuild(
        editor: &Editor,
        snapshot: &SourceSnapshot,
        out: &Path,
        collections_lib: &Path,
        a2r: bool,
    ) -> Result<(), String> {
        let api = admitted_api(snapshot)?;
        let snapshot = SourceSnapshot::from_bytes_for(&snapshot.path, snapshot.bytes.clone(), api)?;
        let scene_digest = editor.document.hash()?;
        let sources = sources(&snapshot, &scene_digest)?;
        let locals = float_locals(api, sources[1].1)?;
        if a2r {
            return a2r_world::build(
                sources[0].1,
                &frames(api),
                out,
                &tables(api),
                &locals.iter().map(String::as_str).collect::<Vec<_>>(),
            );
        }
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
    ) -> Result<GenWorld, String> {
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
        .map(GenWorld::Ac)
        .map_err(|e| e.to_string())
    }

    pub(super) fn open_a2r(
        editor: &Editor,
        snapshot: &SourceSnapshot,
        path: &Path,
    ) -> Result<GenWorld, String> {
        let api = admitted_api(snapshot)?;
        let scene_digest = editor.document.hash()?;
        let sources = sources(snapshot, &scene_digest)?;
        a2r_world::A2rWorld::open(path, sources[0].1, &frames(api)).map(GenWorld::A2r)
    }

    pub(super) fn invoke_raw(
        world: &mut GenWorld,
        name: &str,
        args: &[Scalar],
        kind: ResultKind,
    ) -> Result<Option<Scalar>, String> {
        let expected = match kind {
            ResultKind::Unit => None,
            ResultKind::Int => Some(ScalarKind::Int),
            ResultKind::Float => Some(ScalarKind::Float),
        };
        match world {
            GenWorld::Ac(world) => {
                if world.result_kind(name).map_err(|e| e.to_string())? != expected {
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
            GenWorld::A2r(world) => {
                if world.result_kind(name)? != expected {
                    return Err(format!(
                        "unexpected result frame for generated entry {name:?}"
                    ));
                }
                let payload: Vec<_> = args
                    .iter()
                    .map(|arg| match *arg {
                        Scalar::Int(value) => a2r_world::Arg::Int(value),
                        Scalar::Float(value) => a2r_world::Arg::Float(value),
                    })
                    .collect();
                world.invoke(name, &payload).map(|result| {
                    result.map(|value| match value {
                        a2r_world::Arg::Int(value) => Scalar::Int(value),
                        a2r_world::Arg::Float(value) => Scalar::Float(value),
                    })
                })
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn components_2d_and_3d_apis_are_admitted_with_full_frames_and_tables() {
            for (api, expected_frame, expected_table) in [
                (Api::Components2V1, "_ag_spr_qv", "_ag_spr_nodes"),
                (Api::Components3V1, "_ag_vis_qf", "_ag_vis_nodes"),
                (Api::Hud3V1, "_ag_hud_code", "_ag_hud_chars"),
            ] {
                let snap = SourceSnapshot::from_bytes_for(
                    Path::new("world.at"),
                    b"fn app_start() {}\nfn app_update(dt float) {}\n".to_vec(),
                    api,
                )
                .expect("snapshot");
                assert_eq!(admitted_api(&snap).expect("admitted"), api);
                let f = frames(api);
                assert!(f.contains_key("app_start"));
                assert!(f.contains_key("app_update"));
                assert!(f.contains_key("_ag_audio_g"));
                assert!(f.contains_key("_ag_hud_code"));
                assert!(f.contains_key(expected_frame));
                let t = tables(api);
                assert!(t.contains_key("_ag_trg_e_pair"));
                assert!(t.contains_key(expected_table));
            }
            let unsupported = SourceSnapshot::from_bytes_for(
                Path::new("world.at"),
                b"fn app_start() {}\nfn app_update(dt float) {}\n".to_vec(),
                Api::Topdown2V1,
            )
            .expect("topdown snapshot");
            let err = admitted_api(&unsupported).unwrap_err();
            assert!(err.contains("no checked frame contract"), "{err}");
        }
    }
}
