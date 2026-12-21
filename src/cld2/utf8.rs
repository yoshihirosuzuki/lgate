// The UTF-8 state machines of CLD2: looking up a property of one character,
// scanning until the table stops, and replacing characters (CLD2 uses it to
// lowercase).
//
// Rewritten in Rust from the C++ CLD2 (utf8statetable.cc and
// utf8statetable.h), keeping its behavior. Those files carry the following
// notices:
//
// utf8statetable.cc: Copyright 2013 Google Inc. All Rights Reserved.
// utf8statetable.h: Copyright 2013 Google Inc. All Rights Reserved.
// utf8statetable.h: Author: dsites@google.com (Dick Sites)
//
// and this license paragraph:
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use super::tables::{self, exit_reason};

const EXIT_ILLEGAL_STRUCTURE: i32 = exit_reason::kExitIllegalStructure as i32;
const EXIT_OK: i32 = exit_reason::kExitOK as i32;
const EXIT_DO_AGAIN: i32 = exit_reason::kExitDoAgain as i32;
const EXIT_DST_SPACE_FULL: i32 = exit_reason::kExitDstSpaceFull as i32;
const EXIT_REPLACE_OFFSET2: i32 = exit_reason::kExitReplaceOffset2 as i32;

/// Bit in a remap entry's delete_bytes: a next state follows the
/// replacement text.
const REPLACE_AND_RESUME_FLAG: u16 = 0x80;
/// Bit in a remap entry's add_bytes: this entry is for plain text and the
/// next one is for HTML.
const HTML_PLAINTEXT_FLAG: u16 = 0x80;

/// The C++ `UTF8StateMachineObj`, for tables with one-byte entries. Fields
/// the C++ functions never read for a table are left 0 or empty here.
pub(crate) struct StateMachine {
    state0: u32,
    state0_size: u32,
    entry_shift: u32,
    losub: u32,
    hiadd: u32,
    state_table: &'static [u8],
    /// The C++ `RemapEntry` array, three elements per entry:
    /// delete_bytes, add_bytes, bytes_offset.
    remap_base: &'static [u16],
    remap_string: &'static [u8],
    fast_state: &'static [u8],
}

/// The C++ `UTF8StateMachineObj_2`, for tables with two-byte entries. Only
/// the fields `UTF8GenericPropertyTwoByte` reads.
pub(crate) struct StateMachine2 {
    state0: u32,
    entry_shift: u32,
    /// `u16` elements, stored as bytes.
    state_table: &'static [u8],
}

/// `cld_generated_CjkUni_obj`: the CJK unigram properties.
pub(crate) static CJK_UNI: StateMachine = StateMachine {
    state0: tables::CJK_UNI_STATE0,
    state0_size: tables::CJK_UNI_STATE0_SIZE,
    entry_shift: tables::CJK_UNI_SHIFT,
    losub: 0,
    hiadd: 0,
    state_table: tables::CJK_UNI_STATES,
    remap_base: &[],
    remap_string: &[],
    fast_state: &[],
};

/// `utf8repl_lettermarklower_obj`: lowercases letters.
pub(crate) static LOWER: StateMachine = StateMachine {
    state0: tables::LOWER_STATE0,
    state0_size: tables::LOWER_STATE0_SIZE,
    entry_shift: tables::LOWER_SHIFT,
    losub: 0,
    hiadd: 0,
    state_table: tables::LOWER_STATES,
    remap_base: &tables::LOWER_REMAP_BASE,
    remap_string: &tables::LOWER_REMAP_STRING,
    fast_state: &[],
};

/// `utf8scannot_lettermarkspecial_obj`: stops at a letter, a mark, or one of
/// `<`, `>`, `&`.
pub(crate) static SCAN_NOT: StateMachine = StateMachine {
    state0: tables::SCAN_NOT_STATE0,
    state0_size: tables::SCAN_NOT_STATE0_SIZE,
    entry_shift: tables::SCAN_NOT_SHIFT,
    losub: tables::SCAN_NOT_LOSUB,
    hiadd: tables::SCAN_NOT_HIADD,
    state_table: tables::SCAN_NOT_STATES,
    remap_base: &[],
    remap_string: &[],
    fast_state: &tables::SCAN_NOT_FAST,
};

