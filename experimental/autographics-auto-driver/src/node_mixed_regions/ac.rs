//! Bind the original generator output and its author closure to one AC
//! module. The ordinary mixed-region host owns its presentation and input.

use super::{parse_mixed_regions_artifact, MixedRegionsUiApp, NODE_UI_MIXED_REGIONS_SCHEMA};
use crate::node_ui::{collect_bindings, ArtifactClick, ArtifactElement, NodeUiApp, UiArtifact};
use ace_native::acmod::generated_world::{self, Frame, World, WORLD_ENTRY};
use agp::renderer::capture::sha256_hex;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Deserialize)]
struct Generation {
    api: String,
    ui_schema: String,
    user_source_sha256: String,
    user_source_bytes: usize,
    closure: Vec<AuthorModule>,
    provenance: Provenance,
}

#[derive(Deserialize)]
struct Provenance {
    world_sha256: String,
}

#[derive(Deserialize)]
struct AuthorModule {
    name: String,
    sha256: String,
    bytes: usize,
}

struct Input {
    artifact: UiArtifact,
    sources: Vec<(String, String)>,
    frames: BTreeMap<String, Frame>,
}

impl Input {
    fn read(ui: &Path, world: &Path) -> Result<Self, String> {
        let read = |path: &Path| {
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))
        };
        let directory = world
            .parent()
            .ok_or("generated world requires a directory")?;
        let identity = read(&directory.join("identity.json"))?;
        let generation: Generation = serde_json::from_str(&identity)
            .map_err(|e| format!("mixed-region generation identity: {e}"))?;
        let world = read(world)?;
        let world_hash = sha256_hex(world.as_bytes());
        let ui = read(ui)?;
        let artifact = parse_mixed_regions_artifact(&ui)?;
        if generation.api != NODE_UI_MIXED_REGIONS_SCHEMA
            || generation.ui_schema != artifact.schema
            || generation.user_source_sha256 != world_hash
            || generation.provenance.world_sha256 != world_hash
            || generation.user_source_bytes != world.len()
            || artifact.world_sha256 != world_hash
            || generation.closure.is_empty()
        {
            return Err("mixed-region generated world identity differs".into());
        }
        let mut names = BTreeSet::new();
        let mut sources = vec![
            (WORLD_ENTRY.into(), world),
            ("world::ui".into(), ui),
            ("world::identity".into(), identity),
        ];
        for module in generation.closure {
            if module.name.is_empty()
                || !module
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !names.insert(module.name.clone())
            {
                return Err(format!(
                    "invalid mixed-region author module {:?}",
                    module.name
                ));
            }
            let source = read(
                &directory
                    .join("closure")
                    .join(format!("{}.at", module.name)),
            )?;
            if source.len() != module.bytes || sha256_hex(source.as_bytes()) != module.sha256 {
                return Err(format!(
                    "mixed-region author module {} differs",
                    module.name
                ));
            }
            sources.push((format!("author::{}", module.name), source));
        }
        let frames = callback_frames(&artifact)?;
        Ok(Self {
            artifact,
            sources,
            frames,
        })
    }

    fn source_refs(&self) -> Vec<(String, &str)> {
        self.sources
            .iter()
            .map(|(key, source)| (key.clone(), source.as_str()))
            .collect()
    }
}

pub fn prebuild(ui: &Path, world: &Path, out: &Path, collections: &Path) -> Result<(), String> {
    let input = Input::read(ui, world)?;
    generated_world::build(&input.source_refs(), &input.frames, out, collections)
        .map_err(|e| e.to_string())
}

pub fn open(ui: &Path, world: &Path, modules: &Path) -> Result<MixedRegionsUiApp, String> {
    let input = Input::read(ui, world)?;
    let machine =
        World::open(modules, &input.source_refs(), &input.frames).map_err(|e| e.to_string())?;
    let name = world
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("world");
    let ui = NodeUiApp::new_with_machine(input.artifact, &input.sources[0].1, name, machine)?;
    Ok(MixedRegionsUiApp { ui })
}

