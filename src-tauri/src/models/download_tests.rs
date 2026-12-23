use super::*;
use crate::error::AppError;
use crate::models::catalog::{entry_downloaded, ModelAsset, ModelCatalogEntry};
use std::future::Future;

fn test_asset(sha256: &'static str, size_bytes: u64) -> ModelAsset {
    ModelAsset {
        url: "https://test.invalid/model.bin",
        sha256,
        size_bytes,
        file_name: "test-model.bin",
        variant_id: None,
        variant_label: None,
        recommended: false,
    }
}

fn assets_of(entry: &ModelCatalogEntry) -> Vec<&ModelAsset> {
    entry.assets.iter().collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

type FetchFuture = std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send>>;

fn fetch_writing(content: Vec<u8>) -> impl Fn(&'static str, PathBuf, ProgressCb) -> FetchFuture {
    move |_url, dest, on_progress| {
        let content = content.clone();
        Box::pin(async move {
            tokio::fs::write(&dest, &content).await?;
            on_progress(content.len() as u64);
            Ok(())
        })
    }
}

fn fetch_failing() -> impl Fn(&'static str, PathBuf, ProgressCb) -> FetchFuture {
    move |_url, _dest, _on_progress| {
        Box::pin(async move { Err(AppError::ModelDownload("connection reset".into())) })
    }
}

fn fetch_writing_partial_then_failing(
    content: Vec<u8>,
) -> impl Fn(&'static str, PathBuf, ProgressCb) -> FetchFuture {
    move |_url, dest, on_progress| {
        let content = content.clone();
        Box::pin(async move {
            tokio::fs::write(&dest, &content).await?;
            on_progress(content.len() as u64);
            Err(AppError::ModelDownload("connection reset".into()))
        })
    }
}

#[test]
fn one_file_is_downloaded_once_at_a_time() {
    let asset = ModelAsset {
        file_name: "claimed-once.bin",
        ..test_asset("irrelevant", 5)
    };
    let first = DownloadClaim::acquire(&[&asset]).unwrap();

    assert!(DownloadClaim::acquire(&[&asset]).is_err());
    drop(first);
    assert!(DownloadClaim::acquire(&[&asset]).is_ok());
}

#[tokio::test]
async fn is_asset_downloaded_false_when_file_missing() {
    let dir = tempfile::tempdir().unwrap();
    let asset = test_asset("irrelevant", 5);

    assert!(!is_asset_downloaded(dir.path(), &asset));
}

#[tokio::test]
async fn is_asset_downloaded_true_when_file_present_with_matching_size() {
    let dir = tempfile::tempdir().unwrap();
    let asset = test_asset("irrelevant", 5);
    tokio::fs::create_dir_all(models_dir(dir.path()))
        .await
        .unwrap();
    tokio::fs::write(asset_path(dir.path(), &asset), b"hello")
        .await
        .unwrap();

    assert!(is_asset_downloaded(dir.path(), &asset));
}

#[tokio::test]
async fn download_entry_verifies_and_renames_into_place_on_success() {
    let dir = tempfile::tempdir().unwrap();
    let content = b"a real whisper model, honest".to_vec();
    let hash = sha256_hex(&content);
    let asset = test_asset(Box::leak(hash.into_boxed_str()), content.len() as u64);
    let entry = ModelCatalogEntry {
        id: "test",
        task: "test",
        label: "Test",
        assets: Box::leak(vec![asset].into_boxed_slice()),
    };

    download_entry(
        fetch_writing(content.clone()),
        dir.path(),
        &assets_of(&entry),
        |_, _| {},
    )
    .await
    .unwrap();

    let final_path = asset_path(dir.path(), &entry.assets[0]);
    let on_disk = tokio::fs::read(&final_path).await.unwrap();
    assert_eq!(on_disk, content);
    assert!(entry_downloaded(dir.path(), &entry));
}

#[tokio::test]
async fn download_entry_supports_verified_assets_in_a_nested_bundle_directory() {
    let dir = tempfile::tempdir().unwrap();
    let content = b"tokenizer asset".to_vec();
    let hash = sha256_hex(&content);
    let asset = ModelAsset {
        url: "https://test.invalid/vocab.json",
        sha256: Box::leak(hash.into_boxed_str()),
        size_bytes: content.len() as u64,
        file_name: "nested-bundle/vocab.json",
        variant_id: None,
        variant_label: None,
        recommended: false,
    };
    let entry = ModelCatalogEntry {
        id: "nested-test",
        task: "transcription",
        label: "Nested test",
        assets: Box::leak(vec![asset].into_boxed_slice()),
    };

    download_entry(
        fetch_writing(content.clone()),
        dir.path(),
        &assets_of(&entry),
        |_, _| {},
    )
    .await
    .unwrap();

    assert_eq!(
        tokio::fs::read(asset_path(dir.path(), &entry.assets[0]))
            .await
            .unwrap(),
        content
    );
}

#[tokio::test]
async fn download_entry_rejects_sha_mismatch_and_leaves_no_file_at_final_path() {
    let dir = tempfile::tempdir().unwrap();
    let content = b"not what the catalog expects".to_vec();
    let entry = ModelCatalogEntry {
        id: "test",
        task: "test",
        label: "Test",
        assets: Box::leak(
            vec![test_asset(
                "0000000000000000000000000000000000000000000000000000000000000000",
                content.len() as u64,
            )]
            .into_boxed_slice(),
        ),
    };

    let err = download_entry(
        fetch_writing(content),
        dir.path(),
        &assets_of(&entry),
        |_, _| {},
    )
    .await
    .unwrap_err();

    assert!(matches!(err, AppError::ModelShaMismatch { .. }));
    assert!(!entry_downloaded(dir.path(), &entry));
    let final_path = asset_path(dir.path(), &entry.assets[0]);
    assert!(!final_path.exists());
    let temp_path = models_dir(dir.path()).join(format!("{}.part", entry.assets[0].file_name));
    assert!(
        !temp_path.exists(),
        "temp file must be cleaned up after a SHA mismatch"
    );
}

#[tokio::test]
async fn download_entry_propagates_network_failure_without_creating_final_file() {
    let dir = tempfile::tempdir().unwrap();
    let entry = ModelCatalogEntry {
        id: "test",
        task: "test",
        label: "Test",
        assets: Box::leak(vec![test_asset("irrelevant", 10)].into_boxed_slice()),
    };

    let err = download_entry(fetch_failing(), dir.path(), &assets_of(&entry), |_, _| {})
        .await
        .unwrap_err();

    assert!(matches!(err, AppError::ModelDownload(_)));
    assert!(!entry_downloaded(dir.path(), &entry));
}

#[tokio::test]
async fn interrupted_download_keeps_valid_partial_bytes_for_resume() {
    let dir = tempfile::tempdir().unwrap();
    let partial = b"resumable prefix".to_vec();
    let entry = ModelCatalogEntry {
        id: "test",
        task: "test",
        label: "Test",
        assets: Box::leak(vec![test_asset("irrelevant", 100)].into_boxed_slice()),
    };

    let err = download_entry(
        fetch_writing_partial_then_failing(partial.clone()),
        dir.path(),
        &assets_of(&entry),
        |_, _| {},
    )
    .await
    .unwrap_err();

    assert!(matches!(err, AppError::ModelDownload(_)));
    let temp_path = models_dir(dir.path()).join("test-model.bin.part");
    assert_eq!(tokio::fs::read(temp_path).await.unwrap(), partial);
}

#[tokio::test]
async fn complete_partial_is_verified_and_promoted_without_an_eof_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let content = b"complete bytes awaiting verification".to_vec();
    let hash = sha256_hex(&content);
    let asset = test_asset(Box::leak(hash.into_boxed_str()), content.len() as u64);
    let entry = ModelCatalogEntry {
        id: "test",
        task: "test",
        label: "Test",
        assets: Box::leak(vec![asset].into_boxed_slice()),
    };
    let model_dir = models_dir(dir.path());
    tokio::fs::create_dir_all(&model_dir).await.unwrap();
    tokio::fs::write(model_dir.join("test-model.bin.part"), &content)
        .await
        .unwrap();

    download_entry(
        |_url, _dest, _progress| async {
            panic!("a complete partial must not issue an EOF range request")
        },
        dir.path(),
        &assets_of(&entry),
        |_, _| {},
    )
    .await
    .unwrap();

    assert_eq!(
        tokio::fs::read(asset_path(dir.path(), &entry.assets[0]))
            .await
            .unwrap(),
        content
    );
    assert!(!model_dir.join("test-model.bin.part").exists());
}

