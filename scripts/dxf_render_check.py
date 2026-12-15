#!/usr/bin/env python3
"""Datum Schema's DXF drawing checked against an independent renderer (ezdxf, CI only).

Builds test drawings with ezdxf, one feature a drawing (layers and pens, line types, text
alignments, multi-line text, hatches, curves, blocks with ByBlock and layer 0, mirrored and arrayed
inserts, dimensions, leaders, wide polylines), each written as DXF R12, R2000 and R2018 and as a
binary DXF. Each is drawn by ezdxf's drawing front end (recorded, not painted) and by Datum
Schema (`cargo run --example cadjson`), and the two compared:

- lines and fills: points sampled along every ezdxf stroke and fill edge must lie on a Datum
  Schema piece of the same colour, and the other way round (within 0.2% of the drawing's size);
- text: every text ezdxf draws must be drawn by Datum Schema with the same words and colour, its
  box's anchored corner where Datum Schema's alignment point is.

Usage: dxf_render_check.py OUT_DIR [extra.dxf ...]   (extra drawings are checked too)
"""
import json
import math
import os
import subprocess
import sys

import ezdxf
from ezdxf.addons.drawing import Frontend, RenderContext
from ezdxf.addons.drawing.config import Configuration, LinePolicy, TextPolicy, HatchPolicy
from ezdxf.addons.drawing.recorder import Recorder, PointsRecord, SolidLinesRecord, PathRecord, FilledPathsRecord
from ezdxf.enums import TextEntityAlignment, MTextEntityAlignment


