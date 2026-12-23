//! Model download: fetch from a known URL, verify SHA-256, and mark ready
//! only on success. The catalog's verified URLs and hashes live in `catalog`.

use crate::error::{AppError, Result};
use sha2::{Digest, Sha256};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use super::catalog::{asset_path, is_asset_downloaded, models_dir, ModelAsset};

/// Reports bytes downloaded so far for one asset.
type ProgressCb = Box<dyn Fn(u64) + Send + Sync>;

fn required_download_bytes(expected: u64, partial: u64) -> u64 {
    if partial <= expected {
        expected - partial
    } else {
        expected
    }
}

fn ensure_download_space(dir: &Path, required: u64) -> Result<()> {
    let available = fs2::available_space(dir)?;
    if available < required {
        return Err(AppError::ModelDownload(format!(
            "not enough free disk space: model needs {} more bytes, but only {available} bytes are available",
            required
        )));
    }
    Ok(())
}

/// Which part of a download the reported fraction belongs to. Hashing a
/// multi-hundred-megabyte model runs long after its last byte arrives, so the
/// two phases are reported separately rather than as one "downloading" span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStage {
    Downloading,
    Verifying,
}

use serde::Serialize;

/// Download every asset in `assets` that is not already present, verify each
/// against its known SHA-256, and only then rename it into place. An asset
/// already downloaded (matching size on disk) is skipped without a network
/// call — this lets a variant download share an already-fetched shared asset
/// (e.g. the diarization segmentation model) with a sibling variant. `fetch`
/// is injected so tests never hit the real network: it must write the bytes
/// it fetched to `dest` and call `on_progress(downloaded, total)` as they
/// arrive.
async fn download_entry<F, Fut>(
    fetch: F,
    app_support_dir: &Path,
    assets: &[&ModelAsset],
    on_progress: impl Fn(f64, DownloadStage) + Send + Sync + 'static,
) -> Result<()>
where
    F: Fn(&'static str, PathBuf, ProgressCb) -> Fut,
    Fut: Future<Output = Result<()>>,
{
    let dir = models_dir(app_support_dir);
    tokio::fs::create_dir_all(&dir).await?;

    let total: u64 = assets.iter().map(|a| a.size_bytes).sum::<u64>().max(1);
    let done_before = Arc::new(AtomicU64::new(0));
    let on_progress = Arc::new(on_progress);

    for asset in assets {
        if is_asset_downloaded(app_support_dir, asset) {
            done_before.fetch_add(asset.size_bytes, Ordering::Relaxed);
            on_progress(
                (done_before.load(Ordering::Relaxed) as f64 / total as f64).min(1.0),
                DownloadStage::Downloading,
            );
            continue;
        }

        let final_path = asset_path(app_support_dir, asset);
        let temp_path = dir.join(format!("{}.part", asset.file_name));
        if let Some(parent) = temp_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        if let Some(parent) = final_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let mut partial_size = tokio::fs::metadata(&temp_path)
            .await
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        if partial_size > asset.size_bytes {
            tokio::fs::remove_file(&temp_path).await?;
            partial_size = 0;
        }
        if partial_size == asset.size_bytes {
            let completed = done_before.load(Ordering::Relaxed) + asset.size_bytes;
            on_progress(
                (completed as f64 / total as f64).min(1.0),
                DownloadStage::Verifying,
            );
            if hash_file(&temp_path).await? == asset.sha256 {
                tokio::fs::rename(&temp_path, &final_path).await?;
                done_before.fetch_add(asset.size_bytes, Ordering::Relaxed);
                continue;
            }
            tokio::fs::remove_file(&temp_path).await?;
            partial_size = 0;
        }
        ensure_download_space(
            &dir,
            required_download_bytes(asset.size_bytes, partial_size),
        )?;

        let done_before_cl = Arc::clone(&done_before);
        let on_progress_cl = Arc::clone(&on_progress);
        let asset_size = asset.size_bytes;
        let progress_cb: ProgressCb = Box::new(move |downloaded| {
            let base = done_before_cl.load(Ordering::Relaxed);
            let fraction = (base + downloaded.min(asset_size)) as f64 / total as f64;
            on_progress_cl(fraction.min(1.0), DownloadStage::Downloading);
        });

        fetch(asset.url, temp_path.clone(), progress_cb).await?;

        let fetched = done_before.load(Ordering::Relaxed) + asset.size_bytes;
        on_progress(
            (fetched as f64 / total as f64).min(1.0),
            DownloadStage::Verifying,
        );

        let hash = hash_file(&temp_path).await?;
        if hash != asset.sha256 {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(AppError::ModelShaMismatch {
                expected: asset.sha256.to_string(),
                actual: hash,
            });
        }

        tokio::fs::rename(&temp_path, &final_path).await?;
        done_before.fetch_add(asset.size_bytes, Ordering::Relaxed);
    }

    Ok(())
}

/// How long a server may stay silent. Without it a lost connection keeps the
/// download, and the claim on its file, until the app is closed.
const SILENCE_LIMIT: Duration = Duration::from_secs(60);

async fn http_fetch(url: &'static str, dest: PathBuf, on_progress: ProgressCb) -> Result<()> {
    fetch_within(SILENCE_LIMIT, url, dest, on_progress).await
}

pub(super) async fn fetch_within(
    silence_limit: Duration,
    url: &str,
    dest: PathBuf,
    on_progress: ProgressCb,
) -> Result<()> {
    use futures_util::StreamExt;
    use reqwest::header::RANGE;
    use tokio::io::AsyncWriteExt;

    let existing = tokio::fs::metadata(&dest)
        .await
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let client = reqwest::Client::builder()
        .connect_timeout(silence_limit)
        .read_timeout(silence_limit)
        .build()
        .map_err(|e| AppError::ModelDownload(e.to_string()))?;
    let mut request = client.get(url);
    if existing > 0 {
        request = request.header(RANGE, format!("bytes={existing}-"));
    }
    let resp = request
        .send()
        .await
        .map_err(|e| AppError::ModelDownload(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(AppError::ModelDownload(format!("HTTP {}", resp.status())));
    }
    let resumed = existing > 0 && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let mut options = tokio::fs::OpenOptions::new();
    options.create(true).write(true);
    if resumed {
        options.append(true);
    } else {
        options.truncate(true);
    }
    let mut file = options.open(&dest).await?;
    let mut stream = resp.bytes_stream();
    let mut downloaded = if resumed { existing } else { 0 };
    on_progress(downloaded);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| AppError::ModelDownload(e.to_string()))?;
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        on_progress(downloaded);
    }
    file.flush().await?;
    Ok(())
}

