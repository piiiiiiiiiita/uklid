//! Read-only diagnostics. A lockfile can describe a reinstall, never authorize removal.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

const FIELDS: [&str; 3] = ["dependencies", "devDependencies", "optionalDependencies"];
const MISMATCH: &str = "Přímé závislosti neodpovídají zámku.";
const SOURCE: &str = "Zkontrolujte místní či jiné zdroje a kontrolní součty balíčků.";
const WORKSPACE: &str = "Obnovujte celý workspace z kořene včetně místních balíčků.";
type Recovery = Result<&'static str, &'static str>;

fn present(dir: &Path, name: &str) -> bool {
    !absent(&dir.join(name))
}

fn read(path: &Path) -> Option<String> {
    text(path, &mut Stamp::default())
}

fn object(path: &Path) -> Option<Value> {
    json(path, &mut Stamp::default()).filter(Value::is_object)
}

fn yaml(input: &str) -> Option<Value> {
    serde_saphyr::from_str(input).ok()
}

fn sha512(s: &str) -> bool {
    s.strip_prefix("sha512-")
        .is_some_and(|v| v.len() == 88 && STANDARD.decode(v).is_ok_and(|h| h.len() == 64))
}

fn direct(pkg: &Value) -> impl Iterator<Item = (&str, &Value)> {
    FIELDS
        .iter()
        .filter_map(|f| pkg[*f].as_object())
        .flatten()
        .map(|(name, v)| (name.as_str(), v))
}

fn npm_restore(dir: &Path, base: &Path, pkg: &Value, issues: &mut Vec<&str>) -> Recovery {
    let lock = object(&dir.join("package-lock.json")).ok_or("Chybí čitelný package-lock.json.")?;
    let records = lock["packages"]
        .as_object()
        .filter(|_| matches!(lock["lockfileVersion"].as_u64(), Some(2 | 3)))
        .ok_or("Chybí podporovaný zámek npm v2 nebo v3.")?;
    let origin = records.get("").ok_or(MISMATCH)?;
    if FIELDS
        .iter()
        .chain(["peerDependencies"].iter())
        .any(|k| origin.get(*k) != pkg.get(*k))
        || direct(pkg).any(|(name, _)| !records.contains_key(&format!("node_modules/{name}")))
    {
        return Err(MISMATCH);
    }
    if records.values().any(|p| p["hasInstallScript"] == true) {
        issues.push("Zámek uvádí instalační skripty balíčků.");
    }
    let hidden = object(&base.join(".package-lock.json"));
    if let Some(entries) = hidden
        .as_ref()
        .filter(|h| h["lockfileVersion"] == 3)
        .and_then(|h| h["packages"].as_object())
    {
        if direct(pkg).any(|(name, _)| !entries.contains_key(&format!("node_modules/{name}")))
            || entries.iter().any(|(k, v)| {
                !records.get(k).is_some_and(|p| {
                    ["version", "resolved", "integrity", "bin"]
                        .iter()
                        .all(|f| v[*f] == p[*f])
                })
            })
        {
            return Err("Skrytý zámek npm neodpovídá projektu.");
        }
        if entries.values().any(|p| {
            p["integrity"]
                .as_str()
                .and_then(|s| s.strip_prefix("sha512-"))
                .is_some_and(|s| npm::archive(s).is_none())
        }) {
            issues.push("V cache npm chybí nebo není přístupný alespoň jeden archiv.");
        }
    } else {
        issues.push("Chybí čitelný skrytý zámek npm v3.");
    }
    if records.iter().any(|(name, p)| {
        !name.is_empty()
            && (p["link"] == true
                || p["inBundle"] == true
                || !p["resolved"]
                    .as_str()
                    .is_some_and(|url| url.starts_with("https://registry.npmjs.org/"))
                || !p["integrity"].as_str().is_some_and(sha512)
                || !p["version"].is_string())
    }) {
        return Err(SOURCE);
    }
    Ok("npm ci")
}