/// `utf8prop_lettermarkscriptnum_obj`: the script number of each letter.
pub(crate) static SCRIPT_NUM: StateMachine2 = StateMachine2 {
    state0: tables::SCRIPT_NUM_STATE0,
    entry_shift: tables::SCRIPT_NUM_SHIFT,
    state_table: tables::SCRIPT_NUM_STATES,
};

/// What `UTF8GenericReplace` returns and sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Replaced {
    pub exit: i32,
    pub consumed: usize,
    pub filled: usize,
    pub changed: i32,
}

impl StateMachine {
    /// `InStateZero`: whether `tbl`, an index into the state table, is in
    /// the first state. The unsigned compare checks both ends at once.
    fn in_state_zero(&self, tbl: usize) -> bool {
        ((tbl as isize - self.state0 as isize) as u32) < self.state0_size
    }

    fn entry(&self, tbl: usize, c: usize) -> i32 {
        i32::from(self.state_table[tbl + c])
    }

    /// The state that entry value `e` leads to.
    fn next_state(&self, e: i32) -> usize {
        self.state0 as usize + ((e as usize) << self.entry_shift)
    }
}

/// `UTF8GenericPropertyBigOneByte`: the property of the character at the
/// start of `src`, and how many bytes the C++ function advances over.
/// `src` holds the `srclen` bytes the C++ caller passes. With no bytes it
/// returns 0 and does not advance; with an ill-formed start it returns 0 and
/// advances one byte.
pub(crate) fn property_big_one_byte(st: &StateMachine, src: &[u8]) -> (u8, usize) {
    let srclen = src.len();
    if srclen == 0 {
        return (0, 0);
    }
    let t = st.state_table;
    let tbl_0 = st.state0 as usize;
    let eshift = st.entry_shift;
    let c = src[0];
    if c < 0x80 {
        (t[tbl_0 + usize::from(c)], 1)
    } else if (c & 0xe0) == 0xc0 && srclen >= 2 {
        let e = usize::from(t[tbl_0 + usize::from(c)]);
        let tbl = tbl_0 + (e << eshift);
        (t[tbl + usize::from(src[1])], 2)
    } else if (c & 0xf0) == 0xe0 && srclen >= 3 {
        let e = usize::from(t[tbl_0 + usize::from(c)]);
        let tbl = tbl_0 + (e << (eshift + 4)); // 16x the range
        let tbl = relative_step(t, tbl, src[1], eshift);
        (t[tbl + usize::from(src[2])], 3)
    } else if (c & 0xf8) == 0xf0 && srclen >= 4 {
        let e = usize::from(t[tbl_0 + usize::from(c)]);
        let tbl = tbl_0 + (e << eshift);
        let e = usize::from(t[tbl + usize::from(src[1])]);
        let tbl = tbl_0 + (e << (eshift + 4)); // 16x the range
        let tbl = relative_step(t, tbl, src[2], eshift);
        (t[tbl + usize::from(src[3])], 4)
    } else {
        (0, 1)
    }
}

/// The C++ `Tbl = &Tbl[e << eshift]` where `e` is the entry for byte `b`
/// read as a signed byte, so the step can go backwards.
fn relative_step(t: &[u8], tbl: usize, b: u8, eshift: u32) -> usize {
    let e = isize::from(t[tbl + usize::from(b)] as i8);
    usize::try_from(tbl as isize + (e << eshift)).expect("state table step before the table")
}

/// `UTF8GenericPropertyTwoByte`: the property of the character at the start
/// of `src`, and how many bytes the C++ function advances over. The C++
/// function returns the two-byte entry cut to `uint8`, and so does this.
/// `src` is as for [`property_big_one_byte`].
pub(crate) fn property_two_byte(st: &StateMachine2, src: &[u8]) -> (u8, usize) {
    let srclen = src.len();
    if srclen == 0 {
        return (0, 0);
    }
    let tbl_0 = st.state0 as usize;
    let eshift = st.entry_shift;
    let at = |tbl: usize, b: u8| usize::from(tables::u16_at(st.state_table, tbl + usize::from(b)));
    let c = src[0];
    let (e, advance) = if c < 0x80 {
        (at(tbl_0, c), 1)
    } else if (c & 0xe0) == 0xc0 && srclen >= 2 {
        let e = at(tbl_0, c);
        (at(tbl_0 + (e << eshift), src[1]), 2)
    } else if (c & 0xf0) == 0xe0 && srclen >= 3 {
        let e = at(tbl_0, c);
        let e = at(tbl_0 + (e << eshift), src[1]);
        (at(tbl_0 + (e << eshift), src[2]), 3)
    } else if (c & 0xf8) == 0xf0 && srclen >= 4 {
        let e = at(tbl_0, c);
        let e = at(tbl_0 + (e << eshift), src[1]);
        let e = at(tbl_0 + (e << eshift), src[2]);
        (at(tbl_0 + (e << eshift), src[3]), 4)
    } else {
        (0, 1)
    };
    (e as u8, advance)
}

