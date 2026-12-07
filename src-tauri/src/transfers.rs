//! Background downloads.
//!
//! Core installs, required files and pushes from the PC queue all go through
//! one list of tasks that a single worker runs in order, so the UI never has
//! to wait on them. Each task either writes straight to the card or into a
//! queue folder on the PC that mirrors the card's layout (`<queue>/card/...`);
//! "Push to card" then copies that folder onto the card in one go.

use crate::commands::archive::ProgressUpdate;
use crate::commands::update::extract_core_zip;
use crate::hashes::HashCacheState;
use crate::install_files::{InstallOutcome, install_file_to};
use crate::required_files::{DataSlotFile, DataSlotFileStatus, required_files_for_core};
use crate::util::find_common_path;
use crate::PocketSyncState;
use anyhow::{Context, anyhow, bail};
use bridge::{Emitter, Manager};
use log::{error, info};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{Notify, mpsc};

const EVENT: &str = "transfers::changed";
const MANIFEST: &str = "pocket-manager-queue.json";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    #[default]
    Card,
    Queue,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RequiredFilesOptions {
    archive_url: String,
    #[serde(default)]
    include_alts: bool,
    #[serde(default)]
    turbo: bool,
}

#[derive(Clone, Debug)]
enum Work {
    Core {
        url: String,
        update: bool,
        retain_platform_files: bool,
        github_token: Option<String>,
        required: Option<RequiredFilesOptions>,
    },
    RequiredFiles {
        files: Vec<DataSlotFile>,
        archive_url: String,
        turbo: bool,
    },
    Push,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    id: u64,
    /// "core", "required_files" or "push"
    kind: &'static str,
    core_id: Option<String>,
    label: String,
    destination: Destination,
    status: Status,
    /// 0..1, or null when the size isn't known yet.
    progress: Option<f32>,
    detail: Option<String>,
    error: Option<String>,
    bytes_done: u64,
    added_at: u64,
    #[serde(skip)]
    work: Option<Work>,
    #[serde(skip)]
    cancel: Arc<AtomicBool>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct QueuedItem {
    core_id: Option<String>,
    label: String,
    bytes: u64,
    added_at: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct QueueSummary {
    dir: String,
    items: Vec<QueuedItem>,
    file_count: u64,
    bytes: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    tasks: Vec<Task>,
    queue: QueueSummary,
    settings: TransferSettings,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferSettings {
    #[serde(default)]
    destination: Destination,
    /// Folder on the PC used for the queue; `None` uses the default.
    #[serde(default)]
    queue_dir: Option<String>,
    #[serde(default, skip_deserializing)]
    default_queue_dir: String,
}

struct Inner {
    tasks: Vec<Task>,
    next_id: u64,
    last_emit: Instant,
}

#[derive(Clone)]
pub struct Transfers {
    inner: Arc<Mutex<Inner>>,
    wake: Arc<Notify>,
    data_dir: PathBuf,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn default_queue_dir() -> PathBuf {
    std::env::temp_dir().join("PocketManager-queue")
}

impl Transfers {
    pub fn new(data_dir: PathBuf) -> Self {
        Transfers {
            inner: Arc::new(Mutex::new(Inner {
                tasks: vec![],
                next_id: 1,
                last_emit: Instant::now(),
            })),
            wake: Arc::new(Notify::new()),
            data_dir,
        }
    }

    fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings").join("transfers.json")
    }

    pub fn settings(&self) -> TransferSettings {
        let mut s: TransferSettings = std::fs::read_to_string(self.settings_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.default_queue_dir = default_queue_dir().to_string_lossy().to_string();
        s
    }

    fn save_settings(&self, s: &TransferSettings) -> anyhow::Result<()> {
        let path = self.settings_path();
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(s)?)?;
        Ok(())
    }

    pub fn queue_dir(&self) -> PathBuf {
        self.settings()
            .queue_dir
            .filter(|d| !d.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_queue_dir)
    }

    fn queue_card_root(&self) -> PathBuf {
        self.queue_dir().join("card")
    }

    fn read_manifest(&self) -> Vec<QueuedItem> {
        std::fs::read_to_string(self.queue_dir().join(MANIFEST))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn add_to_manifest(&self, item: QueuedItem) -> anyhow::Result<()> {
        let mut items = self.read_manifest();
        items.push(item);
        let dir = self.queue_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(MANIFEST), serde_json::to_string_pretty(&items)?)?;
        Ok(())
    }

    pub fn queue_summary(&self) -> QueueSummary {
        let root = self.queue_card_root();
        let (mut file_count, mut bytes) = (0, 0);
        for e in walkdir::WalkDir::new(&root).into_iter().flatten() {
            if e.file_type().is_file() {
                file_count += 1;
                bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
        QueueSummary {
            dir: self.queue_dir().to_string_lossy().to_string(),
            items: if file_count > 0 { self.read_manifest() } else { vec![] },
            file_count,
            bytes,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let tasks = self.inner.lock().unwrap().tasks.clone();
        Snapshot { tasks, queue: self.queue_summary(), settings: self.settings() }
    }

    fn emit(&self, bridge: &bridge::Bridge, force: bool) {
        {
            let mut inner = self.inner.lock().unwrap();
            if !force && inner.last_emit.elapsed() < Duration::from_millis(250) {
                return;
            }
            inner.last_emit = Instant::now();
        }
        let _ = bridge.emit(EVENT, self.snapshot());
    }

    fn add(&self, kind: &'static str, core_id: Option<String>, label: String, destination: Destination, work: Work) -> u64 {
        let mut inner = self.inner.lock().unwrap();
        let id = inner.next_id;
        inner.next_id += 1;
        inner.tasks.push(Task {
            id,
            kind,
            core_id,
            label,
            destination,
            status: Status::Waiting,
            progress: None,
            detail: None,
            error: None,
            bytes_done: 0,
            added_at: now_secs(),
            work: Some(work),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        drop(inner);
        self.wake.notify_one();
        id
    }

    pub fn active_count(&self) -> usize {
        self.inner
            .lock()
            .unwrap()
            .tasks
            .iter()
            .filter(|t| matches!(t.status, Status::Waiting | Status::Running))
            .count()
    }

    fn update(&self, id: u64, f: impl FnOnce(&mut Task)) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(t) = inner.tasks.iter_mut().find(|t| t.id == id) {
            f(t);
        }
    }

    fn next_waiting(&self) -> Option<(u64, Work, Destination, Option<String>, String, Arc<AtomicBool>)> {
        let mut inner = self.inner.lock().unwrap();
        let t = inner.tasks.iter_mut().find(|t| t.status == Status::Waiting)?;
        t.status = Status::Running;
        Some((t.id, t.work.clone()?, t.destination, t.core_id.clone(), t.label.clone(), t.cancel.clone()))
    }
}

/// Runs forever, one task at a time.
pub async fn worker(bridge: bridge::Bridge) {
    let transfers = bridge.state::<Transfers>().inner().clone();
    loop {
        let Some((id, work, dest, core_id, label, cancel)) = transfers.next_waiting() else {
            transfers.wake.notified().await;
            continue;
        };
        transfers.emit(&bridge, true);
        info!("transfer {id} started: {label}");
        let writes_card = dest == Destination::Card || matches!(work, Work::Push);
        if writes_card {
            let _ = bridge.emit("pocket-fs-pause", true);
        }
        let result = run(&bridge, &transfers, id, work, dest, core_id.clone(), label.clone(), cancel.clone()).await;
        if writes_card {
            let _ = bridge.emit("pocket-fs-pause", false);
        }
        match result {
            Ok(()) if cancel.load(Ordering::Relaxed) => transfers.update(id, |t| {
                t.status = Status::Cancelled;
                t.detail = None;
            }),
            Ok(()) => transfers.update(id, |t| {
                t.status = Status::Done;
                t.progress = Some(1.0);
                t.detail = None;
            }),
            Err(e) => {
                error!("transfer {id} ({label}) failed: {e:#}");
                transfers.update(id, |t| {
                    t.status = if cancel.load(Ordering::Relaxed) { Status::Cancelled } else { Status::Failed };
                    t.error = Some(format!("{e:#}"));
                    t.detail = None;
                })
            }
        }
        transfers.emit(&bridge, true);
    }
}

async fn pocket_path(bridge: &bridge::Bridge) -> anyhow::Result<PathBuf> {
    let state = bridge.state::<PocketSyncState>();
    let p = state.0.pocket_path.read().await.clone();
    if p.as_os_str().is_empty() || !p.exists() {
        bail!("No Pocket card is open");
    }
    Ok(p)
}

#[allow(clippy::too_many_arguments)]
async fn run(
    bridge: &bridge::Bridge,
    transfers: &Transfers,
    id: u64,
    work: Work,
    dest: Destination,
    core_id: Option<String>,
    label: String,
    cancel: Arc<AtomicBool>,
) -> anyhow::Result<()> {
    let card = pocket_path(bridge).await?;
    let write_root = match dest {
        Destination::Card => card.clone(),
        Destination::Queue => transfers.queue_card_root(),
    };

    match work {
        Work::Core { url, update, retain_platform_files, github_token, required } => {
            let core_id = core_id.ok_or_else(|| anyhow!("missing core id"))?;
            transfers.update(id, |t| t.detail = Some("Downloading core".into()));
            let zip = download(bridge, transfers, id, &url, github_token.as_deref(), &cancel).await?;
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let zip_len = zip.len() as u64;
            transfers.update(id, |t| {
                t.detail = Some(match dest {
                    Destination::Card => "Writing to the card".into(),
                    Destination::Queue => "Saving to the PC queue".into(),
                });
                t.progress = None;
            });
            transfers.emit(bridge, true);
            {
                let (w, c) = (write_root.clone(), card.clone());
                tokio::task::spawn_blocking(move || extract_core_zip(zip, &w, &c, update, retain_platform_files))
                    .await??;
            }
            if dest == Destination::Queue {
                transfers.add_to_manifest(QueuedItem {
                    core_id: Some(core_id.clone()),
                    label: label.clone(),
                    bytes: zip_len,
                    added_at: now_secs(),
                })?;
            }

            if let Some(req) = required {
                transfers.update(id, |t| {
                    t.detail = Some("Checking required files".into());
                    t.progress = None;
                });
                transfers.emit(bridge, true);
                let hash_cache = bridge.state::<HashCacheState>().inner().clone();
                // Look the core up where it now lives; for the queue that's the
                // queue folder, but skip files the card already has.
                let files = required_files_for_core(
                    &core_id,
                    &write_root,
                    req.include_alts,
                    &req.archive_url,
                    bridge.clone(),
                    hash_cache,
                )
                .await?;
                let files: Vec<DataSlotFile> = files
                    .into_iter()
                    .filter(|f| match &f.status {
                        DataSlotFileStatus::MissingButOnArchive(info)
                        | DataSlotFileStatus::NeedsUpdateFromArchive(info) => {
                            if dest == Destination::Queue {
                                let on_card = card.join(&f.path);
                                match (on_card.metadata(), info.size) {
                                    (Ok(m), Some(size)) => m.len() != size,
                                    (Ok(_), None) => false,
                                    (Err(_), _) => true,
                                }
                            } else {
                                true
                            }
                        }
                        DataSlotFileStatus::FoundAtRoot { .. } => dest == Destination::Card,
                        _ => false,
                    })
                    .collect();
                if !files.is_empty() {
                    install_files(bridge, transfers, id, &files, &req.archive_url, req.turbo, &card, &write_root, &cancel)
                        .await?;
                    if dest == Destination::Queue {
                        transfers.add_to_manifest(QueuedItem {
                            core_id: Some(core_id.clone()),
                            label: format!("{} required files for {core_id}", files.len()),
                            bytes: 0,
                            added_at: now_secs(),
                        })?;
                    }
                }
            }
        }
        Work::RequiredFiles { files, archive_url, turbo } => {
            install_files(bridge, transfers, id, &files, &archive_url, turbo, &card, &write_root, &cancel).await?;
            if dest == Destination::Queue {
                transfers.add_to_manifest(QueuedItem {
                    core_id: core_id.clone(),
                    label: label.clone(),
                    bytes: 0,
                    added_at: now_secs(),
                })?;
            }
        }
        Work::Push => push(bridge, transfers, id, &card, &cancel).await?,
    }
    Ok(())
}

async fn download(
    bridge: &bridge::Bridge,
    transfers: &Transfers,
    id: u64,
    url: &str,
    github_token: Option<&str>,
    cancel: &AtomicBool,
) -> anyhow::Result<Vec<u8>> {
    let client = reqwest::Client::builder().user_agent("pocket-manager").build()?;
    let mut req = client.get(url);
    if let Some(token) = github_token.filter(|t| !t.is_empty() && url.contains("github")) {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let mut res = req.send().await?.error_for_status().with_context(|| format!("Couldn't download {url}"))?;
    let total = res.content_length();
    let mut bytes = Vec::with_capacity(total.unwrap_or(0) as usize);
    while let Some(chunk) = res.chunk().await? {
        if cancel.load(Ordering::Relaxed) {
            return Ok(vec![]);
        }
        bytes.extend_from_slice(&chunk);
        let done = bytes.len() as u64;
        transfers.update(id, |t| {
            t.bytes_done = done;
            t.progress = total.map(|n| done as f32 / n.max(1) as f32);
        });
        transfers.emit(bridge, false);
    }
    Ok(bytes)
}

#[allow(clippy::too_many_arguments)]
async fn install_files(
    bridge: &bridge::Bridge,
    transfers: &Transfers,
    id: u64,
    files: &[DataSlotFile],
    archive_url: &str,
    turbo: bool,
    card: &Path,
    write_root: &Path,
    cancel: &Arc<AtomicBool>,
) -> anyhow::Result<()> {
    let total: u64 = files
        .iter()
        .filter_map(|f| match &f.status {
            DataSlotFileStatus::MissingButOnArchive(i) | DataSlotFileStatus::NeedsUpdateFromArchive(i) => i.size,
            _ => None,
        })
        .sum();

    // Hold the card's lock for these folders so other views don't read
    // half-written files.
    let state = bridge.state::<PocketSyncState>();
    let paths: Vec<PathBuf> = files.iter().map(|f| card.join(&f.path)).collect();
    let common = find_common_path(&paths).unwrap_or_else(|| card.to_path_buf());
    let lock = state.0.file_locker.find_lock_for(&common).await;
    let _guard = if write_root == card { Some(lock.write().await) } else { None };

    let mut done_before: u64 = 0;
    let mut failed: Vec<String> = vec![];
    let count = files.len();
    for (i, file) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let name = file.name.clone();
        transfers.update(id, |t| t.detail = Some(format!("{name} ({}/{count})", i + 1)));
        transfers.emit(bridge, true);

        let (tx, mut rx) = mpsc::unbounded_channel::<ProgressUpdate>();
        let tr = transfers.clone();
        let br = bridge.clone();
        let base = done_before;
        let got = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let got_w = got.clone();
        // Not awaited: a download helper may keep a sender alive, and waiting
        // on it is what made the old dialog hang at the end.
        let watcher = tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if let ProgressUpdate::AddBytes(n) = msg {
                    let all = base + got_w.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
                    tr.update(id, |t| {
                        t.bytes_done = all;
                        t.progress = (total > 0).then(|| (all as f32 / total as f32).min(1.0));
                    });
                    tr.emit(&br, false);
                }
            }
        });
        let outcome = install_file_to(file, archive_url, turbo, card, write_root, tx, cancel.clone()).await;
        watcher.abort();
        let got = got.load(Ordering::Relaxed);
        match outcome {
            Ok(InstallOutcome::Completed { bytes_downloaded }) => done_before += (bytes_downloaded as u64).max(got),
            Ok(InstallOutcome::Cancelled { .. }) => break,
            Err(e) => {
                error!("required file {} failed: {e:#}", file.name);
                failed.push(format!("{}: {e:#}", file.name));
            }
        }
    }
    if !failed.is_empty() {
        bail!("{} of {count} files failed. {}", failed.len(), failed.join("; "));
    }
    Ok(())
}

async fn push(
    bridge: &bridge::Bridge,
    transfers: &Transfers,
    id: u64,
    card: &Path,
    cancel: &AtomicBool,
) -> anyhow::Result<()> {
    let root = transfers.queue_card_root();
    let files: Vec<(PathBuf, u64)> = walkdir::WalkDir::new(&root)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().to_path_buf(), e.metadata().map(|m| m.len()).unwrap_or(0)))
        .collect();
    let total: u64 = files.iter().map(|f| f.1).sum::<u64>().max(1);
    let mut done: u64 = 0;
    let count = files.len();

    for (i, (from, size)) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let rel = from.strip_prefix(&root)?;
        let to = card.join(rel);
        let shown = rel.to_string_lossy().to_string();
        transfers.update(id, |t| t.detail = Some(format!("{shown} ({}/{count})", i + 1)));
        transfers.emit(bridge, false);
        if let Some(p) = to.parent() {
            tokio::fs::create_dir_all(p).await?;
        }
        copy_with_progress(from, &to, |n| {
            let all = done + n;
            transfers.update(id, |t| {
                t.bytes_done = all;
                t.progress = Some((all as f32 / total as f32).min(1.0));
            });
            transfers.emit(bridge, false);
        })
        .await
        .with_context(|| format!("Couldn't copy {shown} to the card"))?;
        // Remove each file once it's on the card so a cancelled or failed
        // push can be resumed without copying everything again.
        let _ = tokio::fs::remove_file(from).await;
        done += size;
    }

    let _ = tokio::fs::remove_dir_all(&root).await;
    let _ = tokio::fs::remove_file(transfers.queue_dir().join(MANIFEST)).await;
    // Leave nothing behind on the PC when the default folder was used.
    let qd = transfers.queue_dir();
    if qd == default_queue_dir() {
        let _ = tokio::fs::remove_dir(&qd).await;
    }
    Ok(())
}

async fn copy_with_progress(from: &Path, to: &Path, mut on: impl FnMut(u64)) -> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut src = tokio::fs::File::open(from).await?;
    let mut dst = tokio::fs::File::create(to).await?;
    let mut buf = vec![0u8; 1024 * 1024];
    let mut n_total = 0u64;
    loop {
        let n = src.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n]).await?;
        n_total += n as u64;
        on(n_total);
    }
    dst.flush().await?;
    if let Ok(m) = std::fs::metadata(from).and_then(|m| m.modified()) {
        let _ = fs_set_times::set_mtime(to, fs_set_times::SystemTimeSpec::Absolute(m));
    }
    Ok(())
}

