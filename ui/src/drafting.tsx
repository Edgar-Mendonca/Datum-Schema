// Drafting in the window (0.11.16; engine: drafting.rs): the commands of the Drafting tab, the
// steps each one takes (points clicked, objects picked, values typed), the point the pointer snaps
// to, and what is being drawn shown as it will be. The window asks; the engine finds the snap,
// builds the shape and makes every change (Op::Draw, Op::AddShapes, Op::EditShapes, Op::Move).
import { For, Show, createSignal, createEffect, on, createRoot } from "solid-js";
import { act, call, sheet, sel, setSel, tool, setTool, toast, openDialog, drawingNow, isShape, proj, markClick } from "./store";
import { Dialog } from "./ui";
import { Pt } from "./api";

export type Cmd = "line" | "pline" | "rect" | "circle" | "arc" | "text" | "move" | "copy" | "rotate" | "scale" | "mirror" | "offset" | "array" | "polar" | "trim" | "extend" | "fillet";
/** The commands that change objects already drawn (they need some picked first). */
const CHANGES: Cmd[] = ["move", "copy", "rotate", "scale", "mirror", "array", "polar"];
export const NAMES: Record<Cmd, string> = { line: "Line", pline: "Polyline", rect: "Rectangle", circle: "Circle", arc: "Arc", text: "Text", move: "Move", copy: "Copy", rotate: "Rotate", scale: "Scale", mirror: "Mirror", offset: "Offset", array: "Array", polar: "Polar Array", trim: "Trim", extend: "Extend", fillet: "Fillet" };

/** Where a command is: `pick` while its objects are being picked, then the points so far. */
type State = { pick: boolean; pts: Pt[]; ids: number[]; first?: { id: number; at: Pt } };
export const [ds, setDs] = createSignal<State>({ pick: false, pts: [], ids: [] });
/** The pointer, snapped, and what it snapped to. */
export const [cursor, setCursor] = createSignal<Pt | null>(null);
export const [snapAt, setSnapAt] = createSignal<{ p: Pt; k: string } | null>(null);
/** What is being drawn, as SVG from the engine. */
export const [preview, setPreview] = createSignal("");
/** A value being typed (a length, radius, angle, distance, scale). */
export const [typed, setTyped] = createSignal("");

// The snaps on (kept on this computer), the snaps as a whole (F3) and straight lines only (F8).
export const SNAPS: [string, string, string][] = [["end", "End", "The ends of lines and arcs, and where a text starts"], ["mid", "Middle", "The middle of a line or an arc"], ["cen", "Centre", "The centre of a circle or an arc"], ["quad", "Quadrant", "The top, bottom, left and right of a circle"], ["int", "Intersection", "Where two lines cross"], ["perp", "Perpendicular", "Square on to a line from the point before"], ["near", "Nearest", "Anywhere on a line"], ["grid", "Grid", "The sheet's grid, where nothing else is near"]];
const load = (): Record<string, boolean> => { try { const v = JSON.parse(localStorage.getItem("ds.snaps") ?? "null"); if (v && typeof v === "object") return v; } catch { /* first time */ } return { end: true, mid: true, cen: true, quad: true, int: true, perp: true, near: false, grid: true }; };
export const [snaps, setSnapsRaw] = createSignal<Record<string, boolean>>(load());
export const setSnap = (k: string, on: boolean) => { const v = { ...snaps(), [k]: on }; setSnapsRaw(v); try { localStorage.setItem("ds.snaps", JSON.stringify(v)); } catch { /* not kept */ } };
export const [snapOn, setSnapOn] = createSignal(true);
export const [ortho, setOrtho] = createSignal(false);
// Values kept from one use to the next.
let offDist = 5, filletR = 0, textH = 2.5, polarN = 6, polarDeg = 360;
const arr = { rows: 2, cols: 3, dx: 20, dy: 20 };
export const [keepMirror, setKeepMirror] = createSignal(true);

export const cmd = (): Cmd | null => { const t = tool(); return t.k === "draft" ? t.cmd : null; };
const sid = () => sheet()?.id ?? 0;
const last = () => { const p = ds().pts; return p.length ? p[p.length - 1] : null; };
const shapesPicked = () => sel().filter(isShape);

