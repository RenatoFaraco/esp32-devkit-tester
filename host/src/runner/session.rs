//! The session with the RAM test image, as a pure state machine (spec `result-protocol.md`
//! §6–§7).
//!
//! [`BoardSession`] is fed what the console said ([`Item`]s of the parser) and the time, and
//! answers with [`Action`]s: send `run`, the load is accepted, a test started or ended. It does no
//! I/O and reads no clock; `onboard` does both.
//!
//! # Phases
//! 1. **Hello:** the first `hello` must come within [`HELLO_TIMEOUT_MS`] and match what the host
//!    expects (protocol, version, target, MAC). Until then nothing else counts.
//! 2. **Run:** one `run` per `hello`; the first `begin`, or a `done` (an image with no suites),
//!    must come within [`RUN_TIMEOUT_MS`] of the first `run`. That accepts the load.
//! 3. **Suites:** `begin`, `start`, `test`, `end`, until `done`.
//!
//! In phases 1 and 2 a failure is the failure of the load ([`Action::LoadFailed`]); in phase 3 it
//! belongs to the test in flight, or to the next planned one, and the tests after it are
//! [`Ended::NotRun`].
//!
//! # The plan is a parameter
//! The tests the host knows, with their timeouts, come from the caller ([`Planned`]); every one of
//! them ends exactly once after the load is accepted. A name the host does not know is ignored and
//! noted. A test ends at the `end` of its suite, not at its `test` record: until then a second
//! record for it can still turn it into a failure (the worst counts, spec §7).

use std::collections::VecDeque;

use crate::probe::protocol::{Counts, Image, Item, Message, State};
use crate::report::{SafeText, TestId};
use crate::transport::Mac;

/// From the jump to the first valid `hello` (spec §6).
pub const HELLO_TIMEOUT_MS: u64 = 5_000;
/// From the first `run` to the first `begin` or `done` (spec §6).
pub const RUN_TIMEOUT_MS: u64 = 2_000;
/// Between two records while no test is in flight (spec §6).
pub const RECORD_TIMEOUT_MS: u64 = 2_000;
/// Added to the sum of the planned timeouts: the ceiling of the whole third phase (spec §6).
pub const DONE_MARGIN_MS: u64 = 10_000;
/// How long a reset banner without its reason waits for the `rst:0x…` line that follows it.
pub const RESET_REASON_MS: u64 = 200;
/// Log lines kept for diagnosis (spec §7).
pub const LOG_LINES: usize = 64;

/// The protocol version this host speaks (spec §11).
const PROTO: u32 = 1;

/// What the `hello` must say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    /// The host's own version: image and host are one release (spec §11).
    pub fw: String,
    /// ESP-IDF target of the chip the ROM identified.
    pub target: String,
    /// MAC the ROM read.
    pub mac: Mac,
}

/// A test the host knows, run by the firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Planned {
    /// The test.
    pub id: TestId,
    /// From its `start` to its `test` record (spec §8).
    pub timeout_ms: u64,
}

/// How a planned test ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The firmware's result; the host's rules (spec §8) still apply to a `pass`.
    Board {
        /// State on the board.
        state: State,
        /// Duration measured on the board.
        ms: u64,
        /// The value read, in the wire format, sanitized.
        read: Option<SafeText>,
        /// Why, sanitized.
        msg: Option<SafeText>,
        /// What the PC's clock measured from receiving the test's `start` to receiving its
        /// `test`; `None` without a `start` (a `skip` needs none, spec §10).
        host_ms: Option<u64>,
    },
    /// The host failed it (timeout, reset, no valid result...).
    Failed {
        /// Why.
        reason: String,
        /// Time since its `start`, 0 if that is not known.
        ms: u64,
    },
    /// It did not run because `cause` ended the session.
    NotRun {
        /// The test that failed.
        cause: TestId,
    },
}