/// Forward a progress update only when it tells the caller something new: a
/// stage change, or at least half a percent of transfer since the last one. A
/// near-gigabyte download arrives in tens of thousands of network chunks, and
/// relaying every one of them floods whatever sink is on the other side.
fn throttled(
    sink: impl Fn(f64, DownloadStage) + Send + Sync + 'static,
) -> impl Fn(f64, DownloadStage) + Send + Sync + 'static {
    const MIN_PERMILLE_STEP: u64 = 5;
    let last_permille = AtomicU64::new(u64::MAX);
    move |fraction, stage| {
        let permille = (fraction * 1000.0).round() as u64;
        if stage == DownloadStage::Downloading
            && permille.abs_diff(last_permille.load(Ordering::Relaxed)) < MIN_PERMILLE_STEP
        {
            return;
        }
        last_permille.store(permille, Ordering::Relaxed);
        sink(fraction, stage);
    }
}

/// Files being downloaded now. Variants share assets, and two downloads would
/// write into the same partial file.
static RUNNING: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

struct DownloadClaim(Vec<&'static str>);

impl DownloadClaim {
    fn acquire(assets: &[&ModelAsset]) -> Result<Self> {
        let files: Vec<_> = assets.iter().map(|asset| asset.file_name).collect();
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        if files.iter().any(|file| running.contains(file)) {
            return Err(AppError::ModelDownload(
                "this model is already being downloaded".into(),
            ));
        }
        running.extend(&files);
        Ok(Self(files))
    }
}

impl Drop for DownloadClaim {
    fn drop(&mut self) {
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        running.retain(|file| !self.0.contains(file));
    }
}

/// Download the target `id` resolves to for real, over HTTPS. For a variant
/// id, this fetches whichever of the shared asset or the variant's own asset
/// is not already present.
pub async fn download_model(
    app_support_dir: &Path,
    id: &str,
    on_progress: impl Fn(f64, DownloadStage) + Send + Sync + 'static,
) -> Result<()> {
    let target = super::catalog::resolve_catalog_target(id)
        .ok_or_else(|| AppError::ModelCatalogNotFound(id.to_string()))?;
    let assets = target.download_assets();
    let _claim = DownloadClaim::acquire(&assets)?;
    download_entry(http_fetch, app_support_dir, &assets, throttled(on_progress)).await
}

async fn hash_file(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        let mut file = std::fs::File::open(&path)?;
        let mut hasher = Sha256::new();
        std::io::copy(&mut file, &mut hasher)?;
        Ok(format!("{:x}", hasher.finalize()))
    })
    .await
    .map_err(|e| AppError::ModelDownload(e.to_string()))?
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
