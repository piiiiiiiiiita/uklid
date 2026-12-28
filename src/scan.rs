use crate::development::{Development, Scope, Totals};
use crate::rules::*;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::{self, Metadata},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::{Duration, SystemTime},
};

#[cfg(not(target_os = "ios"))]
mod projects;

pub static CANCEL: AtomicBool = AtomicBool::new(false);
pub static COUNT: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize)]
pub struct Item {
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Serialize)]
pub struct Category {
    pub name: &'static str,
    pub bytes: u64,
    pub items: Vec<Item>,
}

#[derive(Serialize)]
pub struct Candidate {
    pub id: u64,
    pub name: &'static str,
    pub reason: &'static str,
    pub path: PathBuf,
    pub bytes: u64,
    #[serde(skip)]
    stamp: Stamp,
    #[cfg(not(target_os = "ios"))]
    #[serde(skip)]
    output: Option<projects::Output>,
}

#[derive(Serialize, Default)]
pub struct Report {
    pub scope: String,
    pub bytes: u64,
    pub files: u64,
    pub skipped: u64,
    pub categories: Vec<Category>,
    pub candidates: Vec<Candidate>,
    pub development: Development,
    #[cfg(target_os = "macos")]
    #[serde(skip)]
    pub(crate) brew_plan: Option<(u64, crate::inventory::brew::Plan)>,
    #[cfg(not(target_os = "ios"))]
    #[serde(skip)]
    pub(crate) docker_plan: Option<(u64, crate::inventory::docker::Plan)>,
    #[cfg(not(target_os = "ios"))]
    #[serde(skip)]
    pub(crate) sdk_plan: Option<(u64, crate::inventory::sdk::Plan)>,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Stamp {
    count: u64,
    bytes: u64,
    fingerprint: u64,
    unsafe_entry: bool,
}

#[cfg(unix)]
fn size(m: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.blocks() * 512
}
#[cfg(windows)]
fn size(m: &Metadata) -> u64 {
    m.len()
}

pub(crate) fn linked(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reparse points, offline and recall-on-access placeholders.
        m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
    }
    #[cfg(target_vendor = "apple")]
    {
        #[cfg(target_os = "ios")]
        use std::os::ios::fs::MetadataExt;
        #[cfg(target_os = "macos")]
        use std::os::macos::fs::MetadataExt;
        // SF_DATALESS also applies to directories backed by a cloud provider.
        m.is_symlink() || m.st_flags() & 0x40000000 != 0
    }
    #[cfg(all(unix, not(target_vendor = "apple")))]
    {
        m.is_symlink()
    }
}

pub(crate) fn same_disk(m: &Metadata, root: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        m.dev() == root.dev()
    }
    #[cfg(windows)]
    {
        let _ = (m, root);
        true
    }
}

impl Stamp {
    pub(crate) fn record(&mut self, p: &Path, m: &Metadata) {
        let mut hash = DefaultHasher::new();
        p.hash(&mut hash);
        m.len().hash(&mut hash);
        m.modified().ok().hash(&mut hash);
        m.created().ok().hash(&mut hash);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            m.ino().hash(&mut hash);
            m.ctime().hash(&mut hash);
            m.ctime_nsec().hash(&mut hash);
            if m.is_file() && m.nlink() > 1 {
                self.unsafe_entry = true;
            }
        }
        // Several Python cache files can use the same source as evidence.
        // Accumulate without cancelling duplicate witnesses or relying on directory order.
        self.fingerprint = self.fingerprint.wrapping_add(hash.finish());
        self.count += 1;
        if m.is_file() {
            self.bytes += size(m);
        }
    }

    fn include(&mut self, base: &Path, p: &Path, m: &Metadata, limit: SystemTime) {
        self.record(p, m);
        if !matches!(m.modified(), Ok(t) if t < limit)
            || !cache_entry(base, p, m.is_dir())
            || p.extension().is_some_and(|e| e == "lock")
        {
            self.unsafe_entry = true;
        }
    }

    pub(crate) fn matches_size(&self, bytes: u64) -> bool {
        !self.unsafe_entry && self.bytes == bytes
    }
}

fn regular(m: &Metadata, root: &Metadata) -> bool {
    !linked(m) && same_disk(m, root) && (m.is_file() || m.is_dir())
}

fn cutoff() -> SystemTime {
    SystemTime::now() - Duration::from_secs(7 * 86400)
}

