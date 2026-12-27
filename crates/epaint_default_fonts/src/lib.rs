//! A library containing built-in fonts for `epaint`, embedded as bytes.
//!
//! This is intended to be consumed through the `epaint` crate.

#![warn(clippy::std_instead_of_alloc)]

pub mod special_emojis;

/// A typeface designed for source code.
///
/// Hack is designed to be a workhorse typeface for source code. It has deep
/// roots in the free, open source typeface community and expands upon the
/// contributions of the [Bitstream Vera](https://www.gnome.org/fonts/) and
/// [DejaVu](https://dejavu-fonts.github.io/) projects.  The large x-height +
/// wide aperture + low contrast design make it legible at commonly used source
/// code text sizes with a sweet spot that runs in the 8 - 14 range.
///
/// See [the Hack repository](https://github.com/source-foundry/Hack) for more
/// information.
pub const HACK_REGULAR: &[u8] = include_bytes!("../fonts/Hack-Regular.ttf");

/// A typeface containing emoji characters as designed for the Noto font family.
///
/// Requires the `monochrome_emoji_fonts` feature.
///
/// Noto is a collection of high-quality fonts with multiple weights and widths
/// in sans, serif, mono, and other styles, in more than 1,000 languages and
/// over 150 writing systems. Noto Emoji contains black-and-white emoji
/// characters that match Google's emoji designs.
///
/// See [Google Fonts](https://fonts.google.com/noto/specimen/Noto+Emoji) for
/// more information.
#[cfg(feature = "monochrome_emoji_fonts")]
pub const NOTO_EMOJI_REGULAR: &[u8] = include_bytes!("../fonts/NotoEmoji-Regular.ttf");

/// A typeface designed for use by Ubuntu.
///
/// The Ubuntu typeface has been specially created to complement the Ubuntu tone
/// of voice. It has a contemporary style and contains characteristics unique to
/// the Ubuntu brand that convey a precise, reliable and free attitude.
///
/// See [Ubuntu design](https://design.ubuntu.com/font) for more information.
pub const UBUNTU_LIGHT: &[u8] = include_bytes!("../fonts/Ubuntu-Light.ttf");

/// A variable sans-serif typeface that covers the Arabic script (Arabic, Persian, Urdu, ...).
///
/// Used as the default fallback for Arabic text, so that Arabic renders correctly
/// on every platform, including the web where no system fonts are available.
///
/// See [Noto Sans Arabic](https://fonts.google.com/noto/specimen/Noto+Sans+Arabic) for more information.
/// Licensed under the SIL Open Font License, see `fonts/NotoSansArabic-OFL.txt`.
pub const NOTO_SANS_ARABIC: &[u8] = include_bytes!("../fonts/NotoSansArabic-Variable.ttf");

/// Requires the `monochrome_emoji_fonts` feature.
///
/// An experimental typeface that uses standardized
/// [UNICODE planes](http://en.wikipedia.org/wiki/Plane_(Unicode))
/// for icon fonts.
///
/// The icons in this font are designed to be styled with minimal effort. Each
/// icon is solid, which is useful for changing icon colors.
///
/// See [the `emoji-icon-font` repository](https://github.com/jslegers/emoji-icon-font)
/// for more information.
#[cfg(feature = "monochrome_emoji_fonts")]
pub const EMOJI_ICON: &[u8] = include_bytes!("../fonts/emoji-icon-font.ttf");

/// The few icons that egui exposes as `egui::special_emojis`:
/// the Android, Apple, GitHub, and Windows logos, and the word `git`.
///
/// This is a small (3.5 kB) subset of the
/// [`emoji-icon-font`](https://github.com/jslegers/emoji-icon-font), bundled
/// unconditionally because no platform font has these private-use codepoints.
///
/// See `fonts/egui-icons.txt` for how to regenerate it.
pub const EGUI_ICONS: &[u8] = include_bytes!("../fonts/egui-icons.ttf");
