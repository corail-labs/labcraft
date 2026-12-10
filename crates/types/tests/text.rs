//! `types::text` against what it comes from: the test file of UAX #29 that Unicode publishes with the tables, and the
//! file of the font that the canvas installs (`docs/architecture.md`, section 11.1).

use labcraft_types::text;
use sha2::{Digest, Sha256};

/// Every line of `GraphemeBreakTest.txt` (UCD 18.0.0): `÷ 0061 × 0308 ÷ 0062 ÷`, the expected boundaries given by
/// Unicode, not by this code.
#[test]
fn graphemes_are_those_of_the_test_file_of_unicode() {
    const FILE: &str = include_str!("data/GraphemeBreakTest.txt");
    let (major, minor, update) = text::UNICODE_VERSION;
    assert!(FILE.starts_with(&format!("# GraphemeBreakTest-{major}.{minor}.{update}.txt")), "the file is of another version");
    let mut cases = 0;
    let mut failures = Vec::new();
    for line in FILE.lines() {
        let data = line.split('#').next().unwrap_or_default().trim();
        if data.is_empty() {
            continue;
        }
        let mut expected: Vec<String> = Vec::new();
        let mut current = String::new();
        for token in data.split_whitespace() {
            match token {
                "\u{F7}" => {
                    if !current.is_empty() {
                        expected.push(std::mem::take(&mut current));
                    }
                }
                "\u{D7}" => {}
                hex => {
                    let point = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
                    let Some(c) = point else {
                        failures.push(format!("{line}: `{hex}`"));
                        continue;
                    };
                    current.push(c);
                }
            }
        }
        let input: String = expected.concat();
        let got: Vec<&str> = text::graphemes(&input).collect();
        if got != expected {
            failures.push(format!("{line}\n  got {got:?}"));
        }
        cases += 1;
    }
    // The lines that start with `÷`, counted by `grep -c "^÷"`.
    assert_eq!(cases, 853);
    assert!(failures.is_empty(), "{} of {cases} cases fail:\n{}", failures.len(), failures.join("\n"));
}

/// The test file is the one that `cargo xtask unicode` pinned: its SHA-256 is at the top of the tables it wrote.
#[test]
fn the_test_file_of_unicode_is_the_one_the_tables_name() {
    const FILE: &[u8] = include_bytes!("data/GraphemeBreakTest.txt");
    const TABLES: &str = include_str!("../src/text/tables.rs");
    let hex: String = Sha256::digest(FILE).iter().map(|byte| format!("{byte:02x}")).collect();
    assert!(TABLES.contains(&format!("//! - `auxiliary/GraphemeBreakTest.txt`, SHA-256 `{hex}`")), "{hex}");
}

/// The file of the font: its SHA-256, and the metrics read from its tables `head`, `hhea`, `hmtx` and `OS/2`, and the
/// ink of `ƒ` from `cmap`, `loca` and `glyf` (OpenType 1.9), so that another version of Hack is a reviewed change of the
/// drawing.
#[test]
fn the_font_is_hack_with_the_metrics_of_the_notation() {
    const FONT: &[u8] = include_bytes!("../../../assets/fonts/Hack-Regular.ttf");
    let digest = Sha256::digest(FONT);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(hex, text::FONT_SHA256);
    assert!(text::FONT_FILE.ends_with("Hack-Regular.ttf"));

    let font = Font::new(FONT);
    let head = font.table(b"head");
    assert_eq!(font.u16(head + 18), Some(text::UNITS_PER_EM as u16));
    let hhea = font.table(b"hhea");
    assert_eq!(font.u16(hhea + 4), Some(text::ASCENT as u16));
    assert_eq!(font.u16(hhea + 6).map(|descender| -(descender as i16)), Some(text::DESCENT as i16));
    let os2 = font.table(b"OS/2");
    assert_eq!(font.u16(os2 + 88), Some(text::CAP_HEIGHT as u16));
    // Every glyph that advances advances by the same: a monospaced font.
    let metrics = font.u16(hhea + 34).unwrap_or_default();
    let hmtx = font.table(b"hmtx");
    let mut advances: Vec<u16> = (0..usize::from(metrics)).filter_map(|glyph| font.u16(hmtx + 4 * glyph)).collect();
    advances.sort_unstable();
    advances.dedup();
    assert_eq!(advances, [0, text::ADVANCE as u16]);
    // The ink of the glyph of a function terminal: its glyph by the table `cmap`, its box by `loca` and `glyf`, starting
    // at the start of its cell.
    let glyph = font.glyph_of(text::FUNCTION_GLYPH);
    assert_eq!(glyph, Some(714));
    let ink = glyph.and_then(|glyph| font.ink(glyph));
    let expected = (0, -(text::FUNCTION_INK_BELOW as i16), text::FUNCTION_INK_WIDE as i16, text::FUNCTION_INK_ABOVE as i16);
    assert_eq!(ink, Some(expected));
    // The name of the font says its version (table `name`, record 5).
    let version = "Version 3.003".encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    assert!(FONT.windows(version.len()).any(|window| window == version), "Version {}", text::FONT_VERSION);
}

