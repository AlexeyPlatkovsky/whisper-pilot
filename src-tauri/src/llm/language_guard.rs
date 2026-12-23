//! The cleanup model sometimes translates the English words of a Russian phrase. Those spans
//! are put back from the original, and its other edits are kept.

use std::collections::HashSet;

/// Words the cleanup may legitimately drop, so their absence proves nothing.
const FILLERS: &[&str] = &[
    "um",
    "uh",
    "uhm",
    "erm",
    "hmm",
    "ah",
    "eh",
    "like",
    "you",
    "know",
    "so",
    "well",
    "i",
    "mean",
    "okay",
    "ok",
    "actually",
    "basically",
];

struct Word {
    start: usize,
    end: usize,
    key: String,
}

fn words(text: &str) -> Vec<Word> {
    text.split_whitespace()
        .map(|word| {
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            Word {
                start,
                end: start + word.len(),
                key: word
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase(),
            }
        })
        .collect()
}

fn is_cyrillic(word: &str) -> bool {
    word.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

fn is_latin(word: &str) -> bool {
    !is_cyrillic(word) && word.chars().any(|c| c.is_ascii_alphabetic())
}

/// Index pairs of the words both texts keep, in order (longest common subsequence). Among
/// equal words the later one of the original is matched: cleanup drops the first copy.
fn kept_pairs(original: &[Word], candidate: &[Word]) -> Vec<(usize, usize)> {
    let width = candidate.len() + 1;
    let mut lengths = vec![0_u16; (original.len() + 1) * width];
    for (i, a) in original.iter().enumerate() {
        for (j, b) in candidate.iter().enumerate() {
            lengths[(i + 1) * width + j + 1] = if a.key == b.key {
                lengths[i * width + j].saturating_add(1)
            } else {
                lengths[i * width + j + 1].max(lengths[(i + 1) * width + j])
            };
        }
    }
    let (mut i, mut j) = (original.len(), candidate.len());
    let mut pairs = Vec::new();
    while i > 0 && j > 0 {
        if original[i - 1].key == candidate[j - 1].key {
            pairs.push((i - 1, j - 1));
            (i, j) = (i - 1, j - 1);
        } else if lengths[(i - 1) * width + j] > lengths[i * width + j - 1] {
            i -= 1;
        } else {
            // On a tie the candidate is walked first, so the original keeps its later word.
            j -= 1;
        }
    }
    pairs.reverse();
    pairs
}

/// `candidate` with every span the model translated from Latin into Cyrillic restored.
pub(super) fn restore_translated_words(original: &str, candidate: &str) -> String {
    let (from, to) = (words(original), words(candidate));
    let present: HashSet<&str> = to.iter().map(|word| word.key.as_str()).collect();
    let lost = |word: &Word| {
        is_latin(&word.key)
            && !FILLERS.contains(&word.key.as_str())
            && !present.contains(word.key.as_str())
    };

    let mut restored = String::with_capacity(candidate.len());
    let mut copied = 0;
    let (mut i, mut j) = (0, 0);
    let end = (from.len(), to.len());
    for (next_i, next_j) in kept_pairs(&from, &to).into_iter().chain([end]) {
        let (gone, added) = (&from[i..next_i], &to[j..next_j]);
        // A translation replaces Latin words with Cyrillic only; a Latin word among the
        // new ones means the model corrected the term instead.
        let translated = added.iter().any(|word| is_cyrillic(&word.key))
            && !added.iter().any(|word| is_latin(&word.key));
        if translated && gone.iter().any(lost) {
            restored.push_str(&candidate[copied..added[0].start]);
            restored.push_str(&original[gone[0].start..gone[gone.len() - 1].end]);
            copied = added[added.len() - 1].end;
        }
        (i, j) = (next_i + 1, next_j + 1);
    }
    restored.push_str(&candidate[copied..]);
    restored
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_words_come_back_and_the_rest_stays() {
        assert_eq!(
            restore_translated_words(
                "Хм, this could действительно break payments.",
                "Хм, это действительно может сломать платежи.",
            ),
            "Хм, this could действительно break payments."
        );
    }

    #[test]
    fn cleanup_around_a_translated_span_survives() {
        assert_eq!(
            restore_translated_words(
                "Мы, мы will add a record button в приложение.\nЭээ, потом проверим.",
                "Мы добавим кнопку записи в приложение.\nПотом проверим.",
            ),
            "Мы will add a record button в приложение.\nПотом проверим."
        );
    }

    #[test]
    fn transliteration_is_undone() {
        assert_eq!(
            restore_translated_words(
                "Залей новый build на staging.",
                "Залей новый билд на стейджинг."
            ),
            "Залей новый build на staging."
        );
    }

    #[test]
    fn legitimate_cleanup_is_left_as_the_model_wrote_it() {
        for (original, candidate) in [
            ("Ну, you know, мы отправим отчёт.", "Мы отправим отчёт."),
            (
                "So, the release выйдет в Friday.",
                "The release выйдет в Friday.",
            ),
            ("Um, um, deploy готов.", "Deploy готов."),
            ("Открой Postgres сейчас.", "Открой PostgreSQL сейчас."),
            ("Это like очень важно.", "Это очень важно."),
            ("Мы, мы проверим API.", "Мы проверим API."),
            ("We ship it tomorrow.", "We ship it tomorrow."),
            ("Открой Postgres щас.", "Открой PostgreSQL сейчас."),
            ("Actually щас запустим.", "Сейчас запустим."),
        ] {
            assert_eq!(restore_translated_words(original, candidate), candidate);
        }
    }

    #[test]
    fn empty_input_and_output_are_safe() {
        assert_eq!(restore_translated_words("", ""), "");
        assert_eq!(restore_translated_words("deploy", ""), "");
        assert_eq!(restore_translated_words("", "текст"), "текст");
    }
}
