use super::*;

#[test]
fn disk_batches_stay_within_the_bounce_buffer() {
    let mut disk = BiosDisk::new(0x80, None);
    let mut requests = Vec::new();
    let mut out = vec![0; SECTOR * 256];
    assert!(disk.transfer(34, &mut out, |lba, count, skip, dst| {
        assert_eq!(skip, 0);
        assert_eq!(dst.len(), count as usize * SECTOR);
        requests.push((lba, count));
        true
    }));
    assert_eq!(requests, [(34, 127), (161, 127), (288, 2)]);
}

#[test]
fn unaligned_optical_reads_skip_only_the_leading_sectors() {
    let mut disk = BiosDisk::new(0xe0, Some(88));
    let mut out = vec![0; 126 * SECTOR];
    let mut requests = Vec::new();
    assert!(disk.transfer(7, &mut out, |lba, count, skip, dst| {
        assert!(skip + dst.len() <= count as usize * 2048);
        requests.push((lba, count, skip, dst.len()));
        for (i, sector) in dst.chunks_exact_mut(SECTOR).enumerate() {
            sector.fill(((lba - 88) as usize * 4 + skip / SECTOR + i) as u8);
        }
        true
    }));
    assert_eq!(
        requests,
        [(89, 31, 3 * SECTOR, 121 * SECTOR), (120, 2, 0, 5 * SECTOR)]
    );
    for (i, sector) in out.chunks_exact(SECTOR).enumerate() {
        assert_eq!(sector, [(7 + i) as u8; SECTOR]);
    }
}

#[test]
fn retries_reduce_the_transfer_before_advancing() {
    let mut disk = BiosDisk::new(0x80, None);
    let mut out = [0; 8 * SECTOR];
    let mut requests = Vec::new();
    assert!(disk.transfer(10, &mut out, |lba, count, _, _| {
        requests.push((lba, count));
        count <= 2
    }));
    assert_eq!(
        requests,
        [(10, 8), (10, 4), (10, 2), (12, 2), (14, 2), (16, 2)]
    );
    assert!(!disk.transfer(10, &mut out, |_, _, _, _| false));
}

#[test]
fn invalid_sector_ranges_do_not_touch_firmware() {
    let mut disk = BiosDisk::new(0x80, None);
    for (lba, bytes) in [(0, 0), (0, SECTOR - 1), (u64::MAX, SECTOR)] {
        assert!(!disk.transfer(lba, &mut vec![0; bytes], |_, _, _, _| panic!()));
    }
}
