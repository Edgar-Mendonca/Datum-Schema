// A client's own lists read into the plant (0.11.22; engine: clientlist.rs): an instrument index,
// equipment list, line list or tie-in schedule made elsewhere. The engine finds each worksheet's
// header row, proposes what each column fills and matches the rows to the plant by tag, line number
// or tie-in point; the window shows that, lets the mapping be changed and read again, and writes the
// ticked values (and, if asked, the rows with nothing drawn as objects to place later) as one edit.
import { For, Show, createMemo, createSignal } from "solid-js";
import { ClientPlan, SheetMap } from "./api";
import { call, act, openDialog, toast } from "./store";
import { Dialog } from "./ui";

const KINDS: [string, string][] = [["instruments", "Instrument index"], ["equipment", "Equipment list"], ["lines", "Line list"], ["tieins", "Tie-in schedule"], ["other", "Not read"]];

/** Reads a client's list workbook (the file picker; `path` stands in for it in the test server). */
export const importClientList = async (path = "") => {
  const r = await call<[string, ClientPlan] | null>("import_client_list", path ? { path } : {});
  if (r) clientDialog(r[0], r[1]);
};

const clientDialog = (path: string, first: ClientPlan) => {
  openDialog(() => {
    const [plan, setPlan] = createSignal<ClientPlan>(first);
    const [maps, setMaps] = createSignal<SheetMap[]>(first.maps);
    const [create, setCreate] = createSignal(false);
    const [fields, setFields] = createSignal<Record<string, [string, string, string][]>>({});
    const [busy, setBusy] = createSignal(false);
    for (const [k] of KINDS) if (k !== "other") call<[string, string, string][]>("client_list_fields", { kind: k }).then(f => f && setFields(v => ({ ...v, [k]: f })));
    const sets = createMemo(() => plan().changes.filter(c => c.kind === "set"));
    const holds = createMemo(() => plan().changes.filter(c => c.kind === "hold" as string || c.kind === "conflict" || c.kind === "bad"));
    const [on, setOn] = createSignal<boolean[]>(first.changes.filter(c => c.kind === "set").map(() => true));
    const n = createMemo(() => on().filter(Boolean).length + (create() ? plan().new_objects.length : 0));
    // The mapping changed, or "make objects" ticked: read again.
    const again = async (m = maps(), c = create()) => {
      setBusy(true);
      const r = await call<[string, ClientPlan] | null>("import_client_list", { path, maps: m, create: c });
      setBusy(false);
      if (r) { setPlan(r[1]); setMaps(r[1].maps); setOn(r[1].changes.filter(x => x.kind === "set").map(() => true)); }
    };
    const setCol = (si: number, ci: number, key: string) => { const m = maps().map((x, i) => (i === si ? { ...x, cols: x.cols.map((c, j) => (j === ci ? { ...c, key } : c)) } : x)); setMaps(m); again(m); };
    const setKind = (si: number, kind: string) => { const m = maps().map((x, i) => (i === si ? { ...x, kind } : x)); setMaps(m); again(m); };
    const ok = async () => {
      const ops: object[] = sets().filter((_, i) => on()[i]).map(c => ({ SetData: { ids: [c.obj], key: c.key, val: c.val } }));
      if (create()) for (const o of plan().new_objects) ops.push({ AddObject: { class: o.class, tag: o.tag, data: o.data } });
      if (!ops.length) return true;
      const r = await act({ Batch: { ops } });
      if (r) toast(`Read from the lists: ${ops.length} ${ops.length === 1 ? "change" : "changes"}. Undo takes them all back.`, true);
      return !!r;
    };
    const p = plan;
    return (
      <Dialog title="Read the project's lists from Excel" wide ok={ok} okText={busy() ? "Reading…" : `Write ${n()} ${n() === 1 ? "change" : "changes"}`} help="clientlist">
        <p class="imsum" role="status">
          <b>{p().rows}</b> rows read · <b>{p().matched.length}</b> matched to the plant · <span classList={{ warnline: p().no_object.length > 0 }}>{p().no_object.length} with nothing drawn</span> · {p().no_row.length} drawn but not in the lists · {p().open} open items (HOLD, TBA, XXXX, blank) · {p().same} already the same
        </p>
        <h4>What each worksheet is, and what its columns fill</h4>
        <For each={maps()}>{(m, si) => (
          <details class="clmap" open={m.kind !== "other"}>
            <summary><b>{m.sheet}</b> · <select value={m.kind} onChange={e => setKind(si(), e.currentTarget.value)} onClick={e => e.stopPropagation()}><For each={KINDS}>{([k, l]) => <option value={k}>{l}</option>}</For></select>{m.header !== null ? <span class="muted"> · header on row {m.header + 1}</span> : <span class="muted"> · no header row found</span>}</summary>
            <Show when={m.kind !== "other"}>
              <table class="tbl small"><thead><tr><th>Column</th><th>Fills</th><th>Unit</th></tr></thead><tbody>
                <For each={m.cols}>{(c, ci) => (
                  <tr><td>{c.header}</td><td><select value={c.key} onChange={e => setCol(si(), ci(), e.currentTarget.value)}>
                    <option value="">(not read)</option><option value="#id">Tag, line number or tie-in point</option>
                    <Show when={c.key && c.key !== "#id" && !(fields()[m.kind] ?? []).some(f => f[0] === c.key)}><option value={c.key}>{c.key}</option></Show>
                    <For each={fields()[m.kind] ?? []}>{f => <option value={f[0]}>{f[1]}</option>}</For>
                  </select></td><td class="muted">{c.unit}</td></tr>
                )}</For>
              </tbody></table>
            </Show>
          </details>
        )}</For>
        <Show when={sets().length}>
          <h4>Values to write <button class="btn sm" onClick={() => setOn(on().map(() => !on().every(Boolean)))}>{on().every(Boolean) ? "Untick all" : "Tick all"}</button></h4>
          <table class="tbl small imtbl"><thead><tr><th /><th>Tag</th><th>Value</th><th>Now</th><th>From the list</th></tr></thead><tbody>
            <For each={sets()}>{(c, i) => <tr><td><input type="checkbox" checked={on()[i()]} onChange={e => setOn(on().map((x, j) => (j === i() ? e.currentTarget.checked : x)))} /></td><td class="mono">{c.tag}</td><td>{c.label}</td><td class="muted">{c.old || "—"}</td><td><b>{c.new}</b>{c.note ? <span class="muted"> · {c.note}</span> : ""}</td></tr>}</For>
          </tbody></table>
        </Show>
        <Show when={holds().length}>
          <details><summary><b>{holds().length}</b> not written (placeholders, conflicts, values that cannot be used)</summary>
            <table class="tbl small imtbl"><thead><tr><th>Tag</th><th>Value</th><th>Now</th><th>The list says</th><th>Why</th></tr></thead><tbody>
              <For each={holds()}>{c => <tr class={c.kind}><td class="mono">{c.tag}</td><td>{c.label}</td><td>{c.old || "—"}</td><td>{c.new}</td><td class="muted">{c.note}</td></tr>}</For>
            </tbody></table>
          </details>
        </Show>
        <Show when={p().no_object.length}>
          <details><summary><b>{p().no_object.length}</b> rows with nothing drawn</summary>
            <p class="small mono">{p().no_object.map(h => h.id || `${h.sheet} row ${h.row + 1}`).join(", ")}</p>
          </details>
          <label class="small"><input type="checkbox" checked={create()} onChange={e => { setCreate(e.currentTarget.checked); again(maps(), e.currentTarget.checked); }} /> Make the instruments and equipment with nothing drawn as objects to place later ({p().new_objects.length}; Tags to Place and the tag register list them)</label>
        </Show>
        <Show when={p().no_row.length}>
          <details><summary><b>{p().no_row.length}</b> drawn but not in the lists</summary>
            <p class="small mono">{p().no_row.map(x => x.tag).join(", ")}</p>
          </details>
        </Show>
        <p class="muted small">A placeholder (HOLD, TBA, XXXX) or a blank cell never replaces a value. Numbers are converted from the unit in the cell, else the column's. Undo takes the whole read back.</p>
      </Dialog>
    );
  });
};
