//! Guard of what the host may ask the ROM (PRD v0.2 H7; ADR-003, ADR-009, ADR-012).
//!
//! The ROM bootloader would happily erase the flash, burn eFuses or run any code from RAM if
//! asked. The host asks only for what ADR-012 lists, so this test turns the promise into a
//! failing build. [`OPERATIONS`] is the whole list, in one place: each espflash API that does more
//! than read, the only files under `src/` that may mention it, and why. An empty file list means
//! **nowhere**.
//!
//! Two more promises are checked here: every connection uses `use_stub = false` at 115 200 baud
//! (the only baud change is the one during the load), and `ram.rs` writes registers only from its
//! pre-jump table.
//!
//! Names come from espflash 4.5.0 (`flasher/mod.rs`, `target/mod.rs`, `command.rs`). When espflash
//! is upgraded, review this list against its new API in the same PR.
//!
//! Plain reads (`GET_SECURITY_INFO`, `READ_REG`, eFuse reads through `Chip::*`), the sync of
//! `Flasher::try_connect` (which on the ESP32-P4 v3.1/v3.2 also powers the flash with volatile
//! `WRITE_REG`s, ADR-009 item 5) and the hard reset are always allowed and are not listed.

use std::fs;
use std::path::{Path, PathBuf};

/// One espflash API and where the host may use it.
struct Operation {
    /// Identifier in espflash 4.5.0, matched whole.
    api: &'static str,
    /// Files relative to `src/`, `/`-separated; empty = forbidden everywhere.
    allowed_in: &'static [&'static str],
    /// The ROM command and the limit, for reviewers and for the failure message.
    why: &'static str,
}

const fn op(
    api: &'static str,
    allowed_in: &'static [&'static str],
    why: &'static str,
) -> Operation {
    Operation {
        api,
        allowed_in,
        why,
    }
}

const RAM: &[&str] = &["probe/ram.rs"];
const NOWHERE: &[&str] = &[];
const FLASH_WRITE: &str = "FLASH_*: writes the flash. Only the restore of #88 may, with the \
                           journal's sector (ADR-012); it gets its own file here then";
const FLASH_ERASE: &str = "erases flash outside the restore: never (ADR-012)";
const RAW_MEM: &str = "raw MEM_*: the image goes through load_elf_to_ram only (ADR-012)";

const OPERATIONS: &[Operation] = &[
    // Volatile operations of v0.2 (ADR-012).
    op(
        "load_elf_to_ram",
        RAM,
        "MEM_BEGIN/DATA/END: the test image to SRAM and the jump",
    ),
    op(
        "checksum_md5",
        RAM,
        "SPI_FLASH_MD5: the chip hashes a flash region (a read)",
    ),
    op(
        "change_baud",
        RAM,
        "CHANGE_BAUDRATE: bridges only, during the load only",
    ),
    op(
        "set_baud",
        RAM,
        "local baud back to 115200 after the jump (no command)",
    ),
    op(
        "write_reg",
        &["probe/rdid.rs", "probe/ram.rs"],
        "WRITE_REG: SPI1 RDID, restored (rdid.rs, ADR-009) and the PRE_JUMP rows (ram.rs, ADR-012)",
    ),
    // Flash writes.
    op("write_bin_to_flash", NOWHERE, FLASH_WRITE),
    op("write_bins_to_flash", NOWHERE, FLASH_WRITE),
    op("load_image_to_flash", NOWHERE, FLASH_WRITE),
    op("FlashBegin", NOWHERE, FLASH_WRITE),
    op("FlashData", NOWHERE, FLASH_WRITE),
    op("FlashEnd", NOWHERE, FLASH_WRITE),
    op("FlashDeflBegin", NOWHERE, FLASH_WRITE),
    op("FlashDeflData", NOWHERE, FLASH_WRITE),
    // Flash erases.
    op("erase_region", NOWHERE, FLASH_ERASE),
    op("erase_flash", NOWHERE, FLASH_ERASE),
    op("erase_parts", NOWHERE, FLASH_ERASE),
    op("EraseFlash", NOWHERE, FLASH_ERASE),
    op("EraseRegion", NOWHERE, FLASH_ERASE),
    // eFuse.
    op(
        "write_efuse",
        NOWHERE,
        "burns eFuses: irreversible, never (ADR-003)",
    ),
    // Code in RAM other than the test image.
    op("load_stub", NOWHERE, "the stub is never used (ADR-012)"),
    op("MemBegin", NOWHERE, RAW_MEM),
    op("MemData", NOWHERE, RAW_MEM),
    op("MemEnd", NOWHERE, RAW_MEM),
    op("RunUserCode", NOWHERE, "leaves the ROM without a reset"),
    // State changes outside the ADR-012 list.
    op(
        "ChangeBaudrate",
        NOWHERE,
        "raw command: change_baud in ram.rs is the only way",
    ),
    op(
        "disable_watchdog",
        NOWHERE,
        "not needed so far; measured in #78, P4 in #90",
    ),
    op(
        "rtc_wdt_reset",
        NOWHERE,
        "the session ends with the EN/USB hard reset",
    ),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Non-comment lines of every `.rs` file under `src/`, as `(relative path, line number, text)`.
fn code_lines() -> Vec<(PathBuf, usize, String)> {
    let src = src_dir();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(!files.is_empty(), "no Rust files under {}", src.display());
    let mut lines = Vec::new();
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        let rel = path.strip_prefix(&src).unwrap_or(&path).to_path_buf();
        for (index, line) in text.lines().enumerate() {
            if !line.trim_start().starts_with("//") {
                lines.push((rel.clone(), index + 1, line.to_owned()));
            }
        }
    }
    lines
}

