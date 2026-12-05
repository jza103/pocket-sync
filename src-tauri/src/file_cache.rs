use log::trace;
use std::hash::{Hash, Hasher};
use std::{path::PathBuf, time::SystemTime};
use tokio::fs::create_dir;
use tokio::{fs::File, io};

pub static FILE_CACHE_FOLDER: &str = "file_caches";

/// Clears cached files, but keeps the Core Sources summaries (`sources/`):
/// rebuilding those means downloading every source's release zip again.
pub async fn clear_file_caches(cache_dir: &PathBuf) -> io::Result<()> {
    let mut entries = match tokio::fs::read_dir(cache_dir).await {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    while let Some(entry) = entries.next_entry().await? {
        if entry.file_name() == "sources" {
            continue;
        }
        let path = entry.path();
        if entry.file_type().await?.is_dir() {
            tokio::fs::remove_dir_all(&path).await?;
        } else {
            tokio::fs::remove_file(&path).await?;
        }
    }
    Ok(())
}

/// The cache exists to avoid slow repeated SD card reads. When the cache
/// folder is on the same drive as the file (e.g. the app lives on the card)
/// copying would only fill the card with duplicates, so it's skipped.
fn same_drive(a: &PathBuf, b: &PathBuf) -> bool {
    #[cfg(windows)]
    {
        use std::path::Component;
        let prefix = |p: &PathBuf| match p.components().next() {
            Some(Component::Prefix(pre)) => Some(pre.as_os_str().to_ascii_lowercase()),
            _ => None,
        };
        prefix(a).is_some() && prefix(a) == prefix(b)
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        let dev = |p: &PathBuf| {
            p.ancestors().find_map(|a| std::fs::metadata(a).ok()).map(|m| m.dev())
        };
        dev(a).is_some() && dev(a) == dev(b)
    }
}

pub async fn get_file_with_cache(path: &PathBuf, cache_dir: &PathBuf) -> io::Result<File> {
    let file = tokio::fs::File::open(&path).await?;
    if same_drive(path, cache_dir) {
        return Ok(file);
    }
    // Causes a permission error in Windows for some reason
    // file.sync_all().await?;
    let metadata = file.metadata().await?;
    let file_cache_dir = cache_dir.join(FILE_CACHE_FOLDER);

    match (&metadata.modified(), *&metadata.len()) {
        (Ok(modified), 1_000..=u64::MAX) => {
            let cache_path = if let Some(existing_config_path) =
                find_in_cache(&path.into(), &modified, &file_cache_dir).await
            {
                Some(existing_config_path)
            } else {
                trace!("Writing to Cache");
                write_to_cache(path, modified, &file_cache_dir).await
            };

            if let Some(cache_path) = cache_path {
                drop(file);
                let cached_file = tokio::fs::File::open(&cache_path).await?;
                // cached_file.sync_all().await?;
                trace!("Returning cached file {cache_path:?}");
                return Ok(cached_file);
            }
        }
        _ => {}
    };

    Ok(file)
}

async fn find_in_cache(
    path: &PathBuf,
    modified: &SystemTime,
    cache_dir: &PathBuf,
) -> Option<PathBuf> {
    let file_name = generate_filename_hash(path, modified);
    let file_path = cache_dir.join(file_name);
    file_path.exists().then(|| file_path)
}

async fn write_to_cache(
    path: &PathBuf,
    modified: &SystemTime,
    file_cache_dir: &PathBuf,
) -> Option<PathBuf> {
    let file_name = generate_filename_hash(path, modified);
    if !file_cache_dir.exists() {
        if let Err(err) = create_dir(&file_cache_dir).await {
            println!(
                "Error creating {} as file cache {}",
                &file_cache_dir.display(),
                err
            );
            return None;
        }
    }
    let cache_path = file_cache_dir.join(file_name);

    tokio::fs::copy(path, &cache_path)
        .await
        .ok()
        .and_then(|_| Some(cache_path))
}

fn generate_filename_hash(path: &PathBuf, time: &SystemTime) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    time.hash(&mut hasher);
    format!("{:x}.bin", hasher.finish())
}
