//! Long transcripts through a real model. Opt-in; run with
//! WHISPERPILOT_TEST_LLM_MODEL=/path/to/model.gguf and
//! WHISPERPILOT_TEST_LONG_TEXT=/path/to/transcript.txt cargo test
//! --manifest-path src-tauri/Cargo.toml --lib on_metal -- --ignored --nocapture \
//! --test-threads=1 (llama.cpp starts once per process).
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
    assert!(lengths[0] > 40, "the summary says nothing");
}

const DIALOGUE: &str = "Speaker 1: Let us go through the plan for the spring release. The budget \
covers two of the three milestones.\nSpeaker 2: The search page is designed, the tests start on \
Monday. The mobile version needs two more weeks, so I would like to move it to the twelfth of \
March.\nSpeaker 1: Agreed. Please send the new schedule to everybody by Friday.\nSpeaker 2: I will. \
Who pays for the translation of the help pages?\nSpeaker 1: I do not know yet, I will ask finance.";

#[test]
#[ignore = "requires a downloaded GGUF and real macOS Metal"]
fn mfu_of_a_short_dialogue_says_what_was_said_on_metal() {
    let runtime = LlmRuntime::default();
    let mfu = generate_mfu_with_inference(DIALOGUE, |prompt| {
        runtime.infer(LlmJobKind::Mfu, prompt, || Ok(model()))
    })
    .expect("a short dialogue is summarized");

    eprintln!("{mfu:#?}");
    let said = |section: &str, word: &str| section.to_lowercase().contains(word);
    assert!(said(&mfu.summary, "release"));
    assert!(said(&mfu.decisions, "march"));
    assert!(said(&mfu.action_items, "schedule"));
    assert!(said(&mfu.open_questions, "translation"));
}

/// A title in ASCII quotes would end a JSON string in the middle.
#[test]
#[ignore = "requires a downloaded GGUF and real macOS Metal"]
fn mfu_with_quoted_titles_has_whole_sentences_on_metal() {
    let runtime = LlmRuntime::default();
    for dialogue in [
        "Speaker 1: We rename the project from \"Blue Harbor\" to \"North Star\". Everybody agrees?\n\
         Speaker 2: Yes. I will change the page \"How to start\" today, and the button \"Try it\" \
         becomes \"Begin\".\nSpeaker 1: What do we do with the old article \"Ten tips\"?\n\
         Speaker 2: Nobody has decided yet.",
        "Спикер 1: Переименовываем проект \"Синяя гавань\" в \"Полярную звезду\". Все согласны?\n\
         Спикер 2: Да. Я сегодня поправлю страницу \"Как начать\", а кнопка \"Попробовать\" станет \
         \"Начать\".\nСпикер 1: А что со старой статьёй \"Десять советов\"?\n\
         Спикер 2: Пока не решили.",
    ] {
        let mfu = generate_mfu_with_inference(dialogue, |prompt| {
            runtime.infer(LlmJobKind::Mfu, prompt, || Ok(model()))
        })
        .expect("a dialogue with titles is summarized");
        eprintln!("{mfu:#?}");
        for section in [
            &mfu.summary,
            &mfu.decisions,
            &mfu.action_items,
            &mfu.open_questions,
        ] {
            assert!(section.trim_end().ends_with(['.', '?', '!']), "{section}");
        }
    }
}

fn model() -> PathBuf {
    std::env::var_os("WHISPERPILOT_TEST_LLM_MODEL")
        .expect("set WHISPERPILOT_TEST_LLM_MODEL")
        .into()
}

fn inputs() -> (String, String) {
    let variable = |name| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let text = std::fs::read_to_string(variable("WHISPERPILOT_TEST_LONG_TEXT"));
    (
        variable("WHISPERPILOT_TEST_LLM_MODEL"),
        text.expect("read the long text"),
    )
}
