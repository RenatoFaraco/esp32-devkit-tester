//! The RAM test images on disk and which one a board gets (ADR-012, PRD v0.2 H1).
//!
//! The firmware is built per target into `<firmware dir>/build-<target>/` (the repository
//! layout, `firmware/build-esp32c3/`), and per silicon family when one chip has two
//! (`build-esp32p4/` for v3.x, `build-esp32p4-rev1/` for v0.x/v1.x). Each build folder holds
//! the ELF and ESP-IDF's `config/sdkconfig.json`, whose `IDF_TARGET` and
//! `ESP_REV_MIN_FULL`/`ESP_REV_MAX_FULL` say what the image was built for — the same values the
//! firmware CI checks. The image is chosen by the revision the ROM reported, never by the
//! folder name alone, and never across silicon families: no image for the revision is an
//! answer (the `load/ram-image` SKIP of the report), not a reason to try another one.
//!
//! Folder and file names are data from the user's disk: they only reach messages through the
//! report's sanitizing edge.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::chips::Chip;
use crate::probe::{RamImage, Revision, RevisionRange};

/// File name of the test image in a build folder (`project(devkit_tester_fw)`).
pub const ELF_NAME: &str = "devkit_tester_fw.elf";

/// ESP-IDF's machine-readable sdkconfig, relative to a build folder.
const SDKCONFIG_JSON: [&str; 2] = ["config", "sdkconfig.json"];

/// One build folder that holds a test image for the target asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The build folder.
    pub dir: PathBuf,
    /// Its name (`"build-esp32p4-rev1"`), for messages.
    pub label: String,
    /// `IDF_TARGET` of the build.
    pub target: String,
    /// Silicon revisions the image runs on.
    pub revisions: RevisionRange,
}

impl Candidate {
    /// Reads the ELF into a [`RamImage`].
    pub fn load(&self) -> io::Result<RamImage> {
        Ok(RamImage {
            target: self.target.clone(),
            revisions: self.revisions,
            label: self.label.clone(),
            elf: fs::read(self.dir.join(ELF_NAME))?,
        })
    }
}

/// Every build folder under `firmware_dir` with an image for `target`: `build-<target>` and
/// `build-<target>-<anything>`, holding the ELF and an sdkconfig whose `IDF_TARGET` is
/// `target`. Sorted by folder name. Folders that do not qualify are left out; only an
/// unreadable `firmware_dir` is an error.
pub fn scan(firmware_dir: &Path, target: &str) -> io::Result<Vec<Candidate>> {
    let exact = format!("build-{target}");
    let family = format!("build-{target}-");
    let mut found = Vec::new();
    for entry in fs::read_dir(firmware_dir)? {
        let Ok(entry) = entry else { continue };
        let Ok(label) = entry.file_name().into_string() else {
            continue;
        };
        if label != exact && !label.starts_with(&family) {
            continue;
        }
        let dir = entry.path();
        if !dir.join(ELF_NAME).is_file() {
            continue;
        }
        let sdkconfig = SDKCONFIG_JSON
            .iter()
            .fold(dir.clone(), |p, part| p.join(part));
        let Ok(text) = fs::read_to_string(&sdkconfig) else {
            continue;
        };
        let Some((built_for, revisions)) = parse_sdkconfig(&text) else {
            continue;
        };
        if built_for == target {
            found.push(Candidate {
                dir,
                label,
                target: built_for,
                revisions,
            });
        }
    }
    found.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(found)
}

/// `IDF_TARGET` and the revision range from the text of `sdkconfig.json`; `None` when a key is
/// missing or has the wrong type.
pub fn parse_sdkconfig(text: &str) -> Option<(String, RevisionRange)> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let target = value.get("IDF_TARGET")?.as_str()?.to_owned();
    let full = |key: &str| -> Option<u32> { u32::try_from(value.get(key)?.as_u64()?).ok() };
    let revisions = RevisionRange {
        min_full: full("ESP_REV_MIN_FULL")?,
        max_full: full("ESP_REV_MAX_FULL")?,
    };
    (revisions.min_full <= revisions.max_full).then_some((target, revisions))
}

