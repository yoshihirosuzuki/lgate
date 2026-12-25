//! The text to judge: a text with the quotes and the parts that are not
//! prose (code, URLs, paths, identifiers) taken out.
//!
//! Code blocks and quotes are found line by line, following CommonMark
//! 0.31.2 as far as a reply needs it: fenced code blocks (4.5), indented
//! code blocks (4.4) and block quotes (5.1), each also inside list items
//! (5.2), and the thematic breaks (4.1) and headings (4.2, 4.3) that end a
//! paragraph. Code spans (6.1) are found within each paragraph or heading.
//! A quote is made of lines starting with `>`, in list
//! items too, so a lazy continuation line after one (5.1) is prose. Raw
//! HTML (4.6, 6.6) and link reference definitions (4.7) are read as prose.
//! An identifier like `foo` or `HTTP` cannot be told from an English word,
//! and is kept.

pub(crate) fn text_to_judge(text: &str) -> String {
    let mut blocks = Blocks::default();
    let mut paragraphs: Vec<String> = Vec::new();
    for line in text.lines() {
        match (blocks.read(line), paragraphs.last_mut()) {
            (Line::NotProse, _) => {}
            (Line::SameParagraph, Some(paragraph)) => {
                paragraph.push('\n');
                paragraph.push_str(line);
            }
            _ => paragraphs.push(line.to_owned()),
        }
    }
    let prose: Vec<String> = paragraphs.iter().map(|p| without_code_spans(p)).collect();
    without_non_prose_words(&prose.join("\n"))
}

/// What a line is, for the text to judge.
enum Line {
    /// Blank, only list markers, in a code block or a quote, a thematic
    /// break, or a setext heading underline.
    NotProse,
    /// Prose that starts a paragraph, or a heading.
    NewParagraph,
    /// Prose that goes on with the paragraph of the line before.
    SameParagraph,
}

/// What the lines read so far leave open, which decides what the next line
/// is.
#[derive(Default)]
struct Blocks {
    /// The column where the content of each open list item starts,
    /// innermost last.
    list_items: Vec<usize>,
    fence: Option<Fence>,
    /// Whether the line before is in a paragraph, which the next line may
    /// go on with (CommonMark 0.31.2, 4.8).
    in_paragraph: bool,
}

impl Blocks {
    fn read(&mut self, line: &str) -> Line {
        let (column, rest) = indentation(0, line);
        if self.in_fence(column, rest) {
            return Line::NotProse;
        }
        if rest.is_empty() {
            self.in_paragraph = false;
            return Line::NotProse;
        }
        let matched = self
            .list_items
            .iter()
            .take_while(|&&item| item <= column)
            .count();
        let base = matched.checked_sub(1).map_or(0, |i| self.list_items[i]);
        let all_matched = matched == self.list_items.len();
        // A line indented by four or more columns goes on with a paragraph,
        // and starts an indented code block only outside one (4.4). A line
        // that starts no other block goes on with a paragraph even if it is
        // left of the list items the paragraph is in (a lazy continuation
        // line, 5.2), which then stay open.
        let continues = column >= base + 4 || (!all_matched && !starts_block(rest));
        if self.in_paragraph && continues {
            return Line::SameParagraph;
        }
        self.list_items.truncate(matched);
        if column >= base + 4 {
            return Line::NotProse;
        }
        self.start_block(column, rest, all_matched)
    }

    /// Whether a line whose text starts at `column` with `rest` is in the
    /// open fenced code block, closing the block at its closing fence. A line
    /// that is not blank and starts left of the content of the list item
    /// the block is in ends the item, and the block with it (CommonMark
    /// 0.31.2, 4.5 and 5.2), and is not in the block.
    fn in_fence(&mut self, column: usize, rest: &str) -> bool {
        let Some(fence) = self.fence else {
            return false;
        };
        if !rest.is_empty() && column < fence.column {
            self.fence = None;
            return false;
        }
        if fence.is_closed_by(column, rest) {
            self.fence = None;
        }
        true
    }

