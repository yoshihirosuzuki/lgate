//! Turns `unittest_data.h` of the C++ CLD2 into `unittest_texts.tsv`: the
//! texts the C++ unit test detects, for the tests of lgate.

use std::fmt::Write as _;

use crate::cpp::quoted_contents;
use crate::notice;

/// The CLD2 file the texts come from.
pub const UNITTEST_FILE: &str = "unittest_data.h";

/// The texts `unittest_data.h` of cld2-sys 1.0.2 has in its UTF-8 section,
/// other than the one that is not valid UTF-8.
pub const UNITTEST_TEXT_COUNT: usize = 201;

/// The file written into the output directory.
pub const UNITTEST_TEXTS: &str = "unittest_texts.tsv";

/// The texts are the constants between these two lines. The constants after
/// `#else` are the same texts written with escapes.
const UTF8_SECTION_START: &str = "#ifndef avoid_utf8_string_constants";
const UTF8_SECTION_END: &str = "#else";

/// The one constant of the UTF-8 section whose text is not valid UTF-8 (it is
/// written with escapes). The detector takes `&str`, so it never sees such a
/// text.
const NOT_UTF8: &str = "kTeststr_en_Latn_bad_UTF8";

/// The text of `unittest_texts.tsv`: the notices of `unittest_data.h`, then
/// one line per UTF-8 constant, its name and its text separated by a tab.
/// Fails unless there are `expected_count` texts, so that a changed CLD2
/// source fails loudly.
pub fn unittest_texts(header: &str, expected_count: usize) -> Result<String, String> {
    let mut tsv = notices(header)?;
    let mut count = 0;
    for statement in statements(utf8_section(header)?)? {
        let (name, text) = constant(&statement)?;
        if name == NOT_UTF8 {
            continue;
        }
        if text.contains('\\') {
            return Err(format!(
                "{UNITTEST_FILE}: {name}: escapes are not converted"
            ));
        }
        let _ = writeln!(tsv, "{name}\t{text}");
        count += 1;
    }
    if count != expected_count {
        return Err(format!(
            "{UNITTEST_FILE}: {count} UTF-8 texts, not {expected_count}"
        ));
    }
    Ok(tsv)
}

/// The notices of `unittest_data.h` (Apache-2.0 section 4(c)), after lines
/// that say the texts were converted from it (section 4(b)).
fn notices(header: &str) -> Result<String, String> {
    let mut tsv = format!(
        "# Texts converted from the C++ CLD2 by tools/cld2-tablegen. Do not edit.\n#\n\
         # One line per text: the name of the constant in {UNITTEST_FILE}, a tab, and\n\
         # the text. These are the UTF-8 constants of that file, except\n\
         # {NOT_UTF8}, which is not valid UTF-8.\n#\n\
         # {UNITTEST_FILE} carries the following notices:\n#\n"
    );
    for notice in notice::notices(header) {
        let _ = writeln!(tsv, "# {notice}");
    }
    let paragraph = notice::license_paragraph(header)
        .ok_or_else(|| format!("{UNITTEST_FILE}: no license paragraph"))?;
    tsv.push_str("#\n# and this license paragraph:\n#\n");
    for line in paragraph {
        let _ = writeln!(tsv, "#{line}");
    }
    Ok(tsv)
}

fn utf8_section(header: &str) -> Result<impl Iterator<Item = &str>, String> {
    let mut lines = header.lines();
    if !lines.by_ref().any(|line| line.trim() == UTF8_SECTION_START) {
        return Err(format!("{UNITTEST_FILE}: no UTF-8 section"));
    }
    Ok(lines.take_while(|line| line.trim() != UTF8_SECTION_END))
}

/// The `const char* ...;` statements of the section, each from its first
/// line to the line that ends in `;`. Other lines (comments, blank lines)
/// are left out.
fn statements<'a>(section: impl Iterator<Item = &'a str>) -> Result<Vec<String>, String> {
    let mut statements = Vec::new();
    let mut current: Option<String> = None;
    for line in section {
        match current.as_mut() {
            Some(statement) => {
                statement.push('\n');
                statement.push_str(line);
            }
            None if line.starts_with("const char*") => current = Some(line.to_string()),
            None => continue,
        }
        if line.trim_end().ends_with(';') {
            statements.extend(current.take());
        }
    }
    match current {
        Some(statement) => Err(format!(
            "{UNITTEST_FILE}: {}: no `;` before the end of the section",
            name_of(&statement).0
        )),
        None => Ok(statements),
    }
}

/// The name and the text of a `const char* name = "text" "text" ...;`
/// statement. Adjacent string literals are joined, as C++ joins them.
fn constant(statement: &str) -> Result<(&str, String), String> {
    let (name, value) = name_of(statement);
    let text = joined_literals(value)
        .ok_or_else(|| format!("{UNITTEST_FILE}: {name}: not string literals"))?;
    Ok((name, text))
}

/// The name after `const char*`, and what follows the `=` (empty when there
/// is no `=`).
fn name_of(statement: &str) -> (&str, &str) {
    let rest = statement.trim_start_matches("const char*");
    let (name, value) = rest.split_once('=').unwrap_or((rest, ""));
    (name.trim().trim_end_matches(';').trim_end(), value)
}

