use super::*;
use crate::scan::Report;
use std::{
    os::unix::fs::MetadataExt,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

const CHANGED: &str =
    "Instalace, závislosti nebo jejich využití se změnily. Výběr je nutné znovu potvrdit.";
const INVALID: &str = "Výběr už neplatí. Spusťte nový sken.";
const BREW: &str = "Nelze ověřit Homebrew a jeho nastavení pro tento výběr.";
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize)]
pub(crate) struct Choice {
    choice_id: u64,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    graph: Arc<Graph>,
}

#[derive(Clone, PartialEq, Serialize)]
struct Target {
    name: String,
    version: String,
    bytes: u64,
    #[serde(skip)]
    identity: [(u64, u64, i64, i64); 2],
}

fn identity(path: &Path) -> Option<[(u64, u64, i64, i64); 2]> {
    let dir = path.symlink_metadata().ok()?;
    let receipt = path.join("INSTALL_RECEIPT.json").symlink_metadata().ok()?;
    if !dir.is_dir()
        || !receipt.is_file()
        || crate::scan::linked(&dir)
        || crate::scan::linked(&receipt)
        || path.canonicalize().ok()? != path
    {
        return None;
    }
    Some([dir, receipt].map(|m| (m.dev(), m.ino(), m.ctime(), m.ctime_nsec())))
}

impl Target {
    fn from_package(name: &str, pkg: &Package) -> Option<Self> {
        let [version] = pkg.versions.as_slice() else {
            return None;
        };
        if !pkg.core
            || pkg.blocked
            || pkg.protect.is_some()
            || !pkg.complete
            || !pkg.bottled
            || !name.as_bytes().first()?.is_ascii_alphanumeric()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"@+._-".contains(&c))
        {
            return None;
        }
        Some(Self {
            name: name.into(),
            version: version.clone(),
            bytes: pkg.item.bytes,
            identity: identity(&pkg.item.path.join(version))?,
        })
    }
}

struct Node {
    deps: Vec<String>,
    automatic: bool,
    target: Option<Target>,
}

// One immutable graph per prefix. No filesystem or process access on checkbox changes.
pub(super) struct Graph {
    prefix: PathBuf,
    nodes: BTreeMap<String, Node>,
}

impl Graph {
    pub(super) fn new(prefix: &Path, packages: &BTreeMap<String, Package>) -> Self {
        let nodes = packages
            .iter()
            .map(|(name, p)| {
                (
                    name.clone(),
                    Node {
                        deps: p.deps.keys().cloned().collect(),
                        automatic: p.requested == Some(false),
                        target: Target::from_package(name, p),
                    },
                )
            })
            .collect();
        Self {
            prefix: prefix.into(),
            nodes,
        }
    }

    pub(super) fn choice(self: &Arc<Self>, name: &str) -> Option<Choice> {
        self.nodes[name].target.as_ref()?;
        Some(Choice {
            choice_id: NEXT.fetch_add(1, Ordering::Relaxed),
            name: name.into(),
            graph: self.clone(),
        })
    }

    // Count only edges lost to this selection. Existing orphans and cycles stay installed.
    pub(super) fn exclusive<'a>(&'a self, roots: &[&'a str]) -> BTreeSet<&'a str> {
        let mut parents = BTreeMap::<&str, usize>::new();
        for node in self.nodes.values() {
            for dep in &node.deps {
                *parents.entry(dep).or_default() += 1;
            }
        }
        let mut pending = roots.to_vec();
        let mut exclusive = BTreeSet::new();
        while let Some(name) = pending.pop() {
            for dep in &self.nodes[name].deps {
                let count = parents.get_mut(dep.as_str()).unwrap();
                *count -= 1;
                let child = &self.nodes[dep];
                if *count == 0 && child.automatic && child.target.is_some() {
                    exclusive.insert(dep.as_str());
                    pending.push(dep);
                }
            }
        }
        exclusive
    }
}

#[derive(PartialEq, Serialize)]
pub(crate) struct Plan {
    prefix: PathBuf,
    selected: Vec<Target>,
    dependencies: Vec<Target>,
    estimated_bytes: u64,
}

fn choices(report: &Report) -> impl Iterator<Item = &Choice> {
    report
        .development
        .inventory
        .iter()
        .flat_map(|p| &p.rows)
        .filter_map(|r| r.brew.as_ref()?.choice.as_ref())
}

fn plan(mut picked: Vec<&Choice>) -> Result<Plan, &'static str> {
    let graph = &picked.first().ok_or(INVALID)?.graph;
    if picked.iter().any(|c| !Arc::ptr_eq(graph, &c.graph)) {
        return Err("V jednom kroku vyberte jen balíčky ze stejné instalace Homebrew.");
    }
    picked.sort_by_key(|c| &c.name);
    let roots: Vec<_> = picked.iter().map(|c| c.name.as_str()).collect();
    let target = |name: &str| graph.nodes[name].target.clone().ok_or(INVALID);
    let selected = roots
        .iter()
        .copied()
        .map(target)
        .collect::<Result<Vec<_>, _>>()?;
    let dependencies = graph
        .exclusive(&roots)
        .into_iter()
        .map(target)
        .collect::<Result<Vec<_>, _>>()?;
    let estimated_bytes = selected.iter().chain(&dependencies).map(|t| t.bytes).sum();
    Ok(Plan {
        prefix: graph.prefix.clone(),
        selected,
        dependencies,
        estimated_bytes,
    })
}

