//! Reads the arguments of the command into what to do: run as a
//! Stop hook with `--lang`, tell the language of a text with `detect`, or
//! print the help with `--help` or the version with `--version`.

use std::ffi::OsString;

use super::Failure;
use super::language_name::find_language;

const DETECT: &str = "detect";
const LANG: &str = "--lang";

/// What the arguments ask the command to do.
#[derive(Debug, PartialEq)]
pub(super) enum Command {
    /// Print the version and the usage to stdout.
    Usage,
    /// Print the help, which is the usage and the languages, to stdout.
    Help,
    /// Print the version to stdout.
    Version,
    /// Tell the language of the text: these words joined with spaces, or the
    /// standard input when there are none.
    Detect(Vec<String>),
    /// Run as a Stop hook that lets through a reply in one of these
    /// languages (names lgate gives languages, at least one, each once).
    Hook(Vec<&'static str>),
}

/// Reads `args` (without the program name). `stdin_is_terminal` tells
/// whether the standard input is a terminal: nothing is piped in then, and
/// waiting for an input would look like a hang. With no arguments, a person
/// is trying the command out, and gets the usage; the hook, and `detect`
/// without a text, are failures. This follows the Command Line Interface
/// Guidelines (https://clig.dev/, Help). No arguments and no terminal is a
/// hook set up without `--lang`, which is a failure too.
pub(super) fn parse(args: &[OsString], stdin_is_terminal: bool) -> Result<Command, Failure> {
    let args = args
        .iter()
        .map(|arg| arg.to_str().ok_or(Failure::ArgsNotUtf8))
        .collect::<Result<Vec<_>, _>>()?;
    match args.as_slice() {
        [] if stdin_is_terminal => Ok(Command::Usage),
        [DETECT, words @ ..] => parse_detect(words, stdin_is_terminal),
        _ if args.iter().any(|arg| is_help(arg)) => Ok(Command::Help),
        _ if args.iter().any(|arg| is_version(arg)) => Ok(Command::Version),
        _ => parse_hook(&args, stdin_is_terminal),
    }
}

fn is_help(arg: &str) -> bool {
    arg == "--help" || arg == "-h"
}

fn is_version(arg: &str) -> bool {
    arg == "--version" || arg == "-V"
}

/// The words after `detect` are the text. Before `--`, a word starting with
/// `-` is an option: the help, or else a mistake. After `--`, every word is
/// text, so a text can start with `-`.
fn parse_detect(words: &[&str], stdin_is_terminal: bool) -> Result<Command, Failure> {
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
    let text: Vec<String> = before
        .iter()
        .chain(after)
        .map(|word| (*word).to_owned())
        .collect();
    if text.is_empty() && stdin_is_terminal {
        return Err(Failure::NoText);
    }
    Ok(Command::Detect(text))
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
    fn version_is_asked_with_version_or_v_anywhere_but_after_detect() {
        for args in [
            &["--version"][..],
            &["-V"],
            &["--lang", "ja", "--version"],
            &["--hook", "-V"],
        ] {
            assert_eq!(parsed(args).unwrap(), Command::Version, "{args:?}");
        }
        assert_eq!(
            parsed(&["detect", "--", "--version", "-V"]).unwrap(),
            Command::Detect(vec!["--version".into(), "-V".into()])
        );
    }

    #[test]
    fn help_goes_before_version() {
        for args in [["--version", "--help"], ["-h", "-V"]] {
            assert_eq!(parsed(&args).unwrap(), Command::Help, "{args:?}");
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
            &["detect", "--version"],
            &["detect", "-V"],
            &["-v"],
        ] {
            assert!(parsed(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn the_hook_with_a_terminal_for_its_input_is_a_failure() {
        let args = vec![OsString::from("--lang"), OsString::from("ja")];
        assert!(matches!(parse(&args, true), Err(Failure::StdinIsTerminal)));
    }

    #[test]
    fn detect_in_a_terminal_needs_a_text_in_the_arguments() {
        let parsed = |args: &[&str]| {
            let args: Vec<OsString> = args.iter().map(OsString::from).collect();
            parse(&args, true)
        };
        assert!(matches!(parsed(&["detect"]), Err(Failure::NoText)));
        assert!(matches!(parsed(&["detect", "--"]), Err(Failure::NoText)));
        assert_eq!(
            parsed(&["detect", "a"]).unwrap(),
            Command::Detect(vec!["a".into()])
        );
        assert_eq!(parsed(&["detect", "-h"]).unwrap(), Command::Help);
    }

    #[test]
    fn no_arguments_give_the_usage_in_a_terminal_and_are_a_failure_elsewhere() {
        assert_eq!(parse(&[], true).unwrap(), Command::Usage);
        assert!(matches!(parse(&[], false), Err(Failure::NoLang)));
    }
}
