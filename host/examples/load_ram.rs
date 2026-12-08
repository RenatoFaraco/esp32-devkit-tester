//! Bench tool (spike #78): loads the RAM test image through the ROM, measures the load and the
//! ROM's flash MD5, reads the image's console, then hard-resets the board back to its app.
//!
//! ```powershell
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM10
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM10 --baud 115200 --md5 4
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- COM6 --console-secs 15
//! ```
//!
//! Options: `--firmware-dir <dir>` (default: `DKT_FIRMWARE_DIR`, else `firmware`, the
//! repository layout with `build-<target>/devkit_tester_fw.elf`); `--baud <n>` for the load over
//! a bridge (default 460800, ignored on the native port); `--md5 <MiB>` adds an MD5 of the
//! first `<MiB>` MiB of flash to the 64 KiB and 1 MiB ones; `--console-secs <s>` (default 5).
//!
//! Nothing is written to flash (ADR-012): `MEM_*` to SRAM, `SPI_FLASH_MD5` (a read),
//! `CHANGE_BAUDRATE` (volatile) and, on the ESP32-P4 only, one volatile `WRITE_REG`. Console
//! bytes are printed through `SafeText` (printable ASCII only). A line with `rst:` after the
//! jump is the ROM banner: the chip reset (watchdog?) and is reported as such. Exit code: 0 when
//! every step worked, 1 when one failed, 2 for bad usage or a port not found.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use esp32_devkit_tester::image;
use esp32_devkit_tester::probe::{EspflashProbe, Probe, ProbeError};
use esp32_devkit_tester::report::SafeText;
use esp32_devkit_tester::transport::{self, PortDesc};

const USAGE: &str = "usage: load_ram <port> [--firmware-dir <dir>] [--baud <n>] [--md5 <MiB>] \
                     [--console-secs <s>]";

const MIB: u32 = 1024 * 1024;

struct Args {
    port: String,
    firmware_dir: PathBuf,
    baud: u32,
    md5_mib: Option<u32>,
    console: Duration,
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

    // The image: chosen by the revision, never across silicon families.
    let target = chip.caps().target;
    let candidates = match image::scan(&args.firmware_dir, target) {
        Ok(candidates) => candidates,
        Err(error) => {
            println!("image            {}: {error}", args.firmware_dir.display());
            return false;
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
            return true;
        }
    };
    let ram_image = match chosen.load() {
        Ok(image) => image,
        Err(error) => {
            println!("image            {}: {error}", chosen.dir.display());
            return false;
        }
    };
    println!(
        "image            {} ({} bytes of ELF)",
        chosen.label,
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
    let mut first_byte: Option<Duration> = None;
    let mut line = Vec::new();
    let mut lines = 0usize;
    let mut reset_seen = false;
    let mut buf = [0u8; 512];
    while jumped.elapsed() < args.console {
        match probe.console_read(&mut buf, Duration::from_millis(100)) {
            Ok(0) => {}
            Ok(n) => {
                first_byte.get_or_insert(jumped.elapsed());
                for &byte in &buf[..n] {
                    if byte == b'\r' {
                        continue;
                    }
                    if byte == b'\n' {
                        let text = SafeText::from_board(&String::from_utf8_lossy(&line));
                        let text = text.as_str().trim_end();
                        reset_seen |= text.contains("rst:");
                        println!("  console +{:>5} ms | {text}", jumped.elapsed().as_millis());
                        lines += 1;
                        line.clear();
                    } else {
                        line.push(byte);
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
    let listed = transport::enumerate()
        .map(|ports| ports.iter().any(|p| p.name == port.name))
        .unwrap_or(false);
    println!(
        "console          first byte after {} ms, {lines} line(s), ROM banner (reset) seen: \
         {reset_seen}, port still listed: {listed}",
        first_byte.map_or("never".to_owned(), |d| d.as_millis().to_string())
    );
    // `--console-secs 0` skips the console: then only the load is judged.
    ok && (args.console.is_zero() || first_byte.is_some()) && !reset_seen && listed
}
