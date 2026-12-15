#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod address;
mod assets;
pub use assets::{AssetPolicy, Page};
mod document;
mod ethernet;
mod http;
mod policy;
mod privacy;
pub use privacy::{BlockReport, BLOCKED as TRACKER_BLOCKED};
mod resource;
mod stack;
mod tls;

pub use ethernet::{Hardware, MTU};
pub use linked_list_allocator::{Heap, LockedHeap};
pub use policy::Protection;

use address::Url;
pub const MAX_REQUEST: usize = address::STYLE_URL + 4;
use alloc::{boxed::Box, format, string::String, vec::Vec};
use http::Response;
use resource::Kind;
use smoltcp::{socket::tcp, time::Instant};
use stack::{Connection, Stack};
use tls::{Exchange, Progress};

pub fn reader_copy(address: &str, html: &str) -> Option<String> {
    if html.len() > http::DOCUMENT_LIMIT || html.is_empty() {
        return None;
    }
    let url = Url::parse(address)?;
    let prefix = &html[..html.floor_char_boundary(http::BODY_LIMIT)];
    Some(document::render(&url, prefix.as_bytes(), true))
}

type Result<T> = core::result::Result<T, &'static str>;
const MAX_TIME: u64 = 25_000;
const IDLE_TIMEOUT: u64 = 6_000;
const OFF: &str = "STATUS\t0\tnative";
const ON: &str = "STATUS\t1\tnative";

enum Phase {
    Resolving,
    Connecting,
    Reading(Box<Exchange>),
}

struct Visit {
    kind: Kind,
    url: Url,
    started: u64,
    time: u64,
    port_bits: u64,
    redirects: u8,
    after_refresh: bool,
    retried: bool,
    phase: Phase,
    origin: Option<String>,
}

impl Visit {
    fn source_port(&self) -> u16 {
        49152 + ((self.port_bits >> (u32::from(self.redirects) * 16)) as u16 & 0x3fff)
    }

    fn reconnect(&mut self, stack: &mut Stack) -> Result<()> {
        if self.retried {
            return Err(tls::CLOSED);
        }
        let previous = stack
            .socket()
            .local_endpoint()
            .map_or_else(|| self.source_port(), |ep| ep.port);
        let mut random = [0; 8];
        getrandom::fill(&mut random).map_err(|_| "Hardware randomness is unavailable.")?;
        self.port_bits = u64::from_le_bytes(random);
        if self.source_port() == previous {
            self.port_bits ^= 1 << (u32::from(self.redirects) * 16);
        }
        self.retried = true;
        self.phase = Phase::Resolving;
        stack.cancel();
        Ok(())
    }

    fn redirect(&mut self, mut url: Url) -> Result<()> {
        if self.origin.is_some() {
            return Err("External asset redirects are disabled.");
        }
        if self.redirects >= 3 {
            return Err("Too many redirects.");
        }
        if (self.after_refresh && self.url.host != url.host) || !self.kind.allows(&self.url, &url) {
            return Err("Cross-site resource redirect denied.");
        }
        privacy::guard(&mut url, self.kind)?;
        if self.url == url {
            return Err("The page redirects to itself.");
        }
        self.redirects += 1;
        self.url = url;
        self.phase = Phase::Resolving;
        Ok(())
    }

    fn follow_refresh(&mut self, next: Url) -> Result<()> {
        self.after_refresh = true;
        self.redirect(next)
    }

