//! What the tests that compare the Rust code with C++ programs over
//! pseudo-random inputs share with those programs: the same pseudo-random
//! numbers, and the same way of feeding results into an FNV-1a 64 hash.

pub(crate) use super::trace::FNV_START;
use super::trace::fnv1a64_from;

/// The pseudo-random numbers of the C++ programs:
/// `x = x * 1103515245 + 12345` from `x = 1`.
pub(crate) struct Lcg(u32);

impl Lcg {
    pub(crate) fn new() -> Self {
        Lcg(1)
    }

    /// `(x >> 16) & 0x7fff` of the next `x`.
    pub(crate) fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12345);
        ((self.0 >> 16) & 0x7fff) as usize
    }
}

/// Feeds the low `bytes` bytes of `value` into `hash`, lowest first.
pub(crate) fn feed(hash: &mut u64, value: u64, bytes: usize) {
    *hash = fnv1a64_from(*hash, &value.to_le_bytes()[..bytes]);
}
