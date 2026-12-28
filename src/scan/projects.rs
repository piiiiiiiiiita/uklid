//! Only disposable subtrees, never a project, target, dist or build directory.
use super::*;
use crate::inventory::{probe, sdk};
mod node;
mod npm;
use npm::Npm;
use serde_json::Value;
use std::{collections::BTreeSet, io::Read};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Output {
    Npm,
    Bytecode,
    Incremental,
    Chunks,
    Webpack,
}

pub(super) fn build_part(p: &Path, name: &str) -> bool {
    match name {
        "incremental" => {
            p.ends_with("target/debug/incremental") || p.ends_with("target/release/incremental")
        }
        "chunks" => p.ends_with(".next/static/chunks"),
        _ => false,
    }
}

pub(super) fn collect(totals: &Totals, candidates: &mut Vec<Candidate>) -> Guards {
    let mut guards = Guards::default();
    // Apply the same project and process checks to pre-existing Next.js cache proposals.
    candidates.retain_mut(|c| {
        if !c.path.ends_with("webpack") {
            return true;
        }
        let Some(stamp) = guards.inspect(&c.path, c.bytes, Output::Webpack) else {
            return false;
        };
        c.output = Some(Output::Webpack);
        c.stamp = stamp;
        true
    });
    for ((project, _, path), &bytes) in totals {
        if CANCEL.load(Relaxed) {
            break;
        }
        let Some(root) = project else { continue };
        if !path.starts_with(root) || path == root {
            continue;
        }
        let (output, name, reason) = match path.file_name().and_then(|n| n.to_str()) {
            Some("node_modules") => (Output::Npm, "npm · node_modules", "Obsah odpovídá místním archivům npm. Před vysypáním Koše ověřte obnovu pomocí npm ci. Může vyžadovat připojení k síti."),
            Some("__pycache__") => (Output::Bytecode, "Python · __pycache__", "Python vytvoří bytecode ze zachovaných zdrojů při příštím importu."),
            Some("incremental") if build_part(path,"incremental") => (Output::Incremental, "Cargo · incremental", "Příští sestavení Rustu znovu vytvoří mezivýsledky kompilace."),
            Some("chunks") if build_part(path,"chunks") => (Output::Chunks, "Next.js · build", "Před dalším spuštěním produkční aplikace bude potřeba nový build Next.js."),
            _ => continue,
        };
        if matches!(output, Output::Incremental | Output::Chunks)
            && !path.ancestors().nth(3).is_some_and(|p| p.starts_with(root))
        {
            continue;
        }
        if let Some(stamp) = guards.inspect(path, bytes, output) {
            candidates.push(Candidate {
                id: NEXT.fetch_add(1, Relaxed),
                name,
                reason,
                path: path.clone(),
                bytes,
                stamp,
                output: Some(output),
            });
        }
    }
    // Keep the source archives available for verification and reinstall.
    if candidates.iter().any(|c| c.output == Some(Output::Npm)) {
        candidates.retain(|c| !c.path.ends_with("_cacache"));
    }
    guards
}

