use super::super::{peer, DNS};
use crate::{privacy, Result};
use smoltcp::wire::{
    DnsFlags, DnsOpcode, DnsPacket, DnsQueryType, DnsQuestion, DnsRcode, DnsRecord, DnsRecordData,
    DnsRepr, IpAddress, Ipv4Address, Ipv4Cidr,
};

const MAX_LABELS_BYTES: usize = 253;
const MAX_ALIASES: usize = 12;
const MAX_RECORDS: u16 = 64;
pub(super) const QUERY_CAPACITY: usize = 12 + MAX_LABELS_BYTES + 2 + 4;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Answer {
    pub ip: Ipv4Address,
    pub ttl: u32,
}

pub(super) fn query(host: &str, id: u16, output: &mut [u8; QUERY_CAPACITY]) -> Result<usize> {
    if host.len() > MAX_LABELS_BYTES {
        return Err(DNS);
    }
    let mut name = [0u8; MAX_LABELS_BYTES + 2];
    let mut pos = 0;
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(DNS);
        }
        name[pos] = label.len() as u8;
        pos += 1;
        name[pos..pos + label.len()].copy_from_slice(label.as_bytes());
        pos += label.len();
    }
    let request = DnsRepr {
        transaction_id: id,
        opcode: DnsOpcode::Query,
        flags: DnsFlags::RECURSION_DESIRED,
        question: DnsQuestion {
            name: &name[..=pos],
            type_: DnsQueryType::A,
        },
    };
    let n = request.buffer_len();
    let data = &mut output[..n];
    data.fill(0);
    request.emit(&mut DnsPacket::new_unchecked(data));
    Ok(n)
}

fn name<'a>(
    packet: &DnsPacket<&[u8]>,
    raw: &[u8],
    output: &'a mut [u8; MAX_LABELS_BYTES],
) -> Result<&'a str> {
    let mut n = 0;
    for label in packet.parse_name(raw) {
        let label = label.map_err(|_| DNS)?;
        let end = n + usize::from(n != 0) + label.len();
        if end > output.len()
            || !label
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(DNS);
        }
        if n > 0 {
            output[n] = b'.';
            n += 1;
        }
        output[n..end].copy_from_slice(label);
        n = end;
    }
    if n == 0 {
        return Err(DNS);
    }
    output[..n].make_ascii_lowercase();
    core::str::from_utf8(&output[..n]).map_err(|_| DNS)
}

fn exact_alias(mut data: &[u8]) -> bool {
    while let Some((&len, rest)) = data.split_first() {
        match len {
            0 => return rest.is_empty(),
            1..=63 if rest.len() >= len as usize => data = &rest[len as usize..],
            192..=255 => return rest.len() == 1,
            _ => return false,
        }
    }
    false
}

pub(super) fn response(
    bytes: &[u8],
    host: &str,
    id: u16,
    network: Ipv4Cidr,
) -> Result<Option<Answer>> {
    let Ok(packet) = DnsPacket::new_checked(bytes) else {
        return Ok(None);
    };
    let flags = packet.flags();
    if packet.transaction_id() != id
        || !flags.contains(DnsFlags::RESPONSE)
        || packet.opcode() != DnsOpcode::Query
        || packet.question_count() != 1
    {
        return Ok(None);
    }
    let Ok((answers, q)) = DnsQuestion::parse(packet.payload()) else {
        return Ok(None);
    };
    let mut owner = [0; MAX_LABELS_BYTES];
    if q.type_ != DnsQueryType::A || name(&packet, q.name, &mut owner).ok() != Some(host) {
        return Ok(None);
    }
    let count = packet.answer_record_count();
    if flags.contains(DnsFlags::TRUNCATED)
        || packet.rcode() != DnsRcode::NoError
        || count == 0
        || count > MAX_RECORDS
    {
        return Err(DNS);
    }
    let mut alias = [0; MAX_LABELS_BYTES];
    let mut wanted = host;
    let mut ttl = u32::MAX;
    for _ in 0..=MAX_ALIASES {
        let mut next = None;
        let mut address = None;
        let mut records = answers;
        for _ in 0..count {
            let (tail, record) = DnsRecord::parse(records).map_err(|_| DNS)?;
            records = tail;
            if name(&packet, record.name, &mut owner)? != wanted {
                continue;
            }
            ttl = ttl.min(if record.ttl > i32::MAX as u32 {
                0
            } else {
                record.ttl
            });
            match record.data {
                DnsRecordData::A(ip) => {
                    peer(network, &[IpAddress::Ipv4(ip)])?;
                    address.get_or_insert(ip);
                }
                DnsRecordData::Cname(target) => {
                    if next.is_some() || !exact_alias(target) {
                        return Err(DNS);
                    }
                    next = Some(target);
                }
                _ => (),
            }
        }
        match (address, next) {
            (Some(ip), None) => return Ok(Some(Answer { ip, ttl })),
            (None, Some(target)) => {
                wanted = name(&packet, target, &mut alias)?;
                privacy::guard_host(wanted)?;
            }
            _ => return Err(DNS),
        }
    }
    Err(DNS)
}