    fn poll(
        &mut self,
        stack: &mut Stack,
        ms: u64,
        assets: &mut AssetPolicy,
        payload: &mut Vec<u8>,
    ) -> Result<Option<String>> {
        let elapsed = ms.saturating_sub(self.started);
        if elapsed >= MAX_TIME {
            return Err("The connection timed out.");
        }
        if matches!(self.phase, Phase::Connecting)
            && stack.socket().state() == tcp::State::Established
        {
            let time = self.time.saturating_add(elapsed / 1000);
            self.phase = Phase::Reading(Box::new(Exchange::new(&self.url, time)?));
        }
        match &mut self.phase {
            Phase::Resolving => {
                if stack.connect(&self.url.host, self.source_port(), ms)? {
                    self.phase = Phase::Connecting;
                }
            }
            Phase::Connecting => match stack.socket().state() {
                tcp::State::SynSent | tcp::State::SynReceived => (),
                _ => return Err("The site refused the connection."),
            },
            Phase::Reading(exchange) => {
                match exchange.poll(&self.url, stack.socket(), self.origin.as_deref(), self.kind)? {
                    Progress::Pending => (),
                    Progress::NoReply => self.reconnect(stack)?,
                    Progress::Received(Response::Next(url)) => {
                        self.redirect(url)?;
                        stack.cancel();
                    }
                    Progress::Received(Response::Packed(data, mime)) => {
                        let header = match (self.kind, mime) {
                            (Kind::Style, http::Media::Css) => "SHEET\t1",
                            (Kind::Script, http::Media::Script) => "SCRIPT\t1",
                            _ => return Err("Unexpected packed resource."),
                        };
                        *payload = data;
                        return Ok(Some(header.into()));
                    }
                    Progress::Received(Response::Text(data, mime)) => {
                        if self.kind == Kind::Document
                            && matches!(mime, http::Media::Html | http::Media::Protected(_))
                        {
                            if let Some(next) = document::immediate(&self.url, &data) {
                                self.follow_refresh(next)?;
                                stack.cancel();
                                return Ok(None);
                            }
                            *assets = if mime == http::Media::Html {
                                AssetPolicy::unprotected()
                            } else {
                                exchange.sources()
                            };
                            if let Ok(html) = core::str::from_utf8(&data) {
                                assets.bind(&self.url.host, html);
                            }
                        }
                        return match self.kind.render(&self.url, data, mime, payload) {
                            Ok(packet) => Ok(Some(packet)),
                            Err(reason) if self.kind != Kind::Document => {
                                Ok(Some(format!("ERROR\t{reason}")))
                            }
                            Err(reason) => Err(reason),
                        };
                    }
                }
            }
        }
        Ok(None)
    }
}

struct Idle {
    host: String,
    since: u64,
    channel: Box<Exchange>,
}

fn clean(socket: &mut tcp::Socket<'_>) -> bool {
    socket.state() == tcp::State::Established && !socket.can_recv()
}

impl Idle {
    fn available(&self, stack: &mut Stack, ms: u64) -> bool {
        ms.saturating_sub(self.since) < IDLE_TIMEOUT && clean(stack.socket())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FreshImage {
    pub until_ms: u64,
    pub age_secs: u32,
}

pub struct Packet<'a> {
    pub text: &'a str,
    pub assets: Option<&'a AssetPolicy>,
    pub payload: &'a [u8],
    pub image: Option<FreshImage>,
}
impl<'a> Packet<'a> {
    pub fn plain(text: &'a str) -> Self {
        Self {
            text,
            assets: None,
            payload: &[],
            image: None,
        }
    }
}

enum Target<'a> {
    Document(&'a mut dyn Hardware),
    Asset(Kind, Option<String>),
}

pub struct Client {
    report: BlockReport,
    fresh: Option<FreshImage>,
    assets: AssetPolicy,
    payload: Vec<u8>,
    mac: [u8; 6],
    connection: Connection,
    visit: Option<Visit>,
    idle: Option<Idle>,
    reused: bool,
    reply: String,
    ready: bool,
}

fn now(ms: u64) -> Instant {
    Instant::from_millis(ms.min(i64::MAX as u64 / 1000) as i64)
}

impl Client {
    pub fn new(mac: [u8; 6]) -> Option<Self> {
        if mac[0] & 1 != 0 || mac == [0; 6] {
            return None;
        }
        Some(Self {
            assets: AssetPolicy::default(),
            fresh: None,
            report: BlockReport::default(),
            payload: Vec::new(),
            mac,
            connection: Connection::Off,
            visit: None,
            idle: None,
            reused: false,
            reply: String::new(),
            ready: false,
        })
    }

