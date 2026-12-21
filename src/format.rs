//! Payload codec traits and built-in formats.

use core::convert::Infallible;

use crate::error::EncodeError;

/// Output sink for [`Encode::encode`] and [`Header::encode`](crate::header::Header::encode).
///
/// Streaming sinks only need [`write`](Self::write). Slice-backed sinks can also override
/// [`spare`](Self::spare) and [`advance`](Self::advance) so codecs like `Postcard` write straight
/// into the buffer.
pub trait Writer {
    /// Sink error type.
    type Error;

    /// Appends `bytes`.
    fn write(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;

    /// Full remaining writable slice, if backed by a contiguous buffer.
    ///
    /// Return `Some(_)` only for the entire remaining capacity (not a partial chunk) and only if
    /// [`advance`](Self::advance) is also overridden.
    #[inline]
    fn spare(&mut self) -> Option<&mut [u8]> {
        None
    }

    /// Commits `len` bytes written into the slice from [`spare`](Self::spare).
    ///
    /// Must poison the writer and return `Err` when `len` exceeds that slice's length.
    #[inline]
    fn advance(&mut self, _len: usize) -> Result<(), Self::Error> {
        unimplemented!("Writer::advance called without overriding Writer::spare")
    }
}

/// Payload serializer writing to a [`Writer`].
pub trait Encode<T: ?Sized> {
    /// Serialization error type (kept distinct from sink errors).
    type Error;

    /// Serializes `value` into `out`.
    fn encode<W: Writer + ?Sized>(
        &self,
        value: &T,
        out: &mut W,
    ) -> Result<(), EncodeError<Self::Error, W::Error>>;
}

impl<S: Encode<T> + ?Sized, T: ?Sized> Encode<T> for &S {
    type Error = S::Error;

    #[inline]
    fn encode<W: Writer + ?Sized>(
        &self,
        value: &T,
        out: &mut W,
    ) -> Result<(), EncodeError<Self::Error, W::Error>> {
        (**self).encode(value, out)
    }
}

/// Payload deserializer supporting zero-copy borrows tied to `'a`.
pub trait Decode<'a, T> {
    /// Deserialization error type.
    type Error;

    /// Deserializes `T` from the complete payload slice `bytes`.
    fn decode(&self, bytes: &'a [u8]) -> Result<T, Self::Error>;
}

impl<'a, S: Decode<'a, T> + ?Sized, T> Decode<'a, T> for &S {
    type Error = S::Error;

    #[inline]
    fn decode(&self, bytes: &'a [u8]) -> Result<T, Self::Error> {
        (**self).decode(bytes)
    }
}

/// Pass-through format for raw byte slices and zero-copy relay of [`VerifiedFrame`](crate::VerifiedFrame).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Raw;

impl<T: AsRef<[u8]> + ?Sized> Encode<T> for Raw {
    type Error = Infallible;

    #[inline]
    fn encode<W: Writer + ?Sized>(
        &self,
        value: &T,
        out: &mut W,
    ) -> Result<(), EncodeError<Infallible, W::Error>> {
        out.write(value.as_ref()).map_err(EncodeError::Sink)
    }
}

impl<'a> Decode<'a, &'a [u8]> for Raw {
    type Error = Infallible;

    #[inline]
    fn decode(&self, bytes: &'a [u8]) -> Result<&'a [u8], Infallible> {
        Ok(bytes)
    }
}

#[cfg(feature = "postcard")]
mod postcard;
#[cfg(feature = "postcard")]
pub use postcard::Postcard;
