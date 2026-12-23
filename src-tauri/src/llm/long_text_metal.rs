//! Long transcripts through a real model. Opt-in; run with
//! WHISPERPILOT_TEST_LLM_MODEL=/path/to/model.gguf and
//! WHISPERPILOT_TEST_LONG_TEXT=/path/to/transcript.txt cargo test
//! --manifest-path src-tauri/Cargo.toml --lib long_text_on_metal -- --ignored --nocapture
//! The transcript may be private: only counts are printed.

use super::policy::{
    checked_candidate, generate_mfu_with_inference, prettify_transcript_with_inference,
};
use super::{LlmJobKind, LlmRuntime};
use std::path::PathBuf;

#[test]
#[ignore = "requires a downloaded GGUF and real macOS Metal"]
fn prettify_covers_a_long_text_on_metal() {
    let (model, text) = inputs();
    let mut calls = 0;
    let mut rejected = Vec::new();
    let runtime = LlmRuntime::default();

    let started = std::time::Instant::now();
    let cleaned = prettify_transcript_with_inference(&text, |prompt| {
        calls += 1;
        let raw = runtime.infer(LlmJobKind::Prettify, prompt, || Ok(PathBuf::from(&model)))?;
        let (_, source) = prompt.split_once("Transcript:\n").expect("source label");
        let source = source.split("\n\n").next().unwrap_or_default();
        if let Err(error) = checked_candidate(source, &raw) {
            // The reason may quote the transcript after its first quote mark.
            rejected.push(
                error
                    .to_string()
                    .split('\'')
                    .next()
                    .unwrap_or("")
                    .to_string(),
            );
        }
        Ok(raw)
    })
    .expect("a long text is cleaned");

    let words = |text: &str| text.split_whitespace().count();
    eprintln!(
        "prettify: {} parts, rejected {rejected:?}, {} -> {} words in {:.1} s",
        calls,
        words(&text),
        words(&cleaned),
        started.elapsed().as_secs_f32()
    );
    assert!(calls > 1);
    assert!(words(&cleaned) * 10 > words(&text) * 8, "text went missing");
}

#[test]
#[ignore = "requires a downloaded GGUF and real macOS Metal"]
fn mfu_covers_a_long_text_on_metal() {
    let (model, text) = inputs();
    let runtime = LlmRuntime::default();
    let mut calls = 0;

    let started = std::time::Instant::now();
    let mfu = generate_mfu_with_inference(&text, |prompt| {
        calls += 1;
        runtime.infer(LlmJobKind::Mfu, prompt, || Ok(PathBuf::from(&model)))
    })
    .expect("a long text is summarized");

    let lengths = [
        &mfu.summary,
        &mfu.decisions,
        &mfu.action_items,
        &mfu.open_questions,
        &mfu.participants,
    ]
    .map(|section| section.chars().count());
    eprintln!(
        "mfu: {} characters, {calls} calls, section lengths {lengths:?}, {:.1} s",
        text.chars().count(),
        started.elapsed().as_secs_f32()
    );
    assert!(lengths[0] > 0, "the summary is empty");
}

fn inputs() -> (String, String) {
    let variable = |name| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let text = std::fs::read_to_string(variable("WHISPERPILOT_TEST_LONG_TEXT"));
    (
        variable("WHISPERPILOT_TEST_LLM_MODEL"),
        text.expect("read the long text"),
    )
}
