use ::crc::{Crc, Digest, Table};

use super::{Checksum, ChecksumDigest};
use crate::endian::{Be, Le};

macro_rules! impl_crc_endian {
    ($wrapper:ident, $to_bytes:ident; $($width:ty),* $(,)?) => {
        $(impl_crc_endian!(@lanes $wrapper, $to_bytes, $width; 0, 1, 16);)*
    };

    (@checksum $target:ty, $wrapper:ident, $to_bytes:ident, $width:ty, $lanes:literal) => {
        impl Checksum for $target {
            type Digest<'a> = $wrapper<Digest<'a, $width, Table<$lanes>>>
            where
                Self: 'a;
            const LEN: usize = core::mem::size_of::<$width>();

            #[inline]
            fn digest(&self) -> Self::Digest<'_> {
                $wrapper(self.0.digest())
            }

            #[inline]
            fn verify(&self, payload: &[u8], trailer: &[u8]) -> bool {
                trailer.len() == Self::LEN
                    && self.0.checksum(payload).$to_bytes().as_slice() == trailer
            }
        }
    };

    (@lanes $wrapper:ident, $to_bytes:ident, $width:ty; $($lanes:literal),* $(,)?) => { $(
        impl_crc_endian!(@checksum $wrapper<Crc<$width, Table<$lanes>>>, $wrapper, $to_bytes, $width, $lanes);
        impl_crc_endian!(@checksum $wrapper<&Crc<$width, Table<$lanes>>>, $wrapper, $to_bytes, $width, $lanes);

        impl ChecksumDigest for $wrapper<Digest<'_, $width, Table<$lanes>>> {
            type Output = [u8; core::mem::size_of::<$width>()];

            #[inline]
            fn update(&mut self, bytes: &[u8]) {
                self.0.update(bytes);
            }

            #[inline]
            fn finalize(self) -> [u8; core::mem::size_of::<$width>()] {
                self.0.finalize().$to_bytes()
            }
        }
    )* };
}

macro_rules! impl_crc_u8 {
    ($($lanes:literal),* $(,)?) => { $(
        impl Checksum for Crc<u8, Table<$lanes>> {
            type Digest<'a> = Digest<'a, u8, Table<$lanes>>
            where
                Self: 'a;
            const LEN: usize = 1;

            #[inline]
            fn digest(&self) -> Self::Digest<'_> {
                Crc::<u8, Table<$lanes>>::digest(self)
            }

            #[inline]
            fn verify(&self, payload: &[u8], trailer: &[u8]) -> bool {
                trailer.len() == Self::LEN && [self.checksum(payload)].as_slice() == trailer
            }
        }

        impl ChecksumDigest for Digest<'_, u8, Table<$lanes>> {
            type Output = [u8; 1];

            #[inline]
            fn update(&mut self, bytes: &[u8]) {
                Digest::<u8, Table<$lanes>>::update(self, bytes);
            }

            #[inline]
            fn finalize(self) -> [u8; 1] {
                [Digest::<u8, Table<$lanes>>::finalize(self)]
            }
        }
    )* };
}

impl_crc_u8!(0, 1, 16);

impl_crc_endian!(Le, to_le_bytes; u8, u16, u32, u64, u128);
impl_crc_endian!(Be, to_be_bytes; u8, u16, u32, u64, u128);
