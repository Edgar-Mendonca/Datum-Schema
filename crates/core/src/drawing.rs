//! A sheet's drawing layer (0.11.14): plain drawing objects (lines, arcs, circles, text, filled
//! shapes, pictures) that are not part of the plant model. An old PDF page converted into a sheet
//! comes in as these, looking as it did on paper, every one editable; the recognised symbols and
//! pipes are live objects beside them. The engine draws them (`svg`), finds the one under the
//! pointer (`pick`) and edits them (`Op::Move`, `Op::Delete`, `Op::SetShapes`, `Op::SetLayers`).

use serde::{Deserialize, Serialize};
use std::sync::Arc;

type Pt = [f64; 2];

/// How a thing is drawn: its line colour (0xRRGGBB), fill, width and dashes (millimetres), and for
/// a text the width it is drawn to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Style {
    #[serde(default)]
    pub stroke: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<u32>,
    #[serde(default)]
    pub w: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dash: Vec<f32>,
    /// A text's width on the page (0: its own).
    #[serde(default, skip_serializing_if = "zero")]
    pub tw: f32,
    /// A text's alignment on its point: 0 its start, 1 its middle, 2 its end (0.11.21).
    #[serde(default, skip_serializing_if = "zero_u8")]
    pub ta: u8,
    /// A text's width factor (0: 1), as a CAD text style gives it.
    #[serde(default, skip_serializing_if = "zero")]
    pub wf: f32,
    /// A text in a CAD drawing's single-stroke lettering: drawn in a plain narrow face.
    #[serde(default, skip_serializing_if = "not")]
    pub sf: bool,
}

fn zero(v: &f32) -> bool {
    *v == 0.0
}

fn zero_u8(v: &u8) -> bool {
    *v == 0
}

fn not(v: &bool) -> bool {
    !*v
}