/** Starts a drafting command. One that changes objects uses those picked, or asks for them first. */
export const startDraft = (c: Cmd) => {
  if (!sheet()) return;
  const ids = CHANGES.includes(c) || c === "offset" ? shapesPicked() : [];
  setTool({ k: "draft", cmd: c });
  setDs({ pick: CHANGES.includes(c) && !ids.length, pts: [], ids });
  setTyped(""); setPreview(""); setSnapAt(null);
  if (c === "array" && ids.length) arrayDialog(ids);
};
// Leaving a command clears what it showed.
createRoot(() => createEffect(on(() => tool().k, k => { if (k !== "draft") { setDs({ pick: false, pts: [], ids: [] }); setPreview(""); setSnapAt(null); setTyped(""); } })));

/** What to do next, in words. */
export const prompt = (): string => {
  const c = cmd(); if (!c) return "";
  const s = ds(), n = s.pts.length;
  if (s.pick) return `${NAMES[c]}: pick the drawing objects (click, or drag a box), then Enter`;
  switch (c) {
    case "line": return n ? "Line: the next point (or type a length, Enter), Enter or Esc to stop" : "Line: the first point";
    case "pline": return n ? `Polyline: the next point (or type a length), click the first point to close, Enter to finish` : "Polyline: the first point";
    case "rect": return n ? "Rectangle: the other corner (or type width,height and Enter)" : "Rectangle: the first corner";
    case "circle": return n ? "Circle: a point on it (or type the radius and Enter)" : "Circle: the centre";
    case "arc": return ["Arc: where it starts", "Arc: a point on it", "Arc: where it ends"][n] ?? "";
    case "text": return "Text: click where it starts";
    case "move": return n ? "Move: where to (or type dx,dy and Enter; up is +)" : "Move: the base point";
    case "copy": return n ? "Copy: where to (again for more; or type dx,dy and Enter), Esc to stop" : "Copy: the base point";
    case "rotate": return n ? "Rotate: the direction (or type an angle, counter-clockwise, and Enter)" : "Rotate: the point to turn round";
    case "scale": return n ? "Scale: type how many times (0.5, 2…) and Enter" : "Scale: the base point";
    case "mirror": return n ? "Mirror: the second point of the mirror line" : "Mirror: the first point of the mirror line";
    case "offset": return s.ids.length ? `Offset ${offDist} mm: click the side (type a distance and Enter to change it)` : `Offset ${offDist} mm: click the line, circle or arc (type a distance and Enter to change it)`;
    case "array": return "Array: set the rows and columns";
    case "polar": return "Polar Array: click the centre";
    case "trim": return "Trim: click each piece to cut away (back to the lines that cross it), Esc to stop";
    case "extend": return "Extend: click near the end to draw on to the next line, Esc to stop";
    case "fillet": return s.first ? `Fillet (radius ${filletR} mm): click the second line` : `Fillet (radius ${filletR} mm): click the first line (type a radius and Enter to change it)`;
  }
};

const gridSnap = (p: Pt): Pt => { const g = proj()?.settings.grid || 2.5; return [Math.round(p[0] / g) * g, Math.round(p[1] / g) * g]; };
/** Straight across or straight up from the point before (Ortho). */
const orthoOf = (p: Pt): Pt => { const b = base(); if (!ortho() || !b) return p; return Math.abs(p[0] - b[0]) >= Math.abs(p[1] - b[1]) ? [p[0], b[1]] : [b[0], p[1]]; };
const base = (): Pt | null => last();

let busy = false, again: [Pt, number] | null = null;
/** The pointer moved to raw (sheet mm), with `tol` mm of reach: snap it and show what is being drawn. */
export const draftMove = async (raw: Pt, tol: number) => {
  if (!cmd()) return;
  if (busy) { again = [raw, tol]; return; }
  busy = true;
  try {
    const on = snaps();
    const hit = snapOn() && !ds().pick ? await call<{ p: Pt; k: string } | null>("draft_snap", { sheet: sid(), x: raw[0], y: raw[1], tol, from: base(), snaps: on }) : null;
    setSnapAt(hit ?? null);
    const p = hit ? hit.p : orthoOf(snapOn() && on.grid ? gridSnap(raw) : raw);
    setCursor(p);
    await showPreview(p);
  } finally {
    busy = false;
    if (again) { const [r, t] = again; again = null; draftMove(r, t); }
  }
};

