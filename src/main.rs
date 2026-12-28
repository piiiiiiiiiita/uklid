use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    // Names are shown only when the user explicitly requests the local inventory.
    let arg = env::args_os().nth(1);
    let inventory = arg.as_deref() == Some(std::ffi::OsStr::new("--inventory"));
    let modules = arg.as_deref() == Some(std::ffi::OsStr::new("--node-modules"));
    let folder = if modules {
        env::args_os().nth(2)
    } else {
        arg.filter(|_| !inventory)
    };
    match volno::scan(folder.map(PathBuf::from)) {
        Ok(r) => {
            let categories: Vec<_> = r.categories.iter().map(|c| (c.name, c.bytes)).collect();
            let candidates: Vec<_> = r.candidates.iter().map(|c| (c.name, c.bytes)).collect();
            let dev = &r.development;
            if modules {
                let projects: Vec<_> = dev
                    .projects
                    .iter()
                    .filter_map(|g| {
                        let bytes = g.node_modules_bytes?;
                        let items: Vec<_> = g
                            .items
                            .iter()
                            .map(|&i| &dev.items[i])
                            .filter(|item| item.path.ends_with("node_modules"))
                            .collect();
                        Some(serde_json::json!({"project":g.path,"bytes":bytes,"items":items}))
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::json!({"projects":projects,"skipped":r.skipped})
                );
                return ExitCode::SUCCESS;
            }
            if inventory {
                println!("{}", serde_json::to_string_pretty(&dev.inventory).unwrap());
                return ExitCode::SUCCESS;
            }
            let counts: Vec<_> = dev
                .inventory
                .iter()
                .map(|p| (p.title, p.rows.len()))
                .collect();
            let groups: Vec<_> = dev
                .groups
                .iter()
                .map(|g| (g.name.as_str(), g.bytes, g.reclaimable, g.items.len()))
                .collect();
            let projects: Vec<_> = dev
                .projects
                .iter()
                .map(|g| (g.bytes, g.reclaimable))
                .collect();
            println!(
                "{}",
                serde_json::json!({
                    "bytes":r.bytes,"files":r.files,"skipped":r.skipped,
                    "categories":categories,"candidates":candidates,
                    "development":{"groups":groups,"projects":projects,"inventory":counts},
                    "estimated_bytes":r.candidates.iter().map(|c|c.bytes).sum::<u64>()
                })
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
