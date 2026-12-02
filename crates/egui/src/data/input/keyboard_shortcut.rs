use crate::{FullKey, Key, NamedKey, ShortcutKey};

use super::{ModifierNames, Modifiers};

/// A keyboard shortcut, e.g. `Ctrl+Alt+W`.
///
/// Can be used with [`crate::InputState::consume_shortcut`]
/// and [`crate::Context::format_shortcut`].
///
/// See [`Self::matches`] for how a key press is matched against a shortcut.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct KeyboardShortcut {
    pub modifiers: Modifiers,

    pub shortcut_key: ShortcutKey,
}

impl KeyboardShortcut {
    pub const fn new(modifiers: Modifiers, shortcut_key: ShortcutKey) -> Self {
        Self {
            modifiers,
            shortcut_key,
        }
    }

    /// Whether pressing `key` while holding `modifiers` is exactly this shortcut:
    /// the key matches, and no modifiers other than the shortcut's are held.
    ///
    /// See [`ShortcutKey::matches`] for key matching.
    ///
    /// Shift is special, since it can change the key (see [`crate::FullKey::unmodified`]).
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
    /// Use [`Self::matches_logically`] to ignore extra Shift and Alt modifiers.
    pub fn matches(&self, key: &FullKey, modifiers: Modifiers) -> bool {
        modifiers.alt == self.modifiers.alt
            && modifiers.cmd_ctrl_matches(self.modifiers)
            && self.matches_key_and_shift(key, modifiers, false)
    }

    /// Like [`Self::matches`], but ignores extra Shift and Alt modifiers,
    /// as [`Modifiers::matches_logically`] does.
    ///
    /// For example, `Cmd+Shift+S` also matches `Cmd` + `"s"`,
    /// so check for the most specific shortcut first.
    ///
    /// Shift is not ignored if it changed the key:
    /// `Cmd+Shift+=` on a US layout still does not match `Cmd` + `"="`.
    pub fn matches_logically(&self, key: &FullKey, modifiers: Modifiers) -> bool {
        modifiers.matches_logically(self.modifiers)
            && self.matches_key_and_shift(key, modifiers, true)
    }

    /// The key and Shift are checked together, since Shift can change the key.
    fn matches_key_and_shift(
        &self,
        key: &FullKey,
        modifiers: Modifiers,
        ignore_extra_shift: bool,
    ) -> bool {
        if self.modifiers.shift && !modifiers.shift {
            return false;
        }

        let unshifted = ShortcutKey::unshifted(key, modifiers);

        if modifiers.shift && !self.modifiers.shift {
            let logical = ShortcutKey::new(key.logical.clone());
            // Shift is only part of the key if it produced something other than a letter:
            // `Cmd+Shift+A` is never `Cmd` + `"a"`, whatever the key types without Shift.
            let shift_changed_key = !logical.is_letter()
                && unshifted
                    .as_ref()
                    .is_some_and(|unshifted| *unshifted != logical);
            if shift_changed_key {
                // Shift is part of the key (e.g. `+` is `Shift+=`), so only the shifted key matches.
                return logical == self.shortcut_key;
            }
            if !ignore_extra_shift {
                return false;
            }
        }

        self.shortcut_key.matches(key) || unshifted.as_ref() == Some(&self.shortcut_key)
    }

    pub fn format(&self, names: &ModifierNames<'_>, is_mac: bool) -> String {
        let mut s = names.format(&self.modifiers, is_mac);
        if !s.is_empty() {
            s += names.concat;
        }
        if names.is_short {
            s += self.shortcut_key.key().symbol_or_name();
        } else {
            s += self.shortcut_key.key().name();
        }
        s
    }

    /// Would consuming this shortcut interfere with editing text
    /// (e.g. moving the text cursor, or typing a space)?
    ///
    /// This is true for any shortcut without modifiers (e.g. `Space`, `A`, `Delete`),
    /// as well as for shortcuts using keys that are commonly combined with modifiers
    /// when editing text (e.g. `Alt+ArrowLeft` to move one word, or `Shift+Home` to select to the start of a line).
    ///
    /// Such shortcuts should only be consumed when no text field has keyboard focus.
    /// See also [`crate::Memory::focused`] and [`crate::Context::egui_wants_keyboard_input`].
    ///
    /// ```
    /// # use egui::{KeyboardShortcut, Modifiers, NamedKey, ShortcutKey};
    /// assert!(KeyboardShortcut::new(Modifiers::NONE, ShortcutKey::simple(" ")).conflicts_with_text_editing());
    /// assert!(KeyboardShortcut::new(Modifiers::ALT, NamedKey::ArrowLeft.into()).conflicts_with_text_editing());
    /// assert!(!KeyboardShortcut::new(Modifiers::COMMAND, ShortcutKey::simple("s")).conflicts_with_text_editing());
    /// ```
    pub fn conflicts_with_text_editing(&self) -> bool {
        self.modifiers.is_none()
            || *self.shortcut_key.key() == Key::character(" ")
            || matches!(
                *self.shortcut_key.key(),
                Key::Named(
                    NamedKey::ArrowLeft
                        | NamedKey::ArrowRight
                        | NamedKey::ArrowUp
                        | NamedKey::ArrowDown
                        | NamedKey::Home
                        | NamedKey::End
                )
            )
    }
}

#[test]
fn format_kb_shortcut() {
    let cmd_shift_f = KeyboardShortcut::new(
        Modifiers::COMMAND | Modifiers::SHIFT,
        ShortcutKey::simple("f"),
    );
    assert_eq!(
        cmd_shift_f.format(&ModifierNames::NAMES, false),
        "Ctrl+Shift+F"
    );
    assert_eq!(
        cmd_shift_f.format(&ModifierNames::NAMES, true),
        "Shift+Cmd+F"
    );
    assert_eq!(cmd_shift_f.format(&ModifierNames::SYMBOLS, false), "⌃⇧F");
    assert_eq!(cmd_shift_f.format(&ModifierNames::SYMBOLS, true), "⇧⌘F");
}
