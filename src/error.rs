//! Pipeline error types (all implement [`core::error::Error`] in `no_std`).

use core::convert::Infallible;
use core::fmt::{self, Display};

/// Output buffer ran out of space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferFull;

impl Display for BufferFull {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("buffer full")
    }
}

impl core::error::Error for BufferFull {}

/// Input slice was shorter than required.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Truncated {
    /// Bytes present.
    pub available: usize,
    /// Bytes required.
    pub needed:    usize,
}

impl Display for Truncated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "truncated: got {} bytes, need at least {} bytes", self.available, self.needed)
    }
}

impl core::error::Error for Truncated {}

/// Error from [`Encode::encode`](crate::format::Encode::encode) or [`Encoder`](crate::Encoder).
///
/// `EncodeError<Infallible, BufferFull>` converts directly to [`BufferFull`] via `?`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EncodeError<F, S = BufferFull> {
    /// Output sink rejected bytes (typically [`BufferFull`]).
    Sink(S),
    /// Payload serializer failed.
    Format(F),
}

impl<F> From<BufferFull> for EncodeError<F, BufferFull> {
    #[inline]
    fn from(err: BufferFull) -> Self {
        Self::Sink(err)
    }
}

impl From<EncodeError<Infallible, Self>> for BufferFull {
    #[inline]
    fn from(err: EncodeError<Infallible, Self>) -> Self {
        match err {
            EncodeError::Sink(buf_full) => buf_full,
            EncodeError::Format(never) => match never {},
        }
    }
}

impl<F: Display, S: Display> Display for EncodeError<F, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sink(err) => Display::fmt(err, f),
            Self::Format(err) => write!(f, "format error: {err}"),
        }
    }
}

impl<F, S> core::error::Error for EncodeError<F, S>
where
    F: core::error::Error,
    S: core::error::Error,
{
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Sink(err) => err.source(),
            Self::Format(err) => err.source(),
        }
    }
}

/// Error from [`Decoder::next`](crate::Decoder::next).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DeframeError {
    /// Deframed frame exceeded the RX buffer capacity.
    FrameTooLong {
        /// RX buffer capacity in bytes.
        capacity: usize,
    },
    /// Wire bytes violated the framing format.
    InvalidFraming,
}

impl Display for DeframeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrameTooLong { capacity } => {
                write!(f, "frame exceeds buffer capacity ({capacity} bytes)")
            }
            Self::InvalidFraming => f.write_str("invalid framing"),
        }
    }
}

impl core::error::Error for DeframeError {}

/// Error returned by [`UnverifiedFrame::verify`](crate::UnverifiedFrame::verify).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VerifyError {
    /// Frame was shorter than [`Checksum::LEN`](crate::checksum::Checksum::LEN).
    Truncated(Truncated),
    /// Computed checksum did not match the trailing bytes.
    ChecksumMismatch,
}

impl From<Truncated> for VerifyError {
    #[inline]
    fn from(err: Truncated) -> Self {
        Self::Truncated(err)
    }
}

impl Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated(err) => write!(f, "frame {err}"),
            Self::ChecksumMismatch => f.write_str("checksum mismatch"),
        }
    }
}

impl core::error::Error for VerifyError {}

/// Error returned when decoding a payload with [`Postcard`](crate::Postcard).
#[cfg(feature = "postcard")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PostcardError {
    /// Underlying [`postcard`] deserialization error.
    Postcard(::postcard::Error),
    /// Frame contained unconsumed trailing bytes after the decoded value.
    TrailingBytes(usize),
}

#[cfg(feature = "postcard")]
impl From<::postcard::Error> for PostcardError {
    #[inline]
    fn from(err: ::postcard::Error) -> Self {
        Self::Postcard(err)
    }
}

#[cfg(feature = "postcard")]
impl Display for PostcardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Postcard(err) => Display::fmt(err, f),
            Self::TrailingBytes(len) => write!(f, "trailing bytes after value ({len} bytes)"),
        }
    }
}

#[cfg(feature = "postcard")]
impl core::error::Error for PostcardError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Postcard(err) => err.source(),
            Self::TrailingBytes(_) => None,
        }
    }
}

/// Error returned when decoding a [`Zerocopy`](crate::Zerocopy) header.
#[cfg(feature = "zerocopy")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ZerocopyError {
    /// Frame was shorter than `size_of::<T>()`.
    Truncated(Truncated),
    /// Leading bytes were not a valid bit pattern for `T` (e.g. invalid enum discriminant).
    InvalidValue,
}

#[cfg(feature = "zerocopy")]
impl From<Truncated> for ZerocopyError {
    #[inline]
    fn from(err: Truncated) -> Self {
        Self::Truncated(err)
    }
}

#[cfg(feature = "zerocopy")]
impl Display for ZerocopyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated(err) => write!(f, "header {err}"),
            Self::InvalidValue => f.write_str("invalid header bit pattern"),
        }
    }
}

#[cfg(feature = "zerocopy")]
impl core::error::Error for ZerocopyError {}
