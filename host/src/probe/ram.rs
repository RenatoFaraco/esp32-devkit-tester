//! The ROM operations of v0.2 that go beyond reading (ADR-012, "lista fechada da v0.2"), in one
//! file so the guard in `tests/rom_operations.rs` can hold them here:
//!
//! - `SPI_FLASH_MD5` ([`flash_md5`]): the chip hashes a flash region itself; a read;
//! - `CHANGE_BAUDRATE` ([`raise_baud`]): volatile, bridges only, during the load only;
//! - `WRITE_REG` before the jump ([`pre_jump`]): volatile, one row per chip in [`PRE_JUMP`];
//! - `MEM_BEGIN/DATA/END` ([`load_elf`]): the image goes to SRAM and the CPU jumps to it;
//! - the local baud back to 115 200 after the jump ([`console_baud`]): no command, the image
//!   programs its own UART.
//!
//! No `FLASH_*`, no stub, no eFuse. Everything here takes espflash types and returns espflash
//! errors; `probe/espflash.rs` shields the calls and maps the errors.
//!
//! # Why the writes happen before the jump
//! `MEM_END` makes the ROM jump to the image's entry point without a reset: peripheral
//! registers stay as the ROM left them, and once the image runs there is no ROM left to take a
//! `WRITE_REG`. Anything the final reset depends on has to be set while the ROM still answers.

use espflash::connection::Connection;
use espflash::flasher::Flasher;
use espflash::target::{Chip as EspChip, ProgressCallbacks};

use super::LoadProgress;

/// Bytes per `MEM_DATA` block: espflash 4.5.0 `MAX_RAM_BLOCK_SIZE` (`Chip::max_ram_block_size`).
pub(super) fn block_size(chip: EspChip) -> usize {
    chip.max_ram_block_size()
}

/// MD5 of `len` bytes of flash from `addr`, from the ROM's `SPI_FLASH_MD5` (big-endian bytes,
/// as the ROM prints the digest).
pub(super) fn flash_md5(
    flasher: &mut Flasher,
    addr: u32,
    len: u32,
) -> Result<[u8; 16], espflash::Error> {
    Ok(flasher.checksum_md5(addr, len)?.to_be_bytes())
}

/// Asks the ROM to switch to `baud` and follows it locally (bridges only).
pub(super) fn raise_baud(flasher: &mut Flasher, baud: u32) -> Result<(), espflash::Error> {
    flasher.change_baud(baud)
}

/// Back to the console speed after the jump. Local only: the image programs its UART itself.
pub(super) fn console_baud(conn: &mut Connection, baud: u32) -> Result<(), espflash::Error> {
    conn.set_baud(baud)
}

/// One volatile register write done while the ROM still answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RegWrite {
    /// Register address.
    pub addr: u32,
    /// Value written into the bits of `mask`.
    pub value: u32,
    /// Bits changed; the others keep their value (ROM `WRITE_REG` mask).
    pub mask: u32,
    /// Why, for reviewers and the ADR.
    pub why: &'static str,
}

/// Pre-jump writes of one chip family, keyed by ESP-IDF target (ADR-004: data, not a `match`).
#[derive(Debug)]
pub(super) struct PreJumpRow {
    target: &'static str,
    writes: &'static [RegWrite],
}

/// Every chip with pre-jump writes; a chip not listed gets none.
///
/// ESP32-P4: `LP_SYSTEM_REG_SYS_CTRL_REG` (`0x5011_0008`) bit 2, `FORCE_DOWNLOAD_BOOT`
/// (ESP-IDF v5.5.2 `soc/esp32p4/register/hw_ver*/soc/lp_system_reg.h`; esptool `master`
/// `ESP32P4ROM.hard_reset`, which clears it because "the USB-Serial/JTAG reset is only a core
/// reset, which does not clear it"). Left set, the final reset brings the ROM back instead of
/// the user's application.
pub(super) static PRE_JUMP: [PreJumpRow; 1] = [PreJumpRow {
    target: "esp32p4",
    writes: &[RegWrite {
        addr: 0x5011_0008,
        value: 0,
        mask: 0x4,
        why: "clear FORCE_DOWNLOAD_BOOT so the final reset boots the application",
    }],
}];