/// `UTF8GenericScan`: scans `src` in whole characters until the table
/// stops. Returns the exit reason and the number of bytes scanned.
pub(crate) fn generic_scan(st: &StateMachine, src: &[u8]) -> (i32, usize) {
    let len = src.len() as isize;
    if len == 0 {
        return (EXIT_OK, 0);
    }
    let srclimit = len;
    let srclimit8 = len - 7;
    let tbl_0 = st.state0 as usize;
    let fast = st.fast_state;
    let at = |i: isize| src[i as usize];
    let load32 = |i: isize| {
        let i = i as usize;
        u32::from_le_bytes([src[i], src[i + 1], src[i + 2], src[i + 3]])
    };
    let mut s: isize = 0;
    loop {
        let mut e: i32 = 0;
        // Groups of 8 bytes that all leave the state unchanged.
        while s < srclimit8 {
            let s0123 = load32(s);
            let s4567 = load32(s + 4);
            s += 8;
            // A fast range check for all bytes in [losub..0x80-hiadd).
            let temp = s0123.wrapping_sub(st.losub)
                | s0123.wrapping_add(st.hiadd)
                | s4567.wrapping_sub(st.losub)
                | s4567.wrapping_add(st.hiadd);
            if (temp & 0x8080_8080) != 0 {
                let f = |i: isize| fast[usize::from(at(s - i))];
                if ((f(8) | f(7)) | (f(6) | f(5))) != 0 {
                    s -= 8;
                    break;
                }
                if ((f(4) | f(3)) | (f(2) | f(1))) != 0 {
                    s -= 4;
                    break;
                }
            }
        }
        // One byte at a time.
        let mut tbl = tbl_0;
        while s < srclimit {
            let c = usize::from(at(s));
            e = st.entry(tbl, c);
            s += 1;
            if e >= EXIT_ILLEGAL_STRUCTURE {
                break;
            }
            tbl = st.next_state(e);
        }
        if e >= EXIT_ILLEGAL_STRUCTURE {
            // Back up over exactly one byte of the rejected character, and
            // over the rest of it when it started earlier.
            s -= 1;
            if !st.in_state_zero(tbl) {
                s = back_over_continuation(src, s);
            }
        } else if !st.in_state_zero(tbl) {
            // Back up over a character cut off by the end.
            e = EXIT_ILLEGAL_STRUCTURE;
            s = back_over_continuation(src, s);
        } else {
            e = EXIT_OK;
        }
        if e == EXIT_DO_AGAIN {
            continue;
        }
        return (
            e,
            usize::try_from(s).expect("scan backed up before the start"),
        );
    }
}

/// The C++ `do {src--;} while ((src > isrc) && ((src[0] & 0xc0) == 0x80));`.
fn back_over_continuation(src: &[u8], mut s: isize) -> isize {
    loop {
        s -= 1;
        if !(s > 0 && (src[s as usize] & 0xc0) == 0x80) {
            return s;
        }
    }
}

/// `UTF8GenericReplace` for plain text (`is_plain_text` true) without an
/// offset map: copies `src` to `dst` in whole characters, doing the table's
/// replacements, until the table stops.
pub(crate) fn generic_replace(st: &StateMachine, src: &[u8], dst: &mut [u8]) -> Replaced {
    let mut total = Replaced {
        exit: 0,
        consumed: 0,
        filled: 0,
        changed: 0,
    };
    loop {
        let r = replace_internal(st, &src[total.consumed..], &mut dst[total.filled..]);
        total.consumed += r.consumed;
        total.filled += r.filled;
        total.changed += r.changed;
        total.exit = r.exit;
        if r.exit != EXIT_DO_AGAIN {
            return total;
        }
    }
}

