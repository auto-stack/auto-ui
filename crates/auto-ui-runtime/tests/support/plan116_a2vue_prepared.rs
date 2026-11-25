use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy)]
pub struct BrowserFixture {
    pub app: &'static str,
}

pub const MUSIC: BrowserFixture = BrowserFixture {
    app: "020-music-player",
};
pub const VIDEO: BrowserFixture = BrowserFixture {
    app: "030-video-player",
};

pub fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
}

impl BrowserFixture {
    pub fn site(self, root: &Path) -> PathBuf {
        root.join(self.app)
    }

    pub fn media(self, root: &Path) -> PathBuf {
        root.join("media").join(self.app)
    }

    pub fn receipt_path(self, root: &Path) -> PathBuf {
        self.site(root).join("preparation.txt")
    }

    pub fn receipt(self, root: &Path) -> io::Result<String> {
        let mut source = blake3::Hasher::new();
        let workspace = repo_root().parent().unwrap();
        for (name, repo) in [
            ("auto-ui", repo_root().to_owned()),
            ("auto-lang", workspace.join("auto-lang")),
            ("auto-web", workspace.join("auto-web")),
            ("auto-down", workspace.join("auto-down")),
        ] {
            hash_bytes(&mut source, name.as_bytes());
            hash_bytes(&mut source, &git(&repo, &["rev-parse", "HEAD"])?);
            hash_bytes(
                &mut source,
                &git(&repo, &["diff", "--binary", "--no-ext-diff", "HEAD"])?,
            );
            let untracked = git(&repo, &["ls-files", "-z", "--others", "--exclude-standard"])?;
            for path in untracked
                .split(|byte| *byte == 0)
                .filter(|path| !path.is_empty())
            {
                hash_bytes(&mut source, path);
                let relative = std::str::from_utf8(path).map_err(io::Error::other)?;
                hash_bytes(&mut source, &fs::read(repo.join(relative))?);
            }
        }

        let site = self.site(root);
        let mut artifacts = blake3::Hasher::new();
        hash_bytes(&mut artifacts, &fs::read(site.join("verify.mjs"))?);
        let dist = site.join("dist");
        if !dist.join("index.html").is_file() {
            return Err(io::Error::other(format!(
                "missing Vite index in {}",
                dist.display()
            )));
        }
        hash_tree(&mut artifacts, &dist)?;
        hash_tree(&mut artifacts, &self.media(root))?;
        Ok(format!(
            "{}\n{}\n{}\n",
            self.app,
            source.finalize(),
            artifacts.finalize()
        ))
    }
}

fn git(repo: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let output = Command::new("git").args(args).current_dir(repo).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(io::Error::other(format!(
            "{}: {}",
            repo.display(),
            String::from_utf8_lossy(&output.stderr)
        )))
    }
}

fn hash_bytes(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn hash_tree(hasher: &mut blake3::Hasher, dir: &Path) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type()?;
        hash_bytes(hasher, entry.file_name().to_string_lossy().as_bytes());
        if kind.is_dir() {
            hasher.update(b"directory");
            hash_tree(hasher, &path)?;
            hasher.update(b"end");
        } else if kind.is_file() {
            hasher.update(b"file");
            hash_bytes(hasher, &fs::read(path)?);
        } else {
            return Err(io::Error::other(format!(
                "unexpected prepared entry: {}",
                path.display()
            )));
        }
    }
    Ok(())
}
