use divan::{Bencher, black_box};
use miniwire_benchmarks::fixtures::{
    COBS_TX_LEN, LARGE_BYTES_MSG, LARGE_MIXED, LARGE_MSG, MULTI_NO_ZERO, RX_BUF_LEN, SMALL_MIXED,
    SMALL_MSG, TX_BUF_LEN, ZERO_HEAVY,
};
use miniwire_benchmarks::{cobs, rx, tx};
use serde::Serialize;

fn main() {
    divan::main();
}

fn bench_encode(bencher: Bencher, src: &[u8], encode: impl Fn(&[u8], &mut [u8]) -> usize) {
    let mut out = [0u8; COBS_TX_LEN];
    bencher.bench_local(|| {
        let len = encode(black_box(src), &mut out);
        black_box(&out[..len]);
    });
}

fn bench_decode<const N: usize>(
    bencher: Bencher,
    src: &[u8],
    decode: impl Fn(&[u8], &mut [u8]) -> usize,
) {
    let wire = cobs::preencode(src);
    let mut buf = [0u8; N];
    bencher.bench_local(|| {
        let len = decode(black_box(&wire), &mut buf);
        black_box((len, &buf[..len]));
    });
}

fn bench_tx<T: Serialize>(
    bencher: Bencher,
    msg: &T,
    mut encode: impl FnMut(u16, &T, &mut [u8]) -> usize,
) {
    let mut out = [0u8; TX_BUF_LEN];
    bencher.bench_local(|| {
        let len = encode(1, black_box(msg), &mut out);
        black_box(&out[..len]);
    });
}

fn bench_tx_slice<T: Serialize>(
    bencher: Bencher,
    msg: &T,
    mut encode: impl for<'a> FnMut(u16, &T, &'a mut [u8]) -> &'a [u8],
) {
    let mut out = [0u8; TX_BUF_LEN];
    bencher.bench_local(|| {
        let wire = encode(1, black_box(msg), &mut out);
        black_box(wire);
    });
}

fn bench_rx<T: Serialize, R>(bencher: Bencher, msg: &T, decode: impl Fn(&[u8], &mut [u8]) -> R) {
    let wire = tx::preencode(1, msg);
    let mut buf = [0u8; RX_BUF_LEN];
    bencher.bench_local(|| {
        black_box(decode(black_box(&wire), &mut buf));
    });
}

#[divan::bench_group]
mod cobs_encode {
    use super::*;

    #[divan::bench]
    fn small_mixed_miniwire(b: Bencher) {
        bench_encode(b, &SMALL_MIXED, cobs::encode_miniwire);
    }
    #[divan::bench]
    fn small_mixed_cobs(b: Bencher) {
        bench_encode(b, &SMALL_MIXED, cobs::encode_cobs_crate);
    }
    #[divan::bench]
    fn small_mixed_corncobs(b: Bencher) {
        bench_encode(b, &SMALL_MIXED, cobs::encode_corncobs);
    }
    #[divan::bench]
    fn large_mixed_miniwire(b: Bencher) {
        bench_encode(b, &LARGE_MIXED, cobs::encode_miniwire);
    }
    #[divan::bench]
    fn large_mixed_cobs(b: Bencher) {
        bench_encode(b, &LARGE_MIXED, cobs::encode_cobs_crate);
    }
    #[divan::bench]
    fn large_mixed_corncobs(b: Bencher) {
        bench_encode(b, &LARGE_MIXED, cobs::encode_corncobs);
    }
    #[divan::bench]
    fn multi_no_zero_miniwire(b: Bencher) {
        bench_encode(b, &MULTI_NO_ZERO, cobs::encode_miniwire);
    }
    #[divan::bench]
    fn multi_no_zero_cobs(b: Bencher) {
        bench_encode(b, &MULTI_NO_ZERO, cobs::encode_cobs_crate);
    }
    #[divan::bench]
    fn multi_no_zero_corncobs(b: Bencher) {
        bench_encode(b, &MULTI_NO_ZERO, cobs::encode_corncobs);
    }
    #[divan::bench]
    fn zero_heavy_miniwire(b: Bencher) {
        bench_encode(b, &ZERO_HEAVY, cobs::encode_miniwire);
    }
    #[divan::bench]
    fn zero_heavy_cobs(b: Bencher) {
        bench_encode(b, &ZERO_HEAVY, cobs::encode_cobs_crate);
    }
    #[divan::bench]
    fn zero_heavy_corncobs(b: Bencher) {
        bench_encode(b, &ZERO_HEAVY, cobs::encode_corncobs);
    }
}

