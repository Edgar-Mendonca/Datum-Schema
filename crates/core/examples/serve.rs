//! The test server for the UI tests: the window (ui/dist) and the engine behind one local HTTP
//! port, answering the same commands as the desktop shell (`src-tauri/src/main.rs`) with the same
//! engine calls, so the Playwright tests drive the real engine. Run:
//! `cargo run -p datum-core --example serve -- 8765` (then open http://127.0.0.1:8765/).
use datum_core::doc::{Doc, Op};
use datum_core::model::{self, Project};
use datum_core::{api, dxf, examples, lists, units, view};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

struct St {
    doc: Doc,
    opts: Value,
    exports: Vec<Value>,
    /// The last scan read for review (0.13.1).
    scan: Option<(u32, datum_core::scan::Read)>,
    /// The drawing scanned for conversion.
    pending: Option<String>,
    pending_name: String,
    /// The file the next "pick a file" stands for: pdf, png, or (none) the pump example's DXF.
    pick: Option<String>,
    /// Several drawings read to convert together.
    many: Vec<(String, String)>,
}

fn out(s: &St, created: Vec<u32>, warnings: Vec<String>) -> Value {
    json!({ "p": s.doc.p, "path": s.doc.path, "dirty": s.doc.dirty, "undo": s.doc.can_undo(), "redo": s.doc.can_redo(), "created": created, "warnings": warnings })
}

