//! The project: plant objects (equipment, valves, instruments, line numbers…) in a plant hierarchy,
//! and their views: sheets, items (placed symbols, each a view of an object), lines (drawn pieces of
//! a line-number object, port to port), notes; settings; the project file (`file.rs`: SQLite; JSON
//! is the interchange and recovery form, and the 0.1 format). Positions are millimetres on the sheet, y down, so a
//! drawing prints at its true size. Engineering values are SI base units (Pa, K, m³/s, kg/s,
//! kg/m³, Pa·s, m, W); the window shows them in SI or US units.
//!
//! Damaged files open as far as possible: every sheet, item, line and note is read on its own, a
//! broken one is left out with a warning, and `normalize` repairs what remains (ids, references,
//! impossible numbers).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// The file format written by this version. Older formats are migrated when read.
pub const FORMAT: u32 = 4;
/// Coordinates are kept inside ±this many millimetres (a few times the largest sheet).
pub const MAX_COORD: f64 = 100_000.0;
/// The most of any one kind of thing a file may hold (far more than any real drawing).
pub const MAX_COUNT: usize = 200_000;
/// The most issued snapshots one sheet keeps.
pub const MAX_SNAPS: usize = 1000;

/// A value in an item's or line's data: a number (SI base units) or text.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Val {
    Num(f64),
    Text(String),
}

impl Val {
    pub fn num(&self) -> Option<f64> {
        match self {
            Val::Num(v) if v.is_finite() => Some(*v),
            Val::Text(t) => t.trim().parse().ok().filter(|v: &f64| v.is_finite()),
            _ => None,
        }
    }
    pub fn text(&self) -> String {
        match self {
            Val::Num(v) => crate::fmt_num(*v),
            Val::Text(t) => t.clone(),
        }
    }
}

pub type Data = BTreeMap<String, Val>;

/// The title block fields shared by every sheet.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Title {
    pub company: String,
    pub project: String,
    pub client: String,
    pub unit: String,
    pub by: String,
    pub checked: String,
    pub approved: String,
    /// The company title block's own fields, by name.
    pub extra: BTreeMap<String, String>,
}

/// A saved group: its symbols, lines and notes round (0, 0), and copies of their objects (tags and
/// data), so it can be placed in any project.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Assembly {
    pub name: String,
    pub items: Vec<Item>,
    pub lines: Vec<Line>,
    pub notes: Vec<Note>,
    pub objs: Vec<Obj>,
}

/// The data shown under every symbol of a class (and its subclasses), in the project's units.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct LabelRule {
    pub class: String,
    pub keys: Vec<String>,
}

/// A cell of a company title block, in millimetres from the block's top left corner.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TbCell {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The small caption at the top of the cell.
    pub label: String,
    /// What it shows: company, project, client, unit, title, number, rev, scale, sheet, date,
    /// by, checked, approved, logo, "text:<fixed text>" or "f:<field>" (a field of the template's own).
    pub field: String,
    /// Text height (mm).
    pub size: f64,
    pub bold: bool,
}

/// The title block: the standard one, or a company template.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TitleBlock {
    /// Use the company template (otherwise the standard block).
    pub on: bool,
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub cells: Vec<TbCell>,
}

/// One row of a sheet's revision table.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Rev {
    pub rev: String,
    pub date: String,
    pub desc: String,
    pub by: String,
    pub checked: String,
    pub approved: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sheet {
    pub id: u32,
    /// Drawing number, e.g. "PID-001".
    pub number: String,
    pub title: String,
    /// A3, A1, ANSI B or ANSI D (landscape).
    pub size: String,
    pub rev: String,
    pub date: String,
    pub scale: String,
    pub revs: Vec<Rev>,
    /// The legend sheet: drawn automatically with every symbol the project uses.
    pub legend: bool,
    /// An old drawing (read from DXF) shown faintly behind this sheet, to trace over.
    pub underlay: Option<Underlay>,
    /// A process flow diagram: its process lines are streams, with a stream table on the sheet.
    pub pfd: bool,
    /// The sheet as issued at each revision (Issue revision), oldest first.
    pub snaps: Vec<Snap>,
    /// Revision clouds round the changes since this issued revision ("" for none).
    pub clouds: String,
    /// Its drawing status (`sheetman::STATUSES`; "" for Draft).
    pub status: String,
    /// The old drawing behind it brings its own frame and title block (a converted PDF page, at
    /// full size on a sheet of its paper size): while it is shown and printed, the sheet's own
    /// frame is not drawn over it (0.11.11).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_frame: bool,
    /// Its drawing layer (0.11.14): plain drawing objects, such as a converted PDF page's lines and
    /// text. Shared, not copied, by undo; kept in the file's own table and never sent to the window
    /// (which asks for it by `drawing_rev`).
    #[serde(skip)]
    pub drawing: crate::drawing::DrawingRef,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub drawing_rev: String,
}

/// The sheet as issued at a revision. Its contents are shared, not copied, by undo; kept in the
/// file's own table and never sent to the window.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Snap {
    pub rev: String,
    pub date: String,
    #[serde(skip)]
    pub body: Option<std::sync::Arc<SnapBody>>,
}

/// What a sheet held when it was issued: its symbols, lines (with their drawn routes) and notes,
/// and the tag and data of every object drawn on it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SnapBody {
    pub items: Vec<Item>,
    pub lines: Vec<Line>,
    pub notes: Vec<Note>,
    pub routes: BTreeMap<u32, Vec<[f64; 2]>>,
    pub objs: BTreeMap<u32, (String, Data)>,
}

/// An old drawing behind a sheet: its shapes in their own millimetres (top left at 0, 0), placed
/// at (x, y) on the sheet and scaled by k.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Underlay {
    /// The file it came from.
    pub name: String,
    /// Its shapes, in the symbol language. Shared, not copied, by undo; kept in the file's own
    /// table and never sent to the window (which asks for the drawing by `rev`).
    #[serde(skip)]
    pub draw: std::sync::Arc<String>,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    pub k: f64,
    pub show: bool,
    /// Printed and exported with the sheet (off: only shown while drawing).
    pub print: bool,
    /// A fingerprint of `draw`, so the window fetches the drawing only when it changes.
    pub rev: String,
    /// A converted page's lines not yet part of the sheet (0.11.12), in the symbol language in its
    /// own millimetres: shown on request, used by Box to Symbol, and counted for how much is
    /// converted. Kept with `draw` in the file's own table, never sent to the window.
    #[serde(skip)]
    pub rest: std::sync::Arc<String>,
    /// A fingerprint of `rest`, so the window fetches it only when it changes.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rest_rev: String,
    /// The length of the page's lines when it was converted, and of those still not converted
    /// (millimetres, in its own size): how much of it is done.
    #[serde(skip_serializing_if = "zero")]
    pub total: f64,
    #[serde(skip_serializing_if = "zero")]
    pub rest_len: f64,
}

fn zero(v: &f64) -> bool {
    *v == 0.0
}

/// Underlays larger than this (in the symbol language) are refused.
pub const MAX_UNDERLAY: usize = 16 << 20;

/// How an underlay that is a picture starts: then a data URL of a PNG or JPEG, and (a PDF page,
/// 0.11.10) a line break and the page's words in the symbol language, not drawn (the picture
/// shows them) but read, by Tags to Place.
pub const IMAGE: &str = "IMG ";

/// A picture underlay's data URL and its words.
fn image_parts(draw: &str) -> Option<(&str, &str)> {
    let rest = draw.strip_prefix(IMAGE)?;
    Some(rest.split_once('\n').unwrap_or((rest, "")))
}

