//! Tests of the `@DKT1` parser: CRC vector, framing, every parser-level row of spec §7, the spec
//! §10 examples (read from the spec itself) and random bytes.

use std::fs;
use std::path::PathBuf;

use super::*;

const C6_MAC: &str = "e8:f6:0a:f7:ff:d4";

/// Replaces the `....` placeholder of `text` (`... *....`) by the computed CRC.
fn with_crc(text: &str) -> Vec<u8> {
    let body = text
        .strip_suffix(" *....")
        .unwrap_or_else(|| panic!("no CRC placeholder in {text:?}"));
    let mut out = body.as_bytes().to_vec();
    out.extend_from_slice(format!(" *{:04X}", crc16(body.as_bytes())).as_bytes());
    out
}

fn record(text: &str) -> Result<Message, Corrupt> {
    parse_record(&with_crc(text))
}

fn lines(bytes: &[u8]) -> Vec<Line> {
    let mut framer = LineFramer::new();
    let mut out = Vec::new();
    framer.push(bytes, &mut |line| out.push(line));
    out
}

fn text(line: &str) -> Line {
    Line::Text(line.as_bytes().to_vec())
}

fn bt(text: &str) -> Option<BoardText> {
    Some(BoardText(text.as_bytes().to_vec()))
}

// --- CRC ----------------------------------------------------------------------------------------

#[test]
fn crc_check_vector() {
    assert_eq!(crc16(b"123456789"), 0x29B1);
    assert_eq!(crc16(b""), 0xFFFF);
}

/// The same records the firmware's Unity test app builds (firmware/test_apps/dkt_report): both
/// halves are checked against these bytes, not against each other's code.
/// The record, its verb and its key/value pairs.
type SharedCase = (
    &'static [u8],
    &'static str,
    &'static [(&'static str, &'static [u8])],
);

#[test]
fn records_shared_with_the_firmware_tests() {
    let cases: [SharedCase; 4] = [
        (
            b"@DKT1 done pass=1 fail=0 skip=0 *F97C",
            "done",
            &[("pass", b"1"), ("fail", b"0"), ("skip", b"0")],
        ),
        (
            b"@DKT1 begin suite=mem tests=sram,psram *6AB0",
            "begin",
            &[("suite", b"mem"), ("tests", b"sram,psram")],
        ),
        (
            b"@DKT1 abort msg=a%25b%20c%1B%7F%FF *D9AF",
            "abort",
            &[("msg", b"a%b c\x1b\x7f\xff")],
        ),
        (
            b"@DKT1 run flash-sector=0x00FFF000 *E61D",
            "run",
            &[("flash-sector", b"0x00FFF000")],
        ),
    ];
    for (want, verb, pairs) in cases {
        assert_eq!(
            encode(verb, pairs),
            want,
            "{}",
            String::from_utf8_lossy(want)
        );
    }
    assert_eq!(run_line(None), b"@DKT1 run flash-sector=none *CF33\n");
}

// --- Framing (spec §2) --------------------------------------------------------------------------

#[test]
fn lf_and_crlf_end_a_line() {
    assert_eq!(lines(b"a\nb\r\nc"), [text("a"), text("b")]);
}

#[test]
fn a_line_split_over_one_byte_reads_comes_out_whole() {
    let mut framer = LineFramer::new();
    let mut out = Vec::new();
    for byte in b"I (31) cpu_start: Unicore app\r\n" {
        framer.push(&[*byte], &mut |line| out.push(line));
    }
    assert_eq!(out, [text("I (31) cpu_start: Unicore app")]);
    assert_eq!(framer.pending(), 0);
}

#[test]
fn a_cr_alone_stays_in_the_line() {
    assert_eq!(lines(b"a\rb\n"), [text("a\rb")]);
}

#[test]
fn a_10_kb_line_is_dropped_once_and_the_next_line_survives() {
    let mut bytes = vec![b'x'; 10 * 1024];
    bytes.extend_from_slice(b"\nnext\n");
    assert_eq!(lines(&bytes), [Line::TooLong, text("next")]);
}

#[test]
fn the_limit_is_512_bytes_without_the_crlf() {
    let mut exact = vec![b'y'; MAX_LINE];
    exact.extend_from_slice(b"\r\n");
    assert_eq!(lines(&exact), [Line::Text(vec![b'y'; MAX_LINE])]);
    let mut over = vec![b'y'; MAX_LINE + 1];
    over.push(b'\n');
    assert_eq!(lines(&over), [Line::TooLong]);
}

