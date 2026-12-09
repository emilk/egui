use super::*;

/// `winit` documents that when the IME is disabled, the integration should clear pending
/// preedit text. egui clears its composition on an empty preedit, so a `Disabled` must be
/// translated to one: otherwise text composed so far stays in the `TextEdit` as ordinary
/// text, with the cursor still in composition state.
#[test]
fn disabled_ime_clears_the_pending_preedit() {
    assert_eq!(
        egui_event_from_ime(&winit::event::Ime::Preedit("ce".to_owned(), None)),
        Some(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "ce".to_owned(),
            active_range_chars: None,
        }))
    );

    assert_eq!(
        egui_event_from_ime(&winit::event::Ime::Disabled),
        Some(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: String::new(),
            active_range_chars: None,
        }))
    );
}

/// The lifecycle-only event carries no egui event; `on_ime` only resets the IME cursor area.
#[test]
fn enabled_ime_is_not_an_egui_event() {
    assert_eq!(egui_event_from_ime(&winit::event::Ime::Enabled), None);
}

/// The active segment is byte-indexed by `winit` and char-indexed by egui: `"aé"` is
/// three bytes, and the range covering `"é"` must become the second char.
#[test]
fn preedit_active_range_is_converted_from_bytes_to_chars() {
    assert_eq!(
        egui_event_from_ime(&winit::event::Ime::Preedit("aé".to_owned(), Some((1, 3)))),
        Some(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "aé".to_owned(),
            active_range_chars: Some(1..2),
        }))
    );
}
