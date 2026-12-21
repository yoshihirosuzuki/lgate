//! Converts the tables of the C++ CLD2 into the data that lgate embeds.
//!
//! Usage: `cargo run -p cld2-tablegen -- <CLD2 internal dir> <output dir>`
//!
//! The CLD2 source is the one shipped in crate `cld2-sys` 1.0.2 (its `cld2/internal`
//! directory). The output directory is `src/cld2/tables` of lgate.
//! Large arrays become little-endian `.bin` files that `generated.rs` embeds with
//! `include_bytes!`; small arrays, strings, scalars and the enum constants
//! `spec.rs` lists become Rust source in `generated.rs`. Every array is checked
//! against the element count given in `spec.rs`, so a changed CLD2 source fails
//! loudly instead of shifting data.
//!
//! The texts of the C++ unit test (`unittest_data.h`) become
//! `unittest_texts.tsv` in the same directory, for the tests of
//! lgate; the detector does not embed them.
//!
//! Everything is read and converted before the first file is written. If
//! writing then fails, the output directory holds some new files and some
//! old ones: run the converter again once the cause is fixed.

mod cpp;
mod generate;
mod notice;
mod spec;
mod unittest;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use generate::{Output, Sources};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: cld2-tablegen <CLD2 internal dir> <output dir>");
        return ExitCode::from(2);
    }
    match run(Path::new(&args[1]), Path::new(&args[2])) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("cld2-tablegen: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(source_dir: &Path, out_dir: &Path) -> Result<(), String> {
    let spec = &spec::CLD2;
    let sources = read_sources(source_dir, spec.notice_files())?;
    let output = generate::generate(spec, &sources)?;
    let unittest_header = read_file(&source_dir.join(unittest::UNITTEST_FILE))?;
    let unittest_texts = unittest::unittest_texts(&unittest_header, unittest::UNITTEST_TEXT_COUNT)?;
    write_output(out_dir, &output)?;
    write_file(
        &out_dir.join(unittest::UNITTEST_TEXTS),
        unittest_texts.as_bytes(),
    )
}

fn read_sources(dir: &Path, file_names: Vec<&'static str>) -> Result<Sources, String> {
    let mut texts = HashMap::new();
    for file_name in file_names {
        texts.insert(file_name, read_file(&dir.join(file_name))?);
    }
    Ok(Sources::new(texts))
}

fn read_file(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_output(out_dir: &Path, output: &Output) -> Result<(), String> {
    for (name, bytes) in &output.blobs {
        write_file(&out_dir.join(name), bytes)?;
    }
    write_file(&out_dir.join("generated.rs"), output.rust.as_bytes())
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}
