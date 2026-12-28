use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256, Sha512};

fn digest(input: impl Read, size: u64) -> Option<[u8; 32]> {
    let mut hash = Sha256::new();
    let read = std::io::copy(&mut input.take(size + 1), &mut hash).ok()?;
    (read == size).then(|| hash.finalize().into())
}

type Files = BTreeMap<PathBuf, (u64, [u8; 32])>;

// Derive a cache key only from a decoded digest. No downloads, extraction or archive-controlled I/O.
pub(super) fn archive(sri: &str) -> Option<(PathBuf, [u8; 64])> {
    let hash: [u8; 64] = STANDARD.decode(sri).ok()?.try_into().ok()?;
    let key = format!("{:x}", sha2::digest::Output::<Sha512>::from(hash));
    let cache = if cfg!(windows) {
        "AppData/Local/npm-cache"
    } else {
        ".npm"
    };
    let archive = std::env::home_dir()?
        .join(cache)
        .join("_cacache/content-v2/sha512")
        .join(&key[..2])
        .join(&key[2..4])
        .join(&key[4..]);
    if !archive.is_absolute()
        || archive
            .ancestors()
            .any(|p| p.symlink_metadata().map_or(true, |m| linked(&m)))
    {
        return None;
    }
    archive
        .symlink_metadata()
        .ok()?
        .is_file()
        .then_some((archive, hash))
}

