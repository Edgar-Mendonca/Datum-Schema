//! A DXF or DWG as the pieces Datum Schema draws, in JSON (drawing units, y up): for
//! `scripts/dxf_render_check.py`, which compares them with another renderer's.
use datum_core::cad::{self, HAl, PG};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1) else {
        eprintln!("usage: cadjson drawing.dxf");
        std::process::exit(2);
    };
    let bytes = std::fs::read(path).expect("read");
    let text = datum_core::dxfin::source_checked(&bytes).expect("source");
    let c = cad::read(&text).expect("read");
    let mm = c.mm;
    let pt = |p: &[f64; 2]| serde_json::json!([p[0] / mm, -p[1] / mm]);
    let out: Vec<serde_json::Value> = cad::explode(&c, false)
        .iter()
        .map(|p| {
            let col = format!("#{:06x}", p.rgb);
            match &p.g {
                PG::Line { pts, closed } => serde_json::json!({"k": "line", "c": col, "dash": !p.dash.is_empty(), "closed": closed, "w": p.w / mm, "p": pts.iter().map(pt).collect::<Vec<_>>()}),
                PG::Fill { rings, paper } => serde_json::json!({"k": "fill", "c": col, "paper": paper, "rings": rings.iter().map(|r| r.iter().map(pt).collect::<Vec<_>>()).collect::<Vec<_>>()}),
                PG::Circle { c: cc, r } => serde_json::json!({"k": "circle", "c": col, "dash": !p.dash.is_empty(), "o": pt(cc), "r": r / mm}),
                PG::Arc { c: cc, r, a0, a1 } => serde_json::json!({"k": "arc", "c": col, "dash": !p.dash.is_empty(), "o": pt(cc), "r": r / mm, "a0": -a1, "a1": -a0}),
                PG::Text { p: tp, h, s, rot, al, .. } => serde_json::json!({"k": "text", "c": col, "p": pt(tp), "h": h / mm, "s": s, "rot": -rot, "al": match al { HAl::Left => 0, HAl::Center => 1, HAl::Right => 2 }}),
            }
        })
        .collect();
    println!("{}", serde_json::to_string(&out).unwrap());
}
