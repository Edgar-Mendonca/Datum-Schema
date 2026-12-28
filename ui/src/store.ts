// Window state: the open project, the open sheet, what the engine works out from it (the sheet's
// drawing, the checks, the hydraulics), the selection, the drawing tool, menus, dialogs and messages.
import type { ColourMode } from "./colours";
import { on, createEffect, createRoot, createSignal, createMemo, batch, JSX } from "solid-js";
import { invoke, Out, Options, Project, Derived, Library, SymInfo, Kind, NoteKind, Item, Line, Obj, LibView, SymLibrary } from "./api";

export const [out, setOutRaw] = createSignal<Out | null>(null);
export const proj = (): Project | undefined => out()?.p;
export const [sheetId, setSheetIdRaw] = createSignal(0);
export const [derived, setDerived] = createSignal<Derived | null>(null);
export const [lib, setLib] = createSignal<Library | null>(null);
/** A region outlined on a sheet for a moment (Show where, 0.12.0): sheet mm x0, y0, x1, y1. */
export const [flash, setFlash] = createSignal<{ sheet: number; at: [number, number, number, number] } | null>(null);
/** The symbol libraries on this computer. */
export const [libs, setLibs] = createSignal<LibView[]>([]);
/** Reads the libraries again (and the symbols, which include theirs). */
export const refreshLibs = async () => {
  try {
    setLibs(await invoke<LibView[]>("libraries"));
    setLib(await invoke<Library>("library"));
  } catch (e) { toast(String(e)); }
};
/** Every library the user can use here: those on this computer and those kept in this project,
 *  one entry for a library that is both (by its id), with where it lives and whether it is ticked. */
export type LibEntry = { library: SymLibrary; file: string; onComputer: boolean; inProject: boolean; shown: boolean; svgs: string[] };
export const allLibs = (): LibEntry[] => {
  const st = out()?.p.settings, off = new Set(st?.libs_off ?? []);
  const svgOf = (k: string) => lib()?.symbols.find(s => s.key === k)?.svg ?? "";
  const idOf = (l: SymLibrary) => l.id || l.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  const v: LibEntry[] = libs().map(x => ({ library: x.library, file: x.file, onComputer: true, inProject: false, shown: !off.has(idOf(x.library)), svgs: x.svgs }));
  for (const l of st?.libraries ?? []) {
    const e = v.find(x => idOf(x.library) === idOf(l));
    if (e) { e.inProject = true; e.library = l; }
    else v.push({ library: l, file: "", onComputer: false, inProject: true, shown: !off.has(idOf(l)), svgs: l.symbols.map(s => svgOf(s.key)) });
  }
  return v.sort((a, b) => a.library.name.localeCompare(b.library.name));
};
/** Old drawings behind sheets, as SVG, by fingerprint: fetched once each. */
export const [bgs, setBgs] = createSignal<Record<string, string>>({});
const bgWant = new Set<string>();
/** What is left to convert of a sheet's old drawing (0.11.12): shown in orange on request. */
export const [showRest, setShowRest] = createSignal(false);
export const [rests, setRests] = createSignal<Record<string, string>>({});
const restWant = new Set<string>();
export const loadRest = async (sheet: number, rev: string) => {
  if (restWant.has(rev)) return;
  restWant.add(rev);
  try { const s = await invoke<string>("underlay_rest", { sheet }); setRests({ ...rests(), [rev]: s }); } catch { restWant.delete(rev); }
};
/** How much of a converted page is part of the sheet (0–1), if it was converted here. */
export const convertedOf = (u: { total?: number; rest_len?: number } | null | undefined) => (u?.total ? Math.min(1, Math.max(0, 1 - (u.rest_len ?? 0) / u.total)) : undefined);
export const loadBg = async (sheet: number, rev: string) => {
  if (bgWant.has(rev)) return;
  bgWant.add(rev);
  try { const s = await invoke<string>("underlay_svg", { sheet }); setBgs({ ...bgs(), [rev]: s }); } catch { bgWant.delete(rev); }
};
const symMap = createMemo(() => new Map((lib()?.symbols ?? []).map(s => [s.key, s])));
export const symOf = (k: string): SymInfo | undefined => symMap().get(k);
export const sheet = () => proj()?.sheets.find(s => s.id === sheetId()) ?? proj()?.sheets[0];
/** A sheet's drawing layer (0.11.14), as the engine draws it, by fingerprint: fetched once each. */
export interface DrawLayer { name: string; show: boolean; lock: boolean }
export interface DrawingView { svg: string; boxes: [number, [number, number, number, number]][]; layers: DrawLayer[]; counts: number[] }
export const [drawings, setDrawings] = createSignal<Record<string, DrawingView>>({});
const drawWant = new Set<string>();
export const loadDrawing = async (sheet: number, rev: string) => {
  if (!rev || drawWant.has(rev)) return;
  drawWant.add(rev);
  try { const v = await invoke<DrawingView>("sheet_drawing", { sheet }); setDrawings({ ...drawings(), [rev]: v }); } catch { drawWant.delete(rev); }
};
/** The open sheet's drawing, if it has one and it is fetched. */
export const drawingNow = () => { const s = sheet(); return s?.drawing_rev ? drawings()[s.drawing_rev] : undefined; };
/** Is this id a drawing object of the open sheet? */
const shapeIds = createMemo(() => new Set((drawingNow()?.boxes ?? []).map(b => b[0])));
export const isShape = (id: number) => shapeIds().has(id);

