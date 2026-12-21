// Lookups between languages, scripts and the per-script language numbers
// the scoring tables use.
//
// Rewritten in Rust from the C++ CLD2 (lang_script.cc and lang_script.h),
// keeping the behavior of the functions the detector calls. Those files
// carry the following notices:
//
// lang_script.cc: Copyright 2013 Google Inc. All Rights Reserved.
// lang_script.cc: Author: dsites@google.com (Dick Sites)
// lang_script.h: Copyright 2013 Google Inc. All Rights Reserved.
// lang_script.h: Author: dsites@google.com (Dick Sites)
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

use super::tables::language::*;
use super::tables::rtype::{RTypeNone, RTypeOne};
use super::tables::ulscript::{NUM_ULSCRIPTS, ULScript_Arabic, ULScript_Cyrillic, ULScript_Latin};
use super::tables::{
    LANGUAGE_TO_CODE, LANGUAGE_TO_PLANG, PLANG_TO_LANGUAGE_LATN, PLANG_TO_LANGUAGE_OTHR,
    ULSCRIPT_TO_DEFAULT_LANG, ULSCRIPT_TO_RTYPE,
};

/// `ULScriptRecognitionType`: how text in `ulscript` is scored.
pub(crate) fn recognition_type(ulscript: u8) -> u8 {
    let ulscript = if ulscript >= NUM_ULSCRIPTS {
        0
    } else {
        ulscript
    };
    ULSCRIPT_TO_RTYPE[usize::from(ulscript)]
}

/// `DefaultLanguage`: the language assumed for text in `ulscript`.
pub(crate) fn default_language(ulscript: u8) -> u16 {
    if ulscript >= NUM_ULSCRIPTS {
        return UNKNOWN_LANGUAGE;
    }
    ULSCRIPT_TO_DEFAULT_LANG[usize::from(ulscript)]
}

/// `PerScriptNumber`: the number of `lang` among the languages of
/// `ulscript`, as the scoring tables store it.
pub(crate) fn per_script_number(ulscript: u8, lang: u16) -> u8 {
    if ulscript >= NUM_ULSCRIPTS {
        return 0;
    }
    if ULSCRIPT_TO_RTYPE[usize::from(ulscript)] == RTypeNone {
        return 1;
    }
    LANGUAGE_TO_PLANG
        .get(usize::from(lang))
        .copied()
        .unwrap_or(0)
}

/// `FromPerScriptNumber`: the language that has `perscript_number` among
/// the languages of `ulscript`.
pub(crate) fn from_per_script_number(ulscript: u8, perscript_number: u8) -> u16 {
    if ulscript >= NUM_ULSCRIPTS {
        return UNKNOWN_LANGUAGE;
    }
    let rtype = ULSCRIPT_TO_RTYPE[usize::from(ulscript)];
    if rtype == RTypeNone || rtype == RTypeOne {
        return ULSCRIPT_TO_DEFAULT_LANG[usize::from(ulscript)];
    }
    if ulscript == ULScript_Latin {
        return PLANG_TO_LANGUAGE_LATN[usize::from(perscript_number)];
    }
    PLANG_TO_LANGUAGE_OTHR[usize::from(perscript_number)]
}

/// `LanguageCloseSet`: a number shared by languages that are hard to tell
/// apart, or 0 if `lang` is in no such set.
pub(crate) fn language_close_set(lang: u16) -> i32 {
    match lang {
        INDONESIAN | MALAY => 1,
        TIBETAN | DZONGKHA => 2,
        CZECH | SLOVAK => 3,
        ZULU | XHOSA => 4,
        BOSNIAN | CROATIAN | SERBIAN | MONTENEGRIN => 5,
        HINDI | MARATHI | BIHARI | NEPALI => 6,
        NORWEGIAN | NORWEGIAN_N | DANISH => 7,
        GALICIAN | SPANISH | PORTUGUESE => 8,
        KINYARWANDA | RUNDI => 9,
        _ => 0,
    }
}

