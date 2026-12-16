//! The lists a package of P&IDs is handed over with, in one workbook (0.11.23): the instrument
//! index, equipment list and line list, and three lists made here: the tie-in schedule (every
//! tie-in point and off-page connector with what the line through it carries), the trip and
//! interlock summary (each cause and effect of each interlock) and the utility summary (the utility
//! connections, with columns for their consumption). Each worksheet opens with a header block (the
//! list, the project, the sheets it comes from, a note, totals and open items), then its table; an
//! open item (HOLD, TBA, TBC, XXXX, or a blank key cell) is highlighted for whoever fills it in.

use crate::lists::{Col, List, Row};
use crate::model::Project;
use crate::symbols::{self, Cat};

/// A placeholder written where a value is not known yet.
pub fn open_value(s: &str) -> bool {
    let u = s.trim().to_uppercase();
    u.is_empty() || ["HOLD", "TBA", "TBC", "TBD", "?", "-"].contains(&u.as_str()) || u.contains("XXX")
}

fn col(key: &str, label: &str) -> Col {
    Col { key: key.into(), label: label.into(), q: "", edit: false, num: false }
}

fn sheet_no(p: &Project, id: u32) -> String {
    p.sheet(id).map(|s| s.number.clone()).unwrap_or_default()
}

/// The line through each line id: (line number, size, class, service, fluid, oper P, oper T,
/// design P, design T), from the line list (so the same text and units).
fn line_cells(p: &Project) -> std::collections::HashMap<u32, Vec<String>> {
    let mut out = std::collections::HashMap::new();
    let Ok(l) = crate::lists::build(p, "lines") else { return out };
    let keys = ["number", "size", "class", "service", "fluid", "oper_p", "oper_t", "design_p", "design_t"];
    let at: Vec<Option<usize>> = keys.iter().map(|k| l.cols.iter().position(|c| c.key == *k)).collect();
    for r in &l.rows {
        let cells: Vec<String> = at.iter().map(|i| i.map(|i| r.cells[i].clone()).unwrap_or_default()).collect();
        for id in &r.ids {
            out.insert(*id, cells.clone());
        }
    }
    out
}

/// Tie-in points and off-page connectors.
fn connectors(p: &Project) -> Vec<&crate::model::Item> {
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<&crate::model::Item> = p.items.iter().filter(|i| !i.virt && (i.sym == "tiein" || symbols::get(&i.sym).is_some_and(|s| s.cat == Cat::Connector)) && seen.insert(i.obj)).collect();
    v.sort_by_key(|i| (p.sheet_no(i.sheet), p.tag_of(i).to_string(), i.id));
    v
}

/// The line on any of an item's connections.
fn line_at(p: &Project, item: u32) -> Option<u32> {
    p.lines.iter().find(|l| [&l.a, &l.b].iter().any(|e| e.item().is_some_and(|x| x.0 == item))).map(|l| l.id)
}

/// What a connector names: its tag, else its label (where the line goes).
fn label(p: &Project, it: &crate::model::Item) -> (String, String) {
    let o = p.obj(it.obj);
    let tag = o.map(|o| o.tag.clone()).unwrap_or_default();
    let words = o.and_then(|o| o.data.get("to_text").map(|v| v.text())).unwrap_or_default();
    (tag, words)
}

/// The tie-in schedule: one row a tie-in point or off-page connector.
pub fn tieins(p: &Project) -> List {
    let lines = line_cells(p);
    let cols = vec![col("tag", "TP / Tie-in No."), col("kind", "Connection Type"), col("size", "Size"), col("rating", "Rating"), col("service", "Service"), col("fluid", "Fluid"), col("to", "Connects To"), col("number", "Line No."), col("sheet", "Sheet"), col("status", "Status")];
    let rows = connectors(p)
        .into_iter()
        .map(|it| {
            let (tag, words) = label(p, it);
            let l = line_at(p, it.id).and_then(|id| lines.get(&id)).cloned().unwrap_or_default();
            let g = |k: usize| l.get(k).cloned().unwrap_or_default();
            let kind = if it.sym == "tiein" { "Tie-in" } else { "Off-page" };
            // Where it goes: its words, else its partner's sheet.
            let to = if !words.is_empty() { words } else if it.link != 0 { p.item(it.link).map(|x| sheet_no(p, x.sheet)).unwrap_or_default() } else { String::new() };
            let mut cells = vec![tag, kind.into(), g(1), g(2), g(3), g(4), to, g(0), sheet_no(p, it.sheet)];
            let open = [0usize, 2, 4, 7].iter().any(|k| open_value(&cells[*k]));
            cells.push(if open { "Open".into() } else { "Complete".into() });
            Row { ids: vec![it.id], sheet: it.sheet, cells, status: None }
        })
        .collect();
    List { kind: "tieins".into(), title: "Tie-in schedule".into(), cols, rows, heads: vec![] }
}

