//! Every row of spec §6 and §7 that needs session state, on a synthetic plan. The records go
//! through the real parser, so the tests read like the wire.

use super::*;
use crate::probe::protocol::{LineFramer, encode};
use crate::report::Suite;

const JEDEC: TestId = TestId::new(Suite::Flash, "jedec-from-app");
const CROSS: TestId = TestId::new(Suite::Flash, "read-crosscheck");
const WRITE: TestId = TestId::new(Suite::Flash, "blank-sector-write");
const PLAN: [Planned; 3] = [
    Planned {
        id: JEDEC,
        timeout_ms: 2_000,
    },
    Planned {
        id: CROSS,
        timeout_ms: 10_000,
    },
    Planned {
        id: WRITE,
        timeout_ms: 5_000,
    },
];
const MAC: &str = "e8:f6:0a:f7:ff:d4";
const BEGIN: &str = "begin suite=flash tests=jedec-from-app,read-crosscheck,blank-sector-write";

/// `verb k=v k=v` as a record line with its CRC (no spaces inside the values).
fn rec(text: &str) -> String {
    let mut words = text.split(' ');
    let verb = words.next().unwrap();
    let pairs: Vec<(&str, &[u8])> = words
        .map(|pair| pair.split_once('=').unwrap())
        .map(|(key, value)| (key, value.as_bytes()))
        .collect();
    String::from_utf8(encode(verb, &pairs)).unwrap()
}

struct Bench {
    session: BoardSession,
    now: u64,
}

impl Bench {
    fn new(plan: &[Planned]) -> Bench {
        let expected = Expected {
            fw: "0.2.0".to_owned(),
            target: "esp32c6".to_owned(),
            mac: Mac::parse(MAC).unwrap(),
        };
        Bench {
            session: BoardSession::new(expected, plan, 0),
            now: 0,
        }
    }

    /// Already accepted: hello, run and the `begin` of the flash suite with the whole plan.
    fn in_flash_suite() -> Bench {
        let mut bench = Bench::new(&PLAN);
        assert_eq!(bench.rec(&hello("")), [Action::SendRun]);
        assert_eq!(bench.rec(BEGIN), [loaded()]);
        bench
    }

    fn line(&mut self, line: &str) -> Vec<Action> {
        let mut items = Vec::new();
        LineFramer::new().push(format!("{}\r\n", line.trim_end()).as_bytes(), &mut |l| {
            items.push(l.classify());
        });
        items
            .into_iter()
            .flat_map(|item| self.session.item(self.now, item))
            .collect()
    }

    fn rec(&mut self, text: &str) -> Vec<Action> {
        self.line(&rec(text))
    }

    fn after(&mut self, ms: u64) -> Vec<Action> {
        self.now += ms;
        self.session.tick(self.now)
    }

    fn logged(&self, text: &str) -> bool {
        self.session.log().any(|line| line.as_str().contains(text))
    }
}

/// The `hello` the host expects, with `change` (`"fw=0.1.0"`) replacing one of its pairs.
fn hello(change: &str) -> String {
    let mac = format!("mac={MAC}");
    let key = change.split_once('=').map(|(key, _)| format!("{key}="));
    let pairs: Vec<&str> = [
        "proto=1",
        "fw=0.2.0",
        "target=esp32c6",
        "idf=v5.5.2",
        &mac,
        "image=full",
    ]
    .into_iter()
    .map(|pair| match &key {
        Some(key) if pair.starts_with(key.as_str()) => change,
        _ => pair,
    })
    .collect();
    format!("hello {}", pairs.join(" "))
}

fn loaded() -> Action {
    Action::Loaded {
        fw: "0.2.0".to_owned(),
        image: Image::Full,
    }
}

fn load_failed(reason: &str) -> Vec<Action> {
    vec![Action::LoadFailed {
        reason: reason.to_owned(),
    }]
}

fn failed(id: TestId, reason: &str, ms: u64) -> Action {
    Action::Finished(
        id,
        Ended::Failed {
            reason: reason.to_owned(),
            ms,
        },
    )
}

fn board(id: TestId, state: State, ms: u64, read: Option<&str>, msg: Option<&str>) -> Action {
    Action::Finished(
        id,
        Ended::Board {
            state,
            ms,
            read: read.map(SafeText::from_board),
            msg: msg.map(SafeText::from_board),
            host_ms: None,
        },
    )
}

/// [`board`] for a test whose `start` the PC received `host_ms` before its `test`.
fn timed(action: Action, host_ms: u64) -> Action {
    match action {
        Action::Finished(
            id,
            Ended::Board {
                state,
                ms,
                read,
                msg,
                ..
            },
        ) => Action::Finished(
            id,
            Ended::Board {
                state,
                ms,
                read,
                msg,
                host_ms: Some(host_ms),
            },
        ),
        other => other,
    }
}

