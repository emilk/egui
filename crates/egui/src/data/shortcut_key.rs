use core::ops::{Deref, DerefMut};

use smol_str::StrExt as _;

use crate::{Key, KeyEvent, KeyLocation, KeyboardShortcut, NamedKey, PhysicalKey, data::FullKey};

/// A key used to match keyboard shortcuts.
///
/// Character values are lowercased. A shortcut can match the logical key, the
/// unmodified key, or, for some keys, the US QWERTY key at the same position.
/// For example, `Shift+=` on a US layout can match `"+"` or `"="`.
/// See [`KeyEvent::matches_shortcut`] for the matching rules and [`Key`] for
/// platform differences.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[repr(transparent)]
pub struct ShortcutKey(Key);

impl ShortcutKey {
    /// Creates a shortcut key by lowercasing character values.
    ///
    /// This does not apply the physical-key fallback. Normally, use [`FullKey::shortcut_key`]
    /// or [`Key::shortcut_key`] to map an input event to a shortcut key.
    pub fn new(key: Key) -> Self {
        Self(match key {
            Key::Character(c) => Key::Character(c.to_lowercase_smolstr()),
            named @ Key::Named(_) => named,
        })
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
}

pub trait ShortcutKeyExt {
    /// The key to use when matching keyboard shortcuts.
    ///
    /// See [`Key::shortcut_key`] for more detail.
    fn shortcut_key(&self) -> ShortcutKey;
}

impl ShortcutKeyExt for NamedKey {
    fn shortcut_key(&self) -> ShortcutKey {
        ShortcutKey(Key::Named(*self))
    }
}

impl FullKey {
    /// The key to use for layout-independent shortcut matching.
    ///
    /// Uses [`Key::shortcut_key`] on [`Self::unmodified`] if known, or
    /// [`Self::logical`] otherwise. See [`Self::matches_shortcut_key`] for other matches.
    ///
    /// Numpad keys always use [`Self::logical`], so that shortcuts follow Num Lock.
    pub fn shortcut_key(&self) -> ShortcutKey {
        self.unmodified_for_shortcuts()
            .unwrap_or(&self.logical)
            .shortcut_key(self.physical)
    }

    /// Whether `shortcut_key` matches this key, ignoring modifiers.
    ///
    /// Matches any of:
    /// - [`Self::logical`], e.g. `"+"` for `Shift+=` on a US layout.
    /// - [`Self::unmodified`], e.g. `"="` for `Shift+=`.
    /// - [`Self::shortcut_key`], e.g. `";"` for `"ö"` on a German layout.
    ///
    /// Use [`KeyEvent::matches_shortcut`] to also check modifiers.
    pub fn matches_shortcut_key(&self, shortcut_key: &ShortcutKey) -> bool {
        ShortcutKey::new(self.logical.clone()) == *shortcut_key
            || self.is_unmodified_key(shortcut_key)
    }

    /// [`Self::unmodified`], unless this is a numpad key.
    ///
    /// Num Lock decides what a numpad key is, but some platforms treat it as a modifier,
    /// so the unmodified key of `1` can be `End`. A shortcut on `End` must not match that.
    fn unmodified_for_shortcuts(&self) -> Option<&Key> {
        if self.location == KeyLocation::Numpad {
            None
        } else {
            self.unmodified.as_ref()
        }
    }

    fn unmodified_shortcut_key(&self) -> Option<ShortcutKey> {
        self.unmodified_for_shortcuts()
            .cloned()
            .map(ShortcutKey::new)
    }

    /// Whether `shortcut_key` matches the unmodified key or its US-layout equivalent.
    fn is_unmodified_key(&self, shortcut_key: &ShortcutKey) -> bool {
        self.unmodified_shortcut_key().as_ref() == Some(shortcut_key)
            || self.shortcut_key() == *shortcut_key
    }
}

impl KeyEvent {
    /// Whether this event matches a shortcut's modifiers and key.
    ///
    /// [`Modifiers::matches_logically`] ignores extra Shift and Alt modifiers.
    /// See [`FullKey::matches_shortcut_key`] for key matching.
    ///
    /// Exception: if Shift changed the key (see [`FullKey::unmodified`]), a shortcut
    /// naming the unmodified key must include Shift. For example, `Cmd+Shift+=`
    /// on a US layout matches `Cmd` + `"+"` and `Cmd+Shift` + `"="`, but not `Cmd` + `"="`.
    pub fn matches_shortcut(&self, shortcut: &KeyboardShortcut) -> bool {
        if !self.modifiers.matches_logically(shortcut.modifiers) {
            return false;
        }

        let logical = ShortcutKey::new(self.key.logical.clone());
        if logical == shortcut.shortcut_key {
            return true;
        }

        // Shift only changes the case of letters, which `ShortcutKey` ignores.
        let shift_changed_key = self.modifiers.shift
            && self
                .key
                .unmodified_shortcut_key()
                .is_some_and(|unmodified| unmodified != logical);
        if shift_changed_key && !shortcut.modifiers.shift {
            return false;
        }

        self.key.is_unmodified_key(&shortcut.shortcut_key)
    }
}

impl Key {
    /// The layout-independent key to use when matching keyboard shortcuts.
    ///
    /// Named keys and ASCII characters use the logical key (`self`),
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
    /// The result is lowercased. Modifiers can affect the logical key (see [`Key`]),
    /// which is why [`FullKey::shortcut_key`] prefers [`FullKey::unmodified`].
    ///
    /// ```
    /// # use egui::{Key, KeyCode, NamedKey, PhysicalKey, ShortcutKey};
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::KeyZ));
    /// assert_eq!(Key::character("я").shortcut_key(physical_key), ShortcutKey::simple("z"));
    /// assert_eq!(Key::character("Z").shortcut_key(physical_key), ShortcutKey::simple("z"));
    ///
    /// // AZERTY: the physical `KeyW` key types "z", so this is `Cmd+Z`.
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::KeyW));
    /// assert_eq!(Key::character("z").shortcut_key(physical_key), ShortcutKey::simple("z"));
    ///
    /// // AZERTY: the physical `Digit1` key types "&".
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::Digit1));
    /// assert_eq!(Key::character("&").shortcut_key(physical_key), ShortcutKey::simple("1"));
    ///
    /// let physical_key = Some(PhysicalKey::Code(KeyCode::Backquote));
    /// assert_eq!(Key::Named(NamedKey::Dead).shortcut_key(physical_key), ShortcutKey::simple("`"));
    /// ```
    pub fn shortcut_key(&self, physical_key: Option<PhysicalKey>) -> ShortcutKey {
        if let Some(us_character) = physical_key.and_then(PhysicalKey::us_layout_character) {
            let is_digit = |s: &str| matches!(s.as_bytes(), [b] if b.is_ascii_digit());
            let use_us_layout = match self {
                Self::Character(character) => {
                    !character.is_ascii() || (is_digit(us_character) && !is_digit(character))
                }
                Self::Named(named_key) => {
                    matches!(named_key, NamedKey::Dead | NamedKey::Unidentified)
                }
            };
            if use_us_layout {
                // Safe to directly construct, since us_layout_character always returns lowercase.
                return ShortcutKey(Self::character(us_character));
            }
        }
        ShortcutKey::new(self.clone())
    }
}

impl DerefMut for ShortcutKey {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Deref for ShortcutKey {
    type Target = Key;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