/// Bytes of `elf` that a RAM load sends: the sections with contents and an address, the same
/// ones espflash picks (`PROGBITS` or `INIT_ARRAY`, allocated, not empty). `None` when this is
/// not a little-endian ELF32, is cut short, or has nothing to load. Every offset is
/// bounds-checked: the file is data from the user's disk.
pub fn ram_bytes(elf: &[u8]) -> Option<u64> {
    const PROGBITS: u32 = 1;
    const INIT_ARRAY: u32 = 14;
    /// Size of an ELF32 section header.
    const SECTION_HEADER: usize = 40;

    let word = |at: usize| -> Option<u32> {
        let bytes = elf.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    let half = |at: usize| -> Option<u16> {
        let bytes = elf.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes(bytes.try_into().ok()?))
    };
    // Magic, 32-bit class, little endian.
    if !elf.starts_with(b"\x7fELF\x01\x01") {
        return None;
    }
    let table = usize::try_from(word(0x20)?).ok()?;
    let entry_size = usize::from(half(0x2E)?);
    if entry_size < SECTION_HEADER {
        return None;
    }
    let mut total: u64 = 0;
    for index in 0..usize::from(half(0x30)?) {
        let header = table.checked_add(index.checked_mul(entry_size)?)?;
        elf.get(header..header.checked_add(SECTION_HEADER)?)?;
        let field = |at: usize| word(header.checked_add(at)?);
        let (kind, flags, addr) = (field(4)?, field(8)?, field(12)?);
        let (offset, size) = (field(16)?, field(20)?);
        let loaded = matches!(kind, PROGBITS | INIT_ARRAY)
            && flags != 0
            && addr != 0
            && offset != 0
            && size != 0;
        if loaded {
            let start = usize::try_from(offset).ok()?;
            elf.get(start..start.checked_add(usize::try_from(size).ok()?)?)?;
            total = total.checked_add(u64::from(size))?;
        }
    }
    (total > 0).then_some(total)
}

/// Why no image was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    /// No image covers this chip and revision (`load/ram-image` SKIP, ADR-012).
    NoImage {
        /// Marketing name of the chip (`"ESP32-P4"`).
        chip: &'static str,
        /// Revision the ROM reported.
        revision: Revision,
    },
    /// More than one image covers the revision: the firmware folder is not what we built.
    Ambiguous {
        /// The revision.
        revision: Revision,
        /// The folders that cover it.
        labels: Vec<String>,
    },
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageError::NoImage { chip, revision } => {
                write!(f, "no test image for {chip} {revision}")
            }
            ImageError::Ambiguous { revision, labels } => write!(
                f,
                "more than one test image for {revision}: {}",
                labels.join(", ")
            ),
        }
    }
}

impl std::error::Error for ImageError {}

/// The one candidate built for `chip` whose revision range holds `revision`.
pub fn select(
    candidates: &[Candidate],
    chip: Chip,
    revision: Revision,
) -> Result<&Candidate, ImageError> {
    let target = chip.caps().target;
    let fits: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.target == target && c.revisions.contains(revision))
        .collect();
    match fits.as_slice() {
        [one] => Ok(one),
        [] => Err(ImageError::NoImage {
            chip: chip.caps().name,
            revision,
        }),
        many => Err(ImageError::Ambiguous {
            revision,
            labels: many.iter().map(|c| c.label.clone()).collect(),
        }),
    }
}