fn pnpm_restore(dir: &Path, pkg: &Value, issues: &mut Vec<&str>) -> Recovery {
    let raw = read(&dir.join("pnpm-lock.yaml")).ok_or("Chybí čitelný pnpm-lock.yaml.")?;
    let lock = yaml(&raw).ok_or("Nelze ověřit formát pnpm-lock.yaml.")?;
    let store = dir.join("node_modules/.pnpm");
    let installed = store
        .symlink_metadata()
        .ok()
        .filter(|m| m.is_dir() && !linked(m))
        .and_then(|_| read(&store.join("lock.yaml")));
    match installed {
        None => issues.push("Chybí čitelná kopie zámku v .pnpm."),
        Some(s) if s != raw => return Err("Kopie zámku v .pnpm se liší od pnpm-lock.yaml."),
        _ => (),
    }
    let version = &lock["lockfileVersion"];
    if !matches!(version.as_str(), Some("6.0" | "9.0"))
        && !matches!(version.as_f64(), Some(6.0 | 9.0))
    {
        return Err("Nerozpoznaná verze zámku pnpm.");
    }
    let packages = lock["packages"]
        .as_object()
        .filter(|p| !p.is_empty())
        .ok_or(SOURCE)?;
    if packages.values().any(|p| p["requiresBuild"] == true) {
        issues.push("Některé balíčky vyžadují sestavení.");
    }
    if lock.get("patchedDependencies").is_some()
        || packages.values().any(|p| {
            let r = &p["resolution"];
            !r["integrity"].as_str().is_some_and(sha512)
                || r.get("tarball").is_some()
                || r.get("type").is_some()
        })
    {
        return Err(SOURCE);
    }
    if lock["importers"].as_object().is_some_and(|m| m.len() > 1) {
        return Err(WORKSPACE);
    }
    let root = lock.get("importers").map_or(&lock, |m| &m["."]);
    for field in FIELDS {
        if root[field].as_object().map_or(0, |m| m.len())
            != pkg[field].as_object().map_or(0, |m| m.len())
        {
            return Err(MISMATCH);
        }
        if let Some(entries) = pkg[field].as_object() {
            for (name, spec) in entries {
                let entry = &root[field][name];
                let version = entry["version"].as_str().ok_or(MISMATCH)?;
                let key = format!("{name}@{}", version.split('(').next().unwrap_or_default());
                if &entry["specifier"] != spec
                    || !(packages.contains_key(&key)
                        || packages.contains_key(&format!("/{name}@{version}"))
                        || packages.contains_key(&format!("/{key}")))
                {
                    return Err(MISMATCH);
                }
            }
        }
    }
    Ok("pnpm install --frozen-lockfile")
}

fn yarn_classic(raw: &str, pkg: &Value) -> Recovery {
    // Yarn 1 uses its own stanza format. Accept only pinned registry archives.
    let mut keys = BTreeSet::new();
    let mut fields = (false, false, false);
    for line in raw
        .lines()
        .map(str::trim_end)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        if !line.starts_with(' ') {
            if !keys.is_empty() && fields != (true, true, true) {
                return Err(SOURCE);
            }
            let key = line.strip_suffix(':').ok_or(SOURCE)?;
            keys.extend(key.split(", ").map(|s| s.trim_matches('"')));
            fields = (false, false, false);
        } else if let Some(v) = line.strip_prefix("  version ") {
            fields.0 = !v.trim_matches('"').is_empty();
        } else if let Some(v) = line.strip_prefix("  resolved ") {
            let url = v.trim_matches('"');
            fields.1 = url.starts_with("https://registry.yarnpkg.com/")
                || url.starts_with("https://registry.npmjs.org/");
        } else if let Some(v) = line.strip_prefix("  integrity ") {
            fields.2 = sha512(v.trim_matches('"'));
        }
    }
    if keys.is_empty() || fields != (true, true, true) {
        return Err(SOURCE);
    }
    for (name, spec) in direct(pkg) {
        if !keys.contains(format!("{name}@{}", spec.as_str().ok_or(MISMATCH)?).as_str()) {
            return Err(MISMATCH);
        }
    }
    Ok("yarn install --frozen-lockfile")
}