/// The contents of the string literals in `value`, joined, if `value` is one
/// or more string literals and a final `;`. Backslashes are kept, and an
/// escaped quote ends a literal early, so the value either fails to parse or
/// leaves a backslash in the text, which the caller refuses. The text of
/// `NOT_UTF8` is written with escapes, so they cannot be refused here.
fn joined_literals(value: &str) -> Option<String> {
    let mut rest = value.trim().strip_suffix(';')?.trim_end();
    if rest.is_empty() {
        return None;
    }
    let mut text = String::new();
    while !rest.is_empty() {
        let (contents, len) = quoted_contents(rest)?;
        text.push_str(contents);
        rest = rest[len..].trim_start();
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LICENSE: &str = "\
// Licensed under the Apache License, Version 2.0 (the \"License\");
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// limitations under the License.
";

    fn header(body: &str) -> String {
        format!(
            "// Copyright 2013 Google Inc. All Rights Reserved.\n//\n{LICENSE}\n//\n\
             // Author: someone\n//\n\n#ifndef GUARD_H_\n#define GUARD_H_\n\n{body}\n#endif\n"
        )
    }

    const BODY: &str = "\
#ifndef avoid_utf8_string_constants

const char* kTeststr_aa_Latn = \" nagay tanito\";
//const char* kTeststr_bh_Deva = \" commented out\";
// From 10% testing part of new lang=bh scrape
const char*  kTeststr_ja_Hani = \" このペ ジでは\";
const char* kTeststr_en_Latn_bad_UTF8 =  \"bad UTF-8:'\\xC0\\xA9' here\";

#else

const char* kTeststr_aa_Latn = \" escaped\";

#endif
";

    #[test]
    fn the_utf8_constants_follow_the_notices_and_the_one_not_utf8_is_left_out() {
        let expected = "\
# Texts converted from the C++ CLD2 by tools/cld2-tablegen. Do not edit.
#
# One line per text: the name of the constant in unittest_data.h, a tab, and
# the text. These are the UTF-8 constants of that file, except
# kTeststr_en_Latn_bad_UTF8, which is not valid UTF-8.
#
# unittest_data.h carries the following notices:
#
# Copyright 2013 Google Inc. All Rights Reserved.
# Author: someone
#
# and this license paragraph:
#
# Licensed under the Apache License, Version 2.0 (the \"License\");
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# limitations under the License.
kTeststr_aa_Latn\t nagay tanito
kTeststr_ja_Hani\t このペ ジでは
";
        assert_eq!(unittest_texts(&header(BODY), 2).unwrap(), expected);
    }

    #[test]
    fn another_number_of_texts_is_an_error() {
        let error = unittest_texts(&header(BODY), 3).unwrap_err();
        assert_eq!(error, "unittest_data.h: 2 UTF-8 texts, not 3");
    }

    #[test]
    fn an_escape_in_another_constant_is_an_error() {
        let body = BODY.replace("tanito", "tan\\tito");
        let error = unittest_texts(&header(&body), 2).unwrap_err();
        assert_eq!(
            error,
            "unittest_data.h: kTeststr_aa_Latn: escapes are not converted"
        );
    }

    #[test]
    fn an_escaped_quote_is_an_error() {
        let body = BODY.replace("\" nagay tanito\";", "\" nagay \\\"tanito\";");
        let error = unittest_texts(&header(&body), 2).unwrap_err();
        assert_eq!(
            error,
            "unittest_data.h: kTeststr_aa_Latn: not string literals"
        );
        let body = BODY.replace("\" nagay tanito\";", "\" nagay \\\" \"tanito\";");
        let error = unittest_texts(&header(&body), 2).unwrap_err();
        assert_eq!(
            error,
            "unittest_data.h: kTeststr_aa_Latn: escapes are not converted"
        );
    }

    #[test]
    fn a_header_without_the_license_paragraph_is_an_error() {
        let header = header(BODY).replace(LICENSE, "");
        let error = unittest_texts(&header, 2).unwrap_err();
        assert_eq!(error, "unittest_data.h: no license paragraph");
    }

    #[test]
    fn a_missing_utf8_section_is_an_error() {
        let body = BODY.replace("#ifndef avoid_utf8_string_constants", "");
        let error = unittest_texts(&header(&body), 2).unwrap_err();
        assert_eq!(error, "unittest_data.h: no UTF-8 section");
    }

    #[test]
    fn string_literals_on_several_lines_are_joined() {
        let body = BODY.replace(
            "kTeststr_aa_Latn = \" nagay tanito\";",
            "kTeststr_aa_Latn =\n      \" nagay\"\n      \" tanito\";",
        );
        let joined = unittest_texts(&header(&body), 2).unwrap();
        assert_eq!(joined, unittest_texts(&header(BODY), 2).unwrap());
    }

    #[test]
    fn a_value_other_than_string_literals_is_an_error() {
        for value in ["kOther;", "\" nagay tanito;", ";"] {
            let body = BODY.replace("\" nagay tanito\";", value);
            let error = unittest_texts(&header(&body), 2).unwrap_err();
            assert_eq!(
                error, "unittest_data.h: kTeststr_aa_Latn: not string literals",
                "{value}"
            );
        }
    }

    #[test]
    fn the_constant_that_is_not_utf8_must_still_be_string_literals() {
        let body = BODY.replace("\"bad UTF-8:'\\xC0\\xA9' here\";", "kOther;");
        let error = unittest_texts(&header(&body), 2).unwrap_err();
        assert_eq!(
            error,
            "unittest_data.h: kTeststr_en_Latn_bad_UTF8: not string literals"
        );
    }

    #[test]
    fn a_constant_without_a_value_is_an_error() {
        let body = BODY.replace(" = \" nagay tanito\";", ";");
        let error = unittest_texts(&header(&body), 2).unwrap_err();
        assert_eq!(
            error,
            "unittest_data.h: kTeststr_aa_Latn: not string literals"
        );
    }

    #[test]
    fn a_last_constant_without_its_semicolon_is_an_error() {
        let body = BODY.replace("here\";", "here\"");
        let error = unittest_texts(&header(&body), 2).unwrap_err();
        assert_eq!(
            error,
            "unittest_data.h: kTeststr_en_Latn_bad_UTF8: no `;` before the end of the section"
        );
    }
}
