"""The scan reader on drawings made here: tags in bubbles, a line number, pipes; and its worker's
protocol. Run with the bundled Python: python -X utf8 py/tests/test_read.py"""
import base64
import json
import os
import subprocess
import sys

import cv2
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
from datum_scan import read  # noqa: E402

F = cv2.FONT_HERSHEY_SIMPLEX


def drawing():
    img = np.full((900, 1400, 3), 255, np.uint8)
    cv2.line(img, (100, 450), (1300, 450), (0, 0, 0), 3)
    cv2.line(img, (700, 450), (700, 800), (0, 0, 0), 3)
    for x, y, t in [(300, 250, "PT"), (900, 250, "FIC")]:
        cv2.circle(img, (x, y), 60, (0, 0, 0), 3)
        cv2.putText(img, t, (x - 30 if len(t) == 2 else x - 42, y - 5), F, 1.0, (0, 0, 0), 2)
        cv2.putText(img, "101", (x - 32, y + 35), F, 1.0, (0, 0, 0), 2)
    cv2.putText(img, '4"-P-1001-A1A', (150, 430), F, 1.1, (0, 0, 0), 2)
    cv2.putText(img, "V-201", (1000, 700), F, 1.2, (0, 0, 0), 2)
    return img


def url(img):
    ok, png = cv2.imencode(".png", img)
    assert ok
    return "data:image/png;base64," + base64.b64encode(png.tobytes()).decode()


def test_words_lines_and_bubbles():
    r = read.read({"image": url(drawing())})
    texts = [w["text"] for w in r["words"]]
    for t in ["PT", "FIC", "101", '4"-P-1001-A1A', "V-201"]:
        assert t in texts, texts
    assert r["w"] == 1400 and r["h"] == 900
    pt = next(w for w in r["words"] if w["text"] == "PT")
    assert 250 < pt["box"][0] < 290 and 200 < pt["box"][1] < 240, pt
    long_h = [l for l in r["lines"] if abs(l[1] - l[3]) < 1 and l[2] - l[0] > 1000]
    long_v = [l for l in r["lines"] if abs(l[0] - l[2]) < 1 and l[3] - l[1] > 300]
    assert long_h and long_v, r["lines"]
    assert sum(1 for c in r["circles"] if abs(c[2] - 60) < 8) == 2, r["circles"]


def test_a_bad_picture_is_an_answer():
    for q in [{"image": "data:image/png;base64,AAAA"}, {"image": "/no/such.png"}]:
        try:
            read.read(q)
            raise AssertionError("read a bad picture")
        except ValueError as e:
            assert "could not be read" in str(e)


def test_the_worker_answers_one_line_each():
    p = subprocess.run([sys.executable, "-X", "utf8", os.path.join(os.path.dirname(HERE), "worker.py")], input="\n".join([json.dumps({"cmd": "ping"}), json.dumps({"cmd": "nope"}), json.dumps({"cmd": "read", "image": url(drawing()), "shapes": False})]) + "\n", capture_output=True, text=True, timeout=300)
    lines = [json.loads(l) for l in p.stdout.splitlines()]
    assert lines[0] == {"ready": True}
    assert lines[1]["ok"] and lines[1]["python"].startswith("3.") and lines[1]["opencv"]
    assert not lines[2]["ok"] and "Unknown request" in lines[2]["error"]
    assert lines[3]["ok"] and "lines" not in lines[3] and any(w["text"] == "V-201" for w in lines[3]["words"])


if __name__ == "__main__":
    for name, f in list(globals().items()):
        if name.startswith("test_"):
            f()
            print("ok  ", name)
    print("All scan reader tests passed.")
