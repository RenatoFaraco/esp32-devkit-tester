//! The `@DKT1` result protocol (spec `docs/context/spec/result-protocol.md`, ADR-005): bytes from
//! the test image's console → lines → records → typed messages. Pure: no port, no terminal, no
//! session state; the session (#81) feeds it bytes and applies the rules of the catalog.
//!
//! # Why three layers
//! The console is a byte stream with no framing: a line may arrive in fifty reads, may never end
//! (garbage without `LF`, e.g. what the image prints before it reprograms the UART after a baud
//! change), or may be cut by a reset, after which the ROM prints its banner. Each layer has a
//! bound so the host never allocates without limit:
//!
//! 1. [`LineFramer`]: `LF` ends a line, a `CR` before it is dropped, at most [`MAX_LINE`] bytes
//!    (spec §2);
//! 2. [`classify`]: a line is log, the ROM's reset banner, or a record — the **last** `@DKT1 ` of
//!    the line to its end, at most [`MAX_RECORD`] bytes, checked by CRC-16 (spec §3–§4, §7);
//! 3. [`Message`]: the verb and its keys, with every format the parser can judge alone (spec §5).
//!
//! What needs the session — the catalog, the order of records, timeouts, a `hello` that does not
//! match the board — is not decided here: the message carries the values and the session
//! compares them (spec §6–§7).
//!
//! # Board text
//! Every value comes from the board. Structured values (suite and test names, target, MAC,
//! versions) are validated against their grammar and are plain ASCII. Free text (`read`, `msg`,
//! `idf`, `fault`) stays as [`BoardText`]: decoded bytes with no `Display`, so it can only reach a
//! screen through the report's sanitizing edge (`SafeText::from_board`).

use std::fmt;

use crate::transport::Mac;

/// The record prefix, with its space (spec §3). `@DKT2 ` and anything else is log for v0.2.
pub const PREFIX: &[u8] = b"@DKT1 ";

/// Longest line the framer keeps, without its terminator (spec §2).
pub const MAX_LINE: usize = 512;

/// Longest record, from the `@` to the last CRC digit (spec §2).
pub const MAX_RECORD: usize = 255;

/// Longest `rst:` reason kept from a reset banner.
const MAX_RST: usize = 64;

// ---------------------------------------------------------------------------------------------
// CRC
// ---------------------------------------------------------------------------------------------

/// CRC-16/CCITT-FALSE (spec §4): polynomial `0x1021`, initial `0xFFFF`, no reflection, no final
/// xor. Bit by bit, no table: records are at most 255 bytes.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

// ---------------------------------------------------------------------------------------------
// Bytes → lines
// ---------------------------------------------------------------------------------------------

/// One line out of the [`LineFramer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// The bytes of a line, without `LF` (and without the `CR` before it).
    Text(Vec<u8>),
    /// A line passed [`MAX_LINE`] bytes: its bytes were dropped up to the next `LF`. Counted as
    /// one log line `[line too long]` (spec §2).
    TooLong,
}

/// Splits the console byte stream into [`Line`]s (spec §2). Keeps at most [`MAX_LINE`] bytes.
#[derive(Debug, Default)]
pub struct LineFramer {
    buf: Vec<u8>,
    /// After a too long line: drop bytes until the next `LF`.
    discarding: bool,
}

impl LineFramer {
    /// An empty framer.
    pub fn new() -> LineFramer {
        LineFramer::default()
    }

    /// Feeds `bytes`; every line they complete goes to `out`, in order. A partial line waits for
    /// the next call.
    pub fn push(&mut self, bytes: &[u8], out: &mut impl FnMut(Line)) {
        for &byte in bytes {
            if byte == b'\n' {
                if self.discarding {
                    self.discarding = false;
                } else {
                    if self.buf.last() == Some(&b'\r') {
                        self.buf.pop();
                    }
                    out(Line::Text(std::mem::take(&mut self.buf)));
                }
            } else if !self.discarding {
                // One byte of slack for the CR of a CRLF right at the limit.
                let full =
                    self.buf.len() > MAX_LINE || (self.buf.len() == MAX_LINE && byte != b'\r');
                if full {
                    self.buf.clear();
                    self.discarding = true;
                    out(Line::TooLong);
                } else {
                    self.buf.push(byte);
                }
            }
        }
    }