// Re-read only a selected subtree before handing its exact URL to the native trash API.
impl Candidate {
    pub fn unchanged(&self) -> bool {
        #[cfg(not(target_os = "ios"))]
        if let Some(output) = self.output {
            return projects::Guards::default()
                .inspect(&self.path, self.bytes, output)
                .as_ref()
                == Some(&self.stamp);
        }
        if self
            .path
            .ancestors()
            .any(|p| fs::symlink_metadata(p).map_or(true, |m| linked(&m)))
        {
            return false;
        }
        let Ok(root) = fs::symlink_metadata(&self.path) else {
            return false;
        };
        if self.path.ends_with("webpack") && !project_cache(&self.path, usize::MAX) {
            return false;
        }
        let mut stamp = Stamp::default();
        let mut dirs = vec![self.path.clone()];
        let limit = cutoff();
        while let Some(dir) = dirs.pop() {
            let Ok(m) = fs::symlink_metadata(&dir) else {
                return false;
            };
            if !regular(&m, &root) || !m.is_dir() {
                return false;
            }
            stamp.include(&self.path, &dir, &m, limit);
            let Ok(entries) = fs::read_dir(&dir) else {
                return false;
            };
            for entry in entries {
                let Ok(entry) = entry else { return false };
                let child = entry.path();
                let Ok(m) = entry.metadata() else {
                    return false;
                };
                if !regular(&m, &root) || child.to_str().is_none() {
                    return false;
                }
                if m.is_dir() {
                    dirs.push(child);
                } else {
                    stamp.include(&self.path, &child, &m, limit);
                }
            }
            if stamp.unsafe_entry {
                return false;
            }
        }
        stamp == self.stamp
    }
}

#[derive(Default)]
struct ModuleStats {
    recent: bool,
    links: u64,
    outside_bin: bool,
    pnpm_link: bool,
    shared: bool,
    incomplete: bool,
}

struct Walker {
    home: PathBuf,
    report: Report,
    categories: BTreeMap<&'static str, Category>,
    development: Totals,
    modules: BTreeMap<PathBuf, ModuleStats>,
    active_modules: Option<ModuleStats>,
    references: Option<crate::inventory::References>,
    #[cfg(unix)]
    hardlinks: std::collections::HashSet<(u64, u64)>,
    limit: SystemTime,
}

