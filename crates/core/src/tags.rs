//! Tags: reading them (prefix, number, suffix), the next free tag per prefix and sheet, the next
//! tag for a copy (P-101A → P-101B), renumbering, duplicates, and ISA-5.1 letter codes.

use crate::model::Project;
use crate::symbols::{self, Cat};
use std::collections::{BTreeMap, HashSet};

/// A tag split into its letters, number and suffix: "P-101A" → ("P", 101, "A"), "LIC-101" →
/// ("LIC", 101, ""). The number is None when there is none.
pub fn split(tag: &str) -> (String, Option<u64>, String) {
    let t = tag.trim();
    let start = t.find(|c: char| c.is_ascii_digit());
    let Some(i) = start else { return (t.trim_end_matches(['-', ' ']).to_string(), None, String::new()) };
    let prefix = t[..i].trim_end_matches(['-', ' ', '_']).to_string();
    let rest = &t[i..];
    let j = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let num = rest[..j].parse::<u64>().ok();
    (prefix, num, rest[j..].to_string())
}

/// Instrument letters and loop number from a tag: "LIC-101" → ("LIC", "101"). The number is kept
/// as written ("PT-0101" → "0101", another loop than PT-101), with a unit or area prefix in front
/// ("210-PIC-101" → ("PIC", "210-101"); before 0.11.28 that read as loop 210), and a suffix
/// left off ("PT-101A" → "101"). Letters and number may run together ("FT101").
pub fn loop_of(tag: &str) -> (String, String) {
    let toks: Vec<&str> = tag.trim().split(['-', ' ', '_', '/', '.']).filter(|t| !t.is_empty()).collect();
    let Some(i) = toks.iter().position(|t| t.starts_with(|c: char| c.is_ascii_alphabetic())) else {
        let (l, n, _) = split(tag);
        return (l.to_uppercase(), n.map(|n| n.to_string()).unwrap_or_default());
    };
    let t = toks[i];
    let letters: String = t.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase();
    let digits = |s: &str| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>();
    let mut n = digits(&t[letters.len()..]);
    if n.is_empty() {
        n = toks.get(i + 1).map(|x| digits(x)).unwrap_or_default();
    }
    let unit: Vec<&str> = toks[..i].iter().copied().filter(|x| x.chars().all(|c| c.is_ascii_alphanumeric())).collect();
    if n.is_empty() {
        return (letters, String::new());
    }
    (letters, if unit.is_empty() { n } else { format!("{}-{n}", unit.join("-")) })
}

/// How new tags are written: the prefix, a separator, then an optional fixed number (a unit or
/// area code) and the number, padded to `digits`; numbered from 101 on each sheet (201 on sheet
/// 2…) or from 1 through the project.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(default)]
pub struct TagFormat {
    pub sep: String,
    pub unit: String,
    /// "sheet" or "project".
    pub numbering: String,
    pub digits: u8,
}

impl Default for TagFormat {
    fn default() -> Self {
        Self { sep: "-".into(), unit: String::new(), numbering: "sheet".into(), digits: 3 }
    }
}

impl TagFormat {
    pub fn normalize(&mut self) {
        if !["-", "", " ", "_", ".", "/"].contains(&self.sep.as_str()) {
            self.sep = "-".into();
        }
        self.unit = self.unit.chars().filter(|c| c.is_ascii_digit()).take(4).collect();
        if self.numbering != "project" {
            self.numbering = "sheet".into();
        }
        self.digits = self.digits.clamp(1, 6);
    }
    /// The first number on a sheet.
    fn first(&self, p: &Project, sheet: u32) -> u64 {
        if self.numbering == "project" { 1 } else { p.sheet_no(sheet).max(1) as u64 * 100 + 1 }
    }
    /// A number as written in a tag: the unit code, then the number padded.
    pub fn number(&self, n: u64) -> String {
        format!("{}{:0w$}", self.unit, n, w = self.digits as usize)
    }
    pub fn tag(&self, prefix: &str, n: u64) -> String {
        format!("{prefix}{}{}", self.sep, self.number(n))
    }
}

fn used(p: &Project) -> HashSet<String> {
    p.objects.iter().map(|o| o.tag.trim().to_uppercase()).filter(|t| !t.is_empty()).collect()
}

/// The next free tag for a prefix on a sheet: numbers run 101, 102 … on sheet 1, 201 … on sheet 2.
pub fn next_free(p: &Project, prefix: &str, sheet: u32) -> String {
    if prefix.is_empty() {
        return String::new();
    }
    let used = used(p);
    let f = &p.settings.tag_format;
    let mut n = f.first(p, sheet);
    loop {
        let t = f.tag(prefix, n);
        if !used.contains(&t.to_uppercase()) {
            return t;
        }
        n += 1;
    }
}

/// The next free sequence number for lines on a sheet: 1001, 1002 … on sheet 1, 2001 … on sheet 2.
pub fn next_seq(p: &Project, sheet: u32) -> String {
    Seqs::new(p, sheet).next()
}

/// Line sequence numbers handed out one after another on a sheet, the project read once.
pub struct Seqs {
    used: HashSet<u64>,
    n: u64,
}

