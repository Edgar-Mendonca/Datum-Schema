//! Where converted things came from (0.12.0): every old drawing converted is a source (its name,
//! kind, page count and the SHA-256 of what was read), and every symbol and line the conversion
//! made keeps its evidence: the source, the page, the region on the sheet it was found in, how it
//! was found (a block by its name, a shape drawn as lines, a drawn line) and where its tag came
//! from. Evidence is only ever written by a conversion; editing a symbol never changes it, and
//! deleting one drops it (kept while its sheet is in the bin).

use crate::model::Project;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A file an old drawing was converted from.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Source {
    pub id: u32,
    pub name: String,
    /// DXF, DWG or PDF.
    pub kind: String,
    pub pages: u32,
    /// SHA-256 of the content read (hex): the same file read twice is one source.
    pub sha256: String,
}

/// How one symbol or line was found.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Ev {
    pub source: u32,
    /// The page, from 0 (always 0 for a DXF or DWG).
    pub page: u32,
    /// Where on the sheet, mm: x0, y0, x1, y1 (the old drawing is placed in the same frame).
    pub at: [f64; 4],
    /// How it was found: "block SYM_GATE", "a shape drawn as lines", "a drawn line".
    pub how: String,
    /// Where its tag came from, as read: "attribute TAG = LT-101", "text PT-101 beside it".
    pub tag: String,
    /// Its key for a review's decisions: drawing (or page), block and place (0.12.1).
    pub key: String,
}

/// The most evidence kept: far more than a project holds, few enough to bound a hostile file.
pub const MAX: usize = 1_000_000;

/// SHA-256 of a text, as lowercase hex.
pub fn sha256(text: &str) -> String {
    let d = Sha256::digest(text.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// The source for a file read: the one with the same content if there is one, else a new one.
pub fn source(p: &mut Project, name: &str, kind: &str, pages: u32, text: &str) -> u32 {
    let h = sha256(text);
    if let Some(s) = p.sources.iter().find(|s| s.sha256 == h) {
        return s.id;
    }
    let id = p.sources.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    p.sources.push(Source { id, name: crate::clip(name, 200), kind: kind.into(), pages, sha256: h });
    id
}

/// Records what a conversion found, for the source and page given.
pub fn record(p: &mut Project, source: u32, page: u32, found: &[(u32, Ev)]) {
    for (id, e) in found {
        if p.evidence.len() >= MAX {
            break;
        }
        p.evidence.insert(*id, Ev { source, page, ..e.clone() });
    }
}

/// Keeps evidence sound: only for symbols and lines that are there (or in the bin), with a
/// source that is there, finite regions and clipped words.
pub fn normalize(p: &mut Project) {
    let mut alive: std::collections::HashSet<u32> = p.items.iter().map(|i| i.id).chain(p.lines.iter().map(|l| l.id)).collect();
    for b in &p.bin {
        alive.extend(b.items.iter().map(|i| i.id).chain(b.lines.iter().map(|l| l.id)));
    }
    p.sources.truncate(10_000);
    let sources: std::collections::HashSet<u32> = p.sources.iter().map(|s| s.id).collect();
    p.evidence.retain(|id, e| alive.contains(id) && sources.contains(&e.source) && e.at.iter().all(|x| x.is_finite()));
    for e in p.evidence.values_mut() {
        e.how = crate::clip(&e.how, 200);
        e.tag = crate::clip(&e.tag, 200);
        e.key = crate::clip(&e.key, 400);
    }
    while p.evidence.len() > MAX {
        let k = *p.evidence.keys().next_back().expect("not empty");
        p.evidence.remove(&k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_is_its_content() {
        let mut p = Project::new();
        let a = source(&mut p, "old.dxf", "DXF", 1, "0\nEOF\n");
        let b = source(&mut p, "copy of old.dxf", "DXF", 1, "0\nEOF\n");
        let c = source(&mut p, "other.dxf", "DXF", 1, "0\nSECTION\n0\nEOF\n");
        assert_eq!(a, b, "the same content is one source");
        assert_ne!(a, c);
        assert_eq!(sha256("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", "the published SHA-256 of abc");
    }

    /// Every symbol and line a conversion makes has its evidence (every benchmark case): its
    /// source, page, region and how it was found; it survives saving, and goes with what it was for.
    #[test]
    fn every_converted_thing_has_its_evidence() {
        for (name, _, truth, sheet) in crate::bench::cases() {
            let text = crate::dxf::write(&truth, truth.sheet(sheet).unwrap());
            let mut p = Project::new();
            let scan = crate::convert::scan(&text).unwrap();
            let r = crate::convert::convert_as(&mut p, &text, &format!("{name}.dxf"), &crate::convert::suggested(&scan), None, crate::convert::Look::Drawing, &mut vec![]).unwrap();
            let items: Vec<u32> = p.items.iter().filter(|i| r.sheets.contains(&i.sheet)).map(|i| i.id).collect();
            let lines: Vec<u32> = p.lines.iter().filter(|l| r.sheets.contains(&l.sheet)).map(|l| l.id).collect();
            let missing: Vec<&u32> = items.iter().chain(&lines).filter(|id| !p.evidence.contains_key(id)).collect();
            assert!(missing.is_empty(), "{name}: {} of {} without evidence", missing.len(), items.len() + lines.len());
            assert_eq!(p.sources.len(), 1, "{name}");
            let e = &p.evidence[&items[0]];
            assert!(e.source == p.sources[0].id && e.page == 0 && !e.how.is_empty() && e.at[2] > e.at[0], "{name}: {e:?}");
            if name == "tags" {
                assert!(p.evidence.values().any(|e| e.tag.contains("attribute")), "where the tag came from");
            }
        }
        // Kept through a save; dropped with what it was for.
        let (_, _, truth, sheet) = crate::bench::cases().into_iter().find(|c| c.0 == "tee").unwrap();
        let text = crate::dxf::write(&truth, truth.sheet(sheet).unwrap());
        let mut d = crate::doc::Doc::new(Project::new());
        d.apply(crate::doc::Op::ConvertDxf { text, name: "tee.dxf".into(), map: crate::convert::suggested(&crate::convert::scan(&crate::dxf::write(&truth, truth.sheet(sheet).unwrap())).unwrap()), pages: None, look: crate::convert::Look::Drawing }).unwrap();
        let n = d.p.evidence.len();
        assert!(n > 0);
        let path = std::env::temp_dir().join(format!("datum-ev-{}.dschema", std::process::id()));
        d.save(&path).unwrap();
        let (back, _, w) = crate::file::read(&path).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((back.evidence.clone(), back.sources.clone()), (d.p.evidence.clone(), d.p.sources.clone()));
        let one = d.p.items.iter().find(|i| d.p.evidence.contains_key(&i.id)).unwrap().id;
        d.apply(crate::doc::Op::Delete { ids: vec![one], keep: false }).unwrap();
        assert!(!d.p.evidence.contains_key(&one) && d.p.evidence.len() < n);
    }
}
