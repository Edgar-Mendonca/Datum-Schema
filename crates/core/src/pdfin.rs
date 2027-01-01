//! A PDF read as drawings (0.11.10, on hayro): every page's vector paths and text, the way the DXF
//! reader gives them (`dxfin::Dxf`, in points with y up), so an old P&ID printed or exported to PDF
//! becomes live sheets; each page drawn as a picture too (logos, stamps and scans included), to put
//! behind its sheet so nothing of the original is lost; and what its title block says (drawing
//! number, revision, title). Every font hayro reads is read (embedded or not, Unicode through the
//! font's ToUnicode map), forms and annotations included.
//! Each path's layer says how it was drawn: "PDF SIG" dashed, "PDF MINOR" thin, "PDF FILL" filled,
//! "PDF" otherwise; text is on "PDF TEXT".

use crate::drawing::Style;
use crate::dxfin::{Dxf, Ent};

/// Millimetres in a point.
const MM: f64 = 25.4 / 72.0;

/// A glyph number's letter from its font's own tables, when the PDF does not name it (0.11.15):
/// CAD programs often embed a TrueType font with no character map in the PDF, the glyphs chosen by
/// number. The font's own `cmap` read backwards gives each number's letter; else its glyph names;
/// else the standard TrueType order (glyph 3 is a space, glyph n is the letter n + 29).
fn font_letters(data: &[u8]) -> HashMap<u32, char> {
    use skrifa::MetadataProvider;
    let mut m: HashMap<u32, char> = HashMap::new();
    let Ok(f) = skrifa::FontRef::new(data) else { return m };
    for (cp, gid) in f.charmap().mappings() {
        // A symbol font maps its letters at U+F020 and up.
        let cp = if (0xF020..=0xF0FF).contains(&cp) { cp - 0xF000 } else { cp };
        if let Some(c) = char::from_u32(cp).filter(|c| !c.is_control()) {
            m.entry(gid.to_u32()).and_modify(|x| if (c as u32) < (*x as u32) { *x = c }).or_insert(c);
        }
    }
    let names = f.glyph_names();
    for g in 0..names.num_glyphs().min(5000) {
        if m.contains_key(&g) {
            continue;
        }
        if let Some(c) = names.get(skrifa::GlyphId::new(g)).and_then(|n| name_letter(n.as_str())) {
            m.insert(g, c);
        }
    }
    m
}

/// A glyph name's letter: one character, a uniXXXX name, or a common name.
fn name_letter(n: &str) -> Option<char> {
    let mut cs = n.chars();
    if let (Some(c), None) = (cs.next(), cs.next()) {
        return c.is_ascii_graphic().then_some(c);
    }
    if let Some(h) = n.strip_prefix("uni").or_else(|| n.strip_prefix('u')).filter(|h| (4..=6).contains(&h.len())) {
        return u32::from_str_radix(h, 16).ok().and_then(char::from_u32);
    }
    let named = [("space", ' '), ("exclam", '!'), ("quotedbl", '"'), ("numbersign", '#'), ("dollar", '$'), ("percent", '%'), ("ampersand", '&'), ("quotesingle", '\''), ("quoteright", '\''), ("parenleft", '('), ("parenright", ')'), ("asterisk", '*'), ("plus", '+'), ("comma", ','), ("hyphen", '-'), ("minus", '-'), ("period", '.'), ("slash", '/'), ("zero", '0'), ("one", '1'), ("two", '2'), ("three", '3'), ("four", '4'), ("five", '5'), ("six", '6'), ("seven", '7'), ("eight", '8'), ("nine", '9'), ("colon", ':'), ("semicolon", ';'), ("less", '<'), ("equal", '='), ("greater", '>'), ("question", '?'), ("at", '@'), ("bracketleft", '['), ("backslash", '\\'), ("bracketright", ']'), ("underscore", '_'), ("braceleft", '{'), ("bar", '|'), ("braceright", '}'), ("degree", '°'), ("plusminus", '±'), ("multiply", '×'), ("mu", 'µ'), ("twosuperior", '²'), ("threesuperior", '³'), ("diameter", 'Ø'), ("Oslash", 'Ø')];
    named.iter().find(|x| x.0 == n).map(|x| x.1)
}

/// The standard TrueType glyph order's letters (the first 98 glyphs of a font that keeps it).
fn standard_order(g: u32) -> Option<char> {
    match g {
        3 => Some(' '),
        4..=97 => char::from_u32(g + 29),
        _ => None,
    }
}

/// A paint as 0xRRGGBB (a pattern as black).
fn rgb(p: &Paint<'_>) -> u32 {
    match p {
        Paint::Color(c) => { let [r, g, b, _] = c.to_rgba().to_rgba8(); (r as u32) << 16 | (g as u32) << 8 | b as u32 }
        _ => 0,
    }
}
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, Paint, InterpreterSettings, SoftMask};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, BezPath, PathEl, Point, Rect};
use std::collections::HashMap;

const MAX_BYTES: usize = 256 << 20;
const MAX_ENTS: usize = 400_000;
/// Pages read from one file at most.
pub const MAX_PAGES: usize = 200;
/// The picture behind a sheet: 2.5 pixels a point (180 dpi), sharp enough to read small print.
pub const PICTURE_SCALE: f32 = 2.5;

/// A hostile file must never bring the app down: the reader's own failures become an error.
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("That PDF could not be read (it may be damaged).".into()))
}

fn open(bytes: &[u8]) -> Result<Pdf, String> {
    if bytes.len() > MAX_BYTES {
        return Err("That PDF is too large to read (over 256 MB).".into());
    }
    if !bytes.windows(5).take(1024).any(|w| w == b"%PDF-") {
        return Err("That is not a PDF.".into());
    }
    let pdf = Pdf::new(bytes.to_vec()).map_err(|_| "That PDF could not be read (it may be damaged or protected by a password).".to_string())?;
    if pdf.pages().is_empty() {
        return Err("That PDF has no pages Datum Schema can read.".into());
    }
    Ok(pdf)
}

/// How many pages a PDF has.
pub fn page_count(bytes: &[u8]) -> Result<usize, String> {
    guarded(|| Ok(open(bytes)?.pages().len()))
}

