//! Reading CAD drawings (DXF, and DWG through the DXF it converts to) as they look: every 2D
//! entity with its pen (colour, line type, line weight, taken from the entity, its layer or the
//! block it is in), the layer, line type and text style tables, text placed by its alignment, and
//! blocks, dimensions and tables drawn from their blocks. `explode` turns a drawing into pieces in
//! millimetres with y down, ready for a sheet's drawing layer.
//!
//! Written from the published DXF reference. Read: LINE, XLINE and RAY (skipped), POINT, CIRCLE,
//! ARC, ELLIPSE, LWPOLYLINE and POLYLINE (bulges, widths), SPLINE (control points with knots and
//! weights, or fit points), SOLID, TRACE, 3DFACE, HATCH (solid and pattern, line and curve edges),
//! TEXT, ATTRIB, ATTDEF, MTEXT (formatting, paragraphs, wrapping, attachment), INSERT (arrays,
//! attributes, nested blocks), DIMENSION, ARC_DIMENSION, TABLE (their blocks), LEADER, WIPEOUT.
//! Entities in a mirrored plane (extrusion 0,0,-1) are mirrored back. Other entities are counted.

use std::collections::{BTreeMap, HashMap};

/// At most this many entities read (model space and blocks together).
pub const MAX_ENTS: usize = 500_000;
/// At most this many pieces exploded.
pub const MAX_PIECES: usize = 1_000_000;
/// A text's font size for its height (a CAD text's height is its capitals' height).
pub const FONT_SIZE: f64 = 1.4;
/// Blocks inside blocks: at most this deep.
const MAX_DEPTH: usize = 12;

/// An entity's colour as the file gives it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Col {
    #[default]
    ByLayer,
    ByBlock,
    /// A colour index (1–255).
    Aci(u8),
    /// A true colour, 0xRRGGBB.
    Rgb(u32),
}

/// An entity's line type: from its layer, from its block, or named.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Lt {
    #[default]
    ByLayer,
    ByBlock,
    Named(String),
}

/// How an entity is drawn, as the file says (resolved against its layer and block by `explode`).
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    pub col: Col,
    pub lt: Lt,
    /// Line weight in hundredths of a millimetre; -1 from the layer, -2 from the block, -3 the
    /// default.
    pub lw: i16,
    /// The entity's line-type scale.
    pub lts: f64,
}

