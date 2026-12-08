//! Card clean-up: find files and folders left behind by cores that are no
//! longer installed.
//!
//! What counts as installed is worked out from the card itself (every
//! `Cores/<id>/core.json`), never from a record of what this app installed,
//! so cores added or removed by other tools are handled too.
//!
//! The Pocket's layout, for reference:
//!
//! ```text
//! Cores/<author.core>/core.json        lists the platform ids the core uses
//! Platforms/<platform>.json            platform name/category
//! Platforms/_images/<platform>.bin     platform artwork
//! Assets/<platform>/common/...         ROMs etc shared by all cores of the platform
//! Assets/<platform>/<author.core>/...  core-specific files (BIOS etc)
//! Saves/<platform>/...                 game saves
//! Settings/<author.core>/...           per-core settings
//! Presets/<author.core>/...            per-core presets
//! ```

use crate::PocketSyncState;
use crate::host::HostInfo;
use log::info;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum OrphanRisk {
    /// Settings, presets, platform info: nothing the user made.
    Config,
    /// Core-specific files such as BIOS images that came with the core.
    CoreFiles,
    /// Folders with nothing in them.
    Empty,
    /// ROMs or saves: only removed if the user explicitly ticks them.
    UserData,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OrphanItem {
    /// Path relative to the card root, with `/` separators.
    pub path: String,
    pub is_dir: bool,
    pub risk: OrphanRisk,
    pub reason: String,
    pub size: u64,
    pub file_count: u64,
    pub selected_by_default: bool,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrphanScan {
    pub items: Vec<OrphanItem>,
    pub installed_cores: Vec<String>,
    pub platforms_in_use: Vec<String>,
    /// Cores whose core.json couldn't be read. While there are any, platform
    /// level items aren't reported because we can't be sure they're unused.
    pub unreadable_cores: Vec<String>,
}

fn list_dirs(path: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(path)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn list_files(path: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(path)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("._")
}

/// Core ids look like `author.CoreName`; anything else under an Assets or
/// Saves platform folder (e.g. a user's "Games" folder) is never treated as a
/// core folder.
fn looks_like_core_id(name: &str) -> bool {
    let mut parts = name.splitn(2, '.');
    let (Some(a), Some(b)) = (parts.next(), parts.next()) else { return false };
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    };
    ok(a) && ok(b)
}

fn dir_stats(path: &Path) -> (u64, u64) {
    let mut size = 0;
    let mut count = 0;
    for entry in walkdir::WalkDir::new(path).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            count += 1;
            size += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (size, count)
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

fn dir_item(root: &Path, path: &Path, risk: OrphanRisk, reason: String) -> OrphanItem {
    let (size, file_count) = dir_stats(path);
    let risk = if file_count == 0 { OrphanRisk::Empty } else { risk };
    OrphanItem {
        path: rel(root, path),
        is_dir: true,
        selected_by_default: risk != OrphanRisk::UserData,
        risk,
        reason,
        size,
        file_count,
    }
}

fn file_item(root: &Path, path: &Path, risk: OrphanRisk, reason: String) -> OrphanItem {
    OrphanItem {
        path: rel(root, path),
        is_dir: false,
        selected_by_default: risk != OrphanRisk::UserData,
        risk,
        reason,
        size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        file_count: 1,
    }
}

fn read_platform_ids(core_json: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(core_json).ok()?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let ids = v["core"]["metadata"]["platform_ids"].as_array()?;
    Some(
        ids.iter()
            .filter_map(|i| i.as_str().map(|s| s.to_string()))
            .collect(),
    )
}

/// Platforms whose folders the Pocket itself uses without any openFPGA core
/// (the built-in cartridge slots, Analogue's own system folders).
const BUILTIN_PLATFORMS: &[&str] = &["gb", "gbc", "gba", "gg", "ngp", "ngpc", "lynx", "tg16", "pce"];

pub fn scan(root: &Path, skip: &[PathBuf]) -> OrphanScan {
    let mut out = OrphanScan::default();

    let mut installed: HashSet<String> = HashSet::new();
    let mut installed_names: Vec<String> = Vec::new();
    let mut platforms: BTreeSet<String> = BTreeSet::new();
    for core in list_dirs(&root.join("Cores")) {
        if is_hidden(&core) {
            continue;
        }
        let core_json = root.join("Cores").join(&core).join("core.json");
        if !core_json.exists() {
            // A half-removed core: nothing can use it, so offer to remove it.
            out.items.push(dir_item(
                root,
                &root.join("Cores").join(&core),
                OrphanRisk::CoreFiles,
                format!("Broken core folder for {core} (no core.json)"),
            ));
            continue;
        }
        match read_platform_ids(&core_json) {
            Some(ids) => platforms.extend(ids.into_iter().map(|i| i.to_lowercase())),
            None => out.unreadable_cores.push(core.clone()),
        }
        installed.insert(core.to_lowercase());
        installed_names.push(core.clone());
    }
    let platform_checks_safe = out.unreadable_cores.is_empty();
    let core_installed = |id: &str| installed.contains(&id.to_lowercase());
    let platform_used = |p: &str| {
        let p = p.to_lowercase();
        platforms.contains(&p) || BUILTIN_PLATFORMS.contains(&p.as_str())
    };

    // Settings/<core> and Presets/<core>
    for top in ["Settings", "Presets"] {
        for name in list_dirs(&root.join(top)) {
            if is_hidden(&name) || core_installed(&name) || !looks_like_core_id(&name) {
                continue;
            }
            out.items.push(dir_item(
                root,
                &root.join(top).join(&name),
                OrphanRisk::Config,
                format!("{top} for {name}, which isn't installed"),
            ));
        }
    }

    // Assets/<platform>/... and Saves/<platform>/...
    for top in ["Assets", "Saves"] {
        let user_word = if top == "Assets" { "games" } else { "saves" };
        for platform in list_dirs(&root.join(top)) {
            if is_hidden(&platform) {
                continue;
            }
            let pdir = root.join(top).join(&platform);
            if platform_checks_safe && !platform_used(&platform) {
                out.items.push(dir_item(
                    root,
                    &pdir,
                    OrphanRisk::UserData,
                    format!("No installed core uses the {platform} platform. May contain your {user_word}."),
                ));
                continue;
            }
            for sub in list_dirs(&pdir) {
                if sub.eq_ignore_ascii_case("common") || is_hidden(&sub) {
                    continue;
                }
                if !looks_like_core_id(&sub) || core_installed(&sub) {
                    continue;
                }
                let risk = if top == "Saves" { OrphanRisk::UserData } else { OrphanRisk::CoreFiles };
                let reason = if top == "Saves" {
                    format!("Saves made with {sub}, which isn't installed")
                } else {
                    format!("Files for {sub}, which isn't installed")
                };
                out.items.push(dir_item(root, &pdir.join(&sub), risk, reason));
            }
        }
    }

    // Platforms/<id>.json and Platforms/_images/<id>.bin
    if platform_checks_safe {
        let pdir = root.join("Platforms");
        for f in list_files(&pdir) {
            if is_hidden(&f) {
                continue;
            }
            if let Some(id) = f.strip_suffix(".json") {
                if !platform_used(id) {
                    out.items.push(file_item(
                        root,
                        &pdir.join(&f),
                        OrphanRisk::Config,
                        format!("Platform info for {id}; no installed core uses it"),
                    ));
                }
            }
        }
        let idir = pdir.join("_images");
        for f in list_files(&idir) {
            if let Some(id) = f.strip_suffix(".bin") {
                if !platform_used(id) {
                    out.items.push(file_item(
                        root,
                        &idir.join(&f),
                        OrphanRisk::Config,
                        format!("Platform artwork for {id}; no installed core uses it"),
                    ));
                }
            }
        }
    }

    // Empty folders left in the core-owned trees (not already covered).
    for top in ["Cores", "Settings", "Presets", "Assets"] {
        let base = root.join(top);
        for entry in walkdir::WalkDir::new(&base)
            .min_depth(1)
            .contents_first(true)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_dir() {
                continue;
            }
            let p = entry.path();
            let relp = rel(root, p);
            if out.items.iter().any(|i| relp == i.path || relp.starts_with(&format!("{}/", i.path))) {
                continue;
            }
            let empty = std::fs::read_dir(p).map(|mut r| r.next().is_none()).unwrap_or(false);
            // `common` folders are expected to exist even when empty.
            let is_common = p.file_name().map(|n| n.eq_ignore_ascii_case("common")).unwrap_or(false);
            if empty && !is_common {
                out.items.push(OrphanItem {
                    path: relp,
                    is_dir: true,
                    risk: OrphanRisk::Empty,
                    reason: "Empty folder".into(),
                    size: 0,
                    file_count: 0,
                    selected_by_default: true,
                });
            }
        }
    }

    // Never offer anything inside the app's own folder (it may live on the card).
    out.items.retain(|i| {
        let full = root.join(&i.path);
        !skip.iter().any(|s| full.starts_with(s))
    });

    out.installed_cores = installed_names;
    out.platforms_in_use = platforms.into_iter().collect();
    out
}

#[bridge::command]
pub async fn scan_for_orphans(
    state: bridge::State<'_, PocketSyncState>,
    info: bridge::State<'_, HostInfo>,
) -> Result<OrphanScan, String> {
    let root = state.0.pocket_path.read().await.clone();
    if root.as_os_str().is_empty() {
        return Err("No Pocket card is open".into());
    }
    // Skip the app's own data, not the folder the exe is in: that may be the
    // card root itself.
    let skip = vec![info.data_dir.clone()];
    tokio::task::spawn_blocking(move || scan(&root, &skip))
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveResult {
    removed: Vec<String>,
    failed: Vec<(String, String)>,
    backup_folder: Option<String>,
}

/// Removes the given items. Only paths the scan reports right now are
/// accepted, so the UI can't be used to delete arbitrary files. With `backup`
/// the items are moved into a dated folder instead of being deleted.
#[bridge::command]
pub async fn remove_orphans(
    paths: Vec<String>,
    backup: bool,
    state: bridge::State<'_, PocketSyncState>,
    info: bridge::State<'_, HostInfo>,
) -> Result<RemoveResult, String> {
    let root = state.0.pocket_path.read().await.clone();
    if root.as_os_str().is_empty() {
        return Err("No Pocket card is open".into());
    }
    let app_dir = info.app_dir.clone();
    let data_dir = info.data_dir.clone();
    let file_locks = state.0.file_locker.find_lock_for(&root).await;
    let _write_lock = file_locks.write().await;

    tokio::task::spawn_blocking(move || {
        let current = scan(&root, &[data_dir.clone()]);
        let allowed: HashSet<&str> = current.items.iter().map(|i| i.path.as_str()).collect();

        let backup_folder = backup.then(|| {
            let stamp = time::OffsetDateTime::now_utc();
            let name = format!(
                "{:04}-{:02}-{:02}_{:02}{:02}{:02}",
                stamp.year(),
                stamp.month() as u8,
                stamp.day(),
                stamp.hour(),
                stamp.minute(),
                stamp.second()
            );
            // Keep backups inside the app's folder when the app is on the card
            // (removing the app removes them too), otherwise in a clearly
            // named folder at the card root. Either way it's the same drive,
            // so moving is instant.
            if app_dir.starts_with(&root) {
                data_dir.join("removed").join(name)
            } else {
                root.join("_PocketManager_Removed").join(name)
            }
        });

        let mut removed = Vec::new();
        let mut failed = Vec::new();
        // Deepest first so removing a parent doesn't break its children.
        let mut paths = paths;
        paths.sort_by_key(|p| std::cmp::Reverse(p.len()));
        for p in paths {
            if !allowed.contains(p.as_str()) {
                failed.push((p, "not in the current clean-up list".into()));
                continue;
            }
            let full = root.join(&p);
            if !full.exists() {
                removed.push(p);
                continue;
            }
            let res = match &backup_folder {
                Some(dest_root) => {
                    let dest = dest_root.join(&p);
                    std::fs::create_dir_all(dest.parent().unwrap())
                        .and_then(|_| std::fs::rename(&full, &dest))
                }
                None => {
                    if full.is_dir() {
                        std::fs::remove_dir_all(&full)
                    } else {
                        std::fs::remove_file(&full)
                    }
                }
            };
            match res {
                Ok(()) => {
                    info!("clean-up removed {p}");
                    removed.push(p)
                }
                Err(e) => failed.push((p, e.to_string())),
            }
        }
        RemoveResult {
            removed,
            failed,
            backup_folder: backup_folder.map(|b| b.to_string_lossy().to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    fn core(root: &Path, id: &str, platform: &str) {
        write(
            &root.join("Cores").join(id).join("core.json"),
            &format!(r#"{{"core":{{"metadata":{{"platform_ids":["{platform}"]}}}}}}"#),
        );
    }

    #[test]
    fn finds_leftovers_of_removed_cores() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(&root.join("Analogue_Pocket.json"), "{}");
        core(root, "agg23.SNES", "snes");
        write(&root.join("Platforms/snes.json"), "{}");
        write(&root.join("Platforms/nes.json"), "{}");
        write(&root.join("Platforms/_images/nes.bin"), "x");
        write(&root.join("Settings/agg23.NES/a.json"), "{}");
        write(&root.join("Settings/agg23.SNES/a.json"), "{}");
        write(&root.join("Presets/agg23.NES/p.json"), "{}");
        write(&root.join("Assets/nes/common/mario.nes"), "rom");
        write(&root.join("Assets/snes/common/zelda.sfc"), "rom");
        write(&root.join("Assets/snes/old.SNES/bios.bin"), "bios");
        write(&root.join("Assets/snes/My Games/x.sfc"), "rom");
        write(&root.join("Saves/snes/common/zelda.sav"), "sav");
        write(&root.join("Saves/nes/common/mario.sav"), "sav");
        write(&root.join("Assets/gb/common/tetris.gb"), "rom");
        fs::create_dir_all(root.join("Presets/agg23.SNES/empty")).unwrap();
        write(&root.join("PocketManager/data/settings/x.json"), "{}");
        fs::create_dir_all(root.join("PocketManager/data/empty")).unwrap();

        let s = scan(root, &[root.join("PocketManager")]);
        let find = |p: &str| s.items.iter().find(|i| i.path == p).cloned();

        assert_eq!(find("Settings/agg23.NES").unwrap().risk, OrphanRisk::Config);
        assert!(find("Settings/agg23.SNES").is_none());
        assert!(find("Presets/agg23.NES").is_some());
        assert_eq!(find("Platforms/nes.json").unwrap().risk, OrphanRisk::Config);
        assert!(find("Platforms/_images/nes.bin").is_some());
        assert!(find("Platforms/snes.json").is_none());
        let nes_assets = find("Assets/nes").unwrap();
        assert_eq!(nes_assets.risk, OrphanRisk::UserData);
        assert!(!nes_assets.selected_by_default);
        assert_eq!(find("Saves/nes").unwrap().risk, OrphanRisk::UserData);
        assert_eq!(find("Assets/snes/old.SNES").unwrap().risk, OrphanRisk::CoreFiles);
        assert!(find("Assets/snes/My Games").is_none(), "user folders are never core folders");
        assert!(find("Assets/snes").is_none());
        assert!(find("Assets/gb").is_none(), "built-in cartridge platforms are kept");
        assert_eq!(find("Presets/agg23.SNES/empty").unwrap().risk, OrphanRisk::Empty);
        assert!(s.items.iter().all(|i| !i.path.starts_with("PocketManager")));
    }

    #[test]
    fn unreadable_core_json_blocks_platform_level_items() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(&root.join("Cores/broken.Core/core.json"), "not json");
        write(&root.join("Platforms/nes.json"), "{}");
        write(&root.join("Assets/nes/common/mario.nes"), "rom");
        let s = scan(root, &[]);
        assert_eq!(s.unreadable_cores, vec!["broken.Core"]);
        assert!(s.items.iter().all(|i| !i.path.starts_with("Platforms") && i.path != "Assets/nes"));
    }
}
