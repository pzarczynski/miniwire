//! Stack watermark helper for on-target peak stack measurement without nightly flags.

/// Sentinel word written to unused stack slots.
pub const WATERMARK: u32 = 0xA5A5_A5A5;

/// Fills `buf` with [`WATERMARK`] before invoking the routine under test.
#[inline(never)]
pub fn paint(buf: &mut [u32]) {
    for slot in buf {
        // SAFETY: `slot` is an aligned, uniquely borrowed word in `buf`.
        unsafe { core::ptr::write_volatile(slot, WATERMARK) };
    }
}

/// Returns touched bytes in a descending stack slice previously passed to [`paint`].
#[inline(never)]
pub fn high_water_bytes(buf: &[u32]) -> usize {
    let untouched = buf
        .iter()
        .take_while(|&&word| {
            // SAFETY: Volatile read of initialized watermark storage.
            unsafe { core::ptr::read_volatile(&word) == WATERMARK }
        })
        .count();
    (buf.len() - untouched) * core::mem::size_of::<u32>()
}
