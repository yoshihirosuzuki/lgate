//! The command: runs as a Claude Code Stop hook that blocks a reply not in
//! one of the languages given with `--lang`, or, with `detect`, tells the
//! language of a text. Its tests, with those of its submodules and of
//! `tests/cli.rs`, check the forms, outputs and exit codes.

mod args;
mod debug;
mod english_names;
mod language_name;
mod reason;

use std::ffi::OsString;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Instant;

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use crate::cld2::detect_language;
use crate::text::text_to_judge;
use args::Command;
use language_name::{UNDETERMINED, language_names, primary_language_subtag};
use reason::block_reason;

const NAME_AND_VERSION: &str = concat!("lgate ", env!("CARGO_PKG_VERSION"));

const ABOUT: &str =
    "Claude Code の応答を、指定した言語に保つ Stop フック。文章の言語を調べることもできる。";

const USAGE: &str = "\
使い方:
  lgate --lang <言語> [--lang <言語> ...] [--debug <ファイル>]
      Claude Code の Stop フックとして動く。フックの入力を標準入力で受け、
      応答の言語を判定でき、それが指定したどの言語でもないときにブロックする。
      --debug を付けると、判定の結果をファイルに書き足し、エラーの理由と
      判定しなかった理由を Claude Code の画面に出す。
  lgate detect [文章 ...]
      文章 (引数を空白でつないだもの。引数が無ければ標準入力) の言語コードを出力する。
      判定できないときは und を出力する。
  lgate --help
      この使い方と、--lang に指定できる言語を出力する。
  lgate --version
      lgate のバージョンを出力する。";

/// Runs the command with `args` (without the program name) and gives its
/// exit code: 0 when it answers, and 1 when it cannot (the arguments are
/// mistaken, its input cannot be read, or its output cannot be written). In
/// debug mode, an input that cannot be read is an answer too, given on the
/// screen of Claude Code. `stdin_is_terminal` tells whether the standard
/// input is a terminal.
///
/// It never exits with 2, with which a Stop hook blocks: when the hook
/// cannot judge a reply, the reply goes through.
pub fn run(
    args: &[OsString],
    stdin_is_terminal: bool,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    let result = args::parse(args, stdin_is_terminal).and_then(|command| match command {
        Command::Usage => print_usage(stdout),
        Command::Help => print_help(stdout),
        Command::Version => print_version(stdout),
        Command::Detect(words) if words.is_empty() => {
            read_text(stdin).and_then(|text| print_language(&text, stdout))
        }
        Command::Detect(words) => print_language(&words.join(" "), stdout),
        Command::Hook {
            languages,
            debug_log,
        } => run_hook(&languages, debug_log.as_deref(), stdin, stdout),
    });
    match result {
        Ok(()) => 0,
        Err(failure) => {
            // When stderr cannot be written either, the exit code is all
            // that is left to tell.
            let _ = writeln!(stderr, "lgate: {failure}");
            if failure.is_misuse() {
                let _ = writeln!(stderr, "\n{USAGE}");
            }
            1
        }
    }
}

#[derive(Debug)]
enum Failure {
    ArgsNotUtf8,
    UnknownArgument(String),
    NoLanguageAfterLang,
    UnknownLanguage(String),
    NoLang,
    NoFileAfterDebug,
    StdinIsTerminal,
    NoText,
    InputNotUtf8,
    Read(io::Error),
    HookInputNotJson(serde_json::Error),
    NotStopHookInput,
    ReplyNotString,
    Write(io::Error),
}

