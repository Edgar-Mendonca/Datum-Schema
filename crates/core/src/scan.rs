//! Scanned drawings read (0.13.0). The scan reader (Python, bundled and offline: py/datum_scan)
//! finds a picture's words, straight strokes and circles, in its pixels; this module is the
//! engine's side: it checks what came back (never trusted), places it on the sheet the scan is
//! behind, and keeps the words with the scan, where Tags to Place and the search read them as
//! they read a PDF page's words.

use crate::model::{Project, Underlay, IMAGE};
use serde::{Deserialize, Serialize};

/// The most of each the reader may return.
pub const MAX_WORDS: usize = 20_000;
pub const MAX_SHAPES: usize = 20_000;

/// One word or run of text: its text, its box in pixels [x0, y0, x1, y1] (y down), and how sure
/// the reader is (0 to 1).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Word {
    pub text: String,
    #[serde(rename = "box")]
    pub at: [f64; 4],
    pub conf: f64,
}

/// What the scan reader found in a picture of `w` × `h` pixels.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Read {
    pub w: f64,
    pub h: f64,
    pub words: Vec<Word>,
    /// Straight strokes [x0, y0, x1, y1, width], horizontal or vertical.
    pub lines: Vec<[f64; 5]>,
    /// Circles [cx, cy, r].
    pub circles: Vec<[f64; 3]>,
}

