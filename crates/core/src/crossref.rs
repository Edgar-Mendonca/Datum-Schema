//! The P&ID checked against the project's other documents (0.12.2): its line list, instrument
//! index and equipment list (workbooks made elsewhere, read by `clientlist`) and its PFD (the
//! streams the P&ID's lines are linked to). Every value is one of four: the same in both,
//! different, missing on one side, or unknown (a placeholder, a column the P&ID has no field for,
//! a value that cannot be read). Each says where it came from, down to the worksheet cell, and
//! the review is written as a workbook to send round. Nothing in the project changes.

use crate::clientlist;
use crate::model::Project;
use serde::Serialize;

/// The four outcomes, in the order they are listed.
pub const STATUSES: [&str; 4] = ["different", "missing", "unknown", "same"];

/// One value compared.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Finding {
    /// The document: a workbook's file name, or "PFD".
    pub doc: String,
    /// Where in it: "Line List!F12", or "stream 3 on PFD-001".
    pub at: String,
    /// What was compared: Line list, Instrument index, Equipment list, Tie-in schedule, PFD.
    pub kind: String,
    /// The tag or line number.
    pub tag: String,
    pub field: String,
    pub pid: String,
    pub other: String,
    /// One of [`STATUSES`].
    pub status: String,
    pub note: String,
    /// The plant object on the P&ID (0: none).
    pub obj: u32,
}

/// The review: every finding, the most to look at first, and how many of each.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Review {
    pub docs: Vec<String>,
    pub findings: Vec<Finding>,
    pub same: usize,
    pub different: usize,
    pub missing: usize,
    pub unknown: usize,
}

/// A column by its letters, 0 for A.
pub fn col_name(mut c: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            return s;
        }
        c = c / 26 - 1;
    }
}

fn kind_name(kind: &str) -> String {
    clientlist::KINDS.iter().find(|k| k.0 == kind).map_or(kind.to_string(), |k| k.1.to_string())
}

