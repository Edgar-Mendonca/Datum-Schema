//! Tools to finish a converted sheet (0.11.12). A converted PDF page keeps the lines that did not
//! become part of the sheet (`Underlay::rest`), so the window can show what is left and say how
//! much is done, and:
//! - Box to Symbol: a box drawn round something the converter did not know becomes the chosen
//!   symbol there, tagged from the words inside, its lines joined to it, what it was drawn with
//!   taken away; and, asked, every other place on the converted pages drawn the same way (turned
//!   or mirrored too) gets the same symbol;
//! - Join Ends: free line ends near a symbol's connection, another line or another free end are
//!   joined to it;
//! - Remove Stubs: short lines with a free end (marks read as lines) go.

use crate::doc::{exec_op, Op};
use crate::graph::{end_pt, port_pos};
use crate::model::{End, Item, Project, Underlay};
use crate::symbols::{self, Prim};
use std::collections::{HashMap, HashSet};

type Pt = [f64; 2];

fn dist(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The nearest point to p on the segment a–b, and how far it is.
fn on_seg(p: Pt, a: Pt, b: Pt) -> (Pt, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let q = [a[0] + t * dx, a[1] + t * dy];
    (q, dist(p, q))
}

/// Polylines (in the underlay's own millimetres) as the symbol language, and their length.
pub fn rest_text(polys: &[(Vec<Pt>, bool)]) -> (String, f64) {
    let mut s = String::new();
    let mut len = 0.0;
    for (pts, closed) in polys {
        if pts.len() < 2 {
            continue;
        }
        if !s.is_empty() {
            s.push_str("; ");
        }
        s.push_str(if *closed { "p" } else { "l" });
        for q in pts {
            s.push_str(&format!(" {} {}", crate::fmt_num((q[0] * 100.0).round() / 100.0), crate::fmt_num((q[1] * 100.0).round() / 100.0)));
        }
        len += ink(pts, *closed);
    }
    (s, len)
}

/// A polyline's length.
pub fn ink(pts: &[Pt], closed: bool) -> f64 {
    let open: f64 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
    open + if closed && pts.len() > 2 { dist(pts[0], pts[pts.len() - 1]) } else { 0.0 }
}

/// Sets what is left to convert on an underlay (polylines in its own millimetres).
pub fn set_rest(u: &mut Underlay, polys: &[(Vec<Pt>, bool)]) {
    let (s, len) = rest_text(polys);
    u.rest_rev = if s.is_empty() { String::new() } else { Underlay::fingerprint(&s) };
    u.rest = std::sync::Arc::new(s);
    u.rest_len = len.min(u.total);
}

/// How much of a converted page is part of the sheet now (0 to 1), when it was converted here.
pub fn converted(u: &Underlay) -> Option<f64> {
    (u.total > 0.0).then(|| (1.0 - u.rest_len / u.total).clamp(0.0, 1.0))
}

/// What is left to convert, in the underlay's own millimetres.
fn rest_local(u: &Underlay) -> Vec<(Vec<Pt>, bool)> {
    symbols::parse(&u.rest).into_iter().filter_map(|p| match p { Prim::Poly { pts, closed, .. } => Some((pts, closed)), _ => None }).collect()
}

/// An underlay's own point on the sheet, and back.
fn on_sheet(u: &Underlay, q: Pt) -> Pt {
    [u.x + q[0] * u.k, u.y + q[1] * u.k]
}

/// What is left to convert, as an SVG fragment in the underlay's own millimetres (the window places
/// it like the underlay).
pub fn rest_svg(u: &Underlay) -> String {
    rest_local(u).iter().map(|(pts, closed)| format!("<{} points=\"{}\"/>", if *closed { "polygon" } else { "polyline" }, pts.iter().map(|q| format!("{},{}", crate::fmt_num((q[0] * 100.0).round() / 100.0), crate::fmt_num((q[1] * 100.0).round() / 100.0))).collect::<Vec<_>>().join(" "))).collect()
}

/// A stroke to match: a segment on the sheet, and what it is part of.
#[derive(Clone, Copy, PartialEq)]
enum Src {
    Rest(usize),
    Line(u32),
    Shape(u32),
}

/// Every stroke of a sheet: what is left of its old drawing, and its lines.
fn strokes(p: &Project, sheet: u32) -> Vec<(Src, Pt, Pt)> {
    let mut v = vec![];
    if let Some(u) = p.sheet(sheet).and_then(|s| s.underlay.as_ref()) {
        for (k, (pts, closed)) in rest_local(u).iter().enumerate() {
            let q: Vec<Pt> = pts.iter().map(|x| on_sheet(u, *x)).collect();
            for w in q.windows(2) {
                v.push((Src::Rest(k), w[0], w[1]));
            }
            if *closed && q.len() > 2 {
                v.push((Src::Rest(k), q[q.len() - 1], q[0]));
            }
        }
    }
    for l in p.lines.iter().filter(|l| l.sheet == sheet) {
        let path: Vec<Pt> = std::iter::once(end_pt(p, &l.a)).chain(l.pts.iter().copied()).chain(std::iter::once(end_pt(p, &l.b))).collect();
        for w in path.windows(2) {
            v.push((Src::Line(l.id), w[0], w[1]));
        }
    }
    // The drawing layer's lines (0.11.14).
    if let Some(s) = p.sheet(sheet) {
        for x in s.drawing.0.shapes.iter().filter(|x| s.drawing.0.free(x)) {
            if let crate::drawing::Geom::Line { p: q, closed } = &x.g {
                for w in q.windows(2) {
                    v.push((Src::Shape(x.id), w[0], w[1]));
                }
                if *closed && q.len() > 2 {
                    v.push((Src::Shape(x.id), q[q.len() - 1], q[0]));
                }
            }
        }
    }
    v
}

/// A quarter-turn (clockwise on the sheet, y down) and mirror, as an item takes them.
fn turn(v: Pt, rot: u8, flip: bool) -> Pt {
    let mut q = if flip { [-v[0], v[1]] } else { v };
    for _ in 0..rot % 4 {
        q = [-q[1], q[0]];
    }
    q
}

/// The tag written inside a box on a sheet's old drawing: a tag on its own, else letters and a
/// number written apart (a bubble's two lines).
fn tag_in(p: &Project, sheet: u32, b: [f64; 4]) -> Option<String> {
    let u = p.sheet(sheet)?.underlay.as_ref()?;
    let words: Vec<String> = u.prims().into_iter().filter_map(|x| match x { Prim::Text { p: q, s, .. } if q[0] >= b[0] && q[0] <= b[2] && q[1] >= b[1] && q[1] <= b[3] => Some(s.trim().to_string()), _ => None }).collect();
    if let Some(t) = words.iter().find(|w| crate::convert::tag_like(w)) {
        return Some(t.replace(' ', "").to_uppercase());
    }
    let letters = words.iter().find(|w| (1..=5).contains(&w.len()) && w.chars().all(|c| c.is_ascii_alphabetic()))?;
    let number = words.iter().find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()) && w.len() <= 9)?;
    Some(format!("{}-{}", letters.to_uppercase(), number.replace(' ', "")))
}

