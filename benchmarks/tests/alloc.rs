use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use miniwire::prelude::*;
use miniwire_benchmarks::fixtures::{
    LARGE_BYTES_MSG, LARGE_MSG, LargeMsg, RX_BUF_LEN, SMALL_MSG, SmallMsg, TX_BUF_LEN,
};
use miniwire_benchmarks::{rx, tx};
use zerocopy::{Immutable, IntoBytes, TryFromBytes};

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromBytes, IntoBytes, Immutable)]
#[repr(C)]
struct FrameMeta {
    version: u8,
    kind:    u8,
    channel: [u8; 2],
}

struct CountingAlloc;

thread_local! {
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = TRACKING.try_with(|t| {
            if t.get() {
                t.set(false);
                let _ = ALLOCS.try_with(|a| a.set(a.get() + 1));
                t.set(true);
            }
        });
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn assert_zero_allocs(name: &str, f: impl FnOnce()) {
    ALLOCS.with(|a| a.set(0));
    TRACKING.with(|t| t.set(true));
    f();
    TRACKING.with(|t| t.set(false));
    let count = ALLOCS.with(Cell::get);
    assert_eq!(count, 0, "{name} performed {count} heap allocations");
}

#[test]
fn zero_alloc_roundtrip_all_features() {
    let mut tx = [0u8; TX_BUF_LEN];
    let mut rx = [0u8; RX_BUF_LEN];
    let meta = FrameMeta { version: 1, kind: 2, channel: 7u16.to_le_bytes() };

    assert_zero_allocs("small msg TX+RX (Cobs + CRC32 + Le<u16> + Zerocopy + Postcard)", || {
        let len = tx::PIPELINE_ENCODER
            .frame(&mut tx, |w| {
                w.header(&Le(7u16))?;
                w.header(&Zerocopy(meta))?;
                w.payload(&Postcard, &SMALL_MSG)
            })
            .expect("tx fits");

        rx::miniwire_with(&tx[..len], &mut rx, |ch, rest| {
            let (hdr, body) = rest.split_header::<Zerocopy<FrameMeta>>().expect("meta");
            let msg: SmallMsg<'_> = body.decode(&Postcard).expect("payload");
            assert_eq!(ch, 7);
            assert_eq!(hdr.into_inner(), meta);
            assert_eq!(msg, SMALL_MSG);
        });
    });

    assert_zero_allocs("large msg TX+RX (Cobs + CRC32 + Le<u16> + Postcard)", || {
        let len = tx::miniwire(42, &LARGE_MSG, &mut tx);
        rx::miniwire_with(&tx[..len], &mut rx, |ch, body| {
            let msg: LargeMsg<'_> = body.decode(&Postcard).expect("payload");
            assert_eq!(ch, 42);
            assert_eq!(msg, LARGE_MSG);
        });
    });
}

#[test]
fn tx_baselines_match_miniwire_wire_bytes() {
    let mut mw = [0u8; TX_BUF_LEN];
    let mut naive = [0u8; TX_BUF_LEN];
    let mut fused = [0u8; TX_BUF_LEN];
    let mut scratch = [0u8; RX_BUF_LEN];

    let mw_len = tx::miniwire(1, &SMALL_MSG, &mut mw);
    let naive_len = tx::two_pass(1, &SMALL_MSG, &mut scratch, &mut naive);
    let fused_len = tx::opt_fused(1, &SMALL_MSG, &mut fused);
    assert_eq!(&mw[..mw_len], &naive[..naive_len]);
    assert_eq!(&mw[..mw_len], &fused[..fused_len]);

    let mw_len = tx::miniwire(1, &LARGE_MSG, &mut mw);
    let naive_len = tx::two_pass(1, &LARGE_MSG, &mut scratch, &mut naive);
    let fused_len = tx::opt_fused(1, &LARGE_MSG, &mut fused);
    assert_eq!(&mw[..mw_len], &naive[..naive_len]);
    assert_eq!(&mw[..mw_len], &fused[..fused_len]);

    let mut mw_bytes = [0u8; TX_BUF_LEN];
    let bytes_len = tx::miniwire(1, &LARGE_BYTES_MSG, &mut mw_bytes);
    let bytes_fused_len = tx::opt_fused(1, &LARGE_BYTES_MSG, &mut fused);
    assert_eq!(&mw_bytes[..bytes_len], &mw[..mw_len]);
    assert_eq!(&mw_bytes[..bytes_len], &fused[..bytes_fused_len]);

    let t16_len = tx::miniwire_t16(1, &LARGE_MSG, &mut mw_bytes);
    let t16_naive_len = tx::two_pass_t16(1, &LARGE_MSG, &mut scratch, &mut naive);
    let t16_opt_len = tx::opt_two_pass_t16(1, &LARGE_MSG, &mut scratch, &mut fused);
    assert_eq!(&mw_bytes[..t16_len], &mw[..mw_len]);
    assert_eq!(&mw_bytes[..t16_len], &naive[..t16_naive_len]);
    assert_eq!(&mw_bytes[..t16_len], &fused[..t16_opt_len]);
}
