// Title bar, quick access toolbar, Tell Me and the ribbon (Home · Draw · Symbols · Lines ·
// Instruments · Check · Lists · Sheets · View · Help, and the contextual Format tab). Copied from
// Datum Plan's ribbon by way of Datum Pipe.
import { MODES, ColourMode } from "./colours";
import { ribbonFolded, ribbonPeek, setRibbonPeek, toggleRibbon, quickBar, setQuickBar, followPick, setFollowPick } from "./store";
import { screenMode, setScreenMode, printMode, setPrintMode } from "./store";
import { For, Show, JSX, createSignal, createMemo, onMount, onCleanup } from "solid-js";
import { selActions } from "./selbar";
import { call, out, proj, tab, setTab, setBackstage, openMenu, openDialog, closeDialog, theme, setTheme, sel, tool, setTool, lib, derived, hidden, opts, setOpts, itemOf, lineOf, act, sheet, showIssues, setShowIssues } from "./store";
import { C, ALL_CMDS, exampleMenu } from "./cmds";
import * as D from "./dialogs";
import { Icon } from "./ui";
import { Help, helpCard, HELP } from "./help";
import { PRESETS } from "./palette";
import { Cat, Kind } from "./api";
import { importDatasheets } from "./datasheet";
import { designReport } from "./reports";
import { applyArrangement, arrangementNames, developPid, makePfd, placeLoop } from "./arrangements";
import { openLoops } from "./loops";
import { openCause } from "./cause";
import { startDraft, cmd as draftCmd, Cmd, NAMES, SNAPS, snaps, setSnap, snapOn, setSnapOn, ortho, setOrtho } from "./drafting";

const GH = "https://github.com/Edgar-Mendonca/Datum-Schema";

/** The keyboard back to the drawing, unless a window, a tab or a field has it now. */
export const backToSheet = () => { const a = document.activeElement; if (document.querySelector(".ov") || a instanceof HTMLInputElement || a instanceof HTMLTextAreaElement || a instanceof HTMLSelectElement) return; const c = document.querySelector<HTMLElement>(".canvhold .canvas"); if (c && c.offsetParent !== null) c.focus({ preventScroll: true }); };
/** A ribbon tab picked: folded, it shows the ribbon over the drawing for a moment. */
export const pickTab = (k: string) => { if (ribbonFolded()) setRibbonPeek(!(ribbonPeek() && tab() === k)); else setRibbonPeek(false); setTab(k); setTimeout(backToSheet, 0); };

export const B = (p: { i: string; l: string; run?: (e: MouseEvent) => void; big?: boolean; on?: boolean; off?: boolean; dd?: (e: MouseEvent) => void; title?: string }) => p.big && p.run && p.dd ? (
  <div class="rbw big splitbig" classList={{ on: p.on }}>
    <button class="rb top" title={p.title ?? p.l} disabled={p.off} onClick={e => p.run!(e)}><Icon n={p.i} /></button>
    <button class="rb bot" title={`${p.l} options`} onClick={e => p.dd!(e)}><span>{p.l}</span><b class="car">▾</b></button>
  </div>
) : (
  <div class="rbw" classList={{ big: p.big }}>
    <button class="rb" classList={{ big: p.big, on: p.on }} disabled={p.off} title={p.title ?? p.l} onClick={e => (p.run ?? p.dd)?.(e)}><Icon n={p.i} />{p.big ? <span>{p.l}{p.dd && !p.run ? " ▾" : ""}</span> : <span>{p.l}</span>}{!p.big && p.dd && !p.run && <b class="car">▾</b>}</button>
    {p.run && p.dd && <button class="rb split" onClick={e => p.dd!(e)}>▾</button>}
  </div>
);
export const G = (p: { l: string; h?: string; children: JSX.Element }) => <div class="grp" data-cap={p.l} classList={{ open: openCap === p.l }}>
  <button class="rb big gfold" title={`${p.l}: its commands`} onClick={e => { const g = e.currentTarget.parentElement!; closeFolds(g); openCap = g.classList.toggle("open") ? p.l : ""; }}><Icon n="chev" /><span>{p.l} ▾</span></button>
  <div class="items">{p.children}</div><div class="cap">{p.l}{p.h && <Help k={p.h} />}</div></div>;
export const S = (p: { children: JSX.Element }) => <div class="stack">{p.children}</div>;

/** Tell Me / command search (Ctrl+K). */
export const palette = () => openDialog(() => {
  const [q, setQ] = createSignal(""), [k, setK] = createSignal(0);
  const list = createMemo(() => { const s = q().toLowerCase(); return ALL_CMDS.filter(c => c[0].toLowerCase().includes(s)).slice(0, 14); });
  const go = (i: number) => { const c = list()[i]; if (c) { closeDialog(); setTimeout(() => c[1]()); } };
  let input!: HTMLInputElement;
  onMount(() => input.focus());
  return (
    <div class="ov high" onMouseDown={e => e.target === e.currentTarget && closeDialog()}>
      <div class="pal">
        <input ref={input} placeholder="Tell me what you want to do" value={q()} onInput={e => { setQ(e.currentTarget.value); setK(0); }}
          onKeyDown={e => { if (e.key === "ArrowDown") { e.preventDefault(); setK(Math.min(list().length - 1, k() + 1)); } else if (e.key === "ArrowUp") { e.preventDefault(); setK(Math.max(0, k() - 1)); } else if (e.key === "Enter") { e.preventDefault(); go(k()); } else if (e.key === "Escape") closeDialog(); }} />
        <div class="pl"><For each={list()}>{(c, i) => <button classList={{ on: i() === k() }} onMouseEnter={() => setK(i())} onClick={() => go(i())}><span>{c[0]}</span>{c[2] && <kbd>{c[2]}</kbd>}</button>}</For></div>
      </div>
    </div>
  );
});

