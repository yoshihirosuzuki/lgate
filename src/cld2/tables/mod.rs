//! The CLD2 tables (`generated.rs`, written by tools/cld2-tablegen) and
//! readers for the tables stored as bytes.
//!
//! A table stored as bytes holds the elements of the C++ array in order,
//! each in little-endian, as the comment above it in `generated.rs` says.

// Kept as the converter writes it: a test compares it with the converter's
// output byte for byte.
#[rustfmt::skip]
mod generated;

pub(crate) use generated::*;

/// Element `i` of a table of `u16` stored as bytes.
pub(crate) fn u16_at(bytes: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]])
}

/// Element `i` of a table of `u32` stored as bytes.
pub(crate) fn u32_at(bytes: &[u8], i: usize) -> u32 {
    let at = 4 * i;
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn u16_at_reads_little_endian_pairs() {
        let bytes = [0x34, 0x12, 0xff, 0x00];
        assert_eq!(u16_at(&bytes, 0), 0x1234);
        assert_eq!(u16_at(&bytes, 1), 0x00ff);
    }

    #[test]
    fn u32_at_reads_little_endian_quads() {
        let bytes = [0x78, 0x56, 0x34, 0x12, 0x01, 0x00, 0x00, 0x80];
        assert_eq!(u32_at(&bytes, 0), 0x1234_5678);
        assert_eq!(u32_at(&bytes, 1), 0x8000_0001);
    }
}
