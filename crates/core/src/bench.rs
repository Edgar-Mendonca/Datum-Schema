//! The drawing-reading benchmark (0.11.29): drawings whose answer is known exactly, read back by
//! the converter and scored. Each case is a sheet drawn in Datum Schema (every example sheet, and
//! hard cases made on purpose: crossings, tees, a valve on a line, a signal line across a pipe,
//! tags that differ only by leading zeros or a suffix, line ends that stop short). The sheet is
//! written as DXF, converted into a new project as an old drawing would be, and the result is
//! compared with the sheet it came from:
//! - symbols: the same symbol at the same place (after lining the two up by their tagged symbols);
//! - tags: exactly as written, leading zeros and suffixes counted;
//! - connections: which symbols a line network joins, process and signal lines apart; a joint the
//!   drawing does not have is a false join, one it has and the result lacks is a missed join.
//!
//! The scores are written to docs/BENCHMARK.md (`cargo run -p datum-core --example benchmark`), and
//! a test fails when the file is out of date, so a change that reads drawings worse cannot pass
//! unnoticed. Everything here is our own: no outside drawings or data sets.

use crate::convert::{self, Look};
use crate::doc::{Doc, Op};
use crate::model::{End, Item, Kind, Line, Project};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One case's score.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Score {
    pub case: String,
    /// What it tests, in a few words.
    pub what: String,
    /// Symbols: found at the right place, missed, and extra.
    pub sym_ok: usize,
    pub sym_missed: usize,
    pub sym_extra: usize,
    /// Tagged symbols found, and those whose tag came back exactly.
    pub tags: usize,
    pub tags_ok: usize,
    /// Connections between symbols, process and signal lines apart: right, missed, false.
    pub proc_ok: usize,
    pub proc_missed: usize,
    pub proc_false: usize,
    pub sig_ok: usize,
    pub sig_missed: usize,
    pub sig_false: usize,
    /// The conversion failed (its message).
    pub error: String,
}

impl Score {
    fn ratio(a: usize, b: usize) -> String {
        if b == 0 {
            "—".into()
        } else {
            format!("{:.0} %", 100.0 * a as f64 / b as f64)
        }
    }
}

/// The cases, in order: (name, what it tests, the project, the sheet).
pub fn cases() -> Vec<(String, String, Project, u32)> {
    let mut v = vec![];
    for ex in crate::examples::list() {
        let Some(p) = crate::examples::get(ex.id) else { continue };
        for s in p.sheets.iter().filter(|s| !s.legend) {
            v.push((format!("{} / {}", ex.id, s.number), "Example sheet".to_string(), p.clone(), s.id));
        }
    }
    for (name, what, p) in hard_cases() {
        let s = p.sheets[0].id;
        v.push((name.to_string(), what.to_string(), p, s));
    }
    v
}

/// Converts a sheet's DXF back and scores it against the sheet.
pub fn score(name: &str, what: &str, p: &Project, sheet: u32) -> Score {
    let mut sc = Score { case: name.into(), what: what.into(), ..Score::default() };
    let Some(s) = p.sheet(sheet) else {
        sc.error = "no such sheet".into();
        return sc;
    };
    // A case may be drawn otherwise than its answer (a pipe drawn on under a valve).
    let drawn = drawn_as(name);
    let text = match (loose(name), &drawn) {
        (Some(t), _) => t,
        (None, Some(d)) => crate::dxf::write(d, &d.sheets[0]),
        (None, None) => crate::dxf::write(p, s),
    };
    let mut q = Project::new();
    let r = convert::scan(&text).and_then(|scan| convert::convert_as(&mut q, &text, "benchmark.dxf", &convert::suggested(&scan), None, Look::Drawing, &mut vec![]));
    let r = match r {
        Ok(r) => r,
        Err(e) => {
            sc.error = e;
            return sc;
        }
    };
    let truth: Vec<&Item> = p.items.iter().filter(|i| i.sheet == sheet && !i.virt).collect();
    let got: Vec<&Item> = q.items.iter().filter(|i| r.sheets.contains(&i.sheet)).collect();
    let pairs = match_items(p, &truth, &q, &got);
    sc.sym_ok = pairs.len();
    sc.sym_missed = truth.len() - pairs.len();
    sc.sym_extra = got.len() - pairs.len();
    for (t, g) in &pairs {
        let (tt, gt) = (p.tag_of(p.item(*t).unwrap()), q.tag_of(q.item(*g).unwrap()));
        if !tt.trim().is_empty() {
            sc.tags += 1;
            sc.tags_ok += (tt == gt) as usize;
        }
    }
    // Connections, in the truth's item ids (a converted item with no partner keeps its own id,
    // offset so it cannot collide).
    let back: HashMap<u32, u32> = pairs.iter().map(|(t, g)| (*g, *t)).collect();
    let map = |id: u32| back.get(&id).copied().unwrap_or(id + 1_000_000_000);
    let sheets_q: BTreeSet<u32> = r.sheets.iter().copied().collect();
    for process in [true, false] {
        let want = joins(p, |l| l.sheet == sheet && l.kind.process() == process, |i| i);
        let have = joins(&q, |l| sheets_q.contains(&l.sheet) && l.kind.process() == process, map);
        let ok = want.intersection(&have).count();
        let (missed, false_) = (want.len() - ok, have.len() - ok);
        if process {
            (sc.proc_ok, sc.proc_missed, sc.proc_false) = (ok, missed, false_);
        } else {
            (sc.sig_ok, sc.sig_missed, sc.sig_false) = (ok, missed, false_);
        }
    }
    sc
}