export const TABS: [string, string][] = [["home", "Home"], ["draw", "Draw"], ["drafting", "Drafting"], ["symbols", "Symbols"], ["lines", "Lines"], ["instruments", "Instruments"], ["check", "Check"], ["lists", "Lists"], ["sheets", "Sheets"], ["view", "View"], ["help", "Help"]];

export const TitleBar = (p: { update: string | null }) => {
  return (
  <header class="top">
    <div class="bar">
      <div class="qat">
        <img src="logo.svg" alt="" class="logo" />
        <button title="Save (Ctrl+S)" onClick={() => C.save()}><Icon n="save" /></button>
        <button title="Undo (Ctrl+Z)" disabled={!out()?.undo} onClick={C.undo}><Icon n="undo" /></button>
        <button title="Redo (Ctrl+Y)" disabled={!out()?.redo} onClick={C.redo}><Icon n="redo" /></button>
        <button title="Print (Ctrl+P)" onClick={C.print}><Icon n="print" /></button>
      </div>
      <div class="title">{out() ? `${out()!.p.name}${out()!.dirty ? " •" : ""} — Datum Schema` : "Datum Schema"}</div>
      <button class="search" onClick={palette} title="Tell me what you want to do (Ctrl+K)"><Icon n="search" /><span>Tell me what you want to do</span><kbd>Ctrl+K</kbd></button>
      <Show when={p.update}><button class="upd" onClick={() => setBackstage("about")}>Update {p.update} available</button></Show>
    </div>
    <nav class="tabs">
      <button class="file" onClick={() => setBackstage("home")}>File</button>
      <For each={TABS}>{([k, l]) => <button classList={{ on: tab() === k && !(ribbonFolded() && !ribbonPeek()) }} onClick={() => pickTab(k)}>{l}</button>}</For>
      {/* The Selection tab (0.11.9): always there, always the same; only what it holds follows the pick. */}
      <button class="seltab" classList={{ on: tab() === "format" && !(ribbonFolded() && !ribbonPeek()) }} title="Everything you can do with what is picked" onClick={() => pickTab("format")}>Selection</button>
      <span class="grow" />
      <button class="rfold" title={ribbonFolded() ? "Keep the ribbon open (Ctrl+F1)" : "Fold the ribbon to its tabs, for more drawing room (Ctrl+F1)"} onClick={toggleRibbon}>{ribbonFolded() ? "⌄" : "⌃"}</button>
    </nav>
  </header>
  );
};

/** Fits the ribbon without scrolling sideways (FAMILY §6): first tighter, then whole groups fold,
 *  from the right, into one button that opens them (0.11.9: a button never loses its words). */
const fitRibbon = (el: HTMLElement) => {
  const fit = () => {
    const gs = [...el.querySelectorAll<HTMLElement>(":scope > .grp")];
    el.dataset.fit = "0"; gs.forEach(g => { delete g.dataset.fold; g.classList.remove("open"); });
    const over = () => el.scrollWidth > el.clientWidth + 1;
    if (!over()) return;
    el.dataset.fit = "1";
    for (let i = gs.length - 1; i >= 0 && over(); i--) gs[i].dataset.fold = "1";
    gs.forEach(g => g.dataset.fold && g.dataset.cap === openCap && g.classList.add("open"));
  };
  new ResizeObserver(fit).observe(el);
  new MutationObserver(() => requestAnimationFrame(fit)).observe(el, { childList: true, subtree: false });
};
/** Folded groups open one at a time, and close again on a click elsewhere or after a command. */
// The open one is kept by its name: the ribbon draws its groups again when the project changes
// (the check counts…) and fits again; the group stays open through that.
let openCap = "";
const closeFolds = (but?: Element | null) => { document.querySelectorAll<HTMLElement>(".ribbon .grp.open").forEach(g => g !== but && g.classList.remove("open")); if (!but) openCap = ""; };

