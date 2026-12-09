use core::fmt::Display;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use image::ImageError;

use crate::{Harness, config::config};

pub type SnapshotResult = Result<(), SnapshotError>;

#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct SnapshotOptions {
    /// How much a single pixel may differ before it is counted as failing:
    /// the maximum weighted squared YIQ color distance between two corresponding pixels.
    ///
    /// This is a color tolerance, not an error budget for the image as a whole:
    /// it is applied to each pixel pair on its own, and raising it makes every pixel
    /// more forgiving. Use [`Self::max_failed_pixels`] to allow a number of pixels
    /// to exceed it.
    ///
    /// Can be configured via kittest.toml. The fallback is `0.6` (which is enough for most egui
    /// tests to pass across different wgpu backends).
    pub threshold: f32,

    /// The number of pixels that may fail the [`Self::threshold`] before the snapshot is
    /// considered a failure.
    ///
    /// This is an absolute pixel count, not a fraction of the image, so the same value is
    /// stricter for a large snapshot than for a small one.
    ///
    /// Preferably, you should use [`Self::threshold`] to control the sensitivity of the image
    /// comparison.
    /// As a last resort, you can use this to allow a certain number of pixels to differ.
    ///
    /// Raise this only very carefully: a high value (more than ~10) is enough to hide a real
    /// change, such as a moved separator, a shifted one-pixel border, or a small icon rendering
    /// incorrectly. Prefer the smallest value that makes the test pass, and re-check it whenever
    /// you update the snapshot.
    ///
    /// Can be configured via kittest.toml. The fallback is `0` (meaning no pixels can differ).
    pub max_failed_pixels: usize,

    /// The path where the snapshots will be saved.
    ///
    /// This is relative to the current working directory (usually the crate root when
    /// running tests).
    ///
    /// Can be configured via kittest.toml. The fallback is `tests/snapshots`.
    pub output_path: PathBuf,
}

/// Helper struct to define a per-OS comparison tolerance.
///
/// This is useful if you want to set different tolerances for different operating systems.
///
/// [`OsThreshold::default`] gets the default from the config file (`kittest.toml`).
/// For `usize`, it's the `max_failed_pixels` value.
/// For `f32`, it's the `threshold` value.
///
/// Example usage:
/// ```no_run
///  use egui_kittest::{OsThreshold, SnapshotOptions};
///  let mut harness = egui_kittest::Harness::new_ui(|ui| {
///      ui.label("Hi!");
///  });
///  harness.snapshot_options(
///      "os_threshold_example",
///      &SnapshotOptions::new()
///          .threshold(OsThreshold::new(0.0).windows(10.0))
///          .max_failed_pixels(OsThreshold::new(0).windows(10).macos(53)
///  ))
/// ```
#[derive(Debug, Clone, Copy)]
pub struct OsThreshold<T> {
    pub windows: T,
    pub macos: T,
    pub linux: T,
    pub fallback: T,
}

impl Default for OsThreshold<usize> {
    /// Returns the default `max_failed_pixels` as configured in `kittest.toml`
    ///
    /// The fallback is `0`.
    fn default() -> Self {
        config().os_max_failed_pixels()
    }
}

impl Default for OsThreshold<f32> {
    /// Returns the default `threshold` as configured in `kittest.toml`
    ///
    /// The fallback is `0.6`.
    fn default() -> Self {
        config().os_threshold()
    }
}

impl From<usize> for OsThreshold<usize> {
    fn from(value: usize) -> Self {
        Self::new(value)
    }
}

impl From<f32> for OsThreshold<f32> {
    fn from(value: f32) -> Self {
        Self::new(value)
    }
}

impl<T> OsThreshold<T>
where
    T: Copy,
{
    /// Use the same value for all
    pub fn new(same: T) -> Self {
        Self {
            windows: same,
            macos: same,
            linux: same,
            fallback: same,
        }
    }

    /// Set the threshold for Windows.
    #[inline]
    pub fn windows(mut self, threshold: T) -> Self {
        self.windows = threshold;
        self
    }

    /// Set the threshold for macOS.
    #[inline]
    pub fn macos(mut self, threshold: T) -> Self {
        self.macos = threshold;
        self
    }

    /// Set the threshold for Linux.
    #[inline]
    pub fn linux(mut self, threshold: T) -> Self {
        self.linux = threshold;
        self
    }

    /// Get the threshold for the current operating system.
    pub fn threshold(&self) -> T {
        if cfg!(target_os = "windows") {
            self.windows
        } else if cfg!(target_os = "macos") {
            self.macos
        } else if cfg!(target_os = "linux") {
            self.linux
        } else {
            self.fallback
        }
    }
}

impl From<OsThreshold<Self>> for usize {
    fn from(threshold: OsThreshold<Self>) -> Self {
        threshold.threshold()
    }
}

