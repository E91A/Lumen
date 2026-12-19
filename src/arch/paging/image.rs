use super::{Boot, KernelTables, Table, NX, PAGE, WRITE};

pub(super) unsafe fn map(boot: &Boot, root: Table, pool: &mut KernelTables<'_>) {
    let len = boot.image_bytes;
    assert!((boot.image | len).is_multiple_of(PAGE));
    assert!(boot.image >= PAGE && boot.image + len <= 1 << 40);
    let read = |offset: usize| {
        assert!(offset + 4 <= len);
        ((boot.image + offset) as *const u32).read_unaligned() as usize
    };
    let pe = read(0x3c);
    assert_eq!(read(pe), 0x4550);
    let sections = read(pe + 4) >> 16;
    let first = pe + 24 + (read(pe + 20) & 65535);
    assert!(first + sections * 40 <= len);

    let mut cursor = 0;
    let mut span = |start: usize, end: usize, flags: u64| {
        if start == end {
            return;
        }
        let base = boot.image + start;
        root.ram(pool, base, end - start, flags);
        #[cfg(feature = "diagnostics")]
        verify(root, base, end - start, flags);
    };
    for i in 0..sections {
        let at = first + i * 40;
        let size = read(at + 8);
        let va = read(at + 12);
        let attr = read(at + 36);
        assert!(va >= cursor && va.is_multiple_of(PAGE) && va + size <= len);
        let execute = attr & 0x2000_0000 != 0;
        let write = attr & 0x8000_0000 != 0;
        let flags = (if write { WRITE } else { 0 }) | (if execute { 0 } else { NX });
        span(cursor, va, NX);
        cursor = (va + size).next_multiple_of(PAGE);
        span(va, cursor, flags);
    }
    span(cursor, len, NX);
    #[cfg(feature = "diagnostics")]
    crate::log!("TEST kernel-image=pass pages={}", len / PAGE);
}

#[cfg(feature = "diagnostics")]
fn verify(root: Table, base: usize, bytes: usize, flags: u64) {
    use super::{ADDRESS, LARGE, LARGE_BYTES, PRESENT, USER};
    let end = base + bytes;
    for address in (base..end).step_by(PAGE) {
        let mut table = root;
        for shift in [39, 30, 21, 12] {
            let entry = table.get((address >> shift) & 511);
            assert_ne!(entry & PRESENT, 0);
            if shift == 12 || entry & LARGE != 0 {
                let physical = if shift == 12 {
                    address
                } else {
                    assert_eq!(shift, 21);
                    let block = address & !(LARGE_BYTES - 1);
                    assert!(block >= base && block + LARGE_BYTES <= end);
                    block
                };
                assert_eq!(
                    entry & (ADDRESS | USER | WRITE | NX),
                    physical as u64 | flags
                );
                break;
            }
            table = Table((entry & ADDRESS) as *mut u64);
        }
    }
}