/// Is a picture underlay's data URL one we wrote (nothing but base64 after the header)?
pub fn image_ok(draw: &str) -> bool {
    let Some((url, _)) = image_parts(draw) else { return true };
    ["data:image/png;base64,", "data:image/jpeg;base64,"].iter().any(|h| url.strip_prefix(h).is_some_and(|b| b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=')))
}

impl Underlay {
    pub fn fingerprint(draw: &str) -> String {
        // FNV-1a.
        let mut h: u64 = 0xcbf29ce484222325;
        for b in draw.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }
    /// A picture underlay's data URL (0.13.0: what the scan reader reads).
    pub fn image_url(&self) -> Option<&str> {
        image_parts(&self.draw).map(|x| x.0)
    }
    /// A scanned drawing (a picture) rather than shapes.
    pub fn is_image(&self) -> bool {
        self.draw.starts_with(IMAGE)
    }
    /// The drawing as SVG in its own millimetres (placed by the window with x, y and k).
    pub fn svg(&self) -> String {
        match image_parts(&self.draw).map(|x| x.0) {
            Some(url) => format!("<image href=\"{url}\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" opacity=\"0.55\"/>", self.w, self.h),
            None => crate::symbols::svg(&crate::symbols::parse(&self.draw)),
        }
    }
    /// Its shapes placed on the sheet (none for a picture).
    pub fn prims(&self) -> Vec<crate::symbols::Prim> {
        use crate::symbols::Prim;
        let (k, x, y) = (self.k, self.x, self.y);
        let at = |p: [f64; 2]| [x + p[0] * k, y + p[1] * k];
        // A picture's shapes are its words, if it has any (a PDF page).
        let draw: &str = match image_parts(&self.draw) {
            Some((_, words)) => words,
            None => &self.draw,
        };
        crate::symbols::parse(draw)
            .into_iter()
            .map(|p| match p {
                Prim::Poly { pts, closed, fill, dash, w } => Prim::Poly { pts: pts.into_iter().map(at).collect(), closed, fill, dash, w },
                Prim::Circle { c, r, fill, w } => Prim::Circle { c: at(c), r: r * k, fill, w },
                Prim::Arc { c, r, a0, a1, w } => Prim::Arc { c: at(c), r: r * k, a0, a1, w },
                Prim::Text { p, h, s, anchor, bold } => Prim::Text { p: at(p), h: h * k, s, anchor, bold },
            })
            .collect()
    }
    fn normalize(&mut self) {
        let fin = |v: f64, d: f64| if v.is_finite() { v } else { d };
        self.k = fin(self.k, 1.0).clamp(1e-3, 1e3);
        self.x = fin(self.x, 0.0).clamp(-1e5, 1e5);
        self.y = fin(self.y, 0.0).clamp(-1e5, 1e5);
        self.w = fin(self.w, 0.0).clamp(0.0, 1e7);
        self.h = fin(self.h, 0.0).clamp(0.0, 1e7);
        self.name = crate::clip(&self.name, 120);
        if self.rev.is_empty() {
            self.rev = Self::fingerprint(&self.draw);
        }
    }
}

impl Default for Sheet {
    fn default() -> Self {
        Self { id: 0, number: "PID-001".into(), title: "Piping and instrument diagram".into(), size: "A3".into(), rev: "A".into(), date: String::new(), scale: "NTS".into(), revs: vec![], legend: false, underlay: None, pfd: false, snaps: vec![], clouds: String::new(), status: String::new(), own_frame: false, drawing: Default::default(), drawing_rev: String::new() }
    }
}

/// Paper sizes (landscape), millimetres.
pub const SIZES: &[(&str, f64, f64)] = &[("A3", 420.0, 297.0), ("A1", 841.0, 594.0), ("ANSI B", 431.8, 279.4), ("ANSI D", 863.6, 558.8)];

impl Sheet {
    pub fn dims(&self) -> (f64, f64) {
        SIZES.iter().find(|s| s.0 == self.size).map_or((420.0, 297.0), |s| (s.1, s.2))
    }
}

/// A placed symbol: equipment, a valve, an instrument, a fitting, an off-page connector or a mark.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    pub id: u32,
    pub sheet: u32,
    /// The symbol's key in the library (`symbols::get`).
    pub sym: String,
    pub x: f64,
    pub y: f64,
    /// Quarter turns clockwise, 0–3.
    pub rot: u8,
    /// Mirrored left to right (before the rotation).
    pub flip: bool,
    pub scale: f64,
    /// The object this symbol shows (its tag and data live there).
    pub obj: u32,
    /// Off-page connectors: the partner connector's id (0: none yet).
    pub link: u32,
    /// Drawn with a library symbol by the drawing standard: the Datum Schema symbol it stands for
    /// (empty: `sym` is what was placed).
    pub base: String,
    /// A virtual instrument: in the loops, lists, I/O and datasheets, not drawn on the sheet
    /// (a function in the control system, an alarm, a calculated tag). Drawn later by clearing it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub virt: bool,
}

impl Item {
    /// The Datum Schema symbol this item stands for: its own, the one the drawing standard
    /// replaced, or the one a library symbol is like. What the checks and lists go by.
    pub fn base_key(&self) -> String {
        if !self.base.is_empty() {
            return self.base.clone();
        }
        if self.sym.starts_with("x.") {
            if let Some(d) = crate::symlib::definition(&self.sym).filter(|d| !d.like.is_empty()) {
                return d.like;
            }
        }
        self.sym.clone()
    }
}

impl Default for Item {
    fn default() -> Self {
        Self { id: 0, sheet: 0, sym: String::new(), x: 0.0, y: 0.0, rot: 0, flip: false, scale: 1.0, obj: 0, link: 0, base: String::new(), virt: false }
    }
}

/// Line types (ISO 10628-2 for process lines, ISA-5.1 for signals).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Major,
    Minor,
    Utility,
    Pneumatic,
    Electric,
    Data,
    Capillary,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Major, Kind::Minor, Kind::Utility, Kind::Pneumatic, Kind::Electric, Kind::Data, Kind::Capillary];
    /// Process lines carry fluid (and a line number); the others carry signals.
    pub fn process(self) -> bool {
        matches!(self, Kind::Major | Kind::Minor | Kind::Utility)
    }
    pub fn name(self) -> &'static str {
        match self {
            Kind::Major => "Major process",
            Kind::Minor => "Minor process",
            Kind::Utility => "Utility",
            Kind::Pneumatic => "Pneumatic signal",
            Kind::Electric => "Electrical signal",
            Kind::Data => "Software or data link",
            Kind::Capillary => "Capillary",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Kind::Major => "major",
            Kind::Minor => "minor",
            Kind::Utility => "utility",
            Kind::Pneumatic => "pneumatic",
            Kind::Electric => "electric",
            Kind::Data => "data",
            Kind::Capillary => "capillary",
        }
    }
}

/// Where a line ends: on a symbol's port, on another line (a branch), or nowhere (an open end).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "at", rename_all = "lowercase")]
pub enum End {
    Port { item: u32, port: u8 },
    Line { line: u32, x: f64, y: f64 },
    Free { x: f64, y: f64 },
}

impl Default for End {
    fn default() -> Self {
        End::Free { x: 0.0, y: 0.0 }
    }
}

impl End {
    pub fn item(&self) -> Option<(u32, u8)> {
        match self {
            End::Port { item, port } => Some((*item, *port)),
            _ => None,
        }
    }
}

/// A drawn line from end `a` to end `b`. Flow runs a → b unless `flip`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Line {
    pub id: u32,
    pub sheet: u32,
    pub kind: Kind,
    pub a: End,
    pub b: End,
    /// Bend points the user placed; the route passes through them. Empty: routed automatically.
    pub pts: Vec<[f64; 2]>,
    pub flip: bool,
    /// The line-number object this piece belongs to (process lines); 0 for signal lines.
    pub obj: u32,
}

