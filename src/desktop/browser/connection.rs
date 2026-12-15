use super::{text, Browser, Text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Access {
    #[default]
    Unavailable,
    Ready,
    Connecting,
    Online,
    Offline,
}

impl Browser {
    pub fn online(&self) -> bool {
        self.access == Access::Online
    }

    pub fn status(&self) -> &str {
        match self.access {
            Access::Unavailable | Access::Offline => "Offline",
            Access::Ready => "Ready",
            Access::Connecting => "Connecting…",
            Access::Online => self.link.as_str(),
        }
    }

    pub fn connection(&self) -> Text<96> {
        let state = match self.access {
            Access::Unavailable => return Text::from_str_lossy("Offline"),
            Access::Ready => "Connects on first visit",
            Access::Connecting => "Connecting…",
            Access::Online => "Web access is on",
            Access::Offline => "Working offline",
        };
        if self.native {
            text!(96, "Ethernet    ·    {}", state)
        } else {
            text!(96, "Host {}    ·    {}", self.link.as_str(), state)
        }
    }

    pub(super) fn begin_visit(&mut self, url: &str) -> bool {
        self.request = Some(match self.access {
            Access::Unavailable => {
                self.warn("This computer has no supported network connection.");
                return false;
            }
            Access::Offline => {
                self.warn("Choose Go online to resume browsing.");
                return false;
            }
            Access::Ready => {
                self.access = Access::Connecting;
                Text::from_str_lossy("ON")
            }
            Access::Online => text!(512, "GET {}", url),
            Access::Connecting => return false,
        });
        self.waiting = true;
        true
    }

    pub(super) fn link_status(&mut self, message: &str) {
        let Some((enabled, medium)) = message.split_once('\t') else {
            self.warn("The connection status was invalid.");
            return;
        };
        let (kind, quality) = medium.split_once('\t').unwrap_or((medium, ""));
        self.native = kind == "native";
        let name = match kind {
            "wifi" => "Wi-Fi",
            "ethernet" | "native" => "Ethernet",
            "mobile" => "Mobile",
            "tunnel" => "Tunnel",
            _ => "connection",
        };
        self.link = match (kind, quality.parse::<u8>()) {
            ("wifi", Ok(n @ 0..=100)) => text!(40, "Wi-Fi  {}%", n),
            _ => Text::from_str_lossy(name),
        };
        if self.access == Access::Offline {
            if enabled == "1" {
                self.request = Some(Text::from_str_lossy("OFF"));
                self.waiting = true;
            }
            return;
        }
        let resume = self.access == Access::Connecting;
        self.access = if enabled == "1" {
            Access::Online
        } else {
            Access::Ready
        };
        if resume {
            if !self.online() {
                self.warn("Couldn’t connect to the network. Try again.");
                return;
            }
            if self.location.as_str().starts_with("https://") {
                self.request = Some(text!(512, "GET {}", self.location.as_str()));
                self.waiting = true;
            }
        }
        self.warning.clear();
    }

    pub(super) fn toggle_access(&mut self) {
        match self.access {
            Access::Unavailable => (),
            Access::Offline => {
                self.access = Access::Ready;
                self.waiting = true;
                self.request = Some(Text::from_str_lossy("ON"));
            }
            _ => {
                self.disconnect();
                self.access = Access::Offline;
            }
        }
    }

    pub(in crate::desktop) fn disconnect(&mut self) {
        let disable = self.online() || self.access != Access::Unavailable && self.waiting;
        self.fresh_start();
        if disable {
            if self.access != Access::Offline {
                self.access = Access::Ready;
            }
            self.waiting = true;
            self.request = Some(Text::from_str_lossy("OFF"));
        }
    }

    pub(in crate::desktop) fn fresh_start(&mut self) {
        let next = self.interactive.revision.wrapping_add(1);
        *self = Self {
            access: self.access,
            native: self.native,
            link: self.link,
            ..Self::default()
        };
        self.interactive.revision = next;
    }
}

#[cfg(test)]
mod tests {
    use super::super::{PageSource, Web, HOME};
    use super::*;
    use crate::{input::Key, ui::Rect};
    const AREA: Rect = Rect::new(0, 0, 800, 550);
    const DEST: &str = "https://example.org/articles";

    #[test]
    fn opening_the_first_site_connects_once_without_sending_typing() {
        for medium in ["native", "ethernet"] {
            let mut reader = Browser::default();
            reader.response(&std::format!("STATUS\t0\t{medium}"));
            reader.navigate("lumen://convert", true);
            reader.navigate(HOME, true);
            assert!(reader.request.is_none());
            reader.navigate(DEST, true);
            assert_eq!(reader.access, Access::Connecting);
            assert_eq!(reader.request.take().unwrap().as_str(), "ON");
            assert!(reader.loading());
            reader.response(&std::format!("STATUS\t1\t{medium}"));
            assert_eq!(
                reader.request.take().unwrap().as_str(),
                std::format!("GET {DEST}")
            );
            assert!(reader.loading());
            reader.response("ERROR\tUnavailable");
            reader.navigate(DEST, true);
            assert_eq!(
                reader.request.take().unwrap().as_str(),
                std::format!("GET {DEST}")
            );
        }
    }

    #[test]
    fn canceled_or_failed_connection_does_not_send_the_original_address() {
        let mut reader = Browser::default();
        reader.response("STATUS\t0\tnative");
        reader.navigate(DEST, true);
        reader.request.take();
        reader.key(Key::Escape, AREA);
        reader.response("STATUS\t1\tnative");
        assert!(reader.request.is_none());
        assert!(!reader.loading());
        reader.response("STATUS\t0\tnative");
        reader.navigate(DEST, true);
        reader.request.take();
        reader.response("STATUS\t0\tnative");
        assert!(reader.request.is_none());
        assert!(!reader.waiting && !reader.warning.is_empty());
    }

    #[test]
    fn explicit_offline_mode_blocks_new_requests_until_resumed() {
        let mut reader = Browser::default();
        reader.response("STATUS\t0\tnative");
        reader.act(Web::Toggle, AREA);
        assert!(reader.request.is_none());
        reader.navigate(DEST, true);
        assert!(!reader.warning.is_empty() && reader.request.is_none());
        reader.disconnect();
        assert_eq!(reader.access, Access::Offline);
        reader.response("STATUS\t1\tnative");
        assert_eq!(reader.request.take().unwrap().as_str(), "OFF");
        assert!(!reader.online());
        reader.response("STATUS\t0\tnative");
        reader.act(Web::Toggle, AREA);
        assert_eq!(reader.request.take().unwrap().as_str(), "ON");
        reader.response("STATUS\t1\tnative");
        assert!(reader.request.is_none());
        reader.navigate(DEST, true);
        assert!(reader.request.unwrap().as_str().starts_with("GET "));
    }

    #[test]
    fn eligible_web_documents_start_active_and_policy_restrictions_still_win() {
        let mut reader = Browser::default();
        reader.response("STATUS\t1\tnative");
        reader.interactive.remote(false, true, true);
        assert_eq!(
            reader.interactive.source,
            Some(PageSource::Remote { scripts: true })
        );
        assert_eq!(reader.interactive.external, Some(true));
        reader.act(Web::Scripts, AREA);
        reader.act(Web::Extras, AREA);
        assert_eq!(
            reader.interactive.source,
            Some(PageSource::Remote { scripts: false })
        );
        assert_eq!(reader.interactive.external, Some(false));
        reader.interactive.remote(true, false, false);
        reader.act(Web::Scripts, AREA);
        reader.act(Web::Extras, AREA);
        assert_eq!(
            reader.interactive.source,
            Some(PageSource::Passive { images: false })
        );
        assert_eq!(reader.interactive.external, None);
        reader.interactive.remote(true, true, true);
        assert_eq!(
            reader.interactive.source,
            Some(PageSource::Passive { images: true })
        );
        assert_eq!(reader.interactive.external, Some(true));
    }
}
