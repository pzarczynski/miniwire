//! Frame checksum traits and built-in implementations.
//!
//! With `crc`, [`Checksum`] is implemented for `Crc<u8, Table<L>>` and for
//! [`Le`](crate::Le)/[`Be`](crate::Be) wrapping `Crc<W, Table<L>>` (owned or by reference, `W` in
//! `u8`–`u128`, `L` in `{0, 1, 16}`). Pass const tables by reference to avoid duplicating lookup
//! tables across encoders and verifiers.

/// Incremental digest created by [`Checksum::digest`].
pub trait ChecksumDigest {
    /// Fixed-length trailer bytes.
    type Output: AsRef<[u8]>;

    /// Feeds `bytes` into the digest.
    fn update(&mut self, bytes: &[u8]);

    /// Finalizes the digest. Returned length must equal [`Checksum::LEN`].
    #[must_use]
    fn finalize(self) -> Self::Output;
}

/// Frame integrity checksum.
pub trait Checksum {
    /// Incremental digest used by streaming encoding.
    type Digest<'a>: ChecksumDigest
    where
        Self: 'a;

    /// Exact trailer byte length returned by [`ChecksumDigest::finalize`].
    const LEN: usize;

    /// Starts a fresh digest.
    #[must_use]
    fn digest(&self) -> Self::Digest<'_>;

    /// Verifies `trailer` against `payload`; returns `false` if `trailer.len() != Self::LEN`.
    ///
    /// Override with a constant-time comparison for cryptographic MACs.
    #[inline]
    #[must_use]
    fn verify(&self, payload: &[u8], trailer: &[u8]) -> bool {
        if trailer.len() != Self::LEN {
            return false;
        }
        let mut digest = self.digest();
        digest.update(payload);
        digest.finalize().as_ref() == trailer
    }
}

impl<C: Checksum + ?Sized> Checksum for &C {
    type Digest<'a>
        = C::Digest<'a>
    where
        Self: 'a;
    const LEN: usize = C::LEN;

    #[inline]
    fn digest(&self) -> Self::Digest<'_> {
        (**self).digest()
    }

    #[inline]
    fn verify(&self, payload: &[u8], trailer: &[u8]) -> bool {
        (**self).verify(payload, trailer)
    }
}

/// Zero-sized [`ChecksumDigest`] used by [`NoChecksum`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoDigest;

impl ChecksumDigest for NoDigest {
    type Output = [u8; 0];

    #[inline]
    fn update(&mut self, _bytes: &[u8]) {}

    #[inline]
    fn finalize(self) -> [u8; 0] {
        []
    }
}

/// No-op [`Checksum`] with [`LEN`](Checksum::LEN) `== 0`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoChecksum;

impl Checksum for NoChecksum {
    type Digest<'a>
        = NoDigest
    where
        Self: 'a;
    const LEN: usize = 0;

    #[inline]
    fn digest(&self) -> NoDigest {
        NoDigest
    }

    #[inline]
    fn verify(&self, _payload: &[u8], trailer: &[u8]) -> bool {
        trailer.is_empty()
    }
}

#[cfg(feature = "crc")]
mod crc;
