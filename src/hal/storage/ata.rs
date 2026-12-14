use lumen::fixed::Text;

pub(super) struct Identity {
    pub model: Text<40>,
    pub serial: Text<20>,
    pub blocks: u64,
    pub lba48: bool,
}

fn text<const N: usize>(data: &[u8]) -> Text<N> {
    let mut buffer = [b' '; N];
    for (out, word) in buffer.chunks_exact_mut(2).zip(data.chunks_exact(2)) {
        out[0] = word[1];
        out[1] = word[0];
    }
    for ch in &mut buffer {
        if !ch.is_ascii_graphic() {
            *ch = b' ';
        }
    }
    Text::from_str_lossy(core::str::from_utf8(&buffer).unwrap_or("").trim())
}

pub(super) fn identify(bytes: &[u8; 512]) -> Option<Identity> {
    let word = |i: usize| u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]);
    if word(0) & 0x8000 != 0 || word(49) & 0x200 == 0 {
        return None;
    }
    if word(106) & 0xd000 == 0x5000 && (word(117) != 256 || word(118) != 0) {
        return None;
    }
    let lba48 = word(83) & 0xc400 == 0x4400;
    let blocks = if lba48 {
        u64::from_le_bytes(bytes[200..208].try_into().ok()?)
    } else {
        u32::from_le_bytes(bytes[120..124].try_into().ok()?) as u64
    };
    if blocks == 0 || blocks > if lba48 { 1 << 48 } else { 1 << 28 } {
        return None;
    }
    Some(Identity {
        model: text(&bytes[54..94]),
        serial: text(&bytes[20..40]),
        blocks,
        lba48,
    })
}
