// Score sums: per language within one chunk of text (`Tote`), and per
// language over the whole text (`DocTote`).
//
// Rewritten in Rust from the C++ CLD2 (tote.cc and tote.h), keeping the
// behavior of the methods the detector calls, and from the C++ CLD2
// (compact_lang_det_impl.cc), keeping how its functions change the slots of
// a `DocTote`. Those files carry the following notices:
//
// tote.cc: Copyright 2013 Google Inc. All Rights Reserved.
// tote.cc: Author: dsites@google.com (Dick Sites)
// tote.h: Copyright 2013 Google Inc. All Rights Reserved.
// tote.h: Author: dsites@google.com (Dick Sites)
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

/// `Tote`: score sums for the 256 per-script language numbers of one chunk.
/// Scores are `uint16` and wrap like the C++ ones.
pub(crate) struct Tote {
    /// One bit for each group of 4 scores that has been added to; the
    /// scores of the other groups are stale.
    in_use_mask: u64,
    score_count: i32,
    score: [u16; 256],
}

impl Tote {
    pub(crate) fn new() -> Self {
        Tote {
            in_use_mask: 0,
            score_count: 0,
            score: [0; 256],
        }
    }

    pub(crate) fn add_score_count(&mut self) {
        self.score_count += 1;
    }

    pub(crate) fn score_count(&self) -> i32 {
        self.score_count
    }

    pub(crate) fn add(&mut self, key: u8, delta: i32) {
        let group = usize::from(key >> 2);
        let group_bit = 1u64 << group;
        if self.in_use_mask & group_bit == 0 {
            self.score[group * 4..group * 4 + 4].fill(0);
            self.in_use_mask |= group_bit;
        }
        let score = &mut self.score[usize::from(key)];
        *score = score.wrapping_add(delta as u16);
    }

    /// `GetScore`. The C++ is called with -1 (no key) only when nothing was
    /// added. It then reads `score_[-1]`, outside the array, which C++ leaves
    /// undefined; in the layout of tote.h 52-59 on a little-endian target,
    /// those bytes are the upper half of `score_count_`, which is 0 for any
    /// count below 65536.
    pub(crate) fn score(&self, key: i32) -> i32 {
        match usize::try_from(key) {
            Ok(key) => i32::from(self.score[key]),
            Err(_) => self.score_count >> 16,
        }
    }

    /// `CurrentTopThreeKeys`: the keys with the three highest scores, -1
    /// where there are fewer. Of equal scores, the lower key comes first.
    pub(crate) fn top_three_keys(&self) -> [i32; 3] {
        let mut key3 = [-1; 3];
        let mut score3 = [-1; 3];
        for group in (0..64).filter(|group| self.in_use_mask & (1u64 << group) != 0) {
            for (key, &score) in self.score.iter().enumerate().skip(group * 4).take(4) {
                insert_top_three(&mut key3, &mut score3, key as i32, i32::from(score));
            }
        }
        key3
    }
}

/// Puts `key` into the top three if its score is higher than the third.
fn insert_top_three(key3: &mut [i32; 3], score3: &mut [i32; 3], key: i32, score: i32) {
    let Some(at) = (0..3).find(|&i| score > score3[i]) else {
        return;
    };
    for i in (at + 1..3).rev() {
        key3[i] = key3[i - 1];
        score3[i] = score3[i - 1];
    }
    key3[at] = key;
    score3[at] = score;
}

/// `DocTote::kMaxSize_`.
pub(crate) const DOC_TOTE_SIZE: usize = 24;
/// `DocTote::kUnusedKey`.
pub(crate) const UNUSED_KEY: u16 = 0xffff;

/// `DocTote`: bytes, score and reliability per language over the whole
/// text, in 24 slots. A language goes into one of three slots its number
/// picks; when all three are taken, it replaces the one with fewest bytes.
pub(crate) struct DocTote {
    /// `incr_count_`: the number of `add` calls. Only the trace lines read
    /// it (in the C++, only `Dump`). It is counted here, as `add` is the
    /// only place that sees every call: a slot taken over by another
    /// language loses its count.
    incr_count: i32,
    sorted: bool,
    key: [u16; DOC_TOTE_SIZE],
    value: [i32; DOC_TOTE_SIZE],
    score: [i32; DOC_TOTE_SIZE],
    reliability: [i32; DOC_TOTE_SIZE],
}

