use lumen::compat::{
    api::Api,
    memory::{Access, Space, GATES, HEAP, PAGE, SIZE, STACK},
    pe::{self, Error},
};

const PE: usize = 0x80;
const OPT: usize = PE + 24;
const TEXT: usize = OPT + 240;
const BASE: u64 = 0x140000000;

fn u16_at(b: &mut [u8], pos: usize, v: u16) {
    b[pos..pos + 2].copy_from_slice(&v.to_le_bytes());
}

fn u32_at(b: &mut [u8], pos: usize, v: u32) {
    b[pos..pos + 4].copy_from_slice(&v.to_le_bytes());
}

fn minimal() -> Vec<u8> {
    let mut b = vec![0; 1024];
    b[0..2].copy_from_slice(b"MZ");
    u32_at(&mut b, 60, PE as u32);
    b[PE..PE + 4].copy_from_slice(b"PE\0\0");
    for (pos, value) in [
        (PE + 4, 0x8664),
        (PE + 6, 1),
        (PE + 20, 240),
        (PE + 22, 0x22),
        (OPT, 0x20b),
        (OPT + 68, 3),
    ] {
        u16_at(&mut b, pos, value);
    }
    b[OPT + 24..OPT + 32].copy_from_slice(&BASE.to_le_bytes());
    for (pos, value) in [
        (OPT + 16, 4096),
        (OPT + 32, 4096),
        (OPT + 36, 512),
        (OPT + 56, 8192),
        (OPT + 60, 512),
        (OPT + 108, 16),
        (TEXT + 8, 512),
        (TEXT + 12, 4096),
        (TEXT + 16, 512),
        (TEXT + 20, 512),
        (TEXT + 36, 0x60000020),
    ] {
        u32_at(&mut b, pos, value);
    }
    b
}

#[test]
fn loader_checks_entry_page_and_stack_abi() {
    let mut bytes = vec![0; SIZE];
    let mut m = Space::new(&mut bytes);
    let image = pe::load(&mut m, &minimal(), "demo.exe --ok", 0).unwrap();
    assert_eq!(image.entry, BASE + 4096);
    assert_eq!(image.stack % 16, 8);
    assert_eq!(m.access(0), Access::Read);
    assert_eq!(m.access(PAGE), Access::Code);
    assert_eq!(m.access(GATES), Access::Code);
    assert_eq!(m.access(STACK - 1), Access::None);
    assert_eq!(m.access(STACK), Access::Data);
    assert_eq!(m.access(HEAP), Access::Data);
    assert_eq!(
        image.imports.resolve(Api::ExitProcess as u64),
        Some(Api::ExitProcess)
    );
    assert_eq!(image.imports.resolve(Api::CreateFileA as u64), None);
    assert_eq!(image.imports.resolve(u64::MAX), None);
}

#[test]
fn failure_revokes_any_prior_mapping() {
    let mut bytes = vec![0; SIZE];
    let mut m = Space::new(&mut bytes);
    pe::load(&mut m, &minimal(), "", 0).unwrap();
    for (offset, value, expected) in [
        (TEXT + 36, 0xe0000020, Error::WriteExecute),
        (TEXT + 36, 0x40000040, Error::Entry),
        (OPT + 16, 0, Error::Entry),
        (TEXT + 12, 0, Error::Layout),
        (TEXT + 20, u32::MAX, Error::Truncated),
        (OPT + 108, 40, Error::Layout),
        (OPT + 56, u32::MAX, Error::Layout),
        (OPT + 120, 4096, Error::Layout),
    ] {
        let mut b = minimal();
        u32_at(&mut b, offset, value);
        assert_eq!(pe::load(&mut m, &b, "", 0), Err(expected));
        assert_eq!(m.access(PAGE), Access::None);
    }
}

#[test]
fn truncated_files_and_single_byte_header_changes_never_panic() {
    let mut bytes = vec![0; SIZE];
    let mut m = Space::new(&mut bytes);
    let mut b = minimal();
    for len in 0..b.len() {
        assert!(pe::load(&mut m, &b[..len], "", 0).is_err());
    }
    for i in 0..512 {
        b[i] ^= 0xff;
        let _ = pe::load(&mut m, &b, "", 0);
        b[i] ^= 0xff;
    }
}