const sketchFor = (c: Cmd, pts: Pt[]): object | null => {
  if (c === "line" || c === "pline") return pts.length >= 2 ? { what: "pline", pts } : null;
  if (c === "rect") return pts.length >= 2 ? { what: "rect", pts } : null;
  if (c === "circle") return pts.length >= 2 ? { what: "circle", pts } : null;
  if (c === "arc") return pts.length === 3 ? { what: "arc", pts } : pts.length === 2 ? { what: "line", pts } : null;
  return null;
};
const showPreview = async (p: Pt) => {
  const c = cmd(); if (!c) return;
  const k = sketchFor(c, [...ds().pts, p]);
  setPreview(k ? (await call<string>("draft_preview", { sketch: k })) ?? "" : "");
};

/** The shape under raw, if one can be picked. */
const pickAt = (raw: Pt, tol: number) => call<number | null>("pick_shape", { sheet: sid(), x: raw[0], y: raw[1], tol });

const draw = async (sketch: object) => { const o = await act({ Draw: { sheet: sid(), sketch } }); return o; };
const change = async (ids: number[], edit: object) => act({ EditShapes: { sheet: sid(), ids, edit } });
const done = (keep?: number[]) => { if (keep) setSel(keep); setTool({ k: "select" }); };

/** A click while drafting, at raw (sheet mm). */
export const draftClick = async (raw: Pt, tol: number) => {
  const c = cmd(); if (!c) return;
  const s = ds();
  // Picking the objects a change works on.
  if (s.pick) {
    const id = await pickAt(raw, tol);
    if (id) { const ids = s.ids.includes(id) ? s.ids.filter(x => x !== id) : [...s.ids, id]; setDs({ ...s, ids }); markClick(); setSel(ids); }
    return;
  }
  const p = cursor() && Math.hypot(cursor()![0] - raw[0], cursor()![1] - raw[1]) <= tol * 3 ? cursor()! : orthoOf(snapOn() && snaps().grid ? gridSnap(raw) : raw);
  const pts = [...s.pts, p];
  const next = (v: Partial<State>) => setDs({ ...ds(), ...v });
  switch (c) {
    case "line":
      if (pts.length >= 2) { await draw({ what: "line", pts: pts.slice(-2) }); next({ pts: [p] }); } else next({ pts });
      return;
    case "pline":
      if (pts.length >= 4 && Math.hypot(p[0] - pts[0][0], p[1] - pts[0][1]) <= tol) { await draw({ what: "pline", pts: pts.slice(0, -1), closed: true }); next({ pts: [] }); setPreview(""); return; }
      next({ pts });
      return;
    case "rect": case "circle":
      if (pts.length >= 2) { await draw({ what: c, pts }); next({ pts: [] }); setPreview(""); } else next({ pts });
      return;
    case "arc":
      if (pts.length >= 3) { await draw({ what: "arc", pts }); next({ pts: [] }); setPreview(""); } else next({ pts });
      return;
    case "text": return textDialog(p);
    case "move": case "copy":
      if (pts.length < 2) return next({ pts });
      return moveBy(c, [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]]);
    case "rotate":
      if (pts.length < 2) return next({ pts });
      { const o = await change(s.ids, { k: "Rotate", c: pts[0], to: pts[1] }); if (o) done(s.ids); }
      return;
    case "scale": return next({ pts: pts.slice(0, 1) });
    case "mirror":
      if (pts.length < 2) return next({ pts });
      { const o = await change(s.ids, { k: "Mirror", a: pts[0], b: pts[1], keep: keepMirror() }); if (o) done(keepMirror() ? [...s.ids, ...o.created] : s.ids); }
      return;
    case "polar": return polarDialog(s.ids, p);
    case "offset": {
      if (!s.ids.length) { const id = await pickAt(raw, tol); if (id) { next({ ids: [id] }); setSel([id]); } else toast("Click a line, circle or arc to offset."); return; }
      const o = await change(s.ids, { k: "Offset", d: offDist, side: p });
      // Another one: pick the next (as the command does until Esc).
      if (o) { setSel(o.created); next({ ids: [] }); }
      return;
    }
    case "trim": case "extend": {
      const id = await pickAt(raw, tol);
      if (!id) return toast(c === "trim" ? "Click on the piece to cut away." : "Click near the end of a line.");
      await change([id], { k: c === "trim" ? "Trim" : "Extend", at: raw });
      return;
    }
    case "fillet": {
      const id = await pickAt(raw, tol);
      if (!id) return toast("Click on a line.");
      if (!s.first) return next({ first: { id, at: raw } });
      if (id === s.first.id) return toast("Click a second line.");
      const o = await change([s.first.id, id], { k: "Fillet", a: s.first.at, b: raw, r: filletR });
      next({ first: undefined });
      if (o) setSel([s.first.id, id, ...o.created]);
      return;
    }
    case "array": return;
  }
};

