// The two ways of scoring the hits of a span: CJK unigrams and bigrams, or
// quadgrams and octagrams. All that differs between them is here: which
// spans take each, the tables, how the hits are found, the type of a base
// hit, and the chunk size.
//
// Rewritten in Rust from the C++ CLD2 (scoreonescriptspan.cc,
// scoreonescriptspan.h and compact_lang_det_impl.cc), keeping the behavior
// for plain text with no hints and no result vector. Those files carry the
// following notices:
//
// scoreonescriptspan.cc: Copyright 2013 Google Inc. All Rights Reserved.
// scoreonescriptspan.cc: Author: dsites@google.com (Dick Sites)
// scoreonescriptspan.h: Copyright 2013 Google Inc. All Rights Reserved.
// scoreonescriptspan.h: Author: dsites@google.com (Dick Sites)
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

use super::{CHUNKSIZE_QUADS, CHUNKSIZE_UNIS, QUADHIT, ScoringHitBuffer, UNIHIT};
use crate::cld2::hash::{
    CJK_COMPAT, CJK_DELTA_BI, DELTA_OCTA, DISTINCT_BI, DISTINCT_OCTA, QUAD, QUAD2, TableSummary,
};
use crate::cld2::hits;
use crate::cld2::tables::rtype::{RTypeCJK, RTypeMany, RTypeNone, RTypeOne};
use crate::cld2::utf8::{CJK_UNI, StateMachine};

/// One way of scoring the hits of a span. `base`, `base2`, `delta` and
/// `distinct` are the tables `LinearizeAll` picks from `kScoringtables`. The
/// finders look the hits up in the same tables, except that CJK unigrams are
/// looked up in `unigram`, whose values `LinearizeAll` reads as subscripts of
/// `base`.
pub(super) struct HitScoring {
    /// What [`HitScoring::find_hits`] calls.
    finder: fn(&HitScoring, &[u8], usize, usize, &mut ScoringHitBuffer) -> usize,
    /// `unigram_obj`: the CJK unigrams. The C++ keeps one in `kScoringtables`
    /// for both ways; only the CJK finder looks it up (`GetUniHits`,
    /// cldutil.cc 211-212).
    unigram: &'static StateMachine,
    /// The langprobs of the base hits.
    pub(super) base: &'static TableSummary,
    /// The langprobs of the base hits whose subscript has the high bit set.
    pub(super) base2: &'static TableSummary,
    pub(super) delta: &'static TableSummary,
    pub(super) distinct: &'static TableSummary,
    /// The `LinearHitType` of a base hit.
    pub(super) base_hit: u16,
    /// The number of base hits a chunk takes.
    pub(super) chunksize: i32,
}

/// The way of `ScoreCJKScriptSpan`: the finders it calls, and what
/// `LinearizeAll` and `ChunkAll` pick when `score_cjk` is true.
static CJK_SCORING: HitScoring = HitScoring {
    finder: find_cjk_hits,
    unigram: &CJK_UNI,
    base: &CJK_COMPAT,
    base2: &CJK_COMPAT,
    delta: &CJK_DELTA_BI,
    distinct: &DISTINCT_BI,
    base_hit: UNIHIT,
    chunksize: CHUNKSIZE_UNIS,
};

/// The way of `ScoreQuadScriptSpan`: the finders it calls, and what
/// `LinearizeAll` and `ChunkAll` pick when `score_cjk` is false.
static QUAD_SCORING: HitScoring = HitScoring {
    finder: find_quad_hits,
    unigram: &CJK_UNI,
    base: &QUAD,
    base2: &QUAD2,
    delta: &DELTA_OCTA,
    distinct: &DISTINCT_OCTA,
    base_hit: QUADHIT,
    chunksize: CHUNKSIZE_QUADS,
};

impl HitScoring {
    /// The switch of `ScoreOneScriptSpan`: the hit scoring of a span whose
    /// script has recognition type `rtype`, or `None` when the span is
    /// scored as a whole.
    pub(super) fn for_recognition_type(rtype: u8) -> Option<&'static HitScoring> {
        // Compared with `==`: the generated names are not upper case, which
        // a pattern would warn about.
        if rtype == RTypeNone || rtype == RTypeOne {
            return None;
        }
        debug_assert!(rtype == RTypeCJK || rtype == RTypeMany);
        Some(if rtype == RTypeCJK {
            &CJK_SCORING
        } else {
            &QUAD_SCORING
        })
    }

    /// Puts the hits of `text[letter_offset..letter_limit]` in `hb`, until
    /// the base hits are full, and returns the offset where the base hits
    /// stop. The delta and distinct hits go up to that offset, or stop
    /// earlier when either kind is full. Each kind of hits gets an entry
    /// after them holding the offset where that kind stopped.
    pub(super) fn find_hits(
        &self,
        text: &[u8],
        letter_offset: usize,
        letter_limit: usize,
        hb: &mut ScoringHitBuffer,
    ) -> usize {
        (self.finder)(self, text, letter_offset, letter_limit, hb)
    }

    /// This way of scoring with `base2` in place of its second table, for
    /// tests of the second table, which no span reaches with the tables of
    /// the C++ CLD2.
    #[cfg(test)]
    pub(super) fn with_base2(&self, base2: &'static TableSummary) -> HitScoring {
        HitScoring { base2, ..*self }
    }
}

/// `GetUniHits`, then `GetBiHits` up to where the unigrams stop.
fn find_cjk_hits(
    scoring: &HitScoring,
    text: &[u8],
    letter_offset: usize,
    letter_limit: usize,
    hb: &mut ScoringHitBuffer,
) -> usize {
    let next_offset = hits::get_uni_hits(scoring.unigram, text, letter_offset, letter_limit, hb);
    hits::get_bi_hits(
        scoring.delta,
        scoring.distinct,
        text,
        letter_offset,
        next_offset,
        hb,
    );
    next_offset
}

/// `GetQuadHits`, then `GetOctaHits` up to where the quadgrams stop.
fn find_quad_hits(
    scoring: &HitScoring,
    text: &[u8],
    letter_offset: usize,
    letter_limit: usize,
    hb: &mut ScoringHitBuffer,
) -> usize {
    let next_offset = hits::get_quad_hits(
        scoring.base,
        scoring.base2,
        text,
        letter_offset,
        letter_limit,
        hb,
    );
    hits::get_octa_hits(
        scoring.delta,
        scoring.distinct,
        text,
        letter_offset,
        next_offset,
        hb,
    );
    next_offset
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cld2::tables::ULSCRIPT_TO_RTYPE;

    #[test]
    fn every_script_has_one_of_the_four_recognition_types() {
        // So `for_recognition_type` covers every script, as the switch of
        // ScoreOneScriptSpan (scoreonescriptspan.cc 1321-1332) does.
        assert!(
            ULSCRIPT_TO_RTYPE
                .iter()
                .all(|rtype| [RTypeNone, RTypeOne, RTypeMany, RTypeCJK].contains(rtype))
        );
    }

    #[test]
    fn cjk_spans_score_unigrams_and_others_of_many_languages_quadgrams() {
        let base_hit = |rtype| HitScoring::for_recognition_type(rtype).map(|s| s.base_hit);
        assert_eq!(base_hit(RTypeNone), None);
        assert_eq!(base_hit(RTypeOne), None);
        assert_eq!(base_hit(RTypeCJK), Some(UNIHIT));
        assert_eq!(base_hit(RTypeMany), Some(QUADHIT));
    }
}
