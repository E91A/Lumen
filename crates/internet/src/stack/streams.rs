use super::{peer, Stack, TCP};
use crate::{Result, TRANSFERS};
use alloc::vec;
use smoltcp::{iface::SocketHandle, socket::tcp, time::Duration, wire::IpAddress};

pub(crate) struct Channel<'a> {
    stack: &'a mut Stack,
    handle: SocketHandle,
}

pub(super) fn socket() -> tcp::Socket<'static> {
    let mut socket = tcp::Socket::new(
        tcp::SocketBuffer::new(vec![0; 48 * 1024]),
        tcp::SocketBuffer::new(vec![0; 16 * 1024]),
    );
    socket.set_timeout(Some(Duration::from_secs(12)));
    socket.set_nagle_enabled(false);
    socket
}

impl Stack {
    pub fn channel(&mut self, slot: usize) -> Option<Channel<'_>> {
        let handle = self.streams.get(slot).copied().flatten()?;
        Some(Channel {
            stack: self,
            handle,
        })
    }

    pub fn open_channel(&mut self, slot: usize) -> Option<Channel<'_>> {
        let handle = self.streams.get_mut(slot)?;
        if handle.is_none() {
            *handle = Some(self.sockets.add(socket()));
        }
        self.channel(slot)
    }

    pub fn release(&mut self, slot: usize) {
        if let Some(mut channel) = self.channel(slot) {
            channel.cancel();
        }
        if slot != 0 {
            if let Some(handle) = self.streams.get_mut(slot).and_then(Option::take) {
                self.sockets.remove(handle);
            }
        }
    }

    pub fn end_queries(&mut self) {
        self.resolver.cancel(&mut self.sockets);
    }
}

impl Channel<'_> {
    pub fn socket(&mut self) -> &mut tcp::Socket<'static> {
        self.stack.sockets.get_mut::<tcp::Socket>(self.handle)
    }

    pub fn cancel(&mut self) {
        self.socket().abort();
    }

    fn unique_port(&self, mut port: u16) -> u16 {
        for _ in 0..TRANSFERS {
            if !self.stack.streams.iter().flatten().any(|&handle| {
                handle != self.handle
                    && self
                        .stack
                        .sockets
                        .get::<tcp::Socket>(handle)
                        .local_endpoint()
                        .is_some_and(|endpoint| endpoint.port == port)
            }) {
                break;
            }
            port = 49152 + (port.wrapping_add(1) & 0x3fff);
        }
        port
    }

    pub fn connect(&mut self, host: &str, port: u16, ms: u64) -> Result<bool> {
        let Some(network) = self.stack.network else {
            return Ok(false);
        };
        let Some(address) =
            self.stack
                .resolver
                .resolve(&mut self.stack.sockets, network, host, ms)?
        else {
            return Ok(false);
        };
        let address = peer(network, &[IpAddress::Ipv4(address)])?;
        let port = self.unique_port(port);
        self.stack
            .sockets
            .get_mut::<tcp::Socket>(self.handle)
            .connect(self.stack.iface.context(), (address, 443), port)
            .map_err(|_| TCP)?;
        Ok(true)
    }
}
