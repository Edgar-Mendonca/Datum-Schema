//! Drafting (0.11.16): drawing objects drawn on a sheet's drawing layer (line, polyline,
//! rectangle, circle, arc, text), the points a pointer snaps to on them (end, middle, centre,
//! quadrant, intersection, perpendicular, nearest), and the changes made to them (move and copy,
//! rotate, scale, mirror, offset, rectangular and polar arrays, trim, extend, fillet).
//!
//! Sheet millimetres, y down. Angles a user gives are counter-clockwise on the sheet, as drawn;
//! an arc runs from `a0` to `a1` clockwise from +x (as `drawing::Geom::Arc`).

use crate::drawing::{bbox, Drawing, Geom, Shape, Style};
use crate::model::Project;
use serde::{Deserialize, Serialize};

type Pt = [f64; 2];

/// The layer drafted objects go on.
pub const DRAFTING: &str = "Drafting";
/// At most this many objects made by one change (an array, copies).
const MAX_MADE: usize = 20_000;

// ---------------------------------------------------------------- geometry

fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: Pt, k: f64) -> Pt {
    [a[0] * k, a[1] * k]
}
fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn len(a: Pt) -> f64 {
    a[0].hypot(a[1])
}
fn dist(a: Pt, b: Pt) -> f64 {
    len(sub(a, b))
}
fn unit(a: Pt) -> Pt {
    let l = len(a);
    if l > 0.0 { mul(a, 1.0 / l) } else { [1.0, 0.0] }
}
/// The direction of an angle (degrees, clockwise from +x as the sheet's y runs down).
fn dir(deg: f64) -> Pt {
    let r = deg.to_radians();
    [r.cos(), r.sin()]
}
fn ang(v: Pt) -> f64 {
    v[1].atan2(v[0]).to_degrees().rem_euclid(360.0)
}
fn on_circle(c: Pt, r: f64, deg: f64) -> Pt {
    add(c, mul(dir(deg), r))
}
/// The nearest point to p on the segment a-b, and its parameter (0 at a, 1 at b).
fn foot(p: Pt, a: Pt, b: Pt) -> (Pt, f64) {
    let d = sub(b, a);
    let l2 = dot(d, d);
    let t = if l2 > 0.0 { (dot(sub(p, a), d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (add(a, mul(d, t)), t)
}

/// One stroke of a shape: a straight piece, or a piece of a circle from `a0` through `span`
/// degrees (a whole circle: 360).
#[derive(Clone, Copy, Debug)]
enum Edge {
    Seg(Pt, Pt),
    Arc { c: Pt, r: f64, a0: f64, span: f64 },
}

fn arc_span(a0: f64, a1: f64) -> f64 {
    let s = (a1 - a0).rem_euclid(360.0);
    if s < 1e-9 { 360.0 } else { s }
}

fn edges(s: &Shape) -> Vec<Edge> {
    match &s.g {
        Geom::Line { p, closed } => {
            let mut v: Vec<Edge> = p.windows(2).map(|w| Edge::Seg(w[0], w[1])).collect();
            if *closed && p.len() > 2 {
                v.push(Edge::Seg(p[p.len() - 1], p[0]));
            }
            v
        }
        Geom::Circle { c, r } => vec![Edge::Arc { c: *c, r: *r, a0: 0.0, span: 360.0 }],
        Geom::Arc { c, r, a0, a1 } => vec![Edge::Arc { c: *c, r: *r, a0: a0.rem_euclid(360.0), span: arc_span(*a0, *a1) }],
        Geom::Text { .. } | Geom::Image { .. } => vec![],
    }
}

/// Is the angle on the arc from a0 through span?
fn within(deg: f64, a0: f64, span: f64) -> bool {
    span >= 360.0 - 1e-9 || (deg - a0).rem_euclid(360.0) <= span + 1e-7
}

/// Where a line through p in direction d meets a circle: the parameters along d.
fn line_circle(p: Pt, d: Pt, c: Pt, r: f64) -> Vec<f64> {
    let f = sub(p, c);
    let (a, b, cc) = (dot(d, d), 2.0 * dot(f, d), dot(f, f) - r * r);
    if a < 1e-18 {
        return vec![];
    }
    let disc = b * b - 4.0 * a * cc;
    if disc < -1e-12 {
        return vec![];
    }
    let q = disc.max(0.0).sqrt();
    if q < 1e-12 { vec![-b / (2.0 * a)] } else { vec![(-b - q) / (2.0 * a), (-b + q) / (2.0 * a)] }
}

/// Where two strokes cross.
fn meet(x: &Edge, y: &Edge) -> Vec<Pt> {
    match (x, y) {
        (Edge::Seg(a, b), Edge::Seg(c, d)) => {
            let (r, s) = (sub(*b, *a), sub(*d, *c));
            let den = cross(r, s);
            if den.abs() < 1e-12 {
                return vec![];
            }
            let t = cross(sub(*c, *a), s) / den;
            let u = cross(sub(*c, *a), r) / den;
            if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u) { vec![add(*a, mul(r, t))] } else { vec![] }
        }
        (Edge::Seg(a, b), Edge::Arc { c, r, a0, span }) | (Edge::Arc { c, r, a0, span }, Edge::Seg(a, b)) => line_circle(*a, sub(*b, *a), *c, *r)
            .into_iter()
            .filter(|t| (-1e-9..=1.0 + 1e-9).contains(t))
            .map(|t| add(*a, mul(sub(*b, *a), t)))
            .filter(|q| within(ang(sub(*q, *c)), *a0, *span))
            .collect(),
        (Edge::Arc { c: c1, r: r1, a0: s1, span: w1 }, Edge::Arc { c: c2, r: r2, a0: s2, span: w2 }) => {
            let d = dist(*c1, *c2);
            if d < 1e-9 || d > r1 + r2 + 1e-9 || d < (r1 - r2).abs() - 1e-9 {
                return vec![];
            }
            let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
            let h = (r1 * r1 - a * a).max(0.0).sqrt();
            let u = unit(sub(*c2, *c1));
            let m = add(*c1, mul(u, a));
            let n = [-u[1], u[0]];
            let pts = if h < 1e-9 { vec![m] } else { vec![add(m, mul(n, h)), sub(m, mul(n, h))] };
            pts.into_iter().filter(|q| within(ang(sub(*q, *c1)), *s1, *w1) && within(ang(sub(*q, *c2)), *s2, *w2)).collect()
        }
    }
}

// ---------------------------------------------------------------- snapping

/// Which snaps are on (all but Nearest unless the window says otherwise).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snaps {
    #[serde(default = "on")]
    pub end: bool,
    #[serde(default = "on")]
    pub mid: bool,
    #[serde(default = "on")]
    pub cen: bool,
    #[serde(default = "on")]
    pub quad: bool,
    #[serde(default = "on")]
    pub int: bool,
    #[serde(default = "on")]
    pub perp: bool,
    #[serde(default)]
    pub near: bool,
}
fn on() -> bool {
    true
}
impl Default for Snaps {
    fn default() -> Self {
        Self { end: true, mid: true, cen: true, quad: true, int: true, perp: true, near: false }
    }
}

/// A point snapped to, and what it is ("end", "mid", "cen", "quad", "int", "perp", "near").
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snap {
    pub p: Pt,
    pub k: &'static str,
}

/// The point the pointer at p snaps to within `tol` mm on the drawing's shown objects: an end,
/// middle, centre, quadrant or intersection first (the nearest), else the foot of the
/// perpendicular from `from` (the point before, while drawing), else the nearest point on a line.
pub fn snap(d: &Drawing, p: Pt, tol: f64, from: Option<Pt>, on: &Snaps) -> Option<Snap> {
    let tol = if tol.is_finite() { tol.clamp(0.01, 50.0) } else { 1.0 };
    let shown = |s: &Shape| d.layers.get(s.layer as usize).is_none_or(|l| l.show);
    let near: Vec<&Shape> = d.shapes.iter().filter(|s| shown(s)).filter(|s| { let b = bbox(s); p[0] >= b[0] - tol && p[0] <= b[2] + tol && p[1] >= b[1] - tol && p[1] <= b[3] + tol }).take(600).collect();
    let mut best: Option<(f64, Snap)> = None;
    // On the same point, an end before a crossing, a centre, a quadrant, a middle.
    let rank = |k: &str| ["end", "int", "cen", "quad", "mid"].iter().position(|x| *x == k).unwrap_or(9);
    let mut take = |q: Pt, k: &'static str| {
        let dd = dist(q, p);
        if dd <= tol && best.as_ref().is_none_or(|b| dd < b.0 - 1e-9 || (dd < b.0 + 1e-9 && rank(k) < rank(b.1.k))) {
            best = Some((dd, Snap { p: q, k }));
        }
    };
    let mut es: Vec<Edge> = vec![];
    for s in &near {
        if let Geom::Text { p: q, .. } = &s.g {
            if on.end {
                take(*q, "end");
            }
        }
        for e in edges(s) {
            match e {
                Edge::Seg(a, b) => {
                    if on.end {
                        take(a, "end");
                        take(b, "end");
                    }
                    if on.mid {
                        take(mul(add(a, b), 0.5), "mid");
                    }
                }
                Edge::Arc { c, r, a0, span } => {
                    if on.cen {
                        take(c, "cen");
                    }
                    if span < 360.0 {
                        if on.end {
                            take(on_circle(c, r, a0), "end");
                            take(on_circle(c, r, a0 + span), "end");
                        }
                        if on.mid {
                            take(on_circle(c, r, a0 + span / 2.0), "mid");
                        }
                    }
                    if on.quad {
                        for q in [0.0, 90.0, 180.0, 270.0] {
                            if within(q, a0, span) {
                                take(on_circle(c, r, q), "quad");
                            }
                        }
                    }
                }
            }
            es.push(e);
        }
    }
    if on.int {
        let es: Vec<&Edge> = es.iter().filter(|e| edge_dist(e, p) <= tol).take(200).collect();
        for i in 0..es.len() {
            for j in i + 1..es.len() {
                for q in meet(es[i], es[j]) {
                    take(q, "int");
                }
            }
        }
    }
    if let Some((_, s)) = best {
        return Some(s);
    }
    // The perpendicular from the point before, then the nearest point on a line.
    let mut alt: Option<(f64, Snap)> = None;
    for e in &es {
        if let (true, Some(f)) = (on.perp, from) {
            let q = match e {
                Edge::Seg(a, b) => {
                    let dd = sub(*b, *a);
                    let l2 = dot(dd, dd);
                    let t = if l2 > 0.0 { dot(sub(f, *a), dd) / l2 } else { -1.0 };
                    (-1e-9..=1.0 + 1e-9).contains(&t).then(|| add(*a, mul(dd, t)))
                }
                Edge::Arc { c, r, a0, span } => { let a = ang(sub(f, *c)); [a, a + 180.0].into_iter().map(|x| x.rem_euclid(360.0)).filter(|x| within(*x, *a0, *span)).map(|x| on_circle(*c, *r, x)).min_by(|u, v| dist(*u, p).total_cmp(&dist(*v, p))) }
            };
            if let Some(q) = q {
                let dd = dist(q, p);
                if dd <= tol && alt.as_ref().is_none_or(|b| dd < b.0 - 1e-12 || b.1.k == "near") {
                    alt = Some((dd, Snap { p: q, k: "perp" }));
                }
            }
        }
        if on.near {
            let q = edge_foot(e, p);
            let dd = dist(q, p);
            if dd <= tol && alt.as_ref().is_none_or(|b| b.1.k == "near" && dd < b.0) {
                alt = Some((dd, Snap { p: q, k: "near" }));
            }
        }
    }
    alt.map(|x| x.1)
}

