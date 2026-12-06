//! Symbol libraries: a client's own symbols, read from their legend sheet (a DXF), kept in a
//! library file of their own and used in any project. Each symbol says which of Datum Schema's
//! symbols it stands for ("like": a gate valve, a centrifugal pump…), which gives it its class,
//! category, tag prefix and the names of its connection points; so objects drawn with it are the
//! same objects, with the same data, checks and lists.
//!
//! A project's drawing standard maps Datum Schema's symbols to a library's: every symbol drawn is
//! shown with the client's drawing, and switching the standard back shows ours again. A project
//! keeps a copy of every library symbol it uses, so it opens anywhere.

use crate::dxfin::{self, Ent, Tf};
use crate::symbols::{self, Cat, Port, Prim, Sym};
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct CPort {
    pub x: f64,
    pub y: f64,
    /// The direction a line leaves it: 0 right, 1 down, 2 left, 3 up.
    pub dir: u8,
    pub name: String,
    pub signal: bool,
}

/// A library symbol.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CustomSym {
    /// Unique: "x.<library>.<block>".
    pub key: String,
    /// Its description (from the legend).
    pub name: String,
    pub library: String,
    /// The block name in the client's drawing (kept for DXF export).
    pub block: String,
    /// The Datum Schema symbol it stands for ("" for none).
    pub like: String,
    pub class: String,
    pub cat: Cat,
    pub w: f64,
    pub h: f64,
    /// The drawing, in the symbol language (`symbols` module), millimetres round its centre.
    pub draw: String,
    pub ports: Vec<CPort>,
    pub prefix: String,
    pub inline: bool,
    pub terminal: bool,
}

impl Default for CustomSym {
    fn default() -> Self {
        Self { key: String::new(), name: String::new(), library: String::new(), block: String::new(), like: String::new(), class: "UnknownItem".into(), cat: Cat::Mark, w: 10.0, h: 10.0, draw: String::new(), ports: vec![], prefix: String::new(), inline: false, terminal: false }
    }
}

/// A library file (`.dschemalib`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Library {
    pub format: u32,
    /// What it is called: the user's choice, renamed freely.
    pub name: String,
    /// What its symbols' keys are made from: set once (from its first name) and never changed, so a
    /// library can be renamed without its symbols changing.
    pub id: String,
    /// The file it was read from.
    pub source: String,
    pub symbols: Vec<CustomSym>,
}

pub const LIB_FORMAT: u32 = 1;
const MAX_SYMS: usize = 2000;
const MAX_DRAW: usize = 200_000;

/// A name made safe for a key: letters, digits and dashes, lower case.
pub fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars().flat_map(|c| c.to_lowercase()) {
        if c.is_ascii_alphanumeric() {
            o.push(c);
        } else if !o.ends_with('-') {
            o.push('-');
        }
    }
    let o = o.trim_matches('-').to_string();
    crate::clip(if o.is_empty() { "symbol" } else { &o }, 60)
}

// ---------------------------------------------------------------- the registry

struct Entry {
    sym: &'static Sym,
    def: CustomSym,
}

static REG: RwLock<Vec<Entry>> = RwLock::new(Vec::new());

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// Makes a library symbol known to the engine (and so drawable). The same definition twice is
/// kept once; a changed one replaces the old.
pub fn register(c: &CustomSym) {
    let mut reg = REG.write().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = reg.iter().find(|e| e.def.key == c.key) {
        if e.def == *c {
            return;
        }
    }
    let ports: Vec<Port> = c.ports.iter().map(|q| Port { x: q.x, y: q.y, dir: q.dir % 4, name: leak(&q.name), signal: q.signal }).collect();
    let sym: &'static Sym = Box::leak(Box::new(Sym { key: leak(&c.key), name: leak(&c.name), cat: c.cat, w: c.w, h: c.h, ports, draw: leak(&c.draw), prefix: leak(&c.prefix), inline: c.inline, terminal: c.terminal, rare: false, variant: false, body: "", act: "" }));
    reg.retain(|e| e.def.key != c.key);
    reg.push(Entry { sym, def: c.clone() });
}

/// A registered library symbol.
pub fn get(key: &str) -> Option<&'static Sym> {
    if !key.starts_with("x.") {
        return None;
    }
    builtin_once();
    REG.read().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.def.key == key).map(|e| e.sym)
}

/// A registered library symbol's definition.
pub fn definition(key: &str) -> Option<CustomSym> {
    builtin_once();
    REG.read().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.def.key == key).map(|e| e.def.clone())
}

/// Every registered library symbol.
pub fn registered() -> Vec<&'static Sym> {
    builtin_once();
    REG.read().unwrap_or_else(|e| e.into_inner()).iter().map(|e| e.sym).collect()
}

// ---------------------------------------------------------------- built-in sets

/// The name of the second built-in set of drawings.
pub const ALT_SET: &str = "Datum Schema, second set";
const ALT_PREFIX: &str = "x.datum-alt.";

/// The second set's drawings, our own: (symbol it stands for, drawing). The same size and the same
/// connection points as the first set's, so a project drawn with either keeps every line.
const ALT: &[(&str, &str)] = &[
    ("gate", "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -2.5; l -1.4 -2.5 1.4 -2.5"),
    ("globe", "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; c 0 0 1.4; l 0 -1.4 0 -2.5; l -1.4 -2.5 1.4 -2.5"),
    ("ball", "l -4 0 -2.4 0; l 2.4 0 4 0; c 0 0 2.4; l -1.2 -1.2 -1.2 1.2; l 1.2 -1.2 1.2 1.2"),
    ("butterfly", "l -4 0 -2.6 0; l 2.6 0 4 0; c 0 0 2.6; l -1.8 1.8 1.8 -1.8; fc 0 0 0.6"),
    ("plug", "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; r -1 -1.8 2 3.6"),
    ("check", "l -4 0 -2.5 0; l 2.5 0 4 0; p -2.5 -2.5 2.5 -2.5 2.5 2.5 -2.5 2.5; l -2.5 2.5 2.5 -2.5; l 0.8 -1.2 2.5 0 0.8 1.2"),
    ("cv_pneu", "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -5; r -3 -8 6 3"),
    ("pump_cent", "c 0 0 6; l 0 -6 8 -6; p -2.5 -3.5 4 0 -2.5 3.5"),
    ("hx_fixed", "r -16 -6 32 12; l -20 0 -16 0 -12 -4 -6 4 0 -4 6 4 12 -4 16 0 20 0"),
    ("hx_u", "l -16 -6 12 -6; l -16 6 12 6; e 12 0 4 6 -90 90; l -16 -6 -16 6; l -20 -3 9 -3; a 9 0 3 -90 90; l 9 3 -20 3"),
];