fn passed(id: TestId, ms: u64) -> Action {
    board(id, State::Pass, ms, None, None)
}

fn not_run(id: TestId, cause: TestId) -> Action {
    Action::Finished(id, Ended::NotRun { cause })
}

// --- Handshake ------------------------------------------------------------------------------------

#[test]
fn image_without_suites_loads_and_ends() {
    let mut bench = Bench::new(&[]);
    assert_eq!(bench.line("I (31) cpu_start: Unicore app"), []);
    assert_eq!(bench.rec(&hello("")), [Action::SendRun]);
    assert_eq!(bench.rec("done pass=0 fail=0 skip=0"), [loaded()]);
    assert!(bench.session.is_over());
    assert!(bench.logged("cpu_start"));
}

#[test]
fn one_run_per_hello_until_the_firmware_starts() {
    let mut bench = Bench::new(&PLAN);
    assert_eq!(bench.rec(&hello("")), [Action::SendRun]);
    assert_eq!(bench.after(500), []);
    assert_eq!(bench.rec(&hello("")), [Action::SendRun]);
    assert_eq!(bench.rec(BEGIN), [loaded()]);
    // A hello still in the wire gets no run any more.
    assert_eq!(bench.rec(&hello("")), []);
}

#[test]
fn no_hello_in_time() {
    let mut bench = Bench::new(&PLAN);
    assert_eq!(bench.after(4_999), []);
    assert_eq!(
        bench.after(1),
        load_failed("no hello from the test firmware within 5 s")
    );
    assert!(bench.session.is_over());
    // Over is over: nothing the board says later changes the result.
    assert_eq!(bench.rec(&hello("")), []);
    assert_eq!(bench.after(60_000), []);
}

#[test]
fn no_begin_after_run_even_if_hello_repeats() {
    let mut bench = Bench::new(&PLAN);
    bench.rec(&hello(""));
    for _ in 0..3 {
        assert_eq!(bench.after(500), []);
        assert_eq!(bench.rec(&hello("")), [Action::SendRun]);
    }
    assert_eq!(
        bench.after(500),
        load_failed("the firmware did not start after run")
    );
}

#[test]
fn hello_that_does_not_match_names_the_field() {
    for (change, reason) in [
        (
            "proto=2",
            "firmware speaks protocol 2 but the host expects 1",
        ),
        ("fw=0.2.1", "firmware 0.2.1 but the host expects 0.2.0"),
        (
            "target=esp32c3",
            "firmware is for esp32c3 but the board is esp32c6",
        ),
        (
            "mac=80:53:e0:0a:5d:70",
            "firmware read MAC 80:53:e0:0a:5d:70 but the board is e8:f6:0a:f7:ff:d4",
        ),
    ] {
        let mut bench = Bench::new(&PLAN);
        assert_eq!(bench.rec(&hello(change)), load_failed(reason), "{change}");
        assert!(bench.session.is_over());
    }
}

#[test]
fn abort_and_lost_port_before_the_first_begin_fail_the_load() {
    let mut bench = Bench::new(&PLAN);
    let line = String::from_utf8(encode("abort", &[("msg", b"no heap\x1b[2J")])).unwrap();
    assert_eq!(
        bench.line(&line),
        load_failed("the test firmware gave up: no heap?[2J")
    );

    let mut bench = Bench::new(&PLAN);
    bench.rec(&hello(""));
    assert_eq!(
        bench.session.fail(10, "port disconnected"),
        load_failed("port disconnected")
    );
}

#[test]
fn records_before_their_time_are_only_noted() {
    let mut bench = Bench::new(&PLAN);
    assert_eq!(bench.rec("done pass=0 fail=0 skip=0"), []);
    bench.rec(&hello(""));
    assert_eq!(bench.rec("start suite=flash name=jedec-from-app"), []);
    assert!(bench.logged("before the hello"));
    assert!(bench.logged("before the first begin"));
}

// --- Suites ---------------------------------------------------------------------------------------

