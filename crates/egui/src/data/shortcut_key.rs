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

    /// Get the underlying key for this shortcut key.
    ///
    /// *NOTE*: if you're doing this for shortcut matching,
    /// consider using [`KeyEvent::matches_shortcut`] or [`FullKey::matches_shortcut_key`]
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
}

impl From<NamedKey> for ShortcutKey {
    fn from(value: NamedKey) -> Self {
        Self::named(value)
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
    /// Whether this event is exactly the given shortcut: the key matches,
    /// and no modifiers other than the shortcut's are held.
    ///
    /// See [`FullKey::matches_shortcut_key`] for key matching.
    ///
    /// Shift is special, since it can change the key (see [`FullKey::unmodified`]).
    /// A shortcut names either the shifted key without Shift, or the unshifted key with Shift.
    /// For example, `Cmd+Shift+=` on a US layout matches `Cmd` + `"+"` and
    /// `Cmd+Shift` + `"="`, but not `Cmd` + `"="`.
    ///
    /// Shift is never part of a letter key, even on layouts where it changes more than
    /// the case (e.g. `"ש"` to `"A"` on a Hebrew layout):
    /// `Cmd+Shift+A` only matches `Cmd+Shift` + `"a"`.
    ///
    /// Where the platform does not report the unmodified key (web, Android, iOS),
    /// the US-layout character of the physical key stands in for it while Shift is held.
    /// That is a guess on other layouts, so prefer naming the shifted key (`Cmd` + `"+"`).
    ///
    /// Use [`Self::matches_shortcut_logically`] to ignore extra Shift and Alt modifiers.
    pub fn matches_shortcut(&self, shortcut: &KeyboardShortcut) -> bool {
        self.modifiers.alt == shortcut.modifiers.alt
            && self.modifiers.cmd_ctrl_matches(shortcut.modifiers)
            && self.matches_key_and_shift(shortcut, false)
    }

    /// Like [`Self::matches_shortcut`], but ignores extra Shift and Alt modifiers,
    /// as [`crate::Modifiers::matches_logically`] does.
    ///
    /// For example, `Cmd+Shift+S` also matches `Cmd` + `"s"`,
    /// so check for the most specific shortcut first.
    ///
    /// Shift is not ignored if it changed the key:
    /// `Cmd+Shift+=` on a US layout still does not match `Cmd` + `"="`.
    pub fn matches_shortcut_logically(&self, shortcut: &KeyboardShortcut) -> bool {
        self.modifiers.matches_logically(shortcut.modifiers)
            && self.matches_key_and_shift(shortcut, true)
    }

    /// The key and Shift are checked together, since Shift can change the key.
    fn matches_key_and_shift(&self, shortcut: &KeyboardShortcut, ignore_extra_shift: bool) -> bool {
        if shortcut.modifiers.shift && !self.modifiers.shift {
            return false;
        }

        let logical = ShortcutKey::new(self.key.logical.clone());
        let unshifted = self.unshifted_shortcut_key();

        if self.modifiers.shift && !shortcut.modifiers.shift {
            // Shift is only part of the key if it produced something other than a letter:
            // `Cmd+Shift+A` is never `Cmd` + `"a"`, whatever the key types without Shift.
            let logical_is_letter =
                matches!(&self.key.logical, Key::Character(character) if is_letter(character));
            let shift_changed_key = !logical_is_letter
                && unshifted
                    .as_ref()
                    .is_some_and(|unshifted| *unshifted != logical);
            if shift_changed_key {
                // Shift is part of the key (e.g. `+` is `Shift+=`), so only the shifted key matches.
                return logical == shortcut.shortcut_key;
            }
            if !ignore_extra_shift {
                return false;
            }
        }

        logical == shortcut.shortcut_key
            || unshifted.as_ref() == Some(&shortcut.shortcut_key)
            || self.key.shortcut_key() == shortcut.shortcut_key
    }

    /// The key without Shift applied, if it is known or can be guessed.
    fn unshifted_shortcut_key(&self) -> Option<ShortcutKey> {
        if self.key.location == KeyLocation::Numpad {
            return None; // See `FullKey::unmodified_for_shortcuts`.
        }
        if let Some(unmodified) = self.key.unmodified_shortcut_key() {
            return Some(unmodified);
        }

        // The platform did not report the unmodified key, so guess what Shift changed.
        if !self.modifiers.shift {
            return None;
        }
        let Key::Character(character) = &self.key.logical else {
            return None;
        };
        if is_letter(character) {
            return None; // Shift only changes the case of letters.
        }
        let us_character = self.key.physical?.us_layout_character()?;
        // Safe to directly construct, since us_layout_character always returns lowercase.
        Some(ShortcutKey(Key::character(us_character)))
    }
}

fn is_letter(character: &str) -> bool {
    character.chars().any(char::is_alphabetic)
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