/// The built-in sets of drawings beyond Datum Schema's own, as libraries (not files): chosen per
/// project under the drawing standard like any library.
pub fn builtin_sets() -> Vec<Library> {
    let symbols = ALT
        .iter()
        .filter_map(|(base, draw)| {
            let s = symbols::builtin(base)?;
            Some(CustomSym {
                key: format!("{ALT_PREFIX}{base}"),
                name: s.name.to_string(),
                library: ALT_SET.into(),
                block: format!("ALT_{}", base.to_uppercase()),
                like: base.to_string(),
                class: crate::classes::for_symbol(base).map_or_else(|| base.to_string(), |c| c.name.clone()),
                cat: s.cat,
                w: s.w,
                h: s.h,
                draw: draw.to_string(),
                ports: s.ports.iter().map(|q| CPort { x: q.x, y: q.y, dir: q.dir, name: q.name.to_string(), signal: q.signal }).collect(),
                prefix: s.prefix.to_string(),
                inline: s.inline,
                terminal: s.terminal,
            })
        })
        .collect();
    vec![Library { format: LIB_FORMAT, name: ALT_SET.into(), id: "datum-alt".into(), source: String::new(), symbols }]
}

/// Registers the built-in sets once, so their symbols are always drawable.
fn builtin_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| builtin_sets().iter().flat_map(|l| l.symbols.iter()).for_each(register));
}

/// The built-in sets, each with its drawings as SVG.
pub fn builtin_views() -> Vec<LibView> {
    builtin_sets().into_iter().map(|l| view("", l, vec![])).collect()
}

// ---------------------------------------------------------------- drawing language

fn n(v: f64) -> String {
    crate::fmt_num((v * 1000.0).round() / 1000.0)
}

/// Primitives to the symbol language.
pub fn to_draw(ps: &[Prim]) -> String {
    let mut out: Vec<String> = vec![];
    for p in ps {
        match p {
            Prim::Poly { pts, closed, fill, dash, .. } if pts.len() >= 2 => {
                let op = if *fill { "f" } else if *dash { "d" } else if *closed { "p" } else { "l" };
                out.push(format!("{op} {}", pts.iter().map(|q| format!("{} {}", n(q[0]), n(q[1]))).collect::<Vec<_>>().join(" ")));
            }
            Prim::Circle { c, r, fill, .. } => out.push(format!("{} {} {} {}", if *fill { "fc" } else { "c" }, n(c[0]), n(c[1]), n(*r))),
            Prim::Arc { c, r, a0, a1, .. } => out.push(format!("a {} {} {} {} {}", n(c[0]), n(c[1]), n(*r), n(*a0), n(*a1))),
            Prim::Text { p, h, s, anchor, .. } => {
                let t: String = s.chars().filter(|c| *c != ';' && !c.is_control()).collect();
                if !t.trim().is_empty() {
                    let op = ["tl", "t", "tr"][(*anchor as usize).min(2)];
                    out.push(format!("{op} {} {} {} {}", n(p[0]), n(p[1]), n(*h), t.trim()));
                }
            }
            _ => {}
        }
    }
    out.join("; ")
}

// ---------------------------------------------------------------- checking a library

/// A library made sound: names clipped, keys unique and namespaced, sizes and ports in range,
/// drawings that parse. Returns it with what was changed, in words.
pub fn validate(mut lib: Library) -> (Library, Vec<String>) {
    let mut w = vec![];
    lib.format = LIB_FORMAT;
    lib.name = crate::clip(lib.name.trim(), 80);
    if lib.name.is_empty() {
        lib.name = "Library".into();
    }
    if lib.symbols.len() > MAX_SYMS {
        w.push(format!("Only the first {MAX_SYMS} symbols were kept."));
        lib.symbols.truncate(MAX_SYMS);
    }
    if lib.id.trim().is_empty() || slug(&lib.id) != lib.id {
        lib.id = slug(if lib.id.trim().is_empty() { &lib.name } else { &lib.id });
    }
    if lib.id.is_empty() {
        lib.id = "library".into();
    }
    let ls = lib.id.clone();
    let mut keys = std::collections::HashSet::new();
    let before = lib.symbols.len();
    lib.symbols.retain(|s| !s.draw.trim().is_empty() && s.draw.len() <= MAX_DRAW && !symbols::parse(&s.draw).is_empty());
    if lib.symbols.len() < before {
        w.push(format!("{} symbols with no drawing were left out.", before - lib.symbols.len()));
    }
    for s in &mut lib.symbols {
        s.library = lib.name.clone();
        let base = format!("x.{ls}.{}", slug(if s.block.is_empty() { &s.name } else { &s.block }));
        let mut key = base.clone();
        let mut k = 2;
        while !keys.insert(key.clone()) {
            key = format!("{base}-{k}");
            k += 1;
        }
        s.key = key;
        clean(s);
    }
    (lib, w)
}

/// One symbol's names, sizes, class and ports brought into range.
fn clean(s: &mut CustomSym) {
    s.name = crate::clip(s.name.trim(), 120);
    s.block = crate::clip(&s.block, 120);
    s.library = crate::clip(&s.library, 80);
    if !s.like.is_empty() && symbols::builtin(&s.like).is_none() {
        s.like.clear();
    }
    if crate::classes::get(&s.class).is_none() {
        s.class = if s.like.is_empty() { "UnknownItem".into() } else { crate::classes::class_name_for(&s.like) };
    }
    let fix = |v: f64, d: f64| if v.is_finite() && v > 0.5 && v < 400.0 { v } else { d };
    s.w = fix(s.w, 10.0);
    s.h = fix(s.h, 10.0);
    s.prefix = crate::clip(s.prefix.trim(), 8);
    // Equipment with added nozzles can carry up to 60.
    s.ports.truncate(64);
    for q in &mut s.ports {
        q.x = if q.x.is_finite() { q.x.clamp(-s.w / 2.0, s.w / 2.0) } else { 0.0 };
        q.y = if q.y.is_finite() { q.y.clamp(-s.h / 2.0, s.h / 2.0) } else { 0.0 };
        q.dir %= 4;
        q.name = crate::clip(q.name.trim(), 30);
        if q.name.is_empty() {
            q.name = "port".into();
        }
    }
    // In-line means exactly two process ports.
    if s.inline && s.ports.iter().filter(|q| !q.signal).count() != 2 {
        s.inline = false;
    }
}

/// A project's copies of library symbols checked, keeping their keys: those without a library
/// key or a drawing are dropped (said in words), duplicates kept once.
pub fn check_copies(v: Vec<CustomSym>) -> (Vec<CustomSym>, Vec<String>) {
    let mut keys = std::collections::HashSet::new();
    let n = v.len();
    let mut out: Vec<CustomSym> = v.into_iter().take(MAX_SYMS).filter(|s| s.key.starts_with("x.") && s.key.len() <= 200 && !s.draw.trim().is_empty() && s.draw.len() <= MAX_DRAW && !symbols::parse(&s.draw).is_empty() && keys.insert(s.key.clone())).collect();
    out.iter_mut().for_each(clean);
    let w = if out.len() < n { vec![format!("{} library symbols in the file could not be read and were left out.", n - out.len())] } else { vec![] };
    (out, w)
}

/// The direction a port at (x, y) on a w × h box leaves it: towards the nearest side.
pub fn side_dir(x: f64, y: f64, w: f64, h: f64) -> u8 {
    let d = [(w / 2.0 - x, 0u8), (h / 2.0 - y, 1), (x + w / 2.0, 2), (y + h / 2.0, 3)];
    d.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1)
}

