# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

Each version has a product requirements document (in Portuguese) in
[`docs/context/prd/`](docs/context/prd/):

| Version | Scope | PRD |
|---------|-------|-----|
| 0.0.1 | Foundation (M0): repository, tooling, skeletons, CI | — (criteria in the [roadmap](docs/project/ROADMAP.md), M0) |
| 0.1 | Identify the board through the ROM bootloader, Jest-style report | [v0.1](docs/context/prd/v0.1-identify.md) |
| 0.2 | On-target tests: SRAM, PSRAM, flash, CPU | [v0.2](docs/context/prd/v0.2-on-target-tests.md) |
| 0.3 | JTAG | [v0.3](docs/context/prd/v0.3-jtag.md) |
| 0.4 | Radios and peripherals | [v0.4](docs/context/prd/v0.4-radios-peripherals.md) |
| 1.0 | Release binaries, crates.io, manual | [v1.0](docs/context/prd/v1.0-release.md) |

## [Unreleased]

### Added
- `load/ram-image` (#81): the tester loads its test firmware into the board's RAM through the ROM,
  checks who answers (version, chip, MAC) and resets the board back to its app. Nothing is written
  to flash. It runs only with the new `--yes`, together with `--no-tui` or `--json`, or when chosen
  on the TUI's consent screen; otherwise it is a SKIP. Every report has one more test.
- Consent screen in the TUI (#83): before any port is opened, what the run will do on the board,
  with `enter` ROM + RAM, `n` ROM only and `Esc` back. It also asks about the bridges nobody
  identified yet, so one key both identifies and tests.
- `--no-flash-write` (#83): with `--yes`, RAM only; the flash is left untouched.
- Load progress (#83): a bar with the KiB sent, the speed and the seconds, in the TUI and, when
  stderr is a terminal, on one line of stderr in `--no-tui`.
- `--firmware-dir DIR`, or the `DKT_FIRMWARE_DIR` variable: the folder with the test firmware builds
  (the TUI takes it too).
- `--json`: new suites `load`, `mem`, `cpu` and `clock` (additive, `schema_version` is still 1).
- The host's rules for the test firmware's results (#82): PSRAM against the eFuse, cores against
  the chip, CPU clock within 1 %, the board's clock against the PC's within 2 %, temperature
  range, and the flash's JEDEC ID read by the app against the ROM's. The tests appear in the
  report as the firmware gets their suites (#84–#86).

## [0.1.4] - 2026-12-06

The ESP32-H2 is validated on two bench boards (silicon v0.1 and v1.2): 11/11 with the CH343 bridge
and the native USB, and the in-package flash now reads its size and vendor.

### Added
- ESP32-H2 validated (#100): chip, revision, 32 MHz crystal, MAC and flash match `esptool` on the
  v0.1 board (probe fixture `esp32h2.json`); the v1.2 board gives the same sheet. One ESP-IDF
  v5.5.2 image covers H2 silicon v0.0–v1.99, and the firmware CI now builds 7 targets.

### Fixed
- ESP32-H2 `efuse/embedded-flash` read "unknown size"; it now reads "4 MB (GD)". The H2 row had
  no eFuse codes: `FLASH_CAP` 1/2/3 = 4/2/1 MB and `FLASH_VENDOR` 1–4 = XMC/GD/FM/TT, from esptool
  `master` (`targets/esp32h2.py`); the JEDEC ID `0xC84016` (GigaDevice, 4 MB) agrees.

## [0.1.3] - 2026-12-04

The ESP32-P4 now passes every identification test on the bench boards: no SKIP and no "unknown".
The ESP32-P4 joins the v0.2 acceptance criteria.

### Fixed
- ESP32-P4 `efuse/embedded-flash` was a SKIP; it now reads "none": no ESP32-P4 part has in-package
  flash (datasheet v0.7, Table 1-1), even though its eFuse map has no flash field.
- ESP32-P4 `efuse/psram` read "unknown size"; it now reads "32 MB in package (AP)". No Espressif
  source maps the P4 PSRAM codes yet, so the code is **adopted from the bench** (two v3.2 boards,
  32 MB AP Memory per the factory app) and marked as such in the table; v0.2 will measure the
  PSRAM on the board and confirm it.
- ESP32-P4 silicon v3.1 and later enters download mode with the flash powered off, and espflash
  4.5.0 powers it only on v3.1/v3.2. On a later revision a blank JEDEC ID is now a SKIP "flash not
  powered: …" instead of a false FAIL "no flash answered RDID".
- With `--port` on a bridge, `port/usb-serial-jtag` said "native USB not connected on this board"
  even with the native port plugged in; it now says "not tested: --port selects <port>" (#96).

### Added
- A port held by the app's USB OTG (`303A:4001`) now says how to test its board: hold BOOT, press
  RST, release BOOT (download mode). Boards with only the native USB, such as the ESP32-P4
  WT9932P4-TINY, had no other way in.

### Documentation
- PRD v0.2: ESP32-P4 in the acceptance criteria (measured PSRAM against the adopted code, cores,
  clock, time goal) and its risks. ADR-012 amendment: one test image per silicon family (P4 v3.x
  and v0.x/v1.x), chosen by the ROM revision. ADR-004 amendment: capability values per silicon
  revision.
- Manual: a real ESP32-P4 session (native USB only, OTG board listed with the hint) and what
  `--port` does to the native port's test.

## [0.1.2] - 2026-12-04

ESP32-P4 validated on two bench boards (silicon v3.2). ESP32-H2 stays in the chip table and gets its
own release when a board arrives.

### Added
- ESP32-P4 validated: chip, revision, crystal, MAC and flash match `esptool` on a real board, through
  its native USB-Serial/JTAG (the bench boards have no USB-UART bridge) (#31).
- ESP32-P4 in the firmware build matrix, built for silicon v3.x
  (`firmware/sdkconfig.defaults.esp32p4`): ESP-IDF v5.5.2 targets revisions below v3.0 by default,
  and that image does not boot on v3.x.

### Changed
- ESP32-P4 capability row: 400 MHz is the v3.x clock (v0.x/v1.x run at 360 MHz), now sourced from
  the ESP-IDF Kconfig.

### Known limitations
- ESP32-P4 `efuse/psram` reports the in-package PSRAM as present with "unknown size": no Espressif
  source maps the P4 PSRAM capacity and vendor codes yet (the bench boards have 32 MB). The on-target
  tests of v0.2 will measure it.
- ESP32-P4 `efuse/embedded-flash` is a SKIP: the P4 eFuse map has no flash capacity field.

### Documentation
- ESP32-C5 joins the v0.2 acceptance criteria (PRD v0.2).
- Manual: a board with only native USB whose app uses USB OTG has no testable port; put it in
  download mode.

## [0.1.1] - 2026-12-02

ESP32-C5 validated on two bench boards (silicon v1.0). ESP32-P4 and ESP32-H2 stay in the chip table
and get their own release when each board arrives.

### Added
- ESP32-C5 validated: chip, revision, crystal, MAC and flash match `esptool` on a real board, and
  both ports (CH340 bridge and native USB-Serial/JTAG) are grouped and tested (#28).
- ESP32-C5 in the firmware build matrix.

### Fixed
- ESP32-C5 `efuse/embedded-flash` read "unknown size"; it now decodes the in-package flash (4 MB,
  XMC) and the PSRAM capacity and vendor codes.

### Documentation
- Flash safety case (`docs/context/flash-safety.md`): every guarantee of "the board leaves as it
  came" traced to its decision, its control in code and its evidence, plus the restore-journal
  state machine and the failure scenarios.
- v0.2 design hardened (ADR-012, PRD v0.2, result protocol): a pending restore only touches a
  sector that is blank or holds exactly the tester's pattern; an unreadable journal or a changed
  sector is left untouched; the firmware re-checks the sector bounds itself; consent covers one run
  and is never stored.
- Per-chip compatibility matrix (`docs/context/compatibility.md`) separating silicon, tester and
  board, with capability states; README rewritten around it, with requirements, result meanings
  and what the tester writes to a board.
- `SECURITY.md` and the PR template no longer mention a `scratch` partition (replaced by ADR-012).

## [0.1.0] - 2026-11-29

Identify (milestone M1). Plug in a board, press a key and get a Jest-style report of what the
chip's ROM bootloader says about it, without writing anything to the board. Validated on the
four bench families: ESP32, ESP32-C3, ESP32-C6 and ESP32-S3. ESP32-C5, ESP32-P4 and ESP32-H2 are
in the chip table and will be validated in 0.1.1, when the boards arrive.

### Added
- **Terminal UI (`devkit-tester`):**
  - live board list that refreshes on hot-plug without opening any port;
  - confirmation before a bridge is identified (it gets a reset);
  - a running view that stays responsive (worker thread);
  - Jest-style report with ✓ ✕ ○, reasons, expected × read and findings, with wrapping and
    scrolling;
  - a **Board** tab, the board's sheet, merging the chip table with what was read.
- **One board, all its ports:**
  - ports found by USB VID:PID, never by COM name;
  - the native USB-Serial/JTAG port identified by its serial number (= factory MAC);
  - bridges (CP210x, CH340/CH340K, CH343, CH9102, FTDI) identified by the MAC read from the ROM;
  - both ports grouped into one board and tested in sequence, waiting for the native port to
    re-enumerate after a reset;
  - suites run through the next port that syncs when the preferred one is busy.
- **Suites:**
  - `port`: sync and MAC on every port;
  - `rom`: chip identity, silicon revision, crystal, and the MAC re-read from eFuse through
    `READ_REG`;
  - `efuse`: package, in-package PSRAM and flash;
  - `flash`: JEDEC ID and size.
  - A test that does not apply is SKIP with a reason, never FAIL (e.g. the ESP32 has no
    USB-Serial/JTAG).
- **Chip capability table** (ESP32, C3, C5, C6, S3, P4, H2) with datasheet/TRM sources. Every
  field is marked invariant or variable, and a disagreement with the board is a finding.
- **Scripts and CI:**
  - `--no-tui` for a text report (plain ASCII when redirected);
  - `--json`, one line following
    [`docs/context/spec/report-json.md`](docs/context/spec/report-json.md) (schema 1);
  - `--port` takes a port name, USB serial or MAC;
  - exit codes 0 (no failure), 1 (a test failed), 2 (nothing tested, stdout empty);
  - Ctrl+C always resets the board back to its app.
- **User manual** in Portuguese and English
  ([`docs/project/MANUAL.en.md`](docs/project/MANUAL.en.md)), with screenshots redrawn from real
  bench sessions by the tool's own code.

### Guarantees
- **Read-only:**
  - ROM bootloader only: no RAM stub, no flash or eFuse writes, no baud change;
  - every session ends with a hard reset back to the board's firmware;
  - a test fails the build if the probe ever mentions a write API.
- **Proven on the bench:** a full-flash SHA-256 is identical before and after a run (criterion 4,
  `docs/context/hardware.md`).
- **Board text is untrusted:** it is sanitized to printable ASCII before it reaches the screen or
  the JSON. Errors from the board never panic the host.
- **WSL1 is refused** with a clear message before any port is opened.

### Known issues
- Behind a USB hub, the native USB-Serial/JTAG port can get stuck after a reset. Plug boards
  directly into the PC (#65); automatic recovery is tracked in #73.
- The original ESP32 takes about 6 s to sync: its ROM lacks `GET_SECURITY_INFO`, and the
  DevKit V1 auto-reset needs a few attempts.

## [0.0.1] - 2026-11-26

Foundation (milestone M0). Nothing talks to a board yet; this release proves the toolchains and
the guard rails that v0.1 builds on.

### Added
- Project plan: PRDs per version, architecture decision records, conventions and roadmap.
- Platform plan: Windows (PowerShell) first, then WSL2, then Linux and macOS (ADR-007).
- Host (`devkit-tester`, Rust): Cargo workspace with the layer modules, a ratatui start screen
  ("Press any key to test the board"; `q` quits and restores the terminal), and tests that keep
  ratatui/crossterm inside `ui` and OS-specific `cfg` inside `platform`.
- `platform` module: detects WSL1 vs WSL2 from the kernel release string.
- Firmware (C, ESP-IDF v5.5.2): hello project that prints the chip's own view of itself, built for
  ESP32, ESP32-C3, ESP32-C6 and ESP32-S3; the build fails below ESP-IDF 5.5.2.
- CI: host fmt, clippy and tests on Windows and Linux; firmware build matrix in
  `espressif/idf:v5.5.2`; validation of issue forms and workflows.
- Issue forms (task, bug, board bring-up) and pull request template.
- `scripts/github_bootstrap.py` (labels, milestones, M0/M1 issues) and `scripts/Enable-Idf.ps1`
  (ESP-IDF activation on Windows).
- Windows setup guide: `docs/project/SETUP.md`.

### Changed
- ADR-001 accepted: inside ESP-IDF, `-Wall -Wextra -Werror` needs the warnings the IDF disables
  re-enabled one by one as `-Werror=<x>`.

[Unreleased]: https://github.com/RenatoFaraco/esp32-devkit-tester/compare/v0.1.4...HEAD
[0.1.4]: https://github.com/RenatoFaraco/esp32-devkit-tester/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/RenatoFaraco/esp32-devkit-tester/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/RenatoFaraco/esp32-devkit-tester/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/RenatoFaraco/esp32-devkit-tester/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/RenatoFaraco/esp32-devkit-tester/compare/v0.0.1...v0.1.0
[0.0.1]: https://github.com/RenatoFaraco/esp32-devkit-tester/releases/tag/v0.0.1
