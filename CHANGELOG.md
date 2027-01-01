# Changelog

## 0.13.2 — 2027-01-01

Drawings made of plain lines read right.

Many old P&IDs are drawn without blocks: equipment as a plain box with its tag beside it, packages as dash-dot boundaries, tie-ins as marks with a number in brackets. Converting them left most lines as drawing and made up tags. This release fixes what that showed.

**Equipment drawn as a box.** A plain box with a tag beside it (or inside it) and a line ending on its edge becomes equipment: a box with a connection on each side, its kind not set, so the pipes meeting it are joined to it. Its kind is not guessed from its letters; choose its symbol with Swap Symbol. The relief-path check leaves it alone, and the checks' By rule view counts it as unknown.

**Pipes made from what the drawing shows.** A line ending on a package's dash-dot boundary is a pipe entering the package. A dashed line, where the legend and its layer say nothing, is an electrical signal line; a dash-dot line (a boundary, a centre line) is not a line of the plant.

**Tie-in connections.** Two short bars across a line with a number in brackets beside them ("(5021B)") are a tie-in point of that number, not an orifice plate.

**Off-page arrows joined.** An off-page connector drawn as a long arrow is placed with its connection where the line touching it ends, so the line joins it.

**Nothing made up.** A converted symbol with no tag on the drawing has no tag, instead of the next free number; a sheet with no drawing number in its title block is numbered CNV-nnn, never after one of its tags.

**Measured.** The drawing-reading benchmark gains six cases drawn as plain lines with no blocks (pipes crossing with and without a dot, a tee, a valve drawn over a pipe, a dashed signal between bubbles, tags differing by a zero or a suffix); all 24 cases read without a fault. On real interconnection sheets the tags read went from almost none to most, the pipes made roughly doubled or tripled, and the open ends fell by about a third.

**The roadmap** is now: recognition (this and the next three releases), then CAD first (open as drawn, simple editing), then Create Environment (with Save as Seed), converting step by step, lists as spreadsheets with Excel templates, and an AI Link.

## 0.13.1 — 2026-12-31

A scanned P&ID read as proposals: its bubbles, tags and lines.

**Read the Scan.** Sheets › Read the Scan reads the scan behind a sheet with the scan reader (offline) and proposes what it holds: instrument bubbles (a circle with the letters over the number inside) as instruments with their tags, tags written beside equipment and valves as the symbols their letters suggest, and straight lines as process lines (a dashed line read in pieces as one signal line), each numbered from a line number written along it. Strokes along the frame, shorter than 8 mm, or belonging to a bubble's outline are left out, and so are tags the project has already; the message says how many.

**Reviewed before it goes in.** The proposals come as a list, those to look at first: a word read with low confidence, or a symbol placed at its tag rather than its drawing (a tag beside equipment says what it names, not where its outline is: move the symbol onto it). Untick one to leave it out, type another tag or line number, or choose another symbol; Add puts them all in as one step, and one undo takes them back. Lines' ends are joined to the symbols and lines they meet. If the project changed since the scan was read, nothing is added and you are asked to read it again.

**Where it came from.** Each symbol and line added remembers it was read from the scan: the Inspector's Converted from says how (a bubble with PT over 101, a drawn line with its line number beside it), and Show where outlines the spot on the scan.

A scan can be read wrongly: check the sheet against the picture before issuing it.

## 0.13.0 — 2026-12-31

The scan reader: Python inside the installer, with no internet needed.

**The scan reader.** The installer now carries a Python runtime (embeddable CPython 3.12) with an OCR library and its models, OpenCV and NumPy. It is unpacked once on your computer, the first time a scan is read (a moment, with a progress message), and never downloads anything: it works with no internet. A reinstall or update unpacks it again only when its libraries change. The engine stays in Rust: the reader only finds words, straight strokes and circles in the picture, and the engine checks everything it sends back before using it.

**Read the Scan's Text.** Sheets › Read the Scan's Text reads the words in the scan behind a sheet and keeps them with it, as one undo step. Tags to Place then lists the scan's tags the project lacks (an instrument bubble's letters and number joined), as it does for a PDF page, to place as the symbols their letters suggest. Reading again replaces the words. Words read from a scan can be wrong: check each tag against the picture before placing it.

**The Updates page** says whether the scan reader is ready, with its Python and library versions (Check the scan reader).

**Tested.** A CI job installs the pinned libraries on Python 3.12 and reads a test drawing with sockets taken away, so the models must load from the package; the release build does the same with the very Python it ships. The engine's tests read the reader's recorded answer, and hostile answers (text with separators, positions outside the picture, no size) are cleaned or refused.

The installer is larger than before (the runtime is about 300 MB unpacked).

## 0.12.3 — 2026-12-29

Every check says what it found, and how much it could check.

**By rule.** The Checks panel's By rule view gives every rule one outcome. Pass: it found nothing wrong and could check everything it applies to. Fail: it found problems (how many). Unknown: it found nothing wrong, but some of what it applies to lacks the data to decide, and it says how many and why: a line with no size next to an in-line item (no telling whether a reducer is missing), a measuring instrument with no range or a line with no operating value, a line with a flow whose hydraulics cannot be worked out, a line with no design pressure or temperature against its pipe class. Nothing to check: the project has none of what the rule applies to (no PFD, no off-page connectors), so a rule never passes by having looked at nothing. Off: switched off in Options › Checks. Each rule says what it applies to and how many ("5 of 8 process lines"), and the panel counts how many of all the things the rules apply to could be decided.

**No false "everything passes".** With no problem found but some rules unknown, the Checks panel says so instead of saying every check passes.

**Command line and assistants.** `datum-schema-cli check project.dschema --by-rule` prints each rule's outcome; the assistant tool `run_checks` takes `by_rule: true`.

## 0.12.2 — 2026-12-29

The P&ID checked against the project's other documents.

**Against Documents.** Check › Against Documents… compares the P&ID with a line list, instrument index or equipment list made outside Datum Schema (one or several Excel workbooks, read as File › Import › The project's lists reads them) and with the PFD. Every value is one of four: the same in both, different, missing on one side (a row not on the P&ID, an object not in the list, a value on one side only) or unknown (a placeholder such as HOLD or TBA, a column with no field here, a value that cannot be read, a tag listed twice). Each says where it came from: the worksheet and cell, or the stream and PFD sheet. The differences come first; chips show or hide each kind, typing finds a tag, and a row goes to its symbol or line on the sheet. Nothing in the project changes: it is a review aid, and the engineer decides which document is right.

**With the PFD.** Each P&ID line linked to a stream is compared with it: service, phase, mass and volume flow, operating pressure and temperature, density. Equipment on the PFD but on no P&ID, or the other way round, is listed as missing.

**The review workbook.** Save the Review Workbook writes a Summary (each document and kind, with how many of each outcome) and the Review (every finding with its status, document, cell, tag, field and both values, filtered, the header frozen) to send round. Text from the documents is written as text.

**Command line.** `datum-schema-cli against project.dschema list.xlsx … [--pfd] [--save review.xlsx]` prints what is not the same and saves the workbook.

## 0.12.1 — 2026-12-28

Nothing from an old drawing goes in until it has been reviewed.

**Review before it goes in.** Converting an old P&ID used to put everything on new sheets at once. Now Review the drawing works the conversion out on a copy, changing nothing, and lists every symbol it found with its sheet, tag, symbol and how it was read. Those worth a look come first: no tag, recognised by its shape rather than its block, or a tag read from the text beside it. Untick one to leave it as drawing (it stays on the sheet as the lines it was drawn with), type another tag, or choose another symbol; Back to the blocks goes back to the blocks' choices. Add puts all of it in as one step, and one undo takes it back. If the project changed between the review and Add, nothing is added and you are told to review again.

**Command line and assistants.** `convert old.dxf --review` lists what it finds as JSON, changing nothing; `--decisions file.json` (reject, sym and tag, by each one's key) converts as reviewed. The assistant tool takes review and decisions the same way.

## 0.12.0 — 2026-12-28

Every converted symbol and line remembers where it came from.

**Sources and evidence.** Every old drawing converted is kept in the project as a source: its file name, its kind (DXF, DWG or PDF), its page count and a SHA-256 fingerprint of its content, so the same file read twice is one source. Every symbol and line a conversion makes remembers where it was found: the drawing, the page, the spot on the sheet, how it was found (a block by its name, a shape drawn as lines, a drawn line) and where its tag came from (the block's attribute, the words in its box, the text beside it). A pipe split by a valve keeps the evidence on both pieces. The record is written only by a conversion; changing a symbol later does not change it, deleting one removes it (kept while its sheet is in the bin), and it is saved with the project.

**Show where.** Select a converted symbol or line: the Inspector shows Converted from, and Show where zooms to the spot on the old drawing and outlines it for a moment, to compare what was read with what is drawn.

This is the first step of review before conversion: the next release makes a conversion arrive as proposals to accept, correct or reject.

## 0.11.31 — 2026-12-28

Valves set into the pipes they sit on, and off-page connectors paired only when there is no doubt.

**Valves drawn over a pipe.** A valve or fitting drawn over a pipe that runs on under it (as many CAD drawings are) is set into the pipe when converting: the pipe is split at the valve's two ports, with no bypass left, and both pieces keep the line number. The benchmark has cases for it, a valve over a horizontal pipe and two valves over a vertical one.

**Off-page connectors paired with no guessing.** Converting a set of drawings paired an off-page connector with the first connector on the sheet its words named. Now a pair is made only when each connector is the other's one candidate; when two connectors on the sheet name it back, the one carrying the same line number is taken, else neither, never the nearest. What is left is said in the conversion message (a connector naming no sheet in the project, no connector naming it back, two candidates), and paired connectors whose line numbers disagree are said too.

**Checks say why a connector has no partner.** A converted connector keeps the words it was drawn with (its continuation), and the check for an off-page connector without a partner says why: its words name no sheet in the project, no connector on that sheet names this one back, or several do and it is to be paired by hand.

## 0.11.30 — 2026-12-28

Crossings, tees and junctions read right when converting old drawings.

**Nothing joined on distance alone.** Converting a drawing joined line ends that came within 4 mm of each other, and a line end within 1.5 mm of another line became a branch of it, so a pipe that stopped short of another, or two pipes ending near each other, could come in connected. Now:
- pieces of one line that touch are joined, and a short gap is joined only where another line crosses it (a line broken to show that it crosses);
- a line end joins another line's side only where it touches it (within 0.8 mm, enough for a thick line drawn to the pipe's edge);
- two pipes crossing stay apart unless a junction dot is drawn where they cross; a dot joins them;
- two branches meeting a pipe at one point stay two branches (they were joined into one straight line, which crossed the pipe without joining it);
- line ends left apart that may be meant to join (a short gap no line crosses, an end stopping just short of a line) are counted in the message, to check; Join Ends joins them.

**Junction dots on the drawing.** Where two or more lines branch from a line at one point, a dot is drawn there, on the sheet, printed and in DXF (as a filled donut), so the joint cannot be read as a plain crossing.

**Also found by the benchmark and fixed:**
- A signal input taking two lines (a valve driven by a controller and a trip) joined the two signal sources to each other when converted.
- Heat tracing drawn beside a pipe was read back from DXF as another pipe; flow arrows, signal marks, tracers and junction dots are written on the MARKS layer.
- A vessel with a nozzle added was left out when its DXF was converted back; it is written as the symbol it was made from.
- A closed valve's filled body was found as a second valve on top of its own symbol.

**The benchmark now reads every case right:** symbols, tags, process and signal connections all 100 %, with no false joins (docs/BENCHMARK.md). On a set of real project drawings the conversion gave the same symbols, lines and line numbers as before, and now points out the line ends to check.

## 0.11.29 — 2026-12-28

How well old drawings are read, measured.

**A benchmark of our own.** Every example sheet, and drawings made on purpose to be hard (two pipes crossing, a tee, four pipes at a junction, a valve on a line, a signal line across a pipe, tags that differ only by leading zeros, a unit number or a suffix, line ends that stop just short), is written as DXF, converted back as an old drawing would be, and scored against the sheet it came from: symbols at the right place, tags exactly as written, and which symbols the process and signal lines join. A **false join**, a connection the drawing does not have, is counted on its own: it is the most harmful error. The scores are on docs/BENCHMARK.md and from the command line (`datum-schema-cli benchmark`), and a test fails whenever they change without the page being updated, so reading can only get better on purpose. Only our own drawings are used.

**First scores:** symbols 99 %, tags 100 %, process connections 92 % with 5 false joins, signal connections 100 % with 1 false join. What is still wrong is listed on the page and is the next release's work.

**Fixed, found by the benchmark:** tags with a unit number in front (210-PT-0101) were lost when converting; they are read exactly.

## 0.11.28 — 2026-12-28

Checks that miss less: the last of the fixes from the outside review of 0.11.25.

**Lines:**
- A line with its number typed is still checked for its size and class (the number stands for its sequence and fluid code only); before, a typed number passed the whole check.
- One line number drawn in pieces that do not meet is a warning: its from, to and length would be wrong. Join the pieces, or give each its own number.

**Loose symbols and connectors.** A valve or other in-line item joined to nothing is an error (only one joined side was caught). An off-page connector paired with its partner but with no line on its sheet is an error.

**Control loops.** A controller's measurement and final element must be of its own variable: FT-101 and FV-101 are no longer PIC-101's loop (a multivariable controller, UIC, still takes any). Loops are read with their unit prefix and number as written: 210-PIC-101 is loop 210-101 (it read as loop 210), PT-0101 and PT-101 are two loops, and FT101 reads as FT-101.

**Accepted problems reopen when what they are about changes.** An accepted problem now also remembers the data of the things it is about: change one (a design pressure, a tag, a symbol) and it is open again, marked "Changed: check it again", even when the check's words stay the same. Problems accepted before keep working as they did.

**One list of rules.** The rules shown in Options › Checks, the help and the guide come from the engine's own list, and a test keeps the README's and site's count of rules right.

## 0.11.27 — 2026-12-28

Engineering checks that do not pass too easily, and results that say what they rest on.

**Relief paths.** A safety valve or rupture disc behind a normally or locked closed valve is no longer counted as a vessel's relief path; the warning says that is why. An open vent or a breather counts only for a tank or a vessel designed for at most 0.5 bar g, not for a pressure vessel.

**Relief valve sizing.** A relief valve is sized only from the relieving rate of its relief case: the line's normal flow is no longer used when none is given. A relieving temperature taken from the line is said to be assumed.

**Control valve sizing.** A liquid's own critical pressure can be given (Sizing › Critical pressure) for the FF factor; water's is used otherwise, and said.

**Line hydraulics say what they rest on:**
- A line with no length shows no total drop (it showed 0), and says so.
- A two-phase line is not given a single-phase result: it says it is not calculated.
- A line with a flow but no density, viscosity or a size the pipe table has says what it needs, in the Inspector and as a note in Checks, instead of showing nothing.
- Gas is said to be taken as incompressible, and a drop more than a tenth of the pressure is pointed out; flow between laminar and turbulent is said too.

## 0.11.26 — 2026-12-28

Right numbers and nothing lost: the fixes from an outside review of 0.11.25.

**Gas control valves sized correctly.** A gas control valve's Cv and Kv came out 8.65 times too small: the formula used the constant meant for pressure in bar with pressure in kPa. Fixed, and tested against a hand calculation and against the liquid equation (a gas across a very small pressure drop sizes as the same liquid would). Opening a project with valves sized by an earlier version says so: size its gas valves again and write the new Cv to the datasheet.

**Nothing in a project file is lost:**
- A file is read whole. Before, only the first 200 000 rows of each table were read, so a large project (many data values, or a long history) could open without some of them and lose them when saved. A file longer than Datum Schema can hold is now refused, not opened in part.
- Parts of a file that cannot be read (its settings, title block, symbols, comments, deleted sheets) are named when it opens, instead of quietly reset. A project that opened with parts left out cannot be saved over its own file, only under a new name, so the original stays as it was.
- Save no longer writes over a file another window or person saved after you opened it: it says so, and Save As keeps both. Each window saving uses its own temporary file.
- Recovery copies keep the project's history (before, recovering and saving replaced the file's history), one copy per project, so two windows no longer overwrite each other's. A copy that cannot be written is said.

**Issued revisions are kept:**
- An issued revision can no longer be replaced by issuing the same letter again.
- A deleted sheet keeps its issued revisions in the bin, through saving, and when it is put back.
- A sheet keeps up to 1000 issued revisions, the newest (it kept the first 60).

## 0.11.25 — 2026-12-17

The whole plant in DEXPI, drawn or not yet drawn.

**Objects not yet drawn go into DEXPI.** Equipment, valves and instruments that are in the project but not on a sheet yet (rows of an instrument index or equipment list read from Excel) now go out in the DEXPI 1.3 and 2.0 files, with their class and all their data, and come back as objects not yet drawn. Each goes with the sheet its P&ID field names, else with the first P&ID sheet; never with a PFD or a legend. Wiring, cables and other items that are not part of a P&ID are left out. A DEXPI file from another program with a plant item that has no graphics reads it as an object not yet drawn.

**The P&ID an object is on.** Every plant item has a P&ID field, and reading a list from Excel fills it from the list's P&ID or drawing column.

**Nozzle data on the nozzle.** A nozzle's size, rating and service go out on the nozzle itself in both DEXPI versions (nominal diameter and pressure in DEXPI's own attributes), not on the equipment, and come back on the nozzle.

