use crate::scan::Candidate;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::DirEntry,
    path::{Path, PathBuf},
};

const SOURCES: &str = "Zdroje a Git";
const DOCKER: &str = "Docker";
const SDK: &str = "SDK";
const LIBRARIES: &str = "Knihovny";
const DEPS: &str = "Závislosti";
const BUILDS: &str = "Buildy";
const TOOLS: &str = "Další vývoj";

#[derive(Clone, Copy, Default)]
pub struct Scope<'a> {
    pub(crate) project: Option<&'a Path>,
    part: Option<(&'static str, &'a Path)>,
    root: Option<&'a Path>,
}

impl<'a> Scope<'a> {
    pub fn root(dir: &'a Path, name: &str, home: &Path) -> Self {
        Self {
            root: Some(dir),
            ..Self::default()
        }
        .child(dir, name, home, false, false)
    }

    pub fn accepts_build_cache(self) -> bool {
        matches!(self.part, None | Some((BUILDS, _)))
    }

    #[cfg(not(target_os = "ios"))]
    pub fn owns_build(self, path: &Path) -> bool {
        let depth = if path
            .parent()
            .is_some_and(|p| p.ends_with(".next/dev/cache"))
        {
            3
        } else {
            2
        };
        matches!(self.part, Some((BUILDS, root)) if self.project.is_some() && path.ancestors().nth(depth) == Some(root))
    }

    pub fn active(self) -> bool {
        self.project.is_some() || self.part.is_some()
    }

    pub fn project_source(self) -> bool {
        self.project.is_some() && self.part.is_none()
    }

    pub fn project_venv(self, dir: &Path) -> bool {
        self.project.is_some()
            && matches!(self.part, Some((DEPS, p)) if p == dir)
            && (dir.ends_with(".venv") || dir.ends_with("venv"))
    }

    pub fn can_detect(self, dir: &Path, home: &Path) -> bool {
        self.part.is_none()
            && dir != home
            && !dir.starts_with("/opt/homebrew")
            && !dir.starts_with("/usr/local/Cellar")
            && !dir.starts_with("/usr/local/Caskroom")
            && dir.parent().is_some()
            && !dir.strip_prefix(home).is_ok_and(|rel| {
                (rel.starts_with("Library")
                    && !rel.starts_with("Library/Mobile Documents")
                    && !rel.starts_with("Library/CloudStorage"))
                    || rel.starts_with("AppData")
                    || rel
                        .components()
                        .next()
                        .is_some_and(|s| s.as_os_str().to_string_lossy().starts_with('.'))
            })
    }

    pub fn detect(&mut self, dir: &'a Path, entries: &[std::io::Result<DirEntry>]) {
        // A nested repository owns its own files. Packages within a monorepo stay together.
        if entries.iter().flatten().any(|e| {
            let name = e.file_name();
            let Some(n) = name.to_str() else { return false };
            let marker = n == ".git"
                || (self.project.is_none()
                    && (matches!(
                        n,
                        "Cargo.toml"
                            | "package.json"
                            | "pubspec.yaml"
                            | "pyproject.toml"
                            | "composer.json"
                            | "go.mod"
                            | "Package.swift"
                            | "pom.xml"
                            | "build.gradle"
                            | "build.gradle.kts"
                            | "Gemfile"
                            | "CMakeLists.txt"
                    ) || n.ends_with(".sln")
                        || n.ends_with(".csproj")
                        || n.ends_with(".xcodeproj")));
            marker
                && e.file_type().is_ok_and(|t| {
                    t.is_file() || (t.is_dir() && (n == ".git" || n.ends_with(".xcodeproj")))
                })
        }) {
            self.project = Some(dir);
        }
    }

