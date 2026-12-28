use super::*;
use crate::scan::Report;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

static NEXT: AtomicU64 = AtomicU64::new(1);
const CHANGED: &str = "Stav Dockeru, kontext nebo použití položek se změnily. Spusťte nový sken.";
const INVALID: &str = "Výběr Dockeru už neplatí.";
const DF: &str = "system/df?type=image&type=build-cache";

#[derive(PartialEq)]
struct Engine {
    host: String,
    context: String,
    #[cfg(windows)]
    cli: PathBuf,
}

impl Engine {
    fn local() -> Option<Self> {
        #[cfg(windows)]
        let cli = PathBuf::from(std::env::var_os("ProgramFiles")?)
            .join("Docker/Docker/resources/bin/docker.exe");
        #[cfg(not(windows))]
        let cli = [
            "/opt/homebrew/bin/docker",
            "/usr/local/bin/docker",
            "/Applications/Docker.app/Contents/Resources/bin/docker",
            "/usr/bin/docker",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())?;
        let result = probe(
            &cli,
            &[
                "context",
                "inspect",
                "--format",
                "{{.Name}} {{.Endpoints.docker.Host}}",
            ],
        )?;
        let (context, endpoint) = result.trim().split_once(' ')?;
        #[cfg(not(windows))]
        let host = {
            use std::os::unix::fs::FileTypeExt;
            let socket = Path::new(endpoint.strip_prefix("unix://")?);
            if !socket.is_absolute() || !socket.metadata().ok()?.file_type().is_socket() {
                return None;
            }
            socket.canonicalize().ok()?.to_str()?.to_owned()
        };
        #[cfg(windows)]
        let host = {
            let pipe = endpoint.strip_prefix("npipe:////./pipe/")?;
            if pipe.is_empty()
                || !pipe
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return None;
            }
            endpoint.to_owned()
        };
        Some(Self {
            host,
            context: context.into(),
            #[cfg(windows)]
            cli,
        })
    }

    fn request(&self, method: &str, path: &str) -> Option<Value> {
        #[cfg(not(windows))]
        let output = probe(
            Path::new("/usr/bin/curl"),
            &[
                "-q",
                "-gfsS",
                "--noproxy",
                "*",
                "--max-time",
                "7",
                "--unix-socket",
                &self.host,
                "-X",
                method,
                &format!("http://localhost/v1.47/{path}"),
            ],
        )?;
        #[cfg(windows)]
        let output = {
            // HTTP/1.0 avoids chunked encoding. The explicit local named pipe pins the destination.
            let req=format!("{method} /v1.47/{path} HTTP/1.0\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let reply = probe_input(
                &self.cli,
                &["--host", &self.host, "system", "dial-stdio"],
                Some(req.as_bytes()),
            )?;
            let (head, body) = reply.split_once("\r\n\r\n")?;
            if head.split_whitespace().nth(1)? != "200" {
                return None;
            }
            body.to_owned()
        };
        serde_json::from_str(&output).ok()
    }
}

// Always percent-encode JSON so that even a repository name cannot introduce another parameter.
fn filters(value: Value) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for b in value.to_string().bytes() {
        if b.is_ascii_alphanumeric() {
            result.push(b as char);
        } else {
            write!(result, "%{b:02X}").unwrap();
        }
    }
    result
}

