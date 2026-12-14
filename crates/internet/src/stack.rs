use super::{
    address::public_ip,
    ethernet::{Buffers, Hardware},
    Result,
};
use alloc::vec;
use smoltcp::{
    iface::{Config, Interface, SocketHandle, SocketSet},
    socket::{dhcpv4, dns, tcp},
    time::{Duration, Instant},
    wire::{DnsQueryType, EthernetAddress, IpAddress, IpCidr, Ipv4Address, Ipv4Cidr},
};

const DNS: &str = "Could not find this site.";
const LINK: &str = "Network configuration unavailable.";
const PEER: &str = "Only public HTTPS sites are available.";
const TCP: &str = "Could not connect to the site.";

pub(super) struct Stack {
    iface: Interface,
    buffers: Buffers,
    sockets: SocketSet<'static>,
    lease: SocketHandle,
    resolver: SocketHandle,
    stream: SocketHandle,
    query: Option<dns::QueryHandle>,
    network: Option<Ipv4Cidr>,
}

impl Stack {
    pub fn new(mac: [u8; 6], seed: u64, now: Instant, nic: &mut dyn Hardware) -> Self {
        let mut buffers = Buffers::new();
        let mut config = Config::new(EthernetAddress(mac).into());
        config.random_seed = seed;
        let iface = Interface::new(config, &mut buffers.borrow(nic), now);
        let mut sockets = SocketSet::new(vec![]);
        let lease = sockets.add(dhcpv4::Socket::new());
        let resolver = sockets.add(dns::Socket::new(&[], vec![]));
        let mut tcp = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; 48 * 1024]),
            tcp::SocketBuffer::new(vec![0; 16 * 1024]),
        );
        tcp.set_timeout(Some(Duration::from_secs(12)));
        tcp.set_nagle_enabled(false);
        let stream = sockets.add(tcp);
        Self {
            iface,
            buffers,
            sockets,
            lease,
            resolver,
            stream,
            query: None,
            network: None,
        }
    }

    pub fn socket(&mut self) -> &mut tcp::Socket<'static> {
        self.sockets.get_mut::<tcp::Socket>(self.stream)
    }

    pub fn cancel(&mut self) {
        if let Some(q) = self.query.take() {
            self.sockets
                .get_mut::<dns::Socket>(self.resolver)
                .cancel_query(q);
        }
        self.socket().abort();
        self.buffers = Buffers::new();
    }

    pub fn flush(&mut self, now: Instant, nic: &mut dyn Hardware) {
        if self
            .iface
            .poll_at(now, &self.sockets)
            .is_some_and(|due| due <= now)
        {
            self.iface
                .poll_egress(now, &mut self.buffers.borrow(nic), &mut self.sockets);
        }
    }

    pub fn poll(&mut self, now: Instant, nic: &mut dyn Hardware) -> Result<()> {
        self.iface
            .poll(now, &mut self.buffers.borrow(nic), &mut self.sockets);
        let event = self.sockets.get_mut::<dhcpv4::Socket>(self.lease).poll();
        let Some(event) = event else {
            return Ok(());
        };
        let previous = self.network.take();
        self.iface.update_ip_addrs(|addresses| addresses.clear());
        self.iface.routes_mut().remove_default_ipv4_route();
        let dhcpv4::Event::Configured(config) = event else {
            return if previous.is_some() {
                Err(LINK)
            } else {
                Ok(())
            };
        };
        let local = config.address;
        let router = config.router.ok_or(LINK)?;
        if config.dns_servers.is_empty()
            || local.prefix_len() == 0
            || !local.contains_addr(&router)
            || local.address() == router
            || !valid_host(router)
            || !valid_host(local.address())
            || config.dns_servers.iter().any(|ip| !valid_host(*ip))
        {
            return Err(LINK);
        }
        let mut servers = [IpAddress::v4(0, 0, 0, 0); 3];
        let count = config.dns_servers.len().min(servers.len());
        for (out, ip) in servers.iter_mut().zip(config.dns_servers.iter()) {
            *out = IpAddress::Ipv4(*ip);
        }
        let mut assigned = false;
        self.iface.update_ip_addrs(|addresses| {
            assigned = addresses.push(IpCidr::Ipv4(local)).is_ok();
        });
        if !assigned {
            return Err(LINK);
        }
        self.iface
            .routes_mut()
            .add_default_ipv4_route(router)
            .map_err(|_| LINK)?;
        self.sockets
            .get_mut::<dns::Socket>(self.resolver)
            .update_servers(&servers[..count]);
        self.network = Some(local);
        if previous.is_some_and(|p| p != local) {
            return Err(LINK);
        }
        Ok(())
    }

    pub fn connect(&mut self, host: &str, port: u16) -> Result<bool> {
        let Some(network) = self.network else {
            return Ok(false);
        };
        let socket = self.sockets.get_mut::<dns::Socket>(self.resolver);
        let Some(handle) = self.query.take() else {
            self.query = Some(
                socket
                    .start_query(self.iface.context(), host, DnsQueryType::A)
                    .map_err(|_| DNS)?,
            );
            return Ok(false);
        };
        let addresses = match socket.get_query_result(handle) {
            Ok(ips) => ips,
            Err(dns::GetQueryResultError::Pending) => {
                self.query = Some(handle);
                return Ok(false);
            }
            Err(_) => return Err(DNS),
        };
        let address = peer(network, &addresses)?;
        self.sockets
            .get_mut::<tcp::Socket>(self.stream)
            .connect(self.iface.context(), (address, 443), port)
            .map_err(|_| TCP)?;
        Ok(true)
    }
}

fn valid_host(ip: Ipv4Address) -> bool {
    !matches!(ip.octets(), [0 | 127 | 224..=255, ..])
}

fn peer(subnet: Ipv4Cidr, answers: &[IpAddress]) -> Result<Ipv4Address> {
    let mut first = None;
    for &IpAddress::Ipv4(addr) in answers {
        if !public_ip(addr.octets()) || subnet.contains_addr(&addr) {
            return Err(PEER);
        }
        first.get_or_insert(addr);
    }
    first.ok_or(DNS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_mixed_answers_and_same_subnet() {
        let lan = Ipv4Cidr::new(Ipv4Address::new(73, 5, 0, 1), 24);
        let public = IpAddress::v4(93, 184, 216, 34);
        assert!(peer(lan, &[public]).is_ok());
        assert_eq!(
            peer(lan, &[public, IpAddress::v4(192, 168, 0, 10)]),
            Err(PEER)
        );
        assert_eq!(peer(lan, &[IpAddress::v4(73, 5, 0, 99)]), Err(PEER));
        assert_eq!(peer(lan, &[]), Err(DNS));
    }
}