// ---------- commands ----------

fn pick_dest(transfers: &Transfers, d: Option<Destination>) -> Destination {
    d.unwrap_or_else(|| transfers.settings().destination)
}

#[bridge::command]
pub async fn transfers_snapshot(transfers: bridge::State<'_, Transfers>) -> Result<Snapshot, String> {
    Ok(transfers.snapshot())
}

#[bridge::command]
pub async fn transfers_set_settings(
    destination: Destination,
    queue_dir: Option<String>,
    transfers: bridge::State<'_, Transfers>,
    window: bridge::Window,
) -> Result<Snapshot, String> {
    let mut s = transfers.settings();
    s.destination = destination;
    s.queue_dir = queue_dir.filter(|d| !d.trim().is_empty());
    if let Some(dir) = &s.queue_dir {
        let dir = PathBuf::from(dir);
        // Never queue onto the card itself; that would defeat the point.
        let card = window.state::<PocketSyncState>().0.pocket_path.read().await.clone();
        if !card.as_os_str().is_empty() && dir.starts_with(&card) {
            return Err("Pick a folder on your PC, not on the Pocket card.".into());
        }
    }
    transfers.save_settings(&s).map_err(|e| e.to_string())?;
    transfers.emit(&window, true);
    Ok(transfers.snapshot())
}

