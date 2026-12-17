//! DEXPI 2.0.1 (DEXPI XML, 0.11.20): a sheet written as a DEXPI 2.0 engineering model, and a DEXPI
//! 2.0 file read into a new project. The plant: equipment with its nozzles (and a chamber holding
//! its design pressure and temperature), piping network systems with one segment and one pipe per
//! drawn piece, the piping components in them, instrumentation functions with their signal and
//! measuring lines and the actuating systems of the valves they work. Objects' data goes into the
//! model's own attributes where it has them (`ATTRS`); the rest, which DEXPI 2.0.1 has no
//! attribute for, travels as notes (Core/Note, referred to by the object), so nothing is lost on
//! the way back. A nozzle's size (on its node), rating and service are the nozzle's. Objects drawn
//! on no sheet go with the sheet as `dexpi::undrawn` says, with no shape and their class in a
//! note, and come back drawn nowhere. Every line that is not a pipe is a signal conveying
//! function, wherever its ends are: on an instrument, a valve's actuator, equipment, a pipe,
//! another line or nothing. The
//! drawing: a shape for every symbol used, made from the symbol's own drawing, placed, turned and
//! mirrored as on the sheet, and each line's route. Lengths are millimetres with y down, as on the sheet.
//!
//! Class names are those of the DEXPI 2.0.1 model; a class it does not have goes out as the
//! nearest one it has, and comes back as ours (our symbol travels in the shape's registration
//! number). The output is checked against the DEXPI XML Schema and the DEXPI model in CI
//! (scripts/dexpi2_check.py); the DEXPI reference P&ID is read in the same tests.

use crate::dexpi::{class_out, esc, ghost, location_of, num, role, Role};
use crate::graph::{instrument_connection, obj_number};
use crate::model::{End, Item, Kind, Line, Obj, Project, Sheet, Val};
use crate::symbols::{self, Place, Prim};
use std::collections::{HashMap, HashSet};

const CORE: &str = "https://data.dexpi.org/models/2.0.1/Core.xml";
const PLANT: &str = "https://data.dexpi.org/models/2.0.1/Plant.xml";
/// The prefix of our shapes' registration numbers: our symbol follows it.
const REG: &str = "DatumSchema:2026-";

/// DEXPI 2.0.1 equipment classes we write as they are.
const EQUIPMENT: &[&str] = &[
    "Agitator", "AirCoolingSystem", "AxialCompressor", "Blower", "Boiler", "CentrifugalCompressor", "CentrifugalPump", "Chimney", "CombustionEngine", "Compressor", "CoolingTower", "EjectorPump",
    "ElectricHeater", "Fan", "Filter", "Flare", "Furnace", "GasTurbine", "HeatExchanger", "Heater", "MechanicalSeparator", "Mixer", "Motor", "PlateHeatExchanger", "PressureVessel", "ProcessColumn",
    "Pump", "ReciprocatingCompressor", "ReciprocatingPump", "RotaryCompressor", "RotaryPump", "Separator", "Silo", "SpiralHeatExchanger", "StaticMixer", "SteamTurbine", "Tank", "Truck",
    "TubularHeatExchanger", "Turbine", "Vessel",
];
/// DEXPI 2.0.1 piping classes we write as they are.
const PIPING: &[&str] = &[
    "AngleBallValve", "AngleGlobeValve", "AnglePlugValve", "AngleValve", "BallValve", "BlindFlange", "BreatherValve", "ButterflyValve", "CheckValve", "ClampedFlangeCoupling", "Compensator",
    "ConicalStrainer", "ElectromagneticFlowMeter", "FlameArrestor", "Flange", "FlowMeasuringElement", "FlowNozzle", "Funnel", "GateValve", "GlobeCheckValve", "GlobeValve", "Hose",
    "IlluminatedSightGlass", "InLineMixer", "LineBlind", "MassFlowMeasuringElement", "NeedleValve", "OperatedValve", "PipeCoupling", "PipeFitting", "PipeFlangeSpacer", "PipeFlangeSpade",
    "PipeReducer", "PipeTee", "PlugValve", "PositiveDisplacementFlowMeter", "RestrictionOrifice", "RuptureDisc", "SafetyValveOrFitting", "Sensorwell", "SightGlass", "Silencer",
    "SpringLoadedAngleGlobeSafetyValve", "SpringLoadedGlobeSafetyValve", "SteamTrap", "StraightwayValve", "Strainer", "SwingCheckValve", "TurbineFlowMeter", "VariableAreaFlowMeter", "VentLine",
    "VenturiTube", "VolumeFlowMeasuringElement",
];

/// Our equipment classes DEXPI 2.0.1 names otherwise.
fn equipment_class(c: &str) -> Option<&'static str> {
    Some(match c {
        "Reactor" | "PigTrap" => "Vessel",
        "Cyclone" => "MechanicalSeparator",
        "Sump" => "Tank",
        "Stack" => "Chimney",
        "TankTruck" => "Truck",
        "DiaphragmPump" => "ReciprocatingPump",
        "HandPump" => "Pump",
        "Ejector" => "EjectorPump",
        "LiquidRingCompressor" => "RotaryCompressor",
        "TurboExpander" => "Turbine",
        "ElectricMotor" => "Motor",
        "ShellAndTubeHeatExchanger" | "DoublePipeHeatExchanger" => "TubularHeatExchanger",
        "HeatingCoil" | "SampleCooler" | "Vaporiser" | "Desuperheater" => "HeatExchanger",
        "WasteHeatBoiler" => "Boiler",
        _ => return None,
    })
}

/// Our piping classes (and symbols) DEXPI 2.0.1 names otherwise.
fn piping_class(c: &str, sym: &str) -> Option<&'static str> {
    // Flow elements by what they are drawn as.
    let by_sym = match sym {
        "venturi" => Some("VenturiTube"),
        "flow_nozzle" => Some("FlowNozzle"),
        "magmeter" => Some("ElectromagneticFlowMeter"),
        "turbine_meter" => Some("TurbineFlowMeter"),
        "pd_meter" => Some("PositiveDisplacementFlowMeter"),
        "rotameter" => Some("VariableAreaFlowMeter"),
        "coriolis" | "thermal_mass" => Some("MassFlowMeasuringElement"),
        "angle" => Some("AngleValve"),
        _ => None,
    };
    by_sym.or(Some(match c {
        "DiaphragmValve" | "PinchValve" => "StraightwayValve",
        "ThreeWayValve" | "FourWayValve" | "FloatValve" | "PressureRegulator" | "AutomaticRecirculationValve" | "DelugeValve" => "OperatedValve",
        "KnifeGateValve" | "SlideValve" => "GateValve",
        "DoubleBlockAndBleedValve" => "BallValve",
        "StopCheckValve" => "GlobeCheckValve",
        "ExcessFlowValve" => "CheckValve",
        "ConcentricPipeReducer" | "EccentricPipeReducer" => "PipeReducer",
        "InsulatingFlange" => "Flange",
        "PipeUnion" | "QuickCoupling" => "PipeCoupling",
        "Tundish" => "Funnel",
        "SpectacleBlind" => "LineBlind",
        "StaticMixer" => "InLineMixer",
        "Thermowell" => "Sensorwell",
        "Vent" => "VentLine",
        "BarredTee" | "RemovableSpool" | "PipeCap" | "PipePlug" | "HoseConnection" | "InjectionQuill" | "CorrosionCoupon" | "CorrosionProbe" | "LoadingArm" | "Drain" | "SampleConnection" => "PipeFitting",
        _ => return None,
    }))
}

/// The DEXPI 2.0.1 class (with its package) an item is written as.
fn class2(p: &Project, it: &Item, r: Role) -> String {
    let own = p.obj(it.obj).map(|o| class_out(p, o)).unwrap_or_default();
    // A valve with an actuator is its body's kind of valve.
    let class = symbols::get(&it.sym).filter(|s| s.variant).and_then(|s| crate::classes::for_symbol(s.body)).map(|c| c.name.clone()).unwrap_or(own);
    let chain: Vec<String> = crate::classes::chain(&class).iter().map(|c| c.name.clone()).collect();
    match r {
        Role::Equipment => {
            let n = if EQUIPMENT.contains(&class.as_str()) {
                class.as_str()
            } else if let Some(c) = equipment_class(&class) {
                c
            } else {
                // Up our own classes to one DEXPI has, else by what it is.
                chain.iter().rev().map(String::as_str).find(|c| EQUIPMENT.contains(c)).unwrap_or(if chain.iter().any(|c| c == "Pump") {
                    "Pump"
                } else if chain.iter().any(|c| c == "Compressor") {
                    "Compressor"
                } else if chain.iter().any(|c| c == "HeatExchanger") {
                    "HeatExchanger"
                } else if chain.iter().any(|c| c == "Heater") {
                    "Heater"
                } else if chain.iter().any(|c| c == "Driver") {
                    "Motor"
                } else {
                    "Vessel"
                })
            };
            format!("Plant/ProcessEquipment.{n}")
        }
        // Out of the sheet where a pipe ends at it, into the sheet where one starts at it.
        Role::OffPage if p.lines.iter().any(|l| matches!(l.b, End::Port { item, .. } if item == it.id)) => "Plant/Piping.FlowOutPipeOffPageConnector".into(),
        Role::OffPage => "Plant/Piping.FlowInPipeOffPageConnector".into(),
        _ => {
            let n = match piping_class(&class, &it.base_key()) {
                Some(c) => c,
                None if PIPING.contains(&class.as_str()) => PIPING.iter().find(|c| **c == class).copied().unwrap_or("PipeFitting"),
                None if chain.iter().any(|c| c == "Valve") => "OperatedValve",
                None => "PipeFitting",
            };
            format!("Plant/Piping.{n}")
        }
    }
}

/// Is an item a valve DEXPI can have worked by an actuating system?
fn operated(class2: &str) -> bool {
    class2.ends_with("Valve") && !class2.contains("Check") && !class2.contains("Safety") && !class2.contains("Breather")
}

/// A name DEXPI accepts as an ID (letters, digits, underscores, not starting with a digit).
fn idn(s: &str) -> String {
    let mut o: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if o.is_empty() || o.as_bytes()[0].is_ascii_digit() {
        o.insert(0, '_');
    }
    o
}

/// The DEXPI XML being written, indented.
struct W {
    s: String,
    d: usize,
    /// The notes written at the end of the plant model, in order (NT0, NT1…): (key, value).
    notes: Vec<(String, Val)>,
}
impl W {
    /// Notes for these values, referred to from the object being written.
    fn note_refs(&mut self, more: Vec<(String, Val)>) {
        let ids: Vec<String> = (0..more.len()).map(|k| format!("NT{}", self.notes.len() + k)).collect();
        self.notes.extend(more);
        self.refs("ReferencedNotes", &ids);
    }
    fn line(&mut self, t: &str) {
        for _ in 0..self.d {
            self.s.push_str("  ");
        }
        self.s.push_str(t);
        self.s.push('\n');
    }
    fn open(&mut self, id: Option<&str>, ty: &str) {
        let t = match id {
            Some(i) => format!("<Object id=\"{}\" type=\"{ty}\">", idn(i)),
            None => format!("<Object type=\"{ty}\">"),
        };
        self.line(&t);
        self.d += 1;
    }
    fn close(&mut self) {
        self.d -= 1;
        self.line("</Object>");
    }
    fn comps(&mut self, prop: &str) {
        self.line(&format!("<Components property=\"{prop}\">"));
        self.d += 1;
    }
    fn end_comps(&mut self) {
        self.d -= 1;
        self.line("</Components>");
    }
    fn string(&mut self, prop: &str, v: &str) {
        self.line(&format!("<Data property=\"{prop}\"><String>{}</String></Data>", esc(v)));
    }
    fn double(&mut self, prop: &str, v: f64) {
        self.line(&format!("<Data property=\"{prop}\"><Double>{}</Double></Data>", dbl(v)));
    }
    fn boolean(&mut self, prop: &str, v: bool) {
        self.line(&format!("<Data property=\"{prop}\"><Boolean>{v}</Boolean></Data>"));
    }
    fn enumv(&mut self, prop: &str, v: &str) {
        self.line(&format!("<Data property=\"{prop}\"><DataReference data=\"{v}\"/></Data>"));
    }
    fn refs(&mut self, prop: &str, ids: &[String]) {
        if !ids.is_empty() {
            let o: Vec<String> = ids.iter().map(|i| format!("#{}", idn(i))).collect();
            self.line(&format!("<References objects=\"{}\" property=\"{prop}\"/>", o.join(" ")));
        }
    }
    fn quantity(&mut self, prop: &str, v: f64, unit: &str) {
        self.line(&format!("<Data property=\"{prop}\"><AggregatedDataValue type=\"Core/PhysicalQuantities.PhysicalQuantity\"><Data property=\"Unit\"><DataReference data=\"Core/PhysicalQuantities.{unit}\"/></Data><Data property=\"Value\"><Double>{}</Double></Data></AggregatedDataValue></Data>", dbl(v)));
    }
    fn text(&mut self, prop: &str, v: &str) {
        self.line(&format!("<Data property=\"{prop}\"><AggregatedDataValue type=\"Core/DataTypes.MultiLanguageString\"><Data property=\"SingleLanguageStrings\"><AggregatedDataValue type=\"Core/DataTypes.SingleLanguageString\"><Data property=\"Language\"><String>en</String></Data><Data property=\"Value\"><String>{}</String></Data></AggregatedDataValue></Data></AggregatedDataValue></Data>", esc(v)));
    }
    fn point(p: [f64; 2]) -> String {
        format!("<AggregatedDataValue type=\"Core/Diagram.Point\"><Data property=\"X\"><Double>{}</Double></Data><Data property=\"Y\"><Double>{}</Double></Data></AggregatedDataValue>", dbl(p[0]), dbl(p[1]))
    }
    fn at(&mut self, prop: &str, p: [f64; 2]) {
        self.line(&format!("<Data property=\"{prop}\">{}</Data>", Self::point(p)));
    }
    fn points(&mut self, prop: &str, ps: &[[f64; 2]]) {
        let all: String = ps.iter().map(|p| Self::point(*p)).collect();
        self.line(&format!("<Data property=\"{prop}\">{all}</Data>"));
    }
    fn stroke(&mut self, w: f64, dash: bool) {
        self.line(&format!("<Data property=\"Stroke\"><AggregatedDataValue type=\"Core/Diagram.Stroke\"><Data property=\"Color\"><AggregatedDataValue type=\"Core/Diagram.Color\"><Data property=\"B\"><Integer>0</Integer></Data><Data property=\"G\"><Integer>0</Integer></Data><Data property=\"R\"><Integer>0</Integer></Data></AggregatedDataValue></Data><Data property=\"DashStyle\"><DataReference data=\"Core/Diagram.DashStyle.{}\"/></Data><Data property=\"Width\"><Double>{}</Double></Data></AggregatedDataValue></Data>", if dash { "Dash" } else { "Solid" }, dbl(w)));
    }
}

/// A double as DEXPI XML writes it (always with a decimal point).
fn dbl(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = num(v);
    if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
}

