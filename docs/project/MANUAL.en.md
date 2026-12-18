# User manual — esp32-devkit-tester

> For people who **use** the tester: plug in a freshly bought ESP32 development board, open
> `devkit-tester` and understand what it says about the board. Internals: the ADRs in
> `docs/context/decisions/`. Board facts and USB pitfalls: `docs/context/hardware.md`.

The terminal images in this manual are **real bench output**: sessions recorded with
`host/examples/record_session.rs` and drawn by the same code as the TUI and `--no-tui`
(`host/examples/manual_screenshots.rs`, see [the end of the manual](#how-the-images-were-made)).

> Versão em português: [MANUAL.md](MANUAL.md)

## Start here

With the board plugged into USB, open **PowerShell** at the repository root and type:

```powershell
cd C:\dev\esp32-devkit-tester
cargo build --release --manifest-path host/Cargo.toml
host\target\release\devkit-tester.exe
```

Press `enter`. If the *Identify bridges* box shows up, press `y`. Press `enter` again to test and
`tab` to see the board's sheet. `q` quits. **Nothing is written to the board**: at the end it
runs the firmware it already had (section 6).

## Contents

1. [From zero to the first test](#1-from-zero-to-the-first-test)
2. [Reading the screens](#2-reading-the-screens)
3. [What happens in each situation](#3-what-happens-in-each-situation)
4. [Scripts and CI](#4-scripts-and-ci)
5. [The board's ports](#5-the-boards-ports)
6. [Guarantees: the board leaves as it came](#6-guarantees-the-board-leaves-as-it-came)
7. [Troubleshooting](#7-troubleshooting)
8. [Quick reference](#8-quick-reference)

---

## 1. From zero to the first test

### 1.1 What you need

- **Windows** with PowerShell (the reference platform for v0.1; Linux and macOS come later,
  ADR-007).
- Stable **Rust** with the MSVC toolchain: `docs/project/SETUP.md`, sections 1 to 3. Testing
  boards **does not need ESP-IDF**: the tester talks to the bootloader built into the silicon.
- An ESP32 board. Validated: ESP32, C3, C6 and S3 (`v0.1.0`), C5 (`v0.1.1`), P4 (`v0.1.2`)
  and H2 (`v0.1.4`).
- A USB **data** cable (a charge-only cable enumerates nothing).

### 1.2 Build (once, and after each update)

```powershell
cd C:\dev\esp32-devkit-tester
cargo build --release --manifest-path host/Cargo.toml
```

The executable is `host\target\release\devkit-tester.exe`. Keep it in a variable so you don't
type the path (used in the rest of the manual):

```powershell
$t = "host\target\release\devkit-tester.exe"
& $t --version
```

### 1.3 Plug the board in

**Plug the board directly into a USB port of the PC, not through a hub.** On the bench, ports got
stuck three times behind a hub and never directly on the notebook (section 7).

Many boards have **two** USB ports: a USB-serial bridge (CP210x, CH340, CH343, CH9102) and the
chip's native USB (USB-Serial/JTAG, on C3, C5, C6, S3, P4 and H2). Plug in **both** if you can:
the tester joins them into one board and tests each port. With just one, it tests what is
plugged in and says what was missing (section 5).

### 1.4 Open it

```powershell
& $t --firmware-dir firmware
```

`--firmware-dir` says where the test firmware builds are (`firmware/build-<chip>`, at the root of
the repository; or the `DKT_FIRMWARE_DIR` variable). Without it, the tester only talks to the ROM.

The first screen lists what is connected. It refreshes by itself when you plug or unplug a
board, without opening any port.

---

## 2. Reading the screens

### 2.1 Board list

![board list](manual/img/c6_both_list.svg)

- Each **●** is a board, identified by its **factory MAC** burned into eFuse, not by the COM
  number, which changes from PC to PC.
- Under it, the tree of the board's ports:
  - **`bridge`** is the USB-serial bridge;
  - **`native`** is the chip's own USB;
  - **`primary`** is the port the suites run through: the bridge, when there is one and it
    answers; otherwise the next port that answers.
- `↑↓` picks the board and `enter` asks your consent to test it (2.2).

With two boards plugged in, both show up and you pick which one to test:

![two boards](manual/img/two_boards_list.svg)

### 2.2 Allowing the test

![allowing the test](manual/img/c6_load_consent.svg)

Before it opens any port, the tester says what it will do on the board and asks how far it may
go:
- **`enter` ROM + RAM:** the ROM tests, then the test firmware, loaded **into RAM only**. Nothing
  goes to flash, and the final reset takes the board back to its own firmware.
- **`n` ROM only:** the ROM tests only, as in v0.1. `load/ram-image` is a SKIP
  `needs confirmation (TUI) or --yes`.
- **`Esc`:** back to the list, nothing touched.

The steps listed are those of this run. Once a firmware test writes one blank flash sector (from
#86 on), the screen gains that step and the `r` RAM only key. Without a firmware folder, the
`Test firmware` line turns yellow and only `n` is offered. The consent is for this run and this
board only: it is never stored.

If a bridge nobody identified yet is connected, the same screen includes the step that
identifies it (2.3). Once that is done, the test starts by itself on the board you chose. If the
identification turns up more than one board, the screen goes back to the list for you to pick
one. `s` leaves the bridges out.

### 2.3 Identifying bridges

![identify bridges](manual/img/c6_both_confirm.svg)

The native port arrives with the MAC as its USB serial number, so the tester knows which board it
belongs to without opening it. The bridge carries no such information. To find out which board it
belongs to, the tester has to:
1. reset the chip into the ROM bootloader;
2. read the MAC;
3. reset it back to the board's firmware.

That's why it **asks first**: on the consent screen (2.2), or in this box, which the `i` key opens
and which only identifies. `y` identifies and `n` skips: the bridge is left out and not
touched. Meanwhile, the board known only through its native port shows as
`ESP32-??  unknown chip`. After identification, the bridge joins the right board's tree
(image 2.1).

### 2.4 Running

![running](manual/img/c6_both_running.svg)

- Rows appear as tests finish, each with its duration on the right.
- **`waiting for COM11 to come back…`**: resetting the chip through the bridge makes the native
  USB disappear and come back (section 5). The tester waits for it by serial number, then tests
  it.
- During the load, the `ram-image` row shows a bar with the KiB sent, the speed (the bridge's
  baud, or `native USB`) and the seconds; then `waiting for the test firmware…` until the firmware
  answers.

  ![RAM load](manual/img/c6_load_running.svg)
- `q` cancels: the board still gets its reset back to its firmware and the screen returns to the
  list.

### 2.5 Report

![report](manual/img/c6_both_report.svg)

| Symbol | Meaning |
|---|---|
| green `✓` | passed |
| red `✕` | failed; the reason is below it, in gray, after `└` |
| yellow `○` | does not apply to this board (SKIP), with the reason below |
| yellow `!` | the value read differs from the capability table (finding) |

The suites:

| Suite | Checks | Through |
|---|---|---|
| `port` | each port syncs with the ROM and reads the same MAC | each port |
| `rom` | chip identity, silicon revision, crystal, MAC re-read from eFuse (`READ_REG`) | primary port |
| `efuse` | package, in-package PSRAM and flash | primary port |
| `flash` | JEDEC ID and flash size | primary port |

- At the bottom, `Tests: …` and **`✓ board back to its app`**: proof that the board got its
  final reset and is running its firmware again.
- `↑↓`, `PgUp/PgDn` and `Home/End` scroll when the report doesn't fit.

### 2.6 Board sheet (Board tab)

![board sheet](manual/img/c6_both_board.svg)

`tab` switches between the report and the **sheet**: what the board is. The right column says
where each value came from:
- **`read`** was read from the board just now;
- **`datasheet`** comes from the chip's capability table.

When both exist and disagree, **the value read wins**, marked with `!` and with the table value
below. This is where you check what the seller promised: silicon revision, flash, PSRAM, radios,
USB.

---

## 3. What happens in each situation

### 3.1 Original ESP32 (no USB-Serial/JTAG)

The original ESP32 has no native USB: the `usb-serial-jtag` test is a **SKIP**, not a FAIL. A
board without the feature is not faulty.

![ESP32 DevKit V1](manual/img/esp32_report.svg)

On these boards `uart-bridge` takes ~6 s: the original ESP32 ROM doesn't know the command newer
chips use to identify themselves, and the DevKit V1 auto-reset circuit needs a few attempts.

### 3.2 S3 (or another chip) whose firmware uses USB OTG

If the flashed firmware uses **USB OTG** (TinyUSB), the native USB shows as `303A:4001`, **not**
as USB-Serial/JTAG. It is listed apart and never opened:

![S3 with the factory demo on USB OTG](manual/img/s3_otg_list.svg)

The board's `usb-serial-jtag` is a SKIP `native USB not connected on this board`. With firmware
that doesn't use OTG (any ESP-IDF example, such as `hello_world`), the port is `303A:1001` again,
with the MAC as its serial number, and the board is tested through both ports (section 5). The
same S3 after flashing a hello world:

![the same S3 with a hello world](manual/img/s3_both_list.svg)

A board that has **only** the native USB and no bridge (such as the ESP32-P4 WT9932P4-TINY, whose
factory app turns on OTG) then has no port the tester can open: it is listed under *Other ports*
and the tester says what to do under it. Without flashing anything, put it in **download mode**:
hold BOOT, press and release RST, release BOOT. The ROM brings the USB-Serial/JTAG back
(`303A:1001`), the board is tested, and the final reset returns it to its app. Two bench P4
boards, one on its USB-Serial/JTAG (`COM24`) and one with its factory app on OTG (`COM14`):

![two ESP32-P4 boards, one with the app's OTG](manual/img/p4_otg_list.svg)

And the P4 tested through its native USB, with no bridge: 10/10.

![ESP32-P4 report](manual/img/p4_otg_report.svg)

### 3.3 Port in use by another program

A serial monitor open on the port (esp32-logcat, idf.py monitor, PuTTY) blocks the test on that
port. The test fails with the reason, and the board is still reported back to its firmware,
because the tester never touched it through that port:

![port in use](manual/img/busy_report.svg)

Here esp32-logcat had the C3's native port open: only that port's test fails, and the suites run
through the bridge. Close the other program and test again.

If only **one** of the ports is busy (esp32-logcat on the bridge, for instance), the tester uses
the other: the suites run through the port that synced, and only the busy port's test fails.
Keep in mind that **testing resets the board**: the final reset goes back to the firmware, and a
monitor open on the other port sees a restart.

### 3.4 Board unplugged mid-run

The running test becomes **FAIL** `port disconnected…`, the following ones become **SKIP**
`not run: … failed`, and no test disappears from the report. The footer says the board is **not**
back to its firmware (it left the USB). The TUI keeps responding, and `--no-tui` exits with
code 1. In the image the ESP32 cable was pulled during the sync:

![cable pulled mid-run](manual/img/unplug_report.svg)

### 3.5 COM number that changes

The COM number depends on the PC and the USB socket (this bench's C3 has been COM10 and COM5).
The tester **never** uses it to decide anything: ports are identified by VID:PID, serial number
and MAC.

### 3.6 Cancelling

- **In the TUI:** `q` during a run.
- **In `--no-tui`:** `Ctrl+C`.

Either way, the open session gets its reset back to the firmware. In `--no-tui`, stdout stays
empty and the exit code is 2.

---

## 4. Scripts and CI

### 4.1 Text (`--no-tui`)

The same report, plus a compact sheet. Progress goes to **stderr** and the report to **stdout**:

![--no-tui](manual/img/c6_both_text.svg)

- Redirected to a file or pipe, it is plain ASCII (`+ x -`, `|`) without colours.
- `NO_COLOR=1` turns colours off even on a terminal.

```powershell
& $t --no-tui > report.txt
$env:NO_COLOR = 1; & $t --no-tui; Remove-Item Env:NO_COLOR
```

### 4.2 Picking the board (`--port`)

Without `--port`, the tester runs when there is **exactly one** board. With several, it lists
them on stderr, with the `--port` value ready to copy, and exits with code 2:

![two boards in --no-tui](manual/img/two_boards_text.svg)

`--port` takes the **port name** (`COM13`), the **USB serial number** or the **MAC**
(`e8:f6:0a:f7:ff:d4`, any case, with or without separators). It tests only that port: with
`--port` on the bridge, `usb-serial-jtag` is a SKIP `not tested: --port selects COM13` when the
same board's native port is plugged in, and `native USB not connected on this board` when it is
not. To test both ports, run without `--port`.

### 4.3 JSON (`--json`)

One JSON line on stdout, in the format of the spec `docs/context/spec/report-json.md` (the schema
version is in `schema_version`). `--json` implies `--no-tui`.

![--json](manual/img/json_json.svg)

```powershell
$r = & $t --json --port 80:53:e0:0a:5d:ac | ConvertFrom-Json
$r.summary                 # passed / failed / skipped / total
$r.board.chip              # target, name, revision
$r.tests | Where-Object state -ne 'pass'
& $t --json | Set-Content -Encoding ascii report.json   # PowerShell 5.1: save as ASCII
```

The JSON never contains the COM name (the same report must be identical on any PC).

### 4.4 Exit codes

| Code | Meaning | stdout |
|---|---|---|
| `0` | tested and nothing failed (SKIP is not a failure) | the report |
| `1` | tested and at least one test failed | the report |
| `2` | did not test: no board, several without `--port`, bad argument, WSL1, cancelled | **empty** |

```powershell
& $t --no-tui; if ($LASTEXITCODE -eq 0) { "board ok" }
```

In **cmd**: `host\target\release\devkit-tester.exe --no-tui` and `echo %ERRORLEVEL%`.

---

## 5. The board's ports

| Port | VID:PID | How the tester identifies it |
|---|---|---|
| USB-Serial/JTAG (native) | `303A:1001` | by the USB serial number, which **is** the chip's MAC; without opening the port |
| CP210x / CH340 / CH343 / CH9102 bridge | `10C4:EA60`, `1A86:…` | by opening the port: reset into the ROM, read the MAC, reset back |
| Firmware USB (OTG/TinyUSB) | `303A:4001` and other `303A:…` | not identified; listed under *Other ports* and never opened |

Three hardware facts explain what you see on screen:

- **The native port "disappears and comes back".** USB-Serial/JTAG is part of the chip. Any chip
  reset, including through the EN pin the bridge drives, drops the USB device, and Windows
  enumerates it again within 2 s. That's why the tester waits for the port to come back, looking
  for its serial number.
- **The CH340K has no serial number.** Windows makes one up (`"6"`). The tester ignores it and
  identifies the bridge by the MAC it reads.
- **OTG vs. USB-Serial/JTAG.** On the S3 (and other chips with OTG), the D+/D− pins (GPIO19/20)
  go through a selector that connects **one** of the two controllers. The reset default is
  USB-Serial/JTAG. A TinyUSB firmware switches to OTG, and the ROM's port disappears until the
  next firmware.

---

## 6. Guarantees: the board leaves as it came

Without your consent, the tester **only reads**. It talks to the **mask-ROM bootloader** of the
chip, which comes from the factory, cannot be erased and answers even with an empty flash. With it
(`enter` on screen 2.2, or `--yes`), it also loads the test firmware **into RAM**, through that
same ROM; the final reset clears it.

| The tester does | Why | Stays on the board? |
|---|---|---|
| Toggles DTR/RTS (EN and GPIO0/GPIO9) | enter the bootloader and leave it | no |
| Reads registers, eFuses, flash ID | the tests | no |
| Writes SPI controller registers and flash parameters in ROM RAM | read the JEDEC ID | no: the final reset clears them |
| Loads the test firmware into RAM, at 460 800 baud over a bridge (only with your consent) | the on-board tests | no: the final reset clears RAM |
| **Never:** writes flash, burns eFuses | — | — |

- **At the end**, every session ends with a hard reset. The board runs the firmware it had again,
  and the report confirms it with `✓ board back to its app`.
- **The "never" is enforced in code:** a test (`host/tests/rom_operations.rs`) fails the build if
  anyone calls an espflash write function.
- **Details:** ADR-003, ADR-009 and ADR-012.

---

## 7. Troubleshooting

| Symptom | Cause | What to do |
|---|---|---|
| No board in the list | charge-only cable; bridge driver missing | another cable; install the CH34x/CP210x driver; check that the COM shows in Device Manager |
| `identification failed: timeout` on a bridge | board just plugged in, still booting; marginal auto-reset (DevKit V1) | wait 2 s and press `i`; the tester already tries twice |
| `✕ … port busy` | another program has the port open | close the serial monitor |
| `sync failed: timeout` (or `os error 31`) only on the native port, every attempt | the chip's USB-Serial/JTAG got stuck when reopened while re-enumerating; on the bench it only happened **behind a USB hub** (3 times; directly on the notebook, 0 in over 30 cycles) | plug the board **directly into the PC, no hub**; to clear it, a reset through the bridge (test again through the bridge) or unplug both cables (issues #65, #73) |
| A bridge stops answering, even `esptool` gets `Write timeout` | the bridge got stuck behind the hub (seen on a CH9102) | unplug, wait 5 s and plug it directly into the PC |
| The native USB shows under *Other ports* | the firmware uses USB OTG | normal; to test it, flash firmware without OTG |
| The S3 demo's serial monitor shows `SHA-256 comparison failed … Attempting to boot anyway` | the factory demo bootloader has a stale hash | not the tester: it also appears on RST; the board works |
| `WSL1 is not supported` | WSL1 has no USB devices | use Windows directly, or WSL2 with `usbipd-win` |
| `--no-tui` exits 2 with nothing on stdout | no board, or several without `--port` | read stderr: it lists the boards and the `--port` for each |

---

## 8. Quick reference

**TUI keys**

| Screen | Keys |
|---|---|
| List | `↑↓` pick · `enter` allow and test · `i` identify bridges · `q`/`Esc` quit |
| Allow | `enter` ROM + RAM · `n` ROM only · `s` skip the bridges · `Esc` back · `Ctrl+C` quit |
| Identify | `y` identify · `n` skip |
| Running | `↑↓ PgUp PgDn Home End` scroll · `q`/`Esc`/`Ctrl+C` cancel |
| Result | `tab` Report/Board · `↑↓ PgUp PgDn Home End` scroll · `enter` back · `q` quit |

**Options**

| Option | Does |
|---|---|
| (none) | opens the TUI; takes `--firmware-dir` |
| `--no-tui` | text report on stdout, progress on stderr |
| `--json` | JSON report (spec `report-json.md`); implies `--no-tui` |
| `--port X` | tests only port X (name, serial number or MAC); needs `--no-tui` or `--json` |
| `--yes` | allows loading the test firmware into the board's RAM (nothing goes to flash); without it, `load/ram-image` is a SKIP. Needs `--no-tui` or `--json` |
| `--no-flash-write` | with `--yes`: RAM only, the flash is left untouched (the test of one blank sector is a SKIP) |
| `--firmware-dir DIR` | folder with the test firmware builds (`build-<chip>`); default: the `DKT_FIRMWARE_DIR` variable. Also for the TUI |
| `--help`, `--version` | help and version |

**Exit codes:** `0` ok · `1` some FAIL · `2` did not test (empty stdout).

---

## How the images were made

1. **Recording:** `host/examples/record_session.rs <name>` runs the real tester on the bench, read
   only as always. It saves to `docs/project/manual/sessions/<name>.json`:
   - the ports Windows listed;
   - the bridge identifications;
   - the report in `--json` format.
2. **Drawing:** `host/examples/manual_screenshots.rs` reads each recording and:
   - rebuilds the screens by feeding the real events through the **same** state machine and the
     **same** drawing functions as the TUI and `--no-tui`;
   - exports each screen as a terminal window in SVG to `docs/project/manual/img/`.

   Running it twice changes no file.
3. **Check:** the test `host/tests/manual_images.rs` checks that every image cited here exists and
   came from a recording.

When the output changes, record again and run the generator: the images always show what the
tester actually does.

```powershell
cargo run --manifest-path host/Cargo.toml --example record_session -- c6_both --note "C6, CH343 + native"
cargo run --manifest-path host/Cargo.toml --example manual_screenshots
```