// ---------------------------------------------------------------- reading a legend

/// Words of a description or block name, with the abbreviations of legends spelled out.
fn words(s: &str) -> Vec<String> {
    let mut v = vec![];
    let low = s.to_lowercase().replace("hand wheel", "handwheel").replace("hand-wheel", "handwheel");
    let raw: Vec<&str> = low.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // "FUNCT BL" is a function block, not a battery limit (0.11.17).
    let function = raw.iter().any(|w| matches!(*w, "funct" | "func" | "function" | "fn"));
    for w in raw {
        let exp: &[&str] = match w {
            "bl" if function => &["block"],
            // Instruments by kind and place (ISA-5.1, 0.11.18).
            "disc" | "discrete" if function => &["instrument"],
            "comp" | "computer" | "computing" if function => &["computer"],
            "single" | "access" | "accessible" | "loc" | "location" | "in" if function => &[],
            "prime" | "primary" | "main" => &["control", "room"],
            "aux" | "auxiliary" => &["local", "panel"],
            "inaccess" | "inaccessible" | "behind" => &["behind"],
            "auxin" => &["behind", "local", "panel"],
            "sel" | "selector" => &["select"],
            "mult" | "multiplying" | "multiplier" => &["multiply"],
            "div" | "dividing" | "divider" => &["divide"],
            "subtr" | "subtracting" | "subtraction" => &["subtract"],
            "rev" | "reversing" => &["reverse"],
            "lim" | "limiter" => &["limit"],
            "conv" | "converter" | "convert" | "conversion" => &["converter"],
            "pb" | "pushbutton" => &["push", "button"],
            "lg" | "gaugeglass" => &["level", "gauge", "glass"],
            "variable" | "va" => &["variable", "area"],
            "funct" | "func" | "fn" => &["function"],
            "act" | "actr" | "actuated" | "operated" | "operator" => &["actuator"],
            "cyl" | "cylinder" => &["piston"],
            "hw" => &["handwheel"],
            "inline" => &["in", "line"],
            "sov" | "sol" => &["solenoid"],
            "mov" => &["motor", "actuator"],
            "eh" | "electrohydraulic" => &["electro", "hydraulic"],
            "dbb" => &["double", "block", "bleed"],
            "blank" | "blk" => &["blind"],
            "fig8" | "figure8" => &["spectacle"],
            "2" => &["two"],
            "3" => &["three"],
            "4" => &["four"],
            "vlv" | "valv" | "vv" | "valves" => &["valve"],
            "cv" => &["control", "valve"],
            "psv" | "prv" | "srv" | "relief" | "safety" => &["safety", "valve"],
            "pmp" | "pumps" => &["pump"],
            "cent" | "centr" => &["centrifugal"],
            "comp" | "compr" | "cmp" => &["compressor"],
            "exch" | "hx" | "hex" | "exchanger" | "heatexchanger" => &["exchanger"],
            "ko" | "knockout" => &["knock", "out"],
            "inst" | "instr" | "instruments" => &["instrument"],
            "xmtr" | "tx" | "transmitter" => &["transmitter", "instrument"],
            "chk" | "nrv" | "nonreturn" | "ckv" => &["check"],
            "bfv" | "bfly" => &["butterfly"],
            "glb" => &["globe"],
            "gv" => &["gate", "valve"],
            "bv" => &["ball", "valve"],
            "rd" | "burst" | "bursting" => &["rupture", "disc"],
            "disk" => &["disc"],
            "str" | "strnr" => &["strainer"],
            "red" | "reducer" | "conc" => &["reducer", "concentric"],
            "ecc" => &["eccentric"],
            "dcs" | "shared" => &["shared", "display"],
            "plc" => &["programmable", "logic"],
            "field" | "fld" => &["field", "mounted"],
            "local" => &["local", "panel"],
            "vsl" | "vessel" | "vertical" => &["vessel"],
            "tk" | "tank" => &["tank"],
            "col" | "tower" | "column" => &["column"],
            "blower" => &["fan"],
            "mtr" | "motor" => &["motor"],
            "trb" => &["turbine"],
            "aircooler" | "fin" | "fan-cooled" => &["air", "cooler"],
            "opc" | "offpage" | "continuation" | "cont" => &["off", "page"],
            "bl" | "battery" => &["battery", "limit"],
            "sg" => &["sight", "glass"],
            "ro" => &["restriction", "orifice"],
            "fe" | "orifice" => &["orifice"],
            "mag" | "magnetic" => &["magnetic"],
            "tw" | "thermowell" => &["thermowell"],
            "ps" => &["pressure"],
            "with" | "and" | "the" | "of" | "type" | "symbol" | "sym" | "pid" | "p" | "id" | "general" | "typ" => &[],
            other => {
                v.push(other.trim_end_matches('s').to_string());
                continue;
            }
        };
        v.extend(exp.iter().map(|x| x.to_string()));
    }
    v.sort();
    v.dedup();
    v
}