impl From<OsThreshold<Self>> for f32 {
    fn from(threshold: OsThreshold<Self>) -> Self {
        threshold.threshold()
    }
}

impl Default for SnapshotOptions {
    fn default() -> Self {
        Self {
            threshold: config().threshold(),
            output_path: config().output_path(),
            max_failed_pixels: config().max_failed_pixels(),
        }
    }
}

impl SnapshotOptions {
    /// Create a new [`SnapshotOptions`] with the default values.
    pub fn new() -> Self {
        Default::default()
    }

    /// Change how much a single pixel may differ before it is counted as failing:
    /// the maximum weighted squared YIQ color distance between two corresponding pixels.
    ///
    /// This is a color tolerance, not an error budget for the image as a whole:
    /// it is applied to each pixel pair on its own, and raising it makes every pixel
    /// more forgiving. Use [`Self::max_failed_pixels`] to allow a number of pixels
    /// to exceed it.
    ///
    /// The default is `0.6` (which is enough for most egui tests to pass across different
    /// wgpu backends).
    #[inline]
    pub fn threshold(mut self, threshold: impl Into<OsThreshold<f32>>) -> Self {
        let threshold = threshold.into().threshold();
        self.threshold = threshold;
        self
    }

    /// Change the path where the snapshots will be saved.
    /// The default is `tests/snapshots`.
    #[inline]
    pub fn output_path(mut self, output_path: impl Into<PathBuf>) -> Self {
        self.output_path = output_path.into();
        self
    }

    /// Change the number of pixels that may fail the [`Self::threshold`] before the snapshot is
    /// considered a failure.
    ///
    /// This is an absolute pixel count, not a fraction of the image, so the same value is
    /// stricter for a large snapshot than for a small one.
    ///
    /// Preferably, you should use [`Self::threshold`] to control the sensitivity of the image comparison.
    /// As a last resort, you can use this to allow a certain number of pixels to differ.
    ///
    /// Raise this only very carefully: a high value (more than ~10) is enough to hide a real
    /// change, such as a moved separator, a shifted one-pixel border, or a small icon rendering
    /// incorrectly. Prefer the smallest value that makes the test pass, and re-check it whenever
    /// you update the snapshot.
    #[inline]
    pub fn max_failed_pixels(mut self, max_failed_pixels: impl Into<OsThreshold<usize>>) -> Self {
        self.max_failed_pixels = max_failed_pixels.into().threshold();
        self
    }

    /// Renamed to [`Self::max_failed_pixels`].
    #[deprecated(since = "0.36.0", note = "Renamed to max_failed_pixels")]
    #[inline]
    pub fn failed_pixel_count_threshold(
        self,
        max_failed_pixels: impl Into<OsThreshold<usize>>,
    ) -> Self {
        self.max_failed_pixels(max_failed_pixels)
    }
}

#[derive(Debug)]
pub enum SnapshotError {
    /// Image did not match snapshot
    Diff {
        /// Name of the test
        name: String,

        /// Count of pixels that were different (above the per-pixel threshold).
        diff: i32,

        /// Path where the diff image was saved
        diff_path: PathBuf,

        /// How many pixels would have failed at other per-pixel thresholds.
        ///
        /// Measured at [`THRESHOLD_SWEEP`], lowest threshold first.
        /// Use this to pick a [`SnapshotOptions::threshold`] and a
        /// [`SnapshotOptions::max_failed_pixels`] from measurements,
        /// instead of by trial and error.
        failing_pixels_by_threshold: Vec<(f32, i32)>,
    },

    /// Error opening the existing snapshot (it probably doesn't exist, check the
    /// [`ImageError`] for more information)
    OpenSnapshot {
        /// Path where the snapshot was expected to be
        path: PathBuf,

        /// The error that occurred
        err: ImageError,
    },

    /// The size of the image did not match the snapshot
    SizeMismatch {
        /// Name of the test
        name: String,

        /// Expected size
        expected: (u32, u32),

        /// Actual size
        actual: (u32, u32),
    },

    /// Error writing the snapshot output
    WriteSnapshot {
        /// Path where a file was expected to be written
        path: PathBuf,

        /// The error that occurred
        err: ImageError,
    },

    /// Error rendering the image
    RenderError {
        /// The error that occurred
        err: String,
    },

    /// The snapshot name is not a valid file name on every supported platform.
    InvalidName {
        /// The rejected snapshot name.
        name: String,

        /// Why the name was rejected.
        reason: String,
    },

    /// Painted rows that are almost vertically centered.
    PaintedVerticalAlignment {
        /// Name of the snapshot.
        name: String,

        /// Alignment diagnostics in paint order within each clip rect.
        issues: Vec<String>,
    },
}

const HOW_TO_UPDATE_SCREENSHOTS: &str =
    "Run `UPDATE_SNAPSHOTS=1 cargo test --all-features` to update the snapshots.";