fn image_id(id: &str) -> bool {
    id.strip_prefix("sha256:")
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn cache_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

type Rows = BTreeMap<String, Value>;

fn records(data: &Value, field: &str, key: &str) -> Option<Rows> {
    let mut rows = Rows::new();
    let values = data.get(field)?;
    if values.is_null() {
        return Some(rows);
    }
    for row in values.as_array()? {
        let id = row[key].as_str()?;
        if id.is_empty() || rows.insert(id.into(), row.clone()).is_some() {
            return None;
        }
    }
    Some(rows)
}

fn tags(row: &Value) -> Option<Vec<&str>> {
    let values = row.get("RepoTags")?;
    if values.is_null() {
        return Some(vec![]);
    }
    values
        .as_array()?
        .iter()
        .map(Value::as_str)
        .filter(|s| *s != Some("<none>:<none>"))
        .collect()
}

fn unique(row: &Value) -> Option<u64> {
    row["Size"]
        .as_u64()?
        .checked_sub(row["SharedSize"].as_u64()?)
}

#[derive(PartialEq)]
struct Snapshot {
    engine: Engine,
    daemon: String,
    images: Rows,
    cache: Rows,
    referenced: BTreeSet<String>,
    supported: bool,
    cache_supported: bool,
}

impl Snapshot {
    fn read() -> Option<Self> {
        let engine = Engine::local()?;
        let info = engine.request("GET", "info")?;
        let daemon = info["ID"].as_str()?.to_owned();
        if daemon.is_empty() {
            return None;
        }
        let df = engine.request("GET", DF)?;
        let images = records(&df, "Images", "Id")?;
        let cache = records(&df, "BuildCache", "ID")?;
        let containers = engine.request("GET", "containers/json?all=1")?;
        let referenced = containers
            .as_array()?
            .iter()
            .map(|r| {
                let id = r["ImageID"].as_str()?;
                image_id(id).then(|| id.to_owned())
            })
            .collect::<Option<_>>()?;
        // Only offer filtered cache removal on modern Docker Engines with BuildKit.
        let supported = info["ServerVersion"]
            .as_str()
            .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
            .is_some_and(|major| major >= 27)
            && engine.request("GET", "version").is_some_and(|v| {
                v["Components"].as_array().is_some_and(|components| {
                    components
                        .iter()
                        .any(|c| c["Name"] == "Engine" && c["Version"] == info["ServerVersion"])
                })
            });
        let cache_supported = supported
            && cache.keys().all(|id| cache_id(id))
            && cache.values().all(|c| parents(c).is_some());
        Some(Self {
            engine,
            daemon,
            images,
            cache,
            referenced,
            supported,
            cache_supported,
        })
    }

    fn image_status(&self, id: &str, row: &Value) -> (&'static str, String) {
        let Some(count) = row["Containers"].as_u64() else {
            return (UNKNOWN, "Chybí počet kontejnerů.".into());
        };
        if count > 0 || self.referenced.contains(id) {
            return (
                KEEP,
                format!(
                    "Odkazujících kontejnerů včetně zastavených: {}.",
                    count.max(1)
                ),
            );
        }
        if !self.supported {
            return (UNKNOWN, "Nelze potvrdit podporovaný Docker Engine.".into());
        }
        if !image_id(id) || unique(row).is_none() || tags(row).is_none() {
            return (
                UNKNOWN,
                "Chybí úplné ID, značky nebo velikost vrstev.".into(),
            );
        }
        if self.images.values().any(|other| other["ParentId"] == id) {
            return (KEEP, "Na obrazu závisí další obraz.".into());
        }
        match tags(row).unwrap().len() {
            0 => (
                REVIEW,
                "Bez kontejneru a značky. Může jít o jedinou kopii místního sestavení.".into(),
            ),
            1 => (
                REVIEW,
                "Bez kontejneru. Ověřte možnost stažení nebo opětovného sestavení.".into(),
            ),
            _ => (
                KEEP,
                "Více značek. Úklid nevynucuje jejich odebrání.".into(),
            ),
        }
    }

    fn cache_status(&self, row: &Value) -> (&'static str, &'static str) {
        match (row["InUse"].as_bool(), row["Shared"].as_bool()) {
            (Some(true), _) => (KEEP, "Záznam používá sestavení."),
            (_, Some(true)) => (KEEP, "Sdílené vrstvy nejsou samostatná úspora."),
            (Some(false), Some(false))
                if self.cache_supported && row["Size"].is_u64() && row["CreatedAt"].is_string() =>
            {
                match row["Type"].as_str() {
                    Some("exec.cachemount") => (
                        REVIEW,
                        "Připojená cache může obsahovat vlastní data sestavení. Ověřte, že je lze obnovit.",
                    ),
                    Some("regular" | "source.local" | "source.git.checkout") => (
                        REBUILD,
                        "Nesdílená cache mimo použití. Další sestavení může trvat déle.",
                    ),
                    _ => (KEEP, "Interní nebo neznámý druh cache."),
                }
            }
            _ => (
                UNKNOWN,
                "Cílené odebrání, velikost nebo využití cache nelze ověřit.",
            ),
        }
    }
}

fn parents(row: &Value) -> Option<Vec<&str>> {
    // Moby's JSON tag for Parents contains a leading space. Also accept the documented key.
    let mut links = Vec::new();
    for key in ["Parents", " Parents"] {
        if !row[key].is_null() {
            for parent in row[key].as_array()? {
                links.push(parent.as_str()?);
            }
        }
    }
    if !row["Parent"].is_null() && row["Parent"] != "" {
        links.push(row["Parent"].as_str()?);
    }
    links.iter().all(|id| cache_id(id)).then_some(links)
}

pub(crate) struct Inventory {
    snapshot: Arc<Snapshot>,
    choices: BTreeMap<u64, String>,
}

pub fn inspect() -> [Panel; 2] {
    let mut images = Panel::new(
        "Docker",
        "Obrazy Dockeru",
        "Výběr platí i na kartě Build cache. Započítáme pouze uvolnitelné vrstvy uvnitř Dockeru.",
    );
    let mut cache = Panel::new(
        "Docker",
        "Build cache",
        "Vyberte místní záznamy. Sdílenou a používanou cache ponecháme. Samostatné buildery nejsou zahrnuty.",
    );
    let Some(s) = Snapshot::read() else {
        for p in [&mut images, &mut cache] {
            p.note = "Nelze ověřit místní Docker Engine. Zkontrolujte kontext, oprávnění a podporu API 1.47.".into();
        }
        return [images, cache];
    };
    let mut choices = BTreeMap::new();
    let mut choice = |id: &str, enabled: bool| {
        enabled.then(|| {
            let key = NEXT.fetch_add(1, Ordering::Relaxed);
            choices.insert(key, id.into());
            key
        })
    };
    for (id, row) in &s.images {
        let short = id.trim_start_matches("sha256:");
        let tags = tags(row).unwrap_or_default().join(", ");
        let title = if tags.is_empty() {
            "Bez značky"
        } else {
            &tags
        };
        let (status, reason) = s.image_status(id, row);
        images.rows.push(Entry {
            name: format!("{title} · {}", short.get(..12).unwrap_or(short)),
            bytes: row["Size"].as_u64(),
            unique: unique(row),
            brew: None,
            path: None,
            docker_id: choice(id, status == REVIEW),
            sdk: None,
            status,
            reason,
        });
    }
    for (id, row) in &s.cache {
        let (status, reason) = s.cache_status(row);
        let kind = row["Type"].as_str().unwrap_or("BuildKit");
        let last = row["LastUsedAt"].as_str().unwrap_or("nezjištěno");
        cache.rows.push(Entry {
            name: format!("{kind} · {id}"),
            path: None,
            bytes: row["Size"].as_u64(),
            unique: None,
            brew: None,
            docker_id: choice(id, matches!(status, REBUILD | REVIEW) && cache_id(id)),
            sdk: None,
            status,
            reason: format!("{reason} Poslední použití: {last}."),
        });
    }
    for p in [&mut images, &mut cache] {
        if p.rows.is_empty() {
            p.note.push_str(" Docker nehlásí žádnou položku.");
        }
    }
    images.docker = Some(Inventory {
        snapshot: Arc::new(s),
        choices,
    });
    [images, cache]
}

// Recalculate uniqueness against the remaining images. Each layer is credited
// to the last selected image that uses it, never to an earlier owner.
impl Snapshot {
    fn projected(&self, remaining: &BTreeSet<&str>, id: &str) -> Option<u64> {
        let names = remaining
            .iter()
            .map(|key| tags(&self.images[*key])?.first().copied())
            .collect::<Option<Vec<_>>>()?;
        let query = filters(json!({"reference":names}));
        if query.len() > 12000 {
            return None;
        }
        let rows = self.engine.request(
            "GET",
            &format!("images/json?all=1&shared-size=1&filters={query}"),
        )?;
        let mut ids = BTreeSet::new();
        let mut amount = None;
        for row in rows.as_array()? {
            let key = row["Id"].as_str()?;
            let original = self.images.get(key)?;
            if row["Size"] != original["Size"] || !ids.insert(key) {
                return None;
            }
            if key == id {
                amount = unique(row);
            }
        }
        if &ids != remaining {
            return None;
        }
        amount.filter(|n| Some(*n) >= unique(&self.images[id]))
    }

    fn image_bytes(&self, ids: &[String]) -> Option<(u64, bool)> {
        let mut remaining: BTreeSet<_> = self.images.keys().map(String::as_str).collect();
        let mut bytes = 0u64;
        let mut partial = false;
        let start = std::time::Instant::now();
        let mut removed_shared = false;
        for id in ids {
            let row = &self.images[id];
            let mut credit = unique(row)?;
            if row["SharedSize"] != 0 {
                if removed_shared {
                    let projected = if start.elapsed().as_secs() < 3 {
                        self.projected(&remaining, id)
                    } else {
                        None
                    };
                    match projected {
                        Some(n) => credit = n,
                        None => partial = true,
                    }
                }
                removed_shared = true;
            }
            bytes = bytes.checked_add(credit)?;
            remaining.remove(id.as_str());
        }
        Some((bytes, partial))
    }

    // BuildKit skips referenced parents. Count a parent only when all children can go first.
    fn cache_order(&self, ids: &BTreeSet<&str>) -> (Vec<String>, Option<String>) {
        let mut left = ids.clone();
        let mut removed = Vec::new();
        let mut children = BTreeMap::<&str, usize>::new();
        for row in self.cache.values() {
            for parent in parents(row).unwrap_or_default() {
                *children.entry(parent).or_default() += 1;
            }
        }
        let mut ready: Vec<_> = ids
            .iter()
            .copied()
            .filter(|key| !children.contains_key(key))
            .collect();
        while let Some(key) = ready.pop() {
            if !left.remove(key) {
                continue;
            }
            removed.push(key.to_owned());
            for parent in parents(&self.cache[key]).unwrap_or_default() {
                let count = children.get_mut(parent).unwrap();
                *count -= 1;
                if *count == 0 && left.contains(parent) {
                    ready.push(parent);
                }
            }
        }
        let blocked = left.first().map(|id| {
            let child = self.cache.iter().find(|(key, row)| {
                !removed.contains(key) && parents(row).is_some_and(|links| links.contains(id))
            });
            match child {
                Some((key,_)) => format!("Cache {id} zatím zůstává. Potřebuje ji {key}. Vyberte i tento záznam, pokud to lze, nebo původní odškrtněte."),
                None => "Nelze ověřit návaznosti cache. Změňte výběr.".into(),
            }
        });
        (removed, blocked)
    }
}

#[derive(Serialize)]
struct Item {
    id: String,
    name: String,
    bytes: u64,
}

#[derive(Serialize)]
pub(crate) struct Plan {
    #[serde(skip)]
    snapshot: Arc<Snapshot>,
    images: Vec<Item>,
    cache: Vec<Item>,
    image_bytes: u64,
    cache_bytes: u64,
    estimated_bytes: u64,
    partial: bool,
    overlap_bytes: u64,
    blocked: Option<String>,
}

pub(crate) fn preview(report: &mut Report, ids: &[u64]) -> Result<Value, &'static str> {
    if ids.is_empty() {
        return Ok(Value::Null);
    }
    let inv = report
        .development
        .inventory
        .iter()
        .find_map(|p| p.docker.as_ref())
        .ok_or(INVALID)?;
    let s = &inv.snapshot;
    let mut images = vec![];
    let mut cache = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(*id) {
            return Err(INVALID);
        }
        let key = inv.choices.get(id).ok_or(INVALID)?;
        if image_id(key) {
            images.push(key.clone());
        } else if cache_id(key) {
            cache.insert(key.as_str());
        } else {
            return Err(INVALID);
        }
    }
    images.sort_by_key(|id| {
        (
            !tags(&s.images[id]).unwrap_or_default().is_empty(),
            id.clone(),
        )
    });
    let (image_bytes, partial) = s.image_bytes(&images).ok_or(INVALID)?;
    let (cache, mut blocked) = s.cache_order(&cache);
    let images = images
        .into_iter()
        .map(|id| {
            let row = &s.images[&id];
            let name = tags(row).unwrap_or_default().join(", ");
            Item {
                id,
                name: if name.is_empty() {
                    "Bez značky".into()
                } else {
                    name
                },
                bytes: row["Size"].as_u64().unwrap(),
            }
        })
        .collect();
    let cache: Vec<_> = cache
        .into_iter()
        .map(|id| {
            let row = &s.cache[&id];
            Item {
                id,
                name: row["Type"].as_str().unwrap_or("BuildKit").into(),
                bytes: row["Size"].as_u64().unwrap(),
            }
        })
        .collect();
    if !cache.is_empty() && cache_path(&cache).is_none() {
        blocked = Some("Vyberte méně záznamů cache v jednom kroku.".into());
    }
    let cache_bytes = cache
        .iter()
        .try_fold(0u64, |sum, item| sum.checked_add(item.bytes))
        .ok_or(INVALID)?;
    let estimated_bytes = image_bytes.checked_add(cache_bytes).ok_or(INVALID)?;
    // Engine does not expose the link from a shared BuildKit record to a particular image.
    let overlap_bytes = s
        .cache
        .values()
        .filter(|row| row["Shared"] != false)
        .fold(0u64, |sum, row| {
            sum.saturating_add(row["Size"].as_u64().unwrap_or(u64::MAX))
        })
        .min(image_bytes);
    let plan = Plan {
        snapshot: s.clone(),
        images,
        cache,
        image_bytes,
        cache_bytes,
        estimated_bytes,
        partial,
        overlap_bytes,
        blocked,
    };
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    let value = json!({"token":token,"plan":plan});
    if plan.blocked.is_none() {
        report.docker_plan = Some((token, plan));
    }
    Ok(value)
}

