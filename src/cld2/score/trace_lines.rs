//! The trace lines (module `trace`) of scoring a span, kept apart from the
//! scoring. Each value is hashed and formatted inside the closure given to
//! `trace::line`, so none of it is done outside tests.

use std::fmt::Write as _;

use super::{ChunkSummary, ScoringContext, ScoringHit, ScoringHitBuffer};
use crate::cld2::trace;

/// The recognition type of the span being scored.
pub(super) fn rtype(rtype: u8) {
    trace::line(|| format!("RTYPE {rtype}"));
}

/// The hits of the part of the span that ends at `next_offset`, with the
/// hash of each kind.
pub(super) fn hits(hb: &ScoringHitBuffer, next_offset: usize) {
    trace::line(|| {
        format!(
            "HITS next={next_offset} base={} h={:016x} delta={} h={:016x} distinct={} h={:016x}",
            hb.next_base,
            hash_hits(&hb.base[..=hb.next_base]),
            hb.next_delta,
            hash_hits(&hb.delta[..=hb.next_delta]),
            hb.next_distinct,
            hash_hits(&hb.distinct[..=hb.next_distinct]),
        )
    });
}

/// The langprobs in text order and where the chunks start, as hashes.
pub(super) fn linear(hb: &ScoringHitBuffer) {
    trace::line(|| {
        let mut linear = String::new();
        for hit in &hb.linear[..hb.next_linear] {
            write!(linear, "{}:{}:{} ", hit.offset, hit.hit_type, hit.langprob).unwrap();
        }
        let end = &hb.linear[hb.next_linear];
        write!(linear, "{}:{}", end.offset, end.langprob).unwrap();
        let mut chunks = String::new();
        for i in 0..=hb.next_chunk_start {
            write!(chunks, "{}:{} ", hb.chunk_start[i], hb.chunk_offset[i]).unwrap();
        }
        format!(
            "LINEAR n={} h={:016x} chunks={} h={:016x}",
            hb.next_linear,
            trace::fnv1a64(linear.as_bytes()),
            hb.next_chunk_start,
            trace::fnv1a64(chunks.as_bytes())
        )
    });
}

/// FNV-1a 64 of `hits` as `offset:indirect ` each.
fn hash_hits(hits: &[ScoringHit]) -> u64 {
    let mut text = String::new();
    for hit in hits {
        write!(text, "{}:{} ", hit.offset, hit.indirect).unwrap();
    }
    trace::fnv1a64(text.as_bytes())
}

/// The result for one chunk.
pub(super) fn chunk(summary: &ChunkSummary) {
    trace::line(|| {
        format!(
            "CHUNK {} {} {} {} {} {} {} {} {} {} {}",
            summary.offset,
            summary.chunk_start,
            summary.lang1,
            summary.lang2,
            summary.score1,
            summary.score2,
            summary.bytes,
            summary.grams,
            summary.ulscript,
            summary.reliability_delta,
            summary.reliability_score
        )
    });
}

/// The distinct-word boosts of both scripts, after a span is scored.
pub(super) fn boosts(context: &ScoringContext) {
    trace::line(|| {
        let mut line = String::from("BOOST");
        for boost in [&context.distinct_boost_latn, &context.distinct_boost_othr] {
            let [a, b, c, d] = boost.langprob;
            write!(line, " {}:{a},{b},{c},{d}", boost.n).unwrap();
        }
        line + " oldest=0"
    });
}