const moveBy = async (c: "move" | "copy", d: Pt) => {
  const s = ds();
  if (c === "move") { const o = await act({ Move: { ids: s.ids, dx: d[0], dy: d[1] } }); if (o) done(s.ids); return; }
  const o = await change(s.ids, { k: "Copy", d, n: 1 });
  // Copy keeps on copying from the same base point.
  if (o) setDs({ ...ds(), pts: s.pts.slice(0, 1) });
};

/** A box dragged while picking for a change: the objects inside are added. */
export const draftBox = (ids: number[]) => { const s = ds(); if (!s.pick) return false; const all = [...new Set([...s.ids, ...ids.filter(isShape)])]; setDs({ ...s, ids: all }); setSel(all); return true; };

const num = (t: string) => { const v = Number(t.trim()); return Number.isFinite(v) ? v : NaN; };
const pair = (t: string): Pt | null => { const m = t.split(/[,; ]+/).map(Number); return m.length === 2 && m.every(Number.isFinite) ? [m[0], m[1]] : null; };

/** Enter (or a right click) while drafting: use the value typed, or finish the step. */
export const draftEnter = async () => {
  const c = cmd(); if (!c) return;
  const s = ds(), t = typed().trim(); setTyped("");
  if (s.pick) {
    if (!s.ids.length) return toast("Pick drawing objects first.");
    setDs({ ...s, pick: false });
    if (c === "array") arrayDialog(s.ids);
    return;
  }
  const at = cursor(), b = last();
  if (!t) {
    if (c === "pline" && s.pts.length >= 2) { await draw({ what: "pline", pts: s.pts }); setDs({ ...s, pts: [] }); setPreview(""); return; }
    if (c === "line" || c === "pline" || c === "trim" || c === "extend" || c === "copy" || c === "offset" || c === "fillet") return done();
    return;
  }
  const v = num(t);
  switch (c) {
    case "line": case "pline":
      if (!b || !at || !(v > 0)) return toast("Pick the first point, point the way, then type the length.");
      if (c === "line") { await draw({ what: "line", pts: [b, at], len: v }); }
      // The next point along the pointer's direction, at that length.
      { const dx = at[0] - b[0], dy = at[1] - b[1], l = Math.hypot(dx, dy) || 1; const q: Pt = [b[0] + dx / l * v, b[1] + dy / l * v]; setDs({ ...ds(), pts: c === "line" ? [q] : [...s.pts, q] }); }
      return;
    case "rect": { const wh = pair(t); if (!b || !wh) return toast("Pick the first corner, then type width,height."); await draw({ what: "rect", pts: at ? [b, at] : [b], size: wh }); setDs({ ...s, pts: [] }); setPreview(""); return; }
    case "circle": if (!b || !(v > 0)) return toast("Pick the centre, then type the radius."); await draw({ what: "circle", pts: [b], r: v }); setDs({ ...s, pts: [] }); setPreview(""); return;
    case "move": case "copy": { const d = pair(t); if (!d) return toast("Type dx,dy in mm (up is +)."); if (!s.pts.length) setDs({ ...s, pts: [[0, 0]] }); return moveBy(c, [d[0], -d[1]]); }
    case "rotate": { if (!b || !Number.isFinite(v)) return toast("Pick the point to turn round, then type the angle."); const o = await change(s.ids, { k: "Rotate", c: b, deg: v }); if (o) done(s.ids); return; }
    case "scale": { if (!b || !(v > 0)) return toast("Pick the base point, then type the scale."); const o = await change(s.ids, { k: "Scale", c: b, f: v }); if (o) done(s.ids); return; }
    case "offset": if (!(v > 0)) return toast("Type a distance above 0."); offDist = v; setDs({ ...ds() }); return;
    case "fillet": if (!(v >= 0)) return toast("Type a radius of 0 or more."); filletR = v; setDs({ ...ds() }); return;
    default: return;
  }
};

