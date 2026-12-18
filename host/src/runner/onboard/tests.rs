//! Every row of the `load/ram-image` table (spec §8), on a fake C6 whose console is scripted and
//! whose silence moves the clock.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::image::testing::FirmwareDir;
use crate::probe::LoadProgress;
use crate::probe::fake::{ConsoleStep, FakeProbe, Step};
use crate::probe::protocol::{Item, encode};
use crate::probe::{Probe, ProbeError};
use crate::report::Suite;
use crate::report::{BoardInfo, HardReset, Report, Run, State, TestResult};
use crate::runner::firmware::{self, FIRMWARE_TESTS};
use crate::runner::{Clock, Loading, Progress};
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
        flash_write: true,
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
    let (report, probe, progress) = run_plan(probe, options, revision, &[]);
    (report.tests()[0].outcome.clone(), probe, progress)
}

/// [`run_on`] with the firmware's tests of `plan` after the load: the whole report.
fn run_plan(
    probe: FakeProbe,
    options: &OnBoard,
    revision: Option<Revision>,
    plan: &[Planned],
) -> (Report, FakeProbe, Vec<Progress>) {
    let time = Arc::new(AtomicU64::new(0));
    let mut probe = probe.with_time(Arc::clone(&time));
    let port = PortDesc {
        name: "fake".to_owned(),
        usb: None,
    };
    probe.connect(&port).unwrap();
    let caps = probe.chip().unwrap().caps();
    // The ROM's JEDEC ID, read only when a firmware test needs it: the probe's call log stays
    // the one of the load alone.
    let flash_id = if plan.is_empty() {
        None
    } else {
        probe.flash_id().ok()
    };
    let board = BoardInfo {
        chip: None,
        mac: None,
        ports: Vec::new(),
    };
    let ids = std::iter::once(RAM_IMAGE).chain(plan.iter().map(|test| test.id));
    let mut run_model = Run::new(VERSION, board, ids.collect());
    let mut progress = Vec::new();
    run(
        &mut Session {
            probe: &mut probe,
            clock: &SharedClock(time),
            run: &mut run_model,
            observer: &mut |event| progress.push(event),
        },
        options,
        &Facts {
            caps,
            mac: Mac::parse(MAC).unwrap(),
            revision,
            psram: Some(None),
            flash_id,
            native: false,
        },
        plan,
    );
    (run_model.complete(HardReset::done()), probe, progress)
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
    // Started, the load's progress (the whole ELF in one block, capped at what goes to RAM),
    // the wait for the hello, the outcome.
    assert_eq!(
        progress[..3],
        [
            Progress::Started(RAM_IMAGE),
            Progress::Loading(Loading {
                sent: 24,
                total: 24,
                baud: Some(460_800)
            }),
            Progress::AwaitingFirmware,
        ]
    );
    assert!(matches!(&progress[3], Progress::Finished(test) if test.id == RAM_IMAGE));
    assert_eq!(progress.len(), 4);
}

fn block(blocks_sent: usize) -> LoadProgress {
    LoadProgress {
        section: 1,
        block: blocks_sent,
        blocks: 100,
        blocks_sent,
        block_size: 10,
    }
}

#[test]
fn the_load_is_shown_once_per_percent_and_a_retry_starts_over_at_115200() {
    // 2000 bytes in blocks of 10: 200 blocks, one event every 2 blocks.
    let mut meter = Meter::new(2000, Some(LOAD_BAUD));
    let shown: Vec<Loading> = (1..=200).filter_map(|n| meter.step(&block(n))).collect();
    assert_eq!(shown.len(), 101);
    assert_eq!(shown[0].sent, 10);
    assert_eq!(shown.last().map(|l| l.sent), Some(2000));
    assert!(shown.windows(2).all(|pair| pair[0].sent < pair[1].sent));
    // The probe retries at the ROM's speed: the count starts over and the bar says so.
    let retry = meter.step(&block(3)).unwrap();
    assert_eq!((retry.sent, retry.baud), (30, Some(115_200)));
    // The native port has no baud, and a last block past the end is capped.
    let mut native = Meter::new(25, None);
    let last = native.step(&block(3)).unwrap();
    assert_eq!((last.sent, last.total, last.baud), (25, 25, None));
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
            OnBoard::Confirmed {
                firmware_dir: None,
                flash_write: true,
            },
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

// --- The firmware's tests ---------------------------------------------------------------------

/// The `session-c6` example of spec §10, as the image would write it: the CRCs computed, the
/// host's `run` left out (the host sends it) and this release's version in the `hello`.
fn session_c6() -> Vec<ConsoleStep> {
    let path: std::path::PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "docs",
        "context",
        "spec",
        "result-protocol.md",
    ]
    .iter()
    .collect();
    let spec = std::fs::read_to_string(path).unwrap();
    let block = spec
        .split("<!-- example: session-c6 -->\n```\n")
        .nth(1)
        .and_then(|rest| rest.split("\n```").next())
        .unwrap();
    let mut steps = Vec::new();
    for line in block.lines() {
        let Some(body) = line.strip_suffix(" *....") else {
            steps.push(log(line));
            continue;
        };
        if body.starts_with("@DKT1 run ") {
            continue;
        }
        let body = body.replace("fw=0.2.0", &format!("fw={VERSION}"));
        let crc = crate::probe::protocol::crc16(body.as_bytes());
        steps.push(ConsoleStep::Bytes(
            format!("{body} *{crc:04X}\r\n").into_bytes(),
        ));
        if body.starts_with("@DKT1 hello ") {
            steps.push(ConsoleStep::AwaitWrite);
        }
    }
    steps
}

