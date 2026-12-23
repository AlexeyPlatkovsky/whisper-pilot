//! Qwen3-ASR GGUF inference through llama.cpp's MTMD audio path.

mod repetition;

use crate::error::{AppError, Result};
use crate::llm::SharedLlamaBackend;
use crate::transcribe::{self, Segment, Transcription, UNDETECTED_LANGUAGE};
use encoding_rs::UTF_8;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
use llama_cpp_2::mtmd::{
    mtmd_default_marker, MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputChunks, MtmdInputText,
};
use llama_cpp_2::sampling::LlamaSampler;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

const CONTEXT_TOKENS: u32 = 8_192;
const BATCH_TOKENS: u32 = 2_048;
const MAX_OUTPUT_TOKENS: i32 = 2_048;

/// Loaded text backbone plus audio projector. A decoder creates a fresh KV
/// context per bounded audio window; model weights and Metal allocations stay
/// cached for the selected ASR model.
pub struct QwenGgufAsrModel {
    /// Encoding mutates the projector context, and decodes share this model.
    mtmd: Mutex<MtmdContext>,
    model: LlamaModel,
    backend: Arc<SharedLlamaBackend>,
}

impl QwenGgufAsrModel {
    /// `paths` follow the catalog's asset order: text model, audio projector.
    pub(crate) fn load(paths: &[PathBuf], backend: Arc<SharedLlamaBackend>) -> Result<Self> {
        let [model_path, mmproj_path] = paths else {
            return Err(AppError::ModelLoad(
                "Qwen3-ASR GGUF requires a model and audio projector".into(),
            ));
        };
        let model =
            LlamaModel::load_from_file(backend.get()?, model_path, &LlamaModelParams::default())
                .map_err(|error| AppError::ModelLoad(format!("Qwen3-ASR GGUF model: {error}")))?;
        let mmproj = mmproj_path.to_str().ok_or_else(|| {
            AppError::ModelLoad("Qwen3-ASR projector path is not valid UTF-8".into())
        })?;
        let params = MtmdContextParams {
            use_gpu: true,
            print_timings: false,
            n_threads: available_threads(),
            ..MtmdContextParams::default()
        };
        let mtmd = MtmdContext::init_from_file(mmproj, &model, &params)
            .map_err(|error| AppError::ModelLoad(format!("Qwen3-ASR audio projector: {error}")))?;
        if !mtmd.support_audio() {
            return Err(AppError::ModelLoad(
                "Qwen3-ASR projector does not expose audio input".into(),
            ));
        }
        if mtmd.get_audio_sample_rate() != Some(crate::audio::SAMPLE_RATE) {
            return Err(AppError::ModelLoad(format!(
                "Qwen3-ASR projector requires {:?} Hz instead of {} Hz",
                mtmd.get_audio_sample_rate(),
                crate::audio::SAMPLE_RATE
            )));
        }
        Ok(Self {
            mtmd: Mutex::new(mtmd),
            model,
            backend,
        })
    }

    pub(crate) fn transcribe_window_with_context(
        &self,
        samples: &[f32],
        context: Option<&str>,
    ) -> Result<Transcription> {
        let bitmap = MtmdBitmap::from_audio_data(samples)
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR audio input: {error}")))?;
        let template = self
            .model
            .chat_template(None)
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR chat template: {error}")))?;
        let messages = qwen_messages(context)?;
        let prompt = self
            .model
            .apply_chat_template(&template, &messages, true)
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR prompt template: {error}")))?;
        let chunks = self
            .projector()?
            .tokenize(
                MtmdInputText {
                    text: prompt,
                    add_special: true,
                    parse_special: true,
                },
                &[&bitmap],
            )
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR tokenize: {error}")))?;

        let (mut output, looped) = self.generate(
            &chunks,
            LlamaSampler::greedy(),
            repetition::FIRST_PASS_TAIL_WORDS,
        )?;
        if looped {
            // Greedy decoding can get stuck on one word until the token limit.
            log::warn!("Qwen3-ASR repeated itself; decoding the window again with a penalty");
            let penalties = LlamaSampler::penalties(self.model.n_vocab(), 64, 1.1, 0.0, 0.0);
            let sampler = LlamaSampler::chain_simple([penalties, LlamaSampler::greedy()]);
            let second = repetition::SECOND_PASS_TAIL_WORDS;
            output = self.generate(&chunks, sampler, second)?.0;
        }
        if let Some(kept) = repetition::without_runaway_tail(&output) {
            output.truncate(kept.len());
        }

        Ok(protocol_output_to_transcription(&output, samples.len()))
    }

