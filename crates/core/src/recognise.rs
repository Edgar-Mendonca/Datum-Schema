//! Symbols recognised from loose lines. A drawing printed to PDF, or a DXF whose blocks were
//! exploded, has its symbols as plain circles, triangles and lines; the common ones are found by
//! their shape and put back as symbols, so they convert like blocks do:
//! - instrument bubbles (a circle 7 to 18 mm across with its letters and number inside, drawn as
//!   one path, a path that comes back to its start, or in arcs): in a square (one shape or four
//!   lines) a shared display, with a line across a control-room instrument, else field-mounted;
//! - valves drawn as a bow tie: two triangles meeting at a point, or two end caps with the edges
//!   from each end of one to the far end of the other (crossing in the middle, or broken where a
//!   ball sits); with a filled dot a globe valve, with a circle (or a ball in each half) a ball
//!   valve, with a stem and an actuator a control valve, else a gate valve;
//! - interlocks: a diamond with a tag inside (I-201), on its own or one of a lattice;
//! - off-page connectors: a long box with a pointed end where a line leaves it, its label (the
//!   drawing it goes to) kept to pair it with its partner;
//! - pumps: a circle whose nearest tag starts with P.
//!
//! Each shape found becomes an insert named "~<symbol key>" (a bubble's tag in its TAG attribute,
//! a connector's label in REF) and the lines it was made of are taken out, so they are not read
//! again as pipes.

use crate::symbols;
use crate::dxfin::{Attrib, Dxf, Ent};
use std::collections::HashMap;
use std::f64::consts::PI;

/// The prefix of the block name a recognised shape is given.
pub const SHAPE: &str = "~";

#[derive(Clone)]
struct Circle {
    i: usize,
    /// Every path it is drawn with (one, or its arcs).
    parts: Vec<usize>,
    c: [f64; 2],
    r: f64,
    fill: bool,
}

pub(crate) fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn unit(v: [f64; 2]) -> [f64; 2] {
    let n = v[0].hypot(v[1]).max(1e-12);
    [v[0] / n, v[1] / n]
}

/// The distance from p to the segment a–b.
pub(crate) fn to_seg(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, l2) = (sub(b, a), (b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2));
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, [a[0] + t * d[0], a[1] + t * d[1]])
}

/// A path that is one straight line (its points in a row, repeats and all): its two ends.
pub(crate) fn straight(pts: &[[f64; 2]]) -> Option<([f64; 2], [f64; 2])> {
    let (a, b) = (*pts.first()?, *pts.last()?);
    let l = dist(a, b);
    (pts.len() >= 2 && l > 0.05 && pts.iter().all(|p| to_seg(*p, a, b) < 0.05) && pts.windows(2).all(|w| { let v = sub(w[1], w[0]); v[0] * (b[0] - a[0]) + v[1] * (b[1] - a[1]) >= -1e-9 })).then_some((a, b))
}

/// A closed shape's corners with a repeated last point dropped.
fn corners(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut v = pts.to_vec();
    while v.len() > 2 && dist(v[0], v[v.len() - 1]) < 1e-6 {
        v.pop();
    }
    v
}

fn centroid(pts: &[[f64; 2]]) -> [f64; 2] {
    let n = pts.len().max(1) as f64;
    [pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n]
}

/// A closed polyline that is a circle drawn with many points (curves flattened): its centre and
/// radius.
fn roundish(pts: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    let v = corners(pts);
    if v.len() < 8 {
        return None;
    }
    let c = centroid(&v);
    let r = v.iter().map(|p| dist(*p, c)).sum::<f64>() / v.len() as f64;
    (r > 0.0 && v.iter().all(|p| (dist(*p, c) - r).abs() < 0.12 * r)).then_some((c, r))
}

/// An open path that lies on a circle: its centre, radius and the angle it goes round (radians).
pub(crate) fn arc_fit(pts: &[[f64; 2]]) -> Option<([f64; 2], f64, f64)> {
    let n = pts.len();
    if n < 5 {
        return None;
    }
    let (a, b, c) = (pts[0], pts[n / 3], pts[2 * n / 3]);
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-9 {
        return None;
    }
    let sq = |p: [f64; 2]| p[0] * p[0] + p[1] * p[1];
    let u = [(sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d, (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d];
    let r = dist(a, u);
    if !(r.is_finite() && r > 0.0) || pts.iter().any(|p| (dist(*p, u) - r).abs() > 0.08 * r + 0.05) {
        return None;
    }
    let mut sweep = 0.0;
    for w in pts.windows(2) {
        let (x, y) = ((w[0][1] - u[1]).atan2(w[0][0] - u[0]), (w[1][1] - u[1]).atan2(w[1][0] - u[0]));
        let mut s = y - x;
        while s > PI {
            s -= 2.0 * PI;
        }
        while s < -PI {
            s += 2.0 * PI;
        }
        sweep += s;
    }
    Some((u, r, sweep.abs()))
}

/// The symbol a box's words name (a block P&ID's equipment: "OIL COOLER", "AIR BLOWER"),
/// by the common words for equipment, the most particular first; none for a box that is not one
/// piece of equipment (a console, a skid, a panel, a coupling).
pub(crate) fn equipment_by_words(words: &str) -> Option<&'static str> {
    let u = format!(" {} ", words.to_uppercase().replace(['/', ',', '(', ')', '.'], " "));
    let has = |w: &str| u.contains(&format!(" {w} "));
    if has("GEARBOX") || has("GEAR BOX") {
        return Some("gearbox");
    }
    // A machine's bearings or seals (dry gas seals, a seal gas system, a thrust bearing).
    if ["BEARING", "BEARINGS", "SEAL", "SEALS"].iter().any(|w| has(w)) && !has("CONSOLE") && !has("PANEL") {
        return Some("machine_aux");
    }
    const NOT: [&str; 10] = ["CONSOLE", "SKID", "PANEL", "SEALS", "SEAL", "GEAR", "GEARBOX", "COUPLING", "CONTROLLER", "BASEPLATE"];
    if NOT.iter().any(|w| has(w)) {
        return None;
    }
    const BY: [(&str, &str); 38] = [
        ("GAS TURBINE", "gas_turbine"), ("STEAM TURBINE", "turbine"), ("TURBINE", "turbine"), ("EXPANDER", "expander"),
        ("AIR COOLER", "air_cooler"), ("FIN FAN", "air_cooler"), ("COOLING TOWER", "cooling_tower"), ("SAMPLE COOLER", "sample_cooler"),
        ("COMPRESSOR", "comp_cent"), ("BLOWER", "fan"), ("FAN", "fan"), ("EJECTOR", "ejector"), ("MOTOR", "motor"), ("ENGINE", "engine_diesel"),
        ("PUMP", "pump_cent"), ("CONDENSER", "hx_fixed"), ("COOLER", "hx_fixed"), ("EXCHANGER", "hx_fixed"), ("REBOILER", "hx_kettle"),
        ("ELECTRIC HEATER", "elec_heater"), ("FIRED HEATER", "fired_heater"), ("FURNACE", "fired_heater"), ("HEATER", "elec_heater"),
        ("COALESCER", "filter_horz"), ("FILTER", "filter"), ("FILTERS", "filter"), ("STRAINER", "filter"), ("DEMISTER", "filter"), ("DEMISTERS", "filter"), ("PURIFIER", "filter"),
        ("SEPARATOR", "separator"), ("KNOCK OUT", "ko_drum"), ("KO DRUM", "ko_drum"), ("DRUM", "hdrum"), ("ACCUMULATOR", "vvessel"), ("RECEIVER", "vvessel"), ("VESSEL", "vvessel"), ("RESERVOIR", "tank_flat"),
    ];
    const MORE: [(&str, &str); 6] = [("TANK", "tank_flat"), ("COLUMN", "column_trays"), ("TOWER", "column_trays"), ("REACTOR", "reactor"), ("STACK", "stack"), ("FLARE", "flare")];
    BY.iter().chain(MORE.iter()).find(|(w, _)| has(w)).map(|x| x.1)
}

/// A tag written inside an interlock's diamond: letters, a dash or not, and digits (I-201, Z12).
fn interlock_like(s: &str) -> bool {
    let t = s.trim();
    let (pre, num, suf) = crate::tags::split(t);
    num.is_some() && (1..=3).contains(&pre.trim_end_matches('-').len()) && pre.trim_end_matches('-').chars().all(|c| c.is_ascii_uppercase()) && suf.len() <= 1 && t.len() <= 10
}

/// Segments in a grid of 4 mm cells, by every cell they cross (for "what is near here").
struct SegGrid(HashMap<(i64, i64), Vec<usize>>);

impl SegGrid {
    fn new(segs: &[(usize, [f64; 2], [f64; 2])]) -> Self {
        let mut g: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (k, (_, a, b)) in segs.iter().enumerate() {
            let (x0, x1) = ((a[0].min(b[0]) / 4.0).floor() as i64, (a[0].max(b[0]) / 4.0).floor() as i64);
            let (y0, y1) = ((a[1].min(b[1]) / 4.0).floor() as i64, (a[1].max(b[1]) / 4.0).floor() as i64);
            if (x1 as i128 - x0 as i128 + 1) * (y1 as i128 - y0 as i128 + 1) > 4000 {
                continue;
            }
            for x in x0..=x1 {
                for y in y0..=y1 {
                    g.entry((x, y)).or_default().push(k);
                }
            }
        }
        Self(g)
    }
    /// The segments in the cells within `r` of p (each once).
    fn near(&self, p: [f64; 2], r: f64) -> Vec<usize> {
        let (x0, x1) = (((p[0] - r) / 4.0).floor() as i64, ((p[0] + r) / 4.0).floor() as i64);
        let (y0, y1) = (((p[1] - r) / 4.0).floor() as i64, ((p[1] + r) / 4.0).floor() as i64);
        if (x1 as i128 - x0 as i128) * (y1 as i128 - y0 as i128) > 4000 {
            return vec![];
        }
        let mut v: Vec<usize> = (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))).filter_map(|k| self.0.get(&k)).flatten().copied().collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// What a valve found at `apex` is, by what is drawn with it: a dot at its point (globe), a circle
/// there or a ball in its body (ball), a stem with an actuator (control valve), else a gate valve;
/// and its turn. `sa`: its size along its axis; `horiz`: its axis across the page.
#[allow(clippy::too_many_arguments)]
fn valve_kind(gone: &mut [bool], circles: &[Circle], opens: &[(usize, Vec<[f64; 2]>)], rects: &[(usize, [f64; 4])], domes: &[(usize, Vec<[f64; 2]>)], apex: [f64; 2], sa: f64, horiz: bool, body: bool) -> (&'static str, f64) {
    let mut sym = "gate";
    let kill = |gone: &mut [bool], c: &Circle| c.parts.iter().for_each(|i| gone[*i] = true);
    if let Some(c) = circles.iter().find(|c| !gone[c.i] && dist(c.c, apex) < 0.15 * sa && c.r < 0.45 * sa) {
        sym = if c.fill { "globe" } else { "ball" };
        kill(gone, c);
    } else if body {
        let balls: Vec<&Circle> = circles.iter().filter(|c| !gone[c.i] && !c.fill && dist(c.c, apex) < 0.45 * sa && c.r < 0.3 * sa).collect();
        if !balls.is_empty() {
            sym = "ball";
            balls.iter().for_each(|c| kill(gone, c));
        }
    }
    let mut rot = if horiz { 0.0 } else { 90.0 };
    // A stem across the axis from the point, with something on its end: a control valve.
    let stem = opens.iter().find(|(i, p)| {
        !gone[*i] && p.len() == 2 && {
            let (near, far) = if dist(p[0], apex) < dist(p[1], apex) { (p[0], p[1]) } else { (p[1], p[0]) };
            let v = sub(far, near);
            dist(near, apex) < 0.15 * sa && (1.5..=12.0).contains(&v[0].hypot(v[1])) && if horiz { v[1].abs() > 3.0 * v[0].abs() } else { v[0].abs() > 3.0 * v[1].abs() }
        }
    });
    if let Some((si, sp)) = stem {
        let far = if dist(sp[0], apex) < dist(sp[1], apex) { sp[1] } else { sp[0] };
        // An actuator is wide (a dome, a box, a circle): at least half the valve across the stem; a
        // small handle on a short stem is a hand valve's.
        let across = |p: &[[f64; 2]]| { let (lo, hi) = p.iter().map(|q| if horiz { q[0] } else { q[1] }).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v))); hi - lo };
        let top = opens.iter().find(|(i, p)| *i != *si && !gone[*i] && p.iter().all(|q| dist(*q, far) < 0.9 * sa) && p.len() >= 2 && across(p) >= 0.45 * sa).map(|x| x.0).or_else(|| circles.iter().find(|c| !gone[c.i] && dist(c.c, far) < 0.6 * sa && 2.0 * c.r >= 0.45 * sa).map(|c| c.i)).or_else(|| rects.iter().find(|(i, r)| !gone[*i] && far[0] >= r[0] - 0.5 && far[0] <= r[2] + 0.5 && far[1] >= r[1] - 0.5 && far[1] <= r[3] + 0.5 && (if horiz { r[2] - r[0] } else { r[3] - r[1] }) >= 0.45 * sa).map(|x| x.0))
            // A dome drawn as one closed outline on the stem's end.
            .or_else(|| domes.iter().find(|(i, p)| !gone[*i] && p.iter().any(|q| dist(*q, far) < 0.5 * sa + 0.3) && p.iter().all(|q| dist(*q, far) < 0.9 * sa) && across(p) >= 0.45 * sa).map(|x| x.0));
        if let Some(t) = top {
            sym = "cv_pneu";
            gone[*si] = true;
            gone[t] = true;
            // The stem up (y up in the drawing) is the symbol's own way.
            let v = sub(far, apex);
            rot = if horiz { if v[1] > 0.0 { 0.0 } else { 180.0 } } else if v[0] < 0.0 { 90.0 } else { 270.0 };
            for (i, p) in opens {
                if p.iter().all(|q| dist(*q, far) <= 0.9 * sa) {
                    gone[*i] = true;
                }
            }
        }
    }
    (sym, rot)
}

