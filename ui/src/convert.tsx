// Old P&IDs turned into live sheets (engine: convert.rs): read a DXF or PDF, choose a PDF's pages
// (each becomes a sheet, numbered from its title block), review which symbol each block or recognised
// shape becomes, then convert, with the old drawing behind each sheet. The conversion runs off the
// window's thread: it shows how far it is, and Cancel stops it with nothing converted (0.11.10).
// What it finds is reviewed before anything goes in (0.12.1).
import { For, Show, createMemo, createSignal, onCleanup } from "solid-js";
import { call, lib, openDialog, setOut, setSheetId, setBackstage, toast } from "./store";
import { Out, invoke, listen } from "./api";
import { Dialog } from "./ui";

interface BlockUse { block: string; count: number; sym: string; how: string; sample: string }
export interface PageInfo { n: number; w_mm: number; h_mm: number; number: string; title: string; rev: string; thumb: string; paths: number; texts: number; images: number }
interface Scan { blocks: BlockUse[]; lines: number; texts: number; warnings: string[]; pages: PageInfo[]; files?: string[] }
interface FileReport { name: string; sheets: number[]; symbols: number; lines: number; line_numbers: number; open_ends: number; number: string; error: string }
// What a conversion would place, for review before it goes in (0.12.1).
interface Proposed { key: string; id: number; sheet: string; sym: string; name: string; tag: string; how: string; tag_how: string; x: number; y: number; doubt: string }
interface Proposal { base: number; symbols: Proposed[]; lines: number; sheets: number; notes: string[] }
interface Report { sheet: number; sheets: number[]; symbols: number; tagged: number; lines: number; open_ends: number; split: number; line_numbers: number; notes: string[]; files?: FileReport[] }

/** A page's paper size by name, when it is one. */
const paper = (w: number, h: number) => {
  const [a, b] = [Math.max(w, h), Math.min(w, h)];
  const named: [string, number, number][] = [["A0", 1189, 841], ["A1", 841, 594], ["A2", 594, 420], ["A3", 420, 297], ["A4", 297, 210]];
  return named.find(([, x, y]) => Math.abs(a - x) < 6 && Math.abs(b - y) < 6)?.[0] ?? `${Math.round(w)} × ${Math.round(h)} mm`;
};

