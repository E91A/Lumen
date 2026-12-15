use super::{
    answer::{query, response, Answer, QUERY_CAPACITY},
    *,
};
use crate::privacy::BLOCKED;
use smoltcp::wire::IpEndpoint;

const HOST: &str = "cdn.site.example";
const ID: u16 = 0x7890;
const START: [u8; 2] = [0xc0, 12];
const IP: Ipv4Address = Ipv4Address::new(93, 184, 216, 34);

fn local() -> Ipv4Cidr {
    Ipv4Cidr::new(Ipv4Address::new(10, 0, 2, 15), 24)
}

fn packet() -> Vec<u8> {
    let mut buffer = [0; QUERY_CAPACITY];
    let len = query(HOST, ID, &mut buffer).unwrap();
    let mut bytes = buffer[..len].to_vec();
    assert_eq!(bytes[2..6], [1, 0, 0, 1]);
    bytes[2] = 0x81;
    bytes[3] = 0x80;
    bytes
}

fn add(bytes: &mut Vec<u8>, name: &[u8], kind: u16, ttl: u32, payload: &[u8]) {
    bytes[7] += 1;
    bytes.extend_from_slice(name);
    bytes.extend_from_slice(&kind.to_be_bytes());
    bytes.extend_from_slice(&[0, 1]);
    bytes.extend_from_slice(&ttl.to_be_bytes());
    bytes.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    bytes.extend_from_slice(payload);
}

fn parse(bytes: &[u8]) -> Result<Option<Answer>> {
    response(bytes, HOST, ID, local())
}

#[test]
fn checks_each_alias_before_using_the_address() {
    let mut bytes = packet();
    let first = b"\x04edge\xc0\x10";
    let last = b"\x04logs\x0bdoubleclick\x03net\0";
    add(&mut bytes, last, 1, 80, &IP.octets());
    add(&mut bytes, first, 5, 21, last);
    add(&mut bytes, &START, 5, 30, first);
    assert_eq!(parse(&bytes), Err(BLOCKED));
    let mut first = packet();
    add(
        &mut first,
        &START,
        5,
        10,
        b"\x04SOME\x10GOOGLE-ANALYTICS\x03COM\0",
    );
    assert_eq!(parse(&first), Err(BLOCKED));
}

#[test]
fn follows_only_the_requested_name_and_takes_the_shortest_lifetime() {
    let mut bytes = packet();
    let edge = b"\x04EdGe\xc0\x10";
    add(&mut bytes, edge, 1, 80, &IP.octets());
    add(
        &mut bytes,
        b"\x0bunrequested\xc0\x10",
        1,
        1,
        &[192, 168, 0, 1],
    );
    add(&mut bytes, &START, 5, 8, edge);
    bytes[13] = b'C';
    assert_eq!(parse(&bytes), Ok(Some(Answer { ip: IP, ttl: 8 })));
    for len in 0..bytes.len() {
        assert!(!matches!(parse(&bytes[..len]), Ok(Some(_))));
    }
    assert_eq!(response(&bytes, "another.example", ID, local()), Ok(None));
    assert_eq!(response(&bytes, HOST, ID + 1, local()), Ok(None));
    bytes[2] |= 2;
    assert_eq!(parse(&bytes), Err(DNS));
}

#[test]
fn refuses_inconsistent_or_invalid_aliases() {
    for target in [
        b"\xc0\x0c".as_slice(),
        b"\x07name.local",
        b"\x03abc\0more",
        b"\x03a.b\0",
        b"\xc0",
    ] {
        let mut bytes = packet();
        add(&mut bytes, &START, 5, 10, target);
        assert_eq!(parse(&bytes), Err(DNS));
    }
    let mut bytes = packet();
    add(&mut bytes, &START, 1, 10, &IP.octets());
    add(&mut bytes, &START, 5, 10, b"\x04edge\xc0\x10");
    assert_eq!(parse(&bytes), Err(DNS));
}

#[test]
fn checks_all_returned_addresses_even_after_a_valid_public_one() {
    let mut bytes = packet();
    for _ in 0..7 {
        add(&mut bytes, &START, 1, 70, &IP.octets());
    }
    add(&mut bytes, &START, 1, 71, &[10, 0, 2, 5]);
    assert_eq!(parse(&bytes), Err(super::super::PEER));
}

#[test]
fn binds_answers_to_the_current_server_and_lease() {
    let server = Ipv4Address::new(10, 0, 2, 3);
    let active = Pending {
        id: ID,
        server,
        attempt: 0,
        deadline: 500,
    };
    let mut from = udp::UdpMetadata::from(IpEndpoint::new(server.into(), 53));
    from.local_address = Some(local().address().into());
    assert!(active.accepts(from, local().address()));
    from.endpoint.port = 54;
    assert!(!active.accepts(from, local().address()));
    from.endpoint.port = 53;
    from.endpoint.addr = IP.into();
    assert!(!active.accepts(from, local().address()));
    from.endpoint.addr = server.into();
    assert!(!active.accepts(from, IP));
}

