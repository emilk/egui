pub use keyboard_types::Location as KeyLocation;

use crate::{Key, NamedKey, PhysicalKey, ShortcutKey};

/// A key's logical and, if known, physical identity.
///
/// Comparing a [`FullKey`] with a [`Key`] or [`NamedKey`] compares only the logical key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct FullKey {
    /// The logical key, heeding the active keymap -- for instance, if the user has a Dvorak
    /// keyboard layout, it will be taken into account.
    ///
    /// Includes modifiers: on a US layout, `Shift+1` is `"!"` and `Shift+A` is `"A"`.
    /// See [`Key`] for details.
    ///
    /// [`NamedKey::Unidentified`] if the integration couldn't determine the logical key
    /// (but it may still know the [`Self::physical`] key).
    pub logical: Key,

    /// The logical key without modifiers, if known.
    ///
    /// For example, `Shift+=` on a US layout has logical key `"+"` and unmodified key `"="`.
    /// Shortcuts can match either; see [`crate::KeyboardShortcut::matches`].
    ///
    /// `None` on platforms that only report the modified key, such as the web.
    ///
    /// For [`KeyLocation::Numpad`] keys, some platforms treat Num Lock as a modifier and report
    /// e.g. `End` as the unmodified key of `1`. Shortcut matching therefore ignores this field
    /// for numpad keys.
    pub unmodified: Option<Key>,

    /// The physical key, corresponding to the actual position on the keyboard.
    ///
    /// This ignores keymaps, so it is generally not recommended for text or shortcuts.
    /// It can be useful for things like games, where e.g. the physical location of WASD on
    /// QWERTY should always map to movement, even if the user is using Dvorak or AZERTY.
    pub physical: Option<PhysicalKey>,

    /// Where the key is on the keyboard.
    ///
    /// This tells apart keys with the same logical key, e.g. the left and right Shift keys,
    /// or `1` on the digit row and on the numpad.
    ///
    /// [`KeyLocation::Standard`] if the key only exists in one place,
    /// or if the integration can't tell.
    pub location: KeyLocation,
}

impl FullKey {
    #[inline]
    pub fn new(logical: Key, physical: Option<PhysicalKey>) -> Self {
        Self {
            logical,
            unmodified: None,
            physical,
            location: KeyLocation::Standard,
        }
    }

    #[inline]
    pub fn with_unmodified(mut self, unmodified: Key) -> Self {
        self.unmodified = Some(unmodified);
        self
    }

    #[inline]
    pub fn with_physical(mut self, physical: PhysicalKey) -> Self {
        self.physical = Some(physical);
        self
    }

    #[inline]
    pub fn with_location(mut self, location: KeyLocation) -> Self {
        self.location = location;
        self
    }

    /// Is anything known about this key, i.e. is either the logical key not
    /// [`NamedKey::Unidentified`], or the physical key known?
    ///
    /// Integrations should only send key events for identified keys.
    #[inline]
    pub fn is_identified(&self) -> bool {
        self.logical != NamedKey::Unidentified || self.physical.is_some()
    }

    /// The key to use for layout-independent shortcut matching.
    ///
    /// See [`ShortcutKey::from_full_key`].
    #[inline]
    pub fn shortcut_key(&self) -> ShortcutKey {
        ShortcutKey::from_full_key(self)
    }

    /// Whether `shortcut_key` matches this key, ignoring modifiers.
    ///
    /// See [`ShortcutKey::matches`].
    #[inline]
    pub fn matches_shortcut_key(&self, shortcut_key: &ShortcutKey) -> bool {
        shortcut_key.matches(self)
    }

    /// Whether these keys refer to the same keyboard key.
    ///
    /// Compares physical keys if both are known; otherwise compares logical keys,
    /// ignoring letter case. egui uses this to pair releases with presses when the
    /// logical key changes, for example when Shift changes a number into a symbol.
    /// Without a physical key, changes other than letter case cannot be matched.
    #[inline]
    pub fn is_same_key(&self, other: &Self) -> bool {
        match (self.physical, other.physical) {
            (Some(a), Some(b)) => a == b,
            _ => match (&self.logical, &other.logical) {
                // Shift and Caps Lock change the case of a letter key, but not which key it is.
                (Key::Character(a), Key::Character(b)) => a
                    .chars()
                    .flat_map(char::to_lowercase)
                    .eq(b.chars().flat_map(char::to_lowercase)),
                (a, b) => a == b,
            },
        }
    }
}

impl PartialEq<Key> for FullKey {
    fn eq(&self, other: &Key) -> bool {
        self.logical == *other
    }
}

impl PartialEq<NamedKey> for FullKey {
    fn eq(&self, other: &NamedKey) -> bool {
        self.logical == *other
    }
}

impl From<Key> for FullKey {
    fn from(logical: Key) -> Self {
        Self::new(logical, None)
    }
}

impl From<NamedKey> for FullKey {
    fn from(logical: NamedKey) -> Self {
        Key::Named(logical).into()
    }
}