impl Display for SnapshotError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Diff {
                name,
                diff,
                diff_path,
                failing_pixels_by_threshold,
            } => {
                let diff_path =
                    std::path::absolute(diff_path).unwrap_or_else(|_| diff_path.clone());
                write!(
                    f,
                    "'{name}' Image did not match snapshot. Diff: {diff}, {}.",
                    diff_path.display()
                )?;
                if !failing_pixels_by_threshold.is_empty() {
                    let sweep = failing_pixels_by_threshold
                        .iter()
                        .map(|(threshold, count)| format!("{threshold:.1}: {count}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    write!(f, "\n  Failing pixels by threshold: {sweep}")?;
                }
                write!(f, "\n  {HOW_TO_UPDATE_SCREENSHOTS}")
            }
            Self::OpenSnapshot { path, err } => {
                let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
                match err {
                    ImageError::IoError(io) => match io.kind() {
                        ErrorKind::NotFound => {
                            write!(
                                f,
                                "Missing snapshot: {}. {HOW_TO_UPDATE_SCREENSHOTS}",
                                path.display()
                            )
                        }
                        err => {
                            write!(
                                f,
                                "Error reading snapshot: {err}\nAt: {}. {HOW_TO_UPDATE_SCREENSHOTS}",
                                path.display()
                            )
                        }
                    },
                    err => {
                        write!(
                            f,
                            "Error decoding snapshot: {err}\nAt: {}. Make sure git-lfs is setup correctly. Read the instructions here: https://github.com/emilk/egui/blob/main/CONTRIBUTING.md#making-a-pr",
                            path.display()
                        )
                    }
                }
            }
            Self::SizeMismatch {
                name,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "'{name}' Image size did not match snapshot. Expected: {expected:?}, Actual: {actual:?}. {HOW_TO_UPDATE_SCREENSHOTS}"
                )
            }
            Self::WriteSnapshot { path, err } => {
                let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
                write!(f, "Error writing snapshot: {err}\nAt: {}", path.display())
            }
            Self::RenderError { err } => {
                write!(f, "Error rendering image: {err}")
            }
            Self::InvalidName { name, reason } => {
                write!(f, "'{name}' is not a valid snapshot name: {reason}")
            }
            Self::PaintedVerticalAlignment { name, issues } => {
                write!(
                    f,
                    "'{name}' has painted rows that are ALMOST vertically centered, but not quite:\n{}",
                    issues.join("\n")
                )
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Test,
    UpdateFailing,
    UpdateAll,
}

impl Mode {
    fn from_env() -> Self {
        let Ok(value) = std::env::var("UPDATE_SNAPSHOTS") else {
            return Self::Test;
        };

        match value.as_str() {
            "false" | "0" | "no" | "off" => Self::Test,
            "true" | "1" | "yes" | "on" => Self::UpdateFailing,
            "force" => Self::UpdateAll,
            unknown => {
                panic!("Unsupported value for UPDATE_SNAPSHOTS: {unknown:?}");
            }
        }
    }

    fn is_update(&self) -> bool {
        match self {
            Self::Test => false,
            Self::UpdateFailing | Self::UpdateAll => true,
        }
    }
}

/// Image snapshot test with custom options.
///
/// If you want to change the default options for your whole project, it's recommended to create a
/// new `my_image_snapshot` function in your project that calls this function with the desired options.
/// You could additionally use the
/// [disallowed_methods](https://rust-lang.github.io/rust-clippy/master/#disallowed_methods)
/// lint to disable use of the [`image_snapshot`] to prevent accidentally using the wrong defaults.
///
/// The snapshot files will be saved under [`SnapshotOptions::output_path`].
/// The snapshot will be saved under `{output_path}/{name}.png`.
/// The new image from the most recent test run will be saved under `{output_path}/{name}.new.png`.
/// If the new image didn't match the snapshot, a diff image will be saved under `{output_path}/{name}.diff.png`.
///
/// If the env-var `UPDATE_SNAPSHOTS` is set, then the old image will backed up under `{output_path}/{name}.old.png`.
/// and then new image will be written to `{output_path}/{name}.png`
///
/// # Errors
/// Returns a [`SnapshotError`] if the image does not match the snapshot or if there was an error
/// reading or writing the snapshot.
pub fn try_image_snapshot_options(
    new: &image::RgbaImage,
    name: impl Into<String>,
    options: &SnapshotOptions,
) -> SnapshotResult {
    try_image_snapshot_options_impl(new, name.into(), options)
}

/// The per-pixel thresholds that a failing snapshot is measured against,
/// to help you pick a [`SnapshotOptions::threshold`].
///
/// Same unit as [`SnapshotOptions::threshold`].
pub const THRESHOLD_SWEEP: &[f32] = &[0.0, 0.1, 0.2, 0.4, 0.6, 1.0, 1.5, 2.0, 3.0, 5.0, 10.0];

/// How many pixels differ by more than each of [`THRESHOLD_SWEEP`]?
///
/// Only called for failing snapshots, so the extra comparisons don't slow down passing tests.
fn failing_pixels_by_threshold(
    previous: &image::RgbaImage,
    new: &image::RgbaImage,
) -> Vec<(f32, i32)> {
    THRESHOLD_SWEEP
        .iter()
        .map(|&threshold| {
            let num_wrong_pixels = dify::diff::get_results(
                previous.clone(),
                new.clone(),
                threshold,
                true,
                None,
                &None,
                &None,
            )
            .map_or(0, |(num_wrong_pixels, _diff_image)| num_wrong_pixels);
            (threshold, num_wrong_pixels)
        })
        .collect()
}

fn try_image_snapshot_options_impl(
    new: &image::RgbaImage,
    name: String,
    options: &SnapshotOptions,
) -> SnapshotResult {
    #![expect(clippy::print_stdout)]

    validate_snapshot_name(&name)?;

    let mode = Mode::from_env();

    let SnapshotOptions {
        threshold,
        output_path,
        max_failed_pixels,
    } = options;

    let parent_path = if let Some(parent) = PathBuf::from(&name).parent() {
        output_path.join(parent)
    } else {
        output_path.clone()
    };
    std::fs::create_dir_all(parent_path).ok();

    // The one that is checked in to git
    let snapshot_path = output_path.join(format!("{name}.png"));

    // These should be in .gitignore:
    let diff_path = output_path.join(format!("{name}.diff.png"));
    let old_backup_path = output_path.join(format!("{name}.old.png"));
    let new_path = output_path.join(format!("{name}.new.png"));

    // Delete old temporary files if they exist:
    std::fs::remove_file(&diff_path).ok();
    std::fs::remove_file(&old_backup_path).ok();
    std::fs::remove_file(&new_path).ok();

    let update_snapshot = || {
        // Keep the old version so the user can compare it:
        std::fs::rename(&snapshot_path, &old_backup_path).ok();

        // Write the new file to the checked in path:
        new.save(&snapshot_path)
            .map_err(|err| SnapshotError::WriteSnapshot {
                err,
                path: snapshot_path.clone(),
            })?;

        // No need for an explicit `.new` file:
        std::fs::remove_file(&new_path).ok();

        println!("Updated snapshot: {}", snapshot_path.display());

        Ok(())
    };

    let write_new_png = || {
        new.save(&new_path)
            .map_err(|err| SnapshotError::WriteSnapshot {
                err,
                path: new_path.clone(),
            })?;
        Ok(())
    };

    let previous = match image::open(&snapshot_path) {
        Ok(image) => image.to_rgba8(),
        Err(err) => {
            // No previous snapshot - probably a new test.
            return if mode.is_update() {
                update_snapshot()
            } else {
                write_new_png()?;

                Err(SnapshotError::OpenSnapshot {
                    path: snapshot_path.clone(),
                    err,
                })
            };
        }
    };

    if previous.dimensions() != new.dimensions() {
        return if mode.is_update() {
            update_snapshot()
        } else {
            write_new_png()?;

            Err(SnapshotError::SizeMismatch {
                name,
                expected: previous.dimensions(),
                actual: new.dimensions(),
            })
        };
    }

    // Compare existing image to the new one:
    let threshold = if mode == Mode::UpdateAll {
        0.0 // Produce diff for any error, however small
    } else {
        *threshold
    };

    let result = dify::diff::get_results(
        previous.clone(),
        new.clone(),
        threshold,
        true,
        None,
        &None,
        &None,
    );

    let Some((num_wrong_pixels, diff_image)) = result else {
        return Ok(()); // Difference below threshold
    };

    let below_threshold = num_wrong_pixels as i64 <= *max_failed_pixels as i64;

    if !below_threshold {
        diff_image
            .save(diff_path.clone())
            .map_err(|err| SnapshotError::WriteSnapshot {
                path: diff_path.clone(),
                err,
            })?;
    }

    match mode {
        Mode::Test => {
            if below_threshold {
                Ok(())
            } else {
                write_new_png()?;

                Err(SnapshotError::Diff {
                    name,
                    diff: num_wrong_pixels,
                    diff_path,
                    failing_pixels_by_threshold: failing_pixels_by_threshold(&previous, new),
                })
            }
        }
        Mode::UpdateFailing => {
            if below_threshold {
                Ok(())
            } else {
                update_snapshot()
            }
        }
        Mode::UpdateAll => update_snapshot(),
    }
}

/// Image snapshot test.
///
/// This uses the default [`SnapshotOptions`]. Use [`try_image_snapshot_options`] if you want to
/// e.g. change the threshold or output path.
///
/// The snapshot files will be saved under [`SnapshotOptions::output_path`].
/// The snapshot will be saved under `{output_path}/{name}.png`.
/// The new image from the most recent test run will be saved under `{output_path}/{name}.new.png`.
/// If the new image didn't match the snapshot, a diff image will be saved under `{output_path}/{name}.diff.png`.
///
/// # Errors
/// Returns a [`SnapshotError`] if the image does not match the snapshot or if there was an error
/// reading or writing the snapshot.
pub fn try_image_snapshot(current: &image::RgbaImage, name: impl Into<String>) -> SnapshotResult {
    try_image_snapshot_options(current, name, &SnapshotOptions::default())
}

/// Image snapshot test with custom options.
///
/// If you want to change the default options for your whole project, it's recommended to create a
/// new `my_image_snapshot` function in your project that calls this function with the desired options.
/// You could additionally use the
/// [disallowed_methods](https://rust-lang.github.io/rust-clippy/master/#disallowed_methods)
/// lint to disable use of the [`image_snapshot`] to prevent accidentally using the wrong defaults.
///
/// The snapshot files will be saved under [`SnapshotOptions::output_path`].
/// The snapshot will be saved under `{output_path}/{name}.png`.
/// The new image from the most recent test run will be saved under `{output_path}/{name}.new.png`.
/// If the new image didn't match the snapshot, a diff image will be saved under `{output_path}/{name}.diff.png`.
///
/// # Panics
/// Panics if the image does not match the snapshot or if there was an error reading or writing the
/// snapshot.
#[track_caller]
pub fn image_snapshot_options(
    current: &image::RgbaImage,
    name: impl Into<String>,
    options: &SnapshotOptions,
) {
    match try_image_snapshot_options(current, name, options) {
        Ok(()) => {}
        Err(err) => {
            panic!("{err}");
        }
    }
}

/// Image snapshot test.
///
/// The snapshot will be saved under `tests/snapshots/{name}.png`.
/// The new image from the last test run will be saved under `tests/snapshots/{name}.new.png`.
/// If the new image didn't match the snapshot, a diff image will be saved under `tests/snapshots/{name}.diff.png`.
///
/// # Panics
/// Panics if the image does not match the snapshot or if there was an error reading or writing the
/// snapshot.
#[track_caller]
pub fn image_snapshot(current: &image::RgbaImage, name: impl Into<String>) {
    match try_image_snapshot(current, name) {
        Ok(()) => {}
        Err(err) => {
            panic!("{err}");
        }
    }
}

#[cfg(any(feature = "wgpu", feature = "snapshot"))]
impl<State> Harness<'_, State> {
    /// The default options used for snapshot tests.
    /// set by [`crate::HarnessBuilder::with_options`].
    pub fn options(&self) -> &SnapshotOptions {
        &self.default_snapshot_options
    }

    /// Render an image using the setup [`crate::TestRenderer`] and compare it to the snapshot
    /// with custom options.
    ///
    /// These options will override the ones set by [`crate::HarnessBuilder::with_options`].
    ///
    /// If you want to change the default options for your whole project, you could create an
    /// [extension trait](http://xion.io/post/code/rust-extension-traits.html) to create a
    /// new `my_image_snapshot` function on the Harness that calls this function with the desired options.
    /// You could additionally use the
    /// [disallowed_methods](https://rust-lang.github.io/rust-clippy/master/#disallowed_methods)
    /// lint to disable use of the [`Harness::snapshot`] to prevent accidentally using the wrong defaults.
    ///
    /// The snapshot files will be saved under [`SnapshotOptions::output_path`].
    /// The snapshot will be saved under `{output_path}/{name}.png`.
    /// The new image from the most recent test run will be saved under `{output_path}/{name}.new.png`.
    /// If the new image didn't match the snapshot, a diff image will be saved under `{output_path}/{name}.diff.png`.
    ///
    /// # Errors
    /// Returns a [`SnapshotError`] if the image does not match the snapshot, if there was an
    /// error reading or writing the snapshot, if the rendering fails, if no default renderer is
    /// available, or if the painted vertical alignment check finds an issue.
    pub fn try_snapshot_options(
        &mut self,
        name: impl Into<String>,
        options: &SnapshotOptions,
    ) -> SnapshotResult {
        let name = name.into();
        let image = self.render_snapshot(&name, Some(&options.output_path))?;
        try_image_snapshot_options(&image, name, options)
    }

    /// Render an image using the setup [`crate::TestRenderer`] and compare it to the snapshot.
    ///
    /// This is like [`Self::try_snapshot_options`] but will use the options set by [`crate::HarnessBuilder::with_options`].
    ///
    /// The snapshot will be saved under `tests/snapshots/{name}.png`.
    /// The new image from the last test run will be saved under `tests/snapshots/{name}.new.png`.
    /// If the new image didn't match the snapshot, a diff image will be saved under `tests/snapshots/{name}.diff.png`.
    ///
    /// # Errors
    /// Returns a [`SnapshotError`] if the image does not match the snapshot, if there was an
    /// error reading or writing the snapshot, if the rendering fails, if no default renderer is
    /// available, or if the painted vertical alignment check finds an issue.
    pub fn try_snapshot(&mut self, name: impl Into<String>) -> SnapshotResult {
        if self.check_accessibility {
            self.check_accessibility();
        }
        let name = name.into();
        let image = self.render_snapshot(&name, None)?;
        try_image_snapshot_options(&image, name, &self.default_snapshot_options)
    }

    /// Validate the frame and save a crop of each alignment issue.
    fn render_snapshot(
        &mut self,
        name: &str,
        output_path: Option<&Path>,
    ) -> Result<image::RgbaImage, SnapshotError> {
        if self.check_painted_vertical_alignment {
            let issues = crate::alignment::alignment_issues(self.output());
            if !issues.is_empty() {
                let pixels_per_point = self.output().pixels_per_point;
                let rendered = self.render();
                let output_path = output_path.unwrap_or(&self.default_snapshot_options.output_path);
                let mut diagnostics = Vec::with_capacity(issues.len());
                for (index, issue) in issues.into_iter().enumerate() {
                    let mut diagnostic = issue.to_string();
                    if let Ok(image) = &rendered {
                        let number = index + 1;
                        let path = output_path.join(format!("{name}.alignment-{number}.new.png"));
                        let path = std::path::absolute(&path).unwrap_or(path);
                        let message = match write_alignment_crop(
                            image,
                            issue.bounds,
                            pixels_per_point,
                            &path,
                        ) {
                            Ok(()) => format!("  Crop: {}", path.display()),
                            Err(err) => {
                                format!("  Could not save crop: {err} at {}", path.display())
                            }
                        };
                        diagnostic.push('\n');
                        diagnostic.push_str(&message);
                    }
                    diagnostics.push(diagnostic);
                }
                if let Err(err) = rendered {
                    diagnostics.push(format!("Could not render alignment crops: {err}"));
                }

                return Err(SnapshotError::PaintedVerticalAlignment {
                    name: name.to_owned(),
                    issues: diagnostics,
                });
            }
        }
        self.render()
            .map_err(|err| SnapshotError::RenderError { err })
    }

    /// Render an image using the setup [`crate::TestRenderer`] and compare it to the snapshot
    /// with custom options.
    ///
    /// These options will override the ones set by [`crate::HarnessBuilder::with_options`].
    ///
    /// If you want to change the default options for your whole project, you could create an
    /// [extension trait](http://xion.io/post/code/rust-extension-traits.html) to create a
    /// new `my_image_snapshot` function on the Harness that calls this function with the desired options.
    /// You could additionally use the
    /// [disallowed_methods](https://rust-lang.github.io/rust-clippy/master/#disallowed_methods)
    /// lint to disable use of the [`Harness::snapshot`] to prevent accidentally using the wrong defaults.
    ///
    /// The snapshot files will be saved under [`SnapshotOptions::output_path`].
    /// The snapshot will be saved under `{output_path}/{name}.png`.
    /// The new image from the most recent test run will be saved under `{output_path}/{name}.new.png`.
    /// If the new image didn't match the snapshot, a diff image will be saved under `{output_path}/{name}.diff.png`.
    ///
    /// # Panics
    /// The result is added to the [`Harness`]'s internal [`SnapshotResults`].
    ///
    /// The harness will panic when dropped if there were any snapshot errors.
    ///
    /// See [`Self::try_snapshot_options`] for the errors that can be reported.
    #[track_caller]
    pub fn snapshot_options(&mut self, name: impl Into<String>, options: &SnapshotOptions) {
        let result = self.try_snapshot_options(name, options);
        self.snapshot_results.add(result);
    }

    /// Render an image using the setup [`crate::TestRenderer`] and compare it to the snapshot.
    ///
    /// This is like [`Self::snapshot_options`] but will use the options set by [`crate::HarnessBuilder::with_options`].
    ///
    /// The snapshot will be saved under `tests/snapshots/{name}.png`.
    /// The new image from the last test run will be saved under `tests/snapshots/{name}.new.png`.
    /// If the new image didn't match the snapshot, a diff image will be saved under `tests/snapshots/{name}.diff.png`.
    ///
    /// # Panics
    /// When the harness is dropped, it panics if [`Self::try_snapshot`] returned an error.
    #[track_caller]
    pub fn snapshot(&mut self, name: impl Into<String>) {
        let result = self.try_snapshot(name);
        self.snapshot_results.add(result);
    }

    /// Render a snapshot, save it to a temp file and open it in the default image viewer.
    ///
    /// This method is marked as deprecated to trigger errors in CI (so that it's not accidentally
    /// committed).
    #[deprecated = "Only for debugging, don't commit this."]
    #[cfg(not(target_arch = "wasm32"))]
    pub fn debug_open_snapshot(&mut self) {
        let image = self
            .render()
            .map_err(|err| SnapshotError::RenderError { err })
            .unwrap();
        let temp_file = tempfile::Builder::new()
            .disable_cleanup(true) // we keep the file so it's accessible even after the test ends
            .prefix("kittest-snapshot")
            .suffix(".png")
            .tempfile()
            .expect("Failed to create temp file");

        let path = temp_file.path();

        image
            .save(temp_file.path())
            .map_err(|err| SnapshotError::WriteSnapshot {
                err,
                path: path.to_path_buf(),
            })
            .unwrap();

        // Close temp file so it isn't locked when `open` tries to launch it (on Windows)
        let path = temp_file.into_temp_path();

        #[expect(clippy::print_stdout)]
        {
            println!("Wrote debug snapshot to: {}", path.display());
        }
        let result = open::that(&path);
        if let Err(err) = result {
            #[expect(clippy::print_stderr)]
            {
                eprintln!(
                    "Failed to open image {} in default image viewer: {err}",
                    path.display()
                );
            }
        }
    }

    /// This removes the snapshot results from the harness. Useful if you e.g. want to merge it
    /// with the results from another harness (using [`SnapshotResults::add`]).
    pub fn take_snapshot_results(&mut self) -> SnapshotResults {
        core::mem::take(&mut self.snapshot_results)
    }
}

