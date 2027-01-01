//! Old P&IDs turned into live sheets. A DXF drawing's blocks become Datum Schema's symbols (through
//! a client library that names the block, else by the block's name, else they are left out, the
//! user's review deciding), placed where the blocks were with their turn and mirror; tags come from
//! the blocks' attributes or the nearest tag-like text. The drawing's lines become lines: their
//! kind from their layer, their corners kept as bend points, pieces cut by crossing gaps joined
//! again, ends snapped to the nearest nozzle of a symbol or onto another line, valves drawn over a
//! line split into it, and line numbers read from the text beside them. The old drawing stays behind
//! the new sheet to compare with, and a report says what was converted and what was not.

use crate::doc::{exec_op, Op};
use crate::dxfin::{self, Ent, Tf};
use crate::model::{End, Item, Kind, Line, Project, Sheet, Val, LINE_CLASS};
use crate::symbols;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// One block of the drawing and the symbol it becomes.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct BlockUse {
    pub block: String,
    pub count: usize,
    /// The suggested symbol key ("" to leave it out).
    pub sym: String,
    /// How it was chosen: library, name or none.
    pub how: &'static str,
    /// A tag one of them carries, to recognise the block by.
    pub sample: String,
}

/// What a drawing holds, for the review before converting.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Scan {
    pub blocks: Vec<BlockUse>,
    pub lines: usize,
    pub texts: usize,
    pub warnings: Vec<String>,
    /// A PDF's pages, to choose from (empty for a DXF or DWG).
    pub pages: Vec<crate::pdfin::PageInfo>,
    /// The drawings of a set read together (0.11.24; empty for one drawing).
    pub files: Vec<String>,
}

/// What a conversion did.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Report {
    /// Drawing objects the page came in as (0.11.14).
    #[serde(default)]
    pub drawn: usize,
    /// Pieces of line that were outlines (closed rings), not pipes.
    #[serde(default)]
    pub outlines: usize,
    /// Off-page connectors placed, with the drawing each one's label names (to pair them).
    #[serde(skip)]
    pub offpage: Vec<(u32, String)>,
    /// The first sheet made; `sheets` has them all (one a page of a PDF).
    pub sheet: u32,
    pub sheets: Vec<u32>,
    pub symbols: usize,
    pub tagged: usize,
    pub left_out: Vec<(String, usize)>,
    pub lines: usize,
    pub joined_ends: usize,
    /// Symbols the review said to leave as drawing (0.12.1).
    pub kept: usize,
    /// What each symbol and line made was found from (0.12.0), recorded under its source.
    #[serde(skip)]
    pub found: Vec<(u32, crate::evidence::Ev)>,
    /// Line ends left apart that may be meant to join (0.11.30): a short gap no line crosses, an
    /// end stopping just short of a line. Checked by the engineer (Join Ends joins them).
    pub doubtful: usize,
    pub open_ends: usize,
    pub split: usize,
    pub line_numbers: usize,
    /// Nozzles made where pipes meet equipment drawn as boxes (0.11.23).
    #[serde(default)]
    pub nozzles: usize,
    /// Each drawing of a set converted together (0.11.24).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileReport>,
    /// The drawing number its title block gives (before a free one is chosen for the sheet).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub number_read: String,
    pub notes: Vec<String>,
}

/// Several drawings read for one review (0.11.24): their blocks counted together, their lines and
/// texts added up, each drawing's warnings named.
pub fn scan_many(files: &[(String, String)]) -> Result<Scan, String> {
    let mut all = Scan::default();
    for (name, text) in files {
        let s = scan(text).map_err(|e| format!("{name}: {e}"))?;
        for b in s.blocks {
            match all.blocks.iter_mut().find(|x| x.block == b.block) {
                Some(x) => x.count += b.count,
                None => all.blocks.push(b),
            }
        }
        all.lines += s.lines;
        all.texts += s.texts;
        all.warnings.extend(s.warnings.into_iter().map(|w| format!("{name}: {w}")));
        all.files.push(name.clone());
    }
    all.blocks.sort_by_key(|b| std::cmp::Reverse(b.count));
    Ok(all)
}

/// An orifice plate drawn with a flow element's bubble beside it (0.11.24): the plate is the
/// element, so it takes the bubble's FE tag, and the bubble, the transmitter it feeds, becomes FT
/// of the same number. Left as drawn when that FT is already another symbol's.
fn pair_orifices(p: &mut Project, placed: &[u32], untagged: &[u32], taken: &mut HashSet<String>, notes: &mut Vec<String>) {
    let at = |p: &Project, id: u32| p.item(id).map(|i| ([i.x, i.y], i.sym.clone(), i.obj));
    let plates: Vec<u32> = placed.iter().copied().filter(|id| at(p, *id).is_some_and(|(_, s, o)| s == "orifice" && untagged.contains(id) && p.objects.iter().any(|x| x.id == o))).collect();
    let mut paired = 0;
    let mut used: HashSet<u32> = HashSet::new();
    for plate in plates {
        let Some((c, _, pobj)) = at(p, plate) else { continue };
        let fe = |t: &str| { let u = t.to_uppercase(); u.strip_prefix("FE").filter(|r| r.starts_with(['-', ' ', '_']) || r.starts_with(|ch: char| ch.is_ascii_digit())).map(|r| r.trim_start_matches(['-', ' ', '_']).to_string()) };
        let bubble = placed.iter().copied().filter(|id| !used.contains(id)).filter_map(|id| {
            let (q, sym, obj) = at(p, id)?;
            let is_inst = symbols::get(&sym).is_some_and(|s| s.cat == crate::symbols::Cat::Instrument);
            let tag = p.objects.iter().find(|x| x.id == obj)?.tag.clone();
            let n = fe(&tag)?;
            (is_inst && dist(q, c) < 30.0 && !n.is_empty()).then_some((id, obj, tag, n, dist(q, c)))
        }).min_by(|a, b| a.4.total_cmp(&b.4));
        let Some((id, bobj, fetag, n, _)) = bubble else { continue };
        let ft = format!("FT-{n}");
        if taken.contains(&ft) && !ft.contains("XX") {
            continue;
        }
        used.insert(id);
        taken.insert(ft.clone());
        if let Some(o) = p.objects.iter_mut().find(|x| x.id == bobj) {
            o.tag = ft;
        }
        if let Some(o) = p.objects.iter_mut().find(|x| x.id == pobj) {
            o.tag = fetag;
        }
        paired += 1;
    }
    if paired > 0 {
        notes.push(format!("{paired} orifice plates took the FE tag of the bubble beside them; the bubble became the FT of the same number."));
    }
}

/// What each drawing of a set came to (0.11.24).
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct FileReport {
    pub name: String,
    pub sheets: Vec<u32>,
    pub symbols: usize,
    pub tagged: usize,
    pub lines: usize,
    pub line_numbers: usize,
    pub open_ends: usize,
    pub drawn: usize,
    /// The drawing number its title block gives.
    pub number: String,
    /// Why it could not be converted (the others still are).
    pub error: String,
}

/// Converts several drawings (DXF, DWG as DXF text, PDF: every page) into new sheets in one go:
/// each drawing on its own sheet or sheets, one after another, the progress told per drawing;
/// a drawing that cannot be read is reported and the rest converted. Off-page connectors are then
/// paired across the whole set by the drawing each one names.
pub fn convert_many(p: &mut Project, files: &[(String, String)], map: &BTreeMap<String, String>, look: Look, created: &mut Vec<u32>) -> Result<Report, String> {
    if files.is_empty() {
        return Err("Choose at least one drawing to convert.".into());
    }
    let blank = (p.sheets.len() == 1 && p.items.is_empty() && p.lines.is_empty() && p.notes.is_empty() && p.objects.is_empty()).then(|| p.sheets[0].id).filter(|_| p.sheets[0].underlay.is_none() && p.sheets[0].drawing.is_empty());
    let mut all = Report::default();
    let mut per: Vec<FileReport> = vec![];
    let n = files.len();
    for (k, (name, text)) in files.iter().enumerate() {
        progress(k, n);
        if CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Stopped: nothing was converted.".into());
        }
        // A PDF: every page.
        let pages: Option<Vec<usize>> = dxfin::pdf_bytes(text).and_then(|b| crate::pdfin::page_count(&b).ok()).map(|c| (0..c.min(200)).collect());
        let before = (p.clone(), created.len());
        let r = {
            // Each drawing's own progress (its pages) is not told: the set's is.
            let hold = PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).take();
            let r = convert_as(p, text, name, map, pages.as_deref(), look, created);
            *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = hold;
            r
        };
        match r {
            Ok(r) => {
                per.push(FileReport { name: name.clone(), sheets: r.sheets.clone(), symbols: r.symbols, tagged: r.tagged, lines: r.lines, line_numbers: r.line_numbers, open_ends: r.open_ends, drawn: r.drawn, number: r.number_read.clone(), error: String::new() });
                if all.sheets.is_empty() {
                    all.sheet = r.sheet;
                }
                all.sheets.extend(r.sheets.iter().copied());
                all.symbols += r.symbols;
                all.tagged += r.tagged;
                all.lines += r.lines;
                all.joined_ends += r.joined_ends;
                all.doubtful += r.doubtful;
                all.kept += r.kept;
                all.open_ends += r.open_ends;
                all.split += r.split;
                all.line_numbers += r.line_numbers;
                all.outlines += r.outlines;
                all.drawn += r.drawn;
                all.nozzles += r.nozzles;
                all.offpage.extend(r.offpage);
                for (b, c) in r.left_out {
                    match all.left_out.iter_mut().find(|x| x.0 == b) {
                        Some(x) => x.1 += c,
                        None => all.left_out.push((b, c)),
                    }
                }
            }
            Err(e) => {
                // Nothing of a drawing that failed half way stays.
                *p = before.0;
                created.truncate(before.1);
                per.push(FileReport { name: name.clone(), error: e, ..FileReport::default() });
            }
        }
    }
    progress(n, n);
    if all.sheets.is_empty() {
        return Err(format!("None of the drawings could be converted: {}", per.iter().map(|f| format!("{}: {}", f.name, f.error)).collect::<Vec<_>>().join("; ")));
    }
    // The blank sheet a new project starts with goes when the set has sheets of its own.
    if let Some(id) = blank {
        p.sheets.retain(|s| s.id != id);
    }
    let (paired, unpaired) = pair_offpage(p, &all.offpage);
    // Two drawings with the same number (a train drawn twice, a sheet in two files): said, so one can go.
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for f in per.iter().filter(|f| !f.number.is_empty()) {
        *seen.entry(f.number.to_uppercase()).or_default() += 1;
    }
    let twice: Vec<&String> = seen.iter().filter(|x| *x.1 > 1).map(|x| x.0).collect();
    all.notes.push(format!("{} of {} drawings converted into {} sheets: {} symbols, {} lines, {} line numbers.", per.iter().filter(|f| f.error.is_empty()).count(), n, all.sheets.len(), all.symbols, all.lines, all.line_numbers));
    for f in &per {
        all.notes.push(if f.error.is_empty() { format!("{}: {} sheet{}, {} symbols ({} tagged), {} lines, {} line numbers, {} ends open.", f.name, f.sheets.len(), if f.sheets.len() == 1 { "" } else { "s" }, f.symbols, f.tagged, f.lines, f.line_numbers, f.open_ends) } else { format!("{}: not converted: {}", f.name, f.error) });
    }
    if paired > 0 {
        all.notes.push(format!("{paired} pairs of off-page connectors joined across the drawings, by the drawing each one names."));
    }
    offpage_notes(&mut all.notes, &unpaired);
    if !twice.is_empty() {
        all.notes.push(format!("The same drawing number on more than one sheet: {} (a sheet in two files, or one train drawn as another: delete the one not wanted).", twice.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    }
    all.left_out.sort_by_key(|x| std::cmp::Reverse(x.1));
    all.files = per;
    LAST.with(|l| *l.borrow_mut() = Some(all.clone()));
    Ok(all)
}

/// The symbol a block stands for: a library symbol of that block name, else a suggestion from the
/// block's name (and a description attribute), else none.
fn choose(block: &str, desc: &str) -> (String, &'static str) {
    // A shape recognised from loose lines names its symbol.
    if let Some(k) = block.strip_prefix(crate::recognise::SHAPE) {
        return if symbols::builtin(k).is_some() { (k.to_string(), "shape") } else { (String::new(), "none") };
    }
    if let Some(d) = crate::symlib::registered().iter().filter_map(|s| crate::symlib::definition(s.key)).find(|d| d.block.eq_ignore_ascii_case(block) && !d.like.is_empty()) {
        return (d.like, "library");
    }
    // Our own drawings name blocks SYM_<KEY>.
    if let Some(k) = block.strip_prefix("SYM_").map(|k| k.to_lowercase()).filter(|k| symbols::builtin(k).is_some()) {
        return (k, "name");
    }
    match crate::symlib::suggest(desc, &block.replace(['_', '-', '$'], " ")) {
        Some((k, score)) if score >= 0.5 => (k.to_string(), "name"),
        _ => (String::new(), "none"),
    }
}

fn desc_of(attribs: &[dxfin::Attrib]) -> String {
    attribs.iter().filter(|a| { let t = a.tag.to_uppercase(); t.contains("DESC") || t.contains("TYPE") || t.contains("NAME") }).map(|a| a.value.clone()).collect::<Vec<_>>().join(" ")
}

/// Does a text look like a tag (letters, then a number: P-101A, FIC 101)?
pub(crate) fn tag_like(s: &str) -> bool {
    let t = s.trim();
    // A tag still to be numbered: letters, a dash and X's ("PCV-XXXX", "TX-XXXX-XX").
    if let Some((pre, rest)) = t.split_once('-') {
        if (1..=6).contains(&pre.len()) && pre.chars().all(|c| c.is_ascii_uppercase()) && rest.len() >= 2 && rest.chars().all(|c| c == 'X' || c == '-') && t.len() <= 16 {
            return true;
        }
    }
    // A unit or area number first (0.11.29): "210-PT-0101", "10-FT-001A", "220 P 101": exactly
    // the unit, the letters and the number (a line number has more parts: 80-P-1003-A1A).
    let toks: Vec<&str> = t.split(['-', ' ']).filter(|x| !x.is_empty()).collect();
    if toks.len() == 3 && t.len() <= 20 && toks[0].chars().all(|c| c.is_ascii_digit()) && (1..=4).contains(&toks[0].len()) && (1..=6).contains(&toks[1].len()) && toks[1].chars().all(|c| c.is_ascii_uppercase()) {
        let n = toks[2];
        let digits = n.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits >= 1 && n.len() - digits <= 3 && n[digits..].chars().all(|c| c.is_ascii_uppercase()) {
            return true;
        }
    }
    let (pre, num, suf) = crate::tags::split(t);
    // A short suffix only (P-101A, 301AB): "A1B-CS2" is a piping class, not a tag.
    num.is_some() && !pre.is_empty() && pre.len() <= 6 && pre.chars().all(|c| c.is_ascii_alphabetic()) && t.len() <= 16 && !t.contains('"') && suf.len() <= 3 && suf.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Does a text look like a line number (3"-P-1003-A1A, 80-P-1003-A1A)?
pub(crate) fn number_like(s: &str) -> bool {
    let t = s.trim();
    t.matches('-').count() >= 2 && t.chars().any(|c| c.is_ascii_digit()) && t.chars().any(|c| c.is_ascii_alphabetic()) && t.len() <= 40 && !t.contains(' ')
}

/// A block's tag from its attributes: a TAG attribute, else letters and number joined, else any
/// value that looks like a tag.
fn tag_from(attribs: &[dxfin::Attrib]) -> Option<String> {
    let vals: Vec<(String, String)> = attribs.iter().map(|a| (a.tag.to_uppercase(), a.value.trim().to_string())).filter(|a| !a.1.is_empty()).collect();
    if let Some((_, v)) = vals.iter().find(|(t, v)| ["TAG", "TAGNO", "TAG_NO", "TAGNUMBER", "TAG_NUMBER", "ITEM", "ITEMNO", "EQUIPNO", "EQUIP_NO"].contains(&t.as_str()) && tag_like(v)) {
        return Some(v.clone());
    }
    let letters = vals.iter().find(|(_, v)| (1..=5).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphabetic()));
    let number = vals.iter().find(|(_, v)| v.chars().next().is_some_and(|c| c.is_ascii_digit()) && v.len() <= 8 && v.chars().all(|c| c.is_ascii_alphanumeric()));
    if let (Some(l), Some(n)) = (letters, number) {
        return Some(format!("{}-{}", l.1.to_uppercase(), n.1));
    }
    vals.into_iter().map(|x| x.1).find(|v| tag_like(v))
}

fn kind_of(layer: &str) -> Kind {
    let u = layer.to_uppercase();
    let has = |w: &[&str]| w.iter().any(|x| u.contains(x));
    if has(&["PNEU"]) {
        Kind::Pneumatic
    } else if has(&["CAPIL"]) {
        Kind::Capillary
    } else if has(&["DATA", "SOFT", "FIELDBUS"]) {
        Kind::Data
    } else if has(&["ELEC", "SIG", "INSTR", "CTRL", "CONTROL"]) {
        Kind::Electric
    } else if has(&["UTIL"]) {
        Kind::Utility
    } else if has(&["MINOR", "SECOND"]) {
        Kind::Minor
    } else {
        Kind::Major
    }
}

/// Layers that are not process or signal lines.
fn skip_layer(layer: &str) -> bool {
    let u = layer.to_uppercase();
    ["FRAME", "BORDER", "TITLE", "TEXT", "FILL", "SHAPES", "DIM", "NOTE", "MARK", "BACKGROUND", "REVISION", "HAZOP", "HATCH", "DEFPOINTS", "VIEWPORT", "SYM-"].iter().any(|w| u.contains(w))
}

/// A drawing's legend of lines: under the word LEGEND, each short sample line with the words beside
/// it, as (colour, dashed, words).
fn legend_of(d: &dxfin::Dxf) -> Vec<(u32, bool, String)> {
    let texts: Vec<([f64; 2], f64, &str)> = d.ents.iter().filter_map(|e| match e { Ent::Text { p, h, s, .. } => Some((*p, *h, s.as_str())), _ => None }).collect();
    let Some(head) = texts.iter().find(|t| { let u = t.2.trim().to_uppercase(); u == "LEGEND" || u == "LEGEND:" || u == "LINE LEGEND" }) else { return vec![] };
    let hh = head.1.max(0.1);
    let (x0, y0) = (head.0[0] - 5.0 * hh, head.0[1]);
    let mut out: Vec<(u32, bool, String)> = vec![];
    for (i, e) in d.ents.iter().enumerate() {
        let Ent::Poly { pts, closed: false, .. } = e else { continue };
        if pts.len() != 2 {
            continue;
        }
        let (a, b) = (pts[0], pts[1]);
        let len = (b[0] - a[0]).abs();
        if (a[1] - b[1]).abs() > 0.05 * len || !(2.0 * hh..=40.0 * hh).contains(&len) {
            continue;
        }
        let (lx, rx, y) = (a[0].min(b[0]), a[0].max(b[0]), a[1]);
        if lx < x0 || lx > x0 + 150.0 * hh || y > y0 || y < y0 - 120.0 * hh {
            continue;
        }
        let name = texts.iter().filter(|t| (t.0[1] - y).abs() < 1.5 * t.1.max(0.5) && t.0[0] > rx && t.0[0] - rx < 25.0 * hh).min_by(|p, q| (p.0[0] - rx).total_cmp(&(q.0[0] - rx))).map(|t| t.2.trim().to_string());
        let Some(name) = name.filter(|n| n.chars().any(|c| c.is_alphabetic())) else { continue };
        let st = d.style(i);
        let key = (st.stroke, !st.dash.is_empty());
        if !out.iter().any(|x| (x.0, x.1) == key) {
            out.push((key.0, key.1, name));
        }
    }
    out
}

/// A line's service from its layer's name ("LUBE-OIL", "N2", "FLARE"), when the name says one.
fn layer_service(layer: &str) -> Option<String> {
    let u = layer.to_uppercase().replace(['-', '_'], " ");
    let words: Vec<&str> = u.split_whitespace().collect();
    if words.contains(&"N2") && words.contains(&"IA") {
        return Some("Nitrogen / instrument air".into());
    }
    const BY: [(&str, &str); 13] = [
        ("LUBE", "Lube oil"), ("CONTROL OIL", "Control oil"), ("SEAL", "Seal gas"), ("NITROGEN", "Nitrogen"), ("N2", "Nitrogen"),
        ("IA", "Instrument air"), ("FLARE", "Flare"), ("STEAM", "Steam"), ("CONDENSATE", "Condensate"), ("CW", "Cooling water"),
        ("COOLING", "Cooling water"), ("DRAIN", "Drain"), ("VENT", "Vent"),
    ];
    BY.iter().find(|(w, _)| words.contains(w) || (w.len() > 3 && u.contains(w))).map(|x| x.1.to_string())
}

/// Reads a drawing for the review: its blocks with the symbols suggested, its lines and texts.
pub fn scan(text: &str) -> Result<Scan, String> {
    // A PDF: every page (its symbols counted together), and each page's size, title block and picture.
    let (drawings, pages, mut warnings) = match dxfin::pdf_bytes(text) {
        Some(bytes) => {
            let pages = crate::pdfin::pages(&bytes, true)?;
            let mut ds = vec![];
            let mut warnings = vec![];
            for pg in &pages {
                match crate::pdfin::read(&bytes, pg.n) {
                    Ok((d, w)) => {
                        ds.push(d);
                        warnings.extend(w.into_iter().map(|x| format!("Page {}: {x}", pg.n + 1)));
                    }
                    Err(e) => warnings.push(format!("Page {}: {e}", pg.n + 1)),
                }
            }
            if ds.is_empty() {
                return Err(warnings.first().cloned().unwrap_or_else(|| "That PDF has no pages Datum Schema can read.".into()));
            }
            (ds, pages, warnings)
        }
        None => {
            let (d, w) = dxfin::load(text)?;
            (vec![d], vec![], w)
        }
    };
    let mut by: BTreeMap<String, (usize, String, String)> = BTreeMap::new();
    let (mut lines, mut texts) = (0, 0);
    let mut skipped: BTreeMap<String, usize> = BTreeMap::new();
    for mut d in drawings {
    crate::recognise::recognise(&mut d);
    for (k, e) in d.ents.iter().enumerate() {
        match e {
            Ent::Insert { name, attribs, .. } => {
                let x = by.entry(name.clone()).or_insert((0, desc_of(attribs), String::new()));
                x.0 += 1;
                if x.2.is_empty() {
                    x.2 = tag_from(attribs).unwrap_or_default();
                }
            }
            Ent::Poly { closed: false, .. } if !skip_layer(d.layers.get(k).map_or("", |s| s.as_str())) => lines += 1,
            Ent::Text { .. } => texts += 1,
            _ => {}
        }
    }
    for (k, v) in &d.skipped {
        *skipped.entry(k.clone()).or_default() += v;
    }
    }
    let mut blocks: Vec<BlockUse> = by.into_iter().map(|(block, (count, desc, sample))| { let (sym, how) = choose(&block, &desc); BlockUse { block, count, sym, how, sample } }).collect();
    blocks.sort_by(|a, b| b.count.cmp(&a.count).then(a.block.cmp(&b.block)));
    if blocks.is_empty() {
        warnings.push("No symbols were found: neither blocks nor shapes Datum Schema knows (instrument bubbles, bow-tie valves, pumps). Put it behind a sheet (Sheets › Old Drawing) and trace over it; Tags to Place helps.".into());
    }
    if !skipped.is_empty() {
        warnings.push(format!("Not read: {}.", skipped.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(", ")));
    }
    Ok(Scan { blocks, lines, texts, warnings, pages, files: vec![] })
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The distance from a point to a segment, and the nearest point on it.
fn to_seg(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, [f64; 2]) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-12 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) };
    let q = [a[0] + t * dx, a[1] + t * dy];
    (dist(p, q), q)
}

