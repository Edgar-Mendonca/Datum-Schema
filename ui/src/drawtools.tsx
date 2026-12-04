// The drawing layer in the window (0.11.14; engine: drawing.rs): the Inspector for picked drawing
// objects (layer, colour, width, text), a sheet's drawing layers (shown, locked), and editing a
// text. The window asks; the engine changes the drawing (Op::SetShapes, Op::SetLayers, Op::Move,
// Op::Delete).
import { For, Show, createResource, createSignal } from "solid-js";
import { act, call, sheet, sel, setSel, openDialog, drawingNow, toast, lib } from "./store";
import { Dialog } from "./ui";
import { Help } from "./help";
import { C } from "./cmds";

type Geom = { k: "l"; p: [number, number][]; closed?: boolean } | { k: "c"; c: [number, number]; r: number } | { k: "a"; c: [number, number]; r: number; a0: number; a1: number } | { k: "t"; p: [number, number]; h: number; s: string; rot?: number } | { k: "i"; x: number; y: number; w: number; h: number; src: string };
export interface Shape { id: number; layer: number; g: Geom; s: { stroke: number; fill?: number; w: number; dash?: number[]; tw?: number } }

const shapes = (ids: number[]) => { const s = sheet(); return s ? call<Shape[]>("drawing_shapes", { sheet: s.id, ids }) : Promise.resolve([] as Shape[]); };
const put = (list: Shape[]) => { const s = sheet(); return s ? act({ SetShapes: { sheet: s.id, shapes: list } }) : Promise.resolve(null); };
const hex = (c: number) => `#${(c & 0xffffff).toString(16).padStart(6, "0")}`;
const KIND: Record<string, string> = { l: "line", c: "circle", a: "arc", t: "text", i: "picture" };

/** Edit a drawing object's text. */
export const editText = async (id: number) => {
  const [x] = (await shapes([id])) ?? [];
  if (!x || x.g.k !== "t") return;
  setSel([id]);
  openDialog(() => {
    const [t, setT] = createSignal(x.g.k === "t" ? x.g.s : "");
    return (
      <Dialog title="Edit text" ok={async () => (await put([{ ...x, g: { ...(x.g as Extract<Geom, { k: "t" }>), s: t() }, s: { ...x.s, tw: 0 } }])) !== null} okText="Change" okOff={() => (t().trim() ? "" : "Type the text.")}>
        <input class="wide" value={t()} onInput={e => setT(e.currentTarget.value)} />
      </Dialog>
    );
  });
};

