use super::*;
use std::io::{Read, Write};

pub(super) struct Bundle {
    root: PathBuf,
    files: Map<Entry>,
    bytes: usize,
}
struct Entry {
    length: usize,
    hash: [u8; 32],
    packed: Option<Vec<u8>>,
}
const LIMIT: usize = 512 * 1024 * 1024;

impl Bundle {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            files: Map::new(),
            bytes: 0,
        }
    }
    fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String> {
        let path = relative(&self.root, name)?;
        let mut bytes = vec![];
        std::fs::File::open(path)
            .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        if bytes.len() > limit {
            return Err("bundle or dependency exceeds size limit".into());
        }
        Ok(bytes)
    }
    pub(super) fn reference(&mut self, name: &str) -> Result<(), String> {
        if self.files.get(name).is_some_and(|f| f.packed.is_none()) {
            return Ok(());
        }
        let data = self.read(name, LIMIT - self.bytes)?;
        self.put(name, data, false)
    }
    pub(super) fn add(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.put(name, bytes, true)
    }
    fn put(&mut self, name: &str, bytes: Vec<u8>, packed: bool) -> Result<(), String> {
        let hash = Sha256::digest(&bytes).into();
        if let Some(old) = self.files.get(name) {
            if old.hash != hash {
                return Err(format!("bundle path collision: {name}"));
            }
            return Ok(());
        }
        if self.files.keys().any(|s| s.eq_ignore_ascii_case(name)) {
            return Err(format!("case ambiguous bundle path: {name}"));
        }
        self.bytes += bytes.len();
        if self.bytes > LIMIT || self.files.len() >= 4096 {
            return Err("bundle exceeds 512 MiB or 4096 paths".into());
        }
        self.files.insert(
            name.into(),
            Entry {
                length: bytes.len(),
                hash,
                packed: packed.then_some(bytes),
            },
        );
        Ok(())
    }
    pub(super) fn identity(&self) -> Result<(usize, String), String> {
        let mut hash = Sha256::new();
        for (path, entry) in &self.files {
            hash.update((path.len() as u64).to_le_bytes());
            hash.update(path.as_bytes());
            hash.update(entry.hash);
        }
        Ok((self.bytes, format!("{:x}", hash.finalize())))
    }
}
impl World {
    /// Export the reachable project in editable Atom syntax. Leave glTF
    /// dependencies byte-identical and change only procedural source references.
    pub fn export_atom(&self, dest: impl AsRef<Path>) -> Result<PathBuf, String> {
        self.save_project(dest.as_ref(), true)
    }
    /// Copy only the dependency closure to a fresh folder. Recipe libraries
    /// become compact embedded definitions. External glTF URIs stay relative.
    pub fn bundle(&self, dest: impl AsRef<Path>) -> Result<PathBuf, String> {
        self.save_project(dest.as_ref(), false)
    }
    fn save_project(&self, dest: &Path, atom: bool) -> Result<PathBuf, String> {
        use super::super::atom::{encode, is_recipe};
        let files = &self.0.files;
        let main = if files.files.contains_key("entities.age3d.json") {
            "entities.age3d.json"
        } else {
            files.files.keys().next().ok_or("empty bundle")?
        };
        let mut names = Map::new();
        let mut seen = BTreeSet::new();
        for (name, entry) in &files.files {
            let output = if atom && entry.packed.is_some() {
                if is_recipe(name) {
                    format!("{}.at", name.rsplit_once('.').unwrap().0)
                } else {
                    format!(
                        "{}.age3d.at",
                        name.rsplit_once('.').map_or(name.as_str(), |p| p.0)
                    )
                }
            } else {
                name.clone()
            };
            if !seen.insert(output.to_lowercase()) {
                return Err(format!("ambiguous output path {output}"));
            }
            names.insert(name.clone(), output);
        }
        std::fs::create_dir(dest).map_err(|e| format!("choose a new bundle directory: {e}"))?;
        for (path, entry) in &files.files {
            let out = dest.join(&names[path]);
            let data;
            let bytes = match &entry.packed {
                Some(v) if atom => {
                    let mut doc = super::super::recipe::strict_json(v)?;
                    if let Some(entities) = doc.get_mut("entities").and_then(Value::as_array_mut) {
                        for e in entities {
                            let source = e["asset"]["source"]
                                .as_str()
                                .ok_or("expected asset source")?;
                            let output = names
                                .get(source)
                                .ok_or_else(|| format!("missing {source} in asset bundle"))?
                                .clone();
                            e["asset"]["source"] = json!(output);
                        }
                    }
                    data = encode(&doc)
                        .map_err(|e| format!("{path}: {e}"))?
                        .into_bytes();
                    &data
                }
                Some(v) => v,
                None => {
                    data = files.read(path, entry.length)?;
                    if Sha256::digest(&data)[..] != entry.hash {
                        return Err(format!("{path} changed, reload the world"));
                    }
                    &data
                }
            };
            std::fs::create_dir_all(out.parent().ok_or("expected relative file")?)
                .map_err(|e| e.to_string())?;
            std::fs::File::create_new(out)
                .and_then(|mut f| f.write_all(bytes))
                .map_err(|e| format!("{path}: {e}"))?;
        }
        let path = dest.join(&names[main]);
        let check = World::load(&path)?;
        let signature = |w: &World| -> Result<Value, String> {
            let mut stats = serde_json::to_value(w.stats()).map_err(|e| e.to_string())?;
            if atom {
                let fields = stats.as_object_mut().unwrap();
                fields.remove("sha256");
                fields.remove("packed_bytes");
            }
            Ok(stats)
        };
        if signature(&check)? != signature(self)? {
            return Err("bundle failed its reload check".into());
        }
        Ok(path)
    }
}