const textDialog = (p: Pt) => openDialog(() => {
  const [t, setT] = createSignal(""), [h, setH] = createSignal(String(textH));
  return (
    <Dialog title="Text" okText="Add" okOff={() => (!t().trim() ? "Type the text." : !(Number(h()) > 0) ? "Type a height above 0." : "")} ok={async () => { textH = Number(h()); return !!(await draw({ what: "text", pts: [p], text: t(), h: textH })); }}>
      <div class="igrid"><label>Text</label><input class="wide dtext" value={t()} onInput={e => setT(e.currentTarget.value)} ref={el => setTimeout(() => el.focus(), 30)} /><label>Height (mm)</label><input class="mono dth" value={h()} onInput={e => setH(e.currentTarget.value)} /></div>
    </Dialog>
  );
});

const arrayDialog = (ids: number[]) => openDialog(() => {
  const [v, setV] = createSignal({ ...arr });
  const f = (k: keyof typeof arr, label: string) => <><label>{label}</label><input class="mono" data-k={k} value={v()[k]} onInput={e => setV({ ...v(), [k]: Number(e.currentTarget.value) })} /></>;
  const bad = () => (!(v().rows >= 1 && v().cols >= 1 && Number.isInteger(v().rows) && Number.isInteger(v().cols)) ? "Rows and columns are whole numbers from 1." : v().rows * v().cols < 2 ? "Make at least one copy." : !Number.isFinite(v().dx) || !Number.isFinite(v().dy) ? "Type the spacings in mm." : "");
  return (
    <Dialog title="Array" okText="Make" okOff={bad} ok={async () => { Object.assign(arr, v()); const o = await change(ids, { k: "Array", ...v() }); if (o) done([...ids, ...o.created]); else return false; }}>
      <p class="muted small">Copies of the {ids.length} picked in rows and columns. Spacing to the right and up; type a minus for left or down.</p>
      <div class="igrid darr">{f("rows", "Rows")}{f("cols", "Columns")}{f("dy", "Row spacing (mm)")}{f("dx", "Column spacing (mm)")}</div>
    </Dialog>
  );
});

const polarDialog = (ids: number[], c: Pt) => openDialog(() => {
  const [n, setN] = createSignal(String(polarN)), [a, setA] = createSignal(String(polarDeg));
  return (
    <Dialog title="Polar Array" okText="Make" okOff={() => (!(Number(n()) >= 2 && Number.isInteger(Number(n()))) ? "Type how many in all, 2 or more." : !Number.isFinite(Number(a())) || Number(a()) === 0 ? "Type the angle they fill." : "")}
      ok={async () => { polarN = Number(n()); polarDeg = Number(a()); const o = await change(ids, { k: "Polar", c, n: polarN, deg: polarDeg }); if (o) done([...ids, ...o.created]); else return false; }}>
      <p class="muted small">Round the point clicked, counter-clockwise; 360° spreads them the whole way round.</p>
      <div class="igrid"><label>How many in all</label><input class="mono dpn" value={n()} onInput={e => setN(e.currentTarget.value)} /><label>Angle filled (°)</label><input class="mono" value={a()} onInput={e => setA(e.currentTarget.value)} /></div>
    </Dialog>
  );
});

/** R and M with only drawing objects picked: turn a quarter counter-clockwise, or mirror left to right, round their middle. */
export const turnShapes = async (how: "rotate" | "mirror") => {
  const ids = shapesPicked(), d = drawingNow(); if (!ids.length || !d) return false;
  const bs = d.boxes.filter(b => ids.includes(b[0])).map(b => b[1]); if (!bs.length) return false;
  const c: Pt = [(Math.min(...bs.map(b => b[0])) + Math.max(...bs.map(b => b[2]))) / 2, (Math.min(...bs.map(b => b[1])) + Math.max(...bs.map(b => b[3]))) / 2];
  await change(ids, how === "rotate" ? { k: "Rotate", c, deg: 90 } : { k: "Mirror", a: c, b: [c[0], c[1] + 10], keep: false });
  return true;
};

const MARK: Record<string, string> = { end: "End", mid: "Middle", cen: "Centre", quad: "Quadrant", int: "Intersection", perp: "Perpendicular", near: "Nearest" };