#[test]
fn cancels_old_requests_and_retries_with_a_bound() {
    let mut sockets = SocketSet::new(vec![]);
    let mut resolver = Resolver::new(&mut sockets);
    let ns = Ipv4Address::new(10, 0, 2, 3);
    resolver.configure(&mut sockets, &[ns]);
    for ms in [0, 999, 1000, 3000, 6999] {
        assert_eq!(resolver.resolve(&mut sockets, local(), HOST, ms), Ok(None));
    }
    assert_eq!(
        resolver.resolve(&mut sockets, local(), HOST, 7000),
        Err(DNS)
    );
    resolver.resolve(&mut sockets, local(), HOST, 8000).unwrap();
    resolver.configure(&mut sockets, &[IP]);
    assert!(resolver.pending.is_none());
    assert!(!sockets.get::<udp::Socket>(resolver.socket).is_open());
}

#[test]
fn rejects_a_disguised_tracker_across_an_isolated_link() {
    use smoltcp::{
        iface::{Config, Interface},
        phy::{Loopback, Medium},
        time::Instant,
        wire::{EthernetAddress, IpCidr},
    };
    let mut link = Loopback::new(Medium::Ethernet);
    let mut node = |last: u8| {
        let config = Config::new(EthernetAddress([2, 4, 0, 0, 0, last]).into());
        let mut iface = Interface::new(config, &mut link, Instant::ZERO);
        let ip = Ipv4Address::new(10, 0, 2, last);
        iface.update_ip_addrs(|ips| ips.push(IpCidr::new(ip.into(), 24)).unwrap());
        iface
    };
    let mut client = node(15);
    let mut service = node(3);
    let ns = Ipv4Address::new(10, 0, 2, 3);
    let mut sockets = SocketSet::new(vec![]);
    let mut local_server = SocketSet::new(vec![]);
    let mut resolver = Resolver::new(&mut sockets);
    resolver.configure(&mut sockets, &[ns]);
    let queue = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY], vec![0; 512]);
    let mut socket = udp::Socket::new(queue(), queue());
    socket.bind((ns, 53)).unwrap();
    let service_id = local_server.add(socket);
    let mut sent = false;
    for ms in (0..1000).step_by(10) {
        let now = Instant::from_millis(ms as i64);
        match resolver.resolve(&mut sockets, local(), HOST, ms) {
            Err(BLOCKED) if sent => return,
            other => assert_eq!(other, Ok(None)),
        }
        client.poll_egress(now, &mut link, &mut sockets);
        service.poll_ingress_single(now, &mut link, &mut local_server);
        let dns = local_server.get_mut::<udp::Socket>(service_id);
        if let Ok((wire, meta)) = dns.recv() {
            assert!(!sent);
            let mut answer = packet();
            assert_eq!(wire[4..], answer[4..]);
            answer[..2].copy_from_slice(&wire[..2]);
            let canonical = b"\x04logs\x0bdoubleclick\x03net\0";
            add(&mut answer, &START, 5, 50, canonical);
            add(&mut answer, canonical, 1, 80, &IP.octets());
            dns.send_slice(&answer, meta.endpoint).unwrap();
            sent = true;
        }
        service.poll_egress(now, &mut link, &mut local_server);
        client.poll_ingress_single(now, &mut link, &mut sockets);
    }
    panic!("Controlled DNS alias did not reach the tracker filter")
}

#[test]
fn reuses_only_approved_results_until_the_next_lease_or_navigation() {
    let mut sockets = SocketSet::new(vec![]);
    let mut resolver = Resolver::new(&mut sockets);
    let ns = Ipv4Address::new(10, 0, 2, 3);
    resolver.configure(&mut sockets, &[ns]);
    let valid = Answer { ip: IP, ttl: 20 };
    resolver.cached.store(HOST, &valid, 100);
    assert_eq!(
        resolver.resolve(&mut sockets, local(), HOST, 101),
        Ok(Some(IP))
    );
    assert!(resolver.pending.is_none());
    assert!(!sockets.get::<udp::Socket>(resolver.socket).is_open());
    assert_eq!(resolver.hits(), 1);
    let new_subnet = Ipv4Cidr::new(Ipv4Address::new(93, 184, 216, 11), 24);
    assert_eq!(
        resolver.resolve(&mut sockets, new_subnet, HOST, 102),
        Err(super::super::PEER)
    );
    resolver.configure(&mut sockets, &[Ipv4Address::new(10, 0, 2, 4)]);
    assert_eq!(resolver.hits(), 0);
    assert_eq!(resolver.resolve(&mut sockets, local(), HOST, 103), Ok(None));
    resolver.cancel(&mut sockets);
    resolver.cached.store(HOST, &valid, 200);
    resolver.forget();
    assert_eq!(resolver.resolve(&mut sockets, local(), HOST, 201), Ok(None));
}