/// Joins pieces of one line cut by a gap (where a crossing line hops over): two ends close
/// together, each pointing at the other. The ends are kept in a grid of `gap`-sized cells, so each
/// end is compared only with the ends near it (0.11.10: a drawing of a few thousand pieces took
/// minutes when every end was compared with every other, again after each join).
fn join_gaps(chains: &mut Vec<(Vec<[f64; 2]>, Kind)>, gap: f64) -> (usize, usize) {
    let cell = gap.max(1e-3);
    let key = |p: [f64; 2]| ((p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64);
    let unit = |v: [f64; 2]| { let n = v[0].hypot(v[1]).max(1e-9); [v[0] / n, v[1] / n] };
    // Every drawn segment, by the chain it came from (0.11.30): to tell a gap a crossing line
    // passes through (a pipe broken to show it crosses another: joined) from a gap with nothing in
    // it (two lines that stop: not joined), and a junction (ends meeting on another line's side).
    let segs: Vec<(usize, [f64; 2], [f64; 2])> = chains.iter().enumerate().flat_map(|(i, c)| c.0.windows(2).map(move |w| (i, w[0], w[1]))).collect();
    let mut sgrid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, (_, a, b)) in segs.iter().enumerate() {
        let (lo, hi) = (key([a[0].min(b[0]), a[1].min(b[1])]), key([a[0].max(b[0]), a[1].max(b[1])]));
        if (hi.0 as i128 - lo.0 as i128 + 1) * (hi.1 as i128 - lo.1 as i128 + 1) > 20_000 {
            continue;
        }
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                sgrid.entry((x, y)).or_default().push(k);
            }
        }
    }
    let mut owner: Vec<usize> = (0..chains.len()).collect();
    let near = |q: [f64; 2]| -> Vec<usize> {
        let (cx, cy) = key(q);
        let mut v: Vec<usize> = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy))).filter_map(|c| sgrid.get(&c)).flatten().copied().collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]| {
        let o = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        let (d1, d2, d3, d4) = (o(a, b, c), o(a, b, d), o(c, d, a), o(c, d, b));
        d1 * d2 < 0.0 && d3 * d4 < 0.0
    };
    // Each entry: a chain and which end (true: its first point).
    let mut grid: HashMap<(i64, i64), Vec<(usize, bool)>> = HashMap::new();
    for (i, c) in chains.iter().enumerate() {
        grid.entry(key(c.0[0])).or_default().push((i, true));
        grid.entry(key(c.0[c.0.len() - 1])).or_default().push((i, false));
    }
    let mut alive = vec![true; chains.len()];
    let mut joined = 0;
    let mut doubtful: std::collections::BTreeSet<(i64, i64)> = Default::default();
    let mut todo: Vec<usize> = (0..chains.len()).rev().collect();
    while let Some(i) = todo.pop() {
        if !alive[i] {
            continue;
        }
        let mut found: Option<(usize, bool, bool, f64)> = None;
        'ends: for ra in [false, true] {
            let a = &chains[i].0;
            let (ae, ap) = if ra { (a[0], a[1]) } else { (a[a.len() - 1], a[a.len() - 2]) };
            let (cx, cy) = key(ae);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let Some(v) = grid.get(&(cx + dx, cy + dy)) else { continue };
                    for &(j, first) in v {
                        if j == i || !alive[j] || chains[j].1 != chains[i].1 {
                            continue;
                        }
                        let b = &chains[j].0;
                        // The start of b (each chain can be reversed): its first point, or its last.
                        let rb = !first;
                        let (bs, bn) = if rb { (b[b.len() - 1], b[b.len() - 2]) } else { (b[0], b[1]) };
                        if key(bs) != (cx + dx, cy + dy) {
                            continue; // an entry left from before a join
                        }
                        let d = dist(ae, bs);
                        if d > gap {
                            continue;
                        }
                        let (o, n) = (unit([ae[0] - ap[0], ae[1] - ap[1]]), unit([bn[0] - bs[0], bn[1] - bs[1]]));
                        let across = if d > 1e-6 { unit([bs[0] - ae[0], bs[1] - ae[1]]) } else { o };
                        if !(o[0] * n[0] + o[1] * n[1] > 0.98 && o[0] * across[0] + o[1] * across[1] > 0.98) {
                            continue;
                        }
                        let others = |q: [f64; 2]| near(q).into_iter().filter(|&k| owner[segs[k].0] != i && owner[segs[k].0] != j);
                        let ok = if d <= 0.3 {
                            // Touching: one line drawn in pieces (a tee drawn as three lines
                            // joins its run straight), unless another line passes through the
                            // point, or two more end there (two branches at a junction).
                            let at: Vec<usize> = others(ae).filter(|&k| to_seg(ae, segs[k].1, segs[k].2).0 < 0.5).collect();
                            let through = at.iter().any(|&k| dist(ae, segs[k].1) > 0.5 && dist(ae, segs[k].2) > 0.5);
                            let mut enders: Vec<usize> = at.iter().map(|&k| owner[segs[k].0]).collect();
                            enders.sort_unstable();
                            enders.dedup();
                            !through && enders.len() < 2
                        } else {
                            // A gap: joined only when a line crosses it.
                            others(ae).chain(others(bs)).any(|k| cross(ae, bs, segs[k].1, segs[k].2))
                        };
                        if ok {
                            found = Some((j, ra, rb, d));
                            break 'ends;
                        }
                        if d > 0.3 {
                            let m = [(ae[0] + bs[0]) / 2.0, (ae[1] + bs[1]) / 2.0];
                            doubtful.insert(((m[0] * 10.0).round() as i64, (m[1] * 10.0).round() as i64));
                        }
                    }
                }
            }
        }
        let Some((j, ra, rb, d)) = found else { continue };
        let mut a2 = std::mem::take(&mut chains[i].0);
        if ra {
            a2.reverse();
        }
        let mut b2 = std::mem::take(&mut chains[j].0);
        if rb {
            b2.reverse();
        }
        if d < 1e-6 {
            b2.remove(0);
        }
        a2.extend(b2);
        alive[j] = false;
        owner.iter_mut().filter(|o| **o == j).for_each(|o| *o = i);
        grid.entry(key(a2[0])).or_default().push((i, true));
        grid.entry(key(a2[a2.len() - 1])).or_default().push((i, false));
        chains[i].0 = a2;
        joined += 1;
        // The longer piece may join more.
        todo.push(i);
    }
    let mut k = 0;
    chains.retain(|_| { k += 1; alive[k - 1] });
    (joined, doubtful.len())
}

/// Lines crossing at a junction dot (0.11.30): each line passing through the dot is cut there,
/// so its pieces end on the other line and become branches of it. A dot on one line only, or
/// on a line's end, changes nothing. Returns how many junctions were made.
fn split_at_dots(chains: &mut Vec<(Vec<[f64; 2]>, Kind)>, dots: &[[f64; 2]]) -> usize {
    let mut made = 0;
    for &c in dots {
        let on: Vec<(usize, usize, [f64; 2])> = chains
            .iter()
            .enumerate()
            .filter_map(|(i, ch)| ch.0.windows(2).enumerate().map(|(k, w)| (k, to_seg(c, w[0], w[1]))).filter(|x| x.1 .0 < 1.2).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(k, (_, q))| (i, k, q)))
            .collect();
        if on.len() < 2 {
            continue;
        }
        // The lines passing through (not ending at) the dot: cut, all but the first.
        let through: Vec<&(usize, usize, [f64; 2])> = on.iter().filter(|(i, _, q)| { let p = &chains[*i].0; dist(*q, p[0]) > 0.5 && dist(*q, p[p.len() - 1]) > 0.5 }).collect();
        let keep = if through.len() == on.len() { 1 } else { 0 };
        let cuts: Vec<(usize, usize, [f64; 2])> = through.iter().skip(keep).map(|x| **x).collect();
        for (i, k, q) in cuts.into_iter().rev() {
            let pts = std::mem::take(&mut chains[i].0);
            let mut first: Vec<[f64; 2]> = pts[..=k].to_vec();
            first.push(q);
            let mut second = vec![q];
            second.extend_from_slice(&pts[k + 1..]);
            chains[i].0 = first;
            let kind = chains[i].1;
            chains.push((second, kind));
        }
        made += 1;
    }
    made
}

/// Drops points that do not turn a corner.
fn simplify(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = vec![];
    for &p in pts {
        if out.last().is_some_and(|q| dist(*q, p) < 1e-3) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let cross = (b[0] - a[0]) * (p[1] - b[1]) - (b[1] - a[1]) * (p[0] - b[0]);
            if cross.abs() < 1e-6 * dist(a, b).max(1e-9) * dist(b, p).max(1e-9) {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Converts a DXF drawing into a new sheet of the project, the blocks becoming the symbols `map`
/// names (block → symbol key; "" or missing: left out).
/// Asks a running conversion to stop between pages (the window's Cancel); nothing is converted.
pub static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
type Progress = Box<dyn Fn(usize, usize) + Send>;
static PROGRESS: std::sync::Mutex<Option<Progress>> = std::sync::Mutex::new(None);
/// Tells `f` (page done, pages) as a conversion goes; `None` stops telling.
pub fn on_progress(f: Option<Progress>) {
    *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = f;
}
fn progress(done: usize, of: usize) {
    if let Some(f) = PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        f(done, of);
    }
}
thread_local! {
    static LAST: std::cell::RefCell<Option<Report>> = const { std::cell::RefCell::new(None) };
}
/// What the last conversion on this thread did (the window shows it after applying the edit, so
/// the drawing is converted once, not again for its report).
pub fn last_report() -> Option<Report> {
    LAST.with(|l| l.borrow_mut().take())
}

/// How a converted PDF page looks on its sheet (0.11.14): as a drawing (every line, text, fill and
/// picture of the page as editable drawing objects, the page's picture kept but hidden), as the
/// page's picture behind the sheet (as before), or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    Picture,
    Drawing,
    Both,
    /// A DXF or DWG as its drawing alone, nothing converted yet (0.11.21).
    Only,
}

/// A PDF page being converted: its size (points), its title block, its picture.
struct PdfPage {
    w: f64,
    h: f64,
    tb: crate::pdfin::TitleBlock,
    picture: String,
    look: Look,
    /// Its page number (from 1).
    page: usize,
}

/// Converts an old drawing into new sheets: a DXF or DWG into one, a PDF's `pages` (from 0; none
/// given: the first) each into one, its title block read for the sheet's number, revision and
/// title, the page itself (logos, stamps and all) behind it.
pub fn convert(p: &mut Project, text: &str, name: &str, map: &BTreeMap<String, String>, pages: Option<&[usize]>, created: &mut Vec<u32>) -> Result<Report, String> {
    convert_as(p, text, name, map, pages, Look::Picture, created)
}

/// `convert`, a PDF's pages looking as `look` says.
pub fn convert_as(p: &mut Project, text: &str, name: &str, map: &BTreeMap<String, String>, pages: Option<&[usize]>, look: Look, created: &mut Vec<u32>) -> Result<Report, String> {
    // A new project's one untouched sheet is not kept beside the converted ones.
    let blank = (p.sheets.len() == 1 && p.items.is_empty() && p.lines.is_empty() && p.notes.is_empty() && p.objects.is_empty() && p.comments.is_empty())
        .then(|| &p.sheets[0])
        .filter(|s| s.underlay.is_none() && s.revs.is_empty())
        .map(|s| s.id);
    let rep = match dxfin::pdf_bytes(text) {
        None => {
            let (d, notes) = dxfin::load(text)?;
            let r = convert_one(p, d, notes, name, map, None, look, created)?;
            let kind = if name.to_lowercase().ends_with(".dwg") { "DWG" } else { "DXF" };
            let src = crate::evidence::source(p, name, kind, 1, text);
            crate::evidence::record(p, src, 0, &r.found);
            r
        }
        Some(bytes) => {
            let list: Vec<usize> = pages.map(|v| v.to_vec()).unwrap_or_else(|| vec![0]);
            if list.is_empty() {
                return Err("Choose at least one page to convert.".into());
            }
            let n = crate::pdfin::page_count(&bytes)?;
            let src = crate::evidence::source(p, name, "PDF", n as u32, text);
            if list.iter().any(|&pg| pg >= n) {
                return Err(format!("That PDF has {n} pages."));
            }
            let stopped = || CANCEL.load(std::sync::atomic::Ordering::Relaxed);
            // A page's picture: sharp enough to read small print; smaller if it would not fit in a project.
            let picture_of = |pg: usize| -> Result<String, String> {
                let mut picture = String::new();
                for scale in [crate::pdfin::PICTURE_SCALE, 1.5, 1.0] {
                    picture = crate::pdfin::picture_url(&bytes, pg, scale)?;
                    if picture.len() + 8 < crate::model::MAX_UNDERLAY {
                        break;
                    }
                }
                Ok(picture)
            };
            // The pictures (most of the time) are drawn a few pages at once, one a core.
            let at_once = std::thread::available_parallelism().map_or(1, |x| x.get()).clamp(1, 4);
            let mut all = Report::default();
            let mut k = 0;
            for chunk in list.chunks(at_once) {
                if stopped() {
                    return Err("Stopped: nothing was converted.".into());
                }
                let pictures: Vec<Result<String, String>> = if chunk.len() == 1 {
                    vec![picture_of(chunk[0])]
                } else {
                    let picture_of = &picture_of;
                    std::thread::scope(|sc| {
                        let hs: Vec<_> = chunk.iter().map(|&pg| sc.spawn(move || picture_of(pg))).collect();
                        hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("That PDF page could not be drawn.".into()))).collect()
                    })
                };
                for (&pg, picture) in chunk.iter().zip(pictures) {
                    progress(k, list.len());
                    k += 1;
                    if stopped() {
                        return Err("Stopped: nothing was converted.".into());
                    }
                    let one = |e: String| if list.len() > 1 { format!("Page {}: {e}", pg + 1) } else { e };
                    let picture = picture.map_err(one)?;
                    let (d, notes) = crate::pdfin::read(&bytes, pg).map_err(one)?;
                    let (w, h) = crate::pdfin::page_size(&bytes, pg)?;
                    let tb = crate::pdfin::title_block(&d, w, h);
                    let page_name = if n > 1 { format!("{}, page {}", name, pg + 1) } else { name.to_string() };
                    let r = convert_one(p, d, notes, &page_name, map, Some(PdfPage { w, h, tb, picture, look, page: pg + 1 }), look, created).map_err(one)?;
                    crate::evidence::record(p, src, pg as u32, &r.found);
                    if all.sheets.is_empty() {
                        all.sheet = r.sheet;
                    }
                    all.sheets.push(r.sheet);
                    all.symbols += r.symbols;
                    all.tagged += r.tagged;
                    all.lines += r.lines;
                    all.joined_ends += r.joined_ends;
                    all.doubtful += r.doubtful;
                    all.kept += r.kept;
                    all.open_ends += r.open_ends;
                    all.split += r.split;
                    all.line_numbers += r.line_numbers;
                    all.outlines += r.outlines;
                    all.nozzles += r.nozzles;
                    all.drawn += r.drawn;
                    for (b, c) in r.left_out {
                        match all.left_out.iter_mut().find(|x| x.0 == b) {
                            Some(x) => x.1 += c,
                            None => all.left_out.push((b, c)),
                        }
                    }
                    all.offpage.extend(r.offpage);
                    all.notes.extend(r.notes.into_iter().map(|x| if list.len() > 1 { format!("Page {}: {x}", pg + 1) } else { x }));
                }
            }
            progress(list.len(), list.len());
            let (paired, unpaired) = pair_offpage(p, &all.offpage);
            if paired > 0 {
                all.notes.push(format!("{paired} pairs of off-page connectors joined across the pages, by the drawing each one names."));
            }
            offpage_notes(&mut all.notes, &unpaired);
            all.left_out.sort_by_key(|x| std::cmp::Reverse(x.1));
            all
        }
    };
    if let Some(id) = blank.filter(|_| !rep.sheets.is_empty()) {
        p.sheets.retain(|s| s.id != id);
    }
    LAST.with(|l| *l.borrow_mut() = Some(rep.clone()));
    Ok(rep)
}

