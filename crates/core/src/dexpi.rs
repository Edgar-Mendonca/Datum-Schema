//! Export of a sheet in the DEXPI P&ID exchange format (Proteus XML, following the structure of
//! DEXPI 1.3): equipment with its nozzles, piping network systems (one per line number) with their
//! segments, centre lines, piping components and connections, instrumentation functions, and the
//! signal and measuring lines between them as information flows. Attributes go out as generic
//! attributes: those with a DEXPI name in the class library in the "DexpiAttributes" set, in SI
//! units; the rest in a "DatumSchemaAttributes" set. A nozzle's size, rating and service go on the
//! nozzle. Objects drawn on no sheet (list rows not drawn yet) go with the sheet their "pid" names,
//! else the first P&ID sheet, with no position and their class in "DatumSchemaNotDrawn"; read back
//! they are drawn nowhere again. Coordinates are millimetres with y up, as the format expects.
//! This is a first, partial mapping: it is checked here for well-formed XML and consistent
//! references, not yet against other tools.

use crate::classes;
use crate::graph::{instrument_connection, obj_number};
use crate::model::{Data, End, Item, Kind, Obj, Project, Sheet, Val};
use crate::symbols::{self, Place};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// XML text: the five special characters escaped, control characters dropped.
/// The date and time now (UTC): year, month, day, seconds into the day.
pub(crate) fn now() -> (i64, i64, i64, u64) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, secs) = (now / 86_400, now % 86_400);
    // Civil date from days since 1970 (H. Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    (yoe + era * 400 + i64::from(m <= 2), m, d, secs)
}

pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => {}
            c => o.push(c),
        }
    }
    o
}

pub(crate) fn num(v: f64) -> String {
    crate::fmt_num((v * 1e4).round() / 1e4)
}

/// SI base unit of a quantity, as the generic attribute's Units.
fn si_unit(q: &str) -> &'static str {
    match q {
        "press" | "dp" => "Pa",
        "temp" => "K",
        "flow" => "m3/s",
        "mflow" => "kg/s",
        "density" => "kg/m3",
        "visc" => "Pa.s",
        "length" | "head" | "thk" => "m",
        "velocity" => "m/s",
        "power" => "W",
        "volume" => "m3",
        "area" => "m2",
        _ => "",
    }
}

/// What a symbol is in the exchange model.
#[derive(PartialEq, Clone, Copy)]
pub(crate) enum Role {
    Equipment,
    Component,
    Instrument,
    OffPage,
    Skip,
}

pub(crate) fn role(p: &Project, it: &Item) -> Role {
    let Some(s) = symbols::get(&it.sym) else { return Role::Skip };
    let class = p.obj(it.obj).map(|o| o.class.clone()).unwrap_or_default();
    let chain: Vec<&str> = classes::chain(&class).iter().map(|c| c.name.as_str()).collect();
    if it.base_key() == "offpage" {
        Role::OffPage
    } else if it.base_key() == "unknown" && p.data_of(it.obj).contains_key("dexpi_class") {
        // A class read from a DEXPI file that has no symbol here: back out as it came.
        Role::Component
    } else if chain.contains(&"Equipment") {
        Role::Equipment
    } else if s.inline || chain.contains(&"PipingItem") || chain.contains(&"PipingComponent") || chain.contains(&"Valve") {
        Role::Component
    } else if chain.contains(&"Instrument") {
        Role::Instrument
    } else if s.terminal && !s.ports.is_empty() {
        Role::Component
    } else if matches!(s.cat, symbols::Cat::Vessel | symbols::Cat::Rotating | symbols::Cat::Heat) {
        // Equipment whose class the class library does not know ("Blower"): equipment still, by
        // its symbol, not left out.
        Role::Equipment
    } else if s.cat.instrument() {
        Role::Instrument
    } else {
        Role::Skip
    }
}

/// An object's stand-in item, for what its class would draw: its class's first symbol.
pub(crate) fn ghost(o: &Obj) -> Item {
    Item { obj: o.id, sym: classes::get(&o.class).and_then(|c| c.symbols.first()).cloned().unwrap_or_default(), ..Item::default() }
}

/// What an object that is drawn nowhere is in the exchange model, by its class: equipment, a
/// piping component or an instrument; wiring, marks, connectors, lines and streams are not carried.
pub(crate) fn obj_role(p: &Project, o: &Obj) -> Role {
    let chain: Vec<&str> = classes::chain(&o.class).iter().map(|c| c.name.as_str()).collect();
    let foreign = p.data_of(o.id).contains_key("dexpi_class");
    if ["WiringItem", "LineMark", "Connector", "PipingNetworkSystem", "Stream"].iter().any(|c| chain.contains(c)) || (chain.contains(&"Annotation") && !foreign) {
        return Role::Skip;
    }
    let g = ghost(o);
    if symbols::get(&g.sym).is_some() {
        return match role(p, &g) {
            Role::OffPage => Role::Skip,
            r => r,
        };
    }
    if chain.contains(&"Equipment") {
        Role::Equipment
    } else if chain.contains(&"PipingItem") || chain.contains(&"Valve") {
        Role::Component
    } else if chain.contains(&"Instrument") {
        Role::Instrument
    } else {
        Role::Skip
    }
}

/// The objects drawn on no sheet that go out with this sheet: those whose "pid" data names it
/// (spaces and case aside), the rest with the first P&ID sheet. Never with a process flow diagram
/// or the legend.
pub(crate) fn undrawn<'a>(p: &'a Project, sheet: &Sheet) -> Vec<(&'a Obj, Role)> {
    let pid = |s: &Sheet| !s.pfd && !s.legend;
    if !pid(sheet) {
        return vec![];
    }
    let norm = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let first = p.sheets.iter().find(|s| pid(s)).map(|s| s.id);
    // A virtual instrument (in its loop and lists, not drawn) is not drawn either (0.11.25).
    let drawn: HashSet<u32> = p.items.iter().filter(|i| !i.virt).map(|i| i.obj).collect();
    p.objects
        .iter()
        .filter(|o| !drawn.contains(&o.id))
        .filter_map(|o| {
            let r = obj_role(p, o);
            let n = o.data.get("pid").map(|v| norm(&v.text())).filter(|n| !n.is_empty());
            let home = n.and_then(|n| p.sheets.iter().find(|s| pid(s) && norm(&s.number) == n)).map(|s| s.id).or(first);
            (r != Role::Skip && home == Some(sheet.id)).then_some((o, r))
        })
        .collect()
}

/// The class an object goes out as: the DEXPI class it was read with when it had no symbol here,
/// else its own.
pub(crate) fn class_out(p: &Project, o: &crate::model::Obj) -> String {
    p.data_of(o.id).get("dexpi_class").map(|v| v.text()).filter(|c| !c.trim().is_empty()).unwrap_or_else(|| o.class.clone())
}

struct X {
    s: String,
    h: f64,
}

impl X {
    /// A position with y up: `rot` quarter turns clockwise on the sheet turn the Reference (the
    /// symbol's x axis); a mirrored symbol has its Axis pointing down (Z = −1).
    fn pos(&mut self, ind: &str, x: f64, y: f64, rot: u8, flip: bool) {
        let (rx, ry) = [(1, 0), (0, -1), (-1, 0), (0, 1)][(rot % 4) as usize];
        let z = if flip { -1 } else { 1 };
        let _ = writeln!(self.s, "{ind}<Position><Location X=\"{}\" Y=\"{}\" Z=\"0\"/><Axis X=\"0\" Y=\"0\" Z=\"{z}\"/><Reference X=\"{rx}\" Y=\"{ry}\" Z=\"0\"/></Position>", num(x), num(self.h - y));
    }
    /// The object's attributes: DEXPI-named ones in SI units, the rest in our own set.
    fn attrs(&mut self, p: &Project, ind: &str, obj: u32, extra: &[(&str, String)], own_extra: &[(&str, String)]) {
        self.attrs_but(p, ind, obj, extra, own_extra, &[]);
    }
    /// The same, but for the keys in `skip` (a nozzle's data, written on the nozzle).
    fn attrs_but(&mut self, p: &Project, ind: &str, obj: u32, extra: &[(&str, String)], own_extra: &[(&str, String)], skip: &[String]) {
        let defs = p.obj(obj).map(|o| classes::attrs(Some(p), &o.class)).unwrap_or_default();
        let empty = crate::model::Data::new();
        let data = p.obj(obj).map_or(&empty, |o| &o.data);
        let mut dexpi: Vec<(String, String, &str, &str)> = extra.iter().map(|(k, v)| (k.to_string(), v.clone(), "string", "")).collect();
        let mut own: Vec<(String, String, &str, &str)> = own_extra.iter().map(|(k, v)| (k.to_string(), v.clone(), "string", "")).collect();
        for (k, v) in data.iter().filter(|(k, _)| !crate::propagate::hidden(k) && !skip.contains(k)) {
            let def = defs.iter().find(|a| a.key == *k);
            let (val, fmt, unit) = match v {
                // Full precision: SI values can be small (a gas viscosity is about 0.00001 Pa·s).
                Val::Num(x) => (x.to_string(), "double", def.map_or("", |a| si_unit(&a.q))),
                Val::Text(t) => (t.clone(), "string", ""),
            };
            match def.filter(|a| !a.dexpi.is_empty()) {
                Some(a) => dexpi.push((a.dexpi.clone(), val, fmt, unit)),
                None => own.push((k.clone(), val, fmt, unit)),
            }
        }
        self.sets(ind, dexpi, own);
    }
    /// A nozzle's data (`nozzles::FIELDS` under its name): size and rating by their DEXPI names,
    /// the rest and the name in our own set.
    fn nozzle(&mut self, ind: &str, d: &Data, name: &str) {
        let (mut dexpi, mut own) = (vec![], vec![(NOZZLE_NAME.to_string(), name.to_string(), "string", "")]);
        for (f, v) in crate::nozzles::fields(d, name) {
            match (v, f) {
                (Val::Text(t), "size") => dexpi.push((DN.to_string(), t, "string", "")),
                (Val::Text(t), "rating") => dexpi.push((PN.to_string(), t, "string", "")),
                (Val::Text(t), _) => own.push((f.to_string(), t, "string", "")),
                (Val::Num(x), _) => own.push((f.to_string(), x.to_string(), "double", "")),
            }
        }
        self.sets(ind, dexpi, own);
    }
    fn sets(&mut self, ind: &str, dexpi: Vec<(String, String, &str, &str)>, own: Vec<(String, String, &str, &str)>) {
        for (set, list) in [("DexpiAttributes", dexpi), ("DatumSchemaAttributes", own)] {
            if list.is_empty() {
                continue;
            }
            let _ = writeln!(self.s, "{ind}<GenericAttributes Set=\"{set}\" Number=\"{}\">", list.len());
            for (n, v, f, u) in list {
                let units = if u.is_empty() { String::new() } else { format!(" Units=\"{u}\"") };
                let _ = writeln!(self.s, "{ind}  <GenericAttribute Name=\"{}\" Value=\"{}\" Format=\"{f}\"{units}/>", esc(&n), esc(&v));
            }
            let _ = writeln!(self.s, "{ind}</GenericAttributes>");
        }
    }
}

