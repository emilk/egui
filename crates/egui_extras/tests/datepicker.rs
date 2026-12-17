#![cfg(feature = "datepicker")]

//! Regression tests for [`egui_extras::DatePickerButton`].

use egui_extras::DatePickerButton;
use egui_kittest::{Harness, kittest::Queryable as _};
use jiff::civil::Date;

/// Clicking the button while the picker is open should close it again.
#[test]
fn clicking_the_button_again_closes_the_picker() {
    let mut date = Date::new(2024, 6, 15).unwrap();
    let mut harness = Harness::builder()
        // The combo boxes in the popup have no accessible name yet.
        .with_accessibility_check(false)
        .build_ui(|ui| {
            // The calendar icon needs an emoji font, which the test fonts do not have.
            ui.add(
                DatePickerButton::new(&mut date)
                    .id_salt("datepicker")
                    .show_icon(false),
            );
        });

    harness.run();
    assert!(
        harness.query_by_label("Save").is_none(),
        "picker starts closed"
    );

    harness.get_by_label("2024-06-15").click();
    harness.run();
    assert!(
        harness.query_by_label("Save").is_some(),
        "picker opens on click"
    );

    harness.get_by_label("2024-06-15").click();
    harness.run();
    assert!(
        harness.query_by_label("Save").is_none(),
        "picker closes when the button is clicked again"
    );
}
