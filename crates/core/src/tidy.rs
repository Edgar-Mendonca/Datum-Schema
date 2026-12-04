//! A PDF page's loose lines tidied before they are read as pipes (0.11.11). A drawing printed to
//! PDF loses what its lines were: a dashed signal line is many short strokes, a pipe hopping over
//! another is two pieces and a small arc, the frame, tables and boxed notes are lines like any
//! other. So, after the symbols are recognised:
//! - a hop (a half circle up to 3 mm across between the ends of two pieces of one line) becomes
//!   straight again, so the pieces join;
//! - other small arcs (the scallops of a revision cloud, small marks) are not lines;
//! - short thin strokes in a row with short gaps become one signal line, unless a letter sits in
//!   their gaps ("—E—E—": electrical tracing beside a pipe, which is not a line of its own);
//! - the four lines round a text (a table's cell, a boxed note, the title block, a function
//!   block) are not pipes, unless a symbol sits on or in them (a bypass round a valve's tag);
//! - the page's frame and what lies in its margin are not pipes.

use crate::dxfin::{Dxf, Ent};
use crate::recognise::{arc_fit, dist, straight};
use std::collections::HashMap;
use std::f64::consts::PI;

/// What was tidied.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tidy {
    pub hops: usize,
    pub marks: usize,
    pub signals: usize,
    pub tracing: usize,
    pub boxes: usize,
    pub frame: usize,
}

type Arc = (usize, [f64; 2], [f64; 2], f64, f64);

/// The thin lines of a PDF page (where dashes and tracing are drawn).
fn thin(layer: &str) -> bool {
    layer.to_uppercase().contains("MINOR")
}

