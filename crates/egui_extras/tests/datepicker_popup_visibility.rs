#![cfg(feature = "datepicker")]

//! Regression test for the open state of the [`egui_extras::DatePickerButton`] popup.

use core::cell::Cell;
use std::rc::Rc;

use egui_extras::DatePickerButton;
use egui_kittest::{Harness, kittest::Queryable as _};
use jiff::civil::Date;

#[test]
fn popup_does_not_reopen_after_the_button_was_hidden() {
    let mut date = Date::new(2024, 6, 15).unwrap();
    let show = Rc::new(Cell::new(true));
    let show_in_ui = Rc::clone(&show);
    let mut harness = Harness::builder()
        .with_accessibility_check(false)
        .build_ui(move |ui| {
            if show_in_ui.get() {
                ui.add(
                    DatePickerButton::new(&mut date)
                        .id_salt("datepicker")
                        .show_icon(false),
                );
            }
        });

    harness.run();
    harness.get_by_label("2024-06-15").click();
    harness.run();
    assert!(
        harness.query_by_label("Save").is_some(),
        "clicking the button opens the popup"
    );

    // Hide the button for a few frames, then show it again without interacting.
    show.set(false);
    harness.run();
    assert!(
        harness.query_by_label("Save").is_none(),
        "hiding the button hides the popup"
    );

    show.set(true);
    harness.run();
    assert!(
        harness.query_by_label("Save").is_none(),
        "the popup must not reopen by itself when the button is shown again"
    );
}
