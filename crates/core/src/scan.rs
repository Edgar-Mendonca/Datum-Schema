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

/// One thing found on a scan, for review: a symbol (with its tag) or a line (with its number).
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Found {
    /// Its key for the review's decisions (what, and where on the picture).
    pub key: String,
    /// "symbol" or "line".
    pub what: &'static str,
    /// A symbol's tag, or a line's number (empty: none read).
    pub tag: String,
    pub sym: String,
    pub name: String,
    /// A symbol's place, or a line's two ends, on the sheet in mm.
    pub x: f64,
    pub y: f64,
    pub b: [f64; 2],
    pub kind: crate::model::Kind,
    /// Where on the sheet it was read (mm: x0, y0, x1, y1).
    pub at: [f64; 4],
    pub how: String,
    pub conf: f64,
    /// Why to look at it (empty: nothing to doubt).
    pub doubt: String,
}

/// What a scan would add: proposals to review, onto the project as it is (`base`, its next id).
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Proposal {
    pub base: u32,
    pub found: Vec<Found>,
    pub notes: Vec<String>,
}

/// Below this, a word is doubted.
const SURE: f64 = 0.85;

fn centre(b: [f64; 4]) -> [f64; 2] {
    [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
}

fn sure(conf: f64) -> String {
    if conf < SURE { format!("read with low confidence ({:.0}%)", conf * 100.0) } else { String::new() }
}

/// What the scan behind `sheet`, as the reader read it, would add.
pub fn propose(p: &Project, sheet: u32, r: &Read) -> Result<Proposal, String> {
    let r = r.clone().checked()?;
    let u = scan_of(p, sheet)?;
    let at = on_sheet(u, &r);
    // Millimetres on the sheet per pixel.
    let mm = (u.w / r.w) * u.k;
    let have: std::collections::HashSet<String> = p.objects.iter().map(|o| o.tag.to_uppercase()).filter(|t| !t.is_empty()).collect();
    let mut found: Vec<Found> = vec![];
    let mut notes: Vec<String> = vec![];
    let mut used = vec![false; r.words.len()];
    let (mut known, mut empty, mut untyped) = (0, 0, 0);
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let box_mm = |b: [f64; 4]| { let (a, z) = (at([b[0], b[1]]), at([b[2], b[3]])); [a[0], a[1], z[0], z[1]] };
    // Instrument bubbles: a circle with letters over a number inside (or one tag-like word).
    for c in &r.circles {
        let inside: Vec<usize> = (0..r.words.len()).filter(|&i| !used[i] && { let m = centre(r.words[i].at); (m[0] - c[0]).hypot(m[1] - c[1]) < 0.9 * c[2] }).collect();
        let word = |i: usize| r.words[i].text.trim().to_string();
        let letters = inside.iter().copied().find(|&i| { let t = word(i); (1..=5).contains(&t.len()) && t.chars().all(|ch| ch.is_ascii_alphabetic()) });
        let number = inside.iter().copied().find(|&i| { let t = word(i); t.chars().next().is_some_and(|ch| ch.is_ascii_digit()) && t.len() <= 8 && t.chars().all(|ch| ch.is_ascii_alphanumeric()) });
        let (tag, ws) = match (letters, number) {
            (Some(l), Some(n)) if centre(r.words[n].at)[1] > centre(r.words[l].at)[1] => (format!("{}-{}", word(l).to_uppercase(), word(n)), vec![l, n]),
            _ => match inside.iter().copied().find(|&i| crate::convert::tag_like(&word(i))) {
                Some(i) => (word(i).replace(' ', "-").to_uppercase(), vec![i]),
                None => {
                    empty += 1;
                    continue;
                }
            },
        };
        for &i in &ws {
            used[i] = true;
        }
        if have.contains(&tag) || !seen.insert(tag.clone()) {
            known += 1;
            continue;
        }
        let conf = ws.iter().map(|&i| r.words[i].conf).fold(1.0, f64::min);
        let sym = crate::convert::sym_for(&tag).filter(|k| crate::symbols::get(k).is_some_and(|s| s.cat.instrument() || s.cat == crate::symbols::Cat::Control)).unwrap_or("inst_field");
        let m = at([c[0], c[1]]);
        found.push(Found { key: format!("s|{tag}|{:.0},{:.0}", c[0], c[1]), what: "symbol", tag: tag.clone(), sym: sym.into(), x: m[0], y: m[1], at: box_mm([c[0] - c[2], c[1] - c[2], c[0] + c[2], c[1] + c[2]]), how: format!("a bubble with {} inside", ws.iter().map(|&i| word(i)).collect::<Vec<_>>().join(" over ")), conf, doubt: sure(conf), ..Found::default() });
    }
    // Tags written beside equipment and valves: placed at the text, to move onto the drawing.
    for (i, w) in r.words.iter().enumerate() {
        if used[i] || !crate::convert::tag_like(&w.text) {
            continue;
        }
        let tag = w.text.replace(' ', "-").to_uppercase();
        used[i] = true;
        if have.contains(&tag) || !seen.insert(tag.clone()) {
            known += 1;
            continue;
        }
        let Some(sym) = crate::convert::sym_for(&tag) else {
            untyped += 1;
            continue;
        };
        let m = at(centre(w.at));
        let low = sure(w.conf);
        found.push(Found { key: format!("s|{tag}|{:.0},{:.0}", w.at[0], w.at[1]), what: "symbol", tag: tag.clone(), sym: sym.into(), x: m[0], y: m[1], at: box_mm(w.at), how: format!("the text {} (placed at the text: move it onto what it names)", w.text), conf: w.conf, doubt: if low.is_empty() { "placed at its tag, not at its drawing".into() } else { low }, ..Found::default() });
    }
    // Straight strokes joined across small gaps (a text left out, a dashed signal line).
    let numbers: Vec<&Word> = r.words.iter().filter(|w| crate::convert::number_like(&w.text)).collect();
    let border = 0.015 * r.w.max(r.h);
    let gap = 4.0 / mm.max(1e-9);
    let mut strokes: Vec<[f64; 5]> = r.lines.iter().copied().filter(|l| { let len = (l[2] - l[0]).hypot(l[3] - l[1]); len * mm >= 1.0 && !(l[0].min(l[2]) < border && l[0].max(l[2]) > r.w - border) && !(l[1].min(l[3]) < border && l[1].max(l[3]) > r.h - border) }).collect();
    // A bubble's outline read as strokes (its flat top, bottom and sides): both ends on a rim.
    let on_rim = |l: &[f64; 5]| r.circles.iter().any(|c| [[l[0], l[1]], [l[2], l[3]]].iter().all(|q| { let d = (q[0] - c[0]).hypot(q[1] - c[1]); d > 0.55 * c[2] && d < 1.3 * c[2] }));
    strokes.retain(|l| !on_rim(l));
    let (mut frame, mut short) = (0, 0);
    let mut chains: Vec<([f64; 4], usize, f64)> = vec![];
    for horizontal in [true, false] {
        let along = |l: &[f64; 5]| if horizontal { (l[1], l[0].min(l[2]), l[0].max(l[2])) } else { (l[0], l[1].min(l[3]), l[1].max(l[3])) };
        let mut mine: Vec<[f64; 5]> = strokes.iter().copied().filter(|l| if horizontal { (l[1] - l[3]).abs() <= (l[0] - l[2]).abs() } else { (l[1] - l[3]).abs() > (l[0] - l[2]).abs() }).collect();
        mine.sort_by(|a, b| { let (pa, sa, _) = along(a); let (pb, sb, _) = along(b); pa.total_cmp(&pb).then(sa.total_cmp(&sb)) });
        let mut taken = vec![false; mine.len()];
        for i in 0..mine.len() {
            if taken[i] {
                continue;
            }
            taken[i] = true;
            let (pos, mut lo, mut hi) = along(&mine[i]);
            let (mut pieces, mut piece_len) = (1, hi - lo);
            loop {
                let next = (0..mine.len()).filter(|&j| !taken[j]).find(|&j| { let (q, s0, _) = along(&mine[j]); (q - pos).abs() <= mine[i][4].max(mine[j][4]) + 2.0 && s0 >= lo - 1.0 && s0 - hi <= gap });
                let Some(j) = next else { break };
                taken[j] = true;
                let (_, s0, s1) = along(&mine[j]);
                lo = lo.min(s0);
                hi = hi.max(s1);
                pieces += 1;
                piece_len += s1 - s0;
            }
            let ends = if horizontal { [lo, pos, hi, pos] } else { [pos, lo, pos, hi] };
            chains.push((ends, pieces, piece_len / pieces as f64));
        }
    }
    strokes.clear();
    for (e, pieces, mean) in chains {
        let (a, b) = (at([e[0], e[1]]), at([e[2], e[3]]));
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len < 8.0 {
            short += 1;
            continue;
        }
        if (e[0] < border && e[2] > r.w - border) || (e[1] < border && e[3] > r.h - border) {
            frame += 1;
            continue;
        }
        // Dashed: four or more short pieces with gaps between.
        let dashed = pieces >= 4 && mean * mm < 6.0;
        let horizontal = (e[1] - e[3]).abs() < 1e-6;
        let number = numbers.iter().filter(|w| { let c = centre(w.at); let (off, s) = if horizontal { ((c[1] - e[1]).abs(), c[0]) } else { ((c[0] - e[0]).abs(), c[1]) }; let (lo, hi) = if horizontal { (e[0], e[2]) } else { (e[1], e[3]) }; off * mm < 10.0 && s >= lo - 2.0 / mm && s <= hi + 2.0 / mm }).min_by(|x, y| { let d = |w: &Word| { let c = centre(w.at); if horizontal { (c[1] - e[1]).abs() } else { (c[0] - e[0]).abs() } }; d(x).total_cmp(&d(y)) });
        let conf = number.map_or(1.0, |w| w.conf);
        let how = format!("a {} line, {:.0} mm{}{}", if dashed { "dashed" } else { "drawn" }, len, if pieces > 1 { format!(", {pieces} pieces joined") } else { String::new() }, number.map_or(String::new(), |w| format!("; the number {} beside it", w.text)));
        found.push(Found { key: format!("l|{:.0},{:.0},{:.0},{:.0}", e[0], e[1], e[2], e[3]), what: "line", tag: number.map(|w| w.text.clone()).unwrap_or_default(), name: if dashed { "Electrical signal".into() } else { "Process line".into() }, x: a[0], y: a[1], b, kind: if dashed { crate::model::Kind::Electric } else { crate::model::Kind::Major }, at: [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])], how, conf, doubt: sure(conf), ..Found::default() });
    }
    for f in found.iter_mut().filter(|f| f.what == "symbol") {
        f.name = crate::symbols::get(&f.sym).map(|s| s.name.to_string()).unwrap_or_default();
    }
    if known > 0 {
        notes.push(format!("{known} tags read are in the project already and are left out."));
    }
    if empty > 0 {
        notes.push(format!("{empty} circles had no tag read inside: draw them by hand if they are instruments."));
    }
    if untyped > 0 {
        notes.push(format!("{untyped} tag-like words name no symbol and are left out."));
    }
    if frame + short > 0 {
        notes.push(format!("{} strokes are left out: {frame} along the frame, {short} shorter than 8 mm.", frame + short));
    }
    found.sort_by(|a, b| (a.doubt.is_empty(), a.what, &a.tag).cmp(&(b.doubt.is_empty(), b.what, &b.tag)));
    found.truncate(MAX_SHAPES);
    Ok(Proposal { base: p.next, found, notes })
}

