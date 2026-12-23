//! Decoding through AVFoundation, which reads every format macOS plays
//! (MP3, M4A, WAV, FLAC, MP4, MOV) without an external program.

use super::SAMPLE_RATE;
use crate::error::{AppError, Result};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVAssetReferenceRestrictions,
    AVMediaTypeAudio, AVURLAsset, AVURLAssetPreferPreciseDurationAndTimingKey,
    AVURLAssetReferenceRestrictionsKey,
};
use objc2_avf_audio::{
    AVFormatIDKey, AVLinearPCMBitDepthKey, AVLinearPCMIsBigEndianKey, AVLinearPCMIsFloatKey,
    AVLinearPCMIsNonInterleaved, AVSampleRateKey,
};
use objc2_core_media::CMSampleBuffer;
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSString, NSURL};
use std::path::Path;
use std::ptr::NonNull;

const LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");

/// The first audio track of `input` as 16 kHz mono samples.
pub(super) fn load_samples(input: &Path) -> Result<Vec<f32>> {
    let path = input
        .to_str()
        .ok_or_else(|| AppError::Audio("the file path is not valid UTF-8".into()))?;
    let reader = open_reader(path)?;
    let mut samples = Vec::new();
    // SAFETY: the reader and its output are used on this thread only.
    let status = unsafe {
        if !reader.0.startReading() {
            return Err(reader_error(&reader.0));
        }
        while autoreleasepool(|_| match reader.1.copyNextSampleBuffer() {
            Some(buffer) => append_samples(&buffer, &mut samples).map(|()| true),
            None => Ok(false),
        })? {}
        reader.0.status()
    };
    // A damaged file ends the same way as a finished one, except for the status.
    if status != AVAssetReaderStatus::Completed {
        return Err(reader_error(&reader.0));
    }
    Ok(samples)
}

type Reader = (Retained<AVAssetReader>, Retained<AVAssetReaderTrackOutput>);

fn open_reader(path: &str) -> Result<Reader> {
    // SAFETY: the keys are AVFoundation's constants, and every value has the
    // number type that its key documents.
    unsafe {
        let options = dictionary(&[
            (
                AVURLAssetReferenceRestrictionsKey,
                NSNumber::new_usize(AVAssetReferenceRestrictions::ForbidAll.0),
            ),
            // Without it the length of AAC, Opus and VBR MP3 files is a guess,
            // and reading silently stops at that guess.
            (
                AVURLAssetPreferPreciseDurationAndTimingKey,
                NSNumber::new_bool(true),
            ),
        ]);
        let asset = AVURLAsset::URLAssetWithURL_options(
            &NSURL::fileURLWithPath(&NSString::from_str(path)),
            Some(&options),
        );
        let audio = AVMediaTypeAudio
            .ok_or_else(|| AppError::Audio("AVFoundation has no audio media type".into()))?;
        // The replacement is asynchronous, and this already runs off the main thread.
        #[allow(deprecated)]
        let track = asset
            .tracksWithMediaType(audio)
            .firstObject()
            .ok_or_else(|| AppError::Audio("macOS found no audio track in this file".into()))?;
        let format = dictionary(&[
            (key(AVFormatIDKey)?, NSNumber::new_u32(LINEAR_PCM)),
            (key(AVSampleRateKey)?, NSNumber::new_u32(SAMPLE_RATE)),
            (key(AVLinearPCMBitDepthKey)?, NSNumber::new_u32(32)),
            (key(AVLinearPCMIsFloatKey)?, NSNumber::new_bool(true)),
            (key(AVLinearPCMIsBigEndianKey)?, NSNumber::new_bool(false)),
            (key(AVLinearPCMIsNonInterleaved)?, NSNumber::new_bool(false)),
        ]);
        let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(
            &track,
            Some(&format),
        );
        output.setAlwaysCopiesSampleData(false);
        let reader = AVAssetReader::assetReaderWithAsset_error(&asset).map_err(ns_error)?;
        if !reader.canAddOutput(&output) {
            return Err(AppError::Audio("macOS cannot convert this audio".into()));
        }
        reader.addOutput(&output);
        Ok((reader, output))
    }
}