/// Compares the P&ID with each workbook (file name, bytes) and, when `pfd`, with the PFD.
pub fn review(p: &Project, docs: &[(String, Vec<u8>)], pfd: bool) -> Result<Review, String> {
    let mut r = Review::default();
    for (name, bytes) in docs {
        let name = crate::clip(name, 200);
        let plan = clientlist::plan(p, bytes, &[], false).map_err(|e| format!("{name}: {e}"))?;
        r.docs.push(name.clone());
        for c in plan.cells {
            r.findings.push(Finding { doc: name.clone(), at: format!("{}!{}{}", c.sheet, col_name(c.col), c.row), kind: kind_name(&c.kind), tag: c.tag, field: c.label, pid: c.pid, other: c.list, status: c.status.into(), note: c.note, obj: c.obj });
        }
        for h in plan.no_object {
            let unknown = h.note.starts_with("No tag yet") || h.note.starts_with("Listed twice");
            let note = if unknown { h.note.clone() } else if h.note.is_empty() { "Not on the P&ID.".into() } else { format!("Not on the P&ID: {}", h.note) };
            r.findings.push(Finding { doc: name.clone(), at: format!("{}!{}{}", h.sheet, col_name(h.col), h.row), kind: kind_name(&h.kind), tag: h.id.clone(), field: "the whole row".into(), other: h.id, status: if unknown { "unknown" } else { "missing" }.into(), note, ..Finding::default() });
        }
        for m in plan.no_row {
            r.findings.push(Finding { doc: name.clone(), at: String::new(), kind: kind_name(&m.kind), tag: m.tag.clone(), field: "the whole row".into(), pid: m.tag, status: "missing".into(), note: "On the P&ID, not in the list.".into(), obj: m.obj, ..Finding::default() });
        }
    }
    if pfd {
        r.docs.push("PFD".into());
        let us = p.units == "US";
        for (l, s) in crate::sync::pairs(p) {
            let (ld, sd) = (p.data_of(l), p.data_of(s));
            let number = sd.get("number").map(|x| x.text()).unwrap_or_default();
            let on = p.items.iter().find(|i| i.obj == s).and_then(|i| p.sheet(i.sheet)).or_else(|| p.sheets.iter().find(|x| x.pfd)).map(|x| x.number.clone()).unwrap_or_default();
            let tag = crate::graph::obj_number(p, l);
            for (sk, lk, q, label) in crate::sync::PAIRS {
                let (sv, lv) = (sd.get(sk), ld.get(lk));
                if sv.is_none() && lv.is_none() {
                    continue;
                }
                let (status, note) = if crate::sync::same(sv, lv) {
                    ("same", "")
                } else if sv.is_none() {
                    ("missing", "Not on the PFD.")
                } else if lv.is_none() {
                    ("missing", "Not on the P&ID.")
                } else {
                    ("different", "")
                };
                r.findings.push(Finding { doc: "PFD".into(), at: format!("stream {number} on {on}"), kind: "PFD".into(), tag: tag.clone(), field: label.into(), pid: crate::sync::show(lv, q, us), other: crate::sync::show(sv, q, us), status: status.into(), note: note.into(), obj: l });
            }
        }
        for t in crate::sync::todo(p).into_iter().filter(|t| t.kind == "pfd") {
            let tag = p.obj(t.obj).map(|o| o.tag.clone()).unwrap_or_default();
            let (pid, other, note) = if t.key == "develop" { (String::new(), tag.clone(), "On the PFD, on no P&ID.") } else { (tag.clone(), String::new(), "On a P&ID, on no PFD.") };
            r.findings.push(Finding { doc: "PFD".into(), at: String::new(), kind: "PFD".into(), tag, field: "the equipment".into(), pid, other, status: "missing".into(), note: note.into(), obj: t.obj });
        }
    }
    if r.docs.is_empty() {
        return Err("Choose a line list, instrument index or equipment list, or the PFD, to compare the P&ID with.".into());
    }
    let rank = |s: &str| STATUSES.iter().position(|x| *x == s).unwrap_or(9);
    r.findings.sort_by(|a, b| (rank(&a.status), &a.doc, &a.kind, &a.tag, &a.field).cmp(&(rank(&b.status), &b.doc, &b.kind, &b.tag, &b.field)));
    for f in &r.findings {
        match f.status.as_str() {
            "same" => r.same += 1,
            "different" => r.different += 1,
            "missing" => r.missing += 1,
            _ => r.unknown += 1,
        }
    }
    Ok(r)
}

