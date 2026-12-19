use crate::{
    files::{OpenFile, FALLBACK_PATH, KERNEL_PATH},
    uefi::{BootServices, Guid, Handle, DEVICE_PATH_GUID, SIMPLE_FS_GUID},
};
use core::ptr::{null, null_mut};
use lumen_boot_common::{
    config::{BootConfig, CustomTarget, FixedStr, MAX_CUSTOM_ENTRIES},
    menu::{MenuState, Target, MAX_ENTRIES},
    BootKind, Firmware, Record, FLAG_FORCE_LIVE, FLAG_SAFE_VIDEO,
};

const MAX_VOLUMES: usize = 16;
const BY_PROTOCOL: u32 = 2;

const KNOWN_EFI_OS: &[(&str, &str)] = &[
    ("Windows Boot Manager", r"\EFI\Microsoft\Boot\bootmgfw.efi"),
    ("Ubuntu", r"\EFI\ubuntu\shimx64.efi"),
    ("Ubuntu (GRUB)", r"\EFI\ubuntu\grubx64.efi"),
    ("Fedora", r"\EFI\fedora\shimx64.efi"),
    ("Debian", r"\EFI\debian\shimx64.efi"),
    ("Arch Linux", r"\EFI\arch\grubx64.efi"),
    ("openSUSE", r"\EFI\opensuse\shim.efi"),
    ("Linux (systemd-boot)", r"\EFI\systemd\systemd-bootx64.efi"),
    ("Linux (GRUB)", r"\EFI\GRUB\grubx64.efi"),
    ("Previous OS Bootloader", r"\EFI\BOOT\PREVBOOT.EFI"),
];

pub struct Origin {
    device: Handle,
    root: Option<OpenFile>,
    record: Option<Record>,
    kernel: Option<OpenFile>,
    config: BootConfig,
}

impl Origin {
    pub unsafe fn read(bs: &BootServices, device: Handle) -> Self {
        let root = OpenFile::open_root(bs, device);
        let record = root.as_ref().and_then(OpenFile::record);
        let kernel = record.and_then(|_| root.as_ref()?.open(KERNEL_PATH));
        let config = root.as_ref().and_then(OpenFile::config).unwrap_or_default();
        Self {
            device,
            root,
            record,
            kernel,
            config,
        }
    }

    pub fn menu(&self) -> MenuState {
        let timeout = self
            .config
            .timeout
            .unwrap_or_else(|| self.record.map_or(5, |r| r.timeout));
        let mut menu = MenuState::new(Firmware::Uefi, timeout);
        menu.french_kbd = self.config.french_kbd.unwrap_or_default();
        if let Some(record) = self.record {
            let target = |flags| Target::LumenUefi {
                volume: 0,
                flags,
                alt_path: self.kernel.is_none(),
            };
            let (title, detail) = match record.kind {
                BootKind::Setup => ("Lumen Setup", "Install or try Lumen (UEFI)"),
                BootKind::Installed => ("Lumen", "Installed system (UEFI)"),
                BootKind::Lab => ("Lumen Lab", "Automated verification build"),
            };
            menu.push(title, detail, target(0));
            if record.kind == BootKind::Setup {
                menu.push(
                    "Lumen (Try without installing)",
                    "Start live desktop directly without modifying disks",
                    target(FLAG_FORCE_LIVE),
                );
            }
            menu.push(
                "Lumen (Safe graphics)",
                "Use UEFI linear framebuffer without GPU acceleration",
                target(FLAG_SAFE_VIDEO),
            );
        }
        menu
    }

    pub fn local_default(&self, menu: &MenuState) -> Option<(usize, u32)> {
        let index = self.config.default_entry.unwrap_or(0);
        match menu.entry(index)?.target {
            Target::LumenUefi {
                volume: 0, flags, ..
            } => Some((index, flags)),
            _ => None,
        }
    }

    pub fn take_kernel(&mut self) -> Option<(Record, OpenFile)> {
        let root = self.root.take()?;
        let file = self.kernel.take().or_else(|| root.open(FALLBACK_PATH))?;
        Some((self.record?, file))
    }

