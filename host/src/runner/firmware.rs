//! The tests the RAM test image runs, as data (spec `result-protocol.md` §8).
//!
//! [`FIRMWARE_TESTS`] is the whole v0.2 catalog of the firmware, in spec order, with the timeout
//! of each test. Which of them a run expects is [`FIRMWARE_SUITES`]: the suites the test image of
//! **this release** has. Host and image are one release (`hello fw=` must match, spec §11), so
//! the list is a constant: it grows in the same pull request that adds the suite to the firmware.
//! A test of the catalog whose suite the image does not have would come back as a FAIL "the
//! firmware did not plan this test" (spec §7); a suite that is not listed yet is left out of the
//! report instead, like a test that does not exist yet.

use super::session::Planned;
use crate::report::{Suite, TestId};

/// `flash/jedec-from-app`: the JEDEC ID read by the application's flash driver.
pub const JEDEC_FROM_APP: TestId = TestId::new(Suite::Flash, "jedec-from-app");
/// `flash/read-crosscheck`: MD5 of the start of the flash, read by the app and by the ROM.
pub const READ_CROSSCHECK: TestId = TestId::new(Suite::Flash, "read-crosscheck");
/// `flash/blank-sector-write`: the only flash write, in a sector that was already blank.
pub const BLANK_SECTOR_WRITE: TestId = TestId::new(Suite::Flash, "blank-sector-write");
/// `mem/sram-march`: March C- on the free blocks of the internal heap.
pub const SRAM_MARCH: TestId = TestId::new(Suite::Mem, "sram-march");
/// `mem/psram-size`: PSRAM size found by the driver.
pub const PSRAM_SIZE: TestId = TestId::new(Suite::Mem, "psram-size");
/// `mem/psram-march`: March C- on the free PSRAM.
pub const PSRAM_MARCH: TestId = TestId::new(Suite::Mem, "psram-march");
/// `cpu/cores`: cores that ran a pinned task.
pub const CORES: TestId = TestId::new(Suite::Cpu, "cores");
/// `cpu/clock`: CPU cycle counter against `esp_timer`.
pub const CPU_CLOCK: TestId = TestId::new(Suite::Cpu, "clock");
/// `clock/xtal-vs-host`: 2 s of the board's clock measured by the PC's clock.
pub const XTAL_VS_HOST: TestId = TestId::new(Suite::Clock, "xtal-vs-host");
/// `clock/temp-sensor`: the internal temperature sensor.
pub const TEMP_SENSOR: TestId = TestId::new(Suite::Clock, "temp-sensor");

/// The firmware's tests, in the order of spec §8, with their timeouts (from `start` to `test`).
pub const FIRMWARE_TESTS: [Planned; 10] = [
    planned(JEDEC_FROM_APP, 2_000),
    planned(READ_CROSSCHECK, 10_000),
    planned(BLANK_SECTOR_WRITE, 5_000),
    planned(SRAM_MARCH, 10_000),
    planned(PSRAM_SIZE, 3_000),
    planned(PSRAM_MARCH, 60_000),
    planned(CORES, 2_000),
    planned(CPU_CLOCK, 2_000),
    planned(XTAL_VS_HOST, 5_000),
    planned(TEMP_SENSOR, 2_000),
];

/// The suites the test image of this release runs. Empty until the firmware has them (#84–#86):
/// each one is added together with its suite in `firmware/`.
pub const FIRMWARE_SUITES: &[Suite] = &[];

const fn planned(id: TestId, timeout_ms: u64) -> Planned {
    Planned { id, timeout_ms }
}

/// The tests of [`FIRMWARE_TESTS`] whose suite is in `suites`, in catalog order.
pub fn plan(suites: &[Suite]) -> Vec<Planned> {
    FIRMWARE_TESTS
        .into_iter()
        .filter(|test| suites.contains(&test.id.suite))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// `(suite, name, timeout_ms)` of every firmware row (`fw` in the "Quem" column) of the
    /// catalog tables in spec §8.
    fn spec_rows() -> Vec<(String, String, u64)> {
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
        let spec = std::fs::read_to_string(&path).unwrap();
        let section = spec
            .split("\n## 8. ")
            .nth(1)
            .and_then(|rest| rest.split("\n## 9. ").next())
            .unwrap();
        let mut rows = Vec::new();
        let mut suite = String::new();
        for line in section.lines() {
            if let Some(heading) = line.strip_prefix("### `") {
                suite = heading.split('`').next().unwrap().to_owned();
                continue;
            }
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let [_, name, who, .., timeout, _] = cells.as_slice() else {
                continue;
            };
            let Some(name) = name.strip_prefix('`').and_then(|n| n.strip_suffix('`')) else {
                continue;
            };
            if !who.starts_with("fw") {
                continue;
            }
            let seconds: u64 = timeout.strip_suffix(" s").unwrap().parse().unwrap();
            rows.push((suite.clone(), name.to_owned(), seconds * 1000));
        }
        rows
    }

    #[test]
    fn catalog_is_the_one_of_the_spec() {
        let ours: Vec<(String, String, u64)> = FIRMWARE_TESTS
            .iter()
            .map(|test| {
                let id = test.id;
                (
                    id.suite.as_str().to_owned(),
                    id.name.to_owned(),
                    test.timeout_ms,
                )
            })
            .collect();
        assert_eq!(ours, spec_rows());
    }

    #[test]
    fn board_plan_puts_each_suite_in_report_order() {
        let all = [Suite::Flash, Suite::Mem, Suite::Cpu, Suite::Clock];
        let names: Vec<String> = crate::runner::board_plan(&all)
            .iter()
            .map(ToString::to_string)
            .collect();
        let at = |name: &str| names.iter().position(|n| n == name).unwrap();
        assert_eq!(names.len(), 9 + 1 + 10);
        // Spec section 9: port, rom, efuse, flash, load, mem, cpu, clock.
        assert_eq!(at("flash/jedec-from-app"), at("flash/size") + 1);
        assert_eq!(at("load/ram-image"), at("flash/blank-sector-write") + 1);
        assert_eq!(at("mem/sram-march"), at("load/ram-image") + 1);
        assert_eq!(names.last().map(String::as_str), Some("clock/temp-sensor"));
        assert_eq!(crate::runner::board_plan(FIRMWARE_SUITES).len(), 10);
    }

    #[test]
    fn plan_keeps_catalog_order_and_only_the_suites_asked_for() {
        assert!(plan(&[]).is_empty());
        let names = |suites: &[Suite]| -> Vec<String> {
            plan(suites)
                .iter()
                .map(|test| test.id.to_string())
                .collect()
        };
        assert_eq!(
            names(&[Suite::Clock, Suite::Cpu]),
            [
                "cpu/cores",
                "cpu/clock",
                "clock/xtal-vs-host",
                "clock/temp-sensor"
            ]
        );
        assert_eq!(
            plan(&[Suite::Mem, Suite::Flash, Suite::Cpu, Suite::Clock]).len(),
            10
        );
    }
}
