// Scoring one span: the hits of the span are merged in text order, cut into
// chunks of about 20 quadgrams (50 CJK unigrams), each chunk gets its top
// language, and the chunks are added to the document totals.
//
// Rewritten in Rust from the C++ CLD2 (scoreonescriptspan.cc and
// scoreonescriptspan.h), keeping the behavior for plain text with no hints
// and no result vector. Those files carry the following notices:
//
// scoreonescriptspan.cc: Copyright 2013 Google Inc. All Rights Reserved.
// scoreonescriptspan.cc: Author: dsites@google.com (Dick Sites)
// scoreonescriptspan.h: Copyright 2013 Google Inc. All Rights Reserved.
// scoreonescriptspan.h: Author: dsites@google.com (Dick Sites)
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

mod hit_scoring;
mod langprob;
mod reliability;
mod trace_lines;

use super::hits::SECOND_TABLE_FLAG;
use super::lang_script::{
    default_language, from_per_script_number, language_close_set, lscript4, recognition_type,
};
use super::scanner::ScriptSpan;
use super::tables::AVG_DELTA_OCTA_SCORE;
use super::tables::ulscript::ULScript_Latin;
use super::tote::{DocTote, Tote};
use hit_scoring::HitScoring;
use langprob::{make_lang_prob, process_prob_v2_tote};
use reliability::{reliability_delta, reliability_expected};

/// `kMaxBoosts`.
const MAX_BOOSTS: usize = 4;
/// `kChunksizeQuads`.
const CHUNKSIZE_QUADS: i32 = 20;
/// `kChunksizeUnis`.
const CHUNKSIZE_UNIS: i32 = 50;
/// `kMaxScoringHits`.
const MAX_SCORING_HITS: usize = 1000;
/// `kMaxSummaries`.
const MAX_SUMMARIES: usize = MAX_SCORING_HITS / CHUNKSIZE_QUADS as usize;

/// `LinearHitType`.
const UNIHIT: u16 = 0;
const QUADHIT: u16 = 1;
const DELTAHIT: u16 = 2;
const DISTINCTHIT: u16 = 3;

/// `LangBoosts`: the last four langprobs added, written in turn.
#[derive(Default, Clone, Copy)]
pub(crate) struct LangBoosts {
    n: usize,
    langprob: [u32; MAX_BOOSTS],
}

impl LangBoosts {
    fn push(&mut self, langprob: u32) {
        self.langprob[self.n] = langprob;
        self.n = (self.n + 1) & (MAX_BOOSTS - 1);
    }
}

/// `ScoringContext` with no hints: the language prior boosts and whacks
/// are always empty, so only the distinct-word boosts are kept.
pub(crate) struct ScoringContext {
    /// The script of the span being scored, which the langprobs are for.
    /// `score_one_script_span` sets it from its span; the C++ caller sets
    /// it just before calling `ScoreOneScriptSpan` (compact_lang_det_impl.cc
    /// 1935).
    ulscript: u8,
    distinct_boost_latn: LangBoosts,
    distinct_boost_othr: LangBoosts,
}

impl ScoringContext {
    pub(crate) fn new() -> Self {
        ScoringContext {
            ulscript: super::tables::ulscript::ULScript_Common,
            distinct_boost_latn: LangBoosts::default(),
            distinct_boost_othr: LangBoosts::default(),
        }
    }

    /// The distinct-word boosts for the current script.
    fn distinct_boost(&mut self) -> &mut LangBoosts {
        if self.ulscript == ULScript_Latin {
            &mut self.distinct_boost_latn
        } else {
            &mut self.distinct_boost_othr
        }
    }
}

/// `ScoringHit`: a hit at `offset` in the span, with the subscript of its
/// langprobs in the table's indirect array.
#[derive(Default, Clone, Copy)]
pub(crate) struct ScoringHit {
    pub offset: i32,
    pub indirect: i32,
}

/// `LangprobHit`: a langprob of a hit, in text order.
#[derive(Default, Clone, Copy)]
struct LangprobHit {
    offset: u16,
    hit_type: u16,
    langprob: u32,
}

