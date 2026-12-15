mod answer;
mod cache;

#[cfg(test)]
mod tests;

use super::DNS;
use crate::Result;
use alloc::{vec, vec::Vec};
use smoltcp::{
    iface::{SocketHandle, SocketSet},
    socket::udp,
    wire::{IpAddress, Ipv4Address, Ipv4Cidr},
};

const RESPONSE_SIZE: usize = 1472;
const RETRIES: usize = 3;
const SERVER_LIMIT: usize = 3;

struct Pending {
    id: u16,
    server: Ipv4Address,
    attempt: usize,
    deadline: u64,
}

impl Pending {
    fn accepts(&self, remote: udp::UdpMetadata, local: Ipv4Address) -> bool {
        remote.endpoint.port == 53
            && remote.endpoint.addr == IpAddress::Ipv4(self.server)
            && remote.local_address == Some(IpAddress::Ipv4(local))
    }
}

pub(super) struct Resolver {
    socket: SocketHandle,
    servers: Vec<Ipv4Address>,
    pending: Option<Pending>,
    cached: cache::Cache,
}

impl Resolver {
    pub fn new(sockets: &mut SocketSet<'static>) -> Self {
        let rx = udp::PacketBuffer::new(
            vec![udp::PacketMetadata::EMPTY; 2],
            vec![0; 2 * RESPONSE_SIZE],
        );
        let tx = udp::PacketBuffer::new(
            vec![udp::PacketMetadata::EMPTY; 1],
            vec![0; answer::QUERY_CAPACITY],
        );
        Self {
            socket: sockets.add(udp::Socket::new(rx, tx)),
            servers: Vec::new(),
            pending: None,
            cached: cache::Cache::default(),
        }
    }

    pub fn forget(&mut self) {
        self.cached.clear();
    }

    pub fn hits(&self) -> u16 {
        self.cached.hits
    }

    pub fn configure(&mut self, sockets: &mut SocketSet<'static>, servers: &[Ipv4Address]) {
        let servers = &servers[..servers.len().min(SERVER_LIMIT)];
        if self.servers != servers {
            self.cancel(sockets);
            self.servers.clear();
            self.forget();
            self.servers.extend_from_slice(servers);
        }
    }

    pub fn cancel(&mut self, sockets: &mut SocketSet<'static>) {
        sockets.get_mut::<udp::Socket>(self.socket).close();
        self.pending = None;
    }

    pub fn resolve(
        &mut self,
        sockets: &mut SocketSet<'static>,
        network: Ipv4Cidr,
        host: &str,
        ms: u64,
    ) -> Result<Option<Ipv4Address>> {
        let socket = sockets.get_mut::<udp::Socket>(self.socket);
        let mut attempt = 0;
        if let Some(active) = self.pending.as_ref() {
            while let Ok((packet, remote)) = socket.recv() {
                if packet.len() > RESPONSE_SIZE || !active.accepts(remote, network.address()) {
                    continue;
                }
                if let Some(answer) = answer::response(packet, host, active.id, network)? {
                    socket.close();
                    self.pending = None;
                    self.cached.store(host, &answer, ms);
                    return Ok(Some(answer.ip));
                }
            }
            if ms < active.deadline {
                return Ok(None);
            }
            attempt = active.attempt + 1;
            socket.close();
            self.pending = None;
        }
        if let Some(ip) = self.cached.find(host, ms) {
            return super::peer(network, &[IpAddress::Ipv4(ip)]).map(Some);
        }
        if self.servers.is_empty() || attempt >= self.servers.len() * RETRIES {
            return Err(DNS);
        }
        let server = self.servers[attempt % self.servers.len()];
        let round = attempt / self.servers.len();
        let mut nonce = [0u8; 4];
        getrandom::fill(&mut nonce).map_err(|_| "Hardware randomness is unavailable.")?;
        let id = u16::from_ne_bytes([nonce[0], nonce[1]]);
        let port = 49152 + (u16::from_ne_bytes([nonce[2], nonce[3]]) & 0x3fff);
        let mut buf = [0; answer::QUERY_CAPACITY];
        let count = answer::query(host, id, &mut buf)?;
        socket.bind((network.address(), port)).map_err(|_| DNS)?;
        socket
            .send_slice(&buf[..count], (server, 53))
            .map_err(|_| DNS)?;
        self.pending = Some(Pending {
            id,
            server,
            attempt,
            deadline: ms.saturating_add(1000 << round),
        });
        Ok(None)
    }
}
