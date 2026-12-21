//! A Rust rewrite of the C++ CLD2 (Compact Language Detector 2) that gives
//! the same answers as the C++ CLD2 does for plain text with no hints.
//!
//! Each file rewritten from C++ files names them and keeps their notices.
//!
//! The tests compare the rewrite with the C++ CLD2 built from the 24 C++
//! files that `internal/compile_full.sh` of crate cld2-sys 1.0.2 builds.
//! Each of its three commands builds them with one test file
//! (`compact_lang_det_test.cc` or `cld2_unittest_full.cc`), which is not
//! among the 24. The C++ programs that gave their expected values are not
//! kept here: the plan of issue #35 builds the C++ CLD2 only to check the
//! rewrite, under `lgate/tmp/`, and does not commit it.
//!
//! The programs were built by clang++ (Apple clang 21.0.0) as follows:
//!
//! - The program that gave `testdata/cpp_answers.tsv`: with the 24 files,
//!   by `clang++ -O2 -std=c++03`.
//! - The other programs: by `clang++ -std=c++11 -O1`, linked with objects
//!   of the 24 files that were also built by `clang++ -std=c++11 -O1`.
//! - Each also took some of `-w`, `-Wno-c++11-narrowing` and `-g`, which
//!   change only warnings and debug information.
//!
//! To make an expected value again, write a C++ program linked with those
//! 24 files that:
//!
//! - makes the same inputs as the test (with the pseudo-random numbers of
//!   `test_support`),
//! - calls the C++ functions that the Rust functions the test calls are
//!   named after, in the same order, and
//! - writes or hashes the same values the same way.
//!
//! Some of those functions and tables are external in the 24 files but
//! declared in no header; the program declares them itself, in namespace
//! `CLD2`. The trace lines (module `trace`) are those such a program writes
//! at the same steps of the C++ code.

mod detect;
mod hash;
mod hits;
mod lang_script;
mod scanner;
mod score;
mod squeeze;
mod tables;
mod tote;
mod trace;
mod utf8;

pub(crate) use detect::detect_language;
#[cfg(test)]
pub(crate) use lang_script::language_codes;

#[cfg(test)]
mod answer_tests;
#[cfg(test)]
mod sweep_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod trace_tests;
