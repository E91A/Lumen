use super::{arena::Arena, io, network::Link};
use lumen::compat::{
    catalog::{Attachment, Catalog, MAX_ATTACHMENTS},
    App,
};
use lumen::desktop::games::Clients;

const SELECT: u16 = 0x510;
const DATA: u16 = 0x511;
const FILE_DIRECTORY: u16 = 0x19;
const ENTRY_SIZE: usize = 64;
const DIRECTORY_LIMIT: usize = 512;

fn read(out: &mut [u8]) {
    for byte in out {
        *byte = io::read(DATA);
    }
}

pub struct Startup {
    pub apps: Catalog,
    pub bridge: Link,
    pub game_clients: Clients,
}

pub fn catalog(arena: &mut Arena, builtins: &[App]) -> Startup {
    let mut startup = Startup {
        apps: Catalog::new(builtins),
        bridge: Link::Native,
        game_clients: Clients::default(),
    };
    if !io::emulated() {
        return startup;
    }
    io::write16(SELECT, FILE_DIRECTORY);
    let mut count = [0; 4];
    read(&mut count);
    let count = u32::from_be_bytes(count) as usize;
    if !(1..=DIRECTORY_LIMIT).contains(&count) {
        return startup;
    }
    let directory = arena.bytes(count * ENTRY_SIZE);
    read(directory);
    let mut attached = 0;
    let mut attempts = 0;
    let apps = &mut startup.apps;
    for entry in directory.chunks_exact(ENTRY_SIZE) {
        if entry[..4] == 1u32.to_be_bytes() {
            let selector = u16::from_be_bytes([entry[4], entry[5]]);
            if !(0x20..0x4000).contains(&selector) {
                continue;
            }
            if entry[8..].starts_with(b"opt/lumen/web\0") {
                io::write16(SELECT, selector);
                startup.bridge = match io::read(DATA) {
                    b'1' => Link::Serial,
                    b'2' => Link::Ethernet,
                    _ => Link::Native,
                };
            } else if entry[8..].starts_with(b"opt/lumen/games\0") {
                io::write16(SELECT, selector);
                startup.game_clients = Clients::decode(io::read(DATA));
            }
            continue;
        }
        let Some(file) = Attachment::from_entry(entry) else {
            continue;
        };
        if attempts >= MAX_ATTACHMENTS || !apps.available(file.name) {
            continue;
        }

        attempts += 1;
        let Some(data) = arena.attachment(file.size) else {
            crate::log!("GUARD attachment exceeds available memory");
            continue;
        };
        io::write16(SELECT, file.selector);
        read(&mut data[..file.size]);
        match App::from_attachment(file.name, data, file.size) {
            Ok(app) => {
                if apps.insert(app) {
                    attached += 1;
                }
            }
            Err(unused) => {
                arena.release(unused);
                crate::log!("GUARD rejected damaged attachment");
            }
        }
    }
    crate::log!("CATALOG builtins={} attached={}", builtins.len(), attached);
    startup
}