/// What a page draws, collected for the converter.
struct Grab {
    ents: Vec<Ent>,
    layers: Vec<String>,
    /// How each entity is drawn (0.11.14, for the drawing layer).
    styles: Vec<Style>,
    /// Where each picture is: (x0, y0, x1, y1) in points, y up.
    pictures: Vec<[f64; 4]>,
    /// The page's height in points (the interpreter's y runs down; the drawing's runs up).
    h: f64,
    images: usize,
    full: bool,
    /// The last run of text, kept until the next shows whether it carries on from it.
    pend: Option<Run>,
    /// Fonts' letters by glyph number, read once a font (0.11.15).
    fonts: HashMap<u128, HashMap<u32, char>>,
}

/// A run of glyphs on one baseline: where it starts and ends (the interpreter's points, y down),
/// its size, its turn (degrees) and its letters.
struct Run {
    at: Point,
    end: Point,
    h: f64,
    rot: f64,
    s: String,
    /// Its colour (0xRRGGBB).
    color: u32,
}

impl Grab {
    fn up(&self, p: Point) -> [f64; 2] {
        [p.x, self.h - p.y]
    }
    fn push(&mut self, e: Ent, layer: &str, style: Style) {
        if self.ents.len() >= MAX_ENTS {
            self.full = true;
            return;
        }
        self.ents.push(e);
        self.layers.push(layer.into());
        self.styles.push(style);
    }
    /// A run of glyphs. A PDF often shows one word or label in pieces (a few letters, then the rest
    /// placed after them); a run that carries on from the last on its baseline joins it: touching,
    /// as one word; a space apart, with a space (0.11.10).
    fn run(&mut self, r: Run) {
        if let Some(p) = self.pend.as_mut() {
            let hh = p.h.max(1.0);
            let u = Point::new(p.rot.to_radians().cos(), -p.rot.to_radians().sin());
            let d = r.at - p.end;
            let along = d.x * u.x + d.y * u.y;
            let across = (r.at - p.at).x * -u.y + (r.at - p.at).y * u.x;
            if (r.rot - p.rot).abs() < 2.0 && r.color == p.color && (r.h - p.h).abs() < 0.2 * hh && across.abs() < 0.25 * hh && along > -0.5 * hh && along < 0.6 * hh {
                if along > 0.15 * hh && !p.s.ends_with(' ') && !r.s.starts_with(' ') {
                    p.s.push(' ');
                }
                p.s.push_str(&r.s);
                p.end = r.end;
                return;
            }
        }
        self.flush();
        self.pend = Some(r);
    }
    fn flush(&mut self) {
        if let Some(r) = self.pend.take() {
            let w = (r.end - r.at).hypot();
            self.text(r.at, r.h, r.rot, &r.s, Style { fill: Some(r.color), tw: (w * MM) as f32, ..Style::default() });
        }
    }
    fn text(&mut self, at: Point, h: f64, rot: f64, s: &str, style: Style) {
        let s = s.trim();
        if !s.is_empty() {
            let p = self.up(at);
            self.push(Ent::Text { p, h: if h > 0.0 { h } else { 7.0 }, s: crate::clip(s, 200), rot, anchor: 0 }, "PDF TEXT", style);
        }
    }
}

/// A path as polylines (curves as six points each), each with whether it was closed.
fn polylines(path: &BezPath, t: Affine) -> Vec<(Vec<Point>, bool)> {
    let mut out: Vec<(Vec<Point>, bool)> = vec![];
    let mut last = Point::ZERO;
    let mut start = Point::ZERO;
    let cubic = |p0: Point, p1: Point, p2: Point, p3: Point, v: &mut Vec<Point>| {
        for k in 1..=6 {
            let s = k as f64 / 6.0;
            let u = 1.0 - s;
            v.push(Point::new(
                u * u * u * p0.x + 3.0 * u * u * s * p1.x + 3.0 * u * s * s * p2.x + s * s * s * p3.x,
                u * u * u * p0.y + 3.0 * u * u * s * p1.y + 3.0 * u * s * s * p2.y + s * s * s * p3.y,
            ));
        }
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                let q = t * p;
                out.push((vec![q], false));
                last = q;
                start = q;
            }
            PathEl::LineTo(p) => {
                let q = t * p;
                if out.is_empty() {
                    out.push((vec![last], false));
                }
                out.last_mut().unwrap().0.push(q);
                last = q;
            }
            PathEl::QuadTo(c, p) => {
                let (c, q) = (t * c, t * p);
                if out.is_empty() {
                    out.push((vec![last], false));
                }
                let (c1, c2) = (last + (c - last) * (2.0 / 3.0), q + (c - q) * (2.0 / 3.0));
                cubic(last, c1, c2, q, &mut out.last_mut().unwrap().0);
                last = q;
            }
            PathEl::CurveTo(c1, c2, p) => {
                let q = t * p;
                if out.is_empty() {
                    out.push((vec![last], false));
                }
                cubic(last, t * c1, t * c2, q, &mut out.last_mut().unwrap().0);
                last = q;
            }
            PathEl::ClosePath => {
                if let Some(p) = out.last_mut() {
                    p.1 = true;
                }
                last = start;
            }
        }
    }
    out.retain(|p| p.0.len() >= 2);
    out
}

