// The detector: scores every span of the text, tries again with more text
// removed when the answer is weak, and picks one language from the top
// three.
//
// Rewritten in Rust from the C++ CLD2 (compact_lang_det.cc,
// compact_lang_det_impl.cc and compact_lang_det_impl.h), keeping the
// behavior of `ExtDetectLanguageSummary` for plain text with no hints. Those
// files carry the following notices:
//
// compact_lang_det.cc: Copyright 2013 Google Inc. All Rights Reserved.
// compact_lang_det.cc: Author: dsites@google.com (Dick Sites)
// compact_lang_det_impl.cc: Copyright 2013 Google Inc. All Rights Reserved.
// compact_lang_det_impl.cc: Author: dsites@google.com (Dick Sites)
// compact_lang_det_impl.h: Copyright 2013 Google Inc. All Rights Reserved.
// compact_lang_det_impl.h: Author: dsites@google.com (Dick Sites)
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

mod trace_lines;

use super::lang_script::{language_close_set, language_code};
use super::scanner::ScriptScanner;
use super::score::{ScoringContext, score_one_script_span};
use super::squeeze::{
    Predictor, cheap_rep_words_inplace, cheap_squeeze_inplace, cheap_squeeze_trigger_test,
};
use super::tables::CLOSEST_ALT_LANGUAGE;
use super::tables::language::{
    ENGLISH, FRENCH, GERMAN, ITALIAN, SPANISH, TG_UNKNOWN_LANGUAGE, UNKNOWN_LANGUAGE,
};
use super::tote::{DOC_TOTE_SIZE, DocTote, UNUSED_KEY};

/// `kCLDFlagFinish`: answer from this pass, whatever it gives.
const FLAG_FINISH: i32 = 1;
/// `kCLDFlagSqueeze`: squeeze every span.
const FLAG_SQUEEZE: i32 = 2;
/// `kCLDFlagRepeats`: remove repeated words from every span.
const FLAG_REPEATS: i32 = 4;
/// `kCLDFlagTop40`: set when trying again, but nothing reads it.
const FLAG_TOP40: i32 = 8;

/// `kCheapSqueezeTestThresh`: spans over half of this are tested for
/// squeezing.
const CHEAP_SQUEEZE_TEST_THRESH: usize = 4096;
/// `kGoodLang1Percent`.
const GOOD_LANG1_PERCENT: i32 = 70;
/// `kGoodLang1and2Percent`.
const GOOD_LANG1_AND_2_PERCENT: i32 = 93;
/// `kShortTextThresh`.
const SHORT_TEXT_THRESH: i32 = 256;
/// `kNonEnBoilerplateMinPercent`.
const NON_EN_BOILERPLATE_MIN_PERCENT: i32 = 17;
/// `kNonFIGSBoilerplateMinPercent`.
const NON_FIGS_BOILERPLATE_MIN_PERCENT: i32 = 20;
/// `kGoodFirstMinPercent`.
const GOOD_FIRST_MIN_PERCENT: i32 = 26;
/// `kIgnoreMaxPercent`.
const IGNORE_MAX_PERCENT: i32 = 20;
/// `kMinReliableKeepPercent`.
const MIN_RELIABLE_KEEP_PERCENT: i32 = 41;
/// `kGoodSecondT1T2MinBytes`.
const GOOD_SECOND_T1_T2_MIN_BYTES: i32 = 15;

/// The most bytes of a text that are judged. Judging more could overflow
/// the i32 totals (the doc tote's, and the bytes times 100 in
/// `TopLanguages::extract`), which the C++ keeps in an int too. Nothing
/// overflows up to 1,988,410 bytes; the owner chose this round number below
/// that.
const MAX_TEXT_BYTES: usize = 1_000_000;

