//! User-added core sources.
//!
//! The built-in core list comes from the openFPGA Library
//! (`openfpga-library.github.io/analogue-pocket/api/v3/cores.json`). On top of
//! that the user can add:
//!
//! * a GitHub repository (`owner/repo` or its URL): we take the newest release
//!   that has a `.zip` asset, open the zip and read `Cores/*/core.json`,
//!   `data.json`, `updaters.json` and `Platforms/*.json` to describe it in the
//!   same shape as the Library entries, so the rest of the app treats it like
//!   any other core;
//! * a feed URL: a JSON file in the Library's `cores.json` format.
//!
//! The list of sources lives in `data/settings/custom_sources.json` next to
//! the exe. What we learn from each release zip is cached by download URL in
//! `data/cache/sources/` so we only download a zip once per release.

use crate::host::HostInfo;
use log::{info, warn};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{Cursor, Read};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Github,
    Feed,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CustomSource {
    pub kind: SourceKind,
    /// `owner/repo` for GitHub sources, a URL for feeds.
    pub value: String,
    /// Include pre-releases when picking the newest GitHub release.
    #[serde(default)]
    pub prerelease: bool,
}

#[derive(Serialize, Default)]
pub struct ResolvedSources {
    cores: Vec<Value>,
    platforms: Vec<Value>,
    errors: Vec<SourceError>,
}

#[derive(Serialize)]
struct SourceError {
    source: String,
    message: String,
}

fn sources_file(info: &HostInfo) -> PathBuf {
    info.data_dir.join("settings").join("custom_sources.json")
}

fn read_sources(info: &HostInfo) -> Vec<CustomSource> {
    std::fs::read_to_string(sources_file(info))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_sources(info: &HostInfo, sources: &[CustomSource]) -> Result<(), String> {
    let file = sources_file(info);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(sources).map_err(|e| e.to_string())?;
    std::fs::write(file, text).map_err(|e| e.to_string())
}

/// Accepts `owner/repo`, `https://github.com/owner/repo(.git)(/...)`.
pub fn parse_github_repo(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed);
    let mut parts = rest.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim().trim_end_matches(".git");
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    };
    if valid(owner) && valid(repo) {
        Some((owner.to_string(), repo.to_string()))
    } else {
        None
    }
}

fn normalise(kind: &SourceKind, value: &str) -> Result<String, String> {
    match kind {
        SourceKind::Github => parse_github_repo(value)
            .map(|(o, r)| format!("{o}/{r}"))
            .ok_or_else(|| format!("\"{value}\" isn't a GitHub repository. Use owner/repo or the repo's URL.")),
        SourceKind::Feed => {
            let v = value.trim();
            if v.starts_with("https://") || v.starts_with("http://") {
                Ok(v.to_string())
            } else {
                Err("A feed must be an http(s) URL".into())
            }
        }
    }
}

#[bridge::command]
pub async fn list_custom_sources(info: bridge::State<'_, HostInfo>) -> Result<Vec<CustomSource>, String> {
    Ok(read_sources(&info))
}

#[bridge::command]
pub async fn add_custom_source(
    kind: SourceKind,
    value: String,
    prerelease: Option<bool>,
    info: bridge::State<'_, HostInfo>,
) -> Result<Vec<CustomSource>, String> {
    let value = normalise(&kind, &value)?;
    let mut sources = read_sources(&info);
    if !sources.iter().any(|s| s.kind == kind && s.value.eq_ignore_ascii_case(&value)) {
        sources.push(CustomSource { kind, value, prerelease: prerelease.unwrap_or(false) });
        write_sources(&info, &sources)?;
    }
    Ok(sources)
}

#[bridge::command]
pub async fn remove_custom_source(
    value: String,
    info: bridge::State<'_, HostInfo>,
) -> Result<Vec<CustomSource>, String> {
    let mut sources = read_sources(&info);
    sources.retain(|s| !s.value.eq_ignore_ascii_case(&value));
    write_sources(&info, &sources)?;
    Ok(sources)
}

/// Overridable so the GitHub lookup can be tested against a local server.
fn github_api_base() -> String {
    std::env::var("POCKET_MANAGER_GITHUB_API").unwrap_or_else(|_| "https://api.github.com".into())
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("pocket-manager")
        .build()
        .expect("http client")
}