/// What the caller has to do or to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Send the `run` line.
    SendRun,
    /// The `hello` matched and the firmware started: `load/ram-image` passed.
    Loaded {
        /// Firmware version of the `hello`.
        fw: String,
        /// Which RAM image it is (`image=` of the `hello`).
        image: Image,
    },
    /// `load/ram-image` failed; the session is over.
    LoadFailed {
        /// Why.
        reason: String,
    },
    /// A planned test is in flight.
    Started(TestId),
    /// A planned test ended.
    Finished(TestId, Ended),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    Hello {
        deadline: u64,
    },
    Run {
        deadline: u64,
        fw: String,
        image: Image,
    },
    Suites {
        deadline: u64,
    },
    Over,
}

/// One planned test and what is known about it.
#[derive(Debug)]
struct Entry {
    planned: Planned,
    /// Result of its first `test` record, or the failure that replaced it. Final at the suite's
    /// `end`.
    result: Option<Ended>,
    finished: bool,
}

/// The suite between `begin` and `end`.
#[derive(Debug)]
struct OpenSuite {
    name: String,
    tests: Vec<String>,
    /// [`BoardSession::corrupt`] when it began.
    corrupt_before: usize,
}

/// What is running between a `start` and its `test`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InFlight {
    Nothing,
    /// Index in the entries, and when it started.
    Known(usize, u64),
    /// A test this host does not know: only the ceiling of the whole phase applies.
    Unknown,
}

/// The state machine (see the module docs).
#[derive(Debug)]
pub struct BoardSession {
    expected: Expected,
    entries: Vec<Entry>,
    phase: Phase,
    suite: Option<OpenSuite>,
    in_flight: InFlight,
    /// When the last record that moves the third phase came.
    last_record: u64,
    /// A reset banner came; its reason may still follow until this time.
    reset_until: Option<u64>,
    corrupt: usize,
    received: Counts,
    log: VecDeque<SafeText>,
}

impl BoardSession {
    /// A session whose image started running at `now` (milliseconds of any monotonic clock).
    pub fn new(expected: Expected, plan: &[Planned], now: u64) -> BoardSession {
        BoardSession {
            expected,
            entries: plan
                .iter()
                .map(|planned| Entry {
                    planned: *planned,
                    result: None,
                    finished: false,
                })
                .collect(),
            phase: Phase::Hello {
                deadline: now.saturating_add(HELLO_TIMEOUT_MS),
            },
            suite: None,
            in_flight: InFlight::Nothing,
            last_record: now,
            reset_until: None,
            corrupt: 0,
            received: Counts {
                pass: 0,
                fail: 0,
                skip: 0,
            },
            log: VecDeque::new(),
        }
    }

    /// Whether nothing more is expected from the console.
    pub fn is_over(&self) -> bool {
        self.phase == Phase::Over
    }

    /// The last [`LOG_LINES`] console lines that were not valid records, sanitized, oldest first,
    /// with the host's own notes (in square brackets) about what it ignored.
    pub fn log(&self) -> impl Iterator<Item = &SafeText> {
        self.log.iter()
    }

    /// Corrupted records so far.
    pub fn corrupt(&self) -> usize {
        self.corrupt
    }

    /// One console line, as the parser classified it.
    pub fn item(&mut self, now: u64, item: Item) -> Vec<Action> {
        let mut out = Vec::new();
        if self.is_over() {
            return out;
        }
        match item {
            Item::Log(bytes) => self.keep(&bytes),
            Item::TooLong => self.note("[line too long]"),
            Item::Corrupt { why, log_prefix } => {
                self.keep(&log_prefix);
                self.corrupt = self.corrupt.saturating_add(1);
                self.note(&format!("[corrupted record: {why}]"));
            }
            Item::Reset { rst: Some(rst) } => self.reset(now, Some(&rst), &mut out),
            // `ESP-ROM:…` comes first, the reason a few lines later.
            Item::Reset { rst: None } => {
                self.reset_until
                    .get_or_insert(now.saturating_add(RESET_REASON_MS));
            }
            Item::Record { msg, log_prefix } => {
                self.keep(&log_prefix);
                // After a reset banner the image is gone: nothing it seems to say counts.
                if self.reset_until.is_none() {
                    self.message(now, msg, &mut out);
                }
            }
        }
        out
    }