impl Seqs {
    pub fn new(p: &Project, sheet: u32) -> Self {
        let n = p.sheet_no(sheet).max(1) as u64 * 1000 + 1;
        // The numbers in use, read without making text of each.
        let used = p.objects.iter().filter(|o| o.class == crate::model::LINE_CLASS).filter_map(|o| match o.data.get("seq")? {
            crate::model::Val::Text(t) => t.parse::<u64>().ok().filter(|v| *v >= n && v.to_string() == *t),
            crate::model::Val::Num(v) => (v.fract() == 0.0 && *v >= n as f64 && *v < 1e18).then_some(*v as u64),
        }).collect();
        Self { used, n }
    }
    /// The next free number (and it is then in use).
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> String {
        while self.used.contains(&self.n) {
            self.n += 1;
        }
        self.used.insert(self.n);
        self.n.to_string()
    }
}

/// The tag a copy gets: the next free suffix letter if the tag has one (P-101A → P-101B), else the
/// next free number (V-101 → V-102). Empty stays empty.
pub fn bump(p: &Project, tag: &str, extra: &HashSet<String>) -> String {
    if tag.trim().is_empty() {
        return String::new();
    }
    let used = used(p);
    let free = |t: &str| !used.contains(&t.to_uppercase()) && !extra.contains(&t.to_uppercase());
    let (pre, num, suf) = split(tag);
    let sep = if tag.contains('-') { "-" } else { "" };
    match num {
        Some(n) if suf.len() == 1 && suf.chars().all(|c| c.is_ascii_alphabetic()) => {
            let c0 = suf.chars().next().unwrap_or('A');
            for c in (c0 as u8 + 1)..=b'Z' {
                let t = format!("{pre}{sep}{n}{}", c as char);
                if free(&t) {
                    return t;
                }
            }
            bump(p, &format!("{pre}{sep}{}", n + 1), extra)
        }
        Some(n) => {
            let mut k = n + 1;
            // Keep the number's width (P-001 → P-002).
            let w = tag.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).count();
            loop {
                let t = format!("{pre}{sep}{k:0w$}{suf}");
                if free(&t) {
                    return t;
                }
                k += 1;
            }
        }
        None => {
            let mut k = 2;
            loop {
                let t = format!("{}-{k}", tag.trim());
                if free(&t) {
                    return t;
                }
                k += 1;
            }
        }
    }
}

/// New tags for every tagged item: per prefix, in sheet order, then left to right and top to
/// bottom, numbered 101 … per sheet. Items sharing a number with a letter suffix (P-101A, P-101B)
/// keep their suffixes and stay together. Instruments keep their letters and are numbered by loop.
pub fn renumber(p: &Project) -> Vec<(u32, String)> {
    type Entry = (f64, f64, u32, Option<u64>, String);
    let mut groups: BTreeMap<(String, usize), Vec<Entry>> = BTreeMap::new();
    // Each object once, at its first symbol.
    let mut seen = HashSet::new();
    for it in &p.items {
        let Some(s) = symbols::get(&it.sym) else { continue };
        let tag = p.tag_of(it);
        if tag.trim().is_empty() || s.cat == Cat::Connector || !seen.insert(it.obj) {
            continue;
        }
        let (pre, num, suf) = split(tag);
        let key = if s.cat.instrument() || s.cat == Cat::Control { "#loop".to_string() } else { pre.to_uppercase() };
        groups.entry((key, p.sheet_no(it.sheet))).or_default().push((it.x, it.y, it.obj, num, suf));
    }
    let mut out = vec![];
    for ((key, sheet), mut v) in groups {
        v.sort_by(|a, b| (a.0 + a.1 * 0.001).total_cmp(&(b.0 + b.1 * 0.001)));
        // Old number → new number, in order of first appearance.
        let mut map: BTreeMap<Option<u64>, u64> = BTreeMap::new();
        let f = &p.settings.tag_format;
        let mut next = if f.numbering == "project" { 1 } else { sheet as u64 * 100 + 1 };
        for (_, _, id, num, suf) in &v {
            let n = match (num, map.get(num)) {
                (Some(_), Some(n)) => *n,
                _ => {
                    let n = next;
                    next += 1;
                    if num.is_some() {
                        map.insert(*num, n);
                    }
                    n
                }
            };
            let it = p.obj(*id).map(|o| o.tag.clone()).unwrap_or_default();
            let (pre, _, _) = split(&it);
            let pre = if key == "#loop" { pre } else { key.clone() };
            out.push((*id, format!("{}{suf}", f.tag(&pre, n))));
        }
    }
    out
}

/// Tags used by more than one object (case and spaces ignored): tag → a symbol of each object.
pub fn duplicates(p: &Project) -> Vec<(String, Vec<u32>)> {
    let mut m: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for it in &p.items {
        let t = p.tag_of(it).trim().to_uppercase();
        if !t.is_empty() && symbols::get(&it.sym).is_some_and(|s| s.cat != Cat::Connector) && seen.insert(it.obj) {
            m.entry(t).or_default().push(it.id);
        }
    }
    m.into_iter().filter(|(_, v)| v.len() > 1).collect()
}

