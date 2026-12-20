mod coding;
mod encoding;
mod freshness;
mod member;
use super::{address::Url, resource::Kind, RequestClass};
use alloc::{format, string::String, vec::Vec};
use coding::Coding;
use encoding::Encoding;

const HEADER_LIMIT: usize = 16 * 1024;
pub(super) const BODY_LIMIT: usize = 384 * 1024;
pub(super) const DOCUMENT_LIMIT: usize = 3584 * 1024;
const LARGE_WIRE_LIMIT: usize = 1024 * 1024;
const MODULE_WIRE: usize = super::budget::MODULE_SIZE + 32 * 1024;
const MAX_WIRE: usize = HEADER_LIMIT + member::SCRIPT_WIRE_LIMIT + 32 * 1024;
const TOO_LARGE: &str = "The page exceeds the reader limit.";
const INVALID: &str = "Invalid or incomplete HTTPS response.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Html,
    Protected(crate::Protection),
    Restricted,
    Plain,
    Css,
    Script,
    Json,
    Png,
    Jpeg,
    Webp,
    Gif,
    Svg,
    Other,
}

fn token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

fn inline_content(value: &str) -> bool {
    let mut parts = value.split(';');
    if !parts
        .next()
        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("inline"))
    {
        return false;
    }
    let mut seen = 0;
    for parameter in parts {
        let Some((name, raw)) = parameter.split_once('=') else {
            return false;
        };
        let bit = if name.trim().eq_ignore_ascii_case("filename") {
            1
        } else if name.trim().eq_ignore_ascii_case("filename*") {
            2
        } else {
            return false;
        };
        if seen & bit != 0 {
            return false;
        }
        seen |= bit;
        let raw = raw.trim();
        let token = raw.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
        if token.is_some() && bit == 2 {
            return false;
        }
        let value = token.unwrap_or(raw);
        if value.is_empty()
            || value.len() > 512
            || !value
                .bytes()
                .all(|b| token_byte(b) || token.is_some() && b" ()[]".contains(&b))
        {
            return false;
        }
    }
    true
}

fn raster_type(path: &str) -> Option<Media> {
    if path.contains('?') {
        return None;
    }
    match path.rsplit_once('.')?.1 {
        "webp" => Some(Media::Webp),
        "png" => Some(Media::Png),
        "jpg" | "jpeg" => Some(Media::Jpeg),
        "gif" => Some(Media::Gif),
        _ => None,
    }
}

fn content_type(value: &str) -> (Media, Encoding) {
    let mut parts = value.split(';');
    let mime = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let mut encoding = Encoding::Automatic;
    for parameter in parts {
        let Some((key, raw)) = parameter.split_once('=') else {
            return (Media::Other, Encoding::Unsupported);
        };
        if !key.trim().eq_ignore_ascii_case("charset") {
            continue;
        }
        if encoding != Encoding::Automatic {
            return (Media::Other, Encoding::Unsupported);
        }
        encoding = Encoding::from_label(raw);
        if mime == "text/html" {
            if encoding == Encoding::Unsupported {
                return (Media::Restricted, encoding);
            }
        } else if encoding != Encoding::Utf8
            && !raw
                .trim()
                .trim_matches('"')
                .eq_ignore_ascii_case("us-ascii")
        {
            return (Media::Other, encoding);
        }
    }
    let kind = match mime.as_str() {
        "text/html" => Media::Html,
        "text/plain" => Media::Plain,
        "text/css" => Media::Css,
        "text/javascript"
        | "application/javascript"
        | "application/ecmascript"
        | "text/ecmascript"
        | "application/x-javascript"
        | "application/x-ecmascript"
        | "text/x-javascript"
        | "text/x-ecmascript"
        | "text/javascript1.0"
        | "text/javascript1.1"
        | "text/javascript1.2"
        | "text/javascript1.3"
        | "text/javascript1.4"
        | "text/javascript1.5"
        | "text/jscript"
        | "text/livescript" => Media::Script,
        "application/json" => Media::Json,
        "image/png" => Media::Png,
        "image/jpeg" => Media::Jpeg,
        "image/webp" => Media::Webp,
        "image/gif" => Media::Gif,
        "image/svg+xml" => Media::Svg,
        _ => Media::Other,
    };
    (kind, encoding)
}

pub enum Response {
    Next(Url),
    Text(Vec<u8>, Media),
    Packed(Vec<u8>, Media),
}
type Result<T> = core::result::Result<T, &'static str>;

pub fn request(
    url: &Url,
    origin: Option<&str>,
    kind: Kind,
    preference: &mut crate::language::Language,
) -> String {
    let language = preference.headers(kind, origin);
    let origin = origin
        .map(|value| format!("Origin: {value}\r\n"))
        .unwrap_or_default();
    format!("GET {} HTTP/1.1\r\nHost: {}\r\n{origin}{language}User-Agent: Lumen/0.1\r\nAccept: text/html, text/plain, text/css, text/javascript, application/javascript, application/json, image/png, image/jpeg, image/webp, image/gif, image/svg+xml\r\nAccept-Encoding: gzip, deflate\r\nConnection: keep-alive\r\n\r\n",url.path,url.host)
}

