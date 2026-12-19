//! Optional plain-text boot menu configuration (`\EFI\LUMEN\BOOT.CFG`).

pub const MAX_CUSTOM_ENTRIES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedStr<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Default for FixedStr<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> FixedStr<N> {
    pub const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    pub fn from_text(s: &str) -> Self {
        let mut out = Self::new();
        out.push_str(s);
        out
    }

    pub fn push_str(&mut self, s: &str) {
        for &b in s.as_bytes() {
            if self.len >= N {
                break;
            }
            if b.is_ascii() && (0x20..=0x7e).contains(&b) {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
    }

    pub fn push_u64(&mut self, mut value: u64) {
        if value == 0 {
            self.push_str("0");
            return;
        }
        let mut tmp = [0u8; 20];
        let mut n = 0;
        while value > 0 {
            tmp[n] = b'0' + (value % 10) as u8;
            value /= 10;
            n += 1;
        }
        for i in (0..n).rev() {
            if self.len < N {
                self.buf[self.len] = tmp[i];
                self.len += 1;
            }
        }
    }

    pub fn push_hex_u8(&mut self, value: u8) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        if self.len + 2 <= N {
            self.buf[self.len] = HEX[(value >> 4) as usize];
            self.buf[self.len + 1] = HEX[(value & 0xf) as usize];
            self.len += 2;
        }
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomTarget {
    UefiPath(FixedStr<64>),
    BiosVbr { drive: u8, lba: u64 },
    BiosMbr { drive: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomEntry {
    pub label: FixedStr<48>,
    pub target: CustomTarget,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BootConfig {
    pub timeout: Option<u8>,
    pub default_entry: Option<usize>,
    pub french_kbd: Option<bool>,
    pub entries: [Option<CustomEntry>; MAX_CUSTOM_ENTRIES],
    pub entry_count: usize,
}

fn parse_u64(s: &str) -> Option<u64> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<u64>().ok()
    }
}

impl BootConfig {
    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            if key.eq_ignore_ascii_case("timeout") {
                if let Some(n) = parse_u64(val) {
                    cfg.timeout = Some(n.min(60) as u8);
                }
            } else if key.eq_ignore_ascii_case("default") {
                if let Some(n) = parse_u64(val) {
                    cfg.default_entry = Some((n as usize).min(15));
                }
            } else if key.eq_ignore_ascii_case("keyboard") {
                if val.eq_ignore_ascii_case("fr") || val.eq_ignore_ascii_case("azerty") {
                    cfg.french_kbd = Some(true);
                } else if val.eq_ignore_ascii_case("us") || val.eq_ignore_ascii_case("en") {
                    cfg.french_kbd = Some(false);
                }
            } else if key.eq_ignore_ascii_case("entry") && cfg.entry_count < MAX_CUSTOM_ENTRIES {
                let Some((label, spec)) = val.split_once('|') else {
                    continue;
                };
                let label = FixedStr::from_text(label.trim());
                let spec = spec.trim();
                if label.is_empty() || spec.is_empty() {
                    continue;
                }
                let target = if let Some(rest) = spec.strip_prefix("bios:") {
                    let Some((drv, lba)) = rest.split_once(':') else {
                        continue;
                    };
                    let (Some(d), Some(l)) = (parse_u64(drv), parse_u64(lba)) else {
                        continue;
                    };
                    if d > 0xff {
                        continue;
                    }
                    CustomTarget::BiosVbr {
                        drive: d as u8,
                        lba: l,
                    }
                } else if let Some(drv) = spec.strip_prefix("bios-mbr:") {
                    let Some(d) = parse_u64(drv) else {
                        continue;
                    };
                    if d > 0xff {
                        continue;
                    }
                    CustomTarget::BiosMbr { drive: d as u8 }
                } else if spec.starts_with('\\') {
                    CustomTarget::UefiPath(FixedStr::from_text(spec))
                } else {
                    continue;
                };
                cfg.entries[cfg.entry_count] = Some(CustomEntry { label, target });
                cfg.entry_count += 1;
            }
        }
        cfg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timeout_keyboard_and_chainload_entries() {
        let cfg = BootConfig::parse(
            "# Lumen boot config\n\
             timeout = 8\n\
             default = 1\n\
             keyboard = fr\n\
             entry = Windows 11 | \\EFI\\Microsoft\\Boot\\bootmgfw.efi\n\
             entry = Linux BIOS | bios:0x80:2048\n\
             entry = Second Disk | bios-mbr:0x81\n",
        );
        assert_eq!(cfg.timeout, Some(8));
        assert_eq!(cfg.default_entry, Some(1));
        assert_eq!(cfg.french_kbd, Some(true));
        assert_eq!(cfg.entry_count, 3);
        assert_eq!(
            cfg.entries[0].unwrap().target,
            CustomTarget::UefiPath(FixedStr::from_text(r"\EFI\Microsoft\Boot\bootmgfw.efi"))
        );
        assert_eq!(
            cfg.entries[1].unwrap().target,
            CustomTarget::BiosVbr {
                drive: 0x80,
                lba: 2048
            }
        );
        assert_eq!(
            cfg.entries[2].unwrap().target,
            CustomTarget::BiosMbr { drive: 0x81 }
        );
    }
}