#[bridge::command]
#[allow(clippy::too_many_arguments)]
pub async fn transfers_add_core(
    core_id: String,
    label: String,
    url: String,
    update: bool,
    retain_platform_files: Option<bool>,
    github_token: Option<String>,
    required: Option<RequiredFilesOptions>,
    destination: Option<Destination>,
    transfers: bridge::State<'_, Transfers>,
    window: bridge::Window,
) -> Result<u64, String> {
    let dest = pick_dest(&transfers, destination);
    let id = transfers.add(
        "core",
        Some(core_id),
        label,
        dest,
        Work::Core {
            url,
            update,
            retain_platform_files: retain_platform_files.unwrap_or(false),
            github_token,
            required,
        },
    );
    transfers.emit(&window, true);
    Ok(id)
}

#[bridge::command]
pub async fn transfers_add_required_files(
    core_id: String,
    label: String,
    files: Vec<DataSlotFile>,
    archive_url: String,
    turbo: Option<bool>,
    destination: Option<Destination>,
    transfers: bridge::State<'_, Transfers>,
    window: bridge::Window,
) -> Result<u64, String> {
    let dest = pick_dest(&transfers, destination);
    let id = transfers.add(
        "required_files",
        Some(core_id),
        label,
        dest,
        Work::RequiredFiles { files, archive_url, turbo: turbo.unwrap_or(false) },
    );
    transfers.emit(&window, true);
    Ok(id)
}