fn image_dir() -> FirmwareDir {
    FirmwareDir::new().with_image("build-esp32c6", "esp32c6", 0, 99)
}

fn flash_and_mem() -> Vec<Planned> {
    firmware::plan(&[Suite::Flash, Suite::Mem])
}

/// The report's tests other than the load.
fn firmware_rows(report: &Report) -> Vec<&TestResult> {
    let tests = report.tests().iter();
    tests.filter(|test| test.id != RAM_IMAGE).collect()
}

/// `(test, state, reason, read)` of every test of the report.
fn rows(report: &Report) -> Vec<(String, State, Option<String>, Option<String>)> {
    report
        .tests()
        .iter()
        .map(|test| {
            let outcome = &test.outcome;
            (
                test.id.to_string(),
                outcome.state(),
                outcome.reason().map(|r| r.as_str().to_owned()),
                outcome.read().map(|r| r.as_str().to_owned()),
            )
        })
        .collect()
}

#[test]
fn the_spec_session_ends_in_the_report_and_in_json() {
    let dir = image_dir();
    let probe = fake("esp32c6").with_console_script(session_c6());
    let (report, _, progress) = run_plan(probe, &confirmed(dir.path()), v0_2(), &flash_and_mem());
    let skip = Some("chip has no PSRAM support".to_owned());
    let mut rows = rows(&report);
    // Report order (spec §9): the app's flash tests after the ROM's, then the load, then mem.
    let load = rows.remove(3);
    assert_eq!((load.0.as_str(), load.1), ("load/ram-image", State::Pass));
    assert_eq!(
        rows,
        [
            (
                "flash/jedec-from-app".to_owned(),
                State::Pass,
                None,
                Some("0x684018".to_owned())
            ),
            (
                "flash/read-crosscheck".to_owned(),
                State::Pass,
                None,
                Some("3f1c0d8e2b7a4c59a1e0f6d2c8b9e4a7".to_owned())
            ),
            (
                "flash/blank-sector-write".to_owned(),
                State::Pass,
                None,
                Some("0x00FFF000".to_owned())
            ),
            (
                "mem/sram-march".to_owned(),
                State::Pass,
                None,
                Some("320 KiB of 352 KiB internal heap".to_owned())
            ),
            ("mem/psram-size".to_owned(), State::Skip, skip.clone(), None),
            ("mem/psram-march".to_owned(), State::Skip, skip, None),
        ]
    );
    // The ROM's JEDEC ID is the expected value of the app's.
    let jedec = &report.tests()[0].outcome;
    assert_eq!(jedec.expected().map(SafeText::as_str), Some("0x684018"));
    // Every test was announced: started (the skips need no start) and finished.
    let finished = progress
        .iter()
        .filter(|event| matches!(event, Progress::Finished(_)))
        .count();
    assert_eq!(finished, 7);
    assert!(progress.contains(&Progress::Started(firmware::SRAM_MARCH)));
    assert!(!progress.contains(&Progress::Started(firmware::PSRAM_SIZE)));

    // Through --json and back: the same report (spec report-json.md, schema 1).
    let line = crate::report::json::to_json_line(&report).unwrap();
    assert_eq!(crate::report::json::parse(&line).unwrap(), report);
    let value: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["tests"][4]["suite"], "mem");
}

