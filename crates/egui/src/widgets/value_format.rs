//! How a number is written, read back, and applied while being edited.
//!
//! Used by [`crate::DragValue`], [`crate::Slider`], and [`crate::RangeSlider`].

use alloc::sync::Arc;
use core::fmt::{Binary, LowerHex, Octal, UpperHex};
use core::ops::RangeInclusive;

use crate::{Atoms, IntoAtoms, MINUS_CHAR_STR};

/// Formats a value for display, given the range of decimals it may show.
pub type NumFormatter<'a> = Arc<dyn 'a + Fn(f64, RangeInclusive<usize>) -> String>;

/// Parses what the user typed, returning `None` if it is not a number.
pub type NumParser<'a> = Arc<dyn 'a + Fn(&str) -> Option<f64>>;

// ----------------------------------------------------------------------------

/// How a number is written, read back, and applied while being edited.
///
/// Owned by [`crate::DragValue`], and by [`crate::Slider`] and [`crate::RangeSlider`]
/// for the numbers they show beside the rail.
#[derive(Clone)]
pub struct ValueFormat<'a> {
    /// Shown before the number, e.g. `"x: "`.
    pub prefix: Atoms<'a>,

    /// Shown after the number, e.g. a unit.
    pub suffix: Atoms<'a>,

    /// Show at least this many decimals.
    pub min_decimals: usize,

    /// Show at most this many decimals, and round values to it.
    pub max_decimals: Option<usize>,

    /// Turns a value into text. Default: [`crate::style::NumberFormatter`].
    pub custom_formatter: Option<NumFormatter<'a>>,

    /// Turns text back into a value. Default: accepts plain decimal numbers.
    pub custom_parser: Option<NumParser<'a>>,

    /// Apply each keystroke while typing, rather than on enter.
    pub update_while_editing: bool,
}

impl Default for ValueFormat<'_> {
    fn default() -> Self {
        Self {
            prefix: Atoms::default(),
            suffix: Atoms::default(),
            min_decimals: 0,
            max_decimals: None,
            custom_formatter: None,
            custom_parser: None,
            update_while_editing: true,
        }
    }
}

impl<'a> ValueFormat<'a> {
    /// Show a prefix before the number, e.g. "x: ".
    ///
    /// Goes in front of any prefix already set, so `.prefix("b").prefix("a")` shows `ab`.
    #[inline]
    pub fn prefix(mut self, prefix: impl IntoAtoms<'a>) -> Self {
        self.prefix.extend_left(prefix.into_atoms());
        self
    }

    /// Add a suffix to the number, this can be e.g. a unit ("°" or " m").
    ///
    /// Goes after any suffix already set, so `.suffix("a").suffix("b")` shows `ab`.
    #[inline]
    pub fn suffix(mut self, suffix: impl IntoAtoms<'a>) -> Self {
        self.suffix.extend_right(suffix.into_atoms());
        self
    }

    /// Set a minimum number of decimals to display.
    #[inline]
    pub fn min_decimals(mut self, min_decimals: usize) -> Self {
        self.min_decimals = min_decimals;
        self
    }

    /// Set a maximum number of decimals to display.
    /// Values will also be rounded to this number of decimals.
    #[inline]
    pub fn max_decimals(mut self, max_decimals: usize) -> Self {
        self.max_decimals = Some(max_decimals);
        self
    }

    /// Set the maximum number of decimals to display, or `None` to let the widget pick.
    ///
    /// Values will also be rounded to this number of decimals when it is set.
    #[inline]
    pub fn max_decimals_opt(mut self, max_decimals: Option<usize>) -> Self {
        self.max_decimals = max_decimals;
        self
    }

    /// Set an exact number of decimals to display.
    /// Values will also be rounded to this number of decimals.
    #[inline]
    pub fn fixed_decimals(mut self, num_decimals: usize) -> Self {
        self.min_decimals = num_decimals;
        self.max_decimals = Some(num_decimals);
        self
    }

