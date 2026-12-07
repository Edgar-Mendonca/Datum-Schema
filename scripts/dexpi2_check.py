#!/usr/bin/env python3
"""Checks DEXPI 2.0 XML files against the DEXPI XML Schema (with lxml, when installed) and the
DEXPI model (a table from dexpi2_model.py): every object's class exists and is concrete, every
property it uses is one its class (or a supertype) has, required properties are there, and every
reference names an object in the file. Prints what is wrong; exits 1 if anything is. Not shipped.

Usage: dexpi2_check.py <model.json> <DEXPI_XML_Schema.xsd> <file.xml>...
"""
import json
import sys
import xml.etree.ElementTree as ET


def props_of(model, t, seen=None):
    seen = seen or set()
    if t in seen or t not in model:
        return {}
    seen.add(t)
    out = {}
    for s in model[t]["supers"]:
        out.update(props_of(model, s, seen))
    out.update(model[t]["props"])
    return out


def is_a(model, t, want, seen=None):
    """Is class t the class want, or one of its subclasses?"""
    if t == want:
        return True
    seen = seen or set()
    if t in seen or t not in model:
        return False
    seen.add(t)
    return any(is_a(model, s, want, seen) for s in model[t]["supers"])


def check(model, xsd, path):
    errors = []
    if xsd:
        try:
            from lxml import etree
            schema = etree.XMLSchema(etree.parse(xsd))
            doc = etree.parse(path)
            if not schema.validate(doc):
                errors += [f"schema: {e.message} (line {e.line})" for e in list(schema.error_log)[:20]]
        except ImportError:
            pass
    root = ET.parse(path).getroot()
    ids = {e.get("id") for e in root.iter("Object") if e.get("id")}
    type_of = {e.get("id"): e.get("type") for e in root.iter("Object") if e.get("id")}
    for o in root.iter("Object"):
        t = o.get("type")
        c = model.get(t)
        if c is None:
            errors.append(f"unknown class {t}")
            continue
        if not c["concrete"]:
            errors.append(f"abstract class {t}")
        ps = props_of(model, t)
        used = set()
        for k in o:
            p = k.get("property")
            if k.tag in ("Data", "Components", "References") and p is not None:
                used.add(p)
                if p not in ps:
                    errors.append(f"{t} has no property {p}")
                elif {"Data": "data", "Components": "composition", "References": "reference"}[k.tag] != ps[p]["kind"]:
                    errors.append(f"{t}.{p} is a {ps[p]['kind']} property, written as {k.tag}")
            if k.tag == "References":
                want = ps.get(p, {}).get("type")
                for r in (k.get("objects") or "").split():
                    if r.startswith("#") and r[1:] not in ids:
                        errors.append(f"{t}.{p} refers to {r}, which is not in the file")
                    elif r.startswith("#") and want and want in model and not is_a(model, type_of[r[1:]], want):
                        errors.append(f"{t}.{p} must refer to a {want}, not a {type_of[r[1:]]}")
            if k.tag == "Components":
                want = ps.get(p, {}).get("type")
                for c in k:
                    if c.tag == "Object" and want and want in model and not is_a(model, c.get("type"), want):
                        errors.append(f"{t}.{p} must hold a {want}, not a {c.get('type')}")
        for p, d in ps.items():
            if d["lower"] >= 1 and p not in used:
                errors.append(f"{t} lacks its required {p}")
    return sorted(set(errors))


if __name__ == "__main__":
    model = json.load(open(sys.argv[1]))
    xsd = sys.argv[2] if sys.argv[2] != "-" else None
    bad = False
    for f in sys.argv[3:]:
        errs = check(model, xsd, f)
        print(f"{f}: {'ok' if not errs else str(len(errs)) + ' problems'}")
        for e in errs[:40]:
            print("   ", e)
        bad = bad or bool(errs)
    sys.exit(1 if bad else 0)
