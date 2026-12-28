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
/// still says exactly the same about the same things; if the drawing changes what the check says,
/// the problem is open again.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Accepted {
    pub rule: u8,
    pub ids: Vec<u32>,
    pub msg: String,
    pub reason: String,
    pub by: String,
    pub date: String,
}

impl Accepted {
    pub fn matches(&self, i: &Issue) -> bool {
        let (mut a, mut b) = (self.ids.clone(), i.ids.clone());
        a.sort_unstable();
        b.sort_unstable();
        self.rule == i.rule && self.msg == i.msg && a == b
    }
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
            let state = if now.iter().any(|i| a.matches(i)) {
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
            if used.iter().filter(|u| **u).count() == 1 {
                v.push(on_item(2, ERROR, it, format!("{} is joined on one side only: the other side is an open end.", cap(&name(p, it)))));
            }
        }
    }

    // 3. Off-page connectors: a partner on another sheet, carrying the same line number.
    if on(3) {
        for id in crate::graph::lonely_connectors(p) {
            let it = net.items[&id];
            v.push(on_item(3, ERROR, it, "This off-page connector has no partner on another sheet.".into()));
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
            if !text(p, l, "number").is_empty() || p.obj(l.obj).is_some_and(|o| o.class == STREAM_CLASS) {
                continue;
            }
            let req = crate::classes::attrs(Some(p), crate::model::LINE_CLASS);
            let missing: Vec<String> = req.iter().filter(|a| a.required && text(p, l, &a.key).is_empty()).map(|a| a.label.to_lowercase()).collect();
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
            let in_loop = |f: &dyn Fn(&str, Cat) -> bool| insts.iter().any(|(o, ol, on_, oc)| o.id != it.id && on_ == n && f(ol, *oc));
            let meas = in_loop(&|ol, oc| oc.instrument() && tags::is_measurement(ol));
            let fin = insts.iter().any(|(o, ol, on_, _)| on_ == n && matches!(o.base_key().as_str(), "cv_pneu" | "cv_motor" | "cv_solenoid" | "regulator") && tags::is_final(ol));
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
            if p.settings.accepted.iter().any(|a| a.matches(i)) {
                i.level = ACCEPTED;
            }
        }
    }
    v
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

#[cfg(test)]
pub(crate) mod tests;
