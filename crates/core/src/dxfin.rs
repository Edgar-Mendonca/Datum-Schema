//! Reading DXF drawings (ASCII DXF, any release from R12 on): the blocks and the entities of the
//! model space, flattened into Datum Schema's drawing primitives in millimetres with y down. Used
//! by the legend import (a client's symbols are the blocks of their legend sheet) and by the
//! background import (an old drawing to trace over).
//!
//! Read: LINE, LWPOLYLINE (with arcs by bulge), POLYLINE with VERTEX, CIRCLE, ARC, ELLIPSE, SPLINE
//! (through its fit or control points), SOLID and TRACE, HATCH with solid fill (polyline and line
//! boundaries), TEXT, MTEXT (formatting removed), INSERT (nested blocks, scale, rotation, the
//! attributes it carries). Everything else (dimensions, images, 3D entities) is skipped and
//! counted. Other CAD formats are not read: save them as DXF from the CAD program.

use crate::symbols::Prim;
use std::collections::HashMap;

/// One entity, in drawing units with y up, as the file has it.
#[derive(Clone, Debug)]
pub enum Ent {
    Poly { pts: Vec<[f64; 2]>, closed: bool, fill: bool },
    Circle { c: [f64; 2], r: f64 },
    Text { p: [f64; 2], h: f64, s: String, rot: f64, anchor: u8 },
    /// A block placed: its attributes are (tag, value, where, height, visible), placed in the
    /// insert's surroundings (not the block's own coordinates).
    Insert { name: String, p: [f64; 2], sx: f64, sy: f64, rot: f64, attribs: Vec<Attrib> },
}

#[derive(Clone, Debug)]
pub struct Attrib {
    pub tag: String,
    pub value: String,
    pub p: [f64; 2],
    pub h: f64,
    pub visible: bool,
}

#[derive(Debug, Default)]
pub struct Dxf {
    /// Millimetres per drawing unit ($INSUNITS; unitless drawings are taken as millimetres).
    pub mm: f64,
    pub blocks: HashMap<String, Vec<Ent>>,
    /// The model space.
    pub ents: Vec<Ent>,
    /// Each model-space entity's layer (the same order as `ents`).
    pub layers: Vec<String>,
    /// Entity types skipped, with how many.
    pub skipped: std::collections::BTreeMap<String, usize>,
    /// How each entity is drawn, when known (a PDF page; the same order as `ents`; empty for a DXF).
    pub styles: Vec<crate::drawing::Style>,
    /// Entities set aside as not part of the plant (a PDF page's tables, frame, marks: 0.11.14),
    /// with their layers and looks: kept for the drawing layer.
    pub aside: Vec<(Ent, String, crate::drawing::Style)>,
    /// Where a PDF page's pictures are: (x0, y0, x1, y1) in its units, y up.
    pub pictures: Vec<[f64; 4]>,
    /// A DXF or DWG as read, with its pens, layers and blocks: what its drawing layer is made of.
    pub cad: Option<std::sync::Arc<crate::cad::Cad>>,
}

impl Dxf {
    /// How entity i is drawn (a plain thin black line when not known).
    pub fn style(&self, i: usize) -> crate::drawing::Style {
        self.styles.get(i).cloned().unwrap_or_default()
    }
}

const MAX_ENTS: usize = crate::cad::MAX_ENTS;

/// Points of an arc from a0 to a1 degrees (counter-clockwise, y up).
fn arc_pts(c: [f64; 2], r: f64, a0: f64, a1: f64) -> Vec<[f64; 2]> {
    crate::cad::arc_pts(c, r, a0, a1)
}

