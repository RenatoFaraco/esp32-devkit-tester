# esp32-devkit-tester — test any ESP32 dev board in seconds

**Plug in a new ESP32 development board, press a key, and get a Jest-style report**: is the
chip alive, do the UART and JTAG ports work, do the eFuses, flash and PSRAM match what the
board claims, and what exactly is on it.

> **Status:** **v0.1.0** (released) identifies the board through the chip's ROM bootloader and
> tests every port, **read-only**, with a Jest-style report, a board sheet and `--no-tui`/`--json`
> for scripts. **v0.2** (on-target memory, flash and CPU tests) is in development and not released
> yet. See the [roadmap](docs/project/ROADMAP.md) and the [user manual](docs/project/MANUAL.en.md).

![devkit-tester report on an ESP32-C6](docs/project/manual/img/c6_both_report.svg)

*Real output: an ESP32-C6 tested through its CH343 bridge and its native USB-Serial/JTAG port.*

## Supported chips

| Chip | Identify (v0.1) | On-target tests (v0.2) | JTAG (v0.3) |
|------|:---:|:---:|:---:|
| ESP32 | ✅ validated | planned (RAM-only image: no firmware flash/PSRAM tests) | planned, external probe |
| ESP32-C3 | ✅ validated | planned | planned |
| ESP32-C6 | ✅ validated | planned | planned |
| ESP32-S3 | ✅ validated | planned | planned |
| ESP32-C5 | in the chip table, not yet validated (board on its way) | after identify is validated | planned |
| ESP32-P4 | in the chip table, not yet validated (board on its way) | after identify is validated | planned |
| ESP32-H2 | in the chip table, not yet validated (no board yet) | after identify is validated | planned |
| ESP32-S2, C2, C61 | **not supported**: reported as "not in the capability table" | — | — |

"Validated" means the report matches `esptool` on a real board of that family
([bench results](docs/context/hardware.md)). A test for something the chip does not have (the
original ESP32 has no USB-Serial/JTAG) is reported as **SKIP with a reason, never as FAIL**. Full
per-test matrix, including what a specific board can hide (a port not wired, an app using USB OTG):
[docs/context/compatibility.md](docs/context/compatibility.md) (Portuguese).

## What it writes to your board

The tester is built so that **the board leaves as it came**.

- **v0.1 (current release): nothing.** It only talks to the chip's mask-ROM bootloader, reads
  registers, eFuses and the flash ID, then resets the board back to its own firmware. A full-flash
  SHA-256 is identical before and after a run ([proof](docs/context/hardware.md)). eFuses are never
  written.
- **v0.2 (in development):** after you confirm on screen (or pass `--yes`), a test firmware is
  loaded **into RAM only** — it is never written to flash. One test writes and erases a single
  4 KiB flash sector that was **already blank**, then checks it is blank again; skip it with
  `--no-flash-write` or "RAM only" on the confirmation screen. If that run is interrupted, the next
  run on that board puts the sector back — **only if it still holds the tester's own pattern**;
  anything else is left untouched for you to decide. No data from your flash is copied to the PC.
  Design and failure cases: [flash safety case](docs/context/flash-safety.md) (Portuguese).

## Reading the results

| Result | Meaning |
|--------|---------|
| ✓ **PASS** | The board did what the chip's specification says. |
| ✕ **FAIL** | It did not (or a port stopped answering); the line says what was expected and what was read. |
| ○ **SKIP** | The test does not apply to this chip or board, or did not run because an earlier step failed (`not run: …`); always with a reason. |

Exit codes for scripts: `0` nothing failed, `1` at least one FAIL, `2` nothing could run (no
board, several boards without `--port`, Ctrl+C). Details in the
[manual](docs/project/MANUAL.en.md#44-exit-codes).

## Requirements

- **Windows 10/11 with PowerShell** — the reference platform today. Linux builds and passes the
  host tests in CI but is not bench-validated yet; WSL2, Linux and macOS are planned.
- **Rust stable** (MSRV 1.88) to build the host tool.
- The **USB-UART bridge driver** of your board if Windows does not have it (CH34x, CP210x); the
  native USB-Serial/JTAG needs none.
- A **data** USB cable, with the board plugged **directly into the PC** (not through a hub: see
  [troubleshooting](docs/project/MANUAL.en.md#7-troubleshooting)).
- From v0.2 only: **ESP-IDF v5.5.2** to build the test firmware.

## Quick start

```powershell
cargo build --release --manifest-path host/Cargo.toml
host\target\release\devkit-tester.exe          # TUI: enter → test, tab → board sheet, q → quit
host\target\release\devkit-tester.exe --no-tui --json   # for scripts and CI
```

The **user manual** walks through every screen with real bench screenshots, the `--no-tui` /
`--json` modes, what each result means and troubleshooting:
[English](docs/project/MANUAL.en.md) · [Português](docs/project/MANUAL.md).

## How it works

- **Host tool (Rust):** a terminal UI built with [ratatui](https://ratatui.rs) that finds the
  board's ports by USB VID:PID, talks to the chip's **ROM bootloader** through
  [espflash](https://github.com/esp-rs/espflash) (without its flasher stub) and shows the results.
- **Test firmware (C, ESP-IDF), from v0.2:** a small RAM-only image per chip that runs memory,
  flash and CPU tests on the board itself and streams the results back over a checksummed line
  protocol ([spec](docs/context/spec/result-protocol.md)).

## Building the firmware (v0.2 development)

Full setup, including ESP-IDF v5.5.2 and known pitfalls, in
[docs/project/SETUP.md](docs/project/SETUP.md) (Portuguese).

```powershell
. .\scripts\Enable-Idf.ps1                       # activate ESP-IDF v5.5.2
idf.py -C firmware -B firmware/build-esp32c6 -D SDKCONFIG=build-esp32c6/sdkconfig set-target esp32c6 build
```

## Project docs

Roadmap and milestone status: [ROADMAP](docs/project/ROADMAP.md) · changes per release:
[CHANGELOG](CHANGELOG.md) · requirements per version, design decisions (ADRs), wire specs and
bench boards: [docs/](docs/README.md) (Portuguese) · security reports: [SECURITY.md](SECURITY.md).

## Related

- [esp32-logcat](https://github.com/RenatoFaraco/esp32-logcat) — persistent, `adb logcat`-style
  logging for ESP32 firmware.

## License

[MIT](LICENSE)
