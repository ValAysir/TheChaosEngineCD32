/// The next of a fixed row of numbers from 0 up to `n`; the row is part of the world.
pub(crate) fn pick(seed: &mut u32, n: u32) -> u32 {
    *seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
    (*seed >> 16) % n.max(1)
}