/// `UTF8GenericReplaceInternal` for plain text without an offset map.
fn replace_internal(st: &StateMachine, src: &[u8], dst: &mut [u8]) -> Replaced {
    let n_entries = 1usize << st.entry_shift;
    let srclimit = src.len() as isize;
    let dstlimit = dst.len() as isize;
    let mut s: isize = 0;
    let mut d: isize = 0;
    let mut total_changed = 0;
    // Invariant during replacements: remaining dst size >= remaining src size.
    if (dstlimit - d) < (srclimit - s) {
        return Replaced {
            exit: EXIT_DST_SPACE_FULL,
            consumed: 0,
            filled: 0,
            changed: 0,
        };
    }
    let tbl_0 = st.state0 as usize;
    let t = st.state_table;
    let mut tbl = tbl_0;
    let mut e: i32 = 0;
    let mut c: usize = 0;
    // The C++ jumps back either to Do_state_table, which starts again from
    // the first state, or to Do_state_table_newe, which keeps the state.
    let mut from_first_state = true;
    loop {
        if from_first_state {
            tbl = tbl_0;
            e = 0;
            c = 0;
        }
        while s < srclimit {
            c = usize::from(src[s as usize]);
            e = st.entry(tbl, c);
            dst[d as usize] = c as u8;
            s += 1;
            d += 1;
            if e >= EXIT_ILLEGAL_STRUCTURE {
                break;
            }
            tbl = st.next_state(e);
        }
        if e < EXIT_ILLEGAL_STRUCTURE {
            if st.in_state_zero(tbl) {
                e = EXIT_OK;
            } else {
                // Back up over a character cut off by the end.
                e = EXIT_ILLEGAL_STRUCTURE;
                (s, d) = back_over_continuation_both(src, s, d);
            }
            break;
        }
        let set =
            |dst: &mut [u8], at: isize, k: usize| dst[at as usize] = t[tbl + c + n_entries * k];
        from_first_state = true;
        match e as u8 {
            exit_reason::kExitReplace31 => {
                // Delete 2 bytes, change 1.
                d -= 2;
                set(dst, d - 1, 1);
                total_changed += 1;
                continue;
            }
            exit_reason::kExitReplace32 => {
                // Delete 1 byte, change 2.
                d -= 1;
                set(dst, d - 2, 2);
                set(dst, d - 1, 1);
                total_changed += 1;
                continue;
            }
            exit_reason::kExitReplace21 => {
                // Delete 1 byte, change 1.
                d -= 1;
                set(dst, d - 1, 1);
                total_changed += 1;
                continue;
            }
            exit_reason::kExitReplace3 => {
                set(dst, d - 3, 3);
                set(dst, d - 2, 2);
                set(dst, d - 1, 1);
                total_changed += 1;
                continue;
            }
            exit_reason::kExitReplace2 => {
                set(dst, d - 2, 2);
                set(dst, d - 1, 1);
                total_changed += 1;
                continue;
            }
            exit_reason::kExitReplace1 => {
                set(dst, d - 1, 1);
                total_changed += 1;
                continue;
            }
            exit_reason::kExitReplace1S0 => {
                // The first state has 256 entries.
                dst[(d - 1) as usize] = t[tbl + c + 256];
                total_changed += 1;
                continue;
            }
            exit_reason::kExitReplaceOffset2
            | exit_reason::kExitSpecial
            | exit_reason::kExitReplaceOffset1 => {
                // A space-optimized table has multiples of 256 entries in
                // the first state and of n_entries in the others.
                let stride = if n_entries != 256 && st.in_state_zero(tbl) {
                    256
                } else {
                    n_entries
                };
                let mut offset = 0usize;
                if e == EXIT_REPLACE_OFFSET2 {
                    offset += usize::from(t[tbl + c + stride * 2]) << 8;
                }
                offset += usize::from(t[tbl + c + stride]);
                let entry = |field: usize| st.remap_base[3 * offset + field];
                let del_len = (entry(0) & !REPLACE_AND_RESUME_FLAG) as isize;
                // Plain text takes this entry even when the next one holds
                // another replacement for HTML (783-790).
                let add_len = (entry(1) & !HTML_PLAINTEXT_FLAG) as isize;
                let string_offset = usize::from(entry(2));
                let newdst = d - del_len + add_len;
                if (dstlimit - newdst) < (srclimit - s) {
                    // Won't fit; back up over this character.
                    e = EXIT_DST_SPACE_FULL;
                } else {
                    d -= del_len;
                    let (from, to) = (d as usize, (d + add_len) as usize);
                    dst[from..to].copy_from_slice(
                        &st.remap_string[string_offset..string_offset + (to - from)],
                    );
                    d += add_len;
                    total_changed += 1;
                    if (entry(0) & REPLACE_AND_RESUME_FLAG) != 0 {
                        // A next state follows the replacement string.
                        e = i32::from(st.remap_string[string_offset + add_len as usize]);
                        tbl = st.next_state(e);
                        from_first_state = false;
                        continue;
                    }
                    // The C++ stops here on kExitRejectAlt (823), which none
                    // of these three exits is. For kExitSpecial it also calls
                    // DoSpecialFixup, which changes nothing.
                    continue;
                }
            }
            _ => {}
        }
        // Back up over exactly one byte of the rejected character, and over
        // the rest of it when it started earlier.
        s -= 1;
        d -= 1;
        if !st.in_state_zero(tbl) {
            (s, d) = back_over_continuation_both(src, s, d);
        }
        break;
    }
    Replaced {
        exit: e,
        consumed: usize::try_from(s).expect("replace backed up before the start"),
        filled: usize::try_from(d).expect("replace backed up before the start"),
        changed: total_changed,
    }
}

