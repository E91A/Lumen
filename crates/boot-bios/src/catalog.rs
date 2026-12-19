use crate::disk::BiosDisk;
use lumen_boot_common::{
    config::{BootConfig, CustomTarget, FixedStr},
    disk::{
        describe_bios_target, has_boot_code, probe_partition, scan_partitions,
        scan_partitions_from_mbr, BlockRead, DetectedOs, Fat32, Partition, MAX_PARTITIONS,
    },
    menu::{MenuState, Target, MAX_ENTRIES},
    BootKind, Firmware, Record, FLAG_FORCE_LIVE, FLAG_SAFE_VIDEO, SECTOR,
};

#[derive(Clone, Copy)]
pub struct Volume {
    pub disk: BiosDisk,
    pub fat: Fat32,
    pub record: Record,
}

impl Volume {
    fn open(mut disk: BiosDisk, part: Option<&Partition>) -> Option<Self> {
        let fat = match part {
            Some(part) => Fat32::mount_partition(&mut disk, part),
            None => Fat32::mount(&mut disk, 0),
        }?;
        let record = fat.read_record(&mut disk)?;
        Some(Self { disk, fat, record })
    }

    fn config(mut self) -> Option<BootConfig> {
        let entry = self
            .fat
            .lookup(&mut self.disk, r"\EFI\LUMEN\BOOT.CFG")
            .or_else(|| self.fat.lookup(&mut self.disk, r"\BOOT.CFG"))?;
        let mut buf = [0; 4096];
        let len = self.fat.read_prefix(&mut self.disk, entry, &mut buf)?;
        Some(BootConfig::parse(core::str::from_utf8(&buf[..len]).ok()?))
    }
}

type Partitions = [Option<Partition>; MAX_PARTITIONS];

pub struct Catalog {
    disk: BiosDisk,
    partitions: Partitions,
    config: BootConfig,
    pub menu: MenuState,
    pub volumes: [Option<Volume>; MAX_ENTRIES],
}

impl Catalog {
    pub fn discover(mut disk: BiosDisk) -> Self {
        let mut partitions = [None; MAX_PARTITIONS];
        let primary = if disk.optical_base.is_some() {
            Volume::open(disk, None)
        } else {
            let count = scan_partitions(&mut disk, &mut partitions);
            partitions[..count]
                .iter()
                .flatten()
                .find_map(|part| Volume::open(disk, Some(part)))
        };
        let config = primary.and_then(Volume::config).unwrap_or_default();
        let timeout = config
            .timeout
            .unwrap_or_else(|| primary.map_or(5, |v| v.record.timeout));
        let mut menu = MenuState::new(Firmware::Bios, timeout);
        menu.french_kbd = config.french_kbd.unwrap_or_default();
        let mut volumes = [None; MAX_ENTRIES];
        if let Some(volume) = primary {
            push_lumen_entries(&mut menu, volume, true);
            volumes[..menu.count].fill(Some(volume));
            menu.set_default(config.default_entry.unwrap_or(0));
        }

        Self {
            disk,
            partitions,
            config,
            menu,
            volumes,
        }
    }

    pub fn can_boot_primary(&self) -> bool {
        self.menu.timeout_secs == 0 && self.config.default_entry.unwrap_or(0) < self.menu.count
    }

    pub fn complete(&mut self) {
        let primary = self.volumes[0].map(|v| v.fat.part_lba);
        for drive in 0x80..0x88 {
            if self.menu.count == MAX_ENTRIES {
                break;
            }
            if self.disk.optical_base.is_none() && drive == self.disk.drive {
                self.add_partitions(self.disk, self.partitions, primary);
                continue;
            }

            let mut disk = BiosDisk::new(drive, None);
            let mut mbr = [0; SECTOR];
            if !disk.supports_edd() || !disk.read_sectors(0, &mut mbr) {
                continue;
            }
            let mut partitions = [None; MAX_PARTITIONS];
            scan_partitions_from_mbr(&mut disk, &mbr, &mut partitions);
            let before = self.menu.count;
            self.add_partitions(disk, partitions, None);
            if self.menu.count == before && has_boot_code(&mbr) {
                let mut detail = FixedStr::<64>::from_text("Chainload MBR on BIOS disk 0x");
                detail.push_hex_u8(drive);
                self.menu.push(
                    "Other OS (Disk MBR)",
                    detail.as_str(),
                    Target::ChainloadBiosMbr { drive },
                );
            }
        }
        finish_menu(&mut self.menu, &self.config);
    }