#[divan::bench_group]
mod cobs_decode {
    use super::*;

    #[divan::bench]
    fn small_mixed_miniwire(b: Bencher) {
        bench_decode::<{ SMALL_MIXED.len() }>(b, &SMALL_MIXED, cobs::decode_miniwire);
    }
    #[divan::bench]
    fn small_mixed_cobs(b: Bencher) {
        bench_decode::<{ SMALL_MIXED.len() }>(b, &SMALL_MIXED, cobs::decode_cobs_crate);
    }
    #[divan::bench]
    fn small_mixed_corncobs(b: Bencher) {
        bench_decode::<{ SMALL_MIXED.len() }>(b, &SMALL_MIXED, cobs::decode_corncobs);
    }
    #[divan::bench]
    fn large_mixed_miniwire(b: Bencher) {
        bench_decode::<{ LARGE_MIXED.len() }>(b, &LARGE_MIXED, cobs::decode_miniwire);
    }
    #[divan::bench]
    fn large_mixed_cobs(b: Bencher) {
        bench_decode::<{ LARGE_MIXED.len() }>(b, &LARGE_MIXED, cobs::decode_cobs_crate);
    }
    #[divan::bench]
    fn large_mixed_corncobs(b: Bencher) {
        bench_decode::<{ LARGE_MIXED.len() }>(b, &LARGE_MIXED, cobs::decode_corncobs);
    }
    #[divan::bench]
    fn multi_no_zero_miniwire(b: Bencher) {
        bench_decode::<{ MULTI_NO_ZERO.len() }>(b, &MULTI_NO_ZERO, cobs::decode_miniwire);
    }
    #[divan::bench]
    fn multi_no_zero_cobs(b: Bencher) {
        bench_decode::<{ MULTI_NO_ZERO.len() }>(b, &MULTI_NO_ZERO, cobs::decode_cobs_crate);
    }
    #[divan::bench]
    fn multi_no_zero_corncobs(b: Bencher) {
        bench_decode::<{ MULTI_NO_ZERO.len() }>(b, &MULTI_NO_ZERO, cobs::decode_corncobs);
    }
    #[divan::bench]
    fn zero_heavy_miniwire(b: Bencher) {
        bench_decode::<{ ZERO_HEAVY.len() }>(b, &ZERO_HEAVY, cobs::decode_miniwire);
    }
    #[divan::bench]
    fn zero_heavy_cobs(b: Bencher) {
        bench_decode::<{ ZERO_HEAVY.len() }>(b, &ZERO_HEAVY, cobs::decode_cobs_crate);
    }
    #[divan::bench]
    fn zero_heavy_corncobs(b: Bencher) {
        bench_decode::<{ ZERO_HEAVY.len() }>(b, &ZERO_HEAVY, cobs::decode_corncobs);
    }
}

#[divan::bench_group]
mod tx_pipeline {
    use super::*;