/// Write the flagged row, with context around it, from the image of the failing frame.
fn write_alignment_crop(
    image: &image::RgbaImage,
    bounds: egui::Rect,
    pixels_per_point: f32,
    path: &Path,
) -> Result<(), String> {
    let bounds = bounds.expand(16.0);
    let x = ((bounds.left() * pixels_per_point).floor() as u32).min(image.width());
    let y = ((bounds.top() * pixels_per_point).floor() as u32).min(image.height());
    let right = ((bounds.right() * pixels_per_point).ceil() as u32).min(image.width());
    let bottom = ((bounds.bottom() * pixels_per_point).ceil() as u32).min(image.height());
    if right <= x || bottom <= y {
        return Err("The row falls outside the rendered image".to_owned());
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    image::imageops::crop_imm(image, x, y, right - x, bottom - y)
        .to_image()
        .save(path)
        .map_err(|err| err.to_string())
}

/// Utility to collect snapshot errors and display them at the end of the test.
///
/// # Example
/// ```
/// # let harness = MockHarness;
/// # struct MockHarness;
/// # impl MockHarness {
/// #     fn try_snapshot(&self, _: &str) -> Result<(), egui_kittest::SnapshotError> { Ok(()) }
/// # }
///
/// // [...] Construct a Harness
///
/// let mut results = egui_kittest::SnapshotResults::new();
///
/// // Call add for each snapshot in your test
/// results.add(harness.try_snapshot("my_test"));
///
/// // If there are any errors, SnapshotResults will panic once dropped.
/// ```
///
/// # Panics
/// Panics if there are any errors when dropped (this way it is impossible to forget to call `unwrap`).
/// If you don't want to panic, you can use [`SnapshotResults::into_result`] or [`SnapshotResults::into_inner`].
/// If you want to panic early, you can use [`SnapshotResults::unwrap`].
#[derive(Debug)]
pub struct SnapshotResults {
    errors: Vec<SnapshotError>,
    handled: bool,
    location: core::panic::Location<'static>,
}

impl Default for SnapshotResults {
    #[track_caller]
    fn default() -> Self {
        Self {
            errors: Vec::new(),
            handled: true, // If no snapshots were added, we should consider this handled.
            location: *core::panic::Location::caller(),
        }
    }
}

impl Display for SnapshotResults {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.errors.is_empty() {
            write!(f, "All snapshots passed")
        } else {
            writeln!(f, "Snapshot errors:")?;
            for error in &self.errors {
                writeln!(f, "  {error}")?;
            }
            Ok(())
        }
    }
}

