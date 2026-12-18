use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Zh,
    En,
    Ja,
    Ko,
    De,
    Fr,
    Es,
    Pt,
    Ru,
}

impl Language {
    pub const ALL: [Self; 9] = [
        Self::En,
        Self::Zh,
        Self::Ru,
        Self::Es,
        Self::Ja,
        Self::Ko,
        Self::Fr,
        Self::Pt,
        Self::De,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::Pt => "pt",
            Self::Ru => "ru",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    pub fn label(self) -> &'static str {
        t(
            self,
            match self {
                Self::Zh => "language.zh",
                Self::En => "language.en",
                Self::Ja => "language.ja",
                Self::Ko => "language.ko",
                Self::De => "language.de",
                Self::Fr => "language.fr",
                Self::Es => "language.es",
                Self::Pt => "language.pt",
                Self::Ru => "language.ru",
            },
        )
    }

    fn strings(self) -> &'static HashMap<&'static str, &'static str> {
        static ZH: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static EN: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static JA: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static KO: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static DE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static FR: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static ES: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static PT: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static RU: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        match self {
            Self::Zh => ZH.get_or_init(|| parse(include_str!("../../../locales/zh-CN.conf"))),
            Self::En => EN.get_or_init(|| parse(include_str!("../../../locales/en.conf"))),
            Self::Ja => JA.get_or_init(|| parse(include_str!("../../../locales/ja.conf"))),
            Self::Ko => KO.get_or_init(|| parse(include_str!("../../../locales/ko.conf"))),
            Self::De => DE.get_or_init(|| parse(include_str!("../../../locales/de.conf"))),
            Self::Fr => FR.get_or_init(|| parse(include_str!("../../../locales/fr.conf"))),
            Self::Es => ES.get_or_init(|| parse(include_str!("../../../locales/es.conf"))),
            Self::Pt => PT.get_or_init(|| parse(include_str!("../../../locales/pt.conf"))),
            Self::Ru => RU.get_or_init(|| parse(include_str!("../../../locales/ru.conf"))),
        }
    }
}

pub fn t(language: Language, key: &str) -> &str {
    language.strings().get(key).copied().unwrap_or(key)
}

fn parse(source: &'static str) -> HashMap<&'static str, &'static str> {
    let mut strings = HashMap::new();
    for line in source.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            strings.insert(key.trim(), value.trim());
        }
    }
    strings
}