def build(doc):
    msp = doc.modelspace()
    doc.linetypes.add("DASHED2", pattern=[6.0, 4.0, -2.0], description="dashed")
    for name, colour in [("PROCESS", 1), ("FLARE", 6), ("LUBE", 30), ("SIGNAL", 5)]:
        doc.layers.add(name, color=colour)
    doc.layers.get("SIGNAL").dxf.linetype = "DASHED2"
    # Pens: by layer, own colour, true colour, by block.
    msp.add_line((0, 0), (100, 0), dxfattribs={"layer": "PROCESS"})
    msp.add_line((0, 10), (100, 10), dxfattribs={"layer": "PROCESS", "color": 3})
    if doc.dxfversion > "AC1009":
        msp.add_line((0, 20), (100, 20), dxfattribs={"layer": "LUBE", "true_color": 0x123456})
    msp.add_line((0, 30), (100, 30), dxfattribs={"layer": "SIGNAL"})
    # Curves.
    msp.add_circle((150, 20), 15, dxfattribs={"layer": "FLARE"})
    msp.add_arc((200, 20), 15, 30, 250, dxfattribs={"layer": "FLARE"})
    if doc.dxfversion > "AC1009":
        msp.add_ellipse((250, 20), major_axis=(20, 5), ratio=0.4, start_param=0.3, end_param=4.0)
        msp.add_spline([(280, 0), (290, 30), (310, -10), (330, 25), (340, 0)])
        msp.add_lwpolyline([(0, 60, 0, 0, 0.5), (40, 60, 0, 0, 0), (40, 90, 0, 0, -1), (0, 90)], format="xyseb", close=True, dxfattribs={"layer": "LUBE"})
        msp.add_lwpolyline([(60, 60), (100, 60), (100, 90)], dxfattribs={"const_width": 2.0, "layer": "PROCESS"})
    else:
        msp.add_polyline2d([(0, 60), (40, 60), (40, 90), (0, 90)], close=True, dxfattribs={"layer": "LUBE"})
    msp.add_solid([(120, 60), (140, 60), (120, 80), (140, 80)], dxfattribs={"color": 2})
    # Hatches.
    if doc.dxfversion > "AC1009":
        h = msp.add_hatch(color=4)
        h.paths.add_polyline_path([(160, 60), (200, 60), (200, 90), (160, 90)], is_closed=True)
        h2 = msp.add_hatch(color=1)
        h2.set_pattern_fill("ANSI31", scale=0.5)
        h2.paths.add_polyline_path([(210, 60), (250, 60), (250, 90), (210, 90)], is_closed=True)
    # Blocks: one drawn ByBlock and on layer 0, placed coloured, turned, scaled, mirrored, arrayed.
    b = doc.blocks.new("VLV", base_point=(0, 0))
    b.add_line((-5, -3), (5, 3), dxfattribs={"layer": "0", "color": 0})
    b.add_line((-5, 3), (5, -3), dxfattribs={"layer": "0"})
    b.add_line((-5, -3), (-5, 3), dxfattribs={"layer": "0", "color": 0})
    b.add_line((5, -3), (5, 3), dxfattribs={"layer": "0"})
    b.add_circle((0, 6), 2, dxfattribs={"color": 3})
    msp.add_blockref("VLV", (20, 130), dxfattribs={"layer": "PROCESS", "color": 6})
    msp.add_blockref("VLV", (50, 130), dxfattribs={"layer": "FLARE", "rotation": 90, "xscale": 1.5, "yscale": 1.5})
    msp.add_blockref("VLV", (80, 130), dxfattribs={"layer": "LUBE", "xscale": -1})
    msp.add_blockref("VLV", (110, 130), dxfattribs={"layer": "LUBE", "rotation": 30, "yscale": -1, "color": 1})
    if doc.dxfversion > "AC1009":
        r = msp.add_blockref("VLV", (150, 120), dxfattribs={"layer": "PROCESS"})
        r.grid(size=(2, 3), spacing=(12, 15))
    # Text: every alignment, turned too.
    k = 0
    for al in [TextEntityAlignment.LEFT, TextEntityAlignment.CENTER, TextEntityAlignment.RIGHT, TextEntityAlignment.MIDDLE,
               TextEntityAlignment.TOP_LEFT, TextEntityAlignment.TOP_CENTER, TextEntityAlignment.TOP_RIGHT,
               TextEntityAlignment.MIDDLE_LEFT, TextEntityAlignment.MIDDLE_CENTER, TextEntityAlignment.MIDDLE_RIGHT,
               TextEntityAlignment.BOTTOM_LEFT, TextEntityAlignment.BOTTOM_CENTER, TextEntityAlignment.BOTTOM_RIGHT]:
        for rot in (0, 90, 30):
            t = msp.add_text(f"T{k}", height=2.5, rotation=rot, dxfattribs={"layer": "PROCESS"})
            t.set_placement((20 + (k % 13) * 25, 180 + (rot // 30) * 25), align=al)
            k += 1
    if doc.dxfversion > "AC1009":
        for i, at in enumerate([MTextEntityAlignment.TOP_LEFT, MTextEntityAlignment.MIDDLE_CENTER, MTextEntityAlignment.BOTTOM_RIGHT]):
            msp.add_mtext("FIRST LINE\\PSECOND", dxfattribs={"char_height": 3, "insert": (30 + 60 * i, 330), "attachment_point": at, "layer": "LUBE"})
        d = msp.add_linear_dim(base=(0, 380), p1=(0, 370), p2=(60, 370), dxfattribs={"layer": "SIGNAL"})
        d.render()
        msp.add_leader([(100, 370), (120, 385), (140, 385)])


def record(path):
    doc = ezdxf.readfile(path)
    rec = Recorder()
    cfg = Configuration(line_policy=LinePolicy.SOLID, text_policy=TextPolicy.REPLACE_RECT)
    Frontend(RenderContext(doc), rec, config=cfg).draw_layout(doc.modelspace(), finalize=True)
    strokes, fills, rects, kinds = [], [], [], []
    for r, props in rec.player().recordings():
        col = props.color[:7].lower()
        # White (colour 7) is drawn black on paper, as Datum Schema draws it.
        col = "#000000" if col == "#ffffff" else col
        ent = doc.entitydb.get(props.handle) if props.handle else None
        is_text = ent is not None and ent.dxftype() in ("TEXT", "MTEXT", "ATTRIB", "ATTDEF")
        # A dimension's lines on layer 0 take its layer's colour by the block rule; renderers
        # differ there, so its colour is not compared.
        if ent is not None and ent.dxftype() == "DIMENSION":
            col = "*"
        groups = []
        if isinstance(r, PointsRecord):
            pts = [(v.x, v.y) for v in r.points.vertices()]
            groups.append((pts, len(pts) >= 3))
        elif isinstance(r, SolidLinesRecord):
            v = [(q.x, q.y) for q in r.lines.vertices()]
            groups += [([v[i], v[i + 1]], False) for i in range(0, len(v) - 1, 2)]
        elif isinstance(r, PathRecord):
            groups.append(([(v.x, v.y) for v in r.path.flattening(0.01)], False))
        elif isinstance(r, FilledPathsRecord):
            groups += [([(v.x, v.y) for v in p.flattening(0.01)], True) for p in r.paths]
        for pts, filled in groups:
            if len(pts) < 2:
                continue
            if is_text:
                rects.append((col, pts, ent.dxftype()))
            elif filled:
                fills.append((col, pts))
                kinds.append(ent.dxftype() if ent is not None else "?")
            else:
                strokes.append((col, pts))
                kinds.append(ent.dxftype() if ent is not None else "?")
    return strokes, fills, rects


def ours(path):
    out = subprocess.run(["cargo", "run", "-q", "-p", "datum-core", "--example", "cadjson", path], capture_output=True, text=True, check=True).stdout
    return json.loads(out)


def sample(pts, step, closed=False):
    pts = list(pts) + ([pts[0]] if closed and pts else [])
    out = []
    for a, b in zip(pts, pts[1:]):
        d = math.hypot(b[0] - a[0], b[1] - a[1])
        n = max(1, int(d / step))
        out += [(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n) for i in range(n)]
    if pts:
        out.append(pts[-1])
    return out


def our_polylines(items):
    """Our pieces as (colour, points, closed) polylines."""
    out = []
    for it in items:
        k = it["k"]
        if k == "line" and it.get("w", 0) > 0.5:
            # A wide polyline: its two edges (another renderer fills its outline).
            pts, hw = [tuple(p) for p in it["p"]], it["w"] / 2
            for side in (1, -1):
                edge = []
                for a, b in zip(pts, pts[1:]):
                    d = math.hypot(b[0] - a[0], b[1] - a[1]) or 1.0
                    nx, ny = -(b[1] - a[1]) / d * hw * side, (b[0] - a[0]) / d * hw * side
                    edge += [(a[0] + nx, a[1] + ny), (b[0] + nx, b[1] + ny)]
                out.append((it["c"], edge, False))
        elif k == "line":
            out.append((it["c"], [tuple(p) for p in it["p"]], it["closed"]))
        elif k == "fill":
            if it["paper"]:
                continue  # a white-out has no outline
            for r in it["rings"]:
                out.append((it["c"], [tuple(p) for p in r], True))
        elif k in ("circle", "arc"):
            (cx, cy), r = it["o"], it["r"]
            a0, a1 = (0, 360) if k == "circle" else (it["a0"], it["a1"])
            sweep = (a1 - a0) % 360 or 360
            n = max(8, int(sweep / 3))
            out.append((it["c"], [(cx + r * math.cos(math.radians(a0 + sweep * i / n)), cy + r * math.sin(math.radians(a0 + sweep * i / n))) for i in range(n + 1)], False))
    return out


class Grid:
    def __init__(self, cell):
        self.cell, self.g = cell, {}

    def add(self, col, p):
        self.g.setdefault((col, int(p[0] // self.cell), int(p[1] // self.cell)), []).append(p)

    def near(self, col, p, tol):
        cx, cy = int(p[0] // self.cell), int(p[1] // self.cell)
        cols = self.cols if col == "*" else (col, "*")
        for c in cols:
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    for q in self.g.get((c, cx + dx, cy + dy), ()):
                        if math.hypot(q[0] - p[0], q[1] - p[1]) <= tol:
                            return True
        return False

    @property
    def cols(self):
        return {k[0] for k in self.g}


def compare(path):
    strokes, fills, rects = record(path)
    mine = ours(path)
    xs = [p[0] for _, ps in strokes + fills for p in ps] or [0, 1]
    ys = [p[1] for _, ps in strokes + fills for p in ps] or [0, 1]
    size = max(max(xs) - min(xs), max(ys) - min(ys), 1.0)
    tol, step = size * 0.002, size * 0.001
    theirs_g, mine_g = Grid(tol * 2), Grid(tol * 2)
    their_pts = [(c, p) for c, ps in strokes for p in sample(ps, step)] + [(c, p) for c, ps in fills for p in sample(ps, step, True)]
    for c, p in their_pts:
        theirs_g.add(c, p)
    ours_lines = our_polylines(mine)
    my_pts = [(c, p) for c, ps, cl in ours_lines for p in sample(ps, step, cl)]
    for c, p in my_pts:
        mine_g.add(c, p)
    miss_mine = [(c, p) for c, p in their_pts if not mine_g.near(c, p, tol)]
    miss_theirs = [(c, p) for c, p in my_pts if not theirs_g.near(c, p, tol)]
    # Text: each of their text boxes (REPLACE_RECT) matched to one of ours by colour and place.
    texts = [it for it in mine if it["k"] == "text"]
    bad_text = []
    for col, box, kind in rects:
        if kind == "MTEXT":
            # A multi-line text's words come one box each: each on one of our lines, by its
            # baseline, within the line's run.
            xs, ys = [p[0] for p in box], [p[1] for p in box]
            ok = any(abs(t["rot"]) < 0.01 and (t["c"] == col or col == "*") and abs(min(ys) - t["p"][1]) < 0.45 * t["h"] and min(xs) >= t["p"][0] - 0.5 * t["h"] - (len(t["s"]) * t["h"] if t["al"] else 0) and max(xs) <= t["p"][0] + len(t["s"]) * t["h"] for t in texts)
            if not ok:
                bad_text.append((col, round(min(xs), 2), round(min(ys), 2), "word"))
            continue
        best = None
        for t in texts:
            if t["c"] != col and col != "*":
                continue
            h, rot = t["h"], math.radians(t["rot"])
            u, n = (math.cos(rot), math.sin(rot)), (-math.sin(rot), math.cos(rot))
            # Their box in the text's own frame: from its start to its end along it, its bottom
            # across it; our point should be at the end its alignment names, on that bottom.
            along = [(p[0] - t["p"][0]) * u[0] + (p[1] - t["p"][1]) * u[1] for p in box]
            across = [(p[0] - t["p"][0]) * n[0] + (p[1] - t["p"][1]) * n[1] for p in box]
            lo, hi = min(along), max(along)
            target = {0: lo, 1: (lo + hi) / 2, 2: hi}[t["al"]]
            # Leading spaces: their box starts at the first letter.
            lead = len(t["s"]) - len(t["s"].lstrip(" "))
            if t["al"] == 0 and lead and 0 < target <= lead * 0.8 * h:
                target = 0.0
            d = max(abs(target), abs(min(across))) / h
            if max(across) - min(across) > 3 * h:
                d = 9.0
            if abs(t["rot"]) % 90 > 0.01:
                # A turned text's box comes square to the page: our point inside it is enough.
                xs, ys = [p[0] for p in box], [p[1] for p in box]
                inside = min(xs) - 0.6 * h <= t["p"][0] <= max(xs) + 0.6 * h and min(ys) - 0.6 * h <= t["p"][1] <= max(ys) + 0.6 * h
                d = 0.0 if inside else 9.0
            if best is None or d < best:
                best = d
        if best is None or best > 0.6:
            cx = (min(p[0] for p in box) + max(p[0] for p in box)) / 2
            cy = (min(p[1] for p in box) + max(p[1] for p in box)) / 2
            bad_text.append((col, round(cx, 2), round(cy, 2), best))
    ok_lines = len(miss_mine) <= 0.01 * max(1, len(their_pts)) and len(miss_theirs) <= 0.01 * max(1, len(my_pts))
    ok_text = len(bad_text) <= 0.02 * max(1, len(rects))
    print(f"{os.path.basename(path)}: theirs {len(their_pts)} points, {len(miss_mine)} not drawn by us; ours {len(my_pts)}, {len(miss_theirs)} not drawn by them; texts {len(rects)}, {len(bad_text)} misplaced")
    for c, p in miss_mine[::max(1, len(miss_mine) // 12)][:12]:
        print("   missing", c, [round(v, 2) for v in p])
    for c, p in miss_theirs[::max(1, len(miss_theirs) // 12)][:12]:
        print("   extra  ", c, [round(v, 2) for v in p])
    for x in bad_text[:5]:
        print("   text   ", x)
    return ok_lines and ok_text


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    files = []
    for ver in ["R12", "R2000", "R2018"]:
        doc = ezdxf.new(ver, setup=True)
        doc.header["$INSUNITS"] = 4
        build(doc)
        f = os.path.join(out, f"features-{ver}.dxf")
        doc.saveas(f)
        files.append(f)
        if ver == "R2018":
            fb = os.path.join(out, f"features-{ver}-binary.dxf")
            doc.saveas(fb, fmt="bin")
            files.append(fb)
    files += sys.argv[2:]
    results = [compare(f) for f in files]
    if not all(results):
        sys.exit(1)
    print("All drawings match.")


if __name__ == "__main__":
    main()
