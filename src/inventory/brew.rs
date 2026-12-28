use super::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) mod removal;
pub(crate) use removal::{preview, Choice, Plan};

struct Package<'a> {
    item: &'a Piece,
    versions: Vec<String>,
    requested: Option<bool>,
    deps: BTreeMap<String, bool>,
    complete: bool,
    bottled: bool,
    core: bool,
    projects: Vec<BrewProject>,
    protect: Option<&'static str>,
    blocked: bool,
}

fn token(name: &str, cask: bool) -> String {
    let short = name.rsplit('/').next().unwrap_or(name);
    if cask {
        format!("{short} (cask)")
    } else {
        short.to_owned()
    }
}

impl Package<'_> {
    fn receipt(&mut self, dir: &Path, cask: bool) -> Option<()> {
        let data = small_text(&dir.join("INSTALL_RECEIPT.json"))?;
        let receipt: Value = serde_json::from_str(&data).ok()?;
        let requested = receipt["installed_on_request"].as_bool()?;
        if self.requested.is_some_and(|other| other != requested) {
            self.complete = false;
        }
        self.requested = Some(requested);
        if cask {
            self.versions
                .push(receipt["source"]["version"].as_str()?.into());
        } else {
            self.bottled &= receipt["poured_from_bottle"] == true;
            self.core &= receipt["source"]["tap"] == "homebrew/core";
        }
        let deps = &receipt["runtime_dependencies"];
        let mut register = |group: &Value, is_cask| {
            for dep in group.as_array()? {
                let key = token(dep["full_name"].as_str()?, is_cask);
                let direct = dep["declared_directly"].as_bool().unwrap_or(false);
                *self.deps.entry(key).or_default() |= direct;
            }
            Some(())
        };
        if cask {
            for (kind, group) in deps.as_object()? {
                if !matches!(kind.as_str(), "cask" | "formula") {
                    return None;
                }
                register(group, kind == "cask")?;
            }
            Some(())
        } else {
            register(deps, false)
        }
    }
}

// Merge all installed kegs. Their bytes were already counted by the disk walk.
fn package(item: &Piece, cask: bool) -> Package<'_> {
    let mut pkg = Package {
        item,
        requested: None,
        versions: vec![],
        deps: BTreeMap::new(),
        complete: true,
        bottled: true,
        core: !cask,
        projects: Vec::new(),
        protect: None,
        blocked: false,
    };
    for entry in fs::read_dir(&item.path).into_iter().flatten() {
        let Ok(entry) = entry else {
            pkg.complete = false;
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if (cask && name != ".metadata") || (!cask && name.starts_with('.')) {
            continue;
        }
        let path = entry.path();
        if !entry
            .metadata()
            .is_ok_and(|m| m.is_dir() && !crate::scan::linked(&m))
        {
            pkg.complete = false;
            continue;
        }
        if !cask {
            pkg.versions.push(name);
        }
        if pkg.receipt(&path, cask).is_none() {
            pkg.complete = false;
        }
    }
    pkg.versions.sort();
    pkg.complete &= pkg.requested.is_some();
    if !pkg.complete {
        pkg.requested = None;
    }
    pkg
}

// A package skipped entirely by the disk walk may be a dependent of any visible formula.
fn covered(dir: &Path, cask: bool, packages: &BTreeMap<String, Package>) -> bool {
    let mut entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
    };
    entries.all(|entry| {
        entry.is_ok_and(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with('.')
                || e.file_type().is_ok_and(|t| t.is_file())
                || packages.contains_key(&token(&name, cask))
        })
    })
}

