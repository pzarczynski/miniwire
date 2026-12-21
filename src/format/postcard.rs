use ::postcard::ser_flavors::Flavor;

use super::{Decode, Encode, Writer};
use crate::error::{EncodeError, PostcardError};

/// `serde` payload codec backed by [`postcard`]; rejects trailing bytes on decode.
///
/// Uses [`postcard::to_slice`] directly when [`Writer::spare`] is available, and falls back to a
/// 32 B stack buffer otherwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Postcard;

const EMIT_BUF_LEN: usize = 32;

struct EmitFlavor<'a, W: Writer + ?Sized> {
    out:      &'a mut W,
    sink_err: &'a mut Option<W::Error>,
    buf:      [u8; EMIT_BUF_LEN],
    len:      usize,
}

impl<W: Writer + ?Sized> EmitFlavor<'_, W> {
    #[inline]
    fn emit_chunk(&mut self, data: &[u8]) -> ::postcard::Result<()> {
        if self.sink_err.is_some() {
            return Err(::postcard::Error::SerializeBufferFull);
        }
        self.out.write(data).map_err(|err| {
            *self.sink_err = Some(err);
            ::postcard::Error::SerializeBufferFull
        })
    }

    #[inline]
    fn flush(&mut self) -> ::postcard::Result<()> {
        if self.sink_err.is_some() {
            return Err(::postcard::Error::SerializeBufferFull);
        }
        if self.len > 0 {
            let len = self.len;
            self.len = 0;
            self.out.write(&self.buf[..len]).map_err(|err| {
                *self.sink_err = Some(err);
                ::postcard::Error::SerializeBufferFull
            })?;
        }
        Ok(())
    }
}

impl<W: Writer + ?Sized> Flavor for EmitFlavor<'_, W> {
    type Output = ();

    #[inline]
    fn try_push(&mut self, data: u8) -> ::postcard::Result<()> {
        if let Some(slot) = self.buf.get_mut(self.len) {
            *slot = data;
            self.len += 1;
            return Ok(());
        }
        self.flush()?;
        self.buf[0] = data;
        self.len = 1;
        Ok(())
    }

    #[inline]
    fn try_extend(&mut self, data: &[u8]) -> ::postcard::Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        if data.len() >= EMIT_BUF_LEN {
            self.flush()?;
            return self.emit_chunk(data);
        }
        let end = self.len + data.len();
        if let Some(dst) = self.buf.get_mut(self.len..end) {
            dst.copy_from_slice(data);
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
        self.flush()
    }
}

impl<T: ::serde::Serialize + ?Sized> Encode<T> for Postcard {
    type Error = ::postcard::Error;

    #[inline]
    fn encode<W: Writer + ?Sized>(
        &self,
        value: &T,
        out: &mut W,
    ) -> Result<(), EncodeError<Self::Error, W::Error>> {
        if let Some(buf) = out.spare() {
            return match ::postcard::to_slice(value, buf) {
                Ok(written) => {
                    let len = written.len();
                    out.advance(len).map_err(EncodeError::Sink)
                }
                Err(::postcard::Error::SerializeBufferFull) => {
                    // Let `advance` poison the writer and produce its concrete `W::Error`.
                    let overflow = buf.len().saturating_add(1);
                    Err(EncodeError::Sink(out.advance(overflow).unwrap_err()))
                }
                Err(err) => Err(EncodeError::Format(err)),
            };
        }

        let mut sink_err = None;
        let result = ::postcard::serialize_with_flavor(
            value,
            EmitFlavor { out, sink_err: &mut sink_err, buf: [0u8; EMIT_BUF_LEN], len: 0 },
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