#[test]
fn a_failed_or_skipped_load_runs_none_of_the_firmware_s_tests() {
    let plan = firmware::plan(&[Suite::Flash, Suite::Mem, Suite::Cpu, Suite::Clock]);
    let (report, _, _) = run_plan(fake("esp32c6"), &OnBoard::NotConfirmed, v0_2(), &plan);
    for test in firmware_rows(&report) {
        assert_eq!(
            test.outcome.reason().map(SafeText::as_str),
            Some("not run: load/ram-image skipped"),
            "{}",
            test.id
        );
    }
    let dir = image_dir();
    let probe = fake("esp32c6").fail_at(Step::LoadRam, ProbeError::Timeout);
    let (report, _, _) = run_plan(probe, &confirmed(dir.path()), v0_2(), &plan);
    assert_eq!(report.tests().len(), 11);
    for test in firmware_rows(&report) {
        assert_eq!(
            test.outcome.reason().map(SafeText::as_str),
            Some("not run: load/ram-image failed")
        );
    }
    let probe = fake("esp32c6").with_console_script([hello("9.9.9")]);
    let (report, _, _) = run_plan(probe, &confirmed(dir.path()), v0_2(), &plan);
    assert_eq!(outcome_of(&report, "load/ram-image").0, State::Fail);
    assert_eq!(
        firmware_rows(&report)[0]
            .outcome
            .reason()
            .map(SafeText::as_str),
        Some("not run: load/ram-image failed")
    );
}

/// Hello, run, the `begin` of the `cpu` suite, then `steps`.
fn cpu_session(steps: Vec<ConsoleStep>) -> Report {
    let dir = image_dir();
    let mut script = vec![
        hello(VERSION),
        ConsoleStep::AwaitWrite,
        rec("begin", &[("suite", "cpu"), ("tests", "cores,clock")]),
    ];
    script.extend(steps);
    let probe = fake("esp32c6").with_console_script(script);
    run_plan(
        probe,
        &confirmed(dir.path()),
        v0_2(),
        &firmware::plan(&[Suite::Cpu]),
    )
    .0
}

fn start(name: &str) -> ConsoleStep {
    rec("start", &[("suite", "cpu"), ("name", name)])
}

fn test(name: &str, read: &str) -> ConsoleStep {
    rec(
        "test",
        &[
            ("suite", "cpu"),
            ("name", name),
            ("state", "pass"),
            ("ms", "3"),
            ("read", read),
        ],
    )
}

fn end() -> ConsoleStep {
    rec(
        "end",
        &[
            ("suite", "cpu"),
            ("pass", "2"),
            ("fail", "0"),
            ("skip", "0"),
        ],
    )
}

fn done_cpu() -> ConsoleStep {
    rec("done", &[("pass", "2"), ("fail", "0"), ("skip", "0")])
}

fn outcome_of(report: &Report, name: &str) -> (State, Option<String>) {
    let test = report
        .tests()
        .iter()
        .find(|t| t.id.to_string() == name)
        .unwrap();
    (
        test.outcome.state(),
        test.outcome.reason().map(|r| r.as_str().to_owned()),
    )
}

#[test]
fn the_board_judged_by_the_host_rules() {
    // The C6 has one HP core and runs at 160 MHz.
    let report = cpu_session(vec![
        start("cores"),
        test("cores", "1"),
        start("clock"),
        test("clock", "160000/159990"),
        end(),
        done_cpu(),
    ]);
    assert_eq!(outcome_of(&report, "cpu/cores"), (State::Pass, None));
    assert_eq!(outcome_of(&report, "cpu/clock"), (State::Pass, None));
    // Two cores on a one-core chip: the table and the chip disagree on an invariant.
    let report = cpu_session(vec![
        test("cores", "2"),
        test("clock", "160000/160000"),
        end(),
        done_cpu(),
    ]);
    assert_eq!(
        outcome_of(&report, "cpu/cores"),
        (
            State::Fail,
            Some("cores differs from the capability table".to_owned())
        )
    );
}

