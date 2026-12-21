//! Turns the text of the CLD2 files into `generated.rs` and the `.bin` files,
//! without touching the file system.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::cpp::{CppFile, Symbols};
use crate::notice;
use crate::spec::{ArraySpec, EnumSpec, Form, ScalarSpec, Spec, Store, StringSpec};

/// What to write into the output directory.
#[derive(Debug, PartialEq)]
pub struct Output {
    /// The text of `generated.rs`.
    pub rust: String,
    /// Each `.bin` file, as its name and its bytes.
    pub blobs: Vec<(String, Vec<u8>)>,
}

/// The text of each CLD2 file, by file name.
pub struct Sources(HashMap<&'static str, String>);

impl Sources {
    pub fn new(texts: HashMap<&'static str, String>) -> Sources {
        Sources(texts)
    }

    fn get(&self, file_name: &str) -> Result<&str, String> {
        let text = self.0.get(file_name).map(String::as_str);
        text.ok_or_else(|| format!("{file_name}: not among the files read"))
    }
}

pub fn generate(spec: &Spec, sources: &Sources) -> Result<Output, String> {
    let symbols = read_symbols(spec.enum_headers, sources)?;
    let mut output = Output {
        rust: header(&spec.notice_files(), sources)?,
        blobs: Vec::new(),
    };
    emit_enums(&mut output.rust, spec.enums, &symbols)?;
    for file_name in spec.source_files() {
        let file = CppFile::parse(sources.get(file_name)?, &symbols);
        emit_scalars(&mut output.rust, spec.scalars, &file, file_name)?;
        emit_arrays(&mut output, spec.arrays, &file, file_name)?;
        emit_strings(&mut output.rust, spec.strings, &file, file_name)?;
    }
    Ok(output)
}

fn read_symbols(enum_headers: &[&str], sources: &Sources) -> Result<Symbols, String> {
    let mut headers = Vec::new();
    for &name in enum_headers {
        headers.push((name, sources.get(name)?));
    }
    Symbols::from_headers(headers)
}

/// The notices the C++ files carry (Apache-2.0 section 4(c)), after a line that
/// says the tables were converted from them (section 4(b)).
fn header(notice_files: &[&str], sources: &Sources) -> Result<String, String> {
    let mut rust = String::from(
        "// Tables converted from the C++ CLD2 by tools/cld2-tablegen. Do not edit.\n//\n\
         // The C++ files these tables come from carry the following notices:\n//\n",
    );
    let mut license: Option<Vec<String>> = None;
    for &file_name in notice_files {
        let text = sources.get(file_name)?;
        for notice in notice::notices(text) {
            let _ = writeln!(rust, "// {file_name}: {notice}");
        }
        let paragraph = notice::license_paragraph(text)
            .ok_or_else(|| format!("{file_name}: no license paragraph"))?;
        if license.get_or_insert_with(|| paragraph.clone()) != &paragraph {
            return Err(format!(
                "{file_name}: license paragraph differs from the other files"
            ));
        }
    }
    let license = license.ok_or("the spec names no files")?;
    rust.push_str("//\n// Each of those files carries this license paragraph:\n//\n");
    for line in license {
        let _ = writeln!(rust, "//{line}");
    }
    rust.push_str("\n#![allow(dead_code)]\n\n");
    Ok(rust)
}

/// Writes the constants each `EnumSpec` lists, in the order the enum declares
/// them. A listed name the enum does not declare is an error.
fn emit_enums(rust: &mut String, enums: &[EnumSpec], symbols: &Symbols) -> Result<(), String> {
    for enum_spec in enums {
        let ty = enum_spec.ty;
        let declared = symbols.enum_constants(enum_spec.c_type)?;
        for &listed in enum_spec.constants {
            if !declared.iter().any(|(name, _)| name == listed) {
                return Err(format!("{}::{listed}: not in the enum", enum_spec.c_type));
            }
        }
        let _ = writeln!(
            rust,
            "/// The constants of the C++ enum `{}` that the port or its tests name.",
            enum_spec.c_type
        );
        rust.push_str("#[allow(non_upper_case_globals)]\n");
        let _ = writeln!(rust, "pub mod {} {{", enum_spec.module);
        let written = declared
            .iter()
            .filter(|(name, _)| enum_spec.constants.contains(&name.as_str()));
        for (name, value) in written {
            let stored = ty
                .normalize(*value)
                .map_err(|e| format!("{}::{name}: {e}", enum_spec.c_type))?;
            let _ = writeln!(rust, "    pub const {name}: {} = {stored};", ty.rust_type());
        }
        rust.push_str("}\n\n");
    }
    Ok(())
}

fn emit_scalars(
    rust: &mut String,
    scalars: &[ScalarSpec],
    file: &CppFile,
    file_name: &str,
) -> Result<(), String> {
    for scalar in scalars.iter().filter(|s| s.file == file_name) {
        let value = file.scalar(scalar.c_name)?;
        let stored = scalar
            .ty
            .normalize(value)
            .map_err(|e| format!("{}: {e}", scalar.c_name))?;
        let ty = scalar.ty.rust_type();
        let _ = writeln!(rust, "pub const {}: {ty} = {stored};", scalar.rust_name);
    }
    Ok(())
}

fn emit_arrays(
    output: &mut Output,
    arrays: &[ArraySpec],
    file: &CppFile,
    file_name: &str,
) -> Result<(), String> {
    for array in arrays.iter().filter(|a| a.file == file_name) {
        let values = match array.form {
            Form::Ints => file.int_array(array.c_name)?,
            Form::Choices => file.choice_array(array.c_name)?,
        };
        check_len(array.c_name, values.len(), array.len)?;
        match array.store {
            Store::Blob => emit_blob(output, array, &values)?,
            Store::Source => emit_source_array(&mut output.rust, array, &values)?,
        }
    }
    Ok(())
}

fn emit_blob(output: &mut Output, array: &ArraySpec, values: &[i64]) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(values.len() * array.elem.width());
    for &value in values {
        array
            .elem
            .push_le(value, &mut bytes)
            .map_err(|e| format!("{}: {e}", array.c_name))?;
    }
    let bin_name = format!("{}.bin", array.rust_name.to_lowercase());
    let ty = array.elem.rust_type();
    let rust = &mut output.rust;
    let _ = writeln!(
        rust,
        "/// {} elements of {ty}, little-endian.",
        values.len()
    );
    let _ = writeln!(
        rust,
        "pub static {}: &[u8] = include_bytes!(\"{bin_name}\");",
        array.rust_name
    );
    output.blobs.push((bin_name, bytes));
    Ok(())
}

