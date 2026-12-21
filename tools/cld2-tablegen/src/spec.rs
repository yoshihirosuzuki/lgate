//! Which CLD2 tables to convert, under which Rust names.
//!
//! Element counts are those of the C++ arrays, counting each integer of a struct
//! element (an `IndirectProbBucket4` holds four). Some arrays are declared with
//! `[]`, so the count is written here, and the converter fails if a file holds a
//! different number.

#[derive(Clone, Copy)]
pub enum Elem {
    U8,
    U16,
    I16,
    U32,
}

#[derive(Clone, Copy)]
pub enum Store {
    /// A little-endian `.bin` file embedded with `include_bytes!`.
    Blob,
    /// A `static` array in `generated.rs`.
    Source,
}

#[derive(Clone, Copy)]
pub enum Form {
    /// Integers and names, possibly in nested braces.
    Ints,
    /// One `(a >= b) ? x : y` (or a plain value) per element.
    Choices,
}

pub struct ArraySpec {
    pub file: &'static str,
    pub c_name: &'static str,
    pub rust_name: &'static str,
    pub elem: Elem,
    pub len: usize,
    pub store: Store,
    pub form: Form,
}

/// A C++ `typedef enum {...} Name;` whose constants become a Rust module.
pub struct EnumSpec {
    pub c_type: &'static str,
    pub module: &'static str,
    pub ty: Elem,
    /// The constants to write, by their C++ names. The others are not written,
    /// though the tables may still name them.
    pub constants: &'static [&'static str],
}

pub struct ScalarSpec {
    pub file: &'static str,
    pub c_name: &'static str,
    pub rust_name: &'static str,
    pub ty: Elem,
}

pub struct StringSpec {
    pub file: &'static str,
    pub c_name: &'static str,
    pub rust_name: &'static str,
    pub len: usize,
}

const ENUM_HEADERS: &[&str] = &[
    "generated_language.h",
    "generated_ulscript.h",
    "utf8statetable.h",
];

const QUAD: &str = "cld2_generated_quad0122.cc";
const DELTA_OCTA: &str = "cld2_generated_deltaocta0122.cc";
const DISTINCT_OCTA: &str = "cld2_generated_distinctocta0122.cc";
const CJK_DELTA_BI: &str = "cld_generated_cjk_delta_bi_32.cc";
const CJK_COMPAT: &str = "cld2_generated_cjk_compatible.cc";
const DISTINCT_BI: &str = "generated_distinct_bi_0.cc";
const AVG_SCORE: &str = "cld_generated_score_quad_octa_0122.cc";
const CJK_UNI: &str = "cld_generated_cjk_uni_prop_80.cc";
const SCRIPT_NUM: &str = "utf8prop_lettermarkscriptnum.h";
const LOWER: &str = "utf8repl_lettermarklower.h";
const SCAN_NOT: &str = "utf8scannot_lettermarkspecial.h";
const LANGUAGE: &str = "generated_language.cc";
const ULSCRIPT: &str = "generated_ulscript.cc";
const CLDUTIL_SHARED: &str = "cldutil_shared.h";
const CLDUTIL_SHARED_CC: &str = "cldutil_shared.cc";
const STATE_TABLE: &str = "utf8statetable.h";
const CLDUTIL: &str = "cldutil.cc";
const DETECT_IMPL: &str = "compact_lang_det_impl.cc";

const fn array(
    file: &'static str,
    c_name: &'static str,
    rust_name: &'static str,
    elem: Elem,
    len: usize,
    store: Store,
) -> ArraySpec {
    ArraySpec {
        file,
        c_name,
        rust_name,
        elem,
        len,
        store,
        form: Form::Ints,
    }
}

const fn choice_array(
    file: &'static str,
    c_name: &'static str,
    rust_name: &'static str,
    elem: Elem,
    len: usize,
) -> ArraySpec {
    ArraySpec {
        file,
        c_name,
        rust_name,
        elem,
        len,
        store: Store::Source,
        form: Form::Choices,
    }
}

/// Enums whose constants the ported code names, with only the constants the
/// port or its tests name. The constants keep their C++ names, so the port can
/// be read side by side with the C++.
///
/// `generated.rs` allows dead code, so a constant the port stops naming gives
/// no warning. To find one, check the library in test mode with
/// `RUSTFLAGS='--force-warn dead_code' cargo check --lib --profile test`.
#[rustfmt::skip]
const ENUMS: &[EnumSpec] = &[
    EnumSpec { c_type: "Language", module: "language", ty: Elem::U16, constants: LANGUAGES },
    EnumSpec { c_type: "ULScript", module: "ulscript", ty: Elem::U8, constants: ULSCRIPTS },
    EnumSpec { c_type: "ULScriptRType", module: "rtype", ty: Elem::U8, constants: RTYPES },
    EnumSpec { c_type: "ExitReason", module: "exit_reason", ty: Elem::U8, constants: EXIT_REASONS },
];

