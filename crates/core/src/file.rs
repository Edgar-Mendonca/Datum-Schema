//! The project file (`.dschema`): one SQLite database. Plant objects and their attribute values are
//! tables of their own, so the file can be queried by any SQLite tool; the views (sheets, symbols,
//! line pieces, notes) are rows with their geometry; issued datasheet revisions keep their snapshot;
//! every change to an object is a row of the history. Files from 0.1.0–0.1.4 (JSON) open and
//! convert.
//!
//! Writing is atomic: the database is built in a temporary file next to the target, which then
//! replaces it in one step. Reading takes each table on its own, so a damaged one is reported and
//! left out instead of the whole file failing.

use crate::doc::{read_limited, Change, MAX_FILE};
use crate::model::{self, Data, Issue, Item, Line, Node, Note, Obj, Project, Sheet, Val};
use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;

const SCHEMA: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE nodes (id INTEGER PRIMARY KEY, parent INTEGER NOT NULL, level TEXT NOT NULL, name TEXT NOT NULL);
CREATE TABLE objects (id INTEGER PRIMARY KEY, uid TEXT NOT NULL, class TEXT NOT NULL, tag TEXT NOT NULL, node INTEGER NOT NULL);
CREATE TABLE attributes (object INTEGER NOT NULL, name TEXT NOT NULL, number REAL, text TEXT, PRIMARY KEY (object, name));
CREATE TABLE sheets (id INTEGER PRIMARY KEY, position INTEGER NOT NULL, sheet TEXT NOT NULL);
CREATE TABLE items (id INTEGER PRIMARY KEY, sheet INTEGER NOT NULL, object INTEGER NOT NULL, symbol TEXT NOT NULL, x REAL NOT NULL, y REAL NOT NULL, rot INTEGER NOT NULL, flip INTEGER NOT NULL, scale REAL NOT NULL, link INTEGER NOT NULL, base TEXT NOT NULL DEFAULT '');
CREATE TABLE lines (id INTEGER PRIMARY KEY, sheet INTEGER NOT NULL, object INTEGER NOT NULL, line TEXT NOT NULL);
CREATE TABLE underlays (sheet INTEGER PRIMARY KEY, draw TEXT NOT NULL, rest TEXT NOT NULL DEFAULT '');
CREATE TABLE drawings (sheet INTEGER PRIMARY KEY, drawing TEXT NOT NULL);
CREATE TABLE snapshots (sheet INTEGER NOT NULL, rev TEXT NOT NULL, body TEXT NOT NULL, PRIMARY KEY (sheet, rev));
CREATE TABLE notes (id INTEGER PRIMARY KEY, sheet INTEGER NOT NULL, note TEXT NOT NULL);
CREATE TABLE issues (seq INTEGER PRIMARY KEY, object INTEGER NOT NULL, rev TEXT NOT NULL, status TEXT NOT NULL, date TEXT NOT NULL, issued_by TEXT NOT NULL, note TEXT NOT NULL, snapshot TEXT NOT NULL);
CREATE TABLE history (seq INTEGER PRIMARY KEY, time INTEGER NOT NULL, user TEXT NOT NULL, what TEXT NOT NULL, object INTEGER NOT NULL, uid TEXT NOT NULL, name TEXT NOT NULL, old TEXT NOT NULL, new TEXT NOT NULL);
CREATE VIEW object_attributes AS SELECT o.tag, o.class, a.name, coalesce(a.number, a.text) AS value FROM objects o JOIN attributes a ON a.object = o.id;
";

fn sql(e: rusqlite::Error) -> String {
    format!("The project file could not be written or read: {e}")
}