export const itemOf = (id: number): Item | undefined => proj()?.items.find(i => i.id === id);
export const lineOf = (id: number): Line | undefined => proj()?.lines.find(l => l.id === id);
export const objOf = (id: number): Obj | undefined => proj()?.objects.find(o => o.id === id);

let seq = 0;
/** After a project is opened (or a sheet changes), the next drawing from the engine is fitted. */
let wantFit = false;
let fitHook = () => {};
export const onFit = (f: () => void) => { fitHook = f; };
/** Asks the engine for the open sheet's drawing, the checks and the hydraulics. */
export const refresh = async () => {
  const n = ++seq, s = sheet()?.id ?? 0;
  try { const d = await invoke<Derived>("derived", { sheet: s }); if (n === seq) { setDerived(d); if (wantFit) { wantFit = false; requestAnimationFrame(() => fitHook()); } } }
  catch (e) { toast(String(e)); }
};
export const setSheetId = (id: number, fitIt = false) => {
  wantFit = fitIt || id !== sheetId();
  // A selected line's number stays highlighted on the other sheets.
  const one = sel().length === 1 ? derived()?.numbers[sel()[0]] : "";
  batch(() => { if (one) setHiNumber(one); setSheetIdRaw(id); setSel([]); });
  refresh();
};

export const setOut = (o: Out | null | undefined) => {
  if (!o) return;
  const keepShapes = new Set(sel().filter(isShape));
  // A symbol the window does not know yet (a nozzle just added, a project's own): read them again.
  if (lib() && (o.p.items.some(i => !symMap().has(i.sym)) || (o.p.settings.libraries ?? []).some(l => l.symbols.some(s => !symMap().has(s.key))))) void refreshLibs();
  batch(() => {
    setOutRaw(o);
    if (!o.p.sheets.some(s => s.id === sheetId())) setSheetIdRaw(o.p.sheets[0]?.id ?? 0);
    // Drop selected things that no longer exist (deleted or undone away); picked drawing objects
    // stay (their drawing is fetched again after a change).
    const ids = new Set([...o.p.items, ...o.p.lines, ...o.p.notes].map(x => x.id));
    const s = sel().filter(id => ids.has(id) || keepShapes.has(id));
    if (s.length !== sel().length) setSel(s);
  });
  refresh();
  if (o.warnings?.length) toast(`Opened with repairs: ${o.warnings.join(" ")}`);
};

