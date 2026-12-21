//! Just enough of a C++ reader to pull constant tables out of the CLD2 sources.
//!
//! It understands what those files use: `//` and `/* */` comments, integer
//! literals (decimal and octal, and in tables and scalars also hexadecimal),
//! string literals, braces, enum constants, object-like `#define`s, `static`
//! variables set to an integer or a name, and `(a >= b) ? x : y`.
//! Inside a table, commas and parentheses only separate values; anything else not
//! listed here is an error, so an unexpected construct stops the conversion
//! instead of being skipped.

use std::collections::HashMap;
use std::num::ParseIntError;

/// Enum constants defined in the CLD2 headers, by name.
#[derive(Default)]
pub struct Symbols {
    values: HashMap<String, i64>,
    /// The constants of each `typedef enum {...} Name;`, in declaration order.
    enums: HashMap<String, Vec<(String, i64)>>,
}

impl Symbols {
    /// Reads the enums of each `(file name, text)`.
    pub fn from_headers<'a>(
        headers: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Symbols, String> {
        let mut symbols = Symbols::default();
        for (name, text) in headers {
            symbols
                .add_header(text)
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(symbols)
    }

    fn add_header(&mut self, text: &str) -> Result<(), String> {
        let text = strip_comments(text);
        for (body, type_name) in enum_bodies(&text) {
            let constants = enum_constants(body)?;
            self.values.extend(constants.iter().cloned());
            self.enums.insert(type_name.to_string(), constants);
        }
        Ok(())
    }

    /// The constants of the enum named `type_name`, in declaration order.
    pub fn enum_constants(&self, type_name: &str) -> Result<&[(String, i64)], String> {
        self.enums
            .get(type_name)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("enum {type_name} not found"))
    }
}

/// One source file with its comments removed, and its `#define`s and simple
/// `static` variables resolved.
pub struct CppFile {
    text: String,
    names: HashMap<String, i64>,
}

impl CppFile {
    pub fn parse(source: &str, symbols: &Symbols) -> CppFile {
        let text = strip_comments(source);
        let mut names = symbols.values.clone();
        add_defines(&text, &mut names);
        add_simple_variables(&text, &mut names);
        CppFile { text, names }
    }

    /// The values of `name[...] = { ... }` whose entries are each a name, an
    /// integer, or `(a >= b) ? x : y` (as in kClosestAltLanguage). Unlike
    /// `int_array`, the initializer must not nest braces.
    pub fn choice_array(&self, name: &str) -> Result<Vec<i64>, String> {
        let open = self.find_definition(name, '{')?;
        let close = self.text[open..]
            .find('}')
            .ok_or_else(|| format!("{name}: no closing brace"))?
            + open;
        let entries = self.text[open..close]
            .split(',')
            .map(str::trim)
            .filter(|e| !e.is_empty());
        entries
            .map(|entry| self.choice(entry).map_err(|e| format!("{name}: {e}")))
            .collect()
    }