#[allow(clippy::too_many_arguments)]
fn convert_one(p: &mut Project, mut d: dxfin::Dxf, mut notes: Vec<String>, name: &str, map: &BTreeMap<String, String>, pdf: Option<PdfPage>, dxf_look: Look, created: &mut Vec<u32>) -> Result<Report, String> {
    let mut prims = vec![];
    dxfin::flatten(&d, &d.ents, Tf::ID, &mut prims, 0);
    // A DXF or DWG as it looks (0.11.21): its pieces with their colours, line types and widths, for
    // the drawing layer (unless it is to go behind the sheet as before).
    let cad = d.cad.clone().filter(|_| pdf.is_none() && dxf_look != Look::Picture);
    let pieces = cad.as_ref().map(|c| crate::cad::explode(c, false)).unwrap_or_default();
    // A PDF page's placement is its whole page (in the drawing's millimetres, y down); a DXF's, what it draws.
    let b = match &pdf {
        Some(pg) => [0.0, -pg.h * d.mm, pg.w * d.mm, 0.0],
        None if cad.is_some() => {
            // Its lines' extent (text can run past a frame); a paper size when it is one (an A1
            // frame 841 × 594 from its corner), else everything it draws.
            let all = crate::cad::bbox(&pieces).ok_or("That drawing has nothing to convert.")?;
            let lines: Vec<crate::cad::Piece> = pieces.iter().filter(|x| !matches!(x.g, crate::cad::PG::Text { .. })).cloned().collect();
            let paper = |w: f64, h: f64| crate::model::SIZES.iter().find(|s| (s.1 - w).abs() < 3.0 && (s.2 - h).abs() < 3.0);
            let g = crate::cad::bbox(&lines).unwrap_or(all);
            // The header's extent, when it is a paper size holding the drawing (a frame drawn
            // inside the paper's edge); else the lines' own extent when that is one.
            let ext = cad.as_ref().and_then(|c| c.ext.map(|e| [e[0] * c.mm, -e[3] * c.mm, e[2] * c.mm, -e[1] * c.mm])).filter(|e| paper(e[2] - e[0], e[3] - e[1]).is_some() && g[0] >= e[0] - 1.0 && g[1] >= e[1] - 1.0 && g[2] <= e[2] + 1.0 && g[3] <= e[3] + 1.0);
            // A frame drawn inside a paper's edge (5 mm in all round): centred on that paper.
            let (gw, gh) = (g[2] - g[0], g[3] - g[1]);
            let inset = crate::model::SIZES.iter().find(|s| { let (dw, dh) = (s.1 - gw, s.2 - gh); (0.0..=40.0).contains(&dw) && (0.0..=40.0).contains(&dh) && (dw - dh).abs() <= 20.0 });
            match (ext, paper(gw, gh), inset) {
                (Some(e), _, _) => e,
                (None, Some(s), _) => [g[0], g[1], g[0] + s.1, g[1] + s.2],
                (None, None, Some(s)) => { let (dw, dh) = ((s.1 - gw) / 2.0, (s.2 - gh) / 2.0); [g[0] - dw, g[1] - dh, g[2] + dw, g[3] + dh] }
                _ => all,
            }
        }
        None => dxfin::bbox(&prims).ok_or("That drawing has nothing to convert.")?,
    };
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    // The smallest sheet it fits on, else A1 (scaled down); a PDF page's own title block names it,
    // and a DXF's (read from its text, as on a page).
    let tb = match (&pdf, &cad) {
        (Some(x), _) => x.tb.clone(),
        (None, Some(_)) => {
            let shift = [-b[0] / d.mm, b[3] / d.mm];
            let page = dxfin::Dxf { mm: d.mm, ents: d.ents.iter().filter_map(|e| match e { Ent::Text { p, h, s, rot, anchor } => Some(Ent::Text { p: [p[0] + shift[0], p[1] + shift[1]], h: *h, s: s.clone(), rot: *rot, anchor: *anchor }), _ => None }).collect(), ..dxfin::Dxf::default() };
            crate::pdfin::title_block(&page, w / d.mm, h / d.mm)
        }
        _ => Default::default(),
    };
    let page_mm = pdf.as_ref().map(|x| [x.w * d.mm, x.h * d.mm]);
    // For the drawing layer: the page's picture (its logos and stamps are cut from it), its size.
    let for_drawing = pdf.as_ref().filter(|x| x.look != Look::Picture).map(|x| (x.picture.clone(), [x.w, x.h]));
    let look = pdf.as_ref().map_or(Look::Picture, |x| x.look);
    let is_pdf = pdf.is_some();
    // Its title block's number; for the next sheet of one drawing (the same number on every page),
    // that number and its page ("DS-PID-2001/2", 0.11.15); else the next free one.
    let free = |n: &str| !n.is_empty() && !p.sheets.iter().any(|s| s.number.eq_ignore_ascii_case(n));
    let page_no = pdf.as_ref().map_or(0, |x| x.page);
    let number = [tb.number.clone(), format!("{}/{}", tb.number, page_no)].into_iter().find(|n| !tb.number.is_empty() && free(n)).unwrap_or_else(|| next_number(p));
    let title = if tb.title.is_empty() { format!("Converted from {}", crate::clip(name, 80)) } else { tb.title.clone() };
    let mut sheet = Sheet { number, title, rev: if tb.rev.is_empty() { "A".into() } else { tb.rev.clone() }, ..Sheet::default() };
    // A PDF page of a paper size Datum Schema has: a sheet of that size, the page at full size with
    // its own frame and title block.
    let paper = (pdf.is_some() || cad.is_some()).then(|| crate::model::SIZES.iter().find(|s| (s.1 - w).abs() < 3.0 && (s.2 - h).abs() < 3.0)).flatten().map(|s| s.0);
    if let Some(size) = paper {
        sheet.size = size.into();
        sheet.own_frame = true;
    } else {
        for size in ["A3", "A1"] {
            sheet.size = size.into();
            let (x0, y0, x1, y1) = crate::frame::inner(&sheet);
            if w <= x1 - x0 && h <= y1 - y0 {
                break;
            }
        }
    }
    // The old drawing behind it, and the same placement for what is converted: a PDF page as its
    // picture (nothing of it lost), a DXF as its lines.
    let u = match pdf {
        Some(pg) if sheet.own_frame => {
            let draw = format!("{}{}\n{}", crate::model::IMAGE, pg.picture, crate::pdfin::words(&d, pg.h));
            let rev = crate::model::Underlay::fingerprint(&draw);
            // As a drawing, the picture is kept to compare with but not shown or printed.
            crate::model::Underlay { name: crate::clip(name, 120), draw: std::sync::Arc::new(draw), w, h, x: 0.0, y: 0.0, k: 1.0, show: pg.look != Look::Drawing, print: pg.look == Look::Picture, rev, ..Default::default() }
        }
        Some(pg) => {
            let (x0, y0, x1, y1) = crate::frame::inner(&sheet);
            let k = ((x1 - x0) / w).min((y1 - y0) / h).min(1.0);
            if k < 1.0 {
                notes.push(format!("The page is larger than the sheet; it is shown at {}%.", crate::fmt_num((k * 1000.0).round() / 10.0)));
            }
            let draw = format!("{}{}\n{}", crate::model::IMAGE, pg.picture, crate::pdfin::words(&d, pg.h));
            let rev = crate::model::Underlay::fingerprint(&draw);
            crate::model::Underlay { name: crate::clip(name, 120), draw: std::sync::Arc::new(draw), w, h, x: x0 + ((x1 - x0) - w * k) / 2.0, y: y0 + ((y1 - y0) - h * k) / 2.0, k, show: pg.look != Look::Drawing, print: false, rev, ..Default::default() }
        }
        None if cad.is_some() => {
            // The DXF's lines behind, placed as its pieces are (kept to compare with, not shown
            // when it is on the sheet as a drawing).
            let mut ps = prims.clone();
            dxfin::transform(&mut ps, [-b[0], -b[1]], 1.0);
            let draw = crate::symlib::to_draw(&ps);
            let (x0, y0, x1, y1) = crate::frame::inner(&sheet);
            let (k, x, y) = if sheet.own_frame { (1.0, 0.0, 0.0) } else {
                let k = ((x1 - x0) / w).min((y1 - y0) / h).min(1.0);
                (k, x0 + ((x1 - x0) - w * k) / 2.0, y0 + ((y1 - y0) - h * k) / 2.0)
            };
            if k < 1.0 {
                notes.push(format!("The drawing is larger than the sheet; it is shown at {}%.", crate::fmt_num((k * 1000.0).round() / 10.0)));
            }
            let rev = crate::model::Underlay::fingerprint(&draw);
            let both = dxf_look == Look::Both;
            crate::model::Underlay { name: crate::clip(name, 120), draw: std::sync::Arc::new(if draw.len() > crate::model::MAX_UNDERLAY { String::new() } else { draw }), w, h, x, y, k, show: both, print: false, rev, ..Default::default() }
        }
        None => {
            let (u, w) = dxfin::underlay_from(&d, name, &sheet)?;
            notes.extend(w);
            u
        }
    };
    let (k, ux, uy) = (u.k, u.x, u.y);
    // Symbols drawn as loose lines, recognised by their shape (after the underlay took them all);
    // then a PDF page's lines tidied: hops, dashes, tracing, boxes and the frame (0.11.11).
    // How much drawing there is (a PDF page): its lines' length, less the boxes, tables, frame and
    // tracing that are not part of it (0.11.12, for how much is converted).
    let ink_of = |d: &dxfin::Dxf| -> f64 {
        d.ents.iter().zip(&d.layers).map(|(e, l)| match e {
            Ent::Poly { pts, closed, fill: false } if !l.to_uppercase().contains("FILL") => crate::cleanup::ink(&pts.iter().map(|q| [q[0] * d.mm, q[1] * d.mm]).collect::<Vec<_>>(), *closed),
            _ => 0.0,
        }).sum()
    };
    let ink0 = if is_pdf { ink_of(&d) } else { 0.0 };
    // Only the drawing: nothing read as symbols or pipes.
    let only = cad.is_some() && dxf_look == Look::Only;
    if only {
        d.ents.retain(|e| !matches!(e, Ent::Insert { .. } | Ent::Poly { closed: false, fill: false, .. }));
    } else {
        crate::recognise::recognise(&mut d);
    }
    let ink1 = if is_pdf { ink_of(&d) } else { 0.0 };
    let mut furniture = 0.0;
    if let Some(page) = page_mm {
        let t = crate::tidy::tidy(&mut d, Some(page));
        furniture = (ink1 - ink_of(&d)).max(0.0);
        let mut said = vec![];
        if t.signals > 0 {
            said.push(format!("{} dashed lines read as signal lines", t.signals));
        }
        if t.hops > 0 {
            said.push(format!("{} hops made straight", t.hops));
        }
        let not = t.boxes + t.frame + t.tracing;
        if not > 0 {
            said.push(format!("{not} lines of boxes, tables, the frame and tracing not read as pipes"));
        }
        if !said.is_empty() {
            let s = said.join("; ");
            notes.push(format!("{}{}.", s[..1].to_uppercase(), &s[1..]));
        }
    }
    sheet.underlay = Some(u);
    let to = |q: [f64; 2]| [(q[0] * d.mm - b[0]) * k + ux, (-q[1] * d.mm - b[1]) * k + uy];
    let mut out = vec![];
    exec_op(p, Op::AddSheet { sheet }, &mut out)?;
    let sid = out[0];
    created.extend(out);
    let mut rep = Report { sheet: sid, sheets: vec![sid], number_read: tb.number.clone(), ..Report::default() };

    // Texts (for tags and line numbers), in sheet millimetres.
    let mut texts: Vec<([f64; 2], String, bool)> = d.ents.iter().filter_map(|e| match e { Ent::Text { p, s, .. } => Some((to(*p), s.trim().to_string(), false)), _ => None }).collect();
    let mut taken: HashSet<String> = p.objects.iter().map(|o| o.tag.to_uppercase()).filter(|t| !t.is_empty()).collect();

    // Symbols.
    let mut left: BTreeMap<String, usize> = BTreeMap::new();
    let mut placed: Vec<u32> = vec![];
    // The blocks placed as symbols (name, where): not drawn again on the drawing layer.
    let mut became: Vec<(String, [f64; 2])> = vec![];
    // Equipment drawn as a box: its symbol and the box (sheet millimetres), for nozzles where pipes meet it.
    let mut boxes: Vec<(u32, [f64; 4])> = vec![];
    let mut clashed: Vec<String> = vec![];
    // Symbols the drawing gave no tag (an orifice plate beside its FE bubble, 0.11.24).
    let mut untagged: Vec<u32> = vec![];
    let mut again = 0;
    // Blocks that are symbols, where they are: a shape found on top of one (a closed valve's
    // filled body drawn over its block) is the same symbol, not another (0.11.30).
    let blocks_at: Vec<[f64; 2]> = d.ents.iter().filter_map(|e| match e { Ent::Insert { name, p, .. } if !name.starts_with(crate::recognise::SHAPE) && map.get(name).is_some_and(|s| !s.is_empty()) => Some(to(*p)), _ => None }).collect();
    for e in &d.ents {
        let Ent::Insert { name: block, p: at, sx, sy, rot, attribs } = e else { continue };
        if block.starts_with(crate::recognise::SHAPE) && blocks_at.iter().any(|q| dist(*q, to(*at)) < 3.0) {
            continue;
        }
        // The review's decision for this one (0.12.1): its key is its drawing, block and place.
        let key = format!("{name}|{block}|{:.1},{:.1}", to(*at)[0], to(*at)[1]);
        let decided = DECIDE.with(|x| { let d = x.borrow(); (d.reject.contains(&key), d.sym.get(&key).cloned(), d.tag.get(&key).cloned()) });
        if decided.0 {
            rep.kept += 1;
            continue;
        }
        let sym = decided.1.filter(|s| symbols::get(s).is_some()).unwrap_or_else(|| map.get(block).cloned().unwrap_or_default());
        if sym.is_empty() || symbols::get(&sym).is_none() {
            *left.entry(block.clone()).or_default() += 1;
            continue;
        }
        let pos = to(*at);
        let q = ((rot / 90.0).round() as i64).rem_euclid(4) as u8;
        // A recognised shape drawn larger or smaller than the symbol (equipment drawn as a box): its size.
        let scale = if block.starts_with(crate::recognise::SHAPE) && (sx - sy).abs() < 1e-9 && *sx > 0.0 && (sx - 1.0).abs() > 1e-9 { sx.clamp(0.25, 8.0) } else { 1.0 };
        let item = Item { sheet: sid, sym: sym.clone(), x: pos[0], y: pos[1], rot: (4 - q) % 4, flip: sx * sy < 0.0, scale, ..Item::default() };
        // The tag: its attributes, else the nearest free text that looks like a tag.
        // An off-page connector has no tag: its label names the drawing it goes to, kept to pair it.
        let connector = symbols::get(&sym).is_some_and(|s| s.cat == crate::symbols::Cat::Connector);
        let mut tag = if connector { None } else { tag_from(attribs).map(|t| t.to_uppercase()) };
        // Where the tag came from, as read (0.12.0 evidence).
        let mut tag_how = tag.as_ref().map(|t| format!("the block's attribute ({t})")).unwrap_or_default();
        // A recognised box's tag as the drawing writes it ("210-V-0101A", "KM-XXX").
        if tag.is_none() && !connector && block.starts_with(crate::recognise::SHAPE) {
            tag = attribs.iter().find(|a| a.tag == "TAG").map(|a| a.value.trim().to_uppercase()).filter(|t| !t.is_empty() && t.len() <= 40);
            if let Some(t) = &tag {
                tag_how = format!("the words in its box ({t})");
            }
        }
        if tag.is_none() && !connector {
            // Not the revision mark beside a change ("C2" in its triangle).
            // A text that is a tag, or begins with one ("PCV-101 (SET 3 barg)").
            let lead = |s: &str| -> Option<String> { if tag_like(s) { return Some(s.trim().to_string()); } let w = s.split_whitespace().next()?.trim_end_matches([',', ';', ':']); tag_like(w).then(|| w.to_string()) };
            let near = texts.iter_mut().filter(|t| !t.2 && lead(&t.1).is_some() && !(!tb.rev.is_empty() && t.1.eq_ignore_ascii_case(&tb.rev)) && dist(t.0, pos) < 14.0).min_by(|a, b| dist(a.0, pos).total_cmp(&dist(b.0, pos)));
            if let Some(t) = near {
                t.2 = true;
                tag = lead(&t.1).map(|x| x.replace(' ', "-").to_uppercase());
                tag_how = format!("the text \"{}\" beside it", crate::clip(&t.1, 60));
            }
        }
        if let Some(t) = decided.2 {
            let t = crate::clip(t.trim(), 40).to_uppercase();
            tag_how = "the review, typed by hand".into();
            tag = (!t.is_empty()).then_some(t);
        }
        // A tag the project has, on a symbol of the same kind: the same thing drawn again (an
        // interlock in a lattice and on its own, a valve on two sheets); another of its views.
        let same = tag.as_ref().filter(|t| taken.contains(*t)).and_then(|t| p.items.iter().find(|i| i.sym == sym && p.tag_of(i).eq_ignore_ascii_case(t)).map(|i| i.obj));
        if same.is_none() && tag.as_ref().is_some_and(|t| taken.contains(t)) {
            clashed.push(tag.clone().unwrap_or_default());
        }
        // A tag still to be numbered ("PCV-XXXX") may be on many symbols: kept on each (the
        // checks list the repeats as open points).
        let placeholder = |t: &str| t.contains("XX");
        let tag = tag.filter(|t| placeholder(t) || !taken.contains(t));
        if let Some(t) = tag.as_ref().filter(|t| !placeholder(t)) {
            taken.insert(t.clone());
        }
        if tag.is_some() {
            rep.tagged += 1;
        }
        let mut o = vec![];
        if same.is_some() {
            rep.tagged += 1;
            again += 1;
        }
        let drawn_tag = tag.is_some() || same.is_some();
        if exec_op(p, Op::AddItem { item, on: None, tag: tag.unwrap_or_default(), obj: same }, &mut o).is_ok() {
            // A conversion reads tags, never makes them up (0.13.2): a symbol with no tag on the
            // drawing has none here, not the next free number.
            if !drawn_tag {
                if let Some(obj) = o.first().and_then(|id| p.item(*id)).map(|it| it.obj) {
                    if let Some(ob) = p.obj_mut(obj) {
                        ob.tag.clear();
                    }
                }
            }
            rep.symbols += 1;
            if let Some(it) = o.first().and_then(|id| p.item(*id)) {
                let how = if block.starts_with(crate::recognise::SHAPE) { "a shape drawn as lines, recognised by its form".to_string() } else { format!("the block {}", crate::clip(block, 80)) };
                rep.found.push((it.id, crate::evidence::Ev { at: crate::view::bbox(it), how, tag: if same.is_some() { "the same tag drawn on another sheet".into() } else { tag_how.clone() }, key: key.clone(), ..Default::default() }));
            }
            if !drawn_tag {
                untagged.extend(o.first().copied());
            }
            became.push((block.clone(), *at));
            if let Some(b) = attribs.iter().find(|a| a.tag == "BOX").map(|a| a.value.split_whitespace().filter_map(|v| v.parse::<f64>().ok()).collect::<Vec<_>>()).filter(|v| v.len() == 4) {
                let (a, c) = (to([b[0], b[1]]), to([b[2], b[3]]));
                if let Some(id) = o.first() {
                    boxes.push((*id, [a[0].min(c[0]), a[1].min(c[1]), a[0].max(c[0]), a[1].max(c[1])]));
                }
            }
            // What the drawing calls it (a box's words): its service, when it has none yet.
            if let Some(desc) = attribs.iter().find(|a| a.tag == "DESC").map(|a| a.value.trim().to_string()).filter(|d| !d.is_empty()) {
                if let Some(obj) = o.first().and_then(|id| p.item(*id)).map(|it| it.obj) {
                    if let Some(ob) = p.objects.iter_mut().find(|x| x.id == obj) {
                        ob.data.entry("service".into()).or_insert(Val::Text(crate::clip(&desc, 200)));
                    }
                }
            }
            if connector {
                if let (Some(id), Some(r)) = (o.first(), attribs.iter().find(|a| a.tag == "REF")) {
                    rep.offpage.push((*id, r.value.clone()));
                    // The words kept as the connector's continuation (0.11.31): what it names
                    // stays with it, for the checks to say why it has no partner.
                    if let Some(obj) = p.item(*id).map(|it| it.obj) {
                        if let Some(ob) = p.objects.iter_mut().find(|x| x.id == obj) {
                            ob.data.entry("to_text".into()).or_insert(Val::Text(crate::clip(r.value.trim(), 200)));
                        }
                    }
                }
            }
            placed.extend(o.iter().copied());
            created.extend(o);
        }
    }
    pair_orifices(p, &placed, &untagged, &mut taken, &mut notes);
    rep.left_out = left.into_iter().collect();
    rep.left_out.sort_by_key(|x| std::cmp::Reverse(x.1));

    // Lines: open polylines on line layers, in sheet millimetres.
    // What each line is, by the drawing's legend (a sample line in each colour and line type,
    // named beside it), else by its layer's name (0.11.22).
    let legend = if is_pdf { vec![] } else { legend_of(&d) };
    let service_of = |i: usize| -> Option<String> {
        let st = d.style(i);
        let dashed = !st.dash.is_empty();
        legend.iter().find(|x| x.0 == st.stroke && x.1 == dashed).map(|x| x.2.clone()).or_else(|| layer_service(d.layers.get(i).map_or("", |s| s.as_str())))
    };
    let mut chains: Vec<(Vec<[f64; 2]>, Kind)> = vec![];
    // Each drawn piece of line, for its service after the lines are made: (sheet points, service).
    let mut served: Vec<(Vec<[f64; 2]>, String)> = vec![];
    for (i, e) in d.ents.iter().enumerate() {
        let Ent::Poly { pts, closed: false, .. } = e else { continue };
        let layer = d.layers.get(i).map_or("", |s| s.as_str());
        if skip_layer(layer) || pts.len() < 2 {
            continue;
        }
        let service = service_of(i);
        let up = service.as_deref().unwrap_or("").to_uppercase();
        // The legend's boundaries and zones are not lines of the plant.
        if ["BOUNDARY", "ZONE", "LIMIT", "MATCH LINE"].iter().any(|w| up.contains(w)) {
            continue;
        }
        let mut kind = if ["SIGNAL", "ELECTRIC", "SOFTWARE", "DATA LINK"].iter().any(|w| up.contains(w)) { if up.contains("PNEUMATIC") { Kind::Pneumatic } else { Kind::Electric } } else { kind_of(layer) };
        // Its line type, where neither the legend nor the layer says (0.13.2): dashes are an
        // electrical signal (ISA-5.1); a dash with dots between (a boundary, a centre line) is
        // not a line of the plant.
        let dash = &d.style(i).dash;
        if service.is_none() && kind == Kind::Major && !dash.is_empty() && !["PROCESS", "PIPE", "MAJOR"].iter().any(|w| layer.to_uppercase().contains(w)) {
            let longest = dash.iter().fold(0.0_f32, |a, v| a.max(v.abs()));
            if dash.iter().any(|v| v.abs() < 0.2 * longest) {
                continue;
            }
            kind = Kind::Electric;
        }
        let pts: Vec<[f64; 2]> = simplify(&pts.iter().map(|q| to(*q)).collect::<Vec<_>>());
        if pts.len() >= 2 {
            if let Some(sv) = service.filter(|_| kind.process()) {
                served.push((pts.clone(), sv));
            }
            chains.push((pts, kind));
        }
    }
    // Junction dots (small filled round marks) where lines cross: the lines joined there.
    let dots: Vec<[f64; 2]> = d.ents.iter().filter_map(|e| match e {
        Ent::Poly { pts, closed: true, fill: true } if pts.len() >= 6 => {
            let q: Vec<[f64; 2]> = pts.iter().map(|x| to(*x)).collect();
            let (x0, x1) = q.iter().fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v[0]), a.1.max(v[0])));
            let (y0, y1) = q.iter().fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v[1]), a.1.max(v[1])));
            let size = (x1 - x0).max(y1 - y0);
            (size > 0.3 && size <= 3.0 && ((x1 - x0) - (y1 - y0)).abs() < 0.3 * size).then_some([(x0 + x1) / 2.0, (y0 + y1) / 2.0])
        }
        _ => None,
    }).collect();
    let junctions = split_at_dots(&mut chains, &dots);
    let (joined, gaps) = join_gaps(&mut chains, 4.0);
    rep.joined_ends = joined;
    rep.doubtful += gaps;
    if junctions > 0 {
        notes.push(format!("{junctions} junction dots joined the lines crossing there."));
    }
    // Short marks (ticks, arrow tails) are not lines; on a PDF page they are kept, with its closed
    // shapes no symbol was found in, as what is left to convert (0.11.12).
    let (keep, mut marks): (Vec<_>, Vec<_>) = chains.into_iter().partition(|c| c.0.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() >= 4.0);
    chains = keep;
    // An outline is not a pipe (0.11.13): lines that only meet each other end to end in a closed
    // ring (a compressor drawn as lines, a package's boundary), no other line ending on the ring.
    let outlines = closed_rings(&chains);
    if !outlines.is_empty() {
        let (ring, rest): (Vec<_>, Vec<_>) = chains.into_iter().enumerate().partition(|(i, _)| outlines.contains(i));
        chains = rest.into_iter().map(|x| x.1).collect();
        rep.outlines = ring.len();
        notes.push(format!("{} lines forming closed outlines (equipment, boxes) were not read as pipes; Box to Symbol makes them symbols.", ring.len()));
        marks.extend(ring.into_iter().map(|x| x.1));
    }
    // A PDF's lines become pipes only on evidence (0.11.15): one ending on a symbol's connection, one
    // with a line number beside it, then those starting from an accepted pipe (a branch from its
    // side, or one carrying on from its end). Everything else stays drawing: a vessel's wall that
    // pipes end on, a table, a symbol the converter did not know.
    if (is_pdf || cad.is_some()) && !chains.is_empty() {
        // Each connection and the symbol's middle: a pipe comes in along that line.
        let ports: Vec<([f64; 2], [f64; 2])> = placed.iter().filter_map(|id| p.item(*id)).flat_map(|it| (0..symbols::get(&it.sym).map_or(0, |s| s.ports.len()) as u8).filter_map(move |k| crate::graph::port_pos(it, k).map(|x| (x.0, [it.x, it.y])))).collect();
        let on_axis = |e: [f64; 2], q: [f64; 2], c: [f64; 2]| {
            let (ax, l) = ([q[0] - c[0], q[1] - c[1]], dist(q, c));
            if l < 1e-6 {
                return dist(e, q) < 2.5;
            }
            let (u, v) = ([ax[0] / l, ax[1] / l], [e[0] - q[0], e[1] - q[1]]);
            dist(e, q) < 8.0 && (v[0] * u[1] - v[1] * u[0]).abs() < 1.5 && v[0] * u[0] + v[1] * u[1] > -1.0
        };
        let numbers: Vec<[f64; 2]> = texts.iter().filter(|t| number_like(&t.1)).map(|t| t.0).collect();
        let near_seg = |c: &[[f64; 2]], q: [f64; 2], tol: f64| c.windows(2).any(|w| to_seg(q, w[0], w[1]).0 < tol);
        let ends = |c: &[[f64; 2]]| [c[0], c[c.len() - 1]];
        // An end on the edge of equipment drawn as a box is a pipe to it too.
        let on_box = |e: [f64; 2]| boxes.iter().any(|(_, b)| { let m = 1.5; e[0] > b[0] - m && e[0] < b[2] + m && e[1] > b[1] - m && e[1] < b[3] + m && (e[0] - b[0]).abs().min((e[0] - b[2]).abs()).min((e[1] - b[1]).abs()).min((e[1] - b[3]).abs()) < m });
        // A package's boundary (a dash-dot outline, 0.13.2): a pipe ending on it enters the package.
        let bounds: Vec<Vec<[f64; 2]>> = d.ents.iter().enumerate().filter_map(|(i, e)| match e {
            Ent::Poly { pts, closed, .. } if pts.len() >= 2 => {
                let dash = &d.style(i).dash;
                let longest = dash.iter().fold(0.0_f32, |a, v| a.max(v.abs()));
                (!dash.is_empty() && dash.iter().any(|v| v.abs() < 0.2 * longest)).then(|| { let mut q: Vec<[f64; 2]> = pts.iter().map(|x| to(*x)).collect(); if *closed { q.push(q[0]); } q })
            }
            _ => None,
        }).collect();
        let on_bound = |e: [f64; 2]| bounds.iter().any(|b| near_seg(b, e, 1.5));
        let mut ok: Vec<bool> = chains.iter().map(|c| ends(&c.0).iter().any(|e| ports.iter().any(|(q, m)| on_axis(*e, *q, *m)) || on_box(*e) || on_bound(*e)) || numbers.iter().any(|q| near_seg(&c.0, *q, 6.0))).collect();
        // Spread from the accepted ones: an end on an accepted pipe's side or end.
        let cell = |q: [f64; 2]| ((q[0] / 8.0).floor() as i64, (q[1] / 8.0).floor() as i64);
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, c) in chains.iter().enumerate() {
            for w in c.0.windows(2) {
                let (lo, hi) = (cell([w[0][0].min(w[1][0]), w[0][1].min(w[1][1])]), cell([w[0][0].max(w[1][0]), w[0][1].max(w[1][1])]));
                if (hi.0 as i128 - lo.0 as i128 + 1) * (hi.1 as i128 - lo.1 as i128 + 1) > 50_000 {
                    continue;
                }
                for x in lo.0..=hi.0 {
                    for y in lo.1..=hi.1 {
                        grid.entry((x, y)).or_default().push(i);
                    }
                }
            }
        }
        let mut todo: Vec<usize> = (0..chains.len()).filter(|i| ok[*i]).collect();
        while let Some(i) = todo.pop() {
            let c = &chains[i].0;
            let mut near: Vec<usize> = c.windows(2).flat_map(|w| { let (a, b) = (cell(w[0]), cell(w[1])); (a.0.min(b.0) - 1..=a.0.max(b.0) + 1).flat_map(move |x| (a.1.min(b.1) - 1..=a.1.max(b.1) + 1).map(move |y| (x, y))) }).filter_map(|k| grid.get(&k)).flatten().copied().filter(|j| !ok[*j]).collect();
            near.sort_unstable();
            near.dedup();
            for j in near {
                let d = &chains[j].0;
                // Its end on this pipe (a branch, or carrying on from its end).
                if ends(d).iter().any(|e| near_seg(c, *e, 1.0)) {
                    ok[j] = true;
                    todo.push(j);
                }
            }
        }
        let n0 = chains.len();
        let (keep, drawn): (Vec<_>, Vec<_>) = chains.into_iter().zip(ok).partition(|x| x.1);
        chains = keep.into_iter().map(|x| x.0).collect();
        if !drawn.is_empty() {
            notes.push(format!("{} of {} lines had nothing to show they are pipes (no symbol at an end, no line number, no pipe they start from) and stay on the drawing layer; Make Pipe makes one a pipe.", drawn.len(), n0));
            marks.extend(drawn.into_iter().map(|x| x.0));
        }
    }
    if is_pdf {
        let local = |q: [f64; 2]| [(q[0] - ux) / k, (q[1] - uy) / k];
        let mut rest: Vec<(Vec<[f64; 2]>, bool)> = marks.iter().map(|c| (c.0.iter().map(|q| local(*q)).collect(), false)).collect();
        for (e, l) in d.ents.iter().zip(&d.layers) {
            if let Ent::Poly { pts, closed: true, fill: false } = e {
                if !skip_layer(l) {
                    rest.push((pts.iter().map(|q| local(to(*q))).collect(), true));
                }
            }
        }
        if let Some(u) = p.sheets.iter_mut().find(|s| s.id == sid).and_then(|s| s.underlay.as_mut()) {
            u.total = (ink0 - furniture).max(0.0);
            crate::cleanup::set_rest(u, &rest);
        }
    }

    // Ends on nozzles: the nearest free port of a symbol whose outline the end is in or next to.
    let mut used: HashSet<(u32, u8)> = HashSet::new();
    let mut ends: Vec<[End; 2]> = vec![];
    for (pts, _) in &chains {
        let mut pair = [End::Free { x: pts[0][0], y: pts[0][1] }, End::Free { x: pts[pts.len() - 1][0], y: pts[pts.len() - 1][1] }];
        for (n, e) in [pts[0], pts[pts.len() - 1]].into_iter().enumerate() {
            let mut best: Option<(f64, u32, u8)> = None;
            for &id in &placed {
                let Some(it) = p.item(id) else { continue };
                let bb = crate::view::bbox(it);
                let m = 3.0;
                if e[0] < bb[0] - m || e[0] > bb[2] + m || e[1] < bb[1] - m || e[1] > bb[3] + m {
                    continue;
                }
                let Some(sy) = symbols::get(&it.sym) else { continue };
                for k in 0..sy.ports.len() as u8 {
                    if let Some((q, _)) = crate::graph::port_pos(it, k) {
                        let dd = dist(q, e);
                        // A port takes one pipe; a signal input may take several lines drawn to
                        // it exactly (a valve driven by a controller and a trip, 0.11.30).
                        if used.contains(&(id, k)) && !(sy.ports[k as usize].signal && dd < 0.5) {
                            continue;
                        }
                        if dd < 12.0 && best.is_none_or(|b| dd < b.0) {
                            best = Some((dd, id, k));
                        }
                    }
                }
            }
            if let Some((_, id, k)) = best {
                used.insert((id, k));
                pair[n] = End::Port { item: id, port: k };
            } else if let Some((id, _)) = boxes.iter().find(|(_, b)| { let m = 1.5; let inside = e[0] > b[0] - m && e[0] < b[2] + m && e[1] > b[1] - m && e[1] < b[3] + m; let edge = (e[0] - b[0]).abs().min((e[0] - b[2]).abs()).min((e[1] - b[1]).abs()).min((e[1] - b[3]).abs()) < m; inside && edge }) {
                // A pipe meeting an equipment box: a nozzle there (on the symbol's side nearest it).
                let before = symbols::get(&p.item(*id).map(|i| i.sym.clone()).unwrap_or_default()).map_or(0, |s| s.ports.len());
                if exec_op(p, Op::AddNozzle { item: *id, x: e[0], y: e[1], name: String::new() }, &mut vec![]).is_ok() {
                    rep.nozzles += 1;
                    pair[n] = End::Port { item: *id, port: before as u8 };
                    used.insert((*id, before as u8));
                }
            }
        }
        ends.push(pair);
    }
    // The lines, their corners kept as bend points. A process line with no end on a symbol starts a
    // line number of its own, its sequence counted here (asking the project for the next free one
    // for every line of a large drawing took seconds, 0.11.10).
    let mut ids: Vec<u32> = vec![];
    let mut seqs = crate::tags::Seqs::new(p, sid);
    for ((pts, kind), [a, b2]) in chains.iter().zip(ends) {
        let bends = if pts.len() > 2 { pts[1..pts.len() - 1].to_vec() } else { vec![] };
        let obj = if kind.process() && !matches!(a, End::Port { .. }) && !matches!(b2, End::Port { .. }) {
            let o = p.new_obj(LINE_CLASS, "");
            if let Some(ob) = p.obj_mut(o) {
                ob.data.insert("seq".into(), Val::Text(seqs.next()));
            }
            o
        } else {
            0
        };
        let mut o = vec![];
        if exec_op(p, Op::AddLine { line: Line { sheet: sid, kind: *kind, a, b: b2, pts: bends, obj, ..Line::default() } }, &mut o).is_ok() {
            // Its service: the drawn piece it lies along.
            let mid = [(pts[0][0] + pts[1][0]) / 2.0, (pts[0][1] + pts[1][1]) / 2.0];
            if let Some(sv) = served.iter().find(|(q, _)| q.windows(2).any(|w| to_seg(mid, w[0], w[1]).0 < 0.5)).map(|x| x.1.clone()) {
                if let Some(lo) = o.first().and_then(|id| p.line(*id)).map(|l| l.obj).filter(|x| *x != 0) {
                    if let Some(ob) = p.obj_mut(lo) {
                        ob.data.entry("service".into()).or_insert(Val::Text(crate::clip(&sv, 120)));
                    }
                }
            }
            if let Some(&id) = o.first() {
                let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
                let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
                rep.found.push((id, crate::evidence::Ev { at: [x0, y0, x1, y1], how: if kind.process() { "a drawn line".into() } else { "a drawn signal line".into() }, ..Default::default() }));
            }
            ids.push(o.first().copied().unwrap_or(0));
            created.extend(o);
        } else {
            ids.push(0);
        }
    }
    rep.lines = ids.iter().filter(|x| **x != 0).count();
    // Free ends on another line: a branch (the segments in a grid of 4 mm cells, 0.11.10).
    let mut segs: HashMap<(i64, i64), Vec<(usize, usize)>> = HashMap::new();
    for (cj, c) in chains.iter().enumerate() {
        for (k, w) in c.0.windows(2).enumerate() {
            let (x0, x1) = ((w[0][0].min(w[1][0]) - 1.5) / 4.0, (w[0][0].max(w[1][0]) + 1.5) / 4.0);
            let (y0, y1) = ((w[0][1].min(w[1][1]) - 1.5) / 4.0, (w[0][1].max(w[1][1]) + 1.5) / 4.0);
            if (x1 - x0) * (y1 - y0) > 40_000.0 {
                continue; // a segment longer than the sheet: not a pipe
            }
            for gx in x0.floor() as i64..=x1.floor() as i64 {
                for gy in y0.floor() as i64..=y1.floor() as i64 {
                    segs.entry((gx, gy)).or_default().push((cj, k));
                }
            }
        }
    }
    // Where each line is, found once (not by a search through every line of the project for each).
    let at: HashMap<u32, usize> = p.lines.iter().enumerate().map(|(i, l)| (l.id, i)).collect();
    for (ci, &id) in ids.iter().enumerate() {
        let Some(&li) = at.get(&id) else { continue };
        let mut nl = p.lines[li].clone();
        for e in [&mut nl.a, &mut nl.b] {
            let End::Free { x, y } = *e else { continue };
            let near = segs.get(&((x / 4.0).floor() as i64, (y / 4.0).floor() as i64));
            let mut cand: Vec<(usize, usize)> = near.into_iter().flatten().copied().filter(|(cj, _)| *cj != ci && ids[*cj] != 0).collect();
            cand.sort_unstable();
            // On a line when it touches it (0.11.30: within 0.8 mm, a thick line drawn to the
            // pipe's edge; 1.5 mm before); stopping just short (up to 2 mm) is not joined but said.
            let best = cand.into_iter().map(|(cj, k)| { let s = &chains[cj].0; let (dd, q) = to_seg([x, y], s[k], s[k + 1]); (dd, ids[cj], q) }).min_by(|a, b| a.0.total_cmp(&b.0));
            match best {
                Some((dd, other, q)) if dd < 0.8 => *e = End::Line { line: other, x: q[0], y: q[1] },
                Some((dd, _, _)) if dd < 2.0 => rep.doubtful += 1,
                _ => {}
            }
        }
        // Only its ends change: its kind and line number stay.
        if nl.a != nl.b {
            p.lines[li] = nl;
        }
    }
    // Valves and fittings drawn over a line: split into it.
    for &id in &placed {
        let Some(it) = p.item(id).cloned() else { continue };
        if !symbols::get(&it.sym).is_some_and(|s| s.inline) || p.lines.iter().any(|l| [&l.a, &l.b].iter().any(|e| e.item().is_some_and(|x| x.0 == id))) {
            continue;
        }
        let routes = crate::view::routes(p, sid, Some(id));
        let on = p.lines.iter().filter(|l| l.sheet == sid && l.kind.process()).find(|l| routes.get(&l.id).is_some_and(|r| r.windows(2).any(|s| to_seg([it.x, it.y], s[0], s[1]).0 < 1.5))).map(|l| l.id);
        if let Some(l) = on {
            let before: HashSet<u32> = p.lines.iter().map(|x| x.id).collect();
            if exec_op(p, Op::Split { line: l, item: id }, &mut vec![]).is_ok() {
                rep.split += 1;
                // The pieces keep the evidence of the line they were cut from.
                if let Some(e) = rep.found.iter().find(|x| x.0 == l).map(|x| x.1.clone()) {
                    let fresh: Vec<u32> = p.lines.iter().map(|x| x.id).filter(|x| !before.contains(x) || *x == l).collect();
                    for f in fresh {
                        if !rep.found.iter().any(|x| x.0 == f) {
                            rep.found.push((f, e.clone()));
                        }
                    }
                }
            }
        }
    }
    // Line numbers from the text beside each line, shared by every piece of the same number.
    let routes = crate::view::routes(p, sid, None);
    let mut by_number: BTreeMap<String, u32> = BTreeMap::new();
    for t in texts.iter().filter(|t| !t.2 && number_like(&t.1)) {
        let near = p.lines.iter().filter(|l| l.sheet == sid && l.kind.process()).filter_map(|l| routes.get(&l.id).map(|r| (l.id, r.windows(2).map(|s| to_seg(t.0, s[0], s[1]).0).fold(f64::MAX, f64::min)))).filter(|x| x.1 < 10.0).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((lid, _)) = near else { continue };
        let Some(obj) = p.line(lid).map(|l| l.obj) else { continue };
        let num = t.1.clone();
        match by_number.get(&num) {
            Some(&first) if first != obj => {
                for l in p.lines.iter_mut().filter(|l| l.obj == obj) {
                    l.obj = first;
                }
            }
            _ => {
                by_number.insert(num.clone(), obj);
                if let Some(o) = p.obj_mut(obj) {
                    o.data.insert("number".into(), Val::Text(num));
                }
            }
        }
    }
    // A piece with no number beside it takes the number of the piece across a valve or fitting.
    for _ in 0..20 {
        let mut changed = false;
        let numbered: HashSet<u32> = by_number.values().copied().collect();
        let pieces: Vec<Line> = p.lines.iter().filter(|l| l.sheet == sid && l.kind.process()).cloned().collect();
        for l in &pieces {
            if numbered.contains(&l.obj) {
                continue;
            }
            let across = [&l.a, &l.b].iter().filter_map(|e| e.item()).find_map(|(it, port)| {
                let s = symbols::get(&p.item(it)?.sym)?;
                if !s.inline {
                    return None;
                }
                let other = s.ports.iter().enumerate().find(|(k, q)| !q.signal && *k as u8 != port)?.0 as u8;
                pieces.iter().find(|m| m.id != l.id && numbered.contains(&m.obj) && [&m.a, &m.b].contains(&&End::Port { item: it, port: other })).map(|m| m.obj)
            });
            if let Some(o) = across {
                let old = l.obj;
                for x in p.lines.iter_mut().filter(|x| x.obj == old) {
                    x.obj = o;
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    rep.line_numbers = by_number.len();
    // The drawing layer (0.11.14): the page as it was drawn, every line, text, fill and picture that
    // did not become a live symbol or pipe, in its own colours and widths.
    // A DXF's or DWG's drawing layer (0.11.21): every piece as it looks in the file (colour, line
    // type, width, text placed by its alignment), on the file's own layers, but for what became
    // live: lines along pipes, the texts read as tags and line numbers, what a placed symbol covers.
    if let Some(cad) = &cad {
        use crate::cad::{HAl, PG};
        use crate::drawing::{Drawing, Geom, Shape, Style};
        let mut dr = Drawing::default();
        for l in &cad.layer_order {
            if pieces.iter().any(|x| &x.layer == l) {
                dr.layer(l);
            }
        }
        let at = |q: [f64; 2]| [(q[0] - b[0]) * k + ux, (q[1] - b[1]) * k + uy];
        let cell = |q: [f64; 2]| (q[0].floor() as i64, q[1].floor() as i64);
        type Seg = ([f64; 2], [f64; 2]);
        let mut piped: HashMap<(i64, i64), Vec<Seg>> = HashMap::new();
        for c in &chains {
            for w in c.0.windows(2) {
                let (lo, hi) = (cell([w[0][0].min(w[1][0]) - 0.5, w[0][1].min(w[1][1]) - 0.5]), cell([w[0][0].max(w[1][0]) + 0.5, w[0][1].max(w[1][1]) + 0.5]));
                if (hi.0 as i128 - lo.0 as i128 + 1) * (hi.1 as i128 - lo.1 as i128 + 1) > 200_000 {
                    continue;
                }
                for x in lo.0..=hi.0 {
                    for y in lo.1..=hi.1 {
                        piped.entry((x, y)).or_default().push((w[0], w[1]));
                    }
                }
            }
        }
        let on_pipe = |q: [f64; 2]| piped.get(&cell(q)).is_some_and(|v| v.iter().any(|(a, c)| to_seg(q, *a, *c).0 < 0.3));
        let boxes: Vec<[f64; 4]> = placed.iter().filter_map(|id| p.item(*id)).map(crate::view::bbox).collect();
        let inside = |q: [f64; 2]| boxes.iter().any(|bb| q[0] >= bb[0] - 0.5 && q[0] <= bb[2] + 0.5 && q[1] >= bb[1] - 0.5 && q[1] <= bb[3] + 0.5);
        let used: Vec<([f64; 2], &str)> = texts.iter().filter(|t| t.2).map(|t| (t.0, t.1.as_str())).collect();
        let mut shapes: Vec<Shape> = vec![];
        let model = if cad.model.is_empty() { &cad.paper } else { &cad.model };
        let converted = |src: usize| matches!(model.get(src).map(|e| &e.g), Some(crate::cad::G::Insert { name, p: at, .. }) if became.iter().any(|(n, q)| n == name && q == at));
        for pc in &pieces {
            if converted(pc.src) {
                continue;
            }
            let style = Style { stroke: pc.rgb, w: (pc.w * k) as f32, dash: pc.dash.iter().map(|v| (v * k) as f32).collect(), ..Style::default() };
            let layer = dr.layer(&pc.layer);
            let g = match &pc.g {
                PG::Line { pts, closed } => {
                    let q: Vec<[f64; 2]> = pts.iter().map(|x| at(*x)).collect();
                    if !closed && q.iter().all(|x| on_pipe(*x)) || q.iter().all(|x| inside(*x)) {
                        continue;
                    }
                    vec![(Geom::Line { p: q, closed: *closed }, style)]
                }
                PG::Fill { rings, paper } => {
                    let q: Vec<Vec<[f64; 2]>> = rings.iter().map(|r| r.iter().map(|x| at(*x)).collect()).collect();
                    if q.iter().flatten().all(|x| inside(*x)) {
                        continue;
                    }
                    let fill = if *paper { 0xFF_FFFF } else { pc.rgb };
                    q.into_iter().filter(|r| r.len() >= 3).map(|r| (Geom::Line { p: r, closed: true }, Style { fill: Some(fill), w: 0.0, dash: vec![], ..style.clone() })).collect()
                }
                PG::Circle { c, r } => {
                    let c2 = at(*c);
                    if inside([c2[0] - r * k, c2[1] - r * k]) && inside([c2[0] + r * k, c2[1] + r * k]) {
                        continue;
                    }
                    vec![(Geom::Circle { c: c2, r: r * k }, style)]
                }
                PG::Arc { c, r, a0, a1 } => {
                    let c2 = at(*c);
                    if inside([c2[0] - r * k, c2[1] - r * k]) && inside([c2[0] + r * k, c2[1] + r * k]) {
                        continue;
                    }
                    vec![(Geom::Arc { c: c2, r: r * k, a0: *a0, a1: *a1 }, style)]
                }
                PG::Text { p: tp, h: th, s: ts, rot, al, wf, fit, stroke_font } => {
                    let q = at(*tp);
                    // A text read as a tag or line number: the one at its place with its words.
                    let (sn, cs) = rot.to_radians().sin_cos();
                    let mid = [q[0] + sn * th * k / 2.0, q[1] - cs * th * k / 2.0];
                    if used.iter().any(|(u, w)| *w == ts.trim() && dist(*u, mid) < th * k * 2.0 + 1.0) {
                        continue;
                    }
                    let st = Style { stroke: pc.rgb, ta: match al { HAl::Left => 0, HAl::Center => 1, HAl::Right => 2 }, wf: *wf as f32, tw: fit.map_or(0.0, |f| (f * k) as f32), sf: *stroke_font, ..Style::default() };
                    vec![(Geom::Text { p: q, h: th * k * crate::cad::FONT_SIZE, s: ts.clone(), rot: *rot }, st)]
                }
            };
            for (g, st) in g {
                shapes.push(Shape { id: p.id(), layer, g, s: st });
            }
            if shapes.len() > crate::drawing::MAX_SHAPES {
                break;
            }
        }
        dr.shapes = shapes;
        dr.normalize();
        rep.drawn = dr.shapes.len();
        if let Some(sh) = p.sheets.iter_mut().find(|s| s.id == sid) {
            sh.drawing = crate::drawing::DrawingRef(std::sync::Arc::new(dr));
            sh.drawing_rev = crate::drawing::new_rev();
        }
        notes.push(format!("The drawing is on the sheet as {} drawing objects on its own {} layers, in its own colours, line types and widths{}.", rep.drawn, cad.layer_order.len().max(1), if only { "; nothing is converted yet" } else { "; the live symbols and pipes are on top" }));
        if !cad.skipped.is_empty() {
            notes.push(format!("Not shown: {}.", cad.skipped.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(", ")));
        }
    }
    if let Some((picture, page_pt)) = for_drawing {
        use crate::drawing::{Drawing, Geom, Shape, FILLS, LINES, PICTURES, TEXT};
        let mut dr = Drawing::default();
        let (lines_l, text_l, fills_l, pics_l) = (dr.layer(LINES), dr.layer(TEXT), dr.layer(FILLS), dr.layer(PICTURES));
        // The pipes' paths, by 1 mm cell: a line drawn along one of them became that pipe.
        let cell = |q: [f64; 2]| ((q[0]).floor() as i64, (q[1]).floor() as i64);
        type Seg = ([f64; 2], [f64; 2]);
        let mut piped: HashMap<(i64, i64), Vec<Seg>> = HashMap::new();
        for c in &chains {
            for w in c.0.windows(2) {
                let (lo, hi) = (cell([w[0][0].min(w[1][0]) - 0.5, w[0][1].min(w[1][1]) - 0.5]), cell([w[0][0].max(w[1][0]) + 0.5, w[0][1].max(w[1][1]) + 0.5]));
                if (hi.0 as i128 - lo.0 as i128 + 1) * (hi.1 as i128 - lo.1 as i128 + 1) > 200_000 {
                    continue;
                }
                for x in lo.0..=hi.0 {
                    for y in lo.1..=hi.1 {
                        piped.entry((x, y)).or_default().push((w[0], w[1]));
                    }
                }
            }
        }
        let on_pipe = |q: [f64; 2]| piped.get(&cell(q)).is_some_and(|v| v.iter().any(|(a, b)| to_seg(q, *a, *b).0 < 0.3));
        let used: HashSet<usize> = texts.iter().enumerate().filter(|(_, t)| t.2).map(|(i, _)| i).collect();
        let scaled = |mut st: crate::drawing::Style| {
            st.w *= k as f32;
            st.dash.iter_mut().for_each(|v| *v *= k as f32);
            st.tw *= k as f32;
            st
        };
        let mut shapes: Vec<Shape> = vec![];
        let mut ti = 0;
        let add = |p: &mut Project, e: &Ent, layer: &str, st: crate::drawing::Style, piped_too: bool, shapes: &mut Vec<Shape>| match e {
            Ent::Poly { pts, closed, fill } => {
                let q: Vec<[f64; 2]> = pts.iter().map(|x| to(*x)).collect();
                if q.len() < 2 || (piped_too && !closed && !skip_layer(layer) && q.iter().all(|x| on_pipe(*x))) {
                    return;
                }
                shapes.push(Shape { id: p.id(), layer: if *fill { fills_l } else { lines_l }, g: Geom::Line { p: q, closed: *closed || *fill }, s: scaled(st) });
            }
            Ent::Text { p: at, h, s, rot, .. } => shapes.push(Shape { id: p.id(), layer: text_l, g: Geom::Text { p: to(*at), h: h * d.mm * k, s: s.clone(), rot: -rot }, s: scaled(st) }),
            _ => {}
        };
        for (i, e) in d.ents.iter().enumerate() {
            if let Ent::Text { .. } = e {
                let skip = used.contains(&ti);
                ti += 1;
                if skip {
                    continue;
                }
            }
            add(p, e, d.layers.get(i).map_or("", |s| s.as_str()), d.style(i), true, &mut shapes);
        }
        for (e, l, st) in &d.aside {
            add(p, e, l, st.clone(), false, &mut shapes);
        }
        // Its pictures (logos, stamps), cut from the page's picture.
        for (b, src) in d.pictures.iter().zip(crate::pdfin::crop_pictures(&picture, page_pt, &d.pictures)) {
            if let Some(src) = src {
                let (a, z) = (to([b[0], b[3]]), to([b[2], b[1]]));
                shapes.push(Shape { id: p.id(), layer: pics_l, g: Geom::Image { x: a[0].min(z[0]), y: a[1].min(z[1]), w: (z[0] - a[0]).abs(), h: (z[1] - a[1]).abs(), src: src.trim_start_matches(crate::model::IMAGE).to_string() }, s: Default::default() });
            }
        }
        dr.shapes = shapes;
        dr.normalize();
        rep.drawn = dr.shapes.len();
        if let Some(sh) = p.sheets.iter_mut().find(|s| s.id == sid) {
            sh.drawing = crate::drawing::DrawingRef(std::sync::Arc::new(dr));
            sh.drawing_rev = crate::drawing::new_rev();
        }
        notes.push(format!("The page is on the sheet as {} drawing objects{}: its lines, text, fills and pictures, each one editable; the live symbols and pipes are on top.", rep.drawn, if look == Look::Both { ", its picture faintly behind" } else { "" }));
    }
    // Line-number objects left with no line go.
    let in_use: BTreeSet<u32> = p.lines.iter().map(|l| l.obj).collect();
    p.objects.retain(|o| o.class != LINE_CLASS || in_use.contains(&o.id));
    rep.open_ends = p.lines.iter().filter(|l| l.sheet == sid).flat_map(|l| [&l.a, &l.b]).filter(|e| matches!(e, End::Free { .. })).count();
    if rep.kept > 0 {
        notes.push(format!("{} symbols were left as drawing, as the review said.", rep.kept));
    }
    if rep.doubtful > 0 {
        notes.push(format!("{} line ends were left apart though they may be meant to join (a short gap no line crosses, or an end stopping just short of a line): check them; Sheets › Convert › Join Ends joins them.", rep.doubtful));
    }
    if again > 0 {
        notes.push(format!("{again} symbols carry a tag the project has on the same kind of symbol: shown as the same thing again, not a new one."));
    }
    if !clashed.is_empty() {
        let n = clashed.len();
        clashed.truncate(8);
        notes.push(format!("{n} tags are already used in the project and were left off (tag them by hand): {}{}.", clashed.join(", "), if n > 8 { "…" } else { "" }));
    }
    if !rep.left_out.is_empty() {
        notes.push(format!("Left out: {}.", rep.left_out.iter().map(|(b, n)| format!("{n} × {b}")).collect::<Vec<_>>().join(", ")));
    }
    rep.notes = notes;
    Ok(rep)
}

/// The chains that form closed rings on their own: every end meets exactly one other end (within
/// 0.5 mm), a ring of at most 16 pieces. A pipe never comes back to where it began.
fn closed_rings(chains: &[(Vec<[f64; 2]>, Kind)]) -> HashSet<usize> {
    let key = |p: [f64; 2]| ((p[0] / 0.5).round() as i64, (p[1] / 0.5).round() as i64);
    let mut at: HashMap<(i64, i64), Vec<(usize, bool)>> = HashMap::new();
    for (i, c) in chains.iter().enumerate() {
        at.entry(key(c.0[0])).or_default().push((i, true));
        at.entry(key(c.0[c.0.len() - 1])).or_default().push((i, false));
    }
    // The other ends at an end (its cell and the cells beside it, within 0.5 mm).
    let others = |i: usize, own_first: bool, p: [f64; 2]| -> Vec<(usize, bool)> {
        let (x, y) = key(p);
        let mut v: Vec<(usize, bool)> = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy)))).filter_map(|q| at.get(&q)).flatten().copied().filter(|(j, first)| { let c = &chains[*j].0; let e = if *first { c[0] } else { c[c.len() - 1] }; dist(e, p) <= 0.5 && !(*j == i && *first == own_first) }).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let mut out = HashSet::new();
    let mut seen = HashSet::new();
    for start in 0..chains.len() {
        if seen.contains(&start) {
            continue;
        }
        // Walk the ring from this chain's last end; it must come back to its first.
        let mut ring = vec![start];
        let mut cur = start;
        let mut tip = chains[start].0[chains[start].0.len() - 1];
        let mut tip_first = false;
        let ok = loop {
            let o = others(cur, tip_first, tip);
            if o.len() != 1 || ring.len() > 16 {
                break false;
            }
            let (j, first) = o[0];
            if j == start {
                break first && others(start, true, chains[start].0[0]).len() == 1;
            }
            if ring.contains(&j) {
                break false;
            }
            ring.push(j);
            cur = j;
            let c = &chains[j].0;
            tip = if first { c[c.len() - 1] } else { c[0] };
            tip_first = !first;
        };
        if ok && (ring.len() >= 2 || chains[start].0.len() >= 4) {
            seen.extend(ring.iter().copied());
            out.extend(ring);
        }
    }
    out
}