/// Where an instrumentation function is, as DEXPI names it: in the control room, on a local panel,
/// or in the field.
pub(crate) fn location_of(it: &Item) -> &'static str {
    let k = it.base_key();
    if k.ends_with("_aux") || k.ends_with("_auxin") {
        "ControlPanel"
    } else if matches!(k.as_str(), "inst_panel" | "inst_dcs" | "inst_plc" | "comp_panel" | "inst_interlock") {
        "CentralLocation"
    } else {
        "Field"
    }
}

/// The symbol for a DEXPI class we know by another name, or a part drawn as part of its
/// equipment (None: not drawn on its own).
pub(crate) fn dexpi_symbol(class: &str) -> Option<Option<&'static str>> {
    Some(match class {
        // Parts of equipment: their nozzles belong to the equipment they are part of.
        "Chamber" | "Impeller" | "Displacer" | "TubeBundle" | "ColumnSection" | "ColumnPackingsArrangement" | "ColumnTraysArrangement" | "ColumnInternalsArrangement" | "Rotor" | "Casing" | "Shaft" | "PlateHeatExchangerPlates" => None,
        "Vessel" | "PressureVessel" => Some("vvessel"),
        "HorizontalVessel" => Some("hdrum"),
        "SwingCheckValve" | "CheckValve" | "LiftCheckValve" | "GlobeCheckValve" => Some("check"),
        "BallCheckValve" => Some("check"),
        "AngleGlobeValve" | "AngleBallValve" | "AnglePlugValve" | "AngleValve" => Some("angle"),
        "PipeReducer" | "ConcentricPipeReducer" => Some("reducer_con"),
        "EccentricPipeReducer" => Some("reducer_ecc"),
        "FlowInPipeOffPageConnector" | "FlowOutPipeOffPageConnector" | "PipeOffPageConnector" => Some("offpage"),
        "SpringLoadedAngleGlobeSafetyValve" | "SafetyValveOrFitting" => Some("psv"),
        "Flange" | "PipeFlange" => Some("flange"),
        "PipeCoupling" | "PipeUnion" => Some("union"),
        "Silencer" => Some("silencer"),
        "Blower" | "AirBlower" => Some("fan"),
        "Motor" | "AlternatingCurrentMotor" | "DirectCurrentMotor" => Some("motor"),
        "TubularHeatExchanger" | "ShellAndTubeHeatExchanger" => Some("hx_fixed"),
        "Mixer" | "StaticMixer" => Some("static_mixer"),
        "ConicalStrainer" => Some("strainer_cone"),
        "YStrainer" | "Strainer" => Some("strainer_y"),
        "BasketStrainer" => Some("strainer_basket"),
        "Funnel" => Some("tundish"),
        "SteamTrap" => Some("steam_trap"),
        _ => return None,
    })
}

/// Our own attributes that make a round trip exact (other programs may ignore them).
pub(crate) const SYMBOL: &str = "DatumSchemaSymbol";
const KIND: &str = "LineKind";
const FLOW: &str = "FlowDirection";
/// On an object drawn on no sheet: its class.
const NOT_DRAWN: &str = "DatumSchemaNotDrawn";
/// On a nozzle: the name its data is under.
const NOZZLE_NAME: &str = "NozzleName";
/// A nozzle's size and pressure rating, as DEXPI 1.3 names them.
const DN: &str = "NominalDiameterRepresentationAssignmentClass";
const PN: &str = "NominalPressureRepresentationAssignmentClass";

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Major => "major",
        Kind::Minor => "minor",
        Kind::Utility => "utility",
        Kind::Pneumatic => "pneumatic",
        Kind::Electric => "electric",
        Kind::Data => "data",
        Kind::Capillary => "capillary",
    }
}

fn eq_id(it: &Item) -> String {
    format!("EQ-{}", it.id)
}
fn nozzle_id(it: &Item, k: usize) -> String {
    format!("NZ-{}-{}", it.id, k + 1)
}
fn comp_id(it: &Item) -> String {
    format!("PC-{}", it.id)
}
fn pif_id(it: &Item) -> String {
    format!("PIF-{}", it.id)
}
fn seg_id(l: u32) -> String {
    format!("SEG-{l}")
}

/// The system holding the piping components drawn on no sheet.
const NOT_DRAWN_SYSTEM: &str = "PNS-NOTDRAWN";

/// The data keys of these nozzles' fields.
fn nozzle_keys<'a>(d: &Data, names: impl Iterator<Item = &'a String>) -> Vec<String> {
    names.flat_map(|n| crate::nozzles::fields(d, n).into_iter().map(move |(f, _)| format!("nz.{n}.{f}"))).collect()
}

/// One sheet as a DEXPI (Proteus XML) document.
/// The exchange is for P&ID sheets.
pub const NOT_PFD: &str = "DEXPI is the P&ID exchange: choose a P&ID sheet. A process flow diagram goes out as DXF, SVG or its stream list.";

