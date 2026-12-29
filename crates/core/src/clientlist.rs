//! Lists made outside Datum Schema read into the plant: an instrument index, an equipment list, a
//! line list or a tie-in schedule, each a worksheet with a few title and note rows, a header row,
//! then one row per tag, line or tie-in point.
//!
//! Each worksheet's header row is found (the first row naming an identity column and at least two
//! other known columns), its kind is told from its name and headers, and every column gets a
//! proposed field from its header words. The window can change the mapping ([`SheetMap`]) and read
//! again. Rows are matched to plant objects: tags ignoring case, spaces and dashes; line numbers in
//! full, or by their sequence number where the drawing has only that; tie-in points against the
//! off-page connectors' tags and continuation text. Values are converted to SI units with the unit
//! in the header or the cell. Placeholders (HOLD, TBA, XXXX, blank) are never written and never
//! replace a value: they are counted as open items. Nothing changes until the plan is applied as
//! one undoable edit ([`op`]); rows with no object can become objects not yet drawn.

use crate::doc::Op;
use crate::import::{norm, quantity, Change};
use crate::model::{Data, Obj, Project, Val, LINE_CLASS, STREAM_CLASS};
use crate::units;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The kinds of list read.
pub const KINDS: [(&str, &str); 5] = [("instruments", "Instrument index"), ("equipment", "Equipment list"), ("lines", "Line list"), ("tieins", "Tie-in schedule"), ("other", "Not read")];

/// The column naming each row's tag, line number or tie-in point.
pub const ID: &str = "#id";
/// A line list's column giving the unit of the size column ("in", "mm").
pub const SIZE_UNIT: &str = "#size_unit";

/// One column of a worksheet and the field it fills.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ColMap {
    /// The column, 0 for A.
    pub col: usize,
    pub header: String,
    /// The field key ([`ID`], [`SIZE_UNIT`], an attribute key, or empty: not read).
    pub key: String,
    /// The unit numbers without one are in (from the header's brackets; editable).
    pub unit: String,
    /// The header was recognised (a known column, read or deliberately left out).
    pub known: bool,
}

/// How one worksheet is read: its kind, its header row and its columns.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SheetMap {
    pub sheet: String,
    /// One of [`KINDS`]; "other" is not read.
    pub kind: String,
    /// The header row, 0 for row 1 (None: no header found, not read).
    pub header: Option<usize>,
    pub cols: Vec<ColMap>,
}

/// A row and the object it was matched to (0: none).
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Hit {
    pub sheet: String,
    /// The worksheet row, 1 for the first.
    pub row: usize,
    /// The column of its tag, line number or tie-in point, 0 for A (0.12.2).
    pub col: usize,
    pub kind: String,
    /// The row's tag, line number or tie-in point as written.
    pub id: String,
    pub obj: u32,
    /// How it matched: tag, number, sequence or connector (empty when it did not).
    pub by: String,
    pub note: String,
}

/// A plant object of a list's kind that no row names.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Missing {
    pub kind: String,
    pub obj: u32,
    pub tag: String,
}

/// An object to make, not yet drawn, for a row with no object.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct NewObj {
    pub sheet: String,
    pub row: usize,
    pub class: String,
    pub tag: String,
    /// Its values in SI units.
    pub data: Data,
}

/// What reading the workbook would change. Changes are "set" (will be written), "hold" (a
/// placeholder, not written) or "bad" (the value cannot be used; `note` says why).
#[derive(Clone, Debug, Serialize, Default)]
pub struct Plan {
    pub maps: Vec<SheetMap>,
    pub changes: Vec<Change>,
    pub matched: Vec<Hit>,
    /// Rows naming no object (or named twice, or with no tag yet).
    pub no_object: Vec<Hit>,
    /// Objects of a kind read that no row names.
    pub no_row: Vec<Missing>,
    pub new_objects: Vec<NewObj>,
    /// Placeholders and blank cells where the object has no value either.
    pub open: usize,
    /// Values the object already has.
    pub same: usize,
    pub rows: usize,
    /// Every cell compared with the plant, for the cross-document review (0.12.2).
    #[serde(skip)]
    pub cells: Vec<Cell>,
}

/// One cell of a list compared with the plant (0.12.2): same, different, missing (one side has
/// no value) or unknown (a placeholder, or a value that cannot be read).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub sheet: String,
    /// The worksheet row, 1 for the first, and column, 0 for A.
    pub row: usize,
    pub col: usize,
    pub kind: String,
    pub obj: u32,
    pub tag: String,
    pub label: String,
    /// The value on the P&ID and in the list, as shown.
    pub pid: String,
    pub list: String,
    pub status: &'static str,
    pub note: String,
}

/// Header words to fields: (phrases, key), first hit wins. Phrases are in the words `words` makes
/// (op, des, press, temp, no, ins, thk, desc, seq, sch…).
type Rule = (&'static [&'static str], &'static str);

const IGNORE_COMMON: &[&str] = &["item", "sr no", "s no", "no", "sheet", "rev", "status"];
/// The drawing a row is on (0.11.25): where an object not yet drawn goes in a DEXPI export.
const PID: &[&str] = &["p id", "pid", "drawing", "dwg", "document no"];
const PT: &[Rule] = &[(&["des press"], "design_p"), (&["des temp"], "design_t"), (&["op press"], "oper_p"), (&["op temp"], "oper_t")];