    fn status(&self) -> &'static str {
        if matches!(self.connection, Connection::Off) {
            OFF
        } else {
            ON
        }
    }

    pub fn cancel(&mut self) {
        if let Some(stack) = self.connection.active() {
            stack.cancel();
            stack.forget_names();
        }
        self.visit = None;
        self.assets = AssetPolicy::default();
        self.idle = None;
        self.reply = String::new();
        self.payload = Vec::new();
        self.ready = false;
    }

    pub fn blocked(&self) -> u16 {
        self.report.total()
    }

    pub fn tracker_report(&self) -> &BlockReport {
        &self.report
    }

    pub fn resource(
        &mut self,
        page: Page<'_>,
        message: &str,
        ms: u64,
        utc: Option<u64>,
        random: Option<u64>,
    ) -> bool {
        if self.ready || self.visit.is_some() {
            return false;
        }
        if let Some((kind, url)) = Kind::resource(page.address, message, page.scripts) {
            self.begin(Target::Asset(kind, None), url, ms, utc, random)
                .is_ok()
        } else if let Some((kind, url, origin)) = page.external_request(message) {
            self.begin(Target::Asset(kind, Some(origin)), url, ms, utc, random)
                .is_ok()
        } else {
            false
        }
    }

    pub fn needs_transfer(&self) -> bool {
        self.visit.is_some()
    }

    pub fn idle(&self) -> bool {
        !self.needs_transfer()
            && self.idle.is_none()
            && self.reply.is_empty()
            && self.payload.is_empty()
            && !self.ready
    }

    pub fn cached_lookups(&self) -> u16 {
        self.connection.cached_lookups()
    }

    pub fn reused_connection(&self) -> bool {
        self.reused
    }

    fn begin(
        &mut self,
        target: Target<'_>,
        mut url: Url,
        ms: u64,
        utc: Option<u64>,
        random: Option<u64>,
    ) -> Result<()> {
        if matches!(self.connection, Connection::Off) {
            return Err("Turn on web access first.");
        }
        let kind = match &target {
            Target::Document(_) => Kind::Document,
            Target::Asset(kind, _) => *kind,
        };
        self.report.guard(&mut url, kind)?;
        let time = utc
            .filter(|t| *t >= 1_704_067_200)
            .ok_or("Check the hardware clock.")?;
        let port_bits = random.ok_or("Hardware randomness is unavailable.")?;
        let origin = match target {
            Target::Document(nic) => {
                self.connection.open(self.mac, now(ms), nic);
                None
            }
            Target::Asset(_, origin) => origin,
        };
        let stack = self.connection.active().ok_or("Open a page first.")?;
        let candidate = self.idle.take().filter(|idle| {
            kind != Kind::Document && idle.host == url.host && idle.available(stack, ms)
        });
        self.reused = candidate.is_some();
        let phase = match candidate {
            Some(idle) => Phase::Reading(idle.channel),
            None => {
                stack.cancel();
                Phase::Resolving
            }
        };
        self.visit = Some(Visit {
            kind,
            url,
            started: ms,
            time,
            port_bits,
            redirects: 0,
            after_refresh: false,
            retried: false,
            origin,
            phase,
        });
        Ok(())
    }

    pub fn request(
        &mut self,
        message: &str,
        ms: u64,
        utc: Option<u64>,
        random: Option<u64>,
        nic: &mut dyn Hardware,
    ) {
        self.reply = String::new();
        self.payload = Vec::new();
        self.ready = false;
        if let Err(message) = self.start(message, ms, utc, random, nic) {
            self.reply = format!("ERROR\t{message}");
            self.ready = true;
        }
    }

