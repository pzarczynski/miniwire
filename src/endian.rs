crate::transparent_wrapper! {
    /// Explicit little-endian wire encoding wrapper.
    ///
    /// Multi-byte integer [`Header`](crate::header::Header)s and multi-byte
    /// [`Checksum`](crate::checksum::Checksum)s require `Le` or [`Be`] so wire byte order is
    /// never left implicit.
    pub struct Le;

    /// Explicit big-endian wire encoding wrapper.
    ///
    /// Multi-byte integer [`Header`](crate::header::Header)s and multi-byte
    /// [`Checksum`](crate::checksum::Checksum)s require [`Le`] or `Be` so wire byte order is
    /// never left implicit.
    pub struct Be;
}