    #[divan::bench]
    fn small_miniwire(b: Bencher) {
        bench_tx_slice(b, &SMALL_MSG, tx::miniwire);
    }
    #[divan::bench]
    fn small_naive_cobs(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &SMALL_MSG, |ch, msg, out| tx::two_pass(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn small_opt_fused(b: Bencher) {
        bench_tx(b, &SMALL_MSG, tx::opt_fused);
    }
    #[divan::bench]
    fn large_miniwire(b: Bencher) {
        bench_tx_slice(b, &LARGE_MSG, tx::miniwire);
    }
    #[divan::bench]
    fn large_naive_cobs(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &LARGE_MSG, |ch, msg, out| tx::two_pass(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn large_opt_fused(b: Bencher) {
        bench_tx(b, &LARGE_MSG, tx::opt_fused);
    }
    #[divan::bench]
    fn large_bytes_miniwire(b: Bencher) {
        bench_tx_slice(b, &LARGE_BYTES_MSG, tx::miniwire);
    }
    #[divan::bench]
    fn large_bytes_naive_cobs(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &LARGE_BYTES_MSG, |ch, msg, out| tx::two_pass(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn large_bytes_opt_fused(b: Bencher) {
        bench_tx(b, &LARGE_BYTES_MSG, tx::opt_fused);
    }
}

#[divan::bench_group]
mod tx_pipeline_t16 {
    use super::*;

    #[divan::bench]
    fn small_miniwire(b: Bencher) {
        bench_tx_slice(b, &SMALL_MSG, tx::miniwire_t16);
    }
    #[divan::bench]
    fn small_naive_cobs(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &SMALL_MSG, |ch, msg, out| tx::two_pass_t16(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn small_opt_two_pass(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &SMALL_MSG, |ch, msg, out| tx::opt_two_pass_t16(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn large_miniwire(b: Bencher) {
        bench_tx_slice(b, &LARGE_MSG, tx::miniwire_t16);
    }
    #[divan::bench]
    fn large_naive_cobs(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &LARGE_MSG, |ch, msg, out| tx::two_pass_t16(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn large_opt_two_pass(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &LARGE_MSG, |ch, msg, out| tx::opt_two_pass_t16(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn large_bytes_miniwire(b: Bencher) {
        bench_tx_slice(b, &LARGE_BYTES_MSG, tx::miniwire_t16);
    }
    #[divan::bench]
    fn large_bytes_naive_cobs(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &LARGE_BYTES_MSG, |ch, msg, out| tx::two_pass_t16(ch, msg, &mut scratch, out));
    }
    #[divan::bench]
    fn large_bytes_opt_two_pass(b: Bencher) {
        let mut scratch = [0u8; RX_BUF_LEN];
        bench_tx(b, &LARGE_BYTES_MSG, |ch, msg, out| {
            tx::opt_two_pass_t16(ch, msg, &mut scratch, out)
        });
    }
}

#[divan::bench_group]
mod rx_pipeline {
    use super::*;

    #[divan::bench]
    fn small_miniwire(b: Bencher) {
        bench_rx(b, &SMALL_MSG, rx::small);
    }
    #[divan::bench]
    fn small_naive_cobs(b: Bencher) {
        bench_rx(b, &SMALL_MSG, rx::small_two_pass);
    }
    #[divan::bench]
    fn small_opt_corncobs(b: Bencher) {
        bench_rx(b, &SMALL_MSG, rx::small_opt);
    }
    #[divan::bench]
    fn large_miniwire(b: Bencher) {
        bench_rx(b, &LARGE_MSG, rx::large);
    }
    #[divan::bench]
    fn large_naive_cobs(b: Bencher) {
        bench_rx(b, &LARGE_MSG, rx::large_two_pass);
    }
    #[divan::bench]
    fn large_opt_corncobs(b: Bencher) {
        bench_rx(b, &LARGE_MSG, rx::large_opt);
    }
    #[divan::bench]
    fn large_bytes_miniwire(b: Bencher) {
        bench_rx(b, &LARGE_BYTES_MSG, rx::large_bytes);
    }
    #[divan::bench]
    fn large_bytes_naive_cobs(b: Bencher) {
        bench_rx(b, &LARGE_BYTES_MSG, rx::large_bytes_two_pass);
    }
    #[divan::bench]
    fn large_bytes_opt_corncobs(b: Bencher) {
        bench_rx(b, &LARGE_BYTES_MSG, rx::large_bytes_opt);
    }
}

#[divan::bench_group]
mod rx_pipeline_t16 {
    use super::*;

    #[divan::bench]
    fn small_miniwire(b: Bencher) {
        bench_rx(b, &SMALL_MSG, rx::small_t16);
    }
    #[divan::bench]
    fn small_naive_cobs(b: Bencher) {
        bench_rx(b, &SMALL_MSG, rx::small_two_pass_t16);
    }
    #[divan::bench]
    fn small_opt_corncobs(b: Bencher) {
        bench_rx(b, &SMALL_MSG, rx::small_opt_t16);
    }
    #[divan::bench]
    fn large_miniwire(b: Bencher) {
        bench_rx(b, &LARGE_MSG, rx::large_t16);
    }
    #[divan::bench]
    fn large_naive_cobs(b: Bencher) {
        bench_rx(b, &LARGE_MSG, rx::large_two_pass_t16);
    }
    #[divan::bench]
    fn large_opt_corncobs(b: Bencher) {
        bench_rx(b, &LARGE_MSG, rx::large_opt_t16);
    }
    #[divan::bench]
    fn large_bytes_miniwire(b: Bencher) {
        bench_rx(b, &LARGE_BYTES_MSG, rx::large_bytes_t16);
    }
    #[divan::bench]
    fn large_bytes_naive_cobs(b: Bencher) {
        bench_rx(b, &LARGE_BYTES_MSG, rx::large_bytes_two_pass_t16);
    }
    #[divan::bench]
    fn large_bytes_opt_corncobs(b: Bencher) {
        bench_rx(b, &LARGE_BYTES_MSG, rx::large_bytes_opt_t16);
    }
}
