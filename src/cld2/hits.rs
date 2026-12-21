// Finding the letter groups of a span that are in the scoring tables
// (hits).
//
// Rewritten in Rust from the C++ CLD2 (cldutil.cc and cldutil.h), keeping
// the behavior of the functions the detector calls. Those files carry the
// following notices:
//
// cldutil.cc: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil.cc: Author: dsites@google.com (Dick Sites)
// cldutil.h: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil.h: Author: dsites@google.com (Dick Sites)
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

use super::hash::{self, TableSummary};
use super::score::{ScoringHit, ScoringHitBuffer};
use super::tables::{
    ADVANCE_ONE_CHAR, ADVANCE_ONE_CHAR_BUT_SPACE, ADVANCE_ONE_CHAR_SPACE_VOWEL, UTF8_LEN,
};
use super::utf8::{StateMachine, property_big_one_byte};

/// `kMinCJKUTF8CharBytes`.
const MIN_CJK_UTF8_CHAR_BYTES: usize = 3;

/// The high bit of a base hit's subscript, set when it is in the second
/// quadgram table (`indirect_flag`).
pub(crate) const SECOND_TABLE_FLAG: u32 = 0x8000_0000;

fn advance(table: &[u8; 256], byte: u8) -> usize {
    usize::from(table[usize::from(byte)])
}

/// The subscript in `table`'s indirect array of `probs`, an entry found in
/// `table`.
fn indirect(probs: u32, table: &TableSummary) -> i32 {
    (probs & !table.key_mask) as i32
}

/// The hit for `probs`, an entry found in `table`, at `offset`.
fn hit(offset: usize, probs: u32, table: &TableSummary) -> ScoringHit {
    ScoringHit {
        offset: offset as i32,
        indirect: indirect(probs, table),
    }
}

/// `GetUniHits`: the CJK characters of `text[letter_offset..letter_limit]`
/// that have a value in `unigram`, until the base hits are full. Each hit's
/// offset is that of the character after it. Returns the offset where it
/// stopped, after putting an entry with that offset after the hits.
pub(crate) fn get_uni_hits(
    unigram: &StateMachine,
    text: &[u8],
    letter_offset: usize,
    letter_limit: usize,
    hb: &mut ScoringHitBuffer,
) -> usize {
    let mut src = letter_offset;
    let mut next_base = hb.next_base;
    if text[src] == b' ' {
        src += 1;
    }
    while src < letter_limit {
        let len = advance(&ADVANCE_ONE_CHAR, text[src]);
        let at = src;
        src += len;
        let (propval, _) = property_big_one_byte(unigram, &text[at..at + len]);
        if propval > 0 {
            hb.base[next_base] = ScoringHit {
                offset: src as i32,
                indirect: i32::from(propval),
            };
            next_base += 1;
        }
        if next_base >= hb.max_scoring_hits {
            break;
        }
    }
    hb.next_base = next_base;
    hb.base[next_base] = ScoringHit {
        offset: src as i32,
        indirect: 0,
    };
    src
}

/// `GetBiHits`: the pairs of CJK characters of
/// `text[letter_offset..letter_limit]` in the delta-bigram table `delta` and
/// the distinct-bigram table `distinct`, until either kind is full. Puts an
/// entry with the offset where it stopped after the hits of each kind.
pub(crate) fn get_bi_hits(
    delta: &TableSummary,
    distinct: &TableSummary,
    text: &[u8],
    letter_offset: usize,
    letter_limit: usize,
    hb: &mut ScoringHitBuffer,
) {
    let mut src = letter_offset;
    let mut next_delta = hb.next_delta;
    let mut next_distinct = hb.next_distinct;
    // Two hits can be added per character.
    let next_distinct_limit = hb.max_scoring_hits - 1;
    while src < letter_limit {
        let len = advance(&ADVANCE_ONE_CHAR, text[src]);
        let len2 = advance(&ADVANCE_ONE_CHAR, text[src + len]) + len;
        if MIN_CJK_UTF8_CHAR_BYTES * 2 <= len2 {
            let bihash = hash::bi_hash_v2(text, src, len2);
            let probs = delta.lookup_quad(bihash);
            if probs != 0 {
                hb.delta[next_delta] = hit(src, probs, delta);
                next_delta += 1;
            }
            let probs = distinct.lookup_quad(bihash);
            if probs != 0 {
                hb.distinct[next_distinct] = hit(src, probs, distinct);
                next_distinct += 1;
            }
        }
        src += len;
        if next_delta >= hb.max_scoring_hits || next_distinct >= next_distinct_limit {
            break;
        }
    }
    hb.end_delta_and_distinct(next_delta, next_distinct, src);
}

