//! Reads the arguments of the command into what to do (issue #40): run as a
//! Stop hook with `--lang`, tell the language of a text with `detect`, or
//! print the help with `--help`.

use std::ffi::OsString;

use super::Failure;
use super::language_name::find_language;

const DETECT: &str = "detect";
const LANG: &str = "--lang";

/// What the arguments ask the command to do.
#[derive(Debug, PartialEq)]
pub(super) enum Command {
    /// Print the help to stdout.
    Help,
    /// Tell the language of the text: these words joined with spaces, or the
    /// standard input when there are none.
    Detect(Vec<String>),
    /// Run as a Stop hook that lets through a reply in one of these
    /// languages (names lgate gives languages, at least one, each once).
    Hook(Vec<&'static str>),
}

/// Reads `args` (without the program name). `stdin_is_terminal` tells
/// whether the standard input is a terminal: the hook then has no input to
/// wait for, and the help is printed instead, as the Command Line Interface
/// Guidelines (https://clig.dev/, Help) ask.
pub(super) fn parse(args: &[OsString], stdin_is_terminal: bool) -> Result<Command, Failure> {
    let args = args
        .iter()
        .map(|arg| arg.to_str().ok_or(Failure::ArgsNotUtf8))
        .collect::<Result<Vec<_>, _>>()?;
    match args.as_slice() {
        [DETECT, words @ ..] => parse_detect(words),
        _ if args.iter().any(|arg| is_help(arg)) => Ok(Command::Help),
        _ => parse_hook(&args, stdin_is_terminal),
    }
}

fn is_help(arg: &str) -> bool {
    arg == "--help" || arg == "-h"
}

/// The words after `detect` are the text. Before `--`, a word starting with
/// `-` is an option: the help, or else a mistake. After `--`, every word is
/// text, so a text can start with `-`.
fn parse_detect(words: &[&str]) -> Result<Command, Failure> {
    let (before, after) = match words.iter().position(|word| *word == "--") {
        Some(end) => (&words[..end], &words[end + 1..]),
        None => (words, &[][..]),
    };
    if before.iter().any(|word| is_help(word)) {
        return Ok(Command::Help);
    }
    if let Some(option) = before.iter().find(|word| word.starts_with('-')) {
        return Err(Failure::UnknownArgument((*option).to_owned()));
    }
    Ok(Command::Detect(
        before
            .iter()
            .chain(after)
            .map(|word| (*word).to_owned())
            .collect(),
    ))
}

fn parse_hook(args: &[&str], stdin_is_terminal: bool) -> Result<Command, Failure> {
    let mut languages = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let name = if *arg == LANG {
            *args.next().ok_or(Failure::NoLanguageAfterLang)?
        } else if let Some(name) = arg.strip_prefix("--lang=") {
            name
        } else {
            return Err(Failure::UnknownArgument((*arg).to_owned()));
        };
        let language =
            find_language(name).ok_or_else(|| Failure::UnknownLanguage(name.to_owned()))?;
        if !languages.contains(&language) {
            languages.push(language);
        }
    }
    if stdin_is_terminal {
        return Err(Failure::StdinIsTerminal);
    }
    if languages.is_empty() {
        return Err(Failure::NoLang);
    }
    Ok(Command::Hook(languages))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{Command, parse};
    use crate::cli::Failure;

    fn parsed(args: &[&str]) -> Result<Command, Failure> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        parse(&args, false)
    }

    #[test]
    fn lang_gives_the_languages_to_check_by_name_or_english_name() {
        assert_eq!(
            parsed(&["--lang", "ja", "--lang=English", "--lang", "JA"]).unwrap(),
            Command::Hook(vec!["ja", "en"])
        );
    }

    #[test]
    fn detect_takes_the_words_after_it_as_the_text() {
        assert_eq!(
            parsed(&["detect", "a", "b"]).unwrap(),
            Command::Detect(vec!["a".into(), "b".into()])
        );
        assert_eq!(parsed(&["detect"]).unwrap(), Command::Detect(vec![]));
        assert_eq!(
            parsed(&["detect", "--", "-x", "--lang"]).unwrap(),
            Command::Detect(vec!["-x".into(), "--lang".into()])
        );
        assert_eq!(
            parsed(&["detect", "a", "--", "-x", "--"]).unwrap(),
            Command::Detect(vec!["a".into(), "-x".into(), "--".into()])
        );
        assert_eq!(
            parsed(&["detect", "--", "--help", "-h"]).unwrap(),
            Command::Detect(vec!["--help".into(), "-h".into()])
        );
    }

    #[test]
    fn help_is_asked_with_help_or_h_anywhere_but_in_the_text() {
        for args in [
            &["--help"][..],
            &["-h"],
            &["--lang", "ja", "-h"],
            &["detect", "--help"],
            &["detect", "a", "-h", "--", "b"],
        ] {
            assert_eq!(parsed(args).unwrap(), Command::Help, "{args:?}");
        }
    }

    #[test]
    fn mistaken_arguments_are_failures() {
        for args in [
            &[][..],
            &["--lang"],
            &["--lang", "und"],
            &["--lang", "jp"],
            &["--hook"],
            &["これは日本語です。"],
            &["detect", "--lang", "ja"],
            &["detect", "a", "-"],
        ] {
            assert!(parsed(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn the_hook_with_a_terminal_for_its_input_is_a_failure() {
        let args = vec![OsString::from("--lang"), OsString::from("ja")];
        assert!(matches!(parse(&args, true), Err(Failure::StdinIsTerminal)));
        assert!(matches!(parse(&[], true), Err(Failure::StdinIsTerminal)));
    }
}