    fn add_partitions(&mut self, mut disk: BiosDisk, parts: Partitions, primary: Option<u64>) {
        let drive = disk.drive;
        for part in parts.iter().flatten() {
            if self.menu.count == MAX_ENTRIES {
                break;
            }
            if Some(part.start_lba) == primary {
                continue;
            }
            let (title, label) = match probe_partition(&mut disk, part) {
                Some(DetectedOs::Lumen((fat, record))) => {
                    let volume = Volume { disk, fat, record };
                    self.volumes[self.menu.count] = Some(volume);
                    push_lumen_entries(&mut self.menu, volume, false);
                    continue;
                }
                Some(DetectedOs::Windows) => ("Windows", "NTFS volume"),
                Some(DetectedOs::Linux) => ("Linux", "Linux partition"),
                Some(DetectedOs::OtherBootable) => ("Other OS (Partition)", "Bootable partition"),
                None => continue,
            };
            let detail = describe_bios_target(drive, part.start_lba, label);
            self.menu.push(
                title,
                detail.as_str(),
                Target::ChainloadBiosVbr {
                    drive,
                    lba: part.start_lba,
                    mbr_entry: part.mbr_entry,
                },
            );
        }
    }
}

fn push_lumen_entries(menu: &mut MenuState, volume: Volume, primary: bool) {
    let drive = volume.disk.drive;
    let is_cd = volume.disk.optical_base.is_some();
    let part_lba = volume.fat.part_lba;
    let rec = volume.record;
    let (title, detail) = if primary {
        match rec.kind {
            BootKind::Setup => ("Lumen Setup", "Install or try Lumen (Legacy BIOS)"),
            BootKind::Installed => ("Lumen", "Installed system (Legacy BIOS)"),
            BootKind::Lab => ("Lumen Lab", "Automated verification build (BIOS)"),
        }
    } else {
        match rec.kind {
            BootKind::Installed => ("Lumen (Other disk)", "Installed system on secondary drive"),
            BootKind::Setup => (
                "Lumen Setup (Other media)",
                "Setup media on secondary drive",
            ),
            BootKind::Lab => (
                "Lumen Lab (Other disk)",
                "Verification build on secondary drive",
            ),
        }
    };
    menu.push(
        title,
        detail,
        Target::LumenBios {
            drive,
            is_cd,
            part_lba,
            flags: 0,
        },
    );
    if primary {
        if rec.kind == BootKind::Setup {
            menu.push(
                "Lumen (Try without installing)",
                "Start live desktop directly without modifying disks",
                Target::LumenBios {
                    drive,
                    is_cd,
                    part_lba,
                    flags: FLAG_FORCE_LIVE,
                },
            );
        }
        menu.push(
            "Lumen (Safe graphics)",
            "Use BIOS VBE linear framebuffer without GPU acceleration",
            Target::LumenBios {
                drive,
                is_cd,
                part_lba,
                flags: FLAG_SAFE_VIDEO,
            },
        );
    }
}

fn finish_menu(menu: &mut MenuState, cfg: &BootConfig) {
    for entry in cfg.entries[..cfg.entry_count].iter().flatten() {
        match entry.target {
            CustomTarget::BiosVbr { drive, lba } => {
                let detail = describe_bios_target(drive, lba, "Custom VBR");
                menu.push(
                    entry.label.as_str(),
                    detail.as_str(),
                    Target::ChainloadBiosVbr {
                        drive,
                        lba,
                        mbr_entry: [0; 16],
                    },
                );
            }
            CustomTarget::BiosMbr { drive } => {
                let mut detail = FixedStr::<64>::from_text("Custom MBR on BIOS disk 0x");
                detail.push_hex_u8(drive);
                menu.push(
                    entry.label.as_str(),
                    detail.as_str(),
                    Target::ChainloadBiosMbr { drive },
                );
            }
            CustomTarget::UefiPath(_) => {}
        }
    }

    menu.push("Reboot", "Restart computer", Target::Reboot);
    menu.push("Shut down", "Power off computer", Target::Shutdown);

    if let Some(def) = cfg.default_entry {
        menu.set_default(def);
    }
}