/// The joins a case gets wrong, by tag (to look into one): (missed, false).
pub fn wrong_joins(p: &Project, sheet: u32) -> (Vec<String>, Vec<String>) {
    let Some(s) = p.sheet(sheet) else { return (vec![], vec![]) };
    let text = crate::dxf::write(p, s);
    let mut q = Project::new();
    let Ok(r) = convert::scan(&text).and_then(|scan| convert::convert_as(&mut q, &text, "benchmark.dxf", &convert::suggested(&scan), None, Look::Drawing, &mut vec![])) else { return (vec![], vec![]) };
    let truth: Vec<&Item> = p.items.iter().filter(|i| i.sheet == sheet && !i.virt).collect();
    let got: Vec<&Item> = q.items.iter().filter(|i| r.sheets.contains(&i.sheet)).collect();
    let pairs = match_items(p, &truth, &q, &got);
    let back: HashMap<u32, u32> = pairs.iter().map(|(t, g)| (*g, *t)).collect();
    let map = |id: u32| back.get(&id).copied().unwrap_or(id + 1_000_000_000);
    let sheets_q: BTreeSet<u32> = r.sheets.iter().copied().collect();
    let name = |id: u32| -> String {
        if id >= 1_000_000_000 {
            return q.item(id - 1_000_000_000).map_or("?".into(), |i| format!("(extra {} {})", i.sym, q.tag_of(i)));
        }
        p.item(id).map_or("?".into(), |i| { let t = p.tag_of(i); if t.is_empty() { format!("{}@{:.0},{:.0}", i.sym, i.x, i.y) } else { t.to_string() } })
    };
    let (mut missed, mut false_) = (vec![], vec![]);
    for process in [true, false] {
        let want = joins(p, |l| l.sheet == sheet && l.kind.process() == process, |i| i);
        let have = joins(&q, |l| sheets_q.contains(&l.sheet) && l.kind.process() == process, map);
        let k = if process { "process" } else { "signal" };
        missed.extend(want.difference(&have).map(|(a, b)| format!("{k} {} – {}", name(*a), name(*b))));
        false_.extend(have.difference(&want).map(|(a, b)| format!("{k} {} – {}", name(*a), name(*b))));
    }
    (missed, false_)
}

/// Every case scored.
pub fn run() -> Vec<Score> {
    cases().into_iter().map(|(n, w, p, s)| score(&n, &w, &p, s)).collect()
}

/// The pairs of symbols the lines join: symbols touched by one network of lines (lines joined end
/// to end at a branch), each pair once, with ids mapped by `id`.
fn joins(p: &Project, keep: impl Fn(&Line) -> bool, id: impl Fn(u32) -> u32) -> BTreeSet<(u32, u32)> {
    let lines: Vec<&Line> = p.lines.iter().filter(|l| keep(l)).collect();
    let ids: Vec<u32> = lines.iter().map(|l| l.id).collect();
    let mut root: HashMap<u32, u32> = ids.iter().map(|&l| (l, l)).collect();
    fn find(r: &mut HashMap<u32, u32>, x: u32) -> u32 {
        let mut y = x;
        while r[&y] != y {
            y = r[&y];
        }
        r.insert(x, y);
        y
    }
    for l in &lines {
        for e in [&l.a, &l.b] {
            if let End::Line { line, .. } = e {
                if root.contains_key(line) {
                    let (a, b) = (find(&mut root, l.id), find(&mut root, *line));
                    if a != b {
                        root.insert(a, b);
                    }
                }
            }
        }
    }
    let mut touched: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for l in &lines {
        let r = find(&mut root, l.id);
        for e in [&l.a, &l.b] {
            if let End::Port { item, .. } = e {
                touched.entry(r).or_default().insert(id(*item));
            }
        }
    }
    let mut out = BTreeSet::new();
    for set in touched.values() {
        let v: Vec<u32> = set.iter().copied().collect();
        for i in 0..v.len() {
            for j in i + 1..v.len() {
                out.insert((v[i], v[j]));
            }
        }
    }
    out
}