/// The trip and interlock summary: one row each cause and effect an interlock links, then the
/// interlocks with no cause or effect drawn.
pub fn trips(p: &Project) -> List {
    let m = crate::cause::matrix(p);
    let cols = vec![col("cause", "Cause - Initiating Instrument"), col("what", "Trips on"), col("setting", "Set Point"), col("logic", "Logic Tag"), col("effect", "Effect - Final Element"), col("action", "Action"), col("sheet", "Sheet"), col("remarks", "Remarks")];
    let mut rows = vec![];
    for (ci, c) in m.causes.iter().enumerate() {
        for (ei, e) in m.effects.iter().enumerate() {
            let logic = m.cells.get(ci).and_then(|r| r.get(ei)).cloned().unwrap_or_default();
            if logic.is_empty() {
                continue;
            }
            let remarks = if open_value(&c.setting) { "Set point to confirm" } else { "" };
            rows.push(Row { ids: vec![c.item, e.item], sheet: c.sheet, cells: vec![c.tag.clone(), c.what.clone(), c.setting.clone(), logic, e.tag.clone(), e.action.clone(), sheet_no(p, c.sheet), remarks.into()], status: None });
        }
    }
    for o in &m.open {
        rows.push(Row { ids: vec![], sheet: 0, cells: vec![String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), format!("Not traced: {o}")], status: None });
    }
    List { kind: "trips".into(), title: "Trip & interlock summary".into(), cols, rows, heads: vec![] }
}

/// Is this service a utility (nitrogen, air, water, steam, fuel)?
pub fn utility(service: &str) -> bool {
    let u = format!(" {} ", service.to_uppercase().replace(['/', ',', '(', ')', '-'], " "));
    [" N2 ", " NITROGEN ", " IA ", " INSTRUMENT AIR ", " PLANT AIR ", " UTILITY AIR ", " CW ", " COOLING WATER ", " STEAM ", " CONDENSATE ", " FUEL ", " POTABLE ", " DEMIN ", " SERVICE WATER ", " FIRE WATER ", " BFW "].iter().any(|w| u.contains(w))
}

/// The utility summary: each tie-in or off-page connection of a utility, its supply conditions,
/// and its consumption to fill in.
pub fn utilities(p: &Project) -> List {
    let lines = line_cells(p);
    let cols = vec![col("tag", "Tie-in TP"), col("utility", "Utility"), col("service", "Service"), col("size", "Size"), col("oper_p", "Op. Press."), col("oper_t", "Op. Temp."), col("design_p", "Des. Press."), col("design_t", "Des. Temp."), col("normal", "Normal Consumption"), col("max", "Max. Consumption"), col("unit", "Unit"), col("sheet", "Sheet")];
    let rows = connectors(p)
        .into_iter()
        .filter_map(|it| {
            let (tag, words) = label(p, it);
            let l = line_at(p, it.id).and_then(|id| lines.get(&id)).cloned().unwrap_or_default();
            let g = |k: usize| l.get(k).cloned().unwrap_or_default();
            let service = if g(3).is_empty() { words.clone() } else { g(3) };
            if !utility(&service) && !utility(&words) && !utility(&g(4)) {
                return None;
            }
            let u = service.to_uppercase();
            let name = if u.contains("N2") || u.contains("NITROGEN") { "Nitrogen" } else if u.contains("AIR") || u.split_whitespace().any(|w| w == "IA") { "Instrument air" } else if u.contains("STEAM") { "Steam" } else if u.contains("CONDENSATE") { "Condensate" } else if u.contains("FUEL") { "Fuel" } else { "Water" };
            Some(Row { ids: vec![it.id], sheet: it.sheet, cells: vec![tag, name.into(), service, g(1), g(5), g(6), g(7), g(8), String::new(), String::new(), String::new(), sheet_no(p, it.sheet)], status: None })
        })
        .collect();
    List { kind: "utilities".into(), title: "Utility summary".into(), cols, rows, heads: vec![] }
}