fn rules(kind: &str) -> Vec<Rule> {
    let mut v: Vec<Rule> = match kind {
        "instruments" => vec![
            (&["tag", "instrument tag", "instrument no", "item tag"], ID),
            (&["function code", "type code", "category", "system"], ""),
            (&["control system"], "system"),
            (&["instrument desc", "desc", "function", "service"], "function"),
            (&["location"], "location"),
            (&["loop"], "loop"),
            (&["range"], "range"),
            (&["set point", "setpoint", "alarm"], "setpoints"),
            (&["signal"], "signal"),
            (&["manufacturer", "vendor", "make"], "manufacturer"),
            (&["model"], "model"),
            (&["remarks", "notes", "comments"], "ds_notes"),
        ],
        "equipment" => vec![
            (&["tag", "equipment tag", "equipment no", "equip no", "item tag"], ID),
            (&["skid", "location", "package", "key data", "qty", "remarks", "notes", "comments"], ""),
            (&["equipment desc", "desc", "service", "name", "equipment name"], "service"),
            (&["driver"], "driver"),
            (&["type"], "type"),
            (&["material", "moc"], "material"),
            (&["power", "rated power", "absorbed power"], "power"),
            (&["rated flow", "flow"], "flow"),
            (&["head"], "head"),
            (&["volume"], "volume"),
            (&["manufacturer", "vendor", "make"], "manufacturer"),
            (&["model"], "model"),
        ],
        "lines" => vec![
            (&["size unit", "unit"], SIZE_UNIT),
            (&["size", "line size", "pipe size", "nominal size", "nps", "dn", "nb"], "size"),
            (&["line no", "line tag", "line ref", "line id", "line"], ID),
            (&["from", "to", "suffix", "remarks", "notes", "comments"], ""),
            (&["fluid code", "service code"], "fluid"),
            (&["fluid", "service", "desc"], "service"),
            (&["seq"], "seq"),
            (&["piping class", "pipe class", "piping spec", "pipe spec", "class", "spec"], "class"),
            (&["sch"], "sched"),
            (&["test press", "hydrotest", "hydro test", "hydrostatic test"], "test_p"),
            (&["ins thk"], "ins_thk"),
            (&["ins"], "ins_type"),
            (&["tracing", "heat tracing", "trace"], "tracing"),
            (&["phase"], "phase"),
            (&["mass flow"], "mflow"),
            (&["flow", "volume flow"], "flow"),
            (&["density"], "density"),
            (&["viscosity"], "viscosity"),
            (&["length"], "length"),
        ],
        "tieins" => vec![
            (&["tp", "tie in", "tie point"], ID),
            (&["off page", "continuation", "continues to", "dwg ref", "drawing ref"], "to_text"),
            (&["package", "skid", "size", "rating", "service", "fluid", "connects to", "connected tp", "line", "connection", "remarks", "notes", "comments"], ""),
        ],
        _ => vec![],
    };
    if matches!(kind, "equipment" | "lines") {
        v.extend_from_slice(PT);
    }
    if !v.is_empty() {
        v.push((PID, "pid"));
        v.push((IGNORE_COMMON, ""));
    }
    v
}

/// A header as comparable words: lower case, no unit in brackets, punctuation as spaces, common
/// abbreviations made one ("Design Pressure", "Des. Press." → "des press").
fn words(h: &str) -> String {
    let h = norm(&h.replace('[', "(").replace(']', ")")).0;
    let h: String = h.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    h.split_whitespace()
        .map(|w| match w {
            "pressure" | "pres" | "prs" => "press",
            "temperature" | "tmp" => "temp",
            "operating" | "oper" | "opr" | "operation" => "op",
            "design" | "dsgn" => "des",
            "number" | "nr" | "num" | "nos" => "no",
            "thickness" | "thk" | "thick" => "thk",
            "insulation" | "insul" => "ins",
            "description" | "descr" => "desc",
            "sequence" | "sequential" => "seq",
            "schedule" | "sched" => "sch",
            "quantity" => "qty",
            "reference" => "ref",
            w => w,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The rule a header hits for a kind: (key, known).
fn key_for(kind: &str, header: &str) -> (String, bool) {
    let h = words(header);
    if h.is_empty() {
        return (String::new(), false);
    }
    let hit = |ph: &str| h == ph || h.starts_with(&format!("{ph} "));
    rules(kind).iter().find(|(phs, _)| phs.iter().any(|p| hit(p))).map_or((String::new(), false), |(_, k)| (k.to_string(), true))
}

/// A header row's fit for a kind: (has the identity column, known columns).
fn fit(kind: &str, row: &[String]) -> (bool, usize) {
    let ks: Vec<(String, bool)> = row.iter().map(|h| key_for(kind, h)).collect();
    (ks.iter().any(|k| k.0 == ID), ks.iter().filter(|k| k.1).count())
}

fn name_says(sheet: &str, kind: &str) -> bool {
    let s = sheet.to_lowercase();
    let toks: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).collect();
    match kind {
        "instruments" => s.contains("instrument") || s.contains("index"),
        "equipment" => s.contains("equipment"),
        "lines" => s.contains("line"),
        "tieins" => s.contains("tie") || toks.contains(&"tp"),
        _ => false,
    }
}

const READ: [&str; 4] = ["instruments", "equipment", "lines", "tieins"];

/// The mapping proposed for one worksheet.
pub fn propose_sheet(sheet: &str, grid: &[Vec<String>]) -> SheetMap {
    let mut best: Option<(usize, &str, usize)> = None;
    'rows: for (i, row) in grid.iter().enumerate().take(30) {
        for kind in READ {
            let (id, n) = fit(kind, row);
            if id && n >= 3 {
                let score = |k: &str| fit(k, row).1 + if name_says(sheet, k) { 3 } else { 0 };
                let mut cands: Vec<&str> = READ.iter().copied().filter(|k| fit(k, row).0 && fit(k, row).1 >= 3).collect();
                cands.sort_by_key(|k| std::cmp::Reverse(score(k)));
                let mut k = cands[0];
                // A tag list that could be either: the tags' letters decide.
                if cands.len() > 1 && score(cands[0]) == score(cands[1]) && matches!((cands[0], cands[1]), ("instruments", "equipment") | ("equipment", "instruments")) {
                    let idc = row.iter().position(|h| key_for("instruments", h).0 == ID).unwrap_or(0);
                    let (mut ins, mut eq) = (0, 0);
                    for r in grid.iter().skip(i + 1).take(50) {
                        let class = crate::register::guess_class(r.get(idc).map_or("", |s| s.trim()));
                        let chain = crate::classes::chain(&class);
                        ins += chain.iter().any(|c| c.name == "Instrument") as usize;
                        eq += chain.iter().any(|c| c.name == "Equipment") as usize;
                    }
                    k = if eq > ins { "equipment" } else { "instruments" };
                }
                best = Some((i, k, n));
                break 'rows;
            }
        }
    }
    let Some((hr, kind, _)) = best else { return SheetMap { sheet: sheet.into(), kind: "other".into(), header: None, cols: vec![] } };
    let cols = grid[hr]
        .iter()
        .enumerate()
        .filter(|(_, h)| !h.trim().is_empty())
        .map(|(c, h)| {
            let (key, known) = key_for(kind, h);
            ColMap { col: c, header: crate::clip(h.trim(), 120), unit: norm(&h.replace('[', "(").replace(']', ")")).1, key, known }
        })
        .collect();
    SheetMap { sheet: sheet.into(), kind: kind.into(), header: Some(hr), cols }
}

/// The mapping proposed for every worksheet of a workbook.
pub fn propose(bytes: &[u8]) -> Result<Vec<SheetMap>, String> {
    Ok(crate::import::read(bytes)?.iter().map(|(s, g)| propose_sheet(s, g)).collect())
}

/// The fields a kind's columns can fill: (key, label, quantity), for the window's mapping editor.
pub fn fields(p: &Project, kind: &str) -> Vec<(String, String, String)> {
    let classes: &[&str] = match kind {
        "instruments" => &["Instrument", "ControlValve"],
        "equipment" => &["Equipment", "Vessel", "Pump", "Compressor"],
        "lines" => &[LINE_CLASS],
        "tieins" => &["PipeOffPageConnector"],
        _ => &[],
    };
    let mut out: Vec<(String, String, String)> = vec![];
    for c in classes {
        for a in crate::classes::attrs(Some(p), c) {
            if !out.iter().any(|x| x.0 == a.key) {
                out.push((a.key, a.label, a.q));
            }
        }
    }
    out
}

/// A tag, line number or tie-in point made comparable: upper case letters and digits only.
pub fn norm_id(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_uppercase()).collect()
}

