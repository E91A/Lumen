use super::{log, text, Arena, BrowserService, Desktop, Failure, KernelMap, Network};

impl BrowserService {
    pub fn network(
        &mut self,
        desktop: &mut Desktop,
        link: &mut Option<Network>,
        arena: &mut Arena,
        kernel: &KernelMap,
    ) {
        let Some(net) = link.as_mut() else {
            if desktop.web_request().is_some() {
                desktop.web_result("ERROR\tWeb access is unavailable.");
            }
            return;
        };
        let revision = desktop.web_viewport().map(|v| v.revision);
        if self.view.is_some_and(|v| Some(v.revision) != revision) {
            self.ticket = None;

            net.cancel();
        }
        if self.navigating && !desktop.web_loading() {
            self.navigating = false;
            net.cancel();
        }
        if let Some(request) = desktop.web_request() {
            let op = request.as_str();
            if op != "HELLO" {
                self.navigating = op.starts_with("GET ");
            }
            if !net.request(op, arena) {
                self.navigating = false;
                desktop.web_result("ERROR\tWeb access is unavailable.");
            }
        }
        net.release_idle(arena);
        let native = net.heap_kib() != 0;
        if let Some(response) = net.poll() {
            if let Err(failure) = self.response(desktop, response, arena, kernel, native) {
                net.cancel();
                self.close(arena);
                desktop.web_failure(failure.message());
            }
        }
        if let Some(report) = net.tracker_report().filter(|_| native) {
            if desktop.web_tracker_report(report.total(), report.rules())
                && report.total() != 0
                && cfg!(any(feature = "trace-apps", feature = "diagnostics"))
            {
                log!("WEB trackers blocked={}", report.total());
            }
        }
    }

    fn response(
        &mut self,
        desktop: &mut Desktop,
        delivery: lumen_internet::Packet<'_>,
        arena: &mut Arena,
        kernel: &KernelMap,
        native: bool,
    ) -> Result<(), Failure> {
        let packet = delivery.text;
        let (header, body) = packet.split_once('\n').unwrap_or((packet, ""));
        let (kind, field) = header.split_once('\t').unwrap_or(("", ""));
        if kind == "STATUS" {
            log!("READER response=status");
            desktop.web_result(packet);
            return Ok(());
        }
        if let Some(ticket) = self.ticket.take() {
            if native
                && kind == "BINARY"
                && matches!(
                    field,
                    "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/svg+xml"
                )
                && (1..=lumen_page_wire::MAX_IMAGE_FILE).contains(&delivery.payload.len())
            {
                let (until, age) = delivery
                    .image
                    .map_or((0, 0), |image| (image.until_ms, image.age_secs));
                let header = text!(64, "BINARY\t{}\t{}\t{}\t{}\n", ticket, field, until, age);
                self.inbox.put(arena, header.as_str(), delivery.payload)?;
                log!("WEB subresource=true");
                return Ok(());
            }
            if native
                && matches!(kind, "SHEET" | "SCRIPT")
                && field == "1"
                && !delivery.payload.is_empty()
            {
                let header = text!(64, "{}\t{}\n", kind, ticket);
                self.inbox.put(arena, header.as_str(), delivery.payload)?;
                if cfg!(any(feature = "trace-apps", feature = "diagnostics")) {
                    log!(
                        "WEB subresource=packed type={} bytes={}",
                        kind,
                        delivery.payload.len()
                    );
                }
                return Ok(());
            }
            let ok = kind == "RESOURCE" && field == "1";
            let header = text!(64, "RESOURCE\t{}\t{}\n", ticket, u8::from(ok));
            self.inbox.put(
                arena,
                header.as_str(),
                if ok { body.as_bytes() } else { &[] },
            )?;
            if native && !ok && cfg!(any(feature = "trace-apps", feature = "diagnostics")) {
                let label = match field {
                    "Could not find this site." => "dns",
                    lumen_internet::TRACKER_BLOCKED => "tracking",
                    "Check the hardware clock." => "clock",
                    "Only public HTTPS sites are available." => "non-public",
                    "The resource server did not permit this origin." => "cors",
                    "Unsupported content type or encoding." => "mime",
                    "Downloads are disabled." => "download",
                    "External asset redirects are disabled." => "redirect",
                    "Unsupported page compression." => "coding",
                    "The page exceeds the reader limit." => "size",
                    "The reply does not match the requested resource." => "type-or-size",
                    "Invalid or incomplete HTTPS response." => "http",
                    "Network configuration unavailable." => "link",
                    "Could not connect to the site." => "tcp",
                    "Connection closed before the page was complete." => "closed",
                    "TLS record exceeds the reader limit." => "record",
                    s if s.starts_with("TLS ") => "tls",
                    _ => "other",
                };
                log!("WEB request failure={}", label);
            }
            log!("WEB subresource={}", ok);
            return Ok(());
        }
        if !self.navigating && !desktop.web_loading() {
            return Ok(());
        }
        self.navigating = false;

        match kind {
            "HTML" | "PROTECTED" if native => {
                let (policy, body) = if kind == "PROTECTED" {
                    let (mask, html) = body.split_once('\n').ok_or(Failure::Protocol)?;
                    (
                        Some(lumen_internet::Protection::decode(mask).ok_or(Failure::Protocol)?),
                        html,
                    )
                } else {
                    (None, body)
                };
                if !body.is_empty() || delivery.payload.is_empty() {
                    return Err(Failure::Protocol);
                }
                let body = core::str::from_utf8(delivery.payload).map_err(|_| Failure::Protocol)?;
                let passive = policy.is_some_and(|p| !p.scripts());
                let assets = delivery.assets.filter(|p| p.offered(body));
                let images = policy.is_none_or(lumen_internet::Protection::images)
                    || assets.is_some_and(lumen_internet::AssetPolicy::external_images);
                let Some(view) = desktop.web_document(field, passive, images, assets.is_some())
                else {
                    return Err(Failure::Protocol);
                };
                if let Some(copy) = lumen_internet::reader_copy(field, body) {
                    if let Some((_, records)) = copy.split_once('\n') {
                        desktop.web_preview(records);
                    }
                }
                log!("READER response=page");
                #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
                log!(
                    "WEB permissions script={} external={}",
                    !passive,
                    assets.is_some()
                );
                self.start(
                    view,
                    desktop.web_address(),
                    Some(super::source::Document {
                        html: body,
                        policy,
                        assets,
                    }),
                    arena,
                    kernel,
                )?;
            }
            "PAGE" => {
                log!("READER response=page");
                desktop.web_result(packet);
            }
            _ => {
                if field == lumen_internet::TRACKER_BLOCKED {
                    log!("READER response=error denied=tracker");
                } else {
                    log!("READER response=error");
                }
                #[cfg(any(feature = "trace-apps", feature = "diagnostics"))]
                super::metrics::failure(field);
                desktop.web_result(packet);
            }
        }
        Ok(())
    }
}

pub(super) fn diagnostic(message: &str) {
    let mut fields = message.split_ascii_whitespace().skip(1);
    let mut counts = [0u16; 10];
    for count in &mut counts {
        let Some(value) = fields.next().and_then(|s| s.parse::<u16>().ok()) else {
            return;
        };
        *count = value;
    }
    if fields.next().is_none() {
        let [ok, missing, reference, kind, other, css, blocked, links, index, reason] = counts;
        log!(
            "WEB assets js={} missing={} ref={} type={} other={} css={} unavailable={} links={} first={} class={}",
            ok,
            missing,
            reference,
            kind,
            other,
            css,
            blocked,
            links,
            index,
            reason
        );
    }
}
