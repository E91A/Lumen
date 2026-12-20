use crate::{resource::Kind, Url};
use core::fmt;

const KEYS: &[&str] = &[
    "lang",
    "language",
    "locale",
    "NEXT_LOCALE",
    "i18next",
    "g2g_regional",
];

const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "Arabic"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("de", "German"),
    ("el", "Greek"),
    ("en", "English"),
    ("en-GB", "English (UK)"),
    ("en-US", "English (US)"),
    ("es", "Spanish"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("fr-CA", "French (Canada)"),
    ("fr-FR", "French (France)"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("ms", "Malay"),
    ("nl", "Dutch"),
    ("no", "Norwegian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("pt-BR", "Portuguese (Brazil)"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sv", "Swedish"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
    ("zh", "Chinese"),
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
];

#[derive(Debug, PartialEq, Eq)]
pub struct LanguageChoice {
    key: u8,
    language: u8,
}

impl LanguageChoice {
    pub fn parse(address: &str, choice: &str) -> Option<Self> {
        Self::validate(&Url::parse(address)?, choice)
    }

    fn validate(url: &Url, choice: &str) -> Option<Self> {
        let (key, code) = choice.split_once(' ')?;
        if key == "g2g_regional" && !matches!(url.host.as_str(), "www.g2g.com" | "g2g.com") {
            return None;
        }
        let key = KEYS.iter().position(|&k| k == key)?.try_into().ok()?;
        let language = LANGUAGES
            .iter()
            .position(|&(c, _)| c == code)?
            .try_into()
            .ok()?;
        Some(Self { key, language })
    }

    pub fn fields(&self) -> (&'static str, &'static str, &'static str) {
        let (code, label) = LANGUAGES[usize::from(self.language)];
        (KEYS[usize::from(self.key)], code, label)
    }
}

pub(super) fn document(message: &str) -> Option<(Url, Option<LanguageChoice>)> {
    if let Some(address) = message.strip_prefix("GET ") {
        return Some((Url::parse(address)?, None));
    }
    let (choice, address) = message.strip_prefix("ONCE ")?.rsplit_once(' ')?;
    let url = Url::parse(address)?;
    let language = LanguageChoice::validate(&url, choice)?;
    Some((url, Some(language)))
}

#[derive(Default)]
pub(super) struct Language {
    pub french: bool,
    pub once: Option<LanguageChoice>,
}

pub(super) struct Headers {
    french: bool,
    once: Option<LanguageChoice>,
}

impl Language {
    pub fn headers(&mut self, kind: Kind, origin: Option<&str>) -> Headers {
        let once = self.once.take();
        Headers {
            french: self.french && origin.is_none(),
            once: once.filter(|_| kind == Kind::Document && origin.is_none()),
        }
    }
}

impl fmt::Display for Headers {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.french {
            out.write_str("Accept-Language: fr-FR, fr;q=0.9, en;q=0.6\r\n")?;
        }
        if let Some(choice) = &self.once {
            let (key, code, _) = choice.fields();
            out.write_str("Pragma: no-cache\r\nCache-Control: no-cache\r\n")?;
            write!(out, "Cookie: {key}=")?;
            if key == "g2g_regional" {
                write!(out, "{{%22country%22:%22US%22%2C%22language%22:%22{}%22%2C%22currency%22:%22USD%22}}", code)?;
            } else {
                out.write_str(code)?;
            }
            out.write_str("\r\n")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    #[test]
    fn only_known_names_and_language_codes_can_be_rebuilt() {
        let address = "https://shop.example.org/";
        let choice = LanguageChoice::parse(address, "NEXT_LOCALE fr-FR").unwrap();
        assert_eq!(choice.fields(), ("NEXT_LOCALE", "fr-FR", "French (France)"));
        for value in [
            "session fr",
            "device_id fr",
            "lang en-US; id=abc",
            "locale fr\nCookie: bad",
            "language xx",
            "lang fr ",
            "i18next FR",
            "language fr US USD",
            "g2g_regional fr",
        ] {
            assert!(LanguageChoice::parse(address, value).is_none());
        }
        for address in [
            "http://www.g2g.com/",
            "https://g2g.com.example.org/",
            "https://cdn.g2g.com/",
            "https://www.g2g.com@shop.example.org/",
            "https://g2g.com:444/",
        ] {
            assert!(LanguageChoice::parse(address, "g2g_regional fr").is_none());
        }
        for message in [
            "ONCE lang fr http://example.org/",
            "ONCE lang fr https://example.org/ https://example.net/",
            "ONCE lang fr",
            "ONCE auth fr https://www.g2g.com/",
            "ONCE lang fr\r\n https://example.org/",
        ] {
            assert!(document(message).is_none());
        }
    }

    #[test]
    fn one_document_write_consumes_the_preference() {
        let (url, once) = document("ONCE g2g_regional fr https://www.g2g.com/").unwrap();
        let mut language = Language { french: true, once };
        let request = crate::http::request(&url, None, Kind::Document, &mut language);
        assert!(request.contains("\r\nCookie: g2g_regional={%22country%22:%22US%22%2C%22language%22:%22fr%22%2C%22currency%22:%22USD%22}\r\n"));
        assert_eq!(request.matches("Cookie:").count(), 1);
        assert!(request.contains("\r\nPragma: no-cache\r\nCache-Control: no-cache\r\n"));
        assert!(request.contains("Accept-Language: fr-FR,"));
        let retry = crate::http::request(&url, None, Kind::Document, &mut language);
        assert!(!retry.contains("Cookie:"));
        assert!(!retry.contains("Cache-Control:"));
        assert!(retry.contains("Accept-Language: fr-FR,"));
        for (kind, origin) in [
            (Kind::Document, Some("https://example.org")),
            (Kind::Style, None),
            (Kind::Script, None),
        ] {
            let (_, once) = document("ONCE lang fr https://example.org/").unwrap();
            let mut language = Language {
                french: false,
                once,
            };
            assert_eq!(format!("{}", language.headers(kind, origin)), "");
            assert!(language.once.is_none());
        }
        let (_, once) = document("ONCE lang fr https://example.org/").unwrap();
        let mut language = Language {
            french: false,
            once,
        };
        assert_eq!(
            format!("{}", language.headers(Kind::Document, None)),
            "Pragma: no-cache\r\nCache-Control: no-cache\r\nCookie: lang=fr\r\n"
        );
    }
}
