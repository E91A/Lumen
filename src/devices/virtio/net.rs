use crate::transport::ethernet::FRAME;

pub const HEADER: usize = 12;
pub const SLOT: usize = (HEADER + FRAME).next_multiple_of(64);

pub fn payload(used: usize, flags: u8, segmentation: u8, buffers: u16) -> Option<usize> {
    let len = used.checked_sub(HEADER)?;
    if !(14..=FRAME).contains(&len) || flags != 0 || segmentation != 0 || buffers > 1 {
        return None;
    }
    Some(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_frames_fit_in_the_receive_slot() {
        for size in [
            0,
            HEADER - 1,
            HEADER,
            HEADER + 13,
            HEADER + FRAME + 1,
            SLOT,
            usize::MAX,
        ] {
            assert_eq!(payload(size, 0, 0, 1), None);
        }
        for size in [14, 60, 128, FRAME] {
            assert_eq!(payload(size + HEADER, 0, 0, 1), Some(size));
            assert_eq!(payload(size + HEADER, 0, 0, 0), Some(size));
        }
    }

    #[test]
    fn rejects_offloads_and_split_receive_buffers() {
        for (flags, gso, buffers) in [(1, 0, 1), (2, 0, 1), (0, 1, 1), (0, 0, 2), (0, 0, u16::MAX)]
        {
            assert_eq!(payload(HEADER + FRAME, flags, gso, buffers), None);
        }
    }
}
