use crate::{Key, PhysicalKey};

/// A key's logical and, if known, physical identity.
///
/// Comparing a [`FullKey`] with a [`Key`] compares only the logical key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct FullKey {
    /// Most of the time, it's the logical key, heeding the active keymap -- for instance, if the user has Dvorak
    /// keyboard layout, it will be taken into account.
    ///
    /// If it's impossible to determine the logical key on desktop platforms (say, in case of non-Latin letters),
    /// this falls back to the value of the corresponding physical key. This is necessary for proper work of
    /// standard shortcuts that only respond to Latin-based bindings (such as `Ctrl` + `V`).
    pub logical: Key,

    /// The physical key, corresponding to the actual position on the keyboard.
    ///
    /// This ignores keymaps, so it is generally not recommended for text or shortcuts.
    /// It can be useful for things like games, where e.g. the physical location of WASD on
    /// QWERTY should always map to movement, even if the user is using Dvorak or AZERTY.
    pub physical: Option<PhysicalKey>,
}

impl FullKey {
    #[inline]
    pub fn new(logical: Key, physical: Option<PhysicalKey>) -> Self {
        Self { logical, physical }
    }

    #[inline]
    pub fn with_physical(mut self, physical: PhysicalKey) -> Self {
        self.physical = Some(physical);
        self
    }

    /// Whether these keys refer to the same keyboard key.
    ///
    /// Compares physical keys if both are known; otherwise compares logical keys.
    /// egui uses this to pair releases with presses when the logical key changes,
    /// for example when Shift changes a number into a symbol.
    /// Without a physical key, such changes cannot be matched.
    #[inline]
    pub fn is_same_key(&self, other: &Self) -> bool {
        match (self.physical, other.physical) {
            (Some(a), Some(b)) => a == b,
            _ => self.logical == other.logical,
        }
    }
}

impl PartialEq<Key> for FullKey {
    fn eq(&self, other: &Key) -> bool {
        self.logical == *other
    }
}

impl From<Key> for FullKey {
    fn from(logical: Key) -> Self {
        Self::new(logical, None)
    }
}
