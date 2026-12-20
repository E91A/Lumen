mod heap;
mod inbox;
#[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
mod metrics;
mod network;
mod source;
mod surface;
mod worker;

use crate::{
    arch::{paging::KernelMap, timer},
    hal::{arena::Arena, network::Network},
    log,
};
use inbox::Inbox;
use lumen::{
    compat::pe,
    desktop::{Desktop, PageInput, PageSource, Viewport},
    text,
};
use lumen_internet::{RequestClass, ResourceBudget, TRANSFERS};
use lumen_page_wire::Frame;
use worker::{Trap, Worker};

const HOME: &str = include_str!("../../../assets/pages/home.html");
const CONVERT: &str = include_str!("../../../assets/pages/convert.html");

#[derive(Debug)]
enum Failure {
    Memory,
    Random,
    Expired,
    Image(pe::Error),
    Protocol,
    Engine(u64),
    Fault(u64),
}

impl Failure {
    fn message(&self) -> &'static str {
        match self {
            Self::Memory => "Not enough memory for this page. Close an app and try again.",
            Self::Random => "The browser needs hardware randomness.",
            Self::Expired => "A script stopped responding. The page has been closed.",
            Self::Image(reason) => {
                log!("WEB image={}", reason);
                "The browser engine could not start."
            }
            Self::Engine(reason) => {
                log!("WEB engine stopped code={}", reason);
                "The page could not be displayed within this browser’s limits."
            }
            Self::Protocol => "The page sent an invalid display or service request.",
            Self::Fault(vector) => {
                log!("WEB renderer fault={}", vector);
                "The page stopped unexpectedly. Other applications can continue."
            }
        }
    }
}

pub(super) struct BrowserService {
    worker: Worker,
    view: Option<Viewport>,
    inbox: Inbox,
    source: source::Source,
    timer: Option<u64>,
    surface: surface::Surface,
    tickets: [Option<(u32, RequestClass)>; TRANSFERS],
    budget: ResourceBudget,
    navigating: bool,
    activation: bool,
}

impl BrowserService {
    pub fn new() -> Self {
        Self {
            worker: Worker::new(),
            view: None,
            inbox: Inbox::default(),
            source: source::Source::default(),
            timer: None,
            surface: surface::Surface::default(),
            tickets: [None; TRANSFERS],
            budget: ResourceBudget::default(),
            navigating: false,
            activation: false,
        }
    }

    pub fn backing_kib(&self) -> usize {
        let frame = self.surface.capacity();
        (self.worker.backing_bytes() + frame + self.inbox.capacity() + self.source.capacity())
            / 1024
    }

    pub fn ready(&self) -> bool {
        self.worker.ready()
    }

