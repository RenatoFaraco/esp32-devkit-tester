//! Every row of the `load/ram-image` table (spec §8), on a fake C6 whose console is scripted and
//! whose silence moves the clock.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::image::testing::FirmwareDir;
use crate::probe::fake::{ConsoleStep, FakeProbe, Step};
use crate::probe::protocol::{Item, encode};
use crate::probe::{Probe, ProbeError};
use crate::report::{BoardInfo, HardReset, Run, State};
use crate::runner::{Clock, Progress};
use crate::transport::PortDesc;

const MAC: &str = "e8:f6:0a:f7:ff:d4";
const VERSION: &str = env!("CARGO_PKG_VERSION");

struct SharedClock(Arc<AtomicU64>);

impl Clock for SharedClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// One console line: a record with its CRC and `CRLF`.
fn rec(verb: &str, pairs: &[(&str, &str)]) -> ConsoleStep {
    let pairs: Vec<(&str, &[u8])> = pairs.iter().map(|(k, v)| (*k, v.as_bytes())).collect();
    let mut line = encode(verb, &pairs);
    line.extend_from_slice(b"\r\n");
    ConsoleStep::Bytes(line)
}

fn hello(fw: &str) -> ConsoleStep {
    rec(
        "hello",
        &[
            ("proto", "1"),
            ("fw", fw),
            ("target", "esp32c6"),
            ("mac", MAC),
            ("image", "full"),
        ],
    )
}

fn done() -> ConsoleStep {
    rec("done", &[("pass", "0"), ("fail", "0"), ("skip", "0")])
}

fn log(text: &str) -> ConsoleStep {
    ConsoleStep::Bytes(format!("{text}\r\n").into_bytes())
}

fn confirmed(dir: &Path) -> OnBoard {
    OnBoard::Confirmed {
        firmware_dir: Some(dir.to_owned()),
    }
}

fn fake(target: &str) -> FakeProbe {
    FakeProbe::from_fixture(target).unwrap()
}

/// Runs the test alone on a connected fake; gives its outcome, the probe and what was announced.
fn run_on(
    probe: FakeProbe,
    options: &OnBoard,
    revision: Option<Revision>,
) -> (Outcome, FakeProbe, Vec<Progress>) {
    let time = Arc::new(AtomicU64::new(0));
    let mut probe = probe.with_time(Arc::clone(&time));
    let port = PortDesc {
        name: "fake".to_owned(),
        usb: None,
    };
    probe.connect(&port).unwrap();
    let caps = probe.chip().unwrap().caps();
    let board = BoardInfo {
        chip: None,
        mac: None,
        ports: Vec::new(),
    };
    let mut run_model = Run::new(VERSION, board, vec![RAM_IMAGE]);
    let mut progress = Vec::new();
    run(
        &mut Session {
            probe: &mut probe,
            clock: &SharedClock(time),
            run: &mut run_model,
            observer: &mut |event| progress.push(event),
        },
        options,
        Facts {
            caps,
            mac: Mac::parse(MAC).unwrap(),
            revision,
        },
    );
    let report = run_model.complete(HardReset::done());
    (report.tests()[0].outcome.clone(), probe, progress)
}

fn v0_2() -> Option<Revision> {
    Some(Revision { major: 0, minor: 2 })
}

/// The C6 with an image on disk and this console script.
fn run_script(script: Vec<ConsoleStep>) -> (Outcome, FakeProbe) {
    let dir = FirmwareDir::new().with_image("build-esp32c6", "esp32c6", 0, 99);
    let probe = fake("esp32c6").with_console_script(script);
    let (outcome, probe, _) = run_on(probe, &confirmed(dir.path()), v0_2());
    (outcome, probe)
}

#[track_caller]
fn assert_outcome(outcome: &Outcome, state: State, reason: &str) {
    assert_eq!(
        (outcome.state(), outcome.reason().map(SafeText::as_str)),
        (state, Some(reason))
    );
}