impl SnapshotResults {
    #[track_caller]
    pub fn new() -> Self {
        Default::default()
    }

    /// Check if the result is an error and add it to the list of errors.
    pub fn add(&mut self, result: SnapshotResult) {
        self.handled = false;
        if let Err(err) = result {
            self.errors.push(err);
        }
    }

    /// Add all errors from another `SnapshotResults`.
    pub fn extend(&mut self, other: Self) {
        self.handled = false;
        self.errors.extend(other.into_inner());
    }

    /// Add all errors from a [`Harness`].
    pub fn extend_harness<T>(&mut self, harness: &mut Harness<'_, T>) {
        self.extend(harness.take_snapshot_results());
    }

    /// Check if there are any errors.
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    /// Convert this into a `Result<(), Self>`.
    #[expect(clippy::missing_errors_doc)]
    pub fn into_result(self) -> Result<(), Self> {
        if self.has_errors() { Err(self) } else { Ok(()) }
    }

    /// Consume this and return the list of errors.
    pub fn into_inner(mut self) -> Vec<SnapshotError> {
        self.handled = true;
        core::mem::take(&mut self.errors)
    }

    /// Panics if there are any errors, displaying each.
    #[expect(clippy::unused_self)]
    pub fn unwrap(self) {
        // Panic is handled in drop
    }
}

