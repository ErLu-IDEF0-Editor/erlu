//! Logical translations and display-only adaptation for egui's LTR text layout.
#[cfg(not(target_arch = "wasm32"))]
use {serde_json::Value, std::sync::OnceLock};
#[cfg(target_arch = "wasm32")]
use std::{collections::BTreeMap, sync::RwLock};

pub const LANGUAGES: [(&str, &str); 15] = [
    ("en", "English"),
    ("ru", "Русский"),
    ("fr", "Français"),
    ("es", "Español"),
    ("ar", "العربية"),
    ("zh", "中文"),
    ("vi", "Tiếng Việt"),
    ("de", "Deutsch"),
    ("ko", "한국어"),
    ("ja", "日本語"),
    ("tr", "Türkçe"),
    ("sr", "Српски"),
    ("hr", "Hrvatski"),
    ("it", "Italiano"),
    ("pt", "Português"),
];

#[cfg(not(target_arch = "wasm32"))]
pub fn catalog() -> &'static Value {
    static CATALOG: OnceLock<Value> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../../assets/i18n.json"))
            .expect("Translation catalog")
    })
}
#[cfg(target_arch = "wasm32")]
static CATALOGS: RwLock<BTreeMap<String, BTreeMap<String, String>>> = RwLock::new(BTreeMap::new());

#[cfg(target_arch = "wasm32")]
pub fn install_catalog(language: &str, json: &str) -> bool {
    if !supported(language) {
        return false;
    }
    let Ok(catalog) = serde_json::from_str(json) else {
        return false;
    };
    CATALOGS.write().unwrap().insert(language.into(), catalog);
    true
}

#[cfg(target_arch = "wasm32")]
pub fn catalog_available(language: &str) -> bool {
    language == "en" || CATALOGS.read().unwrap().contains_key(language)
}

pub(crate) fn translation(language: &str, source: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return catalog()[language][source].as_str().map(str::to_owned);
    #[cfg(target_arch = "wasm32")]
    {
        if language == "en" {
            // English normally uses the source strings directly.
            return match source {
                "seconds" => Some("Seconds".into()),
                "minutes" => Some("Minutes".into()),
                "hours" => Some("Hours".into()),
                "days" => Some("Days".into()),
                "weeks" => Some("Weeks".into()),
                "months" => Some("Months".into()),
                "years" => Some("Years".into()),
                _ => None,
            };
        }
        CATALOGS.read().unwrap().get(language)?.get(source).cloned()
    }
}
pub fn supported(language: &str) -> bool {
    LANGUAGES.iter().any(|(code, _)| *code == language)
}
pub fn locale_language(locale: &str) -> &'static str {
    let base = locale.split(['-', '_', '.', '@']).next().unwrap_or("");
    LANGUAGES
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(base))
        .map_or("en", |(code, _)| code)
}
pub fn translate(language: &str, source: &str) -> String {
    translation(language, source).unwrap_or_else(|| source.to_owned())
}
/// A catalog key with arguments kept separate until display.
#[derive(Clone, Debug)]
pub(crate) struct Message {
    key: &'static str,
    arguments: Vec<String>,
    context: Option<String>,
    detail: Option<String>,
}

impl From<&'static str> for Message {
    fn from(key: &'static str) -> Self {
        Self::new(key, [])
    }
}

impl Message {
    pub(crate) fn new<const N: usize>(key: &'static str, arguments: [String; N]) -> Self {
        Self {
            key,
            arguments: arguments.into(),
            context: None,
            detail: None,
        }
    }

    pub(crate) fn context(mut self, number: &str) -> Self {
        self.context = Some(number.into());
        self
    }

    pub(crate) fn detail(mut self, label: String) -> Self {
        self.detail = Some(label);
        self
    }

    pub(crate) fn render(&self, language: &str) -> String {
        let translated = translate(language, self.key);
        let mut rendered = self
            .context
            .as_ref()
            .map_or_else(String::new, |v| format!("{v}: "));
        let mut chars = translated.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '%'
                && let Some(index) = chars
                    .peek()
                    .and_then(|c| c.to_digit(10))
                    .and_then(|n| n.checked_sub(1))
                && let Some(value) = self.arguments.get(index as usize)
            {
                chars.next();
                rendered.push_str(value);
            } else {
                rendered.push(c);
            }
        }
        if let Some(detail) = &self.detail {
            rendered.push_str(" · ");
            rendered.push_str(detail);
        }
        rendered
    }
}

/// Keep persisted text, API values and SVG/PDF in logical Unicode order.
/// egui 0.37 does not implement bidi. ErluDisplay maps shaped visual forms
/// to private-use glyphs so egui does not shape/reverse them a second time.
pub fn display_text(source: &str) -> String {
    if !source
        .chars()
        .any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))
    {
        return source.into();
    }
    let result = source
        .split('\n')
        .map(|line| {
            let shaped = arabic_reshaper::arabic_reshape(line);
            let bidi = unicode_bidi::BidiInfo::new(&shaped, None);
            bidi.paragraphs
                .iter()
                .map(|p| {
                    bidi.reorder_line(p, p.range.clone())
                        .chars()
                        .map(|c| match c as u32 {
                            n @ 0xfb50..=0xfeff => char::from_u32(0xe000 + n - 0xfb50).unwrap(),
                            n @ 0x0600..=0x06ff => char::from_u32(0xf000 + n - 0x0600).unwrap(),
                            _ => c,
                        })
                        .collect::<String>()
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    // split/join preserves blank lines, including the final newline.
    result
}