/// The pre-jump writes of `target` (empty when it has none).
pub(super) fn pre_jump_writes(target: &str) -> &'static [RegWrite] {
    PRE_JUMP
        .iter()
        .find(|row| row.target == target)
        .map_or(&[], |row| row.writes)
}

/// Runs the pre-jump writes of `target`.
pub(super) fn pre_jump(conn: &mut Connection, target: &str) -> Result<(), espflash::Error> {
    for write in pre_jump_writes(target) {
        conn.write_reg(write.addr, write.value, Some(write.mask))?;
    }
    Ok(())
}

/// What [`load_elf`] sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sent {
    /// Sections (one `MEM_BEGIN` each).
    pub sections: usize,
    /// `MEM_DATA` blocks, all sections.
    pub blocks: usize,
}

/// `MEM_BEGIN/DATA/END` of every section of `elf`, then the jump to its entry point. espflash
/// refuses an ELF with sections in the flash address space (`ElfNotRamLoadable`).
pub(super) fn load_elf(
    flasher: &mut Flasher,
    elf: &[u8],
    progress: &mut dyn FnMut(LoadProgress),
) -> Result<Sent, espflash::Error> {
    let mut counter = Counter::new(block_size(flasher.chip()), progress);
    flasher.load_elf_to_ram(elf, &mut counter)?;
    Ok(Sent {
        sections: counter.sections,
        blocks: counter.blocks_sent,
    })
}

/// Adapts espflash's per-section progress to [`LoadProgress`] and counts what was sent.
struct Counter<'a> {
    progress: &'a mut dyn FnMut(LoadProgress),
    block_size: usize,
    sections: usize,
    blocks: usize,
    blocks_sent: usize,
}

impl<'a> Counter<'a> {
    fn new(block_size: usize, progress: &'a mut dyn FnMut(LoadProgress)) -> Counter<'a> {
        Counter {
            progress,
            block_size,
            sections: 0,
            blocks: 0,
            blocks_sent: 0,
        }
    }
}

impl ProgressCallbacks for Counter<'_> {
    fn init(&mut self, _addr: u32, total: usize) {
        self.sections += 1;
        self.blocks = total;
    }

    fn update(&mut self, current: usize) {
        self.blocks_sent += 1;
        (self.progress)(LoadProgress {
            section: self.sections,
            block: current,
            blocks: self.blocks,
            blocks_sent: self.blocks_sent,
            block_size: self.block_size,
        });
    }

    fn verifying(&mut self) {}

    fn finish(&mut self, _skipped: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p4_clears_force_download_boot_before_the_jump() {
        let writes = pre_jump_writes("esp32p4");
        assert_eq!(writes.len(), 1);
        assert_eq!(
            (writes[0].addr, writes[0].value, writes[0].mask),
            (0x5011_0008, 0, 0x4)
        );
    }

    #[test]
    fn other_chips_write_nothing_before_the_jump() {
        for target in [
            "esp32", "esp32c3", "esp32c5", "esp32c6", "esp32s3", "esp32h2",
        ] {
            assert!(pre_jump_writes(target).is_empty(), "{target}");
        }
    }

    #[test]
    fn counter_reports_blocks_per_section_and_in_total() {
        let mut seen = Vec::new();
        let mut record = |p: LoadProgress| seen.push((p.section, p.block, p.blocks, p.blocks_sent));
        {
            let mut counter = Counter::new(0x1800, &mut record);
            counter.init(0x4037_C000, 2);
            counter.update(1);
            counter.update(2);
            counter.init(0x3FC8_0000, 1);
            counter.update(1);
            assert_eq!((counter.sections, counter.blocks_sent), (2, 3));
        }
        assert_eq!(seen, vec![(1, 1, 2, 1), (1, 2, 2, 2), (2, 1, 1, 3)]);
    }
}