#[test]
fn loads_greets_and_passes() {
    let dir = FirmwareDir::new().with_image("build-esp32c6", "esp32c6", 0, 99);
    let probe = fake("esp32c6").with_console_script([
        log("I (31) cpu_start: Unicore app"),
        ConsoleStep::Silence(Duration::from_millis(300)),
        hello(VERSION),
        ConsoleStep::AwaitWrite,
        done(),
    ]);
    let (outcome, probe, progress) = run_on(probe, &confirmed(dir.path()), v0_2());
    assert_eq!(outcome.state(), State::Pass, "{outcome:?}");
    // 16 bytes of code and 8 of data: what the fake ELF puts in RAM.
    assert_eq!(
        outcome.read().map(SafeText::as_str),
        Some(format!("24 bytes in 0 ms, firmware {VERSION}").as_str())
    );
    assert_eq!(outcome.duration_ms(), 300);
    assert_eq!(probe.loaded(), Some("build-esp32c6"));
    assert_eq!(probe.written(), run_line(None));
    assert!(String::from_utf8_lossy(probe.written()).contains("flash-sector=none"));
    assert_eq!(progress[0], Progress::Started(RAM_IMAGE));
    assert_eq!(progress.len(), 2);
}

#[test]
fn a_lost_run_is_sent_again_on_the_next_hello() {
    let (outcome, probe) = run_script(vec![
        hello(VERSION),
        ConsoleStep::Silence(Duration::from_millis(500)),
        hello(VERSION),
        done(),
    ]);
    assert_eq!(outcome.state(), State::Pass, "{outcome:?}");
    assert_eq!(probe.written(), run_line(None).repeat(2));
}

#[test]
fn without_consent_the_probe_is_not_touched() {
    let (outcome, probe, progress) = run_on(fake("esp32c6"), &OnBoard::NotConfirmed, v0_2());
    assert_outcome(&outcome, State::Skip, SKIP_NOT_CONFIRMED);
    assert_eq!(probe.calls(), [Step::Connect, Step::Chip]);
    assert_eq!(progress.len(), 1);
}

#[test]
fn nothing_is_loaded_when_no_image_can_be_chosen() {
    let empty = FirmwareDir::new();
    let missing = empty.path().join("nope");
    let not_found =
        |dir: &Path| format!("test firmware for esp32c6 not found in {}", dir.display());
    let two = FirmwareDir::new()
        .with_image("build-esp32c6", "esp32c6", 0, 99)
        .with_image("build-esp32c6-b", "esp32c6", 0, 99);
    let newer = FirmwareDir::new().with_image("build-esp32c6", "esp32c6", 100, 199);
    let text = FirmwareDir::new().with_file("build-esp32c6", "esp32c6", 0, 99, b"not an ELF");
    for (options, revision, state, reason) in [
        (
            confirmed(empty.path()),
            None,
            State::Skip,
            "not run: rom/revision failed".to_owned(),
        ),
        (
            OnBoard::Confirmed { firmware_dir: None },
            v0_2(),
            State::Fail,
            FAIL_NO_FIRMWARE_DIR.to_owned(),
        ),
        (
            confirmed(empty.path()),
            v0_2(),
            State::Fail,
            not_found(empty.path()),
        ),
        (
            confirmed(&missing),
            v0_2(),
            State::Fail,
            not_found(&missing),
        ),
        (
            confirmed(newer.path()),
            v0_2(),
            State::Skip,
            "no test image for ESP32-C6 v0.2".to_owned(),
        ),
        (
            confirmed(two.path()),
            v0_2(),
            State::Fail,
            "more than one test image for v0.2: build-esp32c6, build-esp32c6-b".to_owned(),
        ),
        (
            confirmed(text.path()),
            v0_2(),
            State::Fail,
            "devkit_tester_fw.elf in build-esp32c6 is not a test image".to_owned(),
        ),
    ] {
        let (outcome, probe, _) = run_on(fake("esp32c6"), &options, revision);
        assert_outcome(&outcome, state, SafeText::from_host(&reason).as_str());
        assert!(!probe.calls().contains(&Step::LoadRam), "{reason}");
    }
}

