// Splits plain text into spans of letters in one script, with one space for
// each run of non-letters, and lowercases each span.
//
// Rewritten in Rust from the C++ CLD2 (getonescriptspan.cc and
// getonescriptspan.h), keeping its behavior for plain text. Those files
// carry the following notices:
//
// getonescriptspan.cc: Copyright 2013 Google Inc. All Rights Reserved.
// getonescriptspan.cc: Author: dsites@google.com (Dick Sites)
// getonescriptspan.h: Copyright 2013 Google Inc. All Rights Reserved.
// getonescriptspan.h: Author: dsites@google.com (Dick Sites)
//
// and this license paragraph:
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

pub(super) mod trace_lines;

use super::tables;
use super::tables::ulscript::{ULScript_Common, ULScript_Inherited};
use super::utf8;

/// `GetUTF8LetterScriptNum`: the script number of the letter at the start
/// of `src`, or 0 (the common script) for anything else. Reads as many bytes
/// as `UTF8OneCharLen` gives for `src[0]`.
pub(crate) fn letter_script_num(src: &[u8]) -> u8 {
    let srclen = one_char_len(src[0]);
    utf8::property_two_byte(&utf8::SCRIPT_NUM, &src[..srclen]).0
}

/// `ScanToLetterOrSpecial`: the number of bytes before the first letter,
/// mark, `<`, `>` or `&` in `src`, or `src.len()` if there is none.
pub(crate) fn scan_to_letter_or_special(src: &[u8]) -> usize {
    utf8::generic_scan(&utf8::SCAN_NOT, src).1
}

/// `UTF8OneCharLen`: the length of the character that starts with `byte`.
fn one_char_len(byte: u8) -> usize {
    usize::from(tables::UTF8_LEN[usize::from(byte)])
}

/// `kMaxScriptBuffer`: the size of the buffer a span is copied to.
const MAX_SCRIPT_BUFFER: usize = 40960;
/// `kMaxScriptLowerBuffer`: the size of the buffer a span is lowercased to.
const MAX_SCRIPT_LOWER_BUFFER: usize = (MAX_SCRIPT_BUFFER * 3) / 2;
/// `kMaxScriptBytes`: a span is cut when its letters reach this many bytes.
const MAX_SCRIPT_BYTES: usize = MAX_SCRIPT_BUFFER - 32;
/// `kWithinScriptTail`.
const WITHIN_SCRIPT_TAIL: usize = 32;

/// One span, as `GetOneScriptSpanLower` gives it in a `LangSpan`.
pub(crate) struct ScriptSpan<'s> {
    /// The whole lowercase buffer. The span is `text[..text_bytes]`, starting
    /// with a space; three spaces and a NUL follow it.
    pub text: &'s mut [u8],
    pub text_bytes: usize,
    pub ulscript: u8,
}

/// What `GetOneScriptSpan` sets in a `LangSpan`; the span is in the
/// scanner's script buffer.
struct SpanHead {
    text_bytes: usize,
    ulscript: u8,
    /// Whether the span was cut before a change of script or the end of
    /// the text (`LangSpan::truncated`). Nothing in the C++ reads it; only
    /// the trace line shows it.
    truncated: bool,
}

/// Where the copy of one span has got to: `take` bytes of the remaining
/// text read, `put` bytes of the script buffer written, and the script of
/// the character at `take`.
struct Copy {
    take: usize,
    put: usize,
    sc: u8,
}

/// `ScriptScanner` for plain text (`is_plain_text` true, letters and marks
/// only, one script per span).
pub(crate) struct ScriptScanner<'a> {
    /// The text not yet scanned (`next_byte_` for `byte_length_` bytes). It
    /// always ends where the input ends.
    rest: &'a [u8],
    script_buffer: Box<[u8]>,
    script_buffer_lower: Box<[u8]>,
}

