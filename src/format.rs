//! Payload codec traits and built-in formats.

use core::convert::Infallible;

use crate::error::{BufferFull, EncodeError};

/// Output sink for [`Encode::encode`] and [`Header::encode`](crate::header::Header::encode).
pub trait Writer {
    /// Sink error type.
    type Error;

    /// Appends `bytes`.
    fn write(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;
}

pub(crate) struct SliceWriter<'a> {
    buf:    &'a mut [u8],
    pos:    usize,
    failed: bool,
}

impl<'a> SliceWriter<'a> {
    #[inline]
    pub(crate) const fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0, failed: false }
    }

    #[inline]
    pub(crate) const fn finish(self) -> Result<usize, BufferFull> {
        if self.failed {
            return Err(BufferFull);
        }
        Ok(self.pos)
    }
}

impl Writer for SliceWriter<'_> {
    type Error = BufferFull;

    #[inline(always)]
    fn write(&mut self, bytes: &[u8]) -> Result<(), BufferFull> {
        if self.failed {
            return Err(BufferFull);
        }
        let Some(end) = self.pos.checked_add(bytes.len()) else {
            self.failed = true;
            return Err(BufferFull);
        };
        let Some(dst) = self.buf.get_mut(self.pos..end) else {
            self.failed = true;
            return Err(BufferFull);
        };
        dst.copy_from_slice(bytes);
        self.pos = end;
        Ok(())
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

    /// Serializes `value` directly into a contiguous slice, returning bytes written.
    ///
    /// Used on in-place encoding paths and by callers targeting a slice directly so slice-capable
    /// formats avoid streaming fallback code.
    #[inline]
    fn encode_to_slice(
        &self,
        value: &T,
        out: &mut [u8],
    ) -> Result<usize, EncodeError<Self::Error, BufferFull>> {
        let mut writer = SliceWriter::new(out);
        self.encode(value, &mut writer)?;
        Ok(writer.finish()?)
    }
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

    #[inline]
    fn encode_to_slice(
        &self,
        value: &T,
        out: &mut [u8],
    ) -> Result<usize, EncodeError<Self::Error, BufferFull>> {
        (**self).encode_to_slice(value, out)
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

    #[inline]
    fn encode_to_slice(
        &self,
        value: &T,
        out: &mut [u8],
    ) -> Result<usize, EncodeError<Infallible, BufferFull>> {
        let bytes = value.as_ref();
        let dst = out.get_mut(..bytes.len()).ok_or(EncodeError::Sink(BufferFull))?;
        dst.copy_from_slice(bytes);
        Ok(bytes.len())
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