/// What a list's notes say, under its title.
fn note(kind: &str) -> &'static str {
    match kind {
        "instruments" => "One row a tag, from the instruments drawn and the instruments kept without a symbol. Highlighted: open items (HOLD, TBA, XXXX, blank).",
        "equipment" => "One row a piece of equipment, with its data as the drawing and datasheets give it. Highlighted: open items.",
        "lines" => "One row a line number; From and To follow the line through the drawing. Highlighted: open items.",
        "tieins" => "One row a tie-in point or off-page connector; size, service, fluid and line number from the line through it. Status Open: a key value still to come.",
        "trips" => "Each cause and effect an interlock links, as drawn; for review, not a cause and effect matrix of record. Rows Not traced: an interlock with no cause or effect drawn.",
        "utilities" => "Each utility connection with its supply conditions; consumption is not on the drawing: the highlighted cells are to fill in.",
        _ => "",
    }
}

/// The key columns whose blank or placeholder cell is an open item.
fn key_cols(kind: &str) -> &'static [&'static str] {
    match kind {
        "instruments" => &["tag", "function"],
        "equipment" => &["tag", "service"],
        "lines" => &["number", "size", "fluid", "class"],
        "tieins" => &["tag", "size", "service", "number"],
        "trips" => &["cause", "setting", "effect"],
        "utilities" => &["normal", "max", "unit"],
        _ => &[],
    }
}

