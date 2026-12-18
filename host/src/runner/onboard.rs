//! `load/ram-image`: the test image goes to SRAM through the ROM, starts, and says `hello`
//! (ADR-012, spec `result-protocol.md` §6 and §8).
//!
//! # Why it comes last
//! After `MEM_END` the ROM jumps to the image **without a chip reset**: the same wire stops
//! carrying ROM frames and becomes the image's console, and no ROM is left to answer. So this
//! runs after `rom`, `efuse` and `flash` on the primary port, and the hard reset that
//! [`run_board`](super::run_board) always does afterwards takes the board back to its app.
//!
//! # Nothing is loaded without consent
//! [`OnBoard::NotConfirmed`] is the default and a SKIP. The `run` line always says
//! `flash-sector=none`: the image has no sector to write, whatever it would like to do.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

use super::session::{
    Action, BoardSession, DONE_MARGIN_MS, Expected, HELLO_TIMEOUT_MS, Planned, RUN_TIMEOUT_MS,
};
use super::{Loading, Progress, RAM_IMAGE, REVISION, Session, rules};
use crate::chips::ChipCaps;
use crate::image::{self, ImageError};
use crate::probe::protocol::{Image, LineFramer, run_line};
use crate::probe::{EmbeddedMem, FlashId, LoadProgress, RamImage, Revision};
use crate::report::{Outcome, SafeText, State};
use crate::transport::Mac;

/// SKIP reason without the user's consent (spec §8).
pub const SKIP_NOT_CONFIRMED: &str = "needs confirmation (TUI) or --yes";

/// SKIP reason of `flash/blank-sector-write` when the user allowed the RAM only (TUI `[r]`,
/// `--no-flash-write`; PRD v0.2 criterion 7).
pub const FLASH_WRITE_OFF: &str = "flash writes not allowed (--no-flash-write)";

/// FAIL reason when the load was confirmed but nobody said where the images are (spec §8).
pub const FAIL_NO_FIRMWARE_DIR: &str =
    "no test firmware folder: use --firmware-dir or DKT_FIRMWARE_DIR";

/// Wire speed of the load on a USB-UART bridge (measured on the bench in #78).
const LOAD_BAUD: u32 = 460_800;

/// The ROM's own speed, where a failed fast load is retried (`probe::Probe::load_ram`).
const ROM_BAUD: u32 = 115_200;

/// Longest wait of one console read. Each line is stamped with the time of the read that
/// brought it, so this is also the resolution of the PC's clock in `clock/xtal-vs-host`: 20 ms
/// over its 2 s is 1 %, inside the rule's 2 %.
const POLL: Duration = Duration::from_millis(20);

/// Whether the test image may be loaded into the board's RAM.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum OnBoard {
    /// The user did not agree: nothing is loaded.
    #[default]
    NotConfirmed,
    /// The user agreed to the load.
    Confirmed {
        /// Folder with the `build-<target>` folders ([`image::scan`]), if one was configured.
        firmware_dir: Option<PathBuf>,
        /// The user also agreed to the test of one blank flash sector (ADR-012); `false` is
        /// "RAM only".
        flash_write: bool,
    },
}

/// What the ROM said about the board, needed to choose the image, to check its `hello` and to
/// judge the firmware's results.
#[derive(Debug, Clone)]
pub(super) struct Facts {
    /// Capability row of the chip.
    pub(super) caps: &'static ChipCaps,
    /// The board's MAC.
    pub(super) mac: Mac,
    /// Silicon revision, when `rom/revision` read it.
    pub(super) revision: Option<Revision>,
    /// `efuse/psram`, when it was read (`Some(None)`: no PSRAM in the package).
    pub(super) psram: Option<Option<EmbeddedMem>>,
    /// `flash/jedec-id`, when it was read.
    pub(super) flash_id: Option<FlashId>,
    /// The session's port is the native USB one (no baud on the wire).
    pub(super) native: bool,
}

