//! Payload serialization and deserialization traits and built-in formats.

use core::convert::Infallible;

use crate::error::EncodeError;

/// Streaming payload serializer.
pub trait Encode<T: ?Sized> {
    /// Serialization error type (distinct from sink [`BufferFull`](crate::error::BufferFull)
    /// errors).
    type Error;

    /// Serializes `value` by passing byte chunks to `emit`, separating sink and format errors.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::Sink`] if `emit` fails, or [`EncodeError::Format`] if serialization
    /// fails.
    fn encode<E, F>(&self, value: &T, emit: F) -> Result<(), EncodeError<Self::Error, E>>
    where
        F: FnMut(&[u8]) -> Result<(), E>;
}

impl<S: Encode<T> + ?Sized, T: ?Sized> Encode<T> for &S {
    type Error = S::Error;

    #[inline]
    fn encode<E, F>(&self, value: &T, emit: F) -> Result<(), EncodeError<Self::Error, E>>
    where
        F: FnMut(&[u8]) -> Result<(), E>,
    {
        (**self).encode(value, emit)
    }
}

/// Payload deserializer supporting zero-copy borrows tied to `'a`.
pub trait Decode<'a, T> {
    /// Deserialization error type.
    type Error;

    /// Deserializes a value of type `T` from the complete payload slice `bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`Self::Error`] if `bytes` cannot be decoded into `T`.
    fn decode(&self, bytes: &'a [u8]) -> Result<T, Self::Error>;
}

impl<'a, S: Decode<'a, T> + ?Sized, T> Decode<'a, T> for &S {
    type Error = S::Error;

    #[inline]
    fn decode(&self, bytes: &'a [u8]) -> Result<T, Self::Error> {
        (**self).decode(bytes)
    }
}

/// Pass-through format that encodes any `AsRef<[u8]>` verbatim and decodes to `&[u8]`.
///
/// Useful both for raw byte payloads and for zero-copy relaying of a
/// [`VerifiedFrame`](crate::VerifiedFrame) across transports without deserializing it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Raw;

impl<T: AsRef<[u8]> + ?Sized> Encode<T> for Raw {
    type Error = Infallible;

    #[inline]
    fn encode<E, F>(&self, value: &T, mut emit: F) -> Result<(), EncodeError<Infallible, E>>
    where
        F: FnMut(&[u8]) -> Result<(), E>,
    {
        emit(value.as_ref()).map_err(EncodeError::Sink)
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