    pub unsafe fn discover(
        mut self,
        bs: &BootServices,
        menu: &mut MenuState,
    ) -> [Handle; MAX_VOLUMES] {
        drop(self.kernel);
        let mut volumes = [0; MAX_VOLUMES];
        volumes[0] = self.device;
        let mut len = 1;
        for_each_handle(bs, &DEVICE_PATH_GUID, |device| {
            (bs.connect_controller)(device, null(), null(), 1);
        });
        for_each_handle(bs, &SIMPLE_FS_GUID, |volume| {
            if len < MAX_VOLUMES && !volumes[..len].contains(&volume) {
                volumes[len] = volume;
                len += 1;
            }
        });

        let entries = &self.config.entries[..self.config.entry_count];
        let mut custom = [None; MAX_CUSTOM_ENTRIES];
        for (index, &device) in volumes[..len].iter().enumerate() {
            if menu.count == MAX_ENTRIES {
                break;
            }
            let root = if index == 0 {
                self.root.take().or_else(|| OpenFile::open_root(bs, device))
            } else {
                OpenFile::open_root(bs, device)
            };
            let Some(root) = root else { continue };
            let volume = index as u8;
            scan_volume(&root, menu, volume);
            for (slot, entry) in custom.iter_mut().zip(entries) {
                if slot.is_some() {
                    continue;
                }
                if let Some(CustomTarget::UefiPath(path)) = entry.as_ref().map(|e| &e.target) {
                    if root.open(path.as_str()).is_some() {
                        *slot = Some(volume);
                    }
                }
            }
        }
        for (entry, volume) in entries.iter().zip(custom) {
            let (Some(entry), Some(volume)) = (entry, volume) else {
                continue;
            };
            if let CustomTarget::UefiPath(path) = entry.target {
                menu.push(
                    entry.label.as_str(),
                    path.as_str(),
                    Target::ChainloadUefi { volume, path },
                );
            }
        }
        menu.push("Reboot", "Restart computer", Target::Reboot);
        menu.push("Shut down", "Power off computer", Target::Shutdown);
        menu.set_default(self.config.default_entry.unwrap_or(0));
        volumes
    }
}

unsafe fn for_each_handle(bs: &BootServices, protocol: &Guid, mut visit: impl FnMut(Handle)) {
    let mut count = 0;
    let mut handles = null_mut();
    if (bs.locate_handle_buffer)(BY_PROTOCOL, protocol, null(), &mut count, &mut handles) != 0
        || handles.is_null()
    {
        return;
    }
    for index in 0..count {
        visit(*handles.add(index));
    }
    (bs.free_pool)(handles.cast());
}

fn scan_volume(root: &OpenFile, menu: &mut MenuState, volume: u8) {
    let mut matched = volume == 0;
    if volume != 0 {
        if let Some(record) = root.record() {
            let title = match record.kind {
                BootKind::Installed => "Lumen (Other disk)",
                BootKind::Setup => "Lumen Setup (Other media)",
                BootKind::Lab => "Lumen Lab (Other disk)",
            };
            let mut detail = FixedStr::<64>::from_text("UEFI volume ");
            detail.push_u64(u64::from(volume));
            menu.push(
                title,
                detail.as_str(),
                Target::LumenUefi {
                    volume,
                    flags: 0,
                    alt_path: root.open(KERNEL_PATH).is_none(),
                },
            );
            matched = true;
        }
    }
    for &(label, path) in KNOWN_EFI_OS {
        if menu.count == MAX_ENTRIES {
            return;
        }
        if root.open(path).is_some() {
            menu.push(
                label,
                path,
                Target::ChainloadUefi {
                    volume,
                    path: FixedStr::from_text(path),
                },
            );
            matched = true;
        }
    }
    if !matched && root.open(FALLBACK_PATH).is_some() {
        let mut detail = FixedStr::<64>::from_text(FALLBACK_PATH);
        detail.push_str(" (vol ");
        detail.push_u64(u64::from(volume));
        detail.push_str(")");
        menu.push(
            "External UEFI OS",
            detail.as_str(),
            Target::ChainloadUefi {
                volume,
                path: FixedStr::from_text(FALLBACK_PATH),
            },
        );
    }
}