fn edge_foot(e: &Edge, p: Pt) -> Pt {
    match e {
        Edge::Seg(a, b) => foot(p, *a, *b).0,
        Edge::Arc { c, r, a0, span } => {
            let a = ang(sub(p, *c));
            if within(a, *a0, *span) {
                on_circle(*c, *r, a)
            } else {
                let (u, v) = (on_circle(*c, *r, *a0), on_circle(*c, *r, a0 + span));
                if dist(u, p) < dist(v, p) { u } else { v }
            }
        }
    }
}
fn edge_dist(e: &Edge, p: Pt) -> f64 {
    dist(edge_foot(e, p), p)
}

// ---------------------------------------------------------------- drawing

/// What to draw from the points given (as clicked, snapped): a line, polyline, rectangle (two
/// corners), circle (centre and a point on it), arc (start, a point on it, end) or text (where it
/// starts). Typed values stand in for the last point: a line's length (towards the last point),
/// a rectangle's width and height, a circle's radius.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Sketch {
    pub what: String,
    #[serde(default)]
    pub pts: Vec<Pt>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub len: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<f64>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub h: f64,
}

fn finite(p: &Pt) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[0].abs() < 1e6 && p[1].abs() < 1e6
}
fn positive(v: Option<f64>) -> Result<Option<f64>, String> {
    match v {
        Some(x) if !(x.is_finite() && x > 0.0 && x < 1e5) => Err("Type a size above 0.".into()),
        v => Ok(v),
    }
}

/// The shape a sketch makes.
pub fn build(k: &Sketch) -> Result<Geom, String> {
    let mut pts: Vec<Pt> = k.pts.iter().copied().filter(finite).take(100_000).collect();
    pts.dedup_by(|a, b| dist(*a, *b) < 1e-9);
    let need = |pts: &[Pt], n: usize| if pts.len() < n { Err(format!("Pick {n} points.")) } else { Ok(()) };
    match k.what.as_str() {
        "line" | "pline" => {
            if let (Some(l), true) = (positive(k.len)?, pts.len() >= 2) {
                let n = pts.len();
                pts[n - 1] = add(pts[n - 2], mul(unit(sub(pts[n - 1], pts[n - 2])), l));
            }
            need(&pts, 2)?;
            Ok(Geom::Line { closed: k.what == "pline" && k.closed && pts.len() > 2, p: if k.what == "line" { pts[pts.len() - 2..].to_vec() } else { pts } })
        }
        "rect" => {
            if let (Some(s), 1..) = (k.size, pts.len()) {
                if !(s[0].is_finite() && s[1].is_finite() && s[0].abs() > 0.0 && s[1].abs() > 0.0 && s[0].abs() < 1e5 && s[1].abs() < 1e5) {
                    return Err("Type a width and height above 0.".into());
                }
                let a = pts[0];
                let sg = |i: usize| if pts.len() > 1 && pts[1][i] < a[i] { -1.0 } else { 1.0 };
                // Up is up on the sheet: a height typed goes up unless the pointer is below.
                let up = if pts.len() > 1 && pts[1][1] > a[1] { 1.0 } else { -1.0 };
                pts = vec![a, [a[0] + sg(0) * s[0].abs(), a[1] + up * s[1].abs()]];
            }
            need(&pts, 2)?;
            let (a, b) = (pts[0], pts[pts.len() - 1]);
            if (a[0] - b[0]).abs() < 1e-9 || (a[1] - b[1]).abs() < 1e-9 {
                return Err("A rectangle needs a width and a height.".into());
            }
            Ok(Geom::Line { p: vec![a, [b[0], a[1]], b, [a[0], b[1]]], closed: true })
        }
        "circle" => {
            let r = match positive(k.r)? {
                Some(r) => r,
                None => {
                    need(&pts, 2)?;
                    dist(pts[0], pts[1])
                }
            };
            need(&pts, 1)?;
            Ok(Geom::Circle { c: pts[0], r })
        }
        "arc" => {
            need(&pts, 3)?;
            let (a, m, b) = (pts[0], pts[1], pts[2]);
            let c = centre3(a, m, b).ok_or("The three points are in a line: pick a point off it.")?;
            let r = dist(c, a);
            let (sa, sm, sb) = (ang(sub(a, c)), ang(sub(m, c)), ang(sub(b, c)));
            let (a0, a1) = if (sm - sa).rem_euclid(360.0) <= (sb - sa).rem_euclid(360.0) { (sa, sb) } else { (sb, sa) };
            Ok(Geom::Arc { c, r, a0, a1 })
        }
        "text" => {
            need(&pts, 1)?;
            let s = crate::clip(k.text.trim(), 2000);
            if s.is_empty() {
                return Err("Type the text.".into());
            }
            let h = if k.h.is_finite() && k.h > 0.0 { k.h.min(500.0) } else { 2.5 };
            Ok(Geom::Text { p: pts[0], h, s, rot: 0.0 })
        }
        _ => Err("Draw a line, polyline, rectangle, circle, arc or text.".into()),
    }
}

/// The centre of the circle through three points.
fn centre3(a: Pt, b: Pt, c: Pt) -> Option<Pt> {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-9 {
        return None;
    }
    let s = |p: Pt| p[0] * p[0] + p[1] * p[1];
    Some([(s(a) * (b[1] - c[1]) + s(b) * (c[1] - a[1]) + s(c) * (a[1] - b[1])) / d, (s(a) * (c[0] - b[0]) + s(b) * (a[0] - c[0]) + s(c) * (b[0] - a[0])) / d])
}

