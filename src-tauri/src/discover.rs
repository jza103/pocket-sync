//! Helps find unofficial cores: forks of a core's repository and other
//! GitHub repositories that look like Analogue Pocket cores, keeping only
//! ones that have a release with a .zip to install.
//!
//! Results only live in memory (nothing is written to disk, so nothing ends
//! up on the card) and are reused for 30 minutes to stay inside GitHub's
//! 60-requests-an-hour limit for people without a token.

use log::{info, warn};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
/// How many candidate repos get their releases checked per search.
const MAX_RELEASE_CHECKS: usize = 12;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredRepo {
    full_name: String,
    description: Option<String>,
    stars: u64,
    pushed_at: Option<String>,
    is_fork: bool,
    /// "fork" (a fork of the core you were looking at) or "search".
    found_by: &'static str,
    release_name: Option<String>,
    release_date: Option<String>,
    prerelease: bool,
    zip_name: Option<String>,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverResult {
    repos: Vec<DiscoveredRepo>,
    /// Candidates that weren't checked for releases because of the limit.
    unchecked: usize,
    warning: Option<String>,
}

#[derive(Deserialize)]
struct GhRepo {
    full_name: String,
    description: Option<String>,
    #[serde(default)]
    stargazers_count: u64,
    pushed_at: Option<String>,
    #[serde(default)]
    fork: bool,
    #[serde(default)]
    archived: bool,
}

#[derive(Deserialize)]
struct GhSearch {
    items: Vec<GhRepo>,
}

#[derive(Deserialize)]
struct GhRelease {
    name: Option<String>,
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    #[serde(default)]
    download_count: u64,
}

static CACHE: Lazy<Mutex<HashMap<String, (Instant, DiscoverResult)>>> =
    Lazy::new(Default::default);

fn api_base() -> String {
    std::env::var("POCKET_MANAGER_GITHUB_API").unwrap_or_else(|_| "https://api.github.com".into())
}

struct Gh {
    client: reqwest::Client,
    token: Option<String>,
}

enum GhError {
    RateLimited,
    Other(String),
}

impl Gh {
    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, GhError> {
        let mut req = self
            .client
            .get(format!("{}{path}", api_base()))
            .header("Accept", "application/vnd.github+json");
        if let Some(t) = &self.token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        let resp = req.send().await.map_err(|e| GhError::Other(e.to_string()))?;
        match resp.status().as_u16() {
            200 => resp.json().await.map_err(|e| GhError::Other(e.to_string())),
            403 | 429 => Err(GhError::RateLimited),
            s => Err(GhError::Other(format!("GitHub returned HTTP {s} for {path}"))),
        }
    }
}

fn is_pocket_zip(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".zip") && !n.contains("source") && !n.contains("mister") && !n.contains("src")
}

/// Search terms for a core: its platform ids plus "pocket"/"openfpga".
fn search_query(terms: &[String]) -> String {
    let words: Vec<String> = terms
        .iter()
        .filter(|t| !t.is_empty())
        .map(|t| t.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect())
        .filter(|t: &String| !t.is_empty())
        .collect();
    format!("{} openfpga in:name,description,topics", words.join(" "))
}

const RATE_LIMIT: &str =
    "GitHub's hourly limit was reached, so some results may be missing. Add a GitHub token in Settings to raise the limit.";

/// Finds candidate repositories.
///
/// * `repo` (`owner/name`): the core whose forks to list.
/// * `terms`: words to search for (e.g. the platform id `snes`).
/// * `exclude`: repos already known (in the Library or in Core Sources).
#[bridge::command]
pub async fn discover_core_repos(
    repo: Option<String>,
    terms: Vec<String>,
    exclude: Vec<String>,
    github_token: Option<String>,
    force: Option<bool>,
) -> Result<DiscoverResult, String> {
    let key = format!("{repo:?}|{terms:?}");
    if !force.unwrap_or(false) {
        if let Some((at, cached)) = CACHE.lock().unwrap().get(&key) {
            if at.elapsed() < CACHE_TTL {
                return Ok(filter_excluded(cached.clone(), &exclude));
            }
        }
    }

    let gh = Gh {
        client: reqwest::Client::builder()
            .user_agent("pocket-manager")
            .build()
            .map_err(|e| e.to_string())?,
        token: github_token.filter(|t| !t.is_empty()),
    };

    let mut warning = None;
    let mut candidates: Vec<(GhRepo, &'static str)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(r) = &repo {
        seen.insert(r.to_lowercase());
    }

    if let Some(r) = &repo {
        match gh
            .get::<Vec<GhRepo>>(&format!("/repos/{r}/forks?sort=newest&per_page=100"))
            .await
        {
            Ok(forks) => {
                for f in forks {
                    if seen.insert(f.full_name.to_lowercase()) {
                        candidates.push((f, "fork"));
                    }
                }
            }
            Err(GhError::RateLimited) => warning = Some(RATE_LIMIT.to_string()),
            Err(GhError::Other(e)) => warn!("forks lookup failed: {e}"),
        }
    }

    if !terms.is_empty() && warning.is_none() {
        let q = search_query(&terms);
        let path = format!(
            "/search/repositories?q={}&sort=updated&per_page=30",
            urlencode(&q)
        );
        match gh.get::<GhSearch>(&path).await {
            Ok(found) => {
                for r in found.items {
                    if seen.insert(r.full_name.to_lowercase()) {
                        candidates.push((r, "search"));
                    }
                }
            }
            Err(GhError::RateLimited) => warning = Some(RATE_LIMIT.to_string()),
            Err(GhError::Other(e)) => warn!("repo search failed: {e}"),
        }
    }

    let excluded: HashSet<String> = exclude.iter().map(|e| e.to_lowercase()).collect();
    candidates.retain(|(r, _)| !r.archived && !excluded.contains(&r.full_name.to_lowercase()));
    // Most recently worked-on first: forks that were never changed sort last.
    candidates.sort_by(|a, b| b.0.pushed_at.cmp(&a.0.pushed_at));

    let unchecked = candidates.len().saturating_sub(MAX_RELEASE_CHECKS);
    let mut repos = Vec::new();
    for (r, found_by) in candidates.into_iter().take(MAX_RELEASE_CHECKS) {
        if warning.is_some() {
            break;
        }
        let releases = match gh
            .get::<Vec<GhRelease>>(&format!("/repos/{}/releases?per_page=10", r.full_name))
            .await
        {
            Ok(r) => r,
            Err(GhError::RateLimited) => {
                warning = Some(RATE_LIMIT.to_string());
                break;
            }
            Err(GhError::Other(e)) => {
                warn!("{e}");
                continue;
            }
        };
        let Some(rel) = releases
            .iter()
            .filter(|rel| !rel.draft)
            .find(|rel| rel.assets.iter().any(|a| is_pocket_zip(&a.name)))
        else {
            continue;
        };
        repos.push(DiscoveredRepo {
            full_name: r.full_name,
            description: r.description,
            stars: r.stargazers_count,
            pushed_at: r.pushed_at,
            is_fork: r.fork,
            found_by,
            release_name: Some(rel.name.clone().filter(|n| !n.is_empty()).unwrap_or(rel.tag_name.clone())),
            release_date: rel.published_at.as_deref().and_then(|d| d.get(..10)).map(String::from),
            prerelease: rel.prerelease,
            zip_name: rel.assets.iter().find(|a| is_pocket_zip(&a.name)).map(|a| a.name.clone()),
        });
    }

    info!("discover: {} repos with Pocket releases", repos.len());
    let result = DiscoverResult { repos, unchecked, warning };
    if result.warning.is_none() {
        CACHE.lock().unwrap().insert(key, (Instant::now(), result.clone()));
    }
    Ok(filter_excluded(result, &exclude))
}