/// How a value goes into DEXPI: plain text, a multi-language text, or a physical quantity in a
/// DEXPI unit (SI = value × k + off).
#[derive(Clone, Copy, PartialEq)]
enum A {
    Text,
    Lang,
    Q(&'static str, f64, f64),
}
/// Which DEXPI object holds a value.
#[derive(Clone, Copy, PartialEq)]
enum H {
    Equipment,
    Chamber,
    Component,
    Function,
    System,
    Segment,
}
const BAR_G: A = A::Q("PressureGaugeUnit.Bar", 1e5, 0.0);
const DEG_C: A = A::Q("TemperatureUnit.DegreeCelsius", 1.0, 273.15);
const METRE: A = A::Q("LengthUnit.Metre", 1.0, 0.0);
const KW: A = A::Q("PowerUnit.Kilowatt", 1000.0, 0.0);
const PUMPS: &[&str] = &["CentrifugalPump", "ReciprocatingPump", "RotaryPump", "Pump", "EjectorPump"];
const EXCHANGERS: &[&str] = &["TubularHeatExchanger", "PlateHeatExchanger", "SpiralHeatExchanger", "HeatExchanger"];
/// Our keys carried in the DEXPI 2.0.1 model's own attributes: (key, holder, DEXPI property, how,
/// the DEXPI classes that have it (empty: every class of the holder)). Everything else an object
/// holds travels as a note (`notes`).
const ATTRS: &[(&str, H, &str, A, &[&str])] = &[
    ("service", H::Equipment, "EquipmentDescription", A::Lang, &[]),
    ("tema", H::Equipment, "TemaStandardType", A::Text, &["TubularHeatExchanger"]),
    ("volume", H::Equipment, "NominalCapacityVolume", A::Q("VolumeUnit.MetreCubed", 1.0, 0.0), &["Vessel", "Tank", "PressureVessel"]),
    ("flow", H::Equipment, "DesignVolumeFlowRate", A::Q("VolumeFlowRateUnit.MetreCubedPerHour", 1.0 / 3600.0, 0.0), PUMPS),
    ("head", H::Equipment, "DesignPressureHead", METRE, PUMPS),
    ("power", H::Equipment, "DesignShaftPower", KW, &["CentrifugalPump", "CentrifugalCompressor"]),
    ("power", H::Equipment, "NominalPower", KW, &["Motor"]),
    ("duty", H::Equipment, "DesignHeatFlowRate", KW, EXCHANGERS),
    ("area", H::Equipment, "DesignHeatTransferArea", A::Q("AreaUnit.MetreSquared", 1.0, 0.0), EXCHANGERS),
    ("design_p", H::Chamber, "UpperLimitDesignPressure", BAR_G, &[]),
    ("design_t", H::Chamber, "UpperLimitDesignTemperature", DEG_C, &[]),
    ("material", H::Chamber, "MaterialOfConstructionCode", A::Text, &[]),
    ("diameter", H::Chamber, "InsideDiameter", METRE, &[]),
    ("length_tt", H::Chamber, "Length", METRE, &[]),
    ("pipe_class", H::Component, "PipingClassCode", A::Text, &["~piped"]),
    ("pipe_class", H::Component, "FlowInPipingClassCode", A::Text, &["~safety"]),
    ("set_p", H::Component, "SetPressureHigh", BAR_G, &["~safety"]),
    ("fluid", H::Component, "FluidCode", A::Text, &["~piping"]),
    ("to_text", H::Component, "PipeConnectorDescription", A::Lang, &["~offpage"]),
    ("manufacturer", H::Function, "VendorCompanyName", A::Text, &[]),
    ("fluid", H::System, "FluidCode", A::Text, &[]),
    ("class", H::System, "PipingClassCode", A::Text, &[]),
    ("size", H::System, "NominalDiameterRepresentation", A::Text, &[]),
    ("ins_thk", H::System, "InsulationThickness", A::Q("LengthUnit.Millimetre", 1e-3, 0.0), &[]),
    ("ins_type", H::System, "InsulationType", A::Text, &[]),
    ("tracing", H::System, "HeatTracingTypeRepresentation", A::Text, &[]),
    ("oper_t", H::Segment, "OperatingTemperature", DEG_C, &[]),
];

/// Does a DEXPI class (without its package) have an attribute listed for it in `ATTRS`?
fn has(class: &str, on: &[&str]) -> bool {
    let offpage = class.contains("OffPageConnector");
    let safety = ["Safety", "Breather", "RuptureDisc", "FlameArrestor"].iter().any(|x| class.contains(x));
    let meter = class.contains("FlowMeter") || class.contains("MeasuringElement") || class == "FlowNozzle" || class == "VenturiTube";
    on.is_empty()
        || on.iter().any(|c| match *c {
            "~piping" => !offpage,
            "~safety" => safety,
            "~piped" => !offpage && !safety && !meter,
            "~offpage" => offpage,
            c => c == class,
        })
}

/// A note's classification: our attribute as text, or as a number in SI units.
const NOTE_TEXT: &str = "Datum Schema attribute";
const NOTE_NUM: &str = "Datum Schema attribute (SI)";
/// A system's LineNumber made from its parts (not typed), so it does not come back as typed.
const NOTE_COMPOSED: &str = "Datum Schema composed line number";
/// A signal or measuring line's kind where its class and conveying type do not say it.
const NOTE_KIND: &str = "Datum Schema line kind";
/// On a nozzle: the name its data is under.
const NOTE_NOZZLE: &str = "Datum Schema nozzle";
/// On an object drawn on no sheet: its class.
const NOTE_UNDRAWN: &str = "Datum Schema object not drawn";
/// The system holding the piping components drawn on no sheet.
const NOT_DRAWN_SYSTEM: &str = "PNS_NOTDRAWN";

/// Writes the values of `data` that `holder` carries in the model's attributes for `class`;
/// returns the keys written.
fn model_attrs(w: &mut W, holder: H, class: &str, data: &crate::model::Data) -> Vec<&'static str> {
    let mut done = vec![];
    for (key, h, prop, how, on) in ATTRS {
        if *h != holder || !has(class, on) || done.contains(key) {
            continue;
        }
        let Some(v) = data.get(*key) else { continue };
        match how {
            A::Q(unit, k, off) => match v {
                Val::Num(x) if x.is_finite() => w.quantity(prop, (x - off) / k, unit),
                _ => continue,
            },
            A::Lang if !v.text().trim().is_empty() => w.text(prop, &v.text()),
            A::Text if !v.text().trim().is_empty() => w.string(prop, &v.text()),
            _ => continue,
        }
        done.push(*key);
    }
    done
}

