//! Load system fonts on demand for characters that the fonts installed in egui lack.
//!
//! [`SystemFontProvider`] is an [`epaint::text::FontProvider`] backed by [`fontique`],
//! which uses the operating system's own font fallback (CoreText, DirectWrite, fontconfig,
//! or Android's `fonts.xml`) to find an installed font for a script and locale.
//!
//! ```no_run
//! # let egui_ctx = egui::Context::default();
//! egui_ctx.add_font_provider(std::sync::Arc::new(egui_system_font_provider::SystemFontProvider::new()));
//! ```

use epaint::{
    mutex::Mutex,
    text::{
        FallbackRequest, FontData, FontFamily, FontInsert, FontPriority, FontProvider,
        InsertFontFamily,
    },
};
use fontique::{
    Collection, CollectionOptions, FallbackKey, GenericFamily, Language, QueryFamily, QueryFont,
    QueryStatus, Script, SourceCache, SourceCacheOptions,
};
use poll_promise::Promise;

struct SystemFonts {
    collection: Collection,
    source_cache: SourceCache,
}

/// Finds installed system fonts for characters that the egui fonts lack.
///
/// Uses the operating system's own font fallback via [`fontique`],
/// so e.g. 日本語 gets a Japanese font and العربية an Arabic font.
/// The font files are memory-mapped, not copied.
///
/// Enumerating the system fonts can take hundreds of milliseconds,
/// so [`Self::new`] starts doing that on a background thread.
/// A lookup before it is done blocks until it is.
pub struct SystemFontProvider {
    /// Loaded on a background thread by [`Self::new`].
    fonts: Mutex<Promise<SystemFonts>>,
    locale: Option<Language>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for SystemFontProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemFontProvider {
    /// Start enumerating the system fonts on a background thread.
    ///
    /// Uses the system locale to pick between fonts (see [`Self::with_locale`]).
    ///
    /// Not available on wasm since `Promise::spawn_thread` is not available
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new() -> Self {
        Self {
            fonts: Mutex::new(Promise::spawn_thread(
                "egui_system_font_provider",
                load_system_fonts,
            )),
            locale: sys_locale::get_locale().and_then(|locale| parse_locale(&locale)),
        }
    }

    /// The locale used to pick between fonts for the same script,
    /// e.g. between a Japanese and a Simplified Chinese font for CJK ideographs.
    ///
    /// A BCP-47 language tag like `"ja"` or `"zh-Hans"`, or `None` for the platform default.
    ///
    /// Default: the system locale.
    #[inline]
    pub fn with_locale(mut self, locale: Option<&str>) -> Self {
        self.locale = locale.and_then(parse_locale);
        self
    }
}

fn parse_locale(locale: &str) -> Option<Language> {
    match Language::parse(locale) {
        Ok(language) => Some(language),
        Err(err) => {
            log::warn!("Failed to parse locale {locale:?}: {err:?}");
            None
        }
    }
}

fn load_system_fonts() -> SystemFonts {
    let start = std::time::Instant::now();
    let collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    log::debug!("Enumerated system fonts in {:?}", start.elapsed());
    SystemFonts {
        collection,
        source_cache: SourceCache::new(SourceCacheOptions::default()),
    }
}

impl FontProvider for SystemFontProvider {
    fn font_for(&self, request: &FallbackRequest<'_>) -> Option<FontInsert> {
        let FallbackRequest { cluster, family } = request;
        let base_char = cluster.chars().next()?;

        // Blocks if the background thread is not done enumerating the system fonts yet:
        let mut fonts = self.fonts.lock();
        let SystemFonts {
            collection,
            source_cache,
        } = fonts.block_until_ready_mut();

        let generic = match family {
            FontFamily::Monospace => GenericFamily::Monospace,
            FontFamily::Proportional | FontFamily::Name(_) => GenericFamily::SansSerif,
        };

        let font = if let Some(script) = script_of(base_char) {
            find_font_for_script(
                collection,
                source_cache,
                generic,
                script,
                self.locale.as_ref(),
                base_char,
            )
        } else {
            // Punctuation, symbols, emoji, etc. belong to no script, so there is no fallback for them.
            // Try the generic families instead.
            let from_generic_families = {
                let mut query = collection.query(source_cache);
                query.set_families(
                    [
                        generic,
                        GenericFamily::SystemUi,
                        GenericFamily::Emoji,
                        GenericFamily::Math,
                        GenericFamily::Serif,
                        GenericFamily::Monospace,
                    ]
                    .map(QueryFamily::Generic),
                );
                find_font(&mut query, base_char)
            };

            // Fullwidth forms (＂：｜) and CJK punctuation (、。「」) also belong to no script,
            // but only the CJK fonts have them. So try the Han fonts too:
            from_generic_families.or_else(|| {
                find_font_for_script(
                    collection,
                    source_cache,
                    generic,
                    HAN,
                    self.locale.as_ref(),
                    base_char,
                )
            })
        }?;

        let family_name = collection.family_name(font.family.0).unwrap_or("unknown");
        let name = format!("system:{family_name}:{}:{}", font.family.1, font.index);
        log::debug!("Using {name:?} for {base_char:?}");

        let (blob, _blob_id) = font.blob.into_raw_parts();
        Some(FontInsert {
            name,
            data: FontData::from_blob(blob, font.index),
            families: vec![InsertFontFamily {
                family: (*family).clone(),
                priority: FontPriority::Lowest,
            }],
        })
    }
}

/// The first font of `generic` or the fallback fonts of `script` that can render `c`.
///
/// The fallback for a script may be a single font for one locale,
/// e.g. a Japanese font for Han, which lacks many Simplified Chinese characters.
/// So if the font for `locale` can't render the char, try the other locales of the script.
// TODO(https://github.com/linebender/parley/issues/644): remove `other_locales`
// once fontique falls back per char (https://github.com/linebender/parley/pull/689).
fn find_font_for_script(
    collection: &mut Collection,
    source_cache: &mut SourceCache,
    generic: GenericFamily,
    script: Script,
    locale: Option<&Language>,
    c: char,
) -> Option<QueryFont> {
    core::iter::chain([locale], other_locales(script).iter().map(Some)).find_map(|locale| {
        let mut query = collection.query(source_cache);
        query.set_families([QueryFamily::Generic(generic)]);
        query.set_fallbacks(fallback_key(script, locale));
        find_font(&mut query, c)
    })
}

/// The first font in the query that can render `c`.
fn find_font(query: &mut fontique::Query<'_>, c: char) -> Option<QueryFont> {
    let mut found = None;
    query.matches_with(|font| {
        if can_render(font, c) {
            found = Some(font.clone());
            QueryStatus::Stop
        } else {
            QueryStatus::Continue
        }
    });
    found
}

const HAN: Script = Script::from_bytes(*b"Hani");

/// The locales of the Han fonts, starting with Simplified Chinese.
///
/// Simplified Chinese is `zh-SG` rather than `zh-CN`, because fontique treats `zh-CN`
/// as the default Han locale. Its font is whatever the first locale-less Han lookup returned,
/// which every `Query::set_fallbacks` does, so it is often the Japanese font.
static HAN_LOCALES: std::sync::LazyLock<Vec<Language>> = std::sync::LazyLock::new(|| {
    ["zh-SG", "zh-TW", "ja", "ko"]
        .iter()
        .filter_map(|locale| Language::parse(locale).ok())
        .collect()
});

/// The fallback key for a script and locale, avoiding fontique's default Han locale (see [`HAN_LOCALES`]).
fn fallback_key(script: Script, locale: Option<&Language>) -> FallbackKey {
    let locale = match locale {
        Some(locale) if script == HAN && is_simplified_chinese(locale) => HAN_LOCALES.first(),
        locale => locale,
    };
    FallbackKey::new(script, locale)
}

/// Is this a Simplified Chinese locale, like `zh`, `zh-CN` or `zh-Hans`?
///
/// Mirrors how fontique picks between Simplified and Traditional Chinese.
fn is_simplified_chinese(locale: &Language) -> bool {
    locale.language() == "zh"
        && locale.script() != Some("Hant")
        && !matches!(locale.region(), Some("HK" | "TW" | "MO"))
}

/// Locales to try for a script when the fallback for the preferred locale lacks a char.
///
/// Only Han needs this: its fonts are per locale, and each covers a different set of characters.
fn other_locales(script: Script) -> &'static [Language] {
    if script == HAN { &HAN_LOCALES } else { &[] }
}