/// The operations `line`, in the file `rel` (relative to `src/`), may not mention.
fn misplaced_in<'a>(rel: &Path, line: &'a str) -> impl Iterator<Item = &'static Operation> + 'a {
    // Joined with `/` on every OS, as in the table.
    let rel: Vec<String> = rel
        .iter()
        .map(|part| part.to_string_lossy().into_owned())
        .collect();
    let rel = rel.join("/");
    OPERATIONS.iter().filter(move |operation| {
        !operation.allowed_in.contains(&rel.as_str()) && contains_identifier(line, operation.api)
    })
}

fn contains_identifier(line: &str, name: &str) -> bool {
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    line.match_indices(name).any(|(start, _)| {
        let before = line[..start].chars().next_back();
        let after = line[start + name.len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

#[test]
fn each_rom_operation_stays_in_its_file() {
    let offenders: Vec<String> = code_lines()
        .iter()
        .flat_map(|(path, line_no, line)| {
            misplaced_in(path, line)
                .map(|operation| {
                    format!(
                        "{}:{line_no} mentions {} ({})",
                        path.display(),
                        operation.api,
                        operation.why
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "ROM operations outside the places ADR-012 allows:\n{}",
        offenders.join("\n")
    );
}

/// A row that allows a file which no longer uses the operation is a stale permission.
#[test]
fn every_allowed_file_uses_its_operation() {
    let lines = code_lines();
    for operation in OPERATIONS {
        for file in operation.allowed_in {
            let used = lines.iter().any(|(path, _, line)| {
                path == &PathBuf::from(file) && contains_identifier(line, operation.api)
            });
            assert!(used, "{} is allowed in {file} but not used", operation.api);
        }
    }
}

#[test]
fn ram_rs_writes_registers_only_from_the_pre_jump_table() {
    let text = fs::read_to_string(src_dir().join("probe").join("ram.rs")).unwrap();
    let calls: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .filter(|line| contains_identifier(line, "write_reg"))
        .collect();
    assert_eq!(
        calls,
        ["        conn.write_reg(write.addr, write.value, Some(write.mask))?;"],
        "ram.rs may call write_reg once, over the PRE_JUMP rows"
    );
}

#[test]
fn connection_uses_rom_only_and_keeps_115200() {
    let path = src_dir().join("probe").join("espflash.rs");
    let text = fs::read_to_string(&path).unwrap();
    let code: String = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        code.contains("const USE_STUB: bool = false;"),
        "the RAM stub must stay off (ADR-009 §1)"
    );
    assert!(
        code.contains("const BAUD_AFTER_SYNC: Option<u32> = None;"),
        "the baud rate must not change after the sync (ADR-009 §2)"
    );
    assert!(
        code.contains("const BAUD: u32 = 115_200;"),
        "the ROM is spoken to at 115200 baud"
    );
    let connect = code
        .lines()
        .find(|line| line.contains("Flasher::try_connect("))
        .expect("Flasher::try_connect call not found in probe/espflash.rs");
    assert!(
        connect.contains("USE_STUB") && connect.contains("BAUD_AFTER_SYNC"),
        "Flasher::try_connect must take USE_STUB and BAUD_AFTER_SYNC, not literals: {connect}"
    );
    assert!(
        !contains_identifier(connect, "true"),
        "Flasher::try_connect must not be called with a literal true: {connect}"
    );
}

#[test]
fn guard_matches_whole_identifiers_in_the_wrong_file_only() {
    let found = |file: &str, line: &str| -> Vec<&str> {
        misplaced_in(Path::new(file), line)
            .map(|operation| operation.api)
            .collect()
    };
    let espflash = "probe/espflash.rs";
    assert_eq!(found(espflash, "flasher.erase_flash()"), ["erase_flash"]);
    assert_eq!(found(espflash, "Command::FlashBegin {"), ["FlashBegin"]);
    assert_eq!(
        found("probe/ram.rs", "f.write_bin_to_flash(a)"),
        ["write_bin_to_flash"]
    );
    assert_eq!(found(espflash, "conn.write_reg(a, b, None)"), ["write_reg"]);
    assert!(found("probe/rdid.rs", "conn.write_reg(a, b, None)").is_empty());
    assert!(found(espflash, "let not_erase_flash_here = 1;").is_empty());
    assert!(found(espflash, "fn write_registers()").is_empty());
}
