#![cfg(feature = "datepicker")]

//! Regression tests for the state of the [`egui_extras::DatePickerButton`] popup.

use egui_extras::DatePickerButton;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use jiff::civil::Date;

/// The date shown by the year/month/day combo boxes of the open popup.
fn popup_date(harness: &Harness<'_>) -> (String, String, String) {
    let mut combos = harness.query_all_by_role(egui::accesskit::Role::ComboBox);
    let value = |combo: egui_kittest::Node<'_>| combo.accesskit_node().value().unwrap_or_default();
    (
        value(combos.next().expect("year combo box")),
        value(combos.next().expect("month combo box")),
        value(combos.next().expect("day combo box")),
    )
}

/// Reopening the picker after it was dismissed without saving must start from the
/// current selection, not from the date that was browsed to before the dismissal.
#[test]
fn reopening_the_picker_starts_from_the_selection() {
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
            if ui.button("tomorrow").clicked() {
                date = date.tomorrow().unwrap();
            }
        });

    // Open the picker and browse to another month.
    harness.run();
    harness.get_by_label("2024-06-15").click();
    harness.run();
    harness.get_by_label(">>").click();
    harness.run();
    assert_eq!(
        popup_date(&harness),
        ("2024".into(), "July".into(), "15".into())
    );

    // Dismiss it without saving.
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        harness.query_by_label("Save").is_none(),
        "Escape closes the picker"
    );

    // The selection changes behind the picker's back.
    harness.get_by_label("tomorrow").click();
    harness.run();
    harness.run();

    // Reopening must show the current selection again.
    harness.get_by_label("2024-06-16").click();
    harness.run();
    assert_eq!(
        popup_date(&harness),
        ("2024".into(), "June".into(), "16".into()),
        "the popup starts from the selection when it opens"
    );
}
