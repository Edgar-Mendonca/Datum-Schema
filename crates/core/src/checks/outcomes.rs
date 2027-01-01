//! What each check found, and how much it could check (0.12.3). A rule passes, fails, or is
//! unknown: it found nothing wrong, but some of what it applies to lacked the data to decide (a
//! line with no size cannot be checked for a missing reducer; a line with a flow whose hydraulics
//! cannot be worked out has no velocity to check). A rule switched off says so, and a rule with
//! nothing in the project to look at says that too, so no rule passes by having looked at nothing.

use super::*;

/// One rule's outcome.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Outcome {
    pub rule: u8,
    /// pass · fail · unknown · off · none (nothing in the project it applies to).
    pub status: &'static str,
    /// What it applies to ("lines", "pumps"), how many, and how many of those lacked the data.
    pub what: &'static str,
    pub of: usize,
    pub unknown: usize,
    /// What was missing, for the unknown ones ("no size").
    pub why: String,
    /// Problems found (not counting accepted ones), and accepted.
    pub failed: usize,
    pub accepted: usize,
}

/// Every rule's outcome, with the totals.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct Coverage {
    pub rules: Vec<Outcome>,
    pub pass: usize,
    pub fail: usize,
    pub unknown: usize,
    pub off: usize,
    pub none: usize,
    /// Of everything the rules that ran apply to, how much could be decided.
    pub of: usize,
    pub decided: usize,
}

/// A rule-13 note that a line's hydraulics could not be worked out: an unknown, not a failure.
fn not_calculated(i: &Issue) -> bool {
    i.rule == 13 && i.level == NOTE && i.msg.contains("hydraulics not calculated")
}

