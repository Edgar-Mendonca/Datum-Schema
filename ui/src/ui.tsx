// Small building blocks: icons, menus, dialogs, tabs and form rows.
import { For, Show, JSX, createSignal, onMount, onCleanup, createContext, useContext, untrack } from "solid-js";
import { menu, setMenu, MenuItem as Item, closeDialog, msg, setMsg, setDialogs, openDoc, closeDoc } from "./store";
import { Help } from "./help";

export const Icon = (p: { n: string; size?: number }) => (
  <svg style={p.size ? { width: `${p.size}px`, height: `${p.size}px` } : undefined}><use href={`#i-${p.n}`} /></svg>
);

export const Menu = () => {
  // Open submenus by depth: hovering an item at depth d replaces everything deeper.
  const [subs, setSubs] = createSignal<{ x: number; y: number; px: number; items: Item[] }[]>([]);
  const close = () => { setMenu(null); setSubs([]); };
  const list = (items: Item[], x: number, y: number, depth: number, px = 0): JSX.Element => {
    let el!: HTMLDivElement;
    onMount(() => {
      const r = el.getBoundingClientRect();
      if (r.bottom > innerHeight - 4) el.style.top = `${Math.max(4, innerHeight - r.height - 4)}px`;
      if (r.right > innerWidth - 4) el.style.left = `${Math.max(4, depth ? px - r.width : innerWidth - r.width - 4)}px`;
    });
    return (
      <div class="menu" ref={el} style={{ left: `${x}px`, top: `${y}px` }} onMouseDown={e => e.stopPropagation()} onContextMenu={e => e.preventDefault()}>
        <For each={items}>{it => it === "-" ? <hr /> : (
          <button disabled={it.off} classList={{ on: it.on }}
            onMouseEnter={e => { const r = e.currentTarget.getBoundingClientRect(); setSubs([...subs().slice(0, depth), ...(it.sub ? [{ x: r.right, y: r.top - 4, px: r.left, items: it.sub }] : [])]); }}
            onClick={() => { if (it.sub) return; close(); it.run?.(); }}>
            <i class="tick">{it.on ? "✓" : it.icon ? <Icon n={it.icon} /> : ""}</i><span>{it.label}</span>{it.keys && <kbd>{it.keys}</kbd>}{it.sub && <b class="more">›</b>}
          </button>
        )}</For>
      </div>
    );
  };
  const down = (e: MouseEvent) => { if (!(e.target as HTMLElement).closest?.(".menu")) close(); };
  onMount(() => document.addEventListener("mousedown", down));
  onCleanup(() => document.removeEventListener("mousedown", down));
  return (
    <Show when={menu()}>{m => <>{list(m().items, m().x, m().y, 0)}<For each={subs()}>{(s, i) => list(s.items, s.x, s.y, i() + 1, s.px)}</For></>}</Show>
  );
};

export const Toast = () => (
  <Show when={msg()}>{m => <div id="toast" role="status" classList={{ ok: m().ok, hint: !!m().hint }} onClick={() => setMsg(null)}>{m().text}</div>}</Show>
);

/** The window function a dialog was opened with, and the tab it is shown in (if it was moved to one). */
export const DlgFn = createContext<(() => JSX.Element) | null>(null);
export const InTab = createContext<string | null>(null);

/** A modal dialog. `ok` returns false to keep it open. A wide one can be opened as a tab beside the
 *  sheets instead (its ⧉ button). */
