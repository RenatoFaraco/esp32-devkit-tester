//! One case per rule of spec §8, with values of the bench boards (`hardware.md`).

use super::*;
use crate::chips::Chip;
use crate::report::State as Verdict;

fn caps(target: &str) -> &'static ChipCaps {
    Chip::from_target(target).unwrap().caps()
}

fn facts(target: &str) -> Facts<'static> {
    Facts {
        caps: caps(target),
        psram: Some(None),
        flash_id: None,
        rom_md5: None,
        pure_image: false,
        no_sector: None,
    }
}

fn board(state: State, read: Option<&str>, msg: Option<&str>) -> Ended {
    Ended::Board {
        state,
        ms: 12,
        read: read.map(SafeText::from_board),
        msg: msg.map(SafeText::from_board),
        host_ms: None,
    }
}

fn pass(read: &str) -> Ended {
    board(State::Pass, Some(read), None)
}

fn text(value: Option<&SafeText>) -> Option<&str> {
    value.map(SafeText::as_str)
}

/// `(state, reason, expected, read)` of the outcome.
fn parts(outcome: &Outcome) -> (Verdict, Option<&str>, Option<&str>, Option<&str>) {
    (
        outcome.state(),
        text(outcome.reason()),
        text(outcome.expected()),
        text(outcome.read()),
    )
}

#[track_caller]
fn assert_judged(
    id: TestId,
    ended: Ended,
    facts: &Facts,
    want: (Verdict, Option<&str>, Option<&str>, Option<&str>),
) {
    let outcome = judge(id, ended, facts);
    assert_eq!(parts(&outcome), want, "{id}");
}

const S3_PSRAM: EmbeddedMem = EmbeddedMem {
    size_mb: Some(8),
    vendor: None,
};

#[test]
fn the_firmware_s_fail_and_skip_stand_with_its_message() {
    let c6 = facts("esp32c6");
    assert_judged(
        PSRAM_SIZE,
        board(State::Skip, None, Some("chip has no PSRAM support")),
        &c6,
        (Verdict::Skip, Some("chip has no PSRAM support"), None, None),
    );
    let outcome = judge(
        SRAM_MARCH,
        board(
            State::Fail,
            Some("131072/360448"),
            Some("mismatch at 0x4087A3C0: wrote 0x55555555 read 0x55545555"),
        ),
        &c6,
    );
    assert_eq!(
        parts(&outcome),
        (
            Verdict::Fail,
            Some("mismatch at 0x4087A3C0: wrote 0x55555555 read 0x55545555"),
            None,
            Some("128 KiB of 352 KiB internal heap")
        )
    );
    assert_eq!(outcome.duration_ms(), 12);
    // A message the board left out is still a reason.
    assert_judged(
        CORES,
        board(State::Fail, None, None),
        &c6,
        (Verdict::Fail, Some(NO_REASON_GIVEN), None, None),
    );
}

#[test]
fn session_failures_and_not_run_become_the_report_s() {
    let c6 = facts("esp32c6");
    let outcome = judge(
        CORES,
        Ended::Failed {
            reason: "timeout after 2000 ms".to_owned(),
            ms: 2000,
        },
        &c6,
    );
    assert_eq!(
        parts(&outcome),
        (Verdict::Fail, Some("timeout after 2000 ms"), None, None)
    );
    assert_eq!(outcome.duration_ms(), 2000);
    assert_judged(
        CPU_CLOCK,
        Ended::NotRun { cause: CORES },
        &c6,
        (Verdict::Skip, Some("not run: cpu/cores failed"), None, None),
    );
}

#[test]
fn a_value_out_of_its_format_is_a_failure() {
    let c6 = facts("esp32c6");
    for (id, read) in [
        (JEDEC_FROM_APP, "0x684g18"),
        (JEDEC_FROM_APP, "0x68401"),
        (READ_CROSSCHECK, "3F1C0D8E2B7A4C59A1E0F6D2C8B9E4A7"),
        (BLANK_SECTOR_WRITE, "0xFFF000"),
        (SRAM_MARCH, "360448/327680"),
        (SRAM_MARCH, "+1/2"),
        (PSRAM_MARCH, "1/"),
        (PSRAM_SIZE, "8MB"),
        (CORES, "-1"),
        (CPU_CLOCK, "160000"),
        (XTAL_VS_HOST, "2.0e6"),
        (TEMP_SENSOR, "31.5"),
    ] {
        let outcome = judge(id, pass(read), &c6);
        assert_eq!(outcome.state(), Verdict::Fail, "{id} {read}");
        assert_eq!(
            text(outcome.reason()),
            Some(format!("unreadable value for {id}").as_str())
        );
        assert_eq!(text(outcome.read()), Some(read));
    }
}