/// `ScoringHitBuffer`: the hits of part of a span, their langprobs in text
/// order, and where the chunks start. Each array has one more entry after
/// the used ones, holding the offset where the part ends.
pub(crate) struct ScoringHitBuffer {
    pub max_scoring_hits: usize,
    pub next_base: usize,
    pub next_delta: usize,
    pub next_distinct: usize,
    next_linear: usize,
    next_chunk_start: usize,
    /// The first byte of the span the hits come from.
    lowest_offset: i32,
    /// Unigram or quadgram hits.
    pub base: [ScoringHit; MAX_SCORING_HITS + 1],
    /// Delta-bigram or delta-octagram hits.
    pub delta: [ScoringHit; MAX_SCORING_HITS + 1],
    /// Distinct-bigram or distinct-octagram hits.
    pub distinct: [ScoringHit; MAX_SCORING_HITS + 1],
    linear: [LangprobHit; 4 * MAX_SCORING_HITS + 1],
    /// The first `linear` subscript of each chunk.
    chunk_start: [i32; MAX_SUMMARIES + 1],
    /// The first text offset of each chunk.
    chunk_offset: [i32; MAX_SUMMARIES + 1],
}

impl ScoringHitBuffer {
    pub(crate) fn new() -> Box<Self> {
        Box::new(ScoringHitBuffer {
            max_scoring_hits: MAX_SCORING_HITS,
            next_base: 0,
            next_delta: 0,
            next_distinct: 0,
            next_linear: 0,
            next_chunk_start: 0,
            lowest_offset: 0,
            base: [ScoringHit::default(); MAX_SCORING_HITS + 1],
            delta: [ScoringHit::default(); MAX_SCORING_HITS + 1],
            distinct: [ScoringHit::default(); MAX_SCORING_HITS + 1],
            linear: [LangprobHit::default(); 4 * MAX_SCORING_HITS + 1],
            chunk_start: [0; MAX_SUMMARIES + 1],
            chunk_offset: [0; MAX_SUMMARIES + 1],
        })
    }

    /// Sets the counts of delta and distinct hits, and puts an entry with
    /// `end` after the hits of each kind.
    pub(crate) fn end_delta_and_distinct(
        &mut self,
        next_delta: usize,
        next_distinct: usize,
        end: usize,
    ) {
        self.next_delta = next_delta;
        self.next_distinct = next_distinct;
        self.delta[next_delta] = ScoringHit {
            offset: end as i32,
            indirect: 0,
        };
        self.distinct[next_distinct] = ScoringHit {
            offset: end as i32,
            indirect: 0,
        };
    }

    /// `SpliceHitBuffer`: empties the buffer for the part of the span from
    /// `next_offset`.
    fn splice(&mut self, next_offset: usize) {
        self.next_base = 0;
        self.next_delta = 0;
        self.next_distinct = 0;
        self.next_linear = 0;
        self.next_chunk_start = 0;
        self.lowest_offset = next_offset as i32;
    }

    fn push_linear(&mut self, offset: i32, hit_type: u16, langprob: u32) {
        self.linear[self.next_linear] = LangprobHit {
            offset: offset as u16,
            hit_type,
            langprob,
        };
        self.next_linear += 1;
    }
}

/// `ChunkSummary`: the result for one chunk.
#[derive(Clone, Copy)]
struct ChunkSummary {
    offset: u16,
    chunk_start: u16,
    lang1: u16,
    lang2: u16,
    score1: u16,
    score2: u16,
    bytes: u16,
    grams: u16,
    ulscript: u16,
    reliability_delta: u8,
    reliability_score: u8,
}

/// `SameCloseSet`.
fn same_close_set(lang1: u16, lang2: u16) -> bool {
    let set1 = language_close_set(lang1);
    set1 != 0 && set1 == language_close_set(lang2)
}