/// A drawing's entity as the converter reads it: a text by the middle of its height at its
/// alignment (left, centre or right), arcs and curves as points, fills as filled polylines.
fn ent_of(e: &crate::cad::CEnt) -> Option<Ent> {
    use crate::cad::{HAl, G};
    Some(match &e.g {
        // A closed polyline drawn wider than half its size is a filled blob (a donut: a junction
        // dot), 0.11.30.
        G::Poly { pts, closed, w } => {
            let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
            let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
            let size = (x1 - x0).max(y1 - y0);
            let blob = *closed && *w > 0.0 && pts.len() >= 2 && size.is_finite() && *w * 2.0 >= size;
            Ent::Poly { pts: pts.clone(), closed: *closed, fill: blob }
        }
        G::Fill { rings } => Ent::Poly { pts: rings.first()?.clone(), closed: true, fill: true },
        G::Wipe { .. } | G::Point { .. } => return None,
        G::Circle { c, r } => Ent::Circle { c: *c, r: *r },
        G::Arc { c, r, a0, a1 } => Ent::Poly { pts: arc_pts(*c, *r, *a0, *a1), closed: false, fill: false },
        G::Text(t) => Ent::Text { p: text_mid(t), h: t.h, s: crate::clip(&t.s, 300), rot: t.rot, anchor: match t.al { HAl::Left => 0, HAl::Center => 1, HAl::Right => 2 } },
        G::Insert { name, p, sx, sy, rot, attrs, .. } => Ent::Insert {
            name: name.clone(),
            p: *p,
            sx: *sx,
            sy: *sy,
            rot: *rot,
            attribs: attrs.iter().map(|a| Attrib { tag: a.tag.clone(), value: a.text.s.clone(), p: text_mid(&a.text), h: a.text.h, visible: a.visible }).collect(),
        },
    })
}

/// A text line's point at the middle of its height (its point is on its baseline).
fn text_mid(t: &crate::cad::TextLine) -> [f64; 2] {
    let (s, c) = t.rot.to_radians().sin_cos();
    [t.p[0] - s * t.h / 2.0, t.p[1] + c * t.h / 2.0]
}

/// Reads a DXF file (`crate::cad` reads it; this is the converter's view of it, with the full
/// drawing kept in `cad`).
pub fn read(text_in: &str) -> Result<Dxf, String> {
    let cad = crate::cad::read(text_in)?;
    let mut d = Dxf { mm: cad.mm, skipped: cad.skipped.clone(), ..Dxf::default() };
    let ents = if cad.model.is_empty() { &cad.paper } else { &cad.model };
    for e in ents {
        if cad.hidden(&e.layer) {
            continue;
        }
        // An MTEXT's further lines join its first: one text, as it was written.
        if e.ty == "MTEXT+" {
            if let (Some(Ent::Text { s, .. }), crate::cad::G::Text(t)) = (d.ents.last_mut(), &e.g) {
                *s = crate::clip(&format!("{s} {}", t.s), 300);
                continue;
            }
        }
        if let Some(x) = ent_of(e) {
            d.ents.push(x);
            d.layers.push(e.layer.clone());
            // How it is drawn (its colour and dashes, resolved): for its service by the legend.
            let st = crate::cad::explode_ent(&cad, e, 0).first().map(|pc| crate::drawing::Style { stroke: pc.rgb, dash: pc.dash.iter().map(|v| *v as f32).collect(), ..Default::default() }).unwrap_or_default();
            d.styles.push(st);
        }
    }
    for (up, b) in &cad.blocks {
        let name = cad.block_names.get(up).cloned().unwrap_or_else(|| up.clone());
        d.blocks.insert(name, b.ents.iter().filter_map(ent_of).collect());
    }
    d.cad = Some(std::sync::Arc::new(cad));
    Ok(d)
}

/// A 2D transform: x' = a·x + b·y + e, y' = c·x + d·y + f.
#[derive(Clone, Copy, Debug)]
pub struct Tf {
    pub m: [f64; 6],
}

