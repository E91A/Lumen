use alloc::{collections::BTreeSet, string::String, vec::Vec};

use super::MAX_RESULT;

pub(super) struct Names<'a>(pub BTreeSet<&'a str>);

fn boundary(token: &[u8], start: usize, mut depth: usize) -> Option<usize> {
    let group = depth != 0;
    let mut quote = 0u8;
    let mut escaped = false;
    for (i, &c) in token.iter().enumerate().skip(start) {
        if escaped {
            escaped = false;
        } else if c == b'\\' {
            escaped = true;
        } else if quote != 0 {
            if c == quote {
                quote = 0
            }
        } else {
            match c {
                b'\'' | b'"' => quote = c,
                b'[' | b'(' => depth += 1,
                b']' | b')' => {
                    depth = depth.checked_sub(1)?;
                    if group && depth == 0 {
                        return Some(i + 1);
                    }
                }
                b',' if !group && depth == 0 => return Some(i),
                _ => {}
            }
        }
    }
    None
}

fn ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')
}

fn unescape(source: &str, i: &mut usize, start: usize) -> Option<String> {
    let token = source.as_bytes();
    let mut name = String::from(&source[start..*i]);
    while *i < token.len() {
        if token[*i] == b'\\' {
            *i += 1;
            let c = *token.get(*i)?;
            if c.is_ascii_hexdigit() {
                let from = *i;
                while *i < token.len() && *i - from < 6 && token[*i].is_ascii_hexdigit() {
                    *i += 1
                }
                let value = u32::from_str_radix(&source[from..*i], 16).ok()?;
                if value == 0 {
                    return None;
                }
                name.push(char::from_u32(value)?);
                if token.get(*i).is_some_and(u8::is_ascii_whitespace) {
                    if token.get(*i..*i + 2) == Some(b"\r\n") {
                        *i += 1
                    }
                    *i += 1
                }
            } else if matches!(c, b'\r' | b'\n' | 0x0c) {
                return None;
            } else {
                name.push(c as char);
                *i += 1
            }
        } else if ident(token[*i]) {
            name.push(token[*i] as char);
            *i += 1
        } else {
            break;
        }
    }
    Some(name)
}

impl Names<'_> {
    fn possible(&self, selector: &str) -> bool {
        if !selector.is_ascii() || selector.contains('|') {
            return true;
        }
        let token = selector.as_bytes();
        let mut i = 0;
        while i < token.len() {
            let first = token[i];
            if first == b':' {
                i += 1;
                if token.get(i) == Some(&b':') {
                    i += 1
                }
                while i < token.len() && ident(token[i]) {
                    i += 1
                }
                if token.get(i) == Some(&b'\\') {
                    return true;
                }
                continue;
            }
            if matches!(first, b'[' | b'(') {
                let Some(next) = boundary(token, i + 1, 1) else {
                    return true;
                };
                i = next;
                continue;
            }
            if first == b'*' || first.is_ascii_whitespace() || matches!(first, b'>' | b'+' | b'~') {
                i += 1;
                continue;
            }
            let start = i;
            let named = matches!(first, b'#' | b'.');
            if named {
                i += 1
            }
            let from = i;
            while i < token.len() && ident(token[i]) {
                i += 1
            }
            let decoded;
            let key = if token.get(i) == Some(&b'\\') {
                let Some(value) = unescape(selector, &mut i, start) else {
                    return true;
                };
                decoded = value;
                decoded.as_str()
            } else if from == i {
                return true;
            } else {
                &selector[start..i]
            };
            if !self.0.contains(key)
                && (named
                    || !key.bytes().any(|b| b.is_ascii_uppercase())
                    || !self.0.contains(key.to_ascii_lowercase().as_str()))
            {
                return false;
            }
        }
        true
    }

    pub(super) fn select(&self, mut list: &str, result: &mut Vec<u8>) -> Option<()> {
        let first = result.len();
        while !list.is_empty() {
            let end = boundary(list.as_bytes(), 0, 0).unwrap_or(list.len());
            let item = &list[..end];
            list = list.get(end + 1..).unwrap_or_default();
            if item.trim().is_empty() || !self.possible(item.trim()) {
                continue;
            }
            let comma = result.len() != first;
            let required = item.len() + usize::from(comma);
            if required > MAX_RESULT - result.len() {
                return None;
            }
            result.try_reserve(required).ok()?;
            if comma {
                result.push(b',')
            }
            result.extend_from_slice(item.as_bytes());
        }
        Some(())
    }
}
