use super::*;

fn release(v: &str) -> bool {
    v.split('.').count() == 3 && numeric(v)
}

fn absent(p: &Path) -> bool {
    matches!(p.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

fn file(p: &Path) -> bool {
    local(p) && p.is_file()
}

fn on_path(p: &Path) -> bool {
    let Ok(real) = p.canonicalize() else {
        return true;
    };
    env::var_os("PATH").is_some_and(|paths| {
        env::split_paths(&paths).any(|dir| {
            dir.is_absolute()
                && (dir.starts_with(p) || dir.canonicalize().is_ok_and(|d| d.starts_with(&real)))
        })
    })
}

fn compatible(key: &str, expected: &Path) -> bool {
    env::var_os(key).is_none_or(|v| Path::new(&v) == expected)
}

fn points_elsewhere(link: &Path, path: &Path) -> bool {
    absent(link)
        || link
            .canonicalize()
            .is_ok_and(|dest| path.canonicalize().is_ok_and(|p| !dest.starts_with(p)))
}

fn other(value: &str, v: &str) -> bool {
    let spec = value.trim().trim_start_matches('v');
    numeric(spec) && v != spec && !v.starts_with(&format!("{spec}."))
}

fn python_unused(root: &Path, path: &Path, v: &str) -> Option<()> {
    let global = root.join("version");
    let excludes = |s: &str| s == "system" || other(s, v);
    if !compatible("PYENV_ROOT", root)
        || !absent(&path.join("envs"))
        || env::var("PYENV_VERSION").is_ok_and(|s| !s.split([':', ';']).all(excludes))
        || (!absent(&global) && !small_text(&global)?.split_whitespace().all(excludes))
    {
        return None;
    }
    // A pyenv-virtualenv alias can refer to a directory inside this interpreter.
    for entry in fs::read_dir(path.parent()?).ok()? {
        let entry = entry.ok()?;
        if scan::linked(&entry.metadata().ok()?) && !points_elsewhere(&entry.path(), path) {
            return None;
        }
    }
    Some(())
}

fn node_unused(root: &Path, path: &Path, v: &str) -> Option<()> {
    if cfg!(windows) {
        let link = PathBuf::from(env::var_os("NVM_SYMLINK")?);
        if Path::new(&env::var_os("NVM_HOME")?) != root
            || !link.is_absolute()
            || absent(&link)
            || !points_elsewhere(&link, path)
            || !file(&root.join("nvm.exe"))
        {
            return None;
        }
    } else {
        if !compatible("NVM_DIR", root) || !points_elsewhere(&root.join("current"), path) {
            return None;
        }
        let aliases = root.join("alias");
        if !absent(&aliases) {
            for item in fs::read_dir(aliases).ok()? {
                let alias = item.ok()?;
                if alias.file_name() == "lts" && alias.file_type().ok()?.is_dir() {
                    continue;
                }
                let value = small_text(&alias.path())?;
                if !matches!(value.trim(), "node" | "system") && !other(&value, v) {
                    return None;
                }
            }
        }
    }
    Some(())
}

// Only separately installed per-user versions. Never move machine-wide hosts or their runtimes.
fn installed(path: &Path, family: &str, v: &str) -> bool {
    if family != "Node.js" && path.file_name().and_then(|n| n.to_str()) != Some(v) {
        return false;
    }
    let exe = |name: &str| file(&path.join(format!("{name}{}", env::consts::EXE_SUFFIX)));
    release(v)
        && local(path)
        && match family {
            "Node.js" => {
                path.file_name()
                    .is_some_and(|n| n.to_str() == Some(&format!("v{v}")))
                    && exe(if cfg!(windows) { "node" } else { "bin/node" })
            }
            "Python" => {
                if cfg!(windows) {
                    exe("python") && file(&path.join("Lib/os.py"))
                } else {
                    let minor = v.rsplit_once('.').unwrap().0;
                    exe(&format!("bin/python{minor}"))
                        && file(&path.join(format!("lib/python{minor}/os.py")))
                }
            }
            "Flutter" => {
                file(&path.join(if cfg!(windows) {
                    "bin/flutter.bat"
                } else {
                    "bin/flutter"
                })) && flutter_version(path).as_deref() == Some(v)
            }
            ".NET" => {
                file(&path.join("dotnet.dll"))
                    && file(&path.join("MSBuild.dll"))
                    && file(&path.join("Sdks/Microsoft.NET.Sdk/Sdk/Sdk.props"))
            }
            _ => false,
        }
}

fn rust_release(dir: &Path) -> Option<Vec<u32>> {
    let id = dir.file_name()?.to_str()?;
    let (channel, host) = id.split_once('-')?;
    if host != rust_host()
        || !file(&dir.join(format!("bin/rustc{}", env::consts::EXE_SUFFIX)))
        || !file(&dir.join("lib/rustlib/multirust-config.toml"))
    {
        return None;
    }
    if release(channel) {
        return Some(numbers(channel));
    }
    if channel != "stable" {
        return None;
    }
    let manifest = dir.join("lib/rustlib/multirust-channel-manifest.toml");
    if !file(&manifest) {
        return None;
    }
    let mut text = String::new();
    fs::File::open(manifest)
        .ok()?
        .take(4 * 1024 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    let version = text
        .split_once("[pkg.rustc]")?
        .1
        .trim_start()
        .strip_prefix("version = \"")?
        .split_whitespace()
        .next()?;
    release(version).then(|| numbers(version))
}

fn rust_host() -> String {
    format!(
        "{}-{}",
        env::consts::ARCH,
        if cfg!(windows) {
            "pc-windows-msvc"
        } else {
            "apple-darwin"
        }
    )
}

pub(in crate::inventory) fn newer_rust(path: &Path) -> bool {
    let Some((v, host)) = path
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.split_once('-'))
    else {
        return false;
    };
    release(v)
        && host == rust_host()
        && path.parent().is_some_and(|p| {
            fs::read_dir(p)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| rust_release(&e.path()))
                .any(|other| other > numbers(v))
        })
}

pub(super) fn rustup(home: &Path, path: &Path, stamp: &mut Stamp) -> Option<Command> {
    let root = home.join(".rustup");
    let cargo = home.join(".cargo");
    let exe = cargo.join(format!("bin/rustup{}", env::consts::EXE_SUFFIX));
    let id = path.file_name()?.to_str()?;
    let version = id.split_once('-')?.0;
    let settings = root.join("settings.toml");
    if path.parent()? != root.join("toolchains")
        || !file(&exe)
        || !file(&settings)
        || !compatible("RUSTUP_HOME", &root)
        || !compatible("CARGO_HOME", &cargo)
        || !newer_rust(path)
        || rust_release(path).is_none()
        || on_path(path)
        || env::var("RUSTUP_TOOLCHAIN").is_ok_and(|s| s != "stable" && !other(&s, version))
    {
        return None;
    }
    let config = small_text(&settings)?;
    if !config
        .lines()
        .any(|l| l.trim_start().starts_with("default_toolchain = "))
        || config.contains(version)
        || config.contains(&format!("\"{}\"", version.rsplit_once('.')?.0))
    {
        return None;
    }
    for p in [&settings, &exe] {
        stamp.record(p, &p.symlink_metadata().ok()?);
    }
    let mut cmd = Command::new(exe);
    cmd.current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("RUSTUP_HOME", root)
        .env("CARGO_HOME", cargo);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        for var in ["SystemRoot", "TEMP", "TMP", "LOCALAPPDATA", "APPDATA"] {
            cmd.env(var, env::var_os(var)?);
        }
    }
    cmd.args(["toolchain", "uninstall", id]);
    Some(cmd)
}

