// Removing text that would skew the scores: stretches of a span that are
// mostly spaces or repeat what came just before (squeezing), and words that
// repeat earlier text.
//
// Rewritten in Rust from the C++ CLD2 (compact_lang_det_impl.cc), keeping
// the behavior of the functions the detector calls for plain text. That
// file carries the following notices:
//
// compact_lang_det_impl.cc: Copyright 2013 Google Inc. All Rights Reserved.
// compact_lang_det_impl.cc: Author: dsites@google.com (Dick Sites)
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
//
// Every function works in place on a span buffer: the span is
// `buf[..len]`, and at least three spaces and a NUL follow it, which the
// scans rely on to stop.

/// `kPredictionTableSize`.
const PREDICTION_TABLE_SIZE: usize = 4096;
/// `kCheapSqueezeTestLen`.
const CHEAP_SQUEEZE_TEST_LEN: usize = 256;
/// `kSpacesTriggerPercent`.
const SPACES_TRIGGER_PERCENT: usize = 25;
/// `kPredictTriggerPercent`.
const PREDICT_TRIGGER_PERCENT: usize = 67;
/// `kChunksizeDefault`.
const CHUNKSIZE_DEFAULT: usize = 48;
/// `kSpacesThreshPercent`.
const SPACES_THRESH_PERCENT: usize = 25;
/// `kPredictThreshPercent`.
const PREDICT_THRESH_PERCENT: usize = 40;
/// `kMaxSpaceScan`.
const MAX_SPACE_SCAN: usize = 32;

/// The cheap predictor of the next character: a 12-bit hash of the
/// characters before picks the character that came after them last time.
/// Characters are their UTF-8 bytes read as one big-endian number.
pub(crate) struct Predictor {
    hash: usize,
    table: Box<[u32; PREDICTION_TABLE_SIZE]>,
}

impl Predictor {
    pub(crate) fn new() -> Self {
        Predictor {
            hash: 0,
            table: Box::new([0; PREDICTION_TABLE_SIZE]),
        }
    }

    /// The hash of the last characters, for the trace lines.
    pub(crate) fn hash(&self) -> usize {
        self.hash
    }

    /// Whether `c` is the predicted character; learns it either way.
    fn predict(&mut self, c: u32) -> bool {
        let predicted = self.table[self.hash] == c;
        self.table[self.hash] = c;
        self.hash = ((self.hash << 4) ^ c as usize) & 0xfff;
        predicted
    }
}

/// The length of the character starting with `first`. A byte below 0xc0,
/// a continuation byte included, counts as one character.
fn char_len(first: u8) -> usize {
    if first < 0xc0 {
        1
    } else if first & 0xe0 == 0xc0 {
        2
    } else if first & 0xf0 == 0xe0 {
        3
    } else {
        4
    }
}

/// The character `first` and the bytes after it in `buf[at + 1..at + len]`
/// make, read as one big-endian number.
fn char_value(first: u8, buf: &[u8], at: usize, len: usize) -> u32 {
    (1..len).fold(u32::from(first), |c, i| (c << 8) | u32::from(buf[at + i]))
}

/// The character at `buf[at]` and its length.
fn char_at(buf: &[u8], at: usize) -> (u32, usize) {
    let len = char_len(buf[at]);
    (char_value(buf[at], buf, at, len), len)
}

/// `CountPredictedBytes`: the bytes of the correctly predicted characters
/// in `buf[start..start + len]`. A character that starts before the end
/// is read whole.
fn count_predicted_bytes(buf: &[u8], start: usize, len: usize, predictor: &mut Predictor) -> usize {
    let mut count = 0;
    let mut at = start;
    while at < start + len {
        let (c, incr) = char_at(buf, at);
        at += incr;
        if predictor.predict(c) {
            count += incr;
        }
    }
    count
}

/// `CountSpaces4`: the spaces in `buf[start..start + len]`, leaving out
/// the last `len % 4` bytes.
fn count_spaces4(buf: &[u8], start: usize, len: usize) -> usize {
    buf[start..start + (len & !3)]
        .iter()
        .filter(|&&b| b == b' ')
        .count()
}

/// `CheapSqueezeTriggerTest`: whether the first 256 bytes of the span are
/// at least 25% spaces or 67% predicted, so the text should be squeezed.
pub(crate) fn cheap_squeeze_trigger_test(buf: &[u8], len: usize) -> bool {
    let testsize = CHEAP_SQUEEZE_TEST_LEN;
    if len < testsize {
        return false;
    }
    let space_thresh = (testsize * SPACES_TRIGGER_PERCENT) / 100;
    let predict_thresh = (testsize * PREDICT_TRIGGER_PERCENT) / 100;
    count_spaces4(buf, 0, testsize) >= space_thresh
        || count_predicted_bytes(buf, 0, testsize, &mut Predictor::new()) >= predict_thresh
}

