use super::*;
use crate::scan::{self, Report, Stamp};
use serde_json::{json, Value};
use std::{
    env,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};

mod versions;
#[cfg(target_os = "macos")]
pub(super) use versions::add_formulas;
pub(super) use versions::newer_rust;

pub(crate) type Recycle = extern "C" fn(*const std::ffi::c_char) -> i32;
enum Action {
    Manager(Command),
    Trash(std::ffi::CString),
}

static NEXT: AtomicU64 = AtomicU64::new(1);
const INVALID: &str = "Neplatný výběr SDK a simulátorů.";
const CHANGED: &str =
    "Změnily se položky SDK, jejich použití nebo stav zařízení. Spusťte nový sken.";

#[derive(Serialize)]
pub(crate) struct Choice {
    sdk_id: u64,
    #[serde(skip)]
    target: Target,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
enum Kind {
    Sdk,
    Trash,
    Rust,
    #[cfg(target_os = "macos")]
    Formula,
    Avd,
    #[cfg(target_os = "macos")]
    Apple,
}

#[derive(Clone, PartialEq, Serialize)]
struct Target {
    kind: Kind,
    id: String,
    name: String,
    path: PathBuf,
    bytes: u64,
    #[serde(skip)]
    stamp: Stamp,
}

#[derive(Serialize, PartialEq)]
pub(crate) struct Plan {
    items: Vec<Target>,
    sdk_count: usize,
    estimated_bytes: u64,
    trash_bytes: u64,
}

fn local(path: &Path) -> bool {
    path.is_absolute()
        && path
            .ancestors()
            .all(|p| p.symlink_metadata().is_ok_and(|m| !scan::linked(&m)))
}

fn android_root(home: &Path) -> PathBuf {
    home.join(if cfg!(windows) {
        "AppData/Local/Android/Sdk"
    } else {
        "Library/Android/sdk"
    })
}

fn numeric(v: &str) -> bool {
    v.split('.')
        .all(|s| !s.is_empty() && s.parse::<u32>().is_ok() && s.bytes().all(|b| b.is_ascii_digit()))
}

// Match the installed package to the exact directory, never an ID supplied by the UI.
fn package(path: &Path, root: &Path) -> Option<String> {
    let family = path.parent()?;
    if family.parent()? != root {
        return None;
    }
    let group = family.file_name()?.to_str()?;
    let version = path.file_name()?.to_str()?;
    let number = match group {
        "platforms" | "sources" => version.strip_prefix("android-")?,
        "build-tools" | "ndk" | "cmake" => version,
        _ => return None,
    };
    if !numeric(number) || !local(path) {
        return None;
    }
    let id = format!("{group};{version}");
    let xml = small_text(&path.join("package.xml"))?;
    let tag = xml.split_once("<localPackage ")?.1.split_once('>')?.0;
    tag.split_whitespace()
        .any(|v| v == format!("path=\"{id}\""))
        .then_some(id)
}

fn avd_id(path: &Path, home: &Path) -> Option<String> {
    if path.parent()? != home.join(".android/avd") || path.extension()? != "avd" {
        return None;
    }
    let id = path.file_stem()?.to_str()?;
    if !id.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || !local(path)
    {
        return None;
    }
    let ini = small_text(&path.with_extension("ini"))?;
    let mut found = false;
    for (key, value) in ini.lines().filter_map(|line| line.split_once('=')) {
        let value = value.trim().replace('\\', "/");
        match key.trim() {
            "path" if !found && Path::new(&value) == path => found = true,
            "path.rel" if value == format!("avd/{id}.avd") => (),
            "path" | "path.rel" => return None,
            _ => (),
        }
    }
    let config = small_text(&path.join("config.ini"))?;
    let mut ids = config
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(key, _)| key.trim() == "AvdId");
    (found && ids.next()?.1.trim() == id && ids.next().is_none()).then(|| id.to_owned())
}

#[cfg(target_os = "macos")]
fn device_id(path: &Path, home: &Path) -> Option<String> {
    if path.parent()? != home.join("Library/Developer/CoreSimulator/Devices") {
        return None;
    }
    let id = path.file_name()?.to_str()?;
    (id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        }))
    .then(|| id.to_owned())
}