pub(super) fn portable(path: &Path, home: &Path) -> Option<String> {
    let (family, version) = sdk_version(path)?;
    let dir = path.parent()?;
    let relative = dir.strip_prefix(home).ok()?;
    if !installed(path, family, &version) || on_path(path) {
        return None;
    }
    let root = dir.parent()?;
    match family {
        "Flutter"
            if relative == Path::new("fvm/versions") || relative == Path::new(".fvm/versions") =>
        {
            if !compatible("FVM_CACHE_PATH", root)
                || !compatible("FVM_HOME", root)
                || !points_elsewhere(&root.join("default"), path)
                || !points_elsewhere(&root.join("current"), path)
                || ["stable", "beta", "master", "dev"]
                    .iter()
                    .any(|alias| !points_elsewhere(&dir.join(alias), path))
                || !absent(&path.join(".git/worktrees"))
            {
                return None;
            }
        }
        "Node.js" if !cfg!(windows) && relative == Path::new(".nvm/versions/node") => {
            node_unused(root.parent()?, path, &version)?
        }
        "Node.js"
            if cfg!(windows)
                && (relative == Path::new("AppData/Local/nvm")
                    || relative == Path::new("AppData/Roaming/nvm")) =>
        {
            node_unused(dir, path, &version)?
        }
        "Python"
            if relative
                == Path::new(if cfg!(windows) {
                    ".pyenv/pyenv-win/versions"
                } else {
                    ".pyenv/versions"
                }) =>
        {
            python_unused(root, path, &version)?
        }
        ".NET"
            if relative
                == Path::new(if cfg!(windows) {
                    "AppData/Local/Microsoft/dotnet/sdk"
                } else {
                    ".dotnet/sdk"
                }) =>
        {
            if !file(&root.join(format!("dotnet{}", env::consts::EXE_SUFFIX)))
                || !compatible("DOTNET_ROOT", root)
            {
                return None;
            }
        }
        _ => return None,
    }
    for key in [
        "FLUTTER_ROOT",
        "NVM_BIN",
        "VIRTUAL_ENV",
        "MSBuildSDKsPath",
        "DOTNET_MSBUILD_SDK_RESOLVER_SDKS_DIR",
    ] {
        if env::var_os(key).is_some_and(|p| !points_elsewhere(Path::new(&p), path)) {
            return None;
        }
    }
    let newer = fs::read_dir(dir).ok()?.flatten().any(|e| {
        let p = e.path();
        sdk_version(&p).is_some_and(|(f, v)| {
            f == family && numbers(&v) > numbers(&version) && installed(&p, f, &v)
        })
    });
    newer.then(|| format!("{family}@{version}"))
}

