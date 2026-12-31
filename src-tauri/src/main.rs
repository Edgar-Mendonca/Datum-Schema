//! Datum Schema desktop shell: owns the open project, files, options and recovery, and talks to
//! the window. All calculation is in `datum-core`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod py;
mod runtime;
mod update;

use datum_core::doc::{self, Doc, Op};
use datum_core::model::{self, Project};
use datum_core::{api, datasheets, dxf, examples, lists, units, view};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Options {
    /// Minutes between recovery saves; 0 turns them off.
    autosave: u32,
    beta: bool,
    /// auto, light or dark.
    theme: String,
    open_last: bool,
    /// Display units for new projects: SI or US.
    units: String,
    /// Show the grid on the sheet.
    grid: bool,
    paper: String,
    company: String,
    /// The name written in the history of changes (empty: the computer's user name).
    user: String,
    /// Project settings (line number format, checks switched off, hydraulic limits) for new projects.
    defaults: Option<model::Settings>,
}

impl Default for Options {
    fn default() -> Self {
        Self { autosave: 5, beta: false, theme: "auto".into(), open_last: false, units: "SI".into(), grid: true, paper: "sheet".into(), company: String::new(), user: String::new(), defaults: None }
    }
}

struct App {
    doc: Doc,
    opts: Options,
}

struct St(Mutex<App>);

/// The scan reader's Python worker (0.13.0), started when first asked.
struct ScanEngine(Mutex<py::Py>);

impl St {
    /// A command that panicked must not lock every later one out, so a poisoned lock is reused.
    fn lock(&self) -> std::sync::MutexGuard<'_, App> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
type R<T> = Result<T, String>;

/// Runs an action so that an internal error (a panic) becomes an error message instead of closing
/// the app. Edits work on a copy of the project, so the project is left as it was.
fn guard<T>(f: impl FnOnce() -> R<T>) -> R<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("Datum Schema met an internal error and stopped that action; your drawing is as it was. Details are in crash.log; please report it (Help › Report an Issue).".into()))
}

/// Runs reading or converting an old drawing on a thread of its own with room to spare (256 MB of
/// stack, reserved and used only as needed): a deeply nested PDF must not run out of stack, which
/// ends the app at once on Windows (a thread there has 1 to 2 MB). An internal error becomes a
/// message, as with `guard`.
fn deep<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    let h = std::thread::Builder::new().name("convert".into()).stack_size(256 << 20).spawn(move || guard(f)).map_err(|e| format!("Could not start converting: {e}"))?;
    h.join().unwrap_or_else(|_| Err("Datum Schema met an internal error and stopped that action; your drawing is as it was. Details are in crash.log; please report it (Help › Report an Issue).".into()))
}

/// A quick command for the window that must never end the app: an internal error gives nothing
/// (and is written to crash.log) instead.
fn quiet<T: Default>(f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_default()
}

/// What the window needs after every change: the project and the document's state.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Out {
    p: Project,
    path: Option<String>,
    dirty: bool,
    undo: bool,
    redo: bool,
    created: Vec<u32>,
    /// What a damaged file lost or changed when it was opened.
    warnings: Vec<String>,
}

fn out(a: &App) -> Out {
    Out { p: a.doc.p.clone(), path: a.doc.path.clone(), dirty: a.doc.dirty, undo: a.doc.can_undo(), redo: a.doc.can_redo(), created: vec![], warnings: vec![] }
}