/// The data an object keeps that is not hidden and not in `done`.
fn rest(data: &crate::model::Data, done: &[&str]) -> Vec<(String, Val)> {
    data.iter().filter(|(k, _)| !crate::propagate::hidden(k) && !done.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// What one end of a signal or measuring line is in DEXPI 2.0: an instrumentation function, the
/// actuating function of a valve, a process signal generating function (a source, at a sensing
/// location if it has one) or an actuating electrical function (a target, at a nozzle if it has
/// one). The reader places an end without a location where the line's drawn route ends.
#[derive(Clone, PartialEq)]
enum Sig {
    Pif(u32),
    Act(u32),
    Sense(Option<String>),
    Elec(Option<String>),
}
impl Sig {
    fn source(&self) -> bool {
        !matches!(self, Sig::Elec(_))
    }
    fn target(&self) -> bool {
        !matches!(self, Sig::Sense(_))
    }
}

/// Writes a sheet as a DEXPI 2.0.1 file (DEXPI XML).
pub fn write(p: &Project, sheet: &Sheet) -> String {
    let (w_mm, h_mm) = sheet.dims();
    let mut w = W { s: String::with_capacity(1 << 16), d: 0, notes: vec![] };
    let items: Vec<&Item> = p.items.iter().filter(|i| i.sheet == sheet.id && !i.virt).collect();
    let by_id: HashMap<u32, &Item> = items.iter().map(|i| (i.id, *i)).collect();
    let roles: HashMap<u32, Role> = items.iter().map(|i| (i.id, role(p, i))).collect();
    let classes: HashMap<u32, String> = items.iter().map(|i| (i.id, class2(p, i, roles[&i.id]))).collect();
    let routes = crate::view::routes(p, sheet.id, None);
    // Process ports of a symbol, in order: nozzle k and node k are the k-th.
    let process = |it: &Item| -> Vec<usize> { symbols::get(&it.sym).map(|s| s.ports.iter().enumerate().filter(|(_, q)| !q.signal).map(|(k, _)| k).collect()).unwrap_or_default() };
    let node_of = |it: &Item, port: u8| -> Option<usize> { process(it).iter().position(|k| *k == port as usize) };
    let data_of = |o: u32| p.data_of(o);
    w.line(&format!("<Model name=\"DatumSchema\" uri=\"urn:datum-schema:{}\">", idn(&sheet.number)));
    w.d += 1;
    w.line(&format!("<Import prefix=\"Core\" source=\"{CORE}\"/>"));
    w.line(&format!("<Import prefix=\"Plant\" source=\"{PLANT}\"/>"));
    w.open(None, "Core/EngineeringModel");
    let (y, mo, d, secs) = crate::dexpi::now();
    w.line(&format!("<Data property=\"ExportDateTime\"><DateTime>{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}</DateTime></Data>", secs / 3600, secs / 60 % 60, secs % 60));
    w.string("OriginatingSystemName", "Datum Schema");
    w.string("OriginatingSystemVendorName", "Datum");
    w.string("OriginatingSystemVersion", env!("CARGO_PKG_VERSION"));
    w.comps("ConceptualModel");
    w.open(Some("PlantModel"), "Plant/PlantModel");
    // Equipment, and equipment drawn on no sheet (no shape; its class in a note).
    let undrawn = crate::dexpi::undrawn(p, sheet);
    let of_role = |r: Role| -> Vec<&Obj> { undrawn.iter().filter(|x| x.1 == r).map(|x| x.0).collect() };
    let mut eq: Vec<(String, &Obj, Option<&Item>, String)> = items.iter().filter(|i| roles[&i.id] == Role::Equipment).filter_map(|i| Some((i.id.to_string(), p.obj(i.obj)?, Some(*i), classes[&i.id].clone()))).collect();
    eq.extend(of_role(Role::Equipment).into_iter().map(|o| (format!("O{}", o.id), o, None, class2(p, &ghost(o), Role::Equipment))));
    if !eq.is_empty() {
        w.comps("TaggedPlantItems");
        for (id, o, it, cls) in &eq {
            let class = cls.rsplit('.').next().unwrap_or("").to_string();
            w.open(Some(&format!("E{id}")), cls);
            let d = data_of(o.id);
            let mut done = vec![];
            if ATTRS.iter().any(|a| a.1 == H::Chamber && d.contains_key(a.0)) {
                w.comps("Chambers");
                w.open(Some(&format!("E{id}_CH")), "Plant/ProcessEquipment.Chamber");
                done = model_attrs(&mut w, H::Chamber, &class, d);
                w.close();
                w.end_comps();
            }
            done.extend(model_attrs(&mut w, H::Equipment, &class, d));
            // Nozzles: (sub tag, the name its data is under). A drawn item's are its symbol's
            // process connections; an undrawn one's those its data names.
            let nz: Vec<(String, Option<String>)> = match it {
                Some(it) => {
                    let sym = symbols::get(&it.sym);
                    let ports: Vec<(usize, &str)> = process(it).into_iter().map(|k| (k, sym.and_then(|s| s.ports.get(k)).map_or("", |q| q.name))).collect();
                    let names = crate::nozzles::matched(d, &ports);
                    ports.iter().zip(names).enumerate().map(|(k, ((_, n), m))| (format!("N{} {n}", k + 1), m)).collect()
                }
                None => crate::nozzles::names(d).into_iter().map(|n| (n.clone(), Some(n))).collect(),
            };
            let mut on_nozzles: Vec<String> = vec![];
            if !nz.is_empty() {
                w.comps("Nozzles");
                for (k, (sub, name)) in nz.iter().enumerate() {
                    let f = name.as_ref().map(|n| crate::nozzles::fields(d, n)).unwrap_or_default();
                    // Size and rating in the model's own attributes (as text), the rest as notes.
                    let text = |x: &str| f.iter().find(|y| y.0 == x).and_then(|y| match &y.1 { Val::Text(t) if !t.trim().is_empty() => Some(t.clone()), _ => None });
                    let (size, rating) = (text("size"), text("rating"));
                    w.open(Some(&format!("N{id}_{k}")), "Plant/ProcessEquipment.ProcessNozzle");
                    w.comps("Nodes");
                    w.open(Some(&format!("ND{id}_{k}")), "Plant/Piping.PipingNode");
                    if let Some(s) = &size {
                        w.string("NominalDiameterRepresentation", s);
                    }
                    w.close();
                    w.end_comps();
                    if let Some(r) = &rating {
                        w.string("NominalPressureRepresentation", r);
                    }
                    w.string("SubTagName", sub);
                    if let Some(n) = name.as_ref().filter(|_| !f.is_empty()) {
                        let mut more = vec![(NOTE_NOZZLE.to_string(), Val::Text(n.clone()))];
                        for (fl, v) in &f {
                            let key = format!("nz.{n}.{fl}");
                            on_nozzles.push(key.clone());
                            if !(*fl == "size" && size.is_some() || *fl == "rating" && rating.is_some()) {
                                more.push((key, v.clone()));
                            }
                        }
                        w.note_refs(more);
                    }
                    w.close();
                }
                w.end_comps();
            }
            if !o.tag.is_empty() {
                w.string("TagName", &o.tag);
            }
            let mut more: Vec<(String, Val)> = rest(d, &done).into_iter().filter(|(k, _)| !on_nozzles.contains(k)).collect();
            if it.is_none() {
                more.push((NOTE_UNDRAWN.into(), Val::Text(o.class.clone())));
            }
            w.note_refs(more);
            w.close();
        }
        w.end_comps();
    }
    // Piping: a system per line-number object, a segment and a pipe per drawn piece; a component
    // sits in the first segment that reaches it; a branch is a tee in the branching segment.
    let lines: Vec<&Line> = p.lines.iter().filter(|l| l.sheet == sheet.id && l.kind.process() && !instrument_connection(p, l)).collect();
    let comp_role = |id: u32| matches!(roles.get(&id), Some(Role::Component | Role::OffPage));
    let mut placed: HashSet<u32> = HashSet::new();
    let mut systems: Vec<u32> = vec![];
    for l in &lines {
        if !systems.contains(&l.obj) {
            systems.push(l.obj);
        }
    }
    // A component: `id` follows C in its ID; drawn on no sheet, its class goes in a note.
    let write_comp = |w: &mut W, it: &Item, id: &str, cls: &str, undrawn: bool| {
        w.open(Some(&format!("C{id}")), cls);
        let d = data_of(it.obj);
        let size = d.get("size").map(Val::text).filter(|s| !s.trim().is_empty());
        let n = process(it).len().max(1);
        w.comps("Nodes");
        for k in 0..n {
            w.open(Some(&format!("CN{id}_{k}")), "Plant/Piping.PipingNode");
            if let Some(s) = &size {
                w.string("NominalDiameterRepresentation", s);
            }
            w.close();
        }
        w.end_comps();
        let class = cls.rsplit('.').next().unwrap_or("");
        let offpage = class.contains("OffPageConnector");
        let mut done = model_attrs(w, H::Component, class, d);
        if size.is_some() {
            done.push("size");
        }
        // An off-page connector's partner: its drawing and number.
        if let Some(other) = Some(it.link).filter(|l| *l != 0 && offpage).and_then(|l| p.item(l)) {
            w.comps("ConnectorReference");
            w.open(None, "Plant/Piping.PipeOffPageConnectorReferenceByNumber");
            w.string("ReferencedConnectorNumber", p.tag_of(other));
            if let Some(s) = p.sheets.iter().find(|s| s.id == other.sheet) {
                w.string("ReferencedDrawingNumber", &s.number);
            }
            w.close();
            w.end_comps();
        }
        let tag = p.obj(it.obj).map(|o| o.tag.clone()).unwrap_or_default();
        if !tag.is_empty() {
            // Safety devices are numbered by position; connectors by their own number.
            let prop = if offpage { "PipeConnectorNumber" } else if ["Safety", "Breather", "RuptureDisc", "FlameArrestor"].iter().any(|x| class.contains(x)) { "PositionNumber" } else { "PipingComponentNumber" };
            w.string(prop, &tag);
        }
        let mut more = rest(d, &done);
        if undrawn {
            more.push((NOTE_UNDRAWN.into(), Val::Text(p.obj(it.obj).map(|o| o.class.clone()).unwrap_or_default())));
        }
        w.note_refs(more);
        w.close();
    };
    let un_comps = of_role(Role::Component);
    // The source or target an end of a pipe names: (item, node).
    let end_ref = |e: &End, l: &Line| -> Option<(String, String)> {
        match e {
            End::Port { item, port } => {
                let it = by_id.get(item)?;
                let k = node_of(it, *port).unwrap_or(0);
                match roles.get(item)? {
                    Role::Equipment => Some((format!("N{}_{k}", it.id), format!("ND{}_{k}", it.id))),
                    Role::Component | Role::OffPage => Some((format!("C{}", it.id), format!("CN{}_{k}", it.id))),
                    _ => None,
                }
            }
            End::Line { .. } => Some((format!("T{}_{}", l.id, if std::ptr::eq(e, &l.a) { 0 } else { 1 }), format!("TN{}_{}", l.id, if std::ptr::eq(e, &l.a) { 0 } else { 1 }))),
            End::Free { .. } => None,
        }
    };
    let mut tees: Vec<(String, [f64; 2])> = vec![];
    if !lines.is_empty() || items.iter().any(|i| comp_role(i.id)) || !un_comps.is_empty() {
        w.comps("PipingNetworkSystems");
        for so in &systems {
            let number = obj_number(p, *so);
            w.open(Some(&format!("PNS{so}")), "Plant/Piping.PipingNetworkSystem");
            let d = data_of(*so);
            let mut done = model_attrs(&mut w, H::System, "", d);
            if !number.is_empty() {
                w.string("LineNumber", &number);
            }
            done.push("number");
            let mut more = rest(d, &done);
            if let Some(n) = d.get("number") {
                more.push(("number".into(), n.clone()));
            } else if !number.is_empty() {
                more.push((NOTE_COMPOSED.into(), Val::Text(number.clone())));
            }
            w.note_refs(more);
            w.comps("Segments");
            for l in lines.iter().filter(|l| l.obj == *so) {
                w.open(Some(&format!("SEG{}", l.id)), "Plant/Piping.PipingNetworkSegment");
                // The items: components first reached here, and a tee at each branching end.
                let mut its: Vec<&Item> = vec![];
                for e in [&l.a, &l.b] {
                    if let End::Port { item, .. } = e {
                        if let Some(it) = by_id.get(item).filter(|_| comp_role(*item)) {
                            if placed.insert(it.id) {
                                its.push(it);
                            }
                        }
                    }
                }
                let branch: Vec<(usize, [f64; 2])> = [&l.a, &l.b].iter().enumerate().filter_map(|(k, e)| match e { End::Line { x, y, .. } => Some((k, [*x, *y])), _ => None }).collect();
                if !its.is_empty() || !branch.is_empty() {
                    w.comps("Items");
                    for it in its {
                        write_comp(&mut w, it, &it.id.to_string(), &classes[&it.id], false);
                    }
                    for (k, at) in &branch {
                        let id = format!("T{}_{k}", l.id);
                        w.open(Some(&id), "Plant/Piping.PipeTee");
                        w.comps("Nodes");
                        for n in 0..3 {
                            w.open(Some(&if n == 0 { format!("TN{}_{k}", l.id) } else { format!("TN{}_{k}_{n}", l.id) }), "Plant/Piping.PipingNode");
                            w.close();
                        }
                        w.end_comps();
                        w.close();
                        tees.push((id, *at));
                    }
                    w.end_comps();
                }
                let (a, b) = (end_ref(&l.a, l), end_ref(&l.b, l));
                w.comps("Connections");
                w.open(Some(&format!("PIPE{}", l.id)), "Plant/Piping.Pipe");
                if let Some((i, n)) = &a {
                    w.refs("SourceItem", std::slice::from_ref(i));
                    w.refs("SourceNode", std::slice::from_ref(n));
                }
                if let Some((i, n)) = &b {
                    w.refs("TargetItem", std::slice::from_ref(i));
                    w.refs("TargetNode", std::slice::from_ref(n));
                }
                w.close();
                w.end_comps();
                if l.flip {
                    w.enumv("FlowDirection", "Plant/Enumerations.PipingNetworkSegmentFlowClassification.FlowAgainstTheDirectionOfTheSegment");
                }
                model_attrs(&mut w, H::Segment, "", d);
                w.string("SegmentNumber", &format!("{}{}", kind_mark(l.kind), l.id));
                w.close();
            }
            w.end_comps();
            w.close();
        }
        // Components no pipe reaches: a system of their own, so they are not lost.
        let loose: Vec<&&Item> = items.iter().filter(|i| comp_role(i.id) && !placed.contains(&i.id)).collect();
        if !loose.is_empty() {
            w.open(Some("PNS_LOOSE"), "Plant/Piping.PipingNetworkSystem");
            w.comps("Segments");
            w.open(Some("SEG_LOOSE"), "Plant/Piping.PipingNetworkSegment");
            w.comps("Items");
            for it in loose {
                write_comp(&mut w, it, &it.id.to_string(), &classes[&it.id], false);
            }
            w.end_comps();
            w.close();
            w.end_comps();
            w.close();
        }
        if !un_comps.is_empty() {
            w.open(Some(NOT_DRAWN_SYSTEM), "Plant/Piping.PipingNetworkSystem");
            w.comps("Segments");
            w.open(Some("SEG_NOTDRAWN"), "Plant/Piping.PipingNetworkSegment");
            w.comps("Items");
            for o in &un_comps {
                let g = ghost(o);
                write_comp(&mut w, &g, &format!("O{}", o.id), &class2(p, &g, Role::Component), true);
            }
            w.end_comps();
            w.close();
            w.end_comps();
            w.close();
        }
        w.end_comps();
    }
    // Every other line (signal lines, and process lines to instruments) is a signal conveying
    // function held by an instrumentation function: one at either end, else one at an end of a
    // line it joins, else the sheet's first. Each end is what `Sig` says.
    let inst: Vec<u32> = items.iter().filter(|i| roles[&i.id] == Role::Instrument).map(|i| i.id).collect();
    let others: Vec<&Line> = p.lines.iter().filter(|l| l.sheet == sheet.id && !(l.kind.process() && !instrument_connection(p, l))).collect();
    let inst_at = |l: &Line| [&l.a, &l.b].iter().find_map(|e| e.item().map(|x| x.0).filter(|i| inst.contains(i)));
    let pipe_ids: HashSet<u32> = lines.iter().map(|l| l.id).collect();
    let sig_of = |e: &End, l: &Line| -> Sig {
        match e {
            End::Port { item, port } => {
                let Some(it) = by_id.get(item) else { return Sig::Sense(None) };
                let signal_port = symbols::get(&it.sym).and_then(|s| s.ports.get(*port as usize)).is_some_and(|q| q.signal);
                match roles[item] {
                    Role::Instrument => Sig::Pif(*item),
                    Role::Component if operated(&classes[item]) && (signal_port || !l.kind.process()) => Sig::Act(*item),
                    Role::Equipment if l.kind.process() => Sig::Sense(None),
                    Role::Equipment => Sig::Elec(node_of(it, *port).map(|k| format!("N{item}_{k}"))),
                    Role::Component | Role::OffPage => Sig::Sense(Some(format!("C{item}"))),
                    Role::Skip => Sig::Sense(None),
                }
            }
            End::Line { line, .. } if pipe_ids.contains(line) => Sig::Sense(Some(format!("SEG{line}"))),
            _ => Sig::Sense(None),
        }
    };
    // Per holder: actuating functions (id, valve), actuating electrical functions (id, nozzle),
    // signal generating functions (id, location), signal conveying functions (line, source, target).
    type Held = (Vec<(String, u32)>, Vec<(String, Option<String>)>, Vec<(String, Option<String>)>, Vec<(u32, String, String)>);
    let mut held: HashMap<u32, Held> = HashMap::new();
    let mut actuated: Vec<u32> = vec![];
    let mut signals: Vec<u32> = vec![];
    for l in &others {
        let joined = |e: &End| match e { End::Line { line, .. } => p.line(*line).and_then(inst_at), _ => None };
        let near = || others.iter().filter(|o| [&o.a, &o.b].iter().any(|e| matches!(e, End::Line { line, .. } if *line == l.id))).find_map(|o| inst_at(o));
        let Some(h) = inst_at(l).or_else(|| joined(&l.a)).or_else(|| joined(&l.b)).or_else(near).or_else(|| inst.first().copied()) else { continue };
        let (mut a, mut b) = (sig_of(&l.a, l), sig_of(&l.b, l));
        if usize::from(b.source()) + usize::from(a.target()) > usize::from(a.source()) + usize::from(b.target()) {
            std::mem::swap(&mut a, &mut b);
        }
        // Source and target the model allows; the reader finds the end by the route.
        if !a.source() {
            a = Sig::Sense(None);
        }
        if !b.target() {
            b = Sig::Elec(None);
        }
        let e = held.entry(h).or_default();
        let mut name = |s: &Sig, k: usize, e: &mut Held| -> String {
            match s {
                Sig::Pif(i) => format!("PIF{i}"),
                Sig::Act(v) => {
                    actuated.push(*v);
                    e.0.push((format!("AF{}_{k}", l.id), *v));
                    format!("AF{}_{k}", l.id)
                }
                Sig::Elec(n) => {
                    e.1.push((format!("AEF{}_{k}", l.id), n.clone()));
                    format!("AEF{}_{k}", l.id)
                }
                Sig::Sense(n) => {
                    e.2.push((format!("PSGF{}_{k}", l.id), n.clone()));
                    format!("PSGF{}_{k}", l.id)
                }
            }
        };
        let (s, t) = (name(&a, 0, e), name(&b, 1, e));
        e.3.push((l.id, s, t));
        signals.push(l.id);
    }
    let un_inst = of_role(Role::Instrument);
    if !inst.is_empty() || !un_inst.is_empty() {
        w.comps("ProcessInstrumentationFunctions");
        for id in &inst {
            let it = by_id[id];
            let tag = p.obj(it.obj).map(|o| o.tag.clone()).unwrap_or_default();
            let (letters, n) = crate::dexpi::instrument_parts(&tag);
            w.open(Some(&format!("PIF{id}")), "Plant/Instrumentation.ProcessInstrumentationFunction");
            let (afs, aefs, psgf, scf) = held.remove(id).unwrap_or_default();
            if !afs.is_empty() {
                w.comps("ActuatingFunctions");
                for (af, v) in &afs {
                    w.open(Some(af), "Plant/Instrumentation.ActuatingFunction");
                    w.refs("Systems", &[format!("AS{v}")]);
                    w.close();
                }
                w.end_comps();
            }
            if !aefs.is_empty() {
                w.comps("ActuatingElectricalFunctions");
                for (f, at) in &aefs {
                    w.open(Some(f), "Plant/Instrumentation.ActuatingElectricalFunction");
                    if let Some(n) = at {
                        w.refs("ActuatingElectricalLocation", std::slice::from_ref(n));
                    }
                    w.close();
                }
                w.end_comps();
            }
            w.enumv("Location", &format!("Plant/Enumerations.LocationClassification.{}", location_of(it)));
            pif_tag(&mut w, &letters, &n);
            if !psgf.is_empty() {
                w.comps("ProcessSignalGeneratingFunctions");
                for (g, loc) in &psgf {
                    w.open(Some(g), "Plant/Instrumentation.ProcessSignalGeneratingFunction");
                    if let Some(loc) = loc {
                        w.refs("SensingLocation", std::slice::from_ref(loc));
                    }
                    w.close();
                }
                w.end_comps();
            }
            if !scf.is_empty() {
                w.comps("SignalConveyingFunctions");
                for (lid, src, tgt) in &scf {
                    let Some(l) = p.line(*lid) else { continue };
                    let measuring = l.kind.process();
                    w.open(Some(&format!("SCF{lid}")), &format!("Plant/Instrumentation.{}", if measuring { "MeasuringLineFunction" } else { "SignalLineFunction" }));
                    let t = match l.kind { Kind::Electric => Some("Electrical"), Kind::Pneumatic => Some("Pneumatic"), Kind::Capillary => Some("Capillary"), _ => None };
                    if let Some(t) = t {
                        w.enumv("SignalConveyingType", &format!("Plant/Enumerations.SignalConveyingTypeClassification.{t}SignalConveying"));
                    }
                    w.refs("Source", std::slice::from_ref(src));
                    w.refs("Target", std::slice::from_ref(tgt));
                    // The kind where class and type do not tell it, and a measuring line's data.
                    let mut more = if measuring { rest(data_of(l.obj), &[]) } else { vec![] };
                    if (measuring && l.kind != Kind::Minor) || (!measuring && t.is_none()) {
                        more.push((NOTE_KIND.into(), Val::Text(format!("{:?}", l.kind))));
                    }
                    w.note_refs(more);
                    w.close();
                }
                w.end_comps();
            }
            let d = data_of(it.obj);
            let done = model_attrs(&mut w, H::Function, "", d);
            w.note_refs(rest(d, &done));
            w.close();
        }
        for o in &un_inst {
            let (letters, n) = crate::dexpi::instrument_parts(&o.tag);
            w.open(Some(&format!("PIFO{}", o.id)), "Plant/Instrumentation.ProcessInstrumentationFunction");
            w.enumv("Location", &format!("Plant/Enumerations.LocationClassification.{}", location_of(&ghost(o))));
            pif_tag(&mut w, &letters, &n);
            let d = data_of(o.id);
            let done = model_attrs(&mut w, H::Function, "", d);
            let mut more = rest(d, &done);
            more.push((NOTE_UNDRAWN.into(), Val::Text(o.class.clone())));
            w.note_refs(more);
            w.close();
        }
        w.end_comps();
    }
    actuated.sort_unstable();
    actuated.dedup();
    if !actuated.is_empty() {
        w.comps("ActuatingSystems");
        for v in &actuated {
            w.open(Some(&format!("AS{v}")), "Plant/Instrumentation.ActuatingSystem");
            w.comps("ControlledActuator");
            w.open(Some(&format!("ACT{v}")), "Plant/Instrumentation.ControlledActuator");
            w.close();
            w.end_comps();
            w.comps("OperatedValveReference");
            w.open(None, "Plant/Instrumentation.OperatedValveReference");
            w.refs("Valve", &[format!("C{v}")]);
            w.close();
            w.end_comps();
            w.close();
        }
        w.end_comps();
    }
    // The notes: our attributes the model has no place for.
    let notes = std::mem::take(&mut w.notes);
    if !notes.is_empty() {
        w.comps("Notes");
        for (k, (key, v)) in notes.iter().enumerate() {
            w.open(Some(&format!("NT{k}")), "Core/Note");
            let (class, id) = match key.as_str() {
                NOTE_COMPOSED | NOTE_KIND | NOTE_NOZZLE | NOTE_UNDRAWN => (key.as_str(), None),
                _ => (if matches!(v, Val::Num(_)) { NOTE_NUM } else { NOTE_TEXT }, Some(key)),
            };
            if let Some(id) = id {
                w.string("LocalNoteIdentifier", id);
            }
            w.string("NoteClassification", class);
            // Full precision: SI values can be small.
            w.text("NoteText", &match v { Val::Num(x) => x.to_string(), Val::Text(t) => t.clone() });
            w.close();
        }
        w.end_comps();
    }
    w.close();
    w.end_comps();
    // The drawing: our symbols as shapes, each item's shape placed, each pipe's route.
    let mut used: Vec<String> = items.iter().filter(|i| roles[&i.id] != Role::Skip).map(|i| i.sym.clone()).collect();
    used.sort();
    used.dedup();
    w.comps("ShapeCatalogues");
    w.open(Some("Shapes"), "Core/Diagram.ShapeCatalogue");
    w.string("Name", "Datum Schema");
    w.comps("Shapes");
    for k in used.iter().chain(std::iter::once(&"~tee".to_string())) {
        w.open(Some(&format!("SH_{k}")), "Core/Diagram.Shape");
        w.string("Name", k);
        let prims: Vec<Prim> = if k == "~tee" { vec![Prim::Circle { c: [0.0, 0.0], r: 0.6, fill: true, w: 0.25 }] } else { symbols::get(k).map(|s| symbols::parse(s.draw)).unwrap_or_default() };
        let shown: Vec<&Prim> = prims.iter().filter(|x| !matches!(x, Prim::Text { .. })).collect();
        if !shown.is_empty() {
            w.comps("Primitives");
            for pr in shown {
                prim(&mut w, pr);
            }
            w.end_comps();
        }
        w.string("SymbolRegistrationNumber", &format!("{REG}{k}-A"));
        w.close();
    }
    w.end_comps();
    w.close();
    w.end_comps();
    w.comps("Diagram");
    w.open(Some("Drawing"), "Core/Diagram.Diagram");
    w.line("<Data property=\"BackgroundColor\"><AggregatedDataValue type=\"Core/Diagram.Color\"><Data property=\"B\"><Integer>255</Integer></Data><Data property=\"G\"><Integer>255</Integer></Data><Data property=\"R\"><Integer>255</Integer></Data></AggregatedDataValue></Data>");
    // (An empty sheet has no groups: the schema wants at least one.)
    let groups_at = w.s.len();
    w.comps("Groups");
    let first_group = w.s.len();
    let shape_at = |w: &mut W, represents: &str, sym: &str, at: [f64; 2], rot: f64, mirrored: bool, scale: f64| {
        w.open(None, "Core/Diagram.RepresentationGroup");
        w.comps("Groups");
        w.open(None, "Core/Diagram.Static");
        w.comps("Elements");
        w.open(None, "Core/Diagram.ShapeUsage");
        w.boolean("IsMirrored", mirrored);
        w.at("Position", at);
        w.double("Rotation", rot);
        w.double("ScaleX", scale);
        w.double("ScaleY", scale);
        w.refs("Shape", &[format!("SH_{sym}")]);
        w.close();
        w.end_comps();
        w.close();
        w.end_comps();
        w.refs("Represents", &[represents.to_string()]);
        w.close();
    };
    for it in items.iter().filter(|i| roles[&i.id] != Role::Skip) {
        let id = match roles[&it.id] {
            Role::Equipment => format!("E{}", it.id),
            Role::Instrument => format!("PIF{}", it.id),
            _ => format!("C{}", it.id),
        };
        shape_at(&mut w, &id, &it.sym, [it.x, it.y], f64::from(it.rot % 4) * 90.0, it.flip, it.scale);
    }
    for (id, at) in &tees {
        shape_at(&mut w, id, "~tee", *at, 0.0, false, 1.0);
    }
    // Each pipe's route, and each signal line's (its first point is where the line starts, so a
    // round trip keeps each end on the same connection).
    let pipe_ids: Vec<(u32, String, f64)> = lines.iter().map(|l| (l.id, format!("PIPE{}", l.id), if l.kind == Kind::Major { 0.5 } else { 0.35 })).chain(signals.iter().map(|s| (*s, format!("SCF{s}"), 0.25))).collect();
    for (lid, rep, width) in &pipe_ids {
        let path = routes.get(lid).cloned().unwrap_or_default();
        if path.len() < 2 {
            continue;
        }
        w.open(None, "Core/Diagram.RepresentationGroup");
        w.comps("Groups");
        w.open(None, "Core/Diagram.Static");
        w.comps("Elements");
        w.open(None, "Core/Diagram.PolyLine");
        w.points("Points", &path);
        w.stroke(*width, rep.starts_with("SCF"));
        w.close();
        w.end_comps();
        w.close();
        w.end_comps();
        w.refs("Represents", std::slice::from_ref(rep));
        w.close();
    }
    if w.s.len() == first_group {
        w.s.truncate(groups_at);
        w.d -= 1;
    } else {
        w.end_comps();
    }
    w.double("MaxX", w_mm);
    w.double("MaxY", h_mm);
    w.double("MinX", 0.0);
    w.double("MinY", 0.0);
    w.string("Name", &sheet.number);
    w.refs("Represents", &["PlantModel".to_string()]);
    w.close();
    w.end_comps();
    w.close();
    w.d -= 1;
    w.line("</Model>");
    w.s
}

/// An instrumentation function's category, number and functions from its tag's letters and number.
fn pif_tag(w: &mut W, letters: &str, n: &str) {
    let cat: String = letters.chars().take(1).collect();
    let funcs: String = letters.chars().skip(1).collect();
    if !cat.is_empty() {
        w.string("ProcessInstrumentationFunctionCategory", &cat);
    }
    if !n.is_empty() {
        w.string("ProcessInstrumentationFunctionNumber", n);
    }
    if !funcs.is_empty() {
        w.string("ProcessInstrumentationFunctions", &funcs);
    }
}

/// A letter for the kind of line in its segment number, so a round trip keeps it.
fn kind_mark(k: Kind) -> &'static str {
    match k {
        Kind::Minor => "m",
        Kind::Utility => "u",
        _ => "S",
    }
}

/// One drawing primitive of a symbol as a DEXPI shape primitive.
fn prim(w: &mut W, pr: &Prim) {
    match pr {
        Prim::Poly { pts, closed, fill, dash, w: sw } => {
            if *closed && pts.len() >= 3 {
                w.open(None, "Core/Diagram.Polygon");
                w.enumv("FillStyle", if *fill { "Core/Diagram.FillStyle.Solid" } else { "Core/Diagram.FillStyle.Transparent" });
                w.points("Points", pts);
                w.stroke(*sw, *dash);
                w.close();
            } else if pts.len() >= 2 {
                w.open(None, "Core/Diagram.PolyLine");
                w.points("Points", pts);
                w.stroke(*sw, *dash);
                w.close();
            }
        }
        Prim::Circle { c, r, fill, w: sw } => {
            w.open(None, "Core/Diagram.Ellipse");
            w.at("Center", *c);
            w.enumv("FillStyle", if *fill { "Core/Diagram.FillStyle.Solid" } else { "Core/Diagram.FillStyle.Transparent" });
            w.double("HorizontalSemiAxis", *r);
            w.double("Rotation", 0.0);
            w.stroke(*sw, false);
            w.double("VerticalSemiAxis", *r);
            w.close();
        }
        Prim::Arc { c, r, a0, a1, w: sw } => {
            w.open(None, "Core/Diagram.EllipseArc");
            w.at("Center", *c);
            w.double("EndAngle", *a1);
            w.double("HorizontalSemiAxis", *r);
            w.double("Rotation", 0.0);
            w.double("StartAngle", *a0);
            w.stroke(*sw, false);
            w.double("VerticalSemiAxis", *r);
            w.close();
        }
        Prim::Text { .. } => {}
    }
}

// ---------------------------------------------------------------- reading

#[derive(Default, Debug)]
struct El {
    name: String,
    attrs: Vec<(String, String)>,
    kids: Vec<El>,
    text: String,
}
impl El {
    fn a(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|x| x.0 == k).map(|x| x.1.as_str())
    }
    fn ty(&self) -> &str {
        self.a("type").unwrap_or("")
    }
    /// The class name after its package: "Plant/Piping.GlobeValve" → "GlobeValve".
    fn class(&self) -> &str {
        self.ty().rsplit(['.', '/']).next().unwrap_or("")
    }
    /// The objects in one of its composition properties.
    fn comps<'a>(&'a self, prop: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.kids.iter().filter(move |k| k.name == "Components" && k.a("property") == Some(prop)).flat_map(|k| k.kids.iter().filter(|o| o.name == "Object"))
    }
    fn data(&self, prop: &str) -> Option<&El> {
        self.kids.iter().find(|k| k.name == "Data" && k.a("property") == Some(prop))
    }
    /// The IDs one of its reference properties names (without the #).
    fn refs(&self, prop: &str) -> Vec<String> {
        self.kids.iter().filter(|k| k.name == "References" && k.a("property") == Some(prop)).flat_map(|k| k.a("objects").unwrap_or("").split_whitespace().filter_map(|r| r.strip_prefix('#')).map(str::to_string).collect::<Vec<_>>()).collect()
    }
    /// A data value as text: a string, number or boolean, an enumeration's last name, a
    /// multi-language string's first value.
    fn val(&self, prop: &str) -> Option<String> {
        let d = self.data(prop)?;
        scalar(d)
    }
    fn f(&self, prop: &str) -> Option<f64> {
        self.val(prop).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
    }
    /// A physical quantity: (value, unit's name).
    fn quantity(&self, prop: &str) -> Option<(f64, String)> {
        let a = self.data(prop)?.kids.iter().find(|k| k.name == "AggregatedDataValue")?;
        let v = a.data("Value").and_then(scalar)?.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
        let u = a.data("Unit").and_then(|u| u.kids.first()).and_then(|r| r.a("data")).unwrap_or("").rsplit('.').next().unwrap_or("").to_string();
        Some((v, u))
    }
    fn point(&self, prop: &str) -> Option<[f64; 2]> {
        let a = self.data(prop)?.kids.iter().find(|k| k.name == "AggregatedDataValue")?;
        Some([a.data("X").and_then(scalar)?.parse().ok()?, a.data("Y").and_then(scalar)?.parse().ok()?]).filter(|p: &[f64; 2]| p[0].is_finite() && p[1].is_finite())
    }
    fn points(&self, prop: &str) -> Vec<[f64; 2]> {
        let Some(d) = self.data(prop) else { return vec![] };
        d.kids.iter().filter(|k| k.name == "AggregatedDataValue").filter_map(|a| Some([a.data("X").and_then(scalar)?.parse::<f64>().ok()?, a.data("Y").and_then(scalar)?.parse::<f64>().ok()?])).filter(|p| p[0].is_finite() && p[1].is_finite()).collect()
    }
    fn walk<'a>(&'a self, out: &mut Vec<&'a El>) {
        for k in &self.kids {
            if k.name == "Object" {
                out.push(k);
            }
            k.walk(out);
        }
    }
}