/** auto, light or dark; auto follows Windows. */
export const [theme, setThemeRaw] = createSignal("auto");
const darkMq = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: dark)") : null;
export const applyTheme = () => { document.documentElement.dataset.theme = theme() === "auto" ? (darkMq?.matches ? "dark" : "light") : theme(); };
darkMq?.addEventListener("change", () => theme() === "auto" && applyTheme());
export const setTheme = (t: string) => { setThemeRaw(t); applyTheme(); const o = { ...opts(), theme: t }; setOpts(o); invoke("set_options", { opts: o }).catch(() => {}); };
export const [opts, setOpts] = createSignal<Options>({ autosave: 5, beta: false, theme: "auto", openLast: false, units: "SI", grid: true, paper: "sheet", company: "", user: "", defaults: null });

export const [backstage, setBackstage] = createSignal<string | null>("home");
export const [tab, setTab] = createSignal("home");
/** The ribbon folded to its tab row (0.11.4): the user's choice ("open", "min") or, by default, folded
 *  when the window is short (under 760 px), where its 92 px are better spent on the drawing. A tab
 *  clicked while folded shows the ribbon over the drawing until a command is run or the user clicks
 *  elsewhere. */
export const [ribbonPref, setRibbonPrefRaw] = createSignal<string>((() => { try { return localStorage.getItem("ds.ribbon") ?? "auto"; } catch { return "auto"; } })());
export const [winH, setWinH] = createSignal(typeof window === "undefined" ? 900 : window.innerHeight);
if (typeof window !== "undefined") window.addEventListener("resize", () => setWinH(window.innerHeight));
export const ribbonFolded = () => ribbonPref() === "min" || (ribbonPref() === "auto" && winH() < 760);
export const [ribbonPeek, setRibbonPeek] = createSignal(false);
export const toggleRibbon = () => {
  const v = ribbonFolded() ? "open" : "min";
  setRibbonPrefRaw(v); setRibbonPeek(false);
  try { localStorage.setItem("ds.ribbon", v); } catch { /* private window */ }
  queueMicrotask(() => window.dispatchEvent(new Event("resize")));
};

// ---------- selection and tools ----------
/** Selected items, lines and notes (ids are unique across all three). */
export const [sel, setSel] = createSignal<number[]>([]);
export type Tool = { k: "select" } | { k: "boxsym" } | { k: "line"; kind: Kind } | { k: "place"; sym: string; tag?: string; obj?: number } | { k: "note"; kind: NoteKind } | { k: "comment" } | { k: "assembly"; name: string } | { k: "nozzle"; item: number } | { k: "draft"; cmd: import("./drafting").Cmd };
export const [tool, setTool] = createSignal<Tool>({ k: "select" });
/** Problems (errors and warnings) marked on the sheet, with their rule number. */
export const [showIssues, setShowIssues] = createSignal(false);
/** View choices for the selection (0.11.5), kept on this computer: the quick bar by the selection,
 *  and the Inspector opened when something is picked. Both on unless switched off. */
const boolPref = (k: string): [() => boolean, (v: boolean) => void] => {
  const [g, s] = createSignal((() => { try { return localStorage.getItem(k) !== "0"; } catch { return true; } })());
  return [g, (v: boolean) => { s(v); try { localStorage.setItem(k, v ? "1" : "0"); } catch { /* private window */ } }];
};
export const [quickBar, setQuickBar] = boolPref("ds.quickbar");
/** The symbols placed last (newest first, at most 8), kept on this computer: the Symbols panel's
 *  "Recently placed" branch (0.11.6). A preset keeps its letters. */