#[test]
fn the_framer_never_holds_more_than_the_limit() {
    let mut framer = LineFramer::new();
    framer.push(&[b'z'; 100_000], &mut |_| {});
    assert!(framer.pending() <= MAX_LINE + 1);
}

// --- Classification (spec §7) -------------------------------------------------------------------

#[test]
fn a_line_without_the_prefix_is_log() {
    assert_eq!(
        classify(b"I (812) main_task: Calling app_main()"),
        Item::Log(b"I (812) main_task: Calling app_main()".to_vec())
    );
}

#[test]
fn invalid_utf8_is_just_log() {
    let bytes = [0xFF, 0xFE, b'a', 0xC3, 0x28, 0x1B, b'[', b'2', b'J'];
    assert_eq!(classify(&bytes), Item::Log(bytes.to_vec()));
}

#[test]
fn other_protocol_versions_and_a_prefix_without_space_are_log() {
    assert!(matches!(
        classify(b"@DKT2 hello proto=2 *1234"),
        Item::Log(_)
    ));
    assert!(matches!(classify(b"@DKT1hello *1234"), Item::Log(_)));
}

#[test]
fn rom_banners_are_resets() {
    assert_eq!(
        classify(b"ESP-ROM:esp32s3-20210327"),
        Item::Reset { rst: None }
    );
    assert_eq!(
        classify(b"ets Jun  8 2016 00:22:57"),
        Item::Reset { rst: None }
    );
    assert_eq!(
        classify(b"rst:0xc (RTC_SW_CPU_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)"),
        Item::Reset {
            rst: Some("rst:0xc (RTC_SW_CPU_RST)".to_owned())
        }
    );
}

#[test]
fn a_banner_only_counts_at_the_start_of_a_line() {
    assert!(matches!(classify(b"log says ESP-ROM: hi"), Item::Log(_)));
}

#[test]
fn the_reset_reason_is_printable_ascii() {
    let Item::Reset { rst: Some(rst) } = classify(b"rst:0x1 (\x1b[2JPOWER\xff)") else {
        panic!("not a reset");
    };
    assert_eq!(rst, "rst:0x1 (?[2JPOWER?)");
}

#[test]
fn a_record_spliced_after_log_is_accepted_with_the_log_kept() {
    let mut line = b"I (812) X: ab".to_vec();
    line.extend_from_slice(&with_crc("@DKT1 start suite=mem name=sram-march *...."));
    assert_eq!(
        classify(&line),
        Item::Record {
            msg: Message::Start {
                suite: "mem".to_owned(),
                name: "sram-march".to_owned()
            },
            log_prefix: b"I (812) X: ab".to_vec(),
        }
    );
}

#[test]
fn the_last_prefix_of_a_line_wins() {
    // A record cut by another one: the first is just log before the second.
    let mut line = b"@DKT1 test suite=mem name=psr".to_vec();
    line.extend_from_slice(&with_crc("@DKT1 done pass=1 fail=0 skip=0 *...."));
    let Item::Record { msg, log_prefix } = classify(&line) else {
        panic!("not a record");
    };
    assert!(matches!(msg, Message::Done { .. }));
    assert_eq!(log_prefix, b"@DKT1 test suite=mem name=psr");
}

#[test]
fn a_cut_record_is_corrupt() {
    assert!(matches!(
        classify(b"@DKT1 test suite=mem name=psram-mar"),
        Item::Corrupt { .. }
    ));
}

// --- Records (spec §3–§5) ------------------------------------------------------------------------

#[test]
fn hello_carries_every_field() {
    let msg = record(&format!(
        "@DKT1 hello proto=1 fw=0.2.0 target=esp32c6 mac={C6_MAC} image=full idf=v5.5.2 *...."
    ));
    assert_eq!(
        msg,
        Ok(Message::Hello {
            proto: 1,
            fw: "0.2.0".to_owned(),
            target: "esp32c6".to_owned(),
            mac: Mac::parse(C6_MAC).unwrap(),
            image: Image::Full,
            idf: bt("v5.5.2"),
            fault: None,
        })
    );
}

