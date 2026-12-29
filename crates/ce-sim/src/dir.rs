/// The eight facings, in the order the character sprites use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir8 {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Dir8 {
    pub const ALL: [Dir8; 8] = [Dir8::N, Dir8::NE, Dir8::E, Dir8::SE, Dir8::S, Dir8::SW, Dir8::W, Dir8::NW];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The facing that closes on an offset; `None` when there is nothing to close.
    pub fn toward(dx: i32, dy: i32) -> Option<Dir8> {
        let want = (dx.signum(), dy.signum());
        Dir8::ALL.into_iter().find(|d| d.step() == want)
    }

    /// Unit step, y downwards.
    pub fn step(self) -> (i32, i32) {
        [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)][self.index()]
    }
}
