use lumen::{
    profile::{
        vault::{self, Block, Error, Vault, MEMORY_KIB, SLOT_SECTORS},
        Profile,
    },
    storage::{self, Device, DATA, SECTOR},
};

struct Memory {
    region: Vec<u8>,
    interrupt: bool,
}
impl Memory {
    fn new() -> Self {
        Self {
            region: vec![0; 2 * SLOT_SECTORS as usize * SECTOR],
            interrupt: false,
        }
    }

    fn offset(&self, lba: u64, len: usize) -> storage::Result<usize> {
        storage::transfer(self.sectors(), lba, len)?;
        Ok(lba.checked_sub(DATA).ok_or(storage::Error::Size)? as usize * SECTOR)
    }
}
impl Device for Memory {
    fn sectors(&self) -> u64 {
        DATA + (self.region.len() / SECTOR) as u64
    }

    fn read(&mut self, lba: u64, bytes: &mut [u8]) -> storage::Result<()> {
        let at = self.offset(lba, bytes.len())?;
        bytes.copy_from_slice(&self.region[at..at + bytes.len()]);
        Ok(())
    }

    fn write(&mut self, lba: u64, bytes: &[u8]) -> storage::Result<()> {
        if self.interrupt && bytes.len() == SECTOR {
            return Err(storage::Error::Write);
        }
        let at = self.offset(lba, bytes.len())?;
        self.region[at..at + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    fn flush(&mut self) -> storage::Result<()> {
        Ok(())
    }
}

#[test]
fn sealed_storage_uses_no_external_accounts_and_recovers_the_last_complete_save() {
    let mut device = Memory::new();
    let mut mem = vec![Block::default(); MEMORY_KIB];
    let disk = [0xab; 16];
    let pass = b"Sample passphrase for tests only";
    let mut profile = Profile::default();
    let message = "Private trial notebook";
    profile.edit(0).unwrap().title = lumen::fixed::Text::from_str_lossy(message);
    assert!(vault::fresh(&mut device).unwrap());
    assert!(matches!(
        Vault::create(&mut device, disk, b"short", &mut mem, &profile, [1; 24]),
        Err(Error::Password)
    ));
    let mut volume = Vault::create(&mut device, disk, pass, &mut mem, &profile, [1; 24]).unwrap();
    assert!(mem
        .iter()
        .all(|block| block.as_ref().iter().all(|n| *n == 0)));
    assert_eq!(volume.generation(), 1);
    assert!(!vault::fresh(&mut device).unwrap());
    assert!(!device
        .region
        .windows(message.len())
        .any(|x| x == message.as_bytes()));
    assert!(!device.region.windows(pass.len()).any(|x| x == pass));
    assert!(matches!(
        Vault::create(&mut device, disk, pass, &mut mem, &profile, [2; 24]),
        Err(Error::Occupied)
    ));
    assert!(matches!(
        Vault::open(&mut device, disk, b"incorrect test phrase", &mut mem),
        Err(Error::Locked)
    ));
    assert!(matches!(
        Vault::open(&mut device, [0xcd; 16], pass, &mut mem),
        Err(Error::Locked)
    ));
    profile.create().unwrap();
    assert_eq!(
        volume.save(&mut device, &profile, [0; 24]),
        Err(Error::Random)
    );
    assert_eq!(
        volume.save(&mut device, &profile, [1; 24]),
        Err(Error::Random)
    );
    assert_eq!(volume.save(&mut device, &profile, [2; 24]), Ok(2));
    let (mut second, reopened) = Vault::open(&mut device, disk, pass, &mut mem).unwrap();
    assert_eq!(profile, reopened);
    profile.preferences.dark = false;
    device.interrupt = true;
    assert_eq!(second.save(&mut device, &profile, [3; 24]), Err(Error::Io));
    assert_eq!(second.generation(), 2);
    let (last, recovered) = Vault::open(&mut device, disk, pass, &mut mem).unwrap();
    assert_eq!(last.generation(), 2);
    assert_eq!(recovered, reopened);
    device.region[SLOT_SECTORS as usize * SECTOR + 561] ^= 1;
    assert!(matches!(
        Vault::open(&mut device, disk, pass, &mut mem),
        Err(Error::Locked)
    ));
    assert!(!vault::fresh(&mut device).unwrap());
}

#[test]
fn encrypted_program_survives_reboot_and_fails_closed_on_corruption() {
    use lumen::profile::vault::Snapshot;

    let mut device = Memory::new();
    device
        .region
        .resize((storage::MIN_SECTORS - DATA) as usize * SECTOR, 0);
    let mut memory = vec![Block::default(); MEMORY_KIB];
    let disk = [0x31; 16];
    let password = b"Sample passphrase for storage tests";
    let mut profile = Profile::default();
    let mut volume =
        Vault::create(&mut device, disk, password, &mut memory, &profile, [1; 24]).unwrap();
    let mut payload = [0xcc; 3072];
    let cleartext = b"MZ small local application with private data";
    let install =
        |volume: &mut Vault, d: &mut Memory, p: &mut Profile, buf: &mut [u8], name: &str, n: u8| {
            buf[..cleartext.len()].copy_from_slice(cleartext);
            volume.save_program(
                d,
                p,
                Snapshot {
                    name,
                    buffer: buf,
                    length: 2741,
                },
                [[n; 24], [n + 1; 24]],
            )
        };
    device.interrupt = true;
    assert_eq!(
        install(
            &mut volume,
            &mut device,
            &mut profile,
            &mut payload,
            "Timer.EXE",
            2
        ),
        Err(Error::Io)
    );
    assert_eq!(profile.programs.count(), 0);
    assert_eq!(volume.generation(), 1);
    device.interrupt = false;
    assert_eq!(
        install(
            &mut volume,
            &mut device,
            &mut profile,
            &mut payload,
            "Timer.EXE",
            5
        ),
        Ok(2)
    );
    assert_eq!(payload, [0; 3072]);
    assert!(profile.programs.contains("timer.exe"));
    assert_eq!(
        install(
            &mut volume,
            &mut device,
            &mut profile,
            &mut payload,
            "timer.exe",
            8
        ),
        Err(Error::Occupied)
    );
    assert_eq!(
        install(
            &mut volume,
            &mut device,
            &mut profile,
            &mut payload,
            "Other.exe",
            5
        ),
        Err(Error::Random)
    );
    assert_eq!(
        install(
            &mut volume,
            &mut device,
            &mut profile,
            &mut payload,
            "Other.exe",
            9
        ),
        Err(Error::Full)
    );
    let area = &device.region[..2 * SLOT_SECTORS as usize * SECTOR + payload.len()];
    for secret in [cleartext.as_slice(), b"Timer.EXE".as_slice()] {
        assert!(!area.windows(secret.len()).any(|bytes| bytes == secret));
    }
    drop(volume);
    let (mut verified, mut restored) =
        Vault::open(&mut device, disk, password, &mut memory).unwrap();
    assert_eq!(profile, restored);
    payload.fill(0);
    assert_eq!(
        verified.read_program(&mut device, &restored, 0, &mut payload),
        Ok(2741)
    );
    assert_eq!(&payload[..cleartext.len()], cleartext);
    assert!(payload[2741..].iter().all(|&b| b == 0));
    let index = 2 * SLOT_SECTORS as usize * SECTOR + 3000;
    device.region[index] ^= 1;
    assert_eq!(
        verified.read_program(&mut device, &restored, 0, &mut payload),
        Err(Error::Verification)
    );
    assert_eq!(payload, [0; 3072]);
    assert!(verified
        .remove_program(&mut device, &mut restored, usize::MAX, [12; 24])
        .is_err());
    device.interrupt = true;
    assert_eq!(
        verified.remove_program(&mut device, &mut restored, 0, [13; 24]),
        Err(Error::Io)
    );
    assert_eq!(restored.programs.count(), 1);
    device.interrupt = false;
    assert_eq!(
        verified.remove_program(&mut device, &mut restored, 0, [14; 24]),
        Ok(3)
    );
    assert_eq!(restored.programs.count(), 0);
    assert!(verified
        .read_program(&mut device, &restored, 0, &mut payload)
        .is_err());
}