    /// Bytes of the line still waiting for its `LF`.
    pub fn pending(&self) -> usize {
        self.buf.len()
    }
}

// ---------------------------------------------------------------------------------------------
// Lines → items
// ---------------------------------------------------------------------------------------------

/// What one console line is (spec §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// Not a record: IDF log, Unity output, garbage. Raw bytes; the session keeps the last ones,
    /// sanitized.
    Log(Vec<u8>),
    /// The line starts like the ROM's reset banner (`ets `, `ESP-ROM:`, `rst:0x`): the chip
    /// reset. `rst` is the reset reason of a `rst:0x…` line, up to its first comma, printable
    /// ASCII only (`"rst:0xc (RTC_SW_CPU_RST)"`).
    Reset {
        /// Reset reason, when the line has one.
        rst: Option<String>,
    },
    /// A valid record. `log_prefix` is whatever came before it on the line (often empty).
    Record {
        /// The message.
        msg: Message,
        /// Bytes before the `@DKT1 ` on the same line: log.
        log_prefix: Vec<u8>,
    },
    /// The line has `@DKT1 ` but the record is not valid: ignored and counted (spec §7).
    Corrupt {
        /// Why.
        why: Corrupt,
        /// Bytes before the `@DKT1 ` on the same line: log.
        log_prefix: Vec<u8>,
    },
    /// A line longer than [`MAX_LINE`] (from [`Line::TooLong`]).
    TooLong,
}

impl Line {
    /// [`classify`] for a framed line.
    pub fn classify(&self) -> Item {
        match self {
            Line::Text(bytes) => classify(bytes),
            Line::TooLong => Item::TooLong,
        }
    }
}

/// How lines of the ROM's reset banner start (spec §7): `ets ` (ESP32), `ESP-ROM:` (the
/// others) and the `rst:0x…` line of both.
const RESET_STARTS: [&[u8]; 3] = [b"ets ", b"ESP-ROM:", b"rst:0x"];

/// Classifies one line (spec §7).
pub fn classify(line: &[u8]) -> Item {
    if RESET_STARTS.iter().any(|start| line.starts_with(start)) {
        let rst = line.starts_with(b"rst:0x").then(|| reset_reason(line));
        return Item::Reset { rst };
    }
    let Some(at) = rfind(line, PREFIX) else {
        return Item::Log(line.to_vec());
    };
    let log_prefix = line[..at].to_vec();
    match parse_record(&line[at..]) {
        Ok(msg) => Item::Record { msg, log_prefix },
        Err(why) => Item::Corrupt { why, log_prefix },
    }
}

