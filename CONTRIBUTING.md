# Contributing to esp32-devkit-tester

Thank you for your interest in contributing to **esp32-devkit-tester**! Whether you are adding support for a new ESP32 chip, testing boards on your bench, fixing bugs, or improving the TUI/firmware, your help is welcome.

Please review our [Code of Conduct](CODE_OF_CONDUCT.md) before participating.

---

## Ways to Contribute

- **Bench Validation:** Help validate chips that are in the capability table but not yet bench-tested (such as ESP32-C5, ESP32-P4, or ESP32-H2) by comparing `devkit-tester --no-tui --json` output against `esptool`.
- **Bug Reports & Hardware Edge Cases:** Report boards with unusual USB-UART bridges, unwired ports, or unexpected eFuse/flash behavior.
- **Host TUI & Core (`host/`):** Improve port detection, ROM bootloader communication, or the `ratatui` terminal interface.
- **Test Firmware (`firmware/`):** Contribute to v0.2 RAM-only on-target memory, flash, and CPU tests.

---

## Reporting Issues & Bench Results

Before opening a new issue, check existing issues to avoid duplicates. When submitting a bug report or hardware validation result, please include:

- **Board & Chip Details:** Exact board model, chip revision, USB-UART bridge (e.g., CH343, CP2102, native USB-Serial/JTAG), and flash/PSRAM specs.
- **Environment:** OS (e.g., Windows 10/11, Linux), Rust toolchain version, and ESP-IDF version (if building firmware).
- **Diagnostics:** Output from `devkit-tester --no-tui --json` and, when applicable, the corresponding `esptool` output for comparison.

---

## Development Setup

### 1. Host Tool (`host/`)
- **Requirements:** Rust stable (MSRV **1.88**).
- Build and run the host tests:
  ```bash
  cargo build --manifest-path host/Cargo.toml
  cargo test --manifest-path host/Cargo.toml
  ```

### 2. Test Firmware (`firmware/` — v0.2+)
- **Requirements:** **ESP-IDF v5.5.2** (see `docs/project/SETUP.md` for environment setup and Windows PowerShell helpers).
- Build for a specific target (e.g., `esp32c6`):
  ```powershell
  ..\scripts\Enable-Idf.ps1
  idf.py -C firmware -B firmware/build-esp32c6 -D SDKCONFIG=build-esp32c6/sdkconfig set-target esp32c6 build
  ```

---

## Coding Standards & Safety Principles

### Hardware Safety First
- **Non-Destructive Guarantee:** Any code interacting with the target board must respect the project's core promise: *the board leaves as it came*.
- **No Unintended Writes:** Never write to eFuses or persistent flash partitions. On-target test firmware (v0.2+) must run strictly from **RAM**, and any temporary flash sector test must only touch an already-blank sector, restore it immediately, and support `--no-flash-write`.

### Code Quality & Formatting
- **Rust (`host/`):** Follow standard Rust idioms (`cargo fmt --check` and `cargo clippy`).
- **C / ESP-IDF (`firmware/`):** Format C code according to the repository's `.clang-format` file.
- **Tests:** Add unit tests for parsing, capability tables, and wire protocol logic so changes can be verified in CI without physical hardware.

---

## Pull Request Process

1. **Fork & Branch:** Fork the repository and create a branch from `main` (e.g., `feat/validate-esp32c5` or `fix/ch343-detection`).
2. **Keep Changes Focused:** Submit one feature, chip validation, or bug fix per Pull Request. Update `CHANGELOG.md`, `ROADMAP`, or `docs/` if behavior or chip support status changes.
3. **Run Checks Locally:** Ensure `cargo test`, `cargo clippy`, `cargo fmt --check`, and any affected ESP-IDF target builds succeed before opening the PR.
4. **Submit:** Open a Pull Request against `main` describing what changed, why, and whether it was tested on physical hardware (specify the chip/board) or host CI only.