/// A plant object: an equipment item, a valve, an instrument, a line number (DEXPI's
/// PipingNetworkSystem)… The master of its data; symbols and line pieces are views of it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Obj {
    pub id: u32,
    /// A universally unique id, for exchange and for merging copies of a project later.
    pub uid: String,
    /// The object's class (0.1.5: the symbol key it was made from, or "PipingNetworkSystem").
    pub class: String,
    pub tag: String,
    /// The hierarchy node it sits in (an area).
    pub node: u32,
    pub data: Data,
}

/// The class of a line-number object.
pub const LINE_CLASS: &str = "PipingNetworkSystem";
/// The class of a line on a process flow diagram: a stream, numbered 1, 2, 3….
pub const STREAM_CLASS: &str = "Stream";
/// At most this many stream components.
pub const MAX_COMPONENTS: usize = 40;

/// An issued revision of an object's datasheet: its revision, status, date and who issued it,
/// with what the datasheet said then (so the next revision can mark what changed).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Issue {
    pub obj: u32,
    pub rev: String,
    pub status: String,
    /// The date as the person issuing it reads it (YYYY-MM-DD).
    pub date: String,
    pub by: String,
    pub note: String,
    /// "Section › Label" → the value with its unit as the datasheet showed it in SI units (bar, °C…).
    pub values: BTreeMap<String, String>,
}

/// The statuses a datasheet is issued with, in their usual order.
pub const STATUSES: [&str; 4] = ["Preliminary", "Issued for Enquiry", "Issued for Purchase", "As-built"];

/// A level of the plant hierarchy: plant › unit › area.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Node {
    pub id: u32,
    /// The node above (0: the project).
    pub parent: u32,
    /// "plant", "unit" or "area".
    pub level: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteKind {
    #[default]
    Note,
    Leader,
    Hold,
}

/// Free text, a note with a leader to a point, or a "Hold" cloud round an area that is not final.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Note {
    pub id: u32,
    pub sheet: u32,
    pub kind: NoteKind,
    pub x: f64,
    pub y: f64,
    /// The cloud's size (Hold) or the text's width (0: as long as the text).
    pub w: f64,
    pub h: f64,
    pub text: String,
    /// The leader's arrow point (Leader).
    pub to: [f64; 2],
}

/// Velocity and pressure-drop limits for one kind of service (SI: m/s, Pa per 100 m).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Limit {
    pub service: String,
    pub name: String,
    pub vmin: f64,
    pub vmax: f64,
    pub dp: f64,
}

impl Default for Limit {
    fn default() -> Self {
        Self { service: String::new(), name: String::new(), vmin: 0.0, vmax: 3.0, dp: 40_000.0 }
    }
}

/// Typical limits by service (editable in Options): velocity range and pressure drop per 100 m.
pub fn default_limits() -> Vec<Limit> {
    let l = |s: &str, n: &str, vmin: f64, vmax: f64, dp_kpa: f64| Limit { service: s.into(), name: n.into(), vmin, vmax, dp: dp_kpa * 1000.0 };
    vec![
        l("liquid", "Liquid, general", 0.5, 3.0, 40.0),
        l("suction", "Pump suction", 0.3, 1.5, 25.0),
        l("discharge", "Pump discharge", 1.0, 3.5, 45.0),
        l("drain", "Gravity drain", 0.3, 1.0, 5.0),
        l("gas", "Gas or vapour", 3.0, 20.0, 20.0),
        l("steam", "Steam", 10.0, 35.0, 25.0),
        l("twophase", "Two-phase", 3.0, 15.0, 50.0),
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// The line number format; tokens <size>, <fluid>, <seq>, <class>, <unit>.
    pub line_format: String,
    /// Check rules switched off (numbers 1–13).
    pub off: Vec<u8>,
    pub limits: Vec<Limit>,
    /// Pipe roughness for the friction factor (m); 0.045 mm is commercial steel.
    pub roughness: f64,
    /// Snap step on the sheet (mm).
    pub grid: f64,
    /// Hidden layers: process, utility, instrument, notes.
    pub hidden: Vec<String>,
    /// Attributes this project adds to classes (Options › Classes).
    pub user_attrs: Vec<crate::classes::UserAttr>,
    /// The company's datasheet layout (Options › Datasheets).
    pub ds_layout: DsLayout,
    /// The drawing standard: Datum Schema's symbols drawn with a library's.
    pub standard: Standard,
    /// The title block: standard, or the company's template.
    pub title_block: TitleBlock,
    /// The pipe specs (pipe classes) lines are built to.
    pub specs: Vec<crate::specs::PipeSpec>,
    /// How new tags are written.
    pub tag_format: crate::tags::TagFormat,
    /// The company's own rules (check 24).
    pub rules: Vec<crate::rules::UserRule>,
    /// The protections each class of equipment needs (the safety analysis, check 27).
    pub safety: Vec<crate::safety::Need>,
    /// The process cases, and the one whose values are on the drawing.
    pub cases: Vec<String>,
    pub case: String,
    /// Standard arrangements placed around equipment (Options › Arrangements).
    pub arrangements: Vec<crate::arrange::Arrangement>,
    /// Reports the user designed (columns, filters, grouping of a list or a class).
    pub reports: Vec<crate::reports::Report>,
    /// Saved groups of symbols and lines, placed again as one (a control valve station…).
    pub assemblies: Vec<Assembly>,
    /// The data shown under each kind of symbol on the drawing.
    pub labels: Vec<LabelRule>,
    /// The components of the process flow diagrams' streams (each stream's mass fractions are
    /// its data "x:<component>").
    pub components: Vec<String>,
    /// The HAZOP study: its nodes on the drawing and their worksheets.
    pub hazop: crate::hazop::Study,
    /// The pressure test packs.
    pub testpacks: crate::testpack::Packs,
    /// Problems accepted with a reason (kept for audit).
    pub accepted: Vec<crate::checks::Accepted>,
    /// Symbol libraries kept in this project only (a client's legend for this job), named as the
    /// user likes; they travel with the file.
    pub libraries: Vec<crate::symlib::Library>,
    /// Libraries (by id) left out of the Symbols panel for this project (unticked).
    pub libs_off: Vec<String>,
    /// Lists of abbreviations and codes this project follows (fluid codes, pipe classes…).
    pub codes: Vec<crate::abbrev::CodeList>,
}

/// A drawing standard: a library's name and, for each of Datum Schema's symbols, the library
/// symbol that draws it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Standard {
    pub library: String,
    pub map: BTreeMap<String, String>,
}

/// A company's datasheet layout: its form number, logo and footer, the rows it leaves out and the
/// order of the sections.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct DsLayout {
    /// The form's own number, printed on every datasheet (e.g. "IDS-001 rev 2").
    pub form: String,
    /// The company logo as a data URL (PNG, JPEG or SVG), at most `MAX_LOGO` characters.
    pub logo: String,
    /// A line printed at the foot of every datasheet.
    pub footer: String,
    /// Rows left out, as "Section › Label".
    pub hidden: Vec<String>,
    /// Section titles in the order to show them; sections not named follow in their usual order.
    pub order: Vec<String>,
}

/// The largest logo kept (as data URL text): about 200 KB of image.
pub const MAX_LOGO: usize = 280_000;