/// Resolves every custom source into Library-shaped core and platform
/// entries. Failures are reported per source instead of failing the lot.
type Resolved = (Vec<Value>, Vec<Value>);

/// The UI refreshes the core list every few minutes; GitHub only allows 60
/// unauthenticated API calls an hour, so remember results for a while.
static RESOLVE_CACHE: once_cell::sync::Lazy<
    std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, Resolved)>>,
> = once_cell::sync::Lazy::new(Default::default);
const RESOLVE_TTL: std::time::Duration = std::time::Duration::from_secs(30 * 60);

#[bridge::command]
pub async fn resolve_custom_sources(
    github_token: Option<String>,
    force: Option<bool>,
    info: bridge::State<'_, HostInfo>,
) -> Result<ResolvedSources, String> {
    resolve_all(&info, github_token, force.unwrap_or(false)).await
}

/// `core id -> download url` for every core from the user's sources, so
/// installs and updates use the same zip the Cores page shows.
pub async fn custom_download_urls(
    info: &HostInfo,
    github_token: Option<String>,
) -> std::collections::HashMap<String, String> {
    let resolved = resolve_all(info, github_token, false).await.unwrap_or_default();
    resolved
        .cores
        .iter()
        .filter_map(|c| {
            let id = c["id"].as_str()?;
            let url = c["releases"][0]["download_url"].as_str()?;
            Some((id.to_string(), url.to_string()))
        })
        .collect()
}

pub async fn resolve_all(
    info: &HostInfo,
    github_token: Option<String>,
    force: bool,
) -> Result<ResolvedSources, String> {
    let sources = read_sources(info);
    let cache_dir = info.data_dir.join("cache").join("sources");
    let _ = tokio::fs::create_dir_all(&cache_dir).await;
    let mut out = ResolvedSources::default();

    for source in sources {
        let cache_key = format!("{:?}:{}:{}", source.kind, source.value, source.prerelease);
        if !force {
            let cached = RESOLVE_CACHE.lock().unwrap().get(&cache_key).and_then(|(at, r)| {
                (at.elapsed() < RESOLVE_TTL).then(|| r.clone())
            });
            if let Some((cores, platforms)) = cached {
                out.cores.extend(cores);
                out.platforms.extend(platforms);
                continue;
            }
        }
        let result = match source.kind {
            SourceKind::Github => {
                resolve_github(&source, github_token.as_deref(), &cache_dir).await
            }
            SourceKind::Feed => resolve_feed(&source).await,
        };
        match result {
            Ok((cores, platforms)) => {
                RESOLVE_CACHE.lock().unwrap().insert(
                    cache_key,
                    (std::time::Instant::now(), (cores.clone(), platforms.clone())),
                );
                out.cores.extend(cores);
                out.platforms.extend(platforms);
            }
            Err(message) => {
                warn!("custom source {} failed: {message}", source.value);
                out.errors.push(SourceError { source: source.value.clone(), message })
            }
        }
    }
    Ok(out)
}

async fn resolve_feed(source: &CustomSource) -> Result<(Vec<Value>, Vec<Value>), String> {
    let resp = client()
        .get(&source.value)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("feed returned HTTP {}", resp.status()));
    }
    let json: Value = resp.json().await.map_err(|e| format!("feed isn't valid JSON: {e}"))?;
    let mut cores: Vec<Value> = json
        .get("data")
        .and_then(|d| d.as_array())
        .cloned()
        .ok_or("feed has no \"data\" list of cores")?;
    for core in cores.iter_mut() {
        core["source"] = json!({ "kind": "feed", "value": source.value });
    }
    Ok((cores, vec![]))
}