pub fn write(p: &Project, sheet: &Sheet) -> String {
    let (w, h) = sheet.dims();
    let mut x = X { s: String::with_capacity(1 << 16), h };
    let items: Vec<&Item> = p.items.iter().filter(|i| i.sheet == sheet.id && !i.virt).collect();
    let by_id: HashMap<u32, &Item> = items.iter().map(|i| (i.id, *i)).collect();
    let roles: HashMap<u32, Role> = items.iter().map(|i| (i.id, role(p, i))).collect();
    let routes = crate::view::routes(p, sheet.id, None);
    let place = |it: &Item, k: usize| -> [f64; 2] {
        let s = symbols::get(&it.sym).expect("a known symbol");
        Place::of(it).pt([s.ports[k].x, s.ports[k].y])
    };
    // The ID an end of a line connects to.
    let end_id = |e: &End| -> Option<String> {
        match e {
            End::Port { item, port } => {
                let it = by_id.get(item)?;
                match roles.get(item)? {
                    // A signal (a drive's power, a trip) goes to the equipment itself, not a nozzle.
                    Role::Equipment if symbols::get(&it.sym).and_then(|s| s.ports.get(*port as usize)).is_some_and(|q| q.signal) => Some(eq_id(it)),
                    Role::Equipment => Some(nozzle_id(it, *port as usize)),
                    Role::Component | Role::OffPage => Some(comp_id(it)),
                    Role::Instrument => Some(pif_id(it)),
                    Role::Skip => None,
                }
            }
            // A branch: onto a pipe segment, or onto a signal or impulse line (an information flow).
            End::Line { line, .. } => {
                let t = p.line(*line).filter(|t| t.sheet == sheet.id)?;
                Some(if t.kind.process() && !instrument_connection(p, t) { seg_id(t.id) } else { format!("IF-{}", t.id) })
            }
            End::Free { .. } => None,
        }
    };
    let (y, m, d, secs) = now();
    let s = &mut x.s;
    let _ = writeln!(s, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(s, "<PlantModel xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:noNamespaceSchemaLocation=\"ProteusPIDSchema_4.1.1.xsd\">");
    let _ = writeln!(s, "  <PlantInformation SchemaVersion=\"4.1.1\" OriginatingSystem=\"Datum Schema\" OriginatingSystemVendor=\"Datum\" OriginatingSystemVersion=\"{}\" Date=\"{y:04}-{m:02}-{d:02}\" Time=\"{:02}:{:02}:{:02}\" Is3D=\"no\" Units=\"mm\" Discipline=\"PID\">", env!("CARGO_PKG_VERSION"), secs / 3600, secs / 60 % 60, secs % 60);
    let _ = writeln!(s, "    <UnitsOfMeasure Distance=\"Millimetre\"/>");
    let _ = writeln!(s, "  </PlantInformation>");
    let _ = writeln!(s, "  <Drawing Name=\"{}\" Type=\"PID\" Title=\"{}\" Size=\"{}\">", esc(&sheet.number), esc(&sheet.title), esc(&sheet.size));
    let _ = writeln!(s, "    <Extent><Min X=\"0\" Y=\"0\"/><Max X=\"{}\" Y=\"{}\"/></Extent>", num(w), num(h));
    let _ = writeln!(s, "  </Drawing>");
    // Equipment, with a nozzle at each process port.
    for it in items.iter().filter(|i| roles[&i.id] == Role::Equipment) {
        let Some(o) = p.obj(it.obj) else { continue };
        let _ = writeln!(x.s, "  <Equipment ID=\"{}\" TagName=\"{}\" ComponentClass=\"{}\">", eq_id(it), esc(&o.tag), esc(&class_out(p, o)));
        x.pos("    ", it.x, it.y, it.rot, it.flip);
        let sym = symbols::get(&it.sym).expect("a known symbol");
        let ports: Vec<(usize, &str)> = sym.ports.iter().enumerate().filter(|(_, q)| !q.signal).map(|(k, q)| (k, q.name)).collect();
        // Nozzle data goes on the nozzle it belongs to.
        let names = crate::nozzles::matched(&o.data, &ports);
        let skip = nozzle_keys(&o.data, names.iter().flatten());
        x.attrs_but(p, "    ", it.obj, &[], &[(SYMBOL, it.base_key())], &skip);
        for ((k, name), data_name) in ports.iter().zip(&names) {
            let q = place(it, *k);
            let _ = writeln!(x.s, "    <Nozzle ID=\"{}\" TagName=\"{}\" ComponentClass=\"Nozzle\">", nozzle_id(it, *k), esc(&format!("N{} {name}", k + 1)));
            x.pos("      ", q[0], q[1], 0, false);
            if let Some(n) = data_name {
                x.nozzle("      ", &o.data, n);
            }
            let _ = writeln!(x.s, "    </Nozzle>");
        }
        let _ = writeln!(x.s, "  </Equipment>");
    }
    // Objects drawn on no sheet (rows of a list not drawn yet): no position, their class kept.
    let undrawn = undrawn(p, sheet);
    for (o, _) in undrawn.iter().filter(|x| x.1 == Role::Equipment) {
        let _ = writeln!(x.s, "  <Equipment ID=\"EQ-O{}\" TagName=\"{}\" ComponentClass=\"{}\">", o.id, esc(&o.tag), esc(&class_out(p, o)));
        let names = crate::nozzles::names(&o.data);
        x.attrs_but(p, "    ", o.id, &[], &[(NOT_DRAWN, o.class.clone())], &nozzle_keys(&o.data, names.iter()));
        for (k, n) in names.iter().enumerate() {
            let _ = writeln!(x.s, "    <Nozzle ID=\"NZ-O{}-{}\" TagName=\"{}\" ComponentClass=\"Nozzle\">", o.id, k + 1, esc(n));
            x.nozzle("      ", &o.data, n);
            let _ = writeln!(x.s, "    </Nozzle>");
        }
        let _ = writeln!(x.s, "  </Equipment>");
    }
    // Piping: one system per line-number object, one segment per drawn piece. A component sits
    // in the first segment that ends at it (so each component appears once).
    let lines: Vec<_> = p.lines.iter().filter(|l| l.sheet == sheet.id && l.kind.process() && !instrument_connection(p, l)).collect();
    let mut placed: HashSet<u32> = HashSet::new();
    let mut systems: Vec<u32> = vec![];
    for l in &lines {
        if !systems.contains(&l.obj) {
            systems.push(l.obj);
        }
    }
    for so in systems {
        let number = obj_number(p, so);
        let _ = writeln!(x.s, "  <PipingNetworkSystem ID=\"PNS-{so}\" TagName=\"{}\" ComponentClass=\"PipingNetworkSystem\">", esc(&number));
        x.attrs(p, "    ", so, &[("LineNumberAssignmentClass", number.clone())], &[]);
        for l in lines.iter().filter(|l| l.obj == so) {
            let _ = writeln!(x.s, "    <PipingNetworkSegment ID=\"{}\" ComponentClass=\"PipingNetworkSegment\">", seg_id(l.id));
            x.attrs(p, "      ", 0, &[], &[(KIND, kind_name(l.kind).into()), (FLOW, if l.flip { "reversed" } else { "forward" }.into())]);
            let path = routes.get(&l.id).cloned().unwrap_or_default();
            if path.len() >= 2 {
                let _ = write!(x.s, "      <CenterLine NumPoints=\"{}\">", path.len());
                for q in &path {
                    let _ = write!(x.s, "<Coordinate X=\"{}\" Y=\"{}\" Z=\"0\"/>", num(q[0]), num(h - q[1]));
                }
                let _ = writeln!(x.s, "</CenterLine>");
            }
            for e in [&l.a, &l.b] {
                let End::Port { item, .. } = e else { continue };
                let Some(it) = by_id.get(item) else { continue };
                if !matches!(roles[item], Role::Component | Role::OffPage) || !placed.insert(it.id) {
                    continue;
                }
                let Some(o) = p.obj(it.obj) else { continue };
                let el = if roles[item] == Role::OffPage { "PipeOffPageConnector" } else { "PipingComponent" };
                let class = if roles[item] == Role::OffPage { "PipeOffPageConnector".to_string() } else { class_out(p, o) };
                let _ = writeln!(x.s, "      <{el} ID=\"{}\" TagName=\"{}\" ComponentClass=\"{}\">", comp_id(it), esc(&o.tag), esc(&class));
                x.pos("        ", it.x, it.y, it.rot, it.flip);
                x.attrs(p, "        ", it.obj, &[], &[(SYMBOL, it.base_key())]);
                let _ = writeln!(x.s, "      </{el}>");
            }
            let mut c = String::from("      <Connection");
            if let Some(a) = end_id(&l.a) {
                let _ = write!(c, " FromID=\"{a}\"");
            }
            if let Some(b) = end_id(&l.b) {
                let _ = write!(c, " ToID=\"{b}\"");
            }
            let _ = writeln!(x.s, "{c}/>");
            let _ = writeln!(x.s, "    </PipingNetworkSegment>");
        }
        let _ = writeln!(x.s, "  </PipingNetworkSystem>");
    }
    // Components no line reaches: a piping network system of their own, so they are not lost.
    let loose: Vec<&&Item> = items.iter().filter(|i| matches!(roles[&i.id], Role::Component | Role::OffPage) && !placed.contains(&i.id)).collect();
    if !loose.is_empty() {
        let _ = writeln!(x.s, "  <PipingNetworkSystem ID=\"PNS-UNCONNECTED\" ComponentClass=\"PipingNetworkSystem\">");
        let _ = writeln!(x.s, "    <PipingNetworkSegment ID=\"SEG-UNCONNECTED\" ComponentClass=\"PipingNetworkSegment\">");
        for it in loose {
            let Some(o) = p.obj(it.obj) else { continue };
            let class = if roles[&it.id] == Role::OffPage { "PipeOffPageConnector".to_string() } else { class_out(p, o) };
            let _ = writeln!(x.s, "      <PipingComponent ID=\"{}\" TagName=\"{}\" ComponentClass=\"{}\">", comp_id(it), esc(&o.tag), esc(&class));
            x.pos("        ", it.x, it.y, it.rot, it.flip);
            x.attrs(p, "        ", it.obj, &[], &[(SYMBOL, it.base_key())]);
            let _ = writeln!(x.s, "      </PipingComponent>");
        }
        let _ = writeln!(x.s, "    </PipingNetworkSegment>");
        let _ = writeln!(x.s, "  </PipingNetworkSystem>");
    }
    let comps: Vec<&Obj> = undrawn.iter().filter(|x| x.1 == Role::Component).map(|x| x.0).collect();
    if !comps.is_empty() {
        let _ = writeln!(x.s, "  <PipingNetworkSystem ID=\"{NOT_DRAWN_SYSTEM}\" ComponentClass=\"PipingNetworkSystem\">");
        let _ = writeln!(x.s, "    <PipingNetworkSegment ID=\"SEG-NOTDRAWN\" ComponentClass=\"PipingNetworkSegment\">");
        for o in comps {
            let _ = writeln!(x.s, "      <PipingComponent ID=\"PC-O{}\" TagName=\"{}\" ComponentClass=\"{}\">", o.id, esc(&o.tag), esc(&class_out(p, o)));
            x.attrs(p, "        ", o.id, &[], &[(NOT_DRAWN, o.class.clone())]);
            let _ = writeln!(x.s, "      </PipingComponent>");
        }
        let _ = writeln!(x.s, "    </PipingNetworkSegment>");
        let _ = writeln!(x.s, "  </PipingNetworkSystem>");
    }
    // Instrumentation functions: letters and loop number from the tag.
    for it in items.iter().filter(|i| roles[&i.id] == Role::Instrument) {
        let Some(o) = p.obj(it.obj) else { continue };
        let (letters, n) = instrument_parts(&o.tag);
        let _ = writeln!(x.s, "  <ProcessInstrumentationFunction ID=\"{}\" TagName=\"{}\" ComponentClass=\"ProcessInstrumentationFunction\">", pif_id(it), esc(&o.tag));
        x.pos("    ", it.x, it.y, it.rot, it.flip);
        let cat: String = letters.chars().take(1).collect();
        let funcs: String = letters.chars().skip(1).collect();
        // The names DEXPI 1.3 gives these (…AssignmentClass), and where the function is.
        x.attrs(p, "    ", it.obj, &[("LocationSpecialization", location_of(it).to_string()), ("ProcessInstrumentationFunctionCategoryAssignmentClass", cat), ("ProcessInstrumentationFunctionsAssignmentClass", funcs), ("ProcessInstrumentationFunctionNumberAssignmentClass", n)], &[(SYMBOL, it.base_key())]);
        let _ = writeln!(x.s, "  </ProcessInstrumentationFunction>");
    }
    for (o, _) in undrawn.iter().filter(|x| x.1 == Role::Instrument) {
        let (letters, n) = instrument_parts(&o.tag);
        let _ = writeln!(x.s, "  <ProcessInstrumentationFunction ID=\"PIF-O{}\" TagName=\"{}\" ComponentClass=\"ProcessInstrumentationFunction\">", o.id, esc(&o.tag));
        let cat: String = letters.chars().take(1).collect();
        let funcs: String = letters.chars().skip(1).collect();
        x.attrs(p, "    ", o.id, &[("ProcessInstrumentationFunctionCategoryAssignmentClass", cat), ("ProcessInstrumentationFunctionsAssignmentClass", funcs), ("ProcessInstrumentationFunctionNumberAssignmentClass", n)], &[(NOT_DRAWN, o.class.clone())]);
        let _ = writeln!(x.s, "  </ProcessInstrumentationFunction>");
    }
    // Signal lines, and impulse lines to instruments, as information flows.
    for l in p.lines.iter().filter(|l| l.sheet == sheet.id && (!l.kind.process() || instrument_connection(p, l))) {
        let class = if l.kind.process() { "MeasuringLineFunction" } else { "SignalLineFunction" };
        let mut c = format!("  <InformationFlow ID=\"IF-{}\" ComponentClass=\"{class}\">", l.id);
        let path = routes.get(&l.id).cloned().unwrap_or_default();
        if path.len() >= 2 {
            let _ = write!(c, "<CenterLine NumPoints=\"{}\">", path.len());
            for q in &path {
                let _ = write!(c, "<Coordinate X=\"{}\" Y=\"{}\" Z=\"0\"/>", num(q[0]), num(h - q[1]));
            }
            c.push_str("</CenterLine>");
        }
        let _ = writeln!(x.s, "{c}");
        // An impulse line's own line number data, then the line type.
        x.attrs(p, "    ", l.obj, &[], &[(KIND, kind_name(l.kind).into())]);
        let mut c = String::from("    ");
        c.push_str("<Connection");
        if let Some(a) = end_id(&l.a) {
            let _ = write!(c, " FromID=\"{a}\"");
        }
        if let Some(b) = end_id(&l.b) {
            let _ = write!(c, " ToID=\"{b}\"");
        }
        c.push_str("/>");
        let _ = writeln!(x.s, "{c}");
        let _ = writeln!(x.s, "  </InformationFlow>");
    }
    let _ = writeln!(x.s, "</PlantModel>");
    x.s
}

// ---------------------------------------------------------------- import

/// One XML element: its name, attributes and children (text is not needed).
#[derive(Default, Debug)]
struct El {
    name: String,
    attrs: Vec<(String, String)>,
    kids: Vec<El>,
}

impl El {
    fn a(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|x| x.0 == k).map(|x| x.1.as_str())
    }
    fn kid(&self, n: &str) -> Option<&El> {
        self.kids.iter().find(|k| k.name == n)
    }
    fn f(&self, k: &str) -> f64 {
        self.a(k).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0)
    }
}

const MAX_ELEMENTS: usize = 400_000;