/// Places `sym` at `c` (turned, mirrored) on a sheet for a box `half` across each way: tagged from
/// the words in its box, its strokes (rest polylines and lines wholly inside) taken away, free line
/// ends in it joined to its connections, a line through its middle split by it (an in-line symbol).
#[allow(clippy::too_many_arguments)]
fn place(p: &mut Project, sheet: u32, sym: &str, c: Pt, half: Pt, rot: u8, flip: bool, created: &mut Vec<u32>) -> Result<u32, String> {
    let hw = turn(half, rot, false);
    let b = [c[0] - hw[0].abs() - 0.5, c[1] - hw[1].abs() - 0.5, c[0] + hw[0].abs() + 0.5, c[1] + hw[1].abs() + 0.5];
    let inside = |q: Pt| q[0] >= b[0] && q[0] <= b[2] && q[1] >= b[1] && q[1] <= b[3];
    // What it was drawn with.
    if let Some(u) = p.sheets.iter_mut().find(|s| s.id == sheet).and_then(|s| s.underlay.as_mut()) {
        let keep: Vec<(Vec<Pt>, bool)> = rest_local(u).into_iter().filter(|(pts, _)| !pts.iter().all(|q| inside(on_sheet(u, *q)))).collect();
        set_rest(u, &keep);
    }
    let mut gone: Vec<u32> = p.lines.iter().filter(|l| l.sheet == sheet && inside(end_pt(p, &l.a)) && inside(end_pt(p, &l.b)) && l.pts.iter().all(|q| inside(*q))).map(|l| l.id).collect();
    // The drawing objects wholly in the box (its lines and text on the drawing layer, 0.11.14).
    if let Some(s) = p.sheet(sheet) {
        gone.extend(s.drawing.0.shapes.iter().filter(|x| s.drawing.0.free(x) && { let bb = crate::drawing::bbox(x); inside([bb[0], bb[1]]) && inside([bb[2], bb[3]]) }).map(|x| x.id));
    }
    if !gone.is_empty() {
        exec_op(p, Op::Delete { ids: gone, keep: false }, &mut vec![])?;
    }
    // The tag: one the project has on the same symbol is the same thing again.
    let tag = tag_in(p, sheet, b).filter(|t| !t.is_empty());
    let same = tag.as_ref().and_then(|t| p.items.iter().find(|i| i.sym == sym && p.tag_of(i).eq_ignore_ascii_case(t)).map(|i| i.obj));
    let taken = tag.as_ref().is_some_and(|t| p.objects.iter().any(|o| o.tag.eq_ignore_ascii_case(t)));
    let item = Item { sheet, sym: sym.into(), x: c[0], y: c[1], rot: rot % 4, flip, ..Item::default() };
    let mut o = vec![];
    exec_op(p, Op::AddItem { item, on: None, tag: if same.is_none() && !taken { tag.unwrap_or_default() } else { String::new() }, obj: same }, &mut o)?;
    let id = o[0];
    created.extend(o);
    let Some(it) = p.item(id).cloned() else { return Ok(id) };
    let s = symbols::get(sym).ok_or("There is no such symbol.")?;
    // A line through its middle (an in-line symbol): split by it.
    if s.inline {
        let through = p.lines.iter().filter(|l| l.sheet == sheet).find(|l| {
            let path: Vec<Pt> = std::iter::once(end_pt(p, &l.a)).chain(l.pts.iter().copied()).chain(std::iter::once(end_pt(p, &l.b))).collect();
            path.windows(2).any(|w| on_seg(c, w[0], w[1]).1 < 1.0) && !(inside(path[0]) || inside(path[path.len() - 1]))
        }).map(|l| l.id);
        if let Some(l) = through {
            created.extend(crate::doc::split(p, l, id)?);
            return Ok(id);
        }
    }
    // Free ends in its box: to its nearest free connection.
    let mut used: HashSet<u8> = p.lines.iter().flat_map(|l| [&l.a, &l.b]).filter_map(|e| match e { End::Port { item, port } if *item == id => Some(*port), _ => None }).collect();
    let ends: Vec<(u32, bool, Pt)> = p.lines.iter().filter(|l| l.sheet == sheet).flat_map(|l| [(l.id, true, &l.a), (l.id, false, &l.b)]).filter_map(|(lid, a, e)| match e { End::Free { x, y } if inside([*x, *y]) => Some((lid, a, [*x, *y])), _ => None }).collect();
    for (lid, a, q) in ends {
        let best = (0..s.ports.len() as u8).filter(|k| !used.contains(k)).filter_map(|k| port_pos(&it, k).map(|x| (k, dist(x.0, q)))).min_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((k, _)) = best {
            used.insert(k);
            if let Some(mut l) = p.line(lid).cloned() {
                *(if a { &mut l.a } else { &mut l.b }) = End::Port { item: id, port: k };
                if l.a != l.b {
                    exec_op(p, Op::SetLine { line: l }, &mut vec![])?;
                }
            }
        }
    }
    Ok(id)
}

