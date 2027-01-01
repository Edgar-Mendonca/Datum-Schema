//! The live checks (brief §2.4): one function per rule, each returning issues with a level, a short
//! reason, the things it is about and where they are. Rules switched off in the project's settings
//! are skipped.

use crate::graph::{end_pt, Net};
use crate::hydraulics::Hyd;
use crate::model::{End, Item, Line, Project, STREAM_CLASS};
use crate::symbols::{self, Cat};
use crate::tags;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A problem the engineer has accepted, with a reason: kept for audit. It applies while the check
/// still says exactly the same about the same things, and (0.11.28) while those things are as they
/// were when it was accepted: a change to their data or symbol opens it again.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Accepted {
    pub rule: u8,
    pub ids: Vec<u32>,
    pub msg: String,
    pub reason: String,
    pub by: String,
    pub date: String,
    /// What the problem's things were when it was accepted (`fingerprint`); empty for one
    /// accepted before 0.11.28, which applies on its message alone.
    pub inputs: String,
}

impl Accepted {
    /// The same problem: rule, message and things.
    pub fn matches(&self, i: &Issue) -> bool {
        let (mut a, mut b) = (self.ids.clone(), i.ids.clone());
        a.sort_unstable();
        b.sort_unstable();
        self.rule == i.rule && self.msg == i.msg && a == b
    }
    /// The same problem about things that have not changed since it was accepted.
    pub fn applies(&self, p: &Project, i: &Issue) -> bool {
        self.matches(i) && (self.inputs.is_empty() || self.inputs == fingerprint(p, &self.ids))
    }
}