/// `rst:0xc (RTC_SW_CPU_RST),boot:0x8 (…)` → `rst:0xc (RTC_SW_CPU_RST)`, printable ASCII only.
fn reset_reason(line: &[u8]) -> String {
    line.iter()
        .take_while(|&&b| b != b',')
        .map(|&b| {
            if (0x20..=0x7E).contains(&b) {
                char::from(b)
            } else {
                '?'
            }
        })
        .take(MAX_RST)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Start of the last occurrence of `needle` in `haystack`.
fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

// ---------------------------------------------------------------------------------------------
// Records → messages
// ---------------------------------------------------------------------------------------------

/// Why a record is not valid (spec §7). Host-written text; key names are grammar-checked ASCII.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Corrupt {
    /// More than [`MAX_RECORD`] bytes.
    TooLong,
    /// Not the grammar of spec §3 (what failed).
    Grammar(&'static str),
    /// The CRC does not match the record.
    Crc {
        /// CRC written in the record.
        got: u16,
        /// CRC computed over the record.
        want: u16,
    },
    /// The same key twice in one record.
    DuplicateKey(String),
    /// A key this verb requires is missing.
    MissingKey(&'static str),
    /// A key's value is out of its format (`state=maybe`, `ms=1.5`).
    BadValue(&'static str),
}

impl fmt::Display for Corrupt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Corrupt::TooLong => write!(f, "record longer than {MAX_RECORD} bytes"),
            Corrupt::Grammar(what) => write!(f, "bad grammar: {what}"),
            Corrupt::Crc { got, want } => write!(f, "CRC {got:04X}, expected {want:04X}"),
            Corrupt::DuplicateKey(key) => write!(f, "key {key} repeated"),
            Corrupt::MissingKey(key) => write!(f, "missing key {key}"),
            Corrupt::BadValue(key) => write!(f, "bad value for {key}"),
        }
    }
}

/// Free text from the board (`read`, `msg`, `idf`, `fault`): the bytes after `%HH` decoding.
///
/// No `Display` on purpose: it may hold any byte, including `ESC`. Pass [`lossy`](Self::lossy)
/// to `SafeText::from_board` before showing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardText(Vec<u8>);

impl BoardText {
    /// The decoded bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The bytes as text, invalid UTF-8 replaced (still unsanitized board text).
    pub fn lossy(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }
}

/// `image=` of the `hello` (spec §5, ADR-012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Image {
    /// The RAM image with the flash driver (and PSRAM where the chip has it).
    Full,
    /// The pure RAM image (original ESP32): no flash driver, cache or PSRAM.
    Pure,
    /// A value this host does not know (additive, spec §11).
    Other(String),
}

/// `state=` of a `test` record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Passed (for a test the host judges: "measured", spec §8).
    Pass,
    /// Failed; `msg` says why.
    Fail,
    /// Not applicable; `msg` says why.
    Skip,
}

/// `pass`/`fail`/`skip` counts of an `end` or `done` (diagnostic only, spec §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// Tests passed.
    pub pass: u32,
    /// Tests failed.
    pub fail: u32,
    /// Tests skipped.
    pub skip: u32,
}

/// One valid record (spec §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The image is up; repeated until the host sends `run`.
    Hello {
        /// Protocol version (the session requires 1).
        proto: u32,
        /// Firmware version, SemVer without `v` (the session requires its own).
        fw: String,
        /// ESP-IDF target of the image (`"esp32c6"`).
        target: String,
        /// Base MAC as the image read it.
        mac: Mac,
        /// Which RAM image this is.
        image: Image,
        /// ESP-IDF version, if sent.
        idf: Option<BoardText>,
        /// Fault-injection build name, if this is one (spec §5, PRD F8).
        fault: Option<BoardText>,
    },
    /// Host → board: start, with the sector the flash test may write (`None` = no write).
    Run {
        /// Sector address, aligned to 4096; `None` for `flash-sector=none`.
        flash_sector: Option<u32>,
    },
    /// The plan of a suite, in run order.
    Begin {
        /// Suite name.
        suite: String,
        /// Test names, in order.
        tests: Vec<String>,
    },
    /// A test started: the session arms its timeout.
    Start {
        /// Suite name.
        suite: String,
        /// Test name.
        name: String,
    },
    /// A test result.
    Test {
        /// Suite name.
        suite: String,
        /// Test name.
        name: String,
        /// Outcome on the board.
        state: State,
        /// Duration measured on the board, ms.
        ms: u64,
        /// The value read, in the catalog's wire format (spec §8).
        read: Option<BoardText>,
        /// Why; always present for `fail` and `skip`.
        msg: Option<BoardText>,
    },
    /// End of a suite.
    End {
        /// Suite name.
        suite: String,
        /// The firmware's counts.
        counts: Counts,
    },
    /// End of the run.
    Done {
        /// The firmware's totals.
        counts: Counts,
    },
    /// The firmware cannot go on.
    Abort {
        /// Why.
        msg: BoardText,
    },
    /// A verb this host does not know: ignored (additive, spec §5/§11).
    Unknown {
        /// The verb.
        verb: String,
    },
}