/// A value still to come (HOLD, TBA, TBC, TBD, XXXX, ?).
pub fn placeholder(s: &str) -> bool {
    let u = s.trim().to_uppercase();
    let core = u.trim_matches(|c: char| c == '(' || c == ')' || c == '*' || c == ' ');
    matches!(core, "HOLD" | "TBA" | "TBC" | "TBD" | "TBN" | "?" | "??") || core.starts_with("HOLD ") || (core.len() >= 2 && core.chars().all(|c| c == 'X'))
}

/// A cell saying "does not apply" ("-", "N/A"): neither a value nor an open item.
fn not_applicable(s: &str) -> bool {
    matches!(s.trim().to_uppercase().as_str(), "-" | "--" | "—" | "–" | "N/A" | "NA" | "NIL" | "NONE")
}

/// Metric nominal sizes (DN) to nominal pipe sizes.
const DN: &[(u32, &str)] = &[(15, "1/2"), (20, "3/4"), (25, "1"), (32, "1-1/4"), (40, "1-1/2"), (50, "2"), (65, "2-1/2"), (80, "3"), (90, "3-1/2"), (100, "4"), (125, "5"), (150, "6"), (200, "8"), (250, "10"), (300, "12"), (350, "14"), (400, "16"), (450, "18"), (500, "20"), (600, "24")];

/// A pipe size as written ("2\"", "2 in", "1 1/2", "DN 50", "50 mm", or a number with the unit
/// column saying mm) as the nominal pipe size the line keeps ("2", "1-1/2").
pub fn pipe_size(text: &str, unit: &str) -> Result<String, String> {
    let t = text.trim();
    let low = t.to_lowercase();
    let unit = unit.trim().to_lowercase();
    let metric = matches!(unit.as_str(), "mm" | "dn") || low.starts_with("dn") || low.ends_with("mm");
    let bare = low.trim_start_matches("dn").trim_end_matches("mm").trim_end_matches("inches").trim_end_matches("inch").trim_end_matches("in").trim_end_matches(['"', '\'', '″']).trim();
    let found = if metric {
        bare.parse::<f64>().ok().and_then(|v| DN.iter().find(|d| (d.0 as f64 - v).abs() < 0.5)).and_then(|d| crate::pipes::nps_key(d.1))
    } else {
        crate::pipes::nps_key(bare)
    };
    found.map(|s| s.to_string()).ok_or_else(|| format!("“{t}” is not a pipe size."))
}

/// The objects a kind's rows describe, for "objects with no row".
fn of_kind(p: &Project, o: &Obj, kind: &str) -> bool {
    let has = |n: &str| crate::classes::chain(&o.class).iter().any(|c| c.name == n);
    match kind {
        "instruments" => !o.tag.trim().is_empty() && (has("Instrument") || has("ControlValve")),
        "equipment" => !o.tag.trim().is_empty() && has("Equipment"),
        "lines" => o.class == LINE_CLASS && p.lines.iter().any(|l| l.obj == o.id) && !crate::graph::obj_number(p, o.id).is_empty(),
        "tieins" => has("Connector") && (!o.tag.trim().is_empty() || !text(&o.data, "to_text").is_empty()) && p.items.iter().filter(|i| i.obj == o.id).all(|i| i.link == 0),
        _ => false,
    }
}

fn text(d: &Data, k: &str) -> String {
    d.get(k).map(|v| v.text().trim().to_string()).unwrap_or_default()
}

/// The attribute's label and quantity for a class, if the class has it.
pub(crate) fn attr(p: &Project, class: &str, key: &str) -> Option<(String, String)> {
    crate::classes::attrs(Some(p), class).into_iter().find(|a| a.key == key).map(|a| (a.label, a.q))
}

/// The object a row names: (object, how, note).
struct Matcher<'a> {
    p: &'a Project,
    tags: HashMap<String, Vec<u32>>,
    /// Line-number objects: (id, normalised full number, normalised sequence).
    lines: Vec<(u32, String, String)>,
    /// Connectors: (id, normalised words of their tag and continuation text).
    conns: Vec<(u32, Vec<String>)>,
}

