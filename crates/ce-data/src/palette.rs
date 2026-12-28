//! Sixteen-colour palettes, 0x00RRGGBB.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette(pub [u32; 16]);

impl Palette {
    /// Stand-in until the real colours are read.
    pub fn grey() -> Palette {
        Palette(std::array::from_fn(|i| i as u32 * 0x11_1111))
    }
}