/// The outcome of every rule, from the project and the problems `run` found.
pub fn outcomes(p: &Project, net: &Net, hyd: &[Option<Hyd>], issues: &[Issue]) -> Coverage {
    let pfd_sheets: std::collections::HashSet<u32> = p.sheets.iter().filter(|s| s.pfd).map(|s| s.id).collect();
    let pid = |it: &Item| !pfd_sheets.contains(&it.sheet);
    let sym = |it: &Item| symbols::get(&it.sym);
    // Each plant object once (an item drawn on two sheets is one thing to check).
    let mut seen = std::collections::HashSet::new();
    let items: Vec<&Item> = p.items.iter().filter(|i| i.obj == 0 || seen.insert(i.obj)).collect();
    let line_runs: Vec<usize> = (0..net.runs.len()).filter(|&r| p.obj(net.run_obj[r]).is_some_and(|o| o.class != STREAM_CLASS)).collect();
    let pid_runs: Vec<usize> = line_runs.iter().copied().filter(|&r| !pfd_sheets.contains(&net.lines[&net.runs[r][0]].sheet)).collect();
    let rtext = |r: usize, k: &str| p.data_of(net.run_obj[r]).get(k).map(|v| v.text().trim().to_string()).unwrap_or_default();
    let has_pfd = !pfd_sheets.is_empty();
    let crossings: Vec<(&Item, [(u32, bool); 2])> = items.iter().filter_map(|it| sides(net, it).map(|s| (*it, s))).collect();
    let insts: Vec<&Item> = items.iter().copied().filter(|i| pid(i) && sym(i).is_some_and(|s| s.cat == Cat::Instrument)).collect();
    let cvs: Vec<&Item> = items.iter().copied().filter(|i| pid(i) && matches!(i.base_key().as_str(), "cv_pneu" | "cv_motor")).collect();

    // (what, of, unknown, why) for each rule.
    let scope = |rule: u8| -> (&'static str, usize, usize, String) {
        match rule {
            1 => ("tags and line numbers", items.iter().filter(|i| !p.tag_of(i).trim().is_empty()).count() + line_runs.iter().filter(|r| !net.numbers[&net.runs[**r][0]].is_empty()).count(), 0, String::new()),
            2 => ("line ends and in-line items", 2 * p.lines.len() + items.iter().filter(|i| sym(i).is_some_and(|s| s.inline && !s.terminal)).count(), 0, String::new()),
            3 => ("off-page connectors", items.iter().filter(|i| sym(i).is_some_and(|s| s.cat == Cat::Connector)).count(), 0, String::new()),
            4 | 5 => {
                let key = if rule == 4 { "size" } else { "class" };
                let on: Vec<_> = crossings.iter().filter(|(it, _)| pid(it)).collect();
                let unknown = on.iter().filter(|(_, s)| s.iter().any(|(l, _)| text(p, net.lines[l], key).is_empty())).count();
                ("places where a line meets an in-line item", on.len(), unknown, if unknown > 0 { format!("a line on one side has no {key}") } else { String::new() })
            }
            6 => ("symbols and lines", items.iter().filter(|i| sym(i).is_some_and(|s| matches!(s.cat, Cat::Vessel | Cat::Rotating | Cat::Heat | Cat::Control | Cat::Instrument | Cat::Primary | Cat::Valve))).count() + line_runs.len(), 0, String::new()),
            7 => ("places where a line meets an in-line item", crossings.len(), 0, String::new()),
            8 => {
                let pumps: Vec<&&Item> = items.iter().filter(|i| pid(i) && i.base_key().starts_with("pump")).collect();
                let unknown = pumps.iter().filter(|it| sym(it).and_then(|s| s.ports.iter().position(|x| x.name == "discharge")).is_none_or(|k| net.on_port(it.id, k as u8).is_empty())).count();
                ("pumps", pumps.len(), unknown, if unknown > 0 { "no line drawn on the discharge".into() } else { String::new() })
            }
            9 => {
                let all: Vec<&&Item> = items.iter().filter(|i| pid(i) && sym(i).is_some_and(|s| s.cat == Cat::Vessel || (s.cat == Cat::Heat && (i.base_key().starts_with("hx_") || i.base_key() == "jacketed")))).collect();
                let unknown = all.iter().filter(|i| i.base_key() == "equip_box").count();
                ("vessels and exchangers", all.len(), unknown, if unknown > 0 { "equipment whose kind is not set (a plain box)".into() } else { String::new() })
            }
            10 | 19 => ("control valves", cvs.len(), 0, String::new()),
            11 => ("controllers", insts.iter().filter(|i| { let (l, n) = tags::loop_of(p.tag_of(i)); tags::is_controller(&l) && !n.is_empty() }).count(), 0, String::new()),
            12 => {
                let all: Vec<&&Item> = items.iter().filter(|i| sym(i).is_some_and(|s| s.cat.instrument() || s.cat == Cat::Control)).collect();
                let unknown = all.iter().filter(|i| p.tag_of(i).trim().is_empty()).count();
                ("instruments and control valves", all.len(), unknown, if unknown > 0 { "no tag".into() } else { String::new() })
            }
            13 => {
                let with_flow: Vec<usize> = (0..net.runs.len()).filter(|&r| hyd.get(r).is_some_and(|h| h.is_some()) || !crate::hydraulics::why_not(p, net, r).is_empty()).collect();
                let unknown = with_flow.iter().filter(|&&r| hyd.get(r).is_some_and(|h| h.is_none())).count();
                ("lines with a flow", with_flow.len(), unknown, if unknown > 0 { "the hydraulics cannot be worked out (the Checks panel says why for each)".into() } else { String::new() })
            }
            14 | 15 | 17 => ("items on a process flow diagram", if has_pfd { items.iter().filter(|i| !pid(i) && sym(i).is_some_and(|s| s.cat.equipment())).count() } else { 0 }, 0, String::new()),
            16 => {
                let named: Vec<usize> = pid_runs.iter().copied().filter(|&r| !rtext(r, "stream").is_empty()).collect();
                let d = |r: usize| p.data_of(net.run_obj[r]);
                let unknown = named.iter().filter(|&&r| d(r).get("mflow").is_none() && (d(r).get("flow").is_none() || d(r).get("density").is_none())).count();
                ("lines naming a PFD stream", named.len(), unknown, if unknown > 0 { "no mass flow (nor flow and density)".into() } else { String::new() })
            }
            18 => {
                let meas: Vec<&&Item> = insts.iter().filter(|i| !crate::loops::in_system(p, i) && tags::is_measurement(&tags::loop_of(p.tag_of(i)).0)).collect();
                let no_range = meas.iter().filter(|i| p.data_of(i.obj).get("range").is_none_or(|r| r.text().trim().is_empty())).count();
                let no_value = meas.iter().filter(|i| p.data_of(i.obj).get("range").is_some_and(|r| !r.text().trim().is_empty()) && crate::instruments::process_value(p, net, i, &tags::loop_of(p.tag_of(i)).0).is_none()).count();
                let why = match (no_range, no_value) {
                    (0, 0) => String::new(),
                    (_, 0) => "no range".into(),
                    (0, _) => "no operating value on the line".into(),
                    _ => "no range, or no operating value on the line".into(),
                };
                ("measuring instruments", meas.len(), no_range + no_value, why)
            }
            20 => ("loops with wiring started", {
                let mut keys: Vec<String> = p.objects.iter().filter(|o| crate::loops::WIRING.iter().any(|(k, _)| o.data.get(*k).is_some_and(|v| !v.text().trim().is_empty()))).filter_map(|o| crate::loops::key_of(&o.tag)).collect();
                keys.sort();
                keys.dedup();
                keys.len()
            }, 0, String::new()),
            21..=23 => {
                if p.settings.specs.is_empty() {
                    return ("lines", 0, 0, String::new());
                }
                let lines: Vec<usize> = pid_runs.iter().copied().filter(|&r| p.obj(net.run_obj[r]).is_some_and(|o| o.class == crate::model::LINE_CLASS)).collect();
                let no_class = lines.iter().filter(|&&r| rtext(r, "class").is_empty()).count();
                match rule {
                    21 => ("lines", lines.len(), no_class, if no_class > 0 { "no pipe class".into() } else { String::new() }),
                    22 => ("lines", lines.len(), no_class + lines.iter().filter(|&&r| !rtext(r, "class").is_empty() && rtext(r, "size").is_empty()).count(), if no_class > 0 { "no pipe class or no size".into() } else { "no size".into() }),
                    _ => {
                        let known: Vec<usize> = lines.iter().copied().filter(|&r| crate::specs::find(p, &rtext(r, "class")).is_some()).collect();
                        let d = |r: usize| p.data_of(net.run_obj[r]);
                        let unknown = known.iter().filter(|&&r| rtext(r, "size").is_empty() || d(r).get("design_p").is_none() || d(r).get("design_t").is_none()).count();
                        ("lines with a known pipe class", known.len(), unknown, if unknown > 0 { "no size, design pressure or design temperature".into() } else { String::new() })
                    }
                }
            }
            24 => ("company rules", p.settings.rules.iter().filter(|r| r.on).count(), 0, String::new()),
            25 => ("wired devices", if p.objects.iter().any(|o| matches!(o.class.as_str(), "JunctionBox" | "Cable" | "IOCard")) { crate::wiring::devices(p).len() } else { 0 }, 0, String::new()),
            26 => {
                let lines: Vec<usize> = pid_runs.iter().copied().filter(|&r| { let l = net.lines[&net.runs[r][0]]; l.kind.process() && !crate::graph::instrument_connection(p, l) }).collect();
                let d = |r: usize| p.data_of(net.run_obj[r]);
                let unknown = lines.iter().filter(|&&r| rtext(r, "ins_type").is_empty() && rtext(r, "tracing").is_empty() && d(r).get("oper_t").and_then(|x| x.num()).is_none()).count();
                ("process lines", lines.len(), unknown, if unknown > 0 { "no insulation said and no operating temperature".into() } else { String::new() })
            }
            27 => ("protections the equipment needs", crate::safety::analysis(p, net).len(), 0, String::new()),
            28 => ("codes on the drawing", if p.settings.codes.is_empty() { 0 } else { crate::abbrev::used(p).into_iter().filter(|(k, _, _)| !crate::abbrev::of_kind(p, k).is_empty()).count() }, 0, String::new()),
            _ => ("", 0, 0, String::new()),
        }
    };

    let mut c = Coverage::default();
    for &(rule, _, _) in RULE_LIST.iter() {
        let mine: Vec<&Issue> = issues.iter().filter(|i| i.rule == rule && !not_calculated(i)).collect();
        let accepted = mine.iter().filter(|i| i.level == ACCEPTED).count();
        let failed = mine.len() - accepted;
        let (what, of, unknown, why) = scope(rule);
        let unknown = unknown.min(of);
        let status = if !p.rule_on(rule) {
            "off"
        } else if failed > 0 {
            "fail"
        } else if of == 0 && accepted == 0 {
            "none"
        } else if unknown > 0 {
            "unknown"
        } else {
            "pass"
        };
        match status {
            "pass" => c.pass += 1,
            "fail" => c.fail += 1,
            "unknown" => c.unknown += 1,
            "off" => c.off += 1,
            _ => c.none += 1,
        }
        if status != "off" {
            c.of += of;
            c.decided += of - unknown;
        }
        c.rules.push(Outcome { rule, status, what, of, unknown, why: if unknown > 0 { why } else { String::new() }, failed, accepted });
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Doc, Op};

    fn cov(p: &Project) -> Coverage {
        let net = Net::new(p);
        let hyd = crate::hydraulics::all(p, &net);
        let issues = run(p, &net, &hyd);
        outcomes(p, &net, &hyd, &issues)
    }
    fn of(c: &Coverage, rule: u8) -> Outcome {
        c.rules.iter().find(|o| o.rule == rule).unwrap().clone()
    }

    /// Every example: each rule has one outcome; a rule fails exactly when it found a problem;
    /// no rule passes on nothing; the totals add up.
    #[test]
    fn every_rule_has_an_outcome_on_every_example() {
        for e in crate::examples::list() {
            let p = crate::examples::get(e.id).unwrap();
            let net = Net::new(&p);
            let hyd = crate::hydraulics::all(&p, &net);
            let issues = run(&p, &net, &hyd);
            let c = outcomes(&p, &net, &hyd, &issues);
            assert_eq!(c.rules.len(), RULES as usize);
            assert_eq!(c.pass + c.fail + c.unknown + c.off + c.none, RULES as usize, "{}", e.id);
            for o in &c.rules {
                let found = issues.iter().any(|i| i.rule == o.rule && i.level != ACCEPTED && !not_calculated(i));
                assert_eq!(o.status == "fail", found, "{} rule {}: {o:?}", e.id, o.rule);
                assert!(o.status != "pass" || (o.of > 0 && o.unknown == 0), "{} rule {}: passed on nothing", e.id, o.rule);
                assert!(o.unknown <= o.of && (o.unknown == 0) == o.why.is_empty(), "{} rule {}: {o:?}", e.id, o.rule);
            }
            assert!(c.decided <= c.of);
        }
    }

    /// A pass becomes unknown when data is taken away, and fail when the problem is drawn; off
    /// when switched off.
    #[test]
    fn pass_unknown_fail_and_off() {
        let mut d = Doc::new(crate::examples::get("pump").unwrap());
        let c = cov(&d.p);
        assert_eq!(of(&c, 4).status, "pass", "{:?}", of(&c, 4));
        assert_eq!(of(&c, 14).status, "none", "no PFD: nothing to balance");
        // A line with no size: rule 4 cannot tell whether a reducer is missing next to it.
        let (r, _) = (0..Net::new(&d.p).runs.len()).map(|r| (r, ())).find(|&(r, _)| { let n = Net::new(&d.p); let l = n.lines[&n.runs[r][0]]; n.p.items.iter().any(|it| sides(&n, it).is_some_and(|s| s.iter().any(|x| x.0 == l.id))) }).unwrap();
        let obj = Net::new(&d.p).run_obj[r];
        d.apply(Op::SetData { ids: vec![obj], key: "size".into(), val: None }).unwrap();
        let o = of(&cov(&d.p), 4);
        assert!(o.status == "unknown" && o.unknown >= 1 && o.why.contains("no size"), "{o:?}");
        // The pump's check valve taken out: rule 8 fails.
        let cv = d.p.items.iter().find(|i| i.base_key() == "check").unwrap().id;
        d.apply(Op::Delete { ids: vec![cv], keep: false }).unwrap();
        assert_eq!(of(&cov(&d.p), 8).status, "fail");
        // Switched off: off, not pass.
        d.p.settings.off.push(8);
        assert_eq!(of(&cov(&d.p), 8).status, "off");
    }
}