impl<'a> Device<'a> for Grab {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        let t = props.transform;
        let (stroke, fill_only) = match mode {
            DrawMode::Fill(_) => (None, true),
            DrawMode::Stroke(s) => (Some(s), false),
            DrawMode::FillAndStroke(_, s) => (Some(s), false),
            DrawMode::Invisible => return,
        };
        // How it looks (0.11.14): its colour, width and dashes in millimetres, its fill.
        let scale = t.determinant().abs().sqrt() * MM;
        let colour = rgb(&props.paint);
        let style = match stroke {
            None => Style { fill: Some(colour), ..Style::default() },
            Some(s) => Style { stroke: colour, w: (s.line_width as f64 * scale) as f32, dash: s.dash_array.iter().map(|d| (*d as f64 * scale) as f32).collect(), fill: matches!(mode, DrawMode::FillAndStroke(..)).then_some(colour), ..Style::default() },
        };
        let layer = match stroke {
            None => "PDF FILL",
            Some(s) => {
                let wmm = s.line_width as f64 * t.determinant().abs().sqrt() * 25.4 / 72.0;
                if s.dash_array.iter().any(|d| *d > 0.0) {
                    "PDF SIG"
                } else if wmm <= 0.3 {
                    "PDF MINOR"
                } else {
                    "PDF"
                }
            }
        };
        let closing = !matches!(mode, DrawMode::Stroke(_));
        for (pts, closed) in polylines(path, t) {
            let pts: Vec<[f64; 2]> = pts.into_iter().map(|p| self.up(p)).collect();
            self.push(Ent::Poly { pts, closed: closed || closing, fill: fill_only }, layer, style.clone());
        }
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        // One text per run of glyphs, cut where a gap is wider than a few characters; where each
        // piece ends: its last glyph and one more glyph's step (its glyphs' mean step, else about
        // half its size).
        let mut s = String::new();
        let mut first: Option<(Point, f64, f64)> = None;
        let mut prev: Option<Point> = None;
        let mut count = 0usize;
        let colour = rgb(&props.paint);
        let piece = |at: Point, last: Point, n: usize, h: f64, rot: f64, s: &str| {
            let u = Point::new(rot.to_radians().cos(), -rot.to_radians().sin());
            let step = if n > 1 { (last - at).hypot() / (n - 1) as f64 } else { 0.55 * h };
            Run { at, end: Point::new(last.x + u.x * step, last.y + u.y * step), h, rot, s: s.to_string(), color: colour }
        };
        for g in run.glyphs() {
            let t = props.transform * g.transform();
            let o = t * Point::ZERO;
            // Glyph space is a thousandth of the text size.
            let h = t.determinant().abs().sqrt() * 1000.0;
            if let (Some(pv), Some((at, hh, rot))) = (prev, first) {
                if (o - pv).hypot() > 3.0 * hh.max(1.0) {
                    let r = piece(at, pv, count, if hh > 0.0 { hh } else { 7.0 }, rot, &s);
                    self.run(r);
                    s.clear();
                    first = None;
                    count = 0;
                }
            }
            if first.is_none() {
                let [a, b, ..] = t.as_coeffs();
                first = Some((o, h, (-b).atan2(a).to_degrees()));
            }
            count += 1;
            match g.as_unicode() {
                Some(BfString::Char(c)) if !c.is_control() => s.push(c),
                Some(BfString::String(x)) => s.extend(x.chars().filter(|c| !c.is_control())),
                // Not named by the PDF: from the font's own tables (0.11.15).
                _ => {
                    if let Glyph::Outline(og) = &**g {
                        let gid = og.glyph_id().to_u32();
                        let c = og.font_data().and_then(|fd| {
                            let key = fd.cache_key;
                            if !self.fonts.contains_key(&key) && self.fonts.len() < 200 {
                                let letters = font_letters(fd.data.as_ref().as_ref());
                                self.fonts.insert(key, letters);
                            }
                            self.fonts.get(&key).and_then(|m| m.get(&gid).copied())
                        }).or_else(|| standard_order(gid));
                        if let Some(c) = c {
                            s.push(c);
                        }
                    }
                }
            }
            prev = Some(o);
        }
        if let (Some((at, hh, rot)), Some(last)) = (first, prev) {
            let r = piece(at, last, count, if hh > 0.0 { hh } else { 7.0 }, rot, &s);
            self.run(r);
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.images += 1;
        // Where it lands: the unit square through its transform.
        let t = props.transform;
        let c: Vec<[f64; 2]> = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().map(|(x, y)| self.up(t * Point::new(*x, *y))).collect();
        let b = c.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
        if b.iter().all(|v| v.is_finite()) && b[2] > b[0] && b[3] > b[1] && self.pictures.len() < 500 {
            self.pictures.push(b);
        }
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

fn grab(pdf: &Pdf, page: usize) -> Result<(Grab, f64, f64), String> {
    let pages = pdf.pages();
    let pg = pages.get(page).ok_or_else(|| format!("That PDF has {} pages.", pages.len()))?;
    let (w, h) = pg.render_dimensions();
    let (w, h) = (w as f64, h as f64);
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(pg.initial_transform(true).to_kurbo(), Rect::new(0.0, 0.0, w, h), &cache, pg.xref(), InterpreterSettings::default());
    let mut g = Grab { ents: vec![], layers: vec![], styles: vec![], pictures: vec![], h, images: 0, full: false, pend: None, fonts: HashMap::new() };
    interpret_page(pg, &mut ctx, &mut g);
    g.flush();
    Ok((g, w, h))
}

/// One page of a PDF (from 0) as a drawing, in points (1/72 in) with y up, like a DXF's model
/// space. Warnings say what was left out.
pub fn read(bytes: &[u8], page: usize) -> Result<(Dxf, Vec<String>), String> {
    guarded(|| {
        let pdf = open(bytes)?;
        let (g, _, _) = grab(&pdf, page)?;
        let paths = g.ents.iter().filter(|e| matches!(e, Ent::Poly { .. })).count();
        if paths == 0 && g.images > 0 {
            return Err("That PDF page is a scanned image, not a drawing: put it behind a sheet (Sheets › Old Drawing) to trace over.".into());
        }
        if paths == 0 {
            return Err("That PDF page has no lines Datum Schema can read.".into());
        }
        let mut warnings = vec![];
        if g.full {
            warnings.push("The page is very large; only part of it was read.".into());
        }
        Ok((Dxf { mm: 25.4 / 72.0, blocks: HashMap::new(), ents: g.ents, layers: g.layers, styles: g.styles, pictures: g.pictures, ..Dxf::default() }, warnings))
    })
}

/// A page drawn as a PNG picture, `scale` pixels a point; with its size in pixels.
pub fn picture(bytes: &[u8], page: usize, scale: f32) -> Result<(Vec<u8>, u32, u32), String> {
    guarded(|| {
        let pdf = open(bytes)?;
        let pages = pdf.pages();
        let pg = pages.get(page).ok_or_else(|| format!("That PDF has {} pages.", pages.len()))?;
        let (w, h) = pg.render_dimensions();
        // At most about 64 million pixels (a large sheet at the usual scale is about 25 million).
        let scale = scale.min((64.0e6 / (w as f64 * h as f64).max(1.0)).sqrt() as f32).max(0.05);
        let ps = hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: hayro::vello_cpu::color::palette::css::WHITE };
        let px = hayro::render(pg, &hayro::RenderCache::new(), &InterpreterSettings::default(), &hayro::RenderSettings::default(), &ps);
        let (pw, ph) = (px.width() as u32, px.height() as u32);
        let png = encode_png(&px).ok_or("That PDF page could not be drawn.")?;
        Ok((png, pw, ph))
    })
}

/// A drawn page as a PNG: in grey when it has no colour (most of a drawing), else in colour, with
/// a quick compression (a large page took more than a second with the usual one; 0.11.10).
fn encode_png(px: &hayro::vello_cpu::Pixmap) -> Option<Vec<u8>> {
    // On white, every pixel is opaque, so its premultiplied colour is its colour.
    let rgba = px.data_as_u8_slice();
    let px4 = rgba.as_chunks::<4>().0;
    let grey = px4.iter().all(|c| c[0] == c[1] && c[1] == c[2]);
    let pixels: Vec<u8> = if grey { px4.iter().map(|c| c[0]).collect() } else { px4.iter().flat_map(|c| [c[0], c[1], c[2]]).collect() };
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, px.width() as u32, px.height() as u32);
    enc.set_color(if grey { png::ColorType::Grayscale } else { png::ColorType::Rgb });
    enc.set_depth(png::BitDepth::Eight);
    // Each row from the one above, then a light deflate: about as small as the usual compression
    // (2.8 MB for an A1 page against 2.7) in a quarter of the time.
    enc.set_deflate_compression(png::DeflateCompression::Level(3));
    enc.set_filter(png::Filter::Up);
    let mut w = enc.write_header().ok()?;
    w.write_image_data(&pixels).ok()?;
    w.finish().ok()?;
    Some(out)
}