impl<'a> Matcher<'a> {
    fn new(p: &'a Project) -> Self {
        let mut tags: HashMap<String, Vec<u32>> = HashMap::new();
        let mut lines = vec![];
        let mut conns = vec![];
        for o in &p.objects {
            if o.class == LINE_CLASS {
                lines.push((o.id, norm_id(&crate::graph::obj_number(p, o.id)), norm_id(&text(&o.data, "seq"))));
                continue;
            }
            if o.class == STREAM_CLASS {
                continue;
            }
            if !o.tag.trim().is_empty() {
                tags.entry(norm_id(&o.tag)).or_default().push(o.id);
            }
            if crate::classes::chain(&o.class).iter().any(|c| c.name == "Connector") {
                let mut w: Vec<String> = vec![norm_id(&o.tag), norm_id(&text(&o.data, "to_text"))];
                w.extend(format!("{} {}", o.tag, text(&o.data, "to_text")).split(|c: char| c.is_whitespace() || matches!(c, '/' | ',' | ';' | '(' | ')')).map(norm_id));
                w.retain(|x| !x.is_empty());
                conns.push((o.id, w));
            }
        }
        Self { p, tags, lines, conns }
    }

    fn find(&self, kind: &str, id: &str, seq: &str) -> Result<(u32, &'static str), String> {
        let n = norm_id(id);
        match kind {
            "lines" => {
                if let Some(l) = self.lines.iter().find(|l| !l.1.is_empty() && l.1 == n) {
                    return Ok((l.0, "number"));
                }
                // The drawing may have only the sequence number: match it to the row's sequence
                // (its own column, else one of the line number's parts).
                let parts: Vec<String> = if seq.trim().is_empty() { id.split(|c: char| !c.is_alphanumeric()).map(norm_id).filter(|x| !x.is_empty()).collect() } else { vec![norm_id(seq)] };
                let c: Vec<u32> = self.lines.iter().filter(|l| !l.2.is_empty() && parts.contains(&l.2) && (l.1.is_empty() || l.1 == l.2)).map(|l| l.0).collect();
                match c.len() {
                    1 => Ok((c[0], "sequence")),
                    0 => Err(String::new()),
                    k => Err(format!("Its sequence number is on {k} lines.")),
                }
            }
            "tieins" => {
                self.conns.iter().find(|x| x.1.contains(&n)).map(|x| (x.0, "connector")).ok_or_else(String::new)
            }
            _ => match self.tags.get(&n).map(|v| v.as_slice()) {
                Some([o]) => Ok((*o, "tag")),
                Some(v) if v.len() > 1 => Err(format!("{} objects have this tag.", v.len())),
                _ => Err(String::new()),
            },
        }
    }

    /// The object's class (its own, or the line-number class).
    fn class(&self, obj: u32) -> String {
        self.p.obj(obj).map(|o| o.class.clone()).unwrap_or_default()
    }
}

/// One cell's value for a field, in SI units.
fn convert(key: &str, q: &str, cell: &str, unit: &str, size_unit: &str, us: bool) -> Result<Val, String> {
    if key == "size" {
        return pipe_size(cell, if unit.is_empty() { size_unit } else { unit }).map(Val::Text);
    }
    if !q.is_empty() {
        return quantity(cell, unit, q, us).map(Val::Num);
    }
    Ok(Val::Text(crate::clip(cell, 1000)))
}

fn shown(v: &Val, q: &str, us: bool) -> String {
    match v {
        Val::Num(x) if !q.is_empty() => units::show(*x, q, us),
        v => v.text(),
    }
}

