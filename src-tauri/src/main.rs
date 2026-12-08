
use checks::{check_if_folder_looks_like_pocket, connection_task};
use file_locks::FileLocks;
use install_zip::start_zip_task;
use job_id::{Job, JobState};
use log::{debug, trace};
use root_files::RootFile;
use save_sync_session::start_mister_save_sync_session;
use saves_zip::SaveZipFile;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use bridge::{Emitter, Manager};
use tokio::sync::RwLock;

use crate::app_error::AppError;
use crate::hashes::{HashCache, HashCacheState};

mod checks;
mod clean_fs;
mod core_json_files;
mod file_cache;
mod file_locks;
mod firmware;
mod hashes;
mod install_files;
mod install_zip;
mod job_id;
mod news_feed;
mod palettes;
mod progress;
mod required_files;
mod root_files;
mod save_sync_session;
mod saves_zip;
mod turbo_downloads;
mod util;

mod app_error;
mod commands;
mod host;
mod cleanup;
mod sources;
mod discover;
mod transfers;

#[derive(Default)]
struct InnerState {
    pocket_path: RwLock<PathBuf>,
    file_locker: FileLocks,
    jobs: JobState,
}

struct PocketSyncState(InnerState);

#[bridge::command]
async fn open_pocket(
    state: bridge::State<'_, PocketSyncState>,
    app_handle: bridge::AppHandle,
) -> Result<Option<String>, String> {
    debug!("Command: open_pocket");
    match host::pick_folder(None).await? {
        Some(pocket_path) => open_pocket_folder(state, &pocket_path, app_handle)
            .await
            .map_err(|_| String::from("failed to open folder")),
        None => Ok(None),
    }
}

#[bridge::command]
async fn open_pocket_folder(
    state: bridge::State<'_, PocketSyncState>,
    pocket_path: &str,
    app_handle: bridge::AppHandle,
) -> Result<Option<String>, ()> {
    debug!("Command: open_pocket_folder {pocket_path}");
    let window = app_handle.get_webview_window("main").unwrap();
    let pocket_path = PathBuf::from(pocket_path);
    if !check_if_folder_looks_like_pocket(&pocket_path) {
        return Ok(None);
    }
    let mut pocket_path_state = state.0.pocket_path.write().await;
    *pocket_path_state = pocket_path.clone();

    {
        let window = window.clone();
        let path_buf = pocket_path.clone();
        bridge::async_runtime::spawn(async move { connection_task(window, path_buf).await });
    }

    Ok(Some(String::from(pocket_path_state.to_str().unwrap())))
}

#[bridge::command]
async fn get_news_feed() -> Result<Vec<news_feed::FeedItem>, String> {
    debug!("Command: get_news_feed");
    let feed = news_feed::get_feed_json().await;
    Ok(feed)
}

#[bridge::command]
async fn begin_mister_sync_session(
    host: &str,
    user: &str,
    password: &str,
    window: bridge::WebviewWindow,
) -> Result<bool, String> {
    debug!("Command: begin_mister_sync_session");
    match start_mister_save_sync_session(host, user, password, window).await {
        Ok(success) => return Ok(success),
        Err(err) => return Err(err.to_string()),
    }
}

mod files_from_zip;

#[bridge::command]
async fn check_root_files(
    state: bridge::State<'_, PocketSyncState>,
    extensions: Option<Vec<String>>,
    hash_cache: bridge::State<'_, HashCacheState>,
) -> Result<Vec<RootFile>, AppError> {
    debug!("Command: check_root_files");
    let extensions: Option<Vec<&str>> = extensions.as_ref().map(|e| e.iter().map(|s| s.as_str()).collect());
    let pocket_path = state.0.pocket_path.read().await;
    let hash_cache = hash_cache.inner().clone();
    Ok(root_files::check_root_files(&pocket_path, extensions, hash_cache).await?)
}

#[bridge::command]
async fn get_active_jobs(state: bridge::State<'_, PocketSyncState>) -> Result<Vec<Job>, AppError> {
    trace!("Command: get_active_jobs");

    let jobs = state.0.jobs.get_all_jobs().await;
    Ok(jobs)
}

#[bridge::command]
async fn stop_job(job_id: &str, state: bridge::State<'_, PocketSyncState>) -> Result<(), AppError> {
    debug!("Command: stop_job");
    state.0.jobs.stop_job(job_id).await?;
    Ok(())
}

#[bridge::command]
async fn downconvert_all_pal_files(
    state: bridge::State<'_, PocketSyncState>,
    window: bridge::WebviewWindow,
) -> Result<(), AppError> {
    debug!("Command: downconvert_all_pal_files");
    let pocket_path = state.0.pocket_path.read().await;
    let palette_path = PathBuf::from(&pocket_path.as_path()).join("Assets/gb/common/palettes");

    let mut progress = progress::ProgressEmitter::new(Box::new(|event| {
        window
            .emit("progress-event::downconvert_all_pal_files", event)
            .unwrap();
    }));

    let pal_files = palettes::find_all_pal_files(&palette_path).await?;

    progress.begin_work_units(pal_files.len());

    for pal_file in pal_files {
        palettes::down_convert_pal_to_gbp(&pal_file).await?;
        progress.complete_work_units(1);
    }

    Ok(())
}