    /// Set custom formatter defining how numbers are converted into text.
    ///
    /// A custom formatter takes a `f64` for the numeric value and a `RangeInclusive<usize>` representing
    /// the decimal range i.e. minimum and maximum number of decimal places shown.
    ///
    /// See also: [`Self::custom_parser`]
    pub fn custom_formatter(
        mut self,
        formatter: impl 'a + Fn(f64, RangeInclusive<usize>) -> String,
    ) -> Self {
        self.custom_formatter = Some(Arc::new(formatter));
        self
    }

    /// Set custom parser defining how the text input is parsed into a number.
    ///
    /// A custom parser takes an `&str` to parse into a number and returns a `f64` if it was successfully parsed
    /// or `None` otherwise.
    ///
    /// See also: [`Self::custom_formatter`]
    #[inline]
    pub fn custom_parser(mut self, parser: impl 'a + Fn(&str) -> Option<f64>) -> Self {
        self.custom_parser = Some(Arc::new(parser));
        self
    }

    /// Set `custom_formatter` and `custom_parser` to display and parse numbers as binary integers. Floating point
    /// numbers are *not* supported.
    ///
    /// `min_width` specifies the minimum number of displayed digits; if the number is shorter than this, it will be
    /// prefixed with additional 0s to match `min_width`.
    ///
    /// If `twos_complement` is true, negative values will be displayed as the 2's complement representation. Otherwise
    /// they will be prefixed with a '-' sign.
    ///
    /// # Panics
    ///
    /// Panics if `min_width` is 0.
    pub fn binary(self, min_width: usize, twos_complement: bool) -> Self {
        assert!(
            0 < min_width,
            "ValueFormat::binary: `min_width` must be greater than 0"
        );
        self.with_int_base(min_width, twos_complement, IntBase::Binary)
    }

    /// Set `custom_formatter` and `custom_parser` to display and parse numbers as octal integers. Floating point
    /// numbers are *not* supported.
    ///
    /// `min_width` specifies the minimum number of displayed digits; if the number is shorter than this, it will be
    /// prefixed with additional 0s to match `min_width`.
    ///
    /// If `twos_complement` is true, negative values will be displayed as the 2's complement representation. Otherwise
    /// they will be prefixed with a '-' sign.
    ///
    /// # Panics
    ///
    /// Panics if `min_width` is 0.
    pub fn octal(self, min_width: usize, twos_complement: bool) -> Self {
        assert!(
            0 < min_width,
            "ValueFormat::octal: `min_width` must be greater than 0"
        );
        self.with_int_base(min_width, twos_complement, IntBase::Octal)
    }

    /// Set `custom_formatter` and `custom_parser` to display and parse numbers as hexadecimal integers. Floating point
    /// numbers are *not* supported.
    ///
    /// `min_width` specifies the minimum number of displayed digits; if the number is shorter than this, it will be
    /// prefixed with additional 0s to match `min_width`.
    ///
    /// If `twos_complement` is true, negative values will be displayed as the 2's complement representation. Otherwise
    /// they will be prefixed with a '-' sign.
    ///
    /// # Panics
    ///
    /// Panics if `min_width` is 0.
    pub fn hexadecimal(self, min_width: usize, twos_complement: bool, upper: bool) -> Self {
        assert!(
            0 < min_width,
            "ValueFormat::hexadecimal: `min_width` must be greater than 0"
        );
        let base = if upper {
            IntBase::HexUpper
        } else {
            IntBase::HexLower
        };
        self.with_int_base(min_width, twos_complement, base)
    }

    /// Update the value on each key press when text-editing the value.
    ///
    /// Default: `true`.
    /// If `false`, the value will only be updated when user presses enter or deselects the value.
    #[inline]
    pub fn update_while_editing(mut self, update: bool) -> Self {
        self.update_while_editing = update;
        self
    }

    /// Rounds `value` to `max_decimals`, if set.
    pub fn round(&self, value: f64) -> f64 {
        match self.max_decimals {
            Some(max_decimals) => emath::round_to_decimals(value, max_decimals),
            None => value,
        }
    }