/** A menu of the symbols in one or more categories (click to place). */
const symMenu = (cats: Cat[]) => (e: MouseEvent) => openMenu(e, (lib()?.symbols ?? []).filter(s => cats.includes(s.cat) && s.key !== "unknown" && !s.variant).map(s => ({ label: s.name, run: () => C.placeTool(s.key) })));
const placing = (key: string) => { const t = tool(); return t.k === "place" && t.sym === key; };
const Sym = (p: { k: string; i: string; l?: string; big?: boolean; tag?: string }) => <B i={p.i} l={p.l ?? lib()?.symbols.find(s => s.key === p.k)?.name ?? p.k} big={p.big} on={placing(p.k)} run={() => C.placeTool(p.k, p.tag)} title={`Place: click the sheet (or drag from the palette)`} />;
const LineB = (p: { k: Kind; i: string; big?: boolean; l?: string }) => <B i={p.i} l={p.l ?? lib()?.kinds.find(x => x[0] === p.k)?.[1] ?? p.k} big={p.big} on={tool().k === "line" && (tool() as any).kind === p.k} run={() => C.lineTool(p.k)} title="Drag from a port, a line or anywhere on the sheet" />;
/** A drafting command's button: its words, its own icon, lit while it runs. */
const DB = (p: { c: Cmd; i: string; t: string; big?: boolean }) => <B i={p.i} l={NAMES[p.c]} big={p.big} on={draftCmd() === p.c} run={() => startDraft(p.c)} title={`${NAMES[p.c]}: ${p.t}`} />;
const counts = () => { const i = derived()?.issues ?? []; return { e: i.filter(x => x.level === "error").length, w: i.filter(x => x.level === "warning").length, n: i.filter(x => x.level === "note").length }; };
const presetMenu = (e: MouseEvent) => openMenu(e, PRESETS.map(([l, k, name]) => ({ label: `${l}: ${name}`, run: () => C.placeTool(k, l) })));
const layer = (l: string, name: string) => <label class="chk"><input type="checkbox" checked={!hidden().includes(l)} onChange={() => C.toggleLayer(l)} />{name}</label>;
const numberMenu = (e: MouseEvent) => {
  const ns = [...new Set(Object.values(derived()?.numbers ?? {}).filter(n => n))].sort();
  openMenu(e, ns.length ? [{ label: "No highlight", run: () => C.highlight("") }, "-", ...ns.map(n => ({ label: n, run: () => C.highlight(n) }))] : [{ label: "No line has a number yet", off: true }]);
};