pub(crate) fn preview(report: &mut Report, ids: &[u64]) -> Result<Value, &'static str> {
    if ids.is_empty() {
        return Ok(Value::Null);
    }
    let ids_set: BTreeSet<_> = ids.iter().copied().collect();
    let picked: Vec<_> = choices(report)
        .filter(|c| ids_set.contains(&c.choice_id))
        .collect();
    if ids.len() != picked.len() {
        return Err(INVALID);
    }
    let plan = plan(picked)?;
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    let value = serde_json::json!({"token":token,"plan":plan});
    report.brew_plan = Some((token, plan));
    Ok(value)
}

// Only standard installations. Ignore the caller's PATH, shell startup files and brew flags.
pub(in crate::inventory) fn manager(prefix: &Path) -> Result<Command, &'static str> {
    let exe = prefix.join("bin/brew");
    let real = exe.canonicalize().map_err(|_| BREW)?;
    if !matches!(prefix.to_str(), Some("/opt/homebrew" | "/usr/local"))
        || (real != exe
            && !(prefix == Path::new("/usr/local")
                && real == Path::new("/usr/local/Homebrew/bin/brew")))
        || !real
            .metadata()
            .is_ok_and(|m| m.is_file() && m.mode() & 0o002 == 0)
    {
        return Err(BREW);
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or(BREW)?);
    // brew.env can override even an explicit NO_AUTOREMOVE environment setting.
    for path in [
        PathBuf::from("/etc/homebrew/brew.env"),
        prefix.join("etc/homebrew/brew.env"),
        home.join(".homebrew/brew.env"),
    ] {
        if matches!(path.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            continue;
        }
        if small_text(&path).ok_or(BREW)?.lines().any(|l| {
            l.starts_with("HOMEBREW_NO_AUTOREMOVE=")
                || l.starts_with("HOMEBREW_NO_CLEANUP_FORMULAE=")
        }) {
            return Err(BREW);
        }
    }
    let command = || {
        let mut cmd = Command::new(&exe);
        cmd.env_clear()
            .current_dir("/")
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_NO_AUTOREMOVE", "1")
            .env("HOMEBREW_NO_INSTALL_CLEANUP", "1")
            .env("HOMEBREW_NO_ANALYTICS", "1")
            .env("NONINTERACTIVE", "1")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        if let Some(user) = std::env::var_os("USER") {
            cmd.env("USER", user);
        }
        cmd
    };
    for (arg, expected) in [
        ("--prefix", prefix.to_owned()),
        ("--cellar", prefix.join("Cellar")),
    ] {
        let out = command().arg(arg).output().map_err(|_| BREW)?;
        if !out.status.success()
            || String::from_utf8_lossy(&out.stdout).trim() != expected.to_string_lossy()
        {
            return Err(BREW);
        }
    }
    Ok(command())
}

impl Plan {
    pub(crate) fn execute(self) -> Result<Value, &'static str> {
        // Rebuild all project evidence and the graph. A changed plan requires a new confirmation.
        let fresh = crate::scan::scan(None)
            .map_err(|_| "Kontrolní sken se nezdařil. Odinstalace se nespustila.")?;
        let picked = choices(&fresh)
            .filter(|c| {
                c.graph.prefix == self.prefix && self.selected.iter().any(|t| t.name == c.name)
            })
            .collect();
        if plan(picked).map_err(|_| CHANGED)? != self {
            return Err(CHANGED);
        }
        let mut cmd = manager(&self.prefix)?;
        let cellar = self.prefix.join("Cellar");
        let targets = || self.selected.iter().chain(&self.dependencies);
        // A non-Homebrew application can also have one of these libraries mapped.
        let mapped = probe(Path::new("/usr/sbin/lsof"), &["-nP", "-d", "txt", "-Fn"])
            .filter(|s| s.len() < 16 * 1024 * 1024 && s.lines().any(|l| l.starts_with("n/")))
            .ok_or("Nelze zkontrolovat načtené knihovny. Odinstalace se nespustila.")?;
        let active: BTreeSet<_> = mapped
            .lines()
            .filter_map(|line| usage::installation(Path::new(line.strip_prefix('n')?)))
            .collect();
        cmd.args(["uninstall", "--formula"]);
        for t in targets() {
            if active.contains(&format!("{}/{}", self.prefix.display(), t.name)) {
                return Err("Některý z balíčků používá běžící proces. Odinstalace se nespustila.");
            }
            if identity(&cellar.join(&t.name).join(&t.version)) != Some(t.identity)
                || !matches!(self.prefix.join("var/homebrew/pinned").join(&t.name).symlink_metadata(),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound)
            {
                return Err(CHANGED);
            }
            cmd.arg(&t.name);
        }
        if crate::scan::CANCEL.load(Ordering::Relaxed) {
            return Err(CHANGED);
        }
        // One explicit batch lets Homebrew check dependents outside the confirmed set.
        let status = cmd
            .stdout(Stdio::null())
            .status()
            .map_err(|_| "Homebrew se nepodařilo spustit.")?;
        let mut removed = Vec::new();
        let mut unverified = Vec::new();
        for t in targets() {
            match cellar.join(&t.name).join(&t.version).symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => removed.push(&t.name),
                _ => unverified.push(&t.name),
            }
        }
        Ok(
            serde_json::json!({"success":status.success(),"removed":removed,"unverified":unverified}),
        )
    }
}