/// Pairs (truth item, converted item): the same symbol at the same place once the two drawings
/// are lined up (scale and offset from the symbols both have with the same tag; else from their
/// extents). Nearest first, each item once, within 6 mm.
fn match_items(p: &Project, truth: &[&Item], q: &Project, got: &[&Item]) -> Vec<(u32, u32)> {
    let key = |pp: &Project, i: &Item| (i.base_key(), pp.tag_of(i).to_string());
    let tagged: Vec<([f64; 2], [f64; 2])> = truth
        .iter()
        .filter(|t| !p.tag_of(t).trim().is_empty())
        .filter_map(|t| got.iter().find(|g| key(q, g) == key(p, t)).map(|g| ([t.x, t.y], [g.x, g.y])))
        .collect();
    let (s, off) = fit(&tagged).unwrap_or_else(|| {
        let ext = |v: &[[f64; 2]]| -> Option<([f64; 2], f64)> {
            let (x0, x1) = v.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
            let (y0, y1) = v.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
            (!v.is_empty()).then(|| ([(x0 + x1) / 2.0, (y0 + y1) / 2.0], ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt()))
        };
        let a: Vec<[f64; 2]> = truth.iter().map(|i| [i.x, i.y]).collect();
        let b: Vec<[f64; 2]> = got.iter().map(|i| [i.x, i.y]).collect();
        match (ext(&a), ext(&b)) {
            (Some((ca, da)), Some((cb, db))) => {
                let s = if da > 1e-6 && db > 1e-6 { db / da } else { 1.0 };
                (s, [cb[0] - s * ca[0], cb[1] - s * ca[1]])
            }
            _ => (1.0, [0.0, 0.0]),
        }
    });
    let mut cand: Vec<(f64, u32, u32)> = vec![];
    for t in truth {
        let at = [s * t.x + off[0], s * t.y + off[1]];
        for g in got.iter().filter(|g| g.base_key() == t.base_key()) {
            let d = ((g.x - at[0]).powi(2) + (g.y - at[1]).powi(2)).sqrt();
            if d <= 6.0 * s.max(1.0) {
                cand.push((d, t.id, g.id));
            }
        }
    }
    cand.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut used_t, mut used_g) = (BTreeSet::new(), BTreeSet::new());
    let mut out = vec![];
    for (_, t, g) in cand {
        if used_t.contains(&t) || used_g.contains(&g) {
            continue;
        }
        used_t.insert(t);
        used_g.insert(g);
        out.push((t, g));
    }
    out.sort_unstable();
    out
}

/// Scale and offset taking `a` onto `b` (least squares), from two pairs or more.
fn fit(v: &[([f64; 2], [f64; 2])]) -> Option<(f64, [f64; 2])> {
    if v.is_empty() {
        return None;
    }
    let n = v.len() as f64;
    let ma = [v.iter().map(|x| x.0[0]).sum::<f64>() / n, v.iter().map(|x| x.0[1]).sum::<f64>() / n];
    let mb = [v.iter().map(|x| x.1[0]).sum::<f64>() / n, v.iter().map(|x| x.1[1]).sum::<f64>() / n];
    let (mut num, mut den) = (0.0, 0.0);
    for (a, b) in v {
        let (da, db) = ([a[0] - ma[0], a[1] - ma[1]], [b[0] - mb[0], b[1] - mb[1]]);
        num += da[0] * db[0] + da[1] * db[1];
        den += da[0] * da[0] + da[1] * da[1];
    }
    let s = if v.len() >= 2 && den > 1e-9 && num > 0.0 { num / den } else { 1.0 };
    Some((s, [mb[0] - s * ma[0], mb[1] - s * ma[1]]))
}

// ---------------------------------------------------------------- the hard cases

struct B {
    d: Doc,
    s: u32,
}

impl B {
    fn new() -> Self {
        let d = Doc::new(Project::new());
        let s = d.p.sheets[0].id;
        Self { d, s }
    }
    fn item(&mut self, sym: &str, x: f64, y: f64, rot: u8, tag: &str) -> u32 {
        let sheet = self.s;
        self.d.apply(Op::AddItem { item: Item { sheet, sym: sym.into(), x, y, rot, scale: 1.0, ..Item::default() }, on: None, tag: tag.into(), obj: None }).map(|v| v[0]).expect("a hard case's symbol")
    }
    fn line(&mut self, a: End, b: End, kind: Kind) -> u32 {
        let sheet = self.s;
        self.d.apply(Op::AddLine { line: Line { sheet, a, b, kind, ..Line::default() } }).map(|v| v[0]).expect("a hard case's line")
    }
    /// A line whose route is held through the points given.
    fn through(&mut self, a: End, b: End, pts: Vec<[f64; 2]>) -> u32 {
        let sheet = self.s;
        self.d.apply(Op::AddLine { line: Line { sheet, a, b, kind: Kind::Major, pts, ..Line::default() } }).map(|v| v[0]).expect("a hard case's line")
    }
    fn port(item: u32, port: u8) -> End {
        End::Port { item, port }
    }
    fn on(&mut self, sym: &str, line: u32, x: f64, y: f64, tag: &str) {
        let sheet = self.s;
        self.d.apply(Op::AddItem { item: Item { sheet, sym: sym.into(), x, y, scale: 1.0, ..Item::default() }, on: Some(line), tag: tag.into(), obj: None }).expect("a valve on a line");
    }
}

/// Two vessels joined by a horizontal pipe at y = 108 (ports: right lower of A, left lower of B),
/// and two more above and below its middle (x = 150).
fn four(b: &mut B) -> (u32, u32, u32, u32, u32) {
    let a = b.item("vvessel", 40.0, 100.0, 0, "V-101");
    let bb = b.item("vvessel", 260.0, 100.0, 0, "V-102");
    let c = b.item("vvessel", 150.0, 30.0, 0, "V-103");
    let d = b.item("vvessel", 150.0, 190.0, 0, "V-104");
    let ab = b.line(B::port(a, 5), B::port(bb, 3), Kind::Major);
    (a, bb, c, d, ab)
}

