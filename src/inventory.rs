use crate::development::Piece;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[cfg(target_os = "macos")]
mod apple;
#[cfg(target_os = "macos")]
pub(crate) mod brew;
#[cfg(not(target_os = "ios"))]
pub(crate) mod docker;
#[cfg(not(target_os = "ios"))]
pub(crate) mod sdk;
#[cfg(target_os = "macos")]
mod usage;

pub const KEEP: &str = "Ponechat";
pub const REVIEW: &str = "Prověřit";
pub const UNKNOWN: &str = "Nelze ověřit";
#[cfg(not(target_os = "ios"))]
pub const REBUILD: &str = "Obnovitelná cache";

#[derive(Serialize)]
pub struct Entry {
    pub name: String,
    pub path: Option<PathBuf>,
    pub bytes: Option<u64>,
    pub unique: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brew: Option<BrewLinks>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docker_id: Option<u64>,
    #[cfg(not(target_os = "ios"))]
    #[serde(flatten)]
    pub(crate) sdk: Option<sdk::Choice>,
    pub status: &'static str,
    pub reason: String,
}
#[derive(Serialize)]
pub struct BrewLinks {
    #[cfg(target_os = "macos")]
    #[serde(flatten)]
    pub(crate) choice: Option<brew::Choice>,
    pub requested: Option<bool>,
    pub dependencies: Vec<BrewDependency>,
    pub used_by: Vec<String>,
    pub projects: Vec<BrewProject>,
    pub estimated_bytes: Option<u64>,
}

#[derive(Clone, Serialize)]
pub struct BrewProject {
    pub project: PathBuf,
    pub source: PathBuf,
    pub evidence: &'static str,
}

#[derive(Serialize)]
pub struct BrewDependency {
    pub name: String,
    pub bytes: Option<u64>,
    pub direct: bool,
    pub exclusive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retained: Option<&'static str>,
}

#[derive(Serialize)]
pub struct Panel {
    pub owner: &'static str,
    pub title: &'static str,
    pub note: String,
    pub rows: Vec<Entry>,
    #[cfg(not(target_os = "ios"))]
    #[serde(skip)]
    pub(crate) docker: Option<docker::Inventory>,
}
impl Panel {
    fn new(owner: &'static str, title: &'static str, note: &str) -> Self {
        Self {
            owner,
            title,
            note: note.into(),
            rows: vec![],
            #[cfg(not(target_os = "ios"))]
            docker: None,
        }
    }
}

#[cfg(not(target_os = "ios"))]
pub(crate) fn probe(exe: &Path, args: &[&str]) -> Option<String> {
    probe_input(exe, args, None)
}

#[cfg(not(target_os = "ios"))]
fn probe_input(exe: &Path, args: &[&str], input: Option<&[u8]>) -> Option<String> {
    use std::time::Duration;
    use std::{
        process::{Command, Stdio},
        thread,
        time::Instant,
    };
    if crate::scan::CANCEL.load(std::sync::atomic::Ordering::Relaxed) || !exe.is_absolute() {
        return None;
    }
    let mut cmd = Command::new(exe);
    #[cfg(target_os = "macos")]
    if exe == Path::new("/usr/sbin/lsof") {
        // Without a UTF-8 locale lsof escapes non-ASCII bytes, hiding open SDK paths.
        cmd.env("LC_ALL", "en_US.UTF-8");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if input.is_some() {
        for key in [
            "DOCKER_HOST",
            "DOCKER_CONTEXT",
            "DOCKER_TLS_VERIFY",
            "DOCKER_CERT_PATH",
            "DOCKER_TLS",
        ] {
            cmd.env_remove(key);
        }
    }
    let mut child = cmd
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    if let Some(request) = input {
        use std::io::Write;
        // Keep stdin open through the reply. Closing it cancels Docker's dial-stdio request.
        if child.stdin.as_mut()?.write_all(request).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    }
    let output = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut result = String::new();
        output
            .take(16 * 1024 * 1024)
            .read_to_string(&mut result)
            .ok()?;
        Some(result)
    });
    let start = Instant::now();
    loop {
        if crate::scan::CANCEL.load(std::sync::atomic::Ordering::Relaxed)
            || start.elapsed() > Duration::from_secs(8)
        {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        match child.try_wait().ok()? {
            Some(status) if status.success() => return reader.join().ok()?,
            Some(_) => return None,
            None => thread::sleep(Duration::from_millis(40)),
        }
    }
}