fn dir(app: &AppHandle, data: bool) -> Option<PathBuf> {
    let d = if data { app.path().app_data_dir() } else { app.path().app_config_dir() }.ok()?;
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// Notes what a long action is doing (`Some`) until it ends (`None`). Should the app close in the
/// middle (a crash Windows does not let it report), the note is still there at the next start and
/// goes into crash.log, so an issue report says what it was doing.
fn doing(app: &AppHandle, what: Option<&str>) {
    if let Some(f) = dir(app, true).map(|d| d.join("doing.txt")) {
        match what {
            Some(w) => { let _ = std::fs::write(&f, format!("{} Datum Schema {}: {w}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), env!("CARGO_PKG_VERSION"))); }
            None => { let _ = std::fs::remove_file(&f); }
        }
    }
}

/// A new project gets the user's defaults: units, company and project settings.
fn fresh(a: &App, mut p: Project) -> Project {
    if p.items.is_empty() && (a.opts.units == "SI" || a.opts.units == "US") {
        p.units = a.opts.units.clone();
    }
    if p.title.company.is_empty() {
        p.title.company = a.opts.company.clone();
    }
    if let (Some(s), true) = (&a.opts.defaults, p.items.is_empty()) {
        p.settings = s.clone();
    }
    // The company datasheet layout and title block go with every new project, examples too.
    if let Some(s) = &a.opts.defaults {
        p.settings.ds_layout = s.ds_layout.clone();
        if s.title_block.on {
            p.settings.title_block = s.title_block.clone();
        }
    }
    p
}

// ---------------------------------------------------------------- the project

#[tauri::command]
fn state(st: State<St>) -> Out {
    out(&st.lock())
}

#[tauri::command]
fn apply(st: State<St>, op: Op) -> R<Out> {
    guard(|| {
        let mut a = st.lock();
        let created = a.doc.apply(op)?;
        let mut o = out(&a);
        o.created = created;
        Ok(o)
    })
}

/// Who is editing: the name in Options, else the computer's user name.
fn user_name(o: &Options) -> String {
    if !o.user.trim().is_empty() {
        return o.user.trim().to_string();
    }
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "unknown".into())
}

/// The recorded changes of one object (or, with id 0, of the whole project), newest first.
#[tauri::command]
fn changes(st: State<St>, id: u32) -> Vec<doc::Change> {
    let a = st.lock();
    let obj = a.doc.p.obj_id(id).unwrap_or(0);
    a.doc.history.iter().rev().filter(|c| id == 0 || c.obj == obj).take(500).cloned().collect()
}

/// What importing a workbook of datasheets would change (nothing changes until the window applies
/// the plan as one edit).
#[tauri::command]
async fn import_datasheets(app: AppHandle, st: State<'_, St>) -> R<Option<datum_core::import::Plan>> {
    let Some(path) = pick(&app, "Excel workbook", &["xlsx"]) else { return Ok(None) };
    let len = std::fs::metadata(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > doc::MAX_FILE {
        return Err(format!("{} is too large to read.", path.display()));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    guard(|| datum_core::import::plan(&st.lock().doc.p, &bytes)).map(Some)
}

/// What importing a simulator's stream results (Excel or CSV) would change: the plan, nothing written.
#[tauri::command]
async fn import_streams(app: AppHandle, st: State<'_, St>) -> R<Option<datum_core::import::Plan>> {
    let Some(path) = pick(&app, "Stream results (Excel or CSV)", &["xlsx", "csv", "txt"]) else { return Ok(None) };
    let len = std::fs::metadata(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > doc::MAX_FILE {
        return Err(format!("{} is too large to read.", path.display()));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    guard(|| datum_core::streamsin::plan(&st.lock().doc.p, &bytes)).map(Some)
}

/// What reading an edited list or report back from Excel would change: the plan, nothing written.
#[tauri::command]
async fn import_list(app: AppHandle, st: State<'_, St>) -> R<Option<datum_core::import::Plan>> {
    let Some(path) = pick(&app, "A list exported to Excel", &["xlsx"]) else { return Ok(None) };
    let len = std::fs::metadata(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > doc::MAX_FILE {
        return Err(format!("{} is too large to read.", path.display()));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    guard(|| datum_core::listin::plan(&st.lock().doc.p, &bytes)).map(Some)
}

/// What reading a client's own lists (instrument index, equipment list, line list, tie-in
/// schedule) would change: the workbook's path and the plan, nothing written. Called again with
/// the path and the mapping the window edited; `create` makes objects for rows with no object.
#[tauri::command]
async fn import_client_list(app: AppHandle, st: State<'_, St>, path: Option<String>, maps: Option<Vec<datum_core::clientlist::SheetMap>>, create: Option<bool>) -> R<Option<(String, datum_core::clientlist::Plan)>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Instrument, equipment, line or tie-in list (Excel)", &["xlsx"])) else { return Ok(None) };
    let len = std::fs::metadata(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > doc::MAX_FILE {
        return Err(format!("{} is too large to read.", path.display()));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    let plan = guard(|| datum_core::clientlist::plan(&st.lock().doc.p, &bytes, maps.as_deref().unwrap_or(&[]), create.unwrap_or(false)))?;
    Ok(Some((path.display().to_string(), plan)))
}

/// The P&ID against its other documents (0.12.2): the line list, instrument index or equipment
/// list workbooks chosen (or `paths` again) and, with `pfd`, the PFD. Nothing changes.
#[tauri::command]
async fn cross_review(app: AppHandle, st: State<'_, St>, paths: Option<Vec<String>>, pfd: bool) -> R<Option<(Vec<String>, datum_core::crossref::Review)>> {
    let paths: Vec<PathBuf> = match paths {
        Some(v) => v.into_iter().map(PathBuf::from).collect(),
        None => app.dialog().file().add_filter("Line list, instrument index or equipment list (Excel): one or several", &["xlsx"]).blocking_pick_files().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect(),
    };
    if paths.is_empty() && !pfd {
        return Ok(None);
    }
    let mut docs = vec![];
    for path in paths.iter().take(50) {
        let len = std::fs::metadata(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
        if len > doc::MAX_FILE {
            return Err(format!("{} is too large to read.", path.display()));
        }
        let name = path.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        docs.push((name, std::fs::read(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?));
    }
    let r = guard(|| datum_core::crossref::review(&st.lock().doc.p, &docs, pfd))?;
    Ok(Some((paths.iter().map(|p| p.display().to_string()).collect(), r)))
}

/// The review as a workbook, saved where chosen (0.12.2).
#[tauri::command]
async fn cross_review_save(app: AppHandle, st: State<'_, St>, paths: Vec<String>, pfd: bool) -> R<Option<String>> {
    let Some((_, r)) = cross_review(app.clone(), st.clone(), Some(paths), pfd).await? else { return Ok(None) };
    let name = st.lock().doc.p.name.clone();
    let Some(path) = app.dialog().file().add_filter("Excel workbook", &["xlsx"]).set_file_name(format!("{name} document review.xlsx")).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let bytes = guard(|| datum_core::crossref::xlsx(&st.lock().doc.p, &r))?;
    std::fs::write(&path, bytes).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

/// The fields a client list's columns can fill, for the mapping editor: (key, label, quantity).
#[tauri::command]
fn client_list_fields(st: State<St>, kind: String) -> Vec<(String, String, String)> {
    datum_core::clientlist::fields(&st.lock().doc.p, &kind)
}

/// The cause-and-effect matrix of the project's interlocks.
#[tauri::command]
fn cause_effect(st: State<St>) -> R<datum_core::cause::Matrix> {
    guard(|| Ok(datum_core::cause::matrix(&st.lock().doc.p)))
}

/// Every instrument loop with two or more members.
#[tauri::command]
fn loops(st: State<St>) -> R<Vec<datum_core::loops::LoopInfo>> {
    guard(|| Ok(datum_core::loops::all(&st.lock().doc.p)))
}

/// The loop diagram of a loop ("L-101", or an object's id).
#[tauri::command]
fn loop_diagram(st: State<St>, key: String) -> R<datum_core::loops::LoopView> {
    guard(|| datum_core::loops::diagram(&st.lock().doc.p, &key))
}

/// The sections and rows a datasheet layout can show, hide and order.
#[tauri::command]
fn layout_rows(st: State<St>) -> R<Vec<(String, Vec<String>)>> {
    guard(|| Ok(datasheets::layout_rows(&st.lock().doc.p)))
}

/// The datasheet of an instrument, control valve or relief device (by object or symbol id).
#[tauri::command]
fn datasheet(st: State<St>, id: u32) -> R<datasheets::Datasheet> {
    guard(|| datasheets::build(&st.lock().doc.p, id))
}

/// Every datasheet in the project, in tag order (for printing).
#[tauri::command]
fn datasheets_all(st: State<St>) -> R<Vec<datasheets::Datasheet>> {
    guard(|| Ok(datasheets::all(&st.lock().doc.p)))
}

#[tauri::command]
fn history(st: State<St>, redo: bool) -> Out {
    let mut a = st.lock();
    if redo {
        a.doc.redo();
    } else {
        a.doc.undo();
    }
    out(&a)
}

#[tauri::command]
fn derived(st: State<St>, sheet: u32) -> R<api::Derived> {
    guard(|| Ok(api::derived(&st.lock().doc.p, sheet)))
}

/// The four lists (line list, equipment, instruments, valves), as rows in display units.
#[tauri::command]
fn list(st: State<St>, kind: String) -> R<lists::List> {
    guard(|| lists::build(&st.lock().doc.p, &kind))
}

/// The starter set of arrangements (pump, vessel, exchanger, control valve station, compressor).
#[tauri::command]
fn arrangement_starter() -> Vec<datum_core::arrange::Arrangement> {
    datum_core::arrange::starter()
}

/// Tags to add to the register, read from pasted text, with what would happen to each.
#[tauri::command]
fn register_read(st: State<St>, text: String) -> R<Vec<datum_core::register::Row>> {
    guard(|| datum_core::register::read(&st.lock().doc.p, text.as_bytes()))
}

/// Tags to add to the register, read from an Excel or CSV file the user picks.
#[tauri::command]
async fn register_file(app: AppHandle, st: State<'_, St>) -> R<Option<Vec<datum_core::register::Row>>> {
    let Some(path) = pick(&app, "Tag list (Excel or CSV)", &["xlsx", "csv", "txt"]) else { return Ok(None) };
    let len = std::fs::metadata(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?.len();
    if len > doc::MAX_FILE {
        return Err(format!("{} is too large to read.", path.display()));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    guard(|| datum_core::register::read(&st.lock().doc.p, &bytes)).map(Some)
}

/// What the handover package will hold, and what is worth fixing first.
#[tauri::command]
fn handover_summary(st: State<St>) -> datum_core::handover::Summary {
    datum_core::handover::summary(&st.lock().doc.p)
}

/// The test packs read from the drawing, and the line numbers in none.
#[tauri::command]
fn test_packs(st: State<St>) -> datum_core::testpack::Overview {
    datum_core::testpack::overview(&st.lock().doc.p)
}

/// The isolation plan for the chosen symbols and lines.
#[tauri::command]
fn isolation(st: State<St>, ids: Vec<u32>) -> R<datum_core::isolation::Plan> {
    datum_core::isolation::plan(&st.lock().doc.p, &ids)
}

/// The fixes offered for a problem (its rule and the ids it is about).
#[tauri::command]
fn fixes(st: State<St>, rule: u8, ids: Vec<u32>) -> Vec<String> {
    datum_core::fixes::labels(&st.lock().doc.p, rule, &ids)
}

/// An equipment symbol's nozzles: (index, name, size, rating, service, added).
#[tauri::command]
fn nozzles(st: State<St>, item: u32) -> Vec<(usize, String, String, String, String, bool)> {
    datum_core::nozzles::list(&st.lock().doc.p, item)
}

/// The sheet manager: every sheet's status, revision, contents and problems, and the bin.
#[tauri::command]
fn sheet_manager(st: State<St>) -> datum_core::sheetman::Manager {
    datum_core::sheetman::manager(&st.lock().doc.p)
}

/// What a report can be made from: the lists and the classes with objects.
#[tauri::command]
fn report_sources(st: State<St>) -> Vec<(String, String)> {
    datum_core::reports::sources(&st.lock().doc.p)
}

/// A report's source with every column (the designer's choices), or the report as designed.
#[tauri::command]
fn report_preview(st: State<St>, report: datum_core::reports::Report) -> R<(lists::List, lists::List)> {
    let p = &st.lock().doc.p;
    guard(|| Ok((datum_core::reports::source(p, &report.source)?, datum_core::reports::run(p, &report)?)))
}

/// Every sheet's drawing, for printing.
#[tauri::command]
fn views(st: State<St>) -> R<Vec<view::SheetView>> {
    guard(|| Ok(view::all(&st.lock().doc.p)))
}

#[tauri::command]
fn examples_list() -> Vec<examples::Example> {
    examples::list()
}

/// A new project: a worked example by id, or a blank one.
#[tauri::command]
fn new_project(app: AppHandle, st: State<St>, example: Option<String>) -> R<Out> {
    let mut a = st.lock();
    let p = match example.as_deref() {
        Some(id) => examples::get(id).ok_or("That example does not exist.")?,
        None => Project::new(),
    };
    let p = fresh(&a, p);
    clear_recovery(&app, &a.doc.recovery_key());
    a.doc = Doc::new(p);
    a.doc.user = user_name(&a.opts);
    Ok(out(&a))
}

/// The symbol library, line types, the fields of every kind of thing, and the pipe sizes.
#[tauri::command]
fn library() -> api::Library {
    api::library()
}

/// How every quantity is shown in SI and US units (from the engine's unit table).
#[tauri::command]
fn unit_table() -> (Vec<units::Shown>, Vec<units::Shown>) {
    (units::shown(false), units::shown(true))
}

// ---------------------------------------------------------------- files

fn pick(app: &AppHandle, name: &str, exts: &[&str]) -> Option<PathBuf> {
    app.dialog().file().add_filter(name, exts).blocking_pick_file().and_then(|f| f.into_path().ok())
}

#[tauri::command]
async fn open(app: AppHandle, st: State<'_, St>, path: Option<String>) -> R<Option<Out>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Datum Schema project", &["dschema"])) else { return Ok(None) };
    let (d, warnings) = guard(|| Doc::open(&path))?;
    remember(&app, &path);
    let mut a = st.lock();
    clear_recovery(&app, &a.doc.recovery_key());
    a.doc = d;
    a.doc.user = user_name(&a.opts);
    let mut o = out(&a);
    o.warnings = warnings;
    Ok(Some(o))
}

// ---------------------------------------------------------------- symbol libraries

use datum_core::symlib::{self, LibView, Library};

/// The folder of the user's symbol libraries.
fn lib_dir(app: &AppHandle) -> R<PathBuf> {
    dir(app, true).map(|d| d.join("libraries")).ok_or_else(|| "The folder for symbol libraries could not be made.".to_string())
}

/// Every symbol library on this computer (read and made drawable).
#[tauri::command]
fn libraries(app: AppHandle) -> R<Vec<LibView>> {
    let d = lib_dir(&app)?;
    guard(|| Ok(symlib::load_dir(&d)))
}

/// The built-in sets of drawings (a second set beside Datum Schema's own).
#[tauri::command]
fn builtin_sets() -> Vec<LibView> {
    symlib::builtin_views()
}

/// Reads a client's legend sheet (DXF, DWG or PDF) into a library to review; nothing is saved yet.
#[tauri::command]
async fn legend_scan(app: AppHandle, path: Option<String>) -> R<Option<LibView>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Legend sheet (DXF, DWG or PDF)", &["dxf", "dwg", "pdf"])) else { return Ok(None) };
    let text = datum_core::dxfin::source_checked(&std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?)?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Library").to_string();
    let scan = guard(|| symlib::scan_legend(&text, &name))?;
    let mut lib = scan.library;
    lib.source = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Some(symlib::view("", lib, scan.warnings)))
}

/// The old drawing waiting to be converted (its file name and text), between the scan and the
/// conversion.
static PENDING: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);
/// Several drawings read to convert together (0.11.24): (name, text).
static PENDING_MANY: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Reads an old P&ID (DXF or PDF) for the review: its blocks and shapes with the symbols suggested.
#[tauri::command]
async fn convert_scan(app: AppHandle, path: Option<String>) -> R<Option<(String, datum_core::convert::Scan)>> {
    PENDING_MANY.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let paths: Vec<PathBuf> = match path {
        Some(p) => vec![PathBuf::from(p)],
        None => app.dialog().file().add_filter("Old P&IDs (DXF, DWG, or PDFs drawn by a CAD program): choose one or several", &["dxf", "dwg", "pdf"]).blocking_pick_files().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect(),
    };
    if paths.is_empty() {
        return Ok(None);
    }
    // Several: read them all, review their blocks together, convert them as one set.
    if paths.len() > 1 {
        let n = paths.len();
        doing(&app, Some(&format!("reading {n} drawings to convert")));
        let job = tauri::async_runtime::spawn_blocking(move || {
            deep(move || {
                let mut files = vec![];
                for path in &paths {
                    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let bytes = std::fs::read(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
                    files.push((name.clone(), datum_core::dxfin::source_checked(&bytes).map_err(|e| format!("{name}: {e}"))?));
                }
                let scan = datum_core::convert::scan_many(&files)?;
                Ok((files, scan))
            })
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        doing(&app, None);
        let (files, scan) = job?;
        *PENDING_MANY.lock().unwrap_or_else(|e| e.into_inner()) = files;
        return Ok(Some((format!("{n} drawings"), scan)));
    }
    let path = paths.into_iter().next().unwrap_or_default();
    let text = datum_core::dxfin::source_checked(&std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?)?;
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    doing(&app, Some(&format!("reading {name} ({} KB) to convert", text.len() / 1024)));
    let scan_r = tauri::async_runtime::spawn_blocking(move || deep(move || datum_core::convert::scan(&text).map(|s| (text, s)))).await.map_err(|e| e.to_string()).and_then(|r| r);
    doing(&app, None);
    let (text, scan) = scan_r?;
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some((name.clone(), text));
    Ok(Some((name, scan)))
}

/// Converts the drawing just scanned into new sheets (a PDF: the pages chosen, one sheet each),
/// with the blocks mapped as chosen. It runs off the window's thread and tells the window how far
/// it is ("convert-progress": pages done, pages); Cancel (convert_cancel) stops it between pages,
/// with nothing converted. The drawing is converted once, as one undoable step.
#[tauri::command]
async fn convert_apply(app: AppHandle, st: State<'_, St>, map: std::collections::BTreeMap<String, String>, pages: Option<Vec<usize>>, look: Option<datum_core::convert::Look>, decisions: Option<datum_core::convert::Decisions>, base: Option<u32>) -> R<(Out, datum_core::convert::Report)> {
    use tauri::Emitter;
    let look = look.unwrap_or_default();
    let many: Vec<(String, String)> = PENDING_MANY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (name, text) = if many.is_empty() { PENDING.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("Read a drawing first.")? } else { (format!("{} drawings", many.len()), String::new()) };
    datum_core::convert::CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    let tell = app.clone();
    datum_core::convert::on_progress(Some(Box::new(move |done, of| { let _ = tell.emit("convert-progress", (done, of)); })));
    let reviewed = base;
    // Worked out on a copy, off the lock: the window can still draw and ask while it runs.
    let base = st.lock().doc.p.clone();
    doing(&app, Some(&format!("converting {name}, pages {}, as {look:?}", pages.as_ref().map(|v| v.iter().map(|n| (n + 1).to_string()).collect::<Vec<_>>().join(",")).unwrap_or_else(|| "all".into()))));
    let job = tauri::async_runtime::spawn_blocking(move || {
        deep(move || {
            let op = if many.is_empty() { Op::ConvertDxf { text, name, map, pages, look } } else { Op::ConvertMany { files: many, map, look } };
            // Reviewed before it goes in (0.12.1): made with the engineer's decisions.
            let op = match decisions { Some(decisions) => Op::ConvertReviewed { convert: Box::new(op), decisions, base: reviewed.unwrap_or(0) }, None => op };
            let (q, created) = datum_core::doc::Doc::run(&base, op)?;
            Ok((base, q, created, datum_core::convert::last_report().unwrap_or_default()))
        })
    })
    .await;
    datum_core::convert::on_progress(None);
    let (base, q, created, rep) = job.map_err(|e| e.to_string()).and_then(|r| r).inspect_err(|_| doing(&app, None))?;
    let mut a = st.lock();
    let done = a.doc.commit(&base, q);
    doing(&app, None);
    done?;
    let mut o = out(&a);
    o.created = created;
    Ok((o, rep))
}

/// What a conversion would place, worked out on a copy for review (0.12.1); nothing changes.
#[tauri::command]
async fn convert_propose(app: AppHandle, st: State<'_, St>, map: std::collections::BTreeMap<String, String>, pages: Option<Vec<usize>>, look: Option<datum_core::convert::Look>) -> R<datum_core::convert::Proposal> {
    use tauri::Emitter;
    let look = look.unwrap_or_default();
    let many: Vec<(String, String)> = PENDING_MANY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (name, text) = if many.is_empty() { PENDING.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("Read a drawing first.")? } else { (format!("{} drawings", many.len()), String::new()) };
    datum_core::convert::CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    let tell = app.clone();
    datum_core::convert::on_progress(Some(Box::new(move |done, of| { let _ = tell.emit("convert-progress", (done, of)); })));
    let base = st.lock().doc.p.clone();
    doing(&app, Some(&format!("reading {name} for review")));
    let job = tauri::async_runtime::spawn_blocking(move || {
        deep(move || {
            let op = if many.is_empty() { Op::ConvertDxf { text, name, map, pages, look } } else { Op::ConvertMany { files: many, map, look } };
            datum_core::convert::propose(&base, op)
        })
    })
    .await;
    datum_core::convert::on_progress(None);
    doing(&app, None);
    job.map_err(|e| e.to_string()).and_then(|r| r)
}

/// The scan reader (0.13.0): started (and, the first time, unpacked) if it is not running, then
/// its versions; or why it cannot run.
#[tauri::command]
async fn scan_engine(app: AppHandle) -> R<serde_json::Value> {
    let a2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let s = a2.state::<ScanEngine>();
        let mut py = s.0.lock().unwrap_or_else(|e| e.into_inner());
        py.ask(&a2, &serde_json::json!({ "cmd": "ping" })).map(|mut v| {
            v["runtime"] = serde_json::json!(runtime::number());
            v
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Reads the words of the scan behind a sheet with the scan reader and keeps them with it
/// (Op::ScanText, one undo step): Tags to Place then lists the tags the project lacks.
#[tauri::command]
async fn scan_read(app: AppHandle, st: State<'_, St>, sheet: u32) -> R<(Out, usize)> {
    let url = datum_core::scan::scan_of(&st.lock().doc.p, sheet)?.image_url().unwrap_or_default().to_string();
    doing(&app, Some("reading the scan"));
    let a2 = app.clone();
    let got = tauri::async_runtime::spawn_blocking(move || {
        let s = a2.state::<ScanEngine>();
        let mut py = s.0.lock().unwrap_or_else(|e| e.into_inner());
        py.ask(&a2, &serde_json::json!({ "cmd": "read", "image": url, "shapes": false }))
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    doing(&app, None);
    let read: datum_core::scan::Read = serde_json::from_value(got?).map_err(|e| format!("The scan reader's answer could not be read: {e}"))?;
    let read = read.checked()?;
    let n = read.words.len();
    guard(|| {
        let mut a = st.lock();
        a.doc.apply(Op::ScanText { sheet, read })?;
        Ok((out(&a), n))
    })
}

/// The last scan read for review (0.13.1): its sheet and what the reader found.
static PENDING_SCAN: Mutex<Option<(u32, datum_core::scan::Read)>> = Mutex::new(None);

/// Reads the scan behind a sheet (words, strokes, circles) and proposes what it holds, for review;
/// nothing changes until `scan_apply`.
#[tauri::command]
async fn scan_propose(app: AppHandle, st: State<'_, St>, sheet: u32) -> R<datum_core::scan::Proposal> {
    let url = datum_core::scan::scan_of(&st.lock().doc.p, sheet)?.image_url().unwrap_or_default().to_string();
    doing(&app, Some("reading the scan"));
    let a2 = app.clone();
    let got = tauri::async_runtime::spawn_blocking(move || {
        let s = a2.state::<ScanEngine>();
        let mut py = s.0.lock().unwrap_or_else(|e| e.into_inner());
        py.ask(&a2, &serde_json::json!({ "cmd": "read", "image": url, "shapes": true }))
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    doing(&app, None);
    let read: datum_core::scan::Read = serde_json::from_value(got?).map_err(|e| format!("The scan reader's answer could not be read: {e}"))?;
    let read = read.checked()?;
    let prop = guard(|| datum_core::scan::propose(&st.lock().doc.p, sheet, &read))?;
    *PENDING_SCAN.lock().unwrap_or_else(|e| e.into_inner()) = Some((sheet, read));
    Ok(prop)
}

/// Adds what the review kept from the scan last read (Op::ScanApply, one undo step).
#[tauri::command]
fn scan_apply(st: State<St>, sheet: u32, decisions: datum_core::convert::Decisions, base: u32) -> R<Out> {
    let read = PENDING_SCAN.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|x| x.0 == sheet).map(|x| x.1).ok_or("Read the scan first.")?;
    guard(|| {
        let mut a = st.lock();
        let created = a.doc.apply(Op::ScanApply { sheet, read, decisions, base })?;
        let mut o = out(&a);
        o.created = created;
        Ok(o)
    })
}

/// Stops a conversion between pages; nothing is converted.
#[tauri::command]
fn convert_cancel() {
    datum_core::convert::CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Puts an old drawing (DXF, PDF, or a scan as PNG or JPEG) behind a sheet.
#[tauri::command]
async fn underlay_import(app: AppHandle, st: State<'_, St>, sheet: u32) -> R<Option<Out>> {
    let Some(path) = pick(&app, "Old drawing (DXF, DWG, PDF, or a scan as PNG or JPEG)", &["dxf", "dwg", "pdf", "png", "jpg", "jpeg"]) else { return Ok(None) };
    let text = datum_core::dxfin::source_checked(&std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?)?;
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // Read off the lock, on a thread with room (a PDF page is drawn as a picture).
    let s0 = st.lock().doc.p.sheets.iter().find(|s| s.id == sheet).cloned().ok_or("That sheet no longer exists.")?;
    doing(&app, Some(&format!("putting {name} behind a sheet")));
    let r = tauri::async_runtime::spawn_blocking(move || deep(move || datum_core::dxfin::underlay(&text, &name, &s0))).await.map_err(|e| e.to_string()).and_then(|r| r);
    doing(&app, None);
    let (u, warnings) = r?;
    guard(|| {
        let mut a = st.lock();
        let mut s = a.doc.p.sheets.iter().find(|s| s.id == sheet).cloned().ok_or("That sheet no longer exists.")?;
        s.underlay = Some(u);
        a.doc.apply(Op::SetSheet { sheet: s })?;
        let mut o = out(&a);
        o.warnings = warnings;
        Ok(Some(o))
    })
}

/// Takes in the review comments of another copy of the project (a reviewer's).
#[tauri::command]
async fn comments_import(app: AppHandle, st: State<'_, St>) -> R<Option<(Out, datum_core::review::Merged)>> {
    let Some(path) = pick(&app, "Datum Schema project (a reviewer's copy)", &["dschema"]) else { return Ok(None) };
    let (theirs, _, _) = datum_core::file::read(&path)?;
    guard(|| {
        let mut a = st.lock();
        let m = datum_core::review::merge(&mut a.doc.p.clone(), theirs.comments.clone());
        a.doc.apply(Op::MergeComments { comments: theirs.comments })?;
        Ok(Some((out(&a), m)))
    })
}

/// A title block on its own, drawn for the editor (with the open sheet's values).
#[tauri::command]
fn title_preview(st: State<St>, block: model::TitleBlock, sheet: u32) -> R<datum_core::frame::Preview> {
    let a = st.lock();
    let p = &a.doc.p;
    let s = p.sheet(sheet).or(p.sheets.first()).ok_or("There is no sheet.")?;
    Ok(datum_core::frame::preview(p, s, &block))
}

/// The calculation sheets that fit an object.
#[tauri::command]
fn calc_sheets(st: State<St>, obj: u32) -> Vec<datum_core::calc::Sheet> {
    datum_core::calc::sheets_for(&st.lock().doc.p, obj)
}

/// Sizes a control valve, orifice plate or relief valve from its data and its lines.
#[tauri::command]
fn sizing(st: State<St>, item: u32) -> datum_core::sizing::Shown {
    datum_core::sizing::shown(&st.lock().doc.p, item)
}

/// What to look at after a change: overrides of line values, datasheets and sheets changed since issue.
#[tauri::command]
fn todo(st: State<St>) -> Vec<datum_core::propagate::Todo> {
    datum_core::propagate::todo(&st.lock().doc.p)
}

/// A typical carbon steel pipe class to start a spec from.
#[tauri::command]
fn spec_starter(name: String) -> datum_core::specs::PipeSpec {
    datum_core::specs::starter(&name)
}

/// Spec items read from a CSV table into the project's specs (the result is set by the window).
#[tauri::command]
fn specs_csv(specs: Vec<datum_core::specs::PipeSpec>, text: String) -> R<(Vec<datum_core::specs::PipeSpec>, Vec<String>)> {
    guard(|| datum_core::specs::import_csv(specs, &text))
}

/// The standard title block, to start a company template from.
#[tauri::command]
fn title_standard() -> model::TitleBlock {
    datum_core::frame::standard()
}

/// What has changed on a sheet since it was issued at a revision.
#[tauri::command]
fn sheet_compare(st: State<St>, sheet: u32, rev: String) -> R<datum_core::revs::Compare> {
    let a = st.lock();
    let s = a.doc.p.sheet(sheet).ok_or("That sheet no longer exists.")?;
    datum_core::revs::compare(&a.doc.p, s, &rev)
}

/// The tags in a sheet's old drawing that the project lacks.
#[tauri::command]
fn tags_to_place(st: State<St>, sheet: u32) -> Vec<datum_core::convert::Place> {
    datum_core::convert::to_place(&st.lock().doc.p, sheet)
}

/// The old drawing behind a sheet, as SVG in its own millimetres.
#[tauri::command]
fn underlay_svg(st: State<St>, sheet: u32) -> String {
    quiet(|| {
        let a = st.lock();
        a.doc.p.sheets.iter().find(|s| s.id == sheet).and_then(|s| s.underlay.as_ref()).map(|u| u.svg()).unwrap_or_default()
    })
}

/// A sheet's drawing layer for the window: its SVG, the boxes to pick by, its layers (0.11.14).
#[tauri::command]
fn sheet_drawing(st: State<St>, sheet: u32) -> datum_core::drawing::View {
    quiet(|| {
        let a = st.lock();
        a.doc.p.sheets.iter().find(|s| s.id == sheet).map(|s| datum_core::drawing::view(&s.drawing.0)).unwrap_or_default()
    })
}

/// Drawing objects by id (for the Inspector and text editing).
#[tauri::command]
fn drawing_shapes(st: State<St>, sheet: u32, ids: Vec<u32>) -> Vec<datum_core::drawing::Shape> {
    quiet(|| {
        let a = st.lock();
        let set: std::collections::HashSet<u32> = ids.into_iter().take(10_000).collect();
        a.doc.p.sheets.iter().find(|s| s.id == sheet).map(|s| s.drawing.0.shapes.iter().filter(|x| set.contains(&x.id)).cloned().collect()).unwrap_or_default()
    })
}

/// The drawing object under the pointer (within `tol` mm), if one can be picked.
#[tauri::command]
fn pick_shape(st: State<St>, sheet: u32, x: f64, y: f64, tol: f64) -> Option<u32> {
    quiet(|| {
        let a = st.lock();
        a.doc.p.sheets.iter().find(|s| s.id == sheet).and_then(|s| datum_core::drawing::pick(&s.drawing.0, [x, y], tol.clamp(0.1, 20.0)))
    })
}

/// The point the pointer snaps to on a sheet's drawing objects while drafting (0.11.16).
#[tauri::command]
fn draft_snap(st: State<St>, sheet: u32, x: f64, y: f64, tol: f64, from: Option<[f64; 2]>, snaps: Option<datum_core::drafting::Snaps>) -> Option<datum_core::drafting::Snap> {
    quiet(|| {
        let a = st.lock();
        a.doc.p.sheets.iter().find(|s| s.id == sheet).and_then(|s| datum_core::drafting::snap(&s.drawing.0, [x, y], tol, from, &snaps.unwrap_or_default()))
    })
}

/// What is being drawn, as SVG, while drafting.
#[tauri::command]
fn draft_preview(sketch: datum_core::drafting::Sketch) -> String {
    quiet(|| datum_core::drafting::preview(&sketch))
}

/// What is left to convert of a sheet's old drawing, as SVG in its own millimetres (0.11.12).
#[tauri::command]
fn underlay_rest(st: State<St>, sheet: u32) -> String {
    quiet(|| {
        let a = st.lock();
        a.doc.p.sheets.iter().find(|s| s.id == sheet).and_then(|s| s.underlay.as_ref()).map(datum_core::cleanup::rest_svg).unwrap_or_default()
    })
}

#[tauri::command]
fn library_save(app: AppHandle, lib: Library, old: Option<String>) -> R<LibView> {
    let d = lib_dir(&app)?;
    guard(|| symlib::save(&d, lib, old.as_deref()))
}

/// A library checked as it would be saved (its id, keys and symbols), and its pictures, to keep
/// in a project.
#[tauri::command]
fn library_validate(lib: Library) -> LibView {
    let (lib, w) = symlib::validate(lib);
    symlib::view("", lib, w)
}

/// The code lists kept on this computer, with their files.
#[tauri::command]
fn codes_saved(app: AppHandle) -> R<Vec<(String, datum_core::abbrev::CodeList)>> {
    Ok(datum_core::abbrev::load_dir(&lib_dir(&app)?))
}

/// Saves a code list on this computer for every project; returns its file.
#[tauri::command]
fn codes_save(app: AppHandle, list: datum_core::abbrev::CodeList) -> R<String> {
    let d = lib_dir(&app)?;
    guard(|| datum_core::abbrev::save(&d, list))
}

/// Deletes a code list from this computer.
#[tauri::command]
fn codes_delete(app: AppHandle, file: String) -> R<()> {
    if file.contains(['/', '\\']) || !file.ends_with(".dschemacodes") {
        return Err("That is not a code list.".into());
    }
    let _ = std::fs::remove_file(lib_dir(&app)?.join(file));
    Ok(())
}

/// Reads codes from a legend sheet's tables (DXF, DWG, PDF) or a workbook (Excel, CSV), to review.
#[tauri::command]
async fn codes_read(app: AppHandle, path: Option<String>) -> R<Option<(datum_core::abbrev::CodeList, Vec<String>)>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Abbreviations and codes (a legend sheet as DXF, DWG or PDF, or Excel or CSV)", &["dxf", "dwg", "pdf", "xlsx", "csv"])) else { return Ok(None) };
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Codes").to_string();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let (mut list, warnings) = guard(|| if ext == "xlsx" || ext == "csv" { datum_core::abbrev::read_table(&bytes, &name).map(|l| (l, vec![])) } else { datum_core::abbrev::read_drawing(&datum_core::dxfin::source_checked(&bytes)?, &name) })?;
    list.source = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Some((list, warnings)))
}

/// A symbol's drawing (the symbol language), to start a new symbol from a copy of it.
#[tauri::command]
fn symbol_draw(key: String) -> R<String> {
    datum_core::symbols::get(&key).map(|s| s.draw.to_string()).ok_or_else(|| "There is no such symbol.".into())
}

/// A symbol's drawing as SVG, for the symbol editor's picture.
#[tauri::command]
fn symbol_svg(draw: String) -> String {
    datum_core::symbols::svg(&datum_core::symbols::parse(&datum_core::clip(&draw, 200_000)))
}

#[tauri::command]
fn library_delete(app: AppHandle, file: String) -> R<()> {
    if file.contains(['/', '\\']) || !file.ends_with(".dschemalib") {
        return Err("That is not a library file.".into());
    }
    std::fs::remove_file(lib_dir(&app)?.join(file)).map_err(|e| format!("Could not delete the library: {e}"))
}

/// Saves a copy of a library file elsewhere (to send to a colleague).
#[tauri::command]
async fn library_export(app: AppHandle, file: String) -> R<Option<String>> {
    if file.contains(['/', '\\']) {
        return Err("That is not a library file.".into());
    }
    let src = lib_dir(&app)?.join(&file);
    let Some(to) = app.dialog().file().add_filter("Datum Schema symbol library", &["dschemalib"]).set_file_name(&file).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    std::fs::copy(&src, &to).map_err(|e| format!("Could not save {}: {e}", to.display()))?;
    Ok(Some(to.display().to_string()))
}

/// Adds a library file someone sent to this computer's libraries.
#[tauri::command]
async fn library_import(app: AppHandle) -> R<Option<LibView>> {
    let Some(path) = pick(&app, "Datum Schema symbol library", &["dschemalib"]) else { return Ok(None) };
    let lib = guard(|| symlib::read_file(&path))?;
    let d = lib_dir(&app)?;
    guard(|| symlib::save(&d, lib, None)).map(Some)
}

/// A library symbol made to stand for another of our symbols, its ports suggested afresh.
#[tauri::command]
fn symbol_like(sym: symlib::CustomSym, like: String) -> symlib::CustomSym {
    symlib::restyle(sym, &like)
}

/// Where a connection point clicked on a symbol goes: onto its drawing, leaving the nearer side.
#[tauri::command]
fn port_at(draw: String, w: f64, h: f64, x: f64, y: f64) -> symlib::CPort {
    symlib::port_at(&draw, w, h, x, y)
}

/// Opens a DEXPI P&ID exchange file as a new, unsaved project (Save keeps it as a .dschema).
#[tauri::command]
async fn import_dexpi(app: AppHandle, st: State<'_, St>, path: Option<String>) -> R<Option<Out>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "DEXPI P&ID exchange file", &["xml"])) else { return Ok(None) };
    let text = doc::read_limited(&path)?;
    let (mut p, warnings) = guard(|| datum_core::dexpi::read_any(&text))?;
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        p.name = datum_core::clip(stem, 200);
    }
    let mut a = st.lock();
    let p = fresh(&a, p);
    clear_recovery(&app, &a.doc.recovery_key());
    a.doc = Doc::new(p);
    a.doc.user = user_name(&a.opts);
    a.doc.dirty = true;
    let mut o = out(&a);
    o.warnings = warnings;
    Ok(Some(o))
}

#[tauri::command]
async fn save(app: AppHandle, st: State<'_, St>, as_new: bool) -> R<Option<Out>> {
    let (known, name) = {
        let a = st.lock();
        (a.doc.path.clone().filter(|_| !as_new), a.doc.p.name.clone())
    };
    let known_was_none = known.is_none();
    let path = match known {
        Some(p) => PathBuf::from(p),
        None => match app.dialog().file().add_filter("Datum Schema project", &["dschema"]).set_file_name(format!("{name}.dschema")).blocking_save_file() {
            Some(f) => f.into_path().map_err(|e| e.to_string())?,
            None => return Ok(None),
        },
    };
    let mut a = st.lock();
    let before = a.doc.recovery_key();
    // A file chosen in the dialog was confirmed there; the project's own file is checked first.
    if as_new || known_was_none { a.doc.save_as(&path)? } else { a.doc.save(&path)? }
    remember(&app, &path);
    clear_recovery(&app, &before);
    clear_recovery(&app, &a.doc.recovery_key());
    Ok(Some(out(&a)))
}

/// What was sent to another app: where it was saved, and what was assumed.
#[derive(Serialize)]
struct SendOut {
    path: String,
    notes: Vec<String>,
}

/// Sends a line to Datum Pipe (`kind` "pipe", `what` a line's id) or a loop to Datum Sim ("sim",
/// a loop's key) as a file of that app.
#[tauri::command]
async fn send(app: AppHandle, st: State<'_, St>, kind: String, what: String) -> R<Option<SendOut>> {
    let s = guard(|| {
        let a = st.lock();
        match kind.as_str() {
            "pipe" => datum_core::links::to_pipe(&a.doc.p, what.parse().map_err(|_| "Choose a process line.".to_string())?),
            "calc" => {
                let (o, pack) = what.split_once(':').ok_or("Choose a calculation.")?;
                datum_core::calc::to_calc(&a.doc.p, o.parse().map_err(|_| "Choose an object.".to_string())?, pack)
            }
            "sim" => datum_core::links::to_sim(&a.doc.p, &what),
            k => Err(format!("Unknown app {k}.")),
        }
    })?;
    let (label, ext) = match kind.as_str() { "pipe" => ("Datum Pipe model", "dpipe"), "calc" => ("Datum Calc sheet", "dcalc"), _ => ("Datum Sim model", "dsim") };
    let Some(path) = app.dialog().file().add_filter(label, &[ext]).set_file_name(&s.file).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    doc::write_atomic(&path, s.text.as_bytes())?;
    Ok(Some(SendOut { path: path.display().to_string(), notes: s.notes }))
}

/// Saves a picture or a file the window made (SVG text, PNG data URL, CSV text).
#[tauri::command]
async fn save_file(app: AppHandle, name: String, data: String) -> R<Option<String>> {
    let ext = name.rsplit('.').next().unwrap_or("txt").to_string();
    let Some(path) = app.dialog().file().add_filter(ext.to_uppercase(), &[&ext]).set_file_name(&name).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let bytes = match data.strip_prefix("data:").and_then(|d| d.split_once(";base64,")) {
        Some((_, b64)) => datum_core::base64_decode(b64)?,
        None => data.into_bytes(),
    };
    doc::write_atomic(&path, &bytes)?;
    Ok(Some(path.display().to_string()))
}

/// Exports a list (CSV or Excel) or the drawing (DXF) chosen by `kind`.
#[tauri::command]
async fn export(app: AppHandle, st: State<'_, St>, kind: String, what: String, sheet: u32) -> R<Option<String>> {
    let name = st.lock().doc.p.name.clone();
    if (kind == "dexpi" || kind == "dexpi2") && st.lock().doc.p.sheet(sheet).is_some_and(|s| s.pfd) {
        return Err(datum_core::dexpi::NOT_PFD.into());
    }
    let (label, ext) = match kind.as_str() {
        "csv" => ("CSV", "csv"),
        "xlsx" | "datasheets" | "cause" => ("Excel workbook", "xlsx"),
        "dexpi" => ("DEXPI 1.3 P&ID exchange file", "xml"),
        "dexpi2" => ("DEXPI 2.0 P&ID exchange file", "xml"),
        "html" => ("Web page", "html"),
        "handover" => ("Handover package", "zip"),
        "controlsys" | "package" => ("Excel workbook", "xlsx"),
        "loopdxf" => ("DXF drawing", "dxf"),
        "dxf" => ("DXF drawing", "dxf"),
        k => return Err(format!("Unknown export type {k}.")),
    };
    let file = if kind == "dxf" { format!("{name}.dxf") } else if kind == "datasheets" { format!("{name} datasheets.xlsx") } else if kind == "cause" { format!("{name} cause and effect.xlsx") } else if kind == "loopdxf" { format!("{name} loop {what}.dxf") } else if kind == "dexpi" { format!("{name} DEXPI 1.3.xml") } else if kind == "dexpi2" { format!("{name} DEXPI 2.0.xml") } else if kind == "html" { format!("{name}.html") } else if kind == "handover" { format!("{name} handover.zip") } else if kind == "controlsys" { format!("{name} control system.xlsx") } else if kind == "package" { format!("{name} lists.xlsx") } else { format!("{name} {what}.{ext}") };
    let Some(path) = app.dialog().file().add_filter(label, &[ext]).set_file_name(file).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let bytes = guard(|| {
        let a = st.lock();
        let p = &a.doc.p;
        match kind.as_str() {
            "csv" => Ok(lists::csv(&lists::build(p, &what)?).into_bytes()),
            "xlsx" => lists::xlsx(p, &what),
            "datasheets" => datasheets::xlsx(p),
            "cause" => datum_core::cause::xlsx(p),
            "html" => Ok(datum_core::webpage::page(p, &what).into_bytes()),
            "handover" => datum_core::handover::zip(p, &what),
            "controlsys" => datum_core::controlsys::xlsx(p),
            "package" => datum_core::package::workbook(p),
            "loopdxf" => datum_core::loops::diagram(p, &what).map(|d| dxf::write_prims(&d.prims, d.w, d.h).into_bytes()),
            "dexpi" => {
                let s = p.sheet(sheet).or(p.sheets.first()).ok_or("There is no sheet.")?;
                Ok(datum_core::dexpi::write(p, s).into_bytes())
            }
            "dexpi2" => {
                let s = p.sheet(sheet).or(p.sheets.first()).ok_or("There is no sheet.")?;
                Ok(datum_core::dexpi2::write(p, s).into_bytes())
            }
            _ => {
                let s = p.sheet(sheet).or(p.sheets.first()).ok_or("There is no sheet.")?;
                Ok(dxf::write(p, s).into_bytes())
            }
        }
    })?;
    doc::write_atomic(&path, &bytes)?;
    Ok(Some(path.display().to_string()))
}


// ---------------------------------------------------------------- options, recovery, recent

fn options_file(app: &AppHandle) -> Option<PathBuf> {
    dir(app, false).map(|d| d.join("options.json"))
}

#[tauri::command]
fn options(st: State<St>) -> Options {
    st.lock().opts.clone()
}

#[tauri::command]
fn set_options(app: AppHandle, st: State<St>, opts: Options) -> Out {
    if let Some(f) = options_file(&app) {
        let _ = doc::write_atomic(&f, serde_json::to_string(&opts).unwrap_or_default().as_bytes());
    }
    let mut a = st.lock();
    a.opts = opts;
    a.doc.user = user_name(&a.opts);
    out(&a)
}

/// The folder of recovery copies (0.11.26: one copy per project, with its history). A copy left
/// by an earlier version (recovery.dschema and recovery.json beside the options) is moved in.
fn recovery_dir(app: &AppHandle) -> Option<PathBuf> {
    let d = dir(app, true)?;
    let r = d.join("recovery");
    std::fs::create_dir_all(&r).ok()?;
    for ext in ["dschema", "json"] {
        let old = d.join(format!("recovery.{ext}"));
        if old.exists() {
            let _ = std::fs::rename(&old, r.join(format!("recovery.{ext}")));
        }
    }
    Some(r)
}

/// Removes this project's recovery copy (saved, closed or discarded).
fn clear_recovery(app: &AppHandle, key: &str) {
    if let Some(d) = recovery_dir(app) {
        doc::clear_recovery(&d, key);
    }
}

#[tauri::command]
fn autosave(app: AppHandle, st: State<St>) -> R<()> {
    let a = st.lock();
    if !a.doc.dirty {
        return Ok(());
    }
    let d = recovery_dir(&app).ok_or("There is no folder for recovery copies.")?;
    a.doc.write_recovery(&d, &chrono::Local::now().format("%d-%b-%y %H:%M").to_string())?;
    Ok(())
}

#[tauri::command]
fn recovery(app: AppHandle) -> Option<doc::Recovery> {
    doc::recoveries(&recovery_dir(&app)?).into_iter().next()
}

#[tauri::command]
fn recover(app: AppHandle, st: State<St>, keep: bool) -> R<Option<Out>> {
    let d = recovery_dir(&app).ok_or("No recovered work was found.")?;
    let info = doc::recoveries(&d).into_iter().next().ok_or("No recovered work was found.")?;
    if !keep {
        doc::clear_recovery(&d, &info.key);
        return Ok(None);
    }
    let (doc, warnings) = guard(|| Doc::recover(&d, &info.key))?;
    let mut a = st.lock();
    a.doc = doc;
    a.doc.user = user_name(&a.opts);
    // The copy stays until the work is saved: the next autosave writes it again.
    let mut o = out(&a);
    o.warnings = warnings;
    Ok(Some(o))
}

fn recent_paths(app: &AppHandle) -> Vec<String> {
    options_file(app).map(|f| f.with_file_name("recent.json")).and_then(|f| doc::read_limited(&f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn remember(app: &AppHandle, path: &Path) {
    let p = path.display().to_string();
    let mut v = recent_paths(app);
    v.retain(|x| *x != p);
    v.insert(0, p);
    v.truncate(12);
    if let Some(f) = options_file(app).map(|f| f.with_file_name("recent.json")) {
        let _ = doc::write_atomic(&f, serde_json::to_string(&v).unwrap_or_default().as_bytes());
    }
}

#[derive(Serialize)]
struct Recent {
    path: String,
    name: String,
    modified: String,
}

#[tauri::command]
fn recent(app: AppHandle) -> Vec<Recent> {
    recent_paths(&app)
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?.modified().ok()?;
            let modified = chrono::DateTime::<chrono::Local>::from(m).format("%d-%b-%y %H:%M").to_string();
            let name = Path::new(&p).file_stem()?.to_string_lossy().into_owned();
            Some(Recent { path: p, name, modified })
        })
        .collect()
}

#[tauri::command]
fn startup_file(app: AppHandle, st: State<St>) -> Option<String> {
    let last = || if st.lock().opts.open_last { recent_paths(&app).into_iter().find(|p| Path::new(p).exists()) } else { None };
    std::env::args().skip(1).find(|a| a.to_lowercase().ends_with(".dschema")).or_else(last)
}

/// Opens one of the project's GitHub pages or the family site in the browser (only those).
#[tauri::command]
fn open_url(url: String) -> R<()> {
    let ok = ["https://github.com/Edgar-Mendonca/Datum-Schema", "https://edgar-mendonca.github.io/Datum"].iter().any(|p| url.starts_with(p)) && url.chars().all(|c| c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c));
    if !ok {
        return Err("Only the Datum GitHub pages can be opened.".into());
    }
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(&url).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
fn quit(app: AppHandle, st: State<St>) {
    let key = st.lock().doc.recovery_key();
    clear_recovery(&app, &key);
    app.exit(0);
}

#[tauri::command]
async fn check_update(st: State<'_, St>) -> R<update::Info> {
    let beta = st.lock().opts.beta;
    tauri::async_runtime::spawn_blocking(move || update::check(beta)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_update(app: AppHandle, url: String, sums: Option<String>) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || update::install(&app, &url, sums.as_deref())).await.map_err(|e| e.to_string())?
}

/// The DWG worker (0.11.21): this program started again with `--dwg-worker`, given the DWG on its
/// input, writing the DXF on its output. A DWG that makes the decoder fail hard ends that process,
/// never the app; one that takes too long is stopped.
fn dwg_in_worker(bytes: &[u8]) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("--dwg-worker").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("The DWG reader could not start ({e}): save the drawing as DXF from the CAD program and use the DXF."))?;
    let mut input = child.stdin.take().ok_or("The DWG reader could not start.")?;
    let owned = bytes.to_vec();
    let feed = std::thread::spawn(move || { let _ = input.write_all(&owned); });
    let mut out = child.stdout.take().ok_or("The DWG reader could not start.")?;
    let mut err = child.stderr.take().ok_or("The DWG reader could not start.")?;
    let reader = std::thread::spawn(move || { let mut v = vec![]; let _ = out.by_ref().take(datum_core::doc::MAX_FILE).read_to_end(&mut v); v });
    let errs = std::thread::spawn(move || { let mut v = String::new(); let _ = err.by_ref().take(4096).read_to_string(&mut v); v });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(st);
        }
        if start.elapsed() > std::time::Duration::from_secs(180) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let _ = feed.join();
    let dxf = reader.join().unwrap_or_default();
    let msg = errs.join().unwrap_or_default();
    match status {
        None => Err("That DWG took too long to read: save it as DXF from the CAD program and use the DXF.".into()),
        Some(st) if st.success() => Ok(String::from_utf8_lossy(&dxf).into_owned()),
        Some(_) if !msg.trim().is_empty() => Err(msg.trim().to_string()),
        Some(_) => Err("That DWG could not be read (the reader stopped): save it as DXF from the CAD program and use the DXF.".into()),
    }
}

/// Runs as the DWG worker when started so; returns whether it did.
fn dwg_worker_main() -> bool {
    if std::env::args().nth(1).as_deref() != Some("--dwg-worker") {
        return false;
    }
    use std::io::{Read, Write};
    let mut bytes = vec![];
    let _ = std::io::stdin().take(datum_core::dxfin::MAX_DWG as u64 + 1).read_to_end(&mut bytes);
    let run = std::thread::Builder::new().stack_size(256 << 20).spawn(move || datum_core::dxfin::dwg_to_dxf_here(&bytes)).ok().and_then(|h| h.join().ok());
    match run {
        Some(Ok(dxf)) => {
            let _ = std::io::stdout().write_all(dxf.as_bytes());
            std::process::exit(0);
        }
        Some(Err(e)) => {
            let _ = std::io::stderr().write_all(e.as_bytes());
            std::process::exit(2);
        }
        None => std::process::exit(3),
    }
}

fn main() {
    if dwg_worker_main() {
        return;
    }
    datum_core::dxfin::set_dwg_worker(dwg_in_worker);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Anything that ever panics is written to crash.log (version, place, message) for an issue report.
            if let Some(log) = dir(app.handle(), true).map(|d| d.join("crash.log")) {
                let default = std::panic::take_hook();
                let hook_log = log.clone();
                std::panic::set_hook(Box::new(move |info| {
                    let log = &hook_log;
                    use std::io::Write;
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
                        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
                        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
                        let _ = writeln!(f, "{} Datum Schema {} panicked at {at}: {what}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), env!("CARGO_PKG_VERSION"));
                    }
                    default(info);
                }));
                // Closed in the middle of a long action last time: say so in crash.log.
                if let Some(f) = dir(app.handle(), true).map(|d| d.join("doing.txt")) {
                    if let Ok(w) = std::fs::read_to_string(&f) {
                        use std::io::Write;
                        if let Ok(mut l) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
                            let _ = writeln!(l, "Datum Schema closed while {}", w.chars().take(400).collect::<String>());
                        }
                        let _ = std::fs::remove_file(&f);
                    }
                }
            }
            // The user's symbol libraries are drawable from the start (projects may use them).
            if let Ok(d) = lib_dir(app.handle()) {
                let _ = std::panic::catch_unwind(|| symlib::load_dir(&d));
            }
            let opts: Options = options_file(app.handle()).and_then(|f| doc::read_limited(&f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let mut a = App { doc: Doc::new(Project::new()), opts };
            a.doc.user = user_name(&a.opts);
            let p = fresh(&a, Project::new());
            let mut doc = Doc::new(p);
            doc.user = a.doc.user.clone();
            app.manage(St(Mutex::new(App { doc, ..a })));
            app.manage(ScanEngine(Mutex::new(py::Py::default())));
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                if w.state::<St>().lock().doc.dirty {
                    api.prevent_close();
                    let _ = w.emit("close-requested", ());
                } else {
                    let key = w.state::<St>().lock().doc.recovery_key();
                    clear_recovery(w.app_handle(), &key);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            state, apply, history, changes, datasheet, datasheets_all, import_datasheets, import_streams, import_list, import_client_list, client_list_fields, fixes, nozzles, sheet_manager, isolation, test_packs, handover_summary, convert_scan, convert_apply,
            convert_propose,
            scan_engine,
            scan_read,
            scan_propose,
            scan_apply,
            cross_review,
            cross_review_save, convert_cancel, report_sources, report_preview, arrangement_starter, register_read, register_file, loops, loop_diagram, layout_rows, cause_effect, import_dexpi, libraries, builtin_sets, legend_scan, library_save, codes_saved, codes_save, codes_delete, codes_read, library_validate, symbol_draw, symbol_svg, library_delete, library_export, library_import, port_at, symbol_like, underlay_import, underlay_svg, underlay_rest, sheet_drawing, pick_shape, drawing_shapes, draft_snap, draft_preview, tags_to_place, send, sheet_compare, title_preview, title_standard, spec_starter, specs_csv, todo, calc_sheets, sizing, comments_import, derived, list, views, examples_list, new_project, library, unit_table, open, save, save_file, export,
            options, set_options, autosave, recovery, recover, recent, startup_file, open_url, version, quit, check_update, install_update
        ])
        .run(tauri::generate_context!())
        .expect("Datum Schema failed to start");
}
