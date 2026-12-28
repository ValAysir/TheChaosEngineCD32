/// Something short-lived to look at. It changes nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sight {
    /// Its middle, in map pixels.
    pub x: i32,
    pub y: i32,
    pub kind: SightKind,
    /// Ticks since it began.
    pub age: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SightKind {
    /// A shot meets a wall or runs out over something solid.
    Spark,
    /// A shot hits a monster or a person.
    Hit,
    /// A shot hits a node or something else that takes several.
    Clang,
    /// Something small, or large, is destroyed.
    Burst,
    Blast,
    /// A node starts up.
    Node,
    /// Something useful is picked up.
    Twinkle,
    /// A coin or treasure is picked up.
    Glint,
    /// The scenery changes here.
    Puff,
    /// Somebody comes back.
    Return,
}

impl SightKind {
    /// Ticks that it lasts.
    pub fn life(self) -> u8 {
        match self {
            SightKind::Spark | SightKind::Glint => 12,
            SightKind::Hit | SightKind::Clang => 10,
            SightKind::Twinkle | SightKind::Puff => 24,
            SightKind::Burst => 30,
            SightKind::Blast => 40,
            SightKind::Node | SightKind::Return => 32,
        }
    }
}

impl Sight {
    pub(crate) fn words(&self) -> [i64; 4] {
        [self.x.into(), self.y.into(), self.kind as i64, self.age.into()]
    }
}