impl From<SnapshotResults> for Vec<SnapshotError> {
    fn from(results: SnapshotResults) -> Self {
        results.into_inner()
    }
}

impl Drop for SnapshotResults {
    #[track_caller]
    fn drop(&mut self) {
        // Don't panic if we are already panicking (the test probably failed for another reason)
        if std::thread::panicking() {
            return;
        }
        #[expect(clippy::manual_assert)]
        if self.has_errors() {
            panic!("{}", self);
        }

        thread_local! {
            static UNHANDLED_SNAPSHOT_RESULTS_COUNTER: core::cell::RefCell<usize> = const { core::cell::RefCell::new(0) };
        }

        if !self.handled {
            let count = UNHANDLED_SNAPSHOT_RESULTS_COUNTER.with(|counter| {
                let mut count = counter.borrow_mut();
                *count += 1;
                *count
            });

            #[expect(clippy::manual_assert)]
            if count >= 2 {
                panic!(
                    "
Multiple SnapshotResults were dropped without being handled.

In order to allow consistent snapshot updates, all snapshot results within a test should be merged in a single SnapshotResults instance.
Usually this is handled internally in a harness. If you have multiple harnesses, you can merge the results using `Harness::take_snapshot_results` and `SnapshotResults::extend`.

The SnapshotResult was constructed at {}
                    ",
                    self.location
                );
            }
        }
    }
}

