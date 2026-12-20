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

const TLS: &str = "TLS could not establish a secure connection.";
const BUFFER: &str = "TLS record exceeds the reader limit.";
pub(super) const CLOSED: &str = "Connection closed before the page was complete.";

#[derive(Debug)]
struct Clock(u64);

impl TimeProvider for Clock {
    fn current_time(&self) -> Option<UnixTime> {
        Some(UnixTime::since_unix_epoch(Duration::from_secs(self.0)))
    }
}

pub(super) enum Progress {
    Pending,
    Received(Response),
    NoReply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Awaiting {
    FirstHandshakeByte,
    ReusedResponse,
    None,
}

impl Awaiting {
    fn disconnected(self, buffered: usize) -> Result<Progress> {
        if self != Self::None && buffered == 0 {
            Ok(Progress::NoReply)
        } else {
            Err(CLOSED)
        }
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
    awaiting: Awaiting,
}

fn handshake_error(error: rustls::Error) -> &'static str {
    use rustls::{CertificateError, Error, PeerIncompatible};
    match error {
        Error::InvalidCertificate(reason) => match reason {
            CertificateError::Expired
            | CertificateError::ExpiredContext { .. }
            | CertificateError::NotValidYet
            | CertificateError::NotValidYetContext { .. } => {
                "TLS certificate is outside its validity dates. Check the system clock."
            }
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                "TLS certificate does not match the site address."
            }
            CertificateError::UnknownIssuer => "TLS certificate issuer is unknown.",
            CertificateError::BadSignature => "TLS certificate signature is invalid.",
            CertificateError::UnsupportedSignatureAlgorithmContext { .. }
            | CertificateError::UnsupportedSignatureAlgorithmForPublicKeyContext { .. } => {
                "TLS certificate uses an unsupported signature algorithm."
            }
            _ => "TLS certificate verification failed.",
        },
        Error::PeerIncompatible(PeerIncompatible::ExtendedMasterSecretExtensionRequired) => {
            "TLS 1.2 requires the extended master secret extension on this browser."
        }
        Error::PeerIncompatible(_) => "TLS could not agree on a secure protocol with this site.",
        Error::AlertReceived(_) => "TLS connection was rejected by the site.",
        Error::PeerMisbehaved(_) | Error::InvalidMessage(_) => {
            "TLS received an invalid response from the site."
        }
        Error::NoCertificatesPresented => "TLS server did not send a certificate.",
        Error::DecryptError => "TLS could not authenticate a received record.",
        _ => TLS,
    }
}

fn client(unix_time: u64) -> Result<ClientConfig> {
    use rustls_rustcrypto::{
        TLS13_AES_128_GCM_SHA256, TLS13_AES_256_GCM_SHA384, TLS13_CHACHA20_POLY1305_SHA256,
        TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256, TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
        TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256, TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
    };
    let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut provider = rustls_rustcrypto::provider();
    provider.cipher_suites = vec![
        TLS13_AES_128_GCM_SHA256,
        TLS13_CHACHA20_POLY1305_SHA256,
        TLS13_AES_256_GCM_SHA384,
        TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
        TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
        TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
        TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
    ];
    let mut config =
        ClientConfig::builder_with_details(Arc::new(provider), Arc::new(Clock(unix_time)))
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(|_| TLS)?
            .with_root_certificates(roots)
            .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config.enable_early_data = false;
    config.require_ems = true;
    Ok(config)
}

