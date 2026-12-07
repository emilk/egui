use crate::{FullKey, Key, PhysicalKey};

/// The different ways to ask for a key, e.g. in [`crate::InputState::key_pressed`].
///
/// - "Was this key pressed, as labeled by the user's layout?": use [`Self::Logical`], e.g. `Key::A`.
/// - "Is this the key in the `W` position?" (e.g. for WASD movement):
///   use [`Self::Physical`], e.g. `PhysicalKey::Code(KeyCode::KeyW)`.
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