fn package_files(sri: &str, package: &Path, files: &mut Files) -> Option<()> {
    const MB: u64 = 1024 * 1024;
    let (archive, hash) = archive(sri)?;
    let meta = archive.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 32 * MB {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(archive)
        .ok()?
        .take(32 * MB + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 != meta.len() || Sha512::digest(&bytes)[..] != hash {
        return None;
    }
    let mut tar = tar::Archive::new(GzDecoder::new(&bytes[..]).take(128 * MB));
    for entry in tar.entries().ok()?.raw(true) {
        let entry = entry.ok()?;
        if CANCEL.load(Relaxed) || files.len() >= 100_000 || !entry.header().entry_type().is_file()
        {
            return None;
        }
        let path = entry.path().ok()?;
        let rel = path.strip_prefix("package").ok()?;
        if rel.as_os_str().is_empty()
            || rel.to_str()?.contains(['\\', ':'])
            || rel
                .components()
                .any(|c| !matches!(c, Component::Normal(_)) || c.as_os_str() == "node_modules")
        {
            return None;
        }
        let path = package.join(rel);
        let size = entry.size();
        if size > 128 * MB || files.insert(path, (size, digest(entry, size)?)).is_some() {
            return None;
        }
    }
    files
        .contains_key(&package.join("package.json"))
        .then_some(())
}

// The external lock describes the reproducible install. The hidden npm lock describes
// what was actually installed. Neither is a list of paths that we may open or remove.
pub(super) struct Npm {
    files: Files,
    installed: SystemTime,
    missing: BTreeMap<PathBuf, String>,
    #[cfg(target_os = "macos")]
    bins: BTreeMap<PathBuf, PathBuf>,
}

impl Npm {
    pub(super) fn load(base: &Path, proof: &mut Stamp) -> Option<Self> {
        let dir = base.parent()?;
        if [
            "yarn.lock",
            "pnpm-lock.yaml",
            "pnpm-workspace.yaml",
            ".yarnrc.yml",
            ".yarnrc",
            ".pnp.cjs",
            ".pnp.js",
            "node_modules/.modules.yaml",
            "node_modules/.yarn-integrity",
            "node_modules/.yarn-state.yml",
            "bun.lock",
            "bun.lockb",
            "npm-shrinkwrap.json",
            "patches",
            "node_modules/.cache",
            "node_modules/.vite",
            "node_modules/.pnpm",
        ]
        .iter()
        .any(|name| !absent(&dir.join(name)))
        {
            return None;
        }
        let manifest = json(&dir.join("package.json"), proof)?;
        if manifest.get("workspaces").is_some()
            || manifest
                .get("packageManager")
                .is_some_and(|s| !s.as_str().is_some_and(|v| v.starts_with("npm@")))
        {
            return None;
        }
        let lock = json(&dir.join("package-lock.json"), proof)?;
        let marker = base.join(".package-lock.json");
        let hidden = json(&marker, proof)?;
        let installed = marker.symlink_metadata().ok()?.modified().ok()?;
        if !matches!(lock["lockfileVersion"].as_u64(), Some(2 | 3))
            || hidden["lockfileVersion"] != 3
        {
            return None;
        }
        let entries = lock["packages"].as_object()?;
        let packages = hidden["packages"].as_object()?;
        let origin = entries.get("")?.as_object()?;
        let fields = [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ];
        if !manifest.is_object()
            || fields.iter().any(|k| origin.get(*k) != manifest.get(*k))
            || !fields
                .iter()
                .any(|k| manifest[*k].as_object().is_some_and(|d| !d.is_empty()))
            || fields
                .iter()
                .filter_map(|key| manifest[*key].as_object())
                .flat_map(|map| map.keys())
                .any(|name| !packages.contains_key(&format!("node_modules/{name}")))
            || entries.values().any(|v| {
                v["link"] == true
                    || v["resolved"]
                        .as_str()
                        .is_some_and(|s| !s.starts_with("https://registry.npmjs.org/"))
            })
        {
            return None;
        }
        let mut files = Files::new();
        let mut missing = BTreeMap::new();
        let mut bins = BTreeMap::new();
        for (key, pkg) in packages {
            let record = entries.get(key)?;
            let version = pkg["version"].as_str()?;
            let integrity = pkg["integrity"].as_str()?.strip_prefix("sha512-")?;
            if version.is_empty()
                || integrity.len() != 88
                || record["hasInstallScript"] == true
                || pkg["resolved"]
                    .as_str()?
                    .strip_prefix("https://registry.npmjs.org/")?
                    .is_empty()
                || ["version", "integrity", "resolved", "bin"]
                    .iter()
                    .any(|k| pkg[*k] != record[*k])
                || pkg["link"] == true
                || pkg["inBundle"] == true
            {
                return None;
            }
            let rel = Path::new(key.strip_prefix("node_modules/")?);
            if rel.as_os_str().is_empty()
                || rel.components().any(|c| !matches!(c, Component::Normal(_)))
                || key.contains(['\\', ':'])
            {
                return None;
            }
            package_files(integrity, rel, &mut files)?;
            if let Some(bin) = pkg.get("bin") {
                for (name, target) in bin.as_object()? {
                    if name.contains(['/', '\\']) || name.starts_with('.') {
                        return None;
                    }
                    let modules = rel
                        .ancestors()
                        .find(|p| p.ends_with("node_modules"))
                        .unwrap_or(Path::new(""));
                    let exe = modules.join(".bin").join(name);
                    let dest = rel.join(target.as_str()?);
                    if dest
                        .components()
                        .any(|c| !matches!(c, Component::Normal(_)))
                    {
                        return None;
                    }
                    if !files.contains_key(&dest) || bins.insert(exe, dest).is_some() {
                        return None;
                    }
                }
            }
            missing.insert(rel.to_path_buf(), version.to_string());
        }
        (!missing.is_empty()).then_some(Self {
            installed,
            files,
            missing,
            #[cfg(target_os = "macos")]
            bins,
        })
    }

    pub(super) fn complete(&self) -> bool {
        self.files.is_empty() && self.missing.is_empty()
    }

    #[cfg(target_os = "macos")]
    pub(super) fn bin_link(&self, base: &Path, rel: &Path) -> bool {
        let Some(expected) = self.bins.get(rel) else {
            return false;
        };
        let Ok(link) = fs::read_link(base.join(rel)) else {
            return false;
        };
        let modules = rel.parent().and_then(Path::parent).unwrap_or(Path::new(""));
        link.strip_prefix("..")
            .is_ok_and(|tail| modules.join(tail) == *expected)
    }

    pub(super) fn entry(&mut self, base: &Path, rel: &Path, meta: &Metadata) -> bool {
        let Some(name) = rel.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if rel == Path::new(".package-lock.json") {
            return meta.is_file();
        }
        if !meta.modified().is_ok_and(|t| t <= self.installed) {
            return false;
        }
        let parent = rel.parent().unwrap_or(Path::new(""));
        let top = |p: &Path| p.as_os_str().is_empty() || p.ends_with("node_modules");
        if name == ".bin" && top(parent) {
            return meta.is_dir();
        }
        if !meta.is_dir() {
            let Some((size, hash)) = self.files.remove(rel) else {
                return false;
            };
            return meta.len() == size
                && fs::File::open(base.join(rel))
                    .ok()
                    .and_then(|f| digest(f, size))
                    == Some(hash);
        }
        if !self
            .files
            .range(rel.to_owned()..)
            .next()
            .is_some_and(|(p, _)| p.starts_with(rel))
        {
            return false;
        }
        if top(parent) && name.starts_with('@') {
            return true;
        }
        let scoped = parent
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.starts_with('@'))
            && parent.parent().is_some_and(top);
        if top(parent) || scoped {
            let Some(version) = self.missing.remove(rel) else {
                return false;
            };
            let file = base.join(rel).join("package.json");
            let expected = if scoped {
                format!("{}/{}", parent.file_name().unwrap().to_string_lossy(), name)
            } else {
                name.into()
            };
            return json(&file, &mut Stamp::default())
                .is_some_and(|pkg| pkg["version"] == version && pkg["name"] == expected);
        }
        true
    }
}