/// What a sketch would draw, as SVG (the window shows it while drawing).
pub fn preview(k: &Sketch) -> String {
    let g = match build(k) {
        Ok(g) => g,
        // While drawing: the points so far, joined.
        Err(_) if k.pts.len() >= 2 && k.what != "text" => Geom::Line { p: k.pts.iter().copied().filter(finite).take(10_000).collect(), closed: false },
        Err(_) => return String::new(),
    };
    crate::drawing::shape_svg(&Shape { id: 0, layer: 0, g, s: Style { w: 0.35, ..Style::default() } })
}

/// The drafting layer of a sheet's drawing, made if it is not there; refused when it is hidden
/// or locked.
fn drafting_layer(d: &mut Drawing) -> Result<u16, String> {
    let i = d.layer(DRAFTING);
    let l = &d.layers[i as usize];
    if !l.show || l.lock {
        return Err(format!("The {DRAFTING} layer is {}: {} it in the Inspector to draw.", if l.lock { "locked" } else { "hidden" }, if l.lock { "unlock" } else { "show" }));
    }
    Ok(i)
}

/// Adds shapes to a sheet's drawing (new ids, on the Drafting layer unless they name one of its
/// layers), moved by `d`.
pub fn add_shapes(p: &mut Project, sheet: u32, shapes: Vec<Shape>, d: Pt, created: &mut Vec<u32>) -> Result<(), String> {
    let si = p.sheets.iter().position(|s| s.id == sheet).ok_or("That sheet no longer exists.")?;
    if shapes.is_empty() {
        return Err("Nothing to add.".into());
    }
    if shapes.len() > MAX_MADE {
        return Err(format!("At most {MAX_MADE} drawing objects at once."));
    }
    let d = if finite(&d) { d } else { [0.0, 0.0] };
    let ids: Vec<u32> = shapes.iter().map(|_| p.id()).collect();
    let s = &mut p.sheets[si];
    let dw = s.drawing.edit();
    let lay = drafting_layer(dw)?;
    let n0 = dw.shapes.len();
    for (mut x, id) in shapes.into_iter().zip(ids) {
        x.id = id;
        if (x.layer as usize) >= dw.layers.len() || !dw.free(&x) {
            x.layer = lay;
        }
        x.g = transform(&x, &Aff::translate(d)).g;
        dw.shapes.push(x);
    }
    dw.normalize();
    created.extend(dw.shapes[n0.min(dw.shapes.len())..].iter().map(|x| x.id));
    s.drawing_rev = crate::drawing::new_rev();
    Ok(())
}

/// Draws a sketch on a sheet (the Drafting layer, black, 0.35 mm).
pub fn draw(p: &mut Project, sheet: u32, k: &Sketch, created: &mut Vec<u32>) -> Result<(), String> {
    let g = build(k)?;
    let s = Style { w: if matches!(g, Geom::Text { .. }) { 0.0 } else { 0.35 }, ..Style::default() };
    add_shapes(p, sheet, vec![Shape { id: 0, layer: u16::MAX, g, s }], [0.0, 0.0], created)
}

// ---------------------------------------------------------------- changes

