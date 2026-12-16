//! DEXPI 2.0.1 (DEXPI XML, 0.11.20): a sheet written as a DEXPI 2.0 engineering model, and a DEXPI
//! 2.0 file read into a new project. The plant: equipment with its nozzles (and a chamber holding
//! its design pressure and temperature), piping network systems with one segment and one pipe per
//! drawn piece, the piping components in them, instrumentation functions with their signal and
//! measuring lines and the actuating systems of the valves they work. The drawing: a shape for
//! every symbol used, made from the symbol's own drawing, placed, turned and mirrored as on the
//! sheet, and each pipe's route. Lengths are millimetres with y down, as on the sheet.
//!
//! Class names are those of the DEXPI 2.0.1 model; a class it does not have goes out as the
//! nearest one it has, and comes back as ours (our symbol travels in the shape's registration
//! number). The output is checked against the DEXPI XML Schema and the DEXPI model in CI
//! (scripts/dexpi2_check.py); the DEXPI reference P&ID is read in the same tests.

use crate::dexpi::{class_out, esc, location_of, num, role, Role};
use crate::graph::{instrument_connection, obj_number};
use crate::model::{End, Item, Kind, Line, Project, Sheet, Val};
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
}
impl W {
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

/// The quantities we carry: (our key, DEXPI property, unit, SI value → that unit, the DEXPI
/// classes that have the property).
type Carried = (&'static str, &'static str, &'static str, fn(f64) -> f64, &'static [&'static str]);
const PUMPS: &[&str] = &["CentrifugalPump", "ReciprocatingPump", "RotaryPump", "Pump", "EjectorPump"];
const CARRIED: &[Carried] = &[
    ("volume", "NominalCapacityVolume", "VolumeUnit.MetreCubed", |v| v, &["Vessel", "Tank", "PressureVessel"]),
    ("flow", "DesignVolumeFlowRate", "VolumeFlowRateUnit.MetreCubedPerHour", |v| v * 3600.0, PUMPS),
    ("head", "DesignPressureHead", "LengthUnit.Metre", |v| v, PUMPS),
    ("power", "DesignShaftPower", "PowerUnit.Kilowatt", |v| v / 1000.0, &["CentrifugalPump", "CentrifugalCompressor"]),
    ("power", "NominalPower", "PowerUnit.Kilowatt", |v| v / 1000.0, &["Motor"]),
    ("duty", "DesignHeatFlowRate", "PowerUnit.Kilowatt", |v| v / 1000.0, &["TubularHeatExchanger", "PlateHeatExchanger", "SpiralHeatExchanger", "HeatExchanger"]),
    ("area", "DesignHeatTransferArea", "AreaUnit.MetreSquared", |v| v, &["TubularHeatExchanger", "PlateHeatExchanger", "SpiralHeatExchanger", "HeatExchanger"]),
];

/// Writes a sheet as a DEXPI 2.0.1 file (DEXPI XML).
pub fn write(p: &Project, sheet: &Sheet) -> String {
    let (w_mm, h_mm) = sheet.dims();
    let mut w = W { s: String::with_capacity(1 << 16), d: 0 };
    let items: Vec<&Item> = p.items.iter().filter(|i| i.sheet == sheet.id && !i.virt).collect();
    let by_id: HashMap<u32, &Item> = items.iter().map(|i| (i.id, *i)).collect();
    let roles: HashMap<u32, Role> = items.iter().map(|i| (i.id, role(p, i))).collect();
    let classes: HashMap<u32, String> = items.iter().map(|i| (i.id, class2(p, i, roles[&i.id]))).collect();
    let routes = crate::view::routes(p, sheet.id, None);
    // Process ports of a symbol, in order: nozzle k and node k are the k-th.
    let process = |it: &Item| -> Vec<usize> { symbols::get(&it.sym).map(|s| s.ports.iter().enumerate().filter(|(_, q)| !q.signal).map(|(k, _)| k).collect()).unwrap_or_default() };
    let node_of = |it: &Item, port: u8| -> usize { process(it).iter().position(|k| *k == port as usize).unwrap_or(0) };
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
    // Equipment.
    let eq: Vec<&&Item> = items.iter().filter(|i| roles[&i.id] == Role::Equipment).collect();
    if !eq.is_empty() {
        w.comps("TaggedPlantItems");
        for it in &eq {
            let Some(o) = p.obj(it.obj) else { continue };
            let class = &classes[&it.id];
            let short = class.rsplit('.').next().unwrap_or("");
            w.open(Some(&format!("E{}", it.id)), class);
            let d = data_of(it.obj);
            let (dp, dt) = (d.get("design_p").and_then(Val::num), d.get("design_t").and_then(Val::num));
            if dp.is_some() || dt.is_some() {
                w.comps("Chambers");
                w.open(Some(&format!("E{}_CH", it.id)), "Plant/ProcessEquipment.Chamber");
                if let Some(v) = dp {
                    w.quantity("UpperLimitDesignPressure", v / 1e5, "PressureGaugeUnit.Bar");
                }
                if let Some(v) = dt {
                    w.quantity("UpperLimitDesignTemperature", v - 273.15, "TemperatureUnit.DegreeCelsius");
                }
                w.close();
                w.end_comps();
            }
            for (key, prop, unit, f, on) in CARRIED {
                if on.contains(&short) {
                    if let Some(v) = d.get(*key).and_then(Val::num) {
                        w.quantity(prop, f(v), unit);
                    }
                }
            }
            if let Some(s) = d.get("service").map(|v| v.text()).filter(|s| !s.trim().is_empty()) {
                w.text("EquipmentDescription", &s);
            }
            if short == "TubularHeatExchanger" {
                if let Some(t) = d.get("tema").map(|v| v.text()).filter(|s| !s.trim().is_empty()) {
                    w.string("TemaStandardType", &t);
                }
            }
            let ports = process(it);
            if !ports.is_empty() {
                w.comps("Nozzles");
                let sym = symbols::get(&it.sym);
                for (k, port) in ports.iter().enumerate() {
                    w.open(Some(&format!("N{}_{k}", it.id)), "Plant/ProcessEquipment.ProcessNozzle");
                    w.comps("Nodes");
                    w.open(Some(&format!("ND{}_{k}", it.id)), "Plant/Piping.PipingNode");
                    w.close();
                    w.end_comps();
                    let name = sym.and_then(|s| s.ports.get(*port)).map_or(String::new(), |q| q.name.to_string());
                    w.string("SubTagName", &format!("N{} {name}", k + 1));
                    w.close();
                }
                w.end_comps();
            }
            if !o.tag.is_empty() {
                w.string("TagName", &o.tag);
            }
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
    let write_comp = |w: &mut W, it: &Item| {
        w.open(Some(&format!("C{}", it.id)), &classes[&it.id]);
        let n = process(it).len().max(1);
        w.comps("Nodes");
        for k in 0..n {
            w.open(Some(&format!("CN{}_{k}", it.id)), "Plant/Piping.PipingNode");
            w.close();
        }
        w.end_comps();
        let tag = p.obj(it.obj).map(|o| o.tag.clone()).unwrap_or_default();
        if !tag.is_empty() {
            // Safety devices are numbered by position; connectors by their own number.
            let c = classes[&it.id].as_str();
            let prop = if roles[&it.id] == Role::OffPage { "PipeConnectorNumber" } else if ["Safety", "Breather", "RuptureDisc", "FlameArrestor"].iter().any(|x| c.contains(x)) { "PositionNumber" } else { "PipingComponentNumber" };
            w.string(prop, &tag);
        }
        w.close();
    };
    // The source or target an end of a pipe names: (item, node).
    let end_ref = |e: &End, l: &Line| -> Option<(String, String)> {
        match e {
            End::Port { item, port } => {
                let it = by_id.get(item)?;
                match roles.get(item)? {
                    Role::Equipment => { let k = node_of(it, *port); Some((format!("N{}_{k}", it.id), format!("ND{}_{k}", it.id))) }
                    Role::Component | Role::OffPage => Some((format!("C{}", it.id), format!("CN{}_{}", it.id, node_of(it, *port)))),
                    _ => None,
                }
            }
            End::Line { .. } => Some((format!("T{}_{}", l.id, if std::ptr::eq(e, &l.a) { 0 } else { 1 }), format!("TN{}_{}", l.id, if std::ptr::eq(e, &l.a) { 0 } else { 1 }))),
            End::Free { .. } => None,
        }
    };
    let mut tees: Vec<(String, [f64; 2])> = vec![];
    let mut loose_segments = 0usize;
    if !lines.is_empty() || items.iter().any(|i| comp_role(i.id)) {
        w.comps("PipingNetworkSystems");
        for so in &systems {
            let number = obj_number(p, *so);
            w.open(Some(&format!("PNS{so}")), "Plant/Piping.PipingNetworkSystem");
            let d = data_of(*so);
            if let Some(f) = d.get("fluid").map(|v| v.text()).filter(|s| !s.trim().is_empty()) {
                w.string("FluidCode", &f);
            }
            if !number.is_empty() {
                w.string("LineNumber", &number);
            }
            if let Some(c) = d.get("class").map(|v| v.text()).filter(|s| !s.trim().is_empty()) {
                w.string("PipingClassCode", &c);
            }
            w.comps("Segments");
            for l in lines.iter().filter(|l| l.obj == *so) {
                w.open(Some(&format!("SEG{}", l.id)), "Plant/Piping.PipingNetworkSegment");
                let path = routes.get(&l.id).cloned().unwrap_or_default();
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
                        write_comp(&mut w, it);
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
                w.string("SegmentNumber", &format!("{}{}", kind_mark(l.kind), l.id));
                let _ = path;
                w.close();
            }
            w.end_comps();
            w.close();
        }
        // Components no pipe reaches: a system of their own, so they are not lost.
        let loose: Vec<&&Item> = items.iter().filter(|i| comp_role(i.id) && !placed.contains(&i.id)).collect();
        if !loose.is_empty() {
            loose_segments = 1;
            w.open(Some("PNS_LOOSE"), "Plant/Piping.PipingNetworkSystem");
            w.comps("Segments");
            w.open(Some("SEG_LOOSE"), "Plant/Piping.PipingNetworkSegment");
            w.comps("Items");
            for it in loose {
                write_comp(&mut w, it);
            }
            w.end_comps();
            w.close();
            w.end_comps();
            w.close();
        }
        w.end_comps();
    }
    let _ = loose_segments;
    // Instrumentation functions with their signal and measuring lines and the actuating systems of
    // the valves they work.
    let inst: Vec<&&Item> = items.iter().filter(|i| roles[&i.id] == Role::Instrument).collect();
    let mut actuated: Vec<u32> = vec![];
    // The signal and measuring lines written, for their routes in the drawing.
    let mut signals: Vec<u32> = vec![];
    if !inst.is_empty() {
        w.comps("ProcessInstrumentationFunctions");
        for it in &inst {
            let tag = p.obj(it.obj).map(|o| o.tag.clone()).unwrap_or_default();
            let (letters, n) = crate::dexpi::instrument_parts(&tag);
            w.open(Some(&format!("PIF{}", it.id)), "Plant/Instrumentation.ProcessInstrumentationFunction");
            // What its lines do, from its side: they leave it (the other end is not an instrument
            // that holds them already).
            let mine: Vec<&Line> = p.lines.iter().filter(|l| l.sheet == sheet.id && (!l.kind.process() || instrument_connection(p, l)) && [&l.a, &l.b].iter().any(|e| matches!(e, End::Port { item, .. } if *item == it.id))).collect();
            let mut psgf: Vec<(String, String)> = vec![];
            let mut acts: Vec<(String, String)> = vec![];
            // Signals to equipment (a motor stopped by an interlock): an actuating electrical
            // function, the equipment found by the line's drawn route.
            let mut aefs: Vec<String> = vec![];
            let mut scf: Vec<(String, &str, String, String)> = vec![];
            for l in mine {
                let other = if matches!(l.a, End::Port { item, .. } if item == it.id) { &l.b } else { &l.a };
                let class = if l.kind.process() { "MeasuringLineFunction" } else { "SignalLineFunction" };
                let me = format!("PIF{}", it.id);
                match other {
                    End::Port { item, port } => {
                        let Some(o) = by_id.get(item) else { continue };
                        match roles.get(item) {
                            Some(Role::Instrument) => {
                                // Between two instruments: held by the one with the lower id.
                                if it.id < o.id {
                                    scf.push((format!("SCF{}", l.id), class, me.clone(), format!("PIF{}", o.id)));
                                }
                            }
                            Some(Role::Component) if symbols::get(&o.sym).and_then(|s| s.ports.get(*port as usize)).is_some_and(|q| q.signal) && operated(&classes[&o.id]) => {
                                let af = format!("AF{}_{}", it.id, o.id);
                                acts.push((af.clone(), format!("AS{}", o.id)));
                                scf.push((format!("SCF{}", l.id), "SignalLineFunction", me.clone(), af));
                                actuated.push(o.id);
                            }
                            Some(Role::Equipment) if !l.kind.process() => {
                                let f = format!("AEF{}", l.id);
                                aefs.push(f.clone());
                                scf.push((format!("SCF{}", l.id), "SignalLineFunction", me.clone(), f));
                            }
                            Some(Role::Equipment) | Some(Role::Component) | Some(Role::OffPage) => {
                                let loc = match roles[item] { Role::Equipment => format!("N{}_{}", o.id, node_of(o, *port)), _ => format!("C{}", o.id) };
                                let g = format!("PSGF{}", l.id);
                                psgf.push((g.clone(), loc));
                                scf.push((format!("SCF{}", l.id), "MeasuringLineFunction", g, me.clone()));
                            }
                            _ => {}
                        }
                    }
                    End::Line { line, .. } => {
                        if let Some(t) = p.line(*line).filter(|t| t.kind.process() && !instrument_connection(p, t) && t.sheet == sheet.id) {
                            let g = format!("PSGF{}", l.id);
                            psgf.push((g.clone(), format!("SEG{}", t.id)));
                            scf.push((format!("SCF{}", l.id), "MeasuringLineFunction", g, me.clone()));
                        }
                    }
                    End::Free { .. } => {}
                }
            }
            if !acts.is_empty() {
                w.comps("ActuatingFunctions");
                for (af, sys) in &acts {
                    w.open(Some(af), "Plant/Instrumentation.ActuatingFunction");
                    w.refs("Systems", std::slice::from_ref(sys));
                    w.close();
                }
                w.end_comps();
            }
            if !aefs.is_empty() {
                w.comps("ActuatingElectricalFunctions");
                for f in &aefs {
                    w.open(Some(f), "Plant/Instrumentation.ActuatingElectricalFunction");
                    w.close();
                }
                w.end_comps();
            }
            w.enumv("Location", &format!("Plant/Enumerations.LocationClassification.{}", location_of(it)));
            let cat: String = letters.chars().take(1).collect();
            let funcs: String = letters.chars().skip(1).collect();
            if !cat.is_empty() {
                w.string("ProcessInstrumentationFunctionCategory", &cat);
            }
            if !n.is_empty() {
                w.string("ProcessInstrumentationFunctionNumber", &n);
            }
            if !funcs.is_empty() {
                w.string("ProcessInstrumentationFunctions", &funcs);
            }
            if !psgf.is_empty() {
                w.comps("ProcessSignalGeneratingFunctions");
                for (g, loc) in &psgf {
                    w.open(Some(g), "Plant/Instrumentation.ProcessSignalGeneratingFunction");
                    w.refs("SensingLocation", std::slice::from_ref(loc));
                    w.close();
                }
                w.end_comps();
            }
            if !scf.is_empty() {
                w.comps("SignalConveyingFunctions");
                signals.extend(scf.iter().filter_map(|x| x.0.strip_prefix("SCF").and_then(|n| n.parse::<u32>().ok())));
                for (id, class, src, tgt) in &scf {
                    w.open(Some(id), &format!("Plant/Instrumentation.{class}"));
                    let kind = id.strip_prefix("SCF").and_then(|n| n.parse().ok()).and_then(|n| p.line(n)).map(|l| l.kind);
                    if let Some(t) = match kind { Some(Kind::Electric) => Some("Electrical"), Some(Kind::Pneumatic) => Some("Pneumatic"), Some(Kind::Capillary) => Some("Capillary"), _ => None } {
                        w.enumv("SignalConveyingType", &format!("Plant/Enumerations.SignalConveyingTypeClassification.{t}SignalConveying"));
                    }
                    w.refs("Source", std::slice::from_ref(src));
                    w.refs("Target", std::slice::from_ref(tgt));
                    w.close();
                }
                w.end_comps();
            }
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
    w.comps("Groups");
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
    w.end_comps();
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
    // Equipment.
    for o in pm.comps("TaggedPlantItems") {
        let (sym, unk) = pick(o, "vvessel");
        if let Some(c) = &unk {
            unknown.push(c.clone());
        }
        let tag = o.val("TagName").unwrap_or_default();
        let id = add(&mut p, o, sym.clone(), &class_of(&sym, o.class()), &tag, unk.as_deref());
        if let Some(i) = o.a("id") {
            items.insert(i.to_string(), id);
        }
        let obj = p.items.last().map(|i| i.obj).unwrap_or(0);
        let mut data: Vec<(String, Val)> = vec![];
        if let Some(ch) = o.comps("Chambers").next() {
            if let Some((v, u)) = ch.quantity("UpperLimitDesignPressure") {
                data.push(("design_p".into(), si(v, &u).map_or(Val::Text(format!("{v} {u}")), Val::Num)));
            }
            if let Some((v, u)) = ch.quantity("UpperLimitDesignTemperature") {
                data.push(("design_t".into(), si(v, &u).map_or(Val::Text(format!("{v} {u}")), Val::Num)));
            }
        }
        for (key, prop, _, _, _) in CARRIED {
            if let Some((v, u)) = o.quantity(prop) {
                if !data.iter().any(|d| d.0 == *key) {
                    data.push((key.to_string(), si(v, &u).map_or(Val::Text(format!("{v} {u}")), Val::Num)));
                }
            }
        }
        if let Some(s) = o.val("EquipmentDescription").filter(|s| !s.trim().is_empty()) {
            data.push(("service".into(), Val::Text(crate::clip(&s, 1000))));
        }
        if let Some(s) = o.val("TemaStandardType").filter(|s| !s.trim().is_empty()) {
            data.push(("tema".into(), Val::Text(crate::clip(&s, 20))));
        }
        if let Some(ob) = p.obj_mut(obj) {
            ob.data.extend(data);
        }
        for (k, nz) in o.comps("Nozzles").enumerate() {
            if let Some(i) = nz.a("id") {
                node_at.insert(i.to_string(), (id, k));
            }
            for nd in nz.comps("Nodes") {
                if let Some(i) = nd.a("id") {
                    node_at.insert(i.to_string(), (id, k));
                }
            }
        }
    }
    // Instrumentation functions.
    let pifs: Vec<&El> = pm.comps("ProcessInstrumentationFunctions").collect();
    for o in &pifs {
        let (c, f, n) = (o.val("ProcessInstrumentationFunctionCategory").unwrap_or_default(), o.val("ProcessInstrumentationFunctions").unwrap_or_default(), o.val("ProcessInstrumentationFunctionNumber").unwrap_or_default());
        let tag = if c.is_empty() && n.is_empty() { String::new() } else { format!("{c}{f}-{n}").trim_end_matches('-').to_string() };
        let fallback = match o.val("Location").as_deref() { Some("CentralLocation") => "inst_panel", Some("ControlPanel") => "inst_aux", _ => "inst_field" };
        let sym = ours(o).unwrap_or_else(|| fallback.to_string());
        let id = add(&mut p, o, sym.clone(), &crate::classes::class_name_for(&sym), &tag, None);
        if let Some(i) = o.a("id") {
            items.insert(i.to_string(), id);
        }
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
                if let Some(u) = &unk {
                    unknown.push(u.clone());
                }
                let tag = c.val("PipingComponentNumber").or_else(|| c.val("PipeConnectorNumber")).or_else(|| c.val("PositionNumber")).unwrap_or_default();
                let id = add(&mut p, c, sym.clone(), &class_of(&sym, c.class()), &tag, unk.as_deref());
                items.insert(cid.to_string(), id);
                for (k, nd) in c.comps("Nodes").enumerate() {
                    if let Some(i) = nd.a("id") {
                        node_at.insert(i.to_string(), (id, k));
                    }
                }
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
    for sys in &systems {
        let obj = p.new_obj(crate::model::LINE_CLASS, "");
        let mut d: Vec<(String, Val)> = vec![];
        for (k, prop) in [("fluid", "FluidCode"), ("class", "PipingClassCode")] {
            if let Some(v) = sys.val(prop).filter(|v| !v.trim().is_empty()) {
                d.push((k.into(), Val::Text(crate::clip(&v, 200))));
            }
        }
        if let Some(n) = sys.val("LineNumber").filter(|v| !v.trim().is_empty()) {
            d.push(("number".into(), Val::Text(crate::clip(&n, 200))));
        }
        if let Some(ob) = p.obj_mut(obj) {
            ob.data.extend(d);
        }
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
    // Signal and measuring lines.
    let mut flows = 0usize;
    for o in &pifs {
        let Some(&me) = o.a("id").and_then(|i| items.get(i)) else { continue };
        let psgf: HashMap<&str, Vec<String>> = o.comps("ProcessSignalGeneratingFunctions").filter_map(|g| Some((g.a("id")?, g.refs("SensingLocation")))).collect();
        let afs: HashMap<&str, Vec<String>> = o.comps("ActuatingFunctions").filter_map(|g| Some((g.a("id")?, g.refs("Systems")))).collect();
        let aefs: Vec<&str> = o.comps("ActuatingElectricalFunctions").filter_map(|g| g.a("id")).collect();
        for f in o.comps("SignalConveyingFunctions") {
            let measuring = f.class() == "MeasuringLineFunction";
            let resolve = |r: &str, toward: [f64; 2]| -> Option<End> {
                if let Some(&it) = items.get(r) {
                    // A measuring line on a process connection, a signal on a signal one, else any.
                    return near_port(it, toward, Some(!measuring)).or_else(|| near_port(it, toward, None)).map(|port| End::Port { item: it, port });
                }
                if let Some(loc) = psgf.get(r).and_then(|v| v.first()) {
                    if let Some(&(it, k)) = node_at.get(loc.as_str()) {
                        return process_port(it, k).map(|port| End::Port { item: it, port });
                    }
                    if let Some(&it) = items.get(loc.as_str()) {
                        return near_port(it, toward, Some(false)).map(|port| End::Port { item: it, port });
                    }
                    if let Some(&line) = seg_line.get(loc.as_str()) {
                        return Some(End::Line { line, x: toward[0], y: toward[1] });
                    }
                    return None;
                }
                if let Some(sys) = afs.get(r).and_then(|v| v.first()) {
                    let v = *valve_of_af.get(sys.as_str())?;
                    return near_port(v, toward, Some(true)).map(|port| End::Port { item: v, port });
                }
                None
            };
            // An end at a drawn point: the connection nearest it, of whatever kind.
            let resolve_at = |r: &str, at: [f64; 2]| -> Option<End> {
                if aefs.contains(&r) {
                    // The equipment whose connection is nearest the route's end.
                    return snapshot.values().filter(|i| i.id != me && symbols::get(&i.sym).is_some_and(|s| matches!(s.cat, symbols::Cat::Vessel | symbols::Cat::Rotating | symbols::Cat::Heat))).filter_map(|i| near_port(i.id, at, None).map(|port| End::Port { item: i.id, port })).min_by(|a, b| end_off(a, at).total_cmp(&end_off(b, at)));
                }
                if let Some(&it) = items.get(r) {
                    return near_port(it, at, None).map(|port| End::Port { item: it, port });
                }
                if let Some(loc) = psgf.get(r).and_then(|v| v.first()) {
                    if let Some(&(it, _)) = node_at.get(loc.as_str()) {
                        return near_port(it, at, None).map(|port| End::Port { item: it, port });
                    }
                    if let Some(&it) = items.get(loc.as_str()) {
                        return near_port(it, at, None).map(|port| End::Port { item: it, port });
                    }
                    if let Some(&line) = seg_line.get(loc.as_str()) {
                        return Some(End::Line { line, x: at[0], y: at[1] });
                    }
                    return None;
                }
                resolve(r, at)
            };
            // Where each end is, so the other takes its connection nearest it.
            let pos = |r: &str| -> [f64; 2] {
                let it = items.get(r).copied().or_else(|| psgf.get(r).and_then(|v| v.first()).and_then(|l| node_at.get(l.as_str()).map(|x| x.0).or_else(|| items.get(l.as_str()).copied()))).or_else(|| afs.get(r).and_then(|v| v.first()).and_then(|s| valve_of_af.get(s.as_str()).copied()));
                it.and_then(|i| snapshot.get(&i)).map_or_else(|| snapshot.get(&me).map_or([0.0, 0.0], |i| [i.x, i.y]), |i| [i.x, i.y])
            };
            let (Some(s), Some(t)) = (f.refs("Source").pop(), f.refs("Target").pop()) else { continue };
            // With its route drawn: each end on the connection nearest its end of the route, and
            // the line starting where the route does.
            let route = f.a("id").and_then(|i| route_of.get(i)).filter(|r| r.len() >= 2).map(|r| (r[0], r[r.len() - 1]));
            let (a, b) = match route {
                Some((r0, r1)) => {
                    let (r0, r1) = ([r0[0] * fit, r0[1] * fit], [r1[0] * fit, r1[1] * fit]);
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
            let kind = match (measuring, f.val("SignalConveyingType").as_deref()) {
                (true, _) => Kind::Minor,
                (false, Some("PneumaticSignalConveying")) => Kind::Pneumatic,
                (false, Some("CapillarySignalConveying")) => Kind::Capillary,
                _ => Kind::Electric,
            };
            let obj = if kind.process() { p.new_obj(crate::model::LINE_CLASS, "") } else { 0 };
            p.lines.push(Line { id, sheet: sheet_id, kind, a, b, pts: vec![], flip: false, obj });
            flows += 1;
        }
    }
    let _ = flows;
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
                // Signal and measuring lines keep both ends (the drive of a machine, a data link
                // between pieces of equipment, has no place in DEXPI 2.0).
                let signals = |p: &Project, sheet: u32| { let mut v: Vec<String> = p.lines.iter().filter(|l| l.sheet == sheet && l.kind != Kind::Data && (!l.kind.process() || instrument_connection(p, l))).map(|l| { let e = |e: &End| match e { End::Port { item, port } => p.item(*item).map_or(String::new(), |i| format!("{}:{port}", p.tag_of(i))), End::Line { .. } => "line".into(), End::Free { .. } => "free".into() }; format!("{:?} {} > {}", l.kind, e(&l.a), e(&l.b)) }).collect(); v.sort(); v };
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