/// Check that a snapshot name is a valid file name on every platform we support.
///
/// A snapshot name may contain `/` to put the snapshot in a subdirectory, but every path
/// segment must be a portable file name. In particular, Windows forbids `< > : " \ | ? *`,
/// control characters, trailing dots and spaces, and reserves a few device names such as
/// `CON` and `NUL`.
fn validate_snapshot_name(name: &str) -> Result<(), SnapshotError> {
    let invalid = |reason: String| SnapshotError::InvalidName {
        name: name.to_owned(),
        reason,
    };

    for segment in name.split('/') {
        if segment.is_empty() {
            return Err(invalid("a path segment is empty".to_owned()));
        }
        if segment == "." || segment == ".." {
            return Err(invalid(format!(
                "`{segment}` is not allowed as a path segment"
            )));
        }

        for c in segment.chars() {
            if matches!(c, '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*') {
                return Err(invalid(format!(
                    "`{c}` is not allowed in file names on Windows"
                )));
            }
            if c.is_control() {
                return Err(invalid(
                    "control characters are not allowed in file names".to_owned(),
                ));
            }
        }

        if segment.ends_with('.') || segment.ends_with(' ') {
            return Err(invalid(
                "file names cannot end with a `.` or a space on Windows".to_owned(),
            ));
        }

        // Windows reserves a few device names, with or without an extension.
        let stem = segment
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let is_reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.len() == 4
                && stem.as_bytes()[3].is_ascii_digit()
                && stem.as_bytes()[3] != b'0');
        if is_reserved {
            return Err(invalid(format!(
                "`{segment}` is a reserved device name on Windows"
            )));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_snapshot_names_are_allowed() {
        for name in [
            "simple",
            "with space",
            "dots.in.name",
            "nested/row",
            "nested/two/levels",
            "unicode_✓",
            "trailing_underscore",
            "dash-and_underscore",
        ] {
            assert!(
                validate_snapshot_name(name).is_ok(),
                "{name:?} should be a valid snapshot name"
            );
        }
    }

    #[test]
    fn windows_illegal_snapshot_names_are_rejected() {
        for name in [
            "",
            "/leading",
            "trailing/",
            "a//b",
            "a:b",
            "a*b",
            "a?b",
            "a\"b",
            "a<b",
            "a>b",
            "a|b",
            "a\\b",
            "trailing.",
            "trailing ",
            "nested/trailing.",
            "nested/trailing ",
            "line\nbreak",
            "tab\tname",
            "CON",
            "con.png",
            "nested/NUL.txt",
            "com1",
            "LPT9.foo",
            ".",
            "..",
            "a/./b",
            "a/../b",
        ] {
            assert!(
                matches!(
                    validate_snapshot_name(name),
                    Err(SnapshotError::InvalidName { .. })
                ),
                "{name:?} should be rejected"
            );
        }
    }

    #[test]
    fn illegal_snapshot_name_is_rejected_before_writing_files() {
        let dir = tempfile::tempdir().unwrap();
        let options = SnapshotOptions::new().output_path(dir.path());
        let image = image::RgbaImage::new(1, 1);

        let err = try_image_snapshot_options(&image, "bad:name", &options).unwrap_err();
        assert!(matches!(err, SnapshotError::InvalidName { .. }));

        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
