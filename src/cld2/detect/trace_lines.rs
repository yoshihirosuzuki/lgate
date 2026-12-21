//! The trace lines (module `trace`) of the steps of the detector, kept apart
//! from the steps. Each value is hashed and formatted inside the closure
//! given to `trace::line`, so none of it is done outside tests.

use std::fmt::Write as _;

use super::TopLanguages;
use crate::cld2::scanner::ScriptSpan;
use crate::cld2::scanner::trace_lines::span_hash;
use crate::cld2::squeeze::Predictor;
use crate::cld2::tote::{DOC_TOTE_SIZE, DocTote};
use crate::cld2::trace;

/// A call of `DetectLanguageSummaryV2` with `flags` on `text`.
pub(super) fn call(flags: i32, text: &str) {
    trace::line(|| format!("CALL flags={flags} len={}", text.len()));
}

/// A span after squeezing.
pub(super) fn squeezed(span: &ScriptSpan) {
    trace::line(|| {
        let hash = span_hash(span);
        format!("SQZ bytes={} h={hash:016x}", span.text_bytes)
    });
}

/// A span showing that the text should be squeezed first.
pub(super) fn squeeze_triggered() {
    trace::line(|| "TRIG".to_string());
}

/// A span after removing repeated words, with the hash of the predictor.
pub(super) fn repeats_removed(span: &ScriptSpan, predictor: &Predictor) {
    trace::line(|| {
        let hash = span_hash(span);
        format!(
            "REP bytes={} hash={} h={hash:016x}",
            span.text_bytes,
            predictor.hash()
        )
    });
}

/// Every slot of `doc_tote` as `key:value:score:reliability`, after `tag`.
/// The close pairs the C++ line also shows are written as 0: the C++
/// clears them (tote.cc 109, 120), and nothing in it calls `AddClosePair`.
pub(super) fn doc_tote(tag: &str, doc_tote: &DocTote) {
    trace::line(|| {
        let mut line = format!("{tag} incr={} cp=0,0,0,0,0,0,0,0", doc_tote.incr_count());
        for i in 0..DOC_TOTE_SIZE {
            write!(
                line,
                " {}:{}:{}:{}",
                doc_tote.key(i),
                doc_tote.value(i),
                doc_tote.score(i),
                doc_tote.reliability(i)
            )
            .unwrap();
        }
        line
    });
}

/// The top three languages, their percents and whether the top one is
/// reliable, after `tag`.
pub(super) fn top_languages(tag: &str, top: &TopLanguages) {
    trace::line(|| {
        let [l0, l1, l2] = top.language3;
        let [p0, p1, p2] = top.percent3;
        format!(
            "{tag} {l0},{l1},{l2} {p0},{p1},{p2} {}",
            u8::from(top.is_reliable)
        )
    });
}

/// The summary language.
pub(super) fn summary(lang: u16) {
    trace::line(|| format!("SUMMARY {lang}"));
}