/// `BackscanToSpace`: how far to go back from `buf[at]` to the start of a
/// word, looking at most 32 bytes back and not before `buf[0]`. Without a
/// space, how far to the start of a character, else 0.
fn backscan_to_space(buf: &[u8], at: usize) -> usize {
    let limit = at.min(MAX_SPACE_SCAN);
    if let Some(n) = (0..limit).find(|&n| buf[at - n - 1] == b' ') {
        return n;
    }
    (0..limit)
        .find(|&n| buf[at - n] & 0xc0 != 0x80)
        .unwrap_or(0)
}

/// `ForwardscanToSpace`: how far to go forward from `buf[at]` to the start
/// of a word, looking at most `limit` (and 32) bytes on. Without a space,
/// how far to the start of a character, else 0.
fn forwardscan_to_space(buf: &[u8], at: usize, limit: usize) -> usize {
    let limit = limit.min(MAX_SPACE_SCAN);
    if let Some(n) = (0..limit).find(|&n| buf[at + n] == b' ') {
        return n + 1;
    }
    (0..limit)
        .find(|&n| buf[at + n] & 0xc0 != 0x80)
        .unwrap_or(0)
}

/// Ends a span shortened to `new_len` bytes from `len`: three spaces and a
/// NUL after it if they fit before the old end, else one space.
fn pad_end(buf: &mut [u8], new_len: usize, len: usize) {
    if new_len + 3 < len {
        buf[new_len..new_len + 4].copy_from_slice(b"   \0");
    } else if new_len < len {
        buf[new_len] = b' ';
    }
}

/// `CheapSqueezeInplace` with the default chunk size: removes the 48-byte
/// chunks of the span that are at least 25% spaces or 40% predicted,
/// cutting at word starts where it can. Returns the new length.
pub(crate) fn cheap_squeeze_inplace(buf: &mut [u8], len: usize) -> usize {
    let chunksize = CHUNKSIZE_DEFAULT;
    let space_thresh = (chunksize * SPACES_THRESH_PERCENT) / 100;
    let predict_thresh = (chunksize * PREDICT_THRESH_PERCENT) / 100;
    let mut predictor = Predictor::new();
    let (mut src, mut dst) = (0, 0);
    let mut skipping = false;
    while src < len {
        let mut chunk = chunksize.min(len - src);
        // To a character boundary; the spaces after the span stop this.
        while buf[src + chunk] & 0xc0 == 0x80 {
            chunk += 1;
        }
        let space_n = count_spaces4(buf, src, chunk);
        let predb_n = count_predicted_bytes(buf, src, chunk, &mut predictor);
        if space_n >= space_thresh || predb_n >= predict_thresh {
            if !skipping {
                dst -= backscan_to_space(buf, dst);
                // The span keeps its leading space.
                if dst == 0 {
                    buf[dst] = b' ';
                    dst += 1;
                }
                skipping = true;
            }
        } else {
            if skipping {
                let n = forwardscan_to_space(buf, src, chunk);
                src += n;
                chunk -= n;
                skipping = false;
            }
            buf.copy_within(src..src + chunk, dst);
            dst += chunk;
        }
        src += chunk;
    }
    pad_end(buf, dst, len);
    dst
}