#[test]
fn hello_values_the_session_judges_are_passed_through() {
    // proto 2, another firmware version, another target: valid records; the session compares.
    let msg = record(&format!(
        "@DKT1 hello proto=2 fw=0.3.0-rc.1 target=esp32s3 mac={C6_MAC} image=quad fault=hang *...."
    ))
    .unwrap();
    let Message::Hello {
        proto,
        fw,
        target,
        image,
        fault,
        ..
    } = msg
    else {
        panic!("not a hello");
    };
    assert_eq!(
        (proto, fw.as_str(), target.as_str()),
        (2, "0.3.0-rc.1", "esp32s3")
    );
    assert_eq!(image, Image::Other("quad".to_owned()));
    assert_eq!(fault, bt("hang"));
}

#[test]
fn hello_with_a_bad_mac_or_version_is_corrupt() {
    let bad_mac = record("@DKT1 hello proto=1 fw=0.2.0 target=esp32c6 mac=zz image=full *....");
    assert_eq!(bad_mac, Err(Corrupt::BadValue("mac")));
    let bad_fw = record(&format!(
        "@DKT1 hello proto=1 fw=v0.2 target=esp32c6 mac={C6_MAC} image=full *...."
    ));
    assert_eq!(bad_fw, Err(Corrupt::BadValue("fw")));
    let bad_target = record(&format!(
        "@DKT1 hello proto=1 fw=0.2.0 target=ESP32 mac={C6_MAC} image=full *...."
    ));
    assert_eq!(bad_target, Err(Corrupt::BadValue("target")));
}

#[test]
fn run_takes_an_aligned_sector_or_none() {
    assert_eq!(
        record("@DKT1 run flash-sector=0x00FFF000 *...."),
        Ok(Message::Run {
            flash_sector: Some(0x00FF_F000)
        })
    );
    assert_eq!(
        record("@DKT1 run flash-sector=none *...."),
        Ok(Message::Run { flash_sector: None })
    );
    for bad in ["0x00FFF001", "0x00fff000", "0xFFF000", "00FFF000"] {
        assert_eq!(
            record(&format!("@DKT1 run flash-sector={bad} *....")),
            Err(Corrupt::BadValue("flash-sector")),
            "{bad}"
        );
    }
}

#[test]
fn run_line_round_trips() {
    let line = run_line(Some(0x003F_F000));
    assert!(line.ends_with(b"\n"));
    assert_eq!(
        parse_record(&line[..line.len() - 1]),
        Ok(Message::Run {
            flash_sector: Some(0x003F_F000)
        })
    );
    let none = run_line(None);
    assert_eq!(
        parse_record(&none[..none.len() - 1]),
        Ok(Message::Run { flash_sector: None })
    );
}

#[test]
fn begin_lists_the_plan_in_order() {
    assert_eq!(
        record("@DKT1 begin suite=mem tests=sram-march,psram-size,psram-march *...."),
        Ok(Message::Begin {
            suite: "mem".to_owned(),
            tests: vec![
                "sram-march".to_owned(),
                "psram-size".to_owned(),
                "psram-march".to_owned()
            ],
        })
    );
    for bad in ["a,,b", "a,B", "a,a", "a,"] {
        assert_eq!(
            record(&format!("@DKT1 begin suite=mem tests={bad} *....")),
            Err(Corrupt::BadValue("tests")),
            "{bad}"
        );
    }
}

#[test]
fn test_records_decode_state_ms_read_and_msg() {
    assert_eq!(
        record("@DKT1 test suite=flash name=jedec-from-app state=pass ms=1 read=0x684018 *...."),
        Ok(Message::Test {
            suite: "flash".to_owned(),
            name: "jedec-from-app".to_owned(),
            state: State::Pass,
            ms: 1,
            read: bt("0x684018"),
            msg: None,
        })
    );
    let Ok(Message::Test { state, msg, .. }) = record(
        "@DKT1 test suite=mem name=psram-size state=skip ms=0 msg=chip%20has%20no%20PSRAM%20support *....",
    ) else {
        panic!("not a test");
    };
    assert_eq!(state, State::Skip);
    assert_eq!(msg, bt("chip has no PSRAM support"));
}

#[test]
fn fail_and_skip_need_a_msg() {
    for state in ["fail", "skip"] {
        assert_eq!(
            record(&format!(
                "@DKT1 test suite=mem name=sram-march state={state} ms=3 *...."
            )),
            Err(Corrupt::MissingKey("msg")),
            "{state}"
        );
    }
}