#[bridge::command]
async fn downconvert_single_pal_file(pal_file_path: String) -> Result<(), AppError> {
    debug!("Command: downconvert_single_pal_file");
    let pal_file_path = PathBuf::from(pal_file_path);

    palettes::down_convert_pal_to_gbp(&pal_file_path).await?;

    Ok(())
}

#[bridge::command]
async fn move_game(
    source_path: PathBuf,
    dest_path: PathBuf,
    state: bridge::State<'_, PocketSyncState>,
) -> Result<(), AppError> {
    debug!(
        "Command: move_game - {:?} to {:?}",
        &source_path, &dest_path
    );
    let pocket_path = state.0.pocket_path.read().await;
    trace!("read pocket path {:?}", &pocket_path);
    let mut source_save_path =
        PathBuf::from(source_path.to_string_lossy().replacen("Assets", "Saves", 1));

    source_save_path.set_extension("sav");

    let mut dest_save_path =
        PathBuf::from(dest_path.to_string_lossy().replacen("Assets", "Saves", 1));
    dest_save_path.set_extension("sav");

    let full_source_path = pocket_path.join(source_path);
    let full_source_save_path = pocket_path.join(source_save_path);
    let full_dest_save_path = pocket_path.join(dest_save_path);
    let full_dest_path = pocket_path.join(dest_path);

    trace!("created paths");

    let dest_path = &full_dest_path.parent().unwrap();

    trace!("dest is {:?}", &dest_path);

    tokio::fs::create_dir_all(&full_dest_path.parent().unwrap()).await?;
    trace!("created dir all {:?}", &full_dest_path);

    tokio::fs::create_dir_all(&full_dest_save_path.parent().unwrap()).await?;
    trace!("created save dir all {:?}", &full_dest_save_path);

    tokio::fs::copy(&full_source_path, &full_dest_path).await?;
    trace!("copied {:?} to {:?}", &full_source_path, &full_dest_path);

    let _ = tokio::fs::copy(&full_source_save_path, &full_dest_save_path).await;

    trace!(
        "copied {:?} to {:?}",
        &full_source_save_path, &full_dest_save_path
    );

    tokio::fs::remove_file(&full_source_path).await?;

    let _ = tokio::fs::remove_file(&full_source_save_path).await;

    Ok(())
}

#[derive(rust_embed::RustEmbed)]
#[folder = "../dist"]
struct Assets;

fn hash_cache_file(bridge: &bridge::Bridge) -> Option<PathBuf> {
    bridge.path().app_cache_dir().ok().map(|d| d.join("hash_cache.bin"))
}

fn save_hash_cache(bridge: &bridge::Bridge) {
    let Some(file) = hash_cache_file(bridge) else { return };
    let hash_cache = bridge.state::<HashCacheState>();
    let Ok(cache) = hash_cache.try_read() else { return };
    if let Ok(data) = postcard::to_allocvec(&*cache) {
        // Only touch the disk (often the Pocket's card) when something changed.
        if std::fs::read(&file).ok().as_deref() == Some(data.as_slice()) {
            return;
        }
        if cache_is_empty(&data) && !file.exists() {
            return;
        }
        let _ = std::fs::write(&file, data);
    }
}