/// `ExtDetectLanguageSummary` for plain text with no hints and flags 0, on
/// the first [`MAX_TEXT_BYTES`] bytes of `text` at most: the CLD2 code of
/// the language, or `None` where the C++ gives `UNKNOWN_LANGUAGE`.
pub(crate) fn detect_language(text: &str) -> Option<&'static str> {
    let lang = detect_language_summary(first_part(text), 0);
    (lang != UNKNOWN_LANGUAGE).then(|| language_code(lang))
}

/// `text` up to [`MAX_TEXT_BYTES`] bytes, ending where a character starts.
fn first_part(text: &str) -> &str {
    &text[..text.floor_char_boundary(MAX_TEXT_BYTES.min(text.len()))]
}

/// `DetectLanguageSummaryV2` returning only the summary language. It
/// calls itself once more to squeeze the text, and once more when the
/// answer is weak.
fn detect_language_summary(text: &str, flags: i32) -> u16 {
    trace_lines::call(flags, text);
    if text.is_empty() {
        return UNKNOWN_LANGUAGE;
    }
    let Some((doc_tote, total_text_bytes)) = score_spans(text, flags) else {
        return detect_language_summary(text, flags | FLAG_SQUEEZE);
    };
    match summarize(doc_tote, total_text_bytes, flags) {
        PassResult::Language(lang) => lang,
        PassResult::Again(flags) => detect_language_summary(text, flags),
    }
}

/// What the scores of one pass over the text give.
#[derive(Debug, PartialEq)]
enum PassResult {
    /// The summary language.
    Language(u16),
    /// The answer is weak: score the text again with these flags.
    Again(i32),
}

/// The rest of `DetectLanguageSummaryV2` after the spans are scored:
/// settles close pairs, and either gives the summary language or asks for
/// another pass.
fn summarize(mut doc_tote: DocTote, total_text_bytes: i32, flags: i32) -> PassResult {
    refine_scored_close_pairs(&mut doc_tote);
    trace_lines::doc_tote("REFINE", &doc_tote);
    doc_tote.sort(3);
    let top = TopLanguages::extract(&doc_tote, total_text_bytes);
    trace_lines::top_languages("EXTRACT", &top);
    if !top.is_good_answer(flags, total_text_bytes) {
        // The C++ also sets kCLDFlagShort and kCLDFlagUseWords for text under
        // kShortTextThresh bytes (2061), which never gets here: is_good_answer
        // takes any text of up to kShortTextThresh bytes.
        return PassResult::Again(flags | FLAG_TOP40 | FLAG_REPEATS | FLAG_FINISH);
    }
    remove_unreliable_languages(&mut doc_tote);
    trace_lines::doc_tote("UNREL", &doc_tote);
    doc_tote.sort(3);
    let top = TopLanguages::extract(&doc_tote, total_text_bytes);
    trace_lines::top_languages("EXTRACT2", &top);
    let summary_lang = top.summary_lang(total_text_bytes);
    trace_lines::summary(summary_lang);
    PassResult::Language(summary_lang)
}

/// Scores every span of `text` into a document total, and returns it with
/// the bytes scored. `None` when a span shows that the text should be
/// squeezed first.
fn score_spans(text: &str, flags: i32) -> Option<(DocTote, i32)> {
    let mut doc_tote = DocTote::new();
    let mut context = ScoringContext::new();
    // Carries on over the spans, unlike the one squeezing uses.
    let mut predictor = Predictor::new();
    let mut scanner = ScriptScanner::new(text);
    let mut total_text_bytes = 0;
    while let Some(mut span) = scanner.next_span_lower() {
        if flags & FLAG_SQUEEZE != 0 {
            span.text_bytes = cheap_squeeze_inplace(span.text, span.text_bytes);
            trace_lines::squeezed(&span);
        } else if (CHEAP_SQUEEZE_TEST_THRESH >> 1) < span.text_bytes
            && flags & FLAG_FINISH == 0
            && cheap_squeeze_trigger_test(span.text, span.text_bytes)
        {
            trace_lines::squeeze_triggered();
            return None;
        }
        if flags & FLAG_REPEATS != 0 {
            span.text_bytes = cheap_rep_words_inplace(span.text, span.text_bytes, &mut predictor);
            trace_lines::repeats_removed(&span, &predictor);
        }
        score_one_script_span(&span, &mut context, &mut doc_tote);
        total_text_bytes += span.text_bytes as i32;
        trace_lines::doc_tote("TOTE", &doc_tote);
    }
    Some((doc_tote, total_text_bytes))
}

