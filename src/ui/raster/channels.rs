const CHANNELS: u64 = 0x00ff_00ff_00ff;

#[inline]
pub(super) fn separate(color: u32) -> u64 {
    let c = u64::from(color);
    (c | c << 24) & CHANNELS
}

#[inline]
pub(super) fn join(value: u64) -> u32 {
    (value | value >> 24) as u32
}

#[inline]
pub(super) fn amount(weight: u8) -> u16 {
    u16::from(weight) + u16::from(weight == 255)
}

#[inline]
pub(super) fn reduce(value: u64) -> u64 {
    (value >> 8) & CHANNELS
}

#[inline]
pub(super) fn mix(left: u64, right: u64, weight: u16) -> u64 {
    reduce(left * (256 - u64::from(weight)) + right * u64::from(weight))
}