#[test]
fn disk_preflight_counts_only_missing_bytes_after_partial_download() {
    assert_eq!(required_download_bytes(100, 0), 100);
    assert_eq!(required_download_bytes(100, 25), 75);
    assert_eq!(required_download_bytes(100, 100), 0);
    assert_eq!(required_download_bytes(100, 125), 100);
}

#[tokio::test]
async fn download_entry_skips_an_asset_that_is_already_downloaded() {
    let dir = tempfile::tempdir().unwrap();
    let already_present = test_asset("irrelevant-since-skipped", 5);
    std::fs::create_dir_all(models_dir(dir.path())).unwrap();
    std::fs::write(asset_path(dir.path(), &already_present), b"aaaaa").unwrap();
    let missing_content = b"the missing one".to_vec();
    let missing = ModelAsset {
        url: "https://test.invalid/missing.bin",
        sha256: Box::leak(sha256_hex(&missing_content).into_boxed_str()),
        size_bytes: missing_content.len() as u64,
        file_name: "missing.bin",
        variant_id: None,
        variant_label: None,
        recommended: false,
    };

    // A fetch that errors if invoked for the already-downloaded asset,
    // proving it was skipped rather than re-fetched.
    let missing_content_cl = missing_content.clone();
    let fetch = move |url: &'static str, dest: PathBuf, on_progress: ProgressCb| {
        let missing_content = missing_content_cl.clone();
        Box::pin(async move {
            if url.ends_with("model.bin") {
                panic!("already-downloaded asset must not be re-fetched");
            }
            tokio::fs::write(&dest, &missing_content).await?;
            on_progress(missing_content.len() as u64);
            Ok(())
        }) as FetchFuture
    };

    download_entry(fetch, dir.path(), &[&already_present, &missing], |_, _| {})
        .await
        .unwrap();

    assert_eq!(
        std::fs::read(asset_path(dir.path(), &already_present)).unwrap(),
        b"aaaaa",
        "the already-downloaded asset's bytes must be untouched"
    );
    assert!(is_asset_downloaded(dir.path(), &missing));
}