/// Box to Symbol: the strokes in box `b` (on `sheet`) become `sym`; with `all`, every other place
/// on the sheets with an old drawing drawn the same way, turned or mirrored, too.
pub fn box_to_symbol(p: &mut Project, sheet: u32, b: [f64; 4], sym: &str, all: bool, created: &mut Vec<u32>) -> Result<(), String> {
    symbols::get(sym).ok_or("There is no such symbol.")?;
    p.sheet(sheet).ok_or("That sheet no longer exists.")?;
    let b = [b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])];
    if !b.iter().all(|v| v.is_finite()) || b[2] - b[0] < 1.0 || b[3] - b[1] < 1.0 || b[2] - b[0] > 200.0 || b[3] - b[1] > 200.0 {
        return Err("Draw a box round one symbol (1 to 200 mm across).".into());
    }
    let c0 = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let half = [(b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0];
    let inb = |q: Pt| q[0] >= b[0] - 0.3 && q[0] <= b[2] + 0.3 && q[1] >= b[1] - 0.3 && q[1] <= b[3] + 0.3;
    // The template: strokes wholly in the box, from its middle.
    let all_here = strokes(p, sheet);
    let mut by_src: HashMap<(u8, u32), Vec<(Pt, Pt)>> = HashMap::new();
    for (src, a, z) in &all_here {
        let key = match src { Src::Rest(k) => (0, *k as u32), Src::Line(id) => (1, *id), Src::Shape(id) => (2, *id) };
        by_src.entry(key).or_default().push((*a, *z));
    }
    let tpl: Vec<(Pt, Pt)> = by_src.values().filter(|v| v.iter().all(|(a, z)| inb(*a) && inb(*z))).flatten().map(|(a, z)| ([a[0] - c0[0], a[1] - c0[1]], [z[0] - c0[0], z[1] - c0[1]])).filter(|(a, z)| dist(*a, *z) > 0.2).collect();
    place(p, sheet, sym, c0, half, 0, false, created)?;
    if !all || tpl.len() < 2 {
        return Ok(());
    }
    // Every converted sheet: where the same strokes are, under one of the eight turns and mirrors.
    let sheets: Vec<u32> = p.sheets.iter().filter(|s| s.underlay.as_ref().is_some_and(|u| !u.rest.is_empty()) || s.id == sheet).map(|s| s.id).collect();
    let longest = tpl.iter().copied().max_by(|x, y| dist(x.0, x.1).total_cmp(&dist(y.0, y.1))).ok_or("Nothing to match.")?;
    let l0 = dist(longest.0, longest.1);
    if l0 < 1.0 {
        return Ok(());
    }
    for sid in sheets {
        let st = strokes(p, sid);
        // Segment ends in 1 mm cells.
        let key = |q: Pt| ((q[0]).floor() as i64, (q[1]).floor() as i64);
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (k, (_, a, z)) in st.iter().enumerate() {
            grid.entry(key(*a)).or_default().push(k);
            grid.entry(key(*z)).or_default().push(k);
        }
        // Strokes by every 4 mm cell they cross (for "does a longer one pass here").
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (k, (_, a, z)) in st.iter().enumerate() {
            let (x0, x1) = ((a[0].min(z[0]) / 4.0).floor() as i64, (a[0].max(z[0]) / 4.0).floor() as i64);
            let (y0, y1) = ((a[1].min(z[1]) / 4.0).floor() as i64, (a[1].max(z[1]) / 4.0).floor() as i64);
            if (x1 as i128 - x0 as i128 + 1) * (y1 as i128 - y0 as i128 + 1) <= 20_000 {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        cells.entry((x, y)).or_default().push(k);
                    }
                }
            }
        }
        let crossing = |q: Pt| cells.get(&((q[0] / 4.0).floor() as i64, (q[1] / 4.0).floor() as i64)).cloned().unwrap_or_default();
        let near = |q: Pt| -> Vec<usize> { let (x, y) = key(q); (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy)))).filter_map(|c| grid.get(&c)).flatten().copied().collect() };
        // Is there a stroke from a to z (either way), or one that both lie on?
        let has = |a: Pt, z: Pt| -> (bool, bool) {
            let cand = near(a);
            let exact = cand.iter().any(|&k| { let (_, s0, s1) = st[k]; (dist(s0, a) < 0.6 && dist(s1, z) < 0.6) || (dist(s1, a) < 0.6 && dist(s0, z) < 0.6) });
            let cover = exact || crossing(a).into_iter().any(|k| { let (_, s0, s1) = st[k]; on_seg(a, s0, s1).1 < 0.4 && on_seg(z, s0, s1).1 < 0.4 });
            (exact, cover)
        };
        let mut found: Vec<(Pt, u8, bool)> = vec![];
        for rot in 0..4u8 {
            for flip in [false, true] {
                let t: Vec<(Pt, Pt)> = tpl.iter().map(|(a, z)| (turn(*a, rot, flip), turn(*z, rot, flip))).collect();
                let (la, lz) = (turn(longest.0, rot, flip), turn(longest.1, rot, flip));
                let dir = [(lz[0] - la[0]) / l0, (lz[1] - la[1]) / l0];
                for (_, s0, s1) in &st {
                    let sl = dist(*s0, *s1);
                    if (sl - l0).abs() > 0.5 {
                        continue;
                    }
                    for (a, z) in [(*s0, *s1), (*s1, *s0)] {
                        let d2 = [(z[0] - a[0]) / sl, (z[1] - a[1]) / sl];
                        if dir[0] * d2[0] + dir[1] * d2[1] < 0.995 {
                            continue;
                        }
                        let c = [a[0] - la[0], a[1] - la[1]];
                        // Not where it was taught, nor where a symbol is already, nor found twice.
                        if (sid == sheet && dist(c, c0) < 1.0) || found.iter().any(|f| dist(f.0, c) < 1.0) || p.items.iter().any(|i| i.sheet == sid && dist([i.x, i.y], c) < 1.0) {
                            continue;
                        }
                        let mut exact = 0;
                        let ok = t.iter().all(|(ta, tz)| { let (e, cv) = has([c[0] + ta[0], c[1] + ta[1]], [c[0] + tz[0], c[1] + tz[1]]); exact += e as usize; cv });
                        if ok && 2 * exact >= t.len() {
                            found.push((c, rot, flip));
                        }
                    }
                }
            }
        }
        for (c, rot, flip) in found {
            place(p, sid, sym, c, half, rot, flip, created)?;
        }
    }
    Ok(())
}