#[test]
fn march_reads_are_shown_in_kib_and_mb() {
    let c6 = facts("esp32c6");
    assert_judged(
        SRAM_MARCH,
        pass("327680/360448"),
        &c6,
        (
            Verdict::Pass,
            None,
            None,
            Some("320 KiB of 352 KiB internal heap"),
        ),
    );
    assert_judged(
        PSRAM_MARCH,
        pass("8323072/8388608"),
        &facts("esp32s3"),
        (Verdict::Pass, None, None, Some("7.9 MB of 8 MB")),
    );
}

#[test]
fn psram_size_against_the_efuse() {
    let mut s3 = facts("esp32s3");
    s3.psram = Some(Some(&S3_PSRAM));
    assert_judged(
        PSRAM_SIZE,
        pass("8388608"),
        &s3,
        (Verdict::Pass, None, Some("8 MB"), Some("8 MB")),
    );
    assert_judged(
        PSRAM_SIZE,
        pass("4194304"),
        &s3,
        (
            Verdict::Fail,
            Some("detected 4 MB, eFuse declares 8 MB"),
            Some("8 MB"),
            Some("4 MB"),
        ),
    );
    assert_judged(
        PSRAM_SIZE,
        board(State::Skip, None, Some("no PSRAM found")),
        &s3,
        (
            Verdict::Fail,
            Some("eFuse declares 8 MB PSRAM in package but the firmware found none"),
            None,
            None,
        ),
    );
    // No PSRAM in the package: a PSRAM found is an external one, on the module.
    let c5 = facts("esp32c5");
    assert_judged(
        PSRAM_SIZE,
        pass("2097152"),
        &c5,
        (Verdict::Pass, None, None, Some("2 MB")),
    );
    // The pure image has no PSRAM driver: its SKIP stands whatever the eFuse says.
    let mut pure = facts("esp32");
    pure.psram = Some(Some(&S3_PSRAM));
    pure.pure_image = true;
    assert_judged(
        PSRAM_SIZE,
        board(
            State::Skip,
            None,
            Some("the ESP32 test image runs without the flash driver"),
        ),
        &pure,
        (
            Verdict::Skip,
            Some("the ESP32 test image runs without the flash driver"),
            None,
            None,
        ),
    );
}

#[test]
fn cores_against_the_table() {
    assert_judged(
        CORES,
        pass("2"),
        &facts("esp32s3"),
        (Verdict::Pass, None, Some("2"), Some("2")),
    );
    // The H2 has one core: a second one is an invariant finding of the table.
    let outcome = judge(CORES, pass("2"), &facts("esp32h2"));
    assert_eq!(outcome.state(), Verdict::Fail);
    assert_eq!(outcome.finding().map(|f| f.field()), Some("cores"));
}

#[test]
fn cpu_clock_within_one_percent() {
    let h2 = facts("esp32h2");
    assert_judged(
        CPU_CLOCK,
        pass("96000/95990"),
        &h2,
        (Verdict::Pass, None, Some("96 MHz"), Some("95.99 MHz")),
    );
    assert_judged(
        CPU_CLOCK,
        pass("160000/158000"),
        &facts("esp32c6"),
        (
            Verdict::Fail,
            Some("CPU clock 158 MHz is 1.2 % from the configured 160 MHz"),
            Some("160 MHz"),
            Some("158 MHz"),
        ),
    );
    assert_eq!(
        judge(CPU_CLOCK, pass("0/0"), &h2).state(),
        Verdict::Fail,
        "a zero clock is not a pass"
    );
}