#[test]
fn values_out_of_format_are_corrupt() {
    assert_eq!(
        record("@DKT1 test suite=mem name=sram-march state=maybe ms=3 *...."),
        Err(Corrupt::BadValue("state"))
    );
    assert_eq!(
        record("@DKT1 test suite=mem name=sram-march state=pass ms=1.5 *...."),
        Err(Corrupt::BadValue("ms"))
    );
    assert_eq!(
        record("@DKT1 test suite=mem name=sram-march state=pass ms=-1 *...."),
        Err(Corrupt::BadValue("ms"))
    );
    assert_eq!(
        record("@DKT1 start suite=Mem name=sram-march *...."),
        Err(Corrupt::BadValue("suite"))
    );
    assert_eq!(
        record("@DKT1 end suite=mem pass=1 fail=x skip=0 *...."),
        Err(Corrupt::BadValue("fail"))
    );
    assert_eq!(
        record("@DKT1 test suite=mem name=x state=pass ms=99999999999999999999999 *...."),
        Err(Corrupt::BadValue("ms"))
    );
}

#[test]
fn missing_required_keys_are_corrupt() {
    assert_eq!(
        record("@DKT1 start suite=mem *...."),
        Err(Corrupt::MissingKey("name"))
    );
    assert_eq!(
        record("@DKT1 done pass=1 fail=0 *...."),
        Err(Corrupt::MissingKey("skip"))
    );
    assert_eq!(record("@DKT1 abort *...."), Err(Corrupt::MissingKey("msg")));
}

#[test]
fn escapes_decode_to_bytes_that_never_reach_the_terminal_raw() {
    let Ok(Message::Abort { msg }) = record("@DKT1 abort msg=a%20b%25c%00d%1B[2J *....") else {
        panic!("not an abort");
    };
    assert_eq!(msg.as_bytes(), b"a b%c\x00d\x1b[2J");
    // BoardText has no Display: the only way out is lossy() into the report's SafeText.
    assert_eq!(msg.lossy(), "a b%c\u{0}d\u{1b}[2J");
}

#[test]
fn escapes_must_be_uppercase_and_complete() {
    assert_eq!(
        record("@DKT1 abort msg=a%1b *...."),
        Err(Corrupt::Grammar("bad %HH"))
    );
    assert_eq!(
        record("@DKT1 abort msg=a%2 *...."),
        Err(Corrupt::Grammar("short %HH"))
    );
}

#[test]
fn spacing_must_be_exact() {
    assert_eq!(
        record("@DKT1 done  pass=1 fail=0 skip=0 *...."),
        Err(Corrupt::Grammar("extra space"))
    );
    assert_eq!(
        record("@DKT1 done pass=1 fail=0 skip=0  *...."),
        Err(Corrupt::Grammar("extra space"))
    );
    assert_eq!(
        record("@DKT1  done pass=1 fail=0 skip=0 *...."),
        Err(Corrupt::Grammar("bad verb"))
    );
    assert_eq!(
        record("@DKT1 done pass= fail=0 skip=0 *...."),
        Err(Corrupt::Grammar("empty value"))
    );
}

#[test]
fn bad_keys_and_verbs_are_grammar_errors() {
    assert_eq!(
        record("@DKT1 done Pass=1 *...."),
        Err(Corrupt::Grammar("bad key"))
    );
    assert_eq!(
        record("@DKT1 Done pass=1 *...."),
        Err(Corrupt::Grammar("bad verb"))
    );
    assert_eq!(
        record("@DKT1 done pass *...."),
        Err(Corrupt::Grammar("pair without '='"))
    );
}

#[test]
fn a_repeated_key_is_corrupt() {
    assert_eq!(
        record("@DKT1 done pass=1 pass=2 fail=0 skip=0 *...."),
        Err(Corrupt::DuplicateKey("pass".to_owned()))
    );
}

#[test]
fn a_wrong_crc_is_corrupt() {
    let mut good = with_crc("@DKT1 done pass=1 fail=0 skip=0 *....");
    let digit = good.len() - 1;
    good[digit] = if good[digit] == b'0' { b'1' } else { b'0' };
    assert!(matches!(parse_record(&good), Err(Corrupt::Crc { .. })));
    assert_eq!(
        parse_record(b"@DKT1 done pass=1 fail=0 skip=0 *29b1"),
        Err(Corrupt::Grammar("CRC is not 4 uppercase hex digits"))
    );
    assert_eq!(
        parse_record(b"@DKT1 done pass=1 fail=0 skip=0"),
        Err(Corrupt::Grammar("no CRC"))
    );
}

#[test]
fn a_record_over_255_bytes_is_corrupt() {
    let long = format!("@DKT1 abort msg={} *....", "x".repeat(MAX_RECORD));
    assert_eq!(record(&long), Err(Corrupt::TooLong));
}

