//! Bench tool (spike #78): loads the RAM test image through the ROM, measures the load and the
//! ROM's flash MD5, reads the image's console, then hard-resets the board back to its app.
//!
//! ```powershell
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM10
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM10 --baud 115200 --md5 4
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM6 --console-secs 15
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM10 --run none --capture c6.bin
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM10 `
//!     --elf firmware/test_apps/dkt_report/build-esp32c6/dkt_report_test.elf
//! ```
//!
//! Options: `--firmware-dir <dir>` (default: `DKT_FIRMWARE_DIR`, else `firmware`, the
//! repository layout with `build-<target>/devkit_tester_fw.elf`); `--baud <n>` for the load over
//! a bridge (default 460800, ignored on the native port); `--md5 <MiB>` adds an MD5 of the
//! first `<MiB>` MiB of flash to the 64 KiB and 1 MiB ones; `--console-secs <s>` (default 5).
//! `--elf <file>` loads that ELF instead (a test app under `firmware/test_apps`; its
//! `config/sdkconfig.json` next to it gives the target and revisions). `--run <0xSECTOR|none>`
//! answers every `@DKT1 hello` with the host's `run` line until the image sends another record
//! (spec result-protocol.md §6); without it the image times out and sends `abort`. `--capture
//! <file>` saves the console's raw bytes (protocol fixtures). The console stops early at
//! `done`/`abort` or at Unity's summary; with `--elf` that summary must come, with 0 failures.
//!
//! Nothing is written to flash (ADR-012): `MEM_*` to SRAM, `SPI_FLASH_MD5` (a read),
//! `CHANGE_BAUDRATE` (volatile) and, on the ESP32-P4 only, one volatile `WRITE_REG`. Console
//! bytes are printed through `SafeText` (printable ASCII only). A line with `rst:` after the
//! jump is the ROM banner: the chip reset (watchdog?) and is reported as such. Exit code: 0 when
//! every step worked, 1 when one failed, 2 for bad usage or a port not found.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use esp32_devkit_tester::image;
use esp32_devkit_tester::probe::protocol::{self, Item, LineFramer, Message};
use esp32_devkit_tester::probe::{EspflashProbe, Probe, ProbeError, RamImage};
use esp32_devkit_tester::report::SafeText;
use esp32_devkit_tester::transport::{self, PortDesc};

const USAGE: &str = "usage: load_ram <port> [--firmware-dir <dir> | --elf <file>] [--baud <n>] \
                     [--md5 <MiB>] [--console-secs <s>] [--run <0xSECTOR|none>] \
                     [--capture <file>]";

const MIB: u32 = 1024 * 1024;

struct Args {
    port: String,
    firmware_dir: PathBuf,
    baud: u32,
    md5_mib: Option<u32>,
    console: Duration,
    elf: Option<PathBuf>,
    /// `Some(sector)` with `--run`: the `run` line's `flash-sector` (`None` = `none`).
    run: Option<Option<u32>>,
    capture: Option<PathBuf>,
}