export const [recent, setRecentRaw] = createSignal<[string, string][]>((() => { try { const v = JSON.parse(localStorage.getItem("ds.recent") ?? "[]"); return Array.isArray(v) ? v.filter(x => Array.isArray(x) && typeof x[0] === "string").slice(0, 8) : []; } catch { return []; } })());
export const noteRecent = (key: string, tag = "") => { const v = [[key, tag] as [string, string], ...recent().filter(([k, t]) => k !== key || t !== tag)].slice(0, 8); setRecentRaw(v); try { localStorage.setItem("ds.recent", JSON.stringify(v)); } catch { /* private window */ } };
export const [followPick, setFollowPick] = boolPref("ds.follow");
/** The next change of the selection is the app's (a symbol placed, a paste), not the user's pick. */
let quiet = false;
export const quietPick = () => { quiet = true; };
export const takeQuiet = () => { const q = quiet; quiet = false; return q; };
/** The selection was made by a click (or a box) on the sheet (0.11.9): only then does the quick bar
 *  appear by it; a pick from a list, Find or the app's own selection shows no bar. */
let clicked = false;
export const [byClick, setByClick] = createSignal(false);
export const markClick = () => { clicked = true; if (sel().length) setByClick(true); };
// The same items again (an edit applied keeps them picked) keep the bar as it was.
createRoot(() => createEffect(on(sel, (s, prev) => { if (!clicked && prev && s.length === prev.length && s.every((x, i) => x === prev[i])) return; setByClick(clicked && s.length > 0); clicked = false; }, { defer: true })));
/** The line number highlighted on every sheet (Select › By line number). */
export const [hiNumber, setHiNumber] = createSignal("");
/** The drawer under the drawing (0.11.5): one area, one row of tabs, one table shown: the checks,
 *  the to-do list and comments, the lists (linked both ways with the drawing, for the review), and
 *  messages and the log. The lists can move, as one set, to a "Lists" tab over the sheet (for the
 *  paperwork); then the drawer keeps the rest. `setPanel` sends a key to the right place. */
export const BOTTOM_KEYS = ["checks", "todo", "comments", "messages", "log"];
const prefKeep = (k: string, d: string) => { try { return localStorage.getItem(k) ?? d; } catch { return d; } };
const prefSave = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* private window */ } };
export const [listKey, setListKey] = createSignal(prefKeep("ds.lists.key", "lines"));
export const [bottomKey, setBottomKey] = createSignal("checks");
/** Which kind of table the drawer shows: a list, or one of the others (checks, to-do…). */
export const [area, setArea] = createSignal<"lists" | "bottom">("bottom");
// 0.11.9: always folded at start (no longer remembered): nothing opens on its own, except for a
// project that opens with errors.
try { localStorage.removeItem("ds.bottom.open"); } catch { /* private window */ }
export const [drawerOpen, setDrawerOpenRaw] = createSignal(false);
export const setDrawerOpen = (v: boolean) => { setDrawerOpenRaw(v); queueMicrotask(() => window.dispatchEvent(new Event("resize"))); };
/** The lists in the drawer, open. */
export const listOpen = () => drawerOpen() && area() === "lists" && !listsInTab();
export const setListOpen = (v: boolean) => { if (v) { setArea("lists"); if (listsInTab()) setActiveDoc(LISTS_TAB); else setDrawerOpen(true); } else if (area() === "lists") setDrawerOpen(false); };
/** The checks, to-do, comments, messages or log in the drawer, open. */
export const bottomOpen = () => drawerOpen() && area() === "bottom";
export const setBottomOpen = (v: boolean) => { if (v) { setArea("bottom"); setDrawerOpen(true); } else if (area() === "bottom") setDrawerOpen(false); };
/** The "Lists" tab over the sheet: every list as one set, kept open (and opened again with the
 *  next project) until it is closed. */
