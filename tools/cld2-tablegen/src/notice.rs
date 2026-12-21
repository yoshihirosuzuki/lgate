//! Reads the notices at the head of a CLD2 file: the copyright and author
//! lines, and the Apache-2.0 license paragraph. Apache-2.0 section 4(c) asks a
//! file converted from CLD2 to keep them.

/// The first 20 lines of a CLD2 file. In every file the converter reads, the
/// copyright line, the author line and the license paragraph are among them.
fn head(text: &str) -> impl Iterator<Item = &str> {
    text.lines().take(20)
}

fn is_notice(line: &str) -> bool {
    line.contains("Copyright") || line.contains("Author:")
}

/// The copyright and author lines in the head of a CLD2 file, in order, each
/// without its leading `//` and its surrounding spaces.
pub fn notices(text: &str) -> impl Iterator<Item = &str> {
    head(text)
        .filter(|line| is_notice(line))
        .map(|line| line.trim_start_matches('/').trim())
}

/// The Apache-2.0 paragraph in the head of a CLD2 file, each line without its
/// leading `//`.
pub fn license_paragraph(text: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> = head(text).collect();
    let first = lines
        .iter()
        .position(|line| line.contains("Licensed under the Apache License"))?;
    let last = lines
        .iter()
        .position(|line| line.contains("limitations under the License."))?;
    if last < first {
        return None;
    }
    let paragraph = lines[first..=last].iter();
    Some(
        paragraph
            .map(|line| line.trim_start_matches('/').to_string())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_the_copyright_and_author_lines_within_twenty_lines() {
        let text = format!(
            "// Copyright 2013 Google Inc. All Rights Reserved.\n//\n\
             //   Author: someone  \n{}// Copyright 2099 Someone Else.\n",
            "//\n".repeat(17)
        );
        let notices: Vec<&str> = notices(&text).collect();
        assert_eq!(
            notices,
            [
                "Copyright 2013 Google Inc. All Rights Reserved.",
                "Author: someone"
            ]
        );
    }

    #[test]
    fn license_paragraph_needs_both_ends_in_order_within_twenty_lines() {
        let start = "// Licensed under the Apache License";
        let end = "// limitations under the License.";
        let cases = [
            "// Copyright 2013 Google Inc.\nint x;".to_string(),
            format!("{start}\n// more"),
            format!("// more\n{end}"),
            format!("{end}\n{start}"),
            format!("{}{start}\n{end}", "//\n".repeat(19)),
        ];
        for text in cases {
            assert_eq!(license_paragraph(&text), None, "{text}");
        }
        let at_the_limit = format!("{}{start}\n{end}", "//\n".repeat(18));
        assert_eq!(
            license_paragraph(&at_the_limit).unwrap(),
            [
                " Licensed under the Apache License",
                " limitations under the License."
            ]
        );
    }
}