#[test]
fn dir64_relocation_moves_pointers_and_checks_block_sizes() {
    let mut b = minimal();
    u32_at(&mut b, OPT + 112 + 5 * 8, 0x1100);
    u32_at(&mut b, OPT + 116 + 5 * 8, 12);
    u32_at(&mut b, 0x300, 4096);
    u32_at(&mut b, 0x304, 12);
    u16_at(&mut b, 0x308, 0xa008);
    b[520..528].copy_from_slice(&(BASE + 9).to_le_bytes());
    let mut bytes = vec![0; SIZE];
    let mut m = Space::new(&mut bytes);
    let image = pe::load(&mut m, &b, "", 3).unwrap();
    assert!(image.relocated);
    assert_eq!(m.base(), BASE + 0x30000);
    assert_eq!(m.read_u64(m.at(4104)), Some(m.base() + 9));
    u32_at(&mut b, 0x304, 0);
    assert_eq!(pe::load(&mut m, &b, "", 3), Err(Error::Relocation));
}

#[test]
fn drivers_and_native_images_are_never_treated_as_user_applications() {
    let mut buffer = vec![0; SIZE];
    let mut m = Space::new(&mut buffer);
    for (field, flag) in [(OPT + 68, 1), (PE + 22, 0x1022), (OPT + 70, 0x2000)] {
        let mut file = minimal();
        u16_at(&mut file, field, flag);
        assert_eq!(pe::architecture(&file), Err(Error::Driver));
        assert_eq!(
            pe::load(&mut m, &file, "renamed.exe", 0),
            Err(Error::Driver)
        );
        assert_eq!(m.access(PAGE), Access::None);
    }
}

#[test]
fn inspection_returns_only_metadata_and_revokes_all_access() {
    let mut storage = vec![0; SIZE];
    let mut space = Space::new(&mut storage);
    let file = minimal();
    let info = pe::inspect(&mut space, &file).unwrap();
    assert_eq!(info.services, 1);
    assert_eq!(space.base(), 0);
    assert!(space.mapping().1.next().is_none());
    assert_eq!(pe::inspect(&mut space, b"bad"), Err(Error::Signature));
    assert!(space.mapping().1.next().is_none());
}

fn second_section(flags: u32) -> Vec<u8> {
    let mut image = minimal();
    image.resize(1536, 0);
    u16_at(&mut image, PE + 6, 2);
    u32_at(&mut image, OPT + 56, 12288);
    for (pos, value) in [(8, 512), (12, 8192), (16, 512), (20, 1024), (36, flags)] {
        u32_at(&mut image, TEXT + 40 + pos, value);
    }
    image
}

#[test]
fn string_resources_are_read_only_and_destination_capacity_is_in_characters() {
    use lumen::compat::broker::{Arguments, Broker, Effect};
    let mut pe = second_section(0x40000040);
    u32_at(&mut pe, OPT + 128, 8192);
    u32_at(&mut pe, OPT + 132, 512);
    for (index, id) in [6, 13, 1033].into_iter().enumerate() {
        let pos = 1024 + 24 * index;
        u16_at(&mut pe, pos + 14, 1);
        u32_at(&mut pe, pos + 16, id);
        let link = 24 * (index + 1) as u32;
        u32_at(
            &mut pe,
            pos + 20,
            if index == 2 { link } else { 0x80000000 | link },
        );
    }
    u32_at(&mut pe, 1024 + 72, 8192 + 96);
    u32_at(&mut pe, 1024 + 76, 48);
    pe[1138..1146].copy_from_slice(b"\x03\0Y\0e\0s\0");
    let mut bytes = vec![0; SIZE];
    let mut m = Space::new(&mut bytes);
    pe::load(&mut m, &pe, "", 0).unwrap();
    let mut broker = Broker::default();
    let call = |broker: &mut Broker, m: &mut Space<'_>, api, registers| match broker.dispatch(
        m,
        api,
        Arguments {
            registers,
            ..Arguments::default()
        },
        0,
        1,
    ) {
        Effect::Return(value) => value,
        other => panic!("Unexpected resource response {other:?}"),
    };
    let slot = m.at(HEAP);
    let res = call(&mut broker, &mut m, Api::FindResourceW, [BASE, 13, 6, 0]);
    assert_eq!(res, BASE + 8192 + 72);
    assert_eq!(
        call(&mut broker, &mut m, Api::SizeofResource, [0, res, 0, 0]),
        48
    );
    let data = call(&mut broker, &mut m, Api::LoadResource, [0, res, 0, 0]);
    assert_eq!(data, BASE + 8192 + 96);
    assert_eq!(
        call(&mut broker, &mut m, Api::LockResource, [data, 0, 0, 0]),
        data
    );
    assert_eq!(
        call(&mut broker, &mut m, Api::LockResource, [slot, 0, 0, 0]),
        0
    );
    assert_eq!(
        call(&mut broker, &mut m, Api::LoadStringW, [BASE, 201, slot, 0]),
        3
    );
    assert_eq!(m.read_u64(slot), Some(data + 20));
    assert_eq!(
        call(&mut broker, &mut m, Api::LoadStringW, [0, 201, slot, 3]),
        2
    );
    assert_eq!(m.read(slot, 6).unwrap(), b"Y\0e\0\0\0");
    assert_eq!(
        call(&mut broker, &mut m, Api::LoadStringA, [0, 201, slot, 4]),
        3
    );
    assert_eq!(m.read(slot, 4).unwrap(), b"Yes\0");
    assert_eq!(
        call(&mut broker, &mut m, Api::LoadStringA, [0, 201, data, 4]),
        0
    );
    assert_eq!(
        call(
            &mut broker,
            &mut m,
            Api::LoadStringW,
            [BASE + 1, 201, slot, 4]
        ),
        0
    );
    pe::load(&mut m, &minimal(), "", 0).unwrap();
    assert_eq!(
        call(&mut broker, &mut m, Api::LoadResource, [0, res, 0, 0]),
        0
    );
}

