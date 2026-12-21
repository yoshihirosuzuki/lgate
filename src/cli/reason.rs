//! The `reason` of a block: tells Claude the language the reply was judged
//! to be in and asks it to write the reply again in a language to check.
//! In Japanese when the languages to check include Japanese, and in English
//! otherwise (issue #40).

const JAPANESE: &str = "ja";

/// The `reason` for blocking a reply judged to be in `detected`, when the
/// languages to check are `languages` (one or more names, without `und`).
pub(super) fn block_reason(detected: &str, languages: &[&str]) -> String {
    match languages {
        // The text lgate gave before languages could be chosen, kept as it was.
        [JAPANESE] => format!(
            "返事が日本語ではありませんでした (判定した言語: {detected})。日本語で書き直してください。\
             英語のまま残す部分は、コードブロックに入れると判定から除かれます。"
        ),
        _ if languages.contains(&JAPANESE) => {
            let names: Vec<&str> = languages
                .iter()
                .map(|name| if *name == JAPANESE { "日本語" } else { name })
                .collect();
            format!(
                "返事が{}のどれでもありませんでした (判定した言語: {detected})。{}で書き直してください。\
                 ほかの言語のまま残す部分は、コードブロックに入れると判定から除かれます。",
                spaced(&join(&names, "、"), true),
                spaced(&join(&names, "か"), false),
            )
        }
        _ => {
            let names = english_list(languages);
            format!(
                "The reply was not in {names} (detected: {detected}). Rewrite it in {names}. \
                 Any part you keep in another language is left out of the check if you put it in a code block."
            )
        }
    }
}

/// `names` joined with `separator`, with a space between a separator and a
/// name in Latin letters.
fn join(names: &[&str], separator: &str) -> String {
    let mut joined = String::new();
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            let latin_before = joined.ends_with(|c: char| c.is_ascii_alphanumeric());
            let latin_after = name.starts_with(|c: char| c.is_ascii_alphanumeric());
            if latin_before && separator != "、" {
                joined.push(' ');
            }
            joined.push_str(separator);
            if latin_after && separator != "、" {
                joined.push(' ');
            }
        }
        joined.push_str(name);
    }
    joined
}

/// `text` with a space put before the Japanese that follows it when it ends
/// in Latin letters, and after the Japanese before it when it starts with
/// them, the way Japanese text sets Latin words apart.
fn spaced(text: &str, japanese_before: bool) -> String {
    let mut spaced = String::new();
    if japanese_before && text.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        spaced.push(' ');
    }
    spaced.push_str(text);
    if text.ends_with(|c: char| c.is_ascii_alphanumeric()) {
        spaced.push(' ');
    }
    spaced
}

/// `de`, `de or en`, `de, en or fr`.
fn english_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [name] => (*name).to_owned(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::block_reason;

    // The text from before languages could be chosen (issue #40: with
    // `--lang ja` alone, the same as now).
    #[test]
    fn japanese_alone_gives_the_text_from_before() {
        assert_eq!(
            block_reason("en", &["ja"]),
            "返事が日本語ではありませんでした (判定した言語: en)。日本語で書き直してください。\
             英語のまま残す部分は、コードブロックに入れると判定から除かれます。"
        );
    }

    #[test]
    fn japanese_and_others_give_a_japanese_text_naming_them_all() {
        assert_eq!(
            block_reason("de", &["ja", "en"]),
            "返事が日本語、en のどれでもありませんでした (判定した言語: de)。日本語か en で書き直してください。\
             ほかの言語のまま残す部分は、コードブロックに入れると判定から除かれます。"
        );
        assert_eq!(
            block_reason("de", &["en", "ja"]),
            "返事が en、日本語のどれでもありませんでした (判定した言語: de)。en か日本語で書き直してください。\
             ほかの言語のまま残す部分は、コードブロックに入れると判定から除かれます。"
        );
    }

    #[test]
    fn languages_without_japanese_give_an_english_text() {
        assert_eq!(
            block_reason("en", &["de"]),
            "The reply was not in de (detected: en). Rewrite it in de. \
             Any part you keep in another language is left out of the check if you put it in a code block."
        );
        assert_eq!(
            block_reason("fr", &["de", "en"]),
            "The reply was not in de or en (detected: fr). Rewrite it in de or en. \
             Any part you keep in another language is left out of the check if you put it in a code block."
        );
        assert!(block_reason("ja", &["de", "en", "fr"]).contains("not in de, en or fr"));
    }
}