fn absent(p: &Path) -> bool {
    matches!(p.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

fn tracked(repo: &Path) -> Option<BTreeSet<String>> {
    #[cfg(windows)]
    let git = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Git/cmd/git.exe");
    #[cfg(not(windows))]
    let git = PathBuf::from("/usr/bin/git");
    if [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
    ]
    .iter()
    .any(|key| std::env::var_os(key).is_some())
    {
        return None;
    }
    // Read the index only. Disable external filesystem monitors and avoid pathspec expansion.
    let files = probe(
        &git,
        &[
            "--no-optional-locks",
            "-C",
            repo.to_str()?,
            "-c",
            "core.fsmonitor=false",
            "--git-dir=.git",
            "--work-tree=.",
            "ls-files",
            "--cached",
            "-z",
        ],
    )?;
    if files.len() >= 16 * 1024 * 1024 || (!files.is_empty() && !files.ends_with('\0')) {
        return None;
    }
    Some(
        files
            .split_terminator('\0')
            .map(str::to_lowercase)
            .collect(),
    )
}

#[derive(Default)]
pub(super) struct Guards {
    repos: BTreeMap<PathBuf, Option<BTreeSet<String>>>,
    activity: Option<Option<String>>,
}

impl Guards {
    fn untracked(&mut self, path: &Path) -> Option<bool> {
        for repo in path.ancestors().skip(1) {
            let git = repo.join(".git");
            if absent(&git) {
                continue;
            }
            let meta = git.symlink_metadata().ok()?;
            let index = git.join("index");
            if !meta.is_dir()
                || linked(&meta)
                || !absent(&git.join("index.lock"))
                || (!absent(&index)
                    && !index
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && !linked(&m)))
            {
                return None;
            }
            let paths = self
                .repos
                .entry(repo.to_owned())
                .or_insert_with(|| tracked(repo))
                .as_ref()?;
            let rel = path
                .strip_prefix(repo)
                .ok()?
                .to_str()?
                .replace('\\', "/")
                .to_lowercase();
            let prefix = format!("{rel}/");
            if paths.contains(&rel)
                || paths
                    .range(prefix.clone()..)
                    .next()
                    .is_some_and(|p| p.starts_with(&prefix))
            {
                return Some(false);
            }
        }
        Some(true)
    }

    pub(super) fn inspect(&mut self, path: &Path, bytes: u64, kind: Output) -> Option<Stamp> {
        if bytes == 0
            || !path.is_absolute()
            || protected_ancestor(path.parent()?)
            || path.ancestors().any(|p| {
                p.symlink_metadata()
                    .map_or(true, |m| !m.is_dir() || linked(&m))
            })
        {
            return None;
        }
        let limit = cutoff();
        let root = path.symlink_metadata().ok()?;
        if root.modified().ok()? >= limit {
            return None;
        }
        let owner = path.parent()?;
        let mut proof = Stamp::default();
        let mut npm = None;
        let mut chunks = BTreeSet::new();
        match kind {
            Output::Npm => npm = Some(Npm::load(path, &mut proof)?),
            Output::Bytecode => (),
            Output::Incremental => {
                let project = path.ancestors().nth(3)?;
                let cargo = text(&project.join("Cargo.toml"), &mut proof)?;
                if !cargo
                    .lines()
                    .any(|s| matches!(s.trim(), "[package]" | "[workspace]"))
                {
                    return None;
                }
                witness(&owner.join(".cargo-lock"), &mut proof)?;
            }
            Output::Webpack => {
                if !project_cache(path, usize::MAX) {
                    return None;
                }
                let project = path
                    .ancestors()
                    .nth(if path.ends_with(".next/cache/webpack") {
                        3
                    } else {
                        4
                    })?;
                json(&project.join("package.json"), &mut proof)?.as_object()?;
            }
            Output::Chunks => {
                let next = owner.parent()?;
                let pkg = json(&next.parent()?.join("package.json"), &mut proof)?;
                if !(pkg["dependencies"]["next"].is_string()
                    || pkg["devDependencies"]["next"].is_string())
                    || pkg["scripts"]["build"] != "next build"
                    || !has_page(next.parent()?, &mut proof)
                    || text(&next.join("BUILD_ID"), &mut proof)?.trim().is_empty()
                    || !absent(&next.join("standalone"))
                {
                    return None;
                }
                for manifest in ["build-manifest.json", "app-build-manifest.json"] {
                    let file = next.join(manifest);
                    if !absent(&file) {
                        collect_chunks(&json(&file, &mut proof)?, &mut chunks);
                    }
                }
                if chunks.is_empty() {
                    return None;
                }
            }
        }
        let mut stamp = Stamp::default();
        stamp.record(path, &root);
        let mut dirs = vec![path.to_owned()];
        while let Some(dir) = dirs.pop() {
            let meta = dir.symlink_metadata().ok()?;
            if !meta.is_dir() || !regular(&meta, &root) {
                return None;
            }
            for entry in fs::read_dir(dir).ok()? {
                if CANCEL.load(Relaxed) {
                    return None;
                }
                let entry = entry.ok()?;
                let p = entry.path();
                let meta = entry.metadata().ok()?;
                let rel = p.strip_prefix(path).ok()?;
                let name = entry.file_name();
                let name = name.to_str()?;
                if meta.modified().ok()? >= limit
                    || excluded(name)
                    || rel.components().count() >= 192
                {
                    return None;
                }
                stamp.record(&p, &meta);
                #[cfg(target_os = "macos")]
                if meta.is_symlink() && npm.as_ref().is_some_and(|n| n.bin_link(path, rel)) {
                    continue;
                }
                if !regular(&meta, &root) || stamp.unsafe_entry {
                    return None;
                }
                #[cfg(windows)]
                if meta.is_file() && !single_link(&p) {
                    return None;
                }
                let ok = match kind {
                    Output::Webpack => cache_entry(path, &p, meta.is_dir()),
                    Output::Npm => npm.as_mut()?.entry(path, rel, &meta),
                    Output::Bytecode => {
                        !meta.is_dir() && bytecode(owner, name, &mut proof).is_some()
                    }
                    Output::Incremental => {
                        incremental(rel, name, meta.is_dir())
                            && (!name.ends_with(".lock") || meta.len() == 0)
                    }
                    Output::Chunks => {
                        chunk(name, meta.is_dir())
                            && (meta.is_dir() || chunks.contains(&rel.to_str()?.replace('\\', "/")))
                    }
                };
                if !ok {
                    return None;
                }
                if meta.is_dir() {
                    dirs.push(p);
                }
            }
        }
        if npm.is_some_and(|n| !n.complete()) || !stamp.matches_size(bytes) || proof.unsafe_entry {
            return None;
        }
        if !self.untracked(path)? || !self.idle(path, kind)? {
            return None;
        }
        // External evidence adds no bytes to the estimate.
        stamp.fingerprint ^= proof.fingerprint.rotate_left(1);
        stamp.count += proof.count;
        Some(stamp)
    }

    fn idle(&mut self, path: &Path, kind: Output) -> Option<bool> {
        #[cfg(windows)]
        let _ = path;
        #[cfg(target_os = "macos")]
        let owner = path.parent()?;
        let active = self.activity.get_or_insert_with(sdk::activity).as_deref()?;
        if active.len() >= 16 * 1024 * 1024 {
            return None;
        }
        #[cfg(target_os = "macos")]
        if !active.lines().any(|l| l.starts_with("n/")) {
            return None;
        }
        #[cfg(target_os = "macos")]
        if active.lines().filter_map(|l| l.strip_prefix('n')).any(|p| {
            let p = Path::new(p);
            p.starts_with(path)
                || (kind == Output::Npm && p == owner)
                || (kind == Output::Chunks
                    && owner
                        .parent()
                        .is_some_and(|next| p.starts_with(next) || Some(p) == next.parent()))
        }) {
            return Some(false);
        }
        #[cfg(windows)]
        if !active.contains(".exe") {
            return None;
        }
        #[cfg(windows)]
        if active.lines().any(|line| {
            let exe = line.split('"').nth(1).unwrap_or("").to_ascii_lowercase();
            match kind {
                Output::Bytecode => {
                    matches!(exe.as_str(), "python.exe" | "pythonw.exe" | "py.exe")
                }
                Output::Incremental => matches!(
                    exe.as_str(),
                    "cargo.exe" | "rustc.exe" | "rust-analyzer.exe"
                ),
                _ => matches!(exe.as_str(), "node.exe" | "bun.exe" | "deno.exe"),
            }
        }) {
            return Some(false);
        }
        Some(true)
    }
}

#[cfg(windows)]
fn single_link(path: &Path) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // The open handle and output buffer remain valid for this synchronous call.
    unsafe {
        GetFileInformationByHandle(file.as_raw_handle(), &mut info) != 0 && info.nNumberOfLinks == 1
    }
}