impl DocTote {
    /// Unlike the C++, sets the values of unused slots to 0; the C++ leaves
    /// them unset and does not read them.
    pub(crate) fn new() -> Self {
        DocTote {
            incr_count: 0,
            sorted: false,
            key: [UNUSED_KEY; DOC_TOTE_SIZE],
            value: [0; DOC_TOTE_SIZE],
            score: [0; DOC_TOTE_SIZE],
            reliability: [0; DOC_TOTE_SIZE],
        }
    }

    /// The three slots `key` can go into.
    fn slots(key: u16) -> [usize; 3] {
        let sub0 = usize::from(key & 15);
        [sub0, sub0 ^ 8, usize::from(key & 7) + 16]
    }

    /// `Add`: adds `bytes` bytes of text in `key` with `score`, and
    /// `reliability` (0..100) weighted by the bytes.
    pub(crate) fn add(&mut self, key: u16, bytes: i32, score: i32, reliability: i32) {
        self.incr_count += 1;
        let slots = Self::slots(key);
        if let Some(&sub) = slots.iter().find(|&&sub| self.key[sub] == key) {
            self.value[sub] += bytes;
            self.score[sub] += score;
            self.reliability[sub] += reliability * bytes;
            return;
        }
        let alloc = match slots.iter().find(|&&sub| self.key[sub] == UNUSED_KEY) {
            Some(&sub) => sub,
            None => self.fewest_bytes(slots),
        };
        self.key[alloc] = key;
        self.value[alloc] = bytes;
        self.score[alloc] = score;
        self.reliability[alloc] = reliability * bytes;
    }

    /// The slot with the fewest bytes, the first one on a tie.
    fn fewest_bytes(&self, slots: [usize; 3]) -> usize {
        let mut alloc = slots[0];
        for &sub in &slots[1..] {
            if self.value[sub] < self.value[alloc] {
                alloc = sub;
            }
        }
        alloc
    }

    /// `Find`: the slot holding `key`.
    pub(crate) fn find(&self, key: u16) -> Option<usize> {
        if self.sorted {
            return self.key.iter().position(|&k| k == key);
        }
        Self::slots(key)
            .into_iter()
            .find(|&sub| self.key[sub] == key)
    }

    /// `Sort`: moves the `n` slots with the most bytes to the front, most
    /// first, and sets the bytes of unused slots to -1. Equal slots keep
    /// their order.
    pub(crate) fn sort(&mut self, n: usize) {
        for sub in 0..n {
            if self.key[sub] == UNUSED_KEY {
                self.value[sub] = -1;
            }
            for sub2 in sub + 1..DOC_TOTE_SIZE {
                if self.key[sub2] == UNUSED_KEY {
                    self.value[sub2] = -1;
                }
                if self.value[sub] < self.value[sub2] {
                    self.swap(sub, sub2);
                }
            }
        }
        self.sorted = true;
    }

    fn swap(&mut self, a: usize, b: usize) {
        self.key.swap(a, b);
        self.value.swap(a, b);
        self.score.swap(a, b);
        self.reliability.swap(a, b);
    }

    /// `GetIncrCount`.
    pub(crate) fn incr_count(&self) -> i32 {
        self.incr_count
    }

    pub(crate) fn key(&self, i: usize) -> u16 {
        self.key[i]
    }

    /// The bytes of text in slot `i`.
    pub(crate) fn value(&self, i: usize) -> i32 {
        self.value[i]
    }

    pub(crate) fn score(&self, i: usize) -> i32 {
        self.score[i]
    }

    /// The sum of reliability times bytes of slot `i`.
    pub(crate) fn reliability(&self, i: usize) -> i32 {
        self.reliability[i]
    }

    /// The reliability (0..100) of slot `i`: its reliability over its
    /// bytes, or over 1 when it has no bytes (compact_lang_det_impl.cc
    /// 1371).
    pub(crate) fn reliable_percent(&self, i: usize) -> i32 {
        let bytes = self.value[i];
        self.reliability[i] / if bytes != 0 { bytes } else { 1 }
    }

    /// Frees slot `i` as the C++ does (compact_lang_det_impl.cc 1049-1051,
    /// 1088-1090, 1118-1120): its bytes stay.
    pub(crate) fn free(&mut self, i: usize) {
        self.key[i] = UNUSED_KEY;
        self.score[i] = 0;
        self.reliability[i] = 0;
    }