/// How a hard case is drawn when it is not drawn as its answer: valves placed over a pipe drawn
/// on under them, not joined to it (as many CAD drawings are).
pub fn drawn_as(name: &str) -> Option<Project> {
    let mut b = B::new();
    match name {
        // The pipe's route fixed through the valves (the router would go round them).
        "valve over a pipe" => {
            let a = b.item("vvessel", 40.0, 100.0, 0, "V-101");
            let bb = b.item("vvessel", 260.0, 100.0, 0, "V-102");
            b.item("vvessel", 150.0, 30.0, 0, "V-103");
            b.item("vvessel", 150.0, 190.0, 0, "V-104");
            b.item("gate", 150.0, 108.0, 0, "HV-0101");
            b.through(B::port(a, 5), B::port(bb, 3), vec![[150.0, 108.0]]);
        }
        "valves over a riser" => {
            b.item("vvessel", 40.0, 100.0, 0, "V-101");
            b.item("vvessel", 260.0, 100.0, 0, "V-102");
            let c = b.item("vvessel", 150.0, 30.0, 0, "V-103");
            let d = b.item("vvessel", 150.0, 190.0, 0, "V-104");
            let (a, bb) = (b.d.p.items[0].id, b.d.p.items[1].id);
            b.line(B::port(a, 5), B::port(bb, 3), Kind::Major);
            b.item("gate", 150.0, 70.0, 1, "HV-0102");
            b.item("check", 150.0, 150.0, 1, "HV-0103");
            b.through(B::port(c, 1), B::port(d, 0), vec![[150.0, 70.0], [150.0, 150.0]]);
        }
        _ => return None,
    }
    Some(b.d.p)
}

/// A drawing made of plain lines, circles and texts, as old CAD drawings often are: no blocks,
/// equipment a box with its tag beside it (0.13.2). Written in sheet millimetres, y down; the DXF
/// has y up.
struct Raw(Vec<String>);