/// Writes the project and its history to `path` as a SQLite database, atomically.
pub fn write(path: &Path, p: &Project, history: &[Change]) -> Result<(), String> {
    // A temporary file of this process's own: two windows saving at once never share one.
    let tmp = path.with_extension(format!("dschema.saving-{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let res = (|| -> Result<(), String> {
        let mut c = Connection::open(&tmp).map_err(sql)?;
        c.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA application_id = 1146308451;").map_err(sql)?;
        c.execute_batch(SCHEMA).map_err(sql)?;
        let t = c.transaction().map_err(sql)?;
        let js = |v: &dyn erased::Ser| v.json();
        for (k, v) in [("format", model::FORMAT.to_string()), ("app", format!("Datum Schema {}", env!("CARGO_PKG_VERSION"))), ("name", p.name.clone()), ("units", p.units.clone()), ("next", p.next.to_string()), ("title", js(&p.title)), ("settings", js(&p.settings)), ("symbols", js(&p.custom_syms)), ("comments", js(&p.comments)), ("bin", js(&p.bin)), ("sources", js(&p.sources)), ("evidence", js(&p.evidence)), ("virtual", js(&p.items.iter().filter(|i| i.virt).map(|i| i.id).collect::<Vec<u32>>()))] {
            t.execute("INSERT INTO meta VALUES (?1, ?2)", params![k, v]).map_err(sql)?;
        }
        for n in &p.nodes {
            t.execute("INSERT INTO nodes VALUES (?1, ?2, ?3, ?4)", params![n.id, n.parent, n.level, n.name]).map_err(sql)?;
        }
        for o in &p.objects {
            t.execute("INSERT INTO objects VALUES (?1, ?2, ?3, ?4, ?5)", params![o.id, o.uid, o.class, o.tag, o.node]).map_err(sql)?;
            for (k, v) in &o.data {
                let (num, text) = match v { Val::Num(x) => (Some(*x), None), Val::Text(s) => (None, Some(s.as_str())) };
                t.execute("INSERT INTO attributes VALUES (?1, ?2, ?3, ?4)", params![o.id, k, num, text]).map_err(sql)?;
            }
        }
        for (i, s) in p.sheets.iter().enumerate() {
            t.execute("INSERT INTO sheets VALUES (?1, ?2, ?3)", params![s.id, i as i64, js(s)]).map_err(sql)?;
            if let Some(u) = &s.underlay {
                t.execute("INSERT INTO underlays VALUES (?1, ?2, ?3)", params![s.id, u.draw.as_str(), u.rest.as_str()]).map_err(sql)?;
            }
            if !s.drawing.is_empty() {
                t.execute("INSERT INTO drawings VALUES (?1, ?2)", params![s.id, js(s.drawing.0.as_ref())]).map_err(sql)?;
            }
            for x in &s.snaps {
                if let Some(b) = &x.body {
                    t.execute("INSERT OR REPLACE INTO snapshots VALUES (?1, ?2, ?3)", params![s.id, x.rev, js(b.as_ref())]).map_err(sql)?;
                }
            }
        }
        // Deleted sheets keep their issued snapshots (0.11.26).
        for b in &p.bin {
            for x in &b.sheet.snaps {
                if let Some(body) = &x.body {
                    t.execute("INSERT OR REPLACE INTO snapshots VALUES (?1, ?2, ?3)", params![b.sheet.id, x.rev, js(body.as_ref())]).map_err(sql)?;
                }
            }
        }
        for it in &p.items {
            t.execute("INSERT INTO items VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)", params![it.id, it.sheet, it.obj, it.sym, it.x, it.y, it.rot, it.flip, it.scale, it.link, it.base]).map_err(sql)?;
        }
        for l in &p.lines {
            t.execute("INSERT INTO lines VALUES (?1, ?2, ?3, ?4)", params![l.id, l.sheet, l.obj, js(l)]).map_err(sql)?;
        }
        for n in &p.notes {
            t.execute("INSERT INTO notes VALUES (?1, ?2, ?3)", params![n.id, n.sheet, js(n)]).map_err(sql)?;
        }
        for (i, s) in p.issues.iter().enumerate() {
            t.execute("INSERT INTO issues VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)", params![i as i64, s.obj, s.rev, s.status, s.date, s.by, s.note, js(&s.values)]).map_err(sql)?;
        }
        for h in history {
            t.execute("INSERT INTO history VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", params![h.seq as i64, h.time as i64, h.user, h.what, h.obj, h.uid, h.key, h.old, h.new]).map_err(sql)?;
        }
        t.commit().map_err(sql)?;
        c.close().map_err(|(_, e)| sql(e))?;
        // Make sure the bytes are on disk before the rename.
        // (Windows refuses to flush a read-only handle, so open it for writing.)
        std::fs::OpenOptions::new().write(true).open(&tmp).and_then(|f| f.sync_all()).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not save {}: {e}", path.display())
    })
}

