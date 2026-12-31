// Scanned drawings read (0.13.0; engine: scan.rs, the reader: py/datum_scan, bundled Python, no
// internet). Read the Scan's Text keeps the scan's words with it, as one undo step; Tags to Place
// then lists the tags the project lacks. The Updates page says whether the reader is ready.
import { Show, createSignal } from "solid-js";
import { Out } from "./api";
import { call, setOut, sheet, toast } from "./store";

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