#[bridge::command]
pub async fn transfers_push(transfers: bridge::State<'_, Transfers>, window: bridge::Window) -> Result<u64, String> {
    let already = transfers
        .inner
        .lock()
        .unwrap()
        .tasks
        .iter()
        .find(|t| t.kind == "push" && matches!(t.status, Status::Waiting | Status::Running))
        .map(|t| t.id);
    if let Some(id) = already {
        return Ok(id);
    }
    let id = transfers.add("push", None, "Push queue to card".into(), Destination::Card, Work::Push);
    transfers.emit(&window, true);
    Ok(id)
}

#[bridge::command]
pub async fn transfers_cancel(id: u64, transfers: bridge::State<'_, Transfers>, window: bridge::Window) -> Result<(), String> {
    transfers.update(id, |t| {
        t.cancel.store(true, Ordering::Relaxed);
        if t.status == Status::Waiting {
            t.status = Status::Cancelled;
        }
    });
    transfers.emit(&window, true);
    Ok(())
}

#[bridge::command]
pub async fn transfers_clear_finished(transfers: bridge::State<'_, Transfers>, window: bridge::Window) -> Result<(), String> {
    transfers
        .inner
        .lock()
        .unwrap()
        .tasks
        .retain(|t| matches!(t.status, Status::Waiting | Status::Running));
    transfers.emit(&window, true);
    Ok(())
}

