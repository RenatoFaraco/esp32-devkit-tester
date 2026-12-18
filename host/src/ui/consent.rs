//! The consent screen (PRD v0.2 H3, ADR-003 §2): before any port is opened, what the run will
//! do on the board, and the user's choice of how far it may go.
//!
//! The list of steps is built from what this run would really do: the identification of the
//! bridges nobody was asked about yet (ADR-008 §4: both questions on one screen), the ROM, the
//! RAM load only when a firmware folder is set, and the write of one blank sector only when
//! `flash/blank-sector-write` is in this release's plan. A step that will not happen is never
//! promised, and a key that would change nothing (`r` without a write) is not offered.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use super::report_view::fit;
use super::{UNKNOWN_CHIP, bold, gray, port_label, safe, yellow};
use crate::runner::{Board, OnBoard};
use crate::transport::{Mac, PortDesc};

/// Widest the box is drawn (it sits over the list, inside the 80-column page).
const WIDTH: u16 = 72;

/// What the consent screen asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Consent {
    /// The board to test; `None` when only bridges nobody identified yet are known.
    pub(super) board: Option<Board>,
    /// Bridges never asked about: they are identified first, as part of the same choice.
    pub(super) identify: Vec<PortDesc>,
}

/// A choice made on the consent screen that waits for the identification it included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pending {
    /// The board the user chose, when one was known; else the only board found.
    pub(super) board: Option<Mac>,
    /// What the user allowed.
    pub(super) on_board: OnBoard,
}

/// What the run may do, besides what [`Consent`] says: the folder of the test images and
/// whether this release's plan writes one flash sector.
#[derive(Debug, Clone, Copy)]
pub(super) struct Offer<'a> {
    /// `--firmware-dir` or `DKT_FIRMWARE_DIR`.
    pub(super) firmware_dir: Option<&'a Path>,
    /// `flash/blank-sector-write` is planned.
    pub(super) flash_test: bool,
}

impl Offer<'_> {
    /// The consent a key gives, if that key gives one here.
    pub(super) fn choice(&self, key: char) -> Option<OnBoard> {
        let load = |flash_write| {
            self.firmware_dir.map(|dir| OnBoard::Confirmed {
                firmware_dir: Some(dir.to_owned()),
                flash_write,
            })
        };
        match key {
            '\n' => load(self.flash_test),
            'r' if self.flash_test => load(false),
            'n' => Some(OnBoard::NotConfirmed),
            _ => None,
        }
    }

    /// The keys of the box, in order: `(key, label)`.
    fn keys(&self, identify: bool) -> Vec<(&'static str, &'static str)> {
        let mut keys = Vec::new();
        if self.firmware_dir.is_some() {
            if self.flash_test {
                keys.push(("[Enter]", "all"));
                keys.push(("[r]", "RAM only (no flash write)"));
            } else {
                keys.push(("[Enter]", "ROM + RAM"));
            }
        }
        keys.push(("[n]", "ROM only"));
        if identify {
            keys.push(("[s]", "skip bridges"));
        }
        keys.push(("[Esc]", "back"));
        keys
    }
}

/// `bridge CH343 + native USB`, as the ports of `board` are.
fn ports_text(board: &Board) -> String {
    let ports: Vec<String> = board
        .ports()
        .map(|port| match port_label(port) {
            (_, "native") => "native USB".to_owned(),
            (model, _) => format!("bridge {model}"),
        })
        .collect();
    ports.join(" + ")
}

/// `bridge COM13 (not identified yet)`, `bridges COM13 + COM5 (not identified yet)`.
fn unknown_text(ports: &[PortDesc]) -> String {
    let names: Vec<String> = ports
        .iter()
        .map(|port| safe(&port.name).to_string())
        .collect();
    let noun = if names.len() == 1 {
        "bridge"
    } else {
        "bridges"
    };
    format!("{noun} {} (not identified yet)", names.join(" + "))
}

