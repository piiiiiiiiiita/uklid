use std::path::Path;

pub const APPS: &str = "Programy";
pub const DEV: &str = "Vývoj";
pub const CACHE: &str = "Cache";
pub const DOWNLOADS: &str = "Stažené";
pub const OTHER: &str = "Ostatní";

pub fn file_kind(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" | "doc" | "docx" | "dotx" | "rtf" | "txt" | "odt" | "ods" | "xlsx" | "xls"
        | "csv" | "ppt" | "pptx" | "pages" | "numbers" | "keynote" | "epub" | "md" | "key" => {
            "Dokumenty"
        }
        "jpg" | "jpeg" | "png" | "bmp" | "tiff" | "tif" | "gif" | "heic" | "heif" | "webp"
        | "avif" | "svg" | "raw" | "dng" | "arw" | "cr2" | "cr3" | "nef" | "psd" => "Fotky",
        "mov" | "mp4" | "m4v" | "avi" | "wmv" | "mkv" | "flv" | "mpeg" | "webm" | "mts" | "3gp" => {
            "Videa"
        }
        "mp3" | "m4a" | "wav" | "flac" | "aac" | "ogg" | "aiff" | "opus" | "alac" | "wma" => {
            "Hudba"
        }
        "zip" | "gz" | "xz" | "tgz" | "bz2" | "rar" | "7z" | "tar" | "zst" | "iso" | "dmg"
        | "cab" | "jar" => "Archivy",
        "exe" | "msi" | "dll" | "appx" | "msix" | "pkg" | "dylib" | "so" => APPS,
        "rs" | "go" | "swift" | "dart" | "ts" | "tsx" | "js" | "jsx" | "cs" | "cpp" | "c"
        | "py" | "rb" | "java" | "kt" | "php" | "vue" | "html" | "css" | "wasm" | "a" | "o"
        | "pdb" => DEV,
        _ => OTHER,
    }
}

// Only these exact, regenerable subtrees of the current user's home are actionable.
// An arbitrary folder with a similar name is only counted.
pub fn cache_rule(path: &Path, home: &Path) -> Option<(&'static str, &'static str)> {
    let rel = path.strip_prefix(home).ok()?;
    let leaf = rel.file_name()?.to_str()?;
    let rule = match leaf {
        "_cacache"
            if rel == Path::new(".npm/_cacache")
                || rel == Path::new("AppData/Local/npm-cache/_cacache") =>
        {
            (
                "npm",
                "Stažené balíčky se při další instalaci mohou stáhnout znovu.",
            )
        }
        "http-v2"
            if rel == Path::new("Library/Caches/pip/http-v2")
                || rel == Path::new("AppData/Local/pip/Cache/http-v2") =>
        {
            ("pip", "Lokální kopie odpovědí z registru Pythonu.")
        }
        "metadata"
            if rel == Path::new("Library/Caches/pnpm/metadata")
                || rel == Path::new("AppData/Local/pnpm-cache/metadata") =>
        {
            (
                "pnpm",
                "Metadata balíčků. Instalované závislosti zůstanou na místě.",
            )
        }
        "CachedExtensionVSIXs"
            if rel == Path::new("Library/Application Support/Code/CachedExtensionVSIXs")
                || rel == Path::new("AppData/Roaming/Code/CachedExtensionVSIXs") =>
        {
            ("VS Code", "Stažené instalační balíčky rozšíření.")
        }
        "downloads" if rel == Path::new("Library/Caches/Homebrew/downloads") => (
            "Homebrew",
            "Stažené instalátory. Homebrew si je může znovu stáhnout.",
        ),
        "files"
            if rel == Path::new("Library/Caches/composer/files")
                || rel == Path::new("AppData/Local/Composer/files") =>
        {
            ("Composer", "Kopie stažených balíčků PHP.")
        }
        _ => return None,
    };
    Some(rule)
}

pub fn folder_kind(path: &Path, name: &str) -> Option<&'static str> {
    match name {
        "Downloads" | "Stažené" => Some(DOWNLOADS),
        "Applications" | "Program Files" | "Program Files (x86)" => Some(APPS),
        ".git" | ".rustup" | ".cargo" | ".colima" | ".android" | ".gradle" | ".vscode"
        | ".next" | ".pub-cache" | "node_modules" | "DerivedData" | ".venv" | ".npm-global" => {
            Some(DEV)
        }
        ".cache" | "Caches" | "Cache" | "Code Cache" => Some(CACHE),
        _ if name.ends_with(".app") => Some(APPS),
        _ if name.ends_with(".photoslibrary") => Some("Fotky"),
        _ if path.ends_with("Library/Android/sdk")
            || path.ends_with("Library/Developer")
            || path.ends_with("opt/homebrew") =>
        {
            Some(DEV)
        }
        _ => None,
    }
}