pub fn sdk_part(p: &Path) -> bool {
    let Some(parent) = p.parent() else {
        return false;
    };
    let android = p.ancestors().nth(2).is_some_and(|sdk| {
        sdk.ends_with("Library/Android/sdk") || sdk.ends_with("AppData/Local/Android/Sdk")
    });
    (android
        && matches!(
            parent.file_name().and_then(|s| s.to_str()),
            Some("platforms" | "build-tools" | "ndk" | "cmake" | "sources" | "system-images")
        ))
        || parent.ends_with(".rustup/toolchains")
        || parent.ends_with("dotnet/sdk")
        || parent.ends_with(".dotnet/sdk")
        || parent.ends_with("fvm/versions")
        || parent.ends_with(".pyenv/pyenv-win/versions")
        || parent.ends_with("AppData/Local/nvm")
        || parent.ends_with("AppData/Roaming/nvm")
        || parent.ends_with(".nvm/versions/node")
        || parent.ends_with(".pyenv/versions")
        || parent.ends_with(".fvm/versions")
        || parent.ends_with("CoreSimulator/Devices")
        || (parent.ends_with(".android/avd") && p.extension().is_some_and(|ext| ext == "avd"))
}

fn small_text(p: &Path) -> Option<String> {
    let meta = p.symlink_metadata().ok()?;
    if !meta.is_file() || crate::scan::linked(&meta) || meta.len() > 512 * 1024 {
        return None;
    }
    let mut buf = String::new();
    fs::File::open(p)
        .ok()?
        .take(512 * 1024)
        .read_to_string(&mut buf)
        .ok()?;
    Some(buf)
}

#[derive(Default)]
pub struct References {
    #[cfg(target_os = "macos")]
    usage: usage::Uses,
    versions: BTreeSet<(&'static str, String)>,
    minimums: BTreeSet<(&'static str, Vec<u32>)>,
    dynamic: BTreeSet<&'static str>,
    unreadable: bool,
}

pub fn pin_file(name: &str) -> bool {
    matches!(
        name,
        ".node-version"
            | ".nvmrc"
            | ".python-version"
            | "rust-toolchain"
            | "rust-toolchain.toml"
            | ".fvmrc"
            | "global.json"
            | ".tool-versions"
    )
}

impl References {
    pub fn inaccessible_pin(&mut self, name: &str) {
        let family = match name {
            ".nvmrc" | ".node-version" | "package.json" => "Node.js",
            ".python-version" | "pyvenv.cfg" | "pyproject.toml" => "Python",
            ".fvmrc" | "fvm_config.json" => "Flutter",
            "global.json" => ".NET",
            "rust-toolchain" | "rust-toolchain.toml" => "Rust",
            ".tool-versions" => {
                self.unreadable = true;
                return;
            }
            _ => return,
        };
        self.dynamic.insert(family);
    }

    fn used(&self, family: &str, v: &str) -> bool {
        let current = numbers(v);
        self.minimums
            .iter()
            .any(|(f, min)| *f == family && &current >= min)
            || self.versions.iter().any(|(f, declared)| {
                *f == family
                    && (v == declared
                        || v.starts_with(&format!("{declared}-"))
                        || v.starts_with(&format!("{declared}."))
                        || (*f == ".NET"
                            && current.len() == 3
                            && numbers(declared).get(..2) == Some(&current[..2])))
            })
    }

    fn language(&mut self, name: &str, path: &Path) {
        let family = match name {
            "package.json" => "Node.js",
            "pyvenv.cfg" | "pyproject.toml" => "Python",
            "global.json" => ".NET",
            ".fvmrc" | "fvm_config.json" => "Flutter",
            ".tool-versions" => "",
            _ => return,
        };
        let Some(text) = small_text(path) else {
            if family.is_empty() {
                self.unreadable = true;
            } else {
                self.dynamic.insert(family);
            }
            return;
        };
        if name == ".tool-versions" {
            for line in text.lines() {
                let mut words = line.split_whitespace();
                let family = match words.next() {
                    Some("nodejs" | "node") => "Node.js",
                    Some("python") => "Python",
                    Some("rust") => "Rust",
                    Some("flutter") => "Flutter",
                    Some("dotnet" | "dotnet-core") => ".NET",
                    _ => continue,
                };
                for v in words.take_while(|w| !w.starts_with('#')) {
                    self.mark(family, v);
                }
            }
        } else if matches!(name, "pyvenv.cfg" | "pyproject.toml") {
            let mut found = false;
            for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
                if matches!(key.trim(), "version" | "version_info") && name == "pyvenv.cfg"
                    || matches!(key.trim(), "requires-python" | "python")
                        && name == "pyproject.toml"
                {
                    let value = value.trim().trim_matches(['\'', '"']);
                    let v = if name == "pyvenv.cfg" {
                        value.split('.').take(3).collect::<Vec<_>>().join(".")
                    } else {
                        value.trim_start_matches("==").to_owned()
                    };
                    self.mark(family, &v);
                    found = true;
                }
            }
            if name == "pyvenv.cfg" && !found {
                self.dynamic.insert(family);
            }
        } else {
            let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) else {
                self.dynamic.insert(family);
                return;
            };
            let mut pin = |v: &serde_json::Value| self.mark(family, v.as_str().unwrap_or(""));
            match name {
                "package.json" => {
                    for key in [
                        "/engines/node",
                        "/volta/node",
                        "/devEngines/runtime/version",
                    ] {
                        if let Some(v) = doc.pointer(key) {
                            pin(v);
                        }
                    }
                }
                "global.json" => {
                    pin(&doc["sdk"]["version"]);
                    if doc["sdk"]
                        .get("rollForward")
                        .is_some_and(|v| v != "disable")
                    {
                        self.dynamic.insert(family);
                    }
                }
                _ => {
                    pin(&doc[if name == ".fvmrc" {
                        "flutter"
                    } else {
                        "flutterSdkVersion"
                    }]);
                    if let Some(flavors) = doc.get("flavors") {
                        if let Some(map) = flavors.as_object() {
                            for version in map.values() {
                                pin(version);
                            }
                        } else {
                            self.dynamic.insert(family);
                        }
                    }
                }
            }
        }
    }