impl Walker {
    fn record(&mut self, name: &'static str, path: &Path, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let category = self.categories.entry(name).or_insert_with(|| Category {
            name,
            bytes: 0,
            items: vec![],
        });
        category.bytes += bytes;
        let items = &mut category.items;
        if items.len() == 30 && items[29].bytes >= bytes {
            return;
        }
        let pos = items.partition_point(|item| item.bytes >= bytes);
        items.insert(
            pos,
            Item {
                path: path.to_owned(),
                bytes,
            },
        );
        items.truncate(30);
    }

    fn walk<'a>(
        &mut self,
        dir: &'a Path,
        root: &Metadata,
        kind: Option<&'static str>,
        mut scope: Scope<'a>,
        grouped: bool,
        mut stamp: Option<(&Path, &mut Stamp)>,
        depth: usize,
    ) -> u64 {
        if depth >= 192 {
            self.report.skipped += 1;
            return 0;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            self.report.skipped += 1;
            return 0;
        };
        // Inspect the same directory listing for project markers before assigning its children.
        let entries: Box<dyn Iterator<Item = _>> = if !grouped
            && matches!(kind, None | Some(DOWNLOADS) | Some(DEV))
            && scope.can_detect(dir, &self.home)
        {
            let listing: Vec<_> = entries.take_while(|_| !CANCEL.load(Relaxed)).collect();
            scope.detect(dir, &listing);
            Box::new(listing.into_iter())
        } else {
            Box::new(entries)
        };
        let kind = if scope.active() { Some(DEV) } else { kind };
        let mut direct_dev = 0;
        let mut total = 0;
        for entry in entries {
            if CANCEL.load(Relaxed) {
                break;
            }
            let Ok(entry) = entry else {
                self.report.skipped += 1;
                continue;
            };
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                self.report.skipped += 1;
                continue;
            };
            if excluded(name) {
                self.report.skipped += 1;
                continue;
            }
            let p = entry.path();
            let Ok(m) = entry.metadata() else {
                self.report.skipped += 1;
                continue;
            };
            if let Some(stats) = &mut self.active_modules {
                stats.recent |= !matches!(m.modified(), Ok(t) if t < self.limit);
                if m.is_symlink() {
                    stats.links += 1;
                    stats.outside_bin |= !dir.ends_with(".bin");
                    // A member of a workspace can have only links and no lockfile of its own.
                    if !stats.pnpm_link && !dir.ends_with(".bin") {
                        stats.pnpm_link = fs::read_link(&p).is_ok_and(|target| {
                            target.components().any(|part| part.as_os_str() == ".pnpm")
                        });
                    }
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    stats.shared |= m.is_file() && m.nlink() > 1;
                }
            }
            if !regular(&m, root) {
                if (!grouped && (scope.project_source() || !scope.active()))
                    || (name == "fvm_config.json" && dir.ends_with(".fvm"))
                    || name == "pyvenv.cfg"
                {
                    if let Some(refs) = &mut self.references {
                        refs.inaccessible_pin(name);
                    }
                }
                self.report.skipped += 1;
                continue;
            }
            if let Some((base, snapshot)) = stamp.as_mut() {
                snapshot.include(base, &p, &m, self.limit);
            }
            if m.is_file() {
                if (!grouped
                    && (scope.project_source() || (name == "Brewfile" && dir == self.home)))
                    || (name == "pyvenv.cfg" && scope.project_venv(dir))
                    || (!grouped && !scope.active() && crate::inventory::pin_file(name))
                    || (name == "fvm_config.json" && dir.ends_with(".fvm"))
                    || (name == "pyvenv.cfg"
                        && scope.project.is_none()
                        && dir.starts_with(&self.home))
                {
                    if let Some(refs) = &mut self.references {
                        refs.observe(name, &p, scope.project);
                    }
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if m.nlink() > 1 && !self.hardlinks.insert((m.dev(), m.ino())) {
                        continue;
                    }
                }
                let bytes = size(&m);
                self.report.files += 1;
                if self.report.files % 512 == 0 {
                    COUNT.store(self.report.files, Relaxed);
                }
                total += bytes;
                if !grouped {
                    let category = kind.unwrap_or_else(|| file_kind(&p));
                    if category == DEV {
                        if let Some(lib) = scope.library(&p) {
                            lib.record(&mut self.development, &p, bytes);
                        } else {
                            direct_dev += bytes;
                        }
                    }
                    self.record(category, &p, bytes);
                }
                continue;
            }
            // Record generated subdirectories separately from the rest of a build.
            #[cfg(not(target_os = "ios"))]
            let build_part = !grouped && projects::build_part(&p, name) && scope.owns_build(&p);
            #[cfg(target_os = "ios")]
            let build_part = false;
            let next = !grouped
                && matches!(name, "webpack" | "turbopack")
                && scope.accepts_build_cache()
                && !protected_ancestor(&p)
                && project_cache(&p, depth + 1);
            #[cfg(not(target_os = "ios"))]
            let next = next && scope.owns_build(&p);
            let rule = if grouped || stamp.is_some() {
                None
            } else if next && name == "webpack" {
                Some((
                    "Next.js · Webpack",
                    "Pouze generované balíky Webpacku. Příští sestavení může být pomalejší.",
                ))
            } else {
                cache_rule(&p, &self.home)
            };
            let child_scope = if grouped {
                scope
            } else {
                scope.child(&p, name, &self.home, rule.is_some(), next || build_part)
            };
            let child_kind = if child_scope.active() {
                Some(DEV)
            } else {
                kind.or_else(|| folder_kind(&p, name))
            };
            // Keep the toolchains inside .rustup visible as individual SDKs.
            let block = !grouped
                && ((bundle(name) && name != ".rustup") || rule.is_some() || next || build_part);
            // Bundles are never nested in the report. Reuse this walk, including skipped links.
            let modules = block && name == "node_modules" && scope.project_source();
            let skipped_before = self.report.skipped;
            if modules {
                self.active_modules = Some(ModuleStats {
                    recent: !matches!(m.modified(), Ok(t) if t < self.limit),
                    ..Default::default()
                });
            }
            let bytes = if let Some((label, reason)) = rule {
                let mut snapshot = Stamp::default();
                snapshot.include(&p, &p, &m, self.limit);
                let skipped = self.report.skipped;
                let bytes = self.walk(
                    &p,
                    root,
                    child_kind,
                    child_scope,
                    true,
                    Some((&p, &mut snapshot)),
                    depth + 1,
                );
                if bytes > 0 && self.report.skipped == skipped && snapshot.matches_size(bytes) {
                    self.report.candidates.push(Candidate {
                        id: NEXT.fetch_add(1, Relaxed),
                        name: label,
                        reason,
                        path: p.clone(),
                        bytes,
                        stamp: snapshot,
                        #[cfg(not(target_os = "ios"))]
                        output: None,
                    });
                }
                bytes
            } else {
                self.walk(
                    &p,
                    root,
                    child_kind,
                    child_scope,
                    grouped || block,
                    stamp.as_mut().map(|(base, s)| (*base, &mut **s)),
                    depth + 1,
                )
            };
            if modules {
                if let Some(mut stats) = self.active_modules.take() {
                    stats.incomplete = self.report.skipped - skipped_before > stats.links;
                    self.modules.insert(p.clone(), stats);
                }
            }
            if block {
                self.record(child_kind.unwrap_or(OTHER), &p, bytes);
                if child_kind == Some(DEV) {
                    child_scope.record(&mut self.development, &p, bytes);
                }
            }
            total += bytes;
        }
        scope.record(&mut self.development, dir, direct_dev);
        total
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