/// What reading the workbook with these mappings (empty: the proposed ones) would change. With
/// `create`, instrument and equipment rows naming no object become new objects, not yet drawn.
pub fn plan(p: &Project, bytes: &[u8], maps: &[SheetMap], create: bool) -> Result<Plan, String> {
    let book = crate::import::read(bytes)?;
    let us = p.units == "US";
    let m = Matcher::new(p);
    let mut plan = Plan::default();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut hit_objs: HashSet<u32> = HashSet::new();
    let mut kinds: Vec<String> = vec![];
    let mut new_tags: HashSet<String> = HashSet::new();
    for (sheet, grid) in &book {
        let map = maps.iter().find(|x| x.sheet == *sheet).cloned().unwrap_or_else(|| propose_sheet(sheet, grid));
        let kind = map.kind.clone();
        let Some(hr) = map.header.filter(|h| *h < grid.len() && READ.contains(&kind.as_str())) else {
            plan.maps.push(map);
            continue;
        };
        if !kinds.contains(&kind) {
            kinds.push(kind.clone());
        }
        let Some(idc) = map.cols.iter().find(|c| c.key == ID).map(|c| c.col) else {
            plan.maps.push(map);
            continue;
        };
        let cell = |r: &[String], c: usize| r.get(c).map_or(String::new(), |s| s.trim().to_string());
        let su = map.cols.iter().find(|c| c.key == SIZE_UNIT).map(|c| c.col);
        let seq_col = map.cols.iter().find(|c| c.key == "seq").map(|c| c.col);
        // The columns read, the first column for a key first.
        let mut cols: Vec<&ColMap> = vec![];
        for c in map.cols.iter().filter(|c| !c.key.is_empty() && !c.key.starts_with('#') && c.key.len() <= 64) {
            if !cols.iter().any(|x| x.key == c.key) {
                cols.push(c);
            }
        }
        for (ri, row) in grid.iter().enumerate().skip(hr + 1) {
            if row.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            let id = cell(row, idc);
            let excel_row = ri + 1;
            let mut hit = Hit { sheet: sheet.clone(), row: excel_row, col: idc, kind: kind.clone(), id: crate::clip(&id, 120), ..Hit::default() };
            if id.is_empty() {
                continue;
            }
            plan.rows += 1;
            if placeholder(&id) {
                hit.note = "No tag yet.".into();
                plan.open += 1;
                plan.no_object.push(hit);
                continue;
            }
            if !seen.insert((kind.clone(), norm_id(&id))) {
                hit.note = "Listed twice; the first row is read.".into();
                plan.no_object.push(hit);
                continue;
            }
            let size_unit = su.map(|c| cell(row, c)).unwrap_or_default();
            let seq = seq_col.map(|c| cell(row, c)).unwrap_or_default();
            match m.find(&kind, &id, &seq) {
                Ok((obj, by)) => {
                    hit.obj = obj;
                    hit.by = by.into();
                    hit_objs.insert(obj);
                    let class = m.class(obj);
                    let data = p.data_of(obj);
                    let who = p.obj(obj).map(|o| o.tag.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| id.clone());
                    for c in &cols {
                        // An instrument index's description is a valve's service.
                        let key = if c.key == "function" && attr(p, &class, "function").is_none() { "service" } else { c.key.as_str() };
                        let v = cell(row, c.col);
                        let cur = data.get(key);
                        if not_applicable(&v) {
                            continue;
                        }
                        let mut cl_ = Cell { sheet: sheet.clone(), row: excel_row, col: c.col, kind: kind.clone(), obj, tag: who.clone(), label: c.header.clone(), list: crate::clip(&v, 200), ..Cell::default() };
                        if v.is_empty() {
                            plan.open += cur.is_none() as usize;
                            if let (Some(x), Some((label, q))) = (cur, attr(p, &class, key)) {
                                (cl_.label, cl_.pid, cl_.status, cl_.note) = (label, shown(x, &q, us), "missing", "Blank in the list.".into());
                                plan.cells.push(cl_);
                            }
                            continue;
                        }
                        let Some((label, q)) = attr(p, &class, key) else {
                            plan.cells.push(Cell { status: "unknown", note: "No field on the P&ID for this column.".into(), ..cl_ });
                            let cl = crate::classes::get(&class).map_or(class.clone(), |c| c.label.clone());
                            plan.changes.push(Change { obj, tag: who.clone(), key: key.into(), label: c.header.clone(), new: crate::clip(&v, 200), kind: "bad".into(), note: format!("{cl} has no field for “{}”.", c.header), sheet: sheet.clone(), ..Change::default() });
                            continue;
                        };
                        let old = cur.map(|x| shown(x, &q, us)).unwrap_or_default();
                        cl_.label = label.clone();
                        cl_.pid = old.clone();
                        let mut ch = Change { obj, tag: who.clone(), key: key.into(), label, old, new: crate::clip(&v, 200), val: None, kind: String::new(), note: String::new(), sheet: sheet.clone() };
                        if placeholder(&v) {
                            plan.open += 1;
                            ch.kind = "hold".into();
                            ch.note = if cur.is_some() { "A placeholder in the list: the value here is kept.".into() } else { "A placeholder in the list: still open.".into() };
                            plan.cells.push(Cell { status: "unknown", note: "A placeholder in the list.".into(), ..cl_ });
                            plan.changes.push(ch);
                            continue;
                        }
                        match convert(key, &q, &v, &c.unit, &size_unit, us) {
                            Ok(val) => {
                                let same = match (&val, cur) {
                                    (Val::Num(a), Some(b)) => b.num().is_some_and(|b| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1e-12)),
                                    (Val::Text(a), Some(b)) => a.trim().eq_ignore_ascii_case(b.text().trim()),
                                    _ => false,
                                };
                                if same {
                                    plan.same += 1;
                                    plan.cells.push(Cell { status: "same", ..cl_ });
                                    continue;
                                }
                                plan.cells.push(if cur.is_none() { Cell { status: "missing", note: "No value on the P&ID.".into(), ..cl_ } } else { Cell { status: "different", ..cl_ } });
                                ch.new = shown(&val, &q, us);
                                ch.val = Some(val);
                                ch.kind = "set".into();
                            }
                            Err(e) => {
                                plan.cells.push(Cell { status: "unknown", note: e.clone(), ..cl_ });
                                (ch.kind, ch.note) = ("bad".into(), e);
                            }
                        }
                        plan.changes.push(ch);
                    }
                    plan.matched.push(hit);
                }
                Err(note) => {
                    hit.note = note;
                    if create && hit.note.is_empty() && matches!(kind.as_str(), "instruments" | "equipment") && new_tags.insert(norm_id(&id)) {
                        let tag = crate::clip(&id, 60);
                        let class = Some(crate::register::guess_class(&tag)).filter(|c| crate::classes::get(c).is_some()).unwrap_or_else(|| if kind == "instruments" { "Instrument".into() } else { "Equipment".into() });
                        let mut data = Data::new();
                        data.insert("~reg".into(), Val::Text("1".into()));
                        for c in &cols {
                            let key = if c.key == "function" && attr(p, &class, "function").is_none() { "service" } else { c.key.as_str() };
                            let v = cell(row, c.col);
                            if v.is_empty() || placeholder(&v) {
                                plan.open += 1;
                                continue;
                            }
                            if let Some((_, q)) = attr(p, &class, key).filter(|_| !not_applicable(&v)) {
                                if let Ok(val) = convert(key, &q, &v, &c.unit, &size_unit, us) {
                                    data.insert(key.to_string(), val);
                                }
                            }
                        }
                        hit.note = "Made as an object not yet drawn.".into();
                        plan.new_objects.push(NewObj { sheet: sheet.clone(), row: excel_row, class, tag, data });
                    }
                    plan.no_object.push(hit);
                }
            }
        }
        plan.maps.push(map);
    }
    for kind in &kinds {
        for o in p.objects.iter().filter(|o| !hit_objs.contains(&o.id) && of_kind(p, o, kind)) {
            let tag = if o.class == LINE_CLASS { crate::graph::obj_number(p, o.id) } else if o.tag.trim().is_empty() { text(&o.data, "to_text") } else { o.tag.clone() };
            plan.no_row.push(Missing { kind: kind.clone(), obj: o.id, tag });
        }
    }
    if kinds.is_empty() {
        return Err("No worksheet here looks like an instrument index, equipment list, line list or tie-in schedule: none has a header row with a tag, line number or tie-in column.".into());
    }
    Ok(plan)
}

