//! Checks the per-character state machines against the C++ CLD2 for every
//! Unicode scalar value.
//!
//! For each character, followed by the padding a span gets ("   " then NUL),
//! the test writes one line with what the C++ functions return:
//! `GetUTF8LetterScriptNum`, `UTF8GenericPropertyBigOneByte` on the CJK
//! unigram table, `ScanToLetterOrSpecial`, and `UTF8GenericReplace` with the
//! lowercasing table. The expected value is the FNV-1a 64 of the same lines
//! written by a C++ program that calls the C++ CLD2 (see `CPP_SWEEP_FNV`).

use super::scanner::{letter_script_num, scan_to_letter_or_special};
use super::trace::fnv1a64;
use super::utf8::{CJK_UNI, LOWER, generic_replace, property_big_one_byte};

/// FNV-1a 64 of the lines written by a C++ program that calls the four C++
/// functions the same way, linked with the 24 C++ files of CLD2 that crate
/// cld2-sys 1.0.2 builds.
const CPP_SWEEP_FNV: u64 = 0x0952_5032_d288_20c2;

fn sweep_line(c: char) -> String {
    let mut buf = [0u8; 16];
    let n = c.encode_utf8(&mut buf).len();
    buf[n..n + 3].copy_from_slice(b"   ");

    let script = letter_script_num(&buf);
    let (cjk, cjk_advance) = property_big_one_byte(&CJK_UNI, &buf[..n]);
    let scan = scan_to_letter_or_special(&buf[..n]);
    let mut out = [0x55u8; 32];
    let lower = generic_replace(&LOWER, &buf[..n + 3], &mut out);

    let hex: String = out[..lower.filled]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!(
        "{:x} {} {} {} {} {} {} {} {} {}\n",
        u32::from(c),
        script,
        cjk,
        cjk_advance,
        scan,
        lower.exit,
        lower.consumed,
        lower.filled,
        lower.changed,
        hex
    )
}

#[test]
fn every_character_gets_what_the_cpp_state_machines_return() {
    let lines: String = (0..=0x10_ffff)
        .filter_map(char::from_u32)
        .map(sweep_line)
        .collect();
    let hash = fnv1a64(lines.as_bytes());
    if hash != CPP_SWEEP_FNV {
        // Lets a mismatch be compared line by line with the C++ output.
        if let Ok(path) = std::env::var("CLD2_SWEEP_OUT") {
            std::fs::write(path, &lines).unwrap();
        }
    }
    assert_eq!(
        hash, CPP_SWEEP_FNV,
        "set CLD2_SWEEP_OUT to a file to get the lines"
    );
}

#[test]
fn sweep_lines_have_the_cpp_format() {
    // The first line the C++ program writes, for U+0000.
    assert_eq!(sweep_line('\0'), "0 0 0 1 1 241 4 4 0 00202020\n");
}