    fn choice(&self, entry: &str) -> Result<i64, String> {
        let Some((condition, branches)) = entry.split_once('?') else {
            return self.value_of(entry);
        };
        let (when_true, when_false) = branches
            .split_once(':')
            .ok_or_else(|| format!("{entry}: no ':'"))?;
        let condition = condition
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')');
        let (left, right) = condition
            .split_once(">=")
            .ok_or_else(|| format!("{entry}: no '>='"))?;
        let holds = self.value_of(left.trim())? >= self.value_of(right.trim())?;
        self.value_of(if holds {
            when_true.trim()
        } else {
            when_false.trim()
        })
    }

    /// The value of `name = <value> [* <value>]... ;`, where each value is an
    /// integer or a known name.
    pub fn scalar(&self, name: &str) -> Result<i64, String> {
        let start = self.find_definition(name, '=')?;
        let end = self.text[start..]
            .find(';')
            .ok_or_else(|| format!("{name}: no ';'"))?
            + start;
        let mut product = 1i64;
        for factor in self.text[start..end].split('*') {
            product *= self
                .value_of(factor.trim())
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(product)
    }

    /// Every integer in the initializer of `name[...] = { ... }`, in order,
    /// with nested braces flattened.
    pub fn int_array(&self, name: &str) -> Result<Vec<i64>, String> {
        let mut values = Vec::new();
        for token in self.initializer_tokens(name)? {
            match token {
                Token::Word(word) => {
                    values.push(self.value_of(&word).map_err(|e| format!("{name}: {e}"))?)
                }
                Token::Str(_) => return Err(format!("{name}: unexpected string literal")),
            }
        }
        Ok(values)
    }

    /// Every string literal in the initializer of `name[...] = { ... }`.
    pub fn string_array(&self, name: &str) -> Result<Vec<String>, String> {
        let mut values = Vec::new();
        for token in self.initializer_tokens(name)? {
            match token {
                Token::Str(value) => values.push(value),
                Token::Word(word) => return Err(format!("{name}: unexpected {word}")),
            }
        }
        Ok(values)
    }

    fn initializer_tokens(&self, name: &str) -> Result<Vec<Token>, String> {
        let open = self.find_definition(name, '{')?;
        tokens_until_close(&self.text[open..]).map_err(|e| format!("{name}: {e}"))
    }

    /// Where the value of `name` starts: for `after == '{'`, just inside the `{`
    /// of `name[...] = {`; for `after == '='`, at the first non-space after the
    /// `=`. The first `name` that is not part of a longer name and has that shape
    /// is taken.
    fn find_definition(&self, name: &str, after: char) -> Result<usize, String> {
        let bytes = self.text.as_bytes();
        let mut from = 0;
        while let Some(found) = self.text[from..].find(name) {
            let start = from + found;
            let end = start + name.len();
            from = end;
            if start > 0 && is_ident_byte(bytes[start - 1]) {
                continue;
            }
            if let Some(offset) = definition_tail(&self.text[end..], after) {
                return Ok(end + offset);
            }
        }
        Err(format!("{name}: definition not found"))
    }

    fn value_of(&self, word: &str) -> Result<i64, String> {
        if let Some(digits) = word.strip_prefix('-') {
            return self.value_of(digits).map(|v| -v);
        }
        if let Some(hex) = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
            return i64::from_str_radix(hex, 16).map_err(|e| format!("{word}: {e}"));
        }
        if word.starts_with(|c: char| c.is_ascii_digit()) {
            return decimal_or_octal(word).map_err(|e| format!("{word}: {e}"));
        }
        self.names
            .get(word)
            .copied()
            .ok_or_else(|| format!("unknown name {word}"))
    }
}

/// The value of a decimal or octal integer literal, with an optional `+` or
/// `-` in front. As in C++, a literal of more than one digit that starts with
/// `0` is octal, so `010` is 8 and `08` is an error.
fn decimal_or_octal(text: &str) -> Result<i64, ParseIntError> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let radix = if unsigned.len() > 1 && unsigned.starts_with('0') {
        8
    } else {
        10
    };
    i64::from_str_radix(text, radix)
}

enum Token {
    Word(String),
    Str(String),
}

/// After a name: any number of `[...]`, then `=`; for `after == '{'` also the `{`.
/// Returns the offset just past the last of these, and for `after == '='` also
/// past the spaces after the `=`.
fn definition_tail(rest: &str, after: char) -> Option<usize> {
    let mut i = skip_space(rest, 0);
    while rest[i..].starts_with('[') {
        i += rest[i..].find(']')? + 1;
        i = skip_space(rest, i);
    }
    if !rest[i..].starts_with('=') {
        return None;
    }
    i = skip_space(rest, i + 1);
    if after == '=' {
        return Some(i);
    }
    rest[i..].starts_with('{').then_some(i + 1)
}

fn skip_space(text: &str, from: usize) -> usize {
    from + text[from..].len() - text[from..].trim_start().len()
}

/// Tokens from just inside an opening `{` up to its matching `}`.
fn tokens_until_close(text: &str) -> Result<Vec<Token>, String> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut depth = 1;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(tokens);
                }
            }
            b',' | b'(' | b')' => {}
            b'"' => {
                let (value, len) = string_literal(&text[i..])?;
                tokens.push(Token::Str(value));
                i += len;
                continue;
            }
            c if c.is_ascii_whitespace() => {}
            c if c == b'-' || is_ident_byte(c) => {
                let len = 1 + bytes[i + 1..]
                    .iter()
                    .take_while(|&&b| is_ident_byte(b))
                    .count();
                tokens.push(Token::Word(text[i..i + len].to_string()));
                i += len;
                continue;
            }
            other => return Err(format!("unexpected character {:?}", other as char)),
        }
        i += 1;
    }
    Err("no closing brace".to_string())
}