    pub fn observe(&mut self, name: &str, path: &Path, _project: Option<&Path>) {
        #[cfg(target_os = "macos")]
        self.usage.observe(name, path, _project);
        self.language(name, path);
        let direct = match name {
            ".node-version" | ".nvmrc" => Some("Node.js"),
            ".python-version" => Some("Python"),
            "rust-toolchain" => Some("Rust"),
            "build.gradle"
            | "build.gradle.kts"
            | "gradle.properties"
            | "libs.versions.toml"
            | "rust-toolchain.toml" => None,
            _ => return,
        };
        let Some(text) = small_text(path) else {
            self.unreadable = true;
            return;
        };
        if let Some(family) = direct {
            self.mark(family, text.trim());
            return;
        }
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with("//") || line.starts_with('#') {
                continue;
            }
            let line = line.strip_prefix("android.").unwrap_or(line);
            let key = line
                .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
                .next()
                .unwrap_or("");
            let family = match key {
                "compileSdk" | "compileSdkVersion" | "compile-sdk" | "compileSdkMinor"
                | "compileSdkPreview" => "Android",
                "buildToolsVersion" | "buildTools" | "build-tools" => "Build Tools",
                "ndkVersion" | "ndk" => "NDK",
                "cmakeVersion" => "CMake",
                "channel" if name == "rust-toolchain.toml" => "Rust",
                _ => continue,
            };
            let value = line[key.len()..]
                .trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '=' | '(' | '"' | '\'')
                })
                .split(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | ';' | ','))
                .next()
                .unwrap_or("");
            self.mark(family, value);
        }
    }

    fn mark(&mut self, family: &'static str, value: &str) {
        let mut value = value.trim();
        if matches!(family, "Node.js" | "Python") {
            if let Some(lower) = value.strip_prefix(">=") {
                let lower = lower.trim();
                let parts = numbers(lower);
                if !parts.is_empty() && parts.len() <= 3 && lower.split('.').count() == parts.len()
                {
                    self.minimums.insert((family, parts));
                    return;
                }
            }
            if let Some(rest) = value.strip_prefix(['^', '~']) {
                // Conservatively protect the whole major line.
                if rest.split('.').all(|c| c.parse::<u32>().is_ok()) {
                    value = rest.split('.').next().unwrap_or("");
                }
            }
            value = value.strip_suffix(".x").unwrap_or(value);
        }
        let v = value.trim_start_matches('v').trim_start_matches("android-");
        if (!v.is_empty()
            && v.split('.')
                .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())))
            || (family == "Rust" && matches!(v, "stable" | "beta" | "nightly"))
        {
            self.versions.insert((family, v.into()));
        } else {
            self.dynamic.insert(family);
        }
    }
}