struct Font<'a> {
    bytes: &'a [u8],
}

impl<'a> Font<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Font { bytes }
    }

    fn u16(&self, at: usize) -> Option<u16> {
        Some(u16::from_be_bytes([*self.bytes.get(at)?, *self.bytes.get(at + 1)?]))
    }

    fn u32(&self, at: usize) -> Option<u32> {
        Some(u32::from_be_bytes([*self.bytes.get(at)?, *self.bytes.get(at + 1)?, *self.bytes.get(at + 2)?, *self.bytes.get(at + 3)?]))
    }

    fn i16(&self, at: usize) -> Option<i16> {
        self.u16(at).map(|value| value as i16)
    }

    /// The glyph of `c` by the subtable of format 4 of `cmap` for Unicode BMP (platform 3, encoding 1).
    fn glyph_of(&self, c: char) -> Option<u16> {
        let code = u16::try_from(u32::from(c)).ok()?;
        let cmap = self.table(b"cmap");
        let records = usize::from(self.u16(cmap + 2)?);
        let subtable = (0..records)
            .map(|index| cmap + 4 + 8 * index)
            .find(|&record| self.u16(record) == Some(3) && self.u16(record + 2) == Some(1))
            .and_then(|record| self.u32(record + 4))
            .map(|offset| cmap + offset as usize)?;
        if self.u16(subtable)? != 4 {
            return None;
        }
        let segments = usize::from(self.u16(subtable + 6)? / 2);
        let ends = subtable + 14;
        let starts = ends + 2 * segments + 2;
        let deltas = starts + 2 * segments;
        let ranges = deltas + 2 * segments;
        let segment = (0..segments).find(|&segment| self.u16(ends + 2 * segment).is_some_and(|end| end >= code))?;
        let start = self.u16(starts + 2 * segment)?;
        if start > code {
            return None;
        }
        let delta = self.u16(deltas + 2 * segment)?;
        let range_at = ranges + 2 * segment;
        let range = usize::from(self.u16(range_at)?);
        if range == 0 {
            return Some(code.wrapping_add(delta));
        }
        let glyph = self.u16(range_at + range + 2 * usize::from(code - start))?;
        (glyph != 0).then(|| glyph.wrapping_add(delta))
    }

    /// The box of the ink of a glyph, `(xMin, yMin, xMax, yMax)`, from its header in `glyf`, found by `loca`.
    fn ink(&self, glyph: u16) -> Option<(i16, i16, i16, i16)> {
        let long = self.i16(self.table(b"head") + 50)? == 1;
        let loca = self.table(b"loca");
        let offset = if long { self.u32(loca + 4 * usize::from(glyph))? as usize } else { 2 * usize::from(self.u16(loca + 2 * usize::from(glyph))?) };
        let at = self.table(b"glyf") + offset;
        Some((self.i16(at + 2)?, self.i16(at + 4)?, self.i16(at + 6)?, self.i16(at + 8)?))
    }

    /// The offset of a table, from the table directory.
    fn table(&self, tag: &[u8; 4]) -> usize {
        let tables = usize::from(self.u16(4).unwrap_or_default());
        (0..tables)
            .map(|index| 12 + 16 * index)
            .find(|&record| self.bytes.get(record..record + 4) == Some(tag.as_slice()))
            .and_then(|record| self.u32(record + 8))
            .map_or(usize::MAX / 2, |offset| offset as usize)
    }
}
