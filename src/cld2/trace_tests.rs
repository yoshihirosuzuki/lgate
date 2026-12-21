//! Writes the steps of the detector for a list of text files, in the line
//! format of the C++ trace program used while porting, so the two can be
//! compared step by step.
//!
//! `CLD2_TRACE_LIST` names a file with one path per line, relative to the
//! directory `CLD2_TRACE_DIR`. The lines are written to `CLD2_TRACE_OUT`.

use std::fmt::Write as _;
use std::{env, fs, path::PathBuf};

use super::detect::detect_language;
use super::trace;

fn env_path(name: &str) -> PathBuf {
    PathBuf::from(env::var(name).unwrap_or_else(|_| panic!("set {name}")))
}

#[test]
#[ignore = "needs CLD2_TRACE_LIST, CLD2_TRACE_DIR and CLD2_TRACE_OUT"]
fn write_trace_lines_for_the_listed_files() {
    let dir = env_path("CLD2_TRACE_DIR");
    let list = fs::read_to_string(env_path("CLD2_TRACE_LIST")).unwrap();
    let mut out = String::new();
    for path in list.lines() {
        let text = fs::read_to_string(dir.join(path)).unwrap();
        writeln!(out, "FILE {path}").unwrap();
        let mut code = None;
        out.push_str(&trace::collect(|| code = detect_language(&text)));
        // "un" is the C++ code of UNKNOWN_LANGUAGE.
        writeln!(out, "RESULT\t{path}\t{}", code.unwrap_or("un")).unwrap();
    }
    fs::write(env_path("CLD2_TRACE_OUT"), out).unwrap();
}
