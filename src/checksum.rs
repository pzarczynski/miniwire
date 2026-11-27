//! Integrity checksum traits and implementations.
//!
//! With the `crc` feature enabled, [`Checksum`] is implemented for `crc::Crc`:
//!
//! - `Crc<u8, Table<L>>` directly (single-byte trailer has no endianness ambiguity)
//! - [`Le<Crc<W, Table<L>>>`](crate::Le), [`Le<&Crc<W, Table<L>>>`](crate::Le),
//!   [`Be<Crc<W, Table<L>>>`](crate::Be), and [`Be<&Crc<W, Table<L>>>`](crate::Be) for
//!   `W` in `{u8, u16, u32, u64, u128}` and `L` in `{0 (NoTable), 1, 16}`
//!
//! Define CRC tables as `const` and pass them by reference (`&CRC32` or `Le(&CRC32)`) to avoid
//! duplicating lookup tables across encoders and verifiers.

/// Incremental digest state created by [`Checksum::digest`].
pub trait ChecksumDigest {
    /// Fixed-length serialized trailer bytes.
    type Output: AsRef<[u8]>;

    /// Feeds `bytes` into the running digest.
    fn update(&mut self, bytes: &[u8]);

    /// Finalizes the digest and returns the wire trailer bytes.
    ///
    /// The returned slice length **must** equal [`Checksum::LEN`].
    #[must_use]
    fn finalize(self) -> Self::Output;
}

/// Frame integrity checksum appended on TX and verified on RX.
pub trait Checksum {
    /// Incremental digest type used during single-pass encoding.
    type Digest<'a>: ChecksumDigest
    where
        Self: 'a;

    /// Exact byte length of the serialized checksum trailer.
    ///
    /// [`ChecksumDigest::finalize`] must always return a slice of this exact length.
    const LEN: usize;

    /// Starts a fresh incremental digest.
    #[must_use]
    fn digest(&self) -> Self::Digest<'_>;

    /// Returns `true` if `trailer` matches the checksum of `payload` (must return `false` if
    /// `trailer.len() != Self::LEN`).
    ///
    /// The default implementation checks `trailer.len() == Self::LEN` and compares bytes with
    /// `==`. Cryptographic MAC implementors should override this method with a constant-time
    /// comparison.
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