fn status_error(code: &str, challenge: bool) -> &'static str {
    match code {
        "403" if challenge => {
            "HTTP 403 · Browser verification is required. Lumen cannot complete this site’s check."
        }
        _ if challenge => "The site requires a browser verification check Lumen cannot complete.",
        "401" => "HTTP 401 · This page requires sign-in. Credentials are disabled.",
        "403" => "HTTP 403 · The site refused access to this page.",
        "404" => "HTTP 404 · The site could not find this page. Check the address.",
        "410" => "HTTP 410 · The site removed this page.",
        "429" => "HTTP 429 · Too many requests. Wait before trying again.",
        "451" => "HTTP 451 · This page is unavailable for legal reasons.",
        "500" => "HTTP 500 · The site reported a server error.",
        "502" => "HTTP 502 · The site’s gateway could not reach its server.",
        "503" => "HTTP 503 · This site is temporarily unavailable.",
        "504" => "HTTP 504 · The site’s gateway timed out.",
        "202" => "HTTP 202 · The site has not returned a page yet.",
        "204" => "HTTP 204 · The site returned no content.",
        _ => "The server replied without a usable page.",
    }
}

struct Body {
    start: usize,
    limit: usize,
    length: Option<usize>,
    chunked: bool,
    media: Media,
    coding: Coding,
    encoding: Encoding,
}

#[derive(Default)]
pub struct Reader {
    pub requested: Option<Kind>,
    pub class: RequestClass,
    pub assets: crate::AssetPolicy,
    pub origin: Option<String>,
    input: Vec<u8>,
    keep: bool,
    finished: bool,
    body: Option<Body>,
    chunks: Chunks,
    freshness: freshness::Freshness,
}

impl Reader {
    pub fn fresh_image(&self, utc: u64, elapsed: u64) -> Option<(u32, u32)> {
        if !self.finished
            || self.requested != Some(Kind::Fetch)
            || self.origin.is_some()
            || !self.body.as_ref().is_some_and(|body| {
                matches!(
                    body.media,
                    Media::Jpeg | Media::Png | Media::Gif | Media::Webp | Media::Svg
                )
            })
        {
            return None;
        }
        self.freshness.remaining(utc, elapsed)
    }

    pub fn reusable(&self) -> bool {
        self.keep && self.finished
    }