    /// Time passed: applies the timeouts. Call it at least every few hundred milliseconds.
    pub fn tick(&mut self, now: u64) -> Vec<Action> {
        let mut out = Vec::new();
        if self.is_over() {
            return out;
        }
        if let Some(until) = self.reset_until {
            if now >= until {
                self.reset(now, None, &mut out);
            }
            return out;
        }
        if let Some(reason) = self.expired(now) {
            out = self.fail(now, &reason);
        }
        out
    }

    /// Which deadline passed, as the reason of the failure.
    fn expired(&self, now: u64) -> Option<String> {
        const SILENT: &str = "the firmware stopped responding";
        match &self.phase {
            Phase::Hello { deadline } => (now >= *deadline).then(|| {
                format!(
                    "no hello from the test firmware within {} s",
                    HELLO_TIMEOUT_MS / 1000
                )
            }),
            Phase::Run { deadline, .. } => {
                (now >= *deadline).then(|| "the firmware did not start after run".to_owned())
            }
            Phase::Suites { deadline } => match self.in_flight {
                InFlight::Known(index, start) => {
                    let timeout = self.entries.get(index)?.planned.timeout_ms;
                    (now.saturating_sub(start) >= timeout)
                        .then(|| format!("timeout after {timeout} ms"))
                }
                InFlight::Unknown => (now >= *deadline).then(|| SILENT.to_owned()),
                InFlight::Nothing => (now >= *deadline
                    || now.saturating_sub(self.last_record) >= RECORD_TIMEOUT_MS)
                    .then(|| SILENT.to_owned()),
            },
            Phase::Over => None,
        }
    }

    /// The session died (timeout, reset, port gone...): fails the load, or the test in flight
    /// (else the next planned one), and marks the rest as not run. Results that had already
    /// arrived stand.
    pub fn fail(&mut self, now: u64, reason: &str) -> Vec<Action> {
        let mut out = Vec::new();
        match self.phase {
            Phase::Over => return out,
            Phase::Hello { .. } | Phase::Run { .. } => out.push(Action::LoadFailed {
                reason: reason.to_owned(),
            }),
            Phase::Suites { .. } => {
                let (running, ms) = match self.in_flight {
                    InFlight::Known(index, start) => (Some(index), now.saturating_sub(start)),
                    InFlight::Nothing | InFlight::Unknown => (None, 0),
                };
                let culprit = running.or_else(|| {
                    self.entries
                        .iter()
                        .position(|entry| !entry.finished && entry.result.is_none())
                });
                let mut cause = None;
                if let Some(entry) = culprit.and_then(|index| self.entries.get_mut(index)) {
                    cause = Some(entry.planned.id);
                    entry.result = Some(Ended::Failed {
                        reason: reason.to_owned(),
                        ms,
                    });
                }
                for entry in &mut self.entries {
                    let not_run = cause.map(|cause| Ended::NotRun { cause });
                    if let Some(ended) = entry.result.take().or(not_run) {
                        entry.finish(ended, &mut out);
                    }
                }
            }
        }
        self.note(&format!("[session ended: {reason}]"));
        self.phase = Phase::Over;
        out
    }

    fn reset(&mut self, now: u64, rst: Option<&str>, out: &mut Vec<Action>) {
        let mut reason = "board reset during the test".to_owned();
        if let Some(rst) = rst {
            reason.push_str(&format!(" ({})", SafeText::from_board(rst)));
        }
        out.extend(self.fail(now, &reason));
    }

