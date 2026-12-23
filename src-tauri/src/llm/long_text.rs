//! Splits transcripts that are too long for one local-LLM call.

/// Cut `text` into parts of at most `max_chars` and of similar length: a model
/// has nothing to say about a last part of a few words. Joined together the
/// parts give `text` back. A part ends after a line or a sentence where one is
/// close enough, otherwise between two words.
pub(super) fn split_text(text: &str, max_chars: usize) -> Vec<&str> {
    let max_chars = if is_dense(text) {
        max_chars.div_ceil(2)
    } else {
        max_chars
    };
    let mut parts = Vec::new();
    let mut rest = text;
    loop {
        let length = rest.trim_end().chars().count();
        if length <= max_chars {
            parts.push(rest);
            return parts;
        }
        let fair_share = length.div_ceil(length.div_ceil(max_chars));
        // Room to find the end of a sentence.
        let window = (fair_share + fair_share / 4).min(max_chars);
        let limit = rest
            .char_indices()
            .nth(window)
            .map_or(rest.len(), |(limit, _)| limit);
        let (part, tail) = rest.split_at(cut_position(&rest[..limit]));
        parts.push(part);
        rest = tail;
    }
}

/// Chinese, Japanese and Korean take about a token per character, twice as many
/// as the other scripts do at most.
fn is_dense(text: &str) -> bool {
    let is_wide = |character: &char| matches!(character, '\u{3040}'..='\u{D7AF}');
    text.chars().filter(is_wide).count() * 2 > text.chars().count()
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
            if matches!(character, '。' | '！' | '？') {
                sentence_end = Some(offset + character.len_utf8());
            }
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
    fn a_little_more_than_one_part_gives_no_tiny_last_part() {
        let text = "Ten chars. ".repeat(21);
        let parts = split_text(&text, 220);

        assert_eq!(parts.concat(), text);
        assert_eq!(parts.len(), 2);
        assert!(parts[1].len() * 3 > text.len(), "{}", parts[1].len());
    }

    #[test]
    fn dense_scripts_get_shorter_parts_that_end_with_a_sentence() {
        let text = "今日は晴れです。明日は雨です。";
        assert_eq!(split_text(text, 16), ["今日は晴れです。", "明日は雨です。"]);
    }

    #[test]
    fn trailing_whitespace_stays_with_the_last_part() {
        assert_eq!(split_text("One two.    ", 9), ["One two.    "]);
    }
}
