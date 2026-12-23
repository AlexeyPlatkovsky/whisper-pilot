//! ADR-021: the app is local-only. The one permitted network path is the
//! user-initiated model download, so these checks fail if a second one appears.

use std::path::{Path, PathBuf};

const MANIFEST: &str = include_str!("../Cargo.toml");
const TAURI_CONFIG: &str = include_str!("../tauri.conf.json");
const NETWORK_MARKERS: [&str; 8] = [
    "reqwest",
    "ureq",
    "hyper::",
    "tungstenite",
    "std::net",
    "tokio::net",
    "TcpStream",
    "UdpSocket",
];

fn rust_sources(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("read source directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            rust_sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn only_the_model_downloader_uses_a_network_client() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sources = Vec::new();
    rust_sources(&root, &mut sources);

    let networked: Vec<_> = sources
        .iter()
        .filter(|path| {
            let source = std::fs::read_to_string(path).expect("read source");
            NETWORK_MARKERS.iter().any(|marker| source.contains(marker))
        })
        .map(|path| path.strip_prefix(&root).expect("source path").to_path_buf())
        // Its tests run a server on this machine and are not in the app.
        .filter(|path| path != Path::new("models/download_tests.rs"))
        .collect();

    assert_eq!(networked, [PathBuf::from("models/download.rs")]);
}

#[test]
fn the_manifest_declares_no_socket_credential_or_remote_plugin_dependency() {
    for dependency in [
        "tungstenite",
        "keyring",
        "tauri-plugin-http",
        "tauri-plugin-updater",
        "tauri-plugin-websocket",
    ] {
        assert!(!MANIFEST.contains(dependency), "unexpected {dependency}");
    }
}

#[test]
fn the_speaker_engine_is_built_without_its_own_downloader() {
    let engine = MANIFEST
        .lines()
        .find(|line| line.starts_with("speakrs = "))
        .expect("speakrs dependency");
    assert!(engine.contains("default-features = false"));
    assert!(!engine.contains("online"));
}

#[test]
fn the_webview_policy_permits_only_ipc_connections() {
    let config: serde_json::Value = serde_json::from_str(TAURI_CONFIG).expect("valid config");
    let policy = &config["app"]["security"]["csp"];

    assert_eq!(policy["default-src"], "'self'");
    assert_eq!(policy["connect-src"], "ipc: http://ipc.localhost");

    const LOCAL_SOURCES: [&str; 8] = [
        "'self'",
        "'none'",
        "'unsafe-inline'",
        "data:",
        "blob:",
        "asset:",
        "http://asset.localhost",
        "ipc:",
    ];
    for (directive, sources) in policy.as_object().expect("structured policy") {
        for source in sources.as_str().expect("directive sources").split(' ') {
            assert!(
                LOCAL_SOURCES.contains(&source) || source == "http://ipc.localhost",
                "{directive} permits the non-local source {source}"
            );
        }
    }
}
