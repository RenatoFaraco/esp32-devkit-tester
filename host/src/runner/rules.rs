//! The host's rules for the firmware's results (spec `result-protocol.md` §8–§9): from what the
//! session says about a test ([`Ended`]) to the report's [`Outcome`].
//!
//! The firmware sends facts in a wire format; the host decides. A `fail` or `skip` of the
//! firmware stays what it is, with the board's `msg` as the reason; a `pass` is checked against
//! what the ROM read before the load (PSRAM in eFuse, JEDEC ID) and against the capability table
//! (cores), or against plain limits (clock 1 %, PC clock 2 %, temperature). Every value is board
//! text: a value out of its format is a `fail`, never a panic. Pure: no probe, no clock.

use super::firmware::{
    BLANK_SECTOR_WRITE, CORES, CPU_CLOCK, JEDEC_FROM_APP, PSRAM_MARCH, PSRAM_SIZE, READ_CROSSCHECK,
    SRAM_MARCH, TEMP_SENSOR, XTAL_VS_HOST,
};
use super::session::Ended;
use crate::chips::{ChipCaps, mhz_text};
use crate::probe::protocol::State;
use crate::probe::{EmbeddedMem, FlashId};
use crate::report::{NO_REASON_GIVEN, Outcome, SafeText, TestId};

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;

/// Tolerance of `cpu/clock`, in percent of the configured clock.
const CPU_CLOCK_PERCENT: f64 = 1.0;
/// Tolerance of `clock/xtal-vs-host`, in percent of the PC's measure.
const XTAL_PERCENT: f64 = 2.0;
/// Range of `clock/temp-sensor`, in tenths of °C.
const TEMP_RANGE: std::ops::RangeInclusive<i64> = -100..=850;

/// What the host knows about the board apart from the firmware's results.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Facts<'a> {
    /// Capability row of the chip.
    pub(crate) caps: &'static ChipCaps,
    /// `efuse/psram` as the ROM read it: `Some(None)` when the package has no PSRAM, `None` when
    /// it was not read.
    pub(crate) psram: Option<Option<&'a EmbeddedMem>>,
    /// `flash/jedec-id` as the ROM read it, when it did.
    pub(crate) flash_id: Option<FlashId>,
    /// MD5 of the same flash region by the ROM's `SPI_FLASH_MD5`, read before the load (#86).
    pub(crate) rom_md5: Option<[u8; 16]>,
    /// The `hello` said `image=pure` (original ESP32: no flash driver, cache or PSRAM).
    pub(crate) pure_image: bool,
    /// Why the host sent `run flash-sector=none`, when it did: the reason of the firmware's
    /// `flash/blank-sector-write` skip is the host's (spec §8).
    pub(crate) no_sector: Option<&'a str>,
}

/// The outcome of `id` in the report.
pub(crate) fn judge(id: TestId, ended: Ended, facts: &Facts) -> Outcome {
    let (state, ms, read, msg, host_ms) = match ended {
        Ended::Failed { reason, ms } => return Outcome::fail(&reason, ms, None, None),
        Ended::NotRun { cause } => return Outcome::skip(&format!("not run: {cause} failed")),
        Ended::Board {
            state,
            ms,
            read,
            msg,
            host_ms,
        } => (state, ms, read, msg, host_ms),
    };
    let reason = || {
        msg.as_ref()
            .filter(|msg| !msg.is_empty())
            .map_or(NO_REASON_GIVEN, SafeText::as_str)
            .to_owned()
    };
    let raw = read.as_ref().map(SafeText::as_str).unwrap_or_default();
    match state {
        State::Skip => {
            if id == BLANK_SECTOR_WRITE
                && let Some(why) = facts.no_sector
            {
                return Outcome::skip(why);
            }
            if id == PSRAM_SIZE
                && !facts.pure_image
                && let Some(Some(declared)) = facts.psram
            {
                let reason = format!(
                    "eFuse declares {} PSRAM in package but the firmware found none",
                    size_of(declared)
                );
                return Outcome::fail(&reason, ms, None, None);
            }
            Outcome::skip(&reason())
        }
        State::Fail => {
            let shown = shown(id, raw)
                .map_or_else(|| read.clone(), |shown| Some(SafeText::from_board(&shown)));
            Outcome::fail(&reason(), ms, None, shown)
        }
        State::Pass => passed(id, raw, ms, host_ms, facts).unwrap_or_else(|| {
            Outcome::fail(&format!("unreadable value for {id}"), ms, None, read)
        }),
    }
}