#[test]
fn unknown_verbs_and_keys_are_ignored_not_corrupt() {
    assert_eq!(
        record("@DKT1 heartbeat n=3 *...."),
        Ok(Message::Unknown {
            verb: "heartbeat".to_owned()
        })
    );
    assert_eq!(
        record("@DKT1 done pass=1 fail=0 skip=0 extra.key=1 *...."),
        Ok(Message::Done {
            counts: Counts {
                pass: 1,
                fail: 0,
                skip: 0
            }
        })
    );
}

#[test]
fn encode_escapes_and_round_trips() {
    let msg = b"wrote 0x55 read 0x54 at 100%";
    let line = encode(
        "test",
        &[
            ("suite", b"mem"),
            ("name", b"sram-march"),
            ("state", b"fail"),
            ("ms", b"97"),
            ("msg", msg),
        ],
    );
    assert!(
        line.windows(3).any(|w| w == b"%25") && line.windows(3).any(|w| w == b"%20"),
        "{}",
        String::from_utf8_lossy(&line)
    );
    let Ok(Message::Test {
        msg: Some(decoded), ..
    }) = parse_record(&line)
    else {
        panic!("not a test: {}", String::from_utf8_lossy(&line));
    };
    assert_eq!(decoded.as_bytes(), msg);
    // Every byte value survives the escape.
    let every: Vec<u8> = (0..=255).collect();
    for chunk in every.chunks(64) {
        let line = encode("abort", &[("msg", chunk)]);
        let Ok(Message::Abort { msg }) = parse_record(&line) else {
            panic!("chunk did not round-trip");
        };
        assert_eq!(msg.as_bytes(), chunk);
    }
}

#[test]
fn corrupt_reasons_read_as_host_text() {
    assert_eq!(
        Corrupt::Crc {
            got: 0x1234,
            want: 0x29B1
        }
        .to_string(),
        "CRC 1234, expected 29B1"
    );
    assert_eq!(Corrupt::MissingKey("msg").to_string(), "missing key msg");
}

// --- Spec §10 examples: spec and parser cannot drift ----------------------------------------------

/// `(name, lines)` of every `<!-- example: name -->` block of the spec.
fn spec_examples() -> Vec<(String, Vec<String>)> {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "docs",
        "context",
        "spec",
        "result-protocol.md",
    ]
    .iter()
    .collect();
    let spec = fs::read_to_string(&path).unwrap();
    let mut examples = Vec::new();
    let mut rest = spec.as_str();
    while let Some(start) = rest.find("<!-- example: ") {
        let after = &rest[start + "<!-- example: ".len()..];
        let name_end = after.find(" -->").unwrap();
        let name = after[..name_end].to_owned();
        let fence = after.find("```").unwrap();
        let body_start = after[fence..].find('\n').unwrap() + fence + 1;
        let body_len = after[body_start..].find("```").unwrap();
        let lines = after[body_start..body_start + body_len]
            .lines()
            .map(str::to_owned)
            .collect();
        examples.push((name, lines));
        rest = &after[body_start + body_len..];
    }
    examples
}

fn example(name: &str) -> Vec<Item> {
    let examples = spec_examples();
    let (_, lines) = examples
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("example {name} not in the spec"));
    lines
        .iter()
        .map(|line| {
            if line.ends_with(" *....") {
                let bytes = with_crc(line);
                assert!(bytes.len() <= MAX_RECORD, "example record too long: {line}");
                classify(&bytes)
            } else {
                classify(line.as_bytes())
            }
        })
        .collect()
}

#[test]
fn the_spec_has_the_three_examples() {
    let names: Vec<String> = spec_examples().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["session-c6", "fail-march", "spliced"]);
}

#[test]
fn spec_example_session_c6_parses() {
    let items = example("session-c6");
    // The ROM banner (before the jump in a real session), one IDF log line, then records only.
    assert_eq!(items[0], Item::Reset { rst: None });
    assert!(matches!(items[1], Item::Log(_)));
    for item in &items[2..] {
        assert!(
            matches!(item, Item::Record { log_prefix, .. } if log_prefix.is_empty()),
            "{item:?}"
        );
    }
    let msgs: Vec<&Message> = items[2..]
        .iter()
        .filter_map(|item| match item {
            Item::Record { msg, .. } => Some(msg),
            _ => None,
        })
        .collect();
    assert!(matches!(msgs[0], Message::Hello { proto: 1, .. }));
    assert_eq!(
        *msgs[1],
        Message::Run {
            flash_sector: Some(0x00FF_F000)
        }
    );
    assert!(matches!(
        msgs.last(),
        Some(Message::Done {
            counts: Counts {
                pass: 4,
                fail: 0,
                skip: 2
            }
        })
    ));
    let skips = msgs
        .iter()
        .filter(|m| {
            matches!(
                m,
                Message::Test {
                    state: State::Skip,
                    msg: Some(_),
                    ..
                }
            )
        })
        .count();
    assert_eq!(skips, 2);
}