/// What the engineer decided about the symbols a conversion proposed (0.12.1), by each one's
/// key (its file or page, block and place: `Ev::key`): left as drawing, or placed as another
/// symbol, or with another tag. Applied during the conversion, so a symbol left as drawing is
/// drawn as it was, not removed.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Decisions {
    pub reject: BTreeSet<String>,
    pub sym: BTreeMap<String, String>,
    pub tag: BTreeMap<String, String>,
}

thread_local! {
    static DECIDE: std::cell::RefCell<Decisions> = std::cell::RefCell::new(Decisions::default());
}

/// Runs `f` with these decisions applied to the conversions it makes (on this thread).
pub fn with_decisions<T>(d: &Decisions, f: impl FnOnce() -> T) -> T {
    let before = DECIDE.with(|x| x.replace(d.clone()));
    let out = f();
    DECIDE.with(|x| *x.borrow_mut() = before);
    out
}

/// One symbol a conversion proposes, for review.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Proposed {
    pub key: String,
    pub id: u32,
    pub sheet: String,
    pub sym: String,
    pub name: String,
    pub tag: String,
    pub how: String,
    pub tag_how: String,
    pub x: f64,
    pub y: f64,
    /// Why to look at it (empty: nothing to doubt): no tag, recognised by its shape, its tag
    /// from text beside it.
    pub doubt: String,
}

