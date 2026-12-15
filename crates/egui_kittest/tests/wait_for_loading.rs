//! Tests for [`egui_kittest::HarnessBuilder::with_wait_for_loading`].

use core::time::Duration;
use std::time::Instant;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

/// A label that is marked as busy, but that never asks for a repaint.
fn busy_label(ui: &mut egui::Ui) {
    let response = ui.label("Loading data");
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_busy());
}

#[test]
fn run_waits_for_spinner_to_go_away() {
    let done_at = Instant::now() + Duration::from_millis(50);
    let mut harness = Harness::builder()
        .with_step_dt(0.1)
        .with_wait_for_loading(true)
        .build_ui(|ui| {
            if Instant::now() < done_at {
                ui.spinner();
            } else {
                ui.label("Done");
            }
        });
    harness.run();
    harness.get_by_label("Done");
}

#[test]
fn run_fails_and_names_what_is_still_loading() {
    let mut harness = Harness::builder()
        .with_step_dt(0.01)
        .with_wait_for_loading(true)
        .build_ui(busy_label);
    let err = harness.try_run().expect_err("the ui never stops loading");
    assert_eq!(err.loading, ["Loading data"]);
    assert!(err.to_string().contains("still loading"), "{err}");
}

#[test]
fn run_ignores_loading_when_told_to() {
    let mut harness = Harness::builder()
        .with_wait_for_loading(false)
        .build_ui(busy_label);
    harness.run();
}
