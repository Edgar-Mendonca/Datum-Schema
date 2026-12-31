//! An open project: edit operations, undo and redo, and file safety (size-limited reads, atomic
//! writes). Every edit runs on a copy and is kept only if the result is sound, so a failed edit
//! leaves the project exactly as it was. Undo keeps the project as it was before each edit.

use crate::graph::{self, end_pt};
use crate::model::{self, End, Item, Line, Note, Project, Settings, Sheet, Title, Val, LINE_CLASS};
use crate::symbols::{self, Cat};
use crate::tags;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const UNDO_LIMIT: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Op {
    /// Place a symbol and make its object (an empty tag gets the next free one; an instrument given
    /// only its letters gets the next loop number). With `obj`, the symbol shows an existing object
    /// instead (an object can appear on several sheets). In-line symbols dropped on a line (`on`)
    /// split it and join both halves.
    AddItem {
        item: Item,
        on: Option<u32>,
        #[serde(default)]
        tag: String,
        #[serde(default)]
        obj: Option<u32>,
    },
    /// Replace an item (position, turn, mirror, scale, tag, data, partner).
    SetItem { item: Item },
    AddLine { line: Line },
    SetLine { line: Line },
    AddNote { note: Note },
    SetNote { note: Note },
    /// Move items, notes, and lines' bend points and open ends.
    Move { ids: Vec<u32>, dx: f64, dy: f64 },
    /// Turn items a quarter clockwise.
    Rotate { ids: Vec<u32> },
    /// Mirror items left to right.
    Flip { ids: Vec<u32> },
    /// Delete items, lines and notes. An in-line item between two lines joins them again.
    Delete {
        ids: Vec<u32>,
        /// Keep the objects of deleted symbols and lines even when no other view shows them
        /// (remove from the sheet only); they stay in the Plant panel, not drawn.
        #[serde(default)]
        keep: bool,
    },
    /// Delete objects and every symbol and line piece that shows them.
    DeleteObjects { ids: Vec<u32> },
    /// A plant object that is not drawn (a junction box, a cable, an I/O card…), with its tag and data.
    AddObject { class: String, tag: String, #[serde(default)] data: model::Data },
    /// Set (or with `val` None, clear) one data field on objects (ids of symbols or line pieces mean
    /// their objects).
    SetData { ids: Vec<u32>, key: String, val: Option<Val> },
    SetTag { id: u32, tag: String },
    /// A line's bend points (empty: route automatically).
    SetPts { id: u32, pts: Vec<[f64; 2]> },
    /// Give one line piece a line-number object of its own (a copy of its line's data): where a
    /// line's number changes, as at a reducer.
    NewLineObject { line: u32 },
    /// Move objects to another hierarchy node (an area).
    SetNode { ids: Vec<u32>, node: u32 },
    /// Add, rename or remove hierarchy nodes.
    AddNode { node: model::Node },
    SetNode2 { node: model::Node },
    DeleteNode { id: u32 },
    /// Issue the datasheets of objects (ids of symbols mean their objects) with a status: each
    /// keeps what its datasheet says now. An empty `rev` gives each its next revision for the
    /// status; `by` empty means the document's user.
    IssueDatasheet {
        ids: Vec<u32>,
        #[serde(default)]
        rev: String,
        status: String,
        date: String,
        #[serde(default)]
        note: String,
        #[serde(default)]
        by: String,
    },
    /// Turn an in-line item round: its inlet becomes its outlet (the symbol is mirrored and the
    /// lines on its two process ports change places, so they stay where they are drawn).
    TurnRound { id: u32 },
    /// Put an in-line item into a line.
    Split { line: u32, item: u32 },
    /// Copies of items, lines and notes on a sheet, moved by (dx, dy), with the next free tags.
    Paste { sheet: u32, items: Vec<Item>, lines: Vec<Line>, notes: Vec<Note>, dx: f64, dy: f64 },
    /// Pair two off-page connectors (b = 0 unpairs a).
    Link { a: u32, b: u32 },
    AddSheet { sheet: Sheet },
    SetSheet { sheet: Sheet },
    /// Issue a sheet at a revision: a row in its revision table, and the sheet as it is now kept
    /// to compare and cloud later changes against.
    IssueRevision { sheet: u32, rev: model::Rev },
    /// Review comments: pin one to a sheet (about the things in `on`), reply, resolve or reopen,
    /// edit or move one's text, delete one, or take in those of another copy of the project.
    Comment { sheet: u32, x: f64, y: f64, text: String, #[serde(default)] on: Vec<u32>, #[serde(default)] by: String },
    Reply { uid: String, text: String, #[serde(default)] by: String },
    Resolve { uid: String, resolved: bool, #[serde(default)] by: String },
    EditComment { uid: String, text: String },
    MoveComment { uid: String, x: f64, y: f64 },
    DeleteComment { uid: String },
    MergeComments { comments: Vec<crate::review::Comment> },
    /// Save the symbols, lines and notes `ids` as an assembly called `name` (replacing one of that name).
    SaveAssembly { name: String, ids: Vec<u32> },
    /// Place an assembly with its centre at (x, y): new objects with the next free tags.
    PlaceAssembly { name: String, sheet: u32, x: f64, y: f64 },
    /// Place the standard arrangement `name` (empty: each one's class's) around equipment symbols.
    Arrange { ids: Vec<u32>, #[serde(default)] name: String },
    /// Develop a P&ID sheet from a PFD sheet (its id is the first id created).
    Develop { sheet: u32 },
    /// Make a PFD sheet from P&ID sheets (empty: all of them); its id is the first id created.
    MakePfd { #[serde(default)] sheets: Vec<u32> },
    /// Take one value between a P&ID line and its stream (`from_stream`: the stream's to the line).
    Sync { line: u32, key: String, from_stream: bool },
    /// Make a process case the active one (every object's process values swap to it).
    SetCase { case: String },
    /// The project's process cases (renamed, added or removed).
    SetCases { cases: Vec<String> },
    /// Add tags to the register: new ones as objects not yet drawn, existing ones marked registered.
    Register { rows: Vec<crate::register::Row> },
    /// Apply fix `choice` of the ones offered for a problem (its rule and the ids it is about).
    Fix { rule: u8, ids: Vec<u32>, choice: usize },
    /// Place a loop (var F, P, T or L) on a line piece or a vessel; `control` adds the control valve.
    PlaceLoop { target: u32, var: String, #[serde(default)] control: bool },
    /// Add a nozzle to an equipment symbol where (x, y) is nearest its outline (empty name: N1, N2…).
    AddNozzle { item: u32, x: f64, y: f64, #[serde(default)] name: String },
    /// A HAZOP node from the chosen symbols and lines; its number is the id returned.
    HazopNode { ids: Vec<u32>, #[serde(default)] name: String },
    /// Add to a HAZOP node's worksheet the deviations suggested from the drawing.
    HazopSuggest { node: u32 },
    /// Make test packs of the line numbers not yet in one.
    MakeTestPacks,
    /// Turn an old DXF or PDF P&ID into a new live sheet: blocks become the symbols `map` names (block →
    /// symbol key; empty or missing: left out), lines are traced and joined.
    /// Several drawings converted together (0.11.24): (name, text as `dxfin::source` gives it).
    ConvertMany { files: Vec<(String, String)>, #[serde(default)] map: std::collections::BTreeMap<String, String>, #[serde(default)] look: crate::convert::Look },
    /// A conversion reviewed before it goes in (0.12.1): `convert` (ConvertDxf or ConvertMany)
    /// with the engineer's decisions, onto the project as it was reviewed (`base`, its next id).
    ConvertReviewed { convert: Box<Op>, #[serde(default)] decisions: crate::convert::Decisions, base: u32 },
    /// The words the scan reader found in the scan behind a sheet, kept with it (0.13.0).
    ScanText { sheet: u32, read: crate::scan::Read },
    /// What a scan was read to hold, as reviewed (0.13.1): every proposal not left out, with the
    /// tags and symbols decided, onto the project as it was reviewed (`base`, its next id).
    ScanApply { sheet: u32, read: crate::scan::Read, #[serde(default)] decisions: crate::convert::Decisions, base: u32 },
    ConvertDxf { text: String, #[serde(default)] name: String, #[serde(default)] map: std::collections::BTreeMap<String, String>, #[serde(default, skip_serializing_if = "Option::is_none")] pages: Option<Vec<usize>>, #[serde(default)] look: crate::convert::Look },
    /// Place the tags read from the old drawing behind a sheet that the project lacks (only those
    /// named; none: all), each as the symbol its letters suggest.
    PlaceTags { sheet: u32, #[serde(default)] tags: Vec<String> },
    /// Draw on a sheet's drawing layer (the Drafting layer): a line, polyline, rectangle, circle,
    /// arc or text from the points given (0.11.16).
    Draw { sheet: u32, sketch: crate::drafting::Sketch },
    /// Drawing objects added to a sheet (pasted), with new ids, moved by `d`.
    AddShapes { sheet: u32, shapes: Vec<crate::drawing::Shape>, #[serde(default)] d: [f64; 2] },
    /// Drawing objects copied, turned, scaled, mirrored, offset, arrayed, trimmed, extended or
    /// filleted (the ids in order: Trim and Extend the one to change, Fillet the two to join).
    EditShapes { sheet: u32, ids: Vec<u32>, edit: crate::drafting::Edit },
    /// Drawing objects on a sheet's drawing layer changed (their shape, layer, look or text), by id.
    SetShapes { sheet: u32, shapes: Vec<crate::drawing::Shape> },
    /// A sheet's drawing layers: renamed, shown, hidden, locked.
    SetLayers { sheet: u32, layers: Vec<crate::drawing::Layer> },
    /// A box (x0, y0, x1, y1 on the sheet) round something an old drawing shows becomes `sym`;
    /// with `all`, every place on the converted sheets drawn the same way too (0.11.12).
    BoxToSymbol { sheet: u32, b: [f64; 4], sym: String, #[serde(default)] all: bool },
    /// Free line ends on a sheet within `tol` mm of a connection, a line or a free end, joined.
    JoinEnds { sheet: u32, tol: f64 },
    /// Lines on a sheet shorter than `len` mm with a free end, removed.
    RemoveStubs { sheet: u32, len: f64 },
    /// Drawing lines on a sheet made a live line of `kind` (pieces meeting end to end are one line).
    MakePipe { sheet: u32, ids: Vec<u32>, #[serde(default)] kind: crate::model::Kind },
    /// Accept a problem (its rule, ids and message as the checks give them) with a reason.
    Accept { rule: u8, ids: Vec<u32>, msg: String, reason: String, #[serde(default)] by: String, #[serde(default)] date: String },
    /// Open an accepted problem again.
    Unaccept { rule: u8, ids: Vec<u32>, msg: String },
    /// Remove an added nozzle with no line on it.
    RemoveNozzle { item: u32, name: String },
    /// A nozzle's size, rating or service.
    SetNozzle { item: u32, name: String, field: String, value: String },
    /// Swap an item's symbol for another of its kind, keeping its object and lines.
    SwapSymbol { item: u32, sym: String },
    /// A spare beside a tagged symbol: P-101 becomes P-101A, the spare P-101B.
    AddSpare { item: u32 },
    DeleteSheet { id: u32 },
    /// Bring back a deleted sheet (0 is the most recent).
    RestoreSheet { at: usize },
    /// Forget the deleted sheets.
    EmptyBin,
    MoveSheet { id: u32, to: usize },
    SetTitle { title: Title },
    SetProject { name: String, units: String },
    SetSettings { settings: Box<Settings> },
    /// Number every tag again (per prefix, per sheet, left to right).
    Renumber,
    Batch { ops: Vec<Op> },
}

/// One recorded change to a plant object: who, when, what, the old and the new value.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Change {
    pub seq: u64,
    /// Seconds since 1970 (UTC).
    pub time: u64,
    pub user: String,
    /// add, delete, tag, set, clear, move (to another hierarchy node), undo, redo.
    pub what: String,
    pub obj: u32,
    pub uid: String,
    pub key: String,
    pub old: String,
    pub new: String,
}

pub struct Doc {
    pub p: Project,
    pub path: Option<String>,
    pub dirty: bool,
    /// Every change to the plant objects since the project began (saved with it).
    pub history: Vec<Change>,
    /// Who is editing (written in the history).
    pub user: String,
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// The file as it was on disk when opened or last saved here (size, modified time): a save
    /// over it is refused when another window or person has changed it since (0.11.26).
    pub stamp: Option<Stamp>,
    /// The file opened with parts left out: saved under its own name it would lose them, so only
    /// Save As is allowed (0.11.26).
    pub damaged: bool,
}

/// A file's size and modified time, to tell whether it changed on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub len: u64,
    pub modified: u128,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Stamp> {
        let m = std::fs::metadata(path).ok()?;
        let modified = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some(Stamp { len: m.len(), modified })
    }
}

/// The changes to the objects between two states of a project.
pub fn diff(old: &Project, new: &Project, how: &str) -> Vec<Change> {
    let mut v = vec![];
    let ch = |what: &str, o: &model::Obj, key: &str, a: String, b: String| Change { what: if how.is_empty() { what.into() } else { format!("{how} {what}") }, obj: o.id, uid: o.uid.clone(), key: key.into(), old: a, new: b, ..Change::default() };
    let before: HashMap<u32, &model::Obj> = old.objects.iter().map(|o| (o.id, o)).collect();
    let after: HashMap<u32, &model::Obj> = new.objects.iter().map(|o| (o.id, o)).collect();
    for o in &new.objects {
        match before.get(&o.id) {
            None => v.push(ch("add", o, "class", String::new(), o.class.clone())),
            Some(b) => {
                if b.tag != o.tag {
                    v.push(ch("tag", o, "tag", b.tag.clone(), o.tag.clone()));
                }
                if b.node != o.node {
                    let name = |p: &Project, n: u32| p.nodes.iter().find(|x| x.id == n).map(|x| x.name.clone()).unwrap_or_default();
                    v.push(ch("move", o, "node", name(old, b.node), name(new, o.node)));
                }
                for (k, val) in o.data.iter().filter(|(k, _)| !crate::propagate::hidden(k)) {
                    if b.data.get(k) != Some(val) {
                        v.push(ch("set", o, k, b.data.get(k).map(|x| x.text()).unwrap_or_default(), val.text()));
                    }
                }
                for (k, val) in b.data.iter().filter(|(k, _)| !crate::propagate::hidden(k)) {
                    if !o.data.contains_key(k) {
                        v.push(ch("clear", o, k, val.text(), String::new()));
                    }
                }
            }
        }
    }
    for o in &old.objects {
        if !after.contains_key(&o.id) {
            v.push(ch("delete", o, "tag", o.tag.clone(), String::new()));
        }
    }
    // Datasheet issues (and, by undo, their withdrawal).
    let label = |i: &model::Issue| format!("{} · {}", i.rev, i.status);
    for i in new.issues.iter().filter(|i| !old.issues.contains(i)) {
        if let Some(o) = after.get(&i.obj) {
            v.push(ch("issue", o, "datasheet", String::new(), label(i)));
        }
    }
    for i in old.issues.iter().filter(|i| !new.issues.contains(i)) {
        if let Some(o) = after.get(&i.obj) {
            v.push(ch("withdraw", o, "datasheet", label(i), String::new()));
        }
    }
    v
}

impl Doc {
    pub fn new(p: Project) -> Self {
        Self { p, path: None, dirty: false, history: vec![], user: String::new(), undo: vec![], redo: vec![], stamp: None, damaged: false }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Applies an edit; returns the ids it created. On error nothing changes.
    pub fn apply(&mut self, op: Op) -> Result<Vec<u32>, String> {
        let mut q = self.p.clone();
        let mut created = vec![];
        let op = match op {
            Op::IssueDatasheet { ids, rev, status, date, note, by } if by.trim().is_empty() => Op::IssueDatasheet { ids, rev, status, date, note, by: self.user.clone() },
            Op::Comment { sheet, x, y, text, on, by } if by.trim().is_empty() => Op::Comment { sheet, x, y, text, on, by: self.user.clone() },
            Op::Accept { rule, ids, msg, reason, by, date } if by.trim().is_empty() => Op::Accept { rule, ids, msg, reason, by: self.user.clone(), date },
            Op::Reply { uid, text, by } if by.trim().is_empty() => Op::Reply { uid, text, by: self.user.clone() },
            Op::Resolve { uid, resolved, by } if by.trim().is_empty() => Op::Resolve { uid, resolved, by: self.user.clone() },
            op => op,
        };
        let is_case = matches!(op, Op::SetCase { .. });
        exec(&mut q, op, &mut created)?;
        // Tags written in the HAZOP worksheet follow a renamed tag.
        if !q.settings.hazop.nodes.is_empty() {
            let renames: Vec<(String, String)> = self.p.objects.iter().filter_map(|o| q.obj(o.id).filter(|n| !o.tag.is_empty() && !n.tag.is_empty() && n.tag != o.tag).map(|n| (o.tag.clone(), n.tag.clone()))).collect();
            if !renames.is_empty() {
                crate::hazop::rename(&mut q.settings.hazop, &renames);
            }
        }
        let w = q.normalize();
        if let Some(first) = w.first() {
            return Err(format!("That edit would leave the drawing unsound: {first}"));
        }
        if q == self.p {
            return Ok(created);
        }
        if is_case {
            let c = q.settings.case.clone();
            let seq = self.history.last().map_or(0, |c| c.seq) + 1;
            let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            self.history.push(Change { seq, time, user: self.user.clone(), what: "case".into(), key: "case".into(), old: self.p.settings.case.clone(), new: c, ..Change::default() });
        } else {
            self.record(&self.p.clone(), &q, "");
        }
        self.undo.push(std::mem::replace(&mut self.p, q));
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        Ok(created)
    }

    /// Works an edit out on a copy of `base`, away from the document, so a long one (a conversion)
    /// can run while the window keeps working; `commit` then makes it the document's step.
    pub fn run(base: &Project, op: Op) -> Result<(Project, Vec<u32>), String> {
        let mut q = base.clone();
        let mut created = vec![];
        exec(&mut q, op, &mut created)?;
        if let Some(first) = q.normalize().first() {
            return Err(format!("That edit would leave the drawing unsound: {first}"));
        }
        Ok((q, created))
    }

    /// Makes an edit worked out by `run` from `base` one undoable step, if the project is still `base`.
    pub fn commit(&mut self, base: &Project, q: Project) -> Result<(), String> {
        if *base != self.p {
            return Err("The project changed while that ran; nothing was changed. Try again.".into());
        }
        if q == self.p {
            return Ok(());
        }
        self.record(&self.p.clone(), &q, "");
        self.undo.push(std::mem::replace(&mut self.p, q));
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        Ok(())
    }

    /// Appends the changes between two states to the history.
    fn record(&mut self, old: &Project, new: &Project, how: &str) {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut seq = self.history.last().map_or(0, |c| c.seq);
        for mut c in diff(old, new, how) {
            seq += 1;
            c.seq = seq;
            c.time = time;
            c.user = self.user.clone();
            self.history.push(c);
        }
    }

    pub fn undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.record(&self.p.clone(), &p, "undo");
            self.redo.push(std::mem::replace(&mut self.p, p));
            self.dirty = true;
        }
    }
    pub fn redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.record(&self.p.clone(), &p, "redo");
            self.undo.push(std::mem::replace(&mut self.p, p));
            self.dirty = true;
        }
    }

    pub fn open(path: &Path) -> Result<(Self, Vec<String>), String> {
        let stamp = Stamp::of(path);
        let (p, history, w) = crate::file::read(path)?;
        let mut d = Doc::new(p);
        d.history = history;
        d.path = Some(path.display().to_string());
        d.stamp = stamp;
        d.damaged = w.iter().any(|m| crate::file::says_lost(m));
        Ok((d, w))
    }

    /// Saves to the project's own file, or to a new one. Over its own file it refuses when the
    /// file opened with parts left out, or was changed on disk since it was opened or saved here:
    /// Save As keeps both.
    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        let own = self.path.as_deref().is_some_and(|q| Path::new(q) == path);
        if own && self.damaged {
            return Err(format!("{} opened with parts that could not be read (the messages when it opened say which); saving over it would lose them. Save it under a new name (File › Save As), so the file stays as it was.", file_name(path)));
        }
        if own && self.stamp.is_some() && Stamp::of(path) != self.stamp {
            return Err(format!("{} was changed on disk since it was opened here (another window or person saved it). Save under a new name (File › Save As), then compare the two.", file_name(path)));
        }
        self.write_to(path)
    }

    /// Saves to a file chosen in a dialog that asked before replacing it: no checks.
    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        self.write_to(path)
    }

    fn write_to(&mut self, path: &Path) -> Result<(), String> {
        crate::file::write(path, &self.p, &self.history)?;
        self.path = Some(path.display().to_string());
        self.dirty = false;
        self.damaged = false;
        self.stamp = Stamp::of(path);
        Ok(())
    }

    // ------------------------------------------------------------ recovery copies (0.11.26)

    /// The name of this project's recovery copy in `dir`: one per project file (one per window
    /// for a project not saved yet), so two windows never overwrite each other's.
    pub fn recovery_key(&self) -> String {
        match &self.path {
            Some(p) => {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                p.hash(&mut h);
                format!("file-{:016x}", h.finish())
            }
            None => format!("new-{}", std::process::id()),
        }
    }

    /// Writes a recovery copy, with the history, to `dir` (a project file and what it is).
    pub fn write_recovery(&self, dir: &Path, saved: &str) -> Result<String, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not write the recovery copy: {e}"))?;
        let key = self.recovery_key();
        crate::file::write(&dir.join(format!("{key}.dschema")), &self.p, &self.history)?;
        let info = Recovery { key: key.clone(), name: self.p.name.clone(), path: self.path.clone(), saved: saved.into(), stamp: self.stamp };
        write_atomic(&dir.join(format!("{key}.json")), serde_json::to_string(&info).unwrap_or_default().as_bytes()).map_err(|e| format!("Could not write the recovery copy: {e}"))?;
        Ok(key)
    }

    /// Opens a recovery copy: the project and its history, to be saved where it came from (the
    /// save is refused if that file changed since the copy's work began).
    pub fn recover(dir: &Path, key: &str) -> Result<(Self, Vec<String>), String> {
        let info = recoveries(dir).into_iter().find(|r| r.key == key).ok_or("No recovered work was found.")?;
        let (p, history, w) = crate::file::read(&dir.join(format!("{key}.dschema")))?;
        let mut d = Doc::new(p);
        d.history = history;
        d.path = info.path;
        d.stamp = info.stamp;
        d.dirty = true;
        Ok((d, w))
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// What a recovery copy is: its name in the folder, the project's name and file, when it was
/// written, and the project file as it was on disk when its work began.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Recovery {
    pub key: String,
    pub name: String,
    pub path: Option<String>,
    pub saved: String,
    pub stamp: Option<Stamp>,
}

/// The recovery copies in `dir`, newest first. A copy left by an earlier version (one JSON
/// project, `recovery.dschema` with `recovery.json`) is listed as "recovery".
pub fn recoveries(dir: &Path) -> Vec<Recovery> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<(std::time::SystemTime, Recovery)> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let text = read_limited(&e.path()).ok()?;
            let key = e.path().file_stem()?.to_string_lossy().into_owned();
            let mut r: Recovery = serde_json::from_str(&text).ok().or_else(|| {
                // An earlier version's: name, path and saved only.
                let o: serde_json::Value = serde_json::from_str(&text).ok()?;
                Some(Recovery { key: key.clone(), name: o["name"].as_str()?.into(), path: o["path"].as_str().map(String::from), saved: o["saved"].as_str().unwrap_or("").into(), stamp: None })
            })?;
            r.key = key;
            dir.join(format!("{}.dschema", r.key)).exists().then_some(())?;
            Some((e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), r))
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|x| x.1).collect()
}

/// Removes a recovery copy.
pub fn clear_recovery(dir: &Path, key: &str) {
    if key.is_empty() || key.contains(['/', '\\', '.']) {
        return;
    }
    let _ = std::fs::remove_file(dir.join(format!("{key}.dschema")));
    let _ = std::fs::remove_file(dir.join(format!("{key}.json")));
}

/// The largest file Datum Schema opens.
pub const MAX_FILE: u64 = 200 * 1024 * 1024;

/// Reads a text file of at most `MAX_FILE` bytes (invalid UTF-8 is replaced, not fatal).
pub fn read_limited(path: &Path) -> Result<String, String> {
    let len = std::fs::metadata(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > MAX_FILE {
        return Err(format!("{} is {} MB; Datum Schema opens files up to {} MB.", path.display(), len / 1_048_576, MAX_FILE / 1_048_576));
    }
    std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("Could not open {}: {e}", path.display()))
}

/// Writes a file so that a crash or a full disk never leaves it half-written: the new content goes
/// to a temporary file next to it, which then replaces the old one in one step.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let fail = |e: std::io::Error| format!("Could not save {}: {e}", path.display());
    let tmp = path.with_extension(format!("{}.saving", path.extension().and_then(|e| e.to_str()).unwrap_or("tmp")));
    let mut f = std::fs::File::create(&tmp).map_err(fail)?;
    if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(fail(e));
    }
    drop(f);
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

fn find_item(p: &mut Project, id: u32) -> Result<&mut Item, String> {
    p.items.iter_mut().find(|i| i.id == id).ok_or_else(|| "That symbol no longer exists.".to_string())
}
fn find_line(p: &mut Project, id: u32) -> Result<&mut Line, String> {
    p.lines.iter_mut().find(|i| i.id == id).ok_or_else(|| "That line no longer exists.".to_string())
}
fn finite(v: &[f64]) -> Result<(), String> {
    if v.iter().all(|x| x.is_finite() && x.abs() <= model::MAX_COORD) { Ok(()) } else { Err("A position is out of range.".into()) }
}

/// The tag a new object gets: the typed tag when it has a number; else the next free tag for its
/// prefix, or for an instrument given only its letters, the next free loop number.
fn auto_tag(p: &Project, it: &Item, typed: &str) -> String {
    let Some(s) = symbols::get(&it.sym) else { return typed.to_string() };
    let t = typed.trim();
    // A tag with its number, or one still to be numbered ("PCV-XXXX"), as typed.
    if !t.is_empty() && (t.chars().any(|c| c.is_ascii_digit()) || t.contains("XX")) {
        return t.to_string();
    }
    if (s.cat.instrument() || s.cat == Cat::Control) && !t.is_empty() {
        return format!("{}{}{}", t.to_uppercase(), p.settings.tag_format.sep, next_loop(p, it.sheet));
    }
    if t.is_empty() { tags::next_free(p, s.prefix, it.sheet) } else { tags::next_free(p, t, it.sheet) }
}

/// The next loop number not used by any instrument or control valve on a sheet (101 … per sheet).
pub fn next_loop(p: &Project, sheet: u32) -> String {
    let used: HashSet<u64> = p.items.iter().filter(|i| symbols::get(&i.sym).is_some_and(|s| s.cat.instrument() || s.cat == Cat::Control)).filter_map(|i| tags::split(p.tag_of(i)).1).collect();
    let f = &p.settings.tag_format;
    let mut n = if f.numbering == "project" { 1 } else { p.sheet_no(sheet).max(1) as u64 * 100 + 1 };
    while f.number(n).parse::<u64>().is_ok_and(|x| used.contains(&x)) {
        n += 1;
    }
    f.number(n)
}

/// The line-number object a new process piece belongs to: the one it continues through an in-line
/// symbol (the line on the symbol's other process port), else a new one with the sheet's next
/// sequence number.
/// Changes the drawing objects among `ids` (on layers shown and not locked) with `f`, on every
/// sheet that has any, each changed drawing given a new fingerprint.
fn drawing_edit(p: &mut Project, ids: &HashSet<u32>, f: impl Fn(&mut crate::drawing::Drawing, usize)) {
    for s in p.sheets.iter_mut() {
        if s.drawing.is_empty() || !s.drawing.0.shapes.iter().any(|x| ids.contains(&x.id)) {
            continue;
        }
        let d = s.drawing.edit();
        let hit: Vec<usize> = (0..d.shapes.len()).filter(|&i| ids.contains(&d.shapes[i].id) && d.free(&d.shapes[i])).collect();
        for i in hit {
            f(d, i);
        }
        s.drawing_rev = crate::drawing::new_rev();
    }
}

/// Deletes the drawing objects among `ids` (on layers shown and not locked).
fn drawing_delete(p: &mut Project, ids: &HashSet<u32>) {
    for s in p.sheets.iter_mut() {
        if s.drawing.is_empty() || !s.drawing.0.shapes.iter().any(|x| ids.contains(&x.id)) {
            continue;
        }
        let d = s.drawing.edit();
        let keep: Vec<bool> = d.shapes.iter().map(|x| !(ids.contains(&x.id) && d.free(x))).collect();
        let mut k = 0;
        d.shapes.retain(|_| { k += 1; keep[k - 1] });
        s.drawing_rev = crate::drawing::new_rev();
    }
}

fn line_obj_for(p: &mut Project, line: &Line) -> u32 {
    for e in [&line.a, &line.b] {
        let End::Port { item, port } = e else { continue };
        let Some(it) = p.item(*item) else { continue };
        let Some(s) = symbols::get(&it.sym) else { continue };
        // Through an in-line symbol to its other process port, or to an off-page partner.
        let (via, other) = if s.inline {
            (*item, s.ports.iter().enumerate().find(|(k, x)| !x.signal && *k as u8 != *port).map(|(k, _)| k as u8))
        } else if s.cat == Cat::Connector && it.link != 0 {
            (it.link, Some(0))
        } else {
            continue;
        };
        let found = p.lines.iter().find(|l| l.kind.process() && l.obj != 0 && [&l.a, &l.b].iter().any(|e| matches!(e, End::Port { item: i, port: q } if *i == via && Some(*q) == other))).map(|l| l.obj);
        if let Some(o) = found {
            return o;
        }
    }
    let o = p.new_obj(LINE_CLASS, "");
    let seq = tags::next_seq(p, line.sheet);
    if let Some(ob) = p.obj_mut(o) {
        ob.data.insert("seq".into(), Val::Text(seq));
    }
    o
}

/// One edit on a project without normalizing it (for engine modules that build on the edits).
pub(crate) fn exec_op(p: &mut Project, op: Op, created: &mut Vec<u32>) -> Result<(), String> {
    exec(p, op, created)
}

fn exec(p: &mut Project, op: Op, created: &mut Vec<u32>) -> Result<(), String> {
    match op {
        Op::AddItem { mut item, on, tag, obj } => {
            let s = symbols::get(&item.sym).ok_or("There is no such symbol.")?;
            finite(&[item.x, item.y, item.scale])?;
            if p.sheet(item.sheet).is_none() {
                return Err("That sheet no longer exists.".into());
            }
            item.id = p.id();
            if item.scale == 0.0 {
                item.scale = 1.0;
            }
            if s.cat == Cat::Connector {
                item.link = 0;
            }
            item.obj = match obj {
                Some(o) => p.obj(o).map(|x| x.id).ok_or("That object no longer exists.")?,
                None => {
                    let t = auto_tag(p, &item, &tag);
                    p.new_obj(&crate::classes::class_name_for(s.key), &t)
                }
            };
            let id = item.id;
            p.items.push(item);
            created.push(id);
            if let Some(line) = on.filter(|_| s.inline) {
                created.extend(split(p, line, id)?);
            }
        }
        Op::SetItem { item } => {
            finite(&[item.x, item.y, item.scale])?;
            symbols::get(&item.sym).ok_or("There is no such symbol.")?;
            let old = find_item(p, item.id)?;
            let (sheet, link, obj) = (old.sheet, old.link, old.obj);
            *old = Item { sheet, link, obj, rot: item.rot % 4, ..item };
        }
        Op::AddLine { mut line } => {
            if p.sheet(line.sheet).is_none() {
                return Err("That sheet no longer exists.".into());
            }
            if line.a == line.b {
                return Err("A line needs two different ends.".into());
            }
            line.id = p.id();
            // A process line belongs to a line-number object: the one it continues, or a new one.
            line.obj = if !line.kind.process() { 0 } else if line.obj != 0 && p.obj(line.obj).is_some() { line.obj } else { line_obj_for(p, &line) };
            created.push(line.id);
            p.lines.push(line);
        }
        Op::SetLine { line } => {
            let old = find_line(p, line.id)?;
            let (sheet, obj) = (old.sheet, old.obj);
            let mut line = Line { sheet, obj, ..line };
            if line.kind.process() && line.obj == 0 {
                line.obj = line_obj_for(p, &line);
            } else if !line.kind.process() {
                line.obj = 0;
            }
            let id = line.id;
            *find_line(p, id)? = line;
            purge_objects(p, &[obj]);
        }
        Op::AddNote { mut note } => {
            if p.sheet(note.sheet).is_none() {
                return Err("That sheet no longer exists.".into());
            }
            note.id = p.id();
            created.push(note.id);
            p.notes.push(note);
        }
        Op::SetNote { note } => {
            let old = p.notes.iter_mut().find(|n| n.id == note.id).ok_or("That note no longer exists.")?;
            let sheet = old.sheet;
            *old = Note { sheet, ..note };
        }
        Op::Move { ids, dx, dy } => {
            finite(&[dx, dy])?;
            let set: HashSet<u32> = ids.iter().copied().collect();
            drawing_edit(p, &set, |d, i| crate::drawing::shift(&mut d.shapes[i], dx, dy));
            for it in p.items.iter_mut().filter(|i| set.contains(&i.id)) {
                it.x += dx;
                it.y += dy;
            }
            for n in p.notes.iter_mut().filter(|i| set.contains(&i.id)) {
                n.x += dx;
                n.y += dy;
                n.to[0] += dx;
                n.to[1] += dy;
            }
            // Lines move with the selection: bend points of selected lines, and open ends of
            // selected lines or of lines whose both ends are on moved items.
            for l in p.lines.iter_mut() {
                let moved = set.contains(&l.id) || (l.a.item().is_some_and(|x| set.contains(&x.0)) && l.b.item().is_some_and(|x| set.contains(&x.0)));
                if !moved {
                    continue;
                }
                for q in &mut l.pts {
                    q[0] += dx;
                    q[1] += dy;
                }
                for e in [&mut l.a, &mut l.b] {
                    match e {
                        End::Free { x, y } | End::Line { x, y, .. } => {
                            *x += dx;
                            *y += dy;
                        }
                        _ => {}
                    }
                }
            }
        }
        Op::Rotate { ids } => {
            for it in p.items.iter_mut().filter(|i| ids.contains(&i.id)) {
                it.rot = (it.rot + 1) % 4;
            }
        }
        Op::Flip { ids } => {
            for it in p.items.iter_mut().filter(|i| ids.contains(&i.id)) {
                it.flip = !it.flip;
            }
        }
        Op::Delete { ids, keep } => {
            let set: HashSet<u32> = ids.iter().copied().collect();
            drawing_delete(p, &set);
            delete(p, &ids, keep)
        }
        Op::SetShapes { sheet, shapes } => {
            let s = p.sheets.iter_mut().find(|s| s.id == sheet).ok_or("That sheet no longer exists.")?;
            let by: HashMap<u32, crate::drawing::Shape> = shapes.into_iter().map(|x| (x.id, x)).collect();
            let d = s.drawing.edit();
            let mut n = 0;
            for sh in d.shapes.iter_mut() {
                if let Some(x) = by.get(&sh.id) {
                    *sh = x.clone();
                    n += 1;
                }
            }
            if n == 0 {
                return Err("Those drawing objects are no longer on the sheet.".into());
            }
            d.normalize();
            s.drawing_rev = crate::drawing::new_rev();
        }
        Op::SetLayers { sheet, layers } => {
            let s = p.sheets.iter_mut().find(|s| s.id == sheet).ok_or("That sheet no longer exists.")?;
            let d = s.drawing.edit();
            // Renamed, shown, hidden or locked; never fewer (their shapes would lose their layer).
            if layers.len() < d.layers.len() {
                return Err("A drawing layer with objects on it cannot be removed.".into());
            }
            d.layers = layers;
            d.normalize();
            s.drawing_rev = crate::drawing::new_rev();
        }
        Op::DeleteObjects { ids } => {
            let objs: HashSet<u32> = ids.iter().filter_map(|i| p.obj_id(*i)).collect();
            if objs.is_empty() {
                return Err("Nothing to delete: select an object.".into());
            }
            let views: Vec<u32> = p.items.iter().filter(|i| objs.contains(&i.obj)).map(|i| i.id).chain(p.lines.iter().filter(|l| objs.contains(&l.obj)).map(|l| l.id)).collect();
            delete(p, &views, true);
            p.objects.retain(|o| !objs.contains(&o.id));
        }
        Op::SetData { ids, key, val } => {
            if key.is_empty() || key.len() > 64 {
                return Err("That is not a field.".into());
            }
            if let Some(Val::Num(v)) = &val {
                if !v.is_finite() {
                    return Err("That is not a number.".into());
                }
            }
            let set: HashSet<u32> = ids.iter().filter_map(|i| p.obj_id(*i)).collect();
            let mut n = 0;
            for d in p.objects.iter_mut().filter(|o| set.contains(&o.id)).map(|o| &mut o.data) {
                n += 1;
                match &val {
                    Some(Val::Text(t)) if t.trim().is_empty() => {
                        d.remove(&key);
                    }
                    Some(v) => {
                        d.insert(key.clone(), v.clone());
                    }
                    None => {
                        d.remove(&key);
                    }
                }
            }
            if n == 0 {
                return Err("Nothing to change: select a symbol or a line.".into());
            }
        }
        Op::SetTag { id, tag } => {
            let t = crate::clip(tag.trim(), 60);
            let o = p.obj_id(id).ok_or("That symbol no longer exists.")?;
            p.obj_mut(o).ok_or("That object no longer exists.")?.tag = t;
        }
        Op::SetPts { id, pts } => {
            finite(&pts.iter().flatten().copied().collect::<Vec<_>>())?;
            find_line(p, id)?.pts = pts.into_iter().take(200).collect();
        }
        Op::Split { line, item } => created.extend(split(p, line, item)?),
        Op::NewLineObject { line } => {
            let l = p.line(line).cloned().ok_or("That line no longer exists.")?;
            if !l.kind.process() {
                return Err("Only process lines have line numbers.".into());
            }
            let data = p.data_of(l.obj).clone();
            let was = l.obj;
            let o = p.new_obj(LINE_CLASS, "");
            if let Some(ob) = p.obj_mut(o) {
                ob.data = data;
            }
            find_line(p, line)?.obj = o;
            created.push(o);
            purge_objects(p, &[was]);
        }
        Op::SetNode { ids, node } => {
            if !p.nodes.iter().any(|n| n.id == node && n.level == "area") {
                return Err("Objects go in an area.".into());
            }
            let set: HashSet<u32> = ids.iter().filter_map(|i| p.obj_id(*i)).collect();
            for o in p.objects.iter_mut().filter(|o| set.contains(&o.id)) {
                o.node = node;
            }
        }
        Op::AddNode { mut node } => {
            node.id = p.id();
            if node.name.trim().is_empty() {
                node.name = format!("{} {}", match node.level.as_str() { "plant" => "Plant", "unit" => "Unit", _ => "Area" }, p.nodes.iter().filter(|n| n.level == node.level).count() + 1);
            }
            created.push(node.id);
            p.nodes.push(node);
        }
        Op::SetNode2 { node } => {
            let old = p.nodes.iter_mut().find(|n| n.id == node.id).ok_or("That level no longer exists.")?;
            old.name = crate::clip(node.name.trim(), 120);
            old.parent = node.parent;
        }
        Op::DeleteNode { id } => {
            let below: HashSet<u32> = { let mut s = HashSet::from([id]); loop { let n = s.len(); for x in &p.nodes { if s.contains(&x.parent) { s.insert(x.id); } } if s.len() == n { break s; } } };
            if p.objects.iter().any(|o| below.contains(&o.node)) {
                return Err("Move its objects to another area first.".into());
            }
            p.nodes.retain(|n| !below.contains(&n.id));
            p.default_nodes();
        }
        Op::Paste { sheet, items, lines, notes, dx, dy } => paste(p, sheet, items, lines, notes, dx, dy, created, &[])?,
        Op::AddObject { class, tag, data } => {
            if crate::classes::get(&class).is_none() {
                return Err(format!("There is no class {class}."));
            }
            let t = crate::clip(tag.trim(), 60);
            if !t.is_empty() && p.objects.iter().any(|o| o.tag.eq_ignore_ascii_case(&t)) {
                return Err(format!("{t} is already a tag."));
            }
            let o = p.new_obj(&class, &t);
            if let Some(ob) = p.obj_mut(o) {
                ob.data = data.into_iter().filter(|(k, _)| !k.is_empty() && k.len() <= 64).collect();
            }
            created.push(o);
        }
        Op::SaveAssembly { name, ids } => {
            let name = crate::clip(name.trim(), 60);
            if name.is_empty() {
                return Err("Give the assembly a name.".into());
            }
            let a = assembly(p, &name, &ids)?;
            p.settings.assemblies.retain(|x| !x.name.eq_ignore_ascii_case(&name));
            p.settings.assemblies.push(a);
        }
        Op::PlaceAssembly { name, sheet, x, y } => {
            let a = p.settings.assemblies.iter().find(|a| a.name.eq_ignore_ascii_case(name.trim())).cloned().ok_or_else(|| format!("There is no assembly called {name}."))?;
            paste(p, sheet, a.items, a.lines, a.notes, x, y, created, &a.objs)?;
        }
        Op::HazopNode { ids, name } => {
            created.push(crate::hazop::add_node(p, &ids, &name)?);
        }
        Op::Accept { rule, ids, msg, reason, by, date } => {
            if reason.trim().chars().count() < 3 {
                return Err("Say why the problem is accepted (a few words at least).".into());
            }
            let inputs = crate::checks::fingerprint(p, &ids);
            let a = crate::checks::Accepted { rule, ids, msg, reason, by, date, inputs };
            p.settings.accepted.retain(|x| !(x.rule == a.rule && x.msg == a.msg && { let (mut l, mut r) = (x.ids.clone(), a.ids.clone()); l.sort_unstable(); r.sort_unstable(); l == r }));
            p.settings.accepted.push(a);
        }
        Op::Unaccept { rule, ids, msg } => {
            let mut want = ids.clone();
            want.sort_unstable();
            let n = p.settings.accepted.len();
            p.settings.accepted.retain(|x| !(x.rule == rule && x.msg == msg && { let mut l = x.ids.clone(); l.sort_unstable(); l == want }));
            if p.settings.accepted.len() == n {
                return Err("That problem was not accepted.".into());
            }
        }
        Op::ConvertMany { files, map, look } => {
            crate::convert::convert_many(p, &files, &map, look, created)?;
        }
        Op::ConvertReviewed { convert, decisions, base } => {
            if p.next != base {
                return Err("The project changed since this conversion was reviewed: convert it again to review it.".into());
            }
            if !matches!(*convert, Op::ConvertDxf { .. } | Op::ConvertMany { .. }) {
                return Err("Only a conversion can be reviewed.".into());
            }
            crate::convert::with_decisions(&decisions, || exec(p, *convert, created))?;
        }
        Op::ScanText { sheet, read } => {
            crate::scan::set_words(p, sheet, read)?;
        }
        Op::ScanApply { sheet, read, decisions, base } => {
            crate::scan::apply(p, sheet, read, &decisions, base, created)?;
        }
        Op::ConvertDxf { text, name, map, pages, look } => {
            crate::convert::convert_as(p, &text, &name, &map, pages.as_deref(), look, created)?;
        }
        Op::BoxToSymbol { sheet, b, sym, all } => crate::cleanup::box_to_symbol(p, sheet, b, &sym, all, created)?,
        Op::JoinEnds { sheet, tol } => {
            if crate::cleanup::join_ends(p, sheet, tol)? == 0 {
                return Err(format!("No free end is within {} mm of anything to join it to.", crate::fmt_num(tol)));
            }
        }
        Op::Draw { sheet, sketch } => crate::drafting::draw(p, sheet, &sketch, created)?,
        Op::AddShapes { sheet, shapes, d } => crate::drafting::add_shapes(p, sheet, shapes, d, created)?,
        Op::EditShapes { sheet, ids, edit } => crate::drafting::edit(p, sheet, &ids, &edit, created)?,
        Op::MakePipe { sheet, ids, kind } => crate::cleanup::make_pipe(p, sheet, &ids, kind, created)?,
        Op::RemoveStubs { sheet, len } => {
            if crate::cleanup::remove_stubs(p, sheet, len)? == 0 {
                return Err(format!("No line with a free end is shorter than {} mm.", crate::fmt_num(len)));
            }
        }
        Op::PlaceTags { sheet, tags } => {
            crate::convert::place_tags(p, sheet, &tags, created)?;
        }
        Op::MakeTestPacks => {
            crate::testpack::make(p)?;
        }
        Op::HazopSuggest { node } => {
            if crate::hazop::add_suggestions(p, node)? == 0 {
                return Err("The worksheet already has every deviation the drawing suggests.".into());
            }
        }
        Op::SwapSymbol { item, sym } => {
            crate::swap::swap(p, item, &sym)?;
        }
        Op::AddSpare { item } => {
            crate::swap::spare(p, item, created)?;
        }
        Op::AddNozzle { item, x, y, name } => {
            crate::nozzles::add(p, item, x, y, &name)?;
        }
        Op::RemoveNozzle { item, name } => {
            crate::nozzles::remove(p, item, &name)?;
        }
        Op::SetNozzle { item, name, field, value } => {
            crate::nozzles::set(p, item, &name, &field, &value)?;
        }
        Op::PlaceLoop { target, var, control } => {
            crate::loopplace::place(p, target, &var, control, created)?;
        }
        Op::Fix { rule, ids, choice } => {
            crate::fixes::apply(p, rule, &ids, choice, created)?;
        }
        Op::Register { rows } => {
            crate::register::add(p, &rows, created)?;
        }
        Op::SetCase { case } => {
            crate::cases::switch(p, &case)?;
        }
        Op::SetCases { cases } => {
            crate::cases::set_cases(p, cases)?;
        }
        Op::Sync { line, key, from_stream } => {
            crate::sync::take(p, line, &key, from_stream)?;
        }
        Op::MakePfd { sheets } => {
            crate::makepfd::make(p, &sheets, created)?;
        }
        Op::Develop { sheet } => {
            crate::develop::develop(p, sheet, created)?;
        }
        Op::Arrange { ids, name } => {
            crate::arrange::apply(p, &ids, &name, created)?;
        }
        Op::Link { a, b } => {
            for id in [a, b].into_iter().filter(|x| *x != 0) {
                if !p.item(id).and_then(|i| symbols::get(&i.sym)).is_some_and(|s| s.cat == Cat::Connector) {
                    return Err("Only off-page connectors can be paired.".into());
                }
            }
            if a == b {
                return Err("A connector cannot be its own partner.".into());
            }
            let old: Vec<u32> = [a, b].into_iter().filter_map(|x| p.item(x)).map(|i| i.link).collect();
            for it in p.items.iter_mut() {
                if old.contains(&it.id) || it.id == a || it.id == b {
                    it.link = 0;
                }
            }
            if b != 0 {
                find_item(p, a)?.link = b;
                find_item(p, b)?.link = a;
            }
        }
        Op::AddSheet { mut sheet } => {
            sheet.id = p.id();
            if sheet.number.trim().is_empty() || p.sheets.iter().any(|s| s.number == sheet.number) {
                let pre = if sheet.pfd { "PFD" } else { "PID" };
                let mut n = if sheet.pfd { p.sheets.iter().filter(|s| s.pfd).count() + 1 } else { p.sheets.len() + 1 };
                while p.sheets.iter().any(|s| s.number == format!("{pre}-{n:03}")) {
                    n += 1;
                }
                sheet.number = if sheet.legend { format!("{pre}-{n:03} (legend)") } else { format!("{pre}-{n:03}") };
                if sheet.pfd && sheet.title == Sheet::default().title {
                    sheet.title = "Process flow diagram".into();
                }
            }
            created.push(sheet.id);
            p.sheets.push(sheet);
        }
        Op::SetSheet { mut sheet } => {
            let old = p.sheets.iter_mut().find(|s| s.id == sheet.id).ok_or("That sheet no longer exists.")?;
            // The window sends a background without its drawing: keep the one the sheet has.
            if let Some(u) = sheet.underlay.as_mut().filter(|u| u.draw.is_empty()) {
                match old.underlay.as_ref().filter(|o| o.rev == u.rev) {
                    Some(o) => u.draw = o.draw.clone(),
                    None => sheet.underlay = None,
                }
            }
            // Issued snapshots come from the engine only: keep the sheet's own.
            for x in &mut sheet.snaps {
                x.body = old.snaps.iter().find(|o| o.rev == x.rev).and_then(|o| o.body.clone());
            }
            *old = sheet;
        }
        Op::IssueRevision { sheet, rev } => {
            let r = crate::clip(rev.rev.trim(), 12);
            if r.is_empty() {
                return Err("Give the revision a letter or number.".into());
            }
            let body = std::sync::Arc::new(crate::revs::snapshot(p, sheet));
            let s = p.sheets.iter_mut().find(|s| s.id == sheet).ok_or("That sheet no longer exists.")?;
            // An issued revision is never replaced (0.11.26): issue the change as the next one.
            if s.snaps.iter().any(|x| x.rev.eq_ignore_ascii_case(&r)) {
                return Err(format!("Revision {r} of sheet {} is already issued; issue the change as the next revision.", s.number));
            }
            s.revs.retain(|x| x.rev != r);
            s.revs.push(model::Rev { rev: r.clone(), ..rev.clone() });
            s.rev = r.clone();
            if !rev.date.is_empty() {
                s.date = rev.date.clone();
            }
            s.snaps.retain(|x| x.rev != r);
            s.snaps.push(model::Snap { rev: r, date: rev.date, body: Some(body) });
        }
        Op::Comment { .. } | Op::Reply { .. } | Op::Resolve { .. } | Op::EditComment { .. } | Op::MoveComment { .. } | Op::DeleteComment { .. } | Op::MergeComments { .. } => crate::review::exec(p, op)?,
        Op::DeleteSheet { id } => {
            if p.sheets.len() < 2 {
                return Err("A project keeps at least one sheet.".into());
            }
            let ids: Vec<u32> = p.items.iter().filter(|i| i.sheet == id).map(|i| i.id).chain(p.lines.iter().filter(|l| l.sheet == id).map(|l| l.id)).chain(p.notes.iter().filter(|n| n.sheet == id).map(|n| n.id)).collect();
            let kept = crate::sheetman::take(p, id);
            delete(p, &ids, false);
            p.sheets.retain(|s| s.id != id);
            if let Some(b) = kept {
                crate::sheetman::binned(p, b);
            }
        }
        Op::RestoreSheet { at } => {
            created.push(crate::sheetman::restore(p, at)?);
        }
        Op::EmptyBin => p.bin.clear(),
        Op::MoveSheet { id, to } => {
            let i = p.sheets.iter().position(|s| s.id == id).ok_or("That sheet no longer exists.")?;
            let s = p.sheets.remove(i);
            p.sheets.insert(to.min(p.sheets.len()), s);
        }
        Op::IssueDatasheet { ids, rev, status, date, note, by } => {
            if !model::STATUSES.contains(&status.as_str()) {
                return Err(format!("A datasheet is issued as {}.", model::STATUSES.join(", ")));
            }
            let mut objs: Vec<u32> = ids.iter().filter_map(|i| p.obj_id(*i)).collect();
            objs.dedup();
            if objs.is_empty() {
                return Err("Choose the datasheets to issue.".into());
            }
            let rev = rev.trim().to_string();
            if rev.chars().count() > 12 {
                return Err("A revision is at most 12 characters (A, B, 0, 1…).".into());
            }
            let mut out = vec![];
            for o in objs {
                let values = crate::datasheets::snapshot(p, o)?;
                let r = if rev.is_empty() { crate::datasheets::next_rev(p, o, &status) } else { rev.clone() };
                if p.issues.iter().chain(&out).any(|i: &model::Issue| i.obj == o && i.rev.eq_ignore_ascii_case(&r)) {
                    return Err(format!("Revision {r} of {} is already issued; give the new one another name.", p.obj(o).map_or("", |x| x.tag.as_str())));
                }
                out.push(model::Issue { obj: o, rev: r, status: status.clone(), date: crate::clip(date.trim(), 20), by: by.clone(), note: crate::clip(note.trim(), 400), values });
            }
            p.issues.extend(out);
        }
        Op::TurnRound { id } => {
            let it = p.item(id).cloned().ok_or("That symbol no longer exists.")?;
            let s = symbols::get(&it.sym).ok_or("There is no such symbol.")?;
            let process: Vec<u8> = s.ports.iter().enumerate().filter(|(_, q)| !q.signal).map(|(k, _)| k as u8).collect();
            if !s.inline || process.len() != 2 {
                return Err(format!("A {} has no inlet and outlet to turn round.", s.name.to_lowercase()));
            }
            let (a, b) = (process[0], process[1]);
            for l in &mut p.lines {
                for e in [&mut l.a, &mut l.b] {
                    if let End::Port { item, port } = e {
                        if *item == id && (*port == a || *port == b) {
                            *port = if *port == a { b } else { a };
                        }
                    }
                }
            }
            if let Some(x) = p.items.iter_mut().find(|x| x.id == id) {
                x.flip = !x.flip;
            }
        }
        Op::SetTitle { title } => p.title = title,
        Op::SetProject { name, units } => {
            if units != "SI" && units != "US" {
                return Err("Units are SI or US.".into());
            }
            p.name = crate::clip(name.trim(), 200);
            p.units = units;
        }
        Op::SetSettings { settings } => p.settings = *settings,
        Op::Renumber => {
            for (id, t) in tags::renumber(p) {
                p.obj_mut(id).ok_or("That object no longer exists.")?.tag = t;
            }
        }
        Op::Batch { ops } => {
            for o in ops {
                exec(p, o, created)?;
            }
        }
    }
    Ok(())
}

/// Deletes items, lines and notes. Lines on a deleted item keep their end where the port was; an
/// in-line item with one process line on each side gives way to one line again.
fn delete(p: &mut Project, ids: &[u32], keep: bool) {
    let set: HashSet<u32> = ids.iter().copied().collect();
    let touched: Vec<u32> = p.items.iter().filter(|i| set.contains(&i.id)).map(|i| i.obj).chain(p.lines.iter().filter(|l| set.contains(&l.id)).map(|l| l.obj)).collect();
    // Join lines across deleted in-line items first.
    for &id in ids {
        let Some(it) = p.item(id).cloned() else { continue };
        let Some(s) = symbols::get(&it.sym) else { continue };
        if !s.inline {
            continue;
        }
        let net = graph::Net::new(p);
        let ports: Vec<u8> = s.ports.iter().enumerate().filter(|(_, x)| !x.signal).map(|(k, _)| k as u8).collect();
        let (on0, on1) = (net.on_port(id, ports[0]).to_vec(), net.on_port(id, ports[1]).to_vec());
        if on0.len() != 1 || on1.len() != 1 || on0[0].0 == on1[0].0 || set.contains(&on0[0].0) || set.contains(&on1[0].0) {
            continue;
        }
        let ((l1, b1), (l2, b2)) = (on0[0], on1[0]);
        let (Some(a), Some(b)) = (p.line(l1).cloned(), p.line(l2).cloned()) else { continue };
        if a.kind != b.kind {
            continue;
        }
        // Not when the far end, or the kept line's own start, is on one of the two halves (a loop).
        let far = if b2 { &b.a } else { &b.b };
        let start = if b1 { &a.a } else { &a.b };
        if [far, start].iter().any(|e| matches!(e, End::Line { line, .. } if *line == l1 || *line == l2)) {
            continue;
        }
        // Keep l1, oriented to end at the item, and give it l2's far end; data only l2's line
        // number had is kept.
        let mut keep = a.clone();
        if a.obj != b.obj {
            let extra = p.data_of(b.obj).clone();
            if let Some(o) = p.obj_mut(a.obj) {
                for (k, v) in extra {
                    o.data.entry(k).or_insert(v);
                }
            }
        }
        if !b1 {
            std::mem::swap(&mut keep.a, &mut keep.b);
            keep.flip = !keep.flip;
            keep.pts.reverse();
        }
        keep.b = if b2 { b.a.clone() } else { b.b.clone() };
        // The user's bend points: the kept line's, then the other half's in the same direction.
        let mut rest = b.pts.clone();
        if b2 {
            rest.reverse();
        }
        keep.pts.extend(rest);
        for l in p.lines.iter_mut() {
            for e in [&mut l.a, &mut l.b] {
                if let End::Line { line, .. } = e {
                    if *line == l2 {
                        *line = l1;
                    }
                }
            }
        }
        if let Some(x) = p.lines.iter_mut().find(|l| l.id == l1) {
            *x = keep;
        }
        p.lines.retain(|l| l.id != l2);
    }
    // Ends on deleted items or lines stay where they were, open.
    let pos: HashMap<u32, Vec<[f64; 2]>> = p.items.iter().filter(|i| set.contains(&i.id)).map(|i| (i.id, (0..symbols::get(&i.sym).map_or(0, |s| s.ports.len())).map(|k| graph::port_pos(i, k as u8).map_or([i.x, i.y], |x| x.0)).collect())).collect();
    for l in p.lines.iter_mut() {
        for e in [&mut l.a, &mut l.b] {
            let to = match e {
                End::Port { item, port } if set.contains(item) => pos.get(item).and_then(|v| v.get(*port as usize)).copied(),
                End::Line { line, x, y } if set.contains(line) => Some([*x, *y]),
                _ => None,
            };
            if let Some([x, y]) = to {
                *e = End::Free { x, y };
            }
        }
    }
    for it in p.items.iter_mut() {
        if set.contains(&it.link) {
            it.link = 0;
        }
    }
    p.items.retain(|i| !set.contains(&i.id));
    p.lines.retain(|l| !set.contains(&l.id));
    p.notes.retain(|n| !set.contains(&n.id));
    if !keep {
        purge_objects(p, &touched);
    }
}

/// Of these objects, those no symbol and no line piece shows any more are deleted (with their
/// last view). Objects kept on purpose ("remove from the sheet only") are not touched.
fn purge_objects(p: &mut Project, objs: &[u32]) {
    let shown: HashSet<u32> = p.items.iter().map(|i| i.obj).chain(p.lines.iter().map(|l| l.obj)).collect();
    p.objects.retain(|o| shown.contains(&o.id) || !objs.contains(&o.id));
}

/// Puts an in-line item into a line: the item is turned to the line's direction and moved onto
/// it, the line is cut there, and the two halves join the item's ports (port "in" upstream).
/// Branches stay on the half they were on. Returns the new half's id.
pub fn split(p: &mut Project, line_id: u32, item_id: u32) -> Result<Vec<u32>, String> {
    let line = p.line(line_id).cloned().ok_or("That line no longer exists.")?;
    let it = p.item(item_id).cloned().ok_or("That symbol no longer exists.")?;
    let s = symbols::get(&it.sym).ok_or("There is no such symbol.")?;
    if !s.inline {
        return Err(format!("A {} does not go in a line.", s.name.to_lowercase()));
    }
    if line.sheet != it.sheet {
        return Err("The line is on another sheet.".into());
    }
    if [&line.a, &line.b].iter().any(|e| e.item().is_some_and(|x| x.0 == item_id)) {
        return Err("The symbol is already on that line.".into());
    }
    let routes = crate::view::routes(p, line.sheet, Some(item_id));
    let path = routes.get(&line_id).cloned().unwrap_or_else(|| vec![end_pt(p, &line.a), end_pt(p, &line.b)]);
    let (at, seg, _) = graph::nearest_on(&path, [it.x, it.y]);
    let (a, b) = (path[seg], path[seg + 1.min(path.len() - 1 - seg)]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let horiz = dx.abs() >= dy.abs();
    // Flow direction along this segment, then the turn that points port "in" → "out" along it.
    let sign = if horiz { dx.signum() } else { dy.signum() } * if line.flip { -1.0 } else { 1.0 };
    let rot = match (horiz, sign >= 0.0) {
        (true, true) => 0,
        (false, true) => 1,
        (true, false) => 2,
        (false, false) => 3,
    };
    let g = p.settings.grid.max(0.5);
    let (x, y) = if horiz { ((at[0] / g).round() * g, a[1]) } else { (a[0], (at[1] / g).round() * g) };
    let ports: Vec<u8> = s.ports.iter().enumerate().filter(|(_, x)| !x.signal).map(|(k, _)| k as u8).collect();
    // The upstream half is the one at `a`: it takes port "in" when the flow runs a → b.
    let (pa, pb) = if line.flip { (ports[1], ports[0]) } else { (ports[0], ports[1]) };
    {
        let item = find_item(p, item_id)?;
        item.x = x;
        item.y = y;
        item.rot = rot;
        item.flip = false;
    }
    if let (Some(size), true) = (p.data_of(line.obj).get("size").cloned(), s.cat.valve() || s.cat == Cat::Primary || s.cat == Cat::Fitting) {
        let o = p.item(item_id).map_or(0, |i| i.obj);
        if let Some(ob) = p.obj_mut(o) {
            ob.data.entry("size".into()).or_insert(size);
        }
    }
    // Where along the path the cut is, and where each of the user's bend points is: those before
    // the cut stay on the first half, those after go to the second.
    let cut = seg as f64 + if horiz { (x - a[0]) / dx.abs().max(1e-9) * dx.signum() } else { (y - a[1]) / dy.abs().max(1e-9) * dy.signum() }.clamp(0.0, 1.0);
    let along = |q: [f64; 2]| {
        let (_, k, _) = graph::nearest_on(&path, q);
        let (q0, q1) = (path[k], path[(k + 1).min(path.len() - 1)]);
        let len = (q1[0] - q0[0]).hypot(q1[1] - q0[1]).max(1e-9);
        k as f64 + ((q[0] - q0[0]).hypot(q[1] - q0[1]) / len).clamp(0.0, 1.0)
    };
    let (before, after): (Vec<[f64; 2]>, Vec<[f64; 2]>) = line.pts.iter().partition(|q| along(**q) < cut);
    let id = p.id();
    let mut second = line.clone();
    second.id = id;
    second.a = End::Port { item: item_id, port: pb };
    second.pts = after;
    {
        let first = find_line(p, line_id)?;
        first.b = End::Port { item: item_id, port: pa };
        first.pts = before;
    }
    // A reducer changes the size: the downstream half takes the next size down if it had one.
    p.lines.push(second);
    // Branches past the cut move to the second half.
    let moves: Vec<(u32, bool)> = p
        .lines
        .iter()
        .flat_map(|l| [(l.id, false, &l.a), (l.id, true, &l.b)])
        .filter_map(|(lid, b, e)| match e {
            End::Line { line, x, y } if *line == line_id => {
                (along([*x, *y]) > cut).then_some((lid, b))
            }
            _ => None,
        })
        .collect();
    for (lid, b) in moves {
        let l = find_line(p, lid)?;
        if let End::Line { line, .. } = if b { &mut l.b } else { &mut l.a } {
            *line = id;
        }
    }
    Ok(vec![id])
}

#[allow(clippy::too_many_arguments)]
/// An assembly from the selection: its symbols and notes, and its lines (an end on a symbol left
/// out becomes an open end where it was), moved to sit round (0, 0), with copies of their objects.
fn assembly(p: &Project, name: &str, ids: &[u32]) -> Result<model::Assembly, String> {
    let set: HashSet<u32> = ids.iter().copied().collect();
    let items: Vec<Item> = p.items.iter().filter(|i| set.contains(&i.id)).cloned().collect();
    if items.is_empty() {
        return Err("Select the symbols (and lines) to save as an assembly.".into());
    }
    let sheet = items[0].sheet;
    let inside: HashSet<u32> = items.iter().map(|i| i.id).collect();
    let free = |e: &End| match e {
        End::Port { item, .. } if !inside.contains(item) => {
            let q = crate::graph::end_pt(p, e);
            End::Free { x: q[0], y: q[1] }
        }
        End::Line { line, x, y } if !set.contains(line) => End::Free { x: *x, y: *y },
        e => e.clone(),
    };
    let lines: Vec<Line> = p.lines.iter().filter(|l| set.contains(&l.id) && l.sheet == sheet).map(|l| Line { a: free(&l.a), b: free(&l.b), ..l.clone() }).collect();
    let notes: Vec<Note> = p.notes.iter().filter(|n| set.contains(&n.id) && n.sheet == sheet).cloned().collect();
    let (xs, ys): (Vec<f64>, Vec<f64>) = items.iter().map(|i| (i.x, i.y)).unzip();
    let g = p.settings.grid.max(0.5);
    let cx = ((xs.iter().cloned().fold(f64::INFINITY, f64::min) + xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max)) / 2.0 / g).round() * g;
    let cy = ((ys.iter().cloned().fold(f64::INFINITY, f64::min) + ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max)) / 2.0 / g).round() * g;
    let mv = |e: &End| match e {
        End::Free { x, y } => End::Free { x: x - cx, y: y - cy },
        End::Line { line, x, y } => End::Line { line: *line, x: x - cx, y: y - cy },
        e => e.clone(),
    };
    let objs: Vec<model::Obj> = {
        let mut o: Vec<u32> = items.iter().map(|i| i.obj).chain(lines.iter().map(|l| l.obj)).filter(|o| *o != 0).collect();
        o.sort_unstable();
        o.dedup();
        o.iter().filter_map(|id| p.obj(*id)).cloned().collect()
    };
    Ok(model::Assembly {
        name: name.to_string(),
        items: items.into_iter().map(|i| Item { x: i.x - cx, y: i.y - cy, ..i }).collect(),
        lines: lines.into_iter().map(|l| Line { a: mv(&l.a), b: mv(&l.b), pts: l.pts.iter().map(|q| [q[0] - cx, q[1] - cy]).collect(), ..l }).collect(),
        notes: notes.into_iter().map(|n| Note { x: n.x - cx, y: n.y - cy, to: [n.to[0] - cx, n.to[1] - cy], ..n }).collect(),
        objs,
    })
}

#[allow(clippy::too_many_arguments)]
fn paste(p: &mut Project, sheet: u32, items: Vec<Item>, lines: Vec<Line>, notes: Vec<Note>, dx: f64, dy: f64, created: &mut Vec<u32>, src_objs: &[model::Obj]) -> Result<(), String> {
    finite(&[dx, dy])?;
    if p.sheet(sheet).is_none() {
        return Err("That sheet no longer exists.".into());
    }
    let mut map: HashMap<u32, u32> = HashMap::new();
    // Copies of the objects: one new object per object pasted, with the next free tag (or, for a
    // line number, the sheet's next sequence number).
    let mut objs: HashMap<u32, u32> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    let old = p.clone();
    let mut copy_obj = |p: &mut Project, o: u32, class: &str, taken: &mut HashSet<String>| -> u32 {
        if let Some(n) = objs.get(&o) {
            return *n;
        }
        // An assembly brings its own copies; a paste copies the project's.
        let src = src_objs.iter().find(|x| x.id == o).or_else(|| old.obj(o)).cloned().unwrap_or_else(|| model::Obj { class: class.into(), ..Default::default() });
        // An assembly keeps its tags where they are free; a copy takes the next ones.
        let free = !src_objs.is_empty() && !src.tag.trim().is_empty() && !taken.contains(&src.tag.to_uppercase()) && !p.objects.iter().any(|x| x.tag.eq_ignore_ascii_case(&src.tag));
        let tag = if free { src.tag.clone() } else { tags::bump(p, &src.tag, taken) };
        if !tag.is_empty() {
            taken.insert(tag.to_uppercase());
        }
        let n = p.new_obj(&src.class, &tag);
        let mut data = src.data.clone();
        if src.class == LINE_CLASS {
            data.insert("seq".into(), Val::Text(tags::next_seq(p, sheet)));
        }
        let keep_node = p.nodes.iter().any(|x| x.id == src.node);
        if let Some(ob) = p.obj_mut(n) {
            ob.data = data;
            if keep_node {
                ob.node = src.node;
            }
        }
        objs.insert(o, n);
        n
    };
    for mut it in items {
        symbols::get(&it.sym).ok_or("There is no such symbol.")?;
        let new = p.id();
        map.insert(it.id, new);
        it.id = new;
        it.sheet = sheet;
        it.x += dx;
        it.y += dy;
        it.link = 0;
        it.obj = copy_obj(p, it.obj, &it.sym.clone(), &mut taken);
        finite(&[it.x, it.y])?;
        created.push(new);
        p.items.push(it);
    }
    let line_ids: HashSet<u32> = lines.iter().map(|l| l.id).collect();
    let mut new_lines = vec![];
    for mut l in lines {
        let new = p.id();
        map.insert(l.id, new);
        l.id = new;
        new_lines.push(l);
    }
    for mut l in new_lines {
        for e in [&mut l.a, &mut l.b] {
            let here = end_pt(&old, e);
            *e = match e.clone() {
                End::Port { item, port } if map.contains_key(&item) => End::Port { item: map[&item], port },
                End::Line { line, x, y } if line_ids.contains(&line) => End::Line { line: map[&line], x: x + dx, y: y + dy },
                End::Free { x, y } => End::Free { x: x + dx, y: y + dy },
                _ => End::Free { x: here[0] + dx, y: here[1] + dy },
            };
        }
        for q in &mut l.pts {
            q[0] += dx;
            q[1] += dy;
        }
        l.sheet = sheet;
        l.obj = if l.kind.process() { copy_obj(p, l.obj, LINE_CLASS, &mut taken) } else { 0 };
        created.push(l.id);
        p.lines.push(l);
    }
    for mut n in notes {
        n.id = p.id();
        n.sheet = sheet;
        n.x += dx;
        n.y += dy;
        n.to = [n.to[0] + dx, n.to[1] + dy];
        created.push(n.id);
        p.notes.push(n);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_assembly_is_saved_and_placed_again() {
        let mut d = Doc::new(crate::examples::get("pump").unwrap());
        // The control valve station: LV-101 with its block valves and the lines between them.
        let tag = |d: &Doc, t: &str| d.p.items.iter().find(|i| d.p.tag_of(i) == t).unwrap().id;
        let lv = tag(&d, "LV-101");
        let net = crate::graph::Net::new(&d.p);
        let mut ids = vec![lv];
        for (n, _, _) in net.reach(lv, 0, false, 1, |_, _| true).into_iter().chain(net.reach(lv, 1, false, 1, |_, _| true)) {
            ids.push(n);
        }
        let near: Vec<u32> = d.p.lines.iter().filter(|l| [&l.a, &l.b].iter().all(|e| e.item().is_some_and(|x| ids.contains(&x.0)))).map(|l| l.id).collect();
        ids.extend(near.iter().copied());
        assert!(ids.len() >= 5, "{ids:?}");
        d.apply(Op::SaveAssembly { name: "CV station".into(), ids: ids.clone() }).unwrap();
        let a = d.p.settings.assemblies[0].clone();
        assert_eq!(a.items.len(), 3);
        assert!(!a.lines.is_empty() && a.objs.iter().any(|o| o.tag == "LV-101"));
        // Saved again under the same name: replaced, not added.
        d.apply(Op::SaveAssembly { name: "cv STATION".into(), ids: ids.clone() }).unwrap();
        assert_eq!(d.p.settings.assemblies.len(), 1);
        assert!(d.apply(Op::SaveAssembly { name: "Nothing".into(), ids: near.clone() }).is_err());
        // Placed on a new sheet: new objects, the next free tags, the data kept.
        let s2 = d.apply(Op::AddSheet { sheet: Sheet::default() }).unwrap()[0];
        let made = d.apply(Op::PlaceAssembly { name: "cv STATION".into(), sheet: s2, x: 200.0, y: 150.0 }).unwrap();
        let placed: Vec<&Item> = d.p.items.iter().filter(|i| made.contains(&i.id)).collect();
        assert_eq!(placed.len(), 3);
        let cv = placed.iter().find(|i| i.base_key() == "cv_pneu").unwrap();
        assert_eq!(d.p.tag_of(cv), "LV-102");
        assert_eq!(d.p.data_of(cv.obj).get("fail").map(|v| v.text()), Some("FC".into()));
        // In another project too, from a copy of the assembly.
        let mut e = Doc::new(Project::new());
        let mut st = e.p.settings.clone();
        st.assemblies = d.p.settings.assemblies.clone();
        e.apply(Op::SetSettings { settings: Box::new(st) }).unwrap();
        let s = e.p.sheets[0].id;
        let made = e.apply(Op::PlaceAssembly { name: "CV station".into(), sheet: s, x: 100.0, y: 100.0 }).unwrap();
        assert!(e.p.items.iter().any(|i| made.contains(&i.id) && e.p.tag_of(i) == "LV-101"));
        assert!(e.apply(Op::PlaceAssembly { name: "nope".into(), sheet: s, x: 0.0, y: 0.0 }).is_err());
    }

    #[test]
    fn chosen_data_shows_under_symbols() {
        let mut p = crate::examples::get("pump").unwrap();
        p.settings.labels = vec![model::LabelRule { class: "Pump".into(), keys: vec!["flow".into(), "head".into()] }];
        let s = p.sheets[0].clone();
        let net = crate::graph::Net::new(&p);
        let v = crate::view::sheet(&p, &s, &net, &[]);
        let pa = v.items.iter().find(|i| i.tag == "P-101A").unwrap();
        let t: Vec<String> = pa.texts.iter().filter_map(|x| if let crate::symbols::Prim::Text { s, .. } = x { Some(s.clone()) } else { None }).collect();
        assert!(t.iter().any(|x| x.ends_with("m³/h")) && t.iter().any(|x| x.ends_with(" m")), "{t:?}");
        // Vessels are not pumps.
        let v1 = v.items.iter().find(|i| i.tag == "V-101").unwrap();
        assert!(!v1.texts.iter().any(|x| matches!(x, crate::symbols::Prim::Text { s, .. } if s.ends_with("m³/h"))));
    }

    pub fn item(d: &mut Doc, sym: &str, x: f64, y: f64) -> u32 {
        let sheet = d.p.sheets[0].id;
        d.apply(Op::AddItem { item: Item { sheet, sym: sym.into(), x, y, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0]
    }
    pub fn connect(d: &mut Doc, a: (u32, u8), b: (u32, u8)) -> u32 {
        let sheet = d.p.sheets[0].id;
        d.apply(Op::AddLine { line: Line { sheet, a: End::Port { item: a.0, port: a.1 }, b: End::Port { item: b.0, port: b.1 }, ..Line::default() } }).unwrap()[0]
    }

    #[test]
    fn add_tags_and_undo() {
        let mut d = Doc::new(Project::new());
        let p1 = item(&mut d, "pump_cent", 50.0, 50.0);
        let p2 = item(&mut d, "pump_cent", 80.0, 50.0);
        assert_eq!(d.p.tag_of(d.p.item(p1).unwrap()), "P-101");
        assert_eq!(d.p.tag_of(d.p.item(p2).unwrap()), "P-102");
        let sheet = d.p.sheets[0].id;
        let i = d.apply(Op::AddItem { item: Item { sheet, sym: "inst_field".into(), x: 10.0, y: 10.0, ..Item::default() }, on: None, tag: "lt".into(), obj: None }).unwrap()[0];
        assert_eq!(d.p.tag_of(d.p.item(i).unwrap()), "LT-101");
        d.undo();
        assert!(d.p.item(i).is_none());
        d.redo();
        assert!(d.p.item(i).is_some());
    }

    #[test]
    fn a_failed_edit_changes_nothing() {
        let mut d = Doc::new(Project::new());
        let v = item(&mut d, "vvessel", 50.0, 50.0);
        let before = d.p.clone();
        assert!(d.apply(Op::Batch { ops: vec![Op::Move { ids: vec![v], dx: 5.0, dy: 0.0 }, Op::SetTag { id: 999_999, tag: "X".into() }] }).is_err());
        assert_eq!(d.p, before);
        assert!(d.apply(Op::Move { ids: vec![v], dx: f64::NAN, dy: 0.0 }).is_err());
        assert!(d.apply(Op::SetLine { line: Line { id: 77, ..Line::default() } }).is_err());
        assert_eq!(d.p, before);
    }

    #[test]
    fn split_and_merge() {
        let mut d = Doc::new(Project::new());
        let t = item(&mut d, "vvessel", 50.0, 100.0);
        let v = item(&mut d, "vvessel", 250.0, 100.0);
        // From the first vessel's right lower nozzle to the second's left lower nozzle: a straight run.
        let l = connect(&mut d, (t, 5), (v, 3));
        d.apply(Op::SetData { ids: vec![l], key: "size".into(), val: Some(Val::Text("3".into())) }).unwrap();
        let sheet = d.p.sheets[0].id;
        let made = d.apply(Op::AddItem { item: Item { sheet, sym: "gate".into(), x: 150.0, y: 109.0, ..Item::default() }, on: Some(l), tag: String::new(), obj: None }).unwrap();
        let (gv, l2) = (made[0], made[1]);
        let g = d.p.item(gv).unwrap();
        assert_eq!((g.y, g.rot), (108.0, 0), "moved onto the line and turned along it");
        let first = d.p.line(l).unwrap();
        let second = d.p.line(l2).unwrap();
        assert_eq!(first.b, End::Port { item: gv, port: 0 });
        assert_eq!(second.a, End::Port { item: gv, port: 1 });
        assert_eq!(second.b, End::Port { item: v, port: 3 });
        assert_eq!(d.p.data_of(second.obj).get("size"), Some(&Val::Text("3".into())), "both halves keep the line's data");
        assert_eq!(d.p.data_of(d.p.item(gv).unwrap().obj).get("size"), Some(&Val::Text("3".into())), "the valve takes the line size");
        // One run (same line number through the valve).
        let net = graph::Net::new(&d.p);
        assert_eq!(net.run_of[&l], net.run_of[&l2]);
        // Deleting the valve joins the halves again.
        d.apply(Op::Delete { ids: vec![gv], keep: false }).unwrap();
        assert_eq!(d.p.lines.len(), 1);
        let one = &d.p.lines[0];
        assert_eq!((one.a.clone(), one.b.clone()), (End::Port { item: t, port: 5 }, End::Port { item: v, port: 3 }));
    }

    #[test]
    fn split_and_merge_keep_the_users_bend_points() {
        let mut d = Doc::new(Project::new());
        let t = item(&mut d, "vvessel", 50.0, 100.0);
        let v = item(&mut d, "vvessel", 250.0, 100.0);
        let l = connect(&mut d, (t, 5), (v, 3));
        let pts = vec![[100.0, 108.0], [100.0, 160.0], [200.0, 160.0], [200.0, 108.0]];
        d.apply(Op::SetPts { id: l, pts: pts.clone() }).unwrap();
        let sheet = d.p.sheets[0].id;
        let made = d.apply(Op::AddItem { item: Item { sheet, sym: "gate".into(), x: 150.0, y: 160.0, ..Item::default() }, on: Some(l), tag: String::new(), obj: None }).unwrap();
        let (gv, l2) = (made[0], made[1]);
        assert_eq!(d.p.line(l).unwrap().pts, pts[..2].to_vec(), "the bends before the valve stay on the first half");
        assert_eq!(d.p.line(l2).unwrap().pts, pts[2..].to_vec(), "the bends after it go to the second");
        d.apply(Op::Delete { ids: vec![gv], keep: false }).unwrap();
        assert_eq!(d.p.lines.len(), 1);
        assert_eq!(d.p.lines[0].pts, pts, "joined again, the line has all its bends back");
    }

    #[test]
    fn split_follows_the_flow_and_moves_branches() {
        let mut d = Doc::new(Project::new());
        let a = item(&mut d, "vvessel", 250.0, 100.0);
        let b = item(&mut d, "vvessel", 50.0, 100.0);
        // Drawn right to left: flow runs from x = 240 to x = 60.
        let l = connect(&mut d, (a, 3), (b, 5));
        let sheet = d.p.sheets[0].id;
        let br = d.apply(Op::AddLine { line: Line { sheet, a: End::Line { line: l, x: 90.0, y: 108.0 }, b: End::Free { x: 90.0, y: 150.0 }, ..Line::default() } }).unwrap()[0];
        let made = d.apply(Op::AddItem { item: Item { sheet, sym: "check".into(), x: 150.0, y: 108.0, ..Item::default() }, on: Some(l), tag: String::new(), obj: None }).unwrap();
        let g = d.p.item(made[0]).unwrap();
        assert_eq!(g.rot, 2, "the check valve points along the flow (towards −x)");
        // The branch at x = 90 is downstream of the cut, on the second half.
        assert_eq!(d.p.line(br).unwrap().a, End::Line { line: made[1], x: 90.0, y: 108.0 });
    }

    #[test]
    fn paste_bumps_tags_and_keeps_internal_lines() {
        let mut d = Doc::new(Project::new());
        let p1 = item(&mut d, "pump_cent", 50.0, 50.0);
        d.apply(Op::SetTag { id: p1, tag: "P-101A".into() }).unwrap();
        let v = item(&mut d, "check", 80.0, 44.0);
        let l = connect(&mut d, (p1, 1), (v, 0));
        let sheet = d.p.sheets[0].id;
        let (items, lines) = (vec![d.p.item(p1).unwrap().clone(), d.p.item(v).unwrap().clone()], vec![d.p.line(l).unwrap().clone()]);
        let made = d.apply(Op::Paste { sheet, items, lines, notes: vec![], dx: 0.0, dy: 40.0 }).unwrap();
        assert_eq!(d.p.tag_of(d.p.item(made[0]).unwrap()), "P-101B");
        let nl = d.p.line(made[2]).unwrap();
        assert_eq!(nl.a, End::Port { item: made[0], port: 1 });
        assert_eq!(nl.b, End::Port { item: made[1], port: 0 });
    }

    #[test]
    fn offpage_pairs_and_sheets() {
        let mut d = Doc::new(Project::new());
        let s2 = d.apply(Op::AddSheet { sheet: Sheet::default() }).unwrap()[0];
        assert_eq!(d.p.sheet(s2).unwrap().number, "PID-002");
        let a = item(&mut d, "offpage", 380.0, 100.0);
        let b = d.apply(Op::AddItem { item: Item { sheet: s2, sym: "offpage".into(), x: 30.0, y: 100.0, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
        d.apply(Op::Link { a, b }).unwrap();
        assert_eq!((d.p.item(a).unwrap().link, d.p.item(b).unwrap().link), (b, a));
        assert!(d.apply(Op::Link { a, b: a }).is_err());
        d.apply(Op::DeleteSheet { id: s2 }).unwrap();
        assert_eq!(d.p.item(a).unwrap().link, 0);
        assert!(d.apply(Op::DeleteSheet { id: d.p.sheets[0].id }).is_err());
    }

    #[test]
    fn objects_outlive_their_symbols_on_request_and_show_on_two_sheets() {
        let mut d = Doc::new(Project::new());
        let v = item(&mut d, "vvessel", 50.0, 100.0);
        let obj = d.p.item(v).unwrap().obj;
        // A second view of the same object on a second sheet: one tag, no duplicate.
        let s2 = d.apply(Op::AddSheet { sheet: Sheet::default() }).unwrap()[0];
        let v2 = d.apply(Op::AddItem { item: Item { sheet: s2, sym: "vvessel".into(), x: 80.0, y: 100.0, ..Item::default() }, on: None, tag: String::new(), obj: Some(obj) }).unwrap()[0];
        assert_eq!(d.p.item(v2).unwrap().obj, obj);
        assert!(crate::tags::duplicates(&d.p).is_empty());
        // Removing one view keeps the object; removing the last with keep leaves it, not drawn.
        d.apply(Op::Delete { ids: vec![v], keep: false }).unwrap();
        assert!(d.p.obj(obj).is_some());
        d.apply(Op::Delete { ids: vec![v2], keep: true }).unwrap();
        assert!(d.p.obj(obj).is_some() && d.p.items.is_empty());
        // An object no view shows can be placed again, and deleted with every view.
        let v3 = d.apply(Op::AddItem { item: Item { sheet: s2, sym: "vvessel".into(), ..Item::default() }, on: None, tag: String::new(), obj: Some(obj) }).unwrap()[0];
        d.apply(Op::DeleteObjects { ids: vec![obj] }).unwrap();
        assert!(d.p.obj(obj).is_none() && d.p.item(v3).is_none());
        // The history recorded the object's life.
        assert!(d.history.iter().any(|c| c.obj == obj && c.what == "add") && d.history.iter().any(|c| c.obj == obj && c.what == "delete"));
    }
}