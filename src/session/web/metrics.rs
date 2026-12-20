use lumen_page_wire::{Frame, Item};

pub(super) fn surface(frame: Frame<'_>) {
    let (mut text, mut boxes, mut images, mut targets, mut fields) = (0, 0, 0, 0, 0);
    let mut shapes = false;
    for command in frame.items() {
        match command {
            Item::Box { color, .. } | Item::Outline { color, .. } if color >> 24 != 0 => {
                boxes += 1;
                shapes |= color != frame.background;
            }
            Item::Text { label, color, .. } if color >> 24 != 0 => text += label.trim().len(),
            Item::Raster { .. } | Item::Photo { .. } => images += 1,
            Item::Hit { .. } => targets += 1,
            Item::Field { .. } => fields += 1,
            _ => {}
        }
    }
    let kind = match frame.title {
        "Page summary" => "summary",
        "Loading page" => "loading",
        _ if text + images + fields == 0 && shapes => "shapes",
        _ if text + images + fields == 0 => "empty",
        _ => "content",
    };
    crate::log!(
        "WEB surface={} text={} boxes={} images={} targets={} fields={} partial={}",
        kind,
        text,
        boxes,
        images,
        targets,
        fields,
        u8::from(frame.partial)
    );
}

pub(super) fn failure(reason: &str) {
    let kind = if reason == lumen_internet::TRACKER_BLOCKED {
        "tracking"
    } else if reason.contains("Browser verification") || reason.contains("browser verification") {
        "challenge"
    } else if reason.contains("reader limit") {
        "limit"
    } else if reason.starts_with("Could not find") {
        "dns"
    } else if reason == "Check the hardware clock." {
        "clock"
    } else if reason.contains("TLS") {
        "tls"
    } else if reason.starts_with("HTTP ") {
        "http"
    } else if reason.contains("content type") {
        "mime"
    } else if reason.contains("redirect") {
        "redirect"
    } else {
        "other"
    };
    crate::log!("WEB response_failure={}", kind);
}