    pub fn feed(&mut self, base: &Url, data: &[u8], eof: bool) -> Result<Option<Response>> {
        if self.finished {
            self.keep = false;
            return Err(INVALID);
        }
        let old = self.input.len();
        let wire = match self.class {
            RequestClass::Module => Some(MODULE_WIRE),
            RequestClass::Stylesheet => Some(BODY_LIMIT),
            class => class.file_limit(),
        };
        let max = wire.map_or(MAX_WIRE, |limit| HEADER_LIMIT + limit + 32 * 1024);
        if data.len() > max.saturating_sub(old) {
            return Err(TOO_LARGE);
        }
        if old + data.len() > self.input.capacity() && self.input.capacity() > max / 2 {
            self.input
                .try_reserve_exact(max - old)
                .map_err(|_| TOO_LARGE)?;
        } else {
            self.input.try_reserve(data.len()).map_err(|_| TOO_LARGE)?;
        }
        self.input.extend_from_slice(data);
        if self.body.is_none() {
            let start = old.saturating_sub(3);
            let Some(index) = self.input[start..]
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
            else {
                return if self.input.len() > HEADER_LIMIT || eof {
                    Err(INVALID)
                } else {
                    Ok(None)
                };
            };
            let end = start + index;
            if end > HEADER_LIMIT {
                return Err(TOO_LARGE);
            }
            let headers = core::str::from_utf8(&self.input[..end]).map_err(|_| INVALID)?;
            let mut lines = headers.split("\r\n");
            let mut status = lines.next().ok_or(INVALID)?.split(' ');
            let mut persistent = match status.next() {
                Some("HTTP/1.1") => true,
                Some("HTTP/1.0") => false,
                _ => return Err(INVALID),
            };
            let code = status.next().ok_or(INVALID)?;
            let (mut length, mut chunked, mut mime, mut redirect) = (None, false, None, None);
            let mut policy = None;
            let mut coding = None;
            let mut challenge = false;
            let mut disposition = false;
            let mut allow_origin = None;
            let mut cross_origin_blocked = false;
            for (i, line) in lines.enumerate() {
                if i >= 96 || line.bytes().any(|b| b.is_ascii_control() && b != b'\t') {
                    return Err(INVALID);
                }
                let (name, value) = line.split_once(':').ok_or(INVALID)?;
                if name.is_empty() || !name.bytes().all(token_byte) {
                    return Err(INVALID);
                }
                let value = value.trim();
                let name = name.to_ascii_lowercase();
                if self.requested == Some(Kind::Fetch) {
                    self.freshness.field(name.as_str(), value)
                }
                match name.as_str() {
                    "connection" if !value.eq_ignore_ascii_case("keep-alive") => persistent = false,
                    "upgrade" | "proxy-connection" => persistent = false,
                    "content-length" => {
                        if length.is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
                            return Err(INVALID);
                        }
                        let n = value.parse::<usize>().map_err(|_| INVALID)?;
                        if n > member::SCRIPT_WIRE_LIMIT {
                            return Err(TOO_LARGE);
                        }
                        length = Some(n);
                    }
                    "transfer-encoding" => {
                        if chunked || !value.eq_ignore_ascii_case("chunked") {
                            return Err(INVALID);
                        }
                        chunked = true;
                    }
                    "content-encoding" => {
                        if coding.replace(value).is_some() {
                            return Err(INVALID);
                        }
                    }
                    "content-type" => {
                        if mime.is_some() {
                            return Err(INVALID);
                        }
                        let mut parsed = content_type(value);
                        if self.requested == Some(Kind::Picture)
                            && self.origin.is_none()
                            && (value.eq_ignore_ascii_case("application/octet-stream")
                                || value.eq_ignore_ascii_case("binary/octet-stream"))
                        {
                            parsed.0 = raster_type(&base.path).unwrap_or(Media::Other);
                        }
                        mime = Some(parsed);
                    }
                    "cf-mitigated" if value.eq_ignore_ascii_case("challenge") => challenge = true,
                    "access-control-allow-origin" if self.origin.is_some() => {
                        if allow_origin.replace(value).is_some() {
                            return Err(INVALID);
                        }
                    }
                    "cross-origin-resource-policy"
                        if !value.eq_ignore_ascii_case("cross-origin") =>
                    {
                        cross_origin_blocked = true;
                    }
                    "content-security-policy" => {
                        policy = Some(if policy.is_some() {
                            self.assets = crate::AssetPolicy::default();
                            Media::Restricted
                        } else if let Some(p) = crate::Protection::compile(&base.host, value) {
                            self.assets = crate::AssetPolicy::compile(value);
                            Media::Protected(p)
                        } else {
                            Media::Restricted
                        });
                    }
                    "content-disposition" => {
                        if disposition || !inline_content(value) {
                            return Err("Downloads are disabled.");
                        }
                        disposition = true;
                    }
                    "location" => {
                        if redirect.is_some() {
                            return Err(INVALID);
                        }
                        redirect = Some(value);
                    }
                    _ => (),
                }
            }
            if length.is_some() && chunked {
                return Err(INVALID);
            }
            if let Some(origin) = self.origin.as_deref() {
                if cross_origin_blocked || !allow_origin.is_some_and(|s| s == "*" || s == origin) {
                    return Err("The resource server did not permit this origin.");
                }
            }
            if matches!(code, "301" | "302" | "303" | "307" | "308") {
                let location = redirect.ok_or(INVALID)?;
                let next = if self.requested == Some(Kind::Document) {
                    base.document_redirect(location)
                } else {
                    base.join(location)
                };
                return Ok(Some(Response::Next(next.ok_or("Unsupported redirect.")?)));
            }
            if code != "200" || challenge {
                return Err(status_error(code, challenge));
            }
            let (mut mime, encoding) = mime.ok_or("This response has no content type.")?;
            if mime == Media::Other {
                return Err("Unsupported content type or encoding.");
            }
            if mime == Media::Html {
                mime = policy.unwrap_or(mime);
            }
            let coding = Coding::parse(coding.unwrap_or("identity"))?;
            let limit = match (self.requested, mime, coding) {
                (Some(Kind::Script), Media::Script, Coding::Gzip) => member::SCRIPT_WIRE_LIMIT,
                (
                    Some(Kind::Document),
                    Media::Html | Media::Protected(_) | Media::Restricted,
                    Coding::Gzip | Coding::Identity,
                ) => LARGE_WIRE_LIMIT,
                _ => BODY_LIMIT,
            };
            let limit = limit.min(wire.unwrap_or(limit));
            if let Some(size) = length {
                if size > limit {
                    return Err(TOO_LARGE);
                }
                let remaining = (end + 4 + size).saturating_sub(self.input.len());
                self.input
                    .try_reserve_exact(remaining)
                    .map_err(|_| TOO_LARGE)?;
            }
            self.keep = persistent && (chunked || length.is_some());
            self.body = Some(Body {
                start: end + 4,
                limit,
                length,
                chunked,
                media: mime,
                coding,
                encoding,
            });
        }
        let body = self.body.as_ref().ok_or(INVALID)?;
        if eof {
            self.keep = false;
        }
        let size = if body.chunked {
            match self
                .chunks
                .consume(&mut self.input, body.start, body.limit)?
            {
                Some(size) => size,
                None if eof => return Err(INVALID),
                None => return Ok(None),
            }
        } else {
            let size = self.input.len() - body.start;
            if size > body.limit {
                return Err(TOO_LARGE);
            }
            if let Some(len) = body.length {
                if size > len || (eof && size != len) {
                    return Err(INVALID);
                }
                if size < len {
                    return Ok(None);
                }
            } else if !eof {
                return Ok(None);
            }
            self.input.copy_within(body.start.., 0);
            size
        };
        let mut bytes = core::mem::take(&mut self.input);
        bytes.truncate(size);

