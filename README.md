<p align="center"><img src="docs/brand/datum-schema-icon.svg" width="96" alt="Datum Schema"></p>

<h1 align="center">Datum Schema</h1>

<p align="center">Intelligent P&IDs and process flow diagrams: draw, check and list.</p>

<p align="center">
  <a href="https://github.com/Edgar-Mendonca/Datum-Schema/releases"><img src="https://img.shields.io/github/v/release/Edgar-Mendonca/Datum-Schema?include_prereleases&color=9C1F84" alt="Release"></a>
  <a href="https://github.com/Edgar-Mendonca/Datum-Schema/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Edgar-Mendonca/Datum-Schema/ci.yml?label=CI" alt="CI"></a>
  <a href="https://github.com/Edgar-Mendonca/Datum-Schema/releases"><img src="https://img.shields.io/github/downloads/Edgar-Mendonca/Datum-Schema/total?color=9C1F84" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT">
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0C1A2B" alt="Windows">
  <img src="https://img.shields.io/badge/Rust-engine-B7410E" alt="Rust">
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB" alt="Tauri 2">
  <img src="https://img.shields.io/badge/SolidJS-window-2C4F7C" alt="SolidJS">
</p>

<p align="center">
  <a href="https://github.com/Edgar-Mendonca/Datum-Schema/releases/latest"><img src="https://img.shields.io/badge/Download_for_Windows-9C1F84?style=for-the-badge" alt="Download for Windows"></a>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/What's_new-0C1A2B?style=for-the-badge" alt="What's new"></a>
  <a href="docs/MEMORY.md"><img src="https://img.shields.io/badge/Memory_&_roadmap-5B6878?style=for-the-badge" alt="Memory and roadmap"></a>
</p>

![Datum Schema: a gas compressor package with its anti-surge loop, knock-out drum level control and after-cooler](docs/images/compressor.png)

