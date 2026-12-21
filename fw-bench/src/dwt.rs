//! Bare-metal ARMv7-M / ARMv7E-M CoreSight `DWT.CYCCNT` helper (no HAL required).
//!
//! Cortex-M0/M0+ lacks `DWT.CYCCNT`, and QEMU does not model real cycle counts or wait states.

const DEMCR: *mut u32 = 0xE000_EDFC as *mut u32;
const DWT_CTRL: *mut u32 = 0xE000_1000 as *mut u32;
const DWT_CYCCNT: *mut u32 = 0xE000_1004 as *mut u32;

const DEMCR_TRCENA: u32 = 1 << 24;
const DWT_CTRL_CYCCNTENA: u32 = 1 << 0;

/// Enables `DCB.DEMCR.TRCENA` and starts `DWT.CYCCNT`.
///
/// # Safety
///
/// Must only be called on ARMv7-M / ARMv7E-M / ARMv8-M Mainline targets implementing DWT.
#[inline]
pub unsafe fn init() {
    // SAFETY: Fixed CoreSight PPB registers on ARMv7-M / ARMv7E-M / ARMv8-M Mainline.
    unsafe {
        DEMCR.write_volatile(DEMCR.read_volatile() | DEMCR_TRCENA);
        DWT_CYCCNT.write_volatile(0);
        DWT_CTRL.write_volatile(DWT_CTRL.read_volatile() | DWT_CTRL_CYCCNTENA);
    }
}

/// Reads `DWT.CYCCNT`.
#[inline]
pub fn now() -> u32 {
    // SAFETY: Reading `DWT.CYCCNT` has no side effects once DWT is enabled.
    unsafe { DWT_CYCCNT.read_volatile() }
}

/// Measures elapsed CPU cycles for a single call to `f` (handles one 32-bit wrap).
#[inline(never)]
pub fn measure<R>(f: impl FnOnce() -> R) -> (R, u32) {
    let start = now();
    let result = core::hint::black_box(f());
    (result, now().wrapping_sub(start))
}