/// `SetChunkSummary`: the top two languages of `tote` and how reliable the
/// top one is, for the `len` bytes at `offset`.
fn chunk_summary(
    ulscript: u8,
    first_linear_in_chunk: usize,
    offset: i32,
    len: i32,
    tote: &Tote,
) -> ChunkSummary {
    let key3 = tote.top_three_keys();
    // A key of -1 (an empty tote) becomes per-script number 255, as in the C++.
    let lang1 = from_per_script_number(ulscript, key3[0] as u8);
    let lang2 = from_per_script_number(ulscript, key3[1] as u8);
    let actual_score_per_kb = if len > 0 {
        (tote.score(key3[0]) << 10) / len
    } else {
        0
    };
    let expected_score_per_kb =
        i32::from(AVG_DELTA_OCTA_SCORE[usize::from(lang1) * 4 + lscript4(ulscript)]);
    let score1 = tote.score(key3[0]) as u16;
    let score2 = tote.score(key3[1]) as u16;
    let grams = tote.score_count() as u16;
    let reliability_by_delta = if same_close_set(lang1, lang2) {
        100
    } else {
        reliability_delta(i32::from(score1), i32::from(score2), i32::from(grams))
    };
    ChunkSummary {
        offset: offset as u16,
        chunk_start: first_linear_in_chunk as u16,
        lang1,
        lang2,
        score1,
        score2,
        bytes: len as u16,
        grams,
        ulscript: u16::from(ulscript),
        reliability_delta: reliability_by_delta as u8,
        reliability_score: reliability_expected(actual_score_per_kb, expected_score_per_kb) as u8,
    }
}

/// `ScoreBoosts` with no language priors: adds the distinct-word boosts of
/// the current script.
fn score_boosts(context: &mut ScoringContext, tote: &mut Tote) {
    for langprob in context.distinct_boost().langprob {
        if langprob > 0 {
            process_prob_v2_tote(langprob, tote);
        }
    }
}

/// `ScoreOneChunk`: scores chunk `chunk_i` of the hit buffer.
fn score_one_chunk(
    hb: &ScoringHitBuffer,
    chunk_i: usize,
    context: &mut ScoringContext,
) -> ChunkSummary {
    let first = hb.chunk_start[chunk_i] as usize;
    let next = hb.chunk_start[chunk_i + 1] as usize;
    let mut tote = Tote::new();
    for hit in &hb.linear[first..next] {
        process_prob_v2_tote(hit.langprob, &mut tote);
        if hit.hit_type <= QUADHIT {
            tote.add_score_count();
        }
        if hit.hit_type == DISTINCTHIT {
            context.distinct_boost().push(hit.langprob);
        }
    }
    score_boosts(context, &mut tote);
    let lo = i32::from(hb.linear[first].offset);
    let hi = i32::from(hb.linear[next].offset);
    chunk_summary(context.ulscript, first, lo, hi - lo, &tote)
}

/// `DefaultLangProb`: a small weight for the default language of `ulscript`.
fn default_lang_prob(ulscript: u8) -> u32 {
    make_lang_prob(default_language(ulscript), 1)
}

/// `LinearizeAll`: merges the base, delta and distinct hits by offset into
/// `linear`, as langprobs, after one for the default language. Of equal
/// offsets, delta comes first, then distinct, then base.
fn linearize_all(ulscript: u8, scoring: &HitScoring, hb: &mut ScoringHitBuffer) {
    let (mut base_i, mut delta_i, mut distinct_i) = (0, 0, 0);
    hb.next_linear = 0;
    hb.push_linear(
        hb.lowest_offset,
        scoring.base_hit,
        default_lang_prob(ulscript),
    );
    while base_i < hb.next_base || delta_i < hb.next_delta || distinct_i < hb.next_distinct {
        let base_off = hb.base[base_i].offset;
        let delta_off = hb.delta[delta_i].offset;
        let distinct_off = hb.distinct[distinct_i].offset;
        if delta_i < hb.next_delta && delta_off <= base_off && delta_off <= distinct_off {
            let langprob = scoring.delta.indirect(hb.delta[delta_i].indirect as usize);
            delta_i += 1;
            if langprob > 0 {
                hb.push_linear(delta_off, DELTAHIT, langprob);
            }
        } else if distinct_i < hb.next_distinct
            && distinct_off <= base_off
            && distinct_off <= delta_off
        {
            let langprob = scoring
                .distinct
                .indirect(hb.distinct[distinct_i].indirect as usize);
            distinct_i += 1;
            if langprob > 0 {
                hb.push_linear(distinct_off, DISTINCTHIT, langprob);
            }
        } else {
            let indirect = hb.base[base_i].indirect;
            base_i += 1;
            for langprob in base_langprobs(scoring, indirect) {
                if langprob > 0 {
                    hb.push_linear(base_off, scoring.base_hit, langprob);
                }
            }
        }
    }
    let end = hb.base[hb.next_base].offset as u16;
    let after = &mut hb.linear[hb.next_linear];
    after.offset = end;
    after.langprob = 0;
}