/// Parses one record: `@DKT1 ` to the last CRC digit, nothing before or after (spec §3–§5).
pub fn parse_record(record: &[u8]) -> Result<Message, Corrupt> {
    if record.len() > MAX_RECORD {
        return Err(Corrupt::TooLong);
    }
    let Some(rest) = record.strip_prefix(PREFIX) else {
        return Err(Corrupt::Grammar("no @DKT1 prefix"));
    };
    let Some(star) = rfind(record, b" *") else {
        return Err(Corrupt::Grammar("no CRC"));
    };
    let crc_text = &record[star + 2..];
    let got = parse_hex_upper(crc_text)
        .filter(|_| crc_text.len() == 4)
        .ok_or(Corrupt::Grammar("CRC is not 4 uppercase hex digits"))?;
    let covered = &record[..star];
    let want = crc16(covered);
    if got != u32::from(want) {
        return Err(Corrupt::Crc {
            got: u16::try_from(got).unwrap_or(u16::MAX),
            want,
        });
    }

    // Between the prefix and " *": verb and pairs, one space apart.
    let body = &rest[..covered.len().saturating_sub(PREFIX.len())];
    let mut tokens = body.split(|&b| b == b' ');
    let verb = tokens.next().unwrap_or_default();
    if verb.is_empty()
        || verb.len() > 16
        || !verb.iter().all(|&b| b.is_ascii_lowercase() || b == b'-')
    {
        return Err(Corrupt::Grammar("bad verb"));
    }
    let mut pairs = Pairs::default();
    for token in tokens {
        let Some(eq) = token.iter().position(|&b| b == b'=') else {
            return Err(if token.is_empty() {
                Corrupt::Grammar("extra space")
            } else {
                Corrupt::Grammar("pair without '='")
            });
        };
        let key = &token[..eq];
        if !is_key(key) {
            return Err(Corrupt::Grammar("bad key"));
        }
        let value = decode_value(&token[eq + 1..])?;
        let key = String::from_utf8_lossy(key).into_owned();
        if pairs.0.iter().any(|(k, _)| *k == key) {
            return Err(Corrupt::DuplicateKey(key));
        }
        pairs.0.push((key, value));
    }
    message(&String::from_utf8_lossy(verb), &pairs)
}

/// The decoded pairs of one record, in order.
#[derive(Default)]
struct Pairs(Vec<(String, Vec<u8>)>);

impl Pairs {
    fn get(&self, key: &str) -> Option<&[u8]> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_slice())
    }

    fn req(&self, key: &'static str) -> Result<&[u8], Corrupt> {
        self.get(key).ok_or(Corrupt::MissingKey(key))
    }

    /// A required value that must satisfy `ok`, as an ASCII string.
    fn text(&self, key: &'static str, ok: fn(&[u8]) -> bool) -> Result<String, Corrupt> {
        let value = self.req(key)?;
        if ok(value) {
            Ok(String::from_utf8_lossy(value).into_owned())
        } else {
            Err(Corrupt::BadValue(key))
        }
    }

    fn number<T: std::str::FromStr>(&self, key: &'static str) -> Result<T, Corrupt> {
        let value = self.req(key)?;
        if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
            return Err(Corrupt::BadValue(key));
        }
        String::from_utf8_lossy(value)
            .parse()
            .map_err(|_| Corrupt::BadValue(key))
    }

    fn board_text(&self, key: &str) -> Option<BoardText> {
        self.get(key).map(|v| BoardText(v.to_vec()))
    }

    fn counts(&self) -> Result<Counts, Corrupt> {
        Ok(Counts {
            pass: self.number("pass")?,
            fail: self.number("fail")?,
            skip: self.number("skip")?,
        })
    }
}

