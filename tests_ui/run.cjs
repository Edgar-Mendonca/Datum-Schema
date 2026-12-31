// UI tests: the built window (ui/dist) in Chromium, driving the real engine through the test server
// (crates/core/examples/serve.rs answers the shell's commands over HTTP). Run: npm run test:ui
// (builds the window and the server, then runs this). SHOTS=dir saves screenshots.
const { chromium } = require("playwright");
const { spawn } = require("child_process");
const path = require("path");
const root = path.join(__dirname, "..");
const exe = path.join(root, "target/debug/examples", process.platform === "win32" ? "serve.exe" : "serve");
const port = 8700 + Math.floor(Math.random() * 200);
let failed = 0;
const check = (name, ok, info = "") => { console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : "  " + info}`); if (!ok) failed++; };
const shots = process.env.SHOTS;

(async () => {
  const srv = spawn(exe, [String(port)], { stdio: ["ignore", "pipe", "inherit"] });
  await new Promise((ok, bad) => { srv.stdout.on("data", d => String(d).includes("ready") && ok()); srv.on("exit", c => bad(new Error(`server exited ${c}`))); });
  const url = `http://127.0.0.1:${port}/`;
  const b = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  p.setDefaultTimeout(5000);
  const errors = [];
  p.on("pageerror", e => errors.push(e.message));
  p.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript(() => {
    window.__calls = [];
    window.__TAURI__ = { core: { invoke: async (cmd, args) => { window.__calls.push([cmd, args]); const r = await fetch("/invoke", { method: "POST", body: JSON.stringify({ cmd, args: args ?? {} }) }); const j = await r.json(); if ("err" in j) throw j.err; return j.ok; } }, event: { listen: async () => () => {} } };
  });
  const inv = (cmd, args) => p.evaluate(([c, a]) => window.__TAURI__.core.invoke(c, a), [cmd, args ?? {}]);
  const project = () => inv("state").then(o => o.p);
  // A point on the sheet, on the screen; the lists under the drawing are folded first, so the
  // drawing has its room.
  const scr = async (x, y) => { const at = () => p.evaluate(([x, y]) => window.__toScreen(x, y), [x, y]);
    const inside = ([sx, sy]) => p.evaluate(([sx, sy]) => { const c = document.querySelector(".canvhold .canvas")?.getBoundingClientRect(); return !!c && sx > c.left + 4 && sx < c.right - 4 && sy > c.top + 4 && sy < c.bottom - 4 && !!document.elementFromPoint(sx, sy)?.closest(".dsvg"); }, [sx, sy]);
    let q = await at();
    // A point off the visible drawing: the view is moved to it (same zoom) and looked at again.
    if (!(await inside(q))) { await p.evaluate(([x, y]) => window.__centre(x, y), [x, y]); await p.waitForTimeout(150); q = await at(); }
    return q; };
  const clickAt = async (x, y) => { const [sx, sy] = await scr(x, y); await p.mouse.click(sx, sy); await p.waitForTimeout(250); };
  const dragFrom = async (a, c) => { const [x0, y0] = await scr(...a), [x1, y1] = await scr(...c); await p.mouse.move(x0, y0); await p.mouse.down(); await p.mouse.move((x0 + x1) / 2, (y0 + y1) / 2, { steps: 4 }); await p.mouse.move(x1, y1, { steps: 4 }); await p.mouse.up(); await p.waitForTimeout(300); };
  // A ribbon button: in a folded group (0.11.9), its group's button opens it first.
  const rb = async sel => {
    const el = p.locator(sel).first();
    for (let k = 0; k < 40 && !(await el.isVisible().catch(() => false)); k++) {
      const opened = await el.evaluate(b => { const g = b.closest(".grp"); const f = g?.querySelector(":scope > .gfold"); if (!g || !f || getComputedStyle(f).display === "none") return false; if (!g.classList.contains("open")) f.click(); return true; }).catch(() => false);
      await p.waitForTimeout(opened ? 80 : 50);
    }
    // The pointer, else the button itself (the folding is checked on its own in section 85).
    await el.click({ timeout: 2500 }).catch(() => el.evaluate(b => b.click()));
  };
  const side = async k => { if (!(await p.$(`.rail button[data-side='${k}'].on`))) await p.click(`.rail button[data-side='${k}']`); await p.waitForTimeout(120); };
  const insp = () => side("inspector");
  const place = async (name, x, y) => { await side("symbols"); await p.fill(".psearch", name); await p.click(`.psym:has(span:text-is("${name}"))`); await clickAt(x, y); await side("symbols"); await p.fill(".psearch", ""); };
  const shot = async n => { if (shots) await p.screenshot({ path: `${shots}/${n}.png` }); };
  await p.goto(url);
  await p.waitForTimeout(900);

  // 1. File page: magenta sidebar, the update card, a blank project tile.
  check("File sidebar is the magenta accent", (await p.$eval(".bs aside", el => getComputedStyle(el).backgroundColor)) === "rgb(156, 31, 132)");
  check("the update card names Datum Schema", (await p.textContent(".card .brand")).includes("Datum Schema"));
  await shot("file");
  await p.click(".tile:has(b:text-is('Blank project'))"); await p.waitForTimeout(500);

  // 2. The window: ribbon tabs, the sheet with its frame and title block.
  check("ribbon tabs", JSON.stringify(await p.$$eval(".tabs > button:not(.file):not(.rfold):not(.seltab)", els => els.map(e => e.textContent))) === JSON.stringify(["Home", "Draw", "Drafting", "Symbols", "Lines", "Instruments", "Check", "Lists", "Sheets", "View", "Help"]));
  const frame = await p.$$eval(".frame text", els => els.map(e => e.textContent));
  check("the sheet has zones and a title block", ["A", "H", "8", "PID-001", "DRAWING NO.", "1 of 1"].every(t => frame.includes(t)), JSON.stringify(frame.slice(0, 12)));
  check("the palette has about 80 symbols", (await p.$$(".psym")).length >= 50);

  // 3. Place two vessels; they get tags V-101 and V-102.
  await place("Vertical vessel", 80, 100);
  await place("Vertical vessel", 260, 100);
  let pr = await project();
  const tagOf = (pr, it) => pr.objects.find(o => o.id === it.obj)?.tag;
  // A conversion is reviewed before it goes in (0.12.1): Review, then Add.
  const reviewAndAdd = async () => { await p.click(".dlg footer .btn.pri"); await p.waitForSelector(".cvrevt", { timeout: 30000 }); await p.click(".dlg footer .btn.pri"); };
  check("placing a symbol from the palette", pr.items.length === 2 && tagOf(pr, pr.items[0]) === "V-101" && tagOf(pr, pr.items[1]) === "V-102", JSON.stringify(pr.items.map(i => tagOf(pr, i))));

  // 4. Draw a line from the first vessel's right lower nozzle (90, 108) to the second's left lower (250, 108).
  await dragFrom([90, 108], [250, 108]);
  pr = await project();
  const l0 = pr.lines[0];
  check("dragging port to port draws a line", pr.lines.length === 1 && l0.a.at === "port" && l0.a.item === pr.items[0].id && l0.b.at === "port" && l0.b.item === pr.items[1].id, JSON.stringify(pr.lines));
  check("the new line gets the sheet's next sequence number", pr.objects.find(o => o.id === l0?.obj)?.data.seq === "1001");
  // 4a. While dragging from a port, the line is drawn under the mouse.
  await p.keyboard.press("Control+z"); await p.waitForTimeout(300);
  { const [x0, y0] = await scr(90, 108); await p.mouse.move(x0, y0); await p.mouse.down(); await p.mouse.move(x0 + 80, y0 + 50, { steps: 5 }); await p.waitForTimeout(100);
    const r = await p.$eval(".dsvg .wiring path.temp", e => { const b = e.getBoundingClientRect(); return [b.right, b.bottom]; }).catch(() => null);
    check("dragging from a port draws the line under the mouse", !!r && Math.abs(r[0] - (x0 + 80)) < 3 && Math.abs(r[1] - (y0 + 50)) < 3, JSON.stringify([r, x0 + 80, y0 + 50]));
    await p.keyboard.press("Escape"); await p.mouse.up(); await p.waitForTimeout(200); }
  await p.keyboard.press("Control+y"); await p.waitForTimeout(300);
  check("redo brings the line back", (await project()).lines.length === 1);
  // 4b. The same line by clicks: click the start port, the line follows the mouse, click the end port.
  await p.keyboard.press("Control+z"); await p.waitForTimeout(300);
  check("undo takes the line away", (await project()).lines.length === 0);
  { const [x0, y0] = await scr(90, 108), [x1, y1] = await scr(250, 108);
    await p.mouse.click(x0, y0); await p.waitForTimeout(150);
    await p.mouse.move((x0 + x1) / 2, y0 + 40, { steps: 5 }); await p.waitForTimeout(150);
    await shot("line-follows");
    const wb = await p.$eval(".dsvg .wiring path.temp", e => { const r = e.getBoundingClientRect(); return [r.right, r.bottom]; });
    check("after a click on a port the line follows the mouse", Math.abs(wb[0] - (x0 + x1) / 2) < 3 && Math.abs(wb[1] - (y0 + 40)) < 3 && (await project()).lines.length === 0, JSON.stringify([wb, (x0 + x1) / 2, y0 + 40]));
    await p.mouse.move(x1, y1, { steps: 5 }); await p.waitForTimeout(150);
    check("the line snaps to the port under the mouse", (await p.$$(".dsvg .wiring .wsnap")).length === 1);
    await p.mouse.click(x1, y1); await p.waitForTimeout(400); }
  pr = await project();
  check("the second click ends the line on the port", pr.lines.length === 1 && pr.lines[0].a.at === "port" && pr.lines[0].b.at === "port" && pr.lines[0].b.item === pr.items[1].id && !(await p.$(".dsvg .wiring")), JSON.stringify(pr.lines));
  { const [x0, y0] = await scr(90, 108); await p.mouse.click(x0, y0); await p.mouse.move(x0 + 60, y0 + 60, { steps: 3 }); await p.keyboard.press("Escape"); await p.waitForTimeout(200); }
  check("Escape drops a line being drawn", !(await p.$(".dsvg .wiring")) && (await project()).lines.length === 1);

  // 5. Drop a gate valve on the line: it goes in, the line splits in two, both keep the data.
  await place("Gate valve", 170, 108.5);
  pr = await project();
  const gv = pr.items.find(i => i.sym === "gate");
  check("a valve dropped on a line splits it", pr.lines.length === 2 && !!gv && pr.lines.some(l => l.b.at === "port" && l.b.item === gv.id) && pr.lines.some(l => l.a.at === "port" && l.a.item === gv.id), JSON.stringify(pr.lines.map(l => [l.a, l.b])));
  check("the valve sits on the line", gv && Math.abs(gv.y - 108) < 1e-9);
  await shot("split");

  // 6. The inspector edits the title block, and the frame follows.
  await p.keyboard.press("Escape"); await p.click(".canvas", { position: { x: 30, y: 30 } }); await p.waitForTimeout(200);
  await insp(); const company = p.locator(".insp .iprow:has(label:text-is('Company')) input");
  await company.fill("ACME Process <b>"); await company.press("Tab"); await p.waitForTimeout(400);
  const frame2 = await p.$$eval(".frame text", els => els.map(e => e.textContent));
  check("the title block shows the company as text", frame2.includes("ACME Process <b>"));

  // 7. Undo and redo.
  await p.click(".canvas", { position: { x: 30, y: 30 } }); await p.keyboard.press("Control+z"); await p.waitForTimeout(300);
  check("undo takes back the last edit", (await project()).title.company === "");
  await p.keyboard.press("Control+y"); await p.waitForTimeout(300);
  check("redo puts it back", (await project()).title.company === "ACME Process <b>");

  // 8. Save writes a .dschema that opens again with the same drawing.
  await p.keyboard.press("Control+s"); await p.waitForTimeout(300);
  const saved = (await inv("exports")).filter(e => e.kind === "dschema").pop();
  check("save writes the project", !!saved && JSON.parse(saved.text).items.length === 3);
  check("the project file is SQLite and reads back the same", saved?.sqlite === true);

  // 9. Dark theme draws without errors.
  await p.click(".tabs button:text-is('View')"); const theme0 = await p.inputValue(".vtheme select"); await p.selectOption(".vtheme select", "dark"); await p.waitForTimeout(200);
  check("dark theme", (await p.evaluate(() => document.documentElement.dataset.theme)) === "dark");
  await shot("dark");

  await p.selectOption(".vtheme select", theme0); await p.click(".tabs button:text-is('Home')"); await p.waitForTimeout(200);

  // 10. Find the faults: the Checks panel lists the planted faults; the status bar counts them.
  // A bottom tab: on the bar, or under More when the bar is full.
  const btab = async name => {
    const b = await p.$(`.btabs button.bt:has-text("${name}")`);
    if (b && await b.isVisible()) return b.click();
    await p.click(`.btabs:has(button.bt:has-text("${name}")) .bmore`); await p.click(`.menu button:has-text("${name}")`);
  };
  const openEx = async name => {
    await p.evaluate(() => document.querySelector(".tabs .file").click()); await p.waitForTimeout(200);
    await p.click(`.tile:has(b:text-is("${name}"))`); await p.waitForTimeout(300);
    const d = await p.$('.dlg button:has-text("Don\'t save")'); if (d) { await d.click(); await p.waitForTimeout(300); }
    await p.waitForTimeout(600);
  };
  await openEx("Find the faults");
  const rules = await p.$$eval(".ctbl tbody tr td:nth-child(2)", els => els.map(e => e.textContent));
  check("the Checks panel lists the planted faults", JSON.stringify(rules) === JSON.stringify(["1", "2", "4", "7", "8", "9", "11", "13"]), JSON.stringify(rules));
  check("the status bar counts errors and warnings", (await p.textContent(".status .sbtn")).includes("3 errors · 5 warnings"));
  await shot("faults");
  // 10b. Each rule's outcome (0.12.3): exactly the planted faults fail; the rest pass, are
  // unknown with the reason, or have nothing to check.
  await p.click(".cfilter .cbyrule"); await p.waitForSelector(".couttbl");
  { const outs = await p.$$eval(".couttbl tbody tr", trs => trs.map(t => [t.getAttribute("data-rule"), [...t.classList].find(c => c !== "out")]));
    check("every rule has an outcome", outs.length === 28 && outs.every(o => ["pass", "fail", "unknown", "off", "none"].includes(o[1])), JSON.stringify(outs));
    check("exactly the planted faults fail", JSON.stringify(outs.filter(o => o[1] === "fail").map(o => o[0])) === JSON.stringify(["1", "2", "4", "7", "8", "9", "11", "13"]), JSON.stringify(outs));
    const unk = await p.$$eval(".couttbl tr.out.unknown td:last-child", els => els.map(e => e.textContent));
    check("an unknown says what could not be decided and why", unk.length >= 1 && unk.every(t => /^\d+: \w/.test(t)), JSON.stringify(unk));
    check("the panel says how much was decided", /\d+ pass · 8 fail · \d+ unknown · \d+ nothing to check; \d+ of \d+ things decided/.test((await p.textContent(".cfilter .csum")) ?? ""), await p.textContent(".cfilter .csum")); }
  await p.click(".cfilter .cbyrule"); await p.waitForSelector(".ctbl:not(.couttbl)");

  // 11. Click the pump issue: pump B is selected; then fix it with a check valve and the issue clears.
  await p.click(".ctbl tr:has(td:text-is('8'))"); await p.waitForTimeout(500);
  let pr2 = await project();
  const pumpB = pr2.items.filter(i => i.sym === "pump_cent").sort((a, b) => b.y - a.y)[0];
  const selIds = await p.evaluate(() => [...document.querySelectorAll(".it.sel")].length);
  check("clicking an issue selects what it is about", selIds === 1);
  // Pump B's discharge runs along y = 184 to the gate at x = 205; drop a check valve at x = 186.
  await place("Check valve", 186, 184);
  pr2 = await project();
  const rules2 = await p.$$eval(".ctbl tbody tr td:nth-child(2)", els => els.map(e => e.textContent));
  check("a check valve on pump B's discharge clears check 8", !rules2.includes("8") && pr2.items.filter(i => i.sym === "check").length === 2, JSON.stringify(rules2));
  void pumpB;

  // 12. The line list: rows from the drawing, hydraulics; export it to CSV.
  await btab('Line list'); await p.waitForTimeout(500);
  const lrows = await p.$$eval(".lists tbody tr.f td:first-child", els => els.map(e => e.textContent));
  check("the line list lists the line numbers", lrows.includes('3"-P-1003-A1A') && lrows.includes('4"-P-1001-A1A'), JSON.stringify(lrows));
  await p.click(".cfilter button:has-text('CSV')"); await p.waitForTimeout(400);
  const csv = (await inv("exports")).filter(e => e.kind === "csv").pop();
  check("the line list exports to CSV", !!csv && csv.text.startsWith("Line number,Size,") && csv.text.includes('"3""-P-1003-A1A"'), csv?.text.slice(0, 200));
  // Editing a cell edits the drawing: the service of a line.
  const cell = p.locator(".lists tbody tr.f").filter({ has: p.locator("td:first-child", { hasText: '3"-P-1007-A1A' }) }).locator("td:nth-child(7) input");
  await cell.fill("Receiver outlet, edited"); await cell.press("Enter"); await p.waitForTimeout(400);
  pr2 = await project();
  check("editing the list edits the line", pr2.objects.some(o => o.data.service === "Receiver outlet, edited"));
  await btab('Equipment'); await p.waitForTimeout(400);
  check("the equipment list", (await p.$$eval(".lists tbody tr.f td:first-child input", els => els.map(e => e.value))).includes("V-101"));

  // 13. DXF of the sheet.
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title='DXF']"); await p.waitForTimeout(500);
  const dxf = (await inv("exports")).filter(e => e.kind === "dxf").pop();
  check("DXF export writes an R12 drawing", !!dxf && dxf.text.includes("AC1009") && dxf.text.includes("SYM_PUMP_CENT") && dxf.text.trimEnd().endsWith("EOF"));

  // 14. A second sheet with an off-page connector pair; double-click jumps to the partner.
  await openEx("Pump transfer");
  await place("Off-page connector", 395, 60);
  const opA = (await project()).items.find(i => i.sym === "offpage");
  await p.click(".stabs .sadd"); await p.waitForTimeout(500);
  await place("Off-page connector", 30, 60);
  pr2 = await project();
  const opB = pr2.items.find(i => i.sym === "offpage" && i.id !== opA.id);
  check("a new sheet is numbered PID-002", pr2.sheets.length === 2 && pr2.sheets[1].number === "PID-002" && opB.sheet === pr2.sheets[1].id);
  // Pair them in the window: the new connector is selected; Lines › Pair….
  await p.click(".tabs button:text-is('Lines')"); await rb(".ribbon button[title='Pair…']"); await p.waitForTimeout(300);
  await p.click(".dlg tr.f"); await p.click(".dlg .btn.pri"); await p.waitForTimeout(400);
  pr2 = await project();
  check("pairing off-page connectors", pr2.items.find(i => i.id === opA.id).link === opB.id);
  const [cx, cy] = await scr(30, 60); await p.mouse.dblclick(cx, cy); await p.waitForTimeout(600);
  const onSheet = await p.$eval(".stabs button.on", e => e.textContent);
  check("double-clicking an off-page connector jumps to its partner's sheet", onSheet === "PID-100", onSheet);

  // 15. A legend sheet shows the symbols used.
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title*='every symbol']"); await p.waitForTimeout(600);
  const legend = await p.$$eval(".legend text", els => els.map(e => e.textContent));
  check("the legend sheet lists the symbols used", legend.includes("Centrifugal pump") && legend.includes("Gate valve") && legend.includes("LEGEND"), JSON.stringify(legend.slice(0, 8)));
  await shot("legend");

  // 16. A Hold cloud and a note.
  await p.click(".stabs button:text-is('PID-100')"); await p.waitForTimeout(400);
  await p.click(".tabs button:text-is('Draw')"); await rb(".ribbon button[title='Hold Cloud']"); await clickAt(250, 220);
  check("a Hold cloud", (await project()).notes.some(n => n.kind === "hold") && (await p.$$(".note.hold path")).length > 10);

  // 17. Print: the pages are drawn (sheets, lists, legend).
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Print')"); await p.waitForTimeout(1200);
  const pages = await p.$$(".pprev .pwrap");
  check("the print preview has the sheets and the lists", pages.length >= 4, String(pages.length));
  check("printed sheets are drawn as SVG with the title block", (await p.$$eval(".pprev .ppage svg text", els => els.map(e => e.textContent))).includes("DRAWING NO."));
  await shot("print");
  await p.click(".bs .back"); await p.waitForTimeout(300);

  // 18. Keyboard: duplicate takes the next free tag, R turns, Delete of a valve joins its line again.
  await openEx("Pump transfer");
  pr2 = await project();
  const pumpA = pr2.items.find(i => tagOf(pr2, i) === "P-101A");
  await p.click(".canvas", { position: { x: 5, y: 5 } });
  const [pax, pay] = await scr(pumpA.x, pumpA.y + 2); await p.mouse.click(pax, pay); await p.waitForTimeout(200);
  await p.keyboard.press("Control+d"); await p.waitForTimeout(500);
  pr2 = await project();
  check("Ctrl+D duplicates with the next free tag", pr2.objects.some(o => o.tag === "P-101C"), JSON.stringify(pr2.objects.filter(o => o.class === "pump_cent").map(o => o.tag)));
  await p.keyboard.press("r"); await p.waitForTimeout(300);
  { const q = await project(); check("R turns the selection", q.items.find(i => tagOf(q, i) === "P-101C")?.rot === 1); }
  await p.keyboard.press("Delete"); await p.waitForTimeout(300);
  check("deleting the last symbol of an object asks", !!(await p.$('.dlg header:has-text("Delete")')));
  await p.keyboard.press("Enter"); await p.waitForTimeout(300);
  check("…and Enter deletes the object", !(await project()).objects.some(o => o.tag === "P-101C"));
  const lines0 = (await project()).lines.length;
  const q0 = await project(); const hv = q0.items.find(i => tagOf(q0, i) === "HV-101");
  const [hx, hy] = await scr(hv.x, hv.y); await p.mouse.click(hx, hy); await p.waitForTimeout(200);
  await p.keyboard.press("Delete"); await p.waitForTimeout(300);
  await p.keyboard.press("Enter"); await p.waitForTimeout(400);
  pr2 = await project();
  check("deleting an in-line valve joins its two lines again", !pr2.objects.some(o => o.tag === "HV-101") && pr2.lines.length === lines0 - 1);

  // 19. US units: the Inspector and the lists follow; the file keeps SI.
  await p.click(".tabs button:text-is('Home')"); await rb(".ribbon button:has-text('US: psi')"); await p.waitForTimeout(400);
  await btab('Line list'); await p.waitForTimeout(400);
  const heads = await p.$$eval(".lists thead th", els => els.map(e => e.textContent));
  check("US units in the line list", heads.some(h => h.includes("(gpm)")) && heads.some(h => h.includes("(psi)")), JSON.stringify(heads));
  check("the file keeps SI", (await project()).objects.find(o => o.data.flow)?.data.flow < 0.01);

  // 20. Tell Me finds a command.
  await p.keyboard.press("Control+k"); await p.waitForTimeout(200);
  { const bg = await p.$eval(".ov.high", e => getComputedStyle(e).backgroundColor);
    const alpha = +(bg.match(/rgba\([^)]*,\s*([\d.]+)\)/)?.[1] ?? 1);
    check("Tell Me dims the window behind it instead of hiding it", alpha > 0 && alpha < 0.5 && await p.isVisible(".ribbon"), bg); }
  await p.keyboard.type("equipment list"); await p.keyboard.press("Enter"); await p.waitForTimeout(400);
  check("Tell Me runs a command", (await p.textContent(".btabs button.on")).includes("Equipment"));

  // 21. The exhibition check: every example opens with 0 errors, prints and exports DXF.
  for (const name of ["Pump transfer", "Compressor package", "Exchanger loop", "Crude preheat (PFD)"]) {
    await openEx(name);
    const errs = await p.textContent(".status .sbtn");
    check(`${name} opens with 0 errors and 0 warnings`, errs.includes("0 errors · 0 warnings"), errs);
    await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title='DXF']"); await p.waitForTimeout(400);
    const dx = (await inv("exports")).filter(e => e.kind === "dxf").pop();
    check(`${name} exports DXF`, !!dx && dx.text.trimEnd().endsWith("EOF"));
    await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Print')"); await p.waitForSelector(".pprev .pwrap").catch(() => {}); await p.waitForTimeout(600);
    check(`${name} prints`, (await p.$$(".pprev .pwrap")).length >= 3);
    await p.click(".bs .back"); await p.waitForTimeout(200);
  }

  // 22. Classes: add a required attribute to Pump in Options; pumps show it and check 6 asks for it.
  await openEx("Pump transfer");
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(400);
  await p.selectOption(".classes select", "Pump");
  await p.fill(".addattr input >> nth=0", "Seal plan");
  await p.click(".addattr label.chk input");
  await p.click(".addattr button"); await p.waitForTimeout(400);
  check("a project attribute is added to a class", (await project()).settings.user_attrs.some(u => u.class === "Pump" && u.attr.key === "seal_plan" && u.attr.required));
  await p.click(".bs .back"); await p.waitForTimeout(400);
  await btab('Checks'); await p.waitForTimeout(300);
  check("check 6 asks for the required attribute", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("seal plan")));
  const pq = await project(); const pa = pq.items.find(i => tagOf(pq, i) === "P-101A");
  const [sx, sy] = await scr(pa.x, pa.y + 2); await p.mouse.click(sx, sy); await p.waitForTimeout(300);
  await insp(); check("the Inspector shows the class's new attribute", (await p.textContent(".insp")).includes("Seal plan *"));

  // 23. The Plant panel: the hierarchy with every object; remove a pump from the sheet only, it
  // stays (not drawn); draw it again from the panel.
  await openEx("Pump transfer");
  await side("plant"); await p.waitForTimeout(300);
  const tree = await p.$$eval(".plant .ptag", els => els.map(e => e.textContent));
  check("the Plant panel lists the objects", tree.includes("P-101A") && tree.includes("V-101") && tree.some(t => t.includes("P-1003")), JSON.stringify(tree.slice(0, 10)));
  check("the hierarchy has its levels", (await p.$$eval(".plant .pnname", els => els.map(e => e.textContent))).join("|") === "Plant 1|Unit 100|Area 1");
  let q1 = await project(); const pb = q1.items.find(i => tagOf(q1, i) === "P-101B");
  const [bx, by] = await scr(pb.x, pb.y + 2); await p.mouse.click(bx, by); await p.waitForTimeout(200);
  await p.keyboard.press("Delete"); await p.waitForTimeout(300);
  await p.click(".dlg button:has-text('Remove from this sheet only')"); await p.waitForTimeout(400);
  q1 = await project();
  check("removed from the sheet, the object stays", q1.objects.some(o => o.tag === "P-101B") && !q1.items.some(i => tagOf(q1, i) === "P-101B"));
  check("the Plant panel shows it not drawn", (await p.textContent(".plant .porow.undrawn")).includes("P-101B"));
  await p.click(".plant .porow.undrawn", { button: "right" }); await p.click(".menu button:has-text('Draw it on this sheet')");
  await clickAt(160, 190);
  q1 = await project();
  check("an object can be drawn again from the Plant panel", q1.items.some(i => tagOf(q1, i) === "P-101B") && q1.objects.filter(o => o.tag === "P-101B").length === 1);
  await side("symbols");

  // 24. Datasheets: LT-101's datasheet takes the conditions of the line it measures; a value typed
  // on it goes to the object; it prints on one A4 page.
  const q2 = await project(); const lt = q2.items.find(i => tagOf(q2, i) === "LT-101");
  { const [lx, ly] = await scr(lt.x, lt.y); await p.mouse.click(lx, ly); await p.waitForTimeout(200); }
  await insp(); await p.click(".insp button:has-text('Datasheet')"); await p.waitForSelector(".dspage .ds");
  const dsText = await p.textContent(".dspage .ds");
  check("an instrument's datasheet has its sections", ["General", "Process conditions", "Instrument", "Specification"].every(t => dsText.includes(t)), dsText.slice(0, 200));
  check("the datasheet takes the process conditions from the vessel it is tapped to", dsText.includes("Mounted onV-101") && dsText.includes("from V-101"), dsText.slice(0, 400));
  check("a new datasheet is not issued yet", (await p.textContent(".dspage .dsrev")).includes("Not issued yet"));
  await p.click(".dsbar button:has-text('Issue…')"); await p.waitForSelector(".dlg header:has-text('Issue the datasheet')");
  check("the first issue suggests revision A", (await p.inputValue(".dlg .form input.mono")) === "A");
  await p.fill(".dlg .form input[placeholder='What this issue is for']", "For comment"); await p.keyboard.press("Enter"); await p.waitForTimeout(400);
  check("issuing gives the datasheet its revision and status", (await p.textContent(".dspage .dsrev")).includes("Rev A · Preliminary") && (await p.textContent(".dspage .ds.revs")).includes("For comment"));
  await p.fill(".dspage .ds tr:has(td:text-is('Manufacturer')) input", "Acme Instruments"); await p.keyboard.press("Tab"); await p.waitForTimeout(300);
  check("a value typed on the datasheet goes to the object", (await project()).objects.find(o => o.tag === "LT-101")?.data.manufacturer === "Acme Instruments");
  check("a value changed since the issue is marked Δ", (await p.textContent(".dspage .ds tr.chg:has(td:text-is('Manufacturer')) td.dlt")) === "Δ" && (await p.textContent(".dspage .dsrev")).includes("Δ 1 changed since"));
  await p.click(".dsbar button:has-text('Print')"); await p.waitForSelector(".pprev .pwrap");
  const dsPages = await p.$$eval(".pprev .pwrap", els => els.map(e => e.textContent));
  check("one datasheet prints on one page", dsPages.length === 1 && dsPages[0].includes("LT-101") && dsPages[0].includes("Acme Instruments"), JSON.stringify(dsPages.map(t => t.slice(0, 60))));
  await p.click(".printpage button:has-text('Back to the drawing')"); await p.waitForTimeout(200);
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Datasheets')"); await p.waitForSelector(".lists .egrid tbody tr.f");
  const ixRow = await p.$$eval(".lists .egrid tbody tr.f", els => els.map(e => [...e.querySelectorAll("td")].map(td => td.textContent)).find(c => c[0] === "LT-101"));
  check("the datasheet index shows its revision, status and changes", !!ixRow && ixRow[2] === "A" && ixRow[3] === "Preliminary" && ixRow[6] === "Δ 1", JSON.stringify(ixRow));
  await p.click(".lists button:has-text('shown…')"); await p.waitForSelector(".dlg header:has-text('datasheets')");
  await p.click(".dlg footer button:has-text('Issue')"); await p.waitForTimeout(500);
  const ixAll = await p.$$eval(".lists .egrid tbody tr.f", els => els.map(e => [...e.querySelectorAll("td")].map(td => td.textContent)));
  check("issuing every datasheet shown gives each its next revision", ixAll.length >= 5 && ixAll.every(c => c[3] === "Preliminary" && c[6] === "none") && ixAll.find(c => c[0] === "LT-101")?.[2] === "B" && ixAll.filter(c => c[0] !== "LT-101").every(c => c[2] === "A"), JSON.stringify(ixAll.map(c => c.slice(0, 4))));

  // 25. Import from Excel: export the datasheets, change a value, import the workbook: the preview
  // lists the change and leaves the line's values alone; Import writes it back.
  await inv("export", { kind: "datasheets", what: "", sheet: 0 });
  const ltObj = (await project()).objects.find(o => o.tag === "LT-101").id;
  await inv("apply", { op: { SetData: { ids: [ltObj], key: "manufacturer", val: "Other Co" } } });
  await p.click(".lists button:has-text('Import Excel')"); await p.waitForSelector(".dlg header:has-text('Import datasheets')");
  const imRows = await p.$$eval(".dlg .imtbl tbody tr", els => els.map(e => e.textContent));
  await shot("import-preview");
  check("the import preview lists the changed value", imRows.some(t => t.includes("LT-101") && t.includes("Manufacturer") && t.includes("Other Co") && t.includes("Acme Instruments")), JSON.stringify(imRows.slice(0, 5)));
  check("the preview never imports the line's values", !(await p.textContent(".dlg")).includes("Operating pressure") || imRows.every(t => !t.includes("Operating pressure")));
  await p.click(".dlg footer button.pri"); await p.waitForTimeout(400);
  check("Import writes the ticked values", (await project()).objects.find(o => o.tag === "LT-101").data.manufacturer === "Acme Instruments");

  // 26. The company layout: a form number and a hidden row, in Options › Datasheets.
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(400);
  await p.fill(".dslayout input[placeholder^='e.g. IDS']", "IDS-001"); await p.keyboard.press("Tab"); await p.waitForTimeout(300);
  await p.click(".dslayout .dssec:has(b:text-is('Specification')) label.chk:has-text('Model') input"); await p.waitForTimeout(300);
  const lay = (await project()).settings.ds_layout;
  check("the layout keeps the form number and the hidden row", lay.form === "IDS-001" && lay.hidden.includes("Specification › Model"), JSON.stringify(lay));
  await p.click(".bs .back"); await p.waitForTimeout(300);
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Datasheets')"); await p.waitForSelector(".lists .egrid tbody tr.f");
  await p.locator(".lists .egrid tbody tr.f").filter({ has: p.locator("td", { hasText: /^LT-101$/ }) }).click(); await p.waitForSelector(".dspage .ds");
  const dsT = await p.textContent(".dspage");
  check("the datasheet follows the layout", dsT.includes("Form IDS-001") && !(await p.$$eval(".dspage .ds td:first-child", els => els.map(e => e.textContent))).includes("Model"));
  await p.click(".stabs .dtab .dx"); await p.waitForTimeout(200);

  // 27. Loop diagrams: L-101 is drawn with its devices; wiring typed in the table shows on it.
  await rb(".ribbon button:has-text('Loop Diagrams')"); await p.waitForSelector(".dlg .loopsvg svg");
  check("the loop list has L-101", (await p.$$eval(".looplist b", els => els.map(e => e.textContent))).includes("L-101"));
  await p.click(".looplist button:has(b:text-is('L-101'))"); await p.waitForTimeout(300);
  const svgT = await p.$$eval(".dlg .loopsvg svg text", els => els.map(e => e.textContent));
  check("the loop diagram draws the loop on a sheet", ["FIELD", "JUNCTION BOX", "CONTROL SYSTEM", "LD-L-101", "LT", "LIC"].every(s => svgT.includes(s)), JSON.stringify(svgT.slice(0, 20)));
  await p.fill(".loopw tbody tr:has(td:text-is('LT-101')) td:nth-child(2) input", "JB-101"); await p.keyboard.press("Tab"); await p.waitForTimeout(400);
  check("wiring typed on the loop diagram shows on it", (await p.$$eval(".dlg .loopsvg svg text", els => els.map(e => e.textContent))).includes("JB-101") && (await project()).objects.find(o => o.tag === "LT-101").data.jb === "JB-101");
  await shot("loop-diagram");
  await p.click(".dlg footer button:has-text('Print')"); await p.waitForSelector(".pprev .pwrap");
  const lpages = await p.$$eval(".pprev .pwrap", els => els.map(e => e.textContent));
  check("one loop diagram prints on one page", lpages.length === 1 && lpages[0].includes("JB-101"), JSON.stringify(lpages.map(t => t.slice(0, 50))));
  await p.click(".printpage button:has-text('Back to the drawing')"); await p.waitForTimeout(200);

  // 28. The symbol search opens beside the double-clicked point and leaves the drawing in view.
  const n28 = (await project()).items.length;
  // An empty spot in the upper part of the sheet (clear of symbols and lines, above the bottom panel).
  const q27 = await project();
  const pts = q27.lines.flatMap(l => l.pts).concat(q27.items.map(i => [i.x, i.y]));
  const cv = await p.$eval(".dsvg", e => { const r = e.getBoundingClientRect(); return [r.left + 30, r.top + 30, r.right - 30, r.bottom - 30]; });
  let spot = null;
  for (let y = 20; y <= 280 && !spot; y += 10) for (let x = 20; x <= 400; x += 10) {
    const [sx, sy] = await scr(x, y);
    if (sx > cv[0] && sx < cv[2] && sy > cv[1] && sy < cv[3] && q27.items.every(i => Math.hypot(i.x - x, i.y - y) > 25) && pts.every(q => Math.hypot(q[0] - x, q[1] - y) > 20)) { spot = [x, y]; break; }
  }
  { const [qx, qy] = await scr(spot[0], spot[1]); await p.mouse.dblclick(qx, qy); await p.waitForSelector(".qpop input");
    const box = await p.$eval(".qpop", e => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; });
    const bg = await p.$eval(".ov.pop", e => getComputedStyle(e).backgroundColor);
    await p.fill(".qpop input", "valve"); await p.waitForTimeout(100); await shot("quick-search"); await p.fill(".qpop input", "");
    check("the symbol search is a small popover beside the point", Math.abs(box[0] - qx) < 40 && box[2] < 360 && box[3] < 340 && (bg === "rgba(0, 0, 0, 0)" || bg === "transparent"), JSON.stringify([box, qx, qy, bg]));
    await p.fill(".qpop input", "ball"); await p.keyboard.press("Enter"); await p.waitForTimeout(400); }
  const q28 = await project();
  check("Enter places the symbol at the point", q28.items.length === n28 + 1 && q28.items.some(i => i.sym === "ball" && Math.abs(i.x - spot[0]) < 3 && Math.abs(i.y - spot[1]) < 3), JSON.stringify(spot));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(300);

  // 29. Cause and effect, DEXPI and loop DXF on the compressor package.
  await openEx("Compressor package");
  await shot("compressor");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Cause & Effect')"); await p.waitForSelector(".dlg .cem");
  await shot("cause-effect");
  const cemRows = await p.$$eval(".dlg .cem tbody tr", els => els.map(e => [...e.querySelectorAll("td")].map(td => td.textContent)));
  const cemHead = await p.$$eval(".dlg .cem th.eff b", els => els.map(e => e.textContent));
  check("the cause-and-effect matrix is read from the interlock", JSON.stringify(cemRows.map(r => r[0])) === '["LSHH-202","TSHH-203"]' && JSON.stringify(cemHead) === '["M-201","UV-201"]' && cemRows.every(r => r.slice(3).every(c => c === "UY-202")), JSON.stringify([cemRows, cemHead]));
  check("each effect says what it does", JSON.stringify(await p.$$eval(".dlg .cem th.act", els => els.map(e => e.textContent))) === '["Stop","Open"]');
  await p.click(".dlg footer button:has-text('Print')"); await p.waitForSelector(".pprev .pwrap");
  const cpages = await p.$$eval(".pprev .pwrap", els => els.map(e => e.textContent));
  check("the matrix prints on one page", cpages.length === 1 && cpages[0].includes("LSHH-202") && cpages[0].includes("UY-202"), JSON.stringify(cpages.map(t => t.slice(0, 60))));
  await p.click(".printpage button:has-text('Back to the drawing')"); await p.waitForTimeout(200);
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('DEXPI')"); await p.waitForTimeout(400);
  { const ex = await inv("exports"); const dx = ex.filter(e => e.kind === "dexpi").pop();
    check("the sheet exports in the DEXPI exchange format", !!dx && dx.text.includes("<PlantModel") && dx.text.includes('ComponentClass="CentrifugalCompressor"') && dx.text.trimEnd().endsWith("</PlantModel>")); }
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Loop Diagrams')"); await p.waitForSelector(".dlg .loopsvg svg");
  await p.click(".dlg footer button:text-is('DXF')"); await p.waitForTimeout(400);
  { const ex = await inv("exports"); const dx = ex.filter(e => e.kind === "loopdxf").pop();
    check("a loop diagram exports to DXF", !!dx && dx.text.includes("LD-") && dx.text.trimEnd().endsWith("EOF")); }
  await p.keyboard.press("Escape"); await p.waitForTimeout(200);

  // 29b. DEXPI 2.0 (0.11.20): the same sheet as DEXPI XML with its drawing.
  await p.keyboard.press("Escape").catch(() => {}); await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('DEXPI 2.0')"); await p.waitForTimeout(400);
  { const ex = await inv("exports"); const dx = ex.filter(e => e.kind === "dexpi2").pop();
    check("the sheet exports as DEXPI 2.0 with its drawing", !!dx && dx.text.startsWith("<Model") && dx.text.includes('type="Plant/ProcessEquipment.CentrifugalCompressor"') && dx.text.includes('type="Core/Diagram.ShapeUsage"') && dx.text.trimEnd().endsWith("</Model>")); }

  // 30. DEXPI import: the compressor package exported above opens again as a new project.
  const before30 = await project();
  await p.click(".tabs .file"); await p.click(".bs .tile:has-text('From a DEXPI file')"); await p.waitForTimeout(300);
  if (await p.$(".dlg header:has-text('Save changes')")) { await p.click(".dlg footer button:has-text(\"Don't save\")"); await p.waitForTimeout(500); }
  await p.waitForTimeout(500);
  { const q = await project(); const tags = pr => pr.objects.map(o => o.tag).filter(Boolean).sort().join(",");
    // The DEXPI 2.0 export above: every line, the motor's drive among them (0.11.23).
    check("a DEXPI file opens as a new project with the same plant", tags(q) === tags(before30) && q.lines.length === before30.lines.length, JSON.stringify([q.objects.length, before30.objects.length, q.lines.length, before30.lines.length]));
    check("the imported project checks clean", (await p.textContent(".status")).includes("0 errors")); }

  // 31. A check valve fitted the wrong way round: check 8 says so; Turn round fixes it.
  await openEx("Pump transfer");
  { const q = await project(); const hv = q.items.find(i => tagOf(q, i) === "HV-103");
    const [hx, hy] = await scr(hv.x, hv.y);
    await p.mouse.click(hx, hy, { button: "right" }); await p.click(".menu button:has-text('Turn round')"); await p.waitForTimeout(400);
    await btab('Checks'); await p.waitForTimeout(300);
    check("check 8 finds a check valve fitted the wrong way round", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("wrong way round")));
    await p.mouse.click(hx, hy, { button: "right" }); await p.click(".menu button:has-text('Turn round')"); await p.waitForTimeout(400);
    check("Turn round puts it right", !(await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("wrong way round"))); }

  // 32. A client's legend (DXF) becomes a symbol library; the project is drawn to it, and back.
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Libraries')"); await p.waitForTimeout(200);
  await p.click(".libraries button:has-text('Import a legend')"); await p.waitForSelector(".libtbl tbody tr");
  { const rows = await p.$$eval(".libtbl tbody tr", els => els.length);
    const matched = await p.$$eval(".libtbl tbody tr:not(.warn)", els => els.length);
    check("the legend's symbols are read, most matched to ours", rows >= 4 && matched / rows >= 0.8, `${matched}/${rows}`); }
  await p.click(".libtbl tbody tr:first-child button:has-text('Edit')"); await p.waitForSelector(".pedsvg");
  { const n0 = await p.$$eval(".pedport", els => els.length);
    const bx = await p.$(".pedsvg").then(e => e.boundingBox());
    await p.mouse.click(bx.x + bx.width * 0.5, bx.y + bx.height * 0.2); await p.waitForTimeout(200);
    check("a click adds a connection point", (await p.$$eval(".pedport", els => els.length)) === n0 + 1);
    await p.click(".pedside button:has-text('Remove')"); await p.click(".dlg footer button:has-text('Use these')"); await p.waitForTimeout(200); }
  // Kept for all projects (the next step opens the example afresh).
  await p.check(".libhead .libwhere label:has-text('All my projects') input");
  await p.click(".libhead button:has-text('Save library')"); await p.waitForSelector(".libcard");
  check("the library is saved", (await p.$$eval(".libcard input.libname", els => els.map(e => e.value))).includes("Client legend"));
  await openEx("Pump transfer");
  const syms0 = (await project()).items.map(i => i.sym).join(",");
  const tied = q => q.lines.flatMap(l => [l.a, l.b]).filter(e => e.at === "port").length;
  const tied0 = tied(await project());
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(200);
  await p.selectOption(".stdsec select", "Client legend"); await p.click(".stdsec button:has-text('Apply')"); await p.waitForTimeout(400);
  { const q = await project(); const n = q.items.filter(i => i.sym.startsWith("x.")).length;
    check("the drawing standard draws our symbols with the library's", n > 0 && q.settings.standard.library === "Client legend", String(n));
    check("objects and lines stay the same", q.items.every(i => !i.sym.startsWith("x.") || i.base) && tied(q) === tied0, `${tied(q)} of ${tied0} line ends on nozzles`); }
  await p.click(".bs .back"); await p.waitForTimeout(400);
  check("the re-skinned drawing still checks clean", (await p.textContent(".status")).includes("0 errors"));
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(200);
  await p.selectOption(".stdsec select", ""); await p.click(".stdsec button:has-text('Apply')"); await p.waitForTimeout(400);
  check("back to our own symbols exactly", (await project()).items.map(i => i.sym).join(",") === syms0);
  await p.click(".bs .back"); await p.waitForTimeout(400);
  // 68. The built-in second set of drawings: lines and checks unchanged, and back again.
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(200);
  await p.selectOption(".stdsec select", "Datum Schema, second set"); await p.click(".stdsec button:has-text('Apply')"); await p.waitForTimeout(400);
  { const q = await project();
    check("the second set draws the valves and pumps", q.items.some(i => i.sym === "x.datum-alt.gate") && q.items.some(i => i.sym === "x.datum-alt.pump_cent") && tied(q) === tied0); }
  await p.click(".bs .back"); await p.waitForTimeout(400);
  check("drawn with the second set it still checks clean", (await p.textContent(".status")).includes("0 errors"));
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(200);
  await p.selectOption(".stdsec select", ""); await p.click(".stdsec button:has-text('Apply')"); await p.waitForTimeout(400);
  check("and back to the first set exactly", (await project()).items.map(i => i.sym).join(",") === syms0);
  await p.click(".bs .back"); await p.waitForTimeout(400);

  // 33. An old drawing behind a sheet: faint, scaled to fit, moved in the Inspector, printed on request.
  await openEx("Compressor package");
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Old Drawing')"); await p.waitForTimeout(500);
  await p.waitForFunction(() => document.querySelectorAll(".dsvg .underlay polyline, .dsvg .underlay line, .dsvg .underlay path").length > 50);
  { const q = await project(); const u = q.sheets[0].underlay;
    check("an old drawing goes behind the sheet, scaled to fit", !!u && u.k < 0.6 && !("draw" in u), JSON.stringify(u && { ...u }));
    check("its text shows", (await p.$$eval(".dsvg .underlay text", els => els.map(e => e.textContent))).includes("P-101A")); }
  await p.keyboard.press("Escape"); await p.waitForTimeout(200);
  await insp(); await p.fill(".ubox .three input >> nth=1", "40"); await p.keyboard.press("Tab"); await p.waitForTimeout(300);
  check("the Inspector moves it, keeping the drawing", (await project()).sheets[0].underlay?.x === 40 && (await p.$$eval(".dsvg .underlay text", els => els.length)) > 0);
  await insp(); await p.click(".ubox label.chk:has-text('Print') input"); await p.waitForTimeout(300);
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('DXF')"); await p.waitForTimeout(400);
  { const ex = await inv("exports"); const dx = ex.filter(e => e.kind === "dxf").pop();
    check("when printed, the sheet's DXF carries it on its own layer", !!dx && dx.text.includes("  8\r\nBACKGROUND\r\n")); }
  await insp(); await p.click(".ubox button:has-text('Remove')"); await p.waitForTimeout(300);
  check("Remove takes it away", !(await project()).sheets[0].underlay && !(await p.$(".dsvg .underlay")));

  // 34. A line to Datum Pipe, a loop to Datum Sim: each as that app's own file.
  await openEx("Pump transfer");
  { const v = (await inv("views"))[0];
    const ln = v.lines.find(l => l.kind === "major" && l.segs.some(sg => sg.length >= 2 && Math.hypot(sg[1][0] - sg[0][0], sg[1][1] - sg[0][1]) > 20));
    const sg = ln.segs.find(sg => sg.length >= 2 && Math.hypot(sg[1][0] - sg[0][0], sg[1][1] - sg[0][1]) > 20);
    const [lx, ly] = await scr((sg[0][0] + sg[1][0]) / 2, (sg[0][1] + sg[1][1]) / 2);
    await p.mouse.click(lx, ly); await p.waitForTimeout(300);
    await p.click(".seltab"); await rb(".ribbon button:has-text('To Datum Pipe')"); await p.waitForTimeout(400);
    const ex = (await inv("exports")).filter(e => e.kind === "pipe").pop(); const m = ex && JSON.parse(ex.text);
    check("a line goes to Datum Pipe as its model file", !!m && m.format === 1 && m.elements.length >= 1 && m.supports.length === 2 && m.pipes[0].od > 0, ex?.text.slice(0, 120)); }
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Loop Diagrams')"); await p.waitForSelector(".dlg .loopsvg svg");
  await p.click(".dlg footer button:has-text('To Datum Sim')"); await p.waitForTimeout(400);
  { const ex = (await inv("exports")).filter(e => e.kind === "sim").pop(); const m = ex && JSON.parse(ex.text);
    check("a loop goes to Datum Sim as its model file", !!m && m.format === 2 && m.root.blocks.some(b => b.kind === "PID" && b.name === "LIC-101"), ex?.text.slice(0, 160)); }
  await p.keyboard.press("Escape"); await p.waitForTimeout(200);

  // 35. A process flow diagram: streams numbered in diamonds, the stream table, balances that close;
  // a wrong flow breaks the mass balance.
  await openEx("Crude preheat (PFD)");
  check("the PFD example checks clean", (await p.textContent(".status")).includes("0 errors"));
  if (process.env.SHOT) {
    await p.click(".tabs button:text-is('View')"); await rb(".ribbon button:has-text('Whole Sheet')"); await p.waitForTimeout(300);
    await p.screenshot({ path: `${process.env.SHOT}/pfd.png`, clip: { x: 236, y: 166, width: 922, height: 452 } });
  }
  { const frame = await p.$$eval(".dsvg .frame text", els => els.map(e => e.textContent));
    check("the stream table is on the sheet", frame.some(t => t.startsWith("Mass flow")) && frame.includes("Flash vapour") && frame.includes("36000"), JSON.stringify(frame.slice(-30)));
    const marks = await p.$$eval(".dsvg .lines text", els => els.map(e => e.textContent));
    check("each stream has its number beside it", ["1", "2", "3", "4", "5", "6", "7", "8"].every(n => marks.includes(n)), JSON.stringify(marks)); }
  await btab('Streams'); await p.waitForTimeout(400);
  check("the stream list lists the streams", (await p.$$eval(".lists tbody tr.f", els => els.length)) === 8);
  { check("streams in number order", (await p.$$eval(".lists tbody tr.f td:first-child input", els => els.map(e => e.value))).join(",") === "1,2,3,4,5,6,7,8");
    const cell = p.locator(".lists tbody tr.f >> nth=4").locator("td:nth-child(6) input");
    await cell.fill("9000"); await cell.press("Enter"); await p.waitForTimeout(400); }
  await btab('Checks'); await p.waitForTimeout(300);
  check("a wrong flow breaks the mass balance at the separator", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("Mass does not balance at V-301")));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(400);
  check("undo puts it right", (await p.textContent(".status")).includes("0 errors"));
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('PFD Sheet')"); await p.waitForTimeout(400);
  { const q = await project(); const sh = q.sheets[q.sheets.length - 1];
    check("a new PFD sheet", sh.pfd && sh.number === "PFD-002" && sh.title === "Process flow diagram", JSON.stringify(sh)); }
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title='This sheet in the DEXPI P&ID exchange format (XML)']"); await p.waitForTimeout(300);
  check("DEXPI says it is for P&ID sheets", ((await p.textContent("#toast").catch(() => "")) || "").includes("P&ID exchange"));

  // 35b. The project's own lists from Excel (0.11.22): an instrument index made elsewhere, read
  // into the plant by tag; a placeholder never written; a row with nothing drawn made an object.
  await openEx("Pump transfer");
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Import')"); await p.waitForTimeout(300);
  await p.click(".bs .tile:has-text(\"The project's lists\")"); await p.waitForSelector(".dlg .imsum");
  { const sum = (await p.textContent(".dlg .imsum")) ?? "";
    check("a client's instrument index is read and matched by tag", /\d+ matched/.test(sum) && /1 with nothing drawn/.test(sum) && (await p.$$(".dlg .imtbl tbody tr")).length >= 1, sum);
    check("its worksheet and columns are shown as read", ((await p.textContent(".dlg .clmap summary")) ?? "").includes("Instrument Index") && (await p.$$(".dlg .clmap select")).length >= 3);
    await p.click(".dlg label:has-text('Make the instruments')"); await p.waitForTimeout(500);
    const before = (await project()).objects.length;
    await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(500);
    const q = await project();
    check("the values are written, and the row with nothing drawn becomes an object", q.objects.some(o => Object.values(o.data ?? {}).some(v => JSON.stringify(v).includes("Demo service"))) && q.objects.length === before + 1 && q.objects.some(o => o.tag === "ZT-9999"), JSON.stringify(q.objects.length - before));
    check("a placeholder is not written", !q.objects.some(o => Object.values(o.data ?? {}).some(v => JSON.stringify(v).includes("HOLD")))); }
  await p.keyboard.press("Control+z"); await p.waitForTimeout(300);
  check("undo takes the whole read back", !(await project()).objects.some(o => o.tag === "ZT-9999"));

  // 35d. The P&ID against its documents (0.12.2): an instrument index compared value by value,
  // each finding with its cell; a row goes to its symbol; the review workbook saved.
  await openEx("Pump transfer");
  { const n0 = JSON.stringify(await project());
    await p.click(".tabs button:text-is('Check')"); await rb(".ribbon button:has-text('Against Documents')"); await p.waitForSelector(".xrtbl", { timeout: 15000 });
    const chip = async k => parseInt((await p.textContent(`.xrchips .xr-${k} b`)) ?? "0");
    const t = (await p.textContent(".xrtbl")) ?? "";
    check("the P&ID is compared with an instrument index, each finding with its cell", (await chip("missing")) >= 2 && (await chip("unknown")) >= 1 && t.includes("Instrument Index!B") && t.includes("ZT-9999"), JSON.stringify([await chip("missing"), await chip("unknown"), t.slice(0, 200)]));
    check("a review changes nothing in the project", JSON.stringify(await project()) === n0);
    const shown = (await p.$$(".xrtbl tbody tr")).length;
    await p.click(".xrchips .xr-unknown"); await p.waitForTimeout(150);
    check("a chip hides its findings", (await p.$$(".xrtbl tbody tr")).length === shown - (await chip("unknown")));
    await p.fill(".xrq", "ZT-9999"); await p.waitForTimeout(150);
    check("typing finds a tag", (await p.$$(".xrtbl tbody tr")).length === 1);
    await p.fill(".xrq", ""); await p.click(".xrchips .xr-unknown"); await p.waitForTimeout(150);
    await p.click(".xrtbl tbody tr.link >> nth=0"); await p.waitForTimeout(300);
    check("a row goes to what it is about on the sheet", (await p.$$(".dsvg .it.sel, .dsvg .ln.sel, .dsvg g.sel")).length >= 1);
    await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(500);
    const x = (await inv("exports")).filter(e => e.kind === "crossref").pop();
    check("the review workbook is written", !!x && parseInt(x.text) > 3000, x?.text);
    await p.click(".dlg footer .btn:not(.pri)"); await p.waitForTimeout(200); }

  // 35c. The package workbook and its new lists (0.11.23).
  await openEx("Compressor package");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Trips')"); await p.waitForTimeout(400);
  check("the trip and interlock summary lists the interlock's causes and effects", (await p.$$eval(".lists tbody tr.f td", els => els.map(e => e.textContent))).includes("UY-202"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(200);
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Excel'):not(:has-text('Import'))"); await p.waitForTimeout(300);
  check("Export › Excel offers the package workbook", ((await p.textContent(".menu").catch(() => "")) ?? "").includes("Package workbook"));
  await p.keyboard.press("Escape"); await p.mouse.click(5, 5); await p.waitForTimeout(200);
  await inv("export", { kind: "package", what: "", sheet: 0 });
  { const x = (await inv("exports")).filter(e => e.kind === "package").pop();
    check("the package workbook is written", !!x && parseInt(x.text) > 5000, x?.text); }

  // 36. Issue a sheet at revision B, change it, compare and cloud the changes.
  await openEx("Pump transfer");
  await insp(); await p.click(".insp h4 button:has-text('Issue')"); await p.waitForSelector(".dlg");
  check("the next revision is offered", (await p.inputValue(".dlg .form input >> nth=0")) === "B");
  await p.click(".dlg footer button:has-text('Issue')"); await p.waitForTimeout(400);
  { const q = await project(); check("the sheet is issued at B", q.sheets[0].rev === "B" && q.sheets[0].snaps.some(x => x.rev === "B") && q.sheets[0].revs.some(r => r.rev === "B")); }
  { const q = await project(); const v = q.items.find(i => tagOf(q, i) === "V-101");
    const [vx, vy] = await scr(v.x, v.y); await p.mouse.click(vx, vy); await p.waitForTimeout(200);
    for (let i = 0; i < 4; i++) await p.keyboard.press("ArrowRight");
    await p.waitForTimeout(300); await p.keyboard.press("Escape"); await p.waitForTimeout(300); }
  await insp(); await p.click(".insp button:has-text('Compare with B')"); await p.waitForSelector(".dlg .cmptbl tr");
  { const rows = await p.$$eval(".dlg .cmptbl tr", els => els.map(e => e.textContent));
    check("the comparison lists the moved vessel and its rerouted lines", rows.some(r => r.includes("V-101") && r.includes("moved")) && rows.some(r => r.includes("rerouted")), JSON.stringify(rows)); }
  await p.click(".dlg footer button:has-text('Cloud them')"); await p.waitForTimeout(400);
  { const t = await p.$$eval(".dsvg .revclouds text", els => els.map(e => e.textContent));
    if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/clouds.png`, clip: { x: 236, y: 166, width: 922, height: 452 } });
    check("the changes are clouded with revision C", t.length >= 1 && t.every(x => x === "C") && (await p.$$(".dsvg .revclouds path, .dsvg .revclouds polyline, .dsvg .revclouds polygon")).length > 10, JSON.stringify(t)); }
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title='DXF']"); await p.waitForTimeout(400);
  { const dx = (await inv("exports")).filter(e => e.kind === "dxf").pop(); check("the clouds go on the REVISION layer", !!dx && dx.text.includes("  8\r\nREVISION\r\n")); }

  // 37. Stream compositions: components in Options, rows in the stream table, check 17.
  await openEx("Crude preheat (PFD)");
  check("the components are listed in Options", await (async () => { await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(300); const v = await p.inputValue(".compsec textarea"); await p.click(".bs .back"); await p.waitForTimeout(300); return v.split("\n").length === 4 && v.includes("Naphtha"); })());
  check("the stream table has a row per component", (await p.$$eval(".dsvg .frame text", els => els.map(e => e.textContent.trim()))).includes("Naphtha"));
  check("the compositions balance", (await p.textContent(".status")).includes("0 errors · 0 warnings"));
  await btab('Streams'); await p.waitForTimeout(400);
  { const ci = (await p.$$eval(".lists thead th", els => els.map(e => e.textContent))).findIndex(t => t.startsWith("Naphtha"));
    const cell = p.locator(".lists tbody tr.f >> nth=4").locator(`td:nth-child(${ci + 1}) input`);
    await cell.fill("0.4"); await cell.press("Enter"); await p.waitForTimeout(400); }
  await btab('Checks'); await p.waitForTimeout(300);
  { const t = await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent));
    check("a wrong fraction breaks the component balance and the sum", t.some(x => x.includes("Naphtha does not balance at V-301")) && t.some(x => x.includes("stream 5 adds up to 0.9"))); }
  await p.keyboard.press("Control+z"); await p.waitForTimeout(400);

  // 38. The I/O summary, and an instrument range that does not cover its line.
  await openEx("Pump transfer");
  await btab('I/O summary'); await p.waitForTimeout(400);
  { const rows = await p.$$eval(".lists tbody tr.f", els => els.map(e => [...e.querySelectorAll("td")].map(td => td.textContent)));
    check("the I/O summary counts inputs and outputs", rows.length >= 1 && rows.some(r => r[0] === "(not assigned)" && +r[1] >= 1 && +r[2] >= 1), JSON.stringify(rows)); }
  await btab('Instruments'); await p.waitForTimeout(400);
  { const ci = (await p.$$eval(".lists thead th", els => els.map(e => e.textContent))).findIndex(t => t.startsWith("Range"));
    const ri = await p.$$eval(".lists tbody tr.f", els => els.findIndex(e => e.querySelector("td input")?.value === "PI-102"));
    const cell = p.locator(`.lists tbody tr.f >> nth=${ri}`).locator(`td:nth-child(${ci + 1}) input`);
    await cell.fill("0–2 bar"); await cell.press("Enter"); await p.waitForTimeout(400); }
  await btab('Checks'); await p.waitForTimeout(300);
  check("check 18 finds a range below the operating pressure", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(x => x.includes("range of PI-102")));

  // 39. The valve and fitting take-off: counted by type, size and class; export to CSV.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Take-off')"); await p.waitForTimeout(400);
  { const rows = await p.$$eval(".lists tbody tr.f", els => els.map(e => [...e.querySelectorAll("td")].map(td => td.textContent)));
    check("the take-off counts the 3\" gate valves", rows.some(r => r[0] === "Gate valve" && r[1] === '3"' && r[2] === "A1A" && r[4] === "4"), JSON.stringify(rows)); }
  await p.click(".cfilter button:has-text('CSV')"); await p.waitForTimeout(400);
  { const csv = (await inv("exports")).filter(e => e.kind === "csv").pop(); check("the take-off exports to CSV", !!csv && csv.what === "takeoff" && csv.text.startsWith("Item,Size,Pipe class,Rating,Quantity"), csv?.text.slice(0, 80)); }

  // 40. A company title block: from the standard, a cell of our own filled in from the Inspector.
  await openEx("Pump transfer");
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(300);
  await p.click(".tbsec label.chk:has-text('company title block') input"); await p.waitForSelector(".tbsec .tbcells tbody tr");
  check("the company block starts from the standard one", (await p.$$(".tbsec .tbcells tbody tr")).length === 12 && !!(await p.$(".tbsec .tbprev .frame")));
  await p.click(".tbsec button:has-text('Add a cell')"); await p.waitForTimeout(400);
  { const last = p.locator(".tbsec .tbcells tbody tr").last();
    await last.locator("td:nth-child(1) input").fill("CONTRACT"); await last.locator("td:nth-child(1) input").press("Tab"); await p.waitForTimeout(300);
    await last.locator("td:nth-child(3) input").fill("Contract"); await last.locator("td:nth-child(3) input").press("Tab"); await p.waitForTimeout(300);
    for (const [k, v] of [[4, "140"], [5, "0"], [6, "40"], [7, "12"]]) { const c = last.locator(`td:nth-child(${k}) input`); await c.fill(v); await c.press("Tab"); await p.waitForTimeout(200); } }
  { const tb = (await project()).settings.title_block; const c = tb.cells[tb.cells.length - 1];
    check("the new cell is kept inside the block", tb.on && c.field === "f:Contract" && c.label === "CONTRACT" && c.x + c.w <= tb.w, JSON.stringify(c)); }
  if (process.env.SHOT) { await p.locator(".tbsec").scrollIntoViewIfNeeded(); await p.locator(".tbsec").screenshot({ path: `${process.env.SHOT}/tb.png` }); }
  await p.click(".bs .back"); await p.waitForTimeout(300); await p.keyboard.press("Escape");
  await insp(); { const inp = p.locator(".insp .iprow:has-text('Contract') input"); await inp.fill("C-2026-17"); await inp.press("Tab"); await p.waitForTimeout(400); }
  check("the field of our own is drawn in the title block", (await p.$$eval(".dsvg .frame text", els => els.map(e => e.textContent))).includes("C-2026-17"));

  // 41. Review comments: pin one, reply, take in a reviewer's copy (their reply resolves it).
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Check')"); await rb(".ribbon button:has-text('Comment')");
  { const [cx, cy] = await scr(200, 150); await p.mouse.click(cx, cy); }
  await p.waitForSelector(".dlg textarea"); await p.fill(".dlg textarea", "Check the receiver nozzle size"); await p.click(".dlg footer button:has-text('Add comment')"); await p.waitForTimeout(400);
  { const q = await project(); check("a comment is pinned to the sheet", q.comments.length === 1 && q.comments[0].text === "Check the receiver nozzle size" && (await p.$$(".dsvg .pins .pin")).length === 1); }
  check("the status bar counts open comments", (await p.textContent(".status")).includes("1 open comments"));
  await p.fill(".cmcard .cmrow input", "Will do"); await p.press(".cmcard .cmrow input", "Enter"); await p.waitForTimeout(400);
  check("a reply is added", (await project()).comments[0].replies.length === 1);
  await p.click(".cmpanel button:has-text('Import a reviewer')"); await p.waitForTimeout(500);
  { const q = await project(); check("a reviewer's copy comes in: a new comment, a reply and the resolution", q.comments.length === 2 && q.comments[0].resolved && q.comments[0].replies.length === 2 && q.comments[0].resolved_by === "Reviewer", JSON.stringify(q.comments.map(c => [c.text, c.resolved, c.replies.length]))); }
  check("the open list shows only the reviewer's new comment", (await p.$$(".cmcard")).length === 1);
  await p.click(".cmcard button:has-text('Resolve')"); await p.waitForTimeout(300);
  check("resolved: nothing open", (await p.$$(".cmcard")).length === 0 && !(await p.textContent(".status")).includes("open comments"));

  // 42. The user guide: every help topic in chapters, searchable, printable.
  await p.click(".tabs button:text-is('Help')"); await rb(".ribbon button:has-text('User Guide')"); await p.waitForSelector(".guide .gtopic");
  if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/guide.png` });
  { const n = await p.$$eval(".guide .gmain .gtopic", els => els.length);
    const helpBtns = await p.$$eval(".gtoc a", els => els.map(e => e.textContent));
    check("the guide has every chapter and many topics", n >= 40 && helpBtns.includes("Glossary") && helpBtns.some(t => t.includes("Process flow diagrams")), `${n} topics; ${helpBtns.join(" / ")}`);
    check("the guide lists every check rule", (await p.$$eval(".guide .grules tr", els => els.length)) === 28);
    await p.fill(".gsearch", "revision cloud"); await p.waitForTimeout(200);
    const found = await p.$$eval(".guide .gmain .gtopic h3", els => els.map(e => e.textContent));
    check("search narrows the guide", found.length >= 1 && found.length < 6 && found.some(t => t.includes("Revisions")), JSON.stringify(found));
    await p.fill(".gsearch", ""); }
  await p.evaluate(() => { window.print = () => { window.__printed = document.querySelectorAll("#printroot .gtopic").length; }; });
  await p.click(".gtoc button:has-text('Print')"); await p.waitForTimeout(600);
  check("the guide prints whole", (await p.evaluate(() => window.__printed)) >= 40);
  await p.click(".bs .back"); await p.waitForTimeout(200);

  // 43. Pipe specs: the example's class in Options, a CSV table read in, a component outside its
  // class found by check 22, the take-off named from the spec.
  await openEx("Pump transfer");
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(300);
  if (process.env.SHOT) { await p.locator(".specsec").scrollIntoViewIfNeeded(); await p.locator(".specsec").screenshot({ path: `${process.env.SHOT}/specs.png` }); }
  check("the example has its pipe spec", (await p.$$eval(".specsec .spectabs button", els => els.map(e => e.textContent))).join() === "A1A" && (await p.$$(".specsec .specitems tbody tr")).length >= 20);
  await p.setInputFiles(".specsec label:has-text('Read from CSV') input", { name: "specs.csv", mimeType: "text/csv", buffer: Buffer.from("Class,Component,From,To,Description,Code\nA1A,Gate valve,6,24,Gate valve RF,VG-6\nB3A,Ball valve,1/2,2,Ball valve SW,VB-1\n") });
  await p.waitForTimeout(500);
  { const sp = (await project()).settings.specs; check("a CSV table is read into the specs", sp.length === 2 && sp[0].items.length === 1 && sp[1].name === "B3A", JSON.stringify(sp.map(s => [s.name, s.items.length]))); }
  await p.click(".bs .back"); await p.waitForTimeout(300);
  await btab('Checks'); await p.waitForTimeout(300);
  { const t = await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent));
    check("check 22 finds valves the class no longer allows", t.some(x => x.includes("HV-104") && x.includes("outside pipe class A1A")) && t.some(x => x.includes("is not in pipe class A1A"))); }
  await p.keyboard.press("Control+z"); await p.waitForTimeout(400);
  await btab('Take-off'); await p.waitForTimeout(400);
  check("the take-off gives each component its commodity code", (await p.$$eval(".lists tbody tr.f", els => els.map(e => e.textContent))).some(t => t.includes("VGA150-01")));
  { const rows = await p.$$eval(".lists tbody tr.f", els => els.map(e => [...e.querySelectorAll("td")].map(td => td.textContent)));
    check("flanges, gaskets and bolts are implied", rows.some(r => r[0] === "Gasket" && r[1] === '3"' && r[4] === "14" && r[8] === "GSW150-01"), JSON.stringify(rows.filter(r => r[0] === "Gasket"))); }

  // 44. Values passed along: a valve takes its line's size; one typed differently goes on To do.
  await openEx("Pump transfer");
  await btab('Valves'); await p.waitForTimeout(400);
  { const ri = await p.$$eval(".lists tbody tr.f", els => els.findIndex(e => e.querySelector("td input")?.value === "HV-104"));
    const cell = p.locator(`.lists tbody tr.f >> nth=${ri}`).locator("td:nth-child(3) input");
    check("the valve has its line's size and pipe class", (await cell.inputValue()) === "3" && (await p.locator(`.lists tbody tr.f >> nth=${ri}`).locator("td:nth-child(4)").textContent()) === "A1A");
    await cell.fill("2"); await cell.press("Enter"); await p.waitForTimeout(400); }
  await btab('To do'); await p.waitForTimeout(400);
  check("an override goes on the To do list", (await p.$$eval(".todo .tw", els => els.map(e => e.textContent))).some(t => t.includes("HV-104's size is 2, its line's is 3")));
  await p.click(".todo button:has-text('Take the line')"); await p.waitForTimeout(400);
  check("taking the line's size clears it", (await p.$$(".todo")).length === 0 && (await project()).objects.find(o => o.tag === "HV-104").data.size === "3");

  // 45. An assembly saved from the drawing and placed again; data labels under the pumps.
  await openEx("Pump transfer");
  { const q = await project(); const pb = q.items.find(i => tagOf(q, i) === "P-101B");
    const [px, py] = await scr(pb.x, pb.y); await p.mouse.click(px, py); await p.waitForTimeout(300); }
  await p.click(".seltab"); await rb(".ribbon button:has-text('Save as Assembly')"); await p.waitForSelector(".dlg input");
  await p.fill(".dlg input", "Spare pump"); await p.click(".dlg footer button:has-text('Save')"); await p.waitForTimeout(400);
  check("the selection is saved as an assembly", (await project()).settings.assemblies.some(a => a.name === "Spare pump" && a.items.length === 1));
  await p.keyboard.press("Escape");
  await side("symbols"); await p.fill(".psearch", "Spare"); await p.click(".asmrow:has-text('Spare pump')"); await p.fill(".psearch", "");
  { const [cx, cy] = await scr(200, 150); await p.mouse.click(cx, cy); await p.waitForTimeout(400); }
  { const q = await project(); check("the assembly is placed with the next free tag", q.items.some(i => tagOf(q, i) === "P-101C")); }
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(300);
  await p.click(".lblsec button:has-text('Add a label rule')"); await p.waitForTimeout(300);
  await p.click(".bs .back"); await p.waitForTimeout(400);
  check("data labels show the pumps' flow under them", (await p.$$eval(".dsvg text", els => els.map(e => e.textContent))).filter(t => t.endsWith("m³/h")).length >= 2);

  // 46. A company rule (check 24) and the tag format.
  await openEx("Pump transfer");
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(300);
  await p.click(".rulesec button:has-text('Add a rule')"); await p.waitForTimeout(300);
  await p.selectOption(".rulestbl tbody tr >> nth=0 >> td:nth-child(4) select", "equals"); await p.waitForTimeout(300);
  await p.fill(".rulestbl tbody tr >> nth=0 >> td:nth-child(5) input", "Titanium"); await p.press(".rulestbl tbody tr >> nth=0 >> td:nth-child(5) input", "Tab"); await p.waitForTimeout(300);
  await p.selectOption(".tagsec select >> nth=1", "project"); await p.waitForTimeout(300);
  check("the tag format shows the new tags", (await p.textContent(".tagsec")).includes("P-001, P-002"));
  await p.click(".bs .back"); await p.waitForTimeout(300);
  await btab('Checks'); await p.waitForTimeout(300);
  { const t = await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent)); const st = (await project()).settings.rules;
    check("check 24 runs the company rule", t.some(x => x.includes("material must be Titanium")), JSON.stringify([st, t.slice(0, 6), await p.textContent(".status")])); }

  // 47. Instrument wiring: an I/O card added, devices on its channels, check 25 on a wrong kind.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Wiring')"); await p.click(".menu button:has-text('I/O allocation')"); await p.waitForTimeout(300);
  await p.click(".cfilter button:has-text('Add an I/O card')"); await p.waitForSelector(".dlg");
  await p.click(".dlg footer button:has-text('Add')"); await p.waitForTimeout(400);
  check("an I/O card is added with its channels", (await p.$$eval(".lists tbody tr.f", els => els.length)) === 16);
  const wire = async (tagName, io) => {
    const q = await project(); const it = q.items.find(i => tagOf(q, i) === tagName);
    const [x, y] = await scr(it.x, it.y); await p.mouse.click(x, y); await p.waitForTimeout(300);
    await insp(); const inp = p.locator(".insp .iprow:has-text('I/O channel') input"); await inp.fill(io); await inp.press("Tab"); await p.waitForTimeout(400);
    await p.keyboard.press("Escape");
  };
  await wire("LT-101", "AI-01/1");
  check("the allocation shows the transmitter on channel 1", (await p.$$eval(".lists tbody tr.f", els => els.map(e => e.textContent))).some(t => t.includes("LT-101") && t.includes("used")));
  await wire("LV-101", "AI-01/2");
  await btab('Checks'); await p.waitForTimeout(300);
  check("check 25 finds a valve on an AI card", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("LV-101 needs an AO channel")));

  // 48. A pump's calculation sheet in Datum Calc, filled from its data.
  await openEx("Pump transfer");
  { const q = await project(); const pa = q.items.find(i => tagOf(q, i) === "P-101A");
    const [x, y] = await scr(pa.x, pa.y); await p.mouse.click(x, y); await p.waitForTimeout(400); }
  await insp(); check("the Inspector offers the pump's calculation sheets", (await p.$$eval(".insp .ibtns button", els => els.map(e => e.textContent))).some(t => t.startsWith("Pump power")));
  await insp(); await p.click(".insp button:has-text('Pump power')"); await p.waitForTimeout(400);
  { const ex = (await inv("exports")).filter(e => e.kind === "calc").pop(); const m = ex && JSON.parse(ex.text);
    check("the sheet is a Datum Calc file with the pump's flow", !!m && m.format === 1 && m.regions.some(r => r.text.startsWith("Q = ") && r.text.endsWith("from P-101A")), ex?.text.slice(0, 120)); }
  await p.keyboard.press("Escape");

  // 49. A control valve sized in the Inspector and its Cv written to its data.
  await openEx("Pump transfer");
  { const q = await project(); const lv = q.items.find(i => tagOf(q, i) === "LV-101");
    await inv("apply", { op: { SetData: { ids: [lv.obj], key: "dp_design", val: 50000 } } });
    const [x, y] = await scr(lv.x, lv.y); await p.mouse.click(x, y); await p.waitForTimeout(500); }
  await insp(); check("the Inspector sizes the control valve", ((await p.textContent(".insp .sizing").catch(() => "")) ?? "").includes("Cv required"));
  await insp(); await p.click(".insp .sizing button:has-text('Write to the datasheet')"); await p.waitForTimeout(400);
  check("the Cv is written to its data", Number((await project()).objects.find(o => o.tag === "LV-101").data.cv_required) > 1);
  await p.keyboard.press("Escape");

  // 50. A pump's datasheet: its nozzles' lines and its differential from them.
  await openEx("Pump transfer");
  { const q = await project(); const pa = q.items.find(i => tagOf(q, i) === "P-101A");
    const [x, y] = await scr(pa.x, pa.y); await p.mouse.click(x, y); await p.waitForTimeout(400); }
  await insp(); await p.click(".insp button:has-text('Datasheet')"); await p.waitForSelector(".dspage .ds");
  { const t = await p.textContent(".dspage"); check("the pump has a datasheet with its nozzles", t.includes("Pump datasheet") && t.includes("Suction") && t.includes("Differential pressure"), t.slice(0, 200)); }
  await p.click(".stabs .dtab .dx"); await p.waitForTimeout(200);

  // 51. A simulator's stream results imported into the PFD's streams, with a preview.
  await openEx("Crude preheat (PFD)");
  await btab('Streams'); await p.waitForTimeout(300);
  await p.click(".cfilter button:has-text('Import results')"); await p.waitForSelector(".dlg .imtbl");
  check("the preview lists the stream values", (await p.$$eval(".dlg .imtbl tbody tr", els => els.length)) >= 4);
  await p.click(".dlg footer button:has-text('Import')"); await p.waitForTimeout(400);
  { const q = await project(); const s1 = q.objects.find(o => o.class === "Stream" && String(o.data.number) === "1");
    check("the stream takes the simulator's temperature", Math.abs(Number(s1.data.temp) - 304.15) < 1e-6, JSON.stringify(s1.data)); }

  // 52. A report designed from the valve list: grouped, filtered, saved and shown as a tab.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('New Report')"); await p.waitForSelector(".dlg .repgrid");
  await p.fill(".dlg .repname", "Valves by type");
  await p.selectOption(".dlg .repsrc", "valves"); await p.waitForTimeout(400);
  { const keys = await p.$$eval(".dlg .repgroup option", els => els.map(e => [e.value, e.textContent]));
    const type = keys.find(k => k[1].startsWith("Type")); await p.selectOption(".dlg .repgroup", type[0]); await p.waitForTimeout(400); }
  check("the preview groups the rows", /in \d+ groups/.test(await p.textContent(".dlg .reprows")), await p.textContent(".dlg .reprows"));
  await p.click(".dlg footer button:has-text('Save the report')"); await p.waitForTimeout(500);
  check("the report is saved in the project", (await project()).settings.reports.some(r => r.name === "Valves by type" && r.source === "valves"));
  check("the report is a tab with group headings", (await p.$$(".btabs button:has-text('Valves by type')")).length === 1 && (await p.$$(".lists tr.ghead")).length > 0);

  // 54. A standard arrangement placed round a pump from the ribbon, and the editor in Options.
  await openEx("Pump transfer");
  { const q = await project(); const pa = q.items.find(i => tagOf(q, i) === "P-101A"); const n0 = q.items.length;
    const [x, y] = await scr(pa.x, pa.y); await p.mouse.click(x, y); await p.waitForTimeout(300);
    await p.click(".seltab"); await rb(".ribbon button[title^='Place the standard']"); await p.waitForTimeout(500);
    const r = await project();
    check("the pump's arrangement is placed", r.items.length > n0 && r.objects.some(o => o.tag === "PI-101A"), `${n0} → ${r.items.length}`); }
  await p.keyboard.press("Escape");
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Options')"); await p.waitForTimeout(300);
  check("Options lists the starter arrangements", (await p.$$eval(".arrsec summary", els => els.map(e => e.textContent))).some(t => t.startsWith("Centrifugal pump")));
  await p.click(".bs .back"); await p.waitForTimeout(200);

  // 55. A P&ID developed from the PFD: a new sheet with the same equipment and its lines.
  await openEx("Crude preheat (PFD)");
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title^='A new P&ID sheet from this process']"); await p.waitForTimeout(800);
  { const q = await project(); const pid = q.sheets.find(s => s.number === "PID-300");
    check("the P&ID is developed from the PFD", !!pid && q.items.filter(i => i.sheet === pid.id).length > 20 && q.objects.filter(o => o.class === "PipingNetworkSystem" && o.data["~stream"] !== undefined).length >= 8, JSON.stringify(q.sheets.map(s => s.number)));
    check("the new sheet opens", (await p.textContent(".stabs")).includes("PID-300")); }

  // 57. PFD and P&ID in step: a stream changed, taken onto its line from To do.
  await openEx("Crude preheat (PFD)");
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title^='A new P&ID sheet from this process']"); await p.waitForTimeout(800);
  { const q = await project(); const st = q.objects.find(o => o.class === "Stream" && String(o.data.number) === "2");
    await btab('Streams'); await p.waitForTimeout(400);
    { const heads = await p.$$eval(".lists thead th", els => els.map(e => e.textContent));
      const col = heads.findIndex(h => h.startsWith("Pressure")) + 1;
      const row = p.locator(".lists tbody tr.f").nth(1);
      const inp = row.locator(`td:nth-child(${col}) input`); await inp.fill("13"); await inp.press("Tab"); await p.waitForTimeout(400); }
    void st;
    await btab('To do'); await p.waitForTimeout(400);
    check("To do says the stream changed", (await p.$$eval(".todo .tw", els => els.map(e => e.textContent))).some(t => t.includes("Stream 2's operating pressure is now 13 bar")));
    await p.click(".todo:has-text('Stream 2') button:has-text(\"Take the stream's value\")"); await p.waitForTimeout(400);
    const r = await project(); const line = r.objects.find(o => o.class === "PipingNetworkSystem" && String(o.data.stream) === "2");
    check("the line takes the stream's pressure", Math.abs(Number(line.data.oper_p) - 1300000) < 1e-3, JSON.stringify(line.data)); }

  // 58. Process cases: the maximum case keeps its own flow; the drawing follows the active case.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Check')"); await rb(".ribbon button:has-text('Case: Normal')"); await p.click(".menu button:has-text('Maximum')"); await p.waitForTimeout(400);
  { const q = await project(); check("the maximum case is active", q.settings.case === "Maximum");
    const l = q.objects.find(o => o.class === "PipingNetworkSystem" && o.data.seq === "1003");
    await inv("apply", { op: { SetData: { ids: [l.id], key: "flow", val: 0.0125 } } });
    await inv("apply", { op: { SetCase: { case: "Normal" } } });
    const r = await project(); const n = r.objects.find(o => o.id === l.id);
    check("each case keeps its own flow", Math.abs(Number(n.data.flow) - 30 / 3600) < 1e-9 && Math.abs(Number(n.data["~case:Maximum:flow"]) - 0.0125) < 1e-12, JSON.stringify(n.data)); }

  // 58b. Hydraulics not calculated are said, with the reason (0.11.27).
  await openEx("Pump transfer");
  { const q = await project(); const l = q.objects.find(o => o.class === "PipingNetworkSystem" && o.data.seq === "1003");
    await inv("apply", { op: { SetData: { ids: [l.id], key: "viscosity", val: null } } });
    const d = await inv("derived", { sheet: q.sheets[0].id });
    check("the engine says why a line with a flow has no hydraulics", (d.hyd_why ?? []).some(w => w === "it needs a viscosity"), JSON.stringify(d.hyd_why));
    // Undo and redo bring the change made here into the window.
    await p.click(".canvas", { position: { x: 30, y: 30 } }); await p.keyboard.press("Control+z"); await p.waitForTimeout(300); await p.keyboard.press("Control+y"); await p.waitForTimeout(400);
    await p.click(".rail button:has-text('Lists')").catch(() => {}); await btab('Checks'); await p.waitForTimeout(400);
    const rows = await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent));
    check("and the Checks panel lists it as a note", rows.some(t => t.includes("hydraulics not calculated: it needs a viscosity")), JSON.stringify(rows).slice(0, 300)); }

  // 59. The tag register: a tag added before it is drawn, then drawn as the same object.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Tag Register')"); await p.waitForTimeout(300);
  await p.click(".cfilter button:has-text('Add tags')"); await p.waitForSelector(".dlg .regtext");
  await p.fill(".dlg .regtext", "P-201\t\tTransfer pump\nFT-201\t\tFeed flow"); await p.click(".dlg button:has-text('Preview')"); await p.waitForTimeout(300);
  check("the preview lists the new tags", (await p.$$(".dlg .regtbl tbody tr.new")).length === 2);
  await p.click(".dlg footer button:has-text('Add 2 tags')"); await p.waitForTimeout(500);
  { const q = await project(); const o = q.objects.find(x => x.tag === "P-201");
    check("the tag is registered, not drawn", !!o && o.data.service === "Transfer pump" && !q.items.some(i => i.obj === o.id));
    await p.fill(".lsearch", "P-201"); await p.waitForTimeout(300);
    const shown = await p.$$eval(".lists tbody tr.f", els => els.map(e => e.textContent));
    check("the register lists it as not drawn", shown.length === 1 && shown[0].includes("Not drawn"), JSON.stringify(shown));
    await p.locator(".lists tbody tr.f td:nth-child(4)").first().click(); await p.waitForTimeout(200);
    await p.click(".drawer .bcollapse:not(.bdoc)"); await p.waitForTimeout(200);
    { const [x, y] = await scr(200, 150); await p.mouse.click(x, y); await p.waitForTimeout(400); }
    const r = await project(); check("the registered tag is drawn as the same object", r.items.some(i => i.obj === o.id), await p.textContent(".status")); }
  await p.keyboard.press("Escape");

  // 60. Insulation and tracing: tracing typed in the line list without insulation gets check 26.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Line List')"); await p.waitForTimeout(300);
  { const heads = await p.$$eval(".lists thead th", els => els.map(e => e.textContent));
    check("the line list has insulation and tracing columns", heads.some(t => t.startsWith("Insulation")) && heads.some(t => t.startsWith("Tracing")));
    const col = heads.findIndex(t => t.startsWith("Tracing")) + 1;
    const inp = p.locator(`.lists tbody tr.f >> nth=0 >> td:nth-child(${col}) input`); await inp.fill("Steam"); await inp.press("Tab"); await p.waitForTimeout(400); }
  await btab('Checks'); await p.waitForTimeout(300);
  check("check 26 finds a traced line not insulated", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("traced (Steam) but not insulated")));

  // 61. A fix chosen from the Checks panel puts a problem right; problems marked on the sheet.
  await openEx("Find the faults");
  await btab('Checks'); await p.waitForTimeout(300);
  if (!(await p.$(".ctbl"))) { await btab('Checks'); await p.waitForTimeout(300); }
  { const row = p.locator(".ctbl tbody tr", { hasText: "has no check valve on its discharge" }).first();
    await row.locator("button.fixb").click(); await p.waitForTimeout(300);
    await p.click(".menu button:has-text('Put a check valve in the discharge')"); await p.waitForTimeout(500);
    check("a fix puts the problem right", !(await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("has no check valve on its discharge"))); }
  await p.click(".tabs button:text-is('View')"); await rb(".ribbon label:has-text('Problems on the sheet') input"); await p.waitForTimeout(300);
  check("problems are marked on the sheet", (await p.$$(".dsvg .issuemarks .imark")).length > 0);
  await rb(".ribbon label:has-text('Problems on the sheet') input"); await p.waitForTimeout(100);

  // 62. A list edited in Excel and read back: the change previewed, then made.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Equipment')"); await p.waitForTimeout(300);
  await p.click(".cfilter button:has-text('Excel')"); await p.waitForTimeout(300);
  { const plan = await inv("import_list", { kind: "equipment", set: "Edited in Excel" });
    check("an exported list reads back with its change", plan.changes.length === 1 && plan.changes[0].new === "Edited in Excel", JSON.stringify(plan).slice(0, 200)); }
  await p.click(".cfilter button:has-text('Read back')"); await p.waitForTimeout(400);
  check("reading back without an edit shows a preview", (await p.$$(".dlg")).length > 0);
  await p.keyboard.press("Escape");

  // 63. A flow control loop placed on a selected line in one step.
  await openEx("Pump transfer");
  { const q = await project(); const l = q.lines.find(x => q.objects.find(o => o.id === x.obj)?.data.seq === "1007");
    const n0 = q.items.length;
    await inv("apply", { op: { PlaceLoop: { target: l.id, var: "F", control: true } } });
    const r = await project(); const tags = r.items.slice(n0).map(i => tagOf(r, i));
    await p.click(".tabs button:text-is('Instruments')"); await p.waitForTimeout(200);
    check("the ribbon offers loops in one step", (await p.$$eval(".ribbon button", els => els.map(e => e.title))).some(t => t.startsWith("Select a process line: flow")), (await p.$$eval(".ribbon button", els => els.map(e => e.title + "=" + e.textContent))).filter(t => /oop/.test(t)).join(" | "));
    check("a flow loop is placed whole", ["FE-", "FT-", "FIC-", "FV-"].every(t => tags.some(x => x.startsWith(t))), tags.join(", ")); }

  // 64. The safety analysis: V-101 has its level alarms and relief, but no pressure switch.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Safety')"); await p.waitForTimeout(400);
  { const rows = await p.$$eval(".lists tbody tr.f", els => els.map(e => e.textContent));
    check("the safety analysis lists what V-101 has and lacks", rows.some(t => t.startsWith("V-101") && t.includes("PSV") && t.includes("PSV-101") && t.includes("Provided")) && rows.some(t => t.startsWith("V-101") && t.includes("PSH") && t.includes("Missing")), rows.slice(0, 6).join(" | ")); }
  await btab('Checks'); await p.waitForTimeout(300);
  if (!(await p.$(".ctbl"))) { await btab('Checks'); await p.waitForTimeout(300); }
  check("check 27 notes the missing protections", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("V-101 has no PSH (high pressure)")));

  // 65. The electrical load list with its total, and the data completeness.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Lists')"); await rb(".ribbon button:has-text('Loads')"); await p.waitForTimeout(400);
  { const rows = await p.$$eval(".lists tbody tr", els => els.map(e => e.textContent));
    check("the load list has the pumps and a total", rows.length === 3 && rows.some(t => t.startsWith("Total (2 consumers)")), rows.join(" | ").slice(0, 300)); }
  await rb(".ribbon button:has-text('Completeness')"); await p.waitForTimeout(400);
  check("data completeness lists the classes", (await p.$$eval(".lists tbody tr.f", els => els.length)) >= 4);

  // 66. A nozzle added to a vessel from the Inspector, then given a size.
  await openEx("Pump transfer");
  { const q = await project(); const v = q.items.find(i => tagOf(q, i) === "V-101");
    const [x, y] = await scr(v.x, v.y); await p.mouse.click(x, y); await p.waitForTimeout(300);
    await insp(); const before = (await p.$$(".insp .noztbl tbody tr")).length;
    await insp(); await p.click(".insp button:has-text('Add a nozzle')"); await p.waitForTimeout(200);
    const [nx, ny] = await scr(v.x - 25, v.y + 4); await p.mouse.click(nx, ny); await p.waitForTimeout(500);
    const [x2, y2] = await scr(v.x, v.y); await p.mouse.click(x2, y2); await p.waitForTimeout(400);
    await insp(); const after = (await p.$$(".insp .noztbl tbody tr")).length;
    await insp(); check("a nozzle is added to the vessel", after === before + 1 && (await p.textContent(".insp .noztbl")).includes("N1"), `${before} → ${after}`);
    await insp(); const inp = p.locator(".insp .noztbl tbody tr", { hasText: "N1" }).locator("td:nth-child(2) input"); await inp.fill("2"); await inp.press("Tab"); await p.waitForTimeout(300);
    const r = await project(); check("the nozzle's size is kept", r.objects.find(o => o.tag === "V-101").data["nz.N1.size"] === "2"); }
  await p.keyboard.press("Escape");

  // 67. A gate valve swapped for a ball valve keeping its tag; a spare added to a pump.
  await openEx("Pump transfer");
  { const q = await project(); const hv = q.items.find(i => tagOf(q, i) === "HV-104");
    const [x, y] = await scr(hv.x, hv.y); await p.mouse.click(x, y); await p.waitForTimeout(300);
    await insp(); await p.selectOption(".insp select.swapsym", "ball"); await p.waitForTimeout(400);
    const r = await project(); const it = r.items.find(i => i.id === hv.id);
    check("the valve is swapped and keeps its tag", it.sym === "ball" && tagOf(r, it) === "HV-104"); }
  await p.keyboard.press("Escape");
  { const q = await project(); const pa = q.items.find(i => tagOf(q, i) === "P-101A");
    const [x, y] = await scr(pa.x, pa.y); await p.mouse.click(x, y); await p.waitForTimeout(300);
    await insp(); await p.click(".insp button:has-text('Add a spare')"); await p.waitForTimeout(400);
    check("a spare takes the next free suffix", (await project()).objects.some(o => o.tag === "P-101C")); }
  await p.keyboard.press("Escape");

  // 56. A PFD made from the pump transfer's P&ID.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title^='A process flow diagram made from the P&IDs']"); await p.waitForTimeout(800);
  { const q = await project(); const s = q.sheets.find(x => x.pfd);
    check("a PFD is made from the P&IDs", !!s && q.lines.filter(l => l.sheet === s.id).length >= 4 && q.items.some(i => i.sheet === s.id && tagOf(q, i) === "V-101"), JSON.stringify(q.sheets.map(x => [x.number, x.pfd]))); }

  // 69. The sheet manager: a status set, a sheet deleted and restored, the ticked sheets printed.
  await p.keyboard.press("Escape");
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button[title^='Every sheet: its status']"); await p.waitForSelector(".shtbl");
  check("the sheet manager lists every sheet", (await p.$$(".shtbl tbody tr")).length === (await project()).sheets.length);
  await p.selectOption(".shtbl tbody tr:first-child select.shstatus", "For review"); await p.waitForTimeout(300);
  check("a sheet's status is kept", (await project()).sheets[0].status === "For review");
  await p.click(".dlg button.x");
  { const n0 = (await project()).items.length; const s0 = (await project()).sheets.length;
    await rb(".ribbon button:has-text('Delete Sheet')"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(300);
    await rb(".ribbon button[title^='Every sheet: its status']"); await p.waitForSelector(".shbin");
    await p.click(".shbin button:has-text('Restore')"); await p.waitForTimeout(400);
    const q = await project();
    check("a deleted sheet comes back from the bin", q.sheets.length === s0 && q.items.length === n0 && !(await p.$(".shbin")), `${q.sheets.length}/${s0} ${q.items.length}/${n0}`); }
  await p.click(".shtbl tbody tr:first-child input[type=checkbox]"); await p.click(".dlg footer button:has-text('Print the ticked')"); await p.waitForTimeout(500);
  check("the ticked sheets go to print", ((await p.textContent(".bs")) ?? "").includes("ticked in the sheet manager"));
  await p.click(".bs .back"); await p.waitForTimeout(300);

  // 70. An isolation planned for a pump: its suction and discharge valves are the boundary.
  await openEx("Pump transfer");
  { const q = await project(); const pa = q.items.find(i => tagOf(q, i) === "P-101A");
    const [x, y] = await scr(pa.x, pa.y); await p.mouse.click(x, y); await p.waitForTimeout(300);
    await p.click(".tabs button:text-is('Check')"); await rb(".ribbon button:has-text('Plan Isolation')"); await p.waitForSelector(".isotbl tbody tr");
    const t = await p.textContent(".isotbl");
    check("the isolation plan closes the pump's valves", t.includes("HV-101") && t.includes("HV-104") && t.includes("Close"), t);
    check("and says what to decide", ((await p.textContent(".isoprob")) ?? "").includes("vent or drain"));
    await p.click(".dlg footer button:has-text('Show on the sheet')"); await p.waitForTimeout(300);
    check("Show on the sheet selects the isolation", (await p.evaluate(() => document.querySelectorAll(".it.sel").length)) >= 3); }
  await p.keyboard.press("Escape");

  // 71. The worked-up example saved as a web page: search finds a tag, a click shows its data,
  // a list row leads to the drawing; no script errors.
  await openEx("Pump transfer, worked up");
  check("the worked-up example opens clean", (await p.textContent(".status")).includes("0 errors"));
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Web Page')"); await p.waitForTimeout(600);
  { const web = (await inv("exports")).filter(e => e.kind === "html").pop();
    check("the plant is saved as one web page", !!web && web.text.startsWith("<!doctype html>"));
    const w = await b.newPage(); const errs = []; w.on("pageerror", e => errs.push(String(e)));
    await w.setContent(web.text); await w.waitForTimeout(300);
    check("the web page shows the sheet", (await w.$$("#view .o")).length > 20);
    await w.fill("#q", "P-101A"); await w.press("#q", "Enter"); await w.waitForTimeout(200);
    const info = await w.textContent("#info");
    check("searching a tag shows its data", info.includes("P-101A") && info.includes("Duty") && info.includes("kW"), info);
    await w.click("nav button:has-text('Valve list')"); await w.click("#list tbody tr:first-child"); await w.waitForTimeout(200);
    check("a list row leads to the drawing", (await w.$$("#view .o.hi")).length >= 1 && await w.isVisible("#view"));
    check("the web page runs without errors", errs.length === 0, errs.join("; "));
    await w.close(); }

  // 72. A HAZOP node from the selection, its deviations suggested from the drawing, a
  // recommendation written, the worksheet and the actions as lists.
  await openEx("Pump transfer, worked up");
  { const q = await project();
    for (const [k, t] of ["P-101A", "HV-101", "S-101A", "HV-103", "HV-104"].entries()) {
      const it = q.items.find(i => tagOf(q, i) === t); const [x, y] = await scr(it.x, it.y);
      if (k) { await p.keyboard.down("Shift"); await p.mouse.click(x, y); await p.keyboard.up("Shift"); } else await p.mouse.click(x, y);
      await p.waitForTimeout(150);
    }
    await p.click(".tabs button:text-is('Check')"); await rb(".ribbon button:has-text('New Node')"); await p.waitForSelector(".hznodes");
    await p.fill(".hzsheet input >> nth=0", "Duty pump"); await p.keyboard.press("Tab"); await p.waitForTimeout(300);
    check("the node is in the study", (await p.textContent(".hznodes")).includes("Duty pump") && (await project()).settings.hazop.nodes[0].ids.length === 5, JSON.stringify((await project()).settings.hazop.nodes[0]?.ids));
    await p.click(".hzsheet button:has-text('Suggest from the drawing')"); await p.waitForSelector(".hztbl tbody tr");
    const t = await p.$$eval(".hztbl textarea", els => els.map(e => e.value).join(" | "));
    check("deviations are suggested from the drawing", t.includes("P-101A stops or trips") && t.includes("check valve HV-103"), t.slice(0, 300));
    await p.fill(".hztbl tbody tr:first-child td:nth-child(8) textarea", "Add a low-flow alarm on the discharge"); await p.keyboard.press("Tab"); await p.waitForTimeout(400);
    const st = (await project()).settings.hazop;
    check("a recommendation is written and open", st.nodes[0].rows[0].rec.startsWith("Add a low-flow") && st.nodes[0].rows[0].status === "Open" && !st.nodes[0].rows[0].suggested);
    await p.click(".dlg footer button:has-text('Recommendations')"); await p.waitForTimeout(400);
    check("the recommendations list has it", (await p.$$(".lv tbody tr, .ltbl tbody tr, table tbody tr")).length >= 1 && (await p.textContent("body")).includes("Add a low-flow alarm"));
    check("the node is drawn on the sheet", await p.$$eval(".hzclouds text", els => els.some(e => e.textContent.startsWith("N1 Duty pump")))); }

  // 73. Pressure test packs made from the worked-up example: the discharge pack's limits and
  // what is removed inside, its status kept, the pack printed on its own.
  await openEx("Pump transfer, worked up");
  await p.click(".tabs button:text-is('Check')"); await rb(".ribbon button:has-text('Test Packs')"); await p.waitForSelector(".hzhead");
  await p.click(".dlg button:has-text('Make test packs')"); await p.waitForSelector(".tpsheet");
  { const ids = await p.$$eval(".hznodes > button", els => els.map(e => e.textContent));
    check("test packs are made", ids.length >= 3 && ids[0].startsWith("TP-001"), ids.join(" | "));
    const i = ids.findIndex(t => t.includes("TP-002")); await p.click(`.hznodes > button >> nth=${i}`); await p.waitForTimeout(300);
    const lim = await p.textContent(".tplimits"), ins = await p.textContent(".tpinside");
    check("a pack's limits and what to remove", lim.includes("V-101") && ins.includes("LV-101") && ins.includes("PI-102"), lim + " / " + ins);
    await p.selectOption(".tpstatus", "Ready"); await p.waitForTimeout(400);
    check("a pack's status is kept", (await project()).settings.testpacks.packs.find(k => k.id === "TP-002").status === "Ready");
    await p.click(".dlg button:has-text('Print this pack')"); await p.waitForTimeout(800);
    check("a pack prints on its own", ((await p.textContent(".bs")) ?? "").includes("Printing Test pack TP-002"));
    await p.click(".bs .back"); await p.waitForTimeout(300);
    check("the packs are marked on the sheet", await p.$$eval(".hzclouds text", els => els.some(e => e.textContent.startsWith("TP-0")))); }

  // 74. The handover package: what it holds and what to fix, then saved as one zip file.
  await openEx("Pump transfer, worked up");
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Handover')"); await p.waitForSelector(".hosum");
  { const sum = await p.textContent(".hosum"), files = await p.textContent(".hofiles");
    check("the handover package says what it holds", /\d+ tags/.test(sum) && files.includes("tag.csv") && files.includes("dexpi/PID-110.xml") && files.includes("README.txt"), sum + " / " + files.slice(0, 200));
    check("and what is worth fixing first, or that nothing is", !!(await p.$(".hogaps li")) || ((await p.textContent(".dlg .bd")) ?? "").includes("Nothing left to fix"));
    await p.click(".dlg footer button:has-text('Save the package')"); await p.waitForTimeout(800);
    const z = (await inv("exports")).filter(e => e.kind === "handover").pop();
    check("the package is saved as a zip", !!z && /^\d+ bytes$/.test(z.text) && parseInt(z.text) > 5000, z?.text); }

  // 75. Find anything, and a problem accepted with a reason.
  await openEx("Pump transfer, worked up");
  await p.keyboard.press("Control+f"); await p.waitForSelector(".findq");
  await p.fill(".findq", "control valves without a bypass"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(600);
  { const t = (await p.textContent(".bottom .ltitle")) + " " + (await p.textContent(".bottom .egrid"));
    check("find lists what it understood and found", t.includes("Find: Control valves, without a bypass") && t.includes("LV-101"), t.slice(0, 200)); }
  await p.click(".tabs button:text-is('Check')"); await rb(".ribbon button:has-text('Checks Panel')"); await p.waitForSelector(".ctbl");
  { const n0 = (await project()).settings.accepted.length;
    await p.click(".ctbl tbody tr:first-child .fixb"); await p.click(".menu button:has-text('Accept it, with a reason'), .ctx button:has-text('Accept it, with a reason'), button:has-text('Accept it, with a reason')"); await p.waitForSelector(".acceptwhy");
    await p.fill(".acceptwhy", "Tank vents to atmosphere"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(500);
    const q = await project();
    check("a problem is accepted with its reason", q.settings.accepted.length === n0 + 1 && q.settings.accepted[n0].reason === "Tank vents to atmosphere"); }

  // 76. A virtual instrument: in the instrument index, not on the sheet; the control-system lists.
  await openEx("Pump transfer, worked up");
  await p.click(".tabs button:text-is('Instruments')"); await rb(".ribbon button:has-text('Virtual Instrument')"); await p.waitForSelector(".vtag");
  await p.fill(".vtag", "LY-101"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(600);
  { const q = await project(); const v = q.items.find(i => tagOf(q, i) === "LY-101");
    check("a virtual instrument is added, not drawn", !!v && v.virt === true && (await p.$$eval(".it", els => els.length)) === q.items.filter(i => !i.virt && q.sheets.find(s => s.id === i.sheet)).length, JSON.stringify(v));
    await insp(); check("the Inspector says it is virtual", ((await p.textContent(".insp")) ?? "").includes("Virtual: in its loop")); }
  await rb(".ribbon button:has-text('I/O List')"); await p.waitForTimeout(500);
  check("the I/O list shows the loop's I/O", ((await p.textContent(".bottom .egrid")) ?? "").includes("LV-101"));
  await rb(".ribbon button:has-text('Export for the DCS')"); await p.waitForTimeout(600);
  { const x = (await inv("exports")).filter(e => e.kind === "controlsys").pop();
    check("the control-system workbook is written", !!x && parseInt(x.text) > 3000, x?.text); }

  // 77. An old DXF P&ID converted into a live sheet: the review, then the new sheet.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Convert Old P&ID')"); await p.waitForSelector(".cvtbl");
  check("the review lists the blocks and what each becomes", (await p.$$(".cvtbl tbody tr")).length >= 8 && ((await p.textContent(".cvtbl")) ?? "").includes("SYM_GATE"));
  { const n0 = (await project()).sheets.length, i0 = (await project()).items.length;
    // 0.12.1: what it finds is reviewed first; nothing goes in until it is added.
    await p.click(".dlg footer .btn.pri"); await p.waitForSelector(".cvrevt", { timeout: 15000 });
    check("a conversion arrives as proposals and changes nothing yet", (await project()).items.length === i0 && ((await p.textContent(".cvrev")) ?? "").includes("symbols and"));
    await p.check(".cvrev label:has-text('Show every symbol') input");
    const rows = await p.$$(".cvrevt tbody tr");
    check("every symbol found is listed for review", rows.length >= 15, `${rows.length}`);
    const tagIn = await p.$$eval(".cvrevt tbody tr", trs => trs.map(t => t.querySelector("input.cvtag").value));
    const tagged = t => /^[A-Z]+-[0-9]+/.test(t);
    const gone = tagIn.findIndex(tagged), re = tagIn.findIndex((t, k) => k !== gone && tagged(t));
    await rows[gone].$eval("input[type=checkbox]", e => e.click());
    await rows[re].$eval("input.cvtag", e => { e.value = "ZZ-901"; e.dispatchEvent(new Event("input", { bubbles: true })); });
    await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(1500);
    const q = await project(); const s = q.sheets[q.sheets.length - 1];
    const tags = q.items.filter(i => i.sheet === s.id).map(i => tagOf(q, i));
    check("what was left out stays drawing, what was retagged goes in retagged", !tags.includes(tagIn[gone]) && tags.includes("ZZ-901") && !tags.includes(tagIn[re]), JSON.stringify([tagIn[gone], tagIn[re], tags]));
    check("the old drawing is a new live sheet", q.sheets.length === n0 + 1 && q.items.filter(i => i.sheet === s.id).length >= 15 && q.lines.filter(l => l.sheet === s.id).length >= 10 && !!s.underlay, `${q.items.filter(i => i.sheet === s.id).length} symbols`);
    // 0.11.21: the DXF as it looks, on its own frame, as drawing objects on its own layers.
    await p.waitForSelector(".dsvg .dw [data-sid]", { timeout: 5000 }).catch(() => {});
    check("a DXF comes in as it looks: its drawing on its own layers and frame", !!s.drawing_rev && s.own_frame && (await p.$$(".dsvg .dw [data-sid]")).length > 50, JSON.stringify({ rev: !!s.drawing_rev, own: s.own_frame, n: (await p.$$(".dsvg .dw [data-sid]")).length })); }

  // 77a. Where a converted symbol came from (0.12.0): the Inspector says, Show where outlines it.
  { const q = await project(); const s = q.sheets[q.sheets.length - 1];
    const it = q.items.find(i => i.sheet === s.id && q.evidence && q.evidence[String(i.id)] && ["vvessel", "hdrum", "tank_cone", "tank_flat"].includes(i.sym));
    check("every converted symbol remembers where it was found", !!it && q.items.filter(i => i.sheet === s.id).every(i => q.evidence[String(i.id)]) && (q.sources ?? []).length === 1, JSON.stringify(q.sources));
    if (it) { await clickAt(it.x, it.y); await insp(); await p.waitForTimeout(200);
      const t = (await p.textContent(".sidep .insp").catch(() => "")) ?? "";
      check("the Inspector says what it was converted from", t.includes("Converted from") && t.includes("PID-100.dxf") && t.includes("the block"), t.slice(0, 200));
      await p.click(".sidep .insp button:has-text('Show where')").catch(() => {}); await p.waitForTimeout(300);
      check("Show where outlines the spot on the drawing", !!(await p.$(".canvhold rect.flash"))); } }

  // 77b. A set of drawings converted together (0.11.24): one review for all, a sheet each.
  await openEx("Pump transfer");
  await inv("test_pick", { kind: "many" });
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Convert Old P&ID')"); await p.waitForSelector(".cvtbl");
  check("a set lists its drawings and reviews their blocks together", (await p.$$(".cvfiles li")).length === 2 && ((await p.textContent(".cvtbl")) ?? "").includes("SYM_PUMP_CENT") && ((await p.textContent(".cvtbl")) ?? "").includes("SYM_COMP_CENT") && ((await p.textContent(".dlg footer .btn.pri")) ?? "").includes("2 drawings"));
  { const n0 = (await project()).sheets.length;
    await p.click(".dlg footer .btn.pri"); await p.waitForSelector(".cvrevt", { timeout: 15000 });
    await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(2500);
    const q = await project();
    check("each drawing of the set is a sheet of its own", q.sheets.length === n0 + 2 && q.sheets.slice(-2).every(s => q.items.filter(i => i.sheet === s.id).length >= 10), `${q.sheets.length - n0} sheets`); }

  // 78. A PDF behind a sheet, its tags placed; a scan behind a sheet.
  await openEx("Pump transfer");
  await inv("test_pick", { kind: "pdf" });
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Old Drawing')"); await p.waitForTimeout(600);
  // The page itself as a picture (0.11.10), its words kept for Tags to Place.
  await p.waitForSelector(".dsvg .underlay image");
  await rb(".ribbon button:has-text('Tags to Place')"); await p.waitForSelector(".dlg table");
  check("Tags to Place lists the PDF's tags the project lacks", ((await p.textContent(".dlg table")) ?? "").includes("FIC-101"));
  { const n0 = (await project()).items.length;
    await p.click(".dlg table tr:has-text('FIC-101') button:has-text('Place')"); await p.waitForTimeout(500);
    const q = await project();
    check("Place puts the tag on the sheet as its symbol", q.items.length === n0 + 1 && q.objects.some(o => o.tag === "FIC-101"));
    check("and the list no longer has it", !((await p.textContent(".dlg")) ?? "").includes("FIC-101")); }
  await p.click(".dlg footer .btn:not(.pri)"); await p.waitForTimeout(300);
  await inv("test_pick", { kind: "png" });
  await rb(".ribbon button:has-text('Old Drawing')"); await p.waitForTimeout(600);
  await p.waitForSelector(".dsvg .underlay image");
  check("a scan goes behind the sheet as a picture", ((await p.getAttribute(".dsvg .underlay image", "href")) ?? "").startsWith("data:image/png;base64,"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(200);
  // 78a. The scan's words read (0.13.0): kept with it, Tags to Place lists its tags; one undo.
  await rb(".ribbon button:has-text(\"Read the Scan's Text\")"); await p.waitForSelector(".dlg table", { timeout: 15000 });
  { const t = (await p.textContent(".dlg table")) ?? "";
    check("a scan's words are read, and Tags to Place lists its tags", ["PT-101", "V-201"].every(x => t.includes(x)), t.slice(0, 200));
    check("a tag the project has already (FIC-101, placed above) is not listed again", !t.includes("FIC-101"));
    check("the picture stays behind the sheet", ((await p.getAttribute(".dsvg .underlay image", "href")) ?? "").startsWith("data:image/png;base64,")); }
  await p.click(".dlg footer .btn:not(.pri)"); await p.waitForTimeout(200);
  await p.keyboard.press("Control+z"); await p.waitForTimeout(400);
  await rb(".ribbon button:has-text('Tags to Place')"); await p.waitForTimeout(500);
  check("undo takes the words back", !((await p.textContent(".dlg").catch(() => "")) ?? "").includes("PT-101"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(200);
  // 78b. The scan read as proposals (0.13.1): bubbles, tags and lines reviewed, then added as one step.
  { const q0 = await project();
    await rb(".ribbon button:has-text('Read the Scan'):not(:has-text('Text'))"); await p.waitForSelector(".scantbl", { timeout: 15000 });
    const rows = await p.$$eval(".scantbl tbody tr", trs => trs.map(t => [t.getAttribute("data-what"), t.querySelector("input.scantag").value]));
    check("a scan is read as proposals: its bubbles and tags, and its lines", rows.some(r => r[0] === "symbol" && r[1] === "PT-101") && rows.some(r => r[0] === "symbol" && r[1] === "V-201") && rows.filter(r => r[0] === "line").length === 2 && rows.some(r => r[0] === "line" && r[1] === '4"-P-1001-A1A'), JSON.stringify(rows));
    check("a tag the project has already is not proposed", !rows.some(r => r[1] === "FIC-101") && ((await p.textContent(".dlg")) ?? "").includes("in the project already"));
    check("nothing is added before the review", (await project()).items.length === q0.items.length);
    await p.$eval(".scantbl tr[data-key^='s|V-201'] input[type=checkbox]", e => e.click());
    await p.$eval(".scantbl tr[data-key^='s|PT-101'] input.scantag", e => { e.value = "PT-111"; e.dispatchEvent(new Event("input", { bubbles: true })); });
    await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(600);
    const q = await project();
    const tags = q.items.map(i => tagOf(q, i));
    check("what the review kept is added, as reviewed", tags.includes("PT-111") && !tags.includes("PT-101") && !tags.includes("V-201") && q.lines.length === q0.lines.length + 2, JSON.stringify(tags.slice(-4)));
    const it = q.items.find(i => tagOf(q, i) === "PT-111");
    check("each remembers it was read from the scan", !!it && (q.evidence?.[String(it.id)]?.how ?? "").startsWith("read from the scan"));
    await p.keyboard.press("Control+z"); await p.waitForTimeout(400);
    check("one undo takes the scan's additions back", (await project()).items.length === q0.items.length && (await project()).lines.length === q0.lines.length); }
  // The scan reader on the Updates page.
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Updates')"); await p.click(".scancard button"); await p.waitForSelector(".scancard .scanok", { timeout: 15000 });
  check("the Updates page says the scan reader is ready", ((await p.textContent(".scancard")) ?? "").includes("Ready: Python 3.12"));
  await p.click(".bs .back"); await p.waitForTimeout(300);

  // 79. The layout (0.11.3): one rail on the left opening one panel at a time, nothing on the right;
  // the lists under the drawing linked both ways with it; a list moved to its own tab and back; the
  // datasheet as a tab stepping through every datasheet; the slim bottom pane; colours for the screen.
  await openEx("Compressor package");
  check("the rail opens one panel at a time", (await p.$$(".rail button[data-side]")).length === 4 && (await p.$$(".sidep:visible")).length <= 1);
  await side("symbols");
  check("the symbols are a tree with folding branches", (await p.$$(".palette .tgrp")).length >= 8 && (await p.$$(".palette .ti.psym")).length >= 20);
  await p.click(".rail button[data-side='symbols']"); await p.waitForTimeout(200);
  check("the panel folds away", !(await p.$(".sidep:visible")));
  await p.click(".rail button:has-text('Lists')"); await p.waitForTimeout(300);
  await btab('Equipment'); await p.waitForTimeout(500);
  await p.waitForSelector(".drawer .egrid tbody tr.f");
  check("the lists sit under the drawing, in the drawing's tab", await p.isVisible(".canvhold svg") && (await p.$$(".drawer .egrid tbody tr.f")).length >= 3);
  await side("documents");
  await p.locator(".drawer .egrid tbody tr.f td", { hasText: /^Air cooler$/ }).first().click(); await p.waitForTimeout(400);
  check("a row picks its symbol, and the Inspector shows it", !!(await p.$(".sidep .insp")) && (await p.$$(".drawer .egrid tr.f.sel")).length >= 1);
  await p.click(".drawer .bdoc"); await p.waitForTimeout(400);
  await p.waitForSelector(".docview:visible .egrid tbody tr.f").catch(() => {});
  check("the lists move, as one set, to a Lists tab", ((await p.textContent(".stabs .dtab.on").catch(() => "")) ?? "").includes("Lists") && ((await p.textContent(".docview:visible .egrid").catch(() => "")) ?? "").includes("Air cooler") && (await p.$$(".docview:visible .btabs button.bt")).length >= 5);
  check("and the drawer keeps the rest", !(await p.$(".drawer .btabs button.bt[data-k='equipment']")) && !!(await p.$(".drawer .btabs button.bt[data-k='checks']")));
  await p.click(".docview:visible .btabs button.bt[data-k='lines']"); await p.waitForTimeout(400);
  check("the Lists tab switches list", ((await p.textContent(".docview:visible .egrid thead").catch(() => "")) ?? "").toLowerCase().includes("line"));
  await p.click(".stabs button:has-text('PID')").catch(() => p.click(".stabs > button:not(.sadd)")); await p.waitForTimeout(200);
  await side("documents");
  await p.locator(".docs .tgrp", { hasText: "Lists" }).first().locator(".ti", { hasText: "Equipment" }).first().click(); await p.waitForTimeout(400);
  check("Documents opens a list in the Lists tab", ((await p.textContent(".stabs .dtab.on").catch(() => "")) ?? "").includes("Lists") && ((await p.textContent(".docview:visible .egrid").catch(() => "")) ?? "").includes("Air cooler"));
  await p.click(".docview:visible .bunder"); await p.waitForTimeout(400);
  check("and comes back under the drawing", !(await p.$(".stabs .dtab")) && await p.isVisible(".canvhold svg") && await p.isVisible(".drawer .egrid"));
  await side("documents");
  await p.locator(".docs .tgrp", { hasText: "Datasheets" }).last().locator(".ti").first().click(); await p.waitForSelector(".dspage .ds");
  { const first = await p.textContent(".dsbar b"); await p.click(".dsbar button:text-is('›')"); await p.waitForTimeout(500);
    const second = await p.textContent(".dsbar b");
    check("a datasheet opens as a tab and steps to the next", first !== second && ((await p.textContent(".dsbar")) ?? "").includes("2 of"), `${first} -> ${second}`); }
  await p.click(".stabs .dtab .dx"); await p.waitForTimeout(200);
  await btab('Messages'); await p.waitForTimeout(300);
  check("the drawer keeps the messages", ((await p.textContent(".drawer")) ?? "").length > 20);
  await btab('Log'); await p.waitForTimeout(500);
  check("and the log of changes", (await p.$$(".logtbl tbody tr")).length >= 1);
  await p.click(".tabs button:text-is('View')"); await p.selectOption(".ccol:has-text('On the screen') select", "bw"); await p.waitForTimeout(300);
  { const c = await p.$eval(".canvhold .ln.major .lstroke", e => getComputedStyle(e).stroke).catch(() => "");
    await p.selectOption(".ccol:has-text('On the screen') select", "colour"); await p.waitForTimeout(300);
    const c2 = await p.$eval(".canvhold .ln.major .lstroke", e => getComputedStyle(e).stroke).catch(() => "");
    check("the drawing is shown in colour or black and white", c !== c2 && c2 === "rgb(31, 58, 138)", `${c} / ${c2}`); }

  // 80. A library of the project's own: a symbol drawn in the symbol editor, kept in this project
  // only, shown as a branch of the Symbols tree; a client's codes kept in the project and checked.
  await openEx("Pump transfer");
  await p.click(".tabs .file"); await p.click(".bs aside button:has-text('Libraries')"); await p.waitForTimeout(300);
  await p.click(".libraries button:has-text('New library')"); await p.waitForTimeout(200);
  await p.fill(".libhead input >> nth=0", "Job 4711 symbols");
  await p.click(".libbtns button:has-text('New symbol')"); await p.waitForSelector(".symedsvg");
  { const at = (x, y) => p.evaluate(([x, y]) => { const s = [...document.querySelectorAll(".symedsvg")].find(e => e.getBoundingClientRect().width > 0); const pt = s.createSVGPoint(); pt.x = x; pt.y = y; const q = pt.matrixTransform(s.getScreenCTM()); return [q.x, q.y]; }, [x, y]);
    check("the symbol editor opens as a tab of its own", ((await p.textContent(".stabs .dtab.on").catch(() => "")) ?? "").includes("New symbol"));
    await p.click(".symtools button:text-is('Rectangle')");
    for (const q of [[-8, -6], [8, 6]]) { const [x, y] = await at(...q); await p.mouse.click(x, y); await p.waitForTimeout(80); }
    await p.click(".symtools button:text-is('Circle')");
    for (const q of [[0, 0], [3, 0]]) { const [x, y] = await at(...q); await p.mouse.click(x, y); await p.waitForTimeout(80); }
    // A line drawn near level is held level (H), and one typed in by length and angle.
    await p.click(".symtools button:text-is('Line')");
    { const [x, y] = await at(-10, 8); await p.mouse.click(x, y); const [x2, y2] = await at(-2, 8.2); await p.mouse.move(x2, y2, { steps: 3 }); await p.waitForTimeout(100);
      check("a line near level is held level, and says so", ((await p.textContent(".symbadge text").catch(() => "")) ?? "") === "H" && ((await p.textContent(".symread").catch(() => "")) ?? "").includes("mm"));
      await p.keyboard.type("6"); await p.keyboard.press("Tab"); await p.keyboard.type("90"); await p.keyboard.press("Enter"); await p.waitForTimeout(100);
      await p.focus(".symedsvg:visible"); await p.keyboard.press("Enter"); await p.waitForTimeout(150); }
    await p.click(".symtools button:text-is('Select')");
    { const [x, y] = await at(-10, 5); await p.mouse.click(x, y); await p.waitForTimeout(100); }
    check("a line typed by length and angle", (await p.$$(".sympick")).length === 1);
    await p.click(".symtools button[data-a='del']"); await p.waitForTimeout(100);
    // Nothing picked: Turn turns the whole drawing a quarter round the cross.
    await p.keyboard.press("Escape"); await p.click(".symtools button[data-a='turn']"); await p.waitForTimeout(100); }
  await p.fill(".symprops input >> nth=0", "Skid package"); await p.waitForTimeout(200);
  await p.click(".dlg footer button:has-text('Use this symbol')"); await p.waitForTimeout(400);
  check("the symbol editor adds a symbol to the library", (await p.$$(".libtbl tbody tr")).length === 1);
  await p.click(".libhead button:has-text('Save library')"); await p.waitForTimeout(600);
  { const q = await project(); check("Turn turned the drawing a quarter", (q.settings.libraries ?? []).some(l => l.symbols.some(s => /(^|; )r -6 -8 12 16/.test(s.draw))), JSON.stringify((q.settings.libraries ?? []).map(l => l.symbols.map(s => s.draw)))); }
  { const q = await project(); check("the library is kept in this project", (q.settings.libraries ?? []).some(l => l.name === "Job 4711 symbols" && l.symbols.length === 1 && /(^|; )r /.test(l.symbols[0].draw) && /(^|; )c /.test(l.symbols[0].draw))); }
  await p.click(".codesec button:has-text('Import codes')"); await p.waitForSelector(".codetbl tbody tr");
  check("codes are read for review", (await p.$$(".codetbl tbody tr")).length === 4);
  await p.click(".libhead button:has-text('Save codes')"); await p.waitForTimeout(600);
  check("the codes are kept in this project", ((await project()).settings.codes ?? []).some(l => l.codes.length === 4));
  if (await p.isVisible(".bs .back")) { await p.click(".bs .back"); await p.waitForTimeout(400); }
  await p.click(".stabs .dtab:has-text('Libraries') .dx").catch(() => {});
  await side("symbols");
  check("the project's library is a branch of the Symbols tree", ((await p.textContent(".palette .tbody")) ?? "").includes("Job 4711 symbols"));
  await btab('Checks'); await p.waitForTimeout(400);
  check("check 28 finds codes the project's list does not have", (await p.$$eval(".ctbl tbody td", els => els.map(e => e.textContent))).some(t => t.includes("not in the project's list")));

  // 53. No commercial product name anywhere in the window (FAMILY §13): the built bundle, and the
  // text shown on each ribbon tab. The names are kept in ROT13 so this file does not name them.
  { const rot = s => s.replace(/[a-z]/gi, c => String.fromCharCode((c <= "Z" ? 65 : 97) + ((c.toUpperCase().charCodeAt(0) - 65 + 13) % 26)));
    const names = ["NIRIN", "Vagretencu", "FznegCynag", "Fzneg C&VQ", "PBZBF", "Fvrzraf", "NhgbPNQ", "Nhgbqrfx", "Cynag 3Q", "Oragyrl", "BcraCynag", "R3Q", "CQZF", "Nfcra", "ULFLF", "HavFvz", "PURZPNQ", "CEB/VV", "Ivfvb", "ZvpebFgngvba", "PNRFNE VV", "NhgbCVCR", "EBUE2", "FC3Q", "Anivfjbexf", "PNQJbek", "VAgbbyf", "QJFVZ", "CVCR-SYB", "Cvcrarg"].map(rot);
    const fs = require("fs");
    const dist = path.join(root, "ui", "dist");
    const files = [path.join(dist, "index.html"), ...fs.readdirSync(path.join(dist, "assets")).map(f => path.join(dist, "assets", f)).filter(f => /\.(js|css|html)$/.test(f))];
    const bundle = files.map(f => fs.readFileSync(f, "utf8")).join("\n");
    let shown = "";
    await openEx("Pump transfer");
    for (const t of await p.$$eval(".tabs button:not(.rfold):not(.file)", els => els.map(e => e.textContent))) {
      await p.locator(".tabs button:not(.rfold):not(.file)", { hasText: t }).first().click().catch(() => {}); await p.waitForTimeout(150);
      shown += await p.evaluate(() => document.body.innerText);
      await p.keyboard.press("Escape").catch(() => {});
    }
    const hits = names.filter(n => bundle.includes(n) || shown.includes(n));
    check("no product name in the window's text", hits.length === 0 && shown.length > 500, hits.join(", ") + ` (${shown.length} characters read)`);
    check("the product-name check would see one", ["Datum Schema", ...names].every(n => rot(rot(n)) === n) && bundle.includes("Datum Schema") && shown.includes("Datum Schema")); }

  // 82. The selection (0.11.5): a coloured Selection tab named for what is picked, a quick bar by
  // the selection with the common commands, a status line that says the keys; the rail's tools
  // open their place and close it again; Libraries as a tab.
  await openEx("Pump transfer");
  { const q = await project();
    const tagged = t => { const o = q.objects.find(x => x.tag === t); return q.items.find(i => i.obj === o?.id); };
    const v = tagged("HV-101");
    if (await p.isVisible(".drawer .egrid")) { await p.click(".drawer .bcollapse:not(.bdoc)"); await p.waitForTimeout(200); }
    await side("symbols");
    await clickAt(v.x, v.y); await p.waitForTimeout(300);
    check("the Selection tab is always there, the same", await p.isVisible(".tabs .seltab") && (await p.textContent(".tabs .seltab")) === "Selection");
    check("and the quick bar by it, with Rotate and Turn round", await p.isVisible(".qbar button[data-k='rotate']") && await p.isVisible(".qbar button[data-k='turn']"));
    check("the status line says the keys", ((await p.textContent(".status .shint")) ?? "").includes("R rotate"));
    const rot0 = (await project()).items.find(i => i.id === v.id).rot;
    await p.click(".qbar button[data-k='rotate']"); await p.waitForTimeout(400);
    check("the quick bar's Rotate turns it", (await project()).items.find(i => i.id === v.id).rot !== rot0);
    await p.click(".seltab"); await p.waitForTimeout(200);
    check("the Selection tab holds everything for it", await p.isVisible(".ribbon .grp:has-text('Arrange') .rb:has-text('Mirror')") && await p.isVisible(".ribbon .grp:has-text('Data') .rb:has-text('Properties')"));
    await p.click(".qbar button[data-k='props']"); await p.waitForTimeout(200);
    check("Properties opens the Inspector", !!(await p.$(".sidep:visible .insp")));
    await p.keyboard.press("Escape"); await p.waitForTimeout(150);
    { const vw = (await inv("views"))[0];
      const ln = vw.lines.find(l => l.kind === "major" && l.segs.some(sg => sg.length >= 2 && Math.hypot(sg[1][0] - sg[0][0], sg[1][1] - sg[0][1]) > 20));
      const sg = ln.segs.find(sg => sg.length >= 2 && Math.hypot(sg[1][0] - sg[0][0], sg[1][1] - sg[0][1]) > 20);
      await clickAt((sg[0][0] + sg[1][0]) / 2, (sg[0][1] + sg[1][1]) / 2); await p.waitForTimeout(300);
      const l0 = (await project()).lines.find(l => l.id === ln.id);
      check("a line shows Line tools, and Reverse Flow on its quick bar", await p.isVisible(".ribbon .rb:has-text('Reverse Flow')") && await p.isVisible(".qbar button[data-k='reverse']"));
      await p.click(".qbar button[data-k='reverse']"); await p.waitForTimeout(400);
      const l1 = (await project()).lines.find(l => l.id === ln.id);
      check("Reverse Flow turns its flow round", l1.flip !== l0.flip); }
    check("let go, the ribbon stays on the Selection tab (nothing jumps)", await (async () => { await p.click(".seltab"); await clickAt(4, 4); await p.waitForTimeout(200); return (await p.textContent(".tabs button.on")) === "Selection" && ((await p.textContent(".ribbon")) ?? "").includes("Pick a symbol or a line"); })());
    await p.click(".tabs button:text-is('View')"); await p.uncheck(".ribbon label:has-text('Quick bar') input"); await p.waitForTimeout(100);
    await clickAt(v.x, v.y); await p.waitForTimeout(300);
    check("View switches the quick bar off", !(await p.$(".qbar")) && await p.isVisible(".tabs .seltab"));
    await p.click(".tabs button:text-is('View')"); await p.check(".ribbon label:has-text('Quick bar') input"); await p.keyboard.press("Escape"); await p.waitForTimeout(150);
    // Placing keeps the Symbols panel: the app's own selection of the new symbol is not a pick.
    await side("symbols");
    await p.fill(".psearch", "Gate valve"); await p.click(`.psym:has(span:text-is("Gate valve"))`);
    await clickAt(30, 30); await p.waitForTimeout(400);
    check("placing a symbol keeps the Symbols panel", !!(await p.$(".rail button[data-side='symbols'].on")) && !!(await p.$(".sidep:visible .palette")));
    await p.keyboard.press("Control+z"); await p.waitForTimeout(300); await p.fill(".psearch", ""); }
  if (await p.evaluate(() => document.querySelector(".drawer").getBoundingClientRect().height > 40)) { await p.click(".drawer .bcollapse:not(.bdoc)"); await p.waitForTimeout(200); }
  await p.click(".rail button[data-tool='checks']"); await p.waitForTimeout(200);
  const chOpen = await p.evaluate(() => document.querySelector(".drawer").getBoundingClientRect().height > 60);
  await p.click(".rail button[data-tool='checks']"); await p.waitForTimeout(200);
  check("the rail's Checks opens the drawer and closes it again", chOpen && await p.evaluate(() => document.querySelector(".drawer").getBoundingClientRect().height <= 40));
  await p.click(".rail button[data-tool='libraries']"); await p.waitForTimeout(300);
  const libOn = ((await p.textContent(".stabs .dtab.on").catch(() => "")) ?? "").includes("Libraries") && await p.isVisible(".docview:visible .libraries");
  await p.click(".rail button[data-tool='libraries']"); await p.waitForTimeout(200);
  check("the rail's Libraries opens a tab, and goes back to the drawing", libOn && await p.isVisible(".canvhold svg"));
  await p.click(".stabs .dtab .dx").catch(() => {});

  // 83. Drawing feel (0.11.6): the target named before a line joins it, Esc adding nothing,
  // recently placed symbols, what an edit changes at the top of the Inspector, Back after a jump,
  // and a tag drawn twice found in turn from its list row.
  await openEx("Pump transfer");
  if (await p.evaluate(() => document.querySelector(".drawer").getBoundingClientRect().height > 40)) { await p.click(".drawer .bcollapse:not(.bdoc)"); await p.waitForTimeout(200); }
  { const vw = (await inv("views"))[0], q = await project();
    const itv = t => vw.items.find(i => i.tag === t);
    const a = itv("P-101A"), bq = itv("P-101B");
    const n0 = q.lines.length;
    const [x0, y0] = await scr(...a.ports[0].p); await p.mouse.click(x0, y0); await p.waitForTimeout(150);
    const [x1, y1] = await scr(...bq.ports[0].p); await p.mouse.move(x1, y1, { steps: 4 }); await p.waitForTimeout(150);
    const lPort = (await p.textContent(".dsvg .wlabel text").catch(() => "")) ?? "";
    const ln = vw.lines.find(l => l.kind === "major" && l.segs.some(sg => sg.length >= 2 && Math.hypot(sg[1][0] - sg[0][0], sg[1][1] - sg[0][1]) > 20));
    const sg = ln.segs.find(sg => sg.length >= 2 && Math.hypot(sg[1][0] - sg[0][0], sg[1][1] - sg[0][1]) > 20);
    const [x2, y2] = await scr((sg[0][0] + sg[1][0]) / 2, (sg[0][1] + sg[1][1]) / 2); await p.mouse.move(x2, y2, { steps: 4 }); await p.waitForTimeout(150);
    const lLine = (await p.textContent(".dsvg .wlabel text").catch(() => "")) ?? "";
    const [x3, y3] = await scr(20, 20); await p.mouse.move(x3, y3, { steps: 4 }); await p.waitForTimeout(150);
    const lFree = (await p.textContent(".dsvg .wlabel text").catch(() => "")) ?? "";
    check("the target is named before the line joins it: a port, a line, a free end", lPort.includes("P-101B") && lLine.startsWith("Joins") && lFree === "Free end", JSON.stringify([lPort, lLine, lFree]));
    await p.keyboard.press("Escape"); await p.waitForTimeout(200);
    check("Esc drops it and adds nothing", !(await p.$(".dsvg .wiring")) && (await project()).lines.length === n0);
    await side("symbols");
    check("the symbols placed last are a branch of the tree", ((await p.textContent(".palette .tgrp:has-text('Recently placed')").catch(() => "")) ?? "").includes("Gate valve"));
    await clickAt(a.x, a.y);
    await side("inspector");
    check("the Inspector says what an edit changes", ((await p.textContent(".sidep .iscope").catch(() => "")) ?? "").includes("P-101A") && ((await p.textContent(".sidep .iscope")) ?? "").includes("this drawing"), `${await p.textContent(".sidep").catch(() => "-")}`.slice(0, 200) + " | " + await p.textContent(".status"));
    // A jump from a list, then Back.
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    const z0 = await p.textContent(".zoomctl span");
    await p.click(".rail button[data-tool='lists']"); await btab("Equipment"); await p.waitForTimeout(400);
    await p.fill(".drawer .lsearch", "V-101"); await p.waitForTimeout(300);
    await p.locator(".drawer .egrid tbody tr.f").first().locator("td:not(:has(input))").first().click(); await p.waitForTimeout(500);
    const jumped = (await p.$$(".dsvg .it.sel")).length === 1 && await p.isVisible(".zoomctl .zback");
    await p.click(".zoomctl .zback"); await p.waitForTimeout(300);
    check("a jump from a list can be undone with Back", jumped && (await p.$$(".dsvg .it.sel")).length === 0 && (await p.textContent(".zoomctl span")) === z0);
    // P-101A drawn a second time (on a new sheet): its row finds one drawing, then the other.
    await p.click(".stabs .sadd"); await p.waitForTimeout(500); const s2 = true;
    const q2 = await project(); const sh2 = q2.sheets[q2.sheets.length - 1];
    const o = q2.objects.find(x => x.tag === "P-101A");
    if (sh2 && sh2.id !== q2.sheets[0].id) await inv("apply", { op: { AddItem: { item: { id: 0, sheet: sh2.id, sym: "pump_cent", x: 100, y: 100, rot: 0, flip: false, scale: 1, obj: 0, link: 0, base: "" }, on: null, tag: "", obj: o.id } } }).catch(() => null);
    await p.click("button[title^='Undo']"); await p.waitForTimeout(300); await p.click("button[title^='Redo']"); await p.waitForTimeout(500);
    const q3 = await project(); const twice = q3.items.filter(i => i.obj === o.id);
    await p.fill(".drawer .lsearch", "P-101A"); await p.waitForTimeout(300);
    const row = p.locator(".drawer .egrid tbody tr.f").first().locator("td:not(:has(input))").first();
    await row.click(); await p.waitForTimeout(500); const firstSheet = (await project()) && await p.textContent(".stabs > button.on");
    await row.click(); await p.waitForTimeout(600); const secondSheet = await p.textContent(".stabs > button.on");
    check("a tag drawn twice: its row finds one drawing, then the other", twice.length === 2 && firstSheet !== secondSheet, JSON.stringify([twice.length, firstSheet, secondSheet, !!s2])); }

  // 84. Keyboard (0.11.8): a window says it is one (role, name), keeps the keyboard while open
  // (Tab goes round its own fields) and gives it back to the drawing when closed.
  await openEx("Pump transfer");
  await clickAt(10, 10); await p.waitForTimeout(150);
  await p.keyboard.press("Control+f"); await p.waitForSelector(".ov .dlg[role='dialog']");
  { const named = await p.evaluate(() => { const d = document.querySelector(".ov .dlg[role='dialog']"); const id = d?.getAttribute("aria-labelledby"); return d?.getAttribute("aria-modal") === "true" && !!id && (document.getElementById(id)?.textContent ?? "").length > 2; });
    let inside = true;
    for (let k = 0; k < 25; k++) { await p.keyboard.press("Tab"); inside = inside && await p.evaluate(() => !!document.activeElement?.closest(".ov .dlg")); }
    await p.keyboard.press("Shift+Tab"); inside = inside && await p.evaluate(() => !!document.activeElement?.closest(".ov .dlg"));
    check("a window says what it is, and Tab stays in it", named && inside);
    await p.keyboard.press("Escape"); await p.waitForTimeout(200);
    check("closed, it gives the keyboard back to the drawing", !(await p.$(".ov .dlg")) && await p.evaluate(() => !!document.activeElement?.classList.contains("canvas"))); }

  // 85. Calm and clear (0.11.9): nothing opens on its own at start; the quick bar only after a
  // click on the sheet; a blank sheet's tip is a passing message; Accept waits for a reason; the
  // ribbon never hides a button's words.
  await openEx("Pump transfer");
  check("at start the drawer is folded unless the project has errors (then they show)", await p.evaluate(() => { const errs = /✗|^[1-9]\d* errors/.test(document.querySelector(".status .sbtn")?.textContent ?? ""); return (document.querySelector(".drawer").getBoundingClientRect().height <= 40) !== errs || (errs && !!document.querySelector(".status .sbtn.bad")); }), await p.evaluate(() => document.querySelector(".drawer").getBoundingClientRect().height + " on:" + document.querySelector(".drawer .bt.on")?.textContent + " status:" + document.querySelector(".status")?.textContent));
  { const q = await project(); const it = q.items.find(i => i.obj === q.objects.find(o => o.tag === "V-101").id);
    await p.click(".rail button[data-side='documents']").catch(() => {});
    await p.click(".rail button[data-tool='lists']"); await btab("Equipment"); await p.waitForTimeout(300);
    await p.fill(".drawer .lsearch", "V-101"); await p.waitForTimeout(300);
    await p.locator(".drawer .egrid tbody tr.f").first().locator("td:not(:has(input))").first().click(); await p.waitForTimeout(400);
    const fromList = !(await p.$(".qbar"));
    await p.click(".drawer .bcollapse:not(.bdoc)"); await p.waitForTimeout(200);
    await clickAt(it.x, it.y); await p.waitForTimeout(300);
    check("the quick bar comes only after a click on the sheet", fromList && !!(await p.$(".qbar")), `${fromList} ${await p.textContent(".status")}`); }
  await p.keyboard.press("Escape");
  await p.click(".rail button[data-tool='checks']"); await p.waitForTimeout(300);
  await p.locator(".ctbl tbody tr", { hasText: "T-101" }).first().locator("button:has-text('Fix')").click(); await p.waitForTimeout(150);
  await p.click(".menu button:has-text('ccept')"); await p.waitForSelector(".dlg textarea.acceptwhy");
  { const off = await p.isDisabled(".dlg footer .btn.pri"); const note = await p.isVisible(".dlg .fieldnote");
    await p.fill(".dlg textarea.acceptwhy", "Overflows to the bund"); await p.waitForTimeout(100);
    check("Accept waits for a reason, said by the box, no pop-up", off && note && !(await p.isDisabled(".dlg footer .btn.pri")) && !(await p.isVisible("#toast:not(.ok)").catch(() => false)));
    await p.click(".dlg footer button:has-text('Cancel')"); }
  await p.click(".tabs .file"); await p.waitForTimeout(200); await p.click(".tile:has(b:text-is('Blank project'))"); await p.waitForTimeout(500);
  { const d = await p.$('.dlg button:has-text("Don\'t save")'); if (d) { await d.click(); await p.waitForTimeout(700); } }
  check("a blank sheet's tip is a passing message, not a card over the sheet", !(await p.$(".canvas .empty")) && ((await p.textContent("#toast.hint").catch(() => "")) ?? "").includes("blank sheet"));
  await clickAt(50, 50); await p.waitForTimeout(150);
  check("and it goes at the first action", !(await p.$("#toast.hint")));
  // A folded group opens under its button, and its commands work from there.
  await openEx("Pump transfer");
  await p.click(".tabs button:text-is('Instruments')"); await p.waitForTimeout(300);
  { const fold = p.locator(".ribbon .grp[data-fold] .gfold").first();
    if (await fold.isVisible().catch(() => false)) {
      await fold.click(); await p.waitForTimeout(150);
      const inside = p.locator(".ribbon .grp.open .items .rb").first();
      const shown = await inside.isVisible();
      await inside.click({ timeout: 3000 }).catch(() => {}); await p.waitForTimeout(300);
      check("a folded group opens under its button, and its command runs", shown && (!!(await p.$(".ov .dlg")) || !(await p.$(".ribbon .grp.open"))));
      if (await p.$(".ov .dlg")) await p.keyboard.press("Escape");
    } else check("a folded group opens under its button (nothing folded at this width)", true); }
  { const labelled = await p.evaluate(() => [...document.querySelectorAll(".ribbon .rb")].filter(b => b.getBoundingClientRect().width > 0).every(b => (b.textContent ?? "").trim().length > 0 || b.matches(".split, .top")));
    check("every ribbon button keeps its words", labelled, await p.evaluate(() => [...document.querySelectorAll(".ribbon .rb")].filter(b => b.getBoundingClientRect().width > 0 && !(b.textContent ?? "").trim()).map(b => b.outerHTML.slice(0, 100)).join(" | "))); }

  // 86. A PDF set (0.11.10): every page shown with its picture and title block, ticked to convert;
  // each ticked page a sheet numbered from its title block with the page behind it; the drawer not
  // forced open afterwards; one Undo takes the set back.
  await openEx("Pump transfer");
  await inv("test_pick", { kind: "pdf" });
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Convert Old P&ID')"); await p.waitForSelector(".cvpages .pg");
  { const drawerOpen = () => p.evaluate(() => (document.querySelector(".drawer")?.getBoundingClientRect().height ?? 0) > 40);
    const cards = await p.$$(".cvpages .pg");
    const txt = (await p.textContent(".cvpages")) ?? "";
    check("a PDF's pages are shown to choose from, with their pictures and title blocks", cards.length === 4 && txt.includes("DS-PID-2001") && txt.includes("Rev B3") && await p.evaluate(() => [...document.querySelectorAll(".cvpages .pg img")].every(i => i.naturalWidth > 100)), txt.slice(0, 200));
    await p.click(".cvlook label:has-text('As a picture behind') input");
    check("every page starts ticked and the button counts them", ((await p.textContent(".dlg footer .btn.pri")) ?? "").includes("4 pages"));
    await p.click(".cvpages .pg:nth-child(2) input"); await p.click(".cvpages .pg:nth-child(4) input");
    check("unticking pages changes the count", ((await p.textContent(".dlg footer .btn.pri")) ?? "").includes("2 pages"));
    await p.click(".cvpages button.link:text-is('None')");
    check("with no page ticked the button waits and says why", await p.isDisabled(".dlg footer .btn.pri") && ((await p.getAttribute(".dlg footer .btn.pri", "title")) ?? "").includes("Tick at least one page"));
    await p.click(".cvpages .pg:nth-child(1) input"); await p.click(".cvpages .pg:nth-child(3) input");
    const drawer0 = await drawerOpen();
    const n0 = (await project()).sheets.length;
    await reviewAndAdd(); await p.waitForSelector(".ov .dlg", { state: "detached", timeout: 30000 });
    const q = await project();
    const made = q.sheets.slice(n0);
    check("each ticked page is a sheet, numbered and revised from its title block", made.length === 2 && made[0].number === "DS-PID-2001" && made[1].number === "DS-PID-2003" && made.every(s => s.rev === "B3"), made.map(s => s.number).join(", "));
    check("on a sheet of the page's size, with the page's own frame in place of the sheet's (0.11.11)", made.every(s => s.own_frame && s.size === "A3" && s.underlay.k === 1 && s.underlay.print) && !(await p.$(".dsvg .frame line, .dsvg g.frame > *")));
    await p.waitForTimeout(400);
    check("with the page itself behind it as a picture, on the sheet now shown", made.every(s => s.underlay && s.underlay.rev) && ((await p.getAttribute(".dsvg .underlay image", "href", { timeout: 5000 }).catch(() => "")) ?? "").startsWith("data:image/png;base64,") && !(await p.evaluate(() => [...document.querySelectorAll(".dsvg text")].some(t => t.textContent === "T-101"))));
    check("the window shows the first new sheet and leaves the drawer as it was", (await drawerOpen()) === drawer0 && ((await p.textContent(".stabs button.on")) ?? "").includes("DS-PID-2001"), await p.textContent(".stabs button.on"));
    await p.keyboard.press("Control+z"); await p.waitForTimeout(500);
    check("one Undo takes the whole set back", (await project()).sheets.length === n0); }

  // 87. Finishing a converted sheet (0.11.12): how much is converted, what is left shown in orange,
  // Box to Symbol round something left, Join Ends and Remove Stubs.
  await openEx("Pump transfer");
  await inv("test_pick", { kind: "pdf" });
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Convert Old P&ID')"); await p.waitForSelector(".cvpages .pg");
  await p.click(".cvpages button.link:text-is('None')"); await p.click(".cvpages .pg:nth-child(1) input");
  await reviewAndAdd(); await p.waitForSelector(".ov .dlg", { state: "detached", timeout: 30000 }); await p.waitForTimeout(400);
  { const sid = (await project()).sheets.find(s => s.number === "DS-PID-2001").id;
    const conv = async () => (await project()).sheets.find(s => s.id === sid).underlay;
    const u0 = await conv();
    check("a converted page knows how much of it is left to convert", u0.total > 0 && u0.rest_len > 0 && !!u0.rest_rev, JSON.stringify({ t: u0.total, r: u0.rest_len }));
    await side("inspector"); await p.waitForTimeout(200);
    check("the Inspector says how much of it is converted", /\d+%/.test((await p.textContent(".convd").catch(() => "")) ?? ""));
    await p.locator(".ubox label:has-text('Show what is left')").click(); await p.waitForTimeout(500);
    check("what is left is shown on the sheet", (await p.$$(".dsvg .rest polygon, .dsvg .rest polyline")).length > 0);
    // Box to Symbol round the title block's frame (left: no symbol was found in it).
    await rb(".ribbon button:has-text('Box to Symbol')");
    check("Box to Symbol asks for a box", ((await p.textContent(".toolbadge").catch(() => "")) ?? "").includes("Box to Symbol"));
    await dragFrom([315, 238], [418, 285]); await p.waitForSelector(".dlg .bslist");
    check("the place button waits for a symbol", await p.isDisabled(".dlg footer .btn.pri"));
    await p.fill(".dlg .bsq", "package"); await p.waitForTimeout(150);
    await p.click(".dlg .bslist button >> nth=0");
    await p.click(".dlg footer .btn.pri"); await p.waitForSelector(".ov .dlg", { state: "detached" }); await p.waitForTimeout(300);
    const q = await project(); const it = q.items.find(i => i.sheet === sid && i.sym === "package");
    check("the box becomes the symbol, at its middle", !!it && Math.abs(it.x - 366.5) < 1 && Math.abs(it.y - 261.5) < 1, JSON.stringify(it));
    const u1 = await conv();
    check("and what it was drawn with is no longer left to convert", (u1.rest_len ?? 0) < u0.rest_len, `${u0.rest_len} → ${u1.rest_len}`);
    // Join Ends and Remove Stubs: each says what it did, or why nothing.
    await rb(".ribbon button:has-text('Join Ends')"); await p.waitForSelector(".dlg");
    check("Join Ends asks for a distance", ((await p.textContent(".dlg")) ?? "").includes("line ends are free"));
    await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(500);
    const said = ((await p.textContent("body")) ?? "");
    check("and joins them or says why not", said.includes("Joined") || said.includes("No free end"));
    if (await p.$(".ov .dlg")) await p.keyboard.press("Escape");
    await rb(".ribbon button:has-text('Remove Stubs')"); await p.waitForSelector(".dlg");
    await p.fill(".dlg input.num4", "60"); await p.waitForTimeout(100);
    check("a length out of range waits", await p.isDisabled(".dlg footer .btn.pri"));
    await p.fill(".dlg input.num4", "4"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(500);
    const said2 = ((await p.textContent("body")) ?? "");
    check("Remove Stubs removes them or says why not", said2.includes("Removed") || said2.includes("No line with a free end"));
    if (await p.$(".ov .dlg")) await p.keyboard.press("Escape");
    await p.locator(".ubox label:has-text('Show what is left')").click().catch(() => {}); }

  // 88. Quick fixes (0.11.13): no tip over the File page; an Import page; Home in rows; sheet tabs
  // with short names that never cover the ribbon.
  await p.reload(); await p.waitForTimeout(1500);
  check("at start the File page shows, with no tip over it", !!(await p.$(".bs")) && !((await p.textContent("body")) ?? "").includes("A blank sheet: drag"));
  check("Home is in rows: New, Examples, Learn, Recent", await p.evaluate(() => [...document.querySelectorAll(".bsmain h2")].map(h => h.textContent.trim().toLowerCase()).join(",") === "new,examples,learn,recent"), await p.evaluate(() => [...document.querySelectorAll(".bsmain h2")].map(h => h.textContent).join(",")));
  await p.click(".bs aside button:has-text('Import')"); await p.waitForTimeout(300);
  { const t = (await p.textContent(".bsmain")) ?? "";
    check("File › Import gathers every import", ["Old P&ID as live sheets", "DEXPI file", "Old drawing behind this sheet", "legend sheet", "Datasheet values from Excel", "A list edited in Excel", "Stream results", "Review comments"].every(w => t.includes(w)), t.slice(0, 200)); }
  await p.click(".bs aside button:has-text('Home')"); await p.waitForTimeout(200);
  await p.click(".bs .tile:has-text('Blank project')"); await p.waitForTimeout(400);
  // The project open still has changes: the window asks first, and the tip waits for it.
  if (await p.$(".ov .dlg header:has-text('Save changes')")) { check("the tip waits while a window asks something", !((await p.textContent("body")) ?? "").includes("A blank sheet: drag")); await p.click(".ov .dlg footer button:has-text(\"Don't save\")"); }
  await p.waitForTimeout(800);
  check("the tip comes once the blank sheet is in view", ((await p.textContent("body")) ?? "").includes("A blank sheet: drag"));
  // Long drawing numbers: short tab names, full name on hover, and the strip under the ribbon.
  { const s = (await project()).sheets[0];
    await inv("apply", { op: { SetSheet: { sheet: { ...s, number: "PLANT-UNIT-123-DS-PID-2001" } } } });
    for (let i = 2; i <= 9; i++) await inv("apply", { op: { AddSheet: { sheet: { ...s, id: 0, underlay: null, number: `PLANT-UNIT-123-DS-PID-200${i}` } } } });
    // The window learns of them as of any change: Undo, then Redo (the keys: its buttons do not know yet).
    await p.click(".canvhold").catch(() => {}); await p.keyboard.press("Escape");
    await p.keyboard.press("Control+z"); await p.waitForTimeout(300); await p.keyboard.press("Control+y"); await p.waitForTimeout(500);
    const names = await p.$$eval(".stabs .stab", b => b.map(x => x.textContent.trim()));
    check("long drawing numbers make short tab names", names.length === 9 && names[0] === "…PID-2001" && names.every(n => n.length <= 12), names.join(" "));
    check("with the full number on hover", ((await p.getAttribute(".stabs .stab >> nth=0", "title")) ?? "").startsWith("PLANT-UNIT-123-DS-PID-2001"));
    await p.setViewportSize({ width: 1100, height: 760 }); await p.waitForTimeout(400);
    const geo = await p.evaluate(() => { const r = document.querySelector(".ribbon").getBoundingClientRect(), t = document.querySelector(".tabsrow").getBoundingClientRect(), d = document.querySelector(".tabsrow .doctabs"); return { rb: r.bottom, tt: t.top, th: t.height, sh: d.scrollHeight, ch: d.clientHeight, more: !!document.querySelector(".tabsrow .tscroll") }; });
    check("the tab strip keeps its own row under the ribbon, no taller for its many tabs", geo.tt >= geo.rb - 0.5 && geo.th <= 31 && geo.sh <= geo.ch + 1, JSON.stringify(geo));
    check("and scrolls with an arrow when they do not fit", geo.more);
    await p.click(".tabsrow .tscroll"); await p.waitForTimeout(400);
    check("the arrow scrolls the tabs", await p.$eval(".tabsrow .doctabs", d => d.scrollLeft > 0));
    await p.setViewportSize({ width: 1440, height: 900 }); await p.waitForTimeout(300); }

  // 89. A PDF page as an editable drawing (0.11.14): the page's lines, text and logo on the sheet as
  // drawing objects; pick one, change it, edit a text, hide and lock a layer, delete; printed too.
  await openEx("Pump transfer");
  await inv("test_pick", { kind: "pdf" });
  await p.click(".tabs button:text-is('Sheets')"); await rb(".ribbon button:has-text('Convert Old P&ID')"); await p.waitForSelector(".cvpages .pg");
  check("the page can come in as a drawing (the default), a picture behind, or both", (await p.$$(".cvlook input[type=radio]")).length === 3 && await p.isChecked(".cvlook label:has-text('As a drawing') input"));
  await p.click(".cvpages button.link:text-is('None')"); await p.click(".cvpages .pg:nth-child(2) input");
  await reviewAndAdd(); await p.waitForSelector(".ov .dlg", { state: "detached", timeout: 30000 });
  await p.waitForSelector(".dsvg .dw [data-sid]", { timeout: 10000 }).catch(() => {});
  { const sh = (await project()).sheets.find(s => s.number === "DS-PID-2002");
    check("the page is on its sheet as drawing objects", !!sh?.drawing_rev && (await p.$$(".dsvg .dw [data-sid]")).length > 5 && !sh.underlay.show, JSON.stringify({ rev: sh?.drawing_rev, n: (await p.$$(".dsvg .dw [data-sid]")).length }));
    check("its text, boxes and logo, looking as they did", await p.evaluate(() => { const t = [...document.querySelectorAll(".dsvg .dw text")].map(x => x.textContent); return t.includes("DS-PID-2002") && !!document.querySelector(".dsvg .dw image") && !!document.querySelector(".dsvg .dw polygon"); }));
    check("and the sheet's own frame gives way to the page's", (await p.$$(".dsvg .frame > *")).length === 0);
    // Pick the drawing number's text: the Inspector shows a drawing object.
    const box = await p.evaluate(() => { const t = [...document.querySelectorAll(".dsvg .dw text")].find(x => x.textContent === "DS-PID-2002"); const r = t.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2, t.getAttribute("data-sid")]; });
    await side("inspector");
    await p.mouse.click(box[0], box[1]); await p.waitForTimeout(400);
    check("a click picks a drawing object, marked, and the Inspector says what it is", ((await p.textContent(".insp")) ?? "").includes("A drawing text") && !!(await p.$(`.dsvg .dw [data-sid="${box[2]}"].sel`)));
    // Change its text in the Inspector.
    await p.fill(".shp input:not([type=color])", "DS-PID-2002 B"); await p.keyboard.press("Tab"); await p.waitForTimeout(500);
    check("its text changes", await p.evaluate(id => document.querySelector(`.dsvg .dw [data-sid="${id}"]`)?.textContent === "DS-PID-2002 B", box[2]));
    // Double-click a text: a window to edit it.
    const box2 = await p.evaluate(id => { const r = document.querySelector(`.dsvg .dw [data-sid="${id}"]`).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }, box[2]);
    await p.mouse.dblclick(box2[0], box2[1]); await p.waitForSelector(".dlg header:has-text('Edit text')", { timeout: 3000 }).catch(() => {});
    check("double-clicking a text opens it to edit", !!(await p.$(".dlg header:has-text('Edit text')")));
    if (await p.$(".dlg header:has-text('Edit text')")) { await p.fill(".dlg input", "DS-PID-2002 C"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(500); }
    check("and the edit is made", await p.evaluate(id => document.querySelector(`.dsvg .dw [data-sid="${id}"]`)?.textContent === "DS-PID-2002 C", box[2]));
    // Delete it; Undo brings it back.
    await p.mouse.click(box2[0], box2[1]); await p.waitForTimeout(300); await p.keyboard.press("Delete"); await p.waitForTimeout(500);
    check("Delete removes a drawing object", !(await p.$(`.dsvg .dw [data-sid="${box[2]}"]`)));
    await p.keyboard.press("Control+z"); await p.waitForTimeout(500);
    check("and Undo brings it back", !!(await p.$(`.dsvg .dw [data-sid="${box[2]}"]`)));
    // The layers: hide Text, then show it again.
    await p.keyboard.press("Escape"); await p.waitForTimeout(200); await side("inspector");
    const layersShown = ((await p.textContent(".insp")) ?? "").includes("Drawing layers");
    check("with nothing picked, the Inspector lists the drawing layers", layersShown);
    if (layersShown) {
      await p.locator(".dlayers tr:has-text('Text') label:has-text('Show') input").uncheck(); await p.waitForTimeout(500);
      check("a hidden layer is not drawn", (await p.$$(".dsvg .dw text")).length === 0);
      await p.locator(".dlayers tr:has-text('Text') label:has-text('Show') input").check(); await p.waitForTimeout(500);
    }
    // Make Pipe (0.11.15): a stray drawing line (no symbol, no line number) stays drawing; picked, it
    // becomes a live line, and the drawing line it was is gone.
    const stray = await p.evaluate(() => { for (const e of document.querySelectorAll(".dsvg .dw polyline")) { const pts = e.getAttribute("points").trim().split(/\s+/).map(q => q.split(",").map(Number)); if (pts.length >= 2 && pts.some(q => Math.abs(q[1] - 67.69) < 0.6) && Math.abs(pts[0][1] - pts[1][1]) < 0.1 && Math.abs(pts[1][0] - pts[0][0]) > 40) { const m = e.getScreenCTM(); const x = (pts[0][0] + pts[1][0]) / 2, y = pts[0][1]; return [m.a * x + m.c * y + m.e, m.b * x + m.d * y + m.f, e.getAttribute("data-sid")]; } } return null; });
    check("a stray line on the page stays a drawing line", !!stray);
    if (stray) {
      const before = (await project()).lines.length;
      await p.mouse.click(stray[0], stray[1]); await p.waitForTimeout(400);
      check("picked, the Inspector offers Make Pipe", !!(await p.$(".shp button:has-text('Make Pipe')")));
      await p.click(".shp button:has-text('Make Pipe')"); await p.waitForTimeout(600);
      check("Make Pipe makes it a live line", (await project()).lines.length === before + 1 && !(await p.$(`.dsvg .dw [data-sid="${stray[2]}"]`)), `${before} → ${(await project()).lines.length}`);
      await p.keyboard.press("Control+z"); await p.waitForTimeout(500);
      check("and Undo makes it drawing again", (await project()).lines.length === before && !!(await p.$(`.dsvg .dw [data-sid="${stray[2]}"]`)));
    }
  }

  // 90. Drafting (0.11.16): draw a rectangle, lines, a circle with its radius typed; the pointer
  // snaps to a corner; trim, offset, fillet, array; copy and paste; rotate; undo.
  await openEx("Blank project");
  {
    const at = (x, y) => p.evaluate(([x, y]) => window.__toScreen(x, y), [x, y]);
    const clickAt = async (x, y) => { const q = await at(x, y); await p.mouse.move(q[0], q[1], { steps: 2 }); await p.waitForTimeout(120); await p.mouse.click(q[0], q[1]); await p.waitForTimeout(250); };
    const nShapes = () => p.$$eval(".dsvg .dw [data-sid]", e => e.length);
    const shapes = async () => { const pr = await project(); const sh = pr.sheets[0]; return (await inv("drawing_shapes", { sheet: sh.id, ids: (await inv("sheet_drawing", { sheet: sh.id })).boxes.map(b => b[0]) })) ?? []; };
    await p.click(".tabs button:text-is('Drafting')"); await p.waitForTimeout(200);
    const labels = await p.$$eval(".ribbon .rb", bs => bs.map(b => [b.textContent.trim(), b.querySelector("use")?.getAttribute("href")]));
    const want = ["Line", "Polyline", "Rectangle", "Circle", "Arc", "Text", "Move", "Copy", "Rotate", "Scale", "Mirror", "Offset", "Array", "Polar Array", "Trim", "Extend", "Fillet"];
    check("the Drafting tab has every tool, each with its words and its own icon", want.every(w => labels.some(l => l[0] === w && l[1])) && new Set(labels.filter(l => want.includes(l[0])).map(l => l[1])).size === want.length, JSON.stringify(labels));
    await p.click(".canvas", { position: { x: 5, y: 5 } }).catch(() => {});
    // A rectangle by two corners.
    await rb(".ribbon button:has-text('Rectangle')"); await p.waitForTimeout(150);
    check("the bar says what to click", ((await p.textContent(".draftbar").catch(() => "")) ?? "").includes("first corner"));
    await clickAt(60, 60); await clickAt(110, 90); await p.waitForTimeout(500);
    let sh = await shapes();
    check("two clicks draw a rectangle on the Drafting layer", sh.length === 1 && sh[0].g.k === "l" && sh[0].g.closed && (await nShapes()) === 1, JSON.stringify(sh));
    // The pointer snaps to its corner (End).
    await rb(".ribbon button:has-text('Line')"); await p.waitForTimeout(150);
    { const q = await at(110.6, 59.5); await p.mouse.move(q[0], q[1], { steps: 3 }); await p.waitForTimeout(400); }
    check("near a corner the pointer snaps to its end, marked", !!(await p.$(".dsvg .draft .dsnap.end")));
    // A line across it, snapped to nothing (from left of it to right of it), then Esc.
    await clickAt(40, 75); await clickAt(130, 75); await p.keyboard.press("Escape"); await p.waitForTimeout(500);
    sh = await shapes();
    check("two clicks draw a line, Esc stops", sh.length === 2 && !(await p.$(".draftbar")));
    // A circle with its radius typed.
    await rb(".ribbon button:has-text('Circle')"); await clickAt(160, 75);
    await p.keyboard.type("8"); await p.keyboard.press("Enter"); await p.waitForTimeout(500);
    sh = await shapes();
    check("a circle with its radius typed", sh.some(x => x.g.k === "c" && Math.abs(x.g.r - 8) < 1e-6), JSON.stringify(sh.map(x => x.g)));
    await p.keyboard.press("Escape");
    // Trim the line's end outside the rectangle on the right: cut back to the rectangle.
    await rb(".ribbon button:has-text('Trim')"); await clickAt(125, 75); await p.keyboard.press("Escape"); await p.waitForTimeout(400);
    sh = await shapes();
    const ln = sh.find(x => x.g.k === "l" && !x.g.closed);
    check("Trim cuts the line back to the rectangle", !!ln && Math.abs(Math.max(...ln.g.p.map(q => q[0])) - 110) < 0.01, JSON.stringify(ln?.g));
    // Offset the circle 5 mm outwards.
    await rb(".ribbon button:has-text('Offset')"); await p.keyboard.type("5"); await p.keyboard.press("Enter"); await p.waitForTimeout(150);
    await clickAt(168, 75); await clickAt(180, 75); await p.keyboard.press("Escape"); await p.waitForTimeout(400);
    sh = await shapes();
    check("Offset makes a circle 5 mm bigger", sh.some(x => x.g.k === "c" && Math.abs(x.g.r - 13) < 1e-6), JSON.stringify(sh.map(x => x.g)));
    // Two lines meeting: filleted with a radius of 4.
    await rb(".ribbon button:has-text('Line')"); await clickAt(60, 150); await clickAt(100, 150); await p.keyboard.press("Escape");
    await rb(".ribbon button:has-text('Line')"); await clickAt(110, 160); await clickAt(110, 200); await p.keyboard.press("Escape"); await p.waitForTimeout(300);
    await rb(".ribbon button:has-text('Fillet')"); await p.keyboard.type("4"); await p.keyboard.press("Enter"); await p.waitForTimeout(150);
    await clickAt(80, 150); await clickAt(110, 180); await p.keyboard.press("Escape"); await p.waitForTimeout(400);
    sh = await shapes();
    check("Fillet rounds the corner with an arc", sh.some(x => x.g.k === "a" && Math.abs(x.g.r - 4) < 1e-6) && sh.some(x => x.g.k === "l" && x.g.p.some(q => Math.abs(q[0] - 106) < 0.01 && Math.abs(q[1] - 150) < 0.01)), JSON.stringify(sh.map(x => x.g)));
    // Pick the small circle, make a 2 × 2 array of it.
    const n0 = sh.length;
    await p.click(".canvas", { position: { x: 5, y: 5 } }).catch(() => {});
    await p.keyboard.press("Escape");
    { const q = await at(168, 75); await p.mouse.click(q[0], q[1]); await p.waitForTimeout(400); }
    await rb(".ribbon button:not(.gfold)[title^='Array:']"); await p.waitForSelector(".dlg header:has-text('Array')", { timeout: 3000 }).catch(() => {});
    if (await p.$(".dlg header:has-text('Array')")) { await p.fill(".darr input[data-k=rows]", "2"); await p.fill(".darr input[data-k=cols]", "2"); await p.click(".dlg footer .btn.pri"); await p.waitForTimeout(500); }
    check("Array makes copies in rows and columns", (await shapes()).length === n0 + 3, `${n0} → ${(await shapes()).length}`);
    // Copy and paste a drawing object; R turns it.
    await p.keyboard.press("Escape"); await p.waitForTimeout(100);
    { const q = await at(85, 60); await p.mouse.click(q[0], q[1]); await p.waitForTimeout(400); }
    const n1 = (await shapes()).length;
    await p.keyboard.press("Control+c"); await p.waitForTimeout(300); await p.keyboard.press("Control+v"); await p.waitForTimeout(600);
    check("Copy and Paste take drawing objects", (await shapes()).length === n1 + 1);
    const before = JSON.stringify((await shapes()).at(-1).g);
    await p.keyboard.press("r"); await p.waitForTimeout(500);
    check("R turns picked drawing objects", JSON.stringify((await shapes()).at(-1).g) !== before);
    await p.keyboard.press("Control+z"); await p.waitForTimeout(400);
    check("and Undo turns it back", JSON.stringify((await shapes()).at(-1).g) === before);
  }

  // 91. Valve bodies and actuators (0.11.17): a gate valve given a diaphragm actuator in the
  // Inspector and back, its lines kept; the palette lists bodies and the new piping items, not
  // every combination.
  await openEx("Pump transfer");
  {
    const pr = await project();
    const it = pr.items.find(i => i.sym === "gate");
    const nLines = pr2 => pr2.lines.filter(l => [l.a, l.b].some(e => e.at === "port" && e.item === it.id)).length;
    const n0 = nLines(pr);
    await p.evaluate(([x, y]) => window.__centre(x, y), [it.x, it.y]); await p.waitForTimeout(300);
    const q = await p.evaluate(([x, y]) => window.__toScreen(x, y), [it.x, it.y]);
    await side("inspector"); await p.mouse.click(q[0], q[1]); await p.waitForTimeout(400);
    check("a valve's Inspector offers its actuator", !!(await p.$(".insp select.swapact")) && (await p.$$eval(".insp select.swapact option", o => o.length)) === 9);
    await p.selectOption(".insp select.swapact", "diaph"); await p.waitForTimeout(500);
    let pr2 = await project();
    check("choosing Diaphragm makes it a gate valve with a diaphragm actuator, its lines kept", pr2.items.find(i => i.id === it.id)?.sym === "gate-diaph" && nLines(pr2) === n0, pr2.items.find(i => i.id === it.id)?.sym);
    check("the Symbol list still shows its body", (await p.inputValue(".insp select.swapsym")) === "gate");
    await p.selectOption(".insp select.swapact", ""); await p.waitForTimeout(500);
    pr2 = await project();
    check("and None makes it a plain gate valve again", pr2.items.find(i => i.id === it.id)?.sym === "gate" && nLines(pr2) === n0);
    await side("symbols"); await p.waitForTimeout(300);
    const found = async w => { await p.fill(".psearch", w); await p.waitForTimeout(150); return p.$$eval(".psym", b => b.map(x => x.getAttribute("title") ?? "")); };
    const news = [];
    for (const n of ["Angle valve", "Knife gate valve", "Removable spool", "Injection quill", "Spectacle blind, open", "Corrosion coupon"]) if ((await found(n)).some(t => t.startsWith(n))) news.push(n);
    const combos = await found("diaphragm actuator");
    await p.fill(".psearch", "");
    check("the palette has the new bodies and piping items, not every combination", news.length === 6 && combos.length === 0, JSON.stringify({ news, combos }));
  }

  // 92. Instruments of ISA-5.1 (0.11.18): the kinds and places, function blocks, lights and flow
  // elements in the palette; a field instrument swapped for a computer function in the control
  // room keeps its tag.
  await openEx("Pump transfer");
  {
    await side("symbols"); await p.waitForTimeout(300);
    const has = [];
    for (const n of ["Computer function, control room", "Programmable logic, behind a local panel", "Function block, sum", "Function block, high select", "Pilot light", "Push-button station, start and stop", "Venturi tube", "Level gauge glass"]) { await p.fill(".psearch", n); await p.waitForTimeout(150); if ((await p.$$eval(".psym", b => b.map(x => x.getAttribute("title") ?? ""))).some(t => t.startsWith(n))) has.push(n); }
    await p.fill(".psearch", "");
    check("the palette has the instruments of ISA-5.1, function blocks, lights and flow elements", has.length === 8, JSON.stringify(has));
    const pr = await project();
    const it = pr.items.find(i => i.sym === "inst_field");
    const tag = pr.objects.find(o => o.id === it.obj)?.tag;
    await p.evaluate(([x, y]) => window.__centre(x, y), [it.x, it.y]); await p.waitForTimeout(300);
    const q = await p.evaluate(([x, y]) => window.__toScreen(x, y), [it.x, it.y]);
    await side("inspector"); await p.mouse.click(q[0], q[1]); await p.waitForTimeout(400);
    await p.selectOption(".insp select.swapsym", "comp_panel").catch(() => {}); await p.waitForTimeout(500);
    const pr2 = await project();
    check("a field instrument becomes a computer function in the control room, its tag kept", pr2.items.find(i => i.id === it.id)?.sym === "comp_panel" && pr2.objects.find(o => o.id === it.obj)?.tag === tag && !!tag, `${pr2.items.find(i => i.id === it.id)?.sym} ${tag}`);
  }

  // 93. Equipment (0.11.19): the new pumps, compressors, drivers, tanks and exchangers in the
  // palette; an exchanger carries its TEMA type.
  await openEx("Pump transfer");
  {
    await side("symbols"); await p.waitForTimeout(300);
    const has = [];
    for (const n of ["Gear pump", "Gas turbine", "Spherical tank", "Tank, external floating roof", "Shell-and-tube exchanger, floating head", "Double-pipe exchanger", "Flare stack", "Ejector"]) { await p.fill(".psearch", n); await p.waitForTimeout(150); if ((await p.$$eval(".psym", b => b.map(x => x.getAttribute("title") ?? ""))).some(t => t.startsWith(n))) has.push(n); }
    await p.fill(".psearch", "");
    check("the palette has the new pumps, drivers, tanks, exchangers and flare", has.length === 8, JSON.stringify(has));
    const lib = await inv("library");
    check("a shell-and-tube exchanger has a TEMA type", lib.classes.find(c => c.name === "ShellAndTubeHeatExchanger")?.attrs.some(a => a.key === "tema"));
  }

  // 81. Small screens (0.11.4): a laptop at 125–150 % scaling, less the taskbar, gives a window of
  // about 1280 × 640. The ribbon folds to its tabs, the rail and the File page fit without
  // scrolling, the drawing keeps its room, and a stale "big windows as tabs" choice from 0.11.2
  // no longer hides the symbol editor behind the File page.
  for (const [w, h] of [[1280, 640], [1366, 680]]) {
    const q = await b.newPage({ viewport: { width: w, height: h } });
    q.on("pageerror", e => errors.push(e.message));
    await q.addInitScript(() => { localStorage.setItem("ds.big.where", "tab");
      window.__TAURI__ = { core: { invoke: async (cmd, args) => { const r = await fetch("/invoke", { method: "POST", body: JSON.stringify({ cmd, args: args ?? {} }) }); const j = await r.json(); if ("err" in j) throw j.err; return j.ok; } }, event: { listen: async () => () => {} } }; });
    await q.goto(url); await q.waitForTimeout(1000);
    const over = sel => q.evaluate(s => { const e = document.querySelector(s); return e ? e.scrollHeight - e.clientHeight : -1; }, sel);
    check(`${w}×${h}: the File page's side fits`, (await over(".bs aside")) === 0);
    check(`${w}×${h}: the File page's icons are white on its colour`, await q.evaluate(() => { const u = document.querySelector(".bs aside button svg"); return !!u && getComputedStyle(u).getPropertyValue("--ic").trim() === "currentColor"; }));
    await q.click(".tile:has(b:text-is('Blank project'))"); await q.waitForTimeout(400);
    { const d = await q.$('.dlg button:has-text("Don\'t save")'); if (d) { await d.click(); await q.waitForTimeout(600); } }
    await q.evaluate(() => document.querySelector(".tabs .file").click()); await q.waitForTimeout(200);
    await q.click(".tile:has(b:text-is('Pump transfer'))"); await q.waitForTimeout(400);
    { const d = await q.$('.dlg button:has-text("Don\'t save")'); if (d) { await d.click(); await q.waitForTimeout(900); } }
    const disp = () => q.evaluate(() => getComputedStyle(document.querySelector(".ribbon")).display);
    check(`${w}×${h}: the ribbon is folded to its tabs`, (await disp()) === "none");
    check(`${w}×${h}: the rail fits`, (await over(".rail")) === 0);
    const ch = await q.evaluate(() => Math.round(document.querySelector(".canvhold .canvas").getBoundingClientRect().height));
    check(`${w}×${h}: the drawing keeps its room`, ch >= 380, `${ch} px`);
    check(`${w}×${h}: notes alone leave the Checks pane folded`, await q.evaluate(() => document.querySelector(".drawer").getBoundingClientRect().height <= 40));
    await q.click(".tabs button:text-is('Draw')"); await q.waitForTimeout(150);
    const shown = await disp();
    await q.mouse.click(w / 2, h / 2 + 40); await q.waitForTimeout(150);
    check(`${w}×${h}: a tab shows the ribbon over the drawing, a click elsewhere folds it`, shown === "flex" && (await disp()) === "none");
    await q.keyboard.press("Control+F1"); await q.waitForTimeout(150);
    const pinned = await disp(); await q.keyboard.press("Control+F1"); await q.waitForTimeout(150);
    check(`${w}×${h}: Ctrl+F1 keeps the ribbon open, and folds it again`, pinned === "flex" && (await disp()) === "none");
    { await q.keyboard.press("Control+F1"); let ok = true;
      for (const tb of ["Home", "Draw", "Symbols", "Lines", "Instruments", "Check", "Lists", "Sheets", "View", "Help"]) { await q.click(`.tabs button:text-is('${tb}')`); await q.waitForTimeout(120);
        ok = ok && await q.evaluate(() => { const r = document.querySelector(".ribbon"); return r.scrollWidth <= r.clientWidth + 1 && [...r.querySelectorAll(".rb")].filter(b => b.getBoundingClientRect().width > 0).every(b => (b.textContent ?? "").trim().length > 0 || b.matches(".split, .top")); }); }
      await q.keyboard.press("Control+F1"); await q.waitForTimeout(100);
      check(`${w}×${h}: every ribbon tab fits, and every button keeps its words`, ok); }
    if (!(await q.$(".rail button[data-side='symbols'].on"))) await q.click(".rail button[data-side='symbols']");
    await q.fill(".psearch", "gate"); await q.click(".rail button[data-side='plant']"); await q.waitForTimeout(100); await q.click(".rail button[data-side='symbols']"); await q.waitForTimeout(100);
    check(`${w}×${h}: Symbols keeps its search while another panel is shown`, (await q.inputValue(".psearch")) === "gate");
    await q.evaluate(() => document.querySelector(".tabs .file").click()); await q.waitForTimeout(200);
    await q.click(".bs aside button:has-text('Libraries')"); await q.waitForTimeout(200);
    await q.click(".libraries button:has-text('New library')"); await q.waitForTimeout(200);
    await q.click(".libbtns button:has-text('New symbol')"); await q.waitForTimeout(400);
    await q.click(".docview:has(.libraries) .libbtns button:has-text('New symbol')").catch(() => {}); await q.waitForTimeout(300);
    const dl = await q.$(".docview:visible .dlg.intab .symed");
    const fits = dl ? await q.evaluate(() => { const f = [...document.querySelectorAll(".dlg.intab footer")].find(e => e.getBoundingClientRect().width > 0); const r = f?.getBoundingClientRect(); return !!r && r.bottom <= window.innerHeight; }) : false;
    const tabs = await q.$$eval(".stabs .dtab", e => e.map(x => x.textContent));
    check(`${w}×${h}: New symbol opens the editor in one tab, shown, its buttons on the screen`, !!dl && fits && tabs.filter(t => t.includes("New symbol")).length === 1, JSON.stringify(tabs));
    await q.close();
  }

  check("no errors in the window", errors.length === 0, errors.join(" | "));
  await b.close();
  await fetch(`${url}quit`).catch(() => {});
  srv.kill();
  console.log(failed ? `${failed} UI checks failed` : "All UI checks passed");
  process.exit(failed ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