/// The lines inside the box, for an inner width of `inner` columns.
pub(super) fn consent_lines(consent: &Consent, offer: Offer, inner: usize) -> Vec<Line<'static>> {
    let room = inner.saturating_sub(1);
    let mut lines = Vec::new();
    let title = match &consent.board {
        Some(board) => {
            let chip = board.chip().map_or(UNKNOWN_CHIP, |chip| chip.caps().name);
            vec![
                Span::styled(format!(" {chip}"), bold()),
                Span::raw(format!("  {}", board.mac())),
                Span::styled(fit(&format!("  · {}", ports_text(board)), room), gray()),
            ]
        }
        None => vec![
            Span::styled(format!(" {UNKNOWN_CHIP}"), bold()),
            Span::styled(
                fit(&format!("  · {}", unknown_text(&consent.identify)), room),
                gray(),
            ),
        ],
    };
    lines.push(Line::from(title));
    lines.push(Line::raw(""));

    let mut steps: Vec<String> = Vec::new();
    match consent.identify.len() {
        0 => {}
        1 => steps.push("reset 1 bridge port into the ROM to read its MAC, then back".to_owned()),
        n => steps.push(format!(
            "reset {n} bridge ports into the ROM to read their MACs, then back"
        )),
    }
    steps.push("talk to the ROM bootloader (same as v0.1, read-only)".to_owned());
    let load = offer.firmware_dir.is_some();
    if load && offer.flash_test {
        steps.push("load a test firmware into RAM".to_owned());
        steps.push("write and erase ONE blank 4 KiB flash sector near the end,".to_owned());
    } else if load {
        steps.push("load a test firmware into RAM — nothing is written to flash".to_owned());
    }
    steps.push("reset the board back to its own application".to_owned());

    lines.push(Line::raw(" The tester will:"));
    let mut number = 0;
    for step in steps {
        number += 1;
        lines.push(Line::raw(fit(&format!("   {number}. {step}"), room)));
        if step.ends_with("near the end,") {
            lines.push(Line::raw("      then check it is blank again"));
        }
    }
    if load && offer.flash_test {
        lines.push(Line::raw(fit(
            " If the run is interrupted, the next run restores that sector first.",
            room,
        )));
    }
    lines.push(Line::raw(""));
    lines.push(match offer.firmware_dir {
        Some(dir) => {
            let dir = safe(&dir.display().to_string()).to_string();
            Line::raw(fit(&format!(" Test firmware: {dir}"), room))
        }
        None => Line::styled(
            fit(
                " Test firmware: none (--firmware-dir or DKT_FIRMWARE_DIR): ROM only",
                room,
            ),
            yellow(),
        ),
    });
    lines.push(Line::raw(""));
    lines.push(keys_line(&offer.keys(!consent.identify.is_empty()), inner));
    lines
}

/// The keys, centred: `[Enter]` bold, its label gray, three spaces between them. When they do
/// not fit, the last one (`[Esc]`, which says itself) goes without its label, as in the PRD's
/// mockup.
fn keys_line(keys: &[(&str, &str)], inner: usize) -> Line<'static> {
    let spans_of = |bare_last: bool| {
        let mut spans = Vec::new();
        for (index, (key, label)) in keys.iter().enumerate() {
            if index > 0 {
                spans.push(Span::raw("   "));
            }
            spans.push(Span::styled((*key).to_owned(), bold()));
            if !(bare_last && index + 1 == keys.len()) {
                spans.push(Span::styled(format!(" {label}"), gray()));
            }
        }
        spans
    };
    let width_of =
        |spans: &[Span]| -> usize { spans.iter().map(|span| span.content.chars().count()).sum() };
    let mut spans = spans_of(false);
    if width_of(&spans) > inner.saturating_sub(2) {
        spans = spans_of(true);
    }
    let width = width_of(&spans);
    spans.insert(0, Span::raw(" ".repeat(inner.saturating_sub(width) / 2)));
    Line::from(spans)
}

/// The box, centred over `area` (the list stays visible around it).
pub(super) fn draw_consent(frame: &mut Frame, consent: &Consent, offer: Offer, area: Rect) {
    let width = WIDTH.min(area.width);
    let lines = consent_lines(consent, offer, usize::from(width.saturating_sub(2)));
    let height = u16::try_from(lines.len() + 2)
        .unwrap_or(u16::MAX)
        .min(area.height);
    let popup = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title(" Run tests on the board? ")),
        popup,
    );
}
