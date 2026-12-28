use super::*;
use std::collections::BTreeMap;

const LIVE: &str = "Běžící proces";
const LOADED: &str = "Načtená knihovna";
const PATH: &str = "Cesta Homebrew";
const DECLARED: &str = "Brewfile";
const VERSION: &str = "Shoda verze";
const HINT: &str = "Možné použití";

#[derive(Default)]
pub(super) struct Uses {
    // Match requirements to a tool family, but local executable paths to one prefix only.
    hits: BTreeMap<String, BTreeMap<PathBuf, BrewProject>>,
    pub home: BTreeSet<String>,
    pub running: BTreeSet<String>,
    pub processes_read: bool,
    pub incomplete: bool,
}

pub(super) fn reason(evidence: &str) -> &'static str {
    match evidence {
        LIVE => "Proces z této instalace pracuje ve složce projektu.",
        LOADED => "Knihovnu načetl proces s pracovní složkou v projektu.",
        PATH => "Projekt odkazuje na cestu této instalace. Ověřte, zda je stále aktivní.",
        DECLARED => "Projekt požaduje balíček v souboru Brewfile.",
        VERSION => "Verze odpovídá požadavku projektu. Původ nástroje není ověřen.",
        _ => "Projekt může nástroj používat i z jiné instalace. Zkontrolujte nalezené soubory.",
    }
}

fn priority(evidence: &str) -> u8 {
    match evidence {
        LIVE => 5,
        LOADED => 4,
        PATH => 3,
        DECLARED => 2,
        VERSION => 1,
        _ => 0,
    }
}

fn insert(map: &mut BTreeMap<PathBuf, BrewProject>, hit: BrewProject) {
    if map.get(&hit.project).is_none_or(|old| {
        priority(hit.evidence) > priority(old.evidence)
            || (hit.evidence == old.evidence && hit.source < old.source)
    }) {
        map.insert(hit.project.clone(), hit);
    }
}

// Only inspect the link itself for binaries in a known Homebrew bin directory.
pub(super) fn installation(path: &Path) -> Option<String> {
    let prefix = ["/opt/homebrew", "/usr/local"]
        .into_iter()
        .find(|p| path.starts_with(p))?;
    let local = path.strip_prefix(prefix).ok()?;
    if local.starts_with("share/flutter") {
        return Some(format!("{prefix}/flutter"));
    }
    if local
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return None;
    }
    let target;
    let rel = if local.parent() == Some(Path::new("bin")) {
        target = fs::read_link(path).ok()?;
        target
            .strip_prefix("..")
            .or_else(|_| target.strip_prefix(prefix))
            .ok()?
    } else {
        local
    };
    if rel.starts_with("Caskroom/flutter") {
        return Some(format!("{prefix}/flutter"));
    }
    let mut parts = rel.iter();
    if !matches!(parts.next()?.to_str()?, "Cellar" | "opt") {
        return None;
    }
    Some(format!("{prefix}/{}", parts.next()?.to_str()?))
}

impl Uses {
    fn hit(&mut self, key: &str, project: &Path, source: &Path, evidence: &'static str) {
        let records = self.hits.entry(key.into()).or_default();
        insert(
            records,
            BrewProject {
                project: project.into(),
                source: source.into(),
                evidence,
            },
        );
    }