#[test]
fn timeout_reset_corrupt_and_duplicate_reach_the_report() {
    let not_run = Some("not run: cpu/cores failed".to_owned());
    // Timeout: 2 s for cpu/cores.
    let report = cpu_session(vec![
        start("cores"),
        ConsoleStep::Silence(Duration::from_secs(3)),
    ]);
    assert_eq!(
        outcome_of(&report, "cpu/cores"),
        (State::Fail, Some("timeout after 2000 ms".to_owned()))
    );
    assert_eq!(
        outcome_of(&report, "cpu/clock"),
        (State::Skip, not_run.clone())
    );

    // A reset in the middle of a test.
    let report = cpu_session(vec![
        start("cores"),
        log("ESP-ROM:esp32c6-20220919"),
        log("rst:0xc (SW_CPU),boot:0x6e (SPI_FAST_FLASH_BOOT)"),
    ]);
    assert_eq!(
        outcome_of(&report, "cpu/cores"),
        (
            State::Fail,
            Some("board reset during the test (rst:0xc (SW_CPU))".to_owned())
        )
    );
    assert_eq!(outcome_of(&report, "cpu/clock"), (State::Skip, not_run));

    // A corrupted result line, and a duplicate one.
    let ConsoleStep::Bytes(good) = test("cores", "1") else {
        unreachable!()
    };
    let mut bad = good.clone();
    bad[10] ^= 0x20;
    let report = cpu_session(vec![
        start("cores"),
        ConsoleStep::Bytes(bad),
        test("clock", "160000/160000"),
        test("clock", "160000/160000"),
        end(),
        done_cpu(),
    ]);
    assert_eq!(
        outcome_of(&report, "cpu/cores"),
        (
            State::Fail,
            Some("no valid result line (1 corrupted)".to_owned())
        )
    );
    assert_eq!(
        outcome_of(&report, "cpu/clock"),
        (State::Fail, Some("duplicate result line".to_owned()))
    );
}

#[test]
fn the_current_image_has_none_of_the_firmware_s_suites() {
    // What FIRMWARE_SUITES protects against: the catalog's tests with an image that has no suite.
    let all = firmware::plan(&[Suite::Flash, Suite::Mem, Suite::Cpu, Suite::Clock]);
    assert_eq!(all.len(), FIRMWARE_TESTS.len());
    let dir = image_dir();
    let probe =
        fake("esp32c6").with_console_script([hello(VERSION), ConsoleStep::AwaitWrite, done()]);
    let (report, _, _) = run_plan(probe, &confirmed(dir.path()), v0_2(), &all);
    for test in firmware_rows(&report) {
        assert_eq!(
            test.outcome.reason().map(SafeText::as_str),
            Some("the firmware did not plan this test")
        );
    }
    assert!(firmware::FIRMWARE_SUITES.is_empty());
}

#[test]
fn ram_only_says_why_the_sector_test_did_not_write() {
    let dir = image_dir();
    let flash = |name: &str, state: &str, extra: (&str, &str)| {
        rec(
            "test",
            &[
                ("suite", "flash"),
                ("name", name),
                ("state", state),
                ("ms", "1"),
                extra,
            ],
        )
    };
    let probe = fake("esp32c6").with_console_script([
        hello(VERSION),
        ConsoleStep::AwaitWrite,
        rec(
            "begin",
            &[
                ("suite", "flash"),
                ("tests", "jedec-from-app,read-crosscheck,blank-sector-write"),
            ],
        ),
        flash("jedec-from-app", "pass", ("read", "0x684018")),
        flash(
            "read-crosscheck",
            "pass",
            ("read", "3f1c0d8e2b7a4c59a1e0f6d2c8b9e4a7"),
        ),
        flash("blank-sector-write", "skip", ("msg", "no sector")),
        rec(
            "end",
            &[
                ("suite", "flash"),
                ("pass", "2"),
                ("fail", "0"),
                ("skip", "1"),
            ],
        ),
        rec("done", &[("pass", "2"), ("fail", "0"), ("skip", "1")]),
    ]);
    let ram_only = OnBoard::Confirmed {
        firmware_dir: Some(dir.path().to_owned()),
        flash_write: false,
    };
    let plan = firmware::plan(&[Suite::Flash]);
    let (report, probe, _) = run_plan(probe, &ram_only, v0_2(), &plan);
    assert_eq!(
        outcome_of(&report, "flash/blank-sector-write"),
        (State::Skip, Some(FLASH_WRITE_OFF.to_owned()))
    );
    assert_eq!(outcome_of(&report, "flash/jedec-from-app").0, State::Pass);
    assert!(String::from_utf8_lossy(probe.written()).contains("flash-sector=none"));
}