impl Tf {
    pub const ID: Tf = Tf { m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    fn ap(&self, p: [f64; 2]) -> [f64; 2] {
        let [a, b, c, d, e, f] = self.m;
        [a * p[0] + b * p[1] + e, c * p[0] + d * p[1] + f]
    }
    fn then(&self, o: &Tf) -> Tf {
        // o ∘ self
        let [a, b, c, d, e, f] = self.m;
        let [a2, b2, c2, d2, e2, f2] = o.m;
        Tf { m: [a2 * a + b2 * c, a2 * b + b2 * d, c2 * a + d2 * c, c2 * b + d2 * d, a2 * e + b2 * f + e2, c2 * e + d2 * f + f2] }
    }
    fn scale(&self) -> f64 {
        let [a, b, c, d, ..] = self.m;
        ((a * d - b * c).abs()).sqrt()
    }
    fn uniform(&self) -> bool {
        let [a, b, c, d, ..] = self.m;
        ((a * a + c * c) - (b * b + d * d)).abs() < 1e-9 * (a * a + c * c).max(1e-12) && (a * b + c * d).abs() < 1e-9 * (a * a + c * c).max(1e-12)
    }
    /// An INSERT's placement: scale, then rotate, then move.
    pub fn insert(p: [f64; 2], sx: f64, sy: f64, rot: f64) -> Tf {
        let (s, c) = rot.to_radians().sin_cos();
        Tf { m: [c * sx, -s * sy, s * sx, c * sy, p[0], p[1]] }
    }
}

/// Entities to primitives in millimetres with y down (y' = −y; the caller moves them on the sheet),
/// following inserts into their blocks (eight levels deep at most).
pub fn flatten(d: &Dxf, ents: &[Ent], tf: Tf, out: &mut Vec<Prim>, depth: usize) {
    if depth > 8 || out.len() > MAX_ENTS {
        return;
    }
    let to = |p: [f64; 2]| { let q = tf.ap(p); [q[0] * d.mm, -q[1] * d.mm] };
    let w = crate::symbols::STROKE;
    for e in ents {
        match e {
            Ent::Poly { pts, closed, fill } => out.push(Prim::Poly { pts: pts.iter().map(|p| to(*p)).collect(), closed: *closed, fill: *fill, dash: false, w }),
            Ent::Circle { c, r } => {
                if tf.uniform() {
                    out.push(Prim::Circle { c: to(*c), r: r * tf.scale() * d.mm, fill: false, w });
                } else {
                    out.push(Prim::Poly { pts: arc_pts(*c, *r, 0.0, 360.0).into_iter().map(to).collect(), closed: true, fill: false, dash: false, w });
                }
            }
            Ent::Text { p, h, s, anchor, .. } => out.push(Prim::Text { p: to(*p), h: (h * tf.scale() * d.mm).clamp(0.5, 50.0), s: s.clone(), anchor: *anchor, bold: false }),
            Ent::Insert { name, p, sx, sy, rot, attribs } => {
                if let Some(b) = d.blocks.get(name) {
                    let t = Tf::insert(*p, *sx, *sy, *rot).then(&tf);
                    flatten(d, b, t, out, depth + 1);
                }
                for a in attribs.iter().filter(|a| a.visible && !a.value.is_empty()) {
                    out.push(Prim::Text { p: to(a.p), h: (a.h * tf.scale() * d.mm).clamp(0.5, 50.0), s: a.value.clone(), anchor: 1, bold: false });
                }
            }
        }
    }
}

/// The bounding box of primitives: (x0, y0, x1, y1).
pub fn bbox(ps: &[Prim]) -> Option<[f64; 4]> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut add = |p: [f64; 2]| {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    };
    for p in ps {
        match p {
            Prim::Poly { pts, .. } => pts.iter().for_each(|q| add(*q)),
            Prim::Circle { c, r, .. } | Prim::Arc { c, r, .. } => {
                add([c[0] - r, c[1] - r]);
                add([c[0] + r, c[1] + r]);
            }
            Prim::Text { p, h, s, .. } => {
                add(*p);
                add([p[0] + h * 0.6 * s.chars().count() as f64, p[1] + h / 2.0]);
            }
        }
    }
    (b[0].is_finite() && b[2] >= b[0]).then_some(b)
}

/// Moves and scales primitives: p' = (p + by) · k.
pub fn transform(ps: &mut [Prim], by: [f64; 2], k: f64) {
    let t = |p: &mut [f64; 2]| {
        p[0] = (p[0] + by[0]) * k;
        p[1] = (p[1] + by[1]) * k;
    };
    for p in ps {
        match p {
            Prim::Poly { pts, .. } => pts.iter_mut().for_each(t),
            Prim::Circle { c, r, .. } | Prim::Arc { c, r, .. } => {
                t(c);
                *r *= k;
            }
            Prim::Text { p, h, .. } => {
                t(p);
                *h *= k;
            }
        }
    }
}

/// An old drawing read for a sheet's background: its shapes moved to start at (0, 0), then
/// scaled to fit the sheet's drawing area (never enlarged) and centred in it.
/// How a PDF is kept as text (in an edit, or between reading and converting).
pub const PDF_DATA: &str = "data:application/pdf;base64,";

/// Is this a DWG file (its version magic: "AC1015" for 2000, "AC1032" for 2018, "AC1.50" and the
/// like for the oldest)? A DXF never starts that way.
pub fn is_dwg(b: &[u8]) -> bool {
    b.len() >= 6 && b.starts_with(b"AC1") && b[3..6].iter().all(|c| c.is_ascii_digit() || *c == b'.')
}

/// A DWG from before release 12 (R12 and later are read).
fn too_old(b: &[u8]) -> bool {
    b.starts_with(b"AC1.") || [&b"AC1001"[..], b"AC1002", b"AC1003", b"AC1004", b"AC1006"].iter().any(|v| b.starts_with(v))
}

