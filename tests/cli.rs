//! Runs the built command as a process: its output, its exit code and the log
//! of its debug mode.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

fn run(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lgate"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn the_command_prints_the_language_of_its_arguments() {
    let output = run(&["detect", "これは日本語で書いた短い文章です。"], "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "ja\n");
}

#[test]
fn the_hook_blocks_an_english_reply_and_exits_with_0() {
    let input = r#"{"hook_event_name":"Stop","stop_hook_active":false,"last_assistant_message":"The tests pass now, and the command line interface is ready."}"#;
    let output = run(&["--lang", "ja"], input);
    assert_eq!(output.status.code(), Some(0));
    let block: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(block["decision"], "block");
    assert!(block["reason"].is_string());
}

#[test]
fn an_input_that_cannot_be_read_exits_with_1() {
    let output = run(&["--lang", "ja"], "not json");
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
}

const ENGLISH: &str = "The tests pass now, and the command line interface is ready.";
const JAPANESE: &str = "テストがすべて通り、コマンドとして使えるようになりました。";

/// A path for the log of one test, with no file there.
fn new_log(name: &str) -> PathBuf {
    let log = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.jsonl"));
    let _ = fs::remove_file(&log);
    log
}

/// Runs the hook for Japanese in debug mode, checks that it exits with 0 and
/// writes nothing to stderr, and gives its stdout.
fn run_debug(log: &Path, stdin: &str) -> String {
    let output = run(&["--lang", "ja", "--debug", log.to_str().unwrap()], stdin);
    assert_eq!(output.status.code(), Some(0), "{stdin}");
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "", "{stdin}");
    String::from_utf8(output.stdout).unwrap()
}

fn entries(log: &Path) -> Vec<Value> {
    fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The one entry of the log of a run with `stdin`, and the stdout of the run.
fn entry_of_a_run(name: &str, stdin: &str) -> (Value, String) {
    let log = new_log(name);
    let stdout = run_debug(&log, stdin);
    let mut entries = entries(&log);
    assert_eq!(entries.len(), 1, "{stdin}");
    (entries.remove(0), stdout)
}

fn system_message(stdout: &str) -> String {
    let output: Value = serde_json::from_str(stdout).unwrap();
    assert_eq!(output.as_object().unwrap().len(), 1, "{stdout}");
    output["systemMessage"].as_str().unwrap().to_owned()
}

#[test]
fn the_log_tells_a_blocked_reply_without_its_text() {
    let input = json!({
        "session_id": "session-1",
        "prompt_id": "prompt-1",
        "transcript_path": "/path/kept/out",
        "stop_hook_active": false,
        "last_assistant_message": ENGLISH,
    })
    .to_string();
    let log = new_log("blocked");
    let stdout = run_debug(&log, &input);
    // The block is the one given without the debug mode.
    assert_eq!(
        stdout.as_bytes(),
        run(&["--lang", "ja"], &input).stdout.as_slice()
    );
    let text = fs::read_to_string(&log).unwrap();
    assert!(!text.contains("tests pass") && !text.contains("/path/kept/out"));
    let entry = &entries(&log)[0];
    assert_eq!(entry["result"], "blocked");
    assert_eq!(entry["reason"], Value::Null);
    assert_eq!(entry["detected"], "en");
    assert_eq!(entry["allowed"], json!(["ja"]));
    assert_eq!(entry["judged_bytes"], ENGLISH.len());
    assert_eq!(entry["session_id"], "session-1");
    assert_eq!(entry["prompt_id"], "prompt-1");
    assert_eq!(entry["version"], env!("CARGO_PKG_VERSION"));
    assert!(entry["elapsed_ms"].as_f64().unwrap() >= 0.0);
    assert_eq!(
        entry["input_keys"],
        json!([
            "last_assistant_message",
            "prompt_id",
            "session_id",
            "stop_hook_active",
            "transcript_path"
        ])
    );
    // RFC 3339 in UTC, as in 2018-02-14T00:28:07.000Z.
    let time = entry["time"].as_str().unwrap();
    assert!(time.len() == 24 && &time[10..11] == "T" && time.ends_with('Z'));
    assert_eq!(entry.as_object().unwrap().len(), 11);
}

#[test]
fn the_log_tells_a_reply_let_through_and_the_screen_tells_nothing() {
    let input = json!({ "stop_hook_active": false, "last_assistant_message": JAPANESE });
    let (entry, stdout) = entry_of_a_run("allowed", &input.to_string());
    assert_eq!(stdout, "");
    assert_eq!(entry["result"], "allowed");
    assert_eq!(entry["detected"], "ja");
    assert_eq!(entry["session_id"], Value::Null);
}

#[test]
fn only_the_log_tells_a_reply_whose_language_is_undetermined() {
    for (name, reply) in [
        ("no-prose", "```\nlet x;\n```"),
        ("only-the-script-known", "⚠️ `make test`"),
    ] {
        let input = json!({ "stop_hook_active": false, "last_assistant_message": reply });
        let (entry, stdout) = entry_of_a_run(name, &input.to_string());
        assert_eq!(stdout, "", "{reply}");
        assert_eq!(entry["result"], "undetermined", "{reply}");
        assert_eq!(entry["detected"], "und", "{reply}");
        assert!(entry["judged_bytes"].is_u64(), "{reply}");
    }
}

#[test]
fn the_log_and_the_screen_tell_why_a_reply_is_not_judged() {
    for (name, input, key) in [
        (
            "no-reply",
            json!({ "stop_hook_active": true }),
            "last_assistant_message",
        ),
        (
            "after-stop-hook",
            json!({ "stop_hook_active": true, "last_assistant_message": ENGLISH }),
            "stop_hook_active",
        ),
    ] {
        let (entry, stdout) = entry_of_a_run(name, &input.to_string());
        let reason = entry["reason"].as_str().unwrap();
        assert!(reason.contains(key), "{reason}");
        assert!(system_message(&stdout).contains(reason), "{stdout}");
        assert_eq!(entry["result"], "not_judged");
        assert_eq!(entry["detected"], Value::Null);
        assert_eq!(entry["judged_bytes"], Value::Null);
    }
}

#[test]
fn the_log_and_the_screen_tell_a_mistaken_input() {
    for (name, input, keys) in [
        ("not-json", "not json", Value::Null),
        ("not-an-object", "[]", Value::Null),
        (
            "neither-key",
            r#"{"session_id":"s"}"#,
            json!(["session_id"]),
        ),
        (
            "reply-not-string",
            r#"{"last_assistant_message":1,"session_id":2}"#,
            json!(["last_assistant_message", "session_id"]),
        ),
    ] {
        let (entry, stdout) = entry_of_a_run(name, input);
        let reason = entry["reason"].as_str().unwrap();
        assert!(system_message(&stdout).contains(reason), "{stdout}");
        assert_eq!(entry["result"], "error", "{input}");
        assert_eq!(entry["input_keys"], keys, "{input}");
        assert_eq!(entry["detected"], Value::Null, "{input}");
    }
    // An ID that is not a string is not one, and its value stays out.
    let (entry, _) = entry_of_a_run("id-not-string", r#"{"session_id":["x"]}"#);
    assert_eq!(entry["session_id"], Value::Null);
}

#[test]
fn a_log_that_cannot_be_written_is_told_and_does_not_change_the_judgment() {
    // Its parent is a file, so it can never be written.
    let log = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml/lgate.jsonl");
    let input = json!({ "stop_hook_active": false, "last_assistant_message": JAPANESE });
    let message = system_message(&run_debug(&log, &input.to_string()));
    assert!(message.contains(log.to_str().unwrap()), "{message}");

    let input = json!({ "stop_hook_active": false, "last_assistant_message": ENGLISH });
    let output: Value = serde_json::from_str(&run_debug(&log, &input.to_string())).unwrap();
    assert_eq!(output["decision"], "block");
    assert!(output["reason"].is_string() && output["systemMessage"].is_string());

    // Both the mistaken input and the log are told.
    let message = system_message(&run_debug(&log, "not json"));
    assert!(message.contains("JSON") && message.contains(log.to_str().unwrap()));
}

#[test]
fn a_locked_log_is_told_and_does_not_change_the_judgment() {
    let input = json!({ "stop_hook_active": false, "last_assistant_message": ENGLISH }).to_string();
    let log = new_log("locked");
    let locked = File::create(&log).unwrap();
    locked.lock().unwrap();
    let stdout = std::thread::scope(|scope| {
        let hook = scope.spawn(|| run_debug(&log, &input));
        // A hook that waits for the lock gets it in the end, so that the test
        // fails rather than hangs. The limit is far longer than the hook
        // tries for, so that a slow machine does not fail the test.
        let limit = Instant::now() + Duration::from_secs(30);
        while !hook.is_finished() && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(10));
        }
        locked.unlock().unwrap();
        hook.join().unwrap()
    });
    assert_eq!(fs::read_to_string(&log).unwrap(), "");

    let mut output: Value = serde_json::from_str(&stdout).unwrap();
    let message = output.as_object_mut().unwrap().remove("systemMessage");
    let told = format!(
        "lgate: ログを書けません: {}: ほかのプロセスがファイルをロックしています",
        log.display()
    );
    assert_eq!(message, Some(json!(told)));
    // The rest is the output with a log that is not locked.
    let not_locked = run_debug(&new_log("not-locked"), &input);
    assert_eq!(output, serde_json::from_str::<Value>(&not_locked).unwrap());
    assert_eq!(output["decision"], "block");
}

