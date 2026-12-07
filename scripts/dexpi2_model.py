#!/usr/bin/env python3
"""Reads the DEXPI 2.0 model definitions (the src/model folder of the DEXPI Specification sources)
into a table of classes: each class's type name as DEXPI XML writes it (Plant/Piping.GlobeValve),
whether it is concrete, its supertypes, and its properties (with their kind and whether they are
required). Used by dexpi2_check.py to check the DEXPI XML Datum Schema writes. Not shipped.

Usage: dexpi2_model.py <model folder> > model.json
"""
import json
import os
import re
import sys


def balanced(text, start):
    """The text from an opening parenthesis at `start` to its match."""
    depth = 0
    i = start
    quote = None
    while i < len(text):
        c = text[i]
        if quote:
            if text.startswith(quote, i):
                i += len(quote)
                quote = None
                continue
        elif text.startswith("'''", i) or text.startswith('"""', i):
            quote = text[i:i + 3]
            i += 3
            continue
        elif c in "'\"":
            quote = c
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return text[start:i + 1]
        i += 1
    return text[start:]


def read(folder):
    files = []
    for root, _, names in os.walk(folder):
        files += [os.path.join(root, n) for n in names if n.endswith(".py")]
    alias = {}
    classes = {}
    props = {}
    templates = {}
    texts = {f: open(f, encoding="utf-8").read() for f in files}
    # Aliases: X = MODEL(name='Core'); X = Core.Diagram; X = Plant.Piping = PACKAGE().
    for t in texts.values():
        for m in re.finditer(r"^([A-Z_][A-Za-z_]*) = MODEL\(name='(\w+)'\)", t, re.M):
            alias[m.group(1)] = m.group(2)
        for m in re.finditer(r"^((?:[A-Za-z_]+ = )+)([A-Za-z_]+)\.([A-Za-z_]+)(?: = PACKAGE\(\))?\s*$", t, re.M):
            for name in m.group(1).split(" = ")[:-1]:
                alias[name.strip()] = m.group(2) + "." + m.group(3)
        for m in re.finditer(r"^([A-Z_][A-Za-z_]*) = TEMPLATE_MODEL\(name='(\w+)'\)", t, re.M):
            alias[m.group(1)] = "#templates"

    def resolve(owner):
        parts = owner.split(".")
        head = alias.get(parts[0], parts[0])
        while head in alias and alias[head] != head:
            head = alias[head]
        full = ".".join([head] + parts[1:])
        model, _, rest = full.partition(".")
        model = alias.get(model, model)
        return model, rest

    def type_name(owner, name):
        model, pkg = resolve(owner)
        return f"{model}/{pkg + '.' if pkg else ''}{name}"

    def target(body):
        """The class a composition or reference property holds (None for data, or a choice)."""
        m = re.search(r"\btype=([A-Za-z_]+(?:\.[A-Za-z_]+)+)\s*[,)]", body)
        if not m:
            return None
        o, _, n = m.group(1).rpartition(".")
        return type_name(o, n)

    for t in texts.values():
        for m in re.finditer(r"^([A-Za-z_]+(?:\.[A-Za-z_]+)*)\.([A-Za-z_]+) = (CONCRETE_CLASS|ABSTRACT_CLASS)\(", t, re.M):
            body = balanced(t, m.end() - 1)
            sup = re.search(r"superTypes=\[([^\]]*)\]", body)
            supers = []
            if sup:
                for s in [x.strip() for x in sup.group(1).split(",") if x.strip()]:
                    o, _, n = s.rpartition(".")
                    supers.append(type_name(o, n))
            tpl = re.search(r"templates=\[([^\]]*)\]", body)
            tnames = [x.strip().rpartition(".")[2] for x in tpl.group(1).split(",") if x.strip()] if tpl else []
            classes[type_name(m.group(1), m.group(2))] = {"concrete": m.group(3) == "CONCRETE_CLASS", "supers": supers, "templates": tnames}
        for m in re.finditer(r"^([A-Za-z_]+(?:\.[A-Za-z_]+)*)\.([A-Za-z_]+)\.([A-Za-z_]+) = (DATA|COMPOSITION|REFERENCE)_PROPERTY\(", t, re.M):
            body = balanced(t, m.end() - 1)
            lower = re.search(r"\blower=(\d+)", body)
            props.setdefault(type_name(m.group(1), m.group(2)), {})[m.group(3)] = {"kind": m.group(4).lower(), "lower": int(lower.group(1)) if lower else 0, "type": target(body)}
        for m in re.finditer(r"^([A-Za-z_]+)\.([A-Za-z_]+) = (DATA|COMPOSITION|REFERENCE)_PROPERTY\(", t, re.M):
            if alias.get(m.group(1)) == "#templates":
                body = balanced(t, m.end() - 1)
                lower = re.search(r"\blower=(\d+)", body)
                templates[m.group(2)] = {"kind": m.group(3).lower(), "lower": int(lower.group(1)) if lower else 0, "type": target(body)}
    for name, c in classes.items():
        own = dict(props.get(name, {}))
        for tn in c["templates"]:
            if tn in templates:
                own[tn] = templates[tn]
        c["props"] = own
        del c["templates"]
    return classes


if __name__ == "__main__":
    json.dump(read(sys.argv[1]), sys.stdout, indent=1, sort_keys=True)