fn filter_excluded(mut r: DiscoverResult, exclude: &[String]) -> DiscoverResult {
    let ex: HashSet<String> = exclude.iter().map(|e| e.to_lowercase()).collect();
    r.repos.retain(|x| !ex.contains(&x.full_name.to_lowercase()));
    r
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_zip_filters() {
        assert_eq!(search_query(&["snes".into()]), "snes openfpga in:name,description,topics");
        assert_eq!(urlencode("a b:c"), "a+b%3Ac");
        assert!(is_pocket_zip("agg23.SNES_1.0.zip"));
        assert!(!is_pocket_zip("Source code.zip"));
        assert!(!is_pocket_zip("snes_MiSTer.zip"));
        assert!(!is_pocket_zip("notes.txt"));
    }
}

// ---------- popularity ----------

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Popularity {
    /// "owner/repo" -> total downloads of the Pocket zips over all releases
    counts: HashMap<String, u64>,
    /// Repos not looked up this time (GitHub limit reached).
    unchecked: Vec<String>,
    warning: Option<String>,
}

const POPULARITY_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_POPULARITY_LOOKUPS: usize = 40;

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A few KB of download counts, kept for a day so opening the Cores page
/// doesn't use up GitHub's 60 lookups an hour.
fn popularity_file(info: &crate::host::HostInfo) -> std::path::PathBuf {
    info.data_dir.join("cache").join("popularity.json")
}

#[bridge::command]
pub async fn core_popularity(
    repos: Vec<String>,
    github_token: Option<String>,
    info: bridge::State<'_, crate::host::HostInfo>,
) -> Result<Popularity, String> {
    let path = popularity_file(&info);
    let mut cache: HashMap<String, (u64, u64)> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let now = now_secs();
    let mut out = Popularity::default();
    let mut todo = Vec::new();
    for r in repos {
        let r = r.trim().to_string();
        if r.split('/').count() != 2 || r.contains("..") {
            continue;
        }
        match cache.get(&r.to_lowercase()) {
            Some((count, at)) if now.saturating_sub(*at) < POPULARITY_TTL_SECS => {
                out.counts.insert(r, *count);
            }
            _ => todo.push(r),
        }
    }
    let gh = Gh {
        client: reqwest::Client::builder()
            .user_agent("pocket-manager")
            .build()
            .map_err(|e| e.to_string())?,
        token: github_token.filter(|t| !t.is_empty()),
    };
    let mut changed = false;
    let mut limited = false;
    for (i, r) in todo.iter().enumerate() {
        if limited || i >= MAX_POPULARITY_LOOKUPS {
            out.unchecked.push(r.clone());
            continue;
        }
        match gh.get::<Vec<GhRelease>>(&format!("/repos/{r}/releases?per_page=100")).await {
            Ok(releases) => {
                let count: u64 = releases
                    .iter()
                    .filter(|r| !r.draft)
                    .flat_map(|r| r.assets.iter())
                    .filter(|a| is_pocket_zip(&a.name))
                    .map(|a| a.download_count)
                    .sum();
                cache.insert(r.to_lowercase(), (count, now));
                out.counts.insert(r.clone(), count);
                changed = true;
            }
            Err(GhError::RateLimited) => {
                limited = true;
                out.unchecked.push(r.clone());
            }
            Err(GhError::Other(e)) => {
                log::warn!("popularity for {r}: {e}");
                out.unchecked.push(r.clone());
            }
        }
    }
    if limited {
        out.warning = Some(
            "GitHub's lookup limit was reached, so some cores have no download count yet. Add a GitHub token in Settings or try again later.".into(),
        );
    }
    if changed {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(&path, serde_json::to_string(&cache).unwrap_or_default());
    }
    Ok(out)
}
