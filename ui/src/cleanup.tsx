// Tools to finish a converted sheet (engine: cleanup.rs, 0.11.12): Box to Symbol (and every one
// drawn the same way), Join Ends, Remove Stubs. The window only asks; the engine does the work.
import { For, createMemo, createSignal } from "solid-js";
import { act, lib, openDialog, sheet, proj, toast, setSel, itemOf, setTool } from "./store";
import { Dialog, Check } from "./ui";

/** Free line ends on the open sheet. */
const freeEnds = () => { const s = sheet(); return (proj()?.lines ?? []).filter(l => l.sheet === s?.id).reduce((n, l) => n + (l.a.at === "free" ? 1 : 0) + (l.b.at === "free" ? 1 : 0), 0); };

/** Box to Symbol: the tool, then a box on the sheet opens the choice. */
export const startBoxToSymbol = () => {
  if (!sheet()?.underlay) { toast("Box to Symbol works on a sheet with an old drawing behind it."); return; }
  setTool({ k: "boxsym" });
};

export const openBoxToSymbol = (b: [number, number, number, number]) => openDialog(() => {
  const [q, setQ] = createSignal("");
  const [sym, setSym] = createSignal("");
  const [all, setAll] = createSignal(true);
  const syms = createMemo(() => {
    const w = q().trim().toLowerCase();
    return (lib()?.symbols ?? []).filter(s => !s.key.startsWith("x.") && s.key !== "unknown" && (!w || s.name.toLowerCase().includes(w) || s.cat_name.toLowerCase().includes(w))).sort((a, b) => a.cat_name.localeCompare(b.cat_name) || a.name.localeCompare(b.name));
  });
  const ok = async () => {
    const s = sheet(); if (!s) return false;
    const o = await act({ BoxToSymbol: { sheet: s.id, b, sym: sym(), all: all() } });
    if (!o) return false;
    const made = o.created.filter(id => itemOf(id));
    setSel(made);
    toast(made.length === 1 ? "Placed 1 symbol." : `Placed ${made.length} symbols: the one in the box and every one drawn the same way.`, true);
    return true;
  };
  return (
    <Dialog title="Box to Symbol" ok={ok} okText="Place" okOff={() => (sym() ? "" : "Choose the symbol it is.")} help="convert">
      <p class="small">What the box shows becomes this symbol: tagged from the words in the box, the lines ending in it joined to it, a line through it split by it.</p>
      <input class="bsq" placeholder="Find a symbol (gate, check valve, pump…)" value={q()} onInput={e => setQ(e.currentTarget.value)} />
      <div class="bslist">
        <For each={syms()}>{s => <button classList={{ on: sym() === s.key }} data-k={s.key} onClick={() => setSym(s.key)} onDblClick={() => { setSym(s.key); }}><svg class="bsico" viewBox={`${-s.w / 2 - 1} ${-s.h / 2 - 1} ${s.w + 2} ${s.h + 2}`}><use href={`#s-${s.key}`} /></svg><span>{s.name}</span><span class="muted small">{s.cat_name}</span></button>}</For>
      </div>
      <Check label="And every one drawn the same way (turned or mirrored too), on every converted sheet" value={all()} set={setAll} />
    </Dialog>
  );
});

/** Join Ends: free ends near something joined to it. */
export const openJoinEnds = () => openDialog(() => {
  const [tol, setTol] = createSignal("2");
  const ok = async () => {
    const s = sheet(); if (!s) return false;
    const before = freeEnds();
    const o = await act({ JoinEnds: { sheet: s.id, tol: parseFloat(tol()) } });
    if (!o) return false;
    toast(`Joined ${before - freeEnds()} line ends; ${freeEnds()} left free on this sheet.`, true);
    return true;
  };
  const off = () => { const v = parseFloat(tol()); return v >= 0.1 && v <= 50 ? "" : "Give a distance from 0.1 to 50 mm."; };
  return (
    <Dialog title="Join Ends" ok={ok} okText="Join" okOff={off} help="convert">
      <p class="small">Each free line end on this sheet within this distance of a symbol's free connection, another line or another free end is joined to it. Undo takes it back.</p>
      <label class="small">Within <input class="mono num4" value={tol()} onInput={e => setTol(e.currentTarget.value)} /> mm</label>
      <p class="muted small">{freeEnds()} line ends are free on this sheet now.</p>
    </Dialog>
  );
});

/** Remove Stubs: short lines with a free end go. */
export const openRemoveStubs = () => openDialog(() => {
  const [len, setLen] = createSignal("4");
  const ok = async () => {
    const s = sheet(); if (!s) return false;
    const n0 = (proj()?.lines ?? []).filter(l => l.sheet === s.id).length;
    const o = await act({ RemoveStubs: { sheet: s.id, len: parseFloat(len()) } });
    if (!o) return false;
    toast(`Removed ${n0 - (proj()?.lines ?? []).filter(l => l.sheet === s.id).length} short lines.`, true);
    return true;
  };
  const off = () => { const v = parseFloat(len()); return v >= 0.1 && v <= 50 ? "" : "Give a length from 0.1 to 50 mm."; };
  return (
    <Dialog title="Remove Stubs" ok={ok} okText="Remove" okOff={off} help="convert">
      <p class="small">Lines on this sheet shorter than this with a free end, and nothing hanging on them, are removed: marks the converter read as lines. Undo takes it back.</p>
      <label class="small">Shorter than <input class="mono num4" value={len()} onInput={e => setLen(e.currentTarget.value)} /> mm</label>
    </Dialog>
  );
});