fn flutter_version(path: &Path) -> Option<String> {
    let mut dir = path.to_owned();
    for part in ["bin", "cache"] {
        dir.push(part);
        let m = dir.symlink_metadata().ok()?;
        if !m.is_dir() || crate::scan::linked(&m) {
            return None;
        }
    }
    let text = small_text(&dir.join("flutter.version.json"))?;
    let json = serde_json::from_str::<serde_json::Value>(&text).ok()?;
    let v = json["frameworkVersion"].as_str()?;
    (v.starts_with(|c: char| c.is_ascii_digit()) && v.len() <= 64).then(|| v.to_owned())
}

fn sdk_version(path: &Path) -> Option<(&'static str, String)> {
    // A Homebrew cask can contain only installer metadata and a symlink to this SDK.
    if path.ends_with("flutter") && !path.ends_with("Caskroom/flutter") {
        let version = flutter_version(path);
        return Some((
            "Flutter",
            version.unwrap_or_else(|| "· verze nezjištěna".into()),
        ));
    }
    if !sdk_part(path) {
        return None;
    }
    let family = match path.parent()?.file_name()?.to_str()? {
        "platforms" => "Android",
        "ndk" => "NDK",
        "build-tools" => "Build Tools",
        "cmake" => "CMake",
        "system-images" => "Obraz Androidu",
        "sources" => "Zdroje Androidu",
        "toolchains" => "Rust",
        "sdk" => ".NET",
        "node" | "nvm" => "Node.js",
        "versions"
            if path.parent()?.ends_with(".pyenv/versions")
                || path.parent()?.ends_with("pyenv-win/versions") =>
        {
            "Python"
        }
        "versions" => "Flutter",
        _ => return None,
    };
    let v = path
        .file_name()?
        .to_str()?
        .trim_start_matches("android-")
        .trim_start_matches('v');
    Some((family, v.into()))
}

fn numbers(v: &str) -> Vec<u32> {
    v.split('.').map_while(|n| n.parse().ok()).collect()
}

fn old(path: &Path) -> bool {
    path.symlink_metadata()
        .ok()
        .filter(|m| !crate::scan::linked(m))
        .and_then(|m| m.modified().ok())
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|d| d.as_secs() >= 90 * 86400)
}

fn emulator_running() -> Option<bool> {
    #[cfg(target_os = "macos")]
    let names = probe(Path::new("/bin/ps"), &["-axo", "comm="])?;
    #[cfg(windows)]
    let names = probe(
        &PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/tasklist.exe"),
        &["/FO", "CSV", "/NH"],
    )?;
    #[cfg(any(target_os = "macos", windows))]
    return (!names.trim().is_empty()).then(|| {
        names.lines().any(|line| {
            let exe = line
                .trim()
                .trim_start_matches('"')
                .split('"')
                .next()
                .unwrap_or("");
            let name = exe.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
            name.starts_with("qemu-system-") || matches!(name.as_str(), "emulator" | "emulator.exe")
        })
    });
    #[cfg(not(any(target_os = "macos", windows)))]
    None
}

fn avd(item: &Piece, refs: &mut References, running: Option<bool>) -> Entry {
    let path = &item.path;
    let config = small_text(&path.join("config.ini"));
    let image = config.as_ref().and_then(|c| {
        c.lines().find_map(|line| {
            let (key, v) = line.split_once('=')?;
            if key.trim() != "image.sysdir.1" {
                return None;
            }
            v.split(['/', '\\'])
                .find_map(|s| s.strip_prefix("android-"))
        })
    });
    if let Some(api) = image {
        refs.mark("Obraz Androidu", api)
    } else {
        refs.dynamic.insert("Obraz Androidu");
    }
    let overlay = path.join("userdata-qemu.img.qcow2");
    let stale = old(path)
        && old(&path.join("userdata-qemu.img"))
        && (matches!(overlay.try_exists(), Ok(false)) || old(&overlay));
    let recent_lock = fs::read_dir(path).map_or(true, |mut entries| {
        entries.any(|e| {
            e.map_or(true, |f| {
                f.file_name().to_string_lossy().ends_with(".lock") && !old(&f.path())
            })
        })
    });
    let (status, reason) = if running == Some(true) {
        (
            KEEP,
            "Běží proces emulátoru nebo QEMU. Nelze vyloučit používání tohoto zařízení.",
        )
    } else if recent_lock || running.is_none() {
        (
            UNKNOWN,
            "Nedávný zámek nebo chybějící údaje o běhu. Stav ověřte v Device Manageru.",
        )
    } else if stale {
        (REVIEW,"Adresář a uživatelský disk se nezměnily alespoň 90 dní. Proces emulátoru nebyl nalezen. Před odebráním v Device Manageru zálohujte data aplikací.")
    } else {
        (
            KEEP,
            "Stáří 90 dní není doložené. Zařízení může obsahovat lokální data aplikací.",
        )
    };
    Entry {
        name: format!(
            "{} · Android {}",
            path.file_stem().unwrap_or_default().to_string_lossy(),
            image.unwrap_or("?")
        ),
        path: Some(path.clone()),
        bytes: Some(item.bytes),
        unique: None,
        brew: None,
        docker_id: None,
        #[cfg(not(target_os = "ios"))]
        sdk: None,
        status,
        reason: reason.into(),
    }
}