/// `RefineScoredClosePairs`: of two languages in the same close set, moves
/// all of the one with fewer bytes (the first on a tie) into the other.
fn refine_scored_close_pairs(doc_tote: &mut DocTote) {
    for sub in 0..DOC_TOTE_SIZE {
        let close_set = language_close_set(doc_tote.key(sub));
        if close_set == 0 {
            continue;
        }
        let pair = (sub + 1..DOC_TOTE_SIZE)
            .find(|&sub2| language_close_set(doc_tote.key(sub2)) == close_set);
        let Some(sub2) = pair else {
            continue;
        };
        if doc_tote.value(sub) < doc_tote.value(sub2) {
            doc_tote.move_slot(sub, sub2);
        } else {
            doc_tote.move_slot(sub2, sub);
        }
    }
}

/// `kClosestAltLanguage`: the language closest to `lang`, or
/// `UNKNOWN_LANGUAGE` for none.
fn closest_alt_language(lang: u16) -> u16 {
    CLOSEST_ALT_LANGUAGE
        .get(usize::from(lang))
        .copied()
        .unwrap_or(UNKNOWN_LANGUAGE)
}

/// `RemoveUnreliableLanguages` (the doc tote is sorted): merges each
/// language under 41% reliable with its closest language if that one is in
/// the tote too, then frees the slots still under 41%.
fn remove_unreliable_languages(doc_tote: &mut DocTote) {
    for sub in 0..DOC_TOTE_SIZE {
        let lang = doc_tote.key(sub);
        if lang == UNUSED_KEY || doc_tote.value(sub) == 0 {
            continue;
        }
        // The C++ divides by the bytes, as reliable_percent does when they
        // are not 0.
        let percent = doc_tote.reliable_percent(sub);
        if percent >= MIN_RELIABLE_KEEP_PERCENT {
            continue;
        }
        let altlang = closest_alt_language(lang);
        if altlang == UNKNOWN_LANGUAGE {
            continue;
        }
        let Some(altsub) = doc_tote.find(altlang) else {
            continue;
        };
        if doc_tote.value(altsub) == 0 {
            continue;
        }
        let percent2 = doc_tote.reliable_percent(altsub);
        // Into the more reliable one; on a tie, into the lower language.
        let into_lang = percent2 < percent || (percent2 == percent && lang < altlang);
        let (to, from) = if into_lang {
            (sub, altsub)
        } else {
            (altsub, sub)
        };
        let new_percent = percent.max(percent2).max(MIN_RELIABLE_KEEP_PERCENT);
        doc_tote.merge_at_percent(from, to, new_percent);
    }
    for sub in 0..DOC_TOTE_SIZE {
        if doc_tote.key(sub) == UNUSED_KEY || doc_tote.value(sub) == 0 {
            continue;
        }
        if doc_tote.reliable_percent(sub) < MIN_RELIABLE_KEEP_PERCENT {
            doc_tote.free(sub);
        }
    }
}

/// What `ExtractLangEtc` gives that the detector uses: the top three
/// languages of a sorted doc tote, the percent of the text in each, and
/// whether the top one is reliable.
struct TopLanguages {
    language3: [u16; 3],
    percent3: [i32; 3],
    is_reliable: bool,
}