export const LISTS_TAB = "lists";
export const listsInTab = () => docTabs().some(t => t.id === LISTS_TAB);
export const openListsTab = (k?: string, show = true) => {
  if (k) { setListKey(k); prefSave("ds.lists.key", k); }
  setArea("lists");
  if (!listsInTab()) setDocTabs(v => [...v, { id: LISTS_TAB, title: "Lists", list: "*" }]);
  prefSave("ds.lists.tab", "1");
  if (show) { setBackstage(null); setActiveDoc(LISTS_TAB); }
  if (drawerOpen() && area() === "lists") setDrawerOpen(false);
};
export const listsTabKept = () => prefKeep("ds.lists.tab", "0") === "1";
/** The Lists tab closed: its list goes back under the drawing. */
export const listsBack = () => { const k = listKey(); closeDoc(LISTS_TAB); setActiveDoc(null); setPanel(k); setListOpen(true); };
/** The key last shown (for help), and the one place to send a list or a panel to. */
export const panel = () => (area() === "bottom" ? bottomKey() : listKey());
export const setPanel = (k: string) => {
  if (BOTTOM_KEYS.includes(k)) { setArea("bottom"); setBottomKey(k); return; }
  setArea("lists"); setListKey(k); prefSave("ds.lists.key", k);
  // With the lists in their tab, a list opens there.
  if (listsInTab()) { setBackstage(null); setActiveDoc(LISTS_TAB); return; }
  setActiveDoc(null);
};
export const panelOpen = () => (area() === "bottom" ? bottomOpen() : listsInTab() ? activeDoc() === LISTS_TAB : listOpen());
export const setPanelOpen = (v: boolean) => (area() === "bottom" ? setBottomOpen(v) : setListOpen(v));
/** How the drawing is coloured on the screen and in print (0.11.3), kept on this computer. */
export const [screenMode, setScreenModeRaw] = createSignal<ColourMode>((["colour", "grey", "bw"].includes(prefKeep("ds.colour.screen", "colour")) ? prefKeep("ds.colour.screen", "colour") : "colour") as ColourMode);
export const setScreenMode = (m: ColourMode) => { setScreenModeRaw(m); prefSave("ds.colour.screen", m); };
export const [printMode, setPrintModeRaw] = createSignal<ColourMode>((["colour", "grey", "bw"].includes(prefKeep("ds.colour.print", "bw")) ? prefKeep("ds.colour.print", "bw") : "bw") as ColourMode);
export const setPrintMode = (m: ColourMode) => { setPrintModeRaw(m); prefSave("ds.colour.print", m); };
/** What the app said, newest last (the Messages panel). */
export const [messages, setMessages] = createSignal<{ time: number; text: string; ok: boolean }[]>([]);
/** The left side (0.11.3): which panel is open beside the rail (none: folded). */
export type Side = "symbols" | "plant" | "inspector" | "documents" | "";
export const [side, setSideRaw] = createSignal<Side>((["symbols", "plant", "inspector", "documents", ""].includes(prefKeep("ds.side", "symbols")) ? prefKeep("ds.side", "symbols") : "symbols") as Side);
export const setSide = (v: Side) => { setSideRaw(v); prefSave("ds.side", v); queueMicrotask(() => window.dispatchEvent(new Event("resize"))); };
/** Hidden layers: process, utility, instrument, notes. */
export const [hidden, setHidden] = createSignal<string[]>([]);