/// A change to drawing objects (`Op::EditShapes`, the ids in order: Trim and Extend take the
/// one to change, Fillet the two to join).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k")]
pub enum Edit {
    /// `n` copies, each moved `d` further.
    Copy { d: Pt, #[serde(default = "one")] n: u32 },
    /// Turned `deg` degrees counter-clockwise round `c`, or towards `to` (its angle from c);
    /// with `copy`, a turned copy.
    Rotate { c: Pt, #[serde(default)] deg: f64, #[serde(default)] to: Option<Pt>, #[serde(default)] copy: bool },
    /// Scaled `f` times from `c`.
    Scale { c: Pt, f: f64, #[serde(default)] copy: bool },
    /// Mirrored in the line a-b; with `keep`, the originals stay.
    Mirror { a: Pt, b: Pt, #[serde(default)] keep: bool },
    /// A copy `d` mm away on the side of `side`.
    Offset { d: f64, side: Pt },
    /// Copies in rows and columns `dx` apart to the right and `dy` up (negative: left, down).
    Array { rows: u32, cols: u32, dx: f64, dy: f64 },
    /// `n` in all round `c` over `deg` degrees counter-clockwise (360: the whole way round).
    Polar { c: Pt, n: u32, #[serde(default = "full")] deg: f64 },
    /// The piece at `at` cut away, back to the lines that cross it.
    Trim { at: Pt },
    /// The end nearest `at` drawn on to the next line it meets.
    Extend { at: Pt },
    /// Two lines (picked at `a` and `b`) cut or drawn on to meet, rounded with radius `r`.
    Fillet { a: Pt, b: Pt, #[serde(default)] r: f64 },
}
fn one() -> u32 {
    1
}
fn full() -> f64 {
    360.0
}

/// A similarity: p → m·p + t.
#[derive(Clone, Copy, Debug)]
struct Aff {
    m: [f64; 4],
    t: Pt,
}
impl Aff {
    fn ap(&self, p: Pt) -> Pt {
        add(self.lin(p), self.t)
    }
    fn lin(&self, v: Pt) -> Pt {
        [self.m[0] * v[0] + self.m[1] * v[1], self.m[2] * v[0] + self.m[3] * v[1]]
    }
    fn det(&self) -> f64 {
        self.m[0] * self.m[3] - self.m[1] * self.m[2]
    }
    fn k(&self) -> f64 {
        self.det().abs().sqrt()
    }
    fn translate(d: Pt) -> Self {
        Self { m: [1.0, 0.0, 0.0, 1.0], t: d }
    }
    /// About c by a matrix m.
    fn about(c: Pt, m: [f64; 4]) -> Self {
        let a = Self { m, t: [0.0, 0.0] };
        Self { m, t: sub(c, a.lin(c)) }
    }
    /// Counter-clockwise on the sheet (y down).
    fn rotate(c: Pt, deg: f64) -> Self {
        let (s, co) = (-deg).to_radians().sin_cos();
        Self::about(c, [co, -s, s, co])
    }
    fn scale(c: Pt, f: f64) -> Self {
        Self::about(c, [f, 0.0, 0.0, f])
    }
    fn mirror(a: Pt, b: Pt) -> Self {
        let u = unit(sub(b, a));
        let (c2, s2) = (u[0] * u[0] - u[1] * u[1], 2.0 * u[0] * u[1]);
        Self::about(a, [c2, s2, s2, -c2])
    }
}

/// A shape moved by a similarity. A mirrored text still reads forwards, from the end it now has
/// on the left.
fn transform(s: &Shape, f: &Aff) -> Shape {
    let k = f.k();
    let mirrored = f.det() < 0.0;
    let g = match &s.g {
        Geom::Line { p, closed } => Geom::Line { p: p.iter().map(|q| f.ap(*q)).collect(), closed: *closed },
        Geom::Circle { c, r } => Geom::Circle { c: f.ap(*c), r: r * k },
        Geom::Arc { c, r, a0, a1 } => {
            let span = arc_span(*a0, *a1);
            let (s0, s1) = (ang(f.lin(dir(*a0))), ang(f.lin(dir(*a1))));
            let a0n = if mirrored { s1 } else { s0 };
            Geom::Arc { c: f.ap(*c), r: r * k, a0: a0n, a1: a0n + span }
        }
        Geom::Text { p, h, s: t, rot } => {
            let r1 = ang(f.lin(dir(*rot)));
            if mirrored && dir(r1)[0] < -1e-9 {
                let w = if s.s.tw > 0.0 { s.s.tw as f64 } else { 0.6 * h * t.chars().count() as f64 };
                Geom::Text { p: f.ap(add(*p, mul(dir(*rot), w))), h: h * k, s: t.clone(), rot: (r1 + 180.0).rem_euclid(360.0) }
            } else {
                Geom::Text { p: f.ap(*p), h: h * k, s: t.clone(), rot: if r1.abs() < 1e-9 || (r1 - 360.0).abs() < 1e-9 { 0.0 } else { r1 } }
            }
        }
        // A picture keeps its box upright: moved by its middle and scaled.
        Geom::Image { x, y, w, h, src } => {
            let c = f.ap([x + w / 2.0, y + h / 2.0]);
            Geom::Image { x: c[0] - w * k / 2.0, y: c[1] - h * k / 2.0, w: w * k, h: h * k, src: src.clone() }
        }
    };
    let mut st = s.s.clone();
    if k != 1.0 && !matches!(s.g, Geom::Text { .. }) {
        st.tw = 0.0;
    } else if matches!(s.g, Geom::Text { .. }) {
        st.tw *= k as f32;
    }
    Shape { id: s.id, layer: s.layer, g, s: st }
}

/// What a change does: shapes changed (or, `None`, removed) by id, and new ones.
#[derive(Default)]
struct Done {
    changed: Vec<(u32, Option<Shape>)>,
    added: Vec<Shape>,
}

/// Makes a change to drawing objects on a sheet (those on layers shown and not locked).
pub fn edit(p: &mut Project, sheet: u32, ids: &[u32], e: &Edit, created: &mut Vec<u32>) -> Result<(), String> {
    let si = p.sheets.iter().position(|s| s.id == sheet).ok_or("That sheet no longer exists.")?;
    let d = &p.sheets[si].drawing.0;
    let picked: Vec<&Shape> = ids.iter().filter_map(|id| d.shapes.iter().find(|s| s.id == *id && d.free(s))).collect();
    if picked.is_empty() {
        return Err("Pick drawing objects first (locked or hidden layers are left alone).".into());
    }
    let done = change(d, &picked, e)?;
    if done.added.len() > MAX_MADE {
        return Err(format!("That would make more than {MAX_MADE} drawing objects."));
    }
    let new_ids: Vec<u32> = done.added.iter().map(|_| p.id()).collect();
    let s = &mut p.sheets[si];
    let dw = s.drawing.edit();
    for (id, x) in done.changed {
        if let Some(i) = dw.shapes.iter().position(|y| y.id == id) {
            match x {
                Some(x) => dw.shapes[i] = Shape { id, ..x },
                None => {
                    dw.shapes.remove(i);
                }
            }
        }
    }
    let n0 = dw.shapes.len();
    for (x, id) in done.added.into_iter().zip(new_ids) {
        dw.shapes.push(Shape { id, ..x });
    }
    dw.normalize();
    created.extend(dw.shapes[n0.min(dw.shapes.len())..].iter().map(|x| x.id));
    s.drawing_rev = crate::drawing::new_rev();
    Ok(())
}

fn ok_pt(p: &Pt) -> Result<(), String> {
    if finite(p) { Ok(()) } else { Err("That point is off the sheet.".into()) }
}

fn change(d: &Drawing, picked: &[&Shape], e: &Edit) -> Result<Done, String> {
    let mut out = Done::default();
    let each = |f: &Aff, out: &mut Done, copy: bool| {
        for s in picked {
            let x = transform(s, f);
            if copy { out.added.push(x) } else { out.changed.push((s.id, Some(x))) }
        }
    };
    match e {
        Edit::Copy { d: v, n } => {
            ok_pt(v)?;
            for i in 1..=(*n).clamp(1, 1000) {
                each(&Aff::translate(mul(*v, i as f64)), &mut out, true);
            }
        }
        Edit::Rotate { c, deg, to, copy } => {
            ok_pt(c)?;
            let a = match to {
                Some(t) => {
                    ok_pt(t)?;
                    let v = sub(*t, *c);
                    (-v[1]).atan2(v[0]).to_degrees()
                }
                None => *deg,
            };
            if !a.is_finite() {
                return Err("Type an angle.".into());
            }
            each(&Aff::rotate(*c, a), &mut out, *copy);
        }
        Edit::Scale { c, f, copy } => {
            ok_pt(c)?;
            if !(f.is_finite() && *f > 1e-6 && *f < 1e6) {
                return Err("Type a scale above 0.".into());
            }
            each(&Aff::scale(*c, *f), &mut out, *copy);
        }
        Edit::Mirror { a, b, keep } => {
            ok_pt(a)?;
            ok_pt(b)?;
            if dist(*a, *b) < 1e-9 {
                return Err("Pick two different points for the mirror line.".into());
            }
            each(&Aff::mirror(*a, *b), &mut out, *keep);
        }
        Edit::Array { rows, cols, dx, dy } => {
            let (r, c) = ((*rows).clamp(1, 1000), (*cols).clamp(1, 1000));
            if !(dx.is_finite() && dy.is_finite()) || (r * c) as usize * picked.len() > MAX_MADE + picked.len() {
                return Err(format!("At most {MAX_MADE} copies."));
            }
            for i in 0..r {
                for j in 0..c {
                    if i + j > 0 {
                        each(&Aff::translate([j as f64 * dx, -(i as f64) * dy]), &mut out, true);
                    }
                }
            }
        }
        Edit::Polar { c, n, deg } => {
            ok_pt(c)?;
            let n = (*n).clamp(2, 1000);
            let whole = (deg.abs() - 360.0).abs() < 1e-9;
            if !deg.is_finite() || n as usize * picked.len() > MAX_MADE + picked.len() {
                return Err("Type the number of copies and the angle they fill.".into());
            }
            let step = if whole { deg / n as f64 } else { deg / (n - 1) as f64 };
            for i in 1..n {
                each(&Aff::rotate(*c, step * i as f64), &mut out, true);
            }
        }
        Edit::Offset { d: off, side } => {
            ok_pt(side)?;
            if !(off.is_finite() && *off > 0.0 && *off < 1e5) {
                return Err("Type a distance above 0.".into());
            }
            for s in picked {
                if let Some(g) = offset(&s.g, *off, *side) {
                    out.added.push(Shape { id: 0, layer: s.layer, g, s: s.s.clone() });
                }
            }
            if out.added.is_empty() {
                return Err("Offset makes copies of lines, polylines, circles and arcs.".into());
            }
        }
        Edit::Trim { at } => {
            ok_pt(at)?;
            let s = picked[0];
            let pieces = trim(s, &cutters(d, s), *at)?;
            out.changed.push((s.id, None));
            out.added.extend(pieces.into_iter().map(|g| Shape { id: 0, layer: s.layer, g, s: s.s.clone() }));
            // The first piece keeps the original's id (so it stays picked and undo reads well).
            if let Some(f) = out.added.first().cloned() {
                out.added.remove(0);
                out.changed[0].1 = Some(f);
            }
        }
        Edit::Extend { at } => {
            ok_pt(at)?;
            let s = picked[0];
            let g = extend(s, &cutters(d, s), *at)?;
            out.changed.push((s.id, Some(Shape { g, ..(*s).clone() })));
        }
        Edit::Fillet { a, b, r } => {
            ok_pt(a)?;
            ok_pt(b)?;
            if picked.len() < 2 || picked[0].id == picked[1].id {
                return Err("Pick two lines to join.".into());
            }
            if !(r.is_finite() && *r >= 0.0 && *r < 1e5) {
                return Err("Type a radius of 0 or more.".into());
            }
            let (g1, g2, arc) = fillet(picked[0], picked[1], *a, *b, *r)?;
            out.changed.push((picked[0].id, Some(Shape { g: g1, ..picked[0].clone() })));
            out.changed.push((picked[1].id, Some(Shape { g: g2, ..picked[1].clone() })));
            if let Some(g) = arc {
                out.added.push(Shape { id: 0, layer: picked[0].layer, g, s: picked[0].s.clone() });
            }
        }
    }
    Ok(out)
}

/// The strokes of every shown object round a shape but the shape itself: what trims and extends
/// it.
fn cutters(d: &Drawing, s: &Shape) -> Vec<Edge> {
    let b = bbox(s);
    let span = (b[2] - b[0]).max(b[3] - b[1]).max(10.0);
    let grow = [b[0] - span * 4.0, b[1] - span * 4.0, b[2] + span * 4.0, b[3] + span * 4.0];
    d.shapes
        .iter()
        .filter(|x| x.id != s.id && d.layers.get(x.layer as usize).is_none_or(|l| l.show))
        .filter(|x| { let c = bbox(x); c[0] <= grow[2] && c[2] >= grow[0] && c[1] <= grow[3] && c[3] >= grow[1] })
        .flat_map(edges)
        .take(50_000)
        .collect()
}

/// A polyline as pieces with their lengths along it.
struct Path {
    pts: Vec<Pt>,
    at: Vec<f64>,
}
impl Path {
    fn new(pts: Vec<Pt>) -> Self {
        let mut at = vec![0.0];
        for w in pts.windows(2) {
            at.push(at[at.len() - 1] + dist(w[0], w[1]));
        }
        Self { pts, at }
    }
    fn total(&self) -> f64 {
        *self.at.last().unwrap_or(&0.0)
    }
    fn point(&self, s: f64) -> Pt {
        let i = self.at.partition_point(|x| *x < s).clamp(1, self.pts.len() - 1);
        let (l0, l1) = (self.at[i - 1], self.at[i]);
        let t = if l1 > l0 { ((s - l0) / (l1 - l0)).clamp(0.0, 1.0) } else { 0.0 };
        add(self.pts[i - 1], mul(sub(self.pts[i], self.pts[i - 1]), t))
    }
    /// The polyline from s0 to s1 along it.
    fn between(&self, s0: f64, s1: f64) -> Vec<Pt> {
        let mut v = vec![self.point(s0)];
        for i in 0..self.pts.len() {
            if self.at[i] > s0 + 1e-9 && self.at[i] < s1 - 1e-9 {
                v.push(self.pts[i]);
            }
        }
        v.push(self.point(s1));
        v
    }
    /// Where along it a point lies nearest.
    fn param(&self, p: Pt) -> f64 {
        let mut best = (f64::MAX, 0.0);
        for i in 1..self.pts.len() {
            let (q, t) = foot(p, self.pts[i - 1], self.pts[i]);
            let dd = dist(q, p);
            if dd < best.0 {
                best = (dd, self.at[i - 1] + t * (self.at[i] - self.at[i - 1]));
            }
        }
        best.1
    }
    /// Where along it the cutters cross it.
    fn cuts(&self, cut: &[Edge]) -> Vec<f64> {
        let mut v = vec![];
        for i in 1..self.pts.len() {
            let e = Edge::Seg(self.pts[i - 1], self.pts[i]);
            let l = self.at[i] - self.at[i - 1];
            for c in cut {
                for q in meet(&e, c) {
                    v.push(self.at[i - 1] + foot(q, self.pts[i - 1], self.pts[i]).1 * l);
                }
            }
        }
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        v
    }
}

const NOTHING_CROSSES: &str = "Nothing crosses it there: Trim cuts back to the lines that cross it.";

/// The pieces left when the piece of s at `at` is cut away.
fn trim(s: &Shape, cut: &[Edge], at: Pt) -> Result<Vec<Geom>, String> {
    match &s.g {
        Geom::Line { p, closed } => {
            let mut pts = p.clone();
            if *closed {
                pts.push(p[0]);
            }
            let path = Path::new(pts);
            let l = path.total();
            let xs = path.cuts(cut);
            let a = path.param(at);
            let lo = xs.iter().copied().rfind(|x| *x < a - 1e-9);
            let hi = xs.iter().copied().find(|x| *x > a + 1e-9);
            if *closed {
                // A ring: what is left runs on from the cut after, round to the cut before.
                let inner: Vec<f64> = xs.iter().copied().filter(|x| *x > 1e-9 && *x < l - 1e-9).collect();
                let mut ring = xs.clone();
                if ring.len() < 2 && inner.len() < 2 {
                    return Err("Trim cuts a closed shape between two lines that cross it.".into());
                }
                ring.dedup_by(|x, y| (*x - *y).abs() < 1e-6 || (l - (*x - *y).abs()).abs() < 1e-6);
                let lo = lo.or_else(|| ring.last().copied()).ok_or(NOTHING_CROSSES)?;
                let hi = hi.or_else(|| ring.first().copied()).ok_or(NOTHING_CROSSES)?;
                let mut kept = if hi < lo { path.between(hi, lo) } else { let mut v = path.between(hi, l); v.extend(path.between(0.0, lo).into_iter().skip(1)); v };
                kept.dedup_by(|x, y| dist(*x, *y) < 1e-9);
                return if kept.len() >= 2 { Ok(vec![Geom::Line { p: kept, closed: false }]) } else { Err(NOTHING_CROSSES.into()) };
            }
            if lo.is_none() && hi.is_none() {
                return Err(NOTHING_CROSSES.into());
            }
            let mut out = vec![];
            if let Some(lo) = lo.filter(|x| *x > 1e-6) {
                out.push(Geom::Line { p: path.between(0.0, lo), closed: false });
            }
            if let Some(hi) = hi.filter(|x| *x < l - 1e-6) {
                out.push(Geom::Line { p: path.between(hi, l), closed: false });
            }
            Ok(out)
        }
        Geom::Circle { c, r } | Geom::Arc { c, r, .. } => {
            let (a0, span) = match &s.g { Geom::Arc { a0, a1, .. } => (a0.rem_euclid(360.0), arc_span(*a0, *a1)), _ => (0.0, 360.0) };
            let e = Edge::Arc { c: *c, r: *r, a0, span };
            let mut xs: Vec<f64> = cut.iter().flat_map(|x| meet(&e, x)).map(|q| (ang(sub(q, *c)) - a0).rem_euclid(360.0)).collect();
            xs.sort_by(f64::total_cmp);
            xs.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
            let a = (ang(sub(at, *c)) - a0).rem_euclid(360.0);
            if span >= 360.0 {
                if xs.len() < 2 {
                    return Err("Trim cuts a circle between two lines that cross it.".into());
                }
                let lo = xs.iter().copied().rfind(|x| *x < a).unwrap_or(xs[xs.len() - 1]);
                let hi = xs.iter().copied().find(|x| *x > a).unwrap_or(xs[0]);
                return Ok(vec![Geom::Arc { c: *c, r: *r, a0: a0 + hi, a1: a0 + lo }]);
            }
            let lo = xs.iter().copied().rfind(|x| *x < a - 1e-9);
            let hi = xs.iter().copied().find(|x| *x > a + 1e-9);
            if lo.is_none() && hi.is_none() {
                return Err(NOTHING_CROSSES.into());
            }
            let mut out = vec![];
            if let Some(lo) = lo.filter(|x| *x > 1e-6) {
                out.push(Geom::Arc { c: *c, r: *r, a0, a1: a0 + lo });
            }
            if let Some(hi) = hi.filter(|x| *x < span - 1e-6) {
                out.push(Geom::Arc { c: *c, r: *r, a0: a0 + hi, a1: a0 + span });
            }
            Ok(out)
        }
        _ => Err("Trim cuts lines, polylines, circles and arcs.".into()),
    }
}

/// The line with its end nearest `at` drawn on to the first line it meets.
fn extend(s: &Shape, cut: &[Edge], at: Pt) -> Result<Geom, String> {
    let Geom::Line { p, closed: false } = &s.g else { return Err("Extend draws on the end of a line or an open polyline.".into()) };
    let n = p.len();
    let first = dist(at, p[0]) < dist(at, p[n - 1]);
    let (end, prev) = if first { (p[0], p[1]) } else { (p[n - 1], p[n - 2]) };
    let d = unit(sub(end, prev));
    let mut best: Option<f64> = None;
    for c in cut {
        let ts: Vec<f64> = match c {
            Edge::Seg(a, b) => {
                let (r, q) = (sub(*b, *a), d);
                let den = cross(q, r);
                if den.abs() < 1e-12 {
                    vec![]
                } else {
                    let t = cross(sub(*a, end), r) / den;
                    let u = cross(sub(*a, end), q) / den;
                    if (-1e-9..=1.0 + 1e-9).contains(&u) { vec![t] } else { vec![] }
                }
            }
            Edge::Arc { c, r, a0, span } => line_circle(end, d, *c, *r).into_iter().filter(|t| within(ang(sub(add(end, mul(d, *t)), *c)), *a0, *span)).collect(),
        };
        for t in ts.into_iter().filter(|t| *t > 1e-6) {
            if best.is_none_or(|b| t < b) {
                best = Some(t);
            }
        }
    }
    let t = best.ok_or("Nothing to extend to that way: Extend draws a line on to the next line it meets.")?;
    let mut q = p.clone();
    let to = add(end, mul(d, t));
    if first { q[0] = to } else { q[n - 1] = to }
    Ok(Geom::Line { p: q, closed: false })
}

/// A copy of a shape `d` away on the side of `side`.
fn offset(g: &Geom, d: f64, side: Pt) -> Option<Geom> {
    match g {
        Geom::Line { p, closed } => {
            let mut pts = p.clone();
            pts.dedup_by(|a, b| dist(*a, *b) < 1e-9);
            let n = pts.len();
            if n < 2 {
                return None;
            }
            let ring = *closed && n > 2;
            let segs: Vec<(Pt, Pt)> = (0..if ring { n } else { n - 1 }).map(|i| (pts[i], pts[(i + 1) % n])).collect();
            // The side: as seen from the piece nearest the point.
            let near = segs.iter().min_by(|a, b| dist(foot(side, a.0, a.1).0, side).total_cmp(&dist(foot(side, b.0, b.1).0, side)))?;
            let nrm = |a: Pt, b: Pt| { let u = unit(sub(b, a)); [-u[1], u[0]] };
            let sg = if dot(sub(side, near.0), nrm(near.0, near.1)) >= 0.0 { 1.0 } else { -1.0 };
            let off: Vec<(Pt, Pt)> = segs.iter().map(|(a, b)| { let v = mul(nrm(*a, *b), sg * d); (add(*a, v), add(*b, v)) }).collect();
            // Neighbouring pieces meet where their lines cross (parallel: at their shared end).
            let join = |x: &(Pt, Pt), y: &(Pt, Pt)| {
                let (r, s) = (sub(x.1, x.0), sub(y.1, y.0));
                let den = cross(r, s);
                if den.abs() < 1e-12 { x.1 } else { add(x.0, mul(r, cross(sub(y.0, x.0), s) / den)) }
            };
            let m = off.len();
            let q: Vec<Pt> = if ring {
                (0..m).map(|i| join(&off[(i + m - 1) % m], &off[i])).collect()
            } else {
                let mut v = vec![off[0].0];
                v.extend((1..m).map(|i| join(&off[i - 1], &off[i])));
                v.push(off[m - 1].1);
                v
            };
            Some(Geom::Line { p: q, closed: ring })
        }
        Geom::Circle { c, r } | Geom::Arc { c, r, .. } => {
            let nr = if dist(side, *c) > *r { r + d } else { r - d };
            if nr <= 1e-6 {
                return None;
            }
            Some(match g { Geom::Arc { a0, a1, .. } => Geom::Arc { c: *c, r: nr, a0: *a0, a1: *a1 }, _ => Geom::Circle { c: *c, r: nr } })
        }
        _ => None,
    }
}

type Filleted = (Geom, Geom, Option<Geom>);

/// Two lines joined at a corner (r = 0) or by an arc of radius r: each picked piece is cut or
/// drawn on to meet the other, the part picked kept.
fn fillet(s1: &Shape, s2: &Shape, a: Pt, b: Pt, r: f64) -> Result<Filleted, String> {
    let piece = |s: &Shape, at: Pt| -> Result<(Vec<Pt>, usize), String> {
        let Geom::Line { p, closed: false } = &s.g else { return Err("Fillet joins lines and open polylines.".into()) };
        let i = (1..p.len()).min_by(|x, y| dist(foot(at, p[x - 1], p[*x]).0, at).total_cmp(&dist(foot(at, p[y - 1], p[*y]).0, at))).ok_or("Fillet joins lines.")?;
        Ok((p.clone(), i))
    };
    let (p1, i1) = piece(s1, a)?;
    let (p2, i2) = piece(s2, b)?;
    let (a1, b1, a2, b2) = (p1[i1 - 1], p1[i1], p2[i2 - 1], p2[i2]);
    let (r1, r2) = (sub(b1, a1), sub(b2, a2));
    let den = cross(r1, r2);
    if den.abs() < 1e-12 {
        return Err("These lines are parallel: they never meet.".into());
    }
    let corner = add(a1, mul(r1, cross(sub(a2, a1), r2) / den));
    // The end of each piece to move: the one nearer the corner, which must be the line's own end.
    let moved = |p: &[Pt], i: usize| -> Result<usize, String> {
        let (k0, k1) = (i - 1, i);
        let k = if dist(p[k0], corner) < dist(p[k1], corner) { k0 } else { k1 };
        if k != 0 && k != p.len() - 1 {
            return Err("Fillet joins the ends of lines: pick near the ends that meet.".into());
        }
        Ok(k)
    };
    let (k1, k2) = (moved(&p1, i1)?, moved(&p2, i2)?);
    // The kept part of each runs from the corner towards where it was picked.
    let side = |p: &[Pt], i: usize, at: Pt, k: usize| {
        let (q, _) = foot(at, p[i - 1], p[i]);
        let v = sub(q, corner);
        let other = if k == i { p[i - 1] } else { p[i] };
        unit(if len(v) > 1e-6 { v } else { sub(other, corner) })
    };
    let (u1, u2) = (side(&p1, i1, a, k1), side(&p2, i2, b, k2));
    let (mut q1, mut q2) = (p1.clone(), p2.clone());
    if r <= 1e-9 {
        q1[k1] = corner;
        q2[k2] = corner;
        return Ok((Geom::Line { p: q1, closed: false }, Geom::Line { p: q2, closed: false }, None));
    }
    let phi = dot(u1, u2).clamp(-1.0, 1.0).acos();
    if phi < 1e-6 || (std::f64::consts::PI - phi) < 1e-6 {
        return Err("These lines run on from each other: there is no corner to round.".into());
    }
    let half = phi / 2.0;
    let t = r / half.tan();
    let reach = |p: &[Pt], i: usize, k: usize| { let far = if k == i { p[i - 1] } else { p[i] }; dist(far, corner) };
    if t > reach(&p1, i1, k1) + 1e-9 || t > reach(&p2, i2, k2) + 1e-9 {
        return Err("That radius is too large for these lines.".into());
    }
    let (t1, t2) = (add(corner, mul(u1, t)), add(corner, mul(u2, t)));
    let c = add(corner, mul(unit(add(u1, u2)), r / half.sin()));
    q1[k1] = t1;
    q2[k2] = t2;
    let (x, y) = (ang(sub(t1, c)), ang(sub(t2, c)));
    let (a0, a1) = if (y - x).rem_euclid(360.0) <= 180.0 { (x, y) } else { (y, x) };
    Ok((Geom::Line { p: q1, closed: false }, Geom::Line { p: q2, closed: false }, Some(Geom::Arc { c, r, a0, a1 })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Doc, Op};
    use crate::model::Sheet;

    fn close(a: Pt, b: Pt) -> bool {
        dist(a, b) < 1e-6
    }
    fn line(id: u32, p: &[Pt]) -> Shape {
        Shape { id, layer: 0, g: Geom::Line { p: p.to_vec(), closed: false }, s: Style { w: 0.35, ..Style::default() } }
    }
    fn dr(shapes: Vec<Shape>) -> Drawing {
        let mut d = Drawing::default();
        d.layer(DRAFTING);
        d.shapes = shapes;
        d
    }
    fn pts(g: &Geom) -> Vec<Pt> {
        match g { Geom::Line { p, .. } => p.clone(), _ => vec![] }
    }
    /// A project with one sheet and a drawing; the sheet's id.
    fn doc(shapes: Vec<Shape>) -> (Doc, u32) {
        let mut p = Project::new();
        p.sheets = vec![Sheet { id: 1, ..Sheet::default() }];
        p.next = 1000;
        p.sheets[0].drawing.edit().clone_from(&dr(shapes));
        (Doc::new(p), 1)
    }
    fn shape(d: &Doc, id: u32) -> Shape {
        d.p.sheets[0].drawing.0.shapes.iter().find(|s| s.id == id).cloned().unwrap_or_else(|| panic!("no shape {id}"))
    }

    #[test]
    fn each_kind_is_drawn_and_typed_sizes_stand_in() {
        let k = |what: &str, pts: &[Pt]| Sketch { what: what.into(), pts: pts.to_vec(), ..Sketch::default() };
        assert_eq!(build(&k("line", &[[0.0, 0.0], [3.0, 4.0]])).unwrap(), Geom::Line { p: vec![[0.0, 0.0], [3.0, 4.0]], closed: false });
        // A length typed: along the pointer's direction.
        let g = build(&Sketch { len: Some(10.0), ..k("line", &[[0.0, 0.0], [3.0, 4.0]]) }).unwrap();
        assert!(close(pts(&g)[1], [6.0, 8.0]));
        assert!(matches!(build(&Sketch { closed: true, ..k("pline", &[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]) }).unwrap(), Geom::Line { closed: true, ref p } if p.len() == 3));
        let g = build(&k("rect", &[[0.0, 0.0], [10.0, 5.0]])).unwrap();
        assert_eq!(pts(&g).len(), 4);
        // Width and height typed: up on the sheet unless the pointer is below.
        let g = build(&Sketch { size: Some([20.0, 10.0]), ..k("rect", &[[5.0, 50.0], [6.0, 40.0]]) }).unwrap();
        assert!(close(pts(&g)[2], [25.0, 40.0]), "{g:?}");
        assert_eq!(build(&Sketch { r: Some(7.0), ..k("circle", &[[1.0, 1.0]]) }).unwrap(), Geom::Circle { c: [1.0, 1.0], r: 7.0 });
        assert_eq!(build(&k("circle", &[[0.0, 0.0], [0.0, 5.0]])).unwrap(), Geom::Circle { c: [0.0, 0.0], r: 5.0 });
        // An arc through three points: from (10, 0) under (0, 10) to (-10, 0), y down.
        let Geom::Arc { c, r, a0, a1 } = build(&k("arc", &[[10.0, 0.0], [0.0, 10.0], [-10.0, 0.0]])).unwrap() else { panic!() };
        assert!(close(c, [0.0, 0.0]) && (r - 10.0).abs() < 1e-9 && a0.abs() < 1e-9 && (a1 - 180.0).abs() < 1e-9, "{a0} {a1}");
        // The other way round: the same arc.
        let Geom::Arc { a0, a1, .. } = build(&k("arc", &[[-10.0, 0.0], [0.0, 10.0], [10.0, 0.0]])).unwrap() else { panic!() };
        assert!(a0.abs() < 1e-9 && (a1 - 180.0).abs() < 1e-9);
        assert!(build(&k("arc", &[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]])).is_err());
        assert!(build(&Sketch { text: "NOTE 1".into(), h: 3.5, ..k("text", &[[1.0, 2.0]]) }).is_ok());
        assert!(build(&k("text", &[[1.0, 2.0]])).is_err());
        assert!(build(&Sketch { r: Some(-1.0), ..k("circle", &[[1.0, 1.0]]) }).is_err());
        assert!(build(&k("line", &[[0.0, 0.0]])).is_err());
        assert!(build(&k("rect", &[[0.0, 0.0], [10.0, 0.0]])).is_err());
        assert!(build(&k("spline", &[[0.0, 0.0], [1.0, 1.0]])).is_err());
        assert!(preview(&k("line", &[[0.0, 0.0], [3.0, 4.0]])).starts_with("<polyline"));
        assert!(preview(&k("arc", &[[0.0, 0.0], [5.0, 1.0]])).starts_with("<polyline"));
    }

    #[test]
    fn drawn_on_the_drafting_layer_and_undone() {
        let (mut d, sh) = doc(vec![]);
        let c = d.apply(Op::Draw { sheet: sh, sketch: Sketch { what: "circle".into(), pts: vec![[50.0, 50.0]], r: Some(5.0), ..Sketch::default() } }).unwrap();
        let s = shape(&d, c[0]);
        assert_eq!(d.p.sheets[0].drawing.0.layers[s.layer as usize].name, DRAFTING);
        assert!(!d.p.sheets[0].drawing_rev.is_empty());
        d.undo();
        assert!(d.p.sheets[0].drawing.0.shapes.is_empty());
        // A locked Drafting layer is said, not drawn on.
        let (mut d, sh) = doc(vec![]);
        d.p.sheets[0].drawing.edit().layers[0].lock = true;
        assert!(d.apply(Op::Draw { sheet: sh, sketch: Sketch { what: "line".into(), pts: vec![[0.0, 0.0], [1.0, 0.0]], ..Sketch::default() } }).unwrap_err().contains("locked"));
        // Pasted with new ids, moved.
        let (mut d, sh) = doc(vec![line(5, &[[0.0, 0.0], [10.0, 0.0]])]);
        let c = d.apply(Op::AddShapes { sheet: sh, shapes: vec![line(5, &[[0.0, 0.0], [10.0, 0.0]])], d: [0.0, 5.0] }).unwrap();
        assert_eq!(c.len(), 1);
        assert!(c[0] != 5 && close(pts(&shape(&d, c[0]).g)[0], [0.0, 5.0]));
    }

    #[test]
    fn snaps_find_ends_middles_centres_crossings_and_perpendiculars() {
        let d = dr(vec![
            line(1, &[[0.0, 0.0], [30.0, 0.0]]),
            line(2, &[[10.0, -10.0], [10.0, 10.0]]),
            Shape { id: 3, layer: 0, g: Geom::Circle { c: [50.0, 0.0], r: 5.0 }, s: Style::default() },
        ]);
        let on = Snaps::default();
        assert_eq!(snap(&d, [0.4, 0.3], 1.0, None, &on), Some(Snap { p: [0.0, 0.0], k: "end" }));
        assert_eq!(snap(&d, [10.3, 0.2], 1.0, None, &on).map(|s| s.k), Some("int"));
        assert_eq!(snap(&d, [15.2, 0.1], 1.0, None, &on), Some(Snap { p: [15.0, 0.0], k: "mid" }));
        assert_eq!(snap(&d, [50.3, 0.2], 1.0, None, &on), Some(Snap { p: [50.0, 0.0], k: "cen" }));
        assert_eq!(snap(&d, [55.2, 0.2], 1.0, None, &on).map(|s| s.k), Some("quad"));
        // From (22, 7): its perpendicular onto the horizontal line, at (22, 0).
        let s = snap(&d, [22.3, 0.4], 1.0, Some([22.0, 7.0]), &on).unwrap();
        assert!(s.k == "perp" && close(s.p, [22.0, 0.0]), "{s:?}");
        // Nearest only when asked; nothing far off.
        assert_eq!(snap(&d, [24.3, 0.4], 1.0, None, &on), None);
        let s = snap(&d, [24.3, 0.4], 1.0, None, &Snaps { near: true, ..Snaps::default() }).unwrap();
        assert!(s.k == "near" && close(s.p, [24.3, 0.0]));
        assert_eq!(snap(&d, [100.0, 100.0], 1.0, None, &on), None);
        // Ends off: the middle wins.
        assert_eq!(snap(&d, [0.4, 0.3], 1.0, None, &Snaps { end: false, ..Snaps::default() }), None);
    }

    #[test]
    fn copied_turned_scaled_and_mirrored() {
        let sq = line(1, &[[0.0, 0.0], [10.0, 0.0]]);
        let d = dr(vec![sq.clone()]);
        let p = [&sq];
        let r = change(&d, &p, &Edit::Copy { d: [5.0, 5.0], n: 3 }).unwrap();
        assert_eq!(r.added.len(), 3);
        assert!(close(pts(&r.added[2].g)[0], [15.0, 15.0]));
        // 90° counter-clockwise on the sheet (y down): (10, 0) goes up, to (0, -10).
        let r = change(&d, &p, &Edit::Rotate { c: [0.0, 0.0], deg: 90.0, to: None, copy: false }).unwrap();
        assert!(close(pts(&r.changed[0].1.as_ref().unwrap().g)[1], [0.0, -10.0]));
        // Turned towards a point: the same.
        let r = change(&d, &p, &Edit::Rotate { c: [0.0, 0.0], deg: 0.0, to: Some([0.0, -3.0]), copy: true }).unwrap();
        assert!(close(pts(&r.added[0].g)[1], [0.0, -10.0]));
        let r = change(&d, &p, &Edit::Scale { c: [0.0, 0.0], f: 2.0, copy: false }).unwrap();
        assert!(close(pts(&r.changed[0].1.as_ref().unwrap().g)[1], [20.0, 0.0]));
        assert!(change(&d, &p, &Edit::Scale { c: [0.0, 0.0], f: 0.0, copy: false }).is_err());
        let r = change(&d, &p, &Edit::Mirror { a: [20.0, 0.0], b: [20.0, 10.0], keep: true }).unwrap();
        assert!(close(pts(&r.added[0].g)[0], [40.0, 0.0]) && close(pts(&r.added[0].g)[1], [30.0, 0.0]));
        // A mirrored text reads forwards: it starts where its end now lies.
        let t = Shape { id: 2, layer: 0, g: Geom::Text { p: [0.0, 0.0], h: 2.0, s: "AB".into(), rot: 0.0 }, s: Style { tw: 4.0, ..Style::default() } };
        let r = change(&d, &[&t], &Edit::Mirror { a: [10.0, 0.0], b: [10.0, 10.0], keep: false }).unwrap();
        let Geom::Text { p: q, rot, .. } = &r.changed[0].1.as_ref().unwrap().g else { panic!() };
        assert!(close(*q, [16.0, 0.0]) && rot.abs() < 1e-9, "{q:?} {rot}");
        // An arc mirrored keeps its sweep: from 0 to 90 becomes 90 to 180 across the y axis.
        let a = Shape { id: 3, layer: 0, g: Geom::Arc { c: [0.0, 0.0], r: 5.0, a0: 0.0, a1: 90.0 }, s: Style::default() };
        let r = change(&d, &[&a], &Edit::Mirror { a: [0.0, 0.0], b: [0.0, 10.0], keep: false }).unwrap();
        let Geom::Arc { a0, a1, .. } = r.changed[0].1.as_ref().unwrap().g else { panic!() };
        assert!((a0 - 90.0).abs() < 1e-9 && (a1 - 180.0).abs() < 1e-9, "{a0} {a1}");
    }

    #[test]
    fn arrays_in_rows_and_round_a_centre() {
        let s = line(1, &[[0.0, 0.0], [1.0, 0.0]]);
        let d = dr(vec![s.clone()]);
        let r = change(&d, &[&s], &Edit::Array { rows: 2, cols: 3, dx: 10.0, dy: 5.0 }).unwrap();
        assert_eq!(r.added.len(), 5);
        // Rows go up the sheet.
        assert!(r.added.iter().any(|x| close(pts(&x.g)[0], [20.0, -5.0])));
        let r = change(&d, &[&s], &Edit::Polar { c: [0.0, 10.0], n: 4, deg: 360.0 }).unwrap();
        assert_eq!(r.added.len(), 3);
        assert!(r.added.iter().any(|x| close(pts(&x.g)[0], [0.0, 20.0])));
        // Over 90° counter-clockwise: four from 0 to 90, the last turned from above the centre to its left.
        let r = change(&d, &[&s], &Edit::Polar { c: [0.0, 10.0], n: 4, deg: 90.0 }).unwrap();
        assert!(r.added.len() == 3 && r.added.iter().any(|x| close(pts(&x.g)[0], [-10.0, 10.0])));
        assert!(change(&d, &[&s], &Edit::Array { rows: 1000, cols: 1000, dx: 1.0, dy: 1.0 }).is_err());
    }

    #[test]
    fn offset_lines_corners_and_circles() {
        let l = line(1, &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]);
        let g = offset(&l.g, 2.0, [5.0, 3.0]).unwrap();
        // Inside the corner: (0, 2), (8, 2), (8, 10).
        let q = pts(&g);
        assert!(close(q[0], [0.0, 2.0]) && close(q[1], [8.0, 2.0]) && close(q[2], [8.0, 10.0]), "{q:?}");
        let g = offset(&l.g, 2.0, [5.0, -3.0]).unwrap();
        assert!(close(pts(&g)[1], [12.0, -2.0]));
        let c = Geom::Circle { c: [0.0, 0.0], r: 5.0 };
        assert_eq!(offset(&c, 1.0, [10.0, 0.0]), Some(Geom::Circle { c: [0.0, 0.0], r: 6.0 }));
        assert_eq!(offset(&c, 1.0, [1.0, 0.0]), Some(Geom::Circle { c: [0.0, 0.0], r: 4.0 }));
        assert_eq!(offset(&c, 6.0, [1.0, 0.0]), None);
        // A closed square grows on every side.
        let sq = Geom::Line { p: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], closed: true };
        let q = pts(&offset(&sq, 1.0, [20.0, 5.0]).unwrap());
        assert!(q.iter().any(|x| close(*x, [-1.0, -1.0])) && q.iter().any(|x| close(*x, [11.0, 11.0])), "{q:?}");
    }

    #[test]
    fn trim_cuts_back_to_what_crosses() {
        let h = line(1, &[[0.0, 0.0], [30.0, 0.0]]);
        let (v1, v2) = (line(2, &[[10.0, -5.0], [10.0, 5.0]]), line(3, &[[20.0, -5.0], [20.0, 5.0]]));
        // The middle cut out: two pieces.
        let both: Vec<Edge> = edges(&v1).into_iter().chain(edges(&v2)).collect();
        let r = trim(&h, &both, [15.0, 0.0]).unwrap();
        assert_eq!(r.len(), 2);
        assert!(close(pts(&r[0])[1], [10.0, 0.0]) && close(pts(&r[1])[0], [20.0, 0.0]));
        // Only one crossing: the end beyond it goes.
        let r = trim(&h, &edges(&v1), [25.0, 0.0]).unwrap();
        assert_eq!(r.len(), 1);
        assert!(close(pts(&r[0])[1], [10.0, 0.0]));
        assert!(trim(&h, &[], [15.0, 0.0]).is_err());
        // A circle cut between two lines: an arc left.
        let c = Shape { id: 4, layer: 0, g: Geom::Circle { c: [0.0, 0.0], r: 5.0 }, s: Style::default() };
        let cutter = edges(&line(5, &[[-10.0, 0.0], [10.0, 0.0]]));
        let r = trim(&c, &cutter, [0.0, 5.0]).unwrap();
        let Geom::Arc { a0, a1, .. } = r[0] else { panic!() };
        // What is left runs from 180° round over the top (y down: 270°) to 0°/360°.
        assert!((a0.rem_euclid(360.0) - 180.0).abs() < 1e-6 && (a1.rem_euclid(360.0)).abs() < 1e-6, "{a0} {a1}");
        // Through the document: undone in one step.
        let (mut d, sh) = doc(vec![h.clone(), v1.clone(), v2.clone()]);
        d.apply(Op::EditShapes { sheet: sh, ids: vec![1], edit: Edit::Trim { at: [15.0, 0.0] } }).unwrap();
        assert_eq!(d.p.sheets[0].drawing.0.shapes.len(), 4);
        assert!(close(pts(&shape(&d, 1).g)[1], [10.0, 0.0]));
        d.undo();
        assert_eq!(d.p.sheets[0].drawing.0.shapes.len(), 3);
    }

    #[test]
    fn extend_draws_on_to_the_next_line() {
        let h = line(1, &[[0.0, 0.0], [5.0, 0.0]]);
        let v = line(2, &[[10.0, -5.0], [10.0, 5.0]]);
        let g = extend(&h, &edges(&v), [4.0, 0.0]).unwrap();
        assert!(close(pts(&g)[1], [10.0, 0.0]));
        // The other end has nothing beyond it.
        assert!(extend(&h, &edges(&v), [1.0, 0.0]).is_err());
        let c = Shape { id: 3, layer: 0, g: Geom::Circle { c: [20.0, 0.0], r: 3.0 }, s: Style::default() };
        let g = extend(&h, &edges(&c), [4.0, 0.0]).unwrap();
        assert!(close(pts(&g)[1], [17.0, 0.0]));
    }

    #[test]
    fn fillet_meets_at_a_corner_or_rounds_it() {
        let a = line(1, &[[0.0, 0.0], [8.0, 0.0]]);
        let b = line(2, &[[10.0, 2.0], [10.0, 10.0]]);
        let (g1, g2, arc) = fillet(&a, &b, [2.0, 0.0], [10.0, 8.0], 0.0).unwrap();
        assert!(arc.is_none() && close(pts(&g1)[1], [10.0, 0.0]) && close(pts(&g2)[0], [10.0, 0.0]));
        let (g1, g2, arc) = fillet(&a, &b, [2.0, 0.0], [10.0, 8.0], 3.0).unwrap();
        assert!(close(pts(&g1)[1], [7.0, 0.0]) && close(pts(&g2)[0], [10.0, 3.0]), "{g1:?} {g2:?}");
        let Some(Geom::Arc { c, r, a0, a1 }) = arc else { panic!() };
        assert!(close(c, [7.0, 3.0]) && (r - 3.0).abs() < 1e-9 && (a1 - a0).rem_euclid(360.0) <= 90.0 + 1e-6);
        assert!(fillet(&a, &b, [2.0, 0.0], [10.0, 8.0], 50.0).is_err());
        assert!(fillet(&a, &line(3, &[[0.0, 5.0], [8.0, 5.0]]), [2.0, 0.0], [2.0, 5.0], 1.0).is_err());
    }

    #[test]
    fn random_changes_never_panic() {
        let mut seed = 0x0dd5_eed1u64;
        let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 2000) as f64 / 10.0 - 50.0 };
        for _ in 0..300 {
            let mut shapes = vec![];
            for i in 0..6 {
                let g = match (rnd() as i64).rem_euclid(4) {
                    0 => Geom::Line { p: vec![[rnd(), rnd()], [rnd(), rnd()], [rnd(), rnd()]], closed: rnd() > 0.0 },
                    1 => Geom::Circle { c: [rnd(), rnd()], r: rnd().abs() + 0.1 },
                    2 => Geom::Arc { c: [rnd(), rnd()], r: rnd().abs() + 0.1, a0: rnd() * 5.0, a1: rnd() * 5.0 },
                    _ => Geom::Line { p: vec![[rnd(), rnd()], [rnd(), rnd()]], closed: false },
                };
                shapes.push(Shape { id: i + 1, layer: 0, g, s: Style::default() });
            }
            let d = dr(shapes.clone());
            let refs: Vec<&Shape> = d.shapes.iter().collect();
            let p = [rnd(), rnd()];
            for e in [Edit::Trim { at: p }, Edit::Extend { at: p }, Edit::Fillet { a: p, b: [rnd(), rnd()], r: rnd().abs() / 10.0 }, Edit::Offset { d: rnd().abs() + 0.1, side: p }, Edit::Mirror { a: p, b: [rnd(), rnd()], keep: true }, Edit::Rotate { c: p, deg: rnd(), to: None, copy: false }] {
                if let Ok(r) = change(&d, &refs, &e) {
                    for x in r.added.iter().chain(r.changed.iter().filter_map(|c| c.1.as_ref())) {
                        let mut t = dr(vec![x.clone()]);
                        t.normalize();
                    }
                }
            }
            let _ = snap(&d, p, 2.0, Some([rnd(), rnd()]), &Snaps { near: true, ..Snaps::default() });
        }
    }
}