#[test]
fn the_directory_of_the_log_is_not_made() {
    // A name of its own for each run, so that a directory left by a run that
    // failed does not fail the next one.
    let name = format!("no-such-directory-{}", std::process::id());
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let input = json!({ "stop_hook_active": false, "last_assistant_message": JAPANESE });
    let message = system_message(&run_debug(&dir.join("lgate.jsonl"), &input.to_string()));
    assert!(message.contains(dir.to_str().unwrap()), "{message}");
    assert!(!dir.exists());
}

// Only the first 1,000,000 bytes are judged, and the log gives the length
// before the cut.
#[test]
fn the_log_tells_the_whole_length_of_a_reply_too_long_to_judge_whole() {
    let reply = JAPANESE.repeat(1_000_000 / JAPANESE.len() + 1);
    let input = json!({ "stop_hook_active": false, "last_assistant_message": reply });
    let (entry, stdout) = entry_of_a_run("too-long", &input.to_string());
    assert_eq!(stdout, "");
    assert_eq!(entry["result"], "allowed");
    assert_eq!(entry["judged_bytes"], reply.len());
}

#[test]
fn runs_at_the_same_time_each_add_a_whole_line_to_the_log() {
    let log = new_log("same-time");
    // Long keys make long lines, which are likelier to mix.
    let mut input = json!({ "stop_hook_active": false, "last_assistant_message": JAPANESE });
    for i in 0..2_000 {
        input[format!("a_key_that_makes_the_line_long_{i}")] = json!(0);
    }
    let input = input.to_string();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..5 {
                    run_debug(&log, &input);
                }
            });
        }
    });
    let entries = entries(&log);
    assert_eq!(entries.len(), 40);
    assert!(entries.iter().all(|entry| entry["result"] == "allowed"));
}