impl TopLanguages {
    fn extract(doc_tote: &DocTote, total_text_bytes: i32) -> Self {
        let mut language3 = [UNKNOWN_LANGUAGE; 3];
        let mut bytecount = [0; 3];
        for i in 0..3 {
            let lang = doc_tote.key(i);
            if lang != UNUSED_KEY && lang != UNKNOWN_LANGUAGE {
                language3[i] = lang;
                bytecount[i] = doc_tote.value(i);
            }
        }
        let bytecount12 = bytecount[0] + bytecount[1];
        let bytecount123 = bytecount12 + bytecount[2];
        let total = total_text_bytes.max(bytecount123).max(1);
        // Percents of the running sums, less the one before, round better.
        let mut percent3 = [
            bytecount[0] * 100 / total,
            bytecount12 * 100 / total,
            bytecount123 * 100 / total,
        ];
        percent3[2] -= percent3[1];
        percent3[1] -= percent3[0];
        // Keep them in order after rounding (96, 1.6, 1.4 gives 96, 1, 2).
        if percent3[1] < percent3[2] {
            percent3[1] += 1;
            percent3[2] -= 1;
        }
        if percent3[0] < percent3[1] {
            percent3[0] += 1;
            percent3[1] -= 1;
        }
        let ignore_percent = 100 - percent3.iter().sum::<i32>();
        let is_reliable = language3[0] != UNKNOWN_LANGUAGE
            && doc_tote.reliable_percent(0) >= MIN_RELIABLE_KEEP_PERCENT
            && ignore_percent <= IGNORE_MAX_PERCENT;
        TopLanguages {
            language3,
            percent3,
            is_reliable,
        }
    }

    /// Whether this pass can give the answer, or the text should be scored
    /// again with repeated words removed.
    fn is_good_answer(&self, flags: i32, total_text_bytes: i32) -> bool {
        let [p0, p1, _] = self.percent3;
        flags & FLAG_FINISH != 0
            || total_text_bytes <= SHORT_TEXT_THRESH
            || (self.is_reliable
                && (p0 >= GOOD_LANG1_PERCENT || p0 + p1 >= GOOD_LANG1_AND_2_PERCENT))
    }

    /// `CalcSummaryLang`, giving only the language; the reliability it
    /// also sets is not used. The top language, or the second when the
    /// first looks like boilerplate (English, or French, Italian, German or
    /// Spanish before another language), or `UNKNOWN_LANGUAGE` when it has
    /// too little of the text.
    fn summary_lang(&self, total_text_bytes: i32) -> u16 {
        let (language3, percent3) = (self.language3, self.percent3);
        let mut slot_count = 3;
        let mut active_slot = [0, 1, 2];
        let mut ignore_percent = 0;
        let mut return_percent = percent3[0];
        let mut summary_lang = language3[0];
        // `TG_UNKNOWN_LANGUAGE` is text to ignore. The C++ computes the
        // percent from the first slot even when that is the one removed.
        for i in 0..3 {
            if language3[i] == TG_UNKNOWN_LANGUAGE {
                ignore_percent += percent3[i];
                for j in i + 1..3 {
                    active_slot[j - 1] = active_slot[j];
                }
                slot_count -= 1;
                return_percent = (percent3[0] * 100) / (101 - ignore_percent);
                summary_lang = language3[active_slot[0]];
            }
        }
        let (lang1, lang2) = (language3[active_slot[0]], language3[active_slot[1]]);
        let (percent1, percent2) = (percent3[active_slot[0]], percent3[active_slot[1]]);
        // Wraps past 2^31 like the C++ int does.
        let second_bytes = total_text_bytes.wrapping_mul(percent2) / 100;
        let second_is_big =
            lang2 != UNKNOWN_LANGUAGE && second_bytes >= GOOD_SECOND_T1_T2_MIN_BYTES;
        if (lang1 == ENGLISH
            && lang2 != ENGLISH
            && second_is_big
            && percent2 >= NON_EN_BOILERPLATE_MIN_PERCENT)
            || (is_figs(lang1)
                && !is_efigs(lang2)
                && second_is_big
                && percent2 >= NON_FIGS_BOILERPLATE_MIN_PERCENT)
        {
            ignore_percent += percent1;
            return_percent = (percent2 * 100) / (101 - ignore_percent);
            summary_lang = lang2;
        } else if (lang2 == ENGLISH && lang1 != ENGLISH) || (is_figs(lang2) && !is_efigs(lang1)) {
            ignore_percent += percent2;
            return_percent = (percent1 * 100) / (101 - ignore_percent);
        }
        if return_percent < GOOD_FIRST_MIN_PERCENT || slot_count == 0 {
            return UNKNOWN_LANGUAGE;
        }
        summary_lang
    }
}