Draw the plant with real symbols, and every symbol and line carries its data and knows what it is connected to. So Datum Schema writes the line list, equipment list, instrument index and valve list for you, always in step with the drawing; checks the drawing as you work; and sizes every line, with its velocity and pressure drop against limits. It is for process, chemical, mechanical, piping and instrument engineers, operators and students. It is free and open source (MIT), Windows first, installs in seconds and updates itself. More on the family site: [edgar-mendonca.github.io/Datum/apps/schema](https://edgar-mendonca.github.io/Datum/apps/schema).

> **Hydraulic results are a sizing aid.** Velocities and pressure drops help you size lines; they are checked by the engineer before they are used. The same goes for the heat and mass balance checks (they check the numbers typed, they are not a simulation) and for the models sent to Datum Pipe and Datum Sim (starting points with stated assumptions), and for the sizing of control valves, orifice plates and relief valves.

## What it does

- **Real symbols**: about 80 of our own drawings following ISO 10628-2 (equipment, valves, lines) and ISA-5.1 (instrument bubbles and letters), with their connection points.
- **Lines that know their ends**: drawn port to port, routed at right angles around symbols, with flow arrows and hops; a valve dropped on a line goes into it; off-page connectors carry a line to another sheet.
- **Data on everything**: tags, services, design and operating conditions, sizes, line numbers built from size, fluid, sequence and class, in SI or US units.
- **Sheets**: A3, A1, ANSI B and ANSI D with border, grid zones, title block and revision table; a legend sheet; your company's own title block (cells, fields, logo), shared as a file.
- **Fixes for the checks**: most problems come with fixes made in one click (a missing check valve put in, an open end closed, a duplicate tag renumbered, sizes and classes aligned, insulation set), and problems can be marked on the sheet.
- **Live checks**: twenty-eight rules on every change (duplicate tags, open ends, size changes without a reducer, class changes without a spec break, pumps without check valves, vessels without relief, control loops, hydraulic limits, heat, mass and component balances, instrument ranges, fail positions, loop wiring, pipe specs, your company's own rules, instrument wiring and more), each a click away from the problem.
- **Line hydraulics**: inside diameter from size and schedule, velocity, Reynolds number, Colebrook friction factor, pressure drop per 100 m and over the line, with a ✓ ! ✗ badge against the limits for its service.
- **Plant objects**: every equipment item, valve, instrument and line number is an object in a plant › unit › area hierarchy (the Plant panel); symbols are views of it, so one object can be drawn on several sheets. Every change is recorded with who made it and when.
- **Classes you can extend**: a class library (named after the open DEXPI data standard) defines what data each kind of object has; add your company's attributes in Options and mark them required.
- **Your own symbols and codes**: libraries named as you like, kept in one project, on your computer, or both; a symbol editor for symbols that are missing, new kinds of object with their class and tag prefix; legends read from DXF, DWG or PDF. A client's abbreviations and codes (fluids, pipe classes, insulation, prefixes) read from their legend sheet or Excel, checked on the drawing and listed on the legend sheet.
- **Easy to find your way**: one rail on the left opening the symbols tree, the plant, the Inspector or the documents; the drawing and its lists together for the review, linked both ways; lists and datasheets as tabs for the paperwork, datasheets stepped one after another; the drawing in colour, greys or black and white, separately for the screen and print.
- **Old P&IDs converted**: a DXF, DWG or PDF P&ID turned into a live sheet: blocks, and instrument bubbles, bow-tie valves and pumps drawn as loose lines, become symbols (reviewed first), lines joined to them, tags and line numbers read, the old drawing behind it to compare. A scan (PNG or JPEG) goes behind a sheet to trace over; its words are read by the scan reader inside the installer (Python with offline OCR, no internet), and Tags to Place puts the drawing's missing tags on the sheet.
- **The P&ID against its documents**: the line list, instrument index or equipment list (Excel) and the PFD compared value by value: the same, different, missing on one side or unknown, each with the worksheet cell it came from, saved as a review workbook. A review aid: the engineer decides which document is right.
- **Virtual instruments and the control system**: instruments in their loops, lists and I/O without being drawn; one workbook for the control-system team (I/O list, tag list, alarms and trips, I/O summary).
- **Find anything**: a plain query ("control valves without a bypass", "lines with velocity above 3 m/s") whose results are a list; the same in the command line and for an assistant.
- **Accepted problems**: a check's problem accepted with a reason, kept for audit, open again if the drawing changes.
- **AI assistants**: `datum-schema-cli mcp` lets an assistant on your computer read, check, change and save a project through the same operations as the window.
- **Command line**: `datum-schema-cli` reads, checks, lists, changes (through the same named operations as the window) and exports projects, for scripts and batch work.
- **Handover package**: tags, classes, data and documents in CFIHOS-style tables, each P&ID in DEXPI, the web page, the lists and datasheets, in one zip file, with what to fix first.
- **Pressure test packs**: line numbers grouped by pipe class and test pressure, each with its limits, what to open, remove or isolate, its vents and drains, printed pack by pack (an aid; the code and the engineer set the test).
- **HAZOP support**: nodes marked on the P&ID, a worksheet for each, deviations suggested with the causes and safeguards the drawing shows, tags that follow renames, the worksheet and recommendations as lists (an aid; the study is the team's).
- **The plant as a web page**: one HTML file with every sheet, the data behind each tag, search and the lists, that anyone can open in a browser.
- **Isolation planner**: the valves to close, the blinds and the vents and drains for the selected equipment, valve or line, with what stops a safe isolation (an aid; the site's procedure decides).
- **Sheet manager**: every sheet with its status, revision and problems; print a chosen set; bring back deleted sheets.
- **A second set of drawings**: built in and chosen per project; the same objects, lines and checks, drawn differently.
- **Symbols swapped and spares**: swap a symbol for another of its kind keeping its tag, data and lines; add a spare with the next suffix (P-101A, P-101B).
- **Nozzles**: add nozzles anywhere on a piece of equipment, each with its size, rating and service.
- **Datasheets**: one per piece of equipment (pumps, compressors, vessels, exchangers: nozzles with their lines' conditions, a pump's differential from its lines, construction, shell and tube side) and per instrument, control valve and relief device, with the process conditions taken from its line or vessel; type on it, issue it with a revision and status, see every value changed since the last issue (Δ), print it, export every datasheet to Excel; a datasheet index tracks them all; import datasheet values from Excel (matched by tag, with a preview first, never overwriting values that come from the P&ID); set your company's datasheet form (form number, logo, rows and section order).
- **Instrument wiring**: junction boxes, cables and I/O cards as objects; a cable schedule and an I/O allocation of every channel; a check that the wiring adds up; loop diagrams with the cable and card details.
- **Cause and effect**: the matrix of the interlocks, read from the P&ID (causes, effects with their actions, the interlock in each cell); print or Excel.
- **Loop diagrams**: every instrument loop drawn from the P&ID on an A3 sheet, with each device wired through its junction box and cable to its I/O channel and controller; type the wiring, print one or all, or save as DXF.
- **Process flow diagrams**: PFD sheets whose lines are streams (mass and volume flow, temperature, pressure, vapour fraction, density, enthalpy flow), numbered in diamonds, with their compositions, a stream table on the sheet, a stream list, and heat and mass balance checks round every item; P&ID lines can name the stream they carry and are checked against it.
- **A client's symbols**: read a client's legend sheet (DXF) into a symbol library, with suggested meanings and connection points to review; draw a whole project to that standard and back, with the objects, data and checks unchanged; share libraries as files.
- **Old drawings**: a DXF shown faintly behind a sheet, to redraw an old P&ID as a live one.
- **Review comments**: pinned to the drawing, with replies and resolve or reopen; reviewers work on their own copies and their comments are taken back in without doubles.
- **Revisions**: issue a sheet at a revision, compare it later with what changed, and cloud the changes with the revision triangle.
- **The Datum family**: send a line to Datum Pipe as a stress model, a control loop to Datum Sim as a model to tune, and a pump, compressor, exchanger, vessel, tank or line to Datum Calc as a calculation sheet filled from its data.
- **Simulator results**: import a simulator's stream table (Excel or CSV) into the PFD streams, with a preview first.
- **Sizing**: a control valve's Cv (IEC 60534-2-1), an orifice plate's bore (ISO 5167-2) and a relief valve's area and orifice letter (API 520, API 526), from its data and its lines, written to its datasheet.
- **I/O summary**: inputs and outputs per control system (AI, AO, DI, DO, fieldbus) with 20% spare, from the instruments' wiring and signals.
- **Company rules and tag formats**: your own checks on any attribute of any kind of object; tags written your way (separator, unit code, numbering, digits).
- **Assemblies and data labels**: groups saved and placed again with the next free tags; chosen data shown under each kind of symbol.
- **Values passed along and To do**: valves and fittings take their line's size and pipe class; overrides, and datasheets and sheets changed since issue, are listed to look at.
- **Pipe specs**: the project's pipe classes with their limits and the valves and fittings each allows by size, read from a CSV table or started from a typical class; three checks hold the drawing to them.
- **Valve and fitting take-off**: every piping component counted by type, size, pipe class and rating, with its tags, for a material requisition.
- **Tag register**: add tags before they are drawn (typed, pasted from a spreadsheet, or read from Excel or CSV) and see every tag's status, drawn or not yet.
- **Process cases**: normal, maximum, minimum and your own; the drawing, hydraulics, sizing, lists and datasheets follow the active case, and datasheets show the others.
- **PFD and P&ID in step**: a change to a stream or its P&ID line shows in To do, with one click to take it across; equipment on one side only is listed.
- **PFD from the P&IDs**: make a process flow diagram from P&IDs drawn first: the main equipment and a stream for each process path, with its line's conditions.
- **P&ID from the PFD**: develop a first P&ID from a process flow diagram in one step: the same equipment, every stream a line number with its data and a suggested size, the standard arrangements placed.
- **Electrical load list and data completeness**: every electrical consumer with its power, voltage, operation and the total; how complete each class's data is.
- **Safety analysis**: the protections each kind of equipment needs (pressure, level and temperature switches and alarms, flame failure, relief), what on the drawing provides each, and what is missing.
- **Insulation and heat tracing**: on every line, in the line number if you like, passed to its valves, drawn and listed, with a check.
- **Loops in one step**: a flow, pressure, temperature or level control loop placed whole on a line or vessel, with one loop number; valve positions (NC, LO, LC) drawn.
- **Standard arrangements**: place the valves, instruments, vents and drains your company puts round a pump, vessel, exchanger, control valve or compressor in one step, in the right lines with their sizes and classes; edit them in Options.
- **Reports you design**: start from any list or from every object of a class, choose columns, filters, sort and grouping (with counts and totals), save it in the project, export and print it.
- **Lists read back from Excel**: edit any list or report in Excel and read it back, with a preview of every changed value first.
- **Lists**: line list, stream list, I/O summary, take-off, equipment list, instrument index, valve list and datasheet index, always in step with the drawing; edit them, export to Excel or CSV, print them.
- **Print and export**: PDF (sheets at their size or fitted to A3, lists, legend), SVG, DXF (R12) that opens in any CAD program, and the DEXPI P&ID exchange format (XML), which it also opens.
- **User guide**: in the app (Help › User Guide), searchable and printable, with every feature step by step.
- **Examples**: a pump transfer, a compressor package, a steam heater loop, a crude preheat process flow diagram, the pump transfer worked up (symbols, nozzles, drains and isolation, cases, loads, register), the crude preheat developed into its P&ID, and "Find the faults".
- **Safe files**: `.dschema` projects (a single SQLite database with the history), atomic saves, recovery of unsaved work, undo and redo for everything.

![The Checks panel on "Find the faults": duplicate tag, open end, a size change without a reducer, a pump without a check valve, a vessel without relief](docs/images/checks.png)

![The line list with hydraulics, and a line's velocity and pressure drop in the Inspector](docs/images/line-list.png)

## The two-minute demo

1. File › Examples › **Find the faults**: the Checks panel lists three errors and five warnings, and the status bar counts them.
2. Click "Pump P-101A has no check valve on its discharge": the pump is selected on the drawing. Drag a check valve from the palette onto its discharge line; the issue clears.
3. Click the duplicate tag issue and rename the standby pump P-101B in the Inspector; the issue clears.
4. Open the **Line list**: every line number with its from and to, flow, velocity and pressure drop. Click a line on the drawing to see its hydraulics and its ✓, ! or ✗ badge.
5. File › Print: the sheet with its title block, then the lists. Sheets › DXF writes the drawing for any CAD program.

## Command line

`datum-schema-cli` (on the [Releases](https://github.com/Edgar-Mendonca/Datum-Schema/releases/latest) page, beside the installer) works with projects without the window:

```bash
datum-schema-cli info plant.dschema                 # sheets, tags, line numbers, checks
datum-schema-cli check plant.dschema --csv          # every open check with its ids
datum-schema-cli list plant.dschema lines --csv     # any list (see `lists`)
datum-schema-cli ops                                # the named operations, with examples
datum-schema-cli apply plant.dschema --op '{"SetTag":{"id":11,"tag":"HV-101"}}' --save new.dschema
datum-schema-cli export plant.dschema plant.zip     # the handover package (also .dxf .xml .html .json)
datum-schema-cli benchmark                          # how well old drawings are read (docs/BENCHMARK.md)
```

It changes a project only through the named operations the window uses, makes no network call, and writes only the file you name.

### AI assistants

`datum-schema-cli mcp` is a Model Context Protocol server over stdio. Add it to an assistant on your computer that speaks the protocol, for example:

```json
{ "mcpServers": { "datum-schema": { "command": "C:\\Tools\\datum-schema-cli.exe", "args": ["mcp"] } } }
```

The assistant can open or start a project, read its sheets, objects, checks and lists, plan an isolation, change it through the named operations (undoable; a failed one changes nothing), and save or export it. Nothing is written unless it saves. Datum Schema calls no AI service itself.

## Build

```bash
npm ci
npm run build:ui
cargo build -p datum-schema --release
cargo run -p datum-schema-cli -- help   # the command line
```

Checks before every push: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npm run check:ui`, `npm run test:ui`, `cargo deny check`.

## Licence

Product and file-format names are trademarks of their owners and are used only to describe file compatibility.


MIT © 2026 Edgar Mendonca. See [NOTICE](NOTICE) for the fonts and crates it uses.