/// How a DWG is decoded away from the caller (0.11.21): the app sets one that runs the decoder in a
/// separate process of its own (a file that makes the decoder run out of memory or crash ends that
/// process, not the app). Unset (the tests, the command line), it is decoded here.
pub type DwgWorker = fn(&[u8]) -> Result<String, String>;
static DWG_WORKER: std::sync::OnceLock<DwgWorker> = std::sync::OnceLock::new();

/// Sets the DWG worker (once, at start).
pub fn set_dwg_worker(f: DwgWorker) {
    let _ = DWG_WORKER.set(f);
}

/// A DWG at most this large is decoded (its DXF is several times larger).
pub const MAX_DWG: usize = 64 << 20;

/// A DWG drawing as DXF text, through the acadrust library: in the app's worker process when it
/// has one. Versions before R13 are refused, and a file the library cannot read (or that makes it
/// fail) is an error, never a crash.
pub fn dwg_to_dxf(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_DWG {
        return Err("That drawing is too large to read.".into());
    }
    if let Some(w) = DWG_WORKER.get() {
        if !too_old(bytes) {
            return w(bytes);
        }
    }
    dwg_to_dxf_here(bytes)
}

/// `dwg_to_dxf`, in this process (what the worker process runs).
pub fn dwg_to_dxf_here(bytes: &[u8]) -> Result<String, String> {
    if too_old(bytes) {
        return Err("That DWG is from before release 12, which Datum Schema cannot read: save it as DXF from the CAD program and use the DXF.".into());
    }
    if bytes.len() as u64 > crate::doc::MAX_FILE {
        return Err("That drawing is too large to read.".into());
    }
    let owned = bytes.to_vec();
    let run = std::panic::catch_unwind(move || -> Result<Vec<u8>, String> {
        let doc = acadrust::DwgReader::from_stream(std::io::Cursor::new(owned)).read().map_err(|e| e.to_string())?;
        acadrust::DxfWriter::new(&doc).write_to_vec().map_err(|e| e.to_string())
    });
    match run {
        Ok(Ok(dxf)) => Ok(String::from_utf8_lossy(&dxf).into_owned()),
        Ok(Err(e)) => Err(format!("That DWG could not be read ({}): save it as DXF from the CAD program and use the DXF.", crate::clip(&e, 160))),
        Err(_) => Err("That DWG could not be read: save it as DXF from the CAD program and use the DXF.".into()),
    }
}

/// A drawing file as text: a DXF as it is, a DWG as the DXF it reads as, a PDF or a picture (PNG,
/// JPEG) as a data URL. A DWG that cannot be read gives the reason as an error.
pub fn source_checked(bytes: &[u8]) -> Result<String, String> {
    if is_dwg(bytes) {
        return dwg_to_dxf(bytes);
    }
    Ok(source(bytes))
}

/// A byte in the Windows Western code page (1252): ASCII and Latin-1, with its own 0x80–0x9F.
pub fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ'];
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

/// A binary DXF as the text of an ASCII one (its group codes and values, one a line); none when
/// the bytes are not one. Group codes are two bytes (release 13 on) or one (with 255 then two).
pub fn binary_dxf(b: &[u8]) -> Option<String> {
    const SIG: &[u8] = b"Binary DXF\r\n\x1a\0";
    let start = (0..30).find(|&i| b.get(i..i + SIG.len()) == Some(SIG))? + SIG.len();
    let mut i = start;
    let wide = b.get(i) == Some(&0) && b.get(i + 1) == Some(&0);
    let mut out = String::with_capacity(b.len() * 2);
    let text = |s: &[u8]| -> String { match std::str::from_utf8(s) { Ok(t) => t.to_string(), Err(_) => s.iter().map(|c| cp1252(*c)).collect() } };
    let mut n = 0usize;
    while i < b.len() {
        n += 1;
        if n > 20_000_000 {
            return None;
        }
        let code: u32 = if wide {
            let c = u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32;
            i += 2;
            c
        } else {
            let c = b[i] as u32;
            i += 1;
            if c == 255 {
                let c2 = u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32;
                i += 2;
                c2
            } else {
                c
            }
        };
        let take = |i: &mut usize, k: usize| -> Option<&[u8]> { let s = b.get(*i..*i + k)?; *i += k; Some(s) };
        let v: String = match code {
            10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => format!("{}", f64::from_le_bytes(take(&mut i, 8)?.try_into().ok()?)),
            60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => format!("{}", i16::from_le_bytes(take(&mut i, 2)?.try_into().ok()?)),
            90..=99 | 420..=429 | 440..=459 | 1071 => format!("{}", i32::from_le_bytes(take(&mut i, 4)?.try_into().ok()?)),
            160..=169 => format!("{}", i64::from_le_bytes(take(&mut i, 8)?.try_into().ok()?)),
            290..=299 => format!("{}", take(&mut i, 1)?[0]),
            310..=319 | 1004 => {
                let k = *take(&mut i, 1)?.first()? as usize;
                take(&mut i, k)?.iter().map(|x| format!("{x:02X}")).collect()
            }
            _ => {
                let end = b[i..].iter().position(|c| *c == 0)? + i;
                let s = text(&b[i..end]);
                i = end + 1;
                s.replace(['\r', '\n'], " ")
            }
        };
        out.push_str(&format!("{code}\n{v}\n"));
        if code == 0 && v == "EOF" {
            break;
        }
    }
    Some(out)
}