#[tokio::test]
async fn download_model_rejects_unknown_id() {
    let dir = tempfile::tempdir().unwrap();

    let err = download_model(dir.path(), "not-a-real-model", |_, _| {})
        .await
        .unwrap_err();

    assert!(matches!(err, AppError::ModelCatalogNotFound(_)));
}

#[tokio::test]
async fn download_entry_reports_fractions_proportional_to_each_assets_share() {
    let dir = tempfile::tempdir().unwrap();
    let content_a = vec![0u8; 10];
    let content_b = vec![1u8; 30];
    let hash_a = sha256_hex(&content_a);
    let hash_b = sha256_hex(&content_b);
    let asset_a = ModelAsset {
        url: "https://test.invalid/a.bin",
        sha256: Box::leak(hash_a.into_boxed_str()),
        size_bytes: content_a.len() as u64,
        file_name: "a.bin",
        variant_id: None,
        variant_label: None,
        recommended: false,
    };
    let asset_b = ModelAsset {
        url: "https://test.invalid/b.bin",
        sha256: Box::leak(hash_b.into_boxed_str()),
        size_bytes: content_b.len() as u64,
        file_name: "b.bin",
        variant_id: None,
        variant_label: None,
        recommended: false,
    };
    let entry = ModelCatalogEntry {
        id: "bundle",
        task: "test",
        label: "Bundle",
        assets: Box::leak(vec![asset_a, asset_b].into_boxed_slice()),
    };

    let content_a_for_fetch = content_a.clone();
    let content_b_for_fetch = content_b.clone();
    let fetch = move |url: &'static str, dest: PathBuf, on_progress: ProgressCb| {
        let content = if url.ends_with("a.bin") {
            content_a_for_fetch.clone()
        } else {
            content_b_for_fetch.clone()
        };
        Box::pin(async move {
            tokio::fs::write(&dest, &content).await?;
            on_progress(content.len() as u64);
            Ok(())
        })
    };

    let fractions: Arc<std::sync::Mutex<Vec<f64>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
    let fractions_cl = Arc::clone(&fractions);

    download_entry(fetch, dir.path(), &assets_of(&entry), move |f, stage| {
        if stage == DownloadStage::Downloading {
            fractions_cl.lock().unwrap().push(f);
        }
    })
    .await
    .unwrap();

    // Total is 40 bytes; asset a (10 bytes) completing in one chunk reports
    // 10/40, then asset b (30 bytes) completing reports (10+30)/40 = 1.0.
    let observed = fractions.lock().unwrap().clone();
    assert_eq!(observed, vec![0.25, 1.0]);
}