/// Firmware folders made on the fly, for the tests of whoever loads an image.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A minimal ELF32: 16 bytes of code and 8 of data to load, plus a `.bss` and a debug
    /// section that a RAM load leaves out.
    pub(crate) fn elf() -> Vec<u8> {
        const HEADER: u32 = 52;
        // type, flags, addr, offset, size
        let sections: [[u32; 5]; 5] = [
            [0, 0, 0, 0, 0],
            [1, 6, 0x4080_0000, HEADER, 16],
            [1, 3, 0x4081_0000, HEADER + 16, 8],
            [8, 3, 0x4082_0000, HEADER + 24, 4096],
            [1, 0, 0, HEADER, 24],
        ];
        let mut elf = b"\x7fELF\x01\x01\x01".to_vec();
        elf.resize(0x20, 0);
        elf.extend_from_slice(&(HEADER + 24).to_le_bytes());
        elf.resize(0x2E, 0);
        elf.extend_from_slice(&40u16.to_le_bytes());
        elf.extend_from_slice(&5u16.to_le_bytes());
        elf.resize(52 + 24, 0xA5);
        for [kind, flags, addr, offset, size] in sections {
            for field in [0, kind, flags, addr, offset, size, 0, 0, 0, 0] {
                elf.extend_from_slice(&field.to_le_bytes());
            }
        }
        elf
    }

    /// A folder like `firmware/`, removed when dropped.
    pub(crate) struct FirmwareDir(PathBuf);

    impl FirmwareDir {
        /// An empty folder.
        pub(crate) fn new() -> FirmwareDir {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "dkt-firmware-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            fs::create_dir_all(&dir).unwrap();
            FirmwareDir(dir)
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }

        /// Adds the build folder `label` with [`elf`], built for `target` and these revisions.
        pub(crate) fn with_image(self, label: &str, target: &str, min: u32, max: u32) -> Self {
            self.with_file(label, target, min, max, &elf())
        }

        /// [`with_image`](Self::with_image) with these bytes as the ELF.
        pub(crate) fn with_file(
            self,
            label: &str,
            target: &str,
            min: u32,
            max: u32,
            bytes: &[u8],
        ) -> Self {
            let build = self.0.join(label);
            fs::create_dir_all(build.join("config")).unwrap();
            fs::write(build.join(ELF_NAME), bytes).unwrap();
            let sdkconfig = format!(
                r#"{{"IDF_TARGET": "{target}", "ESP_REV_MIN_FULL": {min}, "ESP_REV_MAX_FULL": {max}}}"#
            );
            fs::write(build.join("config").join("sdkconfig.json"), sdkconfig).unwrap();
            self
        }
    }

    impl Drop for FirmwareDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::fake::{FakeProbe, Step};
    use crate::probe::{Probe, ProbeError};
    use crate::transport::PortDesc;

    fn fixtures() -> PathBuf {
        [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "firmware"]
            .iter()
            .collect()
    }

    fn rev(major: u32, minor: u32) -> Revision {
        Revision { major, minor }
    }

    fn port() -> PortDesc {
        PortDesc {
            name: "fake".to_owned(),
            usb: None,
        }
    }

    /// Connects `probe`, picks the image by the revision it reports and loads it, like the
    /// v0.2 session will (#81). Returns the chosen label or the reason for none.
    fn pick_and_load(probe: &mut FakeProbe, dir: &Path) -> Result<String, String> {
        probe.connect(&port()).map_err(|e| e.to_string())?;
        let chip = probe.chip().map_err(|e| e.to_string())?;
        let revision = probe.revision().map_err(|e| e.to_string())?;
        let candidates = scan(dir, chip.caps().target).map_err(|e| e.to_string())?;
        let chosen = select(&candidates, chip, revision).map_err(|e| e.to_string())?;
        let image = chosen.load().map_err(|e| e.to_string())?;
        probe
            .load_ram(&image, 460_800, &mut |_| {})
            .map_err(|e| e.to_string())?;
        Ok(chosen.label.clone())
    }

    #[test]
    fn ram_bytes_counts_only_what_is_loaded() {
        assert_eq!(ram_bytes(&testing::elf()), Some(24));
    }

    #[test]
    fn ram_bytes_survives_any_damaged_file() {
        let elf = testing::elf();
        // Every cut loses part of the section table, which comes last.
        for len in 0..elf.len() {
            assert_eq!(ram_bytes(&elf[..len]), None, "{len}");
        }
        for at in 0..elf.len() {
            for value in [0x00, 0x7F, 0xFF] {
                let mut bad = elf.clone();
                bad[at] = value;
                let _ = ram_bytes(&bad);
            }
        }
    }

    #[test]
    fn sdkconfig_gives_target_and_revision_range() {
        let text = r#"{"IDF_TARGET": "esp32p4", "ESP_REV_MIN_FULL": 300, "ESP_REV_MAX_FULL": 399}"#;
        let (target, range) = parse_sdkconfig(text).unwrap();
        assert_eq!(target, "esp32p4");
        assert_eq!((range.min_full, range.max_full), (300, 399));
    }

    #[test]
    fn sdkconfig_without_the_keys_is_refused() {
        assert_eq!(parse_sdkconfig(r#"{"IDF_TARGET": "esp32c3"}"#), None);
        assert_eq!(
            parse_sdkconfig(r#"{"IDF_TARGET": 3, "ESP_REV_MIN_FULL": 0, "ESP_REV_MAX_FULL": 1}"#),
            None
        );
        let inverted = r#"{"IDF_TARGET": "x", "ESP_REV_MIN_FULL": 5, "ESP_REV_MAX_FULL": 1}"#;
        assert_eq!(parse_sdkconfig(inverted), None);
        assert_eq!(parse_sdkconfig("not json"), None);
    }

    #[test]
    fn scan_keeps_only_this_target_and_its_families() {
        let p4: Vec<String> = scan(&fixtures(), "esp32p4")
            .unwrap()
            .into_iter()
            .map(|c| c.label)
            .collect();
        // build-esp32p4-noelf has no ELF; build-esp32p4-wrong says IDF_TARGET esp32c3.
        assert_eq!(p4, ["build-esp32p4", "build-esp32p4-rev1"]);
        let c3: Vec<String> = scan(&fixtures(), "esp32")
            .unwrap()
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert!(
            c3.is_empty(),
            "build-esp32c3 is not an esp32 family: {c3:?}"
        );
    }

    #[test]
    fn p4_v3_gets_the_v3_image() {
        let mut probe = FakeProbe::from_fixture("esp32p4").unwrap();
        assert_eq!(
            pick_and_load(&mut probe, &fixtures()).as_deref(),
            Ok("build-esp32p4")
        );
        assert_eq!(probe.loaded(), Some("build-esp32p4"));
    }

    #[test]
    fn p4_v1_gets_the_rev1_image() {
        let mut probe = FakeProbe::from_fixture("esp32p4")
            .unwrap()
            .with_revision(rev(1, 0));
        assert_eq!(
            pick_and_load(&mut probe, &fixtures()).as_deref(),
            Ok("build-esp32p4-rev1")
        );
    }

    #[test]
    fn no_image_for_the_revision_loads_nothing() {
        // The rev1 image starts at v0.1 (CONFIG_ESP_REV_MIN_FULL = 1): a v0.0 has none.
        let mut probe = FakeProbe::from_fixture("esp32p4")
            .unwrap()
            .with_revision(rev(0, 0));
        assert_eq!(
            pick_and_load(&mut probe, &fixtures()),
            Err("no test image for ESP32-P4 v0.0".to_owned())
        );
        assert!(!probe.calls().contains(&Step::LoadRam));
        assert_eq!(probe.loaded(), None);
    }

    #[test]
    fn only_the_v3_image_and_a_v1_board_skips() {
        let only_v3 = scan(&fixtures(), "esp32p4")
            .unwrap()
            .into_iter()
            .filter(|c| c.label == "build-esp32p4")
            .collect::<Vec<_>>();
        let chip = Chip::from_target("esp32p4").unwrap();
        let err = select(&only_v3, chip, rev(1, 0)).unwrap_err();
        assert_eq!(err.to_string(), "no test image for ESP32-P4 v1.0");
    }

    #[test]
    fn two_images_for_one_revision_are_refused() {
        let mut both = scan(&fixtures(), "esp32p4").unwrap();
        both[1].revisions = both[0].revisions;
        let chip = Chip::from_target("esp32p4").unwrap();
        let err = select(&both, chip, rev(3, 2)).unwrap_err();
        assert!(matches!(err, ImageError::Ambiguous { .. }), "{err}");
    }

    #[test]
    fn the_probe_refuses_an_image_of_another_family() {
        // Defense in depth: even if the selection were wrong, load_ram checks again.
        let candidates = scan(&fixtures(), "esp32p4").unwrap();
        let v3 = candidates
            .iter()
            .find(|c| c.label == "build-esp32p4")
            .unwrap();
        let mut probe = FakeProbe::from_fixture("esp32p4")
            .unwrap()
            .with_revision(rev(1, 0));
        probe.connect(&port()).unwrap();
        let image = v3.load().unwrap();
        let refused = probe.load_ram(&image, 115_200, &mut |_| {});
        assert!(
            matches!(refused, Err(ProbeError::Unsupported(_))),
            "{refused:?}"
        );
        assert_eq!(probe.loaded(), None);
    }

    #[test]
    fn missing_firmware_dir_is_an_error() {
        assert!(scan(&fixtures().join("nope"), "esp32p4").is_err());
    }
}
