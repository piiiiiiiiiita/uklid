use super::*;
use serde_json::Value;
use std::collections::BTreeSet;

fn simctl(args: &[&str]) -> Option<Value> {
    serde_json::from_str(&probe(Path::new("/usr/bin/xcrun"), args)?).ok()
}

pub(super) fn listed(id: &str) -> Option<bool> {
    let list = simctl(&["simctl", "list", "devices", "-j"])?;
    for group in list["devices"].as_object()?.values() {
        for device in group.as_array()? {
            if device["udid"].as_str()? == id {
                return Some(true);
            }
        }
    }
    Some(false)
}

pub fn inspect(items: &[Piece]) -> [Panel; 2] {
    let mut devices=Panel::new("SDK","Simulátory Apple","Zařízení CoreSimulator. Staré nebo nedostupné zařízení může stále obsahovat data aplikací.");
    let mut runtimes = Panel::new(
        "SDK",
        "Runtime simulátorů Apple",
        "Samostatné systémové obrazy. Do velikosti domácí složky se znovu nepřičítají.",
    );
    let mut referenced = BTreeSet::new();
    let list = simctl(&["simctl", "list", "-j"]);
    let pairs = list.as_ref().and_then(|v| v["pairs"].as_object());
    let groups = list.as_ref().and_then(|d| d["devices"].as_object());
    if let Some(groups) = groups {
        let cutoff =
            std::cell::LazyCell::new(|| probe(Path::new("/bin/date"), &["-u", "-v-90d", "+%F"]));
        for (runtime, group) in groups {
            for d in group.as_array().into_iter().flatten() {
                referenced.insert(runtime.as_str());
                let udid = d["udid"].as_str().unwrap_or("");
                let item = items.iter().find(|i| {
                    i.path
                        .parent()
                        .is_some_and(|p| p.ends_with("CoreSimulator/Devices"))
                        && i.path.file_name().is_some_and(|n| n == udid)
                });
                let path = item.map(|i| i.path.clone());
                let size = item.map(|i| i.bytes).or_else(|| d["dataPathSize"].as_u64());
                let name = d["name"].as_str().unwrap_or("Simulátor");
                let state = d["state"].as_str().unwrap_or("?");
                let last = d["lastBootedAt"].as_str();
                let stale = match last {
                    Some(ts) => ts
                        .get(..10)
                        .zip(cutoff.as_deref())
                        .is_some_and(|(day, limit)| {
                            ts.ends_with('Z')
                                && day.as_bytes()[4] == b'-'
                                && day.as_bytes()[7] == b'-'
                                && day < limit.trim()
                        }),
                    None => path
                        .as_deref()
                        .is_some_and(|p| old(p) && old(&p.join("data"))),
                };
                let unpaired = pairs.is_some_and(|pairs| {
                    pairs.values().all(|pair| {
                        ["phone", "watch"].iter().all(|key| {
                            pair[*key]["udid"]
                                .as_str()
                                .is_some_and(|other| !other.eq_ignore_ascii_case(udid))
                        })
                    })
                });
                let local = path.as_ref().is_some_and(|p| {
                    d["dataPath"]
                        .as_str()
                        .is_some_and(|data| Path::new(data) == p.join("data"))
                });
                let (status, why) = if state != "Shutdown" {
                    (KEEP, "Zařízení není potvrzeně vypnuté.")
                } else if !unpaired || !local {
                    (
                        UNKNOWN,
                        "Nelze potvrdit místní cestu nebo vyloučit spárované zařízení.",
                    )
                } else if stale {
                    (
                        REVIEW,
                        if last.is_some() {
                            "Poslední spuštění proběhlo před více než 90 dny. Před odebráním zálohujte data."
                        } else {
                            "Adresáře zařízení se nezměnily alespoň 90 dní. Před odebráním zkontrolujte data."
                        },
                    )
                } else if d["isAvailable"] == false {
                    (
                        KEEP,
                        "Runtime není dostupný, stáří zařízení alespoň 90 dní není doložené.",
                    )
                } else {
                    (KEEP, "Vypnuté zařízení může být stále potřebné.")
                };
                let last = last.unwrap_or("nezjištěno");
                devices.rows.push(Entry {
                    name: format!(
                        "{name} · {} · {}",
                        runtime.rsplit('.').next().unwrap_or(runtime),
                        udid.get(..8).unwrap_or(udid)
                    ),
                    bytes: size,
                    unique: None,
                    brew: None,
                    docker_id: None,
                    sdk: None,
                    path,
                    status,
                    reason: format!("{why} Stav {state}. Poslední spuštění: {last}."),
                });
            }
        }
        if devices.rows.is_empty() {
            devices.note.push_str(" Žádná registrovaná zařízení.");
        }
    } else {
        devices.note = "Seznam zařízení ze simctl není dostupný.".into();
    }
    let runtime_list = simctl(&["simctl", "runtime", "list", "-j"]);
    if let Some(runtime_list) = runtime_list.as_ref().and_then(Value::as_object) {
        for (key, row) in runtime_list {
            let runtime = row["runtimeIdentifier"].as_str();
            let (status, reason) = match runtime {
                Some(id) if referenced.contains(id) => (KEEP, "Na runtime odkazuje zařízení."),
                Some(_) if groups.is_some() && row["state"] == "Ready" => (
                    REVIEW,
                    "Bez nalezeného zařízení. Ověřte také požadavky Xcode a automatizace.",
                ),
                _ => (
                    UNKNOWN,
                    "Nelze spolehlivě přiřadit zařízení k tomuto obrazu.",
                ),
            };
            runtimes.rows.push(Entry {
                name: format!(
                    "{} · {}",
                    runtime.unwrap_or(key),
                    row["build"].as_str().unwrap_or("?")
                ),
                bytes: row["sizeBytes"].as_u64().or_else(|| row["size"].as_u64()),
                unique: None,
                brew: None,
                docker_id: None,
                sdk: None,
                path: None,
                status,
                reason: reason.into(),
            });
        }
        if runtimes.rows.is_empty() {
            runtimes.note.push_str(" Žádné registrované obrazy.");
        }
    } else {
        runtimes.note = "Seznam systémových obrazů ze simctl není dostupný.".into();
    }
    [devices, runtimes]
}
