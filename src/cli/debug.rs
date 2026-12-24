//! The debug mode of the hook (`--debug`): the entry that a run adds to the
//! log, and what it tells on the screen of Claude Code. The text of a reply
//! goes to neither; the session and prompt IDs in the log are there to find
//! it by in the transcript.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use jiff::Timestamp;
use serde_json::{Value, json};

use super::language_name::UNDETERMINED;
use super::{Failure, Verdict};

/// The entry for a run that started at `time` and took `elapsed`. `input` is
/// the input of the hook, or null when it could not be read. Of the input,
/// only the IDs and the names of the keys go in the entry.
pub(super) fn log_entry(
    time: Timestamp,
    elapsed: Duration,
    input: &Value,
    languages: &[&str],
    verdict: &Result<Verdict, Failure>,
) -> Value {
    let (result, reason, detected, judged_bytes) = match verdict {
        Ok(Verdict::NotJudged(reason)) => ("not_judged", Some(reason.to_string()), None, None),
        Ok(Verdict::Undetermined { judged_bytes }) => (
            "undetermined",
            None,
            Some(UNDETERMINED),
            Some(*judged_bytes),
        ),
        Ok(Verdict::Allowed {
            language,
            judged_bytes,
        }) => ("allowed", None, Some(*language), Some(*judged_bytes)),
        Ok(Verdict::Blocked {
            language,
            judged_bytes,
        }) => ("blocked", None, Some(*language), Some(*judged_bytes)),
        Err(failure) => ("error", Some(failure.to_string()), None, None),
    };
    let id = |key| input.get(key).and_then(Value::as_str);
    let input_keys = input
        .as_object()
        .map(|input| input.keys().collect::<Vec<_>>());
    json!({
        "time": format!("{time:.3}"),
        "version": env!("CARGO_PKG_VERSION"),
        "session_id": id("session_id"),
        "prompt_id": id("prompt_id"),
        "result": result,
        "reason": reason,
        "detected": detected,
        "allowed": languages,
        "judged_bytes": judged_bytes,
        "elapsed_ms": elapsed.as_micros() as f64 / 1000.0,
        "input_keys": input_keys,
    })
}

/// Adds `entry` to the file `log` as a line of JSON. The lock keeps the lines
/// of hooks that run at the same time from mixing, which append mode alone
/// does not guarantee (the document of `OpenOptions::append`). It is released
/// when the file is closed.
pub(super) fn append(log: &Path, entry: &Value) -> io::Result<()> {
    // On Windows, a file opened only for append cannot be locked (the
    // document of `File::lock`), so it is opened for reading too.
    let mut log = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(log)?;
    log.lock()?;
    log.write_all(format!("{entry}\n").as_bytes())
}

/// What to tell on the screen of Claude Code: why the reply was not judged,
/// and why the log could not be written. A reply whose language is
/// undetermined is not told, for that is common: short replies and replies
/// of code alone are such.
pub(super) fn screen_message(
    verdict: &Result<Verdict, Failure>,
    log: &Path,
    logged: io::Result<()>,
) -> Option<String> {
    let not_judged = match verdict {
        Ok(Verdict::NotJudged(reason)) => {
            Some(format!("lgate: 応答の言語を判定しませんでした。{reason}"))
        }
        Err(failure) => Some(format!("lgate: エラー: {failure}")),
        Ok(_) => None,
    };
    let not_logged = logged
        .err()
        .map(|error| format!("lgate: ログを書けません: {}: {error}", log.display()));
    let lines: Vec<String> = not_judged.into_iter().chain(not_logged).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}