#[test]
fn spec_example_fail_march_parses() {
    let items = example("fail-march");
    let [
        Item::Record {
            msg:
                Message::Test {
                    state: State::Fail,
                    ms: 97,
                    read: Some(read),
                    msg: Some(msg),
                    ..
                },
            ..
        },
    ] = items.as_slice()
    else {
        panic!("{items:?}");
    };
    assert_eq!(read.as_bytes(), b"131072/360448");
    assert_eq!(
        msg.as_bytes(),
        b"mismatch at 0x4087A3C0: wrote 0x55555555 read 0x55545555"
    );
}

#[test]
fn spec_example_spliced_is_a_corrupt_record_then_a_reset() {
    let items = example("spliced");
    assert!(matches!(items[0], Item::Corrupt { .. }), "{:?}", items[0]);
    assert_eq!(items[1], Item::Reset { rst: None });
    assert_eq!(
        items[2],
        Item::Reset {
            rst: Some("rst:0xc (RTC_SW_CPU_RST)".to_owned())
        }
    );
}

// --- Random bytes: never panic --------------------------------------------------------------------

/// xorshift64*: a small deterministic generator, no crate.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap_or(0)
    }

    fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[0]
    }
}

#[test]
fn random_bytes_never_panic_and_lines_stay_bounded() {
    let valid: Vec<Vec<u8>> = vec![
        with_crc(&format!(
            "@DKT1 hello proto=1 fw=0.2.0 target=esp32c6 mac={C6_MAC} image=full *...."
        )),
        with_crc("@DKT1 begin suite=mem tests=sram-march,psram-size *...."),
        with_crc("@DKT1 test suite=mem name=sram-march state=fail ms=9 msg=a%20b *...."),
        with_crc("@DKT1 done pass=1 fail=0 skip=0 *...."),
        b"rst:0xc (RTC_SW_CPU_RST),boot:0x8".to_vec(),
    ];
    let alphabet = b"@DKT1 =%*,:-.0123456789ABCDEFabcdefz\r\n\x1b\xff";
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut framer = LineFramer::new();
    let mut seen = 0usize;
    for round in 0..2000 {
        let mut chunk = Vec::new();
        match round % 3 {
            // Pure noise.
            0 => {
                for _ in 0..rng.below(700) {
                    chunk.push(rng.byte());
                }
            }
            // Noise from the protocol's own alphabet: reaches deeper into the parser.
            1 => {
                for _ in 0..rng.below(300) {
                    chunk.push(alphabet[rng.below(alphabet.len())]);
                }
            }
            // A valid record with a few bytes mutated, inserted or dropped.
            _ => {
                chunk = valid[rng.below(valid.len())].clone();
                for _ in 0..1 + rng.below(3) {
                    let at = rng.below(chunk.len() + 1);
                    match rng.below(3) {
                        0 if at < chunk.len() => chunk[at] = rng.byte(),
                        1 => chunk.insert(at, alphabet[rng.below(alphabet.len())]),
                        _ if at < chunk.len() => {
                            chunk.remove(at);
                        }
                        _ => {}
                    }
                }
                chunk.push(b'\n');
            }
        }
        // Fed in pieces of random size, as reads from a port arrive.
        let mut rest = chunk.as_slice();
        while !rest.is_empty() {
            let take = 1 + rng.below(rest.len().min(64));
            framer.push(&rest[..take], &mut |line| {
                if let Line::Text(bytes) = &line {
                    assert!(bytes.len() <= MAX_LINE + 1);
                }
                let _ = line.classify();
                seen += 1;
            });
            rest = &rest[take..];
        }
        // Every record parser path on the raw chunk too, framing aside.
        let _ = parse_record(&chunk);
        let _ = classify(&chunk);
    }
    assert!(seen > 100, "the generator made only {seen} lines");
}