    fn with_int_base(self, min_width: usize, twos_complement: bool, base: IntBase) -> Self {
        self.custom_formatter(move |value, _| {
            format_int_base(value, min_width, twos_complement, base)
        })
        .custom_parser(move |text| parse_int_base(text, twos_complement, base))
    }
}

// ----------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum IntBase {
    Binary,
    Octal,
    HexLower,
    HexUpper,
}

impl IntBase {
    const fn radix(self) -> u32 {
        match self {
            Self::Binary => 2,
            Self::Octal => 8,
            Self::HexLower | Self::HexUpper => 16,
        }
    }

    fn format_padded<T>(self, value: T, min_width: usize) -> String
    where
        T: Binary + Octal + LowerHex + UpperHex,
    {
        match self {
            Self::Binary => format!("{value:0>min_width$b}"),
            Self::Octal => format!("{value:0>min_width$o}"),
            Self::HexLower => format!("{value:0>min_width$x}"),
            Self::HexUpper => format!("{value:0>min_width$X}"),
        }
    }
}

// Non-negative values are formatted as `u64` so values above `i64::MAX` are not saturated.
// Negative values keep the `i64` formatting: a Unicode minus plus the magnitude, or the 64-bit two's complement.
fn format_int_base(value: f64, min_width: usize, twos_complement: bool, base: IntBase) -> String {
    if value < 0.0 {
        if twos_complement {
            base.format_padded(value as i64, min_width)
        } else {
            let magnitude = base.format_padded(value.abs() as i64, min_width);
            format!("{MINUS_CHAR_STR}{magnitude}")
        }
    } else {
        base.format_padded(value as u64, min_width)
    }
}

// Sign-magnitude reads the digits as `u64` (so values above `i64::MAX` work) and negates when a
// leading ASCII `-` or Unicode minus is present. Two's complement, with no leading minus, parses
// the same digits as `u64` and reinterprets the bits as `i64`. A leading minus stays sign-magnitude,
// so it is not applied to a two's-complement bit pattern.
fn parse_int_base(text: &str, twos_complement: bool, base: IntBase) -> Option<f64> {
    let (negative, digits) = split_leading_minus(text);
    let bits = u64::from_str_radix(digits, base.radix()).ok()?;
    if negative {
        Some(-(bits as f64))
    } else if twos_complement {
        Some((bits as i64) as f64)
    } else {
        Some(bits as f64)
    }
}

// Split off one leading ASCII '-' or the Unicode minus the formatter writes.
fn split_leading_minus(text: &str) -> (bool, &str) {
    if let Some(digits) = text.strip_prefix('-') {
        (true, digits)
    } else if let Some(digits) = text.strip_prefix(MINUS_CHAR_STR) {
        (true, digits)
    } else {
        (false, text)
    }
}

