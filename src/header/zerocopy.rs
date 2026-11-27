use ::zerocopy::{Immutable, IntoBytes, TryFromBytes};

use super::Header;
use crate::error::{Truncated, ZerocopyError};

crate::transparent_wrapper! {
    /// Typed wire [`Header`] wrapper backed by [`zerocopy`].
    ///
    /// Implements [`Header`] for any `T: TryFromBytes + IntoBytes + Immutable`. Decoding copies
    /// from unaligned input slices safely via [`TryFromBytes::try_read_from_bytes`] and validates
    /// bit patterns (e.g. `#[repr(u8)]` enum discriminants), returning
    /// [`ZerocopyError::Truncated`] or [`ZerocopyError::InvalidValue`].
    ///
    /// For portable wire layouts, mark `T` with `#[repr(C)]` (no padding bytes) and use
    /// `zerocopy::little_endian` or `zerocopy::big_endian` multi-byte fields.
    pub struct Zerocopy;
}

impl<T> Header for Zerocopy<T>
where
    T: TryFromBytes + IntoBytes + Immutable,
{
    type Error = ZerocopyError;

    #[inline]
    fn encode<E, F>(&self, mut emit: F) -> Result<(), E>
    where
        F: FnMut(&[u8]) -> Result<(), E>,
    {
        emit(self.0.as_bytes())
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Result<(Self, &[u8]), Self::Error> {
        let needed = core::mem::size_of::<T>();
        let (head, rest) =
            bytes.split_at_checked(needed).ok_or(Truncated { available: bytes.len(), needed })?;
        let value = T::try_read_from_bytes(head).map_err(|_| ZerocopyError::InvalidValue)?;
        Ok((Self(value), rest))
    }
}