/// What a problem's symbols and lines are now: their objects' tags, classes and data, the
/// symbols and the line types, as a short hash. A change to any of them changes it.
pub fn fingerprint(p: &Project, ids: &[u32]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    for id in ids {
        let obj = if let Some(it) = p.item(id) {
            it.sym.hash(&mut h);
            it.obj
        } else if let Some(l) = p.line(id) {
            format!("{:?}", l.kind).hash(&mut h);
            l.obj
        } else {
            id.hash(&mut h);
            continue;
        };
        if let Some(o) = p.obj(obj) {
            (&o.tag, &o.class).hash(&mut h);
            serde_json::to_string(&o.data).unwrap_or_default().hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}

/// Keeps the accepted problems sound: a reason each, text clipped, at most 5000, one per problem.
pub fn normalize_accepted(v: &mut Vec<Accepted>) {
    v.retain(|a| !a.reason.trim().is_empty() && !a.msg.is_empty());
    for a in v.iter_mut() {
        a.reason = crate::clip(a.reason.trim(), 1000);
        a.msg = crate::clip(&a.msg, 1000);
        a.by = crate::clip(&a.by, 100);
        a.date = crate::clip(&a.date, 40);
        a.ids.sort_unstable();
        a.ids.dedup();
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|a| seen.insert((a.rule, a.ids.clone(), a.msg.clone())));
    if v.len() > 5000 {
        let n = v.len() - 5000;
        v.drain(..n);
    }
}

/// The audit list of accepted problems, each with whether it still applies.
pub fn accepted_list(p: &Project) -> crate::lists::List {
    use crate::lists::{Col, List, Row};
    let net = Net::new(p);
    let hyd = crate::hydraulics::all(p, &net);
    let now = run(p, &net, &hyd);
    let col = |k: &str, l: &str| Col { key: k.into(), label: l.into(), q: "", edit: false, num: false };
    let cols = vec![col("rule", "Rule"), col("msg", "Problem"), col("reason", "Reason"), col("by", "By"), col("date", "Date"), col("now", "Now")];
    let rows = p
        .settings
        .accepted
        .iter()
        .map(|a| {
            let state = if now.iter().any(|i| a.applies(p, i)) {
                "Accepted"
            } else if now.iter().any(|i| i.rule == a.rule && i.ids.iter().any(|x| a.ids.contains(x))) {
                "Changed: check it again"
            } else {
                "No longer raised"
            };
            let sheet = a.ids.iter().find_map(|i| p.item(*i).map(|x| x.sheet).or_else(|| p.line(*i).map(|x| x.sheet))).unwrap_or(0);
            Row { ids: a.ids.clone(), sheet, cells: vec![a.rule.to_string(), a.msg.clone(), a.reason.clone(), a.by.clone(), a.date.clone(), state.into()], status: (state != "Accepted").then_some(1) }
        })
        .collect();
    List { kind: "accepted".into(), title: "Accepted problems".into(), cols, rows, heads: vec![] }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Issue {
    pub rule: u8,
    pub level: &'static str,
    pub msg: String,
    pub ids: Vec<u32>,
    pub sheet: u32,
    pub at: [f64; 2],
}

/// The number of rules.
pub const RULES: u8 = 28;

/// Every rule: its number, what it finds and its level (0.11.28: the one list; the window's
/// Options › Checks, the help and the guide show it from the engine).
pub const RULE_LIST: [(u8, &str, &str); RULES as usize] = [
    (1, "Duplicate tag or duplicate line number in the project, or one line number drawn in pieces that do not meet", "error"),
    (2, "Line end not connected (open end), unless it ends at a battery limit, a drain or vent, or an off-page connector; an in-line item joined to nothing", "error"),
    (3, "Off-page connector without a matching partner, or partners that disagree on the line number, or a paired connector with no line", "error"),
    (4, "Size changes along a line without a reducer", "error"),
    (5, "Pipe class changes without a spec-break mark", "warning"),
    (6, "Line or item with a missing tag, number, size or class", "warning"),
    (7, "Flow arrows on one line point against each other", "warning"),
    (8, "Pump discharge without a check valve", "warning"),
    (9, "Vessel or exchanger shell without a relief path (a safety valve or a rupture disc not behind a normally or locked closed valve; an open vent or breather for a tank or a vessel designed for at most 0.5 bar g; or a note)", "warning"),
    (10, "Control valve without isolation valves (a bypass is optional)", "note"),
    (11, "Controller (xIC) without a measurement and a final element of its own variable in its loop (unit prefix and number as written)", "warning"),
    (12, "Instrument tag letters that do not match its symbol type or loop", "note"),
    (13, "Line velocity or pressure drop outside its limits; a line with a flow whose hydraulics cannot be calculated, and why (a note)", "warning"),
    (14, "Mass does not balance round an item on a process flow diagram (streams in and out)", "error"),
    (15, "Heat does not balance round an item on a process flow diagram (enthalpy flows and duty)", "warning"),
    (16, "A P&ID line's mass flow disagrees with the PFD stream it names, or names no stream", "warning"),
    (17, "A component does not balance round an item on a PFD, or a stream's composition does not add up to 1", "warning"),
    (18, "An instrument's range does not cover the operating value of its line", "warning"),
    (19, "Control valve without a fail position (FO, FC or FL)", "warning"),
    (20, "A loop whose wiring has been started has devices with wiring still missing", "note"),
    (21, "A line's pipe class is not one of the project's pipe specs", "warning"),
    (22, "A valve or fitting its line's pipe class does not allow at that size", "warning"),
    (23, "A line outside its pipe class's sizes, design pressure or design temperature", "warning"),
    (24, "A company rule (File › Options › Company rules) is not met", "set by the rule"),
    (25, "Instrument wiring that does not add up: an unknown junction box, cable or card, a shared or missing channel, a card of the wrong kind, a full cable or box", "error"),
    (26, "Insulation and heat tracing that do not add up: a traced line not insulated, insulation with no thickness, a hot (60 °C and over) or cold (0 °C and under) line with no insulation said", "warning"),
    (27, "Safety analysis: a protection the equipment's class needs (high or low pressure, level or temperature, flame failure, relief) that nothing on the drawing provides", "note"),
    (28, "A code on the drawing that the project's list of abbreviations does not have: a line's fluid code, pipe class or insulation code, an equipment tag prefix or an instrument's first letter (only for kinds the project has a list of)", "warning"),
];

const ERROR: &str = "error";
const WARNING: &str = "warning";
const NOTE: &str = "note";
/// A problem accepted with a reason (`Settings.accepted`).
pub const ACCEPTED: &str = "accepted";

fn name(p: &Project, it: &Item) -> String {
    let tag = p.tag_of(it);
    if tag.trim().is_empty() { symbols::get(&it.sym).map_or("a symbol", |s| s.name).to_lowercase() } else { tag.to_string() }
}
fn on_item(rule: u8, level: &'static str, it: &Item, msg: String) -> Issue {
    Issue { rule, level, msg, ids: vec![it.id], sheet: it.sheet, at: [it.x, it.y] }
}
fn mid(p: &Project, l: &Line) -> [f64; 2] {
    let (a, b) = (end_pt(p, &l.a), end_pt(p, &l.b));
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}
fn on_lines(rule: u8, level: &'static str, p: &Project, net: &Net, ids: &[u32], msg: String) -> Issue {
    let l = net.lines[&ids[0]];
    Issue { rule, level, msg, ids: ids.to_vec(), sheet: l.sheet, at: mid(p, l) }
}
fn text(p: &Project, l: &Line, k: &str) -> String {
    p.data_of(l.obj).get(k).map(|v| v.text().trim().to_string()).unwrap_or_default()
}
fn label(net: &Net, l: u32) -> String {
    let n = net.numbers.get(&l).cloned().unwrap_or_default();
    let stream = net.lines.get(&l).and_then(|x| net.p.obj(x.obj)).is_some_and(|o| o.class == STREAM_CLASS);
    match (n.is_empty(), stream) {
        (true, true) => "a stream".into(),
        (true, false) => "a line".into(),
        (false, true) => format!("stream {n}"),
        (false, false) => format!("line {n}"),
    }
}

/// The process lines joined at an in-line item's two process ports (or an off-page pair), with the
/// end of each line that is there. None unless there is exactly one line on each side.
fn sides(net: &Net, it: &Item) -> Option<[(u32, bool); 2]> {
    let s = symbols::get(&it.sym)?;
    let proc = |item: u32, port: u8| -> Vec<(u32, bool)> { net.on_port(item, port).iter().copied().filter(|x| net.lines[&x.0].kind.process()).collect() };
    let (a, b) = if s.inline {
        let ports: Vec<u8> = s.ports.iter().enumerate().filter(|(_, x)| !x.signal).map(|(k, _)| k as u8).collect();
        (proc(it.id, ports[0]), proc(it.id, ports[1]))
    } else if s.cat == Cat::Connector && it.link != 0 && it.id < it.link {
        (proc(it.id, 0), proc(it.link, 0))
    } else {
        return None;
    };
    (a.len() == 1 && b.len() == 1).then(|| [a[0], b[0]])
}

pub fn run(p: &Project, net: &Net, hyd: &[Option<Hyd>]) -> Vec<Issue> {
    let mut v = vec![];
    let on = |n: u8| p.rule_on(n);
    let sym = |it: &Item| symbols::get(&it.sym);
    // P&ID rules (valves, relief, isolation, sizes and classes) leave process flow diagrams alone.
    let pfd_sheets: std::collections::HashSet<u32> = p.sheets.iter().filter(|s| s.pfd).map(|s| s.id).collect();
    let pid = |it: &Item| !pfd_sheets.contains(&it.sheet);

    // 1. Duplicate tags and line numbers.
    if on(1) {
        // 0.11.28: one line number drawn in pieces that do not meet is two lines with one number
        // (its from, to and length would be wrong).
        for r in 0..net.runs.len() {
            let parts = net.islands(r);
            if parts.len() > 1 && p.obj(net.run_obj[r]).is_some_and(|o| o.class != STREAM_CLASS) {
                let lines = &net.runs[r];
                v.push(on_lines(1, WARNING, p, net, lines, format!("{} is drawn in {} pieces that do not meet: join them, or give each its own line number.", cap(&label(net, lines[0])), parts.len())));
            }
        }
        for (t, ids) in tags::duplicates(p) {
            let it = net.items[&ids[0]];
            v.push(Issue { rule: 1, level: ERROR, msg: format!("Tag {t} is used {} times.", ids.len()), ids, sheet: it.sheet, at: [it.x, it.y] });
        }
        let mut by_number: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (r, lines) in net.runs.iter().enumerate() {
            let n = net.numbers[&lines[0]].as_str();
            if !n.is_empty() && !n.contains('?') {
                by_number.entry(n).or_default().push(r);
            }
        }
        for (n, runs) in by_number.into_iter().filter(|x| x.1.len() > 1) {
            let ids: Vec<u32> = runs.iter().flat_map(|r| net.runs[*r].iter().copied()).collect();
            v.push(on_lines(1, ERROR, p, net, &ids, format!("Line number {n} is used by {} separate lines.", runs.len())));
        }
    }

    // 2. Open ends.
    if on(2) {
        for l in &p.lines {
            for e in [&l.a, &l.b] {
                if let End::Free { x, y } = e {
                    v.push(Issue { rule: 2, level: ERROR, msg: format!("{} has an open end: join it to a symbol, a line, a battery limit, a drain or vent, or an off-page connector.", cap(&label(net, l.id))), ids: vec![l.id], sheet: l.sheet, at: [*x, *y] });
                }
            }
        }
        for it in &p.items {
            let Some(s) = sym(it) else { continue };
            if !s.inline || s.terminal {
                continue;
            }
            let used: Vec<bool> = s.ports.iter().enumerate().filter(|(_, x)| !x.signal).map(|(k, _)| !net.on_port(it.id, k as u8).is_empty()).collect();
            let n = used.iter().filter(|u| **u).count();
            if n == 1 {
                v.push(on_item(2, ERROR, it, format!("{} is joined on one side only: the other side is an open end.", cap(&name(p, it)))));
            } else if n == 0 && !used.is_empty() && !it.virt && pid(it) && !on_a_line(net, it) {
                // 0.11.28: an in-line item on no line at all (a valve left loose).
                v.push(on_item(2, ERROR, it, format!("{} is joined to nothing: put it on a line.", cap(&name(p, it)))));
            }
        }
    }

    // 3. Off-page connectors: a partner on another sheet, carrying the same line number.
    if on(3) {
        for id in crate::graph::lonely_connectors(p) {
            let it = net.items[&id];
            // Why, from the words it carries (0.11.31): the sheet they name, and who names back.
            let words = p.data_of(it.obj).get("to_text").map(|v| v.text().trim().to_string()).unwrap_or_default();
            let why = if words.is_empty() {
                String::new()
            } else {
                let named = crate::convert::sheets_named(p, &words);
                match named.as_slice() {
                    [] => format!(": \"{words}\" names no sheet in the project"),
                    [t] if *t == it.sheet => format!(": \"{words}\" names its own sheet"),
                    [t] => {
                        let no = p.sheet(*t).map_or(String::new(), |s| s.number.clone());
                        let back = p.items.iter().filter(|o| o.sheet == *t && o.id != it.id && sym(o).is_some_and(|s| s.cat == Cat::Connector) && crate::convert::sheets_named(p, &p.data_of(o.obj).get("to_text").map(|v| v.text()).unwrap_or_default()) == vec![it.sheet]).count();
                        match back {
                            0 => format!(": no connector on {no} names this sheet back"),
                            1 => format!(": its partner on {no} is the one connector there naming this sheet; pair them (Link)"),
                            n => format!(": {n} connectors on {no} name this sheet; pair it with the right one by hand"),
                        }
                    }
                    _ => format!(": \"{words}\" names more than one sheet"),
                }
            };
            v.push(on_item(3, ERROR, it, format!("This off-page connector has no partner on another sheet{why}.")));
        }
        // 0.11.28: a connector with its partner but no line here carries nothing across.
        for it in p.items.iter().filter(|i| i.link != 0 && !i.virt && sym(i).is_some_and(|s| s.cat == Cat::Connector)) {
            if net.on_port(it.id, 0).is_empty() && !on_a_line(net, it) {
                v.push(on_item(3, ERROR, it, "This off-page connector has no line on its sheet: draw the line to it.".into()));
            }
        }
        for it in p.items.iter().filter(|i| i.link != 0 && i.id < i.link && sym(i).is_some_and(|s| s.cat == Cat::Connector)) {
            let num = |id: u32| net.on_port(id, 0).first().map(|x| net.numbers[&x.0].clone()).unwrap_or_default();
            let (a, b) = (num(it.id), num(it.link));
            if !a.is_empty() && !b.is_empty() && a != b {
                v.push(Issue { rule: 3, level: ERROR, msg: format!("Off-page partners disagree on the line number: {a} here, {b} on the other sheet."), ids: vec![it.id, it.link], sheet: it.sheet, at: [it.x, it.y] });
            }
        }
    }

    // 4 and 5. Size and class changes, and 7. flow directions, across in-line items and off-page pairs.
    let mut clashes: Vec<(u32, u32, u32, bool)> = vec![];
    for it in &p.items {
        let Some(s) = sym(it) else { continue };
        let Some([(la, ba), (lb, bb)]) = sides(net, it) else { continue };
        let (l1, l2) = (net.lines[&la], net.lines[&lb]);
        let (s1, s2) = (text(p, l1, "size"), text(p, l2, "size"));
        let same_size = crate::pipes::nps_inches(&s1).zip(crate::pipes::nps_inches(&s2)).map_or(s1 == s2, |(a, b)| (a - b).abs() < 1e-9);
        if on(4) && pid(it) && !s1.is_empty() && !s2.is_empty() && !same_size && !s.key.starts_with("reducer") {
            v.push(on_item(4, ERROR, it, format!("The size changes from {s1}\" to {s2}\" at {} without a reducer.", name(p, it))));
        }
        let (c1, c2) = (text(p, l1, "class"), text(p, l2, "class"));
        if on(5) && pid(it) && !c1.is_empty() && !c2.is_empty() && !c1.eq_ignore_ascii_case(&c2) && s.key != "specbreak" {
            v.push(on_item(5, WARNING, it, format!("The pipe class changes from {c1} to {c2} at {} without a spec-break mark.", name(p, it))));
        }
        // A line flows into the item when the item is at its downstream end.
        let into = |l: &Line, at_b: bool| at_b != l.flip;
        if into(l1, ba) == into(l2, bb) {
            clashes.push((it.id, la, lb, into(l1, ba)));
        }
    }
    // 7. One issue per clash; a reversed piece between two clashes is named once.
    if on(7) {
        let count = |l: u32| clashes.iter().filter(|c| c.1 == l || c.2 == l).count();
        let mut done: Vec<u32> = vec![];
        for &(it, la, lb, inward) in &clashes {
            let item = net.items[&it];
            if let Some(l) = [la, lb].into_iter().find(|l| count(*l) > 1) {
                if !done.contains(&l) {
                    done.push(l);
                    let line = net.lines[&l];
                    v.push(Issue { rule: 7, level: WARNING, msg: format!("The flow arrows on a piece of {} point against the rest of the line.", label(net, l)), ids: vec![l], sheet: line.sheet, at: mid(p, line) });
                }
                continue;
            }
            let how = if inward { "both towards" } else { "both away from" };
            v.push(Issue { rule: 7, level: WARNING, msg: format!("The flow arrows on either side of {} point {how} it.", name(p, item)), ids: vec![la, lb, it], sheet: item.sheet, at: [item.x, item.y] });
        }
    }

    // 6. Missing tags, line numbers, sizes and classes.
    if on(6) {
        for it in &p.items {
            let Some(s) = sym(it) else { continue };
            let wants = matches!(s.cat, Cat::Vessel | Cat::Rotating | Cat::Heat) || (pid(it) && matches!(s.cat, Cat::Control | Cat::Instrument | Cat::Primary | Cat::Valve));
            if wants && p.tag_of(it).trim().is_empty() {
                v.push(on_item(6, WARNING, it, format!("This {} has no tag.", s.name.to_lowercase())));
            }
        }
        for lines in &net.runs {
            let l = net.lines[&lines[0]];
            if p.obj(l.obj).is_some_and(|o| o.class == STREAM_CLASS) {
                continue;
            }
            // A typed line number stands for the parts it is built from (sequence, fluid code),
            // not for the data a line needs besides (0.11.28: its size and class, and any field
            // the project marks required, are still checked).
            let typed = !text(p, l, "number").is_empty();
            let req = crate::classes::attrs(Some(p), crate::model::LINE_CLASS);
            let missing: Vec<String> = req.iter().filter(|a| a.required && !(typed && matches!(a.key.as_str(), "seq" | "fluid")) && text(p, l, &a.key).is_empty()).map(|a| a.label.to_lowercase()).collect();
            if !missing.is_empty() {
                let m: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
                v.push(on_lines(6, WARNING, p, net, lines, format!("{} has no {}.", cap(&label(net, l.id)), join(&m))));
            }
        }
        // Attributes a class (or the project) marks as required.
        let mut seen = std::collections::HashSet::new();
        for it in &p.items {
            let Some(o) = p.obj(it.obj) else { continue };
            if !seen.insert(o.id) {
                continue;
            }
            let missing: Vec<String> = crate::classes::attrs(Some(p), &o.class).iter().filter(|a| a.required && o.data.get(&a.key).is_none_or(|v| v.text().trim().is_empty())).map(|a| a.label.to_lowercase()).collect();
            if !missing.is_empty() {
                let m: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
                v.push(on_item(6, WARNING, it, format!("{} has no {}.", cap(&name(p, it)), join(&m))));
            }
        }
    }

    // 8. Pump discharge without a check valve before the next equipment or branch.
    if on(8) {
        for it in p.items.iter().filter(|i| pid(i) && i.base_key().starts_with("pump")) {
            let Some(s) = sym(it) else { continue };
            let Some(k) = s.ports.iter().position(|x| x.name == "discharge") else { continue };
            if net.on_port(it.id, k as u8).is_empty() {
                continue;
            }
            // A check valve counts when the flow from the pump reaches its inlet; reached at its
            // outlet it is fitted the wrong way round and would stop the flow.
            let checks: Vec<(u32, u8)> = net.reach(it.id, k as u8, false, 8, |_, ns| !ns.inline && ns.cat != Cat::Connector).into_iter().filter(|(n, _, _)| matches!(net.items[n].base_key().as_str(), "check" | "nonslam")).map(|(n, np, _)| (n, np)).collect();
            if checks.iter().any(|&(_, np)| np == 0) {
                continue;
            }
            match checks.first() {
                Some(&(n, _)) => {
                    let cv = net.items[&n];
                    let mut i = on_item(8, WARNING, cv, format!("Check valve {} on the discharge of pump {} is fitted the wrong way round: it would stop the flow (right-click it › Turn round).", name(p, cv), name(p, it)));
                    i.ids.push(it.id);
                    v.push(i);
                }
                None => v.push(on_item(8, WARNING, it, format!("Pump {} has no check valve on its discharge.", name(p, it)))),
            }
        }
    }

    // 9. Vessels and exchanger shells need a relief path.
    if on(9) {
        const RELIEF: [&str; 2] = ["psv", "rupture"];
        // An open vent or a breather relieves a tank, or a vessel designed for at most 0.5 bar g;
        // not a pressure vessel (0.11.27).
        const OPEN: [&str; 2] = ["breather", "vent"];
        for it in p.items.iter().filter(|i| pid(i)) {
            let Some(s) = sym(it) else { continue };
            let ports: Vec<u8> = match s.cat {
                // Equipment whose kind is not set (a plain box, 0.13.2): no telling what it needs.
                Cat::Vessel if it.base_key() == "equip_box" => continue,
                Cat::Vessel => (0..s.ports.len() as u8).collect(),
                Cat::Heat if it.base_key().starts_with("hx_") || it.base_key() == "jacketed" => s.ports.iter().enumerate().filter(|(_, x)| x.name.starts_with("shell") || x.name.starts_with("vapour") || x.name.starts_with("liquid") || !it.base_key().starts_with("hx_")).map(|(k, _)| k as u8).collect(),
                _ => continue,
            };
            if p.data_of(it.obj).get("relief").is_some_and(|x| !x.text().trim().is_empty()) {
                continue;
            }
            let low = it.base_key().starts_with("tank") || p.data_of(it.obj).get("design_p").and_then(|x| x.num()).is_some_and(|d| d <= 50_000.0);
            let relieves = |k: &str| RELIEF.contains(&k) || (low && OPEN.contains(&k));
            // A relief device behind a valve that is normally or locked closed is no relief path
            // (0.11.27): the search stops there.
            let found = ports.iter().any(|&k| net.reach(it.id, k, true, 10, |ni, ns| ns.cat.equipment() || closed(p, ni)).iter().any(|(n, _, _)| relieves(net.items[n].base_key().as_str())));
            if !found {
                let behind = ports.iter().any(|&k| net.reach(it.id, k, true, 10, |_, ns| ns.cat.equipment()).iter().any(|(n, _, _)| RELIEF.contains(&net.items[n].base_key().as_str())));
                let why = if behind { " (the safety valve or rupture disc it reaches is behind a normally or locked closed valve)" } else { "" };
                v.push(on_item(9, WARNING, it, format!("{} has no relief path{why}: add a safety valve or a rupture disc, or say where relief is in its Relief path field.", cap(&name(p, it)))));
            }
        }
    }

    // 10. Control valves need isolation valves on both sides.
    if on(10) {
        const ISOLATE: [&str; 6] = ["gate", "globe", "ball", "butterfly", "plug", "diaphragm"];
        for it in p.items.iter().filter(|i| pid(i) && matches!(i.base_key().as_str(), "cv_pneu" | "cv_motor")) {
            let Some(s) = sym(it) else { continue };
            let sides: Vec<bool> = s.ports.iter().enumerate().filter(|(_, x)| !x.signal).map(|(k, _)| net.reach(it.id, k as u8, false, 6, |ni, ns| (!ns.inline && ns.cat != Cat::Connector) || ISOLATE.contains(&ni.base_key().as_str())).iter().any(|(n, _, _)| ISOLATE.contains(&net.items[n].base_key().as_str()))).collect();
            if sides.iter().any(|x| !x) {
                v.push(on_item(10, NOTE, it, format!("Control valve {} has no isolation valve {}.", name(p, it), if sides.iter().all(|x| !x) { "on either side" } else { "on one side" })));
            }
        }
    }

    // 11. A controller needs a measurement and a final element in its loop.
    // 12. Instrument letters that do not match the symbol or the loop.
    let insts: Vec<(&Item, String, String, Cat)> = p.items.iter().filter_map(|i| { let s = sym(i)?; (s.cat.instrument() || s.cat == Cat::Control).then(|| { let (l, n) = tags::loop_of(p.tag_of(i)); (i, l, n, s.cat) }) }).collect();
    if on(11) {
        for (it, l, n, cat) in &insts {
            if *cat != Cat::Instrument || !tags::is_controller(l) || n.is_empty() || !pid(it) {
                continue;
            }
            // In its loop: the same number and the same measured variable, the first letter
            // (0.11.28: FT-101 is not PIC-101's measurement, nor FV-101 its valve).
            let var = l.chars().next();
            // A multivariable controller (U…) takes any of its loop's measurements and elements.
            let same = |ol: &str| var == Some('U') || ol.chars().next() == var;
            let in_loop = |f: &dyn Fn(&str, Cat) -> bool| insts.iter().any(|(o, ol, on_, oc)| o.id != it.id && on_ == n && same(ol) && f(ol, *oc));
            let meas = in_loop(&|ol, oc| oc.instrument() && tags::is_measurement(ol));
            let fin = insts.iter().any(|(o, ol, on_, _)| on_ == n && same(ol) && matches!(o.base_key().as_str(), "cv_pneu" | "cv_motor" | "cv_solenoid" | "regulator") && tags::is_final(ol));
            if !meas || !fin {
                let what = match (meas, fin) { (false, false) => "measurement or final element", (false, true) => "measurement (a transmitter or element)", _ => "final element (a control valve)" };
                v.push(on_item(11, WARNING, it, format!("Controller {} has no {what} in loop {n}.", p.tag_of(it))));
            }
        }
    }
    if on(12) {
        for (it, l, n, _) in &insts {
            if p.tag_of(it).trim().is_empty() {
                continue;
            }
            if !tags::letters_ok(l) {
                v.push(on_item(12, NOTE, it, format!("{} does not start with ISA-5.1 letters.", p.tag_of(it))));
                continue;
            }
            if let Some(ends) = tags::expected_end(&it.base_key()) {
                if !ends.iter().any(|e| l.ends_with(e)) {
                    let s = sym(it).map_or("", |s| s.name);
                    v.push(on_item(12, NOTE, it, format!("{} is a {}; its letters would end in {}.", p.tag_of(it), s.to_lowercase(), ends.join(" or "))));
                    continue;
                }
            }
            if let Some(lp) = p.data_of(it.obj).get("loop").map(|x| x.text()).filter(|x| !x.trim().is_empty()) {
                if lp.trim() != n {
                    v.push(on_item(12, NOTE, it, format!("{} carries loop number {} in its data but {n} in its tag.", p.tag_of(it), lp.trim())));
                }
            }
        }
    }

    // 13. Velocity or pressure drop outside the limits; a line with a flow that cannot be
    // calculated is said, not left blank (0.11.27).
    if on(13) {
        for r in 0..net.runs.len() {
            if hyd.get(r).is_some_and(|h| h.is_none()) {
                let why = crate::hydraulics::why_not(p, net, r);
                if !why.is_empty() {
                    let lines = &net.runs[r];
                    v.push(on_lines(13, NOTE, p, net, lines, format!("{}: hydraulics not calculated: {why}.", cap(&label(net, lines[0])))));
                }
            }
        }
        for (r, h) in hyd.iter().enumerate() {
            if let Some(h) = h.as_ref().filter(|h| h.status > 0) {
                let lines = &net.runs[r];
                v.push(on_lines(13, WARNING, p, net, lines, format!("{}: {} ({}).", cap(&label(net, lines[0])), h.reason, h.service_name.to_lowercase())));
            }
        }
    }

    // 14, 15 and 17. Mass, heat and component balances round every item on a process flow
    // diagram, and compositions that add up.
    if on(14) || on(15) || on(17) {
        v.extend(crate::pfd::balances(p, net).into_iter().filter(|i| on(i.rule)));
    }
    if on(17) {
        v.extend(crate::pfd::compositions(p, net));
    }

    // 18, 19 and 20. Instrument ranges, control valve fail positions, loop wiring.
    if on(18) || on(19) || on(20) {
        v.extend(crate::instruments::checks(p, net, &on));
    }

    // 21, 22 and 23. Pipe specs: known classes, components allowed, sizes and limits.
    if on(21) || on(22) || on(23) {
        v.extend(crate::specs::checks(p, net, &on));
    }

    // 24. The company's own rules.
    if on(24) {
        v.extend(crate::rules::checks(p, net));
    }

    // 25. Instrument wiring: junction boxes, cables and I/O channels that add up.
    if on(25) {
        v.extend(crate::wiring::checks(p));
    }

    // 26. Insulation and heat tracing that do not add up.
    if on(26) {
        v.extend(crate::insulation::checks(p, net));
    }

    // 27. The safety analysis: protections the equipment's class needs.
    if on(27) {
        v.extend(crate::safety::checks(p, net));
    }

    // 28. Codes the project's lists of abbreviations do not have.
    if on(28) {
        v.extend(crate::abbrev::checks(p));
    }

    // 16. A P&ID line that names a PFD stream carries what the stream says.
    if on(16) {
        v.extend(crate::pfd::line_vs_stream(p, net));
    }
    // Problems accepted with a reason: still listed, no longer counted.
    if !p.settings.accepted.is_empty() {
        for i in v.iter_mut() {
            if p.settings.accepted.iter().any(|a| a.applies(p, i)) {
                i.level = ACCEPTED;
            }
        }
    }
    v
}

/// An item placed on a line without being joined to it (an in-line mark drawn over the pipe).
fn on_a_line(net: &Net, it: &Item) -> bool {
    let s = match symbols::get(&it.sym) { Some(s) => s, None => return false };
    (0..s.ports.len() as u8).any(|k| !net.on_port(it.id, k).is_empty())
}

/// A valve whose normal position is closed (NC, LC, or car-sealed closed): nothing flows through
/// it in normal operation, so a relief path does not pass it.
fn closed(p: &Project, it: &Item) -> bool {
    let pos = p.data_of(it.obj).get("position").map(|v| v.text().trim().to_uppercase()).unwrap_or_default();
    matches!(pos.as_str(), "NC" | "LC" | "CSC") || pos.contains("CLOSED")
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
fn join(v: &[&str]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].into(),
        _ => format!("{} or {}", v[..v.len() - 1].join(", "), v[v.len() - 1]),
    }
}

mod outcomes;
pub use outcomes::{outcomes, Coverage, Outcome};

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod rule_list_tests {
    /// 0.11.28: one list of rules, numbered 1 to RULES; the README and the site name as many.
    #[test]
    fn the_rule_list_is_whole_and_the_words_agree() {
        let n: Vec<u8> = super::RULE_LIST.iter().map(|r| r.0).collect();
        assert_eq!(n, (1..=super::RULES).collect::<Vec<_>>());
        assert!(super::RULE_LIST.iter().all(|r| !r.1.is_empty() && ["error", "warning", "note", "set by the rule"].contains(&r.2)), "{:?}", super::RULE_LIST.iter().map(|r| r.2).collect::<Vec<_>>());
        const WORDS: [&str; 41] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty", "twenty-one", "twenty-two", "twenty-three", "twenty-four", "twenty-five", "twenty-six", "twenty-seven", "twenty-eight", "twenty-nine", "thirty", "thirty-one", "thirty-two", "thirty-three", "thirty-four", "thirty-five", "thirty-six", "thirty-seven", "thirty-eight", "thirty-nine", "forty"];
        let word = WORDS[super::RULES as usize];
        for (name, text) in [("README.md", include_str!("../../../README.md")), ("docs/site.json", include_str!("../../../docs/site.json"))] {
            let t = text.to_lowercase();
            assert!(t.contains(&format!("{word} rules")) || t.contains(&format!("{word} checks")), "{name} should say {word} rules");
            for (k, w) in WORDS.iter().enumerate().skip(10) {
                if k != super::RULES as usize {
                    assert!(!t.contains(&format!("{w} rules")) && !t.contains(&format!("{w} checks")), "{name} says {w} rules");
                }
            }
        }
    }
}