/// The Datum Schema symbol a description and block name most likely stand for, with a score
/// from 0 to 1.
pub fn suggest(desc: &str, block: &str) -> Option<(&'static str, f64)> {
    let mine: Vec<String> = words(&format!("{desc} {block}"));
    // An actuator drawn on its own goes on a valve drawn under it: not a valve by itself.
    let body = ["valve", "gate", "globe", "ball", "butterfly", "plug", "needle", "angle", "knife", "pinch", "slide", "check"];
    if mine.is_empty() || (mine.iter().any(|w| w == "actuator" || w == "handwheel") && !mine.iter().any(|w| body.contains(&w.as_str()))) {
        return None;
    }
    let mut best: Option<(&'static str, f64)> = None;
    for s in symbols::all() {
        let class = crate::classes::for_symbol(s.key).map(|c| c.label.clone()).unwrap_or_default();
        let theirs = words(&format!("{} {} {}", s.name, s.key.replace('_', " "), class));
        let common = mine.iter().filter(|w| theirs.contains(w)).count() as f64;
        if common == 0.0 {
            continue;
        }
        let score = common / ((mine.len() as f64) * (theirs.len() as f64)).sqrt();
        if best.is_none_or(|b| score > b.1) {
            best = Some((s.key, score));
        }
    }
    best.filter(|b| b.1 >= 0.25)
}

/// Snaps a point to the nearest place on a drawing (a vertex or a point on a line), within `tol`.
fn snap(ps: &[Prim], q: [f64; 2], tol: f64) -> [f64; 2] {
    let mut best = (tol, q);
    let mut try_pt = |p: [f64; 2]| {
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        if d < best.0 {
            best = (d, p);
        }
    };
    for p in ps {
        match p {
            Prim::Poly { pts, .. } => {
                for w in pts.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l2 = dx * dx + dy * dy;
                    let t = if l2 > 0.0 { (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                    try_pt([a[0] + t * dx, a[1] + t * dy]);
                }
                pts.iter().for_each(|p| try_pt(*p));
            }
            Prim::Circle { c, r, .. } => {
                let (dx, dy) = (q[0] - c[0], q[1] - c[1]);
                let d = dx.hypot(dy).max(1e-9);
                try_pt([c[0] + dx / d * r, c[1] + dy / d * r]);
            }
            _ => {}
        }
    }
    best.1
}

/// Ports for a drawing of w × h that stands for `like`: the built-in symbol's ports, placed at the
/// same relative places and snapped onto the client's drawing.
pub fn ports_like(like: &Sym, ps: &[Prim], w: f64, h: f64) -> Vec<CPort> {
    like.ports
        .iter()
        .map(|q| {
            let at = [q.x / like.w.max(1e-9) * w, q.y / like.h.max(1e-9) * h];
            let p = snap(ps, at, 0.2 * w.max(h));
            let (x, y) = (p[0].clamp(-w / 2.0, w / 2.0), p[1].clamp(-h / 2.0, h / 2.0));
            CPort { x, y, dir: q.dir, name: q.name.to_string(), signal: q.signal }
        })
        .collect()
}

/// A symbol drafted from a drawing: centred, sized, with a class and ports from `like`.
pub fn draft(mut ps: Vec<Prim>, name: &str, block: &str, like: Option<&str>) -> Option<CustomSym> {
    let b = dxfin::bbox(&ps.iter().filter(|p| !matches!(p, Prim::Text { .. })).cloned().collect::<Vec<_>>())?;
    let (cw, ch) = (b[2] - b[0], b[3] - b[1]);
    let like_sym = like.and_then(symbols::builtin);
    // Legends are drawn at any scale: a symbol much larger or smaller than ours is brought to
    // the size of the one it stands for (12 mm across without one).
    let target = like_sym.map_or(12.0, |s| s.w.max(s.h));
    let size = cw.max(ch);
    let k = if !(2.0..=80.0).contains(&size) && size > 1e-9 { target / size } else { 1.0 };
    dxfin::transform(&mut ps, [-(b[0] + b[2]) / 2.0, -(b[1] + b[3]) / 2.0], k);
    let (w, h) = ((cw * k).max(1.0), (ch * k).max(1.0));
    let mut s = CustomSym { name: name.to_string(), block: block.to_string(), w, h, draw: to_draw(&ps), ..CustomSym::default() };
    if let Some(l) = like_sym {
        s.like = l.key.to_string();
        s.class = crate::classes::class_name_for(l.key);
        s.cat = l.cat;
        s.prefix = l.prefix.to_string();
        s.inline = l.inline;
        s.terminal = l.terminal;
        s.ports = ports_like(l, &ps, w, h);
    }
    Some(s)
}

/// What a legend scan found.
#[derive(Clone, Debug, Serialize, Default)]
pub struct Scan {
    pub library: Library,
    pub warnings: Vec<String>,
}

fn pretty(block: &str) -> String {
    let s: String = block.chars().map(|c| if c == '_' || c == '-' || c == '.' { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// Reads a legend sheet (DXF): every block placed on it becomes a symbol, described by the text
/// beside it (or its attributes, or its block name), with a suggested Datum Schema symbol.
/// A legend's symbols drawn as loose shapes: shapes within a millimetre of each other are one
/// symbol (lines longer than 60 mm, such as a table's rules, are left out), 2 to 60 mm across,
/// with the text to its right on its row as its description; texts inside it (an instrument's
/// letters) are part of it.
fn loose_symbols(d: &dxfin::Dxf, texts: &[([f64; 2], f64, String)]) -> Vec<CustomSym> {
    let mm = d.mm;
    let mut shapes: Vec<(usize, [f64; 4])> = vec![];
    for (i, e) in d.ents.iter().enumerate() {
        let b = match e {
            Ent::Poly { pts, .. } if pts.len() >= 2 => {
                let xs = pts.iter().map(|p| p[0] * mm);
                let ys = pts.iter().map(|p| -p[1] * mm);
                [xs.clone().fold(f64::MAX, f64::min), ys.clone().fold(f64::MAX, f64::min), xs.fold(f64::MIN, f64::max), ys.fold(f64::MIN, f64::max)]
            }
            Ent::Circle { c, r } => [c[0] * mm - r * mm, -c[1] * mm - r * mm, c[0] * mm + r * mm, -c[1] * mm + r * mm],
            _ => continue,
        };
        if (b[2] - b[0]).max(b[3] - b[1]) <= 60.0 {
            shapes.push((i, b));
        }
        if shapes.len() > 6000 {
            return vec![];
        }
    }
    // Union-find over shapes that touch (within 1 mm).
    let mut up: Vec<usize> = (0..shapes.len()).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let g = 1.0;
    for a in 0..shapes.len() {
        for b in a + 1..shapes.len() {
            let (p, q) = (shapes[a].1, shapes[b].1);
            if p[0] - g <= q[2] && q[0] - g <= p[2] && p[1] - g <= q[3] && q[1] - g <= p[3] {
                let (ra, rb) = (root(&mut up, a), root(&mut up, b));
                if ra != rb {
                    up[ra] = rb;
                }
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for k in 0..shapes.len() {
        let r = root(&mut up, k);
        groups.entry(r).or_default().push(k);
    }
    let mut out = vec![];
    let mut seen_names = std::collections::HashSet::new();
    let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
    groups.sort_by(|a, b| { let (pa, pb) = (shapes[a[0]].1, shapes[b[0]].1); pa[1].total_cmp(&pb[1]).then(pa[0].total_cmp(&pb[0])) });
    for g in groups {
        let b = g.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |acc, k| { let s = shapes[*k].1; [acc[0].min(s[0]), acc[1].min(s[1]), acc[2].max(s[2]), acc[3].max(s[3])] });
        let size = (b[2] - b[0]).max(b[3] - b[1]);
        if !(2.0..=60.0).contains(&size) {
            continue;
        }
        let (x1, ymid, hh) = (b[2], (b[1] + b[3]) / 2.0, (b[3] - b[1]).max(2.0));
        let Some(desc) = texts.iter().filter(|t| t.0[0] >= x1 - 0.5 && (t.0[1] - ymid).abs() <= hh.max(t.1 * 1.5) && t.0[0] - x1 < 120.0).min_by(|a, c| (a.0[0] - x1).total_cmp(&(c.0[0] - x1))).map(|t| t.2.trim().to_string()).filter(|t| t.len() > 2) else { continue };
        if !seen_names.insert(desc.to_lowercase()) {
            continue;
        }
        let mut ents: Vec<Ent> = g.iter().map(|k| d.ents[shapes[*k].0].clone()).collect();
        // Texts inside it are part of it.
        for e in &d.ents {
            if let Ent::Text { p, .. } = e {
                let q = [p[0] * mm, -p[1] * mm];
                if q[0] > b[0] && q[0] < b[2] && q[1] > b[1] && q[1] < b[3] {
                    ents.push(e.clone());
                }
            }
        }
        let mut ps = vec![];
        dxfin::flatten(d, &ents, Tf::ID, &mut ps, 0);
        let block = format!("LEGEND_{}", slug(&desc).to_uppercase());
        let like = suggest(&desc, "").map(|x| x.0);
        if let Some(s) = draft(ps, &desc, &block, like) {
            out.push(s);
        }
        if out.len() >= MAX_SYMS {
            break;
        }
    }
    out
}

pub fn scan_legend(text: &str, name: &str) -> Result<Scan, String> {
    let (d, mut warnings) = dxfin::load(text)?;
    // Texts of the sheet, in millimetres with y down.
    let texts: Vec<([f64; 2], f64, String)> = d
        .ents
        .iter()
        .filter_map(|e| match e {
            Ent::Text { p, h, s, .. } => Some(([p[0] * d.mm, -p[1] * d.mm], h * d.mm, s.clone())),
            _ => None,
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    let mut symbols_out = vec![];
    let mut big = 0;
    for e in &d.ents {
        let Ent::Insert { name: block, p, sx, sy, attribs, .. } = e else { continue };
        if block.starts_with('*') || !seen.insert(block.clone()) {
            continue;
        }
        let Some(ents) = d.blocks.get(block) else { continue };
        let mut ps = vec![];
        dxfin::flatten(&d, ents, Tf::insert([0.0, 0.0], sx.abs().max(1e-9), sy.abs().max(1e-9), 0.0), &mut ps, 0);
        let Some(b) = dxfin::bbox(&ps.iter().filter(|p| !matches!(p, Prim::Text { .. })).cloned().collect::<Vec<_>>()) else { continue };
        let size = (b[2] - b[0]).max(b[3] - b[1]);
        if size > 150.0 {
            // A frame or title block, not a symbol.
            big += 1;
            continue;
        }
        // The text beside it: to its right, on its row.
        let at = [p[0] * d.mm, -p[1] * d.mm];
        let (x1, ymid, hh) = (at[0] + b[2], at[1] + (b[1] + b[3]) / 2.0, (b[3] - b[1]).max(2.0));
        let beside = texts
            .iter()
            .filter(|t| t.0[0] >= x1 - 1.0 && (t.0[1] - ymid).abs() <= hh.max(t.1 * 1.5) && t.0[0] - x1 < 25.0 * size.max(5.0))
            .min_by(|a, b2| (a.0[0] - x1).total_cmp(&(b2.0[0] - x1)))
            .map(|t| t.2.clone());
        let attr = attribs.iter().map(|a| a.value.trim()).filter(|v| v.len() > 3).collect::<Vec<_>>().join(" ");
        let desc = beside.or((!attr.is_empty()).then_some(attr)).unwrap_or_else(|| pretty(block));
        let like = suggest(&desc, block).map(|x| x.0);
        if let Some(s) = draft(ps, &desc, block, like) {
            symbols_out.push(s);
        }
    }
    if big > 0 {
        warnings.push(format!("{big} large blocks (frames or title blocks) were left out."));
    }
    // No blocks (a PDF, or a drawing whose blocks were exploded): each group of shapes drawn
    // together, with its description beside it, is a symbol.
    if symbols_out.is_empty() {
        symbols_out = loose_symbols(&d, &texts);
        if !symbols_out.is_empty() {
            warnings.push(format!("The legend has no blocks: {} symbols were read from the shapes drawn beside each description. Check each one's points.", symbols_out.len()));
        }
    }
    if symbols_out.is_empty() {
        return Err("No symbols were found: a legend sheet has its symbols (blocks, or shapes drawn together) each with its description beside it.".into());
    }
    if !d.skipped.is_empty() {
        warnings.push(format!("Not read: {}.", d.skipped.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(", ")));
    }
    let unmatched = symbols_out.iter().filter(|s| s.like.is_empty()).count();
    if unmatched > 0 {
        warnings.push(format!("{unmatched} symbols could not be matched to a Datum Schema symbol: choose what each stands for."));
    }
    let (library, mut w) = validate(Library { format: LIB_FORMAT, name: name.to_string(), id: String::new(), source: String::new(), symbols: symbols_out });
    warnings.append(&mut w);
    Ok(Scan { library, warnings })
}

// ---------------------------------------------------------------- library files

/// A library as the window shows it: its file name, the library, and each symbol's picture.
#[derive(Clone, Debug, Serialize, Default)]
pub struct LibView {
    pub file: String,
    pub library: Library,
    pub svgs: Vec<String>,
    pub warnings: Vec<String>,
}

/// A symbol's drawing as SVG (shapes, then its letters).
pub fn svg_of(c: &CustomSym) -> String {
    symbols::svg(&symbols::parse(&c.draw))
}

pub fn view(file: &str, library: Library, warnings: Vec<String>) -> LibView {
    let svgs = library.symbols.iter().map(svg_of).collect();
    LibView { file: file.to_string(), library, svgs, warnings }
}

/// Reads a library file: checked, its symbols registered.
pub fn read_file(path: &std::path::Path) -> Result<Library, String> {
    let text = crate::doc::read_limited(path)?;
    let lib: Library = serde_json::from_str(&text).map_err(|e| format!("{} is not a Datum Schema symbol library ({e}).", path.display()))?;
    if lib.format > LIB_FORMAT {
        return Err(format!("{} was saved by a newer Datum Schema; update to use it.", path.display()));
    }
    let (lib, _) = validate(lib);
    lib.symbols.iter().for_each(register);
    Ok(lib)
}

/// Every library in a folder (files ending .dschemalib), read and registered; files that cannot
/// be read are skipped.
pub fn load_dir(dir: &std::path::Path) -> Vec<LibView> {
    let mut v: Vec<LibView> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "dschemalib"))
        .filter_map(|e| read_file(&e.path()).ok().map(|l| view(&e.file_name().to_string_lossy(), l, vec![])))
        .collect();
    v.sort_by_key(|a| a.library.name.to_lowercase());
    v
}

/// Saves a library in a folder as "<name>.dschemalib" (replacing `old`, its previous file, when
/// renamed). A different library already saved under the name is not overwritten.
pub fn save(dir: &std::path::Path, lib: Library, old: Option<&str>) -> Result<LibView, String> {
    let (lib, w) = validate(lib);
    let file = format!("{}.dschemalib", slug(&lib.name));
    let path = dir.join(&file);
    if path.exists() && old != Some(file.as_str()) {
        return Err(format!("There is already a library called {}; give this one another name.", lib.name));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not save the library: {e}"))?;
    let text = serde_json::to_string_pretty(&lib).map_err(|e| e.to_string())?;
    crate::doc::write_atomic(&path, text.as_bytes())?;
    if let Some(o) = old.filter(|o| *o != file && !o.contains(['/', '\\'])) {
        let _ = std::fs::remove_file(dir.join(o));
    }
    lib.symbols.iter().for_each(register);
    Ok(view(&file, lib, w))
}

/// A library symbol made to stand for another of our symbols (or none): its class, category,
/// prefix and in-line flag follow, and its ports are suggested afresh from the new one.
pub fn restyle(mut c: CustomSym, like: &str) -> CustomSym {
    let ps = symbols::parse(&c.draw);
    match symbols::builtin(like) {
        Some(l) => {
            c.like = l.key.to_string();
            c.class = crate::classes::class_name_for(l.key);
            c.cat = l.cat;
            c.prefix = l.prefix.to_string();
            c.inline = l.inline;
            c.terminal = l.terminal;
            c.ports = ports_like(l, &ps, c.w, c.h);
        }
        None => {
            c.like.clear();
            c.class = "UnknownItem".into();
            c.inline = false;
        }
    }
    c
}

/// A connection point placed by hand on a symbol: snapped onto its drawing, inside its box, and
/// leaving towards the nearest side.
pub fn port_at(draw: &str, w: f64, h: f64, x: f64, y: f64) -> CPort {
    let ps = symbols::parse(draw);
    let q = snap(&ps, [x, y], 0.12 * w.max(h));
    let (x, y) = (q[0].clamp(-w / 2.0, w / 2.0), q[1].clamp(-h / 2.0, h / 2.0));
    CPort { x, y, dir: side_dir(x, y, w, h), name: String::new(), signal: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library kept in the project: registered when the project is read, renamed freely (its
    /// symbols keep their keys), left out of the panel by its id, and saved with the file.
    #[test]
    fn a_library_kept_in_the_project() {
        let lib = scan_legend(crate::dxfin::tests::SAMPLE, "Job 4711 legend").unwrap().library;
        let mut d = crate::doc::Doc::new(crate::model::Project::new());
        let mut st = d.p.settings.clone();
        st.libraries.push(lib.clone());
        st.libs_off.push(lib.id.clone());
        d.apply(crate::doc::Op::SetSettings { settings: Box::new(st) }).unwrap();
        let key = d.p.settings.libraries[0].symbols[0].key.clone();
        assert!(key.starts_with("x.job-4711-legend."), "{key}");
        assert!(symbols::get(&key).is_some());
        let mut st = d.p.settings.clone();
        st.libraries[0].name = "Client B, job 4711".into();
        d.apply(crate::doc::Op::SetSettings { settings: Box::new(st) }).unwrap();
        assert_eq!(d.p.settings.libraries[0].symbols[0].key, key);
        assert_eq!(d.p.settings.libraries[0].symbols[0].library, "Client B, job 4711");
        let dir = std::env::temp_dir().join(format!("dschema-projlib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.dschema");
        crate::file::write(&path, &d.p, &[]).unwrap();
        let (back, _, _) = crate::file::read(&path).unwrap();
        assert_eq!(back.settings.libraries, d.p.settings.libraries);
        assert_eq!(back.settings.libs_off, vec![lib.id.clone()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A legend with no blocks: each symbol drawn as loose lines, its description to the right,
    /// inside a table whose rules are long lines.
    #[test]
    fn a_legend_with_no_blocks_is_read_from_its_shapes() {
        let mut e = String::new();
        let poly = |e: &mut String, pts: &[[f64; 2]], closed: bool| {
            e.push_str(&format!("0\nLWPOLYLINE\n8\nLEG\n90\n{}\n70\n{}\n", pts.len(), u8::from(closed)));
            for p in pts {
                e.push_str(&format!("10\n{}\n20\n{}\n", p[0], p[1]));
            }
        };
        let text = |e: &mut String, x: f64, y: f64, s: &str| e.push_str(&format!("0\nTEXT\n8\nLEG\n10\n{x}\n20\n{y}\n40\n2.5\n1\n{s}\n"));
        // Table rules.
        poly(&mut e, &[[0.0, 0.0], [200.0, 0.0]], false);
        poly(&mut e, &[[0.0, 60.0], [200.0, 60.0]], false);
        poly(&mut e, &[[30.0, 0.0], [30.0, 60.0]], false);
        // A gate valve (bow tie) and its description.
        poly(&mut e, &[[10.0, 47.5], [10.0, 52.5], [14.0, 50.0]], true);
        poly(&mut e, &[[18.0, 47.5], [18.0, 52.5], [14.0, 50.0]], true);
        text(&mut e, 35.0, 49.0, "GATE VALVE");
        // A centrifugal pump: a circle with its discharge and base.
        e.push_str("0\nCIRCLE\n8\nLEG\n10\n14\n20\n30\n40\n6\n");
        poly(&mut e, &[[14.0, 36.0], [22.0, 36.0]], false);
        poly(&mut e, &[[9.5, 26.0], [8.0, 22.0], [20.0, 22.0], [18.5, 26.0]], false);
        text(&mut e, 35.0, 29.0, "CENTRIFUGAL PUMP");
        // A bubble with letters inside, described.
        e.push_str("0\nCIRCLE\n8\nLEG\n10\n14\n20\n10\n40\n5.5\n");
        text(&mut e, 12.0, 10.0, "PI");
        text(&mut e, 35.0, 9.0, "PRESSURE GAUGE, FIELD MOUNTED INSTRUMENT");
        let dxf = format!("0\nSECTION\n2\nENTITIES\n{e}0\nENDSEC\n0\nEOF\n");
        let sc = scan_legend(&dxf, "Loose").unwrap();
        let names: Vec<(&str, &str)> = sc.library.symbols.iter().map(|s| (s.name.as_str(), s.like.as_str())).collect();
        assert_eq!(sc.library.symbols.len(), 3, "{names:?}");
        assert!(names.contains(&("GATE VALVE", "gate")), "{names:?}");
        assert!(names.iter().any(|n| n.0 == "CENTRIFUGAL PUMP" && n.1 == "pump_cent"), "{names:?}");
        assert!(sc.warnings.iter().any(|w| w.contains("no blocks")));
        // The pump took its base and discharge with it; the table rules are in none.
        let pump = sc.library.symbols.iter().find(|s| s.name == "CENTRIFUGAL PUMP").unwrap();
        assert!(pump.h > 12.0 && pump.w < 30.0, "{} × {}", pump.w, pump.h);
        // Their block names come from their descriptions.
        assert!(sc.library.symbols.iter().all(|s| s.block.starts_with("LEGEND_")));
    }

    #[test]
    fn our_own_legend_sheet_reads_as_a_library() {
        // The pump example's legend sheet, exported as DXF: our symbols as blocks with their names.
        let mut p = crate::examples::get("pump").unwrap();
        let id = p.id();
        p.sheets.push(crate::model::Sheet { id, number: "LEG-1".into(), legend: true, ..Default::default() });
        let s = p.sheets.last().unwrap().clone();
        let scan = scan_legend(&crate::dxf::write(&p, &s), "Client A").unwrap();
        let lib = &scan.library;
        assert!(lib.symbols.len() >= 8, "{}", lib.symbols.len());
        // Most come back as what they are.
        let right = lib.symbols.iter().filter(|c| c.block.trim_start_matches("SYM_").eq_ignore_ascii_case(&c.like)).count();
        assert!(right * 10 >= lib.symbols.len() * 8, "{right} of {}: {:?}", lib.symbols.len(), lib.symbols.iter().map(|c| (&c.block, &c.name, &c.like)).collect::<Vec<_>>());
        let gate = lib.symbols.iter().find(|c| c.like == "gate").unwrap();
        assert_eq!((gate.class.as_str(), gate.inline, gate.ports.len()), ("GateValve", true, 2));
        assert!(gate.key.starts_with("x.client-a."));
        // Ports sit on the drawing's left and right ends.
        assert!(gate.ports[0].x < -gate.w / 2.0 + 0.5 && gate.ports[1].x > gate.w / 2.0 - 0.5, "{:?}", gate.ports);
    }

    #[test]
    fn a_client_legend_by_hand() {
        let scan = scan_legend(crate::dxfin::tests::SAMPLE, "Hand").unwrap();
        let s = &scan.library.symbols[0];
        assert_eq!(s.name, "GATE VALVE FLANGED");
        assert_eq!(s.like, "gate");
        assert!(s.w > 9.0 && s.w < 11.0, "inches to millimetres: {}", s.w);
        assert!(!symbols::parse(&s.draw).is_empty());
    }

    #[test]
    fn suggestions_understand_legend_words() {
        // 0.11.17: the new bodies, piping items and actuated valves, by their usual trade names.
        for (desc, want) in [("ANGLE VALVE", "angle"), ("KNIFE GATE VALVE", "knife_gate"), ("FLOAT VALVE", "float_valve"), ("BLANK OPEN SPECTACLE", "spectacle_open"), ("GLOBE VALVE WITH DIAPHRAGM ACTUATOR", "globe-diaph"), ("BALL VALVE MOTOR OPERATED", "ball-motor"), ("HOSE CONNECTION", "hose_conn"), ("INJECTION QUILL", "quill"), ("CORROSION COUPON", "corr_coupon"), ("DOUBLE BLOCK AND BLEED VALVE", "dbb"), ("INSULATING FLANGE", "flange_ins"), ("T STRAINER", "strainer_t"), ("3-WAY VALVE", "threeway")] {
            assert_eq!(suggest(desc, "").map(|x| x.0), Some(want), "{desc}");
        }
        assert_ne!(suggest("BIAS PLUS-MINUS FUNCT BL", "").map(|x| x.0), Some("battery_limit"));
        // 0.11.19: equipment; a handwheel drawn on its own is not a valve (or a hand pump).
        assert_eq!(suggest("HANDWHEEL", ""), None);
        for (desc, want) in [("VERTICAL INLINE PUMP", "pump_vil"), ("GATE HAND WHEEL", "gate-hw"), ("SPHERICAL TANK", "tank_sphere"), ("EXTERNAL FLOATING ROOF TANK", "tank_float_ext"), ("INTERNAL FLOATING ROOF TANK", "tank_float_int"), ("GEAR PUMP", "pump_gear"), ("SCREW PUMP", "pump_screw"), ("RECIPROCATING PUMP", "pump_recip"), ("DIAPHRAGM PUMP", "pump_diaph"), ("GAS TURBINE", "gas_turbine"), ("DIESEL ENGINE", "engine_diesel"), ("EJECTOR", "ejector"), ("STATIC MIXER", "static_mixer"), ("SCRAPER LAUNCHER RECEIVER", "scraper"), ("DOUBLE PIPE HEAT EXCHANGER", "hx_double_pipe"), ("SPIRAL HEAT EXCHANGER", "hx_spiral"), ("FLARE STACK", "flare"), ("CYCLONE", "cyclone"), ("LOADING ARM", "loading_arm"), ("AXIAL COMPRESSOR", "comp_axial"), ("SAMPLE COOLER", "sample_cooler"), ("TANK TRUCK", "tank_truck")] {
            assert_eq!(suggest(desc, "").map(|x| x.0), Some(want), "{desc}");
        }
        // 0.11.18: instruments by kind and place, function blocks, lights, buttons, flow elements.
        for (desc, want) in [("SHARED DISPLAY FUNCTION ACCESSIBLE IN PRIMARY LOCATION", "inst_dcs"), ("COMPUTER FUNCTION FIELD MOUNTED", "comp_field"), ("COMPUTER FUNCTION PRIMARY LOCATION", "comp_panel"), ("PLC FUNCTION INACCESSIBLE IN AUXILIARY LOCATION", "plc_auxin"), ("DISCRETE INSTRUMENT FUNCTION AUXILIARY LOCATION", "inst_aux"), ("SUM FUNCTION BLOCK", "fb_sum"), ("HIGH SELECT FUNCTION BLOCK", "fb_high"), ("SUBTRACTING FUNCTION BLOCK", "fb_diff"), ("PILOT LIGHT", "pilot_light"), ("START STOP PUSH BUTTON STATION", "pushbutton2"), ("VENTURI TUBE", "venturi"), ("ROTAMETER", "rotameter"), ("WARNING BEACON", "beacon"), ("LEVEL GAUGE GLASS", "level_glass")] {
            assert_eq!(suggest(desc, "").map(|x| x.0), Some(want), "{desc}");
        }
        // An actuator drawn on its own sits on a valve: left to the valve under it.
        assert_eq!(suggest("SOLENOID ACTUATOR", ""), None);
        assert_eq!(suggest("REMOTE OPERATED VALVE", "").map(|x| crate::symbols::get(x.0).is_some_and(|s| !s.act.is_empty() && s.act != "hw" && s.act != "gear")), Some(true));
        for (desc, want) in [("GATE VALVE", "gate"), ("CENTRIFUGAL PUMP", "pump_cent"), ("CONTROL VALVE PNEUMATIC ACTUATOR", "cv_pneu"), ("PRESSURE SAFETY VALVE", "psv"), ("SHARED DISPLAY DCS", "inst_dcs"), ("Y-TYPE STRAINER", "strainer_y"), ("NRV", "check"), ("KO DRUM", "ko_drum")] {
            assert_eq!(suggest(desc, "").map(|x| x.0), Some(want), "{desc}");
        }
        assert!(suggest("REVISION TRIANGLE", "").is_none_or(|x| x.1 < 0.5));
    }

    #[test]
    fn registered_symbols_draw_and_validate() {
        let (lib, _) = validate(Library { name: "Test lib".into(), symbols: vec![CustomSym { block: "B1".into(), name: "Thing".into(), draw: "c 0 0 4".into(), w: 8.0, h: 8.0, ports: vec![CPort { x: 99.0, y: 0.0, dir: 9, name: String::new(), signal: false }], inline: true, ..Default::default() }], ..Default::default() });
        let s = &lib.symbols[0];
        assert_eq!(s.key, "x.test-lib.b1");
        assert_eq!((s.ports[0].x, s.ports[0].dir, s.ports[0].name.as_str(), s.inline), (4.0, 1, "port", false));
        register(s);
        let r = symbols::get("x.test-lib.b1").unwrap();
        assert_eq!(r.name, "Thing");
        assert!(definition("x.test-lib.b1").is_some());
        assert_eq!(side_dir(4.0, 0.0, 8.0, 8.0), 0);
        assert_eq!(side_dir(0.0, -4.0, 8.0, 8.0), 3);
    }

    #[test]
    fn a_drawing_standard_reskins_and_restores_exactly() {
        // A client library from a legend: every symbol of the pump example, drawn by the client.
        let mut p = crate::examples::get("pump").unwrap();
        let id = p.id();
        p.sheets.push(crate::model::Sheet { id, number: "LEG-1".into(), legend: true, ..Default::default() });
        let s = p.sheets.last().unwrap().clone();
        let lib = scan_legend(&crate::dxf::write(&p, &s), "Client B").unwrap().library;
        lib.symbols.iter().for_each(register);
        let original = crate::examples::get("pump").unwrap();
        let issues = |p: &crate::model::Project| { let net = crate::graph::Net::new(p); let h = crate::hydraulics::all(p, &net); let mut v: Vec<(u8, String)> = crate::checks::run(p, &net, &h).into_iter().map(|i| (i.rule, i.msg)).collect(); v.sort(); v };
        let mut q = original.clone();
        q.settings.standard = crate::model::Standard { library: lib.name.clone(), map: lib.symbols.iter().filter(|c| !c.like.is_empty()).map(|c| (c.like.clone(), c.key.clone())).collect() };
        assert!(q.normalize().is_empty());
        let gates: Vec<_> = q.items.iter().filter(|i| i.base == "gate").collect();
        assert!(!gates.is_empty() && gates.iter().all(|i| i.sym.starts_with("x.client-b.")), "{:?}", q.items.iter().map(|i| (&i.sym, &i.base)).collect::<Vec<_>>());
        // Every line still ends where it did: on a port of the same item.
        let ends = |p: &crate::model::Project| p.lines.iter().map(|l| [&l.a, &l.b].map(|e| match e { crate::model::End::Port { item, .. } => *item, _ => 0 })).collect::<Vec<_>>();
        assert_eq!(ends(&q), ends(&original));
        assert_eq!(issues(&q), issues(&original), "the checks see the same plant");
        assert!(!q.custom_syms.is_empty());
        // Saved and opened again, with the library symbols carried in the file.
        let path = std::env::temp_dir().join(format!("std-{}.dschema", std::process::id()));
        crate::file::write(&path, &q, &[]).unwrap();
        let (back, _, w) = crate::file::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back.items, q.items);
        assert_eq!(back.custom_syms, q.custom_syms);
        // DXF of the re-skinned sheet: the client's own block names.
        let dxf = crate::dxf::write(&q, &q.sheets[0]);
        let gate_block = lib.symbols.iter().find(|c| c.like == "gate").unwrap().block.to_uppercase();
        assert!(dxf.contains(&format!("\r\n{gate_block}\r\n")), "{gate_block}");
        crate::dxf::read_back(&dxf).unwrap();
        // The standard switched off: our symbols again, exactly as before.
        let mut r = back.clone();
        r.settings.standard = Default::default();
        assert!(r.normalize().is_empty());
        assert_eq!(r.items, original.items);
        assert_eq!(r.lines, original.lines);
        assert!(r.custom_syms.is_empty());
    }

    #[test]
    fn the_second_set_redraws_every_example_and_restores_exactly() {
        let set = &builtin_sets()[0];
        assert!(set.symbols.len() >= 10);
        for c in &set.symbols {
            let s = symbols::builtin(&c.like).unwrap();
            assert_eq!((c.w, c.h, c.ports.len()), (s.w, s.h, s.ports.len()), "{}", c.key);
            assert!(get(&c.key).is_some() && !symbols::parse(&c.draw).is_empty(), "{}", c.key);
            assert_ne!(c.draw, s.draw, "{} is drawn differently", c.key);
        }
        assert_eq!(builtin_views()[0].svgs.len(), set.symbols.len());
        let issues = |p: &crate::model::Project| { let net = crate::graph::Net::new(p); let h = crate::hydraulics::all(p, &net); let mut v: Vec<(u8, String)> = crate::checks::run(p, &net, &h).into_iter().map(|i| (i.rule, i.msg)).collect(); v.sort(); v };
        for ex in ["pump", "compressor", "exchanger", "pfd", "faults"] {
            let original = crate::examples::get(ex).unwrap();
            let mut q = original.clone();
            q.settings.standard = crate::model::Standard { library: set.name.clone(), map: set.symbols.iter().map(|c| (c.like.clone(), c.key.clone())).collect() };
            assert!(q.normalize().is_empty(), "{ex}");
            assert!(q.items.iter().any(|i| i.sym.starts_with(ALT_PREFIX)), "{ex} has symbols of the second set");
            assert_eq!(q.lines, original.lines, "{ex}: every line on the same nozzle");
            assert_eq!(issues(&q), issues(&original), "{ex}: the checks see the same plant");
            crate::dxf::read_back(&crate::dxf::write(&q, &q.sheets[0])).unwrap();
            q.settings.standard = Default::default();
            assert!(q.normalize().is_empty());
            assert_eq!((q.items, q.lines), (original.items, original.lines), "{ex} back exactly");
        }
    }

    #[test]
    fn libraries_save_load_and_refuse_a_clash() {
        let dir = std::env::temp_dir().join(format!("datum-libs-{}", std::process::id()));
        let lib = scan_legend(crate::dxfin::tests::SAMPLE, "Saved lib").unwrap().library;
        let v = save(&dir, lib.clone(), None).unwrap();
        assert_eq!(v.file, "saved-lib.dschemalib");
        assert_eq!(v.svgs.len(), v.library.symbols.len());
        assert!(save(&dir, lib.clone(), None).unwrap_err().contains("already"));
        // Saving it again in place, renamed: the old file goes.
        let mut renamed = v.library.clone();
        renamed.name = "Renamed lib".into();
        let r = save(&dir, renamed, Some(&v.file)).unwrap();
        let all = load_dir(&dir);
        assert_eq!(all.iter().map(|l| l.file.as_str()).collect::<Vec<_>>(), [r.file.as_str()]);
        // Renamed, its symbols keep their keys (drawings that use them are untouched).
        assert_eq!(all[0].library.name, "Renamed lib");
        assert_eq!(all[0].library.id, "saved-lib");
        assert!(all[0].library.symbols[0].key.starts_with("x.saved-lib."));
        assert!(all[0].library.symbols.iter().all(|s| s.library == "Renamed lib"));
        assert!(get(&all[0].library.symbols[0].key).is_some());
        let _ = std::fs::remove_dir_all(&dir);
        // A hand-placed port snaps onto the drawing and points out of the nearer side.
        let q = port_at("l -5 0 5 0", 10.0, 4.0, 4.6, 0.3);
        assert_eq!((q.x, q.y, q.dir), (4.6, 0.0, 0));
    }

    #[test]
    fn restyling_a_symbol_suggests_its_ports_again() {
        let c = draft(symbols::parse("l -5 -2 -5 2 5 -2 5 2 -5 -2"), "Thing", "T", None).unwrap();
        assert!(c.ports.is_empty() && c.like.is_empty());
        let g = restyle(c, "gate");
        assert_eq!((g.class.as_str(), g.inline, g.ports.len(), g.prefix.as_str()), ("GateValve", true, 2, "HV"));
        assert!(g.ports[0].x < -4.9 && g.ports[1].x > 4.9);
        assert!(restyle(g, "nothing").ports.len() == 2, "ports stay when it stands for nothing");
    }
}