pub(super) fn inspect(items: &[Piece], mut usage: usage::Uses) -> Vec<Panel> {
    let mut manual = Panel::new("Knihovny", "Homebrew · ruční instalace",
        "Vyberte ruční formule k prověření. Společný odhad zohlední sdílené závislosti. Slabá stopa v projektu nemusí znamenat použití této instalace.");
    let mut libraries = Panel::new("Závislosti", "Homebrew · závislosti",
        "Automatické instalace a nejasný původ. Závislosti se počítají u ruční instalace, jen pokud je nic dalšího nevyžaduje.");
    usage.match_processes(items);
    let excluded = std::env::var("HOMEBREW_NO_CLEANUP_FORMULAE").unwrap_or_default();
    if usage.incomplete || !usage.processes_read {
        for panel in [&mut manual, &mut libraries] {
            panel
                .note
                .push_str(" Část projektových údajů nebo procesů nebyla dostupná.");
        }
    }
    for prefix in ["/opt/homebrew", "/usr/local"].map(Path::new) {
        let cellar = prefix.join("Cellar");
        let caskroom = prefix.join("Caskroom");
        let mut packages = BTreeMap::new();
        for item in items {
            let Some(parent) = item.path.parent() else {
                continue;
            };
            let cask = parent == caskroom;
            if parent != cellar && !cask {
                continue;
            }
            let name = item.path.file_name().unwrap_or_default().to_string_lossy();
            let mut pkg = package(item, cask);
            // Homebrew moves Flutter out of Caskroom. Reuse the SDK piece, never walk its link.
            if cask && name == "flutter" {
                if let Some(sdk) = items
                    .iter()
                    .find(|i| i.path == prefix.join("share/flutter"))
                {
                    pkg.item = sdk;
                } else {
                    pkg.complete = false;
                }
            }
            let key = format!("{}/{}", prefix.display(), name);
            let pinned = prefix
                .join("var/homebrew/pinned")
                .join(name.as_ref())
                .symlink_metadata();
            let running = usage.running.contains(&key);
            pkg.projects = usage.for_package(&key, &name, &pkg.versions);
            pkg.blocked = !matches!(&pinned, Err(e) if e.kind() == std::io::ErrorKind::NotFound)
                || running
                || excluded.split(',').any(|s| s.trim() == name)
                || (cask && name != "flutter");
            pkg.protect = if pinned.is_ok() {
                Some("Verze je připnutá v Homebrew.")
            } else if running {
                Some("Tuto instalaci právě používá běžící proces.")
            } else if usage.home.contains(name.as_ref()) {
                Some("Balíček je v domovském Brewfile.")
            } else if let Some(hit) = pkg.projects.first() {
                Some(usage::reason(hit.evidence))
            } else if name == "colima" && items.iter().any(|i| i.path.ends_with(".colima")) {
                Some("Nalezena data Colimy. Ověřte využití virtuálních strojů.")
            } else if name == "docker" && items.iter().any(|i| i.kind == "Docker") {
                Some("Nalezena lokální data Dockeru. Ověřte, který klient používáte.")
            } else if !pkg.bottled {
                Some("Instalace ze zdroje nebo neověřený původ binárního balíčku.")
            } else {
                None
            };
            packages.insert(token(&name, cask), pkg);
        }
        // Source builds may have additional build dependencies missing from runtime receipts.
        if packages.is_empty() {
            continue;
        }
        let complete = covered(&cellar, false, &packages)
            && covered(&caskroom, true, &packages)
            && packages.values().all(|p| {
                p.complete
                    && p.bottled
                    && p.item.bytes > 0
                    && p.deps.keys().all(|key| packages.contains_key(key))
            });
        let graph = Arc::new(removal::Graph::new(prefix, &packages));
        for (name, pkg) in &packages {
            if crate::scan::CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
                return vec![];
            }
            let mut used_by = Vec::new();
            let mut recorded = Vec::new();
            for (other, p) in &packages {
                match p.deps.get(name) {
                    Some(true) => used_by.push(other.clone()),
                    Some(false) => recorded.push(other.clone()),
                    None => (),
                }
            }
            let (status, reason) = if !used_by.is_empty() {
                (KEEP, "Balíček vyžaduje jiná instalace Homebrew.")
            } else if !recorded.is_empty() {
                used_by = recorded;
                (
                    KEEP,
                    "Balíček je uveden v nepřímých nebo starších vazbách Homebrew.",
                )
            } else if let Some(reason) = pkg.protect {
                (KEEP, reason)
            } else if !complete || !usage.processes_read || pkg.blocked {
                (
                    UNKNOWN,
                    "Nelze ověřit celý graf, stav procesů nebo rozsah instalace.",
                )
            } else if pkg.requested == Some(true) {
                (REVIEW, "V záznamech Homebrew ho jiný balíček nevyžaduje. Ověřte použití v projektech, skriptech a službách.")
            } else {
                (REVIEW, "Možná osiřelá závislost. Ověřte přes brew autoremove --dry-run a zkontrolujte využití mimo Homebrew.")
            };
            let estimate = complete
                && usage.processes_read
                && !pkg.blocked
                && used_by.is_empty()
                && pkg.requested == Some(true);
            let exclusive = if estimate {
                graph.exclusive(&[name.as_str()])
            } else {
                BTreeSet::new()
            };
            let estimated_bytes = estimate.then(|| {
                pkg.item.bytes
                    + exclusive
                        .iter()
                        .map(|dep| packages[*dep].item.bytes)
                        .sum::<u64>()
            });
            // Include old indirect bindings and current nested dependencies only once.
            let mut seen = BTreeSet::from([name]);
            let mut pending: Vec<_> = pkg.deps.keys().collect();
            let mut dependencies = vec![];
            while let Some(dep) = pending.pop() {
                if !seen.insert(dep) {
                    continue;
                }
                let installed = packages.get(dep);
                if let Some(p) = installed {
                    pending.extend(p.deps.keys());
                }
                let counted = exclusive.contains(dep.as_str());
                let retained = installed.filter(|_| estimate && !counted).map(|p| {
                    if p.requested == Some(true) {
                        "Ruční instalace"
                    } else if p.blocked {
                        "Chráněná instalace"
                    } else if !p.projects.is_empty() {
                        "Vazba na projekt"
                    } else if p.protect.is_some() || dep.ends_with(" (cask)") {
                        "Ponechat"
                    } else {
                        "Další vazby"
                    }
                });
                dependencies.push(BrewDependency {
                    name: dep.clone(),
                    bytes: installed.map(|p| p.item.bytes),
                    direct: pkg.deps.get(dep) == Some(&true),
                    exclusive: counted,
                    retained,
                });
            }
            dependencies.sort_by_key(|d| std::cmp::Reverse((d.direct, d.bytes)));
            let panel = if pkg.requested == Some(true) {
                &mut manual
            } else {
                &mut libraries
            };
            let mut label = name.clone();
            if !pkg.versions.is_empty() {
                label.push_str(&format!(" · {}", pkg.versions.join(", ")));
            }
            if prefix == Path::new("/usr/local") {
                label.push_str(" · /usr/local");
            }
            panel.rows.push(Entry {
                name: label,
                path: Some(pkg.item.path.clone()),
                bytes: Some(pkg.item.bytes),
                unique: None,
                status,
                reason: reason.into(),
                docker_id: None,
                sdk: None,
                brew: Some(BrewLinks {
                    choice: (estimate && status == REVIEW && !usage.incomplete)
                        .then(|| graph.choice(name))
                        .flatten(),
                    requested: pkg.requested,
                    dependencies,
                    used_by,
                    projects: pkg.projects.clone(),
                    estimated_bytes,
                }),
            });
        }
    }
    if manual.rows.is_empty() && libraries.rows.is_empty() {
        return vec![];
    }
    vec![manual, libraries]
}