/// `LScript4`: which of the four script groups of the expected-score table
/// `ulscript` belongs to.
pub(crate) fn lscript4(ulscript: u8) -> usize {
    [ULScript_Latin, ULScript_Cyrillic, ULScript_Arabic]
        .iter()
        .position(|&script| script == ulscript)
        .unwrap_or(3)
}

/// `LanguageCode`: the code CLD2 gives `lang`.
pub(crate) fn language_code(lang: u16) -> &'static str {
    let lang = if lang >= NUM_LANGUAGES {
        UNKNOWN_LANGUAGE
    } else {
        lang
    };
    LANGUAGE_TO_CODE[usize::from(lang)]
}

/// Every code CLD2 has for a language. The subscripts of the table that no
/// language uses have no code, and are left out.
#[cfg(test)]
pub(crate) fn language_codes() -> impl Iterator<Item = &'static str> {
    LANGUAGE_TO_CODE
        .iter()
        .copied()
        .filter(|code| !code.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cld2::tables::rtype::{RTypeCJK, RTypeMany};
    use crate::cld2::tables::ulscript::{ULScript_Common, ULScript_Hani, ULScript_Hebrew};

    #[test]
    fn latin_is_scored_by_quadgrams_and_hani_as_cjk() {
        assert_eq!(recognition_type(ULScript_Latin), RTypeMany);
        assert_eq!(recognition_type(ULScript_Hani), RTypeCJK);
        assert_eq!(
            recognition_type(NUM_ULSCRIPTS),
            recognition_type(ULScript_Common)
        );
    }

    #[test]
    fn a_language_round_trips_through_its_per_script_number() {
        let number = per_script_number(ULScript_Latin, FRENCH);
        assert_eq!(from_per_script_number(ULScript_Latin, number), FRENCH);
        let number = per_script_number(ULScript_Cyrillic, RUSSIAN);
        assert_eq!(from_per_script_number(ULScript_Cyrillic, number), RUSSIAN);
    }

    #[test]
    fn languages_out_of_the_table_have_per_script_number_0() {
        assert_eq!(per_script_number(ULScript_Latin, NUM_LANGUAGES), 0);
    }

    fn first_script_of_type(rtype: u8) -> u8 {
        let at = ULSCRIPT_TO_RTYPE.iter().position(|&r| r == rtype);
        u8::try_from(at.expect("a script of the type")).unwrap()
    }

    // The detector only asks these of scripts in the table, and asks for
    // per-script numbers only for scripts of RTypeMany and RTypeCJK. The
    // expected values follow lang_script.cc 315-334.
    #[test]
    fn scripts_out_of_the_table_give_no_language_and_number_0() {
        assert_eq!(default_language(NUM_ULSCRIPTS), UNKNOWN_LANGUAGE);
        assert_eq!(per_script_number(NUM_ULSCRIPTS, FRENCH), 0);
        assert_eq!(from_per_script_number(NUM_ULSCRIPTS, 1), UNKNOWN_LANGUAGE);
    }

    #[test]
    fn scripts_with_no_or_one_language_number_it_1_and_give_their_default() {
        let none = first_script_of_type(RTypeNone);
        let one = first_script_of_type(RTypeOne);
        assert_eq!(per_script_number(none, FRENCH), 1);
        for ulscript in [none, one] {
            assert_eq!(
                from_per_script_number(ulscript, 7),
                default_language(ulscript),
                "script {ulscript}"
            );
        }
    }

    #[test]
    fn close_sets_group_languages_that_are_hard_to_tell_apart() {
        assert_eq!(language_close_set(CZECH), language_close_set(SLOVAK));
        assert_eq!(language_close_set(ENGLISH), 0);
    }

    #[test]
    fn language_codes_are_the_cld2_codes() {
        assert_eq!(language_code(JAPANESE), "ja");
        assert_eq!(language_code(HEBREW), "iw");
        assert_eq!(language_code(NUM_LANGUAGES), "un");
        assert_eq!(default_language(ULScript_Hebrew), HEBREW);
    }
}