/// What a shape is, on the sheet in millimetres (y down).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k")]
pub enum Geom {
    /// A line or polyline, or a closed shape.
    #[serde(rename = "l")]
    Line { p: Vec<Pt>, #[serde(default)] closed: bool },
    #[serde(rename = "c")]
    Circle { c: Pt, r: f64 },
    /// From a0 to a1 degrees, clockwise from +x.
    #[serde(rename = "a")]
    Arc { c: Pt, r: f64, a0: f64, a1: f64 },
    /// A text from its baseline's start, turned `rot` degrees clockwise.
    #[serde(rename = "t")]
    Text { p: Pt, h: f64, s: String, #[serde(default)] rot: f64 },
    /// A picture (PNG or JPEG data URL) in its box.
    #[serde(rename = "i")]
    Image { x: f64, y: f64, w: f64, h: f64, src: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: u32,
    /// Its layer (an index into the drawing's layers).
    #[serde(default)]
    pub layer: u16,
    pub g: Geom,
    #[serde(default)]
    pub s: Style,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    #[serde(default = "yes")]
    pub show: bool,
    #[serde(default)]
    pub lock: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub layers: Vec<Layer>,
    pub shapes: Vec<Shape>,
}

/// A sheet's drawing, shared (not copied) by undo until it is changed.
#[derive(Clone, Debug, Default)]
pub struct DrawingRef(pub Arc<Drawing>);

impl PartialEq for DrawingRef {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0) || *self.0 == *o.0
    }
}

impl DrawingRef {
    pub fn is_empty(&self) -> bool {
        self.0.shapes.is_empty()
    }
    /// The drawing to change (copied first if undo still shares it).
    pub fn edit(&mut self) -> &mut Drawing {
        Arc::make_mut(&mut self.0)
    }
}

/// At most this many shapes on a sheet.
pub const MAX_SHAPES: usize = 400_000;

/// The layers a converted page's shapes go on.
pub const LINES: &str = "Lines";
pub const TEXT: &str = "Text";
pub const FILLS: &str = "Fills";
pub const PICTURES: &str = "Pictures";

impl Drawing {
    /// The index of a layer, made if it is not there.
    pub fn layer(&mut self, name: &str) -> u16 {
        if let Some(i) = self.layers.iter().position(|l| l.name == name) {
            return i as u16;
        }
        self.layers.push(Layer { name: name.into(), show: true, lock: false });
        (self.layers.len() - 1) as u16
    }
    fn on(&self, s: &Shape) -> Option<&Layer> {
        self.layers.get(s.layer as usize)
    }
    /// Can this shape be picked and changed (its layer shown and not locked)?
    pub fn free(&self, s: &Shape) -> bool {
        self.on(s).is_none_or(|l| l.show && !l.lock)
    }
    /// Keeps it within bounds: finite points, known layers, at most `MAX_SHAPES`; ids are kept.
    pub fn normalize(&mut self) {
        self.shapes.truncate(MAX_SHAPES);
        self.layers.truncate(1000);
        for l in &mut self.layers {
            l.name = crate::clip(&l.name, 80);
        }
        let n = self.layers.len() as u16;
        let fin = |p: &Pt| p[0].is_finite() && p[1].is_finite() && p[0].abs() < 1e6 && p[1].abs() < 1e6;
        self.shapes.retain(|s| match &s.g {
            Geom::Line { p, .. } => p.len() >= 2 && p.len() <= 100_000 && p.iter().all(fin),
            Geom::Circle { c, r } | Geom::Arc { c, r, .. } => fin(c) && r.is_finite() && *r > 0.0 && *r < 1e5,
            Geom::Text { p, h, s, rot } => fin(p) && h.is_finite() && *h > 0.0 && *h < 1000.0 && rot.is_finite() && s.len() <= 2000,
            Geom::Image { x, y, w, h, src } => fin(&[*x, *y]) && w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0 && crate::model::image_ok(&format!("{}{src}", crate::model::IMAGE)),
        });
        for s in &mut self.shapes {
            if s.layer >= n {
                s.layer = 0;
            }
            s.s.w = if s.s.w.is_finite() { s.s.w.clamp(0.0, 50.0) } else { 0.0 };
            s.s.dash.retain(|d| d.is_finite() && *d >= 0.0);
            s.s.dash.truncate(16);
            if !s.s.tw.is_finite() || s.s.tw < 0.0 {
                s.s.tw = 0.0;
            }
            s.s.stroke &= 0xFF_FFFF;
            s.s.fill = s.s.fill.map(|f| f & 0xFF_FFFF);
        }
        if !self.shapes.is_empty() && self.layers.is_empty() {
            self.layers.push(Layer { name: LINES.into(), show: true, lock: false });
        }
    }
}

/// A shape's box: (x0, y0, x1, y1).
pub fn bbox(s: &Shape) -> [f64; 4] {
    let from = |ps: &mut dyn Iterator<Item = Pt>| ps.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    match &s.g {
        Geom::Line { p, .. } => from(&mut p.iter().copied()),
        Geom::Circle { c, r } | Geom::Arc { c, r, .. } => [c[0] - r, c[1] - r, c[0] + r, c[1] + r],
        Geom::Text { p, h, s: t, rot } => {
            let wf = if s.s.wf > 0.0 { s.s.wf as f64 } else { 1.0 };
            let w = if s.s.tw > 0.0 { s.s.tw as f64 } else { 0.6 * h * wf * t.chars().count() as f64 };
            let x0 = match s.s.ta { 1 => -w / 2.0, 2 => -w, _ => 0.0 };
            let (c, sn) = (rot.to_radians().cos(), rot.to_radians().sin());
            let at = |x: f64, y: f64| [p[0] + x * c - y * sn, p[1] + x * sn + y * c];
            from(&mut [at(x0, 0.25 * h), at(x0 + w, 0.25 * h), at(x0, -0.75 * h), at(x0 + w, -0.75 * h)].into_iter())
        }
        Geom::Image { x, y, w, h, .. } => [*x, *y, x + w, y + h],
    }
}

fn dist(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn to_seg(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, [a[0] + t * dx, a[1] + t * dy])
}

/// How far p is from a shape's drawn lines (inside a filled shape, a text or a picture: 0).
pub fn distance(s: &Shape, p: Pt) -> f64 {
    let inside = |b: [f64; 4]| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3];
    match &s.g {
        Geom::Line { p: q, closed } => {
            let mut d = q.windows(2).map(|w| to_seg(p, w[0], w[1])).fold(f64::MAX, f64::min);
            if *closed && q.len() > 2 {
                d = d.min(to_seg(p, q[q.len() - 1], q[0]));
                if s.s.fill.is_some() && inside(bbox(s)) && contains(q, p) {
                    d = 0.0;
                }
            }
            d
        }
        Geom::Circle { c, r } => {
            let e = (dist(p, *c) - r).abs();
            if s.s.fill.is_some() && dist(p, *c) <= *r { 0.0 } else { e }
        }
        Geom::Arc { c, r, a0, a1 } => {
            let a = (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees().rem_euclid(360.0);
            let (lo, hi) = (a0.rem_euclid(360.0), a1.rem_euclid(360.0));
            let on = if lo <= hi { a >= lo && a <= hi } else { a >= lo || a <= hi };
            let end = |deg: f64| [c[0] + r * deg.to_radians().cos(), c[1] + r * deg.to_radians().sin()];
            if on { (dist(p, *c) - r).abs() } else { dist(p, end(*a0)).min(dist(p, end(*a1))) }
        }
        Geom::Text { .. } | Geom::Image { .. } => {
            let b = bbox(s);
            if inside(b) { 0.0 } else { (b[0] - p[0]).max(p[0] - b[2]).max(0.0).hypot((b[1] - p[1]).max(p[1] - b[3]).max(0.0)) }
        }
    }
}

/// Is p inside the polygon q (even-odd)?
fn contains(q: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    let mut j = q.len() - 1;
    for i in 0..q.len() {
        let (a, b) = (q[i], q[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// The shape nearest p within `tol` mm that can be picked: the smallest of those it is inside
/// (a text before the box round it), else the nearest line.
pub fn pick(d: &Drawing, p: Pt, tol: f64) -> Option<u32> {
    let mut best: Option<(f64, f64, u32)> = None;
    for s in d.shapes.iter().filter(|s| d.free(s)) {
        let b = bbox(s);
        if p[0] < b[0] - tol || p[0] > b[2] + tol || p[1] < b[1] - tol || p[1] > b[3] + tol {
            continue;
        }
        let dd = distance(s, p);
        if dd > tol {
            continue;
        }
        let area = (b[2] - b[0]) * (b[3] - b[1]);
        if best.is_none_or(|x| dd < x.0 - 1e-9 || ((dd - x.0).abs() <= 1e-9 && area < x.1)) {
            best = Some((dd, area, s.id));
        }
    }
    best.map(|x| x.2)
}

/// Every shape's box, for picking by a box in the window: (id, x0, y0, x1, y1), shapes that can be
/// picked only.
pub fn boxes(d: &Drawing) -> Vec<(u32, [f32; 4])> {
    d.shapes.iter().filter(|s| d.free(s)).map(|s| { let b = bbox(s); (s.id, [b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32]) }).collect()
}

fn n(v: f64) -> String {
    crate::fmt_num((v * 100.0).round() / 100.0)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A colour as the window draws it: black follows the theme's ink (`currentColor`), the rest as is
/// (a white fill is marked `pw`, so the theme can make it its paper).
fn colour(c: u32) -> String {
    match c & 0xFF_FFFF {
        0x00_0000 => "currentColor".into(),
        c => format!("#{c:06x}"),
    }
}

/// One shape as SVG, with its id (`data-sid`).
pub fn shape_svg(s: &Shape) -> String {
    let st = &s.s;
    let stroke = format!("stroke=\"{}\" stroke-width=\"{}\"{}", colour(st.stroke), n((st.w as f64).max(0.13)), if st.dash.is_empty() { String::new() } else { format!(" stroke-dasharray=\"{}\"", st.dash.iter().map(|d| n(*d as f64)).collect::<Vec<_>>().join(" ")) });
    let fill = st.fill.map_or("fill=\"none\"".to_string(), |f| if f & 0xFF_FFFF == 0xFF_FFFF { "fill=\"#ffffff\" class=\"pw\"".to_string() } else { format!("fill=\"{}\"", colour(f)) });
    let id = s.id;
    match &s.g {
        Geom::Line { p, closed } => {
            let pts = p.iter().map(|q| format!("{},{}", n(q[0]), n(q[1]))).collect::<Vec<_>>().join(" ");
            let tag = if *closed { "polygon" } else { "polyline" };
            // A filled shape with no outline of its own.
            let line = if st.fill.is_some() && st.w == 0.0 { "stroke=\"none\"".to_string() } else { stroke };
            format!("<{tag} data-sid=\"{id}\" points=\"{pts}\" {fill} {line}/>")
        }
        Geom::Circle { c, r } => format!("<circle data-sid=\"{id}\" cx=\"{}\" cy=\"{}\" r=\"{}\" {fill} {stroke}/>", n(c[0]), n(c[1]), n(*r)),
        Geom::Arc { c, r, a0, a1 } => {
            let pt = |deg: f64| [c[0] + r * deg.to_radians().cos(), c[1] + r * deg.to_radians().sin()];
            let (a, b) = (pt(*a0), pt(*a1));
            let sweep = (a1 - a0).rem_euclid(360.0);
            format!("<path data-sid=\"{id}\" d=\"M{} {}A{} {} 0 {} 1 {} {}\" fill=\"none\" {stroke}/>", n(a[0]), n(a[1]), n(*r), n(*r), (sweep > 180.0) as u8, n(b[0]), n(b[1]))
        }
        Geom::Text { p, h, s: t, rot } => {
            let fit = if st.tw > 0.0 { format!(" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"", n(st.tw as f64)) } else { String::new() };
            let anchor = match st.ta { 1 => " text-anchor=\"middle\"", 2 => " text-anchor=\"end\"", _ => "" };
            // Spaces kept as written (an indented line stays indented).
            let pre = if t.starts_with(' ') || t.contains("  ") { " style=\"white-space:pre\"" } else { "" };
            let font = if st.sf { " font-family=\"'Arial Narrow', 'Liberation Sans Narrow', 'DejaVu Sans Condensed', sans-serif\"" } else { "" };
            // Turned round its point, then a width factor across its length.
            let wf = (st.wf > 0.0 && (st.wf - 1.0).abs() > 0.01 && st.tw == 0.0).then_some(st.wf as f64);
            if wf.is_some() || rot.abs() > 0.01 {
                let turn = if rot.abs() > 0.01 { format!(" rotate({})", n(*rot)) } else { String::new() };
                let scale = wf.map_or(String::new(), |k| format!(" scale({} 1)", n(k)));
                format!("<text data-sid=\"{id}\" transform=\"translate({} {}){turn}{scale}\" font-size=\"{}\" fill=\"{}\"{anchor}{font}{fit}{pre}>{}</text>", n(p[0]), n(p[1]), n(*h), colour(st.fill.unwrap_or(st.stroke)), esc(t))
            } else {
                format!("<text data-sid=\"{id}\" x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{}\"{anchor}{font}{fit}{pre}>{}</text>", n(p[0]), n(p[1]), n(*h), colour(st.fill.unwrap_or(st.stroke)), esc(t))
            }
        }
        Geom::Image { x, y, w, h, src } => format!("<image data-sid=\"{id}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" href=\"{}\"/>", n(*x), n(*y), n(*w), n(*h), esc(src)),
    }
}

/// The drawing as SVG: one group a layer (hidden layers left out, locked ones marked).
pub fn svg(d: &Drawing) -> String {
    let mut out = String::new();
    for (i, l) in d.layers.iter().enumerate() {
        if !l.show {
            continue;
        }
        out.push_str(&format!("<g data-layer=\"{i}\"{}>", if l.lock { " class=\"locked\"" } else { "" }));
        for s in d.shapes.iter().filter(|s| s.layer as usize == i) {
            out.push_str(&shape_svg(s));
        }
        out.push_str("</g>");
    }
    out
}

/// What the window gets for a sheet's drawing: its picture, the boxes to pick by and its layers.
#[derive(Clone, Debug, Default, Serialize)]
pub struct View {
    pub svg: String,
    pub boxes: Vec<(u32, [f32; 4])>,
    pub layers: Vec<Layer>,
    /// How many shapes each layer has.
    pub counts: Vec<usize>,
}

pub fn view(d: &Drawing) -> View {
    let mut counts = vec![0; d.layers.len()];
    for s in &d.shapes {
        if let Some(c) = counts.get_mut(s.layer as usize) {
            *c += 1;
        }
    }
    View { svg: svg(d), boxes: boxes(d), layers: d.layers.clone(), counts }
}

/// A new fingerprint for a changed drawing (the window fetches it again when it changes).
pub fn new_rev() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    format!("{:x}{:x}", t, N.fetch_add(1, Ordering::Relaxed))
}

/// Moves shapes by (dx, dy).
pub fn shift(s: &mut Shape, dx: f64, dy: f64) {
    let m = |p: &mut Pt| {
        p[0] += dx;
        p[1] += dy;
    };
    match &mut s.g {
        Geom::Line { p, .. } => p.iter_mut().for_each(m),
        Geom::Circle { c, .. } | Geom::Arc { c, .. } => m(c),
        Geom::Text { p, .. } => m(p),
        Geom::Image { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: u32, p: Vec<Pt>) -> Shape {
        Shape { id, layer: 0, g: Geom::Line { p, closed: false }, s: Style { w: 0.25, ..Style::default() } }
    }

    #[test]
    fn shapes_are_drawn_picked_and_kept_sound() {
        let mut d = Drawing::default();
        let l = d.layer(LINES);
        let t = d.layer(TEXT);
        assert_eq!((l, t, d.layer(LINES)), (0, 1, 0));
        d.shapes.push(line(1, vec![[0.0, 0.0], [100.0, 0.0]]));
        d.shapes.push(Shape { id: 2, layer: t, g: Geom::Text { p: [10.0, 20.0], h: 3.0, s: "A <&> B".into(), rot: 0.0 }, s: Style { tw: 20.0, ..Style::default() } });
        d.shapes.push(Shape { id: 3, layer: 0, g: Geom::Line { p: vec![[50.0, 50.0], [60.0, 50.0], [60.0, 60.0], [50.0, 60.0]], closed: true }, s: Style { fill: Some(0xFF0000), ..Style::default() } });
        d.shapes.push(Shape { id: 4, layer: 0, g: Geom::Arc { c: [200.0, 0.0], r: 10.0, a0: 0.0, a1: 90.0 }, s: Style::default() });
        // Picked: the line by its side, the text in its box, the fill inside, the arc on itself.
        assert_eq!(pick(&d, [50.0, 0.4], 1.0), Some(1));
        assert_eq!(pick(&d, [15.0, 19.0], 1.0), Some(2));
        assert_eq!(pick(&d, [55.0, 55.0], 1.0), Some(3));
        assert_eq!(pick(&d, [200.0, 10.2], 1.0), Some(4));
        assert_eq!(pick(&d, [200.0, -10.0], 1.0), None, "not the other side of its circle");
        assert_eq!(pick(&d, [300.0, 300.0], 1.0), None);
        // Drawn: text escaped and fitted to its width, black following the theme, the fill as is.
        let s = svg(&d);
        assert!(s.contains("A &lt;&amp;&gt; B") && s.contains("textLength=\"20\"") && s.contains("currentColor") && s.contains("fill=\"#ff0000\""), "{s}");
        // A locked layer is drawn but not picked; a hidden one neither.
        d.layers[1].lock = true;
        assert_eq!(pick(&d, [15.0, 19.0], 1.0), None);
        assert!(svg(&d).contains("class=\"locked\""));
        d.layers[1].show = false;
        assert!(!svg(&d).contains("A &lt;"));
        assert_eq!(view(&d).counts, vec![3, 1]);
        // Sound: nonsense dropped, layers in range.
        d.shapes.push(line(5, vec![[f64::NAN, 0.0], [1.0, 1.0]]));
        d.shapes.push(Shape { id: 6, layer: 99, g: Geom::Circle { c: [1.0, 1.0], r: 2.0 }, s: Style::default() });
        d.shapes.push(Shape { id: 7, layer: 0, g: Geom::Image { x: 0.0, y: 0.0, w: 10.0, h: 10.0, src: "javascript:alert(1)".into() }, s: Style::default() });
        d.normalize();
        assert!(d.shapes.iter().all(|s| s.id != 5 && s.id != 7) && d.shapes.iter().find(|s| s.id == 6).unwrap().layer == 0);
    }
}