#[test]
fn board_clock_against_the_pc() {
    let c6 = facts("esp32c6");
    let timed = |board_us: &str, pc_ms| Ended::Board {
        state: State::Pass,
        ms: 2000,
        read: Some(SafeText::from_board(board_us)),
        msg: None,
        host_ms: pc_ms,
    };
    assert_judged(
        XTAL_VS_HOST,
        timed("2000000", Some(2_020)),
        &c6,
        (
            Verdict::Pass,
            None,
            None,
            Some("2000.0 ms on the board, 2020 ms on the PC"),
        ),
    );
    // A 26 MHz crystal in a 40 MHz configuration: the board's 2 s take 3.08 s of the PC.
    assert_judged(
        XTAL_VS_HOST,
        timed("2000000", Some(3_077)),
        &c6,
        (
            Verdict::Fail,
            Some("board clock runs 35 % slow (crystal or PLL configuration)"),
            None,
            Some("2000.0 ms on the board, 3077 ms on the PC"),
        ),
    );
    assert_judged(
        XTAL_VS_HOST,
        timed("2000000", Some(1_300)),
        &c6,
        (
            Verdict::Fail,
            Some("board clock runs 54 % fast (crystal or PLL configuration)"),
            None,
            Some("2000.0 ms on the board, 1300 ms on the PC"),
        ),
    );
    assert_judged(
        XTAL_VS_HOST,
        timed("2000000", None),
        &c6,
        (
            Verdict::Fail,
            Some("no start record: the PC cannot time the test"),
            None,
            Some("2000.0 ms on the board"),
        ),
    );
}

#[test]
fn temperature_within_its_range() {
    let c6 = facts("esp32c6");
    assert_judged(
        TEMP_SENSOR,
        pass("315"),
        &c6,
        (Verdict::Pass, None, None, Some("31.5 C")),
    );
    assert_judged(
        TEMP_SENSOR,
        pass("-100"),
        &c6,
        (Verdict::Pass, None, None, Some("-10.0 C")),
    );
    assert_judged(
        TEMP_SENSOR,
        pass("-5"),
        &c6,
        (Verdict::Pass, None, None, Some("-0.5 C")),
    );
    assert_judged(
        TEMP_SENSOR,
        pass("851"),
        &c6,
        (
            Verdict::Fail,
            Some("temperature 85.1 C is outside -10.0 C to 85.0 C"),
            None,
            Some("85.1 C"),
        ),
    );
}

#[test]
fn flash_reads_against_the_rom() {
    let mut c6 = facts("esp32c6");
    // Before the ROM read anything there is nothing to compare: the value stands.
    assert_judged(
        JEDEC_FROM_APP,
        pass("0x684018"),
        &c6,
        (Verdict::Pass, None, None, Some("0x684018")),
    );
    c6.flash_id = Some(FlashId {
        manufacturer: 0x68,
        memory_type: 0x40,
        capacity: 0x18,
    });
    assert_judged(
        JEDEC_FROM_APP,
        pass("0x684018"),
        &c6,
        (Verdict::Pass, None, Some("0x684018"), Some("0x684018")),
    );
    assert_judged(
        JEDEC_FROM_APP,
        pass("0xC84016"),
        &c6,
        (
            Verdict::Fail,
            Some("app and ROM read different JEDEC IDs"),
            Some("0x684018"),
            Some("0xC84016"),
        ),
    );
    let app = "3f1c0d8e2b7a4c59a1e0f6d2c8b9e4a7";
    c6.rom_md5 = Some([0x3f; 16]);
    assert_judged(
        READ_CROSSCHECK,
        pass(app),
        &c6,
        (
            Verdict::Fail,
            Some("app and ROM read different data from the flash"),
            Some("3f3f3f3f3f3f3f3f3f3f3f3f3f3f3f3f"),
            Some(app),
        ),
    );
    assert_judged(
        BLANK_SECTOR_WRITE,
        pass("0x00FFF000"),
        &c6,
        (Verdict::Pass, None, None, Some("0x00FFF000")),
    );
}

#[test]
fn board_text_cannot_reach_the_terminal_raw() {
    let outcome = judge(
        TEMP_SENSOR,
        board(
            State::Fail,
            Some("\u{1b}[2J"),
            Some("bad \u{1b}[31m sensor"),
        ),
        &facts("esp32c6"),
    );
    let shown = format!("{:?} {:?}", outcome.reason(), outcome.read());
    assert!(!shown.contains('\u{1b}'), "{shown}");
}

#[test]
fn the_host_says_why_no_sector_was_given() {
    let mut facts = facts("esp32c6");
    let skipped = board(State::Skip, None, Some("no sector"));
    assert_eq!(
        judge(BLANK_SECTOR_WRITE, skipped.clone(), &facts)
            .reason()
            .map(SafeText::as_str),
        Some("no sector")
    );
    facts.no_sector = Some(crate::runner::onboard::FLASH_WRITE_OFF);
    let outcome = judge(BLANK_SECTOR_WRITE, skipped, &facts);
    assert_eq!(
        (outcome.state(), outcome.reason().map(SafeText::as_str)),
        (
            Verdict::Skip,
            Some("flash writes not allowed (--no-flash-write)")
        )
    );
}