    /// What a line whose text starts at `column` with `rest` is, after
    /// opening the list items, the fence or the quote it starts.
    /// `all_matched` tells whether the line is in every list item left open,
    /// so that, after a paragraph line, it would otherwise go on with the
    /// paragraph.
    fn start_block(&mut self, column: usize, rest: &str, all_matched: bool) -> Line {
        let interrupts = std::mem::take(&mut self.in_paragraph) && all_matched;
        if interrupts && is_setext_underline(rest) {
            return Line::NotProse;
        }
        let items = self.list_items.len();
        let content = self.open_list_items(column, rest, interrupts);
        if content.is_empty() {
            return Line::NotProse;
        }
        match BlockStart::of(content, self.content_column()) {
            Some(BlockStart::Quote | BlockStart::ThematicBreak) => Line::NotProse,
            Some(BlockStart::Fence(fence)) => {
                self.fence = Some(fence);
                Line::NotProse
            }
            Some(BlockStart::Heading) => Line::NewParagraph,
            None => {
                self.in_paragraph = true;
                if interrupts && self.list_items.len() == items {
                    Line::SameParagraph
                } else {
                    Line::NewParagraph
                }
            }
        }
    }

    /// Opens a list item for each list marker that `rest`, starting at
    /// `column`, starts with, and gives the text after them. A thematic
    /// break is not a list item, and when the line would otherwise go on
    /// with a paragraph (`interrupts`), only a marker that may interrupt a
    /// paragraph opens one (CommonMark 0.31.2, 5.2).
    fn open_list_items<'l>(
        &mut self,
        mut column: usize,
        mut rest: &'l str,
        mut interrupts: bool,
    ) -> &'l str {
        while let Some(marker) = list_marker(column, rest) {
            if is_thematic_break(rest) || (interrupts && !marker.interrupts_paragraph) {
                break;
            }
            self.list_items.push(marker.content_column);
            column = marker.content_column;
            rest = marker.content;
            interrupts = false;
        }
        rest
    }

    fn content_column(&self) -> usize {
        self.list_items.last().copied().unwrap_or(0)
    }
}

/// Whether `text`, at the start of a line, starts a block other than a
/// paragraph, and so is not a lazy continuation line.
fn starts_block(text: &str) -> bool {
    BlockStart::of(text, 0).is_some() || list_marker(0, text).is_some()
}

/// A block, other than a paragraph and a list item, that the text of a line
/// starts. List items are opened before it (`Blocks::open_list_items`),
/// since the text after their markers may start one of these too.
enum BlockStart {
    /// A block quote (CommonMark 0.31.2, 5.1), which is a quote of the
    /// text to judge.
    Quote,
    ThematicBreak,
    /// An ATX heading.
    Heading,
    Fence(Fence),
}

impl BlockStart {
    /// The block `text` starts, if any. `column` is where the content of the
    /// list item that `text` is in starts (0 outside lists), which a fence
    /// keeps to tell which lines are in it.
    fn of(text: &str, column: usize) -> Option<BlockStart> {
        if text.starts_with('>') {
            Some(BlockStart::Quote)
        } else if is_thematic_break(text) {
            Some(BlockStart::ThematicBreak)
        } else if is_heading(text) {
            Some(BlockStart::Heading)
        } else {
            Fence::opened_by(text, column).map(BlockStart::Fence)
        }
    }
}

/// The column where the text after the spaces and tabs at the start of
/// `text` starts, when `text` starts at `start`, and that text. A tab goes
/// on to the next multiple of four (CommonMark 0.31.2, 2.2).
fn indentation(start: usize, text: &str) -> (usize, &str) {
    let mut column = start;
    for (at, c) in text.char_indices() {
        match c {
            ' ' => column += 1,
            '\t' => column += 4 - column % 4,
            _ => return (column, &text[at..]),
        }
    }
    (column, "")
}

