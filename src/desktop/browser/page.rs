use super::super::editor::lines::Lines;
use crate::ui::Font;
mod inline;

pub const HOME: &str = "lumen://home";
pub const START: &str = "H\tFavorites
L\tlumen://convert\tUnit converter
L\tlumen://shortcuts\tBrowser shortcuts
L\tlumen://privacy\tWeb access";

pub fn local(url: &str, native: bool) -> Option<&'static str> {
    match url {
        HOME=>Some(START),
        "lumen://shortcuts"=>Some("H\tBrowser shortcuts
P\tCtrl + L     Select the address
P\tCtrl + I     Check tracking protection and permissions on a web page
P\tEnter     Search DuckDuckGo for keywords or open an HTTPS address
P\t?     Type a question mark first to search for a domain name
P\tAlt + Left or Right     Go back or forward
P\tF5     Reload the page
P\tEsc     Stop loading a page
P\tTab or Shift + Tab     Move between fields and links
P\tEnter     Open a selected link
P\tCtrl + A     Select a whole field, Shift + arrows to extend a selection
P\tPage Up or Page Down     Scroll vertically
P\tLeft or Right     Scroll a wide page horizontally
P\tText view     Read the downloaded page and release the browser process
P\tHome or End     Jump to the top or bottom
L\tlumen://home\tStart page"),
        "lumen://privacy" if native=>Some("H\tWeb access
P\tLumen connects when you open a site or submit a search. The start page and converter work offline.
P\tType words in the address bar and press Enter to search DuckDuckGo Lite. No live suggestions or background searches are sent.
P\tThe DNS server sees the site name. Lumen checks the TLS certificate using your hardware clock. Use public sites only and never type passwords here.
P\tWeb pages run supported scripts and load permitted files automatically. Open Site controls (Ctrl + I) to stop scripts or block external files for this page. Local files start with scripts off.
P\tTracking protection checks known services and common tracking requests before connecting. It removes common click IDs. Some tracking can still get through.
P\tPermitted scripts, stylesheets and pictures may contact other sites. Cookies, password entry and downloads are disabled.
P\tSome sites use a text-only view. Work offline disconnects and clears your history. Choose Go online to resume browsing.
L\tlumen://home\tStart page"),
        "lumen://privacy"=>Some("H\tWeb access
P\tOpening a website or submitting a search connects the host reader automatically. The host checks a local tracking list before fetching public HTTPS pages. No network adapter is exposed to Windows programs.
P\tThe address bar sends keywords to DuckDuckGo Lite only on submission.
P\tThe host checks the destination and TLS certificate. It sends a request without cookies or login credentials. Web addresses can contain private information. Never type passwords here.
P\tThe reader ignores images, scripts and forms. A page may be incomplete. Work offline disconnects and clears the browser history.
L\tlumen://home\tStart page"),
        _=>None,
    }
}

fn valid_link(url: &str) -> bool {
    url.len() <= 480
        && url.bytes().all(|b| b.is_ascii_graphic())
        && (url.starts_with("https://")
            || matches!(
                url,
                HOME | "lumen://convert" | "lumen://privacy" | "lumen://shortcuts"
            ))
}

pub struct Document<'a>(pub &'a str);

pub struct Line<'a> {
    pub top: i32,
    pub left: i32,
    pub text: &'a str,
    pub font: Font,
    pub target: Option<usize>,
    pub height: i32,
}

fn destination(s: &str) -> Option<(&str, &str)> {
    let line = s.strip_prefix("L\t").or_else(|| s.strip_prefix("A\t"))?;
    line.split_once('\t')
}

impl<'a> Document<'a> {
    pub fn link(&self, index: usize) -> Option<&'a str> {
        let (url, _) = destination(self.0.lines().nth(index)?)?;
        valid_link(url).then_some(url)
    }

    pub fn cycle(
        &self,
        width: i32,
        current: Option<usize>,
        reverse: bool,
    ) -> Option<(usize, i32, i32, i32)> {
        let mut first = None;
        let mut last = None;
        let mut before = None;
        let mut after = None;
        for (i, s) in self.0.lines().enumerate() {
            let Some((url, title)) = destination(s) else {
                continue;
            };
            if !valid_link(url) || title.trim().is_empty() {
                continue;
            }
            first.get_or_insert(i);
            last = Some(i);
            if current.is_some_and(|c| i < c) {
                before = Some(i);
            }
            if after.is_none() && current.is_some_and(|c| i > c) {
                after = Some(i);
            }
        }
        let next = if reverse {
            before.or(last)
        } else {
            after.or(first)
        }?;
        let (mut y, mut end) = (i32::MAX, 0);
        let height = self.layout(width, |line| {
            if line.target == Some(next) {
                y = y.min(line.top);
                end = line.top + line.height;
            }
        });
        (end > y).then(|| (next, y, end - y, height))
    }

    pub fn height(&self, width: i32) -> i32 {
        self.layout(width, |_| {})
    }

    pub fn layout(&self, width: i32, mut line: impl FnMut(Line<'a>)) -> i32 {
        let mut top = 4;
        let results = self.0.lines().any(|s| s.starts_with("D\t"));
        let mut inline = inline::Paragraph::new(width);
        for (i, record) in self.0.lines().enumerate() {
            let Some((kind, value)) = record.split_once('\t') else {
                continue;
            };
            if !matches!(kind, "I" | "A") {
                inline.finish(&mut top);
            }
            if !results && matches!(kind, "P" | "I" | "L" | "A") {
                let (s, target) = if matches!(kind, "L" | "A") {
                    let Some((url, title)) = destination(record) else {
                        continue;
                    };
                    (title, valid_link(url).then_some(i))
                } else {
                    (value, None)
                };
                inline.add(&mut top, s, target, &mut line);
                continue;
            }
            let (s, font, link, h, space) = match kind {
                "H" => {
                    if i != 0 {
                        top += 13;
                    }
                    (
                        value,
                        if i == 0 { Font::Large } else { Font::Heading },
                        None,
                        30,
                        9,
                    )
                }
                "P" => (value, Font::Text, None, 23, if results { 19 } else { 9 }),
                "D" => (value, Font::Small, None, 20, 3),
                "L" => {
                    let Some((_, label)) = value.split_once('\t') else {
                        continue;
                    };
                    if results {
                        (label, Font::Medium, Some(i), 24, 0)
                    } else {
                        (label, Font::Text, Some(i), 24, 6)
                    }
                }
                _ => continue,
            };
            for part in Lines::new(s, width - 8, font) {
                line(Line {
                    top,
                    left: 0,
                    text: part.text,
                    font,
                    target: link,
                    height: h,
                });
                top += h;
            }
            top += space;
        }
        inline.finish(&mut top);
        top + 12
    }
}