    /// `MoveLang1ToLang2` with no result vector: adds slot `from` into slot
    /// `to` and frees `from`.
    pub(crate) fn move_slot(&mut self, from: usize, to: usize) {
        self.value[to] += self.value[from];
        self.score[to] += self.score[from];
        self.reliability[to] += self.reliability[from];
        self.free(from);
    }

    /// The merge of `RemoveUnreliableLanguages` (compact_lang_det_impl.cc
    /// 1046-1053): frees slot `from` and makes slot `to` `percent` reliable
    /// over the bytes of both. Like the C++, it sets the score of `to`, not
    /// its bytes, to the bytes of both.
    pub(crate) fn merge_at_percent(&mut self, from: usize, to: usize, percent: i32) {
        let bytes = self.value[from] + self.value[to];
        self.free(from);
        self.score[to] = bytes;
        self.reliability[to] = percent * bytes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_three_keys_are_by_score_with_lower_keys_first_on_ties() {
        let mut tote = Tote::new();
        tote.add(9, 5);
        tote.add(200, 7);
        tote.add(3, 5);
        tote.add(9, 1);
        // Keys in the used groups (0..4, 8..12, 200..204) with score 0 fill
        // nothing above the three: 200 (7), 9 (6), 3 (5).
        assert_eq!(tote.top_three_keys(), [200, 9, 3]);
    }

    #[test]
    fn keys_of_a_used_group_with_score_0_fill_the_top_three() {
        let mut tote = Tote::new();
        tote.add(5, 2);
        assert_eq!(tote.top_three_keys(), [5, 4, 6]);
    }

    #[test]
    fn an_empty_tote_has_no_top_keys_and_score_0_for_none() {
        let tote = Tote::new();
        assert_eq!(tote.top_three_keys(), [-1, -1, -1]);
        assert_eq!(tote.score(-1), 0);
    }

    #[test]
    fn scores_wrap_at_65536() {
        let mut tote = Tote::new();
        tote.add(1, 65535);
        tote.add(1, 2);
        assert_eq!(tote.score(1), 1);
    }

    #[test]
    fn doc_tote_adds_to_the_slot_of_the_same_language() {
        let mut doc = DocTote::new();
        doc.add(17, 100, 50, 80);
        doc.add(17, 50, 10, 100);
        let sub = doc.find(17).unwrap();
        assert_eq!(
            (doc.value(sub), doc.score(sub), doc.reliability(sub)),
            (150, 60, 13000)
        );
        assert_eq!(doc.incr_count, 2);
    }

    #[test]
    fn a_fourth_language_for_the_same_slots_replaces_the_one_with_fewest_bytes() {
        // 1, 9 and 17 all map to slots 1, 9 and 17.
        let mut doc = DocTote::new();
        doc.add(1, 30, 1, 0);
        doc.add(9, 10, 1, 0);
        doc.add(17, 20, 1, 0);
        doc.add(25, 5, 1, 0);
        assert_eq!(doc.find(9), None);
        assert_eq!(doc.find(25), Some(9));
    }

    #[test]
    fn sort_puts_most_bytes_first_and_marks_unused_slots() {
        let mut doc = DocTote::new();
        doc.add(3, 10, 0, 0);
        doc.add(4, 30, 0, 0);
        doc.add(5, 20, 0, 0);
        doc.sort(3);
        let top: Vec<_> = (0..3).map(|i| (doc.key(i), doc.value(i))).collect();
        assert_eq!(top, [(4, 30), (5, 20), (3, 10)]);
        assert_eq!((doc.key(3), doc.value(3)), (UNUSED_KEY, -1));
        assert_eq!(doc.find(5), Some(1));
    }

    #[test]
    fn the_reliability_of_a_slot_with_no_bytes_is_divided_by_1() {
        // ExtractLangEtc (compact_lang_det_impl.cc 1371): reli / (bytecount ?
        // bytecount : 1).
        let mut doc = DocTote::new();
        doc.add(17, 0, 0, 0);
        let sub = doc.find(17).unwrap();
        doc.reliability[sub] = 50;
        assert_eq!(doc.reliable_percent(sub), 50);
    }
}