    /// One decode of an already tokenized window. Stops early, and says so, once the
    /// output ends in a repeated run of `stop_tail_words` words.
    fn generate(
        &self,
        chunks: &MtmdInputChunks,
        mut sampler: LlamaSampler,
        stop_tail_words: usize,
    ) -> Result<(String, bool)> {
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(CONTEXT_TOKENS))
            .with_n_batch(BATCH_TOKENS)
            .with_n_threads(available_threads());
        let mut context = self
            .model
            .new_context(self.backend.get()?, params)
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR context: {error}")))?;
        let initial_n_past = chunks
            .eval_chunks(
                &mut *self.projector()?,
                &mut context,
                0,
                0,
                BATCH_TOKENS as i32,
                true,
            )
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR audio decode: {error}")))?;

        let mut decoder = UTF_8.new_decoder();
        let mut output = String::new();
        let mut batch = LlamaBatch::new(1, 1);
        for generated in 0..MAX_OUTPUT_TOKENS {
            // `sample` also records the token for the samplers that look back.
            let token = sampler.sample(&context, -1);
            if self.model.vocab().is_eog(token) {
                break;
            }
            output.push_str(&crate::llm::token_text(&self.model, token, &mut decoder));
            if output.contains("<|im_end|>") || output.contains("<|endoftext|>") {
                break;
            }
            if let Some(keep) = repetition::stop_point(&output, stop_tail_words) {
                output.truncate(keep);
                return Ok((output, true));
            }
            batch.clear();
            batch
                .add(token, initial_n_past + generated, &[0], true)
                .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR batch: {error}")))?;
            context
                .decode(&mut batch)
                .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR decode: {error}")))?;
        }
        Ok((output, false))
    }

    /// Decode a whole recording. Each window gets the end of the text so far.
    pub(crate) fn transcribe_recording(
        &self,
        samples: &[f32],
        on_progress: impl FnMut(i32),
    ) -> Result<Transcription> {
        const LONGEST_WINDOW: usize = crate::audio::SAMPLE_RATE as usize * 30;
        let mut context = String::new();
        crate::recording_windows::transcribe_recording(
            samples,
            LONGEST_WINDOW,
            |window| {
                let known = (!context.is_empty()).then_some(context.as_str());
                let decoded = self.transcribe_window_with_context(window, known)?;
                transcribe::append_context(&mut context, &decoded);
                Ok(decoded)
            },
            on_progress,
        )
    }

    fn projector(&self) -> Result<MutexGuard<'_, MtmdContext>> {
        self.mtmd
            .lock()
            .map_err(|_| AppError::Transcribe("Qwen3-ASR projector lock is poisoned".into()))
    }
}

fn audio_prompt() -> String {
    mtmd_default_marker().to_string()
}

fn context_prompt(context: &str) -> String {
    context.trim().to_string()
}

fn qwen_messages(context: Option<&str>) -> Result<Vec<LlamaChatMessage>> {
    let mut messages = Vec::with_capacity(2);
    let context = context.map(context_prompt).unwrap_or_default();
    messages.push(
        LlamaChatMessage::new("system".into(), context)
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR context prompt: {error}")))?,
    );
    messages.push(
        LlamaChatMessage::new("user".into(), audio_prompt())
            .map_err(|error| AppError::Transcribe(format!("Qwen3-ASR prompt: {error}")))?,
    );
    Ok(messages)
}