    pub fn display(&self) -> Option<Frame<'_>> {
        self.surface.frame()
    }

    pub fn close(&mut self, arena: &mut Arena) {
        let existed = self.view.take().is_some();
        self.worker.stop(arena);
        self.inbox.clear(arena);
        self.source.clear(arena);
        self.surface.clear(arena);
        self.timer = None;
        self.tickets.fill(None);
        self.budget = ResourceBudget::default();
        self.activation = false;
        if existed {
            log!("WEB closed pool_kib={}", arena.allocated() / 1024);
        }
    }

    pub fn open_local(
        &mut self,
        desktop: &mut Desktop,
        link: &mut Option<Network>,
        arena: &mut Arena,
        source: &str,
    ) {
        if let Some(net) = link.as_mut() {
            net.cancel();
        }
        self.navigating = false;
        self.close(arena);
        desktop.web_file();
        if let Err(failure) = self.source.freeze(
            arena,
            "lumen://file",
            source::Document {
                html: source,
                policy: None,
                assets: None,
            },
        ) {
            desktop.web_failure(failure.message());
        }
    }

    fn start(
        &mut self,
        view: Viewport,
        url: &str,
        body: Option<source::Document<'_>>,
        arena: &mut Arena,
        kernel: &KernelMap,
    ) -> Result<(), Failure> {
        let snapshot = if body.is_none()
            && matches!(
                view.source,
                PageSource::File { .. } | PageSource::Remote { .. } | PageSource::Passive { .. }
            ) {
            core::mem::take(&mut self.source)
        } else {
            source::Source::default()
        };
        self.close(arena);
        self.source = snapshot;
        self.view = Some(view);
        if let Some(doc) = body {
            self.source.freeze(arena, url, doc)?;
        }
        self.source.begin(view, url)?;

        self.worker
            .load(arena, kernel, view, self.source.capacity())?;
        log!(
            "WEB start isolated=true pool_kib={}",
            arena.allocated() / 1024
        );
        Ok(())
    }

    fn wake(
        &mut self,
        desktop: &mut Desktop,
        view: Viewport,
        arena: &mut Arena,
    ) -> Result<(), Failure> {
        if self.source.pending() {
            self.source.deliver(view, &mut self.worker, arena)?;
        } else if let Some(message) = self.inbox.next(view.visible && desktop.web_input_pending()) {
            if self.worker.deliver(message)? {
                self.inbox.clear(arena);
            }
        } else if self.view.is_some_and(|v| {
            v.width != view.width || v.height != view.height || v.dark != view.dark
        }) {
            self.view = Some(view);
            let line = text!(
                64,
                "RESIZE\t{}\t{}\t{}",
                view.width,
                view.height,
                u8::from(view.dark)
            );
            self.worker.deliver(line.as_str().as_bytes())?;
        } else if let Some(scroll) = desktop.web_scroll() {
            self.worker.deliver(scroll.as_str().as_bytes())?;
        } else if let Some(event) = desktop.web_input(self.display()) {
            self.activation = view.visible
                && matches!(
                    event,
                    PageInput::Key(lumen::input::Stroke {
                        key: lumen::input::Key::Enter,
                        ..
                    }) | PageInput::Click(..)
                );
            self.worker
                .deliver(inbox::encode(event).as_str().as_bytes())?;
            let search = view.visible
                && matches!(
                    event,
                    PageInput::Key(lumen::input::Stroke {
                        key: lumen::input::Key::Char('/'),
                        ctrl: false,
                        alt: false,
                        ..
                    })
                )
                && self.display().is_some_and(|frame| !frame.editing);
            if self.activation || search {
                self.budget.activate();
            }
        } else if view.visible && self.timer.is_some_and(|tick| timer::ticks() >= tick) {
            self.timer = None;
            self.worker.deliver(b"TIMER")?;
        }
        Ok(())
    }

    fn pump(
        &mut self,
        desktop: &mut Desktop,
        view: Viewport,
        arena: &mut Arena,
        kernel: &KernelMap,
        link: &mut Option<Network>,
    ) -> Result<(), Failure> {
        if self.view.is_none_or(|v| v.revision != view.revision) {
            self.start(view, desktop.web_address(), None, arena, kernel)?;
        }
        let start = timer::ticks();
        for _ in 0..32 {
            if self.worker.waiting() {
                self.wake(desktop, view, arena)?;
            }
            if !self.ready() {
                break;
            }
            match self.worker.run(kernel, arena)? {
                Trap::Yield => break,
                Trap::Receive => self.activation = false,
                Trap::Present(address, length) => {
                    self.activation = false;
                    self.worker
                        .with_frame(address, length, arena, |bytes, arena| {
                            self.surface
                                .present(bytes, arena, desktop, self.worker.backing_bytes())
                        })?;
                    self.worker.reply(1);
                }
                Trap::Clock => self.worker.reply(timer::ticks() * 1000 / timer::HZ),
                Trap::Wake(ms) => {
                    self.timer = (ms != 0).then(|| {
                        timer::ticks() + (ms.clamp(33, 3600000) * timer::HZ).div_ceil(1000)
                    });
                    self.worker.reply(0);
                }
                Trap::Request(addr, len, ticket) => {
                    let mut request = [0u8; lumen_internet::MAX_REQUEST];
                    let bytes = request.get_mut(..len).ok_or(Failure::Protocol)?;
                    self.worker.read_into(addr, bytes)?;
                    let message = core::str::from_utf8(bytes).map_err(|_| Failure::Protocol)?;
                    if ticket == 0 && message.starts_with("SCROLL ") {
                        let handled = view.visible && desktop.web_scroll_to(&message[7..]);
                        self.worker.reply(u64::from(handled));
                        continue;
                    }
                    if ticket == 0 && message.starts_with("REPORT ") {
                        if cfg!(any(feature = "trace-apps", feature = "diagnostics")) {
                            network::diagnostic(message);
                        }
                        self.worker.reply(1);
                        continue;
                    }

                    if ticket == 0 && core::mem::take(&mut self.activation) {
                        let handled = match view.source {
                            PageSource::Home => message
                                .strip_prefix("QUERY ")
                                .is_some_and(|q| desktop.web_home_submit(q)),
                            PageSource::Remote { scripts: true }
                                if view.visible && message == "RELOAD" =>
                            {
                                desktop.web_reload()
                            }
                            PageSource::Remote { scripts: true }
                                if view.visible && message.starts_with("LANG ") =>
                            {
                                lumen_internet::LanguageChoice::parse(
                                    desktop.web_address(),
                                    &message[5..],
                                )
                                .is_some_and(|choice| desktop.web_offer_language(choice.fields()))
                            }
                            PageSource::Remote { .. } if self.source.policy.is_none() => message
                                .strip_prefix("FORM ")
                                .is_some_and(|s| desktop.web_site_submit(s)),
                            _ => false,
                        };
                        self.worker.reply(u64::from(handled));
                        if handled {
                            break;
                        }
                        continue;
                    }
                    let accepted = if let (
                        Some(net),
                        PageSource::Remote { .. } | PageSource::Passive { .. },
                    ) = (link.as_mut(), view.source)
                    {
                        let scripts = matches!(view.source, PageSource::Remote { scripts: true });
                        let Some(class) = self.budget.attempt(message, scripts) else {
                            self.worker.reply(0);
                            continue;
                        };
                        let permitted = match message.split_once(' ').map(|p| p.0) {
                            Some("XCSS" | "XIMAGE") => view.external,
                            Some("XCATALOG") => {
                                view.external
                                    && self
                                        .source
                                        .policy
                                        .is_some_and(|policy| policy.permits(message, scripts))
                            }
                            Some("XSCRIPT" | "XMODULE" | "XTHUMB") => {
                                view.external && scripts && self.source.policy.is_some()
                            }
                            _ => self
                                .source
                                .policy
                                .is_none_or(|policy| policy.permits(message, scripts)),
                        };
                        let parallel = class.parallel();
                        let available = ticket != 0
                            && self.tickets.iter().flatten().all(|&(other, active)| {
                                ticket != other && parallel && class == active
                            });
                        let slot = (permitted
                            && available
                            && (parallel || self.inbox.bytes().is_none()))
                        .then(|| {
                            net.resource(self.source.page(scripts, view.external), message, arena)
                        })
                        .flatten();
                        if let Some(slot) = slot {
                            let pending = self.tickets.get_mut(slot).ok_or(Failure::Protocol)?;
                            if pending.replace((ticket, class)).is_some() {
                                return Err(Failure::Protocol);
                            }
                            self.budget.sent(class);
                        }
                        slot.is_some()
                    } else {
                        false
                    };
                    self.worker.reply(u64::from(accepted));
                }
            }
            if timer::ticks() != start {
                break;
            }
        }
        Ok(())
    }

    fn recover(
        &mut self,
        failure: Failure,
        desktop: &mut Desktop,
        arena: &mut Arena,
        kernel: &KernelMap,
    ) -> Result<(), Failure> {
        let Some(view) = self.view else {
            return Err(failure);
        };
        if !matches!(
            failure,
            Failure::Expired | Failure::Memory | Failure::Engine(1 | 5 | 6 | 9..=13 | 20..=25)
        ) || !matches!(view.source, PageSource::Remote { scripts: true })
            || self.source.capacity() == 0
        {
            return Err(failure);
        }
        let Some(retry) = desktop.web_retry_without_scripts(view.revision) else {
            return Err(failure);
        };
        log!(
            "WEB scripts stopped reason={:?} worker_kib={}",
            failure,
            self.worker.backing_bytes() / 1024
        );
        let budget = self.budget;
        self.start(retry, desktop.web_address(), None, arena, kernel)?;
        self.budget = budget;
        Ok(())
    }

    pub fn step(
        &mut self,
        desktop: &mut Desktop,
        arena: &mut Arena,
        kernel: &KernelMap,
        link: &mut Option<Network>,
    ) {
        let Some(viewport) = desktop.web_viewport() else {
            if self.view.is_some() {
                self.close(arena);
            }
            return;
        };
        if let Err(reason) = self.pump(desktop, viewport, arena, kernel, link) {
            if let Some(net) = link.as_mut() {
                net.cancel();
            }
            let Err(reason) = self.recover(reason, desktop, arena, kernel) else {
                return;
            };
            log!(
                "WEB page stopped worker_kib={}",
                self.worker.backing_bytes() / 1024
            );
            self.close(arena);
            desktop.web_failure(reason.message());
        }
    }
}