/// Adds what the review kept (`Op::ScanApply`): every proposal not left out, with the tag and
/// symbol decided; lines' free ends joined to what they meet; each remembers where on the scan
/// it was found. Refused onto a project changed since the review.
pub fn apply(p: &mut Project, sheet: u32, r: Read, decisions: &crate::convert::Decisions, base: u32, created: &mut Vec<u32>) -> Result<usize, String> {
    if p.next != base {
        return Err("The project changed since this scan was reviewed: read the scan again to review it.".into());
    }
    let prop = propose(p, sheet, &r)?;
    let (name, url) = { let u = scan_of(p, sheet)?; (u.name.clone(), u.image_url().unwrap_or_default().to_string()) };
    let mut evs: Vec<(u32, crate::evidence::Ev)> = vec![];
    let mut n = 0;
    for f in prop.found.iter().filter(|f| !decisions.reject.contains(&f.key)) {
        let tag = decisions.tag.get(&f.key).map(|t| crate::clip(t.trim(), 60)).unwrap_or_else(|| f.tag.clone());
        let ev = |how: &str| crate::evidence::Ev { at: f.at, how: format!("read from the scan: {how}"), tag: if decisions.tag.contains_key(&f.key) { "the review, typed by hand".into() } else if f.tag.is_empty() { String::new() } else { format!("read as {}", f.tag) }, key: f.key.clone(), ..Default::default() };
        if f.what == "symbol" {
            let sym = decisions.sym.get(&f.key).filter(|k| crate::symbols::get(k).is_some()).cloned().unwrap_or_else(|| f.sym.clone());
            let mut made = vec![];
            crate::doc::exec_op(p, crate::doc::Op::AddItem { item: crate::model::Item { sheet, sym, x: f.x, y: f.y, ..Default::default() }, on: None, tag: tag.to_uppercase(), obj: None }, &mut made)?;
            if let Some(&id) = made.first() {
                evs.push((id, ev(&f.how)));
            }
            created.extend(made);
        } else {
            use crate::model::{End, Line};
            let mut made = vec![];
            crate::doc::exec_op(p, crate::doc::Op::AddLine { line: Line { sheet, kind: f.kind, a: End::Free { x: f.x, y: f.y }, b: End::Free { x: f.b[0], y: f.b[1] }, ..Line::default() } }, &mut made)?;
            if let Some(&id) = made.first() {
                let obj = p.lines.iter().find(|l| l.id == id).map_or(0, |l| l.obj);
                if obj != 0 && !tag.is_empty() {
                    crate::doc::exec_op(p, crate::doc::Op::SetData { ids: vec![obj], key: "number".into(), val: Some(crate::model::Val::Text(tag.clone())) }, &mut vec![])?;
                }
                evs.push((id, ev(&f.how)));
            }
            created.extend(made);
        }
        n += 1;
    }
    if n == 0 {
        return Err("Nothing is left to add: every proposal was left out.".into());
    }
    // A line ending on a symbol or another line is joined to it.
    let _ = crate::cleanup::join_ends(p, sheet, 2.5);
    let src = crate::evidence::source(p, &name, "scan", 1, &url);
    crate::evidence::record(p, src, 0, &evs);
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
        // Proposed as the recorded sample is: the three tags and the two pipes, one numbered.
        let (d, sheet) = sheet_with_scan();
        let pr = propose(&d.p, sheet, &r).unwrap();
        let tags: Vec<&str> = pr.found.iter().filter(|f| f.what == "symbol").map(|f| f.tag.as_str()).collect();
        let lines: Vec<&Found> = pr.found.iter().filter(|f| f.what == "line").collect();
        assert!(["PT-101", "FIC-101", "V-201"].iter().all(|t| tags.contains(t)) && tags.len() == 3, "{tags:?}");
        assert_eq!(lines.len(), 2, "{:#?} {:?}", lines, pr.notes);
        assert!(lines.iter().any(|l| l.tag == "4\"-P-1001-A1A"));
    }

    /// 0.13.1: the bubbles become instruments with their tags, the vessel tag a vessel, the two
    /// pipes lines (the one under the line number numbered); left out, retagged and another
    /// symbol as reviewed; one undo; each found remembers where; refused onto a changed project.
    #[test]
    fn a_scan_is_proposed_reviewed_and_added() {
        let (mut d, sheet) = sheet_with_scan();
        let before = d.p.clone();
        let pr = propose(&d.p, sheet, &read()).unwrap();
        assert_eq!(d.p, before, "proposing changes nothing");
        let sym = |t: &str| pr.found.iter().find(|f| f.what == "symbol" && f.tag == t).unwrap_or_else(|| panic!("{t}: {:#?}", pr.found)).clone();
        assert_eq!(sym("PT-101").sym, "inst_field");
        assert!(sym("PT-101").how.contains("bubble") && sym("FIC-101").how.contains("FIC over 101"));
        assert!(sym("V-201").doubt.contains("placed at its tag"));
        let lines: Vec<&Found> = pr.found.iter().filter(|f| f.what == "line").collect();
        assert_eq!(lines.len(), 2, "{:#?}", pr.found);
        let numbered = lines.iter().find(|l| l.tag == "4\"-P-1001-A1A").expect("the line number read beside the pipe");
        assert!((numbered.b[0] - numbered.x).abs() > 100.0, "the long horizontal pipe");
        let keys: std::collections::HashSet<&String> = pr.found.iter().map(|f| &f.key).collect();
        assert_eq!(keys.len(), pr.found.len());
        // Reviewed: the vessel left out, FIC retagged, PT another symbol.
        let mut dec = crate::convert::Decisions::default();
        dec.reject.insert(sym("V-201").key);
        dec.tag.insert(sym("FIC-101").key, "fic-102".into());
        dec.sym.insert(sym("PT-101").key, "inst_panel".into());
        let mut changed = d.p.clone();
        changed.next += 1;
        assert!(crate::doc::Doc::run(&changed, Op::ScanApply { sheet, read: read(), decisions: dec.clone(), base: pr.base }).unwrap_err().contains("changed since"));
        d.apply(Op::ScanApply { sheet, read: read(), decisions: dec, base: pr.base }).unwrap();
        let tags: Vec<String> = d.p.items.iter().map(|i| d.p.tag_of(i).to_string()).collect();
        assert!(tags.contains(&"FIC-102".into()) && tags.contains(&"PT-101".into()) && !tags.iter().any(|t| t == "V-201" || t == "FIC-101"), "{tags:?}");
        assert!(d.p.items.iter().any(|i| i.base_key() == "inst_panel"));
        assert_eq!(d.p.lines.len(), 2);
        let n = crate::graph::Net::new(&d.p);
        assert!(n.numbers.values().any(|x| x == "4\"-P-1001-A1A"), "{:?}", n.numbers);
        // The branch's top end is on the main pipe: joined to it.
        assert!(d.p.lines.iter().any(|l| matches!(l.a, crate::model::End::Line { .. }) || matches!(l.b, crate::model::End::Line { .. })), "{:?}", d.p.lines);
        assert!(d.p.items.iter().all(|i| d.p.evidence.get(&i.id).is_some_and(|e| e.how.starts_with("read from the scan"))));
        assert!(d.p.lines.iter().all(|l| d.p.evidence.contains_key(&l.id)) && d.p.sources.iter().any(|s| s.kind == "scan"));
        d.undo();
        assert_eq!(d.p, before, "one undo step");
        // Everything left out: nothing to add.
        let all = crate::convert::Decisions { reject: pr.found.iter().map(|f| f.key.clone()).collect(), ..Default::default() };
        assert!(d.apply(Op::ScanApply { sheet, read: read(), decisions: all, base: pr.base }).is_err());
        // A tag the project has is not proposed again.
        d.apply(Op::ScanApply { sheet, read: read(), decisions: Default::default(), base: d.p.next }).unwrap();
        let again = propose(&d.p, sheet, &read()).unwrap();
        assert!(!again.found.iter().any(|f| f.what == "symbol") && again.notes.iter().any(|n| n.contains("in the project already")), "{:#?}", again);
    }

    /// A dashed line read in pieces is one electrical signal line; the frame and short marks are
    /// left out; a doubtful word is doubted.
    #[test]
    fn dashes_frames_and_doubts() {
        let (d, sheet) = sheet_with_scan();
        let mut r = Read { w: 1400.0, h: 900.0, ..Read::default() };
        for k in 0..8 {
            let x = 200.0 + k as f64 * 30.0;
            r.lines.push([x, 600.0, x + 18.0, 600.0, 2.0]);
        }
        r.lines.push([2.0, 3.0, 1398.0, 3.0, 2.0]);
        r.lines.push([500.0, 100.0, 505.0, 100.0, 2.0]);
        r.words.push(Word { text: "LT-7".into(), at: [800.0, 300.0, 860.0, 320.0], conf: 0.5 });
        let pr = propose(&d.p, sheet, &r).unwrap();
        let lines: Vec<&Found> = pr.found.iter().filter(|f| f.what == "line").collect();
        assert_eq!(lines.len(), 1, "{:#?}", pr.found);
        assert!(lines[0].kind == crate::model::Kind::Electric && lines[0].how.contains("8 pieces"), "{:?}", lines[0]);
        assert!(pr.notes.iter().any(|n| n.contains("along the frame")));
        let lt = pr.found.iter().find(|f| f.tag == "LT-7").unwrap();
        assert!(lt.doubt.contains("low confidence (50%)") && pr.found[0].tag == "LT-7", "doubts first");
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