fn witness(path: &Path, proof: &mut Stamp) -> Option<Metadata> {
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() || linked(&m) {
        return None;
    }
    proof.record(path, &m);
    Some(m)
}

fn text(path: &Path, proof: &mut Stamp) -> Option<String> {
    const MAX: u64 = 8 * 1024 * 1024;
    if witness(path, proof)?.len() > MAX {
        return None;
    }
    let mut data = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX + 1)
        .read_to_string(&mut data)
        .ok()?;
    (data.len() <= MAX as usize).then_some(data)
}

fn json(path: &Path, proof: &mut Stamp) -> Option<Value> {
    serde_json::from_str(&text(path, proof)?).ok()
}

fn bytecode(owner: &Path, name: &str, proof: &mut Stamp) -> Option<()> {
    let (module, suffix) = name.strip_suffix(".pyc")?.rsplit_once(".cpython-")?;
    let version = suffix
        .strip_suffix(".opt-1")
        .or_else(|| suffix.strip_suffix(".opt-2"))
        .unwrap_or(suffix);
    if module.is_empty()
        || module.starts_with('.')
        || !(2..=3).contains(&version.len())
        || !version.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut header = [0; 16];
    fs::File::open(owner.join("__pycache__").join(name))
        .ok()?
        .read_exact(&mut header)
        .ok()?;
    if header[2..4] != *b"\r\n" || !matches!(header[4..8], [0 | 1 | 3, 0, 0, 0]) {
        return None;
    }
    witness(&owner.join(format!("{module}.py")), proof)?;
    Some(())
}