/// A drawing file as text: a DXF as it is, a PDF or a picture (PNG, JPEG) as a data URL (a DWG reads
/// as its DXF, or as nothing when it cannot be read: use `source_checked` for the reason).
pub fn source(bytes: &[u8]) -> String {
    use base64::Engine;
    if is_dwg(bytes) {
        return dwg_to_dxf(bytes).unwrap_or_default();
    }
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    if bytes.starts_with(b"%PDF") {
        format!("{PDF_DATA}{}", b64(bytes))
    } else if let Some((mime, _, _)) = picture_size(bytes) {
        format!("data:{mime};base64,{}", b64(bytes))
    } else if let Some(t) = binary_dxf(bytes) {
        t
    } else {
        match std::str::from_utf8(bytes) {
            Ok(t) => t.to_string(),
            // A DXF before 2007 is written in its Windows code page.
            Err(_) => bytes.iter().map(|b| cp1252(*b)).collect(),
        }
    }
}

/// A PNG's or JPEG's type and size in pixels.
pub fn picture_size(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let be32 = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let be16 = |i: usize| b.get(i..i + 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as u32);
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(("image/png", be32(16)?, be32(20)?)).filter(|x| x.1 > 0 && x.2 > 0);
    }
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let m = b[i + 1];
        if (0xC0..=0xCF).contains(&m) && ![0xC4, 0xC8, 0xCC].contains(&m) {
            return Some(("image/jpeg", be16(i + 7)?, be16(i + 5)?)).filter(|x| x.1 > 0 && x.2 > 0);
        }
        i += 2 + be16(i + 2)? as usize;
    }
    None
}

/// A PDF's bytes, from `source`'s text (none for anything else).
pub fn pdf_bytes(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    text.strip_prefix(PDF_DATA).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b.trim()).ok())
}

/// A drawing from `source`'s text: a DXF, or the first page of a PDF. Warnings say what was
/// skipped.
pub fn load(text: &str) -> Result<(Dxf, Vec<String>), String> {
    use base64::Engine;
    if let Some(b) = text.strip_prefix(PDF_DATA) {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b.trim()).map_err(|_| "That PDF could not be read.".to_string())?;
        return crate::pdfin::read(&bytes, 0);
    }
    if text.starts_with("data:image/") {
        return Err("That is a scanned drawing (a picture), so it has no lines to read: put it behind a sheet (Sheets › Old Drawing) and trace over it.".into());
    }
    Ok((read(text)?, vec![]))
}

