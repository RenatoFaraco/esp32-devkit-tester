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
use super::{RAM_IMAGE, REVISION, Session};
use crate::chips::ChipCaps;
use crate::image::{self, ImageError};
use crate::probe::protocol::{LineFramer, run_line};
use crate::probe::{RamImage, Revision};
use crate::report::{Outcome, SafeText};
use crate::transport::Mac;

/// SKIP reason without the user's consent (spec §8).
pub const SKIP_NOT_CONFIRMED: &str = "needs confirmation (TUI) or --yes";

/// FAIL reason when the load was confirmed but nobody said where the images are (spec §8).
pub const FAIL_NO_FIRMWARE_DIR: &str =
    "no test firmware folder: use --firmware-dir or DKT_FIRMWARE_DIR";

/// Wire speed of the load on a USB-UART bridge (measured on the bench in #78).
const LOAD_BAUD: u32 = 460_800;

/// Longest wait of one console read: how often the timeouts are looked at.
const POLL: Duration = Duration::from_millis(100);

/// The firmware's tests this host knows. None yet: the suites come with #82, and a test may only
/// enter here together with its suite in the firmware (spec §7, "did not plan this test").
const PLAN: [Planned; 0] = [];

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
    },
}

/// What the ROM said about the board, needed to choose the image and to check its `hello`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Facts {
    /// Capability row of the chip.
    pub(super) caps: &'static ChipCaps,
    /// The board's MAC.
    pub(super) mac: Mac,
    /// Silicon revision, when `rom/revision` read it.
    pub(super) revision: Option<Revision>,
}

/// Runs [`RAM_IMAGE`] on the ROM session open in `session` and records its outcome. The caller
/// still owes the board its hard reset, whatever happened here.
pub(super) fn run(session: &mut Session, options: &OnBoard, facts: Facts) {
    let (image, bytes) = match prepare(options, facts) {
        Ok(ready) => ready,
        Err(outcome) => {
            session.record(RAM_IMAGE, *outcome);
            return;
        }
    };
    if !session.begin(RAM_IMAGE) {
        return;
    }
    let start = session.clock.now_ms();
    let loaded = session
        .probe
        .load_ram(&image, LOAD_BAUD, &mut |_| {})
        .map_err(|error| format!("{error} during the RAM load"))
        .and_then(|stats| Ok((stats, converse(session, facts)?)));
    let ms = session.clock.now_ms().saturating_sub(start);
    let outcome = match loaded {
        Ok((stats, fw)) => {
            let read = format!(
                "{bytes} bytes in {} ms, firmware {fw}",
                stats.elapsed.as_millis()
            );
            Outcome::pass(ms, None, Some(SafeText::from_board(&read)))
        }
        Err(reason) => Outcome::fail(&reason, ms, None, None),
    };
    session.record(RAM_IMAGE, outcome);
}

/// The image for this board and how many bytes of it go to RAM, or the outcome that says why
/// there is none. Touches only the PC's disk.
fn prepare(options: &OnBoard, facts: Facts) -> Result<(RamImage, u64), Box<Outcome>> {
    let fail = |reason: &str| Box::new(Outcome::fail(reason, 0, None, None));
    let skip = |reason: &str| Box::new(Outcome::skip(reason));
    let OnBoard::Confirmed { firmware_dir } = options else {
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

/// Talks to the image that just started until its session is over: the version it said in the
/// `hello`, or why the load failed.
fn converse(session: &mut Session, facts: Facts) -> Result<String, String> {
    const LOST: &str = "during the session with the test firmware";
    let expected = Expected {
        fw: env!("CARGO_PKG_VERSION").to_owned(),
        target: facts.caps.target.to_owned(),
        mac: facts.mac,
    };
    let mut board = BoardSession::new(expected, &PLAN, session.clock.now_ms());
    let mut framer = LineFramer::new();
    let mut buf = [0u8; 512];
    let mut empty_reads = 0;
    let mut loaded = Err("the firmware stopped responding".to_owned());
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
                if empty_reads > max_empty_reads() {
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
                Action::Loaded { fw } => loaded = Ok(fw),
                Action::LoadFailed { reason } => loaded = Err(reason),
                // PLAN is empty: there is no test to announce.
                Action::Started(_) | Action::Finished(..) => {}
            }
        }
    }
    loaded
}

/// Empty console reads in a row after which the session ends even if the clock says otherwise:
/// ten times what the timeouts of the session allow, so it never decides before they do.
fn max_empty_reads() -> u64 {
    let poll = u64::try_from(POLL.as_millis()).unwrap_or(u64::MAX);
    let session = PLAN.iter().fold(
        HELLO_TIMEOUT_MS + RUN_TIMEOUT_MS + DONE_MARGIN_MS,
        |sum, test| sum.saturating_add(test.timeout_ms),
    );
    session.saturating_mul(10) / poll
}

#[cfg(test)]
mod tests;
