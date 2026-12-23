//! Splits transcripts that are too long for one local-LLM call.

/// Cut `text` into parts of at most `max_chars`. Joined together the parts give
/// `text` back. A part ends after a line or a sentence where one is close
/// enough, otherwise between two words.
pub(super) fn split_text(text: &str, max_chars: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some((limit, _)) = rest.char_indices().nth(max_chars) {
        let (part, tail) = rest.split_at(cut_position(&rest[..limit]));
        parts.push(part);
        rest = tail;
    }
    if !rest.trim().is_empty() || parts.is_empty() {
        parts.push(rest);
    } else if !rest.is_empty() {
        // Only whitespace is left; keep it with the last part.
        let last = parts.pop().unwrap_or_default();
        parts.push(&text[text.len() - rest.len() - last.len()..]);
    }
    parts
}

fn cut_position(window: &str) -> usize {
    let mut sentence_end = None;
    let mut word_end = None;
    let mut previous = ' ';
    for (offset, character) in window.char_indices() {
        if character.is_whitespace() {
            let after = offset + character.len_utf8();
            word_end = Some(after);
            if character == '\n' || matches!(previous, '.' | '!' | '?' | '…') {
                sentence_end = Some(after);
            }
        } else {
            previous = character;
        }
    }
    sentence_end
        .filter(|end| *end >= window.len() / 3)
        .or(word_end)
        .unwrap_or(window.len())
}

#[cfg(test)]
mod tests {
    use super::split_text;

    #[test]
    fn a_short_text_stays_whole() {
        assert_eq!(split_text("One. Two.", 9), ["One. Two."]);
        assert_eq!(split_text("", 9), [""]);
    }

    #[test]
    fn parts_end_after_a_sentence_and_join_back_to_the_text() {
        let text = "Первое предложение. Второе предложение? Третье!\nЧетвёртое";
        let parts = split_text(text, 25);

        assert_eq!(
            parts,
            [
                "Первое предложение. ",
                "Второе предложение? ",
                "Третье!\nЧетвёртое"
            ]
        );
        assert_eq!(parts.concat(), text);
    }

    #[test]
    fn text_without_punctuation_is_cut_between_words() {
        let text = "one two three four five six";
        let parts = split_text(text, 10);

        assert_eq!(parts.concat(), text);
        assert!(parts.iter().all(|part| part.chars().count() <= 10));
        assert!(parts.iter().all(|part| !part.starts_with(' ')));
    }

    #[test]
    fn one_endless_word_is_still_cut() {
        assert_eq!(split_text("абвгдежз", 3), ["абв", "где", "жз"]);
    }

    #[test]
    fn trailing_whitespace_stays_with_the_last_part() {
        assert_eq!(split_text("One two.    ", 9), ["One two.    "]);
    }
}