#[test]
fn results_come_out_at_the_end_of_the_suite_in_plan_order() {
    let mut bench = Bench::in_flash_suite();
    assert_eq!(
        bench.rec("start suite=flash name=jedec-from-app"),
        [Action::Started(JEDEC)]
    );
    assert_eq!(
        bench.rec("test suite=flash name=jedec-from-app state=pass ms=1 read=0x684018"),
        []
    );
    // A skip needs no start (spec §10).
    bench.rec("test suite=flash name=read-crosscheck state=skip ms=0 msg=pure");
    let fail = encode(
        "test",
        &[
            ("suite", b"flash"),
            ("name", b"blank-sector-write"),
            ("state", b"fail"),
            ("ms", b"7"),
            ("msg", b"sector \x1b not blank"),
        ],
    );
    assert_eq!(bench.line(&String::from_utf8(fail).unwrap()), []);
    assert_eq!(
        bench.rec("end suite=flash pass=1 fail=1 skip=1"),
        [
            timed(board(JEDEC, State::Pass, 1, Some("0x684018"), None), 0),
            board(CROSS, State::Skip, 0, None, Some("pure")),
            board(WRITE, State::Fail, 7, None, Some("sector ? not blank")),
        ]
    );
    assert_eq!(bench.rec("done pass=1 fail=1 skip=1"), []);
    assert!(bench.session.is_over());
    assert!(!bench.logged("done says"));
}

#[test]
fn the_pc_times_each_started_test() {
    let mut bench = Bench::in_flash_suite();
    bench.rec("start suite=flash name=jedec-from-app");
    bench.now += 2_003;
    bench.rec("test suite=flash name=jedec-from-app state=pass ms=2000");
    // Without its start the PC has nothing to time.
    bench.rec("test suite=flash name=read-crosscheck state=pass ms=5");
    // A start of another test does not time this one.
    bench.rec("start suite=flash name=read-crosscheck");
    bench.rec("test suite=flash name=blank-sector-write state=pass ms=4");
    assert_eq!(
        bench.rec("end suite=flash pass=3 fail=0 skip=0"),
        [
            timed(passed(JEDEC, 2000), 2_003),
            passed(CROSS, 5),
            passed(WRITE, 4),
        ]
    );
}

#[test]
fn start_without_a_valid_result_counts_the_corrupted_records() {
    let mut bench = Bench::in_flash_suite();
    bench.rec("start suite=flash name=jedec-from-app");
    let good = rec("test suite=flash name=jedec-from-app state=pass ms=1");
    assert_eq!(bench.line(&good.replace("ms=1", "ms=2")), []);
    bench.rec("test suite=flash name=read-crosscheck state=pass ms=3");
    bench.rec("test suite=flash name=blank-sector-write state=pass ms=4");
    assert_eq!(
        bench.rec("end suite=flash pass=3 fail=0 skip=0"),
        [
            failed(JEDEC, "no valid result line (1 corrupted)", 0),
            passed(CROSS, 3),
            passed(WRITE, 4),
        ]
    );
    assert_eq!(bench.session.corrupt(), 1);
    // The counts differ: a note, never an outcome.
    assert_eq!(bench.rec("done pass=3 fail=0 skip=0"), []);
    assert!(bench.logged("done says 3 pass, 0 fail, 0 skip; received 2, 0, 0"));
}

#[test]
fn duplicate_result_is_a_failure() {
    let mut bench = Bench::in_flash_suite();
    for _ in 0..2 {
        bench.rec("test suite=flash name=jedec-from-app state=pass ms=1");
    }
    bench.rec("test suite=flash name=read-crosscheck state=pass ms=1");
    bench.rec("test suite=flash name=blank-sector-write state=pass ms=1");
    assert_eq!(
        bench.rec("end suite=flash pass=4 fail=0 skip=0"),
        [
            failed(JEDEC, "duplicate result line", 0),
            passed(CROSS, 1),
            passed(WRITE, 1),
        ]
    );
}

#[test]
fn result_outside_its_suite() {
    let mut bench = Bench::new(&PLAN);
    bench.rec(&hello(""));
    bench.rec("begin suite=mem tests=sram-march");
    assert_eq!(
        bench.rec("test suite=flash name=jedec-from-app state=pass ms=1"),
        [failed(JEDEC, "result outside its suite", 0)]
    );
    // Not in the catalog: ignored.
    assert_eq!(
        bench.rec("test suite=mem name=sram-march state=pass ms=1"),
        []
    );
    assert!(bench.logged("unknown test mem/sram-march"));
}

#[test]
fn catalog_and_begin_out_of_step() {
    let mut bench = Bench::new(&PLAN);
    bench.rec(&hello(""));
    assert_eq!(
        bench.rec("begin suite=flash tests=jedec-from-app,new-test"),
        [
            loaded(),
            failed(CROSS, "the firmware did not plan this test", 0),
            failed(WRITE, "the firmware did not plan this test", 0),
        ]
    );
    assert!(bench.logged("flash/new-test is not in this host's catalog"));
    // An unknown test may take its time: the 2 s between records do not apply while it runs.
    assert_eq!(bench.rec("start suite=flash name=new-test"), []);
    assert_eq!(bench.after(9_000), []);
    bench.rec("test suite=flash name=new-test state=pass ms=9000");
    bench.rec("test suite=flash name=jedec-from-app state=pass ms=1");
    assert_eq!(
        bench.rec("end suite=flash pass=2 fail=0 skip=0"),
        [passed(JEDEC, 1)]
    );
}