/// A list marker at the start of a line's text (CommonMark 0.31.2, 5.2).
struct ListMarker<'l> {
    /// The column where the content of the list item starts.
    content_column: usize,
    /// The text of the line in the list item. It is empty when the item
    /// starts with a blank line, or with an indented code block (five or
    /// more columns after the marker).
    content: &'l str,
    /// Whether the item may interrupt a paragraph: it does not start with a
    /// blank line, and if it is ordered, its start number is 1.
    interrupts_paragraph: bool,
}

/// The list marker `text`, starting at `column`, starts with: `-`, `+` or
/// `*`, or one to nine digits and `.` or `)`, followed by a space, a tab or
/// the end of the line.
fn list_marker(column: usize, text: &str) -> Option<ListMarker<'_>> {
    let (len, starts_with_one) = list_marker_len(text)?;
    let marker_end = column + len;
    let (content_column, content) = indentation(marker_end, &text[len..]);
    let blank = content.is_empty();
    if content_column == marker_end && !blank {
        return None;
    }
    let interrupts_paragraph = !blank && starts_with_one;
    if blank || content_column - marker_end > 4 {
        return Some(ListMarker {
            content_column: marker_end + 1,
            content: "",
            interrupts_paragraph,
        });
    }
    Some(ListMarker {
        content_column,
        content,
        interrupts_paragraph,
    })
}

/// The length of the list marker `text` starts with, and whether its start
/// number is 1, which a bullet counts as.
fn list_marker_len(text: &str) -> Option<(usize, bool)> {
    let bytes = text.as_bytes();
    if matches!(bytes.first(), Some(b'-' | b'+' | b'*')) {
        return Some((1, true));
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    let ordered = (1..=9).contains(&digits) && matches!(bytes.get(digits), Some(b'.' | b')'));
    ordered.then(|| (digits + 1, text[..digits].trim_start_matches('0') == "1"))
}

/// Whether `text` is a thematic break: three or more of one of `-`, `_` and
/// `*`, with only spaces or tabs between and after them (CommonMark 0.31.2,
/// 4.1).
fn is_thematic_break(text: &str) -> bool {
    let Some(mark) = text.chars().next().filter(|c| matches!(c, '-' | '_' | '*')) else {
        return false;
    };
    text.chars().all(|c| c == mark || c == ' ' || c == '\t')
        && text.chars().filter(|&c| c == mark).count() >= 3
}

/// Whether `text` is a setext heading underline: `=` or `-` characters, and
/// then only spaces or tabs (CommonMark 0.31.2, 4.3).
fn is_setext_underline(text: &str) -> bool {
    let Some(mark) = text.chars().next().filter(|c| matches!(c, '=' | '-')) else {
        return false;
    };
    text.trim_start_matches(mark)
        .chars()
        .all(|c| c == ' ' || c == '\t')
}

/// Whether `text` is an ATX heading: one to six `#`, and then a space, a tab
/// or the end of the line (CommonMark 0.31.2, 4.2).
fn is_heading(text: &str) -> bool {
    let hashes = text.len() - text.trim_start_matches('#').len();
    (1..=6).contains(&hashes)
        && text[hashes..]
            .chars()
            .next()
            .is_none_or(|c| c == ' ' || c == '\t')
}

/// The fence that opened a code block, and the column where the content of
/// the list item it is in starts (0 outside lists).
#[derive(Clone, Copy)]
struct Fence {
    mark: char,
    len: usize,
    column: usize,
}

impl Fence {
    /// The fence `text` opens, if it opens one: three or more backticks or
    /// tildes, and for backticks no backtick after them (CommonMark 0.31.2,
    /// 4.5).
    fn opened_by(text: &str, column: usize) -> Option<Fence> {
        let mark = text.chars().next().filter(|&c| c == '`' || c == '~')?;
        let len = text.len() - text.trim_start_matches(mark).len();
        let info = &text[len..];
        (len >= 3 && !(mark == '`' && info.contains('`'))).then_some(Fence { mark, len, column })
    }

    /// Whether a line whose text starts at `column` with `rest` closes the
    /// code block: indented by at most three columns more than the list
    /// item's content, a fence of the same character at least as long, and
    /// nothing after it but spaces or tabs (CommonMark 0.31.2, 4.5).
    fn is_closed_by(self, column: usize, rest: &str) -> bool {
        let after = rest.trim_start_matches(self.mark);
        column <= self.column + 3 && rest.len() - after.len() >= self.len && after.trim().is_empty()
    }
}

/// `text` with each code span replaced by a space: a string of backticks up
/// to the next string of exactly as many (CommonMark 0.31.2, 6.1). A string
/// of backticks with no such match is kept, and so is a backtick escaped by
/// a backslash (2.4).
fn without_code_spans(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find('`') {
        let start = from + found;
        if is_escaped(text, start) {
            from = start + 1;
            continue;
        }
        let after = start + backtick_count(&text[start..]);
        let ticks = after - start;
        match closing_backticks(&text[after..], ticks) {
            Some(end) => {
                out.push_str(&text[copied..start]);
                out.push(' ');
                copied = after + end + ticks;
                from = copied;
            }
            None => from = after,
        }
    }
    out.push_str(&text[copied..]);
    out
}

fn is_escaped(text: &str, at: usize) -> bool {
    text[..at].bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

fn backtick_count(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

/// Where in `text` the first string of exactly `ticks` backticks starts.
fn closing_backticks(text: &str, ticks: usize) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = text[from..].find('`') {
        let start = from + found;
        let count = backtick_count(&text[start..]);
        if count == ticks {
            return Some(start);
        }
        from = start + count;
    }
    None
}

/// `text` with each word that is not prose replaced by a space. A word here
/// is a run of printable ASCII characters, so that one written next to
/// Japanese, which puts no spaces between words, is found too.
fn without_non_prose_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_graphic()) {
        out.push_str(&rest[..start]);
        let from_word = &rest[start..];
        let end = from_word
            .find(|c: char| !c.is_ascii_graphic())
            .unwrap_or(from_word.len());
        let word = &from_word[..end];
        out.push_str(if is_prose_word(word) { word } else { " " });
        rest = &from_word[end..];
    }
    out.push_str(rest);
    out
}

