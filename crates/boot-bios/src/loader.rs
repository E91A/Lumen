use crate::{catalog::Volume, log};
use core::{arch::asm, mem::MaybeUninit};
use lumen_boot_common::{
    memory, pe::PeInfo, Boot, BootKind, Firmware, Region, Video, BOOT_BANKS, BOOT_MAGIC,
    EXTRA_BANKS, FIXED_PAGES, MAX_BANKS, PAGE, STACK_PAGES,
};

const STAGE2_PROTECTED_END: usize = 0x0040_0000;

pub struct BootContext<'a> {
    pub video: Option<Video>,
    pub usable: &'a [Region],
    pub memory_mib: usize,
}

fn best_fit(free: &[Region], protected: &[Region], bytes: usize) -> Option<Region> {
    let candidate = memory::carve_free::<8>(free, protected, usize::MAX)
        .into_iter()
        .filter(|r| r.bytes >= bytes)
        .min_by_key(|r| r.bytes)?;
    Some(Region {
        base: candidate.base,
        bytes,
    })
}

pub unsafe fn boot_lumen(volume: Volume, flags: u32, ctx: &BootContext<'_>) {
    let Some(video) = ctx.video else {
        log!("BOOT failed: no BIOS VBE linear framebuffer available");
        return;
    };
    let Volume {
        mut disk,
        fat,
        record,
    } = volume;
    let Some(kernel_entry) = fat
        .lookup(&mut disk, r"\EFI\LUMEN\LUMEN.EFI")
        .or_else(|| fat.lookup(&mut disk, r"\EFI\BOOT\BOOTX64.EFI"))
    else {
        log!("BOOT failed: LUMEN.EFI not found");
        return;
    };
    if kernel_entry.size != record.bytes {
        log!("BOOT record or EFI size mismatch");
        return;
    }

    let mut header = [0; PAGE];
    let Some(image_size) = fat
        .read_prefix(&mut disk, kernel_entry, &mut header)
        .and_then(|len| PeInfo::image_size_from_header(&header[..len]))
    else {
        log!("BOOT failed: invalid kernel image header");
        return;
    };

    let stage2 = Region {
        base: 0,
        bytes: STAGE2_PROTECTED_END,
    };
    let framebuffer = Region {
        base: video.address,
        bytes: (video.stride * video.height).max(1920 * 1080) * video.format.bytes(),
    };
    let Some(image) = best_fit(ctx.usable, &[stage2, framebuffer], image_size) else {
        log!("BOOT failed: cannot allocate kernel image pages");
        return;
    };
    let Some(fixed) = best_fit(
        ctx.usable,
        &[stage2, framebuffer, image],
        FIXED_PAGES * PAGE,
    ) else {
        log!("BOOT failed: cannot allocate kernel stack");
        return;
    };
    let target = memory::initial_budget(image_size);
    let protected = [stage2, framebuffer, image, fixed];
    let boot_banks = memory::carve_free::<BOOT_BANKS>(ctx.usable, &protected, target);
    let mut banks = [Region::default(); MAX_BANKS];
    banks[..BOOT_BANKS].copy_from_slice(&boot_banks);
    let total: usize = banks[..BOOT_BANKS].iter().map(|b| b.bytes).sum();
    log!(
        "BIOS page pool={}KiB banks={}",
        total / 1024,
        banks.iter().filter(|b| b.bytes != 0).count()
    );

    let Some(workspace) = memory::workspace(&banks, &record, video) else {
        log!("BOOT insufficient physical workspace");
        return;
    };
    let raw_buf = core::slice::from_raw_parts_mut(workspace.address as *mut u8, record.bytes);
    if fat.read_file(&mut disk, kernel_entry, raw_buf).is_none() || !record.matches(raw_buf) {
        log!("BOOT record or EFI checksum failure");
        return;
    }

    let Some(pe) = PeInfo::parse(raw_buf) else {
        log!("BOOT failed: malformed PE32+ kernel");
        return;
    };
    if pe.image_size != image_size {
        return;
    }
    let dst = core::slice::from_raw_parts_mut(image.base as *mut MaybeUninit<u8>, image.bytes);
    let Some(loaded) = pe.load_into_uninit(raw_buf, dst, image.base) else {
        log!("BOOT failed: PE relocation or KernelHeader check failed");
        return;
    };

    let source_bytes = workspace.retained;
    if record.kind == BootKind::Setup && source_bytes == 0 {
        log!("BIOS live-only boot, image verified and released");
    }

    let budget = memory::TARGET_BYTES.saturating_sub(total);
    if budget > 0 {
        let mut final_prot = [Region::default(); BOOT_BANKS + 3];
        final_prot[..BOOT_BANKS].copy_from_slice(&banks[..BOOT_BANKS]);
        final_prot[BOOT_BANKS..].copy_from_slice(&[framebuffer, image, fixed]);
        let extra_banks = memory::carve_free::<EXTRA_BANKS>(ctx.usable, &final_prot, budget);
        banks[BOOT_BANKS..].copy_from_slice(&extra_banks);
    }

    log!("BIOS mode={:?} verified=true", record.kind);
    log!(
        "BIOS bytes={} video={}x{} stride={}",
        loaded.image_size,
        video.width,
        video.height,
        video.stride
    );

    let boot = Boot {
        magic: BOOT_MAGIC,
        firmware: Firmware::Bios,
        _pad0: [0; 3],
        flags,
        image: loaded.base,
        image_bytes: loaded.image_size,
        banks,
        source_bank: workspace.source,
        stack: fixed.base + PAGE,
        video,
        memory_mib: ctx.memory_mib,
        record,
        source_bytes,
    };

    asm!("cli", options(nostack, nomem));
    let param = fixed.base as *mut Boot;
    param.write(boot);
    let entry_fn = loaded.entry;
    asm!(
        "mov rsp, {top}",
        "sub rsp, 32",
        "call {entry}",
        "ud2",
        top = in(reg) boot.stack + (STACK_PAGES + 1) * PAGE,
        in("rcx") param,
        entry = in(reg) entry_fn,
        options(noreturn)
    );
}