impl Default for Settings {
    fn default() -> Self {
        Self { line_format: "<size>-<fluid>-<seq>-<class>".into(), off: vec![], limits: default_limits(), roughness: 4.5e-5, grid: 2.5, hidden: vec![], user_attrs: vec![], ds_layout: DsLayout::default(), standard: Standard::default(), title_block: TitleBlock::default(), specs: vec![], tag_format: crate::tags::TagFormat::default(), rules: vec![], reports: vec![], arrangements: crate::arrange::starter(), safety: crate::safety::starter(), cases: crate::cases::default_cases(), case: "Normal".into(), assemblies: vec![], labels: vec![], components: vec![], hazop: crate::hazop::Study::default(), testpacks: crate::testpack::Packs::default(), accepted: vec![], libraries: vec![], libs_off: vec![], codes: vec![] }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Project {
    pub format: u32,
    pub name: String,
    /// "SI" or "US": how values are shown and typed. The file always keeps SI units.
    pub units: String,
    pub title: Title,
    /// The plant hierarchy and the plant objects.
    pub nodes: Vec<Node>,
    pub objects: Vec<Obj>,
    pub sheets: Vec<Sheet>,
    pub items: Vec<Item>,
    pub lines: Vec<Line>,
    pub notes: Vec<Note>,
    /// Issued datasheet revisions, oldest first.
    pub issues: Vec<Issue>,
    /// Copies of the library symbols this project uses (so it opens without the library).
    pub custom_syms: Vec<crate::symlib::CustomSym>,
    /// Review comments pinned to the sheets, oldest first.
    pub comments: Vec<crate::review::Comment>,
    pub settings: Settings,
    /// Sheets deleted, newest last, to bring back (kept in the file, not sent to the window).
    #[serde(skip)]
    pub bin: Vec<crate::sheetman::Binned>,
    /// The old drawings converted into this project, and where each converted symbol and line
    /// came from (0.12.0, `evidence.rs`).
    pub sources: Vec<crate::evidence::Source>,
    pub evidence: BTreeMap<u32, crate::evidence::Ev>,
    /// The next id for anything (sheets, items, lines and notes share one sequence).
    pub next: u32,
}

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    /// A new project with one blank A3 sheet.
    pub fn new() -> Self {
        let mut p = Self { format: FORMAT, name: "Project1".into(), units: "SI".into(), title: Title::default(), nodes: vec![], objects: vec![], sheets: vec![], items: vec![], lines: vec![], notes: vec![], issues: vec![], custom_syms: vec![], comments: vec![], settings: Settings::default(), bin: vec![], sources: vec![], evidence: BTreeMap::new(), next: 1 };
        let id = p.id();
        p.sheets.push(Sheet { id, ..Sheet::default() });
        p.default_nodes();
        p
    }

    /// Plant 1 › Unit 100 › Area 1, when there is no hierarchy yet. Returns the area to use.
    pub fn default_nodes(&mut self) -> u32 {
        if let Some(a) = self.nodes.iter().find(|n| n.level == "area") {
            return a.id;
        }
        let (pl, un, ar) = (self.id(), self.id(), self.id());
        self.nodes.push(Node { id: pl, parent: 0, level: "plant".into(), name: "Plant 1".into() });
        self.nodes.push(Node { id: un, parent: pl, level: "unit".into(), name: "Unit 100".into() });
        self.nodes.push(Node { id: ar, parent: un, level: "area".into(), name: "Area 1".into() });
        ar
    }

    /// "Plant 1 › Unit 100 › Area 1" for an area.
    pub fn node_path(&self, id: u32) -> String {
        let mut v = vec![];
        let mut at = id;
        while let Some(n) = self.nodes.iter().find(|n| n.id == at) {
            if v.len() > 10 {
                break;
            }
            v.push(n.name.clone());
            at = n.parent;
        }
        v.reverse();
        v.join(" › ")
    }

    /// The area new objects go in: the first area.
    pub fn default_area(&self) -> u32 {
        self.nodes.iter().find(|n| n.level == "area").map_or(0, |n| n.id)
    }

    /// A new object (with a fresh uid) in the default area; returns its id.
    pub fn new_obj(&mut self, class: &str, tag: &str) -> u32 {
        let id = self.id();
        let node = self.default_area();
        self.objects.push(Obj { id, uid: uid(id, &self.name), class: class.into(), tag: tag.into(), node, data: Data::new() });
        id
    }

    /// An object by id. Objects are kept in id order (`normalize`), so this is a binary search;
    /// a project out of order still finds its objects, more slowly.
    pub fn obj(&self, id: u32) -> Option<&Obj> {
        if id == 0 {
            return None;
        }
        match self.objects.binary_search_by_key(&id, |o| o.id) {
            Ok(i) => Some(&self.objects[i]),
            Err(_) => self.objects.iter().find(|o| o.id == id),
        }
    }
    pub fn obj_mut(&mut self, id: u32) -> Option<&mut Obj> {
        if id == 0 {
            return None;
        }
        match self.objects.binary_search_by_key(&id, |o| o.id) {
            Ok(i) => Some(&mut self.objects[i]),
            Err(_) => self.objects.iter_mut().find(|o| o.id == id),
        }
    }
    /// The tag of the object a symbol shows.
    pub fn tag_of(&self, it: &Item) -> &str {
        self.obj(it.obj).map_or("", |o| o.tag.as_str())
    }
    /// The data of the object a symbol or line piece shows.
    pub fn data_of(&self, obj: u32) -> &Data {
        static EMPTY: std::sync::OnceLock<Data> = std::sync::OnceLock::new();
        self.obj(obj).map_or_else(|| EMPTY.get_or_init(Data::new), |o| &o.data)
    }
    /// The object behind an id: an object itself, a symbol's object or a line piece's object.
    pub fn obj_id(&self, id: u32) -> Option<u32> {
        if self.obj(id).is_some() {
            return Some(id);
        }
        self.item(id).map(|i| i.obj).or_else(|| self.line(id).map(|l| l.obj)).filter(|o| *o != 0)
    }

    /// A fresh id.
    pub fn id(&mut self) -> u32 {
        let id = self.next.max(1);
        self.next = id.saturating_add(1);
        id
    }

    pub fn item(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|x| x.id == id)
    }
    pub fn line(&self, id: u32) -> Option<&Line> {
        self.lines.iter().find(|x| x.id == id)
    }
    pub fn sheet(&self, id: u32) -> Option<&Sheet> {
        self.sheets.iter().find(|x| x.id == id)
    }
    /// The sheet's position, 1 for the first.
    pub fn sheet_no(&self, id: u32) -> usize {
        self.sheets.iter().position(|s| s.id == id).map_or(0, |i| i + 1)
    }
    pub fn rule_on(&self, n: u8) -> bool {
        !self.settings.off.contains(&n)
    }