/// A conversion worked out but not made: what it would place, for review (0.12.1).
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Proposal {
    /// The project as it was (its next id): the reviewed conversion goes in only onto it.
    pub base: u32,
    pub symbols: Vec<Proposed>,
    pub lines: usize,
    pub sheets: usize,
    pub notes: Vec<String>,
}

/// What a conversion (`Op::ConvertDxf` or `Op::ConvertMany`) would place in `p`, made on a copy.
pub fn propose(p: &Project, op: Op) -> Result<Proposal, String> {
    let (q, created) = crate::doc::Doc::run(p, op)?;
    let made: HashSet<u32> = created.iter().copied().collect();
    let rep = last_report().unwrap_or_default();
    let mut symbols: Vec<Proposed> = q
        .items
        .iter()
        .filter(|i| made.contains(&i.id))
        .filter_map(|i| {
            let e = q.evidence.get(&i.id)?;
            let s = symbols::get(&i.sym)?;
            let tag = q.tag_of(i).to_string();
            let wants = s.cat.equipment() || matches!(s.cat, crate::symbols::Cat::Valve | crate::symbols::Cat::Control | crate::symbols::Cat::Instrument | crate::symbols::Cat::Primary);
            let doubt = if tag.is_empty() && wants {
                "no tag"
            } else if e.how.starts_with("a shape") {
                "recognised by its shape"
            } else if e.tag.starts_with("the text") {
                "tag from the text beside it"
            } else {
                ""
            };
            Some(Proposed { key: e.key.clone(), id: i.id, sheet: q.sheet(i.sheet).map_or(String::new(), |x| x.number.clone()), sym: i.base_key(), name: s.name.to_string(), tag, how: e.how.clone(), tag_how: e.tag.clone(), x: i.x, y: i.y, doubt: doubt.into() })
        })
        .collect();
    symbols.sort_by(|a, b| (a.doubt.is_empty(), &a.sheet, &a.tag, a.id).cmp(&(b.doubt.is_empty(), &b.sheet, &b.tag, b.id)));
    Ok(Proposal { base: p.next, lines: q.lines.iter().filter(|l| made.contains(&l.id)).count(), sheets: rep.sheets.len(), symbols, notes: rep.notes })
}