    pub fn observe(&mut self, name: &str, path: &Path, project: Option<&Path>) {
        let hint = match name {
            "package.json" => "node",
            "pyproject.toml" | "requirements.txt" | "Pipfile" | "pyvenv.cfg" => "python",
            "composer.json" => "php",
            "Podfile" | "Podfile.lock" => "cocoapods",
            "Gemfile" | ".ruby-version" => "ruby",
            "Dockerfile"
            | "compose.yaml"
            | "compose.yml"
            | "docker-compose.yml"
            | "docker-compose.yaml" => "docker",
            _ if name.ends_with(".php") => "php",
            _ if name.ends_with(".py") => "python",
            _ => "",
        };
        if let Some(root) = project {
            if !hint.is_empty() {
                self.hit(&format!("tool/{hint}"), root, path, HINT);
            }
            if hint == "docker" && name != "Dockerfile" {
                self.hit("tool/docker-compose", root, path, HINT);
            }
        }
        if !matches!(
            name,
            "Brewfile"
                | "package.json"
                | "composer.json"
                | "pyvenv.cfg"
                | ".nvmrc"
                | ".node-version"
                | ".python-version"
                | "pubspec.yaml"
                | ".fvmrc"
                | "Makefile"
                | "CMakeLists.txt"
                | "local.properties"
                | "project.pbxproj"
                | "Podfile"
                | "Gemfile"
        ) && !name.ends_with(".sh")
            && !name.ends_with(".zsh")
            && !name.ends_with(".py")
        {
            return;
        }
        let Some(text) = small_text(path) else {
            self.incomplete = true;
            return;
        };
        if name == "Brewfile" {
            for line in text.lines() {
                let Some((key, arg)) = line.trim().split_once(char::is_whitespace) else {
                    continue;
                };
                if !matches!(key, "brew" | "cask") {
                    continue;
                }
                let mut tokens = arg.trim().split(['"', '\'']);
                if let (Some(""), Some(pkg)) = (tokens.next(), tokens.next()) {
                    let pkg = pkg.rsplit('/').next().unwrap_or(pkg);
                    if let Some(root) = project {
                        self.hit(pkg, root, path, DECLARED);
                    } else {
                        self.home.insert(pkg.into());
                    }
                }
            }
            return;
        }
        let Some(root) = project else {
            return;
        };
        let version = match name {
            ".nvmrc" | ".node-version" => Some("node"),
            ".python-version" => Some("python"),
            _ => None,
        };
        if let Some(tool) = version {
            self.version(tool, text.trim(), root, path);
            return;
        }
        if name == "pubspec.yaml" || name == ".fvmrc" {
            if name == ".fvmrc" {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(v) = json["flutter"].as_str() {
                        self.version("flutter", v, root, path);
                    }
                }
            }
            if name == ".fvmrc" || text.lines().any(|l| l.trim().starts_with("sdk: flutter")) {
                self.hit("tool/flutter", root, path, HINT);
            }
            return;
        }
        if matches!(name, "package.json" | "composer.json") {
            let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
                self.incomplete = true;
                return;
            };
            if let Some(v) = json.pointer("/engines/node").and_then(|v| v.as_str()) {
                self.version("node", v, root, path);
            }
            if let Some(scripts) = json["scripts"].as_object() {
                for script in scripts.values().filter_map(|s| s.as_str()) {
                    self.script(script, root, path);
                }
            }
            return;
        }
        self.script(&text, root, path);
    }

    fn version(&mut self, tool: &str, value: &str, root: &Path, source: &Path) {
        let v = value.trim_start_matches(['v', '^', '~']);
        if v.split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        {
            self.hit(&format!("version/{tool}/{v}"), root, source, VERSION);
        }
    }

    fn script(&mut self, text: &str, root: &Path, source: &Path) {
        let python = source.extension().is_some_and(|ext| ext == "py");
        for line in text.lines().map(str::trim) {
            // Python identifiers such as "node" or "bundle" are not shell commands.
            let commands = !python
                || line.starts_with("#!")
                || [
                    "subprocess.",
                    "Popen(",
                    "os.system(",
                    "os.popen(",
                    "shutil.which(",
                ]
                .iter()
                .any(|call| line.contains(call));
            if !commands && !line.contains("/opt/homebrew/") && !line.contains("/usr/local/") {
                continue;
            }
            let line = line
                .strip_prefix("#!")
                .unwrap_or(line)
                .split('#')
                .next()
                .unwrap_or("");
            for command in line.split([';', '|', '&', '(', '`']) {
                let mut first = true;
                for word in command
                    .split(|c: char| c.is_whitespace() || "'\",)=[]!<>".contains(c))
                    .filter(|s| !s.is_empty())
                {
                    let executable = commands
                        && first
                        && !command
                            .trim_start()
                            .strip_prefix(word)
                            .is_some_and(|rest| rest.trim_start().starts_with('='));
                    if first
                        && matches!(
                            word,
                            "exec" | "sudo" | "env" | "/usr/bin/env" | "command" | "then" | "if"
                        )
                    {
                        continue;
                    }
                    first = false;
                    if word.starts_with("/opt/homebrew/") || word.starts_with("/usr/local/") {
                        if let Some(key) = installation(Path::new(word)) {
                            self.hit(&key, root, source, PATH);
                        }
                    } else if executable {
                        let tool = match word {
                            "pod" => "cocoapods",
                            "ffprobe" => "ffmpeg",
                            "plink" | "puttygen" => "putty",
                            "npm" | "npx" => "node",
                            "python3" => "python",
                            "ruby" | "gem" | "bundle" => "ruby",
                            "node" | "python" | "php" | "flutter" | "git" | "docker"
                            | "docker-compose" | "ffmpeg" | "yt-dlp" | "gallery-dl" | "colima"
                            | "putty" => word,
                            _ => continue,
                        };
                        self.hit(&format!("tool/{tool}"), root, source, HINT);
                    }
                }
            }
        }
    }

    pub fn match_processes(&mut self, items: &[Piece]) {
        let roots: BTreeSet<_> = items.iter().filter_map(|i| i.project.as_deref()).collect();
        for item in items.iter().filter(|i| i.path.ends_with(".git")) {
            if let Some(root) = &item.project {
                self.hit("tool/git", root, &item.path, HINT);
            }
        }
        let Some(list) = probe(Path::new("/bin/ps"), &["-axo", "pid=,comm="]) else {
            return;
        };
        self.processes_read = true;
        let mut procs = BTreeMap::new();
        for line in list.lines() {
            let Some((pid, exe)) = line.trim().split_once(char::is_whitespace) else {
                continue;
            };
            if pid.parse::<u32>().is_err() {
                continue;
            }
            if let Some(key) = installation(Path::new(exe.trim())) {
                self.running.insert(key.clone());
                procs.insert(pid, key);
            }
        }
        if procs.is_empty() {
            return;
        }
        let pids = procs.keys().copied().collect::<Vec<_>>().join(",");
        let Some(output) = probe(
            Path::new("/usr/sbin/lsof"),
            &["-nP", "-a", "-p", &pids, "-d", "cwd,txt", "-Fpfn"],
        ) else {
            self.incomplete = true;
            return;
        };
        // lsof can report mapped libraries before the working directory.
        let mut cwd = BTreeMap::new();
        let mut loaded = BTreeSet::new();
        let (mut pid, mut fd) = ("", "");
        for line in output.lines() {
            if let Some(value) = line.strip_prefix('p') {
                pid = value;
                fd = "";
            } else if let Some(value) = line.strip_prefix('f') {
                fd = value;
            } else if let Some(path) = line.strip_prefix('n').map(Path::new) {
                match fd {
                    "cwd" if path.is_absolute() => {
                        cwd.insert(pid, path);
                    }
                    "txt"
                        if path
                            .extension()
                            .is_some_and(|ext| ext == "dylib" || ext == "so") =>
                    {
                        if let Some(key) = installation(path) {
                            self.running.insert(key.clone());
                            loaded.insert((pid, key));
                        }
                    }
                    _ => (),
                }
            }
        }
        for (pid, key) in procs {
            let Some(path) = cwd.get(pid) else {
                self.incomplete = true;
                continue;
            };
            if let Some(root) = path.ancestors().find(|p| roots.contains(p)) {
                self.hit(&key, root, path, LIVE);
                for (_, lib) in loaded.iter().filter(|(owner, _)| *owner == pid) {
                    self.hit(lib, root, path, LOADED);
                }
            }
        }
    }

    pub fn for_package(&self, key: &str, raw: &str, versions: &[String]) -> Vec<BrewProject> {
        let mut records = BTreeMap::new();
        let family = raw.split('@').next().unwrap_or(raw);
        let mut keys = vec![key.to_owned(), raw.to_owned(), format!("tool/{family}")];
        for v in versions {
            let mut v = v.split('_').next().unwrap_or(v);
            loop {
                keys.push(format!("version/{family}/{v}"));
                let Some((shorter, _)) = v.rsplit_once('.') else {
                    break;
                };
                v = shorter;
            }
        }
        for k in keys {
            if let Some(hits) = self.hits.get(&k) {
                for hit in hits.values() {
                    insert(&mut records, hit.clone());
                }
            }
        }
        let mut hits: Vec<_> = records.into_values().collect();
        hits.sort_by_key(|h| std::cmp::Reverse(priority(h.evidence)));
        hits
    }
}