export const Ribbon = () => {
  const one = () => (sel().length === 1 ? sel()[0] : null);
  const selItem = () => (one() !== null ? itemOf(one()!) : undefined);
  const selLine = () => (one() !== null ? lineOf(one()!) : undefined);
  // Folded, a peek closes when a command runs or the user clicks outside the ribbon and its tabs.
  const away = (e: PointerEvent) => { const t = e.target as HTMLElement; if (!t.closest(".grp.open, .menu")) closeFolds(); if (ribbonPeek() && !t.closest(".ribbon, .tabs, .menu")) setRibbonPeek(false); };
  onMount(() => document.addEventListener("pointerdown", away, true));
  onCleanup(() => document.removeEventListener("pointerdown", away, true));
  // A command run from the ribbon gives the keyboard back to the drawing (R, M, Del, Esc work at once).
  const ran = (e: MouseEvent) => { const b = (e.target as HTMLElement).closest(".rb"); if (!b || b.matches(".gfold") || b.querySelector(".car") || b.matches(".split, .bot") || / ▾$/.test(b.textContent ?? "")) return; closeFolds(); if (ribbonFolded()) setTimeout(() => setRibbonPeek(false), 0); setTimeout(backToSheet, 0); };
  return (
    <div class="rhold" classList={{ folded: ribbonFolded(), peek: ribbonFolded() && ribbonPeek() }}>
    <section class="ribbon" ref={fitRibbon} onClick={ran}>
      <Show when={tab() === "home"}>
        <G l="Clipboard" h="edit"><B big i="paste" l="Paste" run={C.paste} /><S><B i="copy" l="Copy" run={C.copy} off={!sel().length} /><B i="dup" l="Duplicate" run={C.duplicate} off={!sel().length} /><B i="del" l="Delete" run={C.del} off={!sel().length} /></S></G>
        <G l="Draw" h="draw"><B big i="select" l="Select" on={tool().k === "select"} run={() => setTool({ k: "select" })} /><LineB big k="major" i="line" l="Line" /><B big i="symbols" l="Add Symbol" run={() => C.quickInsert()} title="Type a symbol's name (double-click the sheet does the same)" /></G>
        <G l="Units" h="units"><S><B i="units" l="SI: bar, °C, m³/h" on={proj()?.units === "SI"} run={() => C.units("SI")} /><B i="units" l="US: psi, °F, gpm" on={proj()?.units === "US"} run={() => C.units("US")} /></S></G>
        <G l="Examples" h="examples"><B big i="open" l="Examples" dd={exampleMenu} /></G>
        <G l="Find" h="find"><B big i="search" l="Find" title="Find anything: control valves without a bypass, lines with velocity above 3 m/s… (Ctrl+F)" run={() => import("./find").then(m => m.openFind())} /></G>
        <G l="Checks" h="checks"><B big i="check" l={`${counts().e} errors`} run={() => C.panel("checks")} title="Open the Checks panel" /><S><span class="rcount warn">{counts().w} warnings</span><span class="rcount">{counts().n} notes</span></S></G>
      </Show>
      <Show when={tab() === "draw"}>
        <G l="Tools" h="draw"><B big i="select" l="Select" on={tool().k === "select"} run={() => setTool({ k: "select" })} /><LineB big k="major" i="line" l="Process Line" /><B big i="symbols" l="Add Symbol" run={() => C.quickInsert()} /></G>
        <G l="Text" h="notes"><B big i="note" l="Note" on={tool().k === "note"} run={() => C.noteTool("note")} /><S><B i="leader" l="Leader Note" run={() => C.noteTool("leader")} /><B i="hold" l="Hold Cloud" run={() => C.noteTool("hold")} /></S></G>
        <G l="Arrange" h="edit"><S><B i="rotate" l="Rotate (R)" run={C.rotate} off={!sel().length} /><B i="flip" l="Mirror (M)" run={C.flip} off={!sel().length} /><B i="dup" l="Duplicate" run={C.duplicate} off={!sel().length} /></S></G>
        <G l="Tags" h="tags"><B big i="renum" l="Renumber" run={C.renumber} title="Number every tag again: per prefix, per sheet, left to right" /></G>
      </Show>
      {/* Drafting (0.11.16): plain drawing objects on the sheet's Drafting layer, and the tools to change them. */}
      <Show when={tab() === "drafting"}>
        <G l="Draw" h="drafting"><DB big c="line" i="dline" t="Lines one after another: click each point" /><S><DB c="pline" i="dpline" t="One line of many pieces: click each point, Enter to finish" /><DB c="rect" i="drect" t="Two corners, or one and its width,height typed" /><DB c="circle" i="dcircle" t="The centre and a point on it, or its radius typed" /></S><S><DB c="arc" i="darc" t="Where it starts, a point on it, where it ends" /><DB c="text" i="dtext" t="Click where it starts and type it" /></S></G>
        <G l="Change" h="drafting"><S><DB c="move" i="dmove" t="From a base point to another (or dx,dy typed)" /><DB c="copy" i="dcopy" t="Copies from a base point, as many as you click" /><DB c="rotate" i="drotate" t="Round a point, to a direction or an angle typed" /></S><S><DB c="scale" i="dscale" t="From a base point, by a factor typed" /><DB c="mirror" i="dmirror" t="In a line through two points, keeping the originals or not" /><DB c="offset" i="doffset" t="A copy a distance away, on the side you click" /></S></G>
        <G l="Array" h="drafting"><S><DB c="array" i="darray" t="Copies in rows and columns" /><DB c="polar" i="dpolar" t="Copies round a centre" /></S></G>
        <G l="Cut and Join" h="drafting"><S><DB c="trim" i="dtrim" t="Cut a piece back to the lines that cross it" /><DB c="extend" i="dextend" t="Draw a line on to the next line it meets" /><DB c="fillet" i="dfillet" t="Two lines meet at a corner, or a round one of the radius typed" /></S></G>
        <G l="Snaps" h="drafting"><B big i="snapend" l="Snap (F3)" on={snapOn()} run={() => setSnapOn(!snapOn())} title="Snap to points on the drawing while drafting" /><B big i="ortho" l="Ortho (F8)" on={ortho()} run={() => setOrtho(!ortho())} title="Straight across or up and down only" />
          <div class="snapchk"><For each={SNAPS}>{([k, l, t]) => <label class="chk" title={t}><input type="checkbox" checked={!!snaps()[k]} onChange={e => setSnap(k, e.currentTarget.checked)} />{l}</label>}</For></div></G>
      </Show>
      <Show when={tab() === "symbols"}>
        <G l="Equipment" h="cat:vessel"><B big i="vessel" l="Vessels" dd={symMenu(["vessel"])} /><B big i="pump" l="Rotating" dd={symMenu(["rotating"])} /><B big i="hx" l="Heat Transfer" dd={symMenu(["heat"])} /></G>
        <G l="Common" h="palette"><S><Sym k="vvessel" i="vessel" /><Sym k="tank_cone" i="vessel" /><Sym k="pump_cent" i="pump" /></S><S><Sym k="comp_cent" i="pump" /><Sym k="hx_fixed" i="hx" /><Sym k="air_cooler" i="hx" /></S></G>
        <G l="Valves" h="cat:valve"><B big i="valve" l="Manual" dd={symMenu(["valve"])} /><B big i="cv" l="Control and Relief" dd={symMenu(["control"])} /><S><Sym k="gate" i="valve" /><Sym k="check" i="valve" /><Sym k="cv_pneu" i="cv" /></S></G>
        <G l="Fittings" h="cat:fitting"><B big i="fitting" l="Fittings" dd={symMenu(["fitting"])} /><S><Sym k="reducer_con" i="fitting" /><Sym k="strainer_y" i="fitting" /><Sym k="drain" i="fitting" /></S></G>
        <G l="Find" h="palette"><B big i="search" l="By Name" run={() => C.quickInsert()} /></G>
      </Show>
      <Show when={tab() === "lines"}>
        <G l="Process" h="lines"><LineB big k="major" i="line" /><S><LineB k="minor" i="line" /><LineB k="utility" i="line" /></S></G>
        <G l="Signals" h="signals"><S><LineB k="pneumatic" i="sig" /><LineB k="electric" i="sig" /></S><S><LineB k="data" i="sig" /><LineB k="capillary" i="sig" /></S></G>
        <G l="Flow" h="lines"><B big i="flow" l="Reverse Flow" off={!selLine()} run={() => selLine() && C.reverse(selLine()!.id)} /></G>
        <G l="Sheets" h="offpage"><Sym big k="offpage" i="offpage" l="Off-Page Connector" /><S><B i="link" l="Pair…" off={selItem()?.sym !== "offpage"} run={() => selItem() && C.pairDialog(selItem()!.id)} /><B i="go" l="Go to Partner" off={selItem()?.sym !== "offpage"} run={() => selItem() && C.goPartner(selItem()!.id)} /></S></G>
        <G l="Line Marks" h="cat:mark"><S><Sym k="specbreak" i="mark" /><Sym k="battery_limit" i="mark" /><Sym k="tiein" i="mark" /></S><S><Sym k="insulation" i="mark" /><Sym k="trace_steam" i="mark" /><Sym k="trace_elec" i="mark" /></S><B big i="mark" l="More" dd={symMenu(["mark"])} /></G>
      </Show>
      <Show when={tab() === "instruments"}>
        <G l="Bubbles" h="cat:instrument"><Sym big k="inst_field" i="inst" l="Field" /><S><Sym k="inst_panel" i="inst" l="Control Room" /><Sym k="inst_dcs" i="inst" l="Shared Display" /><Sym k="inst_plc" i="inst" l="PLC" /></S></G>
        <G l="Functions" h="isa"><B big i="inst" l="Common" dd={presetMenu} /><S><Sym k="inst_field" i="inst" l="PT" tag="PT" /><Sym k="inst_field" i="inst" l="FT" tag="FT" /><Sym k="inst_field" i="inst" l="LT" tag="LT" /></S><S><Sym k="inst_dcs" i="inst" l="LIC" tag="LIC" /><Sym k="inst_dcs" i="inst" l="FIC" tag="FIC" /><Sym k="inst_dcs" i="inst" l="PIC" tag="PIC" /></S></G>
        <G l="Primary Elements" h="cat:primary"><B big i="meter" l="Elements" dd={symMenu(["primary"])} /><S><Sym k="orifice" i="meter" /><Sym k="magmeter" i="meter" /><Sym k="thermowell" i="meter" /></S></G>
        <G l="Final Elements" h="cat:control"><Sym big k="cv_pneu" i="cv" l="Control Valve" /><S><Sym k="cv_motor" i="cv" l="Motor Valve" /><Sym k="cv_solenoid" i="cv" l="Solenoid Valve" /><Sym k="psv" i="cv" l="Safety Valve" /></S></G>
        <G l="Loops" h="placeloop"><For each={[["F", "Flow"], ["P", "Pressure"], ["T", "Temperature"], ["L", "Level"]] as [string, string][]}>{([v, l]) => <B big i="sig" l={`${l} Loop`} title={v === "L" ? "Select a vessel: a level transmitter, its controller and a level valve in the outlet line" : `Select a process line: ${l.toLowerCase()} ${v === "F" ? "element, " : ""}transmitter, controller and control valve, one loop number`} run={() => placeLoop(v, true)} dd={e => openMenu(e, [{ label: "Control loop (with its valve)", run: () => placeLoop(v, true) }, { label: "Measurement and controller only", run: () => placeLoop(v, false) }])} />}</For></G>
        <G l="Control System" h="virtual"><B big i="inst" l="Virtual Instrument" title="An instrument in its loop, the lists, the I/O and its datasheet but not drawn: a function in the control system, an alarm, a calculated tag" run={() => import("./controlsys").then(m => m.addVirtual())} /><S><B i="list" l="I/O List" run={() => import("./controlsys").then(m => m.showList("io_list"))} /><B i="list" l="Alarms and Trips" run={() => import("./controlsys").then(m => m.showList("alarms"))} /><B i="export" l="Export for the DCS" title="One workbook for the control-system team: I/O list, instrument tag list, alarms and trips, I/O summary" run={() => import("./controlsys").then(m => m.exportControlSystem())} /></S></G>
        <G l="Signals" h="signals"><S><LineB k="electric" i="sig" /><LineB k="pneumatic" i="sig" /></S><S><LineB k="data" i="sig" /><LineB k="capillary" i="sig" /></S></G>
      </Show>
      <Show when={tab() === "check"}>
        <G l="Checks" h="checks"><B big i="check" l="Checks Panel" run={() => C.panel("checks")} /><S><span class="rcount err">{counts().e} errors</span><span class="rcount warn">{counts().w} warnings</span><span class="rcount">{counts().n} notes</span></S></G>
        <G l="HAZOP" h="hazop"><B big i="table" l="HAZOP Study" title="The HAZOP study: its nodes on the drawing and a worksheet for each, with deviations suggested from the drawing" run={() => import("./hazop").then(m => m.openHazop())} /><B big i="plus" l="New Node" title="A HAZOP node from the selected symbols and lines" off={!sel().length} run={() => import("./hazop").then(m => m.newNode())} /></G>
        <G l="Work" h="isolation"><B big i="gauge" l="Test Packs" title="Pressure test packs: line numbers grouped by pipe class and test pressure, with their limits, what to remove inside, vents and drains" run={() => import("./testpacks").then(m => m.openTestPacks())} /><B big i="valve" l="Plan Isolation" title="The valves and blinds that isolate the selected equipment, valve or line, the vents and drains inside, and what stops a safe isolation" off={!sel().length} run={() => import("./isolation").then(m => m.planIsolation())} /></G>
        <G l="Rules" h="rules"><B big i="opts" l="Check Rules" run={() => setBackstage("options")} title="Switch rules on or off (Options › Checks)" /><B big i="gauge" l="Hydraulic Limits" run={() => setBackstage("options")} /></G>
        <G l="Tags" h="tags"><B big i="renum" l="Renumber" run={C.renumber} /></G>
        <G l="Process Case" h="cases"><B big i="gauge" l={`Case: ${proj()?.settings.case ?? "Normal"}`} title="The process case whose values are on the drawing: hydraulics, sizing, lists and datasheets follow it" dd={e => openMenu(e, [...(proj()?.settings.cases ?? []).map(c => ({ label: c === proj()?.settings.case ? `${c} ✓` : c, run: () => act({ SetCase: { case: c } }) })), { label: "Edit the cases…", run: () => setBackstage("options") }])} /></G>
        <G l="Review" h="review"><B big i="note" l="Comment" on={tool().k === "comment"} title="Pin a review comment to the sheet (select what it is about first)" run={() => setTool({ k: "comment" })} /><S><B i="list" l="Comments" run={() => C.panel("comments")} /><B i="import" l="Import Review…" title="Take in the comments, replies and resolutions of a reviewer's copy of this project" run={() => import("./review").then(m => m.importComments())} /></S></G>
        <G l="Documents" h="crossref"><B big i="table" l="Against Documents…" title="Compare the P&ID with the line list, instrument index or equipment list (Excel) and the PFD: same, different, missing or unknown, with the cell each came from" run={() => import("./crossref").then(m => m.crossReview())} /></G>
      </Show>
      <Show when={tab() === "lists"}>
        <G l="Lists" h="lists"><B big i="line" l="Line List" run={() => C.panel("lines")} /><B big i="vessel" l="Equipment" run={() => C.panel("equipment")} /><B big i="inst" l="Instruments" run={() => C.panel("instruments")} /><B big i="valve" l="Valves" run={() => C.panel("valves")} /></G>
        <G l="Process" h="lists"><S><B i="fitting" l="Take-off" title="Valves and fittings counted by type, size, pipe class and rating" run={() => C.panel("takeoff")} /><B i="pump" l="Loads" title="The electrical load list: every motor-driven or electrically heated piece of equipment, its power, voltage and operation, and the total" run={() => C.panel("loads")} /><B i="check" l="Safety" title="The safety analysis: what each piece of equipment needs and what provides it" run={() => C.panel("safety")} /></S></G>
        <G l="Instruments" h="lists"><S><B i="sig" l="I/O Summary" title="Inputs and outputs per control system, with 20% spare" run={() => C.panel("io")} /><B i="link" l="Wiring" title="Junction boxes, the cable schedule and the I/O allocation" dd={e => openMenu(e, [{ label: "Junction boxes", run: () => C.panel("jbs") }, { label: "Cable schedule", run: () => C.panel("cables") }, { label: "I/O allocation", run: () => C.panel("ioalloc") }])} /><B i="meter" l="Loop Diagrams" run={() => openLoops()} /></S><S><B i="table" l="Cause & Effect" title="The cause-and-effect matrix of the interlocks" run={openCause} /></S></G>
        <G l="Records" h="lists"><S><B i="report" l="Datasheets" run={() => C.panel("datasheets")} /><B i="tag" l="Tag Register" title="Every tag, drawn or not yet; add tags before drawing them" run={() => C.panel("register")} /><B i="list" l="Completeness" title="How complete each class's data is, and what is most often empty" run={() => C.panel("completeness")} /></S><S><B i="link" l="Tie-ins" title="The tie-in schedule: every tie-in point and off-page connector with the line through it" run={() => C.panel("tieins")} /><B i="table" l="Trips" title="The trip and interlock summary: each cause and effect an interlock links" run={() => C.panel("trips")} /><B i="pump" l="Utilities" title="The utility summary: each utility connection, its supply conditions and its consumption to fill in" run={() => C.panel("utilities")} /></S></G>
        <G l="Reports" h="reports"><S><B i="plus" l="New Report" title="Design a report: a list or every object of a class, its columns, filters and grouping, saved in the project" run={() => designReport({ source: "equipment", name: "" })} /><B i="import" l="Import Excel" title="Import datasheet values from an Excel workbook, with a preview first" run={importDatasheets} /></S></G>
        <G l="Export" h="export"><B big i="xlsx" l="Excel" dd={e => openMenu(e, [{ label: "Package workbook (every list, with its header)", run: () => import("./controlsys").then(m => m.exportPackage()) }, "-", ...[["lines", "Line list"], ["equipment", "Equipment list"], ["instruments", "Instrument index"], ["valves", "Valve list"], ["datasheets", "Datasheet index"]].map(([k, l]) => ({ label: l, run: () => C.exportList(k, "xlsx") })), "-", { label: "Datasheets (one worksheet each)", run: C.exportDatasheets }, { label: "Cause-and-effect matrix", run: C.exportCause }])} /><B big i="csv" l="CSV" dd={e => openMenu(e, [["lines", "Line list"], ["equipment", "Equipment list"], ["instruments", "Instrument index"], ["valves", "Valve list"], ["datasheets", "Datasheet index"]].map(([k, l]) => ({ label: l, run: () => C.exportList(k, "csv") })))} /><B big i="print" l="Print" run={C.print} /></G>
      </Show>
      <Show when={tab() === "sheets"}>
        <G l="Sheets" h="sheets"><B big i="sheet" l="New Sheet" run={() => C.addSheet()} /><B big i="flow" l="PFD Sheet" run={() => C.addSheet(false, true)} title="A process flow diagram: its lines are streams, with a stream table and heat and mass balances" /><B big i="legend" l="Legend Sheet" run={() => C.addSheet(true)} title="A sheet that shows every symbol the project uses" /><B big i="sheet" l="Develop P&ID" off={!sheet()?.pfd} title="A new P&ID sheet from this process flow diagram: the same equipment, each stream a line number with its data and a suggested size, the standard arrangements placed" run={() => developPid()} /><B big i="flow" l="PFD from P&IDs" title="A process flow diagram made from the P&IDs: the main equipment, and a stream for each process path between them with its line's conditions" run={() => makePfd()} /><B big i="list" l="Sheet Manager" title="Every sheet: its status, revision and problems; reorder, print a chosen set, bring back deleted sheets" run={() => import("./sheets").then(m => m.openSheetManager())} /><S><B i="left" l="Move Left" run={() => C.moveSheet(-1)} /><B i="right" l="Move Right" run={() => C.moveSheet(1)} /><B i="del" l="Delete Sheet" run={C.deleteSheet} /></S></G>
        <G l="Size" h="sheets"><S><For each={["A3", "A1"]}>{z => <B i="sheet" l={z} on={sheet()?.size === z} run={() => sheet() && act({ SetSheet: { sheet: { ...sheet()!, size: z } } })} />}</For></S><S><For each={["ANSI B", "ANSI D"]}>{z => <B i="sheet" l={z} on={sheet()?.size === z} run={() => sheet() && act({ SetSheet: { sheet: { ...sheet()!, size: z } } })} />}</For></S></G>
        <G l="Background" h="underlay"><B big i="open" l="Old Drawing" title="Put an old drawing behind this sheet to trace over: a DXF, a PDF, or a scan (PNG or JPEG)" run={C.underlay} /><B i="tag" l="Tags to Place" title="The tags in the old drawing behind this sheet that the project lacks, placed as the symbols their letters suggest" run={() => import("./placetags").then(m => m.openTagsToPlace())} /><B i="symbols" l="Read the Scan" title="Read the scan behind this sheet (offline): its instrument bubbles, tags and straight lines proposed as symbols and lines, to review and add in one step" run={() => import("./scan").then(m => m.readScan())} /><B i="search" l="Read the Scan's Text" title="Read the words in the scan behind this sheet (offline), so Tags to Place can list its tags" run={() => import("./scan").then(m => m.readScanText())} /></G><G l="Convert" h="convert"><B big i="import" l="Convert Old P&ID" title="An old P&ID (DXF, or a PDF drawn by a CAD program) as new live sheets, one for each PDF page chosen: blocks and drawn shapes become symbols, lines joined to them, line numbers read; the old drawing stays behind to compare" run={() => import("./convert").then(m => m.convertDrawing())} /><B i="boxsym" l="Box to Symbol" title="Drag a box round something the old drawing shows that was not converted: it becomes the symbol you choose, and every one drawn the same way too" run={() => import("./cleanup").then(m => m.startBoxToSymbol())} /><B i="joinends" l="Join Ends" title="Join this sheet's free line ends to a connection, a line or another end within a distance you choose" run={() => import("./cleanup").then(m => m.openJoinEnds())} /><B i="stubs" l="Remove Stubs" title="Remove this sheet's short lines with a free end: marks read as lines" run={() => import("./cleanup").then(m => m.openRemoveStubs())} /></G>
        <G l="Output" h="export"><B big i="print" l="Print / PDF" run={C.print} /><B big i="dxf" l="DXF" run={C.exportDxf} /><B big i="svg" l="SVG" run={C.exportSvg} /><B big i="export" l="DEXPI 1.3" title="This sheet in the DEXPI P&ID exchange format (XML)" run={C.exportDexpi} /><B big i="dexpi2" l="DEXPI 2.0" title="This sheet in the DEXPI 2.0 P&ID exchange format (DEXPI XML), with its drawing" run={C.exportDexpi2} /><B big i="export" l="Web Page" title="The whole plant as one web page anyone can open in a browser: every sheet, click a tag for its data, search, the lists" run={C.exportWeb} /><B big i="export" l="Handover" title="The handover package: tags, classes, data and documents in CFIHOS-style tables, each P&ID in DEXPI, the web page, the lists and datasheets, in one zip file" run={() => import("./handover").then(m => m.openHandover())} /></G>
      </Show>
      <Show when={tab() === "view"}>
        <G l="Zoom" h="view"><B big i="fit" l="Fit Drawing" run={C.fit} /><B big i="sheet" l="Whole Sheet" run={() => import("./canvas").then(c => c.fitSheet())} /></G>
        <G l="Layers" h="layers"><S>{layer("process", "Process")}{layer("utility", "Utility")}</S><S>{layer("instrument", "Instruments")}{layer("notes", "Notes and marks")}</S></G>
        <G l="Select" h="select"><B big i="select" l="By Type" dd={e => openMenu(e, [...(["vessel", "rotating", "heat", "valve", "control", "fitting", "instrument", "primary", "mark", "connector"] as Cat[]).map(c => ({ label: lib()?.symbols.find(s => s.cat === c)?.cat_name ?? c, run: () => C.selectType(c) })), "-" as const, ...(lib()?.kinds ?? []).map(k => ({ label: `${k[1]} lines`, run: () => C.selectType(`line:${k[0]}`) }))])} /><B big i="line" l="By Line Number" dd={numberMenu} /></G>
        <G l="Colours" h="colours"><S><label class="ccol">On the screen <select onChange={e => setScreenMode(e.currentTarget.value as ColourMode)}><For each={MODES}>{([k, l]) => <option value={k} selected={screenMode() === k}>{l}</option>}</For></select></label><label class="ccol">In print <select onChange={e => setPrintMode(e.currentTarget.value as ColourMode)}><For each={MODES}>{([k, l]) => <option value={k} selected={printMode() === k}>{l}</option>}</For></select></label></S></G>
        <G l="Theme" h="view"><S><label class="ccol vtheme" title="Auto follows Windows">Window <select onChange={e => setTheme(e.currentTarget.value as "auto" | "light" | "dark")}><For each={[["auto", "Auto (as Windows)"], ["light", "Light"], ["dark", "Dark"]]}>{([k, l]) => <option value={k} selected={theme() === k}>{l}</option>}</For></select></label></S></G>
        <G l="Selection" h="view"><S><label class="chk" title="A small bar of buttons by what you pick: rotate, mirror, reverse the flow, its datasheet…"><input type="checkbox" checked={quickBar()} onChange={e => setQuickBar(e.currentTarget.checked)} />Quick bar by the selection</label><label class="chk" title="Show the Inspector beside the drawing when you pick something (placing symbols keeps the Symbols panel)"><input type="checkbox" checked={followPick()} onChange={e => setFollowPick(e.currentTarget.checked)} />Inspector on a pick</label></S></G>
        <G l="Show" h="view"><S><label class="chk"><input type="checkbox" checked={opts().grid} onChange={e => setOpts({ ...opts(), grid: e.currentTarget.checked })} />Grid</label><label class="chk"><input type="checkbox" checked={showIssues()} onChange={e => setShowIssues(e.currentTarget.checked)} />Problems on the sheet</label></S></G>
      </Show>
      <Show when={tab() === "format"}>
        <Show when={sel().length} fallback={<G l="Selection"><div class="rnote">Pick a symbol or a line on the sheet: what you can do with it appears here.</div></G>}>
          <For each={[...new Set(selActions().map(x => x.group))]}>{g => <G l={g} h={g === "Flow" ? "lines" : g === "Data" ? "inspector" : g === "Off-page" ? "offpage" : "edit"}>
            <For each={selActions().filter(x => x.group === g)}>{x => <B big i={x.i} l={x.l} title={`${x.l}${x.keys ? ` (${x.keys})` : ""}`} off={x.off} run={x.run} />}</For>
          </G>}</For>
          <Show when={selItem()}>{it => <G l="Size" h="edit"><S><For each={[0.75, 1, 1.5]}>{x => <B i="scale" l={`${x}×`} on={it().scale === x} run={() => act({ SetItem: { item: { ...it(), scale: x } } })} />}</For></S></G>}</Show>
          <G l="Arrangement" h="arrangements"><B big i="symbols" l="Apply Arrangement" title="Place the standard valves, instruments, vents and drains round the selected equipment or control valve (Options › Arrangements)" run={() => applyArrangement()} dd={e => openMenu(e, [{ label: "Its own (by class)", run: () => applyArrangement() }, ...arrangementNames().map(n => ({ label: n, run: () => applyArrangement(n) }))])} /></G>
          <G l="Assembly" h="assemblies"><B big i="symbols" l="Save as Assembly" title="Save the selection to place it again as one (a control valve station…)" run={() => import("./assemblies").then(m => m.saveAssembly())} /></G>
          <Show when={selLine()}>{l => <>
            <G l="Line Type" h="lines"><S><For each={(lib()?.kinds ?? []).slice(0, 3)}>{k => <B i="line" l={k[1]} on={l().kind === k[0]} run={() => act({ SetLine: { line: { ...l(), kind: k[0] } } })} />}</For></S><S><For each={(lib()?.kinds ?? []).slice(3, 6)}>{k => <B i="sig" l={k[1]} on={l().kind === k[0]} run={() => act({ SetLine: { line: { ...l(), kind: k[0] } } })} />}</For></S></G>
            <G l="Send" h="send"><B big i="export" l="To Datum Pipe" title="This line as a Datum Pipe model, to start its stress analysis" off={l().kind !== "major" && l().kind !== "minor" && l().kind !== "utility"} run={() => C.send("pipe", String(l().id))} /></G>
          </>}</Show>
        </Show>
      </Show>
      <Show when={tab() === "help"}>
        <G l="Learn"><B big i="report" l="User Guide" title="Every feature, step by step; search it or print it" run={() => setBackstage("guide")} /><B big i="report" l="Getting Started" run={() => D.gettingStarted()} /><B big i="info" l="Glossary" run={() => D.glossary()} /><B big i="help" l="What Is This Tool?" dd={e => openMenu(e, Object.entries(HELP).map(([k, h]) => ({ label: h.t, run: () => helpCard(k) })))} /><B big i="keys" l="Shortcuts" run={() => D.shortcuts()} /><B big i="search" l="Tell Me" run={palette} /></G>
        <G l="Datum Schema on GitHub"><B big i="github" l="GitHub" run={() => call("open_url", { url: GH })} /><B big i="tag" l="Releases" run={() => call("open_url", { url: `${GH}/releases` })} /><B big i="bug" l="Report an Issue" run={() => call("open_url", { url: `${GH}/issues/new` })} /></G>
        <G l="Updates"><B big i="upd" l="Check for Updates" run={() => setBackstage("about")} /><B big i="list" l="Roadmap" run={() => setBackstage("roadmap")} /></G>
      </Show>
    </section>
    </div>
  );
};
