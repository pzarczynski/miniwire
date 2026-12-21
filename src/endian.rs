crate::transparent_wrapper! {
    /// Explicit little-endian wire encoding.
    ///
    /// Required on multi-byte integers and CRCs so wire byte order is never implicit.
    pub struct Le;

    /// Explicit big-endian wire encoding.
    ///
    /// Required on multi-byte integers and CRCs so wire byte order is never implicit.
    pub struct Be;
}