/// Boxes of a page's picture (a PNG data URL of the whole page, `page` its size in points) cut out
/// as PNG data URLs of their own (0.11.14: logos and stamps for the drawing layer), the picture
/// read once. `boxes`: (x0, y0, x1, y1) in points, y up; a box that cannot be cut is `None`.
pub fn crop_pictures(url: &str, page: [f64; 2], boxes: &[[f64; 4]]) -> Vec<Option<String>> {
    use base64::Engine;
    let none = || vec![None; boxes.len()];
    if boxes.is_empty() || page[0] <= 0.0 || page[1] <= 0.0 {
        return none();
    }
    let Some(data) = url.strip_prefix("data:image/png;base64,").and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()) else { return none() };
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND);
    let Ok(mut r) = dec.read_info() else { return none() };
    let Some(size) = r.output_buffer_size() else { return none() };
    let mut buf = vec![0; size];
    let Ok(info) = r.next_frame(&mut buf) else { return none() };
    let ch = match info.color_type { png::ColorType::Grayscale => 1, png::ColorType::GrayscaleAlpha => 2, png::ColorType::Rgb => 3, png::ColorType::Rgba => 4, _ => return none() };
    if info.bit_depth != png::BitDepth::Eight {
        return none();
    }
    let (w, h) = (info.width as f64, info.height as f64);
    let (sx, sy) = (w / page[0], h / page[1]);
    let stride = info.line_size;
    boxes.iter().map(|b| {
        // y up in points; rows down in the picture.
        let x0 = (b[0] * sx).floor().clamp(0.0, w) as usize;
        let x1 = (b[2] * sx).ceil().clamp(0.0, w) as usize;
        let y0 = ((page[1] - b[3]) * sy).floor().clamp(0.0, h) as usize;
        let y1 = ((page[1] - b[1]) * sy).ceil().clamp(0.0, h) as usize;
        if x1 <= x0 + 1 || y1 <= y0 + 1 || (x1 - x0) * (y1 - y0) > 40_000_000 {
            return None;
        }
        let mut px = Vec::with_capacity((x1 - x0) * (y1 - y0) * ch);
        for row in y0..y1 {
            px.extend_from_slice(buf.get(row * stride + x0 * ch..row * stride + x1 * ch)?);
        }
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, (x1 - x0) as u32, (y1 - y0) as u32);
        enc.set_color(info.color_type);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_deflate_compression(png::DeflateCompression::Level(3));
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(&px).ok()?;
        wr.finish().ok()?;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
    }).collect()
}

/// A page as a data URL picture (for the page chooser, or behind a sheet).
pub fn picture_url(bytes: &[u8], page: usize, scale: f32) -> Result<String, String> {
    use base64::Engine;
    let (png, _, _) = picture(bytes, page, scale)?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

/// One page, as the page chooser shows it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct PageInfo {
    /// From 0.
    pub n: usize,
    pub w_mm: f64,
    pub h_mm: f64,
    /// What its title block says (empty when it was not found).
    pub number: String,
    pub title: String,
    pub rev: String,
    /// A small picture (PNG data URL), about 240 pixels wide.
    pub thumb: String,
    /// Paths and texts on it; zero paths with pictures is a scan.
    pub paths: usize,
    pub texts: usize,
    pub images: usize,
}

/// Every page (up to `MAX_PAGES`): its size, its title block, a small picture.
pub fn pages(bytes: &[u8], thumbs: bool) -> Result<Vec<PageInfo>, String> {
    guarded(|| {
        let pdf = open(bytes)?;
        let n = pdf.pages().len().min(MAX_PAGES);
        let mut v = vec![];
        for i in 0..n {
            let (g, w, h) = grab(&pdf, i)?;
            let paths = g.ents.iter().filter(|e| matches!(e, Ent::Poly { .. })).count();
            let texts = g.ents.len() - paths;
            let d = Dxf { mm: 25.4 / 72.0, blocks: HashMap::new(), ents: g.ents, layers: g.layers, styles: g.styles, pictures: g.pictures, ..Dxf::default() };
            let tb = title_block(&d, w, h);
            let thumb = if thumbs { picture_url(bytes, i, (240.0 / w.max(1.0)) as f32).unwrap_or_default() } else { String::new() };
            v.push(PageInfo { n: i, w_mm: w * 25.4 / 72.0, h_mm: h * 25.4 / 72.0, number: tb.number, title: tb.title, rev: tb.rev, thumb, paths, texts, images: g.images });
        }
        Ok(v)
    })
}

/// A page's size in points.
pub fn page_size(bytes: &[u8], page: usize) -> Result<(f64, f64), String> {
    guarded(|| {
        let pdf = open(bytes)?;
        let pages = pdf.pages();
        let pg = pages.get(page).ok_or_else(|| format!("That PDF has {} pages.", pages.len()))?;
        let (w, h) = pg.render_dimensions();
        Ok((w as f64, h as f64))
    })
}

/// A page's words in the symbol language, in millimetres from its top left (y down), kept with its
/// picture behind a sheet so they can still be read (Tags to Place). `h`: the page's height, points.
pub fn words(d: &Dxf, h: f64) -> String {
    let mm = 25.4 / 72.0;
    d.ents.iter().filter_map(|e| match e {
        Ent::Text { p, h: th, s, .. } => {
            let s: String = s.chars().map(|c| if c == ';' || c.is_control() { ',' } else { c }).collect();
            (!s.trim().is_empty()).then(|| format!("t {:.2} {:.2} {:.2} {}", p[0] * mm, (h - p[1]) * mm, th * mm, s.trim()))
        }
        _ => None,
    }).collect::<Vec<_>>().join("; ")
}