#[rustfmt::skip]
const LANGUAGES: &[&str] = &[
    "ENGLISH", "DANISH", "FRENCH", "GERMAN", "HEBREW", "ITALIAN", "JAPANESE",
    "NORWEGIAN", "PORTUGUESE", "RUSSIAN", "SPANISH", "CZECH",
    "TG_UNKNOWN_LANGUAGE", "UNKNOWN_LANGUAGE", "CROATIAN", "SERBIAN", "GALICIAN",
    "HINDI", "INDONESIAN", "MALAY", "NEPALI", "BIHARI", "MARATHI", "SLOVAK",
    "BOSNIAN", "NORWEGIAN_N", "XHOSA", "ZULU", "TIBETAN", "DZONGKHA",
    "KINYARWANDA", "RUNDI", "MONTENEGRIN", "NUM_LANGUAGES",
];

#[rustfmt::skip]
const ULSCRIPTS: &[&str] = &[
    "ULScript_Common", "ULScript_Latin", "ULScript_Cyrillic", "ULScript_Hebrew",
    "ULScript_Arabic", "ULScript_Hani", "ULScript_Inherited", "NUM_ULSCRIPTS",
];

const RTYPES: &[&str] = &["RTypeNone", "RTypeOne", "RTypeMany", "RTypeCJK"];

#[rustfmt::skip]
const EXIT_REASONS: &[&str] = &[
    "kExitDstSpaceFull", "kExitIllegalStructure", "kExitOK", "kExitReplace1",
    "kExitReplace2", "kExitReplace3", "kExitReplace21", "kExitReplace31",
    "kExitReplace32", "kExitReplaceOffset1", "kExitReplaceOffset2",
    "kExitReplace1S0", "kExitSpecial", "kExitDoAgain",
];

const fn scalar(
    file: &'static str,
    c_name: &'static str,
    rust_name: &'static str,
    ty: Elem,
) -> ScalarSpec {
    ScalarSpec {
        file,
        c_name,
        rust_name,
        ty,
    }
}

