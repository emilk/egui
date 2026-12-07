use crate::{KeyboardShortcut, Modifiers, data::FullKey};

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct KeyEvent {
    /// The logical and, if available, physical key that was pressed or released.
    ///
    /// See [`crate::Key`] for platform differences in logical keys.
    pub key: FullKey,

    /// Was it pressed or released?
    pub pressed: bool,

    /// If this is a `pressed` event, is it a key-repeat?
    ///
    /// On many platforms, holding down a key produces many repeated "pressed" events for it, so called key-repeats.
    /// Sometimes you will want to ignore such events, and this lets you do that.
    ///
    /// egui will automatically detect such repeat events and mark them as such here.
    /// Therefore, if you are writing an egui integration, you do not need to set this (just set it to `false`).
    pub repeat: bool,

    /// The state of the modifier keys at the time of the event.
    pub modifiers: Modifiers,
}

impl KeyEvent {
    /// Whether this event is exactly the given shortcut: the key matches,
    /// and no modifiers other than the shortcut's are held.
    ///
    /// See [`KeyboardShortcut::matches`] for the matching rules.
    #[inline]
    pub fn matches_shortcut(&self, shortcut: &KeyboardShortcut) -> bool {
        shortcut.matches(&self.key, self.modifiers)
    }

    /// Like [`Self::matches_shortcut`], but ignores extra Shift and Alt modifiers.
    ///
    /// See [`KeyboardShortcut::matches_logically`] for the matching rules.
    #[inline]
    pub fn matches_shortcut_logically(&self, shortcut: &KeyboardShortcut) -> bool {
        shortcut.matches_logically(&self.key, self.modifiers)
    }
}
