//! Detects a decoder stuck repeating itself: the same few words over and over at the end of
//! its output. Speech does repeat ("да, да, да"), so only a long run counts.

const MAX_PERIOD_WORDS: usize = 12;
const MIN_COPIES: usize = 4;
const MIN_TAIL_WORDS: usize = 24;
/// Run length that stops the first, greedy decode.
pub(super) const FIRST_PASS_TAIL_WORDS: usize = MIN_TAIL_WORDS;
/// The second decode stops only on a run no speaker produces, so speech after it is heard.
pub(super) const SECOND_PASS_TAIL_WORDS: usize = 96;

/// The text up to and including the first copy of a runaway tail; `None` if there is none.
pub(super) fn without_runaway_tail(text: &str) -> Option<&str> {
    runaway_tail(text, MIN_TAIL_WORDS)
}

fn runaway_tail(text: &str, min_tail_words: usize) -> Option<&str> {
    let words: Vec<(String, usize)> = text
        .split_whitespace()
        .map(|word| {
            let end = word.as_ptr() as usize - text.as_ptr() as usize + word.len();
            let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
            (bare.to_lowercase(), end)
        })
        .collect();
    (1..=MAX_PERIOD_WORDS).find_map(|period| {
        let repeats = (period..words.len())
            .rev()
            .take_while(|&index| words[index].0 == words[index - period].0)
            .count();
        let tail = repeats + period;
        (tail >= min_tail_words && tail >= MIN_COPIES * period)
            .then(|| &text[..words[words.len() - repeats - 1].1])
    })
}

/// While decoding: how much of `output` to keep if its finished words already run away.
pub(super) fn stop_point(output: &str, min_tail_words: usize) -> Option<usize> {
    // Only finished words count: the last one may still be growing.
    let finished = output.rfind(char::is_whitespace).unwrap_or(0);
    runaway_tail(&output[..finished], min_tail_words).map(|_| finished)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repeated(phrase: &str, times: usize) -> String {
        vec![phrase; times].join(" ")
    }

    #[test]
    fn one_word_repeated_without_end_is_cut_to_a_single_copy() {
        let text = format!("Смотри сюда, это {}", repeated("так", 60));
        assert_eq!(without_runaway_tail(&text), Some("Смотри сюда, это так"));
    }

    #[test]
    fn a_repeated_phrase_is_recognised_despite_case_and_punctuation() {
        let text = format!("Итак. {} Ну, вот так", repeated("Ну, вот так.", 9));
        assert_eq!(without_runaway_tail(&text), Some("Итак. Ну, вот так."));
    }

    #[test]
    fn a_long_sentence_repeated_four_times_is_cut() {
        let phrase = "one two three four five six seven eight nine ten eleven twelve";
        assert_eq!(without_runaway_tail(&repeated(phrase, 4)), Some(phrase));
    }

    #[test]
    fn repetition_that_people_really_say_is_left_alone() {
        for text in [
            "да, да, да, да, да, да, да, да, всё так",
            "No no no, wait. No no no, wait. Listen to me.",
            &repeated("да", 23),
            "обычное предложение без повторов, и ещё одно такое же",
            "",
        ] {
            assert_eq!(without_runaway_tail(text), None, "{text}");
        }
    }

    #[test]
    fn stopping_drops_the_half_written_word_so_the_tail_can_still_be_cut() {
        let output = format!("Итак {} Спас", repeated("так", 30));
        let keep = stop_point(&output, FIRST_PASS_TAIL_WORDS).expect("running away");
        assert_eq!(without_runaway_tail(&output[..keep]), Some("Итак так"));
    }

    #[test]
    fn the_second_pass_tolerates_a_run_that_speech_may_continue_past() {
        let chorus = format!("{} ", repeated("we will, we will rock you,", 4));
        assert!(stop_point(&chorus, FIRST_PASS_TAIL_WORDS).is_some());
        assert_eq!(stop_point(&chorus, SECOND_PASS_TAIL_WORDS), None);
        let endless = format!("{} ", repeated("так", 120));
        assert!(stop_point(&endless, SECOND_PASS_TAIL_WORDS).is_some());
    }

    #[test]
    fn an_earlier_long_run_that_speech_continues_past_is_not_a_tail() {
        let text = format!("{} и дальше обычная речь", repeated("так", 40));
        assert_eq!(without_runaway_tail(&text), None);
    }
}
