//! Audio ingestion: normalize any audio or video file to 16 kHz mono f32 PCM.
//!
//! macOS decodes the formats it plays; ffmpeg, when installed, decodes the
//! rest. ffmpeg writes raw PCM to stdout (pipe:1), which is converted directly
//! to normalized samples.

use crate::error::{AppError, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "macos")]
mod native;

/// Whisper's required input rate.
pub const SAMPLE_RATE: u32 = 16_000;

/// Resolve the ffmpeg binary, searching PATH first, then common Homebrew
/// locations.  GUI apps on macOS inherit a minimal PATH that doesn't include
/// Homebrew's prefix, so a bare `Command::new("ffmpeg")` fails despite ffmpeg
/// being installed.
fn resolve_ffmpeg() -> PathBuf {
    let name = "ffmpeg";

    // Walk PATH manually (no dependency on the `which` crate).
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }

    // Homebrew prefixes (Apple Silicon → Intel order).
    for candidate in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return p;
        }
    }

    // Fall back to bare name so Command::new produces a clear NotFound error.
    PathBuf::from(name)
}

/// Every protocol ffmpeg may open: local input plus the stdout pipe.
const LOCAL_FFMPEG_PROTOCOLS: &str = "file,pipe";

/// Run ffmpeg to produce 16 kHz mono raw PCM in memory from `input`.
/// Returns raw s16le bytes for direct sample conversion.
pub fn normalize_to_memory(input: &Path) -> Result<Vec<u8>> {
    let output = Command::new(resolve_ffmpeg())
        // A crafted playlist or container may reference remote URLs; only
        // local files may ever be opened on behalf of a user-selected source.
        .args(["-protocol_whitelist", LOCAL_FFMPEG_PROTOCOLS, "-i"])
        .arg(input)
        .args([
            "-vn", // drop any video stream
            "-ac", "1", // mono
            "-ar", "16000", // 16 kHz
            "-f", "s16le", "pipe:1",
        ])
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::FfmpegMissing
            } else {
                AppError::Ffmpeg(e.to_string())
            }
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // ffmpeg is verbose; surface only the tail, which carries the reason.
        let tail: String = stderr.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
        return Err(AppError::Ffmpeg(tail));
    }

    Ok(output.stdout)
}

/// Convert ffmpeg's canonical mono s16le output directly to normalized f32.
/// Reject an incomplete final sample instead of silently dropping it.
pub fn decode_pcm_s16le(data: &[u8]) -> Result<Vec<f32>> {
    if !data.len().is_multiple_of(2) {
        return Err(AppError::Audio(format!(
            "raw s16le audio is truncated ({} bytes)",
            data.len()
        )));
    }
    Ok(data
        .chunks_exact(2)
        .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]) as f32 / i16::MAX as f32)
        .collect())
}

/// Decode `input`: macOS first, ffmpeg for what macOS cannot read.
pub fn load_samples(input: &Path) -> Result<Vec<f32>> {
    #[cfg(target_os = "macos")]
    let native_error = match native::load_samples(input) {
        Ok(samples) => return Ok(samples),
        Err(error) => error,
    };
    let decoded = normalize_to_memory(input);
    #[cfg(target_os = "macos")]
    let decoded = decoded.map_err(|error| {
        log::info!("AVFoundation could not decode the file: {native_error}");
        with_native_reason(error, &native_error)
    });
    decode_pcm_s16le(&decoded?)
}

/// Without ffmpeg only macOS knows what is wrong with the file.
#[cfg(target_os = "macos")]
fn with_native_reason(error: AppError, native: &AppError) -> AppError {
    match (error, native) {
        (error @ AppError::FfmpegMissing, AppError::Audio(reason)) => {
            AppError::Audio(format!("{reason}. {error}"))
        }
        (error, _) => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_pcm_s16le_converts_raw_little_endian_samples_directly() {
        let source = [i16::MIN, -16_384, 0, 16_384, i16::MAX];
        let bytes: Vec<u8> = source
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();

        let decoded = decode_pcm_s16le(&bytes).expect("valid raw s16le decodes");

        let expected: Vec<f32> = source
            .iter()
            .map(|sample| *sample as f32 / i16::MAX as f32)
            .collect();
        assert_eq!(decoded, expected);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn without_ffmpeg_the_error_says_what_macos_found() {
        let native = AppError::Audio("macOS found no audio track in this file".into());

        let missing = with_native_reason(AppError::FfmpegMissing, &native).to_string();
        assert!(missing.contains("no audio track"), "{missing}");
        assert!(missing.contains("brew install ffmpeg"), "{missing}");

        let failed = with_native_reason(AppError::Ffmpeg("Invalid data".into()), &native);
        assert!(matches!(failed, AppError::Ffmpeg(_)));
    }

    #[test]
    fn ffmpeg_protocols_exclude_every_network_transport() {
        assert_eq!(LOCAL_FFMPEG_PROTOCOLS, "file,pipe");
    }

    #[test]
    fn decode_pcm_s16le_rejects_a_trailing_odd_byte() {
        let error = decode_pcm_s16le(&[0x00, 0x80, 0xff])
            .expect_err("an incomplete i16 sample must not be truncated silently");

        assert!(matches!(error, AppError::Audio(_)));
    }
}
