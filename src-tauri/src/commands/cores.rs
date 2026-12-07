use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::{
    InstancePackageEventPayload, PocketSyncState, app_error::AppError,
    core_json_files::updaters::UpdatersFile,
};
use log::{debug, error};
use bridge::{Emitter, Window};
use tokio::fs::{read_dir, read_to_string};

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UninstallItem {
    /// Card-relative path with forward slashes.
    path: String,
    /// "core", "config", "games", "saves" or "platform"
    kind: &'static str,
    size: u64,
    file_count: u64,
}

fn safe_name(s: &str) -> bool {
    !s.is_empty() && !s.contains(['/', '\\']) && !s.contains("..")
}

fn read_core_platforms(core_dir: &Path) -> Vec<String> {
    std::fs::read_to_string(core_dir.join("core.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| {
            v["core"]["metadata"]["platform_ids"].as_array().map(|ids| {
                ids.iter().filter_map(|i| i.as_str().map(String::from)).collect()
            })
        })
        .unwrap_or_default()
}

/// Platforms used by any other installed core (or by the Pocket itself).
fn platforms_used_elsewhere(root: &Path, except: &str) -> HashSet<String> {
    let mut used: HashSet<String> = ["gb", "gbc", "gba", "gg", "ngp", "ngpc", "lynx", "tg16", "pce"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if let Ok(rd) = std::fs::read_dir(root.join("Cores")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case(except) || name.starts_with('.') {
                continue;
            }
            used.extend(read_core_platforms(&e.path()).into_iter().map(|p| p.to_lowercase()));
        }
    }
    used
}

fn measure(p: &Path) -> (u64, u64) {
    if p.is_file() {
        return (p.metadata().map(|m| m.len()).unwrap_or(0), 1);
    }
    let (mut size, mut count) = (0, 0);
    for e in walkdir::WalkDir::new(p).into_iter().flatten() {
        if e.file_type().is_file() {
            size += e.metadata().map(|m| m.len()).unwrap_or(0);
            count += 1;
        }
    }
    (size, count)
}

/// What uninstalling `core_name` removes. With `everything`, also the
/// core's saves and save states, and any platform folders (games, saves,
/// platform info) that no other installed core uses.
pub fn uninstall_plan(root: &Path, core_name: &str, everything: bool) -> Vec<UninstallItem> {
    if !safe_name(core_name) {
        return vec![];
    }
    let platforms: Vec<String> = read_core_platforms(&root.join("Cores").join(core_name))
        .into_iter()
        .filter(|p| safe_name(p))
        .collect();
    let mut wanted: Vec<(String, &'static str)> = vec![
        (format!("Cores/{core_name}"), "core"),
        (format!("Presets/{core_name}"), "config"),
        (format!("Settings/{core_name}"), "config"),
    ];
    for p in &platforms {
        wanted.push((format!("Assets/{p}/{core_name}"), "core"));
    }
    if everything {
        wanted.push((format!("Memories/Save States/{core_name}"), "saves"));
        for p in &platforms {
            wanted.push((format!("Saves/{p}/{core_name}"), "saves"));
        }
        let used = platforms_used_elsewhere(root, core_name);
        for p in &platforms {
            if used.contains(&p.to_lowercase()) {
                continue;
            }
            wanted.push((format!("Assets/{p}"), "games"));
            wanted.push((format!("Saves/{p}"), "saves"));
            wanted.push((format!("Platforms/{p}.json"), "platform"));
            wanted.push((format!("Platforms/_images/{p}.bin"), "platform"));
        }
    }
    let mut out: Vec<UninstallItem> = Vec::new();
    for (rel, kind) in wanted {
        let full = root.join(&rel);
        if !full.exists() {
            continue;
        }
        // Skip anything already covered by a parent in the list.
        if out.iter().any(|o| rel.starts_with(&format!("{}/", o.path))) {
            continue;
        }
        out.retain(|o| !o.path.starts_with(&format!("{rel}/")));
        let (size, file_count) = measure(&full);
        out.push(UninstallItem { path: rel, kind, size, file_count });
    }
    out
}

#[bridge::command]
pub async fn uninstall_preview(
    core_name: String,
    everything: bool,
    state: bridge::State<'_, PocketSyncState>,
) -> Result<Vec<UninstallItem>, String> {
    let root = state.0.pocket_path.read().await.clone();
    tokio::task::spawn_blocking(move || uninstall_plan(&root, &core_name, everything))
        .await
        .map_err(|e| e.to_string())
}