fn scalar(d: &El) -> Option<String> {
    let k = d.kids.first()?;
    match k.name.as_str() {
        "String" | "Double" | "Integer" | "Boolean" | "DateTime" => Some(k.text.clone()),
        "DataReference" => k.a("data").map(|x| x.rsplit('.').next().unwrap_or("").to_string()),
        "AggregatedDataValue" => k.data("SingleLanguageStrings").and_then(|s| s.kids.first()).and_then(|s| s.data("Value")).and_then(scalar),
        _ => None,
    }
}

const MAX_ELEMENTS: usize = 600_000;

fn parse(text: &str) -> Result<El, String> {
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
            el.attrs.push((a.key.0.to_string(), crate::clip(&v, 4000)));
        }
        Ok(el)
    };
    loop {
        match r.read_event().map_err(|e| bad(e.to_string()))? {
            Event::Start(e) => {
                count += 1;
                if count > MAX_ELEMENTS || stack.len() > 300 {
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
            Event::Text(t) => {
                if let Some(top) = stack.last_mut().filter(|t| t.text.len() < 4000) {
                    top.text.push_str(&t.xml_content(quick_xml::XmlVersion::Implicit1_0));
                }
            }
            // An entity or character reference in text: &amp; &#38; &#x26;…
            Event::GeneralRef(r) => {
                if let Some(top) = stack.last_mut().filter(|t| t.text.len() < 4000) {
                    let name = r.xml_content(quick_xml::XmlVersion::Implicit1_0);
                    let c = match name.as_ref() {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        n => n.strip_prefix("#x").or_else(|| n.strip_prefix("#X")).map(|h| u32::from_str_radix(h, 16)).or_else(|| n.strip_prefix('#').map(|d| d.parse::<u32>())).and_then(|v| v.ok()).and_then(char::from_u32),
                    };
                    if let Some(c) = c.filter(|c| !c.is_control() || *c == '\t') {
                        top.text.push(c);
                    }
                }
            }
            Event::End(_) => {
                let mut el = stack.pop().ok_or_else(|| bad("an unmatched end tag".into()))?;
                el.text = el.text.trim().to_string();
                stack.last_mut().ok_or_else(|| bad("an unmatched end tag".into()))?.kids.push(el);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if stack.len() != 1 {
        return Err(bad("an element is not closed".into()));
    }
    stack.pop().expect("the document").kids.into_iter().find(|k| k.name == "Model").ok_or_else(|| "This XML file is not a DEXPI 2.0 model (it has no Model).".to_string())
}

/// Is this text a DEXPI 2.0 file (rather than a DEXPI 1.x Proteus file)?
pub fn is_dexpi2(text: &str) -> bool {
    let head: String = text.chars().take(4000).collect();
    head.contains("<Model") && !head.contains("<PlantModel")
}

/// Our symbol for a DEXPI 2.0 class we know by another name.
fn symbol2(class: &str) -> Option<&'static str> {
    Some(match class {
        "TubularHeatExchanger" | "HeatExchanger" => "hx_fixed",
        "Chimney" => "stack",
        "Truck" => "tank_truck",
        "EjectorPump" | "AirEjector" => "ejector",
        "MechanicalSeparator" => "cyclone",
        "GravitationalSeparator" | "ScrubbingSeparator" => "separator",
        "Boiler" | "SteamGenerator" => "boiler",
        "Turbine" => "turbine",
        "Pump" => "pump_cent",
        "Compressor" => "comp_cent",
        "Heater" => "fired_heater",
        "Mixer" | "RotaryMixer" => "agitator",
        "AxialBlower" | "CentrifugalBlower" | "AxialFan" | "RadialFan" => "fan",
        "GlobeCheckValve" => "stop_check",
        "StraightwayValve" => "gate",
        "Funnel" => "tundish",
        "InLineMixer" => "static_mixer",
        "PipeCoupling" | "ClampedFlangeCoupling" => "union",
        "FlangedConnection" => "flange",
        "VentLine" => "vent",
        "Sensorwell" => "thermowell",
        "VenturiTube" => "venturi",
        "FlowNozzle" => "flow_nozzle",
        "ElectromagneticFlowMeter" => "magmeter",
        "TurbineFlowMeter" => "turbine_meter",
        "PositiveDisplacementFlowMeter" => "pd_meter",
        "VariableAreaFlowMeter" => "rotameter",
        "MassFlowMeasuringElement" => "coriolis",
        "VolumeFlowMeasuringElement" | "InlineMeasuringElement" => "orifice",
        "PipeFlangeSpacer" => "spacer",
        "PipeFlangeSpade" => "blind",
        "IlluminatedSightGlass" => "sight_glass",
        _ => return crate::dexpi::dexpi_symbol(class).flatten(),
    })
}

/// A value in a DEXPI unit to SI (Pa from a gauge pressure in bar as our pressures are).
fn si(v: f64, unit: &str) -> Option<f64> {
    Some(match unit {
        "Metre" | "MetreCubed" | "MetreSquared" | "Watt" | "Pascal" | "Kelvin" | "MetreCubedPerSecond" | "KilogramPerSecond" => v,
        "Millimetre" => v / 1000.0,
        "Centimetre" => v / 100.0,
        "MetreCubedPerHour" => v / 3600.0,
        "MetreCubedPerMinute" => v / 60.0,
        "LitrePerSecond" => v / 1000.0,
        "Kilowatt" => v * 1000.0,
        "Megawatt" => v * 1e6,
        "Bar" => v * 1e5,
        "Kilopascal" => v * 1000.0,
        "Megapascal" => v * 1e6,
        "PoundForcePerInchSquared" => v * 6_894.757_293,
        "DegreeCelsius" => v + 273.15,
        "DegreeFahrenheit" => (v - 32.0) * 5.0 / 9.0 + 273.15,
        "KilogramPerHour" => v / 3600.0,
        _ => return None,
    })
}

/// Values in the model's attributes `holder` carries, read into our keys (the first found for a key).
fn read_attrs(o: &El, holder: H, out: &mut Vec<(String, Val)>) {
    for (key, h, prop, how, _) in ATTRS {
        if *h != holder || out.iter().any(|d| d.0 == *key) {
            continue;
        }
        let v = match how {
            A::Q(..) => o.quantity(prop).map(|(v, u)| si(v, &u).map_or(Val::Text(format!("{v} {u}")), Val::Num)),
            _ => o.val(prop).filter(|s| !s.trim().is_empty()).map(|s| Val::Text(crate::clip(&s, 1000))),
        };
        if let Some(v) = v {
            out.push((key.to_string(), v));
        }
    }
}

/// Our notes, by id: (classification, key, text).
type NoteMap = HashMap<String, (String, String, String)>;

/// The attributes an object's notes hold, and the text of its note of a special classification.
fn read_notes(o: &El, notes: &NoteMap, special: &str) -> (Vec<(String, Val)>, Option<String>) {
    let (mut out, mut sp) = (vec![], None);
    for r in o.refs("ReferencedNotes") {
        let Some((class, key, text)) = notes.get(&r) else { continue };
        match class.as_str() {
            NOTE_TEXT if !key.is_empty() => out.push((crate::clip(key, 100), Val::Text(crate::clip(text, 4000)))),
            NOTE_NUM if !key.is_empty() => out.push((crate::clip(key, 100), text.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map_or(Val::Text(crate::clip(text, 4000)), Val::Num))),
            c if c == special => sp = Some(text.clone()),
            _ => {}
        }
    }
    (out, sp)
}

/// The text of the note of this classification an object refers to.
fn note_of(o: &El, notes: &NoteMap, class: &str) -> Option<String> {
    o.refs("ReferencedNotes").iter().find_map(|r| notes.get(r).filter(|n| n.0 == class).map(|n| n.2.clone()))
}

/// A nozzle's data as its equipment's keys ("nz.<name>.<field>"): size on its node and rating
/// from the model's attributes, the rest from its notes; under the name in its note, else its
/// sub tag, else "N" and its place.
fn nozzle_data(nz: &El, k: usize, notes: &NoteMap) -> Vec<(String, Val)> {
    let (more, name) = read_notes(nz, notes, NOTE_NOZZLE);
    let given = |v: Option<String>| v.filter(|s| !s.trim().is_empty());
    let size = given(nz.comps("Nodes").find_map(|n| n.val("NominalDiameterRepresentation")));
    let f: Vec<(&str, String)> = [("size", size), ("rating", given(nz.val("NominalPressureRepresentation")))].into_iter().filter_map(|(f, v)| Some((f, v?))).collect();
    if f.is_empty() && more.is_empty() {
        return vec![];
    }
    let name = crate::clip(&given(name).or_else(|| given(nz.val("SubTagName"))).unwrap_or_else(|| format!("N{}", k + 1)), 100);
    f.into_iter().map(|(x, v)| (format!("nz.{name}.{x}"), Val::Text(crate::clip(&v, 1000)))).chain(more).collect()
}

/// Puts values into an object's data.
fn put(p: &mut Project, obj: u32, data: Vec<(String, Val)>) {
    if let Some(ob) = p.obj_mut(obj) {
        ob.data.extend(data);
    }
}

/// The distance from a point to a segment.
fn seg_dist(q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (a[0] + t * dx - q[0]).hypot(a[1] + t * dy - q[1])
}

/// Where the drawing shows an object: its point, quarter turns, mirror, scale, and our symbol if
/// the shape is ours.
type Placed = ([f64; 2], u8, bool, f64, Option<String>);

/// Reads a DEXPI 2.0 file into a new project with one sheet; what could not be read exactly, in words.
pub fn read(text: &str) -> Result<(Project, Vec<String>), String> {
    let root = parse(text)?;
    let mut all: Vec<&El> = vec![];
    root.walk(&mut all);
    let em = all.iter().find(|o| o.ty() == "Core/EngineeringModel").ok_or("This XML file is not a DEXPI 2.0 model (it has no engineering model).")?;
    let pm = em.comps("ConceptualModel").find(|o| o.ty() == "Plant/PlantModel").ok_or("This DEXPI file has no plant model.")?;
    let by_id: HashMap<&str, &El> = all.iter().filter_map(|o| o.a("id").map(|i| (i, *o))).collect();
    let mut warn: Vec<String> = vec![];
    let mut p = Project::new();
    let sheet_id = p.sheets[0].id;
    let notes: NoteMap = pm.comps("Notes").filter_map(|n| Some((n.a("id")?.to_string(), (n.val("NoteClassification").unwrap_or_default(), n.val("LocalNoteIdentifier").unwrap_or_default(), n.val("NoteText").unwrap_or_default())))).collect();
    // The drawing: where each object is, its turn and mirror, our symbol if the shape is ours,
    // and each pipe's route.
    let diagram = em.comps("Diagram").next();
    let mut place_of: HashMap<String, Placed> = HashMap::new();
    let mut route_of: HashMap<String, Vec<[f64; 2]>> = HashMap::new();
    let (mut ext_w, mut ext_h) = (0.0f64, 0.0f64);
    if let Some(d) = diagram {
        if let Some(n) = d.val("Name").filter(|n| !n.trim().is_empty()) {
            p.sheets[0].number = crate::clip(&n, 60);
        }
        ext_w = d.f("MaxX").unwrap_or(0.0) - d.f("MinX").unwrap_or(0.0);
        ext_h = d.f("MaxY").unwrap_or(0.0) - d.f("MinY").unwrap_or(0.0);
        let mut groups: Vec<&El> = vec![];
        d.walk(&mut groups);
        for g in groups.iter().filter(|g| g.class() == "RepresentationGroup") {
            let Some(target) = g.refs("Represents").into_iter().next() else { continue };
            let mut inner: Vec<&El> = vec![];
            g.walk(&mut inner);
            if let Some(su) = inner.iter().find(|e| e.class() == "ShapeUsage") {
                let Some(at) = su.point("Position") else { continue };
                let rot = ((su.f("Rotation").unwrap_or(0.0) / 90.0).round().rem_euclid(4.0)) as u8;
                let flip = su.val("IsMirrored").is_some_and(|v| v == "true");
                let scale = su.f("ScaleX").filter(|s| *s > 0.05 && *s < 20.0).unwrap_or(1.0);
                let ours = su.refs("Shape").first().and_then(|s| by_id.get(s.as_str())).and_then(|s| s.val("SymbolRegistrationNumber")).and_then(|r| r.strip_prefix(REG).map(|x| x.trim_end_matches("-A").to_string()));
                place_of.entry(target).or_insert((at, rot, flip, scale, ours));
            } else if let Some(pl) = inner.iter().find(|e| matches!(e.class(), "PolyLine" | "ConnectorLine")) {
                let pts = pl.points(if pl.class() == "PolyLine" { "Points" } else { "InnerPoints" });
                if pts.len() >= 2 {
                    route_of.entry(target).or_insert(pts);
                }
            }
        }
    }
    let size = crate::model::SIZES.iter().find(|s| (s.1 - ext_w).abs() < 2.0 && (s.2 - ext_h).abs() < 2.0).or_else(|| crate::model::SIZES.iter().filter(|s| s.1 >= ext_w && s.2 >= ext_h).min_by(|a, b| (a.1 * a.2).total_cmp(&(b.1 * b.2))));
    if let Some(s) = size {
        p.sheets[0].size = s.0.to_string();
    } else if ext_w > 0.0 {
        p.sheets[0].size = "A1".into();
    }
    let (sw, sh) = p.sheets[0].dims();
    let fit = if ext_w > 1.0 && ext_h > 1.0 { (sw / ext_w).min(sh / ext_h).min(1.0) } else { 1.0 };
    let mut grid = 0usize;
    let mut items: HashMap<String, u32> = HashMap::new();
    // Nodes and nozzles → (item, process connection).
    let mut node_at: HashMap<String, (u32, usize)> = HashMap::new();
    let mut unknown: Vec<String> = vec![];
    let mut add = |p: &mut Project, o: &El, sym: String, class: &str, tag: &str, unknown_class: Option<&str>| -> u32 {
        let id_s = o.a("id").unwrap_or("").to_string();
        let (at, rot, flip, scale, _) = place_of.get(&id_s).cloned().unwrap_or_else(|| {
            grid += 1;
            ([30.0 + (grid % 10) as f64 * 35.0, 30.0 + (grid / 10) as f64 * 35.0], 0, false, 1.0, None)
        });
        let obj = p.new_obj(class, tag);
        if let Some(c) = unknown_class {
            if let Some(ob) = p.obj_mut(obj) {
                ob.data.insert("dexpi_class".into(), Val::Text(c.to_string()));
            }
        }
        let id = p.id();
        p.items.push(Item { id, sheet: sheet_id, sym, x: at[0] * fit, y: at[1] * fit, rot, flip, scale, obj, link: 0, virt: false, base: String::new() });
        id
    };
    let ours = |o: &El| -> Option<String> { o.a("id").and_then(|i| place_of.get(i)).and_then(|x| x.4.clone()).filter(|s| symbols::get(s).is_some()) };
    let pick = |o: &El, fallback: &str| -> (String, Option<String>) {
        if let Some(s) = ours(o) {
            return (s, None);
        }
        let c = o.class();
        if let Some(s) = crate::classes::get(c).and_then(|k| k.symbols.first()) {
            return (s.clone(), None);
        }
        if let Some(s) = symbol2(c) {
            return (s.to_string(), None);
        }
        (fallback.to_string(), Some(c.to_string()))
    };
    let class_of = |sym: &str, dexpi: &str| -> String { if crate::classes::get(dexpi).is_some() { dexpi.to_string() } else { crate::classes::class_name_for(sym) } };
    // A plant object drawn on no sheet: one written so (its class in the note), or, in a file with
    // a drawing, one with no shape that nothing reaches. A file without a drawing is laid out.
    let reached: HashSet<&str> = all
        .iter()
        .flat_map(|o| o.kids.iter().filter(|k| k.name == "References" && !matches!(k.a("property"), Some("ReferencedNotes" | "Represents" | "Shape" | "Chamber"))))
        .flat_map(|k| k.a("objects").unwrap_or("").split_whitespace().filter_map(|r| r.strip_prefix('#')))
        .collect();
    let drawing = !place_of.is_empty();
    let not_drawn = |o: &El| -> Option<String> {
        if let Some(c) = note_of(o, &notes, NOTE_UNDRAWN) {
            return Some(c);
        }
        let mut inner: Vec<&El> = vec![o];
        o.walk(&mut inner);
        let free = !inner.iter().filter_map(|e| e.a("id")).any(|i| reached.contains(i) || place_of.contains_key(i));
        (drawing && free && o.comps("SignalConveyingFunctions").next().is_none()).then(String::new)
    };
    let class_for = |mark: &str, read: String| if mark.trim().is_empty() { read } else { crate::clip(mark, 60) };
    // An undrawn object: its class, tag and a stand-in's class kept.
    let loose_obj = |p: &mut Project, mark: &str, class: String, tag: &str, unk: Option<String>| -> u32 {
        let obj = p.new_obj(&class_for(mark, class), tag);
        if let Some(c) = unk.filter(|_| mark.trim().is_empty()) {
            put(p, obj, vec![("dexpi_class".into(), Val::Text(c))]);
        }
        obj
    };
    // Equipment.
    for o in pm.comps("TaggedPlantItems") {
        let (sym, unk) = pick(o, "vvessel");
        let tag = o.val("TagName").unwrap_or_default();
        let mark = not_drawn(o);
        let (obj, id) = match &mark {
            Some(m) => (loose_obj(&mut p, m, class_of(&sym, o.class()), &tag, unk), None),
            None => {
                if let Some(c) = &unk {
                    unknown.push(c.clone());
                }
                let id = add(&mut p, o, sym.clone(), &class_of(&sym, o.class()), &tag, unk.as_deref());
                if let Some(i) = o.a("id") {
                    items.insert(i.to_string(), id);
                }
                (p.items.last().map(|i| i.obj).unwrap_or(0), Some(id))
            }
        };
        let mut data: Vec<(String, Val)> = vec![];
        if let Some(ch) = o.comps("Chambers").next() {
            read_attrs(ch, H::Chamber, &mut data);
        }
        read_attrs(o, H::Equipment, &mut data);
        data.extend(read_notes(o, &notes, "").0);
        for (k, nz) in o.comps("Nozzles").enumerate() {
            data.extend(nozzle_data(nz, k, &notes));
            let Some(id) = id else { continue };
            if let Some(i) = nz.a("id") {
                node_at.insert(i.to_string(), (id, k));
            }
            for nd in nz.comps("Nodes") {
                if let Some(i) = nd.a("id") {
                    node_at.insert(i.to_string(), (id, k));
                }
            }
        }
        put(&mut p, obj, data);
    }
    // Instrumentation functions.
    let pifs: Vec<&El> = pm.comps("ProcessInstrumentationFunctions").collect();
    for o in &pifs {
        let (c, f, n) = (o.val("ProcessInstrumentationFunctionCategory").unwrap_or_default(), o.val("ProcessInstrumentationFunctions").unwrap_or_default(), o.val("ProcessInstrumentationFunctionNumber").unwrap_or_default());
        let tag = if c.is_empty() && n.is_empty() { String::new() } else { format!("{c}{f}-{n}").trim_end_matches('-').to_string() };
        let fallback = match o.val("Location").as_deref() { Some("CentralLocation") => "inst_panel", Some("ControlPanel") => "inst_aux", _ => "inst_field" };
        let sym = ours(o).unwrap_or_else(|| fallback.to_string());
        let obj = match not_drawn(o) {
            Some(m) => loose_obj(&mut p, &m, crate::classes::class_name_for(&sym), &tag, None),
            None => {
                let id = add(&mut p, o, sym.clone(), &crate::classes::class_name_for(&sym), &tag, None);
                if let Some(i) = o.a("id") {
                    items.insert(i.to_string(), id);
                }
                p.items.last().map_or(0, |i| i.obj)
            }
        };
        let mut data = vec![];
        read_attrs(o, H::Function, &mut data);
        data.extend(read_notes(o, &notes, "").0);
        put(&mut p, obj, data);
    }
    // Piping components (a tee is where lines branch, not a symbol).
    let mut tees: HashSet<String> = HashSet::new();
    let mut tee_point: HashMap<String, [f64; 2]> = HashMap::new();
    let systems: Vec<&El> = pm.comps("PipingNetworkSystems").collect();
    for sys in &systems {
        for seg in sys.comps("Segments") {
            for c in seg.comps("Items") {
                let Some(cid) = c.a("id") else { continue };
                if c.class() == "PipeTee" {
                    tees.insert(cid.to_string());
                    if let Some(x) = place_of.get(cid) {
                        tee_point.insert(cid.to_string(), [x.0[0] * fit, x.0[1] * fit]);
                    }
                    for nd in c.comps("Nodes") {
                        if let Some(i) = nd.a("id") {
                            tees.insert(i.to_string());
                        }
                    }
                    continue;
                }
                let fallback = if c.class().contains("OffPageConnector") { "offpage" } else if c.class().contains("Valve") { "gate" } else { "unknown" };
                let (sym, unk) = pick(c, fallback);
                let tag = c.val("PipingComponentNumber").or_else(|| c.val("PipeConnectorNumber")).or_else(|| c.val("PositionNumber")).unwrap_or_default();
                let obj = match not_drawn(c) {
                    Some(m) => loose_obj(&mut p, &m, class_of(&sym, c.class()), &tag, unk),
                    None => {
                        if let Some(u) = &unk {
                            unknown.push(u.clone());
                        }
                        let id = add(&mut p, c, sym.clone(), &class_of(&sym, c.class()), &tag, unk.as_deref());
                        items.insert(cid.to_string(), id);
                        for (k, nd) in c.comps("Nodes").enumerate() {
                            if let Some(i) = nd.a("id") {
                                node_at.insert(i.to_string(), (id, k));
                            }
                        }
                        p.items.last().map_or(0, |i| i.obj)
                    }
                };
                let mut data = vec![];
                if let Some(s) = c.comps("Nodes").find_map(|n| n.val("NominalDiameterRepresentation")).filter(|s| !s.trim().is_empty()) {
                    data.push(("size".to_string(), Val::Text(crate::clip(&s, 100))));
                }
                read_attrs(c, H::Component, &mut data);
                // A connector's partner, where it says no more.
                if !data.iter().any(|d| d.0 == "to_text") {
                    if let Some(r) = c.comps("ConnectorReference").next() {
                        let t: Vec<String> = ["ReferencedConnectorNumber", "ReferencedDrawingNumber"].iter().filter_map(|k| r.val(k)).filter(|s| !s.trim().is_empty()).collect();
                        if !t.is_empty() {
                            data.push(("to_text".into(), Val::Text(crate::clip(&t.join(" / "), 200))));
                        }
                    }
                }
                data.extend(read_notes(c, &notes, "").0);
                put(&mut p, obj, data);
            }
        }
    }
    // Valves worked by an actuating system need a signal connection: a body gets a diaphragm.
    let mut valve_of_af: HashMap<String, u32> = HashMap::new();
    for asys in pm.comps("ActuatingSystems") {
        let valve = asys.comps("OperatedValveReference").flat_map(|r| r.refs("Valve")).next().and_then(|v| items.get(&v).copied());
        let Some(v) = valve else { continue };
        if let Some(it) = p.items.iter_mut().find(|i| i.id == v) {
            if symbols::BODIES.contains(&it.sym.as_str()) {
                it.sym = format!("{}-diaph", it.sym);
            }
        }
        if let Some(i) = asys.a("id") {
            valve_of_af.insert(i.to_string(), v);
        }
    }
    let snapshot: HashMap<u32, Item> = p.items.iter().map(|i| (i.id, i.clone())).collect();
    let process_port = |item: u32, k: usize| -> Option<u8> {
        let s = symbols::get(&snapshot.get(&item)?.sym)?;
        let pr: Vec<u8> = s.ports.iter().enumerate().filter(|(_, q)| !q.signal).map(|(i, _)| i as u8).collect();
        pr.get(k.min(pr.len().saturating_sub(1))).copied()
    };
    let near_port = |item: u32, q: [f64; 2], signal: Option<bool>| -> Option<u8> {
        let it = snapshot.get(&item)?;
        let s = symbols::get(&it.sym)?;
        let pl = Place::of(it);
        s.ports.iter().enumerate().filter(|(_, x)| signal.is_none_or(|g| x.signal == g)).map(|(k, x)| (k as u8, { let r = pl.pt([x.x, x.y]); (r[0] - q[0]).hypot(r[1] - q[1]) })).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
    };
    // How far an end lies from a point of its drawn route.
    let end_off = |e: &End, q: [f64; 2]| -> f64 {
        match *e {
            End::Port { item, port } => snapshot.get(&item).and_then(|it| symbols::get(&it.sym).and_then(|s| s.ports.get(port as usize)).map(|x| Place::of(it).pt([x.x, x.y]))).map_or(f64::MAX / 4.0, |r| (r[0] - q[0]).hypot(r[1] - q[1])),
            End::Line { x, y, .. } | End::Free { x, y } => (x - q[0]).hypot(y - q[1]),
        }
    };
    // Pipes: one line each, of its system's line-number object.
    let mut tee_host: HashMap<String, u32> = HashMap::new();
    let mut tee_lines: Vec<(u32, bool, String)> = vec![];
    let mut seg_line: HashMap<String, u32> = HashMap::new();
    // Each line's drawn route, so a signal line's free end on another line joins it.
    let mut drawn: Vec<(u32, Vec<[f64; 2]>)> = vec![];
    for sys in systems.iter().filter(|s| s.a("id") != Some(NOT_DRAWN_SYSTEM)) {
        let obj = p.new_obj(crate::model::LINE_CLASS, "");
        let mut d: Vec<(String, Val)> = vec![];
        read_attrs(sys, H::System, &mut d);
        if let Some(seg) = sys.comps("Segments").next() {
            read_attrs(seg, H::Segment, &mut d);
        }
        let (more, composed) = read_notes(sys, &notes, NOTE_COMPOSED);
        // A number made from its parts comes back as its parts.
        if let Some(n) = sys.val("LineNumber").filter(|v| !v.trim().is_empty() && composed.is_none()) {
            d.push(("number".into(), Val::Text(crate::clip(&n, 200))));
        }
        d.extend(more);
        put(&mut p, obj, d);
        for seg in sys.comps("Segments") {
            let kind = match seg.val("SegmentNumber").and_then(|s| s.chars().next()) { Some('m') => Kind::Minor, Some('u') => Kind::Utility, _ => Kind::Major };
            let flip = seg.val("FlowDirection").is_some_and(|f| f.contains("Against"));
            for pipe in seg.comps("Connections") {
                let route = pipe.a("id").and_then(|i| route_of.get(i)).cloned().unwrap_or_default();
                let (qa, qb) = (route.first().map(|q| [q[0] * fit, q[1] * fit]).unwrap_or([0.0, 0.0]), route.last().map(|q| [q[0] * fit, q[1] * fit]).unwrap_or([0.0, 0.0]));
                let id = p.id();
                let end = |item: Option<String>, node: Option<String>, q: [f64; 2], first: bool, tee_lines: &mut Vec<(u32, bool, String)>, tee_host: &mut HashMap<String, u32>| -> End {
                    let key = node.clone().or(item.clone()).unwrap_or_default();
                    if let Some(t) = [&node, &item].iter().filter_map(|x| x.as_ref()).find(|x| tees.contains(*x)) {
                        let tee = item.clone().filter(|i| tees.contains(i)).unwrap_or_else(|| t.clone());
                        let tq = tee_point.get(&tee).copied().unwrap_or(q);
                        return match tee_host.get(&tee) {
                            Some(&h) if h != id => End::Line { line: h, x: tq[0], y: tq[1] },
                            Some(_) => End::Free { x: tq[0], y: tq[1] },
                            None => {
                                tee_host.insert(tee.clone(), id);
                                tee_lines.push((id, first, tee));
                                End::Free { x: tq[0], y: tq[1] }
                            }
                        };
                    }
                    if let Some(&(it, k)) = node_at.get(&key).or_else(|| item.as_ref().and_then(|i| node_at.get(i))) {
                        if let Some(port) = process_port(it, k) {
                            return End::Port { item: it, port };
                        }
                    }
                    if let Some(&it) = item.as_ref().and_then(|i| items.get(i)) {
                        if let Some(port) = near_port(it, q, Some(false)) {
                            return End::Port { item: it, port };
                        }
                    }
                    End::Free { x: q[0], y: q[1] }
                };
                let a = end(pipe.refs("SourceItem").pop(), pipe.refs("SourceNode").pop(), qa, true, &mut tee_lines, &mut tee_host);
                let b = end(pipe.refs("TargetItem").pop(), pipe.refs("TargetNode").pop(), qb, false, &mut tee_lines, &mut tee_host);
                p.lines.push(Line { id, sheet: sheet_id, kind, a, b, pts: vec![], flip, obj });
                drawn.push((id, route.iter().map(|q| [q[0] * fit, q[1] * fit]).collect()));
                if let Some(s) = seg.a("id") {
                    seg_line.entry(s.to_string()).or_insert(id);
                }
            }
        }
    }
    // A tee only one pipe reaches (a branch written by us): the branch joins the nearest other line.
    let reached: HashMap<&String, usize> = tee_lines.iter().fold(HashMap::new(), |mut m, (_, _, t)| { *m.entry(t).or_default() += 1; m });
    let lone: Vec<(u32, bool)> = tee_lines.iter().filter(|(_, _, t)| reached[t] == 1 && !tee_host.iter().any(|(k, v)| k == t && p.lines.iter().any(|l| l.id != *v && matches!(l.a, End::Line { line, .. } if line == *v) || matches!(l.b, End::Line { line, .. } if line == *v)))).map(|(l, f, _)| (*l, *f)).collect();
    for (lid, first) in lone {
        let Some(l) = p.lines.iter().find(|l| l.id == lid).cloned() else { continue };
        let e = if first { &l.a } else { &l.b };
        let End::Free { x, y } = *e else { continue };
        let host = p.lines.iter().filter(|o| o.id != lid && o.kind.process()).filter_map(|o| {
            let pts: Vec<[f64; 2]> = [&o.a, &o.b].iter().filter_map(|e| match e { End::Free { x, y } | End::Line { x, y, .. } => Some([*x, *y]), End::Port { item, port } => snapshot.get(item).and_then(|it| symbols::get(&it.sym).and_then(|s| s.ports.get(*port as usize)).map(|q| Place::of(it).pt([q.x, q.y]))) }).collect();
            if pts.len() < 2 { return None; }
            let (a, b) = (pts[0], pts[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            Some((o.id, ((a[0] + t * dx - x).hypot(a[1] + t * dy - y))))
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((h, _)) = host {
            if let Some(l) = p.lines.iter_mut().find(|l| l.id == lid) {
                let e2 = End::Line { line: h, x, y };
                if first { l.a = e2 } else { l.b = e2 }
            }
        }
    }
    // Signal and measuring lines. The functions their ends name, from every instrumentation function.
    let funcs = |prop: &str, refp: &str| -> HashMap<String, Vec<String>> { pifs.iter().flat_map(|o| o.comps(prop).filter_map(|g| Some((g.a("id")?.to_string(), g.refs(refp))))).collect() };
    let psgf = funcs("ProcessSignalGeneratingFunctions", "SensingLocation");
    let afs = funcs("ActuatingFunctions", "Systems");
    let aefs = funcs("ActuatingElectricalFunctions", "ActuatingElectricalLocation");
    let mut signal_lines: Vec<u32> = vec![];
    for o in &pifs {
        let Some(&me) = o.a("id").and_then(|i| items.get(i)) else { continue };
        for f in o.comps("SignalConveyingFunctions") {
            let measuring = f.class() == "MeasuringLineFunction";
            // An end at a location: on the item (the connection nearest `toward`) or on the line.
            let at_loc = |loc: &str, toward: [f64; 2], exact: bool| -> Option<End> {
                if let Some(&(it, k)) = node_at.get(loc) {
                    return if exact { near_port(it, toward, None) } else { process_port(it, k) }.map(|port| End::Port { item: it, port });
                }
                if let Some(&it) = items.get(loc) {
                    return near_port(it, toward, if exact { None } else { Some(false) }).map(|port| End::Port { item: it, port });
                }
                seg_line.get(loc).map(|&line| End::Line { line, x: toward[0], y: toward[1] })
            };
            // An end with no location, at a drawn point: a connection there, else for an
            // actuating electrical function the equipment nearest it, else a free end.
            let by_pos = |at: [f64; 2], electrical: bool| -> End {
                let ports = |cats: bool| snapshot.values().filter(move |i| !cats || symbols::get(&i.sym).is_some_and(|s| matches!(s.cat, symbols::Cat::Vessel | symbols::Cat::Rotating | symbols::Cat::Heat))).filter_map(|i| near_port(i.id, at, None).map(|port| End::Port { item: i.id, port })).map(|e| (end_off(&e, at), e)).min_by(|a, b| a.0.total_cmp(&b.0));
                match (ports(false), electrical) {
                    (Some((d, e)), _) if d < 0.5 => e,
                    (_, true) => ports(true).filter(|x| x.0 < 10.0).map_or(End::Free { x: at[0], y: at[1] }, |x| x.1),
                    _ => End::Free { x: at[0], y: at[1] },
                }
            };
            let resolve = |r: &str, toward: [f64; 2]| -> Option<End> {
                if let Some(&it) = items.get(r) {
                    // A measuring line on a process connection, a signal on a signal one, else any.
                    return near_port(it, toward, Some(!measuring)).or_else(|| near_port(it, toward, None)).map(|port| End::Port { item: it, port });
                }
                if let Some(v) = psgf.get(r).or_else(|| aefs.get(r)) {
                    return at_loc(v.first()?, toward, false);
                }
                let v = *valve_of_af.get(afs.get(r)?.first()?.as_str())?;
                near_port(v, toward, Some(true)).map(|port| End::Port { item: v, port })
            };
            // An end at a drawn point: the connection nearest it.
            let resolve_at = |r: &str, at: [f64; 2]| -> Option<End> {
                if let Some(&it) = items.get(r) {
                    return near_port(it, at, None).map(|port| End::Port { item: it, port });
                }
                for (fs, electrical) in [(&psgf, false), (&aefs, true)] {
                    if let Some(v) = fs.get(r) {
                        return Some(v.first().and_then(|l| at_loc(l, at, true)).unwrap_or_else(|| by_pos(at, electrical)));
                    }
                }
                let v = *valve_of_af.get(afs.get(r)?.first()?.as_str())?;
                near_port(v, at, None).map(|port| End::Port { item: v, port })
            };
            // Where each end is, so the other takes its connection nearest it.
            let pos = |r: &str| -> [f64; 2] {
                let loc = psgf.get(r).or_else(|| aefs.get(r)).and_then(|v| v.first());
                let it = items.get(r).copied().or_else(|| loc.and_then(|l| node_at.get(l.as_str()).map(|x| x.0).or_else(|| items.get(l.as_str()).copied()))).or_else(|| afs.get(r).and_then(|v| v.first()).and_then(|s| valve_of_af.get(s.as_str()).copied()));
                it.and_then(|i| snapshot.get(&i)).map_or_else(|| snapshot.get(&me).map_or([0.0, 0.0], |i| [i.x, i.y]), |i| [i.x, i.y])
            };
            let (Some(s), Some(t)) = (f.refs("Source").pop(), f.refs("Target").pop()) else { continue };
            // With its route drawn: each end on the connection nearest its end of the route, and
            // the line starting where the route does.
            let full = f.a("id").and_then(|i| route_of.get(i)).filter(|r| r.len() >= 2).map(|r| r.iter().map(|q| [q[0] * fit, q[1] * fit]).collect::<Vec<_>>());
            let (a, b) = match &full {
                Some(r) => {
                    let (r0, r1) = (r[0], r[r.len() - 1]);
                    // Whichever way round puts both ends nearer their route ends.
                    let fwd = resolve_at(&s, r0).zip(resolve_at(&t, r1));
                    let back = resolve_at(&t, r0).zip(resolve_at(&s, r1));
                    let cost = |x: &Option<(End, End)>| x.as_ref().map_or(f64::MAX, |(a, b)| end_off(a, r0) + end_off(b, r1));
                    match if cost(&back) < cost(&fwd) { back } else { fwd } {
                        Some(x) => x,
                        None => continue,
                    }
                }
                None => {
                    let (Some(a), Some(b)) = (resolve(&s, pos(&t)), resolve(&t, pos(&s))) else { continue };
                    (a, b)
                }
            };
            let id = p.id();
            let (data, kind_note) = read_notes(f, &notes, NOTE_KIND);
            let kind = match (measuring, f.val("SignalConveyingType").as_deref()) {
                _ if kind_note.is_some() => Kind::ALL.into_iter().find(|k| Some(format!("{k:?}")) == kind_note).unwrap_or(Kind::Electric),
                (true, _) => Kind::Minor,
                (false, Some("PneumaticSignalConveying")) => Kind::Pneumatic,
                (false, Some("CapillarySignalConveying")) => Kind::Capillary,
                _ => Kind::Electric,
            };
            let obj = if kind.process() { p.new_obj(crate::model::LINE_CLASS, "") } else { 0 };
            put(&mut p, obj, data);
            p.lines.push(Line { id, sheet: sheet_id, kind, a, b, pts: vec![], flip: false, obj });
            signal_lines.push(id);
            if let Some(r) = full {
                drawn.push((id, r));
            }
        }
    }
    // A signal line's free end on another line's route: it ends on that line.
    for id in signal_lines {
        let Some(k) = p.lines.iter().position(|l| l.id == id) else { continue };
        for first in [true, false] {
            let e = if first { &p.lines[k].a } else { &p.lines[k].b };
            let End::Free { x, y } = *e else { continue };
            let on = drawn.iter().filter(|(o, r)| *o != id && r.len() >= 2).filter_map(|(o, r)| r.windows(2).map(|w| seg_dist([x, y], w[0], w[1])).min_by(f64::total_cmp).map(|d| (*o, d))).filter(|x| x.1 < 0.5).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((line, _)) = on {
                let e2 = End::Line { line, x, y };
                if first { p.lines[k].a = e2 } else { p.lines[k].b = e2 }
            }
        }
    }
    unknown.sort();
    unknown.dedup();
    if !unknown.is_empty() {
        warn.push(format!("Classes Datum Schema does not know were drawn with a stand-in symbol (their class is kept in the dexpi_class attribute): {}.", unknown.join(", ")));
    }
    if fit < 1.0 {
        warn.push(format!("The drawing was larger than an {} sheet and was scaled to {:.0} % to fit.", p.sheets[0].size, fit * 100.0));
    }
    warn.extend(p.normalize());
    p.name = p.sheets[0].number.clone();
    Ok((p, warn))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every example out as DEXPI 2.0 and back: the same symbols, tags, turns and places, its lines
    /// joined as they were, its data in SI units.
    /// Equipment of a class the library does not know still goes out, by its symbol.
    #[test]
    fn equipment_of_an_unknown_class_is_not_left_out() {
        let mut p = crate::examples::get("pump").unwrap();
        let pump = p.items.iter().find(|i| i.sym == "pump_cent").unwrap().obj;
        p.obj_mut(pump).unwrap().class = "Blower".into();
        let tag = p.obj(pump).unwrap().tag.clone();
        let s = p.sheets[0].clone();
        assert!(crate::dexpi::write(&p, &s).contains(&format!("TagName\" Value=\"{tag}")) || crate::dexpi::write(&p, &s).contains(&tag), "DEXPI 1.3");
        assert!(write(&p, &s).contains(&tag), "DEXPI 2.0");
    }

    /// Objects drawn on no sheet: out with their sheet (none with the process flow diagram), as
    /// plant objects with no shape, back drawn nowhere with their class, tag and data.
    #[test]
    fn objects_not_drawn_go_out_with_their_sheet_in_dexpi_2() {
        crate::dexpi::tests::objects_not_drawn_round_trip(write, read, "notdrawn");
        let p = crate::dexpi::tests::not_drawn();
        let x = write(&p, p.sheets.last().unwrap());
        assert!(x.contains("Plant/ProcessEquipment.Vessel") && !x.contains("Core/Diagram.ShapeUsage"), "no shape");
    }

    /// A nozzle's size on its node, its rating in its own attribute, its service in a note it
    /// refers to: back on the equipment exactly, not written twice.
    #[test]
    fn nozzle_data_travels_on_the_nozzle_in_dexpi_2() {
        let (p, before) = crate::dexpi::tests::nozzle_project();
        let x = write(&p, &p.sheets[0]);
        if let Some(dir) = std::env::var_os("DEXPI_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("example-nozzles.xml"), &x).unwrap();
        }
        assert!(x.contains("<Data property=\"NominalDiameterRepresentation\"><String>3</String></Data>"));
        assert!(x.contains("<Data property=\"NominalPressureRepresentation\"><String>150#</String></Data>"));
        assert_eq!(x.matches("<String>nz.").count(), 2, "notes only for the service and the unmatched name");
        let (q, _) = read(&x).unwrap();
        let pump = q.objects.iter().find(|o| o.tag == "P-101A").unwrap();
        let nz: Vec<(&String, &Val)> = pump.data.iter().filter(|(k, _)| k.starts_with("nz.")).collect();
        assert_eq!(nz, before.iter().map(|(k, v)| (k, v)).collect::<Vec<_>>());
    }

    /// Another program's file with a drawing: an object with no shape that nothing reaches is drawn
    /// nowhere; the rest stay drawn.
    #[test]
    fn a_plant_item_without_a_shape_is_not_drawn() {
        let mut p = Project::new();
        let sh = p.sheets[0].id;
        let mut ids = vec![];
        for (tag, x) in [("V-1", 60.0), ("V-2", 160.0)] {
            let obj = p.new_obj("Vessel", tag);
            let id = p.id();
            p.items.push(Item { id, sheet: sh, sym: "vvessel".into(), x, y: 100.0, obj, ..Item::default() });
            ids.push(id);
        }
        let x = write(&p, &p.sheets[0]);
        // Take V-2's shape out of the drawing.
        let r = x.find(&format!("<References objects=\"#E{}\" property=\"Represents\"/>", ids[1])).unwrap();
        let a = x[..r].rfind("<Object type=\"Core/Diagram.RepresentationGroup\">").unwrap();
        let b = r + x[r..].find("</Object>").unwrap() + "</Object>".len();
        let x = format!("{}{}", &x[..a], &x[b..]);
        let (q, _) = read(&x).unwrap();
        let drawn = |t: &str| { let o = q.objects.iter().find(|o| o.tag == t).unwrap_or_else(|| panic!("{t} lost")); q.items.iter().any(|i| i.obj == o.id) };
        assert!(drawn("V-1"));
        assert!(!drawn("V-2"));
        assert_eq!(q.objects.iter().find(|o| o.tag == "V-2").unwrap().class, "Vessel");
    }

    /// An instrument number keeps its leading zeros and suffix both ways, in both versions.
    #[test]
    fn instrument_numbers_keep_their_zeros() {
        let mut p = crate::examples::get("compressor").unwrap();
        let inst = p.items.iter().find(|i| crate::symbols::get(&i.sym).is_some_and(|s| s.cat.instrument()) && !i.virt).unwrap().obj;
        p.obj_mut(inst).unwrap().tag = "FT-0084A".into();
        let s = p.sheets[0].clone();
        let (q, _) = read(&write(&p, &s)).unwrap();
        assert!(q.objects.iter().any(|o| o.tag == "FT-0084A"), "DEXPI 2.0");
        let (q, _) = crate::dexpi::read_any(&crate::dexpi::write(&p, &s)).unwrap();
        assert!(q.objects.iter().any(|o| o.tag == "FT-0084A"), "DEXPI 1.3");
        assert_eq!(crate::dexpi::instrument_parts("PDT-0130 A"), ("PDT".into(), "0130 A".into()));
    }

    #[test]
    fn examples_go_out_as_dexpi_2_and_come_back() {
        for name in crate::examples::list().iter().map(|e| e.id).collect::<Vec<_>>() {
            let Some(p) = crate::examples::get(name) else { continue };
            for s in &p.sheets {
                let x = write(&p, s);
                assert!(is_dexpi2(&x));
                let (q, _) = read(&x).unwrap_or_else(|e| panic!("{name} {}: {e}", s.number));
                let drawn = |p: &Project, sheet: u32| { let mut v: Vec<String> = p.items.iter().filter(|i| i.sheet == sheet && !i.virt && role(p, i) != Role::Skip).map(|i| format!("{} {} {:.1} {:.1} {} {}", i.sym, p.tag_of(i), i.x, i.y, i.rot, i.flip)).collect(); v.sort(); v };
                assert_eq!(drawn(&q, q.sheets[0].id), drawn(&p, s.id), "{name} {}", s.number);
                let joined = |p: &Project, sheet: u32| p.lines.iter().filter(|l| l.sheet == sheet && l.kind.process() && !instrument_connection(p, l)).filter(|l| matches!(l.a, End::Port { .. }) && matches!(l.b, End::Port { .. })).count();
                assert_eq!(joined(&q, q.sheets[0].id), joined(&p, s.id), "{name} {}: pipes joined at both ends", s.number);
                // Signal, data and measuring lines keep both ends.
                let signals = |p: &Project, sheet: u32| { let mut v: Vec<String> = p.lines.iter().filter(|l| l.sheet == sheet && (!l.kind.process() || instrument_connection(p, l))).map(|l| { let e = |e: &End| match e { End::Port { item, port } => p.item(*item).map_or(String::new(), |i| format!("{}:{port}", p.tag_of(i))), End::Line { .. } => "line".into(), End::Free { .. } => "free".into() }; format!("{:?} {} > {}", l.kind, e(&l.a), e(&l.b)) }).collect(); v.sort(); v };
                assert_eq!(signals(&q, q.sheets[0].id), signals(&p, s.id), "{name} {}: signal lines", s.number);
                if let Ok(dir) = std::env::var("DEXPI_OUT") {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(format!("{dir}/example-{name}-{}.xml", s.number), &x);
                }
            }
        }
        // Data: a pump's flow and head, a vessel's design pressure and temperature, in SI.
        let mut p = crate::examples::get("pump").unwrap();
        let pump = p.items.iter().find(|i| i.sym == "pump_cent").unwrap().obj;
        let o = p.obj_mut(pump).unwrap();
        o.data.insert("flow".into(), Val::Num(0.05));
        o.data.insert("head".into(), Val::Num(42.0));
        o.data.insert("design_p".into(), Val::Num(1.0e6));
        o.data.insert("design_t".into(), Val::Num(373.15));
        let (q, _) = read(&write(&p, &p.sheets[0])).unwrap();
        let d = q.data_of(q.items.iter().find(|i| i.sym == "pump_cent").unwrap().obj);
        for (k, v) in [("flow", 0.05), ("head", 42.0), ("design_p", 1.0e6), ("design_t", 373.15)] {
            let got = d.get(k).and_then(Val::num).unwrap_or(f64::NAN);
            assert!((got - v).abs() < 1e-6 * v.abs().max(1.0), "{k}: {got} for {v}");
        }
    }

    /// The DEXPI 2.0.1 reference P&ID (CC BY 4.0, downloaded by CI into `DEXPI_EXAMPLES`; without
    /// it this test passes and says so): its equipment, valves, instruments and pipes.
    #[test]
    fn the_dexpi_2_reference_pid_reads() {
        let Some(dir) = std::env::var_os("DEXPI_EXAMPLES") else {
            eprintln!("DEXPI_EXAMPLES is not set: the DEXPI 2.0 reference P&ID was not read.");
            return;
        };
        let path = std::path::Path::new(&dir).join("reference_pid.xml");
        let Ok(b) = std::fs::read(&path) else {
            eprintln!("{} is not there.", path.display());
            return;
        };
        let text = String::from_utf8_lossy(&b).into_owned();
        assert!(is_dexpi2(&text));
        let (p, warn) = read(&text).unwrap();
        assert!(p.clone().normalize().is_empty());
        let has = |s: &str| p.items.iter().any(|i| i.sym == s);
        for s in ["pump_cent", "pump_pd", "hx_plate", "hx_fixed", "tank_cone", "psv", "ball", "butterfly", "check"] {
            assert!(has(s), "lacks {s}; {warn:?}");
        }
        let tags: HashSet<String> = p.objects.iter().map(|o| o.tag.clone()).collect();
        assert!(tags.contains("P4711"), "{tags:?}");
        assert!(p.lines.iter().filter(|l| matches!(l.a, End::Port { .. }) && matches!(l.b, End::Port { .. })).count() >= 10, "pipes joined");
        assert!(p.items.iter().all(|i| i.x > 0.0 && i.y > 0.0), "every symbol where the drawing has it");
        // Out again as DEXPI 2.0 and back: the same.
        let (q, _) = read(&write(&p, &p.sheets[0])).unwrap();
        assert_eq!(q.items.len(), p.items.iter().filter(|i| role(&p, i) != Role::Skip).count());
    }

    /// A project with every symbol (and every valve with every actuator), joined by pipes and
    /// signal lines, its equipment's data filled: written as DEXPI 2.0 it reads back the same.
    /// With `DEXPI_OUT` set, the file is left there for CI to check against the DEXPI XML Schema
    /// and the DEXPI model (scripts/dexpi2_check.py).
    pub(crate) fn everything() -> Project {
        let mut d = crate::doc::Doc::new(Project::new());
        d.p.sheets[0].size = "A1".into();
        let sh = d.p.sheets[0].id;
        let syms: Vec<&str> = symbols::all().iter().filter(|s| s.key != "unknown").map(|s| s.key).collect();
        let mut placed: Vec<(u32, &str)> = vec![];
        for (k, s) in syms.iter().enumerate() {
            let (x, y) = (20.0 + (k % 18) as f64 * 45.0, 25.0 + (k / 18) as f64 * 32.0);
            let tag = if symbols::get(s).is_some_and(|x| x.cat.instrument()) { format!("PI-{}", 100 + k) } else { String::new() };
            if let Ok(c) = d.apply(crate::doc::Op::AddItem { item: Item { sheet: sh, sym: s.to_string(), x, y, rot: (k % 4) as u8, flip: k % 3 == 0, ..Item::default() }, on: None, tag, obj: None }) {
                placed.push((c[0], s));
            }
        }
        // Pipes between neighbours' process connections; signal lines from instruments to valves.
        let ports = |p: &Project, id: u32, signal: bool| -> Vec<u8> { p.item(id).and_then(|i| symbols::get(&i.sym)).map(|s| s.ports.iter().enumerate().filter(|(_, q)| q.signal == signal).map(|(k, _)| k as u8).collect()).unwrap_or_default() };
        for w in placed.windows(2) {
            let (a, b) = (w[0].0, w[1].0);
            if let (Some(&pa), Some(&pb)) = (ports(&d.p, a, false).last(), ports(&d.p, b, false).first()) {
                let _ = d.apply(crate::doc::Op::AddLine { line: Line { id: 0, sheet: sh, kind: Kind::Major, a: End::Port { item: a, port: pa }, b: End::Port { item: b, port: pb }, pts: vec![], flip: false, obj: 0 } });
            }
        }
        let insts: Vec<u32> = placed.iter().filter(|(_, s)| *s == "inst_dcs").map(|x| x.0).collect();
        let valves: Vec<u32> = placed.iter().filter(|(_, s)| s.ends_with("-diaph")).map(|x| x.0).take(4).collect();
        for (k, v) in valves.iter().enumerate() {
            if let (Some(&i), Some(&pv)) = (insts.first(), ports(&d.p, *v, true).first()) {
                let pi = ports(&d.p, i, true)[k % 4];
                let _ = d.apply(crate::doc::Op::AddLine { line: Line { id: 0, sheet: sh, kind: Kind::Electric, a: End::Port { item: i, port: pi }, b: End::Port { item: *v, port: pv }, pts: vec![], flip: false, obj: 0 } });
            }
        }
        let objs: Vec<u32> = d.p.items.iter().map(|i| i.obj).collect();
        for o in objs {
            if let Some(ob) = d.p.obj_mut(o) {
                for (k, v) in [("volume", 12.0), ("flow", 0.05), ("head", 40.0), ("power", 55_000.0), ("duty", 1.0e6), ("area", 80.0), ("design_p", 1.0e6), ("design_t", 400.0)] {
                    ob.data.insert(k.into(), Val::Num(v));
                }
                ob.data.insert("service".into(), Val::Text("Feed & <return>".into()));
                ob.data.insert("tema".into(), Val::Text("AES".into()));
            }
        }
        d.p
    }

    #[test]
    fn every_symbol_goes_out_as_dexpi_2() {
        let p = everything();
        let x = write(&p, &p.sheets[0]);
        if let Some(dir) = std::env::var_os("DEXPI_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("everything-2.0.xml"), &x).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("everything-1.3.xml"), crate::dexpi::write(&p, &p.sheets[0])).unwrap();
        }
        let (q, _) = read(&x).unwrap();
        let drawn = |p: &Project| { let mut v: Vec<String> = p.items.iter().filter(|i| role(p, i) != Role::Skip).map(|i| format!("{} {} {}", i.sym, i.rot, i.flip)).collect(); v.sort(); v };
        assert_eq!(drawn(&q), drawn(&p));
        // Every pipe joins the same two symbols' connections.
        let pipes = |p: &Project| {
            // An impulse line to an instrument keeps the symbols it joins (DEXPI names no connection
            // for it: the reader takes the nearest); a pipe keeps its exact connections.
            let at = |e: &End, exact: bool| match e { End::Port { item, port } => format!("{}{}", p.item(*item).map_or("?", |i| i.sym.as_str()), if exact { format!(":{port}") } else { String::new() }), End::Line { .. } => "line".into(), End::Free { .. } => "free".into() };
            let mut v: Vec<String> = p.lines.iter().filter(|l| l.kind.process()).map(|l| { let exact = !instrument_connection(p, l); format!("{} > {}", at(&l.a, exact), at(&l.b, exact)) }).collect();
            v.sort();
            v
        };
        let (a, b) = (pipes(&q), pipes(&p));
        let lost: Vec<&String> = b.iter().filter(|x| !a.contains(x)).collect();
        let new: Vec<&String> = a.iter().filter(|x| !b.contains(x)).collect();
        assert!(lost.is_empty() && new.is_empty(), "lost {lost:?}, new {new:?}");
        assert_eq!(q.lines.iter().filter(|l| l.kind == Kind::Electric).count(), p.lines.iter().filter(|l| l.kind == Kind::Electric).count(), "signal lines to the valves");
        // Text with markup characters comes back as text.
        assert!(q.objects.iter().any(|o| q.data_of(o.id).get("service").is_some_and(|v| v.text() == "Feed & <return>")));
    }
}
#[cfg(test)]
mod converted {
    use super::*;
    use crate::doc::{Doc, Op};

    /// A sheet as a converted block drawing leaves it: equipment with nozzles and data, a pipe
    /// through two valves worked by shared-display controllers to a labelled off-page connector,
    /// branches at tees (one ending free), an impulse line, a signal to a motor, signal lines
    /// that end free or on another line, and list data on everything.
    pub(crate) fn converted() -> Project {
        let mut d = Doc::new(Project::new());
        d.p.sheets[0].size = "A1".into();
        let sh = d.p.sheets[0].id;
        let add = |d: &mut Doc, sym: &str, x: f64, y: f64, tag: &str| -> u32 { d.apply(Op::AddItem { item: Item { sheet: sh, sym: sym.into(), x, y, ..Item::default() }, on: None, tag: tag.into(), obj: None }).unwrap()[0] };
        let on = |d: &mut Doc, sym: &str, x: f64, y: f64, line: u32| -> u32 { d.apply(Op::AddItem { item: Item { sheet: sh, sym: sym.into(), x, y, ..Item::default() }, on: Some(line), tag: String::new(), obj: None }).unwrap()[0] };
        let join = |d: &mut Doc, kind: Kind, a: End, b: End| -> u32 { d.apply(Op::AddLine { line: Line { id: 0, sheet: sh, kind, a, b, pts: vec![], flip: false, obj: 0 } }).unwrap()[0] };
        let port = |item: u32, port: u8| End::Port { item, port };
        let set = |d: &mut Doc, id: u32, kv: &[(&str, Val)]| {
            for (k, v) in kv {
                d.apply(Op::SetData { ids: vec![id], key: (*k).into(), val: Some(v.clone()) }).unwrap();
            }
        };
        let t = |s: &str| Val::Text(s.into());
        let v101 = add(&mut d, "vvessel", 100.0, 200.0, "V-101");
        let p101 = add(&mut d, "pump_cent", 200.0, 262.0, "P-101");
        let m101 = add(&mut d, "motor", 200.0, 330.0, "M-101");
        let opc = add(&mut d, "offpage", 560.0, 256.0, "TP-01");
        let suction = join(&mut d, Kind::Major, port(v101, 5), port(p101, 0));
        let discharge = join(&mut d, Kind::Major, port(p101, 1), port(opc, 0));
        set(&mut d, suction, &[("seq", t("1001")), ("size", t("4")), ("fluid", t("P")), ("class", t("A1")), ("ins_thk", Val::Num(0.05)), ("ins_type", t("H")), ("design_p", Val::Num(1.0e6)), ("design_t", Val::Num(400.0)), ("oper_p", Val::Num(5.0e5)), ("oper_t", Val::Num(350.0)), ("service", t("Feed to pump"))]);
        set(&mut d, discharge, &[("seq", t("1002")), ("size", t("3")), ("fluid", t("P")), ("class", t("A1")), ("number", t("3\"-P-1002-A1-H")), ("tracing", t("ET")), ("test_p", Val::Num(1.5e6))]);
        let globe = on(&mut d, "globe-diaph", 300.0, 256.0, discharge);
        let cv = on(&mut d, "cv_pneu", 420.0, 256.0, discharge);
        // Branches: one to a safety valve, one ending free.
        let near = |p: &Project, x: f64| p.lines.iter().find(|l| l.kind == Kind::Major && l.obj == p.line(discharge).unwrap().obj && { let (a, b) = (crate::graph::end_pt(p, &l.a), crate::graph::end_pt(p, &l.b)); a[0].min(b[0]) < x && x < a[0].max(b[0]) }).map(|l| l.id).unwrap();
        let psv = add(&mut d, "psv", 250.0, 300.0, "PSV-101");
        let h = near(&d.p, 250.0);
        join(&mut d, Kind::Major, End::Line { line: h, x: 250.0, y: 256.0 }, port(psv, 0));
        let h = near(&d.p, 360.0);
        join(&mut d, Kind::Minor, End::Line { line: h, x: 360.0, y: 256.0 }, End::Free { x: 360.0, y: 210.0 });
        // Instruments: two shared-display controllers working the valves, a transmitter, a level
        // loop on the vessel, a temperature point whose signal line touches the pipe.
        let fic = add(&mut d, "inst_dcs", 420.0, 180.0, "FIC-101");
        let pic = add(&mut d, "inst_dcs", 300.0, 180.0, "PIC-102");
        let ft = add(&mut d, "inst_field", 480.0, 140.0, "FT-0101");
        let lt = add(&mut d, "inst_field", 150.0, 150.0, "LT-104");
        let lic = add(&mut d, "inst_dcs", 150.0, 100.0, "LIC-104");
        let ti = add(&mut d, "inst_field", 230.0, 220.0, "TI-103");
        join(&mut d, Kind::Electric, port(fic, 0), port(cv, 2));
        join(&mut d, Kind::Pneumatic, port(pic, 0), port(globe, 2));
        join(&mut d, Kind::Electric, port(ft, 2), port(fic, 1));
        let free = join(&mut d, Kind::Electric, port(fic, 3), End::Free { x: 470.0, y: 180.0 });
        join(&mut d, Kind::Electric, port(pic, 3), End::Line { line: free, x: 450.0, y: 180.0 });
        join(&mut d, Kind::Electric, port(fic, 2), port(m101, 0));
        let h = near(&d.p, 230.0);
        join(&mut d, Kind::Electric, port(ti, 0), End::Line { line: h, x: 230.0, y: 256.0 });
        join(&mut d, Kind::Minor, port(v101, 4), port(lt, 2));
        join(&mut d, Kind::Electric, port(lt, 1), port(lic, 0));
        join(&mut d, Kind::Data, port(lic, 2), port(v101, 0));
        join(&mut d, Kind::Electric, End::Free { x: 600.0, y: 100.0 }, End::Free { x: 650.0, y: 100.0 });
        // List data.
        let obj = |d: &Doc, i: u32| d.p.item(i).unwrap().obj;
        let eq = [("service", t("Feed drum")), ("design_p", Val::Num(1.2e6)), ("design_t", Val::Num(423.15)), ("oper_p", Val::Num(6.0e5)), ("oper_t", Val::Num(353.15)), ("material", t("CS")), ("manufacturer", t("Acme")), ("model", t("D-9")), ("type", t("Vertical")), ("volume", Val::Num(12.5)), ("diameter", Val::Num(1.6)), ("length_tt", Val::Num(4.2)), ("remarks", t("Hold: nozzle loads"))];
        let o = obj(&d, v101);
        set(&mut d, o, &eq);
        let o = obj(&d, p101);
        set(&mut d, o, &[("service", t("Feed pump")), ("flow", Val::Num(0.02)), ("head", Val::Num(55.0)), ("power", Val::Num(30_000.0)), ("design_p", Val::Num(1.6e6)), ("design_t", Val::Num(400.0)), ("driver", t("Motor")), ("manufacturer", t("Pumpco")), ("model", t("CP-80"))]);
        let o = obj(&d, m101);
        set(&mut d, o, &[("power", Val::Num(30_000.0)), ("voltage", t("400 V"))]);
        let o = obj(&d, fic);
        set(&mut d, o, &[("function", t("Feed flow control")), ("range", t("0-80 m3/h")), ("setpoints", t("SP 40 m3/h")), ("location", t("CCR")), ("manufacturer", t("Instco")), ("loop", t("101"))]);
        let o = obj(&d, ft);
        set(&mut d, o, &[("function", t("Feed flow")), ("range", t("0-80 m3/h"))]);
        let o = obj(&d, cv);
        set(&mut d, o, &[("service", t("Feed control")), ("fail", t("FC")), ("body_material", t("CF8M")), ("pipe_class", t("A1"))]);
        let o = obj(&d, psv);
        set(&mut d, o, &[("set_p", Val::Num(1.1e6)), ("size", t("1x2")), ("service", t("Pump discharge relief"))]);
        let o = obj(&d, opc);
        set(&mut d, o, &[("to_text", t("To D-201 / PID-200"))]);
        d.p
    }

    /// The pipes of a sheet by the connections they join, sorted.
    pub(crate) fn pipes(p: &Project, sheet: u32) -> Vec<String> {
        let mut v: Vec<String> = p.lines.iter().filter(|l| l.sheet == sheet && l.kind.process() && !instrument_connection(p, l)).map(|l| format!("{:?} {} > {}", l.kind, end(p, &l.a), end(p, &l.b))).collect();
        v.sort();
        v
    }

    /// The signal and measuring lines of a sheet by their kind and ends, sorted.
    pub(crate) fn signals(p: &Project, sheet: u32) -> Vec<String> {
        let mut v: Vec<String> = p.lines.iter().filter(|l| l.sheet == sheet && !(l.kind.process() && !instrument_connection(p, l))).map(|l| format!("{:?} {} > {}", l.kind, end(p, &l.a), end(p, &l.b))).collect();
        v.sort();
        v
    }

    /// An end in words: a tag (or symbol) and connection, the line it ends on, or a free point.
    fn end(p: &Project, e: &End) -> String {
        match e {
            End::Port { item, port } => p.item(*item).map_or("?".into(), |i| format!("{}:{port}", if p.tag_of(i).is_empty() { i.sym.clone() } else { p.tag_of(i).to_string() })),
            End::Line { line, x, y } => format!("line {} at {x:.1},{y:.1}", p.line(*line).map_or(String::new(), |l| format!("{:?}", l.kind))),
            End::Free { x, y } => format!("free {x:.1},{y:.1}"),
        }
    }

    /// Every object's data (not hidden) on a sheet comes back equal: items by tag, line objects
    /// by the pipes that show them. Returns what differs.
    pub(crate) fn data_differs(p: &Project, sheet: u32, q: &Project) -> Vec<String> {
        let same = |a: &Val, b: &Val| match (a, b) { (Val::Num(x), Val::Num(y)) => (x - y).abs() <= 1e-9 * x.abs().max(1.0), _ => a == b };
        let mut bad = vec![];
        let cmp = |bad: &mut Vec<String>, what: String, a: u32, b: u32| {
            let (da, db) = (p.data_of(a), q.data_of(b));
            for (k, v) in da.iter().filter(|(k, _)| !crate::propagate::hidden(k)) {
                if !db.get(k).is_some_and(|w| same(v, w)) {
                    bad.push(format!("{what} {k}: {v:?} came back as {:?}", db.get(k)));
                }
            }
        };
        // Items by tag (a tag drawn twice, as a planted fault, is left out).
        let drawn: Vec<&Item> = p.items.iter().filter(|i| i.sheet == sheet && !i.virt && role(p, i) != Role::Skip && !p.tag_of(i).is_empty()).collect();
        for it in drawn.iter().filter(|i| drawn.iter().filter(|j| p.tag_of(j) == p.tag_of(i)).count() == 1) {
            match q.items.iter().find(|j| q.tag_of(j) == p.tag_of(it)) {
                Some(j) => cmp(&mut bad, p.tag_of(it).to_string(), it.obj, j.obj),
                None => bad.push(format!("{} not read", p.tag_of(it))),
            }
        }
        for l in p.lines.iter().filter(|l| l.sheet == sheet && l.obj != 0) {
            let key = format!("{:?} {} > {}", l.kind, end(p, &l.a), end(p, &l.b));
            if let Some(m) = q.lines.iter().find(|m| format!("{:?} {} > {}", m.kind, end(q, &m.a), end(q, &m.b)) == key) {
                cmp(&mut bad, key, l.obj, m.obj);
            }
        }
        bad
    }

    /// A converted sheet out as DEXPI 2.0 and back: the same pipes, the same signal lines (to the
    /// valves' actuators, to a motor, onto a pipe and another signal line, ending free), the same
    /// data on every object, and the data in the model's own attributes where it has them.
    #[test]
    fn a_converted_sheet_comes_back_whole() {
        let p = converted();
        let sh = p.sheets[0].id;
        let x = write(&p, &p.sheets[0]);
        if let Some(dir) = std::env::var_os("DEXPI_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("example-converted.xml"), &x).unwrap();
        }
        let (q, _) = read(&x).unwrap();
        let qs = q.sheets[0].id;
        assert_eq!(pipes(&q, qs), pipes(&p, sh));
        assert_eq!(signals(&p, sh).len(), 11);
        assert_eq!(signals(&q, qs), signals(&p, sh));
        assert_eq!(data_differs(&p, sh, &q), Vec::<String>::new());
        // In the model's attributes, not only in notes.
        for want in ["<Data property=\"EquipmentDescription\">", "UpperLimitDesignPressure", "MaterialOfConstructionCode", "InsideDiameter", "DesignVolumeFlowRate", "NominalPower", "VendorCompanyName", "SetPressureHigh", "PipeConnectorDescription", "NominalDiameterRepresentation", "InsulationThickness", "HeatTracingTypeRepresentation", "OperatingTemperature", "ReferencedNotes", "ActuatingElectricalFunction"] {
            assert!(x.contains(want), "{want}");
        }
        // A file that says nothing of our notes still reads (a typed line number kept as typed).
        let bare: String = x.lines().filter(|l| !l.contains("ReferencedNotes")).collect::<Vec<_>>().join("\n");
        let (r, _) = read(&bare).unwrap();
        assert_eq!(pipes(&r, r.sheets[0].id).len(), pipes(&p, sh).len());
        assert!(r.objects.iter().any(|o| r.data_of(o.id).get("number").is_some_and(|v| v.text() == "3\"-P-1002-A1-H")));
    }

    /// Every example's data comes back from DEXPI 2.0.
    #[test]
    fn example_data_comes_back() {
        for name in crate::examples::list().iter().map(|e| e.id).collect::<Vec<_>>() {
            let Some(p) = crate::examples::get(name) else { continue };
            for s in p.sheets.iter().filter(|s| !s.pfd) {
                let (q, _) = read(&write(&p, s)).unwrap();
                assert_eq!(data_differs(&p, s.id, &q), Vec::<String>::new(), "{name} {}", s.number);
                assert_eq!(pipes(&q, q.sheets[0].id).len(), pipes(&p, s.id).len(), "{name} {}", s.number);
            }
        }
        let p = super::tests::everything();
        let (q, _) = read(&write(&p, &p.sheets[0])).unwrap();
        assert_eq!(data_differs(&p, p.sheets[0].id, &q), Vec::<String>::new());
    }
}