    fn start(
        &mut self,
        message: &str,
        ms: u64,
        utc: Option<u64>,
        random: Option<u64>,
        nic: &mut dyn Hardware,
    ) -> Result<()> {
        match message {
            "HELLO" => (),
            "OFF" => {
                self.report = BlockReport::default();
                self.visit = None;
                self.idle = None;
                self.connection = Connection::Off;
            }
            "ON" if matches!(self.connection, Connection::Off) => {
                let seed = random.ok_or("Hardware randomness is unavailable.")?;
                self.connection = Connection::Ready(seed);
            }
            "ON" => (),
            _ => {
                self.cancel();
                self.report = BlockReport::default();
                let url = message
                    .strip_prefix("GET ")
                    .and_then(Url::parse)
                    .ok_or("Use a public HTTPS address.")?;
                return self.begin(Target::Document(nic), url, ms, utc, random);
            }
        }
        self.reply.push_str(self.status());
        self.ready = true;
        Ok(())
    }

    pub fn packet(&mut self, ms: u64, nic: &mut dyn Hardware) -> Option<Packet<'_>> {
        self.poll(ms, nic)?;
        Some(Packet {
            text: &self.reply,
            assets: Some(&self.assets),
            payload: &self.payload,
            image: self.fresh,
        })
    }

    pub fn poll(&mut self, ms: u64, nic: &mut dyn Hardware) -> Option<&str> {
        self.fresh = None;
        if self.ready {
            self.ready = false;
            return Some(&self.reply);
        }
        if !self.reply.is_empty() {
            self.reply = String::new();
            self.payload = Vec::new();
        }
        let stack = self.connection.active()?;
        let link = stack.poll(now(ms), nic);
        if self
            .idle
            .as_ref()
            .is_some_and(|s| link.is_err() || !s.available(stack, ms))
        {
            self.idle = None;
            stack.cancel();
        }
        let visit = self.visit.as_mut()?;
        let response =
            link.and_then(|_| visit.poll(stack, ms, &mut self.assets, &mut self.payload));
        let (reply, complete) = match response {
            Ok(Some(page)) => (page, true),
            Ok(None) => {
                stack.flush(now(ms), nic);
                return None;
            }
            Err(reason) => {
                if reason == privacy::BLOCKED {
                    self.report
                        .indirect(matches!(visit.phase, Phase::Reading(_)));
                }
                (format!("ERROR\t{reason}"), false)
            }
        };
        self.reply = reply;
        let finished = self.visit.take()?;
        if complete && finished.redirects == 0 && self.reply.starts_with("BINARY\t") {
            if let Phase::Reading(channel) = &finished.phase {
                self.fresh = channel
                    .fresh_image(finished.time, ms.saturating_sub(finished.started))
                    .map(|(seconds, age_secs)| FreshImage {
                        until_ms: ms.saturating_add(u64::from(seconds) * 1000),
                        age_secs,
                    });
            }
        }
        if complete
            && clean(stack.socket())
            && (finished.kind != Kind::Document
                || matches!(self.reply.split_once('\t'), Some(("HTML" | "PROTECTED", _))))
        {
            if let Phase::Reading(mut channel) = finished.phase {
                if channel.prepare_next() {
                    self.idle = Some(Idle {
                        channel,
                        host: finished.url.host,
                        since: ms,
                    });
                }
            }
        }
        if self.idle.is_none() {
            stack.cancel();
        }
        Some(&self.reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Nic(usize);
    impl Hardware for Nic {
        fn receive_frame(&mut self, _: &mut [u8; MTU]) -> Option<usize> {
            None
        }

        fn send_frame(&mut self, _: &[u8]) -> bool {
            self.0 += 1;
            true
        }
    }

    #[test]
    fn reader_copy_is_bounded_and_inert() {
        let page = reader_copy(
            "https://example.org/news",
            "<h1>Title</h1><p>Hello</p><script>hidden</script><a href='/next'>Continue</a>",
        )
        .unwrap();
        assert!(page.contains("H\tTitle\nP\tHello\nL\thttps://example.org/next\tContinue"));
        assert!(!page.contains("hidden"));
        assert!(reader_copy("lumen://home", "<p>Wrong origin</p>").is_none());
        let near_limit = format!("<h1>Title</h1>{}é", " ".repeat(http::BODY_LIMIT - 15));
        assert!(reader_copy("https://example.org/", &near_limit)
            .unwrap()
            .contains("Title"));
        assert!(reader_copy(
            "https://example.org/",
            &"A".repeat(http::DOCUMENT_LIMIT + 1)
        )
        .is_none());
    }

    #[test]
    fn an_empty_connection_can_reopen_only_once_for_the_whole_visit() {
        let mut c = Client::new([2, 0, 1, 2, 3, 4]).unwrap();
        let mut nic = Nic::default();
        c.request("ON", 0, None, Some(123), &mut nic);
        assert_eq!(c.poll(0, &mut nic), Some(ON));
        assert!(c.poll(1, &mut nic).is_none());
        assert_eq!(nic.0, 0);
        let time = 1_800_000_000;
        c.request(
            "GET https://example.org/",
            10,
            Some(time),
            Some(9),
            &mut nic,
        );
        assert!(c.poll(10, &mut nic).is_none());
        let sent = nic.0;
        assert!(sent > 0);
        let v = c.visit.as_mut().unwrap();
        v.redirect(Url::parse("https://example.org/news").unwrap())
            .unwrap();
        let previous = v.source_port();
        v.phase = Phase::Reading(Box::new(Exchange::new(&v.url, time).unwrap()));
        assert!(c.poll(11, &mut nic).is_none());
        let v = c.visit.as_mut().unwrap();
        assert!(v.retried && matches!(v.phase, Phase::Resolving));
        assert_eq!(v.started, 10);
        assert_eq!(v.time, time);
        assert_eq!(v.url.full(), "https://example.org/news");
        assert_eq!(v.redirects, 1);
        assert_ne!(v.source_port(), previous);
        assert_eq!(nic.0, sent);
        v.redirect(Url::parse("https://example.org/more").unwrap())
            .unwrap();
        v.phase = Phase::Reading(Box::new(Exchange::new(&v.url, time).unwrap()));
        assert_eq!(
            c.poll(12, &mut nic).unwrap(),
            format!("ERROR\t{}", tls::CLOSED)
        );
        assert!(c.visit.is_none());
        assert_eq!(nic.0, sent);
    }

    #[test]
    fn reconnect_preserves_origin_policy_and_deadline() {
        let mut c = Client::new([2, 0, 1, 2, 3, 4]).unwrap();
        let mut nic = Nic::default();
        c.request("ON", 0, None, Some(123), &mut nic);
        assert_eq!(c.poll(0, &mut nic), Some(ON));
        c.request(
            "GET https://example.org/",
            1,
            Some(1_800_000_000),
            Some(9),
            &mut nic,
        );
        c.cancel();
        c.begin(
            Target::Asset(Kind::Style, Some("https://example.org".into())),
            Url::parse("https://static.example.org/main.css").unwrap(),
            5,
            Some(1_800_000_000),
            Some(78),
        )
        .unwrap();
        let v = c.visit.as_mut().unwrap();
        v.reconnect(c.connection.active().unwrap()).unwrap();
        assert_eq!(v.origin.as_deref(), Some("https://example.org"));
        assert_eq!(v.kind, Kind::Style);
        assert_eq!(v.url.full(), "https://static.example.org/main.css");
        assert!(v
            .redirect(Url::parse("https://static.example.org/other.css").unwrap())
            .is_err());
        assert_eq!(
            c.poll(MAX_TIME + 5, &mut nic),
            Some("ERROR\tThe connection timed out.")
        );
        assert!(c.visit.is_none());
    }

    #[test]
    fn denied_navigation_cancels_the_previous_request() {
        let mut c = Client::new([2, 0, 1, 2, 3, 4]).unwrap();
        let mut nic = Nic::default();
        c.request("ON", 0, None, Some(123), &mut nic);
        assert_eq!(c.poll(0, &mut nic), Some(ON));
        for next in ["GET https://ads.doubleclick.net/", "GET http://example.org"] {
            c.request(
                "GET https://example.org/",
                1,
                Some(1_800_000_000),
                Some(9),
                &mut nic,
            );
            assert!(c.visit.is_some());
            c.request(next, 3, Some(1_800_000_000), Some(9), &mut nic);
            assert!(c.poll(3, &mut nic).unwrap().starts_with("ERROR\t"));
            assert!(c.visit.is_none());
            assert!(c.poll(26_000, &mut nic).is_none());
        }
    }

    #[test]
    fn html_redirects_keep_tracker_checks_origin_and_the_shared_hop_limit() {
        let mut c = Client::new([2, 0, 1, 2, 3, 4]).unwrap();
        let mut nic = Nic::default();
        c.request("ON", 0, None, Some(123), &mut nic);
        assert_eq!(c.poll(0, &mut nic), Some(ON));
        let sent = nic.0;
        c.request(
            "GET https://example.org/",
            10,
            Some(1_800_000_000),
            Some(9),
            &mut nic,
        );
        let v = c.visit.as_mut().unwrap();
        let next = |path: &str| {
            let html = format!(r#"<meta http-equiv="refresh" content="0;url={path}">"#);
            document::immediate(
                &Url::parse("https://example.org/").unwrap(),
                html.as_bytes(),
            )
            .unwrap()
        };
        assert_eq!(
            v.follow_refresh(next("/cdn-cgi/rum")),
            Err(privacy::BLOCKED)
        );
        assert!(v.follow_refresh(next("/?fbclid=visit")).is_err());
        assert_eq!(v.redirects, 0);
        v.follow_refresh(next("/home?utm_source=ads&amp;q=42"))
            .unwrap();
        assert_eq!(v.url.path, "/home?q=42");
        assert!(v
            .redirect(Url::parse("https://alternate.org/").unwrap())
            .is_err());
        v.redirect(v.url.join("/home/").unwrap()).unwrap();
        v.follow_refresh(next("/landing")).unwrap();
        assert_eq!(v.redirect(next("/another")), Err("Too many redirects."));
        assert_eq!(v.url.path, "/landing");
        assert_eq!(nic.0, sent);
    }

    #[test]
    fn privacy_filter_runs_before_dns_and_preserves_a_safe_redirect_target() {
        let mut c = Client::new([2, 0, 1, 2, 3, 4]).unwrap();
        let mut nic = Nic::default();
        c.request("ON", 0, None, Some(123), &mut nic);
        assert_eq!(c.poll(0, &mut nic), Some(ON));
        let sent = nic.0;
        let open = |c: &mut Client, nic: &mut Nic, url: &str| {
            c.request(&format!("GET {url}"), 10, Some(1_800_000_000), Some(9), nic);
        };
        open(&mut c, &mut nic, "https://a.doubleclick.net/path");
        assert_eq!(
            c.poll(10, &mut nic),
            Some("ERROR\tTracking protection blocked this address.")
        );
        assert!(c.visit.is_none());
        assert_eq!(c.blocked(), 1);
        assert_eq!(nic.0, sent);
        open(
            &mut c,
            &mut nic,
            "https://example.org/a?utm_source=site&item=12",
        );
        let visit = c.visit.as_mut().unwrap();
        assert_eq!(visit.url.path, "/a?item=12");
        assert_eq!(
            visit.redirect(Url::parse("https://www.google-analytics.com/gather").unwrap()),
            Err(privacy::BLOCKED)
        );
        assert_eq!(visit.url.host, "example.org");
        assert_eq!(visit.redirects, 0);
        visit
            .redirect(Url::parse("https://example.net/post?fbclid=x").unwrap())
            .unwrap();
        assert_eq!(visit.url.path, "/post");
        assert_eq!(c.blocked(), 0);
        c.cancel();
        let host = AssetPolicy::compile("script-src https://www.googletagmanager.com");
        let page = Page {
            address: "https://example.org/",
            scripts: true,
            external: Some((
                &host,
                br#"<script src="https://www.googletagmanager.com/tag.js"></script>"#,
            )),
        };
        assert!(!c.resource(
            page,
            "XSCRIPT https://www.googletagmanager.com/tag.js",
            20,
            Some(1_800_000_000),
            Some(6)
        ));
        assert_eq!(c.blocked(), 1);
        assert!(c.visit.is_none());
        let local = Page {
            address: "https://example.org/",
            scripts: true,
            external: None,
        };
        assert!(!c.resource(
            local,
            "FETCH https://example.org/api/telemetry",
            30,
            Some(1_800_000_000),
            Some(8)
        ));
        assert_eq!(c.blocked(), 2);
        assert_eq!(
            c.tracker_report().rules().nth(1),
            Some(("Telemetry endpoint", 1))
        );
        assert_eq!(nic.0, sent);
        open(&mut c, &mut nic, "https://www.example.org/fresh");
        assert_eq!(c.blocked(), 0);
        assert_eq!(c.tracker_report().rules().next(), None);
        c.request("OFF", 34, None, None, &mut nic);
        assert_eq!(c.tracker_report().total(), 0);
    }

    #[test]
    fn permission_and_denied_destinations_do_not_start_the_network() {
        let mut c = Client::new([2, 0, 1, 2, 3, 4]).unwrap();
        let mut nic = Nic::default();
        c.request("ON", 0, None, Some(123), &mut nic);
        assert_eq!(c.poll(0, &mut nic), Some(ON));
        c.request("ON", 1, None, None, &mut nic);
        assert_eq!(c.poll(1, &mut nic), Some(ON));
        let page = Page {
            address: "https://example.org/",
            scripts: true,
            external: None,
        };
        assert!(!c.resource(
            page,
            "SCRIPT https://example.org/app.js",
            2,
            Some(1_800_000_000),
            Some(5)
        ));
        for (request, time, random) in [
            (
                "GET https://stats.doubleclick.net/img",
                Some(1_800_000_000),
                Some(2),
            ),
            (
                "GET https://example.org/pixel.gif",
                Some(1_800_000_000),
                Some(3),
            ),
            ("GET https://127.0.0.1/", Some(1_800_000_000), Some(4)),
            ("GET https://example.org/", None, Some(5)),
            ("GET https://example.org/", Some(1_800_000_000), None),
        ] {
            c.request(request, 3, time, random, &mut nic);
            assert!(c.poll(3, &mut nic).unwrap().starts_with("ERROR\t"));
            assert!(c.poll(50_000, &mut nic).is_none());
            assert!(!c.needs_transfer());
            assert!(matches!(c.connection, Connection::Ready(123)));
            assert_eq!(nic.0, 0);
        }
        c.request("OFF", 51_000, None, None, &mut nic);
        assert_eq!(c.poll(51_000, &mut nic), Some(OFF));
        assert!(matches!(c.connection, Connection::Off));
        assert_eq!(nic.0, 0);
    }

    #[test]
    fn opt_in_silence_timeout_and_disable() {
        let mut c = Client::new([2, 0, 1, 2, 3, 4]).unwrap();
        let mut nic = Nic::default();
        c.request("HELLO", 0, None, None, &mut nic);
        assert_eq!(c.poll(0, &mut nic), Some(OFF));
        c.request("GET https://www.iana.org/", 0, None, None, &mut nic);
        assert!(c.poll(1, &mut nic).unwrap().starts_with("ERROR"));
        assert_eq!(nic.0, 0);
        c.request("ON", 2, None, Some(123), &mut nic);
        assert_eq!(c.poll(2, &mut nic), Some(ON));
        assert!(c.poll(10, &mut nic).is_none());
        assert_eq!(nic.0, 0);
        c.request(
            "GET https://www.iana.org/",
            100,
            Some(1_800_000_000),
            Some(123),
            &mut nic,
        );
        assert!(c.needs_transfer());
        assert!(c.poll(101, &mut nic).is_none());
        assert!(nic.0 > 0);
        assert!(c.poll(25_101, &mut nic).unwrap().contains("timed out"));
        c.request("OFF", 26_000, None, None, &mut nic);
        assert_eq!(c.poll(26_000, &mut nic), Some(OFF));
        let sent = nic.0;
        assert!(c.poll(80_000, &mut nic).is_none());
        assert_eq!(nic.0, sent);
        assert!(Client::new([255; 6]).is_none());
    }
}