        let pack = matches!(
            (self.requested, body.media),
            (Some(Kind::Style), Media::Css) | (Some(Kind::Script), Media::Script)
        );
        if pack
            && body.coding == Coding::Gzip
            && member::member(
                &bytes,
                self.class
                    .file_limit()
                    .unwrap_or(if body.media == Media::Script {
                        member::SCRIPT_LIMIT
                    } else {
                        2 * 1024 * 1024
                    }),
            )?
            .size
                > 160 * 1024
        {
            self.finished = true;
            return Ok(Some(Response::Packed(bytes, body.media)));
        }
        let expanded = if self.requested == Some(Kind::Document) && body.limit == LARGE_WIRE_LIMIT {
            DOCUMENT_LIMIT
        } else {
            BODY_LIMIT
        };
        let expanded = expanded.min(self.class.file_limit().unwrap_or(expanded));
        let decoded = body.coding.decode(bytes, expanded)?;
        let (decoded, mime) = if self.requested == Some(Kind::Document)
            && matches!(body.media, Media::Html | Media::Protected(_))
        {
            body.encoding.html(decoded, body.media)?
        } else {
            (decoded, body.media)
        };
        self.finished = true;
        Ok(Some(Response::Text(decoded, mime)))
    }
}

#[derive(Default)]
struct Chunks {
    offset: usize,
    written: usize,
    count: usize,
}