#[bridge::command]
pub async fn uninstall_core(
    core_name: &str,
    everything: Option<bool>,
    state: bridge::State<'_, PocketSyncState>,
) -> Result<bool, String> {
    debug!("Command: uninstall_core - {core_name}");
    let root = state.0.pocket_path.read().await.clone();
    if !safe_name(core_name) {
        error!("Refusing to uninstall suspicious core name {core_name}");
        return Err(format!("Can't uninstall {core_name}"));
    }
    let lock = state.0.file_locker.find_lock_for(&root).await;
    let _w = lock.write().await;
    let plan = uninstall_plan(&root, core_name, everything.unwrap_or(false));
    // Remove the core folder last, so if something fails part way the core
    // still shows up and can be uninstalled again.
    let mut items = plan;
    items.sort_by_key(|i| i.path.starts_with("Cores/"));
    let mut failed = Vec::new();
    for item in items {
        let full = root.join(&item.path);
        let res = if full.is_dir() {
            tokio::fs::remove_dir_all(&full).await
        } else {
            tokio::fs::remove_file(&full).await
        };
        if let Err(e) = res {
            error!("Failed to remove {}: {e}", full.display());
            failed.push(format!("{}: {e}", item.path));
        }
    }
    if failed.is_empty() {
        Ok(true)
    } else {
        Err(format!("Some files couldn't be removed: {}", failed.join("; ")))
    }
}

#[bridge::command]
pub async fn list_instance_packageable_cores(
    state: bridge::State<'_, PocketSyncState>,
) -> Result<Vec<String>, ()> {
    debug!("Command: list_instance_packageable_cores");
    let pocket_path = state.0.pocket_path.read().await;
    Ok(instance_packager::find_cores_with_package_json(&pocket_path).unwrap())
}

#[bridge::command]
pub async fn run_packager_for_core(
    state: bridge::State<'_, PocketSyncState>,
    core_name: &str,
    window: Window,
) -> Result<(), ()> {
    debug!("Command: run_packager_for_core");
    let pocket_path = state.0.pocket_path.read().await;

    let emit_event = |file_name, success, message| {
        window
            .emit(
                "instance-packager-event-payload",
                InstancePackageEventPayload {
                    file_name: String::from(file_name),
                    success: success,
                    message: message,
                },
            )
            .unwrap()
    };

    Ok(instance_packager::build_jsons_for_core(
        &pocket_path,
        core_name,
        true,
        |file_name| {
            emit_event(String::from(file_name), true, None);
        },
        |file_name, message| {
            emit_event(String::from(file_name), false, Some(String::from(message)));
        },
    )
    .unwrap())
}

#[bridge::command]
pub async fn get_all_updaters_files(
    state: bridge::State<'_, PocketSyncState>,
) -> Result<HashMap<String, UpdatersFile>, AppError> {
    debug!("Command: get_all_updaters_files");

    let pocket_path = state.0.pocket_path.read().await;
    let cores_directory = pocket_path.join("Cores");

    let mut entries = read_dir(&cores_directory).await?;
    let mut updaters_map = HashMap::new();

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_dir() {
            if let Some(core_name) = path.file_name().and_then(|n| n.to_str()) {
                let updaters_json_path = path.join("updaters.json");
                if updaters_json_path.exists() {
                    let content = read_to_string(&updaters_json_path).await?;
                    let updaters_file: UpdatersFile =
                        serde_json::from_str(&content).map_err(|source| AppError::JsonFile {
                            path: updaters_json_path.clone(),
                            source,
                        })?;
                    updaters_map.insert(core_name.to_string(), updaters_file);
                }
            }
        }
    }

    Ok(updaters_map)
}

#[cfg(test)]
mod uninstall_tests {
    use super::*;
    use std::fs;

    fn core(root: &Path, id: &str, platform: &str) {
        let d = root.join("Cores").join(id);
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("core.json"),
            format!(r#"{{"core":{{"metadata":{{"platform_ids":["{platform}"]}}}}}}"#),
        )
        .unwrap();
    }

    #[test]
    fn everything_keeps_platforms_other_cores_use() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        core(r, "a.KI", "ki");
        core(r, "a.SNES", "snes");
        core(r, "b.SNES", "snes");
        for p in ["Assets/ki/common/game.zip", "Saves/ki/common/x.sav", "Platforms/ki.json",
                  "Assets/snes/common/rom.sfc", "Assets/snes/a.SNES/bios.bin", "Settings/a.SNES/s.json"] {
            fs::create_dir_all(r.join(p).parent().unwrap()).unwrap();
            fs::write(r.join(p), "x").unwrap();
        }
        let paths = |c, e| uninstall_plan(r, c, e).into_iter().map(|i| i.path).collect::<Vec<_>>();

        assert_eq!(paths("a.KI", false), vec!["Cores/a.KI"]);
        let all = paths("a.KI", true);
        assert!(all.contains(&"Assets/ki".to_string()));
        assert!(all.contains(&"Saves/ki".to_string()));
        assert!(all.contains(&"Platforms/ki.json".to_string()));

        let snes = paths("a.SNES", true);
        assert!(snes.contains(&"Assets/snes/a.SNES".to_string()));
        assert!(snes.contains(&"Settings/a.SNES".to_string()));
        assert!(!snes.iter().any(|p| p == "Assets/snes"), "b.SNES still uses snes");
        assert!(uninstall_plan(r, "../x", true).is_empty());
    }
}