/// The host's decision on a firmware `pass`; `None` when `read` is not in the wire format.
fn passed(id: TestId, read: &str, ms: u64, host_ms: Option<u64>, facts: &Facts) -> Option<Outcome> {
    let text = |value: &str| Some(SafeText::from_board(value));
    let shown = shown(id, read)?;
    if id == JEDEC_FROM_APP {
        let expected = facts.flash_id.map(|rom| rom.to_string());
        return Some(match expected {
            Some(rom) if rom != read => Outcome::fail(
                "app and ROM read different JEDEC IDs",
                ms,
                text(&rom),
                text(read),
            ),
            rom => Outcome::pass(ms, rom.as_deref().and_then(text), text(read)),
        });
    }
    if id == READ_CROSSCHECK {
        let expected = facts.rom_md5.map(|md5| hex(&md5));
        return Some(match expected {
            Some(rom) if rom != read => Outcome::fail(
                "app and ROM read different data from the flash",
                ms,
                text(&rom),
                text(read),
            ),
            rom => Outcome::pass(ms, rom.as_deref().and_then(text), text(read)),
        });
    }
    if id == PSRAM_SIZE {
        let bytes: u64 = read.parse().ok()?;
        let declared = match facts.psram {
            Some(Some(EmbeddedMem {
                size_mb: Some(mb), ..
            })) => Some(u64::from(*mb)),
            _ => None,
        };
        return Some(match declared {
            Some(mb) if mb * MIB != bytes => Outcome::fail(
                &format!("detected {shown}, eFuse declares {mb} MB"),
                ms,
                text(&format!("{mb} MB")),
                text(&shown),
            ),
            Some(mb) => Outcome::pass(ms, text(&format!("{mb} MB")), text(&shown)),
            None => Outcome::pass(ms, None, text(&shown)),
        });
    }
    if id == CORES {
        return Some(Outcome::from_comparison(
            facts.caps.chip,
            "cores",
            SafeText::from_board(read),
            ms,
        ));
    }
    if id == CPU_CLOCK {
        let (configured, measured) = pair(read)?;
        let expected = khz_text(configured);
        let off = percent_off(measured as f64, configured as f64)?;
        return Some(if off.abs() <= CPU_CLOCK_PERCENT {
            Outcome::pass(ms, text(&expected), text(&shown))
        } else {
            Outcome::fail(
                &format!(
                    "CPU clock {shown} is {:.1} % from the configured {expected}",
                    off.abs()
                ),
                ms,
                text(&expected),
                text(&shown),
            )
        });
    }
    if id == XTAL_VS_HOST {
        let board_us: u64 = read.parse().ok()?;
        let Some(pc_ms) = host_ms else {
            return Some(Outcome::fail(
                "no start record: the PC cannot time the test",
                ms,
                None,
                text(&shown),
            ));
        };
        let shown = format!("{shown}, {pc_ms} ms on the PC");
        // Positive: the board counted more time than passed, so its clock runs fast.
        let off = percent_off(board_us as f64 / 1000.0, pc_ms as f64)?;
        return Some(if off.abs() <= XTAL_PERCENT {
            Outcome::pass(ms, None, text(&shown))
        } else {
            let way = if off > 0.0 { "fast" } else { "slow" };
            Outcome::fail(
                &format!(
                    "board clock runs {:.0} % {way} (crystal or PLL configuration)",
                    off.abs()
                ),
                ms,
                None,
                text(&shown),
            )
        });
    }
    if id == TEMP_SENSOR {
        let tenths: i64 = read.parse().ok()?;
        return Some(if TEMP_RANGE.contains(&tenths) {
            Outcome::pass(ms, None, text(&shown))
        } else {
            Outcome::fail(
                &format!("temperature {shown} is outside -10.0 C to 85.0 C"),
                ms,
                None,
                text(&shown),
            )
        });
    }
    Some(Outcome::pass(ms, None, text(&shown)))
}