/// `CheapRepWordsInplace`: removes the words (each with the space after
/// it) of which more than half the bytes are predicted, the space before
/// the word counted. `predictor` carries on over the spans of the text.
/// Returns the new length.
pub(crate) fn cheap_rep_words_inplace(
    buf: &mut [u8],
    len: usize,
    predictor: &mut Predictor,
) -> usize {
    let (mut src, mut dst) = (0, 0);
    let mut word_dst = 0;
    let mut good_predict_bytes = 0;
    let mut word_length_bytes = 0;
    while src < len {
        let first = buf[src];
        let incr = char_len(first);
        buf[dst] = first;
        dst += 1;
        if first == b' ' {
            if good_predict_bytes * 2 > word_length_bytes {
                dst = word_dst;
            }
            word_dst = dst;
            good_predict_bytes = 0;
            word_length_bytes = 0;
        }
        // Byte by byte, then read, as the C++ does: when copying 1 or 2
        // bytes back, this overwrites bytes of the character before they
        // are read, and the predictor sees the changed character.
        for i in 1..incr {
            buf[dst] = buf[src + i];
            dst += 1;
        }
        let c = char_value(first, buf, src, incr);
        src += incr;
        word_length_bytes += incr;
        if predictor.predict(c) {
            good_predict_bytes += incr;
        }
    }
    pad_end(buf, dst, len);
    dst
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cld2::test_support::{FNV_START, Lcg, feed};

    /// FNV-1a 64 of the results a C++ program got from the C++ CLD2
    /// squeezing functions over the same buffers as
    /// [`every_squeeze_and_repeat_removal_matches_the_cpp`].
    const CPP_SQUEEZE_SWEEP_FNV: u64 = 0x75bf_074a_8ff8_9ddf;

    /// Characters of 1 to 4 bytes for the sweep buffers.
    const POOL: [&str; 24] = [
        "a", "b", "c", "d", "e", "g", "i", "k", "n", "o", "r", "s", "t", "u", "é", "д", "ж", "ü",
        "あ", "中", "ア", "한", "𠀋", "😀",
    ];

    /// Makes the buffers of the C++ sweep program from the same numbers.
    struct SpanMaker(Lcg);

    impl SpanMaker {
        fn next(&mut self) -> usize {
            self.0.next()
        }

        fn char(&mut self) -> &'static str {
            POOL[self.next() % POOL.len()]
        }

        fn word(&mut self, len: usize) -> String {
            (0..len).map(|_| self.char()).collect()
        }

        /// A leading space and at least 1..=3000 bytes of words, each
        /// followed by a space, in blocks of short words, one word
        /// repeated, varied words, one long word, or one character
        /// repeated.
        fn span(&mut self) -> String {
            let mut s = String::from(" ");
            let target = self.next() % 3000 + 1;
            while s.len() - 1 < target {
                match self.next() % 5 {
                    0 => {
                        for _ in 0..self.next() % 40 + 1 {
                            s += self.char();
                            s += " ";
                        }
                    }
                    1 => {
                        let len = self.next() % 8 + 1;
                        let word = self.word(len);
                        for _ in 0..self.next() % 30 + 1 {
                            s += &word;
                            s += " ";
                        }
                    }
                    2 => {
                        for _ in 0..self.next() % 60 + 1 {
                            let len = self.next() % 10 + 1;
                            s += &self.word(len);
                            s += " ";
                        }
                    }
                    3 => {
                        // Longer than the 32 bytes the forward scan looks
                        // for a space in.
                        let len = self.next() % 80 + 20;
                        s += &self.word(len);
                        s += " ";
                    }
                    _ => {
                        let c = self.char();
                        s += &c.repeat(self.next() % 100 + 1);
                        s += " ";
                    }
                }
            }
            s
        }
    }

    fn feed_bytes(hash: &mut u64, bytes: &[u8]) {
        for &b in bytes {
            feed(hash, u64::from(b), 1);
        }
    }

    #[test]
    fn every_squeeze_and_repeat_removal_matches_the_cpp() {
        let mut maker = SpanMaker(Lcg::new());
        let mut predictor1 = Predictor::new();
        let mut predictor2 = Predictor::new();
        let mut hash = FNV_START;
        for _ in 0..5000 {
            let text = maker.span();
            let len = text.len();
            let orig = span(&text);
            let trig = cheap_squeeze_trigger_test(&orig, len);
            let mut sq = orig.clone();
            let sq_len = cheap_squeeze_inplace(&mut sq, len);
            feed(&mut hash, u64::from(trig), 1);
            feed(&mut hash, sq_len as u64, 4);
            feed_bytes(&mut hash, &sq);
            let mut rep = orig.clone();
            let rep_len = cheap_rep_words_inplace(&mut rep, len, &mut predictor1);
            feed(&mut hash, rep_len as u64, 4);
            feed(&mut hash, predictor1.hash() as u64, 4);
            feed_bytes(&mut hash, &rep);
            let rep2_len = cheap_rep_words_inplace(&mut sq, sq_len, &mut predictor2);
            feed(&mut hash, rep2_len as u64, 4);
            feed(&mut hash, predictor2.hash() as u64, 4);
            feed_bytes(&mut hash, &sq);
        }
        assert_eq!(hash, CPP_SQUEEZE_SWEEP_FNV);
    }

    fn span(text: &str) -> Vec<u8> {
        let mut buf = text.as_bytes().to_vec();
        buf.extend_from_slice(b"   \0");
        buf
    }

    #[test]
    fn the_third_abc_is_removed_once_the_predictor_has_learned_it() {
        let mut buf = span(" abc abc abc xyz ");
        let len = buf.len() - 4;
        let new_len = cheap_rep_words_inplace(&mut buf, len, &mut Predictor::new());
        // The hash holds about the last three characters. In the 2nd
        // " abc", only "c" is predicted, as " ab" came before it in the 1st
        // too. In the 3rd, all 4 bytes " abc" are, and 4 * 2 > 4.
        assert_eq!(&buf[..new_len], b" abc abc xyz ");
        assert_eq!(&buf[new_len..new_len + 4], b"   \0");
    }

    #[test]
    fn the_trigger_needs_256_bytes_and_a_quarter_of_them_spaces() {
        let spaced = span(&" a".repeat(200));
        assert!(cheap_squeeze_trigger_test(&spaced, 400));
        assert!(!cheap_squeeze_trigger_test(&spaced, 255));
    }

    #[test]
    fn a_spaced_out_first_chunk_goes_and_the_span_still_starts_with_a_space() {
        // 48 bytes of 24 spaces, then a space and 47 bytes that repeat no
        // 3 characters, so only that space is predicted.
        let kept = "bcdefghijklmnopqrstuvwxyz0123456789BCDEFGHIJKLM";
        let text = format!("{} {kept}", " a".repeat(24));
        let mut buf = span(&text);
        let new_len = cheap_squeeze_inplace(&mut buf, text.len());
        assert_eq!(&buf[..new_len], format!(" {kept}").as_bytes());
        assert_eq!(&buf[new_len..new_len + 4], b"   \0");
    }
}