#[test]
fn suite_the_firmware_never_began() {
    let mut bench = Bench::new(&PLAN[..1]);
    bench.rec(&hello(""));
    assert_eq!(
        bench.rec("done pass=0 fail=0 skip=0"),
        [
            loaded(),
            failed(JEDEC, "the firmware did not plan this test", 0)
        ]
    );
}

#[test]
fn done_or_a_new_begin_close_a_suite_left_open() {
    let mut bench = Bench::new(&PLAN[..1]);
    bench.rec(&hello(""));
    bench.rec("begin suite=flash tests=jedec-from-app");
    bench.rec("test suite=flash name=jedec-from-app state=pass ms=1");
    assert_eq!(
        bench.rec("begin suite=mem tests=sram-march"),
        [passed(JEDEC, 1)]
    );
    assert_eq!(bench.rec("end suite=flash pass=1 fail=0 skip=0"), []);
    assert!(bench.logged("end of flash without its begin"));
    assert_eq!(bench.rec("done pass=1 fail=0 skip=0"), []);
    assert!(bench.session.is_over());
}

// --- The session dies -----------------------------------------------------------------------------

#[test]
fn test_timeout_keeps_earlier_results_and_stops_the_rest() {
    let mut bench = Bench::in_flash_suite();
    bench.rec("test suite=flash name=jedec-from-app state=pass ms=1");
    bench.rec("start suite=flash name=read-crosscheck");
    assert_eq!(bench.after(9_999), []);
    assert_eq!(
        bench.after(1),
        [
            passed(JEDEC, 1),
            failed(CROSS, "timeout after 10000 ms", 10_000),
            not_run(WRITE, CROSS),
        ]
    );
    assert!(bench.session.is_over());
}

#[test]
fn silence_between_tests_fails_the_next_one() {
    let mut bench = Bench::in_flash_suite();
    bench.rec("test suite=flash name=jedec-from-app state=pass ms=1");
    assert_eq!(bench.after(1_999), []);
    assert_eq!(
        bench.after(1),
        [
            passed(JEDEC, 1),
            failed(CROSS, "the firmware stopped responding", 0),
            not_run(WRITE, CROSS),
        ]
    );
}

#[test]
fn the_whole_run_has_a_ceiling() {
    let mut bench = Bench::in_flash_suite();
    bench.rec("start suite=flash name=unknown");
    // 17 s of planned timeouts + 10 s.
    assert_eq!(bench.after(26_999), []);
    assert_eq!(
        bench.after(1),
        [
            failed(JEDEC, "the firmware stopped responding", 0),
            not_run(CROSS, JEDEC),
            not_run(WRITE, JEDEC),
        ]
    );
}

#[test]
fn reset_banner_waits_for_its_reason() {
    let mut bench = Bench::in_flash_suite();
    bench.rec("start suite=flash name=jedec-from-app");
    bench.now += 40;
    assert_eq!(bench.line("ESP-ROM:esp32c6-20220919"), []);
    assert_eq!(bench.line("Build:Sep 19 2022"), []);
    assert_eq!(
        bench.line("rst:0xc (SW_CPU),boot:0x6e (SPI_FAST_FLASH_BOOT)"),
        [
            failed(JEDEC, "board reset during the test (rst:0xc (SW_CPU))", 40),
            not_run(CROSS, JEDEC),
            not_run(WRITE, JEDEC),
        ]
    );
}

#[test]
fn reset_banner_without_a_reason_still_ends_the_session() {
    let mut bench = Bench::new(&PLAN);
    bench.line("ESP-ROM:esp32c6-20220919");
    assert_eq!(bench.after(199), []);
    assert_eq!(bench.after(1), load_failed("board reset during the test"));
}

#[test]
fn log_is_bounded_and_sanitized() {
    let mut bench = Bench::new(&PLAN);
    for n in 0..200 {
        bench.line(&format!("line {n} \x1b[31m"));
    }
    let log: Vec<&str> = bench.session.log().map(SafeText::as_str).collect();
    assert_eq!(log.len(), LOG_LINES);
    assert_eq!(log[0], "line 136 ?[31m");
    assert_eq!(log[LOG_LINES - 1], "line 199 ?[31m");
}