/// An old drawing behind a sheet: a DXF, a PDF page, or a scanned picture (PNG, JPEG), as
/// `source` gives it.
pub fn underlay(text: &str, name: &str, s: &crate::model::Sheet) -> Result<(crate::model::Underlay, Vec<String>), String> {
    if let Some(url) = text.strip_prefix("data:image/").map(|_| text) {
        use base64::Engine;
        let b = url.split_once(',').map(|x| x.1).unwrap_or("");
        let bytes = base64::engine::general_purpose::STANDARD.decode(b).map_err(|_| "That picture could not be read.".to_string())?;
        let (_, pw, ph) = picture_size(&bytes).ok_or("That picture could not be read.")?;
        let draw = format!("{}{url}", crate::model::IMAGE);
        if draw.len() > crate::model::MAX_UNDERLAY {
            return Err("That picture is too large to show behind a sheet; save it smaller (under 12 MB).".into());
        }
        // Fitted to the drawing area, larger or smaller.
        let (w, h) = (pw as f64 * 25.4 / 96.0, ph as f64 * 25.4 / 96.0);
        let (x0, y0, x1, y1) = crate::frame::inner(s);
        let k = ((x1 - x0) / w).min((y1 - y0) / h);
        let rev = crate::model::Underlay::fingerprint(&draw);
        let u = crate::model::Underlay { name: crate::clip(name, 120), draw: std::sync::Arc::new(draw), w, h, x: (x0 + x1 - w * k) / 2.0, y: (y0 + y1 - h * k) / 2.0, k, show: true, print: false, rev, ..Default::default() };
        return Ok((u, vec![]));
    }
    if let Some(bytes) = pdf_bytes(text) {
        let (d, mut warnings) = crate::pdfin::read(&bytes, 0)?;
        let (pw, ph) = crate::pdfin::page_size(&bytes, 0)?;
        let mut url = String::new();
        for scale in [crate::pdfin::PICTURE_SCALE, 1.5, 1.0] {
            url = crate::pdfin::picture_url(&bytes, 0, scale)?;
            if url.len() + 8 < crate::model::MAX_UNDERLAY / 2 {
                break;
            }
        }
        let draw = format!("{}{url}\n{}", crate::model::IMAGE, crate::pdfin::words(&d, ph));
        let (w, h) = (pw * 25.4 / 72.0, ph * 25.4 / 72.0);
        let (x0, y0, x1, y1) = crate::frame::inner(s);
        let k = ((x1 - x0) / w).min((y1 - y0) / h).min(1.0);
        if k < 1.0 {
            warnings.push(format!("The drawing is larger than the sheet; it is shown at {}%.", crate::fmt_num((k * 1000.0).round() / 10.0)));
        }
        let n = crate::pdfin::page_count(&bytes)?;
        if n > 1 {
            warnings.push(format!("The PDF has {n} pages; page 1 is behind this sheet. Sheets › Convert Old P&ID brings in every page, each on a sheet of its own."));
        }
        let rev = crate::model::Underlay::fingerprint(&draw);
        let u = crate::model::Underlay { name: crate::clip(name, 120), draw: std::sync::Arc::new(draw), w, h, x: (x0 + x1 - w * k) / 2.0, y: (y0 + y1 - h * k) / 2.0, k, show: true, print: false, rev, ..Default::default() };
        return Ok((u, warnings));
    }
    let (d, mut warnings) = load(text)?;
    let (u, w) = underlay_from(&d, name, s)?;
    warnings.extend(w);
    Ok((u, warnings))
}

