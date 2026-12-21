//! Frame header trait and built-in implementations.
//!
//! Bare multi-byte integers are intentionally omitted so wire byte order is always explicit via
//! [`Le`] or [`Be`].

use core::convert::Infallible;

use crate::endian::{Be, Le};
use crate::error::Truncated;

/// Wire header prepended to a frame body (supports fixed-size and variable-length headers).
pub trait Header: Sized {
    /// Decode error type (e.g. [`Truncated`]).
    type Error;

    /// Emits the header's wire bytes in order via `emit`.
    fn encode<E, F>(&self, emit: F) -> Result<(), E>
    where
        F: FnMut(&[u8]) -> Result<(), E>;

    /// Decodes a header from the start of `bytes`, returning `(header, rest)`.
    fn decode(bytes: &[u8]) -> Result<(Self, &[u8]), Self::Error>;
}

impl Header for () {
    type Error = Infallible;

    #[inline]
    fn encode<E, F>(&self, _emit: F) -> Result<(), E>
    where
        F: FnMut(&[u8]) -> Result<(), E>,
    {
        Ok(())
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Result<(Self, &[u8]), Self::Error> {
        Ok(((), bytes))
    }
}

macro_rules! impl_single_byte_header {
    ($($ty:ty),* $(,)?) => { $(
        impl Header for $ty {
            type Error = Truncated;

            #[inline]
            fn encode<E, F>(&self, mut emit: F) -> Result<(), E>
            where
                F: FnMut(&[u8]) -> Result<(), E>,
            {
                emit(&self.to_ne_bytes())
            }

            #[inline]
            fn decode(bytes: &[u8]) -> Result<(Self, &[u8]), Self::Error> {
                let (&array, rest) = bytes
                    .split_first_chunk::<1>()
                    .ok_or(Truncated { available: bytes.len(), needed: 1 })?;
                Ok((<$ty>::from_ne_bytes(array), rest))
            }
        }
    )* };
}

impl_single_byte_header!(u8, i8);

macro_rules! impl_endian_int_header {
    ($wrapper:ident, $to_bytes:ident, $from_bytes:ident; $($ty:ty),* $(,)?) => { $(
        impl Header for $wrapper<$ty> {
            type Error = Truncated;

            #[inline]
            fn encode<E, F>(&self, mut emit: F) -> Result<(), E>
            where
                F: FnMut(&[u8]) -> Result<(), E>,
            {
                emit(&self.0.$to_bytes())
            }

            #[inline]
            fn decode(bytes: &[u8]) -> Result<(Self, &[u8]), Self::Error> {
                const SIZE: usize = core::mem::size_of::<$ty>();
                let (&array, rest) = bytes
                    .split_first_chunk::<SIZE>()
                    .ok_or(Truncated { available: bytes.len(), needed: SIZE })?;
                Ok(($wrapper(<$ty>::$from_bytes(array)), rest))
            }
        }
    )* };
}

impl_endian_int_header!(Le, to_le_bytes, from_le_bytes; u8, u16, u32, u64, u128, i8, i16, i32, i64, i128);
impl_endian_int_header!(Be, to_be_bytes, from_be_bytes; u8, u16, u32, u64, u128, i8, i16, i32, i64, i128);

impl<const N: usize> Header for [u8; N] {
    type Error = Truncated;

    #[inline]
    fn encode<E, F>(&self, mut emit: F) -> Result<(), E>
    where
        F: FnMut(&[u8]) -> Result<(), E>,
    {
        emit(self)
    }

    #[inline]
    fn decode(bytes: &[u8]) -> Result<(Self, &[u8]), Self::Error> {
        let (&array, rest) = bytes
            .split_first_chunk::<N>()
            .ok_or(Truncated { available: bytes.len(), needed: N })?;
        Ok((array, rest))
    }
}

#[cfg(feature = "zerocopy")]
mod zerocopy;
#[cfg(feature = "zerocopy")]
pub use zerocopy::Zerocopy;