impl<'a> ScriptScanner<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        ScriptScanner {
            rest: text.as_bytes(),
            script_buffer: vec![0; MAX_SCRIPT_BUFFER].into_boxed_slice(),
            script_buffer_lower: vec![0; MAX_SCRIPT_LOWER_BUFFER].into_boxed_slice(),
        }
    }

    /// `GetOneScriptSpanLower`: the next span, lowercased, or `None` when no
    /// letters are left.
    pub(crate) fn next_span_lower(&mut self) -> Option<ScriptSpan<'_>> {
        let (span, truncated) = self.next_span_lower_and_cut()?;
        trace_lines::span(&span, truncated);
        Some(span)
    }

    /// The next span, lowercased, with whether it was cut before a change
    /// of script or the end of the text, which only the trace line and the
    /// tests read.
    fn next_span_lower_and_cut(&mut self) -> Option<(ScriptSpan<'_>, bool)> {
        let head = self.next_span()?;
        let text_bytes = self.lower_span(head.text_bytes);
        let span = ScriptSpan {
            text: &mut self.script_buffer_lower,
            text_bytes,
            ulscript: head.ulscript,
        };
        Some((span, head.truncated))
    }

    /// `GetOneScriptSpan`: copies the next run of letters in one script to
    /// the script buffer, with one space for each run of non-letters.
    fn next_span(&mut self) -> Option<SpanHead> {
        let byte_length = self.rest.len();
        // Splits the last two pieces of a long text near the middle.
        let put_soft_limit = if (MAX_SCRIPT_BYTES..2 * MAX_SCRIPT_BYTES).contains(&byte_length) {
            byte_length / 2
        } else {
            MAX_SCRIPT_BYTES - WITHIN_SCRIPT_TAIL
        };
        self.script_buffer[0] = b' ';
        let (skip, spanscript) = skip_to_front_of_span(self.rest);
        self.rest = &self.rest[skip..];
        if self.rest.is_empty() {
            return None;
        }
        let mut copy = Copy {
            take: 0,
            put: 1,
            sc: ULScript_Common,
        };
        let mut truncated = false;
        while copy.take < self.rest.len() {
            truncated |= self.copy_letters(&mut copy, spanscript);
            self.skip_non_letters(&mut copy);
            self.put(&mut copy, b" ");
            if copy.sc != spanscript && copy.sc != ULScript_Inherited {
                break;
            }
            if copy.put >= put_soft_limit {
                truncated = true;
                break;
            }
        }
        self.finish_span(&copy);
        Some(SpanHead {
            text_bytes: copy.put,
            ulscript: spanscript,
            truncated,
        })
    }

    /// Copies a run of letters in `spanscript`, letting one letter of
    /// another script through when the next letter is in `spanscript` or is
    /// not a letter. Returns whether the script buffer filled up.
    fn copy_letters(&mut self, copy: &mut Copy, spanscript: u8) -> bool {
        let rest = self.rest;
        while copy.take < rest.len() {
            let len = one_char_len(rest[copy.take]);
            // Like the C++, copies 4 bytes while they are there; the bytes
            // after the character are written over later.
            let copied = if copy.take + 3 < rest.len() { 4 } else { len };
            self.script_buffer[copy.put..copy.put + copied]
                .copy_from_slice(&rest[copy.take..copy.take + copied]);
            copy.sc = letter_script_num(&rest[copy.take..]);
            if self.needs_break(copy, len, spanscript) {
                return false;
            }
            copy.take += len;
            copy.put += len;
            if copy.put >= MAX_SCRIPT_BYTES {
                return true;
            }
        }
        false
    }

    /// Whether the character at `copy.take`, `len` bytes long, ends the run
    /// of letters.
    fn needs_break(&self, copy: &Copy, len: usize, spanscript: u8) -> bool {
        if copy.sc == spanscript || copy.sc == ULScript_Inherited {
            return false;
        }
        if copy.sc == ULScript_Common {
            return true;
        }
        let sc2 = script_after(self.rest, copy.take + len);
        sc2 != ULScript_Common && sc2 != spanscript
    }

    /// Skips a run of non-letters, leaving `copy.sc` at the script of the
    /// letter after it (or unchanged at the end of the text).
    fn skip_non_letters(&mut self, copy: &mut Copy) {
        let rest = self.rest;
        while copy.take < rest.len() {
            copy.take += scan_to_letter_or_special(&rest[copy.take..]);
            if copy.take >= rest.len() {
                break;
            }
            copy.sc = letter_script_num(&rest[copy.take..]);
            if copy.sc != ULScript_Common {
                break;
            }
            copy.take += one_char_len(rest[copy.take]);
        }
    }

    fn put(&mut self, copy: &mut Copy, bytes: &[u8]) {
        self.script_buffer[copy.put..copy.put + bytes.len()].copy_from_slice(bytes);
        copy.put += bytes.len();
    }

    /// Moves past the text taken and ends the span with three spaces and a
    /// NUL, which are not counted in `copy.put`.
    fn finish_span(&mut self, copy: &Copy) {
        // The C++ backs up here to the start of a character if the copy
        // stopped inside one (getonescriptspan.cc 1007-1012). It never does
        // for valid UTF-8: copy_letters and skip_non_letters move `take` by
        // whole characters, or to where a scan stops, which is the start of
        // a character.
        debug_assert!(
            copy.take == self.rest.len() || (self.rest[copy.take] & 0xc0) != 0x80,
            "the copy stopped inside a character"
        );
        self.rest = &self.rest[copy.take..];
        self.script_buffer[copy.put..copy.put + 4].copy_from_slice(b"   \0");
    }

    /// `LowerScriptSpan`: lowercases the span and the three spaces after it
    /// into the lowercase buffer, ends it with a NUL, and returns the length
    /// of the lowercased span.
    fn lower_span(&mut self, text_bytes: usize) -> usize {
        let lowered = utf8::generic_replace(
            &utf8::LOWER,
            &self.script_buffer[..text_bytes + 3],
            &mut self.script_buffer_lower,
        );
        self.script_buffer_lower[lowered.filled] = 0;
        lowered.filled - 3
    }
}