/// `read` of `id` for a human (spec §9), `None` when it is not in the wire format of spec §8.
fn shown(id: TestId, read: &str) -> Option<String> {
    if id == JEDEC_FROM_APP {
        let digits = read.strip_prefix("0x")?;
        let ok = digits.len() == 6
            && digits
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
        return ok.then(|| read.to_owned());
    }
    if id == READ_CROSSCHECK {
        let ok = read.len() == 32
            && read
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        return ok.then(|| read.to_owned());
    }
    if id == BLANK_SECTOR_WRITE {
        let digits = read.strip_prefix("0x")?;
        let ok = digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_hexdigit());
        return ok.then(|| read.to_owned());
    }
    if id == SRAM_MARCH || id == PSRAM_MARCH {
        let (tested, total) = pair(read)?;
        if tested > total {
            return None;
        }
        let what = if id == SRAM_MARCH {
            " internal heap"
        } else {
            ""
        };
        return Some(format!(
            "{} of {}{what}",
            bytes_text(tested),
            bytes_text(total)
        ));
    }
    if id == PSRAM_SIZE {
        return Some(bytes_text(read.parse().ok()?));
    }
    if id == CORES {
        let cores: u8 = read.parse().ok()?;
        return Some(cores.to_string());
    }
    if id == CPU_CLOCK {
        let (_, measured) = pair(read)?;
        return Some(khz_text(measured));
    }
    if id == XTAL_VS_HOST {
        let us: u64 = read.parse().ok()?;
        return Some(format!("{}.{} ms on the board", us / 1000, us % 1000 / 100));
    }
    if id == TEMP_SENSOR {
        let tenths: i64 = read.parse().ok()?;
        let sign = if tenths < 0 { "-" } else { "" };
        let abs = tenths.unsigned_abs();
        return Some(format!("{sign}{}.{} C", abs / 10, abs % 10));
    }
    Some(read.to_owned())
}

/// `"327680/360448"` → `(327680, 360448)`: two decimal integers, nothing else.
fn pair(read: &str) -> Option<(u64, u64)> {
    let (a, b) = read.split_once('/')?;
    let number = |text: &str| -> Option<u64> {
        (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    Some((number(a)?, number(b)?))
}

/// How far `value` is from `reference`, in percent of `reference`; `None` for a zero reference.
fn percent_off(value: f64, reference: f64) -> Option<f64> {
    (reference > 0.0).then(|| (value - reference) / reference * 100.0)
}

/// `"8 MB"` in the notation of `flash/size` (MB = 2^20), `"320 KiB"` below 1 MiB.
fn bytes_text(bytes: u64) -> String {
    if bytes >= MIB && bytes.is_multiple_of(MIB) {
        format!("{} MB", bytes / MIB)
    } else if bytes >= 4 * MIB {
        format!("{:.1} MB", bytes as f64 / MIB as f64)
    } else {
        format!("{} KiB", bytes / KIB)
    }
}

/// `160000` → `"160 MHz"`, `159990` → `"159.99 MHz"`.
fn khz_text(khz: u64) -> String {
    if khz.is_multiple_of(1000) {
        return mhz_text(u32::try_from(khz / 1000).unwrap_or(u32::MAX));
    }
    let text = format!("{:.2}", khz as f64 / 1000.0);
    format!("{} MHz", text.trim_end_matches('0').trim_end_matches('.'))
}

/// `"8 MB"`, or `"an unknown size of"` when the eFuse code has no size.
fn size_of(mem: &EmbeddedMem) -> String {
    mem.size_mb
        .map_or_else(|| "an unknown size of".to_owned(), |mb| format!("{mb} MB"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests;