/// The C++ `do {src--; dst--;} while ((src > isrc) && ((src[0] & 0xc0) == 0x80));`.
fn back_over_continuation_both(src: &[u8], mut s: isize, mut d: isize) -> (isize, isize) {
    loop {
        s -= 1;
        d -= 1;
        if !(s > 0 && (src[s as usize] & 0xc0) == 0x80) {
            return (s, d);
        }
    }
}

// The detector passes these functions whole characters of valid UTF-8 and
// room to write. Most of these tests reach the branches it therefore never
// takes; two check that the tables keep the remaining branches out of its
// reach. The expected values follow the lines of utf8statetable.cc named in
// each test.
#[cfg(test)]
mod tests {
    use super::*;

    const CUT_OFF: &[u8] = b"\xe3\x80"; // the first two bytes of 、

    #[test]
    fn property_lookups_of_no_bytes_give_0_and_advance_nothing() {
        // UTF8GenericPropertyBigOneByte 302-304, UTF8GenericPropertyTwoByte 393-395.
        assert_eq!(property_big_one_byte(&CJK_UNI, b""), (0, 0));
        assert_eq!(property_two_byte(&SCRIPT_NUM, b""), (0, 0));
    }

    #[test]
    fn property_lookups_of_an_ill_formed_start_give_0_and_advance_one_byte() {
        // The "Ill-formed" branches, 342-346 and 433-437.
        for src in [b"\x80".as_slice(), CUT_OFF] {
            assert_eq!(property_big_one_byte(&CJK_UNI, src), (0, 1), "{src:x?}");
            assert_eq!(property_two_byte(&SCRIPT_NUM, src), (0, 1), "{src:x?}");
        }
    }

    #[test]
    fn a_scan_of_no_bytes_stops_at_once() {
        // UTF8GenericScan 501.
        assert_eq!(generic_scan(&SCAN_NOT, b""), (EXIT_OK, 0));
    }

    #[test]
    fn a_scan_that_ends_inside_a_character_backs_up_to_its_start() {
        // UTF8GenericScan 566-569.
        assert_eq!(
            generic_scan(&SCAN_NOT, CUT_OFF),
            (EXIT_ILLEGAL_STRUCTURE, 0)
        );
    }

    #[test]
    fn a_replacement_with_less_room_than_text_writes_nothing() {
        // UTF8GenericReplaceInternal 664-670.
        let mut dst = [0u8; 1];
        let got = generic_replace(&LOWER, b"AB", &mut dst);
        let nothing = Replaced {
            exit: EXIT_DST_SPACE_FULL,
            consumed: 0,
            filled: 0,
            changed: 0,
        };
        assert_eq!(got, nothing);
    }