fn cache_is_empty(data: &[u8]) -> bool {
    postcard::to_allocvec(&HashCache::default()).ok().as_deref() == Some(data)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let no_browser = args.iter().any(|a| a == "--no-browser");
    let pocket_arg = args
        .iter()
        .position(|a| a == "--pocket")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let port: u16 = args
        .iter()
        .position(|a| a == "--port")
        .and_then(|i| args.get(i + 1))
        .and_then(|p| p.parse().ok())
        .unwrap_or(47615);

    let app_dir = host::app_dir();
    let data_dir = host::data_dir_for(&app_dir);
    let _ = std::fs::create_dir_all(&data_dir);
    // Zips dropped onto the window from a previous run.
    let _ = std::fs::remove_dir_all(data_dir.join("uploads"));
    host::init_logging(&data_dir);
    log_panics::init();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");

    runtime.block_on(async move {
        let bridge = bridge::Bridge::new(data_dir.clone());
        bridge.manage(PocketSyncState(Default::default()));

        let cache_data = hash_cache_file(&bridge)
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|d| postcard::from_bytes(&d).ok())
            .unwrap_or_else(HashCache::default);
        let hash_cache: HashCacheState = Arc::new(RwLock::new(cache_data));
        bridge.manage(hash_cache);

        let startup_pocket = pocket_arg.or_else(|| host::find_pocket_near(&app_dir));
        bridge.manage(transfers::Transfers::new(data_dir.clone()));
        {
            let b = bridge.clone();
            bridge::async_runtime::spawn(async move { transfers::worker(b).await });
        }
        bridge.manage(host::HostInfo {
            app_dir: app_dir.clone(),
            data_dir: data_dir.clone(),
            startup_pocket: startup_pocket.clone(),
        });

        {
            let window = bridge.clone();
            bridge::async_runtime::spawn(async move { start_zip_task(window).await });
        }
        {
            // Persist the hash cache now and then; the console window can be
            // closed at any moment so we can't rely on a clean shutdown.
            let b = bridge.clone();
            bridge::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(120)).await;
                    save_hash_cache(&b);
                }
            });
        }

        let handler: bridge::Handler = Arc::new(bridge::generate_handler![
            open_pocket,
            open_pocket_folder,
            discover::core_popularity,
            transfers::transfers_snapshot,
            transfers::transfers_set_settings,
            transfers::transfers_add_core,
            transfers::transfers_add_required_files,
            transfers::transfers_push,
            transfers::transfers_cancel,
            transfers::transfers_clear_finished,
            transfers::transfers_discard_queue,
            commands::files::list_files,
            commands::files::list_folders,
            commands::files::walkdir_list_files,
            commands::files::read_binary_file,
            commands::files::read_text_file,
            commands::files::save_file,
            commands::cores::uninstall_core,
            commands::cores::uninstall_preview,
            commands::files::list_installed_cores,
            commands::archive::install_archive_files,
            commands::files::file_exists,
            commands::saves::backup_saves,
            commands::saves::list_backup_saves,
            commands::saves::list_saves_in_zip,
            commands::saves::list_saves_on_pocket,
            commands::saves::restore_save,
            commands::files::create_folder_if_missing,
            commands::files::delete_files,
            commands::files::copy_files,
            commands::files::find_cleanable_files,
            commands::cores::list_instance_packageable_cores,
            commands::cores::run_packager_for_core,
            commands::cores::get_all_updaters_files,
            get_news_feed,
            begin_mister_sync_session,
            commands::files::get_file_metadata,
            commands::files::get_file_metadata_mtime_only,
            commands::firmware::get_firmware_versions_list,
            commands::firmware::get_firmware_release_notes,
            commands::firmware::download_firmware,
            commands::cache::clear_file_cache,
            check_root_files,
            commands::archive::find_required_files,
            commands::files::save_multiple_files,
            get_active_jobs,
            stop_job,
            downconvert_all_pal_files,
            downconvert_single_pal_file,
            commands::files::find_mtime_for_files,
            move_game,
            commands::files::get_folder_size,
            commands::platforms::all_platform_data,
            commands::platforms::archive_unarchive_platforms,
            commands::platforms::all_platform_images,
            commands::update::install_and_update_cores,
            host::get_app_env,
            host::app_storage_read,
            host::app_storage_write,
            host::dialog_open,
            host::dialog_save,
            host::open_path,
            host::open_url,
            host::read_external_file,
            host::write_external_file,
            host::install_dropped_zip,
            sources::list_custom_sources,
            sources::add_custom_source,
            sources::remove_custom_source,
            sources::resolve_custom_sources,
            discover::discover_core_repos,
            cleanup::scan_for_orphans,
            cleanup::remove_orphans,
        ]);

        let assets: bridge::server::AssetFn = Arc::new(|path: &str| {
            Assets::get(path).map(|f| {
                let mime = mime_guess::from_path(path).first_or_octet_stream().to_string();
                (f.data.into_owned(), mime)
            })
        });

        let exit_bridge = bridge.clone();
        let (server, handle) = bridge::server::start(bridge::server::ServerConfig {
            bridge: bridge.clone(),
            handler,
            assets,
            port,
            idle_exit: if no_browser { None } else { Some(std::time::Duration::from_secs(10)) },
            on_exit: Arc::new(move || save_hash_cache(&exit_bridge)),
            keep_alive: {
                let b = bridge.clone();
                Arc::new(move || {
                    let n = b.state::<transfers::Transfers>().active_count();
                    (n > 0).then(|| format!("Finishing {n} download(s) first."))
                })
            },
            upload_dir: data_dir.join("uploads"),
        })
        .await
        .expect("could not start local server");

        host::print_banner(&server.url, startup_pocket.as_deref());
        if !no_browser {
            host::open_browser(&server.url);
        }

        let ctrlc_bridge = bridge.clone();
        tokio::select! {
            _ = handle => {}
            _ = tokio::signal::ctrl_c() => {
                save_hash_cache(&ctrlc_bridge);
            }
        }
    });
}


#[derive(Serialize, Deserialize)]
struct BackupSavesResponse {
    files: Vec<SaveZipFile>,
    exists: bool,
}

#[derive(Serialize, Deserialize, Clone)]
struct InstancePackageEventPayload {
    file_name: String,
    success: bool,
    message: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct FileMetadata {
    timestamp_secs: u64,
    crc32: u32,
}