export const convertDrawing = async () => {
  const r = await call<[string, Scan] | null>("convert_scan", { path: null });
  if (!r) return;
  const [name, scan] = r;
  openDialog(() => {
    const [map, setMap] = createSignal<Record<string, string>>(Object.fromEntries(scan.blocks.map(b => [b.block, b.sym])));
    const syms = createMemo(() => (lib()?.symbols ?? []).filter(s => !s.key.startsWith("x.") && s.key !== "unknown").sort((a, b) => a.cat_name.localeCompare(b.cat_name) || a.name.localeCompare(b.name)));
    const mapped = () => scan.blocks.filter(b => map()[b.block]).reduce((n, b) => n + b.count, 0);
    const pages = scan.pages ?? [];
    // A set of drawings read together (0.11.24): each becomes a sheet of its own, the review shared.
    const files = scan.files ?? [];
    // How each page looks on its sheet (0.11.14): editable drawing objects, its picture, or both.
    const [look, setLook] = createSignal<"drawing" | "picture" | "both" | "only">("drawing");
    const [picked, setPicked] = createSignal<number[]>(pages.map(p => p.n));
    const on = (n: number) => picked().includes(n);
    const flip = (n: number) => setPicked(v => (v.includes(n) ? v.filter(x => x !== n) : [...v, n].sort((a, b) => a - b)));
    // How far the conversion is (pages done, pages), while it runs.
    const [busy, setBusy] = createSignal<[number, number] | null>(null);
    let stop: (() => void) | undefined;
    listen("convert-progress", (p: [number, number]) => { if (busy()) setBusy(p); })?.then(f => (stop = f));
    // Closed while it runs (Cancel, ×, Esc): the conversion stops, nothing converted.
    onCleanup(() => { stop?.(); if (busy()) invoke("convert_cancel", {}).catch(() => {}); });
    // Reviewed before it goes in (0.12.1): first what it finds, each symbol left as drawing,
    // retagged or placed as another symbol, then all of it added as one undo step.
    const [prop, setProp] = createSignal<Proposal | null>(null);
    const [drop, setDrop] = createSignal<Set<string>>(new Set());
    const [symOf, setSymOf] = createSignal<Record<string, string>>({});
    const [tagOf, setTagOf] = createSignal<Record<string, string>>({});
    const [all, setAll] = createSignal(false);
    const ROWS = 400;
    const shown = createMemo(() => { const v = prop()?.symbols ?? []; return all() ? v : v.filter(x => x.doubt); });
    const review = async () => {
      setBusy([0, files.length || (pages.length ? picked().length : 1)]);
      const r = await call<Proposal | null>("convert_propose", { map: map(), pages: pages.length ? picked() : null, look: look() });
      setBusy(null);
      if (!r) return false;
      setDrop(new Set<string>()); setSymOf({}); setTagOf({}); setAll(!r.symbols.some(x => x.doubt));
      setProp(r);
      return false;
    };
    const ok = async () => {
      const pr = prop();
      if (!pr) return review();
      const decisions = { reject: [...drop()], sym: Object.fromEntries(Object.entries(symOf()).filter(([k, v]) => v !== pr.symbols.find(x => x.key === k)?.sym)), tag: Object.fromEntries(Object.entries(tagOf()).filter(([k, v]) => v.trim().toUpperCase() !== pr.symbols.find(x => x.key === k)?.tag)) };
      setBusy([0, files.length || (pages.length ? picked().length : 1)]);
      const o = await call<[Out, Report] | null>("convert_apply", { map: map(), pages: pages.length ? picked() : null, look: look(), decisions, base: pr.base });
      setBusy(null);
      if (!o) return false;
      const [out, rep] = o;
      setOut(out); setBackstage(null); setSheetId(rep.sheet, true);
      const n = rep.sheets?.length ?? 1;
      if (files.length) {
        const bad = (rep.files ?? []).filter(f => f.error);
        toast(`Converted ${files.length - bad.length} of ${files.length} drawings into ${n} sheets: ${rep.symbols} symbols, ${rep.lines} lines, ${rep.line_numbers} line numbers; ${rep.open_ends} ends left open.${bad.length ? ` Not converted: ${bad.map(f => f.name).join(", ")}.` : ""} Checks lists what is left to finish.`, true);
        return true;
      }
      toast(`Converted${n > 1 ? ` into ${n} sheets` : ""}: ${rep.symbols} symbols, ${rep.lines} lines, ${rep.line_numbers} line numbers; ${rep.open_ends} ends left open. ${look() === "picture" ? `The old drawing is behind ${n > 1 ? "each sheet" : "the sheet"}` : pages.length ? `Each page's lines, text and pictures are drawing objects you can change` : `The drawing's lines, text and fills are drawing objects in its own colours and layers`}; Checks lists what is left to finish.`, true);
      return true;
    };
    const adding = () => { const pr = prop(); return pr ? pr.symbols.length - drop().size : 0; };
    const okText = () => prop() ? `Add ${adding()} ${adding() === 1 ? "symbol" : "symbols"} and ${prop()!.lines} lines to the project` : `Review ${files.length ? `${files.length} drawings` : pages.length > 1 ? (picked().length === 1 ? "1 page" : `${picked().length} pages`) : "the drawing"} before it goes in`;
    const okOff = () => (busy() ? "Converting…" : pages.length && !picked().length ? "Tick at least one page to convert." : "");
    const progress = () => { const b = busy(); return b ? (b[1] > 1 ? `Converting ${files.length ? "drawing" : "page"} ${Math.min(b[0] + 1, b[1])} of ${b[1]}…` : "Converting…") : ""; };
    return (
      <Dialog title={`Convert ${name}`} wide ok={ok} okText={okText()} cancel={prop() ? "Cancel: nothing added" : undefined} okOff={okOff} help="convert"
        extra={<Show when={busy()}>{b => <span class="cvprog" role="status"><span class="bar"><i style={{ width: `${(100 * b()[0]) / Math.max(1, b()[1])}%` }} /></span>{progress()}</span>}</Show>}>
        <Show when={prop()}>{pr => <div class="cvrev">
          <p><b>{pr().symbols.length}</b> symbols and <b>{pr().lines}</b> lines found{pr().sheets > 1 ? ` on ${pr().sheets} sheets` : ""}; <b>{pr().symbols.filter(x => x.doubt).length}</b> to look at (no tag, recognised by their shape, or a tag read from text beside them). Untick one to leave it as drawing, change its tag or symbol, then add them all as one step (one undo takes it back). <button class="link" onClick={() => setProp(null)} disabled={!!busy()}>Back to the blocks</button></p>
          <label class="small"><input type="checkbox" checked={all()} onChange={e => setAll(e.currentTarget.checked)} /> Show every symbol, not only those to look at</label>
          <div class="hzscroll"><table class="tbl small cvrevt"><thead><tr><th>Add</th><th>Sheet</th><th>Tag</th><th>Symbol</th><th>Why look</th><th>Read from</th></tr></thead><tbody>
            <For each={shown().slice(0, ROWS)}>{x => <tr classList={{ off: drop().has(x.key) }} data-key={x.key}>
              <td><input type="checkbox" aria-label={`Add ${x.tag || x.name}`} checked={!drop().has(x.key)} onChange={e => { const d = new Set(drop()); if (e.currentTarget.checked) d.delete(x.key); else d.add(x.key); setDrop(d); }} /></td>
              <td class="mono">{x.sheet}</td>
              <td><input class="mono cvtag" value={tagOf()[x.key] ?? x.tag} placeholder="no tag" maxLength={40} disabled={drop().has(x.key)} onInput={e => setTagOf({ ...tagOf(), [x.key]: e.currentTarget.value })} /></td>
              <td><select value={symOf()[x.key] ?? x.sym} disabled={drop().has(x.key)} onChange={e => setSymOf({ ...symOf(), [x.key]: e.currentTarget.value })}><For each={syms()}>{s => <option value={s.key} selected={s.key === (symOf()[x.key] ?? x.sym)}>{s.cat_name} · {s.name}</option>}</For></select></td>
              <td class="warn">{x.doubt}</td>
              <td class="muted">{x.how}{x.tag_how ? `; tag from ${x.tag_how}` : ""}</td>
            </tr>}</For>
          </tbody></table></div>
          <Show when={shown().length > ROWS}><p class="small muted">The first {ROWS} of {shown().length} are listed; the rest go in as found.</p></Show>
          <For each={pr().notes}>{n => <p class="small muted">{n}</p>}</For>
        </div>}</Show>
        <Show when={!prop()}>
        <Show when={files.length > 0}>
          <div class="cvfiles"><p><b>{files.length}</b> drawings, each to a sheet of its own, numbered from its title block; the blocks of all of them are reviewed together below.</p>
            <ol class="small mono">{files.map(f => <li>{f}</li>)}</ol></div>
        </Show>
        <Show when={pages.length === 0}>
          <div class="cvlook" role="radiogroup" aria-label="How the drawing comes in">
            <For each={[["drawing", "Drawing with live plant", "The drawing as it looks in the file (its colours, line types, widths, text and layers) as drawing objects, with the symbols and pipes it shows converted on top"], ["only", "Drawing only", "The drawing as it looks in the file, nothing converted yet: to look at, print, or finish by hand"], ["picture", "Lines behind", "Converted symbols and pipes, the old drawing's lines faintly behind the sheet (as before 0.11.21)"]] as const}>{([k, l, t]) =>
              <label title={t}><input type="radio" name="cvlook" checked={look() === k} onChange={() => setLook(k)} /> <b>{l}</b></label>}</For>
          </div>
        </Show>
        <Show when={pages.length > 0}>
          <div class="cvlook" role="radiogroup" aria-label="How each page looks on its sheet">
            <For each={[["drawing", "As a drawing", "Every line, text, fill and logo of the page as drawing objects you can pick, move, delete and edit, looking as it did"], ["picture", "As a picture behind", "The page faintly behind the sheet, to compare and trace over"], ["both", "Both", "The drawing, with the page's picture faintly behind it"]] as const}>{([k, l, t]) =>
              <label title={t}><input type="radio" name="cvlook" checked={look() === k} onChange={() => setLook(k)} /> <b>{l}</b></label>}</For>
          </div>
          <div class="cvpages">
            <p><b>{pages.length}</b> {pages.length === 1 ? "page" : "pages"}: each one ticked becomes a sheet of its own, numbered and titled from its title block, with the page itself (logos, stamps and all) faintly behind it. <Show when={pages.length > 1}><button class="link" onClick={() => setPicked(pages.map(p => p.n))}>All</button> · <button class="link" onClick={() => setPicked([])}>None</button></Show></p>
            <div class="pgrid">
              <For each={pages}>{p => (
                <label class="pg" classList={{ off: !on(p.n) }} title={p.title || `Page ${p.n + 1}`}>
                  <img src={p.thumb} alt={`Page ${p.n + 1}`} draggable={false} />
                  <span class="pgh"><input type="checkbox" checked={on(p.n)} onChange={() => flip(p.n)} disabled={!!busy()} /> <b>Page {p.n + 1}</b> <span class="muted">{paper(p.w_mm, p.h_mm)}</span></span>
                  <span class="mono small">{p.number || <i class="muted">no number found</i>}{p.rev ? ` · Rev ${p.rev}` : ""}</span>
                  <span class="small pgt">{p.title}</span>
                  <Show when={p.paths === 0 && p.images > 0}><span class="small warn">A scan: nothing to convert, only its picture.</span></Show>
                </label>
              )}</For>
            </div>
          </div>
        </Show>
        <p><b>{scan.blocks.length}</b> {scan.blocks.length === 1 ? "kind" : "kinds"} of block ({scan.blocks.reduce((n, b) => n + b.count, 0)} placed, <b>{mapped()}</b> to become symbols), <b>{scan.lines}</b> lines, <b>{scan.texts}</b> texts.</p>
        <For each={scan.warnings}>{w => <p class="small warn">{w}</p>}</For>
        <div class="hzscroll"><table class="tbl small cvtbl"><thead><tr><th>Block</th><th>Placed</th><th>A tag on one</th><th>Becomes</th><th>Chosen by</th></tr></thead><tbody>
          <For each={scan.blocks}>{b => <tr classList={{ warn: !map()[b.block] }}>
            <td class="mono">{b.block.startsWith("~") ? <i>a drawn shape</i> : b.block}</td><td class="num">{b.count}</td><td class="mono">{b.sample || "—"}</td>
            <td><select value={map()[b.block] ?? ""} onChange={e => setMap({ ...map(), [b.block]: e.currentTarget.value })}><option value="">Leave out</option><For each={syms()}>{s => <option value={s.key} selected={s.key === map()[b.block]}>{s.cat_name} · {s.name}</option>}</For></select></td>
            <td class="muted">{map()[b.block] !== b.sym ? "you" : b.how === "library" ? "a symbol library" : b.how === "name" ? "the block's name" : b.how === "shape" ? "its shape" : "—"}</td>
          </tr>}</For>
        </tbody></table></div>
        <p class="muted small">{pages.length > 1 ? "Each new sheet gets" : "The new sheet gets"} the blocks (and the instrument bubbles, bow-tie valves and pumps drawn as loose lines, recognised by their shape) as symbols where they were, with their tags (from the blocks' attributes or the nearest tag-like text), the drawing's lines joined to the symbols' nozzles, valves drawn over a line set into it, and line numbers read from the text beside the lines. The old drawing stays faintly behind the sheet to compare; hide it in the Inspector when done. Nothing goes in until you have reviewed what it finds; undo then takes the whole conversion back, every page at once.</p>
        </Show>
      </Dialog>
    );
  });
};