/// Recognises the shapes in a drawing's model space. Returns how many were found.
pub fn recognise(d: &mut Dxf) -> usize {
    let mm = if d.mm > 0.0 && d.mm.is_finite() { d.mm } else { 1.0 };
    let n = d.ents.len();
    if n > 200_000 {
        return 0;
    }
    let mut gone = vec![false; n];
    let mut found: Vec<Ent> = vec![];
    // Everything in millimetres.
    let m = |p: [f64; 2]| [p[0] * mm, p[1] * mm];
    let mut circles: Vec<Circle> = vec![];
    let mut arcs: Vec<(usize, [f64; 2], f64, f64)> = vec![];
    let mut tris: Vec<(usize, Vec<[f64; 2]>)> = vec![];
    let mut rects: Vec<(usize, [f64; 4])> = vec![];
    let mut opens: Vec<(usize, Vec<[f64; 2]>)> = vec![];
    let mut segs: Vec<(usize, [f64; 2], [f64; 2])> = vec![];
    let mut texts: Vec<(usize, [f64; 2], String)> = vec![];
    // Closed outlines that are not circles or boxes: crossed four-corner bow ties, five-corner
    // arrows (tie-ins), domes; and which triangles are filled.
    let mut quads: Vec<(usize, Vec<[f64; 2]>)> = vec![];
    let mut arrows: Vec<(usize, Vec<[f64; 2]>)> = vec![];
    let mut domes: Vec<(usize, Vec<[f64; 2]>)> = vec![];
    let mut filled: Vec<usize> = vec![];
    for (i, e) in d.ents.iter().enumerate() {
        match e {
            Ent::Circle { c, r } => circles.push(Circle { i, parts: vec![i], c: m(*c), r: r * mm, fill: false }),
            Ent::Poly { pts, closed, fill } => {
                let pts: Vec<[f64; 2]> = pts.iter().map(|p| m(*p)).collect();
                // A path that comes back to where it began is a closed shape, drawn open.
                let looped = !*closed && pts.len() >= 4 && dist(pts[0], pts[pts.len() - 1]) < 0.3;
                if *closed || looped {
                    let v = corners(&pts);
                    let fill = *fill && *closed;
                    if let Some((c, r)) = roundish(&pts) {
                        circles.push(Circle { i, parts: vec![i], c, r, fill });
                    } else if v.len() == 3 {
                        if fill {
                            filled.push(i);
                        }
                        tris.push((i, v));
                    } else if v.len() == 5 && !fill {
                        arrows.push((i, v.clone()));
                        domes.push((i, v));
                    } else if v.len() > 5 && !fill {
                        domes.push((i, v));
                    } else if v.len() == 4 {
                        quads.push((i, v.clone()));
                        let (x0, x1) = (v.iter().map(|p| p[0]).fold(f64::MAX, f64::min), v.iter().map(|p| p[0]).fold(f64::MIN, f64::max));
                        let (y0, y1) = (v.iter().map(|p| p[1]).fold(f64::MAX, f64::min), v.iter().map(|p| p[1]).fold(f64::MIN, f64::max));
                        // Axis-aligned: every corner on the box.
                        let tol = 0.02 * (x1 - x0).max(y1 - y0);
                        if v.iter().all(|p| ((p[0] - x0).abs() < tol || (p[0] - x1).abs() < tol) && ((p[1] - y0).abs() < tol || (p[1] - y1).abs() < tol)) {
                            rects.push((i, [x0, y0, x1, y1]));
                        }
                    }
                }
                if !*closed {
                    if !looped {
                        if let Some((c, r, sweep)) = arc_fit(&pts).filter(|a| (0.4..=20.0).contains(&a.1)) {
                            arcs.push((i, c, r, sweep));
                        }
                    }
                    if let Some((a, b)) = straight(&pts).filter(|(a, b)| dist(*a, *b) > 0.2) {
                        segs.push((i, a, b));
                    }
                    opens.push((i, pts));
                }
            }
            Ent::Text { p, h, s, anchor, .. } => {
                // Roughly the middle of the text.
                let (h, w) = (h * mm, 0.6 * h * mm * s.chars().count() as f64);
                let x = match anchor { 1 => 0.0, 2 => -w / 2.0, _ => w / 2.0 };
                texts.push((i, [p[0] * mm + x, p[1] * mm + 0.35 * h], s.trim().to_string()));
            }
            _ => {}
        }
    }
    // Circles drawn in pieces: arcs round one centre that together go (nearly) all the way round
    // (a bubble drawn as two halves, or one arc not quite meeting itself).
    {
        let mut used = vec![false; arcs.len()];
        for a in 0..arcs.len() {
            if used[a] {
                continue;
            }
            let (ia, ca, ra, sa) = arcs[a];
            let mut mates = vec![a];
            let mut sweep = sa;
            for (b, x) in arcs.iter().enumerate().skip(a + 1) {
                if !used[b] && dist(x.1, ca) < 0.15 * ra && (x.2 - ra).abs() < 0.12 * ra {
                    mates.push(b);
                    sweep += x.3;
                }
            }
            if sweep >= 1.6 * PI {
                mates.iter().for_each(|k| used[*k] = true);
                circles.push(Circle { i: ia, parts: mates.iter().map(|k| arcs[*k].0).collect(), c: ca, r: ra, fill: false });
            }
        }
    }
    let grid = SegGrid::new(&segs);
    let kill = |gone: &mut Vec<bool>, c: &Circle| c.parts.iter().for_each(|i| gone[*i] = true);
    let ins = |sym: &str, c: [f64; 2], rot: f64, attr: Option<(&str, String)>| Ent::Insert {
        name: format!("{SHAPE}{sym}"),
        p: [c[0] / mm, c[1] / mm],
        sx: 1.0,
        sy: 1.0,
        rot,
        attribs: attr.map(|(k, t)| vec![Attrib { tag: k.into(), value: t, p: [c[0] / mm, c[1] / mm], h: 2.5 / mm, visible: true }]).unwrap_or_default(),
    };
    // Open lines lying wholly within a found shape are part of it.
    let inside = |opens: &[(usize, Vec<[f64; 2]>)], gone: &mut Vec<bool>, c: [f64; 2], r: f64| {
        for (i, pts) in opens {
            if pts.iter().all(|p| dist(*p, c) <= r) {
                gone[*i] = true;
            }
        }
    };
    // Four loose lines round a bubble: its square (shared display). Their entities, if three or four sides are there.
    let square = |gone: &[bool], c: [f64; 2], r: f64| -> Option<Vec<usize>> {
        let horiz = |k: usize| { let (_, a, b) = segs[k]; (a[1] - b[1]).abs() < 0.2 };
        let vert = |k: usize| { let (_, a, b) = segs[k]; (a[0] - b[0]).abs() < 0.2 };
        let covers = |lo: f64, hi: f64, at: f64| lo.min(hi) - 0.5 <= at && at <= lo.max(hi) + 0.5;
        for k in grid.near(c, 1.5 * r) {
            let (i, a, b) = segs[k];
            if gone[i] || !horiz(k) || !covers(a[0], b[0], c[0]) {
                continue;
            }
            let s = a[1] - c[1];
            if !(0.85 * r..=1.4 * r).contains(&s) {
                continue;
            }
            let mut sides = vec![i];
            let side = |want: &dyn Fn(usize) -> bool| grid.near(c, 1.5 * s).into_iter().find(|&q| !gone[segs[q].0] && want(q)).map(|q| segs[q].0);
            let (cx, cy) = (c[0], c[1]);
            for f in [
                &(|q: usize| horiz(q) && (segs[q].1[1] - (cy - s)).abs() < 0.4 && covers(segs[q].1[0], segs[q].2[0], cx)) as &dyn Fn(usize) -> bool,
                &(|q: usize| vert(q) && (segs[q].1[0] - (cx - s)).abs() < 0.4 && covers(segs[q].1[1], segs[q].2[1], cy)),
                &(|q: usize| vert(q) && (segs[q].1[0] - (cx + s)).abs() < 0.4 && covers(segs[q].1[1], segs[q].2[1], cy)),
            ] {
                if let Some(e) = side(f) {
                    sides.push(e);
                }
            }
            if sides.len() >= 3 {
                return Some(sides);
            }
        }
        None
    };

    // Instrument bubbles.
    for b in circles.iter().filter(|b| !b.fill && (3.5..=9.0).contains(&b.r)) {
        if gone[b.i] {
            continue;
        }
        let mut inner: Vec<&(usize, [f64; 2], String)> = texts.iter().filter(|t| !gone[t.0] && dist(t.1, b.c) < 0.95 * b.r && !t.2.is_empty()).collect();
        if inner.is_empty() || inner.len() > 3 {
            continue;
        }
        inner.sort_by(|x, y| y.1[1].total_cmp(&x.1[1]));
        let letters = inner.iter().find(|t| t.2.chars().all(|c| c.is_ascii_alphabetic()) && t.2.len() <= 5);
        // The number, its spaces dropped ("1501 A" is 1501A).
        let number = inner.iter().find(|t| t.2.chars().next().is_some_and(|c| c.is_ascii_digit()) && t.2.len() <= 9);
        // A third line under the number ("FZI / 2401 / 02B"): its suffix.
        let suffix = number.and_then(|nn| inner.iter().find(|t| t.0 != nn.0 && Some(t.0) != letters.map(|l| l.0) && (1..=4).contains(&t.2.len()) && t.2.chars().all(|c| c.is_ascii_alphanumeric()) && t.2.chars().any(|c| c.is_ascii_digit()) && t.1[1] < nn.1[1]));
        let tag = match (letters, number) {
            (Some(l), Some(nn)) => Some(match suffix { Some(x) => format!("{}-{}-{}", l.2.to_uppercase(), nn.2.replace(' ', ""), x.2.to_uppercase()), None => format!("{}-{}", l.2.to_uppercase(), nn.2.replace(' ', "")) }),
            _ => inner.iter().map(|t| t.2.replace(' ', "-").to_uppercase()).find(|t| crate::tags::split(t).1.is_some() && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic())),
        };
        let Some(tag) = tag else { continue };
        // A square round it: a shared display (one shape, or four lines).
        let sq = rects.iter().find(|(i, r)| !gone[*i] && dist([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0], b.c) < 0.25 * b.r && ((r[2] - r[0]) / (2.0 * b.r) - 1.0).abs() < 0.25 && ((r[3] - r[1]) / (2.0 * b.r) - 1.0).abs() < 0.25).map(|x| vec![x.0]).or_else(|| square(&gone, b.c, b.r));
        // A line straight across: a control-room instrument.
        let across = opens.iter().find(|(i, p)| !gone[*i] && p.len() == 2 && (p[0][1] - b.c[1]).abs() < 0.2 * b.r && (p[1][1] - b.c[1]).abs() < 0.2 * b.r && (p[0][0] - p[1][0]).abs() > 1.6 * b.r && p.iter().all(|q| dist(*q, b.c) < 1.1 * b.r)).map(|x| x.0);
        let sym = match (sq, across) {
            (Some(sides), _) => {
                sides.iter().for_each(|i| gone[*i] = true);
                "inst_dcs"
            }
            (None, Some(_)) => "inst_panel",
            _ => "inst_field",
        };
        if let Some(a) = across {
            gone[a] = true;
        }
        kill(&mut gone, b);
        for t in &inner {
            gone[t.0] = true;
        }
        inside(&opens, &mut gone, b.c, 1.05 * b.r);
        found.push(ins(sym, b.c, 0.0, Some(("TAG", tag))));
    }

    // Bow-tie valves of two triangles.
    let mut used_tri = vec![false; tris.len()];
    for a in 0..tris.len() {
        for bi in a + 1..tris.len() {
            if used_tri[a] || used_tri[bi] || gone[tris[a].0] || gone[tris[bi].0] {
                continue;
            }
            let (ta, tb) = (&tris[a].1, &tris[bi].1);
            let size = |t: &[[f64; 2]]| t.iter().flat_map(|p| t.iter().map(move |q| dist(*p, *q))).fold(0.0, f64::max);
            let (sa, sb) = (size(ta), size(tb));
            if !(1.5..=14.0).contains(&sa) || (sa / sb - 1.0).abs() > 0.3 {
                continue;
            }
            // A corner they share.
            let Some(apex) = ta.iter().find(|p| tb.iter().any(|q| dist(**p, *q) < 0.08 * sa)).copied() else { continue };
            let (ca, cb) = (centroid(ta), centroid(tb));
            let (da, db) = (sub(ca, apex), sub(cb, apex));
            // On opposite sides of the point, along one axis.
            if da[0] * db[0] + da[1] * db[1] >= 0.0 {
                continue;
            }
            let axis = sub(cb, ca);
            let horiz = axis[0].abs() >= axis[1].abs();
            let half = (axis[0].hypot(axis[1]) * 0.75).max(1.0);
            used_tri[a] = true;
            used_tri[bi] = true;
            gone[tris[a].0] = true;
            gone[tris[bi].0] = true;
            let (sym, rot) = valve_kind(&mut gone, &circles, &opens, &rects, &domes, apex, sa, horiz, false);
            inside(&opens, &mut gone, apex, half);
            found.push(ins(sym, apex, rot, None));
        }
    }

    // Bow-tie valves of loose lines: two end caps facing each other, each end joined to the far
    // end of the other cap by lines toward it (an X between the caps, or its pieces either side of
    // a ball).
    {
        let len = |k: usize| dist(segs[k].1, segs[k].2);
        let caps: Vec<usize> = (0..segs.len()).filter(|&k| (1.5..=10.0).contains(&len(k))).collect();
        // Is there a line from p toward q (and one reaching q from p's way)?
        let edge = |gone: &[bool], p: [f64; 2], q: [f64; 2], skip: [usize; 2]| -> Option<Vec<usize>> {
            let l = dist(p, q);
            let mut on: Vec<usize> = vec![];
            for k in grid.near([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0], l / 2.0 + 1.0) {
                let (i, a, b) = segs[k];
                if gone[i] || skip.contains(&k) || len(k) < 0.3 {
                    continue;
                }
                if to_seg(a, p, q) < 0.3 && to_seg(b, p, q) < 0.3 {
                    on.push(k);
                }
            }
            let touches = |x: [f64; 2]| on.iter().any(|&k| dist(segs[k].1, x) < 0.5 || dist(segs[k].2, x) < 0.5);
            (touches(p) && touches(q)).then_some(on)
        };
        let mut taken = vec![false; segs.len()];
        for &s1 in &caps {
            if taken[s1] || gone[segs[s1].0] {
                continue;
            }
            let (_, a0, a1) = segs[s1];
            let la = len(s1);
            let ua = unit(sub(a1, a0));
            let m1 = [(a0[0] + a1[0]) / 2.0, (a0[1] + a1[1]) / 2.0];
            let mut hit = None;
            for s2 in grid.near(m1, 3.5 * la) {
                if s2 <= s1 || taken[s2] || gone[segs[s2].0] || !(1.5..=10.0).contains(&len(s2)) {
                    continue;
                }
                let (_, b0, b1) = segs[s2];
                let lb = len(s2);
                let ub = unit(sub(b1, b0));
                if (ua[0] * ub[1] - ua[1] * ub[0]).abs() > 0.06 || (la - lb).abs() > 0.15 * la.max(lb) {
                    continue;
                }
                let m2 = [(b0[0] + b1[0]) / 2.0, (b0[1] + b1[1]) / 2.0];
                let dd = sub(m2, m1);
                let sep = dd[0].hypot(dd[1]);
                if !(1.2 * la..=3.5 * la).contains(&sep) || (ua[0] * dd[0] + ua[1] * dd[1]).abs() > 0.15 * sep {
                    continue;
                }
                // Each cap's end on one side, and the other cap's end on the other side.
                let side = |p: [f64; 2], m: [f64; 2]| (p[0] - m[0]) * ua[0] + (p[1] - m[1]) * ua[1];
                let (ap, am) = if side(a0, m1) > 0.0 { (a0, a1) } else { (a1, a0) };
                let (bp, bm) = if side(b0, m2) > 0.0 { (b0, b1) } else { (b1, b0) };
                if let (Some(e1), Some(e2)) = (edge(&gone, ap, bm, [s1, s2]), edge(&gone, am, bp, [s1, s2])) {
                    hit = Some((s2, m2, sep, e1, e2));
                    break;
                }
            }
            let Some((s2, m2, sep, e1, e2)) = hit else { continue };
            taken[s1] = true;
            taken[s2] = true;
            for k in [s1, s2].into_iter().chain(e1).chain(e2) {
                taken[k] = true;
                gone[segs[k].0] = true;
            }
            let apex = [(m1[0] + m2[0]) / 2.0, (m1[1] + m2[1]) / 2.0];
            let axis = sub(m2, m1);
            let (sym, rot) = valve_kind(&mut gone, &circles, &opens, &rects, &domes, apex, sep, axis[0].abs() >= axis[1].abs(), true);
            // What lies within its own box (not a round reach, which takes a neighbour's cap).
            let corners4 = [a0, a1, segs[s2].1, segs[s2].2];
            let (bx0, bx1) = (corners4.iter().map(|p| p[0]).fold(f64::MAX, f64::min) - 0.2, corners4.iter().map(|p| p[0]).fold(f64::MIN, f64::max) + 0.2);
            let (by0, by1) = (corners4.iter().map(|p| p[1]).fold(f64::MAX, f64::min) - 0.2, corners4.iter().map(|p| p[1]).fold(f64::MIN, f64::max) + 0.2);
            for (i, pts) in &opens {
                if pts.iter().all(|p| (bx0..=bx1).contains(&p[0]) && (by0..=by1).contains(&p[1])) {
                    gone[*i] = true;
                }
            }
            found.push(ins(sym, apex, rot, None));
        }
    }

    // Interlocks: a diamond round a tag like I-201. Its edges are lines at 45°: the nearest on
    // each side of the tag give the diamond (one drawn alone, or a cell of a lattice).
    {
        let diag: Vec<usize> = (0..segs.len()).filter(|&k| { let v = sub(segs[k].2, segs[k].1); v[0].hypot(v[1]) > 1.0 && (v[0].abs() / v[1].abs().max(1e-9) - 1.0).abs() < 0.2 }).collect();
        let dgrid = SegGrid(diag.iter().fold(HashMap::new(), |mut g: HashMap<(i64, i64), Vec<usize>>, &k| {
            let (_, a, b) = segs[k];
            let (x0, x1) = ((a[0].min(b[0]) / 4.0).floor() as i64, (a[0].max(b[0]) / 4.0).floor() as i64);
            let (y0, y1) = ((a[1].min(b[1]) / 4.0).floor() as i64, (a[1].max(b[1]) / 4.0).floor() as i64);
            if (x1 as i128 - x0 as i128 + 1) * (y1 as i128 - y0 as i128 + 1) <= 4000 {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        g.entry((x, y)).or_default().push(k);
                    }
                }
            }
            g
        }));
        let mut diamonds: Vec<([f64; 2], f64)> = vec![];
        for t in texts.iter().filter(|t| interlock_like(&t.2)) {
            if gone[t.0] {
                continue;
            }
            let c = t.1;
            // Lines falling to the right (x + y = k) and rising (y − x = k): the nearest above and below the tag's middle.
            // (the line's constant, its segment)
            let mut fall: Vec<(f64, usize)> = vec![];
            let mut rise: Vec<(f64, usize)> = vec![];
            for k in dgrid.near(c, 16.0) {
                let (i, a, b) = segs[k];
                if gone[i] {
                    continue;
                }
                let v = sub(b, a);
                if v[0] * v[1] < 0.0 {
                    fall.push((a[0] + a[1], k));
                } else {
                    rise.push((a[1] - a[0], k));
                }
            }
            let nearest = |v: &[(f64, usize)], at: f64, up: bool| v.iter().filter(|x| if up { x.0 > at + 1.0 } else { x.0 < at - 1.0 }).min_by(|x, y| (x.0 - at).abs().total_cmp(&(y.0 - at).abs())).copied();
            let (Some(f1), Some(f0), Some(r1), Some(r0)) = (nearest(&fall, c[0] + c[1], true), nearest(&fall, c[0] + c[1], false), nearest(&rise, c[1] - c[0], true), nearest(&rise, c[1] - c[0], false)) else { continue };
            let (s1, s2) = ((f1.0 - f0.0) / 2.0, (r1.0 - r0.0) / 2.0);
            if !(3.0..=15.0).contains(&s1) || (s1 / s2 - 1.0).abs() > 0.2 {
                continue;
            }
            let (u, v) = ((f1.0 + f0.0) / 2.0, (r1.0 + r0.0) / 2.0);
            let ctr = [(u - v) / 2.0, (u + v) / 2.0];
            let s = (s1 + s2) / 2.0;
            // The middle of each edge has its line.
            let mids = [[ctr[0] + s / 2.0, ctr[1] + s / 2.0], [ctr[0] - s / 2.0, ctr[1] - s / 2.0], [ctr[0] - s / 2.0, ctr[1] + s / 2.0], [ctr[0] + s / 2.0, ctr[1] - s / 2.0]];
            // Any piece of each edge's line (a lattice draws them in pieces, one a cell).
            let lines: [(&[(f64, usize)], f64); 4] = [(&fall, f1.0), (&fall, f0.0), (&rise, r1.0), (&rise, r0.0)];
            if dist(ctr, c) > 0.6 * s || !mids.iter().zip(lines).all(|(p, (fam, k0))| fam.iter().any(|(k, q)| (k - k0).abs() < 0.3 && to_seg(*p, segs[*q].1, segs[*q].2) < 1.0)) {
                continue;
            }
            gone[t.0] = true;
            diamonds.push((ctr, s));
            found.push(ins("inst_interlock", ctr, 0.0, Some(("TAG", t.2.replace(' ', "").to_uppercase()))));
        }
        // Their edges are not pipes.
        for &k in &diag {
            if diamonds.iter().any(|(c, s)| to_seg(*c, segs[k].1, segs[k].2) < 0.75 * s) {
                gone[segs[k].0] = true;
            }
        }
    }

    // Off-page connectors: two short lines meeting at a point (the line leaves from there), their
    // other ends running back as the two long sides of the box.
    {
        let mut by_end: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let key = |p: [f64; 2]| ((p[0] / 0.5).round() as i64, (p[1] / 0.5).round() as i64);
        for (k, s) in segs.iter().enumerate() {
            by_end.entry(key(s.1)).or_default().push(k);
            by_end.entry(key(s.2)).or_default().push(k);
        }
        let at = |p: [f64; 2]| -> Vec<usize> {
            let (x, y) = key(p);
            let mut v: Vec<usize> = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy)))).filter_map(|q| by_end.get(&q)).flatten().copied().filter(|&k| dist(segs[k].1, p) < 0.3 || dist(segs[k].2, p) < 0.3).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let other = |k: usize, p: [f64; 2]| if dist(segs[k].1, p) < 0.3 { segs[k].2 } else { segs[k].1 };
        let mut done: Vec<[f64; 2]> = vec![];
        for k in 0..segs.len() {
            for tip in [segs[k].1, segs[k].2] {
                if gone[segs[k].0] || done.iter().any(|d| dist(*d, tip) < 1.0) {
                    continue;
                }
                let here = at(tip);
                let shorts: Vec<usize> = here.iter().copied().filter(|&q| (1.0..=10.0).contains(&dist(segs[q].1, segs[q].2)) && !gone[segs[q].0]).collect();
                'pair: for (x, &q1) in shorts.iter().enumerate() {
                    for &q2 in &shorts[x + 1..] {
                        let (p1, p2) = (other(q1, tip), other(q2, tip));
                        let (v1, v2) = (unit(sub(p1, tip)), unit(sub(p2, tip)));
                        // The point's way: between the two short lines; they lean back equally, 25° to 65° each.
                        let back = unit([v1[0] + v2[0], v1[1] + v2[1]]);
                        let half = (v1[0] * back[0] + v1[1] * back[1]).clamp(-1.0, 1.0).acos();
                        if !(25f64.to_radians()..=65f64.to_radians()).contains(&half) || (dist(p1, tip) / dist(p2, tip) - 1.0).abs() > 0.2 {
                            continue;
                        }
                        // Axis-aligned only.
                        if back[0].abs().min(back[1].abs()) > 0.1 {
                            continue;
                        }
                        let hgt = dist(p1, p2);
                        let long = |p: [f64; 2]| at(p).into_iter().filter(|&s| s != q1 && s != q2 && !gone[segs[s].0]).find(|&s| { let o = other(s, p); let v = sub(o, p); v[0].hypot(v[1]) >= 1.5 * hgt && (unit(v)[0] * back[0] + unit(v)[1] * back[1]) > 0.98 });
                        let (Some(l1), Some(l2)) = (long(p1), long(p2)) else { continue };
                        let depth = dist(other(l1, p1), p1).min(dist(other(l2, p2), p2)) + dist([(p1[0] + p2[0]) / 2.0, (p1[1] + p2[1]) / 2.0], tip);
                        // What is written in the box: the drawing it goes to, if one is there.
                        let (lo, hi) = (|i: usize| tip[i].min(tip[i] + back[i] * depth).min(p1[i].min(p2[i])), |i: usize| tip[i].max(tip[i] + back[i] * depth).max(p1[i].max(p2[i])));
                        let label: Vec<&(usize, [f64; 2], String)> = texts.iter().filter(|t| !gone[t.0] && (lo(0)..=hi(0)).contains(&t.1[0]) && (lo(1) - 0.5..=hi(1) + 0.5).contains(&t.1[1])).collect();
                        let reference = label.iter().map(|t| t.2.clone()).max_by_key(|s| (s.contains('-') && s.chars().any(|c| c.is_ascii_digit()), s.len())).unwrap_or_default();
                        for s in [q1, q2, l1, l2] {
                            gone[segs[s].0] = true;
                        }
                        // The far side of the box, if drawn.
                        let far = [tip[0] + back[0] * depth, tip[1] + back[1] * depth];
                        for s in at(other(l1, p1)).into_iter().chain(at(other(l2, p2))) {
                            if to_seg(far, segs[s].1, segs[s].2) < 0.6 * hgt + 0.3 {
                                gone[segs[s].0] = true;
                            }
                        }
                        for t in &label {
                            gone[t.0] = true;
                        }
                        // The symbol's port (its back) at the point, where the line leaves.
                        let ang = back[1].atan2(back[0]).to_degrees();
                        let centre = [tip[0] + back[0] * 7.0, tip[1] + back[1] * 7.0];
                        found.push(ins("offpage", centre, ang, (!reference.is_empty()).then_some(("REF", reference))));
                        done.push(tip);
                        break 'pair;
                    }
                }
            }
        }
    }

    // Valves drawn as one crossed outline: four corners, two of its sides the end caps (parallel,
    // of a length) and the other two crossing between them.
    for (qi, v) in &quads {
        if gone[*qi] {
            continue;
        }
        let (a, b, c, e) = (v[0], v[1], v[2], v[3]);
        // Which pair of opposite sides are the caps: the others must cross.
        let crosses = |p: [f64; 2], q: [f64; 2], r: [f64; 2], s2: [f64; 2]| {
            let side = |x: [f64; 2], y: [f64; 2], z: [f64; 2]| (y[0] - x[0]) * (z[1] - x[1]) - (y[1] - x[1]) * (z[0] - x[0]);
            side(p, q, r) * side(p, q, s2) < 0.0 && side(r, s2, p) * side(r, s2, q) < 0.0
        };
        let caps = if crosses(b, c, e, a) { Some(((a, b), (c, e))) } else if crosses(a, b, c, e) { Some(((b, c), (e, a))) } else { None };
        let Some(((p0, p1), (q0, q1))) = caps else { continue };
        let (la, lb) = (dist(p0, p1), dist(q0, q1));
        let (ua, ub) = (unit(sub(p1, p0)), unit(sub(q1, q0)));
        if !(1.5..=12.0).contains(&la) || (la - lb).abs() > 0.15 * la.max(lb) || (ua[0] * ub[1] - ua[1] * ub[0]).abs() > 0.08 {
            continue;
        }
        let (m1, m2) = ([(p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0], [(q0[0] + q1[0]) / 2.0, (q0[1] + q1[1]) / 2.0]);
        let sep = dist(m1, m2);
        if !(0.6 * la..=3.5 * la).contains(&sep) {
            continue;
        }
        gone[*qi] = true;
        let apex = [(m1[0] + m2[0]) / 2.0, (m1[1] + m2[1]) / 2.0];
        let axis = sub(m2, m1);
        let (sym, rot) = valve_kind(&mut gone, &circles, &opens, &rects, &domes, apex, sep, axis[0].abs() >= axis[1].abs(), true);
        found.push(ins(sym, apex, rot, None));
    }

    // Check valves drawn as a small box with a filled triangle in it, pointing the way of flow.
    for (ri, r) in &rects {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if gone[*ri] || !(1.5..=12.0).contains(&w) || !(1.5..=12.0).contains(&h) || w / h > 2.5 || h / w > 2.5 {
            continue;
        }
        let inside_box = |p: [f64; 2]| p[0] >= r[0] - 0.2 && p[0] <= r[2] + 0.2 && p[1] >= r[1] - 0.2 && p[1] <= r[3] + 0.2;
        let Some((ti, t)) = tris.iter().find(|(i, t)| !gone[*i] && filled.contains(i) && t.iter().all(|q| inside_box(*q))) else { continue };
        // Its point: the corner farthest from the other two's middle.
        let c = centroid(t);
        let tip = t.iter().copied().max_by(|x, y| dist(*x, c).total_cmp(&dist(*y, c))).unwrap_or(c);
        let way = sub(tip, c);
        let rot = if way[0].abs() >= way[1].abs() { if way[0] >= 0.0 { 0.0 } else { 180.0 } } else if way[1] >= 0.0 { 90.0 } else { 270.0 };
        gone[*ri] = true;
        gone[*ti] = true;
        found.push(ins("check", [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0], rot, None));
    }

    // Relief valves: two triangles meeting at a point at a right angle (an angle body), a spring
    // (a zigzag) rising from the point.
    for a in 0..tris.len() {
        for bi in a + 1..tris.len() {
            let ((ia, ta), (ib, tb)) = (&tris[a], &tris[bi]);
            if gone[*ia] || gone[*ib] {
                continue;
            }
            let Some(apex) = ta.iter().find(|p| tb.iter().any(|q| dist(**p, *q) < 0.2)).copied() else { continue };
            let (da, db) = (unit(sub(centroid(ta), apex)), unit(sub(centroid(tb), apex)));
            let sa = ta.iter().flat_map(|p| ta.iter().map(move |q| dist(*p, *q))).fold(0.0, f64::max);
            if !(1.5..=12.0).contains(&sa) || (da[0] * db[0] + da[1] * db[1]).abs() > 0.3 {
                continue;
            }
            // The spring: a path of several bends starting at the point, away from both triangles.
            let spring = opens.iter().find(|(i, p)| !gone[*i] && p.len() >= 5 && (dist(p[0], apex) < 0.3 || dist(p[p.len() - 1], apex) < 0.3));
            let Some((si, sp)) = spring else { continue };
            gone[*ia] = true;
            gone[*ib] = true;
            gone[*si] = true;
            // The symbol's inlet below and outlet to the side; its spring up.
            let far = if dist(sp[0], apex) < 0.3 { sp[sp.len() - 1] } else { sp[0] };
            let up = unit(sub(far, apex));
            let rot = if up[1].abs() >= up[0].abs() { if up[1] > 0.0 { 0.0 } else { 180.0 } } else if up[0] < 0.0 { 90.0 } else { 270.0 };
            found.push(ins("psv", apex, rot, None));
        }
    }

    // Tie-in and off-page arrows: a five-corner box with a point (a box with one end drawn to a
    // point), its words inside naming where the line goes.
    for (ai, v) in &arrows {
        if gone[*ai] {
            continue;
        }
        // The point: the corner whose neighbours are the two corners nearest each other in a line.
        let n = v.len();
        let tip_at = (0..n).find(|&k| {
            let (p, c, q) = (v[(k + n - 1) % n], v[k], v[(k + 1) % n]);
            let (u1, u2) = (unit(sub(p, c)), unit(sub(q, c)));
            let ang = (u1[0] * u2[0] + u1[1] * u2[1]).clamp(-1.0, 1.0).acos().to_degrees();
            (60.0..=130.0).contains(&ang) && { let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]; let ax = unit(sub(c, m)); ax[0].abs().min(ax[1].abs()) < 0.1 }
        });
        let Some(k) = tip_at else { continue };
        let tip = v[k];
        let base = [(v[(k + n - 1) % n][0] + v[(k + 1) % n][0]) / 2.0, (v[(k + n - 1) % n][1] + v[(k + 1) % n][1]) / 2.0];
        let ax = unit(sub(tip, base));
        let (x0, x1) = (v.iter().map(|p| p[0]).fold(f64::MAX, f64::min), v.iter().map(|p| p[0]).fold(f64::MIN, f64::max));
        let (y0, y1) = (v.iter().map(|p| p[1]).fold(f64::MAX, f64::min), v.iter().map(|p| p[1]).fold(f64::MIN, f64::max));
        let (w, h) = (x1 - x0, y1 - y0);
        if w.min(h) < 2.0 || w.max(h) > 120.0 || w.max(h) < 1.8 * w.min(h) {
            continue;
        }
        let mut label: Vec<&(usize, [f64; 2], String)> = texts.iter().filter(|t| !gone[t.0] && t.1[0] >= x0 - 0.5 && t.1[0] <= x1 + 0.5 && t.1[1] >= y0 - 0.5 && t.1[1] <= y1 + 0.5).collect();
        if label.is_empty() {
            continue;
        }
        label.sort_by(|a, b| b.1[1].total_cmp(&a.1[1]));
        let reference = label.iter().map(|t| t.2.clone()).collect::<Vec<_>>().join(" ");
        gone[*ai] = true;
        label.iter().for_each(|t| gone[t.0] = true);
        // A line leaving from the point goes on: the connector's port at the point (its own
        // drawing points along +x), or at its back when the line comes in to the back.
        let mut ang = ax[1].atan2(ax[0]).to_degrees();
        let mut centre = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        // 0.13.2: the symbol is smaller than a long drawn arrow; placed so that its connection
        // is where the line touching the arrow ends (at its point or its back), it joins it.
        let on_arrow = |q: [f64; 2]| q[0] > x0 - 2.0 && q[0] < x1 + 2.0 && q[1] > y0 - 2.0 && q[1] < y1 + 2.0;
        let touching = opens.iter().filter(|(i, pts)| !gone[*i] && pts.len() >= 2).flat_map(|(_, pts)| [(pts[0], pts[1]), (pts[pts.len() - 1], pts[pts.len() - 2])]).filter(|(e, next)| on_arrow(*e) && !on_arrow(*next)).min_by(|a, b| dist(a.0, centre).total_cmp(&dist(b.0, centre)));
        if let Some((e, _)) = touching {
            let dir = unit(sub(centre, e));
            if dir[0].is_finite() && dir[1].is_finite() && (dir[0] != 0.0 || dir[1] != 0.0) {
                centre = [e[0] + 7.0 * dir[0], e[1] + 7.0 * dir[1]];
                ang = dir[1].atan2(dir[0]).to_degrees();
            }
        }
        found.push(ins("offpage", centre, ang, Some(("REF", reference))));
    }

    // Tie-in points drawn as a small box with their number ("TP-3251", "TIE-IN 12").
    for (ri, r) in &rects {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if gone[*ri] || !(4.0..=40.0).contains(&w) || !(3.0..=16.0).contains(&h) {
            continue;
        }
        let words: Vec<&(usize, [f64; 2], String)> = texts.iter().filter(|t| !gone[t.0] && t.1[0] > r[0] - 0.5 && t.1[0] < r[2] + 0.5 && t.1[1] > r[1] - 0.5 && t.1[1] < r[3] + 0.5).collect();
        let tp = words.iter().find(|t| { let u = t.2.trim().to_uppercase(); (u.starts_with("TP") || u.starts_with("TIE-IN") || u.starts_with("TI-")) && u.chars().any(|c| c.is_ascii_digit() || c == 'X') && u.len() <= 24 });
        let Some(tp) = tp else { continue };
        gone[*ri] = true;
        words.iter().for_each(|t| gone[t.0] = true);
        let label = tp.2.trim().to_uppercase().replace("TIE-IN ", "TP-");
        found.push(ins("tiein", [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0], 0.0, Some(("TAG", label))));
    }

    // Equipment drawn as a labelled box (a block P&ID): its words name it ("OIL TANK", "AIR
    // COOLER"), a tag among them; the symbol is chosen from the words and sized to the box.
    for (ri, r) in &rects {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if gone[*ri] || w < 12.0 || h < 8.0 || w > 260.0 || h > 200.0 {
            continue;
        }
        let words: Vec<&(usize, [f64; 2], String)> = texts.iter().filter(|t| !gone[t.0] && t.1[0] > r[0] && t.1[0] < r[2] && t.1[1] > r[1] && t.1[1] < r[3]).collect();
        if words.is_empty() || words.len() > 8 {
            continue;
        }
        // Nothing else drawn inside (a box round a group of symbols is a package or a zone).
        let busy = found.iter().any(|f| matches!(f, Ent::Insert { p, .. } if p[0] * mm > r[0] && p[0] * mm < r[2] && p[1] * mm > r[1] && p[1] * mm < r[3]));
        if busy {
            continue;
        }
        let mut lines: Vec<&&(usize, [f64; 2], String)> = words.iter().collect();
        lines.sort_by(|a, b| b.1[1].total_cmp(&a.1[1]));
        // The first line names it ("OIL TANK", then "ELECTRIC HEATER" as a detail of it).
        let Some(sym) = lines.first().and_then(|t| equipment_by_words(&t.2)) else { continue };
        // Its tag: a word with letters, a dash and a number or placeholder ("KM-XXX", "210-V-0101A").
        let tag = lines.iter().flat_map(|t| t.2.split_whitespace()).find(|x| x.contains('-') && x.len() >= 4 && x.chars().any(|c| c.is_ascii_digit() || c == 'X') && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/')).map(|x| x.to_string());
        let desc = lines.first().map(|t| t.2.clone()).unwrap_or_default();
        let def = symbols::get(sym).map_or((10.0, 10.0), |s| (s.w, s.h));
        let k = (w / def.0).min(h / def.1).clamp(0.5, 6.0);
        gone[*ri] = true;
        let mut attribs = vec![
            Attrib { tag: "DESC".into(), value: desc, p: [r[0] / mm, r[1] / mm], h: 2.5 / mm, visible: false },
            Attrib { tag: "BOX".into(), value: format!("{} {} {} {}", r[0] / mm, r[1] / mm, r[2] / mm, r[3] / mm), p: [r[0] / mm, r[1] / mm], h: 2.5 / mm, visible: false },
        ];
        if let Some(t) = tag {
            attribs.push(Attrib { tag: "TAG".into(), value: t, p: [r[0] / mm, r[1] / mm], h: 2.5 / mm, visible: false });
        }
        // The tag and words stay on the drawing; the box is the symbol now.
        found.push(Ent::Insert { name: format!("{SHAPE}{sym}"), p: [(r[0] + r[2]) / 2.0 / mm, (r[1] + r[3]) / 2.0 / mm], sx: k, sy: k, rot: 0.0, attribs });
    }

    // Equipment drawn as a plain box with its tag beside it (0.13.2): no words inside naming it,
    // but a tag just outside (or inside) and a line ending on its edge: equipment whose kind is
    // not set, a box with a connection on each side.
    for (ri, r) in &rects {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if gone[*ri] || w < 8.0 || h < 6.0 || w > 260.0 || h > 200.0 {
            continue;
        }
        let busy = found.iter().any(|f| matches!(f, Ent::Insert { p, .. } if p[0] * mm > r[0] && p[0] * mm < r[2] && p[1] * mm > r[1] && p[1] * mm < r[3]));
        if busy {
            continue;
        }
        // Words inside other than a tag make it something else (a table cell, a note's box).
        let inside: Vec<&(usize, [f64; 2], String)> = texts.iter().filter(|t| !gone[t.0] && t.1[0] > r[0] && t.1[0] < r[2] && t.1[1] > r[1] && t.1[1] < r[3]).collect();
        if inside.iter().any(|t| !crate::convert::tag_like(&t.2)) || inside.len() > 1 {
            continue;
        }
        // The tag: inside, else the nearest tag-like text within a little of the box's edge.
        let gap = |q: [f64; 2]| { let dx = (r[0] - q[0]).max(q[0] - r[2]).max(0.0); let dy = (r[1] - q[1]).max(q[1] - r[3]).max(0.0); dx.hypot(dy) };
        let tag = inside.first().map(|t| t.2.trim().to_string()).or_else(|| {
            texts.iter().filter(|t| !gone[t.0] && crate::convert::tag_like(&t.2) && gap(t.1) <= 6.0_f64.max(0.5 * h)).min_by(|a, b| gap(a.1).total_cmp(&gap(b.1))).map(|t| t.2.trim().to_string())
        });
        let Some(tag) = tag else { continue };
        // A line ends on its edge: it is connected, not a frame or a legend's box.
        let edge = |q: [f64; 2]| { let m = 1.5; q[0] > r[0] - m && q[0] < r[2] + m && q[1] > r[1] - m && q[1] < r[3] + m && (q[0] - r[0]).abs().min((q[0] - r[2]).abs()).min((q[1] - r[1]).abs()).min((q[1] - r[3]).abs()) < m };
        if !opens.iter().any(|(i, pts)| !gone[*i] && pts.len() >= 2 && (edge(pts[0]) || edge(pts[pts.len() - 1]))) {
            continue;
        }
        // The drawing shows a box: a box it is, its connections on its edges. What its letters
        // suggest ("V-201" a vessel) is a guess, kept for the review, not drawn.
        let sym = "equip_box";
        let def = symbols::get(sym).map_or((24.0, 16.0), |s| (s.w, s.h));
        let k = (w / def.0).min(h / def.1).clamp(0.3, 6.0);
        gone[*ri] = true;
        let attribs = vec![
            Attrib { tag: "BOX".into(), value: format!("{} {} {} {}", r[0] / mm, r[1] / mm, r[2] / mm, r[3] / mm), p: [r[0] / mm, r[1] / mm], h: 2.5 / mm, visible: false },
            Attrib { tag: "TAG".into(), value: tag, p: [r[0] / mm, r[1] / mm], h: 2.5 / mm, visible: false },
        ];
        found.push(Ent::Insert { name: format!("{SHAPE}{sym}"), p: [(r[0] + r[2]) / 2.0 / mm, (r[1] + r[3]) / 2.0 / mm], sx: k, sy: k, rot: 0.0, attribs });
    }

    // Orifice plates: two short parallel bars close together across a line (the plate between
    // its flanges), the line passing through their middle.
    {
        let len = |k: usize| dist(segs[k].1, segs[k].2);
        let short: Vec<usize> = (0..segs.len()).filter(|&k| (2.5..=9.0).contains(&len(k))).collect();
        let mut taken: Vec<usize> = vec![];
        for &a in &short {
            if taken.contains(&a) || gone[segs[a].0] {
                continue;
            }
            let (_, a0, a1) = segs[a];
            let ua = unit(sub(a1, a0));
            let ma = [(a0[0] + a1[0]) / 2.0, (a0[1] + a1[1]) / 2.0];
            let mate = grid.near(ma, 4.0).into_iter().find(|&b| {
                if b == a || taken.contains(&b) || gone[segs[b].0] || !short.contains(&b) {
                    return false;
                }
                let (_, b0, b1) = segs[b];
                let ub = unit(sub(b1, b0));
                let mb = [(b0[0] + b1[0]) / 2.0, (b0[1] + b1[1]) / 2.0];
                let d = sub(mb, ma);
                let across = (d[0] * ua[1] - d[1] * ua[0]).abs();
                let along = (d[0] * ua[0] + d[1] * ua[1]).abs();
                (ua[0] * ub[1] - ua[1] * ub[0]).abs() < 0.05 && (len(a) - len(b)).abs() < 0.2 * len(a) && (0.6..=3.0).contains(&across) && along < 0.3
            });
            let Some(b) = mate else { continue };
            let (_, b0, b1) = segs[b];
            let c = [(ma[0] + (b0[0] + b1[0]) / 2.0) / 2.0, (ma[1] + (b0[1] + b1[1]) / 2.0) / 2.0];
            // A line through the middle, across the bars.
            let through = opens.iter().any(|(i, pts)| *i != segs[a].0 && *i != segs[b].0 && !gone[*i] && pts.windows(2).any(|w| { let v = unit(sub(w[1], w[0])); (v[0] * ua[0] + v[1] * ua[1]).abs() < 0.1 && to_seg(c, w[0], w[1]) < 0.4 }));
            if !through {
                continue;
            }
            taken.extend([a, b]);
            gone[segs[a].0] = true;
            gone[segs[b].0] = true;
            // The symbol along the line: bars across x (vertical) mean a line along x.
            let rot = if ua[1].abs() > ua[0].abs() { 0.0 } else { 90.0 };
            // Two bars across a line with a bracketed number beside them ("(5021B)") are a
            // connection, a tie-in point numbered in brackets (0.13.2), not an orifice plate.
            let tp = texts.iter().filter(|t| !gone[t.0] && dist(t.1, c) < 12.0).filter_map(|t| {
                let v = t.2.trim();
                let inner = v.strip_prefix('(')?.strip_suffix(')')?.trim();
                ((2..=16).contains(&inner.len()) && inner.chars().any(|ch| ch.is_ascii_digit() || ch == 'X') && inner.chars().all(|ch| ch.is_ascii_alphanumeric() || "-/ ".contains(ch))).then(|| (t.0, inner.to_string(), dist(t.1, c)))
            }).min_by(|a, b| a.2.total_cmp(&b.2));
            match tp {
                Some((ti, number, _)) => {
                    gone[ti] = true;
                    found.push(ins("tiein", c, rot, Some(("TAG", number))));
                }
                None => found.push(ins("orifice", c, rot, None)),
            }
        }
    }

    // Pumps: a plain circle with a pump's tag beside it.
    for b in circles.iter().filter(|b| !b.fill && (4.0..=15.0).contains(&b.r)) {
        if gone[b.i] {
            continue;
        }
        let tag = texts.iter().filter(|t| !gone[t.0] && dist(t.1, b.c) < 4.0 * b.r).min_by(|x, y| dist(x.1, b.c).total_cmp(&dist(y.1, b.c)));
        let Some(t) = tag else { continue };
        let (pre, num, _) = crate::tags::split(&t.2);
        if !(pre.eq_ignore_ascii_case("P") && num.is_some()) {
            continue;
        }
        kill(&mut gone, b);
        inside(&opens, &mut gone, b.c, 1.8 * b.r);
        found.push(ins("pump_cent", b.c, 0.0, None));
    }

    let count = found.len();
    if count > 0 {
        let mut ents = vec![];
        let mut layers = vec![];
        let mut styles = vec![];
        let had = !d.styles.is_empty();
        for (i, e) in std::mem::take(&mut d.ents).into_iter().enumerate() {
            if !gone[i] {
                ents.push(e);
                layers.push(d.layers.get(i).cloned().unwrap_or_default());
                styles.push(d.style(i));
            }
        }
        for e in found {
            ents.push(e);
            layers.push("SHAPES".into());
            styles.push(Default::default());
        }
        d.ents = ents;
        d.layers = layers;
        d.styles = if had { styles } else { vec![] };
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(d: &Dxf) -> Vec<String> {
        d.ents.iter().filter_map(|e| match e { Ent::Insert { name, .. } => Some(name.clone()), _ => None }).collect()
    }

    #[test]
    fn shapes_on_a_pdf_page_become_symbols() {
        let (mut d, _) = crate::pdfin::read(&crate::pdfin::tests::sample(true), 0).unwrap();
        let before = d.ents.len();
        assert_eq!(recognise(&mut d), 2);
        let n = names(&d);
        assert!(n.contains(&"~inst_field".to_string()) && n.contains(&"~gate".to_string()), "{n:?}");
        // The bubble's tag from the two texts inside it; those texts and the shapes are gone.
        let tag = d.ents.iter().find_map(|e| match e { Ent::Insert { name, attribs, .. } if name == "~inst_field" => attribs.first().map(|a| a.value.clone()), _ => None });
        assert_eq!(tag.as_deref(), Some("FIC-101"));
        assert!(!d.ents.iter().any(|e| matches!(e, Ent::Text { s, .. } if s == "FIC")));
        assert!(d.ents.len() < before);
        assert_eq!(d.ents.len(), d.layers.len());
        // The valve sits at the triangles' shared point.
        let at = d.ents.iter().find_map(|e| match e { Ent::Insert { name, p, .. } if name == "~gate" => Some(*p), _ => None }).unwrap();
        assert!((at[0] - 296.0).abs() < 1e-6 && (at[1] - 200.0).abs() < 1e-6);
    }

    fn poly(pts: &[[f64; 2]], closed: bool, fill: bool) -> Ent {
        Ent::Poly { pts: pts.to_vec(), closed, fill }
    }

    fn circle_pts(c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
        (0..24).map(|k| { let a = k as f64 * std::f64::consts::TAU / 24.0; [c[0] + r * a.cos(), c[1] + r * a.sin()] }).collect()
    }

    fn text(p: [f64; 2], s: &str) -> Ent {
        Ent::Text { p, h: 2.5, s: s.into(), rot: 0.0, anchor: 1 }
    }

    #[test]
    fn each_kind_of_shape_is_told_apart() {
        // In millimetres: a shared display, a panel instrument, a vertical globe valve, a ball
        // valve, a control valve with its stem down, a pump, and a circle with no tag (left alone).
        let mut ents = vec![
            Ent::Circle { c: [20.0, 100.0], r: 5.5 },
            poly(&[[14.5, 94.5], [25.5, 94.5], [25.5, 105.5], [14.5, 105.5]], true, false),
            text([20.0, 101.5], "TI"),
            text([20.0, 97.5], "205"),
            poly(&circle_pts([50.0, 100.0], 5.5), true, false),
            poly(&[[44.5, 100.0], [55.5, 100.0]], false, false),
            text([50.0, 102.0], "PIC"),
            text([50.0, 97.0], "7"),
            // Globe, vertical: triangles above and below (100, 50).
            poly(&[[97.5, 46.0], [102.5, 46.0], [100.0, 50.0]], true, false),
            poly(&[[97.5, 54.0], [102.5, 54.0], [100.0, 50.0]], true, false),
            poly(&circle_pts([100.0, 50.0], 1.3), true, true),
            // Ball, horizontal at (130, 50).
            poly(&[[126.0, 47.5], [126.0, 52.5], [130.0, 50.0]], true, false),
            poly(&[[134.0, 47.5], [134.0, 52.5], [130.0, 50.0]], true, false),
            Ent::Circle { c: [130.0, 50.0], r: 1.7 },
            // Control valve at (160, 50), stem down to an arc.
            poly(&[[156.0, 47.5], [156.0, 52.5], [160.0, 50.0]], true, false),
            poly(&[[164.0, 47.5], [164.0, 52.5], [160.0, 50.0]], true, false),
            poly(&[[160.0, 50.0], [160.0, 45.0]], false, false),
            poly(&[[157.0, 45.0], [158.0, 43.0], [160.0, 42.0], [162.0, 43.0], [163.0, 45.0]], false, false),
            // Pump at (200, 50) with its tag below and its base.
            poly(&circle_pts([200.0, 50.0], 6.0), true, false),
            poly(&[[195.5, 46.0], [194.0, 42.0], [206.0, 42.0], [204.5, 46.0]], false, false),
            text([200.0, 36.0], "P-101A"),
            // A circle on its own.
            Ent::Circle { c: [250.0, 50.0], r: 6.0 },
            // A pipe, which stays.
            poly(&[[60.0, 50.0], [126.0, 50.0]], false, false),
        ];
        ents.push(text([250.0, 70.0], "NOTE 1"));
        let layers = vec!["0".to_string(); ents.len()];
        let mut d = Dxf { mm: 1.0, ents, layers, ..Dxf::default() };
        assert_eq!(recognise(&mut d), 6);
        let got: Vec<(String, f64, String)> = d.ents.iter().filter_map(|e| match e { Ent::Insert { name, rot, attribs, .. } => Some((name.clone(), *rot, attribs.first().map(|a| a.value.clone()).unwrap_or_default())), _ => None }).collect();
        for want in [("~inst_dcs", 0.0, "TI-205"), ("~inst_panel", 0.0, "PIC-7"), ("~globe", 90.0, ""), ("~ball", 0.0, ""), ("~cv_pneu", 180.0, ""), ("~pump_cent", 0.0, "")] {
            assert!(got.iter().any(|g| g.0 == want.0 && g.1 == want.1 && g.2 == want.2), "{want:?} in {got:?}");
        }
        // The pipe, the lone circle, the pump's tag and the note stay; the pump's base and the
        // actuator went with their shapes.
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Poly { pts, .. } if pts.len() == 2 && pts[0] == [60.0, 50.0])));
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Circle { c, .. } if c[0] == 250.0)));
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Text { s, .. } if s == "P-101A")));
        assert!(!d.ents.iter().any(|e| matches!(e, Ent::Poly { pts, .. } if pts.len() == 4 && pts[0] == [195.5, 46.0])));
        assert!(!d.ents.iter().any(|e| matches!(e, Ent::Poly { pts, .. } if pts.len() == 5)));
    }

    fn seg(a: [f64; 2], b: [f64; 2]) -> Ent {
        poly(&[a, b], false, false)
    }

    fn arc(c: [f64; 2], r: f64, from: f64, to: f64) -> Ent {
        let n = 14;
        poly(&(0..=n).map(|k| { let a = (from + (to - from) * k as f64 / n as f64).to_radians(); [c[0] + r * a.cos(), c[1] + r * a.sin()] }).collect::<Vec<_>>(), false, false)
    }

    fn lt(p: [f64; 2], s: &str) -> Ent {
        Ent::Text { p, h: 3.0, s: s.into(), rot: 0.0, anchor: 0 }
    }

    /// Valve parts as a PDF draws them: two caps and the X between them, each a loose line.
    fn bow(c: [f64; 2], half: f64, wide: f64, horiz: bool) -> Vec<Ent> {
        let p = |a: f64, b: f64| if horiz { [c[0] + a, c[1] + b] } else { [c[0] + b, c[1] + a] };
        vec![seg(p(-half, -wide), p(-half, wide)), seg(p(half, -wide), p(half, wide)), seg(p(-half, -wide), p(half, wide)), seg(p(-half, wide), p(half, -wide))]
    }

    #[test]
    fn shapes_drawn_as_loose_lines_are_recognised() {
        let mut ents = vec![
            // A shared display: a circle in two halves, a line across, a square of four lines, its
            // number written with a space.
            arc([20.0, 100.0], 6.35, 0.0, 180.0),
            arc([20.0, 100.0], 6.35, 180.0, 360.0),
            seg([13.65, 100.0], [26.35, 100.0]),
            seg([13.65, 106.35], [26.35, 106.35]),
            seg([13.65, 93.65], [26.35, 93.65]),
            seg([13.65, 93.65], [13.65, 106.35]),
            seg([26.35, 93.65], [26.35, 106.35]),
            lt([16.0, 101.5], "PAHH"),
            lt([15.0, 96.0], "1501 A"),
            // A field instrument: a circle drawn as one path that comes back to its start, unclosed.
            poly(&(0..=24).map(|k| { let a = k as f64 * std::f64::consts::TAU / 24.0; [60.0 + 6.35 * a.cos(), 100.0 + 6.35 * a.sin()] }).collect::<Vec<_>>(), false, false),
            lt([57.0, 101.5], "PT"),
            lt([55.0, 96.0], "1502 A"),
            // A bubble of three lines: letters, number, suffix.
            poly(&circle_pts([230.0, 100.0], 6.35), true, false),
            lt([227.0, 103.0], "FZI"),
            lt([226.0, 99.0], "2401"),
            lt([227.5, 95.0], "02B"),
            // A revision mark: one triangle with its revision, not a valve.
            poly(&[[100.0, 100.0], [106.0, 100.0], [103.0, 105.0], [100.0, 100.0]], false, false),
            lt([101.5, 101.0], "B3"),
        ];
        // A ball valve across the page: caps, the X, a small circle in the middle.
        ents.extend(bow([40.0, 50.0], 3.8, 1.9, true));
        ents.push(arc([40.0, 50.0], 1.5, 0.0, 359.0));
        // A double-ball valve up the page in a box: its diagonals broken by two balls; and a hand
        // valve beside it with a small handle (not a control valve).
        ents.extend([
            seg([68.1, 46.2], [71.9, 46.2]), seg([68.1, 53.8], [71.9, 53.8]),
            seg([68.1, 46.2], [69.3, 48.5]), seg([71.9, 53.8], [70.7, 51.5]),
            seg([71.9, 46.2], [70.7, 48.5]), seg([68.1, 53.8], [69.3, 51.5]),
            seg([68.1, 46.2], [68.1, 53.8]), seg([71.9, 46.2], [71.9, 53.8]),
        ]);
        ents.push(arc([70.0, 49.0], 0.95, 0.0, 359.0));
        ents.push(arc([70.0, 51.0], 0.95, 0.0, 359.0));
        ents.extend(bow([76.0, 50.0], 2.2, 1.25, true));
        ents.extend([seg([76.0, 50.0], [76.3, 52.0]), seg([76.3, 52.0], [75.4, 52.0]), seg([75.4, 52.0], [75.7, 50.0])]);
        // Two interlocks of a lattice: their edges drawn in pieces, one line a cell.
        for (cx, tag) in [(120.0, "I-201"), (132.7, "I-202")] {
            let s = 6.35;
            ents.extend([seg([cx - s, 80.0], [cx, 80.0 + s]), seg([cx, 80.0 + s], [cx + s, 80.0]), seg([cx + s, 80.0], [cx, 80.0 - s]), seg([cx, 80.0 - s], [cx - s, 80.0])]);
            ents.push(lt([cx - 5.0, 79.0], tag));
        }
        // An off-page connector: a long box with its point on the right, where a line leaves.
        ents.extend([seg([150.0, 50.0], [196.0, 50.0]), seg([150.0, 55.0], [196.0, 55.0]), seg([196.0, 50.0], [198.5, 52.5]), seg([198.5, 55.0 - 2.5], [196.0, 55.0]), seg([150.0, 50.0], [150.0, 55.0]), seg([198.5, 52.5], [210.0, 52.5])]);
        ents.push(lt([152.0, 51.5], "4410"));
        ents.push(lt([162.0, 51.5], "DS-PID-2002"));
        let layers = vec!["PDF".to_string(); ents.len()];
        let mut d = Dxf { mm: 1.0, ents, layers, ..Dxf::default() };
        recognise(&mut d);
        let got: Vec<(String, [f64; 2], f64, String)> = d.ents.iter().filter_map(|e| match e { Ent::Insert { name, p, rot, attribs, .. } => Some((name.clone(), *p, *rot, attribs.first().map(|a| a.value.clone()).unwrap_or_default())), _ => None }).collect();
        let has = |n: &str, at: [f64; 2], tag: &str| got.iter().any(|g| g.0 == n && dist(g.1, at) < 0.6 && g.3 == tag);
        assert!(has("~inst_dcs", [20.0, 100.0], "PAHH-1501A"), "{got:?}");
        assert!(has("~inst_field", [60.0, 100.0], "PT-1502A"), "{got:?}");
        assert!(has("~ball", [40.0, 50.0], ""), "{got:?}");
        assert!(got.iter().any(|g| g.0 == "~ball" && dist(g.1, [70.0, 50.0]) < 0.6 && g.2 == 90.0), "the boxed double-ball valve, up the page: {got:?}");
        assert!(has("~gate", [76.0, 50.0], ""), "a hand valve's small handle is not an actuator: {got:?}");
        assert!(has("~inst_interlock", [120.0, 80.0], "I-201") && has("~inst_interlock", [132.7, 80.0], "I-202"), "{got:?}");
        assert!(got.iter().any(|g| g.0 == "~offpage" && dist(g.1, [191.5, 52.5]) < 0.6 && g.2 == 180.0 && g.3 == "DS-PID-2002"), "{got:?}");
        assert!(has("~inst_field", [230.0, 100.0], "FZI-2401-02B"), "{got:?}");
        assert_eq!(got.len(), 9, "the revision triangle is not a valve: {got:?}");
        // The lines they were drawn with are gone; the line leaving the connector stays.
        assert!(!d.ents.iter().any(|e| matches!(e, Ent::Poly { pts, .. } if pts.len() == 2 && pts[0] == [68.1, 46.2])));
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Poly { pts, .. } if pts.len() == 2 && pts[1] == [210.0, 52.5])));
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Text { s, .. } if s == "B3")));
        assert_eq!(d.ents.len(), d.layers.len());
    }

    #[test]
    fn a_drawing_with_nothing_to_recognise_is_left_alone() {
        let mut d = crate::dxfin::read(crate::dxfin::tests::SAMPLE).unwrap();
        let n = d.ents.len();
        assert_eq!(recognise(&mut d), 0);
        assert_eq!(d.ents.len(), n);
    }
}