/// Build the A2R generated-world module for a mixed-region product.
pub fn build_a2r(ui: &Path, world: &Path, out: &Path) -> Result<(), String> {
    let input = Input::read(ui, world)?;
    crate::authoring::play::a2r_world::build_generated_world(
        &input.sources[0].1,
        &input.frames,
        out,
    )
}

/// Open the mixed-region product through an A2R module instead of the AC VM.
pub fn open_a2r(ui: &Path, world: &Path, modules: &Path) -> Result<MixedRegionsUiApp, String> {
    let input = Input::read(ui, world)?;
    let mut machine = crate::authoring::play::a2r_world::A2rWorld::open(
        modules,
        &input.sources[0].1,
        &input.frames,
    )?;
    machine.invoke("main", &[])?;
    let name = world
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("world");
    let ui = NodeUiApp::new_with_a2r_machine(
        input.artifact,
        &input.sources[0].1,
        name,
        crate::authoring::behavior::Api::MixedRegions2,
        machine,
    )?;
    Ok(MixedRegionsUiApp { ui })
}

fn callback_frames(artifact: &UiArtifact) -> Result<BTreeMap<String, Frame>, String> {
    let mut frames = BTreeMap::from([
        ("app_start".into(), Frame::Call),
        ("app_update".into(), Frame::CallFloat),
    ]);
    for row in NodeUiApp::artifact_rows(artifact)? {
        let def = &artifact.defs[&row.def];
        if def.texts != 0 {
            record(
                &mut frames,
                &format!("{}_ui_text_len", def.prefix),
                Frame::Read(2),
            )?;
            record(
                &mut frames,
                &format!("{}_ui_text_at", def.prefix),
                Frame::Read(3),
            )?;
        }
        clicks(&row.elements, row.is_root, &mut frames)?;
        let mut getters = BTreeSet::new();
        // The renderer visits the same field references to fill its accepted
        // presentation. Here we collect their names without a live root.
        collect_bindings(
            &row.elements,
            &row.path,
            row.is_root,
            &mut |name| {
                getters.insert(name.to_owned());
                None
            },
            &mut BTreeMap::new(),
            &mut BTreeMap::new(),
            &mut 0,
        );
        for getter in getters {
            record(&mut frames, &getter, Frame::Read(0))?;
        }
    }
    Ok(frames)
}

fn record(frames: &mut BTreeMap<String, Frame>, name: &str, frame: Frame) -> Result<(), String> {
    if frames
        .insert(name.to_owned(), frame)
        .is_some_and(|prior| prior != frame)
        || name == "main"
    {
        return Err(format!("conflicting mixed-region frame for {name:?}"));
    }
    Ok(())
}

fn clicks(
    elements: &[ArtifactElement],
    is_root: bool,
    frames: &mut BTreeMap<String, Frame>,
) -> Result<(), String> {
    for element in elements {
        match element {
            ArtifactElement::Button { click, .. }
            | ArtifactElement::Embed {
                click: Some(click), ..
            } => record_click(frames, is_root, click)?,
            ArtifactElement::Container { children, .. }
            | ArtifactElement::If { then: children, .. } => {
                clicks(children, is_root, frames)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn record_click(
    frames: &mut BTreeMap<String, Frame>,
    is_root: bool,
    click: &ArtifactClick,
) -> Result<(), String> {
    let (arg, frame) = if is_root {
        ("none", Frame::Call)
    } else {
        ("index", Frame::CallInt)
    };
    if click.arg != arg {
        return Err(format!(
            "mixed-region arguments differ for {:?}",
            click.fn_name
        ));
    }
    if matches!(click.fn_name.as_str(), "app_start" | "app_update") {
        return Err(format!(
            "mixed-region click names a lifecycle callback {:?}",
            click.fn_name
        ));
    }
    record(frames, &click.fn_name, frame)
}