/// Characters that, inside a word, mark code: `mod.rs`, `detect_language`,
/// `foo::bar`, `a=b`, `user@host`.
const CODE_MARKS: &str = "_.:=<>{}[]()#$@%^&*+~|;";
/// Characters that, at the start of a word, mark code: `$HOME`, `@param`,
/// `#include`, `%PATH%`.
const CODE_PREFIXES: &str = "$@#%";
/// Empty brackets, which mark a call or a type: `foo()`, `Vec[]`, `{}`.
const EMPTY_BRACKETS: [&str; 3] = ["()", "[]", "{}"];

/// Whether `word` (printable ASCII) can be prose: not a URL, a path, a
/// command line option or an identifier. A word with no letters is kept:
/// CLD2 copies only letters into the spans it scores (`cld2::scanner`).
fn is_prose_word(word: &str) -> bool {
    let core = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if !core.bytes().any(|b| b.is_ascii_alphabetic()) {
        return true;
    }
    let path_or_option = word.contains(['/', '\\']) || word.starts_with('-');
    let code_shape = word.starts_with(|c: char| CODE_PREFIXES.contains(c))
        || EMPTY_BRACKETS
            .iter()
            .any(|brackets| word.contains(brackets));
    let has_digit = core.bytes().any(|b| b.is_ascii_digit());
    let camel_case = core
        .as_bytes()
        .windows(2)
        .any(|pair| pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase());
    let code_mark = core.contains(|c: char| CODE_MARKS.contains(c));
    !(path_or_option || code_shape || has_digit || camel_case || code_mark)
}

#[cfg(test)]
mod tests {
    use super::text_to_judge;

