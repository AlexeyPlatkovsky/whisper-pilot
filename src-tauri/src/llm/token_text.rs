//! Turns generated token bytes into text. A token may end inside a UTF-8 character, so one
//! decoder carries its state from token to token.

use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::token::LlamaToken;

/// Text of one generated token, special tokens included.
pub(crate) fn token_text(
    model: &LlamaModel,
    token: LlamaToken,
    decoder: &mut encoding_rs::Decoder,
) -> String {
    decode_piece(decoder, &model.vocab().token_to_piece(token, true, None))
}

fn decode_piece(decoder: &mut encoding_rs::Decoder, bytes: &[u8]) -> String {
    // `decode_to_string` never grows the string, and a character held over from the
    // previous token makes the output longer than this token's bytes.
    let capacity = decoder
        .max_utf8_buffer_length(bytes.len())
        .unwrap_or(bytes.len());
    let mut piece = String::with_capacity(capacity);
    let _ = decoder.decode_to_string(bytes, &mut piece, false);
    piece
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_split_between_two_tokens_survives() {
        for (text, cut) in [("П", 1), ("🎙", 3)] {
            let mut decoder = encoding_rs::UTF_8.new_decoder();
            let (head, tail) = text.as_bytes().split_at(cut);
            let joined = decode_piece(&mut decoder, head) + &decode_piece(&mut decoder, tail);
            assert_eq!(joined, text);
        }
    }
}