/// The string literal that `text` starts with, if it starts with `"`: what is
/// between that `"` and the next one, and the length of the literal in the
/// source. A backslash is kept as it is and does not escape the `"` after it,
/// so a caller that meets a backslash in the result must not use it as the
/// value of the literal.
pub fn quoted_contents(text: &str) -> Option<(&str, usize)> {
    let inside = text.strip_prefix('"')?;
    let end = inside.find('"')?;
    Some((&inside[..end], end + 2))
}

/// A string literal starting at `text[0] == '"'`: its value and its length in
/// the source. A backslash before the closing `"`, or anywhere after the
/// opening one when there is no closing one, is an error.
fn string_literal(text: &str) -> Result<(String, usize), String> {
    let literal = quoted_contents(text);
    let inside = literal.map_or(&text[1..], |(contents, _)| contents);
    if let Some(at) = inside.find('\\') {
        return Err(format!(
            "escape in string literal near {:?}",
            &text[..at + 2]
        ));
    }
    let (contents, len) = literal.ok_or("unterminated string literal")?;
    Ok((contents.to_string(), len))
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The text without comments: a block comment becomes one space, and a line
/// comment is dropped up to its newline, which is kept. String literals are
/// kept intact. Character literals are not recognized; the CLD2 files read here
/// have no `'"'`.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                // An escaped character, such as \", never ends the literal.
                out.extend(chars.next());
                continue;
            }
            in_string = c != '"';
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                for skipped in chars.by_ref() {
                    if skipped == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for skipped in chars.by_ref() {
                    if previous == '*' && skipped == '/' {
                        break;
                    }
                    previous = skipped;
                }
                out.push(' ');
            }
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// The body and the type name of every `enum { ... } Name;` in the text.
/// The type name is empty for an enum without one.
fn enum_bodies(text: &str) -> Vec<(&str, &str)> {
    let mut bodies = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find("enum") {
        let start = from + found + "enum".len();
        from = start;
        let rest = &text[start..];
        let Some(open) = rest.find('{') else { break };
        if !rest[..open].trim().is_empty() {
            continue;
        }
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let after = &rest[open + close + 1..];
        let type_name = after[..after.find(';').unwrap_or(0)].trim();
        bodies.push((&rest[open + 1..open + close], type_name));
    }
    bodies
}

fn enum_constants(body: &str) -> Result<Vec<(String, i64)>, String> {
    let mut constants = Vec::new();
    let mut next = 0i64;
    for entry in body.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let (name, value) = match entry.split_once('=') {
            Some((name, value)) => {
                let value = value.trim();
                let parsed = decimal_or_octal(value).map_err(|e| format!("{entry}: {e}"))?;
                (name.trim(), parsed)
            }
            None => (entry, next),
        };
        constants.push((name.to_string(), value));
        next = value + 1;
    }
    Ok(constants)
}

/// Adds every `static [const] Type NAME = VALUE;` that starts a line and ends on
/// it, and whose value is a known name or an integer, such as
/// `static const int kMinCorrPercent = 24;`. Indented ones (inside functions) are
/// not read.
fn add_simple_variables(text: &str, names: &mut HashMap<String, i64>) {
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("static ") else {
            continue;
        };
        let Some((declaration, value)) = rest.split_once('=') else {
            continue;
        };
        let Some(value) = value.trim().strip_suffix(';') else {
            continue;
        };
        let Some(name) = declaration.split_whitespace().last() else {
            continue;
        };
        let value = value.trim();
        let resolved = names
            .get(value)
            .copied()
            .or_else(|| decimal_or_octal(value).ok());
        if let Some(resolved) = resolved {
            names.insert(name.to_string(), resolved);
        }
    }
}