    /// Repairs what a file, an import or a random edit may have broken: ids unique and non-zero,
    /// references pointing at things that exist, numbers finite and in range, at least one sheet.
    /// Returns what it changed, in plain words.
    pub fn normalize(&mut self) -> Vec<String> {
        let mut w = vec![];
        let fix = |v: &mut f64, lo: f64, hi: f64, def: f64| {
            if !v.is_finite() {
                *v = def;
            }
            *v = v.clamp(lo, hi);
        };
        if self.units != "SI" && self.units != "US" {
            self.units = "SI".into();
        }
        // The project's own libraries, then the library symbols it carries, are known before anything
        // is drawn. A library's own notes (symbols left out) are not problems with the edit.
        let mut ids = HashSet::new();
        let libs: Vec<crate::symlib::Library> = std::mem::take(&mut self.settings.libraries).into_iter().take(50).map(|l| crate::symlib::validate(l).0).filter(|l| ids.insert(l.id.clone())).collect();
        for l in &libs {
            l.symbols.iter().for_each(crate::symlib::register);
        }
        self.settings.libraries = libs;
        self.settings.libs_off.retain(|x| !x.trim().is_empty());
        let mut cids = HashSet::new();
        self.settings.codes = std::mem::take(&mut self.settings.codes).into_iter().take(50).map(crate::abbrev::validate).filter(|l| cids.insert(l.id.clone())).collect();
        self.settings.libs_off.dedup();
        let (copies, mut lw) = crate::symlib::check_copies(std::mem::take(&mut self.custom_syms));
        w.append(&mut lw);
        self.custom_syms = copies;
        for c in &self.custom_syms {
            crate::symlib::register(c);
        }
        for (what, n) in [("sheets", self.sheets.len()), ("items", self.items.len()), ("lines", self.lines.len()), ("notes", self.notes.len())] {
            if n > MAX_COUNT {
                w.push(format!("The file had {n} {what}; only the first {MAX_COUNT} were kept."));
            }
        }
        self.sheets.truncate(MAX_COUNT);
        self.items.truncate(MAX_COUNT);
        self.lines.truncate(MAX_COUNT);
        self.notes.truncate(MAX_COUNT);
        // Unique, non-zero ids across everything; the next id above them all.
        let mut seen = HashSet::new();
        let mut dup = 0;
        let mut max = 0u32;
        let ids: Vec<u32> = self.sheets.iter().map(|x| x.id).chain(self.nodes.iter().map(|x| x.id)).chain(self.objects.iter().map(|x| x.id)).chain(self.items.iter().map(|x| x.id)).chain(self.lines.iter().map(|x| x.id)).chain(self.notes.iter().map(|x| x.id)).collect();
        for &i in &ids {
            max = max.max(i);
        }
        let mut next = max.saturating_add(1);
        let mut dropped = 0;
        let mut fresh = |id: &mut u32, seen: &mut HashSet<u32>| {
            if *id == 0 || !seen.insert(*id) {
                if next == u32::MAX {
                    dropped += 1;
                    return false;
                }
                *id = next;
                next += 1;
                seen.insert(*id);
                dup += 1;
            }
            true
        };
        self.sheets.retain_mut(|s| fresh(&mut s.id, &mut seen));
        self.nodes.retain_mut(|s| fresh(&mut s.id, &mut seen));
        self.objects.retain_mut(|s| fresh(&mut s.id, &mut seen));
        self.items.retain_mut(|s| fresh(&mut s.id, &mut seen));
        self.lines.retain_mut(|s| fresh(&mut s.id, &mut seen));
        self.notes.retain_mut(|s| fresh(&mut s.id, &mut seen));
        if dup > 0 {
            w.push(format!("{dup} repeated or missing ids were renumbered."));
        }
        if dropped > 0 {
            w.push(format!("{dropped} things were left out: the project has run out of ids."));
        }
        self.next = self.next.max(next);
        if self.sheets.is_empty() {
            let id = self.id();
            self.sheets.push(Sheet { id, ..Sheet::default() });
            w.push("The file had no sheets; a blank one was added.".into());
        }
        for s in &mut self.sheets {
            if !SIZES.iter().any(|z| z.0 == s.size) {
                s.size = "A3".into();
            }
            if !s.status.is_empty() && !crate::sheetman::STATUSES.contains(&s.status.as_str()) {
                w.push(format!("A sheet's status is one of {}.", crate::sheetman::STATUSES.join(", ")));
                s.status.clear();
            }
            s.revs.truncate(50);
            if let Some(u) = s.underlay.as_mut() {
                u.normalize();
            }
            if s.underlay.as_ref().is_some_and(|u| u.draw.is_empty() || u.draw.len() > MAX_UNDERLAY || !image_ok(&u.draw)) {
                s.underlay = None;
            }
            // What is left to convert: within bounds, else none (the counts follow).
            if let Some(u) = s.underlay.as_mut() {
                if u.rest.len() > MAX_UNDERLAY {
                    u.rest = Default::default();
                }
                if u.rest.is_empty() {
                    u.rest_rev.clear();
                    u.rest_len = 0.0;
                }
                u.total = if u.total.is_finite() { u.total.clamp(0.0, 1e9) } else { 0.0 };
                u.rest_len = if u.rest_len.is_finite() { u.rest_len.clamp(0.0, u.total) } else { 0.0 };
            }
            // Snapshots without their contents (never issued here) are dropped; one per revision.
            s.snaps.retain(|x| x.body.is_some() && !x.rev.trim().is_empty());
            // At most MAX_SNAPS, the newest kept (0.11.26; the first 60 were kept before).
            if s.snaps.len() > MAX_SNAPS {
                w.push(format!("Sheet {} had {} issued revisions; the {MAX_SNAPS} newest were kept.", crate::clip(&s.number, 40), s.snaps.len()));
                s.snaps.drain(..s.snaps.len() - MAX_SNAPS);
            }
            let mut seen = HashSet::new();
            s.snaps.retain(|x| seen.insert(x.rev.clone()));
            for x in &mut s.snaps {
                x.rev = crate::clip(&x.rev, 12);
                x.date = crate::clip(&x.date, 20);
            }
            if !s.clouds.is_empty() && !s.snaps.iter().any(|x| x.rev == s.clouds) {
                s.clouds.clear();
            }
        }
        let sheets: HashSet<u32> = self.sheets.iter().map(|s| s.id).collect();
        let first = self.sheets[0].id;
        let mut moved = 0;
        for it in &mut self.items {
            if !sheets.contains(&it.sheet) {
                it.sheet = first;
                moved += 1;
            }
            fix(&mut it.x, -MAX_COORD, MAX_COORD, 0.0);
            fix(&mut it.y, -MAX_COORD, MAX_COORD, 0.0);
            fix(&mut it.scale, 0.25, 4.0, 1.0);
            it.rot %= 4;
            if crate::symbols::get(&it.sym).is_none() {
                w.push(format!("Symbol \"{}\" is not in this version's library; it is shown as a box.", crate::clip(&it.sym, 40)));
                it.sym = "unknown".into();
            }
        }
        self.skin();
        let items: BTreeMap<u32, (u32, usize)> = self.items.iter().map(|i| (i.id, (i.sheet, crate::symbols::get(&i.sym).map_or(0, |s| s.ports.len())))).collect();
        for it in &mut self.items {
            if it.link != 0 && (it.link == it.id || !items.contains_key(&it.link)) {
                it.link = 0;
            }
        }
        // Partners point at each other.
        let links: BTreeMap<u32, u32> = self.items.iter().filter(|i| i.link != 0).map(|i| (i.id, i.link)).collect();
        for it in &mut self.items {
            if it.link != 0 && links.get(&it.link) != Some(&it.id) {
                it.link = 0;
            }
        }
        for n in &mut self.notes {
            if !sheets.contains(&n.sheet) {
                n.sheet = first;
                moved += 1;
            }
            let [tx, ty] = &mut n.to;
            for v in [&mut n.x, &mut n.y, tx, ty] {
                fix(v, -MAX_COORD, MAX_COORD, 0.0);
            }
            fix(&mut n.w, 0.0, MAX_COORD, 0.0);
            fix(&mut n.h, 0.0, MAX_COORD, 0.0);
            if n.text.len() > 4000 {
                n.text = crate::clip(&n.text, 4000);
            }
        }
        let line_ids: BTreeMap<u32, u32> = self.lines.iter().map(|l| (l.id, l.sheet)).collect();
        let mut loose = 0;
        for l in &mut self.lines {
            if !sheets.contains(&l.sheet) {
                l.sheet = first;
                moved += 1;
            }
            let sheet = l.sheet;
            let id = l.id;
            for e in [&mut l.a, &mut l.b] {
                let ok = match e {
                    End::Port { item, port } => items.get(item).is_some_and(|(s, n)| *s == sheet && (*port as usize) < *n),
                    End::Line { line, x, y } => {
                        fix(x, -MAX_COORD, MAX_COORD, 0.0);
                        fix(y, -MAX_COORD, MAX_COORD, 0.0);
                        *line != id && line_ids.get(line) == Some(&sheet)
                    }
                    End::Free { x, y } => {
                        fix(x, -MAX_COORD, MAX_COORD, 0.0);
                        fix(y, -MAX_COORD, MAX_COORD, 0.0);
                        true
                    }
                };
                if !ok {
                    *e = End::Free { x: 0.0, y: 0.0 };
                    loose += 1;
                }
            }
            l.pts.truncate(200);
            for p in &mut l.pts {
                fix(&mut p[0], -MAX_COORD, MAX_COORD, 0.0);
                fix(&mut p[1], -MAX_COORD, MAX_COORD, 0.0);
            }
        }
        if moved > 0 {
            w.push(format!("{moved} things on a missing sheet were moved to the first sheet."));
        }
        w.extend(self.normalize_objects());
        if loose > 0 {
            w.push(format!("{loose} line ends pointed at something missing and were left open."));
        }
        let s = &mut self.settings;
        fix(&mut s.roughness, 0.0, 0.01, 4.5e-5);
        fix(&mut s.grid, 0.5, 20.0, 2.5);
        s.off.retain(|n| (1..=crate::checks::RULES).contains(n));
        s.off.sort_unstable();
        s.off.dedup();
        if s.limits.is_empty() {
            s.limits = default_limits();
        }
        for l in &mut s.limits {
            fix(&mut l.vmin, 0.0, 1000.0, 0.0);
            fix(&mut l.vmax, 0.0, 1000.0, 3.0);
            fix(&mut l.dp, 0.0, 1e9, 40_000.0);
        }
        let l = &mut s.ds_layout;
        let image = ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/svg+xml;base64,"].iter().any(|h| l.logo.starts_with(h));
        if !l.logo.is_empty() && (!image || l.logo.len() > MAX_LOGO) {
            l.logo.clear();
            w.push("The datasheet logo was not a PNG, JPEG or SVG image of at most 200 KB; it was removed.".into());
        }
        l.form = crate::clip(&l.form, 80);
        l.footer = crate::clip(&l.footer, 300);
        l.hidden.truncate(2000);
        l.hidden.retain(|h| h.len() <= 200);
        l.order.truncate(50);
        l.order.retain(|h| h.len() <= 100);
        s.title_block.normalize();
        crate::specs::normalize(&mut s.specs);
        s.tag_format.normalize();
        crate::rules::normalize(&mut s.rules);
        crate::reports::normalize(&mut s.reports);
        crate::arrange::normalize(&mut s.arrangements);
        crate::cases::normalize(&mut s.cases, &mut s.case);
        crate::safety::normalize(&mut s.safety);
        crate::checks::normalize_accepted(&mut s.accepted);
        s.assemblies.truncate(200);
        let mut seen_a = HashSet::new();
        s.assemblies.retain(|a| !a.name.trim().is_empty() && seen_a.insert(a.name.trim().to_lowercase()));
        for a in &mut s.assemblies {
            a.name = crate::clip(a.name.trim(), 60);
            a.items.truncate(500);
            a.lines.truncate(500);
            a.notes.truncate(100);
            a.objs.truncate(1000);
            let ok = |v: f64| v.is_finite() && v.abs() <= MAX_COORD;
            a.items.retain(|i| ok(i.x) && ok(i.y) && crate::symbols::get(&i.sym).is_some());
            a.notes.retain(|n| ok(n.x) && ok(n.y));
        }
        s.labels.truncate(100);
        s.labels.retain(|l| !l.class.trim().is_empty());
        for l in &mut s.labels {
            l.class = crate::clip(l.class.trim(), 80);
            l.keys.truncate(6);
            l.keys.retain(|k| !k.trim().is_empty() && k.len() <= 64);
        }
        let t = &mut self.title;
        t.extra = std::mem::take(&mut t.extra).into_iter().filter(|(k, _)| !k.trim().is_empty()).take(40).map(|(k, v)| (crate::clip(k.trim(), 40), crate::clip(&v, 200))).collect();
        // A virtual item is an instrument with no line on it: anything else is drawn again.
        let ended: HashSet<u32> = self.lines.iter().flat_map(|l| [l.a.item(), l.b.item()]).flatten().map(|x| x.0).collect();
        for it in self.items.iter_mut().filter(|i| i.virt) {
            let ok = crate::symbols::get(&it.sym).is_some_and(|s| s.cat == crate::symbols::Cat::Instrument);
            if !ok || ended.contains(&it.id) {
                it.virt = false;
                w.push(if ok { format!("{} has lines on it: take them off before making it virtual.", it.id) } else { "Only instruments (bubbles) can be virtual.".into() });
            }
        }
        let drawn: HashSet<u32> = self.items.iter().map(|i| i.id).chain(self.lines.iter().map(|l| l.id)).collect();
        crate::hazop::normalize(&mut self.settings.hazop, &|i| drawn.contains(&i));
        let line_objs: HashSet<u32> = self.lines.iter().filter(|l| l.kind.process()).map(|l| l.obj).filter(|o| *o != 0).collect();
        crate::testpack::normalize(&mut self.settings.testpacks, &|o| line_objs.contains(&o));
        let s = &mut self.settings;
        let mut seen = HashSet::new();
        s.components = std::mem::take(&mut s.components).into_iter().map(|c| crate::clip(c.trim(), 40)).filter(|c| !c.is_empty() && seen.insert(c.to_lowercase())).take(MAX_COMPONENTS).collect();
        if s.line_format.trim().is_empty() || s.line_format.len() > 200 {
            s.line_format = Settings::default().line_format;
        }
        self.format = FORMAT;
        // Evidence only for what is there, with its source (0.12.0).
        crate::evidence::normalize(self);
        w
    }