/** The Inspector for picked drawing objects. */
export const ShapePanel = (p: { ids: number[] }) => {
  const [list, { refetch }] = createResource(() => [...p.ids], shapes);
  const layers = () => drawingNow()?.layers ?? [];
  const kinds = () => [...new Set((list() ?? []).map(x => KIND[x.g.k]))];
  const one = () => (list()?.length === 1 ? list()![0] : undefined);
  const change = async (f: (x: Shape) => Shape) => { const l = list(); if (l?.length) { await put(l.map(f)); refetch(); } };
  // Make Pipe (0.11.15): the picked drawing lines as a live line of this kind.
  const [kind, setKind] = createSignal("major");
  const makePipe = async () => {
    const s = sheet(); if (!s) return;
    const o = await act({ MakePipe: { sheet: s.id, ids: p.ids, kind: kind() } });
    if (o) { const made = o.created.length; setSel(o.created); toast(made === 1 ? "Made a live line of them." : `Made ${made} live lines of them.`, true); }
  };
  const same = <T,>(f: (x: Shape) => T) => { const l = list() ?? []; return l.length && l.every(x => f(x) === f(l[0])) ? f(l[0]) : undefined; };
  return (
    <div class="shp">
      <div class="iwhat"><b>{p.ids.length === 1 ? `A drawing ${kinds()[0] ?? "object"}` : `${p.ids.length} drawing objects`}</b> <Help k="drawing" /></div>
      <p class="muted small">Part of the sheet's drawing layer: drawn, not a plant object. Box to Symbol makes what it shows a symbol.</p>
      <div class="igrid">
        <label>Layer</label><select value={same(x => x.layer) ?? ""} onChange={e => change(x => ({ ...x, layer: +e.currentTarget.value }))}><Show when={same(x => x.layer) === undefined}><option value="">(several)</option></Show><For each={layers()}>{(l, i) => <option value={i()}>{l.name}</option>}</For></select>
        <label>Colour</label><input type="color" value={hex(same(x => (x.g.k === "t" ? x.s.fill ?? x.s.stroke : x.s.stroke)) ?? 0)} onChange={e => { const c = parseInt(e.currentTarget.value.slice(1), 16); change(x => (x.g.k === "t" ? { ...x, s: { ...x.s, fill: c } } : { ...x, s: { ...x.s, stroke: c } })); }} />
        <Show when={kinds().some(k => k !== "text" && k !== "picture")}>
          <label>Width (mm)</label><input class="mono" value={same(x => x.s.w) ?? ""} placeholder="several" onChange={e => { const w = parseFloat(e.currentTarget.value); if (w >= 0 && w <= 50) change(x => ({ ...x, s: { ...x.s, w } })); }} />
        </Show>
        <Show when={one()?.g.k === "t" ? one() : undefined}>{x => <>
          <label>Text</label><input value={(x().g as Extract<Geom, { k: "t" }>).s} onChange={e => change(y => ({ ...y, g: { ...(y.g as Extract<Geom, { k: "t" }>), s: e.currentTarget.value }, s: { ...y.s, tw: 0 } }))} />
          <label>Height (mm)</label><input class="mono" value={(x().g as Extract<Geom, { k: "t" }>).h.toFixed(2)} onChange={e => { const h = parseFloat(e.currentTarget.value); if (h > 0 && h < 100) change(y => ({ ...y, g: { ...(y.g as Extract<Geom, { k: "t" }>), h }, s: { ...y.s, tw: 0 } })); }} />
        </>}</Show>
      </div>
      <Show when={kinds().includes("line")}>
        <div class="mkpipe"><select value={kind()} onChange={e => setKind(e.currentTarget.value)} title="The kind of line it becomes"><For each={lib()?.kinds ?? []}>{k => <option value={k[0]}>{k[1]}</option>}</For></select>
          <button class="btn sm pri" title="These drawing lines become one live line (pieces meeting end to end are one), joined to the symbols and lines at its ends" onClick={makePipe}>Make Pipe</button></div>
      </Show>
      <div class="ibtns"><button class="btn sm" onClick={C.del}>Delete</button><button class="btn sm" onClick={() => setSel([])}>Done</button></div>
    </div>
  );
};

/** A sheet's drawing layers: shown or hidden, locked or free, with how many objects each has. */
export const LayersSection = () => {
  const v = () => drawingNow();
  const set = (i: number, patch: { show?: boolean; lock?: boolean }) => {
    const s = sheet(), d = v(); if (!s || !d) return;
    act({ SetLayers: { sheet: s.id, layers: d.layers.map((l, k) => (k === i ? { ...l, ...patch } : l)) } }).then(o => { if (o && patch.lock) setSel(sel().filter(() => false)); });
  };
  return (
    <Show when={v()?.layers.length}>
      <h4>Drawing layers <Help k="drawing" /></h4>
      <table class="dlayers small"><tbody>
        <For each={v()!.layers}>{(l, i) => <tr>
          <td>{l.name}</td><td class="num muted">{v()!.counts[i()] ?? 0}</td>
          <td><label title="Shown on the sheet and printed"><input type="checkbox" checked={l.show} onChange={e => set(i(), { show: e.currentTarget.checked })} /> Show</label></td>
          <td><label title="Drawn but not picked or changed"><input type="checkbox" checked={l.lock} onChange={e => set(i(), { lock: e.currentTarget.checked })} /> Lock</label></td>
        </tr>}</For>
      </tbody></table>
    </Show>
  );
};

/** Says what the drawing layer holds after a conversion. */
export const drawingHint = () => { const d = drawingNow(); if (d) toast(`${d.boxes.length} drawing objects on this sheet: click one to change it, double-click a text to edit it.`, true); };