/// The one or two langprobs of a base hit (0 for none). The high bit of
/// `indirect` picks the second table; subscripts from `size_one` on hold
/// two.
fn base_langprobs(scoring: &HitScoring, indirect: i32) -> [u32; 2] {
    let mut indirect = indirect as u32;
    let mut table = scoring.base;
    if indirect & SECOND_TABLE_FLAG != 0 {
        table = scoring.base2;
        indirect &= !SECOND_TABLE_FLAG;
    }
    let indirect = indirect as i32;
    let size_one = table.size_one as i32;
    if indirect < size_one {
        return [table.indirect(indirect as usize), 0];
    }
    let pair = (indirect + (indirect - size_one)) as usize;
    [table.indirect(pair), table.indirect(pair + 1)]
}

/// `ChunkAll`: cuts `linear` into chunks of `chunksize` base hits, using up
/// the rest within 1.5 chunks of the end and halving 1.5 to 2 chunks.
fn chunk_all(letter_offset: i32, scoring: &HitScoring, hb: &mut ScoringHitBuffer) {
    let chunksize = scoring.chunksize;
    let mut linear_i = 0;
    let mut text_i = letter_offset;
    let mut next_chunk_start = 0;
    let mut bases_left = hb.next_base as i32;
    while bases_left > 0 {
        let base_len = if bases_left < chunksize + (chunksize >> 1) {
            bases_left
        } else if bases_left < 2 * chunksize {
            (bases_left + 1) >> 1
        } else {
            chunksize
        };
        hb.chunk_start[next_chunk_start] = linear_i as i32;
        hb.chunk_offset[next_chunk_start] = text_i;
        next_chunk_start += 1;
        let mut base_count = 0;
        while base_count < base_len && linear_i < hb.next_linear {
            if hb.linear[linear_i].hit_type == scoring.base_hit {
                base_count += 1;
            }
            linear_i += 1;
        }
        text_i = i32::from(hb.linear[linear_i].offset);
        bases_left -= base_len;
    }
    // With no base hits, one chunk of everything.
    if next_chunk_start == 0 {
        hb.chunk_start[0] = 0;
        hb.chunk_offset[0] = i32::from(hb.linear[0].offset);
        next_chunk_start = 1;
    }
    hb.next_chunk_start = next_chunk_start;
    hb.chunk_start[next_chunk_start] = hb.next_linear as i32;
    hb.chunk_offset[next_chunk_start] = text_i;
}

/// `ProcessHitBuffer` with no result vector: scores the chunks of the hit
/// buffer and adds them to `doc_tote`.
fn process_hit_buffer(
    letter_offset: usize,
    context: &mut ScoringContext,
    doc_tote: &mut DocTote,
    scoring: &HitScoring,
    hb: &mut ScoringHitBuffer,
) {
    linearize_all(context.ulscript, scoring, hb);
    chunk_all(letter_offset as i32, scoring, hb);
    trace_lines::linear(hb);
    // `ScoreAllHits`: every chunk is scored (each can change the boosts).
    // The C++ keeps at most kMaxSummaries (50) summaries (283), which drops
    // none: chunk_all cuts at most 1000 base hits (cldutil.cc 233, 394) into
    // chunks of 20 or 50, which makes at most 50 chunks
    // (tests::at_most_k_max_summaries_chunks_come_from_the_most_base_hits).
    let summaries: Vec<ChunkSummary> = (0..hb.next_chunk_start)
        .map(|i| score_one_chunk(hb, i, context))
        .collect();
    // `SummaryBufferToDocTote`.
    for summary in &summaries {
        trace_lines::chunk(summary);
        let reliability = summary.reliability_delta.min(summary.reliability_score);
        doc_tote.add(
            summary.lang1,
            i32::from(summary.bytes),
            i32::from(summary.score1),
            i32::from(reliability),
        );
    }
}