/// Parses the document into a tree (at most `MAX_ELEMENTS` elements, 200 levels deep).
fn tree(text: &str) -> Result<El, String> {
    use quick_xml::events::Event;
    let bad = |e: String| format!("This is not a DEXPI file Datum Schema can read (the XML is damaged: {e}).");
    let mut r = quick_xml::Reader::from_str(text);
    let mut stack: Vec<El> = vec![El { name: "#doc".into(), ..El::default() }];
    let mut count = 0usize;
    let open = |e: &quick_xml::events::BytesStart| -> Result<El, String> {
        let mut el = El { name: e.name().0.to_string(), ..El::default() };
        for a in e.attributes() {
            let a = a.map_err(|x| bad(x.to_string()))?;
            let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map_err(|x| bad(x.to_string()))?;
            el.attrs.push((a.key.0.to_string(), crate::clip(&v, 2000)));
        }
        Ok(el)
    };
    loop {
        match r.read_event().map_err(|e| bad(e.to_string()))? {
            Event::Start(e) => {
                count += 1;
                if count > MAX_ELEMENTS || stack.len() > 200 {
                    return Err("That DEXPI file is too large to read.".into());
                }
                stack.push(open(&e)?);
            }
            Event::Empty(e) => {
                count += 1;
                if count > MAX_ELEMENTS {
                    return Err("That DEXPI file is too large to read.".into());
                }
                let el = open(&e)?;
                stack.last_mut().expect("the document").kids.push(el);
            }
            Event::End(_) => {
                let el = stack.pop().ok_or_else(|| bad("an unmatched end tag".into()))?;
                stack.last_mut().ok_or_else(|| bad("an unmatched end tag".into()))?.kids.push(el);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if stack.len() != 1 {
        return Err(bad("an element is not closed".into()));
    }
    let doc = stack.pop().expect("the document");
    doc.kids.into_iter().find(|k| k.name == "PlantModel").ok_or_else(|| "This XML file is not a DEXPI P&ID (it has no PlantModel).".to_string())
}

/// The generic attributes of an element: (set, name, value, format, units).
fn generic(el: &El) -> Vec<(String, String, String, String, String)> {
    el.kids
        .iter()
        .filter(|k| k.name == "GenericAttributes")
        .flat_map(|g| {
            let set = g.a("Set").unwrap_or("").to_string();
            g.kids.iter().filter(|k| k.name == "GenericAttribute").map(move |a| (set.clone(), a.a("Name").unwrap_or("").to_string(), a.a("Value").unwrap_or("").to_string(), a.a("Format").unwrap_or("").to_string(), a.a("Units").unwrap_or("").to_string()))
        })
        .collect()
}

/// Every ID in an element and the elements inside it.
fn ids_in<'a>(el: &'a El, out: &mut Vec<&'a str>) {
    out.extend(el.a("ID"));
    for k in &el.kids {
        ids_in(k, out);
    }
}

/// A nozzle's data as its equipment's keys ("nz.<name>.<field>"): under the name written with it,
/// else its tag, else "N" and its place; size and rating by their DEXPI names.
fn nozzle_data(n: &El, k: usize) -> Vec<(String, Val)> {
    let (mut name, mut sub, mut out) = (None, None, vec![]);
    for (set, attr, v, fmt, _) in generic(n) {
        let f = match attr.as_str() {
            NOZZLE_NAME => {
                name = Some(v);
                continue;
            }
            "SubTagNameAssignmentClass" | "SubTagName" => {
                sub = Some(v);
                continue;
            }
            a if a.starts_with("NominalDiameterRepresentation") || a == "NominalDiameter" => "size",
            a if a.starts_with("NominalPressureRepresentation") || a == "NominalPressure" => "rating",
            a => match crate::nozzles::FIELDS.iter().find(|x| x.0 == a && set == "DatumSchemaAttributes") {
                Some(x) => x.0,
                None => continue,
            },
        };
        if v.trim().is_empty() {
            continue;
        }
        let val = match v.trim().parse::<f64>() {
            Ok(x) if fmt == "double" && x.is_finite() => Val::Num(x),
            _ => Val::Text(crate::clip(&v, 1000)),
        };
        out.push((f, val));
    }
    let tag = n.a("TagName").map(str::to_string);
    let Some(name) = [name, tag, sub].into_iter().flatten().find(|s| !s.trim().is_empty()).or_else(|| (!out.is_empty()).then(|| format!("N{}", k + 1))) else { return vec![] };
    let name = crate::clip(&name, 100);
    out.into_iter().map(|(f, v)| (format!("nz.{name}.{f}"), v)).collect()
}

/// A value with its units to SI base units (Pa, K, m³/s…); without units it is taken as SI.
fn to_si(v: f64, units: &str) -> f64 {
    if units.is_empty() {
        return v;
    }
    let u = units.replace("m3", "m^3").replace("m2", "m^2").replace("Pa.s", "Pa*s").replace("degC", "°C").replace("degF", "°F");
    crate::units::expr(&u).map_or(v, |(f, _, off)| f * v + off)
}

/// The symbol for an imported element: our own (round trip), else its class's, else by kind.
pub(crate) fn symbol_for(class: &str, own: Option<&str>, fallback: &str) -> (String, bool) {
    if let Some(s) = own.filter(|s| symbols::get(s).is_some()) {
        return (s.to_string(), true);
    }
    if let Some(s) = classes::get(class).and_then(|c| c.symbols.first()) {
        return (s.clone(), true);
    }
    if let Some(Some(s)) = dexpi_symbol(class) {
        return (s.to_string(), true);
    }
    (fallback.to_string(), false)
}

/// An instrument tag's letters and its number as written (leading zeros and a suffix kept:
/// "FT-0084A" is FT and 0084A), for DEXPI's function category, functions and number.
pub(crate) fn instrument_parts(tag: &str) -> (String, String) {
    let t = tag.trim();
    let letters: String = t.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase();
    let rest = t[letters.len()..].trim_start_matches(['-', ' ', '_', '.']).to_string();
    (letters, rest)
}

/// Reads a DEXPI file of either version: DEXPI 2.0 (DEXPI XML) or DEXPI 1.x (Proteus XML).
pub fn read_any(text: &str) -> Result<(Project, Vec<String>), String> {
    if crate::dexpi2::is_dexpi2(text) { crate::dexpi2::read(text) } else { read(text) }
}

/// Reads a DEXPI (Proteus XML) P&ID into a new project with one sheet. Returns it with what could
/// not be read exactly, in words.
pub fn read(text: &str) -> Result<(Project, Vec<String>), String> {
    let root = tree(text)?;
    let mut warn: Vec<String> = vec![];
    let mut p = Project::new();
    let sheet_id = p.sheets[0].id;
    // The sheet: name, title, size from the drawing's extent.
    let units = root.kid("PlantInformation").and_then(|i| i.a("Units")).unwrap_or("mm").to_lowercase();
    let k = match units.as_str() {
        "m" | "metre" | "meter" => 1000.0,
        "cm" => 10.0,
        "inch" | "in" => 25.4,
        _ => 1.0,
    };
    let drawing = root.kid("Drawing");
    if let Some(d) = drawing {
        let s = &mut p.sheets[0];
        if let Some(n) = d.a("Name").filter(|n| !n.trim().is_empty()) {
            s.number = crate::clip(n, 60);
        }
        if let Some(t) = d.a("Title").filter(|n| !n.trim().is_empty()) {
            s.title = crate::clip(t, 200);
        }
        if let Some(sz) = d.a("Size").filter(|z| crate::model::SIZES.iter().any(|x| x.0 == *z)) {
            s.size = sz.to_string();
        }
    }
    let ext = drawing.and_then(|d| d.kid("Extent")).and_then(|e| e.kid("Max")).map(|m| (m.f("X") * k, m.f("Y") * k)).filter(|e| e.0 > 1.0 && e.1 > 1.0);
    let (sw, sh) = p.sheets[0].dims();
    let (ew, eh) = ext.unwrap_or((sw, sh));
    // Larger drawings are scaled down to fit the sheet.
    let fit = (sw / ew).min(sh / eh).min(1.0);
    let at = |el: &El| -> Option<([f64; 2], u8, bool)> {
        let pos = el.kid("Position")?;
        let l = pos.kid("Location")?;
        let (x, y) = (l.f("X") * k * fit, (eh - l.f("Y") * k) * fit);
        let rot = pos.kid("Reference").map_or(0, |r| match (r.f("X").round() as i32, r.f("Y").round() as i32) {
            (0, -1) => 1,
            (-1, 0) => 2,
            (0, 1) => 3,
            _ => 0,
        });
        let flip = pos.kid("Axis").is_some_and(|a| a.f("Z") < 0.0);
        Some(([x, y], rot, flip))
    };
    let coord = |c: &El| -> [f64; 2] { [c.f("X") * k * fit, (eh - c.f("Y") * k) * fit] };
    // Objects and their attributes.
    let mut unknown_classes: Vec<String> = vec![];
    let mut fill = |p: &mut Project, obj: u32, el: &El| {
        let class = p.obj(obj).map(|o| o.class.clone()).unwrap_or_default();
        let defs = classes::attrs(Some(p), &class);
        let Some(o) = p.obj_mut(obj) else { return };
        for (set, name, value, format, units) in generic(el) {
            if value.trim().is_empty() || [SYMBOL, KIND, FLOW, NOT_DRAWN].contains(&name.as_str()) || name.starts_with("ProcessInstrumentationFunction") || name == "LineNumberAssignmentClass" || name.ends_with("TagNameAssignmentClass") {
                continue;
            }
            let def = defs.iter().find(|a| (!a.dexpi.is_empty() && a.dexpi == name) || a.key == name);
            let key = match (def, set.as_str()) {
                (Some(a), _) => a.key.clone(),
                (None, "DatumSchemaAttributes") => crate::clip(&name, 60),
                (None, _) => format!("dexpi_{}", crate::clip(&name, 60)),
            };
            let numeric = format == "double" || def.is_some_and(|a| !a.q.is_empty());
            let val = match value.trim().parse::<f64>() {
                Ok(x) if numeric && x.is_finite() => Val::Num(if def.is_some_and(|a| !a.q.is_empty()) { to_si(x, &units) } else { x }),
                _ => Val::Text(crate::clip(&value, 1000)),
            };
            o.data.insert(key, val);
        }
    };
    let tag_of = |el: &El| -> String {
        el.a("TagName").map(str::to_string).or_else(|| generic(el).into_iter().find(|g| g.1 == "TagName" || g.1.ends_with("TagNameAssignmentClass")).map(|g| g.2)).unwrap_or_default()
    };
    let own_symbol = |el: &El| -> Option<String> { generic(el).into_iter().find(|g| g.1 == SYMBOL).map(|g| g.2) };
    // A plant item drawn on no sheet: one written so (with its class), or, in a file with a
    // drawing, one with no position that no line reaches (`may`). A file of the plant alone, with
    // no positions at all, is laid out on the sheet instead.
    let mut found: Vec<&El> = vec![];
    walk(&root, "Connection", &mut found);
    let reached: HashSet<&str> = found.iter().flat_map(|c| [c.a("FromID"), c.a("ToID")]).flatten().collect();
    found.clear();
    walk(&root, "Position", &mut found);
    let drawing = !found.is_empty();
    let not_drawn = |el: &El, may: bool| -> Option<String> {
        if let Some(g) = generic(el).into_iter().find(|g| g.1 == NOT_DRAWN) {
            return Some(g.2);
        }
        let mut ids = vec![];
        ids_in(el, &mut ids);
        (may && drawing && el.kid("Position").is_none() && !ids.iter().any(|i| reached.contains(i))).then(String::new)
    };
    // Its class: as written, else the class read.
    let class_for = |mark: &str, read: String| if mark.trim().is_empty() { read } else { crate::clip(mark, 60) };
    // Where things went: element ID → (item, its position); nozzle ID → (item, nozzle point).
    let mut items: HashMap<String, u32> = HashMap::new();
    // A nozzle without a position (a file of the plant alone, no drawing): its equipment's
    // process connections in turn.
    let mut nozzles: HashMap<String, (u32, Option<[f64; 2]>, usize)> = HashMap::new();
    let mut nozzle_count: HashMap<u32, usize> = HashMap::new();
    let mut grid = 0usize;
    let mut place = |p: &mut Project, el: &El, sym: &str, class: &str, tag: &str, fill_attrs: &mut dyn FnMut(&mut Project, u32, &El)| -> u32 {
        let (pt, rot, flip) = at(el).unwrap_or_else(|| {
            grid += 1;
            ([30.0 + (grid % 10) as f64 * 35.0, 30.0 + (grid / 10) as f64 * 35.0], 0, false)
        });
        let obj = p.new_obj(class, tag);
        fill_attrs(p, obj, el);
        let id = p.id();
        p.items.push(Item { id, sheet: sheet_id, sym: sym.into(), x: pt[0], y: pt[1], rot, flip, scale: 1.0, obj, link: 0, virt: false, base: String::new() });
        id
    };
    let mut equipment: Vec<&El> = vec![];
    fn walk<'a>(el: &'a El, name: &str, out: &mut Vec<&'a El>) {
        for c in &el.kids {
            if c.name == name {
                out.push(c);
            }
            walk(c, name, out);
        }
    }
    // Equipment, and the equipment inside it; a part (a chamber, an impeller…) is not drawn on its
    // own, its nozzles are its equipment's.
    let mut part_of: HashMap<*const El, *const El> = HashMap::new();
    // A part may also stand on its own in the file, its equipment naming it ("is the location of").
    let mut located: HashMap<String, *const El> = HashMap::new();
    for c in root.kids.iter().filter(|c| c.name == "Equipment") {
        for a in c.kids.iter().filter(|k| k.name == "Association" && k.a("Type") == Some("is the location of")) {
            if let Some(i) = a.a("ItemID") {
                located.insert(i.to_string(), c as *const El);
            }
        }
    }
    fn walk_eq<'a>(el: &'a El, owner: Option<&'a El>, located: &HashMap<String, *const El>, out: &mut Vec<&'a El>, part_of: &mut HashMap<*const El, *const El>) {
        let class = el.a("ComponentClass").unwrap_or("");
        let is_part = matches!(dexpi_symbol(class), Some(None));
        if owner.is_none() && is_part {
            if let Some(&o) = el.a("ID").and_then(|i| located.get(i)) {
                part_of.insert(el as *const El, o);
                for c in el.kids.iter().filter(|c| c.name == "Equipment") {
                    walk_eq(c, Some(el), located, out, part_of);
                }
                return;
            }
        }
        let part = owner.is_some() && is_part;
        let me = if part { owner.expect("an owner") } else { el };
        if part {
            part_of.insert(el as *const El, me as *const El);
        } else {
            out.push(el);
        }
        for c in el.kids.iter().filter(|c| c.name == "Equipment") {
            walk_eq(c, Some(me), located, out, part_of);
        }
    }
    for c in root.kids.iter().filter(|c| c.name == "Equipment") {
        walk_eq(c, None, &located, &mut equipment, &mut part_of);
    }
    let mut eq_item: HashMap<*const El, u32> = HashMap::new();
    for el in &equipment {
        let class = el.a("ComponentClass").unwrap_or("Equipment").to_string();
        let nozzle_data: Vec<(String, Val)> = el.kids.iter().filter(|c| c.name == "Nozzle").enumerate().flat_map(|(k, n)| nozzle_data(n, k)).collect();
        if let Some(mark) = not_drawn(el, true) {
            let (sym, known) = symbol_for(&class, None, "vvessel");
            let obj = p.new_obj(&class_for(&mark, if classes::get(&class).is_some() { class.clone() } else { classes::class_name_for(&sym) }), &tag_of(el));
            fill(&mut p, obj, el);
            if let Some(o) = p.obj_mut(obj) {
                if !known && mark.trim().is_empty() {
                    o.data.insert("dexpi_class".into(), Val::Text(class.clone()));
                }
                o.data.extend(nozzle_data);
            }
            continue;
        }
        let (sym, known) = match symbol_for(&class, own_symbol(el).as_deref(), "vvessel") {
            // A column section tagged and drawn on its own (a bed in a column).
            (_, false) if class.starts_with("Column") => ("column_packed".to_string(), true),
            x => x,
        };
        if !known {
            unknown_classes.push(class.clone());
        }
        let cls = if classes::get(&class).is_some() { class.clone() } else { classes::class_name_for(&sym) };
        let id = place(&mut p, el, &sym, &cls, &tag_of(el), &mut fill);
        if !known {
            if let Some(o) = p.items.last().map(|i| i.obj).and_then(|o| p.obj_mut(o)) {
                o.data.insert("dexpi_class".into(), Val::Text(class.clone()));
            }
        }
        if let Some(eid) = el.a("ID") {
            items.insert(eid.to_string(), id);
        }
        eq_item.insert(*el as *const El, id);
        let obj = p.item(id).map_or(0, |i| i.obj);
        if let Some(o) = p.obj_mut(obj) {
            o.data.extend(nozzle_data);
        }
        for n in el.kids.iter().filter(|c| c.name == "Nozzle") {
            if let Some(nid) = n.a("ID") {
                let k = nozzle_count.entry(id).or_default();
                nozzles.insert(nid.to_string(), (id, at(n).map(|x| x.0), *k));
                *k += 1;
            }
        }
    }
    // The parts' nozzles (and the parts themselves, named in connections) go to their equipment.
    let mut parts: Vec<&El> = vec![];
    walk(&root, "Equipment", &mut parts);
    for el in parts.iter().filter(|e| part_of.contains_key(&(**e as *const El))) {
        let mut owner = part_of[&(*el as *const El)];
        while let Some(o) = part_of.get(&owner) {
            owner = *o;
        }
        let Some(&id) = eq_item.get(&owner) else { continue };
        if let Some(eid) = el.a("ID") {
            items.insert(eid.to_string(), id);
        }
        let data: Vec<(String, Val)> = el.kids.iter().filter(|c| c.name == "Nozzle").enumerate().flat_map(|(k, n)| nozzle_data(n, k)).collect();
        let obj = p.item(id).map_or(0, |i| i.obj);
        if let Some(o) = p.obj_mut(obj) {
            o.data.extend(data);
        }
        for n in el.kids.iter().filter(|c| c.name == "Nozzle") {
            if let Some(nid) = n.a("ID") {
                let k = nozzle_count.entry(id).or_default();
                nozzles.insert(nid.to_string(), (id, at(n).map(|x| x.0), *k));
                *k += 1;
            }
        }
    }
    // Instrumentation functions.
    let mut pifs: Vec<&El> = vec![];
    walk(&root, "ProcessInstrumentationFunction", &mut pifs);
    for el in &pifs {
        let g = generic(el);
        let get = |n: &str| g.iter().find(|x| x.1 == n || x.1 == format!("{n}AssignmentClass")).map(|x| x.2.clone()).unwrap_or_default();
        let mut tag = tag_of(el);
        if tag.is_empty() {
            let (c, f, n) = (get("ProcessInstrumentationFunctionCategory"), get("ProcessInstrumentationFunctions"), get("ProcessInstrumentationFunctionNumber"));
            if !c.is_empty() {
                tag = format!("{c}{f}-{n}").trim_end_matches('-').to_string();
            }
        }
        let loc = g.iter().find(|x| x.1 == "location").map(|x| x.2.clone()).unwrap_or_default();
        let fallback = match (loc.as_str(), get("LocationSpecialization").as_str()) {
            ("DCS", _) => "inst_dcs",
            ("Control room panel", _) | (_, "CentralLocation") => "inst_panel",
            ("Local panel", _) | (_, "ControlPanel") => "inst_aux",
            _ => "inst_field",
        };
        let (sym, _) = symbol_for("", own_symbol(el).as_deref(), fallback);
        if let Some(mark) = not_drawn(el, true) {
            let obj = p.new_obj(&class_for(&mark, classes::class_name_for(&sym)), &tag);
            fill(&mut p, obj, el);
            continue;
        }
        let id = place(&mut p, el, &sym, "Instrument", &tag, &mut fill);
        if let Some(o) = p.items.last().map(|i| i.obj) {
            let c = classes::class_name_for(&sym);
            if let Some(ob) = p.obj_mut(o) {
                ob.class = c;
            }
        }
        if let Some(eid) = el.a("ID") {
            items.insert(eid.to_string(), id);
        }
    }
    // Piping: components first (so connections can find them), then the segments. A pipe tee is
    // where lines branch, not a symbol: the first line to reach it holds it, the others join that.
    let mut tees: HashSet<String> = HashSet::new();
    let mut systems: Vec<&El> = vec![];
    walk(&root, "PipingNetworkSystem", &mut systems);
    for sys in &systems {
        for seg in sys.kids.iter().filter(|c| c.name == "PipingNetworkSegment") {
            // In a segment with a route or ends, a component without a position is still on the line.
            let may = seg.kid("CenterLine").is_none() && seg.kid("Connection").is_none();
            for c in seg.kids.iter().filter(|c| c.name == "PipingComponent" || c.name == "PipeOffPageConnector" || c.name == "PropertyBreak") {
                let class = c.a("ComponentClass").unwrap_or("PipingComponent").to_string();
                if class == "PipeTee" {
                    if let Some(cid) = c.a("ID") {
                        tees.insert(cid.to_string());
                    }
                    continue;
                }
                let fallback = if c.name == "PipeOffPageConnector" { "offpage" } else if class.contains("Valve") { "gate" } else { "unknown" };
                let (sym, known) = symbol_for(&class, own_symbol(c).as_deref(), fallback);
                let cls = if classes::get(&class).is_some() { class.clone() } else { classes::class_name_for(&sym) };
                if let Some(mark) = not_drawn(c, may) {
                    let obj = p.new_obj(&class_for(&mark, cls), &tag_of(c));
                    fill(&mut p, obj, c);
                    if let Some(o) = p.obj_mut(obj).filter(|_| !known && mark.trim().is_empty()) {
                        o.data.insert("dexpi_class".into(), Val::Text(class.clone()));
                    }
                    continue;
                }
                if !known {
                    unknown_classes.push(class.clone());
                }
                let id = place(&mut p, c, &sym, &cls, &tag_of(c), &mut fill);
                if !known {
                    if let Some(o) = p.items.last().map(|i| i.obj).and_then(|o| p.obj_mut(o)) {
                        o.data.insert("dexpi_class".into(), Val::Text(class.clone()));
                    }
                }
                if let Some(cid) = c.a("ID") {
                    items.insert(cid.to_string(), id);
                }
            }
        }
    }
    // Every segment's pieces get their ids first, so a branch can name the segment it joins.
    let mut seg_lines: HashMap<String, u32> = HashMap::new();
    struct Piece<'a> {
        seg: &'a El,
        sys: Option<u32>,
        kind: Kind,
        flip: bool,
    }
    let mut pieces: Vec<Piece> = vec![];
    for sys in &systems {
        let unconnected = matches!(sys.a("ID"), Some("PNS-UNCONNECTED" | NOT_DRAWN_SYSTEM));
        let obj = if unconnected {
            None
        } else {
            let o = p.new_obj(crate::model::LINE_CLASS, "");
            fill(&mut p, o, sys);
            Some(o)
        };
        for seg in sys.kids.iter().filter(|c| c.name == "PipingNetworkSegment") {
            if unconnected {
                continue;
            }
            let g = generic(seg);
            let kind = match g.iter().find(|x| x.1 == KIND).map(|x| x.2.as_str()) {
                Some("minor") => Kind::Minor,
                Some("utility") => Kind::Utility,
                _ => Kind::Major,
            };
            let flip = g.iter().any(|x| x.1 == FLOW && x.2 == "reversed");
            pieces.push(Piece { seg, sys: obj, kind, flip });
        }
    }
    let mut first_line: Vec<u32> = vec![];
    for pc in &pieces {
        let id = p.id();
        first_line.push(id);
        if let Some(sid) = pc.seg.a("ID") {
            seg_lines.insert(sid.to_string(), id);
        }
    }
    // The flows (signal and impulse lines) also take ids now.
    let mut flows: Vec<&El> = vec![];
    walk(&root, "InformationFlow", &mut flows);
    let mut flow_lines: Vec<u32> = vec![];
    for f in &flows {
        let id = p.id();
        flow_lines.push(id);
        if let Some(fid) = f.a("ID") {
            seg_lines.insert(fid.to_string(), id);
        }
    }
    // The end of a line at an element, near a point: a nozzle, the nearest port of an item, a
    // branch onto a segment, or open.
    let snapshot: HashMap<u32, Item> = p.items.iter().map(|i| (i.id, i.clone())).collect();
    let near_port = |item: u32, q: [f64; 2], process_only: bool| -> Option<u8> {
        let it = snapshot.get(&item)?;
        let s = symbols::get(&it.sym)?;
        let pl = Place::of(it);
        s.ports
            .iter()
            .enumerate()
            .filter(|(_, x)| !process_only || !x.signal)
            .map(|(k, x)| (k as u8, { let r = pl.pt([x.x, x.y]); (r[0] - q[0]).hypot(r[1] - q[1]) }))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    };
    let end_at = |id: Option<&str>, q: [f64; 2], process: bool| -> End {
        let Some(id) = id else { return End::Free { x: q[0], y: q[1] } };
        if let Some(&(item, nq, k)) = nozzles.get(id) {
            let port = match nq {
                Some(nq) => near_port(item, nq, true),
                None => snapshot.get(&item).and_then(|it| symbols::get(&it.sym)).and_then(|s| { let pr: Vec<u8> = s.ports.iter().enumerate().filter(|(_, x)| !x.signal).map(|(i, _)| i as u8).collect(); pr.get(k % pr.len().max(1)).copied() }),
            };
            if let Some(port) = port {
                return End::Port { item, port };
            }
        }
        if let Some(&item) = items.get(id) {
            if let Some(port) = near_port(item, q, process) {
                return End::Port { item, port };
            }
        }
        if let Some(&line) = seg_lines.get(id) {
            return End::Line { line, x: q[0], y: q[1] };
        }
        End::Free { x: q[0], y: q[1] }
    };
    let mut lost = 0usize;
    let mut tee_host: HashMap<String, u32> = HashMap::new();
    for (pc, &lid) in pieces.iter().zip(&first_line) {
        let pts: Vec<[f64; 2]> = pc.seg.kid("CenterLine").map(|c| c.kids.iter().filter(|k| k.name == "Coordinate").map(coord).collect()).unwrap_or_default();
        let conn = pc.seg.kid("Connection");
        let (from, to) = (conn.and_then(|c| c.a("FromID")), conn.and_then(|c| c.a("ToID")));
        let (qa, qb) = (pts.first().copied().unwrap_or([0.0, 0.0]), pts.last().copied().unwrap_or([0.0, 0.0]));
        // From → the components inside (not already an end) → To.
        let mids: Vec<u32> = pc.seg.kids.iter().filter(|c| c.name == "PipingComponent" || c.name == "PipeOffPageConnector").filter_map(|c| c.a("ID")).filter(|id| Some(*id) != from && Some(*id) != to).filter_map(|id| items.get(id).copied()).collect();
        // The line ids of this segment's pieces, known before its ends (a tee names the line it is on).
        let chunks = 1 + mids.iter().filter(|m| snapshot.get(m).and_then(|i| symbols::get(&i.sym)).is_some_and(|s| s.ports.iter().filter(|x| !x.signal).count() >= 2)).count();
        let ids: Vec<u32> = (0..chunks).map(|i| if i == 0 { lid } else { p.id() }).collect();
        let mut tee_end = |id: Option<&str>, q: [f64; 2], line: u32| -> Option<End> {
            let t = id.filter(|t| tees.contains(*t))?;
            Some(match tee_host.get(t) {
                Some(&h) if h != line => End::Line { line: h, x: q[0], y: q[1] },
                Some(_) => End::Free { x: q[0], y: q[1] },
                None => {
                    tee_host.insert(t.to_string(), line);
                    End::Free { x: q[0], y: q[1] }
                }
            })
        };
        let first = tee_end(from, qa, ids[0]).unwrap_or_else(|| end_at(from, qa, true));
        let last = tee_end(to, qb, ids[ids.len() - 1]).unwrap_or_else(|| end_at(to, qb, true));
        let mut nodes: Vec<End> = vec![first];
        for &m in &mids {
            let s = snapshot.get(&m).and_then(|i| symbols::get(&i.sym));
            let process: Vec<u8> = s.map(|s| s.ports.iter().enumerate().filter(|(_, x)| !x.signal).map(|(k, _)| k as u8).collect()).unwrap_or_default();
            if process.len() >= 2 {
                nodes.push(End::Port { item: m, port: process[0] });
                nodes.push(End::Port { item: m, port: process[1] });
            } else {
                lost += 1;
            }
        }
        nodes.push(last);
        for (i, pair) in nodes.chunks(2).enumerate() {
            let [a, b] = pair else { continue };
            let id = ids.get(i).copied().unwrap_or_else(|| p.id());
            p.lines.push(crate::model::Line { id, sheet: sheet_id, kind: pc.kind, a: a.clone(), b: b.clone(), pts: vec![], flip: pc.flip, obj: pc.sys.unwrap_or(0) });
        }
    }
    for (f, &lid) in flows.iter().zip(&flow_lines) {
        let pts: Vec<[f64; 2]> = f.kid("CenterLine").map(|c| c.kids.iter().filter(|k| k.name == "Coordinate").map(coord).collect()).unwrap_or_default();
        let conn = f.kid("Connection");
        let (qa, qb) = (pts.first().copied().unwrap_or([0.0, 0.0]), pts.last().copied().unwrap_or([0.0, 0.0]));
        let g = generic(f);
        let measuring = f.a("ComponentClass") == Some("MeasuringLineFunction");
        let kind = match g.iter().find(|x| x.1 == KIND).map(|x| x.2.as_str()) {
            Some("pneumatic") => Kind::Pneumatic,
            Some("data") => Kind::Data,
            Some("capillary") => Kind::Capillary,
            Some("minor") => Kind::Minor,
            Some("electric") => Kind::Electric,
            _ if measuring => Kind::Minor,
            _ => Kind::Electric,
        };
        let a = end_at(conn.and_then(|c| c.a("FromID")), qa, false);
        let b = end_at(conn.and_then(|c| c.a("ToID")), qb, false);
        // An impulse line is piping: a line-number object of its own, with its data.
        let obj = if kind.process() {
            let o = p.new_obj(crate::model::LINE_CLASS, "");
            fill(&mut p, o, f);
            o
        } else {
            0
        };
        p.lines.push(crate::model::Line { id: lid, sheet: sheet_id, kind, a, b, pts: vec![], flip: false, obj });
    }
    if lost > 0 {
        warn.push(format!("{lost} piping components without an inlet and an outlet were placed but not joined into their lines."));
    }
    unknown_classes.sort();
    unknown_classes.dedup();
    if !unknown_classes.is_empty() {
        warn.push(format!("Classes Datum Schema does not know were drawn with a stand-in symbol (their class is kept in the dexpi_class attribute): {}.", unknown_classes.join(", ")));
    }
    if fit < 1.0 {
        warn.push(format!("The drawing was larger than an {} sheet and was scaled to {:.0} % to fit.", p.sheets[0].size, fit * 100.0));
    }
    // A line end on a branch that pointed nowhere, a port that does not exist: normalize repairs.
    warn.extend(p.normalize());
    p.name = p.sheets[0].title.clone();
    Ok((p, warn))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use quick_xml::events::Event;

    /// Parses the document; returns (element name → count, every ID, every referenced ID).
    pub(crate) fn parse(text: &str) -> (HashMap<String, usize>, Vec<String>, Vec<String>) {
        let mut r = quick_xml::Reader::from_str(text);
        let (mut count, mut ids, mut refs) = (HashMap::new(), vec![], vec![]);
        loop {
            match r.read_event().expect("well-formed XML") {
                Event::Start(e) | Event::Empty(e) => {
                    *count.entry(e.name().0.to_string()).or_insert(0) += 1;
                    for a in e.attributes() {
                        let a = a.expect("a well-formed attribute");
                        let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).expect("escaped").to_string();
                        match a.key.0 {
                            "ID" => ids.push(v),
                            "FromID" | "ToID" => refs.push(v),
                            _ => {}
                        }
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        (count, ids, refs)
    }

    #[test]
    fn every_example_exports_well_formed_and_consistent() {
        for id in crate::examples::list().iter().map(|e| e.id) {
            let p = crate::examples::get(id).unwrap();
            for s in &p.sheets {
                let text = write(&p, s);
                let (count, ids, refs) = parse(&text);
                let unique: HashSet<&String> = ids.iter().collect();
                assert_eq!(unique.len(), ids.len(), "{id}: duplicate IDs");
                for r in &refs {
                    assert!(unique.contains(r), "{id}: {r} is referenced but not defined");
                }
                if !s.legend {
                    assert!(count.get("Equipment").copied().unwrap_or(0) >= 1, "{id}: {count:?}");
                    assert!(count.get("PipingNetworkSegment").copied().unwrap_or(0) >= 3, "{id}: {count:?}");
                }
            }
        }
    }

    #[test]
    fn the_pump_transfer_maps_to_dexpi_classes_and_attributes() {
        let p = crate::examples::get("pump").unwrap();
        let text = write(&p, &p.sheets[0]);
        for s in ["ComponentClass=\"CentrifugalPump\"", "TagName=\"P-101A\"", "ComponentClass=\"GateValve\"", "ComponentClass=\"CheckValve\"", "ComponentClass=\"ProcessInstrumentationFunction\"", "Name=\"ProcessInstrumentationFunctionCategoryAssignmentClass\" Value=\"L\"", "Name=\"LocationSpecialization\"", "ComponentClass=\"SignalLineFunction\"", "Name=\"DesignPressure\"", "Units=\"Pa\"", "Name=\"LineNumberAssignmentClass\" Value=\"3&quot;-P-1003-A1A\""] {
            assert!(text.contains(s), "missing {s}");
        }
        // Hostile text stays text.
        let mut q = p.clone();
        q.objects[0].tag = "<x & \"y\">".into();
        let (_, _, _) = parse(&write(&q, &q.sheets[0]));
    }

    /// Each line between two items as an unordered pair of (tag or symbol, port name).
    fn joins(p: &Project) -> Vec<String> {
        let name = |e: &End| match e {
            End::Port { item, port } => p.item(*item).map(|it| {
                let t = p.tag_of(it);
                let pn = symbols::get(&it.sym).and_then(|s| s.ports.get(*port as usize)).map_or("", |q| q.name);
                format!("{}:{pn}", if t.is_empty() { it.sym.clone() } else { t.to_string() })
            }),
            _ => None,
        };
        let mut v: Vec<String> = p.lines.iter().filter_map(|l| {
            let (a, b) = (name(&l.a)?, name(&l.b)?);
            Some(if a < b { format!("{a} — {b}") } else { format!("{b} — {a}") })
        }).collect();
        v.sort();
        v
    }

    #[test]
    fn every_example_comes_back_from_dexpi() {
        for id in crate::examples::list().iter().map(|e| e.id).filter(|id| *id != "pfd") {
            let p = crate::examples::get(id).unwrap();
            // The first P&ID sheet (a PFD is not a P&ID); the tags drawn on it (registered tags not
            // drawn yet are on no sheet).
            let sheet = p.sheets.iter().find(|s| !s.legend && !s.pfd).unwrap();
            let (q, warn) = read(&write(&p, sheet)).unwrap();
            assert!(warn.is_empty(), "{id}: {warn:?}");
            let tags = |p: &Project| { let mut t: Vec<String> = p.objects.iter().filter(|o| !o.tag.is_empty() && p.items.iter().any(|i| i.obj == o.id && p.sheet(i.sheet).is_some_and(|s| !s.pfd))).map(|o| o.tag.clone()).collect(); t.sort(); t };
            assert_eq!(tags(&q), tags(&p), "{id}: the same tags");
            let numbers = |p: &Project| { let mut n: Vec<String> = p.objects.iter().filter(|o| o.class == crate::model::LINE_CLASS).map(|o| obj_number(p, o.id)).filter(|n| !n.is_empty()).collect(); n.sort(); n.dedup(); n };
            assert_eq!(numbers(&q), numbers(&p), "{id}: the same line numbers");
            let mut only = p.clone();
            only.lines.retain(|l| l.sheet == sheet.id);
            assert_eq!(joins(&q), joins(&only), "{id}: the same connections");
            // The items sit where they were, turned and mirrored the same.
            // (Matched by tag and place, to a micron as the file writes it: "Find the faults" has a
            // duplicate tag on purpose.)
            let mut pairs = vec![];
            for it in p.items.iter().filter(|i| i.sheet == sheet.id) {
                let t = p.tag_of(it);
                if t.is_empty() { continue; }
                let o = q.items.iter().find(|x| q.tag_of(x) == t && (x.x - it.x).abs() < 1e-3 && (x.y - it.y).abs() < 1e-3).unwrap_or_else(|| panic!("{id}: {t} moved"));
                // (What it stands for: a drawing standard's own drawing comes back as the symbol it shows.)
                assert!(o.rot == it.rot && o.flip == it.flip && o.base_key() == it.base_key(), "{id}: {t}");
                pairs.push((it.obj, o.obj));
            }
            // Data comes back in SI.
            for (a, b) in pairs {
                let (o, back) = (p.obj(a).unwrap(), q.obj(b).unwrap());
                for (k, v) in o.data.iter().filter(|(k, _)| !crate::propagate::hidden(k)) {
                    let w = back.data.get(k).unwrap_or_else(|| panic!("{id}: {} lost {k}", o.tag));
                    match (v, w) {
                        (Val::Num(a), Val::Num(b)) => assert!((a - b).abs() <= 1e-6 * a.abs().max(1.0), "{id}: {} {k} {a} {b}", o.tag),
                        _ => assert_eq!(v.text(), w.text(), "{id}: {} {k}", o.tag),
                    }
                }
            }
            // The checks find what they found before (but a P&ID's links to its PFD's streams, rule
            // 16: one sheet travels, its PFD does not).
            let issues = |p: &Project| { let net = crate::graph::Net::new(p); let h = crate::hydraulics::all(p, &net); let mut v: Vec<(u8, String)> = crate::checks::run(p, &net, &h).into_iter().filter(|i| i.rule != 16).map(|i| (i.rule, i.msg)).collect(); v.sort(); v };
            assert_eq!(issues(&q), issues(&p), "{id}");
        }
    }

    #[test]
    fn a_foreign_file_with_other_units_and_unknown_classes() {
        let xml = r#"<?xml version="1.0"?>
<PlantModel>
  <PlantInformation Units="m"/>
  <Drawing Name="X-1" Title="Test" Size="A1"><Extent><Min X="0" Y="0"/><Max X="2" Y="1"/></Extent></Drawing>
  <Equipment ID="E1" ComponentClass="CentrifugalPump" TagName="P-1"><Position><Location X="0.2" Y="0.5"/></Position>
    <Nozzle ID="N1"><Position><Location X="0.194" Y="0.5"/></Position></Nozzle>
    <GenericAttributes Set="DexpiAttributes"><GenericAttribute Name="DesignPressure" Value="10" Format="double" Units="bar"/></GenericAttributes>
  </Equipment>
  <Equipment ID="E2" ComponentClass="Teapot" TagName="T-1"><Position><Location X="1" Y="0.5"/></Position></Equipment>
  <PipingNetworkSystem ID="S1">
    <GenericAttributes Set="DexpiAttributes"><GenericAttribute Name="NominalDiameter" Value="4"/></GenericAttributes>
    <PipingNetworkSegment ID="G1"><CenterLine><Coordinate X="0.194" Y="0.5"/><Coordinate X="0.8" Y="0.5"/></CenterLine>
      <PipingComponent ID="V1" ComponentClass="BallValve" TagName="HV-1"><Position><Location X="0.5" Y="0.5"/></Position></PipingComponent>
      <Connection FromID="N1" ToID="E2"/>
    </PipingNetworkSegment>
  </PipingNetworkSystem>
</PlantModel>"#;
        let (q, warn) = read(xml).unwrap();
        assert!(warn.iter().any(|w| w.contains("Teapot")), "{warn:?}");
        assert!(warn.iter().any(|w| w.contains("scaled")), "{warn:?}");
        let pump = q.objects.iter().find(|o| o.tag == "P-1").unwrap();
        assert!(matches!(pump.data.get("design_p"), Some(Val::Num(x)) if (x - 1e6).abs() < 1.0), "{:?}", pump.data);
        assert_eq!(q.sheets[0].size, "A1");
        let hv = q.items.iter().find(|i| q.tag_of(i) == "HV-1").unwrap();
        assert_eq!(hv.sym, "ball");
        // The segment runs pump → valve → teapot: two pieces through the valve, one line number.
        let through: Vec<_> = q.lines.iter().filter(|l| [&l.a, &l.b].iter().any(|e| matches!(e, End::Port { item, .. } if *item == hv.id))).collect();
        assert_eq!(through.len(), 2);
        assert_eq!(through[0].obj, through[1].obj);
        assert_eq!(q.data_of(through[0].obj).get("size"), Some(&Val::Text("4".into())));
    }

    /// The pump example with a process flow diagram first, a second P&ID sheet, and plant objects
    /// drawn nowhere: a vessel with nozzle data whose "pid" names sheet 2 (in other case and
    /// spacing), an instrument whose "pid" names no sheet, a valve with none, a cable (not carried).
    pub(crate) fn not_drawn() -> Project {
        let mut p = crate::examples::get("pump").unwrap();
        let pfd = Sheet { id: p.id(), number: "PFD-001".into(), pfd: true, ..Sheet::default() };
        p.sheets.insert(0, pfd);
        let s2 = Sheet { id: p.id(), number: "PID - 002".into(), ..Sheet::default() };
        p.sheets.push(s2);
        let t = |s: &str| Val::Text(s.into());
        for (class, tag, data) in [
            ("Vessel", "V-900", vec![("pid", t("pid-002")), ("design_p", Val::Num(1.2e6)), ("service", t("Surge drum")), ("nz.N1.size", t("4")), ("nz.N1.rating", t("150#")), ("nz.N1.service", t("Feed")), ("nz.N2.size", t("2")), ("nz.N2.service", t("Vent"))]),
            ("ProcessInstrumentationFunction", "PT-901", vec![("pid", t("PID-404")), ("range", t("0-10 bar")), ("manufacturer", t("Acme <&> \"Co\""))]),
            ("BallValve", "HV-902", vec![("size", t("2")), ("note", t("locked open"))]),
            ("Cable", "C-903", vec![("pid", t("PID-002"))]),
        ] {
            let o = p.new_obj(class, tag);
            p.obj_mut(o).unwrap().data.extend(data.into_iter().map(|(k, v)| (k.to_string(), v)));
        }
        p
    }

    /// Two objects' data are the same (numbers to a part in a million).
    pub(crate) fn same_data(a: &crate::model::Data, b: &crate::model::Data, what: &str) {
        let keys = |d: &crate::model::Data| d.keys().filter(|k| !crate::propagate::hidden(k)).cloned().collect::<Vec<_>>();
        assert_eq!(keys(a), keys(b), "{what}");
        for (k, v) in a.iter().filter(|(k, _)| !crate::propagate::hidden(k)) {
            match (v, &b[k]) {
                (Val::Num(x), Val::Num(y)) => assert!((x - y).abs() <= 1e-6 * x.abs().max(1.0), "{what} {k}"),
                (v, w) => assert_eq!(v, w, "{what} {k}"),
            }
        }
    }

    /// A DEXPI version's reader.
    pub(crate) type Reader = fn(&str) -> Result<(Project, Vec<String>), String>;

    /// Exported sheet by sheet and read back, each object drawn nowhere comes back once, with its
    /// sheet, still drawn nowhere, its class, tag and data whole. `write` and `read` are a DEXPI
    /// version's; `out` names the files left in `DEXPI_OUT` for CI's checks.
    pub(crate) fn objects_not_drawn_round_trip(write: fn(&Project, &Sheet) -> String, read: Reader, out: &str) {
        let p = not_drawn();
        let tags = ["V-900", "PT-901", "HV-902", "C-903"];
        let first = p.sheets.iter().find(|s| !s.pfd).unwrap().number.clone();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for s in &p.sheets {
            let x = write(&p, s);
            if let Some(dir) = std::env::var_os("DEXPI_OUT").filter(|_| !out.is_empty() && !s.pfd) {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(std::path::Path::new(&dir).join(format!("example-{out}-{}.xml", s.id)), &x).unwrap();
            }
            if s.pfd {
                assert!(tags.iter().all(|t| !x.contains(t)), "nothing with the process flow diagram");
                continue;
            }
            let (q, _) = read(&x).unwrap();
            for t in tags {
                let Some(o) = q.objects.iter().find(|o| o.tag == t) else { continue };
                *seen.entry(t).or_default() += 1;
                assert!(!q.items.iter().any(|i| i.obj == o.id), "{t} is drawn nowhere");
                assert_eq!(s.number, if t == "V-900" { "PID - 002" } else { first.as_str() }, "{t}'s sheet");
                let src = p.objects.iter().find(|x| x.tag == t).unwrap();
                assert_eq!(o.class, src.class, "{t}");
                same_data(&src.data, &o.data, t);
            }
            // What is drawn still comes back drawn.
            let drawn = p.items.iter().filter(|i| i.sheet == s.id && !i.virt && role(&p, i) != Role::Skip).count();
            assert_eq!(q.items.iter().filter(|i| role(&q, i) != Role::Skip).count(), drawn, "{}", s.number);
        }
        assert_eq!(seen, HashMap::from([("V-900", 1), ("PT-901", 1), ("HV-902", 1)]));
    }

    #[test]
    fn objects_not_drawn_go_out_with_their_sheet() {
        objects_not_drawn_round_trip(write, read, "");
        // Without a position, their class in our own attribute.
        let p = not_drawn();
        let x = write(&p, p.sheets.last().unwrap());
        assert!(x.contains("<Equipment ID=\"EQ-O") && !x.contains("<Position><Location"), "{x}");
        assert!(x.contains("Name=\"DatumSchemaNotDrawn\" Value=\"Vessel\""));
        // A virtual instrument goes out too, once.
        let mut v = crate::examples::get("pump").unwrap();
        let it = v.items.iter().find(|i| symbols::get(&i.sym).is_some_and(|s| s.cat == symbols::Cat::Instrument)).unwrap().clone();
        let tag = v.tag_of(&it).to_string();
        v.items.retain(|i| i.id != it.id);
        let id = v.id();
        v.items.push(Item { id, virt: true, ..it });
        let x = write(&v, &v.sheets[0]);
        assert_eq!(x.matches(&format!("TagName=\"{tag}\"")).count(), 1, "{tag} once, as not drawn");
    }

    /// A nozzle's size, rating and service go out on the nozzle (once) and come back on the
    /// equipment exactly; a name that matches no nozzle stays with the equipment.
    #[test]
    fn nozzle_data_travels_on_the_nozzle() {
        let (p, before) = nozzle_project();
        let x = write(&p, &p.sheets[0]);
        assert!(x.contains("<GenericAttribute Name=\"NominalDiameterRepresentationAssignmentClass\" Value=\"3\""), "size by its DEXPI name");
        assert!(x.contains("<GenericAttribute Name=\"NominalPressureRepresentationAssignmentClass\" Value=\"150#\""), "rating by its DEXPI name");
        assert_eq!(x.matches("Name=\"nz.").count(), 1, "only the unmatched name is equipment data");
        let (q, _) = read(&x).unwrap();
        let pump = q.objects.iter().find(|o| o.tag == "P-101A").unwrap();
        let nz: Vec<(&String, &Val)> = pump.data.iter().filter(|(k, _)| k.starts_with("nz.")).collect();
        assert_eq!(nz, before.iter().map(|(k, v)| (k, v)).collect::<Vec<_>>());
    }

    /// The pump example with nozzle data on P-101A: under its first nozzle's name, under the name
    /// a DEXPI file gives its second ("N2 …"), and under a name no nozzle has.
    pub(crate) fn nozzle_project() -> (Project, Vec<(String, Val)>) {
        let mut p = crate::examples::get("pump").unwrap();
        let it = p.items.iter().find(|i| p.tag_of(i) == "P-101A").unwrap().clone();
        let s = symbols::get(&it.sym).unwrap();
        let names: Vec<&str> = s.ports.iter().filter(|q| !q.signal).map(|q| q.name).collect();
        let t = |s: &str| Val::Text(s.into());
        let data = vec![
            (format!("nz.{}.size", names[0]), t("3")),
            (format!("nz.{}.rating", names[0]), t("150#")),
            (format!("nz.{}.service", names[0]), t("Suction")),
            (format!("nz.N2 {}.size", names[1]), t("2")),
            ("nz.N9.size".to_string(), t("1")),
        ];
        p.obj_mut(it.obj).unwrap().data.extend(data.clone());
        let mut d: Vec<(String, Val)> = p.obj(it.obj).unwrap().data.iter().filter(|(k, _)| k.starts_with("nz.")).map(|(k, v)| (k.clone(), v.clone())).collect();
        d.sort_by(|a, b| a.0.cmp(&b.0));
        (p, d)
    }

    /// Another program's file with a drawing: a plant item with no position that no line reaches
    /// is drawn nowhere, of a known class or not; one with a position is drawn, its nozzle's size
    /// on it.
    #[test]
    fn a_plant_item_without_graphics_is_not_drawn() {
        let xml = r#"<?xml version="1.0"?>
<PlantModel>
  <Drawing Name="X-1" Size="A3"><Extent><Min X="0" Y="0"/><Max X="420" Y="297"/></Extent></Drawing>
  <Equipment ID="E1" ComponentClass="CentrifugalPump" TagName="P-1"><Position><Location X="100" Y="100"/></Position>
    <Nozzle ID="E1-N1"><GenericAttributes Set="DexpiAttributes"><GenericAttribute Name="SubTagNameAssignmentClass" Value="N1"/><GenericAttribute Name="NominalDiameterRepresentationAssignmentClass" Value="DN50"/></GenericAttributes></Nozzle>
  </Equipment>
  <Equipment ID="E2" ComponentClass="Tank" TagName="T-2"><Nozzle ID="E2-N1"/></Equipment>
  <Equipment ID="E3" ComponentClass="Teapot" TagName="X-3"/>
  <ProcessInstrumentationFunction ID="I1"><GenericAttributes Set="DexpiAttributes"><GenericAttribute Name="ProcessInstrumentationFunctionCategoryAssignmentClass" Value="T"/><GenericAttribute Name="ProcessInstrumentationFunctionsAssignmentClass" Value="I"/><GenericAttribute Name="ProcessInstrumentationFunctionNumberAssignmentClass" Value="7"/></GenericAttributes></ProcessInstrumentationFunction>
  <PipingNetworkSystem ID="S1"><PipingNetworkSegment ID="G1"><PipingComponent ID="V1" ComponentClass="GateValve" TagName="HV-4"/></PipingNetworkSegment></PipingNetworkSystem>
</PlantModel>"#;
        let (q, _) = read(xml).unwrap();
        let drawn = |t: &str| { let o = q.objects.iter().find(|o| o.tag == t).unwrap_or_else(|| panic!("{t} lost")); q.items.iter().any(|i| i.obj == o.id) };
        assert!(drawn("P-1"));
        for t in ["T-2", "X-3", "TI-7", "HV-4"] {
            assert!(!drawn(t), "{t} is drawn nowhere");
        }
        let obj = |t: &str| q.objects.iter().find(|o| o.tag == t).unwrap();
        assert_eq!(obj("T-2").class, "Tank");
        assert_eq!(obj("HV-4").class, "GateValve");
        assert_eq!(obj("X-3").data.get("dexpi_class"), Some(&Val::Text("Teapot".into())));
        assert_eq!(obj("P-1").data.get("nz.N1.size"), Some(&Val::Text("DN50".into())));
        assert!(q.clone().normalize().is_empty());
    }

    #[test]
    fn damaged_or_foreign_xml_is_refused_politely() {
        assert!(read("not xml <<").is_err());
        assert!(read("<a><b></a>").is_err());
        assert!(read("<Other/>").unwrap_err().contains("PlantModel"));
        let mut r = 11u64;
        for n in [10usize, 500, 20_000] {
            let bytes: Vec<u8> = (0..n).map(|_| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; (r % 96 + 32) as u8 }).collect();
            let _ = read(&String::from_utf8_lossy(&bytes));
        }
        let deep = "<PlantModel>".to_string() + &"<X>".repeat(300) + &"</X>".repeat(300) + "</PlantModel>";
        assert!(read(&deep).is_err());
    }

    /// The DEXPI 1.3 example P&IDs the DEXPI association publishes (CC BY 4.0, not kept in this
    /// repository: CI downloads them at a fixed version into the folder `DEXPI_EXAMPLES` names;
    /// without it this test says so and passes). Every file reads into a sound project with what
    /// it shows: its equipment, instruments with their tags, lines joined to nozzles, parts folded
    /// into their equipment, tees as branches; and it goes out and comes back the same.
    #[test]
    fn the_official_dexpi_examples_read() {
        let Some(dir) = std::env::var_os("DEXPI_EXAMPLES") else {
            eprintln!("DEXPI_EXAMPLES is not set: the official DEXPI examples were not read.");
            return;
        };
        let mut files = vec![];
        let mut stack = vec![std::path::PathBuf::from(dir)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("the examples folder").flatten() {
                let pth = e.path();
                if pth.is_dir() { stack.push(pth) } else if pth.extension().is_some_and(|x| x == "xml") && !pth.to_string_lossy().contains("reference_pid") { files.push(pth) }
            }
        }
        files.sort();
        assert!(files.len() >= 35, "{} example files", files.len());
        let mut by_name: HashMap<String, Project> = HashMap::new();
        for f in &files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            let text = String::from_utf8_lossy(&std::fs::read(f).unwrap()).into_owned();
            let (p, warn) = read(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(p.clone().normalize().is_empty(), "{name} is not sound");
            let unknown = p.items.iter().filter(|i| i.sym == "unknown").count();
            assert!(unknown <= usize::from(name.starts_with("C03")), "{name}: {unknown} stand-ins; {warn:?}");
            // Out as DEXPI 1.3 and back: the same symbols and tags.
            let back = read(&write(&p, &p.sheets[0])).unwrap_or_else(|e| panic!("{name} back: {e}")).0;
            let tags = |p: &Project| { let mut v: Vec<String> = p.items.iter().map(|i| format!("{} {}", i.sym, p.tag_of(i))).collect(); v.sort(); v };
            assert_eq!(tags(&back), tags(&p), "{name}: round trip");
            by_name.insert(name[..3].to_string(), p);
        }
        let tags = |k: &str| by_name[k].objects.iter().map(|o| o.tag.clone()).filter(|t| !t.is_empty()).collect::<HashSet<_>>();
        // Equipment parts are part of their equipment: one tank, not a tank and its chambers.
        assert_eq!(by_name["E01"].items.len(), 1);
        assert_eq!(by_name["E07"].items.len(), 1);
        // Instruments: letters and number, where they are.
        for t in ["FIC-032", "YCS-033", "US-031"] {
            assert!(tags("I06").contains(t), "I06 lacks {t}: {:?}", tags("I06"));
        }
        assert!(tags("I01").contains("LI-01"));
        assert!(by_name["I06"].items.iter().filter(|i| i.sym == "inst_panel").count() == 3, "central location: control room");
        // A pipe between two nozzles joins them.
        let p01 = &by_name["P01"];
        assert!(p01.lines.iter().any(|l| matches!(l.a, End::Port { .. }) && matches!(l.b, End::Port { .. })), "{:?}", p01.lines);
        // The reference P&ID: its pump, exchanger, tank, valves and instruments.
        let c01 = &by_name["C01"];
        for s in ["pump_cent", "pump_pd", "hx_plate", "hx_fixed", "tank_cone", "psv", "check"] {
            assert!(c01.items.iter().any(|i| i.sym == s), "C01 lacks {s}");
        }
        // Tees are branches: some line ends on another line.
        assert!(c01.lines.iter().any(|l| matches!(l.a, End::Line { .. }) || matches!(l.b, End::Line { .. })));
    }
}