fn emit_source_array(rust: &mut String, array: &ArraySpec, values: &[i64]) -> Result<(), String> {
    let ty = array.elem.rust_type();
    let _ = writeln!(
        rust,
        "pub static {}: [{ty}; {}] = [",
        array.rust_name,
        values.len()
    );
    for row in values.chunks(16) {
        let mut line = String::from("   ");
        for &value in row {
            let stored = array
                .elem
                .normalize(value)
                .map_err(|e| format!("{}: {e}", array.c_name))?;
            let _ = write!(line, " {stored},");
        }
        let _ = writeln!(rust, "{line}");
    }
    rust.push_str("];\n");
    Ok(())
}

fn emit_strings(
    rust: &mut String,
    string_tables: &[StringSpec],
    file: &CppFile,
    file_name: &str,
) -> Result<(), String> {
    for strings in string_tables.iter().filter(|s| s.file == file_name) {
        let values = file.string_array(strings.c_name)?;
        check_len(strings.c_name, values.len(), strings.len)?;
        let _ = writeln!(
            rust,
            "pub static {}: [&str; {}] = [",
            strings.rust_name,
            values.len()
        );
        for value in values {
            let _ = writeln!(rust, "    {value:?},");
        }
        rust.push_str("];\n");
    }
    Ok(())
}