// One entry per line, so the list reads as a table.
#[rustfmt::skip]
const ARRAYS: &[ArraySpec] = &[
    array(QUAD, "kQuad0122", "QUAD_BUCKETS", Elem::U32, 262144 * 4, Store::Blob),
    array(QUAD, "kQuad0122Ind", "QUAD_INDIRECT", Elem::U32, 142459, Store::Blob),
    array(QUAD, "kQuad0122_2", "QUAD2_BUCKETS", Elem::U32, 4, Store::Source),
    array(QUAD, "kQuad0122_2Ind", "QUAD2_INDIRECT", Elem::U32, 2, Store::Source),
    array(DELTA_OCTA, "kDeltaOcta0122", "DELTA_OCTA_BUCKETS", Elem::U32, 65536 * 4, Store::Blob),
    array(DELTA_OCTA, "kDeltaOcta0122Ind", "DELTA_OCTA_INDIRECT", Elem::U32, 2143, Store::Source),
    array(DISTINCT_OCTA, "kDistinctOcta0122", "DISTINCT_OCTA_BUCKETS", Elem::U32, 8192 * 4, Store::Blob),
    array(DISTINCT_OCTA, "kDistinctOcta0122Ind", "DISTINCT_OCTA_INDIRECT", Elem::U32, 98, Store::Source),
    array(CJK_DELTA_BI, "kCjkDeltaBi", "CJK_DELTA_BI_BUCKETS", Elem::U32, 8192 * 4, Store::Blob),
    array(CJK_DELTA_BI, "kCjkDeltaBiInd", "CJK_DELTA_BI_INDIRECT", Elem::U32, 33, Store::Source),
    array(CJK_COMPAT, "kCompatTable", "CJK_COMPAT_BUCKETS", Elem::U32, 4, Store::Source),
    array(CJK_COMPAT, "kCompatTableInd", "CJK_COMPAT_INDIRECT", Elem::U32, 239 * 2, Store::Source),
    array(DISTINCT_BI, "kDistinctBiTable", "DISTINCT_BI_BUCKETS", Elem::U32, 4, Store::Source),
    array(DISTINCT_BI, "kDistinctBiTableInd", "DISTINCT_BI_INDIRECT", Elem::U32, 1, Store::Source),
    array(AVG_SCORE, "kAvgDeltaOctaScore", "AVG_DELTA_OCTA_SCORE", Elem::I16, 614 * 4, Store::Source),
    array(CJK_UNI, "cld_generated_CjkUni", "CJK_UNI_STATES", Elem::U8, 75008, Store::Blob),
    array(SCRIPT_NUM, "utf8prop_lettermarkscriptnum", "SCRIPT_NUM_STATES", Elem::U16, 16256, Store::Blob),
    array(LOWER, "utf8repl_lettermarklower", "LOWER_STATES", Elem::U8, 7104, Store::Blob),
    array(LOWER, "utf8repl_lettermarklower_remap_base", "LOWER_REMAP_BASE", Elem::U16, 45 * 3, Store::Source),
    array(LOWER, "utf8repl_lettermarklower_remap_string", "LOWER_REMAP_STRING", Elem::U8, 133, Store::Source),
    array(SCAN_NOT, "utf8scannot_lettermarkspecial", "SCAN_NOT_STATES", Elem::U8, 14144, Store::Blob),
    array(SCAN_NOT, "utf8scannot_lettermarkspecial_fast", "SCAN_NOT_FAST", Elem::U8, 256, Store::Source),
    array(LANGUAGE, "kLanguageToPLang", "LANGUAGE_TO_PLANG", Elem::U8, 512, Store::Source),
    array(LANGUAGE, "kPLangToLanguageLatn", "PLANG_TO_LANGUAGE_LATN", Elem::U16, 256, Store::Source),
    array(LANGUAGE, "kPLangToLanguageOthr", "PLANG_TO_LANGUAGE_OTHR", Elem::U16, 256, Store::Source),
    array(ULSCRIPT, "kULScriptToRtype", "ULSCRIPT_TO_RTYPE", Elem::U8, 102, Store::Source),
    array(ULSCRIPT, "kULScriptToDefaultLang", "ULSCRIPT_TO_DEFAULT_LANG", Elem::U16, 102, Store::Source),
    array(CLDUTIL_SHARED, "kLgProbV2Tbl", "LG_PROB_V2", Elem::U8, 240 * 8, Store::Source),
    array(CLDUTIL_SHARED, "kLgProbV2TblBackmap", "LG_PROB_V2_BACKMAP", Elem::U8, 13, Store::Source),
    array(CLDUTIL_SHARED_CC, "kWordMask0", "WORD_MASK0", Elem::U32, 4, Store::Source),
    array(CLDUTIL_SHARED, "kAdvanceOneCharButSpace", "ADVANCE_ONE_CHAR_BUT_SPACE", Elem::U8, 256, Store::Source),
    array(CLDUTIL_SHARED, "kAdvanceOneCharSpaceVowel", "ADVANCE_ONE_CHAR_SPACE_VOWEL", Elem::U8, 256, Store::Source),
    array(STATE_TABLE, "kUTF8LenTbl", "UTF8_LEN", Elem::U8, 256, Store::Source),
    array(CLDUTIL, "kAdvanceOneChar", "ADVANCE_ONE_CHAR", Elem::U8, 256, Store::Source),
    // Subscripted by Language, ENGLISH through HAWAIIAN.
    choice_array(DETECT_IMPL, "kClosestAltLanguage", "CLOSEST_ALT_LANGUAGE", Elem::U16, 165),
];