#[test]
fn a_load_that_fails_says_why() {
    let dir = FirmwareDir::new().with_image("build-esp32c6", "esp32c6", 0, 99);
    let probe = fake("esp32c6").fail_at(Step::LoadRam, ProbeError::Timeout);
    let (outcome, probe, _) = run_on(probe, &confirmed(dir.path()), v0_2());
    assert_outcome(&outcome, State::Fail, "timeout during the RAM load");
    assert!(!probe.calls().contains(&Step::ConsoleRead));
}

#[test]
fn an_image_that_does_not_greet_fails_in_five_seconds() {
    let (outcome, probe) = run_script(vec![log("garbage \u{1b}[2J")]);
    assert_outcome(
        &outcome,
        State::Fail,
        "no hello from the test firmware within 5 s",
    );
    assert_eq!(outcome.duration_ms(), 5_000);
    assert!(probe.written().is_empty());
}

#[test]
fn an_image_of_another_release_never_gets_a_run() {
    let (outcome, probe) = run_script(vec![hello("9.9.9")]);
    assert_outcome(
        &outcome,
        State::Fail,
        &format!("firmware 9.9.9 but the host expects {VERSION}"),
    );
    assert!(probe.written().is_empty());
}

#[test]
fn reset_and_lost_port_fail_the_load() {
    let (outcome, _) = run_script(vec![
        hello(VERSION),
        log("ESP-ROM:esp32c6-20220919"),
        log("rst:0x7 (TG0_WDT_HPSYS),boot:0x6e (SPI_FAST_FLASH_BOOT)"),
    ]);
    assert_outcome(
        &outcome,
        State::Fail,
        "board reset during the test (rst:0x7 (TG0_WDT_HPSYS))",
    );

    let (outcome, _) = run_script(vec![
        hello(VERSION),
        ConsoleStep::Error(ProbeError::Disconnected),
    ]);
    assert_outcome(
        &outcome,
        State::Fail,
        "port disconnected during the session with the test firmware",
    );
}

#[test]
fn a_run_that_cannot_be_written_fails_the_load() {
    let dir = FirmwareDir::new().with_image("build-esp32c6", "esp32c6", 0, 99);
    let probe = fake("esp32c6")
        .with_console_script([hello(VERSION)])
        .fail_at(Step::ConsoleWrite, ProbeError::Disconnected);
    let (outcome, ..) = run_on(probe, &confirmed(dir.path()), v0_2());
    assert_outcome(
        &outcome,
        State::Fail,
        "port disconnected during the session with the test firmware",
    );
}

/// The console of the bench C6 (#80), byte for byte, through the state machine.
fn replay(capture: &[u8]) -> Vec<Action> {
    let mut items = Vec::new();
    LineFramer::new().push(capture, &mut |line| items.push(line.classify()));
    // The version of the image that was recorded, not of this build.
    let fw = items
        .iter()
        .find_map(|item| match item {
            Item::Record {
                msg: crate::probe::protocol::Message::Hello { fw, .. },
                ..
            } => Some(fw.clone()),
            _ => None,
        })
        .unwrap();
    let expected = Expected {
        fw,
        target: "esp32c6".to_owned(),
        mac: Mac::parse(MAC).unwrap(),
    };
    let mut session = BoardSession::new(expected, &[], 0);
    let actions = items
        .into_iter()
        .flat_map(|item| session.item(0, item))
        .collect();
    assert!(session.is_over());
    actions
}

#[test]
fn bench_captures_go_through_the_session() {
    let actions = replay(include_bytes!(
        "../../../tests/fixtures/protocol/esp32c6-bridge-run.bin"
    ));
    assert_eq!(actions[0], Action::SendRun);
    assert!(
        matches!(actions.last(), Some(Action::Loaded { .. })),
        "{actions:?}"
    );

    // Nobody answered: 20 hellos, then the image gives up.
    let actions = replay(include_bytes!(
        "../../../tests/fixtures/protocol/esp32c6-bridge-no-run.bin"
    ));
    let runs = actions
        .iter()
        .filter(|action| **action == Action::SendRun)
        .count();
    assert_eq!(runs, 20);
    assert!(
        matches!(actions.last(), Some(Action::LoadFailed { reason })
            if reason.starts_with("the test firmware gave up: ")),
        "{actions:?}"
    );
}
