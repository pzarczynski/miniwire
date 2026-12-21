//! Minimal `#![no_std] #![no_main]` Cortex-M4F ELF linking one feature-selected pipeline.

#![no_std]
#![no_main]

#[cfg(any(
    feature = "cobs-in-place",
    feature = "cobs-stream",
    feature = "cobs-crate",
    feature = "cobs-corncobs",
    feature = "tx-in-place",
    feature = "tx-stream",
    feature = "tx-naive",
    feature = "rx-miniwire",
    feature = "rx-naive",
    feature = "rx-corncobs",
))]
use core::hint::black_box;
use core::panic::PanicInfo;

#[cfg(any(
    feature = "cobs-in-place",
    feature = "cobs-stream",
    feature = "cobs-crate",
    feature = "cobs-corncobs",
    feature = "tx-in-place",
    feature = "tx-stream",
    feature = "tx-naive",
    feature = "rx-miniwire",
    feature = "rx-naive",
    feature = "rx-corncobs",
))]
use miniwire_fw_bench::fixtures;

#[panic_handler]
fn panic(_info: &PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[unsafe(link_section = ".vector_table.reset_vector")]
#[unsafe(no_mangle)]
pub static RESET_VECTOR: extern "C" fn() -> ! = reset;

#[unsafe(no_mangle)]
pub extern "C" fn reset() -> ! {
    #[cfg(any(
        feature = "cobs-in-place",
        feature = "cobs-stream",
        feature = "cobs-crate",
        feature = "cobs-corncobs",
        feature = "tx-in-place",
        feature = "tx-stream",
        feature = "tx-naive",
        feature = "rx-miniwire",
        feature = "rx-naive",
        feature = "rx-corncobs",
    ))]
    #[allow(unused_mut)]
    let mut tx_buf = [0u8; fixtures::TX_BUF_LEN];
    #[cfg(any(
        feature = "cobs-in-place",
        feature = "cobs-stream",
        feature = "cobs-crate",
        feature = "cobs-corncobs",
        feature = "rx-miniwire",
        feature = "rx-naive",
        feature = "rx-corncobs",
    ))]
    let mut rx_buf = [0u8; fixtures::RX_BUF_LEN];

    #[cfg(feature = "cobs-in-place")]
    {
        let n = miniwire_fw_bench::cobs::encode_in_place(
            black_box(&fixtures::SMALL_MIXED),
            black_box(&mut tx_buf),
        );
        black_box(miniwire_fw_bench::cobs::decode_miniwire(
            black_box(&tx_buf[..n]),
            black_box(&mut rx_buf),
        ));
    }

    #[cfg(feature = "cobs-stream")]
    {
        let n = miniwire_fw_bench::cobs::encode_stream(
            black_box(&fixtures::SMALL_MIXED),
            black_box(&mut tx_buf),
        );
        black_box(miniwire_fw_bench::cobs::decode_miniwire(
            black_box(&tx_buf[..n]),
            black_box(&mut rx_buf),
        ));
    }

    #[cfg(feature = "cobs-crate")]
    {
        let n = miniwire_fw_bench::cobs::encode_cobs_crate(
            black_box(&fixtures::SMALL_MIXED),
            black_box(&mut tx_buf),
        );
        black_box(miniwire_fw_bench::cobs::decode_cobs_crate(
            black_box(&tx_buf[..n]),
            black_box(&mut rx_buf),
        ));
    }

    #[cfg(feature = "cobs-corncobs")]
    {
        let n = miniwire_fw_bench::cobs::encode_corncobs(
            black_box(&fixtures::SMALL_MIXED),
            black_box(&mut tx_buf),
        );
        black_box(miniwire_fw_bench::cobs::decode_corncobs(
            black_box(&tx_buf[..n]),
            black_box(&mut rx_buf),
        ));
    }

    #[cfg(feature = "tx-in-place")]
    black_box(miniwire_fw_bench::tx::in_place(
        black_box(1),
        black_box(&fixtures::LARGE_BYTES_MSG),
        black_box(&mut tx_buf),
    ));

    #[cfg(feature = "tx-stream")]
    black_box(miniwire_fw_bench::tx::stream(
        black_box(1),
        black_box(&fixtures::LARGE_BYTES_MSG),
        black_box(&mut tx_buf),
    ));

    #[cfg(feature = "tx-naive")]
    {
        let mut scratch = [0u8; fixtures::RX_BUF_LEN];
        black_box(miniwire_fw_bench::tx::naive(
            black_box(1),
            black_box(&fixtures::LARGE_BYTES_MSG),
            black_box(&mut scratch),
            black_box(&mut tx_buf),
        ));
    }

    #[cfg(feature = "rx-miniwire")]
    black_box(miniwire_fw_bench::rx::miniwire(
        black_box(&tx_buf),
        black_box(&mut rx_buf),
        |ch, body| {
            let msg: fixtures::LargeBytesMsg<'_> =
                body.decode(&miniwire::prelude::Postcard).ok()?;
            Some((ch, msg.summary()))
        },
    ));

    #[cfg(feature = "rx-naive")]
    black_box(miniwire_fw_bench::rx::naive::<fixtures::LargeBytesMsg<'_>, _>(
        black_box(&tx_buf),
        black_box(&mut rx_buf),
        |ch, msg| (ch, msg.summary()),
    ));

    #[cfg(feature = "rx-corncobs")]
    black_box(miniwire_fw_bench::rx::corncobs::<fixtures::LargeBytesMsg<'_>, _>(
        black_box(&tx_buf),
        black_box(&mut rx_buf),
        |ch, msg| (ch, msg.summary()),
    ));

    loop {
        core::hint::spin_loop();
    }
}