/// The off-page connectors left unpaired, or paired with lines that disagree, said (the first
/// ten), so they can be checked (Checks lists them too).
fn offpage_notes(notes: &mut Vec<String>, why: &[String]) {
    if why.is_empty() {
        return;
    }
    let more = if why.len() > 10 { format!(" (and {} more)", why.len() - 10) } else { String::new() };
    notes.push(format!("{} off-page connectors to check: {}{more}.", why.len(), why.iter().take(10).cloned().collect::<Vec<_>>().join("; ")));
}

/// The sheets a connector's words name: a sheet whose number (letters and digits only, at least
/// five) ends with the words', or the words end with it ("TO DS-PID-2002" names PID-2002).
pub(crate) fn sheets_named(p: &Project, label: &str) -> Vec<u32> {
    let norm = |s: &str| s.to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let l = norm(label);
    if l.len() < 5 {
        return vec![];
    }
    p.sheets.iter().map(|s| (s.id, norm(&s.number))).filter(|s| s.1.len() >= 5 && (s.1.ends_with(&l) || l.ends_with(s.1.as_str()))).map(|x| x.0).collect()
}

/// Off-page connectors placed on converted pages, paired with their partners: a connector whose
/// words name another sheet goes with the one on that sheet whose words name this one, only when
/// each is the other's one candidate (0.11.31; two candidates: the one with the same line number,
/// else neither, never the nearest). Returns the pairs made and, for each connector left, why.
fn pair_offpage(p: &mut Project, conns: &[(u32, String)]) -> (usize, Vec<String>) {
    let net = crate::graph::Net::new(p);
    let number = |id: u32| net.on_port(id, 0).first().and_then(|x| net.numbers.get(&x.0).cloned()).unwrap_or_default();
    let sheet_no = |s: u32| p.sheet(s).map_or(String::new(), |x| x.number.clone());
    // (connector, its sheet, the sheet it names, its line number, its words)
    let info: Vec<(u32, u32, Option<u32>, String, String)> = conns
        .iter()
        .filter(|(_, label)| !label.trim().is_empty())
        .filter_map(|(id, label)| {
            let it = p.item(*id)?;
            let named = sheets_named(p, label);
            Some((*id, it.sheet, (named.len() == 1).then(|| named[0]), number(*id), label.clone()))
        })
        .collect();
    let cands = |a: &(u32, u32, Option<u32>, String, String)| -> Vec<u32> {
        let Some(ta) = a.2.filter(|t| *t != a.1) else { return vec![] };
        let all: Vec<&(u32, u32, Option<u32>, String, String)> = info.iter().filter(|b| b.0 != a.0 && b.1 == ta && b.2 == Some(a.1)).collect();
        if all.len() > 1 && !a.3.is_empty() {
            let same: Vec<u32> = all.iter().filter(|b| b.3 == a.3).map(|b| b.0).collect();
            if same.len() == 1 {
                return same;
            }
        }
        all.iter().map(|b| b.0).collect()
    };
    let mut used: HashSet<u32> = HashSet::new();
    let mut pairs: Vec<(u32, u32)> = vec![];
    let mut why: Vec<String> = vec![];
    for a in &info {
        if used.contains(&a.0) {
            continue;
        }
        let ca = cands(a);
        let sa = sheet_no(a.1);
        match (a.2, ca.len()) {
            (None, _) => {
                let named = sheets_named(p, &a.4);
                why.push(if named.len() > 1 { format!("{sa}: the connector \"{}\" names more than one sheet", a.4) } else { format!("{sa}: the connector \"{}\" names no sheet in the project", a.4) });
            }
            (Some(_), 0) => why.push(format!("{sa}: no connector on {} names this sheet back for \"{}\"", sheet_no(a.2.unwrap_or(0)), a.4)),
            (Some(t), 1) => {
                let b = ca[0];
                let back = info.iter().find(|x| x.0 == b).map(cands).unwrap_or_default();
                if back == vec![a.0] && !used.contains(&b) {
                    used.insert(a.0);
                    used.insert(b);
                    pairs.push((a.0, b));
                } else if !used.contains(&b) {
                    why.push(format!("{sa}: more than one connector on this sheet names {} as \"{}\" does: pair them by hand", sheet_no(t), a.4));
                }
            }
            (Some(t), n) => why.push(format!("{sa}: {n} connectors on {} name this sheet for \"{}\": pair it by hand", sheet_no(t), a.4)),
        }
    }
    // Gathered before linking (the network reads the project as it is now).
    let todo: Vec<(u32, u32, String, String, String, String)> = pairs.iter().map(|&(a, b)| (a, b, number(a), number(b), sheet_no(p.item(a).map_or(0, |x| x.sheet)), sheet_no(p.item(b).map_or(0, |x| x.sheet)))).collect();
    drop(net);
    let mut made = 0;
    for (a, b, na, nb, sa, sb) in todo {
        if exec_op(p, Op::Link { a, b }, &mut vec![]).is_ok() {
            made += 1;
            if !na.is_empty() && !nb.is_empty() && na != nb {
                why.push(format!("{sa} and {sb}: paired by the sheets they name, but their lines are numbered {na} and {nb}"));
            }
        }
    }
    why.sort();
    why.dedup();
    (made, why)
}

/// The next free sheet number for a converted drawing.
fn next_number(p: &Project) -> String {
    (1..).map(|n| format!("CNV-{n:03}")).find(|n| !p.sheets.iter().any(|s| s.number.eq_ignore_ascii_case(n))).unwrap_or_else(|| "CNV".into())
}

/// A tag read from the old drawing behind a sheet that the project does not have yet, with the
/// symbol it most likely is and where to put it.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Place {
    pub tag: String,
    pub sym: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
}

/// The symbol a tag's letters suggest: a symbol with that tag prefix, else an ISA instrument
/// (a control valve when the letters end in V).
pub(crate) fn sym_for(tag: &str) -> Option<&'static str> {
    let (letters, _, _) = crate::tags::split(tag);
    let l = letters.trim_end_matches(['-', '_', ' ']).to_uppercase();
    if l.is_empty() {
        return None;
    }
    if let Some(s) = symbols::all().iter().filter(|s| s.prefix.eq_ignore_ascii_case(&l)).min_by_key(|s| (s.rare, s.cat.instrument())) {
        return Some(s.key);
    }
    let isa = (2..=5).contains(&l.len()) && l.chars().all(|c| c.is_ascii_uppercase());
    isa.then_some(if l.ends_with('V') { "cv_pneu" } else { "inst_field" })
}

/// The tags in a sheet's old drawing (its underlay) not yet in the project: texts that look like
/// tags, and an instrument bubble's letters over its number joined. Each at its text (a bubble's
/// at its middle), with the symbol its letters suggest. A picture has no text to read.
pub fn to_place(p: &Project, sheet: u32) -> Vec<Place> {
    let Some(u) = p.sheets.iter().find(|s| s.id == sheet).and_then(|s| s.underlay.as_ref()) else { return vec![] };
    let texts: Vec<([f64; 2], f64, String)> = u.prims().into_iter().filter_map(|x| match x { symbols::Prim::Text { p, h, s, .. } => Some((p, h, s.trim().to_string())), _ => None }).collect();
    let have: HashSet<String> = p.objects.iter().map(|o| o.tag.to_uppercase()).filter(|t| !t.is_empty()).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut used = vec![false; texts.len()];
    let mut out = vec![];
    let mut push = |tag: String, at: [f64; 2], out: &mut Vec<Place>| {
        if have.contains(&tag) || !seen.insert(tag.clone()) {
            return;
        }
        if let Some(k) = sym_for(&tag) {
            let name = symbols::get(k).map(|s| s.name.to_string()).unwrap_or_default();
            out.push(Place { tag, sym: k.into(), name, x: at[0], y: at[1] });
        }
    };
    // Letters over a number (y down: the number below).
    for (i, a) in texts.iter().enumerate() {
        if !((1..=5).contains(&a.2.len()) && a.2.chars().all(|c| c.is_ascii_alphabetic())) {
            continue;
        }
        let below = texts.iter().enumerate().filter(|(j, b)| *j != i && !used[*j] && b.2.chars().next().is_some_and(|c| c.is_ascii_digit()) && b.2.len() <= 8 && b.2.chars().all(|c| c.is_ascii_alphanumeric()) && b.0[1] > a.0[1] && b.0[1] - a.0[1] < 2.5 * a.1.max(1.0) && (b.0[0] - a.0[0]).abs() < 1.5 * a.1.max(1.0)).min_by(|x, y| dist(x.1 .0, a.0).total_cmp(&dist(y.1 .0, a.0)));
        if let Some((j, b)) = below {
            used[i] = true;
            used[j] = true;
            push(format!("{}-{}", a.2.to_uppercase(), b.2), [(a.0[0] + b.0[0]) / 2.0, (a.0[1] + b.0[1]) / 2.0], &mut out);
        }
    }
    for (i, t) in texts.iter().enumerate() {
        if !used[i] && tag_like(&t.2) {
            push(t.2.replace(' ', "-").to_uppercase(), t.0, &mut out);
        }
    }
    out.sort_by(|a, b| { let (x, y) = (crate::tags::split(&a.tag), crate::tags::split(&b.tag)); x.0.cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)) });
    out
}

/// Places the tags `to_place` finds on a sheet (only those named; none named: all of them).
pub fn place_tags(p: &mut Project, sheet: u32, tags: &[String], created: &mut Vec<u32>) -> Result<usize, String> {
    let want: HashSet<String> = tags.iter().map(|t| t.to_uppercase()).collect();
    let mut n = 0;
    for pl in to_place(p, sheet).into_iter().filter(|x| want.is_empty() || want.contains(&x.tag)) {
        let item = Item { sheet, sym: pl.sym, x: pl.x, y: pl.y, ..Item::default() };
        exec_op(p, Op::AddItem { item, on: None, tag: pl.tag, obj: None }, created)?;
        n += 1;
    }
    if n == 0 {
        return Err("No tags to place: the old drawing behind this sheet has no tags the project lacks.".into());
    }
    Ok(n)
}