fn android_manager(home: &Path, avd: bool, stamp: &mut Stamp) -> Option<Command> {
    let root = android_root(home);
    let tools = root.join("cmdline-tools/latest");
    #[cfg(windows)]
    let java =
        PathBuf::from(env::var_os("ProgramFiles")?).join("Android/Android Studio/jbr/bin/java.exe");
    #[cfg(not(windows))]
    let java =
        PathBuf::from("/Applications/Android Studio.app/Contents/jbr/Contents/Home/bin/java");
    let (jar, property, class) = if avd {
        ("avdmanager", "sdkmanager", "AvdManagerCli")
    } else {
        ("sdkmanager", "sdklib", "sdkmanager.SdkManagerCli")
    };
    let classpath = tools.join(format!("lib/{jar}-classpath.jar"));
    for p in [&java, &classpath] {
        if !local(p) || !p.is_file() {
            return None;
        }
        stamp.record(p, &p.symlink_metadata().ok()?);
    }
    // Same entry points as Android's launchers. Avoid shell/batch expansion of paths and IDs.
    env::join_paths([&classpath]).ok()?;
    let android = home.join(".android");
    let avds = android.join("avd");
    for (key, expected) in [
        ("ANDROID_HOME", root.as_path()),
        ("ANDROID_SDK_ROOT", &root),
        ("ANDROID_AVD_HOME", &avds),
        ("ANDROID_USER_HOME", &android),
        ("ANDROID_EMULATOR_HOME", &android),
        ("ANDROID_SDK_HOME", home),
    ] {
        if env::var_os(key).is_some_and(|v| Path::new(&v) != expected) {
            return None;
        }
    }
    let mut cmd = Command::new(java);
    cmd.current_dir(&tools)
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ANDROID_HOME", &root)
        .env("ANDROID_AVD_HOME", avds)
        .arg(format!(
            "-Dcom.android.{property}.toolsdir={}",
            tools.to_str()?
        ))
        .arg("-classpath")
        .arg(classpath)
        .arg(format!("com.android.sdklib.tool.{class}"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        for key in ["SystemRoot", "TEMP", "TMP", "LOCALAPPDATA", "APPDATA"] {
            cmd.env(key, env::var_os(key)?);
        }
    }
    Some(cmd)
}

fn snapshot(path: &Path, kind: Kind, bytes: u64) -> Option<Stamp> {
    if !local(path) {
        return None;
    }
    let root = path.symlink_metadata().ok()?;
    let mut stamp = Stamp::default();
    let mut dirs = vec![path.to_owned()];
    stamp.record(path, &root);
    while let Some(dir) = dirs.pop() {
        if scan::CANCEL.load(Relaxed) {
            return None;
        }
        for child in fs::read_dir(dir).ok()? {
            let child = child.ok()?;
            let m = child.metadata().ok()?;
            let p = child.path();
            #[cfg(target_os = "macos")]
            if matches!(kind, Kind::Apple | Kind::Trash | Kind::Formula | Kind::Rust)
                && m.is_symlink()
            {
                // A whole directory is moved as one item. Record links without following them.
                stamp.record(&p, &m);
                continue;
            }
            if scan::linked(&m) || !scan::same_disk(&m, &root) || !(m.is_dir() || m.is_file()) {
                return None;
            }
            if kind == Kind::Avd
                && (!old(&p)
                    || (p.extension().is_some_and(|e| e == "lock")
                        && (!m.is_file() || m.len() != 0)))
            {
                return None;
            }
            stamp.record(&p, &m);
            if m.is_dir() {
                dirs.push(p);
            }
        }
    }
    if !stamp.matches_size(bytes) {
        return None;
    }
    if kind == Kind::Avd {
        let ini = path.with_extension("ini");
        stamp.record(&ini, &ini.symlink_metadata().ok()?);
    }
    Some(stamp)
}

// Check the manager's own registration as well as the scanned directory.
fn registered(home: &Path, target: &Target) -> Option<bool> {
    let avd = target.kind == Kind::Avd;
    let mut list = android_manager(home, avd, &mut Stamp::default())?;
    if avd {
        list.args(["list", "avd"]);
    } else {
        list.arg("--list_installed")
            .arg(format!("--sdk_root={}", android_root(home).to_str()?));
    }
    let result = list.stdin(Stdio::null()).output().ok()?;
    if !result.status.success() {
        return None;
    }
    let text = String::from_utf8(result.stdout).ok()?;
    if avd {
        let mut paths = text.split("Name:").skip(1).filter_map(|record| {
            let mut lines = record.lines();
            if lines.next()?.trim() != target.id {
                return None;
            }
            lines.find_map(|l| l.trim().strip_prefix("Path:").map(str::trim))
        });
        return Some(Path::new(paths.next()?) == target.path && paths.next().is_none());
    }
    let mut locations = text.lines().filter_map(|line| {
        let (name, rest) = line.split_once('|')?;
        if name.trim() != target.id {
            return None;
        }
        rest.rsplit_once('|').map(|(_, p)| p.trim())
    });
    Some(android_root(home).join(locations.next()?) == target.path && locations.next().is_none())
}

pub(crate) fn activity() -> Option<String> {
    #[cfg(target_os = "macos")]
    return probe(Path::new("/usr/sbin/lsof"), &["-nP", "-Fn"]);
    #[cfg(windows)]
    return probe(
        &PathBuf::from(env::var_os("SystemRoot")?).join("System32/tasklist.exe"),
        &["/FO", "CSV", "/NH"],
    );
    #[cfg(not(any(target_os = "macos", windows)))]
    None
}

fn idle(targets: &[Target]) -> bool {
    activity().is_some_and(|list| idle_in(&list, targets))
}

#[cfg(target_os = "macos")]
fn idle_in(list: &str, targets: &[Target]) -> bool {
    list.len() < 16 * 1024 * 1024
        && list.lines().any(|l| l.starts_with("n/"))
        && !list
            .lines()
            .filter_map(|l| l.strip_prefix('n'))
            .any(|p| targets.iter().any(|t| Path::new(p).starts_with(&t.path)))
}

#[cfg(windows)]
fn idle_in(s: &str, targets: &[Target]) -> bool {
    s.len() < 16 * 1024 * 1024
        && s.contains(".exe")
        && !s.lines().any(|l| {
            let exe = l.split('"').nth(1).unwrap_or("").to_ascii_lowercase();
            targets.iter().any(|t| match t.kind {
                Kind::Rust => matches!(
                    exe.as_str(),
                    "rustc.exe" | "cargo.exe" | "rust-analyzer.exe" | "rustup.exe"
                ),
                Kind::Trash if t.id.starts_with("Python@") => {
                    matches!(exe.as_str(), "python.exe" | "pythonw.exe" | "pyenv.exe")
                }
                Kind::Trash if t.id.starts_with("Node.js@") => {
                    matches!(exe.as_str(), "node.exe" | "nvm.exe")
                }
                Kind::Trash if t.id.starts_with("Flutter@") => {
                    matches!(exe.as_str(), "dart.exe" | "flutter_tester.exe" | "fvm.exe")
                }
                Kind::Trash => matches!(exe.as_str(), "dotnet.exe" | "msbuild.exe" | "devenv.exe"),
                _ => matches!(
                    exe.as_str(),
                    "aapt.exe"
                        | "aapt2.exe"
                        | "aidl.exe"
                        | "zipalign.exe"
                        | "clang.exe"
                        | "clang++.exe"
                        | "ninja.exe"
                        | "cmake.exe"
                        | "studio64.exe"
                ),
            })
        })
}

#[cfg(not(any(target_os = "macos", windows)))]
fn idle_in(_: &str, _: &[Target]) -> bool {
    false
}

impl Target {
    fn checked(row: &Entry) -> Option<Self> {
        let path = row.path.as_deref()?;
        let bytes = row.bytes.filter(|size| *size > 0)?;
        let home = env::home_dir()?;
        let root = android_root(&home);
        let (kind, id) = if path.starts_with(&root) {
            let id = package(path, &root)?;
            let version =
                |s: &str| numbers(s.split_once(';').unwrap().1.trim_start_matches("android-"));
            let newer = fs::read_dir(path.parent()?)
                .ok()?
                .flatten()
                .filter_map(|e| package(&e.path(), &root))
                .any(|other| version(&other) > version(&id));
            if !newer {
                return None;
            }
            (Kind::Sdk, id)
        } else if path.starts_with(home.join(".android/avd")) {
            (Kind::Avd, avd_id(path, &home)?)
        } else if path.parent()? == home.join(".rustup/toolchains") {
            (Kind::Rust, path.file_name()?.to_str()?.into())
        } else if let Some(id) = versions::portable(path, &home) {
            (Kind::Trash, id)
        } else {
            #[cfg(target_os = "macos")]
            if let Some((_, name)) = versions::formula(path) {
                (Kind::Formula, name.into())
            } else {
                (Kind::Apple, device_id(path, &home)?)
            }
            #[cfg(not(target_os = "macos"))]
            return None;
        };
        let mut stamp = snapshot(path, kind, bytes)?;
        if matches!(kind, Kind::Avd | Kind::Sdk) {
            android_manager(&home, kind == Kind::Avd, &mut stamp)?;
        } else if kind == Kind::Rust {
            versions::rustup(&home, path, &mut stamp)?;
        }
        Some(Self {
            kind,
            id,
            name: row.name.clone(),
            path: path.into(),
            bytes,
            stamp,
        })
    }

    fn removal(&self, _items: &[Piece]) -> Option<Action> {
        let home = env::home_dir()?;
        if matches!(self.kind, Kind::Avd | Kind::Sdk) && !registered(&home, self)? {
            return None;
        }
        let mut stamp = snapshot(&self.path, self.kind, self.bytes)?;
        let mut cmd = match self.kind {
            Kind::Trash => {
                if stamp != self.stamp || versions::portable(&self.path, &home)? != self.id {
                    return None;
                }
                return Some(Action::Trash(
                    std::ffi::CString::new(self.path.to_str()?).ok()?,
                ));
            }
            Kind::Rust => versions::rustup(&home, &self.path, &mut stamp)?,
            #[cfg(target_os = "macos")]
            Kind::Formula => {
                let (prefix, name) = versions::formula(&self.path)?;
                if name != self.id
                    || !matches!(prefix.join("var/homebrew/pinned").join(name).symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
                {
                    return None;
                }
                let mut cmd = brew::removal::manager(prefix).ok()?;
                cmd.args(["uninstall", "--formula", name]);
                cmd
            }
            Kind::Sdk | Kind::Avd => {
                let mut cmd = android_manager(&home, self.kind == Kind::Avd, &mut stamp)?;
                if self.kind == Kind::Avd {
                    if emulator_running() != Some(false) || avd_id(&self.path, &home)? != self.id {
                        return None;
                    }
                    cmd.args(["delete", "avd", "-n", &self.id]);
                } else {
                    let root = android_root(&home);
                    if package(&self.path, &root)? != self.id {
                        return None;
                    }
                    cmd.args(["--uninstall", &self.id])
                        .arg(format!("--sdk_root={}", root.to_str()?));
                }
                cmd
            }
            #[cfg(target_os = "macos")]
            Kind::Apple => {
                if device_id(&self.path, &home)? != self.id
                    || !apple::inspect(_items)[0].rows.iter().any(|r| {
                        r.path.as_ref() == Some(&self.path)
                            && r.name == self.name
                            && r.status == REVIEW
                    })
                {
                    return None;
                }
                let mut cmd = Command::new("/usr/bin/xcrun");
                cmd.args(["simctl", "delete", &self.id]);
                cmd
            }
        };
        if stamp != self.stamp {
            return None;
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(Action::Manager(cmd))
    }

    fn gone(&self) -> bool {
        let absent = |p: &Path| matches!(p.symlink_metadata(), Err(e) if e.kind()==std::io::ErrorKind::NotFound);
        absent(&self.path)
            && match self.kind {
                Kind::Sdk | Kind::Trash | Kind::Rust => true,
                #[cfg(target_os = "macos")]
                Kind::Formula => true,
                Kind::Avd => absent(&self.path.with_extension("ini")),
                #[cfg(target_os = "macos")]
                Kind::Apple => apple::listed(&self.id) == Some(false),
            }
    }
}

pub(super) fn offer(panel: &mut Panel) {
    let processes = std::cell::LazyCell::new(activity);
    for row in &mut panel.rows {
        if row.status != REVIEW {
            continue;
        }
        if let Some(target) = Target::checked(row) {
            let kind = target.kind;
            if matches!(kind, Kind::Rust | Kind::Trash)
                && !processes
                    .as_deref()
                    .is_some_and(|s| idle_in(s, std::slice::from_ref(&target)))
            {
                row.status = UNKNOWN;
                row.reason="Verze může být právě používaná nebo nelze ověřit procesy. Zavřete nástroje a zopakujte sken.".into();
                continue;
            }
            row.sdk = Some(Choice {
                sdk_id: NEXT.fetch_add(1, Relaxed),
                target,
            });
            row.reason = match kind {
                Kind::Trash => "Samostatná verze bez nalezené vazby. Přesune se do Koše včetně balíčků nainstalovaných v této verzi.".into(),
                Kind::Rust => "Starší číselná verze bez nalezené vazby. Rustup ji trvale odinstaluje včetně jejích komponent.".into(),
                #[cfg(target_os="macos")]
                Kind::Formula => row.reason.clone(),
                Kind::Sdk => "Starší balíček Android SDK bez nalezené vazby. Ověřte i výchozí nastavení Gradlu a projekty mimo sken.".into(),
                Kind::Avd => "Emulátor neběží. Data se nezměnila alespoň 90 dní. Odebráním ztratíte aplikace, snímky i místní data.".into(),
                #[cfg(target_os="macos")]
                Kind::Apple => row.reason.clone(),
            };
        } else {
            if row
                .path
                .as_deref()
                .and_then(sdk_version)
                .is_some_and(|(f, _)| {
                    matches!(f, "Python" | "Flutter" | ".NET" | "Rust" | "Node.js")
                })
            {
                row.status = UNKNOWN;
                row.reason="Pouze přehled. Nelze vyloučit výchozí verzi nebo ověřit umístění, správce a soubory instalace.".into();
                continue;
            }
            row.reason
                .push_str(" Pouze náhled. Nelze ověřit správce, verzi nebo bezpečnost odebrání.");
        }
    }
}

fn choices(report: &Report) -> impl Iterator<Item = &Choice> {
    report
        .development
        .inventory
        .iter()
        .flat_map(|p| &p.rows)
        .filter_map(|r| r.sdk.as_ref())
}

pub(crate) fn preview(report: &mut Report, ids: &[u64]) -> Result<Value, &'static str> {
    report.sdk_plan = None;
    if ids.is_empty() {
        return Ok(Value::Null);
    }
    let mut items: Vec<Target> = Vec::new();
    let mut estimated_bytes = 0u64;
    for id in ids {
        let t = &choices(report)
            .find(|c| c.sdk_id == *id)
            .ok_or(INVALID)?
            .target;
        if items.iter().any(|other| {
            t.path.starts_with(&other.path)
                || other.path.starts_with(&t.path)
                || (t.kind == other.kind && t.id == other.id)
        }) {
            return Err(INVALID);
        }
        estimated_bytes = estimated_bytes.checked_add(t.bytes).ok_or(INVALID)?;
        items.push(t.clone());
    }
    items.sort_by(|a, b| a.path.cmp(&b.path));
    let sdk_count = items
        .iter()
        .filter(|i| match i.kind {
            Kind::Avd => false,
            #[cfg(target_os = "macos")]
            Kind::Apple => false,
            _ => true,
        })
        .count();
    let trash_bytes = items
        .iter()
        .filter(|i| i.kind == Kind::Trash)
        .map(|i| i.bytes)
        .sum();
    let plan = Plan {
        items,
        sdk_count,
        estimated_bytes,
        trash_bytes,
    };
    let token = NEXT.fetch_add(1, Relaxed);
    let result = json!({"token":token,"plan":plan});
    report.sdk_plan = Some((token, plan));
    Ok(result)
}

impl Plan {
    pub(crate) fn execute(self, recycle: Option<Recycle>) -> Result<Value, &'static str> {
        let fresh = scan::scan(None).map_err(|_| CHANGED)?;
        if self.items.is_empty()
            || (self.trash_bytes > 0 && recycle.is_none())
            || !idle(&self.items)
            || !self
                .items
                .iter()
                .all(|t| choices(&fresh).any(|c| c.target == *t))
        {
            return Err(CHANGED);
        }
        let mut removed = 0;
        let mut verified = true;
        for t in &self.items {
            let Some(action) = t.removal(&fresh.development.items) else {
                verified = false;
                break;
            };
            if scan::CANCEL.load(Relaxed) || !idle(std::slice::from_ref(t)) {
                verified = false;
                break;
            }
            let ok = match action {
                Action::Manager(mut cmd) => cmd.status().is_ok_and(|status| status.success()),
                Action::Trash(path) => recycle.is_some_and(|send| send(path.as_ptr()) == 1),
            };
            if !t.gone() {
                verified = false;
                break;
            }
            removed += 1;
            if !ok {
                verified = false;
                break;
            }
        }
        Ok(
            json!({"success":verified && removed == self.items.len(), "removed":removed, "verified":verified}),
        )
    }
}