#[rustfmt::skip]
const SCALARS: &[ScalarSpec] = &[
    scalar(QUAD, "kQuad0122Size", "QUAD_SIZE", Elem::U32),
    scalar(QUAD, "kQuad0122KeyMask", "QUAD_KEY_MASK", Elem::U32),
    scalar(QUAD, "kQuad0122SizeOne", "QUAD_SIZE_ONE", Elem::U32),
    scalar(QUAD, "kQuad0122_2Size", "QUAD2_SIZE", Elem::U32),
    scalar(QUAD, "kQuad0122_2KeyMask", "QUAD2_KEY_MASK", Elem::U32),
    scalar(QUAD, "kQuad0122_2SizeOne", "QUAD2_SIZE_ONE", Elem::U32),
    scalar(DELTA_OCTA, "kDeltaOcta0122Size", "DELTA_OCTA_SIZE", Elem::U32),
    scalar(DELTA_OCTA, "kDeltaOcta0122KeyMask", "DELTA_OCTA_KEY_MASK", Elem::U32),
    scalar(DELTA_OCTA, "kDeltaOcta0122SizeOne", "DELTA_OCTA_SIZE_ONE", Elem::U32),
    scalar(DISTINCT_OCTA, "kDistinctOcta0122Size", "DISTINCT_OCTA_SIZE", Elem::U32),
    scalar(DISTINCT_OCTA, "kDistinctOcta0122KeyMask", "DISTINCT_OCTA_KEY_MASK", Elem::U32),
    scalar(DISTINCT_OCTA, "kDistinctOcta0122SizeOne", "DISTINCT_OCTA_SIZE_ONE", Elem::U32),
    scalar(CJK_DELTA_BI, "kCjkDeltaBiSize", "CJK_DELTA_BI_SIZE", Elem::U32),
    scalar(CJK_DELTA_BI, "kCjkDeltaBiKeyMask", "CJK_DELTA_BI_KEY_MASK", Elem::U32),
    scalar(CJK_DELTA_BI, "kCjkDeltaBiSizeOne", "CJK_DELTA_BI_SIZE_ONE", Elem::U32),
    scalar(CJK_COMPAT, "kCompatTableSize", "CJK_COMPAT_SIZE", Elem::U32),
    scalar(CJK_COMPAT, "kCompatTableKeyMask", "CJK_COMPAT_KEY_MASK", Elem::U32),
    scalar(CJK_COMPAT, "kCompatTableSizeOne", "CJK_COMPAT_SIZE_ONE", Elem::U32),
    scalar(DISTINCT_BI, "kDistinctBiTableSize", "DISTINCT_BI_SIZE", Elem::U32),
    scalar(DISTINCT_BI, "kDistinctBiTableKeyMask", "DISTINCT_BI_KEY_MASK", Elem::U32),
    scalar(DISTINCT_BI, "kDistinctBiTableSizeOne", "DISTINCT_BI_SIZE_ONE", Elem::U32),
    scalar(CJK_UNI, "cld_generated_CjkUni_STATE0", "CJK_UNI_STATE0", Elem::U32),
    scalar(CJK_UNI, "cld_generated_CjkUni_STATE0_SIZE", "CJK_UNI_STATE0_SIZE", Elem::U32),
    scalar(CJK_UNI, "cld_generated_CjkUni_SHIFT", "CJK_UNI_SHIFT", Elem::U32),
    scalar(SCRIPT_NUM, "utf8prop_lettermarkscriptnum_STATE0", "SCRIPT_NUM_STATE0", Elem::U32),
    scalar(SCRIPT_NUM, "utf8prop_lettermarkscriptnum_SHIFT", "SCRIPT_NUM_SHIFT", Elem::U32),
    scalar(LOWER, "utf8repl_lettermarklower_STATE0", "LOWER_STATE0", Elem::U32),
    scalar(LOWER, "utf8repl_lettermarklower_STATE0_SIZE", "LOWER_STATE0_SIZE", Elem::U32),
    scalar(LOWER, "utf8repl_lettermarklower_SHIFT", "LOWER_SHIFT", Elem::U32),
    scalar(SCAN_NOT, "utf8scannot_lettermarkspecial_STATE0", "SCAN_NOT_STATE0", Elem::U32),
    scalar(SCAN_NOT, "utf8scannot_lettermarkspecial_STATE0_SIZE", "SCAN_NOT_STATE0_SIZE", Elem::U32),
    scalar(SCAN_NOT, "utf8scannot_lettermarkspecial_SHIFT", "SCAN_NOT_SHIFT", Elem::U32),
    scalar(SCAN_NOT, "utf8scannot_lettermarkspecial_LOSUB", "SCAN_NOT_LOSUB", Elem::U32),
    scalar(SCAN_NOT, "utf8scannot_lettermarkspecial_HIADD", "SCAN_NOT_HIADD", Elem::U32),
];

const STRINGS: &[StringSpec] = &[StringSpec {
    file: LANGUAGE,
    c_name: "kLanguageToCode",
    rust_name: "LANGUAGE_TO_CODE",
    len: 614,
}];

/// Everything to convert, as one value, so a test can pass a small one.
pub struct Spec {
    /// Headers whose enums give the names used inside the tables.
    pub enum_headers: &'static [&'static str],
    pub enums: &'static [EnumSpec],
    pub arrays: &'static [ArraySpec],
    pub scalars: &'static [ScalarSpec],
    pub strings: &'static [StringSpec],
}

/// The tables lgate embeds.
pub const CLD2: Spec = Spec {
    enum_headers: ENUM_HEADERS,
    enums: ENUMS,
    arrays: ARRAYS,
    scalars: SCALARS,
    strings: STRINGS,
};

