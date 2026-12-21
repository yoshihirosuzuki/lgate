//! Runs the built cld2-tablegen as a command.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn tablegen(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cld2-tablegen"))
        .args(args)
        .output()
        .unwrap()
}

/// An empty directory for one test. What an earlier run left there is removed;
/// a directory that is not there yet is fine, and anything else that stops the
/// removal fails the test.
fn scratch_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => panic!("{}: {e}", dir.display()),
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn scratch_dir_empties_a_directory_left_by_an_earlier_run_and_makes_a_missing_one() {
    let dir = scratch_dir("scratch-left");
    fs::write(dir.join("left"), "").unwrap();
    assert_eq!(
        fs::read_dir(scratch_dir("scratch-left")).unwrap().count(),
        0
    );
    fs::remove_dir(&dir).unwrap();
    assert_eq!(
        fs::read_dir(scratch_dir("scratch-left")).unwrap().count(),
        0
    );
}

#[test]
#[should_panic(expected = "scratch-is-a-file")]
fn scratch_dir_stops_naming_the_path_it_cannot_remove() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scratch-is-a-file");
    fs::write(&path, "").unwrap();
    scratch_dir("scratch-is-a-file");
}

#[test]
fn without_two_arguments_it_prints_the_usage_and_exits_with_2() {
    let output = tablegen(&[]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        stderr,
        "usage: cld2-tablegen <CLD2 internal dir> <output dir>\n"
    );
}

#[test]
fn a_missing_cld2_file_is_reported_and_nothing_is_written() {
    let out_dir = scratch_dir("missing-source");
    let source_dir = out_dir.join("no-such-dir");
    let output = tablegen(&[&source_dir, &out_dir]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let expected = format!(
        "cld2-tablegen: {}: ",
        source_dir.join("cld2_generated_quad0122.cc").display()
    );
    assert!(stderr.starts_with(&expected), "{stderr}");
    assert_eq!(fs::read_dir(&out_dir).unwrap().count(), 0);
}

// The tests below need the CLD2 source, so run them with
// `CLD2_INTERNAL_DIR=<cld2-sys 1.0.2>/cld2/internal cargo test -p cld2-tablegen -- --ignored`.

fn cld2_internal_dir() -> PathBuf {
    PathBuf::from(std::env::var("CLD2_INTERNAL_DIR").expect("CLD2_INTERNAL_DIR"))
}

#[test]
#[ignore = "needs CLD2_INTERNAL_DIR"]
fn an_output_directory_it_cannot_write_to_is_reported() {
    let out_dir = scratch_dir("unwritable").join("no-such-dir");
    let output = tablegen(&[&cld2_internal_dir(), &out_dir]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let expected = format!("cld2-tablegen: {}", out_dir.display());
    assert!(stderr.starts_with(&expected), "{stderr}");
}

#[test]
#[ignore = "needs CLD2_INTERNAL_DIR"]
fn an_output_file_it_cannot_write_is_reported() {
    for name in ["generated.rs", "unittest_texts.tsv"] {
        let out_dir = scratch_dir("output-file-is-a-directory");
        let file = out_dir.join(name);
        fs::create_dir(&file).unwrap();
        let output = tablegen(&[&cld2_internal_dir(), &out_dir]);
        assert_eq!(output.status.code(), Some(1), "{name}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        let expected = format!("cld2-tablegen: {}: ", file.display());
        assert!(stderr.starts_with(&expected), "{stderr}");
    }
}

/// A copy of the files of the CLD2 source directory, without
/// `unittest_data.h`.
fn cld2_copy_without_unittest_data(name: &str) -> PathBuf {
    let dir = scratch_dir(name);
    for entry in fs::read_dir(cld2_internal_dir()).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() && entry.file_name() != "unittest_data.h" {
            fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
        }
    }
    dir
}

#[test]
#[ignore = "needs CLD2_INTERNAL_DIR"]
fn a_missing_or_broken_unittest_data_h_is_reported_and_nothing_is_written() {
    let source_dir = cld2_copy_without_unittest_data("without-unittest-data");
    let unittest_data = source_dir.join("unittest_data.h");
    let out_dir = scratch_dir("unittest-data-out");
    let output = tablegen(&[&source_dir, &out_dir]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let expected = format!("cld2-tablegen: {}: ", unittest_data.display());
    assert!(stderr.starts_with(&expected), "{stderr}");
    assert_eq!(fs::read_dir(&out_dir).unwrap().count(), 0);

    fs::write(&unittest_data, "").unwrap();
    let output = tablegen(&[&source_dir, &out_dir]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        stderr,
        "cld2-tablegen: unittest_data.h: no license paragraph\n"
    );
    assert_eq!(fs::read_dir(&out_dir).unwrap().count(), 0);
}

/// The committed tables must be exactly what the converter writes from the CLD2
/// source.
#[test]
#[ignore = "needs CLD2_INTERNAL_DIR"]
fn the_committed_tables_are_what_the_converter_writes() {
    let source_dir = cld2_internal_dir();
    let out_dir = scratch_dir("regenerated");
    let output = tablegen(&[&source_dir, &out_dir]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/cld2/tables");
    let mut written: Vec<_> = fs::read_dir(&out_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    written.sort();
    assert!(!written.is_empty());
    for name in &written {
        let same = fs::read(out_dir.join(name)).unwrap() == fs::read(committed.join(name)).unwrap();
        assert!(
            same,
            "{} differs from the committed file",
            name.to_string_lossy()
        );
    }
    let mut kept: Vec<_> = fs::read_dir(&committed)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    kept.retain(|name| {
        let name = name.to_string_lossy();
        name.ends_with(".bin") || name == "generated.rs" || name == "unittest_texts.tsv"
    });
    kept.sort();
    assert_eq!(
        kept, written,
        "the committed directory has other or missing table files"
    );
}
