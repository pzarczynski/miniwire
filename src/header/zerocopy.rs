use ::zerocopy::{Immutable, IntoBytes, TryFromBytes};

use super::Header;
use crate::error::{Truncated, ZerocopyError};
use crate::format::Writer;

crate::transparent_wrapper! {
    /// Typed wire [`Header`] wrapper backed by [`zerocopy`].
    ///
    /// Decoding copies safely from unaligned slices and validates bit patterns (e.g. enum
    /// discriminants). Mark `T` with `#[repr(C)]` and explicit-endian fields for portable wire
    /// layouts.
    pub struct Zerocopy;
}

impl<T> Header for Zerocopy<T>
where
    T: TryFromBytes + IntoBytes + Immutable,
{
    type Error = ZerocopyError;

    #[inline]
    fn encode<W: Writer + ?Sized>(&self, out: &mut W) -> Result<(), W::Error> {
        out.write(self.0.as_bytes())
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