fn yarn_modern(raw: &str, dir: &Path, pkg: &Value) -> Recovery {
    let lock = yaml(raw).ok_or("Nelze načíst yarn.lock.")?;
    let entries = lock
        .as_object()
        .filter(|_| lock["__metadata"]["version"].is_number())
        .ok_or("Neznámý formát yarn.lock.")?;
    let config = read(&dir.join(".yarnrc.yml"))
        .and_then(|s| yaml(&s))
        .unwrap_or_default();
    if config["nodeLinker"] != "node-modules" {
        return Err("Není potvrzeno nodeLinker: node-modules. Yarn může používat Plug’n’Play.");
    }
    if config.as_object().is_some_and(|m| {
        m.keys()
            .any(|k| k.starts_with("npm") || k == "plugins" || k == "yarnPath")
    }) {
        return Err("Ověřte nastavení registru, pluginů a verze Yarn.");
    }
    let mut keys = BTreeSet::new();
    for (key, p) in entries {
        if key == "__metadata" {
            continue;
        }
        let resolution = p["resolution"].as_str().ok_or(SOURCE)?;
        if resolution.ends_with("@workspace:.") {
            continue;
        }
        if !resolution.contains("@npm:")
            || !p["checksum"].as_str().is_some_and(|s| {
                let digest = s.rsplit('/').next().unwrap_or("");
                digest.len() == 128 && digest.bytes().all(|b| b.is_ascii_hexdigit())
            })
        {
            return Err(SOURCE);
        }
        keys.extend(key.split(", "));
    }
    for (name, spec) in direct(pkg) {
        if !keys.contains(format!("{name}@npm:{}", spec.as_str().ok_or(MISMATCH)?).as_str()) {
            return Err(MISMATCH);
        }
    }
    Ok("yarn install --immutable")
}

fn analyze(
    project: &Path,
    base: &Path,
    pnpm_link: bool,
    issues: &mut Vec<&'static str>,
) -> (String, Recovery) {
    let owner = base.parent().unwrap_or(project);
    let pkg = object(&owner.join("package.json")).unwrap_or_default();
    // Never search above the detected project, nor open a path taken from a manifest.
    let dir = owner
        .ancestors()
        .take_while(|p| p.starts_with(project))
        .find(|d| {
            [
                "pnpm-lock.yaml",
                "pnpm-workspace.yaml",
                "yarn.lock",
                "package-lock.json",
                "bun.lock",
                "bun.lockb",
                "npm-shrinkwrap.json",
            ]
            .iter()
            .any(|name| present(d, name))
        })
        .unwrap_or(owner);
    let declared = pkg["packageManager"].as_str().unwrap_or("");
    let mut managers = vec![];
    let has = |names: &[&str]| names.iter().any(|name| present(dir, name));
    let pnpm = has(&["pnpm-lock.yaml", "pnpm-workspace.yaml"])
        || pnpm_link
        || declared.starts_with("pnpm@")
        || present(base, ".pnpm")
        || present(base, ".modules.yaml");
    let classic = present(base, ".yarn-integrity");
    let modern = present(base, ".yarn-state.yml");
    let yarn = has(&["yarn.lock", ".yarnrc.yml", ".yarnrc", ".pnp.cjs", ".pnp.js"])
        || declared.starts_with("yarn@")
        || classic
        || modern;
    if pnpm {
        managers.push("pnpm");
    }
    if yarn {
        managers.push("Yarn");
    }
    if has(&["package-lock.json", "npm-shrinkwrap.json"])
        || declared.starts_with("npm@")
        || present(base, ".package-lock.json")
    {
        managers.push("npm");
    }
    if has(&["bun.lock", "bun.lockb"]) || declared.starts_with("bun@") {
        managers.push("Bun");
    }
    if !declared.is_empty()
        && !["pnpm@", "yarn@", "npm@", "bun@"]
            .iter()
            .any(|m| declared.starts_with(m))
    {
        managers.push("jiný správce");
    }
    if managers.is_empty() {
        return (
            "Neznámý správce".into(),
            Err("Chybí jednoznačný zámek nebo značka správce balíčků."),
        );
    }
    let mut label = managers.join(" + ");
    if managers.len() > 1 {
        issues.push("Jsou tu stopy různých správců.");
        if present(base, ".package-lock.json") && has(&["pnpm-lock.yaml"]) {
            issues.push("Vedle pnpm-lock.yaml je tu skrytý zámek npm.");
        }
        return (
            label,
            Err("Nejdřív sjednoťte správce a ověřte správný zámek."),
        );
    }
    if pnpm || yarn {
        issues.push(
            "Chybí ověření jednotlivých souborů proti archivům. Místní úpravy nelze vyloučit.",
        );
    }
    if present(base, ".cache") {
        issues.push("Složka obsahuje také .cache.");
    }
    if present(base, ".vite") {
        issues.push("Složka obsahuje také .vite.");
    }
    if !pkg.is_object() {
        return (label, Err("Chybí čitelný package.json."));
    }
    if dir != owner {
        issues.push("Zámek je v nadřazené složce.");
        return (
            label,
            Err("Ověřte příslušnost k workspace a instalaci z jeho kořene."),
        );
    }
    if ["install", "postinstall", "preinstall", "prepare"]
        .iter()
        .any(|s| pkg["scripts"].get(*s).is_some())
    {
        issues.push("Projekt obsahuje instalační skripty.");
    }
    let mut recovery = match managers[0] {
        "pnpm" => pnpm_restore(dir, &pkg, issues),
        "npm" => npm_restore(dir, base, &pkg, issues),
        "Yarn" => match read(&dir.join("yarn.lock")) {
            None => Err("Chybí čitelný yarn.lock."),
            Some(raw) => {
                let v1 = raw.lines().any(|l| l.trim() == "# yarn lockfile v1");
                if (v1 && modern)
                    || (!v1 && classic)
                    || (declared.starts_with("yarn@") && declared.starts_with("yarn@1.") != v1)
                {
                    Err("Značky verzí Yarn a yarn.lock si odporují.")
                } else if v1 {
                    label = "Yarn Classic".into();
                    if !classic {
                        issues.push("Chybí značka .yarn-integrity.");
                    }
                    yarn_classic(&raw, &pkg)
                } else {
                    label = "Yarn Modern".into();
                    if !modern {
                        issues.push("Chybí značka .yarn-state.yml.");
                    }
                    yarn_modern(&raw, dir, &pkg)
                }
            }
        },
        _ => Err("Nepodporovaný správce."),
    };
    if pkg.get("workspaces").is_some() || has(&["pnpm-workspace.yaml"]) {
        issues.push("Projekt používá workspace.");
        if recovery.is_ok() || recovery == Err(WORKSPACE) {
            recovery = Err(WORKSPACE);
        }
    } else if has(&[
        "patches",
        ".pnpmfile.cjs",
        ".npmrc",
        ".yarnrc",
        ".pnp.cjs",
        ".pnp.js",
        "npm-shrinkwrap.json",
    ]) || pkg["pnpm"].get("patchedDependencies").is_some()
    {
        recovery = Err("Nejprve ověřte místní konfiguraci, zdroje a případné záplaty.");
    } else if recovery.is_err() {
        return (label, recovery);
    } else if direct(&pkg).next().is_none() {
        recovery = Err("Chybí přímé závislosti pro srovnání se zámkem.");
    } else if direct(&pkg).any(|(_, v)| {
        !v.as_str()
            .is_some_and(|s| !s.is_empty() && !s.contains([':', '/', '\\']))
    }) {
        recovery = Err(SOURCE);
    }
    (label, recovery)
}