/// `SkipToFrontOfSpan` for plain text: the number of bytes before the first
/// letter in `src` (`src.len()` if there is none) and the script of that
/// letter.
fn skip_to_front_of_span(src: &[u8]) -> (usize, u8) {
    let mut skip = 0;
    while skip < src.len() {
        skip += scan_to_letter_or_special(&src[skip..]);
        if skip >= src.len() {
            return (src.len(), ULScript_Common);
        }
        let sc = letter_script_num(&src[skip..]);
        if sc != ULScript_Common {
            return (skip, sc);
        }
        skip += one_char_len(src[skip]);
    }
    (skip, ULScript_Common)
}

/// The script of the character at `at` in `rest`. At the end of the text it
/// is the common script: the C++ reads the NUL after the input there.
fn script_after(rest: &[u8], at: usize) -> u8 {
    if at == rest.len() {
        return ULScript_Common;
    }
    letter_script_num(&rest[at..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cld2::tables::ulscript::{ULScript_Cyrillic, ULScript_Latin};

    /// The spans of `text`: script, lowercased text, and whether it was cut.
    fn spans(text: &str) -> Vec<(u8, String, bool)> {
        let mut scanner = ScriptScanner::new(text);
        let mut found = Vec::new();
        while let Some((span, truncated)) = scanner.next_span_lower_and_cut() {
            assert_eq!(&span.text[span.text_bytes..span.text_bytes + 4], b"   \0");
            let lowered = String::from_utf8(span.text[..span.text_bytes].to_vec()).unwrap();
            found.push((span.ulscript, lowered, truncated));
        }
        found
    }

    fn lengths(text: &str) -> Vec<(usize, bool)> {
        spans(text)
            .into_iter()
            .map(|(_, text, truncated)| (text.len(), truncated))
            .collect()
    }

    #[test]
    fn words_split_by_punctuation_become_one_lowercased_span_with_one_space_per_run() {
        assert_eq!(
            spans("Hello, World!"),
            [(ULScript_Latin, " hello world ".into(), false)]
        );
    }

    #[test]
    fn text_without_letters_has_no_span() {
        assert_eq!(spans(""), []);
        assert_eq!(spans("123 !? 456"), []);
    }

    #[test]
    fn a_change_of_script_after_a_space_starts_a_new_span() {
        assert_eq!(
            spans("abc где"),
            [
                (ULScript_Latin, " abc ".into(), false),
                (ULScript_Cyrillic, " где ".into(), false)
            ]
        );
    }

    #[test]
    fn one_letter_of_another_script_followed_by_a_span_letter_stays_in_the_span() {
        assert_eq!(
            spans("abcдef"),
            [(ULScript_Latin, " abcдef ".into(), false)]
        );
    }

    #[test]
    fn two_letters_of_another_script_start_a_new_span() {
        // In the second span, the Latin "f" is the last character, so the
        // character after it counts as common and "f" stays.
        assert_eq!(
            spans("abcдеf"),
            [
                (ULScript_Latin, " abc ".into(), false),
                (ULScript_Cyrillic, " деf ".into(), false)
            ]
        );
    }

    #[test]
    fn one_letter_of_another_script_at_the_end_of_the_text_stays_in_the_span() {
        assert_eq!(spans("abcд"), [(ULScript_Latin, " abcд ".into(), false)]);
    }

    #[test]
    fn words_longer_than_the_buffer_in_total_are_split_near_the_middle() {
        // 50000 bytes: at least kMaxScriptBytes and less than twice it, so
        // the first span is cut at a space once it reaches 25000 bytes.
        assert_eq!(
            lengths(&"abcd ".repeat(10_000)),
            [(25_001, true), (25_001, false)]
        );
    }

    #[test]
    fn letters_without_spaces_are_cut_when_the_buffer_fills() {
        // The letters stop at kMaxScriptBytes (40928) bytes with the space
        // before them; a space is put after them.
        assert_eq!(
            lengths(&"a".repeat(50_000)),
            [(40_929, true), (9_075, false)]
        );
    }
}