/// Mixes the channels here because AVFoundation's own mix is 3 dB louder.
fn append_samples(buffer: &CMSampleBuffer, samples: &mut Vec<f32>) -> Result<()> {
    // SAFETY: `interleaved` has room for every copied byte, and any bit
    // pattern is a valid `f32`.
    let (interleaved, frames) = unsafe {
        let Some(block) = buffer.data_buffer() else {
            return Ok(());
        };
        let mut interleaved = vec![0.0_f32; block.data_length() / size_of::<f32>()];
        let bytes = interleaved.len() * size_of::<f32>();
        let destination = NonNull::from(interleaved.as_mut_slice()).cast();
        match block.copy_data_bytes(0, bytes, destination) {
            0 => (interleaved, buffer.num_samples().max(1) as usize),
            status => return Err(AppError::Audio(format!("macOS audio error {status}"))),
        }
    };
    let channels = (interleaved.len() / frames).max(1);
    samples.extend(
        interleaved
            .chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() / channels as f32),
    );
    Ok(())
}

fn dictionary(
    entries: &[(&NSString, Retained<NSNumber>)],
) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<&NSString> = entries.iter().map(|(key, _)| *key).collect();
    let values: Vec<&AnyObject> = entries.iter().map(|(_, value)| value.as_ref()).collect();
    NSDictionary::from_slices(&keys, &values)
}

fn key(key: Option<&'static NSString>) -> Result<&'static NSString> {
    key.ok_or_else(|| AppError::Audio("AVFoundation lacks an audio format key".into()))
}

fn reader_error(reader: &AVAssetReader) -> AppError {
    // SAFETY: a plain property read.
    unsafe { reader.error() }.map_or_else(
        || AppError::Audio("macOS stopped reading this file".into()),
        ns_error,
    )
}

fn ns_error(error: Retained<NSError>) -> AppError {
    AppError::Audio(error.localizedDescription().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_stereo_wav(path: &Path, seconds: u32) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for index in 0..48_000 * seconds {
            let phase = index as f32 * 440.0 * std::f32::consts::TAU / 48_000.0;
            let value = (phase.sin() * 0.5 * i16::MAX as f32) as i16;
            writer.write_sample(value).unwrap();
            writer.write_sample(value).unwrap();
        }
        writer.finalize().unwrap();
    }

    #[test]
    fn a_stereo_48_khz_file_becomes_16_khz_mono_at_the_same_level() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        write_stereo_wav(&path, 2);

        let samples = load_samples(&path).expect("macOS decodes WAV");

        assert!(samples.len().abs_diff(32_000) < 200, "{}", samples.len());
        let middle = &samples[8_000..24_000];
        let rms = (middle.iter().map(|s| s * s).sum::<f32>() / middle.len() as f32).sqrt();
        assert!((rms - 0.3536).abs() < 0.02, "{rms}");
    }

    #[test]
    fn a_file_without_audio_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.mp3");
        std::fs::write(&path, "not audio at all").unwrap();

        assert!(matches!(load_samples(&path), Err(AppError::Audio(_))));
    }

    #[test]
    fn a_file_with_an_unknown_length_is_read_to_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let (wav, aac) = (dir.path().join("a.wav"), dir.path().join("a.aac"));
        // Noise, then silence: a length guessed from the first bytes is short.
        write_stereo_wav(&wav, 0);
        let mut writer = hound::WavWriter::append(&wav).unwrap();
        let mut noise = 1_u32;
        for index in 0..48_000 * 2 * 22 {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let loud = index < 48_000 * 2 * 5;
            writer
                .write_sample(if loud { (noise >> 17) as i16 } else { 0 })
                .unwrap();
        }
        writer.finalize().unwrap();
        let converted = std::process::Command::new("/usr/bin/afconvert")
            .args(["-f", "adts", "-d", "aac", "-s", "3"])
            .args([&wav, &aac])
            .status()
            .unwrap();
        assert!(converted.success());

        let samples = load_samples(&aac).expect("macOS decodes AAC");

        assert!(
            samples.len().abs_diff(22 * 16_000) < 3_200,
            "{}",
            samples.len()
        );
    }
}