/// The review as a workbook: a summary by document and kind, then every finding (filtered, the
/// headers frozen). Text from the documents is written as text, never as a formula.
pub fn xlsx(p: &Project, r: &Review) -> Result<Vec<u8>, String> {
    use rust_xlsxwriter::{Color, Format, Workbook};
    let e = |x: rust_xlsxwriter::XlsxError| x.to_string();
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    let title = Format::new().set_bold().set_font_size(14);
    let fill = |s: &str| match s {
        "different" => Format::new().set_background_color(Color::RGB(0xF8D7DA)),
        "missing" => Format::new().set_background_color(Color::RGB(0xFFF3CD)),
        "unknown" => Format::new().set_background_color(Color::RGB(0xE2E3E5)),
        _ => Format::new().set_background_color(Color::RGB(0xD4EDDA)),
    };
    {
        let ws = wb.add_worksheet();
        ws.set_name("Summary").map_err(e)?;
        ws.write_string_with_format(0, 0, format!("{}: the P&ID against its documents", crate::clip(&p.name, 120)), &title).map_err(e)?;
        ws.write_string(1, 0, "Each value is the same in both, different, missing on one side, or unknown (a placeholder, or a value that cannot be read or compared). A review aid: the engineer decides which document is right.").map_err(e)?;
        for (c, h) in ["Document", "Compared", "Different", "Missing", "Unknown", "Same"].iter().enumerate() {
            ws.write_string_with_format(3, c as u16, *h, &bold).map_err(e)?;
        }
        let mut groups: Vec<(String, String)> = vec![];
        for f in &r.findings {
            let g = (f.doc.clone(), f.kind.clone());
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
        groups.sort();
        let mut row = 4;
        for (doc, kind) in &groups {
            let n = |s: &str| r.findings.iter().filter(|f| &f.doc == doc && &f.kind == kind && f.status == s).count() as f64;
            ws.write_string(row, 0, doc.as_str()).map_err(e)?;
            ws.write_string(row, 1, kind.as_str()).map_err(e)?;
            for (c, s) in ["different", "missing", "unknown", "same"].iter().enumerate() {
                ws.write_number(row, 2 + c as u16, n(s)).map_err(e)?;
            }
            row += 1;
        }
        ws.write_string_with_format(row, 0, "All", &bold).map_err(e)?;
        for (c, n) in [r.different, r.missing, r.unknown, r.same].iter().enumerate() {
            ws.write_number_with_format(row, 2 + c as u16, *n as f64, &bold).map_err(e)?;
        }
        ws.set_column_width(0, 40).map_err(e)?;
        ws.set_column_width(1, 18).map_err(e)?;
    }
    let ws = wb.add_worksheet();
    ws.set_name("Review").map_err(e)?;
    let heads = ["Status", "Document", "Where", "Kind", "Tag or line", "Field", "On the P&ID", "In the document", "Note"];
    for (c, h) in heads.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &bold).map_err(e)?;
    }
    for (i, f) in r.findings.iter().enumerate().take(1_000_000) {
        let row = 1 + i as u32;
        ws.write_string_with_format(row, 0, f.status.as_str(), &fill(&f.status)).map_err(e)?;
        for (c, v) in [&f.doc, &f.at, &f.kind, &f.tag, &f.field, &f.pid, &f.other, &f.note].iter().enumerate() {
            ws.write_string(row, 1 + c as u16, crate::clip(v, 2000)).map_err(e)?;
        }
    }
    ws.set_freeze_panes(1, 0).map_err(e)?;
    ws.autofilter(0, 0, r.findings.len() as u32, heads.len() as u16 - 1).map_err(e)?;
    for (c, w) in [11, 28, 22, 16, 18, 22, 22, 22, 40].iter().enumerate() {
        ws.set_column_width(c as u16, *w as f64).map_err(e)?;
    }
    wb.save_to_buffer().map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Doc, Op};
    use crate::model::Val;

    fn book(rows: &[[&str; 3]]) -> Vec<u8> {
        let mut wb = rust_xlsxwriter::Workbook::new();
        let ws = wb.add_worksheet();
        ws.set_name("Instrument Index").unwrap();
        ws.write_string(0, 0, "INSTRUMENT INDEX").unwrap();
        for (c, h) in ["Item", "Tag No.", "Service", "Range"].iter().enumerate() {
            ws.write_string(2, c as u16, *h).unwrap();
        }
        for (k, r) in rows.iter().enumerate() {
            ws.write_string(3 + k as u32, 0, (k + 1).to_string()).unwrap();
            ws.write_string(3 + k as u32, 1, r[0]).unwrap();
            ws.write_string(3 + k as u32, 2, r[1]).unwrap();
            ws.write_string(3 + k as u32, 3, r[2]).unwrap();
        }
        wb.save_to_buffer().unwrap()
    }

    #[test]
    fn columns_are_named_as_in_a_spreadsheet() {
        assert_eq!([col_name(0), col_name(25), col_name(26), col_name(27), col_name(701), col_name(702)], ["A", "Z", "AA", "AB", "ZZ", "AAA"]);
    }

    /// Each outcome with its cell: same, different, a placeholder unknown, a row not on the P&ID,
    /// an instrument not in the list; the workbook written and read back; nothing changed.
    #[test]
    fn the_pid_is_compared_with_an_instrument_index() {
        let mut d = Doc::new(crate::examples::get("pump").unwrap());
        let tags: Vec<(u32, String)> = d.p.items.iter().filter(|i| crate::symbols::get(&i.sym).is_some_and(|s| s.cat.instrument())).map(|i| (i.obj, d.p.tag_of(i).to_string())).filter(|t| !t.1.is_empty()).collect();
        assert!(tags.len() >= 3, "{tags:?}");
        let key = |o: u32, p: &Project| if p.obj(o).is_some_and(|x| crate::clientlist::attr(p, &x.class, "function").is_some()) { "function" } else { "service" };
        for (o, _) in &tags[..2] {
            let k = key(*o, &d.p);
            d.apply(Op::SetData { ids: vec![*o], key: k.into(), val: Some(Val::Text("Pump discharge".into())) }).unwrap();
        }
        let before = d.p.clone();
        let wb = book(&[[&tags[0].1, "pump discharge", "TBA"], [&tags[1].1, "Tank outlet", ""], ["ZZ-999", "Not drawn", ""]]);
        let r = review(&d.p, &[("index.xlsx".into(), wb)], false).unwrap();
        assert_eq!(d.p, before, "a review changes nothing");
        let f = |tag: &str, field: &str| r.findings.iter().find(|x| x.tag == tag && (field.is_empty() || x.field.to_lowercase().contains(field) || (field == "serv" && x.field == "Function"))).unwrap_or_else(|| panic!("{tag}: {:#?}", r.findings)).clone();
        let same = f(&tags[0].1, "serv");
        assert_eq!((same.status.as_str(), same.at.as_str(), same.doc.as_str()), ("same", "Instrument Index!C4", "index.xlsx"), "{same:?}");
        let diff = f(&tags[1].1, "serv");
        assert_eq!((diff.status.as_str(), diff.pid.as_str(), diff.other.as_str(), diff.at.as_str()), ("different", "Pump discharge", "Tank outlet", "Instrument Index!C5"));
        let tba = f(&tags[0].1, "range");
        assert_eq!((tba.status.as_str(), tba.at.as_str()), ("unknown", "Instrument Index!D4"), "{tba:?}");
        let gone = f("ZZ-999", "");
        assert_eq!((gone.status.as_str(), gone.at.as_str()), ("missing", "Instrument Index!B6"), "{gone:?}");
        assert!(r.findings.iter().any(|x| x.tag == tags[2].1 && x.status == "missing" && x.note.contains("not in the list")));
        assert_eq!(r.findings[0].status, "different", "the most to look at first");
        assert_eq!(r.same + r.different + r.missing + r.unknown, r.findings.len());
        // The workbook: the summary and every finding, read back.
        let x = xlsx(&d.p, &r).unwrap();
        let back = crate::import::read(&x).unwrap();
        let rev = &back.iter().find(|s| s.0 == "Review").unwrap().1;
        assert_eq!(rev.len(), r.findings.len() + 1);
        assert!(rev.iter().any(|row| row.first().is_some_and(|s| s == "different") && row.iter().any(|c| c == "Tank outlet")));
        assert!(back.iter().any(|s| s.0 == "Summary"));
        // Hostile: no documents, a file that is not a workbook.
        assert!(review(&d.p, &[], false).is_err());
        assert!(review(&d.p, &[("x.xlsx".into(), b"not a workbook".to_vec())], false).is_err());
    }

    /// The PFD: a stream's pressure changed is different, the rest the same.
    #[test]
    fn the_pid_is_compared_with_its_pfd() {
        let mut d = Doc::new(crate::examples::get("pfd").unwrap());
        let pfd = d.p.sheets[0].id;
        d.apply(Op::Develop { sheet: pfd }).unwrap();
        let r = review(&d.p, &[], true).unwrap();
        assert!(r.same > 5 && r.different == 0, "{:#?}", r.findings.iter().filter(|f| f.status != "same").collect::<Vec<_>>());
        let (_, s) = crate::sync::pairs(&d.p).into_iter().find(|(_, s)| d.p.data_of(*s).get("number").map(|v| v.text()) == Some("2".into())).unwrap();
        d.apply(Op::SetData { ids: vec![s], key: "press".into(), val: Some(Val::Num(13e5)) }).unwrap();
        let r = review(&d.p, &[], true).unwrap();
        let f = r.findings.iter().find(|f| f.status == "different").unwrap();
        assert!(f.field == "operating pressure" && f.other == "13 bar" && f.at.starts_with("stream 2 on "), "{f:?}");
    }
}