impl Guards {
    pub(in crate::scan) fn module_advice(
        &mut self,
        project: &Path,
        base: &Path,
        stats: &ModuleStats,
        approved: bool,
    ) -> String {
        let mut issues = vec![];
        let (manager, recovery) = analyze(project, base, stats.pnpm_link, &mut issues);
        let decision = if approved {
            "Obsah odpovídá místním archivům npm. Před vysypáním Koše vyzkoušejte obnovu.".into()
        } else {
            if stats.recent {
                issues.push("Změna během posledních sedmi dnů.");
            }
            if stats.pnpm_link {
                issues.push("Odkazy do .pnpm nelze ověřit pravidlem npm.");
            } else if stats.outside_bin {
                issues.push("Neověřené odkazy mimo .bin.");
            }
            if stats.shared {
                issues.push("Pevné odkazy sdílejí data. Velikost není odhad úspory.");
            }
            if stats.incomplete {
                issues.push("Část obsahu nebylo možné zkontrolovat.");
            }
            match self.untracked(base) {
                Some(false) => issues.push("Git sleduje obsah složky."),
                None => issues.push("Nelze ověřit index Gitu."),
                _ => (),
            }
            match self.idle(base, Output::Npm) {
                Some(false) => issues.push("Zjištěno možné použití běžícím procesem."),
                None => issues.push("Nelze ověřit běžící procesy."),
                _ => (),
            }
            if issues.is_empty() {
                issues.push("Nebyla prokázána shoda celé instalace s místními archivy a zámky.");
            }
            format!("Ponechat. {}", issues.join(" "))
        };
        let restore = match recovery {
            Ok(command) => format!("Podmíněně přes síť. Zámek obsahuje kontrolní součty. V samostatné kopii s prázdnou cache vyzkoušejte {command}. Stažení ani sestavení nebylo ověřeno."),
            Err(reason) => format!("Nepotvrzeno. {reason}"),
        };
        format!("{manager} · {decision}\nBez místní cache · {restore}")
    }
}
