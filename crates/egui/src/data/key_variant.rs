use crate::{FullKey, Key, PhysicalKey};

/// The different ways to refer to a key, e.g. in [`crate::InputState::key_pressed`].
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub enum KeyVariant {
    /// The logical key, heeding the active keymap. See [`FullKey::logical`].
    Logical(Key),

    /// The position of the key on the keyboard, independent of layout and modifiers.
    ///
    /// Never matches a key that the platform reports without a physical key.
    Physical(PhysicalKey),
}

impl KeyVariant {
    pub fn equivalent(&self, key: &FullKey) -> bool {
        match self {
            Self::Logical(logical) => *logical == key.logical,
            Self::Physical(a) if let Some(b) = &key.physical => a == b,
            Self::Physical(_) => false,
        }
    }
}

impl From<Key> for KeyVariant {
    fn from(value: Key) -> Self {
        Self::Logical(value)
    }
}

impl From<PhysicalKey> for KeyVariant {
    fn from(value: PhysicalKey) -> Self {
        Self::Physical(value)
    }
}
