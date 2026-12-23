//! The key that accepts a suggested command.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcceptKey {
    Tab,
    Right,
}

impl AcceptKey {
    pub const ALL: [Self; 2] = [Self::Right, Self::Tab];

    /// What the key is called in key presses, and in the file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Tab => "tab",
            Self::Right => "right",
        }
    }

    /// What it says on the key.
    pub fn label(self) -> &'static str {
        match self {
            Self::Tab => "Tab",
            Self::Right => "→",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.key() == key)
    }
}
