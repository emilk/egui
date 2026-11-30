use crate::{FullKey, Key, NamedKey, PhysicalKey, ShortcutKey};

/// The different ways to ask for a key, e.g. in [`crate::InputState::key_pressed`].
///
/// - "Is this the `A` key?": use [`Self::Shortcut`], e.g. `ShortcutKey::simple("a")`.
/// - "Was exactly this character typed?": use [`Self::Logical`], e.g. `Key::character("?")`.
/// - "Is this the key in the `W` position?" (e.g. for WASD movement):
///   use [`Self::Physical`], e.g. `PhysicalKey::Code(KeyCode::KeyW)`.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub enum KeyVariant {
    /// The key as typed, compared exactly.
    ///
    /// This includes the effect of Shift and Caps Lock:
    /// `Key::character("a")` does not match a press that types `A`.
    Logical(Key),

    /// The position of the key on the keyboard, independent of layout and modifiers.
    ///
    /// Never matches a key that the platform reports without a physical key.
    Physical(PhysicalKey),

    /// The key independent of Shift and Caps Lock, with fallbacks for non-Latin layouts.
    ///
    /// See [`FullKey::matches_shortcut_key`].
    Shortcut(ShortcutKey),
}

impl KeyVariant {
    pub fn equivalent(&self, key: &FullKey) -> bool {
        match self {
            Self::Logical(logical) => *logical == key.logical,
            Self::Physical(a) if let Some(b) = &key.physical => a == b,
            Self::Physical(_) => false,
            Self::Shortcut(shortcut) => key.matches_shortcut_key(shortcut),
        }
    }
}

impl From<Key> for KeyVariant {
    fn from(value: Key) -> Self {
        Self::Logical(value)
    }
}

impl From<NamedKey> for KeyVariant {
    fn from(value: NamedKey) -> Self {
        Self::Logical(value.into())
    }
}

impl From<PhysicalKey> for KeyVariant {
    fn from(value: PhysicalKey) -> Self {
        Self::Physical(value)
    }
}

impl From<ShortcutKey> for KeyVariant {
    fn from(value: ShortcutKey) -> Self {
        Self::Shortcut(value)
    }
}
