"""Reads a scanned drawing (a PNG or JPEG): its words by OCR (RapidOCR with its own models, no
internet), its straight horizontal and vertical strokes (pipes, signal lines, frames) and its
circles (instrument bubbles). Positions are in the picture's pixels, y down. The app's engine
decides what they mean; this only finds them."""
import base64

import cv2
import numpy as np

_OCR = None
MAX_SIDE = 12000


def ocr():
    global _OCR
    if _OCR is None:
        from rapidocr_onnxruntime import RapidOCR
        _OCR = RapidOCR()
    return _OCR


def image(q):
    """The picture of a request: a data URL (data:image/png;base64,...) or a file path."""
    src = q.get("image") or ""
    if src.startswith("data:image/"):
        raw = base64.b64decode(src.split(",", 1)[1])
        img = cv2.imdecode(np.frombuffer(raw, np.uint8), cv2.IMREAD_COLOR)
    else:
        img = cv2.imread(src, cv2.IMREAD_COLOR)
    if img is None:
        raise ValueError("That picture could not be read.")
    h, w = img.shape[:2]
    if max(h, w) > MAX_SIDE:
        raise ValueError(f"That picture is too large to read ({w} x {h} pixels).")
    return img


def words(img):
    """Every word or run of text: its text, box [x0, y0, x1, y1] and confidence (0 to 1)."""
    result, _ = ocr()(img)
    out = []
    for box, text, conf in result or []:
        xs = [float(p[0]) for p in box]
        ys = [float(p[1]) for p in box]
        text = " ".join(str(text).split())
        if text:
            out.append({"text": text[:200], "box": [min(xs), min(ys), max(xs), max(ys)], "conf": round(float(conf), 3)})
    return out


def strokes(ink, horizontal, min_len):
    """Straight strokes of one direction: [x0, y0, x1, y1, width] through each stroke's middle."""
    k = cv2.getStructuringElement(cv2.MORPH_RECT, (min_len, 1) if horizontal else (1, min_len))
    kept = cv2.morphologyEx(ink, cv2.MORPH_OPEN, k)
    n, _, stats, _ = cv2.connectedComponentsWithStats(kept, 8)
    out = []
    for i in range(1, n):
        x, y, w, h, _ = (int(v) for v in stats[i])
        if horizontal:
            out.append([x, y + h / 2, x + w, y + h / 2, h])
        else:
            out.append([x + w / 2, y, x + w / 2, y + h, w])
    return out


def shapes(img, boxes):
    """Horizontal and vertical lines (text left out) and circles."""
    gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
    _, ink = cv2.threshold(gray, 0, 255, cv2.THRESH_BINARY_INV | cv2.THRESH_OTSU)
    h, w = gray.shape
    no_text = ink.copy()
    for b in boxes:
        x0, y0, x1, y1 = (int(round(v)) for v in b)
        no_text[max(0, y0 - 2):y1 + 3, max(0, x0 - 2):x1 + 3] = 0
    min_len = max(25, int(min(w, h) / 40))
    lines = strokes(no_text, True, min_len) + strokes(no_text, False, min_len)
    lines = [l for l in lines if l[4] <= max(12, min(w, h) / 80)]
    circles = []
    found = cv2.HoughCircles(cv2.medianBlur(gray, 5), cv2.HOUGH_GRADIENT, dp=1.2, minDist=max(20, min(w, h) / 40), param1=120, param2=40, minRadius=max(8, int(min(w, h) / 120)), maxRadius=max(20, int(min(w, h) / 12)))
    if found is not None:
        for cx, cy, r in found[0][:2000]:
            # A bubble is drawn: most of its rim is ink.
            pts = [(int(cx + r * np.cos(a)), int(cy + r * np.sin(a))) for a in np.linspace(0, 2 * np.pi, 48, endpoint=False)]
            on = sum(1 for x, y in pts if 0 <= x < w and 0 <= y < h and ink[max(0, y - 2):y + 3, max(0, x - 2):x + 3].any())
            if on >= 40:
                circles.append([float(cx), float(cy), float(r)])
    return lines[:20000], circles


def read(q):
    img = image(q)
    h, w = img.shape[:2]
    found = words(img)
    out = {"w": w, "h": h, "words": found}
    if q.get("shapes", True):
        out["lines"], out["circles"] = shapes(img, [x["box"] for x in found])
    return out