/// The package workbook: one worksheet a list, each with its header block.
pub fn workbook(p: &Project) -> Result<Vec<u8>, String> {
    use rust_xlsxwriter::{Format, FormatBorder, Workbook};
    let e = |x: rust_xlsxwriter::XlsxError| x.to_string();
    let mut wb = Workbook::new();
    let lists: Vec<List> = vec![crate::lists::build(p, "instruments")?, crate::lists::build(p, "equipment")?, crate::lists::build(p, "lines")?, tieins(p), trips(p), utilities(p)];
    let title = Format::new().set_bold().set_font_size(14);
    let small = Format::new().set_italic().set_font_color(0x555555);
    let bold = Format::new().set_bold();
    let head = Format::new().set_bold().set_background_color(0xF4DCEE).set_border_bottom(FormatBorder::Thin).set_text_wrap();
    let open = Format::new().set_background_color(0xFFF2A8);
    let project = [&p.title.project, &p.title.client, &p.title.company].iter().filter(|s| !s.is_empty()).map(|s| s.as_str()).collect::<Vec<_>>().join("  |  ");
    let project = if project.is_empty() { p.name.clone() } else { project };
    for l in &lists {
        let ws = wb.add_worksheet();
        let name: String = l.title.chars().map(|c| if "[]:*?/\\".contains(c) { '-' } else { c }).collect();
        ws.set_name(crate::clip(&name, 31)).map_err(e)?;
        // The rows that are drawing objects only (a report heading) are not counted.
        let keys: Vec<usize> = key_cols(&l.kind).iter().filter_map(|k| l.cols.iter().position(|c| c.key == *k)).collect();
        let open_rows = l.rows.iter().filter(|r| keys.iter().any(|k| r.cells.get(*k).is_some_and(|c| open_value(c)))).count();
        let mut sheets: Vec<u32> = l.rows.iter().map(|r| r.sheet).filter(|s| *s != 0).collect();
        sheets.sort_by_key(|s| p.sheet_no(*s));
        sheets.dedup();
        let source = sheets.iter().filter_map(|s| p.sheet(*s)).map(|s| format!("{} rev {}", s.number, s.rev)).collect::<Vec<_>>().join(", ");
        ws.write_string_with_format(0, 0, l.title.to_uppercase(), &title).map_err(e)?;
        ws.write_string(1, 0, &project).map_err(e)?;
        ws.write_string_with_format(2, 0, format!("Source: {}", if source.is_empty() { "the project's plant (nothing drawn yet)".to_string() } else { format!("P&IDs {source}") }), &small).map_err(e)?;
        ws.write_string_with_format(3, 0, note(&l.kind), &small).map_err(e)?;
        ws.write_string_with_format(4, 0, "Total:", &bold).map_err(e)?;
        ws.write_number(4, 1, l.rows.len() as f64).map_err(e)?;
        ws.write_string_with_format(4, 2, "Open items:", &bold).map_err(e)?;
        ws.write_number(4, 3, open_rows as f64).map_err(e)?;
        let top = 6u32;
        ws.write_string_with_format(top, 0, "Item", &head).map_err(e)?;
        ws.set_column_width(0, 6).map_err(e)?;
        for (c, cl) in l.cols.iter().enumerate() {
            ws.write_string_with_format(top, c as u16 + 1, &cl.label, &head).map_err(e)?;
            let widest = l.rows.iter().map(|r| r.cells.get(c).map_or(0, |x| x.chars().count())).max().unwrap_or(0);
            ws.set_column_width(c as u16 + 1, (widest.max(cl.label.chars().count()).clamp(8, 48) + 2) as f64).map_err(e)?;
        }
        for (r, row) in l.rows.iter().enumerate() {
            let rr = top + 1 + r as u32;
            ws.write_number(rr, 0, (r + 1) as f64).map_err(e)?;
            for (c, cell) in row.cells.iter().enumerate() {
                let cc = c as u16 + 1;
                if keys.contains(&c) && open_value(cell) {
                    ws.write_string_with_format(rr, cc, cell, &open).map_err(e)?;
                } else {
                    match cell.parse::<f64>() {
                        Ok(v) if l.cols[c].num && v.is_finite() => ws.write_number(rr, cc, v).map_err(e)?,
                        _ => ws.write_string(rr, cc, cell).map_err(e)?,
                    };
                }
            }
        }
        ws.set_freeze_panes(top + 1, 1).map_err(e)?;
    }
    wb.save_to_buffer().map_err(|x| x.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_workbook_has_every_list_with_its_header() {
        let p = crate::examples::get("compressor").unwrap();
        let bytes = workbook(&p).unwrap();
        let book = crate::import::read(&bytes).unwrap();
        let names: Vec<&str> = book.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["Instrument index", "Equipment list", "Line list", "Tie-in schedule", "Trip & interlock summary", "Utility summary"]);
        for (name, grid) in &book {
            assert_eq!(grid[0][0], name.to_uppercase(), "{name}: its title");
            assert!(grid[2][0].starts_with("Source:"), "{name}: {:?}", grid[2]);
            assert_eq!(grid[4][0], "Total:");
            assert_eq!(grid[6][0], "Item");
        }
        // The interlock's causes and effects, each once.
        let (_, trip) = &book[4];
        assert!(trip.iter().skip(7).any(|r| r.iter().any(|c| c == "UY-202")), "{trip:?}");
        // Read back as a client's list: the instrument index matches the plant.
        let plan = crate::clientlist::plan(&p, &bytes, &[], false).unwrap();
        assert!(plan.matched.len() >= 5 && plan.no_object.is_empty(), "{:?}", plan.no_object);
    }

    #[test]
    fn tie_ins_carry_their_line_and_utilities_are_found() {
        let mut b = crate::checks::tests::B::new();
        let t = b.item("tiein", 20.0, 50.0);
        b.tag(t, "TP-01");
        let v = b.item("vvessel", 120.0, 50.0);
        let l = b.line((t, 1), (v, 0));
        b.spec(&[l], "2", "A1A");
        b.set(&[l], "service", crate::model::Val::Text("Nitrogen purge".into()));
        let o = b.item("offpage", 20.0, 150.0);
        let v2 = b.item("vvessel", 120.0, 150.0);
        b.line((o, 0), (v2, 1));
        let ti = tieins(&b.d.p);
        assert_eq!(ti.rows.len(), 2);
        let row = ti.rows.iter().find(|r| r.cells[0] == "TP-01").unwrap();
        assert_eq!((row.cells[1].as_str(), row.cells[2].as_str(), row.cells[4].as_str()), ("Tie-in", "2", "Nitrogen purge"));
        assert_eq!(row.cells[9], "Complete", "{row:?}");
        assert!(ti.rows.iter().any(|r| r.cells[9] == "Open"), "the connector with no tag or line data is open");
        let u = utilities(&b.d.p);
        assert_eq!(u.rows.len(), 1);
        assert_eq!(u.rows[0].cells[1], "Nitrogen");
        assert!(utility("N2 / IA") && utility("COOLING WATER RETURN") && !utility("PROCESS GAS"));
        assert!(open_value("HOLD") && open_value("PCV-XXXX") && open_value(" ") && !open_value("2"));
    }
}