/// Tidies a drawing's lines (see the module). `page`: its size in millimetres, for its frame.
pub fn tidy(d: &mut Dxf, page: Option<[f64; 2]>) -> Tidy {
    let mm = if d.mm > 0.0 && d.mm.is_finite() { d.mm } else { 1.0 };
    let n = d.ents.len();
    let mut out = Tidy::default();
    if n == 0 || n > 200_000 {
        return out;
    }
    let m = |p: [f64; 2]| [p[0] * mm, p[1] * mm];
    let layer = |i: usize| d.layers.get(i).map_or("", |s| s.as_str());
    let mut drop = vec![false; n];
    // Dropped as not part of the plant, but part of the page: kept aside for the drawing layer.
    let mut aside = vec![false; n];
    let mut add: Vec<(Ent, String, crate::drawing::Style)> = vec![];
    // Straight pieces and small arcs, in millimetres.
    let mut segs: Vec<(usize, [f64; 2], [f64; 2])> = vec![];
    // (entity, first point, last point, radius, angle round)
    let mut arcs: Vec<Arc> = vec![];
    let mut texts: Vec<([f64; 2], f64, String)> = vec![];
    let mut marks: Vec<[f64; 2]> = vec![];
    for (i, e) in d.ents.iter().enumerate() {
        match e {
            Ent::Poly { pts, closed: false, .. } => {
                let p: Vec<[f64; 2]> = pts.iter().map(|q| m(*q)).collect();
                if let Some((a, b)) = straight(&p) {
                    segs.push((i, a, b));
                } else if p.len() >= 5 {
                    if let Some((_, r, sweep)) = arc_fit(&p).filter(|a| a.1 <= 3.0) {
                        arcs.push((i, p[0], p[p.len() - 1], r, sweep));
                    }
                }
            }
            Ent::Text { p, h, s, anchor, .. } => {
                let (h, w) = (h * mm, 0.6 * h * mm * s.chars().count() as f64);
                let x = match anchor { 1 => 0.0, 2 => -w / 2.0, _ => w / 2.0 };
                texts.push(([p[0] * mm + x, p[1] * mm + 0.35 * h], h, s.trim().to_string()));
            }
            Ent::Insert { p, .. } => marks.push(m(*p)),
            _ => {}
        }
    }
    // Segment ends in a grid of 1 mm cells.
    let key = |p: [f64; 2]| ((p[0]).floor() as i64, (p[1]).floor() as i64);
    let mut ends: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, s) in segs.iter().enumerate() {
        ends.entry(key(s.1)).or_default().push(k);
        ends.entry(key(s.2)).or_default().push(k);
    }
    let near_end = |p: [f64; 2], r: f64| -> Vec<usize> {
        let (x, y) = key(p);
        let c = r.ceil() as i64;
        let mut v: Vec<usize> = (-c..=c).flat_map(|dx| (-c..=c).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy)))).filter_map(|q| ends.get(&q)).flatten().copied().filter(|&k| dist(segs[k].1, p) <= r || dist(segs[k].2, p) <= r).collect();
        v.sort_unstable();
        v.dedup();
        v
    };

    // Hops straightened; other small arcs dropped.
    for &(i, a, b, r, sweep) in &arcs {
        let chord = dist(a, b);
        let half = (sweep - PI).abs() < 0.25 * PI && (chord - 2.0 * r).abs() < 0.25 * r;
        let u = [(b[0] - a[0]) / chord.max(1e-9), (b[1] - a[1]) / chord.max(1e-9)];
        // A piece of line ending at each end of the arc, in line with its chord.
        let along = |p: [f64; 2]| near_end(p, 0.4).into_iter().find(|&k| { let (_, s0, s1) = segs[k]; let v = [s1[0] - s0[0], s1[1] - s0[1]]; let l = v[0].hypot(v[1]); l > 0.5 && (v[0] * u[1] - v[1] * u[0]).abs() < 0.08 * l });
        drop[i] = true;
        match (half, along(a), along(b)) {
            (true, Some(k), Some(_)) => {
                out.hops += 1;
                let l = layer(segs[k].0).to_string();
                add.push((Ent::Poly { pts: vec![[a[0] / mm, a[1] / mm], [b[0] / mm, b[1] / mm]], closed: false, fill: false }, l, d.style(segs[k].0)));
            }
            _ => {
                out.marks += 1;
                aside[i] = true;
            }
        }
    }

    // Strokes in a row: dashes (a signal line) or tracing (letters in the gaps).
    {
        let len = |k: usize| dist(segs[k].1, segs[k].2);
        let cand: Vec<bool> = (0..segs.len()).map(|k| thin(layer(segs[k].0)) && (0.5..=30.0).contains(&len(k))).collect();
        // The next stroke on from an end, in line, after a gap of up to 4 mm.
        let next = |k: usize, from: [f64; 2], away: [f64; 2]| -> Option<(usize, [f64; 2], [f64; 2])> {
            let ux = [away[0] - from[0], away[1] - from[1]];
            let l = ux[0].hypot(ux[1]).max(1e-9);
            let u = [ux[0] / l, ux[1] / l];
            near_end(away, 4.0).into_iter().filter(|&q| q != k && cand[q]).find_map(|q| {
                let (_, a, b) = segs[q];
                let (s, e) = if dist(a, away) < dist(b, away) { (a, b) } else { (b, a) };
                let g = [s[0] - away[0], s[1] - away[1]];
                let gap = g[0] * u[0] + g[1] * u[1];
                let off = (g[0] * u[1] - g[1] * u[0]).abs();
                let v = [e[0] - s[0], e[1] - s[1]];
                let vl = v[0].hypot(v[1]).max(1e-9);
                ((0.3..=4.0).contains(&gap) && off < 0.25 && (v[0] * u[0] + v[1] * u[1]) / vl > 0.995).then_some((q, s, e))
            })
        };
        let mut seen = vec![false; segs.len()];
        for k in 0..segs.len() {
            if seen[k] || !cand[k] || drop[segs[k].0] {
                continue;
            }
            // Walk both ways from this stroke.
            let (_, a, b) = segs[k];
            let mut run = vec![(k, a, b)];
            let mut gaps: Vec<([f64; 2], [f64; 2])> = vec![];
            seen[k] = true;
            for dir in 0..2 {
                let (mut from, mut tip) = if dir == 0 { (a, b) } else { (b, a) };
                let mut cur = k;
                while let Some((q, s, e)) = next(cur, from, tip) {
                    if seen[q] {
                        break;
                    }
                    seen[q] = true;
                    gaps.push((tip, s));
                    run.push((q, s, e));
                    (from, tip, cur) = (s, e, q);
                }
            }
            let short_text = |p: [f64; 2]| texts.iter().any(|t| t.2.chars().count() <= 2 && t.1 <= 3.0 && t.2.chars().all(|c| c.is_ascii_alphabetic()) && dist(t.0, p) < 1.0 + 0.5 * t.1);
            let traced = gaps.iter().any(|(p, q)| short_text([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]));
            if traced {
                out.tracing += 1;
                run.iter().for_each(|(q, _, _)| { drop[segs[*q].0] = true; aside[segs[*q].0] = true; });
                continue;
            }
            let mut lens: Vec<f64> = run.iter().map(|(q, _, _)| len(*q)).collect();
            lens.sort_by(|x, y| x.total_cmp(y));
            if run.len() >= 3 && lens[lens.len() / 2] <= 6.0 {
                // One line from end to end, along its direction.
                let u = [b[0] - a[0], b[1] - a[1]];
                let t = |p: [f64; 2]| p[0] * u[0] + p[1] * u[1];
                let pts: Vec<[f64; 2]> = run.iter().flat_map(|(_, s, e)| [*s, *e]).collect();
                let lo = pts.iter().copied().min_by(|x, y| t(*x).total_cmp(&t(*y))).unwrap_or(a);
                let hi = pts.iter().copied().max_by(|x, y| t(*x).total_cmp(&t(*y))).unwrap_or(b);
                run.iter().for_each(|(q, _, _)| drop[segs[*q].0] = true);
                add.push((Ent::Poly { pts: vec![[lo[0] / mm, lo[1] / mm], [hi[0] / mm, hi[1] / mm]], closed: false, fill: false }, "PDF SIG".into(), d.style(segs[run[0].0].0)));
                out.signals += 1;
            }
        }
    }

    // The four lines round a text.
    {
        let horiz: Vec<usize> = (0..segs.len()).filter(|&k| (segs[k].1[1] - segs[k].2[1]).abs() < 0.1 && !drop[segs[k].0]).collect();
        let vert: Vec<usize> = (0..segs.len()).filter(|&k| (segs[k].1[0] - segs[k].2[0]).abs() < 0.1 && !drop[segs[k].0]).collect();
        let span = |a: f64, b: f64| (a.min(b), a.max(b));
        let mut boxed = vec![false; segs.len()];
        for (c, _, s) in &texts {
            if s.is_empty() {
                continue;
            }
            let pick = |set: &[usize], up: bool, h: bool| -> Option<usize> {
                set.iter().copied().filter(|&k| {
                    let (_, a, b) = segs[k];
                    let (lo, hi) = if h { span(a[0], b[0]) } else { span(a[1], b[1]) };
                    let at = if h { c[0] } else { c[1] };
                    let off = if h { a[1] - c[1] } else { a[0] - c[0] };
                    lo <= at && at <= hi && if up { off > 0.0 && off < 80.0 } else { off < 0.0 && off > -80.0 }
                }).min_by(|x, y| { let o = |k: usize| if h { (segs[k].1[1] - c[1]).abs() } else { (segs[k].1[0] - c[0]).abs() }; o(*x).total_cmp(&o(*y)) })
            };
            let (Some(t), Some(bo), Some(l), Some(r)) = (pick(&horiz, true, true), pick(&horiz, false, true), pick(&vert, false, false), pick(&vert, true, false)) else { continue };
            let (xl, xr, yb, yt) = (segs[l].1[0], segs[r].1[0], segs[bo].1[1], segs[t].1[1]);
            let covers = |k: usize, h: bool, lo: f64, hi: f64| { let (a, b) = if h { span(segs[k].1[0], segs[k].2[0]) } else { span(segs[k].1[1], segs[k].2[1]) }; a <= lo + 0.5 && b >= hi - 0.5 };
            if !(covers(t, true, xl, xr) && covers(bo, true, xl, xr) && covers(l, false, yb, yt) && covers(r, false, yb, yt)) {
                continue;
            }
            // A symbol on it or in it: a pipe round something, not a box.
            if marks.iter().any(|p| p[0] > xl - 3.0 && p[0] < xr + 3.0 && p[1] > yb - 3.0 && p[1] < yt + 3.0) {
                continue;
            }
            for k in [t, bo, l, r] {
                boxed[k] = true;
            }
        }
        for (k, b) in boxed.iter().enumerate() {
            if *b && !drop[segs[k].0] {
                drop[segs[k].0] = true;
                aside[segs[k].0] = true;
                out.boxes += 1;
            }
        }
    }

    // The frame: lines in the page's margin, and long lines along its edges.
    if let Some([w, h]) = page {
        for &(i, a, b) in &segs {
            if drop[i] {
                continue;
            }
            let edge = |p: [f64; 2], r: f64| p[0] < r || p[0] > w - r || p[1] < r || p[1] > h - r;
            let l = dist(a, b);
            let along = (l > 0.5 * w || l > 0.5 * h) && ((a[0] - b[0]).abs() < 0.1 || (a[1] - b[1]).abs() < 0.1) && edge(a, 30.0) && edge(b, 30.0) && edge([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], 30.0);
            if (edge(a, 12.0) && edge(b, 12.0) && dist(a, b) < 25.0) || along {
                drop[i] = true;
                aside[i] = true;
                out.frame += 1;
            }
        }
    }

    let mut ents = vec![];
    let mut layers = vec![];
    let mut styles = vec![];
    let had = !d.styles.is_empty();
    for (i, e) in std::mem::take(&mut d.ents).into_iter().enumerate() {
        let (l, st) = (d.layers.get(i).cloned().unwrap_or_default(), d.style(i));
        if !drop[i] {
            ents.push(e);
            layers.push(l);
            styles.push(st);
        } else if aside[i] {
            d.aside.push((e, l, st));
        }
    }
    for (e, l, st) in add {
        ents.push(e);
        layers.push(l);
        styles.push(st);
    }
    d.ents = ents;
    d.layers = layers;
    d.styles = if had { styles } else { vec![] };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(a: [f64; 2], b: [f64; 2]) -> Ent {
        Ent::Poly { pts: vec![a, b], closed: false, fill: false }
    }

    fn text(p: [f64; 2], s: &str, h: f64) -> Ent {
        Ent::Text { p, h, s: s.into(), rot: 0.0, anchor: 1 }
    }

    fn polys(d: &Dxf, layer: &str) -> Vec<Vec<[f64; 2]>> {
        d.ents.iter().zip(&d.layers).filter_map(|(e, l)| match e { Ent::Poly { pts, .. } if l == layer => Some(pts.clone()), _ => None }).collect()
    }

    #[test]
    fn a_pdf_pages_lines_are_tidied() {
        let mut ents: Vec<(Ent, &str)> = vec![];
        // A pipe hopping over another: two pieces and a half circle 3 mm across.
        ents.push((seg([20.0, 100.0], [48.5, 100.0]), "PDF"));
        ents.push((seg([51.5, 100.0], [80.0, 100.0]), "PDF"));
        ents.push((Ent::Poly { pts: (0..=12).map(|k| { let a = std::f64::consts::PI * (1.0 - k as f64 / 12.0); [50.0 + 1.5 * a.cos(), 100.0 + 1.5 * a.sin()] }).collect(), closed: false, fill: false }, "PDF MINOR"));
        // A cloud's scallops: small arcs with no line at their ends.
        for k in 0..4 {
            let x = 100.0 + 3.0 * k as f64;
            ents.push((Ent::Poly { pts: (0..=12).map(|j| { let a = std::f64::consts::PI * (1.0 - j as f64 / 12.0); [x + 1.5 * a.cos(), 150.0 + 1.5 * a.sin()] }).collect(), closed: false, fill: false }, "PDF MINOR"));
        }
        // A dashed signal line: 2 mm strokes, 1.3 mm gaps.
        for k in 0..8 {
            let y = 120.0 + 3.3 * k as f64;
            ents.push((seg([60.0, y], [60.0, y + 2.0]), "PDF MINOR"));
        }
        // Electrical tracing beside a pipe: strokes with an E in each gap.
        for k in 0..3 {
            let x = 20.0 + 10.0 * k as f64;
            ents.push((seg([x, 101.3], [x + 7.0, 101.3]), "PDF MINOR"));
            ents.push((text([x + 8.5, 101.3], "E", 2.1), "PDF TEXT"));
        }
        // A boxed note, and a bypass round a valve's tag (a valve on it): only the note's box goes.
        ents.extend([(seg([150.0, 20.0], [190.0, 20.0]), "PDF"), (seg([150.0, 30.0], [190.0, 30.0]), "PDF"), (seg([150.0, 20.0], [150.0, 30.0]), "PDF"), (seg([190.0, 20.0], [190.0, 30.0]), "PDF")]);
        ents.push((text([170.0, 25.0], "NOTE 4", 3.0), "PDF TEXT"));
        ents.extend([(seg([100.0, 20.0], [140.0, 20.0]), "PDF"), (seg([100.0, 32.0], [140.0, 32.0]), "PDF"), (seg([100.0, 20.0], [100.0, 32.0]), "PDF"), (seg([140.0, 20.0], [140.0, 32.0]), "PDF")]);
        ents.push((text([120.0, 26.0], "HV-12", 3.0), "PDF TEXT"));
        ents.push((Ent::Insert { name: "~ball".into(), p: [120.0, 32.0], sx: 1.0, sy: 1.0, rot: 0.0, attribs: vec![] }, "SHAPES"));
        // The frame: a zone tick in the margin and a long line along the edge.
        ents.push((seg([100.0, 2.0], [100.0, 8.0]), "PDF"));
        ents.push((seg([10.0, 10.0], [410.0, 10.0]), "PDF"));
        let (ents, layers): (Vec<Ent>, Vec<String>) = ents.into_iter().map(|(e, l)| (e, l.to_string())).unzip();
        let mut d = Dxf { mm: 1.0, ents, layers, ..Dxf::default() };
        let t = tidy(&mut d, Some([420.0, 297.0]));
        assert_eq!((t.hops, t.marks, t.signals, t.tracing), (1, 4, 1, 1), "{t:?}");
        assert_eq!(t.boxes, 4, "{t:?}");
        assert_eq!(t.frame, 2, "{t:?}");
        // The hop is now a straight piece between the two, on the pipe's layer.
        let pipe = polys(&d, "PDF");
        assert!(pipe.iter().any(|p| p.len() == 2 && (p[0][0] - 48.5).abs() < 1e-9 && (p[1][0] - 51.5).abs() < 1e-9), "{pipe:?}");
        // The dashes are one signal line from end to end.
        assert_eq!(polys(&d, "PDF SIG"), vec![vec![[60.0, 120.0], [60.0, 120.0 + 3.3 * 7.0 + 2.0]]]);
        assert!(polys(&d, "PDF MINOR").is_empty(), "tracing, scallops and dashes all gone");
        // The bypass stays; the note's box and the frame do not.
        assert!(pipe.iter().any(|p| p[0] == [100.0, 32.0]) && !pipe.iter().any(|p| p[0] == [150.0, 30.0]) && !pipe.iter().any(|p| p[0] == [10.0, 10.0]));
        assert_eq!(d.ents.len(), d.layers.len());
        // Nothing to do, nothing done.
        let mut e = Dxf::default();
        assert_eq!(tidy(&mut e, None), Tidy::default());
    }
}