impl Spec {
    /// Every file the arrays, scalars and strings come from, each once, in the
    /// order first named.
    pub fn source_files(&self) -> Vec<&'static str> {
        let named = self
            .arrays
            .iter()
            .map(|a| a.file)
            .chain(self.scalars.iter().map(|s| s.file))
            .chain(self.strings.iter().map(|s| s.file));
        unique(named)
    }

    /// Every file the output takes data from: the source files, then the headers
    /// that define the emitted enums.
    pub fn notice_files(&self) -> Vec<&'static str> {
        let named = self.source_files().into_iter();
        unique(named.chain(self.enum_headers.iter().copied()))
    }
}

fn unique(named: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    let mut files: Vec<&'static str> = Vec::new();
    for file in named {
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

impl Elem {
    pub fn width(self) -> usize {
        match self {
            Elem::U8 => 1,
            Elem::U16 | Elem::I16 => 2,
            Elem::U32 => 4,
        }
    }

    pub fn rust_type(self) -> &'static str {
        match self {
            Elem::U8 => "u8",
            Elem::U16 => "u16",
            Elem::I16 => "i16",
            Elem::U32 => "u32",
        }
    }

    fn is_unsigned(self) -> bool {
        matches!(self, Elem::U8 | Elem::U16 | Elem::U32)
    }

    /// The value as stored in an element of this type. C++ stores a negative
    /// literal in an unsigned element modulo 2^bits (cld_generated_CjkUni holds
    /// -14 and -30 in a uint8 array), so those wrap the same way here.
    pub fn normalize(self, value: i64) -> Result<i64, String> {
        let bits = self.width() as u32 * 8;
        let (min, max) = if self.is_unsigned() {
            (-(1i64 << (bits - 1)), (1i64 << bits) - 1)
        } else {
            (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1)
        };
        if !(min..=max).contains(&value) {
            return Err(format!(
                "value {value} does not fit in {}",
                self.rust_type()
            ));
        }
        if self.is_unsigned() {
            return Ok(value.rem_euclid(1i64 << bits));
        }
        Ok(value)
    }

    pub fn push_le(self, value: i64, out: &mut Vec<u8>) -> Result<(), String> {
        let bytes = self.normalize(value)?.to_le_bytes();
        out.extend_from_slice(&bytes[..self.width()]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_keeps_the_first_of_each_name_in_order() {
        assert_eq!(
            unique(["b", "a", "b", "c", "a"].into_iter()),
            ["b", "a", "c"]
        );
    }

    #[test]
    fn notice_files_cover_every_source_file_and_every_enum_header_once() {
        let notices = CLD2.notice_files();
        for file in CLD2
            .source_files()
            .into_iter()
            .chain(ENUM_HEADERS.iter().copied())
        {
            assert!(notices.contains(&file), "{file}");
        }
        assert_eq!(notices, unique(notices.iter().copied()));
    }

    #[test]
    fn negative_values_in_unsigned_elements_wrap_as_in_cpp() {
        assert_eq!(Elem::U8.normalize(-14), Ok(242));
        assert_eq!(Elem::U16.normalize(-1), Ok(65535));
        assert_eq!(Elem::U32.normalize(-1), Ok(0xFFFF_FFFF));
    }

    #[test]
    fn signed_elements_keep_their_values() {
        assert_eq!(Elem::I16.normalize(-32768), Ok(-32768));
        assert_eq!(Elem::I16.normalize(32767), Ok(32767));
    }

    #[test]
    fn values_that_do_not_fit_the_element_are_an_error() {
        let cases = [
            (Elem::U8, 256, "value 256 does not fit in u8"),
            (Elem::U8, -129, "value -129 does not fit in u8"),
            (Elem::I16, 32768, "value 32768 does not fit in i16"),
            (Elem::U32, 1 << 32, "value 4294967296 does not fit in u32"),
        ];
        for (elem, value, error) in cases {
            assert_eq!(elem.normalize(value), Err(error.to_string()));
        }
    }

    #[test]
    fn push_le_writes_the_element_width_in_little_endian() {
        let mut out = Vec::new();
        Elem::U32.push_le(0x0102_0304, &mut out).unwrap();
        Elem::U16.push_le(-2, &mut out).unwrap();
        Elem::U8.push_le(7, &mut out).unwrap();
        Elem::I16.push_le(-2, &mut out).unwrap();
        assert_eq!(out, [4, 3, 2, 1, 0xFE, 0xFF, 7, 0xFE, 0xFF]);
    }

    #[test]
    fn push_le_refuses_a_value_that_does_not_fit() {
        let mut out = Vec::new();
        assert!(Elem::U8.push_le(300, &mut out).is_err());
        assert!(out.is_empty());
    }
}
