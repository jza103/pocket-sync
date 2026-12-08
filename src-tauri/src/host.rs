//! Things the desktop shell used to do for the UI: native file dialogs,
//! opening folders and links, the app's own settings files, logging and
//! finding the Pocket card the exe is sitting on.
//!
//! Everything the app writes lives under `<folder with the exe>/data`, so
//! deleting the app's folder removes the app completely.

use crate::checks::check_if_folder_looks_like_pocket;
use log::info;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub struct HostInfo {
    pub app_dir: PathBuf,
    pub data_dir: PathBuf,
    pub startup_pocket: Option<PathBuf>,
}

pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where the app keeps its settings, cache and logs. Normally `data` next to
/// the exe. When the exe sits right in the card's root, use
/// `<card>/PocketManager/data` instead so the card root doesn't get a
/// generic `data` folder (and an older one is moved there).
pub fn data_dir_for(app_dir: &Path) -> PathBuf {
    if !check_if_folder_looks_like_pocket(&app_dir.to_path_buf()) {
        return app_dir.join("data");
    }
    let dir = app_dir.join("PocketManager").join("data");
    let old = app_dir.join("data");
    let old_is_ours = old.join("logs").join("pocket-manager.log").exists()
        || old.join("settings").exists() && old.join("cache").exists();
    if old_is_ours && !dir.exists() {
        let _ = std::fs::create_dir_all(app_dir.join("PocketManager"));
        let _ = std::fs::rename(&old, &dir);
    }
    dir
}

/// The exe is expected to sit in its own folder at the root of the card
/// (e.g. `E:\PocketManager\PocketManager.exe`), but also accept it being
/// directly in the card root.
pub fn find_pocket_near(app_dir: &Path) -> Option<PathBuf> {
    let candidates = [Some(app_dir.to_path_buf()), app_dir.parent().map(|p| p.to_path_buf())];
    candidates
        .into_iter()
        .flatten()
        .find(|p| check_if_folder_looks_like_pocket(p))
}

pub fn init_logging(data_dir: &Path) {
    use simplelog::*;
    let log_dir = data_dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_file = log_dir.join("pocket-manager.log");
    if log_file.exists() {
        let _ = std::fs::rename(&log_file, log_dir.join("pocket-manager.previous.log"));
    }
    let config = ConfigBuilder::new()
        .add_filter_ignore_str("hyper")
        .add_filter_ignore_str("reqwest")
        .add_filter_ignore_str("tungstenite")
        .add_filter_ignore_str("axum")
        .build();
    let mut loggers: Vec<Box<dyn SharedLogger>> = vec![TermLogger::new(
        LevelFilter::Warn,
        config.clone(),
        TerminalMode::Mixed,
        ColorChoice::Auto,
    )];
    if let Ok(f) = std::fs::File::create(&log_file) {
        loggers.push(WriteLogger::new(LevelFilter::Debug, config, f));
    }
    let _ = CombinedLogger::init(loggers);
}

pub fn print_banner(url: &str, pocket: Option<&Path>) {
    println!();
    println!("  Pocket Manager v{}", env!("CARGO_PKG_VERSION"));
    println!("  ------------------------------------------------------------");
    match pocket {
        Some(p) => println!("  Pocket card found at {}", p.display()),
        None => println!("  No Pocket card next to this app; pick one in the window."),
    }
    println!("  The app is open in your browser. If it didn't open, go to:");
    println!("  {url}");
    println!();
    println!("  Keep this window open while you use the app.");
    println!("  It closes by itself shortly after you close the browser window.");
    println!();
}

pub fn open_browser(url: &str) {
    #[cfg(windows)]
    {
        // Edge is on every Windows 10/11 install (including Windows Sandbox).
        // App mode gives a clean window without tabs or an address bar.
        let mut candidates = Vec::new();
        for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                candidates.push(PathBuf::from(base).join(r"Microsoft\Edge\Application\msedge.exe"));
            }
        }
        for edge in candidates {
            if edge.exists() {
                if std::process::Command::new(&edge)
                    .arg(format!("--app={url}"))
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
    }
    if let Err(e) = webbrowser::open(url) {
        log::warn!("could not open browser: {e}");
    }
}

// ---------- commands ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEnv {
    os: &'static str,
    sep: &'static str,
    version: &'static str,
    app_dir: String,
    data_dir: String,
    cache_dir: String,
    log_dir: String,
    startup_pocket: Option<String>,
}

#[bridge::command]
pub async fn get_app_env(info: bridge::State<'_, HostInfo>) -> Result<AppEnv, String> {
    let s = |p: &Path| p.to_string_lossy().to_string();
    Ok(AppEnv {
        os: std::env::consts::OS,
        sep: std::path::MAIN_SEPARATOR_STR,
        version: env!("CARGO_PKG_VERSION"),
        app_dir: s(&info.app_dir),
        data_dir: s(&info.data_dir),
        cache_dir: s(&info.data_dir.join("cache")),
        log_dir: s(&info.data_dir.join("logs")),
        startup_pocket: info.startup_pocket.as_deref().map(s),
    })
}

fn storage_path(info: &HostInfo, name: &str) -> Result<PathBuf, String> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        || name.contains("..")
    {
        return Err(format!("invalid settings file name {name}"));
    }
    let dir = info.data_dir.join("settings");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(name))
}

