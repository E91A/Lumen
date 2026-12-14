use lumen::storage::{self, BootKind, Device, Error, Record, Result, MEDIA_SECTORS, SECTOR};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

struct Medium(File);

impl Medium {
    fn position(&mut self, lba: u64, length: usize) -> Result<()> {
        storage::transfer(self.sectors(), lba, length)?;
        self.0
            .seek(SeekFrom::Start(lba * SECTOR as u64))
            .map_err(|_| Error::Size)?;
        Ok(())
    }
}

impl Device for Medium {
    fn sectors(&self) -> u64 {
        MEDIA_SECTORS
    }

    fn read(&mut self, lba: u64, data: &mut [u8]) -> Result<()> {
        self.position(lba, data.len())?;
        self.0.read_exact(data).map_err(|_| Error::Read)
    }

    fn write(&mut self, lba: u64, data: &[u8]) -> Result<()> {
        self.position(lba, data.len())?;
        self.0.write_all(data).map_err(|_| Error::Write)
    }

    fn flush(&mut self) -> Result<()> {
        self.0.sync_all().map_err(|_| Error::Flush)
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 4, "lumen-media setup|lab kernel.efi output.img");
    let kind = match args[1].to_str() {
        Some("setup") => BootKind::Setup,
        Some("lab") => BootKind::Lab,
        _ => panic!("unknown output type"),
    };
    let efi = std::fs::read(&args[2]).expect("read kernel");
    let path = Path::new(&args[3]);
    let out = Path::new("out")
        .canonicalize()
        .expect("project output folder");
    assert!(path
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap()
        .starts_with(out));
    assert_eq!(path.extension().unwrap(), "img");
    let mut disk = [
        0x3e, 0x24, 0x20, 0xce, 0xac, 0x60, 0x04, 0x4a, 0xac, 0x6a, 0x38, 0xc0, 0x63, 0x12, 0x62,
        0x10,
    ];
    disk[15] += kind as u8;
    let record = Record::new(kind, disk, &efi).expect("EFI boot payload");
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .read(true)
        .open(path)
        .expect("new image");
    assert!(file.metadata().unwrap().is_file());
    file.set_len(MEDIA_SECTORS * SECTOR as u64)
        .expect("allocate image");
    storage::install(&mut Medium(file), &record, &efi, |_| true).expect("format image");
}