    /// The drawing standard applied: every item drawn with the library symbol its base symbol
    /// maps to (or with its base again when the standard no longer maps it), its lines moved to
    /// the port of the same name; then the copies of library symbols brought in step with use.
    fn skin(&mut self) {
        use crate::symbols::{self, Place, Sym};
        let map = &self.settings.standard.map;
        let mut moves: Vec<(u32, &'static Sym, &'static Sym, Item)> = vec![];
        for it in &mut self.items {
            let base = if it.base.is_empty() { it.sym.clone() } else { it.base.clone() };
            let want = map.get(&base).filter(|k| symbols::get(k).is_some()).cloned().unwrap_or_else(|| base.clone());
            if want == it.sym || symbols::get(&base).is_none() {
                continue;
            }
            let (Some(old), Some(new)) = (symbols::get(&it.sym), symbols::get(&want)) else { continue };
            let before = it.clone();
            it.sym = want.clone();
            it.base = if want == base { String::new() } else { base };
            moves.push((it.id, old, new, before));
        }
        // A port of the old symbol on the new: the same name, else the nearest of its kind.
        let remap = |old: &Sym, new: &Sym, k: u8| -> Option<u8> {
            let op = old.ports.get(k as usize)?;
            if let Some(i) = new.ports.iter().position(|q| q.name == op.name && q.signal == op.signal) {
                return Some(i as u8);
            }
            let (ox, oy) = (op.x / old.w.max(1e-9), op.y / old.h.max(1e-9));
            new.ports.iter().enumerate().filter(|(_, q)| q.signal == op.signal).min_by(|a, b| {
                let d = |q: &crate::symbols::Port| (q.x / new.w.max(1e-9) - ox).powi(2) + (q.y / new.h.max(1e-9) - oy).powi(2);
                d(a.1).total_cmp(&d(b.1))
            }).map(|x| x.0 as u8)
        };
        for (id, old, new, before) in moves {
            for l in &mut self.lines {
                for e in [&mut l.a, &mut l.b] {
                    if let End::Port { item, port } = *e {
                        if item == id {
                            *e = match remap(old, new, port) {
                                Some(k) => End::Port { item, port: k },
                                None => {
                                    let q = old.ports.get(port as usize).map_or([before.x, before.y], |q| Place::of(&before).pt([q.x, q.y]));
                                    End::Free { x: q[0], y: q[1] }
                                }
                            };
                        }
                    }
                }
            }
        }
        // Copies of exactly the library symbols in use (drawn, or named by the standard).
        let used: std::collections::BTreeSet<String> = self.items.iter().map(|i| i.sym.clone()).chain(self.settings.standard.map.values().cloned()).filter(|k| k.starts_with("x.")).collect();
        self.custom_syms.retain(|c| used.contains(&c.key));
        for k in &used {
            if !self.custom_syms.iter().any(|c| &c.key == k) {
                if let Some(d) = crate::symlib::definition(k) {
                    self.custom_syms.push(d);
                }
            }
        }
        self.settings.standard.map.retain(|k, v| crate::symbols::builtin(k).is_some() && crate::symbols::get(v).is_some());
    }