    pub fn child(self, p: &'a Path, name: &str, home: &Path, cache: bool, next: bool) -> Self {
        let parent = p.parent().unwrap_or(p);
        if let Some((kind, _)) = self.part {
            if (kind == SDK && crate::inventory::sdk_part(p))
                || (kind == BUILDS && parent.ends_with("DerivedData"))
            {
                return Self {
                    part: Some((kind, p)),
                    ..self
                };
            }
        }
        if self.part.is_some() && !next && !cache {
            return self;
        }
        let rel = p.strip_prefix(home).unwrap_or(p);
        let kind = if next {
            BUILDS
        } else if cache {
            DEPS
        } else if matches!(name, ".colima" | ".docker")
            || rel.starts_with("Library/Containers/com.docker.docker")
            || rel.starts_with("Library/Group Containers/group.com.docker")
            || rel.starts_with("AppData/Local/Docker")
            || rel.starts_with("AppData/Roaming/Docker")
        {
            DOCKER
        } else if matches!(name, ".rustup" | ".android" | ".nvm" | ".pyenv" | ".fvm")
            || p.ends_with("Library/Android/sdk")
            || p.ends_with("AppData/Local/Android/Sdk")
            || p.ends_with("Library/Developer/CoreSimulator")
            || p.ends_with("Caskroom/flutter")
            || p.ends_with("dotnet/sdk")
            || p.ends_with(".dotnet/sdk")
            || rel == Path::new("fvm/versions")
            || rel == Path::new("AppData/Local/nvm")
            || rel == Path::new("AppData/Roaming/nvm")
            || p.ends_with("Windows Kits")
            || (name == "flutter"
                && p.join("bin/flutter")
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file()))
        {
            SDK
        } else if matches!(
            name,
            "node_modules"
                | ".venv"
                | ".gradle"
                | ".pub-cache"
                | ".pnpm-store"
                | "Pods"
                | "site-packages"
        ) || p.ends_with(".cargo/registry")
            || p.ends_with(".cargo/git")
            || p.ends_with(".m2/repository")
            || p.ends_with(".nuget/packages")
            || p.ends_with("go/pkg/mod")
            || (self.project.is_some()
                && matches!(name, "vendor" | "venv" | ".dart_tool" | ".yarn"))
        {
            DEPS
        } else if matches!(name, ".next" | "DerivedData")
            || (self.project.is_some()
                && matches!(
                    name,
                    "target"
                        | "build"
                        | "dist"
                        | "out"
                        | ".build"
                        | ".output"
                        | ".nuxt"
                        | "obj"
                        | "__pycache__"
                        | "coverage"
                ))
        {
            BUILDS
        } else if parent.ends_with("homebrew/Cellar")
            || parent.ends_with("homebrew/Caskroom")
            || parent == Path::new("/usr/local/Cellar")
            || parent == Path::new("/usr/local/Caskroom")
            || p.ends_with("homebrew/lib")
            || p.ends_with("Library/Frameworks")
            || (self.project.is_some() && matches!(name, "libs" | "Frameworks"))
        {
            LIBRARIES
        } else if name == ".git" {
            SOURCES
        } else if matches!(name, ".vscode" | ".npm-global")
            || p.ends_with(".cargo/bin")
            || p.ends_with("Xcode/Archives")
        {
            TOOLS
        } else {
            return self;
        };
        Self {
            part: Some((kind, p)),
            ..self
        }
    }

    pub fn library(self, path: &'a Path) -> Option<Self> {
        if self.project.is_some()
            && self.part.is_none()
            && matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("a" | "lib" | "dylib" | "dll" | "so")
            )
        {
            return Some(Self {
                part: Some((LIBRARIES, path)),
                ..self
            });
        }
        None
    }

    // Assign each counted byte to exactly one piece. Both views reference these same pieces.
    pub fn record(self, totals: &mut Totals, fallback: &Path, bytes: u64) {
        // A workspace member may contain only symlinks to the root installation.
        if bytes == 0
            && !(self.project.is_some()
                && fallback.ends_with("node_modules")
                && matches!(self.part, Some((DEPS, path)) if path == fallback))
        {
            return;
        }
        let (kind, path) = self.part.unwrap_or_else(|| {
            self.project.map_or_else(
                || (TOOLS, tool_folder(self.root.unwrap_or(fallback), fallback)),
                |p| (SOURCES, p),
            )
        });
        *totals
            .entry((self.project.map(Path::to_owned), kind, path.to_owned()))
            .or_default() += bytes;
    }
}

// Group loose development files by their owning tool, without leaving the scan root.
fn tool_folder<'a>(root: &Path, dir: &'a Path) -> &'a Path {
    let Ok(relative) = dir.strip_prefix(root) else {
        return dir;
    };
    let depth = if relative.starts_with("Library")
        || relative.starts_with("AppData")
        || relative.starts_with(".local/share")
    {
        3
    } else if relative
        .components()
        .next()
        .is_some_and(|c| c.as_os_str().to_string_lossy().starts_with('.'))
        || root.ends_with("opt/homebrew")
    {
        1
    } else {
        2
    };
    dir.ancestors()
        .nth(relative.components().count().saturating_sub(depth))
        .unwrap_or(dir)
}