pub fn scan(folder: Option<PathBuf>) -> Result<Report, String> {
    COUNT.store(0, Relaxed);
    let default_scan = folder.is_none();
    let home = std::env::home_dir().ok_or("Chybí domovská složka.")?;
    let (scope, roots) = if let Some(path) = folder {
        if !path.is_absolute()
            || path.to_str().is_none()
            || path.components().any(|c| c == Component::ParentDir)
            || path
                .ancestors()
                .filter_map(Path::file_name)
                .filter_map(|s| s.to_str())
                .any(excluded)
        {
            return Err("Vyberte úplnou cestu ke složce mimo Koš.".into());
        }
        #[cfg(unix)]
        let path = {
            if path.is_symlink() {
                return Err("Vyberte složku bez přesměrování.".into());
            }
            fs::canonicalize(path).map_err(|_| "Složka není přístupná.")?
        };
        (path.display().to_string(), vec![path])
    } else {
        #[cfg(target_os = "ios")]
        return Err("Vyberte složku v aplikaci Soubory.".into());
        #[cfg(not(target_os = "ios"))]
        {
            let mut roots = vec![home.clone()];
            #[cfg(target_os = "macos")]
            for p in [
                "/Applications",
                "/usr/local/share/dotnet/sdk",
                "/opt/homebrew",
                "/usr/local/Cellar",
                "/usr/local/Caskroom",
            ] {
                if Path::new(p).is_dir() {
                    roots.push(PathBuf::from(p));
                }
            }
            #[cfg(windows)]
            for var in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(p) = std::env::var_os(var) {
                    let p = PathBuf::from(p);
                    if p.is_absolute() && p.is_dir() && !roots.iter().any(|r| p.starts_with(r)) {
                        roots.push(p);
                    }
                }
            }
            ("Domovská složka a programy".to_owned(), roots)
        }
    };
    let mut w = Walker {
        home,
        report: Report {
            scope,
            ..Default::default()
        },
        categories: BTreeMap::new(),
        development: Totals::new(),
        modules: BTreeMap::new(),
        active_modules: None,
        references: default_scan.then(crate::inventory::References::default),
        #[cfg(unix)]
        hardlinks: std::collections::HashSet::new(),
        limit: cutoff(),
    };
    for (n, root) in roots.iter().enumerate() {
        let meta = fs::symlink_metadata(root);
        if !meta.as_ref().is_ok_and(|m| m.is_dir() && !linked(m)) || fs::read_dir(root).is_err() {
            if n == 0 {
                return Err("Vyberte přístupnou složku bez přesměrování.".into());
            }
            w.report.skipped += 1;
            continue;
        }
        let m = meta.unwrap();
        let name = root.file_name().and_then(|v| v.to_str()).unwrap_or("");
        let scope = Scope::root(root, name, &w.home);
        let bytes = w.walk(root, &m, folder_kind(root, name), scope, false, None, 0);
        if CANCEL.load(Relaxed) {
            return Err("Sken byl zastaven.".into());
        }
        w.report.bytes += bytes;
    }
    COUNT.store(w.report.files, Relaxed);
    #[cfg(not(target_os = "ios"))]
    let mut guards = projects::collect(&w.development, &mut w.report.candidates);
    w.report.development = Development::from_totals(w.development, &w.report.candidates);
    #[cfg(not(target_os = "ios"))]
    for item in &mut w.report.development.items {
        if CANCEL.load(Relaxed) {
            return Err("Sken byl zastaven.".into());
        }
        if let (Some(project), Some(stats)) = (&item.project, w.modules.get(&item.path)) {
            item.advice =
                guards.module_advice(project, &item.path, stats, item.candidate.is_some());
        }
    }
    if CANCEL.load(Relaxed) {
        return Err("Sken byl zastaven.".into());
    }
    if let Some(refs) = w.references {
        w.report.development.inventory =
            crate::inventory::inspect(&w.report.development.items, refs);
        if CANCEL.load(Relaxed) {
            return Err("Sken byl zastaven.".into());
        }
    }
    if w.report
        .development
        .groups
        .iter()
        .map(|g| g.bytes)
        .sum::<u64>()
        != w.categories.get(DEV).map_or(0, |c| c.bytes)
        || w.report
            .development
            .groups
            .iter()
            .map(|g| g.reclaimable)
            .sum::<u64>()
            != w.report.candidates.iter().map(|c| c.bytes).sum::<u64>()
    {
        return Err("Součty vývojových dat nesouhlasí. Zopakujte sken.".into());
    }
    w.report.categories = w.categories.into_values().collect();
    w.report
        .categories
        .sort_by_key(|c| std::cmp::Reverse(c.bytes));
    w.report
        .candidates
        .sort_by_key(|c| std::cmp::Reverse(c.bytes));
    Ok(w.report)
}