fn available_threads() -> i32 {
    std::thread::available_parallelism()
        .map(|threads| threads.get() as i32)
        .unwrap_or(4)
}

fn protocol_output_to_transcription(output: &str, sample_count: usize) -> Transcription {
    let output = output.trim();
    let (language, text) = output
        .strip_prefix("language ")
        .and_then(|rest| rest.split_once("<asr_text>"))
        .map(|(language, text)| (normalize_language_code(language), text))
        .unwrap_or_else(|| (UNDETECTED_LANGUAGE.to_string(), output));
    let stop = ["<|im_end|>", "<|endoftext|>"]
        .iter()
        .filter_map(|token| text.find(token))
        .min()
        .unwrap_or(text.len());
    let text = text[..stop].trim();
    let segments = (!text.is_empty())
        .then(|| Segment {
            start_ms: 0,
            end_ms: sample_count as u64 * 1_000 / crate::audio::SAMPLE_RATE as u64,
            text: text.to_string(),
            speaker_id: None,
        })
        .into_iter()
        .collect();
    Transcription { segments, language }
}

fn normalize_language_code(language: &str) -> String {
    match language.trim().to_ascii_lowercase().as_str() {
        "english" => "en".to_string(),
        "russian" => "ru".to_string(),
        "turkish" => "tr".to_string(),
        // Qwen's word for audio without a language that it knows.
        "none" | "" => UNDETECTED_LANGUAGE.to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        audio_prompt, context_prompt, mtmd_default_marker, protocol_output_to_transcription,
        qwen_messages, LlamaChatMessage, QwenGgufAsrModel,
    };

    /// A recording window on which greedy decoding is known to loop.
    #[test]
    fn real_qwen_looping_window_is_contained_when_fixture_paths_are_available() {
        let (Ok(model_path), Ok(mmproj_path), Ok(audio_path)) = (
            std::env::var("QWEN3_ASR_GGUF_MODEL"),
            std::env::var("QWEN3_ASR_GGUF_MMPROJ"),
            std::env::var("QWEN3_ASR_GGUF_LOOP_AUDIO"),
        ) else {
            eprintln!("SKIP: set QWEN3_ASR_GGUF_MODEL, _MMPROJ and _LOOP_AUDIO");
            return;
        };
        let backend = std::sync::Arc::new(crate::llm::SharedLlamaBackend::default());
        let model = QwenGgufAsrModel::load(&[model_path.into(), mmproj_path.into()], backend)
            .expect("load Qwen3-ASR GGUF bundle");
        let samples = crate::audio::load_samples(std::path::Path::new(&audio_path))
            .expect("decode the looping fixture");
        let started = std::time::Instant::now();
        let transcription = model
            .transcribe_window_with_context(&samples, None)
            .expect("transcribe the looping fixture");
        let words: Vec<&str> = transcription
            .segments
            .iter()
            .flat_map(|segment| segment.text.split_whitespace())
            .collect();
        let longest_run = words
            .chunk_by(|a, b| a == b)
            .map(<[&str]>::len)
            .max()
            .unwrap_or(0);
        eprintln!(
            "looping window: {} words, longest same-word run {longest_run}, {:?}",
            words.len(),
            started.elapsed()
        );
        assert!(!words.is_empty(), "the window has speech in it");
        assert!(longest_run < 8, "the decoder ran away");
    }

    #[test]
    fn qwen_user_prompt_contains_only_the_audio_marker() {
        assert_eq!(audio_prompt(), mtmd_default_marker());
    }

    #[test]
    fn previous_transcript_is_passed_as_plain_qwen_context() {
        let prompt = context_prompt("  предыдущая подтвержденная фраза  ");

        assert_eq!(prompt, "предыдущая подтвержденная фраза");
    }

    #[test]
    fn qwen_messages_keep_the_upstream_empty_system_then_audio_user_order() {
        let messages = qwen_messages(None).expect("build context-free Qwen messages");

        assert_eq!(
            messages,
            vec![
                LlamaChatMessage::new("system".into(), String::new()).unwrap(),
                LlamaChatMessage::new("user".into(), mtmd_default_marker().to_string()).unwrap(),
            ]
        );
    }

    #[test]
    fn qwen_messages_keep_plain_context_in_the_upstream_system_turn() {
        let messages =
            qwen_messages(Some("  предыдущая фраза  ")).expect("build contextual Qwen messages");

        assert_eq!(
            messages,
            vec![
                LlamaChatMessage::new("system".into(), "предыдущая фраза".into()).unwrap(),
                LlamaChatMessage::new("user".into(), mtmd_default_marker().to_string()).unwrap(),
            ]
        );
    }

    #[test]
    fn strips_qwen_asr_protocol_metadata_from_visible_transcript() {
        let result = protocol_output_to_transcription(
            "language Russian<asr_text>Привет, world.<|im_end|>",
            16_000,
        );
        assert_eq!(result.language, "ru");
        assert_eq!(result.segments[0].text, "Привет, world.");
        assert_eq!(result.segments[0].end_ms, 1_000);
    }

    #[test]
    fn audio_without_a_known_language_has_no_language_named_none() {
        let result = protocol_output_to_transcription("language None<asr_text>Ммм.", 16_000);

        assert_eq!(result.language, crate::transcribe::UNDETECTED_LANGUAGE);
        assert_eq!(result.segments[0].text, "Ммм.");
    }

    #[test]
    fn real_qwen_gguf_audio_smoke_when_fixture_paths_are_available() {
        let Ok(model_path) = std::env::var("QWEN3_ASR_GGUF_MODEL") else {
            eprintln!("SKIP: set QWEN3_ASR_GGUF_MODEL for the real GGUF ASR gate");
            return;
        };
        let Ok(mmproj_path) = std::env::var("QWEN3_ASR_GGUF_MMPROJ") else {
            eprintln!("SKIP: set QWEN3_ASR_GGUF_MMPROJ for the real GGUF ASR gate");
            return;
        };
        let Ok(audio_path) = std::env::var("QWEN3_ASR_GGUF_TEST_AUDIO") else {
            eprintln!("SKIP: set QWEN3_ASR_GGUF_TEST_AUDIO for the real GGUF ASR gate");
            return;
        };
        let backend = std::sync::Arc::new(crate::llm::SharedLlamaBackend::default());
        let model = QwenGgufAsrModel::load(&[model_path.into(), mmproj_path.into()], backend)
            .expect("load Qwen3-ASR GGUF bundle");
        let samples = crate::audio::load_samples(std::path::Path::new(&audio_path))
            .expect("decode real ASR fixture");
        let transcription = model
            .transcribe_window_with_context(
                &samples,
                Some("Whisper Pilot previously confirmed a separate sentence."),
            )
            .expect("transcribe real ASR fixture");
        let text = transcription
            .segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            !text.trim().is_empty(),
            "real Qwen3-ASR GGUF decode must emit text"
        );
        if let Ok(expected) = std::env::var("QWEN3_ASR_GGUF_EXPECTED_TERMS") {
            let normalized = text.to_lowercase();
            for term in expected
                .split(',')
                .map(str::trim)
                .filter(|term| !term.is_empty())
            {
                assert!(
                    normalized.contains(&term.to_lowercase()),
                    "real Qwen3-ASR transcript must contain expected term {term:?}"
                );
            }
        }
        if let Ok(forbidden) = std::env::var("QWEN3_ASR_GGUF_FORBIDDEN_TERMS") {
            let normalized = text.to_lowercase();
            for term in forbidden
                .split(',')
                .map(str::trim)
                .filter(|term| !term.is_empty())
            {
                assert!(
                    !normalized.contains(&term.to_lowercase()),
                    "real Qwen3-ASR transcript repeated forbidden context term {term:?}"
                );
            }
        }
    }
}