// Moby interprets the id filter as a regular expression. Build one anchored
// alternative from validated full IDs. Never retry without the filter.
fn cache_path(items: &[Item]) -> Option<String> {
    if items.is_empty() || items.iter().any(|item| !cache_id(&item.id)) {
        return None;
    }
    let keys: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
    let exact = format!("^({})$", keys.join("|"));
    let query = filters(json!({"id":[exact]}));
    (query.len() <= 12000).then(|| format!("build/prune?all=false&filters={query}"))
}

impl Plan {
    fn current(&self) -> Option<Snapshot> {
        let s = Snapshot::read()?;
        (s.supported && s.engine == self.snapshot.engine && s.daemon == self.snapshot.daemon)
            .then_some(s)
    }

    fn matches_image(&self, s: &Snapshot, id: &str) -> bool {
        let Some(row) = s.images.get(id) else {
            return false;
        };
        let original = &self.snapshot.images[id];
        s.image_status(id, row).0 == REVIEW
            && ["Created", "Size", "RepoTags", "RepoDigests", "ParentId"]
                .iter()
                .all(|k| row[*k] == original[*k])
    }

    pub(crate) fn execute(self) -> Result<Value, &'static str> {
        let mut current = self.current().ok_or(CHANGED)?;
        if current != *self.snapshot
            || self.blocked.is_some()
            || (self.images.is_empty() && self.cache.is_empty())
        {
            return Err(CHANGED);
        }
        let mut acknowledged = BTreeSet::new();
        let mut cache_reclaimed = None;
        let mut stopped = false;
        if !self.cache.is_empty() {
            let keys: BTreeSet<_> = self.cache.iter().map(|i| i.id.as_str()).collect();
            let path = cache_path(&self.cache).ok_or(INVALID)?;
            let result = current.engine.request("POST", &path);
            if let Some(result) = result {
                cache_reclaimed = result["SpaceReclaimed"].as_u64();
                if let Some(deleted) = result["CachesDeleted"].as_array() {
                    for id in deleted {
                        match id.as_str().filter(|key| keys.contains(key)) {
                            Some(key) => {
                                acknowledged.insert(key.to_owned());
                            }
                            None => stopped = true,
                        }
                    }
                }
            }
            stopped |= acknowledged.len() != keys.len();
        }
        for (i, image) in self.images.iter().enumerate() {
            if stopped {
                break;
            }
            if i > 0 || !self.cache.is_empty() {
                let Some(next) = self.current() else {
                    stopped = true;
                    break;
                };
                current = next;
            }
            if !image_id(&image.id)
                || !self.matches_image(&current, &image.id)
                || acknowledged
                    .iter()
                    .any(|id| current.images.contains_key(id) || current.cache.contains_key(id))
            {
                stopped = true;
                break;
            }
            let path = format!("images/{}?force=false&noprune=true", image.id);
            let reply = current.engine.request("DELETE", &path);
            if !reply
                .as_ref()
                .and_then(Value::as_array)
                .is_some_and(|rows| rows.iter().any(|r| r["Deleted"] == image.id))
            {
                stopped = true;
                break;
            }
            acknowledged.insert(image.id.clone());
        }
        let after = self.current();
        let removed = acknowledged
            .iter()
            .filter(|id| {
                after
                    .as_ref()
                    .is_some_and(|s| !s.images.contains_key(*id) && !s.cache.contains_key(*id))
            })
            .count();
        Ok(
            json!({"removed":removed,"success":!stopped && removed==self.images.len()+self.cache.len(),
            "cache_reclaimed":cache_reclaimed,"verified":after.is_some()}),
        )
    }
}