/// Serialising any value to JSON text without naming its type (for the JSON columns).
mod erased {
    pub trait Ser {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Ser for T {
        fn json(&self) -> String {
            serde_json::to_string(self).unwrap_or_default()
        }
    }
}

/// Reads a project file: SQLite (0.1.5 on), or JSON (0.1.0–0.1.4, and recovery copies).
pub fn read(path: &Path) -> Result<(Project, Vec<Change>, Vec<String>), String> {
    let len = std::fs::metadata(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > MAX_FILE {
        return Err(format!("{} is {} MB; Datum Schema opens files up to {} MB.", path.display(), len / 1_048_576, MAX_FILE / 1_048_576));
    }
    let mut head = [0u8; 16];
    let n = std::io::Read::read(&mut std::fs::File::open(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?, &mut head).unwrap_or(0);
    if n == 16 && &head == b"SQLite format 3\0" {
        return read_sqlite(path);
    }
    let (p, w) = model::from_json(&read_limited(path)?)?;
    Ok((p, vec![], w))
}

fn read_sqlite(path: &Path) -> Result<(Project, Vec<Change>, Vec<String>), String> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| format!("This is not a Datum Schema project ({e})."))?;
    let mut w: Vec<String> = vec![];
    let meta = |k: &str| -> Option<String> { c.query_row("SELECT value FROM meta WHERE key = ?1", params![k], |r| r.get::<_, String>(0)).ok() };
    let format: u32 = meta("format").and_then(|f| f.parse().ok()).ok_or("This is not a Datum Schema project (it has no format).")?;
    if format > model::FORMAT {
        return Err(format!("This file was saved by a newer Datum Schema (format {format}). Update Datum Schema to open it."));
    }
    let mut p = Project { sheets: vec![], nodes: vec![], ..Project::new() };
    p.name = meta("name").unwrap_or_default();
    p.units = meta("units").unwrap_or_else(|| "SI".into());
    p.next = meta("next").and_then(|n| n.parse().ok()).unwrap_or(1);
    // A part that is there but cannot be read is said (0.11.26): the project opens without it,
    // and the file is not saved over (see `lost`).
    p.title = meta_json(meta("title"), "title block", &mut w);
    p.settings = meta_json(meta("settings"), "project settings (rules, specs, tag formats, accepted problems)", &mut w);
    p.custom_syms = meta_json(meta("symbols"), "project symbols", &mut w);
    p.comments = meta_json(meta("comments"), "review comments", &mut w);
    p.bin = meta_json(meta("bin"), "deleted sheets", &mut w);
    p.sources = meta_json(meta("sources"), "converted drawings' sources", &mut w);
    p.evidence = meta_json(meta("evidence"), "converted symbols' evidence", &mut w);
    // Each table on its own; rows that cannot be read are counted and left out.
    fn table<T>(c: &Connection, q: &str, what: &str, w: &mut Vec<String>, f: impl Fn(&rusqlite::Row) -> rusqlite::Result<Option<T>>) -> Vec<T> {
        let mut out = vec![];
        let mut bad = 0;
        match c.prepare(q) {
            Ok(mut st) => match st.query_map([], |r| f(r)) {
                Ok(rows) => {
                    // Every row, never the first so many (0.11.26): a table longer than a project
                    // can hold refuses the file rather than open part of it.
                    let cap = ROW_CAP.with(|c| c.get());
                    for (n, r) in rows.enumerate() {
                        if n >= cap {
                            w.push(format!("{OVER} {what} than Datum Schema opens ({cap}); it was not opened, so nothing in it is lost."));
                            break;
                        }
                        match r {
                            Ok(Some(x)) => out.push(x),
                            _ => bad += 1,
                        }
                    }
                }
                Err(_) => w.push(format!("The file's {what} could not be read.")),
            },
            Err(_) => w.push(format!("The file's {what} could not be read.")),
        }
        if bad > 0 {
            w.push(format!("{bad} {what} could not be read and were left out."));
        }
        out
    }
    p.nodes = table(&c, "SELECT id, parent, level, name FROM nodes", "hierarchy levels", &mut w, |r| Ok(Some(Node { id: r.get(0)?, parent: r.get(1)?, level: r.get(2)?, name: r.get(3)? })));
    let mut objects: Vec<Obj> = table(&c, "SELECT id, uid, class, tag, node FROM objects", "objects", &mut w, |r| Ok(Some(Obj { id: r.get(0)?, uid: r.get(1)?, class: r.get(2)?, tag: r.get(3)?, node: r.get(4)?, data: Data::new() })));
    let attrs: Vec<(u32, String, Val)> = table(&c, "SELECT object, name, number, text FROM attributes", "attribute values", &mut w, |r| {
        let (num, text): (Option<f64>, Option<String>) = (r.get(2)?, r.get(3)?);
        Ok(num.map(Val::Num).or(text.map(Val::Text)).map(|v| (r.get::<_, u32>(0).unwrap_or(0), r.get::<_, String>(1).unwrap_or_default(), v)))
    });
    let index: std::collections::HashMap<u32, usize> = objects.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
    for (o, k, v) in attrs {
        if let Some(&i) = index.get(&o) {
            objects[i].data.insert(k, v);
        }
    }
    p.objects = objects;
    // Gas control valves sized before 0.11.26 came out 8.65 times too small: said on opening.
    let older = meta("app").and_then(|a| a.rsplit(' ').next().map(version)).is_some_and(|v| v < (0, 11, 26));
    let sized = p.objects.iter().filter(|o| o.data.contains_key("cv_required")).count();
    if older && sized > 0 {
        w.push(format!("{sized} control valves were sized by a version before 0.11.26, which made a gas valve's required Cv 8.65 times too small: size the gas valves again (Sizing) before using their Cv."));
    }
    let mut sheets: Vec<(i64, Sheet)> = table(&c, "SELECT position, sheet FROM sheets", "sheets", &mut w, |r| Ok(serde_json::from_str::<Sheet>(&r.get::<_, String>(1)?).ok().map(|s| (r.get::<_, i64>(0).unwrap_or(0), s))));
    sheets.sort_by_key(|x| x.0);
    p.sheets = sheets.into_iter().map(|x| x.1).collect();
    // Issued snapshots (from format 4).
    if p.sheets.iter().any(|s| !s.snaps.is_empty()) {
        let bodies: std::collections::HashMap<(u32, String), String> = table(&c, "SELECT sheet, rev, body FROM snapshots", "issued revisions", &mut w, |r| Ok(Some(((r.get(0)?, r.get(1)?), r.get(2)?)))).into_iter().collect();
        for s in &mut p.sheets {
            for x in &mut s.snaps {
                x.body = bodies.get(&(s.id, x.rev.clone())).and_then(|b| serde_json::from_str(b).ok()).map(std::sync::Arc::new);
            }
        }
    }
    // Old drawings behind sheets (from format 4).
    if p.sheets.iter().any(|s| s.underlay.is_some()) {
        let draws: std::collections::HashMap<u32, String> = table(&c, "SELECT sheet, draw FROM underlays", "background drawings", &mut w, |r| Ok(Some((r.get(0)?, r.get(1)?)))).into_iter().collect();
        // What is left to convert (0.11.12; a file from before has no such column).
        let rests: std::collections::HashMap<u32, String> = if c.prepare("SELECT rest FROM underlays LIMIT 0").is_ok() { table(&c, "SELECT sheet, rest FROM underlays", "background drawings", &mut w, |r| Ok(Some((r.get(0)?, r.get(1)?)))).into_iter().collect() } else { Default::default() };
        for s in &mut p.sheets {
            if let Some(u) = s.underlay.as_mut() {
                u.draw = std::sync::Arc::new(draws.get(&s.id).cloned().unwrap_or_default());
                u.rest = std::sync::Arc::new(rests.get(&s.id).cloned().unwrap_or_default());
            }
        }
    }
    // Drawing layers (0.11.14; a file from before has no such table).
    if c.prepare("SELECT drawing FROM drawings LIMIT 0").is_ok() {
        let rows: std::collections::HashMap<u32, String> = table(&c, "SELECT sheet, drawing FROM drawings", "drawing layers", &mut w, |r| Ok(Some((r.get(0)?, r.get(1)?)))).into_iter().collect();
        for s in &mut p.sheets {
            if let Some(text) = rows.get(&s.id) {
                match serde_json::from_str::<crate::drawing::Drawing>(text) {
                    Ok(mut dr) => {
                        dr.normalize();
                        s.drawing = crate::drawing::DrawingRef(std::sync::Arc::new(dr));
                        if s.drawing_rev.is_empty() {
                            s.drawing_rev = crate::drawing::new_rev();
                        }
                    }
                    Err(_) => w.push(format!("Sheet {}'s drawing layer could not be read; the sheet opens without it.", s.number)),
                }
            }
        }
    }
    // The drawing standard's base symbol is in the items table from format 4.
    let base = if format >= 4 { ", base" } else { ", ''" };
    p.items = table(&c, &format!("SELECT id, sheet, object, symbol, x, y, rot, flip, scale, link{base} FROM items"), "symbols", &mut w, |r| {
        Ok(Some(Item { id: r.get(0)?, sheet: r.get(1)?, obj: r.get(2)?, sym: r.get(3)?, x: r.get(4)?, y: r.get(5)?, rot: r.get::<_, i64>(6)?.rem_euclid(4) as u8, flip: r.get(7)?, scale: r.get(8)?, link: r.get(9)?, base: r.get(10)?, virt: false }))
    });
    // Virtual instruments (ids in the meta table, so older versions read the file and draw them).
    let virt: std::collections::HashSet<u32> = meta("virtual").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for it in p.items.iter_mut() {
        it.virt = virt.contains(&it.id);
    }
    p.lines = table(&c, "SELECT line FROM lines", "lines", &mut w, |r| Ok(serde_json::from_str::<Line>(&r.get::<_, String>(0)?).ok()));
    p.notes = table(&c, "SELECT note FROM notes", "notes", &mut w, |r| Ok(serde_json::from_str::<Note>(&r.get::<_, String>(0)?).ok()));
    // Datasheet revisions (format 3 on; format 2 files have none).
    if format >= 3 {
        p.issues = table(&c, "SELECT object, rev, status, date, issued_by, note, snapshot FROM issues ORDER BY seq", "datasheet revisions", &mut w, |r| {
            Ok(serde_json::from_str(&r.get::<_, String>(6)?).ok().map(|values| Issue { obj: r.get(0).unwrap_or(0), rev: r.get(1).unwrap_or_default(), status: r.get(2).unwrap_or_default(), date: r.get(3).unwrap_or_default(), by: r.get(4).unwrap_or_default(), note: r.get(5).unwrap_or_default(), values }))
        });
    }
    let history = table(&c, "SELECT seq, time, user, what, object, uid, name, old, new FROM history ORDER BY seq", "history entries", &mut w, |r| {
        Ok(Some(Change { seq: r.get::<_, i64>(0)?.max(0) as u64, time: r.get::<_, i64>(1)?.max(0) as u64, user: r.get(2)?, what: r.get(3)?, obj: r.get(4)?, uid: r.get(5)?, key: r.get(6)?, old: r.get(7)?, new: r.get(8)? }))
    });
    if let Some(m) = w.iter().find(|m| m.starts_with(OVER)) {
        return Err(m.clone());
    }
    w.extend(p.normalize());
    // Issued snapshots of deleted sheets (0.11.26: kept in the bin, restored with the sheet).
    if p.bin.iter().any(|b| !b.sheet.snaps.is_empty()) && c.prepare("SELECT body FROM snapshots LIMIT 0").is_ok() {
        let bodies: std::collections::HashMap<(u32, String), String> = table(&c, "SELECT sheet, rev, body FROM snapshots", "issued revisions", &mut w, |r| Ok(Some(((r.get(0)?, r.get(1)?), r.get(2)?)))).into_iter().collect();
        for b in &mut p.bin {
            for x in &mut b.sheet.snaps {
                x.body = bodies.get(&(b.sheet.id, x.rev.clone())).and_then(|t| serde_json::from_str(t).ok()).map(std::sync::Arc::new);
            }
        }
    }
    Ok((p, history, w))
}

/// "0.11.25" as (0, 11, 25); anything unreadable as 0s.
fn version(v: &str) -> (u32, u32, u32) {
    let mut n = v.trim().split('.').map(|x| x.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().unwrap_or(0));
    (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0))
}