#[bridge::command]
pub async fn transfers_discard_queue(transfers: bridge::State<'_, Transfers>, window: bridge::Window) -> Result<(), String> {
    let busy = transfers
        .inner
        .lock()
        .unwrap()
        .tasks
        .iter()
        .any(|t| t.status == Status::Running && (t.destination == Destination::Queue || t.kind == "push"));
    if busy {
        return Err("Wait for the current download to finish first.".into());
    }
    let dir = transfers.queue_dir();
    let _ = tokio::fs::remove_dir_all(dir.join("card")).await;
    let _ = tokio::fs::remove_file(dir.join(MANIFEST)).await;
    if dir == default_queue_dir() {
        let _ = tokio::fs::remove_dir(&dir).await;
    }
    transfers.emit(&window, true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_summary_counts_files_and_reads_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let t = Transfers::new(tmp.path().join("data"));
        let q = tmp.path().join("q");
        t.save_settings(&TransferSettings {
            destination: Destination::Queue,
            queue_dir: Some(q.to_string_lossy().to_string()),
            default_queue_dir: String::new(),
        })
        .unwrap();
        assert_eq!(t.queue_summary().file_count, 0);
        std::fs::create_dir_all(q.join("card/Cores/a.B")).unwrap();
        std::fs::write(q.join("card/Cores/a.B/core.json"), "{}").unwrap();
        t.add_to_manifest(QueuedItem { core_id: Some("a.B".into()), label: "a.B".into(), bytes: 2, added_at: 0 })
            .unwrap();
        let s = t.queue_summary();
        assert_eq!(s.file_count, 1);
        assert_eq!(s.bytes, 2);
        assert_eq!(s.items.len(), 1);
        assert_eq!(t.settings().destination, Destination::Queue);
    }
}