fn thread_image() -> Vec<u8> {
    let mut image = second_section(0xc0000040);
    u32_at(&mut image, OPT + 112 + 9 * 8, 8192);
    u32_at(&mut image, OPT + 116 + 9 * 8, 40);
    for (offset, addr) in [
        (0, 0x2080),
        (8, 0x2084),
        (16, 0x2030),
        (24, 0x2040),
        (64, 0x1010),
    ] {
        image[1024 + offset..1032 + offset].copy_from_slice(&(BASE + addr).to_le_bytes());
    }
    u32_at(&mut image, 1056, 128);
    u32_at(&mut image, 1072, u32::MAX);
    u32_at(&mut image, 1152, 41);
    image
}

#[test]
fn static_thread_template_is_private_zero_filled_and_precedes_entry() {
    use lumen::compat::{
        abi::Abi,
        broker::callbacks::{Callbacks, Next},
        memory::{THREAD, TLS_ARRAY, TLS_DATA},
    };
    let mut bytes = vec![0; SIZE];
    let mut m = Space::new(&mut bytes);
    let image = pe::load(&mut m, &thread_image(), "", 0).unwrap();
    assert_eq!(m.read_u64(m.at(THREAD + 0x58)), Some(m.at(TLS_ARRAY)));
    assert_eq!(m.read_u64(m.at(TLS_ARRAY)), Some(m.at(TLS_DATA)));
    assert_eq!(m.read_u32(BASE + 0x2030), Some(0));
    assert_eq!(m.read_u32(m.at(TLS_DATA)), Some(41));
    assert!(m
        .read(m.at(TLS_DATA + 4), 128)
        .unwrap()
        .iter()
        .all(|b| *b == 0));
    m.write(m.at(TLS_DATA), &42u32.to_le_bytes()).unwrap();
    assert_eq!(m.read_u32(BASE + 0x2080), Some(41));
    assert_eq!(image.thread_callbacks.entries(), &[BASE + 0x1010]);
    for exit in [None, Some(12)] {
        let mut queue = Callbacks::module(&m, &image.thread_callbacks, exit).unwrap();
        let Some(Next::Enter {
            instruction,
            stack,
            args,
        }) = queue.resume(&mut m, Abi::X64, image.stack, 0)
        else {
            panic!()
        };
        assert_eq!(instruction, BASE + 0x1010);
        assert!(stack < image.stack && stack % 16 == 8);
        assert_eq!(args[0], BASE);
        assert_eq!(args[1], u64::from(exit.is_none()));
        assert_eq!(
            queue.resume(&mut m, Abi::X64, image.stack, 0),
            Some(exit.map(Next::Exit).unwrap_or(Next::Return(0)))
        );
    }
    pe::load(&mut m, &thread_image(), "", 0).unwrap();
    assert_eq!(m.read_u32(m.at(TLS_DATA)), Some(41));
}

#[test]
fn thread_metadata_cannot_reference_the_stack_gates_or_heap() {
    let mut bytes = vec![0; SIZE];
    let mut m = Space::new(&mut bytes);
    for (pos, value) in [
        (0, BASE + 0x2090),
        (8, u64::MAX),
        (16, BASE + 0x1000),
        (16, BASE + HEAP as u64),
        (24, u64::MAX),
        (64, BASE + GATES as u64),
        (64, BASE + STACK as u64),
        (32, 65536),
    ] {
        let mut pe = thread_image();
        pe[1024 + pos..1032 + pos].copy_from_slice(&value.to_le_bytes());
        assert_eq!(pe::load(&mut m, &pe, "", 0), Err(Error::ThreadLocal));
        assert_eq!(m.access(PAGE), Access::None);
    }
}