/** What drafting shows on the sheet: the shape being drawn, the line from the base point, the points so far and the snap. */
export const DraftLayer = (p: { zoom: number }) => {
  const r = () => 6 / p.zoom;
  const rubber = () => { const c = cmd(), b = last(), at = cursor(); return c && b && at && ["move", "copy", "rotate", "scale", "mirror"].includes(c) ? [b, at] as [Pt, Pt] : null; };
  return (
    <g class="draft">
      <g class="dpre" innerHTML={preview()} />
      <Show when={rubber()}>{l => <line x1={l()[0][0]} y1={l()[0][1]} x2={l()[1][0]} y2={l()[1][1]} class="drub" />}</Show>
      <For each={ds().pts}>{q => <circle cx={q[0]} cy={q[1]} r={r() * 0.45} class="dpt" />}</For>
      <Show when={snapAt()}>{s => {
        const [x, y] = s().p, k = s().k, a = r();
        return <g class={`dsnap ${k}`}>
          {k === "end" ? <rect x={x - a} y={y - a} width={a * 2} height={a * 2} />
            : k === "mid" ? <path d={`M${x - a} ${y + a}L${x} ${y - a}L${x + a} ${y + a}Z`} />
            : k === "cen" ? <circle cx={x} cy={y} r={a} />
            : k === "quad" ? <path d={`M${x} ${y - a}L${x + a} ${y}L${x} ${y + a}L${x - a} ${y}Z`} />
            : k === "int" ? <path d={`M${x - a} ${y - a}L${x + a} ${y + a}M${x + a} ${y - a}L${x - a} ${y + a}`} />
            : k === "perp" ? <path d={`M${x - a} ${y + a}H${x + a}M${x} ${y + a}V${y - a}`} />
            : <path d={`M${x - a} ${y - a}H${x + a}L${x - a} ${y + a}H${x + a}Z`} />}
          <text x={x + a * 1.4} y={y - a * 1.4} style={{ "font-size": `${11 / p.zoom}px` }}>{MARK[k] ?? k}</text>
        </g>;
      }}</Show>
    </g>
  );
};

/** The command line under the sheet: what to do next, a field for a value, and Done. */
export const DraftBar = () => (
  <Show when={cmd()}>
    <div class="draftbar">
      <span class="dprompt">{prompt()}</span>
      <input class="dval mono" placeholder="value" value={typed()} onInput={e => setTyped(e.currentTarget.value)}
        onKeyDown={e => { if (e.key === "Enter") { e.preventDefault(); draftEnter(); } else if (e.key === "Escape") { e.preventDefault(); setTool({ k: "select" }); } }} />
      <Show when={cmd() === "mirror"}><label class="chk"><input type="checkbox" checked={keepMirror()} onChange={e => setKeepMirror(e.currentTarget.checked)} /> Keep the originals</label></Show>
      <label class="chk" title="Snap to points on the drawing (F3)"><input type="checkbox" checked={snapOn()} onChange={e => setSnapOn(e.currentTarget.checked)} /> Snap</label>
      <label class="chk" title="Straight across or up and down only (F8)"><input type="checkbox" checked={ortho()} onChange={e => setOrtho(e.currentTarget.checked)} /> Ortho</label>
      <button class="btn sm" onClick={() => { if (ds().pick) draftEnter(); else setTool({ k: "select" }); }}>{ds().pick ? "Next" : "Done"}</button>
    </div>
  </Show>
);

/** Keys while drafting: digits go to the value field; Enter; Esc; F3 and F8. True when used. */
export const draftKey = (e: KeyboardEvent): boolean => {
  if (!cmd()) return false;
  if (e.key === "Escape") { e.preventDefault(); setTool({ k: "select" }); return true; }
  if (e.key === "F3") { e.preventDefault(); setSnapOn(!snapOn()); return true; }
  if (e.key === "F8") { e.preventDefault(); setOrtho(!ortho()); return true; }
  if (e.key === "Enter") { e.preventDefault(); draftEnter(); return true; }
  if (!e.ctrlKey && !e.metaKey && !e.altKey && /^[0-9.,\-]$/.test(e.key)) {
    e.preventDefault(); setTyped(typed() + e.key);
    const f = document.querySelector<HTMLInputElement>(".draftbar .dval"); f?.focus();
    return true;
  }
  return false;
};

// Wherever the keyboard is (the sheet, the ribbon after a click, nowhere), drafting gets its keys,
// unless a field or a window has them.
addEventListener("keydown", e => {
  if (e.defaultPrevented || !cmd() || document.querySelector(".ov")) return;
  const t = e.target;
  if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement) return;
  draftKey(e);
});
