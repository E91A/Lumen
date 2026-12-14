use super::{
    address::Url,
    http::{self, Reader, Response},
    Result,
};
use alloc::{sync::Arc, vec, vec::Vec};
use core::time::Duration;
use rustls::{
    client::UnbufferedClientConnection,
    pki_types::{ServerName, UnixTime},
    time_provider::TimeProvider,
    unbuffered::ConnectionState,
    ClientConfig, RootCertStore,
};
use smoltcp::socket::tcp;

const TLS: &str = "TLS verification failed. Check the date and site address.";
const BUFFER: &str = "TLS record exceeds the reader limit.";
const CLOSED: &str = "Connection closed before the page was complete.";

#[derive(Debug)]
struct Clock(u64);

impl TimeProvider for Clock {
    fn current_time(&self) -> Option<UnixTime> {
        Some(UnixTime::since_unix_epoch(Duration::from_secs(self.0)))
    }
}

pub(super) struct Exchange {
    tls: UnbufferedClientConnection,
    incoming: Vec<u8>,
    filled: usize,
    outgoing: Vec<u8>,
    encoded: usize,
    written: usize,
    transmitting: bool,
    requested: bool,
    reader: Reader,
}

impl Exchange {
    pub fn new(url: &Url, unix_time: u64) -> Result<Self> {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let provider = Arc::new(rustls_rustcrypto::provider());
        let mut config = ClientConfig::builder_with_details(provider, Arc::new(Clock(unix_time)))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| TLS)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        config.enable_early_data = false;
        let name = ServerName::try_from(url.host.clone()).map_err(|_| TLS)?;
        let tls = UnbufferedClientConnection::new(Arc::new(config), name).map_err(|_| TLS)?;
        Ok(Self {
            tls,
            incoming: vec![0; 80 * 1024],
            filled: 0,
            outgoing: vec![0; 32 * 1024],
            encoded: 0,
            written: 0,
            transmitting: false,
            requested: false,
            reader: Reader::default(),
        })
    }

    pub fn prepare_next(&mut self) -> bool {
        if !self.reader.reusable()
            || self.filled != 0
            || self.encoded != 0
            || self.transmitting
            || self.written != 0
            || !self.requested
        {
            return false;
        }
        self.reader = Reader::default();
        self.requested = false;
        true
    }

    pub fn sources(&self) -> crate::AssetPolicy {
        self.reader.assets
    }

    pub fn poll(
        &mut self,
        url: &Url,
        socket: &mut tcp::Socket<'_>,
        origin: Option<&str>,
        requested: crate::resource::Kind,
    ) -> Result<Option<Response>> {
        if self.filled < self.incoming.len() && socket.can_recv() {
            self.filled += socket
                .recv_slice(&mut self.incoming[self.filled..])
                .map_err(|_| CLOSED)?;
        }

        for _ in 0..24 {
            if self.transmitting {
                if !socket.may_send() {
                    return Err(CLOSED);
                }
                if !socket.can_send() {
                    return Ok(None);
                }
                self.written += socket
                    .send_slice(&self.outgoing[self.written..self.encoded])
                    .map_err(|_| CLOSED)?;
                if self.written < self.encoded {
                    return Ok(None);
                }
                self.encoded = 0;
                self.written = 0;
                self.transmitting = false;
            }
            let status = self
                .tls
                .process_tls_records(&mut self.incoming[..self.filled]);
            let mut discard = status.discard;
            let mut needs_input = false;
            let mut response = None;
            match status.state.map_err(|_| TLS)? {
                ConnectionState::EncodeTlsData(mut encoder) => {
                    self.encoded += encoder
                        .encode(&mut self.outgoing[self.encoded..])
                        .map_err(|_| BUFFER)?;
                }
                ConnectionState::TransmitTlsData(data) => {
                    self.transmitting = true;
                    data.done();
                }
                ConnectionState::BlockedHandshake => needs_input = true,
                ConnectionState::WriteTraffic(mut w) if !self.requested => {
                    self.reader.origin = origin.map(alloc::string::String::from);
                    self.reader.requested = Some(requested);
                    let request = http::request(url, origin);
                    self.encoded = w
                        .encrypt(request.as_bytes(), &mut self.outgoing)
                        .map_err(|_| TLS)?;
                    self.requested = true;
                    self.transmitting = true;
                }
                ConnectionState::WriteTraffic(_) => needs_input = true,
                ConnectionState::ReadTraffic(mut reader) if self.requested => {
                    while let Some(record) = reader.next_record() {
                        let record = record.map_err(|_| TLS)?;
                        discard += record.discard;
                        if response.is_some() {
                            return Err(TLS);
                        }
                        response = self.reader.feed(url, record.payload, false)?;
                    }
                }
                ConnectionState::PeerClosed | ConnectionState::Closed if self.requested => {
                    return self.reader.feed(url, &[], true);
                }
                _ => return Err(TLS),
            }
            if discard > self.filled {
                return Err(TLS);
            }
            if discard != 0 {
                self.incoming.copy_within(discard..self.filled, 0);
                self.filled -= discard;
            }
            if response.is_some() {
                return Ok(response);
            }
            if needs_input {
                if !socket.may_recv() {
                    return Err(CLOSED);
                }
                if self.filled == self.incoming.len() {
                    return Err(BUFFER);
                }
                break;
            }
        }
        Ok(None)
    }
}
