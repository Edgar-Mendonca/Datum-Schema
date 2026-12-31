"""Datum Schema's scan reader worker: the app starts it when a scan is first read and sends one
JSON request per line on stdin; each answer is one JSON line on stdout ({"ok": true, ...} or
{"ok": false, "error": ...}). Nothing here goes on the internet."""
import json
import os
import sys
import traceback

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))


def main():
    out = sys.stdout
    sys.stdout = sys.stderr  # stray prints from libraries must not break the protocol

    def handle(q):
        cmd = q.get("cmd")
        if cmd == "ping":
            import cv2
            import numpy
            import onnxruntime
            import rapidocr_onnxruntime
            return {"python": sys.version.split()[0], "numpy": numpy.__version__, "opencv": cv2.__version__, "onnxruntime": onnxruntime.__version__, "ocr": getattr(rapidocr_onnxruntime, "__version__", "1.4")}
        if cmd == "read":
            from datum_scan import read
            return read.read(q)
        raise ValueError(f"Unknown request {cmd!r}.")

    out.write(json.dumps({"ready": True}) + "\n")
    out.flush()
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            r = handle(json.loads(line))
            r["ok"] = True
        except Exception as e:  # every failure is an answer, never a dead worker
            r = {"ok": False, "error": str(e) or e.__class__.__name__, "trace": traceback.format_exc(limit=3)}
        out.write(json.dumps(r) + "\n")
        out.flush()


if __name__ == "__main__":
    main()