pub fn inspect(items: &[Piece], mut refs: References) -> Vec<Panel> {
    let mut panels = vec![];
    #[cfg(not(target_os = "ios"))]
    panels.extend(docker::inspect());
    let mut sdk=Panel::new("SDK","Verze SDK","Vyberte starší verze bez zjištěné vazby. Zkontrolujte i projekty mimo sken. U každé verze uvidíte způsob odebrání.");
    let mut emulators = Panel::new(
        "SDK",
        "Emulátory Androidu",
        "Po 90 dnech bez změn lze vybrat ověřená vypnutá zařízení. Odebrání smaže i jejich místní data.",
    );
    let mut versions = vec![];
    let running = std::cell::LazyCell::new(emulator_running);
    for item in items.iter().filter(|i| i.kind == "SDK") {
        if item.path.extension().is_some_and(|s| s == "avd") {
            emulators.rows.push(avd(item, &mut refs, *running));
        } else if let Some((family, version)) = sdk_version(&item.path) {
            versions.push((family, version, item));
        }
    }
    for (family, v, item) in &versions {
        let vnum = numbers(v);
        #[cfg(not(target_os = "ios"))]
        let newer_toolchain = *family == "Rust" && sdk::newer_rust(&item.path);
        #[cfg(target_os = "ios")]
        let newer_toolchain = false;
        let older = newer_toolchain
            || !vnum.is_empty()
                && versions.iter().any(|(f, other, candidate)| {
                    f == family
                        && item.path.parent() == candidate.path.parent()
                        && numbers(other) > vnum
                });
        let used = refs.used(family, v);
        let (status, reason) = if used {
            (
                KEEP,
                if *family == "Obraz Androidu" {
                    "Odpovídá konfiguraci emulátoru Androidu."
                } else {
                    "Verze odpovídá nalezené deklaraci projektu."
                },
            )
        } else if !older {
            (
                KEEP,
                "Nejnovější, jediná nebo neporovnatelná verze. Může být výchozí.",
            )
        } else if refs.unreadable || refs.dynamic.contains(family) {
            (
                UNKNOWN,
                "Starší verze. Část nastavení je dynamická nebo nečitelná, použití nelze vyloučit.",
            )
        } else {
            (REVIEW,"Starší verze bez nalezeného přímého odkazu. Nejdřív ověřte výchozí verzi i ostatní projekty ve správci SDK.")
        };
        sdk.rows.push(Entry {
            name: format!("{family} {v}"),
            path: Some(item.path.clone()),
            bytes: Some(item.bytes),
            unique: None,
            brew: None,
            docker_id: None,
            #[cfg(not(target_os = "ios"))]
            sdk: None,
            status,
            reason: reason.into(),
        });
    }
    if emulators.rows.is_empty() {
        emulators.note.push_str(" Žádné rozpoznané zařízení AVD.");
    }
    #[cfg(target_os = "macos")]
    let brew = {
        let brew = brew::inspect(items, std::mem::take(&mut refs.usage));
        sdk::add_formulas(&mut sdk, &brew, &refs);
        brew
    };
    if sdk.rows.is_empty() {
        sdk.note = "V dostupných složkách nebyla rozpoznána žádná verze SDK.".into();
    }
    panels.extend([sdk, emulators]);
    #[cfg(target_os = "macos")]
    panels.extend(apple::inspect(items));
    #[cfg(target_os = "macos")]
    panels.extend(brew);
    for panel in &mut panels {
        #[cfg(not(target_os = "ios"))]
        if panel.owner == "SDK" {
            sdk::offer(panel);
        }
        panel.rows.sort_by_key(|r| std::cmp::Reverse(r.bytes));
    }
    panels
}
