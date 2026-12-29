// The P&ID checked against its other documents (0.12.2; engine: crossref.rs): the line list,
// instrument index or equipment list workbooks chosen, and the PFD. Every value is the same,
// different, missing on one side or unknown, with the worksheet cell it came from; a row with
// something on the P&ID goes to it. Save writes the review workbook. Nothing in the project changes.
import { For, Show, createMemo, createSignal } from "solid-js";
import { call, openDialog, proj, toast } from "./store";
import { goTo } from "./canvas";
import { Dialog } from "./ui";

interface Finding { doc: string; at: string; kind: string; tag: string; field: string; pid: string; other: string; status: string; note: string; obj: number }
interface Review { docs: string[]; findings: Finding[]; same: number; different: number; missing: number; unknown: number }

const STATUS: [keyof Review & string, string][] = [["different", "Different"], ["missing", "Missing"], ["unknown", "Unknown"], ["same", "Same"]];
const ROWS = 500;

/** Has the project a PFD with streams linked to its lines? */
const hasPfd = () => !!proj()?.sheets.some(s => s.pfd) && !!proj()?.sheets.some(s => !s.pfd && !s.legend);

export const crossReview = async () => {
  const pfd = hasPfd();
  const r = await call<[string[], Review] | null>("cross_review", { pfd });
  if (!r) return;
  openDialog(() => {
    const [paths] = createSignal(r[0]);
    const [rev, setRev] = createSignal<Review>(r[1]);
    const [withPfd, setWithPfd] = createSignal(pfd);
    const [show, setShow] = createSignal<Set<string>>(new Set(["different", "missing", "unknown"]));
    const [q, setQ] = createSignal("");
    const rows = createMemo(() => { const t = q().trim().toLowerCase(); return rev().findings.filter(f => show().has(f.status) && (!t || `${f.tag} ${f.field} ${f.doc} ${f.at}`.toLowerCase().includes(t))); });
    const again = async (p = withPfd()) => { const x = await call<[string[], Review] | null>("cross_review", { paths: paths(), pfd: p }); if (x) setRev(x[1]); };
    const flip = (s: string) => { const v = new Set(show()); if (v.has(s)) v.delete(s); else v.add(s); setShow(v); };
    const go = (f: Finding) => {
      const pr = proj(); if (!pr || !f.obj) return;
      const it = pr.items.find(i => i.obj === f.obj) ?? pr.lines.find(l => l.obj === f.obj);
      if (it) goTo([it.id], it.sheet);
    };
    const save = async () => {
      const at = await call<string | null>("cross_review_save", { paths: paths(), pfd: withPfd() });
      if (at) toast(`The review is saved: ${at}.`, true);
      return false;
    };
    return (
      <Dialog title="The P&ID against its documents" wide ok={save} okText="Save the Review Workbook…" cancel="Close" help="crossref">
        <p>Compared with <b>{rev().docs.join(", ") || "nothing yet"}</b>. Each value is the same in both, different, missing on one side, or unknown (a placeholder, a column with no field here, a value that cannot be read). Nothing in the project changes: decide which document is right and change it there.</p>
        <Show when={hasPfd()}><label class="small"><input type="checkbox" checked={withPfd()} onChange={e => { setWithPfd(e.currentTarget.checked); again(e.currentTarget.checked); }} /> And the PFD (each line's values against its stream)</label></Show>
        <div class="xrchips" role="group" aria-label="Show">
          <For each={STATUS}>{([k, l]) => <button class={`chip xr-${k}`} classList={{ on: show().has(k) }} aria-pressed={show().has(k)} onClick={() => flip(k)}>{l} <b>{rev()[k] as number}</b></button>}</For>
          <input class="xrq" placeholder="Find a tag, line or field" value={q()} onInput={e => setQ(e.currentTarget.value)} />
        </div>
        <div class="hzscroll xrscroll"><table class="tbl small xrtbl"><thead><tr><th>Status</th><th>Document</th><th>Where</th><th>Tag or line</th><th>Field</th><th>On the P&ID</th><th>In the document</th><th>Note</th></tr></thead><tbody>
          <For each={rows().slice(0, ROWS)}>{f => <tr class={`xr-${f.status}`} classList={{ link: !!f.obj }} title={f.obj ? "Show it on the sheet" : ""} onClick={() => go(f)}>
            <td>{f.status}</td><td>{f.doc}</td><td class="mono">{f.at || "—"}</td><td class="mono">{f.tag}</td><td>{f.field}</td><td>{f.pid || "—"}</td><td>{f.other || "—"}</td><td class="muted">{f.note}</td>
          </tr>}</For>
        </tbody></table></div>
        <Show when={rows().length > ROWS}><p class="small muted">The first {ROWS} of {rows().length} are listed; the workbook has them all.</p></Show>
        <Show when={!rows().length}><p class="muted">Nothing to show with these filters.</p></Show>
      </Dialog>
    );
  });
};
