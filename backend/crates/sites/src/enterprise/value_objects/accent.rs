#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accent {
    #[default]
    Black,
    Gray,
    Red,
    Orange,
    Mustard,
    Green,
    Blue,
    Purple,
    Pink,
}

impl Accent {
    pub const ALL: [Self; 9] = [
        Self::Black,
        Self::Gray,
        Self::Red,
        Self::Orange,
        Self::Mustard,
        Self::Green,
        Self::Blue,
        Self::Purple,
        Self::Pink,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::Gray => "gray",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Mustard => "mustard",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == value)
    }
}