fn call(s: &mut St, cmd: &str, a: &Value) -> Result<Value, String> {
    let str_ = |k: &str| a[k].as_str().unwrap_or("").to_string();
    Ok(match cmd {
        "state" => out(s, vec![], vec![]),
        "apply" => {
            let op: Op = serde_json::from_value(a["op"].clone()).map_err(|e| format!("Bad operation: {e}"))?;
            let c = s.doc.apply(op)?;
            out(s, c, vec![])
        }
        "history" => {
            if a["redo"].as_bool().unwrap_or(false) { s.doc.redo() } else { s.doc.undo() }
            out(s, vec![], vec![])
        }
        "changes" => {
            let id = a["id"].as_u64().unwrap_or(0) as u32;
            let obj = s.doc.p.obj_id(id).unwrap_or(0);
            json!(s.doc.history.iter().rev().filter(|c| id == 0 || c.obj == obj).take(500).cloned().collect::<Vec<_>>())
        }
        "datasheet" => serde_json::to_value(datum_core::datasheets::build(&s.doc.p, a["id"].as_u64().unwrap_or(0) as u32)?).unwrap(),
        "datasheets_all" => serde_json::to_value(datum_core::datasheets::all(&s.doc.p)).unwrap(),
        "derived" => serde_json::to_value(api::derived(&s.doc.p, a["sheet"].as_u64().unwrap_or(0) as u32)).unwrap(),
        "sheet_manager" => serde_json::to_value(datum_core::sheetman::manager(&s.doc.p)).unwrap(),
        "nozzles" => serde_json::to_value(datum_core::nozzles::list(&s.doc.p, a["item"].as_u64().unwrap_or(0) as u32)).unwrap(),
        "convert_scan" => {
            // The test cannot pick a file: it converts the pump example's sheet, as DXF, or a
            // four-page PDF set when the test said so.
            // Several drawings at once (the test says "many"): the pump and compressor sheets.
            if s.pick.as_deref() == Some("many") {
                s.pick = None;
                let (pump, comp) = (examples::get("pump").ok_or("no example")?, examples::get("compressor").ok_or("no example")?);
                let files = vec![("PID-100.dxf".to_string(), datum_core::dxf::write(&pump, &pump.sheets[0])), ("PID-200.dxf".to_string(), datum_core::dxf::write(&comp, &comp.sheets[0]))];
                let scan = datum_core::convert::scan_many(&files)?;
                s.many = files;
                return Ok(json!(["2 drawings", scan]));
            }
            s.many.clear();
            let (name, text) = match s.pick.take().as_deref() {
                Some("pdf") => ("old-set.pdf".to_string(), datum_core::dxfin::source(&datum_core::pdfin::sample_pages(4))),
                // A file of one's own, to look at a drawing in the window: DATUM_PICK=path.
                _ if std::env::var("DATUM_PICK").is_ok() => {
                    let path = std::env::var("DATUM_PICK").unwrap_or_default();
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    (path.rsplit(['/', '\\']).next().unwrap_or("drawing.dxf").to_string(), datum_core::dxfin::source_checked(&bytes)?)
                }
                _ => {
                    let p = examples::get("pump").ok_or("no example")?;
                    ("PID-100.dxf".to_string(), datum_core::dxf::write(&p, &p.sheets[0]))
                }
            };
            let scan = datum_core::convert::scan(&text)?;
            s.pending = Some(text);
            s.pending_name = name.clone();
            json!([name, scan])
        }
        "convert_apply" | "convert_propose" => {
            let map: std::collections::BTreeMap<String, String> = serde_json::from_value(a["map"].clone()).map_err(|e| e.to_string())?;
            let pages: Option<Vec<usize>> = serde_json::from_value(a["pages"].clone()).unwrap_or(None);
            let look: datum_core::convert::Look = serde_json::from_value(a["look"].clone()).unwrap_or_default();
            datum_core::convert::CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
            let op = if !s.many.is_empty() {
                datum_core::doc::Op::ConvertMany { files: s.many.clone(), map, look }
            } else {
                datum_core::doc::Op::ConvertDxf { text: s.pending.clone().ok_or("Read a drawing first.")?, name: s.pending_name.clone(), map, pages, look }
            };
            // Reviewed before it goes in (0.12.1): first what it would place, then the decisions.
            if cmd == "convert_propose" {
                return Ok(serde_json::to_value(datum_core::convert::propose(&s.doc.p, op)?).unwrap());
            }
            let op = match a.get("decisions").filter(|d| !d.is_null()) {
                Some(d) => datum_core::doc::Op::ConvertReviewed { convert: Box::new(op), decisions: serde_json::from_value(d.clone()).map_err(|e| e.to_string())?, base: a["base"].as_u64().unwrap_or(0) as u32 },
                None => op,
            };
            let created = s.doc.apply(op)?;
            s.many.clear();
            let rep = datum_core::convert::last_report().unwrap_or_default();
            json!([out(s, created, vec![]), rep])
        }
        "convert_cancel" => {
            datum_core::convert::CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
            Value::Null
        }
        "handover_summary" => serde_json::to_value(datum_core::handover::summary(&s.doc.p)).unwrap(),
        "test_packs" => serde_json::to_value(datum_core::testpack::overview(&s.doc.p)).unwrap(),
        "isolation" => {
            let ids: Vec<u32> = a["ids"].as_array().map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
            serde_json::to_value(datum_core::isolation::plan(&s.doc.p, &ids)?).unwrap()
        }
        "fixes" => {
            let ids: Vec<u32> = a["ids"].as_array().map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
            serde_json::to_value(datum_core::fixes::labels(&s.doc.p, a["rule"].as_u64().unwrap_or(0) as u8, &ids)).unwrap()
        }
        "register_read" => serde_json::to_value(datum_core::register::read(&s.doc.p, str_("text").as_bytes())?).unwrap(),
        "register_file" => serde_json::to_value(datum_core::register::read(&s.doc.p, b"Tag,Class,Service\nP-901,,Spare pump\n")?).unwrap(),
        "arrangement_starter" => serde_json::to_value(datum_core::arrange::starter()).unwrap(),
        "report_sources" => serde_json::to_value(datum_core::reports::sources(&s.doc.p)).unwrap(),
        "report_preview" => {
            let r: datum_core::reports::Report = serde_json::from_value(a["report"].clone()).map_err(|e| e.to_string())?;
            serde_json::to_value((datum_core::reports::source(&s.doc.p, &r.source)?, datum_core::reports::run(&s.doc.p, &r)?)).unwrap()
        }
        "list" => serde_json::to_value(lists::build(&s.doc.p, &str_("kind"))?).unwrap(),
        "views" => serde_json::to_value(view::all(&s.doc.p)).unwrap(),
        "examples_list" => serde_json::to_value(examples::list()).unwrap(),
        "new_project" => {
            let p = match a["example"].as_str() { Some(id) => examples::get(id).ok_or("That example does not exist.")?, None => Project::new() };
            s.doc = Doc::new(p);
            out(s, vec![], vec![])
        }
        "library" => serde_json::to_value(api::library()).unwrap(),
        "unit_table" => json!([units::shown(false), units::shown(true)]),
        "options" => s.opts.clone(),
        "set_options" => {
            s.opts = a["opts"].clone();
            out(s, vec![], vec![])
        }
        "open" => {
            let path = str_("path");
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let (p, w) = model::from_json(&text)?;
            s.doc = Doc::new(p);
            s.doc.path = Some(path);
            out(s, vec![], w)
        }
        "save" => {
            let json = model::to_json(&s.doc.p);
            // The real project file (SQLite), written and read back.
            let path = std::env::temp_dir().join(format!("datum-schema-serve-{}.dschema", std::process::id()));
            let sqlite = s.doc.save(&path).and_then(|_| datum_core::file::read(&path)).map(|(p, h, _)| p == s.doc.p && h == s.doc.history).unwrap_or(false);
            s.exports.push(json!({ "kind": "dschema", "text": json, "sqlite": sqlite }));
            s.doc.dirty = false;
            s.doc.path = Some("test.dschema".into());
            out(s, vec![], vec![])
        }
        "save_file" => {
            s.exports.push(json!({ "kind": "file", "name": str_("name"), "text": str_("data") }));
            json!(str_("name"))
        }
        "export" => {
            let (kind, what) = (str_("kind"), str_("what"));
            let text = match kind.as_str() {
                "csv" => lists::csv(&lists::build(&s.doc.p, &what)?),
                "xlsx" => {
                    let bytes = lists::xlsx(&s.doc.p, &what)?;
                    std::fs::write(import_file().with_extension("list.xlsx"), &bytes).map_err(|e| e.to_string())?;
                    format!("{} bytes", bytes.len())
                }
                "cause" => format!("{} bytes", datum_core::cause::xlsx(&s.doc.p)?.len()),
                "html" => datum_core::webpage::page(&s.doc.p, &what),
                "controlsys" => format!("{} bytes", datum_core::controlsys::xlsx(&s.doc.p)?.len()),
                "package" => format!("{} bytes", datum_core::package::workbook(&s.doc.p)?.len()),
                "handover" => {
                    let z = datum_core::handover::zip(&s.doc.p, &what)?;
                    format!("{} bytes", z.len())
                }
                "loopdxf" => {
                    let d = datum_core::loops::diagram(&s.doc.p, &what)?;
                    dxf::write_prims(&d.prims, d.w, d.h)
                }
                "dexpi" | "dexpi2" => {
                    let sh = a["sheet"].as_u64().unwrap_or(0) as u32;
                    if s.doc.p.sheet(sh).is_some_and(|x| x.pfd) {
                        return Err(datum_core::dexpi::NOT_PFD.into());
                    }
                    let sheet = s.doc.p.sheet(sh).or(s.doc.p.sheets.first()).ok_or("There is no sheet.")?.clone();
                    // Kept as the file the next DEXPI import reads (the test cannot pick one).
                    let text = if kind == "dexpi2" { datum_core::dexpi2::write(&s.doc.p, &sheet) } else { datum_core::dexpi::write(&s.doc.p, &sheet) };
                    std::fs::write(import_file().with_extension("xml"), &text).map_err(|e| e.to_string())?;
                    text
                }
                "datasheets" => {
                    // Kept as the file the next datasheet import reads (the test cannot pick one).
                    let bytes = datum_core::datasheets::xlsx(&s.doc.p)?;
                    std::fs::write(import_file(), &bytes).map_err(|e| e.to_string())?;
                    format!("{} bytes", bytes.len())
                }
                _ => {
                    let sh = a["sheet"].as_u64().unwrap_or(0) as u32;
                    let sheet = s.doc.p.sheet(sh).or(s.doc.p.sheets.first()).ok_or("There is no sheet.")?.clone();
                    dxf::write(&s.doc.p, &sheet)
                }
            };
            s.exports.push(json!({ "kind": kind, "what": what, "text": text }));
            json!(format!("export.{kind}"))
        }
        "import_client_list" => {
            // The window picks no file here: a client's instrument index made from the project's
            // own instruments, a title row above its header, one tag not drawn and one placeholder.
            let bytes = if str_("path").is_empty() || str_("path") == "demo-lists.xlsx" {
                let mut wb = rust_xlsxwriter::Workbook::new();
                let ws = wb.add_worksheet();
                ws.set_name("Instrument Index").map_err(|e| e.to_string())?;
                ws.write_string(0, 0, "DEMO PROJECT - INSTRUMENT INDEX").map_err(|e| e.to_string())?;
                for (c, h) in ["Item", "Tag No.", "Instrument Description", "Remarks"].iter().enumerate() {
                    ws.write_string(2, c as u16, *h).map_err(|e| e.to_string())?;
                }
                let tags: Vec<String> = s.doc.p.items.iter().filter(|i| datum_core::symbols::get(&i.sym).is_some_and(|x| x.cat.instrument())).map(|i| s.doc.p.tag_of(i).to_string()).filter(|t| !t.is_empty()).collect();
                for (k, t) in tags.iter().chain(std::iter::once(&"ZT-9999".to_string())).enumerate() {
                    let r = 3 + k as u32;
                    ws.write_string(r, 0, (k + 1).to_string()).map_err(|e| e.to_string())?;
                    ws.write_string(r, 1, t.as_str()).map_err(|e| e.to_string())?;
                    ws.write_string(r, 2, if k == 0 { "HOLD".to_string() } else { format!("Demo service {}", k + 1) }).map_err(|e| e.to_string())?;
                }
                wb.save_to_buffer().map_err(|e| e.to_string())?
            } else {
                std::fs::read(str_("path")).map_err(|e| e.to_string())?
            };
            let maps: Vec<datum_core::clientlist::SheetMap> = serde_json::from_value(a["maps"].clone()).unwrap_or_default();
            let plan = datum_core::clientlist::plan(&s.doc.p, &bytes, &maps, a["create"].as_bool().unwrap_or(false))?;
            json!(["demo-lists.xlsx", plan])
        }
        // The P&ID against its documents (0.12.2): the window picks no file here; an instrument
        // index made from the project's instruments, one service changed, one placeholder, one
        // tag not drawn.
        "cross_review" | "cross_review_save" => {
            let mut wb = rust_xlsxwriter::Workbook::new();
            let ws = wb.add_worksheet();
            let e = |x: rust_xlsxwriter::XlsxError| x.to_string();
            ws.set_name("Instrument Index").map_err(e)?;
            for (c, h) in ["Item", "Tag No.", "Service", "Range"].iter().enumerate() {
                ws.write_string(2, c as u16, *h).map_err(e)?;
            }
            let tags: Vec<String> = s.doc.p.items.iter().filter(|i| datum_core::symbols::get(&i.sym).is_some_and(|x| x.cat.instrument())).map(|i| s.doc.p.tag_of(i).to_string()).filter(|t| !t.is_empty()).collect();
            for (k, t) in tags.iter().chain(std::iter::once(&"ZT-9999".to_string())).enumerate() {
                let r = 3 + k as u32;
                ws.write_string(r, 0, (k + 1).to_string()).map_err(e)?;
                ws.write_string(r, 1, t.as_str()).map_err(e)?;
                ws.write_string(r, 2, format!("Demo service {}", k + 1)).map_err(e)?;
                ws.write_string(r, 3, if k == 0 { "TBA" } else { "" }).map_err(e)?;
            }
            let bytes = wb.save_to_buffer().map_err(e)?;
            let pfd = a["pfd"].as_bool().unwrap_or(false);
            let r = datum_core::crossref::review(&s.doc.p, &[("demo-index.xlsx".into(), bytes)], pfd)?;
            if cmd == "cross_review_save" {
                let x = datum_core::crossref::xlsx(&s.doc.p, &r)?;
                s.exports.push(json!({ "kind": "crossref", "what": "", "text": format!("{} bytes", x.len()) }));
                return Ok(json!("document review.xlsx"));
            }
            json!([["demo-index.xlsx"], r])
        }
        // The scan reader (0.13.0): the real worker when DATUM_PYTHON names a Python with its
        // libraries, else a recorded reading of the test drawing.
        "scan_engine" => match std::env::var("DATUM_PYTHON") {
            Ok(py) => worker(&py, &json!({ "cmd": "ping" }))?,
            Err(_) => json!({ "ok": true, "python": "3.12 (recorded)", "opencv": "-", "onnxruntime": "-", "ocr": "1.4", "runtime": 1 }),
        },
        "scan_propose" => {
            let sheet = a["sheet"].as_u64().unwrap_or(0) as u32;
            let url = datum_core::scan::scan_of(&s.doc.p, sheet)?.image_url().unwrap_or_default().to_string();
            let read: datum_core::scan::Read = match std::env::var("DATUM_PYTHON") {
                Ok(py) => serde_json::from_value(worker(&py, &json!({ "cmd": "read", "image": url, "shapes": true }))?).map_err(|e| e.to_string())?,
                Err(_) => datum_core::scan::sample(),
            };
            let read = read.checked()?;
            let prop = datum_core::scan::propose(&s.doc.p, sheet, &read)?;
            s.scan = Some((sheet, read));
            serde_json::to_value(prop).unwrap()
        }
        "scan_apply" => {
            let sheet = a["sheet"].as_u64().unwrap_or(0) as u32;
            let read = s.scan.clone().filter(|x| x.0 == sheet).map(|x| x.1).ok_or("Read the scan first.")?;
            let decisions: datum_core::convert::Decisions = serde_json::from_value(a["decisions"].clone()).map_err(|e| e.to_string())?;
            let created = s.doc.apply(datum_core::doc::Op::ScanApply { sheet, read, decisions, base: a["base"].as_u64().unwrap_or(0) as u32 })?;
            json!(out(s, created, vec![]))
        }
        "scan_read" => {
            let sheet = a["sheet"].as_u64().unwrap_or(0) as u32;
            let url = datum_core::scan::scan_of(&s.doc.p, sheet)?.image_url().unwrap_or_default().to_string();
            let read: datum_core::scan::Read = match std::env::var("DATUM_PYTHON") {
                Ok(py) => serde_json::from_value(worker(&py, &json!({ "cmd": "read", "image": url, "shapes": false }))?).map_err(|e| e.to_string())?,
                Err(_) => datum_core::scan::sample(),
            };
            let read = read.checked()?;
            let n = read.words.len();
            let created = s.doc.apply(datum_core::doc::Op::ScanText { sheet, read })?;
            json!([out(s, created, vec![]), n])
        }
        "client_list_fields" => serde_json::to_value(datum_core::clientlist::fields(&s.doc.p, &str_("kind"))).unwrap(),
        "import_list" => {
            // The window picks no file here: the last list exported, with one cell changed by the test.
            let bytes = std::fs::read(import_file().with_extension("list.xlsx")).map_err(|_| "Export a list to Excel first.".to_string())?;
            let mut plan = datum_core::listin::plan(&s.doc.p, &bytes)?;
            if plan.changes.is_empty() && !str_("set").is_empty() {
                // The test's edit: a value typed into the first editable text cell of the first row.
                let l = lists::build(&s.doc.p, &str_("kind"))?;
                if let (Some(r), Some(c)) = (l.rows.first(), l.cols.iter().find(|c| c.edit && c.q.is_empty() && c.key != "tag")) {
                    plan.changes.push(datum_core::import::Change { obj: r.ids[0], tag: r.cells[0].clone(), key: c.key.clone(), label: c.label.clone(), old: String::new(), new: str_("set"), val: Some(datum_core::model::Val::Text(str_("set"))), kind: "set".into(), ..Default::default() });
                }
            }
            serde_json::to_value(plan).unwrap()
        }
        "import_streams" => {
            // The window picks no file here: a simulator's table for streams 1 and 2 stands in.
            let t = if str_("text").is_empty() { "Name,Units,1,2\nTemperature,C,31,95\nPressure,bara,6.2,5.5\nMass Flow,kg/h,52000,52000\nVapour Fraction,,0,0\n".to_string() } else { str_("text") };
            serde_json::to_value(datum_core::streamsin::plan(&s.doc.p, t.as_bytes())?).unwrap()
        }
        "import_datasheets" => {
            let bytes = std::fs::read(import_file()).map_err(|_| "Export the datasheets first: the test imports the last export.".to_string())?;
            serde_json::to_value(datum_core::import::plan(&s.doc.p, &bytes)?).unwrap()
        }
        "import_dexpi" => {
            let text = std::fs::read_to_string(import_file().with_extension("xml")).map_err(|_| "Export DEXPI first: the test imports the last export.".to_string())?;
            let (p, w) = datum_core::dexpi::read_any(&text)?;
            s.doc = Doc::new(p);
            s.doc.dirty = true;
            out(s, vec![], w)
        }
        "builtin_sets" => serde_json::to_value(datum_core::symlib::builtin_views()).unwrap(),
        "libraries" => serde_json::to_value(datum_core::symlib::load_dir(&lib_dir())).unwrap(),
        "legend_scan" => {
            // The test cannot pick a file: it scans the pump example's legend sheet as DXF.
            let mut p = examples::get("pump").ok_or("no example")?;
            let id = p.id();
            p.sheets.push(model::Sheet { id, number: "LEG-1".into(), legend: true, ..Default::default() });
            let sheet = p.sheets.last().cloned().ok_or("no sheet")?;
            let scan = datum_core::symlib::scan_legend(&dxf::write(&p, &sheet), "Client legend")?;
            let mut lib = scan.library;
            lib.source = "client-legend.dxf".into();
            serde_json::to_value(datum_core::symlib::view("", lib, scan.warnings)).unwrap()
        }
        "library_save" => {
            let lib: datum_core::symlib::Library = serde_json::from_value(a["lib"].clone()).map_err(|e| e.to_string())?;
            let old = a["old"].as_str().map(str::to_string);
            serde_json::to_value(datum_core::symlib::save(&lib_dir(), lib, old.as_deref())?).unwrap()
        }
        "library_validate" => {
            let lib: datum_core::symlib::Library = serde_json::from_value(a["lib"].clone()).map_err(|e| e.to_string())?;
            let (lib, w) = datum_core::symlib::validate(lib);
            serde_json::to_value(datum_core::symlib::view("", lib, w)).unwrap()
        }
        "codes_saved" => serde_json::to_value(datum_core::abbrev::load_dir(&lib_dir())).unwrap(),
        "codes_save" => {
            let l: datum_core::abbrev::CodeList = serde_json::from_value(a["list"].clone()).map_err(|e| e.to_string())?;
            json!(datum_core::abbrev::save(&lib_dir(), l)?)
        }
        "codes_delete" => {
            let _ = std::fs::remove_file(lib_dir().join(str_("file")));
            Value::Null
        }
        "codes_read" => {
            // The test cannot pick a file: a client's codes as CSV.
            let mut l = datum_core::abbrev::read_table(b"Code,Meaning,Kind\nP,Process,fluid\nCW,Cooling water,fluid\nH,Hot insulation,insulation\nT,Tank,equipment\n", "Client codes")?;
            l.source = "client-codes.csv".into();
            json!([l, Vec::<String>::new()])
        }
        "symbol_draw" => json!(datum_core::symbols::get(&str_("key")).map(|s| s.draw.to_string()).ok_or("There is no such symbol.")?),
        "symbol_svg" => json!(datum_core::symbols::svg(&datum_core::symbols::parse(&str_("draw")))),
        "library_delete" => {
            let _ = std::fs::remove_file(lib_dir().join(str_("file")));
            Value::Null
        }
        "test_pick" => {
            s.pick = a["kind"].as_str().map(String::from);
            Value::Null
        }
        "underlay_import" => {
            // The test cannot pick a file: the pump example's sheet, on A1, as an old drawing; or
            // a small PDF, or a picture, when the test said so.
            let mut p = examples::get("pump").ok_or("no example")?;
            p.sheets[0].size = "A1".into();
            let kind = s.pick.take();
            let name = match kind.as_deref() { Some("pdf") => "old-pid.pdf", Some("png") => "scan.png", _ => "old-pid.dxf" };
            let text = match kind.as_deref() {
                Some("pdf") => datum_core::dxfin::source(&datum_core::pdfin::sample(true)),
                Some("png") => {
                    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
                    b.extend_from_slice(&1200u32.to_be_bytes());
                    b.extend_from_slice(&800u32.to_be_bytes());
                    b.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
                    datum_core::dxfin::source(&b)
                }
                _ => dxf::write(&p, &p.sheets[0]),
            };
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            let mut sh = s.doc.p.sheets.iter().find(|x| x.id == id).cloned().ok_or("no sheet")?;
            let (u, warnings) = datum_core::dxfin::underlay(&text, name, &sh)?;
            sh.underlay = Some(u);
            s.doc.apply(Op::SetSheet { sheet: sh })?;
            out(s, vec![], warnings)
        }
        "send" => {
            let what = str_("what");
            let sent = match str_("kind").as_str() {
                "pipe" => datum_core::links::to_pipe(&s.doc.p, what.parse().map_err(|_| "Choose a process line.")?)?,
                "calc" => {
                    let (o, pack) = what.split_once(':').ok_or("Choose a calculation.")?;
                    datum_core::calc::to_calc(&s.doc.p, o.parse().map_err(|_| "Choose an object.")?, pack)?
                }
                _ => datum_core::links::to_sim(&s.doc.p, &what)?,
            };
            s.exports.push(json!({ "kind": str_("kind"), "what": what, "text": sent.text }));
            json!({ "path": sent.file, "notes": sent.notes })
        }
        "comments_import" => {
            // The test cannot pick a file: a reviewer's copy made here, with a new comment and a
            // reply to (and the resolving of) the first one.
            let mut theirs = datum_core::doc::Doc::new(s.doc.p.clone());
            theirs.user = "Reviewer".into();
            let sh = s.doc.p.sheets[0].id;
            theirs.apply(Op::Comment { sheet: sh, x: 120.0, y: 60.0, text: "Reviewer: add a drain here".into(), on: vec![], by: String::new() })?;
            if let Some(first) = s.doc.p.comments.first().map(|c| c.uid.clone()) {
                theirs.apply(Op::Reply { uid: first.clone(), text: "Agreed".into(), by: String::new() })?;
                theirs.apply(Op::Resolve { uid: first, resolved: true, by: String::new() })?;
            }
            let m = datum_core::review::merge(&mut s.doc.p.clone(), theirs.p.comments.clone());
            s.doc.apply(Op::MergeComments { comments: theirs.p.comments })?;
            json!([out(s, vec![], vec![]), m])
        }
        "title_preview" => {
            let b: datum_core::model::TitleBlock = serde_json::from_value(a["block"].clone()).map_err(|e| e.to_string())?;
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            let p = &s.doc.p;
            let sh = p.sheet(id).or(p.sheets.first()).ok_or("no sheet")?;
            serde_json::to_value(datum_core::frame::preview(p, sh, &b)).unwrap()
        }
        "calc_sheets" => serde_json::to_value(datum_core::calc::sheets_for(&s.doc.p, a["obj"].as_u64().unwrap_or(0) as u32)).unwrap(),
        "sizing" => serde_json::to_value(datum_core::sizing::shown(&s.doc.p, a["item"].as_u64().unwrap_or(0) as u32)).unwrap(),
        "todo" => serde_json::to_value(datum_core::propagate::todo(&s.doc.p)).unwrap(),
        "spec_starter" => serde_json::to_value(datum_core::specs::starter(&str_("name"))).unwrap(),
        "specs_csv" => {
            let specs: Vec<datum_core::specs::PipeSpec> = serde_json::from_value(a["specs"].clone()).map_err(|e| e.to_string())?;
            serde_json::to_value(datum_core::specs::import_csv(specs, &str_("text"))?).unwrap()
        }
        "title_standard" => serde_json::to_value(datum_core::frame::standard()).unwrap(),
        "sheet_compare" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            let sh = s.doc.p.sheet(id).ok_or("no sheet")?;
            serde_json::to_value(datum_core::revs::compare(&s.doc.p, sh, &str_("rev"))?).unwrap()
        }
        "underlay_svg" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            json!(s.doc.p.sheets.iter().find(|x| x.id == id).and_then(|x| x.underlay.as_ref()).map(|u| u.svg()).unwrap_or_default())
        }
        "sheet_drawing" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            serde_json::to_value(s.doc.p.sheets.iter().find(|x| x.id == id).map(|x| datum_core::drawing::view(&x.drawing.0)).unwrap_or_default()).unwrap()
        }
        "drawing_shapes" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            let set: std::collections::HashSet<u32> = a["ids"].as_array().map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
            serde_json::to_value(s.doc.p.sheets.iter().find(|x| x.id == id).map(|x| x.drawing.0.shapes.iter().filter(|q| set.contains(&q.id)).cloned().collect::<Vec<_>>()).unwrap_or_default()).unwrap()
        }
        "pick_shape" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            let (x, y, tol) = (a["x"].as_f64().unwrap_or(0.0), a["y"].as_f64().unwrap_or(0.0), a["tol"].as_f64().unwrap_or(1.0));
            json!(s.doc.p.sheets.iter().find(|q| q.id == id).and_then(|q| datum_core::drawing::pick(&q.drawing.0, [x, y], tol.clamp(0.1, 20.0))))
        }
        "draft_snap" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            let (x, y, tol) = (a["x"].as_f64().unwrap_or(0.0), a["y"].as_f64().unwrap_or(0.0), a["tol"].as_f64().unwrap_or(1.0));
            let from: Option<[f64; 2]> = serde_json::from_value(a["from"].clone()).ok().flatten();
            let on: datum_core::drafting::Snaps = serde_json::from_value(a["snaps"].clone()).unwrap_or_default();
            json!(s.doc.p.sheets.iter().find(|q| q.id == id).and_then(|q| datum_core::drafting::snap(&q.drawing.0, [x, y], tol, from, &on)))
        }
        "draft_preview" => json!(serde_json::from_value::<datum_core::drafting::Sketch>(a["sketch"].clone()).map(|k| datum_core::drafting::preview(&k)).unwrap_or_default()),
        "underlay_rest" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            json!(s.doc.p.sheets.iter().find(|x| x.id == id).and_then(|x| x.underlay.as_ref()).map(datum_core::cleanup::rest_svg).unwrap_or_default())
        }
        "tags_to_place" => {
            let id = a["sheet"].as_u64().unwrap_or(0) as u32;
            serde_json::to_value(datum_core::convert::to_place(&s.doc.p, id)).unwrap()
        }
        "symbol_like" => {
            let c: datum_core::symlib::CustomSym = serde_json::from_value(a["sym"].clone()).map_err(|e| e.to_string())?;
            serde_json::to_value(datum_core::symlib::restyle(c, &str_("like"))).unwrap()
        }
        "port_at" => serde_json::to_value(datum_core::symlib::port_at(&str_("draw"), a["w"].as_f64().unwrap_or(10.0), a["h"].as_f64().unwrap_or(10.0), a["x"].as_f64().unwrap_or(0.0), a["y"].as_f64().unwrap_or(0.0))).unwrap(),
        "cause_effect" => serde_json::to_value(datum_core::cause::matrix(&s.doc.p)).unwrap(),
        "loops" => serde_json::to_value(datum_core::loops::all(&s.doc.p)).unwrap(),
        "loop_diagram" => serde_json::to_value(datum_core::loops::diagram(&s.doc.p, &str_("key"))?).unwrap(),
        "layout_rows" => serde_json::to_value(datum_core::datasheets::layout_rows(&s.doc.p)).unwrap(),
        "exports" => json!(s.exports),
        "recent" => json!([]),
        "recovery" | "startup_file" | "check_update" => Value::Null,
        "version" => json!("test"),
        _ => Value::Null,
    })
}

