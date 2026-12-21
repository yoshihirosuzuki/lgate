//! Lines that record the steps of the detector, in the format of the C++
//! trace program used while porting, so tests can compare the two step by
//! step. Outside tests the lines are never made. The C++ program is not
//! kept here (see the documentation of the `cld2` module).

#[cfg(test)]
use std::cell::RefCell;

#[cfg(test)]
thread_local! {
    static SINK: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Records the line `make` returns, when a test is collecting lines.
#[inline]
pub(crate) fn line(make: impl FnOnce() -> String) {
    #[cfg(test)]
    SINK.with(|sink| {
        if let Some(out) = sink.borrow_mut().as_mut() {
            out.push_str(&make());
            out.push('\n');
        }
    });
    #[cfg(not(test))]
    drop(make);
}

/// Runs `f` and returns the lines it recorded.
#[cfg(test)]
pub(crate) fn collect(f: impl FnOnce()) -> String {
    SINK.with(|sink| *sink.borrow_mut() = Some(String::new()));
    f();
    SINK.with(|sink| sink.borrow_mut().take().unwrap_or_default())
}

/// The FNV-1a 64 offset basis: the hash of no bytes.
pub(crate) const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64 of `bytes`, which the lines use to stand for long values.
pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    fnv1a64_from(FNV_START, bytes)
}

/// FNV-1a 64 of the bytes already hashed into `hash`, followed by `bytes`.
pub(crate) fn fnv1a64_from(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}
