//! The symbol library: Datum Schema's own vector drawings, following the conventions of the public
//! symbol standards (ISO 10628-2 for equipment, valves, fittings and lines; ISA-5.1 for instrument
//! bubbles and letter codes). Each symbol is one definition: name, category, size, ports (the
//! connection points, with the direction a line leaves them) and its drawing in a small language
//! (below), from which the engine makes the window's SVG and the DXF blocks.
//!
//! Drawing language, millimetres at 1:1 round the symbol's centre, y down; commands split by `;`:
//! `l x y x y …` polyline · `p …` closed outline · `f …` filled shape · `d …` dashed polyline ·
//! `c cx cy r` circle · `fc cx cy r` filled circle · `a cx cy r a0 a1` arc (degrees, clockwise
//! from +x) · `e cx cy rx ry a0 a1` elliptical arc · `r x y w h` rectangle · `t x y size text`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[serde(rename_all = "lowercase")]
pub enum Cat {
    #[default]
    Vessel,
    Rotating,
    Heat,
    Valve,
    Control,
    Fitting,
    Instrument,
    Primary,
    Mark,
    Connector,
}

impl Cat {
    pub const ALL: [Cat; 10] = [Cat::Vessel, Cat::Rotating, Cat::Heat, Cat::Valve, Cat::Control, Cat::Fitting, Cat::Instrument, Cat::Primary, Cat::Mark, Cat::Connector];
    pub fn name(self) -> &'static str {
        match self {
            Cat::Vessel => "Vessels",
            Cat::Rotating => "Rotating equipment",
            Cat::Heat => "Heat transfer",
            Cat::Valve => "Manual valves",
            Cat::Control => "Control and relief valves",
            Cat::Fitting => "Fittings and specials",
            Cat::Instrument => "Instruments",
            Cat::Primary => "Primary elements",
            Cat::Mark => "Line marks",
            Cat::Connector => "Connectors",
        }
    }
    /// Equipment: listed in the equipment list.
    pub fn equipment(self) -> bool {
        matches!(self, Cat::Vessel | Cat::Rotating | Cat::Heat)
    }
    /// Valves: listed in the valve list.
    pub fn valve(self) -> bool {
        matches!(self, Cat::Valve | Cat::Control)
    }
    /// Instruments: listed in the instrument index.
    pub fn instrument(self) -> bool {
        matches!(self, Cat::Instrument | Cat::Primary)
    }
    /// The layer it is drawn on (View › Layers and the DXF layers).
    pub fn layer(self) -> &'static str {
        match self {
            Cat::Instrument | Cat::Primary => "instrument",
            Cat::Mark => "notes",
            _ => "process",
        }
    }
}

/// A connection point: position, the direction a line leaves it (0 right, 1 down, 2 left, 3 up),
/// its name, and whether it takes signals rather than fluid.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Port {
    pub x: f64,
    pub y: f64,
    pub dir: u8,
    pub name: &'static str,
    pub signal: bool,
}

#[derive(Debug, Serialize)]
pub struct Sym {
    pub key: &'static str,
    pub name: &'static str,
    pub cat: Cat,
    pub w: f64,
    pub h: f64,
    pub ports: Vec<Port>,
    #[serde(skip)]
    pub draw: &'static str,
    /// Prefix of automatic tags ("P" → P-101); empty: no tag.
    pub prefix: &'static str,
    /// Sits in a line: two process ports, dropped onto a line it splits it.
    pub inline: bool,
    /// A line may end here without being an open end (battery limit, drain, vent, connectors…).
    pub terminal: bool,
    /// Rare in practice: shown after the others in the palette.
    pub rare: bool,
    /// A valve body with an actuator, made from the two (0.11.17): not in the palette; the
    /// Inspector's Body and Actuator choose it.
    pub variant: bool,
    /// The valve body it is (its own key for a body that takes an actuator), and its actuator.
    pub body: &'static str,
    pub act: &'static str,
}

const fn p(x: f64, y: f64, dir: u8, name: &'static str) -> Port {
    Port { x, y, dir, name, signal: false }
}
const fn s(x: f64, y: f64, dir: u8, name: &'static str) -> Port {
    Port { x, y, dir, name, signal: true }
}

/// In-line ports at ±x.
fn io(x: f64) -> Vec<Port> {
    vec![p(-x, 0.0, 2, "in"), p(x, 0.0, 0, "out")]
}
/// The four signal ports of a square of half-width r.
fn box_ports(r: f64) -> Vec<Port> {
    bubble_ports(r)
}
/// The four signal ports of an instrument bubble of radius r.
fn bubble_ports(r: f64) -> Vec<Port> {
    vec![s(0.0, r, 1, "bottom"), s(0.0, -r, 3, "top"), s(-r, 0.0, 2, "left"), s(r, 0.0, 0, "right")]
}

struct Def(&'static str, &'static str, Cat, f64, f64, &'static str, &'static str, u8);
// Flags: 1 in-line, 2 terminal, 4 rare.

const BOWTIE: &str = "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5";