fn has_page(project: &Path, proof: &mut Stamp) -> bool {
    ["app/page", "pages/index", "src/app/page", "src/pages/index"]
        .iter()
        .any(|base| {
            ["js", "ts", "jsx", "tsx"].iter().any(|ext| {
                let p = project.join(format!("{base}.{ext}"));
                p.ancestors()
                    .skip(1)
                    .take_while(|d| *d != project)
                    .all(|d| {
                        d.symlink_metadata()
                            .is_ok_and(|m| m.is_dir() && !linked(&m))
                    })
                    && witness(&p, proof).is_some_and(|m| m.len() > 0)
            })
        })
}

fn incremental(rel: &Path, name: &str, dir: bool) -> bool {
    let depth = rel.components().count();
    let token = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    };
    match (dir, depth) {
        (true, 1) => name.contains('-') && token(name),
        (true, 2) => name.starts_with("s-") && token(name) && !name.ends_with("-working"),
        (false, 2) => name.starts_with("s-") && name.strip_suffix(".lock").is_some_and(token),
        (false, 3) => {
            matches!(
                name,
                "dep-graph.bin" | "query-cache.bin" | "work-products.bin" | "metadata.rmeta"
            ) || name.strip_suffix(".o").is_some_and(token)
                || name.strip_suffix(".pre-lto.bc").is_some_and(token)
        }
        _ => false,
    }
}

fn collect_chunks(value: &Value, chunks: &mut BTreeSet<String>) {
    match value {
        Value::Array(values) => values.iter().for_each(|v| collect_chunks(v, chunks)),
        Value::Object(map) => map.values().for_each(|v| collect_chunks(v, chunks)),
        Value::String(s) => {
            if let Some(rel) = s.strip_prefix("static/chunks/") {
                chunks.insert(rel.to_string());
            }
        }
        _ => (),
    }
}

fn chunk(name: &str, dir: bool) -> bool {
    if dir {
        return !name.starts_with('.') && !matches!(name, "node_modules" | "public" | "src");
    }
    let Some(stem) = name.strip_suffix(".js") else {
        return false;
    };
    let hash = stem.rsplit('-').next().unwrap_or("");
    hash.len() >= 8 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}