#[cfg(target_os = "macos")]
pub(super) fn formula(path: &Path) -> Option<(&Path, &str)> {
    let name = path.file_name()?.to_str()?;
    let cellar = path.parent()?;
    let prefix = cellar.parent()?;
    if !matches!(
        cellar.to_str()?,
        "/opt/homebrew/Cellar" | "/usr/local/Cellar"
    ) || !local(path)
    {
        return None;
    }
    let (base, version) = name.split_once('@')?;
    let bin = match base {
        "node" => "node",
        "python" => "python3",
        _ => return None,
    };
    if !numeric(version) {
        return None;
    }
    if on_path(path) || !points_elsewhere(&prefix.join("bin").join(bin), path) {
        return None;
    }
    Some((prefix, name))
}

#[cfg(target_os = "macos")]
pub(in crate::inventory) fn add_formulas(panel: &mut Panel, brew: &[Panel], refs: &References) {
    let mut versions = vec![];
    for row in brew.iter().flat_map(|p| &p.rows) {
        let Some(path) = row.path.as_deref() else {
            continue;
        };
        let family = match path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.split('@').next())
        {
            Some("node") => "Node.js",
            Some("python") => "Python",
            _ => continue,
        };
        let Some(entries) = fs::read_dir(path).ok() else {
            continue;
        };
        let mut dirs = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
        let Some(dir) = dirs.next() else { continue };
        if dirs.next().is_some() {
            continue;
        }
        let version = dir.file_name().to_string_lossy().into_owned();
        let v = version.split('_').next().unwrap();
        if release(v) && file(&dir.path().join("INSTALL_RECEIPT.json")) {
            versions.push((row, path, family, v.to_owned()));
        }
    }
    for (row, path, family, v) in &versions {
        let newer = versions.iter().any(|(_, other, f, w)| {
            f == family && other.parent() == path.parent() && numbers(w) > numbers(v)
        });
        let (status, reason) = if !newer || formula(path).is_none() {
            (KEEP, "Nejnovější, výchozí nebo aktivní verze Homebrew.")
        } else if row.status != REVIEW {
            (row.status, row.reason.as_str())
        } else if refs.unreadable
            || refs.dynamic.contains(family)
            || refs.used(family, v)
            || row.brew.as_ref().is_none_or(|b| b.choice.is_none())
        {
            (
                UNKNOWN,
                "Nelze vyloučit použití v projektu nebo ověřit samostatnou odinstalaci Homebrew.",
            )
        } else {
            (
                REVIEW,
                "Odebrat pouze tuto formuli Homebrew. Závislosti zůstanou nainstalované.",
            )
        };
        panel.rows.push(Entry {
            name: format!("{family} {v} · Homebrew"),
            path: Some(path.to_path_buf()),
            bytes: row.bytes,
            status,
            reason: reason.into(),
            unique: None,
            brew: None,
            docker_id: None,
            sdk: None,
        });
    }
}