/// What a page's title block says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TitleBlock {
    pub number: String,
    pub title: String,
    pub rev: String,
}

fn number_like(s: &str) -> bool {
    let digits = s.chars().filter(|c| c.is_ascii_digit()).count();
    let seps = s.chars().filter(|c| matches!(c, '-' | '_' | '.' | '/')).count();
    digits >= 3 && seps >= 1 && (6..=60).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
}

/// How much a text looks like a drawing number rather than a tag: 2 for three parts or more
/// ("A-100-PID-001"), 0 for a tag's shape (letters, a dash, a number: "TP-0101", "PCV-1201").
fn drawing_number_like(s: &str) -> u8 {
    let parts = s.split(['-', '_', '.', '/']).filter(|p| !p.is_empty()).count();
    let tag = parts == 2 && s.split_once(['-', '_']).is_some_and(|(a, b)| (1..=5).contains(&a.len()) && a.chars().all(|c| c.is_ascii_alphabetic()) && b.chars().next().is_some_and(|c| c.is_ascii_digit()));
    if parts >= 3 { 2 } else if tag { 0 } else { 1 }
}

fn rev_like(s: &str) -> bool {
    (1..=3).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The drawing number, revision and title from the text in a page's title block (its lower right):
/// the value beside or under its label ("DRAWING NUMBER", "DWG NO", "REV", "DRAWING TITLE"…), else
/// the largest text there that looks like a drawing number. `w`, `h`: the page, in points.
pub fn title_block(d: &Dxf, w: f64, h: f64) -> TitleBlock {
    type T = ([f64; 2], f64, String);
    let texts: Vec<T> = d.ents.iter().filter_map(|e| match e { Ent::Text { p, h, s, .. } => Some((*p, *h, s.trim().to_string())), _ => None }).filter(|t| t.0[0] > 0.45 * w && t.0[1] < 0.55 * h && !t.2.is_empty()).collect();
    // Labels compared in capitals without spaces ("DRAW ING NO:" is a drawing number's label).
    let up = |s: &str| s.to_uppercase().replace(' ', "");
    let label = |s: &str, keys: &[&str]| { let u = up(s); keys.iter().any(|k| u.contains(&k.replace(' ', ""))) };
    // After a label's colon, on the same text ("REV: C2").
    // A field ends where a wide gap or the next label ("DWG NO: X-1   REV: A") starts.
    let after = |s: &str| {
        s.split_once(':').map(|x| {
            let v = x.1.trim();
            let v = v.split("  ").next().unwrap_or(v);
            let words: Vec<&str> = v.split(' ').collect();
            let end = words.iter().position(|w| w.ends_with(':')).unwrap_or(words.len());
            let end = if end > 0 && words.get(end).is_some() && words[end - 1].chars().all(|c| c.is_ascii_uppercase() || c == '.') && end >= 2 { end - 1 } else { end };
            let v = words[..end].join(" ");
            // Without a remark in brackets after it ("X-1 (PLACEHOLDER)").
            let v = match v.find(" (") { Some(i) if i > 0 => &v[..i], _ => v.as_str() };
            v.trim().to_string()
        }).filter(|x| !x.is_empty())
    };
    // How near t is to label l: beside it on its line, else under it.
    let near = |l: &T, t: &T| -> Option<f64> {
        let hh = l.1.max(1.0);
        let (dx, dy) = (t.0[0] - l.0[0], l.0[1] - t.0[1]);
        if dy.abs() < 0.8 * hh && dx > 0.0 && dx < 60.0 * hh {
            Some(dx)
        } else if dy > 0.3 * hh && dy < 4.0 * hh && dx > -40.0 * hh && dx < 60.0 * hh {
            Some(dy * 3.0 + dx.abs() * 0.2)
        } else {
            None
        }
    };
    let best = |labels: &[&T], ok: &dyn Fn(&str) -> bool| -> Option<String> {
        let mut c: Vec<(f64, &T)> = labels.iter().flat_map(|l| texts.iter().filter(|t| ok(&t.2) && t.2 != l.2).filter_map(move |t| near(l, t).map(|d| (d, t)))).collect();
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        c.first().map(|x| x.1 .2.clone())
    };
    let num_keys = ["DRAWING NUMBER", "DRAWING NO", "DWG NO", "DWG. NO", "DWG NUMBER", "DOCUMENT NO", "DOCUMENT NUMBER", "DOC NO", "DOC. NO", "DRAWING No"];
    // The owner's number before a contractor's or vendor's.
    let theirs = |t: &T| label(&t.2, &["CONTRACTOR", "VENDOR", "SUPPLIER", "SUBCONTRACTOR"]);
    let mut num_labels: Vec<&T> = texts.iter().filter(|t| label(&t.2, &num_keys)).collect();
    num_labels.sort_by_key(|t| theirs(t));
    // A label with a colon names a field; one without may head a table of reference drawings.
    let refs: Vec<&T> = texts.iter().filter(|t| up(&t.2).starts_with("REFERENCE")).collect();
    let in_refs = |t: &T| refs.iter().any(|r| { let hh = r.1.max(1.0); let (dx, dy) = (t.0[0] - r.0[0], r.0[1] - t.0[1]); dy > 0.0 && dy < 6.0 * hh && dx.abs() < 40.0 * hh });
    let ours: Vec<&T> = num_labels.iter().copied().filter(|t| !theirs(t) && !in_refs(t)).collect();
    let fields: Vec<&T> = ours.iter().copied().filter(|t| t.2.trim_end().ends_with(':')).collect();
    let number = num_labels.iter().filter_map(|l| after(&l.2).filter(|x| number_like(x))).next()
        .or_else(|| best(&fields, &number_like))
        .or_else(|| best(&ours, &number_like))
        .or_else(|| best(&num_labels, &number_like))
        // No label: the text most like a drawing number (several parts, not a tag or tie-in such as
        // "TP-0101"), then the largest.
        // 0.13.2: never a tag's shape ("PT-101A", "TP-0101"): a sheet with no drawing number
        // is numbered CNV-nnn rather than named after one of its tags.
        .or_else(|| texts.iter().filter(|t| number_like(&t.2) && drawing_number_like(&t.2) > 0 && !crate::convert::tag_like(&t.2)).max_by(|a, b| drawing_number_like(&a.2).cmp(&drawing_number_like(&b.2)).then(a.1.total_cmp(&b.1)).then(a.2.len().cmp(&b.2.len()))).map(|t| t.2.clone()))
        .unwrap_or_default();
    let rev_labels: Vec<&T> = texts.iter().filter(|t| { let u = up(&t.2); (u.starts_with("REV") && u.len() <= 9) || u.starts_with("REVISION:") }).collect();
    // A revision written in another field's text ("DWG NO: X-1   REV: A (DRAFT)").
    let inline_rev = texts.iter().find_map(|t| { let u = t.2.to_uppercase(); let i = u.find("REV:").or_else(|| u.find("REV.:"))?; (i > 0).then(|| t.2[i..].split_once(':').map(|x| x.1.split_whitespace().next().unwrap_or("").to_string())).flatten().filter(|x| rev_like(x)) });
    let rev = rev_labels.iter().filter_map(|l| after(&l.2).filter(|x| rev_like(x))).next()
        .or(inline_rev)
        .or_else(|| { let mut c: Vec<(f64, &T)> = rev_labels.iter().flat_map(|l| texts.iter().filter(|t| rev_like(&t.2) && !up(&t.2).starts_with("REV")).filter_map(move |t| { let hh = l.1.max(1.0); let (dx, dy) = (t.0[0] - l.0[0], (l.0[1] - t.0[1]).abs()); (dy < 0.8 * hh && dx > 0.0 && dx < 20.0 * hh).then_some((dx, t)) })).collect(); c.sort_by(|a, b| a.0.total_cmp(&b.0)); c.first().map(|x| x.1 .2.clone()) })
        .unwrap_or_default();
    let title_labels: Vec<&T> = texts.iter().filter(|t| { let u = up(&t.2); u.starts_with("DRAWINGTITLE") || u.starts_with("DWGTITLE") || u == "TITLE" || u == "TITLE:" }).collect();
    let title = title_labels.first().map(|l| {
        if let Some(x) = after(&l.2) {
            return x;
        }
        let hh = l.1.max(1.0);
        let mut lines: Vec<&T> = texts.iter().filter(|t| { let (dx, dy) = (t.0[0] - l.0[0], l.0[1] - t.0[1]); dy > -0.8 * hh && dy < 9.0 * hh && dx > -10.0 * hh && dx < 80.0 * hh && t.2 != l.2 && !t.2.contains(':') }).collect();
        lines.sort_by(|a, b| b.0[1].total_cmp(&a.0[1]).then(a.0[0].total_cmp(&b.0[0])));
        lines.into_iter().take(4).map(|t| t.2.clone()).collect::<Vec<_>>().join(", ")
    }).unwrap_or_default();
    TitleBlock { number: crate::clip(&number, 60), title: crate::clip(&title, 120), rev: crate::clip(&rev, 8) }
}

/// A small PDF by hand (for tests and the test server): a page whose content draws a thick line,
/// a dashed line, a circle of four curves with "FIC" and "101" inside, a bow tie of two
/// triangles, and a text in a font with a ToUnicode map; `flate` compresses the content stream.
#[doc(hidden)]
pub fn sample(flate: bool) -> Vec<u8> {
    // 1 mm = 72/25.4 pt; the drawing is laid out in points.
    let k = 0.5523;
    let (cx, cy, r) = (300.0, 400.0, 17.0);
    let circle = format!(
        "{} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c h S",
        cx + r, cy,
        cx + r, cy + k * r, cx + k * r, cy + r, cx, cy + r,
        cx - k * r, cy + r, cx - r, cy + k * r, cx - r, cy,
        cx - r, cy - k * r, cx - k * r, cy - r, cx, cy - r,
        cx + k * r, cy - r, cx + r, cy - k * r, cx + r, cy
    );
    let content = format!(
        "q 2 w 100 200 m 280 200 l S 312 200 m 500 200 l S Q\n\
         q 0.7 w [3 2] 0 d 300 383 m 300 220 l S Q\n\
         q 1 w {circle} Q\n\
         BT /F1 8 Tf 1 0 0 1 292 402 Tm (FIC) Tj ET\n\
         BT /F1 8 Tf 1 0 0 1 292 390 Tm (101) Tj ET\n\
         q 1 w 280 192 m 280 208 l 296 200 l h S 312 192 m 312 208 l 296 200 l h S Q\n\
         BT /F2 9 Tf 120 210 Td <0001> Tj ET\n"
    );
    let (stream, filter) = if flate {
        use std::io::Write;
        let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        e.write_all(content.as_bytes()).unwrap();
        (e.finish().unwrap(), " /Filter /FlateDecode")
    } else {
        (content.into_bytes(), "")
    };
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfrange <0001> <0001> <0050002D0031> endbfrange endcmap end end";
    let mut b: Vec<u8> = b"%PDF-1.7\n".to_vec();
    let mut obj = |n: u32, body: &[u8]| {
        b.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        b.extend_from_slice(body);
        b.extend_from_slice(b"\nendobj\n");
    };
    obj(1, b"<< /Type /Catalog /Pages 2 0 R >>");
    obj(2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 842 595] >>");
    obj(3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>");
    let mut s4 = format!("<< /Length {}{filter} >>\nstream\n", stream.len()).into_bytes();
    s4.extend_from_slice(&stream);
    s4.extend_from_slice(b"\nendstream");
    obj(4, &s4);
    obj(5, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    obj(6, b"<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /Identity-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /X /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor << /Type /FontDescriptor /FontName /X /Flags 32 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 900 /Descent -200 /CapHeight 700 /StemV 80 >> >>] /ToUnicode 7 0 R >>");
    let mut s7 = format!("<< /Length {} >>\nstream\n", cmap.len()).into_bytes();
    s7.extend_from_slice(cmap.as_bytes());
    s7.extend_from_slice(b"\nendstream");
    obj(7, &s7);
    b.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    b
}

/// A PDF of several pages by hand (for tests and the test server), with what real P&ID sets have:
/// each page a drawing (a line through a valve drawn once as a form and used twice, an instrument
/// bubble with its tag, a dashed signal), a picture (a logo), and a title block whose drawing
/// number, revision and title are in a font with a ToUnicode map, under their labels.
#[doc(hidden)]
pub fn sample_pages(n: usize) -> Vec<u8> {
    let mut objs: Vec<Vec<u8>> = vec![];
    let stream = |dict: &str, data: &[u8]| { let mut s = format!("<< /Length {}{dict} >>\nstream\n", data.len()).into_bytes(); s.extend_from_slice(data); s.extend_from_slice(b"\nendstream"); s };
    // 1 catalog, 2 pages, 3 Helvetica, 4 a CID font, 5 its ToUnicode, 6 the valve form, 7 the logo.
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 8 + 2 * i)).collect();
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
    objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    objs.push(b"<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /Identity-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /X /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor << /Type /FontDescriptor /FontName /X /Flags 32 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 900 /Descent -200 /CapHeight 700 /StemV 80 >> >>] /ToUnicode 5 0 R >>".to_vec());
    // Each two-byte code is its ASCII letter.
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfrange <0020> <007E> <0020> endbfrange endcmap end end";
    objs.push(stream("", cmap.as_bytes()));
    objs.push(stream(" /Type /XObject /Subtype /Form /BBox [-10 -10 10 10]", b"1 w -8 -6 m -8 6 l 0 0 l h S 8 -6 m 8 6 l 0 0 l h S"));
    objs.push(stream(" /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB /BitsPerComponent 8", &[200, 0, 0, 0, 200, 0, 0, 0, 200, 200, 200, 0]));
    let cid = |s: &str| s.bytes().map(|b| format!("00{b:02X}")).collect::<String>();
    for i in 0..n {
        let number = format!("DS-PID-{:04}", 2001 + i);
        let content = format!(
            "q 2 w 60 300 m 380 300 l S 420 300 m 760 300 l S Q\n\
             q 2 w 100 650 m 300 650 l 300 700 l S Q\n\
             q 1 0 0 1 400 300 cm /V Do Q\n\
             q 1 0 0 1 560 300 cm /V Do Q\n\
             q 1 w 417 380 m 417 390.5 427.5 401 438 401 c 448.5 401 459 390.5 459 380 c 459 369.5 448.5 359 438 359 c 427.5 359 417 369.5 417 380 c S Q\n\
             BT /F1 8 Tf 1 0 0 1 430 382 Tm (FT) Tj ET BT /F1 8 Tf 1 0 0 1 427 372 Tm (0301A) Tj ET\n\
             q 0.7 w [3 2] 0 d 438 359 m 438 310 l S Q\n\
             q 0.5 w 900 40 m 1180 40 l 1180 160 l 900 160 l h S Q\n\
             q 40 0 0 20 1110 130 cm /L Do Q\n\
             BT /F2 6 Tf 1 0 0 1 905 110 Tm <{l1a}> Tj ET BT /F2 6 Tf 1 0 0 1 977 110 Tm <{l1b}> Tj ET BT /F2 9 Tf 1 0 0 1 905 98 Tm <{num}> Tj ET\n\
             BT /F2 6 Tf 1 0 0 1 905 150 Tm <{c1}> Tj ET BT /F2 9 Tf 1 0 0 1 905 140 Tm <{c2}> Tj ET\n\
             BT /F2 6 Tf 1 0 0 1 905 230 Tm <{r1}> Tj ET BT /F2 6 Tf 1 0 0 1 905 222 Tm <{r2}> Tj ET BT /F2 6 Tf 1 0 0 1 905 214 Tm <{r3}> Tj ET\n\
             BT /F2 6 Tf 1 0 0 1 905 80 Tm <{l2}> Tj ET BT /F2 8 Tf 1 0 0 1 905 70 Tm <{t1}> Tj ET BT /F2 8 Tf 1 0 0 1 905 60 Tm <{t2}> Tj ET\n\
             BT /F2 6 Tf 1 0 0 1 1100 48 Tm <{l3}> Tj ET BT /F2 8 Tf 1 0 0 1 1125 48 Tm <{rev}> Tj ET\n",
            l1a = cid("COMPANY DRAW"), l1b = cid("ING NUMBER:"), c1 = cid("CONTRACTOR DRAWING NO:"), c2 = cid("K-4410-02"), r1 = cid("REFERENCE DRAWINGS"), r2 = cid("COMPANY DRAWING/DOCUMENT NUMBER"), r3 = cid("DS-PFD-0900"), num = cid(&number), l2 = cid("DRAWING TITLE:"), t1 = cid("PIPING AND INSTRUMENT DIAGRAM"), t2 = cid(&format!("TEST UNIT, SHEET {}", i + 1)), l3 = cid("REV:"), rev = cid("B3")
        );
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1191 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> /XObject << /V 6 0 R /L 7 0 R >> >> /Contents {} 0 R >>", 9 + 2 * i).into_bytes());
        objs.push(stream("", content.as_bytes()));
    }
    let mut b: Vec<u8> = b"%PDF-1.7\n".to_vec();
    let mut at = vec![];
    for (k, o) in objs.iter().enumerate() {
        at.push(b.len());
        b.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
        b.extend_from_slice(o);
        b.extend_from_slice(b"\nendobj\n");
    }
    let x = b.len();
    b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for a in at {
        b.extend_from_slice(format!("{a:010} 00000 n \n").as_bytes());
    }
    b.extend_from_slice(format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
    b
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample(flate: bool) -> Vec<u8> {
        super::sample(flate)
    }

    fn texts(d: &Dxf) -> Vec<String> {
        d.ents.iter().filter_map(|e| match e { Ent::Text { s, .. } => Some(s.clone()), _ => None }).collect()
    }

    #[test]
    fn a_hand_written_pdf_reads_as_a_drawing() {
        for flate in [false, true] {
            let (d, w) = read(&sample(flate), 0).unwrap();
            assert!(w.is_empty(), "{w:?}");
            assert!((d.mm - 25.4 / 72.0).abs() < 1e-12);
            let t = texts(&d);
            assert!(t.contains(&"FIC".to_string()) && t.contains(&"101".to_string()), "{t:?}");
            assert!(t.contains(&"P-1".to_string()), "the ToUnicode map: {t:?}");
            // The text's size and place, in points with y up.
            let fic = d.ents.iter().find_map(|e| match e { Ent::Text { s, p, h, .. } if s == "FIC" => Some((*p, *h)), _ => None }).unwrap();
            assert!((fic.0[0] - 292.0).abs() < 0.5 && (fic.0[1] - 402.0).abs() < 0.5 && (fic.1 - 8.0).abs() < 0.3, "{fic:?}");
            // Lines with their layers: thick, dashed; the circle as a closed polyline.
            let layer = |i: usize| d.layers[i].as_str();
            let polys: Vec<(usize, &Vec<[f64; 2]>, bool)> = d.ents.iter().enumerate().filter_map(|(i, e)| match e { Ent::Poly { pts, closed, .. } => Some((i, pts, *closed)), _ => None }).collect();
            assert!(polys.iter().any(|(i, p, _)| layer(*i) == "PDF" && p.len() == 2 && (p[0][0] - 100.0).abs() < 1e-6 && (p[0][1] - 200.0).abs() < 1e-6), "{polys:?}");
            assert!(polys.iter().any(|(i, _, _)| layer(*i) == "PDF SIG"));
            assert!(polys.iter().any(|(_, p, c)| *c && p.len() >= 20), "the circle");
            assert_eq!(d.layers.len(), d.ents.len());
        }
        assert_eq!(page_count(&sample(true)).unwrap(), 1);
        assert!(read(b"not a pdf", 0).is_err());
        assert!(read(&sample(true), 3).is_err());
    }

    #[test]
    fn every_page_of_a_set_reads_with_its_title_block() {
        let b = sample_pages(4);
        let ps = pages(&b, true).unwrap();
        assert_eq!(ps.len(), 4);
        for (i, p) in ps.iter().enumerate() {
            assert_eq!(p.number, format!("DS-PID-{:04}", 2001 + i), "{p:?}");
            assert_eq!(p.rev, "B3");
            assert!(p.title.starts_with("PIPING AND INSTRUMENT DIAGRAM, TEST UNIT, SHEET"), "{:?}", p.title);
            assert!((p.w_mm - 1191.0 * 25.4 / 72.0).abs() < 0.1 && p.thumb.starts_with("data:image/png;base64,"));
            assert!(p.images == 1 && p.paths >= 6 && p.texts >= 9, "{p:?}");
        }
        // The valve drawn once (a form) and used twice; the bubble's tag in its two parts.
        let (d, _) = read(&b, 2).unwrap();
        let t = texts(&d);
        assert!(t.contains(&"FT".to_string()) && t.contains(&"0301A".to_string()), "{t:?}");
        // A label shown in two pieces is read as one; the owner's number is chosen over a
        // contractor's and over the reference drawings' table (above, in the loop).
        assert!(t.contains(&"COMPANY DRAWING NUMBER:".to_string()) && !t.iter().any(|x| x == "ING NUMBER:"), "{t:?}");
        assert!(t.contains(&"K-4410-02".to_string()) && t.contains(&"DS-PFD-0900".to_string()));
        let triangles = d.ents.iter().filter(|e| matches!(e, Ent::Poly { pts, closed: true, .. } if pts.len() == 3)).count();
        assert_eq!(triangles, 4);
        // A picture of the page, logo and all, at the size asked.
        let (png, w, h) = picture(&b, 3, 1.0).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']) && w == 1191 && h == 842);
    }

    #[test]
    fn letters_not_named_by_the_pdf_are_found() {
        // The standard TrueType order: glyph 3 a space, glyph n the letter n + 29 ("LEGEND").
        let s: String = [47, 40, 42, 40, 49, 39, 3, 20].iter().filter_map(|g| standard_order(*g)).collect();
        assert_eq!(s, "LEGEND 1");
        assert_eq!(standard_order(0), None);
        assert_eq!(standard_order(500), None);
        // Glyph names.
        for (n, c) in [("A", 'A'), ("hyphen", '-'), ("uni00B0", '°'), ("degree", '°'), ("five", '5'), ("quotedbl", '"')] {
            assert_eq!(name_letter(n), Some(c), "{n}");
        }
        assert_eq!(name_letter("g1234"), None);
        // A font that cannot be read gives no letters, never a panic.
        assert!(font_letters(b"not a font").is_empty());
        assert!(font_letters(&[]).is_empty());
    }

    #[test]
    fn hostile_pdfs_never_panic() {
        let good = sample(true);
        let set = sample_pages(2);
        for base in [&good, &set] {
            for cut in [10, 50, 200, 400, base.len() / 2, base.len() - 20] {
                let _ = read(&base[..cut], 0);
                let _ = pages(&base[..cut], true);
            }
        }
        // Bytes changed at random, in the plain and the compressed file and the set.
        let mut seed = 0x2545_f491_u64;
        for base in [sample(false), good.clone(), set.clone()] {
            for _ in 0..200 {
                let mut b = base.clone();
                for _ in 0..4 {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let i = (seed >> 33) as usize % b.len();
                    b[i] = (seed >> 13) as u8;
                }
                let _ = read(&b, 0);
                let _ = picture(&b, 0, 0.2);
            }
        }
        for bad in [&b"%PDF-1.4\n1 0 obj << /Type /Pages /Kids [1 0 R] >> endobj"[..], b"%PDF 9999999999 0 obj << /Length 999999999999 >> stream", b"%PDF-1.4\n((((((((((((((((((((((((", b"%PDF-1.4\n1 0 obj <<<<<<<<<<<<<<<<<<<<<<< endobj"] {
            let _ = read(bad, 0);
            let _ = pages(bad, true);
        }
    }

    /// No label in the title block: the drawing number is the text shaped like one, not a tie-in's
    /// or a tag's larger label beside it (0.11.24).
    #[test]
    fn an_unlabelled_number_is_the_one_shaped_like_a_drawing_number() {
        let t = |x: f64, y: f64, h: f64, s: &str| Ent::Text { p: [x, y], h, s: s.into(), rot: 0.0, anchor: 0 };
        let mut d = Dxf { ents: vec![t(700.0, 60.0, 9.0, "TP-0101"), t(720.0, 40.0, 7.0, "PCV-1201"), t(700.0, 20.0, 4.0, "AB-100-PID-0007")], layers: vec![String::new(); 3], ..Dxf::default() };
        assert_eq!(title_block(&d, 842.0, 595.0).number, "AB-100-PID-0007");
        d.ents.truncate(2);
        assert_eq!(title_block(&d, 842.0, 595.0).number, "", "with nothing shaped like a drawing number, none: never a tag (0.13.2)");
        let lone = Dxf { ents: vec![t(700.0, 20.0, 4.0, "PT-101A")], layers: vec![String::new()], ..Dxf::default() };
        assert_eq!(title_block(&lone, 842.0, 595.0).number, "");
        assert_eq!((drawing_number_like("X-1-2"), drawing_number_like("TP-0101"), drawing_number_like("100.200")), (2, 0, 1));
    }
}