/// Join Ends: each free end of a line on `sheet` within `tol` mm of a free connection of a symbol,
/// another line, or another free end, is joined to it. Returns how many were joined.
pub fn join_ends(p: &mut Project, sheet: u32, tol: f64) -> Result<usize, String> {
    join_ends_of(p, sheet, tol, None)
}

/// `join_ends`, for the lines in `only` (all on the sheet when none).
fn join_ends_of(p: &mut Project, sheet: u32, tol: f64, only: Option<&HashSet<u32>>) -> Result<usize, String> {
    if !(0.1..=50.0).contains(&tol) {
        return Err("Join ends within 0.1 to 50 mm.".into());
    }
    let mut used: HashSet<(u32, u8)> = p.lines.iter().flat_map(|l| [&l.a, &l.b]).filter_map(|e| match e { End::Port { item, port } => Some((*item, *port)), _ => None }).collect();
    let ports: Vec<(u32, u8, Pt)> = p.items.iter().filter(|i| i.sheet == sheet && !i.virt).flat_map(|i| (0..symbols::get(&i.sym).map_or(0, |s| s.ports.len()) as u8).filter_map(move |k| port_pos(i, k).map(|x| (i.id, k, x.0)))).collect();
    let ids: Vec<u32> = p.lines.iter().filter(|l| l.sheet == sheet && only.is_none_or(|o| o.contains(&l.id))).map(|l| l.id).collect();
    let mut n = 0;
    for id in ids {
        for first in [true, false] {
            let Some(l) = p.line(id).cloned() else { continue };
            let End::Free { x, y } = *(if first { &l.a } else { &l.b }) else { continue };
            let q = [x, y];
            let to_port = ports.iter().filter(|(i, k, _)| !used.contains(&(*i, *k))).map(|(i, k, at)| (*i, *k, dist(*at, q))).filter(|x| x.2 <= tol).min_by(|a, b| a.2.total_cmp(&b.2));
            let end = if let Some((item, port, _)) = to_port {
                used.insert((item, port));
                End::Port { item, port }
            } else {
                // Onto another line (its nearest point), a branch.
                let mut best: Option<(u32, Pt, f64)> = None;
                for m in p.lines.iter().filter(|m| m.sheet == sheet && m.id != id) {
                    let path: Vec<Pt> = std::iter::once(end_pt(p, &m.a)).chain(m.pts.iter().copied()).chain(std::iter::once(end_pt(p, &m.b))).collect();
                    for w in path.windows(2) {
                        let (at, d) = on_seg(q, w[0], w[1]);
                        if d <= tol && best.is_none_or(|b| d < b.2) {
                            best = Some((m.id, at, d));
                        }
                    }
                }
                match best {
                    Some((line, at, _)) => End::Line { line, x: at[0], y: at[1] },
                    None => continue,
                }
            };
            let mut nl = l.clone();
            *(if first { &mut nl.a } else { &mut nl.b }) = end;
            if nl.a != nl.b && exec_op(p, Op::SetLine { line: nl }, &mut vec![]).is_ok() {
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Remove Stubs: lines on `sheet` shorter than `len` mm with a free end go. Returns how many.
pub fn remove_stubs(p: &mut Project, sheet: u32, len: f64) -> Result<usize, String> {
    if !(0.1..=50.0).contains(&len) {
        return Err("Remove lines shorter than 0.1 to 50 mm.".into());
    }
    let ids: Vec<u32> = p.lines.iter().filter(|l| l.sheet == sheet && (matches!(l.a, End::Free { .. }) || matches!(l.b, End::Free { .. }))).filter(|l| {
        let path: Vec<Pt> = std::iter::once(end_pt(p, &l.a)).chain(l.pts.iter().copied()).chain(std::iter::once(end_pt(p, &l.b))).collect();
        ink(&path, false) < len
    }).map(|l| l.id).collect();
    // Nothing else may hang on them.
    let held: HashSet<u32> = p.lines.iter().flat_map(|l| [&l.a, &l.b]).filter_map(|e| match e { End::Line { line, .. } => Some(*line), _ => None }).collect();
    let ids: Vec<u32> = ids.into_iter().filter(|i| !held.contains(i)).collect();
    let n = ids.len();
    if n > 0 {
        exec_op(p, Op::Delete { ids, keep: false }, &mut vec![])?;
    }
    Ok(n)
}

/// Make Pipe (0.11.15): drawing lines on `sheet` become live lines of `kind`: pieces that meet end
/// to end (within 0.5 mm) are one line, its corners kept; their ends are joined to a symbol's free
/// connection or a line within 2 mm; the drawing pieces go.
pub fn make_pipe(p: &mut Project, sheet: u32, ids: &[u32], kind: crate::model::Kind, created: &mut Vec<u32>) -> Result<(), String> {
    use crate::drawing::Geom;
    let s = p.sheet(sheet).ok_or("That sheet no longer exists.")?;
    let want: HashSet<u32> = ids.iter().copied().collect();
    let used: Vec<u32> = s.drawing.0.shapes.iter().filter(|x| want.contains(&x.id) && s.drawing.0.free(x) && matches!(&x.g, Geom::Line { p: q, closed: false } if q.len() >= 2)).map(|x| x.id).collect();
    let mut pieces: Vec<Vec<Pt>> = s.drawing.0.shapes.iter().filter(|x| used.contains(&x.id)).filter_map(|x| match &x.g { Geom::Line { p: q, .. } => Some(q.clone()), _ => None }).collect();
    if pieces.is_empty() {
        return Err("Pick drawing lines (not text, closed shapes or pictures) to make a pipe of.".into());
    }
    // Chain the pieces that meet end to end.
    let mut chains: Vec<Vec<Pt>> = vec![];
    while let Some(mut c) = pieces.pop() {
        loop {
            let (a, z) = (c[0], c[c.len() - 1]);
            let Some((k, rev, front)) = pieces.iter().enumerate().find_map(|(k, q)| {
                let (qa, qz) = (q[0], q[q.len() - 1]);
                if dist(z, qa) < 0.5 { Some((k, false, false)) } else if dist(z, qz) < 0.5 { Some((k, true, false)) } else if dist(a, qz) < 0.5 { Some((k, false, true)) } else if dist(a, qa) < 0.5 { Some((k, true, true)) } else { None }
            }) else { break };
            let mut q = pieces.remove(k);
            if rev {
                q.reverse();
            }
            if front {
                q.pop();
                q.extend(c);
                c = q;
            } else {
                c.extend(q.into_iter().skip(1));
            }
        }
        chains.push(c);
    }
    let mut made: HashSet<u32> = HashSet::new();
    for c in chains {
        let (a, z) = (c[0], c[c.len() - 1]);
        if dist(a, z) < 0.05 {
            continue;
        }
        let mut o = vec![];
        exec_op(p, Op::AddLine { line: crate::model::Line { sheet, kind, a: End::Free { x: a[0], y: a[1] }, b: End::Free { x: z[0], y: z[1] }, pts: c[1..c.len() - 1].to_vec(), ..Default::default() } }, &mut o)?;
        made.extend(o.iter().copied());
        created.extend(o);
    }
    if made.is_empty() {
        return Err("Those lines go nowhere: nothing to make a pipe of.".into());
    }
    let _ = join_ends_of(p, sheet, 2.0, Some(&made));
    exec_op(p, Op::Delete { ids: used, keep: false }, &mut vec![])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::model::{Line, Sheet};

    /// A made-up shape the converter does not know: a hook and a slash, the same either way only
    /// when turned or mirrored as a whole.
    fn shape(c: Pt, rot: u8, flip: bool) -> Vec<(Vec<Pt>, bool)> {
        let at = |v: Pt| { let q = turn(v, rot, flip); [c[0] + q[0], c[1] + q[1]] };
        vec![(vec![at([-3.0, -2.0]), at([3.0, -2.0]), at([3.0, 2.0])], false), (vec![at([-3.0, 2.0]), at([1.0, -1.0])], false)]
    }

    fn project() -> Doc {
        let mut d = Doc::new(Project::new());
        let mut s = d.p.sheets[0].clone();
        let words = "t 50 48.5 2.5 HV-1; t 100 47 2.5 HV-2";
        let mut u = Underlay { name: "old.pdf".into(), draw: std::sync::Arc::new(format!("{}data:image/png;base64,AAAA\n{words}", crate::model::IMAGE)), w: 420.0, h: 297.0, k: 1.0, show: true, total: 500.0, ..Default::default() };
        u.rev = Underlay::fingerprint(&u.draw);
        let mut rest = shape([50.0, 50.0], 0, false);
        rest.extend(shape([100.0, 50.0], 1, false));
        rest.extend(shape([150.0, 50.0], 0, true));
        // Something else, not like it.
        rest.push((vec![[200.0, 50.0], [206.0, 50.0], [206.0, 54.0]], false));
        set_rest(&mut u, &rest);
        s.underlay = Some(u);
        d.apply(Op::SetSheet { sheet: s }).unwrap();
        d
    }

    #[test]
    fn a_box_becomes_a_symbol_and_every_one_like_it() {
        let mut d = project();
        let sid = d.p.sheets[0].id;
        // A pipe ending in the box.
        d.apply(Op::AddLine { line: Line { sheet: sid, a: End::Free { x: 20.0, y: 50.0 }, b: End::Free { x: 46.5, y: 50.0 }, ..Line::default() } }).unwrap();
        let before = d.p.sheets[0].underlay.as_ref().unwrap().rest_len;
        assert!(before > 50.0);
        let made = d.apply(Op::BoxToSymbol { sheet: sid, b: [46.0, 47.0, 54.0, 53.0], sym: "check".into(), all: true }).unwrap();
        let items: Vec<Item> = d.p.items.iter().filter(|i| i.sym == "check").cloned().collect();
        assert_eq!(items.len(), 3, "taught, turned and mirrored: {items:?} {made:?}");
        let at = |x: f64| items.iter().find(|i| (i.x - x).abs() < 0.01 && (i.y - 50.0).abs() < 0.01).cloned().unwrap();
        assert_eq!((at(50.0).rot, at(50.0).flip), (0, false));
        assert_eq!((at(100.0).rot, at(100.0).flip), (1, false));
        assert_eq!((at(150.0).rot, at(150.0).flip), (0, true));
        // Tagged from the words in each box; the third has none (a tag of its own).
        assert_eq!(d.p.tag_of(&at(50.0)), "HV-1");
        assert_eq!(d.p.tag_of(&at(100.0)), "HV-2");
        // The pipe's end is on the valve now.
        assert!(d.p.lines.iter().any(|l| matches!(l.b, End::Port { item, .. } if item == at(50.0).id)));
        // What they were drawn with is no longer left to convert; the other shape is.
        let u = d.p.sheets[0].underlay.as_ref().unwrap();
        assert!(u.rest_len < 15.0 && u.rest_len > 5.0, "{}", u.rest_len);
        assert!(rest_svg(u).contains("200,50") && !rest_svg(u).contains("53,48"));
        // One undo takes all three back.
        d.undo();
        assert!(!d.p.items.iter().any(|i| i.sym == "check") && d.p.sheets[0].underlay.as_ref().unwrap().rest_len == before);
        // Only the one taught, without "all".
        d.apply(Op::BoxToSymbol { sheet: sid, b: [46.0, 47.0, 54.0, 53.0], sym: "check".into(), all: false }).unwrap();
        assert_eq!(d.p.items.iter().filter(|i| i.sym == "check").count(), 1);
        // A box that is no box, or no symbol: refused.
        assert!(d.apply(Op::BoxToSymbol { sheet: sid, b: [10.0, 10.0, 10.2, 10.2], sym: "check".into(), all: false }).is_err());
        assert!(d.apply(Op::BoxToSymbol { sheet: sid, b: [10.0, 10.0, 20.0, 20.0], sym: "nothing".into(), all: false }).is_err());
    }

    #[test]
    fn what_is_left_is_saved_with_the_project() {
        let d = project();
        let path = std::env::temp_dir().join(format!("ds-rest-{}.dschema", std::process::id()));
        crate::file::write(&path, &d.p, &[]).unwrap();
        let (q, _, w) = crate::file::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(w.is_empty(), "{w:?}");
        let (a, b) = (d.p.sheets[0].underlay.as_ref().unwrap(), q.sheets[0].underlay.as_ref().unwrap());
        assert_eq!((a.rest.as_str(), &a.rest_rev, a.rest_len, a.total), (b.rest.as_str(), &b.rest_rev, b.rest_len, b.total));
    }

    #[test]
    fn drawing_lines_become_a_pipe() {
        use crate::drawing::{Drawing, DrawingRef, Geom, Shape, Style};
        let mut d = Doc::new(Project::new());
        let sid = d.p.sheets[0].id;
        let v = d.apply(Op::AddItem { item: Item { sheet: sid, sym: "gate".into(), x: 100.0, y: 100.0, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
        let gp = port_pos(d.p.item(v).unwrap(), 0).unwrap().0;
        // Two drawing lines meeting end to end, ending 1 mm from the valve; a text beside them.
        let mut dr = Drawing::default();
        let l = dr.layer(crate::drawing::LINES);
        let mut sheet = d.p.sheets[0].clone();
        dr.shapes = vec![
            Shape { id: 9001, layer: l, g: Geom::Line { p: vec![[20.0, 60.0], [gp[0] - 30.0, 60.0]], closed: false }, s: Style::default() },
            Shape { id: 9002, layer: l, g: Geom::Line { p: vec![[gp[0] - 30.0, 60.0], [gp[0] - 30.0, gp[1]], [gp[0] - 1.0, gp[1]]], closed: false }, s: Style::default() },
            Shape { id: 9003, layer: l, g: Geom::Text { p: [20.0, 50.0], h: 2.5, s: "NOTE".into(), rot: 0.0 }, s: Style::default() },
        ];
        sheet.drawing = DrawingRef(std::sync::Arc::new(dr));
        sheet.drawing_rev = "r1".into();
        d.apply(Op::SetSheet { sheet }).unwrap();
        d.p.next = d.p.next.max(10_000);
        let made = d.apply(Op::MakePipe { sheet: sid, ids: vec![9001, 9002, 9003], kind: crate::model::Kind::Major }).unwrap();
        let ln = d.p.lines.iter().find(|l| made.contains(&l.id)).cloned().unwrap();
        assert_eq!(d.p.lines.iter().filter(|l| made.contains(&l.id)).count(), 1, "one line of the two pieces");
        assert_eq!(ln.pts.len(), 2, "its corners kept");
        assert!([&ln.a, &ln.b].iter().any(|e| **e == End::Port { item: v, port: 0 }), "joined to the valve");
        // The lines it was made of are gone; the text was not a line and stays.
        let left: Vec<u32> = d.p.sheets[0].drawing.0.shapes.iter().map(|x| x.id).collect();
        assert_eq!(left, vec![9003]);
        assert!(d.apply(Op::MakePipe { sheet: sid, ids: vec![9003], kind: crate::model::Kind::Major }).is_err(), "a text is no pipe");
        d.undo();
        assert_eq!(d.p.sheets[0].drawing.0.shapes.len(), 3);
    }

    #[test]
    fn free_ends_join_and_stubs_go() {
        let mut d = Doc::new(Project::new());
        let sid = d.p.sheets[0].id;
        let add = |d: &mut Doc, a: Pt, b: Pt| d.apply(Op::AddLine { line: Line { sheet: sid, a: End::Free { x: a[0], y: a[1] }, b: End::Free { x: b[0], y: b[1] }, ..Line::default() } }).unwrap()[0];
        let v = d.apply(Op::AddItem { item: Item { sheet: sid, sym: "gate".into(), x: 100.0, y: 100.0, ..Item::default() }, on: None, tag: String::new(), obj: None }).unwrap()[0];
        let gp = port_pos(d.p.item(v).unwrap(), 0).unwrap().0;
        // A pipe stopping 1 mm short of the valve, a branch stopping short of a pipe, one far away.
        let a = add(&mut d, [gp[0] - 40.0, gp[1]], [gp[0] - 1.0, gp[1]]);
        let main = add(&mut d, [20.0, 150.0], [120.0, 150.0]);
        let br = add(&mut d, [60.0, 120.0], [60.0, 148.5]);
        let far = add(&mut d, [200.0, 200.0], [230.0, 200.0]);
        d.apply(Op::JoinEnds { sheet: sid, tol: 2.0 }).unwrap();
        let l = |d: &Doc, id: u32| d.p.line(id).cloned().unwrap();
        assert_eq!(l(&d, a).b, End::Port { item: v, port: 0 });
        assert!(matches!(l(&d, br).b, End::Line { line, .. } if line == main));
        assert!(matches!(l(&d, far).a, End::Free { .. }) && matches!(l(&d, far).b, End::Free { .. }));
        assert!(d.apply(Op::JoinEnds { sheet: sid, tol: 2.0 }).is_err(), "nothing left to join within 2 mm");
        assert!(d.apply(Op::JoinEnds { sheet: sid, tol: 0.0 }).is_err());
        // Stubs: a 2 mm mark goes; a short line something hangs on stays.
        let stub = add(&mut d, [300.0, 50.0], [302.0, 50.0]);
        let short = add(&mut d, [300.0, 80.0], [303.0, 80.0]);
        d.apply(Op::AddLine { line: Line { sheet: sid, a: End::Line { line: short, x: 301.0, y: 80.0 }, b: End::Free { x: 301.0, y: 120.0 }, ..Line::default() } }).unwrap();
        d.apply(Op::RemoveStubs { sheet: sid, len: 4.0 }).unwrap();
        assert!(d.p.line(stub).is_none() && d.p.line(short).is_some() && d.p.line(main).is_some());
        assert!(d.apply(Op::RemoveStubs { sheet: sid, len: 4.0 }).is_err());
        let _ = Sheet::default();
    }
}