impl Raw {
    const H: f64 = 297.0;
    fn poly(&mut self, pts: &[[f64; 2]], closed: bool, dashed: bool, width: f64, bulge: bool) {
        let mut e = format!("0\nPOLYLINE\n8\n0\n6\n{}\n66\n1\n70\n{}\n40\n{width}\n41\n{width}\n", if dashed { "DASHED" } else { "CONTINUOUS" }, closed as u8);
        for q in pts {
            e += &format!("0\nVERTEX\n8\n0\n10\n{:.3}\n20\n{:.3}\n", q[0], Self::H - q[1]);
            if bulge {
                e += "42\n1.0\n";
            }
        }
        e += "0\nSEQEND\n8\n0\n";
        self.0.push(e);
    }
    fn line(&mut self, pts: &[[f64; 2]]) {
        self.poly(pts, false, false, 0.0, false);
    }
    fn dashed(&mut self, pts: &[[f64; 2]]) {
        self.poly(pts, false, true, 0.0, false);
    }
    /// A box of equipment, its tag 3 mm above it.
    fn equipment(&mut self, c: [f64; 2], tag: &str) {
        let (x0, y0, x1, y1) = (c[0] - 12.0, c[1] - 8.0, c[0] + 12.0, c[1] + 8.0);
        self.poly(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true, false, 0.0, false);
        self.text([c[0], y0 - 3.0], 3.0, tag);
    }
    fn circle(&mut self, c: [f64; 2], r: f64) {
        self.0.push(format!("0\nCIRCLE\n8\n0\n10\n{}\n20\n{}\n40\n{r}\n", c[0], Self::H - c[1]));
    }
    /// A junction dot: a closed polyline as wide as the dot.
    fn dot(&mut self, c: [f64; 2]) {
        self.poly(&[[c[0] - 0.35, c[1]], [c[0] + 0.35, c[1]]], true, false, 0.7, true);
    }
    fn text(&mut self, at: [f64; 2], h: f64, s: &str) {
        self.0.push(format!("0\nTEXT\n8\n0\n10\n{0}\n20\n{1}\n40\n{h}\n1\n{s}\n72\n1\n11\n{0}\n21\n{1}\n", at[0], Self::H - at[1]));
    }
    fn bubble(&mut self, c: [f64; 2], tag: &str) {
        self.circle(c, 6.0);
        self.text([c[0], c[1] + 0.9], 2.2, tag);
    }
    fn dxf(self) -> String {
        let mut t = String::from("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n2\n0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\nSolid\n72\n65\n73\n0\n40\n0.0\n0\nLTYPE\n2\nDASHED\n70\n0\n3\nDashed\n72\n65\n73\n2\n40\n4.0\n49\n2.0\n49\n-2.0\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
        for e in self.0 {
            t += &e;
        }
        t + "0\nENDSEC\n0\nEOF\n"
    }
}

/// Four boxes of equipment: A and B joined across, C above and D below the middle (x = 150).
const LA: [f64; 2] = [40.0, 100.0];
const LB: [f64; 2] = [260.0, 100.0];
const LC: [f64; 2] = [150.0, 30.0];
const LD: [f64; 2] = [150.0, 170.0];

/// How a loose case is drawn (0.13.2): plain geometry, no blocks.
pub fn loose(name: &str) -> Option<String> {
    let mut r = Raw(vec![]);
    let ab = |r: &mut Raw| r.line(&[[52.0, 100.0], [248.0, 100.0]]);
    match name {
        "loose crossing" | "loose junction" => {
            for (c, t) in [(LA, "A-001"), (LB, "B-001"), (LC, "C-001"), (LD, "D-001")] {
                r.equipment(c, t);
            }
            ab(&mut r);
            r.line(&[[150.0, 38.0], [150.0, 162.0]]);
            if name == "loose junction" {
                r.dot([150.0, 100.0]);
            }
        }
        "loose tee" => {
            for (c, t) in [(LA, "A-001"), (LB, "B-001"), (LC, "C-001")] {
                r.equipment(c, t);
            }
            ab(&mut r);
            r.line(&[[150.0, 38.0], [150.0, 100.0]]);
            r.dot([150.0, 100.0]);
        }
        "loose valve" => {
            r.equipment(LA, "A-001");
            r.equipment(LB, "B-001");
            ab(&mut r);
            // A bow-tie drawn as one closed line over the pipe, its tag above.
            r.poly(&[[145.0, 96.0], [155.0, 104.0], [155.0, 96.0], [145.0, 104.0]], true, false, 0.0, false);
            r.text([150.0, 93.0], 2.2, "XV-0101");
        }
        "loose signal" => {
            r.equipment(LA, "A-001");
            r.equipment(LB, "B-001");
            ab(&mut r);
            r.bubble([110.0, 50.0], "PT-0101");
            r.bubble([190.0, 50.0], "PIC-0101");
            r.dashed(&[[116.0, 50.0], [184.0, 50.0]]);
        }
        "loose tags" => {
            for (k, t) in ["PT-0101", "PT-101", "PT-101A"].iter().enumerate() {
                r.bubble([60.0 + 60.0 * k as f64, 80.0], t);
            }
            r.text([120.0, 40.0], 3.0, "UNIT 210");
        }
        _ => return None,
    }
    Some(r.dxf())
}

/// The answers to the loose cases.
fn loose_cases() -> Vec<(&'static str, &'static str, Project)> {
    let mut v = vec![];
    let boxes = |b: &mut B, c: bool, d: bool| {
        let a = b.item("equip_box", LA[0], LA[1], 0, "A-001");
        let bb = b.item("equip_box", LB[0], LB[1], 0, "B-001");
        let ab = b.line(B::port(a, 1), B::port(bb, 0), Kind::Major);
        let c = c.then(|| b.item("equip_box", LC[0], LC[1], 0, "C-001"));
        let d = d.then(|| b.item("equip_box", LD[0], LD[1], 0, "D-001"));
        (ab, c, d)
    };
    let mut b = B::new();
    if let (_, Some(c), Some(d)) = boxes(&mut b, true, true) {
        b.line(B::port(c, 3), B::port(d, 2), Kind::Major);
    }
    v.push(("loose crossing", "Drawn as plain lines: boxes with tags beside them, two pipes crossing with no dot: not joined", b.d.p));
    let mut b = B::new();
    if let (ab, Some(c), Some(d)) = boxes(&mut b, true, true) {
        b.line(B::port(c, 3), End::Line { line: ab, x: 150.0, y: 100.0 }, Kind::Major);
        b.line(B::port(d, 2), End::Line { line: ab, x: 150.0, y: 100.0 }, Kind::Major);
    }
    v.push(("loose junction", "Drawn as plain lines: two pipes crossing at a junction dot: all joined", b.d.p));
    let mut b = B::new();
    if let (ab, Some(c), _) = boxes(&mut b, true, false) {
        b.line(B::port(c, 3), End::Line { line: ab, x: 150.0, y: 100.0 }, Kind::Major);
    }
    v.push(("loose tee", "Drawn as plain lines: a branch to a pipe's side at a dot: joined", b.d.p));
    let mut b = B::new();
    let (ab, _, _) = boxes(&mut b, false, false);
    b.on("gate", ab, 150.0, 100.0, "XV-0101");
    v.push(("loose valve", "Drawn as plain lines: a bow-tie over a pipe that runs on under it: a valve splitting it", b.d.p));
    let mut b = B::new();
    boxes(&mut b, false, false);
    let pt = b.item("inst_field", 110.0, 50.0, 0, "PT-0101");
    let pic = b.item("inst_field", 190.0, 50.0, 0, "PIC-0101");
    b.line(B::port(pt, 3), B::port(pic, 2), Kind::Electric);
    v.push(("loose signal", "Drawn as plain lines: a dashed line between two bubbles: a signal, not a pipe", b.d.p));
    let mut b = B::new();
    for (k, t) in ["PT-0101", "PT-101", "PT-101A"].iter().enumerate() {
        b.item("inst_field", 60.0 + 60.0 * k as f64, 80.0, 0, t);
    }
    v.push(("loose tags", "Drawn as plain lines: bubbles whose tags differ by a zero or a suffix: kept apart", b.d.p));
    v
}

/// The hard cases: (name, what it tests, the project).
pub fn hard_cases() -> Vec<(&'static str, &'static str, Project)> {
    let mut v = vec![];
    // Two pipes crossing with no junction: not joined.
    let mut b = B::new();
    let (_, _, c, d, _) = four(&mut b);
    b.line(B::port(c, 1), B::port(d, 0), Kind::Major);
    v.push(("crossing", "Two pipes cross, no junction: not joined", b.d.p));
    // A branch from the pipe's side (a tee).
    let mut b = B::new();
    let (_, _, c, _, ab) = four(&mut b);
    b.line(B::port(c, 1), End::Line { line: ab, x: 150.0, y: 108.0 }, Kind::Major);
    v.push(("tee", "A branch from a pipe's side: joined", b.d.p));
    // Two branches meeting the pipe at one point (a crossing with a junction).
    let mut b = B::new();
    let (_, _, c, d, ab) = four(&mut b);
    b.line(B::port(c, 1), End::Line { line: ab, x: 150.0, y: 108.0 }, Kind::Major);
    b.line(B::port(d, 0), End::Line { line: ab, x: 150.0, y: 108.0 }, Kind::Major);
    v.push(("junction", "Four pipes meet at a junction: all joined", b.d.p));
    // A valve on the pipe: two pieces, through the valve's two ports.
    let mut b = B::new();
    let (_, _, _, _, ab) = four(&mut b);
    b.on("gate", ab, 150.0, 108.0, "HV-0101");
    v.push(("valve on a line", "A valve splits the pipe at its two ports", b.d.p));
    // A valve drawn over a pipe that runs on under it: the valve splits the pipe (drawn in
    // `drawn_as`; the answer is the valve on the line).
    let mut b = B::new();
    let (_, _, _, _, ab) = four(&mut b);
    b.on("gate", ab, 150.0, 108.0, "HV-0101");
    v.push(("valve over a pipe", "A valve drawn over a pipe that runs on under it: split", b.d.p));
    // Two valves over a vertical pipe.
    let mut b = B::new();
    let (_, _, c, d, _) = four(&mut b);
    let cd = b.line(B::port(c, 1), B::port(d, 0), Kind::Major);
    b.on("gate", cd, 150.0, 70.0, "HV-0102");
    let lower = b.d.p.lines.iter().filter(|l| l.kind == Kind::Major).map(|l| l.id).max().unwrap_or(cd);
    b.on("check", lower, 150.0, 150.0, "HV-0103");
    v.push(("valves over a riser", "Two valves over a vertical pipe drawn whole: both split it", b.d.p));
    // A signal line crossing a pipe: neither joined to the other.
    let mut b = B::new();
    let (_, _, _, _, _) = four(&mut b);
    let pt = b.item("inst_field", 110.0, 60.0, 0, "PT-0101");
    let pic = b.item("inst_dcs", 110.0, 160.0, 0, "PIC-0101");
    b.line(B::port(pt, 0), B::port(pic, 1), Kind::Electric);
    v.push(("signal across a pipe", "A signal line crosses a pipe: kept apart", b.d.p));
    // Tags that differ only by leading zeros, a unit prefix or a suffix.
    let mut b = B::new();
    for (k, t) in ["210-PT-0101", "210-PT-101", "210-PT-101A", "220-PT-101"].iter().enumerate() {
        b.item("inst_field", 60.0 + 50.0 * k as f64, 80.0, 0, t);
    }
    v.push(("tags", "Tags differing by zeros, unit or suffix kept apart", b.d.p));
    // A line end stopping 1 mm short of a pipe's side: not joined.
    let mut b = B::new();
    let (_, _, c, _, _) = four(&mut b);
    b.line(B::port(c, 1), End::Free { x: 150.0, y: 107.0 }, Kind::Major);
    v.push(("short of a pipe", "A line stops 1 mm short of a pipe: not joined", b.d.p));
    // Two pipe ends 3 mm apart, end to end: not joined.
    let mut b = B::new();
    let a = b.item("vvessel", 40.0, 100.0, 0, "V-101");
    let bb = b.item("vvessel", 260.0, 100.0, 0, "V-102");
    b.line(B::port(a, 5), End::Free { x: 148.5, y: 108.0 }, Kind::Major);
    b.line(End::Free { x: 151.5, y: 108.0 }, B::port(bb, 3), Kind::Major);
    v.push(("gap between ends", "Two pipe ends 3 mm apart: not joined", b.d.p));
    v.extend(loose_cases());
    v
}

/// The scores as the page docs/BENCHMARK.md.
pub fn markdown(scores: &[Score]) -> String {
    let mut s = String::from("# Drawing-reading benchmark\n\n");
    s.push_str("Generated by `cargo run -p datum-core --example benchmark` (crates/core/src/bench.rs); a test fails when this page is out of date.\n\n");
    s.push_str("Each case is a sheet drawn in Datum Schema, so its answer is known exactly. It is written as DXF, converted back as an old drawing would be, and compared with the sheet: symbols at the right place, tags exactly as written, and which symbols the process and signal lines join. A **false join** is a connection the drawing does not have: the most harmful error, since the plant would look right and be wrong. No outside drawings or data sets are used.\n\n");
    s.push_str("| Case | What it tests | Symbols found | Extra symbols | Tags exact | Process joins found | False process joins | Signal joins found | False signal joins |\n|---|---|---|---|---|---|---|---|---|\n");
    let mut t = Score::default();
    for c in scores {
        if !c.error.is_empty() {
            s.push_str(&format!("| {} | {} | not converted: {} | | | | | | |\n", c.case, c.what, c.error));
            continue;
        }
        s.push_str(&format!(
            "| {} | {} | {} of {} | {} | {} of {} | {} of {} | {} | {} of {} | {} |\n",
            c.case, c.what, c.sym_ok, c.sym_ok + c.sym_missed, c.sym_extra, c.tags_ok, c.tags, c.proc_ok, c.proc_ok + c.proc_missed, c.proc_false, c.sig_ok, c.sig_ok + c.sig_missed, c.sig_false
        ));
        t.sym_ok += c.sym_ok;
        t.sym_missed += c.sym_missed;
        t.sym_extra += c.sym_extra;
        t.tags += c.tags;
        t.tags_ok += c.tags_ok;
        t.proc_ok += c.proc_ok;
        t.proc_missed += c.proc_missed;
        t.proc_false += c.proc_false;
        t.sig_ok += c.sig_ok;
        t.sig_missed += c.sig_missed;
        t.sig_false += c.sig_false;
    }
    // What is still wrong, named, so the next releases have their list.
    let wrong: Vec<String> = scores.iter().filter(|c| c.error.is_empty() && (c.proc_false + c.sig_false + c.proc_missed + c.sig_missed + c.sym_missed + c.sym_extra > 0 || c.tags_ok < c.tags)).map(|c| {
        let mut w = vec![];
        if c.proc_false + c.sig_false > 0 { w.push(format!("{} false joins", c.proc_false + c.sig_false)); }
        if c.proc_missed + c.sig_missed > 0 { w.push(format!("{} missed joins", c.proc_missed + c.sig_missed)); }
        if c.sym_missed + c.sym_extra > 0 { w.push(format!("{} symbols missed, {} extra", c.sym_missed, c.sym_extra)); }
        if c.tags_ok < c.tags { w.push(format!("{} tags not exact", c.tags - c.tags_ok)); }
        format!("- **{}**: {}", c.case, w.join(", "))
    }).collect();
    if !wrong.is_empty() {
        s.push_str(&format!("\n## Still wrong\n\n{}\n", wrong.join("\n")));
    }
    s.push_str(&format!(
        "\n## In all\n\n| | Found | Of | Rate | False |\n|---|---|---|---|---|\n| Symbols | {} | {} | {} | {} extra |\n| Tags exact | {} | {} | {} | |\n| Process joins | {} | {} | {} | {} |\n| Signal joins | {} | {} | {} | {} |\n",
        t.sym_ok, t.sym_ok + t.sym_missed, Score::ratio(t.sym_ok, t.sym_ok + t.sym_missed), t.sym_extra,
        t.tags_ok, t.tags, Score::ratio(t.tags_ok, t.tags),
        t.proc_ok, t.proc_ok + t.proc_missed, Score::ratio(t.proc_ok, t.proc_ok + t.proc_missed), t.proc_false,
        t.sig_ok, t.sig_ok + t.sig_missed, Score::ratio(t.sig_ok, t.sig_ok + t.sig_missed), t.sig_false
    ));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// docs/BENCHMARK.md is what the benchmark gives now: a change that reads drawings better or
    /// worse must say so by regenerating it (`cargo run -p datum-core --example benchmark`).
    #[test]
    fn the_benchmark_page_is_current() {
        let now = markdown(&run());
        // A Windows checkout may turn the page's line ends into CR LF: compared without them.
        let page = include_str!("../../../docs/BENCHMARK.md").replace("\r\n", "\n");
        assert!(page == now, "docs/BENCHMARK.md is out of date: run `cargo run -p datum-core --example benchmark`.\n{now}");
    }

    /// What is read right now stays right: crossings stay apart, a tee and a valve on a line
    /// join as drawn, a signal line stays off the pipe it crosses, and tags come back exactly.
    #[test]
    fn what_reads_right_stays_right() {
        for (name, what, p) in hard_cases().into_iter().filter(|c| ["crossing", "tee", "valve on a line", "signal across a pipe", "tags"].contains(&c.0) || c.0.starts_with("loose ")) {
            let s = score(name, what, &p, p.sheets[0].id);
            assert!(s.error.is_empty() && s.sym_missed + s.sym_extra + s.proc_missed + s.proc_false + s.sig_missed + s.sig_false == 0 && s.tags_ok == s.tags, "{s:?}");
        }
    }

    /// 0.13.2: a dash-dot line (a boundary, a centre line) is not a line of the plant, a dashed
    /// one is a signal, and a box with a tag but nothing joined to it is not equipment (a note's box).
    #[test]
    fn line_types_and_lone_boxes() {
        let mut r = Raw(vec![]);
        r.equipment(LA, "A-001");
        r.equipment(LB, "B-001");
        r.line(&[[52.0, 100.0], [248.0, 100.0]]);
        r.0.push("0\nPOLYLINE\n8\n0\n6\nPHANTOM\n66\n1\n70\n0\n0\nVERTEX\n8\n0\n10\n20\n20\n250\n0\nVERTEX\n8\n0\n10\n280\n20\n250\n0\nSEQEND\n8\n0\n".into());
        r.equipment([150.0, 200.0], "N-001");
        let text = r.dxf().replace("0\nENDTAB", "0\nLTYPE\n2\nPHANTOM\n70\n0\n3\nPhantom\n72\n65\n73\n4\n40\n9.0\n49\n6.0\n49\n-1.0\n49\n0.0\n49\n-2.0\n0\nENDTAB");
        let mut q = Project::new();
        let rep = convert::scan(&text).and_then(|scan| convert::convert_as(&mut q, &text, "t.dxf", &convert::suggested(&scan), None, Look::Drawing, &mut vec![])).unwrap();
        assert_eq!(q.lines.len(), 1, "the pipe only, not the boundary: {:?}", q.lines);
        let tags: Vec<&str> = q.items.iter().map(|i| q.tag_of(i)).collect();
        assert!(tags.contains(&"A-001") && tags.contains(&"B-001") && !tags.contains(&"N-001"), "{tags:?} {:?}", rep.notes);
    }

    /// 0.13.2: two bars across a pipe with a bracketed number beside them are a tie-in point of
    /// that number; without one, an orifice plate with no tag (a conversion never makes one up);
    /// a pipe from a box to a package's dash-dot boundary is a pipe.
    #[test]
    fn connections_plates_and_boundaries() {
        let convert = |r: Raw| {
            let text = r.dxf().replace("0\nENDTAB", "0\nLTYPE\n2\nPHANTOM\n70\n0\n3\nPhantom\n72\n65\n73\n4\n40\n9.0\n49\n6.0\n49\n-1.0\n49\n0.0\n49\n-2.0\n0\nENDTAB");
            let mut q = Project::new();
            convert::scan(&text).and_then(|scan| convert::convert_as(&mut q, &text, "t.dxf", &convert::suggested(&scan), None, Look::Drawing, &mut vec![])).unwrap();
            q
        };
        let bars = |r: &mut Raw, x: f64| {
            r.line(&[[x - 0.6, 97.0], [x - 0.6, 103.0]]);
            r.line(&[[x + 0.6, 97.0], [x + 0.6, 103.0]]);
        };
        let mut r = Raw(vec![]);
        r.equipment(LA, "A-001");
        r.equipment(LB, "B-001");
        r.line(&[[52.0, 100.0], [248.0, 100.0]]);
        bars(&mut r, 110.0);
        r.text([110.0, 92.0], 2.2, "(5021B)");
        bars(&mut r, 190.0);
        let q = convert(r);
        let tags: Vec<(String, String)> = q.items.iter().map(|i| (i.base_key(), q.tag_of(i).to_string())).collect();
        assert!(tags.contains(&("tiein".into(), "5021B".into())), "{tags:?}");
        assert!(tags.contains(&("orifice".into(), String::new())), "no tag made up: {tags:?}");
        // A pipe from a box to a package's boundary.
        let mut r = Raw(vec![]);
        r.equipment(LA, "A-001");
        r.line(&[[52.0, 100.0], [200.0, 100.0]]);
        r.0.push("0\nPOLYLINE\n8\n0\n6\nPHANTOM\n66\n1\n70\n1\n0\nVERTEX\n8\n0\n10\n200\n20\n250\n0\nVERTEX\n8\n0\n10\n280\n20\n250\n0\nVERTEX\n8\n0\n10\n280\n20\n140\n0\nVERTEX\n8\n0\n10\n200\n20\n140\n0\nSEQEND\n8\n0\n".into());
        let q = convert(r);
        assert_eq!(q.lines.iter().filter(|l| l.kind.process()).count(), 1, "the pipe into the package: {:?}", q.lines);
    }

    /// 0.11.31: a valve drawn over a pipe with a line number splits it, and both pieces keep the
    /// number (one line through the valve, not two).
    #[test]
    fn a_valve_over_a_numbered_pipe_keeps_the_number_on_both_sides() {
        let mut d = drawn_as("valve over a pipe").unwrap();
        let l = d.lines.iter().find(|l| l.kind == Kind::Major).unwrap().obj;
        d.obj_mut(l).unwrap().data.insert("number".into(), crate::model::Val::Text("3\"-P-1003-A1A".into()));
        let text = crate::dxf::write(&d, &d.sheets[0]);
        let mut q = Project::new();
        let r = convert::scan(&text).and_then(|scan| convert::convert_as(&mut q, &text, "v.dxf", &convert::suggested(&scan), None, Look::Drawing, &mut vec![])).unwrap();
        assert_eq!(r.split, 1);
        let gate = q.items.iter().find(|i| i.base_key() == "gate").unwrap().id;
        let net = crate::graph::Net::new(&q);
        let nums: Vec<String> = q.lines.iter().filter(|l| [&l.a, &l.b].iter().any(|e| e.item().is_some_and(|x| x.0 == gate))).map(|l| net.numbers[&l.id].clone()).collect();
        assert_eq!(nums, vec!["3\"-P-1003-A1A".to_string(); 2], "both sides of the valve");
    }

    /// The scorer itself: a perfect reading scores perfectly, and a false join is counted.
    #[test]
    fn the_scorer_counts_right_and_wrong() {
        let (_, _, p) = hard_cases().into_iter().find(|c| c.0 == "tee").unwrap();
        let s = p.sheets[0].id;
        let truth: Vec<&Item> = p.items.iter().collect();
        assert_eq!(match_items(&p, &truth, &p, &truth).len(), truth.len(), "a sheet matches itself");
        let want = joins(&p, |l| l.sheet == s && l.kind.process(), |i| i);
        assert_eq!(want.len(), 3, "the tee joins three vessels: {want:?}");
        let (_, _, q) = hard_cases().into_iter().find(|c| c.0 == "crossing").unwrap();
        let cross = joins(&q, |l| l.kind.process(), |i| i);
        assert_eq!(cross.len(), 2, "a crossing is two separate joins: {cross:?}");
        // Lining up: a drawing moved and scaled is lined up again.
        let moved: Vec<([f64; 2], [f64; 2])> = vec![([0.0, 0.0], [10.0, 20.0]), ([100.0, 0.0], [210.0, 20.0]), ([0.0, 50.0], [10.0, 120.0])];
        let (k, off) = fit(&moved).unwrap();
        assert!((k - 2.0).abs() < 1e-9 && (off[0] - 10.0).abs() < 1e-9 && (off[1] - 20.0).abs() < 1e-9);
    }
}