/// Runs [`RAM_IMAGE`] on the ROM session open in `session`, then the firmware's tests of `plan`
/// ([`super::firmware::plan`]), recording every outcome. The caller still owes the board its hard
/// reset, whatever happened here.
///
/// When the load does not happen or fails, the tests of `plan` are SKIP `not run:
/// load/ram-image failed` (or `skipped`), spec §8.
pub(super) fn run(session: &mut Session, options: &OnBoard, facts: &Facts, plan: &[Planned]) {
    let (image, bytes) = match prepare(options, facts) {
        Ok(ready) => ready,
        Err(outcome) => {
            let skipped = outcome.state() == State::Skip;
            session.record(RAM_IMAGE, *outcome);
            not_run(session, plan, skipped);
            return;
        }
    };
    if !session.begin(RAM_IMAGE) {
        return;
    }
    let start = session.clock.now_ms();
    let mut meter = Meter::new(bytes, (!facts.native).then_some(LOAD_BAUD));
    let observer = &mut *session.observer;
    let load = session
        .probe
        .load_ram(&image, LOAD_BAUD, &mut |step| {
            if let Some(loading) = meter.step(&step) {
                observer(Progress::Loading(loading));
            }
        })
        .map_err(|error| format!("{error} during the RAM load"));
    let loaded = match load {
        Ok(stats) => Loaded {
            start,
            bytes,
            load_ms: stats.elapsed.as_millis(),
        },
        Err(reason) => {
            let ms = session.clock.now_ms().saturating_sub(start);
            session.record(RAM_IMAGE, Outcome::fail(&reason, ms, None, None));
            not_run(session, plan, false);
            return;
        }
    };
    (session.observer)(Progress::AwaitingFirmware);
    let no_sector = match options {
        OnBoard::Confirmed {
            flash_write: false, ..
        } => Some(FLASH_WRITE_OFF),
        _ => None,
    };
    converse(session, facts, plan, &loaded, no_sector);
}

/// Turns the probe's per-block progress into at most one [`Loading`] per percent (and the last
/// block), so a 200 KiB image does not flood the UI's channel.
struct Meter {
    total: u64,
    baud: Option<u32>,
    sent: u64,
    shown: Option<u64>,
}

impl Meter {
    fn new(total: u64, baud: Option<u32>) -> Meter {
        Meter {
            total,
            baud,
            sent: 0,
            shown: None,
        }
    }

    fn step(&mut self, step: &LoadProgress) -> Option<Loading> {
        let sent = u64::try_from(step.blocks_sent.saturating_mul(step.block_size))
            .unwrap_or(u64::MAX)
            .min(self.total);
        if sent < self.sent && self.baud.is_some() {
            // Counting from 0 again: the probe retries the load at the ROM's own speed.
            self.baud = Some(ROM_BAUD);
            self.shown = None;
        }
        self.sent = sent;
        let percent = sent.saturating_mul(100) / self.total.max(1);
        if self.shown == Some(percent) && sent != self.total {
            return None;
        }
        self.shown = Some(percent);
        Some(Loading {
            sent,
            total: self.total,
            baud: self.baud,
        })
    }
}

/// The load that worked, for the outcome of [`RAM_IMAGE`] once the image has said `hello`.
struct Loaded {
    start: u64,
    bytes: u64,
    load_ms: u128,
}

/// Every test of `plan` did not run because the load failed (or was skipped).
fn not_run(session: &mut Session, plan: &[Planned], skipped: bool) {
    let verb = if skipped { "skipped" } else { "failed" };
    let reason = format!("not run: {RAM_IMAGE} {verb}");
    for test in plan {
        session.record(test.id, Outcome::skip(&reason));
    }
}

/// The image for this board and how many bytes of it go to RAM, or the outcome that says why
/// there is none. Touches only the PC's disk.
fn prepare(options: &OnBoard, facts: &Facts) -> Result<(RamImage, u64), Box<Outcome>> {
    let fail = |reason: &str| Box::new(Outcome::fail(reason, 0, None, None));
    let skip = |reason: &str| Box::new(Outcome::skip(reason));
    let OnBoard::Confirmed { firmware_dir, .. } = options else {
        return Err(skip(SKIP_NOT_CONFIRMED));
    };
    let Some(revision) = facts.revision else {
        return Err(skip(&format!("not run: {REVISION} failed")));
    };
    let Some(dir) = firmware_dir else {
        return Err(fail(FAIL_NO_FIRMWARE_DIR));
    };
    let target = facts.caps.target;
    // An unreadable folder has no image either; the path in the reason says where to look.
    let candidates = image::scan(dir, target).unwrap_or_default();
    if candidates.is_empty() {
        return Err(fail(&format!(
            "test firmware for {target} not found in {}",
            dir.display()
        )));
    }
    let chosen =
        image::select(&candidates, facts.caps.chip, revision).map_err(|error| match error {
            ImageError::NoImage { .. } => skip(&error.to_string()),
            ImageError::Ambiguous { .. } => fail(&error.to_string()),
        })?;
    let image = chosen
        .load()
        .map_err(|error| fail(&format!("cannot read {}: {error}", chosen.label)))?;
    let bytes = image::ram_bytes(&image.elf).ok_or_else(|| {
        fail(&format!(
            "{} in {} is not a test image",
            image::ELF_NAME,
            chosen.label
        ))
    })?;
    Ok((image, bytes))
}

