// Scanned drawings read (0.13.0; engine: scan.rs, the reader: py/datum_scan, bundled Python, no
// internet). Read the Scan's Text keeps the scan's words with it, as one undo step; Tags to Place
// then lists the tags the project lacks. The Updates page says whether the reader is ready.
// 0.13.1: Read the Scan proposes the bubbles, tags and lines it finds, reviewed as a conversion
// is (left out, retagged, another symbol), then added as one undo step.
import { For, Show, createMemo, createSignal } from "solid-js";
import { Out } from "./api";
import { call, lib, openDialog, setOut, sheet, toast } from "./store";
import { Dialog } from "./ui";

interface Found { key: string; what: "symbol" | "line"; tag: string; sym: string; name: string; x: number; y: number; b: [number, number]; kind: string; at: [number, number, number, number]; how: string; conf: number; doubt: string }
interface Proposal { base: number; found: Found[]; notes: string[] }

export const readScan = async () => {
  const s = sheet(); if (!s) return;
  if (!s.underlay) { toast("This sheet has no scan behind it: put one there first (Old Drawing, a PNG or JPEG)."); return; }
  toast("Reading the scan… (the first time, the scan reader is prepared first)");
  const pr = await call<Proposal | null>("scan_propose", { sheet: s.id });
  if (!pr) return;
  if (!pr.found.length) { toast(`Nothing was found on the scan to add.${pr.notes.length ? " " + pr.notes.join(" ") : ""}`, true); return; }
  const sid = s.id;
  openDialog(() => {
    const [drop, setDrop] = createSignal<Set<string>>(new Set());
    const [symOf, setSymOf] = createSignal<Record<string, string>>({});
    const [tagOf, setTagOf] = createSignal<Record<string, string>>({});
    const syms = createMemo(() => (lib()?.symbols ?? []).filter(x => !x.key.startsWith("x.") && x.key !== "unknown").sort((a, b) => a.cat_name.localeCompare(b.cat_name) || a.name.localeCompare(b.name)));
    const n = (w: string) => pr.found.filter(f => f.what === w && !drop().has(f.key)).length;
    const flip = (k: string, on: boolean) => { const d = new Set(drop()); if (on) d.delete(k); else d.add(k); setDrop(d); };
    const ok = async () => {
      const decisions = { reject: [...drop()], sym: Object.fromEntries(Object.entries(symOf()).filter(([k, v]) => v !== pr.found.find(f => f.key === k)?.sym)), tag: Object.fromEntries(Object.entries(tagOf()).filter(([k, v]) => v.trim() !== pr.found.find(f => f.key === k)?.tag)) };
      const o = await call<Out | null>("scan_apply", { sheet: sid, decisions, base: pr.base });
      if (!o) return false;
      setOut(o);
      toast(`Added ${n("symbol")} symbols and ${n("line")} lines from the scan, each remembering where it was read. Move each symbol onto what it names, then check the sheet against the scan. Undo takes them all back.`, true);
      return true;
    };
    return (
      <Dialog title="Read the scan" wide ok={ok} okText={`Add ${n("symbol")} ${n("symbol") === 1 ? "symbol" : "symbols"} and ${n("line")} ${n("line") === 1 ? "line" : "lines"}`} okOff={() => (n("symbol") + n("line") ? "" : "Tick at least one to add.")} cancel="Cancel: nothing added" help="underlay">
        <p><b>{pr.found.length}</b> found on the scan: {pr.found.filter(f => f.what === "symbol").length} tags (instrument bubbles, and tags written beside equipment and valves) and {pr.found.filter(f => f.what === "line").length} straight lines. Those to look at come first. Untick one to leave it out, type another tag or line number, or choose another symbol; then add them all as one step. A scan can be read wrongly: check each against the picture.</p>
        <div class="hzscroll scanrev"><table class="tbl small scantbl"><thead><tr><th>Add</th><th>What</th><th>Tag or line number</th><th>Symbol</th><th>Why look</th><th>Read from</th></tr></thead><tbody>
          <For each={pr.found}>{f => <tr classList={{ off: drop().has(f.key) }} data-key={f.key} data-what={f.what}>
            <td><input type="checkbox" aria-label={`Add ${f.tag || f.what}`} checked={!drop().has(f.key)} onChange={e => flip(f.key, e.currentTarget.checked)} /></td>
            <td>{f.what === "symbol" ? f.name : f.kind === "electric" ? "Signal line" : "Process line"}</td>
            <td><input class="mono scantag" value={tagOf()[f.key] ?? f.tag} placeholder={f.what === "line" ? "no number" : "no tag"} maxLength={60} disabled={drop().has(f.key)} onInput={e => setTagOf({ ...tagOf(), [f.key]: e.currentTarget.value })} /></td>
            <td><Show when={f.what === "symbol"} fallback={<span class="muted">—</span>}><select value={symOf()[f.key] ?? f.sym} disabled={drop().has(f.key)} onChange={e => setSymOf({ ...symOf(), [f.key]: e.currentTarget.value })}><For each={syms()}>{x => <option value={x.key} selected={x.key === (symOf()[f.key] ?? f.sym)}>{x.cat_name} · {x.name}</option>}</For></select></Show></td>
            <td class="warn">{f.doubt}</td>
            <td class="muted">{f.how}</td>
          </tr>}</For>
        </tbody></table></div>
        <For each={pr.notes}>{x => <p class="small muted">{x}</p>}</For>
      </Dialog>
    );
  });
};

export const readScanText = async () => {
  const s = sheet(); if (!s) return;
  if (!s.underlay) { toast("This sheet has no scan behind it: put one there first (Old Drawing, a PNG or JPEG)."); return; }
  toast("Reading the scan… (the first time, the scan reader is prepared first)");
  const r = await call<[Out, number] | null>("scan_read", { sheet: s.id });
  if (!r) return;
  setOut(r[0]);
  toast(`Read ${r[1]} ${r[1] === 1 ? "word" : "words"} from the scan; they are kept with it. Tags to Place lists the tags the project lacks. Undo takes the words back.`, true);
  import("./placetags").then(m => m.openTagsToPlace());
};

interface Engine { python: string; opencv: string; onnxruntime: string; ocr: string; runtime: number }

/** The scan reader's state, on the Updates page. */
export const ScanCard = () => {
  const [st, setSt] = createSignal<Engine | null>(null);
  const [busy, setBusy] = createSignal(false);
  const test = async () => { setBusy(true); const r = await call<Engine | null>("scan_engine", {}); setBusy(false); if (r) setSt(r); };
  return (
    <div class="card scancard">
      <h3>Scan reader</h3>
      <p class="muted small">Reads the words in scanned drawings. It is inside the installer and works with no internet; the first use prepares it once.</p>
      <Show when={st()} fallback={<button class="btn" disabled={busy()} onClick={test}>{busy() ? "Starting the scan reader…" : "Check the scan reader"}</button>}>{e => <p class="small scanok">Ready: Python {e().python}, OpenCV {e().opencv}, ONNX Runtime {e().onnxruntime}, OCR {e().ocr} (pack {e().runtime}).</p>}</Show>
    </div>
  );
};