/// A drawing already read, behind a sheet.
pub fn underlay_from(d: &Dxf, name: &str, s: &crate::model::Sheet) -> Result<(crate::model::Underlay, Vec<String>), String> {
    let mut ps = vec![];
    flatten(d, &d.ents, Tf::ID, &mut ps, 0);
    let b = bbox(&ps).ok_or("That drawing has nothing Datum Schema can show (lines, circles, arcs or text).")?;
    transform(&mut ps, [-b[0], -b[1]], 1.0);
    let draw = crate::symlib::to_draw(&ps);
    if draw.len() > crate::model::MAX_UNDERLAY {
        return Err("That drawing is too large to show behind a sheet.".into());
    }
    let (w, h) = ((b[2] - b[0]).max(1e-3), (b[3] - b[1]).max(1e-3));
    let (x0, y0, x1, y1) = crate::frame::inner(s);
    let k = ((x1 - x0) / w).min((y1 - y0) / h).min(1.0);
    let mut warnings = vec![];
    if !d.skipped.is_empty() {
        warnings.push(format!("Not shown: {}.", d.skipped.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(", ")));
    }
    if k < 1.0 {
        warnings.push(format!("The drawing is larger than the sheet; it is shown at {}%.", crate::fmt_num((k * 1000.0).round() / 10.0)));
    }
    let rev = crate::model::Underlay::fingerprint(&draw);
    let u = crate::model::Underlay { name: crate::clip(name, 120), draw: std::sync::Arc::new(draw), w, h, x: (x0 + x1 - w * k) / 2.0, y: (y0 + y1 - h * k) / 2.0, k, show: true, print: false, rev, ..Default::default() };
    Ok((u, warnings))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small DXF by hand: inches, a block with a bulged polyline (a half circle), MTEXT, a nested
    /// insert, a solid hatch, and an entity we skip.
    pub(crate) const SAMPLE: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nDOT\n10\n0\n20\n0\n0\nCIRCLE\n10\n0\n20\n0\n40\n0.05\n0\nENDBLK\n0\nBLOCK\n2\nVLV-GATE\n10\n0\n20\n0\n0\nLWPOLYLINE\n90\n4\n70\n1\n10\n-0.2\n20\n-0.1\n10\n0.2\n20\n0.1\n10\n0.2\n20\n-0.1\n10\n-0.2\n20\n0.1\n0\nLWPOLYLINE\n90\n2\n70\n0\n10\n-0.1\n20\n0.2\n42\n1\n10\n0.1\n20\n0.2\n0\nINSERT\n2\nDOT\n10\n0\n20\n0\n0\nHATCH\n70\n1\n10\n0\n20\n0\n10\n0\n20\n0\n10\n0.1\n20\n0\n10\n0\n20\n0.1\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nVLV-GATE\n10\n1\n20\n5\n0\nMTEXT\n10\n1.5\n20\n5.05\n40\n0.1\n1\n{\\fArial|b1;GATE VALVE}\\PFLANGED\n0\nDIMENSION\n0\nENDSEC\n0\nEOF\n";

    #[test]
    fn a_dwg_reads_as_its_dxf() {
        // A DWG made with the same library: a line, a circle and a tag.
        let mut doc = acadrust::CadDocument::new();
        doc.add_entity(acadrust::EntityType::Line(acadrust::Line::from_coords(0.0, 0.0, 0.0, 100.0, 0.0, 0.0))).unwrap();
        doc.add_entity(acadrust::EntityType::Circle(acadrust::Circle::from_coords(50.0, 20.0, 0.0, 5.5))).unwrap();
        doc.add_entity(acadrust::EntityType::Text(acadrust::Text::with_value("P-101A", acadrust::Vector3::new(40.0, 30.0, 0.0)))).unwrap();
        let dwg = acadrust::DwgWriter::write_to_vec(&doc).unwrap();
        assert!(is_dwg(&dwg));
        let text = source_checked(&dwg).unwrap();
        let d = read(&text).unwrap();
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Text { s, .. } if s == "P-101A")));
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Circle { r, .. } if (r - 5.5).abs() < 1e-9)));
        assert!(d.ents.iter().any(|e| matches!(e, Ent::Poly { pts, .. } if pts.len() == 2 && (pts[1][0] - 100.0).abs() < 1e-9)));
        // Damaged or old DWGs are errors, not crashes.
        assert!(source_checked(&dwg[..dwg.len() / 3]).is_err());
        assert!(source_checked(b"AC1009 an old one").is_err());
        let mut bad = dwg.clone();
        for k in (200..bad.len()).step_by(97) {
            bad[k] ^= 0x5a;
        }
        let _ = source_checked(&bad);
    }

    #[test]
    fn a_hand_written_dxf_reads() {
        let d = read(SAMPLE).unwrap();
        assert_eq!(d.mm, 25.4);
        assert_eq!(d.blocks.len(), 2);
        assert_eq!(d.skipped.get("DIMENSION"), Some(&1));
        let mut out = vec![];
        flatten(&d, &d.ents, Tf::ID, &mut out, 0);
        // The bowtie, the half circle, the nested dot, the filled hatch, and the text.
        assert!(out.iter().any(|p| matches!(p, Prim::Circle { r, .. } if (r - 0.05 * 25.4).abs() < 1e-9)));
        assert!(out.iter().any(|p| matches!(p, Prim::Poly { fill: true, .. })));
        let half = out.iter().find_map(|p| match p { Prim::Poly { pts, closed: false, .. } if pts.len() > 3 => Some(pts.clone()), _ => None }).unwrap();
        // A half circle of radius 0.1 in, round (1, 5.2) in: every point 2.54 mm from the centre.
        for q in &half {
            assert!(((q[0] - 25.4).hypot(q[1] + 5.2 * 25.4) - 2.54).abs() < 1e-6, "{q:?}");
        }
        assert!(out.iter().any(|p| matches!(p, Prim::Text { s, .. } if s == "GATE VALVE FLANGED")));
    }

    #[test]
    fn our_own_dxf_reads_back() {
        let p = crate::examples::get("pump").unwrap();
        let d = read(&crate::dxf::write(&p, &p.sheets[0])).unwrap();
        assert!(d.blocks.contains_key("SYM_PUMP_CENT"));
        let mut out = vec![];
        flatten(&d, &d.ents, Tf::ID, &mut out, 0);
        assert!(out.len() > 200);
        assert!(out.iter().any(|p| matches!(p, Prim::Text { s, .. } if s == "P-101A")));
    }

    #[test]
    fn an_old_drawing_goes_behind_a_sheet() {
        // An A1 drawing behind an A3 sheet: scaled to fit the drawing area, centred.
        let mut p = crate::examples::get("pump").unwrap();
        p.sheets[0].size = "A1".into();
        let text = crate::dxf::write(&p, &p.sheets[0]);
        let mut d = crate::doc::Doc::new(crate::examples::get("compressor").unwrap());
        let mut sh = d.p.sheets[0].clone();
        let (u, w) = underlay(&text, "old.dxf", &sh).unwrap();
        assert!(u.k < 0.6 && u.k > 0.4, "{}", u.k);
        assert!(w.iter().any(|x| x.contains("larger than the sheet")));
        let (x0, y0, x1, y1) = crate::frame::inner(&sh);
        let b = bbox(&u.prims()).unwrap();
        assert!(b[0] >= x0 - 0.01 && b[1] >= y0 - 0.01 && b[2] <= x1 + 0.01 && b[3] <= y1 + 0.01, "{b:?}");
        assert!(u.prims().iter().any(|p| matches!(p, Prim::Text { s, .. } if s == "P-101A")));
        // Set on the sheet; the window's copy (without the drawing) keeps it; undo shares it.
        let draw = u.draw.clone();
        sh.underlay = Some(u);
        d.apply(crate::doc::Op::SetSheet { sheet: sh.clone() }).unwrap();
        let mut from_window: crate::model::Sheet = serde_json::from_str(&serde_json::to_string(&d.p.sheets[0]).unwrap()).unwrap();
        assert!(from_window.underlay.as_ref().unwrap().draw.is_empty());
        from_window.underlay.as_mut().unwrap().print = true;
        d.apply(crate::doc::Op::SetSheet { sheet: from_window.clone() }).unwrap();
        assert_eq!(d.p.sheets[0].underlay.as_ref().unwrap().draw, draw);
        // A forged fingerprint takes nothing.
        from_window.underlay.as_mut().unwrap().rev = "x".into();
        d.apply(crate::doc::Op::SetSheet { sheet: from_window }).unwrap();
        assert!(d.p.sheets[0].underlay.is_none());
        d.undo();
        assert_eq!(d.p.sheets[0].underlay.as_ref().unwrap().draw, draw);
        // Printed: on its own layer in the sheet's DXF.
        assert!(crate::dxf::write(&d.p, &d.p.sheets[0]).contains("  8\r\nBACKGROUND\r\n"));
        // Saved and opened again.
        let path = std::env::temp_dir().join(format!("dschema-under-{}.dschema", std::process::id()));
        crate::file::write(&path, &d.p, &[]).unwrap();
        let (q, _, warn) = crate::file::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(warn.is_empty(), "{warn:?}");
        assert_eq!(q.sheets[0].underlay, d.p.sheets[0].underlay);
        // A small drawing is not enlarged.
        let (u, _) = underlay(SAMPLE, "s.dxf", &sh).unwrap();
        assert_eq!(u.k, 1.0);
        assert!(underlay("0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n", "e", &sh).is_err());
    }

    #[test]
    fn anything_else_is_refused_politely() {
        assert!(read("hello").is_err());
        let mut r = 5u64;
        for n in [10usize, 2000, 50_000] {
            let s: String = (0..n).map(|_| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; ["0\n", "SECTION\n", "10\n", "1.5\n", "LWPOLYLINE\n", "42\n", "INSERT\n", "2\n", "X\n", "ENDSEC\n", "BLOCK\n", "SEQEND\n", "66\n", "1\n"][(r % 14) as usize] }).collect();
            let _ = read(&s).map(|d| { let mut o = vec![]; flatten(&d, &d.ents, Tf::ID, &mut o, 0); });
        }
        // A block that inserts itself stops at eight levels.
        let looped = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n0\nINSERT\n2\nA\n10\n1\n20\n0\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n0\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nA\n0\nENDSEC\n0\nEOF\n";
        let d = read(looped).unwrap();
        let mut o = vec![];
        flatten(&d, &d.ents, Tf::ID, &mut o, 0);
        assert!(o.len() <= 10);
    }
}