impl Default for Pen {
    fn default() -> Self {
        Pen { col: Col::ByLayer, lt: Lt::ByLayer, lw: -1, lts: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerDef {
    pub col: Col,
    pub lt: String,
    pub lw: i16,
    /// Off or frozen: its entities are not drawn.
    pub hidden: bool,
}

impl Default for LayerDef {
    fn default() -> Self {
        LayerDef { col: Col::Aci(7), lt: "CONTINUOUS".into(), lw: -3, hidden: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleDef {
    /// The width factor.
    pub wf: f64,
    /// The font file (a stroke font when it is not a TrueType or OpenType one).
    pub font: String,
    /// A fixed height (0: each text gives its own).
    pub h: f64,
}

/// A horizontal text alignment: left, centre or right on its point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HAl {
    #[default]
    Left,
    Center,
    Right,
}

/// A single line of text, its point on its baseline at `al` (left, middle or right of it).
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub p: [f64; 2],
    pub h: f64,
    pub s: String,
    /// Degrees, counter-clockwise (y up).
    pub rot: f64,
    pub al: HAl,
    pub wf: f64,
    /// Its whole length when it is fitted between two points.
    pub fit: Option<f64>,
    pub style: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attr {
    pub tag: String,
    pub text: TextLine,
    pub visible: bool,
    pub pen: Pen,
    pub layer: String,
}

/// What an entity is, in its own drawing units, y up.
#[derive(Clone, Debug, PartialEq)]
pub enum G {
    /// A polyline: `w` its constant width (0: the pen's).
    Poly { pts: Vec<[f64; 2]>, closed: bool, w: f64 },
    /// A filled region (one or more rings, filled even-odd).
    Fill { rings: Vec<Vec<[f64; 2]>> },
    /// A white-out (a filled region in the paper's colour).
    Wipe { ring: Vec<[f64; 2]> },
    Circle { c: [f64; 2], r: f64 },
    /// Degrees, counter-clockwise from a0 to a1.
    Arc { c: [f64; 2], r: f64, a0: f64, a1: f64 },
    Point { p: [f64; 2] },
    Text(TextLine),
    /// A block placed (`cols` × `rows` times, `dc` and `dr` apart).
    Insert { name: String, p: [f64; 2], sx: f64, sy: f64, rot: f64, cols: u32, rows: u32, dc: f64, dr: f64, attrs: Vec<Attr> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CEnt {
    pub layer: String,
    pub pen: Pen,
    pub g: G,
    /// The DXF type it came from (for reports).
    pub ty: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub ents: Vec<CEnt>,
}

/// A drawing as read.
#[derive(Clone, Debug, Default)]
pub struct Cad {
    /// Millimetres per drawing unit ($INSUNITS; unitless drawings are taken as millimetres).
    pub mm: f64,
    pub ltscale: f64,
    pub layers: HashMap<String, LayerDef>,
    /// Line types: their dash patterns (dash > 0, gap < 0, dot 0), in drawing units.
    pub ltypes: HashMap<String, Vec<f64>>,
    pub styles: HashMap<String, StyleDef>,
    /// Blocks by name (upper case), their entities relative to their base point.
    pub blocks: HashMap<String, Block>,
    /// The block names as the file writes them.
    pub block_names: HashMap<String, String>,
    pub model: Vec<CEnt>,
    pub paper: Vec<CEnt>,
    /// Entity types skipped, with how many.
    pub skipped: BTreeMap<String, usize>,
    /// The layer names in the order of the file's layer table.
    pub layer_order: Vec<String>,
    /// The drawing's extent as its header gives it ($EXTMIN, $EXTMAX: x0, y0, x1, y1, drawing
    /// units, y up), when it does.
    pub ext: Option<[f64; 4]>,
}

// ---------------------------------------------------------------------------------------------
// Colours

/// A colour index as RGB (the standard 256-colour table: 1–9 the named colours, 10–249 24 hues in
/// five shades (255, 165, 127, 76 and 38 at full strength), each full and pastel (half way to
/// white), 250–255 six greys).
pub fn aci_rgb(i: u8) -> u32 {
    const NAMED: [u32; 10] = [0x000000, 0xFF0000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0xFF00FF, 0xFFFFFF, 0x808080, 0xC0C0C0];
    match i {
        0..=9 => NAMED[i as usize],
        250..=255 => {
            let g = [0x33u32, 0x50, 0x69, 0x82, 0xBE, 0xFF][(i - 250) as usize];
            g << 16 | g << 8 | g
        }
        _ => {
            let hue = ((i / 10) as f64 - 1.0) * 15.0;
            let k = (i % 10) / 2;
            let level = [255.0, 165.0, 127.0, 76.0, 38.0][k as usize] / 255.0;
            let pastel = i % 2 == 1;
            // The fully saturated colour of that hue.
            let h = hue / 60.0;
            let x = 1.0 - (h % 2.0 - 1.0).abs();
            let (r, g, b) = match h as u32 {
                0 => (1.0, x, 0.0),
                1 => (x, 1.0, 0.0),
                2 => (0.0, 1.0, x),
                3 => (0.0, x, 1.0),
                4 => (x, 0.0, 1.0),
                _ => (1.0, 0.0, x),
            };
            let ch = |c: f64| {
                let c = if pastel { 0.5 + 0.5 * c } else { c };
                ((c * level * 255.0 + 1e-9).floor() as u32).min(255)
            };
            ch(r) << 16 | ch(g) << 8 | ch(b)
        }
    }
}

/// A resolved colour for paper: white (index 7, or true white) is drawn black.
fn on_paper(rgb: u32) -> u32 {
    if rgb & 0xFF_FFFF == 0xFF_FFFF {
        0
    } else {
        rgb & 0xFF_FFFF
    }
}

// ---------------------------------------------------------------------------------------------
// Group codes

fn num(v: &str) -> f64 {
    v.trim().parse::<f64>().ok().filter(|x| x.is_finite() && x.abs() < 1e12).unwrap_or(0.0)
}

fn int(v: &str) -> i64 {
    let t = v.trim();
    t.parse::<i64>().or_else(|_| t.parse::<f64>().map(|f| f as i64)).unwrap_or(0)
}

/// The pairs of a DXF file: (group code, value).
pub fn pairs(text: &str) -> Result<Vec<(i32, &str)>, String> {
    let mut v = vec![];
    let mut lines = text.lines();
    while let Some(c) = lines.next() {
        let c = c.trim();
        if c.is_empty() {
            continue;
        }
        let code: i32 = c.parse().map_err(|_| "This is not a DXF file (it does not start with DXF group codes).".to_string())?;
        let val = lines.next().unwrap_or("").trim_end_matches('\r');
        v.push((code, val));
    }
    if !v.iter().any(|p| p == &(0, "SECTION")) {
        return Err("This is not a DXF file (it has no sections).".into());
    }
    Ok(v)
}

/// An entity's own pairs, with lookups.
struct E<'a>(&'a [(i32, &'a str)]);

impl<'a> E<'a> {
    fn s(&self, c: i32) -> Option<&'a str> {
        self.0.iter().find(|p| p.0 == c).map(|p| p.1)
    }
    fn f(&self, c: i32, d: f64) -> f64 {
        self.s(c).map_or(d, num)
    }
    fn i(&self, c: i32, d: i64) -> i64 {
        self.s(c).map_or(d, int)
    }
    fn p(&self, c: i32) -> [f64; 2] {
        [self.f(c, 0.0), self.f(c + 10, 0.0)]
    }
    fn has(&self, c: i32) -> bool {
        self.0.iter().any(|p| p.0 == c)
    }
    /// Mirrored plane (extrusion z < 0).
    fn mirrored(&self) -> bool {
        self.f(230, 1.0) < 0.0
    }
    fn pen(&self) -> Pen {
        let col = if let Some(t) = self.s(420) {
            Col::Rgb(int(t) as u32 & 0xFF_FFFF)
        } else {
            match self.i(62, 256) {
                0 => Col::ByBlock,
                256 => Col::ByLayer,
                c => Col::Aci(c.unsigned_abs().clamp(1, 255) as u8),
            }
        };
        let lt = match self.s(6).map(|s| s.trim()) {
            None | Some("") => Lt::ByLayer,
            Some(s) if s.eq_ignore_ascii_case("BYLAYER") => Lt::ByLayer,
            Some(s) if s.eq_ignore_ascii_case("BYBLOCK") => Lt::ByBlock,
            Some(s) => Lt::Named(s.to_ascii_uppercase()),
        };
        let lts = self.f(48, 1.0);
        Pen { col, lt, lw: self.i(370, -1).clamp(-3, 211) as i16, lts: if lts > 0.0 { lts } else { 1.0 } }
    }
}

// ---------------------------------------------------------------------------------------------
// Text

/// DXF text: control codes (%%d °, %%p ±, %%c ⌀, %%% %, %%nnn, %%u and %%o toggles) and \U+XXXX
/// escapes decoded.
pub fn decode_line(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == '%' && b.get(i + 1) == Some(&'%') {
            match b.get(i + 2).map(|c| c.to_ascii_lowercase()) {
                Some('d') => o.push('°'),
                Some('p') => o.push('±'),
                Some('c') => o.push('⌀'),
                Some('%') => o.push('%'),
                Some('u') | Some('o') | Some('k') => {}
                Some(c) if c.is_ascii_digit() => {
                    let digits: String = b[i + 2..].iter().take(3).take_while(|c| c.is_ascii_digit()).collect();
                    if let Some(ch) = digits.parse::<u32>().ok().and_then(char::from_u32) {
                        o.push(ch);
                    }
                    i += 2 + digits.len();
                    continue;
                }
                _ => {
                    o.push('%');
                    i += 1;
                    continue;
                }
            }
            i += 3;
            continue;
        }
        if b[i] == '\\' && (b.get(i + 1) == Some(&'U') || b.get(i + 1) == Some(&'u')) && b.get(i + 2) == Some(&'+') {
            let hex: String = b[i + 3..(i + 7).min(b.len())].iter().collect();
            if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                o.push(ch);
                i += 7;
                continue;
            }
        }
        if b[i] == '\\' && b.get(i + 1) == Some(&'M') && b.get(i + 2) == Some(&'+') && i + 7 < b.len() + 1 {
            // A double-byte character of a code page: skipped.
            i += 8;
            continue;
        }
        o.push(b[i]);
        i += 1;
    }
    o
}

/// MTEXT contents as plain paragraphs: formatting codes removed, stacked text written a/b.
pub fn mtext_lines(raw: &str) -> Vec<String> {
    let s = decode_line(raw);
    let mut lines = vec![String::new()];
    let mut cs = s.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '{' | '}' => {}
            '^' if cs.peek() == Some(&'J') => {
                cs.next();
                lines.push(String::new());
            }
            '^' if cs.peek() == Some(&'I') => {
                cs.next();
                lines.last_mut().unwrap().push(' ');
            }
            '\\' => match cs.next() {
                Some('P') | Some('X') => lines.push(String::new()),
                Some('~') => lines.last_mut().unwrap().push(' '),
                Some(c2 @ ('\\' | '{' | '}')) => lines.last_mut().unwrap().push(c2),
                Some('S') => {
                    let mut st = String::new();
                    for d in cs.by_ref() {
                        if d == ';' {
                            break;
                        }
                        st.push(if d == '^' || d == '#' { '/' } else { d });
                    }
                    lines.last_mut().unwrap().push_str(st.trim());
                }
                Some(c2) if "LlOoKkNn".contains(c2) => {}
                Some(_) => {
                    for d in cs.by_ref() {
                        if d == ';' {
                            break;
                        }
                    }
                }
                None => {}
            },
            '\n' | '\r' => {}
            c => lines.last_mut().unwrap().push(c),
        }
    }
    lines.into_iter().map(|l| l.trim_end().to_string()).collect()
}

/// About how wide a character is, as a share of the text's height (for wrapping and fitting).
pub fn char_w(font: &str) -> f64 {
    let f = font.to_ascii_lowercase();
    if f.ends_with(".ttf") || f.ends_with(".otf") || f.ends_with(".ttc") || (!f.is_empty() && !f.contains(".shx") && !f.contains('.')) {
        0.6
    } else {
        0.8
    }
}

/// How long a line of text is, `h` its capitals' height: a TrueType font by the widths of a plain
/// sans face (letter by letter), a stroke font by its even letter cells.
pub fn text_len(s: &str, h: f64, font: &str) -> f64 {
    if char_w(font) > 0.7 {
        return s.chars().count() as f64 * h * 0.8;
    }
    // Widths in ems; a sans face's capitals are 0.716 em high.
    let em: f64 = s.chars().map(|c| match c {
        'i' | 'j' | 'l' => 0.222,
        'f' | 't' | 'I' | ' ' | '.' | ',' | ':' | ';' | '!' | '/' | '\\' | '[' | ']' => 0.278,
        'r' | '(' | ')' | '-' | '"' | '\'' => 0.333,
        'm' => 0.833,
        'w' => 0.722,
        'k' | 's' | 'v' | 'x' | 'y' | 'z' | 'c' | 'J' => 0.5,
        'a'..='z' => 0.556,
        '0'..='9' | '#' | '$' | '_' | '?' => 0.556,
        'M' => 0.833,
        'W' => 0.944,
        'C' | 'D' | 'H' | 'N' | 'R' | 'U' => 0.722,
        'G' | 'O' | 'Q' => 0.778,
        'F' | 'T' | 'Z' => 0.611,
        'L' => 0.556,
        'A'..='Z' | '&' => 0.667,
        '%' => 0.889,
        '@' => 1.015,
        _ => 0.6,
    }).sum();
    em * h / 0.716
}

/// The point on a text line's baseline, `along` its direction and `up` across it.
fn offset(p: [f64; 2], rot: f64, along: f64, up: f64) -> [f64; 2] {
    let (s, c) = rot.to_radians().sin_cos();
    [p[0] + along * c - up * s, p[1] + along * s + up * c]
}

/// A TEXT, ATTRIB or ATTDEF: its line placed at its alignment.
fn text_of(e: &E, cad: &Cad) -> Option<TextLine> {
    let s = decode_line(e.s(1).unwrap_or(""));
    if s.trim().is_empty() {
        return None;
    }
    let style = e.s(7).unwrap_or("STANDARD").trim().to_ascii_uppercase();
    let sd = cad.styles.get(&style);
    let mut h = e.f(40, 0.0);
    if h <= 0.0 {
        h = sd.map_or(2.5, |d| if d.h > 0.0 { d.h } else { 2.5 });
    }
    let wf = { let w = e.f(41, sd.map_or(1.0, |d| d.wf)); if w > 0.0 { w } else { 1.0 } };
    let mut rot = e.f(50, 0.0);
    let ha = e.i(72, 0);
    // An attribute keeps its vertical alignment in 74, a text in 73.
    let va = if e.has(74) && !e.has(73) { e.i(74, 0) } else { e.i(73, 0) };
    let p10 = e.p(10);
    let has11 = e.has(11);
    let p11 = if has11 { e.p(11) } else { p10 };
    let mut fit = None;
    let (mut p, mut al) = (p10, HAl::Left);
    match ha {
        3 | 5 if has11 => {
            // Aligned or fitted between two points.
            let d = (p11[0] - p10[0]).hypot(p11[1] - p10[1]);
            if d > 1e-9 {
                rot = (p11[1] - p10[1]).atan2(p11[0] - p10[0]).to_degrees();
                fit = Some(d);
                if ha == 3 {
                    // Aligned: the height follows the length.
                    let n = s.chars().count().max(1) as f64;
                    h = (d / (n * char_w(sd.map_or("", |d| d.font.as_str())) * wf)).min(h.max(d));
                }
            }
        }
        1 | 4 => {
            p = p11;
            al = HAl::Center;
        }
        2 => {
            p = p11;
            al = HAl::Right;
        }
        _ if va != 0 => p = p11,
        _ => {}
    }
    // The baseline from the vertical alignment (a middle-aligned text is centred both ways).
    let up = match (ha, va) {
        (4, _) | (_, 2) => -h / 2.0,
        (_, 3) => -h,
        (_, 1) => h * 0.25,
        _ => 0.0,
    };
    if up != 0.0 {
        p = offset(p, rot, 0.0, up);
    }
    if e.mirrored() {
        // In a mirrored plane: shown readable with the same footprint, so it runs the other way
        // and its left and right alignment swap.
        p[0] = -p[0];
        rot = -rot;
        al = match al { HAl::Left => HAl::Right, HAl::Right => HAl::Left, c => c };
    }
    Some(TextLine { p, h, s, rot: rot.rem_euclid(360.0), al, wf, fit, style })
}

/// An MTEXT: its lines, each placed (wrapped to its width, at its attachment point).
fn mtext_of(e: &E, cad: &Cad) -> Vec<TextLine> {
    let raw: String = e.0.iter().filter(|p| p.0 == 3).map(|p| p.1).chain(e.s(1)).collect();
    let style = e.s(7).unwrap_or("STANDARD").trim().to_ascii_uppercase();
    let sd = cad.styles.get(&style);
    let font = sd.map_or("", |d| d.font.as_str());
    let mut h = e.f(40, 0.0);
    if h <= 0.0 {
        h = sd.map_or(2.5, |d| if d.h > 0.0 { d.h } else { 2.5 });
    }
    let wf = sd.map_or(1.0, |d| if d.wf > 0.0 { d.wf } else { 1.0 });
    let width = e.f(41, 0.0);
    let mut rot = if e.has(11) && (e.f(11, 0.0) != 0.0 || e.f(21, 0.0) != 0.0) { e.f(21, 0.0).atan2(e.f(11, 0.0)).to_degrees() } else { e.f(50, 0.0) };
    let attach = e.i(71, 1).clamp(1, 9);
    // Paragraphs, wrapped at the box's width.
    let len = |t: &str| text_len(t, h, font) * wf;
    let mut lines: Vec<String> = vec![];
    for para in mtext_lines(&raw) {
        if width <= 0.0 || len(&para) <= width * 1.001 {
            lines.push(para);
            continue;
        }
        let mut cur = String::new();
        for w in para.split(' ') {
            if !cur.is_empty() && len(&format!("{cur} {w}")) > width * 1.001 {
                lines.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(w);
        }
        lines.push(cur);
        if lines.len() > 2000 {
            break;
        }
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return vec![];
    }
    let spacing = h * 5.0 / 3.0 * { let f = e.f(44, 1.0); if f > 0.0 { f.min(4.0) } else { 1.0 } };
    let total = h + spacing * (lines.len() - 1) as f64;
    let (col, row) = ((attach - 1) % 3, (attach - 1) / 3);
    // Its point and direction are in plan; in a mirrored plane it turns round and its left and
    // right attachment swap.
    let p = e.p(10);
    let mut col = col;
    if e.mirrored() {
        rot += 180.0;
        col = 2 - col;
    }
    // The first line's baseline below the box's top.
    let top = match row { 0 => 0.0, 1 => total / 2.0, _ => total };
    let al = match col { 1 => HAl::Center, 2 => HAl::Right, _ => HAl::Left };
    lines
        .into_iter()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(k, s)| TextLine { p: offset(p, rot, 0.0, top - h - spacing * k as f64), h, s, rot: rot.rem_euclid(360.0), al, wf, fit: None, style: style.clone() })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Curves

/// Points of an arc from a0 to a1 degrees (counter-clockwise, y up).
pub fn arc_pts(c: [f64; 2], r: f64, a0: f64, a1: f64) -> Vec<[f64; 2]> {
    let mut sweep = (a1 - a0).rem_euclid(360.0);
    if sweep < 1e-9 {
        sweep = 360.0;
    }
    let n = ((sweep / 6.0).ceil() as usize).clamp(4, 120);
    (0..=n).map(|i| { let a = (a0 + sweep * i as f64 / n as f64).to_radians(); [c[0] + r * a.cos(), c[1] + r * a.sin()] }).collect()
}

/// A polyline vertex list with bulges (arc segments) to plain points.
pub fn bulged(v: &[([f64; 2], f64)], closed: bool) -> Vec<[f64; 2]> {
    let mut out = vec![];
    let n = v.len();
    for i in 0..n {
        let (p, b) = v[i];
        out.push(p);
        if i + 1 == n && !closed {
            break;
        }
        let q = v[(i + 1) % n].0;
        if b.abs() > 1e-9 && b.is_finite() {
            let th = 4.0 * b.atan();
            let d = (q[0] - p[0]).hypot(q[1] - p[1]);
            if d < 1e-12 {
                continue;
            }
            let r = d / (2.0 * (th / 2.0).sin());
            let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
            let hh = r * (th / 2.0).cos();
            let (ux, uy) = ((q[0] - p[0]) / d, (q[1] - p[1]) / d);
            let c = [m[0] - uy * hh, m[1] + ux * hh];
            let (a0, a1) = ((p[1] - c[1]).atan2(p[0] - c[0]).to_degrees(), (q[1] - c[1]).atan2(q[0] - c[0]).to_degrees());
            let pts = if th > 0.0 { arc_pts(c, r.abs(), a0, a1) } else { let mut v = arc_pts(c, r.abs(), a1, a0); v.reverse(); v };
            // The arc's inner points (its ends are the vertices).
            let k = pts.len();
            if k > 2 {
                out.extend_from_slice(&pts[1..k - 1]);
            }
        }
    }
    out
}

fn ellipse_pts(c: [f64; 2], m: [f64; 2], ratio: f64, t0: f64, t1: f64) -> Vec<[f64; 2]> {
    let mut sweep = (t1 - t0).rem_euclid(std::f64::consts::TAU);
    if sweep < 1e-9 {
        sweep = std::f64::consts::TAU;
    }
    let minor = [-m[1] * ratio, m[0] * ratio];
    let n = ((sweep / 0.1).ceil() as usize).clamp(8, 128);
    (0..=n).map(|k| { let t = t0 + sweep * k as f64 / n as f64; [c[0] + m[0] * t.cos() + minor[0] * t.sin(), c[1] + m[1] * t.cos() + minor[1] * t.sin()] }).collect()
}

/// A B-spline (rational when weighted) through de Boor's algorithm, sampled.
fn spline_pts(deg: usize, knots: &[f64], ctrl: &[[f64; 2]], w: &[f64]) -> Option<Vec<[f64; 2]>> {
    let n = ctrl.len();
    if deg == 0 || n <= deg || knots.len() != n + deg + 1 || knots.windows(2).any(|k| k[1] < k[0]) {
        return None;
    }
    let wt = |i: usize| w.get(i).copied().filter(|x| *x > 0.0).unwrap_or(1.0);
    let (t0, t1) = (knots[deg], knots[n]);
    if t1 <= t0 {
        return None;
    }
    let samples = (n * 8).clamp(16, 400);
    let mut out = Vec::with_capacity(samples + 1);
    for s in 0..=samples {
        let t = t0 + (t1 - t0) * s as f64 / samples as f64;
        let mut k = deg;
        while k < n - 1 && t >= knots[k + 1] {
            k += 1;
        }
        // Homogeneous points d[j] for j in k-deg..=k.
        let mut d: Vec<[f64; 3]> = (0..=deg).map(|j| { let i = j + k - deg; let ww = wt(i); [ctrl[i][0] * ww, ctrl[i][1] * ww, ww] }).collect();
        for r in 1..=deg {
            for j in (r..=deg).rev() {
                let i = j + k - deg;
                let den = knots[i + deg + 1 - r] - knots[i];
                let a = if den.abs() < 1e-14 { 0.0 } else { (t - knots[i]) / den };
                for c in 0..3 {
                    d[j][c] = (1.0 - a) * d[j - 1][c] + a * d[j][c];
                }
            }
        }
        let q = d[deg];
        if q[2].abs() < 1e-14 {
            return None;
        }
        out.push([q[0] / q[2], q[1] / q[2]]);
    }
    Some(out)
}

/// A smooth curve through fit points: a cubic spline by chord length (natural at its ends, or
/// leaving along the given end tangents), sampled.
fn fit_pts(fit: &[[f64; 2]], t0: Option<[f64; 2]>, t1: Option<[f64; 2]>) -> Vec<[f64; 2]> {
    let n = fit.len();
    if !(3..=5000).contains(&n) {
        return fit.to_vec();
    }
    let mut t = vec![0.0; n];
    for i in 1..n {
        t[i] = t[i - 1] + (fit[i][0] - fit[i - 1][0]).hypot(fit[i][1] - fit[i - 1][1]).max(1e-9);
    }
    let unit = |v: [f64; 2]| { let l = v[0].hypot(v[1]); (l > 1e-12).then(|| [v[0] / l, v[1] / l]) };
    let (t0, t1) = (t0.and_then(unit), t1.and_then(unit));
    // Second derivatives m[i] for each coordinate: a tridiagonal system.
    let solve = |c: usize, d0: Option<f64>, d1: Option<f64>| -> Vec<f64> {
        let h: Vec<f64> = (0..n - 1).map(|i| t[i + 1] - t[i]).collect();
        let y = |i: usize| fit[i][c];
        let (mut a, mut b, mut cc, mut r) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        match d0 {
            Some(d) => { b[0] = 2.0 * h[0]; cc[0] = h[0]; r[0] = 6.0 * ((y(1) - y(0)) / h[0] - d); }
            None => { b[0] = 1.0; }
        }
        for i in 1..n - 1 {
            a[i] = h[i - 1];
            b[i] = 2.0 * (h[i - 1] + h[i]);
            cc[i] = h[i];
            r[i] = 6.0 * ((y(i + 1) - y(i)) / h[i] - (y(i) - y(i - 1)) / h[i - 1]);
        }
        match d1 {
            Some(d) => { a[n - 1] = h[n - 2]; b[n - 1] = 2.0 * h[n - 2]; r[n - 1] = 6.0 * (d - (y(n - 1) - y(n - 2)) / h[n - 2]); }
            None => { b[n - 1] = 1.0; }
        }
        for i in 1..n {
            let w = a[i] / b[i - 1];
            b[i] -= w * cc[i - 1];
            r[i] -= w * r[i - 1];
        }
        let mut m = vec![0.0; n];
        m[n - 1] = r[n - 1] / b[n - 1];
        for i in (0..n - 1).rev() {
            m[i] = (r[i] - cc[i] * m[i + 1]) / b[i];
        }
        m
    };
    let mx = solve(0, t0.map(|v| v[0]), t1.map(|v| v[0]));
    let my = solve(1, t0.map(|v| v[1]), t1.map(|v| v[1]));
    let mut out = vec![];
    for i in 0..n - 1 {
        let h = t[i + 1] - t[i];
        let k = 12;
        for j in 0..k {
            let u = h * j as f64 / k as f64;
            let at = |c: usize, m: &[f64]| {
                let (y0, y1) = (fit[i][c], fit[i + 1][c]);
                let (a, b) = ((h - u) / h, u / h);
                a * y0 + b * y1 + ((a * a * a - a) * m[i] + (b * b * b - b) * m[i + 1]) * h * h / 6.0
            };
            out.push([at(0, &mx), at(1, &my)]);
        }
    }
    out.push(fit[n - 1]);
    out
}

// ---------------------------------------------------------------------------------------------
// Hatches

struct PatLine {
    angle: f64,
    base: [f64; 2],
    off: [f64; 2],
    dashes: Vec<f64>,
}

/// A HATCH: its boundary rings, and filled or patterned.
fn hatch_of(g: &[(i32, &str)]) -> (Vec<Vec<[f64; 2]>>, bool, Vec<PatLine>) {
    let e = E(g);
    let solid = e.i(70, 0) == 1 || e.s(2).is_some_and(|s| s.trim().eq_ignore_ascii_case("SOLID"));
    let mut rings: Vec<Vec<[f64; 2]>> = vec![];
    let Some(mut i) = g.iter().position(|p| p.0 == 91).map(|k| k + 1) else {
        // No boundary loops written: its points, after the elevation point, as one ring.
        let pts: Vec<[f64; 2]> = g.iter().enumerate().filter(|(_, p)| p.0 == 10).skip(1).map(|(k, p)| [num(p.1), g.get(k + 1).filter(|q| q.0 == 20).map_or(0.0, |q| num(q.1))]).collect();
        if pts.len() >= 3 {
            rings.push(pts);
        }
        return (rings, solid, vec![]);
    };
    let n_loops = e.i(91, 0).clamp(0, 10_000) as usize;
    let at = |i: usize| g.get(i).copied();
    let fv = |i: usize| at(i).map_or(0.0, |p| num(p.1));
    for _ in 0..n_loops {
        while at(i).is_some_and(|p| p.0 != 92) {
            i += 1;
        }
        let Some((_, fl)) = at(i) else { break };
        let flags = int(fl);
        i += 1;
        let mut ring: Vec<[f64; 2]> = vec![];
        if flags & 2 != 0 {
            // A polyline boundary: 72 has bulges, 73 closed, 93 vertices.
            let mut bulges = false;
            let mut nv = 0usize;
            while let Some((c, v)) = at(i) {
                match c {
                    72 => bulges = int(v) != 0,
                    73 => {}
                    93 => {
                        nv = int(v).clamp(0, 100_000) as usize;
                        i += 1;
                        break;
                    }
                    _ => break,
                }
                i += 1;
            }
            let mut vs: Vec<([f64; 2], f64)> = vec![];
            while vs.len() < nv {
                match at(i) {
                    Some((10, v)) => {
                        let x = num(v);
                        let y = if at(i + 1).is_some_and(|p| p.0 == 20) { i += 1; fv(i) } else { 0.0 };
                        vs.push(([x, y], 0.0));
                    }
                    Some((42, v)) if bulges => {
                        if let Some(l) = vs.last_mut() {
                            l.1 = num(v);
                        }
                    }
                    Some(_) => {}
                    None => break,
                }
                i += 1;
            }
            if bulges && at(i).is_some_and(|p| p.0 == 42) {
                if let Some(l) = vs.last_mut() {
                    l.1 = fv(i);
                }
                i += 1;
            }
            ring = bulged(&vs, true);
        } else {
            // Edges: 93 how many; each 72 its type.
            while at(i).is_some_and(|p| p.0 != 93) {
                i += 1;
            }
            let ne = at(i).map_or(0, |p| int(p.1)).clamp(0, 100_000) as usize;
            i += 1;
            for _ in 0..ne {
                while at(i).is_some_and(|p| p.0 != 72) {
                    i += 1;
                }
                let Some((_, t)) = at(i) else { break };
                let ty = int(t);
                i += 1;
                // This edge's groups: up to the next 72 (another edge) or 97 (the loop's sources).
                let s0 = i;
                while at(i).is_some_and(|p| p.0 != 72 && p.0 != 97 && p.0 != 92) {
                    i += 1;
                }
                let ed = E(&g[s0..i]);
                match ty {
                    1 => {
                        ring.push(ed.p(10));
                        ring.push(ed.p(11));
                    }
                    2 => {
                        let (c, r, a0, a1) = (ed.p(10), ed.f(40, 0.0), ed.f(50, 0.0), ed.f(51, 360.0));
                        let pts = if ed.i(73, 1) != 0 { arc_pts(c, r, a0, a1) } else { let mut v = arc_pts(c, r, 360.0 - a1, 360.0 - a0); v.reverse(); v.iter_mut().for_each(|q| q[1] = 2.0 * c[1] - q[1]); v };
                        ring.extend(pts);
                    }
                    3 => {
                        let (c, m, ratio) = (ed.p(10), ed.p(11), ed.f(40, 1.0));
                        let (a0, a1) = (ed.f(50, 0.0).to_radians(), ed.f(51, 360.0).to_radians());
                        let mut pts = ellipse_pts(c, m, ratio, a0, a1);
                        if ed.i(73, 1) == 0 {
                            pts.reverse();
                        }
                        ring.extend(pts);
                    }
                    4 => {
                        let deg = ed.i(94, 3).clamp(1, 10) as usize;
                        let knots: Vec<f64> = ed.0.iter().filter(|p| p.0 == 40).map(|p| num(p.1)).collect();
                        let ctrl: Vec<[f64; 2]> = ed.0.iter().enumerate().filter(|(_, p)| p.0 == 10).map(|(k, p)| [num(p.1), ed.0.get(k + 1).filter(|q| q.0 == 20).map_or(0.0, |q| num(q.1))]).collect();
                        let w: Vec<f64> = ed.0.iter().filter(|p| p.0 == 42).map(|p| num(p.1)).collect();
                        let fit: Vec<[f64; 2]> = ed.0.iter().enumerate().filter(|(_, p)| p.0 == 11).map(|(k, p)| [num(p.1), ed.0.get(k + 1).filter(|q| q.0 == 21).map_or(0.0, |q| num(q.1))]).collect();
                        ring.extend(spline_pts(deg, &knots, &ctrl, &w).unwrap_or(if fit.len() >= 2 { fit } else { ctrl }));
                    }
                    _ => {}
                }
            }
        }
        // The loop's source objects (97, then 330s).
        if at(i).is_some_and(|p| p.0 == 97) {
            let n = at(i).map_or(0, |p| int(p.1)).clamp(0, 100_000) as usize;
            i += 1 + n.min(g.len().saturating_sub(i));
        }
        ring.dedup();
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    let mut lines = vec![];
    if !solid {
        if let Some(k) = g[i.min(g.len())..].iter().position(|p| p.0 == 78).map(|k| k + i) {
            for p in g.iter().skip(k + 1) {
                match p.0 {
                    53 => lines.push(PatLine { angle: num(p.1), base: [0.0, 0.0], off: [0.0, 0.0], dashes: vec![] }),
                    43 => if let Some(l) = lines.last_mut() { l.base[0] = num(p.1) },
                    44 => if let Some(l) = lines.last_mut() { l.base[1] = num(p.1) },
                    45 => if let Some(l) = lines.last_mut() { l.off[0] = num(p.1) },
                    46 => if let Some(l) = lines.last_mut() { l.off[1] = num(p.1) },
                    79 => {}
                    49 => if let Some(l) = lines.last_mut() { if l.dashes.len() < 32 { l.dashes.push(num(p.1)) } },
                    _ => break,
                }
                if lines.len() > 64 {
                    break;
                }
            }
        }
    }
    (rings, solid, lines)
}

/// A pattern hatch's lines: each family of parallel lines cut to the rings (even-odd), dashed.
fn hatch_lines(rings: &[Vec<[f64; 2]>], pat: &[PatLine]) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = vec![];
    let pts = rings.iter().flatten();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pts {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    if x0 > x1 {
        return out;
    }
    let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
    const MAX_SEGS: usize = 20_000;
    for l in pat {
        let a = l.angle.to_radians();
        let u = [a.cos(), a.sin()];
        let nrm = [-u[1], u[0]];
        let step = l.off[0] * nrm[0] + l.off[1] * nrm[1];
        if step.abs() < 1e-9 {
            continue;
        }
        let shift = l.off[0] * u[0] + l.off[1] * u[1];
        let b0 = l.base[0] * nrm[0] + l.base[1] * nrm[1];
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for c in corners {
            let d = c[0] * nrm[0] + c[1] * nrm[1];
            lo = lo.min(d);
            hi = hi.max(d);
        }
        let (k0, k1) = (((lo - b0) / step).floor().min((hi - b0) / step) as i64, ((hi - b0) / step).ceil().max((lo - b0) / step) as i64);
        let (k0, k1) = (k0.min(k1), k0.max(k1));
        if k1 - k0 > 5000 {
            continue;
        }
        let period: f64 = l.dashes.iter().map(|d| d.abs()).sum();
        for k in k0..=k1 {
            // This line's origin and the points where it crosses the rings.
            let o = [l.base[0] + l.off[0] * k as f64, l.base[1] + l.off[1] * k as f64];
            let mut ts: Vec<f64> = vec![];
            for r in rings {
                for (i, p) in r.iter().enumerate() {
                    let q = r[(i + 1) % r.len()];
                    let (dp, dq) = ((p[0] - o[0]) * nrm[0] + (p[1] - o[1]) * nrm[1], (q[0] - o[0]) * nrm[0] + (q[1] - o[1]) * nrm[1]);
                    if (dp > 0.0) != (dq > 0.0) {
                        let s = dp / (dp - dq);
                        let x = [p[0] + (q[0] - p[0]) * s, p[1] + (q[1] - p[1]) * s];
                        ts.push((x[0] - o[0]) * u[0] + (x[1] - o[1]) * u[1]);
                    }
                }
            }
            ts.sort_by(|a, b| a.total_cmp(b));
            let at = |t: f64| [o[0] + u[0] * t, o[1] + u[1] * t];
            for pair in ts.chunks(2) {
                let [ta, tb] = [pair[0], *pair.get(1).unwrap_or(&pair[0])];
                if tb - ta < 1e-9 {
                    continue;
                }
                if l.dashes.is_empty() || period < 1e-9 {
                    out.push(vec![at(ta), at(tb)]);
                } else {
                    // The dashes from the line's origin, shifted by its offset along it.
                    let phase = (shift * k as f64).rem_euclid(period);
                    let mut t = ((ta + phase) / period).floor() * period - phase;
                    'dash: while t < tb {
                        for d in &l.dashes {
                            let len = d.abs();
                            let (s, e) = (t, t + len);
                            if *d >= 0.0 {
                                let (s2, e2) = (s.max(ta), e.min(tb));
                                if *d == 0.0 && s >= ta && s <= tb {
                                    out.push(vec![at(s), at(s + 1e-3)]);
                                } else if e2 > s2 {
                                    out.push(vec![at(s2), at(e2)]);
                                }
                            }
                            t = e;
                            if t >= tb || out.len() > MAX_SEGS {
                                break 'dash;
                            }
                        }
                    }
                }
                if out.len() > MAX_SEGS {
                    return out;
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Reading

fn mirror_x(g: &mut G) {
    match g {
        G::Poly { pts, .. } => pts.iter_mut().for_each(|p| p[0] = -p[0]),
        G::Fill { rings } => rings.iter_mut().flatten().for_each(|p| p[0] = -p[0]),
        G::Wipe { ring } => ring.iter_mut().for_each(|p| p[0] = -p[0]),
        G::Circle { c, .. } | G::Point { p: c } => c[0] = -c[0],
        G::Arc { c, a0, a1, .. } => {
            c[0] = -c[0];
            let (b0, b1) = (180.0 - *a1, 180.0 - *a0);
            *a0 = b0;
            *a1 = b1;
        }
        G::Text(_) => {}
        // Mirror · move(p) · turn(r) · scale(sx, sy) = move(mirrored p) · turn(−r) · scale(−sx, sy).
        G::Insert { p, rot, sx, .. } => {
            p[0] = -p[0];
            *rot = -*rot;
            *sx = -*sx;
        }
    }
}

/// Reads one entity's groups (`g`, the pairs after its type) into entities (an MTEXT may give
/// several lines).
fn entity(ty: &str, g: &[(i32, &str)], cad: &Cad, out: &mut Vec<CEnt>) -> bool {
    let e = E(g);
    if e.i(60, 0) == 1 {
        return true;
    }
    let layer = e.s(8).unwrap_or("0").trim().to_string();
    let pen = e.pen();
    let mut push = |g: G, ty: &'static str| out.push(CEnt { layer: layer.clone(), pen: pen.clone(), g, ty });
    let mirrored = e.mirrored();
    let mut one = |mut g2: G, ty: &'static str| {
        if mirrored {
            mirror_x(&mut g2);
        }
        push(g2, ty)
    };
    match ty {
        "LINE" => one(G::Poly { pts: vec![e.p(10), e.p(11)], closed: false, w: 0.0 }, "LINE"),
        "POINT" => one(G::Point { p: e.p(10) }, "POINT"),
        "CIRCLE" => one(G::Circle { c: e.p(10), r: e.f(40, 0.0).abs() }, "CIRCLE"),
        "ARC" => one(G::Arc { c: e.p(10), r: e.f(40, 0.0).abs(), a0: e.f(50, 0.0), a1: e.f(51, 360.0) }, "ARC"),
        "ELLIPSE" => {
            let pts = ellipse_pts(e.p(10), e.p(11), e.f(40, 1.0), e.f(41, 0.0), e.f(42, std::f64::consts::TAU));
            let closed = (e.f(42, std::f64::consts::TAU) - e.f(41, 0.0)).rem_euclid(std::f64::consts::TAU) < 1e-6;
            one(G::Poly { pts, closed, w: 0.0 }, "ELLIPSE")
        }
        "LWPOLYLINE" => {
            let mut v: Vec<([f64; 2], f64)> = vec![];
            for (k, &(code, val)) in g.iter().enumerate() {
                if code == 10 {
                    let y = g[k + 1..].iter().take(2).find(|p| p.0 == 20).map_or(0.0, |p| num(p.1));
                    v.push(([num(val), y], 0.0));
                } else if code == 42 {
                    if let Some(last) = v.last_mut() {
                        last.1 = num(val);
                    }
                }
            }
            let closed = e.i(70, 0) & 1 == 1;
            if v.len() >= 2 {
                one(G::Poly { pts: bulged(&v, closed), closed, w: e.f(43, 0.0).max(0.0) }, "LWPOLYLINE");
            }
        }
        "SOLID" | "TRACE" => {
            let (a, b, c, d) = (e.p(10), e.p(11), e.p(12), if e.has(13) { e.p(13) } else { e.p(12) });
            let ring = if c == d { vec![a, b, c] } else { vec![a, b, d, c] };
            one(G::Fill { rings: vec![ring] }, "SOLID");
        }
        "3DFACE" => {
            let pts = vec![e.p(10), e.p(11), e.p(12), if e.has(13) { e.p(13) } else { e.p(12) }];
            one(G::Poly { pts, closed: true, w: 0.0 }, "3DFACE");
        }
        "SPLINE" => {
            let pick = |cx: i32| -> Vec<[f64; 2]> { g.iter().enumerate().filter(|(_, p)| p.0 == cx).map(|(k, p)| [num(p.1), g[k + 1..].iter().take(2).find(|q| q.0 == cx + 10).map_or(0.0, |q| num(q.1))]).collect() };
            let (ctrl, fit) = (pick(10), pick(11));
            let knots: Vec<f64> = g.iter().filter(|p| p.0 == 40).map(|p| num(p.1)).collect();
            let w: Vec<f64> = g.iter().filter(|p| p.0 == 41).map(|p| num(p.1)).collect();
            let deg = e.i(71, 3).clamp(1, 10) as usize;
            let tan = |c: i32| e.has(c).then(|| e.p(c));
            let pts = spline_pts(deg, &knots, &ctrl, &w).unwrap_or_else(|| if fit.len() >= 2 { fit_pts(&fit, tan(12), tan(13)) } else { ctrl });
            if pts.len() >= 2 {
                one(G::Poly { pts, closed: e.i(70, 0) & 1 == 1, w: 0.0 }, "SPLINE");
            }
        }
        "HATCH" => {
            let (rings, solid, pat) = hatch_of(g);
            if rings.is_empty() {
                return true;
            }
            if solid {
                one(G::Fill { rings }, "HATCH");
            } else {
                for seg in hatch_lines(&rings, &pat) {
                    one(G::Poly { pts: seg, closed: false, w: 0.0 }, "HATCH");
                }
            }
        }
        "TEXT" => {
            if let Some(t) = text_of(&e, cad) {
                push(G::Text(t), "TEXT");
            }
        }
        "MTEXT" => {
            // Its first line "MTEXT", the others "MTEXT+" (one text to a reader of words).
            for (k, t) in mtext_of(&e, cad).into_iter().enumerate() {
                push(G::Text(t), if k == 0 { "MTEXT" } else { "MTEXT+" });
            }
        }
        "DIMENSION" | "ARC_DIMENSION" | "LARGE_RADIAL_DIMENSION" | "TABLE" | "ACAD_TABLE" => {
            // Drawn by its block.
            if let Some(n) = e.s(2).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let p = if ty == "TABLE" || ty == "ACAD_TABLE" { e.p(10) } else { [0.0, 0.0] };
                push(G::Insert { name: n.to_string(), p, sx: 1.0, sy: 1.0, rot: 0.0, cols: 1, rows: 1, dc: 0.0, dr: 0.0, attrs: vec![] }, "DIMENSION");
            } else {
                return false;
            }
        }
        "LEADER" => {
            let pts: Vec<[f64; 2]> = g.iter().enumerate().filter(|(_, p)| p.0 == 10).map(|(k, p)| [num(p.1), g[k + 1..].iter().take(2).find(|q| q.0 == 20).map_or(0.0, |q| num(q.1))]).collect();
            if pts.len() >= 2 {
                if e.i(71, 1) != 0 {
                    // Its arrowhead: a small filled triangle at the first point.
                    let (a, b) = (pts[0], pts[1]);
                    let d = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                    let len = (d * 0.3).min(2.5 * e.f(41, 1.0).max(0.1));
                    let (ux, uy) = ((b[0] - a[0]) / d, (b[1] - a[1]) / d);
                    let back = [a[0] + ux * len, a[1] + uy * len];
                    let half = len / 6.0;
                    one(G::Fill { rings: vec![vec![a, [back[0] - uy * half, back[1] + ux * half], [back[0] + uy * half, back[1] - ux * half]]] }, "LEADER");
                }
                one(G::Poly { pts, closed: false, w: 0.0 }, "LEADER");
            }
        }
        "MULTILEADER" | "MLEADER" => {
            // Its context: the text and where it goes; then each leader: its lines' points, its
            // last point and landing.
            let open = |name: &str| g.iter().position(|p| p.1.trim() == name);
            let Some(c0) = open("CONTEXT_DATA{") else { return false };
            let c1 = g.iter().skip(c0).position(|p| p.0 == 302 || p.0 == 301).map_or(g.len(), |k| k + c0);
            let ctx = E(&g[c0..c1]);
            let scale = { let s = ctx.f(40, 1.0); if s > 0.0 { s } else { 1.0 } };
            let arrow = ctx.f(140, e.f(42, 0.18) * scale).abs();
            // The leaders.
            let mut k = c1;
            while k < g.len() {
                if g[k].0 == 302 {
                    let end = g.iter().skip(k).position(|p| p.0 == 303).map_or(g.len(), |x| x + k);
                    let ld = &g[k + 1..end];
                    let first_line = ld.iter().position(|p| p.0 == 304).unwrap_or(ld.len());
                    let head = E(&ld[..first_line]);
                    let (last, dog, dl) = (head.p(10), head.p(11), head.f(40, 0.0));
                    let mut i = first_line;
                    while i < ld.len() {
                        if ld[i].0 == 304 {
                            let e2 = ld.iter().skip(i).position(|p| p.0 == 305).map_or(ld.len(), |x| x + i);
                            let mut pts: Vec<[f64; 2]> = ld[i..e2].iter().enumerate().filter(|(_, p)| p.0 == 10).map(|(j, p)| [num(p.1), ld[i + j + 1..e2].iter().take(2).find(|q| q.0 == 20).map_or(0.0, |q| num(q.1))]).collect();
                            if head.has(10) {
                                pts.push(last);
                            }
                            if pts.len() >= 2 {
                                let (a, b) = (pts[0], pts[1]);
                                let d = (b[0] - a[0]).hypot(b[1] - a[1]);
                                if d > 1e-9 && arrow > 0.0 {
                                    let (ux, uy) = ((b[0] - a[0]) / d, (b[1] - a[1]) / d);
                                    let back = [a[0] + ux * arrow, a[1] + uy * arrow];
                                    let half = arrow / 6.0;
                                    one(G::Fill { rings: vec![vec![a, [back[0] - uy * half, back[1] + ux * half], [back[0] + uy * half, back[1] - ux * half]]] }, "MULTILEADER");
                                }
                                one(G::Poly { pts, closed: false, w: 0.0 }, "MULTILEADER");
                            }
                            i = e2;
                        }
                        i += 1;
                    }
                    if head.has(10) && dl > 0.0 && (dog[0] != 0.0 || dog[1] != 0.0) {
                        one(G::Poly { pts: vec![last, [last[0] + dog[0] * dl, last[1] + dog[1] * dl]], closed: false, w: 0.0 }, "MULTILEADER");
                    }
                    k = end;
                }
                k += 1;
            }
            // The text: multi-line text at its place, attached at the top by its alignment.
            if let Some(t) = ctx.0.iter().find(|p| p.0 == 304 && !p.1.trim_end().ends_with('{')).map(|p| p.1) {
                let col = match ctx.i(171, 1) { 2 => 2, 3 => 3, _ => 1 };
                let (dx, dy) = (ctx.f(13, 1.0), ctx.f(23, 0.0));
                let style = cad.styles.keys().next().cloned().unwrap_or_default();
                let (x, y, h, w) = (ctx.f(12, 0.0).to_string(), ctx.f(22, 0.0).to_string(), ctx.f(41, 2.5).to_string(), ctx.f(43, 0.0).to_string());
                let (cs, dxs, dys) = (col.to_string(), dx.to_string(), dy.to_string());
                let pairs: Vec<(i32, &str)> = vec![(10, &x), (20, &y), (40, &h), (41, &w), (71, &cs), (11, &dxs), (21, &dys), (1, t), (7, &style)];
                let lines = mtext_of(&E(&pairs), cad);
                // A frame round the text when it has one.
                if e.i(292, 0) == 1 && !lines.is_empty() {
                    let hh = lines[0].h;
                    let cw = char_w("") * hh;
                    let len = lines.iter().map(|l| l.s.chars().count() as f64 * cw).fold(0.0, f64::max);
                    let top = [num(&x), num(&y)];
                    let x0 = match col { 2 => top[0] - len / 2.0, 3 => top[0] - len, _ => top[0] } - hh * 0.4;
                    let bottom = lines.last().map_or(top[1] - hh, |l| l.p[1]) - hh * 0.4;
                    one(G::Poly { pts: vec![[x0, top[1] + hh * 0.4], [x0 + len + hh * 0.8, top[1] + hh * 0.4], [x0 + len + hh * 0.8, bottom], [x0, bottom]], closed: true, w: 0.0 }, "MULTILEADER");
                }
                for l in lines {
                    push(G::Text(l), "MULTILEADER");
                }
            }
        }
        "MLINE" => {
            // Each element of a multiline: its vertices moved along their mitre by its offset.
            let mut verts: Vec<([f64; 2], [f64; 2], Vec<f64>)> = vec![];
            let n_el = e.i(73, 0).clamp(0, 16) as usize;
            let mut k = 0;
            while k < g.len() {
                if g[k].0 == 11 {
                    let v = [num(g[k].1), g.get(k + 1).filter(|q| q.0 == 21).map_or(0.0, |q| num(q.1))];
                    let mut j = k + 1;
                    let mut mitre = [0.0, 1.0];
                    let mut offs = vec![];
                    while j < g.len() && g[j].0 != 11 {
                        match g[j].0 {
                            13 => mitre = [num(g[j].1), g.get(j + 1).filter(|q| q.0 == 23).map_or(0.0, |q| num(q.1))],
                            74 => {
                                let n = int(g[j].1).clamp(0, 64) as usize;
                                if n > 0 {
                                    offs.push(g.get(j + 1).filter(|q| q.0 == 41).map_or(0.0, |q| num(q.1)));
                                } else {
                                    offs.push(0.0);
                                }
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    verts.push((v, mitre, offs));
                    k = j;
                    continue;
                }
                k += 1;
            }
            let closed = e.i(71, 0) & 2 != 0;
            let scale = e.f(40, 1.0);
            let _ = scale;
            for el in 0..n_el.max(1) {
                let pts: Vec<[f64; 2]> = verts.iter().map(|(v, m, o)| { let d = o.get(el).copied().unwrap_or(0.0); [v[0] + m[0] * d, v[1] + m[1] * d] }).collect();
                if pts.len() >= 2 {
                    one(G::Poly { pts, closed, w: 0.0 }, "MLINE");
                }
            }
        }
        "IMAGE" => {
            // A picture: its frame (the picture itself is a separate file).
            let (o, u, v) = (e.p(10), e.p(11), e.p(12));
            let (w, h) = (e.f(13, 1.0), e.f(23, 1.0));
            let at = |x: f64, y: f64| [o[0] + u[0] * x + v[0] * y, o[1] + u[1] * x + v[1] * y];
            one(G::Poly { pts: vec![at(0.0, 0.0), at(w, 0.0), at(w, h), at(0.0, h)], closed: true, w: 0.0 }, "IMAGE");
        }
        "WIPEOUT" => {
            // Its clip boundary in its picture's pixel frame (−0.5…0.5), placed by its vectors.
            let (o, u, v) = (e.p(10), e.p(11), e.p(12));
            let (pw, ph) = (e.f(13, 1.0).max(1e-9), e.f(23, 1.0).max(1e-9));
            let clip: Vec<[f64; 2]> = g.iter().enumerate().filter(|(_, p)| p.0 == 14).map(|(k, p)| [num(p.1), g[k + 1..].iter().take(2).find(|q| q.0 == 24).map_or(0.0, |q| num(q.1))]).collect();
            let clip = if clip.len() == 2 { vec![clip[0], [clip[1][0], clip[0][1]], clip[1], [clip[0][0], clip[1][1]]] } else { clip };
            let ring: Vec<[f64; 2]> = clip.iter().map(|c| { let (x, y) = ((c[0] + 0.5) * pw, (0.5 - c[1]) * ph); [o[0] + u[0] * x + v[0] * y, o[1] + u[1] * x + v[1] * y] }).collect();
            if ring.len() >= 3 {
                one(G::Wipe { ring }, "WIPEOUT");
            }
        }
        _ => return false,
    }
    true
}

/// Reads entities from `ps[i..]` up to ENDSEC or ENDBLK into `out`; returns where it stopped.
fn entities(ps: &[(i32, &str)], mut i: usize, cad: &mut Cad, out: &mut Vec<CEnt>, count: &mut usize, paper: &mut Vec<CEnt>) -> Result<usize, String> {
    while i < ps.len() {
        let (c, v) = ps[i];
        if c != 0 {
            i += 1;
            continue;
        }
        if v == "ENDBLK" || v == "ENDSEC" || v == "EOF" {
            return Ok(i);
        }
        *count += 1;
        if *count > MAX_ENTS {
            return Err("That drawing is too large to read.".into());
        }
        let ty = v;
        let mut j = i + 1;
        while j < ps.len() && ps[j].0 != 0 {
            j += 1;
        }
        let g = &ps[i + 1..j];
        let in_paper = E(g).i(67, 0) == 1;
        let target: &mut Vec<CEnt> = if in_paper { paper } else { out };
        match ty {
            "POLYLINE" => {
                // Its vertices follow, to SEQEND.
                let e = E(g);
                let flags = e.i(70, 0);
                let closed = flags & 1 == 1;
                let mut v: Vec<([f64; 2], f64)> = vec![];
                let mut k = j;
                while k < ps.len() && ps[k].0 == 0 && ps[k].1 == "VERTEX" {
                    let mut m = k + 1;
                    while m < ps.len() && ps[m].0 != 0 {
                        m += 1;
                    }
                    let ve = E(&ps[k + 1..m]);
                    // Spline frame points are not drawn.
                    if ve.i(70, 0) & 16 == 0 {
                        v.push((ve.p(10), ve.f(42, 0.0)));
                    }
                    k = m;
                }
                if ps.get(k).is_some_and(|p| p.0 == 0 && p.1 == "SEQEND") {
                    k += 1;
                    while k < ps.len() && ps[k].0 != 0 {
                        k += 1;
                    }
                }
                if flags & (16 | 64) != 0 {
                    *cad.skipped.entry("POLYLINE (mesh)".into()).or_insert(0) += 1;
                } else if v.len() >= 2 {
                    let mut ge = G::Poly { pts: bulged(&v, closed), closed, w: e.f(40, 0.0).max(0.0) };
                    if e.mirrored() {
                        mirror_x(&mut ge);
                    }
                    target.push(CEnt { layer: e.s(8).unwrap_or("0").trim().to_string(), pen: e.pen(), g: ge, ty: "POLYLINE" });
                }
                i = k;
                continue;
            }
            "INSERT" => {
                let e = E(g);
                let name = e.s(2).unwrap_or("").trim().to_string();
                let mut attrs = vec![];
                let mut k = j;
                while k < ps.len() && ps[k].0 == 0 && ps[k].1 == "ATTRIB" {
                    let mut m = k + 1;
                    while m < ps.len() && ps[m].0 != 0 {
                        m += 1;
                    }
                    let ae = E(&ps[k + 1..m]);
                    if let Some(t) = text_of(&ae, cad) {
                        attrs.push(Attr { tag: ae.s(2).unwrap_or("").trim().to_string(), text: t, visible: ae.i(70, 0) & 1 == 0, pen: ae.pen(), layer: ae.s(8).unwrap_or("0").trim().to_string() });
                    }
                    k = m;
                }
                if ps.get(k).is_some_and(|p| p.0 == 0 && p.1 == "SEQEND") {
                    k += 1;
                    while k < ps.len() && ps[k].0 != 0 {
                        k += 1;
                    }
                }
                let (sx, sy) = (e.f(41, 1.0), e.f(42, 1.0));
                let mut ge = G::Insert {
                    name,
                    p: e.p(10),
                    sx: if sx == 0.0 { 1.0 } else { sx },
                    sy: if sy == 0.0 { 1.0 } else { sy },
                    rot: e.f(50, 0.0),
                    cols: e.i(70, 1).clamp(1, 1000) as u32,
                    rows: e.i(71, 1).clamp(1, 1000) as u32,
                    dc: e.f(44, 0.0),
                    dr: e.f(45, 0.0),
                    attrs,
                };
                if e.mirrored() {
                    // (Its attributes have planes of their own, read with them.)
                    mirror_x(&mut ge);
                }
                target.push(CEnt { layer: e.s(8).unwrap_or("0").trim().to_string(), pen: e.pen(), g: ge, ty: "INSERT" });
                i = k;
                continue;
            }
            "ATTDEF" => {
                // An attribute's definition: its default shown only when constant.
                let e = E(g);
                if e.i(70, 0) & 2 != 0 {
                    if let Some(t) = text_of(&e, cad) {
                        target.push(CEnt { layer: e.s(8).unwrap_or("0").trim().to_string(), pen: e.pen(), g: G::Text(t), ty: "ATTDEF" });
                    }
                }
            }
            "SEQEND" | "VERTEX" | "ATTRIB" => {}
            "XLINE" | "RAY" | "VIEWPORT" | "3DSOLID" | "BODY" | "REGION" | "OLE2FRAME" | "MESH" | "SURFACE" => {
                *cad.skipped.entry(ty.to_string()).or_insert(0) += 1;
            }
            _ => {
                let snap = std::mem::take(&mut cad.skipped);
                let ok = entity(ty, g, cad, target);
                cad.skipped = snap;
                if !ok {
                    *cad.skipped.entry(ty.to_string()).or_insert(0) += 1;
                }
            }
        }
        i = j;
    }
    Ok(i)
}

/// Reads the tables: layers, line types, text styles.
fn tables(ps: &[(i32, &str)], mut i: usize, cad: &mut Cad) -> usize {
    while i < ps.len() && ps[i] != (0, "ENDSEC") {
        if ps[i].0 == 0 && matches!(ps[i].1, "LAYER" | "LTYPE" | "STYLE") {
            let ty = ps[i].1;
            let mut j = i + 1;
            while j < ps.len() && ps[j].0 != 0 {
                j += 1;
            }
            let e = E(&ps[i + 1..j]);
            let name = e.s(2).unwrap_or("").trim().to_string();
            match ty {
                "LAYER" if !name.is_empty() => {
                    let c = e.i(62, 7);
                    let col = if let Some(t) = e.s(420) { Col::Rgb(int(t) as u32 & 0xFF_FFFF) } else { Col::Aci(c.unsigned_abs().clamp(1, 255) as u8) };
                    // Off (a negative colour), frozen (70 bit 1), or not plotted (290 = 0) is kept
                    // as drawn: only off and frozen hide it.
                    let hidden = c < 0 || e.i(70, 0) & 1 != 0;
                    let lw = e.i(370, -3).clamp(-3, 211) as i16;
                    cad.layer_order.push(name.clone());
                    cad.layers.insert(name, LayerDef { col, lt: e.s(6).unwrap_or("CONTINUOUS").trim().to_ascii_uppercase(), lw, hidden });
                }
                "LTYPE" if !name.is_empty() => {
                    let dashes: Vec<f64> = e.0.iter().filter(|p| p.0 == 49).map(|p| num(p.1)).take(32).collect();
                    cad.ltypes.insert(name.to_ascii_uppercase(), dashes);
                }
                "STYLE" if !name.is_empty() => {
                    let wf = e.f(41, 1.0);
                    let font = e.s(3).unwrap_or("").trim().to_string();
                    cad.styles.insert(name.to_ascii_uppercase(), StyleDef { wf: if wf > 0.0 { wf } else { 1.0 }, font, h: e.f(40, 0.0).max(0.0) });
                }
                _ => {}
            }
            i = j;
            continue;
        }
        i += 1;
    }
    i
}

/// Reads a DXF drawing.
pub fn read(text: &str) -> Result<Cad, String> {
    if text.len() > crate::doc::MAX_FILE as usize {
        return Err("That drawing is too large to read.".into());
    }
    let ps = pairs(text)?;
    let mut cad = Cad { mm: 1.0, ltscale: 1.0, ..Cad::default() };
    let mut count = 0usize;
    // Tables and header first (entities need the styles), then blocks and entities.
    let mut i = 0;
    while i < ps.len() {
        if ps[i] == (0, "SECTION") {
            match ps.get(i + 1).map_or("", |p| p.1) {
                "HEADER" => {
                    let mut k = i + 2;
                    while k < ps.len() && ps[k] != (0, "ENDSEC") {
                        if ps[k].0 == 9 {
                            let v = ps.get(k + 1).map_or("", |p| p.1);
                            match ps[k].1 {
                                "$INSUNITS" => cad.mm = match v.trim() { "1" => 25.4, "2" => 304.8, "4" => 1.0, "5" => 10.0, "6" => 1000.0, "14" => 100.0, "8" => 0.0254, "9" => 0.0254, "10" => 914.4, _ => 1.0 },
                                "$LTSCALE" => cad.ltscale = { let s = num(v); if s > 0.0 { s } else { 1.0 } },
                                "$EXTMIN" | "$EXTMAX" => {
                                    let (x, y) = (num(v), ps.get(k + 2).filter(|p| p.0 == 20).map_or(0.0, |p| num(p.1)));
                                    let e = cad.ext.get_or_insert([0.0; 4]);
                                    if ps[k].1 == "$EXTMIN" {
                                        e[0] = x;
                                        e[1] = y;
                                    } else {
                                        e[2] = x;
                                        e[3] = y;
                                    }
                                }
                                _ => {}
                            }
                        }
                        k += 1;
                    }
                }
                "TABLES" => {
                    tables(&ps, i + 2, &mut cad);
                }
                _ => {}
            }
        }
        i += 1;
    }
    let mut i = 0;
    let mut paper = vec![];
    while i < ps.len() {
        if ps[i] == (0, "SECTION") {
            let name = ps.get(i + 1).map_or("", |p| p.1);
            i += 2;
            match name {
                "BLOCKS" => {
                    while i < ps.len() && ps[i] != (0, "ENDSEC") {
                        if ps[i] == (0, "BLOCK") {
                            let mut j = i + 1;
                            while j < ps.len() && ps[j].0 != 0 {
                                j += 1;
                            }
                            let e = E(&ps[i + 1..j]);
                            let name = e.s(2).unwrap_or("").trim().to_string();
                            let base = e.p(10);
                            let mut ents = vec![];
                            let mut junk = vec![];
                            let stop = entities(&ps, j, &mut cad, &mut ents, &mut count, &mut junk)?;
                            ents.extend(junk);
                            if base != [0.0, 0.0] {
                                for en in &mut ents {
                                    shift(&mut en.g, [-base[0], -base[1]]);
                                }
                            }
                            let up = name.to_ascii_uppercase();
                            if up.starts_with("*PAPER_SPACE") && paper.is_empty() {
                                paper = ents.clone();
                            }
                            cad.block_names.insert(up.clone(), name);
                            cad.blocks.insert(up, Block { ents });
                            i = stop + 1;
                            continue;
                        }
                        i += 1;
                    }
                }
                "ENTITIES" => {
                    let mut model = vec![];
                    let mut pap = vec![];
                    i = entities(&ps, i, &mut cad, &mut model, &mut count, &mut pap)?;
                    cad.model = model;
                    if !pap.is_empty() {
                        paper = pap;
                    }
                }
                _ => {
                    while i < ps.len() && ps[i] != (0, "ENDSEC") {
                        i += 1;
                    }
                }
            }
        }
        i += 1;
    }
    cad.paper = paper;
    Ok(cad)
}

pub fn shift(g: &mut G, by: [f64; 2]) {
    let mv = |p: &mut [f64; 2]| {
        p[0] += by[0];
        p[1] += by[1];
    };
    match g {
        G::Poly { pts, .. } => pts.iter_mut().for_each(mv),
        G::Fill { rings } => rings.iter_mut().flatten().for_each(mv),
        G::Wipe { ring } => ring.iter_mut().for_each(mv),
        G::Circle { c, .. } | G::Arc { c, .. } | G::Point { p: c } => mv(c),
        G::Text(t) => mv(&mut t.p),
        G::Insert { p, attrs, .. } => {
            mv(p);
            attrs.iter_mut().for_each(|a| mv(&mut a.text.p));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Exploding

/// A 2D transform: x' = a·x + b·y + e, y' = c·x + d·y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tf {
    pub m: [f64; 6],
}

impl Tf {
    pub const ID: Tf = Tf { m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    pub fn ap(&self, p: [f64; 2]) -> [f64; 2] {
        let [a, b, c, d, e, f] = self.m;
        [a * p[0] + b * p[1] + e, c * p[0] + d * p[1] + f]
    }
    /// `o` after `self`.
    pub fn then(&self, o: &Tf) -> Tf {
        let [a, b, c, d, e, f] = self.m;
        let [a2, b2, c2, d2, e2, f2] = o.m;
        Tf { m: [a2 * a + b2 * c, a2 * b + b2 * d, c2 * a + d2 * c, c2 * b + d2 * d, a2 * e + b2 * f + e2, c2 * e + d2 * f + f2] }
    }
    pub fn scale(&self) -> f64 {
        let [a, b, c, d, ..] = self.m;
        ((a * d - b * c).abs()).sqrt()
    }
    pub fn mirrors(&self) -> bool {
        let [a, b, c, d, ..] = self.m;
        a * d - b * c < 0.0
    }
    pub fn uniform(&self) -> bool {
        let [a, b, c, d, ..] = self.m;
        let s = (a * a + c * c).max(1e-24);
        ((a * a + c * c) - (b * b + d * d)).abs() < 1e-9 * s && (a * b + c * d).abs() < 1e-9 * s
    }
    /// An INSERT's placement: scale, then rotate, then move.
    pub fn insert(p: [f64; 2], sx: f64, sy: f64, rot: f64) -> Tf {
        let (s, c) = rot.to_radians().sin_cos();
        Tf { m: [c * sx, -s * sy, s * sx, c * sy, p[0], p[1]] }
    }
    /// The direction (degrees) a direction of `deg` goes to.
    fn angle(&self, deg: f64) -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let [a, b, cc, d, ..] = self.m;
        (cc * c + d * s).atan2(a * c + b * s).to_degrees()
    }
}

/// What a piece is, in millimetres with y down.
#[derive(Clone, Debug, PartialEq)]
pub enum PG {
    Line { pts: Vec<[f64; 2]>, closed: bool },
    /// Filled rings (even-odd); `paper` in the paper's colour (a white-out).
    Fill { rings: Vec<Vec<[f64; 2]>>, paper: bool },
    Circle { c: [f64; 2], r: f64 },
    /// Clockwise from a0 to a1 degrees (y down).
    Arc { c: [f64; 2], r: f64, a0: f64, a1: f64 },
    /// A text line from its point on the baseline at its alignment, turned `rot` degrees clockwise.
    Text { p: [f64; 2], h: f64, s: String, rot: f64, al: HAl, wf: f64, fit: Option<f64>, stroke_font: bool },
}

/// One piece of the drawing, resolved: its layer, colour (0xRRGGBB, black for index 7), width
/// (mm, 0 thin), dashes (mm) and shape; `src` the model-space entity it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub src: usize,
    pub layer: String,
    pub rgb: u32,
    pub w: f64,
    pub dash: Vec<f64>,
    pub g: PG,
}

/// A pen resolved inside a block: what ByBlock takes, and the layer an entity on layer 0 takes.
#[derive(Clone)]
struct Ctx {
    rgb: u32,
    lt: String,
    lw: i16,
    layer: String,
}

impl Cad {
    /// The layer an entity is drawn on (one on layer 0 in a block takes its insert's).
    fn eff_layer<'a>(&self, l: &'a str, ctx: Option<&'a Ctx>) -> &'a str {
        match ctx {
            Some(c) if l == "0" => &c.layer,
            _ => l,
        }
    }
    fn layer_def(&self, l: &str) -> LayerDef {
        self.layers.get(l).cloned().unwrap_or_default()
    }
    fn resolve(&self, pen: &Pen, layer: &str, ctx: Option<&Ctx>) -> Ctx {
        let l = self.eff_layer(layer, ctx).to_string();
        let ld = self.layer_def(&l);
        let col = match pen.col {
            Col::ByLayer => ld.col,
            Col::ByBlock => return_col(ctx),
            c => c,
        };
        let rgb = match col {
            Col::Aci(i) => aci_rgb(i),
            Col::Rgb(c) => c,
            _ => ctx.map_or(0xFFFFFF, |c| c.rgb),
        };
        let lt = match &pen.lt {
            Lt::ByLayer => ld.lt.clone(),
            Lt::ByBlock => ctx.map_or("CONTINUOUS".into(), |c| c.lt.clone()),
            Lt::Named(n) => n.clone(),
        };
        let lw = match pen.lw {
            -1 => ld.lw,
            -2 => ctx.map_or(-3, |c| c.lw),
            w => w,
        };
        Ctx { rgb, lt, lw, layer: l }
    }
    /// Is this layer hidden (off or frozen)?
    pub fn hidden(&self, l: &str) -> bool {
        self.layers.get(l).is_some_and(|d| d.hidden)
    }
}

fn return_col(ctx: Option<&Ctx>) -> Col {
    Col::Rgb(ctx.map_or(0xFFFFFF, |c| c.rgb))
}

/// Explodes the model space (or the paper space when `paper`, or the model is empty) into pieces.
pub fn explode(cad: &Cad, paper: bool) -> Vec<Piece> {
    let ents = if paper || cad.model.is_empty() { &cad.paper } else { &cad.model };
    let mut out = vec![];
    for (i, e) in ents.iter().enumerate() {
        explode_one(cad, e, Tf::ID, None, i, 0, &mut out);
        if out.len() > MAX_PIECES {
            break;
        }
    }
    out
}

/// The pieces of one model-space entity.
pub fn explode_ent(cad: &Cad, e: &CEnt, src: usize) -> Vec<Piece> {
    let mut out = vec![];
    explode_one(cad, e, Tf::ID, None, src, 0, &mut out);
    out
}

fn explode_one(cad: &Cad, e: &CEnt, tf: Tf, ctx: Option<&Ctx>, src: usize, depth: usize, out: &mut Vec<Piece>) {
    if depth > MAX_DEPTH || out.len() > MAX_PIECES {
        return;
    }
    let r = cad.resolve(&e.pen, &e.layer, ctx);
    if cad.hidden(&r.layer) {
        return;
    }
    let mm = cad.mm;
    let k = tf.scale();
    let to = |p: [f64; 2]| { let q = tf.ap(p); [q[0] * mm, -q[1] * mm] };
    let w = |own: f64| -> f64 {
        if own > 0.0 {
            own * k * mm
        } else if r.lw > 0 {
            r.lw as f64 / 100.0
        } else {
            0.0
        }
    };
    let dash = || -> Vec<f64> {
        let name = r.lt.as_str();
        if name == "CONTINUOUS" || name.is_empty() {
            return vec![];
        }
        let Some(p) = cad.ltypes.get(name) else { return vec![] };
        let s = cad.ltscale * e.pen.lts * k * mm;
        let mut v: Vec<f64> = p.iter().map(|d| (if *d == 0.0 { 0.15 / s.max(1e-9) } else { d.abs() }) * s).collect();
        // A pattern that starts with a gap: drawn as a dash after it.
        if p.first().is_some_and(|d| *d < 0.0) {
            v.rotate_left(1);
        }
        if v.len() % 2 == 1 {
            v.push(*v.last().unwrap_or(&1.0));
        }
        if v.iter().sum::<f64>() < 0.05 {
            return vec![];
        }
        v
    };
    let piece = |g: PG, w: f64, dash: Vec<f64>| Piece { src, layer: r.layer.clone(), rgb: on_paper(r.rgb), w, dash, g };
    match &e.g {
        G::Poly { pts, closed, w: own } => {
            if pts.len() >= 2 {
                out.push(piece(PG::Line { pts: pts.iter().map(|p| to(*p)).collect(), closed: *closed }, w(*own), dash()));
            }
        }
        G::Fill { rings } => out.push(piece(PG::Fill { rings: rings.iter().map(|rg| rg.iter().map(|p| to(*p)).collect()).collect(), paper: false }, 0.0, vec![])),
        G::Wipe { ring } => out.push(piece(PG::Fill { rings: vec![ring.iter().map(|p| to(*p)).collect()], paper: true }, 0.0, vec![])),
        // A point: a dot, but for the reference points dimensions keep on their own layer.
        G::Point { .. } if r.layer.eq_ignore_ascii_case("DEFPOINTS") => {}
        G::Point { p } => {
            let q = to(*p);
            out.push(piece(PG::Circle { c: q, r: 0.1 }, 0.0, vec![]));
        }
        G::Circle { c, r: rad } => {
            if tf.uniform() {
                out.push(piece(PG::Circle { c: to(*c), r: rad * k * mm }, w(0.0), dash()));
            } else {
                out.push(piece(PG::Line { pts: arc_pts(*c, *rad, 0.0, 360.0).into_iter().map(to).collect(), closed: true }, w(0.0), dash()));
            }
        }
        G::Arc { c, r: rad, a0, a1 } => {
            if tf.uniform() {
                // y down: counter-clockwise a0→a1 becomes clockwise from −a1 to −a0 (a mirror
                // swaps them back).
                let (b0, b1) = (tf.angle(*a0), tf.angle(*a1));
                let (s0, s1) = if tf.mirrors() { (b1, b0) } else { (b0, b1) };
                out.push(piece(PG::Arc { c: to(*c), r: rad * k * mm, a0: (-s1).rem_euclid(360.0), a1: (-s0).rem_euclid(360.0) }, w(0.0), dash()));
            } else {
                out.push(piece(PG::Line { pts: arc_pts(*c, *rad, *a0, *a1).into_iter().map(to).collect(), closed: false }, w(0.0), dash()));
            }
        }
        G::Text(t) => out.push(text_piece(cad, t, &tf, mm, src, r.layer.clone(), on_paper(r.rgb))),
        G::Insert { name, p, sx, sy, rot, cols, rows, dc, dr, attrs } => {
            let Some(b) = cad.blocks.get(&name.to_ascii_uppercase()) else { return };
            let inner = Ctx { rgb: r.rgb, lt: r.lt.clone(), lw: r.lw, layer: r.layer.clone() };
            let (cols, rows) = ((*cols).min(100), (*rows).min(100));
            for ci in 0..cols {
                for ri in 0..rows {
                    // An array's copies step along the insert's own turned axes.
                    let (s, c) = rot.to_radians().sin_cos();
                    let (ox, oy) = (*dc * ci as f64, *dr * ri as f64);
                    let at = [p[0] + ox * c - oy * s, p[1] + ox * s + oy * c];
                    let t = Tf::insert(at, *sx, *sy, *rot).then(&tf);
                    for be in &b.ents {
                        explode_one(cad, be, t, Some(&inner), src, depth + 1, out);
                    }
                }
            }
            for a in attrs.iter().filter(|a| a.visible) {
                let ra = cad.resolve(&a.pen, &a.layer, ctx);
                if cad.hidden(&ra.layer) {
                    continue;
                }
                out.push(text_piece(cad, &a.text, &tf, mm, src, ra.layer.clone(), on_paper(ra.rgb)));
            }
        }
    }
}

fn text_piece(cad: &Cad, t: &TextLine, tf: &Tf, mm: f64, src: usize, layer: String, rgb: u32) -> Piece {
    let q = tf.ap(t.p);
    let k = tf.scale();
    let mut rot = tf.angle(t.rot);
    let mut al = t.al;
    if tf.mirrors() {
        // Shown readable: turned round, its alignment swapped.
        rot += 180.0;
        al = match al { HAl::Left => HAl::Right, HAl::Right => HAl::Left, c => c };
    }
    let font = cad.styles.get(&t.style).map_or("", |s| s.font.as_str());
    let stroke_font = char_w(font) > 0.7;
    Piece {
        src,
        layer,
        rgb,
        w: 0.0,
        dash: vec![],
        g: PG::Text { p: [q[0] * mm, -q[1] * mm], h: t.h * k * mm, s: t.s.clone(), rot: (-rot).rem_euclid(360.0), al, wf: t.wf, fit: t.fit.map(|f| f * k * mm), stroke_font },
    }
}

/// The bounding box of pieces: (x0, y0, x1, y1).
pub fn bbox(ps: &[Piece]) -> Option<[f64; 4]> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut add = |p: [f64; 2]| {
        if p[0].is_finite() && p[1].is_finite() {
            b[0] = b[0].min(p[0]);
            b[1] = b[1].min(p[1]);
            b[2] = b[2].max(p[0]);
            b[3] = b[3].max(p[1]);
        }
    };
    for p in ps {
        match &p.g {
            PG::Line { pts, .. } => pts.iter().for_each(|q| add(*q)),
            PG::Fill { rings, .. } => rings.iter().flatten().for_each(|q| add(*q)),
            PG::Circle { c, r } | PG::Arc { c, r, .. } => {
                add([c[0] - r, c[1] - r]);
                add([c[0] + r, c[1] + r]);
            }
            PG::Text { p, h, s, rot, wf, fit, al, .. } => {
                let len = fit.unwrap_or(h * 0.7 * wf * s.chars().count() as f64);
                let start = match al { HAl::Left => 0.0, HAl::Center => -len / 2.0, HAl::Right => -len };
                let (sn, cs) = rot.to_radians().sin_cos();
                for (a, u) in [(start, 0.0), (start + len, 0.0), (start, *h), (start + len, *h)] {
                    add([p[0] + a * cs + u * sn, p[1] + a * sn - u * cs]);
                }
            }
        }
    }
    (b[0].is_finite() && b[2] >= b[0]).then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dxf(tables: &str, blocks: &str, ents: &str) -> String {
        format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n9\n$LTSCALE\n40\n1.0\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n{tables}0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{ents}0\nENDSEC\n0\nEOF\n")
    }

    #[test]
    fn the_colour_table() {
        assert_eq!(aci_rgb(1), 0xFF0000);
        assert_eq!(aci_rgb(7), 0xFFFFFF);
        assert_eq!(aci_rgb(10), 0xFF0000);
        assert_eq!(aci_rgb(11), 0xFF7F7F);
        assert_eq!(aci_rgb(12), 0xA50000);
        assert_eq!(aci_rgb(13), 0xA55252);
        assert_eq!(aci_rgb(94), 0x007F00);
        assert_eq!(aci_rgb(19), 0x261313);
        assert_eq!(aci_rgb(20), 0xFF3F00);
        assert_eq!(aci_rgb(30), 0xFF7F00);
        assert_eq!(aci_rgb(40), 0xFFBF00);
        assert_eq!(aci_rgb(140), 0x00BFFF);
        assert_eq!(aci_rgb(250), 0x333333);
        assert_eq!(aci_rgb(254), 0xBEBEBE);
        assert_eq!(aci_rgb(255), 0xFFFFFF);
    }

    #[test]
    fn pens_come_from_the_entity_its_layer_and_its_block() {
        let t = "0\nTABLE\n2\nLTYPE\n0\nLTYPE\n2\nDASHED\n49\n4.0\n49\n-2.0\n0\nENDTAB\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nP\n62\n1\n6\nCONTINUOUS\n370\n50\n0\nLAYER\n2\nS\n62\n5\n6\nDASHED\n0\nLAYER\n2\nOFF\n62\n-3\n0\nENDTAB\n";
        let b = "0\nBLOCK\n2\nB\n10\n0\n20\n0\n0\nLINE\n8\n0\n62\n0\n10\n0\n20\n0\n11\n1\n21\n0\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n0\n21\n1\n0\nENDBLK\n";
        let e = "0\nLINE\n8\nP\n10\n0\n20\n0\n11\n10\n21\n0\n0\nLINE\n8\nS\n10\n0\n20\n0\n11\n10\n21\n0\n0\nLINE\n8\nP\n62\n3\n420\n1193046\n10\n0\n20\n0\n11\n10\n21\n0\n0\nLINE\n8\nOFF\n10\n0\n20\n0\n11\n10\n21\n0\n0\nINSERT\n8\nS\n62\n2\n2\nB\n10\n5\n20\n5\n";
        let cad = read(&dxf(t, b, e)).unwrap();
        let ps = explode(&cad, false);
        assert_eq!(ps.len(), 5, "{ps:?}");
        assert_eq!((ps[0].rgb, ps[0].w, ps[0].dash.is_empty()), (0xFF0000, 0.5, true));
        assert_eq!((ps[1].rgb, ps[1].dash.clone()), (0x0000FF, vec![4.0, 2.0]));
        assert_eq!(ps[2].rgb, 0x123456, "a true colour wins over an index");
        // The block: the first line ByBlock (the insert's yellow), the second on layer 0, so the
        // insert's layer S (blue, dashed).
        assert_eq!((ps[3].rgb, ps[3].layer.as_str()), (0xFFFF00, "S"));
        assert_eq!((ps[4].rgb, ps[4].dash.clone()), (0x0000FF, vec![4.0, 2.0]));
        // Lines are in millimetres with y down.
        assert!(matches!(&ps[4].g, PG::Line { pts, .. } if pts == &vec![[5.0, -5.0], [5.0, -6.0]]));
    }

    #[test]
    fn text_sits_on_its_alignment() {
        let e = "0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n2\n1\nAB\n72\n1\n11\n50\n21\n10\n0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n2\n1\nMID\n72\n4\n11\n20\n21\n20\n0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n2\n1\nTOP\n72\n2\n73\n3\n11\n30\n21\n30\n50\n90\n0\nTEXT\n8\n0\n10\n1\n20\n1\n40\n2\n1\nFIT\n72\n5\n11\n11\n21\n1\n";
        let cad = read(&dxf("", "", e)).unwrap();
        let ps = explode(&cad, false);
        let t: Vec<_> = ps.iter().map(|p| match &p.g { PG::Text { p, rot, al, fit, s, .. } => (s.clone(), *p, *rot, *al, *fit), _ => panic!() }).collect();
        assert_eq!(t[0], ("AB".into(), [50.0, -10.0], 0.0, HAl::Center, None));
        assert_eq!(t[1], ("MID".into(), [20.0, -19.0], 0.0, HAl::Center, None), "middle: the baseline half its height below");
        // Top-right, turned 90°: its baseline 2 to the right of the point (y down, clockwise 270).
        let (_, p, rot, al, _) = &t[2];
        assert!((p[0] - 32.0).abs() < 1e-9 && (p[1] + 30.0).abs() < 1e-9 && (*rot - 270.0).abs() < 1e-9 && *al == HAl::Right, "{:?}", t[2]);
        assert_eq!(t[3].4, Some(10.0), "fitted between its two points");
    }

    #[test]
    fn mtext_wraps_and_attaches() {
        let e = "0\nMTEXT\n8\n0\n10\n0\n20\n100\n40\n2\n41\n30\n71\n1\n1\n{\\fArial|b1;ONE}\\PTWO WORDS HERE AND MORE WORDS\n";
        let cad = read(&dxf("", "", e)).unwrap();
        let ps = explode(&cad, false);
        let lines: Vec<(String, f64)> = ps.iter().map(|p| match &p.g { PG::Text { s, p, .. } => (s.clone(), p[1]), _ => panic!() }).collect();
        assert_eq!(lines[0].0, "ONE");
        assert!(lines.len() >= 3, "wrapped at its width: {lines:?}");
        assert!((lines[0].1 - -98.0).abs() < 1e-9, "the first baseline one height below the top: {lines:?}");
        assert!(lines.windows(2).all(|w| (w[1].1 - w[0].1 - 2.0 * 5.0 / 3.0).abs() < 1e-9));
    }

    #[test]
    fn hatches_fill_and_pattern() {
        let solid = "0\nHATCH\n8\n0\n10\n0\n20\n0\n2\nSOLID\n70\n1\n91\n1\n92\n2\n72\n0\n73\n1\n93\n4\n10\n0\n20\n0\n10\n10\n20\n0\n10\n10\n20\n10\n10\n0\n20\n10\n97\n0\n75\n0\n76\n1\n98\n0\n";
        let pat = "0\nHATCH\n8\n0\n10\n0\n20\n0\n2\nANSI31\n70\n0\n91\n1\n92\n1\n93\n4\n72\n1\n10\n0\n20\n0\n11\n10\n21\n0\n72\n1\n10\n10\n20\n0\n11\n10\n21\n10\n72\n1\n10\n10\n20\n10\n11\n0\n21\n10\n72\n1\n10\n0\n20\n10\n11\n0\n21\n0\n97\n0\n75\n0\n76\n1\n52\n0\n41\n1\n77\n0\n78\n1\n53\n45\n43\n0\n44\n0\n45\n-2.245\n46\n2.245\n79\n0\n98\n0\n";
        let cad = read(&dxf("", "", &format!("{solid}{pat}"))).unwrap();
        let ps = explode(&cad, false);
        assert!(matches!(&ps[0].g, PG::Fill { rings, .. } if rings[0].len() == 4));
        let lines: Vec<_> = ps[1..].iter().filter(|p| matches!(p.g, PG::Line { .. })).collect();
        assert!((4..=5).contains(&lines.len()), "45° lines 3.175 apart across a 10 × 10 square (14.1 across): {}", lines.len());
        for l in &lines {
            if let PG::Line { pts, .. } = &l.g {
                assert!(pts.iter().all(|p| p[0] >= -1e-6 && p[0] <= 10.0 + 1e-6 && p[1] <= 1e-6 && p[1] >= -10.0 - 1e-6), "cut to the square: {pts:?}");
            }
        }
    }

    #[test]
    fn splines_curves_and_mirrors() {
        // A quadratic spline: (0,0) (5,10) (10,0), clamped.
        let sp = "0\nSPLINE\n8\n0\n70\n8\n71\n2\n72\n6\n73\n3\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n10\n0\n20\n0\n10\n5\n20\n10\n10\n10\n20\n0\n";
        // An arc in a mirrored plane: centre (−5, 0) in plan.
        let arc = "0\nARC\n8\n0\n10\n5\n20\n0\n40\n2\n50\n0\n51\n90\n230\n-1\n";
        let cad = read(&dxf("", "", &format!("{sp}{arc}"))).unwrap();
        let ps = explode(&cad, false);
        let PG::Line { pts, .. } = &ps[0].g else { panic!() };
        let mid = pts[pts.len() / 2];
        assert!((mid[0] - 5.0).abs() < 1e-6 && (mid[1] + 5.0).abs() < 1e-6, "the spline's middle at (5, 5): {mid:?}");
        let PG::Arc { c, .. } = &ps[1].g else { panic!() };
        assert_eq!(*c, [-5.0, 0.0]);
    }

    #[test]
    fn inserts_arrays_and_attributes() {
        let b = "0\nBLOCK\n2\nV\n10\n1\n20\n1\n0\nCIRCLE\n8\n0\n10\n1\n20\n1\n40\n0.5\n0\nENDBLK\n";
        let e = "0\nINSERT\n8\n0\n66\n1\n2\nV\n10\n10\n20\n10\n70\n2\n71\n3\n44\n5\n45\n4\n0\nATTRIB\n8\n0\n10\n12\n20\n10\n40\n1\n1\nV-101\n2\nTAG\n70\n0\n0\nSEQEND\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n1\n";
        let cad = read(&dxf("", b, e)).unwrap();
        let ps = explode(&cad, false);
        let circles = ps.iter().filter(|p| matches!(p.g, PG::Circle { .. })).count();
        assert_eq!(circles, 6, "2 columns × 3 rows");
        assert!(ps.iter().any(|p| matches!(&p.g, PG::Text { s, .. } if s == "V-101")));
        assert!(ps.iter().any(|p| matches!(p.g, PG::Line { .. })), "the line after the insert's attributes is read");
        assert!(ps.iter().any(|p| matches!(p.g, PG::Circle { c, .. } if c == [10.0, -10.0])), "the block's base point at the insertion point");
    }

    #[test]
    fn binary_dxf_and_code_pages() {
        // An ASCII drawing written as a binary DXF (two-byte group codes), read back the same.
        let ascii = dxf("0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nP\n62\n1\n370\n50\n0\nENDTAB\n", "", "0\nLINE\n8\nP\n10\n0\n20\n0\n11\n10\n21\n5\n0\nTEXT\n8\nP\n10\n1\n20\n2\n40\n2.5\n1\nCAF\u{c9} 90%%d\n");
        let mut bin = b"AutoXXX Binary DXF\r\n\x1a\0".to_vec();
        let ps = pairs(&ascii).unwrap();
        for (c, v) in &ps {
            bin.extend_from_slice(&(*c as u16).to_le_bytes());
            match c {
                10..=59 => bin.extend_from_slice(&num(v).to_le_bytes()),
                60..=79 | 370..=389 => bin.extend_from_slice(&(int(v) as i16).to_le_bytes()),
                _ => {
                    // Text in the Western code page, as a drawing before 2007 has it.
                    bin.extend(v.chars().map(|ch| if ch == '\u{c9}' { 0xC9 } else { ch as u8 }));
                    bin.push(0);
                }
            }
        }
        let text = crate::dxfin::source(&bin);
        let cad = read(&text).unwrap();
        let ps = explode(&cad, false);
        assert_eq!(ps.len(), 2, "{text}");
        assert_eq!((ps[0].rgb, ps[0].w), (0xFF0000, 0.5));
        assert!(matches!(&ps[1].g, PG::Text { s, .. } if s == "CAF\u{c9} 90°"));
        // An ASCII DXF in the Western code page: accents and the euro sign.
        let mut ascii_cp = ascii.replace('\u{c9}', "#").into_bytes();
        let k = ascii_cp.iter().position(|b| *b == b'#').unwrap();
        ascii_cp[k] = 0x80;
        assert!(read(&crate::dxfin::source(&ascii_cp)).unwrap().model.iter().any(|e| matches!(&e.g, G::Text(t) if t.s.starts_with("CAF€"))));
        // A damaged binary DXF: an error or a drawing, never a panic.
        for cut in [30, bin.len() / 2, bin.len() - 3] {
            let _ = read(&crate::dxfin::source(&bin[..cut]));
        }
    }

    /// The public sample drawings of the ACadSharp project (MIT; downloaded by CI into
    /// `CAD_SAMPLES`, never kept here): every DWG from release 12 to 2018 and every ASCII and
    /// binary DXF reads, the same drawing the same in each.
    #[test]
    fn the_public_sample_drawings_read() {
        let Ok(dir) = std::env::var("CAD_SAMPLES") else {
            eprintln!("CAD_SAMPLES not set: the sample drawings are read in CI");
            return;
        };
        let mut counts: Vec<(String, usize)> = vec![];
        for f in std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()) {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            if !name.starts_with("sample_") || !(name.ends_with(".dwg") || name.ends_with(".dxf")) {
                continue;
            }
            let bytes = std::fs::read(&f).unwrap();
            let text = crate::dxfin::source_checked(&bytes);
            if name.starts_with("sample_AC1006") || name.starts_with("sample_AC1004") || name.starts_with("sample_AC1003") {
                assert!(text.is_err(), "{name}: refused, before release 12");
                continue;
            }
            let text = text.unwrap_or_else(|e| panic!("{name}: {e}"));
            let cad = read(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let n = explode(&cad, false).len();
            assert!(n > 1000, "{name}: {n} pieces");
            counts.push((name, n));
        }
        assert!(counts.len() >= 20, "{counts:?}");
        // The same drawing written as DWG, ASCII DXF and binary DXF of one release: the same pieces
        // (within a few, for numbers rounded in writing).
        for (name, n) in &counts {
            let release = &name[..13];
            // (An R12 DWG's anonymous blocks come back numbered apart from its DXF's: its DXF
            // twins are compared.)
            let r12_dwg = |n: &str| n.starts_with("sample_AC1009") && n.ends_with(".dwg");
            for (other, m) in counts.iter().filter(|(o, _)| &o[..13] == release && o != name && !r12_dwg(o) && !r12_dwg(name)) {
                assert!((*n as f64 - *m as f64).abs() <= 3.0 + 0.01 * *n as f64, "{name} {n} against {other} {m}");
            }
        }
    }

    #[test]
    fn text_codes_decode() {
        assert_eq!(decode_line("45%%d %%p0.5 %%c50 100%%% \\U+00B5m %%uUNDER%%u"), "45° ±0.5 ⌀50 100% µm UNDER");
        assert_eq!(mtext_lines("A\\PB{\\H2;C}\\S1^2;"), vec!["A".to_string(), "BC1/2".into()]);
    }
}
