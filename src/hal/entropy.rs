pub fn random<const N: usize>() -> Option<[u8; N]> {
    let mut result = [0; N];
    getrandom::fill(&mut result).ok()?;
    let mut previous = None;
    for chunk in result.chunks_exact(8) {
        let word = u64::from_le_bytes(chunk.try_into().ok()?);
        if matches!(word, 0 | u64::MAX) || previous == Some(word) {
            return None;
        }
        previous = Some(word);
    }
    Some(result)
}

pub fn id() -> Option<[u8; 16]> {
    let mut guid = random::<16>()?;
    guid[7] = (guid[7] & 0x0f) | 0x40;
    guid[8] = (guid[8] & 0x3f) | 0x80;
    Some(guid)
}
