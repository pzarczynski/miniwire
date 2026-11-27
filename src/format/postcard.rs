use ::postcard::ser_flavors::Flavor;

use super::{Decode, Encode};
use crate::error::{EncodeError, PostcardError};

/// `serde` payload format backed by [`postcard`].
///
/// - **Encoding**: streams serialized bytes through a small stack buffer directly into the sink
///   (no heap or intermediate full-payload buffer), preserving [`EncodeError::Sink`] if the sink
///   fails.
/// - **Decoding**: supports zero-copy borrowed types (`&'a str`, `&'a [u8]`) via
///   [`postcard::take_from_bytes`] and rejects unconsumed bytes with
///   [`PostcardError::TrailingBytes`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Postcard;

const EMIT_BUF_LEN: usize = 32;

struct EmitFlavor<'a, E, F> {
    emit:     F,
    sink_err: &'a mut Option<E>,
    buf:      [u8; EMIT_BUF_LEN],
    len:      usize,
}

impl<E, F: FnMut(&[u8]) -> Result<(), E>> EmitFlavor<'_, E, F> {
    #[inline]
    fn emit_chunk(&mut self, data: &[u8]) -> ::postcard::Result<()> {
        (self.emit)(data).map_err(|err| {
            *self.sink_err = Some(err);
            ::postcard::Error::SerializeBufferFull
        })
    }

    #[inline]
    fn flush(&mut self) -> ::postcard::Result<()> {
        if self.len > 0 {
            let len = self.len;
            self.len = 0;
            (self.emit)(&self.buf[..len]).map_err(|err| {
                *self.sink_err = Some(err);
                ::postcard::Error::SerializeBufferFull
            })?;
        }
        Ok(())
    }
}

impl<E, F: FnMut(&[u8]) -> Result<(), E>> Flavor for EmitFlavor<'_, E, F> {
    type Output = ();

    #[inline]
    fn try_push(&mut self, data: u8) -> ::postcard::Result<()> {
        if self.sink_err.is_some() {
            return Err(::postcard::Error::SerializeBufferFull);
        }
        if self.len == EMIT_BUF_LEN {
            self.flush()?;
        }
        self.buf[self.len] = data;
        self.len += 1;
        Ok(())
    }

    #[inline]
    fn try_extend(&mut self, data: &[u8]) -> ::postcard::Result<()> {
        if self.sink_err.is_some() {
            return Err(::postcard::Error::SerializeBufferFull);
        }
        if data.is_empty() {
            return Ok(());
        }
        if data.len() >= EMIT_BUF_LEN {
            self.flush()?;
            return self.emit_chunk(data);
        }
        let end = self.len + data.len();
        if end <= EMIT_BUF_LEN {
            self.buf[self.len..end].copy_from_slice(data);
            self.len = end;
            return Ok(());
        }
        self.flush()?;
        self.buf[..data.len()].copy_from_slice(data);
        self.len = data.len();
        Ok(())
    }

    #[inline]
    fn finalize(mut self) -> ::postcard::Result<Self::Output> {
        if self.sink_err.is_some() {
            return Err(::postcard::Error::SerializeBufferFull);
        }
        self.flush()
    }
}

impl<T: ::serde::Serialize + ?Sized> Encode<T> for Postcard {
    type Error = ::postcard::Error;

    #[inline]
    fn encode<E, F>(&self, value: &T, emit: F) -> Result<(), EncodeError<Self::Error, E>>
    where
        F: FnMut(&[u8]) -> Result<(), E>,
    {
        let mut sink_err = None;
        let result = ::postcard::serialize_with_flavor(
            value,
            EmitFlavor { emit, sink_err: &mut sink_err, buf: [0u8; EMIT_BUF_LEN], len: 0 },
        );
        if let Some(err) = sink_err {
            return Err(EncodeError::Sink(err));
        }
        result.map_err(EncodeError::Format)
    }
}

impl<'a, T: ::serde::Deserialize<'a>> Decode<'a, T> for Postcard {
    type Error = PostcardError;

    #[inline]
    fn decode(&self, bytes: &'a [u8]) -> Result<T, Self::Error> {
        let (value, rest) = ::postcard::take_from_bytes(bytes)?;
        if !rest.is_empty() {
            return Err(PostcardError::TrailingBytes(rest.len()));
        }
        Ok(value)
    }
}
