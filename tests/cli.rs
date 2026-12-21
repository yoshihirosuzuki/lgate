//! Runs the built command as a process: its output and exit code.

use std::io::Write;
use std::process::{Command, Output, Stdio};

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