    /// The words left, so that a test does not depend on what is put in
    /// place of the parts taken out.
    fn words(text: &str) -> Vec<String> {
        text_to_judge(text)
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn prose_is_kept() {
        assert_eq!(
            words("これは日本語です。 This is English."),
            ["これは日本語です。", "This", "is", "English."]
        );
    }

    #[test]
    fn a_fenced_code_block_is_taken_out() {
        assert_eq!(words("前\n```rust\nfn main() {}\n```\n後"), ["前", "後"]);
    }

    // CommonMark 0.31.2, 4.5: the closing fence has the same character as the
    // opening one and is at least as long.
    #[test]
    fn a_fence_is_closed_only_by_a_fence_of_its_character_as_long() {
        let text = "前\n~~~~\ncode\n~~~\nstill code\n```\nstill code\n~~~~~\n後";
        assert_eq!(words(text), ["前", "後"]);
    }

    // CommonMark 0.31.2, 4.5: a code fence is at least three backticks or
    // tildes, and the info string after a backtick fence has no backticks.
    #[test]
    fn only_three_or_more_marks_with_no_backtick_after_backticks_open_a_fence() {
        assert_eq!(words("``a`` 後"), ["後"]);
        assert_eq!(words("```a`b\n後"), ["```a`b", "後"]);
        assert_eq!(words("~~~ a`b\ncode\n~~~\n後"), ["後"]);
    }

    // CommonMark 0.31.2, 4.5: the closing fence may be followed only by
    // spaces or tabs.
    #[test]
    fn a_fence_with_text_after_it_does_not_close_a_code_block() {
        assert_eq!(words("```\ncode\n``` x\nmore\n```\n後"), ["後"]);
    }

    // CommonMark 0.31.2, 4.5: a fence left open runs to the end of the
    // document.
    #[test]
    fn a_fence_left_open_takes_out_the_rest() {
        assert_eq!(words("前\n```\ncode\nmore code"), ["前"]);
    }

    // CommonMark 0.31.2, 4.5: the closing fence is indented by at most three
    // spaces.
    #[test]
    fn a_fence_indented_by_four_spaces_does_not_close_a_code_block() {
        assert_eq!(words("```\ncode\n    ```\nstill code\n```\n後"), ["後"]);
        // In a list item, from where its content starts.
        assert_eq!(
            words("- ```\n  code\n      ```\n  still code\n  ```\n後"),
            ["後"]
        );
    }

    // CommonMark 0.31.2, 4.5: spaces after a closing fence do not count
    // toward its length.
    #[test]
    fn a_shorter_fence_with_a_space_after_it_does_not_close_a_code_block() {
        assert_eq!(words("````\ncode\n``` \nstill code\n````\n後"), ["後"]);
    }

    // CommonMark 0.31.2, 2.1: a carriage return and a line feed end a line
    // together.
    #[test]
    fn lines_that_end_with_a_carriage_return_and_a_line_feed_are_read() {
        let text =
            "前\r\n```\r\ncode\r\n```\r\n> quoted\r\n\r\n見出し\r\n---\r\n    code\r\n後\r\n";
        assert_eq!(words(text), ["前", "見出し", "後"]);
    }

    // CommonMark 0.31.2, 5.2: the content of a list item starts after its
    // marker and the spaces after it, and a fence in it is indented from
    // there.
    #[test]
    fn a_fence_in_a_list_item_is_taken_out() {
        let bullet = "- 項目\n    ```\n    English code here\n    ```\n後";
        assert_eq!(words(bullet), ["-", "項目", "後"]);
        let ordered = "1. 手順\n   ```sh\n   ls -la\n   ```\n後";
        assert_eq!(words(ordered), ["1.", "手順", "後"]);
        let nested = "- a\n  - b\n      ```\n      code\n      ```\n後";
        assert_eq!(words(nested), ["-", "a", "-", "b", "後"]);
        let blank_line_in_it = "- ```\n  a\n\n  b\n  ```\n後";
        assert_eq!(words(blank_line_in_it), ["後"]);
        let two_markers = "- - ```\n    code\n    ```\n後";
        assert_eq!(words(two_markers), ["後"]);
    }

    // CommonMark 0.31.2, 5.2: the content of a list item starts at the
    // column of its marker plus the width of the marker and the spaces.
    #[test]
    fn the_content_of_a_list_item_starts_after_its_own_marker() {
        let text = " - 項目\n       ```\n       code\n       ```\n後";
        assert_eq!(words(text), ["-", "項目", "後"]);
    }

    // CommonMark 0.31.2, 5.2 and 2.2: a tab after a list marker goes on to
    // the next multiple of four columns.
    #[test]
    fn a_tab_after_a_list_marker_is_read_as_spaces() {
        assert_eq!(words("-\t> quoted English\n後"), ["後"]);
        assert_eq!(words("-\t```\n\tcode\n\t```\n後"), ["後"]);
        assert_eq!(
            words("1.\t手順\n\t```\n\tcode\n\t```\n後"),
            ["1.", "手順", "後"]
        );
    }

    // CommonMark 0.31.2, 4.5 and 5.2: a fenced code block cannot go on lazily,
    // so a line left of the list item's content ends the item and the block
    // in it.
    #[test]
    fn a_fence_in_a_list_item_ends_with_the_item() {
        assert_eq!(words("- ```\n  code\n日本語の本文"), ["日本語の本文"]);
        let nested = "- a\n  - ```\n    code\n  後";
        assert_eq!(words(nested), ["-", "a", "後"]);
        // The fence at column 0 is outside the item, and opens a new block.
        assert_eq!(
            words("- ```\n  code\n```\n日本語の本文"),
            Vec::<String>::new()
        );
    }

    // CommonMark 0.31.2, 5.2: a list marker is `-`, `+`, `*`, or one to nine
    // digits and `.` or `)`, followed by at least one space. With five or
    // more spaces, the content starts one space after the marker with an
    // indented code block (rule 2).
    #[test]
    fn list_markers_are_those_of_commonmark() {
        let closing_paren = "1) 手順\n   ```\n   code\n   ```\n後";
        assert_eq!(words(closing_paren), ["1)", "手順", "後"]);
        let ten_digits = "1234567890. 本文\n\n            code\n後";
        assert_eq!(words(ten_digits), ["1234567890.", "本文", "後"]);
        assert_eq!(words("-項目\n\n    code\n後"), ["-項目", "後"]);
        assert_eq!(words("-      code here\n後"), ["後"]);
        assert_eq!(words("- \n後"), ["後"]);
    }

    // CommonMark 0.31.2, 5.2: the content of a list item starts one to four
    // spaces after its marker (rule 1), or one space after it when the item
    // starts with an indented code block (rule 2) or a blank line (rule 3). A
    // line in the item is then code only from four columns further (4.4).
    #[test]
    fn the_column_of_the_content_of_a_list_item_tells_prose_from_code() {
        assert_eq!(words("-    項目\n後"), ["-", "項目", "後"]);
        assert_eq!(words("1.      code here\n後"), ["後"]);
        assert_eq!(
            words("- 項目\n\n     続き\n\n      code"),
            ["-", "項目", "続き"]
        );
        assert_eq!(words("-\n     本文\n\n      code"), ["本文"]);
        assert_eq!(
            words("-\t項目\n\n    続き\n\n        code"),
            ["-", "項目", "続き"]
        );
    }

    // CommonMark 0.31.2, 5.2: a list item that interrupts a paragraph does not
    // start with a blank line, and if ordered, starts with 1. A following
    // item of the same list is not an interruption.
    #[test]
    fn only_some_list_items_interrupt_a_paragraph() {
        assert_eq!(words("本文\n2. 続き\n\n    code"), ["本文", "2.", "続き"]);
        assert_eq!(words("本文\n* \n    続き"), ["本文", "*", "続き"]);
        let starting_with_one = "本文\n1. 項目\n\n    中身";
        assert_eq!(words(starting_with_one), ["本文", "1.", "項目", "中身"]);
        let siblings = "1. a\n2. b\n\n   中身\n\n       code";
        assert_eq!(words(siblings), ["1.", "a", "2.", "b", "中身"]);
    }

    // CommonMark 0.31.2, 5.2: a paragraph in a list item goes on lazily on a
    // line left of the item's content, and the item stays open.
    #[test]
    fn a_lazy_continuation_line_keeps_the_list_item_open() {
        let text = "- 項目\n続き\n  ```\n  code\n後";
        assert_eq!(words(text), ["-", "項目", "続き", "後"]);
    }

    // CommonMark 0.31.2, 5.2: a line that starts another block is not a lazy
    // continuation line.
    #[test]
    fn a_line_starting_another_block_is_not_lazy() {
        assert_eq!(words("- 項目\n> quoted English\n後"), ["-", "項目", "後"]);
        let heading = "- 項目\n# 見出し\n    code";
        assert_eq!(words(heading), ["-", "項目", "#", "見出し"]);
        assert_eq!(words("- 項目\n---\n    code"), ["-", "項目"]);
        let fence = "- 項目\n```\nEnglish code\n```\n後";
        assert_eq!(words(fence), ["-", "項目", "後"]);
    }

    #[test]
    fn a_fence_on_the_line_of_a_list_marker_is_taken_out() {
        assert_eq!(words("1. ```sh\n   ls -la\n   ```\n後"), ["後"]);
    }

    // CommonMark 0.31.2, 4.4: an indented code block is indented by four or
    // more spaces, or by a tab (2.2), and cannot interrupt a paragraph.
    #[test]
    fn an_indented_code_block_is_taken_out() {
        let text = "説明\n\n    let english = code;\n\n    more code\n後";
        assert_eq!(words(text), ["説明", "後"]);
        assert_eq!(words("\tcode\n後"), ["後"]);
        assert_eq!(words("    code\n    \n    more code\n後"), ["後"]);
    }

    #[test]
    fn a_line_indented_by_four_spaces_after_prose_goes_on_with_it() {
        assert_eq!(words("本文\n    続き"), ["本文", "続き"]);
    }

    // CommonMark 0.31.2, 4.1 to 4.3: thematic breaks and headings are not
    // paragraphs, so an indented line after one starts an indented code
    // block. A thematic break is not a list item.
    #[test]
    fn thematic_breaks_and_headings_end_a_paragraph() {
        assert_eq!(words("本文\n---\n    code\n後"), ["本文", "後"]);
        assert_eq!(words("見出し\n===\n    code\n後"), ["見出し", "後"]);
        assert_eq!(words("本文\n* * *\n    code"), ["本文"]);
        assert_eq!(words("- * * *\n後"), ["後"]);
        assert_eq!(words("# 見出し\n    code\n後"), ["#", "見出し", "後"]);
        assert_eq!(words("本文\n#\t見出し\n    code"), ["本文", "#", "見出し"]);
        assert_eq!(words("本文\n*\t*\t*\n    code"), ["本文"]);
        assert_eq!(words("見出し\n=== \t\n    code"), ["見出し"]);
    }

    // CommonMark 0.31.2, 4.1 to 4.3: a thematic break has only its marks,
    // spaces and tabs, a setext heading underline has only spaces or tabs
    // after its marks, and an ATX heading has one to six `#` and then a space,
    // a tab or the end of the line. A line that only looks like one goes on
    // with the paragraph, and so does an indented line after it.
    #[test]
    fn lines_that_only_look_like_breaks_or_headings_are_prose() {
        assert_eq!(
            words("- 速い - 軽い - 安い"),
            ["-", "速い", "-", "軽い", "-", "安い"]
        );
        assert_eq!(
            words("本文\n== 比較\n    続き"),
            ["本文", "==", "比較", "続き"]
        );
        assert_eq!(words("本文\n#番号\n    続き"), ["本文", "#番号", "続き"]);
        assert_eq!(
            words("本文\n####### 七つ\n    続き"),
            ["本文", "#######", "七つ", "続き"]
        );
    }

    // CommonMark 0.31.2, 5.2: lines indented to the content of a list item
    // belong to the item.
    #[test]
    fn an_indented_line_in_a_list_item_is_kept() {
        let text = "- 項目\n\n  続きの段落\n\n    入れ子の段落\n\n後";
        assert_eq!(
            words(text),
            ["-", "項目", "続きの段落", "入れ子の段落", "後"]
        );
    }

    #[test]
    fn a_line_left_of_a_list_item_closes_it() {
        let text = "- 項目\n\n本文\n\n    code\n後";
        assert_eq!(words(text), ["-", "項目", "本文", "後"]);
    }

    #[test]
    fn quoted_lines_are_taken_out() {
        assert_eq!(words("> quoted English\n本文\n   > also quoted"), ["本文"]);
    }

    #[test]
    fn a_quote_in_a_list_item_is_taken_out() {
        assert_eq!(
            words("- 項目\n    > quoted English\n- > also quoted\n後"),
            ["-", "項目", "後"]
        );
        let after_an_inner_item = "- 項目\n    - 内側\n  > quoted English\n後";
        assert_eq!(words(after_an_inner_item), ["-", "項目", "-", "内側", "後"]);
    }

    #[test]
    fn inline_code_is_taken_out() {
        assert_eq!(
            words("関数 `detect_language` と ``a ` b`` を呼ぶ"),
            ["関数", "と", "を呼ぶ"]
        );
    }

    // CommonMark 0.31.2, 6.1: a backtick string with no closing string of
    // the same length is literal.
    #[test]
    fn a_backtick_with_no_match_is_kept() {
        assert_eq!(words("it's a ` mark"), ["it's", "a", "`", "mark"]);
    }

    // CommonMark 0.31.2, 2.4: an escaped backtick does not start a code span.
    // A backtick right after it does, as in commonmark.js (`parseBackslash`
    // and `parseBackticks` in `lib/inlines.js`).
    #[test]
    fn an_escaped_backtick_is_kept() {
        assert_eq!(words("\\`前 `code` 後"), ["\\`前", "後"]);
        assert_eq!(words("\\``a` 後"), ["\\`", "後"]);
    }

    // CommonMark 0.31.2, 6.1: a code span is inline content, which goes on
    // across lines within a paragraph but not into another block.
    #[test]
    fn a_code_span_stays_in_its_paragraph() {
        assert_eq!(words("前 `a\nb` 後"), ["前", "後"]);
        assert_eq!(
            words("`未完\n\nEnglish prose\n\n末尾`"),
            ["`未完", "English", "prose", "末尾`"]
        );
        assert_eq!(words("`前\n# 見出し`\n後"), ["`前", "#", "見出し`", "後"]);
        assert_eq!(words("- `a\n- b`"), ["-", "`a", "-", "b`"]);
    }

    #[test]
    fn urls_paths_and_identifiers_are_taken_out() {
        for word in [
            "https://example.com/a?b=1",
            "src/cld2/mod.rs",
            "~/bin",
            r"C:\Users",
            "detect_language",
            "detectLanguage",
            "mod.rs",
            "utf8",
            "--hook",
            "foo::bar",
            "a=b",
            "foo()",
            "$HOME",
            "@param",
            "#include",
            "%PATH%",
            "foo[]",
            "foo{}",
        ] {
            assert_eq!(words(&format!("前 {word} 後")), ["前", "後"], "{word}");
        }
        for mark in "_.:=<>{}[]()#$@%^&*+~|;".chars() {
            let word = format!("a{mark}b");
            assert_eq!(words(&format!("前 {word} 後")), ["前", "後"], "{word}");
        }
    }

    #[test]
    fn emphasized_words_are_kept() {
        assert_eq!(
            words("**important** and *new*, not ~~old~~"),
            ["**important**", "and", "*new*,", "not", "~~old~~"]
        );
    }

    #[test]
    fn an_identifier_next_to_japanese_is_taken_out() {
        assert_eq!(words("mod.rsを直す"), ["を直す"]);
    }

    #[test]
    fn words_and_numbers_with_punctuation_are_kept() {
        assert_eq!(
            words("Rust (1.100) isn't well-known, JSON! (see #35)"),
            [
                "Rust",
                "(1.100)",
                "isn't",
                "well-known,",
                "JSON!",
                "(see",
                "#35)"
            ]
        );
    }

    #[test]
    fn a_word_made_only_of_letters_is_kept_even_if_it_names_code() {
        assert_eq!(words("前 foo HTTP 後"), ["前", "foo", "HTTP", "後"]);
    }
}
