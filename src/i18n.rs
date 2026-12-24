//! UI text. The language follows the system unless chosen in Settings › General.
//!
//! Only Spanish and English are supported, inline as pairs (`tr!`).

use std::fmt::{Display, Write};
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Language {
    Spanish,
    // Settings saved by older versions may still name a removed language; they fall back to English.
    #[serde(
        alias = "German",
        alias = "French",
        alias = "Italian",
        alias = "Polish",
        alias = "Russian",
        alias = "Japanese",
        alias = "ChineseSimplified",
        alias = "ChineseTraditional",
        alias = "PortugueseBrazil",
        alias = "Indonesian"
    )]
    English,
}

/// The current language, as its discriminant.
static CURRENT: AtomicU8 = AtomicU8::new(Language::Spanish as u8);

/// Tests that change the language hold this, so they do not change it under each other.
#[cfg(test)]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Language {
    /// In the order Settings lists them.
    pub const ALL: [Self; 2] = [Self::English, Self::Spanish];

    /// The system display language; English when it is not Spanish.
    pub fn system() -> Self {
        crate::platform::sys::system_language()
    }

    /// From a Windows language id.
    pub fn from_lang_id(id: u16) -> Self {
        match id & 0x3FF {
            0x0A => Self::Spanish,
            _ => Self::English,
        }
    }

    /// The language's own name, so it is recognizable whatever the current language.
    pub fn name(self) -> &'static str {
        match self {
            Self::Spanish => "Español",
            Self::English => "English",
        }
    }
}

pub fn set(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

pub fn current() -> Language {
    let current = CURRENT.load(Ordering::Relaxed);
    Language::ALL.into_iter().find(|&l| l as u8 == current).unwrap_or(Language::Spanish)
}

/// A text in every supported language (Spanish and English).
pub fn every_translation(es: &'static str, en: &'static str) -> Vec<&'static str> {
    vec![es, en]
}

/// The text in the current language.
pub fn pick(es: &'static str, en: &'static str) -> &'static str {
    match current() {
        Language::Spanish => es,
        Language::English => en,
    }
}

/// Puts `args` into the `{}` (or `{:.N}`) holes of `template`, in order.
pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(len) = rest[start..].find('}') else { break };
        out.push_str(&rest[..start]);
        if let Some(arg) = args.next() {
            let _ = match rest[start + 1..start + len].strip_prefix(":.").and_then(|p| p.parse::<usize>().ok()) {
                Some(precision) => write!(out, "{arg:.precision$}"),
                None => write!(out, "{arg}"),
            };
        }
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    out
}

/// `tr!("es", "en")` picks a string; with arguments it formats the chosen one.
macro_rules! tr {
    ($es:literal, $en:literal) => {
        crate::i18n::pick($es, $en)
    };
    ($es:literal, $en:literal, $($arg:expr),+ $(,)?) => {
        crate::i18n::fill(crate::i18n::pick($es, $en), &[$(&$arg),+])
    };
}

pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_spanish_and_english_remain_and_removed_languages_fall_back_to_english() {
        assert_eq!(Language::from_lang_id(0x0A), Language::Spanish);
        assert_eq!(Language::from_lang_id(0x07), Language::English);
        assert_eq!(Language::from_lang_id(0x11), Language::English);
        for old in ["German", "French", "Italian", "Polish", "Russian", "Japanese", "ChineseSimplified", "ChineseTraditional", "PortugueseBrazil", "Indonesian"] {
            let json = format!("\"{old}\"");
            let parsed: Language = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, Language::English, "{old}");
        }
    }

    #[test]
    fn fill_puts_the_arguments_in_order() {
        assert_eq!(fill("a {} b {} c", &[&1, &"x"]), "a 1 b x c");
        assert_eq!(fill("{} ({:.1}%)", &[&3, &2.345]), "3 (2.3%)");
        assert_eq!(fill("no holes", &[&1]), "no holes");
        assert_eq!(fill("{} {}", &[&1]), "1 ");
    }
}