impl Failure {
    /// Whether the command was called the wrong way, so that the usage
    /// helps.
    fn is_misuse(&self) -> bool {
        matches!(
            self,
            Failure::UnknownArgument(_)
                | Failure::NoLanguageAfterLang
                | Failure::NoLang
                | Failure::NoFileAfterDebug
                | Failure::StdinIsTerminal
                | Failure::NoText
        )
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::UnknownArgument(arg) => write!(f, "知らない引数です: {arg}"),
            Failure::NoLanguageAfterLang => {
                write!(f, "--lang のあとに言語コードか英語名がありません")
            }
            Failure::UnknownLanguage(name) => write!(
                f,
                "知らない言語コードか英語名です: {name} (指定できる言語は lgate --help で確認できます)"
            ),
            Failure::NoLang => write!(f, "許可する言語を --lang で指定してください"),
            Failure::NoFileAfterDebug => {
                write!(f, "--debug のあとにログのファイルがありません")
            }
            Failure::StdinIsTerminal => write!(
                f,
                "フックの入力を標準入力で渡してください。文章の言語を調べるときは lgate detect を使います"
            ),
            Failure::NoText => write!(f, "言語を調べる文章を、引数か標準入力で渡してください"),
            Failure::ArgsNotUtf8 => write!(f, "引数が UTF-8 ではありません"),
            Failure::InputNotUtf8 => write!(f, "標準入力が UTF-8 ではありません"),
            Failure::Read(error) => write!(f, "標準入力を読めません: {error}"),
            Failure::HookInputNotJson(error) => {
                write!(f, "フックの入力を JSON として読めません: {error}")
            }
            Failure::NotStopHookInput => write!(
                f,
                "フックの入力に、last_assistant_message も stop_hook_active もありません"
            ),
            Failure::ReplyNotString => write!(
                f,
                "フックの入力の last_assistant_message が文字列ではありません"
            ),
            Failure::Write(error) => write!(f, "標準出力に書けません: {error}"),
        }
    }
}

fn read_input(stdin: &mut dyn Read) -> Result<Vec<u8>, Failure> {
    let mut input = Vec::new();
    stdin.read_to_end(&mut input).map_err(Failure::Read)?;
    Ok(input)
}

fn read_text(stdin: &mut dyn Read) -> Result<String, Failure> {
    String::from_utf8(read_input(stdin)?).map_err(|_| Failure::InputNotUtf8)
}

fn print_usage(stdout: &mut dyn Write) -> Result<(), Failure> {
    writeln!(stdout, "{NAME_AND_VERSION}\n{ABOUT}\n\n{USAGE}").map_err(Failure::Write)
}

/// Writes the usage and, for `--lang`, every name of a language with its
/// English names.
fn print_help(stdout: &mut dyn Write) -> Result<(), Failure> {
    let mut help = format!(
        "{ABOUT}\n\n{USAGE}\n\n言語コードと英語名 (どちらでも指定できる。大文字と小文字は区別しない):\n"
    );
    for (name, english) in language_names() {
        help.push_str(&format!("  {name:<4}{}\n", english.join(", ")));
    }
    stdout.write_all(help.as_bytes()).map_err(Failure::Write)
}

fn print_version(stdout: &mut dyn Write) -> Result<(), Failure> {
    writeln!(stdout, "{NAME_AND_VERSION}").map_err(Failure::Write)
}

fn print_language(text: &str, stdout: &mut dyn Write) -> Result<(), Failure> {
    writeln!(stdout, "{}", language_name(&text_to_judge(text))).map_err(Failure::Write)
}

/// The name of the language of `prose`, or `und` when CLD2 gives no answer or
/// one that is not a language.
fn language_name(prose: &str) -> &'static str {
    detect_language(prose).map_or(UNDETERMINED, primary_language_subtag)
}

/// Reads the input of a Stop hook and writes a block when the reply is to be
/// blocked for not being in one of `languages`.
///
/// With `debug_log`, the hook is in debug mode: it adds an entry to that file,
/// and a mistaken input or a turn it does not judge is told on the screen of
/// Claude Code, for which the hook must exit with 0. A log that cannot be
/// written is told there too, and does not change the verdict.
fn run_hook(
    languages: &[&str],
    debug_log: Option<&Path>,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
) -> Result<(), Failure> {
    let time = Timestamp::now();
    let started = Instant::now();
    let (input, verdict) = match read_hook_input(stdin) {
        Ok(input) => {
            let verdict = judge(&input, languages);
            (input, verdict)
        }
        Err(failure) => (Value::Null, Err(failure)),
    };
    let Some(log) = debug_log else {
        return write_hook_output(Some(&verdict?), languages, None, stdout);
    };
    let entry = debug::log_entry(time, started.elapsed(), &input, languages, &verdict);
    let message = debug::screen_message(&verdict, log, debug::append(log, &entry));
    write_hook_output(verdict.as_ref().ok(), languages, message, stdout)
}