impl Chunks {
    fn consume(&mut self, data: &mut [u8], start: usize, limit: usize) -> Result<Option<usize>> {
        self.offset = self.offset.max(start);
        while self.count < 2048 {
            let tail = &data[self.offset..];
            let Some(n) = tail.windows(2).take(9).position(|s| s == b"\r\n") else {
                return if tail.len() > 9 {
                    Err(INVALID)
                } else {
                    Ok(None)
                };
            };
            let line = &tail[..n];
            if line.is_empty() || !line.iter().all(u8::is_ascii_hexdigit) {
                return Err(INVALID);
            }
            let len = usize::from_str_radix(core::str::from_utf8(line).map_err(|_| INVALID)?, 16)
                .map_err(|_| INVALID)?;
            if len > limit - self.written {
                return Err(TOO_LARGE);
            }
            let begin = self.offset + n + 2;
            let end = begin + len;
            if data.len() < end + 2 {
                return Ok(None);
            }
            if &data[end..end + 2] != b"\r\n" {
                return Err(INVALID);
            }
            if len == 0 {
                return if data.len() == end + 2 {
                    Ok(Some(self.written))
                } else {
                    Err(INVALID)
                };
            }
            data.copy_within(begin..end, self.written);
            self.written += len;
            self.offset = end + 2;
            self.count += 1;
        }
        Err(TOO_LARGE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_reuse_requires_a_complete_same_origin_fetch() {
        let url = Url::parse("https://www.example.org/resource").unwrap();
        let reply = |requested: Kind, mime: &str, headers: &str| {
            let raw=format!("HTTP/1.1 200 OK\r\nDate: Sun, 06 Nov 1994 08:49:37 GMT\r\nCache-Control: max-age=600\r\nVary: Accept-Encoding\r\nAge: 580\r\n{headers}Content-Type: {mime}\r\nContent-Length: 4\r\n\r\n");
            let mut reader = Reader {
                requested: Some(requested),
                ..Reader::default()
            };
            assert!(reader.feed(&url, raw.as_bytes(), false).unwrap().is_none());
            assert!(reader.fresh_image(784111777, 25).is_none());
            reader.feed(&url, b"\xff\xd8\xff\xdb", true).unwrap();
            reader.fresh_image(784111777, 25)
        };
        assert_eq!(reply(Kind::Fetch, "image/jpeg", ""), Some((19, 581)));
        assert_eq!(
            reply(Kind::Fetch, "image/jpeg", "Cache-Control: no-store\r\n"),
            None
        );
        assert_eq!(reply(Kind::Fetch, "image/jpeg", "Age: 10\r\n"), None);
        assert_eq!(reply(Kind::Fetch, "application/json", ""), None);
        assert_eq!(reply(Kind::Picture, "image/jpeg", ""), None);
    }

    #[test]
    fn field_names_use_http_tokens_without_aliasing_framing_headers() {
        let url = Url::parse("https://www.example.org/").unwrap();
        let reply = |name: &str| {
            let raw=format!("HTTP/1.1 200 OK\r\n{name}: 2\r\nContent-Type: text/html\r\nContent-Length: 1\r\n\r\nx");
            Reader::default().feed(&url, raw.as_bytes(), true)
        };
        for name in [
            "X_TEST_TYPE",
            "Content_Length",
            "X.a-b",
            "Metrics!#$%&'*+-.^_~|`",
        ] {
            assert!(matches!(
                reply(name),
                Ok(Some(Response::Text(_, Media::Html)))
            ));
        }
        for name in [
            "",
            "cOnTeNt-LeNgTh",
            " field",
            "field ",
            "x\ty",
            "x/y",
            "X=1",
            "name@host",
            "(token)",
            "FOO\u{7f}",
            "T\u{e9}st",
        ] {
            assert!(matches!(reply(name), Err(INVALID)));
        }
    }

    #[test]
    fn cdn_response_requires_unambiguous_permission_for_the_exact_origin() {
        let url = Url::parse("https://cdn.example.org/file.css").unwrap();
        let mut language = crate::language::Language {
            french: true,
            once: None,
        };
        let sending = request(
            &url,
            Some("https://www.example.org"),
            Kind::Style,
            &mut language,
        );
        assert!(!sending.contains("Accept-Language:"));
        assert!(sending.contains("\r\nOrigin: https://www.example.org\r\n"));
        assert!(!sending.contains("Referer:") && !sending.contains("Cookie:"));
        assert!(!request(&url, None, Kind::Document, &mut Default::default()).contains("Origin:"));
        assert!(
            !request(&url, None, Kind::Document, &mut Default::default())
                .contains("Accept-Language:")
        );
        assert!(request(&url, None, Kind::Document, &mut language)
            .contains("\r\nAccept-Language: fr-FR,"));
        let allowed = |header: &str| {
            let mut reader = Reader {
                origin: Some("https://www.example.org".into()),
                ..Reader::default()
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nContent-Length: 1\r\n{header}\r\nx"
            );
            matches!(
                reader.feed(&url, response.as_bytes(), false),
                Ok(Some(Response::Text(_, Media::Css)))
            )
        };
        assert!(allowed(
            "Access-Control-Allow-Origin: https://www.example.org\r\n"
        ));
        assert!(allowed("Access-Control-Allow-Origin: *\r\n"));
        for deny in [
            "",
            "Access-Control-Allow-Origin: null\r\n",
            "Access-Control-Allow-Origin: https://www.example.org.attacker.org\r\n",
            "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Origin: *\r\n",
            "Access-Control-Allow-Origin: *\r\nCross-Origin-Resource-Policy: same-origin\r\n",
        ] {
            assert!(!allowed(deny), "{deny}");
        }
    }

    #[test]
    fn only_a_complete_unambiguous_http11_body_can_reuse_a_connection() {
        let url = Url::parse("https://www.iana.org/").unwrap();
        for (version, extra, eof, expected) in [
            ("1.1", "", false, true),
            ("1.1", "Connection: keep-alive\r\n", false, true),
            ("1.1", "Connection: close\r\n", false, false),
            ("1.1", "Connection: keep-alive, close\r\n", false, false),
            (
                "1.1",
                "Connection: close\r\nConnection: keep-alive\r\n",
                false,
                false,
            ),
            ("1.1", "", true, false),
            ("1.0", "Connection: keep-alive\r\n", false, false),
        ] {
            let mut reader = Reader::default();
            let header=format!("HTTP/{version} 200 OK\r\n{extra}Content-Type: text/plain\r\nContent-Length: 3\r\n\r\nab");
            assert!(reader
                .feed(&url, header.as_bytes(), false)
                .unwrap()
                .is_none());
            assert!(!reader.reusable());
            let response = reader.feed(&url, b"c", eof).unwrap();
            assert!(matches!(response,Some(Response::Text(body,_)) if body==b"abc"));
            assert_eq!(reader.reusable(), expected);
            assert!(reader.feed(&url, b"another reply", false).is_err());
            assert!(!reader.reusable());
        }
        let mut reader = Reader::default();
        reader.feed(&url,b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n0\r\n\r\n",false).unwrap().unwrap();
        assert!(reader.reusable());
        let mut reader = Reader::default();
        assert!(reader.feed(&url,b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 1\r\n\r\naHTTP/1.1 200 OK",false).is_err());
        assert!(!reader.reusable());
    }

    #[test]
    fn distinguishes_server_checks_refusals_and_missing_pages() {
        let base = Url::parse("https://www.iana.org/").unwrap();
        for (code, extra, expected) in [
            (
                "403",
                "Cf-Mitigated: challenge\r\n",
                "HTTP 403 · Browser verification",
            ),
            ("403", "", "HTTP 403 · The site refused"),
            ("404", "", "HTTP 404"),
            ("429", "", "HTTP 429"),
            (
                "200",
                "cf-mitigated: Challenge\r\n",
                "The site requires a browser verification",
            ),
        ] {
            let reply=format!("HTTP/1.1 {code} message\r\n{extra}Content-Type: text/html\r\n\r\n<script>alert()</script>");
            let value = Reader::default().feed(&base, reply.as_bytes(), true);
            assert!(matches!(value,Err(e) if e.starts_with(expected)));
        }
    }

    #[test]
    fn arbitrary_fragmentation_yields_one_complete_page() {
        let url = Url::parse("https://www.iana.org/").unwrap();
        for message in [
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 5\r\n\r\nhello",
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nhel\r\n2\r\nlo\r\n0\r\n\r\n"
        ]{
            let mut reader=Reader::default();
            for (n,b) in message.bytes().enumerate(){
                let value=reader.feed(&url,&[b],false).unwrap();
                if n+1<message.len(){assert!(value.is_none());}
                else {assert!(matches!(value,Some(Response::Text(body,Media::Html)) if body==b"hello"));}
            }
        }
    }

    #[test]
    fn mime_is_unambiguous_and_unknown_page_policy_uses_read_only_mode() {
        let url = Url::parse("https://www.iana.org/").unwrap();
        let reply = |header: &str| {
            let head = format!("HTTP/1.1 200 OK\r\n{header}\r\n\r\nbody");
            Reader::default().feed(&url, head.as_bytes(), true)
        };
        assert!(reply("Content-Type: unknown\r\nContent-Type: text/javascript").is_err());
        assert!(reply("Content-Type: text/javascript; charset=utf-16").is_err());
        for mime in [
            "application/x-javascript; charset=utf-8",
            "text/x-ecmascript",
            "text/jscript",
            "text/javascript1.4",
        ] {
            assert_eq!(content_type(mime).0, Media::Script);
        }
        for mime in [
            "application/x-javascript; charset=utf-16",
            "text/javascript1.6",
            "application/json",
            "application/octet-stream",
        ] {
            assert_ne!(content_type(mime).0, Media::Script);
        }
        assert!(
            matches!(reply("Content-Type: text/html\r\nContent-Security-Policy: default-src 'self'"),
            Ok(Some(Response::Text(_,Media::Protected(p)))) if p.scripts() && p.permits("SCRIPT a",true))
        );
        assert!(matches!(
            reply("Content-Type: text/html\r\nContent-Security-Policy: sandbox"),
            Ok(Some(Response::Text(_, Media::Restricted)))
        ));
        assert!(matches!(
            reply("Content-Type: text/css; charset=UTF-8"),
            Ok(Some(Response::Text(_, Media::Css)))
        ));
    }

    #[test]
    fn bounded_assets_reject_oversized_headers_and_expansion_before_delivery() {
        use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};
        let url = Url::parse("https://assets.example.org/test").unwrap();
        for (class, kind, mime) in [
            (RequestClass::Icon, Kind::Picture, "image/svg+xml"),
            (RequestClass::Thumbnail, Kind::Picture, "image/webp"),
            (RequestClass::ComponentStyle, Kind::Style, "text/css"),
            (RequestClass::Catalog, Kind::Catalog, "application/json"),
            (
                RequestClass::Library,
                Kind::Script,
                "application/javascript",
            ),
        ] {
            let limit = class.file_limit().unwrap();
            let make_reader = || Reader {
                requested: Some(kind),
                class,
                ..Default::default()
            };
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n",
                limit + 1
            );
            let mut reader = make_reader();
            assert!(matches!(
                reader.feed(&url, header.as_bytes(), false),
                Err(TOO_LARGE)
            ));
            assert!(reader.input.capacity() < limit);
            let oversized = alloc::vec![b'a'; limit + 1];
            let mut gzip = b"\x1f\x8b\x08\0\0\0\0\0\0\xff".to_vec();
            gzip.extend_from_slice(&compress_to_vec(&oversized, 4));
            gzip.extend_from_slice(&crc32fast::hash(&oversized).to_le_bytes());
            gzip.extend_from_slice(&(oversized.len() as u32).to_le_bytes());
            let zlib = compress_to_vec_zlib(&oversized, 4);
            for (coding, bytes) in [("gzip", gzip), ("deflate", zlib)] {
                let mut packet = format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Encoding: {coding}\r\nContent-Length: {}\r\n\r\n", bytes.len()).into_bytes();
                packet.extend_from_slice(&bytes);
                assert!(
                    matches!(make_reader().feed(&url, &packet, false), Err(TOO_LARGE)),
                    "{class:?} {coding}"
                );
            }
            let mut reader = make_reader();
            let header = format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n", limit + 1);
            assert!(matches!(
                reader.feed(&url, header.as_bytes(), false),
                Err(TOO_LARGE)
            ));
        }
    }

    #[test]
    fn module_transfers_bound_the_advertised_and_streamed_body() {
        let url = Url::parse("https://example.org/main.js").unwrap();
        let mut reader = Reader {
            requested: Some(Kind::Script),
            class: RequestClass::Module,
            ..Default::default()
        };
        let header = format!("HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n", MODULE_WIRE + 1);
        assert!(matches!(
            reader.feed(&url, header.as_bytes(), false),
            Err(TOO_LARGE)
        ));
        let mut reader = Reader {
            requested: Some(Kind::Script),
            class: RequestClass::Module,
            ..Default::default()
        };
        let header = b"HTTP/1.1 200 OK\r\nContent-Type: application/javascript\r\nContent-Encoding: gzip\r\n\r\n";
        assert!(matches!(reader.feed(&url, header, false), Ok(None)));
        let bytes = alloc::vec![0; MODULE_WIRE + 1];
        assert!(matches!(reader.feed(&url, &bytes, false), Err(TOO_LARGE)));
    }

    #[test]
    fn packed_sources_require_matching_requests_mime_types_and_bounded_trailers() {
        use miniz_oxide::deflate::compress_to_vec;
        let url = Url::parse("https://example.org/theme.css").unwrap();
        let reply = |requested: Kind, mime: &str, size: usize| {
            let data = alloc::vec![b'a';size];
            let mut member = b"\x1f\x8b\x08\0\0\0\0\0\0\xff".to_vec();
            member.extend_from_slice(&compress_to_vec(&data, 6));
            member.extend_from_slice(&crc32fast::hash(&data).to_le_bytes());
            member.extend_from_slice(&(size as u32).to_le_bytes());
            let mut input=format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",member.len()).into_bytes();
            input.extend_from_slice(&member);
            let mut reader = Reader {
                requested: Some(requested),
                ..Default::default()
            };
            reader.feed(&url, &input, false)
        };
        assert!(matches!(
            reply(Kind::Style, "text/css", 160 * 1024),
            Ok(Some(Response::Text(_, Media::Css)))
        ));
        assert!(matches!(
            reply(Kind::Style, "text/css", BODY_LIMIT + 1),
            Ok(Some(Response::Packed(_, Media::Css)))
        ));
        assert!(matches!(
            reply(
                Kind::Script,
                "application/x-javascript",
                member::SCRIPT_LIMIT
            ),
            Ok(Some(Response::Packed(_, Media::Script)))
        ));
        assert!(matches!(
            reply(Kind::Document, "text/html", DOCUMENT_LIMIT),
            Ok(Some(Response::Text(data, Media::Html))) if data.len() == DOCUMENT_LIMIT
        ));
        assert!(reply(Kind::Document, "text/html", DOCUMENT_LIMIT + 1).is_err());
        assert!(reply(Kind::Document, "text/plain", BODY_LIMIT + 1).is_err());
        assert!(reply(Kind::Document, "text/css", BODY_LIMIT + 1).is_err());
        assert!(reply(Kind::Script, "text/css", BODY_LIMIT + 1).is_err());
        assert!(reply(Kind::Style, "text/javascript", BODY_LIMIT + 1).is_err());
        assert!(reply(Kind::Fetch, "text/javascript", BODY_LIMIT + 1).is_err());
        assert!(reply(Kind::Script, "text/javascript", member::SCRIPT_LIMIT + 1).is_err());
        assert!(reply(Kind::Style, "text/html", BODY_LIMIT + 1).is_err());
        assert!(reply(Kind::Style, "text/css", 2 * 1024 * 1024 + 1).is_err());
    }

    #[test]
    fn wire_limits_follow_resource_type_and_encoding() {
        let url = Url::parse("https://example.org/a.js").unwrap();
        for (requested, mime, enc, n, allowed) in [
            (
                Kind::Script,
                "text/javascript",
                "gzip",
                member::SCRIPT_WIRE_LIMIT,
                true,
            ),
            (
                Kind::Script,
                "text/javascript",
                "gzip",
                member::SCRIPT_WIRE_LIMIT + 1,
                false,
            ),
            (
                Kind::Document,
                "text/javascript",
                "gzip",
                BODY_LIMIT + 1,
                false,
            ),
            (
                Kind::Script,
                "text/javascript",
                "identity",
                BODY_LIMIT + 1,
                false,
            ),
            (Kind::Document, "text/html", "gzip", LARGE_WIRE_LIMIT, true),
            (
                Kind::Document,
                "text/html",
                "gzip",
                LARGE_WIRE_LIMIT + 1,
                false,
            ),
            (
                Kind::Document,
                "text/html",
                "identity",
                LARGE_WIRE_LIMIT,
                true,
            ),
            (
                Kind::Document,
                "text/html",
                "identity",
                LARGE_WIRE_LIMIT + 1,
                false,
            ),
            (
                Kind::Document,
                "text/html",
                "deflate",
                BODY_LIMIT + 1,
                false,
            ),
            (Kind::Script, "text/html", "gzip", BODY_LIMIT + 1, false),
            (Kind::Style, "text/css", "gzip", BODY_LIMIT + 1, false),
        ] {
            for length in [
                format!("Content-Length: {n}\r\n\r\n"),
                format!("Transfer-Encoding: chunked\r\n\r\n{n:x}\r\n"),
            ] {
                let mut reader = Reader {
                    requested: Some(requested),
                    ..Default::default()
                };
                let wire = format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Encoding: {enc}\r\n{length}");
                let result = reader.feed(&url, wire.as_bytes(), false);
                if allowed {
                    assert!(matches!(result, Ok(None)));
                } else {
                    assert!(matches!(result, Err(TOO_LARGE)));
                }
            }
        }
    }

    #[test]
    fn fragmented_compressed_chunked_response_decodes_only_after_last_byte() {
        let url = Url::parse("https://www.iana.org/").unwrap();
        assert!(request(&url, None, Kind::Document, &mut Default::default())
            .contains("Accept-Encoding: gzip, deflate\r\n"));
        let mut response=b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Encoding: gZiP\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        let data: &[u8] = &[
            31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 243, 72, 205, 201, 201, 87, 240, 41, 205, 77, 205,
            83, 228, 2, 0, 27, 254, 175, 40, 13, 0, 0, 0,
        ];
        for piece in data.chunks(9) {
            response.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
            response.extend_from_slice(piece);
            response.extend_from_slice(b"\r\n");
        }
        response.extend_from_slice(b"0\r\n\r\n");
        let mut r = Reader::default();
        for b in &response[..response.len() - 1] {
            assert!(r.feed(&url, &[*b], false).unwrap().is_none());
        }
        assert!(!r.reusable());
        assert!(
            matches!(r.feed(&url,b"\n",false),Ok(Some(Response::Text(body,Media::Html))) if body==b"Hello Lumen!\n")
        );
        assert!(r.reusable());
        for coding in [
            "br",
            "gzip, deflate",
            "identity\r\nContent-Encoding: identity",
            "gzip",
        ] {
            let header=format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Encoding: {coding}\r\nContent-Length: 1\r\n\r\nx");
            let mut r = Reader::default();
            assert!(r.feed(&url, header.as_bytes(), false).is_err());
            assert!(!r.reusable());
        }
    }

    #[test]
    fn accepts_named_inline_assets_without_permitting_downloads() {
        let url = Url::parse("https://example.org/theme.css").unwrap();
        let accepts = |header: &str| {
            let reply=format!("HTTP/1.1 200 OK\r\nContent-Disposition: {header}\r\nContent-Type: text/css\r\nContent-Length: 1\r\n\r\nx");
            matches!(
                Reader::default().feed(&url, reply.as_bytes(), false),
                Ok(Some(Response::Text(_, Media::Css)))
            )
        };
        for header in [
            "inline",
            "INLINE; FILENAME=main.css",
            r#"inline; filename="theme.65fa.css""#,
            r#"inline ; filename = "Style (3).css"; filename*=UTF-8''style.css"#,
        ] {
            assert!(accepts(header), "{header}");
        }
        for header in [
            "attachment; filename=main.css",
            "inline; attachment",
            "inline; filename=main.css, attachment",
            "inline; filename=\"no-extension",
            "inline; filename=main.css; filename=second.css",
            "inline\r\nContent-Disposition: inline",
            "inline\r\nContent-Disposition: attachment",
            "inline; filename=../../style.css",
        ] {
            assert!(!accepts(header), "{header}");
        }
    }

    #[test]
    fn generic_binary_requires_a_same_origin_raster_with_matching_signature() {
        let response = |kind, path, headers: &str, origin| {
            let url = Url {
                host: "example.org".into(),
                path,
            };
            let mut reader = Reader {
                requested: Some(kind),
                origin,
                ..Reader::default()
            };
            let wire =
                format!("HTTP/1.1 200 OK\r\n{headers}Content-Length: 12\r\n\r\nRIFF\0\0\0\0WEBP");
            reader.feed(&url, wire.as_bytes(), true)
        };
        let mime = "Content-Type: binary/octet-stream\r\n";
        let path = "/art.webp";
        for header in [mime, "Content-Type: application/octet-stream\r\n"] {
            let result = response(Kind::Picture, path.into(), header, None);
            let Ok(Some(Response::Text(data, media))) = result else {
                panic!()
            };
            assert_eq!(media, Media::Webp);
            let url = Url::parse("https://example.org/art.webp").unwrap();
            assert!(Kind::Picture
                .render(&url, data, media, &mut Vec::new())
                .is_ok());
            assert!(Kind::Picture
                .render(&url, b"<svg/>".to_vec(), media, &mut Vec::new())
                .is_err());
        }
        for kind in [Kind::Document, Kind::Fetch, Kind::Style, Kind::Script] {
            assert!(response(kind, path.into(), mime, None).is_err());
        }
        for name in ["/art.svg", "/art", "/art.webp?x", "/api?as=.webp"] {
            assert!(response(Kind::Picture, name.into(), mime, None).is_err());
        }
        let strict = format!("X-Content-Type-Options: nosniff\r\n{mime}");
        assert!(response(Kind::Picture, path.into(), &strict, None).is_ok());
        for kind in [Kind::Document, Kind::Fetch, Kind::Style, Kind::Script] {
            assert!(response(kind, path.into(), &strict, None).is_err());
        }
        let cors = format!("{mime}Access-Control-Allow-Origin: *\r\n");
        assert!(response(
            Kind::Picture,
            path.into(),
            &cors,
            Some("https://other.example".into())
        )
        .is_err());
    }

    #[test]
    fn only_top_level_aliases_can_upgrade_a_redirect() {
        let base = Url::parse("https://example.org/").unwrap();
        let wire = b"HTTP/1.1 301 Moved\r\nLocation: http://www.example.org/shop\r\n\r\n";
        for kind in [
            Kind::Document,
            Kind::Style,
            Kind::Script,
            Kind::Fetch,
            Kind::Picture,
        ] {
            let mut reader = Reader {
                requested: Some(kind),
                ..Reader::default()
            };
            let response = reader.feed(&base, wire, true);
            if kind == Kind::Document {
                assert!(
                    matches!(response, Ok(Some(Response::Next(url))) if url.full() == "https://www.example.org/shop")
                );
            } else {
                assert!(matches!(response, Err("Unsupported redirect.")));
            }
        }
    }

    #[test]
    fn refuses_ambiguous_framing_redirects_and_downloads() {
        let url = Url::parse("https://www.iana.org/").unwrap();
        for header in [
            "200 OK\r\nContent-Length: 1\r\nContent-Length: 1",
            "200 OK\r\nContent-Length: 1\r\nTransfer-Encoding: chunked",
            "200 OK\r\nContent-Length: 1234567",
            "200 OK\r\nContent-Disposition: attachment",
            "302 Found\r\nLocation: http://www.iana.org/",
            "200 OK\r\nContent-Encoding: gzip",
        ] {
            let raw = format!("HTTP/1.1 {header}\r\nContent-Type: text/html\r\n\r\nx");
            assert!(Reader::default().feed(&url, raw.as_bytes(), true).is_err());
        }
    }
}
