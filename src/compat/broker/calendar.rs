use super::{Arguments, Result, WinError};
use crate::compat::{abi::Abi, api::Api, legacy, memory::Space};

fn split(epoch: u64) -> Result<[i32; 9]> {
    if epoch > 253_402_300_799 {
        return Err(WinError::Parameter);
    }
    let mut days = (epoch / 86400) as i32;
    let weekday = (days + 4) % 7;

    let mut year = 1970 + days / 146097 * 400;
    days %= 146097;
    let leap = |year: i32| year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    loop {
        let count = 365 + i32::from(leap(year));
        if days < count {
            break;
        }
        year += 1;
        days -= count;
    }
    let yday = days;
    let mut month = 0;
    for count in [
        31,
        28 + i32::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < count {
            break;
        }
        days -= count;
        month += 1;
    }
    Ok([
        (epoch % 60) as i32,
        (epoch / 60 % 60) as i32,
        (epoch / 3600 % 24) as i32,
        days + 1,
        month,
        year - 1900,
        weekday,
        yday,
        0,
    ])
}

pub(super) fn call(
    mem: &mut Space<'_>,
    api: Api,
    args: Arguments,
    origin: Option<(u64, u64)>,
    ms: u64,
) -> Result<u64> {
    let ptr = args.registers[0];
    let large = matches!(api, Api::Time64 | Api::Localtime64) || args.abi == Abi::X64;
    if matches!(api, Api::Time32 | Api::Time64) {
        let (epoch, start) = origin.ok_or(WinError::Parameter)?;
        let now = epoch
            .checked_add(ms.saturating_sub(start) / 1000)
            .ok_or(WinError::Parameter)?;
        if !large && now > i32::MAX as u64 {
            return Err(WinError::Parameter);
        }
        if ptr != 0 {
            mem.write(ptr, &now.to_le_bytes()[..if large { 8 } else { 4 }])
                .ok_or(WinError::BadPointer)?;
        }
        return Ok(now);
    }
    let seconds = if large {
        mem.read_u64(ptr)
    } else {
        mem.read_u32(ptr).map(|n| (n as i32 as i64) as u64)
    }
    .ok_or(WinError::BadPointer)?;
    let tm = split(seconds)?;
    let mut raw = [0; 36];
    for (field, chunk) in tm.into_iter().zip(raw.chunks_exact_mut(4)) {
        chunk.copy_from_slice(&field.to_le_bytes());
    }
    let addr = mem.at(legacy::LOCALTIME);
    mem.write(addr, &raw).ok_or(WinError::BadPointer)?;
    Ok(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_years_in_utc_and_extremes() {
        assert_eq!(split(0), Ok([0, 0, 0, 1, 0, 70, 4, 0, 0]));
        assert_eq!(split(951_782_400), Ok([0, 0, 0, 29, 1, 100, 2, 59, 0]));
        assert_eq!(
            split(253_402_300_799),
            Ok([59, 59, 23, 31, 11, 8099, 5, 364, 0])
        );
        assert!(split(u64::MAX).is_err());
    }
}
