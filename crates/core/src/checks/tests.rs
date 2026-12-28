//! One passing and one failing case for every rule.
use super::*;
use crate::doc::{Doc, Op};
use crate::model::{Item, Line, Val};

pub struct B {
    pub d: Doc,
}

impl B {
    pub fn new() -> Self {
        Self { d: Doc::new(Project::new()) }
    }
    pub fn sheet(&self) -> u32 {
        self.d.p.sheets[0].id
    }
    pub fn item(&mut self, sym: &str, x: f64, y: f64) -> u32 {
        let sheet = self.sheet();
        self.d.apply(Op::AddItem { item: Item { sheet, sym: sym.into(), x, y, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0]
    }
    pub fn tag(&mut self, id: u32, t: &str) {
        self.d.apply(Op::SetTag { id, tag: t.into() }).unwrap();
    }
    pub fn line(&mut self, a: (u32, u8), b: (u32, u8)) -> u32 {
        let sheet = self.sheet();
        self.d.apply(Op::AddLine { line: Line { sheet, a: End::Port { item: a.0, port: a.1 }, b: End::Port { item: b.0, port: b.1 }, ..Line::default() } }).unwrap()[0]
    }
    pub fn set(&mut self, ids: &[u32], k: &str, v: Val) {
        self.d.apply(Op::SetData { ids: ids.to_vec(), key: k.into(), val: Some(v) }).unwrap();
    }
    /// Full line data so rule 6 stays quiet.
    pub fn spec(&mut self, ids: &[u32], size: &str, class: &str) {
        for (k, v) in [("size", size), ("fluid", "P"), ("class", class)] {
            self.set(ids, k, Val::Text(v.into()));
        }
    }
    pub fn issues(&self) -> Vec<Issue> {
        let net = Net::new(&self.d.p);
        let hyd = crate::hydraulics::all(&self.d.p, &net);
        run(&self.d.p, &net, &hyd)
    }
    pub fn has(&self, rule: u8) -> bool {
        self.issues().iter().any(|i| i.rule == rule)
    }
}

/// Two vessels joined through an in-line item: (v1, item, v2, line in, line out).
fn through(sym: &str) -> (B, u32, u32, u32) {
    let mut b = B::new();
    let v1 = b.item("vvessel", 50.0, 100.0);
    let it = b.item(sym, 150.0, 108.0);
    let v2 = b.item("vvessel", 250.0, 100.0);
    let l1 = b.line((v1, 5), (it, 0));
    let l2 = b.line((it, 1), (v2, 3));
    b.spec(&[l1], "3", "A1A");
    b.spec(&[l2], "3", "A1A");
    (b, it, l1, l2)
}

#[test]
fn r1_duplicate_tags_and_numbers() {
    let mut b = B::new();
    let a = b.item("vvessel", 50.0, 100.0);
    let c = b.item("vvessel", 150.0, 100.0);
    assert!(!b.has(1));
    b.tag(c, "V-101");
    assert!(b.has(1));
    b.tag(c, "V-102");
    // Two separate lines with the same number.
    let x = b.item("vvessel", 250.0, 100.0);
    let l1 = b.line((a, 5), (c, 3));
    let l2 = b.line((c, 5), (x, 3));
    b.spec(&[l1, l2], "3", "A1A");
    assert!(!b.has(1), "different sequence numbers");
    b.set(&[l2], "seq", Val::Text(crate::model::Val::text(&b.d.p.data_of(b.d.p.line(l1).unwrap().obj)["seq"])));
    assert!(b.has(1));
}

#[test]
fn r2_open_ends() {
    let (mut b, it, l1, _) = through("gate");
    assert!(!b.has(2));
    let sheet = b.sheet();
    b.d.apply(Op::AddLine { line: Line { sheet, a: End::Port { item: it, port: 0 }, b: End::Free { x: 150.0, y: 150.0 }, ..Line::default() } }).unwrap();
    assert!(b.has(2));
    // A valve with one side joined is an open end too; a drain is not.
    let (mut b2, gv, l, _) = through("gate");
    b2.d.apply(Op::Delete { ids: vec![l], keep: false }).unwrap();
    assert!(b2.issues().iter().any(|i| i.rule == 2 && i.ids == vec![gv]));
    let _ = l1;
}

#[test]
fn r3_offpage_partners() {
    let mut b = B::new();
    let a = b.item("offpage", 300.0, 100.0);
    assert!(b.has(3));
    let s2 = b.d.apply(Op::AddSheet { sheet: crate::model::Sheet::default() }).unwrap()[0];
    let c = b.d.apply(Op::AddItem { item: Item { sheet: s2, sym: "offpage".into(), x: 50.0, y: 100.0, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
    b.d.apply(Op::Link { a, b: c }).unwrap();
    // 0.11.31: an unpaired connector says why, from the words it carries.
    let words = |b: &mut B, id: u32, w: &str| { let o = b.d.p.item(id).unwrap().obj; b.set(&[o], "to_text", Val::Text(w.into())); };
    let mut q = B::new();
    q.d.p.sheets[0].number = "PID-0001".into();
    let x = q.item("offpage", 300.0, 100.0);
    words(&mut q, x, "TO PID-0009");
    assert!(q.issues().iter().any(|i| i.rule == 3 && i.msg.contains("names no sheet")), "{:?}", q.issues());
    let t2 = q.d.apply(Op::AddSheet { sheet: crate::model::Sheet { number: "PID-0002".into(), ..crate::model::Sheet::default() } }).unwrap()[0];
    let y1 = q.d.apply(Op::AddItem { item: Item { sheet: t2, sym: "offpage".into(), x: 50.0, y: 100.0, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
    let y2 = q.d.apply(Op::AddItem { item: Item { sheet: t2, sym: "offpage".into(), x: 50.0, y: 150.0, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
    words(&mut q, x, "TO PID-0002");
    assert!(q.issues().iter().any(|i| i.rule == 3 && i.ids == vec![x] && i.msg.contains("no connector on PID-0002 names this sheet back")), "{:?}", q.issues());
    words(&mut q, y1, "FROM PID-0001");
    words(&mut q, y2, "FROM PID-0001");
    assert!(q.issues().iter().any(|i| i.rule == 3 && i.ids == vec![x] && i.msg.contains("2 connectors on PID-0002 name this sheet")), "{:?}", q.issues());
    // 0.11.28: paired, but no line at either end: each says so.
    let none: Vec<Issue> = b.issues().into_iter().filter(|i| i.rule == 3).collect();
    assert!(none.len() == 2 && none.iter().all(|i| i.msg.contains("no line on its sheet")), "{none:?}");
    // Lines on both sides with different numbers.
    let v = b.item("vvessel", 100.0, 100.0);
    let l1 = b.line((v, 5), (a, 0));
    let w = b.d.apply(Op::AddItem { item: Item { sheet: s2, sym: "vvessel".into(), x: 200.0, y: 100.0, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
    let l2 = b.d.apply(Op::AddLine { line: Line { sheet: s2, a: End::Port { item: c, port: 0 }, b: End::Port { item: w, port: 3 }, ..Line::default() } }).unwrap()[0];
    b.spec(&[l1, l2], "3", "A1A");
    // The line on the other sheet continues the same line number: one object, one run.
    let net = Net::new(&b.d.p);
    assert_eq!(net.run_of[&l1], net.run_of[&l2]);
    assert!(!b.has(3));
    // Given a number of its own, the partners disagree.
    b.d.apply(Op::NewLineObject { line: l2 }).unwrap();
    b.set(&[l2], "seq", Val::Text("9999".into()));
    assert!(b.has(3), "{:?}", b.issues());
}

#[test]
fn r4_size_change_needs_a_reducer() {
    let (mut b, _, _, l2) = through("gate");
    assert!(!b.has(4));
    b.d.apply(Op::NewLineObject { line: l2 }).unwrap();
    b.set(&[l2], "size", Val::Text("4".into()));
    assert!(b.has(4));
    let (mut r, _, _, l2) = through("reducer_con");
    r.d.apply(Op::NewLineObject { line: l2 }).unwrap();
    r.set(&[l2], "size", Val::Text("4".into()));
    assert!(!r.has(4));
}

#[test]
fn r5_class_change_needs_a_spec_break() {
    let (mut b, _, _, l2) = through("gate");
    b.d.apply(Op::NewLineObject { line: l2 }).unwrap();
    b.set(&[l2], "class", Val::Text("B1A".into()));
    assert!(b.has(5));
    let (mut s, _, _, l2) = through("specbreak");
    s.d.apply(Op::NewLineObject { line: l2 }).unwrap();
    s.set(&[l2], "class", Val::Text("B1A".into()));
    assert!(!s.has(5));
}

#[test]
fn r6_missing_tags_and_line_data() {
    let (mut b, gv, l1, _) = through("gate");
    assert!(!b.has(6));
    b.tag(gv, "");
    assert!(b.has(6));
    let (mut c, _, l, _) = through("gate");
    c.d.apply(Op::SetData { ids: vec![l], key: "class".into(), val: None }).unwrap();
    assert!(c.issues().iter().any(|i| i.rule == 6 && i.msg.contains("pipe class")));
    let _ = l1;
}

#[test]
fn r7_flow_arrows_against_each_other() {
    let (mut b, _, _, l2) = through("gate");
    assert!(!b.has(7));
    let l = b.d.p.line(l2).unwrap().clone();
    b.d.apply(Op::SetLine { line: Line { flip: true, ..l } }).unwrap();
    assert!(b.has(7));
}

#[test]
fn r8_pump_discharge_check_valve() {
    let mut b = B::new();
    let pmp = b.item("pump_cent", 50.0, 100.0);
    let v = b.item("vvessel", 250.0, 100.0);
    let l = b.line((pmp, 1), (v, 3));
    assert!(b.has(8));
    let sheet = b.sheet();
    b.d.apply(Op::AddItem { item: Item { sheet, sym: "check".into(), x: 150.0, y: 94.0, ..Item::default() }, on: Some(l), tag: String::new(), obj: None }).unwrap();
    assert!(!b.has(8), "{:?}", b.issues());
}

#[test]
fn r8_a_check_valve_fitted_the_wrong_way_round() {
    let mut b = B::new();
    let pmp = b.item("pump_cent", 50.0, 100.0);
    let cv = b.item("check", 150.0, 94.0);
    let v = b.item("vvessel", 250.0, 100.0);
    // The pump reaches the check valve's outlet.
    b.line((pmp, 1), (cv, 1));
    b.line((cv, 0), (v, 3));
    let i = b.issues().into_iter().find(|i| i.rule == 8).expect("rule 8");
    assert!(i.msg.contains("wrong way round") && i.ids.contains(&cv), "{i:?}");
    // Turned round, it passes.
    b.d.apply(Op::TurnRound { id: cv }).unwrap();
    assert!(!b.has(8), "{:?}", b.issues());
    assert!(b.d.p.item(cv).unwrap().flip);
}

#[test]
fn r9_relief_path() {
    let mut b = B::new();
    let v = b.item("vvessel", 100.0, 100.0);
    assert!(b.has(9));
    let s = b.item("psv", 100.0, 60.0);
    b.line((v, 0), (s, 0));
    assert!(!b.has(9));
    let mut c = B::new();
    let v = c.item("hdrum", 100.0, 100.0);
    c.set(&[v], "relief", Val::Text("PSV-201 on the overhead line".into()));
    assert!(!c.has(9));
    // 0.11.27: a safety valve behind a normally closed valve is no relief path; open, it is.
    let mut d = B::new();
    let v = d.item("vvessel", 100.0, 100.0);
    let g = d.item("gate", 100.0, 70.0);
    let s = d.item("psv", 100.0, 40.0);
    d.line((v, 0), (g, 0));
    d.line((g, 1), (s, 0));
    d.set(&[d.d.p.item(g).unwrap().obj], "position", Val::Text("NC".into()));
    let i = d.issues().into_iter().find(|i| i.rule == 9).expect("closed valve: no relief");
    assert!(i.msg.contains("behind a normally or locked closed valve"), "{}", i.msg);
    d.set(&[d.d.p.item(g).unwrap().obj], "position", Val::Text("LO".into()));
    assert!(!d.has(9), "locked open: relieved");
    // An open vent relieves a tank, not a pressure vessel (unless designed at most 0.5 bar g).
    for (sym, design, relieved) in [("tank_flat", None, true), ("vvessel", None, false), ("vvessel", Some(30_000.0), true), ("vvessel", Some(10e5), false)] {
        let mut e = B::new();
        let t = e.item(sym, 100.0, 100.0);
        let vent = e.item("vent", 100.0, 40.0);
        e.line((t, 0), (vent, 0));
        if let Some(dp) = design {
            e.set(&[e.d.p.item(t).unwrap().obj], "design_p", Val::Num(dp));
        }
        assert_eq!(!e.has(9), relieved, "{sym} {design:?}");
    }
}

#[test]
fn r10_control_valve_isolation() {
    let (mut b, cv, l1, l2) = through("cv_pneu");
    assert!(b.has(10));
    let sheet = b.sheet();
    for (l, x) in [(l1, 110.0), (l2, 190.0)] {
        b.d.apply(Op::AddItem { item: Item { sheet, sym: "gate".into(), x, y: 108.0, ..Item::default() }, on: Some(l), tag: String::new(), obj: None }).unwrap();
    }
    assert!(!b.issues().iter().any(|i| i.rule == 10 && i.ids == vec![cv]), "{:?}", b.issues());
}

#[test]
fn r11_controller_loop() {
    let mut b = B::new();
    let c = b.item("inst_dcs", 100.0, 50.0);
    b.tag(c, "LIC-101");
    assert!(b.has(11));
    let t = b.item("inst_field", 80.0, 50.0);
    b.tag(t, "LT-101");
    assert!(b.has(11), "no final element yet");
    let v = b.item("cv_pneu", 120.0, 100.0);
    b.tag(v, "LV-101");
    assert!(!b.has(11));
    // 0.11.28: the same number is not enough: a flow transmitter and valve are not a pressure
    // controller's loop; with a unit prefix, the unit counts too.
    let mut b = B::new();
    let c = b.item("inst_dcs", 100.0, 50.0);
    b.tag(c, "PIC-101");
    let t = b.item("inst_field", 80.0, 50.0);
    b.tag(t, "FT-101");
    let v = b.item("cv_pneu", 120.0, 100.0);
    b.tag(v, "FV-101");
    let i = b.issues().into_iter().find(|i| i.rule == 11).expect("not its loop");
    assert!(i.msg.contains("measurement or final element"), "{}", i.msg);
    b.tag(t, "PT-101");
    b.tag(v, "PV-101");
    assert!(!b.has(11));
    b.tag(c, "210-PIC-101");
    assert!(b.has(11), "unit 210's PIC-101 is another loop than PT-101");
    b.tag(t, "210-PT-101");
    b.tag(v, "210-PV-101");
    assert!(!b.has(11));
}

#[test]
fn loops_are_read_with_their_unit_and_zeros() {
    use crate::tags::loop_of;
    let l = |t: &str| loop_of(t);
    assert_eq!(l("LIC-101"), ("LIC".into(), "101".into()));
    assert_eq!(l("PT-101A"), ("PT".into(), "101".into()));
    assert_eq!(l("PT-0101"), ("PT".into(), "0101".into()), "not the same loop as PT-101");
    assert_eq!(l("210-PIC-101"), ("PIC".into(), "210-101".into()));
    assert_eq!(l("10 FT 001"), ("FT".into(), "10-001".into()));
    assert_eq!(l("FT101"), ("FT".into(), "101".into()));
    assert_eq!(l("LIC"), ("LIC".into(), String::new()));
    assert_eq!(l(""), (String::new(), String::new()));
}

#[test]
fn r12_letters_match_the_symbol() {
    let mut b = B::new();
    let v = b.item("cv_pneu", 120.0, 100.0);
    b.tag(v, "LV-101");
    assert!(!b.has(12));
    b.tag(v, "LT-101");
    assert!(b.has(12));
    let f = b.item("orifice", 50.0, 50.0);
    b.tag(v, "LV-101");
    b.tag(f, "FE-102");
    b.set(&[f], "loop", Val::Text("103".into()));
    assert!(b.has(12));
}

#[test]
fn r13_hydraulic_limits() {
    let (mut b, _, l1, l2) = through("gate");
    let ids = [l1, l2];
    b.set(&ids, "density", Val::Num(1000.0));
    b.set(&ids, "viscosity", Val::Num(1e-3));
    b.set(&ids, "flow", Val::Num(30.0 / 3600.0));
    assert!(!b.has(13), "1.75 m/s in 3\" is fine");
    b.set(&ids, "flow", Val::Num(80.0 / 3600.0));
    assert!(b.has(13), "4.7 m/s is too fast");
    // 0.11.27: no length, no total drop (said); a line with a flow that cannot be calculated
    // is a note saying why, not a blank.
    let net = Net::new(&b.d.p);
    let h = crate::hydraulics::all(&b.d.p, &net).into_iter().flatten().next().unwrap();
    assert!(h.notes.iter().any(|n| n.contains("No length")));
    b.set(&ids, "flow", Val::Num(30.0 / 3600.0));
    b.d.apply(Op::SetData { ids: ids.to_vec(), key: "viscosity".into(), val: None }).unwrap();
    let i = b.issues().into_iter().find(|i| i.rule == 13).expect("not calculated");
    assert!(i.level == NOTE && i.msg.contains("needs a viscosity"), "{i:?}");
    b.set(&ids, "viscosity", Val::Num(1e-3));
    b.set(&ids, "phase", Val::Text("Two-phase".into()));
    assert!(b.issues().iter().any(|i| i.rule == 13 && i.msg.contains("two-phase")));
    // Gas: incompressible, said; a drop large beside the pressure, said louder.
    b.set(&ids, "phase", Val::Text("Gas".into()));
    b.set(&ids, "density", Val::Num(5.0));
    b.set(&ids, "viscosity", Val::Num(1.2e-5));
    b.set(&ids, "flow", Val::Num(0.15));
    b.set(&ids, "length", Val::Num(2000.0));
    b.set(&ids, "oper_p", Val::Num(1e5));
    let net = Net::new(&b.d.p);
    let h = crate::hydraulics::all(&b.d.p, &net).into_iter().flatten().next().unwrap();
    assert!(h.notes.iter().any(|n| n.contains("incompressible")) && h.notes.iter().any(|n| n.contains("compressible flow")), "{:?} dp {}", h.notes, h.dp);
}

#[test]
fn rules_switch_off() {
    let mut b = B::new();
    b.item("vvessel", 100.0, 100.0);
    assert!(b.has(9));
    let mut s = b.d.p.settings.clone();
    s.off.push(9);
    b.d.apply(Op::SetSettings { settings: Box::new(s) }).unwrap();
    assert!(!b.has(9));
}

#[test]
fn r6_required_class_attributes() {
    let mut b = B::new();
    let pm = b.item("pump_cent", 50.0, 100.0);
    assert!(!b.has(6));
    let mut s = b.d.p.settings.clone();
    s.user_attrs.push(crate::classes::UserAttr { class: "Pump".into(), attr: crate::classes::Attr { key: "seal_plan".into(), label: "Seal plan".into(), required: true, ..Default::default() } });
    b.d.apply(Op::SetSettings { settings: Box::new(s) }).unwrap();
    assert!(b.issues().iter().any(|i| i.rule == 6 && i.msg.contains("seal plan")));
    b.set(&[pm], "seal_plan", Val::Text("53B".into()));
    assert!(!b.has(6));
}

/// 0.11.28: a valve on no line at all is an error (it was passed: only one side joined was).
#[test]
fn r2_inline_item_on_no_line() {
    let mut b = B::new();
    let g = b.item("gate", 100.0, 100.0);
    assert!(b.issues().iter().any(|i| i.rule == 2 && i.ids == vec![g] && i.msg.contains("joined to nothing")));
    let (b2, gv, _, _) = through("gate");
    assert!(!b2.issues().iter().any(|i| i.rule == 2 && i.ids == vec![gv]), "joined both sides: fine");
}

/// 0.11.28: a typed line number does not stand for the line's size and class.
#[test]
fn r6_typed_number_still_needs_size_and_class() {
    let mut b = B::new();
    let v1 = b.item("vvessel", 50.0, 100.0);
    let v2 = b.item("vvessel", 250.0, 100.0);
    let l = b.line((v1, 5), (v2, 3));
    b.set(&[l], "number", Val::Text("3\"-P-1003-A1A".into()));
    let i = b.issues().into_iter().find(|i| i.rule == 6 && i.ids.contains(&l)).expect("size and class missing");
    assert!(i.msg.contains("size") && i.msg.contains("class") && !i.msg.contains("sequence") && !i.msg.contains("fluid"), "{}", i.msg);
    b.set(&[l], "size", Val::Text("3".into()));
    b.set(&[l], "class", Val::Text("A1A".into()));
    assert!(!b.issues().iter().any(|i| i.rule == 6 && i.ids.contains(&l)), "{:?}", b.issues());
}


/// 0.11.28: one line number drawn in two pieces that do not meet is a warning; joined through
/// a valve, it is one line.
#[test]
fn r1_line_number_in_pieces_that_do_not_meet() {
    let (mut b, _, l1, l2) = through("gate");
    assert!(!b.issues().iter().any(|i| i.rule == 1), "through a valve: one line");
    let v3 = b.item("vvessel", 50.0, 300.0);
    let v4 = b.item("vvessel", 250.0, 300.0);
    let l3 = b.line((v3, 5), (v4, 3));
    let o = b.d.p.line(l1).unwrap().obj;
    b.d.p.lines.iter_mut().find(|l| l.id == l3).unwrap().obj = o;
    let net = Net::new(&b.d.p);
    assert_eq!(net.islands(net.run_of[&l1]).len(), 2);
    let i = b.issues().into_iter().find(|i| i.rule == 1).expect("two pieces");
    assert!(i.msg.contains("2 pieces that do not meet") && i.ids.contains(&l3) && i.ids.contains(&l2), "{i:?}");
}