fn parse_sector(text: &str) -> Result<Option<u32>, String> {
    if text == "none" {
        return Ok(None);
    }
    let hex = text
        .strip_prefix("0x")
        .ok_or("--run takes none or 0x<sector>")?;
    let addr = u32::from_str_radix(hex, 16).map_err(|_| "bad --run sector")?;
    if addr % 4096 != 0 {
        return Err("--run sector must be aligned to 4096".to_owned());
    }
    Ok(Some(addr))
}

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let mut port = None;
    let mut firmware_dir = std::env::var_os("DKT_FIRMWARE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("firmware"));
    let mut baud = 460_800;
    let mut md5_mib = None;
    let mut console = Duration::from_secs(5);
    let mut elf = None;
    let mut run = None;
    let mut capture = None;
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--firmware-dir" => firmware_dir = PathBuf::from(value("--firmware-dir")?),
            "--baud" => baud = value("--baud")?.parse().map_err(|_| "bad --baud")?,
            "--md5" => md5_mib = Some(value("--md5")?.parse().map_err(|_| "bad --md5")?),
            "--console-secs" => {
                let secs: u64 = value("--console-secs")?
                    .parse()
                    .map_err(|_| "bad --console-secs")?;
                console = Duration::from_secs(secs);
            }
            "--elf" => elf = Some(PathBuf::from(value("--elf")?)),
            "--run" => run = Some(parse_sector(&value("--run")?)?),
            "--capture" => capture = Some(PathBuf::from(value("--capture")?)),
            "-h" | "--help" => return Err(String::new()),
            other if !other.starts_with('-') && port.is_none() => port = Some(other.to_owned()),
            other => return Err(format!("unexpected argument {other:?}")),
        }
    }
    Ok(Args {
        port: port.ok_or("missing <port>")?,
        firmware_dir,
        baud,
        md5_mib,
        console,
        elf,
        run,
        capture,
    })
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(error) => {
            if !error.is_empty() {
                eprintln!("{error}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let ports = match transport::enumerate() {
        Ok(ports) => ports,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let Some(port) = find(&ports, &args.port) else {
        eprintln!("port {:?} not found", args.port);
        return ExitCode::from(2);
    };
    println!("port: {} {:?}", port.name, transport::classify(port));

    let mut probe = EspflashProbe::new();
    let ok = run(&mut probe, port, &args);
    let reset = step("hard_reset", || probe.hard_reset());
    if ok && reset.is_some() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn find<'a>(ports: &'a [PortDesc], name: &str) -> Option<&'a PortDesc> {
    ports
        .iter()
        .find(|port| port.name.eq_ignore_ascii_case(name))
}

/// Runs one step, printing its value (or error) and duration.
fn step<T: std::fmt::Debug>(label: &str, f: impl FnOnce() -> Result<T, ProbeError>) -> Option<T> {
    let start = Instant::now();
    let result = f();
    let ms = start.elapsed().as_millis();
    match result {
        Ok(value) => {
            println!("{label:<16} {ms:>6} ms  {value:?}");
            Some(value)
        }
        Err(error) => {
            println!("{label:<16} {ms:>6} ms  ERROR {error}");
            None
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn run(probe: &mut EspflashProbe, port: &PortDesc, args: &Args) -> bool {
    if step("connect", || probe.connect(port)).is_none() {
        return false;
    }
    let Some(chip) = step("chip", || probe.chip()) else {
        return false;
    };
    let Some(revision) = step("revision", || probe.revision()) else {
        return false;
    };
    step("mac", || probe.mac());

    // The image: chosen by the revision, never across silicon families; `--elf` names one.
    let ram_image = match &args.elf {
        Some(elf) => match image_from_elf(elf) {
            Ok(image) => image,
            Err(error) => {
                println!("image            {}: {error}", elf.display());
                return false;
            }
        },
        None => match choose_image(args, chip, revision) {
            Some(Ok(image)) => image,
            Some(Err(())) => return false,
            None => return true,
        },
    };
    println!(
        "image            {} ({}, {}, {} bytes of ELF)",
        ram_image.label,
        ram_image.target,
        ram_image.revisions,
        ram_image.elf.len()
    );

    // ROM SPI_FLASH_MD5: speed per MiB defines the comparison region (spec §8).
    let mut ok = true;
    let mut regions = vec![64 * 1024, MIB];
    if let Some(mib) = args.md5_mib {
        regions.push(mib.saturating_mul(MIB));
    }
    for len in regions {
        let start = Instant::now();
        match probe.flash_md5(0, len) {
            Ok(md5) => {
                let secs = start.elapsed().as_secs_f64();
                let per_mib = secs / (f64::from(len) / f64::from(MIB));
                println!(
                    "flash_md5        {:>6} ms  0x0+{len:#x} {} ({per_mib:.2} s/MiB)",
                    start.elapsed().as_millis(),
                    hex(&md5)
                );
            }
            Err(error) => {
                println!("flash_md5        ERROR {error}");
                ok = false;
            }
        }
    }

    // Load and jump.
    let mut last_section = 0;
    let mut progress = |p: esp32_devkit_tester::probe::LoadProgress| {
        if p.section != last_section {
            last_section = p.section;
            println!(
                "  section {:>2}: {:>3} block(s) of {} bytes",
                p.section, p.blocks, p.block_size
            );
        }
    };
    let Some(stats) = step("load_ram", || {
        probe.load_ram(&ram_image, args.baud, &mut progress)
    }) else {
        return false;
    };
    let jumped = Instant::now();
    let secs = stats.elapsed.as_secs_f64();
    println!(
        "load             {:.2} s, {} sections, {} blocks, at {}{}",
        secs,
        stats.sections,
        stats.blocks,
        stats
            .baud
            .map_or("native USB".to_owned(), |b| format!("{b} baud")),
        stats
            .fallback
            .as_ref()
            .map_or(String::new(), |f| format!(" — fallback: {f}"))
    );

    // The image's console, on the same handle.
    let mut console = Console {
        run: args.run,
        ..Console::default()
    };
    let mut raw = Vec::new();
    let mut framer = LineFramer::new();
    let mut first_byte: Option<Duration> = None;
    let mut buf = [0u8; 512];
    while jumped.elapsed() < args.console && !console.finished {
        match probe.console_read(&mut buf, Duration::from_millis(100)) {
            Ok(0) => {}
            Ok(n) => {
                first_byte.get_or_insert(jumped.elapsed());
                raw.extend_from_slice(&buf[..n]);
                let mut lines = Vec::new();
                framer.push(&buf[..n], &mut |line| lines.push(line));
                for line in lines {
                    let at = jumped.elapsed().as_millis();
                    if let Some(reply) = console.line(&line, at)
                        && let Err(error) = probe.console_write(&reply)
                    {
                        println!("console_write    +{at} ms  ERROR {error}");
                        ok = false;
                    }
                }
            }
            Err(error) => {
                println!(
                    "console_read     +{} ms  ERROR {error}",
                    jumped.elapsed().as_millis()
                );
                ok = false;
                break;
            }
        }
    }
    if let Some(path) = &args.capture {
        match std::fs::write(path, &raw) {
            Ok(()) => println!("capture          {} bytes to {}", raw.len(), path.display()),
            Err(error) => {
                println!("capture          {}: {error}", path.display());
                ok = false;
            }
        }
    }
    let listed = transport::enumerate()
        .map(|ports| ports.iter().any(|p| p.name == port.name))
        .unwrap_or(false);
    println!(
        "console          first byte after {} ms, {} line(s), {} record(s), {} corrupt, \
         ROM banner (reset) seen: {}, port still listed: {listed}",
        first_byte.map_or("never".to_owned(), |d| d.as_millis().to_string()),
        console.lines,
        console.records,
        console.corrupt,
        console.reset_seen
    );
    // A test app (`--elf`) must end with Unity's summary, and with no failures.
    let unity_ok = match console.unity_failures {
        Some(failures) => failures == 0,
        None => args.elf.is_none(),
    };
    if args.elf.is_some() {
        println!(
            "unity            {}",
            console
                .unity_failures
                .map_or("no summary line".to_owned(), |f| format!("{f} failure(s)"))
        );
    }
    // `--console-secs 0` skips the console: then only the load is judged.
    ok && (args.console.is_zero() || first_byte.is_some())
        && !console.reset_seen
        && console.corrupt == 0
        && unity_ok
        && listed
}

/// What the console showed, line by line.
#[derive(Default)]
struct Console {
    /// The `run` to answer `hello` with, until the image moves on.
    run: Option<Option<u32>>,
    /// The image sent a record after a `run` went out: no more `run`.
    started: bool,
    run_sent: bool,
    finished: bool,
    lines: usize,
    records: usize,
    corrupt: usize,
    reset_seen: bool,
    /// `F` of Unity's `N Tests F Failures I Ignored` line.
    unity_failures: Option<u32>,
}

impl Console {
    /// Prints one line; returns the bytes to send back, if any.
    fn line(&mut self, line: &protocol::Line, at: u128) -> Option<Vec<u8>> {
        self.lines += 1;
        let text = match line {
            protocol::Line::Text(bytes) => SafeText::from_board(&String::from_utf8_lossy(bytes)),
            protocol::Line::TooLong => SafeText::from_board("[line too long]"),
        };
        println!("  console +{at:>5} ms | {}", text.as_str().trim_end());
        match line.classify() {
            Item::Reset { .. } => self.reset_seen = true,
            Item::Corrupt { why, .. } => {
                self.corrupt += 1;
                println!("                         corrupt record: {why:?}");
            }
            Item::Record { msg, .. } => {
                self.records += 1;
                match msg {
                    Message::Hello { .. } => {
                        if let (Some(sector), false) = (self.run, self.started) {
                            self.run_sent = true;
                            println!("                         -> run");
                            return Some(protocol::run_line(sector));
                        }
                    }
                    Message::Done { .. } | Message::Abort { .. } => {
                        self.started |= self.run_sent;
                        self.finished = true;
                    }
                    _ => self.started |= self.run_sent,
                }
            }
            Item::Log(bytes) => {
                if let Some(failures) = unity_failures(&bytes) {
                    self.unity_failures = Some(failures);
                    self.finished = true;
                }
            }
            Item::TooLong => {}
        }
        None
    }
}

/// `F` from Unity's summary line `N Tests F Failures I Ignored`.
fn unity_failures(line: &[u8]) -> Option<u32> {
    let text = std::str::from_utf8(line).ok()?;
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.as_slice() {
        [_, "Tests", failures, "Failures", _, "Ignored"] => failures.parse().ok(),
        _ => None,
    }
}

/// The image the revision asks for: `None` = no image for this chip (a SKIP, not a failure),
/// `Some(Err)` = the firmware folder is unusable (already printed).
fn choose_image(
    args: &Args,
    chip: esp32_devkit_tester::chips::Chip,
    revision: esp32_devkit_tester::probe::Revision,
) -> Option<Result<RamImage, ()>> {
    let target = chip.caps().target;
    let candidates = match image::scan(&args.firmware_dir, target) {
        Ok(candidates) => candidates,
        Err(error) => {
            println!("image            {}: {error}", args.firmware_dir.display());
            return Some(Err(()));
        }
    };
    for c in &candidates {
        println!(
            "image candidate  {} ({}, {})",
            c.label, c.target, c.revisions
        );
    }
    let chosen = match image::select(&candidates, chip, revision) {
        Ok(chosen) => chosen,
        Err(error) => {
            println!("image            SKIP {error}");
            return None;
        }
    };
    match chosen.load() {
        Ok(image) => Some(Ok(image)),
        Err(error) => {
            println!("image            {}: {error}", chosen.dir.display());
            Some(Err(()))
        }
    }
}

/// A RAM image from any ELF of ours: target and revisions from the `config/sdkconfig.json` of
/// its build folder. `load_ram` checks them against the chip before sending a byte.
fn image_from_elf(elf: &Path) -> Result<RamImage, String> {
    let dir = elf.parent().ok_or("the ELF has no folder")?;
    let sdkconfig = dir.join("config").join("sdkconfig.json");
    let text = std::fs::read_to_string(&sdkconfig)
        .map_err(|error| format!("{}: {error}", sdkconfig.display()))?;
    let (target, revisions) =
        image::parse_sdkconfig(&text).ok_or("sdkconfig.json has no target or revisions")?;
    let label = elf.file_stem().map_or_else(
        || "image".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    Ok(RamImage {
        target,
        revisions,
        label,
        elf: std::fs::read(elf).map_err(|error| error.to_string())?,
    })
}