/// Talks to the image that just started until its session is over, recording [`RAM_IMAGE`]
/// when the image says who it is (or why the load failed), and each test of `plan` as it ends.
fn converse(
    session: &mut Session,
    facts: &Facts,
    plan: &[Planned],
    loaded: &Loaded,
    no_sector: Option<&str>,
) {
    const LOST: &str = "during the session with the test firmware";
    let expected = Expected {
        fw: env!("CARGO_PKG_VERSION").to_owned(),
        target: facts.caps.target.to_owned(),
        mac: facts.mac,
    };
    let mut rules = rules::Facts {
        caps: facts.caps,
        psram: facts.psram.as_ref().map(Option::as_ref),
        flash_id: facts.flash_id,
        rom_md5: None,
        pure_image: false,
        no_sector,
    };
    let mut board = BoardSession::new(expected, plan, session.clock.now_ms());
    let mut framer = LineFramer::new();
    let mut buf = [0u8; 512];
    let mut empty_reads = 0;
    let mut answered = false;
    while !board.is_over() {
        let read = session.probe.console_read(&mut buf, POLL);
        let now = session.clock.now_ms();
        let mut actions = VecDeque::new();
        match read {
            Ok(n) => {
                framer.push(buf.get(..n).unwrap_or_default(), &mut |line| {
                    actions.extend(board.item(now, line.classify()));
                });
                actions.extend(board.tick(now));
                empty_reads = if n == 0 { empty_reads + 1 } else { 0 };
                if empty_reads > max_empty_reads(plan) {
                    actions.extend(board.fail(now, "the firmware stopped responding"));
                }
            }
            Err(error) => actions.extend(board.fail(now, &format!("{error} {LOST}"))),
        }
        while let Some(action) = actions.pop_front() {
            match action {
                Action::SendRun => {
                    if let Err(error) = session.probe.console_write(&run_line(None)) {
                        actions.extend(board.fail(now, &format!("{error} {LOST}")));
                    }
                }
                Action::Loaded { fw, image } => {
                    answered = true;
                    rules.pure_image = image == Image::Pure;
                    let read = format!(
                        "{} bytes in {} ms, firmware {fw}",
                        loaded.bytes, loaded.load_ms
                    );
                    let ms = now.saturating_sub(loaded.start);
                    let outcome = Outcome::pass(ms, None, Some(SafeText::from_board(&read)));
                    session.record(RAM_IMAGE, outcome);
                }
                Action::LoadFailed { reason } => {
                    answered = true;
                    let ms = now.saturating_sub(loaded.start);
                    session.record(RAM_IMAGE, Outcome::fail(&reason, ms, None, None));
                    not_run(session, plan, false);
                }
                Action::Started(id) => session.announce(id),
                Action::Finished(id, ended) => {
                    session.record(id, rules::judge(id, ended, &rules));
                }
            }
        }
    }
    if !answered {
        // Unreachable: the session ends only through a hello that matched or a failure.
        let ms = session.clock.now_ms().saturating_sub(loaded.start);
        let outcome = Outcome::fail("the firmware stopped responding", ms, None, None);
        session.record(RAM_IMAGE, outcome);
        not_run(session, plan, false);
    }
}

/// Empty console reads in a row after which the session ends even if the clock says otherwise:
/// ten times what the timeouts of the session allow, so it never decides before they do.
fn max_empty_reads(plan: &[Planned]) -> u64 {
    let poll = u64::try_from(POLL.as_millis()).unwrap_or(u64::MAX);
    let session = plan.iter().fold(
        HELLO_TIMEOUT_MS + RUN_TIMEOUT_MS + DONE_MARGIN_MS,
        |sum, test| sum.saturating_add(test.timeout_ms),
    );
    session.saturating_mul(10) / poll
}

#[cfg(test)]
mod tests;