    fn message(&mut self, now: u64, msg: Message, out: &mut Vec<Action>) {
        if let Message::Abort { msg } = &msg {
            let reason = format!(
                "the test firmware gave up: {}",
                SafeText::from_board(&msg.lossy())
            );
            out.extend(self.fail(now, &reason));
            return;
        }
        match (&self.phase, &msg) {
            (
                Phase::Hello { .. },
                Message::Hello {
                    proto,
                    fw,
                    target,
                    mac,
                    image,
                    ..
                },
            ) => {
                if let Some(reason) = self.mismatch(*proto, fw, target, *mac) {
                    out.extend(self.fail(now, &reason));
                } else {
                    self.phase = Phase::Run {
                        deadline: now.saturating_add(RUN_TIMEOUT_MS),
                        fw: fw.clone(),
                        image: image.clone(),
                    };
                    out.push(Action::SendRun);
                }
            }
            (Phase::Hello { .. }, _) => self.note("[record before the hello ignored]"),
            // The first `run` may have been lost: one per hello, under the same deadline.
            (Phase::Run { .. }, Message::Hello { .. }) => out.push(Action::SendRun),
            (Phase::Run { fw, image, .. }, Message::Begin { .. } | Message::Done { .. }) => {
                out.push(Action::Loaded {
                    fw: fw.clone(),
                    image: image.clone(),
                });
                let planned = self.entries.iter().fold(DONE_MARGIN_MS, |sum, entry| {
                    sum.saturating_add(entry.planned.timeout_ms)
                });
                self.phase = Phase::Suites {
                    deadline: now.saturating_add(planned),
                };
                self.suite_message(now, msg, out);
            }
            (Phase::Run { .. }, _) => self.note("[record before the first begin ignored]"),
            (Phase::Suites { .. }, _) => self.suite_message(now, msg, out),
            (Phase::Over, _) => {}
        }
    }

    /// The first field of the `hello` that is not what the host expects (spec §7).
    fn mismatch(&self, proto: u32, fw: &str, target: &str, mac: Mac) -> Option<String> {
        let want = &self.expected;
        if proto != PROTO {
            Some(format!(
                "firmware speaks protocol {proto} but the host expects {PROTO}"
            ))
        } else if fw != want.fw {
            Some(format!("firmware {fw} but the host expects {}", want.fw))
        } else if target != want.target {
            Some(format!(
                "firmware is for {target} but the board is {}",
                want.target
            ))
        } else if mac != want.mac {
            Some(format!(
                "firmware read MAC {mac} but the board is {}",
                want.mac
            ))
        } else {
            None
        }
    }

    fn suite_message(&mut self, now: u64, msg: Message, out: &mut Vec<Action>) {
        match msg {
            Message::Begin { suite, tests } => self.begin(suite, tests, out),
            Message::Start { suite, name } => {
                let known = self
                    .find(&suite, &name)
                    .filter(|_| self.in_open_suite(&suite, &name))
                    .and_then(|index| Some((index, self.entries.get(index)?)))
                    .filter(|(_, entry)| !entry.finished && entry.result.is_none())
                    .map(|(index, entry)| (index, entry.planned.id));
                if let Some((index, id)) = known {
                    out.push(Action::Started(id));
                    self.in_flight = InFlight::Known(index, now);
                } else {
                    self.note(&format!("[start of {suite}/{name} ignored]"));
                    self.in_flight = InFlight::Unknown;
                }
            }
            Message::Test {
                suite,
                name,
                state,
                ms,
                read,
                msg,
            } => {
                let count = match state {
                    State::Pass => &mut self.received.pass,
                    State::Fail => &mut self.received.fail,
                    State::Skip => &mut self.received.skip,
                };
                *count = count.saturating_add(1);
                let host_ms = match self.in_flight {
                    InFlight::Known(index, start) if self.find(&suite, &name) == Some(index) => {
                        Some(now.saturating_sub(start))
                    }
                    _ => None,
                };
                let ended = Ended::Board {
                    state,
                    ms,
                    host_ms,
                    read: read.map(|text| SafeText::from_board(&text.lossy())),
                    msg: msg.map(|text| SafeText::from_board(&text.lossy())),
                };
                self.result(&suite, &name, ended, out);
            }
            Message::End { suite, .. } => {
                if self.suite.as_ref().is_some_and(|open| open.name == suite) {
                    self.close_suite(out);
                } else {
                    self.note(&format!("[end of {suite} without its begin]"));
                }
            }
            Message::Done { counts } => {
                self.close_suite(out);
                for entry in &mut self.entries {
                    entry.finish(unplanned(), out);
                }
                let got = self.received;
                if counts != got {
                    self.note(&format!(
                        "[done says {} pass, {} fail, {} skip; received {}, {}, {}]",
                        counts.pass, counts.fail, counts.skip, got.pass, got.fail, got.skip
                    ));
                }
                self.phase = Phase::Over;
            }
            // A late hello, our own run echoed, a verb of a newer firmware: not progress.
            _ => return,
        }
        self.last_record = now;
    }

