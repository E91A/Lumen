use super::{tls, AssetPolicy, BlockReport, Idle, Phase, Visit};
use crate::stack::{Channel, Stack};
use alloc::{format, string::String, vec::Vec};

#[derive(Default)]
pub(super) struct Transfer {
    pub visit: Option<Visit>,
    pub idle: Option<Idle>,
    failure: Option<&'static str>,
}

impl Transfer {
    pub fn pending(&self) -> bool {
        self.visit.is_some() || self.failure.is_some()
    }

    pub fn can_share(&self, host: &str, class: super::RequestClass) -> bool {
        self.failure.is_none()
            && self
                .visit
                .as_ref()
                .is_none_or(|v| v.class == class && v.url.host == host)
    }

    pub fn abort(&mut self, reason: &'static str) {
        self.idle = None;
        if self.visit.take().is_some() {
            self.failure = Some(reason);
        }
    }

    pub fn expire(&mut self, stack: &mut Stack, slot: usize, ms: u64) {
        if self.idle.as_ref().is_some_and(|idle| {
            !stack
                .channel(slot)
                .is_some_and(|mut stream| idle.available(&mut stream, ms))
        }) {
            self.idle = None;
            stack.release(slot);
        }
    }

    pub fn start(&mut self, stream: &mut Channel<'_>, mut visit: Visit) -> bool {
        let candidate = self.idle.take().filter(|idle| {
            visit.kind != super::Kind::Document
                && idle.host == visit.url.host
                && idle.available(stream, visit.started)
        });
        let reused = candidate.is_some();
        if let Some(idle) = candidate {
            visit.phase = Phase::Reading(idle.channel);
        } else {
            stream.cancel();
        }
        self.visit = Some(visit);
        reused
    }

    pub fn poll(
        &mut self,
        stack: &mut Stack,
        slot: usize,
        ms: u64,
        assets: &mut AssetPolicy,
        payload: &mut Vec<u8>,
        report: &mut BlockReport,
    ) -> Option<(Visit, String, bool)> {
        let visit = self.visit.as_mut()?;
        let response = stack
            .channel(slot)
            .ok_or(tls::CLOSED)
            .and_then(|mut stream| visit.poll(&mut stream, ms, assets, payload));
        let (reply, complete) = match response {
            Ok(Some(page)) => (page, true),
            Ok(None) => return None,
            Err(reason) => {
                if reason == super::privacy::BLOCKED {
                    report.indirect(matches!(visit.phase, Phase::Reading(_)));
                }
                (format!("ERROR\t{reason}"), false)
            }
        };
        Some((self.visit.take()?, reply, complete))
    }

    pub fn take_failure(&mut self) -> Option<String> {
        self.failure
            .take()
            .map(|message| format!("ERROR\t{message}"))
    }

    pub fn finish(&mut self, stack: &mut Stack, slot: usize, ms: u64, visit: Visit, keep: bool) {
        if keep
            && stack
                .channel(slot)
                .is_some_and(|mut stream| super::clean(stream.socket()))
        {
            if let Phase::Reading(mut channel) = visit.phase {
                if channel.prepare_next() {
                    self.idle = Some(Idle {
                        channel,
                        host: visit.url.host,
                        since: ms,
                    });
                    return;
                }
            }
        }
        stack.release(slot);
    }
}