fn read_hook_input(stdin: &mut dyn Read) -> Result<Value, Failure> {
    serde_json::from_slice(&read_input(stdin)?).map_err(Failure::HookInputNotJson)
}

/// What the hook decides on a turn. Only a blocked reply does not go through.
enum Verdict {
    NotJudged(NotJudged),
    /// The language of the reply cannot be told.
    Undetermined {
        judged_bytes: usize,
    },
    Allowed {
        language: &'static str,
        judged_bytes: usize,
    },
    Blocked {
        language: &'static str,
        judged_bytes: usize,
    },
}

/// Why the hook lets a turn through without judging its language.
enum NotJudged {
    /// The turn ended with no reply.
    NoReply,
    /// A stop hook has already made the turn go on (`stop_hook_active`).
    AfterStopHook,
}

impl fmt::Display for NotJudged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotJudged::NoReply => write!(
                f,
                "応答の本文がないターンです (last_assistant_message がないか null です)"
            ),
            NotJudged::AfterStopHook => write!(
                f,
                "Stop フックによって続いたターンです (stop_hook_active が true です)"
            ),
        }
    }
}

/// Judges the reply in the input of a Stop hook. Claude Code leaves
/// `last_assistant_message` out of a turn with no reply, so its absence is
/// not a failure by itself. An input without `stop_hook_active` either is
/// not taken for one of a Stop hook, and is a failure.
///
/// A reply is not judged once a stop hook has made the turn go on, so as not
/// to keep blocking on a condition that may never resolve (the Claude Code
/// hooks document, Stop input). A `stop_hook_active` that is absent or not a
/// boolean counts as `false`, so that replies are still judged should Claude
/// Code change it. A rewritten reply can then be blocked again, up to the cap
/// Claude Code puts on the continuations in a row with no tool call in
/// between.
fn judge(input: &Value, languages: &[&str]) -> Result<Verdict, Failure> {
    let stop_hook_active = input.get("stop_hook_active");
    match input.get("last_assistant_message") {
        None if stop_hook_active.is_none() => Err(Failure::NotStopHookInput),
        None | Some(Value::Null) => Ok(Verdict::NotJudged(NotJudged::NoReply)),
        Some(Value::String(_)) if stop_hook_active == Some(&Value::Bool(true)) => {
            Ok(Verdict::NotJudged(NotJudged::AfterStopHook))
        }
        Some(Value::String(reply)) => Ok(judge_reply(reply, languages)),
        Some(_) => Err(Failure::ReplyNotString),
    }
}

/// A reply is blocked only when its language is known and is none of
/// `languages`.
fn judge_reply(reply: &str, languages: &[&str]) -> Verdict {
    let text = text_to_judge(reply);
    let judged_bytes = text.len();
    match language_name(&text) {
        UNDETERMINED => Verdict::Undetermined { judged_bytes },
        language if languages.contains(&language) => Verdict::Allowed {
            language,
            judged_bytes,
        },
        language => Verdict::Blocked {
            language,
            judged_bytes,
        },
    }
}