fn message(verb: &str, pairs: &Pairs) -> Result<Message, Corrupt> {
    Ok(match verb {
        "hello" => Message::Hello {
            proto: pairs.number("proto")?,
            fw: pairs.text("fw", is_semver)?,
            target: pairs.text("target", is_target)?,
            mac: Mac::parse(&String::from_utf8_lossy(pairs.req("mac")?))
                .map_err(|_| Corrupt::BadValue("mac"))?,
            image: match pairs.text("image", is_word)?.as_str() {
                "full" => Image::Full,
                "pure" => Image::Pure,
                other => Image::Other(other.to_owned()),
            },
            idf: pairs.board_text("idf"),
            fault: pairs.board_text("fault"),
        },
        "run" => Message::Run {
            flash_sector: parse_sector(pairs.req("flash-sector")?)
                .ok_or(Corrupt::BadValue("flash-sector"))?,
        },
        "begin" => {
            let tests = pairs.req("tests")?;
            let names: Vec<String> = tests
                .split(|&b| b == b',')
                .map(|name| {
                    is_name(name)
                        .then(|| String::from_utf8_lossy(name).into_owned())
                        .ok_or(Corrupt::BadValue("tests"))
                })
                .collect::<Result<_, _>>()?;
            let unique = names
                .iter()
                .enumerate()
                .all(|(i, name)| !names[..i].contains(name));
            if !unique {
                return Err(Corrupt::BadValue("tests"));
            }
            Message::Begin {
                suite: pairs.text("suite", is_name)?,
                tests: names,
            }
        }
        "start" => Message::Start {
            suite: pairs.text("suite", is_name)?,
            name: pairs.text("name", is_name)?,
        },
        "test" => {
            let state = match pairs.req("state")? {
                b"pass" => State::Pass,
                b"fail" => State::Fail,
                b"skip" => State::Skip,
                _ => return Err(Corrupt::BadValue("state")),
            };
            let msg = pairs.board_text("msg");
            if state != State::Pass && msg.is_none() {
                return Err(Corrupt::MissingKey("msg"));
            }
            Message::Test {
                suite: pairs.text("suite", is_name)?,
                name: pairs.text("name", is_name)?,
                state,
                ms: pairs.number("ms")?,
                read: pairs.board_text("read"),
                msg,
            }
        }
        "end" => Message::End {
            suite: pairs.text("suite", is_name)?,
            counts: pairs.counts()?,
        },
        "done" => Message::Done {
            counts: pairs.counts()?,
        },
        "abort" => Message::Abort {
            msg: BoardText(pairs.req("msg")?.to_vec()),
        },
        other => Message::Unknown {
            verb: other.to_owned(),
        },
    })
}

/// `key = %x61-7A *23(%x61-7A / DIGIT / "-" / ".")`
fn is_key(key: &[u8]) -> bool {
    matches!(key.first(), Some(b) if b.is_ascii_lowercase())
        && key.len() <= 24
        && key
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
}

/// `value = 1*(vchar / pct)`, decoded. `%` must be followed by two uppercase hex digits.
fn decode_value(raw: &[u8]) -> Result<Vec<u8>, Corrupt> {
    if raw.is_empty() {
        return Err(Corrupt::Grammar("empty value"));
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let byte = raw[i];
        if byte == b'%' {
            let hex = raw.get(i + 1..i + 3).ok_or(Corrupt::Grammar("short %HH"))?;
            let value = parse_hex_upper(hex).ok_or(Corrupt::Grammar("bad %HH"))?;
            out.push(u8::try_from(value).map_err(|_| Corrupt::Grammar("bad %HH"))?);
            i += 3;
        } else if (0x21..=0x7E).contains(&byte) {
            out.push(byte);
            i += 1;
        } else {
            return Err(Corrupt::Grammar("byte outside 0x21-0x7E in a value"));
        }
    }
    Ok(out)
}