#[bridge::command]
pub async fn app_storage_read(
    name: String,
    info: bridge::State<'_, HostInfo>,
) -> Result<Option<String>, String> {
    let path = storage_path(&info, &name)?;
    match tokio::fs::read_to_string(&path).await {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

#[bridge::command]
pub async fn app_storage_write(
    name: String,
    contents: String,
    info: bridge::State<'_, HostInfo>,
) -> Result<(), String> {
    let path = storage_path(&info, &name)?;
    let tmp = path.with_extension("tmp");
    tokio::fs::write(&tmp, contents).await.map_err(|e| e.to_string())?;
    tokio::fs::rename(&tmp, &path).await.map_err(|e| e.to_string())
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct DialogFilter {
    #[allow(dead_code)]
    name: String,
    extensions: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DialogOptions {
    directory: bool,
    multiple: bool,
    title: Option<String>,
    default_path: Option<String>,
    filters: Vec<DialogFilter>,
}

/// Error string the browser side recognises to fall back to typing a path.
const NO_DIALOG: &str = "NO_NATIVE_DIALOG";

#[cfg(windows)]
fn build_dialog(options: &DialogOptions) -> rfd::FileDialog {
    let mut d = rfd::FileDialog::new();
    if let Some(t) = &options.title {
        d = d.set_title(t);
    }
    if let Some(p) = &options.default_path {
        let p = PathBuf::from(p);
        if p.is_dir() {
            d = d.set_directory(&p);
        } else {
            if let Some(parent) = p.parent() {
                if parent.is_dir() {
                    d = d.set_directory(parent);
                }
            }
            if let Some(name) = p.file_name() {
                d = d.set_file_name(name.to_string_lossy());
            }
        }
    }
    for f in &options.filters {
        d = d.add_filter(&f.name, &f.extensions);
    }
    d
}

pub async fn pick_folder(title: Option<String>) -> Result<Option<String>, String> {
    let opts = DialogOptions { directory: true, title, ..Default::default() };
    match open_dialog(opts).await? {
        DialogResult::One(p) => Ok(p),
        DialogResult::Many(p) => Ok(p.and_then(|v| v.into_iter().next())),
    }
}

#[derive(Serialize)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum DialogResult {
    One(Option<String>),
    Many(Option<Vec<String>>),
}

#[cfg(windows)]
async fn open_dialog(options: DialogOptions) -> Result<DialogResult, String> {
    tokio::task::spawn_blocking(move || {
        let d = build_dialog(&options);
        let s = |p: PathBuf| p.to_string_lossy().to_string();
        if options.directory {
            if options.multiple {
                DialogResult::Many(d.pick_folders().map(|v| v.into_iter().map(s).collect()))
            } else {
                DialogResult::One(d.pick_folder().map(s))
            }
        } else if options.multiple {
            DialogResult::Many(d.pick_files().map(|v| v.into_iter().map(s).collect()))
        } else {
            DialogResult::One(d.pick_file().map(s))
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
async fn open_dialog(options: DialogOptions) -> Result<DialogResult, String> {
    let _ = (options.directory, options.multiple, options.title, options.default_path, options.filters.len());
    Err(NO_DIALOG.into())
}

#[bridge::command]
pub async fn dialog_open(options: Option<DialogOptions>) -> Result<DialogResult, String> {
    open_dialog(options.unwrap_or_default()).await
}

#[bridge::command]
pub async fn dialog_save(options: Option<DialogOptions>) -> Result<Option<String>, String> {
    let options = options.unwrap_or_default();
    #[cfg(windows)]
    {
        return tokio::task::spawn_blocking(move || {
            build_dialog(&options).save_file().map(|p| p.to_string_lossy().to_string())
        })
        .await
        .map_err(|e| e.to_string());
    }
    #[cfg(not(windows))]
    {
        let _ = options;
        Err(NO_DIALOG.into())
    }
}

#[bridge::command]
pub async fn open_path(path: String) -> Result<(), String> {
    #[cfg(windows)]
    let cmd = ("explorer", vec![path.replace('/', "\\")]);
    #[cfg(target_os = "macos")]
    let cmd = ("open", vec![path]);
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = ("xdg-open", vec![path]);
    std::process::Command::new(cmd.0)
        .args(cmd.1)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[bridge::command]
pub async fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("only web links can be opened".into());
    }
    webbrowser::open(&url).map_err(|e| e.to_string())
}

/// Reads a file the user picked outside the card (e.g. an image to import).
#[bridge::command]
pub async fn read_external_file(path: String) -> Result<Vec<u8>, String> {
    tokio::fs::read(&path).await.map_err(|e| e.to_string())
}

/// Writes a file to a location the user picked in a save dialog.
#[bridge::command]
pub async fn write_external_file(path: String, contents: Vec<u8>) -> Result<(), String> {
    tokio::fs::write(&path, contents).await.map_err(|e| e.to_string())
}

/// Called after the browser uploaded a dropped .zip; starts the same install
/// flow a drag-and-drop onto the old desktop window did.
#[bridge::command]
pub async fn install_dropped_zip(path: String, window: bridge::Window) -> Result<(), String> {
    info!("zip dropped: {path}");
    let payload = serde_json::to_string(&vec![path]).map_err(|e| e.to_string())?;
    let w = window.clone();
    tokio::task::spawn_blocking(move || w.dispatch("bridge-file-drop", payload))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}