/// The start of the message for a table longer than a project can hold.
const OVER: &str = "The file has more";
/// The most rows read from one table: far more than any project holds (a 200 MB file has fewer),
/// few enough that a hostile file cannot exhaust memory.
pub const MAX_ROWS: usize = 5_000_000;
thread_local! {
    /// The row limit (tests lower it to try the boundary).
    static ROW_CAP: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_ROWS) };
}

/// A JSON part of the meta table: the default when it is not there (an older file), the default
/// and a message when it is there but cannot be read.
fn meta_json<T: serde::de::DeserializeOwned + Default>(raw: Option<String>, what: &str, w: &mut Vec<String>) -> T {
    match raw {
        None => T::default(),
        Some(t) => serde_json::from_str(&t).unwrap_or_else(|_| {
            w.push(format!("The file's {what} could not be read; the project opens without them."));
            T::default()
        }),
    }
}

/// Whether a message from opening a file says that something in it was left out (so saving
/// over the file would lose it), rather than put right.
pub fn says_lost(m: &str) -> bool {
    ["could not be read", "left out", "were kept", "was removed", "it is blank", "the defaults are used"].iter().any(|k| m.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("datum-schema-test-{}-{}", std::process::id(), name));
        let _ = std::fs::create_dir_all(&d);
        d.join("p.dschema")
    }

    #[test]
    fn format_2_files_have_no_datasheet_revisions_and_open_cleanly() {
        let path = tmp("f2");
        crate::doc::Doc::new(crate::examples::get("pump").unwrap()).save(&path).unwrap();
        let c = Connection::open(&path).unwrap();
        c.execute_batch("DROP TABLE issues; UPDATE meta SET value = '2' WHERE key = 'format';").unwrap();
        drop(c);
        let (p, _, w) = read(&path).unwrap();
        assert!(w.is_empty() && p.issues.is_empty(), "{w:?}");
        // A file from a newer version says so.
        let c = Connection::open(&path).unwrap();
        c.execute("UPDATE meta SET value = ?1 WHERE key = 'format'", [(model::FORMAT + 1).to_string()]).unwrap();
        drop(c);
        assert!(read(&path).unwrap_err().contains("newer"));
    }

    #[test]
    fn sqlite_round_trip_with_history() {
        let mut d = crate::doc::Doc::new(crate::examples::get("pump").unwrap());
        d.user = "Tester".into();
        let pump = d.p.objects.iter().find(|o| o.tag == "P-101A").unwrap().id;
        d.apply(crate::doc::Op::SetData { ids: vec![pump], key: "service".into(), val: Some(Val::Text("Transfer «duty» 'quoted'".into())) }).unwrap();
        let path = tmp("rt");
        d.save(&path).unwrap();
        let (back, hist, w) = read(&path).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back, d.p);
        assert_eq!(hist, d.history);
        assert!(hist.iter().any(|h| h.what == "set" && h.key == "service" && h.user == "Tester" && h.new.contains("«duty»")));
        // The file is plain SQLite: its objects can be queried.
        let c = Connection::open(&path).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM object_attributes WHERE tag = 'P-101A' AND name = 'service'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn json_files_from_0_1_convert() {
        // A 0.1 file: tags and data on the symbols and line pieces.
        let old = r#"{"format":1,"name":"Old","sheets":[{"id":1,"number":"PID-001"}],
          "items":[{"id":2,"sheet":1,"sym":"vvessel","x":50,"y":100,"tag":"V-1","data":{"service":"Old drum"}},
                   {"id":3,"sheet":1,"sym":"gate","x":150,"y":108,"tag":"HV-1"},
                   {"id":4,"sheet":1,"sym":"vvessel","x":250,"y":100,"tag":"V-2"}],
          "lines":[{"id":5,"sheet":1,"kind":"major","a":{"at":"port","item":2,"port":5},"b":{"at":"port","item":3,"port":0},"data":{"size":"3","seq":"7"}},
                   {"id":6,"sheet":1,"kind":"major","a":{"at":"port","item":3,"port":1},"b":{"at":"port","item":4,"port":3},"data":{"size":"3","seq":"7"}}],
          "next":7}"#;
        let path = tmp("old");
        std::fs::write(&path, old).unwrap();
        let (p, _, w) = read(&path).unwrap();
        assert!(w.iter().any(|x| x.contains("0.1.4 or earlier")));
        let v1 = p.items.iter().find(|i| i.id == 2).unwrap();
        assert_eq!(p.tag_of(v1), "V-1");
        assert_eq!(p.data_of(v1.obj).get("service"), Some(&Val::Text("Old drum".into())));
        let (a, b) = (p.line(5).unwrap(), p.line(6).unwrap());
        assert_eq!(a.obj, b.obj, "one line number through the valve: one object");
        assert_eq!(p.data_of(a.obj).get("seq"), Some(&Val::Text("7".into())));
    }

    #[test]
    fn damaged_databases_say_why() {
        let mut d = crate::doc::Doc::new(crate::examples::get("compressor").unwrap());
        let path = tmp("dmg");
        d.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        for cut in [16usize, 100, 1000, bytes.len() / 2, bytes.len() - 10] {
            std::fs::write(&path, &bytes[..cut.min(bytes.len())]).unwrap();
            match read(&path) {
                Ok((p, _, _)) => {
                    let mut q = p.clone();
                    assert!(q.normalize().is_empty());
                }
                Err(e) => assert!(!e.is_empty()),
            }
        }
        // Garbled pages.
        let mut g = bytes.clone();
        for i in (200..g.len()).step_by(97) {
            g[i] ^= 0x5A;
        }
        std::fs::write(&path, &g).unwrap();
        let _ = read(&path);
    }

    /// 0.11.26: every row of a long table is read (the audit's 200 020 attribute values, which
    /// the first 200 000 rows lost), and a table longer than the limit refuses the file instead of
    /// opening part of it.
    #[test]
    fn long_tables_are_read_whole_or_refused() {
        let mut p = Project::new();
        for k in 0..10_001u32 {
            let o = p.new_obj("Equipment", &format!("E-{k}"));
            let ob = p.obj_mut(o).unwrap();
            for a in 0..20 {
                ob.data.insert(format!("a{a}"), Val::Num(a as f64));
            }
        }
        let n: usize = p.objects.iter().map(|o| o.data.len()).sum();
        assert_eq!(n, 200_020);
        let path = tmp("long");
        crate::doc::Doc::new(p).save(&path).unwrap();
        let (q, _, w) = read(&path).unwrap();
        assert_eq!(q.objects.iter().map(|o| o.data.len()).sum::<usize>(), 200_020, "{w:?}");
        // At the limit: opens; one row over: refused, saying why.
        ROW_CAP.with(|c| c.set(200_020));
        assert!(read(&path).is_ok());
        ROW_CAP.with(|c| c.set(200_019));
        let e = read(&path).unwrap_err();
        ROW_CAP.with(|c| c.set(MAX_ROWS));
        assert!(e.contains("attribute values") && e.contains("nothing in it is lost"), "{e}");
    }

    /// 0.11.26: a part of the file that cannot be read is said, and the file is never saved over:
    /// Save As keeps the original as it was.
    #[test]
    fn a_damaged_file_is_not_saved_over() {
        let path = tmp("settings");
        crate::doc::Doc::new(crate::examples::get("pump").unwrap()).save(&path).unwrap();
        let c = Connection::open(&path).unwrap();
        c.execute("UPDATE meta SET value = '{not json' WHERE key = 'settings'", []).unwrap();
        drop(c);
        let before = std::fs::read(&path).unwrap();
        let (mut d, w) = crate::doc::Doc::open(&path).unwrap();
        assert!(d.damaged && w.iter().any(|m| m.contains("project settings") && says_lost(m)), "{w:?}");
        let e = d.save(&path).unwrap_err();
        assert!(e.contains("Save As"), "{e}");
        assert_eq!(std::fs::read(&path).unwrap(), before, "the original stays as it was");
        let other = path.with_file_name("copy.dschema");
        d.save(&other).unwrap();
        assert!(!d.damaged && read(&other).unwrap().2.is_empty());
        // A file that only needed putting right (no loss) saves over itself as before.
        let (mut ok, _) = crate::doc::Doc::open(&other).unwrap();
        ok.save(&other).unwrap();
    }

    /// 0.11.26: two windows on one file: the second save over it is refused, Save As is not.
    #[test]
    fn a_file_changed_on_disk_is_not_saved_over() {
        let path = tmp("twice");
        crate::doc::Doc::new(crate::examples::get("pump").unwrap()).save(&path).unwrap();
        let (mut a, _) = crate::doc::Doc::open(&path).unwrap();
        let (mut b, _) = crate::doc::Doc::open(&path).unwrap();
        b.p.name = "Saved by the other window".into();
        // Make sure the modified time moves even on a coarse clock.
        std::thread::sleep(std::time::Duration::from_millis(20));
        b.save(&path).unwrap();
        a.p.name = "Mine".into();
        let e = a.save(&path).unwrap_err();
        assert!(e.contains("changed on disk"), "{e}");
        assert_eq!(read(&path).unwrap().0.name, "Saved by the other window");
        a.save_as(&path).unwrap();
        assert_eq!(read(&path).unwrap().0.name, "Mine");
        // Saved here, it saves again without a fuss.
        a.save(&path).unwrap();
    }

    /// 0.11.26: a recovery copy keeps the history and the file it came from, one copy per
    /// project; a copy left by an earlier version is still found.
    #[test]
    fn recovery_copies_keep_their_history() {
        let dir = tmp("rec").with_file_name("recovery");
        let _ = std::fs::remove_dir_all(&dir);
        let path = tmp("rec");
        let mut d = crate::doc::Doc::new(crate::examples::get("pump").unwrap());
        d.save(&path).unwrap();
        let pump = d.p.objects.iter().find(|o| o.tag == "P-101A").unwrap().id;
        d.apply(crate::doc::Op::SetData { ids: vec![pump], key: "service".into(), val: Some(Val::Text("Recovered".into())) }).unwrap();
        let key = d.write_recovery(&dir, "now").unwrap();
        let other = crate::doc::Doc::new(crate::examples::get("compressor").unwrap());
        let k2 = other.write_recovery(&dir, "now").unwrap();
        assert_ne!(key, k2, "one copy per project");
        assert_eq!(crate::doc::recoveries(&dir).len(), 2);
        let (r, _) = crate::doc::Doc::recover(&dir, &key).unwrap();
        assert_eq!(r.history, d.history, "the history comes back with the work");
        assert!(r.history.iter().any(|h| h.new == "Recovered"));
        assert_eq!((r.path.clone(), r.stamp, r.dirty), (d.path.clone(), d.stamp, true));
        crate::doc::clear_recovery(&dir, &key);
        assert_eq!(crate::doc::recoveries(&dir).len(), 1);
        // An earlier version's copy: a JSON project and what it was.
        std::fs::write(dir.join("recovery.dschema"), model::to_json(&d.p)).unwrap();
        std::fs::write(dir.join("recovery.json"), r#"{"name":"Old","path":null,"saved":"then"}"#).unwrap();
        let old = crate::doc::recoveries(&dir).into_iter().find(|r| r.key == "recovery").unwrap();
        assert_eq!(old.name, "Old");
        assert!(crate::doc::Doc::recover(&dir, "recovery").is_ok());
    }

    /// 0.11.26: an issued revision is never replaced, and a deleted sheet keeps its issued
    /// revisions in the bin, through a save, and when it is put back.
    #[test]
    fn issued_revisions_are_kept() {
        use crate::doc::Op;
        let mut p = crate::examples::get("pump").unwrap();
        p.sheets.push(Sheet { id: 9000, number: "PID-002".into(), ..Sheet::default() });
        let mut d = crate::doc::Doc::new(p);
        let s = d.p.sheets[0].id;
        let rev = |r: &str| model::Rev { rev: r.into(), date: "1-Jan-27".into(), desc: "Issued".into(), ..model::Rev::default() };
        d.apply(Op::IssueRevision { sheet: s, rev: rev("A") }).unwrap();
        let e = d.apply(Op::IssueRevision { sheet: s, rev: rev("A") }).unwrap_err();
        assert!(e.contains("already issued"), "{e}");
        d.apply(Op::IssueRevision { sheet: s, rev: rev("B") }).unwrap();
        d.apply(Op::DeleteSheet { id: s }).unwrap();
        let path = tmp("revs");
        d.save(&path).unwrap();
        let (mut e, w) = crate::doc::Doc::open(&path).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert!(e.p.bin[0].sheet.snaps.iter().all(|x| x.body.is_some()) && e.p.bin[0].sheet.snaps.len() == 2);
        e.apply(Op::RestoreSheet { at: 0 }).unwrap();
        let back = e.p.sheets.iter().find(|x| x.id == s).unwrap();
        assert_eq!(back.snaps.iter().filter(|x| x.body.is_some()).map(|x| x.rev.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    }

    /// 0.11.26: a project sized by an earlier version is told its gas valves need sizing again.
    #[test]
    fn old_gas_valve_sizes_are_pointed_out() {
        let mut p = crate::examples::get("pump").unwrap();
        let o = p.objects[0].id;
        p.obj_mut(o).unwrap().data.insert("cv_required".into(), Val::Text("11.7".into()));
        let path = tmp("cv");
        crate::doc::Doc::new(p).save(&path).unwrap();
        assert!(read(&path).unwrap().2.is_empty(), "sized by this version: nothing to say");
        let c = Connection::open(&path).unwrap();
        c.execute("UPDATE meta SET value = 'Datum Schema 0.11.25' WHERE key = 'app'", []).unwrap();
        drop(c);
        let w = read(&path).unwrap().2;
        assert!(w.iter().any(|m| m.contains("size the gas valves again")) && !w.iter().any(|m| says_lost(m)), "{w:?}");
        assert_eq!(version("0.11.26"), (0, 11, 26));
    }
}