/// Writes the JSON output of the hook: the block of a blocked reply, and
/// `message` to show to the user. Writes nothing when there is neither.
fn write_hook_output(
    verdict: Option<&Verdict>,
    languages: &[&str],
    message: Option<String>,
    stdout: &mut dyn Write,
) -> Result<(), Failure> {
    let mut output = Map::new();
    if let Some(Verdict::Blocked { language, .. }) = verdict {
        output.insert("decision".to_owned(), json!("block"));
        output.insert(
            "reason".to_owned(),
            json!(block_reason(language, languages)),
        );
    }
    if let Some(message) = message {
        output.insert("systemMessage".to_owned(), json!(message));
    }
    if output.is_empty() {
        return Ok(());
    }
    writeln!(stdout, "{}", Value::Object(output)).map_err(Failure::Write)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use serde_json::{Value, json};

    use super::{detect_language, run, text_to_judge};

    struct Outcome {
        code: u8,
        stdout: String,
        stderr: String,
    }

    fn run_with(args: Vec<OsString>, stdin: &[u8]) -> Outcome {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run(&args, false, &mut &stdin[..], &mut stdout, &mut stderr);
        Outcome {
            code,
            stdout: String::from_utf8(stdout).unwrap(),
            stderr: String::from_utf8(stderr).unwrap(),
        }
    }

    fn args(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn hook_input(stop_hook_active: bool, reply: &str) -> Vec<u8> {
        json!({
            "hook_event_name": "Stop",
            "stop_hook_active": stop_hook_active,
            "last_assistant_message": reply,
        })
        .to_string()
        .into_bytes()
    }

    const JAPANESE: &str =
        "移植した部品のレビューが終わりました。次は、コマンドとして呼び出す口を作ります。";
    const ENGLISH: &str =
        "The review of the rewritten parts is done. Next, I will write the command line interface.";

    #[test]
    fn the_language_of_the_arguments_is_printed() {
        let outcome = run_with(args(&["detect", JAPANESE]), b"");
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, "ja\n"));
        assert_eq!(outcome.stderr, "");
    }

    #[test]
    fn the_arguments_are_joined_with_spaces() {
        let words: Vec<&str> = std::iter::once("detect")
            .chain(ENGLISH.split(' '))
            .collect();
        let outcome = run_with(args(&words), b"");
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, "en\n"));
    }

    #[test]
    fn with_no_arguments_the_standard_input_is_judged() {
        let outcome = run_with(args(&["detect"]), ENGLISH.as_bytes());
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, "en\n"));
    }

    #[test]
    fn a_text_with_no_prose_gives_und() {
        for text in ["", "```\nfn main() {}\n```"] {
            let outcome = run_with(args(&["detect"]), text.as_bytes());
            assert_eq!(
                (outcome.code, outcome.stdout.as_str()),
                (0, "und\n"),
                "{text}"
            );
        }
    }

    // CLD2 names Hebrew `iw`, which the IANA registry deprecates for `he`.
    #[test]
    fn hebrew_is_named_he() {
        let outcome = run_with(
            args(&["detect", "שלום לכולם, זהו משפט קצר שנכתב בעברית."]),
            b"",
        );
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, "he\n"));
    }

    #[test]
    fn a_standard_input_that_is_not_utf8_exits_with_1() {
        let outcome = run_with(args(&["detect"]), b"abc \xff");
        assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""));
        assert_ne!(outcome.stderr, "");
    }

    #[cfg(unix)]
    #[test]
    fn an_argument_that_is_not_utf8_exits_with_1() {
        use std::os::unix::ffi::OsStringExt;
        let outcome = run_with(vec![OsString::from_vec(b"abc \xff".to_vec())], b"");
        assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""));
        assert_ne!(outcome.stderr, "");
    }

    #[test]
    fn the_hook_blocks_a_reply_not_in_japanese() {
        let outcome = run_with(args(&["--lang", "ja"]), &hook_input(false, ENGLISH));
        assert_eq!(outcome.code, 0);
        let output: Value = serde_json::from_str(&outcome.stdout).unwrap();
        assert_eq!(output["decision"], "block");
        assert!(output["reason"].as_str().unwrap().contains("en"));
        assert_eq!(outcome.stderr, "");
    }

    #[test]
    fn the_hook_lets_a_japanese_reply_through() {
        let outcome = run_with(args(&["--lang", "ja"]), &hook_input(false, JAPANESE));
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, ""));
    }

    #[test]
    fn the_hook_judges_only_the_prose_of_a_reply() {
        let reply = format!(
            "{JAPANESE}\n```text\n{}\n```\n> {ENGLISH}",
            ENGLISH.repeat(5)
        );
        let outcome = run_with(args(&["--lang", "ja"]), &hook_input(false, &reply));
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, ""));
    }

    #[test]
    fn the_hook_lets_a_reply_with_no_language_through() {
        let outcome = run_with(
            args(&["--lang", "ja"]),
            &hook_input(false, "```\nlet x = 1;\n```"),
        );
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, ""));
    }

    // For these CLD2 gives `iw` and `zh-Hant`, which are not the names to give
    // to `--lang`.
    #[test]
    fn the_hook_judges_by_the_name_lgate_gives_the_language() {
        for (language, cld2_code, reply) in [
            ("he", "iw", "שלום לכולם, זהו משפט קצר שנכתב בעברית."),
            (
                "zh",
                "zh-Hant",
                "測試已經全部通過,命令列介面已經準備好了,請確認這些變更是否正確。",
            ),
        ] {
            assert_eq!(detect_language(reply), Some(cld2_code));
            let outcome = run_with(args(&["--lang", language]), &hook_input(false, reply));
            assert_eq!((outcome.code, outcome.stdout.as_str()), (0, ""), "{reply}");
            let outcome = run_with(args(&["--lang", "ja"]), &hook_input(false, reply));
            let output: Value = serde_json::from_str(&outcome.stdout).unwrap();
            assert_eq!(output["decision"], "block", "{reply}");
            let reason = output["reason"].as_str().unwrap();
            assert!(reason.contains(&format!(": {language})")), "{reason}");
        }
    }

    // For these CLD2 gives a code that stands for a script, not a language.
    #[test]
    fn the_hook_lets_a_reply_through_when_only_its_script_is_known() {
        for reply in ["⚠️ `make test`", "᚛ᚑᚌᚐᚋ᚜"] {
            let cld2_code = detect_language(&text_to_judge(reply));
            assert!(cld2_code.unwrap().starts_with("xx-"), "{reply}");
            let outcome = run_with(args(&["--lang", "ja"]), &hook_input(false, reply));
            assert_eq!((outcome.code, outcome.stdout.as_str()), (0, ""), "{reply}");
        }
    }

    // The Claude Code hooks document, Stop input: `stop_hook_active` is true
    // when Claude Code is already continuing as a result of a stop hook.
    #[test]
    fn the_hook_lets_a_reply_through_when_a_stop_hook_made_the_turn_go_on() {
        let outcome = run_with(args(&["--lang", "ja"]), &hook_input(true, ENGLISH));
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, ""));
    }

    #[test]
    fn a_hook_input_that_is_not_json_exits_with_1() {
        for input in [
            &b"not json"[..],
            b"",
            // JSON but for the string, which is not UTF-8.
            b"{\"last_assistant_message\":\"\xff\"}",
        ] {
            let outcome = run_with(args(&["--lang", "ja"]), input);
            assert_eq!(
                (outcome.code, outcome.stdout.as_str()),
                (1, ""),
                "{input:?}"
            );
            assert_ne!(outcome.stderr, "", "{input:?}");
        }
    }

    // The usage helps with an option written the wrong way. It does not list
    // the languages, so an unknown one points to the help instead.
    #[test]
    fn mistaken_options_exit_with_1_and_the_usage() {
        for (mistaken, with_usage) in [
            (&["--lang"][..], true),
            (&["--lang", "ja", "--debug"], true),
            (&["--unknown"], true),
            (&["detect", "--unknown"], true),
            (&["--lang", "jp"], false),
        ] {
            let outcome = run_with(args(mistaken), &hook_input(false, ENGLISH));
            assert_eq!(
                (outcome.code, outcome.stdout.as_str()),
                (1, ""),
                "{mistaken:?}"
            );
            assert_eq!(
                outcome.stderr.contains("lgate --lang <"),
                with_usage,
                "{mistaken:?}"
            );
        }
    }

    // Claude Code 2.1.356 leaves `last_assistant_message` out when the turn
    // ends with a structured output alone (`claude -p --json-schema`).
    #[test]
    fn the_hook_lets_a_turn_with_no_reply_through() {
        for active in [json!(false), json!(true), json!("true"), Value::Null] {
            for input in [
                json!({ "stop_hook_active": active }),
                json!({ "stop_hook_active": active, "last_assistant_message": null }),
            ] {
                let outcome = run_with(args(&["--lang", "ja"]), input.to_string().as_bytes());
                assert_eq!(
                    (
                        outcome.code,
                        outcome.stdout.as_str(),
                        outcome.stderr.as_str()
                    ),
                    (0, "", ""),
                    "{input}"
                );
            }
        }
    }

    #[test]
    fn the_hook_lets_a_null_reply_through_without_stop_hook_active() {
        let input = json!({ "last_assistant_message": null }).to_string();
        let outcome = run_with(args(&["--lang", "ja"]), input.as_bytes());
        assert_eq!(
            (
                outcome.code,
                outcome.stdout.as_str(),
                outcome.stderr.as_str()
            ),
            (0, "", "")
        );
    }

    #[test]
    fn a_hook_input_with_neither_key_exits_with_1() {
        for input in [json!({}), json!({ "hook_event_name": "Stop" })] {
            let outcome = run_with(args(&["--lang", "ja"]), input.to_string().as_bytes());
            assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""), "{input}");
            assert_ne!(outcome.stderr, "", "{input}");
        }
    }

    // The Claude Code hooks document gives the keys `decision` and `reason`
    // for a Stop hook that blocks. Their order and the compact form are the
    // output as it is now, which is kept as it is. The text is the one for
    // `--lang ja` alone.
    #[test]
    fn the_hook_writes_its_block_as_one_line_of_json() {
        let outcome = run_with(args(&["--lang", "ja"]), &hook_input(false, ENGLISH));
        assert_eq!(
            outcome.stdout,
            "{\"decision\":\"block\",\"reason\":\"応答が日本語ではありませんでした (判定した言語: en)。\
             日本語で書き直してください。英語のまま残す部分は、コードブロックに入れると判定に含まれません。\"}\n"
        );
    }

    #[test]
    fn a_hook_input_that_is_not_an_object_exits_with_1() {
        for input in ["[]", "1", "\"text\"", "null"] {
            let outcome = run_with(args(&["--lang", "ja"]), input.as_bytes());
            assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""), "{input}");
            assert_ne!(outcome.stderr, "");
        }
    }

    /// A standard input, output or error that fails on every read or write.
    struct Broken;

    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("broken"))
        }
    }

    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("broken"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_standard_input_that_cannot_be_read_exits_with_1() {
        let mut stderr = Vec::new();
        let code = run(
            &args(&["detect"]),
            false,
            &mut Broken,
            &mut Vec::new(),
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert_ne!(stderr, b"");
    }

    #[test]
    fn a_standard_output_that_cannot_be_written_exits_with_1() {
        let mut stderr = Vec::new();
        let code = run(
            &args(&["detect", ENGLISH]),
            false,
            &mut &b""[..],
            &mut Broken,
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert_ne!(stderr, b"");
    }

    #[test]
    fn help_exits_with_1_when_it_cannot_be_written() {
        let mut stderr = Vec::new();
        let code = run(
            &args(&["--help"]),
            false,
            &mut &b""[..],
            &mut Broken,
            &mut stderr,
        );
        assert_eq!(code, 1);
        let stderr = String::from_utf8(stderr).unwrap();
        assert!(stderr.starts_with("lgate: ") && !stderr.contains("lgate --lang"));
    }

    #[test]
    fn version_exits_with_1_when_it_cannot_be_written() {
        let mut stderr = Vec::new();
        let code = run(
            &args(&["--version"]),
            false,
            &mut &b""[..],
            &mut Broken,
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert_ne!(stderr, b"");
    }

    #[test]
    fn the_hook_exits_with_1_when_its_input_cannot_be_read() {
        let mut stderr = Vec::new();
        let code = run(
            &args(&["--lang", "ja"]),
            false,
            &mut Broken,
            &mut Vec::new(),
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert_ne!(stderr, b"");
    }

    #[test]
    fn the_hook_exits_with_1_when_its_block_cannot_be_written() {
        let mut stderr = Vec::new();
        let input = hook_input(false, ENGLISH);
        let code = run(
            &args(&["--lang", "ja"]),
            false,
            &mut &input[..],
            &mut Broken,
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert_ne!(stderr, b"");
    }

    /// Arguments for the debug mode with a log that can never be written, for
    /// its parent is a file, so that the test leaves no file.
    fn debug_args() -> Vec<OsString> {
        let log = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml/lgate.jsonl");
        args(&["--lang", "ja", "--debug", log])
    }

    #[test]
    fn in_debug_mode_an_input_that_cannot_be_read_is_told_on_the_screen() {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run(&debug_args(), false, &mut Broken, &mut stdout, &mut stderr);
        assert_eq!((code, stderr.as_slice()), (0, &b""[..]));
        let output: Value = serde_json::from_slice(&stdout).unwrap();
        let message = output["systemMessage"].as_str().unwrap();
        assert!(
            message.contains("標準入力を読めません: broken"),
            "{message}"
        );
    }

    // The screen of Claude Code is reached through stdout.
    #[test]
    fn in_debug_mode_too_an_output_that_cannot_be_written_exits_with_1() {
        let mut stderr = Vec::new();
        let input = hook_input(false, ENGLISH);
        let code = run(
            &debug_args(),
            false,
            &mut &input[..],
            &mut Broken,
            &mut stderr,
        );
        assert_eq!(code, 1);
        let stderr = String::from_utf8(stderr).unwrap();
        assert!(stderr.contains("標準出力に書けません: broken"), "{stderr}");
    }

    // With stderr broken too, the failure can be told only by the exit code.
    #[test]
    fn a_failure_exits_with_1_even_when_stderr_cannot_be_written() {
        let code = run(
            &args(&["detect"]),
            false,
            &mut Broken,
            &mut Vec::new(),
            &mut Broken,
        );
        assert_eq!(code, 1);
        let mut stdout = Vec::new();
        let code = run(
            &args(&["--lang", "ja"]),
            false,
            &mut &b"not json"[..],
            &mut stdout,
            &mut Broken,
        );
        assert_eq!((code, stdout.as_slice()), (1, &b""[..]));
        let code = run(
            &args(&["detect", ENGLISH]),
            false,
            &mut &b""[..],
            &mut Broken,
            &mut Broken,
        );
        assert_eq!(code, 1);
    }

    // Should Claude Code change `stop_hook_active`, replies are still judged.
    // The Claude Code hooks document (Stop input) gives a cap on the
    // continuations in a row, counted anew each time Claude calls a tool.
    #[test]
    fn the_hook_judges_a_reply_without_a_boolean_stop_hook_active() {
        for active in [None, Some(json!("true")), Some(json!(1)), Some(Value::Null)] {
            for (reply, blocked) in [(ENGLISH, true), (JAPANESE, false)] {
                let mut input = json!({ "last_assistant_message": reply });
                if let Some(active) = &active {
                    input["stop_hook_active"] = active.clone();
                }
                let outcome = run_with(args(&["--lang", "ja"]), input.to_string().as_bytes());
                assert_eq!((outcome.code, outcome.stderr.as_str()), (0, ""), "{input}");
                assert_eq!(
                    outcome.stdout.contains("\"decision\":\"block\""),
                    blocked,
                    "{input}"
                );
                assert_eq!(outcome.stdout.is_empty(), !blocked, "{input}");
            }
        }
    }

    #[test]
    fn a_reply_that_is_neither_a_string_nor_null_exits_with_1() {
        for message in [json!(1), json!(true), json!([ENGLISH]), json!({})] {
            for active in [None, Some(json!(false)), Some(json!(true)), Some(json!(1))] {
                let mut input = json!({ "last_assistant_message": message });
                if let Some(active) = active {
                    input["stop_hook_active"] = active;
                }
                let outcome = run_with(args(&["--lang", "ja"]), input.to_string().as_bytes());
                assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""), "{input}");
                assert_ne!(outcome.stderr, "", "{input}");
            }
        }
    }

    #[test]
    fn the_hook_lets_through_a_reply_in_any_language_given() {
        let outcome = run_with(
            args(&["--lang", "ja", "--lang", "English"]),
            &hook_input(false, ENGLISH),
        );
        assert_eq!((outcome.code, outcome.stdout.as_str()), (0, ""));
    }

    // With no Japanese to check, the reason is in English.
    #[test]
    fn the_hook_blocks_a_japanese_reply_when_japanese_is_not_given() {
        let outcome = run_with(args(&["--lang", "en"]), &hook_input(false, JAPANESE));
        assert_eq!(outcome.code, 0);
        let output: Value = serde_json::from_str(&outcome.stdout).unwrap();
        assert_eq!(output["decision"], "block");
        assert_eq!(
            output["reason"],
            "The reply was not in en (detected: ja). Rewrite it in en. \
             Any part you keep in another language is left out of the check if you put it in a code block."
        );
    }

    #[test]
    fn the_hook_without_lang_exits_with_1_and_the_usage() {
        let outcome = run_with(args(&[]), &hook_input(false, ENGLISH));
        assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""));
        assert!(outcome.stderr.contains("lgate --lang"));
    }

    #[test]
    fn an_unknown_language_exits_with_1() {
        let outcome = run_with(args(&["--lang", "jp"]), &hook_input(false, ENGLISH));
        assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""));
        assert!(outcome.stderr.contains("jp"));
    }

    // The Command Line Interface Guidelines (https://clig.dev/, Help): a
    // command that expects a pipe and finds a terminal shows the help.
    #[test]
    fn the_hook_with_a_terminal_for_its_input_exits_with_1_and_the_usage() {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run(
            &args(&["--lang", "ja"]),
            true,
            &mut &b""[..],
            &mut stdout,
            &mut stderr,
        );
        assert_eq!((code, stdout.as_slice()), (1, &b""[..]));
        assert!(String::from_utf8(stderr).unwrap().contains("lgate --lang"));
    }

    // `Broken` fails when it is read: the command must not wait for an input.
    #[test]
    fn detect_with_no_text_in_a_terminal_exits_with_1_and_the_usage() {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run(
            &args(&["detect"]),
            true,
            &mut Broken,
            &mut stdout,
            &mut stderr,
        );
        assert_eq!((code, stdout.as_slice()), (1, &b""[..]));
        assert!(String::from_utf8(stderr).unwrap().contains("lgate detect"));
    }

    // The same guidelines: a command that needs arguments and is run with
    // none shows a concise help.
    #[test]
    fn no_arguments_in_a_terminal_print_the_version_and_the_usage_and_exit_with_0() {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run(&args(&[]), true, &mut &b""[..], &mut stdout, &mut stderr);
        assert_eq!((code, stderr.as_slice()), (0, &b""[..]));
        let stdout = String::from_utf8(stdout).unwrap();
        assert!(stdout.starts_with(&format!("lgate {}\n", env!("CARGO_PKG_VERSION"))));
        assert!(stdout.contains("lgate --lang") && stdout.contains("lgate --help"));
        // The languages are only in the help.
        assert!(!stdout.contains("Japanese"));
    }

    #[test]
    fn no_arguments_in_a_terminal_exit_with_1_when_the_usage_cannot_be_written() {
        let mut stderr = Vec::new();
        let code = run(&args(&[]), true, &mut &b""[..], &mut Broken, &mut stderr);
        assert_eq!(code, 1);
        assert_ne!(stderr, b"");
    }

    #[test]
    fn help_prints_the_usage_and_every_language_and_exits_with_0() {
        let outcome = run_with(args(&["--help"]), b"");
        assert_eq!(outcome.code, 0);
        assert!(outcome.stdout.contains("lgate detect"));
        assert!(outcome.stdout.contains("  ja  Japanese\n"));
        assert!(outcome.stdout.contains("  es  Spanish, Castilian\n"));
        assert_eq!(outcome.stderr, "");
    }

    // In a terminal too, where the hook would exit with 1.
    #[test]
    fn version_prints_the_name_and_the_version_of_the_package_and_exits_with_0() {
        for option in ["--version", "-V"] {
            let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
            let code = run(
                &args(&[option]),
                true,
                &mut &b""[..],
                &mut stdout,
                &mut stderr,
            );
            assert_eq!(code, 0, "{option}");
            assert_eq!(
                String::from_utf8(stdout).unwrap(),
                format!("lgate {}\n", env!("CARGO_PKG_VERSION")),
                "{option}"
            );
            assert_eq!(stderr, b"", "{option}");
        }
    }

    #[test]
    fn the_old_forms_exit_with_1() {
        for old in [&["--hook"][..], &[JAPANESE]] {
            let outcome = run_with(args(old), &hook_input(false, ENGLISH));
            assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""), "{old:?}");
        }
    }

    #[test]
    fn the_hook_with_a_text_exits_with_1() {
        let outcome = run_with(
            args(&["--lang", "ja", ENGLISH]),
            &hook_input(false, ENGLISH),
        );
        assert_eq!((outcome.code, outcome.stdout.as_str()), (1, ""));
        assert_ne!(outcome.stderr, "");
    }
}
