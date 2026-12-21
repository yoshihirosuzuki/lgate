//! The trace line (module `trace`) of each span the scanner gives, kept
//! apart from the scan. The hash and the line are made inside the closure
//! given to `trace::line`, so neither is made outside tests.

use super::ScriptSpan;
use crate::cld2::trace;

/// FNV-1a 64 of the span with the three spaces and the NUL after it, which
/// the lines of the span and of what is left of it use.
pub(crate) fn span_hash(span: &ScriptSpan) -> u64 {
    trace::fnv1a64(&span.text[..span.text_bytes + 4])
}

/// A span as the scanner gives it, and whether the scanner cut it.
pub(super) fn span(span: &ScriptSpan, truncated: bool) {
    trace::line(|| {
        let hash = span_hash(span);
        format!(
            "SPAN script={} bytes={} trunc={} h={hash:016x}",
            span.ulscript,
            span.text_bytes,
            u8::from(truncated)
        )
    });
}
