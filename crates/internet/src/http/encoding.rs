use super::{Media, Result, DOCUMENT_LIMIT, TOO_LARGE};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Encoding {
    Automatic,
    Utf8,
    Western,
    Unsupported,
}

impl Encoding {
    pub fn from_label(label: &str) -> Self {
        match label.trim().trim_matches('"').to_ascii_lowercase().as_str() {
            "utf8" | "utf-8" | "unicode-1-1-utf-8" => Self::Utf8,
            "iso-8859-1" | "iso8859-1" | "iso_8859-1" | "latin1" | "l1" | "windows-1252"
            | "cp1252" | "x-cp1252" | "ascii" | "us-ascii" => Self::Western,
            _ => Self::Unsupported,
        }
    }

    pub fn html(self, mut data: Vec<u8>, mut media: Media) -> Result<(Vec<u8>, Media)> {
        if data.starts_with(b"\xef\xbb\xbf") {
            data.copy_within(3.., 0);
            data.truncate(data.len() - 3);
            return Ok((data, media));
        }
        if data.starts_with(b"\xfe\xff") || data.starts_with(b"\xff\xfe") {
            return Ok((data, Media::Restricted));
        }
        let guessed = self == Self::Automatic && core::str::from_utf8(&data).is_err();
        if guessed {
            let prefix = &data[..data.len().min(1024)];
            if prefix
                .windows(7)
                .any(|s| s.eq_ignore_ascii_case(b"charset"))
            {
                return Ok((data, Media::Restricted));
            }
            media = match media {
                Media::Html => Media::Protected(crate::Protection::passive()),
                Media::Protected(policy) => Media::Protected(policy.without_scripts()),
                other => other,
            };
        }
        if guessed || self == Self::Western {
            transcode(&mut data)?;
        }
        Ok((data, media))
    }
}

fn western(byte: u8) -> char {
    const SPECIAL: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    if (128..160).contains(&byte) {
        SPECIAL[usize::from(byte - 128)]
    } else {
        char::from(byte)
    }
}

fn transcode(data: &mut Vec<u8>) -> Result<()> {
    let len = data.len();
    let Some(first) = data.iter().position(|b| !b.is_ascii()) else {
        return Ok(());
    };
    let extra: usize = data[first..]
        .iter()
        .map(|b| western(*b).len_utf8() - 1)
        .sum();
    if len + extra > DOCUMENT_LIMIT {
        return Err(TOO_LARGE);
    }
    data.try_reserve_exact(extra).map_err(|_| TOO_LARGE)?;
    let mut at = len + extra;
    data.resize(at, 0);
    for i in (first..len).rev() {
        let c = western(data[i]);
        at -= c.len_utf8();
        c.encode_utf8(&mut data[at..]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn western_labels_convert_and_utf8_bom_wins() {
        for label in ["ISO-8859-1", "Windows-1252", "\"cp1252\""] {
            let encoding = Encoding::from_label(label);
            let input = b"<h1>Fran\xe7ais \x96 \x8010</h1>";
            let (result, media) = encoding.html(input.to_vec(), Media::Html).unwrap();
            assert_eq!(media, Media::Html);
            assert_eq!(result, "<h1>Français – €10</h1>".as_bytes());
            let (result, _) = encoding
                .html("\u{feff}déjà".as_bytes().to_vec(), Media::Html)
                .unwrap();
            assert_eq!(result, "déjà".as_bytes());
        }
    }

    #[test]
    fn unknown_charset_never_enables_scripts_or_overrides_a_meta_declaration() {
        let (_, media) = Encoding::Automatic
            .html(b"<p>Fran\xe7ais".to_vec(), Media::Html)
            .unwrap();
        assert!(matches!(media, Media::Protected(p) if !p.scripts() && p.images()));
        for html in [b"<meta charset='utf-8'>\xe7".as_slice(), b"\xff\xfefoo"] {
            let (_, media) = Encoding::Automatic
                .html(html.to_vec(), Media::Html)
                .unwrap();
            assert_eq!(media, Media::Restricted);
        }
        let mut too_long = vec![0x80; DOCUMENT_LIMIT / 3 + 1];
        assert_eq!(transcode(&mut too_long), Err(TOO_LARGE));
    }
}