impl Exchange {
    pub fn new(url: &Url, unix_time: u64) -> Result<Self> {
        let config = client(unix_time)?;
        let name = ServerName::try_from(url.host.clone()).map_err(|_| TLS)?;
        let tls =
            UnbufferedClientConnection::new(Arc::new(config), name).map_err(handshake_error)?;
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
            awaiting: Awaiting::FirstHandshakeByte,
        })
    }

    pub fn covers(&self, host: &str) -> bool {
        let Some(leaf) = self.tls.peer_certificates().and_then(|chain| chain.first()) else {
            return false;
        };
        let Ok(cert) = rustls::server::ParsedCertificate::try_from(leaf) else {
            return false;
        };
        let Ok(name) = ServerName::try_from(host) else {
            return false;
        };
        rustls::client::verify_server_name(&cert, &name).is_ok()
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
        self.awaiting = Awaiting::ReusedResponse;
        true
    }

    pub fn fresh_image(&self, utc: u64, elapsed: u64) -> Option<(u32, u32)> {
        self.reader.fresh_image(utc, elapsed)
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
        language: &mut crate::language::Language,
        class: crate::RequestClass,
    ) -> Result<Progress> {
        if self.filled < self.incoming.len() && socket.can_recv() {
            self.filled += socket
                .recv_slice(&mut self.incoming[self.filled..])
                .map_err(|_| CLOSED)?;
            if self.filled != 0 && self.awaiting == Awaiting::FirstHandshakeByte {
                self.awaiting = Awaiting::None;
            }
        }

        for _ in 0..24 {
            if self.transmitting {
                if !socket.may_send() {
                    return self.awaiting.disconnected(self.filled);
                }
                if !socket.can_send() {
                    return Ok(Progress::Pending);
                }
                self.written += socket
                    .send_slice(&self.outgoing[self.written..self.encoded])
                    .map_err(|_| CLOSED)?;
                if self.written < self.encoded {
                    return Ok(Progress::Pending);
                }
                self.encoded = 0;
                self.written = 0;
                self.transmitting = false;
            }
            let verify_origin = !self.requested && class.sibling();
            let pending_identity = verify_origin && self.tls.peer_certificates().is_none();
            if verify_origin && !pending_identity {
                let host = origin.and_then(|s| s.strip_prefix("https://")).ok_or(TLS)?;
                if !self.covers(host) {
                    return Err(TLS);
                }
            }
            let status = self
                .tls
                .process_tls_records(&mut self.incoming[..self.filled]);
            let mut discard = status.discard;
            let mut needs_input = false;
            let mut response = None;
            match status.state.map_err(handshake_error)? {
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
                ConnectionState::WriteTraffic(_) if pending_identity => (),
                ConnectionState::WriteTraffic(mut w) if !self.requested => {
                    self.reader.origin = origin.map(alloc::string::String::from);
                    self.reader.requested = Some(requested);
                    self.reader.class = class;
                    let request = http::request(url, origin, requested, language);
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
                        if !record.payload.is_empty() {
                            self.awaiting = Awaiting::None;
                        }
                        response = self.reader.feed(url, record.payload, false)?;
                    }
                }
                ConnectionState::PeerClosed | ConnectionState::Closed
                    if self.awaiting == Awaiting::ReusedResponse && discard == self.filled =>
                {
                    return Ok(Progress::NoReply);
                }
                ConnectionState::PeerClosed | ConnectionState::Closed if self.requested => {
                    response = self.reader.feed(url, &[], true)?;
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
            if let Some(reply) = response {
                return Ok(Progress::Received(reply));
            }
            if needs_input {
                if !socket.may_recv() {
                    return self.awaiting.disconnected(self.filled);
                }
                if self.filled == self.incoming.len() {
                    return Err(BUFFER);
                }
                break;
            }
        }
        Ok(Progress::Pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::{CipherSuite, ProtocolVersion};

    #[test]
    fn disconnects_are_terminal_after_data_or_with_a_partial_record() {
        for awaiting in [Awaiting::FirstHandshakeByte, Awaiting::ReusedResponse] {
            assert!(matches!(awaiting.disconnected(0), Ok(Progress::NoReply)));
            assert!(matches!(awaiting.disconnected(1), Err(CLOSED)));
        }
        assert!(matches!(Awaiting::None.disconnected(0), Err(CLOSED)));
    }

    #[test]
    fn reuse_opens_a_new_window_only_for_a_complete_persistent_response() {
        let url = Url::parse("https://example.org/").unwrap();
        let mut exchange = Exchange::new(&url, 1_800_000_000).unwrap();
        exchange.awaiting = Awaiting::None;
        exchange.requested = true;
        let headers = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 3\r\n\r\nab";
        assert!(exchange
            .reader
            .feed(&url, headers, false)
            .unwrap()
            .is_none());
        assert!(!exchange.prepare_next());
        assert!(exchange.awaiting == Awaiting::None);
        assert!(exchange.reader.feed(&url, b"c", false).unwrap().is_some());
        exchange.filled = 1;
        assert!(!exchange.prepare_next());
        exchange.filled = 0;
        assert!(exchange.prepare_next());
        assert!(exchange.awaiting == Awaiting::ReusedResponse);
        assert!(!exchange.requested);
    }

    #[test]
    fn handshake_messages_are_specific_and_do_not_echo_peer_data() {
        use rustls::{CertificateError, Error, PeerIncompatible};
        let cert = |err| handshake_error(Error::InvalidCertificate(err));
        assert!(cert(CertificateError::Expired).contains("system clock"));
        assert!(cert(CertificateError::UnknownIssuer).contains("issuer"));
        assert!(cert(CertificateError::NotValidForName).contains("site address"));
        assert!(handshake_error(Error::PeerIncompatible(
            PeerIncompatible::ExtendedMasterSecretExtensionRequired
        ))
        .contains("extended master secret"));
        assert_eq!(
            handshake_error(Error::General("private address".into())),
            TLS
        );
    }

    #[test]
    fn only_ephemeral_authenticated_suites_and_no_early_data() {
        let config = client(1_800_000_000).unwrap();
        assert!(config.require_ems);
        assert!(!config.enable_early_data);
        let suites = &config.crypto_provider().cipher_suites;
        assert_eq!(suites.len(), 7);
        assert!(suites[..3]
            .iter()
            .all(|s| s.version().version == ProtocolVersion::TLSv1_3));
        for suite in &suites[3..] {
            assert_eq!(suite.version().version, ProtocolVersion::TLSv1_2);
            assert!(matches!(
                suite.suite(),
                CipherSuite::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256
                    | CipherSuite::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384
                    | CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256
                    | CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384
            ));
        }
    }
}