    #[test]
    fn a_replacement_that_ends_inside_a_character_backs_up_to_its_start() {
        // UTF8GenericReplaceInternal 864-868, after lowercasing the A.
        let mut src = b"A".to_vec();
        src.extend_from_slice(CUT_OFF);
        let mut dst = [0u8; 8];
        let got = generic_replace(&LOWER, &src, &mut dst);
        let lowered_a = Replaced {
            exit: EXIT_ILLEGAL_STRUCTURE,
            consumed: 1,
            filled: 1,
            changed: 1,
        };
        assert_eq!(got, lowered_a);
        assert_eq!(dst[0], b'a');
    }

    #[test]
    fn every_character_lowercased_alone_ends_at_the_first_state() {
        // UTF8GenericReplaceInternal reads one byte at a time, starts again
        // at the first state after a replacement (goto Do_state_table), and
        // reports kExitIllegalStructure when the text ends outside the
        // first-state range (864-868). The walk below checks that each
        // character ends at the first state itself, not only in that range.
        // So in valid UTF-8 each character starts at the first state and goes
        // the way it goes alone, and a branch no character takes alone is
        // taken by no text.
        let state0 = LOWER.state0 as usize;
        let mut buf = [0u8; 4];
        let mut dst = [0u8; 16];
        for c in (0..=0x10_ffff).filter_map(char::from_u32) {
            let bytes = c.encode_utf8(&mut buf).as_bytes();
            let lowered = generic_replace(&LOWER, bytes, &mut dst);
            assert_eq!(
                (lowered.exit, lowered.consumed),
                (EXIT_OK, bytes.len()),
                "{c:?}"
            );
            let mut tbl = state0;
            for &b in bytes {
                let e = LOWER.entry(tbl, usize::from(b));
                tbl = if e >= EXIT_ILLEGAL_STRUCTURE {
                    state0
                } else {
                    LOWER.next_state(e)
                };
            }
            assert_eq!(tbl, state0, "{c:?}");
        }
    }

    #[test]
    fn the_scan_table_never_asks_to_scan_again() {
        // No byte of the table is kExitDoAgain, so UTF8GenericScan never
        // goes back to its fast loop (575-577).
        assert!(!SCAN_NOT.state_table.contains(&exit_reason::kExitDoAgain));
    }

    #[test]
    fn a_replacement_stops_before_a_byte_that_cannot_be_in_utf8() {
        // UTF8GenericReplaceInternal 846-859: 0xff is rejected in the first
        // state, so only that byte is backed over.
        let mut dst = [0u8; 8];
        let got = generic_replace(&LOWER, b"a\xff", &mut dst);
        assert_ne!(got.exit, EXIT_OK);
        assert_eq!((got.consumed, got.filled), (1, 1));
    }

    #[test]
    fn a_replacement_stops_before_a_character_cut_by_another() {
        // UTF8GenericReplaceInternal 846-863: the A cannot follow the first
        // byte of a three-byte character, so the whole character is backed over.
        let mut dst = [0u8; 8];
        let got = generic_replace(&LOWER, b"a\xe3A", &mut dst);
        assert_ne!(got.exit, EXIT_OK);
        assert_eq!((got.consumed, got.filled), (1, 1));
    }

    #[test]
    fn a_replacement_that_grows_past_the_room_left_backs_up_to_its_start() {
        // UTF8GenericReplaceInternal 794-798, then 857-863: Ⱥ (2 bytes)
        // lowercases to ⱥ (3 bytes), which needs one byte more than 2.
        let mut dst = [0u8; 2];
        let got = generic_replace(&LOWER, "Ⱥ".as_bytes(), &mut dst);
        let nothing = Replaced {
            exit: EXIT_DST_SPACE_FULL,
            consumed: 0,
            filled: 0,
            changed: 0,
        };
        assert_eq!(got, nothing);
        let mut dst = [0u8; 3];
        let got = generic_replace(&LOWER, "Ⱥ".as_bytes(), &mut dst);
        let lowered = Replaced {
            exit: EXIT_OK,
            consumed: 2,
            filled: 3,
            changed: 1,
        };
        assert_eq!(got, lowered);
        assert_eq!(&dst, "ⱥ".as_bytes());
    }
}