/// The block → symbol choices a scan suggests.
pub fn suggested(s: &Scan) -> BTreeMap<String, String> {
    s.blocks.iter().filter(|b| !b.sym.is_empty()).map(|b| (b.block.clone(), b.sym.clone())).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::doc::Doc;

    /// 0.12.1: a conversion reviewed before it goes in: proposed on a copy (the project as it was),
    /// then made with the decisions: a symbol left as drawing is drawn as it was, a tag and a
    /// symbol changed as typed, all one undo step; refused onto a project changed since.
    #[test]
    fn a_conversion_is_reviewed_before_it_goes_in() {
        let pump = crate::examples::get("pump").unwrap();
        let text = crate::dxf::write(&pump, &pump.sheets[0]);
        let s = scan(&text).unwrap();
        let op = || Op::ConvertDxf { text: text.clone(), name: "PID-100.dxf".into(), map: suggested(&s), pages: None, look: Look::Drawing };
        let mut d = Doc::new(Project::new());
        let before = d.p.clone();
        let pr = propose(&d.p, op()).unwrap();
        assert_eq!(d.p, before, "proposing changes nothing");
        assert!(pr.symbols.len() >= 15 && pr.symbols.iter().all(|x| !x.key.is_empty()) && pr.base == d.p.next, "{}", pr.symbols.len());
        let keys: std::collections::HashSet<&String> = pr.symbols.iter().map(|x| &x.key).collect();
        assert_eq!(keys.len(), pr.symbols.len(), "each proposal has its own key");
        let gate = pr.symbols.iter().find(|x| x.sym == "gate" && !x.tag.is_empty()).unwrap().clone();
        let other = pr.symbols.iter().find(|x| x.sym == "gate" && x.key != gate.key && !x.tag.is_empty()).unwrap().clone();
        let check = pr.symbols.iter().find(|x| x.sym == "check").unwrap().clone();
        let mut dec = Decisions::default();
        dec.reject.insert(gate.key.clone());
        dec.tag.insert(other.key.clone(), "hv-999".into());
        dec.sym.insert(check.key.clone(), "nonslam".into());
        // Onto a project changed since: refused.
        let mut changed = d.p.clone();
        changed.next += 1;
        assert!(Doc::run(&changed, Op::ConvertReviewed { convert: Box::new(op()), decisions: dec.clone(), base: pr.base }).unwrap_err().contains("changed since"));
        let shapes_plain = { let mut q = Doc::new(Project::new()); q.apply(op()).unwrap(); q.p.sheets.iter().map(|x| x.drawing.0.shapes.len()).sum::<usize>() };
        d.apply(Op::ConvertReviewed { convert: Box::new(op()), decisions: dec, base: pr.base }).unwrap();
        let tags: Vec<String> = d.p.items.iter().map(|i| d.p.tag_of(i).to_string()).collect();
        assert!(!tags.contains(&gate.tag), "left as drawing: no symbol");
        assert!(tags.contains(&"HV-999".to_string()) && !tags.contains(&other.tag), "retagged");
        assert!(d.p.items.iter().any(|i| i.base_key() == "nonslam"), "another symbol");
        assert_eq!(d.p.items.len(), pr.symbols.len() - 1);
        let shapes: usize = d.p.sheets.iter().map(|x| x.drawing.0.shapes.len()).sum();
        assert!(shapes > shapes_plain, "the valve left as drawing is drawn: {shapes} vs {shapes_plain}");
        assert!(last_report().unwrap().notes.iter().any(|n| n.contains("left as drawing")));
        d.undo();
        assert_eq!(d.p, before, "one undo step");
    }

    /// 0.11.30: line pieces join only when they touch or a line crosses the gap between them;
    /// two branch ends meeting on a pipe stay two branches; a junction dot joins lines crossing at it.
    #[test]
    fn pieces_join_only_on_evidence() {
        let ch = |v: &[[f64; 2]]| (v.to_vec(), Kind::Major);
        // Touching pieces of one line: joined.
        let mut c = vec![ch(&[[0.0, 0.0], [50.0, 0.0]]), ch(&[[50.0, 0.0], [100.0, 0.0]])];
        assert_eq!(join_gaps(&mut c, 4.0), (1, 0));
        assert_eq!(c.len(), 1);
        // A 3 mm gap with nothing in it: left apart, and said.
        let mut c = vec![ch(&[[0.0, 0.0], [48.5, 0.0]]), ch(&[[51.5, 0.0], [100.0, 0.0]])];
        assert_eq!(join_gaps(&mut c, 4.0), (0, 1));
        assert_eq!(c.len(), 2);
        // The same gap with a pipe crossing it (a break to show the crossing): joined, the
        // crossing pipe left alone.
        let mut c = vec![ch(&[[0.0, 0.0], [48.5, 0.0]]), ch(&[[51.5, 0.0], [100.0, 0.0]]), ch(&[[50.0, -40.0], [50.0, 40.0]])];
        assert_eq!(join_gaps(&mut c, 4.0), (1, 0));
        assert_eq!(c.len(), 2);
        // Two branches meeting on a pipe's side, from either side: not one straight line.
        let mut c = vec![ch(&[[0.0, 0.0], [100.0, 0.0]]), ch(&[[50.0, -40.0], [50.0, 0.0]]), ch(&[[50.0, 0.0], [50.0, 40.0]])];
        assert_eq!(join_gaps(&mut c, 4.0), (0, 0));
        assert_eq!(c.len(), 3);
        // A dot where two pipes cross: one is cut there, its two pieces ending on the other.
        let mut c = vec![ch(&[[0.0, 0.0], [100.0, 0.0]]), ch(&[[50.0, -40.0], [50.0, 40.0]])];
        assert_eq!(split_at_dots(&mut c, &[[50.0, 0.0]]), 1);
        assert_eq!(c.len(), 3);
        assert!(c.iter().filter(|x| x.0.iter().any(|q| dist(*q, [50.0, 0.0]) < 1e-9)).count() == 2 && c[0].0 == vec![[0.0, 0.0], [100.0, 0.0]], "{c:?}");
        // A dot on one pipe only, or none at a crossing: nothing cut.
        let mut c = vec![ch(&[[0.0, 0.0], [100.0, 0.0]]), ch(&[[50.0, -40.0], [50.0, 40.0]])];
        assert_eq!(split_at_dots(&mut c, &[[20.0, 0.0]]), 0);
        assert_eq!(c.len(), 2);
    }

    /// 0.11.30: a junction dot is drawn where two lines branch from a line at one point, written
    /// to DXF as a filled donut, and read back as a filled mark (a plain tee has no dot).
    #[test]
    fn junction_dots_are_drawn_written_and_read() {
        let (_, _, p) = crate::bench::hard_cases().into_iter().find(|c| c.0 == "junction").unwrap();
        let s = &p.sheets[0];
        let net = crate::graph::Net::new(&p);
        let v = crate::view::sheet(&p, s, &net, &crate::hydraulics::all(&p, &net));
        let dots: Vec<&crate::symbols::Prim> = v.lines.iter().flat_map(|l| &l.marks).filter(|m| matches!(m, crate::symbols::Prim::Circle { fill: true, .. })).collect();
        assert_eq!(dots.len(), 1, "one dot at the junction");
        let (_, _, tee) = crate::bench::hard_cases().into_iter().find(|c| c.0 == "tee").unwrap();
        let nt = crate::graph::Net::new(&tee);
        let vt = crate::view::sheet(&tee, &tee.sheets[0], &nt, &crate::hydraulics::all(&tee, &nt));
        assert!(!vt.lines.iter().flat_map(|l| &l.marks).any(|m| matches!(m, crate::symbols::Prim::Circle { fill: true, .. })), "no dot at a tee");
        let text = crate::dxf::write(&p, s);
        let (d, _) = dxfin::load(&text).unwrap();
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Poly { closed: true, fill: true, pts } if pts.len() >= 6)), "the donut comes back filled");
    }

    /// A set of drawings converted together (0.11.24): each on its own sheet, a broken one reported
    /// and the rest converted, the same drawing twice said, all undone as one.
    #[test]
    fn a_set_of_drawings_converts_together() {
        let pump = crate::examples::get("pump").unwrap();
        let comp = crate::examples::get("compressor").unwrap();
        let files = vec![
            ("PID-100.dxf".to_string(), crate::dxf::write(&pump, &pump.sheets[0])),
            ("PID-200.dxf".to_string(), crate::dxf::write(&comp, &comp.sheets[0])),
            ("broken.dxf".to_string(), "not a drawing".to_string()),
            ("PID-100 copy.dxf".to_string(), crate::dxf::write(&pump, &pump.sheets[0])),
        ];
        let s = scan_many(&files[..2]).unwrap();
        assert!(s.blocks.iter().any(|b| b.block == "SYM_PUMP_CENT") && s.blocks.iter().any(|b| b.block == "SYM_COMP_CENT"), "{:?}", s.blocks);
        let mut d = Doc::new(Project::new());
        d.apply(Op::ConvertMany { files: files.clone(), map: suggested(&s), look: Look::Drawing }).unwrap();
        let r = last_report().unwrap();
        assert_eq!(r.files.len(), 4);
        assert_eq!(r.files.iter().filter(|f| f.error.is_empty()).count(), 3);
        assert!(!r.files[2].error.is_empty());
        assert_eq!(d.p.sheets.len(), 3, "one sheet a drawing converted, the new project's blank sheet gone");
        assert!(r.files[0].symbols >= 15 && r.files[1].symbols >= 15);
        assert!(r.notes.iter().any(|n| n.contains("same drawing number")), "{:?}", r.notes);
        assert!(r.notes.iter().any(|n| n.starts_with("broken.dxf: not converted")));
        d.undo();
        assert_eq!(d.p.sheets.len(), 1, "undone as one");
        // Nothing readable: an error, nothing changed.
        let mut q = Project::new();
        assert!(convert_many(&mut q, &files[2..3], &BTreeMap::new(), Look::Drawing, &mut vec![]).is_err());
        assert!(convert_many(&mut q, &[], &BTreeMap::new(), Look::Drawing, &mut vec![]).is_err());
    }

    /// A block P&ID drawn without blocks (0.11.22): loose outlines read as valves, a check valve, a
    /// relief valve, tie-ins and equipment, the lines' services from the drawing's own legend.
    #[test]
    fn a_drawing_without_blocks_comes_in_live() {
        let mut e = String::new();
        let mut poly = |layer: &str, col: i32, pts: &[[f64; 2]], closed: bool| {
            e += &format!("0\nLWPOLYLINE\n8\n{layer}\n62\n{col}\n90\n{}\n70\n{}\n", pts.len(), closed as i32);
            for q in pts {
                e += &format!("10\n{}\n20\n{}\n", q[0], q[1]);
            }
        };
        let mut text = String::new();
        let mut t = |s: &str, x: f64, y: f64, h: f64| text += &format!("0\nTEXT\n8\nTEXT\n62\n7\n10\n{x}\n20\n{y}\n40\n{h}\n1\n{s}\n72\n1\n11\n{x}\n21\n{y}\n");
        // A process line (red) through a control valve: a crossed bow tie, a stem and a dome.
        poly("PROC", 1, &[[20.0, 100.0], [77.4, 100.0]], false);
        poly("PROC", 1, &[[82.6, 100.0], [160.0, 100.0]], false);
        poly("EQ", 7, &[[77.4, 98.2], [77.4, 101.8], [82.6, 98.2], [82.6, 101.8]], true);
        poly("EQ", 7, &[[80.0, 100.0], [80.0, 104.5]], false);
        poly("EQ", 7, &[[77.8, 104.5], [78.4, 105.9], [80.0, 106.4], [81.6, 105.9], [82.2, 104.5]], true);
        t("TCV-1201", 80.0, 95.0, 1.8);
        // A check valve: a small box with a filled triangle pointing right.
        poly("EQ", 7, &[[118.0, 98.3], [118.0, 101.7], [122.0, 101.7], [122.0, 98.3]], true);
        let solid = "0\nSOLID\n8\nEQ\n10\n118.0\n20\n98.3\n11\n118.0\n21\n101.7\n12\n122.0\n22\n100.0\n13\n122.0\n23\n100.0\n";
        // A relief valve: two triangles at a right angle, a spring up.
        poly("EQ", 7, &[[138.2, 96.5], [141.8, 96.5], [140.0, 100.0]], true);
        poly("EQ", 7, &[[143.5, 98.2], [143.5, 101.8], [140.0, 100.0]], true);
        poly("EQ", 7, &[[140.0, 100.0], [140.0, 101.5], [138.8, 102.2], [141.2, 103.0], [138.8, 103.8], [141.2, 104.6], [140.0, 105.2]], false);
        t("PSV-1202", 140.0, 108.0, 1.8);
        // An orifice plate: two short bars across the line, close together.
        poly("EQ", 7, &[[99.3, 97.8], [99.3, 102.2]], false);
        poly("EQ", 7, &[[100.7, 97.8], [100.7, 102.2]], false);
        // Its flow element's bubble above it (letters over number): the plate takes FE, the bubble FT.
        let circle = "0\nCIRCLE\n8\nINST\n62\n7\n10\n100.0\n20\n114.0\n40\n5.0\n";
        t("FE", 100.0, 115.2, 2.0);
        t("1203", 100.0, 112.0, 2.0);
        // A pipe from the cooler's box (below): a nozzle where it meets the box.
        poly("PROC", 1, &[[140.0, 45.0], [180.0, 45.0]], false);
        poly("PROC", 1, &[[34.0, 80.0], [34.0, 92.0]], false);
        // Where the line leaves: an arrow box with its words, and a tie-in box with its number.
        poly("TIE", 1, &[[160.0, 96.0], [196.0, 96.0], [200.0, 100.0], [196.0, 104.0], [160.0, 104.0]], true);
        t("TO FLARE HEADER", 178.0, 99.0, 1.4);
        poly("TIE", 1, &[[2.0, 96.0], [20.0, 96.0], [20.0, 104.0], [2.0, 104.0]], true);
        t("TP-0101", 11.0, 99.5, 1.4);
        // Equipment drawn as a labelled box, a still-to-be-numbered tag in it.
        poly("EQ", 7, &[[30.0, 10.0], [140.0, 10.0], [140.0, 80.0], [30.0, 80.0]], true);
        t("LUBE OIL COOLER", 85.0, 58.0, 2.2);
        t("EX-XXXX-XX", 85.0, 53.0, 2.0);
        // A compressor's seals drawn as a labelled box (0.11.25).
        poly("EQ", 7, &[[160.0, 10.0], [200.0, 10.0], [200.0, 30.0], [160.0, 30.0]], true);
        t("DRY GAS SEALS", 180.0, 22.0, 2.0);
        // The legend: red is process gas.
        t("LEGEND", 220.0, 150.0, 2.5);
        poly("LEG", 1, &[[220.0, 140.0], [235.0, 140.0]], false);
        let mut leg = String::new();
        leg += "0\nTEXT\n8\nTEXT\n62\n7\n10\n240\n20\n139.5\n40\n1.5\n1\nPROCESS GAS (TEST)\n";
        let dxf = format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{e}{solid}{circle}{text}{leg}0\nENDSEC\n0\nEOF\n");
        let mut p = Project::new();
        let r = convert_as(&mut p, &dxf, "block.dxf", &suggested(&scan(&dxf).unwrap()), None, Look::Drawing, &mut vec![]).unwrap();
        let syms: Vec<(String, String)> = p.items.iter().filter(|i| i.sheet == r.sheet).map(|i| (i.base_key(), p.tag_of(i).to_string())).collect();
        let has = |k: &str, tag: &str| syms.iter().any(|(s, t)| s == k && (tag.is_empty() || t == tag));
        assert!(has("cv_pneu", "TCV-1201"), "a crossed bow tie with a dome is a control valve: {syms:?}");
        assert!(has("check", "") && has("psv", "PSV-1202") && has("offpage", "") && has("tiein", "TP-0101"), "{syms:?}");
        assert!(has("hx_fixed", "EX-XXXX-XX"), "a labelled box is the equipment its words name, its tag kept to be numbered: {syms:?}");
        assert!(has("machine_aux", ""), "a box of seals is the machine's seal system: {syms:?}");
        let cooler = p.items.iter().find(|i| i.base_key() == "hx_fixed").unwrap();
        assert!(cooler.scale > 1.5, "sized to its box: {}", cooler.scale);
        assert!(has("orifice", "FE-1203"), "two bars across a line are an orifice plate, the FE bubble's tag its own: {syms:?}");
        assert!(syms.iter().any(|(s, t)| s != "orifice" && t == "FT-1203"), "the bubble is the transmitter: {syms:?}");
        assert!(r.notes.iter().any(|n| n.contains("orifice plates took")), "{:?}", r.notes);
        assert_eq!(r.nozzles, 1, "a nozzle only where no connection of the symbol is near the pipe's end");
        assert_eq!(p.lines.iter().filter(|l| [&l.a, &l.b].iter().any(|e| e.item().is_some_and(|x| x.0 == cooler.id))).count(), 2);
        assert!(p.lines.iter().any(|l| [&l.a, &l.b].iter().any(|e| e.item().is_some_and(|x| x.0 == cooler.id))), "the pipe ends on the cooler");
        assert_eq!(p.obj(cooler.obj).unwrap().data.get("service"), Some(&Val::Text("LUBE OIL COOLER".into())));
        // The lines: their service from the legend.
        let services: Vec<String> = p.lines.iter().filter_map(|l| p.obj(l.obj)).filter_map(|o| match o.data.get("service") { Some(Val::Text(t)) => Some(t.clone()), _ => None }).collect();
        assert!(!services.is_empty() && services.iter().all(|s| s == "PROCESS GAS (TEST)"), "{services:?}");
        // Layers name services when there is no legend.
        assert_eq!(layer_service("LUBE-OIL").as_deref(), Some("Lube oil"));
        assert_eq!(layer_service("N2-IA").as_deref(), Some("Nitrogen / instrument air"));
        assert_eq!(layer_service("PROCESS"), None);
        assert_eq!(crate::recognise::equipment_by_words("OIL AIR COOLER E-1"), Some("air_cooler"));
        assert_eq!(crate::recognise::equipment_by_words("DRY GAS SEALS"), Some("machine_aux"));
        assert_eq!(crate::recognise::equipment_by_words("NDE BEARING"), Some("machine_aux"));
        assert_eq!(crate::recognise::equipment_by_words("SEAL GAS PANEL"), None);
        assert_eq!(crate::recognise::equipment_by_words("MAIN GEAR BOX"), Some("gearbox"));
        assert_eq!(crate::recognise::equipment_by_words("GEAR COUPLING"), None);
        assert!(tag_like("PCV-XXXX") && tag_like("TX-XXXX-XX") && !tag_like("XXXX") && !tag_like("NOTE-XX X"));
        // 0.11.29: a unit number in front; a line number is not a tag.
        assert!(tag_like("210-PT-0101") && tag_like("10-FT-001A") && tag_like("220 P 101") && !tag_like("80-P-1003-A1A") && !tag_like("210-0101") && !tag_like("100-200"));
    }

    #[test]
    fn a_dxf_comes_in_as_it_looks() {
        // Our own A3 sheet as DXF, frame and title block and all: on an A3 sheet of its own frame,
        // its drawing on its own layers in its colours, its number from its title block.
        let src = crate::examples::get("pump").unwrap();
        let text = crate::dxf::write(&src, &src.sheets[0]);
        let s = scan(&text).unwrap();
        let mut p = Project::new();
        let r = convert_as(&mut p, &text, "PID-100.dxf", &suggested(&s), None, Look::Drawing, &mut vec![]).unwrap();
        let sh = p.sheets.iter().find(|x| x.id == r.sheet).unwrap();
        assert_eq!((sh.size.as_str(), sh.own_frame), ("A3", true));
        assert_eq!(sh.number, src.sheets[0].number);
        assert!(r.symbols >= 15 && r.lines >= 10, "{r:?}");
        let dr = &sh.drawing.0;
        assert!(r.drawn > 50 && dr.layers.len() >= 3, "{} {:?}", r.drawn, dr.layers.iter().map(|l| &l.name).collect::<Vec<_>>());
        assert!(dr.shapes.iter().any(|x| matches!(x.g, crate::drawing::Geom::Text { .. })));
        assert!(!sh.underlay.as_ref().unwrap().show, "the lines behind are kept, not shown");
        // Converted tags are not on the drawing layer again.
        let tags: Vec<String> = p.objects.iter().map(|o| o.tag.clone()).filter(|t| !t.is_empty()).collect();
        assert!(!tags.is_empty() && dr.shapes.iter().all(|x| !matches!(&x.g, crate::drawing::Geom::Text { s, .. } if tags.contains(s))));
        // The drawing only: nothing converted, everything drawn.
        let mut q = Project::new();
        let r2 = convert_as(&mut q, &text, "PID-100.dxf", &suggested(&s), None, Look::Only, &mut vec![]).unwrap();
        assert_eq!((r2.symbols, r2.lines, q.items.len()), (0, 0, 0));
        assert!(r2.drawn > r.drawn);
        // As before: the lines behind, shown.
        let mut q = Project::new();
        let r3 = convert_as(&mut q, &text, "PID-100.dxf", &suggested(&s), None, Look::Picture, &mut vec![]).unwrap();
        assert!(q.sheets.iter().find(|x| x.id == r3.sheet).unwrap().drawing.is_empty() && r3.symbols >= 15);
    }

    #[test]
    fn our_own_dxf_comes_back_as_a_live_sheet() {
        let src = crate::examples::get("pump").unwrap();
        let text = crate::dxf::write(&src, &src.sheets[0]);
        let s = scan(&text).unwrap();
        // Every block is recognised (our own drawings name them SYM_<KEY>).
        assert!(s.blocks.iter().all(|b| !b.sym.is_empty()), "{:?}", s.blocks.iter().filter(|b| b.sym.is_empty()).collect::<Vec<_>>());
        assert!(s.lines > 10);
        let mut d = Doc::new(Project::new());
        d.apply(Op::ConvertDxf { text: text.clone(), name: "PID-100.dxf".into(), map: suggested(&s), pages: None, look: Default::default() }).unwrap();
        let sid = d.p.sheets.last().unwrap().id;
        assert!(d.p.sheet(sid).unwrap().underlay.is_some(), "the old drawing behind it");
        let tags = |p: &Project| -> BTreeSet<String> { p.items.iter().filter(|i| i.sheet == sid || i.sheet == p.sheets[0].id).map(|i| p.tag_of(i).to_string()).filter(|t| !t.is_empty()).collect() };
        let want: BTreeSet<String> = src.items.iter().map(|i| src.tag_of(i).to_string()).filter(|t| !t.is_empty()).collect();
        let got = tags(&d.p);
        let missing: Vec<&String> = want.difference(&got).collect();
        assert!(missing.is_empty(), "tags not read: {missing:?}");
        // Symbols where they were: P-101A within a millimetre of the original, relative to T-101.
        let at = |p: &Project, t: &str| p.items.iter().find(|i| p.tag_of(i) == t).map(|i| [i.x, i.y]).unwrap();
        let (a0, a1) = (at(&src, "P-101A"), at(&src, "T-101"));
        let (b0, b1) = (at(&d.p, "P-101A"), at(&d.p, "T-101"));
        assert!(((a0[0] - a1[0]) - (b0[0] - b1[0])).abs() < 1.0 && ((a0[1] - a1[1]) - (b0[1] - b1[1])).abs() < 1.0);
        // Lines joined to the nozzles: most ends on symbols, the pumps' suction and discharge wired.
        let on = |t: &str| { let id = d.p.items.iter().find(|i| d.p.tag_of(i) == t).unwrap().id; d.p.lines.iter().filter(|l| [&l.a, &l.b].iter().any(|e| e.item().is_some_and(|x| x.0 == id))).count() };
        assert!(on("P-101A") >= 2 && on("V-101") >= 3 && on("HV-104") == 2, "P-101A {} V-101 {} HV-104 {}", on("P-101A"), on("V-101"), on("HV-104"));
        let ends: Vec<&End> = d.p.lines.iter().filter(|l| l.sheet == sid).flat_map(|l| [&l.a, &l.b]).collect();
        let free = ends.iter().filter(|e| matches!(e, End::Free { .. })).count();
        assert!(free * 5 <= ends.len(), "{free} of {} ends open", ends.len());
        // Line numbers read from the text, shared by the pieces of one line.
        let numbers: BTreeSet<String> = d.p.lines.iter().filter(|l| l.sheet == sid && l.kind.process()).map(|l| crate::graph::obj_number(&d.p, l.obj)).collect();
        assert!(numbers.contains("3\"-P-1003-A1A") && numbers.contains("4\"-P-1001-A1A"), "{numbers:?}");
        let net = crate::graph::Net::new(&d.p);
        let hyd = crate::hydraulics::all(&d.p, &net);
        let dup = crate::checks::run(&d.p, &net, &hyd).into_iter().filter(|i| i.rule == 1).count();
        assert_eq!(dup, 0, "no duplicate tags or line numbers");
        // Undo takes the whole conversion back.
        d.undo();
        assert_eq!(d.p.sheets.len(), 1);
    }

    /// The PDF conversions, one at a time: Cancel and the progress callback are the process's own.
    pub(crate) static PDF: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_pdf_converts_with_its_shapes_recognised() {
        let _one = PDF.lock().unwrap_or_else(|e| e.into_inner());
        let text = dxfin::source(&crate::pdfin::tests::sample(true));
        assert!(text.starts_with(dxfin::PDF_DATA));
        let s = scan(&text).unwrap();
        for k in ["~inst_field", "~gate"] {
            assert!(s.blocks.iter().any(|b| b.block == k && b.how == "shape" && b.sym == k[1..]), "{k} in {:?}", s.blocks);
        }
        assert_eq!(s.blocks.iter().find(|b| b.block == "~inst_field").unwrap().sample, "FIC-101");
        let mut d = Doc::new(Project::new());
        d.apply(Op::ConvertDxf { text: text.clone(), name: "old.pdf".into(), map: suggested(&s), pages: None, look: Default::default() }).unwrap();
        let sid = d.p.sheets.last().unwrap().id;
        // Behind it, the page itself as a picture, with its words kept (Tags to Place reads them).
        let u = d.p.sheet(sid).unwrap().underlay.clone().unwrap();
        assert!(u.is_image() && crate::model::image_ok(&u.draw), "{}", &u.draw[..60]);
        assert!(u.prims().len() >= 3, "{:?}", u.draw.split_once('\n').map(|x| x.1.to_string()));
        assert_eq!(d.p.sheets.len(), 1, "the new project's blank sheet is not kept");
        let item = |t: &str| d.p.items.iter().find(|i| d.p.tag_of(i) == t).cloned();
        assert_eq!(item("FIC-101").map(|i| i.sym), Some("inst_field".into()));
        // The valve between the two pipes, wired to both; the dashed line a signal line.
        let gate = d.p.items.iter().find(|i| i.sheet == sid && i.sym == "gate").unwrap().id;
        let on = d.p.lines.iter().filter(|l| [&l.a, &l.b].iter().any(|e| e.item().is_some_and(|x| x.0 == gate))).count();
        assert_eq!(on, 2);
        assert!(d.p.lines.iter().any(|l| l.sheet == sid && l.kind == Kind::Electric));
        d.undo();
        assert!(d.p.sheets.iter().all(|x| x.id != sid));
        // A picture is put behind a sheet, not converted.
        assert!(scan(&dxfin::source(&tiny_png())).is_err());
    }

    #[test]
    fn every_page_of_a_pdf_becomes_a_sheet_named_by_its_title_block() {
        let _one = PDF.lock().unwrap_or_else(|e| e.into_inner());
        let text = dxfin::source(&crate::pdfin::sample_pages(4));
        let s = scan(&text).unwrap();
        assert_eq!(s.pages.len(), 4);
        assert!(s.pages.iter().all(|p| p.thumb.starts_with("data:image/png;base64,")));
        // Into a project with work in it: its sheet stays, four more come, each with its own number.
        let mut d = Doc::new(Project::new());
        d.apply(Op::ConvertDxf { text: dxfin::source(&crate::pdfin::sample_pages(1)), name: "one.pdf".into(), map: suggested(&s), pages: None, look: Default::default() }).unwrap();
        assert_eq!(d.p.sheets.len(), 1);
        let progress = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let tell = progress.clone();
        on_progress(Some(Box::new(move |a, b| tell.lock().unwrap().push((a, b)))));
        d.apply(Op::ConvertDxf { text: text.clone(), name: "set.pdf".into(), map: suggested(&s), pages: Some(vec![0, 1, 2, 3]), look: Default::default() }).unwrap();
        on_progress(None);
        let rep = last_report().unwrap();
        assert_eq!(rep.sheets.len(), 4);
        assert_eq!(*progress.lock().unwrap(), vec![(0, 4), (1, 4), (2, 4), (3, 4), (4, 4)]);
        assert_eq!(d.p.sheets.len(), 5);
        // The first page's number was taken by the one-page file: the next free number instead.
        let nums: Vec<String> = d.p.sheets.iter().map(|s| s.number.clone()).collect();
        assert_eq!(nums.iter().collect::<BTreeSet<_>>().len(), 5, "{nums:?}");
        for (i, id) in rep.sheets.iter().enumerate().skip(1) {
            let sh = d.p.sheets.iter().find(|s| s.id == *id).unwrap();
            assert_eq!(sh.number, format!("DS-PID-{:04}", 2001 + i));
            assert_eq!(sh.rev, "B3");
            assert!(!sh.title.starts_with("Converted"), "{}", sh.title);
            assert!(sh.underlay.as_ref().is_some_and(|u| u.is_image() && u.name.ends_with(&format!("page {}", i + 1))));
        }
        assert!(rep.notes.iter().all(|n| n.starts_with("Page ")), "{:?}", rep.notes);
        // A page of a paper size the app has (A3 here): a sheet of that size, the page at full size
        // with its own frame, printed with it; the sheet's frame gives way while it is shown.
        let sh = d.p.sheets.iter().find(|s| s.id == rep.sheets[1]).unwrap().clone();
        let u = sh.underlay.clone().unwrap();
        assert!(sh.own_frame && sh.size == "A3" && u.k == 1.0 && u.x == 0.0 && u.y == 0.0 && u.print, "{sh:?}");
        assert!(crate::view::own_frame(&sh));
        let net = crate::graph::Net::new(&d.p);
        let hyd = crate::hydraulics::all(&d.p, &net);
        assert!(crate::view::sheet(&d.p, &sh, &net, &hyd).frame.is_empty());
        let mut hidden = sh.clone();
        hidden.underlay.as_mut().unwrap().show = false;
        assert!(!crate::view::own_frame(&hidden) && !crate::view::sheet(&d.p, &hidden, &net, &hyd).frame.is_empty());
        // One undo takes the whole set back.
        d.undo();
        assert_eq!(d.p.sheets.len(), 1);
        // Some pages only; a page that is not there, or none, is refused.
        d.apply(Op::ConvertDxf { text: text.clone(), name: "set.pdf".into(), map: BTreeMap::new(), pages: Some(vec![3]), look: Default::default() }).unwrap();
        assert_eq!(d.p.sheets.len(), 2);
        assert!(d.apply(Op::ConvertDxf { text: text.clone(), name: "set.pdf".into(), map: BTreeMap::new(), pages: Some(vec![4]), look: Default::default() }).is_err());
        assert!(d.apply(Op::ConvertDxf { text: text.clone(), name: "set.pdf".into(), map: BTreeMap::new(), pages: Some(vec![]), look: Default::default() }).is_err());
        // Cancel: nothing converted, the project as it was.
        let before = d.p.clone();
        CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = Doc::run(&before, Op::ConvertDxf { text, name: "set.pdf".into(), map: BTreeMap::new(), pages: Some(vec![0, 1]), look: Default::default() });
        CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(r.unwrap_err().starts_with("Stopped"));
        assert_eq!(d.p, before);
    }

    #[test]
    fn off_page_connectors_pair_by_the_drawing_they_name() {
        let mut p = Project::new();
        p.sheets[0].number = "PLANT-DS-PID-2001".into();
        let s1 = p.sheets[0].id;
        let mut o = vec![];
        exec_op(&mut p, Op::AddSheet { sheet: Sheet { number: "PLANT-DS-PID-2002".into(), ..Sheet::default() } }, &mut o).unwrap();
        let s2 = o[0];
        let add = |p: &mut Project, sheet: u32| { let mut o = vec![]; exec_op(p, Op::AddItem { item: Item { sheet, sym: "offpage".into(), ..Item::default() }, on: None, tag: String::new(), obj: None }, &mut o).unwrap(); o[0] };
        let (a, b, c, e) = (add(&mut p, s1), add(&mut p, s2), add(&mut p, s1), add(&mut p, s2));
        // a names the other sheet, b names a's; c names a drawing not in the set; e names nothing.
        let conns = vec![(a, "DS-PID-2002".to_string()), (b, "DS-PID-2001".to_string()), (c, "DS-PID-1999".to_string()), (e, String::new())];
        let mut q0 = p.clone();
        let (n, why) = pair_offpage(&mut p, &conns);
        assert_eq!(n, 1);
        assert!(why.len() == 1 && why[0].contains("names no sheet"), "{why:?}");
        let link = |id: u32| p.item(id).unwrap().link;
        assert_eq!((link(a), link(b), link(c), link(e)), (b, a, 0, 0));
        // Labels naming their own sheet pair nothing.
        let mut q = p.clone();
        assert_eq!(pair_offpage(&mut q, &[(c, "DS-PID-2001".into()), (e, "DS-PID-2002".into())]).0, 0);
        // 0.11.31: two connectors on the second sheet both name the first: ambiguous, not paired,
        // never the nearest, and said.
        let (n, why) = pair_offpage(&mut q0, &[(a, "DS-PID-2002".into()), (b, "DS-PID-2001".into()), (e, "DS-PID-2001".into())]);
        assert_eq!(n, 0, "{why:?}");
        assert!(why.iter().any(|w| w.contains("2 connectors") && w.contains("pair it by hand")), "{why:?}");
        assert_eq!((q0.item(a).unwrap().link, q0.item(b).unwrap().link, q0.item(e).unwrap().link), (0, 0, 0));
        let mut notes = vec![];
        offpage_notes(&mut notes, &why);
        assert!(notes[0].contains("off-page connectors to check"));
    }

    #[test]
    fn outlines_are_not_pipes() {
        let c = |pts: &[[f64; 2]]| (pts.to_vec(), Kind::Major);
        let chains = vec![
            // A box of four lines meeting end to end: an outline.
            c(&[[0.0, 0.0], [20.0, 0.0]]), c(&[[20.0, 0.0], [20.0, 10.0]]), c(&[[20.0, 10.0], [0.0, 10.0]]), c(&[[0.0, 10.0], [0.0, 0.0]]),
            // One line coming back to where it began (a trapezoid).
            c(&[[50.0, 0.0], [60.0, 2.0], [60.0, 8.0], [50.0, 10.0], [50.0, 0.0]]),
            // A box with a pipe ending on its corner: a pipe network, not an outline.
            c(&[[100.0, 0.0], [120.0, 0.0]]), c(&[[120.0, 0.0], [120.0, 10.0]]), c(&[[120.0, 10.0], [100.0, 10.0]]), c(&[[100.0, 10.0], [100.0, 0.0]]), c(&[[120.0, 0.0], [150.0, 0.0]]),
            // An open run of pipe.
            c(&[[0.0, 50.0], [40.0, 50.0], [40.0, 80.0]]),
        ];
        let r = closed_rings(&chains);
        let mut v: Vec<usize> = r.into_iter().collect();
        v.sort_unstable();
        assert_eq!(v, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn a_pdf_page_comes_in_as_an_editable_drawing() {
        let _one = PDF.lock().unwrap_or_else(|e| e.into_inner());
        use crate::drawing::{Geom, Style};
        let text = dxfin::source(&crate::pdfin::sample_pages(1));
        let s = scan(&text).unwrap();
        // As a picture (the default before 0.11.14): no drawing layer, the picture shown.
        let mut d = Doc::new(Project::new());
        d.apply(Op::ConvertDxf { text: text.clone(), name: "one.pdf".into(), map: suggested(&s), pages: None, look: Look::Picture }).unwrap();
        assert!(d.p.sheets[0].drawing.is_empty() && d.p.sheets[0].underlay.as_ref().unwrap().show);
        // As a drawing: the page's lines, text, fills and logo as drawing objects; the picture kept, hidden.
        let mut d = Doc::new(Project::new());
        d.apply(Op::ConvertDxf { text, name: "one.pdf".into(), map: suggested(&s), pages: None, look: Look::Drawing }).unwrap();
        let sh = d.p.sheets[0].clone();
        let dr = sh.drawing.0.clone();
        let u = sh.underlay.as_ref().unwrap();
        assert!(!u.show && !u.print && sh.own_frame && !sh.drawing_rev.is_empty());
        let texts: Vec<&str> = dr.shapes.iter().filter_map(|x| match &x.g { Geom::Text { s, .. } => Some(s.as_str()), _ => None }).collect();
        assert!(texts.contains(&"DS-PID-2001") && texts.contains(&"COMPANY DRAWING NUMBER:"), "{texts:?}");
        assert!(!texts.contains(&"FT"), "the bubble's letters went with the bubble");
        assert!(dr.shapes.iter().any(|x| matches!(x.g, Geom::Image { .. })), "the logo, cut from the page");
        assert!(dr.shapes.iter().any(|x| matches!(&x.g, Geom::Line { closed: true, .. })), "the title block's box");
        // The pipes and valves are live, not drawn twice: no drawing line along the pipe at y = 300 pt.
        assert!(d.p.lines.iter().filter(|l| l.sheet == sh.id).count() >= 2);
        let pipe_y = 297.0 - 300.0 * 25.4 / 72.0;
        assert!(!dr.shapes.iter().any(|x| matches!(&x.g, Geom::Line { p, .. } if p.len() == 2 && (p[0][1] - pipe_y).abs() < 0.3 && (p[1][1] - pipe_y).abs() < 0.3 && (p[1][0] - p[0][0]).abs() > 50.0)), "a pipe drawn twice");
        // The sheet's frame gives way to the page's.
        let net = crate::graph::Net::new(&d.p);
        let hyd = crate::hydraulics::all(&d.p, &net);
        assert!(crate::view::sheet(&d.p, &sh, &net, &hyd).frame.is_empty());
        // A line with nothing to show it is a pipe (no symbol, no number, no pipe it starts from)
        // stays drawing; the pipes stay live.
        let stray_y = 297.0 - 650.0 * 25.4 / 72.0;
        assert!(!d.p.lines.iter().any(|l| l.sheet == sh.id && [&l.a, &l.b].iter().any(|e| (crate::graph::end_pt(&d.p, e)[1] - stray_y).abs() < 0.5)), "the stray line is not a pipe");
        assert!(dr.shapes.iter().any(|x| matches!(&x.g, Geom::Line { p, .. } if p.iter().any(|q| (q[1] - stray_y).abs() < 0.5))), "it is on the drawing layer");
        assert!(d.p.lines.iter().filter(|l| l.sheet == sh.id && l.kind.process()).count() >= 2, "the pipes through the valves are live");
        // Edited: moved, its text changed, a layer locked (then not moved), deleted; undone.
        let t = dr.shapes.iter().find(|x| matches!(&x.g, Geom::Text { s, .. } if s == "DS-PID-2001")).unwrap().clone();
        d.apply(Op::Move { ids: vec![t.id], dx: 5.0, dy: 0.0 }).unwrap();
        let at = |d: &Doc| d.p.sheets[0].drawing.0.shapes.iter().find(|x| x.id == t.id).cloned();
        let Geom::Text { p: p0, .. } = t.g.clone() else { panic!() };
        assert!(matches!(at(&d).unwrap().g, Geom::Text { p, .. } if (p[0] - p0[0] - 5.0).abs() < 1e-9));
        assert_ne!(d.p.sheets[0].drawing_rev, sh.drawing_rev, "a new fingerprint for the window");
        let mut x = at(&d).unwrap();
        if let Geom::Text { s, .. } = &mut x.g {
            *s = "DS-PID-2001 REV B".into();
        }
        x.s = Style { fill: Some(0xFF0000), ..x.s.clone() };
        d.apply(Op::SetShapes { sheet: sh.id, shapes: vec![x] }).unwrap();
        assert!(matches!(&at(&d).unwrap().g, Geom::Text { s, .. } if s == "DS-PID-2001 REV B") && at(&d).unwrap().s.fill == Some(0xFF0000));
        let mut layers = d.p.sheets[0].drawing.0.layers.clone();
        layers[t.layer as usize].lock = true;
        d.apply(Op::SetLayers { sheet: sh.id, layers: layers.clone() }).unwrap();
        let before = at(&d).unwrap();
        d.apply(Op::Move { ids: vec![t.id], dx: 5.0, dy: 0.0 }).unwrap();
        assert_eq!(at(&d).unwrap(), before, "a locked layer's objects stay");
        assert!(d.apply(Op::SetLayers { sheet: sh.id, layers: layers[..1].to_vec() }).is_err(), "a layer cannot be dropped");
        layers[t.layer as usize].lock = false;
        d.apply(Op::SetLayers { sheet: sh.id, layers }).unwrap();
        d.apply(Op::Delete { ids: vec![t.id], keep: false }).unwrap();
        assert!(at(&d).is_none());
        d.undo();
        assert!(at(&d).is_some());
        // Saved and read back whole.
        let path = std::env::temp_dir().join(format!("ds-drawing-{}.dschema", std::process::id()));
        crate::file::write(&path, &d.p, &[]).unwrap();
        let (q, _, w) = crate::file::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(*q.sheets[0].drawing.0, *d.p.sheets[0].drawing.0);
        // In DXF, on its own layers.
        let dx = crate::dxf::write(&d.p, &d.p.sheets[0]);
        assert!(dx.contains("DRAWING-TEXT") && dx.contains("DRAWING-LINES"));
    }

    pub(crate) fn tiny_png() -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend_from_slice(&1200u32.to_be_bytes());
        b.extend_from_slice(&800u32.to_be_bytes());
        b.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    #[test]
    fn tags_in_the_old_drawing_are_placed() {
        let mut d = Doc::new(Project::new());
        let sid = d.p.sheets[0].id;
        let mut sh = d.p.sheets[0].clone();
        let (u, _) = dxfin::underlay(&dxfin::source(&crate::pdfin::tests::sample(false)), "old.pdf", &sh).unwrap();
        sh.underlay = Some(u);
        d.apply(Op::SetSheet { sheet: sh }).unwrap();
        let tp = to_place(&d.p, sid);
        let fic = tp.iter().find(|x| x.tag == "FIC-101").expect("the bubble's letters and number joined");
        assert_eq!(fic.sym, "inst_field");
        assert!(tp.iter().any(|x| x.tag == "P-1" && x.sym.starts_with("pump")), "{tp:?}");
        assert!(!tp.iter().any(|x| x.tag == "FIC" || x.tag == "101"));
        d.apply(Op::PlaceTags { sheet: sid, tags: vec!["FIC-101".into()] }).unwrap();
        assert!(d.p.items.iter().any(|i| d.p.tag_of(i) == "FIC-101" && (i.x - fic.x).abs() < 1e-9));
        assert!(!to_place(&d.p, sid).iter().any(|x| x.tag == "FIC-101"));
        d.apply(Op::PlaceTags { sheet: sid, tags: vec![] }).unwrap();
        assert!(to_place(&d.p, sid).is_empty());
        assert!(d.apply(Op::PlaceTags { sheet: sid, tags: vec![] }).is_err(), "nothing left to place");
        d.undo();
        assert!(!to_place(&d.p, sid).is_empty());
    }

    #[test]
    fn a_scanned_picture_goes_behind_a_sheet() {
        let mut d = Doc::new(Project::new());
        let mut sh = d.p.sheets[0].clone();
        let (u, _) = dxfin::underlay(&dxfin::source(&tiny_png()), "scan.png", &sh).unwrap();
        assert!(u.is_image() && u.prims().is_empty() && u.svg().starts_with("<image href=\"data:image/png;base64,"));
        assert!(u.k.is_finite() && u.k > 0.0 && (u.w / u.h - 1.5).abs() < 1e-9);
        let (x0, _, x1, _) = crate::frame::inner(&sh);
        assert!((u.w * u.k - (x1 - x0)).abs() < 1e-6 || u.w * u.k < x1 - x0, "fitted to the drawing area");
        sh.underlay = Some(u);
        d.apply(Op::SetSheet { sheet: sh.clone() }).unwrap();
        assert!(d.p.sheets[0].underlay.as_ref().unwrap().is_image());
        assert!(to_place(&d.p, sh.id).is_empty());
        // A picture underlay with anything but base64 in it is not kept.
        let mut bad = sh.clone();
        if let Some(u) = bad.underlay.as_mut() {
            u.draw = std::sync::Arc::new(format!("{}data:image/png;base64,\"/><script>alert(1)</script>", crate::model::IMAGE));
        }
        let _ = d.apply(Op::SetSheet { sheet: bad });
        assert!(d.p.sheets[0].underlay.as_ref().is_none_or(|u| !u.draw.contains("<script")));
        // A JPEG's size from its frame header.
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 0x01, 0x90, 0x02, 0x58, 3, 0, 0, 0];
        assert_eq!(dxfin::picture_size(&jpg), Some(("image/jpeg", 600, 400)));
    }

    #[test]
    fn blocks_left_out_and_hostile_drawings() {
        let src = crate::examples::get("pump").unwrap();
        let text = crate::dxf::write(&src, &src.sheets[0]);
        let mut map = suggested(&scan(&text).unwrap());
        map.insert("SYM_GATE".into(), String::new());
        let mut p = Project::new();
        let r = convert(&mut p, &text, "x.dxf", &map, None, &mut vec![]).unwrap();
        assert!(r.left_out.iter().any(|(b, n)| b == "SYM_GATE" && *n >= 5), "{:?}", r.left_out);
        assert!(r.notes.iter().any(|n| n.starts_with("Left out:")));
        // Converted into a project that has those tags already: said, not silently dropped.
        let mut q = src.clone();
        let r2 = convert(&mut q, &text, "again.dxf", &suggested(&scan(&text).unwrap()), None, &mut vec![]).unwrap();
        // The same tag on the same kind of symbol: the same thing again (another view), not a new one.
        let objs = q.objects.len();
        assert!(r2.tagged > 10, "{r2:?}");
        assert!(r2.notes.iter().any(|n| n.contains("shown as the same thing again")), "{:?}", r2.notes);
        let pumps: Vec<&Item> = q.items.iter().filter(|i| q.tag_of(i) == "P-101A").collect();
        assert!(pumps.len() == 2 && pumps[0].obj == pumps[1].obj && pumps[0].sheet != pumps[1].sheet);
        assert!(q.objects.len() < objs + 5, "few new objects: lines' numbers only");
        // On another kind of symbol: said, not silently dropped.
        let mut other = suggested(&scan(&text).unwrap());
        for v in other.values_mut().filter(|v| v.starts_with("pump")) {
            *v = "vvessel".into();
        }
        let mut q2 = src.clone();
        let r3 = convert(&mut q2, &text, "again.dxf", &other, None, &mut vec![]).unwrap();
        assert!(r3.notes.iter().any(|n| n.contains("tags are already used in the project") && n.contains("P-101A")), "{:?}", r3.notes);
        // A drawing with no blocks: said so; nonsense: refused, never a panic.
        let s = scan(crate::dxfin::tests::SAMPLE).unwrap();
        assert_eq!(s.blocks.iter().find(|b| b.block == "VLV-GATE").map(|b| b.sym.as_str()), Some("gate"), "a client's block name");
        for bad in ["", "0\nEOF\n", "garbage", "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nnan\n20\n1e308\n11\n-1e308\n21\n0\n0\nENDSEC\n0\nEOF\n"] {
            let _ = scan(bad);
            let _ = convert(&mut Project::new(), bad, "bad.dxf", &BTreeMap::new(), None, &mut vec![]);
        }
        assert!(tag_like("P-101A") && tag_like("FIC 101") && !tag_like("3\"-P-1001-A1A") && !tag_like("PUMP"));
        assert!(number_like("3\"-P-1003-A1A") && number_like("80-P-1003-A1A") && !number_like("P-101A"));
    }
}