/// The script of a character, or `None` for characters shared between scripts (punctuation, symbols, …).
fn script_of(c: char) -> Option<Script> {
    use unicode_script::UnicodeScript as _;

    match c.script() {
        unicode_script::Script::Common
        | unicode_script::Script::Inherited
        | unicode_script::Script::Unknown => None,
        script => Script::parse(script.short_name()).ok(),
    }
}

/// Does the font have a glyph for the character that epaint can render?
///
/// That is an outline, a bitmap (`sbix`, `CBDT`), or a `COLR` glyph.
fn can_render(font: &QueryFont, c: char) -> bool {
    use skrifa::MetadataProvider as _;

    let Some(glyph_id) = font.charmap().and_then(|charmap| charmap.map(c)) else {
        return false;
    };
    let glyph_id = skrifa::GlyphId::new(glyph_id);
    if glyph_id == skrifa::GlyphId::NOTDEF {
        return false;
    }
    let Ok(font_ref) = skrifa::FontRef::from_index(font.blob.as_ref(), font.index) else {
        return false;
    };
    font_ref.outline_glyphs().get(glyph_id).is_some()
        || font_ref.color_glyphs().get(glyph_id).is_some()
        || font_ref
            .bitmap_strikes()
            .glyph_for_size(skrifa::instance::Size::unscaled(), glyph_id)
            .is_some()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn scripts() {
        assert_eq!(script_of('a'), Some(Script::from_bytes(*b"Latn")));
        assert_eq!(script_of('日'), Some(Script::from_bytes(*b"Hani")));
        assert_eq!(script_of('ع'), Some(Script::from_bytes(*b"Arab")));
        assert_eq!(script_of('1'), None);
        assert_eq!(script_of('⌥'), None);
        assert_eq!(script_of('\u{0301}'), None); // combining acute accent

        // Fullwidth forms and CJK punctuation belong to no script, unlike fullwidth letters:
        for c in FULLWIDTH_FORMS_AND_CJK_PUNCTUATION {
            assert_eq!(script_of(c), None, "{c:?}");
        }
        assert_eq!(script_of('Ａ'), Some(Script::from_bytes(*b"Latn")));
        assert_eq!(script_of('ｱ'), Some(Script::from_bytes(*b"Kana")));
    }

    /// Script-less characters that only the CJK fonts have (<https://github.com/emilk/egui/issues/8842>).
    const FULLWIDTH_FORMS_AND_CJK_PUNCTUATION: [char; 8] =
        ['＂', '：', '｜', '、', '。', '「', '〜', '￥'];

    #[test]
    #[ignore = "Depends on which fonts are installed on this machine"]
    #[expect(clippy::print_stdout)]
    fn finds_system_fonts() {
        let provider = SystemFontProvider::new();
        for (c, script) in [
            ('a', "Latin"),
            ('日', "CJK"),
            ('ｱ', "Katakana"),
            ('ع', "Arabic"),
            ('א', "Hebrew"),
            ('क', "Devanagari"),
            ('ก', "Thai"),
            ('⌥', "Symbol"),
        ] {
            let cluster = c.to_string();
            let request = FallbackRequest {
                cluster: &cluster,
                family: &FontFamily::Proportional,
            };
            let Some(insert) = provider.font_for(&request) else {
                panic!("No system font for {script} {c:?}");
            };
            println!("{script} {c:?}: {}", insert.name);
            assert!(insert.name.starts_with("system:"));
        }
    }

    /// Fullwidth forms and CJK punctuation belong to no script, and the generic families lack them,
    /// so they must come from the Han fonts, whatever the locale.
    #[test]
    #[ignore = "Depends on which fonts are installed on this machine"]
    #[expect(clippy::print_stdout)]
    fn finds_fullwidth_forms_and_cjk_punctuation() {
        for locale in [
            None,
            Some("ja-JP"),
            Some("zh-SG"),
            Some("zh-TW"),
            Some("ko"),
            Some("de-DE"),
            Some("en-US"),
        ] {
            let provider = SystemFontProvider::new().with_locale(locale);
            for c in FULLWIDTH_FORMS_AND_CJK_PUNCTUATION {
                let cluster = c.to_string();
                let request = FallbackRequest {
                    cluster: &cluster,
                    family: &FontFamily::Proportional,
                };
                let Some(insert) = provider.font_for(&request) else {
                    panic!("No system font for {c:?} with locale {locale:?}");
                };
                println!("{locale:?} {c:?}: {}", insert.name);
                assert!(insert.name.starts_with("system:"));
            }
        }
    }

    #[test]
    fn simplified_chinese_locales() {
        let is_simplified = |locale| is_simplified_chinese(&Language::parse(locale).unwrap());
        for locale in ["zh", "zh-CN", "zh-Hans", "zh-Hans-CN", "zh-SG"] {
            assert!(is_simplified(locale), "{locale}");
        }
        for locale in ["zh-TW", "zh-HK", "zh-MO", "zh-Hant", "ja", "ko", "de-DE"] {
            assert!(!is_simplified(locale), "{locale}");
        }
    }

    /// A `zh-CN` locale should get a Chinese font for characters shared with Japanese,
    /// even after fontique has looked up Han without a locale.
    #[test]
    #[ignore = "Depends on which fonts are installed on this machine"]
    #[expect(clippy::print_stdout)]
    fn zh_cn_locale_prefers_chinese_font() {
        let provider = SystemFontProvider::new().with_locale(Some("zh-CN"));
        let ja_provider = SystemFontProvider::new().with_locale(Some("ja"));
        let font_name = |provider: &SystemFontProvider, c: char| {
            let cluster = c.to_string();
            let request = FallbackRequest {
                cluster: &cluster,
                family: &FontFamily::Proportional,
            };
            provider.font_for(&request).unwrap().name
        };

        // Each of these does a locale-less Han lookup in fontique:
        for c in ['ก', '한'] {
            font_name(&provider, c);
        }
        let zh = font_name(&provider, '直');
        let ja = font_name(&ja_provider, '直');
        println!("zh-CN: {zh}, ja: {ja}");
        assert_ne!(zh, ja, "zh-CN should not get the Japanese font");
    }

    /// With a non-CJK locale, the Han fallback may be a Japanese font,
    /// which lacks many Simplified and Traditional Chinese characters.
    ///
    /// Other scripts are looked up first, because that changes what fontique returns for Han.
    #[test]
    #[ignore = "Depends on which fonts are installed on this machine"]
    #[expect(clippy::print_stdout)]
    fn finds_chinese_chars_with_non_cjk_locale() {
        let provider = SystemFontProvider::new().with_locale(Some("de-DE"));
        for c in ['ไ', '한', 'م', 'न', '这', '还', '測', '個'] {
            let cluster = c.to_string();
            let request = FallbackRequest {
                cluster: &cluster,
                family: &FontFamily::Proportional,
            };
            let Some(insert) = provider.font_for(&request) else {
                panic!("No system font for {c:?}");
            };
            println!("{c:?}: {}", insert.name);
        }
    }

    #[test]
    #[ignore = "Depends on which fonts are installed on this machine"]
    fn renders_cjk_through_egui_context() {
        let ctx = egui::Context::default();
        let font_id = egui::FontId::proportional(14.0);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.fonts_mut(|fonts| assert!(!fonts.has_glyph(&font_id, '日')));
        });
        output.textures_delta.clear();

        ctx.add_font_provider(Arc::new(SystemFontProvider::new()));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.fonts_mut(|fonts| assert!(fonts.has_glyph(&font_id, '日')));
            assert_eq!(ui.fonts(|fonts| fonts.discovered_fonts().len()), 1);
        });
        output.textures_delta.clear();
    }
}