/// `GetQuadHits`: the quadgrams of `text[letter_offset..letter_limit]` in
/// the quadgram table `quad` (or else `quad2`), skipping a repeat of either
/// of the last two hits, until the base hits are full. Returns the offset
/// where it stopped, after putting an entry with that offset after the hits.
pub(crate) fn get_quad_hits(
    quad: &TableSummary,
    quad2: &TableSummary,
    text: &[u8],
    letter_offset: usize,
    letter_limit: usize,
    hb: &mut ScoringHitBuffer,
) -> usize {
    let mut src = letter_offset;
    let mut next_base = hb.next_base;
    let mut recent = RecentHashes::<u32>::default();
    if text[src] == b' ' {
        src += 1;
    }
    while src < letter_limit {
        // A quadgram is up to 4 characters, stopping at a space.
        let mut src_end = src;
        src_end += advance(&ADVANCE_ONE_CHAR_BUT_SPACE, text[src_end]);
        src_end += advance(&ADVANCE_ONE_CHAR_BUT_SPACE, text[src_end]);
        let src_mid = src_end;
        src_end += advance(&ADVANCE_ONE_CHAR_BUT_SPACE, text[src_end]);
        src_end += advance(&ADVANCE_ONE_CHAR_BUT_SPACE, text[src_end]);
        let quadhash = hash::quad_hash_v2(text, src, src_end - src);
        if !recent.contains(quadhash)
            && let Some(subscript) = lookup_quad(quad, quad2, quadhash)
        {
            recent.push(quadhash);
            hb.base[next_base] = ScoringHit {
                offset: src as i32,
                indirect: subscript,
            };
            next_base += 1;
        }
        // Past the word at its end, else 2 characters on.
        src = if text[src_end] == b' ' {
            src_end
        } else {
            src_mid
        };
        // Over the space at the end of a word, or an ASCII vowel inside one.
        src = if src < letter_limit {
            src + advance(&ADVANCE_ONE_CHAR_SPACE_VOWEL, text[src])
        } else {
            letter_limit
        };
        if next_base >= hb.max_scoring_hits {
            break;
        }
    }
    hb.next_base = next_base;
    hb.base[next_base] = ScoringHit {
        offset: src as i32,
        indirect: 0,
    };
    src
}

/// The subscript of the base hit for `quadhash`: looked up in `quad`, then
/// in `quad2` if it has buckets, with [`SECOND_TABLE_FLAG`] set for a hit
/// there. `None` when neither holds it.
fn lookup_quad(quad: &TableSummary, quad2: &TableSummary, quadhash: u32) -> Option<i32> {
    let probs = quad.lookup_quad(quadhash);
    if probs != 0 {
        return Some(indirect(probs, quad));
    }
    if quad2.size == 0 {
        return None;
    }
    let probs = quad2.lookup_quad(quadhash);
    (probs != 0).then(|| (indirect(probs, quad2) as u32 | SECOND_TABLE_FLAG) as i32)
}

/// The last two hashes, written in turn (`prior_quadhash`,
/// `prior_octahash`).
#[derive(Default)]
struct RecentHashes<T> {
    hashes: [T; 2],
    next: usize,
}

impl<T: Copy + PartialEq> RecentHashes<T> {
    fn contains(&self, hash: T) -> bool {
        self.hashes.contains(&hash)
    }

    fn push(&mut self, hash: T) {
        self.hashes[self.next] = hash;
        self.next = 1 - self.next;
    }

    /// The hash pushed before the last one.
    fn older(&self) -> T {
        self.hashes[self.next]
    }
}