/// Uppercase hex digits (`0-9A-F`) as a number; `None` for anything else or more than 8.
fn parse_hex_upper(text: &[u8]) -> Option<u32> {
    if text.is_empty() || text.len() > 8 {
        return None;
    }
    text.iter().try_fold(0u32, |acc, &b| {
        let digit = match b {
            b'0'..=b'9' => b - b'0',
            b'A'..=b'F' => b - b'A' + 10,
            _ => return None,
        };
        Some(acc << 4 | u32::from(digit))
    })
}

/// `none` → `Some(None)`; `0x` + 8 uppercase hex aligned to 4096 → `Some(Some(addr))`.
fn parse_sector(value: &[u8]) -> Option<Option<u32>> {
    if value == b"none" {
        return Some(None);
    }
    let hex = value.strip_prefix(b"0x")?;
    let addr = parse_hex_upper(hex).filter(|_| hex.len() == 8)?;
    (addr % 4096 == 0).then_some(Some(addr))
}

/// Suite and test names: `^[a-z][a-z0-9]*(-[a-z0-9]+)*$` (`report-json.md` §3.3).
fn is_name(name: &[u8]) -> bool {
    matches!(name.first(), Some(b) if b.is_ascii_lowercase())
        && name.last() != Some(&b'-')
        && !name.windows(2).any(|w| w == b"--")
        && name
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// ESP-IDF target: `^[a-z0-9]+$`.
fn is_target(value: &[u8]) -> bool {
    !value.is_empty()
        && value
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// A lowercase word with hyphens (`image=` values).
fn is_word(value: &[u8]) -> bool {
    !value.is_empty()
        && value
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// SemVer without `v`: `MAJOR.MINOR.PATCH`, then optional `-pre` and `+build` made of
/// `[0-9A-Za-z.-]`.
fn is_semver(value: &[u8]) -> bool {
    let core_end = value
        .iter()
        .position(|&b| b == b'-' || b == b'+')
        .unwrap_or(value.len());
    let core = &value[..core_end];
    let parts: Vec<&[u8]> = core.split(|&b| b == b'.').collect();
    let core_ok = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.iter().all(u8::is_ascii_digit));
    let tail = &value[core_end..];
    core_ok
        && tail
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'+')
        && tail.len() != 1
}

// ---------------------------------------------------------------------------------------------
// Encoding (host → board, and test vectors)
// ---------------------------------------------------------------------------------------------

/// Builds a record (no line terminator): prefix, verb, `key=value` pairs with values escaped
/// (`%HH` for every byte outside `0x21`–`0x7E` and for `%`), then ` *` and the CRC.
///
/// The caller passes a grammar-valid verb and keys (they are host constants); values may be any
/// bytes, but must not be empty.
pub fn encode(verb: &str, pairs: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = PREFIX.to_vec();
    out.extend_from_slice(verb.as_bytes());
    for (key, value) in pairs {
        out.push(b' ');
        out.extend_from_slice(key.as_bytes());
        out.push(b'=');
        for &byte in *value {
            if (0x21..=0x7E).contains(&byte) && byte != b'%' {
                out.push(byte);
            } else {
                out.extend_from_slice(format!("%{byte:02X}").as_bytes());
            }
        }
    }
    let crc = crc16(&out);
    out.extend_from_slice(format!(" *{crc:04X}").as_bytes());
    out
}

/// The host's `run` line, `LF` included: `flash-sector=0x00FFF000` or `flash-sector=none`.
pub fn run_line(flash_sector: Option<u32>) -> Vec<u8> {
    let sector = flash_sector.map_or_else(|| "none".to_owned(), |addr| format!("0x{addr:08X}"));
    let mut line = encode("run", &[("flash-sector", sector.as_bytes())]);
    line.push(b'\n');
    line
}

#[cfg(test)]
mod tests;