impl Read {
    /// What can be used of it: finite, inside the picture, text cleaned of control characters and
    /// clipped, at most so many of each. A picture of no size reads as nothing.
    pub fn checked(mut self) -> Result<Read, String> {
        if !(self.w.is_finite() && self.h.is_finite() && self.w >= 1.0 && self.h >= 1.0 && self.w <= 1e5 && self.h <= 1e5) {
            return Err("The scan reader gave no picture size.".into());
        }
        let (w, h) = (self.w, self.h);
        let inside = |x: f64, y: f64| x.is_finite() && y.is_finite() && (-1.0..=w + 1.0).contains(&x) && (-1.0..=h + 1.0).contains(&y);
        self.words.truncate(MAX_WORDS);
        self.words.retain_mut(|x| {
            x.text = crate::clip(&x.text.chars().map(|c| if c.is_control() || c == ';' { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "), 120);
            x.conf = if x.conf.is_finite() { x.conf.clamp(0.0, 1.0) } else { 0.0 };
            !x.text.is_empty() && inside(x.at[0], x.at[1]) && inside(x.at[2], x.at[3]) && x.at[2] >= x.at[0] && x.at[3] >= x.at[1]
        });
        self.lines.truncate(MAX_SHAPES);
        self.lines.retain(|l| inside(l[0], l[1]) && inside(l[2], l[3]) && l[4].is_finite() && l[4] >= 0.0);
        self.circles.truncate(MAX_SHAPES);
        self.circles.retain(|c| inside(c[0], c[1]) && c[2].is_finite() && c[2] > 0.0 && c[2] < w.max(h));
        Ok(self)
    }
}

/// From the picture's pixels to the scan's own millimetres (as it is drawn behind the sheet).
pub fn own_mm(u: &Underlay, r: &Read) -> impl Fn([f64; 2]) -> [f64; 2] {
    let (sx, sy) = (u.w / r.w, u.h / r.h);
    move |p| [p[0] * sx, p[1] * sy]
}

/// From the picture's pixels to the sheet's millimetres.
pub fn on_sheet(u: &Underlay, r: &Read) -> impl Fn([f64; 2]) -> [f64; 2] {
    let own = own_mm(u, r);
    let (x, y, k) = (u.x, u.y, u.k);
    move |p| {
        let q = own(p);
        [x + q[0] * k, y + q[1] * k]
    }
}

/// The scan behind a sheet, if it is a picture.
pub fn scan_of(p: &Project, sheet: u32) -> Result<&Underlay, String> {
    let s = p.sheet(sheet).ok_or("That sheet no longer exists.")?;
    let u = s.underlay.as_ref().ok_or("This sheet has no scan behind it: put one there first (Sheets › Old Drawing, a PNG or JPEG).")?;
    if u.image_url().is_none() {
        return Err("The drawing behind this sheet is not a scan: its lines and text are read already.".into());
    }
    Ok(u)
}

/// Keeps the words the scan reader found with the scan behind `sheet` (`Op::ScanText`), in place
/// of any it had: Tags to Place and the search then read them. Returns how many.
pub fn set_words(p: &mut Project, sheet: u32, r: Read) -> Result<usize, String> {
    let r = r.checked()?;
    let u = scan_of(p, sheet)?;
    let url = u.image_url().unwrap_or_default().to_string();
    let own = own_mm(u, &r);
    let words: Vec<String> = r
        .words
        .iter()
        .map(|x| {
            // Placed as text is: from its left end on its baseline, its height the box's.
            let a = own([x.at[0], x.at[3]]);
            let b = own([x.at[2], x.at[1]]);
            format!("t {:.2} {:.2} {:.2} {}", a[0], a[1], ((a[1] - b[1]) * 0.8).max(0.5), x.text)
        })
        .collect();
    let draw = format!("{IMAGE}{url}\n{}", words.join("; "));
    if draw.len() > crate::model::MAX_UNDERLAY {
        return Err("The scan and its words are too large to keep together.".into());
    }
    let n = words.len();
    let s = p.sheets.iter_mut().find(|s| s.id == sheet).ok_or("That sheet no longer exists.")?;
    let u = s.underlay.as_mut().ok_or("lost")?;
    u.rev = Underlay::fingerprint(&draw);
    u.draw = std::sync::Arc::new(draw);
    Ok(n)
}

/// A 1400 × 900 px scan of a small P&ID as the scan reader reads it, recorded from
/// py/tests/test_read.py's drawing (bubbles PT 101 and FIC 101, a line number, a vessel tag, two
/// pipes): the engine's tests and the test server use it where no Python runs.
pub fn sample() -> Read {
    let w = |t: &str, b: [f64; 4]| Word { text: t.into(), at: b, conf: 0.99 };
    Read {
        w: 1400.0,
        h: 900.0,
        words: vec![w("PT", [265.0, 219.0, 300.0, 245.0]), w("101", [262.0, 258.0, 330.0, 285.0]), w("FIC", [854.0, 219.0, 905.0, 245.0]), w("101", [863.0, 260.0, 930.0, 287.0]), w("4\"-P-1001-A1A", [150.0, 405.0, 440.0, 432.0]), w("V-201", [997.0, 671.0, 1110.0, 702.0])],
        lines: vec![[100.0, 450.0, 1300.0, 450.0, 3.0], [700.0, 450.0, 700.0, 800.0, 3.0]],
        circles: vec![[300.0, 250.0, 60.0], [900.0, 250.0, 60.0]],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::doc::{Doc, Op};

    pub fn read() -> Read {
        sample()
    }

    /// A sheet with a 1400 × 900 px PNG scan behind it.
    pub fn sheet_with_scan() -> (Doc, u32) {
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
        png.extend_from_slice(&1400u32.to_be_bytes());
        png.extend_from_slice(&900u32.to_be_bytes());
        png.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        use base64::Engine;
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        let mut d = Doc::new(Project::new());
        let sheet = d.p.sheets[0].id;
        let (u, _) = crate::dxfin::underlay(&url, "scan.png", &d.p.sheets[0]).unwrap();
        d.p.sheets[0].underlay = Some(u);
        (d, sheet)
    }

    #[test]
    fn a_scans_words_are_kept_with_it_and_tags_to_place_reads_them() {
        let (mut d, sheet) = sheet_with_scan();
        assert!(crate::convert::to_place(&d.p, sheet).is_empty());
        d.apply(Op::ScanText { sheet, read: read() }).unwrap();
        let u = d.p.sheets[0].underlay.as_ref().unwrap();
        assert!(u.is_image() && u.image_url().unwrap().starts_with("data:image/png;base64,"), "the picture is kept");
        let tags: Vec<String> = crate::convert::to_place(&d.p, sheet).into_iter().map(|t| t.tag).collect();
        for t in ["PT-101", "FIC-101", "V-201"] {
            assert!(tags.contains(&t.to_string()), "{tags:?}");
        }
        // The words sit where the picture shows them: PT's left end at 265 px of 1400 across.
        let at = on_sheet(u, &read());
        let pt = crate::convert::to_place(&d.p, sheet).into_iter().find(|t| t.tag == "PT-101").unwrap();
        let want = at([265.0, 270.0]);
        assert!((pt.x - want[0]).abs() < 6.0 && (pt.y - want[1]).abs() < 6.0, "{pt:?} {want:?}");
        // Read again: the words are replaced, not added; undo takes them away.
        d.apply(Op::ScanText { sheet, read: Read { words: vec![], ..read() } }).unwrap();
        assert!(crate::convert::to_place(&d.p, sheet).is_empty());
        d.undo();
        d.undo();
        assert!(crate::convert::to_place(&d.p, sheet).is_empty());
        // Through a save and open.
        d.apply(Op::ScanText { sheet, read: read() }).unwrap();
        let path = std::env::temp_dir().join(format!("scan-words-{}.dschema", std::process::id()));
        d.save_as(&path).unwrap();
        let (back, _) = Doc::open(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(crate::convert::to_place(&back.p, sheet).len(), crate::convert::to_place(&d.p, sheet).len());
    }

    /// The scan reader's own answer for its test drawing (recorded from py/worker.py; the CI job
    /// `scanreader` reads the same drawing with the real reader) is read whole, and agrees with the
    /// recorded sample the other tests use.
    #[test]
    fn the_readers_answer_is_understood() {
        let r: Read = serde_json::from_str(include_str!("../../../py/tests/recorded/test_drawing.json")).unwrap();
        let c = r.clone().checked().unwrap();
        assert_eq!((c.words.len(), c.circles.len()), (r.words.len(), 2));
        assert!(c.lines.len() >= 2 && c.lines.len() == r.lines.len());
        let texts: Vec<&str> = c.words.iter().map(|w| w.text.as_str()).collect();
        for w in sample().words {
            assert!(texts.contains(&w.text.as_str()), "{texts:?}");
            let got = c.words.iter().find(|x| x.text == w.text && (x.at[0] - w.at[0]).abs() < 20.0).unwrap_or_else(|| panic!("{} at {:?}", w.text, w.at));
            assert!((got.at[1] - w.at[1]).abs() < 20.0);
        }
    }

    #[test]
    fn what_the_reader_sends_is_checked() {
        let (mut d, sheet) = sheet_with_scan();
        let mut bad = read();
        bad.words.push(Word { text: "X-1; t 0 0 9 EVIL\n<script>".into(), at: [10.0, 10.0, 50.0, 30.0], conf: f64::NAN });
        bad.words.push(Word { text: "FAR-1".into(), at: [1e9, 0.0, 1e9, 5.0], conf: 1.0 });
        bad.words.push(Word { text: "   ".into(), at: [1.0, 1.0, 2.0, 2.0], conf: 1.0 });
        bad.lines.push([f64::NAN, 0.0, 1.0, 1.0, 1.0]);
        bad.circles.push([5.0, 5.0, -1.0]);
        let c = bad.clone().checked().unwrap();
        assert_eq!(c.words.len(), read().words.len() + 1);
        assert!(c.words.iter().all(|w| !w.text.contains(';') && !w.text.contains('\n') && (0.0..=1.0).contains(&w.conf)));
        assert_eq!((c.lines.len(), c.circles.len()), (2, 2));
        d.apply(Op::ScanText { sheet, read: bad }).unwrap();
        // The word stays one word: no text smuggled in as another.
        assert!(!crate::convert::to_place(&d.p, sheet).iter().any(|t| t.tag.contains("EVIL")));
        assert!(Read { w: 0.0, ..read() }.checked().is_err());
        assert!(Read { w: f64::INFINITY, ..read() }.checked().is_err());
        // No scan behind the sheet, or not a picture: said, nothing changed.
        let mut e = Doc::new(Project::new());
        let s0 = e.p.sheets[0].id;
        assert!(e.apply(Op::ScanText { sheet: s0, read: read() }).unwrap_err().contains("no scan"));
        assert!(e.apply(Op::ScanText { sheet: 999_999, read: read() }).is_err());
    }
}