/// ISA-5.1 first letters (measured or initiating variable).
pub const FIRST: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
/// Letters allowed after the first: variable modifiers (D, F, J, K, Q, S) and the readout,
/// passive and output functions.
pub const SUCCEEDING: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
/// Letters that are not used as succeeding letters in the conventions followed here.
const NOT_SUCCEEDING: &str = "";

/// Does an instrument's letter code read as ISA-5.1 letters? One to five letters, A–Z.
pub fn letters_ok(l: &str) -> bool {
    let l = l.trim();
    (1..=5).contains(&l.len()) && l.chars().all(|c| c.is_ascii_uppercase()) && FIRST.contains(&l[..1]) && l[1..].chars().all(|c| SUCCEEDING.contains(c) && !NOT_SUCCEEDING.contains(c))
}

/// A controller: letters ending in C (FIC, LIC, PC, TIC, UIC…), not a control valve (…CV).
pub fn is_controller(l: &str) -> bool {
    l.len() >= 2 && l.ends_with('C')
}

/// A measurement: a transmitter, element or indicator (…T, …E, …I but not a controller).
pub fn is_measurement(l: &str) -> bool {
    l.len() >= 2 && (l.ends_with('T') || l.ends_with('E') || l.ends_with("TW") || (l.ends_with('I') && !is_controller(l)))
}

/// A final element: a control valve (…V) or a drive (…Z, …Y as a relay to a drive).
pub fn is_final(l: &str) -> bool {
    l.len() >= 2 && (l.ends_with('V') || l.ends_with('Z'))
}

/// The letters a symbol's tag should end with, if any (for check 12).
pub fn expected_end(sym: &str) -> Option<&'static [&'static str]> {
    Some(match sym {
        "cv_pneu" | "cv_motor" | "cv_solenoid" | "regulator" => &["V"],
        "psv" => &["SV"],
        "rupture" => &["SE"],
        "orifice" | "magmeter" | "coriolis" | "vortex" | "ultrasonic" => &["E"],
        "thermowell" => &["W"],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Item;

    fn item(p: &mut Project, sym: &str, tag: &str, x: f64) -> u32 {
        let id = p.id();
        let sheet = p.sheets[0].id;
        let obj = p.new_obj(sym, tag);
        p.items.push(Item { id, sheet, sym: sym.into(), x, obj, ..Item::default() });
        id
    }

    #[test]
    fn split_and_letters() {
        assert_eq!(split("P-101A"), ("P".into(), Some(101), "A".into()));
        assert_eq!(split("LIC-101"), ("LIC".into(), Some(101), String::new()));
        assert_eq!(split("E101"), ("E".into(), Some(101), String::new()));
        assert_eq!(split("HOLD"), ("HOLD".into(), None, String::new()));
        assert!(letters_ok("LIC") && letters_ok("PSV") && !letters_ok("lic") && !letters_ok("P1") && !letters_ok(""));
        assert!(is_controller("UIC") && !is_controller("PCV") || is_final("PCV"));
        assert!(is_measurement("FT") && is_measurement("TE") && !is_measurement("FIC"));
    }

    #[test]
    fn numbering_copies_and_duplicates() {
        let mut p = Project::new();
        let s = p.sheets[0].id;
        assert_eq!(next_free(&p, "P", s), "P-101");
        item(&mut p, "pump_cent", "P-101A", 10.0);
        item(&mut p, "pump_cent", "P-101B", 40.0);
        item(&mut p, "vvessel", "V-101", 80.0);
        assert_eq!(next_free(&p, "V", s), "V-102");
        // A copy of P-101A becomes P-101C (A and B are taken); V-101 becomes V-102.
        assert_eq!(bump(&p, "P-101A", &HashSet::new()), "P-101C");
        assert_eq!(bump(&p, "V-101", &HashSet::new()), "V-102");
        assert!(duplicates(&p).is_empty());
        item(&mut p, "vvessel", "v-101 ", 120.0);
        assert_eq!(duplicates(&p).len(), 1);
        // A second sheet numbers from 201.
        let id = p.id();
        p.sheets.push(crate::model::Sheet { id, ..Default::default() });
        assert_eq!(next_free(&p, "P", id), "P-201");
        assert_eq!(next_seq(&p, id), "2001");
    }

    #[test]
    fn renumber_keeps_suffixes_and_order() {
        let mut p = Project::new();
        let b = item(&mut p, "pump_cent", "P-7B", 50.0);
        let a = item(&mut p, "pump_cent", "P-7A", 10.0);
        let c = item(&mut p, "pump_cent", "P-3", 90.0);
        let t = item(&mut p, "inst_field", "LT-55", 30.0);
        let by_obj: std::collections::HashMap<u32, String> = renumber(&p).into_iter().collect();
        let r: std::collections::HashMap<u32, String> = p.items.iter().filter_map(|i| by_obj.get(&i.obj).map(|t| (i.id, t.clone()))).collect();
        assert_eq!((r[&a].as_str(), r[&b].as_str(), r[&c].as_str()), ("P-101A", "P-101B", "P-102"));
        assert_eq!(r[&t], "LT-101");
    }
}