    /// The hierarchy and the objects: nodes form a tree of known levels, every object sits in an
    /// area, every symbol and every process line piece has an object, data values are finite.
    fn normalize_objects(&mut self) -> Vec<String> {
        let mut w = vec![];
        // In id order, for `obj`'s binary search (stable: equal ids, repaired below, keep their order).
        if !self.objects.windows(2).all(|x| x[0].id <= x[1].id) {
            self.objects.sort_by_key(|o| o.id);
        }
        let ids: HashSet<u32> = self.nodes.iter().map(|n| n.id).collect();
        for n in &mut self.nodes {
            if !["plant", "unit", "area"].contains(&n.level.as_str()) {
                n.level = "area".into();
            }
            if n.parent == n.id || (n.parent != 0 && !ids.contains(&n.parent)) {
                n.parent = 0;
            }
            n.name = crate::clip(&n.name, 120);
        }
        // Loops in the tree are broken at the node that closes them.
        let parents: BTreeMap<u32, u32> = self.nodes.iter().map(|n| (n.id, n.parent)).collect();
        for n in &mut self.nodes {
            let (mut at, mut steps) = (n.parent, 0);
            while at != 0 && steps <= parents.len() {
                if at == n.id {
                    n.parent = 0;
                    break;
                }
                at = parents.get(&at).copied().unwrap_or(0);
                steps += 1;
            }
        }
        let area = self.default_nodes();
        let areas: HashSet<u32> = self.nodes.iter().filter(|n| n.level == "area").map(|n| n.id).collect();
        let mut uids = HashSet::new();
        for o in &mut self.objects {
            // 0.1.5 files named objects by their symbol: give them the symbol's class.
            if crate::classes::get(&o.class).is_none() {
                if let Some(c) = crate::classes::for_symbol(&o.class) {
                    o.class = c.name.clone();
                }
            }
            if !areas.contains(&o.node) {
                o.node = area;
            }
            o.data.retain(|_, v| !matches!(v, Val::Num(x) if !x.is_finite()));
            o.tag = crate::clip(&o.tag, 60);
            if o.uid.is_empty() || !uids.insert(o.uid.clone()) {
                o.uid = uid(o.id, &self.name);
                uids.insert(o.uid.clone());
            }
        }
        let objs: HashSet<u32> = self.objects.iter().map(|o| o.id).collect();
        let mut missing: Vec<(bool, usize)> = vec![];
        for (i, it) in self.items.iter().enumerate() {
            if !objs.contains(&it.obj) {
                missing.push((true, i));
            }
        }
        for (i, l) in self.lines.iter().enumerate() {
            if l.kind.process() && !objs.contains(&l.obj) {
                missing.push((false, i));
            } 
        }
        for (item, i) in &missing {
            let class = if *item { crate::classes::class_name_for(&self.items[*i].sym) } else { LINE_CLASS.to_string() };
            let o = self.new_obj(&class, "");
            if *item { self.items[*i].obj = o } else { self.lines[*i].obj = o }
        }
        if !missing.is_empty() {
            w.push(format!("{} symbols or lines had no object; blank ones were made.", missing.len()));
        }
        for l in &mut self.lines {
            if !l.kind.process() && !objs.contains(&l.obj) {
                l.obj = 0;
            }
        }
        self.streams();
        crate::propagate::run(self);
        crate::sync::mark(self);
        crate::review::normalize(self);
        // Issued revisions belong to their object and go with it.
        self.issues.retain(|i| objs.contains(&i.obj));
        for i in &mut self.issues {
            i.rev = crate::clip(&i.rev, 12);
            if !STATUSES.contains(&i.status.as_str()) {
                i.status = STATUSES[0].into();
            }
            i.date = crate::clip(&i.date, 20);
            i.by = crate::clip(&i.by, 80);
            i.note = crate::clip(&i.note, 400);
            i.values.retain(|k, v| k.len() <= 200 && v.len() <= 1000);
        }
        w
    }
}

impl Project {
    /// Process lines on a process flow diagram are streams, and the rest line numbers: each
    /// object's class follows the sheets its lines are drawn on. Streams without a number get the
    /// next free one.
    fn streams(&mut self) {
        let pfd: HashSet<u32> = self.sheets.iter().filter(|s| s.pfd).map(|s| s.id).collect();
        let mut want: BTreeMap<u32, bool> = BTreeMap::new();
        for l in self.lines.iter().filter(|l| l.kind.process() && l.obj != 0) {
            *want.entry(l.obj).or_insert(false) |= pfd.contains(&l.sheet);
        }
        for o in &mut self.objects {
            if let Some(&stream) = want.get(&o.id) {
                let class = if stream { STREAM_CLASS } else { LINE_CLASS };
                if o.class != class {
                    o.class = class.into();
                }
            }
        }
        let mut used: HashSet<u64> = self.objects.iter().filter(|o| o.class == STREAM_CLASS).filter_map(|o| o.data.get("number")).filter_map(|v| v.text().trim().parse().ok()).collect();
        let mut n = 1u64;
        for o in self.objects.iter_mut().filter(|o| o.class == STREAM_CLASS && want.contains_key(&o.id)) {
            if o.data.get("number").is_none_or(|v| v.text().trim().is_empty()) {
                while used.contains(&n) {
                    n += 1;
                }
                used.insert(n);
                o.data.insert("number".into(), Val::Text(n.to_string()));
            }
        }
    }
}

impl TitleBlock {
    /// Sizes and cells made sound: the block between 60 × 15 mm and 400 × 150 mm, at most 60
    /// cells, each inside the block with a readable text height.
    fn normalize(&mut self) {
        let fin = |v: f64, d: f64| if v.is_finite() { v } else { d };
        self.w = fin(self.w, 180.0).clamp(60.0, 400.0);
        self.h = fin(self.h, 44.0).clamp(15.0, 150.0);
        self.name = crate::clip(self.name.trim(), 80);
        self.cells.truncate(60);
        if self.cells.is_empty() {
            self.on = false;
        }
        let (bw, bh) = (self.w, self.h);
        for c in &mut self.cells {
            c.x = fin(c.x, 0.0).clamp(0.0, bw - 2.0);
            c.y = fin(c.y, 0.0).clamp(0.0, bh - 2.0);
            c.w = fin(c.w, 20.0).clamp(2.0, bw - c.x);
            c.h = fin(c.h, 8.0).clamp(2.0, bh - c.y);
            c.size = fin(c.size, 2.5).clamp(1.0, 10.0);
            c.label = crate::clip(&c.label, 40);
            c.field = crate::clip(c.field.trim(), 120);
        }
    }
}

/// A version-4-style unique id made from the clock, the process and a counter (no extra crate).
pub fn uid(seed: u32, salt: &str) -> String {
    use std::hash::{Hash, Hasher};
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (seed, salt, std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())).hash(&mut h);
    let a = h.finish();
    a.hash(&mut h);
    let b = h.finish();
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xffff, a & 0xfff, 0x8000 | (b >> 48) & 0x3fff, b & 0xffff_ffff_ffff)
}