// ----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::{MINUS_CHAR_STR, ValueFormat};

    fn formatted(format: &ValueFormat<'_>, value: f64) -> String {
        let formatter = format.custom_formatter.as_ref().expect("radix formatter");
        formatter(value, 0..=0)
    }

    fn parsed(format: &ValueFormat<'_>, text: &str) -> Option<f64> {
        format.custom_parser.as_ref().expect("radix parser")(text)
    }

    fn sign_magnitude_formats() -> [ValueFormat<'static>; 4] {
        [
            ValueFormat::default().binary(1, false),
            ValueFormat::default().octal(1, false),
            ValueFormat::default().hexadecimal(1, false, true),
            ValueFormat::default().hexadecimal(1, false, false),
        ]
    }

    #[test]
    fn sign_magnitude_negative_roundtrip_uses_unicode_minus() {
        let value = -26.0_f64;
        let expected = [
            format!("{MINUS_CHAR_STR}{:b}", 26_i64),
            format!("{MINUS_CHAR_STR}{:o}", 26_i64),
            format!("{MINUS_CHAR_STR}{:X}", 26_i64),
            format!("{MINUS_CHAR_STR}{:x}", 26_i64),
        ];

        for (format, expected_text) in sign_magnitude_formats().into_iter().zip(expected) {
            let text = formatted(&format, value);
            assert_eq!(text, expected_text);
            assert!(
                text.starts_with(MINUS_CHAR_STR),
                "formatter should emit Unicode minus, got {text}"
            );
            assert_eq!(parsed(&format, &text), Some(value));
        }

        let hex = ValueFormat::default().hexadecimal(4, false, true);
        let text = formatted(&hex, value);
        assert_eq!(text, format!("{MINUS_CHAR_STR}001A"));
        assert_eq!(parsed(&hex, &text), Some(value));
    }

    #[test]
    fn ascii_minus_parses_as_negative() {
        let cases = [
            (ValueFormat::default().binary(1, false), "-11010", -26.0),
            (ValueFormat::default().octal(1, false), "-32", -26.0),
            (
                ValueFormat::default().hexadecimal(1, false, true),
                "-1A",
                -26.0,
            ),
            (
                ValueFormat::default().hexadecimal(1, false, false),
                "-1a",
                -26.0,
            ),
        ];
        for (format, text, value) in cases {
            assert_eq!(parsed(&format, text), Some(value));
        }

        // Case is insignificant, and a large magnitude still fits in `u64`.
        let hex = ValueFormat::default().hexadecimal(1, false, true);
        assert_eq!(parsed(&hex, "-1a"), Some(-26.0));
        assert_eq!(
            parsed(&hex, "-DEADBEEF00000000"),
            Some(-(0xDEADBEEF00000000_u64 as f64))
        );
        assert_eq!(
            parsed(&hex, &format!("{MINUS_CHAR_STR}DEADBEEF00000000")),
            Some(-(0xDEADBEEF00000000_u64 as f64))
        );
    }

    #[test]
    fn twos_complement_negative_roundtrip() {
        let values = [-1.0_f64, -26.0, i64::MIN as f64];
        let binary = ValueFormat::default().binary(1, true);
        let octal = ValueFormat::default().octal(1, true);
        let upper = ValueFormat::default().hexadecimal(1, true, true);
        let lower = ValueFormat::default().hexadecimal(1, true, false);

        for value in values {
            let signed = value as i64;
            let cases = [
                (&binary, format!("{signed:b}")),
                (&octal, format!("{signed:o}")),
                (&upper, format!("{signed:X}")),
                (&lower, format!("{signed:x}")),
            ];
            for (format, expected) in cases {
                let text = formatted(format, value);
                assert_eq!(text, expected);
                assert_eq!(parsed(format, &text), Some(value), "text={text}");
            }
        }

        // All-bits-one is the two's complement of -1, not `u64::MAX` as a magnitude.
        assert_eq!(formatted(&upper, -1.0), "FFFFFFFFFFFFFFFF");
        assert_eq!(parsed(&upper, "FFFFFFFFFFFFFFFF"), Some(-1.0));
        assert_eq!(parsed(&lower, "ffffffffffffffff"), Some(-1.0));

        // A typed minus is the sign. It must not reinterpret the following digits as two's complement.
        assert_eq!(parsed(&upper, "-1"), Some(-1.0));
        assert_eq!(parsed(&upper, &format!("{MINUS_CHAR_STR}1A")), Some(-26.0));
        assert_eq!(
            parsed(&upper, "-FFFFFFFFFFFFFFFF"),
            Some(-(u64::MAX as f64))
        );
    }

    #[test]
    fn large_u64_formats_as_unsigned() {
        let value = 0xDEADBEEF00000000_u64 as f64;
        let max = u64::MAX as f64;

        let hex = ValueFormat::default().hexadecimal(1, false, true);
        assert_eq!(formatted(&hex, value), "DEADBEEF00000000");
        assert_eq!(formatted(&hex, max), "FFFFFFFFFFFFFFFF");

        // Two's complement uses the same unsigned formatting for non-negative values.
        let hex_twos = ValueFormat::default().hexadecimal(1, true, true);
        assert_eq!(formatted(&hex_twos, value), "DEADBEEF00000000");
        assert_eq!(formatted(&hex_twos, max), "FFFFFFFFFFFFFFFF");

        let hex_lower = ValueFormat::default().hexadecimal(1, false, false);
        assert_eq!(formatted(&hex_lower, value), "deadbeef00000000");

        // Just above `i64::MAX`. The old `as i64` cast saturated to 7FFFFFFFFFFFFFFF.
        let high_bit = 0x8000000000000000_u64 as f64;
        assert_eq!(formatted(&hex, high_bit), "8000000000000000");

        let binary = ValueFormat::default().binary(1, false);
        assert_eq!(
            formatted(&binary, value),
            format!("{:b}", 0xDEADBEEF00000000_u64)
        );
        let octal = ValueFormat::default().octal(1, false);
        assert_eq!(
            formatted(&octal, value),
            format!("{:o}", 0xDEADBEEF00000000_u64)
        );
    }

    #[test]
    fn large_u64_parses_as_f64() {
        let hex = ValueFormat::default().hexadecimal(1, false, true);
        assert_eq!(
            parsed(&hex, "DEADBEEF00000000"),
            Some(0xDEADBEEF00000000_u64 as f64)
        );
        assert_eq!(parsed(&hex, "FFFFFFFFFFFFFFFF"), Some(u64::MAX as f64));
        assert_eq!(
            parsed(&hex, "deadbeef00000000"),
            Some(0xDEADBEEF00000000_u64 as f64)
        );
        assert_eq!(
            parsed(&hex, "8000000000000000"),
            Some(0x8000000000000000_u64 as f64)
        );

        let raw = 0xDEADBEEF00000000_u64;
        let value = raw as f64;
        let binary = ValueFormat::default().binary(1, false);
        let octal = ValueFormat::default().octal(1, false);
        assert_eq!(parsed(&binary, &format!("{raw:b}")), Some(value));
        assert_eq!(parsed(&octal, &format!("{raw:o}")), Some(value));
        assert_eq!(formatted(&hex, value), "DEADBEEF00000000");
        assert_eq!(parsed(&hex, &formatted(&hex, value)), Some(value));
        assert_eq!(
            parsed(&hex, &formatted(&hex, u64::MAX as f64)),
            Some(u64::MAX as f64)
        );
    }

    #[test]
    fn positive_small_values_roundtrip() {
        let formats = [
            ValueFormat::default().binary(1, false),
            ValueFormat::default().binary(1, true),
            ValueFormat::default().octal(1, false),
            ValueFormat::default().octal(1, true),
            ValueFormat::default().hexadecimal(1, false, true),
            ValueFormat::default().hexadecimal(1, false, false),
            ValueFormat::default().hexadecimal(1, true, true),
            ValueFormat::default().hexadecimal(1, true, false),
        ];

        for format in formats {
            for value in [0.0_f64, 1.0, 42.0] {
                let text = formatted(&format, value);
                assert_eq!(parsed(&format, &text), Some(value), "text={text}");
            }
        }

        let hex = ValueFormat::default().hexadecimal(4, false, true);
        assert_eq!(formatted(&hex, 26.0), "001A");
        assert_eq!(parsed(&hex, "001A"), Some(26.0));
    }

    #[test]
    fn invalid_integer_text_is_rejected() {
        let hex = ValueFormat::default().hexadecimal(1, false, true);
        assert_eq!(parsed(&hex, ""), None);
        assert_eq!(parsed(&hex, "-"), None);
        assert_eq!(parsed(&hex, MINUS_CHAR_STR), None);
        assert_eq!(parsed(&hex, "0x1A"), None);
        assert_eq!(parsed(&hex, "1A-2"), None);
        assert_eq!(parsed(&hex, "GG"), None);

        let binary = ValueFormat::default().binary(1, true);
        assert_eq!(parsed(&binary, "102"), None);
        assert_eq!(parsed(&binary, "11-1"), None);

        let octal = ValueFormat::default().octal(1, false);
        assert_eq!(parsed(&octal, "18"), None);
    }
}