**Converting old drawings:** a box labelled bearings or seals (a compressor's dry gas seals, a bearing housing) becomes a bearing or seal system, a new symbol; pipes ending on it get nozzles.

**Fixed:** a DEXPI 2.0 file of a sheet with nothing drawn on it had an empty group, which the DEXPI schema does not allow.

## 0.11.24 — 2026-12-16

A whole set of old drawings converted at once.

**A set of drawings at once.** Convert Old P&ID now takes several DXF, DWG or PDF files chosen together. Their blocks are reviewed once for the whole set, and each drawing becomes a sheet of its own, numbered from its title block. The dialog lists the drawings and says which one it is on. A drawing that cannot be read is named and the rest are converted. Off-page connectors are paired across the set by the drawing each names, and the same drawing number on two sheets is pointed out. Undo takes the whole set back.

**Converting old drawings:**
- An orifice plate with its flow element's bubble beside it takes the bubble's FE tag; the bubble becomes the FT of the same number.
- Equipment drawn as a box labelled "GEAR BOX" becomes a gearbox, a new symbol.
- With no label in the title block, the drawing number is the text shaped like one, not a tie-in's or a tag's larger label.

## 0.11.23 — 2026-12-16

The lists a package is handed over with, and DEXPI 2.0 that carries the plant's data.

**The package workbook.** Export › Excel › Package workbook (also on File › Export) writes one workbook with the instrument index, equipment list, line list, tie-in schedule, trip and interlock summary and utility summary. Each worksheet opens with its title, the project, the sheets it comes from, a note, its total and its open items; cells still to be filled (HOLD, TBA, XXXX, blank) are highlighted. The tie-in schedule, trip and interlock summary and utility summary are also lists of their own under Lists.

**DEXPI 2.0 carries the data.** Equipment design conditions and description, sizes, piping classes, fluid codes, insulation and tracing, relief valve set pressures, off-page connector references and the rest now go out in DEXPI 2.0's own attributes, and anything it has no attribute for goes as a note that comes back exactly. Signal and measuring lines keep their kind and both ends (lines ending free, or on another line, included), and pipes come back as many as went out.

**Converting old drawings:**
- An orifice plate drawn as two short bars across a line is recognised.
- A pipe that meets equipment drawn as a box connects to it, with a nozzle there if needed.

**Fixed:**
- Equipment of a class the class library does not have (a blower) was left out of DEXPI: it goes out as equipment.
- The line list showed its insulation columns twice.

## 0.11.22 — 2026-12-16

Old drawings drawn without blocks come in live, and the project's own lists come into the plant.

**Drawings without blocks.** Many P&IDs, block P&IDs above all, draw their symbols as loose lines and outlines. Converting them now finds:
- valves drawn as one crossed outline, with a dome or a stem making them control or on/off valves;
- check valves drawn as a small box with a filled triangle, relief valves as two triangles at a right angle with a spring;
- tie-in and off-page arrows with the words in them, and tie-in boxes with their number;
- equipment drawn as a labelled box: the symbol its words name (an oil cooler, a reservoir, a motor, a filter), sized to the box, with its tag and description.

Tags still to be numbered (PCV-XXXX) are kept as written, and a text that begins with a tag ("PCV-101 (SET 3 barg)") gives its tag.

**What each line carries.** A drawing's own legend (a sample line in each colour and line type with its name) gives each line its service; without one, the layer's name does (lube oil, seal gas, flare, steam, nitrogen…).

**The project's lists from Excel.** File › Import › The project's lists reads an instrument index, equipment list, line list or tie-in schedule made elsewhere. The header row is found under any title rows, each column's meaning is proposed (and can be changed), and every row is matched to the plant by tag, line number or tie-in point. Values come in with their units; a placeholder (HOLD, TBA, XXXX) never replaces a value; rows with nothing drawn are listed and can become objects to place later. Undo takes the whole read back.

**Fixed:** DEXPI kept an instrument's number without its leading zeros (FT-0084 came back as FT-84).

## 0.11.21 — 2026-12-15

DXF and DWG drawings that look right.

**A CAD drawing as it looks.** A DXF or DWG now comes in looking as it does in the CAD program that drew it, checked line for line against an independent renderer:
- Colours from the entity, its layer or its block (the 256-colour index and true colour), line types with their scale, line weights, layers switched off or frozen left out.
- Text placed by its alignment (left, centre, right, middle, top, fitted, aligned), turned, with its width factor; multi-line text wrapped to its width, attached as written, indented lines kept; attributes; accented text from older drawings.
- Patterned hatches as well as filled ones, splines (by control points or fit points), ellipses, wide polylines, dimensions, leaders and multileaders, tables, multilines, block arrays, blocks inside blocks (drawn by block or on layer 0 as their insert says), mirrored blocks, wipeouts, picture frames.
- Binary DXF as well as text DXF.

**Opened on its own sheet.** Convert Old P&ID now offers, for a DXF or DWG: *Drawing with live plant* (the drawing as editable drawing objects on its own layers, with the symbols and pipes it shows converted on top), *Drawing only* (nothing converted yet), or *Lines behind* (as before). A drawing of a paper size (A1, A3, ANSI B, ANSI D, its frame drawn to the paper's edge or inside it) goes on a sheet of that size with its own frame and title block, its drawing number and revision read from it (also from one field such as "DWG NO: … REV: A"). As with PDFs, a line becomes a live pipe only when something shows it is one; the rest stays drawing.

**DWG.** Read from release 12 to 2018 (release 12 is new), with a newer DWG reader. In the app it is read in a separate process: a damaged or huge DWG gives a message and can never close Datum Schema.

**Tested on every build:** test drawings with every feature above, in DXF R12, 2000 and 2018 and binary, are drawn by Datum Schema and by an independent renderer and compared; public sample drawings (DWG release 12 to 2018, text and binary DXF) are read. The files are downloaded by the build, not kept in Datum Schema.

## 0.11.20 — 2026-12-07

DEXPI in both current versions, tested against the DEXPI initiative's own files.

**DEXPI 2.0.** Export a sheet as DEXPI 2.0.1 (DEXPI XML) beside DEXPI 1.3: the plant (equipment with its nozzles and design conditions, line numbers with their pipes, valves and fittings, instruments with their signal and measuring lines and the valves they work) and the drawing (every symbol as a shape where it is on the sheet, turned and mirrored as it is, and each pipe's route). Opening a DEXPI file reads either version. DEXPI 2.0 has no place for a link between two pieces of equipment (a motor's drive line): it is left out,; check it on the sheet after opening.

**DEXPI 1.3 as other programs write it.** Reading the DEXPI association's 35 example P&IDs showed what was wrong, and it is right now:
- Instrument tags were missing (they are written as category, functions and number): they are read, and written the same way, with where the instrument is (control room, local panel, field).
- An equipment's parts (chambers, impellers, tube bundles, column sections) were drawn as vessels of their own: they are part of their equipment, their nozzles its nozzles.
- Pipe tees are where lines branch, not symbols; reducers, swing check valves, off-page connectors, pressure vessels and tubular exchangers are read as what they are.
- A file with the plant alone (no drawing) has its pipes joined to the right nozzles.

**Tested on the official files.** Every build reads all 35 DEXPI 1.3 example P&IDs and the DEXPI 2.0.1 reference P&ID, and checks the DEXPI 2.0 written for every symbol against the DEXPI XML Schema and the DEXPI model. The files are downloaded by the build, not kept in Datum Schema.

**Large projects:** a project of 50 sheets and 5,500 symbols is tested on every build: an edit, the checks, the lists, saving and opening, DEXPI and DXF all take well under a second.

**Fixed:** the venturi tube and the other flow elements added in 0.11.18 now go into a line when dropped on it, as the orifice plate does.

## 0.11.19 — 2026-12-06

More equipment.

**Pumps, compressors and drivers:** gear, screw, reciprocating, diaphragm and hand pumps, a vertical sump pump and an ejector; axial and liquid-ring compressors and a rotary lobe blower; a gas turbine, a turbo-expander, and diesel and gas engines.

**Vessels and tanks:** spherical tanks, tanks with an external or internal floating roof or a dome roof, pressurised storage (a bullet), a fixed-bed reactor, a cyclone, a horizontal filter (coalescer), a scraper trap, a sump, a flare stack, a stack and a tank truck.

**Heat transfer:** shell-and-tube exchangers drawn as their shell and rear head are (floating head; two-pass, split, double split, divided and cross-flow shells), with the full TEMA type (such as AES) in their data; double-pipe and spiral exchangers, a heating coil, a waste heat boiler, a sample cooler, an ambient air vaporiser and a desuperheater.

**Piping:** a static mixer and a loading arm.

**Converting old drawings** recognises these by their usual names; a handwheel drawn on its own is left to the valve under it, and a vertical in-line pump is read as one.

## 0.11.18 — 2026-12-05

The instruments of ISA-5.1.

**Every kind in every place.** A discrete instrument (a circle), a shared display (a circle in a square), a computer function (a hexagon) or programmable logic (a diamond in a square), each field-mounted, in the main control room (one line), on a local panel (two lines) or behind a local panel (two dashed lines). Swap one for another in the Inspector: its tag, data and lines stay. The local-panel instrument is now drawn with two lines, as ISA-5.1 draws it (it had a dashed line).

**Function blocks:** sum, average, difference, multiply, divide, square root, power, characterise, integrate, derivative, high and low select, bias, high and low limit, gain, signal converter, reverse action, on-off and unspecified, each a square naming what it computes, its tag above it.

**Lights, buttons and alarms:** a pilot light, a push button, a start-and-stop push-button station, a warning beacon and a horn.

**Flow elements:** a venturi tube, a flow nozzle, an averaging pitot tube, turbine, positive-displacement, thermal mass, wedge and cone flowmeters, a variable-area flowmeter (rotameter), and a level gauge glass.

**Converting old drawings** recognises these by their usual legend names ("… FUNC ACCESS IN PRIME LOC", "… INACCESS IN AUX LOC", "SUM FUNCT BL", "PILOT LIGHT"…).

## 0.11.17 — 2026-12-05

More valves and piping items, and any valve with any actuator.

**A valve's actuator.** Pick a valve and choose its Actuator in the Inspector: none, a handwheel or a gearbox, or a powered one (diaphragm, single- or double-acting piston, electric motor, solenoid, electro-hydraulic), drawn on its stem following ISA-5.1. Its tag, data and lines stay. A powered valve becomes a control or on-off valve with a signal connection on top. Every body takes every actuator: gate, globe, ball, butterfly, plug, needle, diaphragm, angle, three-way, knife gate, pinch and slide.

**New valves (ISO 10628-2):** angle, four-way, knife gate, pinch, slide, float, stop-check and excess flow valves; a double block and bleed valve; an automatic recirculation valve and a deluge valve.

**New piping items:** a flange pair, an insulating flange, an open spectacle blind (the closed one as before), a union, a removable spool, a quick coupling, a barred tee, a pipe cap, a threaded cap, a pipe plug, a hose connection, a tundish, an injection quill, a corrosion coupon and probe, T-type, duplex and temporary conical strainers, and a silencer.

**Converting old drawings** recognises these by their usual names, and more blocks than before: an angle valve is no longer read as a gate valve, a calculation block ("… FUNCT BL") as a battery limit, or an actuator drawn on its own as a valve.

## 0.11.16 — 2026-12-04

Drafting on the sheet, and a sturdier PDF import.

**Fixed: converting a PDF could close the app on Windows.** Reading and converting a PDF now run with plenty of room, an internal error in the window's quick requests can no longer close the app, and the app keeps more room for its own work. Should it ever close in the middle of reading or converting, the next start notes in crash.log what it was doing, so a report says exactly where.

**Drafting.** A new Drafting tab draws plain objects on a sheet's Drafting layer and changes them, or the drawing objects of a converted page:
- **Draw:** Line, Polyline, Rectangle, Circle, Arc (three points) and Text.
- **Change:** Move, Copy, Rotate, Scale, Mirror (keeping the originals or not) and Offset.
- **Array:** in rows and columns, or round a centre (Polar Array).
- **Cut and Join:** Trim back to the lines that cross, Extend to the next line, Fillet to a corner or a round one.
- **Snaps:** the ends, middles and centres of what is drawn, a circle's quadrants, where lines cross, square on from the point before, anywhere on a line, and the grid, each marked and named as the pointer finds it. F3 turns snapping off and on; F8 keeps lines straight across or up and down.
- **Typed values:** a bar at the top of the sheet says what to click next; type a length, width,height, radius, dx,dy, angle, scale, distance or radius and press Enter. A right click is Enter; Esc stops.
- **Copy and Paste** take drawing objects too; R turns picked drawing objects a quarter and M mirrors them. Undo takes back every step.

## 0.11.15 — 2026-12-04

A converted PDF comes in as it was drawn: nothing guessed, nothing lost.

**Lines become pipes only on evidence.** A line of a PDF page becomes a live pipe only when there is a reason: one of its ends meets a recognised symbol on the axis of its connection, or a line number is written along it, or it carries on from a line that is already a pipe. Everything else (equipment outlines, actuators, boxes, tables, leader lines) stays on the sheet as drawing, exactly as on the page.

**Make Pipe.** Pick drawing lines and press Make Pipe in the Inspector (choose the kind of line first): they become one live line, pieces meeting end to end joined into one, its ends joined to the symbols and lines they touch. Undo takes it back.

**No text lost.** A PDF whose fonts do not say which letter each glyph is (no text map) is now read from the font itself, so its text comes in instead of nothing.

**Also:**
- An instrument bubble with its tag in three lines (letters, number, suffix) keeps the suffix in its tag.
- Pages of one PDF with the same drawing number in their title blocks get the page after it (…/2, …/3), so every sheet is told apart.

## 0.11.14 — 2026-12-04

An old PDF becomes the drawing itself.

**As a drawing, a picture, or both.** Converting a PDF, choose how each page comes in:
- **As a drawing** (the default): every line, arc, text, filled shape and logo of the page becomes a drawing object on the sheet, in the page's own colours, line widths and dashes, with the text at its own size and width. The sheet looks as the page did, and nothing of it is a picture.
- **As a picture behind:** the page faintly behind the sheet, as before.
- **Both:** the drawing, with the picture faintly behind it to compare.

The page's picture is kept either way: tick Show under Old drawing behind to compare. Symbols and pipes Datum Schema recognises are live objects on top, and what they were drawn with is not drawn twice. Tables, notes, the frame, the title block and equipment outlines stay on the sheet as drawing.

**Editable.** Click a drawing object (a thin line near it), or drag a box round several:
- **Change them:** move them by dragging, delete them, Undo takes it back. The Inspector changes their layer, colour and line width, and a text's words and height.
- **Edit text:** double-click a text to change it.
- **Layers:** with nothing picked, the Inspector lists the sheet's drawing layers (Lines, Text, Fills, Pictures) with how many objects each has. Hide one (not printed either), or lock it so it cannot be picked or changed.

Box to Symbol takes the drawing objects in its box too. The page's own frame and title block stand in for the sheet's. Prints and SVG include the drawing; DXF has it on DRAWING-… layers (DXF R12 has no pictures, so logos are left out). The command line converts as a drawing unless told `--as picture` or `--as both`.

**Fixed:** "Fit" on a converted sheet fits the whole sheet; the blank sheet's tip no longer shows for a moment after converting.

## 0.11.13 — 2026-12-03

Fixes from testing on a real drawing set.

- **No tip over the File page.** The blank sheet's tip appears once the blank sheet is in view, not over the File page at start or under a window that is asking something.
- **File › Import.** Every import in one place:
  - **Drawings:** an old P&ID as live sheets, a DEXPI file, an old drawing behind the sheet, a client's legend sheet.
  - **Data:** datasheet values and edited lists from Excel, stream results, review comments.
- **File › Home in rows:** New (Blank, from an old P&ID, from DEXPI), Examples, Learn (user guide, roadmap) and Recent.
- **Sheet tabs that fit.** A long drawing number shows as its end ("…PID-2001"), with the full number and title on hover. When the tabs do not fit they scroll with ‹ › arrows or the mouse wheel. The strip no longer grows a scroll bar or covers the ribbon's group names.
- **Safer Excel reading.** The spreadsheet reader is updated (calamine 0.39) for a published advisory: a crafted .xls, .xlsb or .ods file could crash the import or use up memory.
- **Outlines are not pipes.** When converting, lines that meet only each other end to end in a closed ring (a compressor or motor drawn as lines, a box) are left in the old drawing for Box to Symbol, instead of becoming process lines.

## 0.11.12 — 2026-12-03

Tools to finish a converted sheet.

**How much is converted, and what is left.** A converted PDF page remembers the lines that are not part of the sheet yet. The Inspector shows how much of the page is converted, and Show what is left outlines the rest in orange.

**Box to Symbol** (Sheets › Convert). Drag a box round one thing the old drawing shows that was not converted and choose the symbol it is:
- It is placed in the middle of the box, tagged from the words in it (a tag the project has on the same kind of symbol is the same thing again).
- The lines ending in the box are joined to it, and a line through it is split by it.
- What it was drawn with is no longer counted as left.
- With **And every one drawn the same way**, every place on the converted sheets that shows the same lines, turned or mirrored too, gets the same symbol in one step.

**Join Ends** joins every free line end within the distance you give to a symbol's free connection, another line or another free end. **Remove Stubs** removes short lines with a free end that nothing hangs on.

Each tool is one step that Undo takes back. The command line's `info` shows how much of each converted sheet is done.

## 0.11.11 — 2026-12-03

Old PDF P&IDs understood: their drawn symbols and lines become live ones.

**Symbols drawn as loose lines are recognised** in the way CAD programs print them to PDF:
- **Instrument bubbles** drawn as one path, a path that comes back to its start, or two half circles; numbers written with a space ("1501 A") read as 1501A.
- **Shared displays** whose square is four separate lines.
- **Valves** drawn as two end caps with the lines between them crossing, also in a box with the lines broken where its balls sit (a double block valve): ball and gate valves, and control valves only when the top of the stem is a wide actuator (a small handle is a hand valve's).
- **Interlocks**: a diamond round its tag, on its own or one of a lattice of shared edges.
- **Off-page connectors**: a long box with a pointed end. Connectors on pages converted together are **paired** when each one's label names the other's drawing.

**A tag drawn again is the same thing.** An interlock shown in a lattice and on its own, or a valve shown on two sheets, becomes another view of the one object, not a clash.

**The lines are tidied before they are read.**
- Dashes drawn as many short strokes become one signal line.
- A pipe's hop over another is made straight, so the pipe is one line.
- Cloud scallops, small marks, electrical tracing (a thin line with an E in its gaps), the lines of tables, boxed notes, function blocks and the title block, and the page's frame are no longer taken for pipes. A box with a symbol on it (a bypass round a valve's tag) stays.
- A revision mark ("C2" in its triangle) is no longer taken for a tag, nor a piping class for an equipment tag.

**The page's own frame.** A PDF page of A3, A1, ANSI B or ANSI D goes on a sheet of that size at full size; its frame and title block stand in for the sheet's while it is shown and printed (Inspector › Its own frame and title block: the sheet's frame is not drawn over it while it is shown and printed). Hide the old drawing or untick it and the sheet's frame comes back.

**Test data** uses only made-up numbers and names.

## 0.11.10 — 2026-12-03

Old PDF P&IDs open: every page, complete, fast.

**Every page, each on its own sheet.** Convert Old P&ID shows a PDF's pages with their pictures and what each title block says (drawing number, revision, title). Tick the pages you want (all, at first): each becomes a sheet of its own, numbered, titled and revised from its title block. One Undo takes the whole set back. A new project's untouched blank sheet is not kept beside them.

**Nothing of the page is lost.** Behind each new sheet is the page itself, drawn by the new PDF reader: every line, word, font, logo and stamp. Its words stay readable for Tags to Place. A PDF put behind a sheet (Old Drawing) shows its first page the same way.

**Fast, and the window keeps working.** A four-page A1 set that took minutes now converts in a second or two. Conversion runs in the background with "page 2 of 4" and a Cancel that stops it with nothing changed. After converting, the first new sheet is shown fitted, and the drawer is left as it was.

**Better reading of the text.** Words that a PDF shows in pieces are read whole ("DRAW" + "ING NUMBER:"), so more line numbers and the title block are found. The title block's own drawing number is chosen over a contractor's number or the reference-drawings table.

**Command line.** `convert old.pdf` lists the pages with their numbers, revisions and titles; `--save` converts every page, or the ones in `--pages 1,3`.

**Fixed:** after Convert Old P&ID the sheet tab changed but the drawing still showed the previous sheet; converting from File › New left the File page in front.

## 0.11.9 — 2026-11-29

Calm and clear: nothing moves or opens unless you ask, and every button says what it does.

**Nothing jumps.**
- **The Selection tab is always there**, at the end of the ribbon's tabs, always called Selection; with nothing picked it says what it is for. It no longer appears and disappears, changes colour and name, glows, or switches the ribbon back to another tab.
- **The quick bar comes after a click on the sheet**, not after a pick from a list or Find, and stays while you use it.
- **A double-click on a ribbon tab no longer folds the ribbon** (it surprised more than it helped); Ctrl+F1 and ⌃ still do.

**Nothing opens on its own.** The drawer under the drawing starts folded every time and when you open another project; it opens by itself only when a project opens with errors (and the error count turns red). With nothing to report it takes one line, not its whole height. A blank sheet's tip is a short message that goes at your first action, not a card over the sheet.

**Messages where you look.** They appear for a moment at the bottom centre, over the status bar. A window that needs something (Accept needs a reason, Find needs words, a new symbol needs a name) says so by the field and keeps its button greyed until it has it, instead of a message from the corner.

**A ribbon you can read.**
- **Lists** has four large buttons (Line list, Equipment, Instruments, Valves, each with its own icon) and the rest in labelled groups: Process, Instruments, Records, Reports.
- **No button ever loses its words:** on a narrow window a group that does not fit becomes one button with its name and ▾ that opens its commands.
- **The theme moved to View**, so the title bar has room.

**On the drawing.**
- **A line number shows only what is known**: "1001", not "?-?-1001-?", until its size, fluid and class are given.
- **A motor's drive to its machine is not a pipeline**: no line number, no hydraulics, not in the line list.
- **An instrument on a vessel no longer shows the vessel's size as its line size** on its datasheet.

**Fixed:** the drawer could stretch to a third of the window when a list had been shown in it; the ribbon showed over the File page.

## 0.11.8 — 2026-11-28

Speed and keyboard, and a fix to the safety check.

**Fixed: a tank was asked for a vessel's protections.** The safety check (27) took the furthest class's row instead of the nearest: a tank (a kind of vessel) was asked for pressure switches and a relief valve as well as its own level switches. It now takes its own row (Tank: LSH, LSL). Check your accepted rule-27 notes on tanks and columns: some will have changed.

**Faster checks on big projects.** The safety check finds each piece of equipment's lines, each object's drawings and each controller's transmitter by index, not by searching the whole project: 2,640 symbols checked in 16 ms instead of 55.

**Windows keep the keyboard.** A window says what it is to a screen reader, Tab and Shift+Tab go round its own fields, Esc closes only the top one, and closing it gives the keyboard back to where it was (the drawing, so R, M and Del work at once).

## 0.11.7 — 2026-11-28

The symbol editor, rebuilt on Datum Mesh's way of sketching.

**In a tab of its own.** Libraries › New symbol (or a symbol's Drawing…) opens the editor as a tab beside the sheets, with the whole window to draw in; clicking it again goes to the same tab, and closing it goes back to the Libraries tab. File › Libraries opens that tab too when a project is open.

**It shows you how to draw.**
- A bar over the drawing says what the tool wants next ("Click the next point, or type its length…").
- **Guides:** a line near level or upright is held there, with a dashed guide and an **H** or **V** (Shift forces it); a point lined up with an end, a centre or a corner is held in line with it, with a dashed guide from it.
- **Sizes as you draw:** the length and angle (a rectangle's width and height, a circle's diameter) show by the pointer. Type them instead: start typing a number, **Tab** to the next box, **Enter** places it.
- Lines keep going point after point until a double-click, Enter or a right-click; a shape closes on its first corner.

**Pick, move and change:** a box picks several shapes (Shift adds), drag to move them, **Copy** (Ctrl+D), **Mirror** and **Turn** a quarter (the picked shapes, or the whole drawing with none picked), Delete. The wheel zooms, the middle button pans, **Fit** shows it all; a 5 mm grid over the 1 mm grid.

**Text without a pop-up:** click where it goes, type it and its height in the boxes under the drawing.

**Fixed:** opening a project shows its drawing, closing the tabs of the project before (its datasheets, symbols being drawn); the Lists and Libraries tabs stay.

## 0.11.6 — 2026-11-28

Drawing feel: you see where a line will go before you click, and you can always get back.

**The target named before a line joins it.** While a line is drawn, a label by the pointer says what the click will join: a symbol's point ("P-101B · suction"), another line ("Joins 3"-P-1003-A1A (a tee)") with a ring where the tee goes, or "Free end". Esc drops the line and records nothing.

**Recently placed.** The Symbols tree starts with the symbols you placed last (instrument presets keep their letters), so the next valve is one click away. Shift+click the sheet places several.

**What an edit changes.** The Inspector starts with the tag and where it is drawn, and says what an edit changes: its tag and data belong to the plant object (on every sheet it is drawn), its place, turn and size to this drawing only.

**Locate and Back.** A jump from a list, a check, Find or an off-page connector can be undone: **← Back** by the zoom buttons (or **Alt+←**) returns to the sheet, the view and the selection you had. Up to 30 jumps are kept.

**A tag drawn more than once.** Clicking its row again goes to the next place it is drawn ("P-101A is drawn 2 times: this is 2 of 2").

## 0.11.5 — 2026-11-28

The workspace: what you can do with a symbol or a line is where you look, and the tables share one drawer.

**The Selection tab and the quick bar.** Pick something and a coloured tab appears on the ribbon, named for it: **Symbol tools › Symbol** (amber) or **Line tools › Line** (green). It glows for a moment the first time, and holds everything for what is picked: Rotate, Mirror, Turn round, Duplicate, Copy, Delete, Properties, its Datasheet and Loop diagram, Show in the list, size, line type, Reverse flow, Straighten, the whole line number, Go to partner, arrangements and assemblies. A **quick bar** by the selection holds the common ones (Rotate, Mirror, Turn round, Reverse flow, Duplicate, Properties, Datasheet, Delete; ⋯ opens the tab); it keeps out of the way while you drag or draw. **View › Selection** switches the quick bar off, or the Inspector opening on a pick. Let go of the selection and the ribbon goes back to the tab you were on.

**One drawer under the drawing.** The checks, the to-do list, comments, the lists, messages and the log share one row of tabs and one table, so only one bar sits under the drawing. **⧉ Lists in a tab** moves the lists, all of them, to a **Lists** tab over the sheet for the paperwork; it stays (with the next project too) until you close it, Documents › Lists opens any list in it, and **↓ Under the drawing** puts them back.

**The rail's tools behave alike:** Checks and Lists open their place and close it again; **Libraries opens as a tab** beside the sheets (click again to go back to the drawing).

**The status line says what the pointer does** and the keys for it ("Placing Gate valve: click the sheet (Shift+click keeps placing) · Esc stops", "R rotate · M mirror · Ctrl+D duplicate · Del delete").

**Placing keeps the Symbols panel** by rule, not by timing: only your own picks open the Inspector.

## 0.11.4 — 2026-11-28

Fixes and fit: the window on a laptop screen, and the problems found after 0.11.3.

**Room on a laptop screen.** On a short window (under 760 px, a laptop at 125 or 150 % scaling) the ribbon folds to its tabs: click a tab to show it over the drawing; it folds again when you run a command or click elsewhere. **Ctrl+F1** (or **⌃** at the end of the tabs) keeps it open or folded, on any screen. At 1280 × 640 the drawing has 451 px of height where it had under 300. The rail, the File page and dialogs tighten up on short windows so nothing is cut off; the File page's side lists its commands in rows.

**The Checks pane stays folded** unless a project opens with errors; notes alone no longer take a fifth of the screen. The status bar keeps the counts; click them to open it. It remembers whether you left it open.

**Fixed:**
- **Libraries › New symbol did nothing** for anyone who had chosen "open big windows as tabs" in 0.11.2: the editor opened in a tab hidden behind the File page, one more each click. That choice is gone (its menu went in 0.11.3), and any tab that opens now closes the File page.
- **The File page's icons are white again** on its colour (the ribbon and the rail keep their colours).
- **A panel keeps its place:** Symbols keeps its search, and Plant and Documents their open branches and scroll, while another panel is shown.

## 0.11.3 — 2026-11-28

Easier to work with: one panel at a time on the left, the drawing and its lists together for the review, datasheets one after another for the paperwork, colours your way, and a better symbol editor.

**One rail on the left.** A rail of icons down the left edge opens one panel beside it: **Symbols** (the symbols tree), **Plant**, **Inspector** and **Documents**. Nothing sits on the right any more, so the sheet has the room. Click an icon again to fold its panel away; drag the panel's edge to widen it. Pick something on the sheet and the Inspector opens with its data; click an empty part of the sheet and the panel you had comes back (placing symbols keeps the Symbols panel open). Below, the rail's tools: Checks, Lists, Libraries and Find.

**Reviewing the drawing against its lists, in one tab.** The lists sit under the drawing, in the drawing's own tab: click a row and its symbol is picked on the drawing (and the Inspector shows it); pick a symbol and its row lights up. Drag the divider to share the room.

**Working through the paperwork, tab by tab.**
- **⧉ Own tab** moves a list to a tab of its own over the sheet, full size; **Show under the drawing** puts it back.
- **Datasheets open as a tab**: **‹ ›** step to the previous and next datasheet by tag ("4 of 17"), with Issue, Go to the symbol and Print at hand.
- **Documents** on the rail lists every sheet, list and datasheet, with the one open marked; the sheet tabs are over the sheet.

**A slim bottom pane** keeps Checks, To do and Comments, and two new ones: **Messages** (everything Datum Schema told you, newest first) and **Log** (every change to the project with who and when; click one to go to it).

**Colours your way** (View › Colours): the drawing **in colour** (process lines dark blue, utilities green, signals violet, pneumatic teal, data orange; equipment brown, valves red, fittings teal, instruments violet), **in greys**, or **black and white**, chosen separately for the screen and for print. What the drawing is doing as you work (the line being drawn, the selection, open ends and problems) keeps its own colours on the screen and is never printed.

**The symbol editor, rebuilt** on the way Datum Mesh sketches: drawn black on white; lines, shapes, filled shapes, dashed lines, rectangles, circles, **arcs**, dots and text; points **snap to the ends, midpoints, centres, quadrants and crossings** of what is drawn (a green square names the snap), else to a 0.5 mm grid; **Shift** keeps a line level or upright; **Select** picks a shape to move or delete; Undo (Ctrl+Z). A copy of any symbol comes in as shapes you can change.

**Colourful icons** across the ribbon and the rail, in the family's style.

## 0.11.2 — 2026-11-27

Your own symbols and codes, DWG drawings, and a workspace you arrange.

**A workspace you arrange.**
- **The Symbols panel is a tree**: branches that fold (Vessels, Rotating equipment, Manual valves…), one row per symbol, a filter that opens the branches holding a match; libraries and assemblies are branches of the same tree. Plant is its other tab.
- **The left panel folds** to a strip (« and »), and is widened or narrowed by its edge; it stays as you left it.
- **The Inspector** stays docked at the side, **floats** as a window over the sheet (moved by its title, resized by its corner), or **folds** to a strip.
- **The bottom tabs never spill**: those that do not fit are under More.
- **Lists and big windows open where you want them**: ⧉ opens a list, a datasheet, a loop diagram or any big window as a **tab beside the sheets**, full size; the ⋯ menu makes that the way they always open, or keeps them in the panel below and over the sheet.

**Symbols of your own.**
- **Libraries named as you like**, renamed at any time (the drawings that use them are untouched).
- **Kept where you choose**, by tick boxes: **This project** (inside the project file: a client's legend for one job travels with it), **All my projects** (on this computer), or both; and **Shown in the Symbols panel** for the libraries a project uses.
- **The symbol editor**: draw a symbol on a millimetre grid (lines, shapes, filled shapes, dashed lines, rectangles, circles, dots, text), or start from a copy of any symbol; place its connection points.
- **New kinds of object**: a symbol that is nothing of ours says what kind of object it is (equipment, a valve, an instrument… from the class library), its category and its tag prefix, so it has the right data and appears in the right lists.
- **Legends from DXF, DWG or PDF**, including legends with no blocks: each group of shapes drawn together, with its description beside it, becomes a symbol.

**Abbreviations and codes** (File › Libraries): a company's or client's fluid and service codes, pipe classes, insulation codes, equipment tag prefixes and instrument letters.
- **Read from the tables on their legend sheet** (DXF, DWG or PDF, tables side by side too, the kind from each table's heading) or **from Excel or CSV**; checked and corrected in a table; saved as CSV to edit in Excel.
- Named as you like, kept in this project, on this computer, or both.
- **Check 28**: a code on the drawing that the project's list does not have. The Inspector suggests the codes as you type a line's fluid, class or insulation, and **the legend sheet lists the codes the drawing uses** with their meanings (and now the library symbols it uses too).

**DWG drawings** are read wherever DXF is: Convert Old P&ID, Old Drawing, legends and code tables, and the command line and assistant's convert. DWG from release 13 on (2000 to 2018 tested); older ones are asked for as DXF.

## 0.11.1 — 2026-11-27

Old PDF P&IDs, and help tracing scanned ones.

**Convert an old PDF P&ID** (Sheets › Convert Old P&ID, or File › New › From an old P&ID). A P&ID printed to PDF from a CAD program converts the way a DXF does: its lines, curves and text are read from the first page, and a dashed line becomes a signal line, a thin one a minor line.

**Symbols drawn as loose lines are recognised by their shape**, in a PDF and in a DXF whose blocks were exploded:
- **Instrument bubbles**: a circle with its letters and number inside, tagged from them (FIC over 101 is FIC-101); in a square a shared display, with a line across a control-room instrument.
- **Valves drawn as a bow tie**: a gate valve; with a dot a globe valve, with a circle a ball valve, with a stem and an actuator a control valve, turned the way the drawing has it.
- **Pumps**: a circle beside a tag starting with P.

They are listed in the review as "a drawn shape", and can be changed or left out like any block.

**Scans behind a sheet.** Sheets › Old Drawing now takes a PDF, or a scanned drawing as a PNG or JPEG picture, fitted to the drawing area to trace over.

**Tags to Place** (Sheets › Background, or the Inspector under the old drawing): the tags in the old drawing behind a sheet that the project lacks, an instrument bubble's letters and number joined, each with the symbol its letters suggest. Place puts one where the drawing has it, Place all every one, in one undoable step.

The command line (`datum-schema-cli convert old.pdf --save new.dschema`) and an AI assistant (the `convert_dxf` tool) convert PDFs too.

## 0.11.0 — 2026-11-21

Old P&IDs turned into live sheets.

**Convert an old DXF P&ID** (Sheets › Convert Old P&ID, or File › New › From an old DXF P&ID). Choose a P&ID drawn in a CAD program and saved as DXF:
- **Review first.** Every block in the drawing is listed with how many there are, a tag one of them carries, and the symbol it becomes: from a symbol library that names the block, else from the block's name ("VLV-GATE" a gate valve). Choose another symbol, or Leave out, for any block.
- **Symbols where they were**, with their turn and mirror, and their **tags** from the blocks' attributes (letters and number joined, as on instrument bubbles) or the nearest tag-like text.
- **Lines** traced from the drawing: their kind from their layer (process, utility, signal, pneumatic…), their corners kept, pieces cut by a crossing's gap joined again, each end joined to the nearest nozzle of a symbol or onto another line as a branch, and valves drawn over a line set into it.
- **Line numbers** read from the text beside each line and shared by its pieces across valves.
- **The old drawing stays behind** the new sheet, faintly, to compare; hide it in the Inspector when done.

The report says how many symbols, tags, lines and line numbers were read, how many line ends were left open, which blocks were left out, and which tags were already used in the project. The Checks panel then lists what is left to finish. Undo takes the whole conversion back.

The command line converts too (`datum-schema-cli convert old.dxf --save new.dschema`, `--map BLOCK=symbol` to choose), and so can an AI assistant (the `convert_dxf` tool).

## 0.10.3 — 2026-11-21

Virtual instruments, and an export for the control system.

**Virtual instruments.** An instrument can be in its loop, the instrument index, the loop diagram, the I/O list, the alarms list and its datasheet without being drawn: a function in the control system, an alarm or trip block, a calculated tag. Add one with **Instruments › Virtual Instrument** (its tag, kind, function and set points), or select an instrument bubble with no lines on it and choose **Make it virtual**. It is not drawn, printed or written to DXF or DEXPI; the instrument index marks it "(virtual)", Find knows "virtual instruments", and the Inspector's **Draw it here** puts it on the sheet when you want it there. Older versions of Datum Schema open the file and simply draw it.

**For the control-system team.** **Instruments › Export for the DCS** (or File › Export) writes one workbook read from the drawing:
- the **I/O list**: each input and output with its tag, description, I/O type, signal, range, fail position, system, channel, junction box, cable, loop and P&ID;
- the **instrument tag list**, drawn and virtual;
- the **alarms and trips** read from each instrument's set points ("SP 50 %, LAH 80 %, LAHH 90 %"), each marked alarm, trip, switch or set point;
- the **I/O summary** per system, with 20 % spare.

The I/O list and Alarms and trips are also lists under the drawing (Instruments › I/O List, Alarms and Trips), and the command line writes the workbook with `export plant.dschema dcs.xlsx --list control-system`.

## 0.10.2 — 2026-11-21

Find anything, and problems accepted with a reason.

**Find anything (Ctrl+F, or Home › Find).** Type a plain query; the results open as a list you can click, print and export:
- what to look at: pumps, control valves, check valves, gate valves (any symbol's name), lines, instruments, transmitters, controllers, equipment, or a tag pattern like FT-1*;
- conditions joined by "and": missing or present data ("without a range", "with service"), comparisons with units ("velocity above 3 m/s", "design pressure > 10 bar", "size < 2"), the drawing ("without a bypass", "without isolation", "without a check valve", "not drawn", "on PID-100", "in Area 1", "with errors", "failing rule 8", "fail open", "normally closed"), or "quoted text".

The list's title says what was understood, and any word not understood is listed rather than guessed. The same query works from the command line (`datum-schema-cli find`) and for an AI assistant (the `find` tool).

**A problem accepted with a reason.** In the Checks panel, Fix ▾ › **Accept it, with a reason…** marks a problem as acceptable here (a tank that vents to atmosphere needs no high-pressure trip). It stays listed as accepted, is no longer counted, and keeps the reason, your name and the date. If the drawing changes what the check says, it is open again. The **Accepted** list is the audit record, showing whether each acceptance still applies; the handover package's open checks carry the reasons. The command line and an assistant accept and reopen problems through the same operations.

**Fixed:** the HAZOP group's New Node button had no icon.

## 0.10.1 — 2026-11-21

An AI assistant on your own computer.

**`datum-schema-cli mcp`** is a Model Context Protocol server: an AI assistant that speaks the protocol, running on your computer, can work on a project with you. It can:
- open a project or a DEXPI P&ID, or start one from an example;
- read a sheet's symbols and lines with what each line connects to, any object's data (in your units, and raw in SI), the open checks with the fixes offered, and any list;
- plan an isolation;
- change the project only through the same named operations the window uses (place symbols, draw lines, set data and tags, apply a check's fix, place a control loop, make HAZOP nodes and test packs…), one at a time, each undoable, a failed one changing nothing;
- save the project, or export it (DXF, DEXPI, the web page, the handover package).

Nothing is written unless the assistant saves, and then only a project or export file type. Datum Schema itself still calls no AI service and sends nothing anywhere: the assistant is yours, and what it sends is up to it and you.

## 0.10.0 — 2026-11-21

The command line.

**`datum-schema-cli`**, on the Releases page beside the installer, works with projects without the window, for scripts and batch work:
- `info`: sheets, tags, line numbers and the checks; `check`: every open check with the ids it is about; `objects`: every symbol and line with its id, sheet and tag; `list`: any list, as a table or CSV.
- `ops`: the named operations, each with what it does and an example. `apply` changes a project through them (several at once, `--op` each) and saves to the file named by `--save`; a failed operation saves nothing.
- `export`: by the file's extension: the project (.dschema), DXF, DEXPI (.xml), the web page (.html), the handover package (.zip), the project as JSON, and any list in Excel or CSV (`--list`). `--sheet` chooses the sheet.
- `new`: a new project or one of the examples; `symbols`, `lists` and `examples` list what they can be.

The window, the command line and, next, an AI assistant change a project through the same named operations. The command line runs on your computer, makes no network call, and writes only the file you name.

**Fixed:** a nozzle added to a piece of equipment made a symbol named only by the equipment's id, so two projects open in one process (the examples in a test run, or the command line) could overwrite each other's nozzles. Each new nozzle symbol now has a name of its own; projects saved before keep theirs.

## 0.9.4 — 2026-11-21

The handover package.

**Everything handed over, in one zip file.** File › Export › **Handover package** (or Sheets › Handover) first shows what the package holds and what is worth fixing before handing over, then saves it:
- **Tables in the shape of the CFIHOS handover specification**, as CSV with a header row:
  - every tag (equipment, valves, instruments and line numbers) with its class, discipline, plant breakdown and status (drawn or registered);
  - each tag's data, one value per row, with its unit in its own column;
  - the classes used, with their parents, and the plant breakdown;
  - the documents (sheets, issued datasheets, test packs, the HAZOP worksheet) with revision and status, and which tags each document shows.
- **Each P&ID in DEXPI**, the **plant as one web page**, the **lists, test packs, HAZOP worksheet and datasheets in Excel**, the **checks still open**, and a **README** that says what each file is and what was still open.

**What to fix first** is listed before saving: tags with no description, classes the library does not know, open errors and warnings, required data missing, sheets still Draft, open HAZOP recommendations, test packs not accepted. A valve or fitting with no service is described by its type and line ("Gate valve on 4"-P-1001-A1A").

The package is read from the drawing when it is made; the project does not change. Text a spreadsheet would run as a formula is made safe, and file names inside the package are made safe from any project or sheet name.

## 0.9.3 — 2026-11-18

Pressure test packs.

**Packs made from the drawing.** **Check › Test Packs › Make test packs** groups the line numbers into test packs (TP-001, TP-002…): line numbers of the same pipe class and test pressure that meet, at a branch or through a valve, fitting or in-line instrument, are one pack. A line's test pressure is its own Test P, else 1.5 times its design pressure for a hydrostatic test (1.1 times for a pneumatic one). Line numbers already in a pack are kept, so making packs again adds only new lines; those with no pressure are listed as left out.

**What each pack needs.** For each pack Datum Schema lists:
- its line numbers, with their test pressure, length and fill volume;
- its **test limits**: equipment nozzles to blind, valves to close at its edge, branches to other packs, battery limits and off-page connectors;
- what is **inside** and must be opened (valves; normally closed ones opened and closed again after), removed (check valve discs, control valves and in-line instruments for a spool, strainer elements, relief devices) or isolated (instruments at their root valves);
- its **vents and drains**, and what to resolve before the test: no vent, no drain, an open end, lines of different test pressures.

Each pack has a medium, a status (Planned, Ready, Tested, Accepted), a date and a witness. **Show on the sheet** selects its lines; **Print this pack** prints the pack's own sheet with the title block. The **Test packs** list gathers them all (print, Excel, CSV), and the packs can be marked on the sheets, in print and in DXF.

**The worked-up example** has a test pressure on its drain lines and a new high-point vent on the pump discharge, so its packs show a vent, drains and limits.

The packs are a planning aid read from the drawing: the test pressure, medium and procedure are the engineer's to set under the piping code.

## 0.9.2 — 2026-11-18

HAZOP support.

**Nodes on the P&ID.** Select the symbols and lines of a part of the plant and choose **Check › New Node**: the node is outlined on the sheet with its number and name (N1 Duty pump P-101A), and the outline prints, goes to DXF on a HAZOP layer, and shows on the web page.

**A worksheet for each node.** **Check › HAZOP Study** holds the study's title, date and team, and for each node its design intent and worksheet: parameter, guideword, deviation, causes, consequences, safeguards, severity and likelihood, recommendation, who acts on it, and its status (Open or Closed).

**Suggested from the drawing.** **Suggest from the drawing** adds the usual deviations: no, less, more and reverse flow; more and less pressure; temperature where the node heats or cools; level where it has a vessel; contamination; isolation and draining for maintenance. Each comes with:
- the **causes** the drawing shows: its pumps stopping, its valves closed in error, its strainers blocked, its control valves failing as their fail position says;
- the **safeguards** it shows: relief devices and relief paths, check valves, the alarms and trips on its lines and equipment (by their letters or a transmitter's setpoints), a standby pump, and the valves and drains the isolation planner finds; "None shown on the drawing" where there are none.

Suggested rows are marked (in italics) until the team confirms or edits them; the consequences, risk and recommendations are the team's.

**Tags follow.** A tag written in the worksheet follows its renaming (P-101A renamed P-111A everywhere); a deleted symbol leaves its node.

**Lists.** The **HAZOP worksheet** and **HAZOP recommendations** lists print with the title block and export to Excel and CSV; open recommendations are flagged.

The study is an aid kept with the drawing: the HAZOP and its findings are the team's.

## 0.9.1 — 2026-11-12

The plant as a web page, and two new examples.

**One web page anyone can open.** File › Export › **Web page** (or Sheets › Web Page) saves the whole project as one HTML file that opens in any web browser, with nothing to install: for operators, the client, a contractor or a reviewer who reads the P&IDs but does not draw them. It works offline and can be emailed or put on a shared drive.
- Every sheet, drawn as it prints; drag to pan, scroll or pinch to zoom.
- Click a symbol or a line: its tag, class and data in the project's units, and every symbol of the same object highlighted.
- Find a tag or line number: the page goes to it on whichever sheet it is.
- Off-page connectors lead to the other sheet.
- The line list, stream list, equipment list, instrument index and valve list as tables; a row leads to the drawing.

The page is read-only, a snapshot of the project when it was saved; it fetches nothing and shows any text in the project as text.

**Two new examples** (File › New):
- **Pump transfer, worked up**: the pump transfer taken further. It is drawn with the second set of symbols, has a nozzle added to V-101 with its data, a normally closed drain on each pump's suction (select P-101A, Check › Plan Isolation: two valves to close, the drain to open, nothing left to decide), normal and maximum process cases, duty and standby pumps in the load list, a future pump in the tag register, and the sheet issued for approval.
- **Crude preheat, PFD and P&ID**: the crude preheat PFD developed into its first P&ID and kept in step with it, with what the first P&ID leaves to do done as an engineer would: small lines sized, E-301's relief path, the level loop's control valve, viscosities and lengths added, and lines too fast for their limits made one size up from the Checks panel. Open the Sheet Manager to see both sheets.

Both open with 0 errors and 0 warnings; the second keeps a few notes (insulation, the safety analysis, an unisolated control valve) to show what the checks ask for next.

## 0.9.0 — 2026-11-12

The isolation planner.

**What to close, blind and open.** Select a piece of equipment, a valve or a line (Shift adds more) and choose **Check › Plan Isolation**. Datum Schema follows the process lines outwards through fittings, in-line instruments, check valves and off-page pairs until valves or blinds stop them, and lists:
- the **boundary**: valves to close and lock (or confirm closed, when their Position is NC or LC), spectacle blinds to swing to closed and spacers to replace with a blind for positive isolation;
- the **vents and drains** inside: valves whose far side goes nowhere, opened to depressurise and drain the section;
- **relief devices** on the section, to keep in service or isolate under the site's procedure;
- the **order of work**, and the hand-back in reverse.

**What to decide before work** is said plainly: an open end, another piece of equipment reached with no valve or blind between, a control valve on the boundary, no vent or drain inside. **Show on the sheet** selects everything inside and the isolation points; **Copy** puts the plan on the clipboard for a spreadsheet or a permit.

The planner is an aid read from the drawing: the isolation, its method and its sign-off remain the site's procedure.

CI: the system-library install now retries when the package mirrors fail, instead of failing the check after an hour.

## 0.8.3 — 2026-11-11

The sheet manager.

**Every sheet in one table.** Sheets › **Sheet Manager** lists each sheet with its number, title, kind (P&ID, PFD or legend), size, revision, last issued revision, how many symbols and lines it holds, and its errors and warnings. Click a number to go to the sheet; ↑ and ↓ change the order.

**A status for each sheet**: Draft, For review, Issued for approval, Issued for construction or As-built, kept with the sheet.

**Print a chosen set.** Tick the sheets and **Print the ticked sheets**: the print page opens with just those.

**Deleted sheets come back.** A deleted sheet waits in the manager's bin with its symbols, lines, notes and the objects only it held; **Restore** puts it back where it was. If one of its tags has been used again since, rename that first. The last 20 deleted sheets are kept in the project file; **Empty the bin** forgets them.

## 0.8.2 — 2026-11-11

A second set of drawings.

**Datum Schema, second set.** A second set of symbol drawings is built in, our own like the first: gate and globe valves with a handwheel, ball and butterfly valves drawn as circles, a boxed check valve, a plug valve with its plug, a control valve with a box actuator, shell-and-tube exchangers with a zigzag tube and a centrifugal pump with an arrow. Choose it for a project in **File › Options › Drawing standard**; every other symbol keeps its first-set drawing.

Each drawing in the second set has the same size and the same connection points as the first, so a project drawn with it keeps every line where it was, and its checks, lists and data are the same. Switching back gives the first set exactly. A project keeps a copy of the drawings it uses, and DXF export writes them as blocks of their own.

## 0.8.1 — 2026-11-11

Symbols swapped, and spares.

**Swap a symbol, keep everything else.** In the Inspector, **Symbol** lists the other symbols of the same kind: a gate valve becomes a ball valve, one pump another, a field transmitter a panel one. The tag, the data and the lines stay: each line moves to the new symbol's nozzle of the same name, else the nearest of the same kind. The object's class follows when it was the old symbol's own. A swap that would leave a line with nowhere to go says which and changes nothing; Undo takes a swap back.

**Add a spare.** For a piece of equipment, **Add a spare** places a copy beside it with the same data and the next suffix: P-101 becomes P-101A and the spare P-101B; P-101A gives P-101B, or the next free letter. Copies and duplicates of a suffixed tag take the next free letter too. Set the spare's Operation to Standby so the load list counts one of the pair.

## 0.8.0 — 2026-11-11

Nozzles you add.

**Nozzles on equipment.** A piece of equipment's symbol comes with nozzles; now you add as many more as it needs, anywhere on its outline. Select the equipment, choose **Add a nozzle** in the Inspector's new **Nozzles** section, and click on its outline: the nozzle takes the nearest side and faces out (Shift adds more). Added nozzles are named N1, N2…; lines join them like any other.

**Their data.** Every nozzle, the symbol's own and the added ones, has a size, a rating and a service, typed in the Inspector and shown on the equipment's datasheet beside the nozzle's line and its conditions. An added nozzle with no line on it can be removed.

The equipment stays the same kind of equipment: its class, checks, lists, arrangements and datasheet are unchanged, and the project file keeps its nozzles (up to 60 per symbol).

## 0.7.5 — 2026-11-04

The electrical load list and data completeness.

**Lists › Loads.** Every piece of equipment that draws electrical power (pumps, compressors, fans, motors, agitators, electric heaters, air coolers) with its driver, rated power, absorbed power, voltage, operation and load, and a total row:
- The rated power is the driver's rating, else the equipment's power; the absorbed power is its power, else 80 % of the rating.
- The load is the absorbed power for continuous operation, half of it for intermittent and none for standby (set the spare of a pair to Standby); equipment driven by a steam turbine or an engine draws none.
- Edit the driver, powers, operation and voltage in the list, in the Inspector (new Electrical section: Operation, Voltage) or in Excel (Read back…). It prints and exports like every list.

**Lists › Completeness.** For each class with objects: how much of the data its own section asks for is filled in (for line numbers, their size, fluid, sequence and class), how many objects are complete, and the fields most often empty.

This completes the 0.7 series: insulation and heat tracing, fixes for the checks, every list read back from Excel, loops in one step, the safety analysis, and the load list.

## 0.7.4 — 2026-11-04

Safety analysis.

**What each piece of equipment needs.** A table by class says which protections each kind of equipment needs: a pressure vessel high and low pressure, high and low level, and relief; a tank high and low level; a pump low and high pressure; a compressor high and low pressure, high temperature and relief; an exchanger high pressure and relief; a fired heater high temperature, flame failure and relief. A class without a row takes its parent's (a separator takes the vessel's). Options › **Safety analysis** edits the table.

**What provides it.** A protection counts when, on the equipment or a line on its nozzles, there is:
- an instrument whose letters name it: a switch (PSH), an alarm (PAH), a trip (PSHH) or an interlock (PZHH);
- an instrument of that variable whose setpoints name it (LIC-101 with "LAH 80 %, LAL 20 %");
- for relief, a safety valve, rupture disc or breather, or a relief path said in the equipment's data.

**Lists › Safety** tabulates every requirement of every piece of equipment with what provides it: Provided, Missing or Not needed. It prints and exports like every list. **Check 27** notes the equipment with something missing. Where a protection is not needed, say so in the equipment's *Safety, not needed* field (such as PSL, TSH).

A safety analysis of the drawing, not a hazard study: the engineer decides what is needed.

## 0.7.3 — 2026-11-04

Control loops in one step, and valve positions drawn.

**Instruments › Loops.** Select a process line and choose **Flow Loop**, **Pressure Loop** or **Temperature Loop**, or select a vessel and choose **Level Loop**. The whole loop is placed with one loop number:
- **Flow**: an orifice plate in the line and its flow transmitter beside it.
- **Pressure, temperature**: the transmitter tapped onto the line.
- **Level**: the transmitter on a free nozzle of the vessel.
- The **controller** in the control system, above the transmitter, joined by a signal line.
- The **control valve** in the line (for level, in the vessel's outlet line), with its signal from the controller.

The arrow on each button places the measurement and controller only. The transmitter reads its line's conditions for its datasheet, and the loop checks find the loop complete. Then give the valve its fail position and its station (the fixes in the Checks panel offer both).

**Valve positions drawn.** A manual valve's Normal position now shows on the sheet, in print and in DXF: normally closed (NC) and locked closed (LC) valves are drawn filled, and locked valves are labelled LO or LC beneath.

## 0.7.2 — 2026-11-04

Every list read back from Excel.

**Edit in Excel, read back.** Every list and report exported to Excel can now be edited there and read back with **Read back…** on the same list: the line list, equipment list, instrument index, valve list, stream list, take-off, cable schedule, I/O lists, tag register, datasheet index and your own reports.
- **A preview first**: each changed cell is listed with what the project has now; untick what you do not want. Nothing changes until you read it back, and Undo takes it all back.
- **Only what the list lets you edit** is read: values the drawing works out (velocity, From/To, a sheet number) are left alone. Tags can be changed too.
- **Units**: numbers are in the column's unit as exported (the header says it), or in the unit typed with them (12 bar, 150 psi). A value that is not a number is listed with why.
- **Rows** keep their objects through a last, hidden column in the workbook; a row whose object is gone is listed, and rows added or deleted in the workbook make or delete nothing.

## 0.7.1 — 2026-11-04

Fixes for the checks, and problems marked on the sheet.

**Fix ▾ on every problem.** In the Checks panel each row has a Fix button. It lists the fixes for that problem; the one you choose is made as one edit that Undo takes back:
- **Duplicate tags**: the others take their next free tags.
- **An open end**: closed at a battery limit.
- **A size or pipe class change** with no reducer or spec break: both sides take one side's value.
- **Flow arrows against the rest of the line**: that piece turned round.
- **A pump with no check valve**: one put in its discharge, the right way round.
- **A vessel with no relief path**: its standard arrangement placed (relief valve, vent, gauge, level loop, drain), or its relief said to be elsewhere.
- **A control valve with no isolation**: its station placed (block valves, drain, bypass).
- **No fail position**: FC, FO or FL.
- **A pipe class that is not a spec**: one of the project's specs chosen, or a new class added from the starter.
- **A line too fast**: one common size up.
- **Insulation and tracing (check 26)**: insulate it, give the thickness, or say N (none).

A fix is worked out again when you choose it, so it never acts on a problem that has already changed. Problems without a fix go to the problem.

**View › Problems on the sheet** marks every error (red) and warning (amber) where it is, with its rule number; hover a mark for the message.

Also: the control-loop check's message reads properly ("has no final element").

## 0.7.0 — 2026-11-04

Insulation and heat tracing.

**On every line.** A line's insulation is now a type from a list (H heat conservation, C cold, PP personnel protection, A acoustic, F fire protection, N none) with its thickness and material, and its heat tracing a kind (steam, electric, hot water, hot oil, jacketed) with the temperature it holds.
- **In the line number**: two new tokens for Options › Line numbers, `<ins>` (the code and thickness, such as H50) and `<trace>` (ST, ET…), for example `<size>-<fluid>-<seq>-<class>-<ins>`.
- **Passed along**: the valves and fittings in a line take its insulation, as they take its size and pipe class; a valve given its own is listed in To do.
- **Drawn**: a traced line has its tracer beside it, a thin dashed line.
- **Listed**: the line list has Insulation, Insulation thickness and Tracing columns (edit them there); the valve list has Insulation.

**Check 26.** A traced line that is not insulated (a warning); an insulation with no thickness; a line at 60 °C or more, or 0 °C or less, that does not say its insulation (N for none).

The exchanger example's steam line is insulated (H, 50 mm). The Excel reader is updated to its latest version (a fix in a part Datum Schema does not use).

## 0.6.5 — 2026-11-02

The tag register.

**Every tag, drawn or not yet.** Lists › **Tag Register** lists every tagged item in the project (equipment, instruments, valves and the rest) with its class, service, sheets, area and status: *Drawn*, *Not drawn*, or, once the project keeps a register, *Drawn, not in the register*. It prints and exports to Excel and CSV like every list, and can be the source of your own reports.

**Tags before drawings.** *Add tags…* takes tags typed or pasted straight from a spreadsheet (tag, class, service; a header row with a Tag column is understood), or read from an Excel or CSV file. A preview says what happens to each before anything changes: added, already in the project (marked as registered), or left out and why. The class is guessed from the tag's letters when it is left out (P-101 a centrifugal pump, V-101 a vessel, FT-101 a field instrument, FV-101 a control valve, PSV-101 a safety valve), or given by a class or symbol name.

**Drawn later as the same object.** Click a tag that is not drawn in the register, then click on the sheet: it becomes a symbol of that object, with its tag and data, exactly as from the Plant panel.

This completes the 0.6 series: standard arrangements, a P&ID developed from the PFD and a PFD made from the P&IDs, the two kept in step, process cases, and the tag register.

## 0.6.4 — 2026-11-02

Process cases.

**One set of process values per case.** Every stream, line and piece of equipment keeps its process values for each case: Normal, Maximum and Minimum to start with, and any you add (start-up, turndown, winter…). The values kept per case are flows, pressures, temperatures, densities, viscosities, vapour fraction, enthalpy flow, heads, power and duty, a control valve's design drop and a relief valve's rate and temperature.

**Check › Process Case** chooses the active case, and everything follows it: the hydraulics and their checks, the sizing of control valves, orifices and relief valves (which now names its case), the lists, the stream table and the balances. A case used for the first time starts as a copy of the one before, so you type or import only what differs. A simulator import fills the active case: switch case and import each run.

**Datasheets** show the other cases' values beside the active one where they differ ("Flow (Maximum)"), so one datasheet carries normal, maximum and minimum conditions.

**Options › Process cases** names, adds and removes cases. Switching case is one entry in the history and one Undo.

## 0.6.3 — 2026-11-02

The PFD and the P&ID kept in step.

**Linked both ways.** A P&ID line developed from a stream, or a stream made from a line, stays linked to it. After every change their service, phase, mass and volume flow, operating pressure and temperature and density are compared, and each remembers what they last agreed on, so the **To do** tab says which side changed:
- **The stream changed** (a new simulator run imported, say): *Take the stream's value* puts it on the P&ID line.
- **The line changed** on the P&ID: *Take the line's value to the stream* puts it on the PFD.
- **Both changed differently**: both buttons are offered.
- **Equipment on one side only**: a piece of equipment on the PFD but on no P&ID (or on a P&ID but on no PFD) is listed, with *Develop again* or *Make the PFD again*.

Each item has *Go to*; taking a value is one edit that Undo takes back.

## 0.6.2 — 2026-11-02

A PFD from the P&IDs.

**Sheets › PFD from P&IDs.** For a plant drawn as P&IDs first, one command makes its process flow diagram:
- **The main equipment**, as the same objects (tags and data shared, never copied), laid out from the P&IDs at half scale, side by side.
- **One stream for each process path** between two pieces of equipment or a battery limit, found by following the piping through valves, fittings, tees and off-page connectors in the drawn flow direction. Instruments, vents, drains, relief valves and bypasses are left out.
- **Each stream takes its line's conditions**: service, flows (mass flow from volume flow and density where needed), operating pressure and temperature, density. The stream table is on the sheet and the heat and mass balance checks run on it.
- **Linked both ways**: every line on a path knows its stream, as a developed P&ID does, so the line-versus-stream check compares them.

Making it again adds only the paths not yet linked; one Undo takes it back. Developing a P&ID from a PFD and making a PFD from that P&ID gives the same streams between the same equipment.

## 0.6.1 — 2026-11-02

Develop a P&ID from the process flow diagram.

**Sheets › Develop P&ID.** On a PFD sheet, one command makes a first P&ID on a new A1 sheet (PFD-300 becomes PID-300):
- **The same equipment**: each pump, exchanger, heater and vessel is the same object on both sheets, so its tag and data are never copied and cannot drift apart. The layout follows the PFD, spread out to make room.
- **Streams become line numbers**: each stream's number, name, phase, mass and volume flow, operating pressure and temperature and density go onto its line. A size is suggested from the flow and the project's velocity limits for the stream's phase (the smallest common size that keeps within them), with a fluid code from the phase and the project's first pipe class.
- **The standard arrangements are placed** round the equipment: the pump's strainer, check valve, isolation valves and gauge; the exchanger's isolation valves and temperature transmitter; the vessel's relief valve, level loop, vent and drain.
- **Checked**: the line-versus-stream check compares every line with its stream, and the To do tab lists what to look at.

Developing again adds only what is new: equipment already on a P&ID and streams already made into lines are left alone. One Undo takes the whole development back. The result is a draft for the engineer to tidy and complete; check the suggested sizes as with every size.

Also: arrangements fit more vessel shapes (a separator's boot and side nozzles), and a relief, vent or drain line on a free nozzle takes the fluid, pipe class and schedule of the equipment's other lines.

## 0.6.0 — 2026-11-02

Standard arrangements.

**Apply Arrangement.** Select a piece of equipment (or several, or a control valve) and choose Format › **Apply Arrangement**. The valves, fittings and instruments your company puts round that kind of equipment are placed in one step:
- **Centrifugal pump**: suction strainer and isolation valve, discharge check valve and isolation valve, pressure gauge, drain.
- **Vessel**: relief valve, vent, pressure gauge, level transmitter with its controller, drain.
- **Shell-and-tube exchanger**: isolation valves, temperature transmitter, drain.
- **Control valve station**: block valves on both sides, a drain, and a bypass with a globe valve.
- **Compressor**: discharge check valve, relief valve, pressure and temperature transmitters.

Valves and fittings go into the line on each nozzle in order from the nozzle outward and take the line's size and pipe class; branches are tapped onto it. Instruments take the equipment's number where it is free (PI-101 on P-101), and a controller its transmitter's loop number. Applying twice adds nothing, and Undo takes the whole arrangement back. The result is a draft to tidy; the checks and To do say what still needs a value.

**Your own arrangements.** Options › **Arrangements** edits them: the class each is for (its subclasses too), and each part's nozzle (alternatives separated by |, so one arrangement fits several vessel shapes), how it goes on (in the line, tapped on, a controller beside it, a bypass round it), its symbol and its tag letters. The starter set comes with every project.

**Public text.** Documents and help describe Datum Schema's own goals; a trademark notice is in the README and NOTICE; an automatic check keeps product names out of the window's text.

## 0.5.4 — 2026-11-01

Reports you design yourself.

**New report.** Lists › **New Report**, or **Save as report…** on any list in the bottom panel, opens the report designer:
- **From**: any list (line list, stream list, equipment list, instrument index, valve list, take-off, I/O summary, cable schedule, I/O allocation, datasheet index…) or every object of a class with all its attributes (every pump, every control valve, every vessel, with the subclasses).
- **Columns**: tick the ones you want and put them in order.
- **Filters**: keep only the rows where a column is, is not, contains, does not contain, is empty, is not empty, is at least or at most a value (numbers in the column's unit; "is" takes several values separated by commas).
- **Group and sort**: group by a column, each group opening with a heading that counts its rows and adds up its numeric columns; sort by another, smallest or largest first.
- A live preview shows the rows as they will be.

**Saved in the project.** A report is a tab of the bottom panel, always in step with the drawing: click a row to find it, edit its cells like any list's, export it to Excel (group headings in bold) or CSV, print it from File › Print. Edit report… changes it; Delete report removes it.

## 0.5.3 — 2026-11-01

Equipment datasheets and stream results from a simulator.

**Equipment datasheets.** Pumps, compressors, vessels, exchangers and every other piece of equipment now have a datasheet, opened from the Inspector, the Plant panel or the datasheet index like an instrument's.
- **Nozzles**: each process nozzle with its line and the line's flow, pressure and temperature, from the drawing, so the datasheet and the P&ID never disagree.
- **Operating and design**: a pump's or compressor's differential pressure and head from its suction and discharge lines, with its own flow, head, power, design and operating conditions.
- New attributes in their own sections: a pump's NPSH available and required, efficiency, speed, standard, impeller, seal and driver; a compressor's stages, speed, standard and driver; a vessel's orientation, diameter, length, heads, thicknesses, corrosion allowance, design code, joint efficiency and weights; an exchanger's shell side and tube side (fluid, flow, temperatures, pressures, allowed pressure drop, fouling) and construction (TEMA type, shells, passes, tubes). Manufacturer and model for all equipment.
- They are issued, revised (Δ), printed, exported to Excel and imported from Excel like instrument datasheets. A valve's Sizing data now show on its datasheet too.

**Stream results from a simulator.** In the Streams tab, **Import results…** reads a simulator's stream table saved as Excel or CSV into the PFD's streams: mass flow, actual volume flow, temperature, pressure, vapour fraction, density, enthalpy flow, phase and the mass fraction of each of the project's components. Streams are found by number or name in the header row (streams as columns) or the first column (one row per stream); units come from the label or a units column; absolute pressures are kept as gauge. A preview shows every value with what the stream has now, and what cannot be read and why (standard volume flows, mole fractions, unknown components); the import is one edit that Undo takes back.

A new quantity, mass (kg or lb), for weights.

## 0.5.2 — 2026-11-01

Sizing of control valves, orifice plates and relief valves.

**Sizing in the Inspector.** Select a control valve, an orifice plate or a relief valve: the Inspector's new **Sizing** group sizes it from its own data and its lines, and sizes it again after every change.
- A control valve's required Cv and Kv (IEC 60534-2-1, also ISA-75.01.01): liquid, with choked flow when a vapour pressure is given; gas, with the expansion factor and choked flow. The drop is the one typed (Sizing › Pressure drop at design flow) or the difference between its lines' operating pressures. With a rated Cv, it shows how much of it is used.
- An orifice plate's beta ratio and bore (ISO 5167-2, Reader-Harris/Gallagher, corner taps), from its line's flow, density, viscosity and inside diameter at the differential pressure typed.
- A relief valve's required area and its API 526 orifice letter (API 520 Part I): gas or vapour at critical flow, or liquid.

**What it needs and what it assumed.** A missing value is named (a flow on its line, a set pressure, a molar mass); a value assumed (FL 0.90, xT 0.70, k 1.3, 25 kPa across an orifice) is listed under the result. **Write to the datasheet** puts the result in the object's data, so it shows on its datasheet and in the lists. New Sizing data on control valves, relief devices and flow elements hold the inputs.

The examples' level and relief valves size out of the box. A sizing aid, checked by the engineer.

## 0.5.1 — 2026-11-01

Calculation sheets in Datum Calc.

**Calculations.** Select a pump, compressor, exchanger, vessel, tank or line: the Inspector's new **Calculations** group offers the Datum Calc sheets that fit it (pump power and motor size, NPSH available, compressor power and discharge temperature, exchanger duty and area, vessel shell thickness, tank volume and filling time, line pressure drop, pipe wall thickness). Each is saved as a Datum Calc file with the object's data filled in: from the object (flow, head, power, design pressure, area), from the lines on its nozzles (density, operating pressure and temperature, mass flow), from its size and schedule (inside and outside diameter, nominal wall), from its pipe spec (corrosion allowance) and from its service limits (velocity). Each filled value says where it came from; the rest keep the sheet's typical values, listed at the top of the sheet to check.

**No meaningless sheets.** A sheet that cannot be worked without some data (a line's flow, a pump's head, a design pressure) says what to fill in instead of mixing a sample value with yours. Every sheet the examples can make opens and computes in Datum Calc without errors.

## 0.5.0 — 2026-11-01

The instrument wiring database.

**Junction boxes, cables and I/O cards** are now objects of the project with their own data: a junction box's terminals, type and location; a cable's type, pairs, from, to, length and route; an I/O card's kind (AI, AO, DI, DO, fieldbus), channels, control system, rack and slot. Add them from Lists › **Wiring** (Junction boxes, Cable schedule, I/O allocation), edit them in the lists, and find them in the Plant panel.

**Devices name them.** Each field instrument and control valve names its junction box and terminals (1, 2 or 1-4), its cable, and its I/O channel as card/channel (AI-01/3), in the Inspector's Wiring group or the loop diagram's wiring table.

**Cable schedule and I/O allocation.** The cable schedule lists every cable with its devices and the pairs used (from and to filled in from its devices when left blank); the I/O allocation lists every channel of every card with its device, or spare, and marks channels used twice. Junction boxes list their terminals used. All print and export to Excel and CSV.

**Check 25** finds wiring that does not add up: a junction box, cable or card that is not in the project, two devices on one channel, a channel beyond its card, a device on a card of the wrong kind (a valve on an AI card), and cables or boxes with more devices than pairs or terminals. Until a project has junction boxes, cables or cards, wiring typed as free text is left alone.

**Loop diagrams** show the cable's type and pairs and the card's kind and control system.

## 0.4.4 — 2026-11-01

Company rules, tag formats, and speed on large projects.

**Company rules.** File › Options › **Company rules**: your own checks, on every object of a kind and its sub-kinds (a rule on Equipment covers pumps, vessels and exchangers). An attribute must be there, or its value must equal, not equal, be one of, contain, be at least or at most a value (in the project's units); choose the level and, if you like, the words. **Check 24** runs them on every change.

**Tag formats.** File › Options › **Tags**: the separator (P-101, P101, P_101…), a unit or area code put before the number (P-10101), numbering per sheet (101, 201…) or through the project (001, 002…), and the digits. New tags and loop numbers follow it, copies keep the width (V-007 → V-008), and Check › Renumber applies it to every tag.

**Speed.** On a 120-sheet project (2,640 symbols, 2,760 lines) the open sheet now refreshes after an edit in about 40 ms instead of 1.9 s: objects are found by binary search, and the loop wiring check and the To do list look only at loops with wiring and datasheets that were issued. An edit takes about 25 ms, the lists under 80 ms, saving 0.1 s and opening 0.03 s.

## 0.4.3 — 2026-11-01

Assemblies and data labels.

**Assemblies.** Select a group on the drawing (a control valve station with its block valves and bypass, a pump set) and Format › **Save as Assembly**: its symbols, lines, notes and their data are kept by name. Place it again from the palette's new **Assemblies** tab: click it, then click the sheet (Shift keeps placing). Its symbols get the next free tags (kept where they are free, as in another project); lines to things left out become open ends. File › Options › Assemblies renames, deletes, shares them as a file and uses them for new projects.

**Data labels.** File › Options › **Data labels** chooses the data shown on the drawing under every symbol of a kind and its sub-kinds: a pump's flow and head, a vessel's volume, a control valve's Cv, in the project's units.

## 0.4.2 — 2026-11-01

Implied items: flanges, gaskets and bolts in the take-off.

**Implied items.** Each pipe class now says what every end of a component brings with it: by default, at each flanged end, a weld-neck flange, a gasket and a bolt set, each with its description, commodity code and size range. The valve and fitting take-off adds them by size and class after the components (fourteen 3" gaskets for seven flanged 3" valves), saying which components imply them.

**Ends.** Each component of a class has its end type (flanged, butt weld, socket weld, threaded or none); left blank, it is read from the description (“flanged RF” is flanged, “socket weld” socket weld). Edit both in File › Options › Pipe specs; a CSV table may have an Ends column.

## 0.4.1 — 2026-11-01

Values passed along a line, and the To do list.

**Values passed along.** A valve's or fitting's size and pipe class now follow the line it sits in: change the line and its components change with it. Control and relief valves, reducers, vents and drains are sized on their own. A value typed on the component is kept; the component follows its line again once it matches. The pipe class goes into a new field, *Pipe class (from its line)*: a valve's own *Class or rating* stays its rating (300#). The valve list shows both, as Pipe class and Rating.

**To do.** A new tab under the drawing lists what to look at after a change: a component whose own size or pipe class differs from its line's (take the line's value with one click), a datasheet changed since it was issued (open it), a sheet changed since its last issued revision (compare it).

## 0.4.0 — 2026-11-01

Pipe specs: the first of the piping rules.

**Pipe specs.** File › Options › **Pipe specs** holds the project's pipe classes (A1A, B2A…): each with its description, rating, material, sizes, schedule, design pressure and temperature limits and corrosion allowance, and the valves and fittings it allows, by size, each with a description and commodity code. Start from a typical carbon steel class (ASME B16.5 class 150, ½"–24", the usual valves and fittings), add an empty one, **read your specs from a CSV table** (Class, Component, From, To, Description, Code), or load a spec file; save a copy to use them in another project.

**Three new checks**, only when the project has specs: **21** a line's pipe class is not one of the specs; **22** a valve or fitting its line's class does not allow at that size (vents, drains and sample points by their own size); **23** a line outside its class's sizes, design pressure or design temperature.

**Take-off from the spec.** The valve and fitting take-off names each component from its class: its description and commodity code, ready for a requisition.

**Pipe class field.** A line's Pipe class in the Inspector offers the project's classes.

The Pump transfer example now carries its A1A spec.

## 0.3.4 — 2026-10-31

The user guide.

**User guide.** Help › **User Guide** (or File › User guide, or Tell Me) opens the guide: getting started, then every feature in chapters (drawing the plant; data and objects; checks and hydraulics with every check rule; lists and reports; instruments; process flow diagrams; symbols, standards and title blocks; revisions and review; working with other programs; examples), the keyboard shortcuts and the glossary. Search it, jump to a chapter from the contents, or **Print / Save as PDF** on A4. It is written from the same help as the ? buttons, so the two always agree, and any tool without a chapter of its own is still listed.

Getting started now names all the lists, the I/O summary, the take-off and the stream list.

## 0.3.3 — 2026-10-31

Review comments.

**Comments on the drawing.** Select what a comment is about (or nothing), then Check › **Comment** and click the sheet where it applies. A numbered pin marks it; the **Comments** tab under the drawing lists them, open ones first, with replies: Reply, Resolve or Reopen, Edit, delete, or click one to go to it and select what it is about. Comments are signed with your name from File › Options and dated. The status bar counts the open ones.

**Several reviewers.** Send each reviewer a copy of the project file. When it comes back, Check › **Import Review…** takes in their new comments, replies and resolutions without doubles (every comment and reply has its own id; the newest resolution wins), and Undo takes the import back.

**Print and export.** File › Print can include the review comments as a list; the Comments list exports to Excel or CSV. Pins are never printed on the sheets, so a review does not end up on an issued drawing.

## 0.3.2 — 2026-10-30

Your company's title block.

**Company title block.** File › Options › **Title block** › *Use a company title block on every sheet* starts from a copy of the standard block; change, add or remove cells, with the block drawn as you edit. The block can be any size up to 400 × 150 mm. Each cell has a caption and shows a field (company, project, client, unit, sheet title, drawing number, revision, scale, sheet n of m, date, drawn, checked, approved), fixed text, a field of your own, or the company logo (the one chosen under Datasheets). The revision table above the block follows its width, and the drawing area keeps clear of it.

**Fields of your own** (a contract number, a document code) are filled in for each project in the Inspector, with nothing selected, under Title block.

**Share it.** *Save a copy* writes the block as a file; *Load a title block* reads one into another project; *Use for new projects* starts every new project with it. It prints, exports to DXF (without the logo) and is kept in the project file.

## 0.3.1 — 2026-10-30

The valve and fitting take-off.

**Take-off.** Lists › **Take-off** (and its tab under the drawing) counts every valve, control valve, fitting and in-line element on the P&IDs by type, size, pipe class and rating, with their tags and sheets: the quantities for a material requisition. The size is the item's own, else that of the lines it sits in (a component between two sizes shows both, such as 3" × 2"); the pipe class comes from its line, the rating from the item. Each object counts once, even when drawn on two sheets; process flow diagrams are left out. Print it, or export it to Excel or CSV; click a row to select its items.

**Tell Me** now finds the take-off, the I/O summary and the stream list.

## 0.3.0 — 2026-10-30

Stream compositions with a component balance, the I/O summary, and three instrument checks.

**Stream compositions.** File › Options › **Stream components** lists the components of the project's streams, one per line. Every stream then has a mass fraction for each (Inspector › Composition; blank is none of it), the stream table on the PFD shows a row per component, and the Streams list a column.

**Component balance.** Check **17**: each component balances round every item on a PFD (within 0.5% of the mass in), and each stream's fractions add up to 1 (within 1%). Reactors are left out of the component balance, since they change their components. The Crude preheat example now carries compositions that close by hand.

**I/O summary.** Lists › **I/O Summary** (and its tab under the drawing) counts the inputs and outputs each control system takes: analogue inputs (transmitters), analogue outputs (control valves), discrete inputs (switches), discrete outputs (solenoids) and fieldbus devices, with the total and the total with 20% spare per kind. An instrument's control system comes from its Wiring; its kind from its I/O channel ("AI 01-03"), else its signal, else its letters and symbol. Print it, or export it to Excel or CSV; click a row to select its instruments.

**Instrument checks.** Check **18**: a transmitter's or gauge's range (typed as "0–10 bar", "-50 to 150 °C", "0-60 m3/h", or a bare range in the project's units) covers the operating pressure, temperature or flow of the line it measures. Check **19**: every control valve has a fail position (FO, FC or FL). Check **20**: once a loop's wiring is started, every device in it has its junction box, terminals, cable, control system and I/O channel (the control-system functions need only their system).

## 0.2.0 — 2026-10-30

A client's own symbols, old drawings to trace over, links to Datum Pipe and Datum Sim, process flow diagrams with heat and mass balances, and revision clouds.

**A client's symbol library.** File › Libraries › **Import a legend (DXF)** reads a client's legend sheet (save it as DXF from your CAD program first). Every block placed on the legend becomes a symbol, described by the text beside it. Datum Schema suggests what each one stands for (a gate valve, a centrifugal pump…) from its description and block name, and puts its connection points where lines meet the drawing. Check the suggestions in the review table, edit the connection points by clicking on the drawing, and save the library: it stays on this computer for every project, and **Save a copy** / **Add a library file** share it with colleagues. The palette's **Library** tab places its symbols one by one.

**Drawing standard.** File › Options › **Drawing standard** draws a whole project with a library's symbols. The objects do not change: the same class, tag, data, checks and lists; lines stay on their nozzles (followed by name). Switching back to Datum Schema's symbols restores the drawing exactly. A project keeps its own copies of the library symbols it uses, so it opens on any computer, and DXF export keeps the client's block names.

**An old drawing behind a sheet.** Sheets › **Old Drawing** shows a DXF faintly behind the sheet, to redraw an old P&ID as a live one. A drawing larger than the sheet is scaled to fit and centred; set its size and position in the Inspector. It is never picked by mistake, and is printed and exported (on its own BACKGROUND layer in DXF) only when you ask.

**To Datum Pipe.** Select a process line, then Format › Send › **To Datum Pipe**: the line becomes a Datum Pipe model to start its stress analysis, with its size, schedule, design pressure and temperature, density and length, and its valves at their places along the run between two anchors. A P&ID has no routing in three dimensions, so the line goes as a straight run; add the bends and supports in Datum Pipe. What was assumed (a missing schedule, length or condition) is listed.

**To Datum Sim.** Lists › Loop Diagrams › **To Datum Sim** saves a control loop as a Datum Sim model to tune: set point, PID controller, valve, process and transmitter, with a trend of SP, PV and OP. The dynamics are typical values for the measured variable (flow, level, pressure, temperature), kept as variables at the top of the model to set from the plant; level loops are integrating, with an outflow.

**Process flow diagrams.** Sheets › **PFD Sheet** (or tick *Process flow diagram* for a sheet in the Inspector). On a PFD, process lines are streams, numbered 1, 2, 3… in diamonds, each with mass and volume flow, temperature, pressure, vapour fraction, density and enthalpy flow. A stream table is drawn along the bottom of the sheet in the project's units, and the **Streams** tab lists them (edit, Excel, CSV, print). Equipment on a PFD can be the same objects as on the P&IDs.

**Heat and mass balances.** Three new checks: **14** the mass flows into each item on a PFD equal those out (within 0.5%); **15** the enthalpy flows out less those in equal the item's duty or shaft power, or nothing (within 2%); **16** a P&ID line that names a PFD stream (Inspector › PFD stream) carries the stream's mass flow. The P&ID checks (sizes, check valves, relief, isolation) leave PFD sheets alone. The balances check the numbers typed; they are not a simulation.

**Revisions, comparison and clouds.** Inspector › Revisions › **Issue…** puts a row in the revision table and keeps the sheet as issued in the project file. **Compare with A…** lists what was added, removed or changed since (moved, rerouted, a new tag or data); click a change to go to it. **Revision clouds** draw a cloud round each changed area with the next revision in a triangle, printed and on the REVISION layer in DXF.

**Example.** File › Examples › **Crude preheat (PFD)**: feed pump, exchanger, fired heater and separator with eight streams whose heat and mass balances close by hand.

## 0.1.12 — 2026-10-30

Tell Me shows the drawing behind it, DEXPI import, a check valve's direction, bend points kept, the logo in Excel.

**Tell Me (Ctrl+K).** The command search now opens over the window, dimmed behind it, instead of hiding everything else.

**DEXPI import.** File › New › From a DEXPI file opens a P&ID saved in the DEXPI exchange format (XML) as a new project: equipment, valves and instruments with their tags, positions, turns and data (converted to SI from the file's units), each line number with its pieces, valves in their lines and connections to nozzles, and the signal and impulse lines. Files from Datum Schema come back exactly as they were exported; files from other programs are read as far as their content allows, with classes Datum Schema does not know drawn with a stand-in symbol and listed, and drawings larger than the sheet scaled to fit. The DEXPI export now also keeps each symbol's turn and mirror, the exact symbol and the line types, and writes attribute values at full precision.

**Check valves the right way round.** Check 8 now looks at which way a check valve on a pump's discharge is fitted: one that would stop the flow is reported. Right-click any in-line symbol › **Turn round** swaps its inlet and outlet, keeping its lines where they are.

**Bend points kept.** Dropping a valve onto a line keeps the bend points you placed: those before the valve stay on the first piece, those after it go to the second. Deleting the valve joins the pieces with all their bend points.

**Logo in Excel.** Datasheets exported to Excel carry your company logo (PNG or JPEG) on every sheet.

## 0.1.11 — 2026-10-30

Drawing fixes, the cause-and-effect matrix, the DEXPI exchange format, and loop diagrams in DXF.

**Drawing lines.** The line you are drawing is now shown under the mouse all the way: press on a port and drag, or click a port and move. A click on a port starts a line that follows the mouse, snaps to the port under it (ringed), and ends at the next click: on a port, on a line (a branch) or anywhere (an open end). Escape or a right-click drops it. (Before, the line only appeared once it was finished. The box you drag to select several things is shown again too.)

**Adding a symbol by name.** A double-click on the sheet (or Add Symbol) opens a small search box beside the point instead of a window over the drawing, so you can see where the symbol will go. Type a name or instrument letters, choose with the arrow keys, Enter places it; Escape or a click elsewhere closes it.

**Cause and effect.** Lists › Cause & Effect reads the interlocks on the P&ID into a matrix: causes down (the switches and transmitters that trip, with their trip settings), effects across (the valves and drives they act on, and what each does: a valve goes to its fail position, a drive stops), and in each cell the interlock that links them. A switch wired straight to a valve counts too. Click a tag to find it; print the matrix on A3 or export it to Excel. The Compressor package example now has a trip to show it: high-high drum level or high-high gas temperature stops the motor and opens the recycle valve.

**DEXPI export.** Sheets › DEXPI saves the sheet in the DEXPI P&ID exchange format (Proteus XML): equipment with its nozzles, each line number with its segments, centre lines, valves and connections, the instrument functions with their letters and loop numbers, the signal and impulse lines, and the attributes (DEXPI names in SI units). It is a first mapping, checked for well-formed XML and consistent references, not yet with other programs.

**Loop diagrams in DXF.** The loop diagram window has a DXF button: the frame, the drawing and the texts on their own layers.

## 0.1.10 — 2026-10-30

Datasheets from Excel, your company's datasheet form, and loop diagrams.

**Import datasheets from Excel.** Lists › Import Excel reads a workbook (.xlsx) and matches it to this project's datasheets by tag. It reads a table (a Tag column and one column per value, such as "Manufacturer" or "Set pressure (psig)") or one worksheet per datasheet, as Datum Schema exports them. Columns match by label, ignoring case and a unit in brackets; numbers are converted from the unit given (psi, °F, m³/h…) or from the project's units; choices match however their dashes were typed. A preview comes first: what will change, what is already the same, and what is not imported. Values that come from the line, the vessel or the drawing are never imported; where the file disagrees, the preview says so and where to change them. Blank cells change nothing. Untick what you do not want; the import is one step that Undo takes back. Tags with no datasheet and columns that match nothing are listed.

**Your company's datasheet form.** File › Options › Datasheets sets the form number, your logo (PNG, JPEG or SVG, up to 200 KB), a footer line, which rows the datasheet shows and the order of its sections. Hidden rows keep their data, are still imported and are still part of each issued revision. **Use this layout for new projects** makes it the default, for the examples too. The form number and footer go on screen, in print and in Excel; the logo on screen and in print.

**Loop diagrams.** Lists › Loop Diagrams draws every instrument loop (LT-101, LIC-101 and LV-101 make loop L-101) on an A3 sheet with the title block. Each field device is drawn with its own symbol, with its function, where it is mounted, its range or fail position, and its signal. It is wired through its junction box terminals and cable to its I/O channel in the control system, and on to the controller. Type the junction box, terminals, cable, control system and I/O channel for each device in the loop's Wiring table or in the Inspector; what is still missing is listed and noted on the drawing. Primary elements such as orifice plates are shown beside their transmitter; relief valves are not part of loops. Print one loop from its Print button, or all of them from File › Print. The Inspector has **Loop diagram…** for any instrument.

## 0.1.9 — 2026-10-30

Datasheet revisions: issue, track what changed, issue again.

**Issue a datasheet.** **Issue…** on a datasheet gives it a revision and a status: Preliminary, Issued for Enquiry, Issued for Purchase or As-built. Revisions run A, B, C… before purchase and 0, 1, 2… from purchase on, suggested for you; type your own if your company numbers differently. Each issue records the date, who issued it (File › Options › Your name) and a note, and it appears in the object's history.

**See what changed since.** The issue keeps what the datasheet said. From then on every value that changes, whether typed on the datasheet or changed on its line or vessel, is marked **Δ**; hover it to see what it was at the last revision. The marks clear at the next issue.

**Revision block.** Every datasheet shows, prints and exports its revisions, newest first. Printed datasheets carry the revision in the header and the title block; the Excel workbook has the revision on each sheet, a Δ column with the old values, and the revision state in its index.

**Datasheet index.** A new list (Lists › Datasheets) shows every datasheet with its revision, status, date, who issued it and how many values changed since. Click a row to open the datasheet. **Issue the … shown** issues every datasheet in the filtered list at once, each with its own next revision. Like every list, it sorts, filters, groups, prints and exports to Excel and CSV.

**File format.** Projects saved by 0.1.9 keep the issued revisions in the file, so 0.1.8 and earlier cannot open them; they ask you to update. Files from earlier versions open as before.

## 0.1.8 — 2026-10-29

Instrument datasheets, made from the drawing.

**A datasheet for every instrument.** Every instrument, primary element, control valve and relief device has a datasheet: **General** (tag, type, measured variable, loop, P&ID, area, line), **Process conditions**, the instrument's or valve's own data (range, signal, fail position, set pressure…), and a new **Specification** section (manufacturer, model, process connection, wetted and body materials, electrical connection, hazardous area, IP rating, power supply, accuracy; for control valves the required and rated Cv, characteristic, leakage class, actuator, positioner and trim; for relief devices the orifice area and relieving case). Attributes your company adds in Options › Classes get a section of their own.

**Process conditions from the P&ID.** The datasheet takes the fluid, flow, density, viscosity, operating and design pressure and temperature, size, schedule and pipe class from the line the instrument measures or sits in, from a primary element it is tapped to, or from the vessel it is mounted on. A controller takes its transmitter's. These values show where they come from and change where they live, so the datasheet and the P&ID never disagree.

**Open, type, print, export.** Open a datasheet from the Inspector (**Datasheet…**) or the Plant panel. Type the instrument's own values on it; every change is in the object's history. Print one datasheet from its Print button, or all of them from File › Print on A4 pages with the title block. **Excel › Datasheets** exports every datasheet, one worksheet each, with an index.

## 0.1.7 — 2026-10-29

The Plant panel: every object in its place in the plant, drawn or not.

**Plant panel.** Beside the symbol palette, the **Plant** tab shows the plant hierarchy (plant › unit › area) with every object in the project: equipment, valves, instruments and line numbers. Click an object to go to its symbol. Add plants, units and areas, rename them (double-click) and remove empty ones. Drag an object onto another area to move it; the Inspector shows and changes an object's area too.

**Draw an object anywhere.** Drag an object from the Plant panel onto a sheet to draw it there: the same object, with one tag and one set of data, can be drawn on several sheets.

**Delete: the object or only its drawing?** Deleting the last symbol of an object asks whether to delete the object with its data or only remove it from the sheet. Objects kept this way stay in the Plant panel, marked "not drawn", ready to be drawn again.

**Lists.** Every list has an Area column, so lists can be grouped by area.

## 0.1.6 — 2026-10-29

Classes: every kind of object is defined by data, and you can add your own attributes.

**The class library.** Every object belongs to a class (centrifugal pump, gate valve, control valve, instrument function, line number…), named after the open P&ID data standard (DEXPI) where a matching class is known. Classes inherit from the classes above them: a centrifugal pump has a pump's attributes (flow, head, power) and an equipment item's (service, design and operating conditions, material). The Inspector shows the class of the selected object and its attributes.

**Your own attributes.** File › Options › Classes lists every class and its attributes. Add your company's attributes to any class (text, a choice list, or a value with units); they reach every class under it and are saved with the project. Mark one **required** and check 6 lists the objects where it is still empty.

## 0.1.5 — 2026-10-29

The first step to an object-based plant engineering tool: plant objects, a database file and a history.

**Plant objects.** Every equipment item, valve and instrument is now an object with its own tag and data; the symbol on the sheet is a view of it. A line number is an object too, owning every drawn piece of that line: a line continued through a valve, or carried to another sheet by a pair of off-page connectors, keeps its line number, and data typed on any piece belongs to the whole line. Where a line's number changes (after a reducer), **New line number from here** gives a piece a number of its own.

**Plant hierarchy.** Every object sits in a plant › unit › area tree (Plant 1 › Unit 100 › Area 1 to start with), ready for the Plant panel in a coming release.

**The project file is a database.** Projects save as one SQLite database: objects, attribute values, the hierarchy, sheets, symbols and lines, each in its own table, which any SQLite tool can read. Saving is still atomic. Projects from earlier versions open and convert.

**History.** Every change to an object is recorded with who made it, when, and the old and new value, and saved with the project. The Inspector shows the history of the selected object. Your name for the history is in Options (the computer's user name otherwise).

## 0.1.4 — 2026-10-29

The exhibition build.

**Checked end to end.** Before this release every example was opened, checked for errors, printed and exported to DXF in the window, and the DXF files were read back by an independent reader with no errors.

**README.** A two-minute demo of Find the faults, the line list and its hydraulics, printing and DXF, and the screenshots.

## 0.1.3 — 2026-10-29

Fixes from an independent review of the engine, and polish.

**Fixes.**
- A valve with three or more lines on it no longer splits one line number into two (it reported a duplicate line number).
- Copying and pasting a pipeline keeps one new line number across its valves.
- The pump check valve and control valve isolation checks follow a line across sheets through its off-page connectors.
- Deleting a valve in a small loop works again, and joining the two halves keeps data only the second half had.
- A project that has used up its ids says so instead of losing what was added.
- CSV quotes text with a carriage return; Excel cells no longer show a stray apostrophe.
- DXF: symbol letters (M, S, RO…) stay upright like in the window; characters a DXF cannot hold are written as ?; the hydraulic badges are written OK, ! and X.

**Lists.** Printed lists have a title block on every page.

**Window.** An instrument's loop number shows from its tag; more checks of the window run before every release (keyboard editing, units, Tell Me).

## 0.1.2 — 2026-10-29

Fast with big drawings; hydraulic badges in colour.

**Speed.** Lines route much faster: a sheet with 500 symbols and 500 lines is drawn again in well under a tenth of a second after each change (it took seconds on a crowded sheet).

**Badges in colour.** The hydraulic badge on each line is green ✓ within its limits, amber ! close to them, red ✗ well outside.

**Line numbers.** Selecting a line highlights its line number through every drawn piece, and it stays highlighted on the other sheets.

**Line list.** The flow and the hydraulic results come right after From and To.

## 0.1.1 — 2026-10-29

The drawing now checks itself, lists itself and sizes its lines; the examples, printing and DXF.

**Examples.** File › Examples: a pump transfer (tank, duty and standby pumps with strainers and check valves, a level-controlled vessel with its safety valve), a compressor package with its anti-surge loop, a steam heater with its temperature loop and condensate return, and **Find the faults**, the pump transfer with planted mistakes. Each example opens with no errors.

**Checks.** Thirteen rules run on every change and fill the Checks panel: duplicate tags and line numbers, open ends, off-page connectors without a partner, size changes without a reducer, class changes without a spec break, missing tags or line data, flow arrows against each other, pumps without a check valve, vessels without relief, control valves without isolation, controllers without a measurement or a final element, instrument letters that do not fit, and lines outside their hydraulic limits. Click an issue to go to it; the status bar counts errors and warnings. Rules can be switched off in Options.

**Line hydraulics.** Every line with a flow, a density and a viscosity gets its inside diameter (from its size and schedule), velocity, Reynolds number, friction factor (Colebrook) and pressure drop per 100 m and over its length, with a ✓, ! or ✗ badge against the limits for its service (pump suction and discharge are recognised). The limits are editable in Options. Results are a sizing aid, checked by the engineer.

**Lists.** The line list, equipment list, instrument index and valve list are always generated from the drawing. Sort, filter and group them, click a row to find it, edit a cell and the drawing follows; export to Excel or CSV.

**Sheets and connectors.** Off-page connectors pair across sheets and show where the line continues; double-click one to jump to its partner. A legend sheet shows every symbol and line type the project uses. Notes, leader notes and Hold clouds.

**Print and export.** Print to PDF: the sheets at their size or fitted to A3, the lists on A3 with page numbers, and the legend. Save a sheet as SVG. DXF (R12) with a layer per line type and symbol category, symbols as blocks with their tag as an attribute, the border and title block included.

**Drawing.** Lines carry one line number and one hydraulic badge per sheet; Fit shows the drawing, Sheet the whole sheet. Manual valves are tagged HV.

## 0.1.0 — 2026-10-29

The first release: the window, the sheet, symbols and lines, and the updater.

**The window.** The family window in magenta: the ribbon (Home, Draw, Symbols, Lines, Instruments, Check, Lists, Sheets, View, Help and the Format tab for a selection), the File page, Options, the symbol palette on the left, the sheet in the middle, the Inspector on the right, and a panel below for the checks and the lists. Light, dark and automatic themes.

**Sheets.** A blank A3 sheet with its border, grid zones (A–H across, 1–8 down), title block and revision table. Sheets can be A3, A1, ANSI B or ANSI D; add sheets and a legend sheet from the tabs under the drawing. With nothing selected, the Inspector edits the sheet, its revisions and the title block.

**Symbols and lines.** About 80 symbols of our own: vessels, pumps and compressors, exchangers, manual, control and relief valves, fittings, instrument bubbles, flowmeters, line marks and off-page connectors. Drag one from the palette or double-click the sheet and type its name; it gets the next free tag. Drag from a port to another to draw a line; lines route themselves at right angles around symbols, carry a flow arrow on every segment and hop over each other. A valve dropped on a line goes into it, and both halves keep the line's data.

**Files.** Projects save as `.dschema` files and open again, with recovery of unsaved work. Every save is written safely.

**Updates.** Datum Schema checks for new versions when it starts and installs them from File › Updates, after checking the download against its checksum.