/// `ScoreCJKScriptSpan` and `ScoreQuadScriptSpan`: scores the span in parts
/// as long as fill a hit buffer, in the way of `scoring`.
fn score_hits_script_span(
    span: &ScriptSpan,
    context: &mut ScoringContext,
    doc_tote: &mut DocTote,
    scoring: &HitScoring,
) {
    let text: &[u8] = &span.text[..];
    let mut hb = ScoringHitBuffer::new();
    let mut letter_offset = 1;
    hb.lowest_offset = 1;
    let letter_limit = span.text_bytes;
    while letter_offset < letter_limit {
        let next_offset = scoring.find_hits(text, letter_offset, letter_limit, &mut hb);
        trace_lines::hits(&hb, next_offset);
        process_hit_buffer(letter_offset, context, doc_tote, scoring, &mut hb);
        hb.splice(next_offset);
        letter_offset = next_offset;
    }
}

/// `ScoreEntireScriptSpan`: a span in a script of one language counts for
/// that language, one point per byte, fully reliable.
fn score_entire_script_span(span: &ScriptSpan, doc_tote: &mut DocTote) {
    let bytes = span.text_bytes as i32;
    doc_tote.add(default_language(span.ulscript), bytes, bytes, 100);
}

/// `ScoreOneScriptSpan`: adds the scores of `span` to `doc_tote`, updating
/// the distinct-word boosts in `context`.
pub(crate) fn score_one_script_span(
    span: &ScriptSpan,
    context: &mut ScoringContext,
    doc_tote: &mut DocTote,
) {
    context.ulscript = span.ulscript;
    let rtype = recognition_type(span.ulscript);
    trace_lines::rtype(rtype);
    match HitScoring::for_recognition_type(rtype) {
        Some(scoring) => score_hits_script_span(span, context, doc_tote, scoring),
        None => score_entire_script_span(span, doc_tote),
    }
    trace_lines::boosts(context);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cld2::hash::{
        CJK_COMPAT, CJK_DELTA_BI, DELTA_OCTA, DISTINCT_OCTA, QUAD, QUAD2, TableSummary,
    };
    use crate::cld2::tables;
    use crate::cld2::tables::rtype::{RTypeCJK, RTypeMany};
    use crate::cld2::utf8::{CJK_UNI, property_big_one_byte};

    fn scoring_of(rtype: u8) -> &'static HitScoring {
        HitScoring::for_recognition_type(rtype).unwrap()
    }

    /// The `kCLDTableInd` subscripts the entries of `table` hold.
    fn subscripts(table: &TableSummary) -> impl Iterator<Item = usize> + '_ {
        let full = table.entries().filter(|&keyvalue| keyvalue != 0);
        full.map(|keyvalue| (keyvalue & !table.key_mask) as usize)
    }

    // LinearizeAll reads kCLDTableInd at the subscript each hit holds
    // (scoreonescriptspan.cc 905, 918, 940, 950-951): the subscript in a
    // table entry (cldutil.cc 280, 288, 370, 478, 488, 498), or the CJK
    // unigram value (224-229).
    #[test]
    fn every_hit_the_tables_can_give_has_its_langprobs() {
        for table in [&CJK_DELTA_BI, &DELTA_OCTA, &DISTINCT_OCTA] {
            assert!(subscripts(table).all(|i| i < table.indirect_len()));
        }
        // So a distinct octagram hit always adds a langprob.
        assert!(subscripts(&DISTINCT_OCTA).all(|i| DISTINCT_OCTA.indirect(i) > 0));
        // Every quadgram has one langprob, and it is not 0.
        assert!(subscripts(&QUAD).all(|i| i < QUAD.size_one as usize));
        assert!(subscripts(&QUAD).all(|i| QUAD.indirect(i) > 0));
        // Every CJK unigram value v has two langprobs, at 2v and 2v + 1, and
        // one of them is not 0.
        let mut buf = [0u8; 4];
        let values: Vec<usize> = (0..=0x10_ffff)
            .filter_map(char::from_u32)
            .map(|c| property_big_one_byte(&CJK_UNI, c.encode_utf8(&mut buf).as_bytes()).0)
            .filter(|&v| v > 0)
            .map(usize::from)
            .collect();
        assert!(
            values
                .iter()
                .all(|&v| 2 * v + 1 < CJK_COMPAT.indirect_len())
        );
        assert!(
            values
                .iter()
                .all(|&v| CJK_COMPAT.indirect(2 * v) > 0 || CJK_COMPAT.indirect(2 * v + 1) > 0)
        );
    }

    #[test]
    fn a_chunk_of_no_bytes_scores_0_per_kb() {
        // SetChunkSummary leaves actual_score_per_kb at 0 when len is not
        // above 0 (scoreonescriptspan.cc 70-73), and ReliabilityExpected
        // gives 0 for an actual score of 0 against a score expected above 0
        // (cldutil.cc 588-589).
        let expected = |key: u8| {
            let lang = from_per_script_number(ULScript_Latin, key);
            AVG_DELTA_OCTA_SCORE[usize::from(lang) * 4 + lscript4(ULScript_Latin)]
        };
        let key = (1..=u8::MAX).find(|&key| expected(key) > 0).unwrap();
        let mut tote = Tote::new();
        tote.add(key, 100);
        let chunk = chunk_summary(ULScript_Latin, 0, 1, 0, &tote);
        assert_eq!(
            (chunk.lang1, chunk.bytes, chunk.reliability_score),
            (from_per_script_number(ULScript_Latin, key), 0, 0)
        );
    }

    fn hit(offset: usize, indirect: usize) -> ScoringHit {
        ScoringHit {
            offset: offset as i32,
            indirect: indirect as i32,
        }
    }

    /// A hit buffer with `base_count`, `delta_count` and `distinct_count`
    /// hits at offsets 0, 1, 2, ..., whose indirects are `base`, `delta` and
    /// `distinct`, merged into `linear`.
    fn linearize_full(
        scoring: &HitScoring,
        [base, delta, distinct]: [usize; 3],
        [base_count, delta_count, distinct_count]: [usize; 3],
    ) -> Box<ScoringHitBuffer> {
        let mut hb = ScoringHitBuffer::new();
        for at in 0..=MAX_SCORING_HITS {
            hb.base[at] = hit(at, base);
            hb.delta[at] = hit(at, delta);
            hb.distinct[at] = hit(at, distinct);
        }
        // The entries after the hits hold where the part ends.
        hb.base[base_count] = hit(MAX_SCORING_HITS, 0);
        hb.delta[delta_count] = hit(MAX_SCORING_HITS, 0);
        hb.distinct[distinct_count] = hit(MAX_SCORING_HITS, 0);
        (hb.next_base, hb.next_delta, hb.next_distinct) = (base_count, delta_count, distinct_count);
        linearize_all(ULScript_Latin, scoring, &mut hb);
        hb
    }

    // `linear` has 4 * kMaxScoringHits + 1 entries, as in the C++
    // (scoreonescriptspan.h 199). It takes the first entry, for the default
    // language (scoreonescriptspan.cc 887-891), a langprob for each delta and
    // distinct hit and one or two for each base hit, and the entry after them
    // (971-974). A hit buffer takes at most 1000 base hits (cldutil.cc 233,
    // 394), 1000 delta hits (297, 520), 999 distinct bigram hits (298) and,
    // as GetOctaHits can add two in one step, 1000 distinct octagram hits
    // (521). A quadgram table with two langprobs per hit would fill all 4001
    // entries and put the entry after them past the end.
    #[test]
    fn linear_holds_the_most_langprobs_the_tables_give() {
        // Every quadgram has one langprob: the indirect array of kQuad_obj
        // ends at its size_one, and kQuad_obj2 has no buckets.
        assert_eq!(QUAD.indirect_len(), QUAD.size_one as usize);
        assert_eq!(QUAD2.size, 0);
        let quad = scoring_of(RTypeMany);
        let found = |table: &TableSummary| (0..).find(|&i| table.indirect(i) > 0).unwrap();
        let picks = [found(quad.base), found(quad.delta), found(quad.distinct)];
        let quad_used = linearize_full(quad, picks, [MAX_SCORING_HITS; 3]).next_linear;
        assert_eq!(quad_used, 3 * MAX_SCORING_HITS + 1);

        // Every CJK unigram has two langprobs, and every bucket of the
        // distinct-bigram table is 0, so GetBiHits makes no distinct hits.
        assert_eq!(CJK_COMPAT.size_one, 0);
        assert!(tables::DISTINCT_BI_BUCKETS.iter().all(|&b| b == 0));
        let cjk = scoring_of(RTypeCJK);
        let two = (0..)
            .find(|&i| base_langprobs(cjk, i).iter().all(|&p| p > 0))
            .unwrap();
        let picks = [two as usize, found(cjk.delta), 0];
        let cjk_used =
            linearize_full(cjk, picks, [MAX_SCORING_HITS, MAX_SCORING_HITS, 0]).next_linear;
        assert_eq!(cjk_used, 3 * MAX_SCORING_HITS + 1);
    }

    #[test]
    fn a_base_hit_with_the_high_bit_takes_its_langprobs_from_the_second_table() {
        // LinearizeAll reads base_obj2 for a subscript with the high bit set
        // (scoreonescriptspan.cc 931-933). kQuad_obj2 holds only two
        // langprobs, both 0, so the delta-octagram table stands in for it.
        let quad = scoring_of(RTypeMany).with_base2(&DELTA_OCTA);
        let one = |table: &TableSummary, i: usize| i < table.size_one as usize;
        let i = (0..)
            .find(|&i| {
                one(&QUAD, i) && one(&DELTA_OCTA, i) && QUAD.indirect(i) != DELTA_OCTA.indirect(i)
            })
            .unwrap();
        assert_eq!(base_langprobs(&quad, i as i32), [QUAD.indirect(i), 0]);
        let flagged = (0x8000_0000 | i as u32) as i32;
        assert_eq!(base_langprobs(&quad, flagged), [DELTA_OCTA.indirect(i), 0]);
    }

    #[test]
    fn at_most_k_max_summaries_chunks_come_from_the_most_base_hits() {
        // ScoreAllHits keeps at most kMaxSummaries summaries
        // (scoreonescriptspan.cc 283). ChunkAll (994-1016) cuts the base
        // hits, at most kMaxScoringHits (cldutil.cc 233, 394), into chunks of
        // kChunksizeQuads 20 or kChunksizeUnis 50 (scoreonescriptspan.h
        // 91-92), so it makes no more chunks than that.
        let most_cjk = MAX_SCORING_HITS / CHUNKSIZE_UNIS as usize;
        for (rtype, most) in [(RTypeMany, MAX_SUMMARIES), (RTypeCJK, most_cjk)] {
            let scoring = scoring_of(rtype);
            let base = (0..).find(|&i| base_langprobs(scoring, i)[0] > 0).unwrap() as usize;
            let chunks = (0..=MAX_SCORING_HITS).map(|count| {
                let mut hb = linearize_full(scoring, [base, 0, 0], [count, 0, 0]);
                chunk_all(1, scoring, &mut hb);
                hb.next_chunk_start
            });
            assert_eq!(chunks.max(), Some(most));
        }
    }
}
