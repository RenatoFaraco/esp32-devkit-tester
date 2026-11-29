# esp32-devkit-tester — test any ESP32 dev board in seconds

**Plug in a new ESP32 development board, press a key, and get a Jest-style report**: is the
chip alive, do the UART and JTAG ports work, do the eFuses, flash and PSRAM match what the
board claims, and what exactly is on it.

> **Status:** v0.1.0 — identifies the board through the chip's ROM bootloader and tests every
> port, read-only, with a Jest-style report, a board sheet and `--no-tui`/`--json` for scripts.
> On-target memory/flash/CPU tests come in v0.2. See the [roadmap](docs/project/ROADMAP.md) and
> the [user manual](docs/project/MANUAL.en.md).

![devkit-tester report on an ESP32-C6](docs/project/manual/img/c6_both_report.svg)

*Real output: an ESP32-C6 tested through its CH343 bridge and its native USB-Serial/JTAG port.*

## Supported chips

| Chip | Identify (v0.1) | On-target tests (v0.2) | JTAG (v0.3) |
|------|:---:|:---:|:---:|
| ESP32 | ✅ validated | planned | external probe |
| ESP32-C3 | ✅ validated | planned | built-in USB |
| ESP32-C5 | in the chip table, bench validation in 0.1.1 | planned | built-in USB |
| ESP32-C6 | ✅ validated | planned | built-in USB |
| ESP32-S3 | ✅ validated | planned | built-in USB |
| ESP32-P4 | in the chip table, bench validation in 0.1.1 | planned | built-in USB |
| ESP32-H2 | in the chip table, bench validation in 0.1.1 | planned | built-in USB |

"Validated" means the report matches `esptool` on a real board of that family
([bench results](docs/context/hardware.md)).

## How it works

- **Host tool (Rust):** a terminal UI built with [ratatui](https://ratatui.rs) that finds the
  board's ports by USB VID:PID, talks to the chip's **ROM bootloader** through
  [espflash](https://github.com/esp-rs/espflash) and shows the results. Windows (PowerShell) first; WSL2, Linux and macOS are planned.
- **Test firmware (C, ESP-IDF):** from v0.2, a small firmware per chip runs memory, flash and
  CPU tests on the board itself and streams the results back.
- **Non-destructive by default:** v0.1 only reads, and every board goes back to its own
  firmware at the end; a full-flash hash is identical before and after a run. From v0.2, the test
  firmware will always ask first and leave the flash as it was.

## Usage

The **user manual** walks through every screen with real bench screenshots, the `--no-tui` /
`--json` modes for scripts and CI, and what each result means:
[English](docs/project/MANUAL.en.md) · [Português](docs/project/MANUAL.md).

## Building from source

Windows + PowerShell (the reference platform). Full setup, including ESP-IDF v5.5.2 and known
pitfalls, in [docs/project/SETUP.md](docs/project/SETUP.md) (Portuguese).

```powershell
cargo run --manifest-path host/Cargo.toml        # host TUI (Rust stable)

. .\scripts\Enable-Idf.ps1                       # firmware: activate ESP-IDF v5.5.2
idf.py -C firmware -B firmware/build-esp32c6 -D SDKCONFIG=build-esp32c6/sdkconfig set-target esp32c6 build
```

## Related

- [esp32-logcat](https://github.com/RenatoFaraco/esp32-logcat) — persistent, `adb logcat`-style
  logging for ESP32 firmware.

## License

[MIT](LICENSE)