/// `GetOctaHits`: the words (up to 8 characters) of
/// `text[letter_offset..=letter_limit]` in the delta-octagram table `delta`
/// and the distinct-octagram table `distinct`, and the pairs of words in
/// `distinct`, skipping a repeat of either of the last two words, until
/// either kind is full. Puts an entry with the offset where it stopped after
/// the hits of each kind.
pub(crate) fn get_octa_hits(
    delta: &TableSummary,
    distinct: &TableSummary,
    text: &[u8],
    letter_offset: usize,
    letter_limit: usize,
    hb: &mut ScoringHitBuffer,
) {
    let mut src = letter_offset;
    // Includes the space after the last word.
    let srclimit = letter_limit + 1;
    let mut next_delta = hb.next_delta;
    let mut next_distinct = hb.next_distinct;
    // Two hits can be added per word.
    let next_distinct_limit = hb.max_scoring_hits - 1;
    let mut recent = RecentHashes::<u64>::default();
    let mut charcount = 0;
    if text[src] == b' ' {
        src += 1;
    }
    let mut prior_word_start = src;
    let mut word_start = src;
    let mut word_end = word_start;
    while src < srclimit {
        if text[src] == b' ' {
            let wordhash40 = hash::octa_hash40(text, word_start, word_end - word_start);
            if !recent.contains(wordhash40) {
                recent.push(wordhash40);
                let prior_hash = recent.older();
                if prior_hash != 0 && prior_hash != wordhash40 {
                    let probs = distinct.lookup_octa(hash::pair_hash(prior_hash, wordhash40));
                    if probs != 0 {
                        hb.distinct[next_distinct] = hit(prior_word_start, probs, distinct);
                        next_distinct += 1;
                    }
                }
                let probs = distinct.lookup_octa(wordhash40);
                if probs != 0 {
                    hb.distinct[next_distinct] = hit(word_start, probs, distinct);
                    next_distinct += 1;
                }
                let probs = delta.lookup_octa(wordhash40);
                if probs != 0 {
                    hb.delta[next_delta] = hit(word_start, probs, delta);
                    next_delta += 1;
                }
            }
            charcount = 0;
            prior_word_start = word_start;
            word_start = src + 1;
            word_end = word_start;
        } else {
            charcount += 1;
        }
        src += advance(&UTF8_LEN, text[src]);
        if charcount <= 8 {
            word_end = src;
        }
        if next_delta >= hb.max_scoring_hits || next_distinct >= next_distinct_limit {
            break;
        }
    }
    hb.end_delta_and_distinct(next_delta, next_distinct, src);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cld2::hash::{CJK_DELTA_BI, DELTA_OCTA, DISTINCT_BI, DISTINCT_OCTA, QUAD, QUAD2};

    /// `words` as a span: a space before them, and the padding a span gets.
    fn span(words: &str) -> Vec<u8> {
        let mut text = format!(" {words}").into_bytes();
        text.extend_from_slice(b"   \0");
        text
    }

    fn offsets_and_subscripts(hits: &[ScoringHit], shift: i32) -> Vec<(i32, i32)> {
        hits.iter()
            .map(|h| (h.offset + shift, h.indirect))
            .collect()
    }

    /// The first `count` different words of the C++ unit test texts (2 to 8
    /// lowercase ASCII letters) that `table` holds by themselves.
    fn words_in(table: &TableSummary, count: usize) -> Vec<&'static str> {
        let texts = include_str!("tables/unittest_texts.tsv");
        let in_table = |word: &str| {
            let padded = format!(" {word}        ");
            table.lookup_octa(hash::octa_hash40(padded.as_bytes(), 1, word.len())) != 0
        };
        let mut words = Vec::new();
        let candidates = texts
            .split_whitespace()
            .filter(|w| (2..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()));
        for word in candidates {
            if words.len() < count && !words.contains(&word) && in_table(word) {
                words.push(word);
            }
        }
        assert_eq!(words.len(), count);
        words
    }

    #[test]
    fn a_part_that_starts_at_a_space_gives_the_hits_from_the_character_after_it() {
        // GetQuadHits 338 and GetOctaHits 445 skip one space at the start,
        // so an extra space gives the same hits one byte on.
        let mut words = words_in(&DELTA_OCTA, 3);
        words.extend(words_in(&DISTINCT_OCTA, 3));
        let words = words.join(" ");
        let (text, spaced) = (span(&words), span(&format!(" {words}")));
        let limit = words.len() + 1;
        let (mut hb, mut hb_spaced) = (ScoringHitBuffer::new(), ScoringHitBuffer::new());
        let next = get_quad_hits(&QUAD, &QUAD2, &text, 1, limit, &mut hb);
        let next_spaced = get_quad_hits(&QUAD, &QUAD2, &spaced, 1, limit + 1, &mut hb_spaced);
        assert_eq!(next_spaced, next + 1);
        get_octa_hits(&DELTA_OCTA, &DISTINCT_OCTA, &text, 1, next, &mut hb);
        get_octa_hits(
            &DELTA_OCTA,
            &DISTINCT_OCTA,
            &spaced,
            1,
            next_spaced,
            &mut hb_spaced,
        );
        assert!(hb.next_base > 0 && hb.next_delta > 0 && hb.next_distinct > 0);
        for (hits, hits_spaced, count) in [
            (&hb.base, &hb_spaced.base, hb.next_base),
            (&hb.delta, &hb_spaced.delta, hb.next_delta),
            (&hb.distinct, &hb_spaced.distinct, hb.next_distinct),
        ] {
            // With the entry after the hits, which holds where they stop.
            assert_eq!(
                offsets_and_subscripts(&hits_spaced[..=count], 0),
                offsets_and_subscripts(&hits[..=count], 1)
            );
        }
    }

    /// The octagram hits of three words of `table`, each looked up every
    /// time as none repeats either of the two words before it (GetOctaHits
    /// 461-462), 400 times over, and the length of those 1200 words.
    fn octa_hits_of_repeats(table: &TableSummary) -> (Box<ScoringHitBuffer>, usize) {
        let all = vec![words_in(table, 3).join(" "); 400].join(" ");
        let text = span(&all);
        let mut hb = ScoringHitBuffer::new();
        get_octa_hits(
            &DELTA_OCTA,
            &DISTINCT_OCTA,
            &text,
            1,
            all.len() + 1,
            &mut hb,
        );
        (hb, all.len())
    }

    #[test]
    fn octa_hits_stop_when_the_delta_hits_are_full() {
        // GetOctaHits 520.
        let (hb, len) = octa_hits_of_repeats(&DELTA_OCTA);
        assert_eq!(hb.next_delta, hb.max_scoring_hits);
        // It stopped before the last of the 1200 words.
        assert!((hb.delta[hb.next_delta].offset as usize) < len);
    }

    #[test]
    fn octa_hits_stop_when_the_distinct_hits_are_full() {
        // GetOctaHits 521: the limit is one under kMaxScoringHits, as a word
        // can add two distinct hits (473-492).
        let (hb, len) = octa_hits_of_repeats(&DISTINCT_OCTA);
        assert!(hb.next_distinct >= hb.max_scoring_hits - 1);
        assert!(hb.next_delta < hb.max_scoring_hits);
        assert!((hb.distinct[hb.next_distinct].offset as usize) < len);
    }

    #[test]
    fn quad_hits_skip_a_repeat_of_the_last_two_hits() {
        // " the the the " has the quadgram " the " three times; only the
        // first is a hit.
        let mut text = b" the the the ".to_vec();
        text.extend_from_slice(b"   \0");
        let mut hb = ScoringHitBuffer::new();
        let next = get_quad_hits(&QUAD, &QUAD2, &text, 1, 13, &mut hb);
        assert_eq!(next, 13);
        assert_eq!(hb.next_base, 1);
        assert_eq!(hb.base[0].offset, 1);
        assert_eq!(hb.base[1].offset, 13);
    }

    #[test]
    fn a_quadgram_found_only_in_the_second_table_gets_the_high_bit() {
        // GetQuadHits looks in quadgram_obj2 only when quadgram_obj misses it
        // and quadgram_obj2 has buckets, and sets the high bit (0x80000000u)
        // of a subscript found there (cldutil.cc 354-373). The expected
        // values write the bit as the C++ does, not as SECOND_TABLE_FLAG.
        // kQuad_obj2 has no buckets, so the quadgram table stands in for a
        // second table here, after a table that misses the quadgram.
        let text = span("the");
        let quadhash = hash::quad_hash_v2(&text, 1, 3);
        let probs = QUAD.lookup_quad(quadhash);
        assert_ne!(probs, 0);
        assert_eq!(CJK_DELTA_BI.lookup_quad(quadhash), 0);
        let subscript = probs & !QUAD.key_mask;
        assert_eq!(
            lookup_quad(&QUAD, &CJK_DELTA_BI, quadhash),
            Some(subscript as i32)
        );
        assert_eq!(
            lookup_quad(&CJK_DELTA_BI, &QUAD, quadhash),
            Some((subscript | 0x8000_0000) as i32)
        );
        // Not in either table: the distinct-bigram table has a bucket, all
        // of whose entries are 0.
        assert_ne!(DISTINCT_BI.size, 0);
        assert_eq!(DISTINCT_BI.lookup_quad(quadhash), 0);
        assert_eq!(lookup_quad(&CJK_DELTA_BI, &DISTINCT_BI, quadhash), None);
        // A second table with no buckets is not looked in.
        assert_eq!(lookup_quad(&CJK_DELTA_BI, &QUAD2, quadhash), None);
    }
}
