/// Code points that will always be invisible (zero width).
///
/// See also `FontFace::ignore_character`.
#[inline]
pub(super) fn invisible_char(c: char) -> bool {
    if c == '\r' {
        // A character most vile and pernicious. Don't display it.
        return true;
    }

    // See https://github.com/emilk/egui/issues/336

    // From https://www.fileformat.info/info/unicode/category/Cf/list.htm

    // TODO(emilk): heed bidi characters

    matches!(
        c,
        '\u{200B}' // ZERO WIDTH SPACE
            | '\u{200C}' // ZERO WIDTH NON-JOINER
            | '\u{200D}' // ZERO WIDTH JOINER
            | '\u{200E}' // LEFT-TO-RIGHT MARK
            | '\u{200F}' // RIGHT-TO-LEFT MARK
            | '\u{202A}' // LEFT-TO-RIGHT EMBEDDING
            | '\u{202B}' // RIGHT-TO-LEFT EMBEDDING
            | '\u{202C}' // POP DIRECTIONAL FORMATTING
            | '\u{202D}' // LEFT-TO-RIGHT OVERRIDE
            | '\u{202E}' // RIGHT-TO-LEFT OVERRIDE
            | '\u{2060}' // WORD JOINER
            | '\u{2061}' // FUNCTION APPLICATION
            | '\u{2062}' // INVISIBLE TIMES
            | '\u{2063}' // INVISIBLE SEPARATOR
            | '\u{2064}' // INVISIBLE PLUS
            | '\u{2066}' // LEFT-TO-RIGHT ISOLATE
            | '\u{2067}' // RIGHT-TO-LEFT ISOLATE
            | '\u{2068}' // FIRST STRONG ISOLATE
            | '\u{2069}' // POP DIRECTIONAL ISOLATE
            | '\u{206A}' // INHIBIT SYMMETRIC SWAPPING
            | '\u{206B}' // ACTIVATE SYMMETRIC SWAPPING
            | '\u{206C}' // INHIBIT ARABIC FORM SHAPING
            | '\u{206D}' // ACTIVATE ARABIC FORM SHAPING
            | '\u{206E}' // NATIONAL DIGIT SHAPES
            | '\u{206F}' // NOMINAL DIGIT SHAPES
            | '\u{FEFF}' // ZERO WIDTH NO-BREAK SPACE
    )
}

/// Characters where a line may be broken.
///
/// Excludes the no-break spaces, which are used e.g. as thousands separators (`1\u{202F}234`).
///
/// Includes the zero-width space (`\u{200B}`), which is a line-break opportunity
/// (UAX #14 class `ZW`) even though it is not `White_Space`.
#[inline]
pub(super) fn is_breaking_space(c: char) -> bool {
    c == '\u{200B}' // ZERO WIDTH SPACE
        || (c.is_whitespace()
            && !matches!(
                c,
                '\u{00A0}' // NO-BREAK SPACE
                | '\u{2007}' // FIGURE SPACE
                | '\u{202F}' // NARROW NO-BREAK SPACE
            ))
}

#[inline]
pub(super) fn is_cjk_ideograph(c: char) -> bool {
    ('\u{4E00}' <= c && c <= '\u{9FFF}')
        || ('\u{3400}' <= c && c <= '\u{4DBF}')
        || ('\u{2B740}' <= c && c <= '\u{2B81F}')
}

#[inline]
pub(super) fn is_kana(c: char) -> bool {
    ('\u{3040}' <= c && c <= '\u{309F}') // Hiragana block
        || ('\u{30A0}' <= c && c <= '\u{30FF}') // Katakana block
}

#[inline]
pub(super) fn is_cjk(c: char) -> bool {
    // TODO(bigfarts): Add support for Korean Hangul.
    is_cjk_ideograph(c) || is_kana(c)
}

#[inline]
pub(super) fn is_cjk_break_allowed(c: char) -> bool {
    // See: https://en.wikipedia.org/wiki/Line_breaking_rules_in_East_Asian_languages#Characters_not_permitted_on_the_start_of_a_line.
    !")]｝〕〉》」』】〙〗〟'\"｠»ヽヾーァィゥェォッャュョヮヵヶぁぃぅぇぉっゃゅょゎゕゖㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ々〻‐゠–〜?!‼⁇⁈⁉・、:;,。.！％），．：；？］”’…".contains(c)
}

/// Returns `true` if the character is a Unicode combining mark (categories Mn, Mc, Me).
///
/// These characters modify the preceding base character and should not be
/// rendered as standalone replacement glyphs when the shaper can't handle them.
#[inline]
pub(super) fn is_combining_mark(c: char) -> bool {
    use unicode_general_category::{GeneralCategory, get_general_category};
    matches!(
        get_general_category(c),
        GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_width_space_is_a_break_opportunity() {
        assert!(
            is_breaking_space('\u{200B}'),
            "ZWSP is a line-break opportunity"
        );

        // No-break spaces are used e.g. as thousands separators, and joiners
        // glue clusters together: none of them may break.
        for no_break in [
            '\u{00A0}', // NO-BREAK SPACE
            '\u{2007}', // FIGURE SPACE
            '\u{202F}', // NARROW NO-BREAK SPACE
            '\u{200C}', // ZERO WIDTH NON-JOINER
            '\u{200D}', // ZERO WIDTH JOINER
            '\u{2060}', // WORD JOINER
            '\u{FEFF}', // ZERO WIDTH NO-BREAK SPACE
            'a',
        ] {
            assert!(!is_breaking_space(no_break), "{no_break:?}");
        }

        assert!(is_breaking_space(' '));
        assert!(is_breaking_space('\t'));
    }

    /// A wrapping row should break at a zero-width space instead of mid-word.
    #[test]
    fn wrapping_prefers_zero_width_space_over_mid_word() {
        use crate::{
            Color32, ColorImage,
            text::{
                FontDefinitions, Fonts, GlyphBitmap, GlyphRasterizer, GlyphRasterizerRequest,
                LayoutJob, RasterizedGlyph, TextFormat, TextOptions,
            },
        };

        // Every cluster is exactly 10 px wide, so the test needs no font data:
        let rasterizer = GlyphRasterizer::new("test/10px", |_: &GlyphRasterizerRequest<'_>| {
            Some(RasterizedGlyph {
                bitmap: GlyphBitmap {
                    image: ColorImage::new([1, 1], vec![Color32::WHITE]),
                    offset_px: Default::default(),
                    is_color: false,
                },
                advance_px: 10.0,
            })
        });
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::empty());
        fonts.set_glyph_rasterizers(vec![rasterizer]);

        let mut job =
            LayoutJob::single_section("aaaa\u{200B}bbbbbbbb".to_owned(), TextFormat::default());
        job.wrap.max_width = 60.0; // Six clusters per row.
        let galley = fonts.with_pixels_per_point(1.0).layout_job(job);

        let rows: Vec<String> = galley.rows.iter().map(|row| row.text()).collect();
        assert_eq!(
            rows[0], "aaaa\u{200B}",
            "the row should end at the zero-width space, not mid-word: {rows:?}"
        );
    }
}