#[derive(Deserialize)]
struct GhRelease {
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// What we pull out of one release zip; cached on disk per download URL.
#[derive(Serialize, Deserialize)]
struct ZipSummary {
    cores: Vec<ZipCore>,
    platforms: Vec<Value>,
}

#[derive(Serialize, Deserialize)]
struct ZipCore {
    id: String,
    core_json: Value,
    data_json: Value,
    updaters_json: Option<Value>,
}

async fn resolve_github(
    source: &CustomSource,
    token: Option<&str>,
    cache_dir: &PathBuf,
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let (owner, repo) = parse_github_repo(&source.value).ok_or("bad repository name")?;
    let mut req = client()
        .get(format!("{}/repos/{owner}/{repo}/releases?per_page=20", github_api_base()))
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    match resp.status().as_u16() {
        200 => {}
        404 => return Err(format!("GitHub repository {owner}/{repo} wasn't found")),
        403 | 429 => {
            return Err("GitHub rate limit reached. Add a GitHub token in Settings or try again later.".into());
        }
        s => return Err(format!("GitHub returned HTTP {s}")),
    }
    let releases: Vec<GhRelease> = resp.json().await.map_err(|e| e.to_string())?;

    let release = releases
        .iter()
        .filter(|r| !r.draft && (source.prerelease || !r.prerelease))
        .find(|r| pick_zip(&r.assets).is_some())
        .ok_or_else(|| format!("{owner}/{repo} has no release with a .zip download"))?;
    let asset = pick_zip(&release.assets).unwrap();
    let url = asset.browser_download_url.clone();

    let summary = load_or_build_summary(&url, token, cache_dir).await?;
    if summary.cores.is_empty() {
        return Err(format!("{} doesn't contain any Cores/<name>/core.json", asset.name));
    }

    let date = release
        .published_at
        .as_deref()
        .and_then(|d| d.get(..10))
        .unwrap_or("")
        .to_string();

    let cores = summary
        .cores
        .iter()
        .map(|c| to_inventory_item(c, &owner, &repo, &url, &date, source))
        .collect();
    Ok((cores, summary.platforms))
}

fn pick_zip(assets: &[GhAsset]) -> Option<&GhAsset> {
    let zips: Vec<&GhAsset> = assets
        .iter()
        .filter(|a| a.name.to_lowercase().ends_with(".zip"))
        .collect();
    // Prefer the Pocket build when a repo also ships MiSTer/source zips.
    zips.iter()
        .find(|a| a.name.to_lowercase().contains("pocket"))
        .or_else(|| {
            zips.iter().find(|a| {
                let n = a.name.to_lowercase();
                !n.contains("source") && !n.contains("mister") && !n.contains("src")
            })
        })
        .or(zips.first())
        .copied()
}

fn to_inventory_item(
    core: &ZipCore,
    owner: &str,
    repo: &str,
    url: &str,
    release_date: &str,
    source: &CustomSource,
) -> Value {
    let c = &core.core_json["core"];
    let mut metadata = c["metadata"].clone();
    if metadata.get("date_release").map(|d| d.is_null()).unwrap_or(true) {
        metadata["date_release"] = json!(release_date);
    }
    json!({
        "id": core.id,
        "repository": {
            "platform": "github",
            "owner": owner,
            "name": repo,
            "funding": null,
        },
        "releases": [{
            "download_url": url,
            "requires_license": false,
            "core": {
                "metadata": metadata,
                "framework": c["framework"].clone(),
            },
            "data": {
                "data_slots": core.data_json["data"]["data_slots"].clone(),
            },
            "updaters": core.updaters_json,
        }],
        "source": { "kind": "github", "value": source.value },
    })
}

fn cache_key(url: &str) -> String {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    format!("{:016x}.json", h.finish())
}

async fn load_or_build_summary(
    url: &str,
    token: Option<&str>,
    cache_dir: &PathBuf,
) -> Result<ZipSummary, String> {
    let cache_file = cache_dir.join(cache_key(url));
    if let Ok(text) = tokio::fs::read_to_string(&cache_file).await {
        if let Ok(summary) = serde_json::from_str::<ZipSummary>(&text) {
            return Ok(summary);
        }
    }
    info!("downloading {url} to read its core.json");
    let mut req = client().get(url);
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("downloading the release zip failed: HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let summary = tokio::task::spawn_blocking(move || summarise_zip(&bytes))
        .await
        .map_err(|e| e.to_string())??;
    if let Ok(text) = serde_json::to_string(&summary) {
        let _ = tokio::fs::write(&cache_file, text).await;
    }
    Ok(summary)
}

fn read_json(archive: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<Value> {
    let mut file = archive.by_name(name).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    // Some cores ship JSON with a BOM.
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn summarise_zip(bytes: &[u8]) -> Result<ZipSummary, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a valid zip: {e}"))?;
    let names: Vec<String> = archive.file_names().map(|s| s.to_string()).collect();

    // Some release zips wrap everything in a top-level folder.
    let prefix = names
        .iter()
        .find_map(|n| {
            let idx = n.find("Cores/")?;
            let candidate = &n[..idx];
            n[idx..].ends_with("/core.json").then(|| candidate.to_string())
        })
        .unwrap_or_default();

    let mut cores = Vec::new();
    for name in &names {
        let Some(rest) = name.strip_prefix(&format!("{prefix}Cores/")) else { continue };
        let Some(id) = rest.strip_suffix("/core.json") else { continue };
        if id.contains('/') {
            continue;
        }
        let Some(core_json) = read_json(&mut archive, name) else { continue };
        let base = format!("{prefix}Cores/{id}/");
        let data_json = read_json(&mut archive, &format!("{base}data.json")).unwrap_or(json!({}));
        let updaters_json = read_json(&mut archive, &format!("{base}updaters.json"));
        cores.push(ZipCore { id: id.to_string(), core_json, data_json, updaters_json });
    }

    let mut platforms = Vec::new();
    for name in &names {
        let Some(rest) = name.strip_prefix(&format!("{prefix}Platforms/")) else { continue };
        let Some(id) = rest.strip_suffix(".json") else { continue };
        if id.contains('/') {
            continue;
        }
        if let Some(p) = read_json(&mut archive, name) {
            let platform = &p["platform"];
            platforms.push(json!({
                "id": id,
                "category": platform["category"],
                "name": platform["name"],
                "manufacturer": platform["manufacturer"],
                "year": platform["year"],
            }));
        }
    }
    Ok(ZipSummary { cores, platforms })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_repo_forms() {
        assert_eq!(parse_github_repo("agg23/openfpga-SNES"), Some(("agg23".into(), "openfpga-SNES".into())));
        assert_eq!(
            parse_github_repo("https://github.com/agg23/openfpga-SNES/releases"),
            Some(("agg23".into(), "openfpga-SNES".into()))
        );
        assert_eq!(parse_github_repo("https://github.com/a/b.git"), Some(("a".into(), "b".into())));
        assert_eq!(parse_github_repo("nope"), None);
        assert_eq!(parse_github_repo("a/b c"), None);
    }

    #[test]
    fn summarises_a_core_zip() {
        let mut buf = Vec::new();
        {
            let mut w = zip::ZipWriter::new(Cursor::new(&mut buf));
            let o: zip::write::SimpleFileOptions = Default::default();
            w.start_file("Cores/me.SNES/core.json", o).unwrap();
            w.write_all(br#"{"core":{"metadata":{"platform_ids":["snes"],"version":"1.0","date_release":null},"framework":{"version_required":"1.1"}}}"#).unwrap();
            w.start_file("Cores/me.SNES/data.json", o).unwrap();
            w.write_all(br#"{"data":{"data_slots":[{"name":"Cart"}]}}"#).unwrap();
            w.start_file("Platforms/snes.json", o).unwrap();
            w.write_all(br#"{"platform":{"category":"Console","name":"SNES","manufacturer":"Nintendo","year":1990}}"#).unwrap();
            w.finish().unwrap();
        }
        let s = summarise_zip(&buf).unwrap();
        assert_eq!(s.cores.len(), 1);
        assert_eq!(s.cores[0].id, "me.SNES");
        assert_eq!(s.platforms[0]["id"], "snes");
        let src = CustomSource { kind: SourceKind::Github, value: "me/snes".into(), prerelease: false };
        let item = to_inventory_item(&s.cores[0], "me", "snes", "https://x/y.zip", "2026-07-01", &src);
        assert_eq!(item["releases"][0]["core"]["metadata"]["date_release"], "2026-07-01");
        assert_eq!(item["releases"][0]["data"]["data_slots"][0]["name"], "Cart");
    }
}
