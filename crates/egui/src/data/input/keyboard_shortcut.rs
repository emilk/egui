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
    /// See [`ShortcutKey::matches`] for key matching
    /// and [`Modifiers::matches_exact`] for modifier matching.
    ///
    /// Use [`Self::matches_logically`] to ignore extra Shift and Alt modifiers.
    pub fn matches(&self, key: &FullKey, modifiers: Modifiers) -> bool {
        modifiers.matches_exact(self.modifiers) && self.shortcut_key.matches(key)
    }

    /// Like [`Self::matches`], but ignores extra Shift and Alt modifiers,
    /// as [`Modifiers::matches_logically`] does.
    ///
    /// For example, `Cmd+Shift+S` also matches `Cmd` + `"s"`,
    /// so check for the most specific shortcut first.
    pub fn matches_logically(&self, key: &FullKey, modifiers: Modifiers) -> bool {
        modifiers.matches_logically(self.modifiers) && self.shortcut_key.matches(key)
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
