use super::*;

const RED: &[u8] =
    b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0;";

#[test]
fn rejects_partial_records_and_oversized_frames() {
    let image = decode(RED).unwrap();
    assert_eq!(image.samples, [255, 0, 0, 255]);
    for end in 0..RED.len() {
        assert!(decode(&RED[..end]).is_none());
    }
    for (offset, byte) in [
        (0, 0),
        (7, 32),
        (9, 64),
        (10, 0),
        (19, 0),
        (20, 1),
        (24, 2),
        (26, 0),
        (29, 1),
        (29, 9),
        (31, 0x54),
        (32, 0),
    ] {
        let mut data = RED.to_vec();
        data[offset] = byte;
        assert!(decode(&data).is_none(), "offset {offset}");
    }
}

#[test]
fn recognizes_local_tables_transparency_and_split_image_blocks() {
    let mut data=b"GIF87a\x02\0\x02\0\0\0\0!\xfe\x03abc\0!\xf9\x04\x01\0\0\x01\0,\x01\0\0\0\x01\0\x01\0\x80\x22\x88\x99\0\0\0\x02\x01\x44\x01\x01\0;".to_vec();
    let frame = decode(&data).unwrap();
    assert_eq!(frame.samples[4..8], [0x22, 0x88, 0x99, 255]);
    assert!(frame.samples[8..].iter().all(|n| *n == 0));
    data[26] = 0;
    assert!(decode(&data).unwrap().samples.iter().all(|n| *n == 0));
}

#[test]
fn interlaced_rows_land_in_display_order() {
    let mut data = RED[..29].to_vec();
    data[8] = 5;
    data[26] = 5;
    data[28] = 0x40;
    let codes = [4u32, 0, 4, 0, 4, 1, 4, 1, 4, 0, 5];
    let packed = codes
        .iter()
        .enumerate()
        .fold(0u64, |acc, (i, &c)| acc | (u64::from(c) << (i * 3)));
    data.extend_from_slice(&[2, 5]);
    data.extend_from_slice(&packed.to_le_bytes()[..5]);
    data.extend_from_slice(&[0, 0x3b]);
    let frame = decode(&data).unwrap();
    let reds = frame
        .samples
        .chunks_exact(4)
        .map(|p| p[0])
        .collect::<Vec<_>>();
    assert_eq!(reds, [255, 0, 0, 255, 255]);
}

#[test]
fn first_frame_has_an_exact_output_limit() {
    let mut data = RED[..30].to_vec();
    data.extend_from_slice(&[2, 4, 0x51, 0, 0x3b]);
    assert!(decode(&data).is_none());
    let mut multi = RED[..RED.len() - 1].to_vec();
    multi.extend_from_slice(&RED[19..]);
    assert_eq!(decode(&multi).unwrap().samples, [255, 0, 0, 255]);
}