/// Reads a `.dschema` file: each part on its own, so a damaged one is left out instead of the
/// whole file failing. Returns the project and what was repaired.
pub fn from_json(text: &str) -> Result<(Project, Vec<String>), String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("This is not a Datum Schema file (it is not valid JSON: {e})."))?;
    let o = v.as_object().ok_or("This is not a Datum Schema file.")?;
    let format = o.get("format").and_then(|f| f.as_u64()).unwrap_or(0);
    if format > FORMAT as u64 {
        return Err(format!("This file was saved by a newer Datum Schema (format {format}). Update Datum Schema to open it."));
    }
    let mut w = vec![];
    let mut p = Project { sheets: vec![], ..Project::new() };
    let part = |key: &str, w: &mut Vec<String>| -> Option<serde_json::Value> {
        let x = o.get(key)?;
        Some(x.clone()).filter(|x| !x.is_null()).or_else(|| {
            w.push(format!("The file's {key} were empty."));
            None
        })
    };
    if let Some(n) = o.get("name").and_then(|n| n.as_str()) {
        p.name = crate::clip(n, 200);
    }
    if let Some(u) = o.get("units").and_then(|n| n.as_str()) {
        p.units = u.into();
    }
    p.next = o.get("next").and_then(|n| n.as_u64()).map_or(1, |n| n.min(u32::MAX as u64) as u32);
    if let Some(t) = part("title", &mut w) {
        p.title = serde_json::from_value(t).unwrap_or_else(|_| {
            w.push("The title block could not be read; it is blank.".into());
            Title::default()
        });
    }
    if let Some(s) = part("settings", &mut w) {
        p.settings = serde_json::from_value(s).unwrap_or_else(|_| {
            w.push("The project settings could not be read; the defaults are used.".into());
            Settings::default()
        });
    }
    fn list<T: serde::de::DeserializeOwned>(v: Option<serde_json::Value>, what: &str, w: &mut Vec<String>) -> Vec<T> {
        let Some(serde_json::Value::Array(a)) = v else { return vec![] };
        let n = a.len();
        let out: Vec<T> = a.into_iter().take(MAX_COUNT).filter_map(|x| serde_json::from_value(x).ok()).collect();
        if out.len() < n.min(MAX_COUNT) {
            w.push(format!("{} {what} could not be read and were left out.", n.min(MAX_COUNT) - out.len()));
        }
        out
    }
    p.sheets = list(part("sheets", &mut w), "sheets", &mut w);
    p.nodes = list(part("nodes", &mut w), "hierarchy levels", &mut w);
    p.objects = list(part("objects", &mut w), "objects", &mut w);
    let raw_items = part("items", &mut w);
    let raw_lines = part("lines", &mut w);
    p.items = list(raw_items.clone(), "symbols", &mut w);
    p.lines = list(raw_lines.clone(), "lines", &mut w);
    p.notes = list(part("notes", &mut w), "notes", &mut w);
    p.issues = list(o.get("issues").cloned(), "datasheet revisions", &mut w);
    p.custom_syms = list(o.get("custom_syms").cloned(), "library symbols", &mut w);
    p.comments = list(o.get("comments").cloned(), "review comments", &mut w);
    if format < 2 {
        migrate_1(&mut p, raw_items, raw_lines);
        w.push("This file was made by Datum Schema 0.1.4 or earlier; it now keeps its symbols' and lines' data in plant objects (save it to keep the new form).".into());
    }
    w.extend(p.normalize());
    Ok((p, w))
}

/// Format 1 (0.1.0–0.1.4) kept tags and data on symbols and line pieces. Each symbol becomes an
/// object; line pieces joined through in-line symbols or off-page pairs with the same line number
/// data become one line-number object.
fn migrate_1(p: &mut Project, raw_items: Option<serde_json::Value>, raw_lines: Option<serde_json::Value>) {
    let arr = |v: Option<serde_json::Value>| -> Vec<serde_json::Value> { match v { Some(serde_json::Value::Array(a)) => a, _ => vec![] } };
    let field = |v: &serde_json::Value, k: &str| -> (u32, Option<serde_json::Value>) { (v.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as u32, v.get(k).cloned()) };
    p.default_nodes();
    let items = arr(raw_items);
    for raw in &items {
        let (id, tag) = field(raw, "tag");
        let data: Data = raw.get("data").and_then(|d| serde_json::from_value(d.clone()).ok()).unwrap_or_default();
        let Some(i) = p.items.iter().position(|x| x.id == id) else { continue };
        let sym = crate::classes::class_name_for(&p.items[i].sym);
        let o = p.new_obj(&sym, tag.as_ref().and_then(|t| t.as_str()).unwrap_or(""));
        if let Some(ob) = p.obj_mut(o) {
            ob.data = data;
        }
        p.items[i].obj = o;
    }
    let lines = arr(raw_lines);
    let mut data_of: BTreeMap<u32, Data> = BTreeMap::new();
    for raw in &lines {
        let id = raw.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        let d: Data = raw.get("data").and_then(|d| serde_json::from_value(d.clone()).ok()).unwrap_or_default();
        data_of.insert(id, d);
    }
    let key = |d: &Data| ["size", "fluid", "seq", "class", "number"].map(|k| d.get(k).map(|v| v.text()).unwrap_or_default());
    // Union line pieces through in-line symbols and off-page pairs when their numbers agree.
    let proc: Vec<u32> = p.lines.iter().filter(|l| l.kind.process()).map(|l| l.id).collect();
    let mut parent: BTreeMap<u32, u32> = proc.iter().map(|&l| (l, l)).collect();
    fn find(par: &mut BTreeMap<u32, u32>, x: u32) -> u32 {
        let mut r = x;
        while par[&r] != r {
            r = par[&r];
        }
        par.insert(x, r);
        r
    }
    let on = |item: u32, port: Option<u8>| -> Vec<u32> {
        p.lines.iter().filter(|l| l.kind.process()).filter(|l| [&l.a, &l.b].iter().any(|e| matches!(e, End::Port { item: i, port: pt } if *i == item && port.is_none_or(|q| q == *pt)))).map(|l| l.id).collect()
    };
    let mut joins: Vec<Vec<u32>> = vec![];
    for it in &p.items {
        let Some(s) = crate::symbols::get(&it.sym) else { continue };
        if s.inline {
            joins.push(on(it.id, None));
        } else if s.cat == crate::symbols::Cat::Connector && it.link != 0 {
            let mut v = on(it.id, Some(0));
            v.extend(on(it.link, Some(0)));
            joins.push(v);
        }
    }
    for j in joins {
        for a in 0..j.len() {
            for b in a + 1..j.len() {
                let (da, db) = (data_of.get(&j[a]).cloned().unwrap_or_default(), data_of.get(&j[b]).cloned().unwrap_or_default());
                if key(&da) == key(&db) {
                    let (ra, rb) = (find(&mut parent, j[a]), find(&mut parent, j[b]));
                    if ra != rb {
                        parent.insert(ra.max(rb), ra.min(rb));
                    }
                }
            }
        }
    }
    let mut obj_of_root: BTreeMap<u32, u32> = BTreeMap::new();
    for l in proc {
        let r = find(&mut parent, l);
        let o = match obj_of_root.get(&r) {
            Some(o) => *o,
            None => {
                let o = p.new_obj(LINE_CLASS, "");
                if let Some(ob) = p.obj_mut(o) {
                    ob.data = data_of.get(&r).cloned().unwrap_or_default();
                }
                obj_of_root.insert(r, o);
                o
            }
        };
        if let Some(x) = p.lines.iter_mut().find(|x| x.id == l) {
            x.obj = o;
        }
    }
}

pub fn to_json(p: &Project) -> String {
    serde_json::to_string_pretty(p).unwrap_or_default()
}