export const Dialog = (p: { title: string; wide?: boolean; children: JSX.Element; ok?: () => boolean | void | Promise<boolean | void>; okOff?: () => string; okText?: string; extra?: JSX.Element; cancel?: string; help?: string }) => {
  const fn = useContext(DlgFn), tab = useContext(InTab);
  const close = () => (tab ? closeDoc(tab) : closeDialog());
  const toTab = () => { if (!fn) return; setDialogs(v => v.filter(x => x !== fn)); openDoc({ id: `win:${Date.now()}:${Math.random()}`, title: p.title, render: fn }); };
  // okOff names what is missing (0.11.9): the button waits, greyed, and says so; no message pops up.
  const done = async () => { if (p.okOff?.()) return; if (!p.ok || (await p.ok()) !== false) close(); };
  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape" && !tab) { e.stopPropagation(); close(); }
    // A window keeps the keyboard (0.11.8): Tab and Shift+Tab go round its own fields.
    if (e.key === "Tab" && !tab) {
      const f = [...el.querySelectorAll<HTMLElement>("input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), button:not([disabled]), [tabindex]:not([tabindex='-1'])")].filter(x => x.offsetParent !== null);
      if (f.length) { const i = f.indexOf(document.activeElement as HTMLElement); if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); } else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0].focus(); } }
    }
    if (e.key === "Enter" && !(e.target instanceof HTMLTextAreaElement) && !(e.target instanceof HTMLButtonElement) && !(e.target instanceof HTMLSelectElement)) { e.preventDefault(); done(); }
  };
  let el!: HTMLDivElement;
  // Closed, the keyboard goes back where it was (the drawing, a list, a field).
  const before = document.activeElement as HTMLElement | null;
  onCleanup(() => { if (!tab && before && before.isConnected && before !== document.body) queueMicrotask(() => { if (!document.querySelector(".ov .dlg")) before.focus({ preventScroll: true }); }); });
  const hid = `dlg-${Math.random().toString(36).slice(2, 8)}`;
  onMount(() => {
    ((el.querySelector("input:not([type=checkbox]),textarea") ?? el.querySelector(".btn.pri") ?? el.querySelector("footer .btn")) as HTMLElement | null)?.focus();
  });
  const body = () => (
    <div class="dlg" classList={{ wide: p.wide, intab: !!tab }} ref={el} onKeyDown={tab ? key : undefined} role={tab ? undefined : "dialog"} aria-modal={tab ? undefined : "true"} aria-labelledby={hid}>
      <header><span id={hid}>{p.title}</span>{p.help && <Help k={p.help} />}<span class="grow" /><Show when={!tab && p.wide && fn}><button class="totab" title="Open in a tab beside the sheets (full size)" onClick={toTab}>⧉</button></Show><button class="x" title={tab ? "Close this tab" : "Close"} onClick={close}>×</button></header>
      <div class="bd">{p.children}</div>
      <footer>{p.extra}<span class="grow" />{p.ok && <button class="btn pri" onClick={done} disabled={!!p.okOff?.()} title={p.okOff?.() || undefined}>{p.okText ?? "OK"}</button>}<button class="btn" onClick={close}>{p.cancel ?? (p.ok ? "Cancel" : "Close")}</button></footer>
    </div>
  );
  const node = untrack(body);
  return tab ? node : <div class="ov" onKeyDown={key}>{node}</div>;
};

export const Tabs = (p: { tabs: [string, string][]; on: string; set: (k: string) => void }) => (
  <div class="dtabs"><For each={p.tabs}>{([k, l]) => <button classList={{ on: p.on === k }} onClick={() => p.set(k)}>{l}</button>}</For></div>
);

export const Row = (p: { label: string; children: JSX.Element }) => <><label>{p.label}</label><div>{p.children}</div></>;
export const Text = (p: { value: string | number | null | undefined; set: (v: string) => void; type?: string; disabled?: boolean; placeholder?: string; list?: string }) => (
  <input type={p.type ?? "text"} value={p.value ?? ""} disabled={p.disabled} placeholder={p.placeholder} list={p.list} onChange={e => p.set(e.currentTarget.value)} />
);
export const Pick = (p: { value: string; set: (v: string) => void; options: (string | [string, string])[]; disabled?: boolean }) => (
  <select disabled={p.disabled} onChange={e => p.set(e.currentTarget.value)}>
    {/* The chosen option is marked `selected` (FAMILY §7: setting value on a select whose options come later shows the first). */}
    <For each={p.options}>{o => typeof o === "string" ? <option value={o} selected={o === p.value}>{o}</option> : <option value={o[0]} selected={o[0] === p.value}>{o[1]}</option>}</For>
  </select>
);
export const Check = (p: { label: string; value: boolean; set: (v: boolean) => void; disabled?: boolean }) => (
  <label class="chk"><input type="checkbox" checked={p.value} disabled={p.disabled} onChange={e => p.set(e.currentTarget.checked)} />{p.label}</label>
);
export const Seg = (p: { options: [string, string][]; value: string; set: (v: string) => void }) => (
  <div class="seg"><For each={p.options}>{([k, l]) => <button classList={{ on: p.value === k }} onClick={() => p.set(k)}>{l}</button>}</For></div>
);