fn defs() -> Vec<(Def, Vec<Port>)> {
    use Cat::*;
    let vport = vec![p(0.0, -19.0, 3, "top"), p(0.0, 19.0, 1, "bottom"), p(-10.0, -8.0, 2, "left upper"), p(-10.0, 8.0, 2, "left lower"), p(10.0, -8.0, 0, "right upper"), p(10.0, 8.0, 0, "right lower")];
    let hport = vec![p(-21.0, 0.0, 2, "left end"), p(21.0, 0.0, 0, "right end"), p(-8.0, -9.0, 3, "top left"), p(8.0, -9.0, 3, "top right"), p(-8.0, 9.0, 1, "bottom left"), p(8.0, 9.0, 1, "bottom right")];
    let tport = vec![p(0.0, -15.0, 3, "roof"), p(-18.0, 10.0, 2, "left lower"), p(18.0, 10.0, 0, "right lower"), p(-18.0, -4.0, 2, "left upper"), p(18.0, -4.0, 0, "right upper"), p(0.0, 15.0, 1, "bottom")];
    let cport = vec![p(0.0, -36.0, 3, "top"), p(0.0, 36.0, 1, "bottom"), p(-8.0, -20.0, 2, "left upper"), p(-8.0, 0.0, 2, "feed"), p(-8.0, 20.0, 2, "left lower"), p(8.0, -20.0, 0, "right upper"), p(8.0, 0.0, 0, "right middle"), p(8.0, 20.0, 0, "right lower")];
    let pump = vec![p(-6.0, 0.0, 2, "suction"), p(8.0, -6.0, 0, "discharge")];
    let lr = |x: f64| vec![p(-x, 0.0, 2, "suction"), p(x, 0.0, 0, "discharge")];
    let hx = vec![p(-6.0, -6.0, 3, "shell in"), p(6.0, 6.0, 1, "shell out"), p(-20.0, 0.0, 2, "tube in"), p(20.0, 0.0, 0, "tube out")];
    let cvp = |y: f64| { let mut v = io(4.0); v.push(s(0.0, y, 3, "signal")); v };
    vec![
        // ---------- vessels
        (Def("vvessel", "Vertical vessel", Vessel, 20.0, 38.0, "l -10 -14 -10 14; l 10 -14 10 14; e 0 -14 10 5 180 360; e 0 14 10 5 0 180", "V", 0), vport.clone()),
        (Def("hdrum", "Horizontal drum", Vessel, 42.0, 18.0, "l -16 -9 16 -9; l -16 9 16 9; e -16 0 5 9 90 270; e 16 0 5 9 -90 90", "V", 0), hport.clone()),
        (Def("tank_cone", "Tank, cone roof", Vessel, 36.0, 30.0, "l -18 -10 -18 15 18 15 18 -10; l -18 -10 0 -15 18 -10", "T", 0), tport.clone()),
        (Def("tank_flat", "Tank, flat roof", Vessel, 36.0, 30.0, "p -18 -15 18 -15 18 15 -18 15", "T", 0), tport),
        // Equipment drawn as a plain box with its tag beside it, its kind not said (0.13.2): a box
        // with a connection on each side; choose its real symbol when known (Swap Symbol).
        (Def("equip_box", "Equipment, kind not set (box)", Vessel, 24.0, 16.0, "r -12 -8 24 16", "", 0), vec![p(-12.0, 0.0, 2, "left"), p(12.0, 0.0, 0, "right"), p(0.0, -8.0, 3, "top"), p(0.0, 8.0, 1, "bottom")]),
        (Def("column_trays", "Column with trays", Vessel, 16.0, 72.0, "l -8 -32 -8 32; l 8 -32 8 32; e 0 -32 8 4 180 360; e 0 32 8 4 0 180; d -8 -24 4 -24; d -4 -16 8 -16; d -8 -8 4 -8; d -4 8 8 8; d -8 16 4 16; d -4 24 8 24", "C", 0), cport.clone()),
        (Def("column_packed", "Column with packing", Vessel, 16.0, 72.0, "l -8 -32 -8 32; l 8 -32 8 32; e 0 -32 8 4 180 360; e 0 32 8 4 0 180; l -8 -26 8 -26; l -8 -6 8 -6; l -8 -26 8 -6; l 8 -26 -8 -6; l -8 6 8 6; l -8 26 8 26; l -8 6 8 26; l 8 6 -8 26", "C", 0), cport),
        (Def("separator", "Separator with boot", Vessel, 42.0, 38.0, "l -16 -9 16 -9; l -16 9 -4 9; l 4 9 16 9; e -16 0 5 9 90 270; e 16 0 5 9 -90 90; l -4 9 -4 16; l 4 9 4 16; e 0 16 4 2.5 0 180; d 6 -9 6 9", "V", 0),
            vec![p(-21.0, 0.0, 2, "inlet"), p(21.0, 0.0, 0, "liquid out"), p(8.0, -9.0, 3, "gas out"), p(-8.0, -9.0, 3, "top left"), p(0.0, 18.5, 1, "boot"), p(12.0, 9.0, 1, "bottom right")]),
        (Def("filter", "Filter vessel", Vessel, 16.0, 30.0, "l -8 -11 -8 11; l 8 -11 8 11; e 0 -11 8 4 180 360; e 0 11 8 4 0 180; d -4 -9 -4 9 4 9 4 -9", "F", 0),
            vec![p(0.0, -15.0, 3, "top"), p(0.0, 15.0, 1, "bottom"), p(-8.0, -6.0, 2, "inlet"), p(8.0, 6.0, 0, "outlet")]),
        (Def("ko_drum", "Knock-out drum", Vessel, 20.0, 38.0, "l -10 -14 -10 14; l 10 -14 10 14; e 0 -14 10 5 180 360; e 0 14 10 5 0 180; l -10 -10 10 -10; l -10 -7 10 -7; l -10 -10 -7 -7 -4 -10 -1 -7 2 -10 5 -7 8 -10 10 -8", "V", 0), vport),
        (Def("silo", "Silo", Vessel, 24.0, 40.0, "l -12 -16 -12 6 -2 20 2 20 12 6 12 -16; e 0 -16 12 4 180 360", "SI", 4),
            vec![p(0.0, -20.0, 3, "top"), p(0.0, 20.0, 1, "outlet"), p(-12.0, -6.0, 2, "left"), p(12.0, -6.0, 0, "right")]),
        // 0.11.19: more vessels and tanks (ISO 10628-2).
        (Def("tank_sphere", "Spherical tank", Vessel, 20.0, 26.0, "c 0 -3 10; l -7 4 -8 13; l 7 4 8 13; l -9.5 13 -6.5 13; l 6.5 13 9.5 13", "T", 0), vec![p(0.0, -13.0, 3, "top"), p(0.0, 7.0, 1, "bottom"), p(-10.0, -3.0, 2, "left"), p(10.0, -3.0, 0, "right")]),
        (Def("tank_float_ext", "Tank, external floating roof", Vessel, 36.0, 30.0, "l -18 -15 -18 15 18 15 18 -15; l -17 -7 17 -7; l -17 -7 -17 -9; l 17 -7 17 -9; l -10 -7 -14 -13", "T", 0), vec![p(0.0, -15.0, 3, "roof"), p(-18.0, 10.0, 2, "left lower"), p(18.0, 10.0, 0, "right lower"), p(-18.0, -4.0, 2, "left upper"), p(18.0, -4.0, 0, "right upper"), p(0.0, 15.0, 1, "bottom")]),
        (Def("tank_float_int", "Tank, internal floating roof", Vessel, 36.0, 30.0, "l -18 -10 -18 15 18 15 18 -10; l -18 -10 0 -15 18 -10; l -17 -3 17 -3; l -17 -3 -17 -5; l 17 -3 17 -5", "T", 0), vec![p(0.0, -15.0, 3, "roof"), p(-18.0, 10.0, 2, "left lower"), p(18.0, 10.0, 0, "right lower"), p(-18.0, -4.0, 2, "left upper"), p(18.0, -4.0, 0, "right upper"), p(0.0, 15.0, 1, "bottom")]),
        (Def("tank_dome", "Tank, dome roof", Vessel, 36.0, 30.0, "l -18 -10 -18 15 18 15 18 -10; a 0 19.9 34.9 238.95 301.05", "T", 4), vec![p(0.0, -15.0, 3, "roof"), p(-18.0, 10.0, 2, "left lower"), p(18.0, 10.0, 0, "right lower"), p(-18.0, -4.0, 2, "left upper"), p(18.0, -4.0, 0, "right upper"), p(0.0, 15.0, 1, "bottom")]),
        (Def("bullet", "Pressurised storage (bullet)", Vessel, 42.0, 26.0, "l -16 -9 16 -9; l -16 9 16 9; e -16 0 5 9 90 270; e 16 0 5 9 -90 90; l -12 9 -14 13 -6 13 -8 9; l 12 9 14 13 6 13 8 9", "V", 0), vec![p(-21.0, 0.0, 2, "left end"), p(21.0, 0.0, 0, "right end"), p(-8.0, -9.0, 3, "top left"), p(8.0, -9.0, 3, "top right"), p(0.0, 9.0, 1, "bottom")]),
        (Def("reactor", "Reactor, fixed bed", Vessel, 20.0, 38.0, "l -10 -14 -10 14; l 10 -14 10 14; e 0 -14 10 5 180 360; e 0 14 10 5 0 180; l -10 -7 10 -7; l -10 9 10 9; fc -5 -3 0.7; fc 0 -3 0.7; fc 5 -3 0.7; fc -2.5 1 0.7; fc 2.5 1 0.7; fc -5 5 0.7; fc 0 5 0.7; fc 5 5 0.7", "R", 0), vec![p(0.0, -19.0, 3, "top"), p(0.0, 19.0, 1, "bottom"), p(-10.0, -8.0, 2, "left upper"), p(-10.0, 8.0, 2, "left lower"), p(10.0, -8.0, 0, "right upper"), p(10.0, 8.0, 0, "right lower")]),
        (Def("cyclone", "Cyclone", Vessel, 16.0, 32.0, "l -8 -14 8 -14 8 0 1.5 12 -1.5 12 -8 0 -8 -14; l -3 -16 -3 -6 3 -6 3 -16; l 0 12 0 16", "CY", 0), vec![p(-8.0, -10.0, 2, "inlet"), p(0.0, -16.0, 3, "gas out"), p(0.0, 16.0, 1, "solids out")]),
        (Def("filter_horz", "Filter, horizontal (coalescer)", Vessel, 42.0, 18.0, "l -16 -9 16 -9; l -16 9 16 9; e -16 0 5 9 90 270; e 16 0 5 9 -90 90; l -10 -6 -10 6; d -10 -4 12 -4; d -10 0 12 0; d -10 4 12 4", "F", 4), vec![p(-21.0, 0.0, 2, "left end"), p(21.0, 0.0, 0, "right end"), p(-8.0, -9.0, 3, "top left"), p(8.0, -9.0, 3, "top right"), p(-8.0, 9.0, 1, "bottom left"), p(8.0, 9.0, 1, "bottom right")]),
        (Def("scraper", "Scraper trap (launcher or receiver)", Vessel, 30.0, 14.0, "l -14 -4 6 -4 9 -2 15 -2; l -14 4 6 4 9 2 15 2; l -14 -4 -14 4; l -15 -4.5 -15 4.5; l -6 -4 -6 -7; l -10 4 -10 7", "SR", 4), vec![p(15.0, 0.0, 0, "main line"), p(-6.0, -7.0, 3, "kicker"), p(-10.0, 7.0, 1, "drain")]),
        (Def("sump", "Sump or pit", Vessel, 30.0, 16.0, "l -12 -6 -12 8 12 8 12 -6; l -15 -6 -12 -6; l 12 -6 15 -6; d -12 2 12 2", "SU", 4), vec![p(-12.0, -2.0, 2, "inlet"), p(0.0, -8.0, 3, "top"), p(0.0, 8.0, 1, "bottom")]),
        (Def("flare", "Flare stack", Vessel, 10.0, 40.0, "l -2 20 -2 -11 2 -11 2 20; l -4 20 4 20; l 0 -12 -1.5 -15 0 -14 1 -17 1.8 -13 0 -12", "FS", 0), vec![p(-2.0, 14.0, 2, "inlet")]),
        (Def("stack", "Stack", Vessel, 8.0, 36.0, "l -3 18 -2 -18 2 -18 3 18 -3 18", "STK", 4), vec![p(-3.0, 12.0, 2, "inlet")]),
        (Def("tank_truck", "Tank truck", Vessel, 30.0, 18.0, "l -14 -6 6 -6; l -14 4 6 4; e -14 -1 2 5 90 270; e 6 -1 2 5 -90 90; r 9 -3 5 7; c -9 6.5 2; c 1 6.5 2; c 11 6.5 2; l 0 -6 0 -9", "", 4), vec![p(0.0, -9.0, 3, "connection")]),
        // ---------- rotating
        (Def("pump_cent", "Centrifugal pump", Rotating, 16.0, 16.0, "c 0 0 6; l 0 -6 8 -6; l -4.5 4 -6 8 6 8 4.5 4", "P", 0), pump),
        (Def("pump_pd", "Positive-displacement pump", Rotating, 14.0, 16.0, "c 0 0 6; c -2.2 0 1.8; c 2.2 0 1.8; l -4.5 4 -6 8 6 8 4.5 4", "P", 0), lr(6.0)),
        (Def("pump_vil", "Vertical in-line pump", Rotating, 16.0, 22.0, "c 0 0 5; l -8 0 -5 0; l 5 0 8 0; l 0 -5 0 -8; r -4 -16 8 8; t 0 -12 3 M", "P", 0), lr(8.0)),
        (Def("comp_cent", "Centrifugal compressor", Rotating, 16.0, 18.0, "p -8 -9 8 -5 8 5 -8 9", "K", 0), lr(8.0)),
        (Def("comp_recip", "Reciprocating compressor", Rotating, 18.0, 14.0, "r -8 -6 16 12; l -4 -6 -4 6; l 4 -6 4 6; r -2 -3 4 6; l 2 0 6 0", "K", 0), lr(8.0)),
        (Def("comp_screw", "Screw compressor", Rotating, 18.0, 14.0, "r -8 -6 16 12; c -3 0 3; c 3 0 3", "K", 0), lr(8.0)),
        (Def("fan", "Fan or blower", Rotating, 16.0, 16.0, "c 0 0 7; l -5 -5 5 5; l -5 5 5 -5; c 0 0 1.5", "B", 0), vec![p(-7.0, 0.0, 2, "inlet"), p(7.0, 0.0, 0, "outlet")]),
        (Def("turbine", "Steam turbine", Rotating, 16.0, 18.0, "p -8 -5 8 -9 8 9 -8 5", "ST", 0), vec![p(-8.0, 0.0, 2, "steam in"), p(8.0, 0.0, 0, "exhaust")]),
        (Def("motor", "Electric motor", Rotating, 12.0, 12.0, "c 0 0 6; t 0 0 5 M", "M", 0), vec![s(0.0, 6.0, 1, "power")]),
        // 0.11.24: a gearbox between a driver and its machine (two meshing wheels in a casing).
        (Def("gearbox", "Gearbox", Rotating, 16.0, 12.0, "r -6 -5 12 10; l -8 -1.5 -6 -1.5; l 6 1.5 8 1.5; c -1.6 -1.5 2.2; c 2 1.5 2.2", "GB", 0), vec![]),
        // 0.11.25: a machine's bearing housing or seal system drawn as a box beside it (block P&IDs).
        (Def("machine_aux", "Bearing or seal system", Rotating, 20.0, 12.0, "r -8 -5 16 10; l -10 0 -8 0; l 8 0 10 0; l -4 -5 -4 5; l 4 -5 4 5", "", 0), vec![]),
        (Def("agitator", "Agitator", Rotating, 14.0, 28.0, "c 0 -10 4; t 0 -10 4 M; l 0 -6 0 12; l -6 10 -2 14; l -2 10 -6 14; l 6 10 2 14; l 2 10 6 14", "AG", 0), vec![]),
        // 0.11.19: more pumps, compressors and drivers (ISO 10628-2).
        (Def("pump_gear", "Gear pump", Rotating, 14.0, 16.0, "c 0 0 6; c -1.6 0 2.3; c 1.6 0 2.3; l -4.5 4 -6 8 6 8 4.5 4", "P", 0), lr(6.0)),
        (Def("pump_screw", "Screw pump", Rotating, 14.0, 16.0, "c 0 0 6; l -4 0 -3 -1.5 -1 1.5 1 -1.5 3 1.5 4 0; l -4.5 4 -6 8 6 8 4.5 4", "P", 0), lr(6.0)),
        (Def("pump_recip", "Reciprocating pump", Rotating, 14.0, 16.0, "c 0 0 6; r -3.5 -1.5 4 3; l 0.5 0 4 0; l -4.5 4 -6 8 6 8 4.5 4", "P", 0), lr(6.0)),
        (Def("pump_diaph", "Diaphragm pump", Rotating, 14.0, 16.0, "c 0 0 6; a 0 4.5 5.5 215 325; l -4.5 4 -6 8 6 8 4.5 4", "P", 0), lr(6.0)),
        (Def("pump_hand", "Hand pump", Rotating, 14.0, 22.0, "c 0 0 6; l 0 -6 0 -9; l -4 -8.5 4 -10.5; l -4.5 4 -6 8 6 8 4.5 4", "P", 4), lr(6.0)),
        (Def("pump_sump", "Vertical sump pump", Rotating, 12.0, 34.0, "r -3 -17 6 6; t 0 -14 3 M; l -1.5 -11 -1.5 12; l 1.5 -11 1.5 12; c 0 14 2.5; l 1.5 -6 6 -6", "P", 0), vec![p(0.0, 16.5, 1, "suction"), p(6.0, -6.0, 0, "discharge")]),
        (Def("comp_axial", "Axial compressor", Rotating, 16.0, 18.0, "p -8 -9 8 -5 8 5 -8 9; l -4 -7.5 -4 7.5; l 0 -6.5 0 6.5; l 4 -5.5 4 5.5", "K", 4), lr(8.0)),
        (Def("comp_lring", "Liquid-ring compressor or vacuum pump", Rotating, 16.0, 16.0, "c 0 0 7; c 1.5 0 3.8; d -5.5 0 -2.3 0", "K", 4), lr(7.0)),
        (Def("roots", "Rotary lobe blower", Rotating, 16.0, 16.0, "c 0 0 7; e -2.2 0 1.7 3.6 0 360; e 2.2 0 1.7 3.6 0 360", "B", 4), vec![p(-7.0, 0.0, 2, "inlet"), p(7.0, 0.0, 0, "outlet")]),
        (Def("ejector", "Ejector (jet pump)", Rotating, 18.0, 12.0, "l -9 -1 -4 -1 -4 -3 0 -3 3 -1 9 -2; l -9 1 -4 1 -4 3 -1 3 -1 6; l 1 6 1 3 3 1 9 2; p -4 -0.8 -1 0 -4 0.8", "J", 0), vec![p(-9.0, 0.0, 2, "motive"), p(0.0, 6.0, 1, "suction"), p(9.0, 0.0, 0, "discharge")]),
        (Def("gas_turbine", "Gas turbine", Rotating, 16.0, 18.0, "p -8 -5 8 -9 8 9 -8 5; t 0 0 3 GT", "GT", 0), vec![p(-8.0, 0.0, 2, "air in"), p(8.0, 0.0, 0, "exhaust"), p(0.0, 7.0, 1, "fuel")]),
        (Def("expander", "Turbo-expander", Rotating, 16.0, 18.0, "p -8 -5 8 -9 8 9 -8 5; t 0 0 3 EX", "EX", 4), vec![p(-8.0, 0.0, 2, "inlet"), p(8.0, 0.0, 0, "outlet")]),
        (Def("engine_diesel", "Diesel engine", Rotating, 16.0, 12.0, "r -8 -6 16 12; t 0 0 3.5 DE", "EN", 4), vec![p(-8.0, 0.0, 2, "fuel"), p(0.0, -6.0, 3, "exhaust")]),
        (Def("engine_gas", "Gas engine", Rotating, 16.0, 12.0, "r -8 -6 16 12; t 0 0 3.5 GE", "EN", 4), vec![p(-8.0, 0.0, 2, "fuel"), p(0.0, -6.0, 3, "exhaust")]),
        // ---------- heat transfer
        (Def("hx_fixed", "Shell-and-tube exchanger, fixed tubesheet", Heat, 40.0, 12.0, "r -16 -6 32 12; l -16 -6 -16 6; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l 16 -6 20 -6 20 6 16 6; l -16 -2 16 -2; l -16 2 16 2", "E", 0), hx.clone()),
        (Def("hx_u", "Shell-and-tube exchanger, U-tube", Heat, 40.0, 12.0, "l -16 -6 12 -6; l -16 6 12 6; e 12 0 4 6 -90 90; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l -16 -2 10 -2; l -16 2 10 2; a 10 0 2 -90 90", "E", 0),
            vec![p(-6.0, -6.0, 3, "shell in"), p(6.0, 6.0, 1, "shell out"), p(-20.0, -3.0, 2, "tube in"), p(-20.0, 3.0, 2, "tube out")]),
        (Def("hx_kettle", "Kettle reboiler", Heat, 44.0, 22.0, "l -20 -4 -14 -4 -8 -11 18 -11; l -20 4 -14 4 -8 11 18 11; e 18 0 4 11 -90 90; l -20 -4 -20 4; l -14 -2 14 -2; l -14 2 14 2; a 14 0 2 -90 90", "E", 0),
            vec![p(-20.0, -2.0, 2, "tube in"), p(-20.0, 2.0, 2, "tube out"), p(0.0, 11.0, 1, "shell in"), p(4.0, -11.0, 3, "vapour out"), p(16.0, 11.0, 1, "liquid out")]),
        (Def("hx_plate", "Plate exchanger", Heat, 16.0, 24.0, "r -8 -12 16 24; l -8 -6 8 -12; l -8 0 8 -6; l -8 6 8 0; l -8 12 8 6", "E", 0),
            vec![p(-8.0, -8.0, 2, "hot in"), p(8.0, 8.0, 0, "hot out"), p(8.0, -8.0, 0, "cold out"), p(-8.0, 8.0, 2, "cold in")]),
        (Def("air_cooler", "Air cooler", Heat, 40.0, 22.0, "r -18 -8 36 6; l -18 -5 18 -5; c 0 7 5; l -5 7 5 7; l 0 2 0 12; l -8 -2 -5 2; l 8 -2 5 2", "E", 0), vec![p(-20.0, -5.0, 2, "inlet"), p(20.0, -5.0, 0, "outlet")]),
        (Def("fired_heater", "Fired heater", Heat, 30.0, 36.0, "l -14 18 -14 -6 -6 -14 6 -14 14 -6 14 18 -14 18; l -6 -14 -6 -18 6 -18 6 -14; l -10 8 -10 -4 -6 -4 -6 8 -2 8 -2 -4 2 -4 2 8 6 8 6 -4 10 -4 10 8; l -6 16 -4 12 -2 16; l 2 16 4 12 6 16", "H", 0),
            vec![p(-14.0, -2.0, 2, "inlet"), p(14.0, -2.0, 0, "outlet"), p(0.0, 18.0, 1, "fuel")]),
        (Def("elec_heater", "Electric heater", Heat, 24.0, 12.0, "r -10 -6 20 12; l -8 0 -6 -3 -3 3 0 -3 3 3 6 -3 8 0", "EH", 0), vec![p(-12.0, 0.0, 2, "inlet"), p(12.0, 0.0, 0, "outlet"), s(0.0, -6.0, 3, "power")]),
        (Def("cooling_tower", "Cooling tower", Heat, 30.0, 32.0, "l -14 16 -9 -12 9 -12 14 16 -14 16; c 0 -14 4; l -4 -14 4 -14; d -10 4 10 4", "CT", 4),
            vec![p(-12.0, 4.0, 2, "water in"), p(14.0, 12.0, 0, "water out")]),
        (Def("jacketed", "Jacketed vessel", Heat, 26.0, 40.0, "l -10 -14 -10 14; l 10 -14 10 14; e 0 -14 10 5 180 360; e 0 14 10 5 0 180; d -13 -10 -13 15 -6 19 6 19 13 15 13 -10", "R", 0),
            vec![p(0.0, -19.0, 3, "top"), p(0.0, 19.0, 1, "bottom"), p(-13.0, -4.0, 2, "jacket in"), p(13.0, 10.0, 0, "jacket out"), p(-10.0, -10.0, 2, "left upper"), p(10.0, -10.0, 0, "right upper")]),
        // 0.11.19: shell-and-tube exchangers as their shell and rear head are drawn (TEMA), and more.
        (Def("hx_float", "Shell-and-tube exchanger, floating head", Heat, 40.0, 12.0, "r -16 -6 32 12; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l -16 -2 12 -2; l -16 2 12 2; p 12 -3.5 14 -3.5 14 3.5 12 3.5", "E", 0), vec![p(-6.0, -6.0, 3, "shell in"), p(6.0, 6.0, 1, "shell out"), p(-20.0, -3.0, 2, "tube in"), p(-20.0, 3.0, 2, "tube out")]),
        (Def("hx_fshell", "Shell-and-tube exchanger, two-pass shell (F)", Heat, 40.0, 12.0, "r -16 -6 32 12; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l 16 -6 20 -6 20 6 16 6; l -16 -3.5 16 -3.5; l -16 3.5 16 3.5; d -16 0 11 0", "E", 4), vec![p(-10.0, -6.0, 3, "shell in"), p(-10.0, 6.0, 1, "shell out"), p(-20.0, -3.0, 2, "tube in"), p(20.0, 3.0, 0, "tube out")]),
        (Def("hx_split", "Shell-and-tube exchanger, split flow (G)", Heat, 40.0, 12.0, "r -16 -6 32 12; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l 16 -6 20 -6 20 6 16 6; l -16 -3.5 16 -3.5; l -16 3.5 16 3.5; d -8 0 8 0", "E", 4), vec![p(0.0, -6.0, 3, "shell in"), p(0.0, 6.0, 1, "shell out"), p(-20.0, -3.0, 2, "tube in"), p(20.0, 3.0, 0, "tube out")]),
        (Def("hx_dsplit", "Shell-and-tube exchanger, double split flow (H)", Heat, 40.0, 12.0, "r -16 -6 32 12; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l 16 -6 20 -6 20 6 16 6; l -16 -3.5 16 -3.5; l -16 3.5 16 3.5; d -14 0 -2 0; d 2 0 14 0", "E", 4), vec![p(-8.0, -6.0, 3, "shell in A"), p(8.0, -6.0, 3, "shell in B"), p(-8.0, 6.0, 1, "shell out A"), p(8.0, 6.0, 1, "shell out B"), p(-20.0, -3.0, 2, "tube in"), p(20.0, 3.0, 0, "tube out")]),
        (Def("hx_divided", "Shell-and-tube exchanger, divided flow (J)", Heat, 40.0, 12.0, "r -16 -6 32 12; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l 16 -6 20 -6 20 6 16 6; l -16 -3.5 16 -3.5; l -16 3.5 16 3.5", "E", 4), vec![p(0.0, -6.0, 3, "shell in"), p(-12.0, 6.0, 1, "shell out A"), p(12.0, 6.0, 1, "shell out B"), p(-20.0, -3.0, 2, "tube in"), p(20.0, 3.0, 0, "tube out")]),
        (Def("hx_cross", "Shell-and-tube exchanger, cross flow (X)", Heat, 40.0, 12.0, "r -16 -6 32 12; l -20 -6 -16 -6 -16 6 -20 6 -20 -6; l 16 -6 20 -6 20 6 16 6; l -16 -3.5 16 -3.5; l -16 3.5 16 3.5; d -8 -6 -8 6; d 8 -6 8 6", "E", 4), vec![p(0.0, -6.0, 3, "shell in"), p(0.0, 6.0, 1, "shell out"), p(-20.0, -3.0, 2, "tube in"), p(20.0, 3.0, 0, "tube out")]),
        (Def("hx_double_pipe", "Double-pipe exchanger (hairpin)", Heat, 40.0, 20.0, "l -14 -8 10 -8; l -14 8 10 8; a 10 0 8 270 450; l -14 -8 -14 8; l -20 -5 10 -5; l -20 5 10 5; a 10 0 5 270 450", "E", 0), vec![p(-20.0, -5.0, 2, "tube in"), p(-20.0, 5.0, 2, "tube out"), p(-11.0, -8.0, 3, "shell in"), p(-11.0, 8.0, 1, "shell out")]),
        (Def("hx_spiral", "Spiral exchanger", Heat, 18.0, 18.0, "c 0 0 9; a 0 0 6 180 360; a 0.6 0 5.4 0 180; a 1.2 0 4.2 180 360; a 0.6 0 3.6 0 180; a 1.2 0 2.4 180 360", "E", 4), vec![p(-9.0, 0.0, 2, "hot in"), p(0.0, 9.0, 1, "hot out"), p(9.0, 0.0, 0, "cold in"), p(0.0, -9.0, 3, "cold out")]),
        (Def("hx_coil", "Heating coil", Heat, 20.0, 6.0, "l -10 -2 -8 -2 -6 2 -4 -2 -2 2 0 -2 2 2 4 -2 6 2 8 -2 10 -2", "E", 4), vec![p(-10.0, -2.0, 2, "in"), p(10.0, -2.0, 0, "out")]),
        (Def("boiler", "Waste heat boiler", Heat, 28.0, 24.0, "r -14 -4 28 12; l -14 2 -10 2 -8 0 -6 4 -4 0 -2 4 0 0 2 4 4 0 6 4 8 0 10 2 14 2; l -8 -12 8 -12; l -8 -6 8 -6; e -8 -9 2 3 90 270; e 8 -9 2 3 -90 90; l -4 -6 -4 -4; l 4 -6 4 -4", "BLR", 4), vec![p(-14.0, 2.0, 2, "gas in"), p(14.0, 2.0, 0, "gas out"), p(-10.0, -9.0, 2, "water in"), p(0.0, -12.0, 3, "steam out")]),
        (Def("sample_cooler", "Sample cooler", Heat, 10.0, 12.0, "r -5 -6 10 12; l -5 -4 2 -4 -2 -2 2 0 -2 2 2 4 -5 4", "E", 4), vec![p(-5.0, -4.0, 2, "sample in"), p(-5.0, 4.0, 2, "sample out"), p(5.0, 4.0, 0, "water in"), p(5.0, -4.0, 0, "water out")]),
        (Def("vaporiser", "Ambient air vaporiser", Heat, 16.0, 20.0, "r -8 -10 16 20; l -4 -10 -4 10; l 0 -10 0 10; l 4 -10 4 10; l -6 -6 -2 -6; l -6 -2 -2 -2; l -6 2 -2 2; l -6 6 -2 6; l 2 -6 6 -6; l 2 -2 6 -2; l 2 2 6 2; l 2 6 6 6", "E", 4), vec![p(0.0, 10.0, 1, "inlet"), p(0.0, -10.0, 3, "outlet")]),
        (Def("desuperheater", "Desuperheater", Heat, 12.0, 12.0, "l -6 0 -4 0; l 4 0 6 0; r -4 -2.5 8 5; l 0 -2.5 0 -6; l -1.5 -1 0 0.5 1.5 -1", "DS", 4), vec![p(-6.0, 0.0, 2, "in"), p(6.0, 0.0, 0, "out"), p(0.0, -6.0, 3, "water")]),
        // ---------- manual valves
        (Def("gate", "Gate valve", Valve, 8.0, 5.0, BOWTIE, "HV", 1), io(4.0)),
        (Def("globe", "Globe valve", Valve, 8.0, 5.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; fc 0 0 1.3", "HV", 1), io(4.0)),
        (Def("ball", "Ball valve", Valve, 8.0, 5.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; c 0 0 1.7", "HV", 1), io(4.0)),
        (Def("butterfly", "Butterfly valve", Valve, 8.0, 6.0, "l -4 0 -2 0; l 2 0 4 0; l -2 -3 -2 3; l 2 -3 2 3; l -1.5 2.5 1.5 -2.5; fc 0 0 0.8", "HV", 1), io(4.0)),
        (Def("plug", "Plug valve", Valve, 8.0, 5.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; f -0.9 -1.6 0.9 -1.6 0.9 1.6 -0.9 1.6", "HV", 1), io(4.0)),
        (Def("needle", "Needle valve", Valve, 8.0, 7.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -3.5; f -1.2 -3.5 1.2 -3.5 0 -1.5", "HV", 1), io(4.0)),
        (Def("diaphragm", "Diaphragm valve", Valve, 8.0, 7.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; a 0 -1.2 2.4 180 360", "HV", 1), io(4.0)),
        (Def("check", "Check valve", Valve, 8.0, 5.0, "p -4 -2.5 -4 2.5 3 0; l 3 -2.5 3 2.5; l 3 0 4 0", "HV", 1), io(4.0)),
        (Def("nonslam", "Non-slam check valve", Valve, 8.0, 6.0, "f -4 -2.5 -4 2.5 3 0; l 3 -2.5 3 2.5; l 3 0 4 0; l -1 -2 -1 -3.5 1 -3.5", "HV", 1), io(4.0)),
        (Def("threeway", "Three-way valve", Valve, 8.0, 8.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; p -2.5 4 0 0 2.5 4", "HV", 0), vec![p(-4.0, 0.0, 2, "a"), p(4.0, 0.0, 0, "b"), p(0.0, 4.0, 1, "c")]),
        // 0.11.17: more valve bodies (ISO 10628-2), each also with every actuator (below).
        (Def("angle", "Angle valve", Valve, 8.0, 8.0, "p -4 -2.5 0 0 -4 2.5; p -2.5 4 0 0 2.5 4", "HV", 1), vec![p(-4.0, 0.0, 2, "in"), p(0.0, 4.0, 1, "out")]),
        (Def("fourway", "Four-way valve", Valve, 8.0, 8.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; p -2.5 4 0 0 2.5 4; p -2.5 -4 0 0 2.5 -4", "HV", 4), vec![p(-4.0, 0.0, 2, "a"), p(4.0, 0.0, 0, "b"), p(0.0, 4.0, 1, "c"), p(0.0, -4.0, 3, "d")]),
        (Def("knife_gate", "Knife gate valve", Valve, 8.0, 8.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 -2.5 0 3.5; l -1 3.5 1 3.5", "HV", 1), io(4.0)),
        (Def("pinch", "Pinch valve", Valve, 8.0, 8.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; a 0 -3.6 1.4 0 180; a 0 3.6 1.4 180 360", "HV", 5), io(4.0)),
        (Def("slide", "Slide valve", Valve, 8.0, 5.0, "p -4 -2.5 -0.6 -0.5 -0.6 0.5 -4 2.5; p 4 -2.5 0.6 -0.5 0.6 0.5 4 2.5; l -0.6 -2.5 -0.6 2.5; l 0.6 -2.5 0.6 2.5", "HV", 5), io(4.0)),
        (Def("dbb", "Double block and bleed valve", Valve, 18.0, 16.0, "p -9 -2.5 -5 0 -9 2.5; p -1 -2.5 -5 0 -1 2.5; p 1 -2.5 5 0 1 2.5; p 9 -2.5 5 0 9 2.5; l -1 0 1 0; l 0 0 0 -3; p -1.5 -3 0 -5 1.5 -3; p -1.5 -7 0 -5 1.5 -7; l 0 -7 0 -8", "HV", 1), io(9.0)),
        (Def("stop_check", "Stop-check valve", Valve, 8.0, 10.0, "p -4 -2.5 -4 2.5 3 0; l 3 -2.5 3 2.5; l 3 0 4 0; l 0 -1.1 0 -4.5; l -2 -4.5 2 -4.5", "HV", 1), io(4.0)),
        (Def("excess_flow", "Excess flow valve", Valve, 8.0, 10.0, "p -4 -2.5 -4 2.5 3 0; l 3 -2.5 3 2.5; l 3 0 4 0; t 0 -4.2 2 EF", "HV", 5), io(4.0)),
        (Def("float_valve", "Float valve", Valve, 10.0, 12.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -4 3 -4; c 4.6 -4 1.6", "HV", 5), io(4.0)),
        // ---------- control and relief
        (Def("cv_pneu", "Control valve, pneumatic", Control, 8.0, 16.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -5; l -3 -5 3 -5; a 0 -5 3 180 360", "CV", 1), cvp(-8.0)),
        (Def("cv_motor", "Control valve, motor", Control, 8.0, 19.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -4.5; c 0 -7 2.5; t 0 -7 2.6 M", "CV", 1), cvp(-9.5)),
        (Def("cv_solenoid", "Control valve, solenoid", Control, 8.0, 18.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -5; r -2.5 -9 5 4; t 0 -7 2.6 S", "XV", 1), cvp(-9.0)),
        (Def("psv", "Pressure safety valve", Control, 10.0, 14.0, "p -2.5 5 2.5 5 0 0; p 5 -2.5 5 2.5 0 0; l 0 0 0 -1.5 -1.8 -2.3 1.8 -3.6 -1.8 -4.9 1.8 -6.2 0 -7; l -2 -7 2 -7", "PSV", 0), vec![p(0.0, 5.0, 1, "inlet"), p(5.0, 0.0, 0, "outlet")]),
        (Def("regulator", "Pressure regulator", Control, 8.0, 14.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -4; l -3 -4 3 -4; a 0 -4 3 180 360; l 3 -4 6 -4 6 -1", "PCV", 1), io(4.0)),
        (Def("rupture", "Rupture disc", Control, 8.0, 8.0, "l 0 4 0 1; l -3 1 3 1; l -3 -1 3 -1; a 0 1.5 2.6 205 335; l 0 -1 0 -4", "PSE", 0), vec![p(0.0, 4.0, 1, "inlet"), p(0.0, -4.0, 3, "outlet")]),
        (Def("arv", "Automatic recirculation valve", Control, 8.0, 10.0, "r -4 -3 8 6; t 0 0 2 ARV; l 0 3 0 5", "ARV", 4), vec![p(-4.0, 0.0, 2, "inlet"), p(4.0, 0.0, 0, "outlet"), p(0.0, 5.0, 1, "bypass")]),
        (Def("deluge", "Deluge valve", Control, 8.0, 18.0, "p -4 -2.5 0 0 -4 2.5; p 4 -2.5 0 0 4 2.5; l 0 0 0 -4.5; r -2.5 -9 5 4.5; t 0 -6.75 2.6 D", "DV", 5), cvp(-9.0)),
        (Def("breather", "Breather valve", Control, 10.0, 10.0, "r -4 -4 8 6; l 0 2 0 4; l -2 -1 -2 -3; l -3 -2 -2 -3 -1 -2; l 2 -3 2 -1; l 1 -2 2 -1 3 -2", "PVSV", 6), vec![p(0.0, 4.0, 1, "inlet")]),
        // ---------- fittings and specials
        (Def("reducer_con", "Concentric reducer", Fitting, 6.0, 6.0, "p -3 -3 3 -1.5 3 1.5 -3 3", "", 1), io(3.0)),
        (Def("reducer_ecc", "Eccentric reducer", Fitting, 6.0, 6.0, "p -3 -3 3 -3 3 0 -3 3", "", 1), io(3.0)),
        (Def("blind", "Blind flange", Fitting, 3.0, 7.0, "l -1.5 0 -0.6 0; f -0.6 -3.5 0.6 -3.5 0.6 3.5 -0.6 3.5", "", 2), vec![p(-1.5, 0.0, 2, "in")]),
        (Def("spectacle", "Spectacle blind, closed", Fitting, 4.0, 14.0, "l -2 0 -0.5 0; l 0.5 0 2 0; f -0.5 -3 0.5 -3 0.5 3 -0.5 3; l 0 -3 0 -4; c 0 -5.5 1.5", "", 1), io(2.0)),
        (Def("spacer", "Ring spacer", Fitting, 4.0, 7.0, "l -2 0 -0.6 0; l 0.6 0 2 0; p -0.6 -3.5 0.6 -3.5 0.6 3.5 -0.6 3.5; l 0 -3.5 0 -1; l 0 1 0 3.5", "", 5), io(2.0)),
        (Def("strainer_y", "Strainer, Y-type", Fitting, 8.0, 7.0, "l -4 0 4 0; l -2 0 1 4; l 0 0 3 4; l 1 4 3 4; d -1 1 1.5 3.5", "S", 1), io(4.0)),
        (Def("strainer_basket", "Strainer, basket", Fitting, 8.0, 8.0, "l -4 0 -3 0; l 3 0 4 0; r -3 -3 6 7; d -2 -2 -2 3 2 3 2 -2", "S", 1), io(4.0)),
        (Def("steam_trap", "Steam trap", Fitting, 6.0, 6.0, "c 0 0 2.6; t 0 0 2.8 T", "TR", 1), io(3.0)),
        (Def("sight_glass", "Sight glass", Fitting, 6.0, 6.0, "c 0 0 2.6; l -1.6 -0.8 1.6 -0.8; l -1.6 0.8 1.6 0.8", "SG", 1), io(3.0)),
        (Def("flame_arrester", "Flame arrester", Fitting, 8.0, 6.0, "l -4 0 -3 0; l 3 0 4 0; r -3 -2.5 6 5; l -3 -2.5 3 2.5; l -3 2.5 3 -2.5", "FA", 1), io(4.0)),
        (Def("flex_hose", "Flexible hose", Fitting, 8.0, 4.0, "l -4 0 -3 -1.5 -2 1.5 -1 -1.5 0 1.5 1 -1.5 2 1.5 3 -1.5 4 0", "", 1), io(4.0)),
        (Def("ro", "Restriction orifice", Fitting, 6.0, 13.0, "l -3 0 -0.5 0; l 0.5 0 3 0; l -0.5 -3.5 -0.5 -0.8; l 0.5 -3.5 0.5 -0.8; l -0.5 0.8 -0.5 3.5; l 0.5 0.8 0.5 3.5; t 0 5.5 2 RO", "RO", 1), io(3.0)),
        (Def("exp_joint", "Expansion joint", Fitting, 8.0, 6.0, "l -4 0 -3 0; l 3 0 4 0; l -3 -3 -2 -2 -1 -3 0 -2 1 -3 2 -2 3 -3; l -3 3 -2 2 -1 3 0 2 1 3 2 2 3 3; l -3 -3 -3 3; l 3 -3 3 3", "EJ", 1), io(4.0)),
        (Def("drain", "Drain", Fitting, 5.0, 9.0, "l 0 -4 0 -2.5; p -1.8 -2.5 0 0.5 1.8 -2.5; p -1.8 3.5 0 0.5 1.8 3.5; l 0 3.5 0 4.5; l -1.6 4.5 1.6 4.5", "", 2), vec![p(0.0, -4.0, 3, "in")]),
        (Def("vent", "Vent", Fitting, 6.0, 8.0, "l 0 4 0 -1; a 1.6 -1 1.6 180 360; l 3.2 -1 3.2 1", "", 2), vec![p(0.0, 4.0, 1, "in")]),
        // 0.11.17: piping items (ISO 10628-2).
        (Def("flange", "Flange pair", Fitting, 4.0, 6.0, "l -2 0 -0.5 0; l 0.5 0 2 0; l -0.5 -2.5 -0.5 2.5; l 0.5 -2.5 0.5 2.5", "", 5), io(2.0)),
        (Def("flange_ins", "Insulating flange", Fitting, 4.0, 10.0, "l -2 0 -0.5 0; l 0.5 0 2 0; l -0.5 -2.5 -0.5 2.5; l 0.5 -2.5 0.5 2.5; f -0.5 -2.5 0.5 -2.5 0.5 2.5 -0.5 2.5; t 0 -4.2 1.8 IF", "", 1), io(2.0)),
        (Def("spectacle_open", "Spectacle blind, open", Fitting, 4.0, 14.0, "l -2 0 -0.5 0; l 0.5 0 2 0; p -0.5 -3 0.5 -3 0.5 3 -0.5 3; l 0 -3 0 -4; fc 0 -5.5 1.5", "", 1), io(2.0)),
        (Def("union", "Union", Fitting, 6.0, 5.0, "l -3 0 -0.8 0; l 0.8 0 3 0; l -0.8 -2 -0.8 2; l 0.8 -2 0.8 2; l -0.8 0 0.8 0", "", 5), io(3.0)),
        (Def("spool", "Removable spool", Fitting, 8.0, 9.0, "l -4 0 4 0; l -3 -2 -3 2; l 3 -2 3 2; t 0 -3.6 1.8 RS", "", 1), io(4.0)),
        (Def("quick_coupling", "Quick coupling", Fitting, 6.0, 4.0, "l -3 0 -1.2 0; p -1.2 -1.5 0 -1.5 1.2 0 0 1.5 -1.2 1.5; l 1.2 0 3 0", "", 5), io(3.0)),
        (Def("barred_tee", "Barred tee", Fitting, 8.0, 8.0, "l -4 0 4 0; l 0 0 0 4; l -1.6 1.2 1.6 1.2; l -1.6 2.2 1.6 2.2", "", 4), vec![p(-4.0, 0.0, 2, "run in"), p(4.0, 0.0, 0, "run out"), p(0.0, 4.0, 1, "branch")]),
        (Def("cap", "Pipe cap", Fitting, 5.0, 5.0, "l -2.5 0 0 0; a 0 0 2 270 450", "", 2), vec![p(-2.5, 0.0, 2, "in")]),
        (Def("cap_thread", "Threaded cap", Fitting, 5.0, 5.0, "l -2.5 0 -0.5 0; p -0.5 -2 2 -2 2 2 -0.5 2; l -0.5 -0.7 2 -0.7; l -0.5 0.7 2 0.7", "", 2), vec![p(-2.5, 0.0, 2, "in")]),
        (Def("pipe_plug", "Pipe plug", Fitting, 5.0, 4.0, "l -2.5 0 -0.5 0; f -0.5 -1.5 1.5 -1.5 2.5 0 1.5 1.5 -0.5 1.5", "", 2), vec![p(-2.5, 0.0, 2, "in")]),
        (Def("hose_conn", "Hose connection", Fitting, 6.0, 5.0, "l -3 0 0 0; l 0 -2 0 2; l 0 -1.2 2.5 -1.2; l 0 1.2 2.5 1.2; l 2.5 -2 2.5 2", "HC", 2), vec![p(-3.0, 0.0, 2, "in")]),
        (Def("tundish", "Tundish", Fitting, 6.0, 8.0, "l -3 -3 -1 1 1 1 3 -3; l 0 1 0 4", "", 2), vec![p(0.0, 4.0, 1, "out")]),
        (Def("quill", "Injection quill", Fitting, 6.0, 9.0, "l 0 -4.5 0 1.5; f -1.2 1.5 1.2 1.5 0 3.5; l -2.5 -1.5 2.5 -1.5; t 2.8 -3.4 1.6 IQ", "", 2), vec![p(0.0, -4.5, 3, "inlet")]),
        (Def("corr_coupon", "Corrosion coupon", Fitting, 6.0, 9.0, "r -2.2 -4.5 4.4 4; t 0 -2.5 1.6 CC; l 0 -0.5 0 4.5", "CC", 2), vec![p(0.0, 4.5, 1, "process")]),
        (Def("corr_probe", "Corrosion probe", Fitting, 6.0, 9.0, "r -2.2 -4.5 4.4 4; t 0 -2.5 1.6 CP; l 0 -0.5 0 3; l -0.8 3 0 4.5 0.8 3", "CP", 2), vec![p(0.0, 4.5, 1, "process")]),
        (Def("strainer_t", "Strainer, T-type", Fitting, 8.0, 9.0, "l -4 0 4 0; l -2 0 -2 4.5 2 4.5 2 0; d -1 0.8 -1 3.6 1 3.6 1 0.8", "S", 1), io(4.0)),
        (Def("strainer_cone", "Strainer, temporary conical", Fitting, 8.0, 6.0, "l -4 0 -2 0; l 2 0 4 0; l -2 -2.5 -2 2.5; d -2 -2.2 2 0 -2 2.2", "S", 1), io(4.0)),
        (Def("strainer_duplex", "Strainer, duplex", Fitting, 12.0, 8.0, "l -6 0 -5 0; l 5 0 6 0; r -5 -3 4 6.5; r 1 -3 4 6.5; d -4 -2 -4 2.5 -2 2.5 -2 -2; d 2 -2 2 2.5 4 2.5 4 -2; l -1 0 1 0", "S", 5), io(6.0)),
        (Def("silencer", "Silencer", Fitting, 10.0, 6.0, "l -5 0 -3 0; l 3 0 5 0; r -3 -2.5 6 5; l -1 -2.5 -1 2.5; l 1 -2.5 1 2.5", "SL", 5), io(5.0)),
        (Def("static_mixer", "Static mixer", Fitting, 12.0, 6.0, "l -6 0 -4 0; l 4 0 6 0; r -4 -2.5 8 5; l -4 -2.5 -2 2.5 0 -2.5 2 2.5 4 -2.5", "MX", 1), io(6.0)),
        (Def("loading_arm", "Loading arm", Fitting, 24.0, 18.0, "l -4 8 0 8; l -2 8 -2 -2 6 -8 10 -2 10 2; c -2 -2 1; c 6 -8 1", "LA", 4), vec![p(-2.0, 8.0, 1, "inlet"), p(10.0, 2.0, 1, "outlet")]),
        (Def("sample", "Sample point", Fitting, 6.0, 10.0, "l 0 -4.5 0 -3; p -1.6 -3 0 -0.5 1.6 -3; p -1.6 2 0 -0.5 1.6 2; c 0 3.5 1.4", "SC", 2), vec![p(0.0, -4.5, 3, "in")]),
        // ---------- instruments (ISA-5.1 bubbles; the tag is written inside)
        (Def("inst_field", "Instrument, field-mounted", Instrument, 11.0, 11.0, "c 0 0 5.5", "", 0), bubble_ports(5.5)),
        (Def("inst_panel", "Instrument, control-room panel", Instrument, 11.0, 11.0, "c 0 0 5.5; l -5.5 0 5.5 0", "", 0), bubble_ports(5.5)),
        // A local panel (an auxiliary place an operator can reach): two lines (ISA-5.1).
        (Def("inst_aux", "Instrument, local panel", Instrument, 11.0, 11.0, "c 0 0 5.5; l -5.48 -0.5 5.48 -0.5; l -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("inst_dcs", "Shared display (DCS)", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; c 0 0 5.5; l -5.5 0 5.5 0", "", 0), bubble_ports(5.5)),
        (Def("inst_plc", "Programmable logic (PLC)", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; p 0 -5.5 5.5 0 0 5.5 -5.5 0; l -5.5 0 5.5 0", "", 0), bubble_ports(5.5)),
        // 0.11.18: the four kinds (discrete, shared display, computer function, PLC) in
        // each of the four places (field; main panel, one line; local panel, two lines; behind a
        // local panel, out of an operator's reach, two dashed lines), as ISA-5.1 draws them.
        (Def("inst_auxin", "Instrument, behind a local panel", Instrument, 11.0, 11.0, "c 0 0 5.5; d -5.48 -0.5 5.48 -0.5; d -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("dcs_field", "Shared display, field-mounted", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; c 0 0 5.5", "", 4), bubble_ports(5.5)),
        (Def("dcs_aux", "Shared display, local panel", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; c 0 0 5.5; l -5.48 -0.5 5.48 -0.5; l -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("dcs_auxin", "Shared display, behind a local panel", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; c 0 0 5.5; d -5.48 -0.5 5.48 -0.5; d -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("comp_field", "Computer function, field-mounted", Instrument, 11.0, 11.0, "p -5.5 0 -2.75 -4.76 2.75 -4.76 5.5 0 2.75 4.76 -2.75 4.76", "", 4), bubble_ports(5.5)),
        (Def("comp_panel", "Computer function, control room", Instrument, 11.0, 11.0, "p -5.5 0 -2.75 -4.76 2.75 -4.76 5.5 0 2.75 4.76 -2.75 4.76; l -5.5 0 5.5 0", "", 0), bubble_ports(5.5)),
        (Def("comp_aux", "Computer function, local panel", Instrument, 11.0, 11.0, "p -5.5 0 -2.75 -4.76 2.75 -4.76 5.5 0 2.75 4.76 -2.75 4.76; l -5.48 -0.5 5.48 -0.5; l -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("comp_auxin", "Computer function, behind a local panel", Instrument, 11.0, 11.0, "p -5.5 0 -2.75 -4.76 2.75 -4.76 5.5 0 2.75 4.76 -2.75 4.76; d -5.48 -0.5 5.48 -0.5; d -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("plc_field", "Programmable logic, field-mounted", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; p 0 -5.5 5.5 0 0 5.5 -5.5 0", "", 4), bubble_ports(5.5)),
        (Def("plc_aux", "Programmable logic, local panel", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; p 0 -5.5 5.5 0 0 5.5 -5.5 0; l -5.48 -0.5 5.48 -0.5; l -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("plc_auxin", "Programmable logic, behind a local panel", Instrument, 11.0, 11.0, "r -5.5 -5.5 11 11; p 0 -5.5 5.5 0 0 5.5 -5.5 0; d -5.48 -0.5 5.48 -0.5; d -5.48 0.5 5.48 0.5", "", 4), bubble_ports(5.5)),
        (Def("inst_interlock", "Interlock logic", Instrument, 12.0, 12.0, "p 0 -6 6 0 0 6 -6 0", "", 0), bubble_ports(6.0)),
        // Function blocks (ISA-5.1 computing functions): a square with what it does; the tag above it.
        (Def("fb_sum", "Function block, sum", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 Σ", "", 0), box_ports(3.5)),
        (Def("fb_avg", "Function block, average", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 2.0 Σ/n", "", 4), box_ports(3.5)),
        (Def("fb_diff", "Function block, difference (subtract)", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 Δ", "", 4), box_ports(3.5)),
        (Def("fb_mul", "Function block, multiply", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 ×", "", 4), box_ports(3.5)),
        (Def("fb_div", "Function block, divide", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 ÷", "", 4), box_ports(3.5)),
        (Def("fb_sqrt", "Function block, square root", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 √", "", 4), box_ports(3.5)),
        (Def("fb_pow", "Function block, power", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 xⁿ", "", 4), box_ports(3.5)),
        (Def("fb_fx", "Function block, characterise", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 2.0 f(x)", "", 4), box_ports(3.5)),
        (Def("fb_int", "Function block, integrate", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 ∫", "", 4), box_ports(3.5)),
        (Def("fb_deriv", "Function block, derivative", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 2.0 d/dt", "", 4), box_ports(3.5)),
        (Def("fb_high", "Function block, high select", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 >", "", 0), box_ports(3.5)),
        (Def("fb_low", "Function block, low select", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 <", "", 0), box_ports(3.5)),
        (Def("fb_bias", "Function block, bias", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 ±", "", 4), box_ports(3.5)),
        (Def("fb_hilim", "Function block, high limit", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 ≯", "", 4), box_ports(3.5)),
        (Def("fb_lolim", "Function block, low limit", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 ≮", "", 4), box_ports(3.5)),
        (Def("fb_gain", "Function block, gain (proportional)", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 K", "", 4), box_ports(3.5)),
        (Def("fb_conv", "Function block, signal converter", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 2.0 I/P", "", 0), box_ports(3.5)),
        (Def("fb_rev", "Function block, reverse action", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 2.0 REV", "", 4), box_ports(3.5)),
        (Def("fb_onoff", "Function block, on-off", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 1.15 ON/OFF", "", 4), box_ports(3.5)),
        (Def("fb_unspec", "Function block, unspecified function", Instrument, 7.0, 7.0, "r -3.5 -3.5 7 7; t 0 0 3.0 *", "", 4), box_ports(3.5)),
        // Lights, push buttons and alarm devices; the tag above them.
        (Def("pilot_light", "Pilot light", Instrument, 12.0, 12.0, "c 0 0 3.5; l 0 -4.5 0 -6; l 0 4.5 0 6; l -4.5 0 -6 0; l 4.5 0 6 0; l -3.2 -3.2 -4.2 -4.2; l 3.2 -3.2 4.2 -4.2; l -3.2 3.2 -4.2 4.2; l 3.2 3.2 4.2 4.2", "", 0), box_ports(3.5)),
        (Def("pushbutton", "Push button", Instrument, 8.0, 6.0, "r -4 -3 8 6; c 0 0 1.8", "", 0), vec![s(0.0, 3.0, 1, "bottom"), s(-4.0, 0.0, 2, "left"), s(4.0, 0.0, 0, "right")]),
        (Def("pushbutton2", "Push-button station, start and stop", Instrument, 12.0, 6.0, "r -6 -3 12 6; c -3 0 1.6; fc 3 0 1.6", "", 4), vec![s(0.0, 3.0, 1, "bottom"), s(-6.0, 0.0, 2, "left"), s(6.0, 0.0, 0, "right")]),
        (Def("beacon", "Warning beacon", Instrument, 10.0, 10.0, "a 0 1 3 180 360; r -4 1 8 2; l 0 -3 0 -4.5; l -2.6 -1.4 -3.8 -2.4; l 2.6 -1.4 3.8 -2.4", "", 4), vec![s(0.0, 3.0, 1, "bottom")]),
        (Def("horn", "Horn (audible alarm)", Instrument, 10.0, 10.0, "p -4 -1.5 -1.5 -1.5 2 -4 2 4 -1.5 1.5 -4 1.5", "", 4), vec![s(-4.0, 0.0, 2, "left")]),
        // ---------- primary elements
        (Def("orifice", "Orifice plate", Primary, 4.0, 8.0, "l -2 0 -0.7 0; l 0.7 0 2 0; l -0.7 -4 -0.7 4; l 0.7 -4 0.7 4", "FE", 1), { let mut v = io(2.0); v.push(s(0.0, -4.0, 3, "tap")); v }),
        (Def("magmeter", "Magnetic flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -2.5 7 5; t 0 0 2.6 M", "FE", 1), { let mut v = io(5.0); v.push(s(0.0, -2.5, 3, "signal")); v }),
        (Def("coriolis", "Coriolis flowmeter", Primary, 10.0, 7.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -2.5 7 5; l -2 1.5 -2 -1 2 -1 2 1.5", "FE", 1), { let mut v = io(5.0); v.push(s(0.0, -2.5, 3, "signal")); v }),
        (Def("vortex", "Vortex flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -2.5 7 5; l -2.5 0 -1.6 -1 -0.8 0 0 1 0.8 0 1.6 -1 2.5 0", "FE", 1), { let mut v = io(5.0); v.push(s(0.0, -2.5, 3, "signal")); v }),
        (Def("ultrasonic", "Ultrasonic flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -2.5 7 5; l -2.5 1.5 2.5 -1.5; l 1.2 -1.8 2.5 -1.5 2 -0.4", "FE", 1), { let mut v = io(5.0); v.push(s(0.0, -2.5, 3, "signal")); v }),
        (Def("venturi", "Venturi tube", Primary, 10.0, 6.0, "l -5 0 -4 0; l 4 0 5 0; l -4 -3 -1 -1.2 1 -1.2 4 -3; l -4 3 -1 1.2 1 1.2 4 3; l -4 -3 -4 3; l 4 -3 4 3", "FE", 1), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("flow_nozzle", "Flow nozzle", Primary, 10.0, 6.0, "l -5 0 -1 0; l 1.2 0 5 0; l -0.8 -3 -0.8 3; l -0.8 -3 1.2 -1.2; l -0.8 3 1.2 1.2", "FE", 5), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("pitot", "Averaging pitot tube", Primary, 10.0, 6.0, "l -5 0 -0.6 0; l 0.6 0 5 0; r -0.6 -3 1.2 6; fc 0 -1.5 0.35; fc 0 0.1 0.35; fc 0 1.6 0.35", "FE", 5), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("turbine_meter", "Turbine flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -3 7 6; l 0 -2 0 2; l -1.7 -1 1.7 1; l -1.7 1 1.7 -1", "FE", 5), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("pd_meter", "Positive-displacement flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -3 7 6; c -1.3 0 1.2; c 1.3 0 1.2", "FE", 5), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("thermal_mass", "Thermal mass flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -3 7 6; t 0 0 2 TM", "FE", 5), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("wedge", "Wedge flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -3 7 6; f -1.4 -3 1.4 -3 0 0", "FE", 5), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("cone_meter", "Cone flowmeter", Primary, 10.0, 6.0, "l -5 0 -3.5 0; l 3.5 0 5 0; r -3.5 -3 7 6; p -2 0 1.2 -1.8 1.2 1.8", "FE", 5), { let mut v = io(5.0); v.push(s(0.0, -3.0, 3, "signal")); v }),
        (Def("rotameter", "Variable-area flowmeter (rotameter)", Primary, 6.0, 12.0, "l 0 6 0 3.5; l 0 -3.5 0 -6; p -1.5 3.5 -2.5 -3.5 2.5 -3.5 1.5 3.5; f -0.9 0.6 0.9 0.6 0 2", "FI", 1), vec![p(0.0, 6.0, 1, "in"), p(0.0, -6.0, 3, "out")]),
        (Def("level_glass", "Level gauge glass", Primary, 8.0, 12.0, "r -1.5 -6 3 12; l -1.5 -4.5 -4 -4.5; l -1.5 4.5 -4 4.5; l -0.5 -3.5 -0.5 3.5", "LG", 0), vec![p(-4.0, -4.5, 2, "top"), p(-4.0, 4.5, 2, "bottom")]),
        (Def("thermowell", "Thermowell", Primary, 4.0, 8.0, "p -1 -2 1 -2 1 3 0 4 -1 3; l 0 -2 0 -4", "TW", 0), vec![p(0.0, 4.0, 1, "process"), s(0.0, -4.0, 3, "signal")]),
        // ---------- line marks
        (Def("insulation", "Insulation", Mark, 12.0, 6.0, "d -6 -2 6 -2; d -6 2 6 2; t 0 -4 2 IN", "", 0), vec![]),
        (Def("trace_steam", "Steam tracing", Mark, 12.0, 6.0, "d -6 -2 6 -2; t 0 -4 2 ST", "", 0), vec![]),
        (Def("trace_elec", "Electric tracing", Mark, 12.0, 6.0, "d -6 -2 6 -2; t 0 -4 2 ET", "", 0), vec![]),
        (Def("jacket", "Jacketing", Mark, 12.0, 6.0, "r -6 -2.5 12 5; t 0 -4.5 2 J", "", 4), vec![]),
        (Def("specbreak", "Spec break", Mark, 4.0, 8.0, "l -2 0 2 0; l 0 -4 0 4; l -1.5 -4 1.5 -4; l -1.5 4 1.5 4", "", 1), io(2.0)),
        (Def("battery_limit", "Battery limit", Mark, 4.0, 16.0, "l -2 0 2 0; d 0 -7 0 7; t 0 -8.5 2 BL", "", 3), io(2.0)),
        (Def("tiein", "Tie-in point", Mark, 7.0, 7.0, "p 0 -3.5 3.5 0 0 3.5 -3.5 0; t 0 0 1.8 TI", "TP", 3), io(3.5)),
        (Def("package", "Package boundary", Mark, 60.0, 40.0, "d -30 -20 30 -20 30 20 -30 20 -30 -20", "", 0), vec![]),
        // ---------- connectors
        (Def("offpage", "Off-page connector", Connector, 14.0, 6.0, "p -7 -3 4 -3 7 0 4 3 -7 3", "", 2), vec![p(-7.0, 0.0, 2, "line")]),
        (Def("unknown", "Unknown symbol", Mark, 10.0, 10.0, "r -5 -5 10 10; l -5 -5 5 5; l -5 5 5 -5", "", 4), vec![]),
    ]
}

static LIB: std::sync::OnceLock<Vec<Sym>> = std::sync::OnceLock::new();

/// Every symbol in the library.
pub fn all() -> &'static [Sym] {
    LIB.get_or_init(|| {
        let base = defs()
            .into_iter()
            .map(|(Def(key, name, cat, w, h, draw, prefix, flags), ports)| {
                let (body, act) = match key {
                    "cv_pneu" => ("gate", "diaph"),
                    "cv_motor" => ("gate", "motor"),
                    "cv_solenoid" => ("gate", "sol"),
                    k if BODIES.contains(&k) => (k, ""),
                    _ => ("", ""),
                };
                Sym { key, name, cat, w, h, ports, draw, prefix, inline: flags & 1 != 0, terminal: flags & 2 != 0, rare: flags & 4 != 0, variant: false, body, act }
            })
            .collect::<Vec<_>>();
        let variants: Vec<Sym> = BODIES.iter().filter_map(|b| base.iter().find(|s| s.key == *b)).flat_map(|b| ACTUATORS.iter().map(move |a| with_actuator(b, a))).collect();
        base.into_iter().chain(variants).collect()
    })
}

/// An instrument drawn as a bubble (its tag inside it): every instrument but the function
/// blocks, lights, push buttons and alarm devices, whose tags go above them (0.11.18).
pub fn bubble(key: &str) -> bool {
    !(key.starts_with("fb_") || matches!(key, "pilot_light" | "pushbutton" | "pushbutton2" | "beacon" | "horn"))
}

/// The valve bodies that take an actuator (0.11.17), in the order the Inspector lists them.
pub const BODIES: [&str; 12] = ["gate", "globe", "ball", "butterfly", "plug", "needle", "diaphragm", "angle", "threeway", "knife_gate", "pinch", "slide"];

/// An actuator (ISA-5.1, ISO 10628-2): its key, name, drawing above the body's stem (y up to
/// `top`), the tag prefix a valve with it takes, and whether it takes a signal at its top.
pub struct Actuator {
    pub key: &'static str,
    pub name: &'static str,
    draw: &'static str,
    top: f64,
    prefix: &'static str,
    signal: bool,
}

pub const ACTUATORS: [Actuator; 8] = [
    Actuator { key: "hw", name: "handwheel", draw: "l 0 0 0 -4.5; l -2.5 -4.5 2.5 -4.5", top: -4.5, prefix: "HV", signal: false },
    Actuator { key: "gear", name: "gearbox", draw: "l 0 0 0 -4; r -2 -7 4 3; l -2 -5.5 2 -5.5; l 0 -7 0 -8.5; l -2 -8.5 2 -8.5", top: -8.5, prefix: "HV", signal: false },
    Actuator { key: "diaph", name: "diaphragm actuator", draw: "l 0 0 0 -5; l -3 -5 3 -5; a 0 -5 3 180 360", top: -8.0, prefix: "CV", signal: true },
    Actuator { key: "piston", name: "piston actuator, single-acting", draw: "l 0 0 0 -4; r -3 -8.5 6 4.5; l -3 -6.25 3 -6.25; l -1.5 -6.25 -0.75 -7.4 0 -6.25 0.75 -7.4 1.5 -6.25", top: -8.5, prefix: "XV", signal: true },
    Actuator { key: "piston2", name: "piston actuator, double-acting", draw: "l 0 0 0 -4; r -3 -8.5 6 4.5; l -3 -6.25 3 -6.25; l -4.5 -7.4 -3 -7.4; l 3 -5.1 4.5 -5.1", top: -8.5, prefix: "XV", signal: true },
    Actuator { key: "motor", name: "electric motor actuator", draw: "l 0 0 0 -4.5; c 0 -7 2.5; t 0 -7 2.6 M", top: -9.5, prefix: "MOV", signal: true },
    Actuator { key: "sol", name: "solenoid actuator", draw: "l 0 0 0 -5; r -2.5 -9 5 4; t 0 -7 2.6 S", top: -9.0, prefix: "XV", signal: true },
    Actuator { key: "eh", name: "electro-hydraulic actuator", draw: "l 0 0 0 -4.5; r -3 -9 6 4.5; t 0 -6.75 2.2 EH", top: -9.0, prefix: "XV", signal: true },
];

/// A valve body with an actuator: the body's drawing and ports, the actuator on its stem.
fn with_actuator(b: &Sym, a: &'static Actuator) -> Sym {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut ports = b.ports.clone();
    if a.signal {
        ports.push(s(0.0, a.top, 3, "signal"));
    }
    // Centred on the body: as tall above as below, so it turns and mirrors round the body.
    let h = b.h.max(2.0 * -a.top);
    let powered = a.signal;
    Sym {
        key: leak(format!("{}-{}", b.key, a.key)),
        name: leak(format!("{}, {}", b.name, a.name)),
        cat: if powered { Cat::Control } else { Cat::Valve },
        w: b.w.max(6.0),
        h,
        ports,
        draw: leak(format!("{}; {}", b.draw, a.draw)),
        prefix: a.prefix,
        inline: b.inline,
        terminal: b.terminal,
        rare: true,
        variant: true,
        body: b.key,
        act: a.key,
    }
}

/// A symbol: one of ours, or a library symbol registered from a client's legend (`symlib`).
pub fn get(key: &str) -> Option<&'static Sym> {
    builtin(key).or_else(|| crate::symlib::get(key))
}

/// One of Datum Schema's own symbols.
pub fn builtin(key: &str) -> Option<&'static Sym> {
    all().iter().find(|s| s.key == key)
}

// ---------------------------------------------------------------- drawing primitives

/// One piece of a drawing in sheet millimetres (y down). The window draws these as SVG and the
/// DXF writer as entities, so both always agree.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Prim {
    /// A polyline; `closed` joins the last point to the first, `fill` fills it, `dash` dashes it.
    Poly { pts: Vec<[f64; 2]>, closed: bool, fill: bool, dash: bool, w: f64 },
    Circle { c: [f64; 2], r: f64, fill: bool, w: f64 },
    /// From a0 to a1 degrees, clockwise from +x (y down).
    Arc { c: [f64; 2], r: f64, a0: f64, a1: f64, w: f64 },
    /// Text centred (anchor 1), left (0) or right (2) on its point, upright, `h` mm high; the point
    /// is the middle of the text's height.
    Text { p: [f64; 2], h: f64, s: String, anchor: u8, bold: bool },
}

pub const STROKE: f64 = 0.25;

/// Parses a symbol's drawing.
pub fn parse(draw: &str) -> Vec<Prim> {
    let mut out = vec![];
    for cmd in draw.split(';') {
        let cmd = cmd.trim();
        let (op, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
        if op == "t" || op == "tl" || op == "tr" {
            let mut w = rest.splitn(4, ' ');
            let n: Vec<f64> = (0..3).filter_map(|_| w.next()?.parse().ok()).collect();
            if n.len() == 3 {
                out.push(Prim::Text { p: [n[0], n[1]], h: n[2], s: w.next().unwrap_or("").to_string(), anchor: match op { "tl" => 0, "tr" => 2, _ => 1 }, bold: false });
            }
            continue;
        }
        let n: Vec<f64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        let pts = || n.as_chunks::<2>().0.to_vec();
        match op {
            "l" | "p" | "f" | "d" => out.push(Prim::Poly { pts: pts(), closed: op == "p" || op == "f", fill: op == "f", dash: op == "d", w: STROKE }),
            "c" | "fc" if n.len() == 3 => out.push(Prim::Circle { c: [n[0], n[1]], r: n[2], fill: op == "fc", w: STROKE }),
            "a" if n.len() == 5 => out.push(Prim::Arc { c: [n[0], n[1]], r: n[2], a0: n[3], a1: n[4], w: STROKE }),
            "e" if n.len() == 6 => {
                // An elliptical arc as a polyline (DXF R12 has no ellipses).
                let k = 16;
                let pts = (0..=k).map(|i| { let a = (n[4] + (n[5] - n[4]) * i as f64 / k as f64).to_radians(); [n[0] + n[2] * a.cos(), n[1] + n[3] * a.sin()] }).collect();
                out.push(Prim::Poly { pts, closed: false, fill: false, dash: false, w: STROKE });
            }
            "r" if n.len() == 4 => out.push(Prim::Poly { pts: vec![[n[0], n[1]], [n[0] + n[2], n[1]], [n[0] + n[2], n[1] + n[3]], [n[0], n[1] + n[3]]], closed: true, fill: false, dash: false, w: STROKE }),
            _ => {}
        }
    }
    out
}

/// A placement: position, quarter turns clockwise, mirror and scale.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub rot: u8,
    pub flip: bool,
    pub scale: f64,
}

impl Place {
    pub fn of(it: &crate::model::Item) -> Self {
        Self { x: it.x, y: it.y, rot: it.rot % 4, flip: it.flip, scale: it.scale }
    }
    /// A local point on the sheet.
    pub fn pt(&self, p: [f64; 2]) -> [f64; 2] {
        let (mut x, mut y) = (p[0] * self.scale, p[1] * self.scale);
        if self.flip {
            x = -x;
        }
        for _ in 0..self.rot {
            (x, y) = (-y, x);
        }
        [self.x + x, self.y + y]
    }
    /// A local direction (0 right, 1 down, 2 left, 3 up) on the sheet.
    pub fn dir(&self, d: u8) -> u8 {
        let d = if self.flip && d.is_multiple_of(2) { (d + 2) % 4 } else { d % 4 };
        (d + self.rot) % 4
    }
    /// A local angle (degrees, clockwise) on the sheet.
    fn ang(&self, a: f64) -> f64 {
        (if self.flip { 180.0 - a } else { a }) + 90.0 * self.rot as f64
    }
    pub fn prims(&self, ps: &[Prim]) -> Vec<Prim> {
        ps.iter()
            .map(|p| match p {
                Prim::Poly { pts, closed, fill, dash, w } => Prim::Poly { pts: pts.iter().map(|q| self.pt(*q)).collect(), closed: *closed, fill: *fill, dash: *dash, w: *w },
                Prim::Circle { c, r, fill, w } => Prim::Circle { c: self.pt(*c), r: r * self.scale, fill: *fill, w: *w },
                Prim::Arc { c, r, a0, a1, w } => {
                    let (b0, b1) = if self.flip { (self.ang(*a1), self.ang(*a0)) } else { (self.ang(*a0), self.ang(*a1)) };
                    Prim::Arc { c: self.pt(*c), r: r * self.scale, a0: b0, a1: b1, w: *w }
                }
                Prim::Text { p, h, s, anchor, bold } => Prim::Text { p: self.pt(*p), h: h * self.scale, s: s.clone(), anchor: *anchor, bold: *bold },
            })
            .collect()
    }
}

/// Unit direction of 0 right, 1 down, 2 left, 3 up.
pub fn dir_vec(d: u8) -> [f64; 2] {
    [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]][(d % 4) as usize]
}

fn n(v: f64) -> String {
    crate::fmt_num((v * 1000.0).round() / 1000.0)
}

/// SVG for a list of primitives (strokes in `currentColor`; the window sets their width).
pub fn svg(ps: &[Prim]) -> String {
    let mut s = String::new();
    for p in ps {
        match p {
            Prim::Poly { pts, closed, fill, dash, .. } => {
                let d: Vec<String> = pts.iter().map(|q| format!("{},{}", n(q[0]), n(q[1]))).collect();
                let tag = if *closed { "polygon" } else { "polyline" };
                s += &format!("<{tag} points=\"{}\"{}{}/>", d.join(" "), if *fill { " class=\"sf\"" } else { "" }, if *dash { " stroke-dasharray=\"1.2 0.8\"" } else { "" });
            }
            Prim::Circle { c, r, fill, .. } => s += &format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{}/>", n(c[0]), n(c[1]), n(*r), if *fill { " class=\"sf\"" } else { "" }),
            Prim::Arc { c, r, a0, a1, .. } => {
                let pt = |a: f64| [c[0] + r * a.to_radians().cos(), c[1] + r * a.to_radians().sin()];
                let (p0, p1) = (pt(*a0), pt(*a1));
                let large = if (a1 - a0).rem_euclid(360.0) > 180.0 { 1 } else { 0 };
                s += &format!("<path d=\"M{} {}A{} {} 0 {large} 1 {} {}\"/>", n(p0[0]), n(p0[1]), n(*r), n(*r), n(p1[0]), n(p1[1]));
            }
            Prim::Text { p, h, s: t, anchor, .. } => s += &format!("<text x=\"{}\" y=\"{}\" font-size=\"{}\" class=\"st\"{}>{}</text>", n(p[0]), n(p[1]), n(*h), match anchor { 0 => " text-anchor=\"start\"", 2 => " text-anchor=\"end\"", _ => "" }, crate::xml(t)),
        }
    }
    s
}

/// What the window's palette and inspector need about each symbol.
#[derive(Serialize)]
pub struct SymInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub cat: Cat,
    pub cat_name: &'static str,
    pub w: f64,
    pub h: f64,
    pub ports: Vec<Port>,
    pub prefix: &'static str,
    pub inline: bool,
    pub terminal: bool,
    pub rare: bool,
    pub variant: bool,
    pub body: &'static str,
    pub act: &'static str,
    /// The drawing without its text, for the sprite (`<use>`).
    pub svg: String,
    /// The symbol's own letters (M, S, T…), drawn upright by the window.
    pub texts: Vec<Prim>,
    /// The class it draws by default, and that class's attributes.
    pub class: String,
    pub fields: Vec<crate::classes::Attr>,
}

/// Every symbol: ours, then the library symbols registered (their keys start with "x.").
pub fn info() -> Vec<SymInfo> {
    all().iter().chain(crate::symlib::registered()).map(sym_info).collect()
}

pub fn sym_info(s: &'static Sym) -> SymInfo {
    let ps = parse(s.draw);
    let (texts, shapes): (Vec<Prim>, Vec<Prim>) = ps.into_iter().partition(|p| matches!(p, Prim::Text { .. }));
    let class = crate::classes::class_name_for(s.key);
    SymInfo { key: s.key, name: s.name, cat: s.cat, cat_name: s.cat.name(), w: s.w, h: s.h, ports: s.ports.clone(), prefix: s.prefix, inline: s.inline, terminal: s.terminal, rare: s.rare, variant: s.variant, body: s.body, act: s.act, svg: svg(&shapes), texts, fields: crate::classes::attrs(None, &class), class }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_is_complete_and_sound() {
        let lib = all();
        assert!(lib.len() >= 80, "{} symbols", lib.len());
        let mut keys = std::collections::HashSet::new();
        for s in lib {
            assert!(keys.insert(s.key), "duplicate key {}", s.key);
            let ps = parse(s.draw);
            assert!(!ps.is_empty(), "{} draws nothing", s.key);
            // Every command parsed: as many primitives as commands.
            assert_eq!(ps.len(), s.draw.split(';').count(), "{}: a drawing command did not parse", s.key);
            if s.inline {
                assert!(s.ports.iter().filter(|p| !p.signal).count() == 2, "{} is in-line with other than two process ports", s.key);
            }
            // Ports sit on the symbol's box, so lines meet the drawing.
            for p in &s.ports {
                assert!(p.x.abs() <= s.w / 2.0 + 1e-9 && p.y.abs() <= s.h / 2.0 + 1e-9, "{} port {} outside its box", s.key, p.name);
            }
        }
        for c in Cat::ALL {
            assert!(lib.iter().any(|s| s.cat == c), "no symbols in {c:?}");
        }
    }

    /// The instruments of ISA-5.1 (0.11.18): each kind in each place, the function blocks, lights,
    /// push buttons and alarm devices; a bubble has its tag inside, the others above them.
    #[test]
    fn instruments_by_kind_and_place() {
        for kind in ["inst", "dcs", "comp", "plc"] {
            for place in ["field", "panel", "aux", "auxin"] {
                let key = match (kind, place) { ("dcs", "panel") => "inst_dcs".to_string(), ("plc", "panel") => "inst_plc".to_string(), _ => format!("{kind}_{place}") };
                let s = builtin(&key).unwrap_or_else(|| panic!("no {key}"));
                assert!(s.cat == Cat::Instrument && bubble(&key) && s.ports.iter().all(|q| q.signal), "{key}");
                // The place: no line, one line, two lines, two dashed lines.
                let ps = parse(s.draw);
                let solid = ps.iter().filter(|p| matches!(p, Prim::Poly { pts, dash: false, closed: false, .. } if pts.len() == 2 && (pts[0][1] - pts[1][1]).abs() < 1e-9 && (pts[0][0] - pts[1][0]).abs() > 10.0)).count();
                let dashed = ps.iter().filter(|p| matches!(p, Prim::Poly { dash: true, .. })).count();
                assert_eq!((solid, dashed), match place { "field" => (0, 0), "panel" => (1, 0), "aux" => (2, 0), _ => (0, 2) }, "{key}");
                assert_eq!(crate::classes::class_name_for(&key), "ProcessInstrumentationFunction");
            }
        }
        for k in ["fb_sum", "fb_high", "pilot_light", "pushbutton2", "beacon"] {
            assert!(!bubble(k) && builtin(k).unwrap().cat == Cat::Instrument);
        }
        let mut d = crate::doc::Doc::new(crate::model::Project::new());
        let sh = d.p.sheets[0].id;
        let mut add = |sym: &str, x: f64, tag: &str| d.apply(crate::doc::Op::AddItem { item: crate::model::Item { sheet: sh, sym: sym.into(), x, y: 100.0, ..Default::default() }, on: None, tag: tag.into(), obj: None }).unwrap()[0];
        let (fy, fic) = (add("fb_sum", 50.0, "FY-101"), add("comp_panel", 100.0, "FIC-101"));
        let v = &crate::view::all(&d.p)[0];
        let texts = |id: u32| v.items.iter().find(|i| i.id == id).unwrap().texts.iter().filter_map(|t| match t { Prim::Text { p, s, .. } => Some((s.clone(), p[1])), _ => None }).collect::<Vec<_>>();
        assert!(texts(fy).iter().any(|(s, y)| s == "FY-101" && *y < 100.0 - 3.5), "{:?}", texts(fy));
        assert!(texts(fic).iter().any(|(s, _)| s == "FIC") && texts(fic).iter().any(|(s, _)| s == "101"), "{:?}", texts(fic));
    }

    /// Every valve body with every actuator (0.11.17): the body's ports and drawing, the
    /// actuator's signal on top when powered, the class that fits, and a valve on a line swapped
    /// to another actuator and back keeps its lines; DXF writes the combined block.
    #[test]
    fn valve_bodies_take_every_actuator() {
        for b in BODIES {
            let body = builtin(b).unwrap_or_else(|| panic!("no body {b}"));
            assert_eq!((body.body, body.act, body.variant), (b, "", false));
            for a in &ACTUATORS {
                let v = get(&format!("{b}-{}", a.key)).unwrap_or_else(|| panic!("no {b}-{}", a.key));
                assert!(v.variant && v.rare && v.body == b && v.act == a.key);
                assert_eq!(v.ports.iter().filter(|q| !q.signal).count(), body.ports.iter().filter(|q| !q.signal).count());
                assert_eq!(v.ports.iter().any(|q| q.signal && q.name == "signal"), a.signal, "{}", v.key);
                assert!(v.draw.starts_with(body.draw));
                let class = crate::classes::class_name_for(v.key);
                if a.signal { assert_eq!(class, "OperatedValve", "{}", v.key) } else { assert_eq!(class, crate::classes::class_name_for(b), "{}", v.key) }
            }
        }
        assert_eq!((get("cv_pneu").unwrap().body, get("cv_pneu").unwrap().act), ("gate", "diaph"));
        let mut d = crate::doc::Doc::new(crate::examples::get("pump").unwrap());
        let it = d.p.items.iter().find(|i| i.sym == "gate" && d.p.lines.iter().any(|l| matches!(l.a, crate::model::End::Port { item, .. } if item == i.id) || matches!(l.b, crate::model::End::Port { item, .. } if item == i.id))).expect("a gate valve on a line").clone();
        let on = |d: &crate::doc::Doc| d.p.lines.iter().filter(|l| [&l.a, &l.b].iter().any(|e| matches!(e, crate::model::End::Port { item, .. } if *item == it.id))).count();
        let n = on(&d);
        d.apply(crate::doc::Op::SwapSymbol { item: it.id, sym: "gate-piston".into() }).unwrap();
        assert_eq!((d.p.item(it.id).unwrap().sym.as_str(), on(&d)), ("gate-piston", n));
        let sheet = d.p.sheets.iter().find(|s| s.id == it.sheet).unwrap().clone();
        let dxf = crate::dxf::write(&d.p, &sheet);
        assert!(dxf.contains("SYM_GATE-PISTON"));
        // Read back, the block is the same symbol.
        let scan = crate::convert::scan(&dxf).unwrap();
        assert_eq!(crate::convert::suggested(&scan).get("SYM_GATE-PISTON").map(String::as_str), Some("gate-piston"));
        d.apply(crate::doc::Op::SwapSymbol { item: it.id, sym: "gate".into() }).unwrap();
        assert_eq!((d.p.item(it.id).unwrap().sym.as_str(), on(&d)), ("gate", n));
    }

    #[test]
    fn placement_turns_and_mirrors() {
        let pl = Place { x: 10.0, y: 20.0, rot: 1, flip: false, scale: 2.0 };
        // (1, 0) turned a quarter clockwise (y down) is (0, 1); doubled and moved.
        assert_eq!(pl.pt([1.0, 0.0]), [10.0, 22.0]);
        assert_eq!(pl.dir(0), 1);
        let f = Place { x: 0.0, y: 0.0, rot: 0, flip: true, scale: 1.0 };
        assert_eq!(f.pt([3.0, 1.0]), [-3.0, 1.0]);
        assert_eq!((f.dir(0), f.dir(1)), (2, 1));
        let r2 = Place { x: 0.0, y: 0.0, rot: 2, flip: false, scale: 1.0 };
        assert_eq!(r2.pt([1.0, 2.0]), [-1.0, -2.0]);
        assert_eq!(r2.dir(3), 1);
    }
}
