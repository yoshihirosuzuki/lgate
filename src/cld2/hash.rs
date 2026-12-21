// Hashes of groups of letters, and their lookup in the scoring tables.
//
// Rewritten in Rust from the C++ CLD2 (cldutil_shared.cc, cldutil_shared.h
// and cld2tablesummary.h), keeping the behavior of the functions the
// detector calls. Those files carry the following notices:
//
// cldutil_shared.cc: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil_shared.cc: Author: dsites@google.com (Dick Sites)
// cldutil_shared.h: Copyright 2013 Google Inc. All Rights Reserved.
// cldutil_shared.h: Author: dsites@google.com (Dick Sites)
// cld2tablesummary.h: Copyright 2013 Google Inc. All Rights Reserved.
// cld2tablesummary.h: Author: dsites@google.com (Dick Sites)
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

use super::tables::{self, WORD_MASK0};

/// The `uint32` elements of a C++ table, stored either as bytes or as an
/// array.
pub(crate) enum U32s {
    Bytes(&'static [u8]),
    Array(&'static [u32]),
}

impl U32s {
    fn get(&self, i: usize) -> u32 {
        match self {
            U32s::Bytes(bytes) => tables::u32_at(bytes, i),
            U32s::Array(array) => array[i],
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        match self {
            U32s::Bytes(bytes) => bytes.len() / 4,
            U32s::Array(array) => array.len(),
        }
    }
}

/// `CLD2TableSummary`: a hash table of buckets of four keyed entries, and
/// the table the entries point into.
pub(crate) struct TableSummary {
    /// `kCLDTable`: four `uint32` per bucket.
    buckets: U32s,
    /// `kCLDTableInd`.
    indirect: U32s,
    /// `kCLDTableSizeOne`: entries before this hold one langprob, the
    /// rest hold two.
    pub size_one: u32,
    /// `kCLDTableSize`: the number of buckets.
    pub size: u32,
    /// `kCLDTableKeyMask`.
    pub key_mask: u32,
}

impl TableSummary {
    /// `kCLDTableInd[i]`.
    pub(crate) fn indirect(&self, i: usize) -> u32 {
        self.indirect.get(i)
    }

    /// The length of `kCLDTableInd`.
    #[cfg(test)]
    pub(crate) fn indirect_len(&self) -> usize {
        self.indirect.len()
    }

    /// Every entry of every bucket, 0 for an empty one.
    #[cfg(test)]
    pub(crate) fn entries(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.size as usize * 4).map(|i| self.buckets.get(i))
    }

    /// `QuadHashV3Lookup4`: the entry for `quadhash`, or 0.
    pub(crate) fn lookup_quad(&self, quadhash: u32) -> u32 {
        let subscr = quadhash.wrapping_add(quadhash >> 12) & (self.size - 1);
        self.find(subscr, quadhash & self.key_mask)
    }

    /// `OctaHashV3Lookup4`: the entry for `longwordhash`, or 0.
    pub(crate) fn lookup_octa(&self, longwordhash: u64) -> u32 {
        let subscr =
            (longwordhash.wrapping_add(longwordhash >> 12) & u64::from(self.size - 1)) as u32;
        let hashkey = ((longwordhash >> 4) as u32) & self.key_mask;
        self.find(subscr, hashkey)
    }

    fn find(&self, subscr: u32, hashkey: u32) -> u32 {
        let bucket = subscr as usize * 4;
        (0..4)
            .map(|k| self.buckets.get(bucket + k))
            .find(|keyvalue| ((hashkey ^ keyvalue) & self.key_mask) == 0)
            .unwrap_or(0)
    }
}

/// `kQuad_obj`.
pub(crate) static QUAD: TableSummary = TableSummary {
    buckets: U32s::Bytes(tables::QUAD_BUCKETS),
    indirect: U32s::Bytes(tables::QUAD_INDIRECT),
    size_one: tables::QUAD_SIZE_ONE,
    size: tables::QUAD_SIZE,
    key_mask: tables::QUAD_KEY_MASK,
};

/// `kQuad_obj2`. It has no buckets (`size` is 0). The quadgram lookup in
/// `hits` skips it when `size` is 0, as the C++ does (cldutil.cc 357);
/// `TableSummary::lookup_quad` would take 1 from a `size` of 0.
pub(crate) static QUAD2: TableSummary = TableSummary {
    buckets: U32s::Array(&tables::QUAD2_BUCKETS),
    indirect: U32s::Array(&tables::QUAD2_INDIRECT),
    size_one: tables::QUAD2_SIZE_ONE,
    size: tables::QUAD2_SIZE,
    key_mask: tables::QUAD2_KEY_MASK,
};

/// `kDeltaOcta_obj`.
pub(crate) static DELTA_OCTA: TableSummary = TableSummary {
    buckets: U32s::Bytes(tables::DELTA_OCTA_BUCKETS),
    indirect: U32s::Array(&tables::DELTA_OCTA_INDIRECT),
    size_one: tables::DELTA_OCTA_SIZE_ONE,
    size: tables::DELTA_OCTA_SIZE,
    key_mask: tables::DELTA_OCTA_KEY_MASK,
};

/// `kDistinctOcta_obj`.
pub(crate) static DISTINCT_OCTA: TableSummary = TableSummary {
    buckets: U32s::Bytes(tables::DISTINCT_OCTA_BUCKETS),
    indirect: U32s::Array(&tables::DISTINCT_OCTA_INDIRECT),
    size_one: tables::DISTINCT_OCTA_SIZE_ONE,
    size: tables::DISTINCT_OCTA_SIZE,
    key_mask: tables::DISTINCT_OCTA_KEY_MASK,
};

/// `kCjkDeltaBi_obj`.
pub(crate) static CJK_DELTA_BI: TableSummary = TableSummary {
    buckets: U32s::Bytes(tables::CJK_DELTA_BI_BUCKETS),
    indirect: U32s::Array(&tables::CJK_DELTA_BI_INDIRECT),
    size_one: tables::CJK_DELTA_BI_SIZE_ONE,
    size: tables::CJK_DELTA_BI_SIZE,
    key_mask: tables::CJK_DELTA_BI_KEY_MASK,
};

/// `kCjkCompat_obj`: the langprobs of the CJK unigram values.
pub(crate) static CJK_COMPAT: TableSummary = TableSummary {
    buckets: U32s::Array(&tables::CJK_COMPAT_BUCKETS),
    indirect: U32s::Array(&tables::CJK_COMPAT_INDIRECT),
    size_one: tables::CJK_COMPAT_SIZE_ONE,
    size: tables::CJK_COMPAT_SIZE,
    key_mask: tables::CJK_COMPAT_KEY_MASK,
};

/// `kDistinctBiTable_obj`.
pub(crate) static DISTINCT_BI: TableSummary = TableSummary {
    buckets: U32s::Array(&tables::DISTINCT_BI_BUCKETS),
    indirect: U32s::Array(&tables::DISTINCT_BI_INDIRECT),
    size_one: tables::DISTINCT_BI_SIZE_ONE,
    size: tables::DISTINCT_BI_SIZE,
    key_mask: tables::DISTINCT_BI_KEY_MASK,
};

/// `kPreSpaceIndicator`.
const PRE_SPACE: u32 = 0x0000_4444;
/// `kPostSpaceIndicator`.
const POST_SPACE: u32 = 0x4444_0000;

/// `UNALIGNED_LOAD32` of `text[at..at + 4]`.
fn load32(text: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([text[at], text[at + 1], text[at + 2], text[at + 3]])
}

/// The `i`-th group of 4 bytes of the word at `at`, masked to the bytes
/// of the word when it is the last group (`UNALIGNED_LOAD32 & kWordMask0`).
fn last_word(text: &[u8], at: usize, i: usize, bytecount: usize) -> u32 {
    load32(text, at + 4 * i) & WORD_MASK0[bytecount & 3]
}

/// `BiHashV2`: hash of the `bytecount` bytes at `text[at..]`.
pub(crate) fn bi_hash_v2(text: &[u8], at: usize, bytecount: usize) -> u32 {
    if bytecount == 0 {
        return 0;
    }
    if bytecount <= 4 {
        let word0 = last_word(text, at, 0, bytecount);
        return word0 ^ (word0 >> 3);
    }
    let word0 = load32(text, at);
    let word0 = word0 ^ (word0 >> 3);
    let word1 = last_word(text, at, 1, bytecount);
    let word1 = word1 ^ (word1 << 18);
    word0.wrapping_add(word1)
}

/// The space indicators for the `bytecount` bytes at `text[at..]`: whether
/// a space comes before and after them.
fn prepost(text: &[u8], at: usize, bytecount: usize) -> u32 {
    let mut prepost = 0;
    if text[at - 1] == b' ' {
        prepost |= PRE_SPACE;
    }
    if text[at + bytecount] == b' ' {
        prepost |= POST_SPACE;
    }
    prepost
}

/// `QuadHashV2`: hash of the `bytecount` bytes at `text[at..]` and whether
/// spaces surround them. Reads `text[at - 1]`.
pub(crate) fn quad_hash_v2(text: &[u8], at: usize, bytecount: usize) -> u32 {
    if bytecount == 0 {
        return 0;
    }
    quad_hash_v2_mix(text, at, bytecount, prepost(text, at, bytecount))
}

/// `QuadHashV2Mix`.
fn quad_hash_v2_mix(text: &[u8], at: usize, bytecount: usize, prepost: u32) -> u32 {
    if bytecount <= 4 {
        let word0 = last_word(text, at, 0, bytecount);
        return (word0 ^ (word0 >> 3)) ^ prepost;
    }
    let word0 = load32(text, at);
    let word0 = word0 ^ (word0 >> 3);
    if bytecount <= 8 {
        let word1 = last_word(text, at, 1, bytecount);
        let word1 = word1 ^ (word1 << 4);
        return (word0 ^ prepost).wrapping_add(word1);
    }
    let word1 = load32(text, at + 4);
    let word1 = word1 ^ (word1 << 4);
    let word2 = last_word(text, at, 2, bytecount);
    let word2 = word2 ^ (word2 << 2);
    (word0 ^ prepost).wrapping_add(word1).wrapping_add(word2)
}

/// How each group of 4 bytes after the first is mixed into an octa hash
/// (`OctaHash40Mix`): shifted left (positive) or right (negative).
const OCTA_SHIFTS: [i32; 5] = [4, 2, -8, -4, -6];

/// `OctaHash40`: 40-bit hash of the first 24 of the `bytecount` bytes at
/// `text[at..]` and whether spaces surround them. Reads `text[at - 1]`.
pub(crate) fn octa_hash40(text: &[u8], at: usize, bytecount: usize) -> u64 {
    if bytecount == 0 {
        return 0;
    }
    let prepost = u64::from(prepost(text, at, bytecount));
    // The number of groups of 4 bytes, up to 6.
    let groups = (((bytecount - 1) >> 2) + 1).min(6);
    let group = |i: usize| -> u64 {
        if i + 1 == groups {
            u64::from(last_word(text, at, i, bytecount))
        } else {
            u64::from(load32(text, at + 4 * i))
        }
    };
    let first = group(0);
    let mut sum = first;
    let mut word0 = first ^ (first >> 3);
    for (i, shift) in OCTA_SHIFTS.iter().enumerate().take(groups - 1) {
        let word1 = group(i + 1);
        sum = sum.wrapping_add(word1);
        let mixed = if *shift > 0 {
            word1 ^ (word1 << shift)
        } else {
            word1 ^ (word1 >> -shift)
        };
        word0 = word0.wrapping_add(mixed);
    }
    sum = sum.wrapping_add(sum >> 17);
    sum = sum.wrapping_add(sum >> 9);
    sum = (sum & 0xff) << 32;
    (word0 ^ prepost).wrapping_add(sum)
}

/// `PairHash`: an asymmetric combination of two word hashes.
pub(crate) fn pair_hash(worda_hash: u64, wordb_hash: u64) -> u64 {
    worda_hash.rotate_right(13).wrapping_add(wordb_hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cld2::test_support::{FNV_START, Lcg, feed};

    /// FNV-1a 64 of the values a C++ program got from the C++ CLD2 hash
    /// and lookup functions over the same bytes, starts and lengths as
    /// [`every_hash_and_lookup_matches_the_cpp`].
    const CPP_HASH_SWEEP_FNV: u64 = 0xd5fa_37e8_a26c_629d;

    /// 4096 pseudo-random bytes with spaces, then 64 NULs.
    fn sweep_bytes() -> Vec<u8> {
        let mut lcg = Lcg::new();
        let mut buf: Vec<u8> = (0..4096)
            .map(|_| {
                let b = (lcg.next() & 0xff) as u8;
                if b.is_multiple_of(7) { b' ' } else { b }
            })
            .collect();
        buf.resize(4096 + 64, 0);
        buf
    }

    #[test]
    fn every_hash_and_lookup_matches_the_cpp() {
        let buf = sweep_bytes();
        let mut hash = FNV_START;
        for i in 1..4000 {
            for n in 0..=32 {
                let bi = bi_hash_v2(&buf, i, n);
                let quad = quad_hash_v2(&buf, i, n);
                let octa = octa_hash40(&buf, i, n);
                let next = octa_hash40(&buf, i + 1, n);
                feed(&mut hash, u64::from(bi), 4);
                feed(&mut hash, u64::from(quad), 4);
                feed(&mut hash, octa, 8);
                feed(&mut hash, pair_hash(octa, next), 8);
                feed(&mut hash, u64::from(QUAD.lookup_quad(quad)), 4);
                feed(&mut hash, u64::from(CJK_DELTA_BI.lookup_quad(bi)), 4);
                feed(&mut hash, u64::from(DELTA_OCTA.lookup_octa(octa)), 4);
                feed(&mut hash, u64::from(DISTINCT_OCTA.lookup_octa(octa)), 4);
            }
        }
        assert_eq!(hash, CPP_HASH_SWEEP_FNV);
    }

    #[test]
    fn an_empty_group_hashes_to_0() {
        let text = b" abc ";
        assert_eq!(bi_hash_v2(text, 1, 0), 0);
        assert_eq!(quad_hash_v2(text, 1, 0), 0);
        assert_eq!(octa_hash40(text, 1, 0), 0);
    }
}