pub type Totals = BTreeMap<(Option<PathBuf>, &'static str, PathBuf), u64>;

#[derive(Serialize)]
pub struct Piece {
    pub kind: &'static str,
    pub path: PathBuf,
    pub project: Option<PathBuf>,
    pub bytes: u64,
    pub reclaimable: u64,
    pub candidate: Option<u64>,
    pub advice: String,
}

#[derive(Serialize, Default)]
pub struct Group {
    pub name: String,
    pub path: Option<PathBuf>,
    pub bytes: u64,
    pub reclaimable: u64,
    pub node_modules_bytes: Option<u64>,
    pub items: Vec<usize>,
}

#[derive(Serialize, Default)]
pub struct Development {
    pub items: Vec<Piece>,
    pub groups: Vec<Group>,
    pub projects: Vec<Group>,
    pub inventory: Vec<crate::inventory::Panel>,
}

fn advice(kind: &str, path: &Path) -> &'static str {
    match kind {
        DOCKER => "Ponechat virtuální disk i konfiguraci. Jednotlivé obrazy a cache najdete v Analýze.",
        SDK => "V Analýze zkontrolujte vazby na projekty a výběr verzí SDK a simulátorů.",
        DEPS if path.ends_with("node_modules") => "Ponechat. Obnova bez místní cache nebyla ověřena. Podrobná kontrola vyžaduje sken projektu na počítači.",
        DEPS => "Ponechat. Před novou instalací ověřte manifest, uzamčené verze a dostupnost balíčků.",
        LIBRARIES if path.starts_with("/opt/homebrew/Cellar") || path.starts_with("/usr/local/Cellar") => "Vazby ověřte v Analýze Homebrew. Balíčky odebírejte pouze přes Homebrew.",
        LIBRARIES => "Ponechat. Knihovnu mohou využívat další nástroje. Odebrání řešte přes správce balíčků.",
        BUILDS => "Ponechat. Výstupy mohou obsahovat vlastní artefakty. Po kontrole použijte čisticí příkaz projektu.",
        SOURCES if path.ends_with(".git") => "Ponechat historii Gitu včetně lokálních větví a neodeslaných změn.",
        SOURCES => "Ponechat zdrojové soubory, konfiguraci a další obsah projektu.",
        _ => "Ponechat. Pro tato vývojová data nemáme pravidlo bezpečného úklidu.",
    }
}

impl Development {
    pub fn from_totals(totals: Totals, candidates: &[Candidate]) -> Self {
        let mut report = Self::default();
        let mut groups = BTreeMap::<&str, Group>::new();
        let mut projects = BTreeMap::<PathBuf, Group>::new();
        // Only exact approved output paths carry IDs. Project roots are never targets.
        let by_path: BTreeMap<_, _> = candidates.iter().map(|c| (c.path.as_path(), c)).collect();
        for ((project, kind, path), bytes) in totals {
            let candidate = by_path.get(path.as_path()).filter(|c| c.bytes == bytes);
            let reclaimable = candidate.map_or(0, |c| c.bytes);
            let advice = candidate.map_or_else(|| advice(kind, &path), |c| c.reason);
            let add = |g: &mut Group| {
                g.bytes += bytes;
                g.reclaimable += reclaimable;
                if g.path.is_some() && kind == DEPS && path.ends_with("node_modules") {
                    *g.node_modules_bytes.get_or_insert(0) += bytes;
                }
                g.items.push(report.items.len());
            };
            add(groups.entry(kind).or_insert_with(|| Group {
                name: kind.into(),
                ..Default::default()
            }));
            if let Some(root) = &project {
                add(projects.entry(root.clone()).or_insert_with(|| Group {
                    name: root
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    path: Some(root.clone()),
                    ..Default::default()
                }));
            }
            report.items.push(Piece {
                kind,
                project,
                path,
                bytes,
                reclaimable,
                candidate: candidate.map(|c| c.id),
                advice: advice.into(),
            });
        }
        report.groups = groups.into_values().collect();
        report.projects = projects.into_values().collect();
        for view in [&mut report.groups, &mut report.projects] {
            for g in view.iter_mut() {
                g.items
                    .sort_by_key(|&i| std::cmp::Reverse(report.items[i].bytes));
            }
            view.sort_by_key(|g| std::cmp::Reverse(g.bytes));
        }
        report
    }
}