fn lib_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("datum-schema-ui-libs-{}", std::process::id()))
}

fn import_file() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("datum-schema-ui-{}.xlsx", std::process::id()))
}

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(8765);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist");
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("port in use");
    let opts = json!({ "autosave": 0, "beta": false, "theme": "light", "openLast": false, "units": "SI", "grid": true, "paper": "sheet", "company": "", "defaults": null });
    let mut st = St { doc: Doc::new(Project::new()), opts, exports: vec![], pending: None, pending_name: String::new(), pick: None, many: vec![], scan: None };
    println!("ready on {port}");
    for stream in listener.incoming().flatten() {
        let mut r = BufReader::new(&stream);
        let mut first = String::new();
        if r.read_line(&mut first).is_err() {
            continue;
        }
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).is_err() || h.trim().is_empty() {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; len];
        let _ = r.read_exact(&mut body);
        let path = first.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
        let (status, ctype, bytes) = if path == "/invoke" {
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let cmd = v["cmd"].as_str().unwrap_or("").to_string();
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut st, &cmd, &v["args"]))).unwrap_or_else(|_| Err("internal error".into()));
            let reply = match res { Ok(x) => json!({ "ok": x }), Err(e) => json!({ "err": e }) };
            ("200 OK", "application/json", serde_json::to_vec(&reply).unwrap())
        } else if path == "/quit" {
            let _ = (&stream).write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            break;
        } else {
            let f = root.join(if path == "/" { "index.html" } else { path.trim_start_matches('/') });
            let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
            let ct = match ext { "js" => "text/javascript", "css" => "text/css", "svg" => "image/svg+xml", "woff2" => "font/woff2", "woff" => "font/woff", "html" => "text/html", _ => "application/octet-stream" };
            match std::fs::read(&f) { Ok(b) if f.starts_with(&root) => ("200 OK", ct, b), _ => ("404 Not Found", "text/plain", b"not found".to_vec()) }
        };
        let mut w = &stream;
        let _ = write!(w, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len());
        let _ = w.write_all(&bytes);
    }
}

/// One request to the scan reader worker (py/worker.py) with the Python named: its answer.
fn worker(python: &str, q: &Value) -> Result<Value, String> {
    use std::io::{BufRead, Write};
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../py/worker.py");
    let mut c = std::process::Command::new(python).arg("-X").arg("utf8").arg(script).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().map_err(|e| e.to_string())?;
    writeln!(c.stdin.take().ok_or("no stdin")?, "{q}").map_err(|e| e.to_string())?;
    let lines: Vec<String> = std::io::BufReader::new(c.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok).collect();
    let _ = c.wait();
    let r: Value = serde_json::from_str(lines.get(1).ok_or("the scan reader gave no answer")?).map_err(|e| e.to_string())?;
    if r["ok"] == true { Ok(r) } else { Err(r["error"].as_str().unwrap_or("failed").to_string()) }
}