pub fn project_cache(path: &Path, depth: usize) -> bool {
    // Never look up package.json above a user-selected folder.
    let project = if depth >= 3 && path.ends_with(".next/cache/webpack") {
        path.ancestors().nth(3)
    } else if depth >= 4
        && (path.ends_with(".next/dev/cache/turbopack")
            || path.ends_with(".next/dev/cache/webpack"))
    {
        path.ancestors().nth(4)
    } else {
        None
    };
    project.is_some_and(|p| {
        p.join("package.json")
            .symlink_metadata()
            .is_ok_and(|m| m.is_file())
    })
}

pub fn excluded(name: &str) -> bool {
    [
        ".Trash",
        ".Trashes",
        "$RECYCLE.BIN",
        "System Volume Information",
    ]
    .iter()
    .any(|n| name.eq_ignore_ascii_case(n))
}

pub fn protected_ancestor(path: &Path) -> bool {
    path.ancestors()
        .filter_map(Path::file_name)
        .filter_map(|n| n.to_str())
        .any(|n| {
            let lower = n.to_ascii_lowercase();
            excluded(n)
                || bundle(&lower)
                || matches!(
                    lower.as_str(),
                    "applications"
                        | "program files"
                        | "program files (x86)"
                        | "sdk"
                        | "homebrew"
                        | "vendor"
                )
        })
}

// An unexpected file in a recognised cache disqualifies the whole directory.
pub fn cache_entry(base: &Path, path: &Path, dir: bool) -> bool {
    if base == path {
        return dir;
    }
    let Ok(rel) = path.strip_prefix(base) else {
        return false;
    };
    let Some(name) = rel.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    let depth = rel.components().count();
    let hex = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit());
    match base.file_name().and_then(|n| n.to_str()).unwrap_or("") {
        "webpack" => {
            if dir {
                return depth == 1
                    && (name.starts_with("client-")
                        || name.starts_with("server-")
                        || name.starts_with("edge-server-"));
            }
            let Some((id, suffix)) = name.split_once('.') else {
                return false;
            };
            depth == 2
                && (id == "index" || id.parse::<u32>().is_ok())
                && matches!(
                    suffix,
                    "pack" | "pack.gz" | "pack.br" | "pack.old" | "pack.gz.old" | "pack.br.old"
                )
        }
        "downloads" => {
            !dir && depth == 1
                && name
                    .split_once("--")
                    .is_some_and(|(h, f)| hex(h, 64) && !f.is_empty())
        }
        "files" => {
            if dir {
                depth <= 2
            } else {
                depth == 3 && name.strip_suffix(".zip").is_some_and(|h| hex(h, 40))
            }
        }
        "http-v2" => {
            if dir {
                depth <= 5 && hex(name, 1)
            } else {
                depth == 6 && hex(name.trim_end_matches(".body"), 56)
            }
        }
        "metadata" => {
            if dir {
                depth <= 2
            } else {
                depth <= 3 && name.ends_with(".json")
            }
        }
        "CachedExtensionVSIXs" => {
            !dir && depth == 1
                && (name.ends_with(".vsix")
                    || (name.contains('.')
                        && name.rsplit_once('-').is_some_and(|(_, v)| {
                            v.split('.').count() >= 3
                                && v.bytes().all(|b| b == b'.' || b.is_ascii_digit())
                        })))
        }
        "_cacache" => {
            if rel.starts_with("tmp") {
                return dir && depth == 1;
            }
            if rel.starts_with("content-v2") {
                return match depth {
                    1 => dir,
                    2 => dir && name == "sha512",
                    3 | 4 => dir && hex(name, 2),
                    5 => !dir && hex(name, 124),
                    _ => false,
                };
            }
            rel.starts_with("index-v5")
                && match depth {
                    1 => dir,
                    2 | 3 => dir && hex(name, 2),
                    4 => !dir && hex(name, 60),
                    _ => false,
                }
        }
        _ => false,
    }
}

pub fn bundle(name: &str) -> bool {
    matches!(
        name,
        ".git" | "node_modules" | ".venv" | ".colima" | ".gradle" | ".rustup"
    ) || name.ends_with(".app")
        || name.ends_with(".photoslibrary")
}