/// `IsFIGS`.
fn is_figs(lang: u16) -> bool {
    matches!(lang, FRENCH | ITALIAN | GERMAN | SPANISH)
}

/// `IsEFIGS`.
fn is_efigs(lang: u16) -> bool {
    lang == ENGLISH || is_figs(lang)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use crate::cld2::test_support::Lcg;
    use crate::cld2::trace;

    /// FNV-1a 64 of the lines a C++ program wrote for the C++ CLD2 steps
    /// after scoring, over the same doc totes as
    /// [`every_summary_of_the_scores_matches_the_cpp`].
    const CPP_TAIL_SWEEP_FNV: u64 = 0x5adb_23ec_be71_31d6;

    /// Languages that reach the close pairs, the closest-language merges,
    /// the boilerplate rules, `TG_UNKNOWN_LANGUAGE` (25), `UNKNOWN_LANGUAGE`
    /// (26), slots shared by several languages, and languages past
    /// `HAWAIIAN` (164).
    const LANGS: [u16; 44] = [
        0, 1, 2, 4, 5, 7, 8, 10, 12, 13, 14, 16, 17, 25, 26, 27, 28, 29, 31, 34, 35, 38, 40, 50,
        54, 64, 68, 69, 77, 78, 80, 83, 84, 101, 105, 135, 143, 147, 157, 160, 164, 165, 300, 511,
    ];
    const EFIGS: [u16; 5] = [ENGLISH, FRENCH, GERMAN, ITALIAN, SPANISH];
    const FLAGS: [i32; 4] = [
        0,
        FLAG_SQUEEZE,
        FLAG_FINISH,
        FLAG_FINISH | FLAG_SQUEEZE | FLAG_REPEATS | FLAG_TOP40,
    ];

    /// A doc tote of 1 to 12 additions, the text bytes (the bytes added,
    /// more, or fewer) and the flags, as the C++ program makes them.
    fn scores(lcg: &mut Lcg) -> (DocTote, i32, i32) {
        let mut doc_tote = DocTote::new();
        let mut sum = 0;
        for _ in 0..lcg.next() % 12 + 1 {
            let lang = if lcg.next().is_multiple_of(4) {
                EFIGS[lcg.next() % 5]
            } else {
                LANGS[lcg.next() % LANGS.len()]
            };
            let bytes = if lcg.next().is_multiple_of(2) {
                lcg.next() % 400 + 1
            } else {
                (lcg.next() % 4 + 1) * 50
            } as i32;
            let score = (lcg.next() % 1000) as i32;
            let reliability = (lcg.next() % 101) as i32;
            doc_tote.add(lang, bytes, score, reliability);
            sum += bytes;
        }
        let total_text_bytes = match lcg.next() % 3 {
            1 => sum + (lcg.next() % 300) as i32,
            2 => sum - sum.min((lcg.next() % 300) as i32),
            _ => sum,
        };
        (doc_tote, total_text_bytes, FLAGS[lcg.next() % 4])
    }

    /// The C++ leaves the other values of unused slots unset.
    fn without_unused_slots(lines: &str) -> String {
        lines
            .lines()
            .map(|line| {
                let words: Vec<&str> = line
                    .split(' ')
                    .map(|word| {
                        if word.starts_with("65535:") {
                            "65535:-"
                        } else {
                            word
                        }
                    })
                    .collect();
                words.join(" ") + "\n"
            })
            .collect()
    }

    #[test]
    fn an_unreliable_language_is_not_merged_into_its_closest_language_with_no_bytes() {
        // RemoveUnreliableLanguages skips the merge (1025-1027), then frees
        // the unreliable language and keeps the slot with no bytes
        // (1072-1090).
        let (lang, alt) = (0..CLOSEST_ALT_LANGUAGE.len() as u16)
            .map(|lang| (lang, closest_alt_language(lang)))
            .find(|&(_, alt)| alt != UNKNOWN_LANGUAGE)
            .unwrap();
        let mut doc_tote = DocTote::new();
        doc_tote.add(lang, 100, 300, 10);
        doc_tote.add(alt, 0, 200, 0);
        remove_unreliable_languages(&mut doc_tote);
        assert_eq!(doc_tote.find(lang), None);
        let sub = doc_tote.find(alt).unwrap();
        let slot = (
            doc_tote.value(sub),
            doc_tote.score(sub),
            doc_tote.reliability(sub),
        );
        assert_eq!(slot, (0, 200, 0));
    }

    #[test]
    fn every_summary_of_the_scores_matches_the_cpp() {
        let mut lcg = Lcg::new();
        let mut out = String::new();
        for k in 0..20000 {
            let (doc_tote, total_text_bytes, flags) = scores(&mut lcg);
            writeln!(out, "CASE {k} total={total_text_bytes} flags={flags}").unwrap();
            let mut result = None;
            let lines =
                trace::collect(|| result = Some(summarize(doc_tote, total_text_bytes, flags)));
            out += &without_unused_slots(&lines);
            if let Some(PassResult::Again(next)) = result {
                writeln!(out, "AGAIN {next}").unwrap();
            }
        }
        assert_eq!(trace::fnv1a64(out.as_bytes()), CPP_TAIL_SWEEP_FNV);
    }

    /// `piece` repeated to at least `bytes` bytes.
    fn repeated(piece: &str, bytes: usize) -> String {
        piece.repeat(bytes.div_ceil(piece.len()))
    }

    /// English words in a pseudo-random order, to at least `bytes` bytes.
    /// Unlike a repeated sentence, squeezing does not take them out.
    fn english_words(bytes: usize) -> String {
        let words: Vec<&str> = "the people would like to know about their work and what they \
                                think of this government because there is always something \
                                new every year"
            .split_whitespace()
            .collect();
        let mut lcg = Lcg::new();
        let mut text = String::new();
        while text.len() < bytes {
            text += words[lcg.next() % words.len()];
            text.push(' ');
        }
        text
    }

    #[test]
    fn only_the_first_million_bytes_are_judged() {
        // Judged whole, the English after the first 1,000,000 bytes is
        // twice the Japanese before it.
        let mut text = repeated("これは日本語で書いた文章です。", 1_000_000);
        text += &english_words(2_000_000);
        assert_eq!(detect_language(&text), Some("ja"));
    }

    #[test]
    fn a_text_whose_totals_would_overflow_i32_gets_the_answer_of_its_first_part() {
        // Each letter of "aβա" is a span of its own, which makes the judged
        // bytes about 2.2 times the text. Judged whole, the bytes times 100
        // in TopLanguages::extract overflow i32 at 10,737,421 bytes of it
        // (measured in a dev build, which panics on the overflow).
        let mut text = repeated("aβա", 10_737_421);
        text.truncate(text.floor_char_boundary(10_737_421));
        let first = &text[..text.floor_char_boundary(MAX_TEXT_BYTES)];
        assert_eq!(detect_language(&text), detect_language(first));
    }

    #[test]
    fn the_first_part_ends_before_a_character_across_the_limit() {
        let across = "a".repeat(MAX_TEXT_BYTES - 1) + "あ";
        assert_eq!(first_part(&across), "a".repeat(MAX_TEXT_BYTES - 1));
        let at_the_limit = "a".repeat(MAX_TEXT_BYTES);
        assert_eq!(first_part(&at_the_limit), at_the_limit);
    }
}