/// The plan's edit: every "set" change and every new object, as one undoable step.
pub fn op(plan: &Plan) -> Result<Op, String> {
    let mut ops: Vec<Op> = plan.changes.iter().filter(|c| c.kind == "set" && c.val.is_some()).map(|c| Op::SetData { ids: vec![c.obj], key: c.key.clone(), val: c.val.clone() }).collect();
    ops.extend(plan.new_objects.iter().map(|n| Op::AddObject { class: n.class.clone(), tag: n.tag.clone(), data: n.data.clone() }));
    if ops.is_empty() {
        return Err("Nothing to change: the lists agree with the plant, or only placeholders are new.".into());
    }
    Ok(Op::Batch { ops })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;

    /// A workbook from sheets of rows (every cell text, as typed).
    fn book(sheets: &[(&str, Vec<Vec<&str>>)]) -> Vec<u8> {
        let mut wb = rust_xlsxwriter::Workbook::new();
        for (name, rows) in sheets {
            let ws = wb.add_worksheet();
            ws.set_name(*name).unwrap();
            for (r, row) in rows.iter().enumerate() {
                for (c, v) in row.iter().enumerate() {
                    if !v.is_empty() {
                        ws.write_string(r as u32, c as u16, *v).unwrap();
                    }
                }
            }
        }
        wb.save_to_buffer().unwrap()
    }

    fn client_book() -> Vec<u8> {
        let instruments = vec![
            vec!["DEMO PLANT — INSTRUMENT INDEX"],
            vec!["Rev. A, for review"],
            vec![],
            vec!["Item", "Tag No.", "Function Code", "Instrument Description", "Category", "System", "P&ID No.", "Sheet(s)", "Remarks"],
            vec!["1", "LT-101", "LT", "Receiver level transmitter", "Field", "Process", "PID-100", "1", "HOLD"],
            vec!["2", "lic 101", "LIC", "Level controller", "DCS", "Process", "PID-100", "1", ""],
            vec!["3", "FT-201", "FT", "Feed flow transmitter", "Field", "Process", "PID-200", "1", "New"],
            vec!["4", "LV-101", "LV", "Receiver level valve", "Field", "Process", "PID-100", "1", ""],
            vec!["5", "TBA", "TT", "Future temperature", "", "", "", "", ""],
        ];
        let equipment = vec![
            vec!["EQUIPMENT LIST"],
            vec!["Notes: values in barg and °C unless shown."],
            vec!["Item", "Tag No.", "Description", "Skid / Location", "Key Data", "Qty", "Driver / Associated", "Des. Press. (barg)", "Des. Temp. (°C)", "P&ID Ref.", "Remarks"],
            vec!["1", "P-101A", "TBA", "Skid 1", "30 m3/h", "1", "Electric motor", "16", "65", "PID-100", ""],
            vec!["2", "V 101", "Receiver", "Skid 1", "12 m3", "1", "", "XXXX", "80", "PID-100", ""],
            vec!["3", "P-201", "Booster pump", "Skid 2", "", "1", "", "20", "", "PID-200", ""],
        ];
        let lines = vec![
            vec!["LINE LIST"],
            vec![],
            vec!["Item", "Line No.", "Size", "Unit", "Fluid Code", "Fluid", "Seq. No.", "Piping Class", "Suffix", "From", "To", "Op. Press.", "Op. Temp.", "Des. Press.", "Des. Temp."],
            vec!["1", "3\"-P-1003-A1A", "3", "in", "P", "Pump discharge", "1003", "A1A", "", "P-101A", "V-101", "4.5 barg", "HOLD", "30 barg", "65 °C"],
            vec!["2", "2\"-P-1005-A1A", "2\"", "in", "P", "PSV inlet", "1005", "A1A", "", "V-101", "PSV-101", "", "", "10 barg", ""],
            vec!["3", "6\"-P-9999-A1A", "150", "mm", "P", "Future", "9999", "A1A", "", "", "", "", "", "", ""],
        ];
        let tieins = vec![
            vec!["TIE-IN SCHEDULE"],
            vec!["Item", "TP / Tie-in No.", "Package / Skid", "Size", "Rating", "Service", "Fluid", "Connects To", "Connected TP", "Line No.", "Connection Type", "Off-page Ref.", "Status"],
            vec!["1", "TP-01", "Skid 1", "2\"", "150#", "Feed", "P", "Header", "TP-11", "2\"-P-1001-A1A", "Flanged", "PID-200", "Open"],
            vec!["2", "TP-02", "Skid 1", "2\"", "150#", "Return", "P", "Header", "TP-12", "", "Flanged", "HOLD", "Open"],
            vec!["3", "TP-03", "Skid 2", "1\"", "150#", "Drain", "P", "", "", "", "", "", ""],
        ];
        book(&[("Instrument Index", instruments), ("Equipment", equipment), ("Line List", lines), ("Tie-ins", tieins), ("Notes", vec![vec!["Just notes"], vec!["here"]])])
    }

    /// The pump example with two off-page connectors and a line known only by its sequence.
    fn project() -> Doc {
        let mut d = Doc::new(crate::examples::get("pump").unwrap());
        let s = d.p.sheets[0].id;
        d.apply(Op::AddItem { item: crate::model::Item { sheet: s, sym: "offpage".into(), x: 30.0, y: 250.0, ..Default::default() }, on: None, tag: "TP-01".into(), obj: None }).unwrap();
        let b = d.apply(Op::AddItem { item: crate::model::Item { sheet: s, sym: "offpage".into(), x: 30.0, y: 270.0, ..Default::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
        d.apply(Op::SetData { ids: vec![b], key: "to_text".into(), val: Some(Val::Text("TP-02 / PID-200".into())) }).unwrap();
        // Line 1005 drawn with its sequence number only.
        let l = d.p.objects.iter().find(|o| o.class == LINE_CLASS && text(&o.data, "seq") == "1005").unwrap().id;
        for k in ["size", "fluid", "class"] {
            d.apply(Op::SetData { ids: vec![l], key: k.into(), val: None }).unwrap();
        }
        assert_eq!(crate::graph::obj_number(&d.p, l), "1005");
        d
    }

    #[test]
    fn headers_are_found_and_mapped() {
        let maps = propose(&client_book()).unwrap();
        let k: Vec<(&str, Option<usize>)> = maps.iter().map(|m| (m.kind.as_str(), m.header)).collect();
        assert_eq!(k, [("instruments", Some(3)), ("equipment", Some(2)), ("lines", Some(2)), ("tieins", Some(1)), ("other", None)]);
        let key = |m: &SheetMap, h: &str| m.cols.iter().find(|c| c.header == h).map(|c| c.key.clone()).unwrap();
        let unit = |m: &SheetMap, h: &str| m.cols.iter().find(|c| c.header == h).map(|c| c.unit.clone()).unwrap();
        assert_eq!(key(&maps[0], "Tag No."), ID);
        assert_eq!(key(&maps[0], "Instrument Description"), "function");
        assert_eq!(key(&maps[0], "Function Code"), "");
        assert_eq!(key(&maps[0], "Remarks"), "ds_notes");
        assert_eq!((key(&maps[0], "P&ID No."), key(&maps[1], "P&ID Ref.")), ("pid".into(), "pid".into()), "the drawing a row is on");
        assert_eq!(key(&maps[1], "Description"), "service");
        assert_eq!(key(&maps[1], "Driver / Associated"), "driver");
        assert_eq!((key(&maps[1], "Des. Press. (barg)"), unit(&maps[1], "Des. Press. (barg)")), ("design_p".into(), "barg".into()));
        assert_eq!(key(&maps[1], "Des. Temp. (°C)"), "design_t");
        for (h, k) in [("Line No.", ID), ("Size", "size"), ("Unit", SIZE_UNIT), ("Fluid Code", "fluid"), ("Fluid", "service"), ("Seq. No.", "seq"), ("Piping Class", "class"), ("From", ""), ("Op. Press.", "oper_p"), ("Op. Temp.", "oper_t"), ("Des. Press.", "design_p"), ("Des. Temp.", "design_t")] {
            assert_eq!(key(&maps[2], h), k, "{h}");
        }
        assert_eq!(key(&maps[3], "TP / Tie-in No."), ID);
        assert_eq!(key(&maps[3], "Connected TP"), "");
        assert_eq!(key(&maps[3], "Line No."), "");
        assert_eq!(key(&maps[3], "Off-page Ref."), "to_text");
        assert!(maps[0].cols.iter().all(|c| c.known), "{:?}", maps[0].cols);
        // Words and values.
        assert_eq!(words("Design Pressure [barg]"), "des press");
        assert_eq!(words("Operating Temperature"), "op temp");
        assert_eq!(norm_id("2\"-p 101-a1a"), "2P101A1A");
        assert!(placeholder("HOLD") && placeholder(" tba ") && placeholder("XXXX") && placeholder("(HOLD)") && !placeholder("X") && !placeholder("150#"));
        assert_eq!(pipe_size("2\"", "").unwrap(), "2");
        assert_eq!(pipe_size("1 1/2 in", "").unwrap(), "1-1/2");
        assert_eq!(pipe_size("DN 50", "").unwrap(), "2");
        assert_eq!(pipe_size("150", "mm").unwrap(), "6");
        assert!(pipe_size("huge", "").is_err());
    }

    #[test]
    fn a_clients_lists_come_into_the_plant() {
        let mut d = project();
        let p = d.p.clone();
        let pl = plan(&p, &client_book(), &[], false).unwrap();
        let tag = |t: &str| p.objects.iter().find(|o| o.tag == t).unwrap().id;
        let by = |s: &str, id: &str| pl.matched.iter().find(|h| h.sheet == s && h.id == id).map(|h| (h.obj, h.by.clone()));
        // Matches: tags in any spelling, a line in full and one by its sequence, tie-ins by tag and text.
        assert_eq!(by("Instrument Index", "lic 101"), Some((tag("LIC-101"), "tag".into())));
        assert_eq!(by("Instrument Index", "LV-101"), Some((tag("LV-101"), "tag".into())));
        assert_eq!(by("Equipment", "V 101"), Some((tag("V-101"), "tag".into())));
        let l1003 = p.objects.iter().find(|o| o.class == LINE_CLASS && text(&o.data, "seq") == "1003").unwrap().id;
        let l1005 = p.objects.iter().find(|o| o.class == LINE_CLASS && text(&o.data, "seq") == "1005").unwrap().id;
        assert_eq!(by("Line List", "3\"-P-1003-A1A"), Some((l1003, "number".into())));
        assert_eq!(by("Line List", "2\"-P-1005-A1A"), Some((l1005, "sequence".into())));
        assert_eq!(by("Tie-ins", "TP-01").unwrap().1, "connector");
        assert_eq!(by("Tie-ins", "TP-02").unwrap().1, "connector");
        // Rows with no object; objects with no row.
        let none: Vec<&str> = pl.no_object.iter().map(|h| h.id.as_str()).collect();
        for t in ["FT-201", "TBA", "P-201", "6\"-P-9999-A1A", "TP-03"] {
            assert!(none.contains(&t), "{t} in {none:?}");
        }
        let missing: Vec<&str> = pl.no_row.iter().map(|m| m.tag.as_str()).collect();
        for t in ["PI-102", "T-101", "P-101B", "4\"-P-1001-A1A"] {
            assert!(missing.contains(&t), "{t} in {missing:?}");
        }
        assert!(!missing.contains(&"LT-101") && !missing.contains(&"P-101A"));
        // Conversions to SI with the unit in the header or the cell.
        let set = |obj: u32, k: &str| pl.changes.iter().find(|c| c.obj == obj && c.key == k && c.kind == "set").and_then(|c| c.val.clone());
        assert_eq!(set(tag("P-101A"), "design_p"), Some(Val::Num(16e5)));
        assert_eq!(set(tag("P-101A"), "driver"), Some(Val::Text("Electric motor".into())));
        assert!(matches!(set(tag("V-101"), "design_t"), Some(Val::Num(t)) if (t - 353.15).abs() < 1e-9));
        assert_eq!(set(l1003, "design_p"), Some(Val::Num(30e5)));
        assert_eq!(set(l1005, "size"), Some(Val::Text("2".into())));
        assert_eq!(set(l1005, "fluid"), Some(Val::Text("P".into())));
        assert_eq!(set(tag("LT-101"), "function"), Some(Val::Text("Receiver level transmitter".into())));
        // A valve's description is its service.
        assert_eq!(set(tag("LV-101"), "service"), Some(Val::Text("Receiver level valve".into())));
        // Placeholders: never written, counted; a filled value is never replaced by one.
        let hold = |obj: u32, k: &str| pl.changes.iter().any(|c| c.obj == obj && c.key == k && c.kind == "hold");
        assert!(hold(tag("P-101A"), "service") && hold(tag("V-101"), "design_p") && hold(tag("LT-101"), "ds_notes") && hold(l1003, "oper_t"));
        assert!(set(tag("P-101A"), "service").is_none());
        assert!(pl.open >= 5, "{}", pl.open);
        assert!(pl.same > 0, "unchanged values are counted, not listed");
        assert!(pl.changes.iter().all(|c| c.kind != "set" || !placeholder(&c.new)));
        // Applied as one edit; undone as one.
        let before = d.p.clone();
        d.apply(op(&pl).unwrap()).unwrap();
        assert_eq!(d.p.data_of(tag("P-101A")).get("design_p"), Some(&Val::Num(16e5)));
        assert_eq!(d.p.data_of(tag("P-101A")).get("service"), before.data_of(tag("P-101A")).get("service"));
        assert_eq!(crate::graph::obj_number(&d.p, l1005), "2\"-P-1005-A1A");
        assert!(plan(&d.p, &client_book(), &[], false).unwrap().changes.iter().all(|c| c.kind != "set"), "read again, nothing left to set");
        d.undo();
        assert_eq!(d.p, before);
    }

    #[test]
    fn mapping_can_be_changed_and_rows_become_objects() {
        let mut d = project();
        let bytes = client_book();
        let mut maps = propose(&bytes).unwrap();
        // The window leaves out the equipment's design pressure and reads the instruments' Category as location.
        maps[1].cols.iter_mut().filter(|c| c.key == "design_p").for_each(|c| c.key.clear());
        maps[0].cols.iter_mut().filter(|c| c.header == "Category").for_each(|c| c.key = "location".into());
        let pl = plan(&d.p, &bytes, &maps, true).unwrap();
        assert!(!pl.changes.iter().any(|c| c.key == "design_p" && c.sheet == "Equipment"));
        let lic = d.p.objects.iter().find(|o| o.tag == "LIC-101").unwrap().id;
        assert!(!pl.changes.iter().any(|c| c.obj == lic && c.key == "location"), "LIC-101 is in the DCS already");
        let lt = d.p.objects.iter().find(|o| o.tag == "LT-101").unwrap().id;
        assert!(pl.changes.iter().all(|c| !(c.obj == lt && c.key == "location")), "LT-101 is in the field already");
        // New objects for rows with no object: instruments and equipment only, not placeholders.
        let made: Vec<(&str, &str)> = pl.new_objects.iter().map(|n| (n.tag.as_str(), n.class.as_str())).collect();
        assert_eq!(made, [("FT-201", crate::classes::class_name_for("inst_field").as_str()), ("P-201", crate::classes::class_name_for("pump_cent").as_str())]);
        d.apply(op(&pl).unwrap()).unwrap();
        let ft = d.p.objects.iter().find(|o| o.tag == "FT-201").unwrap();
        assert_eq!(ft.data.get("function"), Some(&Val::Text("Feed flow transmitter".into())));
        assert_eq!(ft.data.get("pid"), Some(&Val::Text("PID-200".into())), "the drawing it is to go on");
        assert!(!d.p.items.iter().any(|i| i.obj == ft.id), "not drawn");
        assert_eq!(crate::register::status(&d.p, ft, true), "Not drawn");
        let p201 = d.p.objects.iter().find(|o| o.tag == "P-201").unwrap();
        assert_eq!(p201.data.get("service"), Some(&Val::Text("Booster pump".into())));
        // Nothing but placeholders: nothing to do; a workbook that is no list: refused.
        assert!(op(&Plan::default()).is_err());
        assert!(plan(&d.p, &book(&[("Notes", vec![vec!["a", "b"], vec!["c"]])]), &[], false).is_err());
        assert!(plan(&d.p, b"not a workbook", &[], false).is_err());
    }

    #[test]
    fn hostile_workbooks_never_panic() {
        let p = project().p;
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let words = ["Tag No.", "Line No.", "TP", "Des. Press. (barg)", "Op. Temp. [°F]", "Size", "Unit", "HOLD", "XXXX", "", "😀 P-101A «€»", "=1/0", "\u{0}\u{1}", "-1e308", "1e400 bar", "2\"", "DN 9999", "P-101A", "4\"-P-1001-A1A", "1001", "TP-01", "mm", "Seq. No.", "Description", "((((", "))", "[", "]", "Ü-ß"];
        for round in 0..40 {
            let sheets: Vec<(String, Vec<Vec<&str>>)> = (0..1 + next() % 3)
                .map(|i| {
                    let rows = (0..next() % 25).map(|_| (0..next() % 12).map(|_| words[(next() % words.len() as u64) as usize]).collect()).collect();
                    (format!("S{round}-{i}"), rows)
                })
                .collect();
            let refs: Vec<(&str, Vec<Vec<&str>>)> = sheets.iter().map(|(n, r)| (n.as_str(), r.clone())).collect();
            let bytes = book(&refs);
            if let Ok(maps) = propose(&bytes) {
                // Hostile mappings too: columns out of range, odd keys, headers past the end.
                let mut bad = maps.clone();
                for m in &mut bad {
                    m.header = m.header.map(|h| h + (next() % 40) as usize);
                    m.cols.push(ColMap { col: 9999, key: "design_p".into(), unit: "furlongs".into(), ..ColMap::default() });
                    m.cols.push(ColMap { col: 0, key: "x".repeat(500), ..ColMap::default() });
                }
                for (ms, create) in [(maps, true), (bad, false)] {
                    if let Ok(pl) = plan(&p, &bytes, &ms, create) {
                        if let Ok(o) = op(&pl) {
                            let mut d = Doc::new(p.clone());
                            let _ = d.apply(o);
                        }
                    }
                }
            }
        }
        // Damaged bytes.
        let good = client_book();
        for cut in [0, 10, good.len() / 2, good.len() - 1] {
            let _ = plan(&p, &good[..cut], &[], true);
        }
        let mut flipped = good.clone();
        for i in (100..flipped.len()).step_by(97) {
            flipped[i] ^= 0x5A;
        }
        let _ = plan(&p, &flipped, &[], true);
    }
}