    fn begin(&mut self, suite: String, tests: Vec<String>, out: &mut Vec<Action>) {
        if self.suite.is_some() {
            self.note("[begin without the end of the previous suite]");
            self.close_suite(out);
        }
        for entry in &mut self.entries {
            let id = entry.planned.id;
            if id.suite.as_str() == suite && !tests.iter().any(|name| name == id.name) {
                entry.finish(unplanned(), out);
            }
        }
        for name in &tests {
            if self.find(&suite, name).is_none() {
                self.note(&format!("[{suite}/{name} is not in this host's catalog]"));
            }
        }
        self.in_flight = InFlight::Nothing;
        self.suite = Some(OpenSuite {
            name: suite,
            tests,
            corrupt_before: self.corrupt,
        });
    }

    /// A `test` record for `suite/name`.
    fn result(&mut self, suite: &str, name: &str, ended: Ended, out: &mut Vec<Action>) {
        let found = self.find(suite, name);
        match self.in_flight {
            InFlight::Known(running, _) if found != Some(running) => {}
            _ => self.in_flight = InFlight::Nothing,
        }
        let inside = self.in_open_suite(suite, name);
        let Some(entry) = found.and_then(|index| self.entries.get_mut(index)) else {
            self.note(&format!("[result of unknown test {suite}/{name} ignored]"));
            return;
        };
        if entry.finished {
            self.note(&format!("[late result of {suite}/{name} ignored]"));
        } else if !inside {
            entry.finish(failed("result outside its suite".to_owned()), out);
        } else if entry.result.is_some() {
            entry.result = Some(failed("duplicate result line".to_owned()));
        } else {
            entry.result = Some(ended);
        }
    }

    /// Ends the open suite, if any: its tests get their final outcome, in plan order.
    fn close_suite(&mut self, out: &mut Vec<Action>) {
        self.in_flight = InFlight::Nothing;
        let Some(open) = self.suite.take() else {
            return;
        };
        let corrupted = self.corrupt.saturating_sub(open.corrupt_before);
        for entry in &mut self.entries {
            if entry.planned.id.suite.as_str() == open.name {
                let ended = entry.result.take().unwrap_or_else(|| {
                    failed(format!("no valid result line ({corrupted} corrupted)"))
                });
                entry.finish(ended, out);
            }
        }
    }

    fn find(&self, suite: &str, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| {
            entry.planned.id.suite.as_str() == suite && entry.planned.id.name == name
        })
    }

    /// Whether `suite` is the open one and its `begin` listed `name`.
    fn in_open_suite(&self, suite: &str, name: &str) -> bool {
        self.suite
            .as_ref()
            .is_some_and(|open| open.name == suite && open.tests.iter().any(|test| test == name))
    }

    /// Keeps board bytes in the log, sanitized.
    fn keep(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.push_log(SafeText::from_board(&String::from_utf8_lossy(bytes)));
        }
    }

    fn note(&mut self, text: &str) {
        self.push_log(SafeText::from_host(text));
    }

    fn push_log(&mut self, line: SafeText) {
        if self.log.len() >= LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }
}

impl Entry {
    /// Reports the test's outcome, once.
    fn finish(&mut self, ended: Ended, out: &mut Vec<Action>) {
        if !self.finished {
            self.finished = true;
            out.push(Action::Finished(self.planned.id, ended));
        }
    }
}

/// A failure the host decided, with no duration of its own.
fn failed(reason: String) -> Ended {
    Ended::Failed { reason, ms: 0 }
}

/// A test of the host's catalog the firmware never announced (spec §7).
fn unplanned() -> Ended {
    failed("the firmware did not plan this test".to_owned())
}

#[cfg(test)]
mod tests;
