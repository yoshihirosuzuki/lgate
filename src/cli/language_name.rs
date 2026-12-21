//! The names the command gives languages: the primary language subtag of
//! BCP 47 (RFC 5646) for each CLD2 language code.

use super::english_names::ENGLISH_NAMES;

/// `und`, for a language that is not determined (RFC 5646 4.1).
pub(super) const UNDETERMINED: &str = "und";

/// The name lgate gives the language `name` stands for, or `None` when
/// `name` is neither such a name nor one of its English names. `und` is not
/// a language, so it is none. Case is not told apart.
///
/// A name lgate gives is looked for before the English names: `ga` is Irish,
/// though `Ga` is also the English name of `gaa`.
pub(super) fn find_language(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    let by_subtag = ENGLISH_NAMES.iter().find(|(subtag, _)| *subtag == name);
    by_subtag
        .or_else(|| {
            ENGLISH_NAMES
                .iter()
                .find(|(_, english)| english.iter().any(|english| english.to_lowercase() == name))
        })
        .map(|(subtag, _)| *subtag)
}

/// Every name lgate gives a language but `und`, with its English names, in
/// the order of the names.
pub(super) fn language_names() -> &'static [(&'static str, &'static [&'static str])] {
    ENGLISH_NAMES
}

pub(super) fn primary_language_subtag(cld2_code: &'static str) -> &'static str {
    match cld2_code {
        // Deprecated in the IANA language subtag registry (File-Date
        // 2026-11-30); RFC 5646 4.1 says to use their Preferred-Value.
        "iw" => "he",
        "jw" => "jv",
        "bh" => "bih",
        // Not languages: unknown (`un`, `xxx`), the joke languages Bork,
        // Pig Latin, Hacker and Elmer Fudd, and a script with no language
        // (`xx-Latn` and the like). RFC 5646 4.1 says to give `und`, not
        // `mis`, for a language with no subtag.
        "un" | "xxx" | "zzb" | "zzp" | "zzh" | "zze" => UNDETERMINED,
        code if code.starts_with("xx-") => UNDETERMINED,
        // `zh-Hant` and `sr-ME` add a script and a region to the language.
        code => code.split_once('-').map_or(code, |(language, _)| language),
    }
}

#[cfg(test)]
mod tests {
    use super::{UNDETERMINED, find_language, language_names, primary_language_subtag};
    use crate::cld2::language_codes;

    #[test]
    fn every_cld2_code_becomes_two_or_three_lowercase_letters() {
        for code in language_codes() {
            let subtag = primary_language_subtag(code);
            assert!(
                (2..=3).contains(&subtag.len()) && subtag.bytes().all(|b| b.is_ascii_lowercase()),
                "{code} -> {subtag}"
            );
        }
    }

    // The IANA language subtag registry (File-Date 2026-11-30) deprecates
    // these, and RFC 5646 4.1 says to use their Preferred-Value.
    #[test]
    fn deprecated_codes_become_their_preferred_values() {
        for (code, subtag) in [("iw", "he"), ("jw", "jv"), ("bh", "bih")] {
            assert_eq!(primary_language_subtag(code), subtag);
        }
    }

    #[test]
    fn the_script_and_the_region_after_the_language_are_dropped() {
        for (code, subtag) in [("zh-Hant", "zh"), ("sr-ME", "sr")] {
            assert_eq!(primary_language_subtag(code), subtag);
        }
    }

    // RFC 5646 4.1 says not to use `mis` for a language with no subtag, and
    // to use `und` or, by prior agreement, a private use subtag.
    #[test]
    fn codes_that_are_not_languages_become_und() {
        for code in [
            "un", "xxx", "zzb", "zzp", "zzh", "zze", "xx-Latn", "xx-Ogam",
        ] {
            assert_eq!(primary_language_subtag(code), UNDETERMINED, "{code}");
        }
    }

    #[test]
    fn registered_subtags_are_kept() {
        for code in ["ja", "en", "haw", "tlh"] {
            assert_eq!(primary_language_subtag(code), code);
        }
    }

    // tools/english-names.sh makes the table from the CLD2 codes; this
    // catches a table made from other codes than the command gives.
    #[test]
    fn the_english_names_cover_every_name_the_command_gives() {
        let mut given: Vec<&str> = language_codes()
            .map(primary_language_subtag)
            .filter(|subtag| *subtag != UNDETERMINED)
            .collect();
        given.sort_unstable();
        given.dedup();
        let listed: Vec<&str> = language_names().iter().map(|(subtag, _)| *subtag).collect();
        assert_eq!(listed, given);
    }

    // An English name that stood for two languages could not tell which to
    // check. A name lgate gives wins over an English name (`find_language`).
    #[test]
    fn no_english_name_stands_for_two_languages() {
        let mut names: Vec<String> = language_names()
            .iter()
            .flat_map(|(_, english)| english.iter().map(|name| name.to_lowercase()))
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn a_name_lgate_gives_wins_over_an_english_name() {
        assert_eq!(find_language("ga"), Some("ga"));
        assert_eq!(find_language("Irish"), Some("ga"));
    }

    #[test]
    fn a_language_is_found_by_its_name_or_english_name_in_any_case() {
        for name in ["ja", "JA", "Japanese", "japanese", "JAPANESE"] {
            assert_eq!(find_language(name), Some("ja"), "{name}");
        }
        assert_eq!(find_language("Castilian"), Some("es"));
    }

    /// The registry folds this `Description` onto two lines (File-Date
    /// 2026-11-30); the table must have it whole.
    #[test]
    fn an_english_name_on_two_lines_of_the_registry_is_found_whole() {
        assert_eq!(
            find_language("Interlingua (International Auxiliary Language Association)"),
            Some("ia")
        );
        assert_eq!(
            find_language("Interlingua (International Auxiliary Language"),
            None
        );
    }

    #[test]
    fn und_and_unknown_names_are_not_found() {
        for name in [UNDETERMINED, "jp", "", "Klingonese"] {
            assert_eq!(find_language(name), None, "{name}");
        }
    }
}