// ---------- editing ----------
export const act = async (op: object | string, quiet = false): Promise<Out | null> => {
  try { const o = await invoke<Out>("apply", { op }); setOut(o); return o; }
  catch (e) { if (!quiet) toast(String(e)); return null; }
};
export const call = async <T = any>(cmd: string, args?: object): Promise<T | undefined> => {
  try { return await invoke<T>(cmd, args); } catch (e) { toast(String(e)); return undefined; }
};
/** Counts projects loaded, so the canvas fits each newly opened drawing. */
export const [loads, setLoads] = createSignal(0);
let loaded = () => {};
export const onLoadHook = (f: () => void) => { loaded = f; };
export const loadOut = async (cmd: string, args?: object) => {
  const o = await call<Out | null>(cmd, args);
  if (o) wantFit = true;
  // A project opened shows its drawing; tabs of the one before (its datasheets, symbols being
  // drawn) close; the Lists and Libraries tabs stay, behind it.
  if (o) batch(() => { setSel([]); setSheetIdRaw(o.p.sheets[0]?.id ?? 0); setOut(o); setBackstage(null); setTool({ k: "select" }); setDocTabs(v => v.filter(t => t.id === LISTS_TAB || t.id === "libraries")); setActiveDoc(null); setLoads(n => n + 1); loaded(); });
  return o;
};

// ---------- messages, menus, dialogs ----------
export const [msg, setMsg] = createSignal<{ text: string; ok: boolean; hint?: boolean } | null>(null);
let timer = 0;
/** A tip (0.11.9): shown a little longer, gone at the first action on the sheet; not kept in Messages. */
export const hint = (text: string) => { setMsg({ text, ok: true, hint: true }); clearTimeout(timer); timer = window.setTimeout(() => setMsg(m => (m?.hint ? null : m)), 9000); };
export const toast = (text: string, ok = false) => { setMsg({ text, ok }); setMessages(v => [...v.slice(-199), { time: Date.now(), text, ok }]); clearTimeout(timer); timer = window.setTimeout(() => setMsg(null), ok ? 3000 : 7000); };
export type MenuItem = { label: string; run?: () => void; keys?: string; off?: boolean; on?: boolean; sub?: MenuItem[]; icon?: string } | "-";
export type Item_ = MenuItem;
export const [menu, setMenu] = createSignal<{ x: number; y: number; items: MenuItem[] } | null>(null);
export const openMenu = (e: MouseEvent | { x: number; y: number }, items: MenuItem[]) => {
  if ("preventDefault" in e) e.preventDefault();
  const r = (e as MouseEvent).currentTarget instanceof HTMLElement && (e as MouseEvent).type === "click" ? ((e as MouseEvent).currentTarget as HTMLElement).getBoundingClientRect() : null;
  setMenu({ x: r ? r.left : (e as MouseEvent).clientX ?? (e as any).x, y: r ? r.bottom + 2 : (e as MouseEvent).clientY ?? (e as any).y, items });
};
export const [dialogs, setDialogs] = createSignal<(() => JSX.Element)[]>([]);
export const openDialog = (d: () => JSX.Element) => setDialogs(v => [...v, d]);
export const closeDialog = () => setDialogs(v => v.slice(0, -1));

// ---------- tabs beside the sheets (0.11.2): a list or a big window opened full size ----------
/** A tab beside the sheet tabs: a list (its bottom-panel key) or a window moved there. */
export type DocTab = { id: string; title: string; list?: string; render?: () => JSX.Element };
export const [docTabs, setDocTabs] = createSignal<DocTab[]>([]);
export const [activeDoc, setActiveDoc] = createSignal<string | null>(null);
export const openDoc = (t: DocTab) => { setBackstage(null); setDocTabs(v => (v.some(x => x.id === t.id) ? v : [...v, t])); setActiveDoc(t.id); };
export const closeDoc = (id: string) => { if (id === LISTS_TAB) prefSave("ds.lists.tab", "0"); const v = docTabs(), i = v.findIndex(x => x.id === id); setDocTabs(v.filter(x => x.id !== id)); if (activeDoc() === id) setActiveDoc(v[i + 1]?.id ?? v[i - 1]?.id ?? null); };
// 0.11.4: the old "lists as tabs" and "big windows as tabs" choices are gone (their menu went in
// 0.11.3, but a saved choice still moved windows into hidden tabs); forget them.
try { localStorage.removeItem("ds.lists.where"); localStorage.removeItem("ds.big.where"); } catch { /* private window */ }