/// Adds every `#define NAME VALUE` whose value is a known name or an integer.
fn add_defines(text: &str, names: &mut HashMap<String, i64>) {
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("#define") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let (Some(name), Some(value), None) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let value = value.trim_start_matches('(').trim_end_matches(')');
        let resolved = names
            .get(value)
            .copied()
            .or_else(|| decimal_or_octal(value).ok());
        if let Some(resolved) = resolved {
            names.insert(name.to_string(), resolved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "
        typedef enum {
          ENGLISH = 0,  // en
          DANISH = 1,
          UNKNOWN_LANGUAGE = 26,
        } Language;
        typedef enum { kExitDstSpaceFull = 239, kExitIllegalStructure, kExitOK } ExitReason;
    ";

    fn symbols() -> Symbols {
        let mut symbols = Symbols::default();
        symbols.add_header(HEADER).unwrap();
        symbols
    }

    fn file(source: &str) -> CppFile {
        CppFile::parse(source, &symbols())
    }

    #[test]
    fn symbols_keep_each_named_enum_in_declaration_order() {
        let symbols = symbols();
        let language = symbols.enum_constants("Language").unwrap();
        let names: Vec<_> = language
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
            .collect();
        assert_eq!(
            names,
            [("ENGLISH", 0), ("DANISH", 1), ("UNKNOWN_LANGUAGE", 26)]
        );
    }

    #[test]
    fn enum_constants_without_a_value_count_on_from_the_previous_one() {
        let symbols = symbols();
        let exit: Vec<i64> = symbols
            .enum_constants("ExitReason")
            .unwrap()
            .iter()
            .map(|c| c.1)
            .collect();
        assert_eq!(exit, [239, 240, 241]);
    }

    #[test]
    fn enum_constants_of_an_unknown_enum_are_an_error() {
        assert_eq!(
            symbols().enum_constants("ULScript").unwrap_err(),
            "enum ULScript not found"
        );
    }

    #[test]
    fn an_enum_value_that_is_not_an_integer_is_an_error() {
        let mut symbols = Symbols::default();
        assert!(symbols.add_header("typedef enum { A = B } E;").is_err());
    }

    #[test]
    fn strip_comments_removes_line_and_block_comments() {
        let text = strip_comments("a // one\nb /* two\nthree */ c");
        assert_eq!(text, "a \nb   c");
    }

    #[test]
    fn strip_comments_keeps_comment_markers_inside_strings() {
        assert_eq!(strip_comments(r#"x = "a//b/*c*/";"#), r#"x = "a//b/*c*/";"#);
    }

    #[test]
    fn strip_comments_does_not_end_a_string_at_an_escaped_quote() {
        assert_eq!(strip_comments(r#""a\"//b" // c"#), r#""a\"//b" "#);
    }

    #[test]
    fn int_array_flattens_nested_braces_and_resolves_every_kind_of_value() {
        let file = file(
            "static const int kTable[2][3] = { {1, -2, 0x1F}, {DANISH, kLocal, (UNKNOWN_LANGUAGE)} };\n#define kLocal 7",
        );
        assert_eq!(file.int_array("kTable").unwrap(), [1, -2, 31, 1, 7, 26]);
    }

    #[test]
    fn int_array_skips_names_that_only_share_a_prefix_or_a_suffix() {
        let file = file(
            "static const int kTableInd[] = {9};\nstatic const int xkTable[] = {8};\nint n = kTable[0];\nstatic const int kTable[] = {5};",
        );
        assert_eq!(file.int_array("kTable").unwrap(), [5]);
    }

    #[test]
    fn int_array_errors_name_the_table_and_the_problem() {
        let cases = [
            ("int kT[] = {\"s\"};", "kT: unexpected string literal"),
            ("int kT[] = {1 + 2};", "kT: unexpected character '+'"),
            ("int kT[] = {NOPE};", "kT: unknown name NOPE"),
            ("int kT[] = {1, 2", "kT: no closing brace"),
            ("int kOther[] = {1};", "kT: definition not found"),
        ];
        for (source, error) in cases {
            assert_eq!(file(source).int_array("kT").unwrap_err(), error, "{source}");
        }
    }

    #[test]
    fn a_definition_at_the_very_start_of_the_file_is_found() {
        assert_eq!(file("kT[] = {0X1f};").int_array("kT").unwrap(), [31]);
    }

    #[test]
    fn string_array_reads_string_literals_in_order() {
        let file =
            file("const char* const kCodes[] = { \"en\", \"da\", // comment\n \"zh-Hant\" };");
        assert_eq!(
            file.string_array("kCodes").unwrap(),
            ["en", "da", "zh-Hant"]
        );
    }

    #[test]
    fn string_array_errors_name_the_table_and_the_problem() {
        let cases = [
            (
                "const char* kS[] = {\"en\", ENGLISH};",
                "kS: unexpected ENGLISH",
            ),
            (
                "const char* kS[] = {\"a\\\"b\"};",
                "kS: escape in string literal near \"\\\"a\\\\\"",
            ),
            (
                "const char* kS[] = {\"en",
                "kS: unterminated string literal",
            ),
            (
                "const char* kS[] = {\"en\\x",
                "kS: escape in string literal near \"\\\"en\\\\\"",
            ),
            (
                "const char* kOther[] = {\"en\"};",
                "kS: definition not found",
            ),
        ];
        for (source, error) in cases {
            assert_eq!(
                file(source).string_array("kS").unwrap_err(),
                error,
                "{source}"
            );
        }
    }

    #[test]
    fn quoted_contents_ends_at_the_next_quote_and_keeps_backslashes() {
        assert_eq!(quoted_contents("\"ab\" rest"), Some(("ab", 4)));
        assert_eq!(quoted_contents("\"a\\\"b\""), Some(("a\\", 4)));
        assert_eq!(quoted_contents("\"\\xC0\""), Some(("\\xC0", 6)));
        assert_eq!(quoted_contents("x\"ab\""), None);
        assert_eq!(quoted_contents("\"ab"), None);
    }

    #[test]
    fn scalar_multiplies_its_factors_and_resolves_names() {
        let file = file("static const uint32 kSize = 256 * kWays;\n#define kWays 4");
        assert_eq!(file.scalar("kSize").unwrap(), 1024);
    }

    #[test]
    fn scalar_errors_name_the_scalar() {
        let cases = [
            (
                "static const int kSize = 4 * kNope;",
                "kSize: unknown name kNope",
            ),
            (
                "static const int kOther = 4;",
                "kSize: definition not found",
            ),
        ];
        for (source, error) in cases {
            assert_eq!(file(source).scalar("kSize").unwrap_err(), error, "{source}");
        }
    }

    #[test]
    fn integers_that_do_not_parse_are_an_error() {
        assert_eq!(
            file("int kT[] = {0xZZ};").int_array("kT").unwrap_err(),
            "kT: 0xZZ: invalid digit found in string"
        );
        assert_eq!(
            file("int kT[] = {12ab};").int_array("kT").unwrap_err(),
            "kT: 12ab: invalid digit found in string"
        );
    }

    // cppreference, Integer literal (https://en.cppreference.com/w/cpp/language/integer_literal):
    // "octal-literal is the digit zero (`0`) followed by zero or more octal
    // digits", and "There are no negative integer literals": `-010` is the
    // unary minus on the octal 010.
    #[test]
    fn integers_that_start_with_0_are_octal_as_in_cpp() {
        let source = "typedef enum { kE = 010, kF = -010 } E;\n#define kD 010\n#define kG -010\n\
            static const int kS = 010;\nstatic const int kP = +010;\n\
            int kT[] = {010, 0, 00, -010, kD, kG, kS, kP, kE, kF};";
        let mut symbols = Symbols::default();
        symbols.add_header(source).unwrap();
        let file = CppFile::parse(source, &symbols);
        let expected = [8, 0, 0, -8, 8, -8, 8, 8, 8, -8];
        assert_eq!(file.int_array("kT").unwrap(), expected);
        assert_eq!(file.choice_array("kT").unwrap(), expected);
        let file = CppFile::parse("static const uint32 kSize = 010 * 2;", &symbols);
        assert_eq!(file.scalar("kSize").unwrap(), 16);
    }

    // The octal digits of the cppreference grammar above are 0 to 7.
    #[test]
    fn an_octal_integer_with_an_8_or_a_9_is_an_error() {
        assert_eq!(
            file("int kT[] = {08};").int_array("kT").unwrap_err(),
            "kT: 08: invalid digit found in string"
        );
        let mut symbols = Symbols::default();
        assert_eq!(
            symbols
                .add_header("typedef enum { kE = 09 } E;")
                .unwrap_err(),
            "kE = 09: invalid digit found in string"
        );
        let file =
            file("#define kD 08\nstatic const int kS = 09;\nint kT[] = {kD};\nint kU[] = {kS};");
        assert_eq!(file.int_array("kT").unwrap_err(), "kT: unknown name kD");
        assert_eq!(file.int_array("kU").unwrap_err(), "kU: unknown name kS");
    }

    #[test]
    fn a_definition_needs_an_equals_sign_and_for_arrays_a_brace() {
        let source = "int kT[4];\nconst int kT = 5;\nint kT[] = {6};";
        assert_eq!(file(source).int_array("kT").unwrap(), [6]);
        assert_eq!(
            file("int kT[2 = {1};").int_array("kT").unwrap_err(),
            "kT: definition not found"
        );
    }

    #[test]
    fn symbols_name_the_header_whose_enum_is_wrong() {
        let headers = [("good.h", HEADER), ("bad.h", "typedef enum { A = B } E;")];
        let error = Symbols::from_headers(headers).err().unwrap();
        assert_eq!(error, "bad.h: A = B: invalid digit found in string");
    }

    #[test]
    fn enums_without_a_type_name_or_with_a_tag_are_read_or_skipped() {
        let mut symbols = Symbols::default();
        symbols
            .add_header("enum { kA = 3, kB }; typedef enum Tag { kC = 9 } Tagged; renumber { kD };")
            .unwrap();
        let untyped: Vec<i64> = symbols
            .enum_constants("")
            .unwrap()
            .iter()
            .map(|c| c.1)
            .collect();
        assert_eq!(untyped, [3, 4]);
        assert!(symbols.enum_constants("Tagged").is_err());
    }

    #[test]
    fn an_enum_cut_short_ends_the_reading_of_its_header() {
        let cases = [
            (
                "typedef enum { kA = 1 } First; enum Forward;",
                &["First"][..],
            ),
            ("typedef enum { kA = 1 } First; enum { kB = 2", &["First"]),
            // Without a `;` after the `}`, the enum is read with an empty type name.
            (
                "typedef enum { kA = 1 } First; enum { kB = 2 }",
                &["", "First"],
            ),
        ];
        for (header, expected) in cases {
            let mut symbols = Symbols::default();
            symbols.add_header(header).unwrap();
            let mut read: Vec<&str> = symbols.enums.keys().map(String::as_str).collect();
            read.sort();
            assert_eq!(read, expected, "{header}");
        }
    }

    #[test]
    fn defines_resolve_names_and_parenthesized_integers_and_skip_the_rest() {
        let source = "#define kA (12)\n#define kB kA\n#define kC 1.5\n#define kD\n\
            #define kH 1 + 2\nstatic int kE;\nstatic = 3;\nstatic const int kF = kA;\n\
            static const int kG =\n  3;\n  static const int kI = 4;\n\
            int kT[] = {kA, kB, kF};";
        let file = file(source);
        assert_eq!(file.int_array("kT").unwrap(), [12, 12, 12]);
        for name in ["kC", "kD", "kE", "kG", "kH", "kI"] {
            assert!(!file.names.contains_key(name), "{name}");
        }
    }

    #[test]
    fn strip_comments_drops_an_unterminated_block_comment_to_the_end() {
        assert_eq!(strip_comments("a /* b\nc"), "a  ");
    }

    #[test]
    fn strip_comments_keeps_a_slash_that_starts_no_comment() {
        assert_eq!(strip_comments("x = a / b;"), "x = a / b;");
    }

    #[test]
    fn scalar_without_a_semicolon_is_an_error() {
        assert_eq!(
            file("static const int kSize = 4")
                .scalar("kSize")
                .unwrap_err(),
            "kSize: no ';'"
        );
    }

    #[test]
    fn choice_array_picks_each_branch_by_its_condition() {
        let source = "static const int kMin = 24;\nstatic Language Unknown = UNKNOWN_LANGUAGE;\n\
            static const Language kAlt[] = {\n  (28 >= kMin) ? DANISH : UNKNOWN_LANGUAGE,  // ENGLISH\n\
              ( 0 >= kMin) ? Unknown : ENGLISH,\n  ENGLISH,\n};";
        assert_eq!(file(source).choice_array("kAlt").unwrap(), [1, 0, 0]);
    }

    #[test]
    fn choice_array_errors_name_the_table_and_the_entry() {
        let cases = [
            (
                "int kA[] = {(1 > 0) ? 1 : 2};",
                "kA: (1 > 0) ? 1 : 2: no '>='",
            ),
            ("int kA[] = {(1 >= 0) ? 1};", "kA: (1 >= 0) ? 1: no ':'"),
            ("int kA[] = {1, 2", "kA: no closing brace"),
            ("int kB[] = {1};", "kA: definition not found"),
            ("int kA[] = {(kL >= 0) ? 1 : 2};", "kA: unknown name kL"),
            ("int kA[] = {(0 >= kR) ? 1 : 2};", "kA: unknown name kR"),
            ("int kA[] = {(1 >= 0) ? kX : 2};", "kA: unknown name kX"),
            ("int kA[] = {(0 >= 1) ? 1 : kY};", "kA: unknown name kY"),
        ];
        for (source, error) in cases {
            assert_eq!(
                file(source).choice_array("kA").unwrap_err(),
                error,
                "{source}"
            );
        }
    }

    #[test]
    fn static_variables_that_are_not_integers_or_names_are_not_resolved() {
        let file = file("static const double kRatio = 1.5;\nint kT[] = {kRatio};");
        assert_eq!(file.int_array("kT").unwrap_err(), "kT: unknown name kRatio");
    }
}
