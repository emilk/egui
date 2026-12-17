use smol_str::StrExt as _;

use crate::{Key, NamedKey, PhysicalKey, data::FullKey};

/// A key used to match keyboard shortcuts.
///
/// Character values are lowercased. A shortcut can match the logical key or,
/// for some keys, the US QWERTY key at the same position.
/// See [`Self::matches`] for how keys are matched,
/// [`crate::KeyboardShortcut::matches`] for how modifiers are, and [`Key`] for
/// platform differences.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(transparent)]
pub struct ShortcutKey(Key);

impl ShortcutKey {
    /// Creates a shortcut key by lowercasing character values.
    ///
    /// This does not apply the physical-key fallback. Normally, use [`Self::from_full_key`]
    /// to map an input event to a shortcut key.
    pub fn new(key: Key) -> Self {
        Self(match key {
            Key::Character(c) => Key::Character(c.to_lowercase_smolstr()),
            named @ Key::Named(_) => named,
        })
    }

    /// Get the underlying key for this shortcut key.
    ///
    /// *NOTE*: if you're doing this for shortcut matching,
    /// consider using [`crate::KeyboardShortcut::matches`] or [`Self::matches`]
    pub fn key(&self) -> &Key {
        &self.0
    }

    pub const fn named(named: NamedKey) -> Self {
        Self(Key::Named(named))
    }

    pub const fn simple(key: &'static str) -> Self {
        assert!(
            key.is_ascii(),
            "simple shortcut keys must be lowercase ASCII"
        );
        let bytes = key.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let c = char::from_u32(bytes[i] as _)
                .expect("simple shortcut keys must be lowercase ASCII");
            assert!(
                !c.is_ascii_uppercase(),
                "simple shortcut keys must be lowercase ASCII"
            );
            i += 1;
        }
        Self(Key::character(key))
    }

    /// The layout-independent shortcut key for a logical key and the physical key that typed it.
    ///
    /// Named keys and ASCII characters use the logical key (`key`),
    /// so shortcuts follow the user's layout (e.g. `Cmd+Z` on AZERTY or Dvorak).
    ///
    /// The following keys use the character the physical key produces on a US layout instead
    /// (see [`PhysicalKey::us_layout_character`]), if there is one:
    /// - Non-ASCII characters (e.g. `"я"` on a Russian layout),
    ///   so that `Ctrl+Z` works on non-Latin layouts too.
    /// - Other characters on the digit keys (e.g. `"&"` on AZERTY, where `1` needs Shift),
    ///   so that `Ctrl+1` works without Shift.
    /// - [`NamedKey::Dead`] and [`NamedKey::Unidentified`]
    ///   (e.g. the `` ` `` key on a US International layout).
    ///
    /// The result is lowercased.
    ///
    /// ```
    /// # use egui::{Key, KeyCode, NamedKey, PhysicalKey, ShortcutKey};
    /// let shortcut_key = ShortcutKey::from_logical_and_physical;
    ///
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::KeyZ));
    /// assert_eq!(shortcut_key(&Key::character("я"), physical_key), ShortcutKey::simple("z"));
    /// assert_eq!(shortcut_key(&Key::character("Z"), physical_key), ShortcutKey::simple("z"));
    ///
    /// // AZERTY: the physical `KeyW` key types "z", so this is `Cmd+Z`.
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::KeyW));
    /// assert_eq!(shortcut_key(&Key::character("z"), physical_key), ShortcutKey::simple("z"));
    ///
    /// // AZERTY: the physical `Digit1` key types "&".
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::Digit1));
    /// assert_eq!(shortcut_key(&Key::character("&"), physical_key), ShortcutKey::simple("1"));
    ///
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::Backquote));
    /// assert_eq!(shortcut_key(&Key::Named(NamedKey::Dead), physical_key), ShortcutKey::simple("`"));
    /// ```
    pub fn from_logical_and_physical(key: &Key, physical_key: Option<PhysicalKey>) -> Self {
        if let Some(us_character) = physical_key.and_then(PhysicalKey::us_layout_character) {
            let is_digit = |s: &str| matches!(s.as_bytes(), [b] if b.is_ascii_digit());
            let use_us_layout = match key {
                Key::Character(character) => {
                    !character.is_ascii() || (is_digit(us_character) && !is_digit(character))
                }
                Key::Named(named_key) => {
                    matches!(named_key, NamedKey::Dead | NamedKey::Unidentified)
                }
            };
            if use_us_layout {
                // Safe to directly construct, since us_layout_character always returns lowercase.
                return Self(Key::character(us_character));
            }
        }
        Self::new(key.clone())
    }

    /// The layout-independent shortcut key for a pressed key.
    ///
    /// Uses [`Self::from_logical_and_physical`] on [`FullKey::logical`].
    /// See [`Self::matches`] for the other keys a press can match.
    pub fn from_full_key(key: &FullKey) -> Self {
        Self::from_logical_and_physical(&key.logical, key.physical)
    }

    /// Whether this is the given key, ignoring modifiers.
    ///
    /// Matches any of:
    /// - [`FullKey::logical`], ignoring case.
    /// - [`Self::from_full_key`], e.g. `";"` for `"ö"` on a German layout.
    ///
    /// Use [`crate::KeyboardShortcut::matches`] to also check modifiers.
    pub fn matches(&self, key: &FullKey) -> bool {
        *self == Self::new(key.logical.clone()) || *self == Self::from_full_key(key)
    }
}

impl From<NamedKey> for ShortcutKey {
    fn from(value: NamedKey) -> Self {
        Self::named(value)
    }
}