// Hashing a multi-hundred-megabyte model takes long enough after the last
// byte lands that the UI has to be able to tell the two apart.
#[tokio::test]
async fn download_entry_reports_a_verifying_stage_once_an_assets_bytes_are_complete() {
    let dir = tempfile::tempdir().unwrap();
    let content = b"a real whisper model, honest".to_vec();
    let hash = sha256_hex(&content);
    let entry = ModelCatalogEntry {
        id: "test",
        task: "test",
        label: "Test",
        assets: Box::leak(
            vec![test_asset(
                Box::leak(hash.into_boxed_str()),
                content.len() as u64,
            )]
            .into_boxed_slice(),
        ),
    };

    let observed: Arc<std::sync::Mutex<Vec<(f64, DownloadStage)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed_cl = Arc::clone(&observed);

    download_entry(
        fetch_writing(content),
        dir.path(),
        &assets_of(&entry),
        move |fraction, stage| {
            observed_cl.lock().unwrap().push((fraction, stage));
        },
    )
    .await
    .unwrap();

    assert_eq!(
        observed.lock().unwrap().clone(),
        vec![
            (1.0, DownloadStage::Downloading),
            (1.0, DownloadStage::Verifying),
        ]
    );
}

#[test]
fn throttled_coalesces_intermediate_download_updates() {
    let observed: Arc<std::sync::Mutex<Vec<(f64, DownloadStage)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed_cl = Arc::clone(&observed);
    let sink = throttled(move |fraction, stage| {
        observed_cl.lock().unwrap().push((fraction, stage));
    });

    // 0.001 apart: only the first crosses the emit threshold from nothing.
    for step in 0..=6 {
        sink(f64::from(step) / 1000.0, DownloadStage::Downloading);
    }

    assert_eq!(
        observed.lock().unwrap().clone(),
        vec![
            (0.0, DownloadStage::Downloading),
            (0.005, DownloadStage::Downloading),
        ]
    );
}

#[test]
fn throttled_always_forwards_the_verifying_stage() {
    let observed: Arc<std::sync::Mutex<Vec<(f64, DownloadStage)>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed_cl = Arc::clone(&observed);
    let sink = throttled(move |fraction, stage| {
        observed_cl.lock().unwrap().push((fraction, stage));
    });

    sink(0.999, DownloadStage::Downloading);
    sink(1.0, DownloadStage::Verifying);

    assert_eq!(
        observed.lock().unwrap().clone(),
        vec![
            (0.999, DownloadStage::Downloading),
            (1.0, DownloadStage::Verifying),
        ]
    );
}

#[tokio::test]
async fn download_model_rejects_unknown_diarization_variant_id() {
    let dir = tempfile::tempdir().unwrap();

    let err = download_model(dir.path(), "diarization-not-a-real-variant", |_, _| {})
        .await
        .unwrap_err();

    assert!(matches!(err, AppError::ModelCatalogNotFound(_)));
}

#[tokio::test]
async fn a_server_that_goes_silent_ends_the_download_and_keeps_what_came() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/model.bin", server.local_addr().unwrap());
    let _silent = tokio::spawn(async move {
        let (mut connection, _) = server.accept().await.unwrap();
        let _ = connection.read(&mut [0; 1024]).await;
        connection
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhalf")
            .await
            .unwrap();
        std::future::pending::<()>().await;
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("model.part");

    let fetched = fetch_within(
        Duration::from_millis(200),
        &url,
        dest.clone(),
        Box::new(|_| {}),
    );
    let outcome = tokio::time::timeout(Duration::from_secs(10), fetched).await;

    let error = outcome.expect("the download ends by itself").unwrap_err();
    assert!(matches!(error, AppError::ModelDownload(_)));
    assert_eq!(std::fs::read(dest).unwrap(), b"half");
}
