//! Real console captures of the RAM test image (spec `docs/context/spec/result-protocol.md`)
//! pass the host's parser: the firmware's emitter (`firmware/components/dkt_report`) and the
//! host's `probe::protocol` agree on the bytes the board really sends, boot log included.
//!
//! The captures come from the bench tool, on the ESP32-C6 v0.2 of `docs/context/hardware.md`:
//!
//! ```powershell
//! cargo run --manifest-path host/Cargo.toml --example load_ram -- <PORT> --run none `
//!     --capture host/tests/fixtures/protocol/esp32c6-bridge-run.bin
//! ```
//!
//! Rebuilding the image changes nothing here but the boot log's timestamps; a change of the
//! firmware's version (`host/Cargo.toml`) needs new captures, since `hello fw=` must match it.

use std::fs;
use std::path::Path;

use esp32_devkit_tester::probe::protocol::{Image, Item, LineFramer, Message};
use esp32_devkit_tester::transport::Mac;

/// The bench ESP32-C6's factory MAC, as its ROM reports it.
const C6_MAC: Mac = Mac([0xe8, 0xf6, 0x0a, 0xf7, 0xff, 0xd4]);

/// Every item of one capture, in order.
fn items(name: &str) -> Vec<Item> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/protocol")
        .join(name);
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut items = Vec::new();
    let mut framer = LineFramer::new();
    framer.push(&bytes, &mut |line| items.push(line.classify()));
    items
}

fn records(items: &[Item]) -> Vec<&Message> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Record { msg, .. } => Some(msg),
            _ => None,
        })
        .collect()
}

/// Nothing corrupt, no reset, and every `hello` is the bench C6 running this host's version.
fn check_session(name: &str) -> Vec<Message> {
    let items = items(name);
    for item in &items {
        assert!(
            !matches!(
                item,
                Item::Corrupt { .. } | Item::Reset { .. } | Item::TooLong
            ),
            "{name}: {item:?}"
        );
    }
    let records: Vec<Message> = records(&items).into_iter().cloned().collect();
    let hellos = records
        .iter()
        .filter(|msg| matches!(msg, Message::Hello { .. }))
        .count();
    assert!(hellos > 0, "{name}: no hello");
    for msg in &records {
        if let Message::Hello {
            proto,
            fw,
            target,
            mac,
            image,
            fault,
            ..
        } = msg
        {
            assert_eq!(*proto, 1, "{name}");
            assert_eq!(fw, env!("CARGO_PKG_VERSION"), "{name}: hello fw=");
            assert_eq!(target, "esp32c6", "{name}");
            assert_eq!(*mac, C6_MAC, "{name}");
            assert_eq!(*image, Image::Full, "{name}");
            assert!(fault.is_none(), "{name}");
        }
    }
    records
}

#[test]
fn bridge_session_with_run_ends_in_done() {
    let records = check_session("esp32c6-bridge-run.bin");
    assert!(
        matches!(records.as_slice(), [Message::Hello { .. }, Message::Done { counts }]
            if (counts.pass, counts.fail, counts.skip) == (0, 0, 0)),
        "{records:?}"
    );
}

#[test]
fn bridge_session_without_run_times_out_with_abort() {
    let records = check_session("esp32c6-bridge-no-run.bin");
    let (last, hellos) = records.split_last().expect("records");
    // A hello every 500 ms for 10 s (spec §6), then the abort.
    assert_eq!(hellos.len(), 20, "{records:?}");
    assert!(
        hellos
            .iter()
            .all(|msg| matches!(msg, Message::Hello { .. })),
        "{records:?}"
    );
    match last {
        Message::Abort { msg } => assert_eq!(msg.lossy(), "no run from host"),
        other => panic!("last record {other:?}"),
    }
}