fn check_len(c_name: &str, actual: usize, expected: usize) -> Result<(), String> {
    if actual == expected {
        return Ok(());
    }
    Err(format!(
        "{c_name}: expected {expected} elements, found {actual}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::Elem;

    const LICENSE: &str = "//\n\
        // Licensed under the Apache License, Version 2.0 (the \"License\");\n\
        //\n\
        //     http://www.apache.org/licenses/LICENSE-2.0\n\
        //\n\
        // limitations under the License.\n";

    const HEADER: &str = "typedef enum { ENGLISH = 0, DANISH = 1, HAWAIIAN = 164 } Language;\n";

    const SOURCE: &str = "static const uint32 kSize = 2 * 2;\n\
        static const uint16 kBig[3] = { 1, DANISH, 0x102 };\n\
        static const uint8 kSmall[2] = { 7, -14 };\n\
        static const int kMin = 24;\n\
        static const Language kAlt[] = { (28 >= kMin) ? DANISH : ENGLISH, (0 >= kMin) ? DANISH : ENGLISH };\n\
        const char* const kCodes[] = { \"en\", \"da\" };\n";

    fn array(
        c_name: &'static str,
        rust_name: &'static str,
        elem: Elem,
        len: usize,
        store: Store,
        form: Form,
    ) -> ArraySpec {
        ArraySpec {
            file: "t.cc",
            c_name,
            rust_name,
            elem,
            len,
            store,
            form,
        }
    }

    const TEST_SPEC: Spec = Spec {
        enum_headers: &["t.h"],
        enums: &[EnumSpec {
            c_type: "Language",
            module: "language",
            ty: Elem::U16,
            constants: &["HAWAIIAN", "ENGLISH", "DANISH"],
        }],
        arrays: &[],
        scalars: &[ScalarSpec {
            file: "t.cc",
            c_name: "kSize",
            rust_name: "SIZE",
            ty: Elem::U32,
        }],
        strings: &[StringSpec {
            file: "t.cc",
            c_name: "kCodes",
            rust_name: "CODES",
            len: 2,
        }],
    };

    fn spec_with(arrays: Vec<ArraySpec>) -> Spec {
        Spec {
            arrays: Vec::leak(arrays),
            ..TEST_SPEC
        }
    }

    fn sources(header: &str, source: &str) -> Sources {
        let mut texts = HashMap::new();
        texts.insert(
            "t.h",
            format!("// Copyright 2013 Google Inc. All Rights Reserved.\n{LICENSE}{header}"),
        );
        texts.insert("t.cc", format!("// Copyright 2014 Google Inc. All Rights Reserved.\n{LICENSE}//\n// Author: someone\n{source}"));
        Sources::new(texts)
    }

    fn all_arrays() -> Vec<ArraySpec> {
        vec![
            array("kBig", "BIG", Elem::U16, 3, Store::Blob, Form::Ints),
            array("kSmall", "SMALL", Elem::U8, 2, Store::Source, Form::Ints),
            array("kAlt", "ALT", Elem::U16, 2, Store::Source, Form::Choices),
        ]
    }

    #[test]
    fn generate_writes_notices_license_enums_scalars_arrays_and_strings() {
        let output = generate(&spec_with(all_arrays()), &sources(HEADER, SOURCE)).unwrap();
        let expected = "\
// Tables converted from the C++ CLD2 by tools/cld2-tablegen. Do not edit.
//
// The C++ files these tables come from carry the following notices:
//
// t.cc: Copyright 2014 Google Inc. All Rights Reserved.
// t.cc: Author: someone
// t.h: Copyright 2013 Google Inc. All Rights Reserved.
//
// Each of those files carries this license paragraph:
//
// Licensed under the Apache License, Version 2.0 (the \"License\");
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// limitations under the License.

#![allow(dead_code)]

/// The constants of the C++ enum `Language` that the port or its tests name.
#[allow(non_upper_case_globals)]
pub mod language {
    pub const ENGLISH: u16 = 0;
    pub const DANISH: u16 = 1;
    pub const HAWAIIAN: u16 = 164;
}

pub const SIZE: u32 = 4;
/// 3 elements of u16, little-endian.
pub static BIG: &[u8] = include_bytes!(\"big.bin\");
pub static SMALL: [u8; 2] = [
    7, 242,
];
pub static ALT: [u16; 2] = [
    1, 0,
];
pub static CODES: [&str; 2] = [
    \"en\",
    \"da\",
];
";
        assert_eq!(output.rust, expected);
        assert_eq!(
            output.blobs,
            [("big.bin".to_string(), vec![1, 0, 1, 0, 2, 1])]
        );
    }

    #[test]
    fn an_array_with_another_element_count_is_an_error() {
        let spec = spec_with(vec![array(
            "kBig",
            "BIG",
            Elem::U16,
            4,
            Store::Blob,
            Form::Ints,
        )]);
        let error = generate(&spec, &sources(HEADER, SOURCE)).unwrap_err();
        assert_eq!(error, "kBig: expected 4 elements, found 3");
    }

    #[test]
    fn a_string_table_with_another_element_count_is_an_error() {
        let spec = Spec {
            strings: &[StringSpec {
                file: "t.cc",
                c_name: "kCodes",
                rust_name: "CODES",
                len: 3,
            }],
            ..TEST_SPEC
        };
        let error = generate(&spec, &sources(HEADER, SOURCE)).unwrap_err();
        assert_eq!(error, "kCodes: expected 3 elements, found 2");
    }

    #[test]
    fn a_value_that_does_not_fit_its_element_names_where_it_is() {
        let cases = [
            (
                array("kBig", "BIG", Elem::U8, 3, Store::Blob, Form::Ints),
                "kBig: value 258 does not fit in u8",
            ),
            (
                array("kBig", "BIG", Elem::U8, 3, Store::Source, Form::Ints),
                "kBig: value 258 does not fit in u8",
            ),
        ];
        for (array, error) in cases {
            assert_eq!(
                generate(&spec_with(vec![array]), &sources(HEADER, SOURCE)).unwrap_err(),
                error
            );
        }
        let narrow_enum = Spec {
            enums: &[EnumSpec {
                c_type: "Language",
                module: "language",
                ty: Elem::U8,
                constants: &["X_Common"],
            }],
            ..TEST_SPEC
        };
        let header = "typedef enum { ENGLISH = 0, X_Common = 512 } Language;\n";
        let error = generate(&narrow_enum, &sources(header, SOURCE)).unwrap_err();
        assert_eq!(error, "Language::X_Common: value 512 does not fit in u8");
        let negative = "static const uint32 kSize = -1 * 0x100000000;\nconst char* const kCodes[] = { \"en\", \"da\" };\n";
        let error = generate(&TEST_SPEC, &sources(HEADER, negative)).unwrap_err();
        assert_eq!(error, "kSize: value -4294967296 does not fit in u32");
    }

    #[test]
    fn a_file_the_spec_names_but_that_was_not_read_is_an_error() {
        let cases = [
            ("t.h", HEADER, "t.cc: not among the files read"),
            ("t.cc", SOURCE, "t.h: not among the files read"),
        ];
        for (file_name, text, error) in cases {
            let mut texts = HashMap::new();
            texts.insert(
                file_name,
                format!("// Copyright 2013 Google Inc.\n{LICENSE}{text}"),
            );
            assert_eq!(
                generate(&TEST_SPEC, &Sources::new(texts)).unwrap_err(),
                error
            );
        }
    }

    #[test]
    fn a_spec_that_names_no_files_is_an_error() {
        let empty = Spec {
            enum_headers: &[],
            enums: &[],
            arrays: &[],
            scalars: &[],
            strings: &[],
        };
        let error = generate(&empty, &Sources::new(HashMap::new())).unwrap_err();
        assert_eq!(error, "the spec names no files");
    }

    #[test]
    fn an_enum_the_headers_do_not_define_is_an_error() {
        let spec = Spec {
            enums: &[EnumSpec {
                c_type: "ULScript",
                module: "ulscript",
                ty: Elem::U8,
                constants: &[],
            }],
            ..TEST_SPEC
        };
        let error = generate(&spec, &sources(HEADER, SOURCE)).unwrap_err();
        assert_eq!(error, "enum ULScript not found");
    }

    #[test]
    fn only_the_listed_constants_are_written_and_the_tables_still_name_the_others() {
        let spec = Spec {
            enums: &[EnumSpec {
                c_type: "Language",
                module: "language",
                ty: Elem::U16,
                constants: &["HAWAIIAN"],
            }],
            ..spec_with(all_arrays())
        };
        let output = generate(&spec, &sources(HEADER, SOURCE)).unwrap();
        let module = "pub mod language {\n    pub const HAWAIIAN: u16 = 164;\n}\n";
        assert!(output.rust.contains(module), "{}", output.rust);
        assert!(!output.rust.contains("DANISH"), "{}", output.rust);
        assert!(
            output
                .rust
                .contains("pub static ALT: [u16; 2] = [\n    1, 0,\n];")
        );
        assert_eq!(output.blobs[0].1, [1, 0, 1, 0, 2, 1]);
    }

    #[test]
    fn a_listed_constant_the_enum_does_not_declare_is_an_error() {
        let spec = Spec {
            enums: &[EnumSpec {
                c_type: "Language",
                module: "language",
                ty: Elem::U16,
                constants: &["ENGLISH", "KLINGON"],
            }],
            ..TEST_SPEC
        };
        let error = generate(&spec, &sources(HEADER, SOURCE)).unwrap_err();
        assert_eq!(error, "Language::KLINGON: not in the enum");
    }

    #[test]
    fn a_table_the_file_does_not_define_is_an_error_naming_the_table() {
        let missing = |c_name, form| array(c_name, "MISSING", Elem::U8, 1, Store::Source, form);
        let cases = [
            (
                spec_with(vec![missing("kInts", Form::Ints)]),
                "kInts: definition not found",
            ),
            (
                spec_with(vec![missing("kChoices", Form::Choices)]),
                "kChoices: definition not found",
            ),
            (
                Spec {
                    scalars: &[ScalarSpec {
                        file: "t.cc",
                        c_name: "kScalar",
                        rust_name: "SCALAR",
                        ty: Elem::U32,
                    }],
                    ..TEST_SPEC
                },
                "kScalar: definition not found",
            ),
            (
                Spec {
                    strings: &[StringSpec {
                        file: "t.cc",
                        c_name: "kStrings",
                        rust_name: "STRINGS",
                        len: 1,
                    }],
                    ..TEST_SPEC
                },
                "kStrings: definition not found",
            ),
        ];
        for (spec, error) in cases {
            assert_eq!(
                generate(&spec, &sources(HEADER, SOURCE)).unwrap_err(),
                error
            );
        }
    }

    #[test]
    fn source_arrays_wrap_after_sixteen_values() {
        let mut rust = String::new();
        let array = array("kT", "T", Elem::U8, 17, Store::Source, Form::Ints);
        let values: Vec<i64> = (1..=17).collect();
        emit_source_array(&mut rust, &array, &values).unwrap();
        let expected = "pub static T: [u8; 17] = [\n    \
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,\n    \
            17,\n];\n";
        assert_eq!(rust, expected);
    }

    #[test]
    fn a_file_without_the_license_paragraph_is_an_error() {
        let mut texts = HashMap::new();
        texts.insert(
            "t.h",
            format!("// Copyright 2013 Google Inc.\n{LICENSE}{HEADER}"),
        );
        texts.insert("t.cc", format!("// Copyright 2014 Google Inc.\n{SOURCE}"));
        let error = generate(&TEST_SPEC, &Sources::new(texts)).unwrap_err();
        assert_eq!(error, "t.cc: no license paragraph");
    }

    #[test]
    fn files_with_different_license_paragraphs_are_an_error() {
        let mut texts = HashMap::new();
        let other = LICENSE.replace("Version 2.0", "Version 3.0");
        texts.insert(
            "t.h",
            format!("// Copyright 2013 Google Inc.\n{other}{HEADER}"),
        );
        texts.insert(
            "t.cc",
            format!("// Copyright 2014 Google Inc.\n{LICENSE}{SOURCE}"),
        );
        let error = generate(&TEST_SPEC, &Sources::new(texts)).unwrap_err();
        assert_eq!(error, "t.h: license paragraph differs from the other files");
    }

    #[test]
    fn notices_after_the_twentieth_line_are_not_copied() {
        let late = format!("{}// Copyright 2099 Someone Else.\n", "//\n".repeat(20));
        let output = generate(&TEST_SPEC, &sources(HEADER, &format!("{late}{SOURCE}"))).unwrap();
        assert!(!output.rust.contains("2099"));
    }
